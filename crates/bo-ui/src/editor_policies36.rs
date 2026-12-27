//! Round 36: Secure Document › Security Policies — protection settings kept under a name and put
//! on a document with one click (laid out as the reference's Manage Security Policies, measured
//! at 125 %). A policy never holds a password: it says that one is needed, and applying it asks.
//! For certificates it holds the recipients' certificates, which are public.
use crate::editor_dlg8::FormWhat;
use crate::editor_dlg8b::{esc, presets_file, unesc};
use crate::editor_form8::{
    button, check, edit, group, label, label_on, radio, rlabel, Ctl, Form, On, Val,
};
use crate::editor_window::EditorWindow;
use crate::pdf_ids25::{hex, unhex};
use crate::reader_window::ids25::{date_line, now_secs, CertPlan, Recipient};
use bo_pdfread::Permissions;

/// The dialogs here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dlg36 {
    /// Manage Security Policies.
    Policies,
    /// Name, description and method of a policy.
    Name,
    /// What a password policy does.
    Password,
    /// More pages from the scanner (`editor_scan36`).
    Scan,
    /// Manage Scan Presets, and one of them (`editor_scan38`).
    Scans,
    ScanPreset,
    /// The size of a new picture, and the sheet to draw it on (`editor_draw38`).
    DrawSize,
    Draw,
    /// A shared review: where it goes, and the Tracker (`editor_review38`).
    Review,
    Tracker,
    /// The files to split (`editor_split38`).
    SplitFiles,
    /// Merge this layer into another, and what it is (`editor_layers36`).
    MergeLayer(usize),
    Layer(usize),
    /// A page of another file as a layer (`editor_import37`).
    Import,
    /// Recognize Text (of the files of a list), how far it is, and the doubtful words
    /// (`editor_ocr39`, `editor_suspect39`).
    Ocr(bool),
    OcrRun,
    Suspect,
    Suspects,
    /// Which types of attachments are opened (`editor_types36`).
    Types,
}

/// What a password policy does.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PasswordPlan {
    /// A password to open the file.
    pub open: bool,
    /// Restricted, and lifted with the permissions password.
    pub restrict: bool,
    pub allow: Permissions,
    /// As the Password Protection dialog counts them (0 AES-128, 1 AES-256, 2 RC4).
    pub cipher: usize,
    /// The metadata stay readable.
    pub plain: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Method {
    Password(PasswordPlan),
    Certificates(CertPlan),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Policy {
    pub name: String,
    pub note: String,
    /// When it was changed last (seconds since 1970).
    pub changed: u64,
    pub method: Method,
}

/// State of the module.
#[derive(Default)]
pub(crate) struct Policies36 {
    pub list: Vec<Policy>,
    loaded: bool,
    sel: usize,
    first: usize,
    /// The policy being made or changed, and its place in the list.
    draft: Option<(Option<usize>, Policy)>,
}

/// Rows of the list shown at once.
const ROWS: usize = 18;

fn bits(p: Permissions) -> String {
    [p.print, p.copy, p.modify, p.annotate, p.assemble]
        .iter()
        .map(|b| if *b { '1' } else { '0' })
        .collect()
}

fn from_bits(s: &str) -> Option<Permissions> {
    let b: Vec<bool> = s.chars().map(|c| c == '1').collect();
    let [print, copy, modify, annotate, assemble] = b[..] else {
        return None;
    };
    Some(Permissions {
        print,
        copy,
        modify,
        annotate,
        assemble,
    })
}

/// The file of the policies: a line each.
pub(crate) fn policies_text(list: &[Policy]) -> String {
    let flag = |b: bool| if b { "1" } else { "0" }.to_owned();
    let mut out = String::from("BluePolicies 1\n");
    for p in list {
        let mut f = vec![esc(&p.name), esc(&p.note), p.changed.to_string()];
        match &p.method {
            Method::Password(w) => f.extend([
                "password".into(),
                flag(w.open),
                flag(w.restrict),
                bits(w.allow),
                w.cipher.to_string(),
                flag(w.plain),
            ]),
            Method::Certificates(c) => {
                f.extend(["certificates".into(), flag(c.aes128), flag(c.plain)]);
                f.extend(c.to.iter().map(|r| {
                    let allow = r.allow.map_or_else(|| "all".to_owned(), bits);
                    format!("{allow}:{}", hex(&r.cert))
                }));
            }
        }
        out.push_str(&f.join("\t"));
        out.push('\n');
    }
    out
}

/// The policies of a file; lines that are not understood are left out.
pub(crate) fn parse_policies(text: &str) -> Vec<Policy> {
    let one = |line: &str| -> Option<Policy> {
        let f: Vec<&str> = line.split('\t').collect();
        let on = |i: usize| f.get(i).is_some_and(|s| *s == "1");
        let method = match *f.get(3)? {
            "password" => Method::Password(PasswordPlan {
                open: on(4),
                restrict: on(5),
                allow: from_bits(f.get(6)?)?,
                cipher: f.get(7)?.parse::<usize>().ok()?.min(2),
                plain: on(8),
            }),
            "certificates" => {
                let who = |s: &&str| {
                    let (allow, cert) = s.split_once(':')?;
                    Some(Recipient {
                        cert: unhex(cert)?,
                        // Rights that cannot be read never become all of them.
                        allow: if allow == "all" {
                            None
                        } else {
                            Some(from_bits(allow)?)
                        },
                    })
                };
                Method::Certificates(CertPlan {
                    aes128: on(4),
                    plain: on(5),
                    to: f.get(6..)?.iter().filter_map(who).collect(),
                })
            }
            _ => return None,
        };
        Some(Policy {
            name: unesc(f[0]),
            note: unesc(f[1]),
            changed: f[2].parse().ok()?,
            method,
        })
    };
    text.lines().skip(1).filter_map(one).collect()
}

fn file() -> Option<std::path::PathBuf> {
    presets_file().map(|f| f.with_file_name("editor-policies.txt"))
}

impl EditorWindow {
    fn load36(&mut self) {
        if !std::mem::replace(&mut self.policies36.loaded, true) {
            if let Some(text) = file().and_then(|f| std::fs::read_to_string(f).ok()) {
                self.policies36.list = parse_policies(&text);
            }
        }
    }

    fn store36(&mut self) {
        let Some(f) = file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(f, policies_text(&self.policies36.list)) {
            self.set_status(&e.to_string());
        }
    }

    /// Secure Document › Security Policies; also after the recipients of one were chosen.
    pub(crate) fn open_policies36(&mut self) {
        self.load36();
        if let Some(plan) = self.r.take_plan36() {
            self.keep_draft36(Method::Certificates(plan));
        }
        self.policies36.draft = None;
        self.show36();
    }

    /// The manager with the list as it is now.
    fn show36(&mut self) {
        let f = self.policies_form36();
        let what = FormWhat::D36(Dlg36::Policies);
        match self.form8.last_mut() {
            Some(top) if matches!(top.1, FormWhat::D36(Dlg36::Policies)) => top.0 = f,
            _ => self.form8.push((f, what)),
        }
    }

    fn policies_form36(&mut self) -> Form {
        let n = self.policies36.list.len();
        let p = &mut self.policies36;
        p.sel = p.sel.min(n.saturating_sub(1));
        if p.sel < p.first {
            p.first = p.sel;
        } else if p.sel >= p.first + ROWS {
            p.first = p.sel + 1 - ROWS;
        }
        let (sel, first) = (p.sel, p.first);
        let t = |k: &str| self.t(k);
        let some = if n == 0 { On::Never } else { On::Always };
        let open = if self.view().is_some() {
            some
        } else {
            On::Never
        };
        let rows = (self.policies36.list.iter().skip(first).take(ROWS))
            .map(|p| vec![p.name.clone()])
            .collect();
        let chosen = self.policies36.list.get(sel);
        let mut c = vec![
            label(16.0, 56.0, t("pdfPolicies36.policies")),
            Ctl::Table {
                r: [16.0, 72.0, 225.0, 519.0],
                cols: vec![(t("pdfIds25.name"), 225.0)],
                rows,
            },
            group(t("pdfPolicies36.properties"), [263.0, 55.0, 591.0, 535.0]),
            rlabel(413.0, 91.0, t("pdfPolicies36.method"), On::Always),
            rlabel(413.0, 127.0, t("pdfPolicies36.name"), On::Always),
            rlabel(413.0, 162.0, t("pdfPolicies36.note"), On::Always),
            group(t("pdfPolicies36.details"), [275.0, 264.0, 567.0, 314.0]),
            button(
                "apply",
                [16.0, 604.0, 225.0, 30.0],
                t("pdfPolicies36.apply"),
                open,
            ),
            button(
                "new",
                [311.0, 604.0, 92.0, 30.0],
                t("pdfPolicies36.new"),
                On::Always,
            ),
            button(
                "copy",
                [461.0, 604.0, 92.0, 30.0],
                t("pdfPolicies36.copy"),
                some,
            ),
            button(
                "remove",
                [611.0, 604.0, 92.0, 30.0],
                t("pdfIds25.delete"),
                some,
            ),
            button(
                "cancel",
                [761.0, 604.0, 92.0, 30.0],
                t("pdfIds25.close"),
                On::Always,
            ),
            button(
                "edit",
                [677.0, 538.0, 102.0, 28.0],
                t("pdfPolicies36.edit"),
                some,
            ),
        ];
        if let Some(p) = chosen {
            c.push(label(421.0, 91.0, self.method_name36(&p.method)));
            c.push(label(421.0, 127.0, p.name.clone()));
            for (k, line) in p.note.lines().take(4).enumerate() {
                c.push(label(421.0, 162.0 + 22.0 * k as f32, line.to_owned()));
            }
            for (k, (key, value)) in self.details36(p).into_iter().enumerate() {
                let y = 296.0 + 27.0 * k as f32;
                c.push(rlabel(445.0, y, t(key), On::Always));
                c.push(label_on(451.0, y, value, On::Always));
            }
        }
        let mut f = Form::new(t("pdfPolicies36.title"), (870.0, 650.0), c);
        if n > 0 {
            f.set("row", Val::Pick(sel - first));
        }
        f.default = "cancel";
        f
    }

    fn method_name36(&self, m: &Method) -> String {
        self.t(match m {
            Method::Password(_) => "pdfPolicies36.byPassword",
            Method::Certificates(_) => "pdfPolicies36.byCertificate",
        })
    }

    /// Lines of Details: caption, value.
    fn details36(&self, p: &Policy) -> Vec<(&'static str, String)> {
        let t = |k: &str| self.t(k);
        let needed = |b: bool| {
            t(if b {
                "pdfPolicies36.required"
            } else {
                "pdfPolicies36.notRequired"
            })
        };
        let may = |b: bool| {
            t(if b {
                "pdfEditor8.allowed"
            } else {
                "pdfEditor8.notAllowed"
            })
        };
        let plain = match &p.method {
            Method::Password(w) => w.plain && w.cipher != 2,
            Method::Certificates(c) => c.plain,
        };
        let mut out = vec![
            (
                "pdfPolicies36.parts",
                t(if plain {
                    "pdfPolicies36.allButMetadata"
                } else {
                    "pdfPolicies36.everything"
                }),
            ),
            ("pdfPolicies36.changed", date_line(p.changed)),
        ];
        match &p.method {
            Method::Password(w) => {
                let a = if w.restrict {
                    w.allow
                } else {
                    Permissions::default()
                };
                let changes = if a.modify {
                    "pdfEditor8.anyChanges"
                } else if a.annotate {
                    "pdfEditor8.commentsOnly"
                } else {
                    "pdfEditor8.none"
                };
                let cipher = ["pdfEditor8.aes128", "pdfEditor8.aes256", "pdfEditor8.rc4"];
                out.extend([
                    ("pdfEditor8.algorithm", t(cipher[w.cipher.min(2)])),
                    ("pdfEditor8.printing", may(a.print)),
                    ("pdfEditor8.copying", may(a.copy)),
                    ("pdfEditor8.changes", t(changes)),
                    ("pdfPolicies36.openPassword", needed(w.open)),
                    ("pdfPolicies36.ownerPassword", needed(w.restrict)),
                ]);
            }
            Method::Certificates(c) => {
                let cipher = if c.aes128 {
                    "pdfEditor8.aes128"
                } else {
                    "pdfEditor8.aes256"
                };
                out.push(("pdfEditor8.algorithm", t(cipher)));
                out.push(("pdfPolicies36.recipients", c.to.len().to_string()));
            }
        }
        out
    }

    /// Name, description and method of the draft.
    fn open_name36(&mut self) {
        let Some((at, p)) = &self.policies36.draft else {
            return;
        };
        let t = |k: &str| self.t(k);
        let title = t(if at.is_some() {
            "pdfPolicies36.editTitle"
        } else {
            "pdfPolicies36.newTitle"
        });
        let method = usize::from(matches!(p.method, Method::Certificates(_)));
        let mut c = vec![
            rlabel(150.0, 69.0, t("pdfPolicies36.name"), On::Always),
            edit("name", [158.0, 55.0, 422.0, 28.0], On::Always),
            rlabel(150.0, 107.0, t("pdfPolicies36.note"), On::Always),
            Ctl::Edit {
                id: "note",
                r: [158.0, 93.0, 422.0, 98.0],
                multi: true,
                on: On::Always,
            },
            rlabel(150.0, 217.0, t("pdfPolicies36.method"), On::Always),
            radio("method", 0, 158.0, 217.0, t("pdfPolicies36.byPassword")),
            radio("method", 1, 158.0, 247.0, t("pdfPolicies36.byCertificate")),
            label(24.0, 283.0, t("pdfPolicies36.noPasswords")),
        ];
        c.extend(self.ok_cancel(312.0, 389.0));
        let f = Form::new(title, (600.0, 356.0), c)
            .with("name", Val::Text(p.name.clone()))
            .with("note", Val::Text(p.note.clone()))
            .with("method", Val::Pick(method))
            .focused("name");
        self.form8.push((f, FormWhat::D36(Dlg36::Name)));
    }

    /// What the draft, a password policy, does.
    fn open_plan36(&mut self) {
        let Some((_, p)) = &self.policies36.draft else {
            return;
        };
        let w = match &p.method {
            Method::Password(w) => w.clone(),
            Method::Certificates(_) => PasswordPlan {
                open: true,
                restrict: false,
                allow: Permissions::default(),
                cipher: 1,
                plain: false,
            },
        };
        let t = |k: &str| self.t(k);
        let on = On::If("restrictOn", 1);
        let mut c = vec![
            check("openOn", 24.0, 62.0, t("pdfPolicies36.needOpen")),
            check("restrictOn", 24.0, 96.0, t("pdfPolicies36.needOwner")),
        ];
        for (k, (id, key)) in [
            ("print", "pdfEditor.allowPrint"),
            ("copy", "pdfEditor.allowCopy"),
            ("modify", "pdfEditor.allowModify"),
            ("annot", "pdfEditor.allowComments"),
        ]
        .into_iter()
        .enumerate()
        {
            c.push(Ctl::Check {
                id,
                x: 48.0,
                y: 130.0 + 30.0 * k as f32,
                label: t(key),
                on,
            });
        }
        c.extend([
            group(t("pdfEditor8.encryptSettings"), [17.0, 250.0, 626.0, 94.0]),
            label(28.0, 285.0, t("pdfEditor8.algorithm")),
            radio("alg", 0, 192.0, 285.0, t("pdfEditor8.aes128")),
            radio("alg", 1, 337.0, 285.0, t("pdfEditor8.aes256")),
            radio("alg", 2, 482.0, 285.0, t("pdfEditor8.rc4")),
            Ctl::Check {
                id: "meta",
                x: 28.0,
                y: 319.0,
                label: t("pdfEditor8.noMetadata"),
                on: On::IfNot("alg", 2),
            },
            button(
                "ok",
                [452.0, 360.0, 91.0, 28.0],
                t("pdfReader.ok"),
                On::Either("openOn", 1, "restrictOn", 1),
            ),
            button(
                "cancel",
                [552.0, 360.0, 91.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ]);
        let tick = |b: bool| Val::Pick(usize::from(b));
        let f = Form::new(t("pdfPolicies36.byPassword"), (660.0, 406.0), c)
            .with("openOn", tick(w.open))
            .with("restrictOn", tick(w.restrict))
            .with("print", tick(w.allow.print))
            .with("copy", tick(w.allow.copy))
            .with("modify", tick(w.allow.modify))
            .with("annot", tick(w.allow.annotate))
            .with("alg", Val::Pick(w.cipher))
            .with("meta", tick(w.plain));
        self.form8.push((f, FormWhat::D36(Dlg36::Password)));
    }

    /// The draft does `method`: into the list with it.
    fn keep_draft36(&mut self, method: Method) {
        let Some((at, mut p)) = self.policies36.draft.take() else {
            return;
        };
        p.method = method;
        p.changed = now_secs();
        let l = &mut self.policies36.list;
        self.policies36.sel = if let Some(i) = at.filter(|i| *i < l.len()) {
            l[i] = p;
            i
        } else {
            l.push(p);
            l.len() - 1
        };
        self.store36();
    }

    /// Save the settings as a new policy, of the Password Protection dialog.
    pub(crate) fn add_policy36(&mut self, f: &Form, allow: Permissions) {
        self.load36();
        let method = Method::Password(PasswordPlan {
            open: f.pick("openOn") == 1,
            restrict: f.pick("restrictOn") == 1,
            allow,
            cipher: f.pick("alg"),
            plain: f.pick("meta") == 1,
        });
        let same = |p: &Policy| p.method == method;
        if self.policies36.list.iter().any(same) {
            return;
        }
        let p = Policy {
            name: self.free_name36(&self.t("pdfPolicies36.newName")),
            note: String::new(),
            changed: 0,
            method: method.clone(),
        };
        self.policies36.draft = Some((None, p));
        self.keep_draft36(method);
    }

    /// A name nothing in the list has.
    fn free_name36(&self, base: &str) -> String {
        let taken = |s: &str| self.policies36.list.iter().any(|p| p.name == s);
        let mut name = base.to_owned();
        let mut k = 2;
        while taken(&name) {
            name = format!("{base} ({k})");
            k += 1;
        }
        name
    }

    /// Buttons of these dialogs; false when another one is on top.
    pub(crate) fn d36_button(&mut self, id: &str) -> bool {
        let Some((f, FormWhat::D36(what))) = self.form8.last() else {
            return false;
        };
        let (what, row) = (*what, f.pick("row"));
        match (what, id) {
            (Dlg36::Policies, "row") => {
                let at = self.policies36.first + row;
                if at < self.policies36.list.len() {
                    self.policies36.sel = at;
                }
                self.show36();
            }
            (Dlg36::Policies, "new") => {
                let name = self.free_name36(&self.t("pdfPolicies36.newName"));
                let method = Method::Password(PasswordPlan {
                    open: true,
                    restrict: false,
                    allow: Permissions::default(),
                    cipher: 1,
                    plain: false,
                });
                let p = Policy {
                    name,
                    note: String::new(),
                    changed: 0,
                    method,
                };
                self.policies36.draft = Some((None, p));
                self.open_name36();
            }
            (Dlg36::Policies, "edit") => {
                let at = self.policies36.sel;
                if let Some(p) = self.policies36.list.get(at).cloned() {
                    self.policies36.draft = Some((Some(at), p));
                    self.open_name36();
                }
            }
            (Dlg36::Policies, "copy") => {
                if let Some(mut p) = self.policies36.list.get(self.policies36.sel).cloned() {
                    p.name = self.free_name36(&p.name);
                    let method = p.method.clone();
                    self.policies36.draft = Some((None, p));
                    self.keep_draft36(method);
                    self.show36();
                }
            }
            (Dlg36::Policies, "remove") => {
                if self.policies36.sel < self.policies36.list.len() {
                    self.policies36.list.remove(self.policies36.sel);
                    self.store36();
                }
                self.show36();
            }
            (Dlg36::Policies, "apply") => {
                self.form8.pop();
                // As a command: it may take the permissions password first.
                self.r.push_command36("prot.policyApply");
            }
            (Dlg36::Name, "ok") => self.name_ok36(),
            (Dlg36::Password, "ok") => self.plan_ok36(),
            (Dlg36::Scan, _) => self.scan36_button(id),
            (Dlg36::Scans, _) => self.manage38_button(id, row),
            (Dlg36::ScanPreset, _) => self.preset38_button(id),
            (Dlg36::DrawSize | Dlg36::Draw, _) => self.draw38_button(what, id),
            (Dlg36::Review, _) => self.review38_button(id),
            (Dlg36::Ocr(files), _) => self.ocr39_button(id, files),
            (Dlg36::OcrRun, "cancel") => self.stop39(),
            (Dlg36::Suspect, _) => self.suspect39_button(id, false),
            (Dlg36::Suspects, _) => self.suspect39_button(id, true),
            (Dlg36::SplitFiles, _) => self.files38_button(id),
            (Dlg36::Tracker, _) => self.tracker38_button(id, row),
            (Dlg36::MergeLayer(_) | Dlg36::Layer(_), "ok") => self.layers36_ok(what),
            (Dlg36::Import, "browse" | "ok" | "cancel") => self.import37_button(id),
            (Dlg36::Types, "ask" | "always" | "never" | "add" | "remove") => {
                self.types36_button(id);
            }
            (_, "cancel") => {
                self.form8.pop();
                if matches!(what, Dlg36::Name | Dlg36::Password) {
                    self.policies36.draft = None;
                }
            }
            _ => {}
        }
        true
    }

    fn name_ok36(&mut self) {
        let Some((f, _)) = self.form8.last() else {
            return;
        };
        let name = f.text("name").trim().to_owned();
        let (note, cert) = (f.text("note"), f.pick("method") == 1);
        if name.is_empty() {
            return;
        }
        self.form8.pop();
        let Some((_, p)) = &mut self.policies36.draft else {
            return;
        };
        p.name = name;
        p.note = note;
        if !cert {
            return self.open_plan36();
        }
        let plan = match &p.method {
            Method::Certificates(c) => Some(c.clone()),
            Method::Password(_) => None,
        };
        // The recipients are chosen in the dialog of Certificate Protection, which stands under
        // this one: the manager comes back when it closes.
        self.form8.pop();
        self.r.open_plan36(plan);
    }

    fn plan_ok36(&mut self) {
        let Some((f, _)) = self.form8.pop() else {
            return;
        };
        let on = |id: &str| f.pick(id) == 1;
        self.keep_draft36(Method::Password(PasswordPlan {
            open: on("openOn"),
            restrict: on("restrictOn"),
            allow: Permissions {
                print: on("print"),
                copy: on("copy"),
                modify: on("modify"),
                annotate: on("annot"),
                assemble: false,
            },
            cipher: f.pick("alg"),
            plain: on("meta"),
        }));
        self.show36();
    }

    /// Put the chosen policy on the document: the dialog of its method with everything set, for
    /// the passwords or a last look at the recipients.
    pub(crate) fn apply_policy36(&mut self) {
        let Some(p) = self.policies36.list.get(self.policies36.sel).cloned() else {
            return;
        };
        match p.method {
            Method::Password(w) => {
                let a = w.allow;
                self.perm8 = (a.print, a.copy, a.modify, a.annotate);
                self.open_password();
                if let Some((f, _)) = self.form8.last_mut() {
                    let tick = |b: bool| Val::Pick(usize::from(b));
                    f.set("openOn", tick(w.open));
                    f.set("restrictOn", tick(w.restrict));
                    f.set("alg", Val::Pick(w.cipher));
                    f.set("meta", tick(w.plain));
                    f.set("policy", Val::Pick(0));
                }
            }
            Method::Certificates(c) => self.r.open_apply36(c),
        }
    }
}

#[cfg(test)]
#[path = "editor_policies36_tests.rs"]
mod tests;
