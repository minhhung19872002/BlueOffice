//! Undo of inserted / deleted rows and columns without a copy of the workbook
//! (SHEET-PERF-002).
//!
//! The step keeps the workbook without its cells (settings, names, merges, charts …;
//! pivot cache records are shared), the cells the change removed, and the formulas it
//! rewrote. Undo moves the remaining cells back, puts those two back and swaps the
//! settings, which gives the inverse step for redo.

use super::light_undo::shell;
use bo_model::sheet::{Cell, CellRef, Formula, Workbook};
use bo_sheet::shift::RefShift;
use bo_sheet::spill_cells::{result_cells, take_result_cells};

type Key = (u32, u32);

/// The state on the other side of one insertion or deletion.
pub(crate) struct Structure {
    shell: Box<Workbook>,
    sheet: usize,
    /// How the cells move to reach that state.
    shift: RefShift,
    /// Cells of that state which do not exist in the current one.
    cells: Vec<(Key, Cell)>,
    /// Formulas which differ in that state, by sheet and cell (its positions).
    formulas: Vec<(usize, Key, Formula)>,
    /// Results of the array formulas in that state, by sheet.
    results: Vec<Vec<(Key, Cell)>>,
}

/// The change that takes `m` back.
fn opposite(m: RefShift) -> RefShift {
    RefShift::new(m.dim, m.at, m.count, !m.insert)
}

/// Moves the cells of `sheet`; returns those that have no place afterwards.
fn move_cells(wb: &mut Workbook, sheet: usize, m: RefShift) -> Vec<(Key, Cell)> {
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
    shift: RefShift,
    cells: Vec<(Key, Cell)>,
    formulas: Vec<(usize, Key, Formula)>,
    results: Vec<Vec<(Key, Cell)>>,
}

impl Before {
    /// Records `wb` before `shift` is made on `sheet`.
    pub(crate) fn new(wb: &mut Workbook, sheet: usize, shift: RefShift) -> Before {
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
            shift: opposite(shift),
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
        let back = opposite(self.shift);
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

    /// Cells and formulas the step holds.
    #[cfg(test)]
    pub(crate) fn held(&self) -> (usize, usize) {
        (self.cells.len(), self.formulas.len())
    }
}

#[cfg(test)]
#[path = "structure_undo_tests.rs"]
mod tests;
