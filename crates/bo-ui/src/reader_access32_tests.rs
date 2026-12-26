//! Own-drawn dialogs, the File page, layers, attachments and notes as elements.
use crate::reader_tests::Fixed;
use crate::reader_window::comments31::Nowhere;
use crate::reader_window::{Panel, ReaderWindow};
use crate::{AccessItem, AccessRole, Input, Key, Mods, PdfWindow};
use bo_pdfread::{AnnotKind, NewAnnot, PdfDocument};

/// Two layers under a heading (the second hidden and locked), two attached files.
fn sample() -> PdfDocument {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [4 0 R 5 0 R] /D << \
         /Order [[(Plans) 4 0 R 5 0 R]] /OFF [5 0 R] /Locked [5 0 R] >> >> \
         /Names << /EmbeddedFiles << /Names [(a) 6 0 R (b) 7 0 R] >> >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
        "<< /Type /OCG /Name (Walls) >>",
        "<< /Type /OCG /Name (Pipes) >>",
        "<< /Type /Filespec /F (data.csv) /Desc (Data table) /EF << /F 8 0 R >> >>",
        "<< /Type /Filespec /F (notes.txt) /EF << /F 8 0 R >> >>",
        "<< /Length 3 >>\nstream\n1,2\nendstream",
        "<< /Title (Yearly plan) /Author (An) >>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    for (i, o) in objs.iter().enumerate() {
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    out.extend_from_slice(b"trailer\n<< /Size 10 /Root 1 0 R /Info 9 0 R >>\n%%EOF\n");
    PdfDocument::open(out, bo_pdfread::standard_fonts()).expect("sample")
}

fn window(doc: PdfDocument) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.0), &Fixed);
    let (width, height) = (1400.0, 1000.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    let long = "/a/very/long/folder/name/that/does/not/fit/in/the/row/of/the/dialog/at/all";
    w.open(doc, "plan.pdf", Some(format!("{long}/plan.pdf").into()));
    show(&mut w);
    w
}

fn show(w: &mut ReaderWindow) {
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    w.paint(&mut Nowhere);
}

fn items(w: &ReaderWindow) -> Vec<AccessItem> {
    PdfWindow::accessibility(w)
}

fn names(w: &ReaderWindow) -> Vec<String> {
    items(w).into_iter().map(|i| i.name).collect()
}

fn get(w: &ReaderWindow, name: &str) -> AccessItem {
    let found = items(w).into_iter().find(|i| i.name == name);
    found.unwrap_or_else(|| panic!("{name}: {:?}", names(w)))
}

fn invoke(w: &mut ReaderWindow, name: &str) -> bool {
    let key = get(w, name).key;
    let done = PdfWindow::invoke(w, &key, &Fixed);
    show(w);
    done
}

fn focused(w: &ReaderWindow) -> AccessItem {
    let key = PdfWindow::access_focus(w).expect("focus");
    let i = items(w).into_iter().find(|i| i.key == key);
    i.unwrap_or_else(|| panic!("no element {key}"))
}

/// Every key once, every element named, with a box, and reached at its centre before what lies under it.
fn sound(w: &ReaderWindow) {
    let all = items(w);
    let mut keys = std::collections::HashSet::new();
    for i in &all {
        assert!(keys.insert(i.key.clone()), "twice: {}", i.key);
        if i.key.starts_with("own:") && i.role != AccessRole::Window {
            assert!(!i.name.trim().is_empty() && i.rect[2] > 0.0, "{i:?}");
            let (x, y) = (i.rect[0] + i.rect[2] / 2.0, i.rect[1] + i.rect[3] / 2.0);
            let on = |o: &&AccessItem| super::super::inside(o.rect, x, y);
            let first = all.iter().find(on).expect("itself");
            assert!(
                first.key.starts_with("own:") && first.role != AccessRole::Window,
                "{i:?} under {first:?}"
            );
        }
    }
}

fn key(w: &mut ReaderWindow, k: Key) {
    w.handle(Input::Key(k, Mods::default()), &Fixed);
    show(w);
}

#[test]
fn preferences_are_read_and_worked() {
    let mut w = window(sample());
    w.run_command("bs.prefs", &Fixed);
    show(&mut w);
    sound(&w);
    assert_eq!(focused(&w).name, "Preferences");
    let general = get(&w, "General");
    assert_eq!((general.role, general.selected), (AccessRole::Tab, true));
    // An option that is not offered is there but not usable; what is under the dialog too.
    let grey = get(&w, "Use fixed resolution for snapshots");
    assert!(!grey.enabled && !get(&w, "plan.pdf").enabled);
    assert!(!PdfWindow::invoke(&mut w, &grey.key, &Fixed));
    assert!(invoke(&mut w, "Smooth scrolling, check box, not checked"));
    assert!(get(&w, "Smooth scrolling, check box, checked").selected);
    assert!(invoke(&mut w, "Identity"));
    let author = |w: &ReaderWindow| {
        let i = items(w).into_iter().find(|i| i.key == "own:prefs:author");
        i.expect("author").name
    };
    assert!(author(&w).starts_with("Comment author"), "{}", author(&w));
    assert!(PdfWindow::invoke(&mut w, "own:prefs:author", &Fixed));
    show(&mut w);
    // The dialog that asks for the name is on top; the one under it waits.
    assert_eq!(focused(&w).role, AccessRole::Edit);
    assert!(!get(&w, "General").enabled);
    w.handle(Input::Text("Binh".into()), &Fixed);
    key(&mut w, Key::Enter);
    assert!(author(&w).ends_with("Binh"), "{}", author(&w));
    assert!(invoke(&mut w, "OK"));
    assert!(items(&w).iter().all(|i| !i.key.starts_with("own:")));
    assert!(w.preferences().contains("Binh"));
}

#[test]
fn properties_are_read_whole() {
    let mut w = window(sample());
    w.open_properties();
    show(&mut w);
    sound(&w);
    get(&w, "Title: Yearly plan");
    get(&w, "Subject");
    // The path is cut on the screen, not when it is read.
    let path = "/a/very/long/folder/name/that/does/not/fit/in/the/row/of/the/dialog/at/all";
    get(&w, &format!("Location: {path}"));
    assert!(invoke(&mut w, "Security"));
    assert!(get(&w, "Security").selected);
    get(&w, "Printing: Yes");
    assert!(invoke(&mut w, "Close") || invoke(&mut w, "OK"));
    assert!(items(&w).iter().all(|i| !i.key.starts_with("own:")));
}

#[test]
fn the_comment_filter_is_read_and_worked() {
    let mut w = window(sample());
    let d = w.view_mut().expect("view").doc_mut();
    d.add_annotation(&note("An", "first")).expect("note");
    d.add_annotation(&note("Binh", "second")).expect("note");
    w.run_command("nav.comments", &Fixed);
    show(&mut w);
    let count = |w: &ReaderWindow| {
        items(w)
            .iter()
            .filter(|i| i.key.starts_with("comment:"))
            .count()
    };
    assert_eq!(count(&w), 2);
    assert!(invoke(&mut w, "Filter Comments"));
    sound(&w);
    assert_eq!(focused(&w).key, "own:filter");
    assert!(items(&w)
        .iter()
        .all(|i| i.enabled == i.key.starts_with("own:")));
    assert!(invoke(&mut w, "Binh, check box, not checked"));
    assert!(get(&w, "Binh, check box, checked").selected);
    assert!(invoke(&mut w, "OK"));
    assert_eq!(count(&w), 1);
    assert!(get(&w, "Filter Comments").selected);
}

#[test]
fn the_file_page_is_read_and_worked() {
    let mut w = window(sample());
    assert!(PdfWindow::invoke(&mut w, "tab:0", &Fixed));
    show(&mut w);
    for page in ["Open", "Properties", "Save As", "Share", "Skins"] {
        assert!(invoke(&mut w, page));
        sound(&w);
        let now = focused(&w);
        assert_eq!((now.name.as_str(), now.selected), (page, true));
        // The document is behind the page; the tabs over it still work.
        let all = items(&w);
        assert!(all.iter().all(|i| i.role != AccessRole::Document));
        assert!(all.iter().any(|i| i.key == "tab:1" && i.enabled));
    }
    assert!(!get(&w, "Save").enabled);
    assert!(invoke(&mut w, "White") && get(&w, "White").selected);
    key(&mut w, Key::Up);
    assert_eq!(focused(&w).name, "Share");
    assert!(invoke(&mut w, "Properties"));
    get(&w, "Title: Yearly plan");
    assert!(invoke(&mut w, "Security"));
    get(&w, "Printing: Allowed");
    assert!(PdfWindow::invoke(&mut w, "tab:1", &Fixed));
    show(&mut w);
    assert!(items(&w).iter().all(|i| !i.key.starts_with("own:")));
}

#[test]
fn layers_and_attachments_are_read_and_worked() {
    let mut w = window(sample());
    w.show_panel(Panel::Layers);
    show(&mut w);
    let walls = get(&w, "Plans: Walls, shown");
    assert!(walls.enabled && walls.selected);
    assert!(!get(&w, "Plans: Pipes, hidden").enabled);
    assert!(invoke(&mut w, "Plans: Walls, shown"));
    get(&w, "Plans: Walls, hidden");
    w.show_panel(Panel::Attachments);
    show(&mut w);
    let save = |w: &ReaderWindow| items(w).into_iter().find(|i| i.key == "panel:att.save");
    assert!(!save(&w).expect("save").enabled);
    get(&w, "notes.txt, 0 KB");
    assert!(invoke(&mut w, "data.csv, Data table, 0 KB"));
    assert!(get(&w, "data.csv, Data table, 0 KB").selected);
    assert!(save(&w).expect("save").enabled);
    assert!(PdfWindow::invoke(&mut w, "panel:att.open", &Fixed));
    show(&mut w);
    // The warning before a file is opened is a dialog like the others.
    assert_eq!(focused(&w).key, "dialog");
    assert!(focused(&w).name.contains("data.csv"));
    assert!(!get(&w, "notes.txt, 0 KB").enabled);
}

fn note(author: &str, text: &str) -> NewAnnot {
    NewAnnot {
        kind: AnnotKind::Note,
        page: 0,
        rects: vec![[100.0, 100.0, 120.0, 120.0]],
        color: [255, 214, 0],
        author: author.into(),
        contents: text.into(),
    }
}

#[test]
fn open_notes_are_read_and_worked() {
    let mut w = window(sample());
    let d = w.view_mut().expect("view").doc_mut();
    d.add_annotation(&note("An", "look here")).expect("note");
    let a = d.annotations().into_iter().next().expect("comment");
    show(&mut w);
    w.open_note10(&a, false);
    show(&mut w);
    let all = items(&w);
    let body = all
        .iter()
        .position(|i| i.key.starts_with("note:") && i.key.ends_with(":text"));
    let body = body.expect("note");
    assert!(all[body].name.starts_with("Note by An, ") && all[body].name.ends_with(": look here"));
    let doc = all.iter().position(|i| i.role == AccessRole::Document);
    assert!(body < doc.expect("document"));
    let text = all[body].key.clone();
    assert!(PdfWindow::invoke(&mut w, &text, &Fixed));
    show(&mut w);
    assert_eq!(focused(&w).key, text);
    w.handle(Input::Text("!".into()), &Fixed);
    show(&mut w);
    assert!(focused(&w).name.contains('!'), "{}", focused(&w).name);
    assert!(invoke(&mut w, "Close note"));
    assert!(items(&w).iter().all(|i| !i.key.starts_with("note:")));
}

#[test]
fn the_print_dialog_is_read_and_worked() {
    let mut w = window(sample());
    w.open_print(vec!["Paper maker".into(), "Second".into()], None, &Fixed);
    show(&mut w);
    let named = |w: &ReaderWindow, name: &str| {
        let all = items(w);
        let i = all
            .iter()
            .find(|i| i.name == name && i.key.starts_with("own:print"));
        i.unwrap_or_else(|| {
            panic!(
                "{name}: {:?}",
                all.iter().map(|i| &i.name).collect::<Vec<_>>()
            )
        })
        .clone()
    };
    assert_eq!(named(&w, "Print").role, AccessRole::Window);
    assert_eq!(named(&w, "Copies: 1").role, AccessRole::Edit);
    assert_eq!(focused(&w).name, "Copies: 1");
    assert!(named(&w, "All pages").selected && !named(&w, "Current page").selected);
    assert!(
        !named(&w, "Collate, check box, checked").enabled,
        "one copy"
    );
    // One more copy; then Collate can be used.
    let up = items(&w)
        .into_iter()
        .find(|i| i.key == "own:print:CopiesUp");
    assert!(PdfWindow::invoke(&mut w, &up.expect("arrow").key, &Fixed));
    show(&mut w);
    assert!(named(&w, "Copies: 2").enabled);
    assert!(named(&w, "Collate, check box, checked").enabled);
    // An open list is read alone, without what it covers.
    let box_ = named(&w, "Name: Paper maker").key;
    assert!(PdfWindow::invoke(&mut w, &box_, &Fixed));
    show(&mut w);
    assert!(items(&w).iter().all(|i| i.key != "own:print:Copies"));
    assert!(named(&w, "Paper maker").selected);
    let k = named(&w, "Second").key;
    assert!(PdfWindow::invoke(&mut w, &k, &Fixed));
    show(&mut w);
    assert_eq!(w.print_printer().as_deref(), Some("Second"));
    // The window behind it cannot be reached.
    let all = items(&w);
    let tab = all.iter().find(|i| i.role == AccessRole::Tab).expect("tab");
    assert!(!tab.enabled);
}

#[test]
fn the_digital_id_dialogs_are_read_and_worked() {
    let mut w = window(sample());
    w.run_command("sign.ids", &Fixed);
    show(&mut w);
    let all = items(&w);
    let front = all.iter().find(|i| i.role == AccessRole::Window);
    let front = front.expect("dialog");
    assert!(front.key == "own:sign0" && front.name.starts_with("Digital IDs"));
    assert!(focused(&w).key.starts_with("own:sign0"));
    let close = all.iter().find(|i| i.key == "own:sign0:close").expect("x");
    assert!(PdfWindow::invoke(&mut w, &close.key, &Fixed));
    show(&mut w);
    assert!(items(&w).iter().all(|i| !i.key.starts_with("own:sign")));
}
