//! Markup area, layout round 11 (docs/ui/REPORT.md "Dàn trang vòng 11"): where the
//! changed-line bar stands and where the balloon connector of a tracked table cell
//! starts, as measured on the reference word processor (ECMA-376 Part 1, §17.13.5).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::{
    Block, Document, PageSetup, ParaProps, Paragraph, RevMark, RevisionInfo, Run, RunProps,
    Section, Table, Twips,
};

fn info(id: i32) -> RevisionInfo {
    RevisionInfo {
        id,
        author: "Scratch".into(),
        date: Some("2026-11-29T00:00:00Z".into()),
    }
}

fn ins(id: i32, text: &str) -> Run {
    Run::text(
        text,
        RunProps {
            ins: Some(RevMark {
                info: info(id),
                moved: false,
            }),
            ..RunProps::default()
        },
    )
}

/// Letter page with the given left / right margins (points): a paragraph with an
/// insertion, an indented one, one with a negative indent and a table row whose first
/// cell is a tracked insertion.
fn engine(left: i32, right: i32) -> Engine {
    let para = |indent: i32, id: i32| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                indent_left: Some(Twips(indent * 20)),
                ..ParaProps::default()
            },
            vec![Run::text("Body ", RunProps::default()), ins(id, "Ins")],
        ))
    };
    let mut t = Table::simple(1, 3, Twips(6000));
    t.rows[0].cells[0].props.ins = Some(RevMark {
        info: info(9),
        moved: false,
    });
    for (i, c) in t.rows[0].cells.iter_mut().enumerate() {
        c.blocks = vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(format!("C{i}"), RunProps::default())],
        ))];
    }
    let doc = Document {
        sections: vec![Section {
            page: PageSetup {
                width: Twips(12_240),
                height: Twips(15_840),
                margin_top: Twips(1440),
                margin_bottom: Twips(1440),
                margin_left: Twips(left * 20),
                margin_right: Twips(right * 20),
                header: Twips(720),
                footer: Twips(720),
            },
            ..Section::new(vec![para(0, 1), para(72, 2), para(-18, 3), Block::Table(t)])
        }],
        ..Document::default()
    };
    let bytes = bo_docx::write_docx(&doc).unwrap();
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "bars.docx").unwrap();
    e
}

fn bar_xs(e: &Engine) -> Vec<f32> {
    let m = e.page_markup(0).unwrap();
    m.bars.iter().map(|b| b.x).collect()
}

#[test]
fn change_bar_stands_half_the_margin_at_most_half_an_inch_from_the_text() {
    // Reference (100 % and 120 % zoom, 125 % DPI): the bar's left edge at 16.8 / 22.8 /
    // 34.8 / 52.8 / 70.8 / 106.8 pt for left margins 36 / 48 / 72 / 90 / 108 / 144 pt,
    // whatever the paragraph indent or table cell.
    for (margin, want) in [
        (36, 16.8),
        (48, 22.8),
        (72, 34.8),
        (90, 52.8),
        (108, 70.8),
        (144, 106.8),
    ] {
        let e = engine(margin, 72);
        let xs = bar_xs(&e);
        assert!(!xs.is_empty(), "{margin}");
        for x in xs {
            assert!((x - want).abs() < 0.05, "margin {margin}: {x} vs {want}");
        }
    }
}

#[test]
fn right_border_bars_mirror_into_the_right_margin() {
    // Right margins 108 / 36 pt on a 612 pt page: 538.8 / 592.8 pt.
    for (right, want) in [(108, 538.8), (36, 592.8)] {
        let mut e = engine(72, right);
        e.command_json(r#"{"cmd":"setMarkup","changedLines":"right"}"#)
            .unwrap();
        for x in bar_xs(&e) {
            assert!((x - want).abs() < 0.05, "right {right}: {x} vs {want}");
        }
    }
}

#[test]
fn cell_balloon_connector_starts_at_the_row_right_edge() {
    let e = engine(72, 72);
    let m = e.page_markup(0).unwrap();
    let b = m
        .balloons
        .iter()
        .find(|b| b.text == "Inserted Cells")
        .unwrap();
    // Table 6000 twips = 300 pt from the 72 pt margin: the row ends near x 372 (the
    // cell text starts at ~77).
    assert!(b.anchor_x > 360.0 && b.anchor_x < 380.0, "{}", b.anchor_x);
}
