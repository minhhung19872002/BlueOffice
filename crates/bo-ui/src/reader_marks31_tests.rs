//! Round 31: the selected text is marked at once, stays selected, and its ends can be moved.
use super::*;
use crate::reader_tests::{pdf, Fixed};
use crate::{Key, Mods};
use bo_pdfread::PdfDocument;

fn window() -> ReaderWindow {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    w
}

fn marked(words: &str) -> ReaderWindow {
    let mut w = window();
    let n = w.view_mut().expect("view").find(words, false, false);
    assert!(n > 0);
    w.run_command("tool.highlight", &Fixed);
    w
}

fn drag(w: &mut ReaderWindow, from: (f32, f32), to: (f32, f32)) {
    let (x, y) = from;
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    let (x, y) = to;
    w.view_mut().expect("view").text(0);
    w.handle(Input::Drag { x, y }, &Fixed);
}

fn rings(w: &ReaderWindow) -> [(f32, f32); 2] {
    w.rings31(&w.stems31(w.mark31().expect("selected")).expect("stems"))
}

#[test]
fn a_new_highlight_is_selected_and_the_tool_stays() {
    let w = marked("hello");
    let a = w.extra.selected.clone().expect("selected");
    assert_eq!(
        (a.kind, a.contents.as_str()),
        (AnnotKind::Highlight, "hello")
    );
    assert_ne!(w.tool, Tool::Markup(AnnotKind::Highlight));
    // Without selected text the tool is chosen.
    let mut w = window();
    w.run_command("tool.highlight", &Fixed);
    assert_eq!(w.tool, Tool::Markup(AnnotKind::Highlight));
    assert_eq!(w.view().expect("view").doc().annotations().len(), 0);
}

#[test]
fn dragging_an_end_marks_more_text() {
    let mut w = marked("hello");
    let [_, end] = rings(&w);
    drag(&mut w, end, (end.0 + 400.0, end.1));
    w.handle(Input::Release { x: 0.0, y: 0.0 }, &Fixed);
    let list = w.view().expect("view").doc().annotations();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].contents, "hello world");
    assert_eq!(
        w.extra.selected.as_ref().map(|a| &a.contents),
        Some(&list[0].contents)
    );
    // One step back.
    w.run_command("edit.undo", &Fixed);
    assert_eq!(
        w.view().expect("view").doc().annotations()[0].contents,
        "hello"
    );
}

#[test]
fn at_least_one_character_stays_and_escape_leaves_all() {
    let mut w = marked("hello");
    let [start, _] = rings(&w);
    drag(&mut w, start, (start.0 + 900.0, start.1));
    assert_eq!(
        w.ten.mark31.as_ref().map(|d| d.now.0 == d.now.1),
        Some(true)
    );
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.handle(Input::Release { x: 0.0, y: 0.0 }, &Fixed);
    assert_eq!(
        w.view().expect("view").doc().annotations()[0].contents,
        "hello"
    );
}

#[test]
fn a_comment_of_the_users_own_is_kept() {
    let mut w = marked("hello");
    let mut a = w.extra.selected.clone().expect("selected");
    let before = std::mem::replace(&mut a.contents, "my note".into());
    let d = MarkDrag {
        a,
        start: false,
        was: (7, 11),
        now: (7, 17),
    };
    w.remark31(&d);
    assert_eq!(
        w.view().expect("view").doc().annotations()[0].contents,
        before
    );
}

#[test]
fn a_search_with_hits_leaves_the_status_bar_alone() {
    let mut w = window();
    let mut ask = |q: &str| {
        w.search_text = q.into();
        w.run_search(true);
        while w.view().is_some_and(crate::ReaderView::searching) {
            w.handle(Input::Tick, &Fixed);
        }
        w.status.clone()
    };
    assert_eq!(ask("hello"), "");
    assert_eq!(ask("nothing"), "nothing: no matches");
}

#[test]
fn spaces_at_the_ends_of_the_selection_are_not_marked() {
    // "hello" and what is around it: `from` and `to` move the ends of the selection.
    let mark = |word: &str, from: isize, to: isize| {
        let mut w = window();
        assert!(w.view_mut().expect("view").find(word, false, false) > 0);
        let v = w.view_mut().expect("view");
        let s = v.selection().expect("selected");
        let (a, b) = (
            s.a.min(s.b).saturating_add_signed(from),
            s.a.max(s.b).saturating_add_signed(to),
        );
        v.set_selection(Some(crate::reader_view::Selection { a, b, ..s }));
        w.run_command("tool.highlight", &Fixed);
        let list = w.view().expect("view").doc().annotations();
        list.first().map(|m| (m.contents.clone(), m.rect))
    };
    let word = mark("hello", 0, 0).expect("marked");
    assert_eq!(word.0, "hello");
    assert_eq!(mark("hello", 0, 1), Some(word));
    // The word after it, with the space before it.
    let next = mark("world", 0, 0);
    assert_eq!(next.as_ref().map(|m| m.0.as_str()), Some("world"));
    assert_eq!(mark("world", -1, 0), next);
    // Only the space: nothing is marked.
    assert_eq!(mark("hello", 5, 1), None);
}
