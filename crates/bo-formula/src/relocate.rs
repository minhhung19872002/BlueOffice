//! References after cells were moved (cut and paste) or copied with rows and columns swapped.
//! The rules were measured on the reference application through its object model.

use crate::ast::Expr;
use crate::reference::{same_name, CellAddr, RefKind, Reference, SheetRef, MAX_COLS, MAX_ROWS};
use crate::shift::collapse_spill_error;
use crate::value::ErrorKind;

/// A block of cells moved by cut and paste: the rectangle
/// (`first_row`, `first_col`)–(`last_row`, `last_col`) of sheet `from_sheet`,
/// now at an offset of (`d_row`, `d_col`) on sheet `to_sheet`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MovedBlock {
    /// Name of the sheet the block was cut from.
    pub from_sheet: String,
    /// Name of the sheet the block was pasted to.
    pub to_sheet: String,
    /// First row of the source block (0-based).
    pub first_row: u32,
    /// First column of the source block (0-based).
    pub first_col: u32,
    /// Last row of the source block (0-based, inclusive).
    pub last_row: u32,
    /// Last column of the source block (0-based, inclusive).
    pub last_col: u32,
    /// Row offset from the source to the destination.
    pub d_row: i64,
    /// Column offset from the source to the destination.
    pub d_col: i64,
    /// Only references to cells of the block change: the ends of longer ranges and references
    /// to the cells written over stay (values that go to the first cell of a merged range).
    pub only_cells: bool,
}

/// First and last index, inclusive.
type Span = (i64, i64);

/// The rows and the columns a reference covers.
fn spans(k: &RefKind) -> (Span, Span) {
    let sorted = |a: u32, b: u32| (i64::from(a.min(b)), i64::from(a.max(b)));
    match *k {
        RefKind::Cell(a) => (sorted(a.row, a.row), sorted(a.col, a.col)),
        RefKind::Range(a, b) => (sorted(a.row, b.row), sorted(a.col, b.col)),
        RefKind::Cols { first, last, .. } => ((0, i64::from(MAX_ROWS) - 1), sorted(first, last)),
        RefKind::Rows { first, last, .. } => (sorted(first, last), (0, i64::from(MAX_COLS) - 1)),
    }
}

/// `k` over other rows and columns, as many or fewer; corners and `$` stay as written.
/// `None`: outside of the sheet.
fn placed(k: &RefKind, rows: Span, cols: Span) -> Option<RefKind> {
    let (old_rows, old_cols) = spans(k);
    let within = |s: Span, max: u32| s.0 >= 0 && s.1 < i64::from(max);
    let end = |v: u32, old: Span, new: Span| {
        let v = if i64::from(v) == old.0 { new.0 } else { new.1 };
        u32::try_from(v).ok()
    };
    let cell = |a: CellAddr| {
        Some(CellAddr {
            row: end(a.row, old_rows, rows)?,
            col: end(a.col, old_cols, cols)?,
            ..a
        })
    };
    let ok_rows = within(rows, MAX_ROWS);
    let ok_cols = within(cols, MAX_COLS);
    Some(match *k {
        RefKind::Cell(a) if ok_rows && ok_cols => RefKind::Cell(cell(a)?),
        RefKind::Range(a, b) if ok_rows && ok_cols => RefKind::Range(cell(a)?, cell(b)?),
        RefKind::Cols {
            first,
            last,
            first_abs,
            last_abs,
        } if ok_cols => RefKind::Cols {
            first: end(first, old_cols, cols)?,
            last: end(last, old_cols, cols)?,
            first_abs,
            last_abs,
        },
        RefKind::Rows {
            first,
            last,
            first_abs,
            last_abs,
        } if ok_rows => RefKind::Rows {
            first: end(first, old_rows, rows)?,
            last: end(last, old_rows, rows)?,
            first_abs,
            last_abs,
        },
        _ => return None,
    })
}

fn covers(outer: Span, inner: Span) -> bool {
    outer.0 <= inner.0 && inner.1 <= outer.1
}

/// What is left of `range` when `cut` leaves one of its ends, and how `cut` moved by `by`
/// (`None`: to another sheet) makes it longer or shorter. `None`: the range stays.
fn end_moved(range: Span, cut: Span, by: Option<i64>) -> Option<Span> {
    let left = if cut.0 <= range.0 && cut.1 >= range.0 && cut.1 < range.1 {
        (cut.1 + 1, range.1)
    } else if cut.1 >= range.1 && cut.0 <= range.1 && cut.0 > range.0 {
        (range.0, cut.0 - 1)
    } else {
        return None;
    };
    let Some(by) = by else {
        return Some(left);
    };
    let part = (cut.0.max(range.0) + by, cut.1.min(range.1) + by);
    // Moved past the other end: the range keeps its place.
    let past = if left.0 > range.0 {
        part.0 > range.1
    } else {
        part.1 < range.0
    };
    (!past).then_some((left.0.min(part.0), left.1.max(part.1)))
}

/// What becomes of a reference.
enum Fate {
    /// It stays as it is.
    Keep,
    /// Other cells of the same sheet.
    Here(RefKind),
    /// The cells are those that moved.
    Moved(RefKind),
    /// Its cells were written over, or are outside of the sheet.
    Lost,
}

impl MovedBlock {
    fn cut(&self) -> (Span, Span) {
        (
            (i64::from(self.first_row), i64::from(self.last_row)),
            (i64::from(self.first_col), i64::from(self.last_col)),
        )
    }

    /// The fate of `kind` on the sheet the cells were cut from (`from`) and / or pasted to.
    fn fate(&self, kind: &RefKind, from: bool, to: bool) -> Fate {
        let (rows, cols) = spans(kind);
        let (cut_rows, cut_cols) = self.cut();
        let by = |s: Span, d: i64| (s.0 + d, s.1 + d);
        if from {
            let (all_rows, all_cols) = (covers(cut_rows, rows), covers(cut_cols, cols));
            if all_rows && all_cols {
                return placed(kind, by(rows, self.d_row), by(cols, self.d_col))
                    .map_or(Fate::Lost, Fate::Moved);
            }
            let new = if self.only_cells {
                None
            } else if all_cols && (!to || self.d_col == 0) {
                end_moved(rows, cut_rows, to.then_some(self.d_row)).map(|r| (r, cols))
            } else if all_rows && (!to || self.d_row == 0) {
                end_moved(cols, cut_cols, to.then_some(self.d_col)).map(|c| (rows, c))
            } else {
                None
            };
            if let Some((r, c)) = new {
                return placed(kind, r, c).map_or(Fate::Lost, Fate::Here);
            }
        }
        if to
            && !self.only_cells
            && covers(by(cut_rows, self.d_row), rows)
            && covers(by(cut_cols, self.d_col), cols)
        {
            return Fate::Lost;
        }
        Fate::Keep
    }

    /// `expr` of a formula that stood on `was` and now stands on `now`.
    fn follow(&self, expr: &Expr, was: &str, now: &str) -> Expr {
        let one_sheet = same_name(&self.from_sheet, &self.to_sheet);
        expr.map(&mut |e| match e {
            Expr::Ref(r) => {
                let on = match &r.sheet {
                    None => was,
                    Some(s) if s.last.is_none() => s.first.as_str(),
                    Some(_) => return Expr::Ref(r),
                };
                let from = same_name(on, &self.from_sheet);
                let to = same_name(on, &self.to_sheet);
                let home = |r: &Reference| {
                    let left = r.sheet.is_none() && !same_name(was, now);
                    if left {
                        Some(SheetRef::single(was))
                    } else {
                        r.sheet.clone()
                    }
                };
                let (sheet, kind) = match self.fate(&r.kind, from, to) {
                    Fate::Lost => return Expr::Error(ErrorKind::Ref),
                    Fate::Keep => (home(&r), r.kind),
                    Fate::Here(kind) => (home(&r), kind),
                    Fate::Moved(kind) if one_sheet => (r.sheet, kind),
                    Fate::Moved(kind) if r.sheet.is_none() && same_name(now, &self.to_sheet) => {
                        (None, kind)
                    }
                    Fate::Moved(kind) => (Some(SheetRef::single(self.to_sheet.clone())), kind),
                };
                Expr::Ref(Reference { sheet, kind })
            }
            other => collapse_spill_error(other),
        })
    }
}

/// Re-point the references of a formula on `formula_sheet` to cells moved by cut and paste:
/// a reference to cells of the block follows it, absolute or relative alike; a range whose
/// first or last rows (columns) moved along it grows or shrinks; a reference to cells that
/// were written over becomes `#REF!`. Other references (and 3-D references) are unchanged.
pub fn adjust_for_move(expr: &Expr, formula_sheet: &str, block: &MovedBlock) -> Expr {
    block.follow(expr, formula_sheet, formula_sheet)
}

/// [`adjust_for_move`] for a formula of the block itself: it stood on the sheet the cells
/// were cut from and stands on the other now, so what it reads there is named with its sheet.
pub fn adjust_moved_formula(expr: &Expr, block: &MovedBlock) -> Expr {
    block.follow(expr, &block.from_sheet, &block.to_sheet)
}

/// A formula copied with rows and columns swapped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transposed {
    /// Rows and columns copied: first and last, inclusive.
    pub rows: (u32, u32),
    /// First and last copied column.
    pub cols: (u32, u32),
    /// Top-left cell of the copy.
    pub to: (u32, u32),
    /// The formula's cell in the source.
    pub cell: (u32, u32),
}

/// References to copied cells point to their copies, absolute ones too; the relative parts of
/// others are as far away as before, down and to the right swapped.
pub fn transpose_refs(expr: &Expr, t: &Transposed) -> Expr {
    let n = i64::from;
    let inside = |a: &CellAddr| {
        (t.rows.0..=t.rows.1).contains(&a.row) && (t.cols.0..=t.cols.1).contains(&a.col)
    };
    // Where the formula's cell is copied to.
    let home = (
        n(t.to.0) + n(t.cell.1) - n(t.cols.0),
        n(t.to.1) + n(t.cell.0) - n(t.rows.0),
    );
    let cell = |a: CellAddr, copied: bool| {
        let (row, col, row_abs, col_abs) = if copied {
            (
                n(t.to.0) + n(a.col) - n(t.cols.0),
                n(t.to.1) + n(a.row) - n(t.rows.0),
                a.col_abs,
                a.row_abs,
            )
        } else if a.row_abs || a.col_abs {
            let row = if a.row_abs {
                n(a.row)
            } else {
                n(a.row) + home.0 - n(t.cell.0)
            };
            let col = if a.col_abs {
                n(a.col)
            } else {
                n(a.col) + home.1 - n(t.cell.1)
            };
            (row, col, a.row_abs, a.col_abs)
        } else {
            (
                home.0 + n(a.col) - n(t.cell.1),
                home.1 + n(a.row) - n(t.cell.0),
                false,
                false,
            )
        };
        ((0..n(MAX_ROWS)).contains(&row) && (0..n(MAX_COLS)).contains(&col)).then_some(CellAddr {
            row: u32::try_from(row).ok()?,
            col: u32::try_from(col).ok()?,
            row_abs,
            col_abs,
        })
    };
    expr.map(&mut |e| match e {
        Expr::Ref(r) if r.sheet.is_none() => {
            let kind = match r.kind {
                RefKind::Cell(a) => cell(a, inside(&a)).map(RefKind::Cell),
                RefKind::Range(a, b) => {
                    let copied = inside(&a) && inside(&b);
                    cell(a, copied)
                        .zip(cell(b, copied))
                        .map(|(a, b)| RefKind::Range(a, b))
                }
                whole => Some(whole),
            };
            kind.map_or(Expr::Error(ErrorKind::Ref), |kind| {
                Expr::Ref(Reference { sheet: None, kind })
            })
        }
        other => collapse_spill_error(other),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{format, parse};

    fn at(a1: &str) -> RefKind {
        match parse(a1).unwrap() {
            Expr::Ref(r) => r.kind,
            e => panic!("{e:?}"),
        }
    }

    fn block(cut: &str, to: &str, to_sheet: &str) -> MovedBlock {
        let ((r0, r1), (c0, c1)) = spans(&at(cut));
        let ((tr, _), (tc, _)) = spans(&at(to));
        let n = |v: i64| u32::try_from(v).unwrap();
        MovedBlock {
            from_sheet: "S".into(),
            to_sheet: to_sheet.into(),
            first_row: n(r0),
            first_col: n(c0),
            last_row: n(r1),
            last_col: n(c1),
            d_row: tr - r0,
            d_col: tc - c0,
            only_cells: false,
        }
    }

    fn moved(f: &str, cut: &str, to: &str, to_sheet: &str) -> String {
        format(&adjust_for_move(
            &parse(f).unwrap(),
            "S",
            &block(cut, to, to_sheet),
        ))
    }

    /// Every line was measured with Range.Cut on the reference.
    #[test]
    fn ranges_follow_their_ends() {
        for (f, cut, to, want) in [
            ("A1:A9", "A9", "A12", "A1:A12"),
            ("A1:A9", "A9", "A5", "A1:A8"),
            ("A1:A9", "A1", "A3", "A2:A9"),
            ("A3:A9", "A3", "A1", "A1:A9"),
            ("$A$1:$A$9", "A8:A9", "A20", "$A$1:$A$21"),
            ("A1:A9", "A9", "B9", "A1:A9"),
            ("A1:A9", "A9", "B12", "A1:A9"),
            ("A1:A9", "A1", "A12", "A1:A9"),
            ("A1:A9", "A5", "A12", "A1:A9"),
            ("A1:C9", "A9:C9", "A12", "A1:C12"),
            ("A1:C9", "A9:B9", "A12", "A1:C9"),
            ("A1:C9", "A9:D9", "A12", "A1:C12"),
            ("A1:C9", "C1:C9", "F1", "A1:F9"),
            ("A1:C9", "C1:C9", "F2", "A1:C9"),
            ("A1:C9", "A1:A9", "B1", "B1:C9"),
            ("A1:C9", "A1:B9", "C1", "C1:D9"),
            ("A1:C9", "A1:B9", "E1", "A1:C9"),
            ("A1:A9", "C1:C9", "A1", "#REF!"),
            ("A1:A9", "C1:C4", "A1", "A1:A9"),
            ("A1:A9", "C1:C4", "A6", "A1:A9"),
            ("A1:A9", "A1:A9", "A2", "A2:A10"),
            ("A:A", "A1:A5", "C1", "A:A"),
            ("A:A", "C:C", "A1", "#REF!"),
            ("A:C", "C:C", "F1", "A:F"),
            ("A:C", "B:B", "F1", "A:C"),
            ("1:3", "1:1", "A9", "1:3"),
            ("A:A", "A:A", "D1", "D:D"),
            ("A1:A9", "A:A", "C1", "C1:C9"),
            ("A1:C3", "A:A", "E1", "A1:C3"),
        ] {
            assert_eq!(moved(f, cut, to, "S"), want, "{f}: {cut} to {to}");
        }
    }

    #[test]
    fn ranges_leave_what_went_to_another_sheet() {
        for (f, cut, want) in [
            ("A1:A9", "A9", "A1:A8"),
            ("A1:A9", "A1:A4", "A5:A9"),
            ("A1:A9", "A3:A5", "A1:A9"),
            ("A1:C9", "A1:A9", "B1:C9"),
            ("A1:C9", "A1:B2", "A1:C9"),
            ("A:C", "A:A", "B:C"),
            ("A1", "A1:B2", "T!A1"),
        ] {
            assert_eq!(moved(f, cut, "A1", "T"), want, "{f}: {cut}");
        }
    }

    #[test]
    fn a_moved_formula_reads_what_it_read() {
        let b = block("A1:A4", "C3", "T");
        let of = |f: &str| format(&adjust_moved_formula(&parse(f).unwrap(), &b));
        assert_eq!(of("A1*2"), "C3*2");
        assert_eq!(of("$A$2+A3"), "$C$4+C5");
        assert_eq!(of("H1+S!A1+T!C9+S!H1"), "S!H1+T!C3+T!C9+S!H1");
        // A formula of the other sheet reads the cells that came; those before them are gone.
        let there = |f: &str| format(&adjust_for_move(&parse(f).unwrap(), "T", &b));
        assert_eq!(there("S!A1+C3"), "T!C3+#REF!");
        assert_eq!(there("SUM(C3:C4)"), "SUM(#REF!)");
        assert_eq!(there("SUM(C1:C6)"), "SUM(C1:C6)");
    }

    #[test]
    fn swapped_rows_and_columns() {
        // A1:F8 copied to B3; the formula of B2.
        let t = Transposed {
            rows: (0, 7),
            cols: (0, 5),
            to: (2, 1),
            cell: (1, 1),
        };
        let of = |f: &str| format(&transpose_refs(&parse(f).unwrap(), &t));
        assert_eq!(of("A2*2"), "C3*2");
        assert_eq!(of("$A$2+A3"), "$C$3+D3");
        assert_eq!(of("SUM($A$2:A4)"), "SUM($C$3:E3)");
        assert_eq!(of("T!A2+$H$20"), "T!A2+$H$20");
    }
}
