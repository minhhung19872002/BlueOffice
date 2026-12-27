//! After each way of writing the open document's file, Save works on and is not refused.
use super::super::paper32::tests::pdf;
use super::*;
use bo_pdfread::PdfDocument;
use bo_ui::{EditorWindow, ReaderWindow};
use std::fs;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("bo-write39-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("folder");
        fs::write(p.join("a.pdf"), pdf()).expect("file");
        Self(p)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn open(w: &mut dyn PdfWindow, path: &Path) {
    let doc = open_pdf(path).expect("opens");
    let name = path.file_name().expect("name").to_string_lossy();
    w.open(doc, &name, Some(path.to_path_buf()));
}

fn both() -> [Box<dyn PdfWindow>; 2] {
    [
        Box::new(ReaderWindow::new("en-US")),
        Box::new(EditorWindow::new("en-US")),
    ]
}

fn turn(w: &mut dyn PdfWindow) {
    let d = w.view_mut().expect("view").doc_mut();
    d.rotate_pages(&[0], 1).expect("rotates");
}

fn turned(path: &Path) -> u16 {
    let bytes = fs::read(path).expect("there");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    let turn = doc.page_info(0).expect("page").rotate;
    u16::try_from(turn).expect("angle")
}

/// An edit and Save reach the file.
fn saves(w: &mut dyn PdfWindow, path: &Path) {
    let before = turned(path);
    turn(w);
    save(w);
    assert_eq!(turned(path), (before + 90) % 360);
}

#[test]
fn save_and_save_as_go_on() {
    for (i, mut w) in both().into_iter().enumerate() {
        let d = Dir::new(&format!("save{i}"));
        let (a, b) = (d.0.join("a.pdf"), d.0.join("b.pdf"));
        open(w.as_mut(), &a);
        saves(w.as_mut(), &a);
        saves(w.as_mut(), &a);
        save_as(w.as_mut(), b.clone());
        saves(w.as_mut(), &b);
        assert_eq!((turned(&a), turned(&b)), (180, 270));
    }
}

#[test]
fn save_goes_on_after_a_smaller_copy_over_the_file() {
    let d = Dir::new("reduce");
    let a = d.0.join("a.pdf");
    let mut w = EditorWindow::new("en-US");
    open(&mut w, &a);
    let small = PdfWindow::view_mut(&mut w).expect("view").doc().snapshot();
    let small = [small.expect("bytes"), b"\n% smaller\n".to_vec()].concat();
    assert!(result(&mut w, &a, &|p| bo_savefile::write(p, &small)));
    saves(&mut w, &a);
}

#[test]
fn save_goes_on_after_several_files_with_its_own_among_them() {
    let d = Dir::new("many");
    let a = d.0.join("a.pdf");
    let mut w = EditorWindow::new("en-US");
    open(&mut w, &a);
    let longer = [pdf(), b"\n% again\n".to_vec()].concat();
    many(
        &mut w,
        &[(a.clone(), longer), (d.0.join("b.pdf"), pdf())],
        0,
    );
    assert!(d.0.join("b.pdf").exists());
    saves(&mut w, &a);
}

#[test]
fn a_signed_copy_over_the_file_takes_the_place_of_its_tab() {
    for (i, mut w) in both().into_iter().enumerate() {
        let d = Dir::new(&format!("signed{i}"));
        let (a, b) = (d.0.join("a.pdf"), d.0.join("b.pdf"));
        open(w.as_mut(), &a);
        turn(w.as_mut());
        let parts = |w: &mut dyn PdfWindow| {
            let doc = w.view_mut().expect("view").doc();
            doc.snapshot_parts().expect("parts")
        };
        let p = parts(w.as_mut());
        assert!(signed(w.as_mut(), &a, &p));
        // One tab, and nothing left that could write the document without it.
        assert_eq!(w.unsaved_docs().len(), 0);
        assert!(!w.open_elsewhere(&a));
        assert_eq!(turned(&a), 90);
        saves(w.as_mut(), &a);
        // Under another name it opens beside the document, which stays as it is.
        turn(w.as_mut());
        let p = parts(w.as_mut());
        assert!(signed(w.as_mut(), &b, &p));
        assert_eq!(w.path(), Some(b.as_path()));
        assert!(w.open_elsewhere(&a));
        assert_eq!(w.unsaved_docs().len(), 1);
        saves(w.as_mut(), &b);
    }
}

#[test]
fn a_file_open_in_another_tab_is_not_written_over() {
    let d = Dir::new("other");
    let (a, b) = (d.0.join("a.pdf"), d.0.join("b.pdf"));
    fs::write(&b, pdf()).expect("file");
    let mut w = EditorWindow::new("en-US");
    open(&mut w, &a);
    open(&mut w, &b);
    turn(&mut w);
    let upper = PathBuf::from(a.to_string_lossy().to_uppercase());
    save_as(&mut w, upper);
    assert_eq!(PdfWindow::path(&w), Some(b.as_path()));
    assert!(!result(&mut w, &a, &|p| bo_savefile::write(p, b"x")));
    many(&mut w, &[(a.clone(), b"x".to_vec())], 0);
    assert_eq!(fs::read(&a).expect("there"), pdf());
    // Still to be saved.
    assert_eq!(w.unsaved_docs().len(), 1);
    save(&mut w);
    assert_eq!(turned(&b), 90);
}

#[test]
fn save_is_refused_after_another_program_wrote_the_file() {
    let d = Dir::new("changed");
    let a = d.0.join("a.pdf");
    let mut w = EditorWindow::new("en-US");
    open(&mut w, &a);
    turn(&mut w);
    let theirs = [pdf(), b"\n% theirs\n".to_vec()].concat();
    fs::write(&a, &theirs).expect("written");
    save(&mut w);
    assert_eq!(fs::read(&a).expect("there"), theirs);
}
