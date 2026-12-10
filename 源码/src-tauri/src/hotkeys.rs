//! 全局快捷键：键位从设置读，改完立刻重注册。
//!
//! 两条：
//! 1. 插入姓名——把主界面当前选中的人打进正在编辑的文档
//! 2. 开关录入小窗
//!
//! 注册失败（键位被别的软件占了、格式写错）只记日志、不 panic，
//! 启动照常，避免用户改了键位打不开程序。

use tauri::{AppHandle, Emitter, Manager};

/// 重新注册两条快捷键：先全部注销，再按设置注册
pub fn register(app: &AppHandle) -> Vec<String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

    let s = crate::settings::load(app).unwrap_or_default();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut failed: Vec<String> = Vec::new();

    let insert_key = normalize(&s.hotkey_insert, "ctrl+alt+n");
    // 「启用快捷键绑定」关掉时，只留小窗开关那条
    if !s.hotkey_bind {
        return register_mini_only(app, &mini_key_of(&s), gs);
    }
    let mini_key = normalize(&s.hotkey_mini, "ctrl+alt+m");

    match insert_key.parse::<Shortcut>() {
        Ok(sc) => {
            let h = |_a: &AppHandle,
                     _s: &Shortcut,
                     e: tauri_plugin_global_shortcut::ShortcutEvent| {
                if e.state() == ShortcutState::Pressed {
                    let name = crate::commands::current_mini_name();
                    if !name.is_empty() {
                        #[cfg(windows)]
                        {
                            crate::wininput::restore_foreground();
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            let _ = crate::wininput::type_text(&name);
                        }
                    }
                }
            };
            if let Err(e) = gs.on_shortcut(sc, h) {
                failed.push(format!("{insert_key}：{e}"));
                crate::log::diag(&format!("注册 {insert_key} 失败：{e}"));
            }
        }
        Err(e) => {
            failed.push(format!("{insert_key}：格式不对（{e}）"));
        }
    }

    match mini_key.parse::<Shortcut>() {
        Ok(sc) => {
            let h = |a: &AppHandle,
                     _s: &Shortcut,
                     e: tauri_plugin_global_shortcut::ShortcutEvent| {
                if e.state() == ShortcutState::Pressed {
                    if let Some(w) = a.get_webview_window("mini") {
                        let vis = w.is_visible().unwrap_or(false);
                        if vis {
                            let _ = w.hide();
                            let _ = a.emit("mini-closed", ());
                        } else {
                            let _ = w.show();
                            let _ = a.emit("mini-opened", ());
                        }
                    }
                }
            };
            if let Err(e) = gs.on_shortcut(sc, h) {
                failed.push(format!("{mini_key}：{e}"));
                crate::log::diag(&format!("注册 {mini_key} 失败：{e}"));
            }
        }
        Err(e) => {
            failed.push(format!("{mini_key}：格式不对（{e}）"));
        }
    }

    failed
}

fn mini_key_of(s: &crate::settings::Settings) -> String {
    normalize(&s.hotkey_mini, "ctrl+alt+m")
}

/// 只注册小窗开关那条（关掉「启用快捷键绑定」时用）
fn register_mini_only<R: tauri::Runtime>(
    app: &AppHandle<R>,
    key: &str,
    gs: &tauri_plugin_global_shortcut::GlobalShortcut<R>,
) -> Vec<String> {
    use tauri_plugin_global_shortcut::{Shortcut, ShortcutState};
    let mut failed = Vec::new();
    match key.parse::<Shortcut>() {
        Ok(sc) => {
            let h = |a: &AppHandle<R>,
                     _s: &Shortcut,
                     e: tauri_plugin_global_shortcut::ShortcutEvent| {
                if e.state() == ShortcutState::Pressed {
                    if let Some(w) = a.get_webview_window("mini") {
                        let vis = w.is_visible().unwrap_or(false);
                        if vis {
                            let _ = w.hide();
                            let _ = a.emit("mini-closed", ());
                        } else {
                            let _ = w.show();
                            let _ = a.emit("mini-opened", ());
                        }
                    }
                }
            };
            if let Err(e) = gs.on_shortcut(sc, h) {
                failed.push(format!("{key}：{e}"));
            }
        }
        Err(e) => failed.push(format!("{key}：格式不对（{e}）")),
    }
    let _ = app;
    failed
}

/// 把 "Ctrl+Alt+N" 这种写法统一成插件认的小写 "ctrl+alt+n"；空值回落默认
fn normalize(key: &str, fallback: &str) -> String {
    let k = key.trim().to_lowercase().replace(' ', "");
    if k.is_empty() {
        fallback.to_string()
    } else {
        k
    }
}
