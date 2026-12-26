//! Tab, Space, Enter and the arrows in Preferences, Properties and the comment filter.
use crate::reader_tests::{pdf, Fixed};
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::ReaderWindow;
use crate::{AccessItem, Input, Key, Mods, PdfWindow};
use bo_pdfread::{AnnotKind, NewAnnot, PdfDocument};

fn window() -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 1000.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    let mut doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    for author in ["An", "Binh"] {
        doc.add_annotation(&NewAnnot {
            kind: AnnotKind::Note,
            page: 0,
            rects: vec![[100.0, 100.0, 120.0, 120.0]],
            color: [255, 214, 0],
            author: author.into(),
            contents: "text".into(),
        })
        .expect("note");
    }
    w.open(doc, "test.pdf", None);
    show(&mut w);
    w
}

fn show(w: &mut ReaderWindow) {
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    w.paint(&mut Nowhere);
}

fn press(w: &mut ReaderWindow, k: Key, mods: Mods) {
    w.handle(Input::Key(k, mods), &Fixed);
    show(w);
}

fn key(w: &mut ReaderWindow, k: Key) {
    press(w, k, Mods::default());
}

fn back(w: &mut ReaderWindow) {
    let shift = Mods {
        shift: true,
        ..Mods::default()
    };
    press(w, Key::Tab, shift);
}

fn space(w: &mut ReaderWindow) {
    w.handle(Input::Text(" ".into()), &Fixed);
    show(w);
}

fn focused(w: &ReaderWindow) -> AccessItem {
    let key = PdfWindow::access_focus(w).expect("focus");
    let mut all = PdfWindow::accessibility(w).into_iter();
    all.find(|i| i.key == key)
        .unwrap_or_else(|| panic!("no element {key}"))
}

fn open(w: &ReaderWindow) -> bool {
    let mut all = PdfWindow::accessibility(w).into_iter();
    all.any(|i| i.key.starts_with("own:"))
}

/// Names of the stops until the first comes again.
fn round(w: &mut ReaderWindow) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for _ in 0..40 {
        key(w, Key::Tab);
        let i = focused(w);
        assert!(i.enabled, "{i:?}");
        if out.first() == Some(&i.name) {
            return out;
        }
        out.push(i.name);
    }
    panic!("does not come round: {out:?}");
}

#[test]
fn preferences_are_worked_with_the_keys() {
    let mut w = window();
    w.run_command("bs.prefs", &Fixed);
    show(&mut w);
    // The categories are one stop; what is greyed is none.
    let smooth = "Smooth scrolling, check box, not checked";
    assert_eq!(round(&mut w), ["General", smooth, "OK", "Cancel"]);
    key(&mut w, Key::Tab);
    assert_eq!(focused(&w).name, smooth);
    space(&mut w);
    assert_eq!(focused(&w).name, "Smooth scrolling, check box, checked");
    back(&mut w);
    // Arrows walk the categories and stop at the ends.
    key(&mut w, Key::Down);
    assert_eq!(focused(&w).name, "History");
    for _ in 0..40 {
        key(&mut w, Key::Up);
    }
    assert_eq!(focused(&w).name, "Accessibility");
    for _ in 0..15 {
        key(&mut w, Key::Down);
    }
    assert_eq!(focused(&w).name, "Page Display");
    // A drop-down list opens with Space and is chosen from with the keys.
    key(&mut w, Key::Tab);
    let layout = focused(&w).name;
    space(&mut w);
    assert!(w.menu.is_some());
    key(&mut w, Key::Down);
    key(&mut w, Key::Down);
    key(&mut w, Key::Enter);
    assert!(w.menu.is_none());
    assert_ne!(focused(&w).name, layout);
    // Enter on a box says OK.
    back(&mut w);
    key(&mut w, Key::Enter);
    assert!(!open(&w));
    w.run_command("bs.prefs", &Fixed);
    show(&mut w);
    assert_eq!(focused(&w).name, "Preferences");
    assert_eq!(round(&mut w)[1], "Smooth scrolling, check box, checked");
    // Enter on Cancel cancels: the change is not kept.
    key(&mut w, Key::Tab);
    space(&mut w);
    key(&mut w, Key::Tab);
    key(&mut w, Key::Tab);
    assert_eq!(focused(&w).name, "Cancel");
    key(&mut w, Key::Enter);
    assert!(!open(&w));
    w.run_command("bs.prefs", &Fixed);
    show(&mut w);
    assert_eq!(round(&mut w)[1], "Smooth scrolling, check box, checked");
}

#[test]
fn properties_are_worked_with_the_keys() {
    let mut w = window();
    w.open_properties();
    show(&mut w);
    let order = ["Security", "Fonts", "Advanced", "OK", "Description"];
    assert_eq!(round(&mut w), order);
    // `round` ends on Security; backwards the pages come the other way.
    for name in ["Description", "OK", "Advanced", "Fonts"] {
        back(&mut w);
        assert_eq!(focused(&w).name, name);
    }
    key(&mut w, Key::Left);
    assert_eq!(focused(&w).name, "Security");
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    for _ in 0..3 {
        press(&mut w, Key::Tab, ctrl);
    }
    assert_eq!(focused(&w).name, "Description");
    back(&mut w);
    assert_eq!(focused(&w).name, "OK");
    space(&mut w);
    assert!(!open(&w));
}

#[test]
fn the_comment_filter_is_worked_with_the_keys() {
    let mut w = window();
    w.run_command("nav.comments", &Fixed);
    show(&mut w);
    let all = PdfWindow::accessibility(&w);
    let b = all
        .iter()
        .find(|i| i.key == "panel:cm.filter")
        .expect("filter");
    assert!(PdfWindow::invoke(&mut w, &b.key, &Fixed));
    show(&mut w);
    let stops = round(&mut w);
    assert_eq!(stops.last().map(String::as_str), Some("Cancel"));
    let at = stops
        .iter()
        .position(|s| s.starts_with("Binh"))
        .expect("author");
    for _ in 0..at {
        key(&mut w, Key::Tab);
    }
    space(&mut w);
    assert_eq!(focused(&w).name, "Binh, check box, checked");
    key(&mut w, Key::Enter);
    assert!(!open(&w));
    let cards = PdfWindow::accessibility(&w)
        .into_iter()
        .filter(|i| i.key.starts_with("comment:"));
    assert_eq!(cards.count(), 1);
}

/// The colours of what was filled.
#[derive(Default)]
struct Fills(Vec<bo_render::Rgba>);

impl crate::Painter for Fills {
    fn clear(&mut self, _: bo_render::Rgba) {}
    fn fill_rect(&mut self, _: f32, _: f32, _: f32, _: f32, c: bo_render::Rgba) {
        self.0.push(c);
    }
    fn page(&mut self, _: usize, _: i32, _: i32) {}
    fn text(&mut self, _: &str, _: f32, _: f32, _: crate::TextStyle, _: bo_render::Rgba) {}
    fn path(
        &mut self,
        _: &[bo_render::PathSeg],
        _: Option<bo_render::Rgba>,
        _: Option<(bo_render::Rgba, f32)>,
    ) {
    }
    fn push_clip(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn pop_clip(&mut self) {}
}

#[test]
fn the_frame_shows_for_the_keys_and_not_for_the_mouse() {
    let mut w = window();
    let framed = |w: &mut ReaderWindow| {
        let mut f = Fills::default();
        w.paint(&mut f);
        let ring = crate::reader_window::keys7::FOCUS;
        f.0.iter().filter(|c| **c == ring).count()
    };
    let none = framed(&mut w);
    w.run_command("bs.prefs", &Fixed);
    show(&mut w);
    assert_eq!(framed(&mut w), none);
    key(&mut w, Key::Tab);
    assert_eq!(framed(&mut w), none + 4);
    assert!(PdfWindow::invoke(&mut w, "own:prefs:page.3", &Fixed));
    show(&mut w);
    assert_eq!(framed(&mut w), none);
    assert_eq!(focused(&w).name, "Email Account");
}
