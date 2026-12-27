//! Review and shape commands of the context menus: delete all comments, the list of threads,
//! the selection as a picture, the default look of new shapes.

// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::{SlideCommand, SlideEditResult};
use bo_engine::Engine;
use bo_model::slide::{Fill, ShapeNode};

fn deck() -> Engine {
    let mut e = Engine::new();
    e.open_pptx(
        &std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/slide/slide-edit-arrange.pptx"
        ))
        .expect("corpus"),
        "d.pptx",
    )
    .expect("open");
    e
}

fn run(e: &mut Engine, json: &str) -> SlideEditResult {
    let c: SlideCommand = serde_json::from_str(json).expect(json);
    let r = e.slide_command(c).expect(json);
    assert_eq!(r.error, None, "{json}");
    r
}

/// A command that is not a `SlideCommand`: over the JSON bridge, as the interface sends it.
fn send(e: &mut Engine, json: &str) -> serde_json::Value {
    let r = e.slide_command_json(json).expect(json);
    let v: serde_json::Value = serde_json::from_str(&r).expect("result");
    assert!(v["error"].is_null(), "{json}: {}", v["error"]);
    v
}

fn reopen(e: &Engine) -> Engine {
    let mut b = Engine::new();
    b.open_pptx(&e.save_pptx().expect("save"), "b.pptx")
        .expect("reopen");
    b
}

#[test]
fn comments_are_listed_and_deleted_by_slide_and_deck() {
    let mut e = deck();
    run(&mut e, r#"{"cmd":"addSlide"}"#);
    for (slide, text) in [(0, "one"), (0, "two"), (1, "three")] {
        run(&mut e, &format!(r#"{{"cmd":"goTo","slide":{slide}}}"#));
        run(
            &mut e,
            &format!(r#"{{"cmd":"addComment","text":"{text}","author":"An"}}"#),
        );
    }
    let list = run(&mut e, r#"{"cmd":"commentList"}"#)
        .comment_list
        .expect("list");
    assert_eq!(
        list.iter().map(|t| t.slide).collect::<Vec<_>>(),
        vec![0, 0, 1]
    );
    run(&mut e, r#"{"cmd":"goTo","slide":0}"#);
    run(&mut e, r#"{"cmd":"deleteComments"}"#);
    let left = |e: &mut Engine| {
        run(e, r#"{"cmd":"commentList"}"#)
            .comment_list
            .unwrap()
            .len()
    };
    assert_eq!(left(&mut e), 1);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(left(&mut e), 3);
    assert!(run(&mut e, r#"{"cmd":"commentList"}"#).deck_comments);
    run(&mut e, r#"{"cmd":"deleteComments","deck":true}"#);
    assert!(!run(&mut e, r#"{"cmd":"commentList"}"#).deck_comments);
    assert_eq!(left(&mut reopen(&e)), 0);
    // One step for the whole deck.
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(left(&mut e), 3);
}

#[test]
fn a_default_shape_gives_its_look_to_new_ones_and_is_saved() {
    let rect = r#"{"x":10,"y":10,"w":80,"h":40}"#;
    let mut e = deck();
    let r = run(
        &mut e,
        &format!(r#"{{"cmd":"insertShape","preset":"rect","rect":{rect}}}"#),
    );
    let first = r.selection[0].id;
    send(
        &mut e,
        r#"{"cmd":"setShapeFill","fill":{"kind":"solid","color":{"rgb":"12AB34"}}}"#,
    );
    send(&mut e, r#"{"cmd":"setShapeDefault"}"#);
    let mut b = reopen(&e);
    let r = run(
        &mut b,
        &format!(r#"{{"cmd":"insertShape","preset":"ellipse","rect":{rect}}}"#),
    );
    let id = r.selection[0].id;
    assert_ne!(id, first);
    let shape = |e: &Engine, id: u32| {
        let p = e.presentation().expect("deck");
        p.slides
            .iter()
            .flat_map(|s| s.data.shapes.clone())
            .find_map(|n| match n {
                ShapeNode::Shape(s) if s.nv.id == id => Some(s),
                _ => None,
            })
            .expect("shape")
    };
    let (old, new) = (shape(&b, first), shape(&b, id));
    assert!(matches!(new.props.fill, Some(Fill::Solid(_))));
    assert_eq!(new.props.fill, old.props.fill);
    // Its place and outline are its own, and a text box has another default.
    assert_ne!(new.props.geometry, old.props.geometry);
    let r = run(
        &mut b,
        &format!(r#"{{"cmd":"insertTextBox","text":"a","rect":{rect}}}"#),
    );
    assert_eq!(shape(&b, r.selection[0].id).props.fill, Some(Fill::None));
}

#[test]
fn the_selection_is_drawn_without_touching_the_clipboard() {
    let mut e = deck();
    run(&mut e, r#"{"cmd":"insertShape","preset":"rect"}"#);
    let r = run(&mut e, r#"{"cmd":"selectionPicture"}"#);
    let png = r.clipboard.expect("answer").png.expect("png");
    assert!(png.starts_with("iVBOR"));
    let c: SlideCommand = serde_json::from_str(r#"{"cmd":"paste"}"#).unwrap();
    assert!(e.slide_command(c).unwrap().error.is_some());
}

#[test]
fn lines_and_freeforms_are_drawn_and_saved() {
    let mut e = deck();
    run(&mut e, r#"{"cmd":"addSlide"}"#);
    let r = run(
        &mut e,
        r#"{"cmd":"insertShape","preset":"rect","rect":{"x":100,"y":100,"w":80,"h":40}}"#,
    );
    let rect = r.selection[0].id;
    // The end lies 3 points beside the middle of the left edge: it is glued there.
    let r = run(
        &mut e,
        r#"{"cmd":"insertLine","preset":"straightConnector1","from":[20,200],"to":[97,120],"tail":true,"tolerance":8}"#,
    );
    let line = r.selection[0].id;
    let b = r.selection[0].rect;
    assert!(
        (b.w - 80.0).abs() < 0.01 && (b.h - 80.0).abs() < 0.01,
        "{b:?}"
    );
    let r = run(
        &mut e,
        r#"{"cmd":"insertFreeform","points":[[300,100],[400,100],[400,200]],"closed":true}"#,
    );
    let free = r.selection[0].id;
    let b = reopen(&e);
    let shapes = &b.presentation().unwrap().slides[1].data.shapes;
    let by = |id: u32| {
        shapes
            .iter()
            .find(|n| n.nv().is_some_and(|nv| nv.id == id))
            .expect("shape")
    };
    let ShapeNode::Connector(c) = by(line) else {
        panic!("a connector")
    };
    let glued = format!("{:?}", c.nv.drawing_props);
    assert!(glued.contains("a:endCxn") && glued.contains(&format!("\"{rect}\"")));
    assert!(!glued.contains("a:stCxn"));
    let l = c.props.line.as_ref().expect("line");
    assert!(l.tail.is_some() && l.head.is_none());
    let ShapeNode::Shape(s) = by(free) else {
        panic!("a shape")
    };
    assert_eq!(
        s.props.xfrm.as_ref().unwrap().ext,
        Some((1_270_000, 1_270_000))
    );
    run(&mut e, r#"{"cmd":"undo"}"#);
}

#[test]
fn a_variant_swaps_the_roles_of_the_theme_colours() {
    let mut e = deck();
    let r = run(&mut e, r#"{"cmd":"state"}"#);
    let d = r.design.expect("design");
    assert_eq!(d.ground, Some("light"));
    assert_eq!(d.grounds.len(), 4);
    let r = send(&mut e, r#"{"cmd":"themeVariant","ground":"dark"}"#);
    assert_eq!(r["design"]["ground"], "dark");
    let b = reopen(&e);
    let map = &b.presentation().unwrap().masters[0].clr_map;
    let at = |k: &str| map.iter().find(|(s, _)| s == k).map(|(_, v)| v.as_str());
    assert_eq!((at("bg1"), at("tx1")), (Some("dk1"), Some("lt1")));
    let r = run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(r.design.expect("design").ground, Some("light"));
}
