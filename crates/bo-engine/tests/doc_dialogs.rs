//! The dialogs of BlueDoc through the command bridge and a saved file: links with their screen tip
//! (ECMA-376 Part 1, §17.16.22), captions (§17.16.5.56 SEQ), footnote numbers (§17.11.11), sorting,
//! places of Go To and table styles in theme colours (§17.7.6).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn ok(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{cmd}: {:?}", r.get("error"));
    r
}

fn select(e: &mut Engine, from: (usize, usize), to: (usize, usize)) {
    let pos = |p: (usize, usize)| json!({"p": p.0, "o": p.1});
    ok(
        e,
        &json!({"cmd": "setSelection", "selection": {"anchor": pos(from), "focus": pos(to)}}),
    );
}

fn with_text(text: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    ok(&mut e, &json!({"cmd": "insertText", "text": text}));
    e
}

fn text(e: &Engine) -> String {
    e.document().unwrap().plain_text()
}

/// The document after saving and opening, with a part of the file.
fn reopen(e: &Engine, part: &str) -> (Engine, String) {
    let bytes = e.save_docx().unwrap();
    let p = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let xml = String::from_utf8(p.part(part).unwrap().data.to_vec()).unwrap();
    let mut f = Engine::with_bundled_fonts();
    f.open(&bytes, "a.docx").unwrap();
    (f, xml)
}

#[test]
fn a_link_keeps_its_screen_tip_and_frame() {
    let mut e = with_text("see the page");
    select(&mut e, (0, 0), (0, 3));
    ok(
        &mut e,
        &json!({"cmd": "setLinkWith", "target": "https://example.com", "tip": "A \"tip\"", "frame": "_blank"}),
    );
    let (mut f, xml) = reopen(&e, "/word/document.xml");
    assert!(xml.contains("w:tgtFrame=\"_blank\""), "{xml}");
    let pos = json!({"p": 0, "o": 1});
    let r = ok(
        &mut f,
        &json!({"cmd": "setSelection", "selection": {"anchor": pos, "focus": pos}}),
    );
    let format = &r["format"];
    assert_eq!(format["link"], "https://example.com");
    assert_eq!(format["linkExtra"]["tip"], "A \"tip\"");
    assert_eq!(format["linkExtra"]["frame"], "_blank");
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(!reopen(&e, "/word/document.xml").1.contains("w:hyperlink"));
}

#[test]
fn a_caption_with_its_choices() {
    let mut e = with_text("A picture\nEnd");
    select(&mut e, (0, 0), (0, 0));
    ok(
        &mut e,
        &json!({"cmd": "insertCaptionWith", "label": "Map", "text": ": roads", "above": true, "format": "ROMAN"}),
    );
    assert!(text(&e).starts_with("Map I: roads"), "{}", text(&e));
    let r = ok(&mut e, &json!({"cmd": "captionState"}));
    assert_eq!(r["captions"][0]["seq"], "Map");
    assert_eq!(r["captions"][0]["next"], 2);
    let (_, xml) = reopen(&e, "/word/document.xml");
    assert!(xml.contains("SEQ Map"), "{xml}");
    ok(&mut e, &json!({"cmd": "undo"}));
    assert!(text(&e).starts_with("A picture"));
}

#[test]
fn sorts_paragraphs_by_two_fields() {
    let mut e = with_text("Name,No\nb,10\na,9\nb,2");
    select(&mut e, (0, 0), (3, 3));
    let before = text(&e);
    ok(
        &mut e,
        &json!({"cmd": "sortText", "separator": ",", "header": true, "keys": [
            {"field": 0, "by": "text"}, {"field": 1, "by": "number", "descending": true}
        ]}),
    );
    let lines: Vec<String> = text(&e).lines().map(str::to_owned).collect();
    assert_eq!(lines, ["Name,No", "a,9", "b,10", "b,2"]);
    ok(&mut e, &json!({"cmd": "undo"}));
    assert_eq!(text(&e), before);
}

#[test]
fn places_of_go_to() {
    let mut e = with_text("one\ntwo\n");
    select(&mut e, (2, 0), (2, 0));
    ok(&mut e, &json!({"cmd": "insertTable", "rows": 1, "cols": 1}));
    let count = |e: &mut Engine, kind: &str| {
        ok(e, &json!({"cmd": "goToPlaces", "kind": kind}))["places"]
            .as_array()
            .map_or(0, Vec::len)
    };
    assert_eq!(count(&mut e, "table"), 1);
    assert_eq!(count(&mut e, "equation"), 0);
    assert!(count(&mut e, "line") >= 3);
}

#[test]
fn a_themed_table_style_follows_the_theme() {
    let mut e = with_text("");
    ok(&mut e, &json!({"cmd": "insertTable", "rows": 3, "cols": 3}));
    ok(
        &mut e,
        &json!({"cmd": "tableEdit", "edit": {"kind": "look", "preset": "banner-accent1", "options": {"headerRow": true, "bandedRows": true}}}),
    );
    let (f, xml) = reopen(&e, "/word/styles.xml");
    let at = xml.find("BluestarBannerAccent1").unwrap();
    let style = &xml[at..];
    assert!(style.contains("w:themeFill=\"accent1\""), "{style}");
    assert!(style.contains("w:themeFillTint=\"33\""));
    assert!(style.contains("w:themeColor=\"background1\""));
    // The styles are the same after the file.
    let get = |e: &Engine| {
        (e.document().unwrap().styles.styles.iter())
            .find(|s| s.id == "BluestarBannerAccent1")
            .unwrap()
            .table_parts
            .clone()
    };
    assert_eq!(get(&f).len(), get(&e).len());
    for (a, b) in get(&f).iter().zip(get(&e)) {
        assert_eq!(a.kind, b.kind);
        assert_eq!(a.cell.shading, b.cell.shading);
        assert_eq!(a.cell.shading_theme, b.cell.shading_theme);
    }
}

#[test]
fn footnote_numbers_as_chosen_in_the_dialog() {
    let mut e = with_text("text");
    ok(
        &mut e,
        &json!({"cmd": "insertNote", "endnote": false, "text": "note"}),
    );
    ok(&mut e, &json!({"cmd": "state"}));
    ok(
        &mut e,
        &json!({"cmd": "setNoteOptions", "endnote": false, "options": {"fmt": "chicago", "start": 2, "restart": "eachPage", "pos": null}}),
    );
    let (mut f, _) = reopen(&e, "/word/document.xml");
    let r = ok(&mut f, &json!({"cmd": "noteSetup"}));
    let notes = &r["noteSetup"]["footnotes"];
    assert_eq!(notes["fmt"], "chicago", "{r}");
    assert_eq!(notes["start"], 2);
}
