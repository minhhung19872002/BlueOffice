//! Round 30: the title bar's search list, the zoom buttons, the bookmark followed last.
use super::super::ReaderWindow;
use super::{Line, FIND};
use crate::reader_tests::{pdf, Fixed};
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;

fn window() -> ReaderWindow {
    let doc = PdfDocument::open(pdf(12), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let size = Input::Resize {
        width: 1500.0,
        height: 1102.0,
    };
    w.handle(size, &Fixed);
    w.open(doc, "test.pdf", None);
    w
}

fn click(w: &mut ReaderWindow, r: [f32; 4]) {
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let press = Input::Press {
        x,
        y,
        shift: false,
        count: 1,
    };
    w.handle(press, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn items(w: &ReaderWindow) -> Vec<(String, &'static str)> {
    let b = w.r15.box30.as_ref().expect("list");
    b.lines
        .iter()
        .filter_map(|l| match &l.0 {
            Line::Item(_, t, c) => Some((t.clone(), *c)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_search_box_lists_commands_and_finds_in_the_document() {
    let mut w = window();
    let b = w.search;
    click(&mut w, b);
    assert!(w.r15.box30.is_none(), "nothing typed");
    w.handle(Input::Text("rotate".into()), &Fixed);
    let list = items(&w);
    assert!(list[0].1.starts_with("rotate."), "{list:?}");
    assert_eq!(list[list.len() - 3].1, FIND);
    assert_eq!(list[list.len() - 2].1, "search.advanced");
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert!(w.r15.box30.is_none() && !w.search_focus);
    let v = w.view().expect("view");
    let s = v.page_size(0);
    assert!(s.0 > s.1, "turned");
    // Words no command has: Enter finds them, in the Search box with its colours.
    click(&mut w, b);
    w.handle(Input::Text("Page 7".into()), &Fixed);
    assert_eq!(items(&w)[0].1, FIND);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert_eq!(
        w.r15.find.as_ref().map(|f| f.query.as_str()),
        Some("Page 7")
    );
    assert!(w.r15.find_hits);
    assert_eq!(w.view().expect("view").current_page(), 6);
    // The cross empties the box, Escape and a click elsewhere close the list.
    click(&mut w, b);
    assert!(w.r15.box30.is_some(), "the words are still there");
    let c = w.box_clear30();
    click(&mut w, c);
    assert!(w.r15.box30.is_none() && w.search_text.is_empty() && w.search_focus);
    w.handle(Input::Text("zoom".into()), &Fixed);
    w.handle(Input::Key(Key::Down, Mods::default()), &Fixed);
    assert!(w.r15.box30.is_some());
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(w.r15.box30.is_none() && !w.search_focus);
}

#[test]
fn the_zoom_buttons_go_by_small_steps_from_the_corner() {
    let mut w = window();
    w.view_mut().expect("view").set_zoom(1.1);
    let more = w.control_rect("zoom.in").expect("button");
    click(&mut w, more);
    let v = w.view().expect("view");
    assert!((v.zoom() - 1.134).abs() < 0.001, "{}", v.zoom());
    let y = |w: &ReaderWindow| {
        let v = w.view().expect("view");
        let r = v.page_rect(3).expect("page");
        (v.frame()[1] - r[1]) / v.zoom()
    };
    w.view_mut().expect("view").go_to(3, Some(200.0));
    let before = y(&w);
    for _ in 0..5 {
        click(&mut w, more);
    }
    assert!((y(&w) - before).abs() < 3.0, "{} {before}", y(&w));
    // The preset steps stay for the menus and Ctrl + wheel.
    w.handle(Input::Zoom(1.0), &Fixed);
    assert!((w.view().expect("view").zoom() - 1.35).abs() < 0.16);
}

#[test]
fn the_bar_below_the_pages_is_only_for_pages_wider_than_the_view() {
    let mut w = window();
    w.run_command("zoom.width", &Fixed);
    assert_eq!(w.hbar30(), None);
    w.view_mut().expect("view").set_zoom(3.0);
    let b = w.hbar30().expect("bar");
    // Pressed at its right end the pages stand at theirs.
    click(&mut w, [b[0] + b[2] - 30.0, b[1] + 2.0, 4.0, 4.0]);
    let v = w.view().expect("view");
    let ((x, _), (all, _)) = v.scroll_state();
    assert!(x > 0.0 && x <= all - v.frame()[2] + 0.5, "{x} {all}");
}
