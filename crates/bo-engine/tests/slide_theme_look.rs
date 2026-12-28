//! SLIDE-MASTER-001: what a built-in theme puts on the masters besides colours and fonts
//! (background, title colour, shapes behind the placeholders), in the slides view and in the
//! master view, replaced by the next theme and undone in one step.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{Background, Color, Fill, Presentation, ShapeNode};
use bo_pptx::build::{build_pptx, DeckSpec, LayoutKind, ShapeSpec, SlideSpec};
use serde_json::{json, Value};

const THEMES: [&str; 11] = [
    "harbor", "lotus", "bamboo", "ember", "slate", "tide", "lantern", "granite", "meadow", "ocean",
    "sunset",
];

fn open() -> Engine {
    let slide = |layout| SlideSpec {
        layout,
        shapes: vec![ShapeSpec {
            name: "Box".into(),
            x: 1_219_200,
            y: 685_800,
            cx: 2_438_400,
            cy: 1_371_600,
            ..ShapeSpec::default()
        }],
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
    let s = e.slide_command_json(&v.to_string()).unwrap();
    let r: Value = serde_json::from_str(&s).unwrap();
    assert!(r.get("error").is_none(), "{v}: {:?}", r.get("error"));
    r
}

fn saved(e: &mut Engine) -> Presentation {
    bo_pptx::read_pptx(&e.save_pptx().unwrap()).unwrap()
}

/// Names of the theme shapes, which must lie behind everything else.
fn decor(shapes: &[ShapeNode]) -> usize {
    let ours = |n: &ShapeNode| {
        n.nv()
            .is_some_and(|nv| nv.name.starts_with("BlueOffice Theme "))
    };
    let n = shapes.iter().filter(|s| ours(s)).count();
    assert!(shapes[..n].iter().all(ours));
    n
}

fn on_master(p: &Presentation) -> usize {
    decor(&p.masters[0].data.shapes)
}

fn on_titles(p: &Presentation) -> usize {
    p.layouts
        .iter()
        .map(|l| {
            let n = decor(&l.data.shapes);
            assert!(n == 0 || l.kind.as_deref() == Some("title"));
            n
        })
        .sum()
}

fn unique_ids(shapes: &[ShapeNode]) {
    let mut ids = Vec::new();
    bo_pptx::visit(shapes, &mut |n| ids.extend(n.nv().map(|v| v.id)));
    let n = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), n);
}

#[test]
fn a_theme_brings_background_title_colour_and_shapes() {
    for id in THEMES {
        let mut e = open();
        let before = saved(&mut e);
        run(&mut e, &json!({"cmd":"applyTheme","builtin":id}));
        let p = saved(&mut e);
        assert!(on_master(&p) > 0, "{id}");
        assert!(on_titles(&p) > 0, "{id}");
        assert!(
            matches!(p.masters[0].data.background, Some(Background::Props { .. })),
            "{id}"
        );
        let title = p.masters[0].text_styles.title.as_ref().unwrap();
        let run_props = title.levels[0].as_ref().unwrap().def_rpr.as_ref().unwrap();
        assert_eq!(run_props.fill, Some(Fill::Solid(Color::scheme("tx2"))));
        unique_ids(&p.masters[0].data.shapes);
        for l in &p.layouts {
            unique_ids(&l.data.shapes);
        }
        // The slides themselves stay as they are, and one undo takes everything back.
        assert_eq!(p.slides, before.slides, "{id}");
        run(&mut e, &json!({"cmd":"undo"}));
        let back = saved(&mut e);
        assert_eq!(back.masters, before.masters, "{id}");
        assert_eq!(back.layouts, before.layouts, "{id}");
    }
}

#[test]
fn the_next_theme_replaces_the_shapes_and_a_file_takes_them_away() {
    let mut plain = open();
    let file = {
        use base64::Engine as _;
        base64::engine::general_purpose::STANDARD.encode(plain.save_pptx().unwrap())
    };
    let mut once = open();
    run(&mut once, &json!({"cmd":"applyTheme","builtin":"slate"}));
    let expected = saved(&mut once);

    let mut e = open();
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"bamboo"}));
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"slate"}));
    let p = saved(&mut e);
    assert_eq!(on_master(&p), on_master(&expected));
    assert_eq!(on_titles(&p), on_titles(&expected));

    run(&mut e, &json!({"cmd":"applyTheme","file":file}));
    let p = saved(&mut e);
    assert_eq!((on_master(&p), on_titles(&p)), (0, 0));
    assert_eq!(
        p.masters[0].data.background,
        saved(&mut plain).masters[0].data.background
    );
}

#[test]
fn applied_in_the_master_view_the_look_is_the_same() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"lotus"}));
    let direct = saved(&mut e);

    let mut e = open();
    run(&mut e, &json!({"cmd":"masterView","on":true}));
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"lotus"}));
    run(&mut e, &json!({"cmd":"masterView","on":false}));
    let p = saved(&mut e);
    assert_eq!(on_master(&p), on_master(&direct));
    assert_eq!(on_titles(&p), on_titles(&direct));
    assert_eq!(
        p.masters[0].data.background,
        direct.masters[0].data.background
    );
}

#[test]
fn the_gallery_knows_the_look() {
    let mut e = open();
    let r = run(&mut e, &json!({"cmd":"state"}));
    let themes = r["design"]["themes"].as_array().unwrap();
    assert_eq!(themes.len(), THEMES.len());
    for t in themes {
        assert_eq!(t["background"].as_array().unwrap().len(), 2, "{t}");
        assert!(!t["decor"].as_array().unwrap().is_empty(), "{t}");
    }
    // Colour variants have no look of their own.
    assert!(r["design"]["colorVariants"][0].get("decor").is_none());
}
