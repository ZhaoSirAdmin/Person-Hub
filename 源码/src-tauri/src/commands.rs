use tauri::Emitter;
use crate::error::{guard, AppError, AppResult};
use crate::model::{
    ExcelRow, ImportReport, PersonChange, RenamePlanItem, RenameReport, ScanReport,
};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathInfo {
    pub exists: bool,
    pub is_dir: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageData {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub data_root: String,
    pub portable: bool,
}

#[tauri::command]
pub async fn check_path(path: String) -> AppResult<PathInfo> {
    guard(move || {
        let p = Path::new(&path);
        Ok(PathInfo {
            exists: p.exists(),
            is_dir: p.is_dir(),
        })
    })
    .await
}

#[tauri::command]
pub async fn scan_root(root: String) -> AppResult<ScanReport> {
    guard(move || crate::scan::scan(Path::new(&root))).await
}

#[tauri::command]
pub async fn create_person(
    app: tauri::AppHandle,
    root: String,
    name: String,
    id_card: String,
) -> AppResult<String> {
    guard(move || {
        let r = crate::person::create(Path::new(&root), &name, &id_card)?;
        crate::log::line(&app, "INFO", "新增人员 1 个");
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn update_person(
    app: tauri::AppHandle,
    root: String,
    dir_name: String,
    name: String,
    id_card: String,
) -> AppResult<PersonChange> {
    guard(move || {
        let r = crate::person::update(Path::new(&root), &dir_name, &name, &id_card)?;
        crate::log::line(
            &app,
            "INFO",
            &format!("修改人员 1 个，级联改名 {} 个证件", r.renamed_files),
        );
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn delete_person(
    app: tauri::AppHandle,
    root: String,
    dir_name: String,
) -> AppResult<()> {
    guard(move || {
        crate::person::delete(Path::new(&root), &dir_name)?;
        crate::log::line(&app, "INFO", "删除人员 1 个（移入回收站）");
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn add_cert(
    app: tauri::AppHandle,
    root: String,
    dir_name: String,
    cert_type: String,
    src_path: String,
) -> AppResult<String> {
    guard(move || {
        let r = crate::cert::add(Path::new(&root), &dir_name, &cert_type, &src_path)?;
        crate::log::line(&app, "INFO", "新增证件 1 个");
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn rename_cert(
    app: tauri::AppHandle,
    root: String,
    dir_name: String,
    file_name: String,
    new_type: String,
) -> AppResult<String> {
    guard(move || {
        let r = crate::cert::rename(Path::new(&root), &dir_name, &file_name, &new_type)?;
        crate::log::line(&app, "INFO", "证件改名 1 个");
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn replace_cert(
    app: tauri::AppHandle,
    root: String,
    dir_name: String,
    file_name: String,
    src_path: String,
) -> AppResult<String> {
    guard(move || {
        let r = crate::cert::replace(Path::new(&root), &dir_name, &file_name, &src_path)?;
        crate::log::line(&app, "INFO", "证件换图 1 个（旧图进回收站）");
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn delete_cert(
    app: tauri::AppHandle,
    root: String,
    dir_name: String,
    file_name: String,
) -> AppResult<()> {
    guard(move || {
        crate::cert::delete(Path::new(&root), &dir_name, &file_name)?;
        crate::log::line(&app, "INFO", "删除证件 1 个（移入回收站）");
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn plan_normalize(root: String) -> AppResult<Vec<RenamePlanItem>> {
    guard(move || crate::normalize::plan(Path::new(&root))).await
}

#[tauri::command]
pub async fn apply_normalize(
    app: tauri::AppHandle,
    root: String,
    items: Vec<RenamePlanItem>,
) -> AppResult<RenameReport> {
    guard(move || {
        let r = crate::normalize::apply(Path::new(&root), &items)?;
        crate::log::line(
            &app,
            "INFO",
            &format!("规范命名完成 {} 项，失败 {} 项", r.done, r.failed.len()),
        );
        Ok(r)
    })
    .await
}

/// 导出一份导入用的 Excel 模板（表头 + 说明页，没有假数据）
#[tauri::command]
pub async fn export_person_template(path: String) -> AppResult<()> {
    guard(move || crate::xlsx_io::export_person_template(Path::new(&path))).await
}

#[tauri::command]
pub async fn parse_excel(path: String) -> AppResult<Vec<ExcelRow>> {
    guard(move || crate::excel::parse(Path::new(&path))).await
}

#[tauri::command]
pub async fn batch_create(
    app: tauri::AppHandle,
    root: String,
    rows: Vec<ExcelRow>,
    dry_run: bool,
) -> AppResult<ImportReport> {
    guard(move || {
        let r = crate::excel::batch_create(Path::new(&root), &rows, dry_run)?;
        if !dry_run {
            crate::log::line(&app, "INFO", &format!("Excel 批量建人 {} 个", r.created.len()));
        }
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn read_image(path: String, max: u32) -> AppResult<ImageData> {
    guard(move || {
        use base64::Engine as _;
        let p = PathBuf::from(&path);
        if !p.is_file() {
            return Err(AppError::NotFound(format!("图片不存在：{path}")));
        }
        // 按内容认格式（不信扩展名）：名单里见过 .png 其实是 JPEG 的图
        let meta = std::fs::metadata(&p)
            .map_err(|_| AppError::NotFound(format!("图片不存在：{path}")))?;
        // 上限 80MB：既是防线也避免误选的超大文件把内存吃满
        const MAX_IMAGE_BYTES: u64 = 80 * 1024 * 1024;
        if meta.len() == 0 {
            return Err(AppError::BadData("图片文件是空的".into()));
        }
        if meta.len() > MAX_IMAGE_BYTES {
            return Err(AppError::BadData("图片太大（超过 80MB），无法读取".into()));
        }
        let bytes = std::fs::read(&p)
            .map_err(|_| AppError::NotFound(format!("图片不存在：{path}")))?;
        // image 0.25 默认带分配上限，解码炸弹不会无限吃内存
        let img = image::load_from_memory(&bytes)
            .map_err(|e| AppError::BadData(format!("图片读不了：{e}")))?;
        let max = max.clamp(120, 2400);
        let thumb = if img.width() > max || img.height() > max {
            img.thumbnail(max, max)
        } else {
            img
        };
        let (w, h) = (thumb.width(), thumb.height());
        let mut buf: Vec<u8> = Vec::new();
        thumb
            .write_to(
                &mut std::io::Cursor::new(&mut buf),
                image::ImageFormat::Png,
            )
            .map_err(|e| AppError::Other(format!("图片编码失败：{e}")))?;
        let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
        Ok(ImageData {
            data_url: format!("data:image/png;base64,{b64}"),
            width: w,
            height: h,
        })
    })
    .await
}

#[tauri::command]
pub async fn open_path(path: String) -> AppResult<()> {
    guard(move || {
        let p = PathBuf::from(&path);
        if !p.exists() {
            return Err(AppError::NotFound("路径不存在".into()));
        }
        let mut cmd = std::process::Command::new("explorer");
        if p.is_file() {
            cmd.arg("/select,").arg(&p);
        } else {
            cmd.arg(&p);
        }
        cmd.spawn()
            .map_err(|e| AppError::Other(format!("打开失败：{e}")))?;
        Ok(())
    })
    .await
}

static IPC_ONCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// 前端到底跑起来没有（启动兜底用，见 lib.rs 的 boot_watchdog）
pub fn front_ready() -> bool {
    IPC_ONCE.load(std::sync::atomic::Ordering::Relaxed)
}

/// 启动兜底时由 Rust 端 eval 一段 JS 反问页面现状。前端没起来时，这是唯一能
/// 知道「页面到哪一步了」的通道：能回话说明 JS 跑得起来但主流程没走完，
/// 回不了话说明页面根本没执行（资源没加载 / 被拦 / 崩了）。只写日志，不返回给界面。
#[tauri::command]
pub async fn front_diag(app: tauri::AppHandle, info: String) -> AppResult<()> {
    let brief: String = info.chars().take(1500).collect();
    crate::log::line(&app, "WARN", &format!("前端自述现状：{brief}"));
    Ok(())
}

#[tauri::command]
pub async fn load_settings(app: tauri::AppHandle) -> AppResult<crate::settings::Settings> {
    guard(move || {
        if !IPC_ONCE.swap(true, std::sync::atomic::Ordering::Relaxed) {
            crate::log::diag("前端 IPC 已通（load_settings 被调用）");
        }
        crate::settings::load(&app)
    })
    .await
}

#[tauri::command]
pub async fn save_settings(
    app: tauri::AppHandle,
    settings: crate::settings::Settings,
) -> AppResult<()> {
    guard(move || {
        // 前端传来的整份配置先洗干净再存：模块顺序 / 分组 / 分组背景都是界面直接拼的，
        // 存进磁盘后下一次 load 还要再洗一遍，不如这里就收干净
        let mut settings = settings;
        crate::settings::sanitize(&mut settings);

        // 存盘前先看一眼旧值：主界面拖窗口、关窗都会顺手存一次设置，
        // 别每次都去重注册热键（那一瞬间老键位是失效的）
        let prev = crate::settings::load(&app).ok();
        let keys_changed = prev.as_ref().map_or(true, |p| {
            p.hotkey_insert != settings.hotkey_insert
                || p.hotkey_mini != settings.hotkey_mini
                || p.hotkey_main != settings.hotkey_main
                || p.hotkey_newline != settings.hotkey_newline
                || p.hotkey_bind != settings.hotkey_bind
        });

        crate::settings::save(&app, &settings)?;
        // 这几项不是「存了就完事」的：托盘、开机启动、热键都要立刻按新配置生效
        //
        // 托盘必须在主线程建：Windows 的托盘图标要挂在有消息循环的线程上，
        // 而 save_settings 是在 spawn_blocking 的worker线程里跑的 —— 在 worker 里
        // 建出来的图标能显示但点不动（收不到鼠标消息）。
        let tray_app = app.clone();
        let _ = app.run_on_main_thread(move || crate::resident::sync(&tray_app));
        // 注册表读写跟线程无关，就地做
        crate::autostart::sync(&app);
        if keys_changed {
            // 热键注册必须丢到主线程做（原因见 hotkeys::register_on_main）。
            // 这里不等它回话：存盘已经落盘，注册晚一点生效没关系，
            // 关键是别让 worker 线程卡在「等主线程」上把后面的配置写入全堵死。
            let hk = app.clone();
            let _ = app.run_on_main_thread(move || {
                let failed = crate::hotkeys::register(&hk);
                if !failed.is_empty() {
                    crate::log::line(
                        &hk,
                        "WARN",
                        &format!("有快捷键没注册上：{}", failed.join("；")),
                    );
                }
            });
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn app_info(app: tauri::AppHandle) -> AppResult<AppInfo> {
    guard(move || {
        let root = crate::paths::data_root(&app)?;
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .unwrap_or_default();
        Ok(AppInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            data_root: root.to_string_lossy().to_string(),
            portable: crate::paths::is_portable(&exe_dir),
        })
    })
    .await
}

// ---------------------------------------------------------------- 证件汇编（cardgen）

#[tauri::command]
pub async fn cardgen_bootstrap(
    app: tauri::AppHandle,
    root: String,
) -> AppResult<crate::cardgen::Bootstrap> {
    guard(move || crate::cardgen::bootstrap(&app, &root)).await
}

#[tauri::command]
pub async fn cardgen_save_types(
    app: tauri::AppHandle,
    types: Vec<crate::cardgen::CertType>,
) -> AppResult<()> {
    guard(move || crate::cardgen::save_types(&app, &types)).await
}

#[tauri::command]
pub async fn cardgen_save_mapping(
    app: tauri::AppHandle,
    rules: Vec<crate::cardgen::MappingRule>,
) -> AppResult<()> {
    guard(move || crate::cardgen::save_mapping(&app, &rules)).await
}

#[tauri::command]
pub async fn cardgen_missing(
    root: String,
    dirs: Vec<String>,
    types: Vec<String>,
) -> AppResult<Vec<crate::cardgen::MissingRow>> {
    guard(move || crate::cardgen::missing(Path::new(&root), &dirs, &types)).await
}

#[tauri::command]
pub async fn cardgen_generate(
    app: tauri::AppHandle,
    root: String,
    dirs: Vec<String>,
    types: Vec<String>,
    rules: Vec<crate::cardgen::MappingRule>,
    opts: crate::cardgen::GenOpts,
    out_dir: Option<String>,
) -> AppResult<crate::cardgen::GenResult> {
    guard(move || {
        let out = out_dir
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        crate::cardgen::generate(
            &app,
            Path::new(&root),
            &dirs,
            &types,
            &rules,
            &opts,
            out.as_deref(),
        )
    })
    .await
}

// ---------------------------------------------------------------- 证件汇编 · Excel 互通

#[tauri::command]
pub async fn cardgen_export_types(
    app: tauri::AppHandle,
    path: String,
    types: Option<Vec<crate::cardgen::CertType>>,
) -> AppResult<usize> {
    guard(move || {
        // 传了清单就导那份（类型管理窗口里改了还没保存的），没传就导磁盘上的
        let types = match types {
            Some(t) => t,
            None => crate::cardgen::load_types(&app),
        };
        crate::xlsx_io::export_types(Path::new(&path), &types)?;
        crate::log::line(&app, "INFO", "导出证件类型清单");
        Ok(types.len())
    })
    .await
}

#[tauri::command]
pub async fn cardgen_import_types(
    app: tauri::AppHandle,
    path: String,
) -> AppResult<Vec<crate::cardgen::CertType>> {
    guard(move || {
        let types = crate::xlsx_io::import_types(Path::new(&path))?;
        crate::cardgen::save_types(&app, &types)?;
        crate::log::line(&app, "INFO", &format!("导入证件类型 {} 条", types.len()));
        Ok(types)
    })
    .await
}

/// 只读一份 Excel 里的类型清单，不落盘（类型管理弹窗里先预览，点保存才写）
#[tauri::command]
pub async fn cardgen_parse_types(path: String) -> AppResult<Vec<crate::cardgen::CertType>> {
    guard(move || crate::xlsx_io::import_types(Path::new(&path))).await
}

/// 基准清单（card.txt 的 43 项），不落盘
#[tauri::command]
pub async fn cardgen_base_types() -> AppResult<Vec<crate::cardgen::CertType>> {
    guard(move || Ok(crate::cardgen::base_types())).await
}

#[tauri::command]
pub async fn cardgen_export_mapping(
    app: tauri::AppHandle,
    path: String,
) -> AppResult<usize> {
    guard(move || {
        let rules = crate::cardgen::load_mapping(&app);
        crate::xlsx_io::export_mapping(Path::new(&path), &rules)?;
        crate::log::line(&app, "INFO", "导出映射规则");
        Ok(rules.len())
    })
    .await
}

#[tauri::command]
pub async fn cardgen_import_mapping(
    app: tauri::AppHandle,
    path: String,
) -> AppResult<Vec<crate::cardgen::MappingRule>> {
    guard(move || {
        let rules = crate::xlsx_io::import_mapping(Path::new(&path))?;
        crate::cardgen::save_mapping(&app, &rules)?;
        crate::log::line(&app, "INFO", &format!("导入映射 {} 条", rules.len()));
        Ok(rules)
    })
    .await
}

#[tauri::command]
pub async fn cardgen_export_records(app: tauri::AppHandle, path: String) -> AppResult<usize> {
    guard(move || {
        let records = crate::cardgen::load_records(&app);
        crate::xlsx_io::export_records(Path::new(&path), &records)?;
        Ok(records.len())
    })
    .await
}

// ---------------------------------------------------------------- 录入小窗 / 快捷键

static MINI_NAME: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn mini_name() -> String {
    MINI_NAME.lock().map(|s| s.clone()).unwrap_or_default()
}

/// 供全局快捷键回调取当前人员（同 crate 内用）
pub fn current_mini_name() -> String {
    mini_name()
}

#[tauri::command]
pub fn mini_set_person(app: tauri::AppHandle, name: String) -> AppResult<()> {
    if let Ok(mut g) = MINI_NAME.lock() {
        *g = name.clone();
    }
    let _ = app.emit("mini-person", name);
    Ok(())
}

#[tauri::command]
pub async fn mini_open(app: tauri::AppHandle) -> AppResult<()> {
    #[cfg(windows)]
    crate::wininput::remember_foreground();
    use tauri::Manager;
    let Some(w) = app.get_webview_window("mini") else {
        return Err(AppError::NotFound("小窗没建出来".into()));
    };
    // 挂在屏幕右下角（主屏），避开任务栏
    if let Ok(Some(mon)) = w.primary_monitor() {
        let size = mon.size();
        let scale = mon.scale_factor();
        let (ww, wh) = (400.0 * scale, 200.0 * scale);
        let x = size.width as f64 - ww - 24.0 * scale;
        let y = size.height as f64 - wh - 80.0 * scale;
        let _ = w.set_position(tauri::LogicalPosition::new(x / scale, y / scale));
    }
    // 不抢焦点：让 Word 保持前台，按钮点完才不用把焦点还回去
    let _ = w.show();
    let _ = app.emit("mini-person", mini_name());
    Ok(())
}

#[tauri::command]
pub async fn mini_hide(app: tauri::AppHandle) -> AppResult<()> {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.hide();
    }
    // 告诉主界面：小窗收了，把侧栏那个开关也关掉，别两边状态不一致
    let _ = app.emit("mini-closed", ());
    Ok(())
}

/// 把当前人员姓名打进「上一个前台窗口」（Word / WPS / 记事本都行）
#[tauri::command]
pub async fn type_person_name() -> AppResult<String> {
    let name = mini_name();
    if name.is_empty() {
        return Err(AppError::BadData("小窗里还没有人，先在主界面选一个人".into()));
    }
    #[cfg(windows)]
    {
        crate::wininput::restore_foreground();
        std::thread::sleep(std::time::Duration::from_millis(80));
        crate::wininput::type_text(&name).map_err(AppError::Other)?;
    }
    Ok(name)
}

/// 发一个组合键到上一个前台窗口（套 Word 的标题样式用）
#[tauri::command]
pub async fn press_combo(combo: String) -> AppResult<()> {
    #[cfg(windows)]
    {
        crate::wininput::restore_foreground();
        std::thread::sleep(std::time::Duration::from_millis(80));
        crate::wininput::send_combo(&combo).map_err(AppError::Other)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- 材料归位（反向匹配 / 照片分类）

/// 材料归位落到哪个目录：只认设置里的「材料归位目标目录」，空 = 名单目录。
///
/// 界面上的目标目录是只读的（改的地方只有设置），命令层也不收前端传来的目录 ——
/// 共享页 / 被改过的请求同样只能落到设置里那个目录，不能自己指个地方。
fn intake_dest_of(app: &tauri::AppHandle, root: &str) -> String {
    let d = crate::settings::load(app)
        .map(|s| s.intake_dest)
        .unwrap_or_default();
    let d = d.trim().to_string();
    if d.is_empty() {
        root.to_string()
    } else {
        d
    }
}

#[tauri::command]
pub async fn intake_plan_reverse(
    app: tauri::AppHandle,
    root: String,
    src_dir: String,
    default_type: String,
    format: String,
    files: Vec<String>,
) -> AppResult<Vec<crate::intake::IntakeItem>> {
    guard(move || {
        let dest = intake_dest_of(&app, &root);
        crate::intake::plan_reverse(
            Path::new(&root),
            Path::new(&dest),
            Path::new(&src_dir),
            &default_type,
            &format,
            &files,
        )
    })
    .await
}

// 参数是 IPC 契约（前端表单一一对应），拆结构体会牵动共享页的 dispatch
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn intake_plan_sequence(
    app: tauri::AppHandle,
    root: String,
    src_dir: String,
    dirs: Vec<String>,
    types: Vec<String>,
    people: Vec<String>,
    format: String,
    files: Vec<String>,
) -> AppResult<Vec<crate::intake::IntakeItem>> {
    guard(move || {
        let dest = intake_dest_of(&app, &root);
        crate::intake::plan_sequence(
            Path::new(&root),
            Path::new(&dest),
            Path::new(&src_dir),
            &dirs,
            &types,
            &people,
            &format,
            &files,
        )
    })
    .await
}

#[tauri::command]
pub async fn intake_apply(
    app: tauri::AppHandle,
    root: String,
    items: Vec<crate::intake::IntakeItem>,
    mut opts: crate::intake::ApplyOpts,
) -> AppResult<crate::intake::IntakeReport> {
    guard(move || {
        // 落点只认设置：前端已经不传了，这里再盖一遍，防的是共享页 / 改包请求自己塞个目录
        opts.dest_root = intake_dest_of(&app, &root);
        let r = crate::intake::apply(Path::new(&root), &items, &opts)?;
        crate::log::line(
            &app,
            "INFO",
            &format!("材料归位：{} 个，跳过 {} 个", r.done, r.skipped),
        );
        Ok(r)
    })
    .await
}

#[tauri::command]
pub async fn cardgen_reset_types(
    app: tauri::AppHandle,
) -> AppResult<Vec<crate::cardgen::CertType>> {
    guard(move || {
        let types = crate::cardgen::reset_types(&app)?;
        crate::log::line(&app, "INFO", "证件类型已恢复为 card.txt 基准");
        Ok(types)
    })
    .await
}

/// 改完快捷键后重新注册：返回注册失败的那几条（空 = 都成功了）
#[tauri::command]
pub async fn hotkeys_apply(app: tauri::AppHandle) -> AppResult<Vec<String>> {
    guard(move || {
        // 同样必须在主线程上注册：worker 里直接注册会和主线程的热键事件分发抢同一把锁
        let failed = crate::hotkeys::register_on_main(&app);
        if !failed.is_empty() {
            crate::log::line(&app, "WARN", &format!("快捷键注册失败：{}", failed.join("；")));
        }
        Ok(failed)
    })
    .await
}
