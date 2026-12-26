//! The touch mode menu; the page number while scrolling.
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::ReaderWindow;
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;

fn window(pages: usize) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 900.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    let doc = PdfDocument::open(pdf(pages), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "test.pdf", None);
    w
}

#[test]
fn touch_menu_rows_have_a_picture_and_a_description() {
    for scale in [1.0, 1.5] {
        let mut w = window(1);
        w.handle(Input::Scale(scale), &Fixed);
        let b = w.control_rect("menu.touch19").expect("button");
        let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        let mut p = Rec::default();
        w.paint(&mut p);
        for t in [
            "Mouse Mode",
            "Touch Mode",
            "Standard spacing between commands",
            "More space between commands, for fingers",
        ] {
            assert!(p.texts.iter().any(|s| s == t), "{t}");
        }
        let menu = &w.menu.as_ref().expect("menu").0;
        assert!(menu.has_icons());
        let (r, m) = (menu.row_rect(1), menu.rect());
        assert!(r[1] + r[3] <= m[1] + m[3] + 0.5);
        // The whole row chooses, its second line too.
        let (x, y) = (r[0] + 80.0, r[1] + r[3] - 4.0);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        assert!(w.touch19(1.0) > 0.0);
    }
}

#[test]
fn the_page_number_changes_when_a_page_passes_the_middle() {
    let mut w = window(5);
    w.run_command("zoom.width", &Fixed);
    let v = w.view_mut().expect("view");
    v.go_to(0, None);
    let f = v.frame();
    let top = v.page_rect(1).expect("page")[1] - f[1];
    v.scroll_by(0.0, top - f[3] / 2.0 - 5.0);
    assert_eq!(v.current_page(), 0);
    v.scroll_by(0.0, 10.0);
    assert_eq!(v.current_page(), 1);
    v.scroll_by(0.0, -10.0);
    assert_eq!(v.current_page(), 0);
}

#[test]
fn a_new_window_size_keeps_the_page_with_the_most_room() {
    let mut w = window(5);
    w.run_command("zoom.width", &Fixed);
    let v = w.view_mut().expect("view");
    let f = v.frame();
    let top = v.page_rect(1).expect("page")[1] - f[1];
    // Page 1 still covers the upper 40 % of the view.
    v.scroll_by(0.0, top - f[3] * 0.4);
    assert_eq!(v.current_page(), 1);
    v.set_frame([f[0], f[1], f[2], f[3] + 4.0], 1.0);
    assert_eq!(v.current_page(), 1);
}

#[test]
fn going_to_a_short_page_shows_its_number() {
    let mut w = window(7);
    let v = w.view_mut().expect("view");
    v.set_zoom(0.3);
    v.go_to(0, None);
    for i in 1..7 {
        w.handle(Input::Key(Key::Right, Mods::default()), &Fixed);
        assert_eq!(w.view().expect("view").current_page(), i);
    }
    // Another zoom keeps the page.
    let v = w.view_mut().expect("view");
    v.go_to(3, None);
    v.set_zoom(0.25);
    assert_eq!(v.current_page(), 3);
}
