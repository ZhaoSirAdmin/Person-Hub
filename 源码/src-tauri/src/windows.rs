//! 独立小窗（对话框 + 设置）
//!
//! 为什么要有这个模块：弹窗原来是主窗口里的一个浮层，拖到窗口边上只会被裁掉。
//! 要能拖到桌面任何地方，就只能是真正的系统窗口。所以：
//!
//! - `dialog`  —— 一个**复用**的对话框窗口。新增人员 / 确认删除 / 规范命名方案 …
//!   全部在这一个窗口里换内容，不每种弹窗建一个（省内存、省创建时间）。
//!   主窗把「要显示什么」塞进 `CURRENT`，窗口里的页面自己来取。
//! - `settings` —— 设置窗口，常驻，有任务栏图标，可以一直摆在第二块屏。
//!
//! 数据怎么来回：主窗 `dlg_open(kind, payload)` → 窗口页面 `dlg_current()` 取 →
//! 用户点确定/取消 → 窗口页面 `dlg_done(result)` → 主窗收到 `dlg-done` 事件。
//! 全是 JSON 字符串，不传对象引用，跨窗口才安全。

use crate::error::{AppError, AppResult};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{Emitter, LogicalSize, Manager, PhysicalPosition, Position, Size};

/// 对话框里正在显示什么 + 这个窗口该多宽（宽由主窗按内容定，高由页面量完自己收）
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DialogPayload {
    pub kind: String,
    pub payload: String,
    pub width: f64,
}

static CURRENT: Mutex<Option<DialogPayload>> = Mutex::new(None);
/// 对话框窗口是否已经摆过一次位置（第一次摆到主窗中间，之后沿用用户拖到的地方）
static PLACED: Mutex<bool> = Mutex::new(false);

const DIALOG: &str = "dialog";
const SETTINGS: &str = "settings";
const MAIN: &str = "main";
/// 换行替换 / 分列 共用的桌面小窗（置顶、不进任务栏）
const TOOLS_MINI: &str = "tools-mini";
/// 列对比独立小窗
const COMPARE_MINI: &str = "compare-mini";

fn window(app: &tauri::AppHandle, label: &str) -> AppResult<tauri::WebviewWindow> {
    app.get_webview_window(label)
        .ok_or_else(|| AppError::NotFound(format!("窗口 {label} 没建出来")))
}

/// 主窗要弹一个对话框：存内容 → 定尺寸 → 摆位置 → 显示
///
/// 如果同一个对话框已经开着、内容也一样（比如「新增人员」窗口被主窗盖住了，用户又点了一次），
/// 就只把它提到前面，不重新初始化 —— 不然刚填的名字会被清掉。
#[tauri::command]
pub async fn dlg_open(
    app: tauri::AppHandle,
    kind: String,
    payload: String,
    width: f64,
    height: f64,
) -> AppResult<()> {
    let w = window(&app, DIALOG)?;

    let same = CURRENT
        .lock()
        .ok()
        .and_then(|g| g.clone())
        .map(|p| p.kind == kind && p.payload == payload)
        .unwrap_or(false);
    if same && w.is_visible().unwrap_or(false) {
        let _ = w.set_focus();
        return Ok(());
    }

    // 小屏兜底：起始尺寸不许大过屏幕，不然「看大图」在 1366×768 上会顶出桌面
    let (mut vw, mut vh) = (width, height);
    if let Ok(Some(mon)) = w.primary_monitor() {
        let scale = mon.scale_factor();
        let aw = mon.size().width as f64 / scale;
        let ah = mon.size().height as f64 / scale;
        vw = vw.min((aw - 40.0).max(360.0));
        vh = vh.min((ah - 90.0).max(240.0));
    }

    if let Ok(mut g) = CURRENT.lock() {
        *g = Some(DialogPayload {
            kind,
            payload,
            width: vw,
        });
    }
    // 先给个名义高度，页面量完真实高度会再调一次（见 DialogHost.vue）
    let _ = w.set_size(Size::Logical(LogicalSize::new(vw, vh)));

    let placed = PLACED.lock().map(|g| *g).unwrap_or(false);
    if !placed {
        if let Some(main) = app.get_webview_window(MAIN) {
            if let (Ok(pos), Ok(size)) = (main.outer_position(), main.outer_size()) {
                let scale = main.scale_factor().unwrap_or(1.0);
                let dw = vw * scale;
                let dh = vh * scale;
                let x = pos.x as f64 + (size.width as f64 - dw) / 2.0;
                let y = pos.y as f64 + (size.height as f64 - dh) / 2.0;
                let _ = w.set_position(Position::Physical(PhysicalPosition::new(
                    x.max(0.0) as i32,
                    y.max(0.0) as i32,
                )));
            }
        }
        if let Ok(mut g) = PLACED.lock() {
            *g = true;
        }
    }

    let _ = w.show();
    let _ = w.set_focus();
    let _ = app.emit("dlg-open", ());
    Ok(())
}

/// 对话框页面启动 / 收到 dlg-open 后问「现在显示什么」
#[tauri::command]
pub fn dlg_current() -> AppResult<Option<DialogPayload>> {
    Ok(CURRENT.lock().ok().and_then(|g| g.clone()))
}

/// 对话框页面收工：收起窗口 + 把结果丢回主窗
#[tauri::command]
pub async fn dlg_done(app: tauri::AppHandle, result: String) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(DIALOG) {
        let _ = w.hide();
    }
    let _ = app.emit("dlg-done", result);
    Ok(())
}

#[tauri::command]
pub async fn settings_open(app: tauri::AppHandle, group: Option<String>) -> AppResult<()> {
    open_settings_at(&app, group.as_deref());
    Ok(())
}

/// 把设置窗口叫出来（托盘菜单也用这个，所以做成普通函数）
pub fn open_settings(app: &tauri::AppHandle) {
    open_settings_at(app, None);
}

/// 叫出设置窗口并直接翻到某一组（group 如 "files"；None = 停在用户上次看的那组）
pub fn open_settings_at(app: &tauri::AppHandle, group: Option<&str>) {
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        let _ = app.emit("settings-focus", group);
    }
}

#[tauri::command]
pub async fn settings_hide(app: tauri::AppHandle) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(SETTINGS) {
        let _ = w.hide();
    }
    Ok(())
}

/// 录入小窗现在开着没有（设置窗口要用，它没法直接问别的窗口）
#[tauri::command]
pub async fn mini_state(app: tauri::AppHandle) -> AppResult<bool> {
    Ok(app
        .get_webview_window("mini")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false))
}

// ---------------------------------------------------------------- 工具小窗（照 V1.0 的桌面小窗 / 模块小窗）

fn show_aux(app: &tauri::AppHandle, label: &str) -> AppResult<tauri::WebviewWindow> {
    let w = window(app, label)?;
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
    Ok(w)
}

/// 热键开关小窗（录入小窗 / 桌面小窗 / 列对比小窗共用）：
/// 已经显示就收起来，藏着或最小化就亮出来并抢焦点。返回「这次是显示还是收起」。
///
/// 小窗都是置顶的：只要能看见就算在用户眼前（哪怕焦点在别的程序里），
/// 所以直接按可见判断，不要求它正好是前台窗口 —— 再按一次一定收得起来。
pub fn toggle_aux_visible(app: &tauri::AppHandle, label: &str) -> bool {
    let Some(w) = app.get_webview_window(label) else {
        return false;
    };
    let visible = w.is_visible().unwrap_or(false);
    let minimized = w.is_minimized().unwrap_or(false);
    if visible && !minimized {
        let _ = w.hide();
        return false;
    }
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
    true
}

/// 热键开关录入小窗（和热键处理、设置窗里的开关保持同一套显隐判断）
pub fn toggle_mini_sync(app: &tauri::AppHandle) {
    if toggle_aux_visible(app, "mini") {
        let _ = app.emit("mini-opened", ());
    } else if app.get_webview_window("mini").is_some() {
        let _ = app.emit("mini-closed", ());
    }
}

/// 打开「换行替换 / 分列」桌面小窗；module = newline / splitter（不传按换行替换）
pub fn open_tools_mini_sync(app: &tauri::AppHandle, module: Option<&str>) -> AppResult<()> {
    show_aux(app, TOOLS_MINI)?;
    let m = match module {
        Some("splitter") => "splitter",
        _ => "newline",
    };
    let _ = app.emit("tools-mini-open", m);
    Ok(())
}

/// 呼出 / 收起桌面小窗（全局热键用）：开着就藏起来，藏着就亮出来并切到换行替换
pub fn toggle_tools_mini_sync(app: &tauri::AppHandle) -> AppResult<()> {
    if !toggle_aux_visible(app, TOOLS_MINI) {
        return Ok(());
    }
    let _ = app.emit("tools-mini-open", "newline");
    Ok(())
}

/// 收起桌面小窗（小窗自己的关闭按钮 / Esc 走这里，不销毁，下次打开还留着输入）
pub fn hide_tools_mini_sync(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window(TOOLS_MINI) {
        let _ = w.hide();
    }
}

#[tauri::command]
pub async fn open_tools_mini(app: tauri::AppHandle, module: Option<String>) -> AppResult<()> {
    open_tools_mini_sync(&app, module.as_deref())
}

#[tauri::command]
pub async fn toggle_tools_mini(app: tauri::AppHandle) -> AppResult<()> {
    toggle_tools_mini_sync(&app)
}

#[tauri::command]
pub async fn hide_tools_mini(app: tauri::AppHandle) -> AppResult<()> {
    hide_tools_mini_sync(&app);
    Ok(())
}

/// 打开列对比小窗
pub fn open_compare_mini_sync(app: &tauri::AppHandle) -> AppResult<()> {
    show_aux(app, COMPARE_MINI)?;
    Ok(())
}

#[tauri::command]
pub async fn open_compare_mini(app: tauri::AppHandle) -> AppResult<()> {
    open_compare_mini_sync(&app)
}

#[tauri::command]
pub async fn hide_compare_mini(app: tauri::AppHandle) -> AppResult<()> {
    if let Some(w) = app.get_webview_window(COMPARE_MINI) {
        let _ = w.hide();
    }
    Ok(())
}

/// setup 里调一次：装好「关不掉只能收起来」和「主窗关了把小弟都收走」
pub fn init(app: &tauri::App) {
    // 对话框 / 设置 / 两个工具小窗：Alt+F4 或系统关闭只当收起，别真销毁（销毁了就再也打不开了）
    for label in [DIALOG, SETTINGS, TOOLS_MINI, COMPARE_MINI] {
        let Some(w) = app.get_webview_window(label) else {
            continue;
        };
        let handle = app.handle().clone();
        let lbl = label.to_string();
        w.on_window_event(move |e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                if let Some(win) = handle.get_webview_window(&lbl) {
                    let _ = win.hide();
                }
                if lbl == DIALOG {
                    // 主窗那边还在等这个对话框回话，得给个「取消了」，不然它会一直挂着
                    let _ = handle.emit("dlg-done", "{\"cancelled\":true}");
                }
            }
        });
    }

    // 主窗关掉 = 退出；勾了「常驻后台」就只收起来，靠托盘/快捷键再叫回来
    if let Some(main) = app.get_webview_window(MAIN) {
        let handle = app.handle().clone();
        main.on_window_event(move |e| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                let resident = crate::settings::load(&handle)
                    .map(|s| s.run_in_background)
                    .unwrap_or(false);
                if resident {
                    // 不销毁：桌面上看不见，但名单/热键都还在，托盘里能点回来
                    api.prevent_close();
                    crate::resident::hide_main(&handle);
                    crate::log::line(&handle, "INFO", "主窗已收到托盘（常驻后台）");
                    return;
                }
                for label in [DIALOG, SETTINGS, "mini", TOOLS_MINI, COMPARE_MINI] {
                    if let Some(w) = handle.get_webview_window(label) {
                        let _ = w.destroy();
                    }
                }
            }
        });
    }
}
