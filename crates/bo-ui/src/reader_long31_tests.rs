//! Page thumbnails and bookmarks of documents of thousands of pages.
use crate::reader_tests::{pdf, Fixed};
use crate::reader_view::{PdfStore, THUMB_KEY};
use crate::reader_window::{Panel, PanelRow, ReaderWindow};
use crate::{Input, Painter, TextStyle};
use bo_pdfread::{LinkTarget, OutlineItem, PdfDocument};
use bo_render::{PageList, PathSeg, Rgba};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

/// The images kept.
#[derive(Default)]
struct Store(HashSet<usize>);

impl PdfStore for Store {
    fn update(
        &mut self,
        key: usize,
        _: &PageList,
        _: &bo_text::FontManager,
        _: &HashMap<String, Arc<bo_pdfread::Image>>,
        _: f32,
    ) -> Result<(), String> {
        self.0.insert(key);
        Ok(())
    }
    fn remove(&mut self, key: usize) {
        self.0.remove(&key);
    }
}

/// Records the images painted.
#[derive(Default)]
struct Images(Vec<usize>);

impl Painter for Images {
    fn clear(&mut self, _: Rgba) {}
    fn fill_rect(&mut self, _: f32, _: f32, _: f32, _: f32, _: Rgba) {}
    fn page(&mut self, k: usize, _: i32, _: i32) {
        self.0.push(k);
    }
    fn text(&mut self, _: &str, _: f32, _: f32, _: TextStyle, _: Rgba) {}
    fn path(&mut self, _: &[PathSeg], _: Option<Rgba>, _: Option<(Rgba, f32)>) {}
    fn push_clip(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn pop_clip(&mut self) {}
}

fn window(pages: usize, panel: Panel) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 900.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    let doc = PdfDocument::open(pdf(pages), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "long.pdf", None);
    w.show_panel(panel);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.paint(&mut Images::default());
    w
}

/// The thumbnails in sight, and those of them painted with their page image.
fn thumbs(w: &mut ReaderWindow, store: &mut Store) -> (Vec<usize>, Vec<usize>) {
    for _ in 0..200 {
        if !w.prepare(store) {
            break;
        }
    }
    let mut p = Images::default();
    w.paint(&mut p);
    let r = w.panel_rect;
    let top = r[1] + w.px(80.0);
    let seen = w.panel_rows.iter().filter_map(|(y, h, row)| match row {
        PanelRow::Page(i) if y + h - w.px(26.0) > top && *y < r[1] + r[3] - 1.0 => Some(*i),
        _ => None,
    });
    let base = w.tabs[w.active].key_base + THUMB_KEY;
    let drawn =
        p.0.into_iter()
            .filter(|k| store.0.contains(k) && *k >= base);
    (seen.collect(), drawn.map(|k| k - base).collect())
}

#[test]
fn thumbnails_deep_in_a_long_document_have_their_pages() {
    let mut w = window(3000, Panel::Pages);
    let mut store = Store::default();
    let (x, y) = (w.panel_rect[0] + 40.0, w.panel_rect[1] + 300.0);
    for page in [0, 700, 1500, 2900] {
        let at = w.tabs[w.active].panel_scroll;
        let row = w.px(100.8 / 612.0 * 792.0).round() + w.px(29.6);
        w.wheel_at(x, y, (page as f32 * row - at) / 0.8);
        let (seen, drawn) = thumbs(&mut w, &mut store);
        assert!(seen.len() > 2, "{seen:?}");
        for i in &seen {
            assert!(
                drawn.contains(i),
                "page {i} of {seen:?} is blank: {drawn:?}"
            );
        }
    }
}

#[test]
fn forgetting_old_thumbnails_keeps_those_in_sight() {
    let mut w = window(600, Panel::Pages);
    let mut store = Store::default();
    let (x, y) = (w.panel_rect[0] + 40.0, w.panel_rect[1] + 300.0);
    for step in 0..110 {
        let (seen, drawn) = thumbs(&mut w, &mut store);
        for i in &seen {
            assert!(drawn.contains(i), "step {step}: page {i} is blank");
        }
        assert!(store.0.len() < 230, "{}", store.0.len());
        w.wheel_at(x, y, 800.0);
    }
}

#[test]
fn the_thumbnail_of_the_page_being_read_stays_in_sight() {
    let mut w = window(2000, Panel::Pages);
    let mut store = Store::default();
    for page in [1500, 3, 1999, 1000] {
        w.view_mut().expect("view").go_to(page, None);
        let (seen, _) = thumbs(&mut w, &mut store);
        assert!(seen.contains(&page), "{page}: {seen:?}");
    }
    // Scrolling the panel itself leaves it where the user puts it.
    let (x, y) = (w.panel_rect[0] + 40.0, w.panel_rect[1] + 300.0);
    w.wheel_at(x, y, -40_000.0);
    let (seen, _) = thumbs(&mut w, &mut store);
    assert!(!seen.contains(&1000), "{seen:?}");
}

fn marks(n: usize) -> Vec<OutlineItem> {
    let title = "A long title of a bookmark that takes more than one line of the panel";
    let one = |i: usize, children| OutlineItem {
        title: format!("{i} {title}"),
        target: Some(LinkTarget::Page {
            index: i,
            top: None,
        }),
        children,
        ..Default::default()
    };
    (0..n / 10)
        .map(|c| {
            one(
                c * 10,
                (1..10).map(|k| one(c * 10 + k, Vec::new())).collect(),
            )
        })
        .collect()
}

#[test]
fn wrapped_bookmarks_scroll_to_their_end_at_once() {
    let mut w = window(3000, Panel::Bookmarks);
    w.tabs[w.active].outline = marks(3000);
    w.run_command("bm.expandAll", &Fixed);
    w.run_command("bm27.wrap", &Fixed);
    w.paint(&mut Images::default());
    let tall = |w: &ReaderWindow| w.r15.panel_bar30.expect("bar").1;
    let first = tall(&w);
    let (x, y) = (w.panel_rect[0] + 40.0, w.panel_rect[1] + 300.0);
    w.wheel_at(x, y, 1e7);
    w.paint(&mut Images::default());
    assert!((tall(&w) - first).abs() < 1.0, "{first} {}", tall(&w));
    assert_eq!(w.panel_rows.len(), 3000);
}

#[test]
#[ignore = "timing, printed"]
fn times_of_a_long_document() {
    let ms = |f: &mut dyn FnMut()| {
        let t = Instant::now();
        for _ in 0..10 {
            f();
        }
        t.elapsed().as_secs_f64() * 100.0
    };
    for panel in [Panel::Pages, Panel::Bookmarks] {
        let mut w = window(5000, panel);
        w.tabs[w.active].outline = marks(5000);
        w.run_command("bm.expandAll", &Fixed);
        let mut store = Store::default();
        for wrap in [false, true] {
            if wrap {
                w.run_command("bm27.wrap", &Fixed);
            }
            for at in [0, 2500, 4990] {
                w.view_mut().expect("view").go_to(at, None);
                let p = ms(&mut || w.paint(&mut Images::default()));
                w.handle(Input::Wheel(20.0), &Fixed);
                let q = ms(&mut || {
                    w.prepare(&mut store);
                });
                let h = ms(&mut || {
                    w.handle(Input::Wheel(20.0), &Fixed);
                });
                let m = ms(&mut || {
                    w.handle(Input::Move { x: 700.0, y: 500.0 }, &Fixed);
                });
                println!("{panel:?} wrap {wrap} page {at}: paint {p:.2} prepare {q:.2} wheel {h:.2} move {m:.2} ms");
            }
        }
    }
}
