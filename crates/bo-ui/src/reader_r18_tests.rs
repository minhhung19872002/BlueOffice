//! Round 18: window frame, collapsing ribbon, Comment tab squeeze, quick access menu.
use crate::reader_tests::{pdf, Fixed};
use crate::reader_window::ReaderWindow;
use crate::{EditorWindow, Input, Key, Mods, PdfWindow, ReaderRequest};
use bo_pdfread::PdfDocument;

fn size(w: &mut dyn PdfWindow, width: f32) {
    w.handle(
        Input::Resize {
            width,
            height: 1100.0,
        },
        &Fixed,
    );
}

fn reader(width: f32) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    size(&mut w, width);
    for name in ["one.pdf", "two.pdf"] {
        let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
        w.open(doc, name, None);
    }
    w
}

fn click(w: &mut ReaderWindow, x: f32, y: f32, count: u8) {
    w.handle(
        Input::Press {
            x,
            y,
            count,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Release { x, y }, &Fixed);
}

#[test]
fn the_frame_goes_when_the_window_is_maximised() {
    let mut w = reader(1500.0);
    assert!((w.frame18() - 9.0).abs() < 0.1);
    let framed = w.control_rect("tool.hand").expect("hand");
    w.handle(Input::Maximized(true), &Fixed);
    let full = w.control_rect("tool.hand").expect("hand");
    assert!(w.frame18().abs() < f32::EPSILON);
    assert!((framed[0] - full[0] - 9.0).abs() < 0.1);
    assert!((framed[1] - full[1] - 9.0).abs() < 0.1);
}

#[test]
fn the_ribbon_collapses_and_shows_for_one_use() {
    let mut w = reader(1500.0);
    let open = w.doc_area();
    w.handle(
        Input::Key(
            Key::F(1),
            Mods {
                ctrl: true,
                ..Mods::default()
            },
        ),
        &Fixed,
    );
    assert!(w.ribbon_hidden18() && w.control_rect("tool.hand").is_none());
    assert!(w.doc_area()[1] < open[1] - 80.0);
    // A tab shows the ribbon until a press on the document.
    let tab = w.tab_rects[2];
    click(&mut w, tab[0] + 5.0, tab[1] + 5.0, 1);
    assert!(w.control_rect("tool.note").is_some());
    let d = w.doc_area();
    click(&mut w, d[0] + 5.0, d[1] + 300.0, 1);
    assert!(w.control_rect("tool.note").is_none());
    // A double click brings it back for good.
    click(&mut w, tab[0] + 5.0, tab[1] + 5.0, 1);
    click(&mut w, tab[0] + 5.0, tab[1] + 5.0, 2);
    assert!(!w.r18.hidden && w.control_rect("tool.note").is_some());
}

#[test]
fn comment_groups_become_rows_from_the_right() {
    let tall = |w: &ReaderWindow, id: &str| w.control_rect(id).expect(id)[3] > 60.0;
    let mut w = reader(2400.0);
    w.set_ribbon_tab(1, &Fixed);
    assert!(tall(&w, "comment.summarize") && tall(&w, "comment.keep"));
    let mut last = 4;
    for width in [2400.0_f32, 1600.0, 1400.0, 1250.0] {
        size(&mut w, width);
        let states = [
            tall(&w, "tool.note"),
            tall(&w, "draw.callout"),
            tall(&w, "menu.drawing"),
            tall(&w, "comment.summarize"),
        ];
        // Large groups come first: once one is rows, so are those right of it.
        let large = states.iter().take_while(|s| **s).count();
        assert!(states[large..].iter().all(|s| !*s), "{width}: {states:?}");
        assert!(large <= last);
        last = large;
        // Every command stays, whatever the width.
        for id in ["comment.fdfMail", "menu.commentOptions", "comment.keep"] {
            assert!(w.control_rect(id).is_some(), "{id} at {width}");
        }
    }
    assert!(last < 4);
    // Narrower than all rows: one button that shows the group's commands.
    size(&mut w, 800.0);
    let b = w.control_rect("fold.8").expect("one button");
    assert!(w.control_rect("comment.summarize").is_none());
    click(&mut w, b[0] + 4.0, b[1] + 4.0, 1);
    assert!(w.control_rect("comment.summarize").is_some());
}

#[test]
fn quick_access_and_document_list_menus() {
    let mut w = reader(1500.0);
    let undo = w.control_rect("edit.undo").expect("undo");
    w.run_command("quick18.2", &Fixed);
    assert!(w.control_rect("file.print").is_none());
    assert!(w.control_rect("edit.undo").expect("undo")[0] < undo[0]);
    let saved = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::SavePreferences(t) => Some(t),
        _ => None,
    });
    let mut again = reader(1500.0);
    again.set_preferences(&saved.expect("stored"));
    size(&mut again, 1499.0);
    assert!(again.control_rect("file.print").is_none());
    // The list at the end of the document tabs goes to a document.
    let list = w.control_rect("menu.docTabs18").expect("list");
    click(&mut w, list[0] + 4.0, list[1] + 4.0, 1);
    assert!(w.menu.is_some());
    w.menu = None;
    w.run_command("docTab18.0", &Fixed);
    assert_eq!(w.title().split(" - ").next(), Some("one.pdf"));
}

#[test]
fn every_tab_ends_with_a_separator() {
    let mut w = reader(1900.0);
    for tab in 0..7 {
        w.set_ribbon_tab(tab, &Fixed);
        let right = w
            .controls
            .iter()
            .filter(|c| c.r[3] > 60.0 && !matches!(c.kind, super::Kind::Win(_)))
            .max_by(|a, b| a.r[0].total_cmp(&b.r[0]))
            .expect("ribbon");
        assert!(matches!(right.kind, super::Kind::Sep), "tab {tab}");
    }
}

#[test]
fn the_editor_offers_new_and_a_document_list() {
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    size(&mut w, 1500.0);
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "one.pdf", None);
    size(&mut w, 1501.0);
    // No frame: the first button starts 5 px from the window's edge.
    let hand = w.r.control_rect("tool.hand").expect("hand");
    assert!((hand[0] - 5.0).abs() < 1.1, "{hand:?}");
    assert!(w.r.control_rect("menu.docTabs18").is_some());
    let new = w.r.control_rect("file.new18").expect("new");
    let (x, y) = (new[0] + 4.0, new[1] + 4.0);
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
    // The host opens it.
    assert!(w.take_requests().iter().any(
        |r| matches!(r, ReaderRequest::OpenDocument { bytes, .. } if bytes.starts_with(b"%PDF"))
    ));
}

#[test]
fn the_editor_shows_the_attachments_panel() {
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    size(&mut w, 1500.0);
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "one.pdf", None);
    size(&mut w, 1501.0);
    // Round 14: the editor always offers Layers, as the reference editor does.
    assert!(w.r.control_rect("nav.layers").is_some());
    w.r.run_command("nav.attachments", &Fixed);
    assert!(w.r.panel8(crate::reader_window::Panel::Attachments));
    w.r.panel_command8("att.add", &Fixed);
    size(&mut w, 1500.0);
    // The editor's own File Attachment tool takes over.
    assert_eq!(
        w.comment.tool,
        Some(crate::editor_comment::CommentTool::File)
    );
}
