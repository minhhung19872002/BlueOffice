//! Picture styles of slide pictures (Picture Format › Picture Styles, Artistic Effects) and
//! Arrange › Rotate: undo, round trip and what is drawn.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::slide::{Effect, Fill, Geometry, Picture, ShapeNode};

/// A 40 × 30 picture: blue left, orange right.
fn png() -> Vec<u8> {
    let mut pixels = Vec::new();
    for _ in 0..30 {
        for x in 0..40 {
            pixels.extend(if x < 20 {
                [20, 60, 200, 255]
            } else {
                [240, 150, 40, 255]
            });
        }
    }
    bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
        width: 40,
        height: 30,
        pixels,
    })
    .unwrap()
}

fn deck() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    let blank = bo_engine::slide_edit::album::new_deck("p").unwrap();
    e.open(&blank, "p.pptx").unwrap();
    e.slide_insert_picture(png(), "a.png").unwrap();
    e
}

fn run(e: &mut Engine, json: &str) -> serde_json::Value {
    let v: serde_json::Value = serde_json::from_str(&e.slide_command_json(json).unwrap()).unwrap();
    assert!(v.get("error").is_none(), "{json}: {}", v["error"]);
    v
}

fn picture(e: &Engine) -> Picture {
    let mut found = None;
    bo_pptx::visit(&e.presentation().unwrap().slides[0].data.shapes, &mut |n| {
        if let ShapeNode::Picture(p) = n {
            found = Some((**p).clone());
        }
    });
    found.unwrap()
}

fn drawn(e: &Engine) -> String {
    e.page_json(0).unwrap()
}

fn names(p: &Picture) -> Vec<String> {
    p.props
        .effects
        .iter()
        .flatten()
        .map(|e| match e {
            Effect::OuterShadow(_) => "outerShdw".to_owned(),
            Effect::Glow(_) => "glow".to_owned(),
            Effect::Other(x) => x.local().to_owned(),
        })
        .collect()
}

fn keep_copy(bytes: &[u8], name: &str) {
    if let Ok(dir) = std::env::var("BO_PIC_OUT") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

#[test]
fn border_and_effects_are_steps_of_their_own_and_survive_a_round_trip() {
    let mut e = deck();
    let plain = picture(&e);
    for json in [
        r#"{"cmd":"pictureBorder","color":"0070C0","weight":3,"dash":"dash"}"#,
        r#"{"cmd":"pictureEffect","kind":"shadow","preset":"outerBottomRight"}"#,
        r#"{"cmd":"pictureEffect","kind":"reflection","preset":"half4"}"#,
        r#"{"cmd":"pictureEffect","kind":"glow","preset":"8:ED7D31"}"#,
        r#"{"cmd":"pictureEffect","kind":"softEdge","preset":"5"}"#,
        r#"{"cmd":"pictureEffect","kind":"bevel","preset":"circle"}"#,
        r#"{"cmd":"pictureEffect","kind":"rotation","preset":"perspectiveLeft"}"#,
    ] {
        run(&mut e, json);
    }
    let p = picture(&e);
    let line = p.props.line.as_ref().unwrap();
    assert_eq!((line.w, line.dash.as_deref()), (Some(38_100), Some("dash")));
    // The order of CT_EffectList.
    assert_eq!(names(&p), ["glow", "outerShdw", "reflection", "softEdge"]);
    let extra: Vec<&str> = p.props.extra.iter().map(|x| x.xml.local()).collect();
    assert_eq!(extra, ["scene3d", "sp3d"]);
    let list = drawn(&e);
    assert!(list.contains("bevel=") && list.contains("warp="), "{list}");
    assert!(list.contains("BlurPath") || list.contains("blurPath"));
    let bytes = e.save_pptx().unwrap();
    keep_copy(&bytes, "picture-effects.pptx");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "p.pptx").unwrap();
    assert_eq!(picture(&back).props, p.props);
    // One undo step each.
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert!(!drawn(&e).contains("warp="));
    for _ in 0..6 {
        run(&mut e, r#"{"cmd":"undo"}"#);
    }
    assert_eq!(picture(&e), plain);
}

#[test]
fn an_effect_is_replaced_and_removed_alone() {
    let mut e = deck();
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"glow","preset":"5:4472C4"}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"shadow","preset":"outerLeft"}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"shadow","preset":"innerTop"}"#,
    );
    assert_eq!(names(&picture(&e)), ["glow", "innerShdw"]);
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"shadow","preset":"none"}"#,
    );
    assert_eq!(names(&picture(&e)), ["glow"]);
    // The light of a bevel goes with it, a rotation stays.
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"bevel","preset":"slope"}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"bevel","preset":"none"}"#,
    );
    assert_eq!(picture(&e).props.extra.len(), 0);
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"rotation","preset":"isometricTopUp"}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"bevel","preset":"slope"}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"pictureEffect","kind":"bevel","preset":"none"}"#,
    );
    assert_eq!(picture(&e).props.extra.len(), 1);
    let v: serde_json::Value = serde_json::from_str(
        &e.slide_command_json(r#"{"cmd":"pictureEffect","kind":"bevel","preset":"nope"}"#)
            .unwrap(),
    )
    .unwrap();
    assert!(v.get("error").is_some());
}

#[test]
fn quick_styles_set_the_whole_look_and_reset_takes_it_away() {
    let mut e = deck();
    for i in 0..bo_engine::doc_picstyle::QUICK_STYLES.len() {
        run(
            &mut e,
            &format!(r#"{{"cmd":"pictureQuickStyle","index":{i}}}"#),
        );
        assert_ne!(drawn(&e), "");
    }
    // An oval with a white frame and a shadow.
    run(&mut e, r#"{"cmd":"pictureQuickStyle","index":10}"#);
    let p = picture(&e);
    assert!(matches!(&p.props.geometry, Some(Geometry::Preset { name, .. }) if name == "ellipse"));
    assert!(matches!(
        p.props.line.as_ref().and_then(|l| l.fill.as_ref()),
        Some(Fill::Solid(_))
    ));
    assert_eq!(names(&p), ["outerShdw"]);
    keep_copy(&e.save_pptx().unwrap(), "picture-quick.pptx");
    run(&mut e, r#"{"cmd":"pictureReset"}"#);
    let p = picture(&e);
    assert!(p.props.line.is_none() && p.props.effects.is_none() && p.props.extra.is_empty());
    assert!(matches!(&p.props.geometry, Some(Geometry::Preset { name, .. }) if name == "rect"));
}

#[test]
fn an_artistic_effect_keeps_the_original() {
    let mut e = deck();
    let before = picture(&e);
    run(&mut e, r#"{"cmd":"pictureArtistic","name":"artisticBlur"}"#);
    let p = picture(&e);
    assert_ne!(p.blip.embed, before.blip.embed);
    assert_eq!(
        bo_drawingml::picture::layer_embed(&p.blip.blip_children),
        before.blip.embed
    );
    // The gallery shows each effect on the original, not on what the last one made of it.
    let gallery = |e: &mut Engine| {
        run(e, r#"{"cmd":"pictureArtisticPreviews","size":32}"#)["picture"]["previews"].clone()
    };
    let with = gallery(&mut e);
    assert_eq!(with.as_array().map(Vec::len), Some(23));
    let mut fresh = deck();
    assert_eq!(gallery(&mut fresh), with);
    // Another effect starts from the original again and leaves no copy behind.
    run(
        &mut e,
        r#"{"cmd":"pictureArtistic","name":"artisticPencilSketch"}"#,
    );
    let bytes = e.save_pptx().unwrap();
    keep_copy(&bytes, "picture-artistic.pptx");
    let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let media = pkg
        .parts()
        .iter()
        .filter(|p| p.name.as_str().starts_with("/ppt/media/"))
        .count();
    assert_eq!(media, 2);
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "p.pptx").unwrap();
    let art = bo_drawingml::picture::read_artistic(&picture(&back).blip.blip_children).unwrap();
    assert_eq!(art.name, "artisticPencilSketch");
    // The background goes from the original; the effect is drawn on what is left.
    run(&mut e, r#"{"cmd":"pictureRemoveBackground"}"#);
    let both = picture(&e);
    assert!(bo_drawingml::picture::read_artistic(&both.blip.blip_children).is_some());
    assert_eq!(
        bo_drawingml::picture::layer_embed(&both.blip.blip_children),
        before.blip.embed
    );
    run(&mut e, r#"{"cmd":"pictureArtistic","name":"none"}"#);
    let cut = picture(&e);
    assert!(bo_drawingml::picture::read_background_removal(&cut.blip.blip_children).is_some());
    run(&mut e, r#"{"cmd":"pictureReset"}"#);
    let p = picture(&e);
    assert_eq!(p.blip.embed, before.blip.embed);
    assert_eq!(p.blip.blip_children.len(), 0);
}

#[test]
fn objects_turn_and_mirror_about_their_centre() {
    let mut e = deck();
    let x = |e: &Engine| picture(e).props.xfrm.unwrap();
    let start = x(&e);
    run(&mut e, r#"{"cmd":"turnShapes","degrees":30}"#);
    assert_eq!(x(&e).rot, Some(1_800_000));
    // Mirrored, it leans the other way.
    run(&mut e, r#"{"cmd":"flipShapes","horizontal":true}"#);
    assert_eq!((x(&e).rot, x(&e).flip_h), (Some(19_800_000), Some(true)));
    run(&mut e, r#"{"cmd":"flipShapes","horizontal":true}"#);
    run(&mut e, r#"{"cmd":"turnShapes","degrees":-30}"#);
    let end = x(&e);
    assert_eq!((end.off, end.ext), (start.off, start.ext));
    assert_eq!(end.rot.unwrap_or(0), 0);
    assert!(!end.flip_h.unwrap_or(false));
}
