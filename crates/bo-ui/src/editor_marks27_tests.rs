//! Round 27 of BlueEditor: page Copy / Paste, bookmark Properties, files and contents page.
use crate::editor_form8::Val;
use crate::editor_tests::{window, Fixed, Rec};
use crate::editor_window::TAB_ORGANIZE;
use crate::reader_window::ReaderRequest;
use crate::EditorWindow;
use bo_pdfread::{FieldActionKind, LinkTarget, OutlineItem, PdfDocument};

fn refs() -> PdfDocument {
    let b = include_bytes!("../../bo-pdfread/testdata/page-references.pdf").to_vec();
    PdfDocument::open(b, bo_pdfread::standard_fonts()).expect("pdf")
}

fn with_refs() -> EditorWindow {
    let mut w = window(2);
    w.r.open(refs(), "refs.pdf", None);
    w.paint(&mut Rec::default());
    w
}

fn text(w: &mut EditorWindow, i: usize) -> String {
    let d = w.view_mut().expect("view").doc_mut();
    let p = d.render(i, bo_pdfread::RenderOptions::default());
    let p = p.expect("page");
    p.chars.iter().map(|c| c.text.as_str()).collect()
}

fn links(w: &mut EditorWindow, i: usize) -> Vec<LinkTarget> {
    let d = w.view_mut().expect("view").doc_mut();
    let p = d.render(i, bo_pdfread::RenderOptions::default());
    p.expect("page")
        .links
        .iter()
        .map(|l| l.target.clone())
        .collect()
}

#[test]
fn pages_pasted_in_their_document_keep_their_links() {
    let mut w = with_refs();
    w.show_tab(TAB_ORGANIZE, &Fixed);
    let (first, before) = (text(&mut w, 0), links(&mut w, 0));
    w.org.select_range(0, 0);
    w.run("pages27.copy", &Fixed);
    w.org.select_range(5, 5);
    w.run("pages27.paste", &Fixed);
    assert_eq!(w.page_total(), 7);
    assert_eq!(text(&mut w, 6), first);
    // Nothing before the copy moved: every link leads where it did.
    assert_eq!(links(&mut w, 6), before);
    // A second paste, now before other pages.
    w.org.select_range(0, 0);
    w.run("pages27.paste", &Fixed);
    assert_eq!(w.page_total(), 8);
    assert_eq!(text(&mut w, 1), first);
    assert_eq!(links(&mut w, 1).len(), before.len());
    w.run("edit.undo", &Fixed);
    w.run("edit.undo", &Fixed);
    assert_eq!(w.page_total(), 6);
}

#[test]
fn pages_are_pasted_into_another_open_file() {
    let mut w = with_refs();
    // The file opens at its second page.
    w.view_mut().expect("view").go_to(0, None);
    let first = text(&mut w, 0);
    w.org.select_range(0, 0);
    w.run("pages27.copy", &Fixed);
    w.r.run_command("docTab18.0", &Fixed);
    assert_eq!(w.page_total(), 2);
    w.org.select_range(0, 0);
    w.run("pages27.paste", &Fixed);
    assert_eq!(w.page_total(), 3);
    assert_eq!(text(&mut w, 1), first);
    // The other file is as it was.
    w.r.run_command("docTab18.1", &Fixed);
    assert_eq!(w.page_total(), 6);
}

#[test]
fn properties_change_the_look_and_the_action_in_one_step() {
    let mut w = with_refs();
    w.r.select_bookmark27(&[2]);
    w.run("bm27.properties", &Fixed);
    let f = &mut w.form8.last_mut().expect("dialog").0;
    assert_eq!(f.pick("action"), 0);
    f.set("style", Val::Pick(3));
    f.set("color", Val::Pick(5));
    f.set("action", Val::Pick(3));
    f.set("value", Val::Text("https://example.com/a".into()));
    let f = f.clone();
    w.form8.pop();
    w.bookmark27_ok(&f, &[2]);
    let b = |w: &EditorWindow| w.r.bookmark27().expect("bookmark").1;
    let now = b(&w);
    assert!(now.bold && now.italic);
    assert_eq!(now.color, Some([0.0, 0.0, 1.0]));
    assert_eq!(
        now.target,
        Some(LinkTarget::Uri("https://example.com/a".into()))
    );
    // A page the document lacks keeps the dialog.
    let mut bad = f;
    bad.set("action", Val::Pick(2));
    bad.set("value", Val::Text("99".into()));
    w.bookmark27_ok(&bad, &[2]);
    assert_eq!(w.form8.len(), 1);
    w.form8.clear();
    w.run("edit.undo", &Fixed);
    w.r.select_bookmark27(&[2]);
    assert!(!b(&w).bold && b(&w).title == now.title);
}

#[test]
fn new_bookmarks_get_the_kept_look_and_a_script_survives_the_dialog() {
    let mut w = with_refs();
    w.r.select_bookmark27(&[0]);
    w.r.run_command("bm27.newLook", &Fixed);
    w.r.run_command("bm9.add", &Fixed);
    let new = w.r.bookmark27().expect("new").1;
    assert!(new.bold && new.italic && new.color == Some([1.0, 0.0, 0.0]));
    // OK without a change of the action keeps a script.
    let d = w.view().expect("view").doc();
    let items = d.outline();
    let k = items
        .iter()
        .position(|i| i.title == "Script")
        .expect("script");
    let id = items[k].id.expect("object");
    let was = d.outline_action(id);
    assert!(matches!(was, Some(FieldActionKind::JavaScript(_))));
    w.r.select_bookmark27(&[k]);
    w.run("bm27.properties", &Fixed);
    let mut f = w.form8.pop().expect("dialog").0;
    f.set("style", Val::Pick(1));
    w.bookmark27_ok(&f, &[k]);
    let d = w.view().expect("view").doc();
    assert_eq!(d.outline_action(id), was);
    assert!(d.outline()[k].bold);
}

#[test]
fn bookmarks_go_out_and_come_in_and_make_a_contents_page() {
    let mut w = with_refs();
    let n = w.view().expect("view").doc().outline().len();
    w.take_requests();
    w.r.run_command("bm27.exportAll", &Fixed);
    let bytes =
        w.r.take_requests()
            .into_iter()
            .find_map(|r| match r {
                ReaderRequest::SaveBytes { name, bytes } if name == "refs_bkm.xml" => Some(bytes),
                _ => None,
            })
            .expect("file");
    assert!(w.file_picked27("bookmarks27", "refs_bkm.xml", &bytes));
    assert_eq!(w.view().expect("view").doc().outline().len(), 2 * n);
    w.run("bm27.contents", &Fixed);
    let f = w.form8.pop().expect("dialog").0;
    w.contents27_ok(&f);
    // Twice the bookmarks: two pages of contents before the six pages.
    assert_eq!(w.page_total(), 8);
    assert!(text(&mut w, 0).contains("Two closed"));
}

#[test]
fn a_bookmark_cut_in_one_file_is_pasted_in_another() {
    let mut w = with_refs();
    w.r.select_bookmark27(&[0]);
    w.r.run_command("bm26.cut", &Fixed);
    w.r.run_command("docTab18.0", &Fixed);
    w.r.run_command("bm26.paste", &Fixed);
    let o = w.view().expect("view").doc().outline();
    assert_eq!(o.len(), 1);
    assert_eq!((o[0].title.as_str(), o[0].bold), ("One", true));
    let _: Vec<OutlineItem> = o;
}

#[test]
fn long_titles_wrap_and_every_line_belongs_to_the_bookmark() {
    let mut w = window(2);
    let item = |t: String| OutlineItem {
        title: t,
        ..OutlineItem::default()
    };
    let items = [item("many words ".repeat(12)), item("short".into())];
    let d = w.view_mut().expect("view").doc_mut();
    d.set_outline(&items).expect("set");
    w.after_doc_edit();
    w.r.show_bookmarks27();
    w.paint(&mut Rec::default());
    let one = w.r.row_heights27();
    w.r.run_command("bm27.wrap", &Fixed);
    w.paint(&mut Rec::default());
    let many = w.r.row_heights27();
    assert!(many[0] > one[0] * 2.0, "{one:?} {many:?}");
    assert!((many[1] - one[1]).abs() < 0.5);
}
