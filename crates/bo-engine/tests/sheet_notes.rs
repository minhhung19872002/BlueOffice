//! Notes of cells (ECMA-376 Part 1, §18.7.3 `comment`; Part 4, §19.4.2.12 `ClientData`):
//! written, shown, moved, copied, deleted, saved and read back; an untouched one stays byte for
//! byte.
#![allow(clippy::unwrap_used)]

use bo_engine::SheetEngine;
use serde_json::{json, Value};

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

fn book() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("notes.xlsx").unwrap();
    e
}

fn note(e: &mut SheetEngine, (row, col): (u32, u32), text: &str) {
    run(
        e,
        &json!({ "cmd": "setNote", "sheet": 0, "row": row, "col": col, "text": text, "author": "Lan" }),
    );
}

fn notes(e: &mut SheetEngine) -> Vec<Value> {
    let view = json!({ "scrollX": 0.0, "scrollY": 0.0, "width": 1500.0, "height": 1000.0 });
    let all = run(e, &json!({ "cmd": "notes", "sheet": 0, "view": view }));
    all.as_array().unwrap().clone()
}

fn cells(e: &mut SheetEngine) -> Vec<String> {
    (notes(e).iter())
        .map(|n| n["cell"].as_str().unwrap().to_owned())
        .collect()
}

fn reopened(e: &mut SheetEngine, format: &str) -> SheetEngine {
    let saved = e.save(format, 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WRITE_NOTE_SAMPLE") {
        let name = std::thread::current().name().unwrap_or("x").to_owned();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.{format}")),
            &saved,
        )
        .unwrap();
    }
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&saved, &format!("x.{format}")).unwrap();
    back
}

fn vml(e: &mut SheetEngine) -> String {
    let wb = {
        let saved = e.save("xlsx", 0).unwrap();
        bo_xlsx::read_xlsx(&saved).unwrap()
    };
    let part = (wb.opaque.parts.iter()).find(|p| p.name.ends_with(".vml"));
    String::from_utf8(part.unwrap().data.clone()).unwrap()
}

#[test]
fn a_note_is_written_shown_moved_and_undone() {
    let mut e = book();
    note(&mut e, (4, 1), "Lan:\nKiểm tra số này");
    let n = &notes(&mut e)[0];
    assert_eq!((&n["cell"], &n["visible"]), (&json!("B5"), &json!(false)));
    assert_eq!(n["runs"][0]["text"], "Lan:");
    assert_eq!(n["runs"][0]["bold"], true);
    // Right of the cell and a little above it, 115.2 × 70.8 pt on cells of the usual size.
    let (rect, at) = (n["rect"].clone(), n["at"].clone());
    let v = |r: &Value, k: &str| r[k].as_f64().unwrap();
    assert!((v(&rect, "x") - v(&at, "x") - v(&at, "w") - 9.0).abs() < 0.8);
    assert!(v(&rect, "y") < v(&at, "y"));

    run(
        &mut e,
        &json!({ "cmd": "showNotes", "sheet": 0, "at": [4, 1], "visible": true }),
    );
    run(
        &mut e,
        &json!({ "cmd": "moveNote", "sheet": 0, "row": 4, "col": 1, "by": [30.0, 15.0], "size": [12.0, -6.0] }),
    );
    let mut back = reopened(&mut e, "xlsx");
    let moved = notes(&mut back)[0].clone();
    assert_eq!(moved["visible"], true);
    for (k, by) in [("x", 30.0), ("y", 15.0), ("w", 12.0), ("h", -6.0)] {
        let d = v(&moved["rect"], k) - v(&rect, k);
        assert!((d - by).abs() < 0.8, "{k}: {d}");
    }
    assert_eq!(moved["text"], "Lan:\nKiểm tra số này");
    for _ in 0..3 {
        e.undo().unwrap();
    }
    assert_eq!(notes(&mut e).len(), 0);
}

#[test]
fn notes_go_with_their_cells() {
    let mut e = book();
    note(&mut e, (1, 1), "a");
    note(&mut e, (2, 1), "b");
    run(
        &mut e,
        &json!({ "cmd": "copy", "sheet": 0, "range": { "r0": 1, "c0": 1, "r1": 2, "c1": 1 } }),
    );
    run(
        &mut e,
        &json!({ "cmd": "paste", "sheet": 0, "row": 5, "col": 3 }),
    );
    assert_eq!(cells(&mut e), ["B2", "B3", "D6", "D7"]);
    // Cells without notes take those of the target away.
    run(
        &mut e,
        &json!({ "cmd": "copy", "sheet": 0, "range": { "r0": 9, "c0": 9, "r1": 9, "c1": 9 } }),
    );
    run(
        &mut e,
        &json!({ "cmd": "paste", "sheet": 0, "row": 6, "col": 3 }),
    );
    assert_eq!(cells(&mut e), ["B2", "B3", "D6"]);
    run(
        &mut e,
        &json!({ "cmd": "copy", "sheet": 0, "range": { "r0": 1, "c0": 1, "r1": 1, "c1": 1 }, "cut": true }),
    );
    run(
        &mut e,
        &json!({ "cmd": "paste", "sheet": 0, "row": 8, "col": 0 }),
    );
    assert_eq!(cells(&mut e), ["B3", "D6", "A9"]);
    // Every box is beside its cell, in the file too.
    let mut back = reopened(&mut e, "xlsx");
    let (was, now) = (notes(&mut e), notes(&mut back));
    assert_eq!(was, now);
    run(
        &mut e,
        &json!({ "cmd": "deleteNotes", "sheet": 0, "ranges": [{ "r0": 0, "c0": 0, "r1": 5, "c1": 5 }] }),
    );
    assert_eq!(cells(&mut e), ["A9"]);
    e.undo().unwrap();
    assert_eq!(cells(&mut e).len(), 3);
}

#[test]
fn an_untouched_note_keeps_its_drawing() {
    let mut e = book();
    note(&mut e, (1, 1), "a");
    note(&mut e, (5, 2), "b");
    let mut back = reopened(&mut e, "xlsx");
    let was = vml(&mut back);
    // An edit elsewhere, and one of the other note.
    run(
        &mut back,
        &json!({ "cmd": "setInputs", "sheet": 0, "cells": [[0, 0, "1"]] }),
    );
    assert_eq!(vml(&mut back), was);
    run(
        &mut back,
        &json!({ "cmd": "showNotes", "sheet": 0, "at": [5, 2], "visible": true }),
    );
    let now = vml(&mut back);
    let first = |s: &str| s[..s.find("</v:shape>").unwrap()].to_owned();
    assert_eq!(first(&now), first(&was));
    assert_ne!(now, was);
}

#[test]
fn ods_keeps_place_size_and_visibility() {
    let mut e = book();
    note(&mut e, (3, 2), "Lan:\nghi chú");
    run(
        &mut e,
        &json!({ "cmd": "moveNote", "sheet": 0, "row": 3, "col": 2, "by": [24.0, 12.0], "size": [48.0, 6.0] }),
    );
    run(
        &mut e,
        &json!({ "cmd": "showNotes", "sheet": 0, "visible": true }),
    );
    let mut back = reopened(&mut e, "ods");
    let (was, now) = (notes(&mut e).remove(0), notes(&mut back).remove(0));
    assert_eq!(
        (&now["visible"], &now["text"]),
        (&json!(true), &was["text"])
    );
    for k in ["x", "y", "w", "h"] {
        let of = |n: &Value| n["rect"][k].as_f64().unwrap();
        assert!((of(&now) - of(&was)).abs() < 1.5, "{k}");
    }
}

#[test]
fn a_protected_sheet_keeps_its_notes() {
    let mut e = book();
    note(&mut e, (0, 0), "a");
    run(
        &mut e,
        &json!({"cmd": "protectSheet", "sheet": 0, "password": ""}),
    );
    for cmd in [
        json!({ "cmd": "setNote", "sheet": 0, "row": 0, "col": 0, "text": "b" }),
        json!({ "cmd": "deleteNotes", "sheet": 0, "ranges": [{ "r0": 0, "c0": 0, "r1": 0, "c1": 0 }] }),
    ] {
        assert!(e.exec_json(&cmd.to_string()).is_err());
    }
    assert_eq!(notes(&mut e)[0]["text"], "a");
}

/// Written by the reference application: [MS-XLS] §2.4.329 TxO has the runs of the text.
#[test]
fn notes_of_a_binary_workbook_keep_the_look_of_their_text() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/notes.xls");
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "notes.xls").unwrap();
    let looks = |e: &SheetEngine, row, col| -> Vec<(String, bool)> {
        let ws = &e.workbook().unwrap().sheets[0];
        let at = bo_model::sheet::CellRef::new(row, col);
        let c = ws.comments.iter().find(|c| c.cell == at).unwrap();
        (c.text.iter())
            .map(|r| (r.text.clone(), r.font.as_ref().is_some_and(|f| f.bold)))
            .collect()
    };
    let part = |text: &str, bold| (text.to_owned(), bold);
    let coloured = [part("Bold", true), part(" part and colours", false)];
    assert_eq!(looks(&e, 2, 5), coloured);
    let shown = [part("Always shown, moved and sized", true)];
    assert_eq!(looks(&e, 5, 1), shown);
    // And in the file it is saved to.
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "notes.xlsx").unwrap();
    assert_eq!(looks(&back, 2, 5), coloured);
    assert_eq!(looks(&back, 5, 1), shown);
}
