//! BlueEditor's comment cards: choosing, answering, marking, sorting, by mouse and by element.
use super::Hit;
use crate::editor_tests::{window, Fixed, Rec};
use crate::editor_window::EditorWindow;
use crate::{Input, Key, Mods, PdfWindow};
use bo_pdfread::{AnnotKind, NewAnnot};

fn sample() -> EditorWindow {
    let mut w = window(2);
    let d = w.view_mut().expect("view").doc_mut();
    let old = d.annotations();
    d.delete_annotations(&old).expect("none");
    for (k, author) in ["An", "Binh"].into_iter().enumerate() {
        let y = 100.0 + 60.0 * k as f32;
        d.add_annotation(&NewAnnot {
            kind: AnnotKind::Note,
            page: 0,
            rects: vec![[100.0, y, 120.0, y + 20.0]],
            color: [255, 214, 0],
            author: author.into(),
            contents: format!("remark {k}"),
        })
        .expect("note");
    }
    w.after_doc_edit();
    w.r.run_command("nav.comments", &Fixed);
    w.paint(&mut Rec::default());
    w
}

fn place(w: &EditorWindow, what: impl Fn(&Hit) -> bool) -> Option<[f32; 4]> {
    let rows = &w.r.panels8.rows;
    rows.iter().find(|(_, h)| what(h)).map(|r| r.0)
}

fn press(w: &mut EditorWindow, b: [f32; 4]) {
    let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    w.paint(&mut Rec::default());
}

fn of(author: &'static str) -> impl Fn(&Hit) -> bool {
    move |h| matches!(h, Hit::Card(a) if a.author == author)
}

#[test]
fn a_comment_is_chosen_answered_and_marked() {
    let mut w = sample();
    let (first, second) = (place(&w, of("An")), place(&w, of("Binh")));
    let (first, second) = (first.expect("card"), second.expect("card"));
    assert!(second[1] > first[1] + first[3], "one under the other");
    assert!(place(&w, |h| *h == Hit::ReplyBox).is_none());
    press(&mut w, first);
    let reply = place(&w, |h| *h == Hit::ReplyBox).expect("reply box");
    assert!(place(&w, |h| *h == Hit::SendReply).is_none());
    press(&mut w, reply);
    for c in ["y", "e", "s"] {
        w.handle(Input::Text(c.into()), &Fixed);
    }
    w.handle(Input::Key(Key::Backspace, Mods::default()), &Fixed);
    w.paint(&mut Rec::default());
    let ok = place(&w, |h| *h == Hit::SendReply).expect("OK");
    assert!(ok[1] > reply[1] + reply[3], "under the box");
    press(&mut w, ok);
    let threads = w.view().expect("view").doc().comment_threads();
    let an = threads.iter().find(|t| t.comment.author == "An");
    let replies = &an.expect("thread").replies;
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].contents, "ye");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(rec.texts.iter().any(|t| t == "ye"), "{:?}", rec.texts);
    // The box in the card marks the comment and takes the mark away.
    let marked = |w: &EditorWindow| {
        let d = w.view().expect("view").doc();
        let all = d.annotations();
        let a = all.iter().find(|a| a.author == "An").expect("comment");
        d.comment_state(a).marked
    };
    for on in [true, false] {
        let b = place(&w, |h| *h == Hit::Mark).expect("box");
        press(&mut w, b);
        assert_eq!(marked(&w), on);
    }
}

#[test]
fn the_cards_are_read_and_the_menu_deletes() {
    let mut w = sample();
    let b = place(&w, of("Binh")).expect("card");
    press(&mut w, b);
    let items = PdfWindow::accessibility(&w);
    for key in ["reply:box", "reply:mark", "panel:cm.sort"] {
        assert!(items.iter().any(|i| i.key == key), "{key}");
    }
    let more = place(&w, |h| *h == Hit::More).expect("menu");
    press(&mut w, more);
    let rows = w.r.accessibility31();
    let del = rows.iter().find(|i| i.name == "Delete").expect("Delete");
    press(&mut w, del.rect);
    assert!(place(&w, of("Binh")).is_none());
    assert!(place(&w, of("An")).is_some());
}
