//! What sits on the cells of a reloaded table goes with them: notes (ECMA-376 Part 1, §18.7.3
//! `comment`), threaded comments ([MS-XLSX] `CT_ThreadedComment`), links (§18.3.1.47
//! `hyperlink`), conditional formats (§18.3.1.18), data validations (§18.3.1.32) and
//! sparklines ([MS-XLSX] `x14:sparkline`).
//!
//! A range over all data rows of a column covers all of them afterwards too; a range over some
//! of them follows those rows.

use crate::table::{data_rows, has_totals};
use bo_formula::{format, offset_relative, parse};
use bo_model::sheet::{CellRange, CellRef, Table, Worksheet};
use std::collections::BTreeMap;

/// Sorted row spans, first and last row each.
type Spans = Vec<(u32, u32)>;

/// Where the cells of the old table are now.
pub(super) struct Moves {
    area: CellRange,
    /// First and last data row before; none when the table had no data rows.
    data: Option<(u32, u32)>,
    /// First and last data row now.
    now: (u32, u32),
    /// Totals row before and now.
    totals: Option<(u32, u32)>,
    /// New sheet column by old column offset (`None`: gone).
    columns: Vec<Option<u32>>,
    /// New sheet row by old data row offset (`None`: gone).
    rows: Vec<Option<u32>>,
}

impl Moves {
    /// `now`: the data rows of the new range; `matched`: the old row of every new row.
    pub(super) fn new(
        old: &Table,
        now: (u32, u32),
        columns: Vec<Option<u32>>,
        matched: &[Option<u32>],
    ) -> Self {
        let data = data_rows(old);
        let mut rows = vec![None; data.map_or(0, |(a, b)| (b - a + 1) as usize)];
        if let Some((a, _)) = data {
            for (r, o) in matched.iter().enumerate() {
                if let Some(slot) = o.and_then(|o| rows.get_mut((o - a) as usize)) {
                    *slot = Some(now.0 + r as u32);
                }
            }
        }
        Self {
            area: old.range,
            data,
            now,
            totals: has_totals(old).then_some((old.range.last.row, now.1 + 1)),
            columns,
            rows,
        }
    }

    fn column(&self, c: u32) -> Option<u32> {
        if (self.area.first.col..=self.area.last.col).contains(&c) {
            self.columns
                .get((c - self.area.first.col) as usize)
                .copied()
                .flatten()
        } else {
            Some(c)
        }
    }

    /// New row of row `r` of the table.
    fn row(&self, r: u32) -> Option<u32> {
        match (self.data, self.totals) {
            (_, Some((was, now))) if r == was => Some(now),
            (Some((a, b)), _) if (a..=b).contains(&r) => {
                self.rows.get((r - a) as usize).copied().flatten()
            }
            _ => Some(r),
        }
    }

    /// New place of a cell (`None`: gone with its row or column).
    fn cell(&self, at: CellRef) -> Option<CellRef> {
        if !self.area.contains(at) {
            return Some(at);
        }
        Some(CellRef::new(self.row(at.row)?, self.column(at.col)?))
    }

    /// New row spans of the rows `a..=b` of one table column, and those outside the table.
    fn spans(&self, a: u32, b: u32) -> (Spans, Spans) {
        let (top, bottom) = (self.area.first.row, self.area.last.row);
        let mut out = Vec::new();
        if a < top {
            out.push((a, b.min(top - 1)));
        }
        let whole = self.data.is_some_and(|(x, y)| a <= x && y <= b);
        if b > bottom {
            // A span through the end of the table has no gap where the table became shorter.
            let end = self.totals.map_or(self.now.1, |t| t.1);
            let from = if whole { end + 1 } else { bottom + 1 }.max(a);
            if from <= b {
                out.push((from, b));
            }
        }
        let mut rows: Spans = Vec::new();
        let (from, to) = (a.max(top), b.min(bottom));
        if from <= to {
            match self.data {
                Some((x, y)) if whole => {
                    rows.extend((from < x).then_some((from, x - 1)));
                    rows.push(self.now);
                    if to > y {
                        rows.extend(self.totals.map(|t| (t.1, t.1)));
                    }
                }
                _ => rows.extend((from..=to).filter_map(|r| self.row(r)).map(|r| (r, r))),
            }
        }
        (joined(rows), out)
    }

    /// `ranges` after the reload; `None` when nothing changes.
    fn ranges(&self, ranges: &[CellRange]) -> Option<Vec<CellRange>> {
        if !ranges.iter().any(|r| super::crosses(r, &self.area)) {
            return None;
        }
        let mut out = Vec::new();
        for r in ranges {
            if !super::crosses(r, &self.area) {
                out.push(*r);
                continue;
            }
            // Row spans by new column.
            let mut by_col: BTreeMap<u32, Spans> = BTreeMap::new();
            let own = r.first.col.max(self.area.first.col)..=r.last.col.min(self.area.last.col);
            for c in own.clone() {
                let (inside, outside) = self.spans(r.first.row, r.last.row);
                if let Some(to) = self.column(c) {
                    by_col.entry(to).or_default().extend(inside);
                }
                by_col.entry(c).or_default().extend(outside);
            }
            // Whole columns left and right of the table stay as they are.
            let whole = vec![(r.first.row, r.last.row)];
            let mut parts: Vec<(u32, u32, Spans)> = Vec::new();
            if r.first.col < *own.start() {
                parts.push((r.first.col, own.start() - 1, whole.clone()));
            }
            parts.extend(by_col.into_iter().map(|(c, s)| (c, c, joined(s))));
            if r.last.col > *own.end() {
                parts.push((own.end() + 1, r.last.col, whole));
            }
            parts.sort_by_key(|p| p.0);
            let mut wide: Vec<(u32, u32, Spans)> = Vec::new();
            for (a, b, spans) in parts {
                match wide.last_mut() {
                    Some(w) if w.1 + 1 == a && w.2 == spans => w.1 = b,
                    _ => wide.push((a, b, spans)),
                }
            }
            for (a, b, spans) in wide {
                for (x, y) in spans {
                    let part = CellRange::new(CellRef::new(x, a), CellRef::new(y, b));
                    if !out.contains(&part) {
                        out.push(part);
                    }
                }
            }
        }
        (out != ranges).then_some(out)
    }
}

/// Sorted spans with touching ones joined.
fn joined(mut spans: Spans) -> Spans {
    spans.sort_unstable();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (a, b) in spans {
        match out.last_mut() {
            Some(l) if a <= l.1.saturating_add(1) => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// Move the relative references of a formula written for the first cell of `was` to that of
/// `now`. The columns were followed already (`move_columns`).
fn rebase<'a>(
    formulas: impl Iterator<Item = &'a mut String>,
    was: &[CellRange],
    now: &[CellRange],
) {
    let (Some(a), Some(b)) = (was.first(), now.first()) else {
        return;
    };
    let by = i64::from(b.first.row) - i64::from(a.first.row);
    if by == 0 {
        return;
    }
    for f in formulas {
        if let Ok(e) = parse(f) {
            *f = format(&offset_relative(&e, by, 0));
        }
    }
}

/// Whether anything of the sheet can follow rows of table `t`.
pub(super) fn any(ws: &Worksheet, t: &Table) -> bool {
    let on = |r: &CellRange| super::crosses(r, &t.range);
    ws.comments.iter().any(|c| t.range.contains(c.cell))
        || (ws.threaded_comments.iter()).any(|c| t.range.contains(c.cell))
        || ws.hyperlinks.iter().any(|h| on(&h.range))
        || (ws.conditional_formats.iter()).any(|c| c.sqref.iter().any(on))
        || ws.data_validations.iter().any(|d| d.sqref.iter().any(on))
        || (ws.sparkline_groups.iter())
            .any(|g| g.sparklines.iter().any(|s| t.range.contains(s.location)))
}

/// Move everything that sits on the table's cells. Returns the notes and comment threads that
/// went away with their cell.
pub(super) fn follow(ws: &mut Worksheet, m: &Moves) -> usize {
    // A thread also has a note at its cell for older readers: one loss, not two.
    let mut lost: std::collections::HashSet<CellRef> = std::collections::HashSet::new();
    ws.comments.retain_mut(|c| {
        let to = m.cell(c.cell);
        if let Some(to) = to.filter(|to| *to != c.cell) {
            c.move_to(to);
        } else if to.is_none() {
            lost.insert(c.cell);
        }
        to.is_some()
    });
    ws.threaded_comments.retain_mut(|c| {
        let to = m.cell(c.cell);
        if let Some(to) = to {
            c.cell = to;
        } else {
            lost.insert(c.cell);
        }
        to.is_some()
    });
    let links = std::mem::take(&mut ws.hyperlinks);
    for h in links {
        match m.ranges(&[h.range]) {
            None => ws.hyperlinks.push(h),
            Some(parts) => ws.hyperlinks.extend(parts.into_iter().map(|range| {
                let mut h = h.clone();
                h.range = range;
                h
            })),
        }
    }
    ws.conditional_formats.retain_mut(|cf| {
        if let Some(now) = m.ranges(&cf.sqref) {
            rebase(
                cf.rules.iter_mut().flat_map(|r| &mut r.formulas),
                &cf.sqref,
                &now,
            );
            cf.sqref = now;
        }
        !cf.sqref.is_empty()
    });
    ws.data_validations.retain_mut(|dv| {
        if let Some(now) = m.ranges(&dv.sqref) {
            rebase(
                [&mut dv.formula1, &mut dv.formula2].into_iter().flatten(),
                &dv.sqref,
                &now,
            );
            dv.sqref = now;
        }
        !dv.sqref.is_empty()
    });
    for g in &mut ws.sparkline_groups {
        g.sparklines.retain_mut(|s| {
            let Some(to) = m.cell(s.location) else {
                return false;
            };
            let by = i64::from(to.row) - i64::from(s.location.row);
            if by != 0 {
                if let Some(e) = s.formula.as_deref().and_then(|f| parse(f).ok()) {
                    s.formula = Some(format(&offset_relative(&e, by, 0)));
                }
            }
            s.location = to;
            true
        });
    }
    ws.sparkline_groups.retain(|g| !g.sparklines.is_empty());
    lost.len()
}
