//! WPS / Word COM 自动化：把「标题 → 快捷键」通过 SendKeys 套用到生成的 docx。
//!
//! 逐条复刻 CardTools.py 的 `_apply_hotkey_styles_with_wps` / `_to_win_sendkeys` /
//! `_normalize_title_text` / `_send_hotkey_via_winapi` / `_focus_wps_window`：
//! - 先 `GetActiveObject`（附加到用户已打开的 WPS/Word），再 `CoCreateInstance`
//! - progid 依次尝试 kwps.application → wps.application → Word.Application
//! - 只 `Save` + `Close` 自己的文档，**绝不 Quit**（不会关掉用户已开的窗口）
//! - SendKeys 失败时回退到 keybd_event 合成按键
//!
//! 现在实际在用的是 `apply_title_styles`：COM 里按标题匹配段落，**先按用户给的快捷键**
//! （`wininput::send_combo` 发键，触发 WPS/Word 里绑好的样式），键没生效再退回内置
//! 「标题 1 / 标题 2」。下面那套旧的 SendKeys / keybd_event 方案留着当兜底参考，
//! 模块允许有暂时没人调用的函数 —— 别当成垃圾删掉。
#![allow(dead_code)]

use std::collections::HashMap;
use std::time::Duration;

use windows::core::{Interface, BSTR, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, VARIANT_BOOL};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IDispatch, CLSCTX_SERVER,
    COINIT_APARTMENTTHREADED, DISPATCH_FLAGS, DISPATCH_METHOD, DISPATCH_PROPERTYGET,
    DISPATCH_PROPERTYPUT, DISPPARAMS, EXCEPINFO,
};
use windows::Win32::System::Ole::GetActiveObject;
use windows::Win32::System::Variant::{
    VariantClear, VariantInit, VARIANT, VARIANT_0_0, VT_BOOL, VT_BSTR, VT_DISPATCH, VT_EMPTY, VT_I4,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, VkKeyScanW, KEYEVENTF_KEYUP, VK_BACK, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_F1,
    VK_MENU, VK_RETURN, VK_SHIFT, VK_SPACE, VK_TAB,
};

/// 命名属性 put 的固定 dispid。
const DISPID_PROPERTYPUT: i32 = -3;

// ---------------------------------------------------------------- VARIANT 工具

/// 取走 VARIANT 的值并把 vt 置为 EMPTY —— 所有权完全交给 Rust 包装类型，
/// 不会再走 VariantClear，避免双重释放。
enum Val {
    Empty,
    Str(String),
    I4(i32),
    Disp(IDispatch),
}

/// 取 VARIANT 的公共数据区。rustc 1.99 起禁止对 union 里的 `ManuallyDrop`
/// 字段做自动 Deref/DerefMut（`v.Anonymous.Anonymous.vt` 直接报错），必须显式 `*`。
/// 所以这里不能听 clippy 的「auto-deref」建议，去掉 `*` 会编译不过。
#[allow(clippy::explicit_auto_deref)]
unsafe fn inner_mut(v: &mut VARIANT) -> &mut VARIANT_0_0 {
    &mut *v.Anonymous.Anonymous
}

unsafe fn take(mut v: VARIANT) -> Val {
    let inner = inner_mut(&mut v);
    let vt = inner.vt;
    let out = if vt == VT_BSTR {
        let b = std::mem::ManuallyDrop::take(&mut inner.Anonymous.bstrVal);
        Val::Str(b.to_string())
    } else if vt == VT_I4 {
        Val::I4(inner.Anonymous.lVal)
    } else if vt == VT_DISPATCH {
        match std::mem::ManuallyDrop::take(&mut inner.Anonymous.pdispVal) {
            Some(d) => Val::Disp(d),
            None => Val::Empty,
        }
    } else {
        Val::Empty
    };
    inner.vt = VT_EMPTY;
    let _ = VariantClear(&mut v);
    out
}

fn v_empty() -> VARIANT {
    unsafe { VariantInit() }
}

fn v_bstr(s: &str) -> VARIANT {
    unsafe {
        let mut v = VariantInit();
        let inner = inner_mut(&mut v);
        inner.vt = VT_BSTR;
        inner.Anonymous.bstrVal = std::mem::ManuallyDrop::new(BSTR::from(s));
        v
    }
}

fn v_i4(x: i32) -> VARIANT {
    unsafe {
        let mut v = VariantInit();
        let inner = inner_mut(&mut v);
        inner.vt = VT_I4;
        inner.Anonymous.lVal = x;
        v
    }
}

fn v_bool(b: bool) -> VARIANT {
    unsafe {
        let mut v = VariantInit();
        let inner = inner_mut(&mut v);
        inner.vt = VT_BOOL;
        inner.Anonymous.boolVal = VARIANT_BOOL(if b { -1 } else { 0 });
        v
    }
}

// ---------------------------------------------------------------- 迟绑定封装

struct Disp(IDispatch);

impl Disp {
    /// win32com.client.Dispatch 的语义：先附加到已运行实例，再新建。
    fn from_progid(progid: &str) -> Result<Disp, String> {
        unsafe {
            let clsid = windows::Win32::System::Com::CLSIDFromProgID(&HSTRING::from(progid))
                .map_err(|e| format!("{progid} 不可用：{}", e.message()))?;
            let mut unk = None;
            if GetActiveObject(&clsid, None, &mut unk).is_ok() {
                if let Some(unk) = unk.take() {
                    if let Ok(d) = unk.cast::<IDispatch>() {
                        return Ok(Disp(d));
                    }
                }
            }
            let d: IDispatch = CoCreateInstance(&clsid, None::<&windows::core::IUnknown>, CLSCTX_SERVER)
                .map_err(|e| format!("创建 {progid} 失败：{}", e.message()))?;
            Ok(Disp(d))
        }
    }

    fn dispid(&self, name: &str) -> Result<i32, String> {
        unsafe {
            let wide = HSTRING::from(name);
            let mut id = 0i32;
            self.0
                .GetIDsOfNames(
                    &GUID::zeroed(),
                    &PCWSTR(wide.as_ptr()),
                    1,
                    0,
                    &mut id,
                )
                .map_err(|e| format!("未知成员 {name}：{}", e.message()))?;
            Ok(id)
        }
    }

    fn invoke(
        &self,
        dispid: i32,
        flags: DISPATCH_FLAGS,
        args: Vec<VARIANT>,
        named: Vec<(i32, VARIANT)>,
    ) -> Result<Val, String> {
        unsafe {
            // COM 约定：参数逆序；命名参数排在最前
            let mut all: Vec<VARIANT> = Vec::new();
            let mut named_ids: Vec<i32> = Vec::new();
            for (id, v) in named {
                named_ids.push(id);
                all.push(v);
            }
            for v in args.into_iter().rev() {
                all.push(v);
            }
            let params = DISPPARAMS {
                rgvarg: all.as_mut_ptr(),
                rgdispidNamedArgs: named_ids.as_mut_ptr(),
                cArgs: all.len() as u32,
                cNamedArgs: named_ids.len() as u32,
            };
            let mut result = VariantInit();
            let mut excep = EXCEPINFO::default();
            let mut arg_err = 0u32;
            let hr = self.0.Invoke(
                dispid,
                &GUID::zeroed(),
                0,
                flags,
                &params,
                Some(&mut result),
                Some(&mut excep),
                Some(&mut arg_err),
            );
            for v in all.drain(..) {
                take(v);
            }
            match hr {
                Ok(()) => Ok(take(result)),
                Err(e) => {
                    take(result);
                    Err(e.message())
                }
            }
        }
    }

    fn get(&self, name: &str) -> Result<Val, String> {
        let id = self.dispid(name)?;
        self.invoke(id, DISPATCH_PROPERTYGET, Vec::new(), Vec::new())
    }

    fn get_disp(&self, name: &str) -> Result<Disp, String> {
        match self.get(name)? {
            Val::Disp(d) => Ok(Disp(d)),
            _ => Err(format!("{name} 不是对象")),
        }
    }

    fn get_i4(&self, name: &str) -> Result<i32, String> {
        match self.get(name)? {
            Val::I4(v) => Ok(v),
            Val::Empty => Ok(0),
            _ => Err(format!("{name} 不是整数")),
        }
    }

    fn get_string(&self, name: &str) -> Result<String, String> {
        match self.get(name)? {
            Val::Str(s) => Ok(s),
            Val::Empty => Ok(String::new()),
            _ => Err(format!("{name} 不是字符串")),
        }
    }

    fn put(&self, name: &str, value: VARIANT) -> Result<(), String> {
        let id = self.dispid(name)?;
        self.invoke(
            id,
            DISPATCH_PROPERTYPUT,
            Vec::new(),
            vec![(DISPID_PROPERTYPUT, value)],
        )?;
        Ok(())
    }

    /// 方法调用：先按 METHOD|PROPERTYGET 试，失败退回单项标志（不同版本的 Word/WPS 差异较大）。
    fn call(&self, name: &str, args: Vec<VARIANT>) -> Result<Val, String> {
        let id = self.dispid(name)?;
        let count = args.len();
        match self.invoke(
            id,
            DISPATCH_METHOD | DISPATCH_PROPERTYGET,
            args,
            Vec::new(),
        ) {
            Ok(v) => Ok(v),
            Err(first) => {
                let mut retry = vec![v_empty(); count];
                retry.clear();
                self.invoke(id, DISPATCH_METHOD, retry, Vec::new()).map_err(|_| first)
            }
        }
    }

    fn call_disp(&self, name: &str, args: Vec<VARIANT>) -> Result<Disp, String> {
        match self.call(name, args)? {
            Val::Disp(d) => Ok(Disp(d)),
            _ => Err(format!("{name} 没有返回对象")),
        }
    }
}

// ---------------------------------------------------------------- 文本 / 按键

/// `_normalize_title_text`：去首尾空白、零宽字符、全角空格，折叠连续空格。
pub fn normalize_title_text(text: &str) -> String {
    let mut s = text.trim().to_string();
    for ch in ['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'] {
        s = s.replace(ch, "");
    }
    s = s.replace('\u{3000}', " ");
    while s.contains("  ") {
        s = s.replace("  ", " ");
    }
    s
}

/// `_to_win_sendkeys`：'alt+3' → '%3'；无法识别返回 None。
pub fn to_win_sendkeys(combo: &str) -> Option<String> {
    if combo.trim().is_empty() {
        return None;
    }
    let s = combo
        .trim()
        .to_lowercase()
        .replace('＋', "+")
        .replace(' ', "");
    let parts: Vec<&str> = s.split('+').filter(|p| !p.is_empty()).collect();
    let mut prefix = String::new();
    let mut key: Option<&str> = None;
    for p in parts {
        match p {
            "ctrl" => prefix.push('^'),
            "alt" => prefix.push('%'),
            "shift" => prefix.push('+'),
            _ => key = Some(p),
        }
    }
    let key = key?;
    let body = match key {
        "enter" | "return" => "{ENTER}".to_string(),
        "tab" => "{TAB}".to_string(),
        "space" => " ".to_string(),
        "esc" | "escape" => "{ESC}".to_string(),
        "backspace" => "{BACKSPACE}".to_string(),
        "delete" => "{DELETE}".to_string(),
        _ => {
            let bytes = key.as_bytes();
            if let Some(rest) = key.strip_prefix('f') {
                if let Ok(n) = rest.parse::<u32>() {
                    if (1..=24).contains(&n) {
                        format!("{{F{n}}}")
                    } else {
                        return None;
                    }
                } else {
                    return None;
                }
            } else if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
                key.to_string()
            } else {
                return None;
            }
        }
    };
    Some(format!("{prefix}{body}"))
}

/// `_send_hotkey_via_winapi`：keybd_event 合成按键。
pub fn send_hotkey_via_winapi(combo: &str) -> bool {
    let Some((ctrl, alt, shift, key)) = parse_combo(combo) else {
        return false;
    };
    let vk: u8 = match key.as_str() {
        "enter" | "return" => VK_RETURN.0 as u8,
        "tab" => VK_TAB.0 as u8,
        "space" => VK_SPACE.0 as u8,
        "esc" | "escape" => VK_ESCAPE.0 as u8,
        "backspace" => VK_BACK.0 as u8,
        "delete" => VK_DELETE.0 as u8,
        _ => {
            if let Some(rest) = key.strip_prefix('f') {
                if let Ok(n) = rest.parse::<u16>() {
                    if (1..=24).contains(&n) {
                        (VK_F1.0 + (n - 1)) as u8
                    } else {
                        return false;
                    }
                } else {
                    return false;
                }
            } else {
                let mut chars = key.chars();
                let Some(c) = chars.next() else { return false };
                if chars.next().is_some() || !c.is_ascii_alphanumeric() {
                    return false;
                }
                let scan = unsafe { VkKeyScanW(c.to_ascii_uppercase() as u16) };
                (scan as u16 & 0xff) as u8
            }
        }
    };
    unsafe {
        keybd_event(0, 0, Default::default(), 0);
        if ctrl {
            keybd_event(VK_CONTROL.0 as u8, 0, Default::default(), 0);
        }
        if alt {
            keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
        }
        if shift {
            keybd_event(VK_SHIFT.0 as u8, 0, Default::default(), 0);
        }
        keybd_event(vk, 0, Default::default(), 0);
        keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        if shift {
            keybd_event(VK_SHIFT.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        if alt {
            keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
        if ctrl {
            keybd_event(VK_CONTROL.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        }
    }
    true
}

fn parse_combo(combo: &str) -> Option<(bool, bool, bool, String)> {
    if combo.trim().is_empty() {
        return None;
    }
    let s = combo
        .trim()
        .to_lowercase()
        .replace('＋', "+")
        .replace(' ', "");
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut key: Option<String> = None;
    for p in s.split('+').filter(|p| !p.is_empty()) {
        match p {
            "ctrl" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            _ => key = Some(p.to_string()),
        }
    }
    key.map(|k| (ctrl, alt, shift, k))
}

/// `_focus_wps_window`：尽量把 WPS/Word 前置，保证按键被接收。
/// 把 WPS/Word 窗口抢到前台。
///
/// 后台进程直接 SetForegroundWindow 常被系统拒绝，这里先用一次 Alt 键
/// 解除前台锁（Windows 的老办法），再 BringWindowToTop + SetForegroundWindow。
fn focus_window(app: &Disp) {
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    let _ = app.put("Visible", v_bool(true));
    let _ = app.call("Activate", Vec::new());
    let hwnd_i = app
        .get_i4("Hwnd")
        .or_else(|_| app.get_disp("ActiveWindow").and_then(|w| w.get_i4("Hwnd")))
        .unwrap_or(0);
    if hwnd_i == 0 {
        return;
    }
    let hwnd = HWND(hwnd_i as *mut core::ffi::c_void);
    unsafe {
        // 空按一下 Alt：解除「后台进程不许抢前台」的限制
        keybd_event(VK_MENU.0 as u8, 0, Default::default(), 0);
        keybd_event(VK_MENU.0 as u8, 0, KEYEVENTF_KEYUP, 0);
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }
    std::thread::sleep(Duration::from_millis(80));
}

/// 有汉字才当成标题段落（纯数字/符号的段落跳过）
fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| (c as u32) >= 0x4E00 && (c as u32) <= 0x9FFF)
}

/// 套标题样式：先按用户给的快捷键（「功能」里那两条），没生效再退回内置「标题 1 / 标题 2」。
///
/// 用户把 WPS / Word 里的自定义样式绑到了那两个键上（比如 Alt+3 / Alt+4），
/// 得真把键按进 WPS / Word 才套得上；只按名字设样式会变成内置标题 1/2，跟用户配的对不上。
/// 每段都验证：文字没被改脏、样式确实换了才算成；键没绑时会把字符打进正文 —— 立刻撤销，
/// 再退回内置样式，绝不在文档里留脏字。
pub fn apply_title_styles(
    doc_path: &str,
    titles: &std::collections::BTreeMap<String, u8>,
    key_name: &str,
    key_cert: &str,
) -> String {
    if titles.is_empty() {
        return String::new();
    }
    let r = unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let inited = hr.is_ok();
        let out = styles_in_apartment(doc_path, titles, key_name, key_cert);
        if inited {
            CoUninitialize();
        }
        out
    };
    match r {
        Ok(n) if n > 0 => String::new(),
        Ok(_) => "⚠ 没找到要套样式的标题（文档可能已被改写）".to_string(),
        Err(e) if e == "NO_OFFICE" => String::new(),
        Err(e) => format!("⚠ 套标题样式失败：{e}"),
    }
}

fn styles_in_apartment(
    doc_path: &str,
    titles: &std::collections::BTreeMap<String, u8>,
    key_name: &str,
    key_cert: &str,
) -> Result<usize, String> {
    let app = Disp::from_progid("kwps.application")
        .or_else(|_| Disp::from_progid("wps.application"))
        .or_else(|_| Disp::from_progid("Word.Application"))
        .map_err(|_| "NO_OFFICE".to_string())?;
    app.put("Visible", v_bool(true))?;
    let docs = app.get_disp("Documents")?;
    let doc = docs.call_disp("Open", vec![v_bstr(doc_path)])?;

    // 发键得 WPS/Word 在前台：整份文档只抢一次，中途焦点丢了就不再发（都用内置样式）
    focus_window(&app);
    let mut can_send = foreground_is_office(&app);
    // 哪一级的键试过一次没生效（没绑 / 按错）就不再对它发键，这一级后面直接走内置样式
    let mut key_ok = [true, true];

    let paragraphs = doc.get_disp("Paragraphs")?;
    let count = paragraphs.get_i4("Count").unwrap_or(0);
    let mut hit = 0usize;
    for i in 1..=count {
        let Ok(para) = paragraphs.call_disp("Item", vec![v_i4(i)]) else {
            continue;
        };
        let Ok(range) = para.get_disp("Range") else {
            continue;
        };
        let Ok(raw) = range.get_string("Text") else {
            continue;
        };
        let text = raw.trim().trim_end_matches('\r');
        if text.is_empty() {
            continue;
        }
        let norm = normalize_title_text(text);
        let Some(level) = titles.get(&norm) else {
            continue;
        };
        let lv = if *level <= 1 { 0usize } else { 1usize };

        // ① 先按用户给的键：选中这一段 → 发组合键 → 确认样式真的换了
        if can_send && key_ok[lv] {
            let combo = if lv == 0 { key_name } else { key_cert };
            if apply_by_hotkey(&app, &doc, &range, combo, text) {
                hit += 1;
                continue;
            }
            key_ok[lv] = false;
            if !foreground_is_office(&app) {
                can_send = false;
            }
        }

        // ② 键没生效（没绑 / 键不对 / 没填）→ 退回内置「标题 1 / 标题 2」
        let names: [&str; 3] = if lv == 0 {
            ["标题 1", "标题1", "Heading 1"]
        } else {
            ["标题 2", "标题2", "Heading 2"]
        };
        for n in names {
            if range.put("Style", v_bstr(n)).is_ok() {
                hit += 1;
                break;
            }
        }
    }
    doc.call("Save", Vec::new())?;
    doc.call("Close", vec![v_i4(0)])?;
    Ok(hit)
}

/// 一段标题当前的样式名（拿不到就 None，不同版本的 WPS/Word 属性名不一样）
fn style_name(range: &Disp) -> Option<String> {
    if let Ok(st) = range.get_disp("Style") {
        if let Ok(n) = st.get_string("NameLocal") {
            if !n.is_empty() {
                return Some(n);
            }
        }
        if let Ok(n) = st.get_string("Name") {
            if !n.is_empty() {
                return Some(n);
            }
        }
    }
    match range.get("Style") {
        Ok(Val::Str(s)) if !s.is_empty() => Some(s),
        _ => None,
    }
}

/// WPS / Word 的主窗口句柄
fn office_hwnd(app: &Disp) -> Option<HWND> {
    let h = app
        .get_i4("Hwnd")
        .or_else(|_| app.get_disp("ActiveWindow").and_then(|w| w.get_i4("Hwnd")))
        .unwrap_or(0);
    if h == 0 {
        None
    } else {
        Some(HWND(h as *mut core::ffi::c_void))
    }
}

/// 当前前台是不是 WPS / Word（发键之前必须确认，不然会打到别的窗口里）
fn foreground_is_office(app: &Disp) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetForegroundWindow, GA_ROOT};
    let Some(h) = office_hwnd(app) else {
        return false;
    };
    unsafe {
        let fg = GetForegroundWindow();
        if fg == h {
            return true;
        }
        let a = GetAncestor(fg, GA_ROOT);
        let b = GetAncestor(h, GA_ROOT);
        a == b || a == h
    }
}

/// 用用户给的快捷键给这一段套样式；成了返回 true。
/// 键没绑 / 焦点不在 Office / 发出去没反应都返回 false（交给调用方退回内置样式）。
fn apply_by_hotkey(app: &Disp, doc: &Disp, range: &Disp, combo: &str, orig_text: &str) -> bool {
    let combo = combo.trim();
    if combo.is_empty() {
        return false;
    }
    let before = style_name(range);
    if range.call("Select", Vec::new()).is_err() {
        return false;
    }
    std::thread::sleep(Duration::from_millis(40));
    if !foreground_is_office(app) {
        return false;
    }
    if crate::wininput::send_combo(combo).is_err() {
        return false;
    }

    // 等样式真的变过来：WPS 套完样式有时要过一会儿才反映到 COM 上，
    // 死等 90ms 就判「没生效」会把本来成了的段落退回成内置标题（实测会）
    let mut after = style_name(range);
    let mut waited = 0u32;
    while !style_changed(&before, &after) && waited < 400 {
        std::thread::sleep(Duration::from_millis(30));
        waited += 30;
        after = style_name(range);
    }

    // 键在 Office 里没绑：字符会被打进正文 —— 立刻撤销，别留脏字
    let now = range.get_string("Text").unwrap_or_default();
    if now.trim().trim_end_matches('\r') != orig_text {
        let _ = doc.call("Undo", vec![v_i4(1)]);
        return false;
    }
    style_changed(&before, &after)
}

fn style_changed(before: &Option<String>, after: &Option<String>) -> bool {
    match (before, after) {
        (Some(b), Some(a)) => !a.is_empty() && a != b,
        (None, Some(a)) => !a.is_empty(),
        _ => false,
    }
}

/// 打开文档，逐段选中标题，发送用户绑定的组合键（原版做法）
pub fn apply_hotkey_styles(doc_path: &str, title_map: &HashMap<String, String>) -> String {
    if title_map.is_empty() {
        return String::new();
    }
    match apply_inner(doc_path, title_map) {
        Ok(()) => String::new(),
        Err(e) if e == "NO_OFFICE" => String::new(),
        Err(e) => format!("⚠ 快捷键绑定应用失败：{e}（请确认 WPS 已安装且已设置对应快捷键）"),
    }
}

fn apply_inner(doc_path: &str, title_map: &HashMap<String, String>) -> Result<(), String> {
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let inited = hr.is_ok();
        let result = apply_in_apartment(doc_path, title_map);
        if inited {
            CoUninitialize();
        }
        result
    }
}

fn apply_in_apartment(doc_path: &str, title_map: &HashMap<String, String>) -> Result<(), String> {
    let app = Disp::from_progid("kwps.application")
        .or_else(|_| Disp::from_progid("wps.application"))
        .or_else(|_| Disp::from_progid("Word.Application"))
        .map_err(|_| "NO_OFFICE".to_string())?;
    app.put("Visible", v_bool(true))?;
    let docs = app.get_disp("Documents")?;
    let doc = docs.call_disp("Open", vec![v_bstr(doc_path)])?;
    focus_window(&app);

    let paragraphs = doc.get_disp("Paragraphs")?;
    let count = paragraphs.get_i4("Count").unwrap_or(0);
    for i in 1..=count {
        let Ok(para) = paragraphs.call_disp("Item", vec![v_i4(i)]) else {
            continue;
        };
        let Ok(range) = para.get_disp("Range") else {
            continue;
        };
        let Ok(raw) = range.get_string("Text") else {
            continue;
        };
        let text = raw.trim().trim_end_matches('\r');
        if text.is_empty() || !has_cjk(text) {
            continue;
        }
        let norm = normalize_title_text(text);
        let Some(combo) = title_map.get(&norm) else {
            continue;
        };
        if range.call("Select", Vec::new()).is_err() {
            continue;
        }
        std::thread::sleep(Duration::from_millis(120));
        let _ = doc.call("Activate", Vec::new());
        focus_window(&app);
        let mut sent = false;
        if let Some(keys) = to_win_sendkeys(combo) {
            if app.call("SendKeys", vec![v_bstr(&keys), v_bool(true)]).is_ok() {
                sent = true;
            }
        }
        if !sent {
            sent = send_hotkey_via_winapi(combo);
        }
        let _ = sent;
        std::thread::sleep(Duration::from_millis(120));
    }
    doc.call("Save", Vec::new())?;
    doc.call("Close", vec![v_i4(0)])?;
    // 与原版一致：不 Quit，绝不关掉用户自己开的 WPS/Word
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sendkeys_translation() {
        assert_eq!(to_win_sendkeys("alt+3").as_deref(), Some("%3"));
        assert_eq!(to_win_sendkeys("ctrl+alt+2").as_deref(), Some("^%2"));
        assert_eq!(to_win_sendkeys("shift+f5").as_deref(), Some("+{F5}"));
        assert_eq!(to_win_sendkeys("enter").as_deref(), Some("{ENTER}"));
        assert_eq!(to_win_sendkeys("return").as_deref(), Some("{ENTER}"));
        assert_eq!(to_win_sendkeys("space").as_deref(), Some(" "));
        assert_eq!(to_win_sendkeys("esc").as_deref(), Some("{ESC}"));
        assert_eq!(to_win_sendkeys("backspace").as_deref(), Some("{BACKSPACE}"));
        assert_eq!(to_win_sendkeys("delete").as_deref(), Some("{DELETE}"));
        assert_eq!(to_win_sendkeys("Ctrl + Alt + 1").as_deref(), Some("^%1"));
        assert_eq!(to_win_sendkeys("alt＋1").as_deref(), Some("%1"));
        assert_eq!(to_win_sendkeys("f25"), None);
        assert_eq!(to_win_sendkeys("普通"), None);
        assert_eq!(to_win_sendkeys("alt"), None);
        assert_eq!(to_win_sendkeys(""), None);
    }

    #[test]
    fn title_normalization() {
        // 注意：原版 `_normalize_title_text` 是「先 strip、再去零宽字符」，
        // 所以 "  张三 \u{200b} " 去掉零宽后尾部会留下一个空格 —— 这里刻意保持一致（对拍原版）。
        assert_eq!(normalize_title_text("  张三 \u{200b} "), "张三 ");
        assert_eq!(normalize_title_text("  张三  "), "张三");
        assert_eq!(normalize_title_text("张\u{3000}三"), "张 三");
        assert_eq!(normalize_title_text("a   b"), "a b");
        assert_eq!(normalize_title_text("身份证\t正面"), "身份证\t正面");
        assert_eq!(normalize_title_text(""), "");
    }

    #[test]
    fn cjk_detection() {
        assert!(has_cjk("张三"));
        assert!(has_cjk("abc张"));
        assert!(!has_cjk("abc 123"));
        assert!(!has_cjk(""));
    }
}

/// 真机联调（会打开 WPS/Word，默认忽略）：`cargo test live_apply -- --ignored --nocapture`
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn live_apply() {
        let dir = std::env::temp_dir().join("zj-live");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("live.docx");

        // 造一份带两级标题的文档
        let mut doc = crate::docx_min::DocBuilder::new();
        doc.heading("张三", 1);
        doc.heading("身份证", 2);
        doc.save(&p).unwrap();

        let mut map = std::collections::BTreeMap::new();
        map.insert("张三".to_string(), 1u8);
        map.insert("身份证".to_string(), 2u8);

        let t0 = std::time::Instant::now();
        let def = crate::settings::Settings::default();
        let note = apply_title_styles(
            &p.to_string_lossy(),
            &map,
            &def.title_key_name,
            &def.title_key_cert,
        );
        println!("耗时 {:?}，返回：{note:?}", t0.elapsed());
        assert!(note.is_empty(), "套样式失败：{note}");

        // 重新打开，看段落样式有没有变
        let f = std::fs::File::open(&p).unwrap();
        let mut z = zip::ZipArchive::new(f).unwrap();
        let mut x = String::new();
        use std::io::Read;
        z.by_name("word/document.xml").unwrap().read_to_string(&mut x).unwrap();
        println!("{}", &x[..x.len().min(1200)]);
        println!(
            "pStyle：{:?}",
            x.match_indices("<w:pStyle")
                .map(|(i, _)| &x[i..(i + 34).min(x.len())])
                .collect::<Vec<_>>()
        );
    }

    /// 真机确认：按给定的快捷键套出来的样式，是不是那把键在 WPS 里绑的那个。
    /// 跑：`cargo test live_hotkey -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_hotkey() {
        let dir = std::env::temp_dir().join("zj-live");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("live-hotkey.docx");

        let mut doc = crate::docx_min::DocBuilder::new();
        doc.heading("张三", 1);
        doc.heading("身份证", 2);
        doc.save(&p).unwrap();

        let mut map = std::collections::BTreeMap::new();
        map.insert("张三".to_string(), 1u8);
        map.insert("身份证".to_string(), 2u8);

        let note = apply_title_styles(&p.to_string_lossy(), &map, "alt+3", "alt+4");
        println!("返回：{note:?}");
        for (s, t) in xml_paras(&p) {
            if !t.is_empty() {
                println!("  pStyle={s:<12} {t}");
            }
        }
        println!("原文：{}", xml_flat_text(&p));
    }

    // ------------------------------------------------------------ 标题体检

    /// 取出片段里所有 `<w:t>` / `<w:t xml:space="preserve">` 的文字。
    /// 不能用 `find("<w:t")`——那会把 `<w:tbl>`、`<w:tc>`、`<w:tr>` 也算成文本节点。
    fn text_runs(frag: &str) -> String {
        let mut out = String::new();
        let mut at = 0usize;
        while at < frag.len() {
            let a = frag[at..].find("<w:t>").map(|i| at + i);
            let b = frag[at..].find("<w:t ").map(|i| at + i);
            let start = match (a, b) {
                (Some(x), Some(y)) => x.min(y),
                (Some(x), None) => x,
                (None, Some(y)) => y,
                (None, None) => break,
            };
            let rest = &frag[start..];
            let Some(gt) = rest.find('>') else { break };
            let body = &rest[gt + 1..];
            let end = body.find("</w:t>").unwrap_or(0);
            out.push_str(&body[..end]);
            at = start + gt + 1 + end;
        }
        out
    }

    /// 从 document.xml 里按顺序取出所有段落：(pStyle, 文字)。表格里的段落也算。
    fn xml_paras(path: &std::path::Path) -> Vec<(String, String)> {
        use std::io::Read;
        let f = std::fs::File::open(path).unwrap();
        let mut z = zip::ZipArchive::new(f).unwrap();
        let mut x = String::new();
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut x)
            .unwrap();
        let mut out = Vec::new();
        for seg in x.split("<w:p>").skip(1) {
            let body = match seg.find("</w:p>") {
                Some(e) => &seg[..e],
                None => seg,
            };
            let style = body
                .find("<w:pStyle w:val=\"")
                .map(|i| {
                    let s = &body[i + 18..];
                    s[..s.find('"').unwrap_or(0)].to_string()
                })
                .unwrap_or_else(|| "-".into());
            out.push((style, text_runs(body)));
        }
        out
    }

    /// 把所有文字节点接起来，用来比对「套样式前后有没有丢字」
    fn xml_flat_text(path: &std::path::Path) -> String {
        use std::io::Read;
        let f = std::fs::File::open(path).unwrap();
        let mut z = zip::ZipArchive::new(f).unwrap();
        let mut x = String::new();
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut x)
            .unwrap();
        text_runs(&x)
    }

    /// 打开文档，逐段读「文字 / 样式名 / 编号字符串」，读完关掉（不保存）。
    fn inspect_in_apartment(doc_path: &str) -> Result<Vec<(String, String, String, i32)>, String> {
        let app = Disp::from_progid("kwps.application")
            .or_else(|_| Disp::from_progid("wps.application"))
            .or_else(|_| Disp::from_progid("Word.Application"))?;
        app.put("Visible", v_bool(true))?;
        let docs = app.get_disp("Documents")?;
        let doc = docs.call_disp("Open", vec![v_bstr(doc_path)])?;
        let paragraphs = doc.get_disp("Paragraphs")?;
        let count = paragraphs.get_i4("Count").unwrap_or(0);
        let mut rows = Vec::new();
        for i in 1..=count {
            let Ok(para) = paragraphs.call_disp("Item", vec![v_i4(i)]) else {
                continue;
            };
            let Ok(range) = para.get_disp("Range") else {
                continue;
            };
            let text = range
                .get_string("Text")
                .unwrap_or_default()
                .trim_end_matches('\r')
                .trim()
                .to_string();
            let style = range
                .get_disp("Style")
                .ok()
                .and_then(|s| s.get_string("NameLocal").ok())
                .unwrap_or_default();
            let (list, ltype) = match range.get_disp("ListFormat") {
                Ok(lf) => (
                    lf.get_string("ListString").unwrap_or_default(),
                    lf.get_i4("ListType").unwrap_or(0),
                ),
                Err(_) => (String::new(), 0),
            };
            rows.push((text, style, list, ltype));
        }
        doc.call("Close", vec![v_i4(0)])?;
        Ok(rows)
    }

    /// 真机体检：`cargo test live_heading_report -- --ignored --nocapture`
    ///
    /// 生成一份真实结构的汇编 → 套样式前读一遍 → 套样式 → 再读一遍，
    /// 报告每段「谁是标题1（一、）、谁是标题2（（一））」以及有没有丢字。
    #[test]
    #[ignore]
    fn live_heading_report() {
        let root = std::env::temp_dir().join("zj-heading-report");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        // 三种典型情况：正反面并排、只有一组、两组显示同一个证件名
        let people: [(&str, &str, &[&str]); 3] = [
            ("张三", "110101199003074258", &["身份证正面", "身份证背面", "学历"]),
            ("李四", "310104198807152647", &["学历"]),
            ("王五", "130102199505203312", &["保安员证+资格证", "保安员证+等级证"]),
        ];
        for (name, id, types) in people {
            let d = root.join(format!("{name}+{id}"));
            std::fs::create_dir_all(&d).unwrap();
            for (i, t) in types.iter().enumerate() {
                let c = [70 + 30 * i as u8, 100, 150];
                let img = image::RgbImage::from_pixel(240, 150, image::Rgb(c));
                img.save(d.join(format!("{name}+{id}-{t}.png"))).unwrap();
            }
        }

        let out = root.join("汇编.docx");
        let types: Vec<String> = [
            "身份证正面",
            "身份证背面",
            "学历",
            "保安员证+资格证",
            "保安员证+等级证",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let rule = |f: &str, t: &str, l: &str| crate::cardgen::MappingRule {
            from: f.into(),
            from_text: t.into(),
            layout: l.into(),
        };
        let rules = vec![
            rule("身份证正面, 身份证背面", "身份证, 身份证", "row"),
            rule("学历", "学历证书", "column"),
            rule("保安员证+资格证", "保安员证", "column"),
            rule("保安员证+等级证", "保安员证", "column"),
        ];
        let opts = crate::cardgen::GenOpts {
            align: "center".into(),
            page_break: false,
            hide_name: false,
            fill_cell: false,
            no_outline: false,
            gap_mode: String::new(),
        };
        let res = crate::cardgen::build_docx(&root, &[], &types, &rules, &opts, &out).unwrap();
        println!("\n生成：{} 人 / {} 张图 → {}", res.people, res.images, out.display());
        println!("titles 表：{:?}", res.titles);

        let before_flat = xml_flat_text(&out);
        println!("\n【套样式前的段落（pStyle 是 docx 里的样式 id）】");
        for (i, (s, t)) in xml_paras(&out).iter().enumerate() {
            if !t.is_empty() {
                println!("  {i:>3}  {s:<10} {t}");
            }
        }

        let t0 = std::time::Instant::now();
        let def = crate::settings::Settings::default();
        let note = apply_title_styles(
            &out.to_string_lossy(),
            &res.titles,
            &def.title_key_name,
            &def.title_key_cert,
        );
        println!("\n套样式耗时 {:?}，返回：{note:?}", t0.elapsed());

        let rows = unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let inited = hr.is_ok();
            let r = inspect_in_apartment(&out.to_string_lossy());
            if inited {
                CoUninitialize();
            }
            r
        };
        match rows {
            Ok(rows) => {
                println!("\n【套样式后（WPS 读出来的真实样式与编号）】");
                let mut n1 = 0;
                let mut n2 = 0;
                for (text, style, list, ltype) in rows.iter() {
                    if text.is_empty() {
                        continue;
                    }
                    if style.contains('1') && list.ends_with('、') {
                        n1 += 1;
                    }
                    if style.contains('2') && list.contains('（') {
                        n2 += 1;
                    }
                    println!("  样式「{style}」 编号「{list}」(type={ltype})  {text}");
                }
                println!("\n看起来是姓名级（…、）的段落：{n1} 个；证件级（（…））的段落：{n2} 个");
            }
            Err(e) => println!("\n！！ 读样式失败：{e}"),
        }

        let after_flat = xml_flat_text(&out);
        println!(
            "\n字数比对：套样式前 {} 字 / 后 {} 字 → {}",
            before_flat.chars().count(),
            after_flat.chars().count(),
            if before_flat == after_flat {
                "一字未动 ✓"
            } else {
                "！！ 文字被改动了"
            }
        );
        for name in ["张三", "李四", "王五", "身份证", "学历证书", "保安员证"] {
            let n = after_flat.matches(name).count();
            println!("  「{name}」出现 {n} 次");
        }
    }
}
