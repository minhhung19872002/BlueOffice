//! Layout round 12 (docs/ui/REPORT.md "Dàn trang vòng 12"): fixes found on the worst
//! pages of the corpus compared with the reference word processor's PDF export.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument};
use bo_model::{Block, Color, Document, ParaProps, Paragraph, Run, RunProps, Section, Twips};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn p(text: &str, props: ParaProps, rp: RunProps) -> Block {
    Block::Paragraph(Paragraph::new(props, vec![Run::text(text, rp)]))
}

fn lay(blocks: Vec<Block>) -> LayoutDocument {
    let d = Document {
        sections: vec![Section::new(blocks)],
        ..Default::default()
    };
    layout_document(&d, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

fn color_of(l: &LayoutDocument, text: &str) -> Color {
    l.pages
        .iter()
        .flat_map(|p| &p.lines)
        .flat_map(|l| &l.fragments)
        .find(|f| f.text.contains(text))
        .unwrap_or_else(|| panic!("no {text}"))
        .color
}

fn hex(s: &str) -> Color {
    Color::from_hex(s).unwrap()
}

/// §17.3.2.6 color auto on shading: white when the fill's Rec. 601 luma rounds below 60,
/// for cell, paragraph and run shading alike (tables-01: "STT" on #1F3A68 is white in the
/// reference); an explicit colour is kept.
#[test]
fn auto_text_is_white_on_dark_shading() {
    let mut t = bo_model::Table::simple(1, 3, Twips(9000));
    for (i, (fill, text)) in [("1F3A68", "Dark"), ("3C3C3C", "Mid"), ("900090", "Purple")]
        .into_iter()
        .enumerate()
    {
        let cell = &mut t.rows[0].cells[i];
        cell.props.shading = Some(hex(fill));
        cell.blocks = vec![p(text, ParaProps::default(), RunProps::default())];
    }
    let red = hex("FF0000");
    t.rows[0].cells[0].blocks.push(p(
        "Red",
        ParaProps::default(),
        RunProps {
            color: Some(red),
            ..RunProps::default()
        },
    ));
    let l = lay(vec![
        Block::Table(t),
        p(
            "ParaShade",
            ParaProps {
                shading: Some(hex("000080")),
                ..ParaProps::default()
            },
            RunProps::default(),
        ),
        p(
            "RunShade",
            ParaProps::default(),
            RunProps {
                shading: Some(hex("3B3B3B")),
                ..RunProps::default()
            },
        ),
        p("Plain", ParaProps::default(), RunProps::default()),
    ]);
    assert_eq!(color_of(&l, "Dark"), Color::WHITE);
    assert_eq!(color_of(&l, "Mid"), Color::BLACK);
    assert_eq!(color_of(&l, "Purple"), Color::WHITE);
    assert_eq!(color_of(&l, "Red"), red);
    assert_eq!(color_of(&l, "ParaShade"), Color::WHITE);
    assert_eq!(color_of(&l, "RunShade"), Color::WHITE);
    assert_eq!(color_of(&l, "Plain"), Color::BLACK);
    assert_eq!(bo_layout::auto_text_on(hex("C80000")), Color::BLACK);
}

fn first_baseline(l: &LayoutDocument, text: &str) -> f32 {
    l.pages[0]
        .lines
        .iter()
        .find(|ln| ln.fragments.iter().any(|f| f.text.contains(text)))
        .unwrap_or_else(|| panic!("no {text}"))
        .baseline
}

/// §17.4.81 trHeight `atLeast` is measured between the row's borders, `exact` includes
/// them (reference PDF: 600-twip rows under sz 12 borders 31.47 pt apart at least, 30 pt
/// exact; the table's last at-least row also leaves its bottom border out).
#[test]
fn at_least_row_height_excludes_its_borders() {
    let table = |rule: bo_model::HeightRule| {
        let mut t = bo_model::Table::simple(3, 1, Twips(9000));
        t.props.borders = Some(bo_model::Borders::all(&bo_model::Border::single(12)));
        for (i, row) in t.rows.iter_mut().enumerate() {
            row.props.height = Some((Twips(600), rule));
            row.cells[0].blocks = vec![p(
                &format!("Row{i}"),
                ParaProps::default(),
                RunProps::default(),
            )];
        }
        lay(vec![
            Block::Table(t),
            p("After", ParaProps::default(), RunProps::default()),
        ])
    };
    let exact = table(bo_model::HeightRule::Exact);
    let least = table(bo_model::HeightRule::AtLeast);
    let pitch = |l: &LayoutDocument| first_baseline(l, "Row2") - first_baseline(l, "Row1");
    assert!((pitch(&exact) - 30.0).abs() < 0.01, "{}", pitch(&exact));
    assert!((pitch(&least) - 31.5).abs() < 0.01, "{}", pitch(&least));
    // Last row: top and bottom borders both outside the 30 pt (its text 1.5 pt below the
    // top border, the next paragraph's 1.5 + 30 + 1.5 pt below the row top).
    let tail = |l: &LayoutDocument| first_baseline(l, "After") - first_baseline(l, "Row2");
    assert!((tail(&least) - 31.5).abs() < 0.01, "{}", tail(&least));
}

/// §17.3.1.33 line spacing below single (`auto`, 0.5 … 0.9 lines): the reference scales
/// the room above the baseline too, so the first baseline of a 0.5-line Arial 10 pt
/// paragraph is half its single-spaced one; the line pitch is unchanged.
#[test]
fn multiple_below_one_scales_the_baseline() {
    let para = |m: u32| {
        p(
            "Spaced text that is long enough to wrap onto a second line of the page when the \
             body is narrow enough, which it is for this text block on a letter page today.",
            ParaProps {
                line_spacing: Some(bo_model::LineSpacing::Auto(m)),
                space_after: Some(Twips(0)),
                space_before: Some(Twips(0)),
                ..ParaProps::default()
            },
            RunProps {
                font: Some("Arial".into()),
                size: Some(bo_model::HalfPoints(20)),
                ..RunProps::default()
            },
        )
    };
    let single = lay(vec![para(240)]);
    let half = lay(vec![para(120)]);
    let top = |l: &LayoutDocument| l.pages[0].lines[0].top;
    let b1 = single.pages[0].lines[0].baseline - top(&single);
    let b2 = half.pages[0].lines[0].baseline - top(&half);
    assert!((b2 - b1 / 2.0).abs() < 0.01, "{b1} {b2}");
    let pitch = |l: &LayoutDocument| l.pages[0].lines[1].baseline - l.pages[0].lines[0].baseline;
    let h1 = single.pages[0].lines[0].height;
    assert!(
        (pitch(&half) - h1 / 2.0).abs() < 0.05,
        "{} {h1}",
        pitch(&half)
    );
}

/// §17.11.23 endnote separator after the body: the reference lays it out without the
/// Normal space before (0 / 6 / 12 pt before, lines 1 / 1.3 / 1.5: the first endnote
/// stays put); footnote separators keep it (layout round 3).
#[test]
fn endnote_separator_takes_no_space_before() {
    let gap = |before: i32| {
        let body = Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![
                Run::text("Body", RunProps::default()),
                Run {
                    content: vec![bo_model::RunContent::EndnoteRef(1)],
                    ..Run::text("", RunProps::default())
                },
            ],
        ));
        let mut d = Document {
            sections: vec![Section::new(vec![body])],
            default_para: ParaProps {
                space_before: Some(Twips(before)),
                space_after: Some(Twips(0)),
                ..ParaProps::default()
            },
            ..Default::default()
        };
        d.endnotes
            // The endnote text style sets its own space before (0), as EndnoteText does.
            .insert(
                1,
                vec![p(
                    "Note text",
                    ParaProps {
                        space_before: Some(Twips(0)),
                        ..ParaProps::default()
                    },
                    RunProps::default(),
                )],
            );
        let l = layout_document(&d, &mut fonts(), &mut LayoutCache::new()).unwrap();
        first_baseline(&l, "Note text") - first_baseline(&l, "Body")
    };
    let (a, b) = (gap(0), gap(240));
    assert!((a - b).abs() < 0.01, "{a} {b}");
}

/// §17.11.16 noEndnote: endnotes printed at the end of sections (§17.11.22 pos sectEnd) wait
/// for the end of the next section, or of the document.
#[test]
fn suppressed_endnotes_go_to_the_next_section() {
    let page_of = |hold: [bool; 2], what: &str| {
        let section = |i: i32| {
            let body = Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run {
                    content: vec![bo_model::RunContent::EndnoteRef(i)],
                    ..Run::text("", RunProps::default())
                }],
            ));
            let mut s = Section::new(vec![body]);
            s.layout.no_endnote = hold[i as usize - 1];
            s
        };
        let mut d = Document {
            sections: vec![section(1), section(2)],
            ..Default::default()
        };
        d.endnote_pr.pos = Some(bo_model::NotePos::SectEnd);
        for (i, t) in [(1, "First note"), (2, "Second note")] {
            let note = p(t, ParaProps::default(), RunProps::default());
            d.endnotes.insert(i, vec![note]);
        }
        let l = layout_document(&d, &mut fonts(), &mut LayoutCache::new()).unwrap();
        l.pages.iter().position(|page| {
            page.lines
                .iter()
                .any(|ln| ln.fragments.iter().any(|f| f.text.contains(what)))
        })
    };
    assert_eq!(page_of([false, false], "First note"), Some(0));
    assert_eq!(page_of([true, false], "First note"), Some(1));
    assert_eq!(page_of([true, false], "Second note"), Some(1));
    assert_eq!(page_of([true, true], "First note"), Some(1));
}
