//! Auto-fit widths, the first width that shows "####" and the heights of wrapped rows against
//! those of the reference spreadsheet (`tests/data/sheet_fit.tsv`, measured black-box).
use super::*;
use serde_json::json;
use std::collections::BTreeMap;

const PX: f64 = 0.6;
const FACTS: &str = include_str!("../../tests/data/sheet_fit.tsv");

fn px(pt: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    let n = (pt / PX).round() as i64;
    n
}

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, c: serde_json::Value) {
    e.exec_json(&c.to_string()).expect("command");
}

/// Puts `text` into a cell in the font of `f`, wrapped or as the look of a number.
fn put(e: &mut SheetEngine, row: usize, col: usize, f: &[&str], text: &str) {
    let number = f[0] == "num";
    let fmt = if number {
        format!("\"{text}\"")
    } else {
        "@".into()
    };
    let size: f64 = f[2].parse().unwrap();
    run(
        e,
        json!({ "cmd": "format", "sheet": 0,
            "range": { "r0": row, "c0": col, "r1": row, "c1": col },
            "patch": { "numFmt": fmt, "fontName": f[1], "fontSize": size, "wrap": f[0] == "wrap" } }),
    );
    let (row, col) = (u32::try_from(row).unwrap(), u32::try_from(col).unwrap());
    e.set_input(0, row, col, if number { "1" } else { text })
        .unwrap();
}

fn hashes(e: &mut SheetEngine, col: usize, width: i64) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let size = width as f64 * PX;
    run(
        e,
        json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": col, "last": col, "size": size }),
    );
    let x = e.geometry(0).unwrap().col_x(u32::try_from(col).unwrap());
    let page = e
        .render(&ViewRequest {
            sheet: 0,
            scroll_x: x,
            scroll_y: 0.0,
            width: size + 30.0,
            height: 40.0,
        })
        .unwrap();
    page.commands
        .iter()
        .any(|c| matches!(c, bo_render::Command::Glyphs { text, .. } if text.starts_with('#')))
}

/// Differences to the reference in pixels, by kind of fact and font.
fn differences() -> BTreeMap<String, Vec<i64>> {
    let mut out: BTreeMap<String, Vec<i64>> = BTreeMap::new();
    let facts: Vec<Vec<&str>> = FACTS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    e.set_display_scale(Some(1.0 / PX));
    for (i, f) in facts.iter().enumerate() {
        // Wrapped texts have a row of their own each.
        let row = if f[0] == "wrap" { i } else { 0 };
        put(&mut e, row, i, f, f[f.len() - 1]);
        if f[0] == "wrap" {
            let size = f[3].parse::<f64>().unwrap() * PX;
            run(
                &mut e,
                json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": i, "last": i, "size": size }),
            );
        }
        let wrap = f[0] == "wrap";
        run(
            &mut e,
            json!({ "cmd": "autofit", "sheet": 0, "rows": wrap, "first": i, "last": i }),
        );
    }
    for (i, f) in facts.iter().enumerate() {
        let n = u32::try_from(i).unwrap();
        let g = e.geometry(0).unwrap();
        let (w, h) = (px(g.col_width(n)), px(g.row_height(n)));
        let mut add = |kind: &str, d: i64| {
            out.entry(format!("{kind} {} {}", f[1], f[2]))
                .or_default()
                .push(d);
        };
        let want = |k: usize| f[k].parse::<i64>().unwrap();
        match f[0] {
            "wrap" => add("wrapped row", h - want(4)),
            "fit" => add("text column", w - want(3)),
            _ => {
                add("number column", w - want(3));
                let mut last = w;
                while last > 5 && !hashes(&mut e, i, last - 1) {
                    last -= 1;
                }
                add("hashes", last - want(4));
            }
        }
    }
    out
}

/// Exactly the reference's sizes with fonts whose widths are known to the pixel (Liberation Sans
/// for Arial, Carlito for Calibri at these sizes) but for a few letters, most of them at the 23
/// pixels of 14 points; Tinos only comes near to Times New Roman.
#[test]
fn sizes_fitted_to_the_text_are_those_of_the_reference() {
    let mut wrong = Vec::new();
    for (k, v) in differences() {
        let same = v.iter().filter(|d| **d == 0).count();
        let (lo, hi) = (v.iter().min().unwrap(), v.iter().max().unwrap());
        println!("{k:<34} same {same:>3}/{:<3} {lo}..{hi}", v.len());
        if !k.contains("Times") && same * 100 < v.len() * if k.ends_with("14") { 75 } else { 94 } {
            wrong.push(k);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A width chosen on a screen is shown there as it was chosen, also at 120 dpi.
#[test]
fn a_fit_comes_back_to_the_pixel() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    e.set_display_scale(Some(1.0 / PX));
    for width in 20..160 {
        #[allow(clippy::cast_precision_loss)]
        let size = width as f64 * PX;
        run(
            &mut e,
            json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 2, "last": 2, "size": size }),
        );
        assert_eq!(px(e.geometry(0).unwrap().col_width(2)), width);
    }
}

/// A row follows its text in the web editor as well: when the file is opened, edited and undone,
/// also where the file has a fitted height; a height somebody set stays. Heights read from the
/// reference at 120 dpi: 43.2 pt for three lines of Calibri 11, 57.6 for four, 14.4 for one.
#[test]
fn rows_grow_and_shrink_with_the_lines_of_their_cells() {
    use bo_model::sheet::{CellXf, RowInfo};
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    {
        let wb = e.wb.as_deref_mut().unwrap();
        let mut xf = CellXf::default();
        xf.alignment.get_or_insert_with(Default::default).wrap_text = true;
        let wrap = wb.styles.add_xf(xf);
        let ws = &mut wb.sheets[0];
        let dy = || vec![("x14ac:dyDescent".to_owned(), "0.3".to_owned())];
        ws.format.attrs = dy();
        for (r, row) in [(0, None), (1, Some((43.2, false))), (2, Some((15.0, true)))] {
            let cell = bo_model::sheet::Cell {
                value: bo_model::sheet::CellValue::Text("a\nb\nc".into()),
                style: wrap,
                ..bo_model::sheet::Cell::default()
            };
            ws.cells.insert((r, 0), cell);
            if let Some((height, custom_height)) = row {
                let info = RowInfo {
                    height: Some(height),
                    custom_height,
                    attrs: dy(),
                    ..RowInfo::default()
                };
                ws.rows.insert(r, info);
            }
        }
    }
    e.set_screen_scale(Some(120.0 / 72.0));
    let heights = |e: &mut SheetEngine| -> Vec<f64> {
        let g = e.geometry(0).unwrap();
        (0..4)
            .map(|r| (g.row_height(r) * 100.0).round() / 100.0)
            .collect()
    };
    assert_eq!(heights(&mut e), [43.2, 43.2, 15.0, 14.4]);
    for r in 0..3 {
        e.set_input(0, r, 0, "a\nb\nc\nd").unwrap();
    }
    assert_eq!(heights(&mut e), [57.6, 57.6, 15.0, 14.4]);
    e.set_input(0, 1, 0, "a").unwrap();
    // A line break makes a cell wrap.
    e.set_input(0, 3, 0, "a\nb").unwrap();
    assert_eq!(heights(&mut e), [57.6, 14.4, 15.0, 28.8]);
    e.undo().unwrap();
    e.undo().unwrap();
    assert_eq!(heights(&mut e), [57.6, 57.6, 15.0, 14.4]);
}

/// Rows are fitted for the screen only: opening a file and looking at it neither changes the
/// workbook nor writes heights.
#[test]
fn fitted_rows_are_not_a_change_of_the_file() {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    e.set_input(0, 1, 0, "a\nb\nc").unwrap();
    let file = e.save("xlsx", 0).unwrap();
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&file, "Book1.xlsx").unwrap();
    e.set_screen_scale(Some(120.0 / 72.0));
    let high = e.geometry(0).unwrap().row_height(1);
    assert!((high - 43.2).abs() < 0.01, "{high}");
    assert!(!e.info().unwrap().can_undo);
    let pkg =
        bo_opc::Package::read(&e.save("xlsx", 0).unwrap(), &bo_opc::Limits::default()).unwrap();
    let sheet = &pkg.part("/xl/worksheets/sheet1.xml").unwrap().data;
    let sheet = String::from_utf8_lossy(sheet);
    assert!(sheet.contains("<row r=\"2\""), "{sheet}");
    assert!(!sheet.contains(" ht="), "{sheet}");
}

/// A row has as many lines as its text has on the screen, whatever the scale of the screen is;
/// the lines are counted in what is drawn. On paper a word that just fits, in whole pixels or in
/// whole dots, can stand on another line: one line more or less.
#[test]
fn fitted_lines_are_those_drawn_on_the_screen_and_in_print() {
    use bo_render::{Command, PageList};
    let drawn = |p: &PageList| {
        let mut lines: Vec<i64> = p
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::Glyphs { text, y, .. } if text.starts_with(char::is_lowercase) =>
                {
                    #[allow(clippy::cast_possible_truncation)]
                    Some((y * 10.0).round() as i64)
                }
                _ => None,
            })
            .collect();
        lines.sort_unstable();
        lines.dedup();
        lines.len()
    };
    let words = "alpha beta gamma delta epsilon zeta eta theta iota kappa";
    let (mut seen, mut other) = (std::collections::BTreeSet::new(), 0);
    for (n, width) in [
        (1, None),
        (3, None),
        (6, None),
        (10, None),
        (6, Some(20.0)),
        (10, Some(9.0)),
    ] {
        let text = words.split(' ').take(n).collect::<Vec<_>>().join(" ") + "\nend";
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        if let Some(width) = width {
            let cols = &mut e.wb.as_deref_mut().unwrap().sheets[0].cols;
            cols.push(bo_model::sheet::ColInfo {
                width: Some(width),
                custom_width: true,
                ..Default::default()
            });
        }
        e.set_input(0, 0, 0, &text).unwrap();
        let print = drawn(&e.print_pages(0).unwrap()[0]);
        for dpi in [96.0, 120.0, 144.0] {
            e.set_screen_scale(Some(dpi / 72.0));
            let g = e.geometry(0).unwrap();
            let lines = (g.row_height(0) / g.row_height(1)).round();
            let view = ViewRequest {
                sheet: 0,
                scroll_x: 0.0,
                scroll_y: 0.0,
                width: 600.0,
                height: 600.0,
            };
            let screen = drawn(&e.render(&view).unwrap());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let lines = lines as usize;
            assert_eq!(lines, screen, "{text:?} {width:?} {dpi}");
            assert!(
                lines.abs_diff(print) <= 1,
                "{lines} {print} {text:?} {width:?} {dpi}"
            );
            other += usize::from(lines != print);
        }
        seen.insert(print);
    }
    // Two of the six texts have a line less there: columns are wider on paper (50.4 for 48 pt).
    assert!(seen.len() > 3 && other <= 6, "{seen:?} {other}");
}

/// A sheet with many wrapped cells is fitted down to the end of the window first and the rest
/// step by step; the heights are those of a sheet fitted at once.
#[test]
fn rows_are_fitted_slice_by_slice_below_the_window() {
    use bo_model::sheet::{Cell, CellValue, CellXf, Workbook};
    const ROWS: u32 = 12_000;
    let mut wb = Workbook::new();
    wb.styles = bo_model::sheet::Stylesheet::default_styles();
    let mut xf = CellXf::default();
    xf.alignment.get_or_insert_with(Default::default).wrap_text = true;
    let wrap = wb.styles.add_xf(xf);
    for r in 0..ROWS {
        let lines = vec![format!("row {r}"); (r % 4 + 1) as usize];
        let mut cell = Cell::new(CellValue::Text(lines.join("\n")));
        cell.style = wrap;
        wb.sheets[0].set_cell(r, 0, cell);
    }
    let engine = || {
        let mut e = SheetEngine::with_bundled_fonts();
        e.load(wb.clone(), "Book1.xlsx").unwrap();
        e.set_screen_scale(Some(120.0 / 72.0));
        e
    };
    let heights =
        |g: &SheetGeometry| -> Vec<f64> { (0..ROWS + 2).map(|r| g.row_height(r)).collect() };
    let whole = heights(engine().geometry(0).unwrap());
    assert!((whole[3] / whole[0] - 4.0).abs() < 1e-9);

    let mut e = engine();
    let view = |y: f64| ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: y,
        width: 600.0,
        height: 600.0,
    };
    e.render(&view(0.0)).unwrap();
    let first = e
        .known_geometry(0)
        .unwrap()
        .unfitted()
        .expect("rows are left");
    assert!((20..ROWS).contains(&first), "{first}");
    // Deeper down: all above the end of the window is fitted, so nothing moves later.
    let y = 250_000.0;
    e.render(&view(y)).unwrap();
    let g = e.known_geometry(0).unwrap();
    assert!(g.unfitted().is_none_or(|r| g.row_y(r) > y + 600.0));
    // A changed row far below stays right when its slice comes.
    let mut e = engine();
    e.render(&view(0.0)).unwrap();
    e.set_input(0, ROWS - 1, 0, "one").unwrap();
    e.render(&view(0.0)).unwrap();
    let (mut steps, mut last) = (0, 0.0);
    loop {
        let (_, h, more) = e.content_step(0).unwrap();
        assert!(h >= last - 100.0, "the scroll bar only grows: {last} {h}");
        last = h;
        steps += 1;
        if !more {
            break;
        }
    }
    assert!(steps > 1 && steps < 20, "{steps}");
    let mut sliced = heights(e.known_geometry(0).unwrap());
    let (n, one) = (ROWS as usize - 1, whole[0]);
    assert!((sliced[n] - one).abs() < 1e-9, "{}", sliced[n]);
    sliced[n] = whole[n];
    assert_eq!(sliced, whole);
}
