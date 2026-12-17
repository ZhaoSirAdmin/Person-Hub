//! 工具模块（照 V1.0 移植）：文件扫描、表名读取、通用导出、换行替换预设。
//!
//! 都是「读 → 预览 → 复制 / 导出」的只读工具，不碰用户已打开的 Office/WPS 进程。
//! 路径一律由界面选（对话框 / 拖放），这里不做目录白名单——桌面端是用户自己的机器，
//! 局域网共享页那边另有 `share::classify` 把这些命令挡在外面。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use calamine::{open_workbook_auto, Reader};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};

/// 路径统一成 Windows 反斜杠风格（界面上显示 / 复制出来都一致）
pub fn to_win_style(path: &str) -> String {
    path.replace('/', "\\")
}

// ---------------------------------------------------------------- 文件扫描

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScanItem {
    pub level: u32,
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub item_type: String,
}

/// 递归列目录：文件夹先于其内容，深度优先。
/// 无权限 / 目录中途消失：跳过（与 V1.0、Python 版一致，不整个失败）。
fn scan_dir(app: &AppHandle, dir: &Path, level: u32, out: &mut Vec<ScanItem>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let items: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    let total = items.len();
    for (i, item_path) in items.iter().enumerate() {
        // 空目录时 total = 0，checked_div 直接给 None，不用自己先判一次
        if let Some(pct) = (i * 100).checked_div(total) {
            let _ = app.emit("file-scan-progress", pct as u32);
        }
        let name = item_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let is_dir = item_path.is_dir();
        out.push(ScanItem {
            level: level + 1,
            name,
            path: item_path.to_string_lossy().to_string(),
            item_type: if is_dir { "folder" } else { "file" }.to_string(),
        });
        if is_dir {
            scan_dir(app, item_path, level + 1, out);
        }
    }
}

#[tauri::command]
pub async fn scan_files(app: AppHandle, path: String) -> AppResult<Vec<ScanItem>> {
    if !Path::new(&path).exists() {
        return Err(AppError::NotFound("路径不存在".into()));
    }
    crate::error::guard(move || {
        let mut out = Vec::new();
        scan_dir(&app, Path::new(&path), 0, &mut out);
        Ok(out)
    })
    .await
}

/// 目录里挑一个不重名的文件名：`stem.xlsx` → `stem-1.xlsx` → `stem-2.xlsx`…
fn unique_path(dir: &Path, stem: &str) -> PathBuf {
    let mut p = dir.join(format!("{stem}.xlsx"));
    let mut n = 0;
    while p.exists() {
        n += 1;
        p = dir.join(format!("{stem}-{n}.xlsx"));
    }
    p
}

/// 扫描结果 → xlsx（完整路径 / 文件名 / 类型），重名自动加序号。
#[tauri::command]
pub async fn export_scan_xlsx(dir: String, items: Vec<ScanItem>) -> AppResult<String> {
    crate::error::guard(move || {
        use rust_xlsxwriter::Workbook;

        let dir_path = PathBuf::from(&dir);
        if !dir_path.is_dir() {
            return Err(AppError::NotFound("保存目录不存在".into()));
        }
        let file_path = unique_path(&dir_path, "文件扫描结果");

        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet
            .set_name("扫描结果")
            .map_err(|e| AppError::Other(e.to_string()))?;
        for (col, title) in ["完整路径", "文件名", "类型"].iter().enumerate() {
            sheet
                .write_string(0, col as u16, *title)
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        for (row, item) in items.iter().enumerate() {
            let r = (row + 1) as u32;
            sheet
                .write_string(r, 0, &item.path)
                .map_err(|e| AppError::Other(e.to_string()))?;
            sheet
                .write_string(r, 1, &item.name)
                .map_err(|e| AppError::Other(e.to_string()))?;
            let kind = if item.item_type == "folder" {
                "文件夹"
            } else {
                "文件"
            };
            sheet
                .write_string(r, 2, kind)
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        sheet
            .set_column_width(0, 50.0)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .set_column_width(1, 30.0)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .set_column_width(2, 10.0)
            .map_err(|e| AppError::Other(e.to_string()))?;

        workbook
            .save(&file_path)
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(to_win_style(&file_path.to_string_lossy()))
    })
    .await
}

// ---------------------------------------------------------------- 通用导出

/// 估算显示宽度：中日韩等宽字符算 2
pub fn display_width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            let cp = c as u32;
            let wide = (0x1100..=0x115F).contains(&cp)
                || (0x2E80..=0xA4CF).contains(&cp)
                || (0xAC00..=0xD7A3).contains(&cp)
                || (0xF900..=0xFAFF).contains(&cp)
                || (0xFE30..=0xFE6F).contains(&cp)
                || (0xFF00..=0xFF60).contains(&cp)
                || (0xFFE0..=0xFFE6).contains(&cp)
                || (0x1F300..=0x1FAFF).contains(&cp);
            if wide {
                2
            } else {
                1
            }
        })
        .sum()
}

/// 多列表格（分列结果等）→ xlsx。单元格一律按文本写：
/// 身份证号、工号这类带前导 0 的值不会被 Excel 变成数字。
#[tauri::command]
pub async fn export_table_xlsx(
    path: String,
    sheet_name: String,
    header: Vec<String>,
    rows: Vec<Vec<String>>,
) -> AppResult<()> {
    crate::error::guard(move || {
        use rust_xlsxwriter::Workbook;

        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet
            .set_name(&sheet_name)
            .map_err(|e| AppError::Other(e.to_string()))?;

        for (col, title) in header.iter().enumerate() {
            sheet
                .write_string(0, col as u16, title)
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        for (row, line) in rows.iter().enumerate() {
            for (col, cell) in line.iter().enumerate() {
                if cell.is_empty() {
                    continue; // 空格子不写，保持表格干净
                }
                sheet
                    .write_string((row + 1) as u32, col as u16, cell)
                    .map_err(|e| AppError::Other(e.to_string()))?;
            }
        }

        // 列宽按该列最长内容估算，60 封顶
        for col in 0..header.len() {
            let mut widest = display_width(header.get(col).map(|s| s.as_str()).unwrap_or(""));
            for line in &rows {
                if let Some(cell) = line.get(col) {
                    widest = widest.max(display_width(cell));
                }
            }
            let width = ((widest as f64) + 3.0).clamp(8.0, 60.0);
            sheet
                .set_column_width(col as u16, width)
                .map_err(|e| AppError::Other(e.to_string()))?;
        }

        workbook
            .save(&path)
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(())
    })
    .await
}

/// 单列表格（列对比结果等）→ xlsx，工作表名 / 表头可指定。
#[tauri::command]
pub async fn export_rows_xlsx(
    path: String,
    sheet_name: String,
    header: String,
    rows: Vec<String>,
) -> AppResult<()> {
    crate::error::guard(move || {
        use rust_xlsxwriter::Workbook;

        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet
            .set_name(&sheet_name)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .write_string(0, 0, &header)
            .map_err(|e| AppError::Other(e.to_string()))?;
        for (i, row) in rows.iter().enumerate() {
            sheet
                .write_string((i + 1) as u32, 0, row)
                .map_err(|e| AppError::Other(e.to_string()))?;
        }
        workbook
            .save(&path)
            .map_err(|e| AppError::Other(e.to_string()))?;
        Ok(())
    })
    .await
}

// ---------------------------------------------------------------- 读表（列对比 / 分列 / 换行替换共用）

#[derive(Serialize)]
pub struct SheetTable {
    /// 实际读到的工作表名
    pub sheet: String,
    /// 所有工作表名（给界面做下拉）
    pub sheets: Vec<String>,
    /// 每行每格的文本；空行会被去掉
    pub rows: Vec<Vec<String>>,
}

/// 读一个工作表的全部内容（按文本，不做类型转换）。
///
/// sheet 为空 → 第一个工作表。身份证号、工号这类值原样读成文本，
/// 不会被 Excel 的数字格式吃掉前导 0。
#[tauri::command]
pub async fn read_sheet_table(path: String, sheet: Option<String>) -> AppResult<SheetTable> {
    crate::error::guard(move || {
        let p = Path::new(&path);
        if !p.is_file() {
            return Err(AppError::NotFound("文件不存在！".into()));
        }
        let mut book = open_workbook_auto(&path)
            .map_err(|e| AppError::BadData(format!("打开工作簿失败：{e}")))?;
        let sheets = book.sheet_names();
        let want = sheet
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| sheets.first().map(String::as_str).unwrap_or(""));
        if want.is_empty() {
            return Err(AppError::BadData("工作簿里没有工作表".into()));
        }
        if !sheets.iter().any(|s| s == want) {
            return Err(AppError::BadData(format!("没有「{want}」这个工作表")));
        }
        let range = book
            .worksheet_range(want)
            .map_err(|e| AppError::BadData(format!("读工作表失败：{e}")))?;
        let width = range.width();
        let mut rows: Vec<Vec<String>> = Vec::new();
        for row in range.rows() {
            let cells: Vec<String> = (0..width)
                .map(|i| row.get(i).map(crate::excel::cell_text).unwrap_or_default())
                .collect();
            if cells.iter().any(|c| !c.trim().is_empty()) {
                rows.push(cells);
            }
        }
        Ok(SheetTable {
            sheet: want.to_string(),
            sheets,
            rows,
        })
    })
    .await
}

// ---------------------------------------------------------------- 表名读取

#[derive(Serialize)]
pub struct SheetNamesResult {
    /// 工作表名称（按工作簿内顺序）
    pub results: Vec<String>,
    /// 预览区展示文本
    pub shown: String,
    /// 复制到剪贴板用的 TSV（序号 / 工作表名称）
    pub tsv: String,
}

fn names_to_tsv(names: &[String]) -> String {
    let mut lines: Vec<String> = vec!["序号\t工作表名称".to_string()];
    for (i, name) in names.iter().enumerate() {
        lines.push(format!("{}\t{}", i + 1, name));
    }
    lines.join("\r\n")
}

fn names_to_shown(names: &[String]) -> String {
    if names.is_empty() {
        return "没有读到任何工作表。".to_string();
    }
    let mut lines: Vec<String> = vec![format!("共 {} 个工作表", names.len()), "=".repeat(40)];
    for (i, name) in names.iter().enumerate() {
        lines.push(format!("{}. {}", i + 1, name));
    }
    lines.join("\n")
}

#[tauri::command]
pub async fn read_sheet_names(path: String) -> AppResult<SheetNamesResult> {
    crate::error::guard(move || {
        let path = path.trim().to_string();
        if path.is_empty() {
            return Err(AppError::BadData("请先选择文件！".into()));
        }
        let p = Path::new(&path);
        if !p.exists() {
            return Err(AppError::NotFound("文件不存在！".into()));
        }
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if ext != "xlsx" && ext != "xls" && ext != "xlsm" {
            return Err(AppError::BadData("仅支持 .xlsx / .xls / .xlsm 文件！".into()));
        }

        let book = open_workbook_auto(&path)
            .map_err(|e| AppError::BadData(format!("打开工作簿失败：{e}")))?;
        let results = book.sheet_names();
        Ok(SheetNamesResult {
            shown: names_to_shown(&results),
            tsv: names_to_tsv(&results),
            results,
        })
    })
    .await
}

/// 导出为 xlsx（序号 / 工作表名称），重名自动加序号。
#[tauri::command]
pub async fn export_sheet_names_xlsx(dir: String, results: Vec<String>) -> AppResult<String> {
    crate::error::guard(move || {
        use rust_xlsxwriter::{Format, FormatAlign, FormatBorder, Workbook};

        let dir_path = PathBuf::from(&dir);
        if !dir_path.is_dir() {
            return Err(AppError::NotFound("保存目录不存在".into()));
        }
        let file_path = unique_path(&dir_path, "工作表名称");

        let fmt = Format::new()
            .set_border(FormatBorder::Thin)
            .set_align(FormatAlign::Center)
            .set_align(FormatAlign::VerticalCenter)
            .set_text_wrap();

        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        sheet
            .set_name("工作表名称")
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .write_string_with_format(0, 0, "序号", &fmt)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sheet
            .write_string_with_format(0, 1, "工作表名称", &fmt)
            .map_err(|e| AppError::Other(e.to_string()))?;
        for (i, name) in results.iter().enumerate() {
            let row = (i + 1) as u32;
            sheet
                .write_number_with_format(row, 0, (i + 1) as f64, &fmt)
                .map_err(|e| AppError::Other(e.to_string()))?;
            sheet
                .write_string_with_format(row, 1, name, &fmt)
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
        Ok(to_win_style(&file_path.to_string_lossy()))
    })
    .await
}

// ---------------------------------------------------------------- 换行替换预设

/// 桌面与共享页可能同时保存预设，串行化写入避免互相覆盖
static PRESET_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn presets_path(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(crate::paths::sub_dir(app, "settings")?.join("newline_replace.json"))
}

// ---------------------------------------------------------------- 从 V1.0（data/config）搬预设

/// 老版（V1.0）把预设放在 `data/config`：换行替换 `newline_replace.json`，
/// 默认预设和分列预设写在 `config.ini` 的 `[newline]` / `[splitter]` 段。
/// 新版自己的文件（data/settings 下）不存在时先从这里搬一次，搬完只认新文件。
fn legacy_config_dir(app: &AppHandle) -> Option<PathBuf> {
    crate::paths::data_root(app).ok().map(|r| r.join("config"))
}

/// 极简 INI 读取：`[段]` + `键 = 值`，只做迁移用（读不到 / 写坏了都当没有）
fn read_ini_sections(path: &Path) -> std::collections::HashMap<String, std::collections::HashMap<String, String>> {
    use std::collections::HashMap;
    let mut out: HashMap<String, HashMap<String, String>> = HashMap::new();
    let Ok(text) = std::fs::read_to_string(path) else {
        return out;
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(rest) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = rest.trim().to_string();
            continue;
        }
        if section.is_empty() {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.entry(section.clone())
                .or_default()
                .insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    out
}

/// 老版换行替换预设 + 默认预设 → 新位置（已有的新文件不动）
fn migrate_legacy_newline(app: &AppHandle) {
    let Ok(dir) = crate::paths::sub_dir(app, "settings") else {
        return;
    };
    let dest = dir.join("newline_replace.json");
    let state = dir.join("newline_state.json");
    if dest.is_file() && state.is_file() {
        return;
    }
    let Some(cfg) = legacy_config_dir(app) else {
        return;
    };
    if !dest.is_file() {
        let src = cfg.join("newline_replace.json");
        if let Ok(text) = std::fs::read_to_string(&src) {
            let body = text.strip_prefix('\u{feff}').unwrap_or(&text);
            if let Ok(Value::Object(map)) = serde_json::from_str::<Value>(body) {
                let filtered: serde_json::Map<String, Value> = map
                    .into_iter()
                    .filter(|(_, v)| v.is_string() || v.is_array())
                    .collect();
                if !filtered.is_empty() {
                    if let Ok(out) = serde_json::to_string_pretty(&Value::Object(filtered)) {
                        let _ = crate::util::write_atomic(&dest, out.as_bytes());
                    }
                }
            }
        }
    }
    if !state.is_file() {
        let ini = read_ini_sections(&cfg.join("config.ini"));
        if let Some(def) = ini
            .get("newline")
            .and_then(|m| m.get("default_preset"))
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            let doc = serde_json::json!({ "default": def });
            if let Ok(out) = serde_json::to_string_pretty(&doc) {
                let _ = crate::util::write_atomic(&state, out.as_bytes());
            }
        }
    }
}

/// 老版分列预设 / 默认 / 上次勾选 → 新位置（已有的新文件不动）
fn migrate_legacy_splitter(app: &AppHandle) {
    let Ok(dir) = crate::paths::sub_dir(app, "settings") else {
        return;
    };
    let dest = dir.join(SPLITTER_FILE);
    if dest.is_file() {
        return;
    }
    let Some(cfg) = legacy_config_dir(app) else {
        return;
    };
    let ini = read_ini_sections(&cfg.join("config.ini"));
    let Some(split) = ini.get("splitter") else {
        return;
    };
    let presets = split
        .get("presets")
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| serde_json::json!({}));
    let default_name = split.get("default").map(|s| s.trim()).unwrap_or("").to_string();
    let work = split
        .get("replace_state")
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v.is_object())
        .unwrap_or(Value::Null);
    let empty_presets = presets.as_object().map(|o| o.is_empty()).unwrap_or(true);
    if empty_presets && default_name.is_empty() && work.is_null() {
        return;
    }
    let doc = serde_json::json!({
        "presets": presets,
        "default": default_name,
        "work": work,
    });
    if let Ok(out) = serde_json::to_string_pretty(&doc) {
        let _ = crate::util::write_atomic(&dest, out.as_bytes());
    }
}

/// 读预设；文件不存在返回空表；**文件坏了返回 Err**——别让界面拿空表去覆盖原文件。
#[tauri::command]
pub async fn get_newline_presets(app: AppHandle) -> AppResult<Value> {
    migrate_legacy_newline(&app);
    crate::error::guard(move || {
        let path = presets_path(&app)?;
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Value::Object(Default::default()));
            }
            Err(e) => return Err(AppError::Io(e)),
        };
        // 记事本另存为 UTF-8 时可能带 BOM，解析前先去掉
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) => {
                // 只保留字符串（旧版单内容）和数组（整组规则），其他类型丢掉
                let filtered: serde_json::Map<String, Value> = map
                    .into_iter()
                    .filter(|(_, v)| v.is_string() || v.is_array())
                    .collect();
                Ok(Value::Object(filtered))
            }
            _ => Err(AppError::BadData(
                "预设文件不是有效的 JSON 对象，已停止读取（原文件未改动）".into(),
            )),
        }
    })
    .await
}

/// 写预设；值原样保存（字符串或规则数组），失败返回 Err 让界面提示「保存失败」。
#[tauri::command]
pub async fn save_newline_presets(
    app: AppHandle,
    presets: BTreeMap<String, Value>,
) -> AppResult<()> {
    crate::error::guard(move || {
        let _guard = PRESET_WRITE_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let path = presets_path(&app)?;
        let text = serde_json::to_string_pretty(&presets)
            .map_err(|e| AppError::Other(e.to_string()))?;
        crate::util::write_atomic(&path, text.as_bytes()).map_err(AppError::Io)
    })
    .await
}

/// 导出预设到指定 JSON 文件；格式与本地预设文件一致。
#[tauri::command]
pub async fn export_newline_presets(
    path: String,
    presets: BTreeMap<String, Value>,
) -> AppResult<()> {
    crate::error::guard(move || {
        let text = serde_json::to_string_pretty(&presets)
            .map_err(|e| AppError::Other(e.to_string()))?;
        std::fs::write(&path, text).map_err(AppError::Io)
    })
    .await
}

/// 从 JSON 文件读入预设；只保留字符串和规则数组。
#[tauri::command]
pub async fn import_newline_presets(path: String) -> AppResult<Value> {
    crate::error::guard(move || import_newline_presets_core(&path)).await
}

fn import_newline_presets_core(path: &str) -> AppResult<Value> {
    let text = std::fs::read_to_string(path).map_err(AppError::Io)?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let value: Value = serde_json::from_str(text)
        .map_err(|e| AppError::BadData(format!("不是有效的 JSON：{e}")))?;
    let Value::Object(map) = value else {
        return Err(AppError::BadData(
            "预设文件应该是一个 { 名称: 规则 } 的 JSON 对象".into(),
        ));
    };
    let filtered: serde_json::Map<String, Value> = map
        .into_iter()
        .filter(|(_, v)| v.is_string() || v.is_array())
        .collect();
    if filtered.is_empty() {
        return Err(AppError::BadData("文件里没有可用的预设".into()));
    }
    Ok(Value::Object(filtered))
}

// ---------------------------------------------------------------- 列对比：Excel 列（照 V1.0）

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnOption {
    pub index: usize,
    pub label: String,
}

/// 读工作簿第一个工作表全部内容（按文本；列数按最宽那行算）
fn open_first_sheet_rows(path: &str) -> AppResult<Vec<Vec<String>>> {
    let p = Path::new(path);
    if !p.is_file() {
        return Err(AppError::NotFound("文件不存在！".into()));
    }
    let mut book = open_workbook_auto(path)
        .map_err(|e| AppError::BadData(format!("打开工作簿失败：{e}")))?;
    let first = book
        .sheet_names()
        .into_iter()
        .next()
        .ok_or_else(|| AppError::BadData("工作簿里没有工作表".into()))?;
    let range = book
        .worksheet_range(&first)
        .map_err(|e| AppError::BadData(format!("读工作表失败：{e}")))?;
    let width = range.width();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for row in range.rows() {
        rows.push(
            (0..width)
                .map(|i| row.get(i).map(crate::excel::cell_text).unwrap_or_default())
                .collect(),
        );
    }
    Ok(rows)
}

fn read_excel_columns_core(path: &str) -> AppResult<Vec<ColumnOption>> {
    let rows = open_first_sheet_rows(path)?;
    let first = rows
        .first()
        .ok_or_else(|| AppError::BadData("工作表是空的".into()))?;
    Ok(first
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let t = c.trim();
            let label = if t.is_empty() {
                format!("列{}", i + 1)
            } else {
                format!("{}: {}", i + 1, t)
            };
            ColumnOption { index: i, label }
        })
        .collect())
}

/// 首行当表头，生成「列」下拉选项（有表头显示「1: 姓名」，没表头显示「列1」）
#[tauri::command]
pub async fn read_excel_columns(path: String) -> AppResult<Vec<ColumnOption>> {
    crate::error::guard(move || read_excel_columns_core(&path)).await
}

fn read_excel_column_core(path: &str, index: usize) -> AppResult<Vec<String>> {
    let rows = open_first_sheet_rows(path)?;
    let mut out = Vec::new();
    for row in rows.iter().skip(1) {
        let Some(cell) = row.get(index) else { continue };
        let t = cell.trim();
        if !t.is_empty() {
            out.push(t.to_string());
        }
    }
    Ok(out)
}

/// 读指定列（0 基）从第二行起的所有非空值（去掉首尾空格）
#[tauri::command]
pub async fn read_excel_column(path: String, index: usize) -> AppResult<Vec<String>> {
    crate::error::guard(move || read_excel_column_core(&path, index)).await
}

// ---------------------------------------------------------------- 分列：预设 + 工作状态

/// 分列预设与上次勾选状态都放这一个文件：`data/settings/splitter.json`
/// 形如 `{ "presets": {...}, "default": "预设名", "work": { merge, on, rules } }`。
const SPLITTER_FILE: &str = "splitter.json";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitterState {
    pub presets: Value,
    pub default_name: String,
    pub work: Option<Value>,
    /// false = 文件在但读坏了：界面别拿空表去覆盖原文件
    pub ok: bool,
}

fn splitter_path(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(crate::paths::sub_dir(app, "settings")?.join(SPLITTER_FILE))
}

fn empty_splitter_doc() -> Value {
    serde_json::json!({ "presets": {}, "default": "", "work": Value::Null })
}

/// 读文件：不存在算空文档；坏 JSON / 不是对象返回 Err
fn read_splitter_doc(path: &Path) -> Result<Value, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(empty_splitter_doc()),
        Err(e) => return Err(e.to_string()),
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if !v.is_object() {
        return Err("分列配置不是 JSON 对象".into());
    }
    Ok(v)
}

fn write_splitter_presets_to(path: &Path, presets: Value, default_name: &str) -> AppResult<()> {
    let mut doc = read_splitter_doc(path).unwrap_or_else(|_| empty_splitter_doc());
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("presets".into(), presets);
        obj.insert("default".into(), Value::String(default_name.to_string()));
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| AppError::Other(e.to_string()))?;
    crate::util::write_atomic(path, text.as_bytes()).map_err(AppError::Io)
}

fn write_splitter_work_to(path: &Path, work: Value) -> AppResult<()> {
    let mut doc = read_splitter_doc(path).unwrap_or_else(|_| empty_splitter_doc());
    if let Some(obj) = doc.as_object_mut() {
        obj.insert("work".into(), work);
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| AppError::Other(e.to_string()))?;
    crate::util::write_atomic(path, text.as_bytes()).map_err(AppError::Io)
}

#[tauri::command]
pub async fn get_splitter_state(app: AppHandle) -> AppResult<SplitterState> {
    migrate_legacy_splitter(&app);
    crate::error::guard(move || {
        let path = splitter_path(&app)?;
        match read_splitter_doc(&path) {
            Ok(doc) => {
                let presets = doc
                    .get("presets")
                    .cloned()
                    .filter(|v| v.is_object())
                    .unwrap_or_else(|| serde_json::json!({}));
                let default_name = doc
                    .get("default")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let work = doc.get("work").cloned().filter(|v| v.is_object());
                Ok(SplitterState {
                    presets,
                    default_name,
                    work,
                    ok: true,
                })
            }
            Err(_) => Ok(SplitterState {
                presets: serde_json::json!({}),
                default_name: String::new(),
                work: None,
                ok: false,
            }),
        }
    })
    .await
}

#[tauri::command]
pub async fn save_splitter_presets(
    app: AppHandle,
    presets: Value,
    default_name: String,
) -> AppResult<()> {
    crate::error::guard(move || {
        let _guard = PRESET_WRITE_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let path = splitter_path(&app)?;
        write_splitter_presets_to(&path, presets, &default_name)
    })
    .await
}

#[tauri::command]
pub async fn save_splitter_work(app: AppHandle, work: Value) -> AppResult<()> {
    crate::error::guard(move || {
        let _guard = PRESET_WRITE_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let path = splitter_path(&app)?;
        write_splitter_work_to(&path, work)
    })
    .await
}

// ---------------------------------------------------------------- 换行替换：固定默认预设名

fn newline_state_path(app: &AppHandle) -> AppResult<PathBuf> {
    Ok(crate::paths::sub_dir(app, "settings")?.join("newline_state.json"))
}

#[tauri::command]
pub async fn get_newline_default(app: AppHandle) -> AppResult<String> {
    migrate_legacy_newline(&app);
    crate::error::guard(move || {
        let path = newline_state_path(&app)?;
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
            Err(e) => return Err(AppError::Io(e)),
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
        Ok(v.get("default")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_string())
    })
    .await
}

#[tauri::command]
pub async fn save_newline_default(app: AppHandle, name: String) -> AppResult<()> {
    crate::error::guard(move || {
        let _guard = PRESET_WRITE_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let path = newline_state_path(&app)?;
        let doc = serde_json::json!({ "default": name.trim() });
        let text = serde_json::to_string_pretty(&doc).map_err(|e| AppError::Other(e.to_string()))?;
        crate::util::write_atomic(&path, text.as_bytes()).map_err(AppError::Io)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn display_width_counts_cjk_as_two() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width("姓名"), 4);
        assert_eq!(display_width("a姓"), 3);
    }

    #[test]
    fn scan_item_type_is_folder_or_file() {
        let dir = std::env::temp_dir().join("zj-scan-test");
        std::fs::create_dir_all(dir.join("子目录")).unwrap();
        std::fs::write(dir.join("a.txt"), "x").unwrap();
        let mut out = Vec::new();
        // 扫描本身要 AppHandle 发进度，这里只验证类型判定
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            out.push(if e.path().is_dir() { "folder" } else { "file" });
        }
        assert!(out.contains(&"folder"));
        assert!(out.contains(&"file"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sheet_names_text_and_tsv() {
        let names = vec!["一".to_string(), "二".to_string()];
        let tsv = names_to_tsv(&names);
        assert_eq!(tsv, "序号\t工作表名称\r\n1\t一\r\n2\t二");
        let shown = names_to_shown(&names);
        assert!(shown.contains("共 2 个工作表"));
        assert!(shown.contains("1. 一"));
        assert_eq!(names_to_shown(&[]), "没有读到任何工作表。");
    }

    #[test]
    fn unique_path_appends_counter() {
        let dir = std::env::temp_dir().join("zj-unique-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p1 = unique_path(&dir, "结果");
        assert_eq!(p1.file_name().unwrap(), "结果.xlsx");
        std::fs::write(&p1, "x").unwrap();
        let p2 = unique_path(&dir, "结果");
        assert_eq!(p2.file_name().unwrap(), "结果-1.xlsx");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn newline_preset_import_rejects_bad_files() {
        let dir = std::env::temp_dir().join("zj-preset-test");
        std::fs::create_dir_all(&dir).unwrap();
        let bad = dir.join("bad.json");
        std::fs::write(&bad, "[]").unwrap();
        assert!(import_newline_presets_core(&bad.to_string_lossy()).is_err());
        std::fs::write(&bad, r#"{ "坏值": 123 }"#).unwrap();
        assert!(import_newline_presets_core(&bad.to_string_lossy()).is_err());
        // 带 BOM 的正常文件要能读
        std::fs::write(&bad, "\u{feff}{\"顿号\":\"、\"}").unwrap();
        let ok = import_newline_presets_core(&bad.to_string_lossy()).unwrap();
        assert_eq!(ok, json!({"顿号": "、"}));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn to_win_style_replaces_slashes() {
        assert_eq!(to_win_style("D:/a/b.xlsx"), "D:\\a\\b.xlsx");
        assert_eq!(to_win_style("D:\\a\\b.xlsx"), "D:\\a\\b.xlsx");
    }

    #[test]
    fn preset_value_shape_is_preserved() {
        let mut presets = BTreeMap::new();
        presets.insert(
            "日期".to_string(),
            json!([{"find": "年", "replace": "."}, {"find": "月", "replace": "."}]),
        );
        presets.insert("顿号".to_string(), Value::String("、".into()));
        let text = serde_json::to_string_pretty(&presets).unwrap();
        let back: BTreeMap<String, Value> = serde_json::from_str(&text).unwrap();
        assert_eq!(back, presets);
    }

    #[test]
    fn excel_columns_and_column_values() {
        let dir = std::env::temp_dir().join("zj-col-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("对比.xlsx");
        let mut wb = rust_xlsxwriter::Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "姓名").unwrap();
        ws.write_string(0, 1, "编号").unwrap();
        ws.write_string(1, 0, "张三").unwrap();
        ws.write_string(2, 0, " 李四 ").unwrap();
        ws.write_string(3, 1, "A001").unwrap();
        wb.save(&path).unwrap();
        let p = path.to_string_lossy().to_string();

        let cols = read_excel_columns_core(&p).unwrap();
        assert_eq!(cols.len(), 2);
        assert_eq!(cols[0].label, "1: 姓名");
        assert_eq!(cols[1].label, "2: 编号");

        let vals = read_excel_column_core(&p, 0).unwrap();
        assert_eq!(vals, vec!["张三".to_string(), "李四".to_string()]);
        let vals2 = read_excel_column_core(&p, 1).unwrap();
        assert_eq!(vals2, vec!["A001".to_string()]);

        // 不存在的文件给明确的错误，不是 panic
        assert!(read_excel_columns_core("Z:\\不存在的\\文件.xlsx").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn splitter_doc_merges_presets_and_work() {
        let dir = std::env::temp_dir().join("zj-splitter-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("splitter.json");

        write_splitter_presets_to(
            &path,
            json!({"按井号": {"delimiter": "#", "merge": false}}),
            "按井号",
        )
        .unwrap();
        write_splitter_work_to(&path, json!({"merge": true, "on": false, "rules": []}))
            .unwrap();
        let doc = read_splitter_doc(&path).unwrap();
        assert_eq!(doc["default"], "按井号");
        assert_eq!(doc["presets"]["按井号"]["delimiter"], "#");
        assert_eq!(doc["work"]["merge"], true);

        // 再存一次预设不能把 work 冲掉
        write_splitter_presets_to(&path, json!({}), "").unwrap();
        let doc = read_splitter_doc(&path).unwrap();
        assert_eq!(doc["presets"], json!({}));
        assert_eq!(doc["work"]["merge"], true);

        // 坏文件要能识别出来
        std::fs::write(&path, "{ 不是 json").unwrap();
        assert!(read_splitter_doc(&path).is_err());

        // 缺文件当空文档
        let missing = dir.join("nope.json");
        assert_eq!(read_splitter_doc(&missing).unwrap(), empty_splitter_doc());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn legacy_ini_reads_newline_and_splitter_sections() {
        let dir = std::env::temp_dir().join("zj-ini-test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.ini");
        std::fs::write(
            &path,
            "\u{feff}[newline]\ndefault_preset = 空行\n\n[splitter]\ndefault = -\npresets = {\"-\":{\"delimiter\":\"-\",\"merge\":false},\"至\":{\"delimiter\":\"至\",\"merge\":false}}\nreplace_state = {\"merge\":false,\"on\":false,\"rules\":[{\"from\":\".\",\"to\":\"-\"}]}\n",
        )
        .unwrap();
        let ini = read_ini_sections(&path);
        assert_eq!(
            ini.get("newline").and_then(|m| m.get("default_preset")).map(String::as_str),
            Some("空行")
        );
        let split = ini.get("splitter").unwrap();
        assert_eq!(split.get("default").map(String::as_str), Some("-"));
        let presets: Value = serde_json::from_str(split.get("presets").unwrap()).unwrap();
        assert_eq!(presets["至"]["delimiter"], "至");
        let work: Value = serde_json::from_str(split.get("replace_state").unwrap()).unwrap();
        assert_eq!(work["rules"][0]["from"], ".");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
