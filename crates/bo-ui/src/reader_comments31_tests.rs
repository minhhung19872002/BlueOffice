//! The comment list: comments in one place, keys, scrolling, replies, exchange.
use super::Nowhere;
use crate::reader_tests::{pdf, Fixed};
use crate::reader_window::panels8::Hit;
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::{AnnotKind, NewAnnot, PdfDocument};

fn window(notes: usize) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 700.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    open(&mut w, notes);
    w.run_command("nav.comments", &Fixed);
    w.paint(&mut Nowhere);
    w
}

fn open(w: &mut ReaderWindow, notes: usize) {
    let mut doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    let old = doc.annotations();
    doc.delete_annotations(&old).expect("no comments");
    for i in 0..notes {
        // All in one place, as several people's marks on one word.
        doc.add_annotation(&NewAnnot {
            kind: AnnotKind::Note,
            page: 0,
            rects: vec![[100.0, 100.0, 120.0, 120.0]],
            color: [255, 214, 0],
            author: format!("P{i}"),
            contents: format!("note {i}"),
        })
        .expect("note");
    }
    w.open(doc, "test.pdf", None);
}

fn key(w: &mut ReaderWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
    w.paint(&mut Nowhere);
}

/// Ctrl+Enter sends the reply typed.
fn send(w: &mut ReaderWindow) {
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    w.handle(Input::Key(Key::Enter, ctrl), &Fixed);
    w.paint(&mut Nowhere);
}

fn card(w: &ReaderWindow, author: &str) -> [f32; 4] {
    let mut rows = w.panels8.rows.iter();
    rows.find_map(|(b, h)| match h {
        Hit::Card(a) if a.author == author => Some(*b),
        _ => None,
    })
    .expect("card")
}

fn click(w: &mut ReaderWindow, b: [f32; 4]) {
    let (x, y) = (b[0] + 40.0, b[1] + 6.0);
    let shift = false;
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
    w.paint(&mut Nowhere);
}

fn selected(w: &ReaderWindow) -> String {
    w.extra
        .selected
        .as_ref()
        .map(|a| a.author.clone())
        .unwrap_or_default()
}

#[test]
fn comments_in_one_place_are_told_apart() {
    let mut w = window(3);
    let b = card(&w, "P1");
    click(&mut w, b);
    assert_eq!(selected(&w), "P1");
    // The reply goes to the one selected, which stays selected.
    w.panels8.reply = Some("answer".into());
    send(&mut w);
    assert_eq!(selected(&w), "P1");
    let t = w.view().expect("view").doc().comment_threads();
    let replies: Vec<usize> = t.iter().map(|t| t.replies.len()).collect();
    assert_eq!(replies, [0, 1, 0]);
    // Its last reply can be taken back.
    assert!(w
        .comment_menu8()
        .iter()
        .any(|i| i.label == "Delete Last Reply"));
    w.run_command("comment.deleteReply31", &Fixed);
    assert_eq!(selected(&w), "P1");
    assert_eq!(w.view().expect("view").doc().annotations().len(), 3);
}

#[test]
fn arrows_walk_the_list_and_keep_the_card_in_sight() {
    let mut w = window(30);
    let b = card(&w, "P0");
    click(&mut w, b);
    let (top, bottom) = (w.panel_rect[1], w.panel_rect[1] + w.panel_rect[3]);
    for i in 1..30 {
        key(&mut w, Key::Down);
        assert_eq!(selected(&w), format!("P{i}"));
        let b = card(&w, &format!("P{i}"));
        assert!(
            b[1] >= top + 100.0 && b[1] + b[3] <= bottom + 1.0,
            "{i}: {b:?}"
        );
    }
    key(&mut w, Key::Up);
    assert_eq!(selected(&w), "P28");
    // The wheel stops at the end of the list.
    let (x, y) = (w.panel_rect[0] + 50.0, bottom - 50.0);
    for _ in 0..100 {
        w.wheel_at(x, y, 200.0);
        w.paint(&mut Nowhere);
    }
    let last = card(&w, "P29");
    assert!(last[1] + last[3] > bottom - 40.0, "{last:?}");
}

#[test]
fn a_filter_ends_with_its_document() {
    let mut w = window(2);
    w.panels8.filter.authors = vec!["P1".into()];
    assert_eq!(w.comments8().len(), 1);
    open(&mut w, 1);
    assert_eq!(w.comments8().len(), 1);
}

#[test]
fn exported_comments_bring_their_replies() {
    let mut w = window(1);
    let b = card(&w, "P0");
    click(&mut w, b);
    w.panels8.reply = Some("answer".into());
    send(&mut w);
    let _ = w.take_requests();
    for cmd in ["comment.exportFdf", "comment.exportXfdf"] {
        w.run_command(cmd, &Fixed);
        let r = w.take_requests();
        let Some(ReaderRequest::SaveBytes { bytes, .. }) = r.first() else {
            panic!("{cmd}: {r:?}");
        };
        let mut other = window(0);
        other.file_picked5("comments", std::path::Path::new("c"), bytes);
        let t = other.view().expect("view").doc().comment_threads();
        assert_eq!((t.len(), t[0].replies.len()), (1, 1), "{cmd}");
    }
}

#[test]
fn a_deleted_comment_takes_its_replies_whichever_way() {
    for way in ["command", "key", "cut"] {
        let mut w = window(2);
        let b = card(&w, "P0");
        click(&mut w, b);
        w.panels8.reply = Some("answer".into());
        send(&mut w);
        assert_eq!(selected(&w), "P0");
        let count = |w: &ReaderWindow| w.view().expect("view").doc().annotations().len();
        assert_eq!(count(&w), 3);
        match way {
            "command" => w.run_command("comment.delete", &Fixed),
            "key" => key(&mut w, Key::Delete),
            _ => w.copy_comment10(true),
        }
        // The other comment is left, and nothing of the thread.
        assert_eq!(count(&w), 1, "{way}");
        assert!(w.view_mut().expect("view").doc_mut().undo());
        assert_eq!(count(&w), 3, "{way}");
    }
}
