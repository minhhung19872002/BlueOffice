//! Colour sets, font sets and variants of the Design tab: one's own in the file (ECMA-376
//! Part 1, §20.1.6.2 clrScheme, §20.1.6.5 extraClrSchemeLst, §20.1.4.1.18 fontScheme), the four
//! variants of each of our themes, the theme of another master.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::master::{COLOR_SETS, FONT_SETS, STANDARD_VARIANTS, THEMES};
use bo_engine::Engine;
use bo_model::slide::Presentation;
use bo_pptx::build::{build_pptx, DeckSpec, LayoutKind, SlideSpec};
use serde_json::{json, Value};

fn open() -> Engine {
    let deck = build_pptx(&DeckSpec {
        width: 12_192_000,
        height: 6_858_000,
        title: None,
        slides: vec![SlideSpec {
            layout: LayoutKind::Title,
            ..SlideSpec::default()
        }],
        ..DeckSpec::default()
    })
    .unwrap();
    let mut e = Engine::with_bundled_fonts();
    e.open(&deck, "deck.pptx").unwrap();
    e
}

fn run(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{v}: {}", r["error"]);
    r
}

fn error(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&v.to_string()).unwrap()).unwrap();
    r["error"].clone()
}

fn saved(e: &mut Engine) -> Presentation {
    bo_pptx::read_pptx(&e.save_pptx().unwrap()).unwrap()
}

fn own() -> Vec<String> {
    (0..12).map(|i| format!("{:06X}", 0x10_2030 + i)).collect()
}

#[test]
fn every_id_is_there_once_and_leads_to_a_set() {
    for (i, c) in COLOR_SETS.iter().enumerate() {
        assert!(COLOR_SETS[..i]
            .iter()
            .all(|x| x.id != c.id && x.name != c.name));
    }
    for (i, f) in FONT_SETS.iter().enumerate() {
        assert!(FONT_SETS[..i]
            .iter()
            .all(|x| x.id != f.id && x.name != f.name));
    }
    for t in THEMES {
        assert_eq!(t.colors, t.variants[0].1);
        assert!(FONT_SETS.iter().any(|f| f.id == t.fonts));
        for (_, set) in &t.variants {
            assert!(COLOR_SETS.iter().any(|c| c.id == *set), "{set}");
        }
    }
}

#[test]
fn a_variant_brings_its_colours_and_is_the_one_shown() {
    for t in THEMES {
        let mut e = open();
        let r = run(&mut e, &json!({"cmd":"applyTheme","builtin":t.id}));
        assert_eq!(r["design"]["ground"], "light", "{}", t.id);
        for v in r["design"]["grounds"].as_array().unwrap() {
            let r = run(
                &mut e,
                &json!({"cmd":"themeVariant","ground":v["id"],"colors":v["colorSet"]}),
            );
            assert_eq!(r["design"]["ground"], v["id"], "{}", t.id);
        }
        // The next theme starts with its first variant again.
        let r = run(&mut e, &json!({"cmd":"applyTheme","builtin":"harbor"}));
        assert_eq!(r["design"]["ground"], "light");
    }
}

#[test]
fn the_standard_theme_changes_its_colours_and_comes_back() {
    for (_, set) in STANDARD_VARIANTS {
        assert!(COLOR_SETS.iter().any(|c| c.id == set), "{set}");
    }
    let mut e = open();
    let first = run(&mut e, &json!({"cmd":"state"}));
    let grounds = first["design"]["grounds"].as_array().unwrap().clone();
    assert_eq!(first["design"]["ground"], "light");
    // Two of the four have other accents.
    assert_ne!(grounds[0]["colors"][2], grounds[1]["colors"][2]);
    assert_eq!(grounds[0]["colors"][2], grounds[2]["colors"][2]);
    assert_ne!(grounds[0]["colors"][2], grounds[3]["colors"][2]);
    for i in [1, 2, 3, 0] {
        let v = &grounds[i];
        let r = run(
            &mut e,
            &json!({"cmd":"themeVariant","ground":v["id"],"colors":v["colorSet"]}),
        );
        assert_eq!(r["design"]["ground"], v["id"]);
    }
    let last = run(&mut e, &json!({"cmd":"state"}));
    assert_eq!(last["design"]["scheme"], first["design"]["scheme"]);
    assert_eq!(last["design"]["colors"], first["design"]["colors"]);
}

#[test]
fn own_colours_are_the_scheme_and_stay_in_the_file() {
    let mut e = open();
    let before = saved(&mut e);
    let r = run(
        &mut e,
        &json!({"cmd":"setThemeParts","colors":own(),"name":" Màu nhà "}),
    );
    assert_eq!(r["design"]["colors"], "Màu nhà");
    assert_eq!(r["design"]["scheme"], json!(own()));
    // Another set later: the first one is still in the deck.
    run(&mut e, &json!({"cmd":"themeVariant","colors":"tide"}));
    let bytes = e.save_pptx().unwrap();
    let mut again = Engine::with_bundled_fonts();
    again.open(&bytes, "deck.pptx").unwrap();
    let r = run(&mut again, &json!({"cmd":"state"}));
    assert_eq!(r["design"]["colors"], "BlueOffice Tide");
    assert_eq!(
        r["design"]["customColors"],
        json!([{"name":"Màu nhà","colors":own()}])
    );
    // The same name again takes the place of the old one.
    let mut other = own();
    other.reverse();
    let r = run(
        &mut again,
        &json!({"cmd":"setThemeParts","colors":other,"name":"Màu nhà"}),
    );
    assert_eq!(
        r["design"]["customColors"],
        json!([{"name":"Màu nhà","colors":other}])
    );
    let r = run(
        &mut again,
        &json!({"cmd":"forgetThemeColors","name":"Màu nhà"}),
    );
    assert!(r["design"].get("customColors").is_none());
    assert_eq!(r["design"]["colors"], "Màu nhà");
    // Two steps, two undos.
    run(&mut e, &json!({"cmd":"undo"}));
    run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(saved(&mut e).themes, before.themes);
}

#[test]
fn own_fonts_are_written_and_wrong_values_refused() {
    let mut e = open();
    let r = run(
        &mut e,
        &json!({"cmd":"setThemeParts","fonts":["Caladea","Tinos"],"name":"Đôi"}),
    );
    assert_eq!(r["design"]["fontPair"], json!(["Caladea", "Tinos"]));
    let t = &saved(&mut e).themes[0];
    assert_eq!(t.fonts.name, "Đôi");
    assert_eq!(t.fonts.major.latin.typeface, "Caladea");
    assert_eq!(t.fonts.minor.latin.typeface, "Tinos");
    for (v, code) in [
        (json!({"colors":["112233"],"name":"a"}), "badColor"),
        (json!({"colors":vec!["zzzzzz"; 12],"name":"a"}), "badColor"),
        (json!({"fonts":["", "Tinos"],"name":"a"}), "badFont"),
        (json!({"fonts":["Tinos", "Tinos"],"name":" "}), "badName"),
    ] {
        let mut v = v;
        v["cmd"] = json!("setThemeParts");
        assert_eq!(error(&mut e, &v), code);
    }
}

#[test]
fn the_theme_of_another_master_comes_with_its_look() {
    let mut e = open();
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"tide"}));
    run(&mut e, &json!({"cmd":"masterView","on":true}));
    run(&mut e, &json!({"cmd":"addMaster","name":"Second"}));
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"meadow"}));
    let r = run(&mut e, &json!({"cmd":"masterView","on":false}));
    let themes = r["design"]["deckThemes"].as_array().unwrap().clone();
    let names: Vec<&str> = themes.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["BlueOffice Tide", "BlueOffice Meadow"]);
    let before = saved(&mut e);
    let r = run(
        &mut e,
        &json!({"cmd":"applyDeckTheme","master":themes[1]["master"]}),
    );
    assert_eq!(r["design"]["theme"], "BlueOffice Meadow");
    let after = saved(&mut e);
    assert_eq!(
        after.masters[0].data.background,
        after.masters[1].data.background
    );
    run(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(saved(&mut e).themes, before.themes);
    assert_eq!(
        error(&mut e, &json!({"cmd":"applyDeckTheme","master":9})),
        "noTheme"
    );
}
