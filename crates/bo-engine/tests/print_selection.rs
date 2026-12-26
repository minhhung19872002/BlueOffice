//! Print Selection, Read Mode columns, Enter in the outline and the list of merge rules
//! (CORE-PRINT-001, DOC-VIEW-001, DOC-MERGE-001).

#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use bo_engine::print::PrintOptions;
use bo_engine::Engine;
use serde_json::{json, Value};

/// Saves the document; kept in `BO_KEEP_DOCX` for `bo-cli validate` when that is set.
fn saved_docx(e: &mut Engine, name: &str) -> Vec<u8> {
    let bytes = e.save_docx().unwrap();
    if let Ok(dir) = std::env::var("BO_KEEP_DOCX") {
        std::fs::write(std::path::Path::new(&dir).join(name), &bytes).unwrap();
    }
    bytes
}

fn run(e: &mut Engine, c: Value) -> Value {
    serde_json::from_str(&e.command_json(&c.to_string()).unwrap()).unwrap()
}

fn document(lines: &[&str]) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("t.docx").unwrap();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            run(&mut e, json!({"cmd":"splitParagraph"}));
        }
        run(&mut e, json!({"cmd":"insertText","text":l}));
    }
    e
}

fn pages(e: &Engine) -> usize {
    e.layout().unwrap().pages.len()
}

fn select(e: &mut Engine, a: (usize, usize), b: (usize, usize)) {
    run(
        e,
        json!({"cmd":"setSelection","selection":{"anchor":{"p":a.0,"o":a.1},"focus":{"p":b.0,"o":b.1}}}),
    );
}

fn printed(e: &mut Engine) -> String {
    let o = PrintOptions::from_json(r#"{"pages":"selection"}"#).unwrap();
    let pdf = e.print_pdf(&o).unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&pdf, "p.pdf").unwrap();
    back.document().unwrap().plain_text()
}

#[test]
fn prints_only_the_selected_text_with_its_numbers() {
    let mut e = document(&["alpha", "bravo", "charlie", "delta"]);
    select(&mut e, (0, 0), (3, 5));
    run(
        &mut e,
        json!({"cmd":"defineList","levels":run_levels(),"apply":true}),
    );
    select(&mut e, (1, 2), (2, 4));
    let before = e.page_json(0).unwrap();
    let text = printed(&mut e);
    assert!(text.contains("avo") && text.contains("char"), "{text}");
    for no in ["alpha", "brav", "charl", "delta", "1.", "4."] {
        assert!(!text.contains(no), "{no}: {text}");
    }
    assert!(text.contains("2.") && text.contains("3."), "{text}");
    // The open document is untouched and still laid out.
    assert_eq!(e.page_json(0).unwrap(), before);
    // Nothing selected: an error, not an empty job.
    select(&mut e, (0, 0), (0, 0));
    let o = PrintOptions::from_json(r#"{"pages":"selection"}"#).unwrap();
    assert!(e.print_pdf(&o).is_err());
}

fn run_levels() -> Value {
    let l: Vec<Value> = (0..9)
        .map(|i| {
            json!({"format":"decimal","text":format!("%{}.", i + 1),"start":1,"legal":false,
                "indentLeft":720 * (i + 1),"hanging":360,"style":null})
        })
        .collect();
    json!(l)
}

#[test]
fn read_mode_flows_into_columns_and_keeps_the_place() {
    let long = "The quick brown fox jumps over the lazy dog. ".repeat(12);
    let lines: Vec<&str> = std::iter::repeat_n(long.as_str(), 14).collect();
    let mut e = document(&lines);
    let print_pages = pages(&e);
    assert!(print_pages >= 2);
    let r = run(
        &mut e,
        json!({"cmd":"setViewLayout","mode":"read","width":300,"height":400,"anchorPage":1}),
    );
    assert!(pages(&e) > print_pages * 2);
    let at = r["anchorPage"].as_u64().unwrap() as usize;
    assert!(at > 1 && at < pages(&e));
    let page: Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
    assert_eq!(
        (page["width"].as_f64(), page["height"].as_f64()),
        (Some(300.0), Some(400.0))
    );
    let r = run(
        &mut e,
        json!({"cmd":"setViewLayout","mode":"print","anchorPage":at}),
    );
    // The column that holds the start of page 2 begins at most one line before it.
    let back = r["anchorPage"].as_u64().unwrap();
    assert!(back <= 1);
    assert_eq!(pages(&e), print_pages);
}

#[test]
fn enter_in_the_outline_splits_a_heading_into_two() {
    let mut e = document(&["Part one", "body"]);
    run(&mut e, json!({"cmd":"setOutlineLevel","para":0,"level":1}));
    let level = |r: &Value, i: usize| {
        (
            r["outline"][i]["text"].as_str().unwrap().to_owned(),
            r["outline"][i]["level"].clone(),
        )
    };
    let start = run(&mut e, json!({"cmd":"outline"}));
    let heading = level(&start, 0).1;
    // Typed text and Enter arrive together, as one undo step.
    let r = run(
        &mut e,
        json!({"cmd":"setOutlineText","para":0,"text":"Part 1\nand one"}),
    );
    assert!(r["error"].is_null(), "{r}");
    assert_eq!(level(&r, 0), ("Part 1".into(), heading.clone()));
    assert_eq!(level(&r, 1), ("and one".into(), heading.clone()));
    // At the end of a heading: another heading, not body text.
    let r = run(
        &mut e,
        json!({"cmd":"setOutlineText","para":1,"text":"and one\n"}),
    );
    assert_eq!(level(&r, 2), (String::new(), heading));
    run(&mut e, json!({"cmd":"undo"}));
    run(&mut e, json!({"cmd":"undo"}));
    let r = run(&mut e, json!({"cmd":"outline"}));
    assert_eq!(r["outline"], start["outline"]);
}

#[test]
fn silent_merge_rules_are_marked_listed_and_removed() {
    let mut e = document(&["Dear"]);
    for rule in [
        json!({"kind":"skipIf","field":"City","op":"=","value":"Hue"}),
        json!({"kind":"set","name":"tone","value":"kind"}),
    ] {
        run(&mut e, json!({"cmd":"mergeInsertRule","rule":rule}));
    }
    assert!(!e.page_json(0).unwrap().contains("SKIPIF"));
    let r = run(&mut e, json!({"cmd":"mergeRules"}));
    assert_eq!(r["dirty"], json!([0]));
    assert_eq!(r["mergeOut"]["rules"][0]["code"], "SKIPIF «City» = \"Hue\"");
    let page: Value = serde_json::from_str(&e.page_json(0).unwrap()).unwrap();
    assert_eq!(page["rules"].as_array().unwrap().len(), 2);
    assert!(page["rules"][0]["x"].as_f64().unwrap() > 72.0);
    // Never in the printed page.
    assert!(!e.page(0).unwrap().to_json().contains("SKIPIF"));
    let r = run(&mut e, json!({"cmd":"mergeRemoveRule","para":0,"nth":0}));
    assert_eq!(r["mergeOut"]["rules"].as_array().unwrap().len(), 1);
    let r = run(&mut e, json!({"cmd":"undo"}));
    assert!(r["error"].is_null());
    let bytes = saved_docx(&mut e, "print_selection-1.docx");
    let mut back = Engine::with_bundled_fonts();
    back.open(&bytes, "r.docx").unwrap();
    let r = run(&mut back, json!({"cmd":"mergeRules"}));
    assert_eq!(r["mergeOut"]["rules"].as_array().unwrap().len(), 2);
}
