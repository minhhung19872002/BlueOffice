//! Tracked table cell changes in the markup view (ECMA-376 Part 1, §17.13.5.4 cellIns,
//! §17.13.5.3 cellDel, §17.13.5.6 cellMerge), as the reference shows them in all markup
//! (docs/ui/REPORT.md "Dàn trang vòng 10"): a balloon per change named and coloured by
//! kind, the cell highlighted, and only the markup's own grey changed-line bar.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_layout::PageItem;
use bo_model::{
    Block, CellMerge, Document, ParaProps, Paragraph, RevMark, RevisionInfo, Run, RunProps,
    Section, Table, Twips, VMerge,
};

fn info(id: i32) -> RevisionInfo {
    RevisionInfo {
        id,
        author: "Scratch".into(),
        date: Some("2026-11-29T00:00:00Z".into()),
    }
}

fn engine() -> Engine {
    let mut t = Table::simple(1, 5, Twips(9000));
    let cells = &mut t.rows[0].cells;
    cells[0].props.ins = Some(RevMark {
        info: info(1),
        moved: false,
    });
    cells[1].props.del = Some(RevMark {
        info: info(2),
        moved: false,
    });
    cells[2].props.merge = Some(Box::new(CellMerge {
        info: info(3),
        v_merge: Some(VMerge::Restart),
        v_merge_orig: None,
    }));
    cells[3].props.merge = Some(Box::new(CellMerge {
        info: info(4),
        v_merge: None,
        v_merge_orig: Some(VMerge::Restart),
    }));
    for (i, c) in cells.iter_mut().enumerate() {
        c.blocks = vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(format!("C{i}"), RunProps::default())],
        ))];
    }
    let doc = Document {
        sections: vec![Section::new(vec![Block::Table(t)])],
        ..Document::default()
    };
    let bytes = bo_docx::write_docx(&doc).unwrap();
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "cells.docx").unwrap();
    e
}

#[test]
fn tracked_cells_get_balloons_and_highlights_by_kind() {
    let e = engine();
    let m = e.page_markup(0).unwrap();
    let got: Vec<(&str, &str)> = m
        .balloons
        .iter()
        .map(|b| (b.text.as_str(), b.color.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("Inserted Cells", "#70b7ed"),
            ("Deleted Cells", "#ef70bc"),
            ("Merged Cells", "#e5b030"),
            ("Split Cells", "#c77840"),
        ]
    );
    // One grey markup bar beside the row; the table draws no bar of its own.
    assert_eq!(m.bars.len(), 1);
    let page = &e.layout().unwrap().pages[0];
    // Nothing drawn left of the table (the text starts at the 85 pt margin).
    let left_rules = page
        .items
        .iter()
        .filter(|i| matches!(i, PageItem::Rule { x1, x2, .. } if x1.max(*x2) < 75.0));
    assert_eq!(left_rules.count(), 0);
}
