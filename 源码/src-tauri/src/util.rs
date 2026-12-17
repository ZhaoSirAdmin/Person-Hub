use crate::error::{AppError, AppResult};
use std::io::Write;
use std::path::Path;

/// 全角符号归一 + 去首尾空白（用户从微信里复制的名字常带全角＋）
pub fn norm(s: &str) -> String {
    s.trim()
        .replace('＋', "+")
        .replace('\u{3000}', " ")
        .trim()
        .to_string()
}

/// 文件系统层面不许出现的字符（Windows 保留字符 + 控制字符）
pub fn bad_fs_char(s: &str) -> Option<char> {
    for c in s.chars() {
        if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || (c as u32) < 0x20 {
            return Some(c);
        }
    }
    None
}

/// 姓名 / 证件类型层面：额外禁掉我们自己的两个分隔符（+ 是人员分隔符，- 是类型分隔符）
pub fn bad_segment(s: &str) -> Option<char> {
    if let Some(c) = bad_fs_char(s) {
        return Some(c);
    }
    s.chars().find(|c| *c == '+' || *c == '-')
}

/// 前端传来的「单个文件名 / 文件夹名」必须是单独一段。
///
/// 这些名字会被 `dir.join(name)` 直接拼成路径：带 `..` 或分隔符就能跳出人员目录
/// （局域网共享页也能走到这些命令），所以进来先卡一道，别指望调用方都干净。
pub fn check_segment(name: &str, what: &str) -> AppResult<()> {
    if name.trim().is_empty() {
        return Err(AppError::BadData(format!("{what}不能为空")));
    }
    if name.contains("..") || name.contains('/') || name.contains('\\') || name.contains(':') {
        return Err(AppError::BadData(format!("{what}不合法（不能带路径）")));
    }
    if let Some(c) = bad_fs_char(name) {
        return Err(AppError::BadData(format!("{what}里不能有「{c}」")));
    }
    Ok(())
}

/// 路径是否指向同一个文件（Windows 不区分大小写：改扩展名大小写时 to.exists() 会是 true）
pub fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// 「姓名+身份证号」→ (姓名, 身份证号)。按最后一个 + 切：姓名里不会出现 +，证件类型里的 + 不在这里处理。
pub fn split_person(dir_name: &str) -> (String, String) {
    let s = norm(dir_name);
    match s.rsplit_once('+') {
        Some((n, id)) => (n.trim().to_string(), id.trim().to_string()),
        None => (s, String::new()),
    }
}

pub fn join_person(name: &str, id_card: &str) -> String {
    format!("{}+{}", norm(name), norm(id_card).to_uppercase())
}

/// 身份证校验位（GB 11643）。15 位老号只校验纯数字。
pub fn id_card_ok(id: &str) -> bool {
    let s = id.trim().to_uppercase();
    if s.len() == 15 {
        return s.chars().all(|c| c.is_ascii_digit());
    }
    if s.len() != 18 {
        return false;
    }
    let bytes: Vec<char> = s.chars().collect();
    let weights = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
    let mut sum = 0u32;
    for i in 0..17 {
        let d = match bytes[i].to_digit(10) {
            Some(d) => d,
            None => return false,
        };
        sum += d * weights[i];
    }
    let map = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'];
    map[(sum % 11) as usize] == bytes[17]
}

pub fn validate_person(name: &str, id_card: &str) -> AppResult<()> {
    let n = norm(name);
    let id = norm(id_card).to_uppercase();
    if n.is_empty() {
        return Err(AppError::BadData("姓名不能为空".into()));
    }
    if n.chars().count() > 30 {
        return Err(AppError::BadData("姓名太长了（超过 30 字）".into()));
    }
    if let Some(c) = bad_segment(&n) {
        return Err(AppError::BadData(format!("姓名里不能有「{c}」")));
    }
    if id.is_empty() {
        return Err(AppError::BadData("身份证号不能为空".into()));
    }
    if !(id.len() == 15 || id.len() == 18) {
        return Err(AppError::BadData("身份证号应为 15 位或 18 位".into()));
    }
    if !id_card_ok(&id) {
        return Err(AppError::BadData(
            "身份证号不合法（位数或校验位不对），请核对".into(),
        ));
    }
    Ok(())
}

pub fn validate_cert_type(t: &str) -> AppResult<String> {
    let t = norm(t);
    if t.is_empty() {
        return Err(AppError::BadData("证件类型不能为空".into()));
    }
    if t.chars().count() > 40 {
        return Err(AppError::BadData("证件类型太长了（超过 40 字）".into()));
    }
    if let Some(c) = bad_segment(&t) {
        return Err(AppError::BadData(format!(
            "证件类型里不能有「{c}」（- 是分隔符，+ 是人员分隔符）"
        )));
    }
    Ok(t)
}

pub fn ext_of(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

pub const IMAGE_EXTS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "bmp"];

pub fn is_image(ext: &str) -> bool {
    IMAGE_EXTS.contains(&ext)
}

/// 先写临时文件再原子替换（7.1）。
///
/// 临时文件带 pid + 序号，避免并发写同一份文件时共用 `.tmp` 互相踩；
/// Windows 上杀软 / 索引服务偶尔短暂占用目标文件，rename 失败时重试几次再降级。
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "file".into());
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()));

    let written = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }

    let mut last_err = None;
    for attempt in 0..4u64 {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 3 {
                    std::thread::sleep(std::time::Duration::from_millis(40 * (attempt + 1)));
                }
            }
        }
    }

    // 最后一次兜底：目标文件被占用且 rename 不可用时，直接截断重写（失败也清理临时文件）
    let fallback = (|| -> std::io::Result<()> {
        let mut f = std::fs::File::create(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    let _ = std::fs::remove_file(&tmp);
    fallback.map_err(|e| last_err.unwrap_or(e))
}

pub fn mtime_ms(md: &std::fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
