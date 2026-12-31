//! Where a table lies on its page, and the edits its dragged lines and handles send
//! (ECMA-376 Part 1, §17.4.48 gridCol, §17.4.81 trHeight).
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use serde_json::{json, Value};

fn cmd(e: &mut Engine, v: &Value) -> Value {
    let r: Value = serde_json::from_str(&e.command_json(&v.to_string()).unwrap()).unwrap();
    assert!(r.get("error").is_none(), "{v}: {:?}", r.get("error"));
    r
}

fn engine() -> Engine {
    let mut e = Engine::with_bundled_fonts();
    e.new_document("a.docx").unwrap();
    cmd(&mut e, &json!({"cmd":"insertText","text":"Trên bảng\n"}));
    cmd(&mut e, &json!({"cmd":"insertTable","rows":3,"cols":3}));
    e
}

fn frame(e: &mut Engine) -> Value {
    cmd(e, &json!({"cmd":"tableFrame","page":0}))["tableFrame"].clone()
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap()
}

fn cell(f: &Value, i: usize) -> [f64; 4] {
    ["x", "y", "w", "h"].map(|k| num(&f["cells"][i][k]))
}

#[test]
fn frame_of_the_caret_or_of_a_point() {
    let mut e = engine();
    let f = frame(&mut e);
    assert_eq!(f["cells"].as_array().unwrap().len(), 9);
    assert_eq!((&f["starts"], &f["ends"]), (&json!(true), &json!(true)));
    assert_eq!(f["row"], 0);
    let [x, y, w, h] = cell(&f, 0);
    assert!((num(&f["text"][0]) - x - num(&f["margins"][0])).abs() < 0.01);
    // The cells fill the grid without gaps.
    assert!((cell(&f, 1)[0] - x - w).abs() < 0.01);
    assert!((cell(&f, 3)[1] - y - h).abs() < 0.01);
    // Out of the table: none for the caret, the table for a point in or beside it.
    cmd(
        &mut e,
        &json!({"cmd":"click","page":0,"x":100,"y":60,"count":1}),
    );
    assert!(frame(&mut e).is_null());
    let mut at = |x: f64, y: f64| {
        cmd(&mut e, &json!({"cmd":"tableFrame","page":0,"x":x,"y":y}))["tableFrame"].clone()
    };
    let last = cell(&f, 8);
    assert_eq!(at(last[0] + 5.0, last[1] + 5.0)["row"], 2);
    assert_eq!(at(x - 10.0, y - 10.0)["row"], 0);
    assert!(at(x + 20.0, last[1] + 200.0).is_null());
}

#[test]
fn lines_and_size_move_as_dragged() {
    let mut e = engine();
    let f = frame(&mut e);
    let edit = |e: &mut Engine, v: Value| {
        cmd(e, &json!({"cmd":"tableEdit","edit":v}));
        frame(e)
    };
    // 20 pt to the right: the columns beside the line share it.
    let g = edit(&mut e, json!({"kind":"columnLine","line":1,"delta":400}));
    assert!((cell(&g, 1)[0] - cell(&f, 1)[0] - 20.0).abs() < 0.1);
    assert!((cell(&g, 2)[0] - cell(&f, 2)[0]).abs() < 0.1);
    // The left edge moves alone.
    let g2 = edit(&mut e, json!({"kind":"columnLine","line":0,"delta":200}));
    assert!((cell(&g2, 0)[0] - cell(&g, 0)[0] - 10.0).abs() < 0.1);
    assert!((cell(&g2, 1)[0] - cell(&g, 1)[0]).abs() < 0.1);
    // A row the caret is not in.
    let g3 = edit(&mut e, json!({"kind":"rowLine","row":1,"height":1000}));
    assert!((cell(&g3, 6)[1] - cell(&g3, 3)[1] - 50.0).abs() < 0.1);
    let total = |f: &Value| {
        let (a, b) = (cell(f, 0), cell(f, 8));
        (b[0] + b[2] - a[0], b[1] + b[3] - a[1])
    };
    let g4 = edit(&mut e, json!({"kind":"resize","width":6000,"height":4000}));
    let (w, h) = total(&g4);
    assert!((w - 300.0).abs() < 0.5, "{w}");
    assert!((h - 200.0).abs() < 0.2, "{h}");
    for _ in 0..4 {
        cmd(&mut e, &json!({"cmd":"undo"}));
    }
    assert_eq!(frame(&mut e)["cells"], f["cells"]);
}

/// §17.4.1 bidiVisual: the first column is on the right; lines count from the left as seen.
#[test]
fn lines_of_a_right_to_left_table_follow_the_mouse() {
    let e = engine();
    let bytes = e.save_docx().unwrap();
    let mut p = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    let xml = String::from_utf8(p.part("/word/document.xml").unwrap().data.clone()).unwrap();
    let at = xml.find("<w:tblW").unwrap();
    let rtl = format!("{}<w:bidiVisual/>{}", &xml[..at], &xml[at..]);
    p.put_part("/word/document.xml", rtl.into_bytes());
    let mut e = Engine::with_bundled_fonts();
    e.open(&p.write().unwrap(), "a.docx").unwrap();
    let first = json!({"anchor":{"p":1,"o":0},"focus":{"p":1,"o":0}});
    cmd(&mut e, &json!({"cmd":"setSelection","selection":first}));
    let f = frame(&mut e);
    assert_eq!(
        (&f["cells"][0]["from"], &f["cells"][0]["to"]),
        (&json!(2), &json!(3))
    );
    assert!(cell(&f, 0)[0] > cell(&f, 1)[0]);
    assert_eq!(f["rtl"], true);
    let mut drag = |line: usize, delta: i32| {
        let edit = json!({"kind":"columnLine","line":line,"delta":delta});
        cmd(&mut e, &json!({"cmd":"tableEdit","edit":edit}));
        frame(&mut e)
    };
    // The outer right edge, 20 pt to the left: only the first column gets narrower.
    let g = drag(3, -400);
    let right = |c: [f64; 4]| c[0] + c[2];
    assert!((right(cell(&g, 0)) - right(cell(&f, 0)) + 20.0).abs() < 0.1);
    assert!((cell(&g, 0)[0] - cell(&f, 0)[0]).abs() < 0.1);
    // The line right of the last column, 10 pt to the right.
    let g2 = drag(1, 200);
    assert!((right(cell(&g2, 2)) - right(cell(&g, 2)) - 10.0).abs() < 0.1);
    assert!((cell(&g2, 2)[0] - cell(&g, 2)[0]).abs() < 0.1);
    // Made narrower it stays at the right margin.
    let edit = json!({"kind":"resize","width":4000,"height":null});
    cmd(&mut e, &json!({"cmd":"tableEdit","edit":edit}));
    let g3 = frame(&mut e);
    assert!((right(cell(&g3, 0)) - right(cell(&g2, 0))).abs() < 0.1);
    assert!((cell(&g3, 2)[0] - right(cell(&g3, 0)) + 200.0).abs() < 0.5);
}

/// Measured on the reference: Backspace deletes the selected table, rows or columns, Delete
/// only empties the cells.
#[test]
fn backspace_deletes_selected_rows_columns_and_tables() {
    let count = |e: &mut Engine| {
        let f = frame(e);
        let cells = f["cells"].as_array().unwrap();
        let max = |k: &str| cells.iter().map(|c| c[k].as_u64().unwrap()).max().unwrap();
        (max("row") + 1, max("to"))
    };
    let select = |e: &mut Engine, part: &str| {
        cmd(
            e,
            &json!({"cmd":"tableEdit","edit":{"kind":"select","part":part}}),
        );
    };
    let mut e = engine();
    let back = json!({"cmd":"deleteBackward"});
    select(&mut e, "table");
    cmd(&mut e, &json!({"cmd":"deleteForward"}));
    assert_eq!(count(&mut e), (3, 3));
    // One cell keeps its place.
    select(&mut e, "cell");
    cmd(&mut e, &back);
    assert_eq!(count(&mut e), (3, 3));
    select(&mut e, "row");
    cmd(&mut e, &back);
    assert_eq!(count(&mut e), (2, 3));
    select(&mut e, "column");
    cmd(&mut e, &back);
    assert_eq!(count(&mut e), (2, 2));
    select(&mut e, "table");
    cmd(&mut e, &back);
    assert!(e.session().unwrap().table_state().is_none());
    cmd(&mut e, &json!({"cmd":"undo"}));
    assert_eq!(count(&mut e), (2, 2));
}

/// Measured on the reference: the Cell Size box shows a row without its borders, as a set
/// height is one (§17.4.81 trHeight).
#[test]
fn shown_row_height_leaves_the_borders_out() {
    let mut e = engine();
    let thin = e.caret_row_height().unwrap();
    let drawn = |e: &mut Engine| cell(&frame(e), 0)[3];
    let before = drawn(&mut e);
    let pen = json!({"style":"single","size":36});
    let edit = json!({"kind":"borders","preset":"all","pen":pen});
    cmd(&mut e, &json!({"cmd":"tableEdit","edit":edit}));
    assert!((drawn(&mut e) - before - 4.0).abs() < 0.1);
    assert_eq!(e.caret_row_height().unwrap(), thin);
}

/// §17.4.15 gridBefore / §17.4.14 gridAfter: a row that starts and ends inside the grid.
#[test]
fn a_row_may_leave_grid_columns_empty() {
    let e = engine();
    let xml_of = |e: &Engine| {
        let p = bo_opc::Package::read(&e.save_docx().unwrap(), &bo_opc::Limits::default()).unwrap();
        String::from_utf8(p.part("/word/document.xml").unwrap().data.clone()).unwrap()
    };
    let xml = xml_of(&e);
    // The second row keeps its middle cell only.
    let row = xml.match_indices("<w:tr>").nth(1).unwrap().0;
    let cells: Vec<usize> = xml[row..]
        .match_indices("<w:tc>")
        .take(3)
        .map(|(i, _)| row + i)
        .collect();
    let end = row + xml[row..].find("</w:tr>").unwrap();
    let skips = "<w:trPr><w:gridBefore w:val=\"1\"/><w:gridAfter w:val=\"1\"/></w:trPr>";
    let cut = format!(
        "{}<w:tr>{skips}{}{}",
        &xml[..row],
        &xml[cells[1]..cells[2]],
        &xml[end..]
    );
    let bytes = e.save_docx().unwrap();
    let mut p = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
    p.put_part("/word/document.xml", cut.into_bytes());
    let mut e = Engine::with_bundled_fonts();
    e.open(&p.write().unwrap(), "a.docx").unwrap();
    let caret = |e: &mut Engine, para: usize| {
        let at = json!({"anchor":{"p":para,"o":0},"focus":{"p":para,"o":0}});
        cmd(e, &json!({"cmd":"setSelection","selection":at}));
    };
    caret(&mut e, 4);
    let f = frame(&mut e);
    assert_eq!(f["cells"].as_array().unwrap().len(), 7);
    assert_eq!(
        (&f["cells"][3]["from"], &f["cells"][3]["to"]),
        (&json!(1), &json!(2))
    );
    assert!((cell(&f, 3)[0] - cell(&f, 1)[0]).abs() < 0.01);
    assert!((cell(&f, 3)[2] - cell(&f, 1)[2]).abs() < 0.01);
    // A column at the left of the table: the row leaves one more empty.
    caret(&mut e, 1);
    cmd(
        &mut e,
        &json!({"cmd":"tableEdit","edit":{"kind":"insertColumn","right":false}}),
    );
    assert!(xml_of(&e).contains("<w:gridBefore w:val=\"2\"/>"));
    // Without it and the old first one it starts at the edge.
    for _ in 0..2 {
        caret(&mut e, 1);
        cmd(
            &mut e,
            &json!({"cmd":"tableEdit","edit":{"kind":"deleteColumn"}}),
        );
    }
    let xml = xml_of(&e);
    assert!(!xml.contains("gridBefore") && xml.contains("<w:gridAfter w:val=\"1\"/>"));
    let f = frame(&mut e);
    assert_eq!(f["cells"].as_array().unwrap().len(), 5);
    assert!((cell(&f, 2)[0] - cell(&f, 0)[0]).abs() < 0.01);
}

#[test]
fn a_block_of_cells_by_the_arrows() {
    let mut e = engine();
    for t in [
        "a11", "a12", "a13", "a21", "a22", "a23", "a31", "a32", "a33",
    ] {
        cmd(&mut e, &json!({"cmd":"insertText","text":t}));
        if t != "a33" {
            cmd(&mut e, &json!({"cmd":"tab"}));
        }
    }
    let f = frame(&mut e);
    let go = |e: &mut Engine, motion: &str, extend: bool| {
        cmd(e, &json!({"cmd":"move","motion":motion,"extend":extend}))
    };
    // Up and down stay in the column.
    assert_eq!(go(&mut e, "up", false)["selection"]["focus"]["p"], 6);
    assert_eq!(go(&mut e, "up", false)["selection"]["focus"]["p"], 3);
    assert_eq!(go(&mut e, "down", false)["selection"]["focus"]["p"], 6);
    // The block a22, a23, a32, a33, each filled to its edges.
    go(&mut e, "down", true);
    let r = go(&mut e, "left", true);
    let filled: Vec<[f64; 4]> = (r["rects"].as_array().unwrap().iter())
        .map(|r| ["x", "y", "w", "h"].map(|k| num(&r[k])))
        .collect();
    assert_eq!(filled, [4, 5, 7, 8].map(|i| cell(&f, i)));
    assert_eq!(r["format"]["table"]["multiCell"], true);
    // A copy has the block only; the format goes to its cells only.
    let clip = cmd(&mut e, &json!({"cmd":"copy"}))["clip"]["text"].clone();
    let text = clip.as_str().unwrap();
    assert!(text.contains("a22") && !text.contains("a31"), "{text}");
    let r = cmd(
        &mut e,
        &json!({"cmd":"formatText","format":{"kind":"bold"}}),
    );
    assert_eq!(r["format"]["bold"], true);
    assert_eq!(r["rects"].as_array().unwrap().len(), 4);
    go(&mut e, "left", false);
    let r = go(&mut e, "down", false);
    let r = (
        r["format"]["bold"].clone(),
        go(&mut e, "left", false)["format"]["bold"].clone(),
    );
    assert_eq!(r, (json!(true), json!(false)));
}
