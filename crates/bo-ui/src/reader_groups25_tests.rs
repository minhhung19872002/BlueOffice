//! Round 25: document tab groups, the tab menu, Print All Tabs, Activate Read, empty panels.
use crate::editor_window::EditorWindow;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;

fn open(w: &mut ReaderWindow, name: &str, pages: usize) {
    let doc = PdfDocument::open(pdf(pages), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, name, None);
}

fn reader(names: &[&str]) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    for n in names {
        open(&mut w, n, 3);
    }
    texts(&mut w);
    w
}

fn texts(w: &mut ReaderWindow) -> Vec<String> {
    let mut rec = Rec::default();
    w.paint(&mut rec);
    rec.texts
}

fn click(w: &mut ReaderWindow, x: f32, y: f32) {
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    texts(w);
}

fn menu(w: &mut ReaderWindow, i: usize) -> Vec<String> {
    let r = w.doc_tab_rects9().1[i];
    let (x, y) = (r[0] + 5.0, r[1] + 5.0);
    w.handle(Input::Context { x, y }, &Fixed);
    let shown = texts(w);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    shown
}

fn has(shown: &[String], label: &str) -> bool {
    shown.iter().any(|t| t == label)
}

#[test]
fn a_tab_moves_to_a_group_below_and_back() {
    let mut w = reader(&["one.pdf", "two.pdf"]);
    let whole = w.doc_area();
    let shown = menu(&mut w, 1);
    for l in [
        "Print All Tabs",
        "New Horizontal Tab Group",
        "New Vertical Tab Group",
    ] {
        assert!(has(&shown, l), "{l}: {shown:?}");
    }
    w.run_command("tab25.horizontal", &Fixed);
    let shown = texts(&mut w);
    // Both documents show, each under its own tab row; the moved one has the focus.
    assert!(has(&shown, "one.pdf") && has(&shown, "two.pdf"));
    let tabs = w.doc_tab_rects9().1;
    assert!(tabs[1][1] > tabs[0][1] + 200.0, "{tabs:?}");
    let below = w.doc_area();
    assert!(below[1] > whole[1] + 200.0 && below[3] < whole[3] / 1.8);
    assert_eq!(w.active_tab(), 1);
    // The panel column belongs to the group with the focus.
    let nav = w.control_rect("nav.pages").expect("icon");
    assert!(nav[1] > below[1]);
    // The wheel and a press over the other group bring the focus there.
    let (x, y) = (whole[0] + 300.0, whole[1] + 100.0);
    w.handle(Input::Move { x, y }, &Fixed);
    w.handle(Input::Wheel(-120.0), &Fixed);
    assert_eq!(w.active_tab(), 0);
    let above = w.doc_area();
    assert!((above[1] - whole[1]).abs() < 1.0 && above[3] < whole[3] / 1.8);
    assert!(w.control_rect("nav.pages").expect("icon")[1] < below[1]);
    let shown = menu(&mut w, 0);
    assert!(has(&shown, "Move to Next Tab Group"));
    assert!(has(&shown, "Close All Tabs in All Groups"));
    assert!(!has(&shown, "New Vertical Tab Group"));
    let shown = menu(&mut w, 1);
    assert!(has(&shown, "Move to Previous Tab Group"));
    // The signatures panel of the group without the focus stays there with its text.
    w.select_tab(1);
    texts(&mut w);
    w.run_command("sign.panel", &Fixed);
    texts(&mut w);
    w.handle(Input::Move { x, y }, &Fixed);
    w.handle(Input::Wheel(-120.0), &Fixed);
    assert_eq!((w.active_tab(), w.panel_open()), (0, None));
    assert!(has(&texts(&mut w), "Digital Signatures"));
    assert!(w.extra_panel.is_none());
    assert_eq!(w.doc_area(), above);
    w.select_tab(1);
    texts(&mut w);
    w.run_command("sign.panel", &Fixed);
    // Back in one row: the page area is the whole one again.
    w.run_command("tab25.previous", &Fixed);
    texts(&mut w);
    assert_eq!(w.doc_area(), whole);
    let tabs = w.doc_tab_rects9().1;
    assert!((tabs[1][1] - tabs[0][1]).abs() < 0.5);
}

#[test]
fn groups_side_by_side_resize_and_end_with_their_tabs() {
    let mut w = reader(&["one.pdf", "two.pdf", "three.pdf"]);
    w.run_command("tab25.vertical", &Fixed);
    texts(&mut w);
    let right = w.doc_area();
    let tabs = w.doc_tab_rects9().1;
    assert!(tabs[2][0] > 740.0 && (tabs[2][1] - tabs[0][1]).abs() < 0.5);
    // Drag the gap between the groups 100 px to the left.
    let (x, y) = (w.zone25()[0] - 5.0, 700.0);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Drag { x: x - 100.0, y }, &Fixed);
    w.handle(Input::Release { x: x - 100.0, y }, &Fixed);
    assert!((w.doc_area()[0] - (right[0] - 100.0)).abs() < 3.0);
    // A new document joins the group with the focus.
    open(&mut w, "four.pdf", 1);
    texts(&mut w);
    assert_eq!(w.mates25(3), vec![2, 3]);
    // The Start page has the whole window; the groups come back with a document tab.
    let s = w.doc_tab_rects9().0;
    click(&mut w, s[0] + 5.0, s[1] + 5.0);
    let t = w.doc_tab_rects9().1;
    assert!((t[3][1] - t[0][1]).abs() < 0.5 && t[3][0] > t[2][0]);
    click(&mut w, t[0][0] + 5.0, t[0][1] + 5.0);
    assert!(w.zone25()[2] < 760.0);
    // Closing the active tab shows its neighbour of the same group; the last one ends it.
    let t = w.doc_tab_rects9().1;
    click(&mut w, t[3][0] + 5.0, t[3][1] + 5.0);
    assert_eq!(w.active_tab(), 3);
    w.run_command("tab24.close", &Fixed);
    assert_eq!(w.active_tab(), 2);
    w.run_command("tab24.close", &Fixed);
    texts(&mut w);
    assert_eq!((w.tab_count(), w.rows25()), (2, 1));
    assert!(w.zone25()[2] > 1400.0);
}

#[test]
fn full_screen_shows_the_document_with_the_focus_alone() {
    let mut w = reader(&["one.pdf", "two.pdf"]);
    w.run_command("tab25.vertical", &Fixed);
    w.run_command("view.fullscreen", &Fixed);
    texts(&mut w);
    assert!(!w.grouped25() && w.doc_area()[2] > 1400.0);
}

#[test]
fn print_all_tabs_prints_the_tabs_of_the_row() {
    let mut w = reader(&["one.pdf", "two.pdf", "three.pdf"]);
    w.run_command("tab25.printAll", &Fixed);
    assert_eq!(w.take_requests(), vec![ReaderRequest::Print]);
    assert_eq!(w.take_batch(), vec![0, 1, 2]);
    w.run_command("tab25.vertical", &Fixed);
    w.run_command("tab25.previous", &Fixed);
    w.run_command("tab25.printAll", &Fixed);
    // Cancelled, then one document printed: only that one.
    w.run_command("file.print", &Fixed);
    assert_eq!(w.take_batch(), Vec::<usize>::new());
}

#[test]
fn reading_has_to_be_activated() {
    let mut w = reader(&["one.pdf"]);
    let dims = |w: &ReaderWindow| -> Vec<bool> {
        let (rows, _) = w.sub24("sub24.read");
        rows.iter().map(|r| r.4).collect()
    };
    assert_eq!(dims(&w), [false, true, true, true]);
    w.run_command("read.activate25", &Fixed);
    assert_eq!(dims(&w), [false, false, false, true]);
    w.run_command("read.page", &Fixed);
    assert_eq!(dims(&w), [false, false, false, false]);
    w.take_requests();
    // Switched off: reading stops.
    w.run_command("read.activate25", &Fixed);
    assert_eq!(w.take_requests(), vec![ReaderRequest::SpeechControl(0)]);
    assert_eq!(dims(&w), [false, true, true, true]);
}

/// `pdf(pages)` with an article that runs from page 1 to the last page.
fn with_article(pages: usize) -> Vec<u8> {
    let src = String::from_utf8(pdf(pages)).expect("ascii");
    // The added objects come as an incremental update (ISO 32000-1 §7.5.6).
    let size = 4 + 2 * pages;
    let last = 4 + 2 * (pages - 1);
    let xref = src.rfind("xref\n0 ").expect("xref");
    let objs = [
        format!("1 0 obj\n<< /Type /Catalog /Pages 2 0 R /Threads [{size} 0 R] >>\nendobj\n"),
        format!(
            "{size} 0 obj\n<< /F {} 0 R /I << /Title (Hills) >> >>\nendobj\n",
            size + 1
        ),
        format!(
            "{} 0 obj\n<< /T {size} 0 R /N {} 0 R /P 4 0 R /R [50 600 250 700] >>\nendobj\n",
            size + 1,
            size + 2
        ),
        format!(
            "{} 0 obj\n<< /T {size} 0 R /N {} 0 R /P {last} 0 R /R [50 600 250 700] >>\nendobj\n",
            size + 2,
            size + 1
        ),
    ];
    let mut out = src;
    let mut at = Vec::new();
    for o in objs {
        at.push(out.len());
        out.push_str(&o);
    }
    let new = out.len();
    out.push_str(&format!(
        "xref\n1 1\n{:010} 00000 n \n{size} 3\n{:010} 00000 n \n{:010} 00000 n \n{:010} 00000 n \n",
        at[0], at[1], at[2], at[3]
    ));
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R /Prev {xref} >>\nstartxref\n{new}\n%%EOF\n",
        size + 3
    ));
    out.into_bytes()
}

#[test]
fn the_articles_panel_follows_an_article() {
    let mut w = reader(&["one.pdf"]);
    w.run_command("nav.articles", &Fixed);
    assert!(has(&texts(&mut w), "This document has no articles."));
    assert!(w.control_rect("nav.articles").is_some());
    let doc = PdfDocument::open(with_article(3), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "two.pdf", None);
    w.run_command("nav.articles", &Fixed);
    assert!(has(&texts(&mut w), "Hills"));
    let r = w.panel_rect;
    let (x, y) = (r[0] + 30.0, r[1] + 55.0);
    click(&mut w, x, y);
    assert_eq!(w.view().expect("view").current_page(), 0);
    click(&mut w, x, y);
    assert!(has(&texts(&mut w), "2 / 2"));
    assert_eq!(w.view().expect("view").current_page(), 2);
}

#[test]
fn an_empty_comments_panel_says_so() {
    let mut w = reader(&["one.pdf"]);
    w.run_command("panel.bookmarks", &Fixed);
    texts(&mut w);
    assert_eq!(w.tabs5.bm_tools.len(), 1, "only the options");
    w.run_command("panel.comments", &Fixed);
    assert!(has(&texts(&mut w), "This document has no comments."));
}

#[test]
fn the_editor_has_the_tab_menu_and_asks_for_each_changed_tab() {
    let mut w = EditorWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    for n in ["one.pdf", "two.pdf", "three.pdf"] {
        let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
        w.open(doc, n, None);
    }
    let v = w.r.tab_view_mut(1).expect("tab");
    v.doc_mut().rotate_pages(&[0], 1).expect("edit");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    let r = w.r.doc_tab_rects9().1[2];
    let (x, y) = (r[0] + 5.0, r[1] + 5.0);
    w.handle(Input::Context { x, y }, &Fixed);
    let mut rec = Rec::default();
    w.paint(&mut rec);
    assert!(has(&rec.texts, "New Vertical Tab Group"));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.run("tab25.vertical", &Fixed);
    assert!(w.r.grouped25());
    w.run("tab25.previous", &Fixed);
    w.run("tab24.closeAll", &Fixed);
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    // The changed one asks; Cancel keeps it and the ones not closed yet.
    assert!(w.close_box.is_some());
    let left = w.r.tab_count();
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.handle(Input::Move { x: 2.0, y: 1.0 }, &Fixed);
    assert!(w.close_box.is_none() && w.r.tab_count() == left);
    // "No" closes it and the rest.
    w.run("tab24.closeAll", &Fixed);
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    w.handle(Input::Key(Key::Letter('n'), Mods::default()), &Fixed);
    w.handle(Input::Move { x: 2.0, y: 1.0 }, &Fixed);
    assert_eq!(w.r.tab_count(), 0);
}

#[test]
fn the_editor_closes_over_preflight_and_other_dialogs_flash() {
    let mut w = EditorWindow::new("en-US");
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    let doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "one.pdf", None);
    w.run("prot.password", &Fixed);
    assert!(!w.form8.is_empty());
    assert!(!w.close_requested());
    assert_eq!(w.form8.last().expect("dialog").0.flash, 5);
    w.form8.clear();
    w.run("conv.preflight", &Fixed);
    assert!(!w.form8.is_empty());
    assert!(w.close_requested());
}

/// Round 26: the Start page takes its own group only, and each group lists its own documents.
#[test]
fn the_start_page_stays_in_its_group_and_each_group_has_a_list() {
    let mut w = reader(&["one.pdf", "two.pdf", "three.pdf"]);
    w.run_command("tab25.vertical", &Fixed);
    texts(&mut w);
    let list = |w: &mut ReaderWindow, id: &str| {
        let r = w.control_rect(id).expect("list");
        click(w, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let v = w.menu_labels9();
        w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
        v
    };
    assert_eq!(list(&mut w, "menu.docTabs18"), ["one.pdf", "two.pdf"]);
    assert_eq!(list(&mut w, "menu.docTabs26b"), ["three.pdf"]);
    let right = w.doc_area();
    let start = w.doc_tab_rects9().0;
    click(&mut w, start[0] + 6.0, start[1] + 10.0);
    let shown = texts(&mut w);
    assert!(has(&shown, "Recent Files"), "{shown:?}");
    assert!(w.grouped25() && w.lead26() == 0);
    assert_eq!(
        w.idle_tabs25().len(),
        1,
        "the other group still shows its document"
    );
    // A press in the other group goes to its document.
    click(&mut w, right[0] + right[2] / 2.0, right[1] + right[3] / 2.0);
    assert_eq!(w.doc_area(), right);
    assert!(!has(&texts(&mut w), "Recent Files"));
}
