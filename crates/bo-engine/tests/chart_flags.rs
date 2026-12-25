//! Charts of files that leave out `c:varyColors`, `c:delete`, `c:roundedCorners` and `c:overlay`
//! (ECMA-376 Part 1, §21.2.2; third-party libraries do): the part of an untouched chart stays as it
//! is on saving, in all three formats, and one that is edited says what the file left to a default.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::SheetEngine;
use bo_engine::Engine;
use bo_opc::{Limits, Package};
use serde_json::json;

const FLAGS: [&str; 4] = ["varyColors", "delete", "roundedCorners", "overlay"];

fn corpus(file: &str) -> Vec<u8> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/");
    std::fs::read(format!("{root}{file}")).unwrap()
}

fn read(bytes: &[u8]) -> Package {
    Package::read(bytes, &Limits::default()).unwrap()
}

/// The names and contents of the chart parts.
fn charts(bytes: &[u8]) -> Vec<(String, String)> {
    let p = read(bytes);
    let mut v: Vec<(String, String)> = p
        .parts()
        .iter()
        .filter(|x| x.name.contains("/charts/chart") && x.name.ends_with(".xml"))
        .map(|x| (x.name.clone(), String::from_utf8(x.data.clone()).unwrap()))
        .collect();
    v.sort();
    v
}

/// The file with the four elements taken out of its charts.
fn without_flags(bytes: &[u8]) -> Vec<u8> {
    let mut p = read(bytes);
    let parts = charts(bytes);
    assert!(!parts.is_empty());
    for (name, mut xml) in parts {
        for f in FLAGS {
            for v in ["0", "1"] {
                xml = xml.replace(&format!("<c:{f} val=\"{v}\"/>"), "");
            }
            assert!(!xml.contains(&format!("c:{f}")), "{f} in {name}");
        }
        p.put_part(&name, xml.into_bytes());
    }
    p.write().unwrap()
}

/// Every flag is written as on, as the reference apps read a missing one.
fn says_on(xml: &str) {
    for f in FLAGS {
        assert!(xml.contains(&format!("<c:{f} val=\"1\"/>")), "{f}\n{xml}");
        assert!(!xml.contains(&format!("<c:{f} val=\"0\"/>")), "{f}\n{xml}");
    }
}

#[test]
fn workbook_charts_keep_missing_flags_until_edited() {
    let src = without_flags(&corpus("sheet/charts-1.xlsx"));
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&src, "a.xlsx").unwrap();
    e.set_input(0, 40, 0, "note").unwrap();
    assert_eq!(charts(&e.save("xlsx", 0).unwrap()), charts(&src));
    let sheet = e
        .workbook()
        .unwrap()
        .sheets
        .iter()
        .position(|s| !s.charts.is_empty())
        .unwrap();
    let edit = json!({ "cmd": "chartDesign", "sheet": sheet, "index": 0,
        "elements": { "title": { "text": "New" } } });
    e.exec_json(&edit.to_string()).unwrap();
    let out = charts(&e.save("xlsx", 0).unwrap());
    let edited: Vec<_> = out.iter().filter(|c| !charts(&src).contains(c)).collect();
    assert_eq!(edited.len(), 1);
    says_on(&edited[0].1);
}

#[test]
fn slide_charts_keep_missing_flags_until_edited() {
    let src = without_flags(&corpus("slide/slide-charts-column.pptx"));
    let mut e = Engine::with_bundled_fonts();
    e.open(&src, "a.pptx").unwrap();
    let edit = json!({ "cmd": "insertTextBox", "text": "note" });
    e.slide_command_json(&edit.to_string()).unwrap();
    assert_eq!(charts(&e.save_pptx().unwrap()), charts(&src));
}

#[test]
fn document_charts_keep_missing_flags_until_edited() {
    let src = without_flags(&corpus("doc/doc-chart-1.docx"));
    let mut e = Engine::with_bundled_fonts();
    e.open(&src, "a.docx").unwrap();
    e.command_json(r#"{"cmd":"insertText","text":"note"}"#)
        .unwrap();
    assert_eq!(charts(&e.save_docx().unwrap()), charts(&src));
}
