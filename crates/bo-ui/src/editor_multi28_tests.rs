//! Tests of round 28: several files at once, portfolios, the index dialog, the Action Wizard.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::Val;
use crate::editor_multi28::Dlg28;
use crate::editor_tests::{window, Fixed, Rec};
use crate::reader_tests::pdf;
use crate::{EditorWindow, Input, ReaderRequest};
use std::path::PathBuf;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("bo-multi28-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("folder");
    dir
}

fn top(w: &EditorWindow) -> Option<Dlg28> {
    match w.form8.last() {
        Some((_, FormWhat::D28(d))) => Some(*d),
        _ => None,
    }
}

fn set(w: &mut EditorWindow, id: &'static str, v: Val) {
    w.form8.last_mut().expect("dialog").0.set(id, v);
}

/// Tick until `done`, at most half a minute.
fn wait(w: &mut EditorWindow, done: impl Fn(&mut EditorWindow) -> bool) {
    for _ in 0..3000 {
        w.handle(Input::Tick, &Fixed);
        if done(w) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("nothing came of it");
}

fn result_of(w: &EditorWindow, row: usize) -> String {
    let f = &w.form8.last().expect("dialog").0;
    let cols = &f.looks["list28"].rows[row].cols;
    cols.last().expect("column").1.clone()
}

#[test]
fn the_file_page_offers_what_was_grey() {
    let mut w = window(1);
    w.run("file.backstage", &Fixed);
    for (page, cmd) in [
        ("bs.optimizer", "multi28.optimize"),
        ("bs.index", "index28.open"),
        ("bs.actionWizard", "act28.create"),
    ] {
        w.backstage_command(page);
        w.paint(&mut Rec::default());
        assert!(w.bs.hits.iter().any(|h| h.1 == cmd), "{cmd}");
    }
    w.backstage_command("f27.sub2");
    w.paint(&mut Rec::default());
    let runs = w.bs.hits.iter().filter(|h| h.1.starts_with("act28.run."));
    assert_eq!(runs.count(), 5);
    w.backstage_command("bs.create");
    w.paint(&mut Rec::default());
    w.backstage_command("f27.sub8");
    w.paint(&mut Rec::default());
    assert!(w.bs.hits.iter().any(|h| h.1 == "folio28.files"));
}

#[test]
fn several_files_are_optimized_and_none_that_should_stay() {
    let dir = folder("opt");
    let long = bo_pdfread::PdfDocument::open(pdf(40), bo_pdfread::standard_fonts())
        .and_then(|mut d| d.save())
        .expect("pdf");
    for name in ["a.pdf", "b.pdf"] {
        std::fs::write(dir.join(name), &long).expect("file");
    }
    std::fs::write(dir.join("bad.pdf"), b"no").expect("file");
    let mut w = window(1);
    w.r.set_path(dir.join("b.pdf"));
    w.backstage_command("multi28.optimize");
    w.form8_button("add28");
    assert!(matches!(
        w.take_requests().pop(),
        Some(ReaderRequest::PickFile { purpose, .. }) if purpose == "multi28.pathlist"
    ));
    for name in ["a.pdf", "b.pdf", "bad.pdf", "a.pdf"] {
        w.file_picked("multi28", &dir.join(name), &[]);
    }
    assert_eq!(w.multi28.files.len(), 3, "each once");
    w.paint(&mut Rec::default());
    // A name Windows cannot have is refused.
    w.form8_button("out28");
    set(&mut w, "names", Val::Pick(1));
    set(&mut w, "after", Val::Text("/x".into()));
    w.form8_button("ok");
    assert!(top(&w).is_none(), "a message");
    w.form8.pop();
    set(&mut w, "after", Val::Text("-small".into()));
    w.form8_button("ok");
    assert_eq!(top(&w), Some(Dlg28::Optimize));
    // Beside the originals under other names, then over them.
    for over in [false, true] {
        w.multi28.out.after = if over { "" } else { "-small" }.into();
        w.form8_button("ok");
        // The last result can come before the job has ended, and OK does nothing until then.
        wait(&mut w, |w| {
            w.multi28.job.is_none() && (0..3).all(|k| !result_of(w, k).is_empty())
        });
        assert!(result_of(&w, 0).contains("smaller"), "{}", result_of(&w, 0));
        assert!(!result_of(&w, 2).contains("smaller"));
        w.handle(Input::Tick, &Fixed);
    }
    assert!(result_of(&w, 1).contains("open here"));
    let size = |n: &str| std::fs::metadata(dir.join(n)).map_or(0, |m| m.len());
    assert!(size("a-small.pdf") > 0 && size("a.pdf") < long.len() as u64);
    assert_eq!(size("b.pdf"), long.len() as u64, "open files stay");
    assert_eq!(size("bad.pdf"), 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_portfolio_from_files_can_be_changed_and_undone() {
    let dir = folder("folio");
    std::fs::write(dir.join("note.txt"), b"hello").expect("file");
    std::fs::write(dir.join("a.pdf"), pdf(1)).expect("file");
    let mut w = window(1);
    w.backstage_command("folio28.files");
    for name in ["note.txt", "a.pdf"] {
        w.file_picked("multi28", &dir.join(name), &[]);
    }
    w.form8_button("ok");
    let mut made = None;
    for _ in 0..3000 {
        w.handle(Input::Tick, &Fixed);
        for r in w.take_requests() {
            if let ReaderRequest::OpenDocument { bytes, .. } = r {
                made = Some(bytes);
            }
        }
        if made.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(w.form8.is_empty());
    let d = bo_pdfread::PdfDocument::open(made.expect("made"), bo_pdfread::standard_fonts());
    let mut w = EditorWindow::new("en-US");
    w.handle(
        Input::Resize {
            width: 1500.0,
            height: 1000.0,
        },
        &Fixed,
    );
    w.open(d.expect("opens"), "Portfolio.pdf", None);
    let names = |w: &EditorWindow| -> Vec<String> {
        let p = w.five.portfolio.as_ref().expect("portfolio");
        p.files.iter().map(|f| f.name.clone()).collect()
    };
    assert_eq!(names(&w), ["a.pdf", "note.txt"]);
    let mut p = Rec::default();
    w.paint(&mut p);
    for t in ["Home", "Compressed Size"] {
        assert!(p.texts.iter().any(|x| x == t), "{t}");
    }
    // The File page in front of the list gets the clicks, a Find box the keys.
    w.five.portfolio.as_mut().expect("portfolio").selected = Some(0);
    w.bs.open = true;
    assert!(!w.portfolio_input(&Input::Key(crate::Key::Delete, crate::Mods::default())));
    w.bs.open = false;
    w.r.focus_search21();
    assert!(w.r.typing_target16().is_some());
    assert!(!w.portfolio_input(&Input::Key(crate::Key::Delete, crate::Mods::default())));
    w.handle(
        Input::Key(crate::Key::Escape, crate::Mods::default()),
        &Fixed,
    );
    w.file_picked("folio28", &dir.join("note.txt"), &[]);
    assert_eq!(names(&w), ["a.pdf", "note (2).txt", "note.txt"]);
    w.five.portfolio.as_mut().expect("portfolio").selected = Some(0);
    w.portfolio_edit28(false);
    assert_eq!(names(&w), ["note (2).txt", "note.txt"]);
    w.undo(true);
    w.undo(true);
    assert_eq!(names(&w), ["a.pdf", "note.txt"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_index_is_built_from_the_dialog_and_searched() {
    let dir = folder("index");
    std::fs::create_dir_all(dir.join("in/skip")).expect("folder");
    std::fs::write(dir.join("in/a.pdf"), pdf(3)).expect("file");
    std::fs::write(dir.join("in/skip/b.pdf"), pdf(1)).expect("file");
    let mut w = window(1);
    w.backstage_command("index28.open");
    assert_eq!(top(&w), Some(Dlg28::Index));
    w.file_picked("addIn28", &dir.join("in"), &[]);
    w.file_picked("addEx28", &dir, &[]);
    w.file_picked("addEx28", &dir.join("in/skip"), &[]);
    w.paint(&mut Rec::default());
    // Build asks for the file's name first, then goes on.
    w.form8_button("build28");
    let asked = w.take_requests();
    assert!(
        matches!(asked.last(), Some(ReaderRequest::SaveThen { purpose, .. }) if purpose == "index28.saved")
    );
    let file = dir.join("t.bpix");
    w.file_picked("index28.saved", &file, &[]);
    wait(&mut w, |w| !w.index28.busy());
    let made = crate::pdf_index28::Index28::load(&file).expect("index");
    assert_eq!((made.files.len(), made.without.len()), (1, 1));
    w.form8_button("cancel");
    assert!(w.form8.is_empty());
    // Advanced Search reads the pages the index names.
    w.run("search.advanced", &Fixed);
    w.file_picked("searchIndex28", &file, &[]);
    for (q, hits) in [("2 hello", 1), ("world", 3), ("nothing", 0)] {
        w.r.search_for28(q);
        wait(&mut w, |w| !w.r.search9_busy());
        let n: usize = w.r.search9_results().iter().map(|d| d.count).sum();
        assert_eq!(n, hits, "{q}");
    }
    // A folder chosen in the pane is searched too.
    w.file_picked("searchFolder", &dir.join("in/a.pdf"), &[]);
    w.r.search_for28("world");
    wait(&mut w, |w| !w.r.search9_busy());
    assert_eq!(w.r.search9_results().len(), 1);
    assert_eq!(w.r.search9_results()[0].name, "a.pdf");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_action_keeps_settings_and_runs_on_the_open_document() {
    let mut w = window(2);
    w.backstage_command("act28.create");
    // The tools are listed by group; Add Watermark with its settings.
    let line = |w: &EditorWindow, name: &str| {
        let f = &w.form8.last().expect("dialog").0;
        f.ctls
            .iter()
            .find_map(|c| match c {
                crate::editor_form8::Ctl::ListBox {
                    id: "tools28",
                    items,
                    ..
                } => items.iter().position(|i| i == name),
                _ => None,
            })
            .expect("tool")
            + 1
    };
    let k = line(&w, "Add Watermark");
    set(&mut w, "tools28", Val::Pick(k));
    w.form8_button("addTool28");
    set(&mut w, "ask28", Val::Pick(0));
    w.action_after_input28();
    w.paint(&mut Rec::default());
    w.form8_button("settings28");
    assert!(matches!(w.form8.last(), Some((_, FormWhat::Watermark))));
    set(&mut w, "text", Val::Text("SECRET".into()));
    w.form8_button("ok");
    assert_eq!(top(&w), Some(Dlg28::Action));
    assert!(
        !w.view().expect("view").doc().modified(),
        "only its settings"
    );
    w.form8_button("note28");
    set(&mut w, "text", Val::Text("Look at it".into()));
    w.form8_button("ok");
    w.form8_button("ok");
    set(&mut w, "text", Val::Text("Mine".into()));
    w.form8_button("ok");
    assert!(w.form8.is_empty());
    assert_eq!(w.r.actions28.last().map(String::as_str), Some("Mine"));
    // Run it.
    w.backstage_command("act28.run.5");
    assert!(w.run29_width().is_some());
    w.run29_command("run29.go");
    for _ in 0..5 {
        w.handle(Input::Tick, &Fixed);
    }
    let mut p = Rec::default();
    w.paint(&mut p);
    assert!(p.texts.iter().any(|t| t == "Finished"), "{:?}", p.texts);
    assert!(w.view().expect("view").doc().modified());
    let marks = w.with_doc(|d| d.remove_page_marks(&["Watermark"]));
    assert_eq!(marks.expect("marks"), 2);
    w.undo(true);
    w.run29_command("run29.close");
    // A step that asks waits for the user.
    w.undo(true);
    w.backstage_command("act28.run.0");
    w.run29_command("run29.go");
    for _ in 0..5 {
        w.handle(Input::Tick, &Fixed);
    }
    assert!(matches!(w.form8.last(), Some((_, FormWhat::HeaderFooter))));
}
