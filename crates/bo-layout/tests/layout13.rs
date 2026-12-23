//! Layout round 13 (docs/ui/REPORT.md "Dàn trang vòng 13"): fixes found on a new corpus of
//! feature-dense documents built in the reference word processor (`tests/corpus/doc/r13-*`).
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument};
use bo_model::{
    Block, Document, PageNumberFormat, ParaProps, Paragraph, Run, RunContent, RunProps, Section,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn lay(d: &Document) -> LayoutDocument {
    layout_document(d, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

fn field(instr: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![
            Run::text("Page ", RunProps::default()),
            Run {
                props: RunProps::default(),
                content: vec![RunContent::Field {
                    instr: instr.into(),
                    cached: "1".into(),
                    locked: false,
                    codes: false,
                }],
            },
        ],
    ))
}

fn page_texts(l: &LayoutDocument) -> Vec<String> {
    l.pages
        .iter()
        .map(|p| {
            p.lines
                .iter()
                .flat_map(|l| &l.fragments)
                .map(|f| f.text.as_str())
                .collect::<String>()
        })
        .collect()
}

/// §17.6.12 pgNumType @w:fmt: PAGE without a number switch shows the section's format
/// (r13-08 / r13-28: front matter numbered i, ii in the reference); `\* Arabic` and
/// `\# "0"` keep their own format, `\* MERGEFORMAT` does not.
#[test]
fn page_fields_use_the_section_page_number_format() {
    let mut s1 = Section::new(vec![field("PAGE"), field(" PAGE  \\* MERGEFORMAT ")]);
    s1.layout.page_number_format = PageNumberFormat::LowerRoman;
    s1.page_number_start = Some(4);
    let mut s2 = Section::new(vec![field("PAGE \\* Arabic"), field("PAGE")]);
    s2.layout.page_number_format = PageNumberFormat::UpperLetter;
    let mut s3 = Section::new(vec![field("PAGE")]);
    s3.layout.page_number_format = PageNumberFormat::NumberInDash;
    let d = Document {
        sections: vec![s1, s2, s3],
        ..Default::default()
    };
    let t = page_texts(&lay(&d));
    assert_eq!(t[0], "Page ivPage iv");
    assert_eq!(t[1], "Page 5Page E");
    assert_eq!(t[2], "Page - 6 -");
}

fn exact(props: ParaProps) -> ParaProps {
    ParaProps {
        line_spacing: Some(bo_model::LineSpacing::Exact(bo_model::Twips(400))),
        space_after: Some(bo_model::Twips(0)),
        space_before: Some(bo_model::Twips(0)),
        ..props
    }
}

/// A paragraph of `n` lines (line breaks), 20 pt each.
fn lines(n: usize, props: ParaProps) -> Block {
    let mut content = Vec::new();
    for i in 0..n {
        if i > 0 {
            content.push(RunContent::LineBreak);
        }
        content.push(RunContent::Text(format!("Line{i}")));
    }
    Block::Paragraph(Paragraph::new(
        exact(props),
        vec![Run {
            props: RunProps::default(),
            content,
        }],
    ))
}

fn page_of(l: &LayoutDocument, text: &str) -> usize {
    l.pages
        .iter()
        .position(|p| {
            p.lines
                .iter()
                .flat_map(|l| &l.fragments)
                .any(|f| f.text == text)
        })
        .unwrap_or_else(|| panic!("no {text}"))
}

/// §17.3.1.14 keepNext before a paragraph that cannot leave its first line alone: the
/// heading follows the lines the next paragraph would keep together (r13-04: "Điều 7."
/// before a three-line clause with keepLines moves to the next page in the reference).
#[test]
fn keep_next_takes_the_lines_the_next_paragraph_keeps_together() {
    // A4 with 2 cm margins: 728.5 pt of body; 33 lines of 20 pt leave 68.5 pt, room for
    // the heading and two more lines.
    let case = |next: Block| {
        let mut blocks: Vec<Block> = (0..33).map(|_| lines(1, ParaProps::default())).collect();
        let heading = Block::Paragraph(Paragraph::new(
            exact(ParaProps {
                keep_next: Some(true),
                ..ParaProps::default()
            }),
            vec![Run::text("Heading", RunProps::default())],
        ));
        blocks.push(heading);
        blocks.push(next);
        let d = Document {
            sections: vec![Section::new(blocks)],
            ..Default::default()
        };
        page_of(&lay(&d), "Heading")
    };
    let keep_lines = ParaProps {
        keep_lines: Some(true),
        widow_control: Some(false),
        ..ParaProps::default()
    };
    let widow = ParaProps {
        widow_control: Some(true),
        ..ParaProps::default()
    };
    let free = ParaProps {
        widow_control: Some(false),
        ..ParaProps::default()
    };
    assert_eq!(case(lines(3, keep_lines)), 1);
    assert_eq!(case(lines(3, widow.clone())), 1);
    assert_eq!(case(lines(5, widow)), 0);
    assert_eq!(case(lines(3, free)), 0);
}

fn top_of(l: &LayoutDocument, text: &str) -> (usize, f32) {
    for (pi, p) in l.pages.iter().enumerate() {
        for line in &p.lines {
            if line.fragments.iter().any(|f| f.text == text) {
                return (pi, line.top);
            }
        }
    }
    panic!("no {text}")
}

/// A paragraph ending in a column break keeps a line for its mark at the top of the next
/// column (one column: the next page), then its space after; a page break does not
/// (calibrated in the reference: Calibri 11 pt, the next paragraph 13.44 pt lower, 19.44 pt
/// with 6 pt after; compat 14 and 15, 1 / 2 / 3 columns).
#[test]
fn paragraph_mark_after_a_column_break_takes_a_line() {
    let case = |brk: RunContent, cols: u16, after: i32| {
        let mut sec = Section::new(vec![
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    space_after: Some(bo_model::Twips(after)),
                    ..ParaProps::default()
                },
                vec![Run {
                    props: RunProps::default(),
                    content: vec![RunContent::Text("Ends".into()), brk],
                }],
            )),
            Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("Next", RunProps::default())],
            )),
        ]);
        sec.columns.count = cols;
        sec.columns.space = bo_model::Twips(720);
        let d = Document {
            sections: vec![sec],
            ..Default::default()
        };
        let l = lay(&d);
        let (_, first) = top_of(&l, "Ends");
        let (page, next) = top_of(&l, "Next");
        (page, next - first)
    };
    let (p, dy) = case(RunContent::ColumnBreak, 2, 0);
    assert_eq!(p, 0);
    assert!(dy > 10.0, "{dy}");
    let (_, dy6) = case(RunContent::ColumnBreak, 2, 120);
    assert!((dy6 - dy - 6.0).abs() < 0.01, "{dy6} {dy}");
    let (p, dy1) = case(RunContent::ColumnBreak, 1, 0);
    assert_eq!(p, 1);
    assert!((dy1 - dy).abs() < 0.01, "{dy1} {dy}");
    let (p, dyp) = case(RunContent::PageBreak, 1, 0);
    assert_eq!(p, 1);
    assert!(dyp.abs() < 0.01, "{dyp}");
}

/// A note reference touching the text before it never starts a line (r13-28: the reference
/// keeps "dung.¹" together where BlueDoc moved the "1" alone to the next line).
#[test]
fn note_reference_sticks_to_the_word_before_it() {
    let mut content = Vec::new();
    for i in 0..30 {
        content.push(RunContent::Text(format!(" word{i}.")));
        content.push(RunContent::FootnoteRef(1));
    }
    for right in (0..40).map(|k| k * 97) {
        let para = Block::Paragraph(Paragraph::new(
            ParaProps {
                indent_right: Some(bo_model::Twips(right)),
                align: Some(bo_model::Alignment::Left),
                ..ParaProps::default()
            },
            vec![Run {
                props: RunProps::default(),
                content: content.clone(),
            }],
        ));
        let d = Document {
            sections: vec![Section::new(vec![para])],
            ..Default::default()
        };
        let l = lay(&d);
        for line in &l.pages[0].lines {
            let first = line
                .fragments
                .iter()
                .find(|f| !f.text.trim().is_empty())
                .map(|f| f.text.trim().to_owned());
            assert!(
                first.as_deref().is_some_and(|t| t.starts_with("word")),
                "indent {right}: line starts with {first:?}"
            );
        }
    }
}

/// A square-wrapped picture anchored in a later paragraph but placed (negative offset) beside
/// the lines of an earlier one pushes those lines aside, as the reference word processor
/// does (r13-16: a text box anchored three paragraphs down beside the first lines).
#[test]
fn picture_above_its_anchor_wraps_the_text_before_it() {
    use bo_model::{Anchor, Emu, Image, Wrap, WrapText};
    let text = "Văn bản chảy quanh ảnh đặt phía trên đoạn neo. ".repeat(8);
    let para = |content: Vec<RunContent>| {
        Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run {
                props: RunProps::default(),
                content,
            }],
        ))
    };
    let pic = RunContent::Image(Box::new(Image {
        label: None,
        media: "/word/media/image1.png".into(),
        width: Emu(1_828_800),
        height: Emu(914_400),
        anchor: Some(Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu(0),
            // Far above the third paragraph: over the first paragraph's lines.
            y: Emu(-1_400_000),
            wrap: Wrap::Square,
            wrap_text: WrapText::BothSides,
            ..Default::default()
        }),
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        src: None,
        ole: None,
    }));
    // Lines of the first paragraph that start right of the 144 pt picture.
    let beside = |with: bool| {
        let mut third = vec![RunContent::Text(text.clone())];
        if with {
            third.insert(0, pic.clone());
        }
        let d = Document {
            sections: vec![Section::new(vec![
                para(vec![RunContent::Text(text.clone())]),
                para(vec![RunContent::Text(text.clone())]),
                para(third),
            ])],
            ..Default::default()
        };
        let l = lay(&d);
        let left = l.pages[0]
            .lines
            .iter()
            .filter_map(|ln| ln.fragments.first().map(|f| f.x))
            .fold(f32::MAX, f32::min);
        l.pages[0]
            .lines
            .iter()
            .filter(|ln| matches!(ln.source, bo_layout::LineSource::Body(0)))
            .filter(|ln| ln.fragments.first().is_some_and(|f| f.x > left + 140.0))
            .count()
    };
    assert_eq!(beside(false), 0);
    assert!(beside(true) >= 2, "{}", beside(true));
}
