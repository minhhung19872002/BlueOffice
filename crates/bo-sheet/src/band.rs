//! Inserted and deleted cells: a [`RefShift`] that moves only a band of the sheet (the
//! columns of the cells for "shift down / up", their rows for "shift right / left").
//! Without a band it is a whole row or column change, so that both kinds of edit move
//! everything addressed by position through the same code ([`crate::ops`]).

use crate::calc::Dimension;
use crate::formula::array_range;
use crate::shift::RefShift;
use bo_model::sheet::{CellRange, CellRef, FormulaKind, Worksheet};

/// A change of rows, columns, or of the cells of a band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shift {
    /// The change along its axis.
    pub shift: RefShift,
    /// First and last column (for a shift of rows) or row (of columns) that moves; `None`:
    /// all of them.
    pub band: Option<(u32, u32)>,
}

impl From<RefShift> for Shift {
    fn from(shift: RefShift) -> Self {
        Shift { shift, band: None }
    }
}

/// What a change may not cut through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocked {
    /// An array formula entered over several cells (§18.17.2.4): only the whole of it can be
    /// changed.
    Array,
    /// A table or a pivot table report: its cells move together.
    Table,
}

impl Shift {
    /// The cells of `range` inserted (`insert`) or deleted, the others moving down / up
    /// (`down`) or right / left.
    #[must_use]
    pub fn cells(range: CellRange, down: bool, insert: bool) -> Self {
        let (r0, r1) = (
            range.first.row.min(range.last.row),
            range.first.row.max(range.last.row),
        );
        let (c0, c1) = (
            range.first.col.min(range.last.col),
            range.first.col.max(range.last.col),
        );
        let (dim, at, count, band) = if down {
            (Dimension::Rows, r0, r1 - r0 + 1, (c0, c1))
        } else {
            (Dimension::Cols, c0, c1 - c0 + 1, (r0, r1))
        };
        Shift {
            shift: RefShift::new(dim, at, count, insert),
            band: Some(band),
        }
    }

    /// The change that takes this one back.
    #[must_use]
    pub fn opposite(self) -> Self {
        let m = self.shift;
        Shift {
            shift: RefShift::new(m.dim, m.at, m.count, !m.insert),
            band: self.band,
        }
    }

    fn along(self, c: CellRef) -> u32 {
        match self.shift.dim {
            Dimension::Rows => c.row,
            Dimension::Cols => c.col,
        }
    }

    fn across(self, c: CellRef) -> u32 {
        match self.shift.dim {
            Dimension::Rows => c.col,
            Dimension::Cols => c.row,
        }
    }

    fn at(self, along: u32, across: u32) -> CellRef {
        match self.shift.dim {
            Dimension::Rows => CellRef::new(along, across),
            Dimension::Cols => CellRef::new(across, along),
        }
    }

    fn in_band(self, c: CellRef) -> bool {
        self.band
            .is_none_or(|(a, b)| (a..=b).contains(&self.across(c)))
    }

    /// Every cell of `r` is in the band.
    pub(crate) fn whole(self, r: CellRange) -> bool {
        self.in_band(r.first) && self.in_band(r.last)
    }

    /// Some cells of `r` move and others beside them do not.
    #[must_use]
    pub fn cuts(self, r: CellRange) -> bool {
        self.band.is_some_and(|(a, b)| {
            self.across(r.first) <= b
                && self.across(r.last) >= a
                && self.along(r.last) >= self.shift.at
                && !self.whole(r)
        })
    }

    /// New place of a cell (`None`: deleted, or pushed past the sheet).
    #[must_use]
    pub fn cell(self, c: CellRef) -> Option<CellRef> {
        if self.in_band(c) {
            self.shift.cell(c)
        } else {
            Some(c)
        }
    }

    /// New place of a range that moves as one; a range the band [`Shift::cuts`] stays.
    #[must_use]
    pub fn range(self, r: CellRange) -> Option<CellRange> {
        if self.whole(r) {
            self.shift.range(r)
        } else {
            Some(r)
        }
    }

    /// New places of the cells of `r`: of a range the band cuts, the part inside moves and
    /// the parts on both sides stay.
    #[must_use]
    pub fn parts(self, r: CellRange) -> Vec<CellRange> {
        let Some((a, b)) = self.band.filter(|_| self.cuts(r)) else {
            return self.range(r).into_iter().collect();
        };
        let (l0, l1) = (self.along(r.first), self.along(r.last));
        let (x0, x1) = (self.across(r.first), self.across(r.last));
        let part = |from: u32, to: u32| CellRange::new(self.at(l0, from), self.at(l1, to));
        let inside = part(a.max(x0), b.min(x1));
        let moved = self.shift.range(inside);
        if moved == Some(inside) {
            return vec![r];
        }
        let mut out = Vec::new();
        if x0 < a {
            out.push(part(x0, a - 1));
        }
        out.extend(moved);
        if x1 > b {
            out.push(part(b + 1, x1));
        }
        out
    }

    /// Deleted rows with all the data rows of a table whose header or totals row stays: the
    /// table keeps its first data row, emptied. Returns the cells to empty and the change that
    /// deletes the other rows (`None`: there are no others).
    #[must_use]
    pub fn keep_data_row(self, ws: &Worksheet) -> Option<(CellRange, Option<Self>)> {
        let s = self.shift;
        if s.insert || s.dim != Dimension::Rows {
            return None;
        }
        let end = s.at.saturating_add(s.count);
        ws.tables.iter().find(|t| {
            self.whole(t.range)
                && self.range(t.range).is_some()
                && crate::table::data_rows(t).is_some_and(|(a, b)| s.at == a && b < end)
        })?;
        let rest = (s.count > 1).then(|| Shift {
            shift: RefShift::new(s.dim, s.at + 1, s.count - 1, false),
            band: self.band,
        });
        let (a, b) = self.band.unwrap_or((0, bo_model::sheet::MAX_COLS - 1));
        Some((
            CellRange::new(CellRef::new(s.at, a), CellRef::new(s.at, b)),
            rest,
        ))
    }

    /// The first cell of `sqref` that is still there, by its old place: the relative
    /// references of a rule are written for the first cell (§18.3.1.10 `cfRule`, §18.3.1.32
    /// `dataValidation`).
    fn first_kept(self, sqref: &[CellRange]) -> Option<CellRef> {
        sqref.iter().find_map(|r| {
            if self.cell(r.first).is_some() {
                return Some(r.first);
            }
            let end = self.shift.at.saturating_add(self.shift.count);
            if !self.shift.insert && self.along(r.last) >= end {
                return Some(self.at(end, self.across(r.first)));
            }
            let (_, b) = self.band?;
            (self.across(r.last) > b).then(|| self.at(self.along(r.first), b + 1))
        })
    }

    /// Move the ranges a rule applies to. Returns how far (rows, columns) the relative
    /// references of its formulas are to be offset first, when the cell they were written for
    /// is deleted.
    pub(crate) fn rule(self, sqref: &mut Vec<CellRange>) -> Option<(i64, i64)> {
        let was = sqref.first()?.first;
        let kept = self.first_kept(sqref);
        let mut out: Vec<CellRange> = sqref.iter().flat_map(|r| self.parts(*r)).collect();
        // The range with that cell stays the first.
        if let Some(i) = kept
            .and_then(|k| self.cell(k))
            .and_then(|k| out.iter().position(|r| r.first == k))
        {
            let first = out.remove(i);
            out.insert(0, first);
        }
        *sqref = out;
        let k = kept.filter(|k| *k != was)?;
        Some((
            i64::from(k.row) - i64::from(was.row),
            i64::from(k.col) - i64::from(was.col),
        ))
    }

    /// Why the change cannot be made on `ws`, if so. An array formula or data table over several
    /// cells is changed whole or not at all: no cells can be inserted into it or deleted
    /// from it. Tables and pivot reports are not torn by a band.
    #[must_use]
    pub fn blocked(self, ws: &Worksheet) -> Option<Blocked> {
        if (ws.tables.iter().map(|t| t.range))
            .chain(ws.pivots.iter().map(|p| p.location))
            .any(|r| self.cuts(r))
        {
            return Some(Blocked::Table);
        }
        // The header row goes only with the whole table: its cells hold the column names.
        if (ws.tables.iter()).any(|t| {
            crate::table::has_header(t)
                && self.shift.dim == Dimension::Rows
                && self.whole(t.range)
                && self.cell(t.range.first).is_none()
                && self.range(t.range).is_some()
        }) {
            return Some(Blocked::Table);
        }
        let size = |r: CellRange| (r.last.row - r.first.row, r.last.col - r.first.col);
        (ws.cells.values())
            .filter_map(|c| c.formula.as_ref())
            .filter(|f| !f.dynamic)
            .filter_map(|f| match &f.kind {
                // With the row above and the column on the left, which hold its values.
                FormulaKind::DataTable { range } => CellRange::parse(range).map(|mut r| {
                    r.first.row = r.first.row.saturating_sub(1);
                    r.first.col = r.first.col.saturating_sub(1);
                    r
                }),
                _ => array_range(f),
            })
            .filter(|r| r.first != r.last)
            .any(|r| self.cuts(r) || self.range(r).is_some_and(|n| size(n) != size(r)))
            .then_some(Blocked::Array)
    }
}

#[cfg(test)]
#[path = "band_tests.rs"]
mod tests;
