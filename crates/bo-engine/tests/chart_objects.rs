//! Charts among the other objects over the cells: exact places, aligned, copied, deleted and
//! grouped with shapes (ECMA-376 Part 1, §20.5.2.33 anchors, §20.5.2.17 `grpSp` with §20.5.2.16
//! `graphicFrame`). The numbers of the group were read from a file of the reference application.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use bo_model::sheet::Worksheet;
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

fn sheet(e: &SheetEngine) -> &Worksheet {
    &e.workbook().unwrap().sheets[0]
}

/// The chart of a file and an own rectangle.
fn chart_and_shape() -> SheetEngine {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/sheet/charts-1.xlsx");
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "charts-1.xlsx").unwrap();
    let put = json!({ "cmd": "insertDrawing", "sheet": 0, "from": [1, 1], "to": [4, 3], "text": "Ghi chú" });
    run(&mut e, &put);
    e
}

fn reopened(e: &mut SheetEngine) -> SheetEngine {
    let saved = e.save("xlsx", 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WRITE_CHART_SAMPLE") {
        let name = std::thread::current().name().unwrap_or("x").to_owned();
        std::fs::write(std::path::Path::new(&dir).join(name + ".xlsx"), &saved).unwrap();
    }
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&saved, "x.xlsx").unwrap();
    back
}

/// Boxes on the grid, the first `kind`'s first.
fn rect(e: &mut SheetEngine, kind: &str, index: usize) -> [f64; 4] {
    let view = json!({ "scrollX": 0.0, "scrollY": 0.0, "width": 2000.0, "height": 1500.0 });
    let all = run(e, &json!({ "cmd": "drawings", "sheet": 0, "view": view }));
    let own = |v: &&Value| v["kind"] == kind && v["index"] == index;
    let r = &all.as_array().unwrap().iter().find(own).unwrap()["rect"];
    ["x", "y", "w", "h"].map(|k| r[k].as_f64().unwrap())
}

fn near(a: [f64; 4], b: [f64; 4]) {
    assert!((0..4).all(|k| (a[k] - b[k]).abs() < 0.02), "{a:?} {b:?}");
}

#[test]
fn a_chart_goes_where_it_is_put_not_to_the_next_cell() {
    let mut e = chart_and_shape();
    let was = rect(&mut e, "chart", 0);
    let by = json!({ "cmd": "moveChartBy", "sheet": 0, "index": 0, "by": [7.3, 4.6], "size": [-11.1, 3.0] });
    assert_eq!(run(&mut e, &by)["changed"], true);
    let now = [was[0] + 7.3, was[1] + 4.6, was[2] - 11.1, was[3] + 3.0];
    near(rect(&mut e, "chart", 0), now);
    let mut back = reopened(&mut e);
    near(rect(&mut back, "chart", 0), now);
    // The other parts of the chart are those of the file.
    assert_ne!(sheet(&back).charts[0].part, "");
    e.undo().unwrap();
    near(rect(&mut e, "chart", 0), was);
}

#[test]
fn charts_and_shapes_line_up_with_each_other() {
    let mut e = chart_and_shape();
    let shape = rect(&mut e, "shapeGroup", 0);
    let chart = rect(&mut e, "chart", 0);
    let cmd =
        json!({ "cmd": "alignShapes", "sheet": 0, "indexes": [0], "charts": [0], "to": "left" });
    run(&mut e, &cmd);
    let left = shape[0].min(chart[0]);
    near(
        rect(&mut e, "chart", 0),
        [left, chart[1], chart[2], chart[3]],
    );
    near(
        rect(&mut e, "shapeGroup", 0),
        [left, shape[1], shape[2], shape[3]],
    );
}

#[test]
fn copies_of_a_chart_are_charts_with_all_of_its_look() {
    let mut e = chart_and_shape();
    let one = json!({ "cmd": "duplicateShapes", "sheet": 0, "indexes": [0], "charts": [0] });
    let made = run(&mut e, &one);
    assert_eq!(
        (&made["indexes"], &made["charts"]),
        (&json!([1]), &json!([1]))
    );
    let (a, b) = (rect(&mut e, "chart", 0), rect(&mut e, "chart", 1));
    near(b, [a[0] + 12.0, a[1] + 12.0, a[2], a[3]]);
    // Through a clipboard, to cell A30.
    let copy = run(
        &mut e,
        &json!({ "cmd": "copyShapes", "sheet": 0, "charts": [0] }),
    );
    let paste = json!({ "cmd": "pasteShapes", "sheet": 0, "data": copy["data"], "at": [29, 0] });
    assert_eq!(run(&mut e, &paste)["charts"], json!([2]));
    let back = reopened(&mut e);
    let charts = &sheet(&back).charts;
    assert_eq!(charts.len(), 3);
    assert_eq!((charts[2].from.row, charts[2].from.col), (29, 0));
    let mut names: Vec<_> = charts.iter().map(|c| c.part.clone()).collect();
    names.dedup();
    assert_eq!(names.len(), 3);
    // The copy is the part of the file, byte for byte.
    let part = |n: &str| {
        let parts = &back.workbook().unwrap().opaque.parts;
        parts.iter().find(|p| p.name == n).unwrap().data.clone()
    };
    assert_eq!(part(&names[0]), part(&names[1]));
    // Deleted with the shapes in one step.
    let gone = json!({ "cmd": "deleteObjects", "sheet": 0, "indexes": [0, 1], "charts": [0, 2] });
    run(&mut e, &gone);
    assert_eq!(
        (sheet(&e).charts.len(), sheet(&e).shape_groups.len()),
        (1, 0)
    );
    assert_eq!(sheet(&reopened(&mut e)).charts.len(), 1);
    e.undo().unwrap();
    assert_eq!(
        (sheet(&e).charts.len(), sheet(&e).shape_groups.len()),
        (3, 2)
    );
}

#[test]
fn a_chart_moved_to_another_sheet_is_there_after_saving() {
    let mut e = chart_and_shape();
    let cmd = json!({ "cmd": "moveChartTo", "sheet": 0, "index": 0, "newSheet": "Riêng" });
    run(&mut e, &cmd);
    let back = reopened(&mut e);
    let count: Vec<_> = (back.workbook().unwrap().sheets.iter())
        .map(|s| (s.name.clone(), s.charts.len()))
        .filter(|(_, n)| *n > 0)
        .collect();
    assert_eq!(count, [("Riêng".to_owned(), 1)]);
}

#[test]
fn a_chart_in_a_group_moves_sizes_and_leaves_with_it() {
    let mut e = chart_and_shape();
    let (chart, shape) = (rect(&mut e, "chart", 0), rect(&mut e, "shapeGroup", 0));
    let group = json!({ "cmd": "groupShapes", "sheet": 0, "indexes": [0], "charts": [0] });
    assert_eq!(run(&mut e, &group)["indexes"], json!([0]));
    let all = rect(&mut e, "shapeGroup", 0);
    // Half as wide again: what is in it too, as in the reference.
    let wide = json!({ "cmd": "moveShape", "sheet": 0, "index": 0, "size": [all[2] / 2.0, 0.0] });
    run(&mut e, &wide);
    let turn = json!({ "cmd": "turnShapes", "sheet": 0, "indexes": [0], "by": 90.0 });
    assert!(e.exec_json(&turn.to_string()).is_err());

    // Saved and opened, it is still one object; a second save writes the same.
    let mut back = reopened(&mut e);
    let mut again = reopened(&mut back);
    for e in [&mut e, &mut back, &mut again] {
        let ws = sheet(e);
        assert_eq!((ws.charts.len(), ws.shape_groups.len()), (1, 1));
        assert!(ws.charts[0].in_group.is_some());
        assert_eq!(ws.drawings().len(), 1);
        let free = run(
            e,
            &json!({ "cmd": "ungroupShapes", "sheet": 0, "indexes": [0] }),
        );
        assert_eq!(free, json!({ "indexes": [0], "charts": [0] }));
        let stretched = |r: [f64; 4]| {
            let x = all[0] + (r[0] - all[0]) * 1.5;
            [x, r[1], r[2] * 1.5, r[3]]
        };
        near(rect(e, "chart", 0), stretched(chart));
        near(rect(e, "shapeGroup", 0), stretched(shape));
        let ws = sheet(&reopened(e)).clone();
        assert_eq!((ws.charts.len(), ws.shape_groups.len()), (1, 1));
        assert!(ws.charts[0].in_group.is_none());
    }
}

#[test]
fn a_group_with_a_chart_is_copied_grouped_again_and_deleted_whole() {
    let mut e = chart_and_shape();
    run(
        &mut e,
        &json!({ "cmd": "groupShapes", "sheet": 0, "indexes": [0], "charts": [0] }),
    );
    // From the file: the group and its chart have parts and anchors there.
    let mut e = reopened(&mut e);
    let copy = json!({ "cmd": "duplicateShapes", "sheet": 0, "indexes": [0] });
    assert_eq!(run(&mut e, &copy)["indexes"], json!([1]));
    run(
        &mut e,
        &json!({ "cmd": "groupShapes", "sheet": 0, "indexes": [0, 1] }),
    );
    let mut back = reopened(&mut e);
    let ws = sheet(&back);
    assert_eq!((ws.charts.len(), ws.shape_groups.len()), (2, 1));
    let key = &ws.shape_groups[0].key;
    let own = |c: &bo_model::sheet::Chart| c.in_group.as_ref().is_some_and(|g| g.key == *key);
    assert!(ws.charts.iter().all(own));
    assert_ne!(ws.charts[0].part, ws.charts[1].part);
    // Taken apart once: two groups with a chart each.
    let free = run(
        &mut back,
        &json!({ "cmd": "ungroupShapes", "sheet": 0, "indexes": [0] }),
    );
    assert_eq!(free["indexes"], json!([0, 1]));
    assert_eq!(
        run(&mut back, &json!({ "cmd": "charts", "sheet": 0 }))
            .as_array()
            .unwrap()
            .len(),
        2
    );
    run(
        &mut back,
        &json!({ "cmd": "deleteObjects", "sheet": 0, "indexes": [0] }),
    );
    let last = reopened(&mut back);
    let ws = sheet(&last);
    assert_eq!((ws.charts.len(), ws.shape_groups.len()), (1, 1));
    let parts = &last.workbook().unwrap().opaque.parts;
    let charts = parts
        .iter()
        .filter(|p| p.name.starts_with("/xl/charts/chart"));
    assert_eq!(charts.count(), 1);
}
