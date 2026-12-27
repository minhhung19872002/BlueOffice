//! Time and memory of opening a big workbook, to compare two builds (`docs/perf/open-perf.md`):
//!
//! ```bash
//! cargo test -p bo-engine --test open_big_sheet -- --ignored --nocapture
//! ```

use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Workbook, Worksheet};
use std::process::Command;
use std::time::Instant;

const FILE: &str = "BO_BIG_SHEET_FILE";
const ROWS: u32 = 300_000;
const COLS: u32 = 10;

/// `VmRSS` / `VmHWM` of this process in MB (Linux only, else 0).
fn memory(key: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            let line = s.lines().find(|l| l.starts_with(key))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        })
        .map_or(0, |kb| kb / 1024)
}

fn workbook() -> Workbook {
    let mut wb = Workbook::new();
    let cell = |r: u32, c: u32| {
        let v = if c < 3 {
            CellValue::Text(format!("T{}", (r + c) % 997))
        } else {
            CellValue::Number(f64::from(r % 1000 + c))
        };
        ((r, c), Cell::new(v))
    };
    wb.sheets = vec![Worksheet {
        name: "Sheet1".into(),
        cells: (0..ROWS)
            .flat_map(|r| (0..COLS).map(move |c| (r, c)))
            .map(|(r, c)| cell(r, c))
            .collect(),
        ..Worksheet::default()
    }];
    wb
}

/// Opens the file in processes of their own, so that writing it does not count.
#[test]
#[ignore = "a measurement; takes a minute in a debug build"]
fn open_three_million_cells() {
    if let Ok(path) = std::env::var(FILE) {
        let bytes = std::fs::read(path).expect("input file");
        let t = Instant::now();
        let mut e = SheetEngine::new();
        let info = e.open(&bytes, "big.xlsx").expect("opens");
        let time = t.elapsed();
        assert_eq!(info.sheets[0].last_row, Some(ROWS - 1));
        println!(
            "OPEN {} cells: {:.2} s, resident {} MB, peak {} MB",
            ROWS * COLS,
            time.as_secs_f64(),
            memory("VmRSS"),
            memory("VmHWM")
        );
        return;
    }
    let path = std::env::temp_dir().join(format!("bo-big-sheet-{}.xlsx", std::process::id()));
    let bytes = bo_xlsx::write_xlsx(&workbook()).expect("writes");
    std::fs::write(&path, bytes).expect("temporary file");
    let exe = std::env::current_exe().expect("this program");
    let ok = (0..3).all(|_| {
        Command::new(&exe)
            .args(["open_three_million_cells", "--ignored", "--nocapture"])
            .env(FILE, &path)
            .status()
            .is_ok_and(|s| s.success())
    });
    let _ = std::fs::remove_file(&path);
    assert!(ok, "a process failed");
}
