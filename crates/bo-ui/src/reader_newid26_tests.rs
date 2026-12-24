//! Round 26: a new self-signed ID, the buttons of the ID list, a list that cannot be saved.
use super::super::{signer, PathBuf};
use super::*;
use crate::reader_tests::{Fixed, Rec};
use crate::Input;

const PASSWORD: &str = "test-only-26";

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bo-newid26-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    d
}

fn window(list: &Path) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.set_ids_file(list.to_path_buf());
    w
}

fn texts(w: &mut ReaderWindow) -> String {
    let mut rec = Rec::default();
    w.paint(&mut rec);
    rec.texts.join("\n")
}

fn fill(w: &mut ReaderWindow, name: &str, password: &str, again: &str) {
    let f = &mut w.ids25.dlg.last_mut().expect("dialog").0;
    f.set("name", Val::Text(name.into()));
    f.set("password", Val::Text(password.into()));
    f.set("again", Val::Text(again.into()));
}

#[test]
fn a_new_id_is_saved_by_the_user_and_joins_the_list() {
    let dir = folder("create");
    let list = dir.join("ids.txt");
    let mut w = window(&list);
    w.open_new_id26();
    assert!(texts(&mut w).contains("will not trust"), "the notice shows");
    // What is wrong is told, and the passwords are gone each time.
    for (name, a, b, said) in [
        ("", PASSWORD, PASSWORD, "Enter a name"),
        ("Test Person", "short", "short", "at least 8"),
        ("Test Person", PASSWORD, "test-only-27", "not the same"),
    ] {
        fill(&mut w, name, a, b);
        w.new_id_ok26();
        assert!(texts(&mut w).contains(said), "{said}");
        let f = &w.ids25.dlg.last().expect("dialog").0;
        assert!(f.text("password").is_empty() && f.text("again").is_empty());
        assert_eq!(w.take_requests(), Vec::new());
    }
    fill(&mut w, "Test Person", PASSWORD, PASSWORD);
    w.new_id_ok26();
    let mut reqs = w.take_requests();
    let Some(ReaderRequest::SaveThen {
        purpose,
        name,
        bytes,
    }) = reqs.pop()
    else {
        panic!("save");
    };
    assert_eq!(name, "Test-Person.p12");
    // Cancelling the save leaves the dialog and adds nothing.
    assert!(w.ids25.store.ids.is_empty() && !w.ids25.dlg.is_empty());
    let file = dir.join(&name);
    std::fs::write(&file, &bytes).expect("host");
    assert!(w.file_picked25(&purpose, &file, &[]));
    assert!(w.ids25.dlg.is_empty());
    let id = w.ids25.store.ids[0].clone();
    assert_eq!(id.source, Source::File(file));
    assert!(signer(&id, PASSWORD).is_ok() && signer(&id, "test-only-27").is_err());
    assert!(w.ids25.store.trusted.is_empty(), "not trusted by itself");
    let text = std::fs::read_to_string(&list).expect("list");
    assert!(!text.contains(PASSWORD));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unreadable_list_is_kept_and_the_user_is_told() {
    let dir = folder("unreadable");
    let list = dir.join("ids.txt");
    std::fs::write(&list, b"id\tfile\t\xff\n").expect("old");
    let mut w = window(&list);
    w.change25(|s| s.other.push("x".into()));
    assert_eq!(std::fs::read(&list).expect("kept"), b"id\tfile\t\xff\n");
    assert!(w.ids25.unsaved.is_some());
    assert!(w.ids25.store.other.is_empty(), "the change is undone");
    let _ = std::fs::remove_dir_all(&dir);
}
