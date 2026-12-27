use super::{by_size, Dlg36, FormWhat};
use crate::editor_form8::Val;
use crate::editor_tests::{pdf, window, Fixed};
use crate::editor_window::EditorWindow;
use crate::reader_window::ReaderRequest;
use crate::PdfWindow;
use bo_pdfread::PdfDocument;
use std::path::{Path, PathBuf};

fn open(bytes: &[u8]) -> PdfDocument {
    PdfDocument::open(bytes.to_vec(), bo_pdfread::standard_fonts()).expect("opens")
}

/// The files asked to be written, written.
fn write(w: &mut EditorWindow) -> Vec<(PathBuf, usize)> {
    let mut out = Vec::new();
    for r in w.take_requests() {
        if let ReaderRequest::WriteMany(files) = r {
            for (path, bytes) in files {
                std::fs::write(&path, &bytes).expect("written");
                out.push((path, open(&bytes).page_count()));
            }
            w.files_written(true);
        }
    }
    out
}

#[test]
fn parts_go_beside_the_file_and_over_nothing() {
    let dir = std::env::temp_dir().join(format!("bo-split38-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let (a, b) = (dir.join("a.pdf"), dir.join("b.pdf"));
    std::fs::write(&b, pdf(2)).expect("written");
    let mut w = window(4);
    w.set_path(a.clone());
    w.run("org.split", &Fixed);
    let set = |w: &mut EditorWindow, id: &'static str, v: Val| {
        w.form8.last_mut().expect("dialog").0.set(id, v);
    };
    set(&mut w, "pages", Val::Text("3".into()));
    w.form8_button("ok");
    let at = |n: &str| dir.join(n);
    assert_eq!(
        write(&mut w),
        [(at("a_Part1.pdf"), 3), (at("a_Part2.pdf"), 1)]
    );
    // Told how many; closing the message leaves nothing open.
    assert!(matches!(&w.form8[..], [(_, FormWhat::D29(_))]));
    w.form8_button("ok");
    assert!(w.form8.is_empty());
    // Again: the parts are there.
    w.run("org.split", &Fixed);
    w.form8_button("ok");
    assert_eq!(write(&mut w).len(), 0);
    assert!(matches!(&w.form8[..], [(_, FormWhat::D29(_))]));
    w.form8_button("ok");
    // Two files into another folder.
    let to = dir.join("parts");
    std::fs::create_dir_all(&to).expect("folder");
    w.run("org.split", &Fixed);
    set(&mut w, "pages", Val::Text("2".into()));
    w.form8_button("output");
    w.form8_button("browse");
    w.file_picked("split38folder", &to, &[]);
    w.form8_button("ok");
    w.form8_button("more");
    assert!(matches!(
        w.form8.last(),
        Some((_, FormWhat::D36(Dlg36::SplitFiles)))
    ));
    w.file_picked("split38", &b, &[]);
    w.file_picked("split38", Path::new("no such file.pdf"), &[]);
    set(&mut w, "list38", Val::Pick(3));
    w.form8_button("remove");
    w.form8_button("ok");
    w.form8_button("ok");
    let names: Vec<_> = write(&mut w).into_iter().map(|f| f.0).collect();
    let want = ["a_Part1.pdf", "a_Part2.pdf", "b_Part1.pdf"].map(|n| to.join(n));
    assert_eq!(names, want);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn parts_by_size_are_as_long_as_they_may_be() {
    let doc = open(&pdf(23));
    let size = |n: usize| {
        let pages: Vec<usize> = (0..n).collect();
        let part = doc.extract_pages(&pages, doc.file_style());
        part.expect("part").len()
    };
    let parts = by_size(&doc, size(7) + 20);
    assert_eq!(parts.concat(), (0..23).collect::<Vec<_>>());
    assert!((6..=7).contains(&parts[0].len()), "{parts:?}");
    assert!(parts.len() <= 4, "{parts:?}");
    // Smaller than any page: one page each.
    assert_eq!(by_size(&doc, 10).len(), 23);
    assert_eq!(by_size(&doc, usize::MAX).len(), 1);
}

#[test]
fn files_are_combined_without_an_open_document() {
    let mut w = window(1);
    w.r.close_tab_now(0);
    w.run("nothing", &Fixed);
    for id in [
        "conv.create",
        "conv.clipboard",
        "conv.portfolio",
        "conv.combine",
        "conv.blank",
        "conv.templateMenu",
        "prot.batchEncrypt",
        "share.tracker",
    ] {
        assert!(w.r.enabled(id), "{id}");
    }
    assert!(!w.r.enabled("org.split"));
    // The box of commands finds those only.
    w.tools.search = "split".into();
    assert_eq!(w.matches().len(), 0);
    w.tools.search = "combine".into();
    assert!(!w.matches().is_empty());
    w.tools.search.clear();
    w.run("conv.combine", &Fixed);
    assert!(w.combine9_shown());
    w.file_picked("combine9", Path::new("one.pdf"), &pdf(1));
    w.file_picked("combine9", Path::new("two.pdf"), &pdf(2));
    w.run("comb9.combine", &Fixed);
    let made = w.take_requests().into_iter().find_map(|r| match r {
        ReaderRequest::OpenDocument { bytes, .. } => Some(open(&bytes).page_count()),
        _ => None,
    });
    assert_eq!(made, Some(3));
}
