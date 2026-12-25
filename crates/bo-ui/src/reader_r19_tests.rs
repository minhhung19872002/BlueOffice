//! Round 19 in BlueReader: Keep Tool Selected, touch mode, Create PDF.
use crate::reader_tests::{pdf, Fixed};
use crate::reader_window::{ReaderWindow, Tool};
use crate::{Input, ReaderRequest};
use bo_pdfread::PdfDocument;

fn reader() -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1100.0,
        },
        &Fixed,
    );
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "one.pdf", None);
    w
}

fn drag(w: &mut ReaderWindow, a: (f32, f32), b: (f32, f32)) {
    let (x, y) = a;
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Drag { x: b.0, y: b.1 }, &Fixed);
    w.handle(Input::Release { x: b.0, y: b.1 }, &Fixed);
}

fn comments(w: &ReaderWindow) -> usize {
    w.view().map_or(0, |v| v.doc().annotations().len())
}

#[test]
fn a_comment_tool_ends_after_one_comment_unless_kept() {
    let mut w = reader();
    let d = w.doc_area();
    let at = |k: f32| {
        (
            (d[0] + d[2] / 2.0, d[1] + 200.0 + k * 120.0),
            (d[0] + d[2] / 2.0 + 80.0, d[1] + 260.0 + k * 120.0),
        )
    };
    assert_eq!(w.enabled19("comment.keep"), Some(false));
    w.run_command("tool.rectangle", &Fixed);
    assert_eq!(w.enabled19("comment.keep"), Some(true));
    let (a, b) = at(0.0);
    drag(&mut w, a, b);
    assert_eq!(comments(&w), 1);
    assert_eq!(w.current_tool(), Tool::Hand);

    w.run_command("tool.rectangle", &Fixed);
    w.run_command("comment.keep", &Fixed);
    for k in 1..3 {
        let (a, b) = at(k as f32);
        drag(&mut w, a, b);
    }
    assert_eq!(comments(&w), 3);
    assert_eq!(w.current_tool(), Tool::Rectangle);
}

#[test]
fn text_markup_starts_kept_and_the_pencil_has_no_choice() {
    let mut w = reader();
    w.run_command("tool.highlight", &Fixed);
    assert!(w.kept19("tool.highlight"));
    w.run_command("tool.hand", &Fixed);
    w.run_command("draw.pencil", &Fixed);
    assert_eq!(w.enabled19("comment.keep"), Some(false));
}

#[test]
fn a_drawing_tool_ends_after_one_shape() {
    let mut w = reader();
    let d = w.doc_area();
    w.run_command("draw.oval", &Fixed);
    assert_eq!(w.one_shot19(), Some("menu.drawing"));
    let a = (d[0] + d[2] / 2.0, d[1] + 200.0);
    drag(&mut w, a, (a.0 + 90.0, a.1 + 60.0));
    assert_eq!(comments(&w), 1);
    assert_eq!(w.one_shot19(), None);
    assert_eq!(w.current_tool(), Tool::Hand);
}

#[test]
fn touch_mode_spreads_the_controls_and_is_stored() {
    let mut w = reader();
    let nav = |w: &ReaderWindow| {
        let y = |id| w.control_rect(id).expect("icon")[1];
        y("nav.pages") - y("nav.bookmarks")
    };
    let before = (nav(&w), w.quick_end19());
    w.run_command("touch19.on", &Fixed);
    assert!(nav(&w) > before.0 + 8.0);
    assert!(w.quick_end19() > before.1 + 40.0);
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SavePreferences(s) => Some(s),
        _ => None,
    });
    let saved = saved.expect("saved");
    assert!(saved.contains("touch=1"));
    let mut other = reader();
    other.set_preferences(&saved);
    assert!(other.touch19(1.0) > 0.0);
    w.run_command("touch19.off", &Fixed);
    assert!((nav(&w) - before.0).abs() < 0.1);
}

#[test]
fn create_pdf_makes_a_blank_page_or_a_picture() {
    let mut w = reader();
    assert!(w.control_rect("menu.create19").is_some());
    w.run_command("create19.blank", &Fixed);
    w.run_command("create19.picture", &Fixed);
    let req = w.take_requests();
    assert!(
        matches!(&req[..], [ReaderRequest::OpenDocument { bytes, .. }, ReaderRequest::PickFile { purpose, .. }] if bytes.starts_with(b"%PDF") && purpose == "create19")
    );
    let png = bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
        width: 40,
        height: 20,
        pixels: vec![200; 40 * 20 * 4],
    })
    .expect("png");
    assert!(w.file_picked19("create19", std::path::Path::new("a/photo.png"), &png));
    let req = w.take_requests();
    let Some(ReaderRequest::OpenDocument { name, bytes }) = req.first() else {
        panic!("no document");
    };
    assert_eq!(name, "photo.pdf");
    let doc = PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts()).expect("pdf");
    assert_eq!(doc.page_count(), 1);
}

/// As on the reference (93.54 % before the note, with it and after deselecting it).
#[test]
fn one_note_neither_moves_nor_rescales_the_page() {
    let mut w = reader();
    w.run_command("zoom.width", &Fixed);
    w.set_ribbon_tab(1, &Fixed);
    w.handle(Input::Tick, &Fixed);
    let place = |w: &ReaderWindow| {
        let v = w.view().expect("view");
        (v.page_rect(0), v.scale(), w.right_pane_rect())
    };
    let before = place(&w);
    assert!(before.2[2] > 0.0, "the folded pane's strip");
    w.run_command("tool.note", &Fixed);
    w.handle(Input::Tick, &Fixed);
    assert_eq!(place(&w), before, "the tool moves nothing");
    let r = before.0.expect("page");
    let p = (r[0] + 200.0, r[1] + 200.0);
    w.handle(
        Input::Press {
            x: p.0,
            y: p.1,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Release { x: p.0, y: p.1 }, &Fixed);
    w.handle(Input::Text("Hi".into()), &Fixed);
    w.handle(
        Input::Key(crate::Key::Escape, crate::Mods::default()),
        &Fixed,
    );
    w.handle(Input::Tick, &Fixed);
    assert_eq!(comments(&w), 1);
    assert_eq!(w.current_tool(), Tool::Hand);
    assert_eq!(place(&w), before);
    // Advanced Search takes the place of the greyed pane.
    w.open_search9();
    w.handle(Input::Tick, &Fixed);
    assert!(w.search_pane19() > 0.0 && w.right_pane_rect()[2] > 0.0);
}
