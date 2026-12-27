//! Round 38: shared reviews through a folder everybody can reach, without a server. The folder
//! holds the document (`<name>_review.pdf`) and beside it `<name>_review.comments`: a text file
//! about the review and a file of comments of each reviewer. Nothing is read or written there
//! on its own: only when the user publishes, checks, or looks at a review in the Tracker.
use crate::editor_dlg8::{today, FormWhat};
use crate::editor_dlg8b::{esc, presets_file, unesc};
use crate::editor_form8::{button, edit, label, rlabel, Ctl, Form, On, Val};
use crate::editor_policies36::Dlg36;
use crate::editor_replace33::safe_file_name;
use crate::editor_window::EditorWindow;
use crate::ReaderRequest;
use bo_pdfread::Received;
use std::path::{Path, PathBuf};

/// The file about a review, in its folder of comments.
const ABOUT: &str = "review.txt";
/// Largest file of comments taken in.
const MOST: u64 = 256 << 20;
/// Reviews listed in the Tracker, the newest first.
const LISTED: usize = 12;

/// What the file about a review says.
#[derive(Debug, Clone, Default, PartialEq)]
struct About {
    by: String,
    made: String,
    /// `YYYY-MM-DD`, or empty.
    deadline: String,
    ended: bool,
}

impl About {
    fn text(&self) -> String {
        format!(
            "BlueReview 1\nby\t{}\nmade\t{}\ndeadline\t{}\nended\t{}\n",
            esc(&self.by),
            self.made,
            self.deadline,
            u8::from(self.ended)
        )
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != "BlueReview 1" {
            return None;
        }
        let mut a = Self::default();
        for (k, v) in lines.filter_map(|l| l.split_once('\t')) {
            match k {
                "by" => a.by = unesc(v),
                "made" => v.clone_into(&mut a.made),
                "deadline" => v.clone_into(&mut a.deadline),
                "ended" => a.ended = v == "1",
                _ => {}
            }
        }
        Some(a)
    }

    fn late(&self) -> bool {
        !self.deadline.is_empty() && self.deadline < today()
    }
}

/// A review this user sent or joined.
#[derive(Debug, Clone, PartialEq)]
struct Known {
    sent: bool,
    file: PathBuf,
}

/// What the Tracker shows of the chosen review.
#[derive(Default)]
struct Shown {
    about: Option<About>,
    /// Reviewers and how many comments they published.
    people: Vec<(String, usize)>,
}

#[derive(Default)]
pub(crate) struct Reviews38 {
    /// Tells this user's comments from those of others with the same name.
    me: String,
    list: Vec<Known>,
    loaded: bool,
    sel: Option<usize>,
    shown: Shown,
}

/// The folder of comments of the review `file` belongs to.
fn comments_of(file: &Path) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_string_lossy();
    Some(file.with_file_name(format!("{stem}.comments")))
}

fn about(file: &Path) -> Option<About> {
    let text = std::fs::read_to_string(comments_of(file)?.join(ABOUT)).ok()?;
    About::parse(&text)
}

/// The reviewers' files: name of the reviewer, whose it is, path.
fn sheets(dir: &Path) -> Vec<(String, String, PathBuf)> {
    let mut v: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let (who, id) = name.strip_suffix(".fdf")?.rsplit_once('-')?;
            Some((who.to_owned(), id.to_owned(), e.path()))
        })
        .collect();
    v.sort();
    v
}

/// `author` as part of a file name.
fn reviewer(author: &str) -> String {
    safe_file_name(if author.is_empty() {
        "reviewer"
    } else {
        author
    })
}

fn is_date(s: &str) -> bool {
    let p: Vec<&str> = s.split('-').collect();
    let n = |i: usize, len: usize| {
        let digits = p[i].len() == len && p[i].bytes().all(|b| b.is_ascii_digit());
        p[i].parse::<u32>().ok().filter(|_| digits)
    };
    p.len() == 3
        && n(0, 4).is_some()
        && n(1, 2).is_some_and(|m| (1..=12).contains(&m))
        && n(2, 2).is_some_and(|d| (1..=31).contains(&d))
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn list_file() -> Option<PathBuf> {
    presets_file().map(|f| f.with_file_name("editor-reviews.txt"))
}

impl EditorWindow {
    fn load_reviews38(&mut self) {
        let r = &mut self.reviews38;
        if std::mem::replace(&mut r.loaded, true) {
            return;
        }
        let text = list_file().and_then(|f| std::fs::read_to_string(f).ok());
        for (k, v) in text
            .iter()
            .flat_map(|t| t.lines())
            .filter_map(|l| l.split_once('\t'))
        {
            match k {
                "me" => v.clone_into(&mut r.me),
                "sent" | "joined" => r.list.push(Known {
                    sent: k == "sent",
                    file: unesc(v).into(),
                }),
                _ => {}
            }
        }
        if r.me.is_empty() || !r.me.bytes().all(|b| b.is_ascii_hexdigit()) {
            r.me = format!("{:08x}", bo_sign::timestamp::fresh_nonce(b"review") as u32);
        }
    }

    fn store_reviews38(&mut self) {
        let Some(f) = list_file() else { return };
        let mut text = format!("BlueReviews 1\nme\t{}\n", self.reviews38.me);
        for k in &self.reviews38.list {
            let role = if k.sent { "sent" } else { "joined" };
            text += role;
            text += "\t";
            text += &esc(&k.file.to_string_lossy());
            text += "\n";
        }
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(f, text) {
            self.set_status(&e.to_string());
        }
    }

    fn remember38(&mut self, sent: bool, file: &Path) {
        self.load_reviews38();
        if self.reviews38.list.iter().any(|k| k.file == file) {
            return;
        }
        let file = file.to_path_buf();
        self.reviews38.list.insert(0, Known { sent, file });
        self.store_reviews38();
    }

    /// The document in view when it lies in a review's folder, and what is known of the review.
    fn review_here38(&self) -> Option<(PathBuf, About)> {
        let file = self.r.path()?.to_path_buf();
        let about = about(&file)?;
        Some((file, about))
    }

    fn tell38(&mut self, key: &str, text: &str) {
        self.notice36(self.t(key), text.to_owned());
    }

    /// Commands of shared reviews; false when `cmd` is not one.
    pub(crate) fn review38_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "share.sharedReview" => self.open_review38(),
            "share.manageShared" => {
                let off = self.review_here38().is_none();
                self.menu10(
                    &[
                        ("review38.publish", "pdfReview38.publish", None, off),
                        ("review38.check", "pdfReview38.check", None, off),
                        ("review38.archive", "pdfReview38.archive", None, off),
                    ],
                    vec![2],
                    "share.manageShared",
                );
            }
            "share.tracker" => {
                self.load_reviews38();
                self.reviews38.sel = None;
                self.reviews38.shown = Shown::default();
                self.show_tracker38();
            }
            "review38.publish" => self.publish38(),
            "review38.check" => self.check38(),
            "review38.archive" => {
                let bytes = self.with_doc(|d| d.snapshot_parts()?.into_vec());
                match bytes {
                    Ok(bytes) => self.push(ReaderRequest::SaveBytes {
                        name: format!("{}_archive.pdf", self.doc_name()),
                        bytes,
                    }),
                    Err(e) => self.set_status(&e),
                }
            }
            _ => return false,
        }
        true
    }

    fn open_review38(&mut self) {
        if self.view().is_none() {
            return;
        }
        let t = |k: &str| self.t(k);
        let mut c = vec![
            rlabel(142.0, 70.0, t("pdfReview38.folder"), On::Always),
            edit("folder", [150.0, 56.0, 330.0, 28.0], On::Always),
            button(
                "browse",
                [488.0, 56.0, 96.0, 28.0],
                t("pdfIds25.browse"),
                On::Always,
            ),
            label(150.0, 98.0, t("pdfReview38.folderNote")),
            rlabel(142.0, 138.0, t("pdfReview38.fileName"), On::Always),
            edit("name", [150.0, 124.0, 330.0, 28.0], On::Always),
            rlabel(142.0, 178.0, t("pdfReview38.deadline"), On::Always),
            edit("deadline", [150.0, 164.0, 120.0, 28.0], On::Always),
            label(280.0, 178.0, t("pdfReview38.deadlineNote")),
        ];
        c.extend(self.ok_cancel(216.0, 393.0));
        let f = Form::new(t("pdfReview38.sendTitle"), (604.0, 262.0), c)
            .with("folder", Val::Text(String::new()))
            .with("name", Val::Text(format!("{}_review.pdf", self.doc_name())))
            .with("deadline", Val::Text(String::new()))
            .focused("folder");
        self.form8.push((f, FormWhat::D36(Dlg36::Review)));
    }

    /// The folder the host picked: true when it was for the dialog.
    pub(crate) fn review38_picked(&mut self, purpose: &str, path: &Path) -> bool {
        if purpose != "review38.folder" {
            return false;
        }
        if let Some((f, FormWhat::D36(Dlg36::Review))) = self.form8.last_mut() {
            f.set("folder", Val::Text(path.to_string_lossy().into_owned()));
        }
        true
    }

    pub(crate) fn review38_button(&mut self, id: &str) {
        match id {
            "browse" => self.push(ReaderRequest::PickFile {
                purpose: "review38.folder.dirpath".into(),
                filters: Vec::new(),
            }),
            "ok" => {
                if let Err(e) = self.start38() {
                    self.tell38("pdfReview38.sendTitle", &e);
                }
            }
            "cancel" => {
                self.form8.pop();
            }
            _ => {}
        }
    }

    fn start38(&mut self) -> Result<(), String> {
        let Some((f, _)) = self.form8.last() else {
            return Ok(());
        };
        let folder = PathBuf::from(f.text("folder").trim().trim_matches('"'));
        let mut name = safe_file_name(f.text("name").trim());
        let deadline = f.text("deadline").trim().to_owned();
        if !name.to_lowercase().ends_with(".pdf") {
            name += ".pdf";
        }
        if !folder.is_absolute() || !folder.is_dir() {
            return Err(self.t("pdfReview38.needFolder"));
        }
        if !deadline.is_empty() && !is_date(&deadline) {
            return Err(self.t("pdfReview38.badDate"));
        }
        let file = folder.join(&name);
        let dir = comments_of(&file).ok_or_else(|| self.t("pdfReview38.needFolder"))?;
        if file.exists() || dir.exists() {
            return Err(self.t("pdfReview38.taken"));
        }
        let bytes = self.with_doc(|d| d.snapshot_parts()?.into_vec())?;
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        let about = About {
            by: self.r.author.clone(),
            made: today(),
            deadline,
            ended: false,
        };
        self.push(ReaderRequest::WriteMany(vec![
            (file.clone(), bytes),
            (dir.join(ABOUT), about.text().into_bytes()),
        ]));
        self.form8.pop();
        self.remember38(true, &file);
        let text = self.r.strings().fmt("pdfReview38.sent", &[("file", &name)]);
        self.tell38("pdfReview38.sendTitle", &text);
        Ok(())
    }

    /// Publish Comments: this user's, in a file of their own.
    fn publish38(&mut self) {
        const TITLE: &str = "pdfReview38.publish";
        let Some((file, about)) = self.review_here38() else {
            return;
        };
        if about.ended {
            let s = self.t("pdfReview38.ended");
            return self.tell38(TITLE, &s);
        }
        self.load_reviews38();
        let Some(dir) = comments_of(&file) else {
            return;
        };
        let author = self.r.author.clone();
        let mine = sheets(&dir)
            .into_iter()
            .find(|s| s.1 == self.reviews38.me)
            .map(|s| s.2);
        let before = mine.as_ref().and_then(|p| std::fs::read(p).ok());
        let to = mine.unwrap_or_else(|| {
            let who = reviewer(&author);
            dir.join(format!("{who}-{}.fdf", self.reviews38.me))
        });
        match self.with_doc(|d| d.publish_comments(&author, before.as_deref())) {
            Ok((bytes, n)) => {
                self.push(ReaderRequest::WriteMany(vec![(to, bytes)]));
                self.remember38(false, &file);
                let text = self
                    .r
                    .strings()
                    .fmt("pdfReview38.published", &[("n", &n.to_string())]);
                self.tell38(TITLE, &text);
            }
            Err(e) => self.tell38(TITLE, &e),
        }
    }

    /// Check for New Comments: what the others published since.
    fn check38(&mut self) {
        let Some((file, _)) = self.review_here38() else {
            return;
        };
        self.load_reviews38();
        let Some(dir) = comments_of(&file) else {
            return;
        };
        let (mut sum, mut bad) = (Received::default(), Vec::new());
        for (who, id, path) in sheets(&dir) {
            if id == self.reviews38.me {
                continue;
            }
            let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MOST);
            let bytes = small.then(|| std::fs::read(&path).ok()).flatten();
            let got = bytes
                .ok_or_else(String::new)
                .and_then(|b| self.doc_edit(|d| d.receive_comments(&b)));
            match got {
                Ok(g) => {
                    sum.added += g.added;
                    sum.changed += g.changed;
                    sum.removed += g.removed;
                }
                Err(_) => bad.push(who),
            }
        }
        if sum != Received::default() {
            if let Some(v) = self.r.view_mut() {
                for i in 0..v.page_count() {
                    v.invalidate_page(i);
                }
            }
            self.after_doc_edit();
        }
        self.remember38(false, &file);
        let mut text = self.r.strings().fmt(
            "pdfReview38.got",
            &[
                ("added", &sum.added.to_string()),
                ("changed", &sum.changed.to_string()),
                ("removed", &sum.removed.to_string()),
            ],
        );
        if !bad.is_empty() {
            text += " ";
            text += &self
                .r
                .strings()
                .fmt("pdfReview38.unread", &[("files", &bad.join(", "))]);
        }
        self.tell38("pdfReview38.check", &text);
    }

    /// The Tracker: the reviews at the left, the chosen one at the right.
    fn show_tracker38(&mut self) {
        let t = |k: &str| self.t(k);
        let r = &self.reviews38;
        let rows = (r.list.iter().take(LISTED))
            .map(|k| {
                let role = t(if k.sent {
                    "pdfReview38.sentRow"
                } else {
                    "pdfReview38.joinedRow"
                });
                vec![role, file_name(&k.file)]
            })
            .collect();
        let mut c = vec![Ctl::Table {
            r: [16.0, 48.0, 330.0, 320.0],
            cols: vec![
                (t("pdfReview38.role"), 90.0),
                (t("pdfReview38.fileName"), 240.0),
            ],
            rows,
        }];
        let known = r.sel.and_then(|i| r.list.get(i));
        let mut lines = Vec::new();
        let mut deadline = String::new();
        match (known, &r.shown.about) {
            (None, _) if r.list.is_empty() => lines.push(t("pdfReview38.none")),
            (None, _) => {}
            (Some(k), None) => {
                lines.push(file_name(&k.file));
                lines.push(t("pdfReview38.gone"));
            }
            (Some(k), Some(a)) => {
                let state = t(match (a.ended, a.late()) {
                    (true, _) => "pdfReview38.over",
                    (_, true) => "pdfReview38.late",
                    _ => "pdfReview38.running",
                });
                let s = self.r.strings();
                lines.push(file_name(&k.file));
                lines.push(s.fmt("pdfReview38.by", &[("name", &a.by)]));
                lines.push(s.fmt("pdfReview38.made", &[("date", &a.made)]));
                lines.push(s.fmt("pdfReview38.state", &[("state", &state)]));
                deadline.clone_from(&a.deadline);
                let on = if k.sent { On::Always } else { On::Never };
                c.push(label(366.0, 170.0, t("pdfReview38.deadline")));
                c.push(edit("deadline", [440.0, 156.0, 110.0, 28.0], on));
                c.push(button(
                    "change",
                    [558.0, 156.0, 80.0, 28.0],
                    t("pdfReview38.change"),
                    on,
                ));
                c.push(label(366.0, 204.0, t("pdfReview38.reviewers")));
                for (i, (who, n)) in r.shown.people.iter().take(6).enumerate() {
                    c.push(label(382.0, 228.0 + 22.0 * i as f32, format!("{who}: {n}")));
                }
                let key = if a.ended {
                    "pdfReview38.again"
                } else {
                    "pdfReview38.end"
                };
                c.push(button("end", [482.0, 340.0, 120.0, 28.0], t(key), on));
            }
        }
        for (i, l) in lines.into_iter().enumerate() {
            c.push(label(366.0, 60.0 + 24.0 * i as f32, l));
        }
        let some = if known.is_some() {
            On::Always
        } else {
            On::Never
        };
        c.push(button(
            "open",
            [366.0, 340.0, 108.0, 28.0],
            t("pdfReview38.open"),
            some,
        ));
        c.push(button(
            "drop",
            [16.0, 384.0, 180.0, 28.0],
            t("pdfReview38.drop"),
            some,
        ));
        c.push(button(
            "cancel",
            [592.0, 384.0, 96.0, 28.0],
            t("pdfIds25.close"),
            On::Always,
        ));
        let mut f = Form::new(t("pdfReview38.tracker"), (704.0, 428.0), c)
            .with("deadline", Val::Text(deadline));
        f.set("row", Val::Pick(r.sel.unwrap_or(usize::MAX)));
        f.default = "cancel";
        match self.form8.last_mut() {
            Some(top) if matches!(top.1, FormWhat::D36(Dlg36::Tracker)) => top.0 = f,
            _ => self.form8.push((f, FormWhat::D36(Dlg36::Tracker))),
        }
    }

    pub(crate) fn tracker38_button(&mut self, id: &str, row: usize) {
        let known = self.reviews38.sel.and_then(|i| {
            let k = self.reviews38.list.get(i)?;
            Some((i, k.clone()))
        });
        match (id, known) {
            ("row", _) if row < self.reviews38.list.len() => {
                self.reviews38.sel = Some(row);
                self.look38(row);
            }
            ("cancel", _) => {
                self.form8.pop();
                return;
            }
            ("open", Some((_, k))) => {
                self.form8.pop();
                self.push(ReaderRequest::OpenWithPassword {
                    path: k.file,
                    password: String::new(),
                });
                return;
            }
            ("drop", Some((i, _))) => {
                self.reviews38.list.remove(i);
                self.reviews38.sel = None;
                self.reviews38.shown = Shown::default();
                self.store_reviews38();
            }
            ("change" | "end", Some((i, k))) if k.sent => {
                // As it is there now: another program may have changed it.
                let Some(mut a) = about(&k.file) else {
                    self.look38(i);
                    return self.show_tracker38();
                };
                if id == "end" {
                    a.ended = !a.ended;
                } else {
                    let d = (self.form8.last()).map_or_else(String::new, |f| f.0.text("deadline"));
                    let d = d.trim();
                    if !d.is_empty() && !is_date(d) {
                        let s = self.t("pdfReview38.badDate");
                        return self.tell38("pdfReview38.tracker", &s);
                    }
                    d.clone_into(&mut a.deadline);
                }
                if let Some(dir) = comments_of(&k.file) {
                    let file = (dir.join(ABOUT), a.text().into_bytes());
                    self.push(ReaderRequest::WriteMany(vec![file]));
                }
                self.reviews38.shown.about = Some(a);
            }
            _ => return,
        }
        self.show_tracker38();
    }

    /// Read what is known of review `i`.
    fn look38(&mut self, i: usize) {
        let Some(k) = self.reviews38.list.get(i) else {
            return;
        };
        let mut shown = Shown {
            about: about(&k.file),
            people: Vec::new(),
        };
        let dir = comments_of(&k.file).filter(|_| shown.about.is_some());
        for (who, _, path) in dir.iter().flat_map(|d| sheets(d)) {
            let small = std::fs::metadata(&path).is_ok_and(|m| m.len() <= MOST);
            let bytes = small.then(|| std::fs::read(&path).ok()).flatten();
            let by = bytes.map_or_else(Vec::new, |b| bo_pdfread::published_by(&b));
            // Replies of others come along with the comment they answer.
            let n = by.iter().filter(|a| reviewer(a) == who).count();
            // The file keeps its name when the reviewer changes theirs.
            let n = if n == 0 { by.len() } else { n };
            shown.people.push((who, n));
        }
        self.reviews38.shown = shown;
    }
}

#[cfg(test)]
#[path = "editor_review38_tests.rs"]
mod tests;
