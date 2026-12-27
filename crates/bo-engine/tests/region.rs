//! Numbers follow the region of the user (a process-wide setting: a test program of its own).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::{set_region, Engine, Region, SheetEngine};
use serde_json::{json, Value};

fn region(language: &str, decimal: &str, thousands: &str, short_date: &str) {
    set_region(&Region {
        language: language.into(),
        decimal: Some(decimal.into()),
        thousands: Some(thousands.into()),
        // Windows gives both American English and Vietnamese a comma here.
        list: Some(",".into()),
        short_date: Some(short_date.into()),
        ..Region::default()
    });
}

fn workbook() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    e
}

fn shown(e: &SheetEngine, row: u32) -> String {
    e.cell(0, row, 0).unwrap().display
}

/// What a cell shows, and its formula bar text, typed into another cell give the same value;
/// typed formulas and CSV text use the same signs; the file does not.
fn the_sheet_reads_what_it_writes(decimal: char, number: &str, formula: &str, csv: &str) {
    it_reads_what_it_writes(None, decimal, number, formula, csv);
}

fn it_reads_what_it_writes(
    own: Option<&Value>,
    decimal: char,
    number: &str,
    formula: &str,
    csv: &str,
) {
    let set = |e: &mut SheetEngine, language: &str| -> Value {
        let mut cmd = json!({"cmd": "setUiLanguage", "language": language, "numbers": true});
        if let Some(own) = own {
            cmd["separators"] = own.clone();
        }
        serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
    };
    let mut e = workbook();
    // The interface speaks the other language: only names follow it.
    let ui = if decimal == ',' { "en-US" } else { "vi-VN" };
    let answer = set(&mut e, ui);
    assert_eq!(answer["decimal"], decimal.to_string());

    e.set_input(0, 0, 0, number).unwrap();
    let typed = e.cell(0, 0, 0).unwrap();
    assert_eq!(typed.display, number);
    e.set_input(0, 1, 0, &typed.display).unwrap();
    e.set_input(0, 2, 0, &typed.input).unwrap();
    e.set_input(0, 3, 0, "=AND(A1=A2,A2=A3)").unwrap();
    assert_eq!(shown(&e, 3), "TRUE", "{} / {}", typed.display, typed.input);

    // Text pasted or dropped into the sheet is read as typed text is.
    e.exec_json(
        &json!({"cmd": "setInputs", "sheet": 0, "pasted": true,
                "cells": [[10, 0, number], [11, 0, "=A11=A1"]]})
        .to_string(),
    )
    .unwrap();
    assert_eq!(shown(&e, 11), "TRUE", "pasted {number}");

    // A date too: day and month keep their places.
    e.set_input(0, 4, 0, "=DATE(2026,2,3)").unwrap();
    let date = shown(&e, 4);
    e.set_input(0, 5, 0, &date).unwrap();
    e.set_input(0, 6, 0, "=A5=A6").unwrap();
    assert_eq!(shown(&e, 6), "TRUE", "{date}");

    e.set_input(0, 7, 0, formula).unwrap();
    let rounded = format!("1{decimal}3");
    assert_eq!(shown(&e, 7), rounded);

    // CSV text written by this region is read by it, and nothing in the file is regional.
    let mut out = workbook();
    set(&mut out, ui);
    out.set_input(0, 0, 0, number).unwrap();
    out.set_input(0, 0, 1, "x").unwrap();
    let text = String::from_utf8(out.save("csv", 0).unwrap()).unwrap();
    assert_eq!(text.trim_start_matches('\u{feff}').trim_end(), csv);
    let xlsx = out.save("xlsx", 0).unwrap();
    let mut again = SheetEngine::with_bundled_fonts();
    set(&mut again, ui);
    for (bytes, name) in [(text.into_bytes(), "a.csv"), (xlsx, "a.xlsx")] {
        again.open(&bytes, name).unwrap();
        again.set_input(0, 1, 0, "=A1*2=2469").unwrap();
        assert_eq!(shown(&again, 1), "TRUE", "{name}");
    }
}

/// The first page of a document and the slide of a deck, each with a chart of broken numbers.
fn charts() -> (String, String) {
    let chart = json!({
        "cmd": "insertChart", "kind": "column",
        "data": {"categories": ["Q1", "Q2"], "series": [{"name": "A", "values": [0.5, 1.5]}]},
    })
    .to_string();
    let mut doc = Engine::with_bundled_fonts();
    doc.open(b"Text", "new.txt").unwrap();
    doc.command_json(&chart).unwrap();
    let mut deck = Engine::with_bundled_fonts();
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-text-bullets.pptx");
    deck.open(&std::fs::read(file).unwrap(), "deck.pptx")
        .unwrap();
    deck.slide_command_json(&chart).unwrap();
    let slide = serde_json::to_string(deck.refresh_slide(0).unwrap()).unwrap();
    (doc.page_json(0).unwrap(), slide)
}

#[test]
fn numbers_follow_the_region_everywhere() {
    // No region: the fixed setting of servers and tests (decimal comma).
    let fixed = charts();

    region("en-US", ".", ",", "M/d/yyyy");
    the_sheet_reads_what_it_writes('.', "1,234.50", "=ROUND(1.25,1)", "1234.5,x");
    let point = charts();
    assert_ne!(point.0, fixed.0, "charts of documents");
    assert_ne!(point.1, fixed.1, "charts of slides");

    region("vi-VN", ",", ".", "dd/MM/yyyy");
    the_sheet_reads_what_it_writes(',', "1.234,50", "=ROUND(1,25;1)", "1234,5;x");
    assert_eq!(charts(), fixed);

    // American English with the person's own signs: the signs count, not the region's name.
    region("en-US", ",", ".", "M/d/yyyy");
    the_sheet_reads_what_it_writes(',', "1.234,50", "=ROUND(1,25;1)", "1234,5;x");
    assert_eq!(charts(), fixed);

    // Own separators in a region that has others, and back.
    region("en-US", ".", ",", "M/d/yyyy");
    let own = json!({"decimal": ",", "thousands": "."});
    it_reads_what_it_writes(Some(&own), ',', "1.234,50", "=ROUND(1,25;1)", "1234,5;x");
    the_sheet_reads_what_it_writes('.', "1,234.50", "=ROUND(1.25,1)", "1234.5,x");
}
