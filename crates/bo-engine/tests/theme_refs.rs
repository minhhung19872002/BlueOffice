//! Colours chosen from the theme (ECMA-376 Part 1, §17.18.97 `ST_ThemeColor`): text (§17.3.2.6),
//! underline (§17.3.2.40), shading (§17.3.5), borders (§17.3.4) and the page (§17.2.1) keep the
//! reference in the file and follow a change of theme, in one undo step.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::Value;

fn cmd(e: &mut Engine, json: &str) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(json).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{json}: {:?}", r.get("error"));
    r
}

fn part(bytes: &[u8], name: &str) -> String {
    let p = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
    p.part(name)
        .map(|p| String::from_utf8(p.data.clone()).unwrap())
        .unwrap_or_default()
}

/// A paragraph with every kind of themed colour, a table and a page colour.
fn themed() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    for c in [
        r#"{"cmd":"insertText","text":"Màu chủ đề"}"#,
        r#"{"cmd":"selectAll"}"#,
        r#"{"cmd":"formatText","format":{"kind":"color","hex":"1F6FB2@accent1"}}"#,
        r#"{"cmd":"formatText","format":{"kind":"advanced","patch":{"underline":"single","underlineColor":"2BA3A0@accent2","shading":"FCECD8@accent3+33"}}}"#,
        r#"{"cmd":"formatParagraph","format":{"kind":"shading","hex":"F2F2F2@background1-F2"}}"#,
        r#"{"cmd":"formatParagraph","format":{"kind":"setBorders","bottom":{"style":"single","size":8,"color":"1F6FB2@accent1"}}}"#,
        r#"{"cmd":"setPageColor","color":"D0E3F4@accent1+33"}"#,
    ] {
        cmd(&mut e, c);
    }
    e
}

#[test]
fn themed_colours_are_references_in_the_file() {
    let e = themed();
    let bytes = e.save_docx().unwrap();
    let xml = part(&bytes, "/word/document.xml");
    for want in [
        r#"<w:color w:val="1F6FB2" w:themeColor="accent1"/>"#,
        r#"<w:u w:val="single" w:color="2BA3A0" w:themeColor="accent2"/>"#,
        r#"w:themeFill="accent3" w:themeFillTint="33"/>"#,
        r#"w:fill="F2F2F2" w:themeFill="background1" w:themeFillShade="F2"/>"#,
        r#"w:color="1F6FB2" w:themeColor="accent1"/>"#,
        r#"<w:background w:color="D0E3F4" w:themeColor="accent1" w:themeTint="33"/>"#,
    ] {
        assert!(xml.contains(want), "{want}\n{xml}");
    }
    // A document without a theme takes the one its colours were chosen from.
    assert!(part(&bytes, "/word/theme/theme1.xml").contains("1F6FB2"));

    let mut f = Engine::with_bundled_fonts();
    f.open(&bytes, "a.docx").unwrap();
    assert_eq!(part(&f.save_docx().unwrap(), "/word/document.xml"), xml);
    let r = cmd(&mut f, r#"{"cmd":"selectAll"}"#);
    let s = &r["format"];
    assert_eq!(s["colorTheme"], "accent1", "{s}");
    assert_eq!(s["shadingTheme"], "background1-F2");
    let d = cmd(&mut f, r#"{"cmd":"design"}"#);
    assert_eq!(d["design"]["pageColorTheme"], "accent1+33");
    assert_eq!(d["design"]["themeColors"][4][1], "1F6FB2");
}

#[test]
fn a_theme_change_recolours_and_is_undone_in_one_step() {
    let mut e = themed();
    let before = part(&e.save_docx().unwrap(), "/word/document.xml");
    cmd(&mut e, r#"{"cmd":"applyTheme","id":"bamboo"}"#);
    let after = part(&e.save_docx().unwrap(), "/word/document.xml");
    for want in [
        r#"<w:color w:val="3C7D3A" w:themeColor="accent1"/>"#,
        r#"w:color="8DB03F" w:themeColor="accent2""#,
        r#"w:color="3C7D3A" w:themeColor="accent1"/>"#,
        r#"w:fill="F2F2F2""#,
    ] {
        assert!(after.contains(want), "{want}\n{after}");
    }
    assert!(!after.contains("1F6FB2"));
    cmd(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(part(&e.save_docx().unwrap(), "/word/document.xml"), before);
    cmd(&mut e, r#"{"cmd":"redo"}"#);
    assert_eq!(part(&e.save_docx().unwrap(), "/word/document.xml"), after);
}

/// Other programs round tints another way than we do: undoing a change of theme brings back
/// the colours of the file, and the steps before it can still be undone.
#[test]
fn undo_brings_back_colours_rounded_another_way() {
    let mut e = themed();
    let ours = part(&e.save_docx().unwrap(), "/word/document.xml");
    cmd(
        &mut e,
        r#"{"cmd":"formatParagraph","format":{"kind":"shading","hex":"F1F2F3@background1-F2"}}"#,
    );
    let theirs = part(&e.save_docx().unwrap(), "/word/document.xml");
    assert!(theirs.contains(r#"w:fill="F1F2F3" w:themeFill="background1""#));
    cmd(&mut e, r#"{"cmd":"applyTheme","id":"bamboo"}"#);
    assert!(!part(&e.save_docx().unwrap(), "/word/document.xml").contains("F1F2F3"));
    cmd(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(part(&e.save_docx().unwrap(), "/word/document.xml"), theirs);
    cmd(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(part(&e.save_docx().unwrap(), "/word/document.xml"), ours);
}

#[test]
fn a_plain_colour_replaces_the_reference() {
    let mut e = themed();
    for c in [
        r#"{"cmd":"formatText","format":{"kind":"color","hex":"C00000"}}"#,
        r#"{"cmd":"formatParagraph","format":{"kind":"shading","hex":"FFFF00"}}"#,
        r#"{"cmd":"setPageColor","color":null}"#,
    ] {
        cmd(&mut e, c);
    }
    let xml = part(&e.save_docx().unwrap(), "/word/document.xml");
    assert!(xml.contains(r#"<w:color w:val="C00000"/>"#), "{xml}");
    assert!(xml.contains(r#"w:fill="FFFF00"/>"#), "{xml}");
    assert!(!xml.contains("<w:background"));
}
