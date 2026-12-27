//! Background Styles of the Design tab (ECMA-376 Part 1, §19.3.1.3 bgRef, §19.3.1.7 clrMapOvr):
//! on every slide of a master, on chosen slides, in the slide master view, saved and read back.

#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{Background, ColorKind, ColorMap, ColorMapOverride, Presentation};
use bo_pptx::build::{build_pptx, DeckSpec, LayoutKind, SlideSpec};
use serde_json::{json, Value};

fn open() -> Engine {
    let slide = |layout| SlideSpec {
        layout,
        ..SlideSpec::default()
    };
    let deck = build_pptx(&DeckSpec {
        width: 12_192_000,
        height: 6_858_000,
        title: None,
        slides: vec![slide(LayoutKind::Title), slide(LayoutKind::TitleContent)],
        ..DeckSpec::default()
    })
    .unwrap();
    let mut e = Engine::with_bundled_fonts();
    e.open(&deck, "deck.pptx").unwrap();
    e
}

fn run(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{v}: {:?}", r.get("error"));
    r
}

fn saved(e: &mut Engine) -> Presentation {
    bo_pptx::read_pptx(&e.save_pptx().unwrap()).unwrap()
}

fn name<'a>(map: &'a ColorMap, slot: &str) -> &'a str {
    &map.iter().find(|(k, _)| k == slot).unwrap().1
}

fn style(bg: Option<&Background>) -> (u32, String) {
    match bg.unwrap() {
        Background::Ref {
            idx,
            color: Some(c),
        } => match &c.kind {
            ColorKind::Scheme(s) => (*idx, s.clone()),
            k => panic!("{k:?}"),
        },
        b => panic!("{b:?}"),
    }
}

#[test]
fn a_style_on_every_slide_is_one_of_the_master() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd": "setBackgroundStyle", "style": 7}));
    assert_eq!(r["design"]["backgroundStyle"], 7);
    let p = saved(&mut e);
    let m = &p.masters[0];
    // Third column, second row: the darker of the pair, light texts.
    assert_eq!(style(m.data.background.as_ref()), (1002, "bg2".into()));
    assert_eq!(name(&m.clr_map, "bg2"), "dk2");
    assert_eq!(name(&m.clr_map, "tx1"), "lt1");
    assert_eq!(name(&m.clr_map, "accent1"), "accent1");
    assert!(p.slides.iter().all(|s| s.data.background.is_none()));
    run(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(name(&saved(&mut e).masters[0].clr_map, "tx1"), "dk1");
}

#[test]
fn chosen_slides_carry_the_style_themselves() {
    let mut e = open();
    run(
        &mut e,
        &json!({"cmd": "setBackgroundStyle", "style": 12, "slides": [1]}),
    );
    let p = saved(&mut e);
    assert!(p.slides[0].data.background.is_none());
    let s = &p.slides[1];
    assert_eq!(style(s.data.background.as_ref()), (1003, "bg1".into()));
    let Some(ColorMapOverride::Override(map)) = &s.clr_map_ovr else {
        panic!("{:?}", s.clr_map_ovr);
    };
    assert_eq!((name(map, "bg1"), name(map, "tx2")), ("dk1", "lt2"));
    assert_eq!(name(&p.masters[0].clr_map, "bg1"), "lt1");
    // Reset Slide Background: the ground of the master again, and its texts.
    run(&mut e, &json!({"cmd": "goTo", "slide": 1}));
    run(&mut e, &json!({"cmd": "setBackground"}));
    let s = &saved(&mut e).slides[1];
    assert!(s.data.background.is_none());
    assert!(!matches!(
        s.clr_map_ovr,
        Some(ColorMapOverride::Override(_))
    ));
}

#[test]
fn a_layout_takes_a_style_in_the_master_view() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd": "masterView", "on": true}));
    let items = r["masterView"]["items"].as_array().unwrap();
    let at = items.iter().position(|i| i["kind"] == "layout").unwrap();
    run(&mut e, &json!({"cmd": "goTo", "slide": at}));
    let r = run(&mut e, &json!({"cmd": "setBackgroundStyle", "style": 4}));
    assert_eq!(r["design"]["backgroundStyle"], 4);
    run(&mut e, &json!({"cmd": "masterView", "on": false}));
    let p = saved(&mut e);
    let dark: Vec<_> = p
        .layouts
        .iter()
        .filter(|l| l.data.background.is_some())
        .collect();
    assert_eq!(dark.len(), 1);
    assert_eq!(
        style(dark[0].data.background.as_ref()),
        (1001, "bg1".into())
    );
    assert!(matches!(
        dark[0].clr_map_ovr,
        Some(ColorMapOverride::Override(_))
    ));
}

#[test]
fn twelve_tiles_in_the_colours_of_the_theme() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd": "setBackgroundStyle", "style": 1}));
    let tiles = r["design"]["backgroundStyles"].as_array().unwrap();
    assert_eq!(tiles.len(), 12);
    assert_eq!(tiles[0]["fill"]["color"]["rgb"], "FFFFFF");
    assert_eq!(tiles[3]["fill"]["color"]["rgb"], "000000");
    assert_ne!(tiles[0]["text"], tiles[3]["text"]);
    let bad = e
        .slide_command_json(r#"{"cmd":"setBackgroundStyle","style":13}"#)
        .unwrap();
    assert!(bad.contains("badStyle"), "{bad}");
}
