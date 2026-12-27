//! Edits made while a file is written are not in it: only the written state becomes clean.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn doc(e: &mut Engine, cmd: &Value) -> Value {
    serde_json::from_str(&e.command_json(&cmd.to_string()).unwrap()).unwrap()
}
fn slide(e: &mut Engine, cmd: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{cmd}: {}", r["error"]);
    r
}
fn modified(e: &mut Engine) -> bool {
    doc(e, &json!({"cmd":"state"}))["modified"] == true
}
fn deck_modified(e: &mut Engine) -> bool {
    slide(e, &json!({"cmd":"state"}))["modified"] == true
}
fn deck() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/corpus/slide/slide-text-bullets.pptx"
    );
    e.open(&std::fs::read(path).unwrap(), "slide-text-bullets.pptx")
        .unwrap();
    e
}

#[test]
fn text_typed_while_a_document_is_written_stays_unsaved() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    let typed = json!({"cmd":"insertText","text":"a"});
    doc(&mut e, &typed);
    let id = e.begin_save();
    e.save_docx().unwrap();
    doc(&mut e, &typed);
    e.finish_save(id);
    assert!(modified(&mut e));
    // Back at the written state: nothing is left to save.
    doc(&mut e, &json!({"cmd":"undo"}));
    let undone = e.document().unwrap().plain_text();
    assert_eq!(modified(&mut e), undone != "a");
    let id = e.begin_save();
    e.finish_save(id);
    assert!(!modified(&mut e));
}

#[test]
fn a_save_that_was_overtaken_or_cancelled_cleans_nothing() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    doc(&mut e, &json!({"cmd":"insertText","text":"a"}));
    let first = e.begin_save();
    doc(&mut e, &json!({"cmd":"insertText","text":"b"}));
    let second = e.begin_save();
    e.finish_save(first);
    assert!(modified(&mut e));
    e.finish_save(second);
    assert!(!modified(&mut e));
    // Of the document before: means nothing for the new one.
    let old = e.begin_save();
    e.new_document("b.docx").unwrap();
    doc(&mut e, &json!({"cmd":"insertText","text":"c"}));
    e.finish_save(old);
    assert!(modified(&mut e));
}

#[test]
fn notes_typed_while_a_deck_is_written_stay_unsaved() {
    let mut e = deck();
    slide(&mut e, &json!({"cmd":"setNotes","slide":0,"text":"a"}));
    let id = e.begin_save();
    e.save_pptx().unwrap();
    // The same typing would join the step that is being saved.
    slide(&mut e, &json!({"cmd":"setNotes","slide":0,"text":"ab"}));
    e.finish_save(id);
    assert!(deck_modified(&mut e));
    slide(&mut e, &json!({"cmd":"undo"}));
    assert!(!deck_modified(&mut e), "the written state");
}

#[test]
fn a_master_view_opened_or_closed_while_writing_keeps_the_deck_unsaved() {
    let mut e = deck();
    slide(&mut e, &json!({"cmd":"masterView","on":true}));
    let id = e.begin_save();
    slide(&mut e, &json!({"cmd":"insertLayout","name":"L"}));
    slide(&mut e, &json!({"cmd":"masterView","on":false}));
    slide(&mut e, &json!({"cmd":"masterView","on":true}));
    e.finish_save(id);
    assert!(deck_modified(&mut e));
}
