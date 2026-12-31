//! Undo of inserted / deleted rows, columns and cells without a copy of the workbook
//! (SHEET-PERF-002).
//!
//! The step keeps the workbook without its cells (settings, names, merges, charts …;
//! pivot cache records are shared), the cells the change removed, and the formulas it
//! rewrote. Undo moves the remaining cells back, puts those two back and swaps the
//! settings, which gives the inverse step for redo.

use super::cmd::Recalc;
use super::light_undo::shell;
use super::{SheetEngine, UndoEntry};
use crate::{EngineError, Result};
use bo_model::sheet::{Cell, CellRange, CellRef, Formula, Workbook, Worksheet};
use bo_sheet::band::{Blocked, Shift};
use bo_sheet::spill_cells::{result_cells, take_result_cells};

type Key = (u32, u32);

/// The state on the other side of one insertion or deletion.
pub(crate) struct Structure {
    shell: Box<Workbook>,
    sheet: usize,
    /// How the cells move to reach that state.
    shift: Shift,
    /// Cells of that state which do not exist in the current one.
    cells: Vec<(Key, Cell)>,
    /// Formulas which differ in that state, by sheet and cell (its positions).
    formulas: Vec<(usize, Key, Formula)>,
    /// Results of the array formulas in that state, by sheet.
    results: Vec<Vec<(Key, Cell)>>,
}

/// Moves the cells of `sheet`; returns those that have no place afterwards.
fn move_cells(wb: &mut Workbook, sheet: usize, m: Shift) -> Vec<(Key, Cell)> {
    let mut gone = Vec::new();
    if let Some(ws) = wb.sheets.get_mut(sheet) {
        let mut kept = Vec::with_capacity(ws.cells.len());
        for ((r, c), cell) in std::mem::take(&mut ws.cells) {
            match m.cell(CellRef::new(r, c)) {
                Some(n) => kept.push(((n.row, n.col), cell)),
                None => gone.push(((r, c), cell)),
            }
        }
        ws.cells = kept.into_iter().collect();
    }
    gone
}

/// What [`Structure`] needs from the workbook before the change.
pub(crate) struct Before {
    shell: Box<Workbook>,
    sheet: usize,
    shift: Shift,
    cells: Vec<(Key, Cell)>,
    formulas: Vec<(usize, Key, Formula)>,
    results: Vec<Vec<(Key, Cell)>>,
}

impl Before {
    /// Records `wb` before `shift` is made on `sheet`.
    pub(crate) fn new(wb: &mut Workbook, sheet: usize, shift: Shift) -> Before {
        let mut state = shell(wb);
        state.pivot_caches.clone_from(&wb.pivot_caches);
        let mut cells = Vec::new();
        let mut formulas = Vec::new();
        let results: Vec<_> = wb.sheets.iter().map(result_cells).collect();
        for (s, ws) in wb.sheets.iter().enumerate() {
            for (&(r, c), cell) in &ws.cells {
                if s == sheet && shift.cell(CellRef::new(r, c)).is_none() {
                    cells.push(((r, c), cell.clone()));
                } else if let Some(f) = &cell.formula {
                    formulas.push((s, (r, c), f.clone()));
                }
            }
        }
        Before {
            shell: state,
            sheet,
            shift,
            cells,
            formulas,
            results,
        }
    }

    /// The undo step, once the change is made in `wb`.
    pub(crate) fn finish(self, wb: &Workbook) -> Structure {
        let Before {
            shell,
            sheet,
            shift,
            cells,
            mut formulas,
            results,
        } = self;
        formulas.retain(|(s, (r, c), f)| {
            let at = if *s == sheet {
                shift.cell(CellRef::new(*r, *c)).map(|n| (n.row, n.col))
            } else {
                Some((*r, *c))
            };
            let now = at.and_then(|k| wb.sheets.get(*s)?.cells.get(&k)?.formula.as_ref());
            now != Some(f)
        });
        formulas.shrink_to_fit();
        Structure {
            shell,
            sheet,
            shift: shift.opposite(),
            cells,
            formulas,
            results,
        }
    }
}

impl Structure {
    /// Goes to the recorded state; returns the step that comes back.
    pub(crate) fn apply(self, wb: &mut Workbook) -> Structure {
        let mut cur = std::mem::replace(wb, *self.shell);
        for (a, b) in wb.sheets.iter_mut().zip(cur.sheets.iter_mut()) {
            std::mem::swap(&mut a.cells, &mut b.cells);
        }
        let back = self.shift.opposite();
        // Results are not content: they go before the cells move and come back after.
        let left: Vec<_> = wb.sheets.iter_mut().map(take_result_cells).collect();
        let gone = move_cells(wb, self.sheet, self.shift);
        if let Some(ws) = wb.sheets.get_mut(self.sheet) {
            ws.cells.extend(self.cells);
        }
        let mut formulas = Vec::with_capacity(self.formulas.len());
        for (s, (r, c), f) in self.formulas {
            let slot = wb
                .sheets
                .get_mut(s)
                .and_then(|ws| ws.cells.get_mut(&(r, c)))
                .and_then(|cell| cell.formula.as_mut());
            let Some(slot) = slot else { continue };
            // Where the cell is on the side we come from.
            let at = if s == self.sheet {
                back.cell(CellRef::new(r, c)).map(|n| (n.row, n.col))
            } else {
                Some((r, c))
            };
            let old = std::mem::replace(slot, f);
            if let Some(k) = at {
                formulas.push((s, k, old));
            }
        }
        for (ws, cells) in wb.sheets.iter_mut().zip(self.results) {
            ws.cells.extend(cells);
        }
        Structure {
            shell: Box::new(cur),
            sheet: self.sheet,
            shift: back,
            cells: gone,
            formulas,
            results: left,
        }
    }

    /// The sheet, and how its cells move when the step is applied.
    pub(crate) fn change(&self) -> (usize, Shift) {
        (self.sheet, self.shift)
    }

    /// Cells and formulas the step holds.
    #[cfg(test)]
    pub(crate) fn held(&self) -> (usize, usize) {
        (self.cells.len(), self.formulas.len())
    }
}

/// Refusal of an edit that would move only some cells of a table or a pivot table report.
pub const TABLE_PART: &str = "part of a table";

/// Refuses a change that would tear an array formula, a table or a pivot report apart.
pub(super) fn check(ws: &Worksheet, shift: Shift) -> Result<()> {
    match shift.blocked(ws) {
        None => Ok(()),
        Some(Blocked::Array) => Err(EngineError::Sheet(super::ARRAY_PART.into())),
        Some(Blocked::Table) => Err(EngineError::Sheet(TABLE_PART.into())),
    }
}

impl SheetEngine {
    /// Takes the content of the cells of `range`; the formats stay.
    pub(super) fn empty_cells(&mut self, sheet: usize, range: CellRange) -> Result<()> {
        self.edit(sheet, Recalc::All, |wb, _| {
            let row = range.first.row;
            let cells = (row, range.first.col)..=(row, range.last.col);
            for (_, cell) in wb.sheets[sheet].cells.range_mut(cells) {
                *cell = Cell {
                    style: cell.style,
                    ..Cell::default()
                };
            }
            Ok(())
        })
    }

    /// Inserts empty cells over `range` or deletes its cells; the other cells of its columns
    /// (`down`) or rows move.
    pub(super) fn shift_cells(
        &mut self,
        sheet: usize,
        range: CellRange,
        down: bool,
        insert: bool,
    ) -> Result<()> {
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let ws = (wb.sheets.get(sheet)).ok_or(EngineError::PageOutOfRange(sheet))?;
        let shift = Shift::cells(range, down, insert);
        check(ws, shift)?;
        if let Some((kept, rest)) = shift.keep_data_row(ws) {
            let depth = self.undo.len();
            self.empty_cells(sheet, kept)?;
            if rest.is_some() {
                let (a, b) = (range.first, range.last);
                let below = CellRange::new(CellRef::new(a.row + 1, a.col), b);
                self.shift_cells(sheet, below, down, insert)?;
            }
            self.merge_history_since(depth);
            return Ok(());
        }
        if wb
            .sheets
            .iter()
            .any(|w| super::protect::sheet_info(w).protected)
        {
            // Which locked cells changed is told by comparing with the workbook before.
            return self.edit(sheet, Recalc::All, |wb, adj| {
                bo_sheet::ops::shift_cells(wb, sheet, range, down, insert, adj)
                    .map_err(|e| EngineError::Sheet(e.to_string()))
            });
        }
        let before = Before::new(wb, sheet, shift);
        bo_sheet::ops::shift_cells(wb, sheet, range, down, insert, &self.adjuster)
            .map_err(|e| EngineError::Sheet(e.to_string()))?;
        let step = before.finish(wb);
        self.live.reload(wb);
        self.invalidate(Some(sheet));
        self.push_undo(UndoEntry::Structure(Box::new(step)));
        Ok(())
    }
}

#[cfg(test)]
#[path = "structure_undo_tests.rs"]
mod tests;
