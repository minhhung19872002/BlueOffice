//! Round 32: the Sign Document dialog, with self-made keys and files of a test folder only.
use super::super::tests::{add_file_id, button, enter, reader, texts, title, Folder, PASSWORD};
use super::super::{Target, Wording, SIG_CHANGED, SIG_INVALID};
use super::{Range, BUILT_IN, REASONS};
use crate::editor_form8::{Ctl, Val};
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;
use bo_sign::testing::{to_pkcs12, TestPki};

const BOX: [f32; 4] = [100.0, 200.0, 280.0, 260.0];

fn open(bytes: &[u8]) -> PdfDocument {
    PdfDocument::open(bytes.to_vec(), bo_pdfread::standard_fonts()).expect("pdf")
}

fn signed_copy(w: &mut ReaderWindow) -> Vec<u8> {
    match w.take_requests().pop() {
        Some(ReaderRequest::SaveOpenParts { parts, .. }) => parts.into_vec().expect("reads"),
        r => panic!("{r:?}"),
    }
}

/// The Sign Document dialog over page 1 with an ID of the test's own.
fn dialog(w: &mut ReaderWindow, folder: &Folder) {
    let pki = TestPki::new(&mut rand::thread_rng());
    w.open_sign25(Target::Box(0, BOX), false);
    add_file_id(w, folder, &to_pkcs12(&pki.signer, PASSWORD));
    assert_eq!(title(w), "Sign Document");
}

fn set(w: &mut ReaderWindow, id: &'static str, v: Val) {
    w.form25().expect("dialog").set(id, v);
}

/// A 2 × 1 picture: red, blue.
fn picture() -> Vec<u8> {
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, 2, 1);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let mut w = e.write_header().expect("header");
    w.write_image_data(&[255, 0, 0, 0, 0, 255]).expect("pixels");
    drop(w);
    out
}

#[test]
fn the_pages_of_a_range() {
    let r = |text: Option<&str>, subset| Range {
        text: text.map(str::to_owned),
        subset,
    };
    assert_eq!(r(None, 0).pages(3), [0, 1, 2]);
    assert_eq!(r(None, 1).pages(5), [0, 2, 4]);
    assert_eq!(r(Some("2-4,1"), 2).pages(9), [1, 3]);
    assert_eq!(r(Some("7"), 0).pages(3), Vec::<usize>::new());
}

#[test]
fn a_locked_signature_on_several_pages_and_no_edit_after_it() {
    let folder = Folder::new("lock32");
    let mut w = reader(pdf(3), &folder);
    let pki = TestPki::new(&mut rand::thread_rng());
    let words = Wording {
        lock: true,
        range: Some(Range {
            text: None,
            subset: 0,
        }),
        ..Wording::default()
    };
    let target = Target::Box(0, BOX);
    w.sign25(&pki.signer, &target, &words, None).expect("signs");
    let bytes = signed_copy(&mut w);
    let sigs = bo_sign::pdf::verify_pdf(&bytes).expect("reads");
    assert!(sigs.len() == 1 && sigs[0].covers_whole_file);
    // Every page shows it.
    let mut doc = open(&bytes);
    for page in 0..3 {
        let opts = bo_pdfread::RenderOptions::default;
        let shown = doc.render(page, opts()).expect("page").list.commands.len();
        let plain = open(&pdf(3)).render(page, opts()).expect("page");
        assert!(shown > plain.list.commands.len(), "page {page}");
    }
    assert!(doc.sealed() && !doc.modified());
    assert!(doc.annotations().is_empty(), "no comments");
    // An edit is taken back and told.
    let mut w = reader(bytes.clone(), &folder);
    // Its commands are grey, those that change nothing stay (round 33).
    for id in [
        "tool.highlight",
        "tool.note",
        "form.reset",
        "prot.timestamp",
    ] {
        assert!(!w.enabled(id), "{id}");
    }
    for id in [
        "comment.searchHighlight",
        "comment.summarize",
        "fill.manage",
        "tool.select",
    ] {
        assert!(w.enabled(id), "{id}");
    }
    assert!(w.dim25("sign.place") && w.dim25("sign.certifyInvisible"));
    let lines = w.signature_rows25().pop().expect("signature").lines;
    assert!(lines
        .iter()
        .any(|l| l.starts_with("No changes are allowed")));
    let before = w.view().expect("view").doc().annotations().len();
    assert!(w.view_mut().expect("view").find("hello", false, false) > 0);
    w.run_command("tool.highlight", &Fixed);
    texts(&mut w);
    let doc = w.view_mut().expect("view").doc_mut();
    assert_eq!(doc.annotations().len(), before);
    assert!(!doc.modified() && !doc.can_undo());
    assert!(doc.save().expect("saves") == bytes, "the same file");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("This document was locked")));
    enter(&mut w);
    assert!(!w.dialog_open25(), "told once");
    // A signature without the lock leaves the document open to changes.
    let mut w = reader(pdf(1), &folder);
    w.sign25(&pki.signer, &target, &Wording::default(), None)
        .expect("signs");
    assert!(!open(&signed_copy(&mut w)).sealed());
}

#[test]
fn the_dialog_signs_what_it_shows() {
    let folder = Folder::new("dialog32");
    let mut w = reader(pdf(3), &folder);
    dialog(&mut w, &folder);
    // Info: the certificate of the chosen ID.
    button(&mut w, "info");
    assert_eq!(title(&mut w), "Certificate Details");
    enter(&mut w);
    let f = w.form25().expect("dialog");
    assert_eq!((f.pick("reason"), f.text("pages").as_str()), (0, "1"));
    // The preview is the appearance of the page.
    let shown = |w: &mut ReaderWindow| {
        texts(w);
        let p = w.ids25.sign32.preview.clone().expect("preview").1;
        assert_eq!(p.error, "");
        p.paths.len()
    };
    let all = shown(&mut w);
    set(&mut w, "reason", Val::Pick(3));
    assert_eq!(shown(&mut w), all + 1, "one more line");
    set(&mut w, "look", Val::Pick(2));
    assert_eq!(shown(&mut w), 1, "the name only");
    // A reason of one's own, all pages, locked.
    set(&mut w, "look", Val::Pick(1));
    set(&mut w, "reason", Val::Pick(REASONS + 1));
    set(&mut w, "other", Val::Text("Đã kiểm tra".into()));
    set(&mut w, "location", Val::Text("Huế".into()));
    set(&mut w, "range", Val::Pick(1));
    set(&mut w, "pages", Val::Text("9".into()));
    let password = || Val::Text(PASSWORD.into());
    set(&mut w, "password", password());
    button(&mut w, "ok");
    assert!(texts(&mut w).iter().any(|t| t.starts_with("No page")));
    set(&mut w, "pages", Val::Text("2-3".into()));
    set(&mut w, "password", password());
    button(&mut w, "lock");
    button(&mut w, "ok");
    assert!(!w.dialog_open25(), "{:?}", texts(&mut w));
    let bytes = signed_copy(&mut w);
    let doc = open(&bytes);
    assert!(doc.sealed());
    let at = |b: &[u8]| bytes.windows(b.len()).any(|x| x == b);
    let hex = |s: &str| {
        s.encode_utf16()
            .fold("FEFF".to_owned(), |a, u| format!("{a}{u:04X}"))
    };
    assert!(at(hex("Đã kiểm tra").as_bytes()) && at(hex("Huế").as_bytes()));
    // The next signature starts with the same words, not with the password.
    w.open_sign25(Target::Box(0, BOX), false);
    let f = w.form25().expect("dialog");
    assert_eq!(f.text("other"), "Đã kiểm tra");
    assert_eq!((f.pick("look"), f.text("password").as_str()), (1, ""));
    assert_eq!(f.pick("lock"), 0, "locking is asked for each time");
}

#[test]
fn typing_the_password_again_takes_the_message_away() {
    let folder = Folder::new("again32");
    let mut w = reader(pdf(1), &folder);
    dialog(&mut w, &folder);
    let told = |w: &mut ReaderWindow| texts(w).iter().any(|t| t.contains("password is wrong"));
    w.handle(Input::Text("wrong".into()), &Fixed);
    assert_eq!(w.form25().expect("dialog").text("password"), "wrong");
    button(&mut w, "ok");
    assert!(told(&mut w));
    w.handle(Input::Text("x".into()), &Fixed);
    assert_eq!(w.form25().expect("dialog").text("password"), "x");
    assert!(!told(&mut w));
}

#[test]
fn the_preview_stays_while_the_reasons_are_open() {
    let folder = Folder::new("list32");
    let mut w = reader(pdf(1), &folder);
    dialog(&mut w, &folder);
    for (list, shown) in [("reason", true), ("subset", true), ("look", false)] {
        let f = w.form25().expect("dialog");
        let at = |c: &Ctl| matches!(c, Ctl::Combo { id, .. } if *id == list);
        f.list = f.ctls.iter().position(at);
        assert!(f.list.is_some(), "{list}");
        w.ids25.sign32.preview = None;
        texts(&mut w);
        assert_eq!(w.ids25.sign32.preview.is_some(), shown, "{list}");
    }
}

#[test]
fn appearances_of_the_users_own_are_kept_without_secrets() {
    let folder = Folder::new("look32");
    let mut w = reader(pdf(1), &folder);
    dialog(&mut w, &folder);
    set(&mut w, "password", Val::Text(PASSWORD.into()));
    set(&mut w, "location", Val::Text("Huế".into()));
    let file = folder.path().join("sign.png");
    std::fs::write(&file, picture()).expect("write");
    button(&mut w, "create");
    assert_eq!(title(&mut w), "Signature Appearance");
    button(&mut w, "ok");
    assert!(texts(&mut w).iter().any(|t| t.starts_with("Type a name")));
    w.handle(Input::Text("Stamp".into()), &Fixed);
    button(&mut w, "browse");
    let Some(ReaderRequest::PickFile { purpose, .. }) = w.take_requests().pop() else {
        panic!("asks for the picture");
    };
    assert!(w.file_picked25(&purpose, &file, &[]));
    assert_eq!(w.form25().expect("look").pick("graphic"), 2);
    // The picture's pixels are in the preview.
    let mut rec = Rec::default();
    w.paint(&mut rec);
    let (.., px) = w
        .ids25
        .sign32
        .preview
        .clone()
        .and_then(|p| p.1.picture)
        .expect("picture");
    assert_eq!(px, [255, 0, 0, 0, 0, 255]);
    button(&mut w, "location");
    button(&mut w, "ok");
    assert_eq!(title(&mut w), "Sign Document");
    let f = w.form25().expect("sign");
    assert_eq!(f.pick("look"), BUILT_IN);
    assert_eq!(f.text("location"), "Huế");
    assert_eq!(f.text("password"), "", "typed again");
    let text = std::fs::read_to_string(folder.path().join("pdf-identities.txt")).expect("file");
    assert!(text.contains("look\tStamp\tpicture\t") && !text.contains(PASSWORD));
    // Another window has it; a second one of the same name is refused.
    let mut w2 = reader(pdf(1), &folder);
    w2.open_sign25(Target::Box(0, BOX), false);
    assert_eq!(w2.store25().looks.len(), 1);
    button(&mut w, "create");
    w.handle(Input::Text("Stamp".into()), &Fixed);
    button(&mut w, "ok");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("There is already")));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    // Delete goes back to the standard one.
    button(&mut w, "change");
    assert_eq!(w.form25().expect("look").text("title"), "Stamp");
    button(&mut w, "delete");
    assert_eq!(w.form25().expect("sign").pick("look"), 0);
    assert_eq!(w.store25().looks.len(), 0);
}

#[test]
fn several_files_are_signed_into_a_folder_and_none_is_replaced() {
    let folder = Folder::new("many32");
    let dir = folder.path().to_path_buf();
    let mut w = reader(pdf(1), &folder);
    dialog(&mut w, &folder);
    set(&mut w, "range", Val::Pick(0));
    set(&mut w, "password", Val::Text("wrong".into()));
    let (a, b, c) = (dir.join("a.pdf"), dir.join("b.pdf"), dir.join("c.pdf"));
    std::fs::write(&a, pdf(1)).expect("write");
    std::fs::write(&b, pdf(3)).expect("write");
    std::fs::write(&c, b"no pdf").expect("write");
    std::fs::write(dir.join("a-signed.pdf"), b"older").expect("write");
    let add = |w: &mut ReaderWindow| {
        button(w, "many");
        button(w, "addFiles");
        let Some(ReaderRequest::PickFile { purpose, .. }) = w.take_requests().pop() else {
            panic!("asks for files");
        };
        let base = purpose.trim_end_matches(".pathlist");
        for p in [&a, &b, &b, &c] {
            assert!(w.file_picked25(base, p, &[]));
        }
    };
    add(&mut w);
    button(&mut w, "ok");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("Choose a folder")));
    assert!(w.file_picked25("ids25.signfolder", &dir, &[]));
    button(&mut w, "ok");
    // The password is wrong: back to its dialog, nothing written.
    assert_eq!(title(&mut w), "Sign Document");
    assert!(texts(&mut w).iter().any(|t| t.starts_with("The password")));
    set(&mut w, "password", Val::Text(PASSWORD.into()));
    add(&mut w);
    assert!(w.file_picked25("ids25.signfolder", &dir, &[]));
    button(&mut w, "ok");
    let shown = texts(&mut w);
    assert!(
        shown.iter().any(|t| t == "Signed: 2 of 3 files."),
        "{shown:?}"
    );
    assert!(shown.iter().any(|t| t.starts_with("✗ c.pdf")), "{shown:?}");
    enter(&mut w);
    assert!(!w.dialog_open25());
    assert_eq!(
        std::fs::read(dir.join("a-signed.pdf")).expect("old"),
        b"older"
    );
    assert_eq!(std::fs::read(&a).expect("a"), pdf(1), "the file itself");
    for name in ["a-signed (2).pdf", "b-signed.pdf"] {
        let bytes = std::fs::read(dir.join(name)).expect(name);
        let sigs = bo_sign::pdf::verify_pdf(&bytes).expect("reads");
        assert!(sigs.len() == 1 && sigs[0].covers_whole_file, "{name}");
    }
    assert!(!dir.join("c-signed.pdf").exists());
}

#[test]
fn dates_are_in_local_time() {
    use super::super::date_line_in;
    assert_eq!(date_line_in(0, 0), "1970.01.01 00:00:00 Z");
    assert_eq!(date_line_in(0, 420), "1970.01.01 07:00:00 +07:00");
    assert_eq!(date_line_in(86_400, -210), "1970.01.01 20:30:00 -03:30");
}

#[test]
fn the_preview_stays_under_a_second_dialog() {
    let folder = Folder::new("under33");
    let mut w = reader(pdf(1), &folder);
    dialog(&mut w, &folder);
    set(&mut w, "location", Val::Text("Huế".into()));
    texts(&mut w);
    let paths = |w: &ReaderWindow| {
        w.ids25
            .sign32
            .preview
            .clone()
            .map_or(0, |p| p.1.paths.len())
    };
    let with = paths(&w);
    set(&mut w, "location", Val::Text(String::new()));
    texts(&mut w);
    assert!(paths(&w) < with, "the standard style writes the place");
    button(&mut w, "create");
    texts(&mut w);
    let s = &w.ids25.sign32;
    assert!(
        s.preview.is_some() && s.under33.is_some(),
        "one in each dialog"
    );
}

/// A file on a disk that counts what is read of it.
struct Counted(Vec<u8>, std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl bo_pdfread::Source for Counted {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, at: u64, buf: &mut [u8]) -> std::io::Result<()> {
        let at = usize::try_from(at).expect("fits");
        buf.copy_from_slice(&self.0[at..at + buf.len()]);
        self.1
            .fetch_max(buf.len(), std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }
}

#[test]
fn a_large_file_is_signed_and_checked_in_pieces() {
    use std::sync::atomic::Ordering;
    let folder = Folder::new("pieces");
    // Eleven megabytes of something the page does not use.
    let big = "7".repeat(11 << 20);
    let file = crate::editor_round7_tests::build(&[
        "<< /Type /Catalog /Pages 2 0 R /Kept 4 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] >>".to_owned(),
        format!("<< /Length {} >>\nstream\n{big}\nendstream", big.len()),
    ]);
    let open = |bytes: Vec<u8>| {
        let most = std::sync::Arc::default();
        let source = Counted(bytes, std::sync::Arc::clone(&most));
        let doc = PdfDocument::open_source(Box::new(source), bo_pdfread::standard_fonts(), "");
        let mut w = reader(pdf(1), &folder);
        w.open(doc.expect("opens"), "big.pdf", None);
        (w, most)
    };
    let (mut w, most) = open(file.clone());
    let pki = TestPki::new(&mut rand::thread_rng());
    w.sign25(&pki.signer, &Target::Invisible, &Wording::default(), None)
        .expect("signs");
    let signed = signed_copy(&mut w);
    assert!(signed.starts_with(&file));
    assert!(most.load(Ordering::Relaxed) <= 2 << 20, "{most:?}");
    let (mut w, most) = open(signed.clone());
    let rows = w.signature_rows25();
    assert_eq!((rows.len(), rows[0].color), (1, SIG_CHANGED));
    assert!(most.load(Ordering::Relaxed) <= 2 << 20, "{most:?}");
    // One digit of the large stream changed: noticed.
    let mut wrong = signed;
    let at = wrong.len() / 2;
    wrong[at] = b'8';
    let (mut w, _) = open(wrong);
    assert_eq!(w.signature_rows25()[0].color, SIG_INVALID);
}
