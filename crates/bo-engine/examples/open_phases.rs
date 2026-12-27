//! Where the time and the heap of opening a workbook full of formulas go
//! (docs/perf/open-perf.md):
//!
//! ```bash
//! cargo run --release -p bo-engine --example open_phases -- book.xlsx
//! ```
//!
//! Each line is one step on its own: its time, the heap it leaves and its number of
//! allocations.

use bo_engine::SheetEngine;
use bo_model::sheet::{CellValue, Workbook};
use bo_sheet::live::LiveCalc;
use stats_alloc::{StatsAlloc, INSTRUMENTED_SYSTEM};
use std::alloc::System;
use std::time::Instant;

#[global_allocator]
static HEAP: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

const MB: f64 = 1_048_576.0;

/// Heap in use, in bytes, and the number of allocations so far.
fn heap() -> (f64, usize) {
    let s = HEAP.stats();
    let used = s.bytes_allocated as f64 - s.bytes_deallocated as f64;
    (used, s.allocations)
}

fn step<T>(what: &str, f: impl FnOnce() -> T) -> T {
    let (before, count) = heap();
    let t = Instant::now();
    let out = f();
    let time = t.elapsed().as_secs_f64();
    let (after, all) = heap();
    println!(
        "{what:<34} {time:>7.3} s  left {:>7.1} MB  {:>9} allocations",
        (after - before) / MB,
        all - count
    );
    out
}

fn formulas(wb: &Workbook) -> impl Iterator<Item = (usize, u32, u32, &str, &CellValue)> {
    wb.sheets.iter().enumerate().flat_map(|(s, ws)| {
        ws.cells.iter().filter_map(move |(&(r, c), cell)| {
            let f = cell.formula.as_ref()?;
            Some((s, r, c, f.text.as_str(), &cell.value))
        })
    })
}

fn main() {
    for file in std::env::args().skip(1) {
        let bytes = std::fs::read(&file).expect("input file");
        println!("{file}");
        let mut wb = step("read the file", || {
            bo_xlsx::read_xlsx(&bytes).expect("reads")
        });
        let n = formulas(&wb).count();
        println!("{n} formulas");
        let parsed = step("parse every formula, keep the trees", || {
            formulas(&wb)
                .filter_map(|(_, _, _, text, _)| bo_formula::parse(text).ok())
                .collect::<Vec<_>>()
        });
        step("free the trees", || drop(parsed));
        let names: Vec<&str> = wb.sheets.iter().map(|s| s.name.as_str()).collect();
        let fw = step("parse and register, no constants", || {
            let mut fw = bo_formula::Workbook::with_sheets(&names);
            for (s, r, c, text, _) in formulas(&wb) {
                let _ = fw.load_formula(s, r, c, text, Some(bo_formula::Value::Number(0.0)));
            }
            fw
        });
        step("free that engine", || drop(fw));
        let mut live = LiveCalc::new();
        step("LiveCalc::rebuild_from_file", || {
            live.rebuild_from_file(&mut wb);
        });
        println!("{} evaluations", live.last_evaluations());
        for what in ["first edit of A1", "second edit of A1"] {
            step(what, || {
                if let Some(cell) = wb.sheets[0].cells.get_mut(&(0, 0)) {
                    cell.value = CellValue::Number(what.len() as f64);
                }
                live.update(&mut wb, 0, &[(0, 0)]);
            });
        }
        step("LiveCalc::rebuild (calculate all)", || {
            live.rebuild(&mut wb);
        });
        drop((live, wb));
        let mut e = SheetEngine::new();
        step("SheetEngine::open", || {
            e.open(&bytes, &file).expect("opens")
        });
    }
}
