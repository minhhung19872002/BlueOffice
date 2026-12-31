//! The fast paths of recalculation give the general evaluator's results: plain arithmetic
//! programs (`simple.rs`), the cached evaluation order of a repeated edit, the column
//! cell store.

use bo_formula::{CellId, ErrorKind, Value, Workbook};

fn num(n: f64) -> Value {
    Value::Number(n)
}

#[test]
fn arithmetic_programs_match_the_evaluator() {
    let mut wb = Workbook::with_sheets(&["S"]);
    let f = |wb: &mut Workbook, a1: &str, input: &str| wb.set_a1(0, a1, input).expect("input");
    f(&mut wb, "A1", "abc");
    wb.set_value(0, 1, 0, Value::Text("3".into()));
    f(&mut wb, "A3", "TRUE");
    f(&mut wb, "A4", "#N/A");
    f(&mut wb, "A6", "=SEQUENCE(3)");
    f(&mut wb, "B1", "=A1*2");
    f(&mut wb, "B2", "=A2*2");
    f(&mut wb, "B3", "=A3*2");
    f(&mut wb, "B4", "=A4*2");
    f(&mut wb, "B5", "=A5*2+1");
    f(&mut wb, "B6", "=A7*10");
    f(&mut wb, "B7", "=1/A5");
    f(&mut wb, "B8", "=-(A5)%");
    f(&mut wb, "B9", "=1E308*10-1");
    f(&mut wb, "B10", "=B10+1");
    f(&mut wb, "B11", "=B3/4%");
    wb.recalculate();
    let v = |wb: &Workbook, a1: &str| wb.value_a1(0, a1);
    assert_eq!(v(&wb, "B1"), Value::Error(ErrorKind::Value));
    assert_eq!(v(&wb, "B2"), num(6.0));
    assert_eq!(v(&wb, "B3"), num(2.0));
    assert_eq!(v(&wb, "B4"), Value::Error(ErrorKind::NA));
    assert_eq!(v(&wb, "B5"), num(1.0));
    assert_eq!(v(&wb, "B6"), num(20.0));
    assert_eq!(v(&wb, "B7"), Value::Error(ErrorKind::Div0));
    assert_eq!(v(&wb, "B8"), num(0.0));
    assert_eq!(v(&wb, "B9"), Value::Error(ErrorKind::Num));
    assert_eq!(v(&wb, "B10"), num(0.0));
    assert_eq!(v(&wb, "B11"), num(50.0));
    // Spilled values change: the reader follows.
    f(&mut wb, "A6", "=SEQUENCE(3,1,5)");
    wb.recalculate();
    assert_eq!(v(&wb, "B6"), num(60.0));
}

#[test]
fn a_repeated_edit_follows_formula_changes() {
    let mut wb = Workbook::with_sheets(&["S"]);
    wb.set_value(0, 0, 3, 1.0);
    for r in 0..3000u32 {
        wb.set_value(0, r, 0, f64::from(r));
        wb.set_formula(0, r, 1, &format!("=A{}*2+$D$1", r + 1))
            .expect("formula");
    }
    wb.recalculate();
    for i in 0..3 {
        wb.set_value(0, 0, 3, f64::from(i * 10));
        wb.recalculate();
        assert_eq!(wb.last_recalculated().len(), 3000);
        assert_eq!(wb.value(0, 2999, 1), num(2.0 * 2999.0 + f64::from(i * 10)));
    }
    // One formula stops reading D1, another starts: the next edit of D1 sees both.
    wb.set_formula(0, 5, 1, "=A6*3").expect("formula");
    wb.set_formula(0, 0, 4, "=$D$1-1").expect("formula");
    wb.recalculate();
    wb.set_value(0, 0, 3, 100.0);
    wb.recalculate();
    assert_eq!(wb.last_recalculated().len(), 3000);
    assert_eq!(wb.value(0, 5, 1), num(15.0));
    assert_eq!(wb.value(0, 0, 4), num(99.0));
    assert_eq!(wb.value(0, 6, 1), num(112.0));
    // Removing the input's readers.
    for r in 0..3000u32 {
        wb.clear(0, r, 1);
    }
    wb.recalculate();
    wb.set_value(0, 0, 3, 7.0);
    wb.recalculate();
    assert_eq!(wb.last_recalculated().len(), 1);
    assert_eq!(wb.value(0, 0, 4), num(6.0));
}

#[test]
fn far_apart_cells_and_structural_changes() {
    let mut wb = Workbook::with_sheets(&["S"]);
    wb.set_value(0, 999_999, 16_383, 4.0);
    wb.set_value(0, 300, 2, 3.0);
    wb.set_formula(0, 0, 0, "=XFD1000000*C301")
        .expect("formula");
    wb.recalculate();
    assert_eq!(wb.value(0, 0, 0), num(12.0));
    wb.apply_structural_change(
        0,
        bo_formula::StructuralChange::InsertRows { at: 100, count: 2 },
    );
    wb.recalculate();
    assert_eq!(wb.value(0, 302, 2), num(3.0));
    assert_eq!(wb.formula(0, 0, 0), Some("=XFD1000002*C303"));
    wb.set_value(0, 302, 2, 5.0);
    wb.recalculate();
    assert_eq!(wb.value(0, 0, 0), num(20.0));
}

/// ECMA-376 Part 1, §18.17.7 COUNTIF, SUMIF, SUMIFS: the first search of a range compares cell by
/// cell, the later ones of the same pass use an index. All give the same.
#[test]
fn repeated_criteria_on_one_range() {
    /// Whether a row has what the criterion asks for.
    type Fits = fn(u32) -> bool;
    const ROWS: u32 = 600;
    let criteria: [(&str, Fits); 7] = [
        ("\"HUE\"", |r| r % 6 == 0 || r % 6 == 1),
        ("\"h*\"", |r| r % 6 == 0 || r % 6 == 1 || r % 6 == 2),
        ("5", |r| r % 6 == 3),
        ("\"5\"", |r| r % 6 == 3),
        ("TRUE", |r| r % 6 == 4),
        ("\"\"", |r| r % 6 == 5),
        ("\"<>hue\"", |r| r % 6 > 1),
    ];
    let mut wb = Workbook::new();
    let s = wb.add_sheet("S");
    for r in 0..ROWS {
        match r % 6 {
            0 => wb.set_value(s, r, 0, "Hue"),
            1 => wb.set_value(s, r, 0, "hue"),
            2 => wb.set_value(s, r, 0, "Hanoi"),
            3 => wb.set_value(s, r, 0, 5.0),
            4 => wb.set_value(s, r, 0, true),
            _ => {}
        }
        wb.set_value(s, r, 1, f64::from(r));
        wb.set_value(s, r, 2, f64::from(r % 2));
    }
    // Formulas of every kind twice, so that each criterion meets the index.
    for (i, (c, _)) in criteria.iter().enumerate() {
        for twice in 0..2 {
            let row = 2 * i as u32 + twice;
            for (col, f) in [
                format!("COUNTIF($A$1:$A$600,{c})"),
                format!("SUMIF($A$1:$A$600,{c},$B$1:$B$600)"),
                format!("SUMIFS($B$1:$B$600,$C$1:$C$600,1,$A$1:$A$600,{c})"),
            ]
            .iter()
            .enumerate()
            {
                wb.set_formula(s, row, 5 + col as u32, f).unwrap();
            }
        }
    }
    let check = |wb: &Workbook, last: f64| {
        for (i, (c, fits)) in criteria.iter().enumerate() {
            let rows: Vec<u32> = (0..ROWS).filter(|r| fits(*r)).collect();
            let value = |r: &u32| if *r == 599 { last } else { f64::from(*r) };
            let expected = [
                rows.len() as f64,
                rows.iter().map(value).sum(),
                rows.iter().filter(|r| **r % 2 == 1).map(value).sum(),
            ];
            for twice in 0..2 {
                for (col, e) in expected.iter().enumerate() {
                    let got = wb.value(s, 2 * i as u32 + twice, 5 + col as u32);
                    assert_eq!(got, Value::Number(*e), "{c}, formula {col}");
                }
            }
        }
    };
    wb.recalculate();
    check(&wb, 599.0);
    // The index does not outlive the pass.
    wb.set_value(s, 599, 1, 1000.0);
    wb.recalculate();
    check(&wb, 1000.0);
}

/// One value with other inputs costs what that cell reads; the rest waits.
#[test]
fn value_for_one_cell() {
    let mut wb = Workbook::with_sheets(&["S"]);
    let f = |wb: &mut Workbook, a1: &str, input: &str| wb.set_a1(0, a1, input).expect("input");
    f(&mut wb, "A1", "1");
    f(&mut wb, "A2", "=A1*10");
    f(&mut wb, "A3", "=A2+A1");
    f(&mut wb, "A4", "=INDIRECT(\"A\"&3)");
    f(&mut wb, "A5", "=SUM(SEQUENCE(A1))+SUM(D1#)");
    f(&mut wb, "D1", "=SEQUENCE(A1)");
    for r in 0..200 {
        wb.set_formula(0, r, 1, "$A$1+ROW()").expect("formula");
    }
    wb.recalculate();
    for n in [2.0, 3.0, 4.0] {
        wb.set_value(0, 0, 0, n);
        assert_eq!(wb.value_for(0, 2, 0), num(n * 11.0));
        assert_eq!(wb.last_recalc_evaluations(), 2, "A2 and A3");
        assert_eq!(wb.value(0, 0, 1), num(2.0), "not asked for");
    }
    // What INDIRECT asks for is calculated on the way; arrays that grow, too.
    wb.set_value(0, 0, 0, 5.0);
    assert_eq!(wb.value_for(0, 3, 0), num(55.0));
    wb.set_value(0, 0, 0, 6.0);
    assert_eq!(wb.value_for(0, 4, 0), num(42.0));
    wb.set_value(0, 0, 0, 7.0);
    assert_eq!(wb.value_for(0, 6, 5), Value::Empty, "an empty cell");
    wb.recalculate();
    assert_eq!(wb.value(0, 2, 0), num(77.0));
    assert_eq!(wb.value(0, 3, 0), num(77.0));
    assert_eq!(wb.value(0, 199, 1), num(207.0));
    assert_eq!(wb.value(0, 6, 3), num(7.0));
}

/// Cells of a range that several formulas read have one list of readers; one of the cells is in
/// a circle with one of the readers.
#[test]
fn many_readers_of_one_range() {
    let mut wb = Workbook::with_sheets(&["S"]);
    let set = |wb: &mut Workbook, r: u32, c: u32, f: &str| {
        wb.set_formula(0, r, c, f).expect("formula");
    };
    wb.set_value(0, 0, 9, 1.0);
    for r in 0..300 {
        set(&mut wb, r, 0, &format!("$J$1*{}", r + 1));
    }
    for r in 0..6 {
        set(&mut wb, r, 2, "SUM($A$1:$A$300)");
        // Ready only after its sum, though it reads the range, too.
        set(&mut wb, r, 1, &format!("SUM($A$1:$A$300)+C{}", r + 1));
    }
    set(&mut wb, 6, 0, "C1*0+5");
    let all = 300.0 * 301.0 / 2.0 - 7.0;
    for x in [1.0, 2.0] {
        wb.set_value(0, 0, 9, x);
        wb.recalculate();
        assert_eq!(wb.circular_references().len(), 2, "A7 and C1");
        assert_eq!(wb.value(0, 0, 2), num(0.0));
        assert_eq!(wb.value(0, 0, 1), num(all * x));
        for r in 1..6 {
            assert_eq!(wb.value(0, r, 2), num(all * x), "C{}", r + 1);
            assert_eq!(wb.value(0, r, 1), num(all * x * 2.0), "B{}", r + 1);
        }
    }
    // Without the circle.
    wb.set_value(0, 6, 0, 0.0);
    wb.recalculate();
    assert_eq!(wb.circular_references(), [] as [CellId; 0]);
    assert_eq!(wb.value(0, 0, 1), num(all * 4.0));
}
