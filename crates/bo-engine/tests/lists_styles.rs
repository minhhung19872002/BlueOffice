//! Lists from the caret, list styles, self-updating styles, every instance of a style, and
//! AutoCorrect in headers, notes and text boxes — through the JSON bridge, saved and reopened.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn cmd(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{v}: {}", r["error"]);
    r
}

fn engine(text: &str) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.load(bo_engine::plain_text_document(text), "t.docx")
        .unwrap();
    cmd(&mut e, &json!({"cmd":"autoCorrect","reset":true}));
    e
}

fn reopen(e: &Engine) -> Engine {
    let bytes = bo_docx::write_docx(e.document().unwrap()).unwrap();
    // Kept for `bo-cli validate` when `BO_KEEP_DOCX` names a folder.
    if let Ok(dir) = std::env::var("BO_KEEP_DOCX") {
        let test = std::thread::current().name().unwrap_or("t").to_owned();
        let n = bytes.len();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("lists_styles-{test}-{n}.docx")),
            &bytes,
        )
        .unwrap();
    }
    let mut b = Engine::with_bundled_fonts();
    b.open(&bytes, "t.docx").unwrap();
    b
}

fn caret(e: &mut Engine, p: usize, o: usize) -> Value {
    let at = json!({"p":p,"o":o});
    cmd(
        e,
        &json!({"cmd":"setSelection","selection":{"anchor":at,"focus":at}}),
    )
}

fn typed(e: &mut Engine, t: &str) -> Value {
    let mut r = Value::Null;
    for c in t.chars() {
        r = cmd(e, &json!({"cmd":"insertText","text":c.to_string()}));
    }
    r
}

#[test]
fn the_list_at_the_caret_is_loaded_changed_and_kept_in_the_file() {
    let mut e = engine("one\ntwo\nthree");
    let r = cmd(&mut e, &json!({"cmd":"listDefinition"}));
    assert_eq!(r["listDef"]["levels"].as_array().unwrap().len(), 0);
    cmd(&mut e, &json!({"cmd":"selectAll"}));
    cmd(
        &mut e,
        &json!({"cmd":"formatParagraph","format":{"kind":"numbering"}}),
    );
    caret(&mut e, 1, 0);
    let r = cmd(&mut e, &json!({"cmd":"listDefinition"}));
    let mut levels = r["listDef"]["levels"].clone();
    assert_eq!(levels.as_array().unwrap().len(), 9);
    levels[0]["text"] = json!("(%1)");
    levels[0]["align"] = json!("right");
    levels[0]["suffix"] = json!("space");
    levels[0]["font"] = json!("Arial");
    cmd(&mut e, &json!({"cmd":"changeList","levels":levels}));
    let mut b = reopen(&e);
    caret(&mut b, 2, 0);
    let r = cmd(&mut b, &json!({"cmd":"listDefinition"}));
    assert_eq!(r["listDef"]["levels"], levels);
    cmd(&mut e, &json!({"cmd":"undo"}));
    let r = cmd(&mut e, &json!({"cmd":"listDefinition"}));
    assert_eq!(r["listDef"]["levels"][0]["text"], "%1.");
}

#[test]
fn a_list_style_survives_the_file_and_numbers_its_lists() {
    let mut e = engine("one\ntwo");
    let level = json!({"format":"upperRoman","text":"%1)","start":1,"indent":720,"hanging":360});
    let r = cmd(
        &mut e,
        &json!({"cmd":"defineListStyle","name":"Clauses","levels":[level],"apply":false}),
    );
    assert_eq!(r["listDef"]["style"], "Clauses");
    caret(&mut e, 1, 0);
    cmd(&mut e, &json!({"cmd":"applyListStyle","id":"Clauses"}));
    let mut b = reopen(&e);
    // The paragraph's own list has no levels in the file (§17.9.21): they come from the style.
    caret(&mut b, 1, 0);
    let r = cmd(&mut b, &json!({"cmd":"listDefinition"}));
    assert_eq!(r["listDef"]["levels"][0]["text"], "%1)");
    assert_eq!(r["listDef"]["styles"][0]["name"], "Clauses");
    // Changing the style reaches it.
    let mut levels = r["listDef"]["levels"].clone();
    levels[0]["text"] = json!("§%1");
    cmd(
        &mut b,
        &json!({"cmd":"changeList","style":"Clauses","levels":levels}),
    );
    let r = cmd(&mut b, &json!({"cmd":"listDefinition"}));
    assert_eq!(r["listDef"]["levels"][0]["text"], "§%1");
}

#[test]
fn formatting_reaches_every_instance_of_a_style() {
    let mut e = engine("one\ntwo\nthree");
    for p in [0, 2] {
        caret(&mut e, p, 0);
        cmd(&mut e, &json!({"cmd":"applyStyle","id":"Heading1"}));
    }
    let r = cmd(&mut e, &json!({"cmd":"styleSelectAll","id":"Heading1"}));
    assert_eq!(r["selection"]["focus"]["p"], 0);
    assert_eq!(r["textRanges"].as_array().unwrap().len(), 2);
    cmd(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"italic"}}),
    );
    let on: Vec<bool> = (0..3)
        .map(|p| caret(&mut e, p, 1)["format"]["italic"].as_bool().unwrap())
        .collect();
    assert_eq!(on, [true, false, true]);
}

#[test]
fn a_self_updating_style_follows_direct_formatting() {
    let mut e = engine("one\ntwo\nthree");
    for p in [0, 2] {
        caret(&mut e, p, 0);
        cmd(&mut e, &json!({"cmd":"applyStyle","id":"Heading1"}));
    }
    let mut spec =
        cmd(&mut e, &json!({"cmd":"styleDetails","id":"Heading1"}))["styleMgr"]["spec"].clone();
    spec["autoUpdate"] = json!(true);
    cmd(
        &mut e,
        &json!({"cmd":"styleModify","id":"Heading1","spec":spec}),
    );
    cmd(
        &mut e,
        &json!({"cmd":"setSelection","selection":{"anchor":{"p":0,"o":0},"focus":{"p":0,"o":3}}}),
    );
    cmd(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"italic"}}),
    );
    cmd(
        &mut e,
        &json!({"cmd":"formatParagraph","format":{"kind":"align","align":"Center"}}),
    );
    let mut b = reopen(&e);
    let r = caret(&mut b, 2, 1);
    assert_eq!(r["format"]["italic"], true);
    assert_eq!(r["format"]["align"], "Center");
    cmd(&mut e, &json!({"cmd":"undo"}));
    cmd(&mut e, &json!({"cmd":"undo"}));
    let r = caret(&mut e, 2, 1);
    assert_eq!(r["format"]["italic"], false);
}

#[test]
fn typing_in_a_header_and_a_note_is_corrected() {
    let mut e = engine("body");
    cmd(
        &mut e,
        &json!({"cmd":"editHeaderFooter","page":0,"header":true}),
    );
    let r = typed(&mut e, "(c) teh ");
    assert!(!r["corrected"].is_null(), "{r}");
    cmd(&mut e, &json!({"cmd":"closeHeaderFooter"}));
    let head = |e: &Engine| format!("{:?}", e.document().unwrap().sections[0].headers);
    assert!(
        head(&e).contains('©') && !head(&e).contains("teh"),
        "{}",
        head(&e)
    );
    caret(&mut e, 0, 4);
    cmd(&mut e, &json!({"cmd":"insertNote","endnote":false}));
    typed(&mut e, "1/2 of");
    // The correction is a step of its own.
    caret(&mut e, 0, 6);
    let notes = format!("{:?}", e.document().unwrap().footnotes);
    assert!(notes.contains('½'), "{notes}");
}

#[test]
fn a_table_style_changes_part_by_part() {
    let mut e = engine("one");
    let mut st = bo_model::Style::new("Blue", "Blue", bo_model::StyleKind::Table);
    st.custom = true;
    let mut d = e.document().unwrap().clone();
    d.styles.styles.push(st);
    e.load(d, "t.docx").unwrap();
    let r = cmd(&mut e, &json!({"cmd":"tableStyleParts","id":"Blue"}));
    assert_eq!(r["styleMgr"]["tableParts"].as_array().unwrap().len(), 13);
    let parts = json!([
        {"part":"wholeTable","lines":"all","border":{"style":"single","size":8,"color":"808080"},"size":20},
        {"part":"firstRow","bold":true,"fill":"1F4E79","color":"FFFFFF","vAlign":"center"},
        {"part":"band1Horz","fill":"EEEEEE"},
    ]);
    cmd(
        &mut e,
        &json!({"cmd":"tableStyleModify","id":"Blue","parts":parts}),
    );
    let mut b = reopen(&e);
    let r = cmd(&mut b, &json!({"cmd":"tableStyleParts","id":"Blue"}));
    let p = &r["styleMgr"]["tableParts"];
    assert_eq!(
        (p[0]["lines"].as_str(), p[0]["size"].as_u64()),
        (Some("all"), Some(20))
    );
    assert_eq!(
        (p[1]["fill"].as_str(), p[1]["bold"].as_bool()),
        (Some("1F4E79"), Some(true))
    );
    assert_eq!(p[1]["vAlign"], "center");
    let st = b.document().unwrap().styles.table_style("Blue").unwrap();
    // Bands show only with a band size.
    assert_eq!(st.row_band, 1);
    // Taking one part's fill away leaves the others.
    let mut head = p[1].clone();
    head["fill"] = Value::Null;
    cmd(
        &mut b,
        &json!({"cmd":"tableStyleModify","id":"Blue","parts":[head]}),
    );
    let r = cmd(&mut b, &json!({"cmd":"tableStyleParts","id":"Blue"}));
    let p = &r["styleMgr"]["tableParts"];
    assert!(p[1]["fill"].is_null());
    assert_eq!(
        (p[1]["bold"].as_bool(), p[7]["fill"].as_str()),
        (Some(true), Some("EEEEEE"))
    );
    cmd(&mut e, &json!({"cmd":"undo"}));
    let r = cmd(&mut e, &json!({"cmd":"tableStyleParts","id":"Blue"}));
    assert!(r["styleMgr"]["tableParts"][1]["bold"].is_null());
}

#[test]
fn a_quick_look_is_a_table_style_in_the_file_and_filled_in_other_formats() {
    let mut e = engine("text");
    cmd(&mut e, &json!({"cmd":"insertTable","rows":3,"cols":2}));
    let look = json!({"cmd":"tableEdit","edit":{"kind":"look","preset":"gridBlue"}});
    let r = cmd(&mut e, &look);
    assert_eq!(r["format"]["table"]["look"], "gridBlue", "{r}");
    assert_eq!(r["format"]["table"]["lookOptions"]["bandedRows"], true);
    let back = reopen(&e);
    let (a, b) = (e.document().unwrap(), back.document().unwrap());
    let parts = |d: &bo_model::Document| d.style("BluestarGridBlue").unwrap().table_parts.clone();
    assert_eq!(parts(a), parts(b));
    assert_eq!(parts(b).len(), 6);
    // The page draws the fills of the style, before and after.
    let page = |e: &Engine| e.page_json(0).unwrap();
    let (one, two) = (page(&e), page(&back));
    for (hex, rgb) in [("b9d2ee", "[185,210,238,"), ("e8f0fa", "[232,240,250,")] {
        assert!(one.contains(rgb) && two.contains(rgb), "{hex}");
        let html = String::from_utf8(e.export_as("html").unwrap()).unwrap();
        assert!(html.to_ascii_lowercase().contains(hex), "{hex} in html");
    }
}

#[test]
fn a_list_style_copied_by_the_organizer_stays_linked_to_its_levels() {
    let mut a = engine("text");
    let level = json!({"format":"decimal","text":"§%1","start":1,"indent":720,"hanging":360});
    let r = cmd(
        &mut a,
        &json!({"cmd":"defineListStyle","name":"Clauses","levels":[level],"apply":false}),
    );
    assert!(r["error"].is_null(), "{r}");
    let from = a.document().unwrap().clone();
    let id = from
        .styles
        .styles
        .iter()
        .find(|s| s.name == "Clauses")
        .unwrap()
        .id
        .clone();
    let mut to = bo_model::Document::default();
    bo_edit::styles::copy_styles(&from, &mut to, std::slice::from_ref(&id));
    let links = &to.numbering.style_links;
    assert_eq!(links.len(), 1);
    assert!(links[0].definition && links[0].style == id);
    let abs = to
        .numbering
        .abstract_of(to.style(&id).unwrap().ppr.num.unwrap().num_id);
    assert_eq!(abs, Some(links[0].abstract_id));
    // Copied over itself: still one definition.
    bo_edit::styles::copy_styles(&from, &mut to, std::slice::from_ref(&id));
    assert_eq!(to.numbering.style_links.len(), 1);
}
