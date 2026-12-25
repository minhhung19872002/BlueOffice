//! Tests of round 29: the Portfolio tab, its views, folders, preview and table of contents.
use super::{Pane29, Preview29, TAB};
use crate::editor_ask29::Dlg29;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::Val;
use crate::editor_portfolio::{size_label, Entry29, Hit29, PortfolioView};
use crate::editor_tests::{window, Fixed, Rec, Store};
use crate::reader_tests::pdf;
use crate::{EditorWindow, Input, Key, Mods, ReaderRequest};
use bo_pdfread::{FolioView, PdfDocument};
use std::path::PathBuf;

fn folio() -> PdfDocument {
    let mut d = PdfDocument::open(
        crate::editor_actions::blank_pdf(),
        bo_pdfread::standard_fonts(),
    )
    .expect("pdf");
    d.make_portfolio().expect("portfolio");
    d.embed_files(&[
        ("b.txt".into(), b"hello\nworld".to_vec(), String::new()),
        ("a.pdf".into(), pdf(3), String::new()),
    ])
    .expect("files");
    d.write_cover(0, &["Cover".into()]).expect("cover");
    PdfDocument::open(d.save().expect("bytes"), bo_pdfread::standard_fonts()).expect("again")
}

fn open() -> EditorWindow {
    let mut w = window(1);
    w.open(folio(), "folio.pdf", None);
    w
}

fn view(w: &EditorWindow) -> &PortfolioView {
    w.five.portfolio.as_ref().expect("portfolio")
}

/// A frame as the host makes it: pictures, then paint, until nothing is left to do.
fn frame(w: &mut EditorWindow) -> Rec {
    let mut store = Store::default();
    let mut rec = Rec::default();
    for _ in 0..200 {
        let more = w.prepare(&mut store);
        rec = Rec::default();
        w.paint(&mut rec);
        if !more {
            break;
        }
    }
    rec
}

fn press(w: &mut EditorWindow, r: [f32; 4], count: u32) {
    let (x, y) = (r[0] + 40.0, r[1] + r[3] / 2.0);
    let shift = false;
    w.handle(
        Input::Press {
            x,
            y,
            count: count.try_into().expect("count"),
            shift,
        },
        &Fixed,
    );
}

fn hit(w: &EditorWindow, what: Hit29) -> [f32; 4] {
    view(w).hits.iter().find(|h| h.1 == what).expect("shown").0
}

fn has(rec: &Rec, text: &str) -> bool {
    rec.texts.iter().any(|t| t == text)
}

#[test]
fn a_portfolio_brings_its_tab_and_takes_it_away() {
    let mut w = open();
    assert!(w.r.has_tab29(TAB));
    assert!(
        w.r.control_rect("folio29.layout").is_some(),
        "its tab is shown"
    );
    // Another document: the tab goes, and comes back with the portfolio as it was.
    w.run("folio29.layout", &Fixed);
    w.r.select_tab(0);
    w.handle(Input::Tick, &Fixed);
    w.sync();
    assert!(!w.r.has_tab29(TAB));
    assert!(w.five.portfolio.is_none());
    w.r.select_tab(1);
    w.sync();
    assert!(w.r.has_tab29(TAB));
    assert!(view(&w).tiles);
}

#[test]
fn files_are_shown_sorted_previewed_and_drawn() {
    let mut w = open();
    let rec = frame(&mut w);
    for t in ["Name", "Created", "Compressed Size", "Order", "11 Bytes"] {
        assert!(has(&rec, t), "{t}: {:?}", rec.texts);
    }
    // The first file is chosen and shown at once.
    assert_eq!(view(&w).picked(), Some(Entry29::File(0)));
    assert!(matches!(&w.folio29.preview, Preview29::Doc(d) if d.view.page_count() == 3));
    assert_eq!(view(&w).files[0].name, "a.pdf");
    // Descending by name: the text file first.
    let r = hit(&w, Hit29::Column(0));
    press(&mut w, r, 1);
    press(&mut w, r, 1);
    frame(&mut w);
    assert_eq!(view(&w).lines, [Entry29::File(1), Entry29::File(0)]);
    let r = view(&w).rows[0];
    press(&mut w, r, 1);
    let rec = frame(&mut w);
    assert!(has(&rec, "hello") && has(&rec, "world"));
    // The PDF's pages are drawn, in the preview and as pictures of the cards.
    w.handle(Input::Key(Key::Down, Mods::default()), &Fixed);
    frame(&mut w);
    assert!(matches!(&w.folio29.preview, Preview29::Doc(d) if d.view.page_count() == 3));
    w.run("folio29.layout", &Fixed);
    frame(&mut w);
    assert_eq!(view(&w).pane(), Pane29::Right);
    assert!(w.folio29.card(0).is_some_and(|c| c.view.has_image(0)));
    assert!(
        w.folio29.card(1).is_none(),
        "a text file has a sheet instead"
    );
    w.run("folio29.pane.2", &Fixed);
    let rec = frame(&mut w);
    assert!(rec.texts.iter().any(|t| t == "b.txt"));
    assert_eq!(view(&w).preview[2], 0.0);
}

#[test]
fn folders_are_made_entered_filled_and_removed() {
    let mut w = open();
    w.run("folio29.new", &Fixed);
    assert!(matches!(
        w.form8.last(),
        Some((_, FormWhat::D29(Dlg29::FolioNew)))
    ));
    let form = |w: &mut EditorWindow, id, s: &str| {
        let f = &mut w.form8.last_mut().expect("dialog").0;
        f.set(id, Val::Text(s.into()));
    };
    form(&mut w, "name", "Drawings");
    w.form8_button("ok");
    let rec = frame(&mut w);
    assert!(has(&rec, "Drawings (0)"));
    let r = view(&w).rows[2];
    press(&mut w, r, 2);
    assert_ne!(view(&w).folder, 0);
    // A disk folder with a folder in it goes in with both.
    let dir = std::env::temp_dir().join(format!("bo-folio29-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).expect("folder");
    std::fs::write(dir.join("one.txt"), b"1").expect("file");
    std::fs::write(dir.join("in").join("two.txt"), b"2").expect("file");
    w.file_picked("folio29dir", &dir, &[]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(view(&w).files.len(), 4);
    assert_eq!(view(&w).folders.len(), 3);
    let steps = w.view().expect("view").doc().can_undo();
    assert!(steps);
    w.undo(true);
    assert_eq!((view(&w).files.len(), view(&w).folders.len()), (2, 1));
    // A file picked goes into the folder shown; its description can be written.
    w.folio_put29(&[("note.txt".into(), b"n".to_vec(), String::new())]);
    frame(&mut w);
    let r = view(&w).rows[0];
    press(&mut w, r, 1);
    w.folio_info29();
    form(&mut w, "note", "To check");
    w.form8_button("ok");
    let rec = frame(&mut w);
    assert!(has(&rec, "To check"), "{:?}", rec.texts);
    // Home, then the folder with its file away.
    let r = hit(&w, Hit29::Path(0));
    press(&mut w, r, 1);
    frame(&mut w);
    let r = view(&w).rows[2];
    press(&mut w, r, 1);
    w.handle(Input::Key(Key::Delete, Mods::default()), &Fixed);
    assert_eq!((view(&w).files.len(), view(&w).folders.len()), (2, 0));
}

#[test]
fn the_default_view_and_the_contents_are_in_the_file() {
    let mut w = open();
    w.run("folio29.start.1", &Fixed);
    let kept = w.with_doc(bo_pdfread::PdfDocument::save).expect("bytes");
    let d = PdfDocument::open(kept, bo_pdfread::standard_fonts()).expect("pdf");
    assert_eq!(d.folio_view(), Some(FolioView::Layout));
    let mut other = window(1);
    other.open(d, "again.pdf", None);
    assert!(view(&other).tiles && !view(&other).cover);
    w.run("folio29.toc", &Fixed);
    w.form8_button("ok");
    assert_eq!(w.view().expect("view").page_count(), 2);
    assert!(view(&w).cover, "the cover sheet with the new page shows");
    w.sync();
    assert!(!w.r.enabled("folio29.files") && w.r.enabled("folio29.layout"));
}

#[test]
fn open_documents_and_the_clipboards_picture_go_in() {
    let mut w = open();
    w.run("folio29.tabs", &Fixed);
    w.form8_button("ok");
    assert_eq!(view(&w).files.len(), 3);
    w.take_requests();
    w.run("folio29.clip", &Fixed);
    let asked = w.take_requests();
    let ask = ReaderRequest::Command("host.clipboardImage".into());
    assert!(asked.contains(&ask));
    // A picture that cannot be read says so and changes nothing.
    w.file_picked("clipboardImage", &PathBuf::from("x"), b"none");
    assert_eq!(view(&w).files.len(), 3);
}

#[test]
fn sizes_have_four_figures() {
    assert_eq!(size_label(31), "31 Bytes");
    assert_eq!(size_label(8854), "8.646 KB");
    assert_eq!(size_label(101_284), "98.91 KB");
    assert_eq!(size_label(3 << 20), "3.000 MB");
}

#[test]
fn the_buttons_of_the_tab_have_labels_of_one_or_two_lines() {
    let w = open();
    for (id, kind) in super::folio_items29() {
        let crate::reader_window::Kind::Big(_, key, _) = kind else {
            continue;
        };
        let text = w.t(key);
        // The ribbon breaks a label at its last space, not at a line break of the text.
        assert!(!text.contains('\n'), "{id}: {text:?}");
    }
}

#[test]
fn a_menu_over_the_list_takes_its_clicks() {
    let mut w = open();
    w.run("folio29.details", &Fixed);
    frame(&mut w);
    let r = w.r.control_rect("folio29.pane").expect("shown");
    let click = |w: &mut EditorWindow, x: f32, y: f32| {
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
    };
    click(&mut w, r[0] + r[2] / 2.0, r[1] + r[3] - 6.0);
    assert!(w.r.open_menu_id().is_some(), "the menu of Preview Pane");
    let before = view(&w).picked();
    // A click beside the menu closes it and chooses nothing in the list.
    let row = *view(&w).rows.last().expect("a line");
    click(&mut w, row[0] + 60.0, row[1] + 5.0);
    assert!(w.r.open_menu_id().is_none());
    assert_eq!(view(&w).picked(), before);
    click(&mut w, row[0] + 60.0, row[1] + 5.0);
    assert_ne!(view(&w).picked(), before);
}

#[test]
fn the_preview_has_the_column_of_the_window() {
    let mut w = open();
    frame(&mut w);
    assert!(w.r.control_rect("nav.pages").is_none(), "moved");
    let r = hit(&w, Hit29::Rail(1));
    let pages = w.folio29.frame[2];
    press(&mut w, [r[0] - 35.0, r[1], r[2], r[3]], 1);
    let rec = frame(&mut w);
    assert!(has(&rec, "Pages") && w.folio29.frame[2] < pages);
    let r = hit(&w, Hit29::RailRow(1));
    press(&mut w, r, 1);
    frame(&mut w);
    assert!(matches!(&w.folio29.preview, Preview29::Doc(d) if d.view.current_page() == 1));
    // An empty panel says so; the edge closes it.
    let r = hit(&w, Hit29::Rail(2));
    press(&mut w, [r[0] - 35.0, r[1], r[2], r[3]], 1);
    let rec = frame(&mut w);
    assert!(has(&rec, "Comments") && has(&rec, "Nothing to show."));
    let r = hit(&w, Hit29::RailEdge);
    press(&mut w, [r[0] - 36.0, r[1], r[2], r[3]], 1);
    frame(&mut w);
    assert!(w.folio29.rail.open.is_none());
    // The cover sheet is the document itself: the window has its column back.
    w.run("folio29.cover", &Fixed);
    frame(&mut w);
    assert!(w.r.control_rect("nav.pages").is_some());
}
