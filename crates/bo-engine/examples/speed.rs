//! Times of layout, key presses and opening in one process, as `name<TAB>milliseconds`
//! lines, to compare two builds on one machine:
//!
//! ```bash
//! cargo run --release -p bo-engine --example speed -- big-1000.docx tests/corpus/doc/r14-05*.docx
//! ```
//!
//! `open` is the package, the model, the whole layout and the first page; `key` one typed
//! character and the page that shows it (median of 60, the deletion is not timed).

#[path = "../tests/support/big_doc.rs"]
mod big_doc;

use bo_engine::{Command, Engine};
use bo_layout::{layout_document, LayoutCache};
use bo_model::{Block, Document};
use std::time::{Duration, Instant};

const ENGLISH: &str = "The administration of the international organisation published \
    recommendations concerning transportation infrastructure, environmental sustainability \
    and the responsibilities of every municipality in the considerable development.";

fn median(mut times: Vec<Duration>) -> f64 {
    times.sort();
    times[times.len() / 2].as_secs_f64() * 1e3
}

fn repeat(n: usize, mut f: impl FnMut() -> Duration) -> f64 {
    median((0..n).map(|_| f()).collect())
}

/// The justified benchmark document in English with automatic hyphenation.
fn hyphenated(paragraphs: usize) -> Document {
    let mut doc = big_doc::big_doc(paragraphs);
    for block in &mut doc.sections[0].blocks {
        if let Block::Paragraph(p) = block {
            p.runs[0] = bo_model::Run::text(ENGLISH, p.runs[0].props.clone());
        }
    }
    doc.hyphenation.auto = true;
    doc
}

fn cold(name: &str, doc: &Document) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fonts = bo_text::FontManager::new();
    fonts.add_fonts_from_dir(&dir);
    layout_document(doc, &mut fonts, &mut LayoutCache::new()).expect("layout");
    let ms = repeat(5, || {
        let t = Instant::now();
        std::hint::black_box(layout_document(doc, &mut fonts, &mut LayoutCache::new()).ok());
        t.elapsed()
    });
    println!("layout {name}\t{ms:.4}");
}

fn key(name: &str, e: &mut Engine, cmd: &Command, undo: &Command) {
    let ms = repeat(60, || {
        let t = Instant::now();
        std::hint::black_box(big_doc::edit_and_fetch_visible(e, cmd.clone()));
        let took = t.elapsed();
        big_doc::edit_and_fetch_visible(e, undo.clone());
        took
    });
    println!("key {name}\t{ms:.4}");
}

fn main() {
    cold("300 pages", &big_doc::big_doc(big_doc::PARAGRAPHS));
    cold("hyphenated", &hyphenated(1500));
    let mut e = big_doc::engine_with_big_doc();
    for (name, cmd, undo) in big_doc::edits() {
        big_doc::prepare(&mut e, name);
        key(&format!("300 pages {name}"), &mut e, &cmd, &undo);
    }
    let mut e = Engine::with_bundled_fonts();
    e.load(hyphenated(1500), "hyphenated.docx").expect("load");
    big_doc::caret_at(&mut e, 700, 40);
    let (typed, undo) = (
        Command::InsertText { text: "a".into() },
        Command::DeleteBackward,
    );
    key("hyphenated", &mut e, &typed, &undo);
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("file");
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        let mut last = None;
        let ms = repeat(3, || {
            let mut e = Engine::with_bundled_fonts();
            let t = Instant::now();
            e.open(&bytes, &name).expect("open");
            std::hint::black_box(e.page_json(0).expect("page"));
            let took = t.elapsed();
            last = Some(e);
            took
        });
        println!("open {name}\t{ms:.4}");
        let mut e = last.expect("opened");
        for para in [2, 9, 40] {
            big_doc::caret_at(&mut e, para, usize::MAX);
            key(&format!("{name} paragraph {para}"), &mut e, &typed, &undo);
        }
    }
}
