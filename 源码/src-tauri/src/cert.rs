use crate::error::{AppError, AppResult};
use crate::person::person_dir;
use crate::util::{check_segment, ext_of, is_image, same_file, validate_cert_type};
use std::path::Path;

/// 同一个人下同类型证件只能有一张，扩展名不同也算重复。
/// exclude 用于改名 / 换图时排除正在处理的旧文件。
fn same_type_file(
    dir: &Path,
    dir_name: &str,
    cert_type: &str,
    exclude: Option<&Path>,
) -> AppResult<Option<String>> {
    let want_stem = format!("{dir_name}-{cert_type}");
    for f in std::fs::read_dir(dir)?.filter_map(|e| e.ok()) {
        let path = f.path();
        if !path.is_file() || exclude.is_some_and(|old| same_file(old, &path)) {
            continue;
        }
        let name = f.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let same_stem = Path::new(&name)
            .file_stem()
            .map(|s| s.to_string_lossy() == want_stem)
            .unwrap_or(false);
        if same_stem {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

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
    if let Some(existing) = same_type_file(&dir, dir_name, &t, None)? {
        return Err(AppError::BadData(format!(
            "「{t}」这个类型已经有了（{existing}），请先删除或改名"
        )));
    }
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
    check_segment(file_name, "证件文件名")?;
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
    // 同类型的另一种扩展名也算重复（身份证.jpg 在的时候不许再出个身份证.png），
    // 否则一个人会同时挂两张同类型证件，列表和汇编都按类型取，只会取到其中一张
    if let Some(existing) = same_type_file(&dir, dir_name, &t, Some(&src))? {
        return Err(AppError::BadData(format!(
            "「{t}」这个类型已经有了（{existing}），先删掉那张或换个类型"
        )));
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
    check_segment(file_name, "证件文件名")?;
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
    if let Some(existing) = same_type_file(&dir, dir_name, &cert_type, Some(&old))? {
        return Err(AppError::BadData(format!(
            "「{cert_type}」这个类型已经有另一张图（{existing}），先删掉它再换图"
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
    check_segment(file_name, "证件文件名")?;
    let p = dir.join(file_name);
    if !p.is_file() {
        return Err(AppError::NotFound(format!("证件不存在：{file_name}")));
    }
    trash::delete(&p).map_err(|e| AppError::Other(format!("移入回收站失败：{e}")))
}
