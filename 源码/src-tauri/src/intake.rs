//! 材料归位：把一堆散图放回对应人员的文件夹。
//!
//! 两种模式（原《人员管理系统》里是两个模块，这里合并成一套，逻辑共用）：
//! 1. 按文件名反查（原「反向匹配」）：文件名里带姓名或身份证号 → 找到人 → 复制/移动进去
//! 2. 按序号分配（原「照片分类」）：源文件按名称自然排序，依次分给名单里的人，每人 N 张
//!
//! 两个模式都是「先出清单、再执行」：计划里就能看到 文件 → 谁 → 新名字，
//! 冲突（目标已有同名文件）在计划阶段标红；执行阶段按用户选的策略处理 ——
//! 默认跳过，也可以选「覆盖」（旧文件先进回收站，不是直接删）或「改名另存」。

use crate::error::{AppError, AppResult};
use crate::scan;
use crate::util::{bad_segment, ext_of, is_image, validate_cert_type};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntakeItem {
    pub src: String,
    pub file_name: String,
    pub person_dir: String,
    pub person_name: String,
    pub cert_type: String,
    pub target_name: String,
    pub conflict: bool,
    /// 目标目录里还没有这个人的文件夹 —— 执行前要问用户「建不建」
    #[serde(default)]
    pub needs_dir: bool,
    /// 名单里查无此人，但文件名带「姓名+身份证号」——建了文件夹等于现场新增一个人
    #[serde(default)]
    pub new_person: bool,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntakeReport {
    pub done: usize,
    pub skipped: usize,
    pub failed: Vec<String>,
}

/// 文件名自然排序：截图 (2) 排在 (10) 前面
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(x), Some(y)) => {
                if x.is_ascii_digit() && y.is_ascii_digit() {
                    let mut xs = String::new();
                    while let Some(c) = ai.peek().copied() {
                        if c.is_ascii_digit() {
                            xs.push(c);
                            ai.next();
                        } else {
                            break;
                        }
                    }
                    let mut ys = String::new();
                    while let Some(c) = bi.peek().copied() {
                        if c.is_ascii_digit() {
                            ys.push(c);
                            bi.next();
                        } else {
                            break;
                        }
                    }
                    let xn: u64 = xs.parse().unwrap_or(0);
                    let yn: u64 = ys.parse().unwrap_or(0);
                    if xn != yn {
                        return xn.cmp(&yn);
                    }
                } else {
                    if x != y {
                        return x.cmp(&y);
                    }
                    ai.next();
                    bi.next();
                }
            }
        }
    }
}

fn stem_of(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 命名格式匹配：`{n}` 当一段数字，其余当字面量，只锚头部（对应原版 re.match）。
/// 返回 {n} 的数值；不匹配返回 None。
/// 例：格式「图片 {n}」认得「图片 12」，不认「微信图片_1」。
fn match_format(format: &str, stem: &str) -> Option<u64> {
    if !format.contains("{n}") {
        return None;
    }
    fn rec(parts: &[&str], pi: usize, s: &str, caps: &mut Vec<u64>) -> bool {
        if pi == parts.len() {
            return true;
        }
        let Some(rest) = s.strip_prefix(parts[pi]) else {
            return false;
        };
        if pi == parts.len() - 1 {
            // 末段字面量命中就算（不锚尾部，跟原版一致）
            return true;
        }
        let run = rest.bytes().take_while(|b| b.is_ascii_digit()).count();
        // 贪心取最长数字，失败就回退一位
        for n in (1..=run).rev() {
            let (digits, after) = rest.split_at(n);
            caps.push(digits.parse().unwrap_or(u64::MAX));
            if rec(parts, pi + 1, after, caps) {
                return true;
            }
            caps.pop();
        }
        false
    }

    let parts: Vec<&str> = format.split("{n}").collect();
    let mut caps = Vec::new();
    if rec(&parts, 0, stem, &mut caps) {
        caps.first().copied()
    } else {
        None
    }
}

/// 源目录里的图：
/// - 填了命名格式 → 只收匹配的，按 {n} 数值升序（同号按文件名），跟原版「照片分类」一致
/// - 没填 → 收全部图片，按文件名自然顺序（本程序原来的做法）
fn list_images(dir: &Path, format: &str, picked: &[String]) -> AppResult<Vec<PathBuf>> {
    // 直接拖进来的图片：只处理这几张，顺序就按用户拖进来的顺序
    if !picked.is_empty() {
        let mut out: Vec<PathBuf> = Vec::new();
        for p in picked {
            let pb = PathBuf::from(p);
            if pb.is_file() && is_image(&ext_of(&pb)) {
                out.push(pb);
            }
        }
        if out.is_empty() {
            return Err(AppError::BadData("拖进来的都不是图片".into()));
        }
        return Ok(out);
    }
    if !dir.is_dir() {
        return Err(AppError::NotFound(format!("目录不存在：{}", dir.display())));
    }
    let all: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(AppError::Io)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && is_image(&ext_of(p)))
        .collect();

    let fmt = format.trim();
    if fmt.is_empty() {
        let mut out = all;
        out.sort_by(|a, b| {
            natural_cmp(
                &a.file_name().unwrap_or_default().to_string_lossy(),
                &b.file_name().unwrap_or_default().to_string_lossy(),
            )
        });
        return Ok(out);
    }
    // 填了格式但没写 {n}：报错让用户补上（以前这里跟「没填」一起提前 return 了，
    // 这段提示永远走不到，用户以为格式生效了其实收的是全部图片）
    if !fmt.contains("{n}") {
        return Err(AppError::BadData(
            "命名格式里要有 {n}，比如「图片 {n}」".into(),
        ));
    }

    let mut found: Vec<(u64, String, PathBuf)> = Vec::new();
    for p in all {
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if let Some(order) = match_format(fmt, &stem_of(&p)) {
            found.push((order, name, p));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Ok(found.into_iter().map(|(_, _, p)| p).collect())
}

/// 从字符串里找出身份证号（18 位校验位对得上；退一步认 15 位纯数字）
fn find_id(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let all_digits = |seg: &[char]| seg.iter().all(|c| c.is_ascii_digit());

    if chars.len() >= 18 {
        for i in 0..=chars.len() - 18 {
            let seg = &chars[i..i + 18];
            let last = seg[17];
            if all_digits(&seg[..17]) && (last.is_ascii_digit() || last.eq_ignore_ascii_case(&'X')) {
                let st: String = seg.iter().collect();
                if crate::util::id_card_ok(&st) {
                    return Some(st.to_uppercase());
                }
            }
        }
    }
    if chars.len() >= 15 {
        for i in 0..=chars.len() - 15 {
            let seg = &chars[i..i + 15];
            if all_digits(seg) {
                return Some(seg.iter().collect());
            }
        }
    }
    None
}

/// 「张三+110101199003074258」→（张三, 110101199003074258）。
/// 只认 18 位且校验位通过的号 —— `find_id` 退路里的 15 位纯数字太松，
/// 拿它当文件夹名会造出一堆垃圾。
fn parse_named_pair(base: &str) -> Option<(String, String)> {
    let (name, rest) = base.split_once('+')?;
    let name = name.trim();
    if name.is_empty() || bad_segment(name).is_some() {
        return None;
    }
    let id = find_id(rest.trim())?;
    if id.len() != 18 {
        return None;
    }
    Some((name.to_string(), id))
}

fn target_name(dir_name: &str, cert_type: &str, src: &Path) -> String {
    let ext = ext_of(src);
    if cert_type.is_empty() {
        format!("{dir_name}.{ext}")
    } else {
        format!("{dir_name}-{cert_type}.{ext}")
    }
}

// ---------------------------------------------------------------- 按文件名反查

pub fn plan_reverse(
    root: &Path,
    dest: &Path,
    src_dir: &Path,
    default_type: &str,
    format: &str,
    picked: &[String],
) -> AppResult<Vec<IntakeItem>> {
    let rep = scan::scan(root)?;
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    let mut by_id: HashMap<String, String> = HashMap::new();
    for p in rep.persons.iter() {
        by_name.entry(p.name.clone()).or_default().push(p.dir_name.clone());
        if !p.id_card.is_empty() {
            by_id.insert(p.id_card.to_uppercase(), p.dir_name.clone());
        }
    }

    let files = list_images(src_dir, format, picked)?;
    let mut out = Vec::new();

    for f in files {
        let stem = stem_of(&f);
        let file_name = f
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();

        // 先看能不能直接按「姓名-类型」拆
        let (base, suffix) = match stem.rsplit_once('-') {
            Some((a, b)) => (a.trim().to_string(), b.trim().to_string()),
            None => (stem.trim().to_string(), String::new()),
        };

        let mut item = IntakeItem {
            src: f.to_string_lossy().to_string(),
            file_name: file_name.clone(),
            person_dir: String::new(),
            person_name: String::new(),
            cert_type: String::new(),
            target_name: String::new(),
            conflict: false,
            needs_dir: false,
            new_person: false,
            note: String::new(),
        };

        // 身份证号优先（最不容易错）
        let dir_name = if let Some(id) = find_id(&stem) {
            by_id.get(&id).cloned()
        } else {
            None
        };

        let dir_name = match dir_name {
            Some(d) => Some(d),
            None => {
                // 没有身份证号就按姓名：base 可能是「姓名」，也可能是「姓名+身份证号」
                let name = base
                    .split('+')
                    .next()
                    .unwrap_or(&base)
                    .trim()
                    .to_string();
                match by_name.get(&name) {
                    Some(v) if v.len() == 1 => Some(v[0].clone()),
                    Some(v) if v.len() > 1 => {
                        item.note = format!("有 {} 个人都叫「{name}」，需要人工挑", v.len());
                        None
                    }
                    _ => None,
                }
            }
        };

        // 名单里没有这个人，但文件名写着「姓名+有效身份证号」→ 可以现场建一个文件夹，
        // 否则图明明有主却只能说「对不上人」，用户还得先回主界面加人再来一遍
        let (dir_name, is_new) = match dir_name {
            Some(d) => (Some(d), false),
            None if item.note.is_empty() => match parse_named_pair(&base) {
                Some((name, id)) => (Some(format!("{name}+{id}")), true),
                None => (None, false),
            },
            None => (None, false),
        };

        let Some(dir_name) = dir_name else {
            if item.note.is_empty() {
                item.note = "对不上人".into();
            }
            out.push(item);
            continue;
        };

        // 类型：文件名最后一段，认不出来就用默认类型
        let cert_type = match validate_cert_type(&suffix) {
            Ok(t) if !t.is_empty() => t,
            _ => default_type.trim().to_string(),
        };
        // 兜底成「其他」：类型为空的文件名（<目录名>.png）会被扫描判成「前缀与文件夹不一致」
        let cert_type = if cert_type.trim().is_empty() || bad_segment(&cert_type).is_some() {
            "其他".to_string()
        } else {
            cert_type
        };

        item.person_dir = dir_name.clone();
        item.person_name = dir_name.split('+').next().unwrap_or("").to_string();
        item.target_name = target_name(&dir_name, &cert_type, &f);
        item.cert_type = cert_type;
        item.new_person = is_new;
        // 认得出是谁、但目标目录里没有 TA 的文件夹：先标出来，执行前问用户建不建，
        // 不然文件明明有主却无处可放（以前直接报「人员文件夹不见了」，等于白扫一遍）
        item.needs_dir = !dest.join(&dir_name).is_dir();
        item.conflict = !item.needs_dir && dest.join(&dir_name).join(&item.target_name).exists();
        if item.conflict {
            item.note = "目标已有同名文件".into();
        } else if item.needs_dir {
            item.note = if is_new {
                "名单里没有这个人，确认后按文件名新建"
            } else {
                "目标里没有这个人的文件夹"
            }
            .into();
        }
        out.push(item);
    }

    Ok(out)
}

// ---------------------------------------------------------------- 按序号分配

/// 「张三+110101199003074258」→（文件夹名, 姓名）。
/// 姓名和号码分开校验：两段都不许带 \ / : * ? " < > |，也不许再带 + 和 -。
fn parse_manual(line: &str) -> Option<(String, String)> {
    let s = line.trim();
    if s.is_empty() {
        return None;
    }
    let (name, id) = s.split_once('+')?;
    let name = name.trim();
    let id = id.trim();
    if name.is_empty() || id.is_empty() {
        return None;
    }
    if bad_segment(name).is_some() || bad_segment(id).is_some() {
        return None;
    }
    Some((format!("{name}+{id}"), name.to_string()))
}

/// 按序号分配（原「照片分类」）：
/// - `people` 非空 = 用户手输了「姓名+身份证号」清单，就按这串顺序发（名单目录里没有的人会在执行时建文件夹）
/// - `people` 为空 = 用名单目录里的人（`dirs` 为选中的人，空表示全部）
// 参数是照着前端那个表单一一对应的，拆成结构体只会让调用处更难对
#[allow(clippy::too_many_arguments)]
pub fn plan_sequence(
    root: &Path,
    dest: &Path,
    src_dir: &Path,
    dirs: &[String],
    types: &[String],
    people: &[String],
    format: &str,
    picked: &[String],
) -> AppResult<Vec<IntakeItem>> {
    if types.is_empty() {
        return Err(AppError::BadData("先勾几个证件类型，才知道每人分几张".into()));
    }

    // (文件夹名, 姓名)
    let mut targets: Vec<(String, String)> = Vec::new();
    if !people.is_empty() {
        for line in people {
            match parse_manual(line) {
                Some(t) => targets.push(t),
                None => {
                    return Err(AppError::BadData(format!(
                        "这行不是「姓名+身份证号」：{line}"
                    )))
                }
            }
        }
    } else {
        let rep = scan::scan(root)?;
        let mut persons: Vec<&crate::model::Person> = rep
            .persons
            .iter()
            .filter(|p| dirs.is_empty() || dirs.iter().any(|d| d == &p.dir_name))
            .collect();
        // 按传入顺序排（前端传的是当前筛选排序结果）
        if !dirs.is_empty() {
            persons.sort_by_key(|p| dirs.iter().position(|d| d == &p.dir_name).unwrap_or(usize::MAX));
        }
        targets = persons
            .iter()
            .map(|p| (p.dir_name.clone(), p.name.clone()))
            .collect();
    }

    let files = list_images(src_dir, format, picked)?;
    if files.is_empty() && !format.trim().is_empty() {
        return Err(AppError::BadData(format!(
            "源文件夹里没有符合命名格式「{}」的图片",
            format.trim()
        )));
    }
    let per = types.len();
    let mut out = Vec::new();

    for (i, f) in files.iter().enumerate() {
        let target = targets.get(i / per);
        let mut item = IntakeItem {
            src: f.to_string_lossy().to_string(),
            file_name: f
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            person_dir: String::new(),
            person_name: String::new(),
            cert_type: String::new(),
            target_name: String::new(),
            conflict: false,
            needs_dir: false,
            new_person: false,
            note: String::new(),
        };
        match target {
            Some((dir_name, name)) => {
                let t = &types[i % per];
                item.person_dir = dir_name.clone();
                item.person_name = name.clone();
                item.cert_type = t.clone();
                item.target_name = target_name(dir_name, t, f);
                item.needs_dir = !dest.join(dir_name).is_dir();
                item.conflict =
                    !item.needs_dir && dest.join(dir_name).join(&item.target_name).exists();
                if item.conflict {
                    item.note = "目标已有同名文件".into();
                }
            }
            None => {
                item.note = "人已经分完，源目录里还有多余文件".into();
            }
        }
        out.push(item);
    }

    // 人数没填满时给一句总结
    if files.len() < targets.len() * per {
        out.push(IntakeItem {
            src: String::new(),
            file_name: String::new(),
            person_dir: String::new(),
            person_name: String::new(),
            cert_type: String::new(),
            target_name: String::new(),
            conflict: false,
            needs_dir: false,
            new_person: false,
            note: format!(
                "文件不够：{} 人 × {} 张 = {} 张，实际只有 {} 张",
                targets.len(),
                per,
                targets.len() * per,
                files.len()
            ),
        });
    }

    Ok(out)
}

// ---------------------------------------------------------------- 执行

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOpts {
    /// true = 移动；false = 复制（默认）
    #[serde(default)]
    pub move_file: bool,
    /// 目标已有同名文件时怎么办：skip（默认）/ overwrite / copy（改名另存）
    #[serde(default)]
    pub on_conflict: String,
    /// 人员文件夹不存在时要不要建（手输名单时会碰到名单目录里还没有的人）
    #[serde(default)]
    pub create_dirs: bool,
    /// 文件落到哪个根目录；空 = 名单目录
    #[serde(default)]
    pub dest_root: String,
}

/// 「张三.png」→「张三 (2).png」，挑一个还没被占的名字
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 2..1000 {
        let cand = dir.join(format!("{stem} ({n}){ext}"));
        if !cand.exists() {
            return cand;
        }
    }
    dir.join(format!("{stem} (1000){ext}"))
}

pub fn apply(root: &Path, items: &[IntakeItem], opts: &ApplyOpts) -> AppResult<IntakeReport> {
    // 配了目标目录就用它，没配就落回名单目录
    let root = if opts.dest_root.trim().is_empty() {
        root.to_path_buf()
    } else {
        PathBuf::from(opts.dest_root.trim())
    };
    let root = root.as_path();
    let mut done = 0usize;
    let mut skipped = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let strategy = if opts.on_conflict.is_empty() {
        "skip"
    } else {
        opts.on_conflict.as_str()
    };

    for it in items {
        if it.person_dir.is_empty() || it.target_name.is_empty() {
            continue;
        }
        // 这两段会被直接拼进路径，而且 intake_apply 在局域网共享白名单里：
        // 网页端要是传个 "..\..\Windows" 就能往任意目录写文件，先卡住
        if let Err(e) = crate::util::check_segment(&it.person_dir, "人员文件夹名")
            .and_then(|_| crate::util::check_segment(&it.target_name, "目标文件名"))
        {
            failed.push(format!("{}：{e}", it.file_name));
            continue;
        }
        let src = Path::new(&it.src);
        if !src.is_file() {
            failed.push(format!("{}：源文件不见了", it.file_name));
            continue;
        }
        if !crate::util::is_image(&crate::util::ext_of(src)) {
            failed.push(format!("{}：不是图片文件", it.file_name));
            continue;
        }
        let dest_dir = root.join(&it.person_dir);
        if !dest_dir.is_dir() {
            if !opts.create_dirs {
                failed.push(format!("{}：人员文件夹不见了", it.person_name));
                continue;
            }
            // 手输名单里的人可能还没建文件夹，这里补上
            if let Err(e) = std::fs::create_dir_all(&dest_dir) {
                failed.push(format!("{}：建不了文件夹（{e}）", it.person_name));
                continue;
            }
        }
        let mut dest = dest_dir.join(&it.target_name);
        if dest.exists() {
            match strategy {
                "overwrite" => {
                    // 旧文件进回收站而不是直接删：万一后面复制失败，用户还能捞回来
                    if let Err(e) = trash::delete(&dest) {
                        failed.push(format!(
                            "{}：旧文件删不掉（{e}）",
                            it.target_name
                        ));
                        continue;
                    }
                }
                "copy" => dest = free_name(&dest_dir, &it.target_name),
                _ => {
                    skipped += 1;
                    continue;
                }
            }
        }
        let r: std::io::Result<()> = if opts.move_file {
            std::fs::rename(src, &dest).or_else(|_| {
                std::fs::copy(src, &dest).and_then(|_| std::fs::remove_file(src))
            })
        } else {
            std::fs::copy(src, &dest).map(|_| ())
        };
        match r {
            Ok(_) => done += 1,
            Err(e) => failed.push(format!("{}：{e}", it.file_name)),
        }
    }

    Ok(IntakeReport {
        done,
        skipped,
        failed,
    })
}
