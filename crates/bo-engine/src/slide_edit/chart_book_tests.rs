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
    change_from(book, d, None)
}

/// [`change`] with where the rows and columns of `d` were.
fn change_from(book: &[u8], d: &ChartData, from: Option<&GridFrom>) -> (Workbook, Chart) {
    let order: Vec<usize> = (0..d.series.len())
        .map(|k| from.map_or(k, |f| f.cols[k].unwrap_or(usize::MAX)))
        .collect();
    let book = (book, Kind::Plain);
    let (bytes, kind, c) = edited(book, &chart(&start()), &chart(d), d, &order, from).unwrap();
    assert_eq!(kind, Kind::Plain);
    (bo_xlsx::read_xlsx(&bytes).unwrap(), c)
}

fn formula(wb: &Workbook, cell: &str) -> String {
    let c = wb.sheets[0].cell_a1(cell).unwrap();
    c.formula
        .as_ref()
        .map_or_else(String::new, |f| f.text.clone())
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
    let c = chart(&start());
    let (bytes, ..) = edited((&b, Kind::Plain), &c, &c, &start(), &[0, 1], None).unwrap();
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

#[test]
fn a_row_put_between_others_moves_the_rest_with_its_formulas() {
    // Told by the window, or seen by what is still the same.
    let from = GridFrom {
        rows: vec![Some(0), None, Some(1), Some(2)],
        cols: vec![Some(0), Some(1)],
        was: None,
    };
    let d = grid(
        &["a", "new", "b", "c"],
        &[
            ("Price", &[10.0, 15.0, 20.0, 30.0]),
            ("Tax", &[20.0, 31.0, 40.0, 60.0]),
        ],
    );
    for from in [Some(&from), None] {
        let (wb, c) = change_from(&book(false), &d, from);
        assert_eq!(wb.sheets.len(), 2);
        assert_eq!(number(&wb, "B3"), Some(15.0));
        assert_eq!(number(&wb, "C3"), Some(31.0));
        assert_eq!(formula(&wb, "C4"), "B4*2");
        assert_eq!(formula(&wb, "C5"), "B5*2");
        // The total goes down and counts the new row.
        assert_eq!(formula(&wb, "B7"), "SUM(B2:B5)");
        assert_eq!(number(&wb, "B7"), Some(75.0));
        let s = &c.plots[0].series[1];
        assert_eq!(s.val_ref.as_deref(), Some("Sheet1!$C$2:$C$5"));
        assert_eq!(s.values, [20.0, 31.0, 40.0, 60.0].map(Some).to_vec());
        assert_eq!(s.categories, ["a", "new", "b", "c"]);
    }
}

#[test]
fn a_row_taken_out_of_the_middle_brings_the_rest_up() {
    let d = grid(
        &["a", "c"],
        &[("Price", &[10.0, 30.0]), ("Tax", &[20.0, 60.0])],
    );
    let (wb, c) = change(&book(false), &d);
    assert_eq!(number(&wb, "B3"), Some(30.0));
    assert_eq!(formula(&wb, "C3"), "B3*2");
    assert_eq!(formula(&wb, "B5"), "SUM(B2:B3)");
    assert_eq!(number(&wb, "B5"), Some(40.0));
    let s = &c.plots[0].series[1];
    assert_eq!(s.val_ref.as_deref(), Some("Sheet1!$C$2:$C$3"));
    assert_eq!(s.values, vec![Some(20.0), Some(60.0)]);
}

#[test]
fn cells_apart_from_the_grid_stay_when_a_row_goes() {
    let mut wb = bo_xlsx::read_xlsx(&book(false)).unwrap();
    wb.sheets[0].set_cell(2, 6, Cell::new(CellValue::Number(7.0)));
    let b = bo_xlsx::write_xlsx(&wb).unwrap();
    let d = grid(
        &["a", "c"],
        &[("Price", &[10.0, 30.0]), ("Tax", &[20.0, 60.0])],
    );
    let (wb, _) = change(&b, &d);
    assert_eq!(number(&wb, "G3"), Some(7.0));
    assert_eq!(formula(&wb, "C3"), "B3*2");
}

#[test]
fn a_column_put_between_others_moves_the_rest_with_its_formulas() {
    let d = grid(
        &["a", "b", "c"],
        &[
            ("Price", &[10.0, 20.0, 30.0]),
            ("Off", &[1.0, 2.0, 3.0]),
            ("Tax", &[20.0, 40.0, 60.0]),
        ],
    );
    for table in [false, true] {
        let from = GridFrom {
            rows: vec![Some(0), Some(1), Some(2)],
            cols: vec![Some(0), None, Some(1)],
            was: None,
        };
        let (wb, c) = change_from(&book(table), &d, Some(&from));
        assert_eq!(number(&wb, "C3"), Some(2.0));
        assert_eq!(formula(&wb, "D3"), "B3*2");
        let s = &c.plots[0].series;
        assert_eq!(s[1].name.as_deref(), Some("Off"));
        assert_eq!(s[1].val_ref.as_deref(), Some("Sheet1!$C$2:$C$4"));
        assert_eq!(s[2].val_ref.as_deref(), Some("Sheet1!$D$2:$D$4"));
        assert_eq!(s[2].name_ref.as_deref(), Some("Sheet1!$D$1"));
        if let Some(t) = wb.sheets[0].tables.first() {
            let names: Vec<_> = t.columns.iter().map(|c| c.name.as_str()).collect();
            assert_eq!(names, ["Item", "Price", "Off", "Tax"]);
        }
    }
}

#[test]
fn a_calculated_column_fills_the_new_row() {
    let mut wb = bo_xlsx::read_xlsx(&book(true)).unwrap();
    wb.sheets[0].tables[0].columns[2].calculated_formula = Some("B2*2".into());
    let b = bo_xlsx::write_xlsx(&wb).unwrap();
    let mut d = grid(
        &["a", "new", "b", "c"],
        &[
            ("Price", &[10.0, 15.0, 20.0, 30.0]),
            ("Tax", &[20.0, 0.0, 40.0, 60.0]),
        ],
    );
    d.series[1].values[1] = None;
    let (wb, c) = change(&b, &d);
    assert_eq!(formula(&wb, "C3"), "B3*2");
    assert_eq!(c.plots[0].series[1].values[1], Some(30.0));
    assert_eq!(wb.sheets[0].tables[0].range.last.row, 4);
}

#[test]
fn a_formula_whose_result_changed_is_not_typed_over() {
    // The window still shows 40 where the sheet has 50 by now.
    let mut wb = bo_xlsx::read_xlsx(&book(false)).unwrap();
    wb.sheets[0].set_cell(2, 1, Cell::new(CellValue::Number(25.0)));
    let tax = Cell::new(CellValue::Number(50.0)).with_formula("B3*2");
    wb.sheets[0].set_cell(2, 2, tax);
    let b = bo_xlsx::write_xlsx(&wb).unwrap();
    let mut now = start();
    now.series[0].values[1] = Some(25.0);
    now.series[1].values[1] = Some(50.0);
    let mut was = start();
    was.series[0].values[1] = Some(25.0);
    let mut d = was.clone();
    d.series[0].values[0] = Some(11.0);
    let from = GridFrom {
        rows: (0..3).map(Some).collect(),
        cols: vec![Some(0), Some(1)],
        was: Some(was),
    };
    let book = (&b[..], Kind::Plain);
    let (bytes, _, c) = edited(book, &chart(&now), &chart(&d), &d, &[0, 1], Some(&from)).unwrap();
    let wb = bo_xlsx::read_xlsx(&bytes).unwrap();
    assert_eq!(formula(&wb, "C3"), "B3*2");
    assert_eq!(
        c.plots[0].series[1].values,
        [22.0, 50.0, 60.0].map(Some).to_vec()
    );
}

#[test]
fn a_workbook_with_macros_keeps_them() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/corpus/macro/macro-vba.xlsm"
    );
    let vba = vba_project(&std::fs::read(path).unwrap()).unwrap();
    let b = crate::variant::attach_vba(&book(false), &vba).unwrap();
    let b = crate::variant::convert(&b, crate::variant::Variant::Xlsm)
        .unwrap()
        .bytes;
    let d = grid(
        &["a", "new", "b", "c"],
        &[
            ("Price", &[10.0, 15.0, 20.0, 30.0]),
            ("Tax", &[20.0, 31.0, 40.0, 60.0]),
        ],
    );
    let old = chart(&start());
    let (bytes, kind, _) = edited((&b, Kind::Macros), &old, &chart(&d), &d, &[0, 1], None).unwrap();
    assert_eq!(kind, Kind::Macros);
    assert_eq!(vba_project(&bytes), Some(vba));
    assert_eq!(
        crate::variant::detect(&bytes),
        Some(crate::variant::Variant::Xlsm)
    );
    assert_eq!(formula(&bo_xlsx::read_xlsx(&bytes).unwrap(), "C4"), "B4*2");
}

/// A workbook that cannot be changed stays in the presentation: new data is refused, another look
/// or type of the chart is not.
#[test]
fn an_encrypted_workbook_is_read_only() {
    let mut e = crate::Engine::with_bundled_fonts();
    let deck = include_bytes!("../../../../tests/corpus/slide/slide-text-bullets.pptx");
    e.open(deck, "a.pptx").unwrap();
    let run = |e: &mut crate::Engine, v: serde_json::Value| -> serde_json::Value {
        serde_json::from_str(&e.slide_command_json(&v.to_string()).unwrap()).unwrap()
    };
    let data =
        serde_json::json!({"categories": ["a", "b"], "series": [{"name": "S", "values": [1, 2]}]});
    run(
        &mut e,
        serde_json::json!({"cmd": "insertChart", "kind": "column", "data": data}),
    );
    let limits = bo_opc::Limits::default();
    let mut pkg = bo_opc::Package::read(&e.save_pptx().unwrap(), &limits).unwrap();
    let book = (pkg.parts().iter().map(|p| p.name.clone()))
        .find(|n| n.contains("/embeddings/"))
        .unwrap();
    let mut secret = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
    secret.resize(2048, 7);
    pkg.put_part(&book, secret.clone());
    let file = pkg.write().unwrap();

    let mut e = crate::Engine::with_bundled_fonts();
    e.open(&file, "a.pptx").unwrap();
    let id = {
        let r = run(&mut e, serde_json::json!({"cmd": "selectAll"}));
        let ids = r["selection"]["ids"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        ids.last().cloned().unwrap()
    };
    let refused = run(
        &mut e,
        serde_json::json!({"cmd": "setChart", "id": id, "data":
            {"categories": ["a", "b"], "series": [{"name": "S", "values": [1, 9]}]}}),
    );
    assert_eq!(refused["error"], LOCKED);
    for look in [
        serde_json::json!({"cmd": "setChart", "id": id, "title": "T"}),
        serde_json::json!({"cmd": "setChart", "id": id, "kind": "bar"}),
        serde_json::json!({"cmd": "setChart", "id": id, "kind": "funnel"}),
    ] {
        let r = run(&mut e, look);
        assert!(r["error"].is_null(), "{r}");
        let pkg = bo_opc::Package::read(&e.save_pptx().unwrap(), &limits).unwrap();
        let kept = pkg.parts().iter().filter(|p| p.data == secret).count();
        assert_eq!(kept, 1);
    }
}
