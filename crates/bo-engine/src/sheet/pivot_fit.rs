//! "Autofit column widths on update" of a pivot table (ECMA-376 Part 1, §18.10.1.73
//! `useAutoFormatting`): a report that is made, changed or refreshed gets columns as wide as what
//! it shows. Measured on the reference app: its own columns only, narrower too, and texts of the
//! sheet above or below the report do not count.

use super::cmd::SheetCommand;
use super::{SheetEngine, UndoEntry};
use crate::Result;
use bo_model::sheet::{CellRange, ControlPlacement, PivotLayout, PivotTable, Workbook, Worksheet};
use serde_json::Value;

/// Room of the button beside a field caption in points (19 px at 125 %, measured).
const FIELD_BUTTON: f64 = 11.4;

/// Which reports a command renders again.
#[derive(Clone, Copy)]
pub(super) enum Renewed {
    /// Those it changes.
    Changed,
    /// Those that show the cache of report `index` of `sheet`, changed or not.
    Cache { sheet: usize, index: usize },
    /// All.
    All,
}

/// The reports `cmd` renders again; `None`: it is no command of a report.
pub(super) fn renewed(cmd: &SheetCommand) -> Option<Renewed> {
    use SheetCommand as C;
    Some(match cmd {
        C::PivotRefreshAll { .. } => Renewed::All,
        C::PivotRefresh { sheet, index, .. } | C::PivotChangeSource { sheet, index, .. } => {
            Renewed::Cache {
                sheet: *sheet,
                index: *index,
            }
        }
        C::PivotCreate { .. }
        | C::PivotUpdate { .. }
        | C::PivotGroup { .. }
        | C::PivotGroupItems { .. }
        | C::PivotCalcField { .. }
        | C::PivotCalcItem { .. }
        | C::PivotMove { .. }
        | C::PivotShowPages { .. }
        | C::PivotDrill { .. }
        | C::PivotFieldItems { .. }
        | C::SlicerSelect { .. }
        | C::SlicerConnect { .. }
        | C::TimelineSelect { .. }
        | C::TimelineConnect { .. } => Renewed::Changed,
        _ => return None,
    })
}

/// The reports of a workbook with the names of their sheets.
fn reports(wb: &Workbook) -> Vec<(String, PivotTable)> {
    (wb.sheets.iter())
        .flat_map(|ws| ws.pivots.iter().map(|p| (ws.name.clone(), p.clone())))
        .collect()
}

/// Cells of `ws` with a field button beside their text.
pub(super) fn field_buttons(ws: &Worksheet) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for p in &ws.pivots {
        if !p.options.show_headers {
            continue;
        }
        let at = p.location.first;
        let one = p.layout == PivotLayout::Compact;
        let count = |fields: usize| if one { fields.min(1) } else { fields };
        if p.first_data_row > 0 {
            let row = at.row + p.first_data_row - 1;
            out.extend(
                (0u32..)
                    .take(count(p.rows.len()))
                    .map(|k| (row, at.col + k)),
            );
        }
        if p.first_header_row > 0 {
            let row = at.row + p.first_header_row - 1;
            let from = at.col + p.first_data_col;
            out.extend((0u32..).take(count(p.cols.len())).map(|k| (row, from + k)));
        }
    }
    out
}

/// Room the field buttons take in the columns of `ws`.
pub(super) fn button_room(ws: &Worksheet) -> std::collections::HashMap<(u32, u32), f64> {
    (field_buttons(ws).into_iter())
        .map(|at| (at, FIELD_BUTTON))
        .collect()
}

/// An object that stands over cells but does not size with them has to be put in its place
/// again when columns change.
fn stands_over(ws: &Worksheet) -> bool {
    ws.shape_groups
        .iter()
        .any(|g| g.ext.is_none() && g.placement != ControlPlacement::MoveAndSize)
}

impl SheetEngine {
    /// Runs `f`, a command of reports, and fits the columns of those it rendered again; both are
    /// one undo step.
    pub(super) fn fitting_reports(
        &mut self,
        which: Renewed,
        f: impl FnOnce(&mut Self) -> Result<Value>,
    ) -> Result<Value> {
        let before = reports(self.wb()?);
        let depth = self.undo.len();
        let out = f(self)?;
        if self.undo.len() == depth {
            return Ok(out);
        }
        let made = self.undo.len();
        if self.geometry.len() != self.wb()?.sheets.len() {
            // Sheets came with the reports.
            self.invalidate(None);
        }
        let wb = self.wb()?;
        let cache = match which {
            Renewed::Cache { sheet, index } => (wb.sheets.get(sheet))
                .and_then(|s| s.pivots.get(index))
                .map(|p| p.cache_id),
            _ => None,
        };
        let fit: Vec<(usize, CellRange)> = (wb.sheets.iter().enumerate())
            .flat_map(|(s, ws)| ws.pivots.iter().map(move |p| (s, &ws.name, p)))
            // A report without fields shows nothing yet.
            .filter(|(_, _, p)| {
                p.options.autofit
                    && !(p.rows.is_empty()
                        && p.cols.is_empty()
                        && p.values.is_empty()
                        && p.filters.is_empty())
            })
            .filter(|(_, name, p)| match which {
                Renewed::All => true,
                Renewed::Cache { .. } if Some(p.cache_id) == cache => true,
                _ => !before.iter().any(|(n, was)| n == *name && was == *p),
            })
            .map(|(s, _, p)| (s, bo_sheet::pivot::occupied(p)))
            .collect();
        for (sheet, area) in fit {
            self.fit_report(sheet, area)?;
        }
        // Such a step restores everything but cells as it was, the columns and what stands over
        // them included: it needs no step of theirs beside it.
        let whole = matches!(
            self.undo.get(depth),
            Some(UndoEntry::Light(_) | UndoEntry::Workbook(_))
        );
        if whole && made == depth + 1 {
            self.undo.truncate(made);
        } else {
            self.merge_history_since(depth);
        }
        Ok(out)
    }

    fn fit_report(&mut self, sheet: usize, area: CellRange) -> Result<()> {
        let (first, last) = (area.first.col, area.last.col);
        let widths = self.fitted_widths(sheet, first, last, (area.first.row, area.last.row))?;
        let geom = self.geometry(sheet)?;
        let metrics = geom.metrics;
        // A hidden column stays hidden.
        let sizes: Vec<(u32, f64)> = (widths.into_iter())
            .filter(|(c, w)| {
                let now = geom.col_width(*c);
                now > 0.0 && (now - w).abs() > 0.01
            })
            .collect();
        if sizes.is_empty() {
            return Ok(());
        }
        let set = |ws: &mut Worksheet| {
            for (c, w) in &sizes {
                bo_sheet::rowcol::set_best_width(ws, &metrics, *c, *w);
            }
        };
        let ws = self.sheet(sheet)?;
        if stands_over(ws) {
            return self.edit(sheet, super::cmd::Recalc::No, |wb, _| {
                bo_sheet::shapes::keeping_sizes(&mut wb.sheets[sheet], metrics, set);
                Ok(())
            });
        }
        let cols = ws.cols.clone();
        if let Some(ws) = (self.wb.as_deref_mut()).and_then(|wb| wb.sheets.get_mut(sheet)) {
            set(ws);
        }
        self.invalidate(Some(sheet));
        self.push_undo(UndoEntry::Cols { sheet, cols });
        Ok(())
    }
}
