//! 证件汇编（移植自《人员管理系统》的「证件处理」模块）
//!
//! 三件事：
//! 1. 证件类型清单（原名 card.txt），一份扁平清单，不分类
//! 2. 映射规则（原名 YingShe.json）：多个来源类型合并成一个显示名，并决定 横向 / 纵向 排版
//! 3. 按人拼 Word：姓名标题 → 每个证件一条小标题 → 图片表格；支持分页、隐藏标题、铺满格子
//!
//! 与原程序的差异（有意的）：
//! - 人员用「姓名+身份证号」文件夹，证件按「解析出的类型」精确匹配，不靠文件名 contains 模糊找
//! - 只有正面没有背面时，仍然把正面放进文档（原版会整条丢掉），缺失交给「检查缺失」提示
//! - 标题样式先用自造样式写进 docx（居中、宋体、加粗、无边框，不依赖本机装没装 Office）；
//!   生成后若开了「启用快捷键绑定」，再由 com::apply_title_styles 按用户给的键套成
//!   WPS / Word 里绑好的样式（键没生效才退回内置「标题 1 / 标题 2」）

use crate::error::{AppError, AppResult};
use crate::paths::sub_dir;
use crate::scan;
use crate::util::write_atomic;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const TYPES_FILE: &str = "card_types.json";
const MAPPING_FILE: &str = "mapping.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CertType {
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MappingRule {
    /// 逗号分隔的来源类型
    pub from: String,
    /// 逗号分隔的显示名（与 from 一一对应）
    pub from_text: String,
    /// row | column
    #[serde(default = "default_layout")]
    pub layout: String,
}

fn default_layout() -> String {
    "column".into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub types: Vec<CertType>,
    pub mapping: Vec<MappingRule>,
    /// 名单里实际出现、但清单里还没有的类型（带分类，用户一键补入）
    pub discovered: Vec<CertType>,
    pub export_dir: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingRow {
    pub dir_name: String,
    pub name: String,
    pub have: usize,
    pub missing: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GenResult {
    pub path: String,
    pub people: usize,
    pub images: usize,
    pub skipped: Vec<String>,
    /// 给人看的一句补充（失败原因等），正常为空
    pub note: String,
    /// 文档里写过的标题（层级 1=姓名 / 2=证件名），生成后套快捷键用
    #[serde(skip)]
    pub titles: std::collections::BTreeMap<String, u8>,
}

fn default_align() -> String {
    "center".to_string()
}

/// 基准清单 = `人员管理系统\data\config\card_tools\card.txt`（43 项，逐字照抄、保持原顺序）
/// 用户改过之后存到 data/resource/card_types.json，以存下来的为准。
const DEFAULT_NAMES: [&str; 43] = [
    "身份证正面",
    "身份证背面",
    "保安员证+资格证",
    "保安员证+等级证",
    "学历",
    "社保",
    "劳动合同",
    "百保盾",
    "保卫管理员",
    "救护技能证",
    "退伍证",
    "消防设施操作员",
    "学士学位证",
    "三级保安员证",
    "驾驶证",
    "建筑物消防员",
    "计算机操作员",
    "安检培训合格证正面",
    "安检培训合格证背面",
    "党员证明材料",
    "计算机调试员四级1",
    "计算机调试员四级2",
    "助理工程师1",
    "助理工程师2",
    "护照",
    "健康证",
    "培训卡",
    "工作经验证明+安检",
    "救护技能证正面",
    "救护技能证背面",
    "应急救援证",
    "警官转业证书",
    "本人照片",
    "保安员证+等级证+人力资源",
    "应急救援证+人力资源",
    "安检培训合格证",
    "消防设施操作员+人力资源",
    "企业人力资源管理师",
    "个人荣誉",
    "残疾人证",
    "校园保安培训合格证",
    "无犯罪证明记录",
    "电子预防接种证",
];

fn default_types() -> Vec<CertType> {
    DEFAULT_NAMES
        .iter()
        .map(|n| CertType {
            name: n.to_string(),
        })
        .collect()
}

/// 默认映射 = 原版 `data/config/card_tools/YingShe.json` 的四条，逐字照抄
fn default_mapping() -> Vec<MappingRule> {
    vec![
        MappingRule {
            from: "身份证正面, 身份证背面".into(),
            from_text: "身份证, 身份证".into(),
            layout: "row".into(),
        },
        MappingRule {
            from: "学历-中专, 学历-大专, 学历-本科".into(),
            from_text: "学历证书, 学历证书, 学历证书".into(),
            layout: "column".into(),
        },
        MappingRule {
            from: "保安员证+资格证".into(),
            from_text: "保安员证".into(),
            layout: "column".into(),
        },
        MappingRule {
            from: "保安员证+等级证".into(),
            from_text: "保安员证".into(),
            layout: "column".into(),
        },
        // 本程序原有的一条：类型清单里「学历」「学士学位证」是分开的两项，
        // 原版那三条「学历-中专/大专/本科」在清单里没有，留着这条免得学历证书丢了
        MappingRule {
            from: "学历, 学士学位证".into(),
            from_text: "学历证书, 学历证书".into(),
            layout: "column".into(),
        },
    ]
}

// ---------------------------------------------------------------- 落盘

fn type_path(app: &tauri::AppHandle) -> AppResult<PathBuf> {
    Ok(sub_dir(app, "resource")?.join(TYPES_FILE))
}

fn mapping_path(app: &tauri::AppHandle) -> AppResult<PathBuf> {
    Ok(sub_dir(app, "resource")?.join(MAPPING_FILE))
}

/// 文件里存的形式：{"schema":2,"types":[...]}
/// schema 2 起才有这个结构；更早的版本存的是裸数组（那份是「内置 + 名单扫出来」的合并结果，
/// 已经不符合 card.txt 基准），直接忽略、回到默认。
#[derive(serde::Serialize, serde::Deserialize)]
struct TypesFile {
    #[serde(default)]
    schema: u32,
    #[serde(default)]
    types: Vec<CertType>,
}

const TYPES_SCHEMA: u32 = 2;

pub fn load_types(app: &tauri::AppHandle) -> Vec<CertType> {
    let p = match type_path(app) {
        Ok(p) => p,
        Err(_) => return default_types(),
    };
    if !p.is_file() {
        return default_types();
    }
    match std::fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice::<TypesFile>(&b).ok())
    {
        Some(f) if f.schema >= TYPES_SCHEMA && !f.types.is_empty() => f.types,
        _ => default_types(),
    }
}

pub fn load_mapping(app: &tauri::AppHandle) -> Vec<MappingRule> {
    let p = match mapping_path(app) {
        Ok(p) => p,
        Err(_) => return default_mapping(),
    };
    if !p.is_file() {
        return default_mapping();
    }
    match std::fs::read(&p)
        .ok()
        .and_then(|b| serde_json::from_slice::<Vec<MappingRule>>(&b).ok())
    {
        Some(v) if !v.is_empty() => v,
        _ => default_mapping(),
    }
}

pub fn save_types(app: &tauri::AppHandle, types: &[CertType]) -> AppResult<()> {
    let p = type_path(app)?;
    let file = TypesFile {
        schema: TYPES_SCHEMA,
        types: types.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&file)
        .map_err(|e| AppError::Other(format!("序列化失败：{e}")))?;
    write_atomic(&p, &bytes).map_err(AppError::Io)
}

/// 给测试用：不依赖 AppHandle 的默认清单
#[cfg(test)]
pub fn load_types_for_test() -> Vec<CertType> {
    default_types()
}

/// 恢复成 card.txt 基准（回到 43 项）
pub fn reset_types(app: &tauri::AppHandle) -> AppResult<Vec<CertType>> {
    let types = default_types();
    save_types(app, &types)?;
    Ok(types)
}

/// 只取基准清单，不落盘。
/// 类型管理弹窗里的「恢复基准」用它：点完只是把清单换回 43 项，点保存才真写。
pub fn base_types() -> Vec<CertType> {
    default_types()
}

pub fn save_mapping(app: &tauri::AppHandle, rules: &[MappingRule]) -> AppResult<()> {
    let p = mapping_path(app)?;
    let bytes = serde_json::to_vec_pretty(rules)
        .map_err(|e| AppError::Other(format!("序列化失败：{e}")))?;
    write_atomic(&p, &bytes).map_err(AppError::Io)
}

pub fn bootstrap(app: &tauri::AppHandle, root: &str) -> AppResult<Bootstrap> {
    let types = load_types(app);
    let mapping = load_mapping(app);

    // 名单里出现的、清单里没有的类型 → 只放「待补」列表，交给用户决定
    let mut discovered: Vec<CertType> = Vec::new();
    if !root.is_empty() && Path::new(root).is_dir() {
        if let Ok(rep) = scan::scan(Path::new(root)) {
            let mut seen: Vec<String> = Vec::new();
            for p in rep.persons.iter() {
                for t in p.types.iter() {
                    if !t.is_empty() && !seen.contains(t) {
                        seen.push(t.clone());
                    }
                }
            }
            // 只统计「名单里有、清单里没有」的类型，交给用户决定要不要补，
            // 不再自动并进清单（否则清单会被名单里的长尾撑成几十项）
            for t in seen {
                if !types.iter().any(|x| x.name == t) {
                    discovered.push(CertType { name: t });
                }
            }
        }
    }
    discovered.sort_by(|a, b| a.name.cmp(&b.name));

    let export_dir = sub_dir(app, "export")?.to_string_lossy().to_string();
    Ok(Bootstrap {
        types,
        mapping,
        discovered,
        export_dir,
    })
}

/// 按 dirs 给的先后把人挑出来：dirs 为空 = 全部（保持扫描顺序）。
///
/// 手动输入姓名时，前端按输入顺序把文件夹名传进 dirs——生成的 Word 里人名顺序
/// 必须跟用户输入一致（第一行的人排第 1），不能按扫描/姓名重排。
/// 同名目录只取第一次出现；dirs 里名单上没有的名字直接跳过。
pub fn pick_in_order<'a>(
    persons: &'a [crate::model::Person],
    dirs: &[String],
) -> Vec<&'a crate::model::Person> {
    if dirs.is_empty() {
        return persons.iter().collect();
    }
    let by_name: std::collections::HashMap<&str, &crate::model::Person> =
        persons.iter().map(|p| (p.dir_name.as_str(), p)).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(dirs.len());
    for d in dirs {
        if let Some(p) = by_name.get(d.as_str()) {
            if seen.insert(p.dir_name.as_str()) {
                out.push(*p);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- 缺失检查

pub fn missing(root: &Path, dirs: &[String], types: &[String]) -> AppResult<Vec<MissingRow>> {
    let rep = scan::scan(root)?;
    let mut out = Vec::new();
    for p in pick_in_order(&rep.persons, dirs) {
        // 带序号的（档案里有「学历1.png」）也算有这个证件，别报「缺学历」
        let missing: Vec<String> = types
            .iter()
            .filter(|t| !has_type(p, t))
            .cloned()
            .collect();
        if missing.is_empty() && p.certs.is_empty() {
            continue;
        }
        out.push(MissingRow {
            dir_name: p.dir_name.clone(),
            name: p.name.clone(),
            have: types.iter().filter(|t| has_type(p, t)).count(),
            missing,
        });
    }
    Ok(out)
}

// ---------------------------------------------------------------- 生成

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenOpts {
    /// 证件表格对齐：center / left / right（设置里选，默认 center）
    #[serde(default = "default_align")]
    pub align: String,
    #[serde(default)]
    pub page_break: bool,
    #[serde(default)]
    pub hide_name: bool,
    #[serde(default)]
    pub fill_cell: bool,
    /// 汉字不使用大纲格式：姓名/证件名照样加粗居中，但不挂 Heading 样式，
    /// Word 导航窗格和自动目录里不会出现它们
    #[serde(default)]
    pub no_outline: bool,
    /// 隐藏人名后的间距：tiny（默认，留 1pt 空段，防相邻表格合并）/ none（完全去掉）
    #[serde(default)]
    pub gap_mode: String,
}

impl GenOpts {
    /// 空字符串按 tiny 算，老配置里没有这个字段也不会突然变样
    fn tiny_gap(&self) -> bool {
        self.gap_mode != "none"
    }
}

struct ParsedRule {
    map: std::collections::HashMap<String, (String, String)>,
}

fn parse_rules(rules: &[MappingRule]) -> ParsedRule {
    let mut map = std::collections::HashMap::new();
    for r in rules {
        let froms: Vec<String> = r
            .from
            .replace('，', ",")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let texts: Vec<String> = r
            .from_text
            .replace('，', ",")
            .split(',')
            .map(|s| s.trim().to_string())
            .collect();
        for (i, f) in froms.iter().enumerate() {
            let text = texts.get(i).cloned().unwrap_or_default();
            map.insert(f.clone(), (text, r.layout.clone()));
        }
    }
    ParsedRule { map }
}

impl ParsedRule {
    fn display(&self, t: &str) -> String {
        match self.map.get(t) {
            Some((text, _)) if !text.is_empty() => text.clone(),
            _ => t.to_string(),
        }
    }
    fn layout_row(&self, t: &str) -> bool {
        matches!(self.map.get(t), Some((_, l)) if l == "row")
    }
}

fn image_cell(
    path: &Path,
    max_w: f64,
    max_h: f64,
    upscale: bool,
) -> crate::docx_min::Cell {
    use std::io::Cursor;

    let name = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();

    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(_) => return crate::docx_min::Cell::Text(format!("（图片无法读取：{name}）")),
    };
    // 按文件内容（魔数）认格式，不信扩展名 —— 名单里真有把 JPEG 存成 .png、
    // 把 PNG 存成 .jpg 的图；按扩展名去解会直接判「图片无法读取」
    let fmt = match image::guess_format(&bytes) {
        Ok(f) => f,
        Err(_) => return crate::docx_min::Cell::Text(format!("（图片无法读取：{name}）")),
    };
    let (px_w, px_h) = match image::ImageReader::with_format(Cursor::new(&bytes), fmt)
        .into_dimensions()
    {
        Ok(d) => d,
        Err(_) => return crate::docx_min::Cell::Text(format!("（图片无法读取：{name}）")),
    };
    if px_w == 0 || px_h == 0 {
        return crate::docx_min::Cell::Text(format!("（图片无法读取：{name}）"));
    }

    // 按 96 DPI 折算英寸，再等比缩到格子内
    let mut w_in = px_w as f64 / 96.0;
    let mut h_in = px_h as f64 / 96.0;
    let mut scale = (max_w / w_in).min(max_h / h_in);
    if !upscale {
        scale = scale.min(1.0);
    }
    w_in *= scale;
    h_in *= scale;

    match fmt {
        // Word 直接认 png / jpeg：原样塞进去；扩展名按真实格式写，不然 Word 也认不出
        image::ImageFormat::Png => crate::docx_min::Cell::Image {
            bytes,
            ext: "png",
            name,
            w_in,
            h_in,
        },
        image::ImageFormat::Jpeg => crate::docx_min::Cell::Image {
            bytes,
            ext: "jpeg",
            name,
            w_in,
            h_in,
        },
        // webp / bmp → png（Word 认不全这些）
        _ => match image::load_from_memory_with_format(&bytes, fmt) {
            Ok(img) => {
                let mut buf: Vec<u8> = Vec::new();
                match img.write_to(&mut Cursor::new(&mut buf), image::ImageFormat::Png) {
                    Ok(_) => crate::docx_min::Cell::Image {
                        bytes: buf,
                        ext: "png",
                        name,
                        w_in,
                        h_in,
                    },
                    Err(_) => crate::docx_min::Cell::Text(format!("（图片无法转换：{name}）")),
                }
            }
            Err(_) => crate::docx_min::Cell::Text(format!("（图片无法读取：{name}）")),
        },
    }
}

enum Op<'a> {
    Heading(String),
    Table { cells: Vec<&'a crate::model::Cert>, row: bool },
    Gap,
}

/// 类型后面是不是「纯数字序号」：`保安员证+资格证2` → Some(2)。
/// 原版 `find_certificate_files` 就是靠这个把同一证件的多张图收在一起。
fn numbered_tail(cert_type: &str, want: &str) -> Option<u64> {
    let rest = cert_type.strip_prefix(want)?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(rest.parse().unwrap_or(0))
}

/// 某个证件类型对应的文件（照原版规则）：
/// 1. 有精确同名的（`…-学历.png`）就**只用**精确的；
/// 2. 否则收「类型 + 纯数字」的那批（`…-学历1.png`、`…-学历2.png`），**按末尾数字排**。
///
/// 按数字排很关键：字符串排会把 10 排在 2 前面，多页证件顺序就乱了。
pub(crate) fn pick_certs<'a>(
    person: &'a crate::model::Person,
    want: &str,
) -> Vec<&'a crate::model::Cert> {
    let mut exact: Vec<&crate::model::Cert> = person
        .certs
        .iter()
        .filter(|c| c.cert_type == want)
        .collect();
    if !exact.is_empty() {
        exact.sort_by(|a, b| a.file_name.cmp(&b.file_name));
        return exact;
    }
    let mut numbered: Vec<(u64, &crate::model::Cert)> = person
        .certs
        .iter()
        .filter_map(|c| numbered_tail(&c.cert_type, want).map(|n| (n, c)))
        .collect();
    numbered.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.file_name.cmp(&b.1.file_name)));
    numbered.into_iter().map(|(_, c)| c).collect()
}

/// 这个人有没有这个证件（含带序号的多张）
fn has_type(person: &crate::model::Person, want: &str) -> bool {
    person.certs.iter().any(|c| {
        c.cert_type == want || numbered_tail(&c.cert_type, want).is_some()
    })
}

/// 先把一个人要写什么算清楚，再落笔——一张图都没有的人不会留下空标题
fn plan_person<'a>(
    person: &'a crate::model::Person,
    types: &[String],
    parsed: &ParsedRule,
    with_titles: bool,
) -> Vec<Op<'a>> {
    let mut ops: Vec<Op<'a>> = Vec::new();

    for t in types {
        let is_back = t.contains("背面") || t.contains("反面");
        if is_back {
            let front = t.replace("背面", "正面").replace("反面", "正面");
            if types.iter().any(|x| x == &front) && has_type(person, &front) {
                continue;
            }
        }

        let files = pick_certs(person, t);
        if files.is_empty() {
            continue;
        }

        if with_titles {
            ops.push(Op::Heading(parsed.display(t)));
        }

        if t.contains("正面") {
            let back_type = t.replace("正面", "背面");
            let back_alt = t.replace("正面", "反面");
            let mut backs = pick_certs(person, &back_type);
            if backs.is_empty() {
                backs = pick_certs(person, &back_alt);
            }

            let n = files.len().max(backs.len());
            for i in 0..n {
                let mut cells: Vec<&crate::model::Cert> = Vec::new();
                if let Some(f) = files.get(i) {
                    cells.push(f);
                }
                if let Some(b) = backs.get(i) {
                    cells.push(b);
                }
                if !cells.is_empty() {
                    ops.push(Op::Table { cells, row: true });
                }
            }
        } else if parsed.layout_row(t) && files.len() > 1 {
            ops.push(Op::Table { cells: files, row: true });
        } else {
            ops.push(Op::Table { cells: files, row: false });
        }

        if with_titles {
            ops.push(Op::Gap);
        }
    }
    ops
}

/// 纯构建：给定输出路径，不碰 app（单测直接调这个）
pub fn build_docx(
    root: &Path,
    dirs: &[String],
    types: &[String],
    rules: &[MappingRule],
    opts: &GenOpts,
    out: &Path,
) -> AppResult<GenResult> {
    let rep = scan::scan(root)?;
    let parsed = parse_rules(rules);
    // 写进文档的标题文本 → 层级（1 姓名 / 2 证件名），生成后据此套快捷键
    let mut titles: std::collections::BTreeMap<String, u8> = std::collections::BTreeMap::new();
    let mut doc = crate::docx_min::DocBuilder::new();
    let mut images = 0usize;
    let mut broken_images = 0usize;
    let mut people = 0usize;
    let mut skipped: Vec<String> = Vec::new();

    // 严格按传入的 dirs 顺序（手动输入姓名的先后），不是扫描/姓名的顺序
    let selected = pick_in_order(&rep.persons, dirs);

    /// 一次最多拼这么多人：每张图都要进内存。
    /// 500 是按「一人 2~3 张、单张 1MB 上下」估的上限（峰值约 1G）；
    /// 再往上要改成边拼边落盘，否则会把内存和 Word 一起拖垮。
    /// 这个检查必须在开始拼之前，放到最后等于没拦。
    const MAX_PEOPLE: usize = 500;
    if selected.len() > MAX_PEOPLE {
        return Err(AppError::BadData(format!(
            "一次最多 {MAX_PEOPLE} 人（当前 {} 人），分两批更稳",
            selected.len()
        )));
    }

    for person in selected.iter() {
        let with_titles = !opts.hide_name;
        let ops = plan_person(person, types, &parsed, with_titles);
        if !ops.iter().any(|o| matches!(o, Op::Table { .. })) {
            skipped.push(person.dir_name.clone());
            continue;
        }

        if opts.page_break && people > 0 {
            doc.request_page_break();
        }
        // 没有标题时，两个人的表格会紧挨着——Word 会把相邻两张表并成一张，
        // 所以留一个 1pt 的空段把它们分开（选了「完全去掉」就不留）
        if !with_titles && !opts.page_break && people > 0 && opts.tiny_gap() {
            doc.tiny_gap();
        }
        if with_titles {
            if opts.no_outline {
                doc.plain_heading(&person.name, 1);
            } else {
                doc.heading(&person.name, 1);
            }
            titles.insert(person.name.clone(), 1u8);
        }

        for op in ops {
            match op {
                Op::Heading(t) => {
                    if opts.no_outline {
                        doc.plain_heading(&t, 2)
                    } else {
                        doc.heading(&t, 2)
                    }
                    titles.insert(t.clone(), 2u8);
                }
                Op::Gap => doc.empty_paragraph(),
                Op::Table { cells, row } => {
                    let max_w = if row { 2.8 } else { 5.8 };
                    let cs: Vec<_> = cells
                        .iter()
                        .map(|c| image_cell(Path::new(&c.path), max_w, 8.0, opts.fill_cell))
                        .collect();
                    // 统计真正嵌进文档的图片，读取失败后变成文字占位的不能算「已生成图片」
                    let good = cs
                        .iter()
                        .filter(|c| matches!(c, crate::docx_min::Cell::Image { .. }))
                        .count();
                    images += good;
                    broken_images += cs.len() - good;
                    if row {
                        doc.table_row(cs, &opts.align);
                    } else {
                        doc.table_column(cs, &opts.align);
                    }
                }
            }
        }
        people += 1;
    }

    if images == 0 {
        let msg = if broken_images > 0 {
            "匹配到的证件图片都读取失败，请检查图片文件是否损坏".into()
        } else {
            "这些人一个证件都没匹配到，换个证件类型或检查名单目录".into()
        };
        return Err(AppError::BadData(msg));
    }

    let note = if broken_images > 0 {
        format!("有 {broken_images} 张图片读取失败，文档里已标出文件名")
    } else {
        String::new()
    };
    doc.save(out)
        .map_err(|e| AppError::Other(format!("写 docx 失败：{e}")))?;

    Ok(GenResult {
        path: out.to_string_lossy().to_string(),
        people,
        images,
        skipped,
        note,
        titles,
    })
}

// ---------------------------------------------------------------- 生成记录

fn records_path(app: &tauri::AppHandle) -> AppResult<PathBuf> {
    Ok(sub_dir(app, "log")?.join("cardgen-records.jsonl"))
}

pub fn load_records(app: &tauri::AppHandle) -> Vec<crate::xlsx_io::GenRecord> {
    let p = match records_path(app) {
        Ok(p) => p,
        Err(_) => return Vec::new(),
    };
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<crate::xlsx_io::GenRecord>(l).ok())
        .collect()
}

fn append_record(app: &tauri::AppHandle, rec: &crate::xlsx_io::GenRecord) {
    let Ok(p) = records_path(app) else { return };
    if let Ok(line) = serde_json::to_string(rec) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
            let _ = writeln!(f, "{line}");
        }
    }
}

pub fn generate(
    app: &tauri::AppHandle,
    root: &Path,
    dirs: &[String],
    types: &[String],
    rules: &[MappingRule],
    opts: &GenOpts,
    out_dir: Option<&Path>,
) -> AppResult<GenResult> {
    generate_impl(app, root, dirs, types, rules, opts, out_dir, true)
}

/// 局域网网页只生成文件：不能在主机上聚焦 WPS / Word、模拟键盘。
pub fn generate_shared(
    app: &tauri::AppHandle,
    root: &Path,
    dirs: &[String],
    types: &[String],
    rules: &[MappingRule],
    opts: &GenOpts,
    out_dir: Option<&Path>,
) -> AppResult<GenResult> {
    generate_impl(app, root, dirs, types, rules, opts, out_dir, false)
}

#[allow(clippy::too_many_arguments)]
fn generate_impl(
    app: &tauri::AppHandle,
    root: &Path,
    dirs: &[String],
    types: &[String],
    rules: &[MappingRule],
    opts: &GenOpts,
    out_dir: Option<&Path>,
    apply_title_hotkeys: bool,
) -> AppResult<GenResult> {
    // 设置里指定了保存位置就用它（不存在就建），没指定就用 data/export
    let export = match out_dir {
        Some(p) if !p.as_os_str().is_empty() => {
            std::fs::create_dir_all(p)
                .map_err(|e| AppError::BadData(format!("建不了保存目录 {}：{e}", p.display())))?;
            p.to_path_buf()
        }
        _ => sub_dir(app, "export")?,
    };
    // 文件名照原版：目录里从「文件1.docx」往下排，已有的跳过
    let mut index = 1u32;
    while export.join(format!("文件{index}.docx")).exists() {
        index += 1;
    }
    let path = export.join(format!("文件{index}.docx"));
    // 对齐以设置为准（设置 → 证件处理 → 证件对齐），面板不再自己决定
    let mut opts2 = opts.clone();
    if let Ok(st) = crate::settings::load(app) {
        if !st.doc_align.trim().is_empty() {
            opts2.align = st.doc_align;
        }
    }
    let mut result = build_docx(root, dirs, types, rules, &opts2, &path)?;
    // 留一条生成记录，供「导出生成记录」用
    append_record(
        app,
        &crate::xlsx_io::GenRecord {
            time: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            file: path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            people: result.people,
            images: result.images,
            types: types.len(),
            page_break: opts.page_break,
            hide_name: opts.hide_name,
        },
    );
    // 套标题样式：把标题段落按用户在「功能」里给的快捷键套样式（键没绑才退回内置标题 1/2）
    #[cfg(windows)]
    {
        let st = crate::settings::load(app).unwrap_or_default();
        if apply_title_hotkeys && st.hotkey_bind && !opts2.no_outline && !result.titles.is_empty() {
            let note = crate::com::apply_title_styles(
                &result.path,
                &result.titles,
                &st.title_key_name,
                &st.title_key_cert,
            );
            if !note.is_empty() {
                result.note = if result.note.is_empty() {
                    note
                } else {
                    format!("{} {}", result.note, note)
                };
            }
        }
    }
    crate::log::line(
        app,
        "INFO",
        &format!(
            "生成证件汇编：{} 人 / {} 张图",
            result.people, result.images
        ),
    );
    Ok(result)
}
