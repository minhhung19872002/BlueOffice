//! Round 16 of BlueEditor: the Format pane of text markup and notes, and dialogs over it.
use crate::editor_tests::{pdf, Fixed, Rec};
use crate::{EditorWindow, Input, Key, Mods};
use bo_pdfread::{AnnotKind, PdfDocument, NOTE_ICONS};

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
    let doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "one.pdf", None);
    w
}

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
    w.handle(Input::Release { x, y }, &Fixed);
}

/// Click a control of the pane as painted.
fn click(w: &mut EditorWindow, cmd: &str) {
    w.paint(&mut Rec::default());
    let r = w.pane.hits.iter().find(|h| h.1 == cmd).expect("control").0;
    press(w, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
}

fn open_pane(w: &mut EditorWindow) {
    let strip = w.r.right_pane_rect();
    press(w, strip[0] + 8.0, strip[1] + 200.0);
    assert!(w.r.right_pane_rect()[2] > 100.0);
}

#[test]
fn text_markup_takes_the_panes_colour_and_opacity() {
    let mut w = editor();
    w.run("tool.underline", &Fixed);
    open_pane(&mut w);
    // The measured colour to start with, then a tile, the palette and the slider.
    let look = |w: &EditorWindow| w.r.markup_look21(AnnotKind::Underline);
    assert_eq!(look(&w), ([75, 153, 255], 100));
    click(&mut w, "fmt.m.tile.2");
    assert_eq!(look(&w), ([0, 255, 0], 100));
    click(&mut w, "fmt.m.color");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    let last = |t: &str| rec.texts.iter().rposition(|x| x == t);
    assert!(last("Standard Colors") > last("Highlight Style"));
    let cell = rec
        .rects
        .iter()
        .rfind(|r| r.1 == bo_render::Rgba(0, 111, 189, 255))
        .expect("cell")
        .0;
    press(&mut w, cell[0] + 3.0, cell[1] + 3.0);
    assert_eq!(look(&w), ([0, 111, 189], 100));
    click(&mut w, "fmt.m.opacity");
    // The slider's track: 160 px at 125 %.
    let mut rec = Rec::default();
    w.paint(&mut rec);
    let accent = w.r.theme().accent;
    let track = rec
        .rects
        .iter()
        .rfind(|r| r.1 == accent && (r.0[2] - 160.0).abs() < 1.0)
        .expect("track")
        .0;
    press(&mut w, track[0] + 80.0, track[1] + 1.0);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!(look(&w).1, 50);
    // Other tools keep theirs.
    assert_eq!(
        w.r.markup_look21(AnnotKind::Highlight),
        ([255, 237, 0], 100)
    );
    // Drag over the page's text: the comment has both.
    w.paint(&mut Rec::default());
    let v = w.view().expect("view");
    let (r, s) = (v.page_rect(0).expect("page"), v.px_per_pt());
    let at = |x: f32| (r[0] + x * s, r[1] + 84.0 * s);
    let ((x, y), (x1, y1)) = (at(74.0), at(130.0));
    w.handle(
        Input::Press {
            x,
            y,
            count: 1,
            shift: false,
        },
        &Fixed,
    );
    w.handle(Input::Drag { x: x1, y: y1 }, &Fixed);
    w.handle(Input::Release { x: x1, y: y1 }, &Fixed);
    let list = w.view().expect("view").doc().annotations();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].kind, AnnotKind::Underline);
    assert_eq!(list[0].color, [0, 111, 189]);
    let bytes = w.view_mut().expect("view").doc_mut().save().expect("saves");
    let has = |t: &[u8]| bytes.windows(t.len()).any(|b| b == t);
    assert!(has(b"/CA 0.5"));
}

#[test]
fn a_note_gets_the_icon_picked_in_the_pane() {
    let mut w = editor();
    w.run("tool.note", &Fixed);
    open_pane(&mut w);
    let icons = |w: &mut EditorWindow| {
        w.paint(&mut Rec::default());
        let n = |h: &&([f32; 4], &str)| h.1.starts_with("fmt.n.icon.");
        w.pane.hits.iter().filter(n).count()
    };
    assert_eq!(icons(&mut w), 6);
    click(&mut w, "fmt.n.more");
    assert_eq!(icons(&mut w), NOTE_ICONS.len());
    click(&mut w, "fmt.n.icon.7");
    assert_eq!(w.r.r16.style.icon, 7);
    click(&mut w, "fmt.n.more");
    assert_eq!(icons(&mut w), 6);
    click(&mut w, "fmt.m.color");
    // "Automatic" is the first row of the palette: the colour notes start with.
    w.r.r16.style.colour = [1, 2, 3];
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(rec.texts.iter().any(|t| t == "Automatic"));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(!w.r.modal_open());
}

#[test]
fn the_pane_greys_when_the_tool_ends_and_dialogs_dim_it() {
    let mut w = editor();
    w.run("tool.highlight", &Fixed);
    open_pane(&mut w);
    w.run("tool.hand", &Fixed);
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(rec.texts.iter().any(|t| t == "Highlight Style"));
    assert_eq!(w.pane.hits.len(), 1, "{:?}", w.pane.hits);
    // A dialog of the shared window: its dimming comes after the pane's background.
    w.run("comment.searchHighlight", &Fixed);
    let mut rec = Rec::default();
    w.paint(&mut rec);
    let pane = w.r.right_pane_rect();
    let back = rec.rects.iter().rposition(|r| r.0 == pane).expect("pane");
    let dim = rec
        .rects
        .iter()
        .rposition(|r| r.0[2] >= 1500.0 && r.1 .3 < 255)
        .expect("dimming");
    assert!(dim > back, "{dim} {back}");
}

#[test]
fn a_new_document_asks_to_be_saved_when_closed() {
    let mut w = EditorWindow::new("en-US");
    let doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    w.open_new(doc, "Untitled.pdf");
    assert!(!w.close_requested());
    assert!(w.close_box.is_some());
}
