//! Where the time of turning a page goes: turn39 <file.pdf>
use bo_pdfread::PdfDocument;
use bo_ui::{EditorWindow, Input};
use std::time::Instant;
struct M;
impl bo_ui::TextMeasure for M {
    fn measure(&self, t: &str, s: bo_ui::TextStyle) -> (f32, f32) { (t.len() as f32 * s.size * 0.5, s.size * 1.3) }
}
fn ms(what: &str, t: Instant) { println!("{what}: {:.1} ms", t.elapsed().as_secs_f64() * 1000.0); }
fn main() {
    let f = std::env::args().nth(1).expect("file");
    let t = Instant::now();
    let mut d = PdfDocument::open(std::fs::read(&f).expect("read"), bo_pdfread::standard_fonts()).expect("pdf");
    ms("open", t);
    for k in 0..3 {
        println!("-- document {k}");
        let t = Instant::now(); d.rotate_pages(&[5], 1).expect("turn"); ms("rotate", t);
        let t = Instant::now(); let o = d.outline(); ms("outline", t); std::hint::black_box(&o);
        let t = Instant::now(); let s = d.same_pages(&[1,2,3,4,6,7,8,9,10]); ms("same", t); println!("{}", s.len());
        let t = Instant::now(); for i in 0..d.page_count() { std::hint::black_box(d.page_info(i)); } ms("infos", t);
        let t = Instant::now(); std::hint::black_box(d.keeps_deleted()); ms("keeps", t);
        let t = Instant::now(); std::hint::black_box(d.form_fields().len()); ms("fields", t);
        let t = Instant::now(); std::hint::black_box(d.doc_info()); ms("info", t);
        let t = Instant::now(); std::hint::black_box(d.layers().len()); ms("layers", t);
    }
    let t = Instant::now(); d.undo(); ms("undo", t);
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &M);
    w.handle(Input::Resize { width: 1500.0, height: 1100.0 }, &M);
    let t = Instant::now(); w.open(d, "x.pdf", None); ms("window open", t);
    for k in 0..3 {
        println!("-- window {k}");
        let t = Instant::now(); w.view_mut().expect("v").doc_mut().rotate_pages(&[5], 1).expect("turn"); ms("rotate", t);
        let t = Instant::now(); w.run("org.rotateRight", &M); ms("run", t);
        let t = Instant::now(); w.handle(Input::Move { x: 700.0, y: 500.0 + k as f32 }, &M); ms("move", t);
        let t = Instant::now(); w.run("nothing", &M); ms("nothing", t);
    }
}
