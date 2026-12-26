//! Text edited apart from the main text — text boxes, headers, footers and notes — is tracked and
//! measured like it: ECMA-376 Part 1, §17.13.5 (revisions), §17.18.96 ST_Theme (theme fonts).
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_model::{Block, Document, RunContent};
use bo_opc::{Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT};
use serde_json::{json, Value};

fn run(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r["error"].is_null(), "{v}: {}", r["error"]);
    r
}

/// "Body " and a rectangle with the text "old", no text open.
fn with_box() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    run(&mut e, &json!({"cmd": "insertText", "text": "Body "}));
    run(
        &mut e,
        &json!({"cmd": "insertShape", "preset": "rect", "width": 144, "height": 72}),
    );
    select_box(&mut e);
    run(&mut e, &json!({"cmd": "insertText", "text": "old"}));
    run(&mut e, &json!({"cmd": "closeTextBox"}));
    e
}

fn select_box(e: &mut Engine) {
    let r = run(
        e,
        &json!({"cmd": "selectDrawing", "selection":
            {"anchor": {"p": 0, "o": 5}, "focus": {"p": 0, "o": 8}}}),
    );
    assert_eq!(r["drawing"]["at"], 5, "{r}");
}

/// The runs of the box: (inserted by, deleted by, text).
fn box_runs(doc: &Document) -> Vec<(Option<String>, Option<String>, String)> {
    let Block::Paragraph(p) = &doc.sections[0].blocks[0] else {
        panic!("paragraph")
    };
    let text = p
        .runs
        .iter()
        .flat_map(|r| &r.content)
        .find_map(|c| match c {
            RunContent::Image(i) => i.shape.as_ref()?.text.as_ref(),
            _ => None,
        })
        .unwrap();
    let Block::Paragraph(p) = &text[0] else {
        panic!("paragraph")
    };
    let who = |m: &Option<bo_model::RevMark>| m.as_ref().map(|m| m.info.author.clone());
    p.runs
        .iter()
        .map(|r| (who(&r.props.ins), who(&r.props.del), r.plain_text()))
        .collect()
}

fn saved(e: &Engine) -> Document {
    bo_docx::read_docx(&e.save_docx().unwrap()).unwrap()
}

/// Typing over the text of a selected shape while changes are tracked.
fn tracked_box() -> Engine {
    let mut e = with_box();
    run(&mut e, &json!({"cmd": "setAuthor", "name": "An"}));
    run(&mut e, &json!({"cmd": "setTrackChanges", "on": true}));
    // A revision of the main text: ids are unique in the document (§17.13.5).
    run(
        &mut e,
        &json!({"cmd": "setSelection", "selection":
            {"anchor": {"p": 0, "o": 0}, "focus": {"p": 0, "o": 0}}}),
    );
    run(&mut e, &json!({"cmd": "insertText", "text": "A"}));
    let r = run(
        &mut e,
        &json!({"cmd": "selectDrawing", "selection":
            {"anchor": {"p": 0, "o": 6}, "focus": {"p": 0, "o": 9}}}),
    );
    assert_eq!(r["drawing"]["at"], 6, "{r}");
    run(&mut e, &json!({"cmd": "insertText", "text": "new"}));
    run(&mut e, &json!({"cmd": "closeTextBox"}));
    e
}

#[test]
fn typing_in_a_text_box_is_tracked() {
    let mut e = tracked_box();
    let an = || Some("An".to_owned());
    let mut want = vec![
        (an(), None, "new".to_owned()),
        (None, an(), "old".to_owned()),
    ];
    let mut got = box_runs(&saved(&e));
    got.sort();
    want.sort();
    assert_eq!(got, want);
    // Listed where the shape is, each with an id of its own.
    let r = run(&mut e, &json!({"cmd": "review"}));
    let list = r["review"]["revisions"].as_array().unwrap().clone();
    assert_eq!(list.len(), 3, "{list:?}");
    let ids: std::collections::BTreeSet<_> =
        list.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert_eq!(ids.len(), 3, "{list:?}");
    let inner = list.iter().find(|r| r["text"] == "new").unwrap();
    assert_eq!(inner["start"], json!({"p": 0, "o": 6}));
    assert_eq!(inner["end"], json!({"p": 0, "o": 9}));
}

#[test]
fn changes_in_a_text_box_are_accepted_and_rejected() {
    for (cmd, want) in [("acceptAllRevisions", "new"), ("rejectAllRevisions", "old")] {
        let mut e = tracked_box();
        run(&mut e, &json!({"cmd": cmd}));
        assert_eq!(
            box_runs(&saved(&e)),
            [(None, None, want.to_owned())],
            "{cmd}"
        );
        let r = run(&mut e, &json!({"cmd": "undo"}));
        assert_eq!(r["review"]["revisions"].as_array().unwrap().len(), 3);
    }
    // One of them.
    let mut e = tracked_box();
    let r = run(&mut e, &json!({"cmd": "review"}));
    let list = r["review"]["revisions"].as_array().unwrap().clone();
    let id = &list.iter().find(|r| r["text"] == "old").unwrap()["id"];
    run(&mut e, &json!({"cmd": "acceptRevision", "id": id}));
    assert_eq!(
        box_runs(&saved(&e)),
        [(Some("An".to_owned()), None, "new".to_owned())]
    );
}

/// Turned on while the text is open, and locked by the document (§17.15.1.29).
#[test]
fn a_document_that_tracks_every_change_tracks_text_boxes() {
    let mut e = with_box();
    run(
        &mut e,
        &json!({"cmd": "protectDocument", "edit": "trackedChanges", "password": ""}),
    );
    select_box(&mut e);
    run(&mut e, &json!({"cmd": "insertText", "text": "new"}));
    run(&mut e, &json!({"cmd": "closeTextBox"}));
    let runs = box_runs(&saved(&e));
    assert!(
        runs.iter().any(|r| r.0.is_some() && r.2 == "new"),
        "{runs:?}"
    );
    assert!(
        runs.iter().any(|r| r.1.is_some() && r.2 == "old"),
        "{runs:?}"
    );
}

/// A document in the font `fonts` says, with the header "Wide illicit text" and a footnote; the
/// minor font of its theme is Cambria.
fn in_font(fonts: &str) -> Engine {
    const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    const T: &str = "application/vnd.openxmlformats-officedocument";
    let ns = format!(r#"xmlns:w="{W}" xmlns:r="{R}""#);
    let mut p = Package::new();
    let mut add = |name: &str, kind: &str, xml: String| {
        p.add_part(name, &format!("{T}.{kind}+xml"), xml.into_bytes())
            .unwrap();
    };
    add(
        "/word/document.xml",
        "wordprocessingml.document.main",
        format!(
            r#"<w:document {ns}><w:body><w:p><w:r><w:t>Body</w:t></w:r><w:r><w:footnoteReference w:id="2"/></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId3"/></w:sectPr></w:body></w:document>"#
        ),
    );
    add(
        "/word/styles.xml",
        "wordprocessingml.styles",
        format!(
            r#"<w:styles {ns}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts {fonts}/><w:sz w:val="40"/></w:rPr></w:rPrDefault></w:docDefaults></w:styles>"#
        ),
    );
    add(
        "/word/header1.xml",
        "wordprocessingml.header",
        format!(r#"<w:hdr {ns}><w:p><w:r><w:t>Wide illicit text</w:t></w:r></w:p></w:hdr>"#),
    );
    add(
        "/word/footnotes.xml",
        "wordprocessingml.footnotes",
        format!(
            r#"<w:footnotes {ns}><w:footnote w:id="2"><w:p><w:r><w:t>Wide illicit note</w:t></w:r></w:p></w:footnote></w:footnotes>"#
        ),
    );
    add(
        "/word/theme/theme1.xml",
        "theme",
        r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:clrScheme name="c"/><a:fontScheme name="f"><a:majorFont><a:latin typeface="Cambria"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont><a:minorFont><a:latin typeface="Cambria"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont></a:fontScheme><a:fmtScheme name="s"/></a:themeElements></a:theme>"#.to_owned(),
    );
    let rel = |id: &str, kind: &str, target: &str| Relationship {
        id: id.into(),
        rel_type: kind.into(),
        target: target.into(),
        mode: TargetMode::Internal,
    };
    p.set_relationships(
        "/",
        &[rel("rId1", REL_OFFICE_DOCUMENT, "/word/document.xml")],
    );
    p.set_relationships(
        "/word/document.xml",
        &[
            rel("rId1", &format!("{R}/styles"), "styles.xml"),
            rel("rId2", &format!("{R}/theme"), "theme/theme1.xml"),
            rel("rId3", &format!("{R}/header"), "header1.xml"),
            rel("rId4", &format!("{R}/footnotes"), "footnotes.xml"),
        ],
    );
    let mut e = Engine::with_bundled_fonts();
    e.open(&p.write().unwrap(), "a.docx").unwrap();
    e
}

#[test]
fn the_caret_of_headers_and_notes_is_in_the_theme_font() {
    let named = |f: &str| format!(r#"w:ascii="{f}" w:hAnsi="{f}""#);
    let theme = r#"w:asciiTheme="minorHAnsi" w:hAnsiTheme="minorHAnsi""#;
    for open in [
        json!({"cmd": "editHeaderFooter", "page": 0, "header": true}),
        json!({"cmd": "editNote", "endnote": false, "id": 2}),
    ] {
        let at = |fonts: &str| {
            let mut e = in_font(fonts);
            run(&mut e, &open);
            let r = run(&mut e, &json!({"cmd": "move", "motion": "docEnd"}));
            let caret = &r["caret"];
            (
                [&caret["x"], &caret["y"], &caret["h"]].map(|v| v.as_f64()),
                r["format"]["font"].clone(),
            )
        };
        let (want, shown) = at(&named("Cambria"));
        assert!(want.iter().all(Option::is_some), "{want:?}");
        assert_ne!(at(&named("Arial")).0, want);
        assert_eq!(at(theme), (want, shown), "{open}");
    }
}
