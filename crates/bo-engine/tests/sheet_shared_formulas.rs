//! Shared formulas (ECMA-376 Part 1, §18.3.1.40 `f` with `t="shared"`): the file gives the text to
//! the first cell only. Every edit does the same as in a workbook whose cells have their own text;
//! and rows and columns inserted into any workbook of the corpus change no result.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_formula::{format, offset_relative, parse, same_name, Expr, RefKind, Reference, SheetRef};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, DefinedName, Formula, FormulaKind, Workbook, Worksheet,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The formula `text` of the first cell of `range` filled over it.
fn fill(ws: &mut Worksheet, range: &str, text: &str, si: Option<u32>) {
    let area = CellRange::parse(range).unwrap();
    let master = parse(text).unwrap();
    for r in area.first.row..=area.last.row {
        for c in area.first.col..=area.last.col {
            let (dr, dc) = (r - area.first.row, c - area.first.col);
            let first = (dr, dc) == (0, 0);
            let formula = match si {
                Some(index) => Formula {
                    text: if first { text.into() } else { String::new() },
                    kind: FormulaKind::Shared {
                        index,
                        range: first.then(|| range.into()),
                    },
                    ..Formula::default()
                },
                None => Formula::normal(&format(&offset_relative(
                    &master,
                    i64::from(dr),
                    i64::from(dc),
                ))),
            };
            let cell = Cell {
                formula: Some(formula),
                ..Cell::new(CellValue::Number(0.0))
            };
            ws.cells.insert((r, c), cell);
        }
    }
}

fn book(shared: bool) -> Vec<u8> {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "S".into();
    for r in 0..9u32 {
        for (c, v) in [(0, (r * 7) % 5 + 1), (1, r + 1)] {
            let v = CellValue::Number(f64::from(v));
            wb.sheets[0].cells.insert((r, c), Cell::new(v));
        }
    }
    wb.sheets.push(Worksheet::new("T"));
    let si = |n: u32| shared.then_some(n);
    // The row above, a fixed cell, a growing range, two columns, another sheet.
    fill(&mut wb.sheets[0], "C2:C9", "A1*10+$A$1", si(0));
    fill(&mut wb.sheets[0], "D2:E9", "SUM(B$1:B2)-$A2", si(3));
    fill(&mut wb.sheets[1], "A1:A9", "S!A1*2+S!C2", si(0));
    bo_xlsx::write_xlsx(&wb).unwrap()
}

fn open(bytes: &[u8]) -> SheetEngine {
    let mut e = SheetEngine::new();
    e.open(bytes, "a.xlsx").unwrap();
    e.recalculate().unwrap();
    e
}

/// Sheet, row and column.
type Place = (usize, u32, u32);
type Areas = Vec<(usize, CellRange)>;
type Cells = BTreeMap<Place, (String, String)>;

/// Text and result of every cell.
fn cells(e: &SheetEngine) -> Cells {
    let mut out = Cells::new();
    for (s, ws) in e.workbook().unwrap().sheets.iter().enumerate() {
        for (&(r, c), cell) in &ws.cells {
            let text = cell.formula.as_ref().map(|f| f.text.clone());
            let value = match &cell.value {
                // Sums of the same numbers in another order.
                CellValue::Number(n) => format!("{n:.9e}"),
                v => format!("{v:?}"),
            };
            out.insert((s, r, c), (text.unwrap_or_default(), value));
        }
    }
    out
}

fn differences(a: &Cells, b: &Cells) -> Vec<String> {
    (a.iter().filter(|(k, v)| b.get(k) != Some(v)))
        .map(|(k, v)| format!("{k:?}: {v:?}, {:?}", b.get(k)))
        .chain((b.keys().filter(|k| !a.contains_key(k))).map(|k| format!("{k:?} added")))
        .take(8)
        .collect()
}

#[test]
fn every_edit_treats_a_shared_formula_like_others() {
    let rng = |a: &str| {
        let r = CellRange::parse(a).unwrap();
        json!({ "r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col })
    };
    let structure = |rows: bool, at: u32, delete: bool| {
        vec![json!({ "do": "structure", "rows": rows, "at": at, "delete": delete })]
    };
    let paste = |from: &str, cut: bool, sheet: usize, at: &str, more: Value| {
        let at = CellRef::parse(at).unwrap();
        let mut p = json!({ "cmd": "paste", "sheet": sheet, "row": at.row, "col": at.col });
        for (k, v) in more.as_object().unwrap() {
            p[k] = v.clone();
        }
        vec![
            json!({ "cmd": "copy", "sheet": 0, "range": rng(from), "cut": cut }),
            p,
        ]
    };
    let cases: Vec<(&str, Vec<Value>)> = vec![
        ("insert a row", structure(true, 4, false)),
        ("insert the first row", structure(true, 0, false)),
        ("delete the row of the first cell", structure(true, 1, true)),
        ("delete a row", structure(true, 5, true)),
        ("insert a column", structure(false, 1, false)),
        ("delete a column", structure(false, 3, true)),
        (
            "insert cells",
            vec![
                json!({ "cmd": "shiftCells", "sheet": 0, "range": rng("A3:A4"), "down": true, "insert": true }),
            ],
        ),
        (
            "clear the first cell",
            vec![json!({ "do": "input", "row": 1, "col": 2, "text": "" })],
        ),
        (
            "type over the first cell",
            vec![json!({ "do": "input", "row": 1, "col": 2, "text": "=B1" })],
        ),
        ("copy a follower", paste("C5", false, 0, "G7", json!({}))),
        (
            "copy the first cell",
            paste("C2", false, 0, "G7", json!({})),
        ),
        ("copy to a sheet", paste("C2:E6", false, 1, "D3", json!({}))),
        (
            "transpose",
            paste("C3:C6", false, 0, "G3", json!({ "transpose": true })),
        ),
        ("cut a follower", paste("C5", true, 0, "G7", json!({}))),
        ("cut the first cell", paste("C2", true, 0, "G7", json!({}))),
        (
            "cut what they read",
            paste("A1:A4", true, 0, "H1", json!({})),
        ),
        (
            "fill from a follower",
            vec![
                json!({ "cmd": "autofill", "sheet": 0, "source": rng("C9:E9"), "target": rng("C9:E12") }),
            ],
        ),
        (
            "fill down",
            vec![json!({ "cmd": "fillDir", "sheet": 0, "range": rng("B5:E8"), "dir": "down" })],
        ),
        (
            "sort",
            vec![
                json!({ "cmd": "sort", "sheet": 0, "range": rng("A2:E9"), "keys": [{ "col": 0 }] }),
            ],
        ),
    ];
    for (what, steps) in cases {
        let (mut a, mut b) = (open(&book(true)), open(&book(false)));
        let before = cells(&b);
        assert_eq!(differences(&cells(&a), &before), [""; 0], "{what}: opened");
        for e in [&mut a, &mut b] {
            for s in &steps {
                let number = |k: &str| s[k].as_u64().unwrap() as u32;
                match s["do"].as_str() {
                    Some("structure") => {
                        let on = |k: &str| s[k] == json!(true);
                        e.structural(0, on("rows"), number("at"), 1, on("delete"))
                            .unwrap();
                    }
                    Some(_) => e
                        .set_input(0, number("row"), number("col"), s["text"].as_str().unwrap())
                        .unwrap(),
                    None => {
                        e.exec_json(&s.to_string()).unwrap();
                    }
                }
            }
        }
        let after = cells(&b);
        assert_ne!(after, before, "{what}: nothing done");
        assert_eq!(differences(&cells(&a), &after), [""; 0], "{what}");
        let saved = open(&a.save("xlsx", 0).unwrap());
        assert_eq!(
            differences(&cells(&saved), &after),
            [""; 0],
            "{what}: saved"
        );
        while a.undo().unwrap() {}
        assert_eq!(differences(&cells(&a), &before), [""; 0], "{what}: undone");
        while a.redo().unwrap() {}
        assert_eq!(differences(&cells(&a), &after), [""; 0], "{what}: redone");
    }
}

/// Array formulas and data tables (`t="array"`, `t="dataTable"`) move whole; no row or column goes
/// into them or out of them.
#[test]
fn arrays_and_data_tables_move_whole() {
    let mut wb = Workbook::new();
    let mut set = |a: &str, v: f64, formula: Option<Formula>| {
        let at = CellRef::parse(a).unwrap();
        let cell = Cell {
            formula,
            ..Cell::new(CellValue::Number(v))
        };
        wb.sheets[0].cells.insert((at.row, at.col), cell);
    };
    for (a, v) in [
        ("A1", 1.0),
        ("A3", 2.0),
        ("A4", 3.0),
        ("E1", 4.0),
        ("E2", 5.0),
    ] {
        set(a, v, None);
    }
    set("B2", 10.0, Some(Formula::normal("A1*10")));
    let table = Formula {
        kind: FormulaKind::DataTable {
            range: "B3:B4".into(),
        },
        attrs: [("dt2D", "0"), ("dtr", "0"), ("r1", "A1")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .to_vec()
            .into(),
        ..Formula::default()
    };
    set("B3", 20.0, Some(table));
    set("B4", 30.0, None);
    let array = Formula {
        kind: FormulaKind::Array {
            range: "G1:G2".into(),
        },
        ..Formula::normal("E1:E2*2")
    };
    set("G1", 8.0, Some(array));
    set("G2", 10.0, None);
    let mut e = open(&bo_xlsx::write_xlsx(&wb).unwrap());
    let all = |e: &SheetEngine| -> BTreeMap<(u32, u32), String> {
        (e.workbook().unwrap().sheets[0].cells.iter())
            .map(|(k, c)| (*k, format!("{:?} {:?}", c.formula, c.value)))
            .collect()
    };
    let before = all(&e);
    // Into the array, between the table and its values, into the table.
    for (rows, at) in [(true, 1), (true, 2), (true, 3)] {
        assert!(e.structural(0, rows, at, 1, false).is_err(), "{at}");
        assert_eq!(all(&e), before);
    }
    e.structural(0, true, 0, 1, false).unwrap();
    e.structural(0, false, 0, 1, false).unwrap();
    let after = all(&e);
    let kind = |e: &SheetEngine, r: u32, c: u32| {
        let cell = &e.workbook().unwrap().sheets[0].cells[&(r, c)];
        cell.formula.clone().unwrap()
    };
    assert_eq!(
        kind(&e, 3, 2).kind,
        FormulaKind::DataTable {
            range: "C4:C5".into()
        }
    );
    assert!(kind(&e, 3, 2).attrs.contains(&("r1".into(), "B2".into())));
    assert_eq!(
        kind(&e, 1, 7).kind,
        FormulaKind::Array {
            range: "H2:H3".into()
        }
    );
    // The input cell feeds the moved table.
    e.set_input(0, 3, 1, "7").unwrap();
    assert_eq!(e.cell(0, 3, 2).unwrap().display, "70");
    e.undo().unwrap();
    assert_eq!(all(&e), after);
    assert_eq!(all(&open(&e.save("xlsx", 0).unwrap())), after);
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(all(&e), before);
    e.redo().unwrap();
    e.redo().unwrap();
    assert_eq!(all(&e), after);
}

/// Functions whose result says where cells are or how many there are (blank ones too).
const ABOUT_PLACES: &str = "ROW COLUMN ADDRESS OFFSET INDIRECT CELL INDEX MATCH LOOKUP COUNTBLANK \
    FORMULATEXT CHOOSE TAKE DROP AREAS SHEET TOCOL TOROW WRAP STACK UNIQUE SORT FILTER TRANSPOSE \
    MMULT MINVERSE MDETERM ARRAYTOTEXT TEXTJOIN EXPAND GETPIVOTDATA IMAGE";
/// Functions whose result changes by itself.
const VOLATILE: &str = "NOW TODAY RAND INFO";

/// The formulas that call one of `functions`, or read the result of one that does.
fn calling(cells: &Cells, sheets: &[String], functions: &str) -> BTreeSet<Place> {
    let mut out = BTreeSet::new();
    let mut reads: Vec<(Place, Areas)> = Vec::new();
    for (&at, (text, _)) in cells.iter().filter(|(_, c)| !c.0.is_empty()) {
        let (mut areas, mut known) = (Vec::new(), true);
        match parse(text) {
            Ok(e) => e.walk(&mut |e| match e {
                Expr::Ref(r) => {
                    let sheet = r.sheet.as_ref().map_or(Some(at.0), |s| {
                        let one = s.last.is_none();
                        (sheets.iter().position(|n| same_name(n, &s.first))).filter(|_| one)
                    });
                    let (a, b) = match r.kind {
                        RefKind::Cell(a) => ((a.row, a.col), (a.row, a.col)),
                        RefKind::Range(a, b) => ((a.row, a.col), (b.row, b.col)),
                        RefKind::Rows { first, last, .. } => ((first, 0), (last, u32::MAX)),
                        RefKind::Cols { first, last, .. } => ((0, first), (u32::MAX, last)),
                    };
                    let area = CellRange::new(CellRef::new(a.0, a.1), CellRef::new(b.0, b.1));
                    match sheet {
                        Some(s) => areas.push((s, area)),
                        None => known = false,
                    }
                }
                Expr::Name { .. } | Expr::Structured(_) => known = false,
                _ => {}
            }),
            Err(_) => known = false,
        }
        if !known || functions.split_whitespace().any(|f| text.contains(f)) {
            out.insert(at);
        } else {
            reads.push((at, areas));
        }
    }
    loop {
        let n = out.len();
        for (at, areas) in &reads {
            let reads_one = |(s, area): &(usize, CellRange)| {
                (out.iter()).any(|&(os, r, c)| os == *s && area.contains(CellRef::new(r, c)))
            };
            if areas.iter().any(reads_one) {
                out.insert(*at);
            }
        }
        if out.len() == n {
            return out;
        }
    }
}

/// Formulas over S!A1:C12 (numbers) and S!D1:D12 (texts); the corpus has few.
const FORMULAS: &str = "SUM(A1:A12) SUM(A:A) SUM(27:28)+A1 SUM(A1,B2,C3:C9) SUM(A$2:$B4)-C5 AVERAGE(A1:C12) \
    COUNT(A1:D12) COUNTA(A1:D12) COUNTIF(A1:A12,\">5\") COUNTIF(D1:D12,\"x*\") SUMIF(D1:D12,\"x1\",B1:B12) \
    SUMIFS(A1:A12,B1:B12,\">2\",C1:C12,\"<40\") AVERAGEIF(A1:A12,\">3\",C1:C12) MAX(A1:C12) MIN(A1:A12) \
    MAXIFS(A1:A12,D1:D12,\"x0\") MINIFS(A1:A12,D1:D12,\"x0\") MEDIAN(A1:A12) MODE(A1:A12) STDEV(A1:A12) \
    VAR(A1:A12) LARGE(A1:A12,2) SMALL(A1:A12,3) RANK(A4,A1:A12) PERCENTILE(A1:A12,0.3) QUARTILE(A1:A12,1) \
    SUMPRODUCT(A1:A12,B1:B12) CORREL(A1:A12,B1:B12) SLOPE(A1:A12,B1:B12) INTERCEPT(A1:A12,B1:B12) \
    NPV(0.1,A1:A12) PRODUCT(A1:A6) GEOMEAN(A1:A12) SUMSQ(A1:A12) DEVSQ(A1:A12) AVEDEV(A1:A12) KURT(A1:A12) \
    SKEW(A1:A12) IF(A4>B4,A5,C6) IFERROR(A1/A99,B7) AND(A1>0,B4>0) OR(A7=1,B8=2) D2&\"-\"&D4 \
    CONCATENATE(D1,A1,D6) LEFT(D4,1)&LEN(D7) TEXT(A4,\"0.00\") ROUND(A5/7,2) MOD(C7,5) POWER(B3,2) \
    SQRT(C9)*PI() -A3%+(B4-C5)*2^2 DATE(2020,A4,B7) A4=B4 SUM(A1:A6)/SUM(B7:C12) SUM(Z1:Z3)+1 \
    SUBTOTAL(9,A1:A12) VLOOKUP(5,A1:C12,2,FALSE) INDEX(A1:C12,3,2) MATCH(\"x1\",D1:D12,0) ROWS(A1:A7) \
    SUM(OFFSET(A1,1,1,3,1)) SUM(Data) SUM(Data)*A2";

/// A workbook of [`FORMULAS`], on the sheet of the numbers and on another one.
fn many_formulas() -> Vec<u8> {
    let mut wb = Workbook::new();
    wb.sheets[0].name = "S".into();
    wb.sheets.push(Worksheet::new("T"));
    for r in 0..12u32 {
        for (c, v) in [(0, r * 7 % 11 + 1), (1, r + 1), (2, r * 5 % 13 + 30)] {
            let v = CellValue::Number(f64::from(v));
            wb.sheets[0].cells.insert((r, c), Cell::new(v));
        }
        let text = CellValue::Text(format!("x{}", r % 3));
        wb.sheets[0].cells.insert((r, 3), Cell::new(text));
    }
    wb.defined_names.push(DefinedName {
        name: "Data".into(),
        formula: "S!$A$1:$B$9".into(),
        ..DefinedName::default()
    });
    for (i, text) in FORMULAS.split_whitespace().enumerate() {
        let other = parse(text).unwrap().map(&mut |e| match e {
            Expr::Ref(r) => Expr::Ref(Reference {
                sheet: Some(SheetRef::single("S")),
                ..r
            }),
            e => e,
        });
        let row = i as u32 * 2 % 23;
        let col = 6 + i as u32 / 12;
        for (s, text) in [(0, text.to_owned()), (1, format(&other))] {
            let cell = Cell {
                formula: Some(Formula::normal(&text)),
                ..Cell::default()
            };
            wb.sheets[s].cells.insert((row, col), cell);
        }
    }
    bo_xlsx::write_xlsx(&wb).unwrap()
}

// A row or column inserted changes no result, and deleting it again gives the workbook back.
#[test]
fn rows_and_columns_inserted_into_the_corpus_change_no_result() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/sheet");
    let mut files: Vec<_> = (std::fs::read_dir(dir).unwrap())
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "xlsx"))
        .collect();
    files.sort();
    let (mut tried, mut compared, mut wrong) = (0, 0, Vec::new());
    let corpus = files.iter().map(|f| {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        (name, std::fs::read(f).unwrap())
    });
    for (name, bytes) in corpus.chain([("many formulas".to_owned(), many_formulas())]) {
        let mut e = open(&bytes);
        let before = cells(&e);
        let sheets: Vec<String> = (e.workbook().unwrap().sheets.iter())
            .map(|s| s.name.clone())
            .collect();
        let places = calling(&before, &sheets, &format!("{ABOUT_PLACES} {VOLATILE}"));
        let volatile = calling(&before, &sheets, VOLATILE);
        for s in 0..sheets.len() {
            for (rows, at) in [(true, 1), (true, 3), (true, 6), (false, 1), (false, 3)] {
                if e.structural(s, rows, at, 1, false).is_err() {
                    continue;
                }
                tried += 1;
                let what = format!("{name} sheet {s} rows {rows} at {at}");
                let now = cells(&e);
                for (k @ &(si, r, c), (text, value)) in &before {
                    // A constant array does not grow with the range beside it.
                    if text.is_empty() || text.contains('{') || places.contains(k) {
                        continue;
                    }
                    compared += 1;
                    let to = |x: u32, moves: bool| x + u32::from(moves && si == s && x >= at);
                    let new = now.get(&(si, to(r, rows), to(c, !rows)));
                    if new.map(|n| &n.1) != Some(value) {
                        wrong.push(format!("{what}: {k:?} {text} {value}, now {new:?}"));
                    }
                }
                e.structural(s, rows, at, 1, true).unwrap();
                let back = cells(&e);
                let kept = |c: &Cells| -> Cells {
                    (c.iter().filter(|(k, _)| !volatile.contains(k)))
                        .map(|(k, v)| (*k, v.clone()))
                        .collect()
                };
                let changed = differences(&kept(&before), &kept(&back));
                if !changed.is_empty() {
                    wrong.push(format!("{what} and deleted: {changed:?}"));
                    e = open(&bytes);
                }
            }
        }
    }
    println!("{tried} changes, {compared} results compared");
    assert!(tried > 1000 && compared > 700, "{tried} {compared}");
    assert!(
        wrong.is_empty(),
        "{} of {tried}\n{}",
        wrong.len(),
        wrong[..wrong.len().min(80)].join("\n")
    );
}

// After rows and columns were inserted or deleted only some formulas are calculated: every result
// is the one of the same workbook calculated as a whole, also after undo and redo.
#[test]
fn moved_rows_and_columns_leave_the_right_results() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/sheet");
    let mut files: Vec<_> = (std::fs::read_dir(dir).unwrap())
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "xlsx"))
        .collect();
    files.sort();
    // Every edit is compared with the whole workbook written, opened and calculated.
    let corpus =
        (files.iter().step_by(3)).map(|f| (f.display().to_string(), std::fs::read(f).unwrap()));
    // References on each side of the change, up to it, and ones whose place matters.
    let mut wb = Workbook::new();
    wb.sheets.push(Worksheet::new("T"));
    for r in 0..12u32 {
        for c in 0..6u32 {
            let v = CellValue::Number(f64::from((r * 5 + c * 3) % 11));
            wb.sheets[0].cells.insert((r, c), Cell::new(v));
        }
    }
    let texts = [
        "SUM(A1:A12)",
        "SUM(A8:A12)",
        "ROWS(A3:A9)",
        "COUNTBLANK(A1:C9)",
        "A5*2",
        "A5+ROW()",
        "ROW(A9)",
        "COLUMN(D1)",
        "INDEX(A:A,7)",
        "INDEX(1:1,4)",
        "MATCH(A9,A1:A12,0)",
        "SUMIF(A1:A3,\">2\",C5)",
        "SUMIF(A1:A3,\">2\",C2:C4)",
        "SUMIF(A:A,\">2\",C:C)",
        "SUM(A1:INDEX(A1:A12,8))",
        "@A1:A12",
        "OFFSET(A1,6,1)",
        "INDIRECT(\"A7\")",
        "SUBTOTAL(9,A6:A9)",
        "CELL(\"address\",A9)",
        "SUM(A6:A1048576)",
        "ROWS(A6:A1048576)",
        "VLOOKUP(A7,A1:D12,4,FALSE)",
        "SUM((A1:A2,A9:A10))",
        "SUM(A2:C9 B1:B12)",
        "IF(A6>3,A7,B8)",
        "Twice",
        "COUNTIFS(A2:A6,\">1\",C2:C6,\">1\")",
    ];
    for (i, text) in texts.iter().enumerate() {
        let r = i as u32;
        let on_t = text.replace("A1:", "S!A1:").replace("A5", "S!A5");
        for (s, c, text) in [(0, 8, (*text).to_owned()), (1, 1, on_t)] {
            let cell = Cell::new(CellValue::Empty).with_formula(&text);
            wb.sheets[s].cells.insert((r, c), cell);
        }
        // A reader of each.
        let cell = Cell::new(CellValue::Empty).with_formula(&format!("I{}&\"!\"", r + 1));
        wb.sheets[0].cells.insert((r, 9), cell);
    }
    wb.sheets[0].name = "S".into();
    wb.defined_names.push(DefinedName {
        name: "Twice".into(),
        formula: "SUM(S!$A$4:$A$9)*2+ROW()".into(),
        ..DefinedName::default()
    });
    let own = bo_xlsx::write_xlsx(&wb).unwrap();

    let mut compared = 0;
    let mut wrong = Vec::new();
    for (name, bytes) in corpus.chain([
        ("many formulas".to_owned(), many_formulas()),
        ("places".to_owned(), own),
    ]) {
        let mut e = open(&bytes);
        let sheets: Vec<String> = (e.workbook().unwrap().sheets.iter())
            .map(|s| s.name.clone())
            .collect();
        for s in 0..sheets.len() {
            let mut check = |e: &SheetEngine, what: &str| {
                let now = cells(e);
                let again = cells(&open(&bo_xlsx::write_xlsx(e.workbook().unwrap()).unwrap()));
                let volatile = calling(&now, &sheets, VOLATILE);
                let kept = |c: &Cells| -> Cells {
                    (c.iter().filter(|(k, _)| !volatile.contains(k)))
                        .map(|(k, v)| (*k, v.clone()))
                        .collect()
                };
                compared += 1;
                let changed = differences(&kept(&now), &kept(&again));
                if !changed.is_empty() {
                    wrong.push(format!("{name} sheet {s} {what}: {changed:?}"));
                }
            };
            let mut done = 0;
            for (rows, at, count, delete) in [
                (true, 4, 2, false),
                (true, 6, 1, true),
                (true, 0, 1, true),
                (false, 1, 1, true),
                (false, 2, 1, false),
            ] {
                if e.structural(s, rows, at, count, delete).is_ok() {
                    done += 1;
                    check(
                        &e,
                        &format!("rows {rows} at {at} count {count} delete {delete}"),
                    );
                }
            }
            for i in 0..done {
                assert!(e.undo().unwrap());
                check(&e, &format!("undo {i}"));
            }
            if done > 0 {
                assert!(e.redo().unwrap());
                check(&e, "redo");
                assert!(e.undo().unwrap());
            }
        }
    }
    assert!(compared > 100, "{compared}");
    assert!(
        wrong.is_empty(),
        "{} of {compared}\n{}",
        wrong.len(),
        wrong[..wrong.len().min(60)].join("\n")
    );
}
