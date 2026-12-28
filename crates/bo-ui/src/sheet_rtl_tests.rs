//! A right-to-left sheet in the window (§18.3.1.87 sheetView/@rightToLeft): column A and the row
//! headers stand on the right, the pointer and the arrow keys follow.
use super::*;

fn book() -> SheetWindow {
    let mut w = window();
    let cells: Vec<(u32, u32, String)> = (0..6)
        .flat_map(|r| (0..4).map(move |c| (r, c, format!("{}", r * 10 + c))))
        .collect();
    let v = w.view_mut();
    v.engine_mut().set_inputs(0, &cells).expect("cells");
    let mut wb = v.engine().workbook().expect("workbook").clone();
    if wb.sheets[0].views.is_empty() {
        wb.sheets[0]
            .views
            .push(bo_model::sheet::SheetView::default());
    }
    wb.sheets[0].views[0].right_to_left = true;
    let mut e = SheetEngine::with_bundled_fonts();
    e.load(wb, "Book1.xlsx").expect("load");
    window_with(e)
}

fn press(w: &mut SheetWindow, x: f32, y: f32) {
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
}

fn key(w: &mut SheetWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
}

#[test]
fn columns_run_to_the_left() {
    let mut w = book();
    let [fx, _, fw, _] = w.view().grid_frame();
    let a = w.view().cell_box(0, 0).expect("A1");
    let b = w.view().cell_box(0, 1).expect("B1");
    assert!(
        (b[2] - a[0]).abs() < 1.01,
        "B ends where A starts: {a:?} {b:?}"
    );
    assert!((a[2] - a[0] - (b[2] - b[0])).abs() < 1.01);
    assert!(a[2] < fx + fw - 10.0, "the row headers stand right of A");
    // A click, its row header and the arrow keys.
    let mid = |c: [f32; 4]| (f32::midpoint(c[0], c[2]), f32::midpoint(c[1], c[3]));
    let (x, y) = mid(b);
    press(&mut w, x, y);
    assert_eq!(w.view().active(), (0, 1));
    key(&mut w, Key::Left);
    assert_eq!(w.view().active(), (0, 2));
    key(&mut w, Key::Right);
    key(&mut w, Key::Right);
    assert_eq!(w.view().active(), (0, 0));
    press(&mut w, fx + fw - 5.0, y);
    assert_eq!(w.view().whole_lines(), Some(true));
    // The horizontal bar starts at its right end.
    let (pos, content, view) = w.view_mut().scroll_info(false);
    assert!((pos - (content - view)).abs() < 1e-6);
    assert!(w.view_mut().scroll_cols(-2));
    assert!(w.view().cell_box(0, 0).is_none());
    assert!(w.view().cell_box(0, 2).is_some());
}

#[test]
fn a_column_is_dragged_wider_at_its_left_edge() {
    let mut w = book();
    let a = w.view().cell_box(0, 0).expect("A1");
    let y = w.view().grid_frame()[1] + 5.0;
    assert_eq!(w.view().cursor_at(a[0], y), 1);
    w.handle(
        Input::Press {
            x: a[0],
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Drag { x: a[0] - 30.0, y }, &Fixed);
    w.handle(Input::Release { x: a[0] - 30.0, y }, &Fixed);
    let wide = w.view().cell_box(0, 0).expect("A1");
    assert!((wide[0] - (a[0] - 30.0)).abs() < 2.0, "{a:?} {wide:?}");
    assert!((wide[2] - a[2]).abs() < 0.01);
}

#[test]
fn its_pages_are_hit_from_the_right() {
    let mut w = book();
    w.view_mut().set_page_layout(true, true);
    let a = w.view().cell_box(0, 0).expect("A1");
    let b = w.view().cell_box(0, 1).expect("B1");
    assert!(b[2] <= a[0] + 0.5);
    let at = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
    assert_eq!(w.view().cell_under(at.0, at.1), Some((0, 1)));
}

/// The vertical scroll bar stands on the left, the sheet tabs start on the right, as in the
/// reference; a sheet that runs from left to right has them on their usual sides again.
#[test]
fn bars_and_tabs_stand_on_the_other_side() {
    let mut w = book();
    let width = w.size.0;
    let [fx, _, fw, _] = w.view().grid_frame();
    assert!(fx > 10.0 && (fx + fw - width).abs() < 1.0, "{fx} {fw}");
    let [up, _, left, right] = w.arrow_rects();
    assert!(up[0] + up[2] <= fx, "{up:?}");
    assert!(left[0] < right[0] && right[0] + right[2] < w.add_rect[0]);
    let (_, x, tw) = w.tab_rects[0];
    assert!(x + tw > width - 120.0 && w.add_rect[0] < x, "{x}");
    // A new sheet runs from left to right.
    let plus = (w.add_rect[0] + 3.0, w.add_rect[1] + 3.0);
    press(&mut w, plus.0, plus.1);
    assert!(!w.view().rtl());
    assert!(w.view().grid_frame()[0].abs() < 0.1);
    assert!(w.tab_rects[0].1 < 120.0 && w.tab_rects[1].1 > w.tab_rects[0].1);
    // Back to the first one with a click on its tab.
    let y = plus.1;
    let x = w.tab_rects[0].1 + 5.0;
    press(&mut w, x, y);
    assert!(w.view().rtl() && w.view().grid_frame()[0] > 10.0);
    assert!(w.tab_rects[1].1 < w.tab_rects[0].1);
}
