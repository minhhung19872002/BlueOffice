//! Preset shadows, shadows of turned shapes and the light rigs, as measured on the reference
//! app (exports of 1920 px, two pixels a point).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_render::{Command, Paint, PathSeg, Rgba};
use serde_json::{json, Value};

const BLUE: Rgba = Rgba(0x33, 0x66, 0xCC, 255);

fn run(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none_or(Value::is_null), "{cmd}: {r}");
    r
}

/// A deck with one yellow 200 × 100 rectangle at (100, 80); `props` are the children of its
/// `spPr` after the outline.
fn deck(props: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    let blank = bo_engine::slide_edit::album::new_deck("p").unwrap();
    e.open(&blank, "p.pptx").unwrap();
    let sp = format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="77" name="S"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm ROT><a:off x="1270000" y="1016000"/><a:ext cx="2540000" cy="1270000"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="808080"/></a:solidFill><a:ln><a:noFill/></a:ln>{props}</p:spPr></p:sp></p:spTree>"#
    );
    let (rot, sp) = match sp.split_once("TURN") {
        Some((a, b)) => (r#"rot="1800000""#, format!("{a}{b}")),
        None => ("", sp),
    };
    let mut pkg =
        bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
    let part = pkg.part("/ppt/slides/slide1.xml").unwrap();
    let xml = String::from_utf8(part.data.clone())
        .unwrap()
        .replace("</p:spTree>", &sp.replace("ROT", rot));
    pkg.put_part("/ppt/slides/slide1.xml", xml.into_bytes());
    let mut e = Engine::with_bundled_fonts();
    e.open(&pkg.write().unwrap(), "p.pptx").unwrap();
    e
}

/// Corners of the areas filled with `color`, in drawing order.
fn filled(e: &Engine, color: Rgba) -> Vec<Vec<(f32, f32)>> {
    e.page(0)
        .unwrap()
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Path {
                segs,
                fill: Some(Paint::Solid { color: c }),
                ..
            } if *c == color => Some(
                segs.iter()
                    .filter_map(|s| match s {
                        PathSeg::M(x, y) | PathSeg::L(x, y) => Some((*x, *y)),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}

fn same(got: &[(f32, f32)], want: &[(f32, f32)]) {
    assert!(got.len() >= want.len(), "{got:?}");
    for (g, w) in got.iter().zip(want) {
        assert!(
            (g.0 - w.0).abs() < 0.2 && (g.1 - w.1).abs() < 0.2,
            "{got:?} {want:?}"
        );
    }
}

/// `dist` of 14.142 pt at 45°: ten points right and ten down.
fn preset(n: u32) -> String {
    format!(
        r#"<a:effectLst><a:prstShdw prst="shdw{n}" dist="179605" dir="2700000"><a:srgbClr val="3366CC"/></a:prstShdw></a:effectLst>"#
    )
}

#[test]
fn preset_shadows_are_drawn_as_measured() {
    // The rectangle is (100, 80)–(300, 180); a leaning shadow half as high leans by 0.866 of
    // the full height.
    let cases: [(u32, [(f32, f32); 4]); 8] = [
        (1, [(110., 90.), (310., 90.), (310., 190.), (110., 190.)]),
        (3, [(23.4, 140.), (223.4, 140.), (310., 190.), (110., 190.)]),
        (
            4,
            [(196.6, 140.), (396.6, 140.), (310., 190.), (110., 190.)],
        ),
        (7, [(23.4, 240.), (223.4, 240.), (310., 190.), (110., 190.)]),
        // Three quarters, the top left corner stays; five quarters, the bottom right one.
        (9, [(110., 90.), (260., 90.), (260., 165.), (110., 165.)]),
        (10, [(60., 65.), (310., 65.), (310., 190.), (60., 190.)]),
        (19, [(110., 140.), (310., 140.), (310., 190.), (110., 190.)]),
        (20, [(110., 290.), (310., 290.), (310., 190.), (110., 190.)]),
    ];
    for (n, want) in cases {
        let e = deck(&preset(n));
        let got = filled(&e, BLUE);
        assert_eq!(got.len(), 1, "shdw{n}");
        same(&got[0], &want);
    }
    // A second copy, each channel 0x66 lighter: twice as far, or on the other side.
    let light = Rgba(0x99, 0xCC, 0xFF, 255);
    for (n, x, y) in [(13, 120., 100.), (17, 90., 70.), (18, 90., 70.)] {
        let e = deck(&preset(n));
        same(&filled(&e, light)[0], &[(x, y)]);
        same(&filled(&e, BLUE)[0], &[(110., 90.)]);
    }
}

#[test]
fn the_shadow_of_a_turned_shape_follows_rot_with_shape() {
    // 30° clockwise about (200, 130): the corner (-100, -50) from the centre goes to
    // (-100 cos 30 + 50 sin 30, -100 sin 30 - 50 cos 30) = (-61.60, -93.30).
    let (x, y) = (200. - 61.60, 130. - 93.30);
    let outer = |rot: &str| {
        format!(
            r#"TURN<a:effectLst><a:outerShdw dist="179605" dir="2700000" {rot}><a:srgbClr val="3366CC"/></a:outerShdw></a:effectLst>"#
        )
    };
    let e = deck(&outer(r#"rotWithShape="0""#));
    same(&filled(&e, BLUE)[0], &[(x + 10., y + 10.)]);
    // On, and by default: (10, 10) turns to (10 cos 30 - 10 sin 30, 10 sin 30 + 10 cos 30).
    for rot in ["", r#"rotWithShape="1""#] {
        let e = deck(&outer(rot));
        same(&filled(&e, BLUE)[0], &[(x + 3.66, y + 13.66)]);
    }
    // A preset shadow leans on the page: the lowest corner (100, 50) → (61.60, 93.30) stays.
    let e = deck(&format!("TURN{}", preset(3)));
    let low = filled(&e, BLUE)[0][2];
    same(&[low], &[(200. + 61.60 + 10., 130. + 93.30 + 10.)]);
}

#[test]
fn the_pane_shows_a_preset_shadow_and_replaces_it() {
    let mut e = deck(&preset(19));
    run(&mut e, &json!({"cmd":"select","ids":[77]}));
    let fx = run(&mut e, &json!({"cmd":"shapeFormat"}))["shapeFormat"]["effects"].clone();
    let s = &fx[0];
    assert_eq!(s["kind"], "shadow", "{fx}");
    assert!((s["distance"].as_f64().unwrap() - 14.142).abs() < 0.01);
    let xml = |e: &Engine| {
        let p = bo_opc::Package::read(&e.save_pptx().unwrap(), &bo_opc::Limits::default()).unwrap();
        String::from_utf8(p.part("/ppt/slides/slide1.xml").unwrap().data.clone()).unwrap()
    };
    // Nothing is rewritten until the shadow is changed.
    assert!(xml(&e).contains(r#"prst="shdw19""#));
    run(&mut e, &json!({"cmd":"clearShapeEffect","effect":"shadow"}));
    assert!(!xml(&e).contains("prstShdw"));
    run(&mut e, &json!({"cmd":"undo"}));
    assert!(xml(&e).contains(r#"prst="shdw19""#));
}

#[test]
fn a_light_rig_dims_or_brightens_the_front() {
    // A grey of 128 under each rig with a one point bevel, as measured (107: 0.834 × 128).
    for (rig, material, want) in [
        ("threePt", "matte", [133, 133, 133]),
        ("harsh", "plastic", [107, 107, 107]),
        ("balanced", "softmetal", [139, 139, 139]),
        ("sunset", "metal", [110, 89, 69]),
        ("threePt", "flat", [128, 128, 128]),
        // 1.039 × 128 + 47 + a quarter of white (246 measured; 180 on a picture).
        ("threePt", "powder", [244, 244, 244]),
    ] {
        let e = deck(&format!(
            r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="{rig}" dir="t"/></a:scene3d><a:sp3d prstMaterial="{material}"><a:bevelT w="12700" h="12700"/></a:sp3d>"#
        ));
        let front = Rgba(want[0], want[1], want[2], 255);
        // The front face without the bevel around it.
        assert!(
            filled(&e, front).iter().any(|p| p
                .iter()
                .any(|c| (c.0 - 101.0).abs() < 0.2 && (c.1 - 81.0).abs() < 0.2)),
            "{rig} {material}"
        );
    }
}
