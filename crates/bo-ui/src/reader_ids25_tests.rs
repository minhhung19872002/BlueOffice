//! Round 25: digital IDs, trusted certificates, signing and validation, with self-made keys.
use super::{Target, Wording, SIG_CHANGED, SIG_VALID};
use crate::editor_form8::Val;
use crate::pdf_ids25::hex;
use crate::reader_tests::{pdf, Fixed, Rec};
use crate::reader_window::{Panel, ReaderRequest, ReaderWindow};
use crate::{Input, Key, Mods};
use bo_pdfread::PdfDocument;
use bo_sign::testing::{to_pkcs12, TestPki};
use bo_sign::Signer as _;
use std::path::PathBuf;

pub(super) const PASSWORD: &str = "s3cret-Pä55";

/// A folder of its own, removed at the end.
pub(super) struct Folder(PathBuf);

impl Folder {
    pub(super) fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("bo-ids25-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&p).expect("folder");
        Self(p)
    }

    pub(super) fn path(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn reader(bytes: Vec<u8>, folder: &Folder) -> ReaderWindow {
    let mut w = ReaderWindow::new("en-US");
    w.handle(Input::Scale(1.25), &Fixed);
    let (width, height) = (1500.0, 1100.0);
    w.handle(Input::Resize { width, height }, &Fixed);
    w.set_ids_file(folder.0.join("pdf-identities.txt"));
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("pdf");
    w.open(doc, "one.pdf", None);
    w
}

pub(super) fn texts(w: &mut ReaderWindow) -> Vec<String> {
    let mut rec = Rec::default();
    w.paint(&mut rec);
    rec.texts
}

fn click(w: &mut ReaderWindow, x: f32, y: f32) {
    let (count, shift) = (1, false);
    w.handle(Input::Move { x, y }, &Fixed);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
}

/// Click button `id` of the front dialog where it is painted.
pub(super) fn button(w: &mut ReaderWindow, id: &str) {
    texts(w);
    let f = w.form25().expect("a dialog");
    let i = f.index_of(id, 0).expect("control");
    let r = f.rect_of(i).unwrap_or_else(|| panic!("{id} is grey"));
    click(w, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
}

pub(super) fn title(w: &mut ReaderWindow) -> String {
    w.form25().map(|f| f.title.clone()).unwrap_or_default()
}

pub(super) fn enter(w: &mut ReaderWindow) {
    w.handle(Input::Key(Key::Enter, Mods::default()), &Fixed);
}

pub(super) fn add_file_id(w: &mut ReaderWindow, folder: &Folder, p12: &[u8]) {
    let file = folder.0.join("me.p12");
    std::fs::write(&file, p12).expect("write");
    button(w, "add");
    button(w, "ok");
    let Some(ReaderRequest::PickFile { purpose, .. }) = w.take_requests().pop() else {
        panic!("asks for the file");
    };
    assert_eq!(purpose, "ids25.file");
    assert!(w.file_picked25(&purpose, &file, p12));
    w.handle(Input::Text(PASSWORD.into()), &Fixed);
    enter(w);
}

#[test]
fn a_digital_id_is_a_reference_and_its_password_shows_as_dots() {
    let folder = Folder::new("ids");
    let mut w = reader(pdf(1), &folder);
    let pki = TestPki::new(&mut rand::thread_rng());
    let p12 = to_pkcs12(&pki.signer, PASSWORD);
    let file = folder.0.join("me.p12");
    std::fs::write(&file, &p12).expect("write");
    w.run_command("sign.ids", &Fixed);
    assert_eq!(title(&mut w), "Digital IDs");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("No digital ID yet")));
    // Wrong password: said in the dialog, the box is empty again.
    w.file_picked25("ids25.file", &file, &p12);
    w.handle(Input::Text("wrong".into()), &Fixed);
    let shown = texts(&mut w);
    assert!(shown.iter().any(|t| t == "•••••"), "{shown:?}");
    assert!(!shown.iter().any(|t| t.contains("wrong")));
    enter(&mut w);
    let shown = texts(&mut w);
    assert!(shown.iter().any(|t| t.starts_with("The password is wrong")));
    assert_eq!(w.form25().expect("open").text("password"), "");
    w.handle(Input::Text(PASSWORD.into()), &Fixed);
    enter(&mut w);
    // Back on the list with the ID.
    assert_eq!(title(&mut w), "Digital IDs");
    assert_eq!(w.store25().ids.len(), 1);
    assert_eq!(w.store25().ids[0].cert, pki.signer.certificate_der());
    let saved = std::fs::read_to_string(folder.0.join("pdf-identities.txt")).expect("saved");
    assert!(saved.contains("me.p12") && !saved.contains(PASSWORD));
    let key = bo_sign::testing::key_pkcs8_der(&pki.signer);
    // Every 16-byte run past the public modulus and exponent (RFC 8017 A.1.2): d, p, q, …
    let cert = hex(pki.signer.certificate_der());
    for part in key[320..].chunks_exact(16) {
        let part = hex(part);
        assert!(!cert.contains(&part) && !saved.to_lowercase().contains(&part));
    }
    assert!(!w.preferences().contains(PASSWORD));
    // The dialog keeps every click from the page under it.
    let before = w.view().expect("view").current_page();
    click(&mut w, 700.0, 1090.0);
    w.handle(Input::Wheel(400.0), &Fixed);
    assert_eq!(w.view().expect("view").current_page(), before);
    // Certificate Details shows the fingerprint; Export gives the public certificate only.
    button(&mut w, "details");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("SHA-256 fingerprint")));
    enter(&mut w);
    button(&mut w, "export");
    let Some(ReaderRequest::SaveBytes { bytes, .. }) = w.take_requests().pop() else {
        panic!("export");
    };
    assert_eq!(bytes, pki.signer.certificate_der());
    // Remove asks; the file stays.
    button(&mut w, "remove");
    enter(&mut w);
    assert_eq!(w.store25().ids.len(), 1, "Enter does not remove");
    button(&mut w, "remove");
    button(&mut w, "yes");
    assert!(w.store25().ids.is_empty() && file.is_file());
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    assert!(!w.dialog_open25());
}

#[test]
fn place_sign_and_validate_with_the_own_trusted_list() {
    let folder = Folder::new("sign");
    let mut w = reader(pdf(2), &folder);
    let pki = TestPki::new(&mut rand::thread_rng());
    let p12 = to_pkcs12(&pki.signer, PASSWORD);
    // The ribbon menu: four rows, Sign Document grey without a signature field.
    w.set_ribbon_tab(4, &Fixed);
    let r = w.control_rect("prot.sign").expect("button");
    click(&mut w, r[0] + 10.0, r[1] + 10.0);
    let shown = texts(&mut w);
    for row in [
        "Place Signature…",
        "Sign Document...",
        "Digital IDs",
        "Trusted Certificates",
    ] {
        assert!(shown.iter().any(|t| t == row), "{row}: {shown:?}");
    }
    assert!(w.dim25("sign.doc"));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    // Drag a box, then the dialog.
    w.run_command("sign.place", &Fixed);
    assert!(w.placing25());
    let a = w
        .view()
        .and_then(|v| v.doc_rect_to_window(0, [100.0, 200.0, 280.0, 260.0]))
        .expect("page");
    let (x, y) = (a[0], a[1]);
    let (count, shift) = (1, false);
    w.handle(Input::Press { x, y, count, shift }, &Fixed);
    let (x, y) = (a[0] + a[2], a[1] + a[3]);
    w.handle(Input::Drag { x, y }, &Fixed);
    w.handle(Input::Release { x, y }, &Fixed);
    assert_eq!(title(&mut w), "Sign Document");
    // No ID yet: Sign says so; Add ID brings one and comes back to the dialog.
    button(&mut w, "ok");
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("No digital ID yet")));
    let f = w.form25().expect("sign");
    f.set("reason", Val::Pick(6));
    f.set("other", Val::Text("Approved".into()));
    add_file_id(&mut w, &folder, &p12);
    assert_eq!(title(&mut w), "Sign Document");
    assert_eq!(w.form25().expect("sign").text("other"), "Approved");
    w.handle(Input::Text("no".into()), &Fixed);
    enter(&mut w);
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("The password is wrong")));
    w.handle(Input::Text(PASSWORD.into()), &Fixed);
    enter(&mut w);
    assert!(!w.dialog_open25(), "{:?}", texts(&mut w));
    let req = w.take_requests();
    let [ReaderRequest::SaveOpenParts { name, parts }] = req.as_slice() else {
        panic!("{} requests", req.len());
    };
    let bytes = parts.clone().into_vec().expect("reads");
    assert_eq!(name, "one-signed.pdf");
    assert!(!w.view().expect("view").doc().modified());
    // The signed copy: intact, but the signer is unknown: amber.
    let mut w = reader(bytes.clone(), &folder);
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    let rows = w.signature_rows25();
    assert_eq!((rows.len(), rows[0].color), (1, SIG_CHANGED));
    assert!(rows[0].lines.iter().any(|l| l.contains("not on your list")));
    // Validate is there for a signed document; a selected signature is its document's own.
    assert_eq!(w.tabs5_enabled("prot.validate"), Some(true));
    assert_eq!(w.tabs5_enabled("form.export"), Some(true));
    w.tabs5.sig_selected = Some((0, [0.0; 4], "Signature1".into()));
    w.tabs5.sig_tab = w.tabs[w.active].key_base;
    assert!(w.selected_signature().is_some());
    w.tabs5.sig_tab += 1;
    assert!(w.selected_signature().is_none());
    // The panel lists it; clicking it shows the status and offers to trust the signer.
    w.run_command("sign.panel", &Fixed);
    assert_eq!(w.panel_open(), Some(Panel::Extra));
    assert!(texts(&mut w).iter().any(|t| t == "Digital Signatures"));
    let r = w.panel_rect;
    click(&mut w, r[0] + 60.0, r[1] + 65.0);
    assert_eq!(title(&mut w), "Signature Validation Status");
    button(&mut w, "trust");
    let shown = texts(&mut w);
    for what in ["Subject", "Issuer", "Valid from", "Valid to", "SHA-256"] {
        assert!(
            shown.iter().any(|t| t.starts_with(what)),
            "{what}: {shown:?}"
        );
    }
    enter(&mut w);
    assert!(w.store25().trusted.is_empty(), "Enter trusts nothing");
    button(&mut w, "trust");
    button(&mut w, "trust");
    assert_eq!(w.store25().trusted.len(), 1);
    assert_eq!(w.signature_rows25()[0].color, SIG_VALID);
    enter(&mut w);
    // Edit: switched off, the signer is unknown again.
    w.run_command("sign.trusted", &Fixed);
    button(&mut w, "edit");
    button(&mut w, "on");
    button(&mut w, "ok");
    assert!(!w.store25().trusted[0].signatures);
    assert_eq!(w.signature_rows25()[0].color, SIG_CHANGED);
    // Its root on the list vouches for the signer too.
    button(&mut w, "remove");
    button(&mut w, "yes");
    button(&mut w, "add");
    let req = w.take_requests().pop();
    let Some(ReaderRequest::PickFile { purpose, .. }) = req else {
        panic!("{req:?}");
    };
    let root = bo_sign::cert_to_pem(pki.root.certificate_der());
    w.file_picked25(&purpose, std::path::Path::new("root.pem"), root.as_bytes());
    assert!(w.store25().trusted.is_empty(), "asked first");
    button(&mut w, "trust");
    let rows = w.signature_rows25();
    assert_eq!(rows[0].color, SIG_VALID, "{:?}", rows[0].lines);
}

#[test]
fn signs_empty_fields_and_files_with_cross_reference_streams() {
    let folder = Folder::new("field");
    let pki = TestPki::new(&mut rand::thread_rng());
    let mut doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
    doc.add_field(&bo_pdfread::NewField {
        kind: bo_pdfread::NewFieldKind::Signature,
        page: 0,
        rect: [100.0, 300.0, 300.0, 360.0],
        name: "Approval".into(),
        tooltip: String::new(),
        options: Vec::new(),
        required: false,
        read_only: false,
    })
    .expect("field");
    let bytes = doc
        .save_full(bo_pdfread::SaveOptions {
            object_streams: true,
            ..bo_pdfread::SaveOptions::default()
        })
        .expect("save");
    assert!(!bo_sign::pdf::can_sign(&bytes.as_slice()), "object streams");
    let mut w = reader(bytes, &folder);
    assert!(!w.dim25("sign.doc"));
    // The panel is opened from View Setting and offers the empty field.
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    assert!(w.extra_panel.is_none(), "no icon for an unsigned file");
    w.run_command("sign.panel", &Fixed);
    w.handle(Input::Move { x: 1.0, y: 1.0 }, &Fixed);
    assert!(w.control_rect("nav.signatures").is_some());
    let rows = w.extra_panel.clone().expect("panel").rows;
    assert_eq!(rows[0].1, "Approval");
    w.run_command("sign.doc", &Fixed);
    assert_eq!(title(&mut w), "Sign Document");
    let target = Target::Field("Approval".into(), 0, [100.0, 300.0, 300.0, 360.0]);
    w.sign25(&pki.signer, &target, &Wording::default(), None)
        .expect("signs");
    let Some(ReaderRequest::SaveOpenParts { parts, .. }) = w.take_requests().pop() else {
        panic!("signed copy");
    };
    let bytes = parts.into_vec().expect("reads");
    let mut w = reader(bytes, &folder);
    assert_eq!(w.signature_rows25().len(), 1);
    assert!(w.dim25("sign.doc"), "the field is signed");
    assert!(w.dim25("sign.certifyInvisible"), "too late to certify");
    // Certification of an unsigned file, nothing shown on the page.
    let mut w = reader(pdf(1), &folder);
    let words = Wording {
        certify: Some(1),
        ..Wording::default()
    };
    w.sign25(&pki.signer, &Target::Invisible, &words, None)
        .expect("certifies");
    let Some(ReaderRequest::SaveOpenParts { parts, .. }) = w.take_requests().pop() else {
        panic!("certified copy");
    };
    let bytes = parts.into_vec().expect("reads");
    let mut w = reader(bytes, &folder);
    let rows = w.signature_rows25();
    assert!(rows[0].lines.iter().any(|l| l.contains("certification")));
}

#[test]
fn a_protected_file_asks_for_its_password() {
    let folder = Folder::new("pw");
    let mut w = reader(pdf(1), &folder);
    w.password_needed25(std::path::Path::new("D:/x/locked.pdf"));
    w.handle(Input::Text("abc".into()), &Fixed);
    let shown = texts(&mut w);
    assert!(shown.iter().any(|t| t == "•••") && !shown.iter().any(|t| t == "abc"));
    enter(&mut w);
    let req = w.take_requests().pop();
    assert!(
        matches!(&req, Some(ReaderRequest::OpenWithPassword { password, .. }) if password == "abc")
    );
}

#[test]
fn an_earlier_state_is_offered_and_asks_for_a_name() {
    let folder = Folder::new("earlier");
    let mut w = reader(pdf(1), &folder);
    let path = std::path::Path::new("D:/x/torn.pdf");
    w.offer_earlier(path, "abc");
    assert!(texts(&mut w).iter().any(|t| t.contains("torn.pdf")));
    enter(&mut w);
    let req = w.take_requests().pop();
    assert!(
        matches!(&req, Some(ReaderRequest::OpenEarlier { path: p, password }) if p == path && password == "abc")
    );
    // Saved over the file only when the user says so.
    let save = |w: &mut ReaderWindow| w.ask_name36(vec![ReaderRequest::Save]);
    assert_eq!(save(&mut w), [ReaderRequest::Save]);
    w.view_mut().expect("view").doc_mut().set_recovered(true);
    assert_eq!(save(&mut w), [ReaderRequest::SaveAs]);
    w.set_path("D:/x/new.pdf".into());
    assert_eq!(save(&mut w), [ReaderRequest::Save]);
    w.not_saved("the disk is full");
    assert!(texts(&mut w).iter().any(|t| t.contains("the disk is full")));
    enter(&mut w);
    assert_eq!(w.take_requests(), [ReaderRequest::SaveAs]);
    // What a signed file keeps is said once, and closing waits until it was read.
    let title = w.strings.get("pdfKept37.title").to_owned();
    w.kept_deleted(path);
    assert!(w.unsaved_told36() && texts(&mut w).contains(&title));
    enter(&mut w);
    w.kept_deleted(path);
    assert!(!w.unsaved_told36() && !texts(&mut w).contains(&title));
}

/// Self-made keys only: the list of digital IDs is a file of the test.
#[test]
fn a_file_is_protected_for_certificates_and_opened_with_an_id() {
    use bo_sign::create::{self_signed, NewId};
    let id = |name: &str| {
        let new = NewId {
            name: name.into(),
            years: 1,
            ..NewId::default()
        };
        self_signed(&new).expect("made")
    };
    let folder = Folder::new("cert36");
    let mut w = reader(pdf(2), &folder);
    let me = id("Me Myself");
    w.run_command("sign.ids", &Fixed);
    add_file_id(&mut w, &folder, &to_pkcs12(&me, PASSWORD));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    w.open_certify36();
    assert_eq!(title(&mut w), "Certificate Protection");
    assert!(texts(&mut w).iter().any(|t| t == "Me Myself"));
    // Somebody else, who may only read and print.
    let other = id("Some Other");
    assert!(w.file_picked25(
        "cert36.file",
        &folder.0.join("o.cer"),
        other.certificate_der()
    ));
    assert!(texts(&mut w).iter().any(|t| t == "Some Other"));
    for tick in ["copy", "modify", "annot"] {
        button(&mut w, tick);
    }
    button(&mut w, "ok");
    assert!(w.form25().is_none());
    assert_eq!(
        w.take_requests().pop(),
        Some(ReaderRequest::Command("prot.certApply".into()))
    );
    let r = w.take_ready36().expect("ready");
    assert_eq!(r.envelopes.len(), 2, "one for each set of permissions");
    let d = w.view_mut().expect("view").doc_mut();
    d.set_certificate_protection(&r.seed, &r.envelopes, r.cipher, r.metadata)
        .expect("protects");
    let file = folder.0.join("locked.pdf");
    std::fs::write(&file, d.save().expect("saves")).expect("written");
    // Opened again: the ID is found, its password asked for.
    let open = |w: &mut ReaderWindow| {
        w.password_needed25(&file);
        assert_eq!(title(w), "Open Protected File");
        w.handle(Input::Text("wrong".into()), &Fixed);
        enter(w);
        assert!(texts(w)
            .iter()
            .any(|t| t.starts_with("The password is wrong")));
        w.handle(Input::Text(PASSWORD.into()), &Fixed);
        enter(w);
        let Some(ReaderRequest::OpenWithPassword { password, .. }) = w.take_requests().pop() else {
            panic!("opens");
        };
        let bytes = std::fs::read(&file).expect("read");
        PdfDocument::open_with_password(bytes, bo_pdfread::standard_fonts(), &password)
            .expect("opens")
    };
    let d = open(&mut w);
    assert!(d.page_count() == 2 && !d.owner_needed());
    let theirs = Folder::new("cert36-other");
    let mut w = reader(pdf(1), &theirs);
    // Without an ID it says so.
    w.password_needed25(&file);
    assert!(texts(&mut w)
        .iter()
        .any(|t| t.starts_with("None of your digital IDs")));
    enter(&mut w);
    w.run_command("sign.ids", &Fixed);
    add_file_id(&mut w, &theirs, &to_pkcs12(&other, PASSWORD));
    w.handle(Input::Key(Key::Escape, Mods::default()), &Fixed);
    let r = open(&mut w).rights();
    assert!(r.print && !(r.copy || r.modify || r.fill || r.assemble));
}
