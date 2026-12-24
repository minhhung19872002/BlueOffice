//! Round 26 (a child of `ids25`): Add ID › a new self-signed ID. The key is made here and
//! written only to a password-protected `.p12` file at the place the user picks; the list
//! keeps the file's path and the public certificate as for any other ID. The dialog says that
//! other people do not trust such an ID by itself, and it is not added to the trusted
//! certificates either.
use super::{
    button, combo, edit, label, wipe, wrap, Ctl, DigitalId, Dlg, Form, On, Path, ReaderRequest,
    ReaderWindow, Source, Val,
};
use bo_sign::create::{self, NewId, MIN_PASSWORD};
use bo_sign::Signer as _;

/// Choices of Valid for, in years.
const YEARS: [u32; 4] = [1, 2, 3, 5];

impl ReaderWindow {
    pub(super) fn open_new_id26(&mut self) {
        let t = |k: &str| self.t(k);
        let mut c = Vec::new();
        let mut y = 62.0;
        for part in wrap(&t("pdfIds26.notice"), 512.0) {
            c.push(label(24.0, y, part));
            y += 22.0;
        }
        y += 16.0;
        let row = |c: &mut Vec<Ctl>, y: &mut f32, id, key: &str| {
            c.push(label(24.0, *y, t(key)));
            c.push(edit(id, [210.0, *y - 14.0, 326.0, 28.0], On::Always));
            *y += 38.0;
        };
        row(&mut c, &mut y, "name", "pdfIds26.name");
        row(&mut c, &mut y, "org", "pdfIds26.organization");
        row(&mut c, &mut y, "email", "pdfIds26.email");
        c.push(label(24.0, y, t("pdfIds26.validFor")));
        c.push(combo(
            "years",
            [210.0, y - 14.0, 160.0, 28.0],
            YEARS
                .iter()
                .map(|n| self.strings.fmt("pdfIds26.years", &[("n", &n.to_string())]))
                .collect(),
            On::Always,
        ));
        y += 38.0;
        row(&mut c, &mut y, "password", "pdfIds26.password");
        row(&mut c, &mut y, "again", "pdfIds26.again");
        for part in wrap(&t("pdfIds26.keepIt"), 512.0) {
            c.push(label(24.0, y, part));
            y += 22.0;
        }
        // `say25` writes into the last label.
        let told = y;
        y += 24.0;
        c.push(button(
            "ok",
            [306.0, y, 131.0, 28.0],
            t("pdfIds26.create"),
            On::Always,
        ));
        c.push(button(
            "cancel",
            [445.0, y, 91.0, 28.0],
            t("pdfReader.cancel"),
            On::Always,
        ));
        c.push(label(24.0, told, String::new()));
        let mut f = Form::new(t("pdfIds26.title"), (560.0, y + 46.0), c)
            .with("years", Val::Pick(2))
            .focused("name");
        f.secret = vec!["password", "again"];
        self.push25(f, Dlg::NewId);
    }

    /// Create and Save: the file is written by the host, which then calls [`Self::id_saved26`].
    /// The dialog stays until then, so a cancelled save does not lose what was typed.
    pub(super) fn new_id_ok26(&mut self) {
        let Some((f, _)) = self.ids25.dlg.last_mut() else {
            return;
        };
        let (password, again) = (f.take_secret("password"), f.take_secret("again"));
        let id = NewId {
            name: f.text("name").trim().to_owned(),
            organization: f.text("org").trim().to_owned(),
            email: f.text("email").trim().to_owned(),
            years: YEARS.get(f.pick("years")).copied().unwrap_or(1),
        };
        let wrong = if id.name.is_empty() {
            Some("pdfIds26.needName")
        } else if !id.email.is_ascii() {
            Some("pdfIds26.badEmail")
        } else if password.chars().count() < MIN_PASSWORD {
            Some("pdfIds26.short")
        } else if password != again {
            Some("pdfIds26.different")
        } else {
            None
        };
        wipe(again);
        if let Some(key) = wrong {
            wipe(password);
            let s = self.t(key);
            self.say25(&s);
            return;
        }
        let made = create::self_signed(&id).and_then(|s| {
            Ok((
                s.certificate_der().to_vec(),
                create::to_pkcs12(&s, &password)?,
            ))
        });
        wipe(password);
        match made {
            Ok((cert, bytes)) => {
                self.ids25.created = Some(cert);
                let stem: String = id
                    .name
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { '-' })
                    .collect();
                self.requests.push(ReaderRequest::SaveThen {
                    purpose: "ids25.created".into(),
                    name: format!("{stem}.p12"),
                    bytes,
                });
            }
            Err(e) => self.say25(&e.to_string()),
        }
    }

    /// The new ID's file is on the disk.
    pub(super) fn id_saved26(&mut self, path: &Path) {
        let Some(cert) = self.ids25.created.take() else {
            return;
        };
        if matches!(self.ids25.dlg.last(), Some((_, Dlg::NewId))) {
            self.pop25();
        }
        self.add_id25(DigitalId {
            source: Source::File(path.to_path_buf()),
            cert,
        });
    }
}

#[cfg(test)]
#[path = "reader_newid26_tests.rs"]
mod tests;
