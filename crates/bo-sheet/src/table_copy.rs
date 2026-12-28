//! Tables on copied cells: a table copied whole is a table where it is pasted, too (measured
//! on the reference; ECMA-376 Part 1, §18.5.1.2 `table`). Part of one is cells only.

use bo_formula::{format, parse, same_name, Expr};
use bo_model::sheet::{CellRange, CellRef, Table, Workbook};

use crate::calc::FormulaAdjuster;
use crate::merged::{overlaps, shifted, within};
use crate::table::{name_taken, sync_filter, valid_table_name};

/// `text` with the tables called by the first name of a pair in `names` called by the second.
#[must_use]
pub fn renamed(text: &str, names: &[(String, String)]) -> Option<String> {
    let expr = parse(text).ok()?;
    let new = |n: &str| {
        let pair = names.iter().find(|(old, _)| same_name(old, n))?;
        Some(pair.1.clone())
    };
    let out = expr.map(&mut |e| match e {
        Expr::Structured(mut s) => {
            if let Some(n) = s.table.as_deref().and_then(new) {
                s.table = Some(n);
            }
            Expr::Structured(s)
        }
        Expr::Name { sheet: None, name } => {
            let name = new(&name).unwrap_or(name);
            Expr::Name { sheet: None, name }
        }
        e => e,
    });
    (out != expr).then(|| format(&out))
}

/// A free name for a copy of table `name` with the number `id`.
#[must_use]
pub fn free_name(wb: &Workbook, name: &str, id: u32) -> String {
    let mut n = id;
    loop {
        let short = format!("{name}{n}");
        // `Tq3` is a cell.
        let next = if valid_table_name(&short) {
            short
        } else {
            format!("{name}_{n}")
        };
        if !name_taken(wb, &next, None) {
            return next;
        }
        n += 1;
    }
}

/// A table without what belongs to its file: identifiers, the query behind it, the state of
/// its filter.
#[must_use]
pub fn plain(t: &Table) -> Table {
    let mut t = t.clone();
    t.attrs.clear();
    t.unknown.clear();
    t.rels.clear();
    if t.auto_filter.is_some() {
        t.auto_filter = Some("<autoFilter ref=\"\"/>".into());
    }
    for c in &mut t.columns {
        c.attrs.clear();
        c.unknown.clear();
    }
    sync_filter(&mut t);
    t
}

/// The tables of the cells `from` of sheet `from_sheet`, which were pasted at `to` of
/// `to_sheet`: new tables there, and the formulas of the pasted cells read these. With `keep`
/// they leave their sheet and keep their names. Not where a table is already.
pub fn copy_tables(
    wb: &mut Workbook,
    (from_sheet, from): (usize, CellRange),
    (to_sheet, to): (usize, CellRef),
    keep: bool,
    adj: &dyn FormulaAdjuster,
) {
    let rows = i64::from(to.row) - i64::from(from.first.row);
    let cols = i64::from(to.col) - i64::from(from.first.col);
    let (Some(ws), Some(target)) = (wb.sheets.get(from_sheet), shifted(&from, rows, cols)) else {
        return;
    };
    let tables: Vec<Table> = (ws.tables.iter())
        .filter(|t| within(&t.range, &from))
        .map(plain)
        .collect();
    if keep {
        wb.sheets[from_sheet].tables.clear();
    }
    let mut names = Vec::new();
    for mut t in tables {
        let Some(range) = shifted(&t.range, rows, cols) else {
            continue;
        };
        let there = |s: &Table| overlaps(&s.range, &range);
        if (wb.sheets.get(to_sheet)).is_none_or(|ws| ws.tables.iter().any(there)) {
            continue;
        }
        let ids = wb.sheets.iter().flat_map(|s| &s.tables).map(|t| t.id);
        t.id = ids.max().unwrap_or(0) + 1;
        t.range = range;
        sync_filter(&mut t);
        for c in &mut t.columns {
            let texts = [&mut c.calculated_formula, &mut c.totals_row_formula];
            for f in texts.into_iter().flatten() {
                if let Some(new) = adj.translate(f, rows, cols) {
                    *f = new;
                }
            }
        }
        if !keep {
            let name = free_name(wb, &t.display_name, t.id);
            names.push((t.display_name.clone(), name.clone()));
            t.name.clone_from(&name);
            t.display_name = name;
        }
        wb.sheets[to_sheet].tables.push(t);
    }
    if names.is_empty() {
        return;
    }
    let ws = &mut wb.sheets[to_sheet];
    let rows = (target.first.row, 0)..=(target.last.row, u32::MAX);
    for (&(_, c), cell) in ws.cells.range_mut(rows) {
        if (target.first.col..=target.last.col).contains(&c) {
            if let Some(f) = &mut cell.formula {
                if let Some(new) = renamed(&f.text, &names) {
                    f.text = new;
                }
            }
        }
    }
    for t in &mut ws.tables {
        if names.iter().any(|(_, n)| *n == t.name) {
            for c in &mut t.columns {
                let texts = [&mut c.calculated_formula, &mut c.totals_row_formula];
                for f in texts.into_iter().flatten() {
                    if let Some(new) = renamed(f, &names) {
                        *f = new;
                    }
                }
            }
        }
    }
}
