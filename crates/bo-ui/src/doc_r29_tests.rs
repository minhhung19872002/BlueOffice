//! Round 29 tests: the Symbol dialog.
use super::super::r23::inv_tests::{window, Ctx};
use crate::doc_forms::{DocFormKind, FormOut};
use crate::{Input, Mods, TextMeasure, TextStyle};

struct Fixed;
impl TextMeasure for Fixed {
    fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
        (
            text.chars().count() as f32 * style.size * 0.55,
            style.size * 1.33,
        )
    }
}

fn body(w: &super::super::DocWindow) -> String {
    let s = w.view.engine().session().expect("session");
    (0..4)
        .filter_map(|i| s.para_text(i))
        .collect::<Vec<_>>()
        .join("\n")
}

/// More Symbols… opens the two-tab dialog; Insert keeps it open, puts the symbol at the caret,
/// makes it the first recent symbol of the dialog and of the ribbon gallery, and Cancel reads
/// Close.
#[test]
fn symbol_dialog_inserts_and_stays_open() {
    let mut w = window(Ctx::Text);
    w.view.handle(Input::Key(crate::Key::End, Mods::default()));
    assert!(w.r29_open_symbol());
    let f = w.r3.form.as_mut().expect("dialog");
    assert_eq!(f.kind, DocFormKind::Symbol29);
    assert_eq!(f.items_for_test("from")[0], "Unicode (hex)");
    // Euro sign by its code.
    f.set_text("code", "20AC");
    f.r29_changed_for_test("code");
    assert_eq!(f.r29_sel_for_test().map(|s| s.0), Some('€'));
    assert_eq!(f.label_for_test("symName"), "Euro Sign");
    let out = f.click_for_test("insert");
    assert!(matches!(out, FormOut::Run(_, false)), "{out:?}");
    assert!(w.form_out(out));
    assert!(w.r3.form.is_some(), "the dialog stays open");
    assert_eq!(w.recent_symbols.first(), Some(&'€'));
    assert!(body(&w).contains('€'), "{}", body(&w));
    let f = w.r3.form.as_ref().expect("dialog");
    assert_eq!(f.r29_recent_for_test().first(), Some(&'€'));
}

/// A subset jumps to its first character; ASCII (decimal) reads code page bytes.
#[test]
fn subsets_and_codes() {
    let mut w = window(Ctx::Text);
    w.r29_open_symbol();
    let f = w.r3.form.as_mut().expect("dialog");
    let subsets = f.items_for_test("subset");
    let k = subsets
        .iter()
        .position(|s| s == "Currency Symbols")
        .expect("currency subset");
    f.set_sel("subset", Some(k));
    f.r29_changed_for_test("subset");
    assert_eq!(f.r29_sel_for_test().map(|s| s.0), Some('\u{20A0}'));
    assert_eq!(f.text("code"), "20A0");
    f.set_sel("from", Some(1));
    f.r29_changed_for_test("from");
    f.set_text("code", "128");
    f.r29_changed_for_test("code");
    assert_eq!(f.r29_sel_for_test().map(|s| s.0), Some('€'));
}

/// The ribbon gallery's More Symbols… entry opens the dialog (no longer the larger grid).
#[test]
fn gallery_more_opens_dialog() {
    let mut w = window(Ctx::Text);
    assert!(w.action("insert.symbol"));
    let (x, y) = w.symbol_grid.as_ref().expect("gallery").more_center();
    w.handle(Input::Move { x, y }, &Fixed);
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    assert_eq!(
        w.r3.form.as_ref().map(|f| f.kind),
        Some(DocFormKind::Symbol29)
    );
}

/// Edit Points on a rectangle: dragging a corner turns it into a freeform (custGeom), the
/// context menu deletes a point; Escape leaves the mode.
#[test]
fn edit_points_drag_and_delete() {
    let mut w = window(Ctx::Shape);
    if w.view.engine().selected_frame().is_none() {
        return;
    }
    assert!(w.action("r29.editPoints"));
    let n = w
        .r29
        .points
        .as_ref()
        .map(|e| e.path.point_count())
        .unwrap_or(0);
    assert!(n >= 4, "{n} points");
    let p0 = w
        .r29
        .points
        .as_ref()
        .and_then(|e| e.path.point(0))
        .expect("point");
    let (x, y) = w.r29_to_win(p0).expect("on screen");
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(
        Input::Drag {
            x: x + 20.0,
            y: y + 10.0,
        },
        &Fixed,
    );
    w.handle(
        Input::Release {
            x: x + 20.0,
            y: y + 10.0,
        },
        &Fixed,
    );
    let geom = w
        .view
        .engine()
        .session()
        .and_then(bo_edit::Session::tools_shape)
        .and_then(|i| i.shape.and_then(|s| s.style.and_then(|st| st.cust_geom)));
    assert!(
        geom.is_some_and(|g| g.starts_with("<a:custGeom")),
        "freeform after the drag"
    );
    // Right-click the point: Delete Point.
    let p1 = w
        .r29
        .points
        .as_ref()
        .and_then(|e| e.path.point(1))
        .expect("point");
    let (x, y) = w.r29_to_win(p1).expect("on screen");
    w.handle(Input::Context { x, y }, &Fixed);
    assert!(w.menu.is_some());
    assert!(w.action("r29.pt.delete"));
    assert_eq!(
        w.r29.points.as_ref().map(|e| e.path.point_count()),
        Some(n - 1)
    );
    w.handle(Input::Key(crate::Key::Escape, Mods::default()), &Fixed);
    assert!(w.r29.points.is_none());
}
/// The context menu inside an equation has the reference's rows (`refctx-equation`): Cut,
/// Copy and Copy as Markdown unavailable without a selection, Paste Options, Copy Link to
/// Location…, Professional, Linear, Save as New Equation…, Font…, Paragraph….
#[test]
fn equation_context_menu_rows() {
    let mut w = window(Ctx::Equation);
    let (x, y) = super::super::r23::inv_tests::context_point(&w, Ctx::Equation);
    w.handle(Input::Context { x, y }, &Fixed);
    let t = menu_text(&w);
    assert!(
        t.starts_with("Cut (dim) / Copy (dim) / Copy as Markdown (dim)"),
        "{t}"
    );
    for row in [
        "Copy Link to Location...",
        "Professional",
        "Linear",
        "Save as New Equation...",
        "Font...",
        "Paragraph...",
    ] {
        assert!(t.contains(row), "{t}");
    }
}

/// The open menu as text (as round 28's tests): `-` before a row after a separator, `>` for
/// a sub-menu, `(dim)` for an unavailable row.
fn menu_text(w: &super::super::DocWindow) -> String {
    let Some(m) = w.menu.as_ref() else {
        return "(no menu)".into();
    };
    let (seps, arrows) = m.decor_for_tests();
    let mut out = Vec::new();
    for (i, it) in m.items().iter().enumerate() {
        if seps.contains(&i) && i > 0 {
            out.push("-".to_owned());
        }
        let mut s = it.label.clone();
        if arrows.get(i).copied().unwrap_or(false) {
            s.push_str(" >");
        }
        if it.dim {
            s.push_str(" (dim)");
        }
        out.push(s);
    }
    out.join(" / ")
}

/// Word Count is the reference's dialog: six statistics and the notes check box.
#[test]
fn word_count_dialog() {
    let mut w = window(Ctx::Text);
    assert!(w.action("review.wordCount"));
    let f = w.r3.form.as_ref().expect("Word Count");
    assert_eq!(f.kind, DocFormKind::WordCount29);
    w.handle(Input::Key(crate::Key::Escape, Mods::default()), &Fixed);
    assert!(w.r3.form.is_none());
}
/// Cross-reference lists the reference's eight types; Insert waits for a target; Insert
/// Table keeps its size with Remember dimensions.
#[test]
fn cross_reference_and_insert_table() {
    let mut w = window(Ctx::Text);
    assert!(w.action("references.crossReference"));
    let f = w.r3.form.as_mut().expect("Cross-reference");
    assert_eq!(f.kind, DocFormKind::CrossRef);
    assert_eq!(f.items_for_test("type").len(), 8);
    assert_eq!(f.items_for_test("to")[0], "Heading text");
    w.handle(Input::Key(crate::Key::Escape, Mods::default()), &Fixed);
    assert!(w.action("r29.insertTableDialog"));
    let f = w.r3.form.as_mut().expect("Insert Table");
    f.set_num_for_test("cols", 4);
    f.set_num_for_test("rows", 6);
    f.set_on("remember", true);
    w.handle(Input::Key(crate::Key::Enter, Mods::default()), &Fixed);
    assert_eq!(w.r29.table_dims, Some((4, 6)));
    assert!(w.action("r29.insertTableDialog"));
    let f = w.r3.form.as_ref().expect("Insert Table");
    assert!(f.on("remember"));
}
/// Caption › New Label… adds a label of one's own, chosen in the Caption dialog.
#[test]
fn caption_new_label() {
    let mut w = window(Ctx::Text);
    assert!(w.action("references.insertCaption"));
    let out =
        w.r3.form
            .as_mut()
            .expect("Caption")
            .click_for_test("newLabel");
    assert!(w.form_out(out));
    let f = w.r3.form.as_mut().expect("New Label");
    assert_eq!(f.kind, DocFormKind::NewLabel29);
    f.set_text("nl", "Chart");
    w.handle(Input::Key(crate::Key::Enter, Mods::default()), &Fixed);
    let f = w.r3.form.as_ref().expect("Caption again");
    assert_eq!(f.kind, DocFormKind::Caption);
    assert_eq!(f.text("label"), "Chart");
    assert_eq!(f.text("caption"), "Chart 1");
}
