//! Copies of changed documents that outlive a crash, a power cut or the end of the session: in
//! `%LOCALAPPDATA%\BlueOffice\Recovery\<app>`, a folder for each process with one for each
//! document, gone when the window closes in the normal way. The next start offers what is left.
use bo_pdfread::{Parts, PdfDocument};
use bo_ui::{PdfWindow, TextMeasure, UnsavedDoc};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Held open while the folder is in use.
const LOCK: &str = "~in-use";
/// The document's file in the first line, then the text that was being typed.
const NOTE: &str = "~from.txt";
/// A folder without a copy is being made just now, unless it is this old.
const YOUNG: Duration = Duration::from_secs(600);
/// Time between two copies, and how long the user pauses before one is made.
const EVERY: Duration = Duration::from_secs(15);
const PAUSE: Duration = Duration::from_millis(700);

static OWN: Mutex<Option<Recovery>> = Mutex::new(None);

struct Recovery {
    base: PathBuf,
    dir: Option<(PathBuf, File)>,
    every: Duration,
    /// What the copy of each document holds: its edits, typed text, and how often something had
    /// been taken out for good.
    kept: HashMap<usize, (u32, String, u32)>,
    job: Option<Job>,
    /// End of the last round, and what it cost the window's thread.
    last: Instant,
    cost: Duration,
    input: Instant,
    left: Vec<Left>,
    told: bool,
}

/// A copy being written in the background.
struct Job {
    doc: UnsavedDoc,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<io::Result<()>>,
}

/// The folder of a process that did not end in the normal way. Its lock is ours now.
struct Left {
    dir: PathBuf,
    lock: File,
    docs: Vec<LeftDoc>,
}

#[derive(Clone)]
struct LeftDoc {
    file: PathBuf,
    path: Option<PathBuf>,
    typing: String,
}

impl LeftDoc {
    fn name(&self) -> String {
        let n = self.file.file_name().unwrap_or_default();
        n.to_string_lossy().into_owned()
    }
}

/// Ends the writing of a copy nobody needs any more.
struct Until<'a>(&'a mut dyn Write, &'a AtomicBool);

impl Write for Until<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        if self.1.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Other.into());
        }
        self.0.write(b)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

/// A file name for the copy of a document called `name`.
fn file_name(name: &str) -> String {
    let safe = bo_ui::safe_file_name(name);
    let stem = Path::new(&safe).file_stem().unwrap_or_default();
    let stem: String = stem.to_string_lossy().chars().take(80).collect();
    format!("{}.pdf", stem.trim_end_matches([' ', '.']))
}

fn put(dir: &Path, doc: &UnsavedDoc, parts: &Parts, stop: &AtomicBool) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let file = dir.join(file_name(&doc.name));
    bo_savefile::write_from(&file, parts.len() as u64, &mut |f| {
        parts.write_to(&mut Until(f, stop))
    })?;
    let path = doc.path.as_deref().map(Path::to_string_lossy);
    let note = format!("{}\n{}", path.unwrap_or_default(), doc.typing);
    bo_savefile::write(&dir.join(NOTE), note.as_bytes())?;
    // The tab had another name before.
    for old in copies(dir).filter(|p| *p != file) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// The copies in the folder of a document.
fn copies(dir: &Path) -> impl Iterator<Item = PathBuf> {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    all.map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "pdf"))
}

fn lock(dir: &Path) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(dir.join(LOCK))
}

impl Recovery {
    fn new(base: PathBuf, every: Duration) -> Self {
        Self {
            base,
            dir: None,
            every,
            kept: HashMap::new(),
            job: None,
            last: Instant::now(),
            cost: Duration::ZERO,
            input: Instant::now(),
            left: Vec::new(),
            told: false,
        }
    }

    /// The folder of this process, made with the first copy.
    fn folder(&mut self) -> io::Result<PathBuf> {
        if let Some((dir, _)) = &self.dir {
            return Ok(dir.clone());
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let name = format!("{}-{}", std::process::id(), now.as_nanos());
        let dir = self.base.join(name);
        fs::create_dir_all(&dir)?;
        let held = lock(&dir)?;
        self.dir = Some((dir.clone(), held));
        Ok(dir)
    }

    /// Take what the job did; `wait`: until it is done.
    fn finish(&mut self, wait: bool) -> io::Result<()> {
        if !wait && self.job.as_ref().is_some_and(|j| !j.thread.is_finished()) {
            return Ok(());
        }
        let Some(j) = self.job.take() else {
            return Ok(());
        };
        let done = (j.thread.join()).unwrap_or_else(|_| Err(io::ErrorKind::Other.into()));
        if j.stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        done?;
        self.kept
            .insert(j.doc.key, (j.doc.edits, j.doc.typing, j.doc.purges));
        Ok(())
    }

    /// The copies of documents that were saved or closed go.
    fn drop_saved(&mut self, docs: &[UnsavedDoc]) {
        let open: HashSet<usize> = docs.iter().map(|d| d.key).collect();
        if let Some(j) = self.job.as_ref().filter(|j| !open.contains(&j.doc.key)) {
            j.stop.store(true, Ordering::Relaxed);
            let key = j.doc.key;
            let _ = self.finish(true);
            self.kept.insert(key, (0, String::new(), 0));
        }
        let Some((dir, _)) = &self.dir else { return };
        self.kept.retain(|key, _| {
            let stays = open.contains(key);
            if !stays {
                let copy = dir.join(key.to_string());
                // In use by a virus scanner just now: the next step tries again.
                return fs::remove_dir_all(&copy).is_err() && copy.exists();
            }
            stays
        });
    }

    fn next(&self, docs: &[UnsavedDoc]) -> Option<UnsavedDoc> {
        let same = |d: &&UnsavedDoc| {
            let kept = self.kept.get(&d.key);
            kept.is_none_or(|k| k.0 != d.edits || k.1 != d.typing)
        };
        docs.iter().find(same).cloned()
    }

    /// One step: at most one copy is begun.
    fn tick(&mut self, window: &dyn PdfWindow) -> io::Result<()> {
        let docs = window.unsaved_docs();
        self.drop_saved(&docs);
        // Something was redacted or removed for good: a copy from before must not keep it.
        if let Some(j) = self.job.as_ref().filter(|j| {
            let now = docs.iter().find(|d| d.key == j.doc.key);
            now.is_some_and(|d| d.purges != j.doc.purges)
        }) {
            j.stop.store(true, Ordering::Relaxed);
            let _ = self.finish(true);
        }
        let stale = docs
            .iter()
            .find(|d| self.kept.get(&d.key).is_some_and(|k| k.2 != d.purges))
            .cloned();
        let done = self.finish(false);
        if done.is_err() {
            self.last = Instant::now();
        }
        done?;
        // A document that takes long to put together is copied less often.
        let wait = self.every.max(self.cost * 20);
        let since = self.last.elapsed();
        let paused = self.input.elapsed() >= PAUSE.min(self.every) || since >= wait * 2;
        if self.job.is_some() || (stale.is_none() && (since < wait || !paused)) {
            return Ok(());
        }
        let Some(doc) = stale.or_else(|| self.next(&docs)) else {
            self.last = Instant::now();
            return Ok(());
        };
        let start = Instant::now();
        let parts = window.document(doc.key).map(PdfDocument::snapshot_parts);
        self.cost = start.elapsed();
        let parts = parts
            .unwrap_or_else(|| Err("no document".into()))
            .map_err(io::Error::other);
        let begun = parts.and_then(|p| Ok((p, self.folder()?)));
        let (parts, dir) = match begun {
            Ok(b) => b,
            Err(e) => {
                self.last = Instant::now();
                return Err(e);
            }
        };
        let dir = dir.join(doc.key.to_string());
        let stop = Arc::new(AtomicBool::new(false));
        let (seen, copy) = (stop.clone(), doc.clone());
        let thread = std::thread::spawn(move || put(&dir, &copy, &parts, &seen));
        self.job = Some(Job { doc, stop, thread });
        Ok(())
    }

    /// Everything now, waiting for it.
    fn flush(&mut self, window: &dyn PdfWindow) -> io::Result<()> {
        let docs = window.unsaved_docs();
        self.drop_saved(&docs);
        let _ = self.finish(true);
        while let Some(doc) = self.next(&docs) {
            let parts = window
                .document(doc.key)
                .ok_or(io::ErrorKind::NotFound)?
                .snapshot_parts()
                .map_err(io::Error::other)?;
            let dir = self.folder()?.join(doc.key.to_string());
            put(&dir, &doc, &parts, &AtomicBool::new(false))?;
            self.kept
                .insert(doc.key, (doc.edits, doc.typing, doc.purges));
        }
        Ok(())
    }

    /// Look for what processes left that are gone, and hold it.
    fn find(&mut self) {
        for e in fs::read_dir(&self.base).into_iter().flatten().flatten() {
            let dir = e.path();
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let docs: Vec<LeftDoc> = fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| left_doc(&e.path()))
                .collect();
            let old = e.metadata().and_then(|m| m.modified());
            let old = old.is_ok_and(|t| t.elapsed().is_ok_and(|a| a > YOUNG));
            if docs.is_empty() && !old {
                continue;
            }
            // In use by a running one.
            let Ok(lock) = lock(&dir) else { continue };
            let left = Left { dir, lock, docs };
            if left.docs.is_empty() {
                left.remove();
            } else {
                self.left.push(left);
            }
        }
    }

    fn names(&self) -> Vec<String> {
        let docs = self.left.iter().flat_map(|l| &l.docs);
        docs.map(|d| {
            let p = d.path.as_deref().map(Path::to_string_lossy);
            p.map_or_else(|| d.name(), std::borrow::Cow::into_owned)
        })
        .collect()
    }

    /// The copy at `file` is opened (and has one of this process) or not wanted.
    fn remove(&mut self, file: &Path) {
        for l in &mut self.left {
            let n = l.docs.len();
            l.docs.retain(|d| d.file != file);
            if l.docs.len() < n {
                if let Some(dir) = file.parent() {
                    let _ = fs::remove_dir_all(dir);
                }
            }
        }
        let all = self.left.drain(..);
        let (gone, left): (Vec<Left>, Vec<Left>) = all.partition(|l| l.docs.is_empty());
        self.left = left;
        gone.into_iter().for_each(Left::remove);
    }

    /// Open the copy `doc`; false when it needs a password.
    fn open(
        &mut self,
        doc: &LeftDoc,
        password: &str,
        window: &mut dyn PdfWindow,
        m: &dyn TextMeasure,
    ) -> Result<bool, String> {
        let bytes = fs::read(&doc.file).map_err(|e| format!("{}: {e}", doc.file.display()))?;
        let fonts = bo_pdfread::standard_fonts();
        let pdf = match PdfDocument::open_with_password(bytes, fonts, password) {
            Err(e) if e.contains("password") => return Ok(false),
            r => r?,
        };
        window.open_recovered(pdf, &doc.name(), doc.path.clone(), &doc.typing, m);
        // Only once this process has a copy of its own.
        if self.flush(window).is_ok() {
            self.remove(&doc.file);
        }
        Ok(true)
    }

    fn end(mut self) {
        self.drop_saved(&[]);
        if let Some((dir, lock)) = self.dir.take() {
            drop(lock);
            for _ in 0..20 {
                if fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
}

impl Left {
    fn remove(self) {
        drop(self.lock);
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn left_doc(dir: &Path) -> Option<LeftDoc> {
    let file = copies(dir).next()?;
    let note = fs::read_to_string(dir.join(NOTE)).unwrap_or_default();
    let (path, typing) = note.split_once('\n').unwrap_or_default();
    Some(LeftDoc {
        file,
        path: (!path.is_empty()).then(|| path.into()),
        typing: typing.to_owned(),
    })
}

fn tell(window: &mut dyn PdfWindow, r: &mut Recovery, e: &io::Error) {
    // Once: the next try may work, and the user has the document itself.
    if !std::mem::replace(&mut r.told, true) {
        let text = window.text("pdfRecover38.failed", &[("error", &e.to_string())]);
        window.set_status(&text);
    }
}

/// At the start of the window: offer what a crash left.
pub fn start(window: &mut dyn PdfWindow) {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let base = PathBuf::from(local)
        .join("BlueOffice")
        .join("Recovery")
        .join(window.app());
    // A shorter time for tests.
    let every = std::env::var("BLUEOFFICE_RECOVER_MS").ok();
    let every = every.and_then(|v| v.parse().ok());
    let mut r = Recovery::new(base, every.map_or(EVERY, Duration::from_millis));
    r.find();
    let names = r.names();
    if !names.is_empty() {
        window.offer_recovery(&names);
    }
    if let Ok(mut own) = OWN.lock() {
        *own = Some(r);
    }
}

/// The user typed or clicked.
pub fn used() {
    if let Some(r) = OWN.lock().ok().as_mut().and_then(|o| o.as_mut()) {
        r.input = Instant::now();
    }
}

/// Every tenth of a second.
pub fn tick(window: &mut dyn PdfWindow) {
    if let Some(r) = OWN.lock().ok().as_mut().and_then(|o| o.as_mut()) {
        if let Err(e) = r.tick(window) {
            tell(window, r, &e);
        }
    }
}

/// The session ends: everything is kept now.
pub fn flush(window: &mut dyn PdfWindow) {
    if let Some(r) = OWN.lock().ok().as_mut().and_then(|o| o.as_mut()) {
        if let Err(e) = r.flush(window) {
            tell(window, r, &e);
        }
    }
}

/// The answer to the question of [`start`].
pub fn answer(open: bool, window: &mut dyn PdfWindow, m: &dyn TextMeasure) {
    let mut own = OWN.lock().ok();
    let Some(r) = own.as_mut().and_then(|o| o.as_mut()) else {
        return;
    };
    let docs: Vec<LeftDoc> = r.left.iter().flat_map(|l| l.docs.clone()).collect();
    for d in docs {
        if !open {
            r.remove(&d.file);
            continue;
        }
        match r.open(&d, "", window, m) {
            Ok(true) => {}
            Ok(false) => window.password_needed(&d.file),
            Err(e) => window.set_status(&e),
        }
    }
}

/// `path` is such a copy, opened with its password: whether it was (`None`: another file).
pub fn unlock(
    path: &Path,
    password: &str,
    window: &mut dyn PdfWindow,
    m: &dyn TextMeasure,
) -> Option<Result<(), String>> {
    let mut own = OWN.lock().ok()?;
    let r = own.as_mut()?;
    let mut docs = r.left.iter().flat_map(|l| &l.docs);
    let doc = docs.find(|d| d.file == path)?.clone();
    Some(r.open(&doc, password, window, m).and_then(|open| {
        // The words the ordinary way says it with.
        open.then_some(())
            .ok_or_else(|| "the password is not correct".into())
    }))
}

/// The window has closed in the normal way.
pub fn close() {
    if let Some(r) = OWN.lock().ok().and_then(|mut o| o.take()) {
        r.end();
    }
}

#[cfg(test)]
#[path = "reader_recover38_tests.rs"]
mod tests;
