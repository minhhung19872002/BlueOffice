//! What a printed sheet has that the screen has not, and the other way round. The expected
//! values were read from pages the desktop spreadsheet exported.
use bo_engine::sheet::SheetEngine;
use bo_render::{Command, Rgba};
use serde_json::{json, Value};

const LONG: &str = "A rather long text that runs over several empty columns";

fn engine(cells: &[(u32, u32, &str)]) -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").expect("workbook");
    for (r, c, v) in cells {
        e.set_input(0, *r, *c, v).expect("cell");
    }
    e
}

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).expect("command")).expect("json")
}

/// Last printed column of the first sheet.
fn last_col(e: &mut SheetEngine) -> u64 {
    let v = run(e, &json!({ "cmd": "pageBreakPreview", "sheet": 0 }));
    v["areas"][0]["c1"].as_u64().expect("c1")
}

fn align(e: &mut SheetEngine, col: u32, key: &str, value: &Value) {
    let ws = json!({ "r0": 0, "c0": col, "r1": 0, "c1": col });
    let format = json!({ key: value });
    run(
        e,
        &json!({ "cmd": "format", "sheet": 0, "range": ws, "patch": format }),
    );
}

#[test]
fn text_over_the_edge_is_printed_whole() {
    let mut e = engine(&[(0, 0, LONG)]);
    assert_eq!(last_col(&mut e), 5, "A1 runs to F");
    // Not where another cell stands beside it.
    e.set_input(0, 0, 1, "x").expect("cell");
    assert_eq!(last_col(&mut e), 1);
    // To the left of its cell, and in lines: no further than the cell.
    let mut e = engine(&[(0, 2, LONG)]);
    align(&mut e, 2, "hAlign", &json!("right"));
    assert_eq!(last_col(&mut e), 2);
    let mut e = engine(&[(0, 0, LONG)]);
    align(&mut e, 0, "wrap", &json!(true));
    assert_eq!(last_col(&mut e), 0);
    // A print area is what is printed.
    let mut e = engine(&[(0, 0, LONG)]);
    let mut wb = e.workbook().expect("workbook").clone();
    wb.sheets[0].print_area = Some("Sheet1!$A$1:$A$3".into());
    e.load(wb, "Book1.xlsx").expect("load");
    assert_eq!(last_col(&mut e), 0);
}

#[test]
fn pages_have_black_grid_lines_and_no_filter_buttons() {
    let mut e = engine(&[(0, 0, "a"), (0, 1, "b"), (1, 0, "1"), (1, 1, "2")]);
    let plain = e.print_job_pages(&[0], None).expect("pages");
    let mut wb = e.workbook().expect("workbook").clone();
    wb.sheets[0].page_setup.print_grid_lines = true;
    wb.sheets[0].auto_filter = Some(bo_model::sheet::AutoFilter {
        range: bo_model::sheet::CellRange::parse("A1:B2").expect("range"),
        ..Default::default()
    });
    e.load(wb, "Book1.xlsx").expect("load");
    let paths = |c: &[Command]| {
        c.iter()
            .filter(|c| matches!(c, Command::Path { .. }))
            .count()
    };
    let pages = e.print_job_pages(&[0], None).expect("pages");
    assert_eq!(paths(&pages[0].commands), paths(&plain[0].commands));
    let black = Rgba(0, 0, 0, 255);
    let lines: Vec<_> = pages[0]
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Line { width, color, .. } => Some((*width, *color)),
            _ => None,
        })
        .collect();
    assert!(lines.len() >= 4, "{lines:?}");
    assert!(lines
        .iter()
        .all(|l| (l.0 - 0.12).abs() < 1e-6 && l.1 == black));
    // The frame around them.
    let frame = |c: &&Command| {
        matches!(c, Command::FillRect { w, h, color, .. }
            if *color == black && (w.min(*h) - 0.96).abs() < 1e-6)
    };
    assert_eq!(pages[0].commands.iter().filter(frame).count(), 4);
    // The page layout view shows the sheet as the screen does.
    let screen = e.page_layout_lists(0, &[0]).expect("layout");
    assert!(paths(&screen[0].1.commands) > paths(&pages[0].commands));
}
