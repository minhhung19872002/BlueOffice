//! Layout dialog of BlueDoc: size and position in percent of the page or its margins
//! ([MS-DOCX] `wp14:sizeRelH`, `sizeRelV`, `pctPosHOffset`, `pctPosVOffset`) and Lock aspect
//! ratio (ECMA-376 Part 1, §20.1.2.2.19 graphicFrameLocks).

use bo_engine::Engine;
use serde_json::{json, Value};

fn run(e: &mut Engine, v: &Value) -> Value {
    let out = e.command_json(&v.to_string()).expect("command");
    serde_json::from_str(&out).expect("json")
}

fn ok(e: &mut Engine, v: &Value) -> Value {
    let r = run(e, v);
    assert!(r.get("error").is_none_or(Value::is_null), "{v}: {r}");
    r
}

/// A page of 600 × 800 pt with margins of 100 pt (50 at the top) and a selected shape.
fn with_shape() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("s.docx").expect("doc");
    page(&mut e, 12_000);
    let r = ok(
        &mut e,
        &json!({"cmd": "insertShape", "preset": "rect", "width": 144, "height": 72}),
    );
    assert_eq!(r["drawing"]["at"], 0);
    select(&mut e);
    e
}

fn page(e: &mut Engine, width: i32) {
    ok(
        e,
        &json!({"cmd": "setPageSetup", "scope": "document", "setup": {
            "width": width, "height": 16_000, "marginTop": 1_000, "marginBottom": 2_000,
            "marginLeft": 2_000, "marginRight": 2_000, "header": 500, "footer": 500}}),
    );
}

fn select(e: &mut Engine) {
    ok(
        e,
        &json!({"cmd": "selectDrawing", "selection":
            {"anchor": {"p": 0, "o": 0}, "focus": {"p": 0, "o": 3}}}),
    );
}

fn layout(e: &mut Engine) -> Value {
    run(e, &json!({"cmd": "drawingLayout"}))["drawingLayout"].clone()
}

/// The frame of the shape on its page.
fn frame(e: &mut Engine) -> [f64; 4] {
    let r = run(e, &json!({"cmd": "pictureInfo"}));
    ["x", "y", "w", "h"].map(|k| r["drawing"][k].as_f64().expect("frame"))
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.06)
}

fn document_xml(bytes: &[u8]) -> String {
    let pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).expect("package");
    String::from_utf8_lossy(&pkg.part("/word/document.xml").expect("part").data).into_owned()
}

fn relative(e: &mut Engine) {
    ok(
        e,
        &json!({"cmd": "setDrawingLayout",
            "horizontal": {"relative": "margin", "percent": 10},
            "vertical": {"relative": "page", "percent": 25},
            "relativeWidth": {"relative": "margin", "percent": 50},
            "relativeHeight": {"relative": "topMargin", "percent": 80}}),
    );
}

#[test]
fn percentages_place_and_size_the_object_and_follow_the_page() {
    let mut e = with_shape();
    relative(&mut e);
    // 10 % of the 400 pt between the margins from the left one; a quarter down the page.
    let placed = [140.0, 200.0, 200.0, 40.0];
    assert!(near(frame(&mut e), placed), "{:?}", frame(&mut e));
    let l = layout(&mut e);
    assert_eq!(l["horizontal"]["relative"], "margin", "{l}");
    assert_eq!(l["horizontal"]["percent"], 10.0, "{l}");
    assert_eq!(l["relativeWidth"]["percent"], 50.0, "{l}");
    assert_eq!(l["areasH"]["margin"], json!([100.0, 400.0]), "{l}");

    // Another page width: one step with the object, undone together.
    page(&mut e, 14_000);
    let wide = [150.0, 200.0, 250.0, 40.0];
    assert!(near(frame(&mut e), wide), "{:?}", frame(&mut e));
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(near(frame(&mut e), placed), "{:?}", frame(&mut e));
    ok(&mut e, &json!({"cmd": "undo"}));
    let l = layout(&mut e);
    assert!(
        l["relativeWidth"].is_null() && l["horizontal"]["percent"].is_null(),
        "{l}"
    );
}

#[test]
fn a_size_or_place_set_by_hand_ends_the_percentage() {
    let mut e = with_shape();
    relative(&mut e);
    ok(
        &mut e,
        &json!({"cmd": "pictureSize", "width": 90, "height": 40}),
    );
    let l = layout(&mut e);
    assert!(l["relativeWidth"].is_null(), "{l}");
    assert_eq!(l["relativeHeight"]["percent"], 80.0, "{l}");
    ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "horizontal": {"relative": "page", "offset": 30},
            "height": 60}),
    );
    let l = layout(&mut e);
    assert!(l["horizontal"]["percent"].is_null(), "{l}");
    assert!(l["relativeHeight"].is_null(), "{l}");
    assert_eq!(l["vertical"]["percent"], 25.0, "{l}");
    assert!(near(frame(&mut e), [30.0, 200.0, 90.0, 60.0]));
}

#[test]
fn percentages_and_the_lock_survive_docx() {
    let mut e = with_shape();
    relative(&mut e);
    ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "lockAspect": true}),
    );
    let bytes = e.save_docx().expect("save");
    let xml = document_xml(&bytes);
    for want in [
        "mc:Ignorable=\"wp14\"",
        "<wp14:pctPosHOffset>10000</wp14:pctPosHOffset>",
        "<wp14:pctPosVOffset>25000</wp14:pctPosVOffset>",
        "<wp14:sizeRelH relativeFrom=\"margin\"><wp14:pctWidth>50000</wp14:pctWidth></wp14:sizeRelH>",
        "<wp14:sizeRelV relativeFrom=\"topMargin\"><wp14:pctHeight>80000</wp14:pctHeight></wp14:sizeRelV>",
        // For applications without percentages: 140 pt from the page.
        "<mc:Fallback><wp:positionH relativeFrom=\"page\"><wp:posOffset>1778000</wp:posOffset>",
        "noChangeAspect=\"1\"",
    ] {
        assert!(xml.contains(want), "{want} in {xml}");
    }

    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "s.docx").expect("open");
    select(&mut back);
    assert_eq!(layout(&mut back), layout(&mut e));
    assert_eq!(layout(&mut back)["lockAspect"], true);
    // The reopened object still follows its page.
    page(&mut back, 14_000);
    assert!(near(frame(&mut back), [150.0, 200.0, 250.0, 40.0]));
}

#[test]
fn a_picture_keeps_its_proportions_unless_unlocked() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("s.docx").expect("doc");
    let png = include_bytes!("../../../apps/desktop/src-tauri/icons/128x128.png");
    e.insert_image(png.to_vec(), "p.png").expect("picture");
    select(&mut e);
    assert_eq!(layout(&mut e)["lockAspect"], true);
    let r = ok(
        &mut e,
        &json!({"cmd": "setDrawingLayout", "lockAspect": false}),
    );
    assert!(r["drawing"]["picture"].is_null(), "{r}");
    assert_eq!(r["format"]["drawing"]["lockAspect"], false, "{r}");
    // The unlocked state is kept, also when nothing else of the picture changed.
    let bytes = e.save_docx().expect("save");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "s.docx").expect("open");
    select(&mut back);
    assert_eq!(layout(&mut back)["lockAspect"], false);
    ok(
        &mut back,
        &json!({"cmd": "setDrawingLayout", "lockAspect": true}),
    );
    let xml = document_xml(&back.save_docx().expect("save"));
    assert!(xml.contains("noChangeAspect=\"1\""), "{xml}");
}

#[test]
fn wrong_percentages_are_refused() {
    let mut e = with_shape();
    for bad in [
        json!({"relativeWidth": {"relative": "column", "percent": 50}}),
        json!({"horizontal": {"relative": "character", "percent": 50}}),
        json!({"relativeHeight": {"relative": "leftMargin", "percent": 50}}),
    ] {
        let mut v = json!({"cmd": "setDrawingLayout"});
        for (k, x) in bad.as_object().expect("object") {
            v[k] = x.clone();
        }
        assert_eq!(run(&mut e, &v)["error"], "badPosition", "{v}");
    }
}
