mod cardgen;
mod cert;
mod commands;
#[cfg(windows)]
mod com;
mod autostart;
mod docx_min;
mod error;
mod excel;
mod folder_creator;
mod intake;
mod hotkeys;
mod log;
mod model;
mod normalize;
mod outline;
mod paths;
mod person;
mod resident;
mod scan;
mod share;
mod settings;
mod tools;
mod util;
#[cfg(windows)]
mod wininput;
mod windows;
mod xlsx_io;

#[cfg(test)]
mod tests;

/// 启动兜底：tauri.conf.json 里主窗是 visible:false，只有前端跑起来才会自己 show。
/// 万一 WebView2 崩了 / 被安全软件拦了 / 上一份程序没退干净，用户看到的就是「双击了没反应」——
/// 窗口藏着、进程活着，什么都没发生。
///
/// 分三步走：6 秒没听到前端说话 → 先 eval 一段 JS 让页面自述现状写进日志；
/// 10 秒还没有 → 重载一次（卡住的首次导航多半能救回来）；16 秒还没有 → 弹框说明原因。
fn boot_watchdog(app: tauri::AppHandle) {
    use tauri::Manager;

    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(6));
        if commands::front_ready() {
            return;
        }
        let Some(w) = app.get_webview_window("main") else {
            return;
        };
        let url = w
            .url()
            .map(|u| u.to_string())
            .unwrap_or_else(|e| format!("取不到（{e}）"));
        crate::log::line(
            &app,
            "WARN",
            &format!("界面 6 秒没有响应，主窗 URL = {url}"),
        );
        // 让页面自己说说现在是什么状态：能回话说明 JS 能跑但主流程没走完，
        // 回不了话说明页面压根没执行（资源没到 / 被拦 / 崩了）
        let _ = w.eval(
            r#"try{
  var d = {
    ready: document.readyState,
    url: location.href,
    title: document.title,
    scripts: [].map.call(document.scripts, function (s) { return s.src || '(inline)' }),
    res: performance.getEntriesByType('resource').map(function (r) { return r.name + '|' + Math.round(r.duration) }),
    marks: performance.getEntriesByType('mark').map(function (m) { return m.name }),
    body: document.body ? document.body.innerHTML.length : -1
  };
  window.__TAURI_INTERNALS__.invoke('front_diag', { info: JSON.stringify(d) });
} catch (e) {}"#,
        );

        // 10 秒还没动静就重载一次
        std::thread::sleep(std::time::Duration::from_secs(4));
        if commands::front_ready() {
            return;
        }
        crate::log::line(&app, "WARN", "界面仍未就绪，重载主窗试一次");
        let _ = w.reload();

        std::thread::sleep(std::time::Duration::from_secs(6));
        if commands::front_ready() {
            crate::log::line(&app, "INFO", "重载后界面恢复正常");
            return;
        }
        crate::log::line(
            &app,
            "WARN",
            "界面 16 秒没有响应（load_settings 未被调用），弹出启动失败提示",
        );
        alert_boot_fail();
    });
}

/// 启动失败提示。刻意不用 WebView 画：界面这一环本身就是出问题的地方。
fn alert_boot_fail() {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: *mut core::ffi::c_void, text: *const u16, caption: *const u16, ty: u32) -> i32;
    }
    const MB_OK: u32 = 0x0000_0000;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const MB_SETFOREGROUND: u32 = 0x0001_0000;
    const MB_TOPMOST: u32 = 0x0004_0000;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
    let text = wide(
        "证件管家已经启动，但界面没能加载出来。\n\
         \n\
         按下面顺序排查（一般第 1 条就能解决）：\n\
         1. 360 / 火绒等安全软件拦住了界面进程：在它的提示里选「允许」，\n\
            或把整个「证件管家」文件夹加进信任区，再重新打开；\n\
         2. WebView2 运行时异常：设置 › 应用 › 已安装的应用 里找到\n\
            「Microsoft Edge WebView2 Runtime」，点「修改 → 修复」；\n\
         3. 上一份程序没退干净：任务管理器里结束所有「证件管家.exe」\n\
            和「msedgewebview2.exe」，再重新打开；\n\
         4. 程序放在网络盘 / U 盘 / C:\\Program Files 下：挪到本地普通\n\
            目录（比如 D:\\Tools\\证件管家）再试。\n\
         \n\
         排查日志：程序目录\\data\\log\\app-日期.log\n",
    );
    let cap = wide("证件管家 · 界面没能加载");
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            cap.as_ptr(),
            MB_OK | MB_ICONWARNING | MB_SETFOREGROUND | MB_TOPMOST,
        );
    }
}

pub fn run() {
    // 全局 panic 兜底：没被 guard 包住的线程（共享服务、输入监视线程、回调）一旦 panic，
    // 默认只往看不见的 stderr 打一行。这里统一落到诊断日志，出问题时有据可查。
    std::panic::set_hook(Box::new(|info| {
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "未知 panic".to_string()
        };
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "未知位置".into());
        crate::log::diag(&format!("panic @ {loc}：{msg}"));
    }));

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
            // 常驻后台：勾了才有托盘图标（关窗只收起，靠托盘/热键叫回来）
            resident::sync(app.handle());
            // 开机自启：勾着就保证注册表指向当前 exe，取消了就删掉
            autostart::sync(app.handle());
            // 局域网共享：设置里开着就自启（监听失败只记日志，不影响桌面端）
            share::auto_start(app.handle());
            // 后台盯前台窗口，供「插入姓名」还焦点用
            #[cfg(windows)]
            wininput::start_watcher(std::process::id());
            // 界面没跑起来时别让用户对着「什么都没发生」发呆
            boot_watchdog(app.handle().clone());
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
            commands::front_diag,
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
            // 工具模块（照 V1.0 移植）：文件扫描 / 表名读取 / 大纲读取 / 文件夹创建 / 换行替换
            tools::scan_files,
            tools::export_scan_xlsx,
            tools::read_sheet_names,
            tools::read_sheet_table,
            tools::export_sheet_names_xlsx,
            tools::export_table_xlsx,
            tools::export_rows_xlsx,
            tools::get_newline_presets,
            tools::save_newline_presets,
            tools::export_newline_presets,
            tools::import_newline_presets,
            tools::read_excel_columns,
            tools::read_excel_column,
            tools::get_splitter_state,
            tools::save_splitter_presets,
            tools::save_splitter_work,
            tools::get_newline_default,
            tools::save_newline_default,
            outline::read_outline,
            outline::export_outline_xlsx,
            folder_creator::load_folder_templates,
            folder_creator::save_folder_templates,
            folder_creator::read_folder_excel,
            folder_creator::read_tree_xlsx,
            folder_creator::export_tree_xlsx,
            folder_creator::create_folders,
            windows::dlg_open,
            windows::dlg_current,
            windows::dlg_done,
            windows::settings_open,
            windows::settings_hide,
            windows::mini_state,
            windows::open_tools_mini,
            windows::toggle_tools_mini,
            windows::hide_tools_mini,
            windows::open_compare_mini,
            windows::hide_compare_mini,
            share::share_get_status,
            share::share_apply,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
