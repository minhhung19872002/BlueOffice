//! `.odt` round trips of formatting the corpus comparison found missing.
#![allow(clippy::unwrap_used)]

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
