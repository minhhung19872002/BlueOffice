//! Restricted editing (CORE-SEC-001, DOC-FORM-001; ECMA-376 Part 1, §17.15.1.29
//! documentProtection `readOnly`, `comments`, `forms`, `trackedChanges`) holds for every way
//! into the document: notes, headers, text boxes, styles, page design.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn cmd(e: &mut Engine, v: &Value) -> Value {
    serde_json::from_str(&e.command_json(&v.to_string()).unwrap()).unwrap()
}

/// Text, a footnote, a header and a text box.
fn doc() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    cmd(&mut e, &json!({"cmd": "insertText", "text": "one two"}));
    cmd(
        &mut e,
        &json!({"cmd": "insertNote", "endnote": false, "text": "note"}),
    );
    cmd(&mut e, &json!({"cmd": "closeHeaderFooter"}));
    cmd(
        &mut e,
        &json!({"cmd": "editHeaderFooter", "page": 0, "header": true}),
    );
    cmd(&mut e, &json!({"cmd": "insertText", "text": "head"}));
    cmd(&mut e, &json!({"cmd": "closeHeaderFooter"}));
    e
}

fn protect(e: &mut Engine, edit: &str) {
    let r = cmd(
        e,
        &json!({"cmd": "protectDocument", "edit": edit, "password": ""}),
    );
    assert!(r.get("error").is_none(), "{r}");
}

fn saved(e: &Engine) -> bo_model::Document {
    e.document().unwrap().clone()
}

/// Commands that change the document outside the text of a region.
fn changes() -> Vec<Value> {
    let d = cmd(&mut doc(), &json!({"cmd": "styleDetails", "id": "Normal"}));
    let mut spec = d["styleMgr"]["spec"].clone();
    spec["bold"] = json!(true);
    vec![
        json!({"cmd": "insertText", "text": "x"}),
        json!({"cmd": "setNoteText", "endnote": false, "id": 2, "text": "x"}),
        json!({"cmd": "setPageColor", "color": "FF0000"}),
        json!({"cmd": "setWatermark", "watermark": {"text": "x"}}),
        json!({"cmd": "applyTheme", "id": "ocean"}),
        json!({"cmd": "setColumns", "count": 2}),
        json!({"cmd": "setHyphenation", "hyphenation": {"auto": true, "zone": null, "consecutiveLimit": null, "noCaps": false}}),
        json!({"cmd": "setDefaultTabStop", "twips": 500}),
        json!({"cmd": "styleModify", "id": "Normal", "spec": spec}),
        json!({"cmd": "bookmarkAdd", "name": "here"}),
        json!({"cmd": "setHeaderOptions", "titlePage": true, "evenAndOdd": true}),
        json!({"cmd": "setPageSetup", "scope": "document", "setup": {"width": 11906, "height": 16838,
            "marginTop": 1000, "marginBottom": 1440, "marginLeft": 1440, "marginRight": 1440,
            "header": 700, "footer": 708, "columns": 1, "columnSpace": 708}}),
    ]
}

#[test]
fn nothing_changes_a_read_only_document() {
    for edit in ["readOnly", "comments"] {
        let mut free = doc();
        let mut effective = 0;
        let mut e = doc();
        protect(&mut e, edit);
        let before = saved(&e);
        for c in changes() {
            // The command is a real one: it changes a document that is not protected.
            let was = saved(&free);
            let ok = free.command_json(&c.to_string()).is_ok() && saved(&free) != was;
            effective += usize::from(ok);
            let r = e.command_json(&c.to_string());
            assert!(saved(&e) == before, "{edit}: {c} changed the document");
            if ok {
                let r: Value = serde_json::from_str(&r.unwrap()).unwrap();
                assert_eq!(r["error"], "document protected", "{edit}: {c}");
            }
        }
        assert!(effective >= 9, "only {effective} commands do anything");
    }
}

/// Click at the first line whose source is a note.
fn click_note(e: &mut Engine) -> Value {
    let (x, y) = {
        let p = &e.layout().unwrap().pages[0];
        let l = p
            .lines
            .iter()
            .find(|l| matches!(l.source, bo_layout::LineSource::Note { .. }))
            .unwrap();
        (l.carets.last().unwrap().1, l.top + l.height / 2.0)
    };
    cmd(
        e,
        &json!({"cmd": "click", "page": 0, "x": x, "y": y, "extend": false, "count": 1}),
    )
}

#[test]
fn clicks_do_not_open_notes_and_headers_of_a_protected_document() {
    for edit in ["readOnly", "comments", "forms"] {
        let mut e = doc();
        assert_eq!(click_note(&mut e)["story"]["kind"], "footnote");
        protect(&mut e, edit);
        let before = saved(&e);
        assert!(click_note(&mut e)["story"].is_null(), "{edit}");
        cmd(&mut e, &json!({"cmd": "insertText", "text": "x"}));
        let r = cmd(
            &mut e,
            &json!({"cmd": "click", "page": 0, "x": 100, "y": 40, "extend": false, "count": 2}),
        );
        assert!(r["story"].is_null(), "{edit}");
        cmd(&mut e, &json!({"cmd": "insertText", "text": "x"}));
        assert!(saved(&e) == before, "{edit}");
    }
}

#[test]
fn a_note_open_when_editing_is_restricted_is_closed() {
    let mut e = doc();
    click_note(&mut e);
    cmd(&mut e, &json!({"cmd": "insertText", "text": "s"}));
    let r = cmd(&mut e, &json!({"cmd": "restrictEditing", "password": ""}));
    assert!(r.get("error").is_none(), "{r}");
    let r = cmd(&mut e, &json!({"cmd": "insertText", "text": "x"}));
    assert_eq!(r["error"], "document protected");
    let d = saved(&e);
    let b = d.footnotes.values().next().unwrap()[0]
        .as_paragraph()
        .unwrap();
    assert!(b.plain_text().ends_with("notes"), "{}", b.plain_text());
}

#[test]
fn comments_only_allows_comments_and_replies() {
    let mut e = doc();
    cmd(
        &mut e,
        &json!({"cmd": "setSelection", "selection": {"anchor": {"p": 0, "o": 0}, "focus": {"p": 0, "o": 3}}}),
    );
    protect(&mut e, "comments");
    let r = cmd(&mut e, &json!({"cmd": "addComment", "text": "why"}));
    assert!(r.get("error").is_none(), "{r}");
    let id = r["review"]["comments"][0]["id"].clone();
    let r = cmd(
        &mut e,
        &json!({"cmd": "replyComment", "id": id, "text": "so"}),
    );
    assert!(r.get("error").is_none(), "{r}");
    assert_eq!(r["review"]["comments"].as_array().unwrap().len(), 2);
    // Read-only: no comments either, nor replies.
    cmd(&mut e, &json!({"cmd": "unprotectDocument", "password": ""}));
    protect(&mut e, "readOnly");
    let before = saved(&e);
    for c in [
        json!({"cmd": "addComment", "text": "x"}),
        json!({"cmd": "replyComment", "id": id, "text": "x"}),
        json!({"cmd": "resolveComment", "id": id, "done": true}),
        json!({"cmd": "deleteComment", "id": id}),
    ] {
        assert_eq!(cmd(&mut e, &c)["error"], "document protected", "{c}");
        assert!(saved(&e) == before, "{c}");
    }
}

/// Locked tracking holds in headers, footers and notes too.
#[test]
fn locked_tracking_holds_in_headers_and_notes() {
    let mut e = doc();
    protect(&mut e, "trackedChanges");
    for open in [
        json!({"cmd": "editHeaderFooter", "page": 0, "header": true}),
        json!({"cmd": "editNote", "endnote": false, "id": 2}),
    ] {
        let n = |r: &Value| r["review"]["revisions"].as_array().unwrap().len();
        let r = cmd(&mut e, &open);
        assert!(!r["story"].is_null(), "{r}");
        let had = n(&cmd(&mut e, &json!({"cmd": "review"})));
        cmd(&mut e, &open);
        cmd(&mut e, &json!({"cmd": "insertText", "text": "new"}));
        let r = cmd(&mut e, &json!({"cmd": "review"}));
        assert_eq!(n(&r), had + 1, "tracked");
        for c in [
            json!({"cmd": "setTrackChanges", "on": false}),
            json!({"cmd": "acceptAllRevisions"}),
            json!({"cmd": "rejectRevision", "id": null}),
        ] {
            cmd(&mut e, &open);
            assert_eq!(cmd(&mut e, &c)["error"], "review:locked", "{c}");
        }
        let r = cmd(&mut e, &json!({"cmd": "review"}));
        assert_eq!(n(&r), had + 1);
        assert_eq!(r["review"]["trackChanges"], true);
    }
}

/// §17.15.1 doNotShadeFormData: drawn, undone, written and read; refused while protected.
#[test]
fn form_field_shading_is_a_setting_of_the_document() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    cmd(&mut e, &json!({"cmd": "insertFormField", "kind": "text"}));
    let grey = |e: &Engine| e.page_json(0).unwrap().contains("[217,217,217,255]");
    assert!(grey(&e));
    let r = cmd(&mut e, &json!({"cmd": "setFormShading", "on": false}));
    assert_eq!(r["formShadingOff"], true, "{r}");
    assert!(!grey(&e));
    let mut back = Engine::with_bundled_fonts();
    let bytes = e.save_docx().unwrap();
    back.open(&bytes, "b.docx").unwrap();
    assert!(!grey(&back));
    // A file that has the setting is patched.
    cmd(&mut back, &json!({"cmd": "setFormShading", "on": true}));
    let bytes = back.save_docx().unwrap();
    back.open(&bytes, "c.docx").unwrap();
    assert!(grey(&back));
    cmd(&mut back, &json!({"cmd": "setFormShading", "on": false}));
    let bytes = back.save_docx().unwrap();
    back.open(&bytes, "d.docx").unwrap();
    assert!(!grey(&back));
    cmd(&mut e, &json!({"cmd": "undo"}));
    assert!(grey(&e));
    protect(&mut e, "forms");
    let r = cmd(&mut e, &json!({"cmd": "setFormShading", "on": false}));
    assert_eq!(r["error"], "protected", "{r}");
    assert!(grey(&e));
}

#[test]
fn typing_on_after_the_restriction_started_is_refused() {
    for start in [
        json!({"cmd": "restrictEditing", "password": ""}),
        json!({"cmd": "restrictEditing", "password": "", "comments": true}),
        json!({"cmd": "protectDocument", "edit": "readOnly", "password": ""}),
        json!({"cmd": "protectDocument", "edit": "comments", "password": ""}),
    ] {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        cmd(&mut e, &json!({"cmd": "insertText", "text": "word"}));
        cmd(&mut e, &start);
        let before = saved(&e);
        // One character at the caret would join the undo step of the word.
        let r = cmd(&mut e, &json!({"cmd": "insertText", "text": "x"}));
        assert!(r["error"].is_string(), "{start}: {r}");
        assert_eq!(saved(&e), before, "{start}");
    }
}

/// Four paragraphs of a style that updates itself (§17.7.4.2 autoRedefine), the first three open
/// for everyone: the marks of the region are in the first and the third.
fn self_updating() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    cmd(&mut e, &json!({"cmd": "insertText", "text": "open"}));
    for t in ["middle", "end", "closed"] {
        cmd(&mut e, &json!({"cmd": "splitParagraph"}));
        cmd(&mut e, &json!({"cmd": "insertText", "text": t}));
    }
    cmd(&mut e, &json!({"cmd": "selectAll"}));
    cmd(&mut e, &json!({"cmd": "applyStyle", "id": "Heading1"}));
    let d = cmd(&mut e, &json!({"cmd": "styleDetails", "id": "Heading1"}));
    let mut spec = d["styleMgr"]["spec"].clone();
    spec["autoUpdate"] = json!(true);
    let r = cmd(
        &mut e,
        &json!({"cmd": "styleModify", "id": "Heading1", "spec": spec}),
    );
    assert!(r.get("error").is_none(), "{r}");
    assert!(
        e.document()
            .unwrap()
            .style("Heading1")
            .unwrap()
            .auto_redefine
    );
    select(&mut e, (0, 0), (2, 3));
    cmd(&mut e, &json!({"cmd": "addEditableRegion"}));
    e
}

fn select(e: &mut Engine, a: (usize, usize), b: (usize, usize)) {
    cmd(
        e,
        &json!({"cmd": "setSelection", "selection":
            {"anchor": {"p": a.0, "o": a.1}, "focus": {"p": b.0, "o": b.1}}}),
    );
}

fn select_middle(e: &mut Engine) {
    select(e, (1, 0), (1, 6));
}

fn italic() -> Value {
    json!({"cmd": "formatText", "format": {"kind": "italic"}})
}

#[test]
fn formatting_a_region_leaves_the_styles_of_the_others_alone() {
    // Free: the style takes the format.
    let mut e = self_updating();
    select_middle(&mut e);
    cmd(&mut e, &italic());
    let style = |e: &Engine| e.document().unwrap().style("Heading1").unwrap().clone();
    assert_eq!(style(&e).rpr.italic, Some(true));

    let mut e = self_updating();
    let r = cmd(&mut e, &json!({"cmd": "restrictEditing", "password": ""}));
    assert_eq!(r["security"]["protection"]["enforced"], true, "{r}");
    let was = saved(&e).styles;
    for c in [
        italic(),
        json!({"cmd": "formatParagraph", "format": {"kind": "align", "align": "Center"}}),
    ] {
        select_middle(&mut e);
        let r = cmd(&mut e, &c);
        // The region itself is formatted.
        assert!(r.get("error").is_none(), "{c}: {r}");
        assert!(saved(&e).styles == was, "{c} changed the styles");
    }
    let doc = saved(&e);
    let p = |i| bo_model::index::para_by_id(&doc, i).unwrap();
    assert_eq!(p(1).props.align, Some(bo_model::Alignment::Center));
    assert!(p(1).runs.iter().any(|r| r.props.italic == Some(true)));
    assert_eq!(p(3).props.align, None);
}

#[test]
fn a_region_takes_new_styles_but_changes_none() {
    let mut e = self_updating();
    cmd(&mut e, &json!({"cmd": "restrictEditing", "password": ""}));
    select_middle(&mut e);
    // A built-in style the document does not have yet.
    assert!(e.document().unwrap().style("Heading3").is_none());
    let r = cmd(&mut e, &json!({"cmd": "applyStyle", "id": "Heading3"}));
    assert!(r.get("error").is_none(), "{r}");
    assert!(e.document().unwrap().style("Heading3").is_some());
    // A list linked to the style of the protected paragraphs would number them all.
    let before = saved(&e);
    let r = cmd(
        &mut e,
        &json!({"cmd": "defineList", "apply": true, "levels": [{"format": "decimal", "text": "%1.", "style": "Heading1"}]}),
    );
    assert_eq!(r["error"], "document protected", "{r}");
    assert_eq!(saved(&e), before);
}
