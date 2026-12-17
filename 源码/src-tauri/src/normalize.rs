use crate::error::{AppError, AppResult};
use crate::model::{RenamePlanItem, RenameReport};
use crate::util::{
    check_segment, ext_of, join_person, same_file, validate_cert_type, validate_person,
};
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// 只出方案，不动文件（铁律 5）。
/// 能自动修的三类：文件夹名里的全角＋/空格、证件名前缀与文件夹不一致、类型里的多余空格。
pub fn plan(root: &Path) -> AppResult<Vec<RenamePlanItem>> {
    let report = crate::scan::scan(root)?;
    let mut items: Vec<RenamePlanItem> = Vec::new();

    for p in report.persons.iter() {
        let mut prefix = p.dir_name.clone();

        if validate_person(&p.name, &p.id_card).is_ok() {
            let expect = join_person(&p.name, &p.id_card);
            if expect != p.dir_name {
                items.push(RenamePlanItem {
                    id: format!("dir:{}", p.dir_name),
                    kind: "dir".into(),
                    dir_rel: p.dir_name.clone(),
                    from_rel: p.dir_name.clone(),
                    to_rel: expect.clone(),
                    reason: "文件夹名含全角符号或空格".into(),
                });
                prefix = expect;
            }
        } else {
            continue; // 姓名或身份证本身有问题，改名没意义，先在列表里修人
        }

        let mut taken: HashSet<String> = HashSet::new();
        // 先占住那些「不需要改」的名字，避免改成同一个
        for c in p.certs.iter() {
            let t = c.cert_type.clone();
            if validate_cert_type(&t).is_err() {
                continue;
            }
            let ext = if c.ext.is_empty() {
                String::new()
            } else {
                format!(".{}", c.ext)
            };
            let expect = format!("{}-{}{}", prefix, t, ext);
            if expect == c.file_name {
                taken.insert(expect);
            }
        }

        for c in p.certs.iter() {
            let t = match validate_cert_type(&c.cert_type) {
                Ok(t) => t,
                Err(_) => continue,
            };
            let ext = ext_of(Path::new(&c.file_name));
            let ext_part = if ext.is_empty() {
                String::new()
            } else {
                format!(".{}", ext)
            };
            let expect = format!("{}-{}{}", prefix, t, ext_part);
            if expect == c.file_name {
                continue;
            }
            if taken.contains(&expect) {
                continue; // 同类型重名，交给人处理
            }
            taken.insert(expect.clone());

            let reason = if !c.file_name.starts_with(&format!("{}-", p.dir_name)) {
                "前缀与文件夹不一致"
            } else if prefix != p.dir_name {
                "跟随文件夹改名"
            } else if Path::new(&c.file_name)
                .extension()
                .map(|e| e.to_string_lossy() != ext)
                .unwrap_or(false)
            {
                "扩展名统一小写"
            } else {
                "证件类型里有全角符号或空格"
            };

            items.push(RenamePlanItem {
                id: format!("file:{}:{}", p.dir_name, c.file_name),
                kind: "file".into(),
                dir_rel: p.dir_name.clone(),
                from_rel: c.file_name.clone(),
                to_rel: expect,
                reason: reason.to_string(),
            });
        }
    }

    Ok(items)
}

pub fn apply(root: &Path, items: &[RenamePlanItem]) -> AppResult<RenameReport> {
    if !root.is_dir() {
        return Err(AppError::NotFound("名单目录不存在".into()));
    }
    let mut done = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let mut dir_map: HashMap<String, String> = HashMap::new();

    for it in items.iter().filter(|i| i.kind == "dir") {
        // 这三段都会被拼进路径，前端传什么都要先过一遍
        if let Err(e) = check_segment(&it.from_rel, "原文件夹名")
            .and_then(|_| check_segment(&it.to_rel, "目标文件夹名"))
        {
            failed.push(format!("{}：{e}", it.from_rel));
            continue;
        }
        let from = root.join(&it.from_rel);
        let to = root.join(&it.to_rel);
        if !from.is_dir() {
            failed.push(format!("{}：源文件夹不在了", it.from_rel));
            continue;
        }
        if to.exists() && !same_file(&from, &to) {
            failed.push(format!("{}：目标已存在", it.to_rel));
            continue;
        }
        match std::fs::rename(&from, &to) {
            Ok(_) => {
                dir_map.insert(it.from_rel.clone(), it.to_rel.clone());
                done += 1;
            }
            Err(e) => failed.push(format!("{}：{e}", it.from_rel)),
        }
    }

    for it in items.iter().filter(|i| i.kind == "file") {
        if let Err(e) = check_segment(&it.dir_rel, "人员文件夹名")
            .and_then(|_| check_segment(&it.from_rel, "原文件名"))
            .and_then(|_| check_segment(&it.to_rel, "目标文件名"))
        {
            failed.push(format!("{}：{e}", it.from_rel));
            continue;
        }
        let d = dir_map
            .get(&it.dir_rel)
            .cloned()
            .unwrap_or_else(|| it.dir_rel.clone());
        let from = root.join(&d).join(&it.from_rel);
        let to = root.join(&d).join(&it.to_rel);
        if !from.is_file() {
            failed.push(format!("{}/{}：源文件不在了", d, it.from_rel));
            continue;
        }
        if to.exists() && !same_file(&from, &to) {
            failed.push(format!("{}/{}：目标已存在", d, it.to_rel));
            continue;
        }
        match std::fs::rename(&from, &to) {
            Ok(_) => done += 1,
            Err(e) => failed.push(format!("{}/{}：{e}", d, it.from_rel)),
        }
    }

    Ok(RenameReport { done, failed })
}
