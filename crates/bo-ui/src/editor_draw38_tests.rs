use super::{placed, pour, stroke, Brush, COLOURS, SHEET};
use crate::editor_form8::Val;
use crate::editor_tests::{window, Fixed, Rec, Store};
use crate::{EditorWindow, Input};
use bo_raster::codecs::Rgba;

fn white(w: u32, h: u32) -> Rgba {
    Rgba {
        width: w,
        height: h,
        pixels: vec![255; (w * h * 4) as usize],
    }
}

fn at(i: &Rgba, x: u32, y: u32) -> [u8; 4] {
    let k = ((y * i.width + x) * 4) as usize;
    i.pixels[k..k + 4].try_into().expect("pixel")
}

#[test]
fn lines_are_drawn_rubbed_out_and_filled() {
    let mut i = white(40, 30);
    let mut b = Brush {
        colour: Some([200, 0, 0]),
        width: 4.0,
        hard: 1.0,
        opacity: 1.0,
    };
    // Across and back: half see-through stays half.
    b.opacity = 0.5;
    stroke(&mut i, &[(0.0, 15.0), (40.0, 15.0), (0.0, 15.0)], b);
    assert_eq!(at(&i, 20, 15), [228, 128, 128, 255]);
    assert_eq!(at(&i, 20, 20), [255; 4]);
    b.opacity = 1.0;
    stroke(&mut i, &[(0.0, 15.0), (40.0, 15.0)], b);
    assert_eq!(at(&i, 20, 15), [200, 0, 0, 255]);
    // The bucket stops at the line.
    pour(&mut i, 3, 3, [0, 0, 250]);
    assert_eq!(at(&i, 39, 0), [0, 0, 250, 255]);
    assert_eq!(at(&i, 20, 25), [255; 4]);
    b.colour = None;
    stroke(&mut i, &[(20.0, 15.0)], b);
    assert_eq!(at(&i, 20, 15)[3], 0);
    assert_eq!(at(&i, 30, 15)[3], 255);
}

fn frame(w: &EditorWindow, r: [f32; 4]) -> [f32; 4] {
    placed(r, w.form8.last().expect("dialog").0.frame, w.r.ui_scale())
}

fn show(w: &mut EditorWindow) {
    w.paint(&mut Rec::default());
    let mut store = Store::default();
    while w.prepare(&mut store) {}
    w.paint(&mut Rec::default());
}

#[test]
fn a_new_picture_is_drawn_and_put_on_the_page() {
    let mut w = window(1);
    w.run("ed.drawImage", &Fixed);
    let set = |w: &mut EditorWindow, id, v| w.form8.last_mut().expect("dialog").0.set(id, v);
    let text = |w: &EditorWindow, id| w.form8.last().expect("dialog").0.text(id);
    // Another unit, the same size.
    set(&mut w, "wu", Val::Pick(1));
    w.draw38_after_input();
    assert_eq!(text(&w, "w"), "3.12");
    set(&mut w, "wu", Val::Pick(3));
    w.draw38_after_input();
    set(&mut w, "w", Val::Text("90000".into()));
    w.form8_button("ok");
    assert_eq!(w.form8.len(), 2, "too large");
    w.form8_button("ok");
    set(&mut w, "w", Val::Text("96".into()));
    set(&mut w, "h", Val::Text("48".into()));
    w.form8_button("ok");
    show(&mut w);
    let (count, shift) = (1, false);
    let c = frame(&w, COLOURS);
    let (x, y) = (c[0] + 5.0, c[1] + c[3] / 2.0);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    let s = frame(&w, SHEET);
    let (x, y) = (s[0] + s[2] / 2.0, s[1] + s[3] / 2.0);
    w.paint(&mut Rec::default());
    // Where on the picture the press is.
    let (px, py) = w
        .draw38
        .sheet
        .as_ref()
        .and_then(|s| s.point(x + 4.0, y))
        .expect("on it");
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Drag { x: x + 40.0, y }, &Fixed);
    w.paint(&mut Rec::default());
    w.handle(Input::Release { x: x + 40.0, y }, &Fixed);
    let mid = |w: &EditorWindow| {
        at(
            &w.draw38.sheet.as_ref().expect("sheet").img,
            px as u32,
            py as u32,
        )
    };
    assert_eq!(mid(&w), [192, 0, 0, 255]);
    show(&mut w);
    w.form8_button("undo");
    assert_eq!(mid(&w), [255; 4]);
    show(&mut w);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    w.form8_button("ok");
    assert!(w.form8.is_empty());
    let v = w.r.view_mut().expect("view");
    let o = v.doc_mut().page_objects(0).expect("objects");
    let last = o.last().expect("picture");
    assert_eq!(last.kind, bo_pdfread::ObjectKind::Image);
    assert_eq!(last.bbox.map(f32::round), [0.0, 0.0, 72.0, 36.0]);
    assert!(v.doc_mut().undo());
}

#[test]
fn a_double_click_marks_the_number_of_a_box() {
    let mut w = window(1);
    w.run("ed.drawImage", &Fixed);
    show(&mut w);
    let f = &w.form8.last().expect("dialog").0;
    let r = f.focus.and_then(|i| f.rect_of(i)).expect("box");
    let (x, y, shift) = (r[0] + 8.0, r[1] + r[3] / 2.0, false);
    for (count, want) in [(1, "3005"), (2, "5")] {
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        w.handle(Input::Text("5".into()), &Fixed);
        assert_eq!(w.form8.last().expect("dialog").0.text("w"), want);
    }
}
