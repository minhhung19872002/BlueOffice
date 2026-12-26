//! Round 32: the editor's Print dialog and page ranges with labels.
use super::*;
use crate::editor_window::EditorWindow;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::ReaderWindow;
use crate::{Input, PdfWindow, Strings};
use bo_pdfread::{LabelStyle, PdfDocument};

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

fn dialog(editor: bool) -> PrintDialog {
    let mut d = PrintDialog::new(vec!["A".into()], None, 6, 0);
    if editor {
        d.for_editor();
    }
    d.set_view(0, [0.0, 0.0, 100.0, 100.0]);
    d.layout(&Fixed, (1600.0, 1000.0), 1.25);
    d
}

#[test]
fn ranges_are_written_with_labels() {
    let n = names(&["i", "ii", "iii", "1", "2", "3"]);
    assert_eq!(parse_labels("i - 3", &n), [0, 1, 2, 3, 4, 5]);
    assert_eq!(parse_labels("II, 2-3", &n), [1, 4, 5]);
    assert_eq!(parse_labels("2 -", &n), [4, 5]);
    assert_eq!(parse_labels("- ii", &n), [0, 1]);
    // No label: the page's number; nonsense is left out.
    assert_eq!(parse_labels("6; x; 9; ", &n), [5]);
    let n = names(&["A-1", "A-2", "B-1"]);
    assert_eq!(parse_labels("A-2", &n), [1]);
    assert_eq!(parse_labels("A-1-B-1", &n), [0, 1, 2]);
}

#[test]
fn the_pages_box_shows_labels_that_are_clear() {
    let mut d = dialog(false);
    d.set_page_labels(names(&["i", "ii", "iii", "1", "2", "3"]));
    assert_eq!(d.pages_text.iter().collect::<String>(), "i - 3");
    // A bookmark's pages come as numbers.
    d.set_pages("2 - 4");
    assert_eq!(d.pages_text.iter().collect::<String>(), "ii - 1");
    assert_eq!(d.pages(), [1, 2, 3]);
    d.pages_text.clear();
    let r = d.rect(Part::PagesText);
    d.press(r[0] + 5.0, r[1] + 5.0);
    d.text("iii,3");
    assert_eq!(d.pages(), [2, 5]);
    // The same label twice says nothing clear: numbers.
    let mut d = dialog(false);
    d.set_page_labels(names(&["1", "2", "1", "2", "3", "4"]));
    assert_eq!(d.pages_text.iter().collect::<String>(), "1 - 6");
    d.set_pages("3 - 4");
    assert_eq!(d.pages(), [2, 3]);
}

/// Places in units of the dialog.
fn unit(d: &PrintDialog, r: [f32; 4]) -> [f32; 4] {
    let s = d.scale;
    [
        (r[0] - d.frame[0]) / s,
        (r[1] - d.frame[1]) / s,
        r[2] / s,
        r[3] / s,
    ]
}

#[test]
fn the_editor_has_the_preview_at_the_left() {
    let mut d = dialog(true);
    assert_eq!((d.frame[2], d.frame[3]), (1335.0, 805.0));
    for h in [
        Handling::Scale,
        Handling::Tile,
        Handling::Multiple,
        Handling::Booklet,
    ] {
        d.handling = h;
        d.custom = true;
        d.layout(&Fixed, (1600.0, 1000.0), 1.25);
        let all: Vec<_> = d.parts.iter().map(|(p, r)| (*p, unit(&d, *r))).collect();
        for (k, (p, r)) in all.iter().enumerate() {
            assert!(r[0] >= 0.0 && r[0] + r[2] <= 1068.5, "{p:?} {r:?}");
            assert!(r[1] >= 0.0 && r[1] + r[3] <= 644.5, "{p:?} {r:?}");
            for (q, t) in &all[k + 1..] {
                let apart = r[0] + r[2] <= t[0] + 0.1
                    || t[0] + t[2] <= r[0] + 0.1
                    || r[1] + r[3] <= t[1] + 0.1
                    || t[1] + t[3] <= r[1] + 0.1;
                assert!(apart, "{h:?}: {p:?} {r:?} and {q:?} {t:?}");
            }
        }
        // Print Handling's controls are in its frame.
        let g = d.group_rect(Group32::Handling);
        for (p, r) in all.iter().filter(|(p, _)| {
            matches!(
                p,
                Part::PerSheet | Part::Border | Part::Labels | Part::Binding | Part::PaperByPage
            )
        }) {
            assert!(r[1] > g[1] && r[1] + r[3] < g[1] + g[3], "{p:?}");
            assert!(r[0] > g[0] && r[0] < g[0] + g[2], "{p:?}");
        }
    }
    let (preview, g) = (unit(&d, d.preview_rect), d.group_rect(Group32::Preview));
    assert!(preview[0] > g[0] && preview[0] + preview[2] < g[0] + g[2]);
    // The reader keeps its own.
    let d = dialog(false);
    assert_eq!((d.frame[2], d.frame[3]), (1535.0, 870.0));
    assert_eq!(d.orientation, Orientation::Portrait);
}

#[test]
fn auto_orientation_turns_pages_itself() {
    let mut d = dialog(true);
    assert_eq!(d.orientation, Orientation::Auto);
    let press = |d: &mut PrintDialog, p: Part| {
        let r = d.rect(p);
        d.press(r[0] + 4.0, r[1] + 4.0)
    };
    d.rotate = false;
    press(&mut d, Part::Rotate);
    assert!(!d.rotate, "grey");
    assert!(!d.tab_order().contains(&Part::Rotate));
    let s = d.settings().expect("settings");
    assert!(s.auto_rotate);
    assert_eq!(s.orientation, Orientation::Auto);
    // A landscape first page: landscape paper in the preview.
    d.set_page_sizes(vec![(792.0, 612.0); 6]);
    assert!(d.paper().size.0 > d.paper().size.1);
    d.orientation = Orientation::Portrait;
    assert!(!d.settings().expect("settings").auto_rotate);
    press(&mut d, Part::Rotate);
    assert!(d.rotate);
}

fn labelled() -> PdfDocument {
    let mut doc = PdfDocument::open(pdf(5), bo_pdfread::standard_fonts()).expect("pdf");
    doc.set_page_labels(0, 1, LabelStyle::RomanLower, "", 1)
        .expect("labels");
    doc.set_page_labels(2, 4, LabelStyle::Decimal, "", 1)
        .expect("labels");
    doc
}

#[test]
fn both_apps_open_it_with_labels() {
    let mut r = ReaderWindow::new("en-US");
    let mut e = EditorWindow::new("en-US");
    let (width, height) = (1500.0, 1100.0);
    r.handle(Input::Resize { width, height }, &Fixed);
    PdfWindow::handle(&mut e, Input::Resize { width, height }, &Fixed);
    r.open(labelled(), "a.pdf", None);
    PdfWindow::open(&mut e, labelled(), "a.pdf", None);
    r.open_print(vec!["A".into()], None, &Fixed);
    PdfWindow::open_print(&mut e, vec!["A".into()], None, &Fixed);
    for (w, editor) in [(&r, false), (&e.r, true)] {
        let d = w.print_dialog().expect("dialog");
        assert_eq!(d.editor, editor);
        assert_eq!(d.pages_text.iter().collect::<String>(), "i - 3");
        assert_eq!(d.pages().len(), 5);
        let mut p = Rec::default();
        let s = Strings::load("en-US");
        d.paint(&mut p, w.theme(), &s, (1500.0, 1100.0), true);
        for t in ["i - 3", "/ 5", "Page 1 of 5"] {
            assert!(p.texts.iter().any(|x| x == t), "{t}");
        }
        let auto = p.texts.iter().any(|x| x == "Auto portrait/landscape");
        assert_eq!(auto, editor);
    }
}
