//! What-if analysis: Goal Seek and data tables.
//!
//! Goal Seek changes one input cell (a constant) until a formula cell reaches a goal. The
//! search works on the formula engine's copy of the workbook and recalculates incrementally;
//! the caller applies the found input as an ordinary edit. Steps: secant steps from the current
//! input, falling back to bisection once the goal is bracketed, and widening the search while
//! it is not; stop when the result is within `tolerance` of the goal or after `max_iterations`.

use bo_formula::Value;
use bo_model::sheet::{CellRange, CellRef, Formula, FormulaKind, Workbook, Worksheet};
use serde::Serialize;

use crate::formula::{load, set_engine_formula, to_cell_value, write_back};

/// Outcome of a Goal Seek.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalSeek {
    /// Whether a solution within the tolerance was found.
    pub found: bool,
    /// The input value tried last (the solution when `found`).
    pub input: f64,
    /// The formula's value for that input.
    pub result: f64,
    /// Number of evaluations.
    pub iterations: u32,
}

/// Why a Goal Seek could not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoalSeekError {
    /// The target cell holds no formula.
    TargetNotFormula,
    /// The changing cell holds a formula (it must be a constant).
    ChangingIsFormula,
}

/// Search for the value of `changing` that makes `target` equal `goal`.
///
/// # Errors
/// The target must be a formula and the changing cell a constant.
pub fn goal_seek(
    wb: &Workbook,
    sheet: usize,
    target: (u32, u32),
    goal: f64,
    changing: (u32, u32),
    max_iterations: u32,
    tolerance: f64,
) -> Result<GoalSeek, GoalSeekError> {
    let ws = &wb.sheets[sheet];
    if ws.cells.get(&target).is_none_or(|c| c.formula.is_none()) {
        return Err(GoalSeekError::TargetNotFormula);
    }
    let start_cell = ws.cells.get(&changing);
    if start_cell.is_some_and(|c| c.formula.is_some()) {
        return Err(GoalSeekError::ChangingIsFormula);
    }
    let start = match start_cell.map(|c| &c.value) {
        Some(bo_model::sheet::CellValue::Number(n)) => *n,
        _ => 0.0,
    };
    let mut fw = load(wb, None);
    fw.recalculate_all();
    let mut iterations = 0;
    // f(x) = target(x) − goal, NaN when the formula gives an error or no number.
    let mut eval = |x: f64| -> f64 {
        iterations += 1;
        fw.set_value(sheet, changing.0, changing.1, Value::Number(x));
        fw.recalculate();
        match fw.value(sheet, target.0, target.1) {
            Value::Number(v) => v - goal,
            Value::Bool(b) => f64::from(u8::from(b)) - goal,
            _ => f64::NAN,
        }
    };
    let mut x0 = start;
    let mut f0 = eval(x0);
    let done = |f: f64| f.is_finite() && f.abs() <= tolerance;
    let finish = |x: f64, f: f64, found: bool, it: u32| GoalSeek {
        found,
        // 15 significant digits, as a cell shows a number (3.9999999999999996 → 4).
        input: format!("{x:.14e}").parse().unwrap_or(x),
        result: f + goal,
        iterations: it,
    };
    if done(f0) {
        return Ok(finish(x0, f0, true, 1));
    }
    let mut step = if x0 == 0.0 { 1.0 } else { x0.abs() * 0.01 };
    let mut x1 = x0 + step;
    let mut f1 = eval(x1);
    // A bracket [a, b] with f(a), f(b) of opposite signs, once known.
    let mut bracket: Option<(f64, f64, f64, f64)> = None;
    let max = max_iterations.max(2);
    let mut count = 2;
    while count < max {
        if done(f1) {
            return Ok(finish(x1, f1, true, count));
        }
        if f0.is_finite() && f1.is_finite() && f0.signum() != f1.signum() {
            bracket = Some(if x0 < x1 {
                (x0, f0, x1, f1)
            } else {
                (x1, f1, x0, f0)
            });
        }
        let next = if let Some((a, fa, b, fb)) = bracket {
            // Secant inside the bracket, else bisection.
            let s = b - fb * (b - a) / (fb - fa);
            if s.is_finite() && s > a && s < b {
                s
            } else {
                f64::midpoint(a, b)
            }
        } else if f0.is_finite() && f1.is_finite() && f1 != f0 {
            let s = x1 - f1 * (x1 - x0) / (f1 - f0);
            // Limit wild jumps; keep widening while no bracket is known.
            let limit = (x1 - x0).abs().max(step) * 100.0;
            if s.is_finite() {
                x1 + (s - x1).clamp(-limit, limit)
            } else {
                x1 + step
            }
        } else {
            step *= 2.0;
            x1 + if f1.is_finite() { step } else { -step }
        };
        let fnext = eval(next);
        count += 1;
        if let Some((a, fa, b, fb)) = bracket {
            bracket = Some(if fnext.is_finite() && fnext.signum() == fa.signum() {
                (next, fnext, b, fb)
            } else {
                (a, fa, next, fnext)
            });
        }
        x0 = x1;
        f0 = f1;
        x1 = next;
        f1 = fnext;
    }
    let _ = (x0, f0);
    Ok(finish(x1, f1, done(f1), count))
}

// ------------------------------------------------------------------ data tables

/// A data table ({=TABLE(r1, r2)}, ECMA-376 Part 1, §18.3.1.40 `f` with `t="dataTable"`):
/// the result cells, the input cells and the orientation.
#[derive(Debug, Clone, PartialEq)]
pub struct DataTable {
    /// The result cells (`ref`).
    pub range: CellRange,
    /// Two input cells (`dt2D`): `r1` takes the top row's values, `r2` the left column's.
    pub two_d: bool,
    /// One input cell fed from the top row (`dtr`); otherwise from the left column.
    pub row_input: bool,
    /// First input cell (`r1`).
    pub r1: CellRef,
    /// Second input cell (`r2`, two-variable tables).
    pub r2: Option<CellRef>,
}

fn attr<'a>(f: &'a Formula, name: &str) -> Option<&'a str> {
    f.attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn on(v: Option<&str>) -> bool {
    matches!(v, Some("1" | "true"))
}

impl DataTable {
    /// The data table a formula stands for.
    #[must_use]
    pub fn of(f: &Formula) -> Option<DataTable> {
        let FormulaKind::DataTable { range } = &f.kind else {
            return None;
        };
        Some(DataTable {
            range: CellRange::parse(range)?,
            two_d: on(attr(f, "dt2D")),
            row_input: on(attr(f, "dtr")),
            r1: CellRef::parse(&attr(f, "r1")?.replace('$', ""))?,
            r2: attr(f, "r2").and_then(|r| CellRef::parse(&r.replace('$', ""))),
        })
    }

    /// The formula a new data table is stored as (on the first result cell).
    #[must_use]
    pub fn formula(&self) -> Formula {
        let mut attrs = vec![
            (
                "dt2D".to_owned(),
                if self.two_d { "1" } else { "0" }.to_owned(),
            ),
            (
                "dtr".to_owned(),
                if self.row_input { "1" } else { "0" }.to_owned(),
            ),
            ("r1".to_owned(), self.r1.to_string()),
        ];
        if let Some(r2) = self.r2 {
            attrs.push(("r2".to_owned(), r2.to_string()));
        }
        Formula {
            text: String::new(),
            kind: FormulaKind::DataTable {
                range: self.range.to_string().into(),
            },
            calc_always: false,
            attrs: attrs.into(),
            dynamic: false,
        }
    }
}

/// The range and the input cells of the data tables of `ws` (§18.3.1.40 `f`: `ref`, `r1`, `r2`)
/// follow cells moved by `m`; a deleted input cell is marked (`del1`, `del2`).
pub(crate) fn move_data_tables(ws: &mut Worksheet, m: crate::band::Shift) {
    for f in ws.cells.values_mut().filter_map(|c| c.formula.as_mut()) {
        let FormulaKind::DataTable { range } = &mut f.kind else {
            continue;
        };
        if let Some(r) = CellRange::parse(range).and_then(|r| m.range(r)) {
            *range = r.to_string().into();
        }
        for (input, gone) in [("r1", "del1"), ("r2", "del2")] {
            let Some(at) = attr(f, input).and_then(|r| CellRef::parse(&r.replace('$', ""))) else {
                continue;
            };
            if let Some(new) = m.cell(at) {
                for (_, v) in f.attrs.iter_mut().filter(|(k, _)| k == input) {
                    *v = new.to_string();
                }
            } else {
                f.attrs.retain(|(k, _)| k != gone);
                f.attrs.push((gone.into(), "1".into()));
            }
        }
    }
}

/// An input cell of the data table `f` was deleted (§18.3.1.40 `del1`, `del2`).
fn input_deleted(f: &Formula) -> bool {
    on(attr(f, "del1")) || on(attr(f, "del2"))
}

/// Every data table of the workbook: (sheet, table, an input cell was deleted).
fn tables(wb: &Workbook) -> Vec<(usize, DataTable, bool)> {
    let mut out = Vec::new();
    for (si, ws) in wb.sheets.iter().enumerate() {
        for cell in ws.cells.values() {
            let Some(f) = &cell.formula else { continue };
            if let Some(t) = DataTable::of(f) {
                out.push((si, t, input_deleted(f)));
            }
        }
    }
    out
}

/// The workbook holds at least one data table (`{=TABLE(…)}`, §18.17.2.4).
pub fn has_data_tables(wb: &Workbook) -> bool {
    wb.sheets.iter().any(|ws| {
        ws.cells
            .values()
            .any(|c| c.formula.as_ref().and_then(DataTable::of).is_some())
    })
}

/// Most results of data tables calculated in a workbook: each one recalculates the formulas that
/// depend on the inputs. Larger tables keep the results saved in the file.
const MAX_RESULTS: u64 = 100_000;

/// Calculate the data tables: for each result cell the input cells take the values of its row
/// / column headers, the formula in the table's corner row or column is recalculated and its
/// value stored; the inputs are restored afterwards. Formulas that use the results are then
/// recalculated. Only what the table's formula reads is calculated for each result; the headers
/// are those of the sheet as it stands.
pub fn calculate_data_tables(fw: &mut bo_formula::Workbook, wb: &mut Workbook) {
    let list = tables(wb);
    if list.is_empty() {
        return;
    }
    let mut results: Vec<(usize, u32, u32, Value)> = Vec::new();
    let mut left_to_do = MAX_RESULTS;
    for (i, (si, t, deleted)) in list.iter().enumerate() {
        let si = *si;
        let (r0, c0) = (t.range.first.row, t.range.first.col);
        if r0 == 0 || c0 == 0 {
            continue;
        }
        let size = |a: u32, b: u32| u64::from(b.saturating_sub(a)) + 1;
        let n = size(r0, t.range.last.row).saturating_mul(size(c0, t.range.last.col));
        let Some(rest) = left_to_do.checked_sub(n) else {
            continue;
        };
        left_to_do = rest;
        if *deleted {
            let cells =
                (r0..=t.range.last.row).flat_map(|r| (c0..=t.range.last.col).map(move |c| (r, c)));
            results
                .extend(cells.map(|(r, c)| (si, r, c, Value::Error(bo_formula::ErrorKind::Ref))));
            continue;
        }
        let inputs: Vec<CellRef> = std::iter::once(t.r1).chain(t.r2).collect();
        let saved: Vec<Value> = inputs.iter().map(|c| fw.value(si, c.row, c.col)).collect();
        let (rows, cols) = (r0..=t.range.last.row, c0..=t.range.last.col);
        let tops: Vec<Value> = cols.clone().map(|c| fw.value(si, r0 - 1, c)).collect();
        let lefts: Vec<Value> = rows.clone().map(|r| fw.value(si, r, c0 - 1)).collect();
        let mut result = |row: u32, col: u32| {
            let top = tops[(col - c0) as usize].clone();
            let left = lefts[(row - r0) as usize].clone();
            let formula_cell = if t.two_d {
                fw.set_value(si, t.r1.row, t.r1.col, top);
                if let Some(r2) = t.r2 {
                    fw.set_value(si, r2.row, r2.col, left);
                }
                (r0 - 1, c0 - 1)
            } else if t.row_input {
                fw.set_value(si, t.r1.row, t.r1.col, top);
                (row, c0 - 1)
            } else {
                fw.set_value(si, t.r1.row, t.r1.col, left);
                (r0 - 1, col)
            };
            let v = fw.value_for(si, formula_cell.0, formula_cell.1);
            results.push((si, row, col, v));
        };
        // The results of one formula follow each other.
        if t.two_d || t.row_input {
            rows.for_each(|r| cols.clone().for_each(|c| result(r, c)));
        } else {
            cols.for_each(|c| rows.clone().for_each(|r| result(r, c)));
        }
        for (c, v) in inputs.iter().zip(saved) {
            let formula = wb.sheets[si]
                .cell(c.row, c.col)
                .and_then(|cell| cell.formula.as_ref())
                .filter(|f| !f.text.is_empty() && !matches!(f.kind, FormulaKind::DataTable { .. }));
            let back = formula
                .is_some_and(|f| set_engine_formula(fw, si, c.row, c.col, f, &f.text).is_ok());
            if !back {
                fw.set_value(si, c.row, c.col, v);
            }
        }
        // The next table starts from the sheet as it stands.
        if i + 1 < list.len() {
            fw.recalculate();
        }
    }
    for (si, row, col, v) in results {
        let ws = &mut wb.sheets[si];
        let cell = ws.cells.entry((row, col)).or_default();
        cell.value = to_cell_value(&v);
        fw.set_value(si, row, col, v);
    }
    fw.recalculate();
    let mut by_sheet: Vec<Vec<(u32, u32)>> = vec![Vec::new(); wb.sheets.len()];
    for id in fw.last_recalculated() {
        if let Some(v) = by_sheet.get_mut(id.sheet) {
            // The anchor of a data table keeps its own result.
            let anchor = wb.sheets[id.sheet]
                .cells
                .get(&(id.row, id.col))
                .and_then(|c| c.formula.as_ref())
                .is_some_and(|f| matches!(f.kind, FormulaKind::DataTable { .. }));
            if !anchor {
                v.push((id.row, id.col));
            }
        }
    }
    for (si, anchors) in by_sheet.iter().enumerate() {
        if !anchors.is_empty() {
            write_back(fw, wb, si, anchors);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{Cell, CellValue};

    fn book(cells: &[(&str, &str)]) -> Workbook {
        let mut ws = Worksheet::new("S");
        for (a1, input) in cells {
            if let Some(f) = input.strip_prefix('=') {
                let r = bo_model::sheet::CellRef::parse(a1).unwrap_or_default();
                ws.set_cell(r.row, r.col, Cell::default().with_formula(f));
            } else {
                ws.set_a1(a1, CellValue::Number(input.parse().unwrap_or(0.0)));
            }
        }
        let mut wb = Workbook::default();
        wb.sheets.push(ws);
        wb
    }

    // ECMA-376 Part 1, §18.3.1.40 f: ref, r1 and r2 are cells of the sheet.
    #[test]
    fn data_tables_follow_inserted_and_deleted_cells() {
        let mut wb = book(&[("A1", "1"), ("B2", "=A1*10"), ("A3", "2"), ("A4", "3")]);
        let t = DataTable {
            range: CellRange::parse("B3:B4").unwrap(),
            two_d: false,
            row_input: false,
            r1: CellRef::parse("A1").unwrap(),
            r2: None,
        };
        let cell = Cell {
            formula: Some(t.formula()),
            ..Cell::new(CellValue::Number(20.0))
        };
        wb.sheets[0].set_cell(2, 1, cell);
        let adj = crate::formula::BoFormula::new();
        crate::ops::insert_rows(&mut wb, 0, 0, 2, &adj).unwrap();
        crate::ops::insert_cols(&mut wb, 0, 0, 1, &adj).unwrap();
        let found = tables(&wb);
        assert_eq!(found[0].1.range.to_string(), "C5:C6");
        assert_eq!(found[0].1.r1.to_string(), "B3");
        // The input cell goes: there is nothing to calculate with.
        crate::ops::delete_rows(&mut wb, 0, 2, 1, &adj).unwrap();
        crate::calc::FormulaEngine::recalculate(&mut crate::formula::BoFormula::new(), &mut wb);
        let cell = &wb.sheets[0].cells[&(3, 2)];
        assert_eq!(
            cell.value,
            CellValue::Error(bo_model::sheet::CellError::Ref)
        );
        assert!(on(attr(cell.formula.as_ref().unwrap(), "del1")));
        // No row goes into the table or between it and its values (row 3 of the sheet).
        for (at, free) in [(2, true), (3, false), (4, false), (5, true)] {
            let inside = crate::shift::RefShift::new(crate::calc::Dimension::Rows, at, 1, true);
            let blocked = crate::band::Shift::from(inside).blocked(&wb.sheets[0]);
            assert_eq!(blocked.is_none(), free, "{at}");
        }
    }

    #[test]
    fn data_tables_one_and_two_inputs() {
        use crate::calc::FormulaEngine;
        // Loan payment for rates in A3:A5 (column input B1) and terms in B2:C2 (row input B2… )
        // One-variable, column-oriented: B2 = A1*10, inputs A3:A5 → A1, results B3:B5.
        let mut wb = book(&[
            ("A1", "1"),
            ("B2", "=A1*10"),
            ("A3", "2"),
            ("A4", "3"),
            ("A5", "4"),
        ]);
        let t = DataTable {
            range: CellRange::parse("B3:B5").unwrap(),
            two_d: false,
            row_input: false,
            r1: CellRef::parse("A1").unwrap(),
            r2: None,
        };
        wb.sheets[0].set_cell(
            2,
            1,
            Cell {
                formula: Some(t.formula()),
                ..Cell::default()
            },
        );
        crate::formula::BoFormula::new().recalculate(&mut wb);
        let n = |wb: &Workbook, a1: &str| match wb.sheets[0].cell_a1(a1).map(|c| &c.value) {
            Some(CellValue::Number(n)) => *n,
            other => panic!("{a1}: {other:?}"),
        };
        assert_eq!(n(&wb, "B3"), 20.0);
        assert_eq!(n(&wb, "B4"), 30.0);
        assert_eq!(n(&wb, "B5"), 40.0);
        // The input keeps its value and the formula its result.
        assert_eq!(n(&wb, "A1"), 1.0);
        assert_eq!(n(&wb, "B2"), 10.0);
        // Two inputs: D1 * E1 with D1 from the top row (G6:H6) and E1 from the left column
        // (F7:F8); corner F6 holds the formula.
        let mut wb = book(&[
            ("D1", "1"),
            ("E1", "1"),
            ("F6", "=D1*E1"),
            ("G6", "2"),
            ("H6", "3"),
            ("F7", "10"),
            ("F8", "20"),
        ]);
        let t = DataTable {
            range: CellRange::parse("G7:H8").unwrap(),
            two_d: true,
            row_input: false,
            r1: CellRef::parse("D1").unwrap(),
            r2: Some(CellRef::parse("E1").unwrap()),
        };
        assert_eq!(DataTable::of(&t.formula()), Some(t.clone()));
        wb.sheets[0].set_cell(
            6,
            6,
            Cell {
                formula: Some(t.formula()),
                ..Cell::default()
            },
        );
        crate::formula::BoFormula::new().recalculate(&mut wb);
        assert_eq!(n(&wb, "G7"), 20.0);
        assert_eq!(n(&wb, "H7"), 30.0);
        assert_eq!(n(&wb, "G8"), 40.0);
        assert_eq!(n(&wb, "H8"), 60.0);
        assert_eq!(n(&wb, "F6"), 1.0);
    }

    /// An input cell that holds a formula has it again after the table is calculated.
    #[test]
    fn data_table_input_keeps_its_formula() {
        let mut wb = book(&[("A1", "=C1+1"), ("C1", "4"), ("B2", "=A1*10"), ("A3", "2")]);
        let t = DataTable {
            range: CellRange::parse("B3").unwrap(),
            two_d: false,
            row_input: false,
            r1: CellRef::parse("A1").unwrap(),
            r2: None,
        };
        let cell = Cell {
            formula: Some(t.formula()),
            ..Cell::default()
        };
        wb.sheets[0].set_cell(2, 1, cell);
        let mut live = crate::live::LiveCalc::new();
        live.rebuild(&mut wb);
        let n = |wb: &Workbook, a1: &str| wb.sheets[0].cell_a1(a1).map(|c| c.value.clone());
        assert_eq!(n(&wb, "B3"), Some(CellValue::Number(20.0)));
        assert_eq!(n(&wb, "B2"), Some(CellValue::Number(50.0)));
        wb.sheets[0].set_a1("C1", CellValue::Number(6.0));
        live.update(&mut wb, 0, &[(0, 2)]);
        assert_eq!(n(&wb, "A1"), Some(CellValue::Number(7.0)));
        assert_eq!(n(&wb, "B2"), Some(CellValue::Number(70.0)));
        assert_eq!(n(&wb, "B3"), Some(CellValue::Number(20.0)));
    }

    #[test]
    fn solves_linear_and_nonlinear_targets() {
        // B1 = 2*A1 + 3 = 11 → A1 = 4.
        let wb = book(&[("A1", "1"), ("B1", "=2*A1+3")]);
        let r = goal_seek(&wb, 0, (0, 1), 11.0, (0, 0), 100, 1e-3).unwrap();
        assert!(r.found);
        assert!((r.input - 4.0).abs() < 1e-3, "{r:?}");
        // Loan payment: PMT(A1/12, 360, 200000) = -1000 → yearly rate about 4.2 %.
        let wb = book(&[("A1", "0.05"), ("B1", "=PMT(A1/12,360,200000)")]);
        let r = goal_seek(&wb, 0, (0, 1), -1000.0, (0, 0), 100, 1e-6).unwrap();
        assert!(r.found, "{r:?}");
        assert!((r.result + 1000.0).abs() <= 1e-6);
        // x² = 2 from 1 → √2.
        let wb = book(&[("A1", "1"), ("B1", "=A1^2")]);
        let r = goal_seek(&wb, 0, (0, 1), 2.0, (0, 0), 100, 1e-9).unwrap();
        assert!((r.input - 2f64.sqrt()).abs() < 1e-6, "{r:?}");
        // No solution: x² = −1.
        let r = goal_seek(&wb, 0, (0, 1), -1.0, (0, 0), 100, 1e-6).unwrap();
        assert!(!r.found);
        // Argument checks.
        assert_eq!(
            goal_seek(&wb, 0, (0, 0), 1.0, (0, 1), 100, 1e-3),
            Err(GoalSeekError::TargetNotFormula)
        );
        assert_eq!(
            goal_seek(&wb, 0, (0, 1), 1.0, (0, 1), 100, 1e-3),
            Err(GoalSeekError::ChangingIsFormula)
        );
    }
}
