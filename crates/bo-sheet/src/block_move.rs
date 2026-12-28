//! What follows cells that are cut and pasted (measured on the reference through its object
//! model): references to them in formulas, names, rules, charts, controls and pivot sources,
//! and the tables, sparklines and threads that stand on them.

use bo_model::sheet::{CellRange, CellRef, SparklineGroup, Workbook};

use crate::calc::{CellMove, FormulaAdjuster};
use crate::merged::{shifted, within};
use crate::ops::adjust_formulas_with;

/// The cells `from` of sheet `from_sheet` move to `to` (top-left cell) of `to_sheet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockMove {
    /// Sheet the cells leave.
    pub from_sheet: usize,
    /// The cells.
    pub from: CellRange,
    /// Sheet they go to.
    pub to_sheet: usize,
    /// Their new top-left cell.
    pub to: CellRef,
}

impl BlockMove {
    fn by(&self) -> (i64, i64) {
        (
            i64::from(self.to.row) - i64::from(self.from.first.row),
            i64::from(self.to.col) - i64::from(self.from.first.col),
        )
    }

    /// Whether the cells go to another sheet.
    #[must_use]
    pub fn leaves(&self) -> bool {
        self.from_sheet != self.to_sheet
    }

    /// The move as formulas see it.
    #[must_use]
    pub fn cell_move(&self, wb: &Workbook) -> CellMove {
        let name = |i: usize| wb.sheets.get(i).map_or(String::new(), |s| s.name.clone());
        let (d_rows, d_cols) = self.by();
        CellMove {
            from_sheet: name(self.from_sheet),
            to_sheet: name(self.to_sheet),
            first_row: self.from.first.row,
            first_col: self.from.first.col,
            last_row: self.from.last.row,
            last_col: self.from.last.col,
            d_rows,
            d_cols,
            only_cells: false,
        }
    }

    fn moved(&self, r: &CellRange) -> Option<CellRange> {
        let (rows, cols) = self.by();
        if within(r, &self.from) {
            shifted(r, rows, cols)
        } else {
            None
        }
    }

    /// Every reference of the workbook to the cells follows them. The formulas of the cells
    /// themselves are not among them when they are not in the sheet any more.
    pub fn references(&self, wb: &mut Workbook, adj: &dyn FormulaAdjuster) {
        let mv = self.cell_move(wb);
        // A print area names cells of its own sheet.
        let print = self.leaves().then(|| {
            let ws = &wb.sheets[self.from_sheet];
            (ws.print_area.clone(), ws.print_titles.clone())
        });
        // No sheet is "changed": the sources of pivot tables are not formulas (below).
        adjust_formulas_with(wb, "", &|text, host| {
            adj.moved(text, host.unwrap_or_default(), &mv)
        });
        if let Some((area, titles)) = print {
            let ws = &mut wb.sheets[self.from_sheet];
            (ws.print_area, ws.print_titles) = (area, titles);
        }
        // Pivot cache sources (§18.10.1.98 worksheetSource `@sheet`, `@ref`).
        for c in &mut wb.pivot_caches {
            let (Some(sheet), Some(r)) = (c.source_sheet.as_mut(), c.source_ref.as_mut()) else {
                continue;
            };
            if !bo_formula::same_name(sheet, &mv.from_sheet) {
                continue;
            }
            if let Some(new) = CellRange::parse(r).and_then(|r| self.moved(&r)) {
                *r = new.to_string();
                sheet.clone_from(&mv.to_sheet);
            }
        }
    }

    /// The tables (§18.5), sparklines ([MS-XLSX] `x14:sparkline`) and comment threads on the
    /// cells go with them; sparklines and threads that were at the target are gone.
    pub fn belongings(&self, wb: &mut Workbook) {
        let target = shifted(&self.from, self.by().0, self.by().1);
        let (Some(target), true) = (target, self.to_sheet < wb.sheets.len()) else {
            return;
        };
        let Some(ws) = wb.sheets.get_mut(self.from_sheet) else {
            return;
        };
        let (tables, rest) = std::mem::take(&mut ws.tables)
            .into_iter()
            .partition::<Vec<_>, _>(|t| within(&t.range, &self.from));
        ws.tables = rest;
        let (threads, rest) = std::mem::take(&mut ws.threaded_comments)
            .into_iter()
            .partition::<Vec<_>, _>(|t| self.from.contains(t.cell));
        ws.threaded_comments = rest;
        // The note older programs show for a thread (§18.7.3) is one with it.
        let (notes, rest) = std::mem::take(&mut ws.comments)
            .into_iter()
            .partition::<Vec<_>, _>(|c| c.is_thread() && self.from.contains(c.cell));
        ws.comments = rest;
        let at = |c: CellRef| self.moved(&CellRange::single(c)).map(|r| r.first);
        let mut groups: Vec<SparklineGroup> = Vec::new();
        for g in &mut ws.sparkline_groups {
            let (gone, rest) = std::mem::take(&mut g.sparklines)
                .into_iter()
                .partition::<Vec<_>, _>(|s| self.from.contains(s.location));
            g.sparklines = rest;
            if gone.is_empty() {
                continue;
            }
            let mut own = g.clone();
            // The id names one group ([MS-XLSX] `xr2:uid`), here the one left behind.
            own.attrs.retain(|(k, _)| k != "xr2:uid");
            own.sparklines = gone
                .into_iter()
                .filter_map(|mut s| {
                    s.location = at(s.location)?;
                    Some(s)
                })
                .collect();
            groups.push(own);
        }
        let ws = &mut wb.sheets[self.to_sheet];
        for g in &mut ws.sparkline_groups {
            g.sparklines.retain(|s| !target.contains(s.location));
        }
        ws.sparkline_groups.extend(groups);
        ws.threaded_comments.retain(|t| !target.contains(t.cell));
        ws.threaded_comments
            .extend(threads.into_iter().filter_map(|mut t| {
                t.cell = at(t.cell)?;
                Some(t)
            }));
        ws.comments
            .retain(|c| !c.is_thread() || !target.contains(c.cell));
        ws.comments.extend(notes.into_iter().filter_map(|mut c| {
            c.move_to(at(c.cell)?);
            Some(c)
        }));
        ws.comments.sort_by_key(|c| (c.cell.row, c.cell.col));
        ws.tables.extend(tables.into_iter().filter_map(|mut t| {
            t.range = self.moved(&t.range)?;
            crate::table::sync_filter(&mut t);
            Some(t)
        }));
        for i in [self.from_sheet, self.to_sheet] {
            wb.sheets[i]
                .sparkline_groups
                .retain(|g| !g.sparklines.is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{Sparkline, Worksheet};

    #[test]
    fn sparklines_that_leave_have_no_id_of_the_old_group() {
        let mut wb = Workbook::new();
        wb.sheets.push(Worksheet::new("Two"));
        let at = |row| Sparkline {
            formula: Some("Sheet1!B1:D1".into()),
            location: CellRef::new(row, 0),
        };
        wb.sheets[0].sparkline_groups = vec![SparklineGroup {
            sparklines: vec![at(0), at(5)],
            attrs: vec![
                ("xr2:uid".into(), "{1}".into()),
                ("dateAxis".into(), "0".into()),
            ],
            ..SparklineGroup::default()
        }];
        let block = BlockMove {
            from_sheet: 0,
            from: CellRange::new(CellRef::new(0, 0), CellRef::new(1, 0)),
            to_sheet: 1,
            to: CellRef::new(3, 2),
        };
        block.belongings(&mut wb);
        let new = &wb.sheets[1].sparkline_groups;
        assert_eq!(new.len(), 1);
        assert_eq!(new[0].sparklines[0].location, CellRef::new(3, 2));
        assert_eq!(new[0].attrs, vec![("dateAxis".into(), "0".into())]);
        // The rest stays the group it was.
        let old = &wb.sheets[0].sparkline_groups[0];
        assert_eq!((old.sparklines.len(), old.attrs.len()), (1, 2));
    }
}
