//! Selecting comments, the Arrange section and More Colors in the Format pane (round 17).
use crate::editor_tests::{pdf, Fixed, Rec};
use crate::{EditorWindow, Input, Key, Mods};
use bo_pdfread::{Annot, AnnotKind, DrawStyle as Style, PdfDocument, Shape};

const BOXES: [[f32; 4]; 3] = [
    [40.0, 40.0, 80.0, 70.0],
    [120.0, 60.0, 150.0, 90.0],
    [60.0, 120.0, 120.0, 140.0],
];

/// An editor with three rectangles on its page and a note.
fn editor() -> EditorWindow {
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1100.0,
        },
        &Fixed,
    );
    let mut doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    for b in BOXES {
        doc.add_drawing(0, &Shape::Rect(b), &Style::default(), "", "me")
            .expect("draws");
    }
    w.open(doc, "one.pdf", None);
    w
}

fn annots(w: &EditorWindow) -> Vec<Annot> {
    w.r.view().expect("open").doc().annotations()
}

/// Window centre of box `i` as it was drawn first.
fn at(w: &EditorWindow, i: usize) -> (f32, f32) {
    let r =
        w.r.view()
            .and_then(|v| v.doc_rect_to_window(0, BOXES[i]))
            .expect("shown");
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

fn drag(w: &mut EditorWindow, a: (f32, f32), b: (f32, f32)) {
    w.handle(
        Input::Press {
            x: a.0,
            y: a.1,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Drag { x: b.0, y: b.1 }, &Fixed);
    w.handle(Input::Release { x: b.0, y: b.1 }, &Fixed);
}

fn click(w: &mut EditorWindow, a: (f32, f32)) {
    drag(w, a, a);
}

fn frame_all(w: &mut EditorWindow) {
    w.run("ed.selAnnot", &Fixed);
    let r =
        w.r.view()
            .and_then(|v| v.doc_rect_to_window(0, [30.0, 30.0, 155.0, 145.0]))
            .expect("shown");
    drag(w, (r[0], r[1]), (r[0] + r[2], r[1] + r[3]));
}

/// Open the pane from its strip.
fn open_pane(w: &mut EditorWindow) {
    let s = w.r.right_pane_rect();
    assert!(s[2] > 0.0, "the strip shows with a selection");
    click(w, (s[0] + 8.0, s[1] + 200.0));
    assert!(w.r.right_pane_rect()[2] > 100.0);
}

fn hits(w: &mut EditorWindow) -> Vec<&'static str> {
    w.paint(&mut Rec::default());
    w.pane.hits.iter().map(|h| h.1).collect()
}

fn pane_click(w: &mut EditorWindow, cmd: &str) {
    w.paint(&mut Rec::default());
    let r = w.pane.hits.iter().find(|h| h.1 == cmd).expect("control").0;
    click(w, (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0));
}

#[test]
fn a_frame_selects_what_it_touches_and_ctrl_click_toggles() {
    let mut w = editor();
    frame_all(&mut w);
    assert_eq!(w.m17.sel.len(), 3);
    // One selected comment is the old single selection.
    let p = at(&w, 0);
    click(&mut w, p);
    assert_eq!(w.m17.sel.len(), 1);
    assert_eq!(w.x.selected_comment, w.m17.sel.first().cloned());
    w.edit.mods.ctrl = true;
    let p = at(&w, 2);
    click(&mut w, p);
    assert_eq!(w.m17.sel.len(), 2);
    assert!(w.x.selected_comment.is_none());
    click(&mut w, p);
    assert_eq!(w.m17.sel.len(), 1);
    w.edit.mods.ctrl = false;
    // Esc drops it, another tool too.
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(w.m17.sel.is_empty() && w.x.selected_comment.is_none());
    frame_all(&mut w);
    w.run("tool.highlight", &Fixed);
    assert!(w.m17.sel.is_empty() && !w.m17.annot_tool);
}

#[test]
fn arrange_is_grey_without_enough_comments() {
    let mut w = editor();
    let p = at(&w, 0);
    click(&mut w, p);
    open_pane(&mut w);
    let on = |w: &mut EditorWindow, c: &str| hits(w).contains(&c);
    assert!(on(&mut w, "cm17.pageBoth") && !on(&mut w, "cm17.left"));
    w.edit.mods.ctrl = true;
    let p = at(&w, 1);
    click(&mut w, p);
    assert!(on(&mut w, "cm17.left") && on(&mut w, "cm17.sameSize"));
    assert!(!on(&mut w, "cm17.distDown"));
    let p = at(&w, 2);
    click(&mut w, p);
    assert!(on(&mut w, "cm17.distDown"));
    w.edit.mods.ctrl = false;
    // Nothing selected: the pane stays with everything grey.
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!(hits(&mut w), ["fmt.close"]);
    assert!(w.r.right_pane_rect()[2] > 100.0);
}

#[test]
fn aligning_moving_and_deleting_are_one_step_each() {
    let mut w = editor();
    frame_all(&mut w);
    open_pane(&mut w);
    let was = annots(&w);
    let first = w.m17.sel[0].rect;
    pane_click(&mut w, "cm17.left");
    assert!(annots(&w)
        .iter()
        .all(|a| (a.rect[0] - first[0]).abs() < 0.1));
    assert_eq!(w.m17.sel.len(), 3, "still selected");
    w.undo(true);
    assert_eq!(annots(&w), was);
    // Dragging one of them moves all.
    w.handle(Input::Tick, &Fixed);
    let p = at(&w, 1);
    let s = w.r.view().expect("open").px_per_pt();
    drag(&mut w, p, (p.0 + 10.0 * s, p.1 + 5.0 * s));
    for (a, b) in annots(&w).iter().zip(&was) {
        assert!((a.rect[0] - b.rect[0] - 10.0).abs() < 0.1, "{a:?}");
        assert!((a.rect[1] - b.rect[1] - 5.0).abs() < 0.1, "{a:?}");
    }
    w.undo(true);
    assert_eq!(annots(&w), was);
    w.handle(Input::Tick, &Fixed);
    w.handle(Input::Key(Key::Delete, Mods::default()), &Fixed);
    assert!(annots(&w).is_empty() && w.m17.sel.is_empty());
    w.undo(true);
    assert_eq!(annots(&w), was);
}

#[test]
fn a_handle_resizes_one_comment() {
    let mut w = editor();
    let p = at(&w, 0);
    click(&mut w, p);
    let (r, s) = {
        let v = w.r.view().expect("open");
        let r = v.doc_rect_to_window(0, w.m17.sel[0].rect).expect("shown");
        (r, v.px_per_pt())
    };
    let corner = (r[0] + r[2], r[1] + r[3]);
    let was = w.m17.sel[0].rect;
    drag(&mut w, corner, (corner.0 + 20.0 * s, corner.1 + 10.0 * s));
    let now = annots(&w)[0].rect;
    assert!((now[2] - was[2] - 20.0).abs() < 0.2, "{was:?} {now:?}");
    assert!((now[3] - was[3] - 10.0).abs() < 0.2 && (now[0] - was[0]).abs() < 0.2);
}

#[test]
fn colour_width_and_opacity_go_to_the_selection() {
    let mut w = editor();
    frame_all(&mut w);
    open_pane(&mut w);
    // A tile sets line and fill in one step: the first three are outlines, the others filled.
    let fills = |w: &EditorWindow| -> Vec<Option<[u8; 3]>> {
        let d = w.r.view().expect("open").doc();
        let all = d.annotations();
        all.iter()
            .map(|a| d.shape_look(a).and_then(|l| l.fill))
            .collect()
    };
    pane_click(&mut w, "fmt.s.tile.3");
    assert!(annots(&w).iter().all(|a| a.color == [204, 102, 0]));
    assert!(fills(&w).iter().all(|f| *f == Some([255, 192, 112])));
    pane_click(&mut w, "fmt.s.tile.1");
    assert!(annots(&w).iter().all(|a| a.color == [0, 112, 192]));
    assert!(fills(&w).iter().all(Option::is_none));
    w.run("edit.undo", &Fixed);
    assert!(annots(&w).iter().all(|a| a.color == [204, 102, 0]));
    assert!(fills(&w).iter().all(Option::is_some));
    w.run("edit.redo", &Fixed);
    w.run("fmt.s.width.4", &Fixed);
    let doc = |w: &EditorWindow, f: &dyn Fn(&PdfDocument, &Annot) -> bool| {
        let v = w.r.view().expect("open");
        v.doc().annotations().iter().all(|a| f(v.doc(), a))
    };
    assert!(doc(&w, &|d, a| d
        .drawing(a)
        .is_some_and(|s| (s.1.width - 4.0).abs() < 0.01)));
    // The slider changes the document once, on release.
    pane_click(&mut w, "fmt.m.opacity");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    let accent = w.r.theme().accent;
    let t = rec
        .rects
        .iter()
        .rfind(|r| r.1 == accent && (r.0[2] - 160.0).abs() < 1.0)
        .expect("track")
        .0;
    let n = w.r.view().expect("open").doc().edit_count();
    let (y, x) = (t[1] + 1.0, t[0]);
    w.handle(
        Input::Press {
            x: x + 40.0,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Drag { x: x + 80.0, y }, &Fixed);
    assert_eq!(w.r.view().expect("open").doc().edit_count(), n);
    w.handle(Input::Release { x: x + 80.0, y }, &Fixed);
    assert!(doc(&w, &|d, a| (d.annotation_opacity(a) - 0.5).abs() < 0.01));
}

#[test]
fn more_colors_opens_from_the_palette_and_sets_the_colour() {
    let mut w = editor();
    let p = at(&w, 0);
    click(&mut w, p);
    open_pane(&mut w);
    pane_click(&mut w, "fmt.m.color");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(rec.texts.iter().any(|t| t == "More Colors…"));
    let b = w
        .pane
        .hits
        .iter()
        .find(|h| h.1 == "fmt.m.color")
        .expect("button")
        .0;
    // The palette starts 5 px under the button; its last row is More Colors.
    click(&mut w, (b[0] + 60.0, b[1] + b[3] + 5.0 + 246.0));
    assert!(w.colors17.is_some() && w.dialog_open());
    w.colors17.as_mut().expect("open").new = [1, 2, 3];
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert!(w.colors17.is_none());
    assert_eq!(annots(&w)[0].color, [1, 2, 3]);
    assert_eq!(annots(&w)[1].kind, AnnotKind::Square);
    assert_ne!(annots(&w)[1].color, [1, 2, 3]);
}

fn looks(w: &EditorWindow) -> Vec<bo_pdfread::ShapeLook> {
    let d = w.r.view().expect("open").doc();
    d.annotations()
        .iter()
        .filter_map(|a| d.shape_look(a))
        .collect()
}

#[test]
fn the_pane_keeps_width_and_heading_when_nothing_is_selected() {
    let mut w = editor();
    let p = at(&w, 0);
    click(&mut w, p);
    open_pane(&mut w);
    w.run("fmt.s.width.4", &Fixed);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert_eq!(w.m17.sel, Vec::new());
    assert!(rec.texts.iter().any(|t| t == "4.00"), "the width stays");
    // The veil that greys the controls starts below the heading's text.
    let pane = w.r.right_pane_rect();
    let veil = rec.rects.iter().find(|r| r.1 .3 == 140).expect("greyed").0;
    assert!(veil[1] >= pane[1] + 66.0 * 1.25, "{veil:?} {pane:?}");
    assert_eq!(hits(&mut w), ["fmt.close"]);
}

#[test]
fn the_fill_button_fills_and_clears_the_selection() {
    let mut w = editor();
    frame_all(&mut w);
    open_pane(&mut w);
    pane_click(&mut w, "fmt.s.fill");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(rec.texts.iter().any(|t| t == "No Color"));
    // The first standard colour, where the palette paints it.
    let red = bo_render::Rgba(200, 15, 18, 255);
    let r = rec.rects.iter().rfind(|r| r.1 == red).expect("swatch").0;
    click(&mut w, (r[0] + 4.0, r[1] + 4.0));
    assert!(looks(&w).iter().all(|l| l.fill == Some([200, 15, 18])));
    assert!(annots(&w).iter().all(|a| a.color != [200, 15, 18]));
    pane_click(&mut w, "fmt.s.fill");
    // No Color is the palette's first row, 162.4 − 5.6 px above the standard colours.
    click(&mut w, (r[0] + 30.0, r[1] - 185.0));
    assert!(looks(&w).iter().all(|l| l.fill.is_none()));
}

#[test]
fn the_line_style_menu_dashes_and_clouds_the_selection() {
    use bo_pdfread::LineStyle;
    let mut w = editor();
    frame_all(&mut w);
    open_pane(&mut w);
    let key = |w: &mut EditorWindow, k: Key| w.handle(Input::Key(k, Mods::default()), &Fixed);
    pane_click(&mut w, "fmt.s.line");
    key(&mut w, Key::Down);
    key(&mut w, Key::Down);
    key(&mut w, Key::Enter);
    let dash = LineStyle::Dashed(vec![3.0, 3.0]);
    assert!(looks(&w).iter().all(|l| l.line == dash));
    assert_eq!(w.m17.sel.len(), 3, "still selected");
    // Up from the third row twice, then over the top to the large cloud.
    pane_click(&mut w, "fmt.s.line");
    for _ in 0..3 {
        key(&mut w, Key::Up);
    }
    key(&mut w, Key::Enter);
    assert!(looks(&w).iter().all(|l| l.line == LineStyle::Cloudy(2)));
}

#[test]
fn the_toolbar_over_the_selection_aligns_and_colours() {
    let mut w = editor();
    let centre = |w: &EditorWindow, cmd: &str| {
        let f = w.r.view().expect("open").frame();
        let (mut y, step) = (f[1], 3.0);
        while y < f[1] + f[3] {
            let mut x = f[0];
            while x < f[0] + f[2] {
                if w.bar_hit18(x, y) == Some(cmd) {
                    return Some((x + 4.0, y + 4.0));
                }
                x += step;
            }
            y += step;
        }
        None
    };
    let p = at(&w, 1);
    click(&mut w, p);
    assert!(centre(&w, "cm17.left").is_none());
    let c = centre(&w, "bar18.colour.0").expect("colours");
    click(&mut w, c);
    assert_eq!(annots(&w)[1].color, [0, 112, 192]);
    // "…" opens the Format pane.
    let c = centre(&w, "bar18.more").expect("more");
    click(&mut w, c);
    assert!(w.r.right_pane_rect()[2] > 100.0);
    frame_all(&mut w);
    let first = w.m17.sel[0].rect;
    let c = centre(&w, "cm17.left").expect("align");
    click(&mut w, c);
    assert_eq!(w.m17.sel.len(), 3);
    assert!(annots(&w)
        .iter()
        .all(|a| (a.rect[0] - first[0]).abs() < 0.1));
}

#[test]
fn select_takes_the_colour_of_the_next_click() {
    let mut w = editor();
    let p = at(&w, 0);
    click(&mut w, p);
    w.colors17 = Some(crate::editor_colors17::Colors17::new([1, 1, 1]));
    w.k18.picking = true;
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(!rec.texts.iter().any(|t| t == "Colors"), "out of the way");
    click(&mut w, (300.0, 400.0));
    let asked = w.take_requests();
    assert!(asked.contains(&crate::ReaderRequest::PickColour { x: 300.0, y: 400.0 }));
    w.colour_picked(Some([9, 8, 7]));
    assert!(!w.k18.picking);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert_eq!(annots(&w)[0].color, [9, 8, 7]);
}
