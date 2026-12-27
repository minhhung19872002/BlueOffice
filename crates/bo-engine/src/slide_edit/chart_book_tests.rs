#![allow(clippy::unwrap_used)]

use super::super::chart::{plots_of, SeriesData};
use super::*;
use bo_model::sheet::{Cell, Table, TableColumn, Worksheet};

fn grid(cats: &[&str], series: &[(&str, &[f64])]) -> ChartData {
    ChartData {
        categories: cats.iter().map(|c| (*c).to_owned()).collect(),
        series: series
            .iter()
            .map(|(n, v)| SeriesData {
                name: (*n).to_owned(),
                values: v.iter().map(|v| Some(*v)).collect(),
            })
            .collect(),
    }
}

/// `Sheet1`: labels, prices, and prices with tax by formula; a total below; notes on `Notes`.
fn book(table: bool) -> Vec<u8> {
    let mut wb = Workbook::new();
    let mut ws = Worksheet::new("Sheet1");
    let text = |t: &str| Cell::new(CellValue::Text(t.into()));
    let number = |v: f64| Cell::new(CellValue::Number(v));
    for (c, t) in ["Item", "Price", "Tax"].iter().enumerate() {
        ws.set_cell(0, u32::try_from(c).unwrap(), text(t));
    }
    for (r, (t, v)) in (1..).zip([("a", 10.0), ("b", 20.0), ("c", 30.0)]) {
        ws.set_cell(r, 0, text(t));
        ws.set_cell(r, 1, number(v));
        ws.set_cell(r, 2, number(v * 2.0).with_formula(&format!("B{}*2", r + 1)));
    }
    if table {
        let column = |id: u32, name: &str| TableColumn {
            id,
            name: name.into(),
            ..TableColumn::default()
        };
        ws.tables = vec![Table {
            id: 1,
            name: "Table1".into(),
            display_name: "Table1".into(),
            range: CellRange::new(CellRef::new(0, 0), CellRef::new(3, 2)),
            columns: vec![column(1, "Item"), column(2, "Price"), column(3, "Tax")],
            ..Table::default()
        }];
    } else {
        ws.set_cell(5, 1, number(60.0).with_formula("SUM(B2:B4)"));
    }
    let mut notes = Worksheet::new("Notes");
    notes.set_cell(0, 0, text("keep me"));
    wb.sheets = vec![ws, notes];
    bo_xlsx::write_xlsx(&wb).unwrap()
}

fn chart(d: &ChartData) -> Chart {
    Chart {
        plots: plots_of("column", None, d).unwrap(),
        ..Chart::default()
    }
}

fn start() -> ChartData {
    grid(
        &["a", "b", "c"],
        &[("Price", &[10.0, 20.0, 30.0]), ("Tax", &[20.0, 40.0, 60.0])],
    )
}

/// The workbook and the chart after the grid became `d`.
fn change(book: &[u8], d: &ChartData) -> (Workbook, Chart) {
    let order: Vec<usize> = (0..d.series.len()).collect();
    let (bytes, c) = edited(book, &chart(&start()), &chart(d), d, &order).unwrap();
    (bo_xlsx::read_xlsx(&bytes).unwrap(), c)
}

fn number(wb: &Workbook, cell: &str) -> Option<f64> {
    match wb.sheets[0].cell_a1(cell)?.value {
        CellValue::Number(v) => Some(v),
        _ => None,
    }
}

#[test]
fn a_changed_value_leaves_formulas_and_other_sheets() {
    let mut d = start();
    d.series[0].values[1] = Some(25.0);
    let (wb, c) = change(&book(false), &d);
    assert_eq!(number(&wb, "B3"), Some(25.0));
    let tax = wb.sheets[0].cell_a1("C3").unwrap();
    assert_eq!(tax.formula.as_ref().unwrap().text, "B3*2");
    assert_eq!(tax.value, CellValue::Number(50.0));
    assert_eq!(number(&wb, "B6"), Some(65.0));
    assert_eq!(wb.sheets[1].name, "Notes");
    assert!(wb.sheets[1].cell_a1("A1").is_some());
    // The chart shows what the formula gives now.
    let s = &c.plots[0].series;
    assert_eq!(s[1].values, vec![Some(20.0), Some(50.0), Some(60.0)]);
    assert_eq!(s[1].val_ref.as_deref(), Some("Sheet1!$C$2:$C$4"));
}

#[test]
fn nothing_changed_writes_nothing() {
    let b = book(false);
    let (bytes, _) = edited(&b, &chart(&start()), &chart(&start()), &start(), &[0, 1]).unwrap();
    assert_eq!(bytes, b);
}

#[test]
fn a_longer_grid_goes_on_below_and_beside() {
    let d = grid(
        &["a", "b", "c", "2-1"],
        &[
            ("Price", &[10.0, 20.0, 30.0, 40.0]),
            ("Tax", &[20.0, 40.0, 60.0, 80.0]),
            ("More", &[1.0, 2.0, 3.0, 4.0]),
        ],
    );
    let (wb, c) = change(&book(true), &d);
    assert_eq!(number(&wb, "B5"), Some(40.0));
    assert_eq!(number(&wb, "D5"), Some(4.0));
    let label = wb.sheets[0].cell_a1("A5").unwrap().value.as_text();
    assert_eq!(label.as_deref(), Some("2-1"));
    let s = &c.plots[0].series;
    assert_eq!(s[2].name_ref.as_deref(), Some("Sheet1!$D$1"));
    assert_eq!(s[2].val_ref.as_deref(), Some("Sheet1!$D$2:$D$5"));
    assert_eq!(s[2].cat_ref.as_deref(), Some("Sheet1!$A$2:$A$5"));
    assert_eq!(s[2].categories, ["a", "b", "c", "2-1"]);
    // Each column of the table is named as its header.
    let t = &wb.sheets[0].tables[0];
    for (col, tc) in (t.range.first.col..).zip(&t.columns) {
        let head = wb.sheets[0].cell(t.range.first.row, col).unwrap();
        assert_eq!(head.value.as_text().as_deref(), Some(tc.name.as_str()));
    }
}

#[test]
fn a_new_name_renames_the_column_of_the_table() {
    let mut d = start();
    d.series[0].name = "2027".into();
    let (wb, c) = change(&book(true), &d);
    let head = wb.sheets[0].cell_a1("B1").unwrap();
    assert_eq!(head.value, CellValue::Text("2027".into()));
    assert_eq!(wb.sheets[0].tables[0].columns[1].name, "2027");
    assert_eq!(c.plots[0].series[0].name.as_deref(), Some("2027"));
}

#[test]
fn a_series_taken_out_leaves_the_other_where_it_is() {
    let d = grid(&["a", "b", "c"], &[("Tax", &[20.0, 40.0, 60.0])]);
    let (wb, c) = change(&book(true), &d);
    let s = &c.plots[0].series[0];
    assert_eq!(s.val_ref.as_deref(), Some("Sheet1!$C$2:$C$4"));
    // Its formulas need the cells of the other.
    assert!(wb.sheets[0].cell_a1("C2").unwrap().formula.is_some());
    assert_eq!(number(&wb, "B2"), Some(10.0));
    assert_eq!(s.values[0], Some(20.0));
}

#[test]
fn a_shorter_grid_empties_the_rows_it_lost() {
    let d = grid(
        &["a", "b"],
        &[("Price", &[10.0, 20.0]), ("Tax", &[20.0, 40.0])],
    );
    let (wb, c) = change(&book(false), &d);
    assert_eq!(number(&wb, "B4"), None);
    assert_eq!(number(&wb, "B6"), Some(30.0));
    assert_eq!(
        c.plots[0].series[0].val_ref.as_deref(),
        Some("Sheet1!$B$2:$B$3")
    );
}

#[test]
fn a_grid_that_would_run_over_other_cells_gets_a_sheet() {
    // Two more rows: the second one is the total.
    let d = grid(
        &["a", "b", "c", "d", "e"],
        &[
            ("Price", &[10.0, 20.0, 30.0, 40.0, 50.0]),
            ("Tax", &[20.0, 40.0, 60.0, 80.0, 100.0]),
        ],
    );
    let (wb, c) = change(&book(false), &d);
    assert_eq!(number(&wb, "B6"), Some(60.0));
    assert_eq!(wb.sheets.len(), 3);
    assert_eq!(wb.sheets[2].name, "Data1");
    let s = &c.plots[0].series[1];
    assert_eq!(s.val_ref.as_deref(), Some("Data1!$C$2:$C$6"));
    assert_eq!(s.values[4], Some(100.0));
    assert_eq!(s.name.as_deref(), Some("Tax"));
}
