//! After every one of many random edits each cell has the result that calculating the whole
//! workbook gives: what an edit does not calculate again must really not have changed.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellRef, CellValue, Workbook, Worksheet};
use bo_sheet::live::LiveCalc;
use serde_json::{json, Value};
use std::fmt::Write as _;

const ROWS: u32 = 120;

/// xorshift64*: the same edits on every machine.
struct Random(u64);

impl Random {
    fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let x = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33;
        u32::try_from(x % u64::from(n)).unwrap()
    }

    fn of<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.below(u32::try_from(list.len()).unwrap()) as usize]
    }
}

/// A:E are typed (number, key, number, number, key), F:K are formulas of the row; the second
/// sheet sums them up in many ways.
fn book() -> SheetEngine {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    ws.name = "Data".into();
    for r in 0..ROWS {
        let n = f64::from(r * 37 % 101);
        let key = CellValue::Text(format!("k{}", r * 13 % 9));
        for (c, v) in [
            (0, CellValue::Number(f64::from(r + 1))),
            (1, key.clone()),
            (2, CellValue::Number(n / 4.0)),
            (3, CellValue::Number(n - 50.0)),
            (4, key),
        ] {
            ws.cells.insert((r, c), Cell::new(v));
        }
        let i = r + 1;
        for (c, f) in [
            (5, format!("C{i}*D{i}")),
            (6, format!("SUM(C$1:C{i})")),
            (7, format!("SUMIF(B$1:B${ROWS},B{i},F$1:F${ROWS})")),
            (8, format!("IF(F{i}>0,F{i}+$C$1,D{i})")),
            (9, format!("COUNTIF(E:E,B{i})+I{i}")),
            (10, format!("MAX(C{i}:D{},F{i})-MIN(I$1:I{i})", i + 3)),
        ] {
            ws.cells.insert((r, c), Cell::default().with_formula(&f));
        }
    }
    let mut sums = Worksheet::new("Sums");
    let formulas = [
        "SUM(Data!F:F)",
        "SUM(Data!A1:K40)",
        "SUM(Data!C:C)-SUM(Data!D:D)",
        "AVERAGEIF(Data!B:B,\"k3\",Data!C:C)",
        "SUMIFS(Data!F:F,Data!B:B,\"k1\",Data!C:C,\">5\")",
        "COUNTIFS(Data!B:B,\"k*\",Data!D:D,\"<0\")",
        "COUNTIF(Data!C1:C200,\"\")",
        "SUMIF(Data!C:C,\">10\")",
        "VLOOKUP(17,Data!A:D,3,FALSE)",
        "INDEX(Data!F:F,MATCH(\"k5\",Data!B:B,0))",
        "SUMPRODUCT(Data!C1:C60,Data!D1:D60)",
        "LARGE(Data!F1:F100,3)+RANK(Data!C5,Data!C1:C90)",
        "COUNT(Data!A:K)+COUNTA(Data!1:20)+COUNTBLANK(Data!B1:E90)",
        "B1+B2+SUM(B3:B8)",
        "IFERROR(B9/B10,0)&\"|\"&B14",
        "SUM(Data!2:2)",
        "SUM(Data!C3:INDEX(Data!C:C,B13/20))",
        "SUM(OFFSET(Data!C1,2,0,30,2))",
        // The cell of a range beside the formula, which moves when either of the two does.
        "@Data!C$1:C$90",
        "@Data!D:D*2",
        "IF(@Data!C:C>5,\"more\",@Data!F$1:F$90)",
        "SUMIF(Data!B:B,@Data!E:E,Data!F:F)",
        "IFERROR(VLOOKUP(@Data!A$1:A$90,Data!A:F,6,FALSE),-1)",
        "MATCH(@Data!D$1:D$90,Data!C:C,0)",
        "SUM(Data!C1:C9*Data!D1:D9)",
    ];
    for (r, f) in (0..).zip(formulas) {
        sums.cells.insert((r, 1), Cell::default().with_formula(f));
    }
    // Over several cells.
    for (c, f) in [
        (4, "Data!C1:C9*2"),
        (5, "SUMIF(Data!B:B,Data!B1:B7,Data!F:F)"),
        (6, "INDEX(Data!C:C,Data!A1:A5)"),
    ] {
        sums.cells.insert((30, c), Cell::default().with_formula(f));
    }
    wb.sheets.push(sums);
    let mut e = SheetEngine::new();
    e.open(&bo_xlsx::write_xlsx(&wb).unwrap(), "a.xlsx")
        .unwrap();
    e.recalculate().unwrap();
    e
}

fn value(rnd: &mut Random) -> String {
    match rnd.below(12) {
        0 => String::new(),
        1 => "word".into(),
        2 => "'12".into(),
        3 => "TRUE".into(),
        4 => "=1/0".into(),
        5 => rnd.of(&["=NA()", "0", "1E+9", "-0.5"]).into(),
        _ => format!("{}", f64::from(rnd.below(4000)) / 8.0 - 100.0),
    }
}

/// A formula for row `r` (0-based). `anywhere`: it may read any cell, also in a circle.
fn formula(rnd: &mut Random, r: u32, anywhere: bool) -> String {
    let cols = if anywhere { "ABCDEFGHIJK" } else { "ACD" };
    let cell = |rnd: &mut Random| {
        let at = rnd.below(u32::try_from(cols.len()).unwrap()) as usize;
        format!("{}{}", &cols[at..=at], rnd.below(ROWS) + 1)
    };
    let (a, b) = (cell(rnd), cell(rnd));
    let i = r + 1;
    match rnd.below(9) {
        0 => format!("=SUM({a}:{b})"),
        // Column A gives no circle where none is wanted.
        6 => format!("=@D$1:D$90*2+{a}"),
        7 => format!("=IFERROR(VLOOKUP(@A:A,A:D,3,FALSE),0)+{b}"),
        8 => "=SUMIF(B:B,@E:E,C:C)-@Sums!A$1:A$40".into(),
        1 => format!("={a}*2+{b}"),
        2 => format!("=SUMIF(B$1:B$90,B{i},D$1:D$90)+{a}"),
        3 => format!("=COUNTIF({a}:{b},\">0\")"),
        4 => format!("=IFERROR({a}/{b},A{i})"),
        _ => format!("=AVERAGE(D:D)-{a}"),
    }
}

/// One edit; what it was.
fn edit(e: &mut SheetEngine, rnd: &mut Random, anywhere: bool) -> String {
    let run = |e: &mut SheetEngine, cmd: Value| {
        e.exec_json(&cmd.to_string()).unwrap();
        cmd.to_string()
    };
    let r = rnd.below(ROWS);
    let area =
        |r: u32, n: u32, c0: u32, c1: u32| json!({ "r0": r, "c0": c0, "r1": r + n, "c1": c1 });
    match rnd.below(20) {
        0..=6 => {
            let c = rnd.of(&["0", "2", "2", "3", "3"]).parse().unwrap();
            let v = value(rnd);
            e.set_input(0, r, c, &v).unwrap();
            format!("{} = {v}", CellRef::new(r, c))
        }
        7..=8 => {
            let c = 1 + 3 * rnd.below(2);
            let v = rnd.of(&["k1", "k3", "K5", "k9", "", "7"]);
            e.set_input(0, r, c, v).unwrap();
            format!("{} = {v}", CellRef::new(r, c))
        }
        9..=10 => {
            let c = 5 + rnd.below(6);
            let f = formula(rnd, r, anywhere);
            e.set_input(0, r, c, &f).unwrap();
            format!("{} {f}", CellRef::new(r, c))
        }
        11 => {
            let n = 1 + rnd.below(25);
            let cells: Vec<_> = (r..r + n)
                .flat_map(|r| [2, 3].map(|c| (r, c)))
                .map(|(r, c)| (r, c, value(rnd)))
                .collect();
            e.set_inputs(0, &cells).unwrap();
            format!("{n} rows from {}", r + 1)
        }
        12..=13 => {
            let n = 1 + rnd.below(30);
            let range = area(r, n, 5, 5 + rnd.below(6));
            run(
                e,
                json!({ "cmd": "fillDir", "sheet": 0, "range": range, "dir": "down" }),
            )
        }
        14 => {
            let range = area(r, 1 + rnd.below(40), 0, 4);
            let keys = json!([{ "col": 2 + rnd.below(2) }]);
            run(
                e,
                json!({ "cmd": "sort", "sheet": 0, "range": range, "hasHeader": false, "keys": keys }),
            )
        }
        15..=16 => {
            let (rows, delete) = (rnd.below(4) > 0, rnd.below(2) == 1);
            let (at, n) = (if rows { r } else { 1 + rnd.below(9) }, 1 + rnd.below(3));
            if rnd.below(4) == 0 {
                // The formulas move, what they read stays.
                let at = rnd.below(28);
                e.structural(1, true, at, n, delete).unwrap();
                if delete {
                    e.undo().unwrap();
                }
                return format!("structure of Sums: at {at}, {n}, delete {delete}");
            }
            e.structural(0, rows, at, n, delete).unwrap();
            // A column that is gone would leave only errors to compare.
            if !rows && delete {
                e.undo().unwrap();
            }
            format!("structure: rows {rows}, at {at}, {n}, delete {delete}")
        }
        17..=18 => format!("undo {}", e.undo().unwrap()),
        _ => format!("redo {}", e.redo().unwrap()),
    }
}

/// The cells of `now` that calculating everything gives another value.
fn differences(now: &Workbook) -> String {
    let mut whole = now.clone();
    LiveCalc::new().rebuild(&mut whole);
    let mut out = String::new();
    for (a, b) in now.sheets.iter().zip(&whole.sheets) {
        assert_eq!(a.cells.len(), b.cells.len(), "cells of {}", a.name);
        for ((at, x), (_, y)) in a.cells.iter().zip(&b.cells) {
            if x.value != y.value {
                let (cell, f) = (CellRef::new(at.0, at.1), x.formula.as_ref());
                let f = f.map_or("", |f| f.text.as_str());
                writeln!(
                    out,
                    "{}!{cell} ={f}: {:?}, calculated anew {:?}",
                    a.name, x.value, y.value
                )
                .unwrap();
            }
        }
    }
    out
}

fn edits(seed: u64, n: u32, anywhere: bool) {
    let mut e = book();
    let mut rnd = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut done = Vec::new();
    for i in 0..n {
        done.push(edit(&mut e, &mut rnd, anywhere));
        let wrong = differences(e.workbook().unwrap());
        let last = &done[done.len().saturating_sub(4)..];
        assert!(
            wrong.is_empty(),
            "seed {seed}, edit {i}, last {last:#?}\n{wrong}"
        );
    }
}

#[test]
fn random_edits_leave_the_results_of_a_whole_calculation() {
    edits(1, 200, false);
}

#[test]
fn random_edits_with_circles_do_too() {
    edits(2, 200, true);
}

/// `cargo test --release -p bo-engine --test sheet_random_edits -- --ignored`
#[test]
#[ignore = "minutes; for changes of the calculation"]
fn many_random_edits() {
    for seed in 100..200 {
        edits(seed, 200, seed % 2 == 0);
    }
}
