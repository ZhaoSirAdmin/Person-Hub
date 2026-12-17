//! 最小 docx 生成器：只做「标题段 + 无边框表格 + 内嵌图片 + 分页」这四件事。
//!
//! 为什么不引 docx-rs：这里要的版式极窄（图片等比、居中、无边框），
//! 自己拼 OOXML 反而更可控，而且能保证不写任何样式污染（原程序要靠 WPS 套样式，
//! 我们把样式直接写进 rPr，不依赖本机装没装 Office）。
//!
//! 单位：图片用英寸，OOXML 里长度是 twips（1/1440 英寸）和 EMU（1/914400 英寸）。

use std::io::{Cursor, Write};
use std::path::Path;

const EMU_PER_INCH: f64 = 914400.0;
const TWIPS_PER_INCH: f64 = 1440.0;

/// 图片 run 的字符属性：宋体小四黑色（跟 V1.0 一致，行内图片按这个字体算行高）
const IMG_RPR: &str = "<w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\"/>\
<w:color w:val=\"000000\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr>";

/// 半值取偶（与 V1.0 imgmeta::round_half_even 相同；python-docx 算格宽用）
fn round_half_even(x: f64) -> f64 {
    if x.fract().abs() == 0.5 {
        let f = x.floor();
        if (f as i64) & 1 == 0 {
            f
        } else {
            f + 1.0
        }
    } else {
        x.round()
    }
}

pub enum Cell {
    Image {
        bytes: Vec<u8>,
        /// 已规范化：png | jpeg
        ext: &'static str,
        name: String,
        w_in: f64,
        h_in: f64,
    },
    Text(String),
}

pub struct DocBuilder {
    body: String,
    media: Vec<(String, Vec<u8>)>,
    next_id: usize,
    pending_break: bool,
    /// 图片关系的 id 前缀；套模板时换成别的，避免和模板里的 rId 撞车
    rel_prefix: &'static str,
}

impl Default for DocBuilder {
    fn default() -> Self {
        Self::new()
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl DocBuilder {
    pub fn new() -> Self {
        Self {
            body: String::new(),
            media: Vec::new(),
            next_id: 1,
            pending_break: false,
            rel_prefix: "rIdImg",
        }
    }

    fn take_break(&mut self) -> String {
        if self.pending_break {
            self.pending_break = false;
            "<w:pageBreakBefore/>".to_string()
        } else {
            String::new()
        }
    }

    pub fn request_page_break(&mut self) {
        self.pending_break = true;
    }

    fn push_para(&mut self, ppr: &str, runs: &str) {
        self.body
            .push_str(&format!("<w:p><w:pPr>{ppr}</w:pPr>{runs}</w:p>"));
    }

    /// 标题：照原版《人员管理系统》的写法——
    /// 宋体、黑色、四号（sz=28，半磅），不额外居中（用 Heading 样式自带的对齐），
    /// 段前 200、段后 0，并 keepNext + keepLines 防止标题和图片被拆到两页。
    pub fn heading(&mut self, text: &str, level: u8) {
        let brk = self.take_break();
        // 自造样式名（ZJName / ZJCert），不能跟 Office 内置的 heading 1/2 撞名，
        // 否则生成后设「标题 2」会命中我们这份没有编号的样式
        let style_id = if level <= 1 { "ZJName" } else { "ZJCert" };
        let ppr = format!("<w:pStyle w:val=\"{style_id}\"/>{brk}");
        let rpr = "<w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\"/>\
<w:color w:val=\"000000\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr>";
        self.push_para(
            &ppr,
            &format!("<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(text)),
        );
    }

    pub fn empty_paragraph(&mut self) {
        let brk = self.take_break();
        self.push_para(
            &format!("<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"200\" w:lineRule=\"exact\"/>{brk}"),
            "",
        );
    }

    /// 不带大纲级别的标题：字体字号跟上面一样，补加粗（Heading 样式自带粗体，
    /// 手写段落要自己补），并保留 keepNext/keepLines + 段前 200/段后 0。
    /// 对应原版「汉字不使用大纲格式」——导航窗格和自动目录里不再出现姓名与证件名。
    pub fn plain_heading(&mut self, text: &str, level: u8) {
        let _ = level;
        let brk = self.take_break();
        let ppr = format!(
            "<w:keepNext/><w:keepLines/><w:spacing w:before=\"200\" w:after=\"0\"/>{brk}"
        );
        let rpr = "<w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\"/>\
<w:b/><w:color w:val=\"000000\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr>";
        self.push_para(
            &ppr,
            &format!("<w:r>{rpr}<w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(text)),
        );
    }

    /// 极小间距（1pt）：隐藏人名时用来隔开两个人的表格。
    /// Word 会把相邻的两张表并成一张，没有这个空段，两个人的证件会糊在一起。
    pub fn tiny_gap(&mut self) {
        let brk = self.take_break();
        self.push_para(
            &format!("<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/>{brk}"),
            "",
        );
    }

    /// 一行多格（横向）：正反面、或多张同类型并排
    pub fn table_row(&mut self, cells: Vec<Cell>, align: &str) {
        self.table(cells, true, align);
    }

    /// 一列多行（纵向）：同类型的多张图上下排
    pub fn table_column(&mut self, cells: Vec<Cell>, align: &str) {
        self.table(cells, false, align);
    }

    fn cell_xml(&mut self, cell: &Cell, width_in: f64) -> String {
        // 格宽照 V1.0（原《人员管理系统》）：先按 EMU 半偶取整写一条 tcW，再补一条
        // 截断的 tcW；两条都和图片宽度对齐，WPS/Word 才不会在格子与图之间留缝
        let trunc_tw = (width_in * TWIPS_PER_INCH) as i64;
        let round_tw = round_half_even((width_in * EMU_PER_INCH) as i64 as f64 / 635.0) as i64;
        match cell {
            Cell::Image {
                bytes,
                ext,
                name,
                w_in,
                h_in,
            } => {
                let id = self.next_id;
                self.next_id += 1;
                let part = format!("media/image{id}.{ext}");
                self.media.push((part.clone(), bytes.clone()));
                let cx = (*w_in * EMU_PER_INCH).round() as i64;
                let cy = (*h_in * EMU_PER_INCH).round() as i64;
                let prefix = self.rel_prefix;
                format!(
                    "<w:tc><w:tcPr><w:tcW w:type=\"dxa\" w:w=\"{round_tw}\"/>\
                     <w:tcW w:w=\"{trunc_tw}\" w:type=\"dxa\"/><w:vAlign w:val=\"center\"/></w:tcPr>\
                     <w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>\
                     <w:jc w:val=\"center\"/></w:pPr>\
                     <w:r>{IMG_RPR}<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
                     <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:effectExtent l=\"0\" t=\"0\" r=\"0\" b=\"0\"/>\
                     <wp:docPr id=\"{id}\" name=\"图片 {id}\"/>\
                     <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
                     <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
                     <pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{}\"/><pic:cNvPicPr/></pic:nvPicPr>\
                     <pic:blipFill><a:blip r:embed=\"{prefix}{id}\"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
                     <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
                     <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
                     </a:graphicData></a:graphic></wp:inline></w:drawing></w:r></w:p></w:tc>",
                    esc(name)
                )
            }
            Cell::Text(t) => format!(
                "<w:tc><w:tcPr><w:tcW w:type=\"dxa\" w:w=\"{trunc_tw}\"/></w:tcPr>\
                 <w:p><w:pPr><w:spacing w:before=\"0\" w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>\
                 <w:jc w:val=\"center\"/></w:pPr><w:r><w:rPr><w:rFonts w:eastAsia=\"宋体\"/><w:color w:val=\"808080\"/><w:sz w:val=\"18\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p></w:tc>",
                esc(t)
            ),
        }
    }

    fn table(&mut self, cells: Vec<Cell>, row: bool, align: &str) {
        if cells.is_empty() {
            return;
        }
        // 每格宽度按图片实际宽度；纵向排列时整表只有一列，列宽取最宽那张，
        // 否则 tblGrid 的列数会和每行的单元格数对不上（Word 会把多出来的空列画在右边）
        let widths_in: Vec<f64> = cells
            .iter()
            .map(|c| match c {
                Cell::Image { w_in, .. } => *w_in,
                Cell::Text(_) => 2.0,
            })
            .collect();
        // gridCol 照 V1.0 截断取整（每列至少 600 twips）
        let twips_of = |w: f64| ((w * TWIPS_PER_INCH) as i64).max(600) as u32;
        let cell_widths: Vec<u32> = widths_in.iter().map(|w| twips_of(*w)).collect();
        let col_w = *cell_widths.iter().max().unwrap_or(&2880);
        let grid_widths: Vec<u32> = if row {
            cell_widths.clone()
        } else {
            vec![col_w]
        };
        let brk = self.take_break();
        if !brk.is_empty() {
            // 表格不能挂 pageBreakBefore，前面垫一个零高段落
            self.push_para(
                &format!("<w:spacing w:before=\"0\" w:after=\"0\" w:line=\"20\" w:lineRule=\"exact\"/>{brk}"),
                "",
            );
        }

        let total: u32 = grid_widths.iter().sum();
        let grid: String = grid_widths
            .iter()
            .map(|w| format!("<w:gridCol w:w=\"{w}\"/>"))
            .collect();
        // 对齐交给用户选（设置 → 证件处理 → 证件对齐），默认居中
        let jc = match align {
            "left" => "<w:jc w:val=\"left\"/>",
            "right" => "<w:jc w:val=\"right\"/>",
            "center" => "<w:jc w:val=\"center\"/>",
            _ => "",
        };
        let mut tbl = format!(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"{total}\" w:type=\"dxa\"/>{jc}\
             <w:tblLook w:firstColumn=\"1\" w:firstRow=\"1\" w:lastColumn=\"0\" w:lastRow=\"0\" w:noHBand=\"0\" w:noVBand=\"1\" w:val=\"04A0\"/>\
             <w:tblLayout w:type=\"fixed\"/><w:tblBorders>\
             <w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>\
             <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>\
             <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>\
             <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>\
             <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/>\
             <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"000000\"/></w:tblBorders>\
             <w:tblCellMar><w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"0\" w:type=\"dxa\"/>\
             <w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"0\" w:type=\"dxa\"/></w:tblCellMar>\
             <w:tblCellSpacing w:w=\"0\" w:type=\"dxa\"/></w:tblPr>\
             <w:tblGrid>{grid}</w:tblGrid>"
        );

        let rows_n = if row { 1 } else { cells.len() };
        for ri in 0..rows_n {
            let range = if row { 0..cells.len() } else { ri..ri + 1 };
            // trPr 照 V1.0：行高按图片高度钉死（exact）+ 不许跨页拆行。
            // 不写行高，Word 会按正文 1.15 倍行距给行内图片上下留白，
            // 看起来就是图片没贴着表格边框（原 V1.0 程序就是靠 trHeight 紧贴的）
            let mut h_in: Option<f64> = None;
            for ci in range.clone() {
                if let Cell::Image { h_in: ih, .. } = &cells[ci] {
                    h_in = Some(h_in.map_or(*ih, |m: f64| m.max(*ih)));
                }
            }
            tbl.push_str("<w:tr>");
            if let Some(h) = h_in {
                let tw = (h * TWIPS_PER_INCH) as i64;
                tbl.push_str(&format!(
                    "<w:trPr><w:trHeight w:val=\"{tw}\" w:hRule=\"exact\"/><w:cantSplit/></w:trPr>"
                ));
            }
            for ci in range {
                let w_in = if row {
                    widths_in[ci]
                } else {
                    col_w as f64 / TWIPS_PER_INCH
                };
                tbl.push_str(&self.cell_xml(&cells[ci], w_in));
            }
            tbl.push_str("</w:tr>");
        }
        tbl.push_str("</w:tbl>");
        self.body.push_str(&tbl);
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut out = Cursor::new(Vec::<u8>::new());
        {
            let mut zw = zip::ZipWriter::new(&mut out);
            let opt = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);

            zw.start_file("[Content_Types].xml", opt)?;
            zw.write_all(content_types(&self.media).as_bytes())?;

            zw.start_file("_rels/.rels", opt)?;
            zw.write_all(RELS_ROOT.as_bytes())?;

            zw.start_file("word/document.xml", opt)?;
            zw.write_all(self.document_xml().as_bytes())?;

            zw.start_file("word/_rels/document.xml.rels", opt)?;
            zw.write_all(self.doc_rels().as_bytes())?;

            zw.start_file("word/styles.xml", opt)?;
            zw.write_all(STYLES.as_bytes())?;

            for (idx, (name, bytes)) in self.media.iter().enumerate() {
                let id = idx + 1;
                zw.start_file(format!("word/{name}"), opt)?;
                zw.write_all(bytes)?;
                let _ = id;
            }
            zw.finish()?;
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, out.into_inner())
    }



    fn document_xml(&self) -> String {
        const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>";
        // A4 纵向，页边距用 Word 的中文默认值：上下 2.54cm、左右 3.17cm
        // （原版用的是同一个 1440/1800；之前写成四边 720，一打开就像把页边距改窄了）
        const SECT: &str = "<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/>\
<w:pgMar w:top=\"1440\" w:right=\"1800\" w:bottom=\"1440\" w:left=\"1800\" w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/>\
<w:cols w:space=\"720\"/><w:docGrid w:linePitch=\"360\"/></w:sectPr></w:body></w:document>";
        format!("{HEAD}{}{SECT}", self.body)
    }

    fn doc_rels(&self) -> String {
        let mut s = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rIdStyles\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
        );
        for (idx, (name, _)) in self.media.iter().enumerate() {
            let id = idx + 1;
            s.push_str(&format!(
                "<Relationship Id=\"{}{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"{name}\"/>",
                self.rel_prefix
            ));
        }
        s.push_str("</Relationships>");
        s
    }
}

const RELS_ROOT: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>\
</Relationships>";

fn content_types(media: &[(String, Vec<u8>)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
<Default Extension=\"xml\" ContentType=\"application/xml\"/>\
<Default Extension=\"png\" ContentType=\"image/png\"/>\
<Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/>",
    );
    if media.iter().any(|(n, _)| n.ends_with(".png")) {
        // png 已由 Default 覆盖
    }
    s.push_str(
        "<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>\
<Override PartName=\"/word/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml\"/>\
</Types>",
    );
    s
}

/// 样式表：Normal + ZJName/ZJCert（带大纲级别，导航窗格与自动目录都认）
///
/// **样式名千万别叫 "heading 1/2/3" 或 "标题 1/2"**：WPS/Word 是按样式名解析的，
/// 生成后设 `Range.Style = "标题 2"` 时会先命中我们这份同名样式（里面没有编号定义），
/// 于是证件名落成「标题 2 但没编号」。改成自造名字，让 Office 用回它自带的编号样式。
/// 大纲级别跟着一起摆正：姓名 = 一级，证件名 = 二级。
const STYLES: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
<w:docDefaults><w:rPrDefault><w:rPr>\
<w:rFonts w:ascii=\"宋体\" w:eastAsia=\"宋体\" w:hAnsi=\"宋体\" w:cs=\"宋体\"/>\
<w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/></w:rPr></w:rPrDefault>\
<w:pPrDefault><w:pPr><w:spacing w:after=\"200\" w:line=\"276\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>\
<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"ZJName\"><w:name w:val=\"证件姓名\"/><w:basedOn w:val=\"Normal\"/>\
<w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
<w:spacing w:before=\"200\" w:after=\"0\"/><w:outlineLvl w:val=\"0\"/></w:pPr>\
<w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\"/>\
<w:b/><w:bCs/><w:color w:val=\"000000\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr></w:style>\
<w:style w:type=\"paragraph\" w:styleId=\"ZJCert\"><w:name w:val=\"证件名称\"/><w:basedOn w:val=\"Normal\"/>\
<w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
<w:spacing w:before=\"200\" w:after=\"0\"/><w:outlineLvl w:val=\"1\"/></w:pPr>\
<w:rPr><w:rFonts w:ascii=\"宋体\" w:hAnsi=\"宋体\" w:eastAsia=\"宋体\"/>\
<w:b/><w:bCs/><w:color w:val=\"000000\"/><w:sz w:val=\"28\"/><w:szCs w:val=\"28\"/></w:rPr></w:style>\
</w:styles>";

