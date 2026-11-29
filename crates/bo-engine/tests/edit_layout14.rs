//! Editing-time layout on documents of the round-14 corpus (docs/ui/REPORT.md "Dàn trang
//! vòng 14"): after typing, deleting a paragraph, changing a section setting or resizing
//! a floating object at the start / middle / end, the engine's incrementally updated layout
//! and display lists equal those of the edited document laid out from scratch.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_edit::{Pos, Selection};
use bo_engine::{Command, Engine};
use bo_model::{Block, RunContent};

fn corpus(name: &str) -> Vec<u8> {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/doc")
        .join(name);
    std::fs::read(p).unwrap()
}

fn open(name: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(&corpus(name), name).unwrap();
    e
}

fn select(e: &mut Engine, a: (usize, usize), b: (usize, usize)) {
    let selection = Selection {
        anchor: Pos::new(a.0, a.1),
        focus: Pos::new(b.0, b.1),
    };
    e.command(Command::SetSelection { selection }).unwrap();
}

/// Layout and every page's display list equal a fresh layout of the same document.
fn assert_matches_full(e: &Engine, what: &str) {
    let doc = e.document().unwrap().clone();
    let mut fresh = Engine::with_bundled_fonts();
    fresh.load(doc, "full.docx").unwrap();
    let full = fresh.layout().unwrap();
    let got = e.layout().unwrap();
    assert_eq!(got.pages.len(), full.pages.len(), "{what}: page count");
    for (i, p) in full.pages.iter().enumerate() {
        assert_eq!(
            serde_json::to_string(&got.pages[i]).unwrap(),
            serde_json::to_string(p).unwrap(),
            "{what}: layout of page {i}"
        );
        assert_eq!(
            e.page_json(i).unwrap(),
            fresh.page_json(i).unwrap(),
            "{what}: display list of page {i}"
        );
    }
}

/// Number of body paragraphs (the editing positions' paragraph ids).
fn paragraphs(e: &Engine) -> usize {
    bo_model::index::body_paragraphs(e.document().unwrap()).len()
}

/// The (paragraph id, index offset) of the first floating drawing object of the body.
fn first_float(e: &Engine) -> Option<(usize, usize)> {
    let doc = e.document().unwrap();
    (0..paragraphs(e)).find_map(|id| {
        let p = bo_model::index::para_by_id(doc, id)?;
        bo_model::index::para_index(p)
            .1
            .into_iter()
            .find_map(|span| match &p.runs[span.run].content[span.item] {
                RunContent::Image(img) if img.anchor.is_some() => Some((id, span.start)),
                _ => None,
            })
    })
}

fn edit_everywhere(name: &str) {
    let mut e = open(name);
    let n = paragraphs(&e);
    assert!(n > 4, "{name}: {n} paragraphs");
    for (label, para) in [("start", 0), ("middle", n / 2), ("end", n - 2)] {
        // Type.
        select(&mut e, (para, 0), (para, 0));
        e.command(Command::InsertText {
            text: "Thêm chữ khi sửa ".into(),
        })
        .unwrap();
        assert_matches_full(&e, &format!("{name} type at {label}"));
        // Delete a whole paragraph (its text and mark).
        let para = para.min(paragraphs(&e) - 2);
        select(&mut e, (para, 0), (para + 1, 0));
        e.command(Command::DeleteBackward).unwrap();
        assert_matches_full(&e, &format!("{name} delete paragraph at {label}"));
        // Undo it again.
        e.command(Command::Undo).unwrap();
        assert_matches_full(&e, &format!("{name} undo at {label}"));
    }
    // A section setting: margins and two columns for the caret's section.
    select(&mut e, (n / 2, 0), (n / 2, 0));
    e.command(Command::SetPageSetup {
        setup: bo_edit::PageSetupSpec {
            width: 11_906,
            height: 16_838,
            margin_top: 1_000,
            margin_bottom: 1_000,
            margin_left: 1_500,
            margin_right: 1_000,
            header: 700,
            footer: 700,
            columns: 2,
            column_space: 500,
            ..Default::default()
        },
        scope: bo_edit::SetupScope::Section,
    })
    .unwrap();
    assert_matches_full(&e, &format!("{name} section setup"));
    // Resize / move a floating object when there is one.
    if let Some((para, at)) = first_float(&e) {
        e.command(Command::SetDrawingFrame {
            para,
            at,
            dx: 12.0,
            dy: 18.0,
            width: Some(150.0),
            height: Some(90.0),
        })
        .unwrap();
        assert_matches_full(&e, &format!("{name} resize float"));
    }
}

#[test]
fn line_numbers_per_section() {
    edit_everywhere("r14-04-line-numbers-restart-section.docx");
}

#[test]
fn table_merged_across_pages() {
    edit_everywhere("r14-08-table-merged-across-pages.docx");
}

#[test]
fn floating_tables() {
    edit_everywhere("r14-09-floating-table-wrap.docx");
}

#[test]
fn vertical_text_boxes() {
    edit_everywhere("r14-13-vertical-text-boxes.docx");
}

#[test]
fn footnotes_in_two_columns() {
    edit_everywhere("r14-15-footnotes-two-columns.docx");
}

#[test]
fn endnotes_per_section() {
    edit_everywhere("r14-16-endnotes-per-section.docx");
}

/// Blocks of the body: a document of the corpus has tables, not only paragraphs.
#[test]
fn corpus_files_have_tables_and_floats() {
    let e = open("r14-09-floating-table-wrap.docx");
    let doc = e.document().unwrap();
    assert!(doc
        .sections
        .iter()
        .flat_map(|s| &s.blocks)
        .any(|b| matches!(b, Block::Table(_))));
}
