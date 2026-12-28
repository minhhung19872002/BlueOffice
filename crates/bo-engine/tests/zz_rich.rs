#![allow(clippy::all)]
use bo_engine::SheetEngine;
use bo_model::sheet::{Cell, CellValue, Font, TextRun};
use std::time::Instant;
#[test]
fn rich() {
    for rich in [false, true] {
        for n in [5_000u32, 50_000] {
            let mut wb = bo_model::sheet::Workbook::new();
            wb.styles = bo_model::sheet::Stylesheet::default_styles();
            let f = |b: bool, s: f64| Font { name: Some("Calibri".into()), size: Some(s), bold: b, ..Font::default() };
            for i in 0..n {
                let v = if rich {
                    CellValue::RichText(vec![
                        TextRun { text: format!("Item {i} "), font: None },
                        TextRun { text: "bold ".into(), font: Some(f(true, 11.0)) },
                        TextRun { text: "large".into(), font: Some(f(false, 14.0)) },
                    ])
                } else {
                    CellValue::Text(format!("Item {i} bold large"))
                };
                wb.sheets[0].set_cell(i / 10, i % 10, Cell::new(v));
            }
            let bytes = bo_xlsx::write_xlsx(&wb).unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            let t = Instant::now();
            e.open(&bytes, "t.xlsx").unwrap();
            let open = t.elapsed();
            let view = bo_engine::sheet::ViewRequest { sheet: 0, scroll_x: 0.0, scroll_y: 0.0, width: 1200.0, height: 700.0 };
            let t = Instant::now();
            let _ = e.render(&view).unwrap();
            let first = t.elapsed();
            let mut edit = vec![]; let mut draw = vec![];
            for k in 0..40u32 {
                let t = Instant::now();
                e.set_inputs(0, &[(k % 20, if k % 2 == 0 { 11 } else { 3 }, format!("typed {k}"))]).unwrap();
                edit.push(t.elapsed().as_secs_f64() * 1e3);
                let t = Instant::now();
                let _ = e.render(&view).unwrap();
                draw.push(t.elapsed().as_secs_f64() * 1e3);
            }
            edit.sort_by(f64::total_cmp); draw.sort_by(f64::total_cmp);
            println!("PERF rich={rich} n={n} open {open:?} first {first:?} edit med {:.2} p95 {:.2} draw med {:.2} p95 {:.2} ms", edit[20], edit[38], draw[20], draw[38]);
        }
    }
}

/// Wrapped texts in the web editor; `fitted=false`: the same without fitting.
#[test]
fn wrapped() {
    for cols in [10u32, 1] {
        for screen in [false, true] {
            let n = 50_000u32;
            let mut wb = bo_model::sheet::Workbook::new();
            wb.styles = bo_model::sheet::Stylesheet::default_styles();
            let mut xf = bo_model::sheet::CellXf::default();
            xf.alignment.get_or_insert_with(Default::default).wrap_text = true;
            let st = wb.styles.add_xf(xf);
            for i in 0..n {
                let mut c = Cell::new(CellValue::Text(format!("Item {i} has a text of some words\nin lines")));
                c.style = st;
                wb.sheets[0].set_cell(i / cols, i % cols, c);
            }
            let bytes = bo_xlsx::write_xlsx(&wb).unwrap();
            let mut e = SheetEngine::with_bundled_fonts();
            let t = Instant::now();
            e.open(&bytes, "t.xlsx").unwrap();
            let open = t.elapsed();
            if screen {
                e.set_screen_scale(Some(120.0 / 72.0));
            }
            let view = bo_engine::sheet::ViewRequest { sheet: 0, scroll_x: 0.0, scroll_y: 0.0, width: 1200.0, height: 700.0 };
            let t = Instant::now();
            let _ = e.render(&view).unwrap();
            let first = t.elapsed();
            let go = |e: &mut SheetEngine, what: &str, f: &dyn Fn(&mut SheetEngine, u32)| {
                let mut ms = vec![];
                for k in 0..11u32 {
                    let t = Instant::now();
                    f(e, k);
                    let _ = e.render(&view).unwrap();
                    ms.push(t.elapsed().as_secs_f64() * 1e3);
                }
                ms.sort_by(f64::total_cmp);
                println!("PERF wrapped cols={cols} fitted={screen} {what}: med {:.1} max {:.1} ms", ms[5], ms[10]);
            };
            println!("PERF wrapped cols={cols} fitted={screen} open {open:?} first {first:?}");
            let mut steps = vec![];
            loop {
                let t = Instant::now();
                let more = e.content_step(0).unwrap().2;
                steps.push(t.elapsed().as_secs_f64() * 1e3);
                if !more { break; }
            }
            println!("PERF wrapped cols={cols} fitted={screen} rest: {} steps, longest {:.1} ms, all {:.1} ms", steps.len(), steps.iter().copied().fold(0.0, f64::max), steps.iter().sum::<f64>());
            go(&mut e, "edit", &|e, k| { e.set_inputs(0, &[(k, 0, format!("typed {k}\ntwo\nthree"))]).unwrap(); });
            go(&mut e, "one cell bold", &|e, k| { e.exec_json(&format!("{{\"cmd\":\"format\",\"sheet\":0,\"range\":{{\"r0\":{k},\"c0\":0,\"r1\":{k},\"c1\":0}},\"patch\":{{\"bold\":true}}}}")).unwrap(); });
            go(&mut e, "column size", &|e, k| { e.exec_json(&format!("{{\"cmd\":\"format\",\"sheet\":0,\"range\":{{\"r0\":0,\"c0\":0,\"r1\":1048575,\"c1\":0}},\"patch\":{{\"fontSize\":{}}}}}", 9 + k)).unwrap(); });
            go(&mut e, "column fill", &|e, k| { e.exec_json(&format!("{{\"cmd\":\"format\",\"sheet\":0,\"range\":{{\"r0\":0,\"c0\":0,\"r1\":1048575,\"c1\":0}},\"patch\":{{\"fillColor\":\"FF{:02X}00\"}}}}", k * 9)).unwrap(); });
        }
    }
}
