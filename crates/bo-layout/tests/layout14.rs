//! Layout round 14 (docs/ui/REPORT.md "Dàn trang vòng 14"): justified line breaking
//! calibrated in the reference word processor, wrap room of an object's effects.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument};
use bo_model::{
    Alignment, Anchor, Block, Document, Emu, HalfPoints, Image, ParaProps, Paragraph, Run,
    RunContent, RunProps, Section, Wrap, WrapText,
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

fn tnr(size: u32, kern: bool) -> RunProps {
    RunProps {
        font: Some("Times New Roman".into()),
        size: Some(HalfPoints(size * 2)),
        kern: kern.then_some(HalfPoints(2)),
        ..Default::default()
    }
}

fn justified(runs: Vec<Run>) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps {
            align: Some(Alignment::Justify),
            ..Default::default()
        },
        runs,
    ))
}

fn line_texts(l: &LayoutDocument) -> Vec<String> {
    l.pages
        .iter()
        .flat_map(|p| &p.lines)
        .map(|ln| {
            ln.fragments
                .iter()
                .map(|f| f.text.as_str())
                .collect::<String>()
        })
        .collect()
}

/// r13-15 (Times New Roman 13 pt, kerning on, 453.55 pt line): the reference keeps "đầy"
/// on the justified line only thanks to the space–"V" kerning pair (−37 / 2048 em) before
/// "Văn"; without the pair the overflow needs c = 0.52 > ½ and the word moves down.
#[test]
fn space_letter_kerning_keeps_a_squeezed_word() {
    let text = "hóa mục tiêu. Văn bản đào tạo đề nghị nhiệm, vụ cơ quan nhân dân cho xã giải pháp đầy đủ báo cáo triển khai.";
    let first_line = |kern: bool| {
        let mut d = Document {
            sections: vec![Section::new(vec![justified(vec![Run::text(
                text,
                tnr(13, kern),
            )])])],
            ..Default::default()
        };
        d.sections[0].page.margin_right = bo_model::Twips(1134);
        line_texts(&lay(&d)).remove(0)
    };
    assert!(
        first_line(true).trim_end().ends_with("đầy"),
        "{}",
        first_line(true)
    );
    assert!(
        first_line(false).trim_end().ends_with("pháp"),
        "{}",
        first_line(false)
    );
}

/// A line that ends in a text-wrapping break (§17.3.3.1 br) is stretched in a justified
/// paragraph unless the document sets doNotExpandShiftReturn (measured, `jc-shiftret`).
#[test]
fn justified_line_ending_in_a_break_is_stretched() {
    let width = |no_expand: bool| {
        let d = Document {
            sections: vec![Section::new(vec![justified(vec![
                Run::text(
                    "Đơn vị ủy ban minh bạch tại nguồn nhân lực bảo mật.",
                    tnr(12, false),
                ),
                Run {
                    props: tnr(12, false),
                    content: vec![RunContent::LineBreak],
                },
                Run::text("Thống nhất thực hiện toàn diện.", tnr(12, false)),
            ])])],
            do_not_expand_shift_return: no_expand,
            ..Default::default()
        };
        let l = lay(&d);
        let ln = &l.pages[0].lines[0];
        ln.fragments
            .iter()
            .filter(|f| !f.text.trim().is_empty())
            .map(|f| f.x + f.width)
            .fold(0.0f32, f32::max)
    };
    // Default A4 margins (left 85.05 pt, right 42.5 pt): the stretched line reaches the
    // right margin at 552.8 pt.
    assert!((width(false) - 552.8).abs() < 0.5, "{}", width(false));
    assert!(width(true) < 400.0, "{}", width(true));
}

/// §20.4.2.6 effectExtent: square wrapping keeps text outside the room an object's
/// effects take (r13-29: a text box with a 1.5 pt outline, effectExtent r = 12 700 EMU,
/// distR = 9 pt: the text beside it starts 10 pt right of its extent).
#[test]
fn square_wrap_keeps_text_outside_the_effect_extent() {
    let start = |effect_r: i64| {
        let pic = RunContent::Image(Box::new(Image {
            label: None,
            media: "/word/media/image1.png".into(),
            width: Emu(2_159_000),
            height: Emu(1_397_000),
            anchor: Some(Anchor {
                h_relative: "column".into(),
                v_relative: "paragraph".into(),
                x: Emu(0),
                y: Emu(0),
                wrap: Wrap::Square,
                wrap_text: WrapText::Right,
                dist: [Emu(0), Emu(0), Emu(114_300), Emu(114_300)],
                effect: [Emu(0), Emu(0), Emu(effect_r), Emu(effect_r)],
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
        let d = Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run {
                    props: RunProps::default(),
                    content: vec![pic, RunContent::Text("chữ bên cạnh ".repeat(30))],
                }],
            ))])],
            ..Default::default()
        };
        let l = lay(&d);
        l.pages[0].lines[0]
            .fragments
            .iter()
            .find(|f| !f.text.trim().is_empty())
            .map(|f| f.x)
            .unwrap()
    };
    // 85.05 + 170 + 9 (+ 1) pt.
    assert!((start(0) - 264.05).abs() < 0.05, "{}", start(0));
    assert!((start(12_700) - 265.05).abs() < 0.05, "{}", start(12_700));
}

/// §17.6.5 docGrid `lines`: single / multiple spaced lines take whole grid lines (times
/// the multiple), the text centred; exact spacing and `snapToGrid` off keep their own
/// heights (measured, `grid-tnr-465`: pitch 23.25 pt).
#[test]
fn document_grid_lines_snap_to_the_pitch() {
    use bo_model::{DocGrid, DocGridType, LineSpacing, Twips};
    let para = |spacing: Option<LineSpacing>, snap: Option<bool>, size: u32| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                line_spacing: spacing,
                snap_to_grid: snap,
                space_after: Some(Twips(0)),
                ..Default::default()
            },
            vec![Run::text("Dòng chữ trên lưới tài liệu.", tnr(size, false))],
        ))
    };
    let mut sec = Section::new(vec![
        para(None, None, 12),
        para(None, None, 12),
        para(Some(LineSpacing::Auto(276)), None, 12),
        para(None, None, 28),
        para(Some(LineSpacing::Exact(Twips(240))), None, 12),
        para(None, Some(false), 12),
        para(None, None, 12),
    ]);
    sec.layout.doc_grid = Some(DocGrid {
        kind: DocGridType::Lines,
        line_pitch: Twips(465),
        char_space: 0,
    });
    let d = Document {
        sections: vec![sec],
        ..Default::default()
    };
    let l = lay(&d);
    let b: Vec<f32> = l.pages[0].lines.iter().map(|ln| ln.baseline).collect();
    let steps: Vec<f32> = b.windows(2).map(|w| w[1] - w[0]).collect();
    // Single → single: one grid line.
    assert!((steps[0] - 23.25).abs() < 0.05, "{steps:?}");
    // Text centred: Times New Roman 12 pt (13.8 pt single) 4.7 pt below the grid line top.
    let top = l.pages[0].lines[0].top;
    assert!((b[0] - top - 15.93).abs() < 0.1, "{}", b[0] - top);
    // The 28 pt line (32.2 pt single) takes two grid lines.
    assert!((l.pages[0].lines[3].height - 46.5).abs() < 0.05);
    // 1.15 lines: 1.15 grid lines.
    assert!((l.pages[0].lines[2].height - 26.74).abs() < 0.05);
    // Exact 12 pt and snapToGrid off keep their heights.
    assert!((l.pages[0].lines[4].height - 12.0).abs() < 0.05);
    assert!(l.pages[0].lines[5].height < 14.0);
}

/// Footnotes of a two-column section are laid out at the column width (r14-15) and flow
/// from the first column to the second, both parts starting at the same height (layout
/// round 15), instead of one page-wide area.
#[test]
fn footnotes_of_columns_go_under_their_column() {
    use bo_model::{Columns, Twips};
    let mut notes = std::collections::BTreeMap::new();
    for id in 1..=2 {
        notes.insert(
            id,
            vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("Chú thích của cột.", tnr(10, false))],
            ))],
        );
    }
    let mut paras = Vec::new();
    for k in 0..40 {
        let mut runs = vec![Run::text(
            "Văn bản trong hai cột có chú thích ở cuối cột. ".repeat(3),
            tnr(11, false),
        )];
        if k == 2 || k == 20 {
            runs.push(Run {
                props: RunProps::default(),
                content: vec![RunContent::FootnoteRef(if k == 2 { 1 } else { 2 })],
            });
        }
        paras.push(Block::Paragraph(Paragraph::new(ParaProps::default(), runs)));
    }
    let mut sec = Section::new(paras);
    sec.columns = Columns {
        count: 2,
        space: Twips(360),
        ..Default::default()
    };
    let d = Document {
        sections: vec![sec],
        footnotes: notes,
        ..Default::default()
    };
    let l = lay(&d);
    let notes: Vec<(f32, f32)> = l.pages[0]
        .lines
        .iter()
        .filter(|ln| ln.fragments.iter().any(|f| f.text.contains("Chú thích")))
        .map(|ln| (ln.fragments[0].x, ln.top))
        .collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[1].0 > notes[0].0 + 100.0, "{notes:?}");
    assert!((notes[1].1 - notes[0].1).abs() < 0.01, "{notes:?}");
    // The body of both columns ends above the area.
    let low = l.pages[0]
        .lines
        .iter()
        .filter(|ln| matches!(ln.source, bo_layout::LineSource::Body(_)))
        .map(|ln| ln.top + ln.height)
        .fold(0.0_f32, f32::max);
    assert!(low <= notes[0].1, "{low} {notes:?}");
}

/// A long footnote referenced in the second column flows under both columns: the page is
/// laid out again so that the first column's text ends above the grown area (layout
/// round 15, fn-06: a 16-line note referenced in the second of three columns).
#[test]
fn long_note_from_a_later_column_flows_under_earlier_ones() {
    use bo_model::{Columns, Twips};
    let mut notes = std::collections::BTreeMap::new();
    notes.insert(
        1,
        vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(
                "Chú thích dài chảy qua các cột của trang. ".repeat(14),
                tnr(10, false),
            )],
        ))],
    );
    let mut paras = Vec::new();
    for k in 0..40 {
        let mut runs = vec![Run::text(
            "Văn bản trong hai cột có chú thích dài ở cột sau. ".repeat(3),
            tnr(11, false),
        )];
        if k == 20 {
            runs.push(Run {
                props: RunProps::default(),
                content: vec![RunContent::FootnoteRef(1)],
            });
        }
        paras.push(Block::Paragraph(Paragraph::new(ParaProps::default(), runs)));
    }
    let mut sec = Section::new(paras);
    sec.columns = Columns {
        count: 2,
        space: Twips(360),
        ..Default::default()
    };
    let d = Document {
        sections: vec![sec],
        footnotes: notes,
        ..Default::default()
    };
    let l = lay(&d);
    let page = l
        .pages
        .iter()
        .find(|p| {
            p.lines.iter().any(|ln| {
                ln.fragments
                    .iter()
                    .any(|f| f.text.contains("Chú thích dài"))
            })
        })
        .unwrap();
    let note: Vec<(f32, f32)> = page
        .lines
        .iter()
        .filter(|ln| !matches!(ln.source, bo_layout::LineSource::Body(_)))
        .filter(|ln| ln.fragments.iter().any(|f| !f.text.trim().is_empty()))
        .map(|ln| (ln.fragments[0].x, ln.top))
        .collect();
    let x0 = note.iter().map(|n| n.0).fold(f32::MAX, f32::min);
    let first: Vec<&(f32, f32)> = note.iter().filter(|n| n.0 < x0 + 50.0).collect();
    let second: Vec<&(f32, f32)> = note.iter().filter(|n| n.0 > x0 + 100.0).collect();
    assert!(!first.is_empty() && !second.is_empty(), "{note:?}");
    let top = first[0].1;
    assert!((second[0].1 - top).abs() < 0.01, "{note:?}");
    // Balanced: the columns differ by at most two lines.
    assert!(first.len().abs_diff(second.len()) <= 2, "{note:?}");
    let low = page
        .lines
        .iter()
        .filter(|ln| matches!(ln.source, bo_layout::LineSource::Body(_)))
        .map(|ln| ln.top + ln.height)
        .fold(0.0_f32, f32::max);
    assert!(low <= top, "{low} {top}");
}

/// §17.6.5 docGrid `linesAndChars` (layout round 15, r14-12, measured): every character
/// advances by its width plus `w:charSpace` / 4096 pt (1157 → 0.28 pt: MS Mincho 11 pt on
/// an 11.28 pt pitch, Times New Roman letters 0.28 pt wider); a paragraph with
/// snapToGrid off keeps its widths.
#[test]
fn character_grid_widens_every_character() {
    use bo_model::{DocGrid, DocGridType, Twips};
    let text = "Lưới ký tự";
    let para = |snap: Option<bool>| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                snap_to_grid: snap,
                ..Default::default()
            },
            vec![Run::text(text, tnr(11, false))],
        ))
    };
    let width = |grid: bool, snap: Option<bool>| {
        let mut sec = Section::new(vec![para(snap)]);
        if grid {
            sec.layout.doc_grid = Some(DocGrid {
                kind: DocGridType::LinesAndChars,
                line_pitch: Twips(387),
                char_space: 1157,
            });
        }
        let d = Document {
            sections: vec![sec],
            ..Default::default()
        };
        let l = lay(&d);
        l.pages[0].lines[0]
            .fragments
            .iter()
            .map(|f| f.width)
            .sum::<f32>()
    };
    let plain = width(false, None);
    let grid = width(true, None);
    let n = text.chars().count() as f32;
    assert!(
        (grid - plain - n * 1157.0 / 4096.0).abs() < 0.05,
        "{plain} {grid}"
    );
    assert!((width(true, Some(false)) - plain).abs() < 0.01);
}
