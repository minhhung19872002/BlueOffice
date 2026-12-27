//! Cells and rows pasted into a table of 3 x 3 cells `a11` … `a33`; the results are those of the
//! reference.

use super::*;
use bo_model::{Document, ParaProps, Run, RunProps, Section};

fn text(t: &str) -> Block {
    Block::Paragraph(Paragraph::new(
        ParaProps::default(),
        vec![Run::text(t, RunProps::default())],
    ))
}

fn table(name: char, rows: usize, cols: usize) -> Block {
    let mut t = Table::simple(rows, cols, Twips(9000));
    for (r, row) in t.rows.iter_mut().enumerate() {
        for (c, cell) in row.cells.iter_mut().enumerate() {
            cell.blocks = vec![text(&format!("{name}{}{}", r + 1, c + 1))];
        }
    }
    Block::Table(t)
}

/// The table `a`, a line of text and the table `s` of three rows.
fn session(cols: usize) -> Session {
    Session::new(Document {
        sections: vec![Section::new(vec![
            table('a', 3, 3),
            text("mid"),
            table('s', 3, cols),
            text(""),
        ])],
        ..Document::default()
    })
}

fn shown(s: &Session) -> String {
    let Block::Table(t) = &s.doc().sections[0].blocks[0] else {
        panic!("table")
    };
    let cell = |c: &Cell| {
        let live = |b: &Block| {
            let mut p = b.as_paragraph().unwrap().clone();
            p.runs.retain(|r| r.props.del.is_none());
            p.plain_text()
        };
        c.blocks.iter().map(live).collect::<Vec<_>>().join("")
    };
    let row = |r: &Row| r.cells.iter().map(cell).collect::<Vec<_>>().join(" ");
    t.rows.iter().map(row).collect::<Vec<_>>().join("/")
}

/// Copies `from` (paragraph ids, whole cells) and pastes over `to`; one undo step.
fn go(s: &mut Session, from: (usize, usize), to: (usize, usize)) -> String {
    let select = |s: &mut Session, (a, b): (usize, usize)| {
        let end = if a == b {
            0
        } else {
            s.para_text(b).unwrap().len()
        };
        s.set_selection(Selection {
            anchor: Pos::new(a, 0),
            focus: Pos::new(b, end),
        });
    };
    let end = s.para_text(from.1).unwrap().len();
    s.set_selection(Selection {
        anchor: Pos::new(from.0, 0),
        focus: Pos::new(from.1, end),
    });
    let clip = s.copy().internal;
    select(s, to);
    let before = s.doc().clone();
    let depth = s.history_len();
    s.paste_internal(&clip).unwrap();
    assert_eq!(s.history_len(), depth + 1);
    let out = shown(s);
    assert!(s.para_text(s.selection().focus.para).is_some());
    s.undo();
    assert_eq!(*s.doc(), before);
    s.redo();
    out
}

// Paragraph ids: a11 … a33 are 0 to 8, "mid" is 9, s11 is 10.
const S11: usize = 10;

#[test]
fn copied_cells_take_the_place_of_cells() {
    let part = (S11, S11 + 1);
    let to = |at: usize| go(&mut session(3), part, (at, at));
    assert_eq!(to(4), "a11 a12 a13/a21 s11 s12/a31 a32 a33");
    // Beyond the right edge the row gets longer.
    assert_eq!(to(5), "a11 a12 a13/a21 a22 s11 s12/a31 a32 a33");
    // A column beyond the last row adds rows.
    let got = go(&mut session(3), (S11, S11 + 6), (4, 4));
    assert_eq!(got, "a11 a12 a13/a21 s11 a23/a31 s21 a33/ s31 ");
}

#[test]
fn selected_cells_are_filled() {
    let mut s = session(3);
    let got = go(&mut s, (S11, S11 + 1), (0, 4));
    assert_eq!(got, "s11 s12 a13/s11 s12 a23/a31 a32 a33");
    let got = go(&mut session(3), (S11, S11 + 4), (0, 1));
    assert_eq!(got, "s11 s12 a13/a21 a22 a23/a31 a32 a33");
    // Text fills each of them.
    let got = go(&mut session(3), (9, 9), (0, 4));
    assert_eq!(got, "mid mid a13/mid mid a23/a31 a32 a33");
}

#[test]
fn whole_rows_go_above_from_the_first_column() {
    let row = (S11, S11 + 2);
    let got = go(&mut session(3), row, (3, 3));
    assert_eq!(got, "a11 a12 a13/s11 s12 s13/a21 a22 a23/a31 a32 a33");
    let got = go(&mut session(3), row, (4, 4));
    assert_eq!(got, "a11 a12 a13/a21 s11 s12 s13/a31 a32 a33");
    // A whole table from the second column on, with one more column.
    let got = go(&mut session(4), (S11, S11 + 11), (4, 4));
    let want = "a11 a12 a13/a21 s11 s12 s13 s14/a31 s21 s22 s23 s24/ s31 s32 s33 s34";
    assert_eq!(got, want);
}

#[test]
fn tracked_cells_can_be_rejected() {
    let mut s = session(3);
    let was = s.doc().clone();
    s.set_track_changes(true);
    let got = go(&mut s, (S11, S11 + 1), (4, 4));
    assert_eq!(got, "a11 a12 a13/a21 s11 s12/a31 a32 a33");
    s.resolve_revisions(None, false).unwrap();
    assert_eq!(shown(&s), "a11 a12 a13/a21 a22 a23/a31 a32 a33");
    let Block::Table(t) = &s.doc().sections[0].blocks[0] else {
        panic!("table")
    };
    let Block::Table(old) = &was.sections[0].blocks[0] else {
        panic!("table")
    };
    assert_eq!(t.rows, old.rows);
}

#[test]
fn a_table_without_cells_or_with_endless_ones_does_no_harm() {
    let sound = |f: &dyn Fn(&mut Table)| {
        let Block::Table(mut t) = table('s', 1, 2) else {
            panic!("table")
        };
        f(&mut t);
        is_sound(&t)
    };
    assert!(sound(&|_| ()));
    assert!(!sound(&|t| t.rows.clear()));
    assert!(!sound(&|t| t.rows[0].cells.clear()));
    assert!(!sound(&|t| t.rows[0].cells[0].props.grid_span = u32::MAX));
}
