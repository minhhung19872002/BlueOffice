//! Review ▸ Workbook Statistics: how much there is on a sheet and in the workbook (read only).
//!
//! * `workbookStats` `{ sheet }` → `{ end, sheet: { cells, … }, workbook: { sheets, cells, … } }`.
//!   The first three counts of each list are always there, the others only when not 0, as in the
//!   reference application's box.

use super::SheetEngine;
use crate::Result;
use bo_model::sheet::{Cell, CellRange, CellRef, CellValue, Worksheet};
use serde_json::{json, Map, Value};

const NAMES: [&str; 8] = [
    "cells", "tables", "pivots", "formulas", "charts", "objects", "comments", "notes",
];
/// The counts listed even when they are 0.
const ALWAYS: [&str; 3] = ["cells", "tables", "formulas"];
/// The counts of the workbook: the first ones of [`NAMES`], without objects and remarks.
const OF_WORKBOOK: usize = 5;

/// `arrays`: the ranges of the array formulas; each of their cells is one with a formula.
fn count(ws: &Worksheet, arrays: &[CellRange]) -> [usize; 8] {
    let inside = |r: &CellRange, (row, col): (u32, u32)| {
        (r.first.row..=r.last.row).contains(&row) && (r.first.col..=r.last.col).contains(&col)
    };
    let area = |r: &CellRange| r.rows() as usize * r.cols() as usize;
    let (mut formulas, mut values) = (arrays.iter().map(area).sum::<usize>(), 0);
    for (at, c) in &ws.cells {
        let data = c.formula.is_some() || !matches!(c.value, CellValue::Empty);
        if !data || arrays.iter().any(|r| inside(r, *at)) {
            continue;
        }
        if c.formula.is_some() {
            formulas += 1;
        } else {
            values += 1;
        }
    }
    let threads = (ws.threaded_comments.iter())
        .filter(|c| c.parent_id.is_none())
        .count();
    let notes = (ws.comments.iter())
        .filter(|c| super::notes_cmd::is_note(ws, c))
        .count();
    [
        formulas + values,
        ws.tables.len(),
        ws.pivots.len(),
        formulas,
        ws.charts.len(),
        ws.shape_groups.len() + ws.diagrams.len() + ws.form_controls.len(),
        threads,
        notes,
    ]
}

fn listed(counts: &[usize]) -> Map<String, Value> {
    (NAMES.iter().zip(counts))
        .filter(|(name, n)| **n > 0 || ALWAYS.contains(name))
        .map(|(name, n)| ((*name).to_owned(), json!(n)))
        .collect()
}

impl SheetEngine {
    fn array_ranges(&self, sheet: usize) -> Vec<CellRange> {
        let arrays = self.wb.as_ref().map(|s| s.arrays_of(sheet));
        arrays
            .iter()
            .flat_map(|a| a.iter().map(|(_, r)| *r))
            .collect()
    }

    pub(super) fn workbook_stats(&self, sheet: usize) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        // The corner of the cells in use: also those with a format or a note only.
        let used =
            |c: &Cell| c.style != 0 || c.formula.is_some() || !matches!(c.value, CellValue::Empty);
        let cells = ws.cells.iter().filter(|(_, c)| used(c)).map(|(k, _)| *k);
        let notes = ws.comments.iter().map(|c| (c.cell.row, c.cell.col));
        let end = cells
            .chain(notes)
            .reduce(|m, k| (m.0.max(k.0), m.1.max(k.1)));
        let wb = self.wb()?;
        let mut all = [0; OF_WORKBOOK];
        for (i, ws) in wb.sheets.iter().enumerate() {
            for (sum, n) in all.iter_mut().zip(count(ws, &self.array_ranges(i))) {
                *sum += n;
            }
        }
        let mut workbook = listed(&all);
        workbook.insert("sheets".into(), json!(wb.sheets.len()));
        Ok(json!({
            "end": end.map(|(row, col)| CellRef::new(row, col).to_string()),
            "sheet": listed(&count(ws, &self.array_ranges(sheet))),
            "workbook": workbook,
        }))
    }
}
