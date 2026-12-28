//! Table commands of BlueSheet (SHEET-TABLE-001, ECMA-376 Part 1, §18.5): list the tables of a
//! sheet, change name / header and totals rows / style options, totals functions, resize,
//! convert to range, and the automatic behaviour after typing ([`SheetEngine::tables_after_input`]):
//! header cells rename their column, values typed next to a table expand it, a formula typed into
//! an empty column becomes a calculated column. Each change is one undo step; the expansion and
//! the calculated-column fill are steps of their own after the typing, so undo takes them back
//! first.

use super::cmd::{Recalc, Rng};
use super::{SheetEngine, UndoEntry};
use crate::{EngineError, Result};
use bo_model::sheet::{CellValue, Table, Workbook};
use bo_sheet::table::{self as tb, TableStylePatch};
use serde_json::{json, Value};

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// Automatic table behaviour after typing (on by default).
#[derive(Debug, Clone, Copy)]
pub(crate) struct TableAuto {
    /// Values typed next to a table expand it.
    pub expand: bool,
    /// A formula typed into an empty table column fills the column.
    pub calc: bool,
    /// What the last input did automatically: `expand` / `calc`, with a sequence number.
    pub last: Option<(&'static str, u64)>,
    seq: u64,
}

impl Default for TableAuto {
    fn default() -> Self {
        TableAuto {
            expand: true,
            calc: true,
            last: None,
            seq: 0,
        }
    }
}

/// Changes of one table (`tableUpdate`).
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TableUpdate {
    /// New name (`table/@name`, `@displayName`).
    #[serde(default)]
    pub name: Option<String>,
    /// Show the header row.
    #[serde(default)]
    pub header_row: Option<bool>,
    /// Show the totals row.
    #[serde(default)]
    pub totals_row: Option<bool>,
    /// Label written in the first column when the totals row is first shown.
    #[serde(default)]
    pub totals_label: Option<String>,
    /// Alternative text: title.
    #[serde(default)]
    pub alt_title: Option<String>,
    /// Alternative text: description.
    #[serde(default)]
    pub alt_text: Option<String>,
    /// Style name and options.
    #[serde(flatten)]
    pub style: TableStylePatch,
}

fn table_json(index: usize, t: &Table) -> Value {
    let s = t.style.clone().unwrap_or_default();
    let (alt_title, alt_text) = bo_xlsx::table_alt::table_alt_text(t);
    json!({
        "index": index,
        "id": t.id,
        "name": t.name,
        "range": Rng::of(t.range),
        "headerRow": tb::has_header(t),
        "totalsRow": tb::has_totals(t),
        "filterButton": t.auto_filter.is_some(),
        "style": s.name,
        "altTitle": alt_title,
        "altText": alt_text,
        "bandedRows": s.show_row_stripes,
        "bandedColumns": s.show_column_stripes,
        "firstColumn": s.show_first_column,
        "lastColumn": s.show_last_column,
        "columns": t.columns.iter().map(|c| json!({
            "name": c.name,
            "totalsFunction": c.totals_row_function.as_deref().unwrap_or("none"),
            "totalsFormula": c.totals_row_formula,
            "totalsLabel": c.totals_row_label,
            "calculated": c.calculated_formula,
        })).collect::<Vec<_>>(),
    })
}

/// [`tb::sync_headers`], and the queries follow the new column names.
fn sync_headers(
    wb: &mut Workbook,
    sheet: usize,
    cells: &[(u32, u32)],
    locale: &bo_sheet::numfmt::Locale,
) -> bool {
    let names = |wb: &Workbook| -> Vec<(String, Vec<String>)> {
        (wb.sheets[sheet].tables.iter())
            .map(|t| {
                let columns = t.columns.iter().map(|c| c.name.clone()).collect();
                (t.name.clone(), columns)
            })
            .collect()
    };
    let before = names(wb);
    if !tb::sync_headers(wb, sheet, cells, locale) {
        return false;
    }
    for ((table, old), (_, new)) in before.iter().zip(names(wb)) {
        for (o, n) in old.iter().zip(&new).filter(|(o, n)| o != n) {
            super::query_cmd::follow_column_name(wb, table, o, n);
        }
    }
    true
}

/// Header cells an edit wrote (fill, paste, replace, clear) become unique texts and name their
/// columns, as typed ones do: a file whose header cells differ from the names of the columns
/// (§18.5.1.3 `tableColumn`) is refused. Returns whether anything changed.
pub(super) fn settle_headers(
    before: &Workbook,
    wb: &mut Workbook,
    locale: &bo_sheet::numfmt::Locale,
) -> bool {
    let mut changed = false;
    for s in 0..wb.sheets.len() {
        let ws = &wb.sheets[s];
        let was = before.sheets.get(s);
        let mut cells = Vec::new();
        for t in ws.tables.iter().filter(|t| tb::has_header(t)) {
            for (c, col) in (t.range.first.col..=t.range.last.col).zip(&t.columns) {
                let at = (t.range.first.row, c);
                let now = ws.cells.get(&at);
                let named = now.is_some_and(|x| {
                    x.formula.is_none() && matches!(&x.value, CellValue::Text(v) if *v == col.name)
                });
                if !named && now != was.and_then(|w| w.cells.get(&at)) {
                    cells.push(at);
                }
            }
        }
        changed |= !cells.is_empty() && sync_headers(wb, s, &cells, locale);
    }
    changed
}

impl SheetEngine {
    /// The tables of `sheet` and the automatic-behaviour options.
    pub(super) fn table_list(&self, sheet: usize) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        let queries = super::query_cmd::read_defs(self.wb()?);
        let list: Vec<Value> = ws
            .tables
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let mut v = table_json(i, t);
                // The query (Get & Transform) that fills it.
                let of = |q: &&bo_query::Query| {
                    (q.load.as_ref()).is_some_and(|l| l.table.eq_ignore_ascii_case(&t.name))
                };
                if let Some(q) = queries.iter().find(of) {
                    v["query"] = json!(q.name);
                }
                v
            })
            .collect();
        Ok(json!({
            "tables": list,
            "autoExpand": self.table_auto.expand,
            "autoCalc": self.table_auto.calc,
            "lastAuto": self.table_auto.last.map(|(k, seq)| json!({ "kind": k, "seq": seq })),
        }))
    }

    /// The table style gallery.
    pub(super) fn table_styles() -> Value {
        json!(bo_sheet::table_style::gallery())
    }

    /// Applies `u` to table `table` of `sheet` (one undo step).
    pub(super) fn table_update(
        &mut self,
        sheet: usize,
        table: usize,
        u: &TableUpdate,
    ) -> Result<Value> {
        self.table_exists(sheet, table)?;
        let total = if self.locale.vietnamese_names() {
            "Tổng"
        } else {
            "Total"
        };
        self.edit(sheet, Recalc::All, |wb, _| {
            if let Some(n) = &u.name {
                let old = wb.sheets[sheet].tables[table].name.clone();
                tb::rename_table(wb, sheet, table, n).map_err(bad)?;
                super::query_cmd::follow_table_name(wb, &old, n.trim());
                bo_sheet::datamodel::rename::rename_table(wb, &old, n.trim());
            }
            if let Some(h) = u.header_row {
                tb::set_header_row(wb, sheet, table, h).map_err(bad)?;
            }
            if let Some(t) = u.totals_row {
                let label = u.totals_label.as_deref().unwrap_or(total);
                tb::set_totals_row(wb, sheet, table, t, label).map_err(bad)?;
            }
            tb::set_style(wb, sheet, table, &u.style).map_err(bad)?;
            if u.alt_title.is_some() || u.alt_text.is_some() {
                let t = &mut wb.sheets[sheet].tables[table];
                let now = bo_xlsx::table_alt::table_alt_text(t);
                let title = u.alt_title.as_deref().unwrap_or(&now.0);
                let text = u.alt_text.as_deref().unwrap_or(&now.1);
                bo_xlsx::table_alt::set_table_alt_text(t, title.trim(), text.trim());
            }
            Ok(json!({ "ok": true }))
        })
    }

    /// Sets the totals function of column `column` (one undo step).
    pub(super) fn table_total(
        &mut self,
        sheet: usize,
        table: usize,
        column: usize,
        function: &str,
        formula: Option<&str>,
    ) -> Result<Value> {
        self.table_exists(sheet, table)?;
        self.edit(sheet, Recalc::All, |wb, _| {
            tb::set_total_function(wb, sheet, table, column, function, formula).map_err(bad)?;
            Ok(json!({ "ok": true }))
        })
    }

    /// Resizes table `table` to `range` (one undo step).
    pub(super) fn table_resize(&mut self, sheet: usize, table: usize, range: Rng) -> Result<Value> {
        self.table_exists(sheet, table)?;
        let locale = self.locale;
        self.edit(sheet, Recalc::All, |wb, _| {
            tb::resize_table(wb, sheet, table, range.range(), &locale).map_err(bad)?;
            Ok(json!({ "ok": true }))
        })
    }

    /// Converts table `table` to a plain range (one undo step).
    pub(super) fn table_convert(&mut self, sheet: usize, table: usize) -> Result<Value> {
        self.table_exists(sheet, table)?;
        self.edit(sheet, Recalc::All, |wb, _| {
            tb::convert_to_range(wb, sheet, table).map_err(bad)?;
            Ok(json!({ "ok": true }))
        })
    }

    /// Sets the automatic-behaviour options; returns them.
    pub(super) fn table_options(&mut self, expand: Option<bool>, calc: Option<bool>) -> Value {
        if let Some(e) = expand {
            self.table_auto.expand = e;
        }
        if let Some(c) = calc {
            self.table_auto.calc = c;
        }
        json!({ "autoExpand": self.table_auto.expand, "autoCalc": self.table_auto.calc })
    }

    fn table_exists(&self, sheet: usize, table: usize) -> Result<()> {
        if self.sheet(sheet)?.tables.get(table).is_none() {
            return Err(bad("no such table"));
        }
        Ok(())
    }

    /// Table behaviour after the input of `cells` (whose undo entry is the last one): in-table
    /// references get the table name, header cells rename their column (in the same undo
    /// step), then the table expansion and the calculated-column fill, each one undo step.
    pub(super) fn tables_after_input(&mut self, sheet: usize, cells: &[(u32, u32)]) {
        self.table_auto.last = None;
        let locale = self.locale;
        // No table on the sheet: nothing to do (and no mutable access, which would drop
        // the workbook's array index).
        if self
            .wb
            .as_deref()
            .and_then(|wb| wb.sheets.get(sheet))
            .is_none_or(|ws| ws.tables.is_empty())
        {
            return;
        }
        let Some(wb) = self.wb.as_deref_mut() else {
            return;
        };
        let Some(ws) = wb.sheets.get(sheet) else {
            return;
        };
        if ws.tables.is_empty() {
            return;
        }
        tb::qualify(wb, sheet, cells);
        // Header cells: rename the columns as part of the input's undo step.
        let ws = &wb.sheets[sheet];
        let in_header = cells.iter().any(|&(r, c)| {
            tb::table_at(ws, r, c).is_some_and(|ti| {
                let t = &ws.tables[ti];
                tb::has_header(t) && r == t.range.first.row
            })
        });
        let mut renamed = false;
        // Typed headers: formulas and the data model follow, then the queries.
        let sync = |wb: &mut Workbook| sync_headers(wb, sheet, cells, &locale);
        if in_header {
            match self.undo.last() {
                // A whole-workbook step (paste) already holds the state before: rename in place.
                Some(UndoEntry::Workbook(_)) => {
                    if sync(wb) {
                        self.live.rebuild(wb);
                        renamed = true;
                    }
                }
                Some(UndoEntry::Cells {
                    sheet: s,
                    cells: old,
                }) if *s == sheet => {
                    let mut before = wb.clone();
                    let bws = &mut before.sheets[sheet];
                    for (r, c, cell) in old {
                        match cell {
                            Some(cell) => {
                                bws.cells.insert((*r, *c), cell.clone());
                            }
                            None => {
                                bws.cells.remove(&(*r, *c));
                            }
                        }
                    }
                    if sync(wb) {
                        self.undo.pop();
                        self.undo.push(UndoEntry::Workbook(Box::new(before)));
                        self.live.rebuild(wb);
                        renamed = true;
                    }
                }
                _ => {}
            }
        }
        if renamed {
            self.invalidate(Some(sheet));
        }
        let Some(wb) = self.wb.as_deref() else { return };
        if self.table_auto.expand {
            if let Some((ti, range)) = tb::expansion_for(wb, sheet, cells) {
                let done = self.edit(sheet, Recalc::All, |wb, _| {
                    tb::resize_table(wb, sheet, ti, range, &locale).map_err(bad)
                });
                if done.is_ok() {
                    self.note_auto("expand");
                }
            }
        }
        let Some(wb) = self.wb.as_deref() else { return };
        if self.table_auto.calc && cells.len() == 1 {
            if let Some((ti, k, base)) = tb::calculated_for(wb, sheet, cells[0]) {
                let done = self.edit(sheet, Recalc::All, |wb, _| {
                    tb::set_calculated(wb, sheet, ti, k, &base);
                    Ok(())
                });
                if done.is_ok() {
                    self.note_auto("calc");
                }
            }
        }
    }

    fn note_auto(&mut self, kind: &'static str) {
        self.table_auto.seq += 1;
        self.table_auto.last = Some((kind, self.table_auto.seq));
    }
}

#[cfg(test)]
#[path = "table_cmd_tests.rs"]
mod tests;
