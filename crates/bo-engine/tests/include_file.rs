//! INCLUDETEXT / INCLUDEPICTURE from a picked file (DOC-FIELD-002) and comments-only
//! protection started in the editor (CORE-SEC-001).

#![allow(clippy::unwrap_used, clippy::needless_pass_by_value)]

use base64::Engine as _;
use bo_engine::Engine;
use serde_json::{json, Value};

const PNG: &[u8] = include_bytes!("../../../apps/desktop/src-tauri/icons/32x32.png");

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

fn text(e: &Engine) -> String {
    e.document().unwrap().plain_text()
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

fn select(e: &mut Engine, a: (usize, usize), b: (usize, usize)) {
    run(
        e,
        json!({"cmd":"setSelection","selection":{"anchor":{"p":a.0,"o":a.1},"focus":{"p":b.0,"o":b.1}}}),
    );
}

fn include(e: &mut Engine, kind: &str, name: &str, bytes: &[u8], bookmark: Option<&str>) -> Value {
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    run(
        e,
        json!({"cmd":"includeFile","kind":kind,"name":name,"data":data,"bookmark":bookmark}),
    )
}

#[test]
fn text_of_a_picked_file_is_the_fields_result_and_is_replaced() {
    let mut other = document(&["one", "two words", "three"]);
    select(&mut other, (1, 4), (1, 9));
    let r = run(&mut other, json!({"cmd":"bookmarkAdd","name":"Part"}));
    assert!(r["error"].is_null(), "{r}");
    let file = saved_docx(&mut other, "include_file-1.docx");

    let mut e = document(&["Start end"]);
    let before = e.document().unwrap().clone();
    select(&mut e, (0, 6), (0, 6));
    let r = include(&mut e, "text", "C:\\x\\part.docx", &file, None);
    assert!(r["error"].is_null(), "{r}");
    assert_eq!(text(&e), "Start \none\ntwo words\nthree\nend");
    run(&mut e, json!({"cmd":"undo"}));
    assert_eq!(*e.document().unwrap(), before);
    run(&mut e, json!({"cmd":"redo"}));

    // Updating fields opens nothing and keeps the text.
    run(&mut e, json!({"cmd":"updateFields"}));
    assert_eq!(text(&e), "Start \none\ntwo words\nthree\nend");

    // Saved as a field over three paragraphs, without the folder of the file.
    let saved = saved_docx(&mut e, "include_file-2.docx");
    let xml = String::from_utf8(
        bo_opc::Package::read(&saved, &bo_opc::Limits::default())
            .unwrap()
            .part("/word/document.xml")
            .unwrap()
            .data
            .clone(),
    )
    .unwrap();
    assert!(xml.contains("INCLUDETEXT \"part.docx\""), "{xml}");
    assert!(!xml.contains("C:"), "{xml}");
    let mut back = Engine::with_bundled_fonts();
    back.open(&saved, "b.docx").unwrap();
    // The caret in it: the file picked again (its bookmark only) takes its place.
    select(&mut back, (2, 3), (2, 3));
    let r = include(&mut back, "text", "part.docx", &file, Some("part"));
    assert!(r["error"].is_null(), "{r}");
    assert_eq!(text(&back), "Start \nwords\nend");
    let r = include(&mut back, "text", "part.docx", &file, Some("missing"));
    assert_eq!(r["error"], "noBookmark");
    assert_eq!(text(&back), "Start \nwords\nend");
}

#[test]
fn a_picked_picture_is_the_fields_result() {
    let mut e = document(&["ab"]);
    let before = e.document().unwrap().clone();
    select(&mut e, (0, 1), (0, 1));
    let r = include(&mut e, "picture", "logo.png", PNG, None);
    assert!(r["error"].is_null(), "{r}");
    let count = |e: &Engine| {
        format!("{:?}", e.document().unwrap().sections[0].blocks)
            .matches("INCLUDEPICTURE")
            .count()
    };
    assert_eq!(count(&e), 1);
    // Picked again with the caret beside it: replaced, not doubled.
    let r = include(&mut e, "picture", "new.png", PNG, None);
    assert!(r["error"].is_null(), "{r}");
    assert_eq!(count(&e), 1);
    let r = include(&mut e, "picture", "bad.png", b"no picture", None);
    assert!(!r["error"].is_null());
    assert_eq!(count(&e), 1);
    run(&mut e, json!({"cmd":"undo"}));
    run(&mut e, json!({"cmd":"undo"}));
    assert_eq!(*e.document().unwrap(), before);
}

#[test]
fn comments_only_protection_started_here_is_enforced_and_saved() {
    let mut e = document(&["alpha", "bravo"]);
    select(&mut e, (1, 0), (1, 5));
    run(&mut e, json!({"cmd":"addEditableRegion"}));
    let r = run(
        &mut e,
        json!({"cmd":"restrictEditing","comments":true,"password":"p"}),
    );
    assert_eq!(r["security"]["protection"]["edit"], "comments", "{r}");
    let check = |e: &mut Engine| {
        select(e, (0, 0), (0, 3));
        let r = run(e, json!({"cmd":"insertText","text":"X"}));
        assert!(!r["error"].is_null());
        assert_eq!(text(e), "alpha\nbravo");
        let r = include(e, "picture", "logo.png", PNG, None);
        assert!(!r["error"].is_null());
        select(e, (0, 0), (0, 3));
        let r = run(e, json!({"cmd":"addComment","text":"why?"}));
        assert!(r["error"].is_null(), "{r}");
        // The region left open can be typed in.
        select(e, (1, 2), (1, 2));
        let r = run(e, json!({"cmd":"insertText","text":"!"}));
        assert!(r["error"].is_null(), "{r}");
        assert_eq!(text(e), "alpha\nbr!avo");
    };
    let saved = saved_docx(&mut e, "include_file-3.docx");
    check(&mut e);
    let mut back = Engine::with_bundled_fonts();
    back.open(&saved, "b.docx").unwrap();
    check(&mut back);
    let r = run(
        &mut back,
        json!({"cmd":"stopRestrictEditing","password":"wrong"}),
    );
    assert!(!r["error"].is_null());
    run(
        &mut back,
        json!({"cmd":"stopRestrictEditing","password":"p"}),
    );
    select(&mut back, (0, 0), (0, 0));
    run(&mut back, json!({"cmd":"insertText","text":"Z"}));
    assert_eq!(text(&back), "Zalpha\nbr!avo");
}
