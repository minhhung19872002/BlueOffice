//! Diagrams in the files of the three programs: their definition parts draw them (a spreadsheet
//! program passes over the drawing part), and those of a file made elsewhere stay as they are.
//! `BO_KEEP_SMARTART=<dir>` keeps the files to look at in other programs.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_engine::{Engine, SheetEngine};
use serde_json::{json, Value};

const LAYOUTS: [&str; 27] = [
    "list",
    "listVertical",
    "process",
    "processChevron",
    "processVertical",
    "cycle",
    "cycleRadial",
    "hierarchy",
    "hierarchyHorizontal",
    "matrix",
    "matrixCentered",
    "pyramid",
    "pyramidInverted",
    "relationship",
    "relationshipTarget",
    "picture",
    "pictureStrip",
    "listColumns",
    "processSteps",
    "processTimeline",
    "cycleBlocks",
    "hierarchyTable",
    "matrixTitled",
    "pyramidList",
    "relationshipResult",
    "pictureCaption",
    "pictureCircles",
];

fn keep(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("BO_KEEP_SMARTART") {
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn items() -> Value {
    let rgba: Vec<u8> = [200, 30, 120, 255].repeat(60 * 40);
    let png = base64::engine::general_purpose::STANDARD
        .encode(bo_model3d::scene::encode_png(60, 40, &rgba));
    json!([
        { "text": "Plan", "level": 0 },
        { "text": "Costs", "level": 1 },
        { "text": "Team", "level": 1 },
        { "text": "Build", "level": 0, "picture": format!("data:image/png;base64,{png}") },
        { "text": "Ship", "level": 0 },
        { "text": "Learn", "level": 0 },
    ])
}

/// Every layout definition of a package draws shapes with text.
fn check(file: &[u8], count: usize) {
    let pkg = bo_opc::Package::read(file, &bo_opc::Limits::default()).unwrap();
    let parts = |of: &str| -> Vec<String> {
        (pkg.parts().iter())
            .filter(|p| p.name.contains(of) && p.name.ends_with(".xml"))
            .map(|p| String::from_utf8(p.data.clone()).unwrap())
            .collect()
    };
    let layouts = parts("/diagrams/layout");
    assert_eq!(layouts.len(), count);
    for l in &layouts {
        assert!(l.contains(r#"<dgm:alg type="composite"/>"#), "{l}");
        assert!(l.matches(r#"<dgm:presOf axis=""#).count() >= 3, "{l}");
    }
    assert!(parts("/diagrams/colors")
        .iter()
        .all(|c| c.contains("fillClrLst")));
    assert!(parts("/diagrams/quickStyle")
        .iter()
        .all(|c| c.contains("fillRef")));
}

#[test]
fn every_layout_is_defined_in_a_workbook() {
    for (name, look) in [
        ("all.xlsx", json!({})),
        ("rtl.xlsx", json!({ "rtl": true, "style": "outline" })),
    ] {
        workbook(name, &look);
    }
}

fn workbook(name: &str, look: &Value) {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("a.xlsx").unwrap();
    for (i, layout) in LAYOUTS.iter().enumerate() {
        let (row, col) = (1 + i as u32 / 5 * 12, 1 + i as u32 % 5 * 6);
        let mut c = json!({ "cmd": "insertSmartArt", "sheet": 0, "layout": layout,
            "from": [row, col], "to": [row + 10, col + 5], "items": items() });
        for (k, v) in look.as_object().unwrap() {
            c[k] = v.clone();
        }
        let r: Value = serde_json::from_str(&e.exec_json(&c.to_string()).unwrap()).unwrap();
        assert_eq!(r["index"], i, "{r}");
        if look["rtl"] == true {
            let c = json!({ "cmd": "setSmartArt", "sheet": 0, "index": i, "rtl": true });
            e.exec_json(&c.to_string()).unwrap();
        }
    }
    let saved = e.save("xlsx", 0).unwrap();
    keep(name, &saved);
    check(&saved, LAYOUTS.len());
}

#[test]
fn a_document_and_a_deck_have_them_too() {
    for layout in ["process", "hierarchy", "pictureStrip"] {
        let mut doc = Engine::with_bundled_fonts();
        doc.new_document("a.docx").unwrap();
        let c = json!({ "cmd": "insertSmartArt", "layout": layout, "items": items(),
            "width": 400, "height": 180 });
        let r: Value = serde_json::from_str(&doc.command_json(&c.to_string()).unwrap()).unwrap();
        assert!(r["error"].is_null(), "{r}");
        let saved = doc.save_docx().unwrap();
        keep(&format!("{layout}.docx"), &saved);
        check(&saved, 1);
    }

    let mut deck = Engine::with_bundled_fonts();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/corpus/slide/slide-text-bullets.pptx"
    );
    deck.open(&std::fs::read(path).unwrap(), "a.pptx").unwrap();
    for layout in ["process", "hierarchy", "pictureStrip"] {
        let c = json!({ "cmd": "insertSmartArt", "layout": layout, "items": items() });
        let r = deck
            .slide_command(serde_json::from_value(c).unwrap())
            .unwrap();
        assert!(r.error.is_none(), "{:?}", r.error);
    }
    let saved = deck.save_pptx().unwrap();
    keep("three.pptx", &saved);
    check(&saved, 3);
}

/// The diagrams of `tests/corpus/sheet` have definitions that are not BlueOffice's: they stay byte
/// for byte, also when something else of the sheet is changed. `BO_SMARTART_FILES=<dir>` adds
/// workbooks of other programs; each is kept again with another first item.
#[test]
fn the_definitions_of_a_file_stay() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/sheet");
    let mut seen = 0;
    let own = std::env::var("BO_SMARTART_FILES").ok();
    let dirs = [Some(dir.to_owned()), own.clone()];
    for f in dirs
        .iter()
        .flatten()
        .flat_map(|d| std::fs::read_dir(d).unwrap())
    {
        let path = f.unwrap().path();
        if path.extension().is_none_or(|x| x != "xlsx") {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let Ok(before) = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()) else {
            continue;
        };
        let defs: Vec<_> = (before.parts().iter())
            .filter(|p| p.name.contains("/diagrams/"))
            .collect();
        if defs.is_empty() {
            continue;
        }
        seen += 1;
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&bytes, "a.xlsx").unwrap();
        e.set_input(0, 40, 0, "changed").unwrap();
        let saved = e.save("xlsx", 0).unwrap();
        let after = bo_opc::Package::read(&saved, &bo_opc::Limits::default()).unwrap();
        for d in defs {
            let now = after.part(&d.name).map(|p| &p.data);
            assert_eq!(now, Some(&d.data), "{} {}", path.display(), d.name);
        }
        if own.as_deref().is_some_and(|d| path.starts_with(d)) {
            let c = json!({ "cmd": "setSmartArt", "sheet": 0, "index": 0, "items": items() });
            e.exec_json(&c.to_string()).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            keep(&format!("edited-{name}"), &e.save("xlsx", 0).unwrap());
        }
    }
    assert!(seen > 0);
}
