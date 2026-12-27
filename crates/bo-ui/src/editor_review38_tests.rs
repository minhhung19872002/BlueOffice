use super::{is_date, sheets, About};
use crate::editor_form8::Val;
use crate::editor_tests::{pdf, window, Fixed};
use crate::{EditorWindow, ReaderRequest};
use bo_pdfread::{AnnotKind, NewAnnot, PdfDocument};
use std::path::{Path, PathBuf};

struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("bo-review38-{}", std::process::id()));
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
    for r in w.take_requests() {
        if let ReaderRequest::WriteMany(files) = r {
            for (path, bytes) in files {
                std::fs::write(path, bytes).expect("written");
            }
        }
    }
}

fn set(w: &mut EditorWindow, id: &'static str, v: &str) {
    let f = &mut w.form8.last_mut().expect("dialog").0;
    f.set(id, Val::Text(v.into()));
}

/// A reviewer with the review open.
fn joined(file: &Path, who: &str, me: &str) -> EditorWindow {
    let mut w = window(1);
    let bytes = std::fs::read(file).expect("there");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "a_review.pdf", Some(file.to_path_buf()));
    who.clone_into(&mut w.r.author);
    w.reviews38.loaded = true;
    me.clone_into(&mut w.reviews38.me);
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
    w.form8_button("ok");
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
    let folder = Folder::new();
    let mut an = window(1);
    "An".clone_into(&mut an.r.author);
    an.run("nothing", &Fixed);
    assert!(an.r.enabled("share.sharedReview") && an.r.enabled("share.tracker"));
    an.run("share.sharedReview", &Fixed);
    an.form8_button("ok");
    assert!(told(&mut an).contains("Choose a folder"));
    set(&mut an, "folder", &folder.0.to_string_lossy());
    set(&mut an, "name", "a_review");
    set(&mut an, "deadline", "soon");
    an.form8_button("ok");
    assert!(told(&mut an).contains("2027-01-31"));
    set(&mut an, "deadline", "2099-01-31");
    an.form8_button("ok");
    assert!(told(&mut an).contains("a_review.pdf"));
    host(&mut an);
    let file = folder.0.join("a_review.pdf");
    // A second review does not write over the first.
    an.run("share.sharedReview", &Fixed);
    set(&mut an, "folder", &folder.0.to_string_lossy());
    set(&mut an, "name", "a_review.pdf");
    an.form8_button("ok");
    assert!(told(&mut an).contains("already a file"));
    an.form8_button("cancel");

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
    an.tracker38_button("row", 0);
    let mut p = crate::editor_tests::Rec::default();
    an.paint(&mut p);
    let all = p.texts.join("|");
    assert!(
        all.contains("Bo: 1") && all.contains("Started by: An"),
        "{all}"
    );
    an.form8_button("end");
    an.form8_button("cancel");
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
    assert!(w.form8.is_empty() && !pdf(1).is_empty());
}
