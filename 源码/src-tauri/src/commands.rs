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
        let img = image::open(&p).map_err(|e| AppError::BadData(format!("图片读不了：{e}")))?;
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
    guard(move || crate::settings::save(&app, &settings)).await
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

#[tauri::command]
pub async fn intake_plan_reverse(
    root: String,
    dest: String,
    src_dir: String,
    default_type: String,
    format: String,
    files: Vec<String>,
) -> AppResult<Vec<crate::intake::IntakeItem>> {
    guard(move || {
        let dest = if dest.trim().is_empty() { root.clone() } else { dest };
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

#[tauri::command]
pub async fn intake_plan_sequence(
    root: String,
    dest: String,
    src_dir: String,
    dirs: Vec<String>,
    types: Vec<String>,
    people: Vec<String>,
    format: String,
    files: Vec<String>,
) -> AppResult<Vec<crate::intake::IntakeItem>> {
    guard(move || {
        let dest = if dest.trim().is_empty() { root.clone() } else { dest };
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
    opts: crate::intake::ApplyOpts,
) -> AppResult<crate::intake::IntakeReport> {
    guard(move || {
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
        let failed = crate::hotkeys::register(&app);
        if !failed.is_empty() {
            crate::log::line(&app, "WARN", &format!("快捷键注册失败：{}", failed.join("；")));
        }
        Ok(failed)
    })
    .await
}
