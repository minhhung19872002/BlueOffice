//! What a crash leaves and the next start finds: the "crash" is a recovery dropped without its
//! end, which frees the lock as the end of a process does.
use super::super::paper32::tests::{pdf, Fixed};
use super::*;
use bo_ui::EditorWindow;

struct Base(PathBuf);

impl Base {
    fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("bo-recover38-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("base");
        Self(p)
    }

    fn recovery(&self) -> Recovery {
        Recovery::new(self.0.clone(), Duration::ZERO)
    }

    fn folders(&self) -> usize {
        fs::read_dir(&self.0).expect("base").count()
    }
}

impl Drop for Base {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn window(name: &str, password: &str) -> EditorWindow {
    let mut doc = PdfDocument::open(pdf(), bo_pdfread::standard_fonts()).expect("pdf");
    if !password.is_empty() {
        doc.set_password(password, "owner").expect("protected");
    }
    let mut w = EditorWindow::new("en-US");
    PdfWindow::open(&mut w, doc, name, Some(format!("D:/x/{name}").into()));
    w
}

fn turn(w: &mut EditorWindow) {
    let d = PdfWindow::view_mut(w).expect("view").doc_mut();
    d.rotate_pages(&[0], 1).expect("rotates");
}

/// Ticks until nothing is left to copy.
fn settle(r: &mut Recovery, w: &EditorWindow) {
    for _ in 0..500 {
        r.tick(w).expect("copied");
        if r.job.is_none() && r.next(&w.unsaved_docs()).is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("no copy");
}

#[test]
fn a_crash_leaves_the_changes_and_the_next_start_opens_them() {
    let base = Base::new("crash");
    let mut r = base.recovery();
    let mut w = window("Báo cáo.pdf", "");
    r.tick(&w).expect("nothing to do");
    assert_eq!(base.folders(), 0);
    turn(&mut w);
    settle(&mut r, &w);
    // In use: another window of the program leaves it alone.
    let mut other = base.recovery();
    other.find();
    assert_eq!(other.names(), Vec::<String>::new());
    drop(r);
    let mut next = base.recovery();
    next.find();
    assert_eq!(next.names(), ["D:/x/Báo cáo.pdf"]);
    // Two starts at the same time: only one offers it.
    other.find();
    assert_eq!(other.names(), Vec::<String>::new());
    let mut w2 = EditorWindow::new("en-US");
    let doc = next.left[0].docs[0].clone();
    assert_eq!(next.open(&doc, "", &mut w2, &Fixed), Ok(true));
    let docs = w2.unsaved_docs();
    assert_eq!((docs.len(), docs[0].name.as_str()), (1, "Báo cáo.pdf"));
    let copy = w2.document(docs[0].key).expect("there");
    assert_eq!(copy.page_info(0).map(|p| p.rotate), Some(90));
    // The old copy is gone, this process has its own; none stays after a normal end.
    assert_eq!((next.left.len(), base.folders()), (0, 1));
    next.end();
    assert_eq!(base.folders(), 0);
}

#[test]
fn a_saved_document_has_no_copy() {
    let base = Base::new("saved");
    let mut r = base.recovery();
    let mut w = window("a.pdf", "");
    turn(&mut w);
    settle(&mut r, &w);
    let _ = PdfWindow::view_mut(&mut w)
        .expect("view")
        .doc_mut()
        .save()
        .expect("saved");
    r.tick(&w).expect("dropped");
    drop(r);
    let mut next = base.recovery();
    next.find();
    assert_eq!(next.names(), Vec::<String>::new());
}

#[test]
fn a_protected_copy_asks_for_its_password() {
    let base = Base::new("password");
    let mut r = base.recovery();
    let w = window("a.pdf", "abc");
    r.flush(&w).expect("copied");
    drop(r);
    let mut next = base.recovery();
    next.find();
    let doc = next.left[0].docs[0].clone();
    let mut w = EditorWindow::new("en-US");
    for wrong in ["", "abd"] {
        assert_eq!(next.open(&doc, wrong, &mut w, &Fixed), Ok(false));
        assert!(doc.file.exists());
    }
    assert_eq!(next.open(&doc, "abc", &mut w, &Fixed), Ok(true));
    assert!(!doc.file.exists());
}

#[test]
fn a_damaged_copy_stays_until_it_is_deleted() {
    let base = Base::new("damaged");
    let dir = base.0.join("1-2").join("0");
    fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("a.pdf");
    fs::write(&file, b"not a document").expect("file");
    fs::write(dir.join(NOTE), [0xff, 0xfe, 0]).expect("note");
    let mut r = base.recovery();
    r.find();
    assert_eq!(r.names(), ["a.pdf"]);
    let doc = r.left[0].docs[0].clone();
    let mut w = EditorWindow::new("en-US");
    assert!(r.open(&doc, "", &mut w, &Fixed).is_err());
    assert!(file.exists());
    r.remove(&file);
    assert_eq!(base.folders(), 0);
}

#[test]
fn names_of_copies_are_safe() {
    assert_eq!(file_name("Báo cáo.pdf"), "Báo cáo.pdf");
    let long = file_name(&"x".repeat(400));
    assert_eq!(long.len(), 84);
    let up = file_name("..\\..\\up.pdf");
    assert!(!up.contains(['\\', '/']) && up.to_lowercase().ends_with(".pdf"));
}

#[test]
fn the_host_gets_texts_and_not_keys() {
    let w = window("a.pdf", "");
    for key in ["pdfRecover38.changed", "pdfPrint.failed"] {
        assert_ne!(PdfWindow::text(&w, key, &[("error", "x")]), key);
    }
}

/// The bytes of every copy under `base`.
fn kept(base: &Base) -> Vec<Vec<u8>> {
    let runs = fs::read_dir(&base.0).expect("base").flatten();
    runs.flat_map(|r| fs::read_dir(r.path()).into_iter().flatten().flatten())
        .flat_map(|d| copies(&d.path()).collect::<Vec<_>>())
        .map(|p| fs::read(p).expect("copy"))
        .collect()
}

#[test]
fn a_copy_after_redaction_no_longer_has_the_words_and_goes_with_save() {
    let has = |b: &[u8]| {
        let doc = PdfDocument::open(b.to_vec(), bo_pdfread::standard_fonts()).expect("opens");
        let there = b"management";
        (b.windows(there.len()).any(|w| w == there), doc.page_count())
    };
    let base = Base::new("redacted");
    let mut r = base.recovery();
    let mut w = window("a.pdf", "");
    turn(&mut w);
    settle(&mut r, &w);
    let before = kept(&base);
    assert_eq!(before.len(), 1);
    assert_eq!(has(&before[0]), (true, 1));
    let d = PdfWindow::view_mut(&mut w).expect("view").doc_mut();
    d.redact(&[(0, [0.0, 0.0, 792.0, 792.0])]).expect("redacts");
    settle(&mut r, &w);
    let after = kept(&base);
    assert_eq!(after.len(), 1);
    assert_eq!(has(&after[0]), (false, 1));
    let d = PdfWindow::view_mut(&mut w).expect("view").doc_mut();
    let _ = d.save().expect("saved");
    r.tick(&w).expect("dropped");
    assert_eq!(kept(&base), Vec::<Vec<u8>>::new());
    r.end();
    assert_eq!(base.folders(), 0);
}

#[test]
fn what_was_removed_for_good_leaves_the_copy_at_once() {
    let base = Base::new("purge");
    // The next copy would be an hour away.
    let mut r = Recovery::new(base.0.clone(), Duration::from_secs(3600));
    let mut w = window("a.pdf", "");
    let doc = |w: &mut EditorWindow, f: &mut dyn FnMut(&mut PdfDocument)| {
        f(PdfWindow::view_mut(w).expect("view").doc_mut());
    };
    doc(&mut w, &mut |d| {
        d.set_info("Title", "KEPTSECRET").expect("title");
    });
    r.flush(&w).expect("copied");
    let held = |base: &Base| {
        let mut all = Vec::new();
        for process in fs::read_dir(&base.0).expect("base").flatten() {
            for d in fs::read_dir(process.path()).expect("dir").flatten() {
                all.extend(copies(&d.path()));
            }
        }
        assert_eq!(all.len(), 1);
        let bytes = fs::read(&all[0]).expect("copy");
        let d = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
        d.info("Title").unwrap_or_default()
    };
    assert_eq!(held(&base), "KEPTSECRET");
    doc(&mut w, &mut |d| {
        d.remove_hidden_data(bo_pdfread::HiddenData::all())
            .expect("sanitized");
    });
    for _ in 0..500 {
        r.tick(&w).expect("copied");
        if r.job.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(held(&base), "");
}
