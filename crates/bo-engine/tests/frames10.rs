//! Floating paragraph frames edited over the JSON bridge (ECMA-376 Part 1, §17.3.1.11
//! framePr, Format Frame): the edited position, size, anchors, distances and wrapping
//! are laid out, written back to `w:framePr` (keeping the source attributes the model
//! does not hold) and read again; an untouched frame keeps its source XML verbatim.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_layout::{LayoutDocument, LineSource};
use bo_model::{
    Block, Document, FloatingFrame, PageSetup, ParaProps, Paragraph, Raw, Run, RunProps, Section,
    Twips,
};
use bo_opc::{Limits, Package};
use serde_json::Value;

/// The source element, attributes in an order the writer would not produce.
const SOURCE_FRAME: &str = r#"<w:framePr w:wrap="around" w:w="1440" w:h="1440" w:hRule="exact" w:x="2880" w:hAnchor="page" w:vAnchor="text" w:hSpace="200" w:anchorLock="1"/>"#;

fn cmd(e: &mut Engine, json: &str) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(json).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{json}: {:?}", r.get("error"));
    r
}

fn source_frame() -> FloatingFrame {
    FloatingFrame {
        width: Some(Twips(1440)),
        height: Some(Twips(1440)),
        height_rule: Some("exact".into()),
        x: Some(Twips(2880)),
        h_anchor: Some("page".into()),
        v_anchor: Some("text".into()),
        h_space: Some(Twips(200)),
        wrap: Some("around".into()),
        ..FloatingFrame::default()
    }
}

/// A framed paragraph read from a file (its `framePr` kept in `unknown` as the reader
/// does) and a long paragraph that runs beside it.
fn engine() -> Engine {
    let mut framed = Paragraph::new(
        ParaProps {
            floating_frame: Some(Box::new(source_frame())),
            unknown: vec![Raw::new(SOURCE_FRAME, 0)],
            ..ParaProps::default()
        },
        vec![Run::text("FrameMarker", RunProps::default())],
    );
    framed.src = None;
    let body = Paragraph::new(
        ParaProps::default(),
        vec![Run::text("Body text ".repeat(40), RunProps::default())],
    );
    // US Letter with 1 inch margins: the text area starts at x = 72.
    let page = PageSetup {
        width: Twips(12_240),
        height: Twips(15_840),
        margin_top: Twips(1440),
        margin_bottom: Twips(1440),
        margin_left: Twips(1440),
        margin_right: Twips(1440),
        header: Twips(720),
        footer: Twips(720),
    };
    let doc = Document {
        sections: vec![Section {
            page,
            ..Section::new(vec![Block::Paragraph(framed), Block::Paragraph(body)])
        }],
        ..Document::default()
    };
    let bytes = bo_docx::write_docx(&doc).unwrap();
    assert!(document_xml(&bytes).contains(SOURCE_FRAME));
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "frame.docx").unwrap();
    e
}

fn document_xml(bytes: &[u8]) -> String {
    let pkg = Package::read(bytes, &Limits::default()).unwrap();
    String::from_utf8(pkg.part("/word/document.xml").unwrap().data.clone()).unwrap()
}

fn reopen(bytes: &[u8]) -> Engine {
    let mut f = Engine::with_bundled_fonts();
    f.open(bytes, "x.docx").unwrap();
    f
}

fn first_frame(e: &Engine) -> Option<FloatingFrame> {
    match &e.document().unwrap().sections[0].blocks[0] {
        Block::Paragraph(p) => p.props.floating_frame.as_deref().cloned(),
        _ => None,
    }
}

/// Left edge of the first line of body paragraph `para` on page 1.
fn line_x(l: &LayoutDocument, para: u32) -> f32 {
    l.pages[0]
        .lines
        .iter()
        .find(|line| line.source == LineSource::Body(para))
        .and_then(|line| line.fragments.first())
        .map(|f| f.x)
        .unwrap()
}

#[test]
fn edited_frame_is_laid_out_written_back_and_read_again() {
    let mut e = engine();
    assert!((line_x(e.layout().unwrap(), 0) - 144.0).abs() < 0.1);
    cmd(
        &mut e,
        r#"{"cmd":"formatParagraph","format":{"kind":"frame","frame":{"width":2160,"height":1440,"heightRule":"exact","x":4320,"y":360,"hAnchor":"page","vAnchor":"text","hSpace":360,"vSpace":120,"wrap":"notBeside"}}}"#,
    );
    let laid = e.layout().unwrap();
    assert!((line_x(laid, 0) - 216.0).abs() < 0.1);
    let edited = first_frame(&e).unwrap();
    assert_eq!(edited.x, Some(Twips(4320)));
    assert_eq!(edited.wrap.as_deref(), Some("notBeside"));

    let bytes = e.save_docx().unwrap();
    // The saved file, for opening in the reference word processor (round 10 report).
    if let Ok(path) = std::env::var("BO_FRAMES10_OUT") {
        std::fs::write(path, &bytes).unwrap();
    }
    let xml = document_xml(&bytes);
    assert!(!xml.contains(SOURCE_FRAME));
    assert!(
        xml.contains(r#"<w:framePr w:w="2160" w:h="1440" w:hRule="exact" w:x="4320" w:y="360" w:hAnchor="page" w:vAnchor="text" w:hSpace="360" w:vSpace="120" w:wrap="notBeside" w:anchorLock="1"/>"#),
        "{xml}"
    );
    assert_eq!(xml.matches("<w:framePr").count(), 1);
    let back = reopen(&bytes);
    assert_eq!(first_frame(&back), Some(edited));
    let relaid = back.layout().unwrap();
    assert!((line_x(relaid, 0) - 216.0).abs() < 0.1);
    // notBeside: the following text starts below the frame, at the margin.
    assert!((line_x(relaid, 1) - 72.0).abs() < 0.1);

    // One undo step brings the source frame back.
    cmd(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(first_frame(&e), Some(source_frame()));
    assert!(document_xml(&e.save_docx().unwrap()).contains(SOURCE_FRAME));
}

#[test]
fn removed_frame_is_not_written() {
    let mut e = engine();
    cmd(
        &mut e,
        r#"{"cmd":"formatParagraph","format":{"kind":"frame","frame":null}}"#,
    );
    assert_eq!(first_frame(&e), None);
    let bytes = e.save_docx().unwrap();
    assert!(!document_xml(&bytes).contains("framePr"));
    let back = reopen(&bytes);
    assert_eq!(first_frame(&back), None);
    // The paragraph is in the flow again: the body follows it at the margin.
    let laid = back.layout().unwrap();
    assert!((line_x(laid, 0) - 72.0).abs() < 0.1);
    assert!((line_x(laid, 1) - 72.0).abs() < 0.1);
}

#[test]
fn untouched_frame_keeps_its_source_xml_when_its_text_changes() {
    let mut e = engine();
    cmd(&mut e, r#"{"cmd":"insertText","text":"New "}"#);
    let bytes = e.save_docx().unwrap();
    let xml = document_xml(&bytes);
    assert!(xml.contains(SOURCE_FRAME), "{xml}");
    assert!(xml.contains("New FrameMarker"));
    assert_eq!(first_frame(&reopen(&bytes)), Some(source_frame()));
}

#[test]
fn new_frame_is_written_without_source_xml() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    cmd(&mut e, r#"{"cmd":"insertText","text":"Framed"}"#);
    cmd(
        &mut e,
        r#"{"cmd":"formatParagraph","format":{"kind":"frame","frame":{"width":1440,"xAlign":"center","hAnchor":"margin","vAnchor":"text","wrap":"around"}}}"#,
    );
    let xml = document_xml(&e.save_docx().unwrap());
    assert!(
        xml.contains(r#"<w:framePr w:w="1440" w:xAlign="center" w:hAnchor="margin" w:vAnchor="text" w:wrap="around"/>"#),
        "{xml}"
    );
}
