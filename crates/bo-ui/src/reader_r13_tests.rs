//! Round 13: View ▸ Assistant ▸ Loupe and Magnifier.
use super::super::r12::Assist;
use crate::reader_tests::{pdf, Fixed};
use crate::reader_view::PREVIEW_KEY;
use crate::reader_window::ReaderWindow;
use crate::{Input, Key, Mods, Painter, PdfStore, TextStyle};
use bo_pdfread::PdfDocument;
use bo_render::{PageList, PathSeg, Rgba};
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
struct Store {
    keys: HashMap<usize, f32>,
}

impl PdfStore for Store {
    fn update(
        &mut self,
        key: usize,
        _: &PageList,
        _: &bo_text::FontManager,
        _: &HashMap<String, Arc<bo_pdfread::Image>>,
        scale: f32,
    ) -> Result<(), String> {
        self.keys.insert(key, scale);
        Ok(())
    }
    fn remove(&mut self, key: usize) {
        self.keys.remove(&key);
    }
}

#[derive(Default)]
struct Rec {
    pages: Vec<usize>,
    texts: Vec<String>,
    /// The clip each text was drawn in.
    within: Vec<[f32; 4]>,
    /// Page image parts drawn: key and destination.
    parts: Vec<(usize, [f32; 4])>,
    /// Clips open now, and those each page was drawn in with its place.
    clips: Vec<[f32; 4]>,
    drawn: Vec<(i32, i32, [f32; 4])>,
}

impl Painter for Rec {
    fn clear(&mut self, _: Rgba) {}
    fn fill_rect(&mut self, _: f32, _: f32, _: f32, _: f32, _: Rgba) {}
    fn page(&mut self, index: usize, x: i32, y: i32) {
        self.pages.push(index);
        let clip = self.clips.last().copied().unwrap_or_default();
        self.drawn.push((x, y, clip));
    }
    fn text(&mut self, text: &str, _: f32, _: f32, _: TextStyle, _: Rgba) {
        self.texts.push(text.to_owned());
        self.within
            .push(self.clips.last().copied().unwrap_or_default());
    }
    fn path(&mut self, _: &[PathSeg], _: Option<Rgba>, _: Option<(Rgba, f32)>) {}
    fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.clips.push([x, y, w, h]);
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn page_part(&mut self, index: usize, _: [f32; 4], dest: [f32; 4], _: f32) {
        self.parts.push((index, dest));
        self.pages.push(index);
    }
}

fn window() -> ReaderWindow {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1518.0,
            height: 1036.0,
        },
        &Fixed,
    );
    w.open(doc, "test.pdf", None);
    w
}

fn press(w: &mut ReaderWindow, x: f32, y: f32) {
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
}

/// Round 39: a long message in the status bar ends before the buttons on its right.
#[test]
fn a_long_status_message_ends_before_the_view_buttons() {
    let mut w = window();
    w.status = "A folder with a long name cannot be reached. ".repeat(9);
    let mut p = Rec::default();
    w.paint(&mut p);
    let k = p.texts.iter().position(|t| *t == w.status).expect("drawn");
    let [x, y, wide, high] = p.within[k];
    let left = w.controls.iter().filter(|c| c.id == "view.single");
    let left = left.map(|c| c.r).filter(|r| r[1] >= y - 1.0);
    let left = left.map(|r| r[0]).fold(f32::MAX, f32::min);
    assert!(wide > 300.0 && x + wide <= left, "{x} + {wide}, {left}");
    assert!(high > 0.0);
}

/// Round 29: a page's picture can be a pixel larger than the page; it must not cover the edge
/// line at the right and below, nor stand beside the paper after scrolling by part of a pixel.
#[test]
fn a_page_picture_stays_inside_its_edge_line() {
    let mut w = window();
    let mut store = Store::default();
    w.prepare(&mut store);
    for turn in 0..3 {
        w.handle(Input::Wheel(7.3 * turn as f32), &Fixed);
        w.prepare(&mut store);
        let page = w.view().expect("view").page_rect(0).expect("page");
        let mut p = Rec::default();
        w.paint(&mut p);
        let (x, y, clip) = p.drawn[0];
        assert_eq!(clip, crate::reader_window::whole_pixels29(page));
        assert_eq!([x as f32, y as f32], [clip[0], clip[1]]);
    }
}

#[test]
fn loupe_shows_the_clicked_place_at_its_own_zoom() {
    let mut w = window();
    let mut store = Store::default();
    w.prepare(&mut store);
    let items = w.assistant_items13();
    assert_eq!(items.len(), 3);
    assert!(items.iter().all(|i| !i.dim), "Loupe and Magnifier work now");
    w.run_command("assist.loupe", &Fixed);
    assert_eq!(w.assist12(), Some(Assist::Loupe));
    // The panel is up at once (title, Lock) but shows no page before a click.
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.texts.iter().any(|t| t == "Loupe Tool"));
    assert!(p.texts.iter().any(|t| t == "Lock"));
    let key = w.key_base().expect("tab") + PREVIEW_KEY + 1;
    assert!(!p.pages.contains(&key));
    // A click on the page (right of the panel) places the loupe there.
    let page = w.view().expect("view").page_rect(0).expect("page");
    let (x, y) = (page[0] + page[2] * 0.75, page[1] + page[3] * 0.2);
    press(&mut w, x, y);
    let place = w.twelve.thirteen.place.expect("placed");
    assert_eq!(place.0, 0);
    w.prepare(&mut store);
    // 200 % of actual size at 125 %: 1.25 × 96 / 72 × 2 device px per point.
    let s = store.keys.get(&key).copied().expect("loupe image");
    assert!((s - 1.25 * 96.0 / 72.0 * 2.0).abs() < 1e-3, "{s}");
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.pages.contains(&key));
    // + and − step through the zoom list; Lock keeps the place.
    w.run_command("loupe.in", &Fixed);
    assert!((w.twelve.thirteen.zoom - 300.0).abs() < 0.5);
    w.run_command("loupe.out", &Fixed);
    w.run_command("loupe.out", &Fixed);
    assert!((w.twelve.thirteen.zoom - 150.0).abs() < 0.5);
    w.run_command("loupe.zoom:800", &Fixed);
    assert!((w.twelve.thirteen.zoom - 800.0).abs() < 0.5);
    w.run_command("loupe.lock", &Fixed);
    press(&mut w, x, y + 100.0);
    assert_eq!(w.twelve.thirteen.place, Some(place));
    // Esc ends the tool.
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!(w.assist12(), None);
}

#[test]
fn magnifier_follows_the_pointer_over_the_page() {
    let mut w = window();
    let mut store = Store::default();
    w.prepare(&mut store);
    w.run_command("assist.magnifier", &Fixed);
    assert_eq!(w.assist12(), Some(Assist::Magnifier));
    let page = w.view().expect("view").page_rect(0).expect("page");
    let (x, y) = (page[0] + page[2] / 2.0, page[1] + page[3] / 3.0);
    w.handle(Input::Move { x, y }, &Fixed);
    assert_eq!(w.twelve.thirteen.pointer, Some((x, y)));
    w.prepare(&mut store);
    let key = w.key_base().expect("tab") + PREVIEW_KEY + 1;
    let s = store.keys.get(&key).copied().expect("lens image");
    let view = w.view().expect("view").px_per_pt();
    assert!((s - view * 2.25).abs() < 1e-3, "{s} {view}");
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(
        p.pages.iter().filter(|k| **k == key).count() > 50,
        "strips of the lens"
    );
    // Off the page area the lens goes away; another tool ends it.
    w.handle(Input::Move { x: 2.0, y: 2.0 }, &Fixed);
    assert_eq!(w.twelve.thirteen.pointer, None);
    w.run_command("tool.hand", &Fixed);
    assert_eq!(w.assist12(), None);
}

#[test]
fn loupe_view_is_filled_with_the_page_around_its_place() {
    let mut w = window();
    let mut store = Store::default();
    w.prepare(&mut store);
    w.run_command("assist.loupe", &Fixed);
    // A click in the middle of the page: the loupe shows page all over its view.
    let page = w.view().expect("view").page_rect(0).expect("page");
    let (x, y) = (page[0] + page[2] * 0.7, page[1] + 300.0);
    press(&mut w, x, y);
    w.prepare(&mut store);
    let mut p = Rec::default();
    w.paint(&mut p);
    let key = w.key_base().expect("tab") + PREVIEW_KEY + 1;
    let view = w.parts13().view;
    let (_, d) = p
        .parts
        .iter()
        .copied()
        .find(|(k, _)| *k == key)
        .expect("loupe image drawn");
    for i in 0..4 {
        assert!((d[i] - view[i]).abs() < 0.01, "{d:?} {view:?}");
    }
}

#[test]
fn open_action_fit_opens_the_whole_page() {
    // Three pages, the file asking for /Fit on its second page.
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /OpenAction [4 0 R /Fit] >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 >>".into(),
    ];
    for _ in 0..3 {
        objs.push("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>".into());
    }
    let mut bytes = b"%PDF-1.7
"
    .to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(
            format!(
                "{} 0 obj
{o}
endobj
",
                i + 1
            )
            .as_bytes(),
        );
    }
    let xref = bytes.len();
    bytes.extend_from_slice(
        format!(
            "xref
0 {}
0000000000 65535 f 
",
            objs.len() + 1
        )
        .as_bytes(),
    );
    for off in offsets {
        bytes.extend_from_slice(
            format!(
                "{off:010} 00000 n 
"
            )
            .as_bytes(),
        );
    }
    bytes.extend_from_slice(
        format!(
            "trailer
<< /Size {} /Root 1 0 R >>
startxref
{xref}
%%EOF
",
            objs.len() + 1
        )
        .as_bytes(),
    );
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    assert_eq!(doc.open_destination(), Some((1, bo_pdfread::OpenFit::Page)));
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1518.0,
            height: 1036.0,
        },
        &Fixed,
    );
    w.open(doc, "fit.pdf", None);
    let v = w.view().expect("view");
    assert_eq!(v.fit(), crate::reader_view::Fit::Page);
    assert_eq!(v.current_page(), 1);
}
