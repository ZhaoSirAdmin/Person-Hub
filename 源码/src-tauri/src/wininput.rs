//! 往「当前获得焦点的窗口」里打字 / 发组合键。
//!
//! 用 SendInput 的 Unicode 模式逐字送，中文直接过（不走剪贴板，也不依赖输入法）。
//! 小窗上的按钮被点时焦点在自家窗口，所以打完字前会先把自己上一次记住的前台窗口调回来。

#![cfg(windows)]

use std::sync::Mutex;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindow, SetForegroundWindow,
};

/// 打开小窗之前，前台是谁（用来事后还焦点）
static LAST_FOREGROUND: Mutex<isize> = Mutex::new(0);

/// 每 400ms 记一次「别人家的前台窗口」。
/// 只在小窗打开的那一刻记是不够的：那时前台是主界面，之后用户切到 Word 再点小窗按钮，
/// 还焦点会还回主界面，姓名就打到空处了。
pub fn start_watcher(own_pid: u32) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(400));
        unsafe {
            let h = GetForegroundWindow();
            if h.0.is_null() {
                continue;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid != 0 && pid != own_pid {
                if let Ok(mut g) = LAST_FOREGROUND.lock() {
                    *g = h.0 as isize;
                }
            }
        }
    });
}

pub fn remember_foreground() {
    let h = unsafe { GetForegroundWindow() };
    if let Ok(mut g) = LAST_FOREGROUND.lock() {
        *g = h.0 as isize;
    }
}

pub fn restore_foreground() -> bool {
    let h = LAST_FOREGROUND
        .lock()
        .map(|g| *g)
        .unwrap_or(0);
    if h == 0 {
        return false;
    }
    unsafe {
        let hwnd = HWND(h as *mut core::ffi::c_void);
        if IsWindow(Some(hwnd)).as_bool() {
            return SetForegroundWindow(hwnd).as_bool();
        }
    }
    false
}

fn key_event(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

fn unicode_event(ch: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: ch,
                dwFlags: if up {
                    KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                } else {
                    KEYEVENTF_UNICODE
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// 把字符串逐字打到当前焦点窗口
pub fn type_text(text: &str) -> Result<(), String> {
    let mut events: Vec<INPUT> = Vec::new();
    for unit in text.encode_utf16() {
        events.push(unicode_event(unit, false));
        events.push(unicode_event(unit, true));
    }
    if events.is_empty() {
        return Ok(());
    }
    let sent = unsafe { SendInput(&events, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize != events.len() {
        return Err("键盘输入被系统拒绝（可能输入法或安全软件拦截）".into());
    }
    Ok(())
}

fn parse_vk(name: &str) -> Option<VIRTUAL_KEY> {
    let n = name.trim().to_ascii_lowercase();
    if n.chars().count() == 1 {
        let c = n.chars().next()?;
        if c.is_ascii_alphanumeric() {
            return Some(VIRTUAL_KEY(c.to_ascii_uppercase() as u16));
        }
    }
    // 也接受 KeyboardEvent.code / 全局热键插件使用的写法，避免两套键名对不上
    if let Some(rest) = n.strip_prefix("key") {
        let mut chars = rest.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_alphabetic() {
                return Some(VIRTUAL_KEY(c.to_ascii_uppercase() as u16));
            }
        }
    }
    if let Some(rest) = n.strip_prefix("digit") {
        if let Ok(num) = rest.parse::<u16>() {
            if num <= 9 {
                return Some(VIRTUAL_KEY(b'0' as u16 + num));
            }
        }
    }
    if let Some(rest) = n.strip_prefix("numpad") {
        if let Ok(num) = rest.parse::<u16>() {
            if num <= 9 {
                return Some(VIRTUAL_KEY(0x60 + num));
            }
        }
    }
    if let Some(rest) = n.strip_prefix('f') {
        if let Ok(num) = rest.parse::<u16>() {
            if (1..=24).contains(&num) {
                return Some(VIRTUAL_KEY(0x70 + num - 1));
            }
        }
    }
    let vk = match n.as_str() {
        "backspace" => 0x08,
        "tab" => 0x09,
        "enter" | "numpadenter" => 0x0D,
        "pause" => 0x13,
        "capslock" => 0x14,
        "escape" | "esc" => 0x1B,
        "space" => 0x20,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "arrowleft" | "left" => 0x25,
        "arrowup" | "up" => 0x26,
        "arrowright" | "right" => 0x27,
        "arrowdown" | "down" => 0x28,
        "printscreen" => 0x2C,
        "insert" => 0x2D,
        "delete" => 0x2E,
        "numpadmultiply" => 0x6A,
        "numpadadd" => 0x6B,
        "numpadsubtract" => 0x6D,
        "numpaddecimal" => 0x6E,
        "numpaddivide" => 0x6F,
        "numlock" => 0x90,
        "scrolllock" => 0x91,
        "numpadequal" => 0x92,
        "semicolon" | ";" => 0xBA,
        "equal" | "=" => 0xBB,
        "comma" | "," => 0xBC,
        "minus" | "-" => 0xBD,
        "period" | "." => 0xBE,
        "slash" | "/" => 0xBF,
        "backquote" | "`" => 0xC0,
        "bracketleft" | "[" => 0xDB,
        "backslash" | "\\" => 0xDC,
        "bracketright" | "]" => 0xDD,
        "quote" | "'" => 0xDE,
        _ => return None,
    };
    Some(VIRTUAL_KEY(vk))
}

/// 发一个组合键，如 "ctrl+alt+2"
pub fn send_combo(combo: &str) -> Result<(), String> {
    let parts: Vec<&str> = combo.split('+').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    let mut mods: Vec<VIRTUAL_KEY> = Vec::new();
    let mut main: Option<VIRTUAL_KEY> = None;
    for p in parts {
        match p.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods.push(VK_CONTROL),
            "alt" => mods.push(VK_MENU),
            "shift" => mods.push(VK_SHIFT),
            // 录键时 Win 键记成 super（全局热键插件的叫法）；老配置里还有 meta
            "super" | "win" | "meta" => mods.push(VK_LWIN),
            other => {
                main = parse_vk(other);
                if main.is_none() {
                    return Err(format!("看不懂这个按键：{other}"));
                }
            }
        }
    }
    let main = main.ok_or("组合键里没有主键")?;

    let mut events: Vec<INPUT> = mods.iter().map(|m| key_event(*m, KEYBD_EVENT_FLAGS(0))).collect();
    events.push(key_event(main, KEYBD_EVENT_FLAGS(0)));
    events.push(key_event(main, KEYEVENTF_KEYUP));
    for m in mods.iter().rev() {
        events.push(key_event(*m, KEYEVENTF_KEYUP));
    }
    let sent = unsafe { SendInput(&events, std::mem::size_of::<INPUT>() as i32) };
    if sent == 0 {
        return Err("组合键发送失败".into());
    }
    Ok(())
}
