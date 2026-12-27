//! Ribbon commands that give a ready-made look: Quick Styles, theme effects, WordArt, Reset and
//! text to SmartArt — through the JSON commands, saved, reopened and undone.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{Fill, ShapeNode, TextRun};
use serde_json::Value;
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

fn try_run(e: &mut Engine, json: &str) -> Value {
    serde_json::from_str(&e.slide_command_json(json).unwrap()).unwrap()
}

fn run(e: &mut Engine, json: &str) -> Value {
    let r = try_run(e, json);
    assert!(r.get("error").is_none_or(Value::is_null), "{json}: {r}");
    r
}

/// Saved and opened again: what the file holds. With `BO_STYLE_OUT` the file is also written
/// there, for the schema validator.
fn reopen(e: &Engine, name: &str) -> Engine {
    let bytes = e.save_pptx().unwrap();
    if let Ok(dir) = std::env::var("BO_STYLE_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join(format!("{name}.pptx")), &bytes).unwrap();
    }
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, DECK).unwrap();
    back
}

fn shapes(e: &Engine, slide: usize) -> &[ShapeNode] {
    &e.presentation().unwrap().slides[slide].data.shapes
}

fn add_shape(e: &mut Engine) -> u64 {
    let r = run(
        e,
        r#"{"cmd":"insertShape","preset":"roundRect","rect":{"x":100,"y":100,"w":200,"h":100}}"#,
    );
    r["selection"][0]["id"].as_u64().unwrap()
}

#[test]
fn gallery_lists_styles_in_theme_colours() {
    let mut e = open();
    let r = run(&mut e, r#"{"cmd":"styleGallery"}"#);
    let g = &r["styleGallery"];
    assert_eq!(g["columns"], 7);
    assert_eq!(g["themeRows"], 6);
    let quick = g["quick"].as_array().unwrap();
    assert_eq!(quick.len(), 63);
    assert_eq!(g["wordArt"].as_array().unwrap().len(), 20);
    assert_eq!(g["effects"].as_array().unwrap().len(), 8);
    // Every filled style has a colour and every tile text colour is opaque.
    for (i, q) in quick.iter().enumerate() {
        let filled = !q["fill"].as_array().unwrap().is_empty();
        assert_eq!(filled, i / 7 != 6, "style {i}: {q}");
        assert!(q["text"].as_str().unwrap().ends_with("ff"));
    }
    // Columns differ, and the see-through row is half opaque.
    assert_ne!(quick[8]["fill"], quick[9]["fill"]);
    assert!(quick[50]["fill"][0].as_str().unwrap().ends_with("80"));
    // A query is no edit.
    assert_eq!(r["canUndo"], false);
}

#[test]
fn quick_style_replaces_the_look_of_a_shape() {
    let mut e = open();
    let id = add_shape(&mut e);
    run(&mut e, r#"{"cmd":"setFill","color":"FF0000"}"#);
    let before = shapes(&e, 0).last().unwrap().clone();
    run(&mut e, r#"{"cmd":"quickStyle","style":37}"#);
    let check = |e: &Engine| {
        let n = shapes(e, 0)
            .iter()
            .find(|n| n.nv().is_some_and(|nv| u64::from(nv.id) == id))
            .unwrap();
        let ShapeNode::Shape(s) = n else { panic!() };
        // Row 5 (intense), column 2 (accent 2); the red fill is gone.
        assert!(s.props.fill.is_none());
        let st = s.style.as_ref().unwrap();
        assert_eq!(
            (st.ln_ref.idx, st.fill_ref.idx, st.effect_ref.idx),
            (0, 3, 3)
        );
        assert_eq!(
            st.fill_ref.color,
            Some(bo_model::slide::Color::scheme("accent2"))
        );
    };
    check(&e);
    check(&reopen(&e, "quick"));
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(shapes(&e, 0).last().unwrap(), &before);
    // Out of range, and nothing selected.
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"quickStyle","style":63}"#)["error"],
        "badPreset"
    );
    run(&mut e, r#"{"cmd":"select","ids":[]}"#);
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"quickStyle","style":1}"#)["error"],
        "noSelection"
    );
}

// source: §20.1.9.18 prstGeom — Change Shape keeps the box, the text and the formatting.
#[test]
fn change_shape_keeps_everything_but_the_outline() {
    use bo_model::slide::Geometry;
    let mut e = open();
    add_shape(&mut e);
    run(&mut e, r#"{"cmd":"setFill","color":"FF0000"}"#);
    let before = shapes(&e, 0).last().unwrap().clone();
    run(&mut e, r#"{"cmd":"changeShape","preset":"hexagon"}"#);
    let now = shapes(&e, 0).last().unwrap().clone();
    let ShapeNode::Shape(mut s) = now.clone() else {
        panic!()
    };
    assert_eq!(
        s.props.geometry,
        Some(Geometry::Preset {
            name: "hexagon".into(),
            av: Vec::new()
        })
    );
    let ShapeNode::Shape(old) = &before else {
        panic!()
    };
    s.props.geometry.clone_from(&old.props.geometry);
    assert_eq!(&s, old);
    let back = reopen(&e, "change-shape");
    assert_eq!(shapes(&back, 0).last().unwrap(), &now);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(shapes(&e, 0).last().unwrap(), &before);
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"changeShape","preset":"nothing"}"#)["error"],
        "badPreset"
    );
}

#[test]
fn every_quick_style_survives_saving() {
    let mut e = open();
    add_shape(&mut e);
    for i in 0..63 {
        run(&mut e, &format!(r#"{{"cmd":"quickStyle","style":{i}}}"#));
        let now = shapes(&e, 0).last().unwrap().clone();
        let ShapeNode::Shape(a) = &now else { panic!() };
        let back = reopen(&e, &format!("quick-{i}"));
        let ShapeNode::Shape(b) = shapes(&back, 0).last().unwrap() else {
            panic!()
        };
        assert_eq!((&a.props, &a.style), (&b.props, &b.style), "style {i}");
    }
}

#[test]
fn theme_effects_change_the_theme_only() {
    let mut e = open();
    let r = run(&mut e, r#"{"cmd":"themeEffects","id":"lifted"}"#);
    assert_eq!(r["styleGallery"]["effect"], "lifted");
    let back = reopen(&e, "effects");
    let t = &back.presentation().unwrap().themes[0];
    assert_eq!(t.formats.effect_styles.len(), 3);
    assert!(t.formats.effect_styles[2]
        .child("a:effectLst")
        .is_some_and(|l| l.elements().next().is_some()));
    let mut back = back;
    let r = run(&mut back, r#"{"cmd":"styleGallery"}"#);
    assert_eq!(r["styleGallery"]["effect"], "lifted");
    let r = run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(r["canUndo"], false);
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"themeEffects","id":"nope"}"#)["error"],
        "noTheme"
    );
}

#[test]
fn word_art_is_inserted_restyled_and_cleared() {
    let mut e = open();
    let n = shapes(&e, 0).len();
    let r = run(
        &mut e,
        r#"{"cmd":"insertWordArt","style":17,"text":"Your text here"}"#,
    );
    assert_eq!(shapes(&e, 0).len(), n + 1);
    // In the middle of the slide.
    let b = &r["bounds"];
    let (sw, _) = (960.0, 540.0);
    let mid = b["cx"].as_f64().unwrap();
    assert!((mid - sw / 2.0).abs() < 1.0, "{b}");
    let run_of = |e: &Engine| {
        let ShapeNode::Shape(s) = shapes(e, 0).last().unwrap() else {
            panic!()
        };
        let TextRun::Run { props, text } = &s.text.as_ref().unwrap().paragraphs[0].runs[0] else {
            panic!()
        };
        assert_eq!(text, "Your text here");
        props.clone()
    };
    let p = run_of(&reopen(&e, "wordart"));
    assert_eq!(p.sz, Some(5400));
    assert!(matches!(p.fill, Some(Fill::Solid(_))));
    assert!(p.line.is_some());
    assert!(p.extra.iter().any(|x| x.xml.local() == "effectLst"));

    run(&mut e, r#"{"cmd":"wordArtStyle","style":10}"#);
    let p = run_of(&reopen(&e, "wordart-shaded"));
    assert!(matches!(p.fill, Some(Fill::Gradient(_))));
    assert!(p.line.is_none() && p.extra.is_empty());
    run(&mut e, r#"{"cmd":"wordArtStyle"}"#);
    let p = run_of(&e);
    assert!(p.fill.is_none() && p.line.is_none());
    assert_eq!(p.sz, Some(5400));
}

#[test]
fn reset_puts_placeholders_back_to_the_layout() {
    let mut e = open();
    let fresh = shapes(&e, 1).to_vec();
    run(&mut e, r#"{"cmd":"goTo","slide":1}"#);
    let r = run(&mut e, r#"{"cmd":"selectAll"}"#);
    let ids: Vec<u64> = r["selection"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_u64().unwrap())
        .collect();
    assert_eq!(ids.len(), 2, "title and body");
    // Move both, make them bold, then delete the title and add a free shape.
    run(
        &mut e,
        r#"{"cmd":"transform","transform":{"kind":"move","dx":40,"dy":30}}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"bold","value":true}}"#,
    );
    run(&mut e, &format!(r#"{{"cmd":"select","ids":[{}]}}"#, ids[0]));
    run(&mut e, r#"{"cmd":"delete"}"#);
    let free = add_shape(&mut e);
    let depth = run(&mut e, r#"{"cmd":"historyLen"}"#)["history"].clone();
    run(&mut e, r#"{"cmd":"resetSlide"}"#);
    assert_eq!(
        run(&mut e, r#"{"cmd":"historyLen"}"#)["history"].as_u64(),
        depth.as_u64().map(|d| d + 1),
        "one undo step"
    );
    let back = reopen(&e, "reset");
    let now = shapes(&back, 1);
    // The body, the free shape and a new empty title.
    assert_eq!(now.len(), 3);
    for n in now {
        let ShapeNode::Shape(s) = n else { panic!() };
        if s.nv.placeholder.is_none() {
            assert_eq!(u64::from(s.nv.id), free);
            assert!(s.props.xfrm.is_some(), "a free shape stays where it is");
            continue;
        }
        assert!(s.props.xfrm.is_none());
        for p in &s.text.as_ref().unwrap().paragraphs {
            for r in &p.runs {
                if let TextRun::Run { props, .. } = r {
                    assert_eq!((props.b, props.sz), (None, None));
                }
            }
        }
    }
    // The text and its levels are those of the file.
    let text = |v: &[ShapeNode]| {
        v.iter()
            .find_map(|n| match n {
                ShapeNode::Shape(s) if u64::from(s.nv.id) == ids[1] => {
                    let t = s.text.as_ref().unwrap();
                    let levels: Vec<_> = t
                        .paragraphs
                        .iter()
                        .map(|p| p.props.as_ref().and_then(|x| x.lvl).unwrap_or(0))
                        .collect();
                    Some((t.text(), levels))
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(text(now), text(&fresh));
    // Nothing left to reset: no undo step.
    run(&mut e, r#"{"cmd":"resetSlide","slides":[1]}"#);
    assert_eq!(
        run(&mut e, r#"{"cmd":"historyLen"}"#)["history"].as_u64(),
        depth.as_u64().map(|d| d + 1)
    );
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"resetSlide","slides":[99]}"#)["error"],
        "noSlide"
    );
}

#[test]
fn pictures_become_a_smartart_in_their_place() {
    let png = |rgb: [u8; 3]| {
        let px: Vec<u8> = (0..8).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
        bo_model3d::scene::encode_png(4, 2, &px)
    };
    let mut e = open();
    run(&mut e, r#"{"cmd":"goTo","slide":1}"#);
    let mut ids = Vec::new();
    for (i, rgb) in [[200, 0, 0], [0, 0, 200]].into_iter().enumerate() {
        let r = e
            .slide_insert_picture(png(rgb), &format!("{i}.png"))
            .unwrap();
        ids.push(r.selection[0].id);
    }
    // What is cut off the first picture stays cut off.
    let crop = [10_000, 0, 20_000, 5_000];
    let first = ids[0];
    for n in &mut e.presentation_mut().unwrap().slides[1].data.shapes {
        if let ShapeNode::Picture(p) = n {
            if p.nv.id == first {
                p.blip.src_rect = Some(crop);
            }
        }
    }
    let before = shapes(&e, 1).to_vec();
    run(
        &mut e,
        &format!(r#"{{"cmd":"select","ids":[{},{}]}}"#, ids[0], ids[1]),
    );
    let r = run(
        &mut e,
        r#"{"cmd":"picturesToSmartArt","layout":"pictureStrip"}"#,
    );
    // One frame in the place of the two, an entry with its picture for each.
    assert_eq!(shapes(&e, 1).len(), before.len() - 1);
    assert_eq!(r["smartart"]["layout"], "pictureStrip");
    let items = r["smartart"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items
        .iter()
        .all(|i| i["picture"].is_string() && i["text"] == ""));
    assert_eq!(items[0]["crop"], serde_json::json!(crop));
    assert!(items[1]["crop"].is_null());
    // Another layout keeps it, too; so does the file.
    let r = run(&mut e, r#"{"cmd":"setSmartArt","layout":"pictureCircles"}"#);
    assert_eq!(r["smartart"]["items"][0]["crop"], serde_json::json!(crop));
    run(&mut e, r#"{"cmd":"undo"}"#);
    let back = reopen(&e, "picture-smartart");
    assert!(matches!(shapes(&back, 1).last(), Some(ShapeNode::Frame(_))));
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(shapes(&e, 1), &before[..]);
    // Only pictures.
    run(&mut e, r#"{"cmd":"selectAll"}"#);
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"picturesToSmartArt","layout":"picture"}"#)["error"],
        "noPicture"
    );
}

#[test]
fn text_becomes_a_smartart_in_its_place() {
    let mut e = open();
    run(&mut e, r#"{"cmd":"goTo","slide":1}"#);
    let r = run(&mut e, r#"{"cmd":"selectAll"}"#);
    let body = &r["selection"][1];
    let (id, rect) = (body["id"].as_u64().unwrap(), body["rect"].clone());
    let before = shapes(&e, 1).to_vec();
    run(&mut e, &format!(r#"{{"cmd":"select","ids":[{id}]}}"#));
    let r = run(&mut e, r#"{"cmd":"textToSmartArt","layout":"process"}"#);
    assert_eq!(shapes(&e, 1).len(), before.len());
    let items = r["smartart"]["items"].as_array().unwrap();
    assert_eq!(items[0]["level"], 0);
    // The text of the shape, in its box, still the body placeholder.
    let ShapeNode::Shape(old) = &before[1] else {
        panic!()
    };
    let first = old.text.as_ref().unwrap().paragraphs[0].text();
    assert_eq!(items[0]["text"], first.trim());
    for k in ["cx", "cy", "w", "h"] {
        let (a, b) = (r["bounds"][k].as_f64(), rect[k].as_f64());
        assert!((a.unwrap() - b.unwrap()).abs() < 0.1, "{k}");
    }
    let back = reopen(&e, "smartart");
    let ShapeNode::Frame(f) = &shapes(&back, 1)[1] else {
        panic!("a graphic frame at the same place in the order")
    };
    assert_eq!(f.nv.placeholder, old.nv.placeholder);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(shapes(&e, 1), &before[..]);
    // A shape without text has nothing to convert.
    add_shape(&mut e);
    assert_eq!(
        try_run(&mut e, r#"{"cmd":"textToSmartArt","layout":"process"}"#)["error"],
        "noText"
    );
}
