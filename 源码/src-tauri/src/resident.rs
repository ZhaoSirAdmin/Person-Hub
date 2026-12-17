//! 常驻后台：托盘图标 + 关窗只收起 + 快捷键/托盘唤出主界面。
//!
//! 只在设置里勾了「常驻后台」时才创建托盘图标（`sync` 负责按设置增删）。
//! 关窗行为在 `windows::init` 里判断，这里只管托盘和「把主界面叫回来」。

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

const TRAY_ID: &str = "zj-tray";

/// 把主界面叫回来：最小化了就先还原，然后显示并抢焦点。
///
/// 如果原本确实是藏起来 / 最小化着的，唤回来之后发一个 `main-shown`：
/// 前端收到会把上次的搜索词、侧栏筛选、选中的人清掉 —— 跟重启后一样是完整名单，
/// 免得收进托盘一阵子再打开，列表还停在上次搜的那一个人身上。
pub fn show_main(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let was_hidden = !w.is_visible().unwrap_or(true);
    let was_min = w.is_minimized().unwrap_or(false);
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
    if was_hidden || was_min {
        let _ = app.emit("main-shown", ());
    }
}

/// 主界面现在是不是桌面上正在用的那个窗口（前台窗口就是它）。
///
/// 不用 `is_focused()`：主窗口里是子 WebView，焦点落在子窗口上时 tao 的顶层
/// `is_focused` 可能已经是 false，拿它判断会导致「再按一次热键收不起来」。
#[cfg(windows)]
fn is_foreground(w: &tauri::WebviewWindow) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    match w.hwnd() {
        Ok(hwnd) => {
            let fg = unsafe { GetForegroundWindow() };
            !fg.0.is_null() && fg.0 as isize == hwnd.0 as isize
        }
        Err(_) => w.is_focused().unwrap_or(false),
    }
}

#[cfg(not(windows))]
fn is_foreground(w: &tauri::WebviewWindow) -> bool {
    w.is_focused().unwrap_or(false)
}

/// 热键呼出 / 收起主界面：已经在前台就收起来（跟「开关小窗」一样再按一次关掉），
/// 藏在托盘 / 最小化 / 被别的窗口盖在后面时叫到前面。
///
/// 只收主界面，不动录入小窗：录入小窗是配合 Word / WPS 用的，
/// 主界面藏在后台时它得留着继续填名字。
pub fn toggle_main(app: &AppHandle) {
    let Some(w) = app.get_webview_window("main") else {
        return;
    };
    let visible = w.is_visible().unwrap_or(false);
    let minimized = w.is_minimized().unwrap_or(false);
    if visible && !minimized && is_foreground(&w) {
        let _ = w.hide();
        // 跟收进托盘一样清掉列表里的临时筛选（前端收到 main-hidden 处理）
        let _ = app.emit("main-hidden", ());
        return;
    }
    show_main(app);
}

/// 主界面收起来（常驻后台时等价于「关窗」）
pub fn hide_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
        // 藏起来了就把列表的临时筛选清掉（前端收到 main-hidden 处理）
        let _ = app.emit("main-hidden", ());
    }
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.hide();
        let _ = app.emit("mini-closed", ());
    }
}

/// 按设置同步托盘：开着就有图标，关掉就摘掉。重复调用无副作用。
pub fn sync(app: &AppHandle) {
    let want = crate::settings::load(app)
        .map(|s| s.run_in_background)
        .unwrap_or(false);
    let has = app.tray_by_id(TRAY_ID).is_some();
    if want == has {
        return;
    }
    if want {
        if let Err(e) = create(app) {
            crate::log::line(app, "WARN", &format!("托盘图标创建失败：{e}"));
        }
    } else {
        let _ = app.remove_tray_by_id(TRAY_ID);
    }
}

fn create(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示主界面", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "录入小窗", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "设置…", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "退出证件管家", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&show, &mini, &settings, &sep, &quit])?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        // 左键单击直接唤回主界面，右键才出菜单（跟常见工具的习惯一致）
        .show_menu_on_left_click(false)
        .tooltip("证件管家")
        .on_menu_event(|app, ev| match ev.id().as_ref() {
            "show" => show_main(app),
            "mini" => {
                if let Some(w) = app.get_webview_window("mini") {
                    let _ = w.show();
                    let _ = w.set_focus();
                    let _ = app.emit("mini-opened", ());
                }
            }
            "settings" => crate::windows::open_settings(app),
            "quit" => {
                crate::log::line(app, "INFO", "从托盘退出");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    crate::log::line(app, "INFO", "托盘图标已创建（常驻后台）");
    Ok(())
}
