//! One person's own view of a sheet (SHEET-VIEW-001): while it is on, the rows that are filtered
//! or hidden here are so for this person only. The others, and the file, keep the filters and
//! rows of the shared sheet, which wait in [`OwnView`] and are changed with it by inserted and
//! deleted rows.
//!
//! The parts trade places ([`swap`]) whenever the shared sheet is needed: to send local changes,
//! to take those of others, and to save. Sorting has no own form: it moves the cells.

use bo_model::sheet::{OwnView, RowInfo, Workbook, Worksheet};

/// Turns the own view of `ws` on (it starts as the shared sheet looks) or off (the shared filters
/// and rows are back). `false`: it was so already.
pub fn set(ws: &mut Worksheet, on: bool) -> bool {
    if ws.own_view.is_some() == on {
        return false;
    }
    if on {
        ws.own_view = Some(Box::new(taken(ws)));
    } else {
        swap(ws);
        ws.own_view = None;
    }
    true
}

/// The filters and hidden rows `ws` shows now.
fn taken(ws: &Worksheet) -> OwnView {
    OwnView {
        auto_filter: ws.auto_filter.clone(),
        tables: (ws.tables.iter())
            .map(|t| (t.id, t.auto_filter.clone()))
            .collect(),
        rows: (ws.rows.iter())
            .filter(|(_, i)| i.hidden || i.collapsed)
            .map(|(r, i)| (*r, (i.hidden, i.collapsed)))
            .collect(),
    }
}

/// Shows the filters and rows kept in the own view and keeps those shown until now: called
/// twice, everything is as before. Sheets without an own view are left alone.
pub fn swap(ws: &mut Worksheet) {
    let Some(kept) = ws.own_view.take() else {
        return;
    };
    let shown = taken(ws);
    for r in shown.rows.keys() {
        if let Some(info) = ws.rows.get_mut(r) {
            (info.hidden, info.collapsed) = (false, false);
            if *info == RowInfo::default() {
                ws.rows.remove(r);
            }
        }
    }
    for (r, (hidden, collapsed)) in &kept.rows {
        let info = ws.rows.entry(*r).or_default();
        (info.hidden, info.collapsed) = (*hidden, *collapsed);
    }
    ws.auto_filter = kept.auto_filter;
    for t in &mut ws.tables {
        // A table that came since has only the filter it shows.
        if let Some((_, f)) = kept.tables.iter().find(|(id, _)| *id == t.id) {
            t.auto_filter.clone_from(f);
        }
    }
    ws.own_view = Some(Box::new(shown));
}

/// [`swap`] on every sheet.
pub fn swap_all(wb: &mut Workbook) {
    wb.sheets.iter_mut().for_each(swap);
}

/// Whether any sheet shows an own view.
#[must_use]
pub fn any(wb: &Workbook) -> bool {
    wb.sheets.iter().any(|s| s.own_view.is_some())
}
