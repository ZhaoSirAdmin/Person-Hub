use std::io::Write;
use std::path::Path;
use std::sync::Mutex;

/// 多个线程（共享服务、输入监控、命令队列）会同时写日志：串行化，避免行交错 / 争用文件句柄。
/// 锁中毒也照写 —— 日志本身不能因为别处 panic 而停摆。
static LOG_LOCK: Mutex<()> = Mutex::new(());
/// 诊断日志单独一把锁：panic 钩子会写 diag，别和业务日志互等
static DIAG_LOCK: Mutex<()> = Mutex::new(());

fn lock_log() -> std::sync::MutexGuard<'static, ()> {
    LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// 按天滚动，只留 14 天（7.5）。
/// 日志里不写姓名 / 身份证号 / 完整文件内容。
pub fn line(app: &tauri::AppHandle, level: &str, msg: &str) {
    if let Ok(dir) = crate::paths::sub_dir(app, "log") {
        write_line(&dir, level, msg);
    }
}

pub fn write_line(log_dir: &Path, level: &str, msg: &str) {
    let _g = lock_log();
    let day = chrono::Local::now().format("%Y-%m-%d").to_string();
    let path = log_dir.join(format!("app-{day}.log"));
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let ts = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
        let _ = writeln!(f, "[{ts}] [{level}] {msg}");
    }
}

/// 诊断行：写 %TEMP%/zhengjian-diag.log，交付前只用于排查启动问题
pub fn diag(msg: &str) {
    let _g = DIAG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let p = std::env::temp_dir().join("zhengjian-diag.log");
    let ts = chrono::Local::now().format("%H:%M:%S%.3f");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
        let _ = writeln!(f, "[{ts}] {msg}");
    }
}

pub fn prune(log_dir: &Path) {
    let mut files: Vec<_> = match std::fs::read_dir(log_dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with("app-") && n.ends_with(".log")
            })
            .collect(),
        Err(_) => return,
    };
    files.sort_by_key(|e| e.file_name());
    let remove = files.len().saturating_sub(14);
    for e in files.into_iter().take(remove) {
        let _ = std::fs::remove_file(e.path());
    }
}
