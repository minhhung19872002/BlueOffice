//! Opening big files, one measurement per process (docs/perf/2026-12-26-cloud.md):
//!
//! ```bash
//! cargo run --release -p bo-engine --example open_perf -- gen10m out/ten-million.xlsx
//! cargo run --release -p bo-engine --example open_perf -- open out/ten-million.xlsx
//! cargo run --release -p bo-engine --example open_perf -- read out/ten-million.xlsx
//! cargo run --release -p bo-engine --example open_perf -- hash tests/corpus/sheet/*.xlsx
//! ```
//!
//! `open` goes through the engine, `read` only through the format reader; both print the
//! time and, on Linux, the resident memory left and at its peak. `hash` prints a hash of
//! the model and of the saved file, to compare two builds.

use bo_engine::{Engine, SheetEngine};
use bo_model::sheet::{Cell, CellValue, Workbook, Worksheet, MAX_ROWS};
use std::hash::Hasher;
use std::time::Instant;

/// `VmRSS` / `VmHWM` of this process in MB (Linux only).
fn memory(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            let line = s.lines().find(|l| l.starts_with(key))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(0, |kb| kb / 1024)
}

fn report(what: &str, t: Instant) {
    println!(
        "{what}: {:.3} s, resident {} MB, peak {} MB",
        t.elapsed().as_secs_f64(),
        memory("VmRSS"),
        memory("VmHWM")
    );
}

/// The workbook of `tests/sheet_limits.rs`: 1 048 576 rows × 10 columns, 3 of them text.
fn ten_million() -> Workbook {
    let mut wb = Workbook::new();
    wb.sheets = vec![Worksheet {
        name: "Sheet1".into(),
        cells: (0..MAX_ROWS)
            .flat_map(|r| {
                (0..10u32).map(move |c| {
                    let v = if c < 3 {
                        CellValue::Text(format!("T{}", (r + c) % 997))
                    } else {
                        CellValue::Number(f64::from(r % 1000 + c))
                    };
                    ((r, c), Cell::new(v))
                })
            })
            .collect(),
        ..Worksheet::default()
    }];
    wb
}

/// Feeds formatted text to a hasher without building it.
struct Text(std::collections::hash_map::DefaultHasher);

impl std::fmt::Write for Text {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        self.0.write(s.as_bytes());
        Ok(())
    }
}

fn hash(value: &impl std::fmt::Debug) -> u64 {
    use std::fmt::Write as _;
    let mut h = Text(std::collections::hash_map::DefaultHasher::new());
    let _ = write!(h, "{value:?}");
    h.0.finish()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, files) = args.split_first().expect("gen10m | open | read | hash");
    for file in files {
        let ext = file.rsplit('.').next().unwrap_or_default();
        if cmd == "gen10m" {
            let bytes = bo_xlsx::write_xlsx(&ten_million()).expect("writes");
            std::fs::write(file, bytes).expect("output file");
            continue;
        }
        let bytes = std::fs::read(file).expect("input file");
        let t = Instant::now();
        match (cmd.as_str(), ext) {
            ("open", "xlsx") => {
                let mut e = SheetEngine::new();
                e.open(&bytes, file).expect("opens");
                report("open", t);
            }
            ("open", _) => {
                let mut e = Engine::with_bundled_fonts();
                let t = Instant::now();
                let pages = e.open(&bytes, file).expect("opens").page_count;
                report(&format!("open ({pages} pages)"), t);
            }
            ("read", "xlsx") => {
                let wb = bo_xlsx::read_xlsx(&bytes).expect("reads");
                report("read", t);
                std::hint::black_box(&wb);
            }
            ("read", "pptx") => {
                let p = bo_pptx::read_pptx(&bytes).expect("reads");
                report("read", t);
                std::hint::black_box(&p);
            }
            ("read", _) => {
                let d = bo_docx::read_docx(&bytes).expect("reads");
                report("read", t);
                std::hint::black_box(&d);
            }
            ("hash", "xlsx") => {
                let Ok(wb) = bo_xlsx::read_xlsx(&bytes) else {
                    println!("{file} unreadable");
                    continue;
                };
                let saved = bo_xlsx::write_xlsx(&wb).expect("writes");
                println!("{file} {:x} {:x}", hash(&wb), hash(&saved));
            }
            ("hash", "pptx") => {
                let Ok(p) = bo_pptx::read_pptx(&bytes) else {
                    println!("{file} unreadable");
                    continue;
                };
                println!("{file} {:x}", hash(&p));
            }
            ("hash", _) => {
                let Ok(d) = bo_docx::read_docx(&bytes) else {
                    println!("{file} unreadable");
                    continue;
                };
                println!("{file} {:x}", hash(&d));
            }
            _ => panic!("unknown command {cmd}"),
        }
    }
}
