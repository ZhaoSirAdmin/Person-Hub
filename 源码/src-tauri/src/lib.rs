mod cardgen;
mod cert;
mod commands;
#[cfg(windows)]
mod com;
mod docx_min;
mod error;
mod excel;
mod intake;
mod hotkeys;
mod log;
mod model;
mod normalize;
mod paths;
mod person;
mod scan;
mod share;
mod settings;
mod util;
#[cfg(windows)]
mod wininput;
mod windows;
mod xlsx_io;

#[cfg(test)]
mod tests;

pub fn run() {
    tauri::Builder::default()
        // ① 单实例必须第一个注册
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
use tauri::Manager;
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        // ② 业务插件
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let t0 = std::time::Instant::now();
            // setup 里只做必须现在做的：建目录、清日志
            match paths::data_root(app.handle()) {
                Ok(p) => {
                    log::diag(&format!("data_root = {}", p.display()));
                    log::line(app.handle(), "INFO", "启动");
                }
                Err(e) => log::diag(&format!("data_root 失败：{e}")),
            }
            if let Ok(dir) = paths::sub_dir(app.handle(), "log") {
                log::prune(&dir);
            }
            // 全局快捷键：键位来自设置，改完立即生效
            hotkeys::register(app.handle());
            // 独立小窗（对话框 / 设置）：关不掉只能收起来，主窗关了要一起收走
            windows::init(app);
            // 局域网共享：设置里开着就自启（监听失败只记日志，不影响桌面端）
            share::auto_start(app.handle());
            // 后台盯前台窗口，供「插入姓名」还焦点用
            #[cfg(windows)]
            wininput::start_watcher(std::process::id());
            log::diag(&format!("setup 完成，耗时 {:?}", t0.elapsed()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::check_path,
            commands::scan_root,
            commands::create_person,
            commands::update_person,
            commands::delete_person,
            commands::add_cert,
            commands::rename_cert,
            commands::replace_cert,
            commands::delete_cert,
            commands::plan_normalize,
            commands::apply_normalize,
            commands::export_person_template,
            commands::parse_excel,
            commands::batch_create,
            commands::read_image,
            commands::open_path,
            commands::load_settings,
            commands::save_settings,
            commands::app_info,
            commands::cardgen_bootstrap,
            commands::cardgen_save_types,
            commands::cardgen_reset_types,
            commands::cardgen_save_mapping,
            commands::cardgen_missing,
            commands::cardgen_generate,
            commands::hotkeys_apply,
            commands::cardgen_export_types,
            commands::cardgen_import_types,
            commands::cardgen_parse_types,
            commands::cardgen_base_types,
            commands::cardgen_export_mapping,
            commands::cardgen_import_mapping,
            commands::cardgen_export_records,
            commands::intake_plan_reverse,
            commands::intake_plan_sequence,
            commands::intake_apply,
            commands::mini_set_person,
            commands::mini_open,
            commands::mini_hide,
            commands::type_person_name,
            commands::press_combo,
            windows::dlg_open,
            windows::dlg_current,
            windows::dlg_done,
            windows::settings_open,
            windows::settings_hide,
            windows::mini_state,
            share::share_get_status,
            share::share_apply,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
