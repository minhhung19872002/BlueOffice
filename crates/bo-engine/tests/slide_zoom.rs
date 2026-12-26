//! BlueSlide zooms (SLIDE-ZOOM-001): slide / section / summary zooms ([MS-PPTX] §2.8–§2.11)
//! inserted, saved as `mc:AlternateContent` (zoom choice + picture fallback), reopened with
//! their targets and options, previews rendered again when the target changes, unknown markup
//! kept, and the slide show links (target slides, return).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_engine::Engine;
use bo_opc::{Limits, Package};
use serde_json::{json, Value};
use std::path::PathBuf;

fn deck(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide")
        .join(name);
    std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn open_bytes(bytes: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(bytes, "zoom.pptx").unwrap();
    e
}

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let out = e.slide_command_json(&cmd.to_string()).unwrap();
    let r: Value = serde_json::from_str(&out).unwrap();
    assert!(r.get("error").is_none(), "{cmd}: {:?}", r.get("error"));
    r
}

/// Save; with `BO_ZOOM_OUT=<dir>` the file is also written there (OpenXmlValidator).
fn save(e: &Engine, name: &str) -> Vec<u8> {
    let bytes = e.save_pptx().unwrap();
    if let Ok(dir) = std::env::var("BO_ZOOM_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join(name), &bytes).unwrap();
    }
    bytes
}

fn part(bytes: &[u8], name: &str) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap()
}

fn links(e: &mut Engine, slide: usize) -> Vec<Value> {
    let r = run(e, &json!({ "cmd": "show", "slide": slide }));
    r["show"]["links"].as_array().cloned().unwrap_or_default()
}

fn zoom_links(e: &mut Engine, slide: usize) -> Vec<Value> {
    links(e, slide)
        .into_iter()
        .filter(|l| l["action"]["kind"] == "zoom")
        .collect()
}

#[test]
fn slide_zoom_round_trips_with_options_and_show_link() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(&mut e, &json!({ "cmd": "zoomInsertSlides", "slides": [2] }));
    assert_eq!(r["selection"][0]["kind"], "zoom");
    let z = &r["zoom"];
    assert_eq!(z["kind"], "slide");
    assert_eq!(z["objects"][0]["slides"], json!([2]));
    assert_eq!(z["objects"][0]["returnToParent"], true);
    assert_eq!(z["objects"][0]["cover"], false);
    assert_eq!(z["objects"][0]["transitionMs"], Value::Null);

    // Options: no return, zoom transition 1.5 s, no zoom background.
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomOptions", "returnToParent": false, "transition": true,
                 "durationMs": 1500, "showBg": false }),
    );
    let o = &r["zoom"]["objects"][0];
    assert_eq!(o["returnToParent"], false);
    assert_eq!(o["transitionMs"], 1500);
    assert_eq!(o["showBg"], false);

    let l = zoom_links(&mut e, 0);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0]["action"]["slides"], json!([2]));
    assert_eq!(l[0]["action"]["return"], false);
    assert_eq!(l[0]["action"]["transitionMs"], 1500);

    let bytes = save(&e, "slide-zoom-slide.pptx");
    let xml = part(&bytes, "/ppt/slides/slide1.xml");
    assert!(xml.contains("<mc:AlternateContent"), "{xml}");
    assert!(xml.contains(r#"Requires="pslz""#));
    assert!(xml.contains(
        r#"<a:graphicData uri="http://schemas.microsoft.com/office/powerpoint/2016/slidezoom">"#
    ));
    assert!(xml.contains("<pslz:sldZmObj sldId="));
    assert!(xml.contains(r#"returnToParent="0""#));
    assert!(xml.contains(r#"transitionDur="1500""#));
    assert!(xml.contains(r#"showBg="0""#));
    assert!(xml.contains("ppaction://hlinksldjump"));
    let rels = part(&bytes, "/ppt/slides/_rels/slide1.xml.rels");
    assert!(rels.contains("relationships/slide\""), "{rels}");

    // Reopened: same zoom, same link; saved again byte for byte.
    let mut e2 = open_bytes(&bytes);
    let l = zoom_links(&mut e2, 0);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0]["action"]["slides"], json!([2]));
    let again = e2.save_pptx().unwrap();
    assert_eq!(part(&again, "/ppt/slides/slide1.xml"), xml);

    // Undo the options: return is back.
    run(&mut e, &json!({ "cmd": "undo" }));
    let l = zoom_links(&mut e, 0);
    assert_eq!(l[0]["action"]["return"], true);
}

#[test]
fn summary_zoom_creates_slide_sections_and_links() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomInsertSummary", "slides": [1, 3],
                 "names": { "title": "Tổng quan", "summary": "Phần tổng quan",
                            "section": "Phần {n}", "first": "Mở đầu" } }),
    );
    // A new summary slide at index 1.
    assert_eq!(r["info"]["pageCount"], 5);
    assert_eq!(r["slide"], 1);
    let z = &r["zoom"];
    assert_eq!(z["kind"], "summary");
    let objs = z["objects"].as_array().unwrap();
    assert_eq!(objs.len(), 2);
    // Sections: Mở đầu [0], summary [1], [2, 3], [4].
    assert_eq!(objs[0]["slides"], json!([2, 3]));
    assert_eq!(objs[1]["slides"], json!([4]));
    let secs = r["sections"].as_array().unwrap();
    let names: Vec<&str> = secs.iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names[0], "Mở đầu");
    assert_eq!(names[1], "Phần tổng quan");
    assert_eq!(secs.len(), 4);
    assert_eq!(secs[1]["count"], 1);

    // Two links over the summary slide, each its own box, coming back.
    let l = zoom_links(&mut e, 1);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0]["action"]["slides"], json!([2, 3]));
    assert_eq!(l[0]["action"]["return"], true);
    let (a, b) = (&l[0]["rect"], &l[1]["rect"]);
    assert!(a[0].as_f64().unwrap() + a[2].as_f64().unwrap() <= b[0].as_f64().unwrap() + 0.01);

    let bytes = save(&e, "slide-zoom-summary.pptx");
    let xml = part(&bytes, "/ppt/slides/slide5.xml");
    assert!(xml.contains("<psuz:summaryZm>"), "{xml}");
    assert!(xml.contains("<psuz:gridLayout/>"));
    assert!(xml.contains("<p:grpSp>"));
    let pres = part(&bytes, "/ppt/presentation.xml");
    assert!(pres.contains("Phần tổng quan"));

    // Undo: the slide and sections go away in one step.
    let r = run(&mut e, &json!({ "cmd": "undo" }));
    assert_eq!(r["sections"].as_array().map_or(0, Vec::len), 0);
    assert_eq!(r["info"]["pageCount"], 4);

    // Reopened: the same two links.
    let mut e2 = open_bytes(&bytes);
    let l = zoom_links(&mut e2, 1);
    assert_eq!(l.len(), 2);
    assert_eq!(l[1]["action"]["slides"], json!([4]));
}

#[test]
fn section_zoom_and_preview_follows_target() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(
        &mut e,
        &json!({ "cmd": "addSection", "name": "B", "slide": 2, "firstName": "A" }),
    );
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomInsertSections", "sections": [1] }),
    );
    let id = r["selection"][0]["id"].clone();
    assert_eq!(r["zoom"]["kind"], "section");
    assert_eq!(r["zoom"]["objects"][0]["slides"], json!([2, 3]));
    assert_eq!(r["zoom"]["objects"][0]["section"], "B");
    let bytes = save(&e, "slide-zoom-section.pptx");
    let image_of = |bytes: &[u8]| -> Vec<u8> {
        let xml = part(bytes, "/ppt/slides/slide1.xml");
        let rels = part(bytes, "/ppt/slides/_rels/slide1.xml.rels");
        let at = xml
            .find("<p166:blip")
            .or_else(|| xml.find("p166:blipFill"))
            .unwrap();
        let rid = &xml[at..];
        let s = rid.find("r:embed=\"").unwrap() + 9;
        let rid = &rid[s..s + rid[s..].find('"').unwrap()];
        let r = rels.find(&format!("Id=\"{rid}\"")).unwrap();
        let t = rels[r..].find("Target=\"").unwrap() + r + 8;
        let target = &rels[t..t + rels[t..].find('"').unwrap()];
        let name = format!("/ppt/media/{}", target.rsplit('/').next().unwrap());
        let pkg = Package::read(bytes, &Limits::default()).unwrap();
        pkg.part(&name).unwrap().data.clone()
    };
    let before = image_of(&bytes);
    assert!(before.starts_with(b"\x89PNG"));

    // Change the section's first slide: the preview is rendered again.
    run(&mut e, &json!({ "cmd": "goTo", "slide": 2 }));
    run(
        &mut e,
        &json!({ "cmd": "insertShape", "preset": "rect",
                 "rect": { "x": 50, "y": 50, "w": 300, "h": 200 } }),
    );
    let after = image_of(&e.save_pptx().unwrap());
    assert_ne!(before, after);
    // One undo removes the shape and puts the old preview back.
    run(&mut e, &json!({ "cmd": "undo" }));
    assert_eq!(image_of(&e.save_pptx().unwrap()), before);

    // A custom image, then back to the preview.
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    run(&mut e, &json!({ "cmd": "select", "ids": [id] }));
    let png = e.render_png(1, 0.1).unwrap();
    let data = base64::engine::general_purpose::STANDARD.encode(&png);
    let r = run(&mut e, &json!({ "cmd": "zoomImage", "data": data }));
    assert_eq!(r["zoom"]["objects"][0]["cover"], true);
    let saved = e.save_pptx().unwrap();
    assert_eq!(image_of(&saved), png);
    assert!(part(&saved, "/ppt/slides/slide1.xml").contains(r#"imageType="cover""#));
    let r = run(&mut e, &json!({ "cmd": "zoomResetImage" }));
    assert_eq!(r["zoom"]["objects"][0]["cover"], false);
    assert_eq!(image_of(&e.save_pptx().unwrap()), before);

    // Reopened: opening changes nothing, the first edit of the target renders the preview.
    let mut e2 = open_bytes(&bytes);
    run(&mut e2, &json!({ "cmd": "state" }));
    assert_eq!(image_of(&e2.save_pptx().unwrap()), before);
    run(&mut e2, &json!({ "cmd": "goTo", "slide": 2 }));
    run(
        &mut e2,
        &json!({ "cmd": "insertShape", "preset": "ellipse",
                 "rect": { "x": 50, "y": 50, "w": 300, "h": 200 } }),
    );
    assert_ne!(image_of(&e2.save_pptx().unwrap()), before);
}

/// Hand-written zoom markup (another producer's prefixes, an extLst, a fixed summary
/// layout) reads, renders and writes back unchanged; moving it moves the fallback too.
#[test]
fn foreign_markup_is_kept() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomInsertSlides", "slides": [1, 2] }),
    );
    let first = r["selection"][0]["id"].clone();
    let bytes = save(&e, "slide-zoom-two.pptx");
    let xml = part(&bytes, "/ppt/slides/slide1.xml");
    assert_eq!(xml.matches("<pslz:sldZm>").count(), 2);
    let mut e2 = open_bytes(&bytes);
    let l = zoom_links(&mut e2, 0);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0]["action"]["slides"], json!([1]));
    assert_eq!(l[1]["action"]["slides"], json!([2]));
    // Moving one zoom: its fallback picture follows.
    run(&mut e2, &json!({ "cmd": "goTo", "slide": 0 }));
    run(&mut e2, &json!({ "cmd": "select", "ids": [first] }));
    run(
        &mut e2,
        &json!({ "cmd": "transform", "transform": { "kind": "move", "dx": 10, "dy": 20 } }),
    );
    let moved = part(&e2.save_pptx().unwrap(), "/ppt/slides/slide1.xml");
    assert_ne!(moved, xml);
    assert_eq!(moved.matches("<pslz:sldZm>").count(), 2);
}

/// Alpha of the top-left pixel of the zoom preview on slide `slide` (its last picture relationship).
fn preview_corner_alpha(e: &Engine, slide: usize) -> u8 {
    let p = e.presentation().unwrap();
    let s = &p.slides[slide];
    let rel = s
        .info
        .rels
        .iter()
        .rev()
        .find(|r| r.rel_type.ends_with("/image") && !r.external)
        .unwrap();
    let part = bo_opc::resolve_target(&s.info.part_name, &rel.target);
    let data = p.part_data(&part).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(data.to_vec()))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    buf[3]
}

#[test]
fn zoom_background_option_makes_the_preview_transparent() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    run(&mut e, &json!({ "cmd": "zoomInsertSlides", "slides": [2] }));
    // The preview shows the destination with its background: opaque.
    assert_eq!(preview_corner_alpha(&e, 0), 255);
    // showBg="0": the destination's background is left out — the corner (no
    // shape there) is transparent, so the parent slide shows through.
    run(&mut e, &json!({ "cmd": "zoomOptions", "showBg": false }));
    assert_eq!(preview_corner_alpha(&e, 0), 0);
    run(&mut e, &json!({ "cmd": "zoomOptions", "showBg": true }));
    assert_eq!(preview_corner_alpha(&e, 0), 255);
    // One undo step per option change, the preview included.
    run(&mut e, &json!({ "cmd": "undo" }));
    assert_eq!(preview_corner_alpha(&e, 0), 0);
}

/// The sections of a summary zoom picked again: those kept keep their options, pictures and
/// ids; one taken out leaves nothing behind; one step to undo.
#[test]
fn the_sections_of_a_summary_zoom_are_picked_again() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomInsertSummary", "slides": [1, 2, 3], "names": {} }),
    );
    // Sections: [0], summary [1], [2], [3], [4].
    run(
        &mut e,
        &json!({ "cmd": "zoomOptions", "returnToParent": false, "durationMs": 1500 }),
    );
    let ids: Vec<Value> = r["zoom"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].clone())
        .collect();
    let before = save(&e, "slide-zoom-before.pptx");

    let r = run(
        &mut e,
        &json!({ "cmd": "zoomSummarySections", "sections": [4, 0, 2] }),
    );
    let o = r["zoom"]["objects"].as_array().unwrap().clone();
    let slides: Vec<Value> = o.iter().map(|o| o["slides"].clone()).collect();
    assert_eq!(slides, [json!([0]), json!([2]), json!([4])]);
    assert_eq!([&o[1]["id"], &o[2]["id"]], [&ids[0], &ids[2]]);
    assert!(!ids.contains(&o[0]["id"]));
    for o in &o {
        assert_eq!(o["returnToParent"], false);
        assert_eq!(o["transitionMs"], 1500);
    }
    let l = zoom_links(&mut e, 1);
    assert_eq!(l.len(), 3);
    let rects: Vec<Vec<f64>> = l
        .iter()
        .map(|l| serde_json::from_value(l["rect"].clone()).unwrap())
        .collect();
    for (i, a) in rects.iter().enumerate() {
        for b in &rects[i + 1..] {
            assert!(
                a[0] + a[2] <= b[0] + 0.01
                    || b[0] + b[2] <= a[0] + 0.01
                    || a[1] + a[3] <= b[1] + 0.01,
                "{rects:?}"
            );
        }
    }

    let bytes = save(&e, "slide-zoom-repicked.pptx");
    let slide = "/ppt/slides/slide5.xml";
    let xml = part(&bytes, slide);
    assert_eq!(xml.matches("<psuz:summaryZmObj ").count(), 3, "{xml}");
    assert_eq!(xml.matches("<p:pic>").count(), 3);
    assert_eq!(xml.matches("<psuz:gridLayout/>").count(), 1);
    // Every relationship is used, every used one exists.
    let rels = part(&bytes, "/ppt/slides/_rels/slide5.xml.rels");
    for id in rels
        .split(" Id=\"")
        .skip(1)
        .map(|r| r.split('"').next().unwrap())
    {
        let layout = rels.contains(&format!("Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout\""));
        assert!(layout || xml.contains(&format!("\"{id}\"")), "{id}: {rels}");
    }
    let mut back = open_bytes(&bytes);
    assert_eq!(zoom_links(&mut back, 1).len(), 3);

    run(&mut e, &json!({ "cmd": "undo" }));
    assert_eq!(
        part(&save(&e, "slide-zoom-undone.pptx"), slide),
        part(&before, slide)
    );

    // Moved and resized: the grid stays in the zoom's box.
    let r = run(
        &mut e,
        &json!({ "cmd": "transform", "transform": { "kind": "move", "dx": 15, "dy": -40 } }),
    );
    let b = r["selection"][0]["rect"].clone();
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomSummarySections", "sections": [3] }),
    );
    assert_eq!(r["selection"][0]["rect"], b);
    let bytes = save(&e, "slide-zoom-moved.pptx");
    let xml = part(&bytes, slide);
    let l = zoom_links(&mut e, 1);
    assert_eq!(l.len(), 1);
    // The fallback picture sits where the object is.
    let off = |tag: &str| {
        let at = xml.find(tag).unwrap();
        let x = &xml[at..];
        x[x.find("<a:off").unwrap()..x.find("</a:xfrm>").unwrap()].to_owned()
    };
    assert_eq!(off("<psuz:summaryZmObj "), off("<p:pic>"));

    let bad: Value = serde_json::from_str(
        &e.slide_command_json(&json!({"cmd":"zoomSummarySections","sections":[]}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(bad["error"], "noTarget");
}

/// A zoom inside a group: selected on its own, its options change and are saved.
#[test]
fn a_zoom_in_a_group_takes_options() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomInsertSlides", "slides": [1, 2] }),
    );
    let ids: Vec<Value> = r["selection"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    run(&mut e, &json!({ "cmd": "group" }));
    let r = run(&mut e, &json!({ "cmd": "select", "ids": [ids[0]] }));
    assert_eq!(r["zoom"]["kind"], "slide", "{}", r["selection"]);
    let r = run(
        &mut e,
        &json!({ "cmd": "zoomOptions", "returnToParent": false, "showBg": false }),
    );
    assert_eq!(r["zoom"]["objects"][0]["returnToParent"], false);
    let bytes = save(&e, "slide-zoom-group.pptx");
    let xml = part(&bytes, "/ppt/slides/slide1.xml");
    assert_eq!(xml.matches("returnToParent=\"0\"").count(), 1, "{xml}");
    assert_eq!(xml.matches("showBg=\"0\"").count(), 1);
    let mut back = open_bytes(&bytes);
    let l = zoom_links(&mut back, 0);
    assert_eq!(l.len(), 2);
    assert_eq!(l[0]["action"]["return"], false);
    assert_eq!(l[1]["action"]["return"], true);
}

/// A summary zoom that was moved or resized: its hot areas follow at once, not only after
/// the deck was saved and opened again.
#[test]
fn the_areas_of_a_moved_summary_zoom_follow() {
    let mut e = open_bytes(&deck("slide-edit-text.pptx"));
    run(&mut e, &json!({ "cmd": "goTo", "slide": 0 }));
    run(
        &mut e,
        &json!({ "cmd": "zoomInsertSummary", "slides": [1, 3], "names": {} }),
    );
    let rects = |e: &mut Engine| -> Vec<Vec<f64>> {
        zoom_links(e, 1)
            .iter()
            .map(|l| serde_json::from_value(l["rect"].clone()).unwrap())
            .collect()
    };
    let before = rects(&mut e);
    run(
        &mut e,
        &json!({ "cmd": "transform", "transform": { "kind": "move", "dx": 15, "dy": -40 } }),
    );
    let after = rects(&mut e);
    for (a, b) in before.iter().zip(&after) {
        assert!(
            (b[0] - a[0] - 15.0).abs() < 0.01 && (b[1] - a[1] + 40.0).abs() < 0.01,
            "{before:?} {after:?}"
        );
    }
    let mut back = open_bytes(&e.save_pptx().unwrap());
    for (a, b) in after.iter().zip(&rects(&mut back)) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01));
    }
}
