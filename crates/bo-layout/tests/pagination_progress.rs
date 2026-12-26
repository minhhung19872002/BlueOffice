//! Pagination ends for every table: each page passed takes a part of it (ECMA-376 Part 1,
//! §17.4.49 tblHeader, §17.4.6 cantSplit, §17.4.80 trHeight).
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument};
use bo_model::{
    Block, Cell, CellProps, Columns, Document, HeightRule, ParaProps, Paragraph, Row, RowProps,
    Run, RunProps, Section, SectionBreak, Table, Twips,
};
use bo_text::FontManager;
use std::time::Duration;

/// Lay `d` out on another thread; a layout that does not end fails the test.
fn lay(d: Document) -> LayoutDocument {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        let mut fm = FontManager::new();
        fm.add_fonts_from_dir(&dir);
        let _ = tx.send(layout_document(&d, &mut fm, &mut LayoutCache::new()).unwrap());
    });
    rx.recv_timeout(Duration::from_secs(20))
        .expect("the layout ends within 20 s")
}

fn para(t: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run::text(t, RunProps::default())],
    ))
}

/// A row of `lines` paragraphs "`name` n", `height` twips tall.
fn row(name: &str, lines: usize, height: i32, rule: HeightRule, header: bool, whole: bool) -> Row {
    Row {
        props: RowProps {
            height: Some((Twips(height), rule)),
            header,
            cant_split: whole,
            ..Default::default()
        },
        cells: vec![Cell {
            props: CellProps::default(),
            blocks: (0..lines).map(|n| para(&format!("{name} {n}"))).collect(),
        }],
    }
}

/// A4 with 2 cm margins (14570 twips of text height) holding a table of `rows`.
fn doc(rows: Vec<Row>) -> Document {
    let mut s = Section::new(vec![
        Block::Table(Table {
            grid: vec![Twips(9000)],
            rows,
            ..Default::default()
        }),
        para("end"),
    ]);
    s.page.width = Twips(11906);
    s.page.height = Twips(16838);
    s.page.margin_top = Twips(1134);
    s.page.margin_bottom = Twips(1134);
    s.page.margin_left = Twips(1134);
    s.page.margin_right = Twips(1134);
    Document {
        sections: vec![s],
        ..Default::default()
    }
}

fn pages(l: &LayoutDocument) -> Vec<String> {
    (0..l.pages.len()).map(|i| l.page_text(i)).collect()
}

use HeightRule::{AtLeast, Exact};

/// The reported file: a row that cannot split and fits a page only without the header.
#[test]
fn row_that_does_not_fit_below_the_repeated_header() {
    let p = pages(&lay(doc(vec![
        row("header", 1, 4000, AtLeast, true, false),
        row("row", 1, 13000, AtLeast, false, true),
    ])));
    assert_eq!(p.len(), 2, "{p:?}");
    assert!(p[0].contains("header") && !p[0].contains("row"), "{p:?}");
    assert!(p[1].contains("row") && !p[1].contains("header"), "{p:?}");
}

/// Rows taller than a page, headers as tall as one, exact heights, splitting rows.
#[test]
fn every_page_takes_a_part_of_the_table() {
    for header in [500, 4000, 14000, 14560, 20000] {
        for (lines, height, rule, whole) in [
            (1, 13000, AtLeast, true),
            (1, 13000, AtLeast, false),
            (1, 13000, Exact, false),
            (1, 30000, AtLeast, true),
            (1, 30000, AtLeast, false),
            (1, 30000, Exact, false),
            (120, 0, AtLeast, false),
            (120, 0, AtLeast, true),
        ] {
            let d = doc(vec![
                row("header", 1, header, AtLeast, true, false),
                row("a", lines, height, rule, false, whole),
                row("b", lines, height, rule, false, whole),
            ]);
            for columns in [1, 2] {
                let mut d = d.clone();
                if columns == 2 {
                    // Columns that start below other text.
                    let mut first = Section::new((0..20).map(|_| para("text")).collect());
                    first.page = d.sections[0].page;
                    d.sections[0].columns = Columns::equal(2, Twips(720));
                    d.sections[0].break_type = SectionBreak::Continuous;
                    d.sections.insert(0, first);
                }
                let p = pages(&lay(d));
                let case = format!("{header} {lines} {height} {rule:?} {whole} {columns}");
                assert!(p.len() <= 130 * 2, "{case}: {} pages", p.len());
                let all = p.join("\n");
                assert!(all.contains("end"), "{case}");
                // Nothing of the rows is lost.
                for n in 0..lines {
                    for name in ["a", "b"] {
                        assert!(
                            all.lines().any(|l| l.trim() == format!("{name} {n}")),
                            "{case}: {name} {n}"
                        );
                    }
                }
            }
        }
    }
}

/// A header that leaves room is still repeated on every page.
#[test]
fn headers_are_repeated_when_the_row_fits_below_them() {
    let mut rows = vec![row("header", 1, 1000, AtLeast, true, false)];
    rows.extend((0..5).map(|n| row(&format!("r{n}"), 1, 6000, AtLeast, false, true)));
    let p = pages(&lay(doc(rows)));
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p.iter().all(|t| t.contains("header")), "{p:?}");
}
