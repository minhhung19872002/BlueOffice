//! Round 36 (a child of `ids25`): Secure Document › Certificate Protection — who may open the
//! file, and what each of them may do — and opening such a file with a digital ID. The seed of
//! the file's key comes from the operating system and leaves this module only inside the
//! envelopes; passwords and what an envelope had in it are wiped after use.
use super::{
    button, cert_name, certificate_info, check, cut, date_line, edit, label, now_secs, signer,
    wipe, Ctl, DigitalId, Dlg, Form, On, ReaderRequest, ReaderWindow, Source, Val,
};
use crate::editor_form8::{group, label_on, radio};
use bo_pdfread::{Cipher, PdfDocument, Permissions};
use bo_sign::envelope;
use std::path::Path;

/// Recipients shown at once.
pub(super) const ROWS: usize = 5;
/// What a recipient may do: value, text.
const TICKS: [(&str, &str); 4] = [
    ("print", "pdfEditor.allowPrint"),
    ("copy", "pdfEditor.allowCopy"),
    ("modify", "pdfEditor.allowModify"),
    ("annot", "pdfEditor.allowComments"),
];

/// Somebody who may open the file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Recipient {
    /// The certificate (DER).
    pub cert: Vec<u8>,
    /// What they may do (`None`: everything, and change the protection).
    pub allow: Option<Permissions>,
}

/// The choices of the dialog, as a security policy keeps them.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct CertPlan {
    pub to: Vec<Recipient>,
    pub aes128: bool,
    /// The metadata stay readable.
    pub plain: bool,
}

/// What Certificate Protection does to the document ([`ReaderWindow::take_ready36`]).
pub(crate) struct Ready36 {
    pub seed: [u8; 20],
    pub envelopes: Vec<Vec<u8>>,
    pub cipher: Cipher,
    pub metadata: bool,
}

/// One envelope for all who may do the same.
fn seal(to: &[Recipient], seed: &[u8; 20]) -> bo_sign::Result<Vec<Vec<u8>>> {
    let mut groups: Vec<(Option<Permissions>, Vec<Vec<u8>>)> = Vec::new();
    for r in to {
        match groups.iter_mut().find(|g| g.0 == r.allow) {
            Some(g) => g.1.push(r.cert.clone()),
            None => groups.push((r.allow, vec![r.cert.clone()])),
        }
    }
    let one = |(allow, certs): (Option<Permissions>, Vec<Vec<u8>>)| {
        let mut content = bo_pdfread::certificate_secret(seed, allow);
        let sealed = envelope::seal(&content, &certs);
        content.fill(0);
        std::hint::black_box(&content);
        sealed
    };
    groups.into_iter().map(one).collect()
}

impl ReaderWindow {
    /// Secure Document › Certificate Protection; the user's own certificate is in the list.
    pub(crate) fn open_certify36(&mut self) {
        self.reload25();
        self.ids25.first = 0;
        self.ids25.planning36 = false;
        let now = now_secs();
        let own = self.ids25.store.ids.iter().find(|i| {
            envelope::can_receive(&i.cert)
                && certificate_info(&i.cert).is_some_and(|c| now <= c.not_after)
        });
        let to: Vec<Recipient> = own
            .map(|i| Recipient {
                cert: i.cert.clone(),
                allow: None,
            })
            .into_iter()
            .collect();
        let f = self.cert_form36(&to, 0);
        self.push25(f, Dlg::Cert36(to, 0));
    }

    /// The same dialog for a security policy: OK keeps the choices ([`Self::take_plan36`]).
    pub(crate) fn open_plan36(&mut self, plan: Option<CertPlan>) {
        match plan {
            Some(p) => self.open_apply36(p),
            None => self.open_certify36(),
        }
        self.ids25.planning36 = true;
    }

    /// The dialog filled in from a policy. Certificates that expired since are left out.
    pub(crate) fn open_apply36(&mut self, plan: CertPlan) {
        self.reload25();
        self.ids25.first = 0;
        self.ids25.planning36 = false;
        let (n, now) = (plan.to.len(), now_secs());
        let mut to = plan.to;
        to.retain(|r| {
            envelope::can_receive(&r.cert)
                && certificate_info(&r.cert).is_some_and(|c| now <= c.not_after)
        });
        let left = to.len() < n;
        let mut f = self.cert_form36(&to, 0);
        f.set("alg", Val::Pick(usize::from(plan.aes128)));
        f.set("meta", Val::Pick(usize::from(plan.plain)));
        self.push25(f, Dlg::Cert36(to, 0));
        if left {
            let s = self.t("pdfCert36.left");
            self.say25(&s);
        }
    }

    /// The choices made for a policy, once.
    pub(crate) fn take_plan36(&mut self) -> Option<CertPlan> {
        self.ids25.plan36.take()
    }

    /// Run `cmd` as if it was chosen in a menu.
    pub(crate) fn push_command36(&mut self, cmd: &str) {
        self.requests.push(ReaderRequest::Command(cmd.into()));
    }

    fn cert_form36(&self, to: &[Recipient], sel: usize) -> Form {
        let t = |k: &str| self.t(k);
        let first = self.ids25.first;
        let rows = (to.iter().skip(first).take(ROWS))
            .map(|r| {
                let i = certificate_info(&r.cert);
                let issuer = i
                    .as_ref()
                    .map_or_else(String::new, |i| super::common_name(&i.issuer));
                vec![
                    cut(&cert_name(&r.cert), 190.0),
                    cut(&issuer, 170.0),
                    i.map_or_else(String::new, |i| date_line(i.not_after)),
                ]
            })
            .collect();
        let some = if to.is_empty() { On::Never } else { On::Always };
        let each = if to.is_empty() {
            On::Never
        } else {
            On::IfNot("full", 1)
        };
        let mut c = vec![
            group(t("pdfCert36.recipients"), [17.0, 55.0, 766.0, 224.0]),
            Ctl::Table {
                r: [28.0, 84.0, 590.0, 180.0],
                cols: vec![
                    (t("pdfIds25.name"), 204.0),
                    (t("pdfIds25.issuedBy"), 184.0),
                    (t("pdfIds25.expired"), 202.0),
                ],
                rows,
            },
            button(
                "mine",
                [630.0, 84.0, 142.0, 28.0],
                t("pdfCert36.mine"),
                On::Always,
            ),
            button(
                "file",
                [630.0, 120.0, 142.0, 28.0],
                t("pdfCert36.file"),
                On::Always,
            ),
            button(
                "details",
                [630.0, 156.0, 142.0, 28.0],
                t("pdfIds25.view"),
                some,
            ),
            button(
                "remove",
                [630.0, 192.0, 142.0, 28.0],
                t("pdfIds25.delete"),
                some,
            ),
            group(t("pdfCert36.permissions"), [17.0, 295.0, 766.0, 190.0]),
            Ctl::Check {
                id: "full",
                x: 28.0,
                y: 330.0,
                label: t("pdfCert36.full"),
                on: some,
            },
        ];
        for (k, (id, key)) in TICKS.into_iter().enumerate() {
            c.push(Ctl::Check {
                id,
                x: 48.0,
                y: 362.0 + 30.0 * k as f32,
                label: t(key),
                on: each,
            });
        }
        c.extend([
            group(t("pdfEditor8.encryptSettings"), [17.0, 501.0, 766.0, 96.0]),
            label(28.0, 536.0, t("pdfEditor8.algorithm")),
            radio("alg", 0, 250.0, 536.0, t("pdfEditor8.aes256")),
            radio("alg", 1, 430.0, 536.0, t("pdfEditor8.aes128")),
            check("meta", 28.0, 570.0, t("pdfEditor8.noMetadata")),
            button("ok", [592.0, 634.0, 91.0, 28.0], t("pdfReader.ok"), some),
            button(
                "cancel",
                [692.0, 634.0, 91.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ]);
        if to.is_empty() {
            c.push(label_on(40.0, 130.0, t("pdfCert36.nobody"), On::Always));
        }
        // `say25` writes into the last label.
        c.push(label(24.0, 616.0, String::new()));
        let mut f = Form::new(t("pdfCert36.title"), (800.0, 678.0), c).with("alg", Val::Pick(0));
        if let Some(r) = to.get(sel) {
            let a = r.allow.unwrap_or_default();
            let tick = |on: bool| Val::Pick(usize::from(on));
            f.set("row", Val::Pick(sel.saturating_sub(first)));
            f.set("full", tick(r.allow.is_none()));
            for (id, on) in ["print", "copy", "modify", "annot"]
                .into_iter()
                .zip([a.print, a.copy, a.modify, a.annotate])
            {
                f.set(id, tick(on));
            }
        }
        f
    }

    /// The recipients with the ticks of the one shown, and which one that is.
    fn recipients36(&self) -> Option<(Vec<Recipient>, usize)> {
        let (f, Dlg::Cert36(to, sel)) = self.ids25.dlg.last()? else {
            return None;
        };
        let (mut to, on) = (to.clone(), |id: &str| f.pick(id) == 1);
        if let Some(r) = to.get_mut(*sel) {
            r.allow = (!on("full")).then(|| Permissions {
                print: on("print"),
                copy: on("copy"),
                modify: on("modify"),
                annotate: on("annot"),
                assemble: on("modify"),
            });
        }
        Some((to, *sel))
    }

    /// Put the dialog together again with recipient `sel` chosen.
    pub(super) fn cert_again36(&mut self, to: Vec<Recipient>, sel: usize) {
        let sel = self.keep_row25(sel, to.len(), ROWS);
        let mut new = self.cert_form36(&to, sel);
        if let Some((f, d)) = self.ids25.dlg.last_mut() {
            for id in ["alg", "meta"] {
                new.set(id, Val::Pick(f.pick(id)));
            }
            *f = new;
            *d = Dlg::Cert36(to, sel);
        }
    }

    /// Row `sel` of the list was chosen.
    pub(super) fn cert_row36(&mut self, sel: usize) {
        if let Some((to, _)) = self.recipients36() {
            self.cert_again36(to, sel);
        }
    }

    /// How many recipients the front dialog has.
    pub(super) fn cert_count36(&self) -> Option<usize> {
        match self.ids25.dlg.last() {
            Some((_, Dlg::Cert36(to, _))) => Some(to.len()),
            _ => None,
        }
    }

    /// Certificates for the list, picked in a file or among the digital IDs.
    pub(super) fn add_recipients36(&mut self, certs: Vec<Vec<u8>>) {
        let Some((mut to, sel)) = self.recipients36() else {
            return;
        };
        let (before, now, mut left) = (to.len(), now_secs(), certs.is_empty());
        for cert in certs {
            let valid = certificate_info(&cert).is_some_and(|c| now <= c.not_after);
            if !valid || !envelope::can_receive(&cert) || to.iter().any(|r| r.cert == cert) {
                left = true;
                continue;
            }
            let own = self.ids25.store.ids.iter().any(|i| i.cert == cert);
            let allow = (!own).then(Permissions::default);
            to.push(Recipient { cert, allow });
        }
        let sel = if to.len() > before { to.len() - 1 } else { sel };
        self.cert_again36(to, sel);
        if left {
            let s = self.t("pdfCert36.left");
            self.say25(&s);
        }
    }

    /// Button `id` of one of the dialogs here.
    pub(super) fn press36(&mut self, what: Dlg, id: &'static str) {
        match (what, id) {
            (Dlg::Cert36(..), "row") => self.cert_row36(self.chosen25()),
            (Dlg::Cert36(..), "mine") => {
                let Some((to, _)) = self.recipients36() else {
                    return;
                };
                let new = |i: &&DigitalId| {
                    envelope::can_receive(&i.cert) && to.iter().all(|r| r.cert != i.cert)
                };
                let certs: Vec<Vec<u8>> = (self.ids25.store.ids.iter())
                    .filter(new)
                    .map(|i| i.cert.clone())
                    .collect();
                if certs.is_empty() {
                    return self.tell25("pdfCert36.noMore");
                }
                let items = certs.iter().map(|c| vec![cut(&cert_name(c), 420.0)]);
                let c = vec![
                    Ctl::Table {
                        r: [24.0, 55.0, 460.0, 260.0],
                        cols: vec![(self.t("pdfIds25.name"), 460.0)],
                        rows: items.collect(),
                    },
                    button(
                        "ok",
                        [294.0, 330.0, 91.0, 28.0],
                        self.t("pdfReader.ok"),
                        On::Always,
                    ),
                    button(
                        "cancel",
                        [393.0, 330.0, 91.0, 28.0],
                        self.t("pdfReader.cancel"),
                        On::Always,
                    ),
                ];
                let f =
                    Form::new(self.t("pdfIds25.ids"), (508.0, 376.0), c).with("row", Val::Pick(0));
                self.push25(f, Dlg::CertPick36(certs));
            }
            (Dlg::CertPick36(certs), "ok") => {
                let k = self.ids25.dlg.last().map_or(0, |(f, _)| f.pick("row"));
                self.pop25();
                self.add_recipients36(certs.get(k).cloned().into_iter().collect());
            }
            (Dlg::Cert36(..), "file") => self.pick_file25(
                "cert36.file",
                "pdfCert36.certificates",
                "*.cer;*.crt;*.der;*.pem;*.p7b;*.p7c",
            ),
            (Dlg::Cert36(to, sel), "details") => {
                if let Some(r) = to.get(sel) {
                    self.details25(&r.cert);
                }
            }
            (Dlg::Cert36(..), "remove") => {
                if let Some((mut to, sel)) = self.recipients36() {
                    if sel < to.len() {
                        to.remove(sel);
                    }
                    self.cert_again36(to, sel);
                }
            }
            (Dlg::Cert36(..), "ok") => {
                let Some((to, _)) = self.recipients36() else {
                    return;
                };
                let ids = &self.ids25.store.ids;
                let mine = |r: &Recipient| ids.iter().any(|i| i.cert == r.cert);
                if to.iter().any(mine) {
                    return self.ready36();
                }
                let mut f = Self::lines_form25(
                    self.t("pdfCert36.title"),
                    &[self.t("pdfCert36.notMine")],
                    Vec::new(),
                    &[
                        ("yes", self.t("pdfCert36.goOn")),
                        ("cancel", self.t("pdfReader.cancel")),
                    ],
                );
                f.default = "cancel";
                self.push25(f, Dlg::CertWarn36);
            }
            (Dlg::CertWarn36, "yes") => {
                self.pop25();
                self.ready36();
            }
            (Dlg::CertOpen36(path, envelopes, own), "ok") => {
                let Some((f, _)) = self.ids25.dlg.last_mut() else {
                    return;
                };
                let password = f.take_secret("password");
                match self.unseal36(&envelopes, &own, password) {
                    Ok(password) => {
                        self.pop25();
                        self.requests
                            .push(ReaderRequest::OpenWithPassword { path, password });
                    }
                    Err(e) => self.say25(&e),
                }
            }
            _ => {}
        }
    }

    /// The envelopes are made and the document can be protected.
    fn ready36(&mut self) {
        let Some((to, _)) = self.recipients36() else {
            return;
        };
        let (alg, meta) =
            (self.ids25.dlg.last()).map_or((0, 0), |(f, _)| (f.pick("alg"), f.pick("meta")));
        if self.ids25.planning36 {
            self.ids25.plan36 = Some(CertPlan {
                to,
                aes128: alg == 1,
                plain: meta == 1,
            });
            self.pop25();
            return;
        }
        let made = envelope::random::<20>().and_then(|seed| Ok((seed, seal(&to, &seed)?)));
        match made {
            Ok((seed, envelopes)) => {
                self.pop25();
                self.ids25.ready36 = Some(Ready36 {
                    seed,
                    envelopes,
                    cipher: if alg == 1 {
                        Cipher::Aes128
                    } else {
                        Cipher::Aes256
                    },
                    metadata: meta != 1,
                });
                let apply = "prot.certApply".into();
                self.requests.push(ReaderRequest::Command(apply));
            }
            Err(e) => self.say25(&e.to_string()),
        }
    }

    /// What the dialog made, once.
    pub(crate) fn take_ready36(&mut self) -> Option<Ready36> {
        self.ids25.ready36.take()
    }

    /// When the file at `path` is protected for certificates: ask for the digital ID that opens
    /// it, or say that there is none. False for other files.
    pub(crate) fn certified36(&mut self, path: &Path) -> bool {
        let envelopes = PdfDocument::envelopes(path);
        if envelopes.is_empty() {
            return false;
        }
        self.reload25();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let line = self.strings.fmt("pdfCert36.locked", &[("name", &name)]);
        let fits = |i: &&DigitalId| {
            let to = |e: &Vec<u8>| envelope::addressed_to(e, &i.cert);
            envelopes.iter().any(to)
        };
        let own = self.ids25.store.ids.iter().find(fits).cloned();
        let Some(own) = own else {
            let mut f = Self::lines_form25(
                self.t("pdfCert36.openTitle"),
                &[line, self.t("pdfCert36.noId")],
                Vec::new(),
                &[("cancel", self.t("pdfReader.ok"))],
            );
            f.default = "cancel";
            self.push25(f, Dlg::Details);
            return true;
        };
        let t = |k: &str| self.t(k);
        let who = format!("{}: {}", t("pdfCert36.with"), cert_name(&own.cert));
        let c = vec![
            label(24.0, 62.0, cut(&line, 520.0)),
            label(24.0, 92.0, cut(&who, 520.0)),
            label(24.0, 128.0, t("pdfIds25.filePassword")),
            edit("password", [190.0, 114.0, 350.0, 28.0], On::Always),
            button(
                "ok",
                [350.0, 192.0, 91.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [449.0, 192.0, 91.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
            label(24.0, 164.0, String::new()),
        ];
        let mut f = Form::new(t("pdfCert36.openTitle"), (564.0, 238.0), c).focused("password");
        f.secret = vec!["password"];
        self.push25(f, Dlg::CertOpen36(path.to_path_buf(), envelopes, own));
        true
    }

    /// What opens the file, from its envelope for `own`. An ID that expired still opens what was
    /// made for it.
    fn unseal36(
        &self,
        envelopes: &[Vec<u8>],
        own: &DigitalId,
        password: String,
    ) -> Result<String, String> {
        if matches!(&own.source, Source::File(p) if !p.is_file()) {
            wipe(password);
            return Err(self.t("pdfIds25.fileGone"));
        }
        let key = signer(own, &password);
        wipe(password);
        let key = match (key, &own.source) {
            (Ok(k), _) => k,
            (Err(_), Source::File(_)) => return Err(self.t("pdfIds25.wrongPassword")),
            (Err(e), Source::Token { .. }) => return Err(e),
        };
        if key.certificate_der() != own.cert {
            return Err(self.t("pdfIds25.otherCert"));
        }
        let mine = |e: &&Vec<u8>| envelope::addressed_to(e, &own.cert);
        let e = envelopes.iter().find(mine);
        let e = e.ok_or_else(|| self.t("pdfCert36.noId"))?;
        let mut content = envelope::open(e, key.as_ref()).map_err(|e| e.to_string())?;
        let password = bo_pdfread::certificate_password(&content);
        content.fill(0);
        std::hint::black_box(&content);
        password.ok_or_else(|| self.t("pdfCert36.broken"))
    }
}
