//! Round 24: menus with icons and cascades, the stamp palette, tab menu, status bar states.
use super::{append_form, csv_rows, forms_table, Bar24};
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::{AnnotKind, PdfDocument};

fn open(w: &mut ReaderWindow, name: &str) {
    let doc = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, name, None);
}

fn reader() -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    open(&mut w, "one.pdf");
    w
}

fn tab(w: &mut ReaderWindow, i: usize) {
    let r = w.tab_boxes()[i];
    click(w, r[0] + 5.0, r[1] + 5.0);
}

fn click(w: &mut ReaderWindow, x: f32, y: f32) {
    let (count, shift) = (1, false);
    w.handle(Input::Move { x, y }, &Fixed);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

fn button(w: &mut ReaderWindow, id: &str) {
    let r = w.control_rect(id).unwrap_or_else(|| panic!("{id}"));
    click(w, r[0] + r[2] / 2.0, r[1] + r[3] - 6.0);
}

fn labels(w: &ReaderWindow) -> Vec<String> {
    let (m, _) = w.menu.as_ref().expect("menu");
    m.items().iter().map(|i| i.label.clone()).collect()
}

fn page(w: &ReaderWindow) -> [f32; 4] {
    w.view().and_then(|v| v.page_rect(0)).expect("page")
}

fn requests(w: &mut ReaderWindow) -> Vec<ReaderRequest> {
    w.take_requests()
}

#[test]
fn menus_have_the_reference_rows_in_order() {
    let mut w = reader();
    button(&mut w, "menu.fit");
    assert_eq!(
        labels(&w),
        ["Actual Size", "Fit Page", "Fit Width", "Fit Visible"]
    );
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    button(&mut w, "menu.zoom");
    assert_eq!(labels(&w)[..3], ["Zoom In", "Zoom Out", "6400%"]);
    assert_eq!(labels(&w).last().map(String::as_str), Some("1%"));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    button(&mut w, "menu.rotate");
    assert_eq!(labels(&w), ["Rotate Left", "Rotate Right"]);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    tab(&mut w, 2);
    button(&mut w, "menu.drawing");
    let want = [
        "Rectangle",
        "Oval",
        "Polygon",
        "Cloud",
        "Arrow",
        "Line",
        "Polyline",
    ];
    assert_eq!(labels(&w), want);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    button(&mut w, "menu.measure");
    assert_eq!(
        labels(&w).last().map(String::as_str),
        Some("Area of Circle")
    );
}

#[test]
fn a_cascade_opens_beside_its_row_and_hides_the_comments() {
    let mut w = reader();
    w.run_command("draw.oval", &Fixed);
    let r = page(&w);
    drag(
        &mut w,
        [r[0] + 100.0, r[1] + 100.0],
        [r[0] + 200.0, r[1] + 180.0],
    );
    let on_page = [r[0] + 150.0, r[1] + 101.0];
    assert!(w.comment_at(on_page[0], on_page[1]).is_some());
    tab(&mut w, 2);
    button(&mut w, "menu.commentOptions");
    assert_eq!(labels(&w)[..2], ["Comments", "Popup Notes"]);
    w.handle(Input::Key(Key::Down, Mods::default()), &Fixed);
    w.handle(Input::Key(Key::Right, Mods::default()), &Fixed);
    let sub: Vec<String> = w.sub_labels17().into_iter().map(|s| s.0).collect();
    assert_eq!(sub, ["Show All", "Hide All"]);
    w.run_command("comments24.hide", &Fixed);
    assert!(w.comment_at(on_page[0], on_page[1]).is_none());
    // Hidden on screen only: the document keeps them.
    assert_eq!(w.view().expect("view").doc().annotations().len(), 1);
    w.run_command("comments24.show", &Fixed);
    assert!(w.comment_at(on_page[0], on_page[1]).is_some());
}

fn drag(w: &mut ReaderWindow, a: [f32; 2], b: [f32; 2]) {
    let (x, y, count, shift) = (a[0], a[1], 1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Drag { x: b[0], y: b[1] }, &Fixed);
    w.handle(Input::Release { x: b[0], y: b[1] }, &Fixed);
}

#[test]
fn area_of_circle_writes_the_area_and_cloud_a_cloudy_border() {
    let mut w = reader();
    let r = page(&w);
    w.run_command("draw.areaCircle", &Fixed);
    let k = w.view().expect("view").px_per_pt();
    // 72 pt across: a circle of half an inch radius, 0.79 sq in.
    let a = [r[0] + 50.0, r[1] + 50.0];
    drag(&mut w, a, [a[0] + 72.0 * k, a[1] + 90.0 * k]);
    let list = w.view().expect("view").doc().annotations();
    assert_eq!(list[0].kind, AnnotKind::Circle);
    assert_eq!(list[0].contents, "0.79 sq in");
    w.run_command("draw.cloud", &Fixed);
    for (dx, dy) in [(300.0, 300.0), (420.0, 300.0), (420.0, 400.0)] {
        click(&mut w, r[0] + dx, r[1] + dy);
    }
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    let v = w.view().expect("view");
    let list = v.doc().annotations();
    assert_eq!(list.len(), 2);
    let look = v.doc().shape_look(&list[1]).expect("look");
    assert_eq!(look.line, bo_pdfread::LineStyle::Cloudy(1));
    // One undo step takes the whole cloud away.
    w.run_command("edit.undo", &Fixed);
    assert_eq!(w.view().expect("view").doc().annotations().len(), 1);
}

#[test]
fn a_stamp_of_the_palette_lands_where_the_page_is_clicked() {
    let mut w = reader();
    tab(&mut w, 2);
    button(&mut w, "menu.stamp");
    let mut rec = Rec::default();
    w.paint(&mut rec);
    for l in [
        "Dynamic Stamps",
        "Standard Stamps",
        "Sign Here",
        "EMERGENCY",
    ] {
        assert!(
            rec.texts.iter().any(|t| t.contains(l)),
            "{l}: {:?}",
            rec.texts
        );
    }
    let (c, own) = w.cells24().swap_remove(6);
    assert_eq!(own.0, "Void");
    click(&mut w, c[0] + 5.0, c[1] + 5.0);
    assert!(w.m24.stamps.palette.is_none());
    let r = page(&w);
    click(&mut w, r[0] + 200.0, r[1] + 200.0);
    let list = w.view().expect("view").doc().annotations();
    assert_eq!((list.len(), list[0].kind), (1, AnnotKind::Stamp));
    // Used once: the next click places none.
    click(&mut w, r[0] + 300.0, r[1] + 400.0);
    assert_eq!(w.view().expect("view").doc().annotations().len(), 1);
}

#[test]
fn own_and_favourite_stamps_are_kept_in_the_preferences() {
    let mut w = reader();
    w.run_command("st24.create", &Fixed);
    w.handle(Input::Text("Paid | twice".into()), &Fixed);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    assert!(w.m24.stamps.chosen.is_some());
    w.run_command("st24.favorites", &Fixed);
    let (c, _) = w.cells24().swap_remove(0);
    click(&mut w, c[0] + 5.0, c[1] + 5.0);
    assert!(w.m24.stamps.palette.is_some(), "stays open to mark more");
    let text = w.preferences();
    assert!(text.contains("stamp=Paid   twice|1e50b4|0|0"), "{text}");
    let mut again = ReaderWindow::new("en-US");
    again.set_preferences(&text);
    assert_eq!(again.prefs6.prefs.stamps24.len(), 1);
    assert_eq!(again.prefs6.prefs.fav_stamps24[0].0, "Approved");
}

#[test]
fn the_tab_menu_closes_tabs_and_stops_at_cancel() {
    let mut w = reader();
    open(&mut w, "two.pdf");
    open(&mut w, "three.pdf");
    w.paint(&mut Rec::default());
    let r = w.doc_tab_rects9().1[1];
    let (x, y) = (r[0] + 10.0, r[1] + 10.0);
    w.handle(Input::Context { x, y }, &Fixed);
    assert_eq!(
        labels(&w)[..5],
        [
            "Close Tab",
            "Close All Tabs",
            "Close Others",
            "Close Left",
            "Close Right"
        ]
    );
    assert_eq!(w.active_tab(), 1);
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.run_command("tab24.closeOthers", &Fixed);
    assert_eq!(w.tab_count(), 1);
    assert_eq!(w.doc_tab_name(0), Some("two.pdf"));
    // A changed document asks; Cancel keeps it and the ones still waiting.
    open(&mut w, "four.pdf");
    w.run_command("draw.oval", &Fixed);
    let r = page(&w);
    drag(
        &mut w,
        [r[0] + 100.0, r[1] + 100.0],
        [r[0] + 200.0, r[1] + 180.0],
    );
    w.run_command("tab24.closeAll", &Fixed);
    assert!(w.close20.shown.is_some());
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert_eq!(w.tab_count(), 2);
}

#[test]
fn the_status_bar_hides_and_comes_back_at_the_edge() {
    let mut w = reader();
    assert!(w.control_rect("zoom.in").is_some());
    let tall = w.doc_rect[3];
    w.run_command("bar24.hide", &Fixed);
    assert!(w.control_rect("zoom.in").is_none());
    assert!(w.doc_rect[3] > tall + 30.0);
    w.run_command("bar24.auto", &Fixed);
    w.handle(
        Input::Move {
            x: 700.0,
            y: 1098.0,
        },
        &Fixed,
    );
    assert!(w.control_rect("zoom.in").is_some());
    w.handle(Input::Move { x: 700.0, y: 500.0 }, &Fixed);
    assert!(w.control_rect("zoom.in").is_none());
    w.run_command("bar24.show", &Fixed);
    assert_eq!(w.m24.bar, Bar24::Show);
    assert!((w.doc_rect[3] - tall).abs() < 1.0);
}

#[test]
fn fit_visible_leaves_the_margins_outside() {
    let mut w = reader();
    w.run_command("zoom.width", &Fixed);
    let width = w.view().expect("view").zoom();
    w.run_command("zoom.visible24", &Fixed);
    assert!(w.view().expect("view").zoom() > width);
    button(&mut w, "menu.fit");
    let (m, _) = w.menu.as_ref().expect("menu");
    let on: Vec<bool> = m.items().iter().map(|i| i.checked).collect();
    assert_eq!(on, [false, false, false, true]);
}

#[test]
fn highlighted_text_and_the_selected_comment_are_exported() {
    let mut w = reader();
    w.run_command("comment.exportText24", &Fixed);
    assert!(
        requests(&mut w).is_empty(),
        "nothing highlighted: no empty file"
    );
    let v = w.view_mut().expect("view");
    let line = v.text(0).expect("text").chars()[..4]
        .iter()
        .map(|c| c.rect)
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })
        .expect("chars");
    let word: String = v.text(0).expect("text").chars()[..4]
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    for (kind, rects) in [
        (AnnotKind::Highlight, vec![line]),
        (AnnotKind::Square, vec![line]),
    ] {
        v.doc_mut()
            .add_annotation(&bo_pdfread::NewAnnot {
                kind,
                page: 0,
                rects,
                color: [255, 255, 0],
                contents: String::new(),
                author: "A".into(),
            })
            .expect("adds");
    }
    w.run_command("comment.exportText24", &Fixed);
    let r = requests(&mut w);
    let [ReaderRequest::SaveBytes { name, bytes }] = &r[..] else {
        panic!("{r:?}");
    };
    assert_eq!(name, "one.txt");
    let text = String::from_utf8_lossy(bytes);
    assert!(
        text.contains("Page 1") && text.contains(word.trim()),
        "{text}"
    );
    let a = w.view().expect("view").doc().annotations()[1].clone();
    w.extra.selected = Some(a);
    w.run_command("comment.exportSelected24", &Fixed);
    let r = requests(&mut w);
    let [ReaderRequest::SaveBytes { bytes, .. }] = &r[..] else {
        panic!("{r:?}");
    };
    let mut other = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
    assert_eq!(other.import_comments(bytes), Ok(1));
}

#[test]
fn forms_join_a_sheet() {
    let f = |v: &[(&str, &str)]| {
        v.iter()
            .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
            .collect::<Vec<_>>()
    };
    let one = f(&[("name", "An \"Bé\""), ("age", "4")]);
    let two = f(&[("age", "5"), ("city", "Huế, VN")]);
    let table = forms_table(&[one, two.clone()]);
    let (rows, _) = csv_rows(&table);
    assert_eq!(rows[0], ["name", "age", "city"]);
    assert_eq!(rows[1], ["An \"Bé\"", "4", ""]);
    assert_eq!(rows[2], ["", "5", "Huế, VN"]);
    // An existing sheet keeps its separator, its columns and its rows.
    let out = append_form("age;note\r\n1;\"x;y\"\r\n", &two);
    let (rows, sep) = csv_rows(&out);
    assert_eq!(sep, ';');
    assert_eq!(
        rows,
        [
            vec!["age", "note", "city"],
            vec!["1", "x;y", ""],
            vec!["5", "", "Huế, VN"]
        ]
    );
}

#[test]
fn email_all_names_every_document() {
    let mut w = reader();
    open(&mut w, "two.pdf");
    w.run_command("share.mailAll24", &Fixed);
    let r = requests(&mut w);
    assert!(
        matches!(&r[..], [ReaderRequest::OpenUrl(u)]
        if u.starts_with("mailto:?subject=one.pdf%2C%20two.pdf&body=")),
        "{r:?}"
    );
}

#[test]
fn a_file_opens_at_the_page_last_seen() {
    let mut w = reader();
    let path = std::path::PathBuf::from("D:/scratch/long.pdf");
    let doc = || PdfDocument::open(pdf(5), bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc(), "long.pdf", Some(path.clone()));
    w.view_mut().expect("view").go_to(3, None);
    assert!(w.close_requested());
    let saved = requests(&mut w).into_iter().find_map(|r| match r {
        ReaderRequest::SavePreferences(t) => Some(t),
        _ => None,
    });
    let saved = saved.expect("stored");
    let page = |prefs: &str| {
        let mut w = reader();
        w.set_preferences(prefs);
        w.open(doc(), "long.pdf", Some(path.clone()));
        w.view().expect("view").current_page()
    };
    assert_eq!(page(&saved), 3);
    // Preferences > Documents turns it off.
    assert_eq!(page(&format!("{saved}accReopen=0\n")), 0);
}

#[test]
fn the_text_cursor_moves_by_keys_and_selects_with_shift() {
    let mut w = reader();
    let key = |w: &mut ReaderWindow, k: Key, shift: bool, ctrl: bool| {
        let alt = false;
        w.handle(Input::Key(k, Mods { shift, ctrl, alt }), &Fixed)
    };
    // Off as before: Right turns the page.
    key(&mut w, Key::Right, false, false);
    assert_eq!(w.view().expect("view").current_page(), 1);
    key(&mut w, Key::Left, false, false);
    w.set_preferences("accCaret=1\n");
    for _ in 0..3 {
        key(&mut w, Key::Right, true, false);
    }
    let text = w
        .view_mut()
        .expect("view")
        .text(0)
        .expect("text")
        .slice(0, 2);
    assert_eq!(w.selected_text(), Some(text));
    assert_eq!(w.view().expect("view").current_page(), 0);
    // A move without Shift drops the selection; End, then the next page.
    key(&mut w, Key::End, false, false);
    assert_eq!(w.selected_text(), None);
    for _ in 0..60 {
        key(&mut w, Key::Down, false, false);
    }
    key(&mut w, Key::Right, true, false);
    let page = w.view().expect("view").selection().expect("selected").page;
    assert_eq!(page, 1);
}

#[test]
fn the_arrow_beside_a_small_button_opens_its_menu() {
    let mut w = reader();
    tab(&mut w, 3);
    let r = w.control_rect("menu.split").expect("shown");
    click(&mut w, r[0] + r[2] + 4.0, r[1] + r[3] / 2.0);
    assert_eq!(labels(&w).len(), 3);
}

#[test]
fn preferences_switch_the_text_cursor_and_the_smoothing() {
    let mut w = reader();
    assert!(w.text_smooth());
    w.set_preferences("accRough=1\naccCaret=1\n");
    assert!(!w.text_smooth());
    let kept = w.preferences();
    assert!(kept.contains("accRough=1") && kept.contains("accCaret=1"));
}

#[test]
fn an_open_side_panel_does_not_take_the_file_page_clicks() {
    let file_row = |w: &mut ReaderWindow, cmd: &str| {
        tab(w, 0);
        w.paint(&mut Rec::default());
        let b = w.tabs5.backstage.as_ref().expect("File page");
        let r = b.hits.iter().find(|h| h.1 == cmd).expect("row").0;
        click(w, r[0] + 40.0, r[1] + 10.0);
    };
    for nav in [
        "nav.bookmarks",
        "nav.pages",
        "nav.comments",
        "nav.attachments",
    ] {
        let mut w = reader();
        w.run_command(nav, &Fixed);
        w.paint(&mut Rec::default());
        for page in ["bs.share", "bs.skins"] {
            file_row(&mut w, page);
            assert_eq!(
                w.tabs5.backstage.as_ref().map(|b| b.page),
                Some(page),
                "{nav}"
            );
            tab(&mut w, 0);
            assert!(w.tabs5.backstage.is_none());
        }
        file_row(&mut w, "bs.prefs");
        assert!(w.prefs6.dialog.is_some(), "{nav}: Preferences opens");
        // The dialog's list of pages lies over the panel too.
        w.paint(&mut Rec::default());
        let d = w.prefs6.dialog.as_ref().expect("Preferences");
        let first = d.hits.iter().find(|h| h.1 == "page.0").expect("page").0;
        assert!(
            first[0] < w.panel_rect[0] + w.panel_rect[2],
            "over the panel"
        );
        click(&mut w, first[0] + 10.0, first[1] + 5.0);
        let d = w.prefs6.dialog.as_ref().expect("Preferences");
        assert_eq!(d.page, 0, "{nav}");
    }
}

#[test]
fn a_mark_just_made_is_selected_and_delete_takes_it_away() {
    let mut w = reader();
    let n = w.view_mut().map_or(0, |v| v.find("hello", false, false));
    assert_eq!(n, 2);
    w.run_command("sel.highlight", &Fixed);
    let a = w.extra.selected.clone().expect("selected");
    assert_eq!((a.kind, a.page), (AnnotKind::Highlight, 0));
    assert!(w.view().expect("view").selection().is_none());
    w.run_command("comment.delete", &Fixed);
    assert_eq!(w.view().expect("view").doc().annotations().len(), 0);
}

#[test]
fn a_search_leaves_accents_aside_when_asked() {
    let mut w = reader();
    let found = |w: &mut ReaderWindow| {
        w.find_words30("héllo");
        w.view().map_or(0, |v| v.hits().len())
    };
    assert_eq!(found(&mut w), 0);
    let m = w.menu19("menu.findMore19").expect("menu");
    assert!(m
        .iter()
        .any(|i| i.label == "Ignore diacritics" && !i.checked));
    w.run_command("find.marks", &Fixed);
    assert!(found(&mut w) > 0);
    // The same words again after the option changed: a new search, not the next hit.
    w.run_command("find.marks", &Fixed);
    assert_eq!(found(&mut w), 0);
}
