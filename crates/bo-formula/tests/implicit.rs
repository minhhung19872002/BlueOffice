//! Formulas of files without spilling results: `@` where one cell of a range is meant.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_formula::{Ranges, Saved, Value, Workbook};

const NAMES: [(&str, &str); 9] = [
    ("Vert", "Sheet1!$A$1:$A$5"),
    ("Rate", "Sheet1!$B$1"),
    ("Const", "5"),
    ("ConstArr", "{1;2;3}"),
    ("Formu", "Sheet1!$A$1*2"),
    ("Block", "Sheet1!$A$1:$B$5"),
    ("VertX", "Sheet1!$A$1:$A$5*2"),
    ("Dyn", "OFFSET(Sheet1!$A$1,0,0,5,1)"),
    ("Other", "Vert"),
];

fn ranges() -> Ranges {
    Ranges::new(NAMES)
}

fn book() -> Workbook {
    let mut wb = Workbook::with_sheets(&["Sheet1", "Sheet2"]);
    for i in 0..5u32 {
        let n = f64::from(i + 1);
        wb.set_value(0, i, 0, Value::Number(n));
        wb.set_value(0, i, 1, Value::Number(n * 10.0));
        wb.set_value(1, i, 0, Value::Number(n * 100.0));
    }
    for c in 2..6u32 {
        wb.set_value(0, 2, c, Value::Number(f64::from(c + 1) * 7.0));
    }
    for (r, c, n) in [
        (0, 10, 5),
        (1, 10, 0),
        (3, 10, 7),
        (1, 11, 22),
        (2, 11, 33),
        (3, 11, 44),
    ] {
        wb.set_value(0, r, c, Value::Number(f64::from(n)));
    }
    wb.set_formula(0, 0, 11, "1").unwrap();
    for (n, f) in NAMES {
        wb.define_name(n, None, f).unwrap();
    }
    wb
}

fn text(v: &Value) -> String {
    match v {
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Text(t) => String::clone(t),
        Value::Error(e) => e.as_str().into(),
        Value::Empty => "0".into(),
        v => format!("{v:?}"),
    }
}

/// A formula of an old file gives what the reference application calculates for it.
#[test]
fn old_formulas_give_the_values_of_the_reference() {
    let ranges = ranges();
    let mut wrong = Vec::new();
    let mut wb = book();
    for line in include_str!("implicit_cases.txt").lines() {
        if line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let formula = &parts.next().unwrap()[1..];
        let shown = ranges.shown(formula).unwrap_or_else(|| formula.to_owned());
        for ((r, c), want) in [(2, 7), (7, 7), (11, 1)].into_iter().zip(parts) {
            wb.set_formula(0, r, c, &shown).unwrap();
            wb.recalculate();
            let got = text(&wb.value(0, r, c));
            // `N` and `T` of nothing.
            let got = if got.is_empty() { want.to_owned() } else { got };
            let same = match (got.parse::<f64>(), want.parse::<f64>()) {
                (Ok(a), Ok(b)) => (a - b).abs() <= 1e-9 * b.abs().max(1.0),
                _ => got == want,
            };
            if !same || wb.spill_range(0, r, c).is_some() {
                wrong.push(format!("{formula} -> {shown}: {got}, not {want}"));
            }
            wb.set_value(0, r, c, Value::Empty);
        }
        // Saved, it is the formula of the file again.
        match ranges.saved(&shown) {
            Saved::Same => assert_eq!(shown, formula),
            Saved::Plain(t) => {
                assert_eq!(ranges.shown(&t).as_deref(), Some(&*shown), "{formula}");
            }
            Saved::Spilling => wrong.push(format!("{shown} is saved as an array")),
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_operator_stands_where_several_cells_could_come() {
    let ranges = ranges();
    for (file, shown) in [
        ("A1:A5", "@A1:A5"),
        ("A:A*2", "@A:A*2"),
        ("Vert+Rate", "@Vert+Rate"),
        ("Other", "@Other"),
        ("LEN(A1:A5)", "LEN(@A1:A5)"),
        ("VLOOKUP(A:A,B:C,2,FALSE)", "VLOOKUP(@A:A,B:C,2,FALSE)"),
        ("SUM(A1:A5*B1:B5)", "SUM(@A1:A5*@B1:B5)"),
        (
            "INDEX(A1:A5,MATCH(3,B1:B5,0))",
            "@INDEX(A1:A5,MATCH(3,B1:B5,0))",
        ),
        ("OFFSET(A1,1,0)", "@OFFSET(A1,1,0)"),
        ("IF(A1>0,Vert,0)", "IF(A1>0,@Vert,0)"),
        ("Sales[Net]*2", "@Sales[Net]*2"),
        ("LEN({\"a\",\"bb\"})", "@LEN({\"a\",\"bb\"})"),
    ] {
        assert_eq!(ranges.shown(file).as_deref(), Some(shown), "{file}");
        assert_eq!(ranges.saved(shown), Saved::Plain(file.into()), "{shown}");
    }
    for same in [
        "SUM(A1:A5)",
        "SUMPRODUCT(A1:A5*B1:B5)",
        "SUMPRODUCT(1/COUNTIF(A1:A5,A1:A5))",
        "Rate*2",
        "Unknown*2",
        "Sales[[#This Row],[Net]]*2",
        "INDEX(A1:B5,2,1)",
        "SUM(OFFSET(A1,0,0,5,1))",
        "ROW()",
        "SUMIFS(B:B,A:A,A3)",
        "LOOKUP(2,1/(A1:A5>2),B1:B5)",
        "1+",
    ] {
        assert_eq!(ranges.shown(same), None, "{same}");
        assert_eq!(ranges.saved(same), Saved::Same, "{same}");
    }
}

/// What spills, or works on whole ranges, is not saved as an ordinary formula.
#[test]
fn formulas_on_whole_ranges_are_saved_as_arrays() {
    let ranges = ranges();
    for f in [
        "A1:A5",
        "SUM(A1:A5*B1:B5)",
        "SUM(@A1:A5*B1:B5)",
        "INDEX(A1:A5,A7)",
        "@Rate",
        "MAX(IF(A1:A5>2,B1:B5))",
    ] {
        assert_eq!(ranges.saved(f), Saved::Spilling, "{f}");
    }
}
