//! Texts with parts in fonts of their own keep them when the cell is edited, formatted, copied,
//! filled, sorted and saved (each case as the reference spreadsheet does it, seen black-box).
use super::*;
use bo_model::sheet::{Font, SheetColor, TextRun};
use serde_json::{json, Value};

const RED: &str = "FFFF0000";

fn font(bold: bool, color: Option<&str>) -> Font {
    Font {
        name: Some("Calibri".into()),
        size: Some(11.0),
        bold,
        color: color.map(|c| SheetColor {
            rgb: Some(c.into()),
            ..SheetColor::default()
        }),
        ..Font::default()
    }
}

fn run(e: &mut SheetEngine, v: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
}

/// "abc " in the font of the cell (blue), "def" bold and red, " ghi" with a font but no colour.
fn text() -> CellValue {
    let part = |t: &str, font: Option<Font>| TextRun {
        text: t.into(),
        font,
    };
    CellValue::RichText(vec![
        part("abc ", None),
        part("def", Some(font(true, Some(RED)))),
        part(" ghi", Some(font(false, None))),
    ])
}

fn engine() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    let blue = json!({ "cmd": "format", "sheet": 0, "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 },
        "patch": { "fontColor": "0000FF" } });
    e.set_input(0, 0, 0, "x").unwrap();
    run(&mut e, &blue);
    let cell = e.wb.as_deref_mut().unwrap().sheets[0]
        .cells
        .get_mut(&(0, 0))
        .unwrap();
    cell.value = text();
    e
}

/// The parts of a text: `b` bold, `i` italic, the colour (`-`: that of the cell), the size.
fn parts(e: &SheetEngine, row: u32, col: u32) -> String {
    match &e.workbook().unwrap().sheets[0]
        .cell(row, col)
        .unwrap()
        .value
    {
        CellValue::RichText(runs) => runs
            .iter()
            .map(|r| {
                let f = r.font.as_ref().map_or("-".to_owned(), |f| {
                    format!(
                        "{}{}{}/{}",
                        if f.bold { "b" } else { "" },
                        if f.italic { "i" } else { "" },
                        f.color
                            .as_ref()
                            .and_then(|c| c.rgb.as_deref())
                            .unwrap_or("auto"),
                        f.size.unwrap_or_default()
                    )
                });
                format!("[{}|{f}]", r.text)
            })
            .collect(),
        CellValue::Text(t) => t.clone(),
        v => format!("{v:?}"),
    }
}

const START: &str = "[abc |-][def|bFFFF0000/11][ ghi|auto/11]";

#[test]
fn the_text_of_an_opened_cell_keeps_the_fonts_of_its_parts() {
    let edit = |input: &str| {
        let mut e = engine();
        run(
            &mut e,
            &json!({ "cmd": "setInputs", "sheet": 0, "cells": [[0, 0, input]], "edited": true }),
        );
        let got = parts(&e, 0, 0);
        assert_eq!(e.cell(0, 0, 0).unwrap().input, input);
        e.undo().unwrap();
        assert_eq!(parts(&e, 0, 0), START);
        got
    };
    assert_eq!(edit("abc def ghi"), START);
    assert_eq!(
        edit("abc def ghiXY"),
        "[abc |-][def|bFFFF0000/11][ ghiXY|auto/11]"
    );
    assert_eq!(
        edit("abc defXY ghi"),
        "[abc |-][defXY|bFFFF0000/11][ ghi|auto/11]"
    );
    assert_eq!(
        edit("abc XYdef ghi"),
        "[abc XY|-][def|bFFFF0000/11][ ghi|auto/11]"
    );
    assert_eq!(
        edit("Đabc def ghi"),
        "[Đabc |-][def|bFFFF0000/11][ ghi|auto/11]"
    );
    assert_eq!(edit("def ghi"), "[def|bFFFF0000/11][ ghi|auto/11]");
    assert_eq!(edit("abc  ghi"), "[abc |-][ ghi|auto/11]");
    assert_eq!(edit("ab hi"), "[ab|-][ hi|auto/11]");
    assert_eq!(edit("abc "), "abc ");
    // Typed anew: the font of the cell.
    let mut e = engine();
    e.set_input(0, 0, 0, "abc def ghi").unwrap();
    assert_eq!(parts(&e, 0, 0), "abc def ghi");
}

#[test]
fn a_font_given_to_the_cell_reaches_every_part_and_leaves_the_rest() {
    let format = |patch: Value| {
        let mut e = engine();
        let range = json!({ "r0": 0, "c0": 0, "r1": 0, "c1": 0 });
        run(
            &mut e,
            &json!({ "cmd": "format", "sheet": 0, "range": range, "patch": patch }),
        );
        let got = parts(&e, 0, 0);
        e.undo().unwrap();
        assert_eq!(parts(&e, 0, 0), START);
        got
    };
    assert_eq!(
        format(json!({ "bold": true })),
        "[abc |-][def|bFFFF0000/11][ ghi|bauto/11]"
    );
    assert_eq!(
        format(json!({ "bold": false })),
        "[abc |-][def|FFFF0000/11][ ghi|auto/11]"
    );
    assert_eq!(
        format(json!({ "fontSize": 20.0, "italic": true })),
        "[abc |-][def|biFFFF0000/20][ ghi|iauto/20]"
    );
    assert_eq!(
        format(json!({ "fontColor": "00FF00" })),
        "[abc |-][def|bFF00FF00/11][ ghi|FF00FF00/11]"
    );
    assert_eq!(
        format(json!({ "wrap": true, "fillColor": "FFFF00" })),
        START
    );
    let mut e = engine();
    run(
        &mut e,
        &json!({ "cmd": "cellStyle", "sheet": 0, "name": "Good",
            "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 } }),
    );
    assert_eq!(parts(&e, 0, 0), "abc def ghi");
}

#[test]
fn copies_fills_sorting_and_saving_keep_the_parts() {
    let mut e = engine();
    let one = json!({ "r0": 0, "c0": 0, "r1": 0, "c1": 0 });
    run(&mut e, &json!({ "cmd": "copy", "sheet": 0, "range": one }));
    run(
        &mut e,
        &json!({ "cmd": "paste", "sheet": 0, "row": 0, "col": 2 }),
    );
    assert_eq!(parts(&e, 0, 2), START);
    run(
        &mut e,
        &json!({ "cmd": "fillDir", "sheet": 0, "dir": "down",
            "range": { "r0": 0, "c0": 0, "r1": 2, "c1": 0 } }),
    );
    assert_eq!(parts(&e, 2, 0), START);
    run(
        &mut e,
        &json!({ "cmd": "autofill", "sheet": 0, "source": one,
            "target": { "r0": 0, "c0": 0, "r1": 0, "c1": 7 } }),
    );
    assert_eq!(parts(&e, 0, 7), START);

    e.set_input(0, 0, 4, "z").unwrap();
    e.set_input(0, 2, 4, "a").unwrap();
    run(&mut e, &json!({ "cmd": "copy", "sheet": 0, "range": one }));
    run(
        &mut e,
        &json!({ "cmd": "paste", "sheet": 0, "row": 1, "col": 4 }),
    );
    e.set_input(0, 0, 4, "zz").unwrap();
    e.set_input(0, 1, 5, "1").unwrap();
    run(
        &mut e,
        &json!({ "cmd": "sort", "sheet": 0, "hasHeader": false, "keys": [{ "col": 4 }],
            "range": { "r0": 0, "c0": 4, "r1": 2, "c1": 5 } }),
    );
    assert_eq!(parts(&e, 0, 4), "a");
    assert_eq!(parts(&e, 1, 4), START);
    run(
        &mut e,
        &json!({ "cmd": "sort", "sheet": 0, "hasHeader": false,
            "keys": [{ "col": 4, "descending": true }],
            "range": { "r0": 0, "c0": 4, "r1": 1, "c1": 5 } }),
    );
    assert_eq!(parts(&e, 0, 4), START, "moved with its row");
    assert_eq!(e.cell(0, 0, 5).unwrap().input, "1");

    e.edit_input(0, 0, 0, "abc def ghi!").unwrap();
    let bytes = e.save("xlsx", 0).unwrap();
    let mut back = SheetEngine::with_bundled_fonts();
    back.open(&bytes, "a.xlsx").unwrap();
    assert_eq!(
        parts(&back, 0, 0),
        "[abc |-][def|bFFFF0000/11][ ghi!|auto/11]"
    );
    assert_eq!(parts(&back, 2, 0), START);
    assert_eq!(parts(&back, 0, 4), START);
}

#[test]
fn a_part_without_a_font_is_blue_and_one_without_a_colour_black() {
    let mut e = engine();
    for paper in [false, true] {
        let mut colors = Vec::new();
        let page = if paper {
            e.print_pages(0).unwrap().remove(0)
        } else {
            e.render(&ViewRequest {
                sheet: 0,
                scroll_x: 0.0,
                scroll_y: 0.0,
                width: 400.0,
                height: 200.0,
            })
            .unwrap()
        };
        for c in page.commands {
            if let bo_render::Command::Glyphs { text, color, .. } = c {
                if ["abc", "def", "ghi"].contains(&text.trim()) {
                    colors.push((text.trim().to_owned(), (color.0, color.1, color.2)));
                }
            }
        }
        assert_eq!(
            colors,
            [
                ("abc".to_owned(), (0, 0, 255)),
                ("def".to_owned(), (255, 0, 0)),
                ("ghi".to_owned(), (0, 0, 0)),
            ],
            "paper {paper}"
        );
    }
}

#[test]
fn zz_time() {
    use std::fmt::Write as _;
    let mut s = String::new();
    for kind in ["plain", "rich", "plain", "rich"] {
        let mut e = engine();
        {
            let ws = &mut e.wb.as_deref_mut().unwrap().sheets[0];
            let style = ws.cell(0, 0).unwrap().style;
            for i in 0..50_000u32 {
                let mut c = Cell::new(if kind == "rich" {
                    text()
                } else {
                    CellValue::Text("abc def ghi".into())
                });
                c.style = style;
                ws.cells.insert((i / 10, i % 10), c);
            }
        }
        let bytes = e.save("xlsx", 0).unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        let t = std::time::Instant::now();
        e.open(&bytes, "a.xlsx").unwrap();
        write!(s, " {kind}: open={}", t.elapsed().as_millis()).unwrap();
        let view = |y: f64| ViewRequest {
            sheet: 0,
            scroll_x: 0.0,
            scroll_y: y,
            width: 1200.0,
            height: 700.0,
        };
        let t = std::time::Instant::now();
        e.render(&view(0.0)).unwrap();
        write!(s, " first={}", t.elapsed().as_millis()).unwrap();
        let t = std::time::Instant::now();
        for i in 0..100 {
            e.render(&view(f64::from(i) * 600.0)).unwrap();
        }
        write!(s, " scroll100={}", t.elapsed().as_millis()).unwrap();
        let t = std::time::Instant::now();
        e.set_input(0, 3, 3, "x").unwrap();
        e.render(&view(0.0)).unwrap();
        write!(s, " type={}", t.elapsed().as_millis()).unwrap();
    }
    panic!("TIMES{s}");
}
