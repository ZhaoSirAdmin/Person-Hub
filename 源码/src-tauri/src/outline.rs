//! 大纲读取（照 V1.0 移植）：读 .docx 的标题层级 / .pdf 的书签树。
//!
//! - .docx：纯 XML 解析（word/document.xml + styles.xml），识别 `w:pPr/w:outlineLvl`、
//!   段落样式映射（outlineLvl 或样式名 Heading/标题N），含表格内段落；序号按三条正则
//!   从标题文本里拆分。
//! - .pdf：读书签树（/Outlines）。按 PyPDF2 `reader.outline` 的拍平顺序复刻——
//!   父项后紧跟子列表，且所有条目最终级别都是 1。
//!
//! 刻意不碰用户已打开的 Office/WPS：V1.0 的 Python 原版会优先走 COM 并在结束时 `Quit()`
//! （连用户正在编辑的文档一起关掉），这里统一走纯解析路径。

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OutlineItem {
    pub level: i64,
    #[serde(default)]
    pub serial: String,
    #[serde(default)]
    pub title: String,
}

// ---------------------------------------------------------------- 序号拆分

/// 样式名/样式 id 里的标题级别：`(?:Heading|标题)\s*(\d)`
fn heading_style_re() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex::RegexBuilder::new(r"(?:Heading|标题)\s*(\d)")
            .case_insensitive(true)
            .build()
            .expect("正则编译失败")
    })
}

/// 标题文本拆序号的三条正则（锚定在开头）
fn serial_res() -> &'static [regex::Regex; 3] {
    static RES: OnceLock<[regex::Regex; 3]> = OnceLock::new();
    RES.get_or_init(|| {
        [
            r"^\s*(\d+(?:[.．\-、]\d+)*)(?:[).、．：:\-\s]+)(.+)$",
            r"^\s*([一二三四五六七八九十百千零〇两]+)[、.．)）]\s*(.+)$",
            r"^\s*(第[一二三四五六七八九十百千零〇两]+[章节篇部分卷])[:：\s\-、．.]*\s*(.+)$",
        ]
        .map(|p| {
            regex::RegexBuilder::new(p)
                .case_insensitive(true)
                .build()
                .expect("正则编译失败")
        })
    })
}

/// 标题 → (序号, 标题)。prefer_serial 来自 Word 的 ListFormat.ListString
/// （空串等价于 None：走正则）。
pub fn split_serial_and_title(text: &str, prefer_serial: Option<&str>) -> (String, String) {
    let raw = text.trim();
    if raw.is_empty() {
        return (String::new(), String::new());
    }
    if let Some(prefer) = prefer_serial {
        if !prefer.is_empty() {
            let serial = prefer.trim().to_string();
            let mut cleaned = raw.to_string();
            if cleaned.starts_with(&serial) {
                cleaned = cleaned[serial.len()..]
                    .trim_start_matches(|c| {
                        matches!(c, ' ' | '.' | '、' | '．' | '。' | ')' | ':' | '：' | '-')
                    })
                    .to_string();
            }
            return (serial, cleaned);
        }
    }
    for re in serial_res() {
        if let Some(c) = re.captures(raw) {
            return (c[1].trim().to_string(), c[2].trim().to_string());
        }
    }
    (String::new(), raw.to_string())
}

// ---------------------------------------------------------------- docx 解析

#[derive(Clone, Copy, PartialEq, Eq)]
enum W {
    P,
    PPr,
    OutlineLvl,
    PStyle,
    T,
    Style,
    Name,
    Other,
}

/// 只认 `w:` 前缀；无前缀的元素也放行，兼容默认命名空间写法。
fn classify(qname: &str) -> W {
    let local = match qname.strip_prefix("w:") {
        Some(rest) => rest,
        None if !qname.contains(':') => qname,
        None => return W::Other,
    };
    match local {
        "p" => W::P,
        "pPr" => W::PPr,
        "outlineLvl" => W::OutlineLvl,
        "pStyle" => W::PStyle,
        "t" => W::T,
        "style" => W::Style,
        "name" => W::Name,
        _ => W::Other,
    }
}

fn attr_val(e: &quick_xml::events::BytesStart, local: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key: &str = attr.key.as_ref();
        let key_local = match key.strip_prefix("w:") {
            Some(rest) => rest,
            None if !key.contains(':') => key,
            None => continue,
        };
        if key_local == local {
            return attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned());
        }
    }
    None
}

fn xml_unescape(raw: &str) -> String {
    match quick_xml::escape::unescape(raw) {
        Ok(v) => v.into_owned(),
        Err(_) => raw.to_string(),
    }
}

/// 预定义实体 / 数字引用
fn resolve_general_ref(name: &str) -> Option<char> {
    match name {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" => return Some('\''),
        _ => {}
    }
    if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    name.strip_prefix('#')
        .and_then(|d| d.parse::<u32>().ok())
        .and_then(char::from_u32)
}

/// styles.xml：段落样式 → 级别。outlineLvl 优先，否则按样式 id/名称里的
/// Heading/标题N 推断。
fn parse_style_heading_map(xml: &str) -> Result<HashMap<String, i64>, String> {
    struct StyleState {
        sid: String,
        name: Option<String>,
        lvl: Option<String>,
    }

    fn apply_lvl(e: &quick_xml::events::BytesStart, stack: &[W], st: &mut StyleState) {
        if stack.last() == Some(&W::PPr)
            && stack.len() >= 2
            && stack[stack.len() - 2] == W::Style
        {
            st.lvl = attr_val(e, "val");
        }
    }

    let mut map = HashMap::new();
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut stack: Vec<W> = Vec::new();
    let mut cur: Option<StyleState> = None;

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(e)) => {
                let cls = classify(e.name().as_ref());
                if cls == W::Style {
                    if attr_val(&e, "type").as_deref() == Some("paragraph") {
                        cur = Some(StyleState {
                            sid: attr_val(&e, "styleId").unwrap_or_default(),
                            name: None,
                            lvl: None,
                        });
                    }
                } else if let Some(st) = cur.as_mut() {
                    if cls == W::Name && stack.last() == Some(&W::Style) {
                        st.name = Some(attr_val(&e, "val").unwrap_or_default());
                    } else if cls == W::OutlineLvl {
                        apply_lvl(&e, &stack, st);
                    }
                }
                stack.push(cls);
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                let cls = classify(e.name().as_ref());
                if cls == W::OutlineLvl {
                    if let Some(st) = cur.as_mut() {
                        apply_lvl(&e, &stack, st);
                    }
                } else if cls == W::Name {
                    // `<w:name w:val="标题 3"/>` 几乎总是自闭合的，只在 Start 里处理会漏读，
                    // 样式名里的 Heading/标题N 就推断不出来了
                    if let Some(st) = cur.as_mut() {
                        if stack.last() == Some(&W::Style) {
                            st.name = Some(attr_val(&e, "val").unwrap_or_default());
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::End(_)) => {
                if stack.pop() == Some(W::Style) {
                    if let Some(st) = cur.take() {
                        let mut level = st
                            .lvl
                            .as_deref()
                            .and_then(|v| v.trim().parse::<i64>().ok())
                            .map(|v| v + 1);
                        if level.is_none() {
                            for cand in [st.sid.as_str(), st.name.as_deref().unwrap_or("")] {
                                if let Some(m) = heading_style_re().captures(cand) {
                                    if let Ok(n) = m[1].parse::<i64>() {
                                        level = Some(n);
                                        break;
                                    }
                                }
                            }
                        }
                        if let Some(l) = level {
                            if l != 0 {
                                map.insert(st.sid, l);
                            }
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("解析文档失败：{e}")),
        }
    }
    Ok(map)
}

/// document.xml → 大纲条目（level > 0 且文本非空）
fn parse_docx_paragraphs(
    xml: &str,
    heading_map: &HashMap<String, i64>,
    progress: &mut dyn FnMut(u32),
) -> Result<Vec<OutlineItem>, String> {
    struct PFrame {
        depth: usize,
        dir_level: Option<i64>,
        style_id: Option<String>,
        text: String,
    }

    fn apply_frame_attr(e: &quick_xml::events::BytesStart, cls: W, stack: &[W], f: &mut PFrame) {
        if stack.last() != Some(&W::PPr) || stack.len() < 2 || stack[stack.len() - 2] != W::P {
            return;
        }
        if f.depth != stack.len() - 1 {
            return;
        }
        if cls == W::OutlineLvl {
            f.dir_level = attr_val(e, "val")
                .and_then(|v| v.trim().parse::<i64>().ok())
                .map(|v| v + 1);
        } else {
            f.style_id = attr_val(e, "val");
        }
    }

    let total_len = xml.len().max(1);
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut stack: Vec<W> = Vec::new();
    let mut frames: Vec<PFrame> = Vec::new();
    let mut results: Vec<OutlineItem> = Vec::new();
    let mut seen = 0usize;

    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(e)) => {
                let cls = classify(e.name().as_ref());
                if cls == W::P {
                    frames.push(PFrame {
                        depth: stack.len() + 1,
                        dir_level: None,
                        style_id: None,
                        text: String::new(),
                    });
                } else if cls == W::OutlineLvl || cls == W::PStyle {
                    if let Some(f) = frames.last_mut() {
                        apply_frame_attr(&e, cls, &stack, f);
                    }
                }
                stack.push(cls);
            }
            Ok(quick_xml::events::Event::Empty(e)) => {
                let cls = classify(e.name().as_ref());
                if (cls == W::OutlineLvl || cls == W::PStyle) && frames.last_mut().is_some() {
                    if let Some(f) = frames.last_mut() {
                        apply_frame_attr(&e, cls, &stack, f);
                    }
                }
            }
            Ok(quick_xml::events::Event::Text(t)) => {
                if stack.last() == Some(&W::T) {
                    let text = xml_unescape(t.as_ref());
                    for f in frames.iter_mut() {
                        f.text.push_str(&text);
                    }
                }
            }
            Ok(quick_xml::events::Event::CData(t)) => {
                if stack.last() == Some(&W::T) {
                    let text: &str = t.as_ref();
                    for f in frames.iter_mut() {
                        f.text.push_str(text);
                    }
                }
            }
            Ok(quick_xml::events::Event::GeneralRef(r)) => {
                if stack.last() == Some(&W::T) {
                    if let Some(c) = resolve_general_ref(r.as_ref()) {
                        for f in frames.iter_mut() {
                            f.text.push(c);
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::End(_)) => {
                if stack.pop() == Some(W::P) {
                    if let Some(frame) = frames.pop() {
                        seen += 1;
                        if seen % 50 == 0 {
                            let pct = (reader.buffer_position() as usize * 100) / total_len;
                            progress(pct.min(100) as u32);
                        }
                        let mut level = frame.dir_level.unwrap_or(0);
                        if level == 0 {
                            if let Some(sid) = frame.style_id.as_deref() {
                                level = *heading_map.get(sid).unwrap_or(&0);
                            }
                        }
                        if level > 0 {
                            let text = frame.text.trim();
                            if !text.is_empty() {
                                let (serial, title) = split_serial_and_title(text, None);
                                results.push(OutlineItem {
                                    level,
                                    serial,
                                    title,
                                });
                            }
                        }
                    }
                }
            }
            Ok(quick_xml::events::Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("解析文档失败：{e}")),
        }
    }
    Ok(results)
}

fn read_zip_string(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut file = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn package_not_found(path: &str) -> String {
    format!("这个文件打不开：{path}（可能不是 .docx 或已损坏）")
}

/// .docx 大纲（纯 XML 路径）
pub fn read_docx_outline(
    path: &str,
    progress: &mut dyn FnMut(u32),
) -> Result<Vec<OutlineItem>, String> {
    let file = std::fs::File::open(path).map_err(|_| package_not_found(path))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|_| package_not_found(path))?;
    let doc_xml =
        read_zip_string(&mut zip, "word/document.xml").ok_or_else(|| package_not_found(path))?;
    let styles_xml = read_zip_string(&mut zip, "word/styles.xml");
    let heading_map = match styles_xml.as_deref() {
        Some(xml) => parse_style_heading_map(xml)?,
        None => HashMap::new(),
    };
    parse_docx_paragraphs(&doc_xml, &heading_map, progress)
}

// ---------------------------------------------------------------- PDF 书签

/// PDFDocEncoding 表（未定义位为 U+FFFD）
const PDFDOC_ENCODING: [char; 256] = [
    '\u{0}', '\u{1}', '\u{2}', '\u{3}', '\u{4}', '\u{5}', '\u{6}', '\u{7}', '\u{8}', '\u{9}',
    '\u{a}', '\u{b}', '\u{c}', '\u{d}', '\u{e}', '\u{f}', '\u{10}', '\u{11}', '\u{12}', '\u{13}',
    '\u{14}', '\u{15}', '\u{fffd}', '\u{17}', '\u{2d8}', '\u{2c7}', '\u{2c6}', '\u{2d9}', '\u{2dd}',
    '\u{2db}', '\u{2da}', '\u{2dc}', '\u{20}', '\u{21}', '\u{22}', '\u{23}', '\u{24}', '\u{25}',
    '\u{26}', '\u{27}', '\u{28}', '\u{29}', '\u{2a}', '\u{2b}', '\u{2c}', '\u{2d}', '\u{2e}',
    '\u{2f}', '\u{30}', '\u{31}', '\u{32}', '\u{33}', '\u{34}', '\u{35}', '\u{36}', '\u{37}',
    '\u{38}', '\u{39}', '\u{3a}', '\u{3b}', '\u{3c}', '\u{3d}', '\u{3e}', '\u{3f}', '\u{40}',
    '\u{41}', '\u{42}', '\u{43}', '\u{44}', '\u{45}', '\u{46}', '\u{47}', '\u{48}', '\u{49}',
    '\u{4a}', '\u{4b}', '\u{4c}', '\u{4d}', '\u{4e}', '\u{4f}', '\u{50}', '\u{51}', '\u{52}',
    '\u{53}', '\u{54}', '\u{55}', '\u{56}', '\u{57}', '\u{58}', '\u{59}', '\u{5a}', '\u{5b}',
    '\u{5c}', '\u{5d}', '\u{5e}', '\u{5f}', '\u{60}', '\u{61}', '\u{62}', '\u{63}', '\u{64}',
    '\u{65}', '\u{66}', '\u{67}', '\u{68}', '\u{69}', '\u{6a}', '\u{6b}', '\u{6c}', '\u{6d}',
    '\u{6e}', '\u{6f}', '\u{70}', '\u{71}', '\u{72}', '\u{73}', '\u{74}', '\u{75}', '\u{76}',
    '\u{77}', '\u{78}', '\u{79}', '\u{7a}', '\u{7b}', '\u{7c}', '\u{7d}', '\u{7e}', '\u{fffd}',
    '\u{2022}', '\u{2020}', '\u{2021}', '\u{2026}', '\u{2014}', '\u{2013}', '\u{192}', '\u{2044}',
    '\u{2039}', '\u{203a}', '\u{2212}', '\u{2030}', '\u{201e}', '\u{201c}', '\u{201d}', '\u{2018}',
    '\u{2019}', '\u{201a}', '\u{2122}', '\u{fb01}', '\u{fb02}', '\u{141}', '\u{152}', '\u{160}',
    '\u{178}', '\u{17d}', '\u{131}', '\u{142}', '\u{153}', '\u{161}', '\u{17e}', '\u{fffd}',
    '\u{20ac}', '\u{a1}', '\u{a2}', '\u{a3}', '\u{a4}', '\u{a5}', '\u{a6}', '\u{a7}', '\u{a8}',
    '\u{a9}', '\u{aa}', '\u{ab}', '\u{ac}', '\u{fffd}', '\u{ae}', '\u{af}', '\u{b0}', '\u{b1}',
    '\u{b2}', '\u{b3}', '\u{b4}', '\u{b5}', '\u{b6}', '\u{b7}', '\u{b8}', '\u{b9}', '\u{ba}',
    '\u{bb}', '\u{bc}', '\u{bd}', '\u{be}', '\u{bf}', '\u{c0}', '\u{c1}', '\u{c2}', '\u{c3}',
    '\u{c4}', '\u{c5}', '\u{c6}', '\u{c7}', '\u{c8}', '\u{c9}', '\u{ca}', '\u{cb}', '\u{cc}',
    '\u{cd}', '\u{ce}', '\u{cf}', '\u{d0}', '\u{d1}', '\u{d2}', '\u{d3}', '\u{d4}', '\u{d5}',
    '\u{d6}', '\u{d7}', '\u{d8}', '\u{d9}', '\u{da}', '\u{db}', '\u{dc}', '\u{dd}', '\u{de}',
    '\u{df}', '\u{e0}', '\u{e1}', '\u{e2}', '\u{e3}', '\u{e4}', '\u{e5}', '\u{e6}', '\u{e7}',
    '\u{e8}', '\u{e9}', '\u{ea}', '\u{eb}', '\u{ec}', '\u{ed}', '\u{ee}', '\u{ef}', '\u{f0}',
    '\u{f1}', '\u{f2}', '\u{f3}', '\u{f4}', '\u{f5}', '\u{f6}', '\u{f7}', '\u{f8}', '\u{f9}',
    '\u{fa}', '\u{fb}', '\u{fc}', '\u{fd}', '\u{fe}', '\u{ff}',
];

/// PDF 文本串：UTF-16BE BOM → UTF-16，否则 PDFDocEncoding。
fn decode_pdf_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        if let Ok(s) = String::from_utf16(&units) {
            return s;
        }
    }
    bytes.iter().map(|&b| PDFDOC_ENCODING[b as usize]).collect()
}

fn pdf_object_text(obj: &lopdf::Object) -> Option<String> {
    match obj {
        lopdf::Object::String(bytes, _) => Some(decode_pdf_string(bytes)),
        lopdf::Object::Name(name) => Some(format!("/{}", String::from_utf8_lossy(name))),
        lopdf::Object::Integer(i) => Some(i.to_string()),
        lopdf::Object::Real(r) => Some(r.to_string()),
        lopdf::Object::Boolean(b) => Some(if *b { "True" } else { "False" }.to_string()),
        _ => None,
    }
}

enum Flat {
    Item(String),
    Sub(Vec<Flat>),
}

/// 拍平书签树：父项先出，其后紧跟非空的子列表，然后才是下一个兄弟。
fn collect_pdf_nodes<'a>(
    doc: &'a lopdf::Document,
    mut cur: Option<&'a lopdf::Object>,
    out: &mut Vec<Flat>,
) -> Result<(), lopdf::Error> {
    while let Some(obj) = cur {
        let (_, node) = doc.dereference(obj)?;
        let dict = node.as_dict()?;
        let title = match dict.get(b"Title") {
            Ok(t) => {
                let (_, t) = doc.dereference(t)?;
                pdf_object_text(t).unwrap_or_default()
            }
            Err(_) => String::new(),
        };
        out.push(Flat::Item(title));
        if let Ok(child) = dict.get(b"First") {
            let (_, child) = doc.dereference(child)?;
            let mut sub = Vec::new();
            collect_pdf_nodes(doc, Some(child), &mut sub)?;
            if !sub.is_empty() {
                out.push(Flat::Sub(sub));
            }
        }
        cur = dict.get(b"Next").ok();
    }
    Ok(())
}

fn walk_pdf_flat(items: &[Flat], level: i64, results: &mut Vec<OutlineItem>) {
    for item in items {
        match item {
            // 嵌套列表仍按同一层级递归（因此最终级别恒为 1，与 V1.0 / PyPDF2 一致）
            Flat::Sub(sub) => walk_pdf_flat(sub, level, results),
            Flat::Item(title) => {
                let text = title.trim();
                if !text.is_empty() {
                    let (serial, clean) = split_serial_and_title(text, None);
                    results.push(OutlineItem {
                        level: level.max(1),
                        serial,
                        title: clean,
                    });
                }
            }
        }
    }
}

pub fn read_pdf_outline(path: &str) -> Result<Vec<OutlineItem>, String> {
    let doc = lopdf::Document::load(path).map_err(|e| e.to_string())?;
    let mut flat: Vec<Flat> = Vec::new();
    // 书签结构读取出错时吞掉错误 → 空结果（与 V1.0 一致）
    let extracted = (|| -> Result<(), lopdf::Error> {
        let catalog = doc.catalog()?;
        let (_, outlines) = doc.dereference(catalog.get(b"Outlines")?)?;
        let outlines = outlines.as_dict()?;
        let (_, first) = doc.dereference(outlines.get(b"First")?)?;
        collect_pdf_nodes(&doc, Some(first), &mut flat)
    })();
    if extracted.is_err() {
        return Ok(Vec::new());
    }
    let mut results = Vec::new();
    walk_pdf_flat(&flat, 1, &mut results);
    Ok(results)
}

// ---------------------------------------------------------------- 结果展示

pub fn rows_to_tsv(results: &[OutlineItem]) -> String {
    let mut lines: Vec<String> = vec!["级别\t标题".to_string()];
    for item in results {
        lines.push(format!("{}\t{}", item.level, item.title));
    }
    lines.join("\r\n")
}

pub fn preview_text(results: &[OutlineItem], limit: usize) -> String {
    let mut lines: Vec<String> = Vec::new();
    for (i, item) in results.iter().enumerate() {
        if i >= limit {
            lines.push(format!("… 其余 {} 条已省略", results.len() - limit));
            break;
        }
        let level = item.level.max(1);
        let head = if item.serial.is_empty() {
            String::new()
        } else {
            format!("{} ", item.serial)
        };
        lines.push(format!(
            "{}{}{}",
            "    ".repeat((level - 1) as usize),
            head,
            item.title
        ));
    }
    lines.join("\n")
}

/// 读取完成后预览区展示的文本（空结果提示 / 统计 + 缩进预览）
pub fn result_text(results: &[OutlineItem]) -> String {
    if results.is_empty() {
        return "没有读到任何大纲标题。\n（Word 需要有标题样式/大纲级别，PDF 需要有书签）"
            .to_string();
    }
    let mut levels: BTreeMap<i64, usize> = BTreeMap::new();
    for item in results {
        *levels.entry(item.level).or_insert(0) += 1;
    }
    let stat = levels
        .iter()
        .map(|(k, v)| format!("{}级 {} 条", k, v))
        .collect::<Vec<_>>()
        .join("、");
    format!(
        "共 {} 条大纲（{}）\n{}\n{}",
        results.len(),
        stat,
        "=".repeat(40),
        preview_text(results, 400)
    )
}

// ---------------------------------------------------------------- 入口 / 命令

pub fn read_outline_core(
    path: &str,
    progress: &mut dyn FnMut(u32),
) -> Result<Vec<OutlineItem>, String> {
    let ext = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let result = match ext.as_str() {
        "docx" => read_docx_outline(path, progress),
        "pdf" => read_pdf_outline(path),
        _ => return Err("仅支持 .docx 和 .pdf 文件".to_string()),
    };
    if result.is_ok() {
        progress(100);
    }
    result
}

#[derive(Serialize)]
pub struct OutlineReadResult {
    pub results: Vec<OutlineItem>,
    pub shown: String,
    pub tsv: String,
}

#[tauri::command]
pub async fn read_outline(app: tauri::AppHandle, path: String) -> AppResult<OutlineReadResult> {
    use tauri::Emitter;

    let path = path.trim().to_string();
    if path.is_empty() {
        return Err(AppError::BadData("请先选择文件！".into()));
    }
    if !Path::new(&path).exists() {
        return Err(AppError::NotFound("文件不存在！".into()));
    }
    let ext = Path::new(&path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext != "docx" && ext != "pdf" {
        return Err(AppError::BadData("仅支持 .docx 和 .pdf 文件！".into()));
    }

    crate::error::guard(move || {
        let mut progress = |p: u32| {
            let _ = app.emit("outline-progress", p);
        };
        let results = read_outline_core(&path, &mut progress).map_err(AppError::BadData)?;
        Ok(OutlineReadResult {
            shown: result_text(&results),
            tsv: rows_to_tsv(&results),
            results,
        })
    })
    .await
}

/// 导出为 xlsx（级别 / 标题，级别按文本写入），重名自动加序号。
#[tauri::command]
pub async fn export_outline_xlsx(dir: String, results: Vec<OutlineItem>) -> AppResult<String> {
    crate::error::guard(move || {
        use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook};

        let dir_path = std::path::PathBuf::from(&dir);
        if !dir_path.is_dir() {
            return Err(AppError::NotFound("保存目录不存在".into()));
        }
        let mut file_path = dir_path.join("大纲读取结果.xlsx");
        let mut counter = 0;
        while file_path.exists() {
            counter += 1;
            file_path = dir_path.join(format!("大纲读取结果-{counter}.xlsx"));
        }

        let fmt = Format::new()
            .set_border(FormatBorder::Thin)
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter)
            .set_text_wrap();

        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet
            .set_name("大纲结果")
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .write_string_with_format(0, 0, "级别", &fmt)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .write_string_with_format(0, 1, "标题", &fmt)
            .map_err(|e| AppError::Other(e.to_string()))?;
        for (i, item) in results.iter().enumerate() {
            let row = (i + 1) as u32;
            sheet
                .write_string_with_format(row, 0, item.level.to_string(), &fmt)
                .map_err(|e| AppError::Other(e.to_string()))?;
            sheet
                .write_string_with_format(row, 1, &item.title, &fmt)
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        sheet
            .set_column_width_pixels(0, 70)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .set_column_width_pixels(1, 420)
            .map_err(|e| AppError::Other(e.to_string()))?;

        workbook
            .save(&file_path)
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(crate::tools::to_win_style(&file_path.to_string_lossy()))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_arabic_serial() {
        let (s, t) = split_serial_and_title("1.2 总体要求", None);
        assert_eq!(s, "1.2");
        assert_eq!(t, "总体要求");
    }

    #[test]
    fn splits_chinese_serial() {
        let (s, t) = split_serial_and_title("一、项目背景", None);
        assert_eq!(s, "一");
        assert_eq!(t, "项目背景");
    }

    #[test]
    fn splits_chapter_word() {
        let (s, t) = split_serial_and_title("第三章 人员管理", None);
        assert_eq!(s, "第三章");
        assert_eq!(t, "人员管理");
    }

    #[test]
    fn keeps_plain_title_whole() {
        let (s, t) = split_serial_and_title("总体要求", None);
        assert_eq!(s, "");
        assert_eq!(t, "总体要求");
    }

    #[test]
    fn prefers_list_format_serial() {
        let (s, t) = split_serial_and_title("1.2 总体要求", Some("1.2"));
        assert_eq!(s, "1.2");
        assert_eq!(t, "总体要求");
    }

    #[test]
    fn empty_text_yields_empty_pair() {
        let (s, t) = split_serial_and_title("   ", None);
        assert!(s.is_empty() && t.is_empty());
    }

    #[test]
    fn result_text_reports_empty() {
        assert!(result_text(&[]).contains("没有读到任何大纲标题"));
    }

    #[test]
    fn result_text_counts_levels() {
        let items = vec![
            OutlineItem {
                level: 1,
                serial: "1".into(),
                title: "甲".into(),
            },
            OutlineItem {
                level: 2,
                serial: String::new(),
                title: "乙".into(),
            },
        ];
        let text = result_text(&items);
        assert!(text.contains("共 2 条大纲"));
        assert!(text.contains("1级 1 条"));
        assert!(text.contains("2级 1 条"));
        assert_eq!(rows_to_tsv(&items), "级别\t标题\r\n1\t甲\r\n2\t乙");
    }

    #[test]
    fn preview_indents_by_level() {
        let items = vec![
            OutlineItem {
                level: 1,
                serial: String::new(),
                title: "甲".into(),
            },
            OutlineItem {
                level: 2,
                serial: String::new(),
                title: "乙".into(),
            },
        ];
        let text = preview_text(&items, 10);
        assert_eq!(text, "甲\n    乙");
    }

    #[test]
    fn rejects_unsupported_extension() {
        let err = read_outline_core("x.txt", &mut |_| {}).unwrap_err();
        assert!(err.contains("仅支持"));
    }

    #[test]
    fn docx_paragraphs_read_outline_level() {
        // 直接喂 document.xml 片段：段落自带 w:outlineLvl（0 起算，+1 后是 1/2 级）
        let xml = r#"<w:document xmlns:w="x"><w:body>
            <w:p><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:r><w:t>一、项目背景</w:t></w:r></w:p>
            <w:p><w:pPr><w:outlineLvl w:val="1"/></w:pPr><w:r><w:t>1.1 现状</w:t></w:r></w:p>
            <w:p><w:r><w:t>正文段落，不该出现在大纲里</w:t></w:r></w:p>
        </w:body></w:document>"#;
        let mut hits = Vec::new();
        let items = parse_docx_paragraphs(xml, &HashMap::new(), &mut |p| hits.push(p)).unwrap();
        assert_eq!(items.len(), 2, "只应读到两条标题：{items:?}");
        assert_eq!(items[0].level, 1);
        assert_eq!(items[0].serial, "一");
        assert_eq!(items[0].title, "项目背景");
        assert_eq!(items[1].level, 2);
        assert_eq!(items[1].serial, "1.1");
        assert_eq!(items[1].title, "现状");
    }

    #[test]
    fn docx_paragraphs_fall_back_to_style_map() {
        // 段落没有 outlineLvl，靠样式 id → 级别
        let xml = r#"<w:document xmlns:w="x"><w:body>
            <w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>二级标题</w:t></w:r></w:p>
        </w:body></w:document>"#;
        let mut map = HashMap::new();
        map.insert("Heading2".to_string(), 2i64);
        let items = parse_docx_paragraphs(xml, &map, &mut |_| {}).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].level, 2);
        assert_eq!(items[0].title, "二级标题");
    }

    #[test]
    fn style_map_reads_outline_level_and_name() {
        let styles = r#"<w:styles xmlns:w="x">
            <w:style w:type="paragraph" w:styleId="S1">
              <w:name w:val="标题 3"/>
              <w:pPr><w:outlineLvl w:val="2"/></w:pPr>
            </w:style>
            <w:style w:type="paragraph" w:styleId="S2">
              <w:name w:val="Heading 4"/>
            </w:style>
            <w:style w:type="character" w:styleId="S3"><w:name w:val="强调"/></w:style>
        </w:styles>"#;
        let map = parse_style_heading_map(styles).unwrap();
        assert_eq!(map.get("S1"), Some(&3), "outlineLvl 0 起算，+1");
        assert_eq!(map.get("S2"), Some(&4), "样式名里的 Heading 4");
        assert!(!map.contains_key("S3"), "字符样式不算段落标题");
    }

    #[test]
    fn docx_outline_reads_real_file() {
        // 用项目自带的 docx 生成器造一份真文件，确认能解 zip 并读到段落
        let dir = std::env::temp_dir().join("zj-outline-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.docx");
        let mut b = crate::docx_min::DocBuilder::new();
        b.plain_heading("一、项目背景", 1);
        b.plain_heading("1.1 现状", 2);
        b.empty_paragraph();
        b.save(&path).unwrap();
        let mut hits = Vec::new();
        // 生成器用的是自造样式（无 outlineLvl、名字也不含 Heading/标题），
        // 所以这里只断言「能打开、能解析、不报错」，条目数由上面两个单测覆盖
        let items = read_outline_core(&path.to_string_lossy(), &mut |p| hits.push(p)).unwrap();
        assert!(hits.contains(&100));
        assert!(items.len() <= 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
