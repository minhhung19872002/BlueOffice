//! Pivot tables over the model: slicers, groups, calculated fields, value and top-N filters
//! over measures, items without records. Expected values come from the naive join.

use super::*;
use crate::pivot::{
    group_field, group_items, refresh_pivot, set_calculated_field, update_pivot, GroupRequest,
};
use bo_model::sheet::{
    PivotFieldFilter, PivotFieldOptions, PivotFilter, PivotFilterType, SlicerSource,
};

/// A workbook with an empty model pivot table on sheet 1; its cache id.
fn start(def: &DataModel) -> (Workbook, u32) {
    let mut wb = workbook();
    def.write(&mut wb);
    let i = create_model_pivot(
        &mut wb,
        1,
        CellRef::new(0, 0),
        &PivotSpec::default(),
        &labels(),
    )
    .unwrap();
    let id = wb.sheets[1].pivots[i].cache_id;
    (wb, id)
}

fn measures(wb: &Workbook, id: u32, names: &[&str]) -> Vec<PivotDataField> {
    names
        .iter()
        .map(|n| value_field(field(wb, id, n), PivotFunction::Sum))
        .collect()
}

fn update(wb: &mut Workbook, spec: &PivotSpec) {
    update_pivot(wb, 1, 0, spec, &labels()).unwrap();
}

fn labels_of(wb: &Workbook) -> Vec<String> {
    report(wb, 1).into_iter().map(|(l, _)| l).collect()
}

fn values_of(wb: &Workbook, label: &str) -> Vec<f64> {
    let rows = report(wb, 1);
    let row = rows.iter().find(|(l, _)| l == label);
    row.unwrap_or_else(|| panic!("no {label} in {rows:?}"))
        .1
        .iter()
        .map(n)
        .collect()
}

fn same(a: &[f64], b: &[f64]) {
    assert!(
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9),
        "{a:?} != {b:?}"
    );
}

/// (quantity, revenue) of the sales `keep` accepts.
fn totals(keep: impl Fn(&Joined) -> bool) -> Vec<f64> {
    let rows: Vec<Joined> = naive().into_iter().filter(|j| keep(j)).collect();
    vec![
        rows.iter().map(|j| j.qty).sum(),
        rows.iter().map(amount).sum(),
    ]
}

fn hide(spec: &mut PivotSpec, field: u32, f: impl FnOnce(&mut PivotFieldOptions)) {
    if spec.fields.len() <= field as usize {
        spec.fields
            .resize(field as usize + 1, PivotFieldOptions::default());
    }
    f(&mut spec.fields[field as usize]);
}

#[test]
fn field_slicer_filters_records_and_measures() {
    let (mut wb, id) = start(&model());
    let spec = PivotSpec {
        rows: vec![field(&wb, id, "Sales[Region]")],
        values: measures(&wb, id, &["Sales[Qty]", "[Revenue]"]),
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    // A field of another table, on no axis.
    let cat_f = field(&wb, id, "Products[Category]");
    let at = CellRef::new(0, 8);
    let s = crate::slicer::insert_pivot_slicer(&mut wb, 1, 1, 0, cat_f, at, &labels()).unwrap();
    assert_eq!(wb.sheets[1].slicers[s].caption, "Category");
    let names = |wb: &Workbook| -> Vec<(String, bool)> {
        crate::slicer::items(wb, 1, s, &Locale::default())
            .into_iter()
            .map(|i| (i.label, i.selected))
            .collect()
    };
    let all = names(&wb);
    assert_eq!(
        all.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
        ["Food", "Home", "Office", ""]
    );
    let choose = |wb: &mut Workbook, chosen: &[&str]| {
        let chosen: Vec<String> = chosen.iter().map(|c| (*c).to_owned()).collect();
        crate::slicer::select(wb, 1, s, &chosen, &Locale::default(), &labels()).unwrap();
    };
    choose(&mut wb, &["Office", "Home"]);
    let check = |wb: &Workbook| {
        for r in ["North", "South"] {
            same(
                &values_of(wb, r),
                &totals(|j| cat(j) == "Office" && j.region == r),
            );
        }
        same(
            &values_of(wb, "Grand Total"),
            &totals(|j| cat(j) == "Office"),
        );
    };
    check(&wb);
    // Refreshing keeps the choice although the cache is rebuilt, also with a new category.
    wb.sheets[0].set_cell(5, 2, Cell::new(text("Electric")));
    refresh_pivot(&mut wb, 1, 0, &labels()).unwrap();
    check(&wb);
    let now: Vec<(String, bool)> = names(&wb);
    assert_eq!(
        now,
        [
            ("Electric", true),
            ("Food", false),
            ("Office", true),
            ("", false)
        ]
        .map(|(l, s)| (l.to_owned(), s))
    );
    // And so does a file.
    let mut back = bo_xlsx::read_xlsx(&bo_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    assert!(matches!(&back.sheets[1].slicers[s].source,
        SlicerSource::Pivot { field, .. } if field == "Products[Category]"));
    check(&back);
    assert_eq!(names(&back), now);
    refresh_pivot(&mut back, 1, 0, &labels()).unwrap();
    check(&back);
    // Every item again.
    choose(&mut back, &[]);
    same(&values_of(&back, "Grand Total"), &totals(|_| true));
    // A measure has no items to choose.
    let m = field(&back, id, "[Revenue]");
    assert!(crate::slicer::insert_pivot_slicer(&mut back, 1, 1, 0, m, at, &labels()).is_err());
}

#[test]
fn number_groups_filter_the_measures() {
    let (mut wb, id) = start(&model());
    // A dimension column: prices 1–25 by 10 (the Lamp, 25, was never sold).
    let price = field(&wb, id, "Products[Price]");
    let spec = PivotSpec {
        rows: vec![price],
        values: measures(&wb, id, &["Sales[Qty]", "[Revenue]", "[Avg Price]"]),
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    let req = GroupRequest::Numbers {
        start: Some(0.0),
        end: None,
        interval: 10.0,
    };
    group_field(&mut wb, 1, 0, price, &req, &labels()).unwrap();
    let check = |wb: &Workbook| {
        for (label, lo) in [("0-9", 0.0), ("10-19", 10.0), ("20-29", 20.0)] {
            let inside = |p: f64| p >= lo && p < lo + 10.0;
            let mut want = totals(|j| j.product.is_some_and(|p| inside(p.3)));
            let prices: Vec<f64> = PRODUCTS
                .iter()
                .map(|p| p.3)
                .filter(|p| inside(*p))
                .collect();
            want.push(prices.iter().sum::<f64>() / prices.len() as f64);
            same(&values_of(wb, label), &want);
        }
        let mut want = totals(|_| true);
        want.push(PRODUCTS.iter().map(|p| p.3).sum::<f64>() / 5.0);
        same(&values_of(wb, "Grand Total"), &want);
    };
    check(&wb);
    refresh_pivot(&mut wb, 1, 0, &labels()).unwrap();
    check(&wb);
    let mut back = bo_xlsx::read_xlsx(&bo_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    refresh_pivot(&mut back, 1, 0, &labels()).unwrap();
    check(&back);
    // A page filter on a group filters by the values it holds.
    let spec = PivotSpec {
        rows: vec![field(&back, id, "Sales[Region]")],
        filters: vec![PivotFilter {
            field: price,
            selected: vec![text("0-9")],
        }],
        values: measures(&back, id, &["Sales[Qty]", "[Revenue]"]),
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    update(&mut back, &spec);
    same(
        &values_of(&back, "Grand Total"),
        &totals(|j| j.product.is_some_and(|p| p.3 < 10.0)),
    );
    // Ungrouped, the prices are items again.
    group_field(&mut back, 1, 0, price, &GroupRequest::None, &labels()).unwrap();
    let spec = PivotSpec {
        rows: vec![price],
        ..PivotSpec {
            filters: Vec::new(),
            ..spec
        }
    };
    update(&mut back, &spec);
    same(
        &values_of(&back, "3"),
        &totals(|j| j.product.is_some_and(|p| p.3 == 3.0)),
    );
}

#[test]
fn date_groups_and_model_changes() {
    let mut def = model();
    // Days from 2023-03-15 on, 60 days apart.
    def.columns.push(CalcColumn {
        table: "Sales".into(),
        name: "Day".into(),
        expression: "45000 + Sales[OrderId] * 60".into(),
    });
    let (mut wb, id) = start(&def);
    let day = field(&wb, id, "Sales[Day]");
    let spec = PivotSpec {
        rows: vec![day],
        values: measures(&wb, id, &["Sales[Qty]", "[Revenue]"]),
        layout: PivotLayout::Compact,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    let req = GroupRequest::Dates {
        years: true,
        quarters: false,
        months: true,
        days: false,
    };
    group_field(&mut wb, 1, 0, day, &req, &labels()).unwrap();
    let years = field(&wb, id, "Sales[Years]");
    assert_eq!(wb.sheets[1].pivots[0].rows, [years, day]);
    let year_of = |k: usize| {
        let serial = 45_000.0 + (k + 1) as f64 * 60.0;
        crate::numfmt::serial_to_datetime(serial, false, 0)
            .unwrap()
            .year
    };
    let check = |wb: &Workbook| {
        for y in [2023, 2024] {
            let rows: Vec<Joined> = (naive().into_iter().enumerate())
                .filter(|(k, _)| year_of(*k) == y)
                .map(|(_, j)| j)
                .collect();
            let want = [
                rows.iter().map(|j| j.qty).sum(),
                rows.iter().map(amount).sum(),
            ];
            same(&values_of(wb, &y.to_string()), &want);
        }
        same(&values_of(wb, "Grand Total"), &totals(|_| true));
    };
    check(&wb);
    // Fields move when the model changes; the group follows its column.
    let mut dm = DataModel::read(&wb);
    dm.columns.insert(
        0,
        CalcColumn {
            table: "Products".into(),
            name: "Double".into(),
            expression: "Products[Price] * 2".into(),
        },
    );
    dm.measures.remove(0);
    dm.measures
        .push(measure("Total Qty", "Sales", "SUM(Sales[Qty])"));
    dm.write(&mut wb);
    super::super::pivot::render_all(&mut wb, &labels()).unwrap();
    assert_ne!(field(&wb, id, "Sales[Years]"), years);
    check(&wb);
    let mut back = bo_xlsx::read_xlsx(&bo_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    refresh_pivot(&mut back, 1, 0, &labels()).unwrap();
    check(&back);
    // Without its column the group goes away.
    let mut dm = DataModel::read(&back);
    dm.columns.retain(|c| c.name != "Day");
    dm.write(&mut back);
    super::super::pivot::render_all(&mut back, &labels()).unwrap();
    assert!(back.pivot_caches[0].fields.iter().all(|f| !f.derived));
    assert_eq!(back.sheets[1].pivots[0].rows, Vec::<u32>::new());
}

#[test]
fn manual_groups_follow_their_items() {
    let (mut wb, id) = start(&model());
    let c = field(&wb, id, "Products[Category]");
    let spec = PivotSpec {
        rows: vec![c],
        values: measures(&wb, id, &["Sales[Qty]", "[Revenue]"]),
        layout: PivotLayout::Compact,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    // Food and Office.
    let g = group_items(&mut wb, 1, 0, c, &[0, 2], &labels()).unwrap();
    assert_eq!(g, field(&wb, id, "Products[Category2]"));
    let grouped = |j: &Joined| matches!(cat(j), "Food" | "Office" | "Supply");
    same(&values_of(&wb, "Group1"), &totals(grouped));
    // A category that sorts between them: positions shift, the members do not.
    wb.sheets[0].set_cell(1, 2, Cell::new(text("Gift")));
    refresh_pivot(&mut wb, 1, 0, &labels()).unwrap();
    same(
        &values_of(&wb, "Group1"),
        &totals(|j| grouped(j) && j.pid != 1.0),
    );
    same(&values_of(&wb, "Gift"), &totals(|j| j.pid == 1.0));
}

#[test]
fn calculated_field_over_measures_and_columns() {
    let (mut wb, id) = start(&model());
    let spec = PivotSpec {
        rows: vec![field(&wb, id, "Products[Category]")],
        values: measures(&wb, id, &["[Revenue]"]),
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    let formula = "=[Revenue]/Sales[Qty]";
    let f = set_calculated_field(&mut wb, 1, 0, None, "Average", formula, &labels()).unwrap();
    // §18.10.1.3: names with brackets are quoted in the file (the reference refuses them bare).
    let stored = wb.pivot_caches.iter().flat_map(|c| &c.fields);
    let stored: Vec<_> = stored.filter_map(|x| x.formula.as_deref()).collect();
    assert_eq!(stored, ["'[Revenue]'/'Sales[Qty]'"]);
    let check = |wb: &Workbook| {
        for c in ["Food", "Office"] {
            let t = totals(|j| cat(j) == c);
            same(&values_of(wb, c), &[t[1], t[1] / t[0]]);
        }
        let t = totals(|_| true);
        same(&values_of(wb, "Grand Total"), &[t[1], t[1] / t[0]]);
    };
    check(&wb);
    let saved = bo_xlsx::write_xlsx(&wb).unwrap();
    // BO_PIVOT_OUT=<file.xlsx> keeps the workbook, to open it elsewhere.
    if let Ok(out) = std::env::var("BO_PIVOT_OUT") {
        std::fs::write(out, &saved).unwrap();
    }
    let mut back = bo_xlsx::read_xlsx(&saved).unwrap();
    check(&back);
    refresh_pivot(&mut back, 1, 0, &labels()).unwrap();
    check(&back);
    let e = set_calculated_field(&mut back, 1, 0, Some(f), "Average", "=[Nope]", &labels());
    assert!(e.unwrap_err().contains("[Nope]"));
    crate::pivot::remove_calculated_field(&mut back, 1, 0, f, &labels()).unwrap();
    assert_eq!(back.sheets[1].pivots[0].values.len(), 1);
}

fn top(field: u32, measure: u32, count: f64) -> PivotFieldFilter {
    PivotFieldFilter {
        field,
        kind: PivotFilterType::Count,
        measure,
        count,
        top: true,
        ..PivotFieldFilter::default()
    }
}

#[test]
fn value_and_top_filters_over_measures() {
    let (mut wb, id) = start(&model());
    let name = field(&wb, id, "Products[Name]");
    let mut spec = PivotSpec {
        rows: vec![name],
        cols: vec![field(&wb, id, "Sales[Region]")],
        values: measures(&wb, id, &["[Revenue]"]),
        field_filters: vec![top(name, 0, 2.0)],
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    // Revenue: Pen 30, Book 50, Apple 27, Bread 12.
    assert_eq!(labels_of(&wb), ["Book", "Pen", "Grand Total"]);
    let shown = |j: &Joined| matches!(j.pid as u32, 1 | 2);
    let want: Vec<f64> = ["North", "South"]
        .iter()
        .map(|r| totals(|j| shown(j) && j.region == *r)[1])
        .chain([80.0])
        .collect();
    same(&values_of(&wb, "Grand Total"), &want);
    spec.field_filters = vec![PivotFieldFilter {
        field: name,
        kind: PivotFilterType::ValueLessThan,
        value1: "28".into(),
        ..PivotFieldFilter::default()
    }];
    update(&mut wb, &spec);
    assert_eq!(labels_of(&wb), ["Apple", "Bread", "Grand Total"]);
    let mut back = bo_xlsx::read_xlsx(&bo_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    refresh_pivot(&mut back, 1, 0, &labels()).unwrap();
    assert_eq!(report(&back, 1), report(&wb, 1));
}

/// The best product of every category: subtotals and the grand total are over the products
/// shown, in every measure, whatever table it reads.
#[test]
fn totals_of_nested_filters_are_over_visible_items() {
    let (mut wb, id) = start(&model());
    let (c, name) = (
        field(&wb, id, "Products[Category]"),
        field(&wb, id, "Products[Name]"),
    );
    let mut spec = PivotSpec {
        rows: vec![c, name],
        values: measures(
            &wb,
            id,
            &["[Total Qty]", "[Revenue]", "[Avg Price]", "[All Qty]"],
        ),
        field_filters: vec![top(name, 1, 1.0)],
        layout: PivotLayout::Compact,
        ..PivotSpec::default()
    };
    hide(&mut spec, c, |o| o.hidden = vec![CellValue::Empty]);
    update(&mut wb, &spec);
    // Book (Office) and Apple (Food); Lamp has no revenue.
    assert_eq!(
        labels_of(&wb),
        ["Food", "Apple", "Office", "Book", "Grand Total"]
    );
    let all_qty = totals(|_| true)[0];
    let row = |pids: &[f64]| {
        let mut t = totals(|j| pids.contains(&j.pid));
        let prices: Vec<f64> = (PRODUCTS.iter())
            .filter(|p| pids.contains(&p.0))
            .map(|p| p.3)
            .collect();
        t.push(prices.iter().sum::<f64>() / prices.len() as f64);
        // `ALL(Products)` removes the filters on products, the top-N one too.
        t.push(all_qty);
        t
    };
    same(&values_of(&wb, "Food"), &row(&[3.0]));
    same(&values_of(&wb, "Office"), &row(&[2.0]));
    same(&values_of(&wb, "Grand Total"), &row(&[2.0, 3.0]));
}

#[test]
fn dimension_items_without_records() {
    let (mut wb, id) = start(&model());
    let (c, name, region) = (
        field(&wb, id, "Products[Category]"),
        field(&wb, id, "Products[Name]"),
        field(&wb, id, "Sales[Region]"),
    );
    let mut spec = PivotSpec {
        rows: vec![name],
        cols: vec![region],
        values: measures(&wb, id, &["[Revenue]"]),
        layout: PivotLayout::Tabular,
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    // No measure has a value for the Lamp.
    assert!(!labels_of(&wb).contains(&"Lamp".to_owned()));
    // One that counts the dimension does, in every column.
    let mut dm = DataModel::read(&wb);
    dm.measures
        .push(measure("Listed", "Products", "COUNTROWS(Products)"));
    dm.write(&mut wb);
    super::super::pivot::render_all(&mut wb, &labels()).unwrap();
    spec.values = measures(&wb, id, &["[Listed]"]);
    update(&mut wb, &spec);
    same(&values_of(&wb, "Lamp"), &[1.0, 1.0, 1.0]);
    same(&values_of(&wb, "Grand Total"), &[5.0, 5.0, 5.0]);
    // Filtered out by its category, it stays out.
    hide(&mut spec, c, |o| o.hidden = vec![text("Home")]);
    update(&mut wb, &spec);
    assert!(!labels_of(&wb).contains(&"Lamp".to_owned()));
    // "Show items with no data" of the field.
    hide(&mut spec, c, |o| o.hidden.clear());
    spec.values = measures(&wb, id, &["[Revenue]"]);
    hide(&mut spec, name, |o| o.show_all = true);
    update(&mut wb, &spec);
    assert_eq!(
        labels_of(&wb),
        [
            "Apple",
            "Book",
            "Bread",
            "Lamp",
            "Pen",
            "(blank)",
            "Grand Total"
        ]
    );
    same(&values_of(&wb, "Lamp"), &[0.0, 0.0, 0.0]);
    // Under a parent without data only when the parent shows too.
    spec.rows = vec![c, name];
    update(&mut wb, &spec);
    assert!(!labels_of(&wb).contains(&"Home".to_owned()));
    hide(&mut spec, c, |o| o.show_all = true);
    update(&mut wb, &spec);
    assert!(labels_of(&wb).contains(&"Home".to_owned()));
    let back = bo_xlsx::read_xlsx(&bo_xlsx::write_xlsx(&wb).unwrap()).unwrap();
    assert_eq!(report(&back, 1), report(&wb, 1));
}

#[test]
fn timeline_filters_the_measures() {
    let mut def = model();
    def.columns.push(CalcColumn {
        table: "Sales".into(),
        name: "Day".into(),
        expression: "45000 + Sales[OrderId] * 60".into(),
    });
    let (mut wb, id) = start(&def);
    let day = field(&wb, id, "Sales[Day]");
    let spec = PivotSpec {
        rows: vec![field(&wb, id, "Sales[Region]")],
        values: measures(&wb, id, &["Sales[Qty]", "[Revenue]"]),
        field_filters: vec![PivotFieldFilter {
            field: day,
            kind: PivotFilterType::DateBetween,
            value1: "45060".into(),
            value2: "45200".into(),
            ..PivotFieldFilter::default()
        }],
        ..PivotSpec::default()
    };
    update(&mut wb, &spec);
    let first: Vec<Joined> = naive().into_iter().take(3).collect();
    same(
        &values_of(&wb, "Grand Total"),
        &[
            first.iter().map(|j| j.qty).sum(),
            first.iter().map(amount).sum(),
        ],
    );
}
