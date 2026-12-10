//! 核心逻辑的自测：不碰界面、不碰真实名单，全部在临时目录里造数据
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!(
        "zhengjian-test-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

#[test]
fn id_card_validation() {
    assert!(crate::util::id_card_ok("110101199003070003"));
    assert!(!crate::util::id_card_ok("110101199003070001"));
    assert!(!crate::util::id_card_ok("123"));
    assert!(crate::util::id_card_ok("110101900307000"));
}

#[test]
fn scan_parses_structure() {
    let root = tmp("scan");
    let id = "110101199003070003";
    let dir = root.join(format!("张三+{id}"));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(format!("张三+{id}-身份证正面.png")), b"x").unwrap();
    std::fs::write(dir.join(format!("张三+{id}-保安员证+资格证.jpg")), b"x").unwrap();

    let r = crate::scan::scan(&root).unwrap();
    assert_eq!(r.persons.len(), 1);
    let p = &r.persons[0];
    assert_eq!(p.name, "张三");
    assert_eq!(p.id_card, id);
    assert_eq!(p.certs.len(), 2);
    assert!(p.types.contains(&"保安员证+资格证".to_string()));
    assert_eq!(p.missing, vec!["身份证背面".to_string()]);
    assert!(p.issues.is_empty(), "不该有异常：{:?}", p.issues);
}

#[test]
fn scan_flags_bad_folder_name() {
    let root = tmp("scan-bad");
    let id = "110101199003070003";
    let dir = root.join(format!("张三＋{id}")); // 全角＋
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(format!("张三+{id}-身份证正面.png")), b"x").unwrap();

    let r = crate::scan::scan(&root).unwrap();
    let p = &r.persons[0];
    assert_eq!(p.name, "张三");
    assert!(p.issues.iter().any(|s| s.contains("全角")), "{:?}", p.issues);
    assert!(p.issues.iter().any(|s| s.contains("前缀")), "{:?}", p.issues);
}

#[test]
fn update_person_renames_folder_and_certs() {
    let root = tmp("person");
    let id = "110101199003070003";
    let old = format!("张三+{id}");
    let dir = root.join(&old);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(format!("{old}-身份证正面.png")), b"x").unwrap();
    std::fs::write(dir.join(format!("{old}-身份证背面.png")), b"x").unwrap();

    let new_id = "310104198807150000";
    let r = crate::person::update(&root, &old, "李四", new_id).unwrap();
    assert_eq!(r.renamed_files, 2);
    assert_eq!(r.new_dir_name, format!("李四+{new_id}"));

    let d = root.join(r.new_dir_name.clone());
    assert!(d.is_dir());
    assert!(d.join(format!("李四+{new_id}-身份证正面.png")).is_file());
    assert!(d.join(format!("李四+{new_id}-身份证背面.png")).is_file());
}

#[test]
fn update_person_rejects_duplicate_target() {
    let root = tmp("person-dup");
    let a = "110101199003070003";
    let b = "310104198807150000";
    std::fs::create_dir(root.join(format!("张三+{a}"))).unwrap();
    std::fs::create_dir(root.join(format!("李四+{b}"))).unwrap();
    let err = crate::person::update(&root, &format!("张三+{a}"), "李四", b).unwrap_err();
    assert!(err.to_string().contains("已经存在"), "{err}");
}

#[test]
fn cert_add_and_rename() {
    let root = tmp("cert");
    let id = "110101199003070003";
    let person = format!("张三+{id}");
    let dir = root.join(&person);
    std::fs::create_dir(&dir).unwrap();

    let src = root.join("src.png");
    std::fs::write(&src, b"img").unwrap();

    let f = crate::cert::add(&root, &person, "身份证正面", src.to_str().unwrap()).unwrap();
    assert_eq!(f, format!("{person}-身份证正面.png"));

    let nf = crate::cert::rename(&root, &person, &f, "身份证背面").unwrap();
    assert_eq!(nf, format!("{person}-身份证背面.png"));
    assert!(dir.join(&nf).is_file());
    assert!(!dir.join(&f).exists());

    // 同类型重复要拦住
    assert!(crate::cert::add(&root, &person, "身份证背面", src.to_str().unwrap()).is_err());
    // 类型里带分隔符要拦住
    assert!(crate::cert::add(&root, &person, "身份证-正面", src.to_str().unwrap()).is_err());
}

#[test]
fn normalize_plan_and_apply() {
    let root = tmp("norm");
    let id = "110101199003070003";
    let bad_dir = root.join(format!("张三＋{id}"));
    std::fs::create_dir(&bad_dir).unwrap();
    // 文件用的是半角＋前缀 + 大写扩展名，两处都不规范
    std::fs::write(bad_dir.join(format!("张三+{id}-身份证正面.PNG")), b"x").unwrap();

    let plan = crate::normalize::plan(&root).unwrap();
    assert!(plan.iter().any(|i| i.kind == "dir"), "应当规划文件夹改名");
    assert!(plan.iter().any(|i| i.kind == "file"), "应当规划文件改名");

    let rep = crate::normalize::apply(&root, &plan).unwrap();
    assert!(rep.failed.is_empty(), "失败：{:?}", rep.failed);

    let good = root.join(format!("张三+{id}"));
    assert!(good.is_dir());
    assert!(good.join(format!("张三+{id}-身份证正面.png")).is_file());
}

#[test]
fn excel_parse_reads_header_and_rows() {
    use std::io::Write;
    let root = tmp("excel");
    let path = root.join("名单.xlsx");

    // 手搓一个最小 xlsx（calamine 只靠 sharedStrings + sheetData 就能读）
    let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/></Types>"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let wb = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="名单" sheetId="1" r:id="rId1"/></sheets></workbook>"#;
    let wbrels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/></Relationships>"#;
    let sst = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="4" uniqueCount="4"><si><t>姓名</t></si><si><t>身份证号</t></si><si><t>张三</t></si><si><t>110101199003070003</t></si></sst>"#;
    let sheet = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2" t="s"><v>3</v></c></row></sheetData></worksheet>"#;

    {
        let f = std::fs::File::create(&path).unwrap();
        let mut z = zip::ZipWriter::new(f);
        let opt = zip::write::SimpleFileOptions::default();
        for (name, body) in [
            ("[Content_Types].xml", ct),
            ("_rels/.rels", rels),
            ("xl/workbook.xml", wb),
            ("xl/_rels/workbook.xml.rels", wbrels),
            ("xl/sharedStrings.xml", sst),
            ("xl/worksheets/sheet1.xml", sheet),
        ] {
            z.start_file(name, opt).unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    let rows = crate::excel::parse(&path).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].name, "张三");
    assert_eq!(rows[0].id_card, "110101199003070003");
    assert!(rows[0].error.is_empty(), "{}", rows[0].error);
}

#[test]
fn cardgen_builds_word_with_images() {
    let root = tmp("cardgen");
    let id = "110101199003070003";
    let dir = root.join(format!("张三+{id}"));
    std::fs::create_dir(&dir).unwrap();
    for (t, c) in [
        ("身份证正面", [200u8, 210, 230]),
        ("身份证背面", [190, 200, 220]),
        ("保安员证+资格证", [180, 160, 200]),
    ] {
        let img = image::RgbImage::from_pixel(300, 190, image::Rgb(c));
        img.save(dir.join(format!("张三+{id}-{t}.png"))).unwrap();
    }

    let out = root.join("汇编.docx");
    let rules = vec![
        crate::cardgen::MappingRule {
            from: "身份证正面, 身份证背面".into(),
            from_text: "身份证, 身份证".into(),
            layout: "row".into(),
        },
        crate::cardgen::MappingRule {
            from: "保安员证+资格证".into(),
            from_text: "保安员证".into(),
            layout: "column".into(),
        },
    ];
    let types = vec![
        "身份证正面".to_string(),
        "身份证背面".to_string(),
        "保安员证+资格证".to_string(),
    ];
    let opts = crate::cardgen::GenOpts {
        align: "center".into(),
        page_break: false,
        hide_name: false,
        fill_cell: false,
        no_outline: false,
        gap_mode: String::new(),
    };
    let res = crate::cardgen::build_docx(&root, &[], &types, &rules, &opts, &out).unwrap();
    assert_eq!(res.people, 1);
    assert_eq!(res.images, 3);

    // docx 必须是合法 zip，且带 document.xml + 3 张图
    let f = std::fs::File::open(&out).unwrap();
    let mut z = zip::ZipArchive::new(f).unwrap();
    let names: Vec<String> = (0..z.len())
        .map(|i| z.by_index(i).unwrap().name().unwrap().to_string())
        .collect();
    assert!(names.iter().any(|n| n == "word/document.xml"), "{names:?}");
    assert_eq!(
        names.iter().filter(|n| n.starts_with("word/media/")).count(),
        3,
        "{names:?}"
    );

    let mut doc = String::new();
    use std::io::Read;
    z.by_name("word/document.xml")
        .unwrap()
        .read_to_string(&mut doc)
        .unwrap();
    assert_eq!(doc.matches("<w:drawing>").count(), 3);
    assert!(doc.contains("张三"));
    assert!(doc.contains("身份证")); // 映射后的显示名
    assert!(doc.contains("保安员证"));
}

/// 「汉字不使用大纲格式」+「隐藏人名」两个新选项：
/// 前者不该再出现 Heading 样式/大纲级别，后者要留 1pt 空段防相邻表格合并
/// 带序号的多页证件（`-学历1.png`、`-学历2.png`）：照原版 `find_certificate_files` 的规则，
/// 要收进「学历」这一类；排序按末尾数字，不能按字符串（否则 10 会排在 2 前面）。
/// 有精确同名（`-学历.png`）时只认精确的，不被带序号的混进来。
#[test]
fn cardgen_accepts_numbered_cert_files() {
    let root = tmp("cardgen-numbered");
    let id = "110101199003070003";
    let dir = root.join(format!("张三+{id}"));
    std::fs::create_dir(&dir).unwrap();
    for n in [10u32, 2, 1] {
        mk_png(&dir.join(format!("张三+{id}-学历{n}.png")), 120, 80);
    }
    mk_png(&dir.join(format!("张三+{id}-消防设施操作员.png")), 120, 80);
    mk_png(&dir.join(format!("张三+{id}-消防设施操作员1.png")), 120, 80);

    let rep = crate::scan::scan(&root).unwrap();
    let p = &rep.persons[0];
    let files = crate::cardgen::pick_certs(p, "学历");
    assert_eq!(files.len(), 3, "三张带序号的学历图都要收进来");
    let order: Vec<String> = files.iter().map(|c| c.file_name.clone()).collect();
    assert!(order[0].contains("学历1.png"), "{order:?}");
    assert!(order[1].contains("学历2.png"), "{order:?}");
    assert!(order[2].contains("学历10.png"), "{order:?}");

    // 精确同名优先：消防设施操作员只有 1 张（不带序号的），带序号那张不收
    let exact = crate::cardgen::pick_certs(p, "消防设施操作员");
    assert_eq!(exact.len(), 1);
    assert!(exact[0].file_name.ends_with("-消防设施操作员.png"));

    // 缺项检查也要认「学历1」= 有学历
    let rows = crate::cardgen::missing(&root, &[], &["学历".to_string(), "社保".to_string()]).unwrap();
    let row = rows.iter().find(|r| r.name == "张三").unwrap();
    assert_eq!(row.missing, vec!["社保".to_string()], "只有社保是真缺");
    assert_eq!(row.have, 1);
}

#[test]
fn cardgen_no_outline_and_tiny_gap() {
    let root = tmp("cardgen-outline");
    let a = "110101199003070003";
    let b = "310104198807150000";
    for (n, id) in [("张三", a), ("李四", b)] {
        let d = root.join(format!("{n}+{id}"));
        std::fs::create_dir(&d).unwrap();
        mk_png(&d.join(format!("{n}+{id}-身份证正面.png")), 160, 100);
    }
    let types = vec!["身份证正面".to_string()];
    let out = root.join("无大纲.docx");

    // ① 有标题但不用大纲格式
    let opts = crate::cardgen::GenOpts {
        align: "center".into(),
        page_break: false,
        hide_name: false,
        fill_cell: false,
        no_outline: true,
        gap_mode: String::new(),
    };
    crate::cardgen::build_docx(&root, &[], &types, &[], &opts, &out).unwrap();
    let mut doc = String::new();
    {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
        use std::io::Read;
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut doc)
            .unwrap();
    }
    assert!(doc.contains("张三"), "姓名还是要写进去");
    assert!(
        !doc.contains("ZJName") && !doc.contains("ZJCert"),
        "不该再挂带大纲级的样式"
    );
    assert!(!doc.contains("<w:outlineLvl w:val=\"1\"/>"), "不该再有大纲级别");

    // ② 隐藏人名 + 保留极小间距 → 两个人之间有一个 1pt 空段
    let out2 = root.join("只留图.docx");
    let opts2 = crate::cardgen::GenOpts {
        align: "center".into(),
        page_break: false,
        hide_name: true,
        fill_cell: false,
        no_outline: false,
        gap_mode: "tiny".into(),
    };
    crate::cardgen::build_docx(&root, &[], &types, &[], &opts2, &out2).unwrap();
    let mut doc2 = String::new();
    {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out2).unwrap()).unwrap();
        use std::io::Read;
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut doc2)
            .unwrap();
    }
    // 注意：图片自身的 name 属性里也有姓名（那是文件名的元数据，不是正文），所以只查正文文字节点
    assert!(!doc2.contains(">张三<"), "隐藏人名后正文不该出现姓名");
    assert!(doc2.contains("w:line=\"20\""), "应该有 1pt 空段");

    // ③ 选了「完全去掉」就没有这个空段
    let out3 = root.join("无间距.docx");
    let opts3 = crate::cardgen::GenOpts {
        align: "center".into(),
        page_break: false,
        hide_name: true,
        fill_cell: false,
        no_outline: false,
        gap_mode: "none".into(),
    };
    crate::cardgen::build_docx(&root, &[], &types, &[], &opts3, &out3).unwrap();
    let mut doc3 = String::new();
    {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&out3).unwrap()).unwrap();
        use std::io::Read;
        z.by_name("word/document.xml")
            .unwrap()
            .read_to_string(&mut doc3)
            .unwrap();
    }
    assert!(!doc3.contains("w:line=\"20\""), "选「完全去掉」不该留空段");
}

#[test]
fn cardgen_skips_person_without_images() {
    let root = tmp("cardgen-empty");
    let a = "110101199003070003";
    let b = "310104198807150000";
    std::fs::create_dir(root.join(format!("张三+{a}"))).unwrap();
    let dir_b = root.join(format!("李四+{b}"));
    std::fs::create_dir(&dir_b).unwrap();
    // 李四只有一张「其它」类型的图，不勾这个类型
    let img = image::RgbImage::from_pixel(120, 80, image::Rgb([120u8, 120, 120]));
    img.save(dir_b.join(format!("李四+{b}-劳动合同1.png"))).unwrap();

    let out = root.join("汇编2.docx");
    let types = vec!["身份证正面".to_string()];
    let opts = crate::cardgen::GenOpts {
        align: "center".into(),
        page_break: true,
        hide_name: false,
        fill_cell: false,
        no_outline: false,
        gap_mode: String::new(),
    };
    // 谁都没图 → 直接报错，不产出空文档
    assert!(crate::cardgen::build_docx(&root, &[], &types, &[], &opts, &out).is_err());
}

#[test]
fn xlsx_types_and_mapping_roundtrip() {
    let dir = tmp("xlsx");
    let types = vec![
        crate::cardgen::CertType { name: "身份证正面".into() },
        crate::cardgen::CertType { name: "保安员证+资格证".into() },
        crate::cardgen::CertType { name: "劳动合同1".into() },
    ];
    let tp = dir.join("类型.xlsx");
    crate::xlsx_io::export_types(&tp, &types).unwrap();
    let back = crate::xlsx_io::import_types(&tp).unwrap();
    assert_eq!(back.len(), 3);
    assert_eq!(back[1].name, "保安员证+资格证");

    let rules = vec![
        crate::cardgen::MappingRule {
            from: "身份证正面, 身份证背面".into(),
            from_text: "身份证, 身份证".into(),
            layout: "row".into(),
        },
        crate::cardgen::MappingRule {
            from: "学历".into(),
            from_text: "学历证书".into(),
            layout: "column".into(),
        },
    ];
    let mp = dir.join("映射.xlsx");
    crate::xlsx_io::export_mapping(&mp, &rules).unwrap();
    let back = crate::xlsx_io::import_mapping(&mp).unwrap();
    assert_eq!(back.len(), 2, "{:?}", back.iter().map(|r| (&r.from, &r.layout)).collect::<Vec<_>>());
    assert!(back[0].from.contains("身份证正面"));
    assert!(back[0].from.contains("身份证背面"));
    assert_eq!(back[0].layout, "row");
    assert_eq!(back[1].from_text, "学历证书");
    assert_eq!(back[1].layout, "column");
}

#[test]
fn xlsx_records_export() {
    let dir = tmp("xlsx-rec");
    let p = dir.join("记录.xlsx");
    let recs = vec![crate::xlsx_io::GenRecord {
        time: "2026-12-08 17:30:00".into(),
        file: "证件汇编_1.docx".into(),
        people: 3,
        images: 11,
        types: 4,
        page_break: true,
        hide_name: false,
    }];
    crate::xlsx_io::export_records(&p, &recs).unwrap();
    assert!(p.is_file());
    let meta = std::fs::metadata(&p).unwrap();
    assert!(meta.len() > 1000, "xlsx 太小，可能没写进去");
}

fn mk_png(path: &std::path::Path, w: u32, h: u32) {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).unwrap();
    }
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([180u8, 190, 210]));
    img.save(path).unwrap();
}

#[test]
fn intake_reverse_matches_name_and_id() {
    let root = tmp("intake-rev");
    let id = "110101199003070003";
    std::fs::create_dir(root.join(format!("张三+{id}"))).unwrap();
    let src = root.join("散图");
    mk_png(&src.join("张三-身份证正面.png"), 120, 80);
    mk_png(&src.join(format!("扫描_{id}.png")), 120, 80);
    mk_png(&src.join("李四-劳动合同1.png"), 120, 80);

    let plan = crate::intake::plan_reverse(&root, &root, &src, "其他", "", &[]).unwrap();
    assert_eq!(plan.len(), 3);
    let hit: Vec<_> = plan.iter().filter(|i| !i.person_dir.is_empty()).collect();
    assert_eq!(hit.len(), 2, "{:?}", plan.iter().map(|i| (&i.file_name, &i.note)).collect::<Vec<_>>());
    assert!(hit.iter().any(|i| i.target_name == format!("张三+{id}-身份证正面.png")));
    // 身份证号匹配的那张没有类型后缀，落到默认类型
    assert!(hit.iter().any(|i| i.target_name == format!("张三+{id}-其他.png")));
    assert!(plan.iter().any(|i| i.file_name.starts_with("李四") && i.note.contains("对不上")));
}

/// 反向匹配：认得出人、但目标目录里没有 TA 的文件夹 → 计划里标 needs_dir，
/// 执行时按 create_dirs 决定「建」还是「报错」（以前是默默失败，等于白扫一遍）
#[test]
fn intake_missing_person_dir_is_flagged() {
    let root = tmp("intake-needsdir");
    let id = "110101199003070003";
    let dir = format!("张三+{id}");
    std::fs::create_dir(root.join(&dir)).unwrap();
    let src = root.join("散图");
    mk_png(&src.join("张三-身份证正面.png"), 120, 80);
    // 目标换成另一个空目录：人认得出，文件夹却没有
    let dest = root.join("另一个目标");
    std::fs::create_dir(&dest).unwrap();

    let plan = crate::intake::plan_reverse(&root, &dest, &src, "其他", "", &[]).unwrap();
    let it = plan
        .iter()
        .find(|i| !i.person_dir.is_empty())
        .expect("应该认得张三");
    assert!(it.needs_dir, "目标里没有这个人的文件夹，要标出来");
    assert!(!it.conflict, "文件夹都没有，谈不上同名冲突");
    assert!(it.note.contains("没有这个人的文件夹"), "{}", it.note);

    let opts = |create: bool| crate::intake::ApplyOpts {
        move_file: false,
        on_conflict: String::new(),
        create_dirs: create,
        dest_root: dest.to_string_lossy().to_string(),
    };
    // 不建：报「人员文件夹不见了」，不静默丢文件
    let rep = crate::intake::apply(&root, &plan, &opts(false)).unwrap();
    assert_eq!(rep.done, 0);
    assert!(
        rep.failed.iter().any(|s| s.contains("人员文件夹")),
        "{:?}",
        rep.failed
    );

    // 建了：按「姓名+身份证号」建好文件夹，文件归位
    let rep2 = crate::intake::apply(&root, &plan, &opts(true)).unwrap();
    assert_eq!(rep2.done, 1, "{:?}", rep2.failed);
    assert!(dest.join(&dir).join(&it.target_name).is_file());
}

/// 反向匹配：名单里根本没这个人，但文件名写着「姓名+身份证号」→ 标成「新建人员」，
/// 确认后直接建文件夹并把图放进去（不用先回主界面加人）
#[test]
fn intake_reverse_can_create_unknown_person() {
    let root = tmp("intake-newperson");
    let known = "110101199003070003";
    std::fs::create_dir(root.join(format!("张三+{known}"))).unwrap();
    let src = root.join("散图");
    mk_png(&src.join("张三-身份证正面.png"), 120, 80);
    // 王五不在名单里，但文件名给了姓名 + 合法身份证号
    let wid = "130102199505200007";
    mk_png(&src.join(format!("王五+{wid}-劳动合同.png")), 120, 80);
    // 只有姓名、没有号：还是对不上，不能瞎建
    mk_png(&src.join("赵六-学历.png"), 120, 80);

    let plan = crate::intake::plan_reverse(&root, &root, &src, "其他", "", &[]).unwrap();
    let newbie = plan
        .iter()
        .find(|i| i.new_person)
        .expect("应该认出王五是新人员");
    assert_eq!(newbie.person_dir, format!("王五+{wid}"));
    assert_eq!(newbie.person_name, "王五");
    assert_eq!(newbie.cert_type, "劳动合同");
    assert!(newbie.needs_dir);
    assert!(newbie.note.contains("新建"), "{}", newbie.note);
    assert!(
        plan.iter().any(|i| i.file_name.starts_with("赵六") && i.note.contains("对不上")),
        "没有身份证号的不能瞎建"
    );

    let items: Vec<_> = plan.iter().filter(|i| !i.person_dir.is_empty()).cloned().collect();
    let rep = crate::intake::apply(
        &root,
        &items,
        &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: String::new(),
            create_dirs: true,
            dest_root: String::new(),
        },
    )
    .unwrap();
    assert_eq!(rep.done, 2, "{:?}", rep.failed);
    assert!(root
        .join(format!("王五+{wid}"))
        .join(&newbie.target_name)
        .is_file());
}

#[test]
fn intake_sequence_and_apply() {
    let root = tmp("intake-seq");
    let a = format!("张三+{}", "110101199003070003");
    let b = format!("李四+{}", "310104198807150000");
    std::fs::create_dir(root.join(&a)).unwrap();
    std::fs::create_dir(root.join(&b)).unwrap();
    let src = root.join("拍照");
    for i in 1..=4 {
        mk_png(&src.join(format!("IMG_{i}.png")), 100, 70);
    }

    let dirs = vec![a.clone(), b.clone()];
    let types = vec!["身份证正面".to_string(), "身份证背面".to_string()];
    let plan = crate::intake::plan_sequence(&root, &root, &src, &dirs, &types, &[], "", &[]).unwrap();
    let items: Vec<_> = plan.iter().filter(|i| !i.person_dir.is_empty()).cloned().collect();
    assert_eq!(items.len(), 4);
    assert_eq!(items[0].person_dir, a);
    assert!(items[0].target_name.ends_with("-身份证正面.png"));
    assert_eq!(items[1].person_dir, a);
    assert!(items[1].target_name.ends_with("-身份证背面.png"));
    assert_eq!(items[2].person_dir, b);

    let rep = crate::intake::apply(&root, &items, &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: String::new(),
            create_dirs: false,
            dest_root: String::new(),
        })
        .unwrap();
    assert_eq!(rep.done, 4, "{:?}", rep.failed);
    assert!(root.join(&a).join(&items[0].target_name).is_file());

    // 再跑一次：全部命中冲突 → 跳过，不覆盖
    let plan2 = crate::intake::plan_sequence(&root, &root, &src, &dirs, &types, &[], "", &[]).unwrap();
    let rep2 = crate::intake::apply(
        &root,
        &plan2,
        &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: String::new(),
            create_dirs: false,
            dest_root: String::new(),
        },
    )
    .unwrap();
    assert_eq!(rep2.skipped, 4, "冲突应全部跳过：{:?}", rep2.failed);
}

/// 原「照片分类」的做法：手贴一串「姓名+身份证号」，名单目录里没有的人当场建文件夹；
/// 目标已有同名文件时按策略处理（覆盖 / 跳过 / 改名另存）
#[test]
fn intake_manual_people_and_conflict_strategies() {
    let root = tmp("intake-manual");
    let a = format!("张三+{}", "110101199003070003");
    let newbie = format!("王五+{}", "44030119950505000X");
    let src = root.join("拍照");
    for i in 1..=2 {
        mk_png(&src.join(format!("IMG_{i}.png")), 100, 70);
    }
    let types = vec!["身份证正面".to_string(), "身份证背面".to_string()];

    // 只贴一个人：两张图都该归到「王五+…」，而这个人名单目录里还没有
    let plan =
        crate::intake::plan_sequence(&root, &root, &src, &[], &types, &[newbie.clone()], "", &[]).unwrap();
    let items: Vec<_> = plan.iter().filter(|i| !i.person_dir.is_empty()).cloned().collect();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].person_dir, newbie);

    let rep = crate::intake::apply(
        &root,
        &items,
        &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: "skip".into(),
            create_dirs: true,
            dest_root: String::new(),
        },
    )
    .unwrap();
    assert_eq!(rep.done, 2, "{:?}", rep.failed);
    assert!(root.join(&newbie).join(&items[0].target_name).is_file());

    // 再来一遍：跳过 / 覆盖 / 改名三条路
    let plan2 =
        crate::intake::plan_sequence(&root, &root, &src, &[], &types, &[newbie.clone()], "", &[]).unwrap();
    let items2: Vec<_> = plan2.iter().filter(|i| !i.person_dir.is_empty()).cloned().collect();
    assert!(items2.iter().all(|i| i.conflict), "两张图都应标冲突");

    let skip = crate::intake::apply(
        &root,
        &items2,
        &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: "skip".into(),
            create_dirs: false,
            dest_root: String::new(),
        },
    )
    .unwrap();
    assert_eq!(skip.skipped, 2);

    let over = crate::intake::apply(
        &root,
        &items2,
        &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: "overwrite".into(),
            create_dirs: false,
            dest_root: String::new(),
        },
    )
    .unwrap();
    assert_eq!(over.done, 2, "{:?}", over.failed);

    let dup = crate::intake::apply(
        &root,
        &items2,
        &crate::intake::ApplyOpts {
            move_file: false,
            on_conflict: "copy".into(),
            create_dirs: false,
            dest_root: String::new(),
        },
    )
    .unwrap();
    assert_eq!(dup.done, 2, "{:?}", dup.failed);
    // 改名另存出来的是「… (2).png」
    let saved = std::fs::read_dir(root.join(&newbie))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(" (2)"))
        .count();
    assert_eq!(saved, 2, "应该多出两张带序号的图");

    // 手输里混进不像「姓名+身份证号」的行 → 直接报错，不要糊里糊涂地分
    let bad = crate::intake::plan_sequence(&root, &root, &src, &[], &types, &["张三".to_string()], "", &[]);
    assert!(bad.is_err());

    let _ = a;
}


#[test]
fn cert_replace_keeps_extension_in_sync() {
    let root = tmp("cert-replace");
    let id = "110101199003070003";
    let person = format!("张三+{id}");
    let dir = root.join(&person);
    std::fs::create_dir(&dir).unwrap();
    let old = dir.join(format!("{person}-身份证正面.png"));
    mk_png(&old, 120, 80);

    let new_src = root.join("新.jpg");
    let img = image::RgbImage::from_pixel(140, 90, image::Rgb([10u8, 20, 30]));
    img.save(&new_src).unwrap();

    let name = crate::cert::replace(&root, &person, &format!("{person}-身份证正面.png"), new_src.to_str().unwrap())
        .unwrap();
    assert_eq!(name, format!("{person}-身份证正面.jpg"), "扩展名要跟着新图走");
    assert!(dir.join(&name).is_file());
    // 旧扩展名的文件不在了（已进回收站），目录里只剩一个同名不同类型的证件
    assert!(!old.exists());
}

#[test]
fn intake_reverse_defaults_type_to_other() {
    let root = tmp("intake-default");
    let id = "110101199003070003";
    std::fs::create_dir(root.join(format!("张三+{id}"))).unwrap();
    let src = root.join("散图");
    mk_png(&src.join("张三.png"), 100, 70);

    let plan = crate::intake::plan_reverse(&root, &root, &src, "", "", &[]).unwrap();
    assert_eq!(plan.len(), 1);
    assert!(plan[0].target_name.ends_with("-其他.png"), "{}", plan[0].target_name);
}

#[test]
fn default_types_follow_card_txt() {
    // 基准就是 card.txt 的 43 项，顺序也照抄
    let t = crate::cardgen::load_types_for_test();
    assert_eq!(t.len(), 43, "基准应为 43 项，实际 {}", t.len());
    assert_eq!(t[0].name, "身份证正面");
    assert_eq!(t[3].name, "保安员证+等级证");
    assert_eq!(t[42].name, "电子预防接种证");
}

/// 导出的模板要能被自己的导入器认出来（表头对得上，且不带假数据）
#[test]
fn person_template_matches_importer() {
    let dir = tmp("tpl-person");
    let out = dir.join("名单模板.xlsx");
    crate::xlsx_io::export_person_template(&out).unwrap();
    assert!(out.is_file(), "模板没生成");
    let rows = crate::excel::parse(&out).unwrap();
    assert!(rows.is_empty(), "模板里不该带人名，实际 {} 行", rows.len());
}
