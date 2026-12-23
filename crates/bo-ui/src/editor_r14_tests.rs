//! Round 14 of BlueEditor: Keep Tool Selected, the Find box's menus, Security and Fields.
use crate::editor_comment::CommentTool;
use crate::editor_fields12::tests::form_window;
use crate::editor_tests::{Fixed, Rec};
use crate::reader_window::r19::Row19;
use crate::reader_window::Panel;
use crate::{EditorWindow, Input, Key, Mods};

fn press(w: &mut EditorWindow, x: f32, y: f32) {
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
}

fn comments(w: &EditorWindow) -> usize {
    w.view().map_or(0, |v| v.doc().comment_threads().len())
}

fn row(w: &mut EditorWindow, want: Row19) -> (f32, f32) {
    let mut p = Rec::default();
    w.paint(&mut p);
    let r =
        w.r.r19
            .rows
            .iter()
            .find(|r| r.1 == want)
            .map(|r| r.0)
            .expect("row");
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

#[test]
fn editor_comment_tools_end_after_one_comment_unless_kept() {
    let mut w = form_window(1);
    let d = w.r.doc_area();
    let (x, y) = (d[0] + d[2] / 2.0, d[1] + d[3] / 2.0);
    let draw = |w: &mut EditorWindow, dy: f32| {
        press(w, x, y + dy);
        w.handle(
            Input::Drag {
                x: x + 60.0,
                y: y + dy + 30.0,
            },
            &Fixed,
        );
        w.handle(
            Input::Release {
                x: x + 60.0,
                y: y + dy + 30.0,
            },
            &Fixed,
        );
    };
    w.run("cm.rect", &Fixed);
    assert_eq!(w.comment.tool, Some(CommentTool::Rectangle));
    draw(&mut w, 0.0);
    assert_eq!((comments(&w), w.comment.tool), (1, None));
    w.run("cm.rect", &Fixed);
    w.run("comment.keep", &Fixed);
    draw(&mut w, 50.0);
    assert_eq!(
        (comments(&w), w.comment.tool),
        (2, Some(CommentTool::Rectangle))
    );
    // The pencil stays on without the button.
    w.run("cm.pencil", &Fixed);
    assert_eq!(w.r.enabled19("comment.keep"), Some(false));
}

#[test]
fn typed_text_ends_the_typewriter() {
    let mut w = form_window(1);
    let d = w.r.doc_area();
    let (x, y) = (d[0] + d[2] / 2.0, d[1] + d[3] / 2.0);
    w.run("cm.typewriter", &Fixed);
    press(&mut w, x, y);
    w.handle(Input::Text("note".into()), &Fixed);
    assert!(w.tw.is_some());
    press(&mut w, x, y + 80.0);
    assert_eq!(comments(&w), 1);
    assert!(w.tw.is_none());
    assert_eq!(w.comment.tool, None);
}

#[test]
fn fields_panel_lists_selects_and_orders() {
    let mut w = form_window(2);
    w.run("nav.fields", &Fixed);
    assert_eq!(w.r.panel(), Some(Panel::Fields));
    let (x, y) = row(&mut w, Row19::Page(0));
    press(&mut w, x, y);
    let (x, y) = row(&mut w, Row19::Field(1));
    press(&mut w, x, y);
    assert!(w.f11.show);
    assert_eq!(w.f11.selected.len(), 1);
    assert_eq!(w.f11.selected[0].name, "city");
    assert_eq!(w.r.r19.field, Some(1));
    // "city" before "name".
    let first = |w: &mut EditorWindow| {
        let mut p = Rec::default();
        w.paint(&mut p);
        w.r.r19
            .rows
            .iter()
            .find(|r| matches!(r.1, Row19::Field(_)))
            .map(|r| r.1)
    };
    assert_eq!(first(&mut w), Some(Row19::Field(0)));
    w.run("fields19.alpha", &Fixed);
    assert_eq!(first(&mut w), Some(Row19::Field(1)));
    // The tab order of the field's page.
    w.run("fld19.tabs.C", &Fixed);
    assert_eq!(w.view().expect("view").doc().tab_order(0), "C");
    w.run("fld19.tabs.none", &Fixed);
    assert_eq!(w.view().expect("view").doc().tab_order(0), "");
    // Leaving the panel ends the field selection.
    w.run("nav.fields", &Fixed);
    assert!(!w.f11.show && w.f11.selected.is_empty());
}

#[test]
fn security_panel_opens_the_permission_details() {
    let mut w = form_window(1);
    w.run("nav.security", &Fixed);
    let (x, y) = row(&mut w, Row19::Details);
    let r = w.r.r19.rows[0].0;
    press(&mut w, x.min(r[0] + 20.0), y);
    assert!(w.bs.open);
    assert_eq!((w.bs.page, w.bsp12.sub), ("bs.properties", 2));
}

#[test]
fn find_box_menus_search_bookmarks_and_comments() {
    let mut w = form_window(1);
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1100.0,
        },
        &Fixed,
    );
    let b = w.r.search;
    let kind = w.r.control_rect("menu.findKind19").expect("kinds");
    let more = w.r.control_rect("menu.findMore19").expect("options");
    assert!(kind[0] + kind[2] <= b[0] && more[0] >= b[0] + b[2]);
    assert!(more[0] + more[2] <= 1500.0);
    assert_eq!(w.r.menu19("menu.findKind19").map(|v| v.len()), Some(4));
    assert_eq!(w.r.menu19("menu.findMore19").map(|v| v.len()), Some(5));
    w.run("search.advanced", &Fixed);
    let width = w.r.right_pane_rect()[2];
    assert!(width > 100.0);
    // The pane shows the search, not the Format pane; the Note tool leaves it there.
    let texts = |w: &mut EditorWindow| {
        let mut p = Rec::default();
        w.paint(&mut p);
        p.texts
    };
    let t = texts(&mut w);
    assert!(t.iter().any(|t| t == "Advanced Search"), "{t:?}");
    assert!(!t.iter().any(|t| t == "Appearance"), "{t:?}");
    let scale = w.view().map(crate::ReaderView::scale);
    w.run("tool.note", &Fixed);
    w.handle(Input::Tick, &Fixed);
    assert_eq!(w.view().map(crate::ReaderView::scale), scale);
    let c = w.r.search_close19().expect("close");
    assert!((w.r.right_pane_rect()[2] - width).abs() < 0.1);
    assert!(texts(&mut w).iter().any(|t| t == "Advanced Search"));
    // Its buttons work with the Note tool on.
    press(&mut w, c[0] + c[2] / 2.0, c[1] + c[3] / 2.0);
    assert!(w.r.search_pane19() <= 0.0);
    // It replaces the properties an ended comment tool left.
    w.run("tool.hand", &Fixed);
    w.run("cmt8.props", &Fixed);
    assert!(texts(&mut w).iter().any(|t| t == "Appearance"));
    w.run("search.advanced", &Fixed);
    let t = texts(&mut w);
    assert!(t.iter().any(|t| t == "Advanced Search"), "{t:?}");
    assert!(!t.iter().any(|t| t == "Appearance"), "{t:?}");
    w.run("find19.redact", &Fixed);
    assert_eq!(w.form8.len(), 1);
}

/// Placing one comment leaves the page where it was: the Format pane stays (checked on the
/// reference: 69.02 % before the note, with it and after the click that deselects it).
#[test]
fn one_comment_neither_moves_nor_rescales_the_page() {
    for pane in [false, true] {
        let mut w = form_window(1);
        w.run("zoom.width", &Fixed);
        w.run("cm.rect", &Fixed);
        if pane {
            w.run("cmt8.props", &Fixed);
        }
        w.handle(Input::Tick, &Fixed);
        let place = |w: &EditorWindow| {
            let v = w.view().expect("view");
            (v.page_rect(0), v.scale(), w.r.right_pane_rect())
        };
        let before = place(&w);
        assert_eq!(before.2[2] > 100.0, pane);
        let r = before.0.expect("page");
        let (x, y) = (r[0] + 200.0, r[1] + 200.0);
        press(&mut w, x, y);
        for input in [
            Input::Drag {
                x: x + 80.0,
                y: y + 50.0,
            },
            Input::Release {
                x: x + 80.0,
                y: y + 50.0,
            },
        ] {
            w.handle(input, &Fixed);
        }
        assert_eq!((comments(&w), w.comment.tool), (1, None));
        assert_eq!(place(&w), before);
        w.handle(Input::Tick, &Fixed);
        assert_eq!(place(&w), before);
        if pane {
            // Only × works now, and it closes the pane.
            let mut p = Rec::default();
            w.paint(&mut p);
            assert_eq!(w.pane.hits.len(), 1);
            let h = w.pane.hits[0].0;
            press(&mut w, h[0] + 4.0, h[1] + 4.0);
            assert!(w.r.right_pane_rect()[2] < 20.0);
        }
    }
}

#[test]
fn the_comment_options_menu_opens_the_properties() {
    let mut w = form_window(1);
    w.run("cm.rect", &Fixed);
    w.run("menu.commentOptions", &Fixed);
    assert_eq!(w.r.open_menu_id(), Some("menu.commentOptions"));
    w.handle(Input::Key(crate::Key::Down, crate::Mods::default()), &Fixed);
    w.handle(
        Input::Key(crate::Key::Enter, crate::Mods::default()),
        &Fixed,
    );
    assert!(w.r.right_pane_rect()[2] > 0.0);
}

/// Measured on the reference: the strip comes with the first comment tool and stays with Hand;
/// a click opens the pane, × folds it again.
#[test]
fn the_format_strip_comes_with_a_comment_tool_and_opens_the_pane() {
    let mut w = form_window(1);
    w.handle(Input::Tick, &Fixed);
    assert!(w.r.right_pane_rect()[2] <= 0.0);
    w.run("cm.rect", &Fixed);
    w.handle(Input::Tick, &Fixed);
    let strip = w.r.right_pane_rect();
    assert!((strip[2] - 18.0).abs() < 1.0, "{strip:?}");
    w.run("tool.hand", &Fixed);
    w.handle(Input::Tick, &Fixed);
    assert_eq!(w.r.right_pane_rect(), strip);
    press(&mut w, strip[0] + 8.0, strip[1] + 200.0);
    w.handle(Input::Tick, &Fixed);
    assert!(w.r.right_pane_rect()[2] > 100.0);
    w.paint(&mut Rec::default());
    let h = w.pane.hits.last().expect("close").0;
    press(&mut w, h[0] + 4.0, h[1] + 4.0);
    w.handle(Input::Tick, &Fixed);
    assert_eq!(w.r.right_pane_rect(), strip);
}

#[test]
fn the_format_pane_sets_the_look_of_new_notes() {
    let mut w = form_window(1);
    w.run("tool.note", &Fixed);
    let strip = w.r.right_pane_rect();
    press(&mut w, strip[0] + 8.0, strip[1] + 200.0);
    // The swatch and the opacity box open their menus.
    for (box_, item) in [
        ("fmt.cColor", "fmt.cColor.5"),
        ("fmt.cOpacity", "fmt.cOpacity.50"),
    ] {
        w.paint(&mut Rec::default());
        let h = w.pane.hits.iter().find(|h| h.1 == box_).expect("box").0;
        press(&mut w, h[0] + 4.0, h[1] + 4.0);
        assert!(w.r.modal_open(), "{box_}");
        if box_ == "fmt.cOpacity" {
            // Drawn over the pane, not under it.
            let mut rec = Rec::default();
            w.paint(&mut rec);
            let last = |t: &str| rec.texts.iter().rposition(|x| x == t);
            assert!(last("25%") > last("Appearance"), "{:?}", rec.texts);
        }
        w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        w.run(item, &Fixed);
    }
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(rec.texts.iter().any(|t| t == "50%"), "{:?}", rec.texts);
    assert!(!rec.texts.iter().any(|t| t == "Thickness"));
    let style = w.r.r16.style;
    let first = crate::reader_window::r16::NoteStyle::default();
    assert_eq!(style.opacity, 50);
    assert_ne!(style.colour, first.colour);
}
