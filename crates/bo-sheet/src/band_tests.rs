//! Inserted and deleted cells: what sits on the moving cells goes with them.

use super::{Blocked, Shift};
use crate::calc::FormulaAdjuster;
use crate::formula::BoFormula;
use crate::ops::{delete_rows, insert_rows, shift_cells, EditError};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, CfRule, Comment, ConditionalFormat, DataValidation,
    Formula, FormulaKind, Hyperlink, Table, TableColumn, ThreadedComment, Workbook,
};

fn r(s: &str) -> CellRange {
    CellRange::parse(s).unwrap()
}

fn text(v: &[CellRange]) -> String {
    let v: Vec<String> = v.iter().map(ToString::to_string).collect();
    v.join(" ")
}

fn adj() -> impl FormulaAdjuster {
    BoFormula::default()
}

fn rule(sqref: &str, formula: &str) -> ConditionalFormat {
    ConditionalFormat {
        sqref: sqref.split(' ').map(r).collect(),
        rules: vec![CfRule {
            kind: "expression".into(),
            formulas: vec![formula.into()],
            ..CfRule::default()
        }],
        ..ConditionalFormat::default()
    }
}

fn after(sqref: &str, formula: &str, change: &dyn Fn(&mut Workbook)) -> (String, String) {
    let mut wb = Workbook::new();
    wb.sheets[0].conditional_formats.push(rule(sqref, formula));
    change(&mut wb);
    match wb.sheets[0].conditional_formats.first() {
        Some(c) => (text(&c.sqref), c.rules[0].formulas[0].clone()),
        None => (String::new(), String::new()),
    }
}

#[test]
fn a_range_reaching_out_of_the_band_is_split() {
    let insert = Shift::cells(r("B3:B4"), true, true);
    assert_eq!(text(&insert.parts(r("A1:C5"))), "A1:A5 B1:B7 C1:C5");
    assert_eq!(text(&insert.parts(r("B5"))), "B7");
    assert_eq!(text(&insert.parts(r("C5"))), "C5");
    // Above the change, and a whole column: nothing to split.
    assert_eq!(text(&insert.parts(r("A1:C2"))), "A1:C2");
    assert_eq!(text(&insert.parts(r("A1:C1048576"))), "A1:C1048576");
    let delete = Shift::cells(r("B3:C3"), false, false);
    assert_eq!(text(&delete.parts(r("A2:D4"))), "A2:D2 A3:B3 A4:D4");
}

// source: ECMA-376 Part 1, §18.3.1.10 cfRule (relative to the first cell)
#[test]
fn rules_keep_reading_their_own_row() {
    let cells = |range: &'static str, down: bool, insert: bool| {
        move |wb: &mut Workbook| {
            shift_cells(wb, 0, r(range), down, insert, &adj()).unwrap();
        }
    };
    let got = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    // The first cell is deleted: the next one takes its place, reading the row it is on.
    let up = cells("D2:D3", true, false);
    assert_eq!(after("D2:D9", "D2>1", &up), got("D2:D7", "D2>1"));
    let row = |wb: &mut Workbook| delete_rows(wb, 0, 1, 2, &adj()).unwrap();
    assert_eq!(after("D2:D9", "$C2>1", &row), got("D2:D7", "$C2>1"));
    assert_eq!(after("D2:D3", "$C2>1", &row), got("", ""));
    let above = |wb: &mut Workbook| insert_rows(wb, 0, 0, 1, &adj()).unwrap();
    assert_eq!(after("D2:D9", "$C2>1", &above), got("D3:D10", "$C3>1"));
    // The first cell moves with the band; the rest of the range stays.
    let down = cells("D1:D1", true, true);
    assert_eq!(after("D2:E9", "D2>1", &down), got("D3:D10 E2:E9", "D3>1"));
}

#[test]
fn what_sits_on_the_cells_moves_with_them() {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    for row in [1, 5] {
        ws.threaded_comments.push(ThreadedComment {
            cell: CellRef::new(row, 1),
            text: row.to_string(),
            ..ThreadedComment::default()
        });
        ws.comments.push(Comment {
            cell: CellRef::new(row, 2),
            ..Comment::default()
        });
    }
    ws.hyperlinks.push(Hyperlink {
        range: r("B6"),
        ..Hyperlink::default()
    });
    ws.data_validations.push(DataValidation {
        sqref: vec![r("B4:B8")],
        ..DataValidation::default()
    });
    ws.tables.push(Table {
        name: "T".into(),
        range: r("B10:C12"),
        columns: vec![TableColumn::default(), TableColumn::default()],
        ..Table::default()
    });
    shift_cells(&mut wb, 0, r("B2:C3"), true, true, &adj()).unwrap();
    let ws = &wb.sheets[0];
    let cells: Vec<String> = (ws.threaded_comments.iter().map(|c| c.cell))
        .chain(ws.comments.iter().map(|c| c.cell))
        .map(|c| c.to_string())
        .collect();
    assert_eq!(cells, ["B4", "B8", "C4", "C8"]);
    assert_eq!(ws.hyperlinks[0].range, r("B8"));
    assert_eq!(text(&ws.data_validations[0].sqref), "B6:B10");
    assert_eq!(ws.tables[0].range, r("B12:C14"));
    // One column of the table alone does not move.
    let was = wb.clone();
    let err = shift_cells(&mut wb, 0, r("B2:B3"), true, true, &adj());
    assert_eq!(err, Err(EditError::Blocked(Blocked::Table)));
    assert_eq!(wb, was);
    // Below the table there is nothing to tear.
    shift_cells(&mut wb, 0, r("B15:B16"), true, true, &adj()).unwrap();
    assert_eq!(wb.sheets[0].tables[0].range, r("B12:C14"));
}

fn array(range: &str, dynamic: bool) -> Workbook {
    let mut wb = Workbook::new();
    let area = r(range);
    for row in area.first.row..=area.last.row {
        for col in area.first.col..=area.last.col {
            wb.sheets[0].set_cell(row, col, Cell::new(CellValue::Number(1.0)));
        }
    }
    let first = area.first;
    let mut cell = Cell::new(CellValue::Number(1.0));
    cell.formula = Some(
        Formula {
            kind: FormulaKind::Array {
                range: range.into(),
            },
            dynamic,
            ..Formula::normal("A1:A3*2")
        }
        .into(),
    );
    wb.sheets[0].set_cell(first.row, first.col, cell);
    wb
}

/// An array formula over several cells is changed whole: no cells go into it or out of it.
#[test]
fn an_entered_array_is_not_torn() {
    let blocked = |s: Shift, dynamic: bool| s.blocked(&array("B5:C7", dynamic).sheets[0]);
    let rows = |at: u32, n: u32, insert: bool| {
        Shift::from(crate::shift::RefShift::new(
            crate::calc::Dimension::Rows,
            at,
            n,
            insert,
        ))
    };
    let torn = Some(Blocked::Array);
    for (s, want) in [
        // The row of the formula, a row of results, all rows, rows above, a row inside.
        (rows(4, 1, false), torn),
        (rows(5, 1, false), torn),
        (rows(4, 3, false), None),
        (rows(0, 2, false), None),
        (rows(5, 1, true), torn),
        (rows(4, 1, true), None),
        // Cells above one of its two columns, and above both.
        (Shift::cells(r("B1"), true, true), torn),
        (Shift::cells(r("B1:C1"), true, true), None),
        (Shift::cells(r("B5:C7"), true, false), None),
        (Shift::cells(r("D5"), false, true), None),
    ] {
        assert_eq!(blocked(s, false), want, "{s:?}");
        assert_eq!(
            blocked(s, true),
            None,
            "a spilled one fills in again: {s:?}"
        );
    }
}
