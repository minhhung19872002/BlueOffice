//! Hand drawing in documents (CORE-INK-001 in BlueDoc): the Draw tab commands, saving and
//! opening, PDF, Hide Ink and Ink to Shape.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let v: Value = serde_json::from_str(&e.command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(v["error"].is_null(), "{cmd}: {}", v["error"]);
    v
}

fn refused(e: &mut Engine, cmd: &Value) -> String {
    let v: Value = serde_json::from_str(&e.command_json(&cmd.to_string()).unwrap()).unwrap();
    v["error"].as_str().unwrap_or_default().to_owned()
}

/// Two paragraphs of several lines, the caret after "Hello".
fn doc() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("ink.docx").unwrap();
    let text = "The quick brown fox jumps over the lazy dog. ".repeat(8);
    run(&mut e, &json!({"cmd": "insertText", "text": text}));
    run(&mut e, &json!({"cmd": "splitParagraph"}));
    run(&mut e, &json!({"cmd": "insertText", "text": "Hello"}));
    e
}

fn line(from: [f64; 2], to: [f64; 2]) -> Vec<[f64; 2]> {
    (0..=20)
        .map(|i| {
            let t = f64::from(i) / 20.0;
            [
                from[0] + (to[0] - from[0]) * t,
                from[1] + (to[1] - from[1]) * t,
            ]
        })
        .collect()
}

fn add(e: &mut Engine, page: usize, points: &[[f64; 2]]) -> Value {
    run(
        e,
        &json!({"cmd": "addInk", "page": page, "stroke": {
            "points": points, "color": "C8261E", "width": 3.0,
            "pressure": points.iter().map(|_| 0.5).collect::<Vec<_>>(),
            "times": (0..points.len()).map(|i| i as f64 * 8.0).collect::<Vec<_>>(),
        }}),
    )
}

fn ink(e: &mut Engine) -> Vec<Value> {
    run(e, &json!({"cmd": "inkInfo"}))["ink"]["objects"]
        .as_array()
        .unwrap()
        .clone()
}

fn point(o: &Value, i: usize) -> [f64; 2] {
    let p = &o["strokes"][0]["points"][i];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.15 && (a[1] - b[1]).abs() < 0.15
}

/// Filled paths of the red pen on a page.
fn red_paths(e: &Engine, page: usize) -> usize {
    e.page_json(page).unwrap().matches("[200,38,30,").count()
}

#[test]
fn a_stroke_lies_where_it_was_drawn_and_leaves_the_text_alone() {
    let mut e = doc();
    let before = e.page_json(0).unwrap();
    let r = add(&mut e, 0, &line([150.0, 200.0], [300.0, 260.0]));
    assert_eq!(r["dirty"], json!([0]));
    assert!(r["ink"]["objects"].is_null());
    let o = ink(&mut e);
    assert_eq!(o.len(), 1);
    assert_eq!(o[0]["page"], 0);
    assert!(near(point(&o[0], 0), [150.0, 200.0]), "{}", o[0]);
    assert!(near(point(&o[0], 20), [300.0, 260.0]));
    // Pressure 0.5 draws the nominal width.
    let w = o[0]["strokes"][0]["points"][3][2].as_f64().unwrap();
    assert!((w - 3.0).abs() < 0.1, "{w}");
    assert_eq!(red_paths(&e, 0), 1);
    // The caret stays in "Hello", and typing goes on there.
    let caret = &r["selection"]["focus"];
    let object = bo_model::index::OBJECT.len_utf8();
    assert_eq!(*caret, json!({"p": 1, "o": object + "Hello".len()}));
    run(&mut e, &json!({"cmd": "insertText", "text": "!"}));
    let p = bo_model::index::para_by_id(e.document().unwrap(), 1).unwrap();
    assert!(p.plain_text().contains("Hello!"), "{}", p.plain_text());
    // One step each.
    run(&mut e, &json!({"cmd": "undo"}));
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(ink(&mut e), [] as [Value; 0]);
    assert_eq!(e.page_json(0).unwrap(), before);
    run(&mut e, &json!({"cmd": "redo"}));
    assert!(near(point(&ink(&mut e)[0], 0), [150.0, 200.0]));
}

#[test]
fn a_page_with_ink_can_be_drawn_on_again() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("ink.docx").unwrap();
    run(
        &mut e,
        &json!({"cmd": "insertText", "text": "One paragraph"}),
    );
    for i in 0..4 {
        let y = 200.0 + 40.0 * f64::from(i);
        add(&mut e, 0, &line([100.0, y], [200.0, y + 10.0]));
    }
    let objects = ink(&mut e);
    assert_eq!(objects.len(), 4);
    for (i, o) in objects.iter().enumerate() {
        let y = o["strokes"][0]["points"][0][1].as_f64().unwrap();
        assert!((y - 200.0 - 40.0 * i as f64).abs() < 0.1, "{i}: {y}");
    }
}

#[test]
fn an_empty_paragraph_keeps_its_height() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("ink.docx").unwrap();
    run(
        &mut e,
        &json!({"cmd": "formatText", "format": {"kind": "size", "halfPoints": 80}}),
    );
    run(&mut e, &json!({"cmd": "splitParagraph"}));
    run(&mut e, &json!({"cmd": "insertText", "text": "Below"}));
    let y = |e: &Engine| {
        e.layout().unwrap().pages[0]
            .lines
            .iter()
            .map(|l| l.top)
            .fold(0.0, f32::max)
    };
    let before = y(&e);
    add(&mut e, 0, &line([80.0, 80.0], [120.0, 90.0]));
    assert!((y(&e) - before).abs() < 0.01, "{} {}", y(&e), before);
}

#[test]
fn saved_ink_opens_again_and_goes_into_the_pdf() {
    let mut e = doc();
    add(&mut e, 0, &line([150.0, 200.0], [300.0, 260.0]));
    run(
        &mut e,
        &json!({"cmd": "addInk", "page": 0, "stroke": {
            "points": line([80.0, 300.0], [200.0, 300.0]), "color": "FFE600", "width": 14.0,
            "highlighter": true }}),
    );
    let shown = ink(&mut e);
    let page = e.page_json(0).unwrap();
    let plain = {
        let p = doc();
        p.export_pdf().unwrap().len()
    };
    let bytes = e.save_docx().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "ink.docx").unwrap();
    let again = ink(&mut back);
    assert_eq!(again.len(), 2);
    for (a, b) in shown.iter().zip(&again) {
        for i in [0, 10, 20] {
            assert!(near(point(a, i), point(b, i)), "{a} {b}");
        }
        assert_eq!(
            a["strokes"][0]["highlighter"],
            b["strokes"][0]["highlighter"]
        );
        assert_eq!(a["strokes"][0]["color"], b["strokes"][0]["color"]);
    }
    assert_eq!(
        back.page_json(0).unwrap().matches("\"Path\"").count(),
        page.matches("\"Path\"").count()
    );
    // In the PDF: vector strokes, not a picture.
    let pdf = back.export_pdf().unwrap();
    assert!(pdf.len() > plain + 200, "{} {plain}", pdf.len());
    assert!(!String::from_utf8_lossy(&pdf).contains("/Subtype /Image"));
}

#[test]
fn erasing_takes_whole_strokes_or_the_points_under_the_eraser() {
    let mut e = doc();
    add(&mut e, 0, &line([100.0, 200.0], [300.0, 200.0]));
    add(&mut e, 0, &line([100.0, 240.0], [300.0, 240.0]));
    let cut = json!({"cmd": "eraseInk", "page": 0, "points": [[200.0, 190.0], [200.0, 210.0]],
        "radius": 6.0, "mode": "point"});
    let r = run(&mut e, &cut);
    let o = r["ink"]["objects"].as_array().unwrap();
    assert_eq!(o.len(), 2);
    let split = o
        .iter()
        .find(|o| near(point(o, 0), [100.0, 200.0]))
        .unwrap();
    assert_eq!(split["strokes"].as_array().unwrap().len(), 2);
    let last = split["strokes"][1]["points"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert!(near(
        [last[0].as_f64().unwrap(), last[1].as_f64().unwrap()],
        [300.0, 200.0]
    ));
    // The whole second stroke.
    let whole = json!({"cmd": "eraseInk", "page": 0, "points": [[150.0, 240.0]], "radius": 6.0});
    assert_eq!(
        run(&mut e, &whole)["ink"]["objects"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Nothing under it: no undo step.
    let none = json!({"cmd": "eraseInk", "page": 0, "points": [[500.0, 700.0]], "radius": 6.0});
    let len = e.session().unwrap().history_len();
    run(&mut e, &none);
    assert_eq!(e.session().unwrap().history_len(), len);
    run(&mut e, &json!({"cmd": "undo"}));
    run(&mut e, &json!({"cmd": "undo"}));
    let o = ink(&mut e);
    assert_eq!(o.len(), 2);
    assert!(o
        .iter()
        .all(|o| o["strokes"].as_array().unwrap().len() == 1));
    // Erased ink is not in the file.
    run(&mut e, &json!({"cmd": "deleteInk"}));
    assert_eq!(ink(&mut e), [] as [Value; 0]);
    let bytes = e.save_docx().unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    assert!(pkg.parts().iter().all(|p| !p.name.contains("/ink/")));
}

#[test]
fn erasing_turned_ink_leaves_the_rest_where_it_is() {
    let mut e = doc();
    add(&mut e, 0, &line([100.0, 200.0], [300.0, 200.0]));
    let sel = e.doc_objects().unwrap()[0].selection;
    run(&mut e, &json!({"cmd": "setSelection", "selection": sel}));
    run(&mut e, &json!({"cmd": "pictureRotate", "degrees": 90}));
    let o = ink(&mut e);
    // Turned a quarter about its centre (200, 200).
    assert!(near(point(&o[0], 0), [200.0, 100.0]), "{}", o[0]);
    let r = run(
        &mut e,
        &json!({"cmd": "eraseInk", "page": 0, "points": [[200.0, 260.0]], "radius": 5.0,
            "mode": "point"}),
    );
    let left = &r["ink"]["objects"][0];
    assert!(near(point(left, 0), [200.0, 100.0]), "{left}");
    let last = left["strokes"][1]["points"]
        .as_array()
        .unwrap()
        .last()
        .unwrap();
    assert!(near(
        [last[0].as_f64().unwrap(), last[1].as_f64().unwrap()],
        [200.0, 300.0]
    ));
}

#[test]
fn ink_is_moved_and_stays_on_its_page() {
    let mut e = doc();
    run(&mut e, &json!({"cmd": "insertPageBreak"}));
    run(&mut e, &json!({"cmd": "insertText", "text": "Second page"}));
    add(&mut e, 1, &line([100.0, 300.0], [200.0, 320.0]));
    let o = ink(&mut e);
    assert_eq!(o[0]["page"], 1);
    assert!(near(point(&o[0], 0), [100.0, 300.0]), "{}", o[0]);
    let r = run(
        &mut e,
        &json!({"cmd": "moveInk", "objects": [o[0]["at"]], "dx": 20.0, "dy": -30.0}),
    );
    let m = &r["ink"]["objects"][0];
    assert_eq!(m["page"], 1);
    assert!(near(point(m, 0), [120.0, 270.0]), "{m}");
    assert_eq!(
        refused(
            &mut e,
            &json!({"cmd": "moveInk", "objects": [[0, 5]], "dx": 1.0, "dy": 0.0})
        ),
        "noInk"
    );
}

#[test]
fn hidden_ink_is_neither_seen_nor_printed_and_drawing_shows_it_again() {
    let mut e = doc();
    add(&mut e, 0, &line([100.0, 200.0], [300.0, 200.0]));
    let len = e.session().unwrap().history_len();
    let shown_pdf = e.export_pdf().unwrap().len();
    let r = run(&mut e, &json!({"cmd": "hideInk", "hidden": true}));
    assert_eq!(r["ink"]["hidden"], true);
    assert_eq!(r["dirty"], json!([0]));
    assert_eq!(red_paths(&e, 0), 0);
    assert!(e.export_pdf().unwrap().len() < shown_pdf);
    // Not a change of the document, and saved all the same.
    assert_eq!(e.session().unwrap().history_len(), len);
    let bytes = e.save_docx().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "ink.docx").unwrap();
    assert!(!back.doc_hide_ink());
    assert_eq!(red_paths(&back, 0), 1);
    let r = add(&mut e, 0, &line([100.0, 220.0], [300.0, 220.0]));
    assert_eq!(r["ink"]["hidden"], false);
    assert_eq!(red_paths(&e, 0), 2);
}

#[test]
fn the_replay_gets_the_page_without_its_ink() {
    let mut e = doc();
    let clean = e.page_json(0).unwrap();
    add(&mut e, 0, &line([100.0, 200.0], [300.0, 200.0]));
    let r = run(&mut e, &json!({"cmd": "inkInfo", "backdrop": 0}));
    let b = &r["ink"]["backdrop"];
    let clean: Value = serde_json::from_str(&clean).unwrap();
    assert_eq!(b["commands"], clean["commands"]);
    assert_eq!(r["ink"]["objects"][0]["strokes"][0]["times"][1], 8.0);
}

fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    let c = [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]];
    c.windows(2).flat_map(|s| line(s[0], s[1])).collect()
}

#[test]
fn ink_becomes_shapes_in_its_place() {
    let mut e = doc();
    add(&mut e, 0, &rectangle(150.0, 200.0, 120.0, 60.0));
    // A scribble is not a shape.
    let scribble: Vec<[f64; 2]> = (0..60)
        .map(|i| {
            let t = f64::from(i);
            [
                100.0 + t * 2.0,
                400.0 + 20.0 * (t * 0.9).sin() + (t * 0.37).cos() * 15.0,
            ]
        })
        .collect();
    add(&mut e, 0, &scribble);
    let r = run(&mut e, &json!({"cmd": "inkToShapes"}));
    let c = &r["ink"]["converted"];
    assert_eq!(c["shapes"], json!([{"kind": "rectangle"}]));
    assert_eq!(c["kept"], 1);
    assert_eq!(r["ink"]["objects"].as_array().unwrap().len(), 1);
    let objects = e.doc_objects().unwrap();
    let shape = objects
        .iter()
        .find(|o| o.kind == bo_engine::doc_objects::ObjectKind::Shape)
        .unwrap();
    assert!(objects
        .iter()
        .any(|o| o.kind == bo_engine::doc_objects::ObjectKind::Ink));
    let f = shape.frame.unwrap();
    assert!(
        (f.x - 150.0).abs() < 1.5 && (f.y - 200.0).abs() < 1.5,
        "{f:?}"
    );
    assert!((f.w - 120.0).abs() < 3.0 && (f.h - 60.0).abs() < 3.0);
    // One step back: both are ink again.
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(ink(&mut e).len(), 2);
}

#[test]
fn the_automatic_mode_draws_shapes_and_arrowheads() {
    let mut e = doc();
    let auto = |e: &mut Engine, points: Vec<[f64; 2]>, attach: &Value| {
        run(
            e,
            &json!({"cmd": "addInk", "page": 0, "autoShape": true, "attachTo": attach,
                "stroke": {"points": points, "color": "1F5FBF", "width": 3.0}}),
        )
    };
    let r = auto(&mut e, line([100.0, 200.0], [300.0, 200.0]), &Value::Null);
    let shape = r["ink"]["converted"]["shapes"][0].clone();
    assert_eq!(shape["kind"], "line");
    assert_eq!(ink(&mut e), [] as [Value; 0]);
    let r = auto(&mut e, line([285.0, 188.0], [300.0, 200.0]), &shape["at"]);
    assert_eq!(r["ink"]["converted"]["shapes"][0]["kind"], "arrow");
    assert_eq!(e.doc_objects().unwrap().len(), 1);
    let bytes = e.save_docx().unwrap();
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let xml = String::from_utf8_lossy(&pkg.part("/word/document.xml").unwrap().data).into_owned();
    assert!(xml.contains("tailEnd") && xml.contains("1F5FBF"), "{xml}");
}

#[test]
fn a_read_only_document_is_not_drawn_on() {
    let mut e = doc();
    add(&mut e, 0, &line([100.0, 200.0], [300.0, 200.0]));
    run(&mut e, &json!({"cmd": "setReadOnly", "on": true}));
    let stroke = json!({"points": [[1.0, 1.0], [9.0, 9.0]], "color": "000000", "width": 1.0});
    for c in [
        json!({"cmd": "addInk", "page": 0, "stroke": stroke}),
        json!({"cmd": "eraseInk", "page": 0, "points": [[150.0, 200.0]], "radius": 5.0}),
        json!({"cmd": "deleteInk"}),
    ] {
        assert!(!refused(&mut e, &c).is_empty(), "{c}");
    }
    assert_eq!(ink(&mut e).len(), 1);
}

#[test]
fn bad_strokes_are_refused() {
    let mut e = doc();
    let s = json!({"points": [], "color": "000000", "width": 1.0});
    assert_eq!(
        refused(&mut e, &json!({"cmd": "addInk", "page": 0, "stroke": s})),
        "badInk"
    );
    let s = json!({"points": [[1.0, 1.0]], "color": "000000", "width": 1.0});
    assert_eq!(
        refused(&mut e, &json!({"cmd": "addInk", "page": 9, "stroke": s})),
        "inkPlace"
    );
    // A dot is a stroke.
    add(&mut e, 0, &[[100.0, 100.0]]);
    assert_eq!(ink(&mut e).len(), 1);
}

#[test]
fn formats_without_ink_get_a_picture() {
    let mut e = doc();
    add(&mut e, 0, &line([100.0, 200.0], [300.0, 220.0]));
    let html = String::from_utf8(e.export_as("html").unwrap()).unwrap();
    assert!(html.contains("data:image/png;base64,"));
    let odt = e.export_as("odt").unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odt, "ink.odt").unwrap();
    let media = &back.document().unwrap().media;
    assert!(
        media.values().any(|b| b.starts_with(b"\x89PNG")),
        "{:?}",
        media.keys()
    );
    run(&mut e, &json!({"cmd": "hideInk", "hidden": true}));
    let html = String::from_utf8(e.export_as("html").unwrap()).unwrap();
    assert!(!html.contains("data:image/png"));
}
