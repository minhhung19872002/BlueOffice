//! Sheets that run from the right (§18.3.1.87 `rightToLeft`): everything along the columns is
//! the mirror image of the same sheet running from the left (measured in the reference), what
//! is in a cell or an object is not.

use super::{HitInfo, SheetEngine, ViewRequest};
use bo_render::Command;
use serde_json::{json, Value};

const W: f64 = 400.0;

#[allow(clippy::needless_pass_by_value)]
fn run(e: &mut SheetEngine, v: Value) -> Value {
    serde_json::from_str(&e.exec_json(&v.to_string()).unwrap()).unwrap()
}

/// The same book twice: from the left, and from the right.
fn pair() -> [SheetEngine; 2] {
    [false, true].map(|rtl| {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        for (r, c, v) in [(0, 0, "Name"), (0, 1, "Qty"), (1, 0, "An"), (1, 1, "7")] {
            e.set_input(0, r, c, v).unwrap();
        }
        run(
            &mut e,
            json!({ "cmd": "resize", "sheet": 0, "rows": false, "first": 1, "last": 1, "size": 70.0 }),
        );
        let wb = e.wb.as_deref_mut().unwrap();
        if wb.sheets[0].views.is_empty() {
            wb.sheets[0].views.push(bo_model::sheet::SheetView::default());
        }
        wb.sheets[0].views[0].right_to_left = rtl;
        e
    })
}

fn view(scroll_x: f64) -> ViewRequest {
    ViewRequest {
        sheet: 0,
        scroll_x,
        scroll_y: 0.0,
        width: W,
        height: 200.0,
    }
}

fn hit(e: &mut SheetEngine, scroll: f64, x: f64, y: f64) -> HitInfo {
    e.hit_test(&view(scroll), x, y).unwrap()
}

#[test]
fn hits_and_boxes_are_mirrored_also_scrolled_and_frozen() {
    let [mut a, mut b] = pair();
    for frozen in [0, 1] {
        for e in [&mut a, &mut b] {
            run(
                e,
                json!({ "cmd": "freeze", "sheet": 0, "rows": frozen, "cols": frozen }),
            );
        }
        for scroll in [0.0, 60.0] {
            for y in [5.0, 20.0, 40.0] {
                for k in 0..79 {
                    let x = 2.3 + f64::from(k) * 5.0;
                    assert_eq!(
                        hit(&mut a, scroll, x, y),
                        hit(&mut b, scroll, W - x, y),
                        "frozen {frozen} scroll {scroll} at {x}, {y}"
                    );
                }
            }
            for (from, to) in [((0, 0), (0, 0)), ((1, 1), (3, 2)), ((0, 0), (2, 3))] {
                let l = a.range_rect(&view(scroll), from, to).unwrap().unwrap();
                let r = b.range_rect(&view(scroll), from, to).unwrap().unwrap();
                assert!((l.w - r.w).abs() < 1e-9, "{from:?} {l:?} {r:?}");
                assert!((W - l.x - l.w - r.x).abs() < 1e-9, "{from:?} {l:?} {r:?}");
            }
        }
    }
}

fn drawings(e: &mut SheetEngine) -> Vec<[f64; 4]> {
    let v = run(
        e,
        json!({ "cmd": "drawings", "sheet": 0, "view": { "scrollX": 0.0, "scrollY": 0.0,
            "width": W, "height": 200.0 } }),
    );
    (v.as_array().unwrap().iter())
        .map(|d| ["x", "y", "w", "h"].map(|k| d["rect"][k].as_f64().unwrap()))
        .collect()
}

fn near(a: &[f64; 4], b: [f64; 4]) {
    assert!((0..4).all(|k| (a[k] - b[k]).abs() < 0.05), "{a:?} {b:?}");
}

#[test]
fn objects_are_drawn_moved_and_grouped_where_the_mouse_is() {
    let [_, mut e] = pair();
    let put = |e: &mut SheetEngine, rect: [f64; 4]| {
        run(
            e,
            json!({ "cmd": "putDrawing", "sheet": 0, "rect": rect, "shape": "rect", "name": "Shape",
                "view": { "scrollX": 0.0, "scrollY": 0.0, "width": W, "height": 200.0 } }),
        );
    };
    put(&mut e, [100.0, 50.0, 60.0, 30.0]);
    put(&mut e, [200.0, 90.0, 40.0, 20.0]);
    let d = drawings(&mut e);
    near(&d[0], [100.0, 50.0, 60.0, 30.0]);
    near(&d[1], [200.0, 90.0, 40.0, 20.0]);
    assert!(matches!(
        hit(&mut e, 0.0, 103.0, 60.0),
        HitInfo::Shape { index: 0, .. }
    ));
    assert!(matches!(
        hit(&mut e, 0.0, 163.0, 60.0),
        HitInfo::Cell { .. }
    ));
    // Ten points to the right; then its left edge is dragged five to the left.
    let go = |e: &mut SheetEngine, by: [f64; 2], size: [f64; 2]| {
        run(
            e,
            json!({ "cmd": "moveShape", "sheet": 0, "index": 0, "by": by, "size": size }),
        );
    };
    go(&mut e, [10.0, 0.0], [0.0, 0.0]);
    near(&drawings(&mut e)[0], [110.0, 50.0, 60.0, 30.0]);
    go(&mut e, [-5.0, 0.0], [5.0, 0.0]);
    near(&drawings(&mut e)[0], [105.0, 50.0, 65.0, 30.0]);
    run(
        &mut e,
        json!({ "cmd": "alignShapes", "sheet": 0, "indexes": [0, 1], "to": "left" }),
    );
    near(&drawings(&mut e)[1], [105.0, 90.0, 40.0, 20.0]);
    // In a group and out of it again they stay where they are.
    let fills = |e: &mut SheetEngine| {
        let p = e.render(&view(0.0)).unwrap();
        (p.commands.iter())
            .filter(|c| matches!(c, Command::PushTransform { .. }))
            .count()
    };
    let was = drawings(&mut e);
    run(
        &mut e,
        json!({ "cmd": "groupShapes", "sheet": 0, "indexes": [0, 1] }),
    );
    assert!(fills(&mut e) > 0);
    near(&drawings(&mut e)[0], [105.0, 50.0, 65.0, 60.0]);
    run(
        &mut e,
        json!({ "cmd": "ungroupShapes", "sheet": 0, "indexes": [0] }),
    );
    let now = drawings(&mut e);
    for b in was {
        assert!(
            now.iter()
                .any(|n| (0..4).all(|k| (n[k] - b[k]).abs() < 0.05)),
            "{b:?} {now:?}"
        );
    }
}

#[test]
fn pages_start_at_the_right_margin() {
    let [mut a, mut b] = pair();
    // Page 595 × 842, margins of 50.4 at the sides.
    let cell = |e: &mut SheetEngine| {
        let v = run(
            e,
            json!({ "cmd": "pageCellRect", "sheet": 0, "page": 0, "row": 0, "col": 1 }),
        );
        ["x", "w"].map(|k| v[k].as_f64().unwrap())
    };
    let ([x, w], [rx, rw]) = (cell(&mut a), cell(&mut b));
    assert!((w - rw).abs() < 1e-9);
    assert!((595.0 - x - w - rx).abs() < 1e-6, "{x} {w} {rx}");
    let at = run(
        &mut b,
        json!({ "cmd": "pageHit", "sheet": 0, "page": 0, "x": rx + 1.0, "y": 60.0 }),
    );
    assert_eq!(at["col"], 1);
    // On paper too: the cells are drawn up to the right margin.
    let band = |e: &mut SheetEngine| {
        let p = e.print_pages(0).unwrap().remove(0);
        (p.commands.iter())
            .find_map(|c| match c {
                Command::PushClip { x, w, .. } => Some((f64::from(*x), f64::from(*w))),
                _ => None,
            })
            .unwrap()
    };
    let (x, w) = band(&mut b);
    assert!((x + w - (595.0 - 50.4 - 0.48)).abs() < 1e-2, "{x} {w}");
}
