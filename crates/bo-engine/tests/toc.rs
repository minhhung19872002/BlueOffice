//! References › Table of Contents (ECMA-376 Part 1, §17.16.5.68 TOC): the choices of the dialog, a
//! table of the gallery in its content control, page numbers alone, marked entries (§17.16.5.66 TC),
//! each in one undo step and kept by the file.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::Value;

fn cmd(e: &mut Engine, json: &str) -> Value {
    serde_json::from_str(&e.command_json(json).unwrap()).unwrap()
}

fn ok(e: &mut Engine, json: &str) -> Value {
    let r = cmd(e, json);
    assert!(r.get("error").is_none(), "{json}: {:?}", r.get("error"));
    r
}

fn lines(e: &Engine) -> Vec<String> {
    let text = e.document().unwrap().plain_text();
    text.lines().map(str::to_owned).collect()
}

fn caret(e: &mut Engine, para: usize) {
    ok(
        e,
        &format!(
            r#"{{"cmd":"setSelection","selection":{{"anchor":{{"p":{para},"o":0}},"focus":{{"p":{para},"o":0}}}}}}"#
        ),
    );
}

/// An empty line, a chapter, its section, a paragraph, and a chapter on the next page.
fn chapters() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    for c in [
        r#"{"cmd":"insertText","text":"\nOne\nPart\nBody\nTwo"}"#,
        r#"{"cmd":"setSelection","selection":{"anchor":{"p":4,"o":0},"focus":{"p":4,"o":0}}}"#,
        r#"{"cmd":"insertPageBreak"}"#,
    ] {
        ok(&mut e, c);
    }
    let two = lines(&e).iter().position(|l| l.contains("Two")).unwrap();
    for (para, id) in [(1, "Heading1"), (2, "Heading2"), (two, "Heading1")] {
        caret(&mut e, para);
        ok(&mut e, &format!(r#"{{"cmd":"applyStyle","id":"{id}"}}"#));
    }
    caret(&mut e, 0);
    e
}

fn reopen(e: &Engine) -> (Engine, String) {
    let bytes = e.save_docx().unwrap();
    let p = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let xml = String::from_utf8(p.part("/word/document.xml").unwrap().data.clone()).unwrap();
    let mut f = Engine::with_bundled_fonts();
    f.open(&bytes, "a.docx").unwrap();
    (f, xml)
}

#[test]
fn a_gallery_table_is_a_control_that_is_replaced_and_removed_whole() {
    let mut e = chapters();
    let before = lines(&e);
    ok(
        &mut e,
        r#"{"cmd":"insertToc","title":"Contents","control":true,"replace":true,"spec":{"format":"ruled"}}"#,
    );
    assert_eq!(
        lines(&e)[..4],
        ["Contents", "One\t1", "Part\t1", "Two\t2"].map(String::from)
    );
    // The frame around the caret knows the table, and its title takes no number.
    caret(&mut e, 1);
    let r = ok(&mut e, r#"{"cmd":"state"}"#);
    assert_eq!(
        r["control"]["gallery"], "Table of Contents",
        "{}",
        r["control"]
    );
    let doc = e.document().unwrap();
    let title = doc.styles.styles.iter().find(|s| s.id == "TOCHeading");
    assert_eq!(title.unwrap().ppr.num.map(|n| n.num_id), Some(0));
    // The title is not an entry of the table when it is updated.
    ok(&mut e, r#"{"cmd":"updateToc"}"#);
    assert_eq!(lines(&e)[1], "One\t1");
    let (mut f, xml) = reopen(&e);
    assert!(xml.contains(r#"<w:docPartGallery w:val="Table of Contents"/>"#));
    assert!(xml.contains(r#"TOC \o "1-3" \h \z \u"#), "{xml}");
    // Another design takes its place, also in the file opened again.
    ok(
        &mut f,
        r#"{"cmd":"insertToc","title":"Index of chapters","control":true,"replace":true,"spec":{"levels":1}}"#,
    );
    assert_eq!(
        lines(&f)[..3],
        ["Index of chapters", "One\t1", "Two\t2"].map(String::from)
    );
    assert_eq!(lines(&f)[3..], before[..]);
    ok(&mut f, r#"{"cmd":"removeToc"}"#);
    assert_eq!(lines(&f), before);
    ok(&mut f, r#"{"cmd":"undo"}"#);
    ok(&mut f, r#"{"cmd":"undo"}"#);
    assert_eq!(lines(&f)[0], "Contents");
    // One step back from the first table.
    ok(&mut e, r#"{"cmd":"undo"}"#);
    ok(&mut e, r#"{"cmd":"undo"}"#);
    let left = lines(&e);
    assert!(left == before || left[0] == "Contents", "{left:?}");
}

#[test]
fn the_choices_of_the_dialog_are_kept_by_the_file() {
    let mut e = chapters();
    ok(
        &mut e,
        r#"{"cmd":"insertToc","spec":{"levels":2,"leader":"hyphen","links":false,"outline":false,"styles":[{"style":"Normal","level":3}]}}"#,
    );
    let l = lines(&e);
    assert!(l.contains(&"Body\t1".to_owned()), "{l:?}");
    let (mut f, _) = reopen(&e);
    let toc = ok(&mut f, r#"{"cmd":"tocState"}"#)["toc"].clone();
    assert_eq!(toc["exists"], true);
    assert_eq!(toc["spec"]["levels"], 2);
    assert_eq!(toc["spec"]["leader"], "hyphen");
    assert_eq!(toc["spec"]["links"], false);
    assert_eq!(toc["spec"]["styles"][0]["style"], "Normal");
    assert!(toc["styles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s["name"] == "heading 1" && s["level"] == 1));
    // Without numbers, and with numbers after a space.
    for (spec, want) in [
        (r#""pageNumbers":false"#, "One"),
        (r#""rightAlign":false"#, "One 1"),
    ] {
        ok(
            &mut f,
            &format!(r#"{{"cmd":"insertToc","replace":true,"spec":{{{spec}}}}}"#),
        );
        assert_eq!(lines(&f)[0], want);
    }
}

#[test]
fn page_numbers_alone_leave_the_typed_text() {
    let mut e = chapters();
    ok(&mut e, r#"{"cmd":"insertToc"}"#);
    // A word typed into the table, and a page more before chapter two.
    ok(
        &mut e,
        r#"{"cmd":"setSelection","selection":{"anchor":{"p":2,"o":0},"focus":{"p":2,"o":0}}}"#,
    );
    ok(&mut e, r#"{"cmd":"insertText","text":"My "}"#);
    let body = lines(&e).iter().position(|l| l == "Body").unwrap();
    caret(&mut e, body);
    ok(&mut e, r#"{"cmd":"insertPageBreak"}"#);
    ok(&mut e, r#"{"cmd":"updateToc","pages":true}"#);
    assert_eq!(lines(&e)[2], "My Two\t3");
    ok(&mut e, r#"{"cmd":"updateToc"}"#);
    assert_eq!(lines(&e)[2], "Two\t3");
    ok(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(lines(&e)[2], "My Two\t3");
    ok(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(lines(&e)[2], "My Two\t2");
    let mut none = chapters();
    assert_eq!(
        cmd(&mut none, r#"{"cmd":"updateToc"}"#)["error"],
        "unsupported: noToc"
    );
}

#[test]
fn marked_entries_and_a_table_typed_by_hand() {
    let mut e = chapters();
    let body = lines(&e).iter().position(|l| l == "Body").unwrap();
    caret(&mut e, body);
    ok(
        &mut e,
        r#"{"cmd":"markTocEntry","text":"A \"quoted\" note \\","level":2}"#,
    );
    caret(&mut e, 0);
    ok(&mut e, r#"{"cmd":"insertToc","spec":{"entries":true}}"#);
    assert_eq!(
        lines(&e)[..4],
        ["One\t1", "Part\t1", "A \"quoted\" note \\\t1", "Two\t2"].map(String::from)
    );
    ok(
        &mut e,
        r#"{"cmd":"insertToc","replace":true,"control":true,"title":"Contents","manual":["Chapter\t1","Section\t2"]}"#,
    );
    assert_eq!(
        lines(&e)[..3],
        ["Contents", "Chapter\t1", "Section\t2"].map(String::from)
    );
}

/// A table of figures of a style, or of the entries marked for it.
#[test]
fn figures_by_a_style_or_marked_entries() {
    let mut e = chapters();
    let body = lines(&e).iter().position(|l| l == "Body").unwrap();
    caret(&mut e, body);
    ok(
        &mut e,
        r#"{"cmd":"markTocEntry","text":"A picture","level":1,"table":"F"}"#,
    );
    caret(&mut e, 0);
    ok(
        &mut e,
        r#"{"cmd":"insertReferenceTable","instr":"TOC \\h \\z \\f F \\c"}"#,
    );
    let made = lines(&e);
    assert_eq!(made[0], "A picture\t1");
    // The table of contents is without it, and does not take the table of figures for one.
    let r = ok(&mut e, r#"{"cmd":"tocState"}"#);
    assert_eq!(r["toc"]["exists"], false);
    let empty = lines(&e).iter().position(String::is_empty).unwrap();
    caret(&mut e, empty);
    ok(
        &mut e,
        r#"{"cmd":"insertReferenceTable","instr":"TOC \\h \\z \\t \"heading 2,1\" \\c"}"#,
    );
    assert!(lines(&e).contains(&"Part\t1".to_owned()));
}
