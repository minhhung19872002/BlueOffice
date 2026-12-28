//! Apply Names: references of formulas become the defined names that stand for the same cells
//! (ECMA-376 Part 1, §18.2.5 `definedName`). What is replaced follows black-box measurements of
//! the desktop spreadsheet:
//!
//! * only references without a sheet name, and names whose cells are on the sheet itself;
//! * a reference with the very cells of a name, `$` or not (`ignoreAbsolute`), or only when all
//!   of it has `$`;
//! * with `useRowColumn`, one cell where a name of a part of its row and one of its column meet
//!   becomes both names with a space between, one of them left out in the same row or column;
//! * the first and the last cell of an area are replaced in the same way, each by itself, with
//!   both names always.

use super::cmd::{Recalc, Rng};
use super::names_cmd::NameKey;
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_formula::{format, parse, same_name, BinaryOp, CellAddr, Expr, RefKind, Reference, UnaryOp};
use bo_model::sheet::{CellRange, FormulaKind, Workbook};
use serde::Deserialize;
use serde_json::{json, Value};

fn yes() -> bool {
    true
}

/// The choices of the dialog.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyNames {
    /// The names to put in.
    names: Vec<NameKey>,
    #[serde(default = "yes")]
    ignore_absolute: bool,
    #[serde(default = "yes")]
    use_row_column: bool,
    /// The column's name is left out for a formula in the same column, the row's in the same row.
    #[serde(default = "yes")]
    omit_column: bool,
    #[serde(default = "yes")]
    omit_row: bool,
    /// The column's name comes first.
    #[serde(default)]
    column_first: bool,
}

/// First row, first column, last row, last column.
type Bounds = (u32, u32, u32, u32);

struct Named {
    name: String,
    at: Bounds,
}

fn fixed(a: &CellAddr) -> bool {
    a.row_abs && a.col_abs
}

/// Every row and column of the reference has a `$`.
fn is_fixed(r: &Reference) -> bool {
    match &r.kind {
        RefKind::Cell(a) => fixed(a),
        RefKind::Range(a, b) => fixed(a) && fixed(b),
        RefKind::Cols {
            first_abs,
            last_abs,
            ..
        }
        | RefKind::Rows {
            first_abs,
            last_abs,
            ..
        } => *first_abs && *last_abs,
    }
}

/// The chosen names that stand for one area of the sheet.
fn named_areas(wb: &Workbook, sheet: usize, chosen: &[NameKey]) -> Vec<Named> {
    let own = u32::try_from(sheet).ok();
    let title = wb.sheets[sheet].name.as_str();
    let mut out = Vec::new();
    for d in &wb.defined_names {
        let picked = (chosen.iter()).any(|k| {
            same_name(&k.name, &d.name)
                && k.scope.and_then(|s| u32::try_from(s).ok()) == d.local_sheet
        });
        // The sheet's own name hides one of the workbook.
        let hidden = d.local_sheet.is_none()
            && (wb.defined_names.iter())
                .any(|o| o.local_sheet == own && same_name(&o.name, &d.name));
        if !picked || hidden || (d.local_sheet.is_some() && d.local_sheet != own) {
            continue;
        }
        let Ok(Expr::Ref(r)) = parse(&d.formula) else {
            continue;
        };
        let here =
            (r.sheet.as_ref()).is_some_and(|s| s.last.is_none() && same_name(&s.first, title));
        if here && is_fixed(&r) {
            out.push(Named {
                name: d.name.clone(),
                at: r.bounds(),
            });
        }
    }
    out
}

fn name(n: &Named) -> Expr {
    Expr::Name {
        sheet: None,
        name: n.name.clone(),
    }
}

/// `@name`: the cell of the name in the formula's own row or column.
fn own_cell(name: Expr) -> Expr {
    Expr::Unary(UnaryOp::ImplicitIntersection, Box::new(name))
}

/// What stands for the reference `r` of a formula at (`row`, `col`), if a name does.
/// `whole`: the formula takes a whole area where one cell is meant, so no name is left out.
fn replaced(
    r: &Reference,
    (row, col): (u32, u32),
    whole: bool,
    areas: &[Named],
    o: &ApplyNames,
) -> Option<Expr> {
    if r.sheet.is_some() || !(o.ignore_absolute || is_fixed(r)) {
        return None;
    }
    let at = r.bounds();
    if let Some(n) = areas.iter().find(|n| n.at == at) {
        return Some(name(n));
    }
    if let RefKind::Range(a, b) = &r.kind {
        // The first or the last cell of an area has a name of its own.
        let end = |c: &CellAddr| {
            let at = (c.row, c.col, c.row, c.col);
            if !(o.ignore_absolute || fixed(c)) {
                return None;
            }
            let own = areas.iter().find(|n| n.at == at).map(name);
            own.or_else(|| Some(both(meeting(areas, c.row, c.col, o)?, o)))
        };
        let cell = |c: &CellAddr| {
            Expr::Ref(Reference {
                sheet: None,
                kind: RefKind::Cell(*c),
            })
        };
        let (first, last) = (end(a), end(b));
        return (first.is_some() || last.is_some()).then(|| {
            Expr::Binary(
                BinaryOp::Range,
                Box::new(first.unwrap_or_else(|| cell(a))),
                Box::new(last.unwrap_or_else(|| cell(b))),
            )
        });
    }
    let (r0, c0, r1, c1) = at;
    if (r0, c0) != (r1, c1) {
        return None;
    }
    let (in_row, in_col) = meeting(areas, r0, c0, o)?;
    if o.omit_column && !whole && col == c0 {
        return Some(own_cell(in_row));
    }
    if o.omit_row && !whole && row == r0 {
        return Some(own_cell(in_col));
    }
    Some(both((in_row, in_col), o))
}

/// The name of a part of the row and that of a part of the column which meet in a cell.
fn meeting(areas: &[Named], row: u32, col: u32, o: &ApplyNames) -> Option<(Expr, Expr)> {
    if !o.use_row_column {
        return None;
    }
    let along = |a: &&Named| {
        let (t, l, b, e) = a.at;
        t == b && e > l && t == row && (l..=e).contains(&col)
    };
    let down = |a: &&Named| {
        let (t, l, b, e) = a.at;
        l == e && b > t && l == col && (t..=b).contains(&row)
    };
    Some((
        name(areas.iter().find(along)?),
        name(areas.iter().find(down)?),
    ))
}

fn both((in_row, in_col): (Expr, Expr), o: &ApplyNames) -> Expr {
    let (a, b) = if o.column_first {
        (in_col, in_row)
    } else {
        (in_row, in_col)
    };
    Expr::Binary(BinaryOp::Intersect, Box::new(a), Box::new(b))
}

impl SheetEngine {
    /// Puts the names into the formulas of `range` (one cell or none: the whole sheet) as one
    /// undo step → `{ changed }` formulas; an error when nothing refers to a name.
    pub(super) fn apply_names(
        &mut self,
        sheet: usize,
        range: Option<Rng>,
        options: &ApplyNames,
    ) -> Result<Value> {
        self.sheet(sheet)?;
        let areas = named_areas(self.wb()?, sheet, &options.names);
        let range: Option<CellRange> = range
            .map(Rng::range)
            .filter(|r| r.rows() > 1 || r.cols() > 1);
        self.edit(sheet, Recalc::All, |wb, _| {
            let ws = &mut wb.sheets[sheet];
            bo_sheet::formula::unshare(ws);
            let mut changed = 0_usize;
            for (&at, cell) in &mut ws.cells {
                let cell_ref = bo_model::sheet::CellRef::new(at.0, at.1);
                if range.is_some_and(|r| !r.contains(cell_ref)) {
                    continue;
                }
                let Some(f) = cell.formula.as_mut().filter(|f| !f.text.is_empty()) else {
                    continue;
                };
                let whole = f.dynamic || matches!(f.kind, FormulaKind::Array { .. });
                let Ok(expr) = parse(&f.text) else {
                    continue;
                };
                let mut found = false;
                let new = expr.map(&mut |e| match &e {
                    Expr::Ref(r) => match replaced(r, at, whole, &areas, options) {
                        Some(n) => {
                            found = true;
                            n
                        }
                        None => e,
                    },
                    _ => e,
                });
                if found {
                    f.text = format(&new);
                    changed += 1;
                }
            }
            if changed == 0 {
                return Err(EngineError::Sheet("applyNames: none".into()));
            }
            Ok(json!({ "changed": changed }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORMULAS: [&str; 19] = [
        "=$B$1+1",
        "=B1+1",
        "=B$1",
        "=SUM($A$1:$A$5)",
        "=SUM(A1:A5)",
        "=SUM(A1:A4)",
        "=$C$3",
        "=C3",
        "=C5",
        "=B3",
        "=Sheet1!$B$1",
        "=SUM($A$1:$A$5,B1)",
        "=SUM(F:F)",
        "=Sheet1!C3*2",
        "=$C$7",
        "=$D$3",
        "=\"B1\"&B1",
        "=SUM(A3:D3)",
        "=SUM(C1:C10 A3:D3)",
    ];

    fn run(e: &mut SheetEngine, v: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
    }

    /// The formulas in H1:H19 and the names of the measurement.
    fn book() -> SheetEngine {
        let mut e = SheetEngine::new();
        e.new_workbook("a.xlsx").unwrap();
        for (n, cells) in [
            ("one", "$B$1"),
            ("lst", "$A$1:$A$5"),
            ("rr", "$A$3:$D$3"),
            ("cc", "$C$1:$C$10"),
            ("whole", "$F:$F"),
            ("double", "$B$1*2"),
        ] {
            let refers = format!("=Sheet1!{cells}");
            run(
                &mut e,
                &json!({ "cmd": "defineName", "name": n, "refersTo": refers }),
            );
        }
        for (i, f) in FORMULAS.iter().enumerate() {
            e.set_input(0, u32::try_from(i).unwrap(), 7, f).unwrap();
        }
        e
    }

    /// The formulas that changed, by their number from 1.
    fn applied(e: &mut SheetEngine, more: &Value) -> Vec<(usize, String)> {
        let names = ["one", "lst", "rr", "cc", "whole", "double"].map(|n| json!({ "name": n }));
        let mut c = json!({ "cmd": "applyNames", "sheet": 0, "names": names });
        let fields = c.as_object_mut().unwrap();
        fields.extend(more.as_object().unwrap().clone());
        run(e, &c);
        let ws = &e.workbook().unwrap().sheets[0];
        (FORMULAS.iter().enumerate())
            .filter_map(|(i, was)| {
                let cell = ws.cell(u32::try_from(i).unwrap(), 7)?;
                let now = format!("={}", cell.formula.as_ref()?.text);
                (now != *was).then_some((i + 1, now))
            })
            .collect()
    }

    fn list(v: &[(usize, &str)]) -> Vec<(usize, String)> {
        v.iter().map(|(i, t)| (*i, (*t).to_owned())).collect()
    }

    #[test]
    fn references_become_names_as_measured() {
        let mut e = book();
        let all = list(&[
            (1, "=one+1"),
            (2, "=one+1"),
            (3, "=one"),
            (4, "=SUM(lst)"),
            (5, "=SUM(lst)"),
            (7, "=rr cc"),
            (8, "=rr cc"),
            (12, "=SUM(lst,one)"),
            (13, "=SUM(whole)"),
            (17, "=\"B1\"&one"),
            (18, "=SUM(rr)"),
            (19, "=SUM(cc rr)"),
        ]);
        let value = e.cell(0, 7, 7).unwrap().display;
        assert_eq!(applied(&mut e, &json!({})), all);
        assert_eq!(e.cell(0, 7, 7).unwrap().display, value);
        // One step back.
        assert!(e.undo().unwrap());
        assert_eq!(
            applied(&mut e, &json!({ "ignoreAbsolute": false })),
            list(&[
                (1, "=one+1"),
                (4, "=SUM(lst)"),
                (7, "=rr cc"),
                (12, "=SUM(lst,B1)"),
            ])
        );
        e.undo().unwrap();
        let exact: Vec<_> = (all.iter().filter(|f| !f.1.contains("=rr cc")).cloned()).collect();
        assert_eq!(applied(&mut e, &json!({ "useRowColumn": false })), exact);
        e.undo().unwrap();
        let turned = applied(&mut e, &json!({ "columnFirst": true }));
        assert!(turned.contains(&(8, "=cc rr".to_owned())));
    }

    /// Measured: the ends of an area are named each by itself.
    #[test]
    fn an_end_of_an_area_becomes_a_name() {
        let mut e = book();
        for (row, col, v) in [(0, 1, "1"), (3, 1, "2"), (2, 2, "4"), (3, 2, "8")] {
            e.set_input(0, row, col, v).unwrap();
        }
        for (was, rows, no_rows, fixed) in [
            ("SUM(B1:B5)", "SUM(one:B5)", "SUM(one:B5)", ""),
            ("SUM(A1:B1)", "SUM(A1:one)", "SUM(A1:one)", ""),
            ("SUM(C3:C4)", "SUM((rr cc):C4)", "", ""),
            ("SUM(A3:C3)", "SUM((rr lst):(rr cc))", "", ""),
            ("SUM(B3:C5)", "", "", ""),
            (
                "SUM($C$3:$C$4)",
                "SUM((rr cc):$C$4)",
                "",
                "SUM((rr cc):$C$4)",
            ),
        ] {
            let before = |e: &mut SheetEngine| {
                e.set_input(0, 20, 9, &format!("={was}")).unwrap();
                e.cell(0, 20, 9).unwrap().display
            };
            for (more, want) in [
                (json!({}), rows),
                (json!({ "useRowColumn": false }), no_rows),
                (json!({ "ignoreAbsolute": false }), fixed),
            ] {
                let value = before(&mut e);
                applied(&mut e, &more);
                let ws = &e.workbook().unwrap().sheets[0];
                let f = ws.cell(20, 9).unwrap().formula.clone().unwrap();
                let want = if want.is_empty() { was } else { want };
                assert_eq!(f.text, want, "{more}");
                assert_eq!(e.cell(0, 20, 9).unwrap().display, value, "{was}");
                e.undo().unwrap();
            }
        }
    }

    #[test]
    fn the_range_and_the_own_row_or_column_count() {
        let mut e = book();
        let some = json!({ "range": { "r0": 0, "c0": 7, "r1": 2, "c1": 7 } });
        let numbers = |v: Vec<(usize, String)>| v.into_iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(numbers(applied(&mut e, &some)), [1, 2, 3]);
        e.undo().unwrap();
        // One cell: the whole sheet.
        let one = json!({ "range": { "r0": 5, "c0": 7, "r1": 5, "c1": 7 } });
        assert_eq!(applied(&mut e, &one).len(), 12);
        e.undo().unwrap();

        // In the row of the cell the column's name is enough, in its column the row's.
        e.set_input(0, 2, 2, "4").unwrap();
        for (row, col, text, value) in [(2, 9, "@cc", "4"), (11, 2, "@rr", "4")] {
            e.set_input(0, row, col, "=C3").unwrap();
            applied(&mut e, &json!({}));
            let ws = &e.workbook().unwrap().sheets[0];
            let f = ws.cell(row, col).unwrap().formula.clone().unwrap();
            assert_eq!(f.text, text);
            assert_eq!(e.cell(0, row, col).unwrap().display, value);
            e.undo().unwrap();
        }

        // Nothing to replace is said, and nothing is changed.
        let depth = e.undo.len();
        let none = json!({ "cmd": "applyNames", "sheet": 0, "names": [{ "name": "double" }] });
        let error = e.exec_json(&none.to_string()).unwrap_err().to_string();
        assert!(error.contains("applyNames: none"), "{error}");
        assert_eq!(e.undo.len(), depth);
    }
}
