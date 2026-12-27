//! Filling a field draws only what it changed: 100 pages of 20 fields, a total on the last.
use crate::reader_tests::Fixed;
use crate::reader_view::PdfStore;
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::ReaderWindow;
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;
use bo_render::PageList;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

/// What was drawn: whole images and parts of them.
#[derive(Default)]
struct Store {
    whole: Vec<usize>,
    bands: Vec<(usize, [u32; 4])>,
    /// Pixels drawn.
    pixels: f64,
    /// The commands of the last list drawn into each image.
    lists: BTreeMap<usize, String>,
}

impl PdfStore for Store {
    fn update(
        &mut self,
        key: usize,
        list: &PageList,
        _: &bo_text::FontManager,
        _: &HashMap<String, Arc<bo_pdfread::Image>>,
        scale: f32,
    ) -> Result<(), String> {
        self.pixels += f64::from(list.width * scale) * f64::from(list.height * scale);
        self.whole.push(key);
        self.lists.insert(key, format!("{:?}", list.commands));
        Ok(())
    }
    fn update_band(
        &mut self,
        key: usize,
        list: &PageList,
        _: &bo_text::FontManager,
        _: &HashMap<String, Arc<bo_pdfread::Image>>,
        _: f32,
        band: [u32; 4],
    ) -> Result<(), String> {
        self.pixels += f64::from(band[2]) * f64::from(band[3]);
        self.bands.push((key, band));
        self.lists.insert(key, format!("{:?}", list.commands));
        Ok(())
    }
    fn remove(&mut self, key: usize) {
        self.lists.remove(&key);
    }
}

const PAGES: usize = 100;
const EACH: usize = 20;

/// Field `p<page>.f<i>` in column `i % 2`; `total` on the last page adds the first two pages.
fn form() -> Vec<u8> {
    let field = |p: usize, i: usize| 4 + PAGES + p * EACH + i;
    let total = 4 + PAGES + PAGES * EACH;
    let last = PAGES - 1;
    let mut objs = Vec::new();
    let all: Vec<String> = (field(0, 0)..=total).map(|n| format!("{n} 0 R")).collect();
    objs.push(format!(
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [{}] /CO [{total} 0 R] \
         /DR << /Font << /Helv 3 0 R >> >> /DA (/Helv 10 Tf 0 g) >> >>",
        all.join(" ")
    ));
    let kids: Vec<String> = (0..PAGES).map(|p| format!("{} 0 R", 4 + p)).collect();
    objs.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {PAGES} >>",
        kids.join(" ")
    ));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for p in 0..PAGES {
        let mut on: Vec<String> = (0..EACH).map(|i| format!("{} 0 R", field(p, i))).collect();
        if p == last {
            on.push(format!("{total} 0 R"));
        }
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Annots [{}] >>",
            on.join(" ")
        ));
    }
    for p in 0..PAGES {
        for i in 0..EACH {
            let (x, y) = (60 + 260 * (i % 2), 700 - 60 * (i / 2));
            objs.push(format!(
                "<< /Subtype /Widget /FT /Tx /T (p{p}.f{i}) /P {} 0 R /Rect [{x} {y} {} {}] >>",
                4 + p,
                x + 200,
                y + 20
            ));
        }
    }
    objs.push(format!(
        "<< /Subtype /Widget /FT /Tx /T (total) /P {} 0 R /Rect [60 40 260 60] /AA << /C << \
         /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array\\(\"p0.f0\", \"p0.f1\", \"p1.f0\"\\)\\);) >> >> >>",
        4 + last
    ));
    let mut out = b"%PDF-1.7\n".to_vec();
    for (i, o) in objs.iter().enumerate() {
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\n%%EOF\n",
            objs.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn window(bytes: Vec<u8>) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "form.pdf", None);
    w
}

fn settle(w: &mut ReaderWindow, store: &mut Store) {
    for _ in 0..50 {
        if !w.prepare(store) {
            break;
        }
    }
    w.paint(&mut Nowhere);
}

fn key(w: &mut ReaderWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
}

/// Type in the first field of the page in view.
fn enter(w: &mut ReaderWindow, name: &str) {
    let v = w.view().expect("view");
    let all = v.doc().form_fields();
    let f = all.iter().find(|f| f.name == name).expect("field");
    let r = v.doc_rect_to_window(f.page, f.rect).expect("in view");
    let (x, y) = (r[0] + 9.0, r[1] + r[3] / 2.0);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn value(w: &ReaderWindow, name: &str) -> String {
    let all = w.view().expect("view").doc().form_fields();
    all.into_iter()
        .find(|f| f.name == name)
        .expect("field")
        .value
}

/// What a page showed between an edit and its undo does not stay on the screen.
#[test]
fn undo_draws_the_page_as_it_was_before() {
    let mut w = window(crate::editor_tests::pdf(1));
    let mut store = Store::default();
    settle(&mut w, &mut store);
    let first = store.lists.clone();
    let v = w.view_mut().expect("view");
    v.doc_mut().delete_objects(0, &[0]).expect("deletes");
    v.invalidate_page(0);
    settle(&mut w, &mut store);
    assert_ne!(store.lists, first);
    assert!(w.view_mut().expect("view").doc_mut().undo());
    w.document_edited37();
    settle(&mut w, &mut store);
    assert_eq!(store.lists, first);
    // A page drawn since the last look is told from others afterwards as before.
    store.whole.clear();
    let v = w.view_mut().expect("view");
    v.doc_mut().set_info("Title", "New").expect("title");
    w.document_edited37();
    settle(&mut w, &mut store);
    assert_eq!(store.whole.len(), 0);
}

#[test]
fn filling_draws_only_the_band_of_the_field() {
    let mut w = window(form());
    let mut store = Store::default();
    settle(&mut w, &mut store);
    let cached = w.view().expect("view").cached_lists();
    enter(&mut w, "p0.f0");
    settle(&mut w, &mut store);
    (store.whole, store.bands) = Default::default();
    w.handle(Input::Text("12".into()), &Fixed);
    key(&mut w, Key::Tab);
    assert_eq!(value(&w, "p0.f0"), "12");
    assert_eq!(value(&w, "total"), "12");
    // Only the pages of the two fields were forgotten.
    assert!(w.view().expect("view").cached_lists() + 1 >= cached);
    settle(&mut w, &mut store);
    assert_eq!(store.whole, Vec::<usize>::new());
    let [(page, band)] = store.bands[..] else {
        panic!("{:?}", store.bands);
    };
    let v = w.view().expect("view");
    let s = v.px_per_pt();
    assert_eq!(page % 100_000, 0);
    let [_, top, _, tall] = band.map(|v| v as f32);
    assert!(
        (top - 72.0 * s).abs() < 4.0 && (tall - 20.0 * s).abs() < 8.0,
        "{band:?}"
    );
    // The picture is the one a fresh look at the document gives.
    let doc = w.view_mut().expect("view").doc_mut();
    let bytes = doc.save().expect("saves");
    let mut again = window(bytes);
    let mut fresh = Store::default();
    settle(&mut again, &mut fresh);
    enter(&mut again, "p0.f1");
    settle(&mut again, &mut fresh);
    assert_eq!(store.lists.values().next(), fresh.lists.values().next());
    // The total far away is drawn with its value when it comes into view.
    w.view_mut().expect("view").go_to(PAGES - 1, None);
    settle(&mut w, &mut store);
    assert!(store.whole.iter().any(|k| k % 100_000 == PAGES - 1));
}

#[test]
#[ignore = "timing, printed"]
fn times_of_filling_a_long_form() {
    let mut w = window(form());
    let mut store = Store::default();
    settle(&mut w, &mut store);
    let (mut fill, mut draw) = (0.0, 0.0);
    enter(&mut w, "p0.f0");
    settle(&mut w, &mut store);
    (store.whole, store.bands, store.pixels) = Default::default();
    let n = 10;
    for i in 0..n {
        w.handle(Input::Text(format!("{i}")), &Fixed);
        let t = Instant::now();
        key(&mut w, Key::Tab);
        fill += t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        settle(&mut w, &mut store);
        draw += t.elapsed().as_secs_f64() * 1000.0;
    }
    let n = f64::from(n);
    let mut part = |what: &str, f: &mut dyn FnMut(&mut PdfDocument)| {
        let t = Instant::now();
        f(w.view_mut().expect("view").doc_mut());
        println!("{what} {:.1} ms,", t.elapsed().as_secs_f64() * 1000.0);
    };
    part("list the fields", &mut |d| drop(d.form_fields()));
    part("tab order", &mut |d| drop(d.fill_order()));
    part("calculate", &mut |d| drop(d.recalculate()));
    part("places", &mut |d| drop(d.filled_places()));
    let f = part_field(w.view().expect("view").doc());
    let doc = w.view_mut().expect("view").doc_mut();
    let t = Instant::now();
    doc.fill_text(&f, "7").expect("fills");
    println!("write {:.1} ms,", t.elapsed().as_secs_f64() * 1000.0);
    println!(
        "fill {:.1} ms, redraw {:.1} ms, whole pages {}, bands {}, {:.0} pixels",
        fill / n,
        draw / n,
        store.whole.len(),
        store.bands.len(),
        store.pixels / n
    );
}

fn part_field(d: &PdfDocument) -> bo_pdfread::FormField {
    let mut all = d.form_fields().into_iter();
    all.find(|f| f.name == "p0.f3").expect("field")
}
