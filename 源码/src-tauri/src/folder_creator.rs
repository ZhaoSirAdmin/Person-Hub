//! 文件夹创建（照 V1.0 移植）：Excel 导入 / 缩进树手填两种方式 + 模板 + 目录树 ⇄ Excel。
//!
//! 缩进树解析与层级容错（parse_tree_text / rows_to_tree）在前端 TS 侧实现；
//! 这里负责：模板 JSON 读写、Excel 结构读取、目录树导出 xlsx、批量建目录。
//!
//! 与 V1.0 的一处有意收紧：每一段目录名都过 `util::check_segment`，
//! 带 `..` / 斜杠 / 冒号的一律拒绝（V1.0 靠前端拆好再传，这里不指望调用方干净——
//! 局域网共享页也能走到这些命令）。

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use calamine::{open_workbook_auto, Data, Reader};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::error::{AppError, AppResult};
use crate::excel::cell_text;

const EXCEL_SHEET_NAME: &str = "目录树";
const EXCEL_GUIDE_NAME: &str = "填写说明";
/// 预览最多列这么多条路径
const PREVIEW_LIMIT: usize = 500;

/// Windows 文件名非法字符
fn is_illegal_char(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || (c as u32) < 0x20
}

/// 单元格 → 目录名：strip → 去非法字符 → strip → 去首尾点；洗没了就是空串
pub fn clean_folder_name(raw: &str) -> String {
    let stripped = raw.trim();
    if stripped.is_empty() {
        return String::new();
    }
    let cleaned: String = stripped.chars().filter(|c| !is_illegal_char(*c)).collect();
    cleaned.trim().trim_matches('.').to_string()
}

/// 单元格是否「有值」（空串 / 0 / FALSE 都算没值）
fn is_truthy(c: &Data) -> bool {
    match c {
        Data::Empty => false,
        Data::Bool(b) => *b,
        Data::Int(i) => *i != 0,
        Data::Float(f) => *f != 0.0,
        Data::String(s) => !s.trim().is_empty(),
        _ => true,
    }
}

// ---------------------------------------------------------------- 模板

fn templates_path(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(crate::paths::sub_dir(app, "settings")?.join("folder_templates.json"))
}

/// 宽容读模板：坏文件 / 非对象返回空表；只保留「键非空、值为字符串」的项
#[tauri::command]
pub async fn load_folder_templates(app: AppHandle) -> AppResult<serde_json::Value> {
    crate::error::guard(move || {
        let path = templates_path(&app)?;
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(serde_json::json!({}));
        };
        match serde_json::from_str::<serde_json::Value>(&text) {
            Ok(serde_json::Value::Object(map)) => {
                let mut out = serde_json::Map::new();
                for (k, v) in map {
                    if k.trim().is_empty() {
                        continue;
                    }
                    if let serde_json::Value::String(s) = v {
                        out.insert(k, serde_json::Value::String(s));
                    }
                }
                Ok(serde_json::Value::Object(out))
            }
            _ => Ok(serde_json::json!({})),
        }
    })
    .await
}

#[tauri::command]
pub async fn save_folder_templates(
    app: AppHandle,
    templates: BTreeMap<String, String>,
) -> AppResult<()> {
    crate::error::guard(move || {
        let path = templates_path(&app)?;
        let text = serde_json::to_string_pretty(&templates)
            .map_err(|e| AppError::Other(e.to_string()))?;
        crate::util::write_atomic(&path, text.as_bytes()).map_err(AppError::Io)
    })
    .await
}

// ---------------------------------------------------------------- Excel 方式：读取结构

fn read_folder_excel_impl(path: &str, start_row: usize) -> AppResult<Vec<Vec<String>>> {
    if Path::new(path)
        .extension()
        .map(|e| e.eq_ignore_ascii_case("xls"))
        .unwrap_or(false)
    {
        return Err(AppError::BadData(
            "不支持旧版 .xls 格式，请先用 Excel 打开该文件，另存为 .xlsx 后再试".into(),
        ));
    }
    let mut book = open_workbook_auto(path)
        .map_err(|e| AppError::BadData(format!("失败: {e}")))?;
    let range = book
        .worksheet_range_at(0)
        .ok_or_else(|| AppError::BadData("失败: 工作簿中没有工作表".into()))?
        .map_err(|e| AppError::BadData(format!("失败: {e}")))?;

    // calamine 的范围可能从首个非空行开始，前面补空行对齐（与 openpyxl 从第 1 行起一致）
    let (start_row_idx, _) = range.start().unwrap_or((0, 0));
    let width = range.width();
    let mut values: Vec<Vec<String>> = vec![Vec::new(); start_row_idx as usize];
    for row in range.rows() {
        values.push(
            (0..width)
                .map(|i| row.get(i).map(cell_text).unwrap_or_default())
                .collect(),
        );
    }

    let mut structure: Vec<Vec<String>> = Vec::new();
    for row in values.iter().skip(start_row.saturating_sub(1)) {
        let cleaned: Vec<String> = row.iter().map(|c| clean_folder_name(c)).collect();
        if cleaned.iter().any(|n| !n.is_empty()) {
            structure.push(cleaned);
        }
    }
    if structure.is_empty() {
        return Err(AppError::BadData("Excel中没有找到有效的文件夹名称".into()));
    }
    Ok(structure)
}

/// 从表格读结构：「A列=1级 → B列=2级 → …」，从 start_row 行开始读。
#[tauri::command]
pub async fn read_folder_excel(path: String, start_row: usize) -> AppResult<Vec<Vec<String>>> {
    crate::error::guard(move || read_folder_excel_impl(&path, start_row)).await
}

// ---------------------------------------------------------------- 目录树 ⇄ Excel

#[derive(Serialize)]
pub struct TreeFileRow {
    pub level: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct TreeFileData {
    /// 只有一列名称时：整段文本原样（行首缩进保留），前端直接填回输入框
    pub single_text: Option<String>,
    /// 两列时：原始 (层级, 名称)，由前端 rows_to_tree 还原成缩进树
    pub rows: Vec<TreeFileRow>,
    pub skipped: u32,
}

fn looks_like_header(row: &[Data]) -> bool {
    let first = row.first().map(cell_text).unwrap_or_default();
    matches!(
        first.trim().to_lowercase().as_str(),
        "层级" | "级别" | "层" | "level"
    )
}

fn read_tree_xlsx_impl(path: &str) -> AppResult<TreeFileData> {
    const BAD_FILE: &str = "这个文件读不出来，可能不是 .xlsx 表格，或者已经损坏";
    if Path::new(path)
        .extension()
        .map(|e| e.eq_ignore_ascii_case("xls"))
        .unwrap_or(false)
    {
        return Err(AppError::BadData(
            "不支持旧版 .xls 格式，请先用 Excel 打开该文件，另存为 .xlsx 后再导入".into(),
        ));
    }
    let mut book = open_workbook_auto(path).map_err(|_| AppError::BadData(BAD_FILE.into()))?;
    // 优先「目录树」页，没有就用第一页
    let range = match book.worksheet_range(EXCEL_SHEET_NAME) {
        Ok(r) => r,
        Err(_) => book
            .worksheet_range_at(0)
            .ok_or_else(|| AppError::BadData(BAD_FILE.into()))?
            .map_err(|_| AppError::BadData(BAD_FILE.into()))?,
    };

    let width = range.width();
    let mut values: Vec<Vec<Data>> = Vec::new();
    for row in range.rows() {
        let cells: Vec<Data> = (0..width)
            .map(|i| row.get(i).cloned().unwrap_or(Data::Empty))
            .collect();
        if cells.iter().any(|c| !cell_text(c).trim().is_empty()) {
            values.push(cells);
        }
    }
    if values.first().map(|r| looks_like_header(r)).unwrap_or(false) {
        values.remove(0);
    }
    if values.is_empty() {
        return Err(AppError::BadData(format!(
            "表格里没有内容：请在「{EXCEL_SHEET_NAME}」页填上「层级」「名称」两列"
        )));
    }

    let two_col = values.iter().any(|r| {
        r.get(1)
            .map(|c| !cell_text(c).trim().is_empty())
            .unwrap_or(false)
    });
    if !two_col {
        // 只有一列名称：一行一个照抄（行首手打的空格照样算层级）
        let text = values
            .iter()
            .map(|r| {
                let c0 = r.first().cloned().unwrap_or(Data::Empty);
                match c0 {
                    // Python `str(None)` 的等价：整列只有层级以外的列有内容时会出现
                    Data::Empty => "None".to_string(),
                    _ => cell_text(&c0).trim_end().to_string(),
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        return Ok(TreeFileData {
            single_text: Some(text),
            rows: Vec::new(),
            skipped: 0,
        });
    }

    let mut rows = Vec::new();
    let mut skipped = 0u32;
    for row in &values {
        let name_cell = row.get(1).cloned().unwrap_or(Data::Empty);
        if cell_text(&name_cell).trim().is_empty() {
            // 只填了层级、没填名称的行
            let level_cell = row.first().cloned().unwrap_or(Data::Empty);
            if is_truthy(&level_cell) && !cell_text(&level_cell).trim().is_empty() {
                skipped += 1;
            }
            continue;
        }
        rows.push(TreeFileRow {
            level: row.first().map(cell_text).unwrap_or_default(),
            name: cell_text(&name_cell),
        });
    }
    Ok(TreeFileData {
        single_text: None,
        rows,
        skipped,
    })
}

/// 读回 Excel 里的目录树（只读不建）：单列 → 原文；两列 → 原始层级/名称。
#[tauri::command]
pub async fn read_tree_xlsx(path: String) -> AppResult<TreeFileData> {
    crate::error::guard(move || read_tree_xlsx_impl(&path)).await
}

#[derive(Deserialize)]
pub struct TreeRow {
    pub level: i64,
    pub name: String,
}

fn guide_lines() -> Vec<String> {
    let mut lines: Vec<String> = vec![
        format!("「{EXCEL_SHEET_NAME}」页怎么填："),
        "1. 一行一个文件夹名称。「层级」填数字：1 是最外层，建在目标文件夹下的第一层。"
            .to_string(),
        "2. 层级可以一层一层往下写（1、2、3…），也可以从 3 直接回到 1 另起一棵树。".to_string(),
        "3. 「层级」留空 = 和上一行同级；连着写几个同级目录时省事。".to_string(),
        "4. 跳级（比如 1 后面直接写 3）会自动贴到最近的一级，写错了也不用怕。".to_string(),
        "5. 名称里的 \\ / : * ? \" < > | 会被自动去掉。".to_string(),
        String::new(),
        "示例：".to_string(),
        "层级 | 名称".to_string(),
    ];
    for (level, name) in [
        (1, "文件"),
        (2, "输入"),
        (3, "123"),
        (2, "输出"),
        (1, "输出"),
        (2, "123"),
    ] {
        lines.push(format!("{level:<4} | {name}"));
    }
    lines.push(String::new());
    lines.push(
        "填好后回到程序点「导入 Excel」选这个文件，内容会回到输入框，可以预览、修改、存成模板。"
            .to_string(),
    );
    lines
}

fn export_tree_xlsx_impl(path: &str, rows: &[TreeRow]) -> AppResult<()> {
    use rust_xlsxwriter::{Format, Workbook};

    let mut workbook = Workbook::new();
    let sheet = workbook.add_worksheet();
    sheet
        .set_name(EXCEL_SHEET_NAME)
        .map_err(|e| AppError::Other(e.to_string()))?;
    let bold = Format::new().set_bold();
    sheet
        .write_string_with_format(0, 0, "层级", &bold)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sheet
        .write_string_with_format(0, 1, "名称", &bold)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sheet
        .set_column_width(0, 8.0)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sheet
        .set_column_width(1, 46.0)
        .map_err(|e| AppError::Other(e.to_string()))?;
    for (i, row) in rows.iter().enumerate() {
        let r = (i + 1) as u32;
        sheet
            .write_number(r, 0, row.level as f64)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .write_string(r, 1, &row.name)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }

    let guide = workbook.add_worksheet();
    guide
        .set_name(EXCEL_GUIDE_NAME)
        .map_err(|e| AppError::Other(e.to_string()))?;
    for (i, line) in guide_lines().iter().enumerate() {
        guide
            .write_string(i as u32, 0, line)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    guide
        .set_column_width(0, 76.0)
        .map_err(|e| AppError::Other(e.to_string()))?;

    workbook
        .save(path)
        .map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

/// 把目录树坐标写成表格：「目录树」页（层级/名称）+「填写说明」页。
#[tauri::command]
pub async fn export_tree_xlsx(path: String, rows: Vec<TreeRow>) -> AppResult<()> {
    crate::error::guard(move || export_tree_xlsx_impl(&path, &rows)).await
}

// ---------------------------------------------------------------- 创建

#[derive(Serialize)]
pub struct FolderOutcome {
    pub ok: bool,
    pub message: String,
    pub lines: Vec<String>,
}

/// 把「一行一条路径」展开成「每个文件夹只出现一次」的列表。
///
/// 每行的所有前缀（A、A\B、A\B\C）都收进来，父级永远排在子级前面——
/// 这样 A 列重复出现同一个名字时，只会建一个上级文件夹。
fn unique_folders(structure: &[Vec<String>]) -> Vec<Vec<String>> {
    let mut seen: HashSet<Vec<String>> = HashSet::new();
    let mut out: Vec<Vec<String>> = Vec::new();
    for row in structure {
        let mut prefix: Vec<String> = Vec::new();
        for name in row.iter().filter(|s| !s.is_empty()) {
            prefix.push(name.clone());
            if seen.insert(prefix.clone()) {
                out.push(prefix.clone());
            }
        }
    }
    out
}

fn create_folders_impl(base: &str, structure: &[Vec<String>], dry_run: bool) -> FolderOutcome {
    // 每一段都要是干净的单个名字：带 .. / 斜杠 / 冒号的一律拒绝
    for row in structure {
        for seg in row.iter().filter(|s| !s.is_empty()) {
            if let Err(e) = crate::util::check_segment(seg, "文件夹名称") {
                return FolderOutcome {
                    ok: false,
                    message: e.to_string(),
                    lines: Vec::new(),
                };
            }
        }
    }

    let folders = unique_folders(structure);
    if folders.is_empty() {
        return FolderOutcome {
            ok: false,
            message: "没有找到有效的文件夹名称".to_string(),
            lines: Vec::new(),
        };
    }

    // 预览：按层级缩进画成树，同名的上级只出现一次
    if dry_run {
        let mut lines = Vec::new();
        for (i, path) in folders.iter().enumerate() {
            if i >= PREVIEW_LIMIT {
                lines.push(format!(
                    "… 其余 {} 个文件夹已省略",
                    folders.len() - PREVIEW_LIMIT
                ));
                break;
            }
            let depth = path.len();
            let name = path.last().cloned().unwrap_or_default();
            lines.push(format!("{}{}", "    ".repeat(depth - 1), name));
        }
        return FolderOutcome {
            ok: true,
            message: format!(
                "预览完成：共 {} 个文件夹（同名的上级只算一次）",
                folders.len()
            ),
            lines,
        };
    }

    let mut created = 0usize;
    let mut skipped = 0usize;
    let mut lines = Vec::new();
    for path in &folders {
        let mut full = PathBuf::from(base);
        for seg in path {
            full.push(seg);
        }
        let rel = path.join("\\");
        if full.exists() {
            skipped += 1;
            lines.push(format!("⚠ 已存在: {rel}"));
            continue;
        }
        if let Err(e) = std::fs::create_dir_all(&full) {
            return FolderOutcome {
                ok: false,
                message: format!("失败: {e}"),
                lines,
            };
        }
        created += 1;
        lines.push(format!("✓ 创建: {rel}"));
    }
    FolderOutcome {
        ok: true,
        message: format!("完成！新建 {created} 个文件夹，已存在 {skipped} 个"),
        lines,
    }
}

/// 按结构逐条建目录（dry_run 只算不建）。
#[tauri::command]
pub async fn create_folders(
    base_folder: String,
    structure: Vec<Vec<String>>,
    dry_run: bool,
) -> FolderOutcome {
    crate::error::guard(move || Ok(create_folders_impl(&base_folder, &structure, dry_run)))
        .await
        .unwrap_or_else(|e| FolderOutcome {
            ok: false,
            message: format!("失败: {e}"),
            lines: Vec::new(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_name_strips_illegal_chars_and_dots() {
        assert_eq!(clean_folder_name("  档案<一>  "), "档案一");
        assert_eq!(clean_folder_name(".."), "");
        assert_eq!(clean_folder_name("a..b"), "a..b");
        assert_eq!(clean_folder_name(""), "");
        assert_eq!(clean_folder_name("   "), "");
    }

    #[test]
    fn unique_folders_dedupes_shared_prefixes() {
        let structure = vec![
            vec!["吻戏".into(), "123".into()],
            vec!["吻戏".into(), "12354".into()],
        ];
        let out = unique_folders(&structure);
        assert_eq!(
            out,
            vec![
                vec!["吻戏".to_string()],
                vec!["吻戏".to_string(), "123".to_string()],
                vec!["吻戏".to_string(), "12354".to_string()],
            ]
        );
    }

    #[test]
    fn dry_run_never_touches_disk() {
        let base = std::env::temp_dir().join("zj-folder-dry");
        let _ = std::fs::remove_dir_all(&base);
        let structure = vec![vec!["甲".into(), "乙".into()]];
        let out = create_folders_impl(&base.to_string_lossy(), &structure, true);
        assert!(out.ok);
        assert!(out.message.contains("共 2 个文件夹"));
        assert_eq!(out.lines, vec!["甲".to_string(), "    乙".to_string()]);
        assert!(!base.exists(), "预览不应该建任何目录");
    }

    #[test]
    fn creates_then_skips_existing() {
        let base = std::env::temp_dir().join("zj-folder-create");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let structure = vec![vec!["甲".into(), "乙".into()]];
        let first = create_folders_impl(&base.to_string_lossy(), &structure, false);
        assert!(first.ok, "{}", first.message);
        assert!(first.message.contains("新建 2 个"));
        assert!(base.join("甲").join("乙").is_dir());

        let second = create_folders_impl(&base.to_string_lossy(), &structure, false);
        assert!(second.ok);
        assert!(second.message.contains("已存在 2 个"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn rejects_path_traversal_segments() {
        let base = std::env::temp_dir().join("zj-folder-evil");
        let _ = std::fs::remove_dir_all(&base);
        for evil in ["..", "a/b", "a\\b", "C:"] {
            let out = create_folders_impl(&base.to_string_lossy(), &[vec![evil.to_string()]], false);
            assert!(!out.ok, "「{evil}」应该被拒绝");
            assert!(out.message.contains("不合法") || out.message.contains("不能"));
        }
        assert!(!base.exists());
    }

    #[test]
    fn empty_structure_reports_nothing_found() {
        let out = create_folders_impl(".", &[vec![String::new()]], true);
        assert!(!out.ok);
        assert!(out.message.contains("没有找到有效的文件夹名称"));
    }
}
