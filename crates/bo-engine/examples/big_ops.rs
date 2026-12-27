//! Times of everyday edits in big files (docs/perf/big-ops.md), one line per step:
//!
//! ```bash
//! cargo run --release -p bo-engine --example big_ops -- book.xlsx | text.docx | deck.pptx
//! cargo run --release -p bo-engine --example big_ops -- repeat 20 book.xlsx
//! cargo run --release -p bo-engine --example big_ops -- edits 200 book.xlsx
//! ```
//!
//! The workbook has a header row, its data in A:J and nothing from K on. `repeat` opens and
//! closes the file, saving it now and then: the memory is watched from outside. `edits` makes
//! random edits in columns B, E and F and rows, compares every cell with a calculation of the
//! whole workbook after each tenth, and saves `book.xlsx.edited.xlsx` for a check from outside.

#![allow(clippy::needless_pass_by_value)]

use bo_engine::{Engine, SheetEngine};
use serde_json::{json, Value};
use std::io::Write as _;
use std::time::Instant;

struct Clock(Instant);

impl Clock {
    fn lap(&mut self, what: &str) {
        println!("{what}\t{:.3}", self.0.elapsed().as_secs_f64());
        let _ = std::io::stdout().flush();
        self.0 = Instant::now();
    }
}

fn checked(answer: &str) {
    let v: Value = serde_json::from_str(answer).expect("json");
    assert!(v.get("error").is_none_or(Value::is_null), "{}", v["error"]);
}

fn open_sheet(bytes: &[u8]) -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(bytes, "book.xlsx").expect("opens");
    e
}

fn sheet(bytes: &[u8]) {
    let mut c = Clock(Instant::now());
    let mut e = open_sheet(bytes);
    c.lap("open");
    e.save("xlsx", 0).expect("saves");
    c.lap("save unchanged");
    e.set_input(0, 1, 4, "7").expect("cell");
    c.lap("first edit");
    let last = e.workbook().and_then(|w| w.sheets[0].used_range());
    let last = last.expect("cells").last.row;
    let run = |e: &mut SheetEngine, v: Value| {
        e.exec_json(&v.to_string()).expect("command");
    };
    let undo = |e: &mut SheetEngine| assert!(e.undo().expect("undo"));
    e.set_input(0, 1, 4, "8").expect("cell");
    c.lap("edit a cell");
    run(&mut e, json!({ "cmd": "calculate" }));
    c.lap("recalculate all");
    e.set_input(0, 1, 10, "=G2*1.1+E2").expect("cell");
    c.lap("type a formula");
    let k = json!({ "r0": 1, "c0": 10, "r1": last, "c1": 10 });
    run(
        &mut e,
        json!({ "cmd": "fillDir", "sheet": 0, "range": k, "dir": "down" }),
    );
    c.lap("fill down");
    undo(&mut e);
    c.lap("undo fill down");
    let all = json!({ "r0": 0, "c0": 0, "r1": last, "c1": 9 });
    let keys = json!([{ "col": 1 }, { "col": 4, "descending": true }]);
    run(
        &mut e,
        json!({ "cmd": "sort", "sheet": 0, "range": all, "hasHeader": true, "keys": keys }),
    );
    c.lap("sort by two columns");
    undo(&mut e);
    c.lap("undo sort");
    run(
        &mut e,
        json!({ "cmd": "toggleFilter", "sheet": 0, "range": all }),
    );
    c.lap("filter on");
    run(
        &mut e,
        json!({ "cmd": "setFilter", "sheet": 0, "col": 1, "filter": { "values": ["Item 7"] } }),
    );
    c.lap("filter one value");
    undo(&mut e);
    c.lap("undo filter");
    for (what, rows, at, delete) in [
        ("insert row 1", true, 0, false),
        ("delete column C", false, 2, true),
    ] {
        e.structural(0, rows, at, 1, delete).expect("structure");
        c.lap(what);
        undo(&mut e);
        c.lap(&format!("undo {what}"));
    }
    e.save("xlsx", 0).expect("saves");
    c.lap("save");
}

fn doc(bytes: &[u8]) {
    let mut c = Clock(Instant::now());
    let mut e = Engine::with_bundled_fonts();
    let pages = e.open(bytes, "text.docx").expect("opens").page_count;
    let _ = e.page_json(0);
    c.lap(&format!("open ({pages} pages)"));
    let run = |e: &mut Engine, v: Value| {
        checked(&e.command_json(&v.to_string()).expect("command"));
    };
    let at = json!({ "p": 0, "o": 0 });
    let start = json!({ "cmd": "setSelection", "selection": { "anchor": at, "focus": at } });
    run(&mut e, start.clone());
    c.lap("caret to the start");
    for what in ["type a letter", "type another"] {
        run(&mut e, json!({ "cmd": "insertText", "text": "x" }));
        let _ = e.page_json(0);
        c.lap(what);
    }
    run(&mut e, json!({ "cmd": "splitParagraph" }));
    let _ = e.page_json(0);
    c.lap("Enter");
    let all = json!({ "cmd": "replaceAll", "query": "ng", "with": "NGX" });
    run(&mut e, all.clone());
    c.lap("replace all");
    run(&mut e, json!({ "cmd": "undo" }));
    c.lap("undo replace all");
    run(&mut e, json!({ "cmd": "setTrackChanges", "on": true }));
    run(&mut e, all);
    c.lap("replace all, tracked");
    run(&mut e, json!({ "cmd": "acceptAllRevisions" }));
    c.lap("accept all");
    run(&mut e, json!({ "cmd": "undo" }));
    c.lap("undo accept all");
    e.save_docx().expect("saves");
    c.lap("save");
}

fn deck(bytes: &[u8]) {
    let mut c = Clock(Instant::now());
    let mut e = Engine::with_bundled_fonts();
    let n = e.open(bytes, "deck.pptx").expect("opens").page_count;
    let _ = e.page_json(0);
    c.lap(&format!("open ({n} slides)"));
    for i in 0..n {
        let _ = e.page_json(i);
    }
    c.lap("draw every slide");
    let run = |e: &mut Engine, v: Value| {
        checked(&e.slide_command_json(&v.to_string()).expect("command"));
    };
    run(&mut e, json!({ "cmd": "insertTextBox", "text": "New" }));
    let _ = e.page_json(0);
    c.lap("text box");
    run(&mut e, json!({ "cmd": "duplicateSlide", "index": 0 }));
    c.lap("duplicate a slide");
    run(
        &mut e,
        json!({ "cmd": "moveSlide", "from": 0, "to": n - 1 }),
    );
    c.lap("move a slide to the end");
    run(&mut e, json!({ "cmd": "undo" }));
    c.lap("undo move");
    run(&mut e, json!({ "cmd": "undo" }));
    c.lap("undo duplicate");
    e.save_pptx().expect("saves");
    c.lap("save");
}

#[allow(clippy::case_sensitive_file_extension_comparisons)] // Files of our own.
fn repeat(times: usize, name: &str, bytes: &[u8]) {
    let mut c = Clock(Instant::now());
    let mut engine = Engine::with_bundled_fonts();
    let mut sheets = SheetEngine::with_bundled_fonts();
    for i in 1..=times {
        if name.ends_with(".xlsx") {
            sheets.open(bytes, name).expect("opens");
            sheets.set_input(0, 1, 4, "7").expect("cell");
            sheets.save("xlsx", 0).expect("saves");
            sheets.new_workbook("empty.xlsx").expect("closes");
        } else {
            engine.open(bytes, name).expect("opens");
            let _ = engine.page_json(0);
            let saved = if name.ends_with(".docx") {
                engine.save_docx()
            } else {
                engine.save_pptx()
            };
            saved.expect("saves");
            engine.new_document("empty.docx").expect("closes");
        }
        c.lap(&format!("round {i}"));
    }
}

fn random_edits(times: u32, name: &str, bytes: &[u8]) {
    let mut e = open_sheet(bytes);
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |n: u32| {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let x = state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33;
        u32::try_from(x % u64::from(n)).expect("small")
    };
    let last = e.workbook().and_then(|w| w.sheets[0].used_range());
    let rows = last.expect("cells").last.row - 10;
    let mut longest = std::time::Duration::ZERO;
    let mut wrong = 0;
    for i in 1..=times {
        let r = 1 + below(rows);
        let (kind, n) = (below(20), below(4000));
        let number = f64::from(n) / 8.0 - 100.0;
        let from = Instant::now();
        match kind {
            0..=12 => {
                let text = match n % 10 {
                    0 => String::new(),
                    1 => "word".into(),
                    _ => number.to_string(),
                };
                e.set_input(0, r, 4 + n % 2, &text).expect("cell");
            }
            13..=15 => {
                let text = format!("Item {}", n % 60);
                e.set_input(0, r, 1, &text).expect("cell");
            }
            16 | 17 => (e.structural(0, true, r, 1 + n % 3, kind == 17)).expect("rows"),
            _ => drop(e.undo().expect("undo")),
        }
        longest = longest.max(from.elapsed());
        if i % 10 == 0 {
            let now = e.workbook().expect("open");
            let mut whole = now.clone();
            bo_sheet::live::LiveCalc::new().rebuild(&mut whole);
            for (a, b) in now.sheets.iter().zip(&whole.sheets) {
                assert_eq!(a.cells.len(), b.cells.len());
                for ((at, x), (_, y)) in a.cells.iter().zip(&b.cells) {
                    if x.value != y.value {
                        wrong += 1;
                        if wrong < 20 {
                            println!("edit {i}: {} {at:?}: {:?}, {:?}", a.name, x.value, y.value);
                        }
                    }
                }
            }
        }
    }
    println!("{times} edits, longest {longest:?}, {wrong} cells differ");
    let out = format!("{name}.edited.xlsx");
    std::fs::write(out, e.save("xlsx", 0).expect("saves")).expect("writes");
}

#[allow(clippy::case_sensitive_file_extension_comparisons)] // Files of our own.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = args.last().expect("a file");
    let bytes = std::fs::read(file).expect("reads");
    if args[0] == "edits" {
        random_edits(args[1].parse().expect("edits"), file, &bytes);
    } else if args[0] == "repeat" {
        repeat(args[1].parse().expect("rounds"), file, &bytes);
    } else if file.ends_with(".xlsx") {
        sheet(&bytes);
    } else if file.ends_with(".docx") {
        doc(&bytes);
    } else {
        deck(&bytes);
    }
}
