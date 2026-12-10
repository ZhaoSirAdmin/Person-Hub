//! 证件类型 / 映射规则 / 生成记录的 Excel 互通。
//!
//! 导出用 rust_xlsxwriter，导入用 calamine（与 batch import 同一套表头识别思路：
//! 按列名找，不认死列序，用户从任意模板改都能读）。

use crate::cardgen::{CertType, MappingRule};
use crate::error::{AppError, AppResult};
use calamine::{open_workbook_auto, Data, Reader};
use rust_xlsxwriter::{Format, Workbook};
use serde::{Deserialize, Serialize};
use std::path::Path;

fn cell_text(c: &Data) -> String {
    match c {
        Data::Float(f) => format!("{}", f),
        Data::Int(i) => i.to_string(),
        Data::String(s) => s.trim().to_string(),
        Data::Bool(b) => b.to_string(),
        Data::Empty => String::new(),
        other => other.to_string().trim().to_string(),
    }
}

/// 读出第一个工作表的所有行
fn read_rows(path: &Path) -> AppResult<Vec<Vec<String>>> {
    if !path.is_file() {
        return Err(AppError::NotFound(format!(
            "表格不存在：{}",
            path.display()
        )));
    }
    let mut wb =
        open_workbook_auto(path).map_err(|e| AppError::BadData(format!("读不了这个表格：{e}")))?;
    let sheets = wb.sheet_names().to_owned();
    let sheet = sheets
        .first()
        .ok_or_else(|| AppError::BadData("表格里没有工作表".into()))?;
    let range = wb
        .worksheet_range(sheet)
        .map_err(|e| AppError::BadData(format!("读工作表失败：{e}")))?;
    Ok(range
        .rows()
        .map(|r| r.iter().map(cell_text).collect())
        .collect())
}

/// 在前 5 行里找表头，返回 (表头行号, 每列的列号)
fn locate_head(rows: &[Vec<String>], keys: &[&[&str]]) -> Option<(usize, Vec<usize>)> {
    for (i, row) in rows.iter().take(5).enumerate() {
        let mut cols: Vec<usize> = Vec::with_capacity(keys.len());
        let mut ok = true;
        for k in keys {
            let hit = row.iter().enumerate().position(|(i, c)| {
                let c = c.trim();
                !cols.contains(&i) && !c.is_empty() && k.iter().any(|kw| c.contains(kw))
            });
            match hit {
                Some(c) => cols.push(c),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            return Some((i, cols));
        }
    }
    None
}

fn norm_layout(s: &str) -> String {
    let t = s.trim();
    if t.contains('横') || t.eq_ignore_ascii_case("row") {
        "row".into()
    } else {
        "column".into()
    }
}

// ---------------------------------------------------------------- 证件类型

pub fn export_types(path: &Path, types: &[CertType]) -> AppResult<()> {
    let mut wb = Workbook::new();
    let sh = wb.add_worksheet();
    sh.set_name("证件类型")
        .map_err(|e| AppError::Other(e.to_string()))?;
    let bold = Format::new().set_bold();
    sh.write_string_with_format(0, 0, "证件类型", &bold)
        .map_err(|e| AppError::Other(e.to_string()))?;
    for (r, t) in types.iter().enumerate() {
        let row = (r + 1) as u32;
        sh.write_string(row, 0, t.name.as_str())
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    sh.set_column_width(0, 28)
        .map_err(|e| AppError::Other(e.to_string()))?;
    wb.save(path).map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

pub fn import_types(path: &Path) -> AppResult<Vec<CertType>> {
    let rows = read_rows(path)?;
    let (h, cols) = locate_head(&rows, &[&["证件类型", "类型名称", "名称"]])
        .ok_or_else(|| AppError::BadData("没找到表头：需要「证件类型」一列".into()))?;
    let mut out: Vec<CertType> = Vec::new();
    for row in rows.iter().skip(h + 1) {
        let name = row.get(cols[0]).cloned().unwrap_or_default().trim().to_string();
        if name.is_empty() {
            continue;
        }
        if out.iter().any(|x| x.name == name) {
            continue;
        }
        out.push(CertType { name });
    }
    if out.is_empty() {
        return Err(AppError::BadData("表里没读到证件类型".into()));
    }
    Ok(out)
}

// ---------------------------------------------------------------- 映射

pub fn export_mapping(path: &Path, rules: &[MappingRule]) -> AppResult<()> {
    let mut wb = Workbook::new();
    let sh = wb.add_worksheet();
    sh.set_name("映射规则")
        .map_err(|e| AppError::Other(e.to_string()))?;
    let bold = Format::new().set_bold();
    for (i, h) in ["来源类型", "显示名称", "布局方式"].iter().enumerate() {
        sh.write_string_with_format(0, i as u16, *h, &bold)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    let mut row = 1u32;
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
            sh.write_string(row, 0, f.as_str())
                .map_err(|e| AppError::Other(e.to_string()))?;
            sh.write_string(row, 1, texts.get(i).cloned().unwrap_or_default().as_str())
                .map_err(|e| AppError::Other(e.to_string()))?;
            sh.write_string(
                row,
                2,
                if r.layout == "row" { "横向" } else { "纵向" },
            )
            .map_err(|e| AppError::Other(e.to_string()))?;
            row += 1;
        }
    }
    sh.set_column_width(0, 30)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sh.set_column_width(1, 20)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sh.set_column_width(2, 12)
        .map_err(|e| AppError::Other(e.to_string()))?;
    wb.save(path).map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

/// 一行一个「类型 → 显示名 + 布局」；显示名和布局相同的连续行合并成一条规则
pub fn import_mapping(path: &Path) -> AppResult<Vec<MappingRule>> {
    let rows = read_rows(path)?;
    let (h, cols) = locate_head(
        &rows,
        &[&["来源类型", "来源", "原始类型"], &["显示名称", "显示名", "名称"], &["布局", "排版"]],
    )
    .ok_or_else(|| {
        AppError::BadData("没找到表头：需要「来源类型」「显示名称」「布局方式」三列".into())
    })?;

    let mut out: Vec<MappingRule> = Vec::new();
    for row in rows.iter().skip(h + 1) {
        let from = row.get(cols[0]).cloned().unwrap_or_default().trim().to_string();
        if from.is_empty() {
            continue;
        }
        let text = row.get(cols[1]).cloned().unwrap_or_default().trim().to_string();
        let layout = norm_layout(&row.get(cols[2]).cloned().unwrap_or_default());
        match out.last_mut() {
            Some(last) if last.from_text == text && last.layout == layout && !text.is_empty() => {
                last.from.push_str(", ");
                last.from.push_str(&from);
                last.from_text.push_str(", ");
                last.from_text.push_str(&text);
            }
            _ => out.push(MappingRule {
                from,
                from_text: text,
                layout,
            }),
        }
    }
    if out.is_empty() {
        return Err(AppError::BadData("表里没读到映射规则".into()));
    }
    Ok(out)
}

// ---------------------------------------------------------------- 生成记录

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenRecord {
    pub time: String,
    pub file: String,
    pub people: usize,
    pub images: usize,
    pub types: usize,
    pub page_break: bool,
    pub hide_name: bool,
}

/// 导入用模板：只给表头 + 一张说明页，不带假数据（免得用户把「张三」真建进去）
pub fn export_person_template(path: &Path) -> AppResult<()> {
    let mut wb = Workbook::new();
    let sh = wb.add_worksheet();
    sh.set_name("名单")
        .map_err(|e| AppError::Other(e.to_string()))?;
    let bold = Format::new().set_bold();
    for (i, h) in ["姓名", "身份证号"].iter().enumerate() {
        sh.write_string_with_format(0, i as u16, *h, &bold)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    sh.set_column_width(0, 16)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sh.set_column_width(1, 24)
        .map_err(|e| AppError::Other(e.to_string()))?;

    // 说明页：注意「姓名」「身份证号」这两个词不能出现在同一行，
    // 不然会被导入器当成表头行，把说明文字当人名导进去
    let help = wb.add_worksheet();
    help.set_name("怎么填")
        .map_err(|e| AppError::Other(e.to_string()))?;
    let lines = [
        "第一行放两个表头：第一列写「姓名」",
        "第二列写「身份证号」——两列顺序其实不限，只要在前 10 行里出现就行。",
        "一个人一行，从第二行开始填，填完保存成 .xlsx。",
        "号码要 18 位数字。Excel 若显示成 1.10101E+17，先把这一列格式设成「文本」再粘贴。",
        "名字可以重，号码必须各不相同；建出来的文件夹叫「姓名+号」。",
        "导入只建文件夹，不导照片；照片用「照片分类 / 反向匹配」归位。",
        "工具栏「导入 Excel」右边那个 ⬇ 按钮就是导出这份模板的。",
    ];
    for (i, line) in lines.iter().enumerate() {
        help.write_string(i as u32, 0, *line)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    help.set_column_width(0, 110)
        .map_err(|e| AppError::Other(e.to_string()))?;

    wb.save(path).map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}

pub fn export_records(path: &Path, records: &[GenRecord]) -> AppResult<()> {
    let mut wb = Workbook::new();
    let sh = wb.add_worksheet();
    sh.set_name("生成记录")
        .map_err(|e| AppError::Other(e.to_string()))?;
    let bold = Format::new().set_bold();
    for (i, h) in ["时间", "文件", "人数", "图片数", "类型数", "分页", "隐藏标题"].iter().enumerate() {
        sh.write_string_with_format(0, i as u16, *h, &bold)
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    for (i, r) in records.iter().enumerate() {
        let row = (i + 1) as u32;
        sh.write_string(row, 0, r.time.as_str())
            .map_err(|e| AppError::Other(e.to_string()))?;
        sh.write_string(row, 1, r.file.as_str())
            .map_err(|e| AppError::Other(e.to_string()))?;
        sh.write_number(row, 2, r.people as f64)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sh.write_number(row, 3, r.images as f64)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sh.write_number(row, 4, r.types as f64)
            .map_err(|e| AppError::Other(e.to_string()))?;
        sh.write_string(row, 5, if r.page_break { "是" } else { "否" })
            .map_err(|e| AppError::Other(e.to_string()))?;
        sh.write_string(row, 6, if r.hide_name { "是" } else { "否" })
            .map_err(|e| AppError::Other(e.to_string()))?;
    }
    sh.set_column_width(0, 20)
        .map_err(|e| AppError::Other(e.to_string()))?;
    sh.set_column_width(1, 46)
        .map_err(|e| AppError::Other(e.to_string()))?;
    wb.save(path).map_err(|e| AppError::Other(e.to_string()))?;
    Ok(())
}
