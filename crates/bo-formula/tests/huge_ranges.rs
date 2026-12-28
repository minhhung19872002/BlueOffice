//! Formulas over (nearly) the whole grid of 2^34 cells: found by fuzzing, they asked for
//! 512 GiB and ended the program, or visited every blank cell.
#![allow(clippy::unwrap_used)]

use bo_formula::{ErrorKind, Value, Workbook};

/// Results on a second sheet of formulas about `S`, whose first and last cells are used.
fn eval(formulas: &[&str]) -> Vec<Value> {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    wb.set_value(s, 0, 0, Value::Number(2.0));
    wb.set_value(s, 1_048_575, 16_383, Value::Number(3.0));
    wb.set_value(s, 7, 7, Value::Text(String::new()));
    let q = wb.add_sheet("Q");
    formulas
        .iter()
        .map(|f| {
            wb.set_formula(q, 0, 0, f).unwrap();
            wb.recalculate();
            wb.value(q, 0, 0)
        })
        .collect()
}

#[test]
fn aggregates_of_the_whole_grid_visit_the_used_cells() {
    let n = Value::Number;
    let got = eval(&[
        "SUM(S!A1:XFD1048576)",
        "SUM(S!A:XFD,1)",
        "COUNT(S!A:XFD)",
        "COUNTA(S!A:XFD)",
        "COUNTBLANK(S!A:XFD)",
        "MAX(S!A:XFD)",
        "AVERAGE(S!A:XFD)",
        "SUBTOTAL(9,S!A:XFD)",
        "AND(S!A:XFD)",
    ]);
    let grid = 1_048_576.0 * 16_384.0;
    let want = [
        n(5.0),
        n(6.0),
        n(2.0),
        n(3.0),
        n(grid - 2.0),
        n(3.0),
        n(2.5),
        n(5.0),
        Value::Bool(true),
    ];
    assert_eq!(got, want);
}

/// Spilled cells are cells of a large area too.
#[test]
fn aggregates_see_spilled_cells() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    wb.set_value(s, 1_048_575, 16_383, Value::Number(3.0));
    wb.set_formula(s, 0, 0, "SEQUENCE(4)").unwrap();
    let q = wb.add_sheet("Q");
    wb.set_formula(q, 0, 0, "SUM(S!A:XFD)").unwrap();
    wb.recalculate();
    assert_eq!(wb.value(q, 0, 0), Value::Number(13.0));
}

#[test]
fn arrays_as_large_as_the_grid_are_an_error() {
    let formulas = [
        "S!A1:XFD1048576+1",
        "SUMPRODUCT(S!A:XFD*1)",
        "COUNTIF(S!A:XFD,1)",
        "TRANSPOSE(S!A:XFD)",
        "CONCAT(S!A:XFD)",
        "INDEX(S!A:XFD,1,1)",
        "ROW(S!A1:A1048576)*COLUMN(S!A1:XFD1)",
        "TEXT(ROW(S!A1:A1048576),COLUMN(S!A1:XFD1))",
        "MAP(ROW(S!A1:A1048576),COLUMN(S!A1:XFD1),LAMBDA(a,b,1))",
        "HSTACK(S!A1:A1048576,S!A1:XFD1)",
        "VSTACK(S!A1:XFD1,S!A1:A1048576)",
        "MMULT(ROW(S!A1:A1048576),COLUMN(S!A1:XFD1))",
        "WRAPROWS({1,2},1E+15)",
        "CHOOSECOLS(S!A1:B1048576,SEQUENCE(1000,1,1,0))",
    ];
    for (f, v) in formulas.iter().zip(eval(&formulas)) {
        assert_eq!(v, Value::Error(ErrorKind::Num), "{f}");
    }
}

/// An array formula entered over the whole sheet (`ref` / `ss:ArrayRange` of a damaged file).
#[test]
fn an_array_formula_over_the_whole_sheet_is_an_error() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    wb.set_array_formula(s, 0, 0, "1+1", 1_048_576, 16_384)
        .unwrap();
    wb.recalculate();
    assert_eq!(wb.value(s, 0, 0), Value::Error(ErrorKind::Num));
    wb.set_array_formula(s, 0, 0, "1+1", 3, 2).unwrap();
    wb.recalculate();
    assert_eq!(wb.value(s, 2, 1), Value::Number(2.0));
}

/// Large array formulas entered over the same cells: the first one keeps its range.
#[test]
fn large_array_formulas_do_not_overlap() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    for r in 0..3 {
        wb.set_array_formula(s, r, 0, "1+1", 70_000, 1).unwrap();
        wb.set_array_formula(s, r, 5, "1+1", 4, 2).unwrap();
    }
    wb.recalculate();
    let column = |c: u32| [0, 1, 2].map(|r| wb.value(s, r, c));
    let errors = column(0)
        .iter()
        .filter(|v| **v == Value::Error(ErrorKind::Num))
        .count();
    assert_eq!(errors, 2);
    assert_eq!(column(5), [2.0; 3].map(Value::Number));
}

/// A large array formula that reads its own cells is a circular reference: 0 without
/// iteration, and all the rounds asked for with it.
#[test]
fn a_large_array_formula_in_a_circle() {
    let book = |iterative, reads: &str| {
        let mut wb = Workbook::new();
        let s = wb.add_sheet("S");
        wb.set_iterative(iterative);
        wb.set_formula(s, 0, 5, reads).unwrap();
        wb.set_array_formula(s, 0, 0, "F1+1", 70_000, 1).unwrap();
        wb.set_formula(s, 0, 6, "A60000*2").unwrap();
        wb.recalculate();
        assert_eq!(wb.circular_references().len(), 2, "{reads}");
        assert!(!wb.iteration_cut_short());
        [(69_999, 0), (0, 5), (0, 6)].map(|(r, c)| wb.value(s, r, c))
    };
    let some = |max_iterations| {
        Some(bo_formula::IterativeConfig {
            max_iterations,
            max_change: 0.001,
        })
    };
    // Through the first cell of the array or only through another one.
    for reads in ["MAX(A:A)", "A500"] {
        assert_eq!(book(None, reads), [0.0; 3].map(Value::Number), "{reads}");
        for n in [1, 7] {
            let [last, _, reader] = book(some(n), reads);
            let Value::Number(rounds) = last else {
                panic!("{last:?}");
            };
            // One more or less for the order within a round.
            assert!(
                (rounds - f64::from(n)).abs() <= 1.0,
                "{reads} {n}: {rounds}"
            );
            assert_eq!(reader, Value::Number(rounds * 2.0));
        }
    }
}

/// Iteration that fills far too many cells ends, and that is told.
#[test]
#[ignore = "fills 134 million cells"]
fn iteration_of_a_huge_array_is_cut_short() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    wb.set_iterative(Some(bo_formula::IterativeConfig {
        max_iterations: 32_767,
        max_change: 0.001,
    }));
    wb.set_array_formula(s, 0, 0, "A5+1", 1_048_576, 4).unwrap();
    wb.recalculate();
    assert!(wb.iteration_cut_short());
    let Value::Number(n) = wb.value(s, 0, 0) else {
        panic!("a number");
    };
    assert!((20.0..40.0).contains(&n), "{n}");
    wb.set_array_formula(s, 0, 0, "1+1", 2, 1).unwrap();
    wb.recalculate();
    assert!(!wb.iteration_cut_short());
}

/// Many formulas about the whole sheet share the list of its cells; the values are those of
/// the pass, also of cells calculated after the list was made.
#[test]
fn many_sums_of_the_whole_grid() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    let q = wb.add_sheet("Q");
    wb.set_value(s, 1_048_575, 16_383, Value::Number(3.0));
    wb.set_formula(s, 0, 0, "SEQUENCE(20000)*A1048576").unwrap();
    wb.set_value(s, 1_048_575, 0, Value::Number(1.0));
    wb.set_formula(s, 0, 2, "A1048576*7").unwrap();
    for r in 0..200 {
        wb.set_formula(q, r, 0, "SUM(S!1:1048576)").unwrap();
        // Known only when it is calculated: it reads cells that wait.
        wb.set_formula(q, r, 1, "SUM(INDIRECT(\"S!1:1048576\"))")
            .unwrap();
    }
    let sum = 20_000.0 * 20_001.0 / 2.0;
    let started = std::time::Instant::now();
    for x in [1.0, 2.0] {
        wb.set_value(s, 1_048_575, 0, Value::Number(x));
        wb.recalculate();
        let want = Value::Number(sum * x + x + 7.0 * x + 3.0);
        for r in [0, 1, 199] {
            assert_eq!(wb.value(q, r, 0), want);
            assert_eq!(wb.value(q, r, 1), want);
        }
    }
    let took = started.elapsed().as_secs();
    assert!(took < 30, "{took} s");
}

/// Sums of the whole sheet in a circle count the cells of the circle as they are now, those of
/// an array formula too, and cost little per round.
#[test]
fn sums_of_the_whole_grid_in_a_circle() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    wb.set_iterative(Some(bo_formula::IterativeConfig {
        max_iterations: 30,
        max_change: 0.001,
    }));
    // The array does not depend on the circle; it only makes the sheet large.
    wb.set_array_formula(s, 0, 9, "ROW(A1:A50000)*0", 50_000, 1)
        .unwrap();
    wb.set_value(s, 0, 0, Value::Number(8.0));
    wb.set_formula(s, 0, 1, "SUM(1:1048576)/4").unwrap();
    wb.set_array_formula(s, 0, 2, "B1/16", 3, 1).unwrap();
    let started = std::time::Instant::now();
    wb.recalculate();
    let Value::Number(x) = wb.value(s, 0, 1) else {
        panic!("a number");
    };
    // x = (8 + x + 3x/16) / 4
    assert!((x - 8.0 / (4.0 - 1.0 - 3.0 / 16.0)).abs() < 0.01, "{x}");
    let took = started.elapsed().as_secs();
    assert!(took < 20, "{took} s");
}

/// Large areas with few cells, among them results of arrays and cells that wait, are not read
/// cell by cell; blank cells count where a function counts them.
#[test]
fn many_sums_of_a_large_area_with_few_cells() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    let q = wb.add_sheet("Q");
    // Rows 1 to 1000 of all columns: 16 million cells.
    wb.set_value(s, 999, 16_383, Value::Number(3.0));
    wb.set_formula(s, 0, 0, "SEQUENCE(50)*XFD1000").unwrap();
    wb.set_formula(s, 0, 2, "XFD1000&\"\"").unwrap();
    for (c, f) in ["SUM", "COUNT", "COUNTA", "COUNTBLANK", "MAX"]
        .iter()
        .enumerate()
    {
        for r in 0..40 {
            wb.set_formula(q, r, c as u32, &format!("{f}(S!A1:XFD1000)"))
                .unwrap();
        }
    }
    wb.set_formula(q, 50, 0, "AND(S!1:1000)").unwrap();
    let started = std::time::Instant::now();
    for x in [3.0, 5.0] {
        wb.set_value(s, 999, 16_383, Value::Number(x));
        wb.recalculate();
        let all = 16_384.0 * 1000.0;
        let want = [1275.0 * x + x, 51.0, 52.0, all - 52.0, 50.0 * x];
        for (c, want) in want.into_iter().enumerate() {
            assert_eq!(wb.value(q, 39, c as u32), Value::Number(want), "{c}");
        }
        assert_eq!(wb.value(q, 50, 0), Value::Bool(true));
    }
    let took = started.elapsed().as_secs();
    assert!(took < 30, "{took} s");
}

/// A whole column costs what its used rows cost, and its blank cells still count.
#[test]
fn whole_columns_of_a_small_sheet() {
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    let q = wb.add_sheet("Q");
    wb.set_value(q, 5000, 0, Value::Number(6.0));
    for r in 0..100 {
        wb.set_value(s, r, 0, Value::Text(format!("k{}", r % 5)));
        wb.set_value(s, r, 1, Value::Number(f64::from(r)));
    }
    let n = |x: f64| Value::Number(x);
    let rows = 1_048_576.0;
    let want = [
        ("SUMIF(A:A,\"k1\",B:B)", n(970.0)),
        ("SUMIFS(B:B,A:A,\"k*\",B:B,\">90\")", n(855.0)),
        ("AVERAGEIF(A:A,\"k2\",B:B)", n(49.5)),
        ("COUNTIFS(A:A,\"k3\",B:B,\"<50\")", n(10.0)),
        ("COUNTIF(A:A,\"\")", n(rows - 100.0)),
        ("COUNTIF(A:A,\"<>k1\")", n(rows - 20.0)),
        ("COUNTIFS(A:A,\"\",B:B,\"\")", n(rows - 100.0)),
        ("SUMPRODUCT(--(A:A=\"\"))", n(rows - 100.0)),
        ("SUMPRODUCT((A:A=\"k4\")*B:B)", n(1030.0)),
        ("INDEX(B:B,MATCH(\"k4\",A:A,0))", n(4.0)),
        ("INDEX(B:B,5000)", n(0.0)),
        ("ROWS(INDEX(A:A,0))", n(rows)),
        ("XMATCH(\"k0\",A:A,0,-1)", n(96.0)),
        ("MATCH(55.5,B:B)", n(56.0)),
        ("MATCH(\"*3\",A:A,0)", n(4.0)),
        ("XLOOKUP(\"k3\",A:A,B:B)", n(3.0)),
        ("XLOOKUP(\"none\",A:A,B:B,7)", n(7.0)),
        ("XLOOKUP(99,B:B,Q!A:A)", n(0.0)),
        ("LOOKUP(1000,B:B,Q!A:A)&\"|\"", Value::Text("|".into())),
        ("VLOOKUP(50,B1:B1048576,1,FALSE)", n(50.0)),
        ("SUMIF(A:A,\"\",Q!A:A)", n(6.0)),
        ("SUMIF(A:A,\"<>k1\",Q!A:A)", n(6.0)),
        ("COUNTIFS(A:A,\"\",Q!A:A,6)", n(1.0)),
        ("COUNTIFS(Q!A:A,\"\",A:A,\"k1\")", n(20.0)),
        ("COUNTIF(A50:A100000,\"\")", n(99_900.0)),
        ("AVERAGEIFS(Q!A:A,A:A,\"\")", n(6.0)),
        ("MAXIFS(B:B,A:A,\"<>k4\")", n(98.0)),
        ("COUNTIF(E:E,\"\")", n(rows)),
    ];
    for (r, (f, _)) in want.iter().enumerate() {
        wb.set_formula(s, r as u32, 5, f).unwrap();
    }
    wb.recalculate();
    for (r, (f, v)) in want.iter().enumerate() {
        assert_eq!(&wb.value(s, r as u32, 5), v, "{f}");
    }
    // A cell far below moves the end of the used rows, an edit there counts.
    wb.set_value(s, 900_000, 0, Value::Text("k1".into()));
    wb.set_value(s, 900_000, 1, n(5.0));
    wb.recalculate();
    assert_eq!(wb.value(s, 0, 5), n(975.0));
    assert_eq!(wb.value(s, 4, 5), n(rows - 101.0));
}
