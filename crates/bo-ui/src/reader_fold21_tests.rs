//! Round 21: ribbon groups in narrow windows, in both PDF windows, with real clicks.
use super::super::{Kind, ReaderWindow};
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::{EditorWindow, Input, Key, Mods};
use bo_pdfread::PdfDocument;

fn doc() -> PdfDocument {
    PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf")
}

fn resize(width: f32) -> Input {
    Input::Resize {
        width,
        height: 1000.0,
    }
}

fn reader(width: f32) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(resize(width), &Fixed);
    w.open(doc(), "one.pdf", None);
    w
}

fn editor(width: f32) -> EditorWindow {
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    w.handle(resize(width), &Fixed);
    w.open(doc(), "one.pdf", None);
    w
}

/// Narrow the window until control `id` shows.
fn narrow(w: &mut ReaderWindow, id: &str) -> [f32; 4] {
    for step in 0..60 {
        w.handle(resize(1000.0 - 10.0 * step as f32), &Fixed);
        if let Some(r) = w.control_rect(id) {
            return r;
        }
    }
    panic!("{id} never shows");
}

fn click(w: &mut ReaderWindow, r: [f32; 4]) {
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    let press = Input::Press {
        x,
        y,
        count: 1,
        shift: false,
    };
    w.handle(press, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn kind(w: &ReaderWindow, id: &str) -> Option<Kind> {
    w.controls.iter().find(|c| c.id == id).map(|c| c.kind)
}

fn text(w: &mut ReaderWindow) -> Vec<String> {
    let mut p = Rec::default();
    w.paint(&mut p);
    p.texts
}

#[test]
fn groups_shrink_to_rows_then_icons_then_one_button() {
    let mut w = editor(2400.0);
    let zoom = |w: &EditorWindow| kind(&w.r, "menu.fit");
    assert!(matches!(zoom(&w), Some(Kind::Big(..))));
    let mut seen = Vec::new();
    for step in 0..38 {
        w.handle(resize(2400.0 - 50.0 * step as f32), &Fixed);
        let now = match zoom(&w) {
            Some(Kind::Big(..)) => 0,
            Some(Kind::Row(_, l, _)) if !l.is_empty() => 1,
            Some(Kind::Row(..)) => 2,
            _ => 3,
        };
        if seen.last() != Some(&now) {
            seen.push(now);
        }
        // The pointer tools fold last.
        if kind(&w.r, "tool.hand").is_none() {
            assert_eq!(now, 3);
        }
    }
    assert_eq!(seen, [0, 1, 2, 3]);
    assert!(matches!(
        kind(&w.r, "fold.0"),
        Some(Kind::Big("hand", "pdfFold21.tools", true))
    ));
}

#[test]
fn a_folded_group_opens_and_its_commands_run() {
    let mut w = reader(1000.0);
    w.set_ribbon_tab(2, &Fixed);
    let b = narrow(&mut w, "fold.1");
    assert!(w.control_rect("view.reflow").is_none());
    click(&mut w, b);
    let r = w.control_rect("view.reflow").expect("shown below");
    assert!(r[1] >= w.ribbon_bottom());
    let pop = w.r21.fold.pop;
    assert!(pop[0] >= 0.0 && pop[0] + pop[2] <= w.size.0, "{pop:?}");
    assert!(text(&mut w).iter().any(|t| t == "Reflow"));
    // A press elsewhere, Esc and the button itself close it.
    click(&mut w, [200.0, 700.0, 4.0, 4.0]);
    assert!(!w.fold_open21() && w.control_rect("view.reflow").is_none());
    click(&mut w, b);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(!w.fold_open21());
    click(&mut w, b);
    click(&mut w, b);
    assert!(!w.fold_open21());
    // A command runs and closes it.
    click(&mut w, b);
    let r = w.control_rect("view.reflow").expect("shown");
    click(&mut w, r);
    assert!(!w.fold_open21());
    assert!(w.reflow_page11().is_some(), "reflowed");
}

#[test]
fn a_drop_down_opens_over_the_group() {
    let mut w = reader(1000.0);
    w.set_ribbon_tab(1, &Fixed);
    let b = narrow(&mut w, "fold.4");
    click(&mut w, b);
    let r = w.control_rect("menu.drawing").expect("shown");
    click(&mut w, r);
    assert!(w.menu.is_some() && w.fold_open21());
    // Esc closes the menu and the group with it.
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(w.menu.is_none() && !w.fold_open21());
}

#[test]
fn the_editor_takes_clicks_in_a_group_before_its_tools() {
    let mut w = editor(700.0);
    w.run("ed.editText", &Fixed);
    // Home: tools, view, edit, comment.
    w.r.set_ribbon_tab(0, &Fixed);
    let b = narrow(&mut w.r, "fold.3");
    assert!(matches!(
        kind(&w.r, "fold.3"),
        Some(Kind::Big(_, "pdfFold21.comment", _))
    ));
    let press = |w: &mut EditorWindow, r: [f32; 4]| {
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let p = Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        };
        w.handle(p, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
    };
    press(&mut w, b);
    let r = w.r.control_rect("tool.highlight").expect("shown");
    press(&mut w, r);
    assert!(!w.r.fold_open21());
    assert_eq!(
        w.r.current_tool(),
        crate::reader_window::Tool::Markup(bo_pdfread::AnnotKind::Highlight)
    );
}

#[test]
fn a_ribbon_too_wide_when_folded_scrolls() {
    let mut w = editor(480.0);
    w.r.set_ribbon_tab(4, &Fixed);
    let next = w.r.control_rect("fold.next").expect("scrolls");
    assert!(w.r.control_rect("fold.prev").is_none());
    let first = w.r.control_rect("fold.0").expect("Tools");
    let limit = next[0] + next[2];
    assert!(limit <= 480.0);
    let mut guard = 0;
    while let Some(r) = w.r.control_rect("fold.next") {
        click(&mut w.r, r);
        guard += 1;
        assert!(guard < 12);
    }
    assert!(w.r.control_rect("fold.0").is_none());
    assert!(w.r.controls.iter().any(|c| c.id == "fold.8"));
    while let Some(r) = w.r.control_rect("fold.prev") {
        click(&mut w.r, r);
    }
    assert_eq!(w.r.control_rect("fold.0"), Some(first));
}

#[test]
fn every_group_of_two_commands_has_a_name() {
    let mut w = editor(2400.0);
    for tab in 0..9 {
        w.r.set_ribbon_tab(tab, &Fixed);
        for (i, g) in super::groups(w.r.ribbon_items()).iter().enumerate() {
            let one = g.items.len() < 2;
            assert!(one || super::button(g, i).is_some(), "{tab} {:?}", g.items);
            if let Some((_, Kind::Big(_, label, _))) = super::button(g, i) {
                assert_ne!(w.r.t(label), label);
            }
        }
    }
}

#[test]
fn the_last_comment_commands_become_rows_first() {
    let mut w = reader(2400.0);
    w.set_ribbon_tab(1, &Fixed);
    let named = |w: &ReaderWindow| matches!(kind(w, "comment.keep"), Some(Kind::Row(_, l, _)) if !l.is_empty());
    let mut width = 2400.0;
    while matches!(kind(&w, "comment.keep"), Some(Kind::Big(..))) {
        width -= 20.0;
        w.handle(resize(width), &Fixed);
    }
    assert!(named(&w));
    assert!(matches!(kind(&w, "comment.summarize"), Some(Kind::Big(..))));
}

#[test]
fn a_narrow_title_bar_keeps_clear_of_the_window_buttons() {
    let mut w = reader(1500.0);
    let all = w.quick18().len();
    assert!(all > 4 && w.search[2] > 0.0);
    for width in [1500.0_f32, 920.0, 900.0, 700.0, 500.0] {
        w.handle(resize(width), &Fixed);
        let min = w.control_rect("win.min").expect("minimise")[0];
        assert!(
            w.search[2] <= 0.0 || w.search[0] + w.search[2] <= min,
            "{width}"
        );
        let more = w.control_rect("menu.quick18").expect("menu");
        assert!(more[0] + more[2] + 40.0 <= min, "{width}");
    }
    assert!(w.search[2] <= 0.0 && w.quick18().len() < all);
    // Ctrl+F then uses the search pane.
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    w.handle(Input::Key(Key::Letter('f'), ctrl), &Fixed);
    assert!(!w.search_focus && w.search_pane19() > 0.0);
}
