use crate::error::{AppError, AppResult};
use std::path::{Path, PathBuf};

/// data 下只许这八类（铁律 2）
pub const DATA_SUBDIRS: [&str; 8] = [
    "settings", "db", "backup", "export", "asset", "log", "resource", "bin",
];

/// 便携标记：<exe目录>/data/.portable
pub fn is_portable(exe_dir: &Path) -> bool {
    exe_dir.join("data").join(".portable").is_file()
}

/// 算过一次就不再算：sub_dir 每次都会走到这里，扫 2452 张缩略图时别每次都建 8 个目录
static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// 全项目唯一的数据根判定处（4.3）
pub fn data_root(app: &tauri::AppHandle) -> AppResult<PathBuf> {
    use tauri::Manager;

    if let Some(p) = ROOT.get() {
        return Ok(p.clone());
    }

    let exe_dir = std::env::current_exe()
        .map_err(AppError::Io)?
        .parent()
        .ok_or_else(|| AppError::Other("取不到 exe 目录".into()))?
        .to_path_buf();

    let root = if is_portable(&exe_dir) {
        exe_dir.join("data")
    } else {
        app.path()
            .app_data_dir()
            .map_err(|e| AppError::Other(e.to_string()))?
    };

    for sub in DATA_SUBDIRS {
        std::fs::create_dir_all(root.join(sub)).map_err(AppError::Io)?;
    }
    let _ = ROOT.set(root.clone());
    Ok(root)
}

pub fn sub_dir(app: &tauri::AppHandle, name: &str) -> AppResult<PathBuf> {
    let p = data_root(app)?.join(name);
    std::fs::create_dir_all(&p).map_err(AppError::Io)?;
    Ok(p)
}
