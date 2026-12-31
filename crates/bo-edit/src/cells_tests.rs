use super::*;
use crate::{CaseMode, CharFormat, ParaFormat};
use bo_model::{Alignment, Cell, ParaProps, Paragraph, Run, RunProps, Section, Table, Twips};

fn text(t: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run::text(t, RunProps::default())],
    ))
}

/// "above", a table of 3 x 3 cells `a11` … `a33` (paragraphs 1 to 9), "below".
fn session() -> Session {
    let mut t = Table::simple(3, 3, Twips(9000));
    for (r, row) in t.rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            cell.blocks = vec![text(&format!("a{}{}", r + 1, c + 1))];
        }
    }
    Session::new(Document {
        sections: vec![Section::new(vec![
            text("above"),
            Block::Table(t),
            text("below"),
        ])],
        ..Document::default()
    })
}

fn sel(a: (usize, usize), b: (usize, usize)) -> Selection {
    Selection {
        anchor: Pos::new(a.0, a.1),
        focus: Pos::new(b.0, b.1),
    }
}

/// The cells, those with `mark` with a star.
fn cells(s: &Session, mark: impl Fn(&Paragraph) -> bool) -> String {
    let Block::Table(t) = &s.doc().sections[0].blocks[1] else {
        panic!("table")
    };
    let cell = |c: &Cell| {
        let paras: Vec<&Paragraph> = c.blocks.iter().filter_map(Block::as_paragraph).collect();
        let star = paras.iter().any(|p| mark(p));
        let shown = paras.iter().map(|p| {
            let live = p.runs.iter().filter(|r| r.props.del.is_none());
            live.map(Run::plain_text).collect::<String>()
        });
        shown.collect::<Vec<_>>().join("|") + if star { "*" } else { "" }
    };
    let rows = t
        .rows
        .iter()
        .map(|r| r.cells.iter().map(cell).collect::<Vec<_>>().join(" "));
    rows.collect::<Vec<_>>().join("/")
}

fn plain(s: &Session) -> String {
    cells(s, |_| false)
}

#[test]
fn two_cells_are_the_corners_of_a_block() {
    let s = session();
    let ranges = |x| s.selected_parts(x);
    // Whole cells, whatever the places in them and the way they were selected.
    let want = Parts {
        ranges: vec![sel((1, 0), (2, 3)), sel((4, 0), (5, 3))],
        cells: true,
    };
    assert_eq!(ranges(sel((1, 1), (5, 2))), want);
    assert_eq!(ranges(sel((5, 2), (1, 1))), want);
    assert_eq!(ranges(sel((2, 3), (4, 0))), want);
    assert_eq!(ranges(sel((4, 0), (2, 3))), want);
    // Whole rows are one stretch.
    assert_eq!(ranges(sel((3, 1), (4, 1))).ranges, [sel((1, 0), (6, 3))]);
    // Inside one cell: the text.
    assert_eq!(ranges(sel((1, 2), (1, 1))).ranges, [sel((1, 1), (1, 2))]);
    assert!(!ranges(sel((1, 2), (1, 1))).cells);
}

#[test]
fn a_selection_into_a_table_takes_its_rows() {
    let s = session();
    let one = |x| {
        let p = s.selected_parts(x);
        assert!(!p.cells);
        p.ranges
    };
    assert_eq!(one(sel((0, 2), (5, 1))), [sel((0, 2), (6, 3))]);
    assert_eq!(one(sel((10, 2), (5, 1))), [sel((4, 0), (10, 2))]);
    assert_eq!(one(sel((0, 2), (10, 1))), [sel((0, 2), (10, 1))]);
}

#[test]
fn formats_and_case_go_to_the_block_only() {
    let mut s = session();
    let block = sel((2, 1), (4, 1));
    s.set_selection(block);
    s.format_text(&CharFormat::Bold).unwrap();
    assert_eq!(
        cells(&s, |p| p.runs.iter().any(|r| r.props.bold == Some(true))),
        "a11* a12* a13/a21* a22* a23/a31 a32 a33"
    );
    assert!(s.format_state().bold);
    assert_eq!(s.selection(), block);
    s.format_paragraphs(&ParaFormat::Align {
        align: Alignment::Center,
    })
    .unwrap();
    assert_eq!(
        cells(&s, |p| p.props.align == Some(Alignment::Center)),
        "a11* a12* a13/a21* a22* a23/a31 a32 a33"
    );
    s.change_case(CaseMode::Upper).unwrap();
    assert_eq!(plain(&s), "A11 A12 a13/A21 A22 a23/a31 a32 a33");
    assert_eq!(s.selected_text(), "A11 A12 A21 A22");
}

#[test]
fn delete_empties_the_block() {
    let mut s = session();
    let was = s.doc().clone();
    s.set_selection(sel((5, 2), (1, 1)));
    s.delete_forward().unwrap();
    assert_eq!(plain(&s), "  a13/  a23/a31 a32 a33");
    assert_eq!(s.selection().focus, Pos::new(1, 0));
    s.undo();
    assert_eq!(*s.doc(), was);
    // As revisions, cell by cell; rejecting them brings the text back.
    s.set_track_changes(true);
    s.set_selection(sel((2, 3), (4, 0)));
    s.delete_forward().unwrap();
    assert_eq!(plain(&s), "  a13/  a23/a31 a32 a33");
    s.resolve_revisions(None, false).unwrap();
    assert_eq!(plain(&s), "a11 a12 a13/a21 a22 a23/a31 a32 a33");
}

#[test]
fn what_takes_the_place_of_a_block_goes_to_its_first_cell() {
    let block = sel((5, 1), (1, 2));
    let mut s = session();
    s.set_selection(block);
    s.insert_text("X").unwrap();
    assert_eq!(plain(&s), "X a12 a13/a21 a22 a23/a31 a32 a33");
    assert_eq!(s.selection(), Selection::caret(Pos::new(1, 1)));
    let mut s = session();
    s.set_selection(block);
    s.split_paragraph().unwrap();
    assert_eq!(plain(&s), "| a12 a13/a21 a22 a23/a31 a32 a33");
    // Tab selects the text of the first one.
    let mut s = session();
    s.set_selection(block);
    s.next_cell(false).unwrap();
    assert_eq!(s.selection(), sel((1, 0), (1, 3)));
}

#[test]
fn arrows_let_go_of_a_block() {
    let s = session();
    let block = sel((1, 1), (5, 2));
    assert_eq!(s.block_edge(block, false), Some(Pos::new(1, 0)));
    assert_eq!(s.block_edge(block, true), Some(Pos::new(3, 0)));
    assert_eq!(s.block_edge(sel((1, 1), (1, 2)), true), None);
}

#[test]
fn shift_and_arrows_go_from_cell_to_cell() {
    let s = session();
    // From the cell `a`, extended to the cell `b`: the next focus paragraph.
    let go = |a: usize, b: usize, step| {
        let from = sel((a, 2), (b, 1));
        s.extended_to(from, step, Pos::new(99, 0)).para
    };
    use CellStep::{Down, Left, Right, Up};
    assert_eq!(go(5, 6, Left), 5);
    assert_eq!(go(5, 4, Right), 5);
    // At the edge the column stays.
    assert_eq!(go(5, 4, Left), 1);
    assert_eq!(go(5, 6, Right), 9);
    assert_eq!(go(5, 1, Left), 1);
    assert_eq!(go(5, 8, Down), 10);
    assert_eq!(go(5, 2, Up), 0);
    assert_eq!(go(5, 2, Down), 5);
    // From the text beside the table by rows.
    assert_eq!(go(0, 2, Down), 5);
    assert_eq!(go(0, 5, Right), 8);
    assert_eq!(go(10, 5, Up), 2);
    // Inside a cell the text says where, until a step to the side leaves it.
    let one = sel((5, 1), (5, 3));
    assert_eq!(s.extended_to(one, Right, Pos::new(6, 0)).para, 6);
    assert_eq!(s.extended_to(one, Left, Pos::new(5, 2)), Pos::new(5, 2));
    let edge = sel((4, 1), (4, 0));
    assert_eq!(s.extended_to(edge, Left, Pos::new(3, 3)).para, 1);
    let first = sel((1, 1), (1, 0));
    assert_eq!(s.extended_to(first, Left, Pos::new(0, 5)), Pos::new(0, 5));
}
