//! Session tests of the table tools: every command is one undo step and undo/redo
//! restores the document exactly.

use super::*;
use crate::table_tools::{AutoFit, SortKey, SortKind};
use bo_model::{HeightRule, Run, TableWidth, TextDirection};

fn para(text: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run::text(text, RunProps::default())],
    ))
}

fn doc(paras: &[&str]) -> Document {
    Document {
        sections: vec![Section::new(paras.iter().map(|t| para(t)).collect())],
        ..Default::default()
    }
}

fn table(s: &Session) -> Table {
    s.doc().sections[0]
        .blocks
        .iter()
        .find_map(|b| match b {
            Block::Table(t) => Some(t.clone()),
            _ => None,
        })
        .expect("a table")
}

fn column(s: &Session, c: usize) -> Vec<String> {
    table(s)
        .rows
        .iter()
        .map(|r| crate::table_tools::cell_text(&r.cells[c]))
        .collect()
}

fn select(s: &mut Session, a: (usize, usize), b: (usize, usize)) {
    s.set_selection(Selection {
        anchor: Pos::new(a.0, a.1),
        focus: Pos::new(b.0, b.1),
    });
}

/// Undo everything (back to `original`), redo everything (back to `edited`).
fn round_trip(s: &mut Session, original: &Document) {
    let edited = s.doc().clone();
    while s.undo() {}
    assert_eq!(s.doc(), original);
    while s.redo() {}
    assert_eq!(s.doc(), &edited);
}

/// Text → table (tabs) → sort → distribute → AutoFit → direction → wrap → text.
#[test]
fn table_tools_are_undoable() {
    let mut s = Session::new(doc(&[
        "Tên\tSố",
        "Đức\t10",
        "An\t9",
        "Ánh\t100",
        "sau bảng",
    ]));
    let original = s.doc().clone();
    // The selection ends at the start of the fifth paragraph: four rows.
    select(&mut s, (0, 0), (4, 0));
    s.edit_table(&TableEdit::FromText {
        separator: "\t".into(),
        cols: None,
    })
    .unwrap();
    let t = table(&s);
    assert_eq!((t.rows.len(), t.grid.len()), (4, 2));
    assert_eq!(column(&s, 0), ["Tên", "Đức", "An", "Ánh"]);
    // The paragraph after the selection stays after the table.
    assert!(matches!(s.doc().sections[0].blocks[1], Block::Paragraph(_)));

    // Caret in the table: sort the rows below the header by the second column, as numbers.
    s.set_selection(Selection::caret(Pos::new(0, 0)));
    s.edit_table(&TableEdit::Sort {
        keys: vec![SortKey {
            column: 1,
            kind: SortKind::Number,
            descending: false,
        }],
        header: true,
    })
    .unwrap();
    assert_eq!(column(&s, 1), ["Số", "9", "10", "100"]);
    s.edit_table(&TableEdit::Sort {
        keys: vec![SortKey {
            column: 0,
            kind: SortKind::Text,
            descending: true,
        }],
        header: true,
    })
    .unwrap();
    assert_eq!(column(&s, 0), ["Tên", "Đức", "Ánh", "An"]);

    s.edit_table(&TableEdit::DistributeRows {
        heights: vec![300, 300, 600, 400],
    })
    .unwrap();
    assert!(table(&s)
        .rows
        .iter()
        .all(|r| r.props.height == Some((Twips(400), HeightRule::AtLeast))));
    s.edit_table(&TableEdit::AutoFit {
        mode: AutoFit::Contents,
        widths: vec![1500, 900],
    })
    .unwrap();
    let t = table(&s);
    assert_eq!(t.grid, vec![Twips(1500), Twips(900)]);
    assert_eq!(t.props.width, Some(TableWidth::Auto));
    s.edit_table(&TableEdit::DistributeColumns).unwrap();
    assert_eq!(table(&s).grid, vec![Twips(1200), Twips(1200)]);
    s.edit_table(&TableEdit::AutoFit {
        mode: AutoFit::Window,
        widths: Vec::new(),
    })
    .unwrap();
    // The default section is 11906 twips wide with 1134 + 850 twips margins... whatever
    // its text width is, the columns fill it exactly.
    let page = &s.doc().sections[0].page;
    let text_w = page.width.0 - page.margin_left.0 - page.margin_right.0;
    assert_eq!(table(&s).grid.iter().map(|g| g.0).sum::<i32>(), text_w);
    s.edit_table(&TableEdit::TextDirection {
        dir: Some(TextDirection::BtLr),
    })
    .unwrap();
    assert_eq!(
        s.format_state().table.unwrap().direction,
        Some(TextDirection::BtLr)
    );
    s.edit_table(&TableEdit::Wrap { around: true }).unwrap();
    assert!(s.format_state().table.unwrap().wrap);
    s.edit_table(&TableEdit::ToText {
        separator: ";".into(),
    })
    .unwrap();
    assert!(s.format_state().table.is_none());
    let texts: Vec<String> = (0..s.paragraph_count())
        .map(|i| s.para_text(i).unwrap_or_default())
        .collect();
    assert_eq!(texts, ["Tên;Số", "Đức;10", "Ánh;100", "An;9", "sau bảng"]);
    round_trip(&mut s, &original);
}

#[test]
fn paragraphs_become_cells() {
    let mut s = Session::new(doc(&["một", "hai", "ba"]));
    let original = s.doc().clone();
    select(&mut s, (0, 0), (2, 2));
    s.edit_table(&TableEdit::FromText {
        separator: "\n".into(),
        cols: Some(2),
    })
    .unwrap();
    let t = table(&s);
    assert_eq!((t.rows.len(), t.grid.len()), (2, 2));
    assert_eq!(column(&s, 1), ["hai", ""]);
    // The table was the last block: an empty paragraph follows it.
    assert_eq!(s.doc().sections[0].blocks.len(), 2);
    round_trip(&mut s, &original);
}

#[test]
fn sort_refuses_merged_rows() {
    let mut s = Session::new(doc(&["a", "b"]));
    select(&mut s, (0, 0), (1, 1));
    s.edit_table(&TableEdit::FromText {
        separator: ",".into(),
        cols: None,
    })
    .unwrap();
    select(&mut s, (0, 0), (1, 0));
    s.edit_table(&TableEdit::MergeCells).unwrap();
    let sort = TableEdit::Sort {
        keys: vec![SortKey {
            column: 0,
            kind: SortKind::Text,
            descending: false,
        }],
        header: false,
    };
    assert!(matches!(
        s.edit_table(&sort),
        Err(EditError::Unsupported(_))
    ));
}

/// Plain texts of the body blocks (a table as its rows joined with "|").
fn blocks_text(s: &Session) -> Vec<String> {
    s.doc().sections[0]
        .blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => p.plain_text(),
            Block::Table(t) => t
                .rows
                .iter()
                .map(|r| {
                    r.cells
                        .iter()
                        .map(crate::table_tools::cell_text)
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .collect::<Vec<_>>()
                .join("|"),
            Block::Opaque(_) => String::new(),
        })
        .collect()
}

/// Sort with track changes on (ECMA-376 Part 1, §17.13.5.12 / §17.13.5.19 on rows):
/// rows that keep their relative order are untouched, the others are deleted where
/// they were and inserted where they go; accepting gives the sorted table, rejecting
/// the original one; one undo step.
#[test]
fn tracked_sort_records_moved_rows() {
    let mut s = Session::new(doc(&["Tên", "Cam", "An", "Bưởi", "Dừa", "sau"]));
    select(&mut s, (0, 0), (5, 0));
    s.edit_table(&TableEdit::FromText {
        separator: ",".into(),
        cols: None,
    })
    .unwrap();
    let before = s.doc().clone();
    s.set_track_changes(true);
    select(&mut s, (0, 0), (0, 0));
    s.edit_table(&TableEdit::Sort {
        keys: vec![SortKey {
            column: 0,
            kind: SortKind::Text,
            descending: false,
        }],
        header: true,
    })
    .unwrap();
    let t = table(&s);
    // Sorted: Tên | An Bưởi Cam Dừa. In place: An, Bưởi, Dừa (their order is kept);
    // Cam moves: deleted where it was, inserted after Bưởi.
    let rows: Vec<(String, bool, bool)> = t
        .rows
        .iter()
        .map(|r| {
            (
                crate::table_tools::cell_text(&r.cells[0]),
                r.props.del.is_some(),
                r.props.ins.is_some(),
            )
        })
        .collect();
    let row = |t: &str, del: bool, ins: bool| (t.to_owned(), del, ins);
    assert_eq!(
        rows,
        [
            row("Tên", false, false),
            row("Cam", true, false),
            row("An", false, false),
            row("Bưởi", false, false),
            row("Cam", false, true),
            row("Dừa", false, false),
        ]
    );
    let tracked = s.doc().clone();
    assert!(s.resolve_revisions(None, true).unwrap() > 0);
    assert_eq!(blocks_text(&s), ["Tên|An|Bưởi|Cam|Dừa", "sau"]);
    assert!(s.undo());
    assert_eq!(s.doc(), &tracked);
    s.resolve_revisions(None, false).unwrap();
    assert_eq!(blocks_text(&s), ["Tên|Cam|An|Bưởi|Dừa", "sau"]);
    assert!(s.undo());
    assert!(s.undo());
    assert_eq!(s.doc(), &before);
}

/// Text ↔ table with track changes on: the text is deleted and the table inserted
/// (§17.13.5.14 / §17.13.5.19), or the table's rows deleted and the text inserted;
/// accepting gives the converted document, rejecting the original.
#[test]
fn tracked_text_to_table_and_back() {
    let mut s = Session::new(doc(&["a,1", "b,2", "sau"]));
    let original = s.doc().clone();
    s.set_track_changes(true);
    select(&mut s, (0, 0), (2, 0));
    s.edit_table(&TableEdit::FromText {
        separator: ",".into(),
        cols: None,
    })
    .unwrap();
    let t = table(&s);
    assert!(t.rows.iter().all(|r| r.props.ins.is_some()));
    // The text stays after the table, marked deleted (left out of the plain text).
    assert_eq!(blocks_text(&s), ["a,1|b,2", "", "", "sau"]);
    for i in [1, 2] {
        let Block::Paragraph(p) = &s.doc().sections[0].blocks[i] else {
            panic!("paragraph {i}")
        };
        assert!(!p.runs.is_empty() && p.runs.iter().all(|r| r.props.del.is_some()));
        assert!(p.props.mark_del.is_some());
    }
    let tracked = s.doc().clone();
    s.resolve_revisions(None, true).unwrap();
    assert_eq!(blocks_text(&s), ["a,1|b,2", "sau"]);
    assert!(table(&s).rows.iter().all(|r| r.props.ins.is_none()));
    assert!(s.undo());
    assert_eq!(s.doc(), &tracked);
    s.resolve_revisions(None, false).unwrap();
    assert_eq!(blocks_text(&s), ["a,1", "b,2", "sau"]);
    assert!(s.undo());
    assert!(s.undo());
    assert_eq!(s.doc(), &original);
    // A table at the end of the document: the last paragraph keeps its mark (the
    // paragraph a table needs after it).
    let mut s = Session::new(doc(&["x;y"]));
    s.set_track_changes(true);
    select(&mut s, (0, 0), (0, 3));
    s.edit_table(&TableEdit::FromText {
        separator: ";".into(),
        cols: None,
    })
    .unwrap();
    s.resolve_revisions(None, true).unwrap();
    assert_eq!(blocks_text(&s), ["x,y", ""]);
    // Back to text, tracked: rows deleted, text inserted after the table.
    select(&mut s, (0, 0), (0, 0));
    s.edit_table(&TableEdit::ToText {
        separator: "\t".into(),
    })
    .unwrap();
    assert!(table(&s).rows.iter().all(|r| r.props.del.is_some()));
    assert_eq!(blocks_text(&s), ["x,y", "x\ty", ""]);
    let tracked = s.doc().clone();
    s.resolve_revisions(None, true).unwrap();
    assert_eq!(blocks_text(&s), ["x\ty", ""]);
    assert!(s.undo());
    assert_eq!(s.doc(), &tracked);
    s.resolve_revisions(None, false).unwrap();
    assert_eq!(blocks_text(&s), ["x,y", ""]);
}

#[test]
fn rows_in_place_keeps_the_longest_ordered_run() {
    use crate::table_tools::rows_in_place;
    assert_eq!(rows_in_place(&[1, 2, 3]), [true, true, true]);
    // Sorted 2,0,3,1 from 0,1,2,3: two rows can stay (0 and 1 or 0 and 3 …).
    let keep = rows_in_place(&[2, 0, 3, 1]);
    assert_eq!(keep.iter().filter(|k| **k).count(), 2);
    assert_eq!(rows_in_place(&[3, 2, 1]).iter().filter(|k| **k).count(), 1);
    assert_eq!(rows_in_place(&[]), Vec::<bool>::new());
}

/// Cell alignment, quick looks with style options and selecting parts of the table.
#[test]
fn cell_align_looks_and_select() {
    let mut s = Session::new(doc(&["a\tb\tc", "d\te\tf", "g\th\ti", "after"]));
    let original = s.doc().clone();
    select(&mut s, (0, 0), (3, 0));
    s.edit_table(&TableEdit::FromText {
        separator: "\t".into(),
        cols: None,
    })
    .unwrap();
    // Paragraph ids: row r, column c is 3 * r + c.
    s.set_selection(Selection::caret(Pos::new(4, 0)));
    s.edit_table(&TableEdit::CellAlign {
        vertical: bo_model::CellVAlign::Center,
        horizontal: Alignment::Right,
    })
    .unwrap();
    let t = table(&s);
    let mid = &t.rows[1].cells[1];
    assert_eq!(mid.props.v_align, Some(bo_model::CellVAlign::Center));
    assert!(
        matches!(&mid.blocks[0], Block::Paragraph(p) if p.props.align == Some(Alignment::Right))
    );
    assert_eq!(
        t.rows[0].cells[0].props.v_align, None,
        "only the caret's cell"
    );
    let st = s.format_state().table.expect("in a table");
    assert_eq!(st.v_align, Some(bo_model::CellVAlign::Center));
    assert_eq!(st.cell_h_align, Alignment::Right);
    // Top left goes back to the default (no vAlign written).
    s.edit_table(&TableEdit::CellAlign {
        vertical: bo_model::CellVAlign::Top,
        horizontal: Alignment::Left,
    })
    .unwrap();
    assert_eq!(table(&s).rows[1].cells[1].props.v_align, None);

    // A look: header row and first column filled, body rows banded from the first body row.
    s.edit_table(&TableEdit::Look {
        preset: "gridBlue".into(),
        options: crate::table_tools::LookOptions::default(),
    })
    .unwrap();
    // The fills are those of the look's table style.
    let drawn = |s: &Session| s.doc().styles.with_style_fills(&table(s)).expect("fills");
    let t = drawn(&s);
    let fill = |r: usize, c: usize| t.rows[r].cells[c].props.shading.map(Color::to_hex);
    assert_eq!(fill(0, 1).as_deref(), Some("B9D2EE"), "header row");
    assert_eq!(fill(1, 0).as_deref(), Some("B9D2EE"), "first column");
    assert_eq!(fill(1, 1).as_deref(), Some("E8F0FA"), "first band");
    assert_eq!(fill(2, 1), None, "second band");
    let st = t.props.style.as_deref().and_then(|id| s.doc().style(id));
    assert!(st
        .and_then(|s| s.tblpr.as_ref()?.borders.as_ref()?.inside_v.clone())
        .is_some());
    // Without banded rows and first column only the header stands out.
    s.edit_table(&TableEdit::Look {
        preset: "gridBlue".into(),
        options: crate::table_tools::LookOptions {
            first_column: false,
            banded_rows: false,
            ..Default::default()
        },
    })
    .unwrap();
    let t = drawn(&s);
    assert_eq!(t.rows[1].cells[0].props.shading, None);
    assert!(t.rows[0].cells[2].props.shading.is_some());
    assert!(s
        .edit_table(&TableEdit::Look {
            preset: "nope".into(),
            options: crate::table_tools::LookOptions::default(),
        })
        .is_err());

    // Select: column 1 runs from the top cell to the end of the bottom cell.
    s.set_selection(Selection::caret(Pos::new(4, 0)));
    let sel = s
        .edit_table(&TableEdit::Select {
            part: "column".into(),
        })
        .unwrap();
    assert_eq!((sel.anchor, sel.focus), (Pos::new(1, 0), Pos::new(7, 1)));
    let part = |s: &Session| s.format_state().table.and_then(|t| t.part);
    assert_eq!(part(&s), Some("columns"));
    s.set_selection(Selection::caret(Pos::new(4, 0)));
    let sel = s
        .edit_table(&TableEdit::Select { part: "row".into() })
        .unwrap();
    assert_eq!((sel.anchor, sel.focus), (Pos::new(3, 0), Pos::new(5, 1)));
    assert_eq!(part(&s), Some("rows"));
    let sel = s
        .edit_table(&TableEdit::Select {
            part: "table".into(),
        })
        .unwrap();
    assert_eq!((sel.anchor, sel.focus), (Pos::new(0, 0), Pos::new(8, 1)));
    assert!(s.format_state().table.is_some_and(|t| t.multi_cell));
    assert_eq!(part(&s), Some("table"));

    // Cell size: the caret's row and column.
    s.set_selection(Selection::caret(Pos::new(4, 0)));
    s.edit_table(&TableEdit::RowHeight { twips: Some(720) })
        .unwrap();
    s.edit_table(&TableEdit::ColumnWidth { twips: 2000 })
        .unwrap();
    let st = s.format_state().table.expect("in a table");
    assert_eq!((st.row_height, st.col_width), (720, 2000));
    let t = table(&s);
    assert_eq!(t.rows[0].props.height, None, "other rows keep their height");
    assert_eq!(t.grid[1].0, 2000);
    assert_eq!(
        t.rows[2].cells[1].props.width,
        Some(TableWidth::Dxa(Twips(2000)))
    );
    s.edit_table(&TableEdit::RowHeight { twips: None }).unwrap();
    assert_eq!(s.format_state().table.map(|t| t.row_height), Some(0));
    s.edit_table(&TableEdit::CellMargins {
        left: 200,
        right: 150,
    })
    .unwrap();
    assert_eq!(
        s.format_state().table.map(|t| t.cell_margin),
        Some((200, 150))
    );
    // Table Properties (round 11): top / bottom margins, indent, row break, exact height,
    // Next Row / Previous Column moving the caret.
    s.edit_table(&TableEdit::CellMarginsVertical {
        top: 40,
        bottom: 60,
    })
    .unwrap();
    s.edit_table(&TableEdit::Indent { twips: 360 }).unwrap();
    s.edit_table(&TableEdit::CellSpacing { twips: 30 }).unwrap();
    s.edit_table(&TableEdit::AllowRowBreak { on: false })
        .unwrap();
    s.edit_table(&TableEdit::RowHeight { twips: Some(500) })
        .unwrap();
    s.edit_table(&TableEdit::RowHeightRule { exact: true })
        .unwrap();
    let st = s.format_state().table.expect("in a table");
    assert_eq!(st.cell_margin_v, (40, 60));
    assert_eq!(st.indent, 360);
    assert_eq!(st.cell_spacing, 30);
    assert!(st.cant_split && st.row_exact);
    let (row, col) = (st.row, st.col);
    s.edit_table(&TableEdit::Select {
        part: "nextRow".into(),
    })
    .unwrap();
    let st = s.format_state().table.expect("in a table");
    assert_eq!((st.row, st.col), (row + 1, col));
    assert!(s.selection().is_collapsed());
    s.edit_table(&TableEdit::RowHeight { twips: None }).unwrap();
    s.set_selection(Selection::caret(Pos::new(4, 0)));
    // Split above the caret's row (row 1): two tables with a paragraph between.
    s.set_selection(Selection::caret(Pos::new(4, 0)));
    s.edit_table(&TableEdit::SplitTable).unwrap();
    let blocks = &s.doc().sections[0].blocks;
    let tables: Vec<usize> = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Table(t) => Some(t.rows.len()),
            _ => None,
        })
        .collect();
    assert_eq!(tables, [1, 2]);
    assert!(matches!(blocks[1], Block::Paragraph(_)));
    assert!(
        s.format_state().table.is_none(),
        "caret in the paragraph between"
    );
    round_trip(&mut s, &original);
}

/// A selection that leaves a table takes whole rows of it (measured on the reference).
#[test]
fn deleting_past_the_end_of_a_table_removes_its_rows() {
    // before | a b / c d / e f | after
    let start = || {
        let mut s = Session::new(doc(&["before", "a\tb", "c\td", "e\tf", "after"]));
        select(&mut s, (1, 0), (4, 0));
        s.edit_table(&TableEdit::FromText {
            separator: "\t".into(),
            cols: None,
        })
        .unwrap();
        s
    };
    let texts = |s: &Session| -> Vec<String> {
        s.doc().sections[0]
            .blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) => bo_model::index::para_index_text(p),
                Block::Table(t) => format!("{} rows", t.rows.len()),
                Block::Opaque(_) => String::new(),
            })
            .collect()
    };
    for (a, b, want, caret) in [
        ((1, 0), (7, 2), vec!["before", "ter"], (1, 0)),
        ((3, 1), (7, 2), vec!["before", "1 rows", "ter"], (3, 0)),
        ((6, 1), (7, 0), vec!["before", "2 rows", "after"], (5, 0)),
        ((0, 2), (3, 1), vec!["be", "1 rows", "after"], (0, 2)),
        ((0, 2), (7, 2), vec!["beter"], (0, 2)),
    ] {
        let mut s = start();
        let original = s.doc().clone();
        select(&mut s, a, b);
        s.delete_forward().unwrap();
        assert_eq!(texts(&s), want, "{a:?}..{b:?}");
        assert_eq!(s.selection().focus, Pos::new(caret.0, caret.1));
        s.undo();
        assert_eq!(s.doc(), &original);
    }
    // Inside the table only the text goes.
    let mut s = start();
    select(&mut s, (1, 0), (6, 1));
    s.delete_forward().unwrap();
    assert_eq!(texts(&s), ["before", "3 rows", "after"]);
    // Typing over it.
    let mut s = start();
    select(&mut s, (1, 0), (7, 2));
    s.insert_text("Z").unwrap();
    assert_eq!(texts(&s), ["before", "Zter"]);
}

/// The same with changes tracked: the rows are marked, not their text alone.
#[test]
fn tracked_deletion_past_a_table_marks_its_rows() {
    // before | a b / c d / e f | after
    let start = || {
        let mut s = Session::new(doc(&["before", "a\tb", "c\td", "e\tf", "after"]));
        select(&mut s, (1, 0), (4, 0));
        s.edit_table(&TableEdit::FromText {
            separator: "\t".into(),
            cols: None,
        })
        .unwrap();
        s.set_author("Reviewer");
        s
    };
    let marked = |s: &Session| -> Vec<bool> {
        let rows = &table(s).rows;
        rows.iter().map(|r| r.props.del.is_some()).collect()
    };
    for (a, b, want, left) in [
        ((1, 0), (7, 2), [true; 3], 0),
        ((3, 1), (7, 2), [false, true, true], 1),
        ((0, 2), (3, 1), [true, true, false], 1),
        ((0, 2), (7, 2), [true; 3], 0),
    ] {
        let mut s = start();
        let original = s.doc().clone();
        s.set_track_changes(true);
        select(&mut s, a, b);
        s.delete_forward().unwrap();
        assert_eq!(marked(&s), want, "{a:?}..{b:?}");
        let mut no = Session::new(s.doc().clone());
        no.resolve_revisions(None, false).unwrap();
        assert!(!marked(&no).contains(&true));
        assert_eq!(no.revisions().len(), 0);
        let mut yes = Session::new(s.doc().clone());
        yes.resolve_revisions(None, true).unwrap();
        let kept = yes.doc().sections[0].blocks.iter().find_map(|b| match b {
            Block::Table(t) => Some(t.rows.len()),
            _ => None,
        });
        assert_eq!(kept.unwrap_or(0), left, "{a:?}..{b:?}");
        s.undo();
        assert_eq!(s.doc(), &original);
    }
    // Inside the table only text is marked.
    let mut s = start();
    s.set_track_changes(true);
    select(&mut s, (1, 0), (6, 1));
    s.delete_forward().unwrap();
    assert_eq!(marked(&s), [false; 3]);
    // Rows of the same author go at once.
    let mut s = start();
    s.set_track_changes(true);
    select(&mut s, (5, 0), (5, 0));
    s.edit_table(&TableEdit::InsertRow { below: true }).unwrap();
    assert_eq!(table(&s).rows.len(), 4);
    select(&mut s, (5, 0), (9, 1));
    s.delete_forward().unwrap();
    assert_eq!(marked(&s), [false, false, true]);
}

/// Borders ▾ with the caret in a cell or on some cells: their lines, and the facing ones of the
/// cells beside them.
#[test]
fn the_borders_menu_changes_the_selected_cells() {
    use crate::BorderPreset as P;
    let mut s = Session::new(doc(&[""]));
    let original = s.doc().clone();
    s.insert_table(3, 3).unwrap();
    // Paragraphs of the cells: 0–8, row by row.
    let set = |s: &mut Session, preset| {
        s.edit_table(&TableEdit::Borders { preset, pen: None })
            .unwrap();
    };
    let seen = |s: &Session, r: usize, c: usize| {
        let b = table(s).rows[r].cells[c].props.borders.clone();
        let b = b.unwrap_or_default();
        [b.top, b.left, b.bottom, b.right].map(|l| l.map(|l| l.is_visible()))
    };
    select(&mut s, (4, 0), (4, 0));
    set(&mut s, P::None);
    let none = Some(false);
    assert_eq!(seen(&s, 1, 1), [none; 4]);
    assert_eq!(seen(&s, 0, 1), [None, None, none, None]);
    assert_eq!(seen(&s, 1, 0), [None, None, None, none]);
    assert_eq!(seen(&s, 1, 2), [None, none, None, None]);
    assert_eq!(seen(&s, 2, 1), [none, None, None, None]);
    assert_eq!(seen(&s, 0, 0), [None; 4]);
    round_trip(&mut s, &original);
    select(&mut s, (4, 0), (4, 0));

    // Outside: on, then off again.
    set(&mut s, P::Outside);
    assert_eq!(seen(&s, 1, 1), [Some(true); 4]);
    set(&mut s, P::Outside);
    assert_eq!(seen(&s, 1, 1), [none; 4]);
    // One line of a block of cells: only its outer edge.
    select(&mut s, (0, 0), (4, 0));
    set(&mut s, P::All);
    set(&mut s, P::Bottom);
    assert_eq!(seen(&s, 1, 0)[2], none);
    assert_eq!(seen(&s, 1, 1)[2], none);
    assert_eq!(seen(&s, 0, 0)[2], Some(true));
    assert_eq!(seen(&s, 2, 0)[0], none);
    set(&mut s, P::InsideV);
    assert_eq!(seen(&s, 0, 0)[3], none);
    assert_eq!(seen(&s, 0, 1)[1], none);
    assert_eq!(seen(&s, 0, 1)[3], Some(true));
}
