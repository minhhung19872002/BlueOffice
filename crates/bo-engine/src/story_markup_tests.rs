//! Bars and balloons of changes in headers, footers and notes.

use crate::edit::{Command, EditResult};
use crate::Engine;
use bo_layout::{MarkKind, PageMarkup};

fn run(e: &mut Engine, json: &str) -> EditResult {
    e.command(serde_json::from_str::<Command>(json).expect("json"))
        .expect("command")
}

fn markup(e: &Engine, page: usize) -> PageMarkup {
    e.page_markup(page).cloned().unwrap_or_default()
}

/// Two pages, tracked "new" typed into the header or footer.
fn with_story(header: bool) -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").expect("new");
    run(&mut e, r#"{"cmd":"insertText","text":"one"}"#);
    run(&mut e, r#"{"cmd":"insertPageBreak"}"#);
    run(&mut e, r#"{"cmd":"insertText","text":"two"}"#);
    run(&mut e, r#"{"cmd":"setTrackChanges","on":true}"#);
    run(
        &mut e,
        &format!(r#"{{"cmd":"editHeaderFooter","page":0,"header":{header}}}"#),
    );
    run(&mut e, r#"{"cmd":"insertText","text":"new"}"#);
    e
}

#[test]
fn a_change_in_a_header_has_its_bar_on_every_page_showing_it() {
    let mut e = with_story(true);
    run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
    assert_eq!(e.layout().expect("layout").pages.len(), 2);
    for page in 0..2 {
        let m = markup(&e, page);
        assert_eq!(m.bars.len(), 1, "page {page}");
        // In the header: above the top margin (§17.6.11 pgMar).
        let top = e.document().expect("doc").sections[0]
            .page
            .margin_top
            .to_pt();
        assert!(m.bars[0].top < top && m.bars[0].bottom > m.bars[0].top);
    }
    // Clean view: none; accepted: none.
    run(&mut e, r#"{"cmd":"setMarkup","mode":"none"}"#);
    assert!(e.page_markup(0).is_none());
    run(&mut e, r#"{"cmd":"setMarkup","mode":"all"}"#);
    run(&mut e, r#"{"cmd":"acceptAllRevisions"}"#);
    assert!(e.page_markup(0).is_none());
}

#[test]
fn a_formatting_change_in_a_footer_has_a_balloon_at_its_text() {
    let mut e = with_story(false);
    run(&mut e, r#"{"cmd":"setTrackChanges","on":false}"#);
    run(&mut e, r#"{"cmd":"acceptAllRevisions"}"#);
    run(&mut e, r#"{"cmd":"setTrackChanges","on":true}"#);
    run(
        &mut e,
        r#"{"cmd":"editHeaderFooter","page":1,"header":false}"#,
    );
    run(&mut e, r#"{"cmd":"selectAll"}"#);
    run(&mut e, r#"{"cmd":"formatText","format":{"kind":"bold"}}"#);
    run(&mut e, r#"{"cmd":"closeHeaderFooter"}"#);
    for page in 0..2 {
        let m = markup(&e, page);
        let b: Vec<_> = m.balloons.iter().collect();
        assert_eq!(b.len(), 1, "page {page}");
        assert_eq!(b[0].kind, MarkKind::Format);
        assert_eq!(b[0].text, "Formatted: Font: Bold");
        let p = &e.layout().expect("layout").pages[page];
        let s = e.document().expect("doc").sections[0].page;
        assert!(b[0].anchor_y > p.height - s.margin_bottom.to_pt());
        assert!(b[0].anchor_y < p.height && b[0].x >= p.width);
        assert!(m.width > 0.0);
    }
}

#[test]
fn a_change_in_a_footnote_is_marked_at_the_note() {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").expect("new");
    run(&mut e, r#"{"cmd":"insertText","text":"one"}"#);
    run(
        &mut e,
        r#"{"cmd":"insertNote","endnote":false,"text":"note"}"#,
    );
    let id = *e
        .document()
        .expect("doc")
        .footnotes
        .keys()
        .next()
        .expect("note");
    run(&mut e, r#"{"cmd":"setMarkup","deletionBalloons":true}"#);
    run(&mut e, r#"{"cmd":"setTrackChanges","on":true}"#);
    run(
        &mut e,
        &format!(r#"{{"cmd":"editNote","endnote":false,"id":{id}}}"#),
    );
    run(&mut e, r#"{"cmd":"move","motion":"docEnd","extend":false}"#);
    run(&mut e, r#"{"cmd":"deleteWordBackward"}"#);
    let m = markup(&e, 0);
    assert_eq!((m.bars.len(), m.balloons.len()), (1, 1));
    assert_eq!(m.balloons[0].kind, MarkKind::Delete);
    assert_eq!(m.balloons[0].text, "note");
    let note = e.layout().expect("layout").pages[0]
        .lines
        .iter()
        .find(|l| matches!(l.source, bo_layout::LineSource::Note { .. }))
        .expect("note line")
        .clone();
    assert!((m.bars[0].top - note.top).abs() < 0.01);
    assert!((m.balloons[0].anchor_y - note.baseline - 2.0).abs() < 0.01);
    // A hidden reviewer's changes are not marked.
    let who = m.balloons[0].author.clone();
    run(
        &mut e,
        &format!(r#"{{"cmd":"setMarkup","hiddenReviewers":["{who}"]}}"#),
    );
    assert!(e.page_markup(0).is_none());
}
