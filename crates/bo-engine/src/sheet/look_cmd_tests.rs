//! Theme parts, sheet background and Reapply. Expected values are derived by hand.

use super::super::{SheetEngine, ViewRequest};
use bo_render::Command;
use serde_json::{json, Value};

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
}

fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    e
}

fn view() -> ViewRequest {
    ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 300.0,
        height: 200.0,
    }
}

/// A 40 × 20 pixel PNG.
fn png() -> String {
    png_of(80, 64)
}

fn png_of(width: u32, height: u32) -> String {
    use base64::Engine as _;
    let img = bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
        width,
        height,
        pixels: vec![200u8; (width * height * 4) as usize],
    })
    .unwrap();
    base64::engine::general_purpose::STANDARD.encode(img)
}

// source: ECMA-376 Part 1, §20.1.6.2 clrScheme, §20.1.4.1.18 fontScheme, §18.8.35 scheme
#[test]
fn colours_fonts_and_effects_change_one_part_each() {
    let mut e = engine();
    e.set_input(0, 0, 0, "x").unwrap();
    let v = run(&mut e, json!({ "cmd": "workbookThemes" }));
    assert_eq!(v["themes"].as_array().unwrap().len(), 21);
    assert_eq!(
        v["current"],
        json!({ "colors": null, "fonts": null, "effects": null,
            "major": "Calibri", "minor": "Calibri" })
    );
    run(
        &mut e,
        json!({ "cmd": "applyTheme", "id": "bamboo", "part": "colors" }),
    );
    let font = |e: &SheetEngine| e.workbook().unwrap().styles.fonts[0].name.clone().unwrap();
    assert_eq!(
        e.workbook().unwrap().theme.as_ref().unwrap().colors[4],
        "2E7D32"
    );
    assert_eq!(font(&e), "Calibri");
    run(
        &mut e,
        json!({ "cmd": "applyTheme", "id": "sunset", "part": "fonts" }),
    );
    assert_eq!(font(&e), "Arial");
    assert_eq!(
        e.workbook().unwrap().theme.as_ref().unwrap().colors[4],
        "2E7D32"
    );
    run(
        &mut e,
        json!({ "cmd": "applyTheme", "id": "lifted", "part": "effects" }),
    );
    let v = run(&mut e, json!({ "cmd": "workbookThemes" }));
    assert_eq!(
        v["current"],
        json!({ "colors": "bamboo", "fonts": "sunset", "effects": "lifted",
            "major": "Arial", "minor": "Arial" })
    );
    // Saved and read back.
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "x.xlsx").unwrap();
    assert_eq!(
        run(&mut back, json!({ "cmd": "workbookThemes" }))["current"],
        v["current"]
    );
    // One undo step each.
    assert!(e.undo().unwrap());
    assert!(e.undo().unwrap());
    assert_eq!(font(&e), "Calibri");
    assert!(e
        .exec_json(r#"{"cmd":"applyTheme","id":"nope","part":"effects"}"#)
        .is_err());
}

// source: ECMA-376 Part 1, §18.3.1.67 picture
#[test]
fn a_background_is_tiled_behind_the_cells_and_undone() {
    let mut e = engine();
    let images = |e: &mut SheetEngine| {
        e.render(&view())
            .unwrap()
            .commands
            .iter()
            .filter(|c| matches!(c, Command::Image { w, h, .. } if (*w, *h) == (60.0, 48.0)))
            .count()
    };
    assert_eq!(images(&mut e), 0);
    let v = run(
        &mut e,
        json!({ "cmd": "setSheetBackground", "sheet": 0, "image": png() }),
    );
    let part = v["image"].as_str().unwrap().to_owned();
    let n = images(&mut e);
    // 80 × 64 px = 60 × 48 pt: at most 5 × 5 tiles fill a 300 × 200 pt view.
    assert!((12..=25).contains(&n), "{n}");
    assert_eq!(
        run(&mut e, json!({ "cmd": "sheetBackground", "sheet": 0 }))["image"],
        json!(part)
    );
    assert!(e
        .exec_json(r#"{"cmd":"setSheetBackground","sheet":0,"image":"AAAA"}"#)
        .is_err());
    run(&mut e, json!({ "cmd": "setSheetBackground", "sheet": 0 }));
    assert_eq!(images(&mut e), 0);
    assert!(e.undo().unwrap());
    assert_eq!(images(&mut e), n);
}

// source: ECMA-376 Part 1, §18.3.1.67 picture
#[test]
fn a_tiny_background_is_drawn_with_a_larger_tile() {
    use base64::Engine as _;
    let mut e = engine();
    run(
        &mut e,
        json!({ "cmd": "setSheetBackground", "sheet": 0, "image": png_of(1, 3) }),
    );
    let list = e.render(&view()).unwrap();
    let tiles: Vec<(&String, f32, f32)> = list
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Image { image, w, h, .. } => Some((image, *w, *h)),
            _ => None,
        })
        .collect();
    // 64 × 1 px across, 22 × 3 px down.
    assert!(!tiles.is_empty() && tiles.len() < 60, "{}", tiles.len());
    assert!(tiles.iter().all(|t| (t.1, t.2) == (48.0, 49.5)));
    let id = tiles[0].0.clone();
    let data = run(&mut e, json!({ "cmd": "cellMedia", "id": id }));
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_str().unwrap())
        .unwrap();
    assert_eq!(bo_sheet::cell_image::pixel_size(&bytes), Some((64, 66)));
}

fn list(e: &mut SheetEngine) {
    for (r, (a, b)) in [("Item", "Qty"), ("a", "3"), ("b", "1"), ("c", "2")]
        .iter()
        .enumerate()
    {
        e.set_input(0, r as u32, 0, a).unwrap();
        e.set_input(0, r as u32, 1, b).unwrap();
    }
}

fn col(e: &SheetEngine, c: u32, n: u32) -> Vec<String> {
    let ws = &e.workbook().unwrap().sheets[0];
    (1..=n)
        .map(|r| {
            ws.cell(r, c)
                .and_then(|x| x.value.as_text())
                .unwrap_or_default()
        })
        .collect()
}

// source: ECMA-376 Part 1, §18.3.1.2 autoFilter, §18.3.1.92 sortState
#[test]
fn reapply_sorts_and_filters_again() {
    for table in [false, true] {
        let mut e = engine();
        list(&mut e);
        let whole = json!({ "r0": 0, "c0": 0, "r1": 3, "c1": 1 });
        let at = json!({ "sheet": 0, "row": 1, "col": 1 });
        let cmd = |name: &str| {
            let mut v = at.clone();
            v["cmd"] = json!(name);
            v
        };
        if table {
            run(
                &mut e,
                json!({ "cmd": "createTable", "sheet": 0, "range": whole }),
            );
        } else {
            run(
                &mut e,
                json!({ "cmd": "toggleFilter", "sheet": 0, "range": whole }),
            );
        }
        assert_eq!(
            run(&mut e, cmd("filterState"))["active"],
            json!(false),
            "{table}"
        );
        assert_eq!(run(&mut e, cmd("reapplyFilter"))["applied"], json!(false));
        run(
            &mut e,
            json!({ "cmd": "sort", "sheet": 0, "range": whole, "hasHeader": true,
                    "keys": [{ "col": 1, "descending": false }] }),
        );
        assert_eq!(col(&e, 0, 3), ["b", "c", "a"]);
        run(
            &mut e,
            json!({ "cmd": "setFilter", "sheet": 0, "col": 0, "row": 0, "filter": { "values": ["b", "a"] } }),
        );
        assert_eq!(
            run(&mut e, cmd("filterState"))["active"],
            json!(true),
            "{table}"
        );
        // b: 1 → 9, c → a: the order and the shown rows are stale until Reapply.
        e.set_input(0, 1, 1, "9").unwrap();
        let v = run(&mut e, cmd("reapplyFilter"));
        assert_eq!(v, json!({ "applied": true, "hidden": 1 }));
        assert_eq!(col(&e, 0, 3), ["c", "a", "b"], "{table}");
        assert!(e.workbook().unwrap().sheets[0].rows[&1].hidden);
        assert!(e.undo().unwrap());
        assert_eq!(col(&e, 0, 3), ["b", "c", "a"]);
    }
}

// source: docs/spec-notes/sheet-queries.md (a table of the same workbook as a source)
#[test]
fn a_query_reads_a_table_of_the_workbook() {
    let mut e = engine();
    list(&mut e);
    e.set_input(0, 1, 1, "2025-03-01").unwrap();
    run(
        &mut e,
        json!({ "cmd": "createTable", "sheet": 0, "range": { "r0": 0, "c0": 0, "r1": 3, "c1": 1 } }),
    );
    let table = e.workbook().unwrap().sheets[0].tables[0].name.clone();
    let source = json!({ "kind": "table", "table": table });
    let v = run(&mut e, json!({ "cmd": "queryInspect", "source": source }));
    assert!(v["error"].is_null(), "{v}");
    assert_eq!(v["preview"]["rowCount"], json!(3));
    let v = run(
        &mut e,
        json!({ "cmd": "querySave", "sheet": 0, "row": 0, "col": 4, "load": "newSheet",
                "query": { "name": "Q", "source": source, "steps": [] } }),
    );
    assert_eq!(v["rows"], json!(3));
    // New values reach the result with a refresh.
    e.set_input(0, 2, 0, "zz").unwrap();
    run(&mut e, json!({ "cmd": "queryRefresh" }));
    let out = v["sheet"].as_u64().unwrap() as usize;
    let ws = &e.workbook().unwrap().sheets[out];
    assert_eq!(ws.cell(2, 0).unwrap().value.as_text().unwrap(), "zz");
    // The first Qty is a date and stays one.
    let xf = e
        .workbook()
        .unwrap()
        .styles
        .xf(ws.cell(1, 1).unwrap().style)
        .unwrap();
    assert_ne!(xf.num_fmt_id, 0);
}
