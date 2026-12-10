use crate::error::{AppError, AppResult};
use crate::model::{Cert, Person, ScanReport};
use crate::util::{ext_of, id_card_ok, is_image, mtime_ms, split_person};
use std::collections::HashMap;
use std::path::Path;

pub const MUST_HAVE: [&str; 2] = ["身份证正面", "身份证背面"];

/// 解析证件类型：把「<目录名>-」整段前缀剥掉。
/// 不能按 - 或 + 切 —— 类型里本身带 +（保安员证+资格证）和序号（劳动合同1）。
fn cert_type_of(file_name: &str, dir_name: &str) -> Option<String> {
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())?;
    let prefix = format!("{}-", dir_name);
    if let Some(t) = stem.strip_prefix(&prefix) {
        return Some(t.trim().to_string());
    }
    // 前缀不一致时兜底：取最后一个 - 之后
    stem.rsplit_once('-').map(|(_, t)| t.trim().to_string())
}

pub fn scan(root: &Path) -> AppResult<ScanReport> {
    let t0 = std::time::Instant::now();
    if !root.exists() {
        return Err(AppError::NotFound(format!("目录不存在：{}", root.display())));
    }
    if !root.is_dir() {
        return Err(AppError::BadData("这个路径不是文件夹".into()));
    }

    let rd = std::fs::read_dir(root).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => {
            AppError::Denied(format!("没有权限读取：{}", root.display()))
        }
        _ => AppError::Io(e),
    })?;

    let mut persons: Vec<Person> = Vec::new();

    for ent in rd {
        let ent = match ent {
            Ok(e) => e,
            Err(_) => continue,
        };
        let is_dir = ent.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if !is_dir {
            continue;
        }
        let dir_name = ent.file_name().to_string_lossy().to_string();
        if dir_name.starts_with('.') {
            continue;
        }
        let dir_path = ent.path();
        let (name, id_card) = split_person(&dir_name);
        let mut issues: Vec<String> = Vec::new();

        if id_card.is_empty() {
            issues.push("文件夹名里没有身份证号".into());
        } else if !id_card_ok(&id_card) {
            issues.push("身份证号位数/校验位不对".into());
        }
        if name.is_empty() {
            issues.push("文件夹名里没有姓名".into());
        } else if !id_card.is_empty() {
            // 全角＋、多余空格、身份证末位小写 x 都算不规范
            if crate::util::join_person(&name, &id_card) != dir_name {
                issues.push("文件夹名含全角符号或空格".into());
            }
        }

        let mut certs: Vec<Cert> = Vec::new();
        let mut updated = 0i64;
        if let Ok(files) = std::fs::read_dir(&dir_path) {
            for f in files.filter_map(|e| e.ok()) {
                let fp = f.path();
                let md = match f.metadata() {
                    Ok(m) => m,
                    Err(_) => continue,
                };
                if md.is_dir() {
                    continue;
                }
                let file_name = f.file_name().to_string_lossy().to_string();
                if file_name.starts_with('.') {
                    continue;
                }
                let ext = ext_of(&fp);
                let cert_type = cert_type_of(&file_name, &dir_name).unwrap_or_default();
                if cert_type.is_empty() {
                    issues.push(format!("「{file_name}」没有证件类型"));
                } else if !Path::new(&file_name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().starts_with(&format!("{}-", dir_name)))
                    .unwrap_or(false)
                {
                    issues.push(format!("「{file_name}」前缀与文件夹不一致"));
                }
                let m = mtime_ms(&md);
                if m > updated {
                    updated = m;
                }
                certs.push(Cert {
                    file_name,
                    cert_type,
                    ext: ext.clone(),
                    size: md.len(),
                    modified: m,
                    path: fp.to_string_lossy().to_string(),
                    previewable: is_image(&ext),
                });
            }
        }

        if certs.is_empty() {
            issues.push("空文件夹，一个证件都没有".into());
        }

        let types: Vec<String> = certs.iter().map(|c| c.cert_type.clone()).collect();
        let missing: Vec<String> = MUST_HAVE
            .iter()
            .filter(|t| !types.iter().any(|x| x == *t))
            .map(|t| t.to_string())
            .collect();

        persons.push(Person {
            dir_name,
            name,
            id_card,
            path: dir_path.to_string_lossy().to_string(),
            certs,
            types,
            issues,
            missing,
            updated,
        });
    }

    // 身份证号重复
    let mut by_id: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, p) in persons.iter().enumerate() {
        if !p.id_card.is_empty() {
            by_id.entry(p.id_card.clone()).or_default().push(i);
        }
    }
    for (_, idxs) in by_id.iter() {
        if idxs.len() > 1 {
            for i in idxs {
                if !persons[*i].issues.iter().any(|s| s.contains("重复")) {
                    persons[*i].issues.push("身份证号与其他人员重复".into());
                }
            }
        }
    }

    let total_certs = persons.iter().map(|p| p.certs.len()).sum();
    let issue_count = persons.iter().filter(|p| !p.issues.is_empty()).count();

    Ok(ScanReport {
        root: root.to_string_lossy().to_string(),
        persons,
        total_certs,
        issue_count,
        scanned_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        elapsed_ms: t0.elapsed().as_millis() as u64,
    })
}
