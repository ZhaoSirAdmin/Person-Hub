use crate::error::{AppError, AppResult};
use crate::model::PersonChange;
use crate::util::{bad_fs_char, join_person, same_file, validate_person};
use std::path::{Path, PathBuf};

pub fn person_dir(root: &Path, dir_name: &str) -> AppResult<PathBuf> {
    if bad_fs_char(dir_name).is_some() || dir_name.contains("..") {
        return Err(AppError::BadData("目录名包含非法字符".into()));
    }
    let p = root.join(dir_name);
    if !p.is_dir() {
        return Err(AppError::NotFound(format!("人员文件夹不存在：{dir_name}")));
    }
    Ok(p)
}

pub fn create(root: &Path, name: &str, id_card: &str) -> AppResult<String> {
    validate_person(name, id_card)?;
    if !root.is_dir() {
        return Err(AppError::NotFound("名单目录不存在，请先选择".into()));
    }
    let dir_name = join_person(name, id_card);
    let p = root.join(&dir_name);
    if p.exists() {
        return Err(AppError::BadData(format!("「{dir_name}」已经存在了")));
    }
    std::fs::create_dir(&p)?;
    Ok(dir_name)
}

/// 改姓名 / 身份证号 → 文件夹改名，并把里面所有证件的前缀一起改掉
pub fn update(
    root: &Path,
    dir_name: &str,
    name: &str,
    id_card: &str,
) -> AppResult<PersonChange> {
    validate_person(name, id_card)?;
    let old_dir = person_dir(root, dir_name)?;
    let new_dir_name = join_person(name, id_card);
    let new_dir = root.join(&new_dir_name);
    let mut failed: Vec<String> = Vec::new();
    let mut renamed_files = 0usize;

    if new_dir_name != dir_name {
        if new_dir.exists() {
            return Err(AppError::BadData(format!(
                "「{new_dir_name}」已经存在，不能改成这个"
            )));
        }
        std::fs::rename(&old_dir, &new_dir)?;
    }

    let prefix_old = format!("{}-", dir_name);
    let prefix_new = format!("{}-", new_dir_name);
    if let Ok(rd) = std::fs::read_dir(&new_dir) {
        for f in rd.filter_map(|e| e.ok()) {
            let file_name = f.file_name().to_string_lossy().to_string();
            if file_name.starts_with('.') {
                continue;
            }
            let rest = match file_name.strip_prefix(&prefix_old) {
                Some(r) => r.to_string(),
                None => continue, // 前缀本来就不一致的，交给「规范命名」处理
            };
            let target = new_dir.join(format!("{prefix_new}{rest}"));
            let src = f.path();
            if src == target {
                continue;
            }
            if target.exists() && !same_file(&src, &target) {
                failed.push(format!("{file_name} → 目标已存在"));
                continue;
            }
            match std::fs::rename(&src, &target) {
                Ok(_) => renamed_files += 1,
                Err(e) => failed.push(format!("{file_name}：{e}")),
            }
        }
    }

    Ok(PersonChange {
        new_dir_name,
        renamed_files,
        failed,
    })
}

pub fn delete(root: &Path, dir_name: &str) -> AppResult<()> {
    let p = person_dir(root, dir_name)?;
    trash::delete(&p).map_err(|e| AppError::Other(format!("移入回收站失败：{e}")))
}
