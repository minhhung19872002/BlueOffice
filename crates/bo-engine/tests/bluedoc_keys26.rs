//! BlueDoc: caps / small caps / double underline, column breaks, PageUp / PageDown by a screen and
//! enclosed characters, through the JSON bridge with undo, save and reopen.
//! `BO_ENCLOSE_OUT=<file.docx>` also writes the enclosed characters (for `bo-cli validate`).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut Engine, v: Value) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{v}: {:?}", r.get("error"));
    r
}

fn typed(text: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    run(&mut e, json!({"cmd":"insertText","text":text}));
    e
}

fn select(e: &mut Engine, a: usize, b: usize) {
    run(
        e,
        json!({"cmd":"setSelection","selection":{"anchor":{"p":0,"o":a},"focus":{"p":0,"o":b}}}),
    );
}

fn document_xml(bytes: &[u8]) -> String {
    let p = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
    String::from_utf8(p.part("/word/document.xml").unwrap().data.clone()).unwrap()
}

fn reopened(bytes: &[u8]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.open(bytes, "a.docx").unwrap();
    e
}

fn ops(e: &Engine, op: &str) -> Vec<Value> {
    let page: Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
    page["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["op"] == op)
        .cloned()
        .collect()
}

#[test]
fn caps_small_caps_and_double_underline_toggle_and_are_saved() {
    let mut e = typed("Hoa nhỏ");
    select(&mut e, 0, 3);
    for (kind, xml) in [
        ("allCaps", "<w:caps/>"),
        ("smallCaps", "<w:smallCaps/>"),
        ("doubleUnderline", "<w:u w:val=\"double\"/>"),
    ] {
        let cmd = json!({"cmd":"formatText","format":{"kind":kind}});
        run(&mut e, cmd.clone());
        let saved = document_xml(&e.save_docx().unwrap());
        assert!(saved.contains(xml), "{kind}: {saved}");
        run(&mut e, json!({"cmd":"undo"}));
        assert!(!document_xml(&e.save_docx().unwrap()).contains(xml));
        // Twice: off again.
        run(&mut e, cmd.clone());
        run(&mut e, cmd);
        assert!(!document_xml(&e.save_docx().unwrap()).contains(xml));
    }
}

#[test]
fn a_column_break_moves_the_rest_of_the_paragraph_to_the_next_column() {
    let mut e = typed("one two");
    run(
        &mut e,
        json!({"cmd":"setColumns","columns":{"count":2,"space":720}}),
    );
    select(&mut e, 4, 4);
    let before = run(&mut e, json!({"cmd":"state"}))["caret"].clone();
    let r = run(&mut e, json!({"cmd":"insertColumnBreak"}));
    let after = &r["caret"];
    assert_eq!(after["page"], 0);
    assert!(after["x"].as_f64().unwrap() > before["x"].as_f64().unwrap() + 100.0);
    assert!((after["y"].as_f64().unwrap() - before["y"].as_f64().unwrap()).abs() < 0.5);
    // Still one paragraph, the caret after the break.
    assert_eq!(e.session().unwrap().paragraph_count(), 1);
    let bytes = e.save_docx().unwrap();
    assert!(document_xml(&bytes).contains("<w:br w:type=\"column\"/>"));
    let back = reopened(&bytes);
    assert_eq!(
        back.session().unwrap().para_text(0).unwrap(),
        "one \u{b}two"
    );
    run(&mut e, json!({"cmd":"undo"}));
    assert_eq!(e.session().unwrap().para_text(0).unwrap(), "one two");
}

#[test]
fn a_screen_move_keeps_the_column_and_extends_with_shift() {
    let mut e = typed("0123456789");
    for _ in 0..80 {
        run(&mut e, json!({"cmd":"splitParagraph"}));
        run(&mut e, json!({"cmd":"insertText","text":"0123456789"}));
    }
    select(&mut e, 5, 5);
    let at = run(&mut e, json!({"cmd":"state"}))["caret"].clone();
    let y = at["y"].as_f64().unwrap() + 200.0;
    let r = run(
        &mut e,
        json!({"cmd":"moveScreen","page":0,"y":y,"down":true}),
    );
    let c = &r["caret"];
    assert_eq!(
        (c["page"].as_u64(), c["x"].as_f64()),
        (Some(0), at["x"].as_f64())
    );
    assert!((c["y"].as_f64().unwrap() - y).abs() < 20.0, "{c}");
    let p = r["selection"]["focus"]["p"].as_u64().unwrap();
    // Shift: the anchor stays; the next page is only another height.
    let r = run(
        &mut e,
        json!({"cmd":"moveScreen","page":1,"y":100.0,"down":true,"extend":true}),
    );
    assert_eq!(r["selection"]["anchor"]["p"].as_u64(), Some(p));
    assert_eq!(r["selection"]["focus"]["o"].as_u64(), Some(5));
    assert!(r["selection"]["focus"]["p"].as_u64().unwrap() > p);
    // Past the end twice: the last line, then the end of the text.
    let end = json!({"cmd":"moveScreen","page":9,"y":9999.0,"down":true});
    let r = run(&mut e, end.clone());
    assert_eq!(r["selection"]["focus"], json!({"p":80,"o":5}));
    let r = run(&mut e, end);
    assert_eq!(r["selection"]["focus"], json!({"p":80,"o":10}));
}

#[test]
fn enclosed_characters_are_drawn_changed_saved_and_taken_away() {
    let mut e = typed("10 abc");
    select(&mut e, 0, 6);
    let info = run(&mut e, json!({"cmd":"encloseInfo"}))["enclosed"].clone();
    assert_eq!(info, json!({"text":"10","shape":null,"enlarge":false}));
    assert_eq!(ops(&e, "path").len(), 0);
    let enclose =
        |shape: &str, style: &str| json!({"cmd":"enclose","text":"10","shape":shape,"style":style});
    run(&mut e, enclose("circle", "shrink"));
    // Only the first characters went into the frame; the rest is still there.
    assert_eq!(e.session().unwrap().para_text(0).unwrap(), "\u{fffc} abc");
    let ring = ops(&e, "path");
    assert_eq!(ring.len(), 1);
    assert!(ring[0]["stroke"].is_object(), "{}", ring[0]);
    let line = run(&mut e, json!({"cmd":"state"}))["caret"]["h"].clone();
    // The object is selected: the dialog opened again shows it, and changes it.
    let info = run(&mut e, json!({"cmd":"encloseInfo"}))["enclosed"].clone();
    assert_eq!(info, json!({"text":"10","shape":"circle","enlarge":false}));
    let shrunk = document_xml(&e.save_docx().unwrap());
    assert!(
        shrunk.contains("○") && shrunk.contains("\\s\\up"),
        "{shrunk}"
    );
    run(&mut e, enclose("diamond", "enlarge"));
    assert_eq!(ops(&e, "path").len(), 1);
    let taller = run(&mut e, json!({"cmd":"state"}))["caret"]["h"].clone();
    assert!(taller.as_f64().unwrap() > line.as_f64().unwrap());

    let bytes = e.save_docx().unwrap();
    if let Ok(out) = std::env::var("BO_ENCLOSE_OUT") {
        std::fs::write(out, &bytes).unwrap();
    }
    let xml = document_xml(&bytes);
    assert!(!xml.contains("fldSimple"), "{xml}");
    let mut back = reopened(&bytes);
    assert_eq!(ops(&back, "path").len(), 1);
    select(&mut back, 0, "\u{fffc}".len());
    let info = run(&mut back, json!({"cmd":"encloseInfo"}))["enclosed"].clone();
    assert_eq!(info, json!({"text":"10","shape":"diamond","enlarge":true}));
    // Changed after reopening, then without a frame: the text alone.
    run(&mut back, enclose("square", "shrink"));
    let again = reopened(&back.save_docx().unwrap());
    assert_eq!(ops(&again, "path").len(), 1);
    run(&mut back, enclose("square", "none"));
    assert_eq!(back.session().unwrap().para_text(0).unwrap(), "10 abc");
    assert_eq!(ops(&back, "path").len(), 0);
    run(&mut back, json!({"cmd":"undo"}));
    assert_eq!(ops(&back, "path").len(), 1);
}

/// Other producers put smaller text in the frame without the raising switch, in runs of
/// their own sizes and with no result.
#[test]
fn enclosed_characters_of_other_producers() {
    // Letters of the field code itself too.
    for letter in ["7", "a", "o", "e"] {
        other_producer(letter);
    }
}

fn other_producer(letter: &str) {
    let mut e = typed("x");
    select(&mut e, 0, 1);
    run(
        &mut e,
        json!({"cmd":"enclose","text":"x","shape":"circle","style":"shrink"}),
    );
    let bytes = e.save_docx().unwrap();
    let mut p = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let xml = document_xml(&bytes);
    let (a, b) = (
        xml.find("<w:p>").or(xml.find("<w:p ")).unwrap(),
        xml.find("</w:p>").unwrap(),
    );
    let run_of = |sz: u32, pos: &str, inner: &str| {
        format!("<w:r><w:rPr>{pos}<w:sz w:val=\"{sz}\"/></w:rPr>{inner}</w:r>")
    };
    let code = |t: &str| format!("<w:instrText xml:space=\"preserve\">{t}</w:instrText>");
    let para = format!(
        "<w:p>{}{}{}{}{}</w:p>",
        run_of(24, "", "<w:fldChar w:fldCharType=\"begin\"/>"),
        run_of(24, "", &code(" eq \\o\\ac(○,")),
        run_of(16, "<w:position w:val=\"3\"/>", &code(letter)),
        run_of(24, "", &code(")")),
        run_of(24, "", "<w:fldChar w:fldCharType=\"end\"/>"),
    );
    let new = format!("{}{para}{}", &xml[..a], &xml[b + "</w:p>".len()..]);
    p.put_part("/word/document.xml", new.into_bytes());
    let mut back = reopened(&p.write().unwrap());
    assert_eq!(ops(&back, "path").len(), 1);
    select(&mut back, 0, "\u{fffc}".len());
    let info = run(&mut back, json!({"cmd":"encloseInfo"}))["enclosed"].clone();
    assert_eq!(
        info,
        json!({"text":letter,"shape":"circle","enlarge":false})
    );
}

/// An equation of the EQ field saved as a complex field (the usual form) is drawn when opened,
/// and the file keeps its code.
#[test]
fn a_complex_equation_field_is_drawn_when_opened() {
    let mut e = typed("x");
    let bytes = e.save_docx().unwrap();
    let mut p = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let xml = document_xml(&bytes);
    let b = xml.find("</w:p>").unwrap();
    let field = concat!(
        "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>",
        "<w:r><w:instrText xml:space=\"preserve\"> EQ \\f(1,</w:instrText></w:r>",
        "<w:r><w:instrText xml:space=\"preserve\">2) </w:instrText></w:r>",
        "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>",
    );
    p.put_part(
        "/word/document.xml",
        format!("{}{field}{}", &xml[..b], &xml[b..]).into_bytes(),
    );
    let mut back = reopened(&p.write().unwrap());
    // Numerator, denominator and bar come on top of the text.
    let drawn = |e: &Engine| -> usize {
        let page: Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
        page["commands"].as_array().unwrap().len()
    };
    assert!(drawn(&back) > drawn(&e));
    run(&mut back, json!({"cmd":"insertText","text":"y"}));
    let kept = document_xml(&back.save_docx().unwrap());
    assert!(kept.contains("EQ \\f(1,2)"), "{kept}");
}

/// Another text typed in the dialog replaces the first character only: the rest of the
/// selection stays, over several paragraphs too (measured in the reference).
#[test]
fn enclosing_keeps_the_rest_of_the_selection() {
    let mut e = typed("Xin chào\nhai\nba");
    run(
        &mut e,
        json!({"cmd":"setSelection","selection":{"anchor":{"p":0,"o":1},"focus":{"p":2,"o":1}}}),
    );
    let info = run(&mut e, json!({"cmd":"encloseInfo"}))["enclosed"].clone();
    assert_eq!(info["text"], "in");
    run(
        &mut e,
        json!({"cmd":"enclose","text":"Z","shape":"circle","style":"shrink"}),
    );
    let s = e.session().unwrap();
    let paras: Vec<String> = (0..3).map(|p| s.para_text(p).unwrap()).collect();
    assert_eq!(paras, ["X\u{fffc} chào", "hai", "ba"]);
}
