use crate::error::{AppError, AppResult};
use crate::model::{ExcelRow, ImportReport};
use crate::util::{validate_person, norm};
use calamine::{open_workbook_auto, Data, Reader};
use std::path::Path;

/// 单元格 → 文本。文件夹创建 / 目录树导入也用这个，别各写一份。
pub fn cell_text(c: &Data) -> String {
    match c {
        Data::Float(f) => format!("{:.0}", f), // Excel 里身份证号常被存成数字
        Data::Int(i) => i.to_string(),
        Data::String(s) => s.trim().to_string(),
        Data::Bool(b) => b.to_string(),
        Data::Empty => String::new(),
        other => other.to_string().trim().to_string(),
    }
}

/// 解析表格：前 10 行里找同时含「姓名」和「身份证」的表头行
pub fn parse(path: &Path) -> AppResult<Vec<ExcelRow>> {
    if !path.is_file() {
        return Err(AppError::NotFound(format!("表格不存在：{}", path.display())));
    }
    let mut wb = open_workbook_auto(path)
        .map_err(|e| AppError::BadData(format!("读不了这个表格：{e}")))?;
    let sheets = wb.sheet_names().to_owned();
    if sheets.is_empty() {
        return Err(AppError::BadData("表格里没有工作表".into()));
    }

    // 见过表头但没数据：要报「没数据」，别报「没找到表头」——不然用户以为格式错了
    let mut saw_header = false;
    for sheet in sheets.iter() {
        let range = match wb.worksheet_range(sheet) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let mut header: Option<(usize, usize, usize)> = None;
        for (i, row) in range.rows().take(10).enumerate() {
            let mut nc: Option<usize> = None;
            let mut ic: Option<usize> = None;
            for (j, cell) in row.iter().enumerate() {
                let s = cell_text(cell);
                if nc.is_none() && (s.contains("姓名") || s == "名字") {
                    nc = Some(j);
                }
                if ic.is_none() && (s.contains("身份证") || s.contains("证件号")) {
                    ic = Some(j);
                }
            }
            if let (Some(n), Some(id)) = (nc, ic) {
                header = Some((i, n, id));
                break;
            }
        }
        let Some((hidx, ncol, icol)) = header else {
            continue;
        };
        saw_header = true;

        let mut out: Vec<ExcelRow> = Vec::new();
        for (i, row) in range.rows().enumerate().skip(hidx + 1) {
            let name = row.get(ncol).map(cell_text).unwrap_or_default();
            let id_card = row.get(icol).map(cell_text).unwrap_or_default();
            let name = norm(&name);
            let id_card = norm(&id_card).to_uppercase().replace(' ', "");
            if name.is_empty() && id_card.is_empty() {
                continue;
            }
            let error = match validate_person(&name, &id_card) {
                Ok(_) => String::new(),
                Err(e) => e.to_string(),
            };
            out.push(ExcelRow {
                row: i + 1,
                name,
                id_card,
                error,
            });
        }
        if !out.is_empty() {
            return Ok(out);
        }
    }

    if saw_header {
        return Ok(Vec::new());
    }
    Err(AppError::BadData(
        "没找到表头：前 10 行里要有「姓名」和「身份证号」两列（工具栏的 ⬇ 按钮能导出一份模板）".into(),
    ))
}

/// 批量建人：先出预览，确认后执行；已存在的跳过
pub fn batch_create(
    root: &Path,
    rows: &[ExcelRow],
    dry_run: bool,
) -> AppResult<ImportReport> {
    if !root.is_dir() {
        return Err(AppError::NotFound("名单目录不存在，请先选择".into()));
    }
    let mut created = Vec::new();
    let mut skipped = Vec::new();
    let mut failed = Vec::new();

    for r in rows.iter() {
        // IPC 里的 error 只是前端预览文本，不能当校验结果信任：改过请求的人可以清空它，
        // 再塞进带路径的姓名。落盘前必须用这一行的真实姓名、身份证号重新校验。
        if let Err(e) = validate_person(&r.name, &r.id_card) {
            failed.push(format!("第 {} 行 {}：{}", r.row, r.name, e));
            continue;
        }
        let dir_name = crate::util::join_person(&r.name, &r.id_card);
        let p = root.join(&dir_name);
        if p.exists() {
            skipped.push(dir_name);
            continue;
        }
        if dry_run {
            created.push(dir_name);
            continue;
        }
        match std::fs::create_dir(&p) {
            Ok(_) => created.push(dir_name),
            Err(e) => failed.push(format!("{}：{e}", dir_name)),
        }
    }

    Ok(ImportReport {
        created,
        skipped,
        failed,
    })
}
