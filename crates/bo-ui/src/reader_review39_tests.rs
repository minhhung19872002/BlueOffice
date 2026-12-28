use super::{found, is_date, sheets, About, Dlg, Found};
use crate::editor_form8::Val;
use crate::editor_tests::{pdf, window, Fixed};
use crate::{EditorWindow, Input, ReaderRequest, ReaderWindow};
use bo_pdfread::{AnnotKind, NewAnnot, PdfDocument};
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("bo-review38-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).expect("folder");
        Self(p)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Write what the window asks for, as the host does.
fn host(w: &mut EditorWindow) {
    w.run("nothing", &Fixed);
    for r in w.take_requests() {
        if let ReaderRequest::WriteMany(files) = r {
            for (path, bytes) in files {
                std::fs::write(path, bytes).expect("written");
            }
        }
    }
}

fn set(w: &mut EditorWindow, id: &'static str, v: &str) {
    let f = &mut w.r.ids25.dlg.last_mut().expect("dialog").0;
    f.set(id, Val::Text(v.into()));
}

/// A reviewer with the review open.
fn joined(file: &Path, who: &str, me: &str) -> EditorWindow {
    let mut w = window(1);
    let bytes = std::fs::read(file).expect("there");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "a_review.pdf", Some(file.to_path_buf()));
    who.clone_into(&mut w.r.author);
    w.r.reviews38.loaded = true;
    me.clone_into(&mut w.r.reviews38.me);
    w
}

fn comment(w: &mut EditorWindow, text: &str) {
    let author = w.r.author.clone();
    let d = w.r.view_mut().expect("view").doc_mut();
    d.add_annotation(&NewAnnot {
        kind: AnnotKind::Note,
        page: 0,
        rects: vec![[20.0, 20.0, 40.0, 40.0]],
        contents: text.into(),
        author,
        color: [255, 220, 0],
    })
    .expect("note");
}

fn told(w: &mut EditorWindow) -> String {
    let mut p = crate::editor_tests::Rec::default();
    w.paint(&mut p);
    if matches!(w.r.ids25.dlg.last(), Some((_, Dlg::Details))) {
        w.r.pop25();
    }
    p.texts.join("|")
}

#[test]
fn what_is_written_about_a_review_is_read_again() {
    let a = About {
        by: "An\tB".into(),
        made: "2026-12-27".into(),
        deadline: "2020-01-31".into(),
        ended: true,
    };
    assert_eq!(About::parse(&a.text()), Some(a.clone()));
    assert!(a.late() && !About::default().late());
    assert_eq!(About::parse("something else"), None);
    assert!(is_date("2027-01-31"));
    for bad in [
        "2027-13-01",
        "27-01-01",
        "2027-1-1",
        "tomorrow",
        "2027-01-01-1",
    ] {
        assert!(!is_date(bad), "{bad}");
    }
}

#[test]
fn a_review_goes_through_a_shared_folder() {
    let folder = Folder::new("shared");
    let mut an = window(1);
    "An".clone_into(&mut an.r.author);
    an.run("nothing", &Fixed);
    assert!(an.r.enabled("share.sharedReview") && an.r.enabled("share.tracker"));
    an.run("share.sharedReview", &Fixed);
    an.r.review39_button("ok");
    assert!(told(&mut an).contains("Choose a folder"));
    set(&mut an, "folder", &folder.0.to_string_lossy());
    set(&mut an, "name", "a_review");
    set(&mut an, "deadline", "soon");
    an.r.review39_button("ok");
    assert!(told(&mut an).contains("2027-01-31"));
    set(&mut an, "deadline", "2099-01-31");
    an.r.review39_button("ok");
    assert!(told(&mut an).contains("a_review.pdf"));
    host(&mut an);
    let file = folder.0.join("a_review.pdf");
    // A second review does not write over the first.
    an.run("share.sharedReview", &Fixed);
    set(&mut an, "folder", &folder.0.to_string_lossy());
    set(&mut an, "name", "a_review.pdf");
    an.r.review39_button("ok");
    assert!(told(&mut an).contains("already a file"));
    an.r.review39_button("cancel");

    // Two people of the same name keep their files apart.
    let mut one = joined(&file, "Bo", "aaaa0001");
    let mut two = joined(&file, "Bo", "aaaa0002");
    comment(&mut one, "from one");
    one.run("review38.publish", &Fixed);
    assert!(told(&mut one).contains("published: 1"));
    host(&mut one);
    two.run("review38.check", &Fixed);
    assert!(told(&mut two).contains("comments: 1,"));
    let said = two.view().expect("view").doc().annotations();
    assert_eq!(said[0].contents, "from one");
    comment(&mut two, "from two");
    two.run("review38.publish", &Fixed);
    told(&mut two);
    host(&mut two);
    assert_eq!(sheets(&folder.0.join("a_review.comments")).len(), 2);
    one.run("review38.check", &Fixed);
    assert!(told(&mut one).contains("comments: 1,"));

    // The Tracker of the one who sent it; an ended review takes no more comments.
    an.run("share.tracker", &Fixed);
    an.r.tracker38_button("row", 0);
    let mut p = crate::editor_tests::Rec::default();
    an.paint(&mut p);
    let all = p.texts.join("|");
    assert!(
        all.contains("Bo: 1") && all.contains("Started by: An"),
        "{all}"
    );
    an.r.review39_button("end");
    an.r.review39_button("cancel");
    host(&mut an);
    two.run("review38.publish", &Fixed);
    assert!(told(&mut two).contains("has ended"));
    assert_eq!(two.take_requests().len(), 0);
}

#[test]
fn a_document_of_no_review_has_nothing_to_publish() {
    let mut w = window(1);
    w.run("review38.publish", &Fixed);
    w.run("review38.check", &Fixed);
    assert!(w.r.ids25.dlg.is_empty() && !pdf(1).is_empty());
}

/// Ticks until `done`, as the host sends them.
fn ticks(w: &mut EditorWindow, done: impl Fn(&EditorWindow) -> bool) {
    for _ in 0..500 {
        w.handle(Input::Tick, &Fixed);
        if done(w) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("nothing came");
}

fn comments(w: &EditorWindow) -> usize {
    w.view().expect("view").doc().annotations().len()
}

/// A review in `folder` with one comment of Bo published.
fn review(folder: &Path) -> PathBuf {
    let file = folder.join("a_review.pdf");
    let dir = folder.join("a_review.comments");
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(&file, pdf(1)).expect("written");
    std::fs::write(dir.join(super::ABOUT), About::default().text()).expect("written");
    let mut bo = joined(&file, "Bo", "aaaa0001");
    comment(&mut bo, "from Bo");
    bo.run("review38.publish", &Fixed);
    told(&mut bo);
    host(&mut bo);
    file
}

#[test]
fn new_comments_come_in_on_their_own() {
    let folder = Folder::new("auto");
    let file = review(&folder.0);
    let mut an = joined(&file, "An", "aaaa0002");
    assert_eq!(an.r.reviews38.every, 5);
    // Not while something is open.
    an.run("share.tracker", &Fixed);
    for _ in 0..5 {
        an.handle(Input::Tick, &Fixed);
    }
    assert!(an.r.reviews38.look.is_none() && comments(&an) == 0);
    an.r.review39_button("cancel");
    ticks(&mut an, |w| comments(w) == 1);
    assert!(an.r.ids25.dlg.is_empty(), "no dialog in the way");
    // The next look is minutes away.
    an.handle(Input::Tick, &Fixed);
    assert!(an.r.reviews38.look.is_none());

    // Turned off in the Tracker, nothing is looked for.
    let mut off = joined(&file, "Cy", "aaaa0003");
    off.run("share.tracker", &Fixed);
    let f = &mut off.r.ids25.dlg.last_mut().expect("tracker").0;
    f.set("auto", Val::Pick(0));
    off.r.review39_button("cancel");
    assert_eq!(off.r.reviews38.every, 0);
    for _ in 0..20 {
        off.handle(Input::Tick, &Fixed);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert_eq!(comments(&off), 0);
}

#[test]
fn a_folder_out_of_reach_is_named() {
    let folder = Folder::new("gone");
    let file = review(&folder.0);
    let mut an = joined(&file, "An", "aaaa0002");
    an.run("review38.check", &Fixed);
    assert!(told(&mut an).contains("comments: 1,"));
    let away = folder.0.with_extension("away");
    std::fs::rename(&folder.0, &away).expect("moved");
    for cmd in ["review38.check", "review38.publish"] {
        an.run(cmd, &Fixed);
        let said = told(&mut an);
        assert!(said.contains("cannot be reached"), "{cmd}: {said}");
    }
    assert_eq!(comments(&an), 1);
    // On its own: one line in the status bar and no dialog.
    an.r.reviews38.last = None;
    ticks(&mut an, |w| w.r.status.contains("cannot be reached"));
    assert!(an.r.ids25.dlg.is_empty());
    std::fs::rename(&away, &folder.0).expect("back");
    assert_eq!(
        found(&folder.0.join("other.pdf"), "x"),
        Found::NoReview,
        "a document of no review"
    );
}

#[test]
fn bluereader_takes_part_and_has_the_tracker() {
    let folder = Folder::new("reader");
    let file = review(&folder.0);
    let mut w = ReaderWindow::new("en-US");
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1100.0,
        },
        &Fixed,
    );
    assert!(w.enabled("share.tracker") && !w.enabled("share.sharedReview"));
    let bytes = std::fs::read(&file).expect("there");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "a_review.pdf", Some(file));
    w.reviews38.loaded = true;
    "aaaa0009".clone_into(&mut w.reviews38.me);
    w.run_command("share.sharedReview", &Fixed);
    let menu = w.menu.take().expect("menu").0;
    assert_eq!(menu.items().len(), 3);
    assert!(menu.items().iter().all(|i| !i.dim));
    w.run_command("review38.check", &Fixed);
    assert_eq!(w.view().expect("view").doc().annotations().len(), 1);
    w.pop25();
    w.run_command("share.tracker", &Fixed);
    assert!(matches!(w.ids25.dlg.last(), Some((_, Dlg::Tracker39))));
    w.review39_button("cancel");
    w.run_command("review38.publish", &Fixed);
    let asked = w.take_requests();
    assert!(asked
        .iter()
        .any(|r| matches!(r, ReaderRequest::WriteMany(_))));
}
