//! Shared reviews through a folder everybody can reach, without a server (round 38 in
//! BlueEditor, round 39 also in BlueReader). The folder holds the document
//! (`<name>_review.pdf`) and beside it `<name>_review.comments`: a text file about the review
//! and a file of comments of each reviewer. Nothing is written there on its own. New comments
//! are looked for every few minutes while a document of a review is in front, unless the user
//! turns that off in the Tracker; a folder that does not answer never holds up the window.
use super::ids25::Dlg;
use super::{ReaderRequest, ReaderWindow};
use crate::editor_dlg8::today;
use crate::editor_dlg8b::{esc, presets_file, unesc};
use crate::editor_form8::{button, check, edit, label, rlabel, spin, Ctl, Form, On, Val};
use crate::editor_replace33::safe_file_name;
use crate::popup::{Choice, MenuItem};
use bo_pdfread::Received;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError};
use std::time::{Duration, Instant};

/// The file about a review, in its folder of comments.
const ABOUT: &str = "review.txt";
/// Largest file of comments taken in.
const MOST: u64 = 256 << 20;
/// Reviews listed in the Tracker, the newest first.
const LISTED: usize = 12;
/// A folder that does not answer in this time cannot be reached.
const PATIENCE: Duration = Duration::from_secs(3);
/// Minutes between two looks for new comments, as in the reference.
const EVERY: u32 = 5;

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

/// What the others published: the name of each and their file of comments.
type Sheets = Vec<(String, Option<Vec<u8>>)>;

/// What a look into a review's folder found.
#[derive(Debug, PartialEq)]
enum Found {
    Comments(Sheets),
    /// The document belongs to no review.
    NoReview,
    /// The folder does not answer.
    Gone,
}

/// A look for new comments on its way.
struct Look {
    file: PathBuf,
    rx: Receiver<Found>,
    since: Instant,
    /// Asked for by the user, who is told whatever comes.
    asked: bool,
}

pub(crate) struct Reviews38 {
    /// Tells this user's comments from those of others with the same name.
    me: String,
    list: Vec<Known>,
    loaded: bool,
    sel: Option<usize>,
    shown: Shown,
    /// Look for new comments every so many minutes (0: only when told to).
    every: u32,
    look: Option<Look>,
    /// The user is in the middle of something: comments wait.
    pub(crate) hold: bool,
    /// Comments came in; BlueEditor takes notice.
    pub(crate) took: bool,
    /// The document looked at last, when, and whether its folder was out of reach.
    last: Option<(PathBuf, Instant, bool)>,
    /// Documents of no review: not looked at again.
    others: Vec<PathBuf>,
}

impl Default for Reviews38 {
    fn default() -> Self {
        Self {
            me: String::new(),
            list: Vec::new(),
            loaded: false,
            sel: None,
            shown: Shown::default(),
            every: EVERY,
            look: None,
            hold: false,
            took: false,
            last: None,
            others: Vec::new(),
        }
    }
}

/// What `f` finds, or nothing when it takes too long: a network folder that is gone can hold up
/// a program for a minute.
fn soon<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(PATIENCE).ok()
}

/// The folder of comments of the review `file` belongs to.
fn comments_of(file: &Path) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_string_lossy();
    Some(file.with_file_name(format!("{stem}.comments")))
}

fn about(file: &Path) -> Option<About> {
    let at = comments_of(file)?.join(ABOUT);
    About::parse(&soon(move || std::fs::read_to_string(at).ok())??)
}

/// The comments of all but `me` beside the document `file`.
fn found(file: &Path, me: &str) -> Found {
    let Some(dir) = comments_of(file) else {
        return Found::NoReview;
    };
    if std::fs::metadata(dir.join(ABOUT)).is_err() {
        // The document is there, or its folder is not either.
        let there = file.parent().is_some_and(Path::is_dir);
        return if there && !dir.is_dir() {
            Found::NoReview
        } else {
            Found::Gone
        };
    }
    let read = |p: &Path| {
        let small = std::fs::metadata(p).is_ok_and(|m| m.len() <= MOST);
        small.then(|| std::fs::read(p).ok()).flatten()
    };
    let others = sheets(&dir).into_iter().filter(|s| s.1 != me);
    Found::Comments(others.map(|(who, _, p)| (who, read(&p))).collect())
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

/// What the folder of the review `file` says.
fn read_shown(file: &Path) -> Shown {
    let mut shown = Shown {
        about: about(file),
        people: Vec::new(),
    };
    let dir = comments_of(file).filter(|_| shown.about.is_some());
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
    shown
}

impl ReaderWindow {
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
                "every" => r.every = v.parse().unwrap_or(EVERY).min(1440),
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
        let mut text = format!(
            "BlueReviews 1\nme\t{}\nevery\t{}\n",
            self.reviews38.me, self.reviews38.every
        );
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
            self.status = e.to_string();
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

    /// The document in front when it lies in a review's folder, and what is known of the review;
    /// says so when the folder does not answer.
    fn review_here38(&mut self) -> Option<(PathBuf, About)> {
        let file = self.path().filter(|_| self.showing_doc())?.to_path_buf();
        let about = about(&file);
        if about.is_none() && self.known39(&file) {
            self.unreachable39(&file);
        }
        Some((file, about?))
    }

    /// `file` is one of the reviews this user sent or joined.
    fn known39(&mut self, file: &Path) -> bool {
        self.load_reviews38();
        self.reviews38.list.iter().any(|k| k.file == file)
    }

    fn unreachable39(&mut self, file: &Path) {
        let dir = file.parent().unwrap_or(file).to_string_lossy();
        let text = self
            .strings
            .fmt("pdfReview38.unreachable", &[("folder", &dir)]);
        self.tell38("pdfReview38.check", &text);
    }

    fn tell38(&mut self, title: &str, text: &str) {
        let mut f = Self::lines_form25(
            self.t(title),
            &[text.to_owned()],
            Vec::new(),
            &[("cancel", self.t("pdfReader.ok"))],
        );
        f.default = "cancel";
        self.push25(f, Dlg::Details);
    }

    /// The menu of a review, in both apps.
    fn review_menu39(&mut self, id: &'static str) {
        // Whether the document belongs to a review is seen when the command runs: a folder that
        // does not answer must not hold up a menu.
        let off = !self.showing_doc() || self.path().is_none();
        let items = [
            ("review38.publish", "pdfReview38.publish"),
            ("review38.check", "pdfReview38.check"),
            ("review38.archive", "pdfReview38.archive"),
        ]
        .map(|(cmd, key)| MenuItem {
            label: self.t(key),
            choice: Choice::Command(cmd.to_owned()),
            checked: false,
            dim: off,
        });
        let r = self.control_rect(id).unwrap_or([0.0; 4]);
        let menu = self.reader_menu(items.to_vec(), r);
        self.menu = Some((menu.with_decor(Vec::new(), vec![2]), id));
    }

    /// Commands of shared reviews; false when `cmd` is not one.
    pub(super) fn review39_command(&mut self, cmd: &str) -> bool {
        match cmd {
            // BlueReader takes part in reviews, as the reference reader does.
            "share.sharedReview" if self.profile.is_none() => {
                self.review_menu39("share.sharedReview");
            }
            "share.sharedReview" => self.open_review38(),
            "share.manageShared" => self.review_menu39("share.manageShared"),
            "share.tracker" => {
                self.load_reviews38();
                self.reviews38.sel = None;
                self.reviews38.shown = Shown::default();
                self.show_tracker38();
            }
            "review38.publish" => self.publish38(),
            "review38.check" => self.check38(),
            "review38.archive" => {
                let bytes = self.view().map(|v| {
                    v.doc()
                        .snapshot_parts()
                        .and_then(bo_pdfread::Parts::into_vec)
                });
                match bytes {
                    Some(Ok(bytes)) => self.requests.push(ReaderRequest::SaveBytes {
                        name: format!("{}_archive.pdf", self.doc_stem24()),
                        bytes,
                    }),
                    Some(Err(e)) => self.status = e,
                    None => {}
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
        c.extend([
            button(
                "ok",
                [393.0, 216.0, 91.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [493.0, 216.0, 91.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ]);
        let f = Form::new(t("pdfReview38.sendTitle"), (604.0, 262.0), c)
            .with("folder", Val::Text(String::new()))
            .with(
                "name",
                Val::Text(format!("{}_review.pdf", self.doc_stem24())),
            )
            .with("deadline", Val::Text(String::new()))
            .focused("folder");
        self.push25(f, Dlg::Review39);
    }

    /// The folder the host picked: true when it was for the dialog.
    pub(super) fn review38_picked(&mut self, purpose: &str, path: &Path) -> bool {
        if purpose != "review38.folder" {
            return false;
        }
        if let Some((f, Dlg::Review39)) = self.ids25.dlg.last_mut() {
            f.set("folder", Val::Text(path.to_string_lossy().into_owned()));
        }
        true
    }

    fn review38_button(&mut self, id: &str) {
        match id {
            "browse" => self.requests.push(ReaderRequest::PickFile {
                purpose: "review38.folder.dirpath".into(),
                filters: Vec::new(),
            }),
            "ok" => {
                if let Err(e) = self.start38() {
                    self.tell38("pdfReview38.sendTitle", &e);
                }
            }
            "cancel" => {
                self.pop25();
            }
            _ => {}
        }
    }

    fn start38(&mut self) -> Result<(), String> {
        let Some((f, _)) = self.ids25.dlg.last() else {
            return Ok(());
        };
        let folder = PathBuf::from(f.text("folder").trim().trim_matches('"'));
        let mut name = safe_file_name(f.text("name").trim());
        let deadline = f.text("deadline").trim().to_owned();
        if !name.to_lowercase().ends_with(".pdf") {
            name += ".pdf";
        }
        let there = folder.clone();
        if !folder.is_absolute() || soon(move || there.is_dir()) != Some(true) {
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
        let v = self.view().ok_or("no document")?;
        let bytes = v.doc().snapshot_parts()?.into_vec()?;
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        let about = About {
            by: self.author.clone(),
            made: today(),
            deadline,
            ended: false,
        };
        self.requests.push(ReaderRequest::WriteMany(vec![
            (file.clone(), bytes),
            (dir.join(ABOUT), about.text().into_bytes()),
        ]));
        self.pop25();
        self.remember38(true, &file);
        let text = self.strings().fmt("pdfReview38.sent", &[("file", &name)]);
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
        let author = self.author.clone();
        let mine = sheets(&dir)
            .into_iter()
            .find(|s| s.1 == self.reviews38.me)
            .map(|s| s.2);
        let before = mine.as_ref().and_then(|p| std::fs::read(p).ok());
        let to = mine.unwrap_or_else(|| {
            let who = reviewer(&author);
            dir.join(format!("{who}-{}.fdf", self.reviews38.me))
        });
        let Some(v) = self.view_mut() else { return };
        match v.doc_mut().publish_comments(&author, before.as_deref()) {
            Ok((bytes, n)) => {
                self.requests
                    .push(ReaderRequest::WriteMany(vec![(to, bytes)]));
                self.remember38(false, &file);
                let text = self
                    .strings()
                    .fmt("pdfReview38.published", &[("n", &n.to_string())]);
                self.tell38(TITLE, &text);
            }
            Err(e) => self.tell38(TITLE, &e),
        }
    }

    /// Check for New Comments: what the others published since.
    fn check38(&mut self) {
        let Some(file) = self.path().filter(|_| self.showing_doc()) else {
            return;
        };
        let file = file.to_path_buf();
        self.load_reviews38();
        self.look39(file, true);
        // Mostly the answer is there at once.
        let Some(look) = self.reviews38.look.take() else {
            return;
        };
        match look.rx.recv_timeout(Duration::from_millis(400)) {
            Ok(f) => self.found39(&look, f),
            Err(RecvTimeoutError::Timeout) => {
                self.status = self.t("pdfReview38.looking");
                self.reviews38.look = Some(look);
            }
            Err(RecvTimeoutError::Disconnected) => self.found39(&look, Found::Gone),
        }
    }

    /// Start a look into the folder of `file`.
    fn look39(&mut self, file: PathBuf, asked: bool) {
        let (tx, rx) = std::sync::mpsc::channel();
        let (at, me) = (file.clone(), self.reviews38.me.clone());
        std::thread::spawn(move || {
            let _ = tx.send(found(&at, &me));
        });
        self.reviews38.look = Some(Look {
            file,
            rx,
            since: Instant::now(),
            asked,
        });
    }

    /// Take in what a look found, and start the next one when it is time (on each tick); true
    /// when something changed.
    pub(super) fn tick_review39(&mut self) -> bool {
        if self.reviews38.hold || self.busy32() || self.fill_busy33() || self.extra_modal() {
            return false;
        }
        if let Some(look) = self.reviews38.look.take() {
            let f = match look.rx.try_recv() {
                Ok(f) => f,
                Err(TryRecvError::Empty) if look.since.elapsed() < Duration::from_secs(20) => {
                    self.reviews38.look = Some(look);
                    return false;
                }
                Err(_) => Found::Gone,
            };
            // Not into another document.
            if self.path() != Some(look.file.as_path()) || !self.showing_doc() {
                return false;
            }
            self.found39(&look, f);
            return true;
        }
        let Some(file) = self.path().filter(|_| self.showing_doc()) else {
            return false;
        };
        let every = Duration::from_secs(60 * u64::from(self.reviews38.every));
        let wait = match &self.reviews38.last {
            Some((p, when, _)) if p == file => when.elapsed() < every,
            _ => self.reviews38.others.iter().any(|p| p == file),
        };
        if every.is_zero() || wait {
            return false;
        }
        let file = file.to_path_buf();
        self.load_reviews38();
        if self.reviews38.every > 0 {
            self.look39(file, false);
        }
        false
    }

    fn found39(&mut self, look: &Look, f: Found) {
        let file = look.file.clone();
        let sheets = match f {
            Found::Comments(s) => s,
            Found::NoReview if look.asked => {
                let s = self.t("pdfReview38.noReview");
                return self.tell38("pdfReview38.check", &s);
            }
            Found::NoReview => return self.reviews38.others.push(file),
            Found::Gone => {
                // On its own it says so once, in the status line.
                let told = matches!(&self.reviews38.last, Some((p, _, true)) if *p == file);
                self.reviews38.last = Some((file.clone(), Instant::now(), true));
                if look.asked {
                    self.unreachable39(&file);
                } else if !told && self.known39(&file) {
                    let dir = file.parent().unwrap_or(&file).to_string_lossy();
                    self.status = self
                        .strings
                        .fmt("pdfReview38.unreachable", &[("folder", &dir)]);
                }
                return;
            }
        };
        self.reviews38.last = Some((file.clone(), Instant::now(), false));
        let (mut sum, mut bad) = (Received::default(), Vec::new());
        for (who, bytes) in sheets {
            let got = bytes.ok_or_else(String::new).and_then(|b| {
                let v = self.view_mut().ok_or("no document")?;
                v.doc_mut().receive_comments(&b)
            });
            match got {
                Ok(g) => {
                    sum.added += g.added;
                    sum.changed += g.changed;
                    sum.removed += g.removed;
                }
                Err(_) => bad.push(who),
            }
        }
        let new = sum != Received::default();
        if new {
            if let Some(v) = self.view_mut() {
                for i in 0..v.page_count() {
                    v.invalidate_page(i);
                }
            }
            self.document_edited37();
            self.reviews38.took = true;
        }
        if look.asked {
            self.remember38(false, &file);
        } else if !new {
            return;
        }
        let mut text = self.strings.fmt(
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
                .strings
                .fmt("pdfReview38.unread", &[("files", &bad.join(", "))]);
        }
        if look.asked {
            self.tell38("pdfReview38.check", &text);
        } else {
            self.status = text;
        }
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
                let s = self.strings();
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
        c.push(check("auto", 214.0, 398.0, t("pdfReview38.auto")));
        c.push(spin(
            "every",
            [452.0, 384.0, 66.0, 28.0],
            1.0,
            (1.0, 1440.0),
            On::If("auto", 1),
        ));
        c.push(label(526.0, 398.0, t("pdfReview38.minutes")));
        c.push(button(
            "cancel",
            [592.0, 384.0, 96.0, 28.0],
            t("pdfIds25.close"),
            On::Always,
        ));
        let mut f = Form::new(t("pdfReview38.tracker"), (704.0, 428.0), c)
            .with("deadline", Val::Text(deadline))
            .with("auto", Val::Pick(usize::from(r.every > 0)))
            .with(
                "every",
                Val::Text(if r.every > 0 { r.every } else { EVERY }.to_string()),
            );
        f.set("row", Val::Pick(r.sel.unwrap_or(usize::MAX)));
        f.default = "cancel";
        match self.ids25.dlg.last_mut() {
            Some(top) if matches!(top.1, Dlg::Tracker39) => top.0 = f,
            _ => self.push25(f, Dlg::Tracker39),
        }
    }

    /// Buttons of the two dialogs.
    pub(super) fn review39_button(&mut self, id: &str) {
        match self.ids25.dlg.last() {
            Some((f, Dlg::Tracker39)) => {
                let row = f.pick("row");
                self.tracker38_button(id, row);
            }
            _ => self.review38_button(id),
        }
    }

    /// Keep how often to look, as the Tracker shows it.
    fn keep_every39(&mut self) {
        let Some((f, Dlg::Tracker39)) = self.ids25.dlg.last() else {
            return;
        };
        let n = f.num("every", EVERY as f32).clamp(1.0, 1440.0) as u32;
        let every = if f.pick("auto") == 1 { n } else { 0 };
        if every != self.reviews38.every {
            self.reviews38.every = every;
            self.store_reviews38();
        }
    }

    fn tracker38_button(&mut self, id: &str, row: usize) {
        self.keep_every39();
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
                self.pop25();
                return;
            }
            ("open", Some((_, k))) => {
                self.pop25();
                self.requests.push(ReaderRequest::OpenWithPassword {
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
                    let d =
                        (self.ids25.dlg.last()).map_or_else(String::new, |f| f.0.text("deadline"));
                    let d = d.trim();
                    if !d.is_empty() && !is_date(d) {
                        let s = self.t("pdfReview38.badDate");
                        return self.tell38("pdfReview38.tracker", &s);
                    }
                    d.clone_into(&mut a.deadline);
                }
                if let Some(dir) = comments_of(&k.file) {
                    let file = (dir.join(ABOUT), a.text().into_bytes());
                    self.requests.push(ReaderRequest::WriteMany(vec![file]));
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
        let file = k.file.clone();
        let shown = soon(move || read_shown(&file)).unwrap_or_default();
        self.reviews38.shown = shown;
    }
}

#[cfg(test)]
#[path = "reader_review39_tests.rs"]
mod tests;
