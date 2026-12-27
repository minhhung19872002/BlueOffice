//! Result cells of array formulas when rows / columns are inserted or deleted.
//!
//! An array formula records the range its results fill (§18.3.1.40 `f/@ref`); the cells
//! of that range other than the formula's own hold results, not content. When the sheet
//! moves, the range has to move with them, or the results would be taken for typed values
//! that block the formula (`#SPILL!`).

use crate::band::Shift;
use crate::formula::array_range;
use bo_model::sheet::{Cell, CellRange, CellRef, CellValue, FormulaKind, Worksheet};
use std::collections::BTreeSet;

/// The array formulas of `ws` and the ranges they fill.
fn arrays(ws: &Worksheet) -> Vec<(CellRef, CellRange)> {
    ws.cells
        .iter()
        .filter_map(|(&(r, c), cell)| {
            let range = array_range(cell.formula.as_ref()?)?;
            Some((CellRef::new(r, c), range))
        })
        .collect()
}

/// Cells without a formula in `range` other than `anchor`.
fn followers(ws: &Worksheet, anchor: CellRef, range: CellRange) -> Vec<(u32, u32)> {
    let (a, b) = (range.first, range.last);
    ws.cells
        .range((a.row, a.col)..=(b.row, b.col))
        .filter(|(&(r, c), cell)| {
            (a.col..=b.col).contains(&c)
                && (r, c) != (anchor.row, anchor.col)
                && cell.formula.is_none()
        })
        .map(|(k, _)| *k)
        .collect()
}

/// Takes the value out of a result cell; a cell with a format stays.
fn clear(ws: &mut Worksheet, k: (u32, u32)) {
    if let Some(cell) = ws.cells.get_mut(&k) {
        if cell.style == 0 {
            ws.cells.remove(&k);
        } else {
            *cell = Cell {
                style: cell.style,
                ..Cell::new(CellValue::Empty)
            };
        }
    }
}

/// The result cells of the array formulas of `ws`.
#[must_use]
pub fn result_cells(ws: &Worksheet) -> Vec<((u32, u32), Cell)> {
    let keys: BTreeSet<(u32, u32)> = arrays(ws)
        .into_iter()
        .flat_map(|(at, range)| followers(ws, at, range))
        .collect();
    keys.into_iter()
        .filter_map(|k| Some((k, ws.cells.get(&k)?.clone())))
        .collect()
}

/// Takes the results of every array formula out of `ws`; returns the cells as they were.
pub fn take_result_cells(ws: &mut Worksheet) -> Vec<((u32, u32), Cell)> {
    let out = result_cells(ws);
    for (k, _) in &out {
        clear(ws, *k);
    }
    out
}

/// Before the cells move by `m`: the ranges of array formulas follow. An array which the
/// change cuts, stretches or leaves without its formula loses its results; the next
/// calculation fills them in again.
pub(crate) fn shift_arrays(ws: &mut Worksheet, m: Shift) {
    let size = |r: CellRange| (r.last.row - r.first.row, r.last.col - r.first.col);
    for (at, range) in arrays(ws) {
        let to = m.cell(at);
        let moved = m
            .range(range)
            .filter(|n| size(*n) == size(range) && !m.cuts(range));
        let new = match (to, moved) {
            (Some(_), Some(n)) => n,
            (to, _) => {
                for k in followers(ws, at, range) {
                    clear(ws, k);
                }
                let Some(n) = to else { continue };
                // An array entered over a range keeps the range (stretched or cut).
                let entered = ws
                    .cells
                    .get(&(at.row, at.col))
                    .and_then(|c| c.formula.as_ref())
                    .is_some_and(|f| !f.dynamic);
                let whole = m.range(range).filter(|_| entered);
                whole.unwrap_or_else(|| CellRange::new(n, n))
            }
        };
        if let Some(f) = ws
            .cells
            .get_mut(&(at.row, at.col))
            .and_then(|c| c.formula.as_mut())
        {
            if new != range {
                f.kind = FormulaKind::Array {
                    range: new.to_string().into(),
                };
            }
        }
    }
}
