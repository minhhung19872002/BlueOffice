//! Formulas that stand for one cell of a range (implicit intersection, §18.17.2.4). In a file
//! an ordinary formula works that way without saying so, and one that works on whole ranges is
//! an array formula ([MS-XLSX] 2.2.3 dynamic arrays); in the model the first has the operator
//! `@` where it takes one cell, and the second is an ordinary formula.

use bo_formula::{Ranges, Saved};
use bo_model::sheet::{CellRange, CellRef, Formula, FormulaKind, Table, Workbook};
use std::collections::BTreeMap;

/// The names of `wb`, tables included, for [`Ranges`].
#[must_use]
pub fn ranges(wb: &Workbook) -> Ranges {
    let tables = wb.sheets.iter().flat_map(|s| &s.tables);
    // A table named alone stands for all its rows.
    let tables = tables.map(|t| (t.name.as_str(), "A1:A2"));
    let names = wb.defined_names.iter();
    Ranges::new(
        names
            .map(|n| (n.name.as_str(), n.formula.as_str()))
            .chain(tables),
    )
}

/// Whether `f` is an ordinary formula, the first of a shared one included.
fn ordinary(f: &Formula) -> bool {
    !f.text.is_empty() && matches!(f.kind, FormulaKind::Normal | FormulaKind::Shared { .. })
}

/// After reading a file: `@` where its formulas mean one cell of a range.
pub fn mark(wb: &mut Workbook) {
    if written_with_whole_ranges(wb) {
        return;
    }
    let ranges = ranges(wb);
    for ws in &mut wb.sheets {
        let cells = ws.cells.values_mut().filter_map(|c| c.formula.as_mut());
        for f in cells.filter(|f| ordinary(f)) {
            if let Some(text) = ranges.shown(&f.text) {
                f.text = text;
            }
        }
        for c in ws.tables.iter_mut().flat_map(|t| &mut t.columns) {
            for f in [&mut c.calculated_formula, &mut c.totals_row_formula] {
                if let Some(text) = f.as_deref().and_then(|f| ranges.shown(f)) {
                    *f = Some(text);
                }
            }
        }
    }
}

/// Files of BlueSheet from before it told the two apart (§22.2.2.2 `Application`, §22.2.2.3
/// `AppVersion`, whose last part is the version of the results) have ordinary formulas that
/// work on whole ranges: they keep what they show.
fn written_with_whole_ranges(wb: &Workbook) -> bool {
    const FIRST: u32 = 3;
    let rel = (wb.opaque.package_rels.iter())
        .find(|r| r.rel_type.ends_with("/extended-properties") && !r.external);
    let part = rel.and_then(|rel| {
        (wb.opaque.parts.iter()).find(|p| p.name.eq_ignore_ascii_case(&rel.target))
    });
    let Some(part) = part else { return false };
    let xml = String::from_utf8_lossy(&part.data);
    let text = |name: &str| {
        let rest = xml.split_once(&format!("<{name}>"))?.1;
        Some(rest.split_once('<')?.0.trim())
    };
    text("Application") == Some("BlueSheet")
        && text("AppVersion")
            .and_then(|v| v.split_once('.')?.1.parse::<u32>().ok())
            .is_none_or(|v| v < FIRST)
}

/// The formulas of `wb` that are saved otherwise than they are shown, by sheet and cell.
pub(crate) fn changed(wb: &Workbook, ranges: &Ranges) -> BTreeMap<(usize, u32, u32), Saved> {
    let mut out = BTreeMap::new();
    for (si, ws) in wb.sheets.iter().enumerate() {
        for (&(r, c), cell) in &ws.cells {
            let Some(f) = cell.formula.as_ref().filter(|f| ordinary(f)) else {
                continue;
            };
            match ranges.saved(&f.text) {
                Saved::Same => {}
                // A group of formulas stays one: its cells have no place for `ref` of their own.
                Saved::Spilling if f.kind != FormulaKind::Normal => {}
                s => {
                    out.insert((si, r, c), s);
                }
            }
        }
    }
    out
}

/// Makes `f` of the cell `at` the formula that is saved.
pub(crate) fn apply(f: &mut Formula, at: (u32, u32), saved: &Saved) {
    match saved {
        Saved::Same => {}
        Saved::Plain(text) => f.text.clone_from(text),
        Saved::Spilling => {
            let at = CellRef::new(at.0, at.1);
            let range = CellRange {
                first: at,
                last: at,
            };
            f.dynamic = true;
            f.kind = FormulaKind::Array {
                range: range.to_string().into(),
            };
        }
    }
}

/// `t` with the formulas of its columns as they are saved (§18.5.1.1, §18.5.1.6).
pub(crate) fn table(t: &Table, ranges: &Ranges) -> Option<Table> {
    let mut copy = None;
    for (i, c) in t.columns.iter().enumerate() {
        for (total, f) in [&c.calculated_formula, &c.totals_row_formula]
            .into_iter()
            .enumerate()
        {
            if let Some(Saved::Plain(text)) = f.as_deref().map(|f| ranges.saved(f)) {
                let c = &mut copy.get_or_insert_with(|| t.clone()).columns[i];
                let f = match total {
                    0 => &mut c.calculated_formula,
                    _ => &mut c.totals_row_formula,
                };
                *f = Some(text);
            }
        }
    }
    copy
}

/// The formula `f` of the cell `at` as it is saved.
#[must_use]
pub fn saved(f: &Formula, at: (u32, u32), ranges: &Ranges) -> Formula {
    let mut f = f.clone();
    if ordinary(&f) {
        let how = ranges.saved(&f.text);
        apply(&mut f, at, &how);
    }
    f
}
