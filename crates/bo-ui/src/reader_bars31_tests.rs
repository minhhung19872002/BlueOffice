//! Round 31: titles wider than the Bookmarks panel are scrolled sideways.
use super::*;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::Input;
use bo_pdfread::{OutlineItem, PdfDocument};

fn window(title: &str) -> ReaderWindow {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.open(doc, "test.pdf", None);
    let item = |t: &str| OutlineItem {
        title: t.into(),
        ..OutlineItem::default()
    };
    w.tabs[0].outline = vec![item(title), item("short")];
    w.show_bookmarks27();
    paint(&mut w);
    paint(&mut w);
    w
}

fn paint(w: &mut ReaderWindow) {
    w.paint(&mut Rec::default());
}

#[test]
fn a_long_title_brings_a_bar_that_is_dragged() {
    let mut w = window(&"many words ".repeat(12));
    let b = w.r15.side31.bar.expect("bar");
    let (x, y) = (b[0] + b[2] / 2.0, b[1] + b[3] / 2.0);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    let x = b[0] + b[2] + 500.0;
    w.handle(Input::Drag { x, y }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    paint(&mut w);
    let s = w.r15.side31;
    assert!(s.at > 0.0 && (s.at - (s.all - w.sideways_room31())).abs() < 1.0);
    // Broken into lines, nothing is wider than the panel.
    w.run_command("bm27.wrap", &Fixed);
    paint(&mut w);
    paint(&mut w);
    assert_eq!(w.r15.side31.bar, None);
    assert!(w.r15.side31.at.abs() < 0.01);
}

#[test]
fn short_titles_have_none() {
    let w = window("One");
    assert_eq!(w.r15.side31.bar, None);
}
