//! Round 32 (a child of `ids25`): the Sign Document dialog — Info, a preview that draws the very
//! appearance the page gets, appearances of the user's own, usual reasons, the pages that show
//! the signature, Lock Document After Signing and signing several files at once. Measured on the
//! reference at 125 %; the password box and the time-stamp server are ours. Nothing typed as a
//! password is kept, shown or passed on.
use super::{
    button, cert_name, certificate_info, check, combo, cut, date_line, edit, label, now_secs,
    rlabel, tsa_client, wipe, Ctl, Dlg, Form, On, ReaderWindow, Target, Val, Wording,
};
use crate::editor_form8::{group, label_on, radio, text_w};
use crate::pdf_looks32::{Facts, Graphic, SignLook, LINES};
use crate::{Painter, TextStyle};
use bo_pdfread::{Parts, PdfDocument, Source as _};
use bo_render::{PathSeg, Rgba};
use std::path::{Path, PathBuf};

/// Built-in appearances, before the user's own in the list.
const BUILT_IN: usize = 3;
/// Usual reasons of the list, between "no reason" and "other".
const REASONS: usize = 5;
/// The preview of the Sign Document and of the appearance dialog.
const SHOWN: [f32; 4] = [32.0, 168.0, 488.0, 124.0];
const SHOWN_LOOK: [f32; 4] = [32.0, 330.0, 488.0, 124.0];
/// Width of the dialogs.
const WIDE: f32 = 552.0;

/// Values kept for the next signature, until the app closes.
const KEPT_TEXT: [&str; 3] = ["other", "location", "tsa"];
const KEPT_PICK: [&str; 3] = ["reason", "look", "allow"];

/// State of these dialogs.
#[derive(Default)]
pub(crate) struct Sign32 {
    kept: Vec<(&'static str, Val)>,
    /// Files to sign together.
    files: Vec<PathBuf>,
    preview: Option<(String, Preview)>,
    /// The one of a dialog with another over it.
    under33: Option<(String, Preview)>,
}

/// An appearance ready to be drawn: outlines in its own box (y down) and its picture.
#[derive(Default, Clone)]
pub(super) struct Preview {
    size: (f32, f32),
    paths: Vec<Vec<PathSeg>>,
    /// Where the picture is (left, top, width, height), its size in pixels and its RGB.
    picture: Option<([f32; 4], usize, usize, Vec<u8>)>,
    error: String,
}

/// A document's file, read piece by piece to sign or check it.
pub(crate) struct FileBytes(pub Parts);

impl bo_sign::pdf::PdfBytes for FileBytes {
    fn size(&self) -> usize {
        self.0.len()
    }

    fn read(&self, r: std::ops::Range<usize>) -> bo_sign::Result<std::borrow::Cow<'_, [u8]>> {
        let mut out = vec![0; r.len()];
        match self.0.read_at(r.start as u64, &mut out) {
            Ok(()) => Ok(out.into()),
            Err(e) => Err(bo_sign::SignError::Malformed(e.to_string())),
        }
    }
}

/// What signing needs from a document besides its bytes.
pub(super) struct Job<'a> {
    pub key: &'a dyn bo_sign::Signer,
    pub target: &'a Target,
    pub words: &'a Wording,
    pub tsa: Option<&'a dyn bo_sign::timestamp::TimestampClient>,
}

/// Which pages show the signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Range {
    /// `None`: all of them.
    text: Option<String>,
    /// 1: only odd pages, 2: only even ones.
    subset: usize,
}

impl Range {
    fn pages(&self, count: usize) -> Vec<usize> {
        let mut v = match &self.text {
            None => (0..count).collect(),
            Some(t) => crate::reader_print::parse_pages(t, count),
        };
        // Page numbers start at 1: the first page is an odd one.
        v.retain(|p| self.subset == 0 || p % 2 == self.subset - 1);
        v.sort_unstable();
        v.dedup();
        v
    }
}

impl ReaderWindow {
    // ---- The dialog ----------------------------------------------------------------------------

    fn reasons32(&self) -> Vec<String> {
        let mut v = vec![self.t("pdfRound32.noReason")];
        v.extend((1..=REASONS).map(|k| self.t(&format!("pdfRound32.reason{k}"))));
        v.push(self.t("pdfRound32.otherReason"));
        v
    }

    fn look_names32(&self) -> Vec<String> {
        let mut v = vec![
            self.t("pdfRound32.standard"),
            self.t("pdfRound32.textOnly"),
            self.t("pdfRound32.nameOnly"),
        ];
        v.extend(self.ids25.store.looks.iter().map(|l| cut(&l.name, 160.0)));
        v
    }

    /// Appearance `k` of the list.
    fn look32(&self, k: usize) -> SignLook {
        match k {
            1 => SignLook {
                graphic: Graphic::Nothing,
                ..SignLook::default()
            },
            2 => SignLook {
                lines: [false; 5],
                ..SignLook::default()
            },
            _ => k
                .checked_sub(BUILT_IN)
                .and_then(|k| self.ids25.store.looks.get(k).cloned())
                .unwrap_or_default(),
        }
    }

    #[allow(clippy::too_many_lines)] // a table of controls
    pub(super) fn sign_form25(&self, target: &Target, certify: bool) -> Form {
        let t = |k: &str| self.t(k);
        let store = &self.ids25.store;
        let ids: Vec<String> = store
            .ids
            .iter()
            .map(|d| {
                let until = certificate_info(&d.cert)
                    .map(|i| date_line(i.not_after).chars().take(10).collect::<String>())
                    .unwrap_or_default();
                cut(&format!("{} ({until})", cert_name(&d.cert)), 215.0)
            })
            .collect();
        let some = if ids.is_empty() {
            On::Never
        } else {
            On::Always
        };
        let mut c = vec![
            label(16.0, 58.0, t("pdfIds25.signAs")),
            combo("id", [150.0, 44.0, 230.0, 28.0], ids, On::Always),
            button(
                "info",
                [388.0, 44.0, 66.0, 28.0],
                t("pdfRound32.info"),
                some,
            ),
            button(
                "add",
                [460.0, 44.0, 76.0, 28.0],
                t("pdfIds25.addId"),
                On::Always,
            ),
            label(16.0, 92.0, t("pdfIds25.password")),
            edit("password", [150.0, 78.0, 230.0, 28.0], On::Always),
        ];
        let mut y = 114.0;
        if *target == Target::Invisible {
            c.push(label(16.0, y + 14.0, t("pdfRound32.invisible")));
            y += 34.0;
        } else {
            c.extend([
                group(t("pdfRound32.preview"), [16.0, y, 520.0, 188.0]),
                label(32.0, y + 34.0, t("pdfRound32.look")),
                combo(
                    "look",
                    [180.0, y + 20.0, 180.0, 28.0],
                    self.look_names32(),
                    On::Always,
                ),
                button(
                    "create",
                    [366.0, y + 20.0, 76.0, 28.0],
                    t("pdfRound32.create"),
                    On::Always,
                ),
                button(
                    "change",
                    [448.0, y + 20.0, 72.0, 28.0],
                    t("pdfRound32.edit"),
                    if store.looks.is_empty() {
                        On::Never
                    } else {
                        On::Always
                    },
                ),
                Ctl::Frame { r: SHOWN },
            ]);
            y += 198.0;
        }
        c.extend([
            group(t("pdfRound32.text"), [16.0, y, 520.0, 160.0]),
            label(32.0, y + 34.0, t("pdfSign.location")),
            edit("location", [180.0, y + 20.0, 340.0, 28.0], On::Always),
            label(32.0, y + 66.0, t("pdfSign.reason")),
            combo(
                "reason",
                [180.0, y + 52.0, 340.0, 28.0],
                self.reasons32(),
                On::Always,
            ),
            label_on(
                32.0,
                y + 98.0,
                t("pdfRound32.yourReason"),
                On::If("reason", REASONS + 1),
            ),
            edit(
                "other",
                [180.0, y + 84.0, 340.0, 28.0],
                On::If("reason", REASONS + 1),
            ),
            label(32.0, y + 130.0, t("pdfIds25.tsa")),
            edit("tsa", [180.0, y + 116.0, 340.0, 28.0], On::Always),
        ]);
        y += 170.0;
        let count = self.view().map_or(0, |v| v.doc().page_count());
        if let Target::Box(..) = target {
            c.extend([
                group(t("pdfRound32.range"), [16.0, y, 520.0, 98.0]),
                radio("range", 0, 32.0, y + 28.0, t("pdfRound32.all")),
                radio("range", 1, 32.0, y + 54.0, t("pdfRound32.pages")),
                edit("pages", [130.0, y + 41.0, 130.0, 26.0], On::If("range", 1)),
                label(
                    268.0,
                    y + 54.0,
                    self.strings
                        .fmt("pdfRound32.of", &[("n", &count.to_string())]),
                ),
                label(350.0, y + 54.0, t("pdfRound32.sample")),
                label(32.0, y + 82.0, t("pdfRound32.subset")),
                combo(
                    "subset",
                    [130.0, y + 69.0, 230.0, 24.0],
                    vec![
                        t("pdfPrint.subsetAll"),
                        t("pdfPrint.subsetOdd"),
                        t("pdfPrint.subsetEven"),
                    ],
                    On::Always,
                ),
            ]);
            y += 108.0;
        }
        if certify {
            c.push(rlabel(170.0, y + 14.0, t("pdfIds25.allow"), On::Always));
            c.push(combo(
                "allow",
                [180.0, y, 356.0, 28.0],
                vec![
                    t("pdfIds25.allow1"),
                    t("pdfIds25.allow2"),
                    t("pdfIds25.allow3"),
                ],
                On::Always,
            ));
        } else {
            c.push(check("lock", 16.0, y + 14.0, t("pdfRound32.lock")));
        }
        y += 36.0;
        let many = t("pdfRound32.multiple");
        let wide = text_w(&many, 14.0) + 30.0;
        c.extend([
            button("many", [16.0, y + 22.0, wide, 28.0], many, On::Always),
            button(
                "ok",
                [352.0, y + 22.0, 88.0, 28.0],
                t("pdfIds25.sign"),
                On::Always,
            ),
            button(
                "cancel",
                [448.0, y + 22.0, 88.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
            // The last control is the message line.
            label(
                16.0,
                y + 6.0,
                if store.ids.is_empty() {
                    cut(&t("pdfIds25.noIds"), 510.0)
                } else {
                    String::new()
                },
            ),
        ]);
        let title = t(if certify {
            "pdfIds25.certifyTitle"
        } else {
            "pdfIds25.signTitle"
        });
        let page = match target {
            Target::Box(p, _) => p + 1,
            _ => 1,
        };
        let mut f = Form::new(title, (WIDE, y + 66.0), c)
            .with("id", Val::Pick(0))
            .with("allow", Val::Pick(1))
            .with("range", Val::Pick(1))
            .with("pages", Val::Text(page.to_string()))
            .focused("password");
        for (k, v) in &self.ids25.sign32.kept {
            f.set(k, v.clone());
        }
        // An appearance of the list may be gone.
        if f.pick("look") >= BUILT_IN + store.looks.len() {
            f.set("look", Val::Pick(0));
        }
        f.secret = vec!["password"];
        f
    }

    /// The dialog again after the list of IDs or appearances changed: what was chosen stays,
    /// but for the password.
    pub(super) fn sign_again32(&mut self, id: Option<usize>, look: Option<usize>) {
        let Some((_, Dlg::Sign(target, certify))) = self.ids25.dlg.last() else {
            return;
        };
        let (target, certify) = (target.clone(), *certify);
        let mut f = self.sign_form25(&target, certify);
        let looks = BUILT_IN + self.ids25.store.looks.len();
        if let Some((old, _)) = self.ids25.dlg.last_mut() {
            old.wipe_secrets();
            f.vals.append(&mut old.vals);
            if let Some(k) = id {
                f.set("id", Val::Pick(k));
            }
            let k = look.unwrap_or(f.pick("look"));
            f.set("look", Val::Pick(if k < looks { k } else { 0 }));
            *old = f;
        }
    }

    /// A button of the dialog.
    pub(super) fn sign_button32(&mut self, target: &Target, certify: bool, id: &str) {
        let (k, look) = self
            .ids25
            .dlg
            .last()
            .map_or((0, 0), |(f, _)| (f.pick("id"), f.pick("look")));
        match id {
            "info" => {
                if let Some(cert) = self.ids25.store.ids.get(k).map(|d| d.cert.clone()) {
                    self.details25(&cert);
                }
            }
            "create" => self.open_look32(None),
            "change" => {
                if let Some(k) = look.checked_sub(BUILT_IN) {
                    self.open_look32(Some(k));
                } else {
                    // A built-in one: a copy to start from.
                    self.open_look32(None);
                    let l = self.look32(look);
                    self.fill_look32(&l);
                }
            }
            "many" => {
                self.ids25.sign32.files.clear();
                let f = self.files_form32("");
                self.push25(f, Dlg::Files32);
            }
            "ok" => self.sign_ok32(target, certify),
            _ => {}
        }
    }

    /// What the Sign Document dialog `f` asks for; the picture is read here.
    fn words32(&self, f: &Form, certify: bool) -> Result<Wording, String> {
        let reasons = self.reasons32();
        let reason = match f.pick("reason") {
            0 => String::new(),
            k if k > REASONS => f.text("other").trim().to_owned(),
            k => reasons.get(k).cloned().unwrap_or_default(),
        };
        let look = self.look32(f.pick("look"));
        let picture = match &look.graphic {
            Graphic::Picture(p) => Some(
                std::fs::read(p)
                    .map_err(|e| self.bad_picture32(&format!("{}: {e}", p.display())))?,
            ),
            _ => None,
        };
        let allow = u8::try_from(f.pick("allow") + 1).unwrap_or(2);
        Ok(Wording {
            reason,
            location: f.text("location").trim().to_owned(),
            picture,
            certify: certify.then_some(allow),
            look: Some(look),
            lock: !certify && f.pick("lock") == 1,
            range: Some(Range {
                text: (f.pick("range") == 1).then(|| f.text("pages")),
                subset: f.pick("subset"),
            }),
        })
    }

    fn bad_picture32(&self, error: &str) -> String {
        self.strings
            .fmt("pdfRound32.badPicture", &[("error", error)])
    }

    fn keep32(&mut self, f: &Form) {
        let kept = &mut self.ids25.sign32.kept;
        kept.clear();
        kept.extend(KEPT_TEXT.map(|k| (k, Val::Text(f.text(k)))));
        kept.extend(KEPT_PICK.map(|k| (k, Val::Pick(f.pick(k)))));
    }

    fn sign_ok32(&mut self, target: &Target, certify: bool) {
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let password = f.take_secret("password");
        let f = f.clone();
        let Some(id) = self.ids25.store.ids.get(f.pick("id")).cloned() else {
            wipe(password);
            let s = self.t("pdfIds25.noIds");
            self.say25(&s);
            return;
        };
        let r = self.key25(&id, password).and_then(|key| {
            let words = self.words32(&f, certify)?;
            let tsa = f.text("tsa").trim().to_owned();
            let client = (!tsa.is_empty()).then(|| tsa_client(&tsa));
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
                self.keep32(&f);
                self.pop25();
            }
            Err(e) => self.say25(&e),
        }
    }

    // ---- Signing -------------------------------------------------------------------------------

    /// The lines and the big name of `look`.
    fn look_text32(&self, look: &SignLook, facts: &Facts<'_>) -> (String, Vec<String>) {
        let lines = look.text(facts, |l| {
            self.t(match l {
                "name" => "pdfSign.signedBy",
                "date" => "pdfSign.date",
                "reason" => "pdfSign.reason",
                "location" => "pdfSign.location",
                _ => "pdfIds25.subject",
            })
        });
        let big = if look.graphic == Graphic::Name {
            facts.name.to_owned()
        } else {
            String::new()
        };
        (big, lines)
    }

    /// Bytes of `doc` that can take a signature: as saved now, written again when their
    /// cross-reference table cannot take one. The document stays as (un)saved as it was.
    pub(super) fn signable32(&self, doc: &PdfDocument) -> Result<Parts, String> {
        if doc.is_encrypted() {
            return Err(self.t("pdfIds25.protected"));
        }
        if doc.sealed() {
            return Err(self.t("pdfRound32.lockedState"));
        }
        let now = FileBytes(doc.snapshot_parts()?);
        if bo_sign::pdf::can_sign(&now) {
            return Ok(now.0);
        }
        if doc.has_signature() {
            // Writing it again would break the signatures it has.
            return Err(self.t("pdfIds25.cannotAppend"));
        }
        // Without object streams, which the signature could not be appended to.
        doc.snapshot_full_parts(bo_pdfread::SaveOptions::default())
    }

    /// `bytes`, the file of `doc`, with a signature.
    pub(super) fn signed32(
        &self,
        doc: &PdfDocument,
        file: Parts,
        job: &Job<'_>,
    ) -> Result<Parts, String> {
        let words = job.words;
        let cert = job.key.certificate_der();
        let name = cert_name(cert);
        let date = date_line(now_secs());
        let subject = certificate_info(cert).map_or_else(String::new, |i| i.subject);
        let facts = Facts {
            name: &name,
            date: &date,
            reason: &words.reason,
            location: &words.location,
            subject: &subject,
        };
        let (big, lines) = self.look_text32(&words.look.clone().unwrap_or_default(), &facts);
        let places: Vec<(usize, [f32; 4])> = match job.target {
            Target::Box(p, r) => {
                let pages = words
                    .range
                    .as_ref()
                    .map_or_else(|| vec![*p], |w| w.pages(doc.page_count()));
                pages
                    .into_iter()
                    .filter_map(|p| Some((p, doc.page_rect_to_user(p, *r)?)))
                    .collect()
            }
            Target::Field(_, p, r) => doc
                .page_rect_to_user(*p, *r)
                .map(|r| (*p, r))
                .into_iter()
                .collect(),
            Target::Invisible => Vec::new(),
        };
        let visible = match (places.split_first(), job.target) {
            (_, Target::Invisible) => None,
            (None, _) => return Err(self.t("pdfRound32.noPages")),
            (Some((&(page, rect), also)), _) => {
                let look = bo_pdfread::signature_appearance(
                    rect[2] - rect[0],
                    rect[3] - rect[1],
                    &big,
                    &lines,
                    words.picture.as_deref(),
                )
                .map_err(|e| self.bad_picture32(&e))?;
                Some(bo_sign::pdf::VisibleSignature {
                    page,
                    rect,
                    content: look.content,
                    image: look.image,
                    also: also.to_vec(),
                })
            }
        };
        let opts = bo_sign::pdf::SignOptions {
            name: Some(name),
            reason: (!words.reason.is_empty()).then(|| words.reason.clone()),
            location: (!words.location.is_empty()).then(|| words.location.clone()),
            time: std::time::SystemTime::now(),
            field: match job.target {
                Target::Field(n, ..) => Some(n.clone()),
                _ => None,
            },
            certify: words.certify,
            lock: words.lock,
            ..bo_sign::pdf::SignOptions::default()
        };
        let file = FileBytes(file);
        let tail = bo_sign::pdf::sign_pdf_parts(&file, job.key, &opts, job.tsa, visible.as_ref())
            .map_err(|e| e.to_string())?;
        Ok(file.0.followed_by(tail))
    }

    // ---- Several files -------------------------------------------------------------------------

    /// The list of files; `folder`: where the signed copies go.
    fn files_form32(&self, folder: &str) -> Form {
        let t = |k: &str| self.t(k);
        let mut c = Vec::new();
        let mut y = 58.0;
        for part in super::wrap(&t("pdfRound32.filesNote"), WIDE - 32.0) {
            c.push(label(16.0, y, part));
            y += 22.0;
        }
        let files = &self.ids25.sign32.files;
        c.extend([
            Ctl::ListBox {
                id: "row",
                r: [16.0, y, 400.0, 220.0],
                items: files.iter().map(|f| cut(&file_name(f), 360.0)).collect(),
                on: On::Always,
            },
            button(
                "addFiles",
                [424.0, y, 112.0, 28.0],
                t("pdfRound32.addFiles"),
                On::Always,
            ),
            button(
                "drop",
                [424.0, y + 36.0, 112.0, 28.0],
                t("pdfRound32.removeFile"),
                On::IfNot("row", 0),
            ),
        ]);
        y += 236.0;
        c.extend([
            label(16.0, y + 14.0, t("pdfRound32.folder")),
            edit("folder", [96.0, y, 320.0, 28.0], On::Always),
            button(
                "browse",
                [424.0, y, 112.0, 28.0],
                t("pdfIds25.browse"),
                On::Always,
            ),
            button(
                "ok",
                [352.0, y + 60.0, 88.0, 28.0],
                t("pdfIds25.sign"),
                On::Always,
            ),
            button(
                "cancel",
                [448.0, y + 60.0, 88.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
            label(16.0, y + 44.0, String::new()),
        ]);
        let mut f = Form::new(t("pdfRound32.filesTitle"), (WIDE, y + 104.0), c);
        f.set("folder", Val::Text(folder.to_owned()));
        f.set("row", Val::Pick(files.len().min(1)));
        f
    }

    fn relist_files32(&mut self) {
        let folder = match self.ids25.dlg.last() {
            Some((f, Dlg::Files32)) => f.text("folder"),
            _ => return,
        };
        let f = self.files_form32(&folder);
        if let Some(top) = self.ids25.dlg.last_mut() {
            top.0 = f;
        }
    }

    pub(super) fn files_button32(&mut self, id: &str) {
        match id {
            "addFiles" => {
                self.pick_file25("ids25.signfiles.pathlist", "pdfReader.pdfFiles", "*.pdf");
            }
            "browse" => self.pick_file25("ids25.signfolder.dirpath", "pdfRound32.folder", "*"),
            "drop" => {
                let k = self.ids25.dlg.last().map_or(0, |(f, _)| f.pick("row"));
                let files = &mut self.ids25.sign32.files;
                if k > 0 && k <= files.len() {
                    files.remove(k - 1);
                }
                self.relist_files32();
            }
            "ok" => self.sign_files32(),
            _ => {}
        }
    }

    /// A path the host picked for these dialogs: `true` when it was.
    pub(super) fn path_picked32(&mut self, purpose: &str, path: &Path) -> bool {
        let front = self.ids25.dlg.last_mut();
        match (purpose, front) {
            ("ids25.signfiles", Some((_, Dlg::Files32))) => {
                let files = &mut self.ids25.sign32.files;
                if !files.iter().any(|f| f == path) {
                    files.push(path.to_path_buf());
                }
                self.relist_files32();
            }
            ("ids25.signfolder", Some((f, Dlg::Files32))) => {
                f.set("folder", Val::Text(path.to_string_lossy().into_owned()));
            }
            ("ids25.lookpicture", Some((f, Dlg::Look32(_)))) => {
                f.set("picture", Val::Text(path.to_string_lossy().into_owned()));
                f.set("graphic", Val::Pick(2));
            }
            ("ids25.signfiles" | "ids25.signfolder" | "ids25.lookpicture", _) => {}
            _ => return false,
        }
        true
    }

    /// Sign every file of the list with the settings of the dialog under it.
    fn sign_files32(&mut self) {
        let n = self.ids25.dlg.len();
        let folder = PathBuf::from(
            self.ids25
                .dlg
                .last()
                .map(|(f, _)| f.text("folder").trim().trim_matches('"').to_owned())
                .unwrap_or_default(),
        );
        let files = self.ids25.sign32.files.clone();
        let wrong = if files.is_empty() {
            Some("pdfRound32.needFiles")
        } else if !folder.is_dir() {
            Some("pdfRound32.needFolder")
        } else {
            None
        };
        if let Some(k) = wrong {
            let s = self.t(k);
            return self.say25(&s);
        }
        let Some((f, Dlg::Sign(target, certify))) =
            n.checked_sub(2).and_then(|k| self.ids25.dlg.get_mut(k))
        else {
            return;
        };
        let password = f.take_secret("password");
        let (f, target, certify) = (f.clone(), target.clone(), *certify);
        let Some(id) = self.ids25.store.ids.get(f.pick("id")).cloned() else {
            wipe(password);
            let s = self.t("pdfIds25.noIds");
            return self.say25(&s);
        };
        let ready = self
            .key25(&id, password)
            .and_then(|key| Ok((key, self.words32(&f, certify)?)));
        let (key, words) = match ready {
            Ok(r) => r,
            Err(e) => {
                // The password is typed in the dialog underneath.
                self.pop25();
                return self.say25(&e);
            }
        };
        let tsa = f.text("tsa").trim().to_owned();
        let client = (!tsa.is_empty()).then(|| tsa_client(&tsa));
        let job = Job {
            key: key.as_ref(),
            target: &target,
            words: &words,
            tsa: client
                .as_ref()
                .map(|c| c as &dyn bo_sign::timestamp::TimestampClient),
        };
        let results: Vec<(String, Result<String, String>)> = files
            .iter()
            .map(|p| (file_name(p), self.sign_file32(p, &folder, &job)))
            .collect();
        self.keep32(&f);
        self.pop25();
        self.pop25();
        self.show_results32(&results, &folder);
    }

    /// Sign the file at `path`; the name of the new file in `folder`.
    fn sign_file32(&self, path: &Path, folder: &Path, job: &Job<'_>) -> Result<String, String> {
        // A large file is read where it is, piece by piece, and copied the same way.
        let doc = PdfDocument::open_file(path, bo_pdfread::standard_fonts(), "", true)?;
        let file = self.signable32(&doc)?;
        let signed = self.signed32(&doc, file, job)?;
        let stem = path
            .file_stem()
            .map_or_else(|| "document".into(), |s| s.to_string_lossy().into_owned());
        write_new(folder, &stem, &signed).map_err(|e| e.to_string())
    }

    fn show_results32(&mut self, results: &[(String, Result<String, String>)], folder: &Path) {
        let done = results.iter().filter(|r| r.1.is_ok()).count();
        let items = results
            .iter()
            .map(|(name, r)| match r {
                Ok(new) => cut(&format!("✓ {name} → {new}"), 490.0),
                Err(e) => cut(&format!("✗ {name}: {e}"), 490.0),
            })
            .collect();
        let count = [
            ("n", done.to_string()),
            ("total", results.len().to_string()),
        ];
        let c = vec![
            label(
                16.0,
                58.0,
                self.strings.fmt(
                    "pdfRound32.signedMany",
                    &[("n", &count[0].1), ("total", &count[1].1)],
                ),
            ),
            label(
                16.0,
                80.0,
                cut(
                    &self.strings.fmt(
                        "pdfRound32.savedIn",
                        &[("folder", &folder.to_string_lossy())],
                    ),
                    510.0,
                ),
            ),
            Ctl::ListBox {
                id: "row",
                r: [16.0, 100.0, 520.0, 220.0],
                items,
                on: On::Always,
            },
            button(
                "cancel",
                [448.0, 334.0, 88.0, 28.0],
                self.t("pdfIds25.close"),
                On::Always,
            ),
        ];
        let mut f = Form::new(self.t("pdfRound32.filesTitle"), (WIDE, 378.0), c);
        f.default = "cancel";
        self.push25(f, Dlg::Details);
    }

    // ---- Appearances ---------------------------------------------------------------------------

    /// The dialog of appearance `k`, or of a new one.
    pub(super) fn open_look32(&mut self, k: Option<usize>) {
        let t = |k: &str| self.t(k);
        let mut c = vec![
            label(16.0, 58.0, t("pdfRound32.lookName")),
            edit("title", [180.0, 44.0, 356.0, 28.0], On::Always),
            group(t("pdfRound32.graphic"), [16.0, 82.0, 520.0, 110.0]),
            radio("graphic", 0, 32.0, 110.0, t("pdfRound32.gNothing")),
            radio("graphic", 1, 32.0, 136.0, t("pdfRound32.gName")),
            radio("graphic", 2, 32.0, 164.0, t("pdfRound32.gPicture")),
            edit("picture", [130.0, 150.0, 282.0, 28.0], On::If("graphic", 2)),
            button(
                "browse",
                [420.0, 150.0, 100.0, 28.0],
                t("pdfIds25.browse"),
                On::Always,
            ),
            group(t("pdfRound32.lines"), [16.0, 202.0, 520.0, 90.0]),
        ];
        for (k, l) in LINES.into_iter().enumerate() {
            let x = 32.0 + 170.0 * (k % 3) as f32;
            let y = 230.0 + 26.0 * (k / 3) as f32;
            c.push(check(l, x, y, t(&format!("pdfRound32.l_{l}"))));
        }
        c.push(check("labels", 372.0, 256.0, t("pdfRound32.labels")));
        c.push(group(t("pdfRound32.preview"), [16.0, 304.0, 520.0, 164.0]));
        c.push(Ctl::Frame { r: SHOWN_LOOK });
        if k.is_some() {
            c.push(button(
                "delete",
                [16.0, 500.0, 88.0, 28.0],
                t("pdfIds25.delete"),
                On::Always,
            ));
        }
        c.extend([
            button(
                "ok",
                [352.0, 500.0, 88.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [448.0, 500.0, 88.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
            label(16.0, 484.0, String::new()),
        ]);
        let f = Form::new(t("pdfRound32.lookTitle"), (WIDE, 544.0), c).focused("title");
        let look = k
            .and_then(|k| self.ids25.store.looks.get(k).cloned())
            .unwrap_or_default();
        self.push25(f, Dlg::Look32(k));
        self.fill_look32(&look);
    }

    fn fill_look32(&mut self, look: &SignLook) {
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return;
        };
        f.set("title", Val::Text(look.name.clone()));
        let (k, picture) = match &look.graphic {
            Graphic::Nothing => (0, String::new()),
            Graphic::Name => (1, String::new()),
            Graphic::Picture(p) => (2, p.to_string_lossy().into_owned()),
        };
        f.set("graphic", Val::Pick(k));
        f.set("picture", Val::Text(picture));
        for (on, l) in look.lines.iter().zip(LINES) {
            f.set(l, Val::Pick(usize::from(*on)));
        }
        f.set("labels", Val::Pick(usize::from(look.labels)));
    }

    pub(super) fn look_button32(&mut self, k: Option<usize>, id: &str) {
        match id {
            "browse" => {
                self.pick_file25("ids25.lookpicture", "pdfSign.image", "*.png;*.jpg;*.jpeg");
            }
            "delete" => {
                self.pop25();
                self.change25(|s| {
                    if let Some(k) = k.filter(|k| *k < s.looks.len()) {
                        s.looks.remove(k);
                    }
                });
                self.sign_again32(None, Some(0));
            }
            "ok" => {
                let Some((f, _)) = self.ids25.dlg.last() else {
                    return;
                };
                let look = read_look(f);
                let taken = self
                    .ids25
                    .store
                    .looks
                    .iter()
                    .enumerate()
                    .any(|(i, l)| Some(i) != k && l.name == look.name);
                let wrong = if look.name.is_empty() {
                    Some(self.t("pdfRound32.needLook"))
                } else if taken {
                    Some(self.t("pdfRound32.lookTaken"))
                } else if let Graphic::Picture(p) = &look.graphic {
                    std::fs::read(p)
                        .map_err(|e| e.to_string())
                        .and_then(|b| bo_pdfread::picture_rgb(&b))
                        .err()
                        .map(|e| self.bad_picture32(&e))
                } else {
                    None
                };
                if let Some(s) = wrong {
                    return self.say25(&s);
                }
                self.pop25();
                let mut at = 0;
                self.change25(|s| {
                    at = k.filter(|k| *k < s.looks.len()).unwrap_or(s.looks.len());
                    if at < s.looks.len() {
                        s.looks[at] = look;
                    } else {
                        s.looks.push(look);
                    }
                });
                self.sign_again32(None, Some(BUILT_IN + at));
            }
            _ => {}
        }
    }

    // ---- Preview -------------------------------------------------------------------------------

    /// The appearance dialog `n` asks for, made again only when something changed.
    fn preview32(&mut self, n: usize) -> Option<(Preview, [f32; 4], [f32; 4], f32)> {
        let front = n + 1 == self.ids25.dlg.len();
        let (f, d) = self.ids25.dlg.get(n)?;
        // The appearance dialog stands over the Sign Document dialog.
        let (sign, target, look, shown) = match d {
            Dlg::Sign(t, _) if *t != Target::Invisible => {
                (f, t, self.look32(f.pick("look")), SHOWN)
            }
            Dlg::Look32(_) => match self.ids25.dlg.get(n.checked_sub(1)?)? {
                (s, Dlg::Sign(t, _)) => (s, t, read_look(f), SHOWN_LOOK),
                _ => return None,
            },
            _ => return None,
        };
        let (Target::Box(page, r) | Target::Field(_, page, r)) = target else {
            return None;
        };
        let user = self.view()?.doc().page_rect_to_user(*page, *r)?;
        let size = (user[2] - user[0], user[3] - user[1]);
        let cert = self.ids25.store.ids.get(sign.pick("id")).map(|d| &d.cert);
        let name = cert.map_or_else(|| self.t("pdfRound32.yourName"), |c| cert_name(c));
        let subject = cert
            .and_then(|c| certificate_info(c))
            .map_or_else(|| format!("CN={name}"), |i| i.subject);
        let reason = match sign.pick("reason") {
            0 => String::new(),
            k if k > REASONS => sign.text("other"),
            k => self.t(&format!("pdfRound32.reason{k}")),
        };
        let location = sign.text("location");
        let (frame, k) = (f.frame, f.frame[2] / f.size.0.max(1.0));
        let key = format!("{look:?}|{size:?}|{name}|{subject}|{reason}|{location}");
        let kept = |s: &Sign32| {
            let p = if front { &s.preview } else { &s.under33 };
            p.as_ref().filter(|p| p.0 == key).map(|p| p.1.clone())
        };
        if let Some(p) = kept(&self.ids25.sign32) {
            return Some((p, shown, frame, k));
        }
        let made = {
            let date = date_line(now_secs());
            let facts = Facts {
                name: &name,
                date: &date,
                reason: reason.trim(),
                location: location.trim(),
                subject: &subject,
            };
            let (big, lines) = self.look_text32(&look, &facts);
            make_preview(&look, size, &big, &lines).unwrap_or_else(|e| Preview {
                size,
                error: self.bad_picture32(&e),
                ..Preview::default()
            })
        };
        let s = &mut self.ids25.sign32;
        let place = if front {
            &mut s.preview
        } else {
            &mut s.under33
        };
        *place = Some((key, made.clone()));
        Some((made, shown, frame, k))
    }

    /// The preview, over dialog `n`.
    pub(super) fn paint_preview32(&mut self, p: &mut dyn Painter, n: usize) {
        // The open list of a box above the preview lies over it; the reasons open below it.
        let over = |f: &Form| {
            let open = f.list.and_then(|i| f.ctls.get(i));
            matches!(
                open,
                Some(Ctl::Combo {
                    id: "id" | "look",
                    ..
                })
            )
        };
        if self.ids25.dlg.get(n).is_some_and(|(f, _)| over(f)) {
            return;
        }
        let Some((look, shown, frame, k)) = self.preview32(n) else {
            return;
        };
        let area = [
            frame[0] + shown[0] * k + 8.0 * k,
            frame[1] + shown[1] * k + 8.0 * k,
            (shown[2] - 16.0) * k,
            (shown[3] - 16.0) * k,
        ];
        if !look.error.is_empty() {
            let style = TextStyle {
                size: (14.0 * k).round(),
                bold: false,
            };
            let text = cut(&look.error, shown[2] - 24.0);
            p.text(&text, area[0], area[1], style, Rgba(0xC0, 0, 0, 255));
            return;
        }
        look.paint(p, area);
    }

    // ---- Locked documents ----------------------------------------------------------------------

    /// An edit of a locked document was taken back: say so once, and show the page as it is.
    pub(crate) fn told_locked32(&mut self) {
        let refused = self.view_mut().is_some_and(|v| v.doc_mut().take_refused());
        if refused {
            self.extra.selected = None;
            self.document_changed();
            let line = self.t(if self.sealed32() {
                "pdfRound32.locked"
            } else {
                "pdfRights35.refused"
            });
            self.tell_text25(line);
        }
    }
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Write `<stem>-signed.pdf` into `folder`, numbered when there is one: no file is replaced.
fn write_new(folder: &Path, stem: &str, parts: &Parts) -> std::io::Result<String> {
    for k in 1..1000 {
        let name = if k == 1 {
            format!("{stem}-signed.pdf")
        } else {
            format!("{stem}-signed ({k}).pdf")
        };
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(folder.join(&name));
        match made {
            Ok(mut f) => {
                let done = parts.write_to(&mut f).and_then(|()| f.sync_all());
                drop(f);
                if done.is_err() {
                    // Half a file is of no use to anybody.
                    let _ = std::fs::remove_file(folder.join(&name));
                }
                return done.map(|()| name);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

fn read_look(f: &Form) -> SignLook {
    let picture = f.text("picture").trim().trim_matches('"').to_owned();
    SignLook {
        name: f.text("title").trim().to_owned(),
        graphic: match f.pick("graphic") {
            0 => Graphic::Nothing,
            2 => Graphic::Picture(PathBuf::from(picture)),
            _ => Graphic::Name,
        },
        lines: LINES.map(|l| f.pick(l) == 1),
        labels: f.pick("labels") == 1,
    }
}

fn make_preview(
    look: &SignLook,
    size: (f32, f32),
    big: &str,
    lines: &[String],
) -> Result<Preview, String> {
    let picture = match &look.graphic {
        Graphic::Picture(p) if p.as_os_str().is_empty() => None,
        Graphic::Picture(p) => Some(std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?),
        _ => None,
    };
    let made = bo_pdfread::signature_appearance(size.0, size.1, big, lines, picture.as_deref())?;
    let rgb = picture
        .map(|b| bo_pdfread::picture_rgb(&b))
        .transpose()?
        .map(|(w, h, px)| (w as usize, h as usize, px));
    Ok(Preview::read(&made.content, size, rgb))
}

impl Preview {
    /// Read an appearance made by `signature_appearance`: outlines filled one by one and one
    /// picture, in a box of `size` with y up.
    fn read(content: &[u8], size: (f32, f32), picture: Option<(usize, usize, Vec<u8>)>) -> Self {
        let mut out = Self {
            size,
            ..Self::default()
        };
        let h = size.1;
        let mut v: Vec<f32> = Vec::new();
        let mut path = Vec::new();
        let mut placed = None;
        for t in String::from_utf8_lossy(content).split_ascii_whitespace() {
            if let Ok(x) = t.parse::<f32>() {
                v.push(x);
                continue;
            }
            match (t, v.as_slice()) {
                ("m", &[x, y]) => path.push(PathSeg::M(x, h - y)),
                ("l", &[x, y]) => path.push(PathSeg::L(x, h - y)),
                ("c", &[a, b, c, d, x, y]) => {
                    path.push(PathSeg::C(a, h - b, c, h - d, x, h - y));
                }
                ("h", _) => path.push(PathSeg::Z),
                ("f", _) => out.paths.push(std::mem::take(&mut path)),
                ("cm", &[w, _, _, ph, x, y]) => placed = Some([x, h - y - ph, w, ph]),
                _ => {}
            }
            v.clear();
        }
        out.picture = placed
            .zip(picture)
            .map(|(r, (w, h, px))| (r, w, h, px))
            .filter(|p| p.3.len() >= p.1 * p.2 * 3 && p.1 > 0 && p.2 > 0);
        out
    }

    /// Draw it as large as fits `area`, centred, on white in a thin frame.
    fn paint(&self, p: &mut dyn Painter, area: [f32; 4]) {
        let (w, h) = (self.size.0.max(1.0), self.size.1.max(1.0));
        let k = (area[2] / w).min(area[3] / h);
        let (x0, y0) = (
            (area[0] + (area[2] - w * k) / 2.0).round(),
            (area[1] + (area[3] - h * k) / 2.0).round(),
        );
        p.raw_colours(true);
        let edge = Rgba(0xC8, 0xC8, 0xC8, 255);
        p.fill_rect(x0 - 1.0, y0 - 1.0, w * k + 2.0, h * k + 2.0, edge);
        p.fill_rect(x0, y0, w * k, h * k, Rgba(255, 255, 255, 255));
        if let Some((r, pw, ph, px)) = &self.picture {
            let to = [x0 + r[0] * k, y0 + r[1] * k, r[2] * k, r[3] * k];
            paint_pixels(p, to, (*pw, *ph), px);
        }
        let at = |x: f32, y: f32| (x0 + x * k, y0 + y * k);
        for path in &self.paths {
            let segs: Vec<PathSeg> = path
                .iter()
                .map(|s| match *s {
                    PathSeg::M(x, y) => {
                        let a = at(x, y);
                        PathSeg::M(a.0, a.1)
                    }
                    PathSeg::L(x, y) => {
                        let a = at(x, y);
                        PathSeg::L(a.0, a.1)
                    }
                    PathSeg::Q(a, b, x, y) => {
                        let (c, e) = (at(a, b), at(x, y));
                        PathSeg::Q(c.0, c.1, e.0, e.1)
                    }
                    PathSeg::C(a, b, c, d, x, y) => {
                        let (c1, c2, e) = (at(a, b), at(c, d), at(x, y));
                        PathSeg::C(c1.0, c1.1, c2.0, c2.1, e.0, e.1)
                    }
                    PathSeg::Z => PathSeg::Z,
                })
                .collect();
            if !segs.is_empty() {
                p.path(&segs, Some(Rgba(0, 0, 0, 255)), None);
            }
        }
        p.raw_colours(false);
    }
}

/// A small picture as runs of equal pixels: the dialogs' painters have no pictures of their own.
fn paint_pixels(p: &mut dyn Painter, r: [f32; 4], (w, h): (usize, usize), px: &[u8]) {
    let (cols, rows) = (
        r[2].round().max(1.0) as usize,
        r[3].round().max(1.0) as usize,
    );
    let colour = |x: usize, y: usize| {
        // The mean of the picture's pixels under this one, five bits a channel so runs are long.
        let (x0, x1) = (x * w / cols, ((x + 1) * w / cols).max(x * w / cols + 1));
        let (y0, y1) = (y * h / rows, ((y + 1) * h / rows).max(y * h / rows + 1));
        let mut sum = [0_u32; 4];
        let step = ((x1 - x0) / 4).max(1);
        for yy in (y0..y1.min(h)).step_by(((y1 - y0) / 4).max(1)) {
            for xx in (x0..x1.min(w)).step_by(step) {
                let at = (yy * w + xx) * 3;
                for (s, c) in sum.iter_mut().zip(&px[at..at + 3]) {
                    *s += u32::from(*c);
                }
                sum[3] += 1;
            }
        }
        let n = sum[3].max(1);
        let q = |s: u32| {
            let c = (s / n) as u8 >> 3;
            c << 3 | c >> 2
        };
        Rgba(q(sum[0]), q(sum[1]), q(sum[2]), 255)
    };
    let (left, top) = (r[0].round(), r[1].round());
    let white = Rgba(255, 255, 255, 255);
    for y in 0..rows {
        let mut from = 0;
        let mut now = colour(0, y);
        for x in 1..=cols {
            let next = (x < cols).then(|| colour(x, y));
            if next == Some(now) {
                continue;
            }
            if now != white {
                let run = (x - from) as f32;
                p.fill_rect(left + from as f32, top + y as f32, run, 1.0, now);
            }
            if let Some(n) = next {
                (from, now) = (x, n);
            }
        }
    }
}

#[cfg(test)]
#[path = "reader_sign32_tests.rs"]
mod tests;
