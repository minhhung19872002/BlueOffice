//! The open workbook with an index of its legacy array formulas.
//!
//! Reading the formula-bar contents of a cell must know whether the cell lies in a legacy
//! array formula (ECMA-376 Part 1, §18.17.2.4): scanning every cell of the sheet cost
//! 1.3–1.8 ms per arrow key on a large sheet. [`WbSlot`] keeps the anchors of those arrays
//! per sheet, built on first use and dropped by any mutable access to the workbook
//! (`DerefMut`), so the index can never be stale.
//!
//! A file whose saved results stand is opened without a formula engine; the slot builds it
//! right before the first mutable access, from the workbook as it was read — unless it was
//! built in idle time before that ([`WbSlot::build_in_background`], [`WbSlot::build_slice`]).

use std::ops::{Deref, DerefMut};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use bo_model::sheet::{CellRange, FormulaKind, Workbook, Worksheet};
use bo_sheet::live::DeferredCalc;

/// Legacy array formulas of one sheet: (anchor, range).
pub(crate) type SheetArrays = Vec<((u32, u32), CellRange)>;

/// The thread building a formula engine; it stops when the workbook is closed.
#[cfg(not(target_arch = "wasm32"))]
struct Building {
    thread: Option<std::thread::JoinHandle<()>>,
    closed: Arc<AtomicBool>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Building {
    fn finish(mut self) {
        if let Some(t) = self.thread.take() {
            // If it failed, the engine is built again by the change itself.
            let _ = t.join();
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Building {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Relaxed);
    }
}

/// The open workbook plus a lazily built legacy-array index.
pub(crate) struct WbSlot {
    /// Shared only with a thread building the formula engine.
    wb: Arc<Workbook>,
    /// Per-sheet array anchors; `None` until read after the last mutable access.
    arrays: Mutex<Option<Vec<SheetArrays>>>,
    /// The formula engine still to be built.
    calc: Option<DeferredCalc>,
    /// The thread building it.
    #[cfg(not(target_arch = "wasm32"))]
    building: Option<Building>,
}

impl WbSlot {
    pub(crate) fn new(wb: Workbook) -> Self {
        Self {
            wb: Arc::new(wb),
            arrays: Mutex::new(None),
            calc: None,
            #[cfg(not(target_arch = "wasm32"))]
            building: None,
        }
    }

    /// Builds the formula engine with `calc` before the first change.
    pub(crate) fn defer(&mut self, calc: Option<DeferredCalc>) {
        self.calc = calc;
    }

    /// Whether the formula engine is still to be built.
    pub(crate) fn is_deferred(&self) -> bool {
        self.calc.is_some()
    }

    /// Whether the formula engine is still to be built or being built.
    pub(crate) fn engine_is_coming(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.building.is_some() {
            return true;
        }
        self.calc.is_some()
    }

    /// Builds the formula engine on a thread; a change made meanwhile waits for it.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn build_in_background(&mut self) {
        /// Cells between two looks at `closed`.
        const PART: usize = 1 << 16;
        let Some(mut calc) = self.calc.take() else {
            return;
        };
        let wb = Arc::clone(&self.wb);
        let closed = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&closed);
        // Without a thread the engine is missing at the first change and is built there.
        self.building = std::thread::Builder::new()
            .name("bo-sheet-calc".into())
            .spawn(move || while !stop.load(Ordering::Relaxed) && calc.step(&wb, PART) {})
            .ok()
            .map(|t| Building {
                thread: Some(t),
                closed,
            });
    }

    /// Builds about `cells` cells of the formula engine; whether there is more to build.
    pub(crate) fn build_slice(&mut self, cells: usize) -> bool {
        let more = (self.calc.as_mut()).is_some_and(|c| c.step(&self.wb, cells));
        if !more {
            self.calc = None;
        }
        more
    }

    /// The legacy array formula (anchor, range) of sheet `sheet` covering `(row, col)`.
    pub(crate) fn legacy_array_at(
        &self,
        sheet: usize,
        row: u32,
        col: u32,
    ) -> Option<((u32, u32), CellRange)> {
        let here = bo_model::sheet::CellRef { row, col };
        let mut guard = self
            .arrays
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let index = guard.get_or_insert_with(|| self.wb.sheets.iter().map(scan).collect());
        index
            .get(sheet)?
            .iter()
            .find(|(_, r)| r.contains(here))
            .copied()
    }
}

impl WbSlot {
    /// The legacy array formulas of sheet `sheet` (index built on first use).
    pub(crate) fn arrays_of(&self, sheet: usize) -> SheetArrays {
        let mut guard = self
            .arrays
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let index = guard.get_or_insert_with(|| self.wb.sheets.iter().map(scan).collect());
        index.get(sheet).cloned().unwrap_or_default()
    }

    /// The index, taken out before an edit of known cells (see [`WbSlot::restore_index`]).
    pub(crate) fn take_index(&mut self) -> Option<Vec<SheetArrays>> {
        self.arrays
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    /// After an edit that changed only cells `cells` of sheet `sheet` (values and
    /// formulas typed or pasted, with recalculated results elsewhere): puts back the index
    /// taken before, updated for those cells, instead of scanning every cell again on the
    /// next look-up (a million-cell sheet cost ~15 ms per Enter, round 59).
    pub(crate) fn restore_index(
        &mut self,
        index: Option<Vec<SheetArrays>>,
        sheet: usize,
        cells: &[(u32, u32)],
    ) {
        let Some(mut index) = index else {
            return;
        };
        if index.len() != self.wb.sheets.len() {
            return;
        }
        let (Some(list), Some(ws)) = (index.get_mut(sheet), self.wb.sheets.get(sheet)) else {
            return;
        };
        if cells.len() > 64 {
            let set: std::collections::HashSet<(u32, u32)> = cells.iter().copied().collect();
            list.retain(|(k, _)| !set.contains(k));
        } else {
            list.retain(|(k, _)| !cells.contains(k));
        }
        for &k in cells {
            let Some(f) = ws.cells.get(&k).and_then(|c| c.formula.as_ref()) else {
                continue;
            };
            if let (false, FormulaKind::Array { range }) = (f.dynamic, &f.kind) {
                if let Some(r) = CellRange::parse(range) {
                    list.push((k, r));
                }
            }
        }
        *self
            .arrays
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(index);
    }
}

/// Every legacy (non-dynamic) array formula of `ws`.
pub(crate) fn scan(ws: &Worksheet) -> SheetArrays {
    ws.cells
        .iter()
        .filter_map(|(&k, c)| {
            let f = c.formula.as_ref()?;
            if f.dynamic {
                return None;
            }
            match &f.kind {
                FormulaKind::Array { range } => CellRange::parse(range).map(|r| (k, r)),
                _ => None,
            }
        })
        .collect()
}

impl From<Workbook> for WbSlot {
    fn from(wb: Workbook) -> Self {
        Self::new(wb)
    }
}

impl Deref for WbSlot {
    type Target = Workbook;
    fn deref(&self) -> &Workbook {
        &self.wb
    }
}

impl DerefMut for WbSlot {
    fn deref_mut(&mut self) -> &mut Workbook {
        // Any change may add, move or remove an array formula.
        *self
            .arrays
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        if let Some(calc) = self.calc.take() {
            calc.build(&self.wb);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(b) = self.building.take() {
            b.finish();
        }
        Arc::make_mut(&mut self.wb)
    }
}

impl Clone for WbSlot {
    fn clone(&self) -> Self {
        Self::new(Workbook::clone(&self.wb))
    }
}

impl std::fmt::Debug for WbSlot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.wb.fmt(f)
    }
}
