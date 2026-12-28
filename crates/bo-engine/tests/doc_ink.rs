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
    // A tagged PDF and PDF/A have the strokes too.
    for choices in [
        bo_pdf::ExportChoices {
            tagged: true,
            ..Default::default()
        },
        bo_pdf::ExportChoices {
            pdfa: Some(bo_pdf::PdfA::A2b),
            ..Default::default()
        },
    ] {
        let size = |e: &Engine| e.export_pdf_with(&choices).unwrap().len();
        let (with, without) = (size(&back), size(&doc()));
        assert!(with > without + 200, "{choices:?}: {with} {without}");
    }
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

/// A document with an empty drawing canvas in its second paragraph; its frame on the page.
fn canvas_doc() -> (Engine, [f64; 4]) {
    let mut e = doc();
    let r = run(&mut e, &json!({"cmd": "insertCanvas"}));
    let c = r["ink"]["canvases"].as_array().unwrap().clone();
    assert_eq!(c.len(), 1);
    let rect = serde_json::from_value(c[0]["rect"].clone()).unwrap();
    (e, rect)
}

fn canvas(e: &mut Engine) -> [f64; 4] {
    let r = run(e, &json!({"cmd": "inkInfo"}));
    serde_json::from_value(r["ink"]["canvases"][0]["rect"].clone()).unwrap()
}

fn kinds(e: &Engine) -> Vec<String> {
    e.doc_objects()
        .unwrap()
        .iter()
        .map(|o| {
            serde_json::to_value(o.kind)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned()
        })
        .collect()
}

// [MS-ODRAWXML] wordprocessingCanvas
#[test]
fn a_canvas_holds_the_ink_drawn_on_it() {
    let (mut e, [x, y, w, h]) = canvas_doc();
    // As wide as the text (A4 or Letter with its margins); the caret is behind it.
    assert!(w > 400.0 && h > 200.0, "{w} x {h}");
    assert_eq!(kinds(&e), ["canvas"]);
    assert!(!e.doc_objects().unwrap()[0].selected);

    add(
        &mut e,
        0,
        &line([x + 40.0, y + 40.0], [x + 140.0, y + 90.0]),
    );
    // Still one object: the stroke is on the canvas.
    assert_eq!(kinds(&e), ["canvas"]);
    let all = ink(&mut e);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["at"].as_array().unwrap().len(), 3);
    assert!(near(point(&all[0], 0), [x + 40.0, y + 40.0]));
    assert!(near(point(&all[0], 20), [x + 140.0, y + 90.0]));
    assert!(red_paths(&e, 0) > 0);

    // A stroke that leaves the canvas is drawn on the page.
    add(&mut e, 0, &line([x + 40.0, y + 40.0], [x + 60.0, y - 60.0]));
    assert_eq!(kinds(&e).iter().filter(|k| *k == "ink").count(), 1);
    run(&mut e, &json!({"cmd": "undo"}));

    // What is on it goes with it.
    run(
        &mut e,
        &json!({"cmd": "setSelection", "selection": {"anchor": {"p": 0, "o": 0}, "focus": {"p": 0, "o": 0}}}),
    );
    run(&mut e, &json!({"cmd": "splitParagraph"}));
    let moved = canvas(&mut e);
    assert!(moved[1] > y + 5.0);
    let now = ink(&mut e);
    assert!(near(point(&now[0], 0), [x + 40.0, moved[1] + 40.0]));

    // One undo step each: the paragraph, the stroke, the canvas.
    run(&mut e, &json!({"cmd": "undo"}));
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(ink(&mut e), Vec::<Value>::new());
    assert_eq!(kinds(&e), ["canvas"]);
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(kinds(&e), Vec::<String>::new());
}

#[test]
fn ink_on_a_canvas_is_erased_moved_converted_and_hidden_there() {
    let (mut e, [x, y, w, _]) = canvas_doc();
    add(
        &mut e,
        0,
        &line([x + 40.0, y + 40.0], [x + 140.0, y + 40.0]),
    );
    add(&mut e, 0, &rectangle(x + 200.0, y + 60.0, 90.0, 60.0));
    let all = ink(&mut e);
    assert_eq!(all.len(), 2);

    // Moved together, and no further than the edge.
    let at: Vec<_> = all.iter().map(|o| o["at"].clone()).collect();
    run(
        &mut e,
        &json!({"cmd": "moveInk", "objects": at, "dx": 10.0, "dy": 5.0}),
    );
    assert!(near(point(&ink(&mut e)[0], 0), [x + 50.0, y + 45.0]));
    run(
        &mut e,
        &json!({"cmd": "moveInk", "objects": [at[0]], "dx": 5000.0, "dy": 0.0}),
    );
    let o = &ink(&mut e)[0];
    let end = o["rect"][0].as_f64().unwrap() + o["rect"][2].as_f64().unwrap();
    assert!((end - (x + w)).abs() < 0.1, "{end}");
    run(&mut e, &json!({"cmd": "undo"}));

    // The points under the eraser.
    run(
        &mut e,
        &json!({"cmd": "eraseInk", "page": 0, "points": [[x + 100.0, y + 30.0], [x + 100.0, y + 60.0]], "radius": 6.0, "mode": "point"}),
    );
    let left = ink(&mut e);
    assert_eq!(left.len(), 2);
    assert_eq!(left[0]["strokes"].as_array().unwrap().len(), 2);
    assert!(near(point(&left[0], 0), [x + 50.0, y + 45.0]));

    // Hidden, it is not drawn; the canvas stays.
    run(&mut e, &json!({"cmd": "hideInk", "hidden": true}));
    assert_eq!(red_paths(&e, 0), 0);
    run(&mut e, &json!({"cmd": "hideInk", "hidden": false}));
    assert!(red_paths(&e, 0) > 0);

    // A rectangle becomes a shape on the canvas.
    let r = run(
        &mut e,
        &json!({"cmd": "inkToShapes", "objects": [left[1]["at"]]}),
    );
    assert_eq!(r["ink"]["converted"]["shapes"][0]["kind"], "rectangle");
    assert_eq!(kinds(&e), ["canvas"]);
    assert_eq!(ink(&mut e).len(), 1);

    // A canvas comes apart into its shapes and ink.
    let sel = e.doc_objects().unwrap()[0].selection;
    run(&mut e, &json!({"cmd": "setSelection", "selection": sel}));
    run(&mut e, &json!({"cmd": "ungroupDrawing"}));
    let mut k = kinds(&e);
    k.sort();
    assert_eq!(k, ["ink", "shape"]);
    run(&mut e, &json!({"cmd": "undo"}));

    run(&mut e, &json!({"cmd": "deleteInk"}));
    assert_eq!(ink(&mut e), Vec::<Value>::new());
    assert_eq!(kinds(&e), ["canvas"]);
}

#[test]
fn a_canvas_is_saved_and_opens_again_with_what_is_on_it() {
    let (mut e, [x, y, ..]) = canvas_doc();
    // Empty first.
    let bytes = e.save_docx().unwrap();
    let mut again = Engine::with_bundled_fonts();
    again.open(&bytes, "canvas.docx").unwrap();
    assert_eq!(kinds(&again), ["canvas"]);

    add(
        &mut e,
        0,
        &line([x + 40.0, y + 40.0], [x + 140.0, y + 90.0]),
    );
    run(
        &mut e,
        &json!({"cmd": "addInk", "page": 0, "autoShape": true, "stroke": {
            "points": rectangle(x + 200.0, y + 60.0, 90.0, 60.0), "color": "1F6FD0", "width": 2.0}}),
    );
    assert_eq!(ink(&mut e).len(), 1);
    let was = ink(&mut e);
    let bytes = e.save_docx().unwrap();
    let mut again = Engine::with_bundled_fonts();
    again.open(&bytes, "canvas.docx").unwrap();
    assert_eq!(kinds(&again), ["canvas"]);
    let now = ink(&mut again);
    assert_eq!(now.len(), 1);
    assert!(near(point(&now[0], 0), point(&was[0], 0)));
    assert!(near(point(&now[0], 20), point(&was[0], 20)));
    // Unchanged it is written back as it was; drawn on again it keeps everything.
    assert_eq!(again.save_docx().unwrap().len(), bytes.len());
    add(
        &mut again,
        0,
        &line([x + 40.0, y + 100.0], [x + 140.0, y + 100.0]),
    );
    let bytes = again.save_docx().unwrap();
    let mut third = Engine::with_bundled_fonts();
    third.open(&bytes, "canvas.docx").unwrap();
    assert_eq!(ink(&mut third).len(), 2);
    let sel = third.doc_objects().unwrap()[0].selection;
    run(
        &mut third,
        &json!({"cmd": "setSelection", "selection": sel}),
    );
    run(&mut third, &json!({"cmd": "ungroupDrawing"}));
    let mut k = kinds(&third);
    k.sort();
    assert_eq!(k, ["ink", "ink", "shape"]);
}

#[test]
fn formats_without_canvases_get_a_picture() {
    let (mut e, [x, y, ..]) = canvas_doc();
    let without = e.export_pdf().unwrap();
    add(
        &mut e,
        0,
        &line([x + 40.0, y + 40.0], [x + 140.0, y + 90.0]),
    );
    let with = e.export_pdf().unwrap();
    assert_ne!(with, without);
    let odt = e.export_as("odt").unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odt, "canvas.odt").unwrap();
    assert_eq!(kinds(&back), ["picture"]);
    let html = |e: &Engine| String::from_utf8(e.export_as("html").unwrap()).unwrap();
    let shown = html(&e);
    assert!(shown.contains("data:image/png;base64,"));
    // Hidden ink is left out, the canvas is not.
    run(&mut e, &json!({"cmd": "hideInk", "hidden": true}));
    let hidden = html(&e);
    assert!(hidden.contains("data:image/png;base64,") && hidden != shown);
}

/// A second Delete or arrow key sent before the first answer names a stroke by a place where
/// another one stands by then.
#[test]
fn a_command_for_a_stroke_does_not_hit_the_one_that_took_its_place() {
    let mut e = doc();
    for y in [200.0, 240.0, 280.0] {
        add(&mut e, 0, &line([100.0, y], [200.0, y]));
    }
    let all = ink(&mut e);
    let named = |cmd: &str, o: &Value| json!({"cmd": cmd, "objects": [o["at"]], "parts": [o["part"]], "dx": 5.0, "dy": 0.0});
    // The strokes stand one behind the other in the text: find one whose place is taken over.
    let first = all
        .iter()
        .min_by_key(|o| o["at"][1].as_u64())
        .unwrap()
        .clone();
    run(&mut e, &named("deleteInk", &first));
    let left = ink(&mut e);
    assert_eq!(left.len(), 2);
    assert!(left.iter().any(|o| o["at"] == first["at"]));
    for cmd in ["deleteInk", "moveInk", "inkToShapes"] {
        assert_eq!(refused(&mut e, &named(cmd, &first)), "noInk", "{cmd}");
        assert_eq!(ink(&mut e), left, "{cmd}");
    }
    // One that is gone keeps the others from being touched too.
    let o = json!({"cmd": "deleteInk", "objects": [left[0]["at"], first["at"]],
        "parts": [left[0]["part"], first["part"]]});
    assert_eq!(refused(&mut e, &o), "noInk");
    assert_eq!(ink(&mut e), left);
    // A stroke moved twice is still the same one.
    run(&mut e, &named("moveInk", &left[0]));
    run(&mut e, &named("moveInk", &left[0]));
    let now = ink(&mut e);
    let (a, b) = (point(&left[0], 0), point(&now[0], 0));
    assert!(near([a[0] + 10.0, a[1]], b), "{a:?} {b:?}");
}

#[test]
fn ink_on_a_canvas_moves_twice_under_its_name() {
    let (mut e, [x, y, ..]) = canvas_doc();
    for dy in [40.0, 80.0] {
        add(&mut e, 0, &line([x + 40.0, y + dy], [x + 90.0, y + dy]));
    }
    let o = ink(&mut e)[1].clone();
    let step =
        json!({"cmd": "moveInk", "objects": [o["at"]], "parts": [o["part"]], "dx": 7.0, "dy": 0.0});
    run(&mut e, &step);
    run(&mut e, &step);
    let (a, b) = (point(&o, 0), point(&ink(&mut e)[1], 0));
    assert!(near([a[0] + 14.0, a[1]], b), "{a:?} {b:?}");
}
