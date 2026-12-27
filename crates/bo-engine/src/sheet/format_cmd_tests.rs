//! Format Cells: what the dialog reads is what it wrote, in the file too, in one undo step.

use super::readable_code;
use crate::sheet::SheetEngine;
use serde_json::{json, Value};

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
}

fn rng(a1: &str) -> Value {
    let r = bo_model::sheet::CellRange::parse(a1).unwrap();
    json!({ "r0": r.first.row, "c0": r.first.col, "r1": r.last.row, "c1": r.last.col })
}

fn read(e: &mut SheetEngine, a1: &str) -> Value {
    run(
        e,
        json!({ "cmd": "rangeFormat", "sheet": 0, "ranges": [rng(a1)] }),
    )
}

fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.set_locale("en-US");
    e.new_workbook("Book1.xlsx").unwrap();
    e
}

#[test]
fn the_whole_dialog_is_one_step_and_survives_the_file() {
    let mut e = engine();
    let before = read(&mut e, "B2:C3");
    // An untouched cell has the font of the Normal style, its colour too.
    let normal = [
        &before["fontName"],
        &before["fontSize"],
        &before["fontColor"],
    ];
    assert_eq!(json!(normal), before["normalFont"]);
    let patch = json!({
        "numFmt": "0.000", "fontName": "Arial", "fontSize": 14.0, "bold": true, "italic": true,
        "underline": "doubleAccounting", "strike": true, "vertAlign": "superscript",
        "fontColor": "C00000", "hAlign": "distributed", "vAlign": "justify", "wrap": true,
        "indent": 2, "rotation": 45, "shrink": true, "readingOrder": 2, "justifyLastLine": true,
        "locked": false, "formulaHidden": true,
        "gradient": { "path": false, "degree": 45.0, "inner": [0.0, 0.0, 0.0, 0.0],
            "stops": [[0.0, "FFFFFF"], [0.5, "FF0000"], [1.0, "FFFFFF"]] },
    });
    let edges = json!([
        { "edge": "top", "style": "mediumDashDotDot", "color": "0000FF" },
        { "edge": "innerVertical", "style": "slantDashDot" },
        { "edge": "diagonalDown", "style": "double", "color": "00B050" },
    ]);
    let r = run(
        &mut e,
        json!({ "cmd": "setRangeFormat", "sheet": 0, "ranges": [rng("B2:C3")],
            "patch": patch, "edges": edges }),
    );
    assert_eq!(r["ok"], true);
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.set_locale("en-US");
    back.open(&bytes, "Book1.xlsx").unwrap();
    for e in [&mut e, &mut back] {
        let s = read(e, "B2:C3");
        for (k, v) in patch.as_object().unwrap() {
            if k == "gradient" {
                assert_eq!(&s["fill"]["gradient"], v);
            } else {
                assert_eq!(&s[k], v, "{k}");
            }
        }
        let l = &s["edges"];
        assert_eq!(
            l["top"],
            json!({ "style": "mediumDashDotDot", "color": "0000FF" })
        );
        assert_eq!(
            l["innerVertical"],
            json!({ "style": "slantDashDot", "color": "" })
        );
        assert_eq!(
            l["diagonalDown"],
            json!({ "style": "double", "color": "00B050" })
        );
        assert_eq!(l["bottom"], json!({ "style": "", "color": "" }));
        // Half of these cells are plain.
        let mixed = read(e, "B2:D3");
        assert_eq!(mixed["bold"], Value::Null);
        assert_eq!(mixed["fill"], Value::Null);
    }
    assert!(e.undo().unwrap());
    assert_eq!(read(&mut e, "B2:C3"), before);
}

#[test]
fn samples_and_codes() {
    let mut e = engine();
    e.set_inputs(0, &[(0, 0, "1234.5".into())]).unwrap();
    let s = run(
        &mut e,
        json!({ "cmd": "numberSamples", "sheet": 0, "row": 0, "col": 0, "items": [
            { "code": "#,##0.00" }, { "code": "0_);[Red](0)", "value": -7.0 }, { "code": "wrong" } ] }),
    );
    assert_eq!(s[0]["text"], "1,234.50");
    assert_eq!(
        s[1],
        json!({ "text": "(7)", "color": "FF0000", "valid": true })
    );
    assert_eq!(s[2]["valid"], false);
    for ok in [
        "General",
        "#,##0 [$₫-42A]",
        "[h]:mm:ss",
        "h:mm AM/PM",
        "0.0E+00",
        r#""x"0\y"#,
        "_-* #,##0_-;;;@",
    ] {
        assert!(readable_code(ok), "{ok}");
    }
    for no in ["\"open", "[Red", "0;0;0;0;0", "total", "0\\"] {
        assert!(!readable_code(no), "{no}");
    }
    let r = run(
        &mut e,
        json!({ "cmd": "setRangeFormat", "sheet": 0, "ranges": [rng("A1")],
            "patch": { "numFmt": "total" } }),
    );
    assert_eq!(r, json!({ "ok": false, "problem": "numFmt" }));
}

#[test]
fn a_theme_colour_stays_one_in_the_file() {
    let mut e = engine();
    let colors = run(&mut e, json!({ "cmd": "themeColors" }));
    let accent = colors["accent1"].as_str().unwrap().to_owned();
    run(
        &mut e,
        json!({ "cmd": "setRangeFormat", "sheet": 0, "ranges": [rng("A1")],
            "patch": { "fillColor": format!("{accent}@4,0"), "fillPattern": "keep",
                "fontColor": format!("{accent}@5,-0.25") },
            "edges": [{ "edge": "top", "style": "thin", "color": format!("{accent}@4,0.4") }] }),
    );
    run(
        &mut e,
        json!({ "cmd": "setTabColor", "sheet": 0, "color": format!("{accent}@4,0") }),
    );
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "Book1.xlsx").unwrap();
    // Shown as the theme draws it.
    assert_eq!(read(&mut back, "A1")["fill"]["color"], accent);
    let wb = back.workbook().unwrap();
    let themes = |c: &Option<bo_model::sheet::SheetColor>| {
        c.as_ref().map(|c| (c.theme, c.tint, c.rgb.clone()))
    };
    assert_eq!(
        themes(&wb.sheets[0].props.tab_color),
        Some((Some(4), None, None))
    );
    let has = |theme: u32, tint: Option<f64>, list: Vec<&Option<bo_model::sheet::SheetColor>>| {
        list.into_iter()
            .any(|c| themes(c) == Some((Some(theme), tint, None)))
    };
    let s = &wb.styles;
    assert!(has(
        5,
        Some(-0.25),
        s.fonts.iter().map(|f| &f.color).collect()
    ));
    assert!(has(
        4,
        Some(0.4),
        s.borders.iter().map(|b| &b.top.color).collect()
    ));
}

#[test]
fn an_own_number_format_can_be_deleted() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("a.xlsx").unwrap();
    e.set_input(0, 0, 0, "5").unwrap();
    let run = |e: &mut SheetEngine, c: serde_json::Value| e.exec_json(&c.to_string()).unwrap();
    let at = serde_json::json!({ "r0": 0, "c0": 0, "r1": 0, "c1": 0 });
    let set = serde_json::json!({ "cmd": "format", "sheet": 0, "range": at,
        "patch": { "numFmt": "0.0 \"kg\"" } });
    run(&mut e, set);
    assert_eq!(e.cell(0, 0, 0).unwrap().display, "5,0 kg");
    let drop = serde_json::json!({ "cmd": "dropNumberFormats", "sheet": 0,
        "codes": ["0.0 \"kg\"", "0.00"] });
    assert!(run(&mut e, drop).contains('1'));
    assert_eq!(e.cell(0, 0, 0).unwrap().display, "5");
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "a.xlsx").unwrap();
    assert_eq!(back.workbook().unwrap().styles.num_fmts.len(), 0);
    e.undo().unwrap();
    assert_eq!(e.cell(0, 0, 0).unwrap().display, "5,0 kg");
}
