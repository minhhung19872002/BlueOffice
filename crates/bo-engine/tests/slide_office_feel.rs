//! BlueSlide commands added for everyday behaviour of presentation programs (pass 2 of
//! docs/parity/office-behaviour-slide.md): shape boxes for an immediate selection, superscript
//! and subscript, the font dialog's attributes, the format painter and the header and footer of
//! slides — through the JSON commands, saved, reopened and undone.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::{SlideCommand, SlideEditResult};
use bo_engine::Engine;
use bo_model::slide::{Fill, GraphicContent, ShapeNode, TextRun};
use std::path::PathBuf;

const DECK: &str = "slide-text-bullets.pptx";

fn open() -> Engine {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide")
        .join(DECK);
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(&p).unwrap(), DECK).unwrap();
    e
}

fn try_run(e: &mut Engine, json: &str) -> SlideEditResult {
    let cmd: SlideCommand =
        serde_json::from_str(json).unwrap_or_else(|err| panic!("{json}: {err}"));
    e.slide_command(cmd).unwrap()
}

fn run(e: &mut Engine, json: &str) -> SlideEditResult {
    let r = try_run(e, json);
    assert!(r.error.is_none(), "{json}: {:?}", r.error);
    r
}

fn reopen(e: &Engine) -> Engine {
    let bytes = e.save_pptx().unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, DECK).unwrap();
    back
}

fn json<T: serde::Serialize>(v: &T) -> serde_json::Value {
    serde_json::to_value(v).unwrap()
}

/// Kinds of the header / footer placeholders of slide `i`.
fn hf_kinds(e: &Engine, i: usize) -> Vec<String> {
    let p = e.presentation().unwrap();
    p.slides[i]
        .data
        .shapes
        .iter()
        .filter_map(|n| n.nv()?.placeholder.as_ref()?.kind.clone())
        .filter(|k| k == "dt" || k == "ftr" || k == "sldNum")
        .collect()
}

#[test]
fn shape_boxes_match_the_engine_hit_test() {
    let mut e = open();
    let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
    let boxes = json(&r)["shapeBoxes"].clone();
    assert_eq!(boxes["tolerance"], 3.0);
    let shapes = boxes["shapes"].as_array().unwrap();
    // Slide 1: title and subtitle, bottom to top; their boxes are the selection boxes.
    assert_eq!(shapes.len(), 2);
    let all = run(&mut e, r#"{"cmd":"selectAll"}"#);
    for s in shapes {
        let id = s["id"].as_u64().unwrap();
        let sel = all
            .selection
            .iter()
            .find(|x| u64::from(x.id) == id)
            .unwrap();
        assert_eq!(s["boxes"][0], json(&sel.rect));
        // A click at the centre of the box hits that shape (the topmost one there).
        let (cx, cy) = (sel.rect.cx, sel.rect.cy);
        let hit = run(&mut e, &format!(r#"{{"cmd":"hitTest","x":{cx},"y":{cy}}}"#));
        assert_eq!(hit.hits.unwrap(), vec![u32::try_from(id).unwrap()]);
    }
    // A query: the selection stays.
    let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
    assert_eq!(r.selection.len(), 2);
}

#[test]
fn shape_boxes_tell_the_text_and_the_unfilled_inside() {
    let mut e = open();
    let zone = |r: &SlideEditResult, id: u64| {
        json(r)["shapeBoxes"]["shapes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["id"].as_u64() == Some(id))
            .unwrap()
            .clone()
    };
    // The written title: a box around its lines, smaller than the unfilled placeholder.
    let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
    let title = json(&r)["shapeBoxes"]["shapes"][0].clone();
    assert_eq!(title["hollow"], true);
    let (w, h) = (
        title["text"]["w"].as_f64().unwrap(),
        title["text"]["h"].as_f64().unwrap(),
    );
    assert!(w > 0.0 && w < title["rect"]["w"].as_f64().unwrap());
    assert!(h > 0.0 && h < title["rect"]["h"].as_f64().unwrap());
    // Emptied, a click anywhere inside the placeholder starts typing.
    let id = title["id"].as_u64().unwrap();
    run(&mut e, r#"{"cmd":"click","x":400,"y":160}"#);
    run(&mut e, r#"{"cmd":"setText","text":""}"#);
    let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
    let empty = zone(&r, id);
    assert_eq!(empty["text"], empty["rect"]);
}

/// Clicks beside and below the text, posted to the reference app: `txBox` with `noFill` takes
/// them, a shape with `noFill` and a text box without a fill element let them through.
#[test]
fn an_unfilled_text_box_takes_a_click_beside_its_text() {
    let hollow = |from: &str, to: &str| {
        let mut e = open();
        run(
            &mut e,
            r#"{"cmd":"insertTextBox","text":"Short","rect":{"x":40,"y":300,"w":200,"h":60}}"#,
        );
        let mut pkg =
            bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
        let name = "/ppt/slides/slide1.xml";
        let xml = String::from_utf8(pkg.part(name).unwrap().data.clone()).unwrap();
        let at = xml.rfind("txBox=\"1\"").unwrap();
        let (head, tail) = xml.split_at(at);
        assert!(from.is_empty() || tail.contains(from), "{tail}");
        let new = format!("{head}{}", tail.replacen(from, to, 1));
        pkg.put_part(name, new.into_bytes());
        let mut e = Engine::with_bundled_fonts();
        e.open(&pkg.write().unwrap(), DECK).unwrap();
        let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
        let shapes = json(&r)["shapeBoxes"]["shapes"].clone();
        shapes.as_array().unwrap().last().unwrap()["hollow"] == true
    };
    assert!(!hollow("", ""));
    assert!(hollow("txBox=\"1\"", ""));
    assert!(hollow("<a:noFill/>", ""));
}

#[test]
fn an_equation_is_met_on_its_glyphs_only() {
    let name = "slide-equation.pptx";
    let deck = include_bytes!("../../../tests/corpus/slide/slide-equation.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(deck, name).unwrap();
    let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
    let shapes = json(&r)["shapeBoxes"]["shapes"].clone();
    let s = shapes.as_array().unwrap().iter().find(|s| s["id"] == 5);
    let s = s.unwrap();
    assert_eq!(s["hollow"], true);
    let at = |k: &str| s["text"][k].as_f64().unwrap();
    // The reference app: text from 440.5 to 495.5 and from 291.6 to 313.2 pt; clicks at
    // y = 291 – 310 go into it, those at 314 – 350 through the box.
    let near = |got: f64, want: f64| assert!((got - want).abs() < 6.0, "{got} for {want}");
    near(at("cx") - at("w") / 2.0, 440.5);
    near(at("cx") + at("w") / 2.0, 495.5);
    near(at("cy") - at("h") / 2.0, 291.6);
    near(at("cy") + at("h") / 2.0, 313.2);
}

/// The equation box of slide 1 in `mc:AlternateContent`, as other software writes it: picked on
/// its glyphs, moved and copied, both branches kept in the saved file.
#[test]
fn an_equation_in_alternate_content_is_a_shape() {
    let deck = include_bytes!("../../../tests/corpus/slide/slide-equation.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(deck, "slide-equation.pptx").unwrap();
    let slide = |e: &Engine| {
        let pkg =
            bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
        let part = pkg.part("/ppt/slides/slide1.xml").unwrap();
        String::from_utf8(part.data.clone()).unwrap()
    };
    let before = slide(&e);
    // On the glyphs (the reference app: 440.7 – 495.3 × 147.6 – 169.2 pt).
    let boxes = json(&run(&mut e, r#"{"cmd":"shapeBoxes"}"#))["shapeBoxes"]["shapes"].clone();
    let zone = boxes.as_array().unwrap().iter().find(|s| s["id"] == 4);
    let text = &zone.unwrap()["text"];
    let (x, y) = (text["cx"].as_f64().unwrap(), text["cy"].as_f64().unwrap());
    assert!((x - 468.0).abs() < 3.0 && (y - 158.4).abs() < 3.0);
    let r = run(&mut e, r#"{"cmd":"click","x":468,"y":158}"#);
    assert_eq!(r.selection[0].id, 4);
    assert!(r.selection[0].equation);
    // 10 pt = 127000 EMU: the box of the choice and of the fallback move, nothing else changes.
    run(
        &mut e,
        r#"{"cmd":"transform","transform":{"kind":"move","dx":10,"dy":0},"snap":false}"#,
    );
    let (was, now) = (
        r#"<a:off x="3657600" y="1828800"/>"#,
        r#"<a:off x="3784600" y="1828800"/>"#,
    );
    assert_eq!(before.matches(was).count(), 2);
    let moved = slide(&e);
    assert_eq!(moved, before.replace(was, now));
    // A copy has an id of its own, the same in both branches.
    let r = run(&mut e, r#"{"cmd":"duplicate"}"#);
    let copy = slide(&e);
    assert_eq!(copy.matches("<mc:AlternateContent").count(), 2);
    let id = format!(r#"id="{}""#, r.selection[0].id);
    assert_ne!(r.selection[0].id, 4);
    assert_eq!(copy.matches(id.as_str()).count(), 2);
    run(&mut e, r#"{"cmd":"undo"}"#);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(slide(&e), before);
}

#[test]
fn a_selected_table_takes_the_table_commands_without_a_cell() {
    let mut e = open();
    let r = run(&mut e, r#"{"cmd":"insertTable","rows":3,"cols":2}"#);
    let id = r.selection[0].id;
    let rows = |e: &Engine| {
        let p = e.presentation().unwrap();
        let t = p.slides[0].data.shapes.iter().find_map(|n| match n {
            ShapeNode::Frame(g) => match &g.content {
                GraphicContent::Table(t) => Some(t.rows.len()),
                GraphicContent::Other(_) => None,
            },
            _ => None,
        });
        t.unwrap()
    };
    assert_eq!(rows(&e), 3);
    // Below the whole table; the table itself stays selected.
    let r = run(&mut e, r#"{"cmd":"tableInsertRow","below":true}"#);
    assert_eq!(rows(&e), 4);
    assert!(r.table.is_none());
    assert_eq!(r.selection[0].id, id);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(rows(&e), 3);
}

#[test]
fn superscript_subscript_caps_spacing_and_double_strike() {
    let mut e = open();
    // The title of slide 1 (108,81 720×162): select "Báo" (3 characters).
    run(&mut e, r#"{"cmd":"click","x":400,"y":160}"#);
    run(&mut e, r#"{"cmd":"textSelect","start":0,"end":3}"#);
    let r = run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"baseline","value":30000}}"#,
    );
    assert_eq!(r.format.baseline, 30000);
    let r = run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"baseline","value":-25000}}"#,
    );
    assert_eq!(r.format.baseline, -25000);
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"caps","value":"small"}}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"spacing","points":3}}"#,
    );
    let r = run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"doubleStrike"}}"#,
    );
    assert_eq!(r.format.caps.as_deref(), Some("small"));
    assert_eq!(r.format.spacing, Some(3.0));
    assert!(r.format.double_strike);
    // Saved as rPr@baseline / @cap / @spc / @strike (§21.1.2.3.9).
    let back = reopen(&e);
    let p = back.presentation().unwrap();
    let ShapeNode::Shape(title) = &p.slides[0].data.shapes[0] else {
        panic!("title");
    };
    let TextRun::Run { props, text } = &title.text.as_ref().unwrap().paragraphs[0].runs[0] else {
        panic!("run");
    };
    assert_eq!(text, "Báo");
    assert_eq!(props.baseline, Some(-25000));
    assert_eq!(props.cap.as_deref(), Some("small"));
    assert_eq!(props.spc, Some(300));
    assert_eq!(props.strike.as_deref(), Some("dblStrike"));
    // Ctrl+Space: the character formatting goes, the text takes the placeholder's again.
    let r = run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"clearChar"}}"#,
    );
    assert_eq!(r.format.baseline, 0);
    assert_eq!(r.format.caps, None);
    assert_eq!(r.format.spacing, None);
    assert!(!r.format.double_strike);
    run(&mut e, r#"{"cmd":"undo"}"#);
    // 0 puts the text back on the line.
    let r = run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"baseline","value":0}}"#,
    );
    assert_eq!(r.format.baseline, 0);
}

#[test]
fn format_painter_copies_text_and_shape_formatting() {
    let mut e = open();
    // Text: bold + 40 pt on "Báo", painted onto "kinh".
    run(&mut e, r#"{"cmd":"click","x":400,"y":160}"#);
    run(&mut e, r#"{"cmd":"textSelect","start":0,"end":3}"#);
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"bold","value":true}}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"size","points":40}}"#,
    );
    run(&mut e, r#"{"cmd":"copyFormat"}"#);
    // "Báo cáo kết quả kinh doanh": "kinh" is 16..20.
    run(&mut e, r#"{"cmd":"textSelect","start":16,"end":20}"#);
    let r = run(&mut e, r#"{"cmd":"pasteFormat"}"#);
    assert!(r.format.bold);
    assert_eq!(r.format.size, Some(40.0));
    // One undo step takes it back.
    let r = run(&mut e, r#"{"cmd":"undo"}"#);
    assert!(!r.format.bold || r.format.size != Some(40.0));
    run(&mut e, r#"{"cmd":"textExit"}"#);

    // Shapes: a red rectangle painted onto a new ellipse keeps the ellipse's geometry.
    run(&mut e, r#"{"cmd":"insertShape","preset":"rect"}"#);
    run(&mut e, r#"{"cmd":"setFill","color":"FF0000"}"#);
    run(&mut e, r#"{"cmd":"copyFormat"}"#);
    let r = run(
        &mut e,
        r#"{"cmd":"insertShape","preset":"ellipse","rect":{"x":10,"y":10,"w":50,"h":40}}"#,
    );
    let id = r.selection[0].id;
    run(&mut e, r#"{"cmd":"pasteFormat"}"#);
    let p = e.presentation().unwrap();
    let painted = p.slides[0]
        .data
        .shapes
        .iter()
        .find(|n| n.nv().is_some_and(|nv| nv.id == id))
        .unwrap();
    let ShapeNode::Shape(s) = painted else {
        panic!("shape");
    };
    assert!(matches!(&s.props.fill, Some(Fill::Solid(_))));
    // The geometry (§20.1.9.18 prstGeom) is the ellipse's own.
    assert!(format!("{:?}", s.props.geometry).contains("ellipse"));
    // Nothing taken yet in a fresh editor: refused.
    let mut fresh = open();
    run(&mut fresh, r#"{"cmd":"click","x":400,"y":160}"#);
    assert_eq!(
        try_run(&mut fresh, r#"{"cmd":"pasteFormat"}"#)
            .error
            .as_deref(),
        Some("noFormat")
    );
}

#[test]
fn header_and_footer_on_slides() {
    let mut e = open();
    let r = run(&mut e, r#"{"cmd":"headerFooterInfo"}"#);
    let info = json(&r)["headerFooter"].clone();
    assert_eq!(info["slideNumber"], false);
    assert!(info.get("footer").is_none());

    // Apply to all, not on the title slide (slide 1 uses the title slide layout).
    run(
        &mut e,
        r#"{"cmd":"headerFooter","all":true,"spec":{"slideNumber":true,"footer":"Bluestar","date":{"text":"11/11/2026","auto":false},"notOnTitle":true}}"#,
    );
    assert_eq!(hf_kinds(&e, 0), Vec::<String>::new());
    for i in 1..3 {
        let mut k = hf_kinds(&e, i);
        k.sort();
        assert_eq!(k, ["dt", "ftr", "sldNum"]);
    }
    run(&mut e, r#"{"cmd":"goTo","slide":1}"#);
    let info = json(&run(&mut e, r#"{"cmd":"headerFooterInfo"}"#))["headerFooter"].clone();
    assert_eq!(info["slideNumber"], true);
    assert_eq!(info["footer"], "Bluestar");
    assert_eq!(info["date"]["text"], "11/11/2026");
    assert_eq!(info["date"]["auto"], false);
    assert_eq!(info["notOnTitle"], true);

    // Saved and reopened: the slide number is a `slidenum` field (§21.1.2.2.4).
    let back = reopen(&e);
    let p = back.presentation().unwrap();
    let num = p.slides[2]
        .data
        .shapes
        .iter()
        .find_map(|n| match n {
            ShapeNode::Shape(s)
                if s.nv.placeholder.as_ref().and_then(|ph| ph.kind.as_deref())
                    == Some("sldNum") =>
            {
                Some(s.text.clone().unwrap())
            }
            _ => None,
        })
        .unwrap();
    assert!(matches!(
        &num.paragraphs[0].runs[0],
        TextRun::Field { kind: Some(k), .. } if k == "slidenum"
    ));

    // Applied to the current slide only, without the footer: the footer goes, one undo step.
    run(
        &mut e,
        r#"{"cmd":"headerFooter","spec":{"slideNumber":true}}"#,
    );
    assert_eq!(hf_kinds(&e, 1), ["sldNum"]);
    assert_eq!(hf_kinds(&e, 2).len(), 3);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(hf_kinds(&e, 1).len(), 3);
}

#[test]
fn an_unfilled_box_holding_an_equation_is_met_by_a_click() {
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/corpus/slide/slide-equation.pptx"),
    )
    .unwrap();
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "slide-equation.pptx").unwrap();
    // The text box of the equation; it has no fill and no text beside it.
    let r = run(&mut e, r#"{"cmd":"click","x":468,"y":324}"#);
    assert!(r.selection[0].equation);
    let id = u64::from(r.selection[0].id);
    let r = run(&mut e, r#"{"cmd":"shapeBoxes"}"#);
    let shapes = json(&r)["shapeBoxes"]["shapes"].clone();
    let zones = |hit: bool| {
        shapes
            .as_array()
            .unwrap()
            .iter()
            .find(|s| (s["id"].as_u64() == Some(id)) == hit)
            .unwrap()
            .clone()
    };
    // The glyphs are a zone of their own, like text; the title is met in the same way.
    assert!(zones(true)["text"]["w"].as_f64().unwrap() > 0.0);
    assert_eq!(zones(false)["hollow"], true);
}
