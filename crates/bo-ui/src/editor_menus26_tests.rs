//! Round 26: BlueEditor's menus against the reference's rows.
use crate::editor_tests::{window, Fixed, Rec};
use crate::editor_window::EditorWindow;
use crate::reader_window::ReaderRequest;
use crate::{Input, Key, Mods};
use std::path::Path;

/// Everything painted, as text.
#[derive(Default)]
struct Ops(Vec<String>);

impl crate::Painter for Ops {
    fn clear(&mut self, _: bo_render::Rgba) {}
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: bo_render::Rgba) {
        self.0.push(format!("r {x} {y} {w} {h} {c:?}"));
    }
    fn page(&mut self, index: usize, x: i32, y: i32) {
        self.0.push(format!("p {index} {x} {y}"));
    }
    fn text(&mut self, t: &str, x: f32, y: f32, _: crate::TextStyle, c: bo_render::Rgba) {
        self.0.push(format!("t {t} {x} {y} {c:?}"));
    }
    fn path(
        &mut self,
        d: &[bo_render::PathSeg],
        fill: Option<bo_render::Rgba>,
        line: Option<(bo_render::Rgba, f32)>,
    ) {
        self.0.push(format!("d {d:?} {fill:?} {line:?}"));
    }
    fn push_clip(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn pop_clip(&mut self) {}
}

fn texts(w: &mut EditorWindow) -> Vec<String> {
    let mut rec = Rec::default();
    w.paint(&mut rec);
    rec.texts
}

fn rows(w: &mut EditorWindow) -> Vec<String> {
    let v = w.r.menu_labels9();
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    v
}

#[test]
fn menus_have_the_reference_rows() {
    let mut w = window(3);
    for (tab, id, want) in [
        (
            0,
            "ed.clipboard",
            &["Cut", "Copy", "Paste", "Select All"][..],
        ),
        (
            4,
            "cm.drawing",
            &[
                "Rectangle",
                "Oval",
                "Polygon",
                "Cloud",
                "Arrow",
                "Line",
                "Polyline",
            ],
        ),
        (
            4,
            "cm.exportMenu",
            &["All Comments", "Selected Comments", "Highlighted Text"],
        ),
        (
            8,
            "share.mailMenu",
            &["Email Current Document", "Email All Open Documents"],
        ),
    ] {
        w.show_tab(tab, &Fixed);
        texts(&mut w);
        w.run(id, &Fixed);
        assert_eq!(rows(&mut w), want, "{id}");
    }
}

#[test]
fn the_shared_menus_open_in_the_editor() {
    let mut w = window(3);
    for (tab, id, some) in [
        (0, "menu.zoom", "Zoom In"),
        (0, "menu.fit", "Fit Visible"),
        (5, "menu.viewSetting", "Page Display"),
    ] {
        w.show_tab(tab, &Fixed);
        texts(&mut w);
        let r = w.r.control_rect(id).expect(id);
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] - 6.0);
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        let got = rows(&mut w);
        assert!(got.iter().any(|t| t == some), "{id}: {got:?}");
    }
}

#[test]
fn a_right_click_on_the_page_opens_the_page_menu() {
    let mut w = window(3);
    texts(&mut w);
    let d = w.r.doc_area();
    let (x, y) = (d[0] + d[2] / 2.0, d[1] + d[3] / 2.0);
    w.handle(Input::Context { x, y }, &Fixed);
    let got = rows(&mut w);
    assert_eq!(got.len(), 15, "{got:?}");
    assert_eq!(got[1], "Add Bookmark");
    // Its shortcut works, and undo takes the bookmark away again.
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    let count = |w: &EditorWindow| w.r.view().expect("doc").doc().outline().len();
    let before = count(&w);
    w.handle(Input::Key(Key::Letter('b'), ctrl), &Fixed);
    assert_eq!(count(&w), before + 1);
    w.undo(true);
    assert_eq!(count(&w), before);
    // No page menu while a tool takes the page.
    w.run("ed.editText", &Fixed);
    w.handle(Input::Context { x, y }, &Fixed);
    assert_ne!(w.r.menu_labels9().len(), 15);
}

#[test]
fn a_folder_goes_in_file_after_file() {
    let mut w = window(2);
    let one = crate::reader_tests::pdf(1);
    let two = crate::reader_tests::pdf(2);
    w.run("org9.insertFolder", &Fixed);
    assert!(matches!(
        &w.take_requests()[..],
        [ReaderRequest::PickFile { purpose, .. }] if purpose == "insert26.folder"
    ));
    let at = w.insert_at();
    w.file_picked("insert26", Path::new("a.pdf"), &two);
    w.file_picked("insert26", Path::new("b.pdf"), &one);
    assert_eq!(w.page_total(), 5);
    assert_eq!(w.m26.insert_next, Some(at + 3), "one after the other");
}

#[test]
fn pages_go_into_another_file() {
    let mut w = window(2);
    let mark = |title: &str, index| bo_pdfread::OutlineItem {
        title: title.into(),
        target: Some(bo_pdfread::LinkTarget::Page { index, top: None }),
        ..bo_pdfread::OutlineItem::default()
    };
    w.with_doc(|d| d.set_outline(&[mark("One", 0), mark("Two", 1)]))
        .expect("bookmarks");
    w.file_picked(
        "into26",
        Path::new("target.pdf"),
        &crate::reader_tests::pdf(3),
    );
    {
        let f = &mut w.form8.last_mut().expect("dialog").0;
        f.set("range", crate::editor_form8::Val::Pick(1));
        f.set("pages", crate::editor_form8::Val::Text("2".into()));
        f.set("where", crate::editor_form8::Val::Pick(1));
    }
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    let reqs = w.take_requests();
    let [ReaderRequest::SaveOpen { name, bytes }] = &reqs[..] else {
        panic!("{}", reqs.len());
    };
    assert_eq!(name, "target.pdf");
    let d =
        bo_pdfread::PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts()).expect("pdf");
    assert_eq!(d.page_count(), 4);
    assert_eq!(w.page_total(), 2, "this document stays as it is");
    // The page's bookmark comes along, under the name of its document.
    let marks = d.outline();
    let under = &marks.last().expect("bookmarks").children;
    assert_eq!(under.len(), 1, "{marks:?}");
    assert_eq!(under[0].title, "Two");
    assert_eq!(under[0].target, mark("Two", 0).target);
}

#[test]
fn own_and_favourite_stamps_are_kept_with_the_preferences() {
    let mut w = window(1);
    w.r.change_stamps26(|own, fav| {
        own.push(("Paid".into(), [1, 2, 3], true, false));
        fav.push(("Paid".into(), [1, 2, 3], true, false));
    });
    let text = w.r.preferences();
    let mut other = window(1);
    other.r.set_quick18(&text);
    assert_eq!(other.r.own_stamps26(), w.r.own_stamps26());
    assert_eq!(other.r.fav_stamps26().len(), 1);
    // The clipboard picture is asked from the host and becomes the stamp tool.
    other.run("st12.paste", &Fixed);
    assert!(matches!(
        &other.take_requests()[..],
        [ReaderRequest::Command(c)] if c == "host.clipboardImage"
    ));
}

/// Every row of the right-click menus and of the shared View menus does something.
#[test]
fn no_row_of_the_new_menus_is_dead() {
    let open = |what: usize| {
        let mut w = window(3);
        if what == 1 {
            w.doc_edit(|d| {
                d.add_markup(&bo_pdfread::Markup {
                    kind: bo_pdfread::MarkupKind::Rectangle,
                    page: 0,
                    rect: [100.0, 100.0, 400.0, 400.0],
                    points: Vec::new(),
                    color: [255, 0, 0],
                    opacity: 1.0,
                    width: 1.0,
                    author: "Test".into(),
                    contents: String::new(),
                    font_size: 12.0,
                })
            })
            .expect("comment");
            w.after_doc_edit();
        }
        texts(&mut w);
        let at =
            w.r.view()
                .and_then(|v| v.doc_rect_to_window(0, [200.0, 200.0, 200.0, 200.0]))
                .expect("page");
        w.handle(Input::Context { x: at[0], y: at[1] }, &Fixed);
        w
    };
    let mut dead = Vec::new();
    for what in 0..2 {
        let first = open(what);
        let n = first.r.menu_labels9().len();
        assert!(n >= 10, "menu {what}: {n}");
        for (i, (label, cmd)) in first.r.menu_commands26().into_iter().enumerate() {
            // Cascades open beside their row; these two only show with the next comment.
            if cmd.starts_with("arrange17.")
                || matches!(cmd.as_str(), "ctx.copyComment" | "ctx.setDefault")
            {
                continue;
            }
            let mut w = open(what);
            let state = |w: &mut EditorWindow| {
                w.r.close_menu26();
                let mut p = Ops::default();
                w.paint(&mut p);
                let edits = w.r.view().map(|v| (v.doc().edit_count(), v.reverse()));
                (p.0, edits, w.form8.len(), w.format_open8)
            };
            // Fit Width is how the document opened.
            let fit = if cmd == "zoom.page" {
                "zoom.width"
            } else {
                "zoom.page"
            };
            w.run(fit, &Fixed);
            let before = state(&mut w);
            w.run(&cmd, &Fixed);
            let menu = !w.r.menu_labels9().is_empty();
            if !menu && w.take_requests().is_empty() && state(&mut w) == before {
                dead.push(format!("{what}/{i} {label} ({cmd})"));
            }
        }
    }
    assert!(dead.is_empty(), "{dead:#?}");
}

/// Paste of the page menu asks the host for the clipboard, and its text becomes a comment.
#[test]
fn paste_puts_the_clipboard_text_on_the_page() {
    let mut w = window(1);
    texts(&mut w);
    w.run("ctx.paste", &Fixed);
    assert!(matches!(
        &w.take_requests()[..],
        [ReaderRequest::Command(c)] if c == "host.paste10"
    ));
    w.file_picked("paste10txt", Path::new("clipboard"), "xin chào".as_bytes());
    let all = w.r.view().expect("doc").doc().annotations();
    assert!(all.iter().any(|a| a.contents == "xin chào"), "{all:?}");
}

/// Right-click thumbnail `i` of the Pages panel.
fn thumb_menu(w: &mut EditorWindow, i: usize) {
    w.r.show_pages26();
    texts(w);
    let at = w.r.thumb_point26(i).expect("thumbnail");
    w.handle(Input::Context { x: at.0, y: at.1 }, &Fixed);
}

#[test]
fn the_thumbnail_menu_changes_the_page_it_was_opened_on() {
    let mut w = window(3);
    thumb_menu(&mut w, 1);
    let labels = w.r.menu_labels9();
    assert_eq!(labels.len(), 21);
    assert_eq!(labels[4], "Insert Pages");
    assert_eq!(labels[5], "Delete Pages...");
    let page = |w: &EditorWindow, i: usize| {
        w.r.view()
            .and_then(|v| v.doc().page_info(i))
            .map(|p| (p.width, p.height))
    };
    // Duplicate copies page 2, whatever the view shows.
    w.run("thumb26.org.duplicate", &Fixed);
    assert_eq!(w.r.view().map(crate::ReaderView::page_count), Some(4));
    assert_eq!(page(&w, 1), page(&w, 2));
    // The next ribbon command is for the current page again.
    w.run("org.rotateRight", &Fixed);
    assert_eq!(w.m26.page, None);
}

#[test]
fn no_row_of_the_thumbnail_menu_is_dead() {
    let mut w = window(3);
    thumb_menu(&mut w, 1);
    let mut cmds = w.r.menu_commands26();
    cmds.retain(|(_, c)| c != "sub24.insertPages");
    let (rows, _) = w.r.sub24("sub24.insertPages");
    cmds.extend(
        rows.iter()
            .filter(|r| !r.4)
            .map(|r| (r.1.to_owned(), r.0.to_owned())),
    );
    let mut dead = Vec::new();
    for (label, cmd) in cmds {
        let mut w = window(3);
        thumb_menu(&mut w, 1);
        w.r.close_menu26();
        let state = |w: &mut EditorWindow| {
            let mut p = Ops::default();
            w.paint(&mut p);
            (p.0, w.r.view().map(|v| v.doc().edit_count()))
        };
        let before = state(&mut w);
        w.run(&cmd, &Fixed);
        if w.take_requests().is_empty() && state(&mut w) == before {
            dead.push(format!("{label} ({cmd})"));
        }
    }
    assert_eq!(dead, Vec::<String>::new());
}

#[test]
fn the_pages_panel_has_the_page_tools() {
    let mut w = window(3);
    w.r.show_pages26();
    texts(&mut w);
    let edits = |w: &EditorWindow| w.r.view().map(|v| v.doc().edit_count());
    let press = |w: &mut EditorWindow, id: &str| {
        let (x, y) = w.r.thumb_tool_point26(id).expect("tool");
        w.handle(
            Input::Press {
                x,
                y,
                count: 1,
                shift: false,
            },
            &Fixed,
        );
    };
    let before = edits(&w);
    // Grey until a page is chosen.
    press(&mut w, "org.rotateRight");
    assert_eq!(edits(&w), before);
    let (x, y) = w.r.thumb_point26(0).expect("thumbnail");
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    press(&mut w, "org.rotateRight");
    assert_ne!(edits(&w), before);
    press(&mut w, "tool26.insert");
    assert_eq!(w.r.menu_labels9().len(), 8);
}

#[test]
fn bookmarks_are_cut_pasted_and_pointed_elsewhere() {
    let mut w = window(3);
    let titles = |w: &EditorWindow| -> Vec<String> {
        w.r.view()
            .map(|v| v.doc().outline().into_iter().map(|i| i.title).collect())
            .unwrap_or_default()
    };
    let key = |w: &mut EditorWindow, k: Key| w.handle(Input::Key(k, Mods::default()), &Fixed);
    for t in ["A", "B"] {
        w.run("bm9.add", &Fixed);
        for _ in 0..20 {
            key(&mut w, Key::Backspace);
        }
        w.handle(Input::Text(t.into()), &Fixed);
        key(&mut w, Key::Enter);
    }
    assert_eq!(titles(&w), ["A", "B"]);
    w.r.selected_outline = Some(vec![0]);
    w.run("bm26.cut", &Fixed);
    assert_eq!(titles(&w), ["B"]);
    w.r.selected_outline = Some(vec![0]);
    w.run("bm26.paste", &Fixed);
    assert_eq!(titles(&w), ["B", "A"]);
    // Set Destination: the page in view.
    if let Some(v) = w.r.view_mut() {
        v.go_to(2, None);
    }
    w.run("bm26.destination", &Fixed);
    let target = w.r.view().map(|v| v.doc().outline()[1].target.clone());
    assert!(
        matches!(
            target,
            Some(Some(bo_pdfread::LinkTarget::Page { index: 2, .. }))
        ),
        "{target:?}"
    );
}

#[test]
fn pages_with_bookmarks_carry_a_ribbon_and_tools_say_what_they_do() {
    let mut w = window(3);
    w.run("bm9.add", &Fixed);
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
    w.r.show_pages26();
    texts(&mut w);
    assert!(w.r.ribbons38().is_empty());
    let (x, y) = w.r.thumb_tool_point26("thumb38.marks").expect("tool");
    w.handle(Input::Move { x, y }, &Fixed);
    for _ in 0..60 {
        w.handle(Input::Tick, &Fixed);
    }
    assert_eq!(w.r.tip9(), Some("Show Which Pages Have Bookmarks"));
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    assert_eq!(w.r.ribbons38().into_iter().collect::<Vec<_>>(), [0]);
}
