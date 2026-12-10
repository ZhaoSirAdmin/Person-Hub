use crate::error::{AppError, AppResult};
use crate::person::person_dir;
use crate::util::{ext_of, is_image, same_file, validate_cert_type};
use std::path::Path;

pub fn add(
    root: &Path,
    dir_name: &str,
    cert_type: &str,
    src_path: &str,
) -> AppResult<String> {
    let dir = person_dir(root, dir_name)?;
    let t = validate_cert_type(cert_type)?;
    let src = Path::new(src_path);
    if !src.is_file() {
        return Err(AppError::NotFound(format!("源文件不存在：{src_path}")));
    }
    let ext = ext_of(src);
    if !is_image(&ext) {
        return Err(AppError::BadData(
            "只支持 png / jpg / jpeg / webp / bmp 图片".into(),
        ));
    }
    let file_name = format!("{}-{}.{}", dir_name, t, ext);
    let dest = dir.join(&file_name);
    if dest.exists() {
        return Err(AppError::BadData(format!(
            "「{t}」这个类型已经有了，请先删除或改名"
        )));
    }
    std::fs::copy(src, &dest).map_err(|e| AppError::Other(format!("复制失败：{e}")))?;
    Ok(file_name)
}

pub fn rename(
    root: &Path,
    dir_name: &str,
    file_name: &str,
    new_type: &str,
) -> AppResult<String> {
    let dir = person_dir(root, dir_name)?;
    let t = validate_cert_type(new_type)?;
    let src = dir.join(file_name);
    if !src.is_file() {
        return Err(AppError::NotFound(format!("证件不存在：{file_name}")));
    }
    let ext = ext_of(&src);
    let new_name = if ext.is_empty() {
        format!("{}-{}", dir_name, t)
    } else {
        format!("{}-{}.{}", dir_name, t, ext)
    };
    if new_name == file_name {
        return Ok(new_name);
    }
    let dest = dir.join(&new_name);
    if dest.exists() && !same_file(&src, &dest) {
        return Err(AppError::BadData(format!("「{new_name}」已经存在了")));
    }
    std::fs::rename(&src, &dest)?;
    Ok(new_name)
}

/// 换图：新图先落到 .tmp，旧图进回收站，再把 .tmp 改名上位。
/// 注意：新图扩展名可能和旧图不同（png 换 jpg），文件名必须跟着换，
/// 否则会把 jpg 的内容塞进 .png 里，预览和 Word 都会读不出。
pub fn replace(
    root: &Path,
    dir_name: &str,
    file_name: &str,
    src_path: &str,
) -> AppResult<String> {
    let dir = person_dir(root, dir_name)?;
    let old = dir.join(file_name);
    if !old.is_file() {
        return Err(AppError::NotFound(format!("证件不存在：{file_name}")));
    }
    let src = Path::new(src_path);
    if !src.is_file() {
        return Err(AppError::NotFound(format!("源文件不存在：{src_path}")));
    }
    let ext = ext_of(src);
    if !is_image(&ext) {
        return Err(AppError::BadData("只支持图片文件".into()));
    }

    // 从旧文件名还原证件类型：<目录名>-<类型>.<ext>
    let prefix = format!("{}-", dir_name);
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let cert_type = stem.strip_prefix(&prefix).unwrap_or(&stem).to_string();
    let new_name = format!("{}-{}.{}", dir_name, cert_type, ext);
    let dest = dir.join(&new_name);

    // 换扩展名时，同类型的另一种扩展名文件可能已经存在 —— 先拦，不动任何文件
    if dest.exists() && !same_file(&old, &dest) {
        return Err(AppError::BadData(format!(
            "同类型已经有「{new_name}」了，先删掉它再换图"
        )));
    }

    let tmp = dir.join(format!(".{}.tmp", new_name));
    if let Err(e) = std::fs::copy(src, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Other(format!("复制失败：{e}")));
    }
    if let Err(e) = trash::delete(&old) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Other(format!("旧图移入回收站失败：{e}")));
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(AppError::Other(format!(
            "新图落位失败：{e}（旧图在回收站里，可还原）"
        )));
    }
    Ok(new_name)
}

pub fn delete(root: &Path, dir_name: &str, file_name: &str) -> AppResult<()> {
    let dir = person_dir(root, dir_name)?;
    let p = dir.join(file_name);
    if !p.is_file() {
        return Err(AppError::NotFound(format!("证件不存在：{file_name}")));
    }
    trash::delete(&p).map_err(|e| AppError::Other(format!("移入回收站失败：{e}")))
}
