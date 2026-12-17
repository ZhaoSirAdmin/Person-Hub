//! 全局快捷键：键位从设置读，改完立刻重注册。
//!
//! 四条（后三条都是「呼出 / 收起」开关：再按一次收起来）：
//! 1. 插入姓名——把主界面当前选中的人打进正在编辑的文档
//! 2. 开关录入小窗
//! 3. 唤出 / 收起主界面（常驻后台时全靠它，空 = 不注册）
//! 4. 呼出 / 收起换行替换桌面小窗（空 = 不注册）
//!
//! 注册失败（键位被别的软件占了、格式写错）只记日志、不 panic，
//! 启动照常，避免用户改了键位打不开程序。

use tauri::AppHandle;

/// 重新注册全部快捷键：先全部注销，再按设置注册
pub fn register(app: &AppHandle) -> Vec<String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

    let s = crate::settings::load(app).unwrap_or_default();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let mut failed: Vec<String> = Vec::new();

    // ① 插入姓名：「启用快捷键绑定」关掉时不注册
    if s.hotkey_bind {
        let insert_key = normalize(&s.hotkey_insert, "ctrl+alt+n");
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
    }

    // ② 开关录入小窗
    let mini_key = mini_key_of(&s);
    match mini_key.parse::<Shortcut>() {
        Ok(sc) => {
            let h = |a: &AppHandle,
                     _s: &Shortcut,
                     e: tauri_plugin_global_shortcut::ShortcutEvent| {
                if e.state() == ShortcutState::Pressed {
                    crate::windows::toggle_mini_sync(a);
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

    // ③ 唤出主界面：空 = 不启用（不想平白占一个系统热键）
    let main_key = normalize(&s.hotkey_main, "");
    if !main_key.is_empty() {
        match main_key.parse::<Shortcut>() {
            Ok(sc) => {
                let h = |a: &AppHandle,
                         _s: &Shortcut,
                         e: tauri_plugin_global_shortcut::ShortcutEvent| {
                    if e.state() == ShortcutState::Pressed {
                        crate::resident::toggle_main(a);
                    }
                };
                if let Err(e) = gs.on_shortcut(sc, h) {
                    failed.push(format!("{main_key}：{e}"));
                    crate::log::diag(&format!("注册 {main_key} 失败：{e}"));
                }
            }
            Err(e) => {
                failed.push(format!("{main_key}：格式不对（{e}）"));
            }
        }
    }

    // ④ 呼出 / 收起「换行替换」桌面小窗：空 = 不启用
    let newline_key = normalize(&s.hotkey_newline, "");
    if !newline_key.is_empty() {
        match newline_key.parse::<Shortcut>() {
            Ok(sc) => {
                let h = |a: &AppHandle,
                         _s: &Shortcut,
                         e: tauri_plugin_global_shortcut::ShortcutEvent| {
                    if e.state() == ShortcutState::Pressed {
                        let _ = crate::windows::toggle_tools_mini_sync(a);
                    }
                };
                if let Err(e) = gs.on_shortcut(sc, h) {
                    failed.push(format!("{newline_key}：{e}"));
                    crate::log::diag(&format!("注册 {newline_key} 失败：{e}"));
                }
            }
            Err(e) => {
                failed.push(format!("{newline_key}：格式不对（{e}）"));
            }
        }
    }

    failed
}

/// 在主线程上重新注册，并把注册失败的键带回来。
///
/// **必须在主线程上做**：global-shortcut 插件的 `unregister_all` 是「先拿住自己的表锁，
/// 再阻塞等主线程执行」；热键事件分发（主线程）也要拿同一把锁。在 worker 线程里调它，
/// 只要主线程恰好要拿那把锁，两边就互相卡死 —— 存盘那次调用永远不返回，
/// 排在它后面的配置写入（读盘 → 合并 → 写盘是串行排队的）也就全都不执行了，
/// 界面表现就是「点了没反应，再点还是没反应」。
///
/// 丢到主线程后，插件里的 `run_on_main_thread` 会就地执行，不再跨线程等锁。
/// 等回话设 3 秒上限：主线程万一卡住，别把调用它的 worker 线程（设置写入队列）永久堵死。
pub fn register_on_main(app: &AppHandle) -> Vec<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    let a = app.clone();
    if app
        .run_on_main_thread(move || {
            let _ = tx.send(register(&a));
        })
        .is_err()
    {
        return vec!["快捷键没能注册：主线程调度失败".into()];
    }
    match rx.recv_timeout(std::time::Duration::from_secs(3)) {
        Ok(v) => v,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            vec!["快捷键没能注册：主线程 3 秒未响应".into()]
        }
        Err(_) => vec!["快捷键没能注册：主线程没有回话".into()],
    }
}

fn mini_key_of(s: &crate::settings::Settings) -> String {
    normalize(&s.hotkey_mini, "ctrl+alt+m")
}

/// 把 "Ctrl+Alt+N" 这种写法统一成插件认的小写 "ctrl+alt+n"；空值回落默认。
/// 老版本会把 Win 键录成 meta，插件只认 super，读旧配置时顺手纠正。
fn normalize(key: &str, fallback: &str) -> String {
    let k = key.trim().to_lowercase().replace(' ', "");
    if k.is_empty() {
        return fallback.to_string();
    }
    k.split('+')
        .map(|part| if part == "meta" { "super" } else { part })
        .collect::<Vec<_>>()
        .join("+")
}
