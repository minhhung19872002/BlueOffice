//! What a recovery copy of a workbook costs the person at the keyboard (docs/perf):
//!
//! ```bash
//! cargo run --release -p bo-engine --example later_save -- held|shared|edited book.xlsx
//! ```
//!
//! `held`: the engine waits for the writing; `shared`: it goes on and nothing is changed
//! meanwhile; `edited`: a cell is changed meanwhile, so the cells are copied. One line per step
//! in seconds; the peak of the memory is read from outside while the last line waits.

use bo_engine::SheetEngine;
use std::time::{Duration, Instant};

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(how), Some(path)) = (args.next(), args.next()) else {
        eprintln!("later_save held|shared|edited book.xlsx");
        return;
    };
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).expect("file"), "book.xlsx")
        .expect("opens");
    e.set_input(0, 1, 4, "7").expect("cell");
    e.set_input(0, 1, 4, "8").expect("cell");
    let lap = |what: &str, t: Instant| println!("{what}\t{:.3}", t.elapsed().as_secs_f64());
    for round in 0..3 {
        let t = Instant::now();
        if how == "held" {
            e.save("xlsx", 0).expect("saved");
            lap("engine waits", t);
            continue;
        }
        let later = e.save_later().expect("open");
        lap("engine waits", t);
        let writing = std::thread::spawn(move || {
            let t = Instant::now();
            later.write(false).expect("written");
            t.elapsed()
        });
        std::thread::sleep(Duration::from_millis(100));
        if how == "edited" {
            for what in ["edit meanwhile", "next edit"] {
                let t = Instant::now();
                e.set_input(0, 1, 4, &round.to_string()).expect("cell");
                lap(what, t);
            }
        }
        let took = writing.join().expect("thread");
        println!("written on the side\t{:.3}", took.as_secs_f64());
    }
    println!("done");
    std::thread::sleep(Duration::from_secs(4));
}
