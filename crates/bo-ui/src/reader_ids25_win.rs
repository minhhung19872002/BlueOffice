//! Round 25 (a child of `reader_window`), one implementation for BlueReader and BlueEditor:
//! Protect › Sign & Certify — Place Signature (drag a box, then the Sign Document dialog),
//! Sign Document (an empty signature field), Certify, Digital IDs and Trusted Certificates —
//! and the Digital Signatures panel, whose signatures are checked against the user's own list
//! of trusted certificates (`pdf_ids25`). Passwords are masked, used once and wiped.
use super::{inside, ExtraPanel, Panel, ReaderRequest, ReaderWindow};
use crate::editor_form8::{
    button, check, combo, edit, icon_button, label, rlabel, text_w, Ctl, Form, FormOut, On, Val,
};
use crate::pdf_ids25::{signer, token_certificates, wipe, DigitalId, IdStore, Source, Trusted};
use crate::{Input, Key, Painter};
use bo_pdfread::PdfDocument;
use bo_render::{PathSeg, Rgba};
use bo_sign::trust::{certificate_info, common_name, CertificateInfo};
use std::path::{Path, PathBuf};

#[path = "reader_newid26_win.rs"]
mod newid26;
#[path = "reader_sigs31_win.rs"]
mod sigs31;

/// Green, amber and red status marks of the signatures.
pub(crate) const SIG_VALID: Rgba = Rgba(0x2E, 0x7D, 0x32, 255);
pub(crate) const SIG_CHANGED: Rgba = Rgba(0xD9, 0x8E, 0x04, 255);
pub(crate) const SIG_INVALID: Rgba = Rgba(0xC6, 0x28, 0x28, 255);
const SIG_EMPTY: Rgba = Rgba(0x9A, 0x9A, 0x9A, 255);

/// Rows a list shows at once: Digital IDs, Trusted Certificates.
const ID_ROWS: usize = 10;
const TRUST_ROWS: usize = 16;

/// Where a signature goes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Target {
    /// A new signature shown in a box (page points).
    Box(usize, [f32; 4]),
    /// An empty signature field of the document.
    Field(String, usize, [f32; 4]),
    /// Nothing shown on a page.
    Invisible,
}

/// What a signature says besides its certificate.
#[derive(Debug, Clone, Default)]
pub(crate) struct Wording {
    pub reason: String,
    pub location: String,
    /// Picture drawn instead of the name (PNG or JPEG).
    pub picture: Option<Vec<u8>>,
    /// Certification: what may still change (1–3).
    pub certify: Option<u8>,
}

/// The dialogs, the last one in front.
#[derive(Clone)]
pub(super) enum Dlg {
    Ids,
    Trusted,
    AddId,
    /// Password of a picked PKCS#12 file.
    FilePassword(PathBuf, Vec<u8>),
    /// Certificates found on tokens.
    Token(Vec<DigitalId>),
    /// Certificates asked about, the first one shown.
    ConfirmTrust(Vec<Vec<u8>>),
    EditTrust(usize),
    Details,
    RemoveId(usize),
    RemoveTrust(usize),
    Sign(Target, bool),
    /// A new self-signed ID (round 26).
    NewId,
    /// The document's signatures.
    Status,
    /// Quick Access › More Commands (round 27).
    Quick27,
    /// Rename on its ribbon page (round 28).
    Rename28,
    /// A custom entry of Properties (round 28).
    Custom28,
    /// Fill & Sign › Manage Signatures (round 31).
    Sigs31,
}

/// One checked signature.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SigRow {
    pub color: Rgba,
    pub title: String,
    pub detail: String,
    /// Lines of the status dialog.
    pub lines: Vec<String>,
    /// The signer's certificate (empty when the signature cannot be read).
    pub cert: Vec<u8>,
}

type RowKey = (usize, usize, usize, u32);
type EmptyField = (String, usize, [f32; 4]);

/// State of the module.
#[derive(Default)]
pub(crate) struct Ids25 {
    /// The user's file.
    file: Option<PathBuf>,
    store: IdStore,
    pub(super) dlg: Vec<(Form, Dlg)>,
    caret: bool,
    /// First row shown and chosen row of the list dialogs.
    first: usize,
    /// The next box dragged on a page is for a signature (`true`: certification).
    placing: Option<bool>,
    drag: Option<(usize, [f32; 2], [f32; 2])>,
    /// Checked signatures of a document state and trusted list.
    /// Results per document: two tab groups show two documents at a time.
    rows: Vec<(RowKey, Vec<SigRow>)>,
    empty: Vec<(RowKey, Vec<EmptyField>)>,
    generation: u32,
    /// Why the last change of the lists was not saved, until it is told.
    unsaved: Option<String>,
    /// Certificate of the ID being saved to a new file (round 26).
    created: Option<Vec<u8>>,
}

/// Keep the result for a document in place of its older one, eight documents at most.
fn keep<T: Clone>(list: &mut Vec<(RowKey, T)>, key: RowKey, value: &T) {
    list.retain(|(k, _)| k.0 != key.0);
    if list.len() >= 8 {
        list.remove(0);
    }
    list.push((key, value.clone()));
}

/// `YYYY.MM.DD hh:mm:ss Z` of Unix seconds, as the reference writes dates.
fn date_line(secs: u64) -> String {
    let iso = bo_sign::iso_utc(secs);
    format!(
        "{} {} Z",
        iso.get(..10).unwrap_or("").replace('-', "."),
        iso.get(11..19).unwrap_or("")
    )
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `s` cut to `w` pixels at 125 % in the dialogs' font.
fn cut(s: &str, w: f32) -> String {
    if text_w(s, 14.0) <= w {
        return s.to_owned();
    }
    let mut out = String::new();
    for c in s.chars() {
        out.push(c);
        if text_w(&out, 14.0) > w - 14.0 {
            break;
        }
    }
    out.push('…');
    out
}

/// `s` in lines of at most `w` pixels, broken at spaces (long words anywhere).
fn wrap(s: &str, w: f32) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_inclusive([' ', ':', ',']) {
        if !line.is_empty() && text_w(&format!("{line}{word}"), 14.0) > w {
            out.push(std::mem::take(&mut line).trim_end().to_owned());
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

fn normal(a: [f32; 2], b: [f32; 2]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[0].max(b[0]),
        a[1].max(b[1]),
    ]
}

fn cert_name(der: &[u8]) -> String {
    bo_sign::trust::certificate_subject(der).map_or_else(|| "?".to_owned(), |s| common_name(&s))
}

fn tsa_client(url: &str) -> bo_sign::http::HttpTimestampClient {
    bo_sign::http::HttpTimestampClient::new(
        url.to_owned(),
        Box::new(bo_sign::http::UreqTransport::new(
            std::time::Duration::from_secs(20),
        )),
    )
}

impl ReaderWindow {
    // ---- The user's lists ----------------------------------------------------------------------

    /// Keep the lists in this file (one per user, both apps).
    pub fn set_ids_file(&mut self, file: PathBuf) {
        self.ids25.file = Some(file);
        self.reload25();
    }

    /// Read the lists again: the other app may have changed them. What is known stays when the
    /// file cannot be read.
    fn reload25(&mut self) {
        let Some(f) = &self.ids25.file else { return };
        match IdStore::load(f) {
            Ok(new) if new != self.ids25.store => {
                self.ids25.store = new;
                self.ids25.generation = self.ids25.generation.wrapping_add(1);
            }
            Ok(_) => {}
            Err(e) => self.status = e,
        }
    }

    /// Change the lists and save them; a change that cannot be saved is undone and told.
    fn change25(&mut self, f: impl FnOnce(&mut IdStore)) {
        self.reload25();
        let before = self.ids25.store.clone();
        f(&mut self.ids25.store);
        self.ids25.generation = self.ids25.generation.wrapping_add(1);
        if let Some(file) = &self.ids25.file {
            if let Err(e) = self.ids25.store.save(file) {
                self.ids25.store = before;
                self.ids25.unsaved = Some(e);
            }
        }
    }

    // ---- State the rest of the window asks for ---------------------------------------------------

    /// One of the dialogs is open.
    pub(crate) fn dialog_open25(&self) -> bool {
        !self.ids25.dlg.is_empty()
    }

    /// A signature box is about to be drawn.
    pub(crate) fn placing25(&self) -> bool {
        self.ids25.placing.is_some()
    }

    /// This input belongs to the dialogs or to the signature box.
    pub(crate) fn wants25(&self, input: &Input) -> bool {
        if matches!(
            input,
            Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick
        ) {
            return false;
        }
        if self.dialog_open25() {
            return true;
        }
        if !self.placing25() || self.menu.is_some() || !self.showing_doc() || self.behind24() {
            return false;
        }
        match *input {
            Input::Press { x, y, .. } => inside(self.doc_rect, x, y),
            Input::Drag { .. } | Input::Release { .. } => self.ids25.drag.is_some(),
            Input::Key(Key::Escape, _) => true,
            _ => false,
        }
    }

    /// The active document has a signature (it can no longer be certified).
    fn signed25(&self) -> bool {
        self.view()
            .is_some_and(|v| v.doc().bytes().windows(10).any(|w| w == b"/ByteRange"))
    }

    /// Rows of the Sign & Certify menu that cannot be used now.
    pub(crate) fn dim25(&mut self, cmd: &str) -> bool {
        match cmd {
            "sign.place" => !self.showing_doc(),
            "sign.doc" => self.empty_fields25().is_empty(),
            "sign.certifyVisible" | "sign.certifyInvisible" => {
                !self.showing_doc() || self.signed25()
            }
            _ => false,
        }
    }

    fn row_key25(&self) -> Option<RowKey> {
        let t = self.tabs.get(self.active)?;
        let doc = t.view.doc();
        let b = doc.bytes();
        Some((
            t.key_base,
            b.as_ptr() as usize,
            b.len(),
            self.ids25
                .generation
                .wrapping_mul(65_537)
                .wrapping_add(doc.edit_count()),
        ))
    }

    /// Signature fields nobody has signed yet.
    fn empty_fields25(&mut self) -> Vec<EmptyField> {
        let Some(key) = self.row_key25() else {
            return Vec::new();
        };
        if let Some((_, v)) = self.ids25.empty.iter().find(|(k, _)| *k == key) {
            return v.clone();
        }
        let v: Vec<EmptyField> = self.view().map_or_else(Vec::new, |v| {
            v.doc()
                .unsigned_fields()
                .into_iter()
                .map(|f| (f.name, f.page, f.rect))
                .collect()
        });
        keep(&mut self.ids25.empty, key, &v);
        v
    }

    // ---- Commands ------------------------------------------------------------------------------

    /// Commands of this module: `true` when handled.
    pub(crate) fn command25(&mut self, cmd: &str) -> bool {
        match cmd {
            "sign.place" | "sign.certifyVisible" => {
                if self.showing_doc() && !self.dim25(cmd) {
                    self.ids25.placing = Some(cmd == "sign.certifyVisible");
                    self.ids25.drag = None;
                    self.status = self.t("pdfSign.drag");
                }
            }
            "sign.certifyInvisible" => {
                if !self.dim25(cmd) {
                    self.open_sign25(Target::Invisible, true);
                }
            }
            "sign.doc" => {
                // The selected field, else the first empty one.
                let list = self.empty_fields25();
                let selected = self.selected_signature().map(|s| s.2.clone());
                let f = list
                    .iter()
                    .find(|f| Some(&f.0) == selected.as_ref())
                    .or_else(|| list.first())
                    .cloned();
                if let Some((name, page, rect)) = f {
                    self.open_sign25(Target::Field(name, page, rect), false);
                }
            }
            "sign.ids" => self.open_ids25(),
            "sign.trusted" => self.open_trusted25(),
            "sign.panel" => self.toggle_panel(Panel::Extra),
            "prot.validate" => self.open_status25(0),
            _ => {
                if let Some(i) = cmd
                    .strip_prefix("sig.detail.")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    self.open_status25(i);
                } else if let Some(i) = cmd
                    .strip_prefix("sig.empty.")
                    .and_then(|s| s.parse::<usize>().ok())
                {
                    if let Some((name, page, rect)) = self.empty_fields25().get(i).cloned() {
                        self.open_sign25(Target::Field(name, page, rect), false);
                    }
                } else {
                    return false;
                }
            }
        }
        true
    }

    // ---- Dialogs -------------------------------------------------------------------------------

    pub(super) fn push25(&mut self, f: Form, d: Dlg) {
        self.ids25.caret = true;
        self.ids25.dlg.push((f, d));
    }

    /// Close the front dialog, wiping what was typed as a password.
    pub(super) fn pop25(&mut self) -> Option<Dlg> {
        let (mut f, d) = self.ids25.dlg.pop()?;
        f.wipe_secrets();
        Some(d)
    }

    /// Lines about a certificate: name, issuer, validity, key usage, serial and fingerprint.
    fn info_lines25(&self, i: &CertificateInfo, full: bool) -> Vec<String> {
        let t = |k: &str| self.t(k);
        let usage = if i.usages.is_empty() {
            t("pdfIds25.anyUse")
        } else {
            let v: Vec<String> = i
                .usages
                .iter()
                .map(|u| t(&format!("pdfIds25.use.{u}")))
                .collect();
            v.join(", ")
        };
        let mut v = if full {
            vec![
                format!("{}: {}", t("pdfIds25.subject"), i.subject),
                format!("{}: {}", t("pdfIds25.issuer"), i.issuer),
            ]
        } else {
            vec![
                format!("{}: {}", t("pdfIds25.name"), common_name(&i.subject)),
                format!("{}: {}", t("pdfIds25.issuer"), common_name(&i.issuer)),
            ]
        };
        v.push(format!(
            "{}: {}",
            t("pdfIds25.validFrom"),
            date_line(i.not_before)
        ));
        v.push(format!(
            "{}: {}",
            t("pdfIds25.validTo"),
            date_line(i.not_after)
        ));
        v.push(format!("{}: {usage}", t("pdfIds25.usage")));
        if full {
            v.push(format!("{}: {}", t("pdfIds25.serial"), i.serial));
            v.push(format!("{}: {}", t("pdfIds25.sha256"), i.fingerprint));
        }
        v
    }

    /// The details pane under a list.
    fn pane25(&self, c: &mut Vec<Ctl>, r: [f32; 4], cert: Option<&[u8]>) {
        c.push(Ctl::Frame { r });
        let Some(i) = cert.and_then(certificate_info) else {
            return;
        };
        let mut y = r[1] + 26.0;
        for l in self.info_lines25(&i, false) {
            c.push(label(r[0] + 12.0, y, cut(&l, r[2] - 24.0)));
            y += 26.0;
        }
    }

    fn keep_row25(&mut self, sel: usize, n: usize, shown: usize) -> usize {
        let sel = sel.min(n.saturating_sub(1));
        let first = &mut self.ids25.first;
        *first = (*first).min(n.saturating_sub(shown));
        if sel < *first {
            *first = sel;
        } else if sel >= *first + shown {
            *first = sel + 1 - shown;
        }
        sel
    }

    fn open_ids25(&mut self) {
        self.reload25();
        self.ids25.first = 0;
        let f = self.ids_form25(0);
        self.push25(f, Dlg::Ids);
    }

    fn ids_form25(&mut self, sel: usize) -> Form {
        let n = self.ids25.store.ids.len();
        let sel = self.keep_row25(sel, n, ID_ROWS);
        let first = self.ids25.first;
        let t = |k: &str| self.t(k);
        let some = if n > 0 { On::Always } else { On::Never };
        let rows: Vec<Vec<String>> = self
            .ids25
            .store
            .ids
            .iter()
            .skip(first)
            .take(ID_ROWS)
            .map(|d| {
                let i = certificate_info(&d.cert);
                let info =
                    |f: &dyn Fn(&CertificateInfo) -> String| i.as_ref().map(f).unwrap_or_default();
                vec![
                    cut(&info(&|i| common_name(&i.subject)), 212.0),
                    cut(&info(&|i| common_name(&i.issuer)), 212.0),
                    match &d.source {
                        Source::File(_) => t("pdfIds25.inFile"),
                        Source::Token { label, .. } => {
                            cut(&format!("{} {label}", t("pdfIds25.onToken")), 212.0)
                        }
                    },
                    info(&|i| date_line(i.not_after)),
                ]
            })
            .collect();
        let mut c = vec![
            icon_button(
                "add",
                "addId26",
                [16.0, 45.0, 179.0, 37.0],
                t("pdfIds25.addId"),
                On::Always,
            ),
            icon_button(
                "details",
                "idCard25",
                [202.0, 45.0, 179.0, 37.0],
                t("pdfIds25.certDetails"),
                some,
            ),
            icon_button(
                "export",
                "export",
                [388.0, 45.0, 179.0, 37.0],
                t("pdfIds25.export"),
                some,
            ),
            icon_button(
                "refresh",
                "refresh26",
                [574.0, 45.0, 179.0, 37.0],
                t("pdfIds25.refresh"),
                On::Always,
            ),
            icon_button(
                "remove",
                "removeId26",
                [760.0, 45.0, 179.0, 37.0],
                t("pdfIds25.removeId"),
                some,
            ),
            Ctl::Table {
                r: [16.0, 89.0, 923.0, 276.0],
                cols: vec![
                    (t("pdfIds25.name"), 230.0),
                    (t("pdfIds25.issuer"), 230.0),
                    (t("pdfIds25.storage"), 230.0),
                    (t("pdfIds25.expires"), 230.0),
                ],
                rows,
            },
        ];
        let id = self.ids25.store.ids.get(sel);
        self.pane25(
            &mut c,
            [16.0, 372.0, 923.0, 240.0],
            id.map(|d| d.cert.as_slice()),
        );
        match id.map(|d| &d.source) {
            Some(Source::File(p)) => c.push(label(
                28.0,
                528.0,
                cut(&format!("{}: {}", t("pdfIds25.file"), p.display()), 890.0),
            )),
            Some(Source::Token { module, .. }) => c.push(label(
                28.0,
                528.0,
                cut(
                    &format!("{}: {}", t("pdfIds25.driver"), module.display()),
                    890.0,
                ),
            )),
            None => c.push(label(28.0, 398.0, t("pdfIds25.noIds"))),
        }
        let mut f = Form::new(t("pdfIds25.ids"), (955.0, 628.0), c);
        f.default = "details";
        f.icons = self.icon_fn26();
        if n > 0 {
            f.set("row", Val::Pick(sel - first));
        }
        f
    }

    fn open_trusted25(&mut self) {
        self.reload25();
        self.ids25.first = 0;
        let f = self.trusted_form25(0);
        self.push25(f, Dlg::Trusted);
    }

    fn trusted_form25(&mut self, sel: usize) -> Form {
        let n = self.ids25.store.trusted.len();
        let sel = self.keep_row25(sel, n, TRUST_ROWS);
        let first = self.ids25.first;
        let t = |k: &str| self.t(k);
        let some = if n > 0 { On::Always } else { On::Never };
        let rows: Vec<Vec<String>> = self
            .ids25
            .store
            .trusted
            .iter()
            .skip(first)
            .take(TRUST_ROWS)
            .map(|d| {
                let i = certificate_info(&d.cert);
                let info =
                    |f: &dyn Fn(&CertificateInfo) -> String| i.as_ref().map(f).unwrap_or_default();
                vec![
                    cut(&info(&|i| common_name(&i.subject)), 170.0),
                    cut(&info(&|i| common_name(&i.issuer)), 170.0),
                    t(if d.signatures {
                        "pdfIds25.forSignatures"
                    } else {
                        "pdfIds25.forNothing"
                    }),
                    info(&|i| date_line(i.not_after)),
                ]
            })
            .collect();
        let mut c = vec![
            button("edit", [16.0, 45.0, 145.0, 30.0], t("pdfIds25.edit"), some),
            button(
                "add",
                [172.0, 45.0, 145.0, 30.0],
                t("pdfIds25.add"),
                On::Always,
            ),
            button(
                "details",
                [328.0, 45.0, 144.0, 30.0],
                t("pdfIds25.view"),
                some,
            ),
            button(
                "export",
                [483.0, 45.0, 145.0, 30.0],
                t("pdfIds25.exportDots"),
                some,
            ),
            button(
                "remove",
                [639.0, 45.0, 145.0, 30.0],
                t("pdfIds25.delete"),
                some,
            ),
            Ctl::Table {
                r: [16.0, 81.0, 768.0, 430.0],
                cols: vec![
                    (t("pdfIds25.name"), 186.0),
                    (t("pdfIds25.issuedBy"), 186.0),
                    (t("pdfIds25.trust"), 186.0),
                    (t("pdfIds25.expired"), 208.0),
                ],
                rows,
            },
        ];
        let cert = self.ids25.store.trusted.get(sel).map(|d| d.cert.as_slice());
        self.pane25(&mut c, [16.0, 518.0, 768.0, 240.0], cert);
        if n == 0 {
            c.push(label(28.0, 544.0, t("pdfIds25.noTrusted")));
        }
        c.push(button(
            "cancel",
            [691.0, 772.0, 93.0, 30.0],
            t("pdfIds25.close"),
            On::Always,
        ));
        let mut f = Form::new(t("pdfIds25.trusted"), (800.0, 818.0), c);
        f.default = "details";
        if n > 0 {
            f.set("row", Val::Pick(sel - first));
        }
        f
    }

    /// Put the front list dialog together again with `sel` chosen.
    fn relist25(&mut self, sel: usize) {
        let new = match self.ids25.dlg.last() {
            Some((_, Dlg::Ids)) => self.ids_form25(sel),
            Some((_, Dlg::Trusted)) => self.trusted_form25(sel),
            Some((_, Dlg::Sign(target, certify))) => {
                // An ID was added from the Sign Document dialog: choose it.
                let (target, certify) = (target.clone(), *certify);
                let mut f = self.sign_form25(&target, certify);
                f.set("id", Val::Pick(sel));
                if let Some((old, _)) = self.ids25.dlg.last_mut() {
                    for k in ["reason", "location", "tsa", "picture"] {
                        f.set(k, Val::Text(old.text(k)));
                    }
                    f.set("allow", Val::Pick(old.pick("allow")));
                    old.wipe_secrets();
                }
                f
            }
            _ => return,
        };
        if let Some((f, _)) = self.ids25.dlg.last_mut() {
            *f = new;
        }
    }

    /// The row chosen in the front list.
    fn chosen25(&self) -> usize {
        self.ids25
            .dlg
            .last()
            .map_or(0, |(f, _)| self.ids25.first + f.pick("row"))
    }

    /// A small dialog of text lines, with buttons at the bottom right (id, text, width).
    fn lines_form25(
        title: String,
        lines: &[String],
        extra: Vec<Ctl>,
        buttons: &[(&'static str, String)],
    ) -> Form {
        let w = 640.0;
        let mut c = Vec::new();
        let mut y = 58.0;
        for l in lines {
            for part in wrap(l, w - 48.0) {
                c.push(label(24.0, y, part));
                y += 22.0;
            }
            y += 4.0;
        }
        // The extra controls were placed from 0.
        for mut e in extra {
            if let Ctl::Check { y: cy, .. } = &mut e {
                *cy += y;
            }
            c.push(e);
            y += 30.0;
        }
        y += 6.0;
        let mut x = w - 24.0;
        for (id, text) in buttons.iter().rev() {
            let bw = (text_w(text, 14.0) + 30.0).max(91.0);
            x -= bw;
            c.push(button(id, [x, y, bw, 28.0], text.clone(), On::Always));
            x -= 9.0;
        }
        Form::new(title, (w, y + 46.0), c)
    }

    fn details25(&mut self, cert: &[u8]) {
        let Some(i) = certificate_info(cert) else {
            return;
        };
        let lines = self.info_lines25(&i, true);
        let mut f = Self::lines_form25(
            self.t("pdfIds25.certDetails"),
            &lines,
            Vec::new(),
            &[("cancel", self.t("pdfReader.ok"))],
        );
        f.default = "cancel";
        self.push25(f, Dlg::Details);
    }

    fn ask_trust25(&mut self, certs: Vec<Vec<u8>>) {
        let Some(i) = certs.first().and_then(|c| certificate_info(c)) else {
            return;
        };
        let mut lines = vec![self.t("pdfIds25.trustAsk")];
        lines.extend(self.info_lines25(&i, true));
        let now = now_secs();
        if now > i.not_after || now < i.not_before {
            lines.push(self.t("pdfIds25.notValidNow"));
        }
        lines.push(self.t("pdfIds25.trustNote"));
        let mut f = Self::lines_form25(
            self.t("pdfIds25.addTrusted"),
            &lines,
            Vec::new(),
            &[
                ("trust", self.t("pdfIds25.trustIt")),
                ("cancel", self.t("pdfReader.cancel")),
            ],
        );
        // Enter must not trust anything by accident.
        f.default = "cancel";
        self.push25(f, Dlg::ConfirmTrust(certs));
    }

    fn export25(&mut self, cert: &[u8]) {
        let name: String = cert_name(cert)
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || " -_.".contains(c) {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.requests.push(ReaderRequest::SaveBytes {
            name: format!("{name}.cer"),
            bytes: cert.to_vec(),
        });
    }

    fn pick_file25(&mut self, purpose: &str, key: &str, filter: &str) {
        self.requests.push(ReaderRequest::PickFile {
            purpose: purpose.to_owned(),
            filters: vec![(self.t(key), filter.to_owned())],
        });
    }

    fn sign_form25(&self, target: &Target, certify: bool) -> Form {
        let t = |k: &str| self.t(k);
        let ids: Vec<String> = self
            .ids25
            .store
            .ids
            .iter()
            .map(|d| {
                let until = certificate_info(&d.cert)
                    .map(|i| date_line(i.not_after).chars().take(10).collect::<String>())
                    .unwrap_or_default();
                cut(&format!("{} ({until})", cert_name(&d.cert)), 285.0)
            })
            .collect();
        let row = |k: usize| 66.0 + 38.0 * k as f32;
        let mut c = vec![
            rlabel(180.0, row(0), t("pdfIds25.signAs"), On::Always),
            combo("id", [190.0, row(0) - 14.0, 330.0, 28.0], ids, On::Always),
            button(
                "add",
                [528.0, row(0) - 14.0, 108.0, 28.0],
                t("pdfIds25.addId"),
                On::Always,
            ),
        ];
        for (k, (id, key)) in [
            ("password", "pdfIds25.password"),
            ("reason", "pdfSign.reason"),
            ("location", "pdfSign.location"),
            ("tsa", "pdfIds25.tsa"),
            ("picture", "pdfIds25.picture"),
        ]
        .into_iter()
        .enumerate()
        {
            if id == "picture" && *target == Target::Invisible {
                continue;
            }
            c.push(rlabel(180.0, row(k + 1), t(key), On::Always));
            c.push(edit(
                id,
                [190.0, row(k + 1) - 14.0, 330.0, 28.0],
                On::Always,
            ));
            if id == "picture" {
                c.push(button(
                    "browse",
                    [528.0, row(k + 1) - 14.0, 108.0, 28.0],
                    t("pdfIds25.browse"),
                    On::Always,
                ));
            }
        }
        let mut k = 6;
        if certify {
            c.push(rlabel(180.0, row(k), t("pdfIds25.allow"), On::Always));
            c.push(combo(
                "allow",
                [190.0, row(k) - 14.0, 446.0, 28.0],
                vec![
                    t("pdfIds25.allow1"),
                    t("pdfIds25.allow2"),
                    t("pdfIds25.allow3"),
                ],
                On::Always,
            ));
            k += 1;
        }
        let y = row(k);
        c.push(button(
            "ok",
            [436.0, y + 14.0, 96.0, 28.0],
            t("pdfIds25.sign"),
            On::Always,
        ));
        c.push(button(
            "cancel",
            [540.0, y + 14.0, 96.0, 28.0],
            t("pdfReader.cancel"),
            On::Always,
        ));
        // The last control is the message line.
        c.push(label(
            24.0,
            y - 8.0,
            if self.ids25.store.ids.is_empty() {
                t("pdfIds25.noIds")
            } else {
                String::new()
            },
        ));
        let title = t(if certify {
            "pdfIds25.certifyTitle"
        } else {
            "pdfIds25.signTitle"
        });
        let mut f = Form::new(title, (660.0, y + 60.0), c)
            .with("id", Val::Pick(0))
            .with("allow", Val::Pick(1))
            .focused("password");
        f.secret = vec!["password"];
        f
    }

    fn open_sign25(&mut self, target: Target, certify: bool) {
        self.reload25();
        let f = self.sign_form25(&target, certify);
        self.push25(f, Dlg::Sign(target, certify));
    }

    /// Show `text` on the front dialog's message line.
    fn say25(&mut self, text: &str) {
        let line = cut(text, 610.0);
        if let Some((f, _)) = self.ids25.dlg.last_mut() {
            if let Some(Ctl::Label { text, .. }) = f.ctls.last_mut() {
                *text = line;
            }
        }
    }

    fn password_form25(&self, path: &Path) -> Form {
        let t = |k: &str| self.t(k);
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let c = vec![
            label(
                24.0,
                62.0,
                cut(&format!("{}: {name}", t("pdfIds25.file")), 460.0),
            ),
            label(24.0, 98.0, t("pdfIds25.filePassword")),
            edit("password", [190.0, 84.0, 290.0, 28.0], On::Always),
            button(
                "ok",
                [298.0, 158.0, 91.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [398.0, 158.0, 91.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
            label(24.0, 132.0, String::new()),
        ];
        let mut f = Form::new(t("pdfIds25.addId"), (508.0, 204.0), c).focused("password");
        f.secret = vec!["password"];
        f
    }

    /// Show signature `i` of the document (all of them can be chosen).
    fn open_status25(&mut self, i: usize) {
        self.reload25();
        let f = self.status_form25(i);
        self.push25(f, Dlg::Status);
    }

    fn status_form25(&mut self, i: usize) -> Form {
        let rows = self.signature_rows25();
        let lines = rows.get(i).map_or_else(
            || vec![self.t("pdfProtect.noSignatures")],
            |r| {
                let mut l = vec![r.title.clone()];
                l.extend(r.lines.iter().cloned());
                l
            },
        );
        let cert = rows.get(i).map(|r| r.cert.clone()).unwrap_or_default();
        let mut b = Vec::new();
        if i > 0 {
            b.push(("prev", self.t("pdfIds25.previous")));
        }
        if i + 1 < rows.len() {
            b.push(("next", self.t("pdfIds25.next")));
        }
        if !cert.is_empty() {
            b.push(("details", self.t("pdfIds25.view")));
            if !self.ids25.store.trusts(&cert) {
                b.push(("trust", self.t("pdfIds25.addToTrusted")));
            }
        }
        b.push(("cancel", self.t("pdfIds25.close")));
        let mut f = Self::lines_form25(self.t("pdfIds25.status"), &lines, Vec::new(), &b);
        f.default = "cancel";
        f.set("sig", Val::Pick(i));
        f
    }

    /// A button of the front dialog.
    #[allow(clippy::too_many_lines)] // one arm per dialog
    fn button25(&mut self, id: &'static str) {
        self.press25(id);
        if let Some(e) = self.ids25.unsaved.take() {
            self.tell_text25(format!("{} {e}", self.t("pdfIds26.notSaved")));
        }
    }

    fn press25(&mut self, id: &'static str) {
        let Some((_, what)) = self.ids25.dlg.last() else {
            return;
        };
        let what = what.clone();
        if matches!(what, Dlg::Sigs31) {
            let form = self.ids25.dlg.last().map(|d| d.0.clone());
            if id == "cancel" {
                self.pop25();
            }
            if let Some(f) = form {
                self.sigs_button31(id, &f);
            }
            return;
        }
        if id == "cancel" {
            self.pop25();
            // "No" to one of several certificates goes on to the next.
            if let Dlg::ConfirmTrust(mut certs) = what {
                certs.remove(0);
                self.ask_trust25(certs);
            }
            return;
        }
        let sel = self.chosen25();
        match (what, id) {
            (Dlg::Quick27, _) => self.quick_button27(id),
            (Dlg::Rename28, "ok") => self.rename28(),
            (Dlg::Custom28, "ok") => self.custom_ok28(),
            (Dlg::Ids | Dlg::Trusted, "row") => self.relist25(sel),
            (Dlg::Ids, "refresh") => {
                self.reload25();
                self.relist25(sel);
            }
            (Dlg::Ids | Dlg::Sign(..), "add") => {
                let c = vec![
                    label(24.0, 62.0, self.t("pdfIds25.addFrom")),
                    crate::editor_form8::radio("from", 0, 24.0, 94.0, self.t("pdfIds25.fromFile")),
                    crate::editor_form8::radio(
                        "from",
                        1,
                        24.0,
                        124.0,
                        self.t("pdfIds25.fromToken"),
                    ),
                    crate::editor_form8::radio("from", 2, 24.0, 154.0, self.t("pdfIds26.fromNew")),
                    button(
                        "ok",
                        [298.0, 188.0, 91.0, 28.0],
                        self.t("pdfReader.ok"),
                        On::Always,
                    ),
                    button(
                        "cancel",
                        [398.0, 188.0, 91.0, 28.0],
                        self.t("pdfReader.cancel"),
                        On::Always,
                    ),
                ];
                let f = Form::new(self.t("pdfIds25.addId"), (508.0, 234.0), c)
                    .with("from", Val::Pick(0));
                self.push25(f, Dlg::AddId);
            }
            (Dlg::AddId, "ok") => {
                let from = self.ids25.dlg.last().map_or(0, |(f, _)| f.pick("from"));
                self.pop25();
                match from {
                    0 => self.pick_file25("ids25.file", "pdfSign.certificate", "*.p12;*.pfx"),
                    1 => self.pick_file25("ids25.module", "pdfIds25.driver", "*.dll"),
                    _ => self.open_new_id26(),
                }
            }
            (Dlg::NewId, "ok") => self.new_id_ok26(),
            (Dlg::FilePassword(path, bytes), "ok") => {
                let Some((f, _)) = self.ids25.dlg.last_mut() else {
                    return;
                };
                let password = f.take_secret("password");
                let r = bo_sign::SoftwareSigner::from_pkcs12(&bytes, &password);
                wipe(password);
                if let Ok(s) = r {
                    use bo_sign::Signer as _;
                    let cert = s.certificate_der().to_vec();
                    drop(s);
                    self.pop25();
                    self.add_id25(DigitalId {
                        source: Source::File(path),
                        cert,
                    });
                } else {
                    let s = self.t("pdfIds25.wrongPassword");
                    self.say25(&s);
                }
            }
            (Dlg::Token(list), "ok") => {
                let k = self.ids25.dlg.last().map_or(0, |(f, _)| f.pick("row"));
                self.pop25();
                if let Some(id) = list.get(k) {
                    self.add_id25(id.clone());
                }
            }
            (Dlg::Ids, "details") => {
                if let Some(c) = self.ids25.store.ids.get(sel).map(|d| d.cert.clone()) {
                    self.details25(&c);
                }
            }
            (Dlg::Ids, "export") => {
                if let Some(c) = self.ids25.store.ids.get(sel).map(|d| d.cert.clone()) {
                    self.export25(&c);
                }
            }
            (Dlg::Ids, "remove") => {
                if let Some(d) = self.ids25.store.ids.get(sel) {
                    let lines = [
                        self.strings
                            .fmt("pdfIds25.removeAsk", &[("name", &cert_name(&d.cert))]),
                        self.t("pdfIds25.removeNote"),
                    ];
                    self.ask_remove25(&lines, Dlg::RemoveId(sel));
                }
            }
            (Dlg::RemoveId(k), "yes") => {
                self.pop25();
                self.change25(|s| {
                    if k < s.ids.len() {
                        s.ids.remove(k);
                    }
                });
                self.relist25(k);
            }
            (Dlg::Trusted, "edit") => {
                if let Some(d) = self.ids25.store.trusted.get(sel).cloned() {
                    let mut f = Self::lines_form25(
                        self.t("pdfIds25.editTrust"),
                        &[format!(
                            "{}: {}",
                            self.t("pdfIds25.name"),
                            cert_name(&d.cert)
                        )],
                        vec![check("on", 24.0, 8.0, self.t("pdfIds25.useForSignatures"))],
                        &[
                            ("ok", self.t("pdfReader.ok")),
                            ("cancel", self.t("pdfReader.cancel")),
                        ],
                    );
                    f.set("on", Val::Pick(usize::from(d.signatures)));
                    self.push25(f, Dlg::EditTrust(sel));
                }
            }
            (Dlg::EditTrust(k), "ok") => {
                let on = self
                    .ids25
                    .dlg
                    .last()
                    .is_some_and(|(f, _)| f.pick("on") == 1);
                self.pop25();
                self.change25(|s| {
                    if let Some(t) = s.trusted.get_mut(k) {
                        t.signatures = on;
                    }
                });
                self.relist25(k);
            }
            (Dlg::Trusted, "add") => self.pick_file25(
                "ids25.trust",
                "pdfIds25.certFiles",
                "*.cer;*.crt;*.der;*.pem",
            ),
            (Dlg::Trusted, "details") => {
                if let Some(c) = self.ids25.store.trusted.get(sel).map(|d| d.cert.clone()) {
                    self.details25(&c);
                }
            }
            (Dlg::Trusted, "export") => {
                if let Some(c) = self.ids25.store.trusted.get(sel).map(|d| d.cert.clone()) {
                    self.export25(&c);
                }
            }
            (Dlg::Trusted, "remove") => {
                if let Some(d) = self.ids25.store.trusted.get(sel) {
                    let lines = [self
                        .strings
                        .fmt("pdfIds25.removeAsk", &[("name", &cert_name(&d.cert))])];
                    self.ask_remove25(&lines, Dlg::RemoveTrust(sel));
                }
            }
            (Dlg::RemoveTrust(k), "yes") => {
                self.pop25();
                self.change25(|s| {
                    if k < s.trusted.len() {
                        s.trusted.remove(k);
                    }
                });
                self.relist25(k);
            }
            (Dlg::ConfirmTrust(mut certs), "trust") => {
                self.pop25();
                let cert = certs.remove(0);
                self.change25(|s| {
                    if !s.trusts(&cert) {
                        s.trusted.push(Trusted {
                            cert,
                            signatures: true,
                        });
                    }
                });
                let n = self.ids25.store.trusted.len();
                let under = self
                    .ids25
                    .dlg
                    .last()
                    .map(|(f, d)| (f.pick("sig"), d.clone()));
                match under {
                    Some((i, Dlg::Status)) => {
                        let f = self.status_form25(i);
                        if let Some(top) = self.ids25.dlg.last_mut() {
                            top.0 = f;
                        }
                    }
                    _ => self.relist25(n.saturating_sub(1)),
                }
                self.ask_trust25(certs);
            }
            (Dlg::Status, "prev" | "next" | "details" | "trust") => {
                let i = self.ids25.dlg.last().map_or(0, |(f, _)| f.pick("sig"));
                let cert = self
                    .signature_rows25()
                    .get(i)
                    .map(|r| r.cert.clone())
                    .unwrap_or_default();
                match id {
                    "details" => self.details25(&cert),
                    "trust" => self.ask_trust25(vec![cert]),
                    _ => {
                        let i = if id == "next" {
                            i + 1
                        } else {
                            i.saturating_sub(1)
                        };
                        let f = self.status_form25(i);
                        if let Some(top) = self.ids25.dlg.last_mut() {
                            top.0 = f;
                        }
                    }
                }
            }
            (Dlg::Sign(..), "browse") => {
                self.pick_file25("ids25.picture", "pdfSign.image", "*.png;*.jpg;*.jpeg");
            }
            (Dlg::Sign(target, certify), "ok") => self.sign_ok25(&target, certify),
            _ => {}
        }
    }

    fn ask_remove25(&mut self, lines: &[String], d: Dlg) {
        let mut f = Self::lines_form25(
            self.t("pdfIds25.remove"),
            lines,
            Vec::new(),
            &[
                ("yes", self.t("pdfIds25.remove")),
                ("cancel", self.t("pdfReader.cancel")),
            ],
        );
        f.default = "cancel";
        self.push25(f, d);
    }

    fn add_id25(&mut self, id: DigitalId) {
        let mut at = 0;
        self.change25(|s| at = s.add_id(id));
        self.relist25(at);
    }

    /// A file the host read for this module: `true` when it was.
    pub(crate) fn file_picked25(&mut self, purpose: &str, path: &Path, bytes: &[u8]) -> bool {
        match purpose {
            "ids25.file" => {
                let f = self.password_form25(path);
                self.push25(f, Dlg::FilePassword(path.to_path_buf(), bytes.to_vec()));
            }
            "ids25.created" => self.id_saved26(path),
            "ids25.module" => self.pick_token25(path),
            "ids25.trust" => {
                let mut certs = bo_sign::trust::certificates_in_file(bytes);
                let none = certs.is_empty();
                certs.retain(|c| !self.ids25.store.trusts(c));
                if certs.is_empty() {
                    self.tell25(if none {
                        "pdfIds25.noCert"
                    } else {
                        "pdfIds25.alreadyTrusted"
                    });
                } else {
                    self.ask_trust25(certs);
                }
            }
            "ids25.picture" => {
                if let Some((f, Dlg::Sign(..))) = self.ids25.dlg.last_mut() {
                    f.set("picture", Val::Text(path.to_string_lossy().into_owned()));
                }
            }
            other => return self.file_picked28(other, bytes),
        }
        true
    }

    fn tell25(&mut self, key: &str) {
        let line = self.t(key);
        self.tell_text25(line);
    }

    pub(super) fn tell_text25(&mut self, line: String) {
        let mut f = Self::lines_form25(
            self.t("pdfProtect.sign"),
            &[line],
            Vec::new(),
            &[("cancel", self.t("pdfReader.ok"))],
        );
        f.default = "cancel";
        self.push25(f, Dlg::Details);
    }

    fn pick_token25(&mut self, module: &Path) {
        let list = match token_certificates(module) {
            Ok(l) if l.is_empty() => return self.tell25("pdfIds25.emptyToken"),
            Ok(l) => l,
            Err(e) => return self.tell_text25(e),
        };
        let ids: Vec<DigitalId> = list
            .into_iter()
            .map(|c| DigitalId {
                source: Source::Token {
                    module: module.to_path_buf(),
                    serial: c.serial,
                    id: c.id,
                    label: c.label,
                },
                cert: c.cert,
            })
            .collect();
        let rows = ids
            .iter()
            .map(|d| {
                let label = match &d.source {
                    Source::Token { label, .. } => label.clone(),
                    Source::File(_) => String::new(),
                };
                vec![cut(&cert_name(&d.cert), 280.0), cut(&label, 160.0)]
            })
            .collect();
        let c = vec![
            Ctl::Table {
                r: [16.0, 45.0, 476.0, 200.0],
                cols: vec![
                    (self.t("pdfIds25.name"), 300.0),
                    (self.t("pdfIds25.token"), 174.0),
                ],
                rows,
            },
            button(
                "ok",
                [302.0, 258.0, 91.0, 28.0],
                self.t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [401.0, 258.0, 91.0, 28.0],
                self.t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(self.t("pdfIds25.addId"), (508.0, 302.0), c).with("row", Val::Pick(0));
        self.push25(f, Dlg::Token(ids));
    }

    // ---- Signing -------------------------------------------------------------------------------

    fn sign_ok25(&mut self, target: &Target, certify: bool) {
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let password = f.take_secret("password");
        let k = f.pick("id");
        let (reason, location) = (f.text("reason"), f.text("location"));
        let (tsa, picture) = (f.text("tsa"), f.text("picture"));
        let allow = u8::try_from(f.pick("allow") + 1).unwrap_or(2);
        let Some(id) = self.ids25.store.ids.get(k).cloned() else {
            wipe(password);
            let s = self.t("pdfIds25.noIds");
            self.say25(&s);
            return;
        };
        let picture = picture.trim().trim_matches('"').to_owned();
        let r = self.key25(&id, password).and_then(|key| {
            let words = Wording {
                reason,
                location,
                picture: if picture.is_empty() {
                    None
                } else {
                    Some(std::fs::read(&picture).map_err(|e| format!("{picture}: {e}"))?)
                },
                certify: certify.then_some(allow),
            };
            let tsa = tsa.trim();
            let client = (!tsa.is_empty()).then(|| tsa_client(tsa));
            self.sign25(
                key.as_ref(),
                target,
                &words,
                client
                    .as_ref()
                    .map(|c| c as &dyn bo_sign::timestamp::TimestampClient),
            )
        });
        match r {
            Ok(()) => {
                self.pop25();
            }
            Err(e) => self.say25(&e),
        }
    }

    /// The key of `id`; the password is wiped whatever happens.
    fn key25(&self, id: &DigitalId, password: String) -> Result<Box<dyn bo_sign::Signer>, String> {
        let i = certificate_info(&id.cert);
        if i.is_some_and(|i| now_secs() > i.not_after) {
            wipe(password);
            return Err(self.t("pdfIds25.idExpired"));
        }
        let there = match &id.source {
            Source::File(p) => p.is_file(),
            Source::Token { .. } => true,
        };
        if !there {
            wipe(password);
            return Err(self.t("pdfIds25.fileGone"));
        }
        let key = signer(id, &password);
        wipe(password);
        let key = match (key, &id.source) {
            (Ok(k), _) => k,
            (Err(_), Source::File(_)) => return Err(self.t("pdfIds25.wrongPassword")),
            (Err(e), Source::Token { .. }) => return Err(e),
        };
        if key.certificate_der() != id.cert {
            return Err(self.t("pdfIds25.otherCert"));
        }
        Ok(key)
    }

    /// The document's bytes to sign: as saved now, written again when their cross-reference
    /// table cannot take a signature. The open document stays as (un)saved as it was.
    pub(crate) fn signable25(&mut self) -> Result<Vec<u8>, String> {
        let locked = self.t("pdfIds25.protected");
        let streams = self.t("pdfIds25.cannotAppend");
        let doc = self.view_mut().ok_or("no document")?.doc_mut();
        if doc.is_encrypted() {
            return Err(locked);
        }
        let unsaved = doc.modified();
        let bytes = doc.save()?;
        if unsaved {
            doc.save_failed();
        }
        if bo_sign::pdf::can_sign(&bytes) {
            return Ok(bytes);
        }
        if bytes.windows(10).any(|w| w == b"/ByteRange") {
            // Writing it again would break the signatures it has.
            return Err(streams);
        }
        PdfDocument::open(bytes, bo_pdfread::standard_fonts())?
            .save_full(bo_pdfread::SaveOptions::default())
    }

    /// Sign the active document; the signed copy opens in a new tab and is offered for saving.
    pub(crate) fn sign25(
        &mut self,
        key: &dyn bo_sign::Signer,
        target: &Target,
        words: &Wording,
        tsa: Option<&dyn bo_sign::timestamp::TimestampClient>,
    ) -> Result<(), String> {
        let name = cert_name(key.certificate_der());
        let now = std::time::SystemTime::now();
        let mut lines = vec![self.t("pdfSign.signedBy"), name.clone()];
        lines.push(format!(
            "{}: {}",
            self.t("pdfSign.date"),
            date_line(now_secs())
        ));
        if !words.reason.is_empty() {
            lines.push(format!("{}: {}", self.t("pdfSign.reason"), words.reason));
        }
        let bytes = self.signable25()?;
        let place = match target {
            Target::Box(p, r) | Target::Field(_, p, r) => Some((*p, *r)),
            Target::Invisible => None,
        };
        let visible = match place {
            Some((page, rect)) => {
                let user = self
                    .view()
                    .and_then(|v| v.doc().page_rect_to_user(page, rect))
                    .ok_or("page")?;
                let look = bo_pdfread::signature_appearance(
                    user[2] - user[0],
                    user[3] - user[1],
                    &name,
                    &lines,
                    words.picture.as_deref(),
                )?;
                Some(bo_sign::pdf::VisibleSignature {
                    page,
                    rect: user,
                    content: look.content,
                    image: look.image,
                })
            }
            None => None,
        };
        let opts = bo_sign::pdf::SignOptions {
            name: Some(name),
            reason: (!words.reason.is_empty()).then(|| words.reason.clone()),
            location: (!words.location.is_empty()).then(|| words.location.clone()),
            time: now,
            field: match target {
                Target::Field(n, ..) => Some(n.clone()),
                _ => None,
            },
            certify: words.certify,
            ..bo_sign::pdf::SignOptions::default()
        };
        let signed = match &visible {
            Some(v) => bo_sign::pdf::sign_pdf_visible(&bytes, key, &opts, tsa, v),
            None => bo_sign::pdf::sign_pdf_with(&bytes, key, &opts, tsa),
        }
        .map_err(|e| e.to_string())?;
        let name = format!("{}-signed.pdf", self.stem25());
        self.requests.push(ReaderRequest::SaveOpen {
            name,
            bytes: signed,
        });
        Ok(())
    }

    fn stem25(&self) -> String {
        let name = self
            .tabs
            .get(self.active)
            .map_or("document", |t| t.name.as_str());
        let cut = name.len().saturating_sub(4);
        match name.get(cut..) {
            Some(e) if e.eq_ignore_ascii_case(".pdf") => name[..cut].to_owned(),
            _ => name.to_owned(),
        }
    }

    // ---- Validation ----------------------------------------------------------------------------

    /// The active document's signatures, checked once per file state and trusted list.
    pub(crate) fn signature_rows25(&mut self) -> Vec<SigRow> {
        let Some(key) = self.row_key25() else {
            return Vec::new();
        };
        if let Some((_, rows)) = self.ids25.rows.iter().find(|(k, _)| *k == key) {
            return rows.clone();
        }
        let rows = self
            .view()
            .map_or_else(Vec::new, |v| self.check25(v.doc().bytes()));
        keep(&mut self.ids25.rows, key, &rows);
        rows
    }

    pub(crate) fn check25(&self, bytes: &[u8]) -> Vec<SigRow> {
        let t = |k: &str| self.t(k);
        if !bytes.windows(10).any(|w| w == b"/ByteRange") {
            return Vec::new();
        }
        let list = match bo_sign::pdf::verify_pdf(bytes) {
            Ok(l) => l,
            Err(e) => {
                return vec![SigRow {
                    color: SIG_INVALID,
                    title: t("pdfEditor.signature"),
                    detail: t("pdfEditor.sigInvalid"),
                    lines: vec![t("pdfEditor.sigInvalid"), e.to_string()],
                    cert: Vec::new(),
                }]
            }
        };
        let report = bo_sign::report::verify_document(
            bytes,
            &self.ids25.store.trust_store(),
            std::time::SystemTime::now(),
        )
        .ok();
        list.iter()
            .enumerate()
            .map(|(i, s)| {
                let chain = report
                    .as_ref()
                    .and_then(|r| r.signatures.get(i))
                    .map(|r| &r.chain);
                let trusted = chain.is_some_and(|c| c.trusted);
                let intact = s.covers_whole_file || s.only_validation_data_after;
                let (color, state) = match (intact, trusted) {
                    (true, true) => (SIG_VALID, t("pdfEditor.sigValid")),
                    (true, false) => (SIG_CHANGED, t("pdfIds25.intactUnknown")),
                    (false, _) => (SIG_CHANGED, t("pdfEditor.sigChanged")),
                };
                let mut lines = vec![
                    state.clone(),
                    format!("{}: {}", t("pdfEditor.signer"), s.signer.subject),
                ];
                if s.certified {
                    lines.push(t("pdfIds25.certified"));
                }
                let detail = if let Some(ts) = &s.signer.timestamp {
                    let d = date_line(ts.gen_time_unix);
                    lines.push(format!(
                        "{}: {d} ({})",
                        t("pdfEditor.timestamp"),
                        common_name(&ts.tsa_subject)
                    ));
                    format!("{state} · {d}")
                } else {
                    lines.push(t("pdfEditor.noTimestamp"));
                    state
                };
                if trusted {
                    let anchor = chain.and_then(|c| c.anchor.clone()).unwrap_or_default();
                    lines.push(
                        self.strings
                            .fmt("pdfIds25.trustedBy", &[("name", &common_name(&anchor))]),
                    );
                } else {
                    for p in chain.map(|c| c.problems.as_slice()).unwrap_or_default() {
                        // An empty list is said once, by the sentence below.
                        if p.code == "noTrustAnchors" {
                            continue;
                        }
                        let who = p.subject.as_deref().map(common_name).unwrap_or_default();
                        lines.push(
                            self.strings
                                .fmt(&format!("sign.problem.{}", p.code), &[("subject", &who)]),
                        );
                    }
                    lines.push(t("pdfIds25.identityUnknown"));
                }
                SigRow {
                    color,
                    title: format!(
                        "{} {}: {}",
                        t("pdfEditor.signature"),
                        i + 1,
                        common_name(&s.signer.subject)
                    ),
                    detail,
                    lines,
                    cert: s.signer.certificate_der.clone(),
                }
            })
            .collect()
    }

    /// Keep the signatures panel in step with the active document.
    pub(crate) fn sync_signatures25(&mut self) {
        if !self.showing_doc() {
            self.extra_panel = None;
            return;
        }
        let mut rows: Vec<(Rgba, String, String, String)> = self
            .signature_rows25()
            .into_iter()
            .enumerate()
            .map(|(i, r)| (r.color, r.title, r.detail, format!("sig.detail.{i}")))
            .collect();
        // The reader's fifth panel icon is for signed files, and while the panel is open.
        let open = self.panel_open() == Some(Panel::Extra);
        if self.profile.is_none() && !open && rows.is_empty() {
            self.extra_panel = None;
            return;
        }
        for (i, (name, page, _)) in self.empty_fields25().into_iter().enumerate() {
            rows.push((
                SIG_EMPTY,
                name,
                self.strings
                    .fmt("pdfIds25.emptyField", &[("page", &(page + 1).to_string())]),
                format!("sig.empty.{i}"),
            ));
        }
        self.extra_panel = Some(ExtraPanel {
            nav_id: "nav.signatures",
            icon: "sign",
            title: self.t("pdfIds25.panel"),
            empty: self.t("pdfEditor.noSignatures"),
            rows,
        });
    }

    // ---- Input and painting --------------------------------------------------------------------

    /// Input of the dialogs and of the signature box (see [`Self::wants25`]).
    pub(crate) fn input25(&mut self, input: &Input) -> bool {
        if self.dialog_open25() {
            return self.dialog_input25(input);
        }
        let point = |w: &Self, x: f32, y: f32| w.view().and_then(|v| v.window_to_doc(x, y));
        match *input {
            Input::Press { x, y, .. } => {
                if let Some((page, px, py)) = point(self, x, y) {
                    self.ids25.drag = Some((page, [px, py], [px, py]));
                }
            }
            Input::Drag { x, y } => {
                if let (Some(d), Some((page, px, py))) = (self.ids25.drag, point(self, x, y)) {
                    if d.0 == page {
                        self.ids25.drag = Some((page, d.1, [px, py]));
                    }
                }
            }
            Input::Release { .. } => {
                if let (Some((page, a, b)), Some(certify)) =
                    (self.ids25.drag.take(), self.ids25.placing.take())
                {
                    self.status.clear();
                    let mut r = normal(a, b);
                    // A click without a drag: a box of the usual size.
                    if r[2] - r[0] < 8.0 || r[3] - r[1] < 8.0 {
                        r = [r[0], r[1], r[0] + 180.0, r[1] + 54.0];
                    }
                    self.open_sign25(Target::Box(page, r), certify);
                }
            }
            _ => {
                self.ids25.placing = None;
                self.ids25.drag = None;
                self.status.clear();
            }
        }
        true
    }

    fn dialog_input25(&mut self, input: &Input) -> bool {
        if matches!(input, Input::Blink) {
            self.ids25.caret = !self.ids25.caret;
            return true;
        }
        // The lists: arrows and the wheel.
        let list = match self.ids25.dlg.last() {
            Some((_, Dlg::Ids)) => Some((self.ids25.store.ids.len(), ID_ROWS)),
            Some((_, Dlg::Trusted)) => Some((self.ids25.store.trusted.len(), TRUST_ROWS)),
            _ => None,
        };
        if let Some((n, shown)) = list.filter(|l| l.0 > 0) {
            let sel = self.chosen25();
            let to = match *input {
                Input::Key(Key::Up, _) => Some(sel.saturating_sub(1)),
                Input::Key(Key::Down, _) => Some(sel + 1),
                Input::Key(Key::Home, _) => Some(0),
                Input::Key(Key::End, _) => Some(n - 1),
                Input::Wheel(d) if n > shown => {
                    // The list moves; the choice stays in sight.
                    let last = n - shown;
                    let first = if d > 0.0 {
                        (self.ids25.first + 3).min(last)
                    } else {
                        self.ids25.first.saturating_sub(3)
                    };
                    self.ids25.first = first;
                    Some(sel.clamp(first, first + shown - 1))
                }
                _ => None,
            };
            if let Some(k) = to {
                self.relist25(k.min(n - 1));
                return true;
            }
        }
        if self.capture28(input) {
            return true;
        }
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return false;
        };
        let out = f.input(input);
        if let FormOut::Button(id) = out {
            self.button25(id);
        }
        self.quick_input27();
        out != FormOut::Kept
    }

    /// The signature box being dragged.
    pub(crate) fn paint_box25(&self, p: &mut dyn Painter) {
        let Some((page, a, b)) = self.ids25.drag else {
            return;
        };
        let Some(w) = self
            .view()
            .and_then(|v| v.doc_rect_to_window(page, normal(a, b)))
        else {
            return;
        };
        let accent = self.theme.accent;
        let d = self.doc_rect;
        p.push_clip(d[0], d[1], d[2], d[3]);
        p.fill_rect(
            w[0],
            w[1],
            w[2],
            w[3],
            Rgba(accent.0, accent.1, accent.2, 30),
        );
        let (x0, y0, x1, y1) = (
            w[0].round() + 0.5,
            w[1].round() + 0.5,
            (w[0] + w[2]).round() - 0.5,
            (w[1] + w[3]).round() - 0.5,
        );
        p.path(
            &[
                PathSeg::M(x0, y0),
                PathSeg::L(x1, y0),
                PathSeg::L(x1, y1),
                PathSeg::L(x0, y1),
                PathSeg::Z,
            ],
            None,
            Some((accent, 1.0)),
        );
        p.pop_clip();
    }

    /// The dialogs, over everything else.
    pub(crate) fn paint_dialogs25(&mut self, p: &mut dyn Painter) {
        let (win, scale, caret) = (self.size, self.scale, self.ids25.caret);
        let n = self.ids25.dlg.len();
        for (k, (f, _)) in self.ids25.dlg.iter_mut().enumerate() {
            f.paint(p, win, scale, caret && k + 1 == n);
        }
        self.paint_sigs31(p);
    }

    /// The front dialog, for tests.
    #[cfg(test)]
    pub(crate) fn form25(&mut self) -> Option<&mut Form> {
        self.ids25.dlg.last_mut().map(|d| &mut d.0)
    }

    #[cfg(test)]
    pub(crate) fn store25(&self) -> &IdStore {
        &self.ids25.store
    }
}

#[cfg(test)]
#[path = "reader_ids25_tests.rs"]
mod tests;
