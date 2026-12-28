//! `.odt` round trips of formatting the corpus comparison found missing.
#![allow(clippy::unwrap_used)]

mod support;

use bo_model::{
    Block, Color, Document, HalfPoints, Lang, ParaProps, Paragraph, Run, RunContent, RunProps,
    Section, Style, StyleKind, Twips, Underline,
};

fn doc_of(runs: Vec<Run>) -> Document {
    Document {
        sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            runs,
        ))])],
        ..Document::default()
    }
}

fn blocks_of(blocks: Vec<Block>) -> Document {
    Document {
        sections: vec![Section::new(blocks)],
        ..Document::default()
    }
}

fn back(doc: &Document) -> Document {
    bo_odf::read_odt(&bo_odf::write_odt(doc).unwrap()).unwrap()
}

fn first(doc: &Document) -> &Paragraph {
    doc.sections[0].blocks[0].as_paragraph().unwrap()
}

/// Runs `a`, `b`… with these properties.
fn runs(props: Vec<RunProps>) -> Vec<Run> {
    ('a'..='z')
        .zip(props)
        .map(|(c, p)| Run::text(c.to_string(), p))
        .collect()
}

// §20.202 fo:language, §20.203 fo:letter-spacing, §20.387 style:text-scale, §20.384
// style:text-position, §20.427 text:display, §20.378 style:text-outline, §20.226
// fo:text-shadow, §20.283 style:font-relief, §20.376 style:text-line-through-type.
#[test]
fn character_formatting_round_trips() {
    let p = |f: &dyn Fn(&mut RunProps)| {
        let mut r = RunProps::default();
        f(&mut r);
        r
    };
    let lang = |v: &str, e: Option<&str>| {
        Some(Lang {
            val: Some(v.into()),
            east_asia: e.map(str::to_owned),
            bidi: None,
        })
    };
    let runs = runs(vec![
        p(&|r| r.lang = lang("vi-VN", None)),
        p(&|r| r.lang = lang("en-US", Some("zh-Hant-TW"))),
        p(&|r| r.lang = lang("fr", None)),
        p(&|r| r.spacing = Some(Twips(-15))),
        p(&|r| r.scale = Some(150)),
        p(&|r| {
            r.size = Some(HalfPoints(26));
            r.position = Some(-6);
        }),
        p(&|r| r.hidden = Some(true)),
        p(&|r| r.outline = Some(true)),
        p(&|r| r.shadow = Some(true)),
        p(&|r| (r.emboss, r.imprint) = (Some(true), Some(false))),
        p(&|r| (r.emboss, r.imprint) = (Some(false), Some(true))),
        p(&|r| (r.strike, r.double_strike) = (Some(false), Some(true))),
        p(&|r| r.kern = Some(HalfPoints(2))),
    ]);
    let doc = doc_of(runs.clone());
    assert_eq!(first(&back(&doc)).runs, runs);
}

// §20.388–§20.392: every underline of ECMA-376 Part 1, §17.18.99 and its colour.
#[test]
fn every_underline_round_trips() {
    let props = Underline::ALL
        .iter()
        .map(|(u, _)| RunProps {
            underline: Some(*u),
            underline_color: (*u == Underline::Wave).then_some(Color { r: 255, g: 0, b: 0 }),
            ..RunProps::default()
        })
        .collect();
    let runs = runs(props);
    assert_eq!(first(&back(&doc_of(runs.clone()))).runs, runs);
}

// §20.277–§20.279: the fonts of the scripts, inherited apart from each other.
#[test]
fn script_fonts_round_trip() {
    let fonts = |latin: Option<&str>, east: Option<&str>, cs: Option<&str>| RunProps {
        font: latin.map(str::to_owned),
        font_east_asia: east.map(str::to_owned),
        font_cs: cs.map(str::to_owned),
        ..RunProps::default()
    };
    let mut doc = doc_of(runs(vec![
        RunProps::default(),
        fonts(Some("Arial"), None, None),
        fonts(Some("Arial"), Some("Arial"), None),
        fonts(None, Some("SimSun"), Some("David")),
    ]));
    let mut normal = Style::new("Normal", "Normal", StyleKind::Paragraph);
    normal.is_default = true;
    normal.rpr = fonts(Some("Times New Roman"), None, None);
    doc.styles.styles.push(normal);
    doc.default_run = fonts(Some("Calibri"), Some("MS Mincho"), None);
    let shown = |d: &Document| -> Vec<[Option<String>; 3]> {
        let base = d
            .styles
            .resolve_paragraph("Normal")
            .1
            .inherit(&d.default_run);
        first(d)
            .runs
            .iter()
            .map(|r| {
                let r = r.props.inherit(&base);
                let latin = r.font.clone();
                [
                    latin.clone(),
                    r.font_east_asia.or_else(|| latin.clone()),
                    r.font_cs.or(latin),
                ]
            })
            .collect()
    };
    let result = back(&doc);
    assert_eq!(shown(&result), shown(&doc));
    // Naming the Latin font for the other scripts is not a font of their own.
    let plain = back(&doc_of(runs(vec![fonts(Some("Arial"), None, None)])));
    assert_eq!(
        first(&plain).runs[0].props,
        fonts(Some("Arial"), None, None)
    );
}

fn para(f: impl FnOnce(&mut ParaProps), content: Vec<RunContent>) -> Block {
    let mut p = ParaProps::default();
    f(&mut p);
    let run = Run {
        props: RunProps::default(),
        content,
    };
    let runs = if run.content.is_empty() {
        Vec::new()
    } else {
        vec![run]
    };
    Block::Paragraph(Paragraph::new(p, runs))
}

fn text(t: &str) -> Vec<RunContent> {
    vec![RunContent::Text(t.into())]
}

// §20.214 fo:orphans, §20.228 fo:widows, §20.404 style:writing-mode, §20.184 fo:break-after.
#[test]
fn widows_direction_and_column_breaks_round_trip() {
    let blocks = vec![
        para(|p| p.widow_control = Some(false), text("a")),
        para(|p| p.bidi = Some(true), text("b")),
        para(
            |_| {},
            vec![RunContent::Text("c".into()), RunContent::ColumnBreak],
        ),
        para(
            |_| {},
            vec![RunContent::Text("d".into()), RunContent::PageBreak],
        ),
    ];
    let doc = Document {
        sections: vec![Section::new(blocks)],
        ..Document::default()
    };
    let b = back(&doc);
    let p = |i: usize| b.sections[0].blocks[i].as_paragraph().unwrap();
    assert_eq!(p(0).props.widow_control, Some(false));
    assert_eq!(p(1).props.bidi, Some(true));
    assert_eq!(p(1).props.widow_control, None);
    let last = |i: usize| p(i).runs.last().unwrap().content.last().cloned();
    assert_eq!(last(2), Some(RunContent::ColumnBreak));
    assert_eq!(last(3), Some(RunContent::PageBreak));
    assert_eq!(b.default_para.widow_control, None);
}

// §20.195 fo:hyphenate, §20.197 fo:hyphenation-ladder-count.
#[test]
fn automatic_hyphenation_round_trips() {
    let mut doc = Document {
        sections: vec![Section::new(vec![
            para(|_| {}, text("a")),
            para(|p| p.suppress_auto_hyphens = Some(true), text("b")),
        ])],
        ..Document::default()
    };
    let off = |d: &Document, i: usize| {
        d.sections[0].blocks[i]
            .as_paragraph()
            .unwrap()
            .props
            .suppress_auto_hyphens
    };
    // Without automatic hyphenation nothing is hyphenated.
    assert!(!back(&doc).hyphenation.auto);
    doc.hyphenation = bo_model::Hyphenation {
        auto: true,
        zone: Some(Twips(227)),
        consecutive_limit: Some(2),
        no_caps: true,
    };
    let b = back(&doc);
    assert_eq!(b.hyphenation, doc.hyphenation);
    assert_eq!((off(&b, 0), off(&b, 1)), (None, Some(true)));
}

// A line without text is as high as its mark's font (ECMA-376 Part 1, §17.3.1.29), in the
// `.docx` written from the `.odt` too.
#[test]
fn an_empty_paragraph_keeps_its_height() {
    let mark = RunProps {
        size: Some(HalfPoints(40)),
        bold: Some(true),
        ..RunProps::default()
    };
    let doc = Document {
        sections: vec![Section::new(vec![para(
            |p| p.mark_run = Some(Box::new(mark.clone())),
            vec![],
        )])],
        ..Document::default()
    };
    let b = back(&doc);
    assert_eq!(first(&b).props.mark_run.as_deref(), Some(&mark));
    let docx = bo_docx::read_docx(&bo_docx::write_docx(&b).unwrap()).unwrap();
    assert_eq!(first(&docx).props.mark_run.as_deref(), Some(&mark));
}

fn txt(s: &str) -> RunContent {
    RunContent::Text(s.into())
}

fn field(instr: &str, cached: &str) -> RunContent {
    RunContent::Field {
        instr: instr.into(),
        cached: cached.into(),
        locked: false,
        codes: false,
    }
}

/// What `runs` hold, in order.
fn items(runs: &[Run]) -> Vec<RunContent> {
    runs.iter().flat_map(|r| r.content.clone()).collect()
}

#[test]
fn fields_without_an_element_in_odf_round_trip() {
    let content = vec![
        txt("Kính gửi "),
        field("MERGEFIELD Ten \\* Upper", "«Tên»"),
        txt(", hình "),
        field("SEQ Hình \\* ARABIC", "3"),
        txt(" và "),
        field("SEQ Bảng \\r 10", "10"),
        txt(". "),
        field("CITATION Ng20 \\l 1066", "(Nguyễn, 2020)"),
    ];
    let doc = blocks_of(vec![para(|_| {}, content.clone())]);
    assert_eq!(items(&first(&back(&doc)).runs), content);
}

/// Fields kept as XML: around several paragraphs, without a result, one inside another.
#[test]
fn field_characters_round_trip() {
    let raw = |x: &str| RunContent::Opaque(bo_model::Raw::new(x, 0));
    let fld = |k: &str| raw(&format!(r#"<w:fldChar w:fldCharType="{k}"/>"#));
    let code = |c: &str| {
        raw(&format!(
            r#"<w:instrText xml:space="preserve">{c}</w:instrText>"#
        ))
    };
    let first_para = vec![
        fld("begin"),
        code(r#" TOC \o "1-3" \h "#),
        fld("separate"),
        txt("Mục 1"),
    ];
    let second = vec![
        txt("Mục 2"),
        fld("end"),
        txt(" x "),
        fld("begin"),
        code(r#" XE "nguồn vốn" "#),
        fld("end"),
        txt("sau"),
    ];
    let doc = blocks_of(vec![
        para(|_| {}, first_para.clone()),
        para(|_| {}, second.clone()),
    ]);
    let got = back(&doc);
    let paras: Vec<_> = got.sections[0]
        .blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(items(&p.runs)),
            _ => None,
        })
        .collect();
    let xml = |v: &[RunContent]| -> Vec<String> {
        v.iter()
            .map(|c| match c {
                RunContent::Opaque(r) => r.xml.to_string(),
                c => format!("{c:?}"),
            })
            .collect()
    };
    assert_eq!(xml(&paras[0]), xml(&first_para));
    assert_eq!(xml(&paras[1]), xml(&second));
}

/// Another producer may leave the separator out: the result must stay in sight.
#[test]
fn a_field_without_a_separator_keeps_its_result() {
    let doc = blocks_of(vec![para(
        |_| {},
        vec![txt("a "), field("QUOTE x", "kết quả"), txt(" b")],
    )]);
    let odt = bo_odf::write_odt(&doc).unwrap();
    let odt = support::with_content(&odt, |x| {
        assert!(x.contains("<field:fieldmark-separator/>"));
        x.replace("<field:fieldmark-separator/>", "")
    });
    let got = bo_odf::read_odt(&odt).unwrap();
    assert_eq!(
        items(&first(&got).runs),
        [txt("a "), field("QUOTE x", "kết quả"), txt(" b")]
    );
}

#[test]
fn form_fields_round_trip() {
    use bo_model::form::*;
    let mut name = FormField::new(
        FormFieldKind::Text(FormTextInput {
            input_type: TextInputType::parse("date"),
            default: "01/01/2026".into(),
            max_length: 10,
            format: "dd/MM/yyyy".into(),
        }),
        Some("Ngay".into()),
    );
    name.calc_on_exit = true;
    name.help_text = Some(FormHelpText {
        auto_text: false,
        text: "Nhập \"ngày\"".into(),
    });
    let mut check = FormField::new(
        FormFieldKind::CheckBox(FormCheckBox {
            size: Some(24),
            default: true,
            checked: Some(false),
        }),
        Some("Dongy".into()),
    );
    check.enabled = false;
    let list = FormField::new(
        FormFieldKind::DropDown(FormDropDown {
            result: Some(1),
            default: None,
            entries: vec!["Hà Nội".into(), "Huế".into()],
        }),
        None,
    );
    let content = vec![
        RunContent::FormField(Box::new(name)),
        txt("05/02/2026"),
        RunContent::FormEnd,
        txt(" "),
        RunContent::FormField(Box::new(check)),
        RunContent::FormEnd,
        RunContent::FormField(Box::new(list)),
        RunContent::FormEnd,
    ];
    let doc = blocks_of(vec![para(|_| {}, content.clone())]);
    assert_eq!(items(&first(&back(&doc)).runs), content);
}

/// Controls around table rows, cells and several paragraphs (ECMA-376 Part 1, §17.5.2.32,
/// §17.5.2.29), which have no element in ODF.
#[test]
fn controls_around_rows_cells_and_paragraphs_round_trip() {
    use bo_model::{Cell, CellProps, ContentControl, ControlKind, Row, RowProps, Table};
    let control = |id: i64, kind: ControlKind, block: bool| ContentControl {
        id: Some(id),
        alias: Some(format!("a < \"{id}\" & b")),
        tag: None,
        kind,
        lock: None,
        placeholder: false,
        block,
        props_xml: None,
        data_binding: None,
        appearance: None,
        color: None,
        temporary: false,
    };
    let cell = |controls: Vec<ContentControl>| Cell {
        props: CellProps {
            controls,
            ..CellProps::default()
        },
        blocks: vec![para(|_| {}, vec![txt("x")])],
    };
    let row = |controls: Vec<ContentControl>, controls_end: u8, c: Vec<ContentControl>| Row {
        props: RowProps {
            controls,
            controls_end,
            ..RowProps::default()
        },
        cells: vec![cell(c), cell(Vec::new())],
    };
    let item = |id| control(id, ControlKind::RepeatingSectionItem, true);
    let rows = vec![
        row(
            vec![control(1, ControlKind::RepeatingSection, true), item(2)],
            1,
            vec![control(3, ControlKind::RichText, true)],
        ),
        row(vec![item(4)], 2, Vec::new()),
        row(Vec::new(), 0, Vec::new()),
    ];
    let start = |c| RunContent::ControlStart(Box::new(c));
    let first_items = vec![start(control(5, ControlKind::Group, true)), txt("one")];
    let last_items = vec![txt("two"), RunContent::ControlEnd(true)];
    let doc = blocks_of(vec![
        Block::Table(Table {
            rows: rows.clone(),
            ..Table::default()
        }),
        para(|_| {}, first_items.clone()),
        para(|_| {}, last_items.clone()),
    ]);
    let got = back(&doc);
    let blocks = &got.sections[0].blocks;
    let Block::Table(t) = &blocks[0] else {
        panic!("no table: {blocks:?}")
    };
    assert_eq!(t.rows.len(), rows.len());
    for (a, b) in rows.iter().zip(&t.rows) {
        assert_eq!(a.props.controls, b.props.controls);
        assert_eq!(a.props.controls_end, b.props.controls_end);
        for (a, b) in a.cells.iter().zip(&b.cells) {
            assert_eq!(a.props.controls, b.props.controls);
        }
    }
    let texts: Vec<_> = blocks[1..]
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(items(&p.runs)),
            _ => None,
        })
        .collect();
    assert_eq!(texts, [first_items, last_items]);
}

#[test]
fn content_controls_round_trip() {
    use bo_model::{ContentControl, ControlKind};
    let kinds = [
        ControlKind::RichText,
        ControlKind::Text { multi_line: true },
        ControlKind::DropDown(vec![("Hà Nội".into(), "HN".into())]),
        ControlKind::ComboBox(vec![("Huế".into(), "HUE".into())]),
        ControlKind::Date {
            format: "dd/MM/yyyy".into(),
            full_date: Some("2026-11-12T00:00:00Z".into()),
            store_as: Some("dateTime".into()),
            lid: Some("vi-VN".into()),
        },
        ControlKind::Checkbox {
            checked: true,
            on: '\u{2612}',
            off: '\u{2610}',
        },
    ];
    let mut runs = Vec::new();
    for (i, kind) in kinds.into_iter().enumerate() {
        let control = ContentControl {
            id: Some(i64::try_from(i).unwrap() + 1),
            alias: Some(format!("Tên \"{i}\"")),
            tag: Some(format!("the_{i}")),
            kind,
            lock: (i == 1).then(|| "sdtLocked".into()),
            placeholder: i == 2,
            block: false,
            props_xml: None,
            data_binding: None,
            appearance: (i == 3).then(|| "tags".into()),
            color: (i == 3).then(|| "C00000".into()),
            temporary: i == 4,
        };
        // The formatting of the text inside is its own.
        let bold = RunProps {
            bold: Some(true),
            ..RunProps::default()
        };
        for (props, c) in [
            (RunProps::default(), txt(" trước ")),
            (
                RunProps::default(),
                RunContent::ControlStart(Box::new(control)),
            ),
            (bold, txt("trong")),
            (RunProps::default(), RunContent::ControlEnd(false)),
        ] {
            runs.push(Run {
                props,
                content: vec![c],
            });
        }
    }
    let mut doc = blocks_of(vec![para(|_| {}, vec![])]);
    let Block::Paragraph(p) = &mut doc.sections[0].blocks[0] else {
        unreachable!()
    };
    p.runs = runs.clone();
    let got = back(&doc);
    let p = first(&got);
    assert_eq!(items(&p.runs), items(&runs));
    let bold: String = p
        .runs
        .iter()
        .filter(|r| r.props.bold == Some(true))
        .flat_map(|r| &r.content)
        .filter_map(|c| match c {
            RunContent::Text(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(bold, "trong".repeat(6));
}

/// The marks of a no-break and an optional hyphen are characters in ODF.
#[test]
fn special_hyphens_round_trip() {
    let content = vec![
        txt("gạch"),
        RunContent::NoBreakHyphen,
        txt("nối"),
        RunContent::SoftHyphen,
        txt("mềm"),
    ];
    let doc = blocks_of(vec![para(|_| {}, content)]);
    let odt = bo_odf::write_odt(&doc).unwrap();
    support::with_content(&odt, |x| {
        assert!(x.contains("gạch\u{2011}nối\u{AD}mềm"), "{x}");
        x.to_owned()
    });
    assert_eq!(items(&first(&back(&doc)).runs), items(&first(&doc).runs));
}

fn header_of(d: &Document, section: usize) -> String {
    let h = d.sections[section].headers.default.as_ref();
    h.and_then(|b| b[0].as_paragraph())
        .map(|p| {
            items(&p.runs)
                .iter()
                .map(|c| match c {
                    RunContent::Text(t) => t.clone(),
                    _ => String::new(),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A section without a header shows that of the section before it (ECMA-376 Part 1, §17.10.5);
/// a master page of ODF has to say it again.
#[test]
fn a_section_keeps_the_header_it_inherits() {
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("một")])]);
    doc.sections[0].headers.default = Some(vec![para(|_| {}, vec![txt("ĐẦU TRANG")])]);
    let mut second = Section::new(vec![para(|_| {}, vec![txt("hai")])]);
    second.page.width = Twips(16838);
    second.page.height = Twips(11906);
    doc.sections.push(second);
    let got = back(&doc);
    assert_eq!(got.sections.len(), 2);
    assert_eq!(header_of(&got, 0), "ĐẦU TRANG");
    assert_eq!(header_of(&got, 1), "ĐẦU TRANG");
}

/// First and even page headers that are switched off are not shown, nor lost.
#[test]
fn headers_switched_off_round_trip() {
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("một")])]);
    doc.sections[0].headers.default = Some(vec![para(|_| {}, vec![txt("mặc định")])]);
    doc.sections[0].headers.first = Some(vec![para(|_| {}, vec![txt("trang đầu")])]);
    doc.sections[0].footers.even = Some(vec![para(|_| {}, vec![txt("trang chẵn")])]);
    // Other applications show them in spite of style:display (§19.475).
    let styles = part(&doc, "styles.xml");
    assert!(!styles.contains("<style:header-first"), "{styles}");
    assert!(!styles.contains("<style:footer"), "{styles}");
    let got = back(&doc);
    assert!(!got.sections[0].title_page);
    assert!(!got.even_and_odd_headers);
    assert!(got.sections[0].headers.first.is_some());
    assert!(got.sections[0].footers.even.is_some());
    assert!(got.sections[0].footers.default.is_none());
    doc.sections[0].title_page = true;
    doc.even_and_odd_headers = true;
    let got = back(&doc);
    assert!(got.sections[0].title_page);
    assert!(got.even_and_odd_headers);
}

/// §5.5.2 text:tracked-changes is an element of headers and footers too.
#[test]
fn tracked_changes_of_a_header_round_trip() {
    let mark = |who: &str| bo_model::RevMark {
        info: bo_model::RevisionInfo {
            author: who.into(),
            date: Some("2026-12-01T10:00:00Z".into()),
            ..bo_model::RevisionInfo::default()
        },
        ..bo_model::RevMark::default()
    };
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("thân")])]);
    let ins = RunProps {
        ins: Some(mark("Nguyễn Văn An")),
        ..RunProps::default()
    };
    let del = RunProps {
        del: Some(mark("Trần Thị Bình")),
        ..RunProps::default()
    };
    let runs = vec![
        Run::text("CÔNG TY".to_owned(), RunProps::default()),
        Run::text(" mới".to_owned(), ins),
        Run::text(" cũ".to_owned(), del),
    ];
    doc.sections[0].headers.default = Some(vec![Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        runs.clone(),
    ))]);
    let got = back(&doc);
    let header = got.sections[0].headers.default.as_ref().unwrap();
    assert_eq!(header.len(), 1);
    let author = |m: &Option<bo_model::RevMark>| m.as_ref().map(|m| m.info.author.clone());
    let seen = |runs: &[Run]| -> Vec<_> {
        runs.iter()
            .map(|r| {
                (
                    r.content.clone(),
                    author(&r.props.ins),
                    author(&r.props.del),
                )
            })
            .collect()
    };
    assert_eq!(seen(&header[0].as_paragraph().unwrap().runs), seen(&runs));
}

/// Text formatting, replies and the resolved state of comments.
#[test]
fn comments_keep_their_text_formatting_and_thread() {
    let bold = RunProps {
        bold: Some(true),
        ..RunProps::default()
    };
    let comment = |id: i32, para: &str, parent: Option<&str>, done: bool| bo_model::Comment {
        id,
        author: "Nguyễn Văn An".into(),
        date: Some("2026-12-01T10:00:00Z".into()),
        blocks: vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![
                Run::text("sửa ".to_owned(), RunProps::default()),
                Run::text("gấp".to_owned(), bold.clone()),
            ],
        ))],
        para_id: Some(para.into()),
        parent_para_id: parent.map(str::to_owned),
        done,
        ..bo_model::Comment::default()
    };
    let mut doc = blocks_of(vec![para(
        |_| {},
        vec![
            RunContent::CommentStart(0),
            RunContent::CommentStart(1),
            txt("văn bản"),
            RunContent::CommentEnd(0),
            RunContent::CommentRef(0),
            RunContent::CommentEnd(1),
            RunContent::CommentRef(1),
        ],
    )]);
    doc.comments = vec![
        comment(0, "00000001", None, true),
        comment(1, "00000002", Some("00000001"), true),
    ];
    let got = back(&doc);
    assert_eq!(got.comments.len(), 2);
    for (a, b) in doc.comments.iter().zip(&got.comments) {
        assert_eq!(a.blocks, b.blocks);
        assert_eq!(a.done, b.done);
    }
    assert!(got.comments[0].parent_para_id.is_none());
    assert_eq!(got.comments[1].parent_para_id, got.comments[0].para_id);
    assert!(got.comments[0].para_id.is_some());
}

fn cell_doc(f: impl FnOnce(&mut bo_model::Table)) -> Document {
    let mut t = bo_model::Table {
        grid: vec![Twips(3000)],
        rows: vec![bo_model::Row {
            cells: vec![bo_model::Cell {
                props: bo_model::CellProps::default(),
                blocks: vec![para(|_| {}, vec![txt("ô")])],
            }],
            ..bo_model::Row::default()
        }],
        ..bo_model::Table::default()
    };
    f(&mut t);
    blocks_of(vec![Block::Table(t), para(|_| {}, vec![])])
}

fn table_of(d: &Document) -> &bo_model::Table {
    match &d.sections[0].blocks[0] {
        Block::Table(t) => t,
        b => panic!("{b:?}"),
    }
}

// §20.426 style:width, §20.340 style:rel-width, §20.404 style:writing-mode.
#[test]
fn table_width_and_direction_round_trip() {
    use bo_model::{TableWidth, TextDirection};
    for w in [
        None,
        Some(TableWidth::Dxa(Twips(3000))),
        Some(TableWidth::Pct(2500)),
    ] {
        let doc = cell_doc(|t| t.props.width = w);
        assert_eq!(table_of(&back(&doc)).props.width, w);
    }
    for d in [
        TextDirection::TbRl,
        TextDirection::BtLr,
        TextDirection::TbLrV,
        TextDirection::TbRlV,
        TextDirection::LrTbV,
    ] {
        let doc = cell_doc(|t| t.rows[0].cells[0].props.text_direction = Some(d));
        let got = back(&doc);
        assert_eq!(
            table_of(&got).rows[0].cells[0].props.text_direction,
            Some(d)
        );
    }
    let doc = cell_doc(|t| {
        t.props.unknown = vec![bo_model::Raw::new("<w:bidiVisual/>", 0)];
        t.props.caption = Some("Bảng \"1\"".into());
        t.props.description = Some("Mô tả".into());
    });
    let got = back(&doc);
    let p = &table_of(&got).props;
    assert_eq!(p.unknown.len(), 1);
    assert_eq!(&*p.unknown[0].xml, "<w:bidiVisual/>");
    assert_eq!(p.caption.as_deref(), Some("Bảng \"1\""));
    assert_eq!(p.description.as_deref(), Some("Mô tả"));
}

// §19.509 style:page-usage, §20.175 fo:background-color; the gutter is part of the margin.
#[test]
fn page_settings_round_trip() {
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("trang")])]);
    doc.pages.mirror_margins = true;
    doc.design.background = Some(Color {
        r: 0xff,
        g: 0xf2,
        b: 0xcc,
    });
    doc.design.display_background_shape = true;
    doc.sections[0].layout.gutter = Twips(284);
    let got = back(&doc);
    assert!(got.pages.mirror_margins);
    assert_eq!(got.design.background, doc.design.background);
    assert!(got.design.display_background_shape);
    assert_eq!(got.sections[0].layout.gutter, Twips(284));
    assert_eq!(got.sections[0].page, doc.sections[0].page);
}

/// A picture of 200 × 100 pixels as far as its header says.
fn picture() -> (String, std::sync::Arc<Vec<u8>>) {
    let mut b = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13];
    b.extend(b"IHDR");
    b.extend(200u32.to_be_bytes());
    b.extend(100u32.to_be_bytes());
    b.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
    b.extend([0, 0, 0, 0]);
    b.extend(b"IDAT");
    ("/word/media/image1.png".into(), b.into())
}

// §20.186 fo:clip, §19.228 draw:transform, §10.3.18 svg:desc.
#[test]
fn cropped_and_turned_pictures_round_trip() {
    use bo_model::{Anchor, Emu, Image, Wrap};
    let (name, bytes) = picture();
    let inline = Image {
        media: name.clone(),
        width: Emu(1_270_000),
        anchor: None,
        shape: None,
        format: None,
        ole: None,
        label: None,
        src: None,
        height: Emu(635_000),
        crop: Some([10_000, 5_000, 20_000, 0]),
        rotation: 900 * 6000,
        description: "Ảnh <1>".into(),
    };
    let floating = Image {
        crop: None,
        rotation: 20 * 60_000,
        anchor: Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu(914_400),
            y: Emu(127_000),
            wrap: Wrap::Square,
            ..Anchor::default()
        }),
        ..inline.clone()
    };
    let shape = Image {
        media: String::new(),
        shape: Some(Box::new(bo_model::Shape {
            preset: "ellipse".into(),
            ..bo_model::Shape::default()
        })),
        ..floating.clone()
    };
    let images = [inline, floating, shape];
    let content = images
        .iter()
        .map(|i| RunContent::Image(Box::new(i.clone())))
        .collect();
    let mut doc = blocks_of(vec![para(|_| {}, content)]);
    doc.media.insert(name, bytes);
    let got = back(&doc);
    let seen: Vec<Image> = items(&first(&got).runs)
        .into_iter()
        .filter_map(|c| match c {
            RunContent::Image(i) => Some(*i),
            _ => None,
        })
        .collect();
    assert_eq!(seen.len(), 3);
    for (a, b) in images.iter().zip(&seen) {
        assert_eq!((a.crop, &a.description), (b.crop, &b.description));
        assert!(
            (a.rotation - b.rotation).abs() < 60,
            "{} {}",
            a.rotation,
            b.rotation
        );
        let at = |i: &Image| i.anchor.as_ref().map(|a| (a.x.0, a.y.0));
        match (at(a), at(b)) {
            (Some((x, y)), Some((bx, by))) => {
                assert!((x - bx).abs() < 1000 && (y - by).abs() < 1000, "{bx} {by}");
            }
            (a, b) => assert_eq!(a, b),
        }
    }
}

// What ODF has no attribute for comes back all the same.
#[test]
fn ligatures_proofing_and_page_direction_round_trip() {
    let effects = bo_model::run_fx::TextEffects {
        ligatures: Some("standardContextual".into()),
        num_form: Some("oldStyle".into()),
        num_spacing: Some("tabular".into()),
        stylistic_sets: Some(vec![1, 7]),
        contextual_alternates: Some(true),
        ..bo_model::run_fx::TextEffects::default()
    };
    let props = RunProps {
        effects: Some(Box::new(effects)),
        no_proof: Some(true),
        ..RunProps::default()
    };
    let mut doc = doc_of(runs(vec![props]));
    doc.sections[0].text_direction = Some(bo_model::TextDirection::TbRl);
    let got = back(&doc);
    assert_eq!(first(&got).runs, first(&doc).runs);
    assert_eq!(
        got.sections[0].text_direction,
        Some(bo_model::TextDirection::TbRl)
    );
}

// The distance of the border from the edge of the page is not one from the text.
#[test]
fn page_borders_from_the_page_edge_stay_where_they_are() {
    let edge = || {
        Some(bo_model::PageBorder {
            line: bo_model::Border {
                style: "double".into(),
                size: 6,
                space: 24,
                color: Some(Color { r: 1, g: 2, b: 3 }),
                ..bo_model::Border::single(6)
            },
            shadow: false,
            frame: false,
        })
    };
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("trang")])]);
    let borders = bo_model::PageBorders {
        top: edge(),
        left: edge(),
        bottom: edge(),
        right: edge(),
        offset_from_page: true,
        display: bo_model::PageBorderDisplay::FirstPage,
        behind: true,
    };
    doc.sections[0].page_borders = Some(borders.clone());
    let got = back(&doc);
    assert_eq!(got.sections[0].page_borders, Some(borders));
    assert_eq!(got.sections[0].page, doc.sections[0].page);
}

/// A part of the file as other applications see it.
fn part(doc: &Document, name: &str) -> String {
    let bytes = bo_odf::write_odt(doc).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut xml = String::new();
    std::io::Read::read_to_string(&mut zip.by_name(name).unwrap(), &mut xml).unwrap();
    xml
}

/// §19.402: a different first page is a master page followed by that of the other pages. The
/// reference refuses a file with `style:header-first` (observed).
#[test]
fn a_first_page_header_alone_is_not_switched_off() {
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("một")])]);
    doc.sections[0].headers.first = Some(vec![para(|_| {}, vec![txt("trang đầu")])]);
    doc.sections[0].title_page = true;
    let styles = part(&doc, "styles.xml");
    assert!(!styles.contains("-first"), "{styles}");
    assert!(
        styles.contains(r#"style:name="StandardFirst" style:page-layout-name="pm1" style:next-style-name="Standard"><style:header>"#),
        "{styles}"
    );
    let content = part(&doc, "content.xml");
    assert!(
        content.contains(r#"style:master-page-name="StandardFirst""#),
        "{content}"
    );
    let got = back(&doc);
    assert!(got.sections[0].title_page);
    assert!(got.sections[0].headers.first.is_some());
    assert!(got.sections[0].headers.default.is_none());
}

/// A first page without a header, a second section with a first page header of its own, and a
/// `style:header-first` (§16.11) of another application.
#[test]
fn different_first_pages_round_trip() {
    let hf = |t: &str| Some(vec![para(|_| {}, vec![txt(t)])]);
    let mut doc = blocks_of(vec![para(|_| {}, vec![txt("một")])]);
    doc.sections[0].headers.default = hf("đầu");
    doc.sections[0].title_page = true;
    let mut second = Section::new(vec![para(|_| {}, vec![txt("hai")])]);
    second.headers.first = hf("trang đầu");
    second.footers.default = hf("chân");
    second.title_page = true;
    second.page_number_start = Some(5);
    doc.sections.push(second);
    let got = back(&doc);
    assert_eq!(got.sections.len(), 2);
    let (a, b) = (&got.sections[0], &got.sections[1]);
    assert!(a.title_page && b.title_page);
    assert_eq!(a.headers, doc.sections[0].headers);
    assert_eq!(b.headers.first, doc.sections[1].headers.first);
    assert_eq!(b.headers.default, doc.sections[0].headers.default);
    assert_eq!(b.footers, doc.sections[1].footers);
    assert_eq!(b.page_number_start, Some(5));

    let bytes = bo_odf::write_odt(&doc).unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut data).unwrap();
        if name == "styles.xml" {
            let xml = String::from_utf8(data).unwrap();
            let at = xml.find(r#"<style:master-page style:name="StandardFirst""#);
            let own = "<style:header-first><text:p>khác</text:p></style:header-first>";
            let (head, tail) = xml.split_at(at.unwrap());
            let head = head.strip_suffix("</style:master-page>").unwrap();
            let tail = tail.replace(r#" style:next-style-name="Standard""#, "");
            data = format!("{head}{own}</style:master-page>{tail}").into_bytes();
        }
        if name == "content.xml" {
            let xml = String::from_utf8(data).unwrap();
            data = xml.replace("StandardFirst", "Standard").into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut out, &data).unwrap();
    }
    let got = bo_odf::read_odt(&out.finish().unwrap().into_inner()).unwrap();
    assert!(got.sections[0].title_page);
    assert_eq!(
        items(
            &got.sections[0].headers.first.as_ref().unwrap()[0]
                .as_paragraph()
                .unwrap()
                .runs
        ),
        [txt("khác")]
    );
}

/// §6.1.2: white space at the start and at the end of a paragraph collapses, also inside
/// `text:deletion` and next to a change mark.
#[test]
fn spaces_beside_changes_do_not_collapse() {
    let del = RunProps {
        del: Some(bo_model::RevMark::default()),
        ..RunProps::default()
    };
    let runs = vec![
        Run::text(" bỏ  hết ".to_owned(), del),
        Run::text(" còn".to_owned(), RunProps::default()),
    ];
    let doc = doc_of(runs);
    let content = part(&doc, "content.xml");
    assert!(
        content.contains("<text:p><text:s/>bỏ <text:s/>hết<text:s/></text:p>"),
        "{content}"
    );
    assert!(content.contains("/><text:s/>còn"), "{content}");
    let text = |d: &Document| -> Vec<_> {
        first(d)
            .runs
            .iter()
            .map(|r| (r.content.clone(), r.props.del.is_some()))
            .collect()
    };
    assert_eq!(text(&back(&doc)), text(&doc));
}

/// Two lists, `1.` `1.1.` and `a)`, of the numbering instances 1 and 2; 3 is a second
/// instance of the definition of 1.
fn two_lists(items: &[(&str, i32, u8)]) -> Document {
    use bo_model::NumFormat::{Decimal, LowerLetter, UpperRoman};
    let level = |ilvl: u8, format, text: &str| bo_model::Level {
        ilvl,
        start: 1,
        format,
        text: text.into(),
        align: bo_model::Alignment::Left,
        ppr: ParaProps::default(),
        rpr: RunProps::default(),
        restart: None,
        suffix: "tab".into(),
        pstyle: None,
        is_lgl: false,
        picture: None,
    };
    let mut doc = blocks_of(
        items
            .iter()
            .map(|(text, num_id, ilvl)| {
                let num = (*num_id > 0).then_some(bo_model::NumRef {
                    num_id: *num_id,
                    ilvl: *ilvl,
                });
                para(|p| p.num = num, vec![txt(text)])
            })
            .collect(),
    );
    doc.numbering.abstracts = vec![
        bo_model::AbstractNum {
            id: 1,
            levels: vec![level(0, UpperRoman, "%1."), level(1, Decimal, "%1.%2.")],
        },
        bo_model::AbstractNum {
            id: 2,
            levels: vec![level(0, LowerLetter, "%1)")],
        },
    ];
    doc.numbering.nums = [(1, 1), (2, 2), (3, 1)]
        .map(|(id, abstract_id)| bo_model::Num {
            id,
            abstract_id,
            start_overrides: vec![],
        })
        .into();
    doc
}

/// The numbers the paragraphs show.
fn numbers(doc: &Document) -> Vec<String> {
    let mut lists = bo_layout::ListCounters::default();
    doc.sections[0]
        .blocks
        .iter()
        .filter_map(|b| b.as_paragraph()?.props.num)
        .filter_map(|n| Some(lists.next(&doc.numbering, n)?.0))
        .collect()
}

/// §19.785 text:continue-list: §19.786 text:continue-numbering goes on with the preceding
/// list only, so a list after another one names the list it continues.
#[test]
fn a_list_goes_on_after_another_list() {
    let doc = two_lists(&[
        ("Điều", 1, 0),
        ("điểm", 2, 0),
        ("Điều", 1, 0),
        ("khoản", 1, 1),
        ("lời", 0, 0),
        ("khoản", 1, 1),
        // Instances of one definition count together (§17.9.15).
        ("Điều", 3, 0),
    ]);
    let want = ["I.", "a)", "II.", "II.1.", "II.2.", "III."];
    assert_eq!(numbers(&doc), want);
    let content = part(&doc, "content.xml");
    let id = |i: usize| {
        let tag = content.split("<text:list ").nth(i).unwrap();
        let tag = tag.split('>').next().unwrap();
        let value = |name: &str| {
            let (_, rest) = tag.split_once(&format!("{name}=\""))?;
            rest.split('"').next()
        };
        (
            value("xml:id").unwrap(),
            value("text:continue-list"),
            value("text:continue-numbering"),
        )
    };
    assert_eq!((id(1).1, id(1).2), (None, None));
    assert_eq!((id(2).1, id(2).2), (None, None));
    assert_eq!(id(3).1, Some(id(1).0));
    assert_eq!((id(4).1, id(4).2), (None, Some("true")));
    assert_eq!(id(5).1, Some(id(4).0));
    assert_eq!(numbers(&back(&doc)), want);
}

/// §5.3.1: a list that continues none starts again, also with the style of one before it.
#[test]
fn a_new_list_of_the_same_style_starts_again() {
    let doc = two_lists(&[("một", 1, 0), ("hai", 1, 0), ("lời", 0, 0), ("ba", 1, 0)]);
    let file = support::with_content(&bo_odf::write_odt(&doc).unwrap(), |xml| {
        xml.replace(r#" text:continue-numbering="true""#, "")
    });
    let got = bo_odf::read_odt(&file).unwrap();
    assert_eq!(numbers(&got), ["I.", "II.", "I."]);
    // And stays so.
    assert_eq!(numbers(&back(&got)), ["I.", "II.", "I."]);
}

/// ECMA-376 Part 1, §17.9.4 isLgl and §17.9.10 lvlRestart have no counterpart in ODF.
#[test]
fn legal_numbers_and_restarts_round_trip() {
    let mut doc = two_lists(&[
        ("Phần", 1, 0),
        ("Điều", 1, 1),
        ("Phần", 1, 0),
        ("Điều", 1, 1),
    ]);
    let level = &mut doc.numbering.abstracts[0].levels[1];
    level.is_lgl = true;
    level.restart = Some(0);
    assert_eq!(numbers(&doc), ["I.", "1.1.", "II.", "2.2."]);
    assert_eq!(numbers(&back(&doc)), numbers(&doc));
}

fn markup(xml: &str) -> Run {
    let raw = bo_model::Raw::new(xml, 0);
    // As the .docx reader has them.
    let content = if bo_model::index::is_math_xml(xml) {
        RunContent::Markup(raw)
    } else {
        RunContent::Opaque(raw)
    };
    Run {
        props: RunProps::default(),
        content: vec![content],
    }
}

fn markup_of(p: &Paragraph) -> Vec<&str> {
    p.runs
        .iter()
        .flat_map(|r| &r.content)
        .filter_map(|c| match c {
            RunContent::Opaque(r) | RunContent::Markup(r) => Some(&*r.xml),
            _ => None,
        })
        .collect()
}

/// §10.4.6 draw:object with a §14.5 math:math document.
#[test]
fn equations_round_trip() {
    let inline = "<m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath>";
    let display = "<m:oMathPara><m:oMath><m:r><w:rPr><w:rFonts w:ascii=\"Cambria Math\"/></w:rPr><m:t>x=1</m:t></m:r></m:oMath></m:oMathPara>";
    let doc = doc_of(vec![
        Run::text("Cho ", RunProps::default()),
        markup(inline),
        Run::text(" và ", RunProps::default()),
        markup(display),
    ]);
    let file = bo_odf::write_odt(&doc).unwrap();
    let pkg = bo_odf::OdfPackage::read(&file).unwrap();
    let math = pkg.file("Object 1/content.xml").unwrap();
    assert!(String::from_utf8_lossy(math).contains("<mfrac>"));
    assert!(pkg.file("Object 2/content.xml").is_some());
    let got = bo_odf::read_odt(&file).unwrap();
    assert_eq!(markup_of(first(&got)), [inline, display]);
    assert_eq!(got.plain_text(), doc.plain_text());
}

/// §8.3 text:table-of-content: a TOC field over whole paragraphs, its end behind the last entry
/// or alone in the paragraph after it.
#[test]
fn table_of_contents_is_an_index_element() {
    let raw = |x: &str| Run {
        props: RunProps::default(),
        content: vec![RunContent::Opaque(bo_model::Raw::new(x, 0))],
    };
    let fld = |k: &str| raw(&format!(r#"<w:fldChar w:fldCharType="{k}"/>"#));
    let code = |c: &str| {
        raw(&format!(
            r#"<w:instrText xml:space="preserve">{c}</w:instrText>"#
        ))
    };
    let text = |t: &str| Run::text(t, RunProps::default());
    let p = |runs| Block::Paragraph(Paragraph::new(ParaProps::default(), runs));
    let doc = |c: &str, alone: bool| {
        let mut last = vec![text("Chương II")];
        let mut after = Vec::new();
        if alone {
            after.push(fld("end"));
        } else {
            last.push(fld("end"));
        }
        blocks_of(vec![
            p(vec![text("Mở đầu")]),
            p(vec![
                fld("begin"),
                code(c),
                fld("separate"),
                text("Chương I"),
            ]),
            p(last),
            p(after),
            p(vec![text("Sau mục lục")]),
        ])
    };
    let marks = |d: &Document| -> Vec<Vec<String>> {
        let runs = |b: &Block| {
            markup_of(b.as_paragraph().unwrap())
                .into_iter()
                .map(str::to_owned)
                .collect()
        };
        d.sections[0].blocks.iter().map(runs).collect()
    };
    let written = |d: &Document| {
        let file = bo_odf::write_odt(d).unwrap();
        let pkg = bo_odf::OdfPackage::read(&file).unwrap();
        let xml = String::from_utf8_lossy(pkg.file("content.xml").unwrap()).into_owned();
        (file, xml)
    };
    let contents = r#" TOC \o "1-2" \h \z \u "#;
    for alone in [false, true] {
        let (file, xml) = written(&doc(contents, alone));
        assert_eq!(xml.matches("<text:table-of-content ").count(), 1);
        assert_eq!(
            xml.matches("<text:table-of-content-entry-template").count(),
            2
        );
        assert!(!xml.contains("fieldmark"), "{xml}");
        let body = xml.split("<text:index-body>").nth(1).unwrap();
        let body = body.split("</text:index-body>").next().unwrap();
        assert_eq!(body.matches("<text:p ").count(), 2, "{body}");
        let got = bo_odf::read_odt(&file).unwrap();
        assert_eq!(got.plain_text(), doc(contents, alone).plain_text());
        assert_eq!(marks(&got), marks(&doc(contents, false)));
        // Of another application: the code from the levels and the links of the entries.
        let other = support::with_content(&file, |x| {
            let at = x.find(" bo:code=").unwrap();
            let end = at + x[at..].find('>').unwrap();
            format!("{}{}", &x[..at], &x[end..])
        });
        let got = bo_odf::read_odt(&other).unwrap();
        assert_eq!(marks(&got), marks(&doc(contents, false)));
    }
    // A list of figures is another table: it stays a field.
    let (_, xml) = written(&doc(r#" TOC \c "Hình" "#, false));
    assert!(!xml.contains("table-of-content") && xml.contains("fieldmark-start"));
}

/// §6.4 text:ruby with §20.300 style:ruby-align.
#[test]
fn phonetic_guides_round_trip() {
    let xml = "<w:ruby><w:rubyPr><w:rubyAlign w:val=\"distributeSpace\"/><w:hps w:val=\"12\"/><w:hpsRaise w:val=\"26\"/><w:hpsBaseText w:val=\"28\"/><w:lid w:val=\"ja-JP\"/></w:rubyPr><w:rt><w:r><w:rPr><w:sz w:val=\"12\"/></w:rPr><w:t xml:space=\"preserve\">hán  tự</w:t></w:r></w:rt><w:rubyBase><w:r><w:rPr><w:sz w:val=\"28\"/></w:rPr><w:t xml:space=\"preserve\">漢字</w:t></w:r></w:rubyBase></w:ruby>";
    let doc = doc_of(vec![Run::text("Chữ ", RunProps::default()), markup(xml)]);
    assert_eq!(markup_of(first(&back(&doc))), [xml]);
    // Another application keeps the element and its styles only.
    let file = support::with_content(&bo_odf::write_odt(&doc).unwrap(), |x| {
        x.replace(" bo:raise=", " bo:x=")
            .replace(" bo:base-size=", " bo:y=")
    });
    let got = bo_odf::read_odt(&file).unwrap();
    let got = markup_of(first(&got))[0].to_owned();
    assert!(got.contains(r#"<w:hps w:val="12"/>"#), "{got}");
    assert!(
        got.contains(r#"<w:rubyAlign w:val="distributeSpace"/>"#),
        "{got}"
    );
}
