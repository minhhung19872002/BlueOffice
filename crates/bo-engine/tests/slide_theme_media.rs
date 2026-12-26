//! SLIDE-MASTER-001: the background picture of an imported theme (`applyTheme` with a
//! file) comes along, is drawn, is written to the `.pptx` and leaves again on undo.
//!
//! With `BO_THEME_OUT=<dir>` the written files are kept there (for `bo-cli validate`).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_engine::Engine;
use bo_opc::{Limits, Package, Relationship, TargetMode};
use serde_json::{json, Value};

const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
const PLAIN: &str = "slide-action-links.pptx";

fn corpus(name: &str) -> Vec<u8> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/slide/");
    std::fs::read(format!("{dir}{name}")).unwrap()
}

/// A picture no corpus deck contains.
fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 16, 9);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let px: Vec<u8> = (0..16 * 9)
        .flat_map(|i| [(i % 251) as u8, 120, 77])
        .collect();
    enc.write_header().unwrap().write_image_data(&px).unwrap();
    out
}

fn text(pkg: &Package, part: &str) -> String {
    String::from_utf8(pkg.part(part).unwrap().data.clone()).unwrap()
}

fn image_rel(id: &str) -> Relationship {
    Relationship {
        id: id.into(),
        rel_type: REL_IMAGE.into(),
        target: "../media/image77.png".into(),
        mode: TargetMode::Internal,
    }
}

/// A deck whose master shows the theme's third background fill, a picture.
fn themed_deck() -> Package {
    let mut pkg = Package::read(&corpus("slide-rec-narration.pptx"), &Limits::default()).unwrap();
    let theme = "/ppt/theme/theme1.xml";
    let xml = text(&pkg, theme);
    let from = xml.find("<a:bgFillStyleLst>").unwrap();
    let at = from + xml[from..].find("<a:gradFill").unwrap();
    let end = xml.find("</a:bgFillStyleLst>").unwrap();
    let blip = r#"<a:blipFill rotWithShape="1"><a:blip xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:embed="rId5"/><a:stretch><a:fillRect/></a:stretch></a:blipFill>"#;
    let xml = format!("{}{blip}{}", &xml[..at], &xml[end..]);
    pkg.put_part(theme, xml.into_bytes());
    pkg.add_part("/ppt/media/image77.png", "image/png", png())
        .unwrap();
    pkg.set_relationships(theme, &[image_rel("rId5")]);
    let master = "/ppt/slideMasters/slideMaster1.xml";
    let xml = text(&pkg, master).replace(r#"<p:bgRef idx="1001">"#, r#"<p:bgRef idx="1003">"#);
    pkg.put_part(master, xml.into_bytes());
    pkg
}

/// A deck whose master has a picture background of its own.
fn master_deck() -> Package {
    let mut pkg = Package::read(&corpus("slide-rec-narration.pptx"), &Limits::default()).unwrap();
    let master = "/ppt/slideMasters/slideMaster1.xml";
    let xml = text(&pkg, master);
    let (a, b) = (xml.find("<p:bg>").unwrap(), xml.find("</p:bg>").unwrap());
    let bg = r#"<p:bg><p:bgPr><a:blipFill dpi="0" rotWithShape="1"><a:blip r:embed="rId77"/><a:stretch><a:fillRect/></a:stretch></a:blipFill><a:effectLst/></p:bgPr>"#;
    pkg.put_part(
        master,
        format!("{}{bg}{}", &xml[..a], &xml[b..]).into_bytes(),
    );
    pkg.add_part("/ppt/media/image77.png", "image/png", png())
        .unwrap();
    let mut rels = pkg.relationships(master).unwrap();
    rels.push(image_rel("rId77"));
    pkg.set_relationships(master, &rels);
    pkg
}

/// The deck as a theme file: a theme manager is the main part.
fn as_thmx(mut pkg: Package) -> Package {
    pkg.add_part(
        "/ppt/theme/themeManager.xml",
        "application/vnd.openxmlformats-officedocument.themeManager+xml",
        br#"<a:themeManager xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"/>"#
            .to_vec(),
    )
    .unwrap();
    pkg.set_relationships(
        "/ppt/theme/themeManager.xml",
        &[Relationship {
            id: "rId1".into(),
            rel_type: "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme"
                .into(),
            target: "theme1.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    pkg.set_relationships(
        "/",
        &[Relationship {
            id: "rId1".into(),
            rel_type: bo_opc::REL_OFFICE_DOCUMENT.into(),
            target: "ppt/theme/themeManager.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    pkg
}

fn open(bytes: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(bytes, "deck.pptx").unwrap();
    e
}

fn run(e: &mut Engine, v: &Value) -> Value {
    let s = e.slide_command_json(&v.to_string()).unwrap();
    let r: Value = serde_json::from_str(&s).unwrap();
    assert!(r.get("error").is_none(), "{v}: {:?}", r.get("error"));
    r
}

/// Page `i` draws the picture over the whole slide.
fn shows_picture(e: &Engine, i: usize) -> bool {
    let page: Value = serde_json::from_str(&e.page_json(i).unwrap()).unwrap();
    let ids: Vec<String> = page["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| {
            let c = c.get("image").filter(|x| x.is_object()).unwrap_or(c);
            (c["w"] == page["width"]).then(|| c["image"].as_str().map(str::to_owned))?
        })
        .collect();
    ids.iter().any(|id| e.image_bytes(id) == Some(&png()[..]))
}

fn holds_picture(bytes: &[u8]) -> usize {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    pkg.parts().iter().filter(|p| p.data == png()).count()
}

fn keep(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("BO_THEME_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn check(name: &str, file: &[u8], view: bool) {
    let b64 = base64::engine::general_purpose::STANDARD.encode(file);
    let mut e = open(&corpus(PLAIN));
    let before = e.save_pptx().unwrap();
    assert!(!shows_picture(&e, 0), "{name}");
    if view {
        run(&mut e, &json!({"cmd":"masterView","on":true}));
    }
    run(&mut e, &json!({"cmd":"applyTheme","file":b64,"all":true}));
    assert!(shows_picture(&e, 0), "{name}: not drawn");
    let undone_later = e.save_pptx().unwrap();
    if view {
        run(&mut e, &json!({"cmd":"masterView","on":false}));
        assert!(shows_picture(&e, 0), "{name}: not drawn on the slides");
    }
    let out = e.save_pptx().unwrap();
    assert_eq!(holds_picture(&undone_later), 1, "{name}");
    assert_eq!(holds_picture(&out), 1, "{name}");
    keep(&format!("{name}.pptx"), &out);
    assert!(shows_picture(&open(&out), 0), "{name}: lost on reopening");
    run(&mut e, &json!({"cmd":"undo"}));
    assert!(!shows_picture(&e, 0), "{name}: undo");
    assert_same(&e.save_pptx().unwrap(), &before, name);
}

/// The same parts with the same bytes.
fn assert_same(a: &[u8], b: &[u8], name: &str) {
    let read = |x: &[u8]| -> std::collections::BTreeMap<String, Vec<u8>> {
        let pkg = Package::read(x, &Limits::default()).unwrap();
        pkg.parts()
            .iter()
            .map(|p| (p.name.clone(), p.data.clone()))
            .collect()
    };
    let (a, b) = (read(a), read(b));
    let names = |m: &std::collections::BTreeMap<String, Vec<u8>>| -> Vec<String> {
        m.keys().cloned().collect()
    };
    assert_eq!(names(&a), names(&b), "{name}: undo");
    for (n, d) in &a {
        assert_eq!(
            String::from_utf8_lossy(d),
            String::from_utf8_lossy(&b[n]),
            "{name}: undo changed {n}"
        );
    }
}

#[test]
fn the_picture_of_an_imported_theme_is_the_background() {
    check("theme-deck", &themed_deck().write().unwrap(), false);
}

#[test]
fn the_picture_background_of_the_imported_master_comes_along() {
    check("master-deck", &master_deck().write().unwrap(), false);
}

#[test]
fn a_theme_file_brings_its_picture() {
    check(
        "theme-thmx",
        &as_thmx(themed_deck()).write().unwrap(),
        false,
    );
    check(
        "master-thmx",
        &as_thmx(master_deck()).write().unwrap(),
        false,
    );
}

#[test]
fn a_theme_file_without_masters_brings_its_picture() {
    let mut pkg = as_thmx(themed_deck());
    let names: Vec<String> = pkg.parts().iter().map(|p| p.name.clone()).collect();
    for n in names {
        if n.starts_with("/ppt/") && !n.contains("/theme/") && !n.contains("/image77") {
            pkg.remove_part(&n);
        }
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(pkg.write().unwrap());
    let mut e = open(&corpus(PLAIN));
    run(&mut e, &json!({"cmd":"applyTheme","file":b64}));
    assert_eq!(holds_picture(&e.save_pptx().unwrap()), 1);
}

#[test]
fn applied_in_the_master_view_the_picture_stays() {
    check("theme-view", &themed_deck().write().unwrap(), true);
    check("master-view", &master_deck().write().unwrap(), true);
}

#[test]
fn another_theme_takes_the_old_picture_out_of_the_file() {
    let mut e = open(&themed_deck().write().unwrap());
    assert!(shows_picture(&e, 0));
    run(&mut e, &json!({"cmd":"applyTheme","builtin":"harbor"}));
    assert_eq!(holds_picture(&e.save_pptx().unwrap()), 0);
    run(&mut e, &json!({"cmd":"undo"}));
    assert!(shows_picture(&e, 0));
    assert_eq!(holds_picture(&e.save_pptx().unwrap()), 1);
}

#[test]
fn a_missing_picture_leaves_no_dangling_relationship() {
    let mut pkg = themed_deck();
    pkg.remove_part("/ppt/media/image77.png");
    let b64 = base64::engine::general_purpose::STANDARD.encode(pkg.write().unwrap());
    let mut e = open(&corpus(PLAIN));
    run(&mut e, &json!({"cmd":"applyTheme","file":b64}));
    let out = e.save_pptx().unwrap();
    let pkg = Package::read(&out, &Limits::default()).unwrap();
    assert!(!text(&pkg, "/ppt/theme/theme1.xml").contains("rId5"));
}

/// The theme of the open deck, saved as a theme file: its picture is in it and shows again
/// where the file is applied.
#[test]
fn a_saved_theme_file_holds_the_picture_of_the_theme() {
    let deck = themed_deck().write().unwrap();
    let mut e = open(&deck);
    let file = e.theme_file().unwrap();
    keep("saved-theme.thmx", &file);
    // The same with the master view open, and from the bytes of the deck (`bo-cli convert`).
    run(&mut e, &json!({"cmd":"masterView","on":true}));
    assert_eq!(holds_picture(&e.theme_file().unwrap()), 1);
    let direct = bo_engine::variant::thmx_of(&deck).unwrap().unwrap();
    assert_eq!(holds_picture(&direct), 1);
    // A theme file re-saved keeps it too.
    assert_eq!(
        holds_picture(&bo_engine::variant::thmx_of(&file).unwrap().unwrap()),
        1
    );

    let pkg = Package::read(&file, &Limits::default()).unwrap();
    let rels = pkg.relationships("/theme/theme/theme1.xml").unwrap();
    assert_eq!(rels.len(), 1);
    let part = bo_opc::resolve_target("/theme/theme/theme1.xml", &rels[0].target);
    assert_eq!(pkg.part(&part).unwrap().data, png());
    assert_eq!(
        pkg.content_types().unwrap().get(&part),
        Some("image/png"),
        "{part}"
    );

    let b64 = base64::engine::general_purpose::STANDARD.encode(&file);
    let mut other = open(&corpus(PLAIN));
    run(&mut other, &json!({"cmd":"applyTheme","file":b64}));
    let saved = other.save_pptx().unwrap();
    assert_eq!(holds_picture(&saved), 1);
    let pkg = Package::read(&saved, &Limits::default()).unwrap();
    assert!(pkg
        .parts()
        .iter()
        .any(|p| p.name.contains("/media/") && p.data == png()));
}
