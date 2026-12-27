//! BlueEditor round 39: Recognize Text. The pictures of the pages go to the recognition program
//! beside the app (`bo-ocr`) on threads of their own; what it reads is put into the pages as
//! text nobody sees, under the picture, or as text that can be edited. Dialogs measured on the
//! reference at 125 % (`docs/ui/REPORT-editor.md` round 39).
use crate::editor_ask29::Dlg29;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{
    button, check, combo, edit, group, label, label_on, radio, rlabel, Ctl, Form, On, Val,
};
use crate::editor_multi28::Dlg28;
use crate::editor_policies36::Dlg36;
use crate::editor_window::EditorWindow;
use crate::filejobs28::{open_plain, write_whole, Job28};
use bo_ocr::{Grey, Line, Stop};
use bo_pdfread::{GreyPage, OcrLine, OcrOutput, OcrWord, PdfDocument, SaveOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};

/// Words the recognition is less sure of (of 100) are marked as doubtful.
pub(crate) const SURE: f32 = 80.0;
/// A page read with less than this is tried sideways and upside down too.
const POOR: f32 = 60.0;
/// Most recognition programs at once.
const MOST: usize = 4;
/// Pages put into the document per tick, so that the window goes on answering.
const PER_TICK: usize = 4;

/// Reads one picture.
pub(crate) type ReadPage = Box<dyn FnMut(&Grey<'_>) -> Result<Vec<Line>, String> + Send>;
/// Starts a recognition for some languages.
pub(crate) type Engine =
    Arc<dyn Fn(&[&'static str]) -> Result<(ReadPage, Option<Stop>), String> + Send + Sync>;

/// What the dialog asks.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Asked {
    pub languages: Vec<&'static str>,
    pub how: OcrOutput,
    /// Go through the doubtful words afterwards.
    pub find: bool,
}

impl Default for Asked {
    fn default() -> Self {
        Self {
            languages: bo_ocr::LANGUAGES.to_vec(),
            how: OcrOutput::Searchable,
            find: false,
        }
    }
}

/// What the threads say.
enum Said {
    Read(usize, Vec<OcrLine>, GreyPage),
    /// No picture on the page.
    Nothing,
    /// The page could not be read.
    Bad,
    /// The recognition cannot be started.
    Failed(String),
}

/// Ends the threads and the programs they use.
#[derive(Clone, Default)]
struct Halt {
    on: Arc<AtomicBool>,
    programs: Arc<Mutex<Vec<Stop>>>,
}

impl Halt {
    fn set(&self) {
        self.on.store(true, Ordering::Relaxed);
        let mut all = self.programs.lock().unwrap_or_else(PoisonError::into_inner);
        for p in all.drain(..) {
            p.stop();
        }
    }

    fn is_set(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Start a recognition that [`Halt::set`] ends.
    fn start(&self, engine: &Engine, languages: &[&'static str]) -> Result<ReadPage, String> {
        let (read, stop) = engine(languages)?;
        if let Some(s) = stop {
            let mut all = self.programs.lock().unwrap_or_else(PoisonError::into_inner);
            all.push(s);
        }
        if self.is_set() {
            // Stopped while it was starting.
            self.set();
        }
        Ok(read)
    }
}

/// Pages of the open document being read.
struct Run {
    rx: Receiver<Said>,
    halt: Halt,
    pages: usize,
    done: usize,
    /// Pages text went into, the words, how many of them are doubtful, pages not readable.
    filled: usize,
    words: usize,
    doubtful: usize,
    bad: usize,
    find: bool,
    how: OcrOutput,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.halt.set();
    }
}

/// Several files being read.
struct Files {
    job: Job28<Result<(usize, usize), String>>,
    halt: Halt,
}

impl Drop for Files {
    fn drop(&mut self) {
        self.halt.set();
    }
}

#[derive(Default)]
pub(crate) struct Ocr39 {
    asked: Asked,
    /// Waits for the answer about a signed document: pages and choices.
    waiting: Option<(Vec<usize>, Asked)>,
    run: Option<Run>,
    files: Option<Files>,
    /// In place of the program beside the app (tests).
    pub engine: Option<Engine>,
    pub suspects: crate::editor_suspect39::Suspects39,
}

impl Ocr39 {
    /// Files of the list are being read.
    pub(crate) fn busy(&self) -> bool {
        self.files.is_some()
    }

    fn engine(&self) -> Option<Engine> {
        self.engine.clone().or_else(|| {
            let program = bo_ocr::beside_app()?;
            Some(Arc::new(move |languages: &[&'static str]| {
                let mut r = bo_ocr::Reader::start(&program, languages)?;
                let stop = r.stopper();
                Ok((
                    Box::new(move |g: &Grey<'_>| r.read(g)) as ReadPage,
                    Some(stop),
                ))
            }))
        })
    }
}

/// How sure the reading of `lines` is, and the letters it has.
fn mark(lines: &[Line]) -> (f32, f32) {
    let (mut sum, mut letters) = (0.0, 0.0);
    for w in lines.iter().flat_map(|l| &l.words) {
        let n = w.text.chars().count() as f32;
        sum += w.confidence * n;
        letters += n;
    }
    (if letters > 0.0 { sum / letters } else { 0.0 }, letters)
}

/// The lines of `page` in points of the page. A page that makes little sense is tried on its
/// other sides: scans often lie sideways.
fn read_page(read: &mut ReadPage, page: &GreyPage) -> Result<Vec<OcrLine>, String> {
    let mut of = |p: &GreyPage| {
        read(&Grey {
            width: p.width,
            height: p.height,
            dots: &p.dots,
            dpi: p.dpi,
        })
    };
    let mut best = (0, of(page)?);
    let (sure, letters) = mark(&best.1);
    if sure < POOR {
        let mut most = sure * letters;
        for turns in [1, 3, 2] {
            let lines = of(&page.turned(turns))?;
            let (sure, letters) = mark(&lines);
            if sure >= POOR && sure * letters > most * 1.3 {
                most = sure * letters;
                best = (turns, lines);
            }
        }
    }
    let (turns, lines) = best;
    let at = |x: f32, y: f32| page.unturned(turns, x, y);
    let points = 72.0 / page.dpi as f32;
    let line = |l: Line| {
        let (a, b) = (
            at(l.baseline[0], l.baseline[1]),
            at(l.baseline[2], l.baseline[3]),
        );
        let word = |w: bo_ocr::Word| {
            let (a, b) = (at(w.rect[0], w.rect[1]), at(w.rect[2], w.rect[3]));
            OcrWord {
                rect: [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[0].max(b[0]),
                    a[1].max(b[1]),
                ],
                text: w.text,
                confidence: w.confidence,
            }
        };
        OcrLine {
            baseline: [a[0], a[1], b[0], b[1]],
            x_height: (l.height - l.down - l.up).max(1.0) * points,
            words: l.words.into_iter().map(word).collect(),
        }
    };
    Ok(lines.into_iter().map(line).collect())
}

/// Read the pages that come from `pages` until there are no more.
fn read_pages(
    pages: &Mutex<Receiver<(usize, GreyPage)>>,
    tx: &SyncSender<Said>,
    engine: &Engine,
    languages: &[&'static str],
    halt: &Halt,
) {
    let mut read: Option<ReadPage> = None;
    loop {
        let next = pages.lock().unwrap_or_else(PoisonError::into_inner).recv();
        let Ok((page, grey)) = next else {
            return;
        };
        if halt.is_set() {
            return;
        }
        let r = match &mut read {
            Some(r) => r,
            None => match halt.start(engine, languages) {
                Ok(r) => read.insert(r),
                Err(e) => {
                    let _ = tx.send(Said::Failed(e));
                    return;
                }
            },
        };
        let said = if let Ok(lines) = read_page(r, &grey) {
            Said::Read(page, lines, grey)
        } else {
            // A damaged picture ends the program: the next page gets a new one.
            read = None;
            Said::Bad
        };
        if tx.send(said).is_err() {
            return;
        }
    }
}

/// Start reading `pages`, whose copy `bytes` is.
fn start(bytes: Vec<u8>, pages: Vec<usize>, asked: &Asked, engine: &Engine) -> Run {
    // Few pages wait in memory: one of 300 dpi takes 9 MB.
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    let (to_read, waiting) = std::sync::mpsc::sync_channel(1);
    let halt = Halt::default();
    let n = pages.len();
    let half = std::thread::available_parallelism().map_or(1, |c| c.get() / 2);
    let waiting = Arc::new(Mutex::new(waiting));
    for _ in 0..half.clamp(1, MOST).min(n) {
        let (waiting, tx, engine) = (Arc::clone(&waiting), tx.clone(), Arc::clone(engine));
        let (languages, halt) = (asked.languages.clone(), halt.clone());
        std::thread::spawn(move || read_pages(&waiting, &tx, &engine, &languages, &halt));
    }
    let stop = halt.clone();
    std::thread::spawn(move || {
        let mut doc = match PdfDocument::open(bytes, bo_pdfread::standard_fonts()) {
            Ok(d) => d,
            Err(e) => {
                let _ = tx.send(Said::Failed(e));
                return;
            }
        };
        for (k, page) in pages.into_iter().enumerate() {
            let gone = match doc.grey_page(k) {
                _ if stop.is_set() => true,
                Ok(Some(g)) => to_read.send((page, g)).is_err(),
                Ok(None) => tx.send(Said::Nothing).is_err(),
                Err(_) => tx.send(Said::Bad).is_err(),
            };
            if gone {
                return;
            }
        }
    });
    Run {
        rx,
        halt,
        pages: n,
        done: 0,
        filled: 0,
        words: 0,
        doubtful: 0,
        bad: 0,
        find: asked.find,
        how: asked.how,
    }
}

/// Recognize the text of the file `from` and write it as `to`: the words, and how many of them
/// are doubtful.
fn recognize_file(
    (from, to): (&Path, &Path),
    overwrite: bool,
    how: OcrOutput,
    halt: &Halt,
    mut read: impl FnMut(&GreyPage) -> Result<Vec<OcrLine>, String>,
) -> Result<(usize, usize), String> {
    const STOPPED: &str = "pdfOcr39.stopped";
    if to.exists() && !overwrite {
        return Err("pdfRound28.exists".into());
    }
    let (mut doc, _) = open_plain(from)?;
    let n = doc.page_count();
    let (mut words, mut doubtful) = (0, 0);
    for i in 0..n {
        if halt.is_set() {
            return Err(STOPPED.into());
        }
        let Some(grey) = doc.grey_page(i)? else {
            continue;
        };
        let lines = read(&grey).map_err(|e| if halt.is_set() { STOPPED.into() } else { e })?;
        words += doc.put_recognized(i, &lines, how, SURE, &grey)?;
        doubtful += doc.suspects(i)?.len();
    }
    if words == 0 {
        return Err("pdfOcr39.nothing".into());
    }
    let bytes = doc.save()?;
    let sound = PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts())
        .is_ok_and(|d| d.page_count() == n);
    if !sound {
        return Err("pdfOcr39.unsound".into());
    }
    if halt.is_set() {
        return Err(STOPPED.into());
    }
    write_whole(to, &bytes)?;
    Ok((words, doubtful))
}

impl EditorWindow {
    /// Commands of the text recognition; false when `cmd` is another one.
    pub(crate) fn ocr39_command(&mut self, cmd: &str) -> bool {
        let none = self.view().is_none();
        match cmd {
            "conv.ocr" => self.menu10(
                &[
                    (
                        "ocr39.file",
                        "pdfOcr39.currentFile",
                        Some("file"),
                        none || self.r.locked33("ocr39.file"),
                    ),
                    (
                        "ocr39.files",
                        "pdfOcr39.multipleFiles",
                        Some("combine"),
                        false,
                    ),
                ],
                Vec::new(),
                "conv.ocr",
            ),
            "ocr39.file" if !none => self.open_ocr39(false),
            "ocr39.files" => {
                if self.has_engine39() {
                    self.open_files28(Dlg28::Recognize);
                }
            }
            "ed.ocr" | "conv.quickOcr" if !none => {
                let all = (0..self.page_total()).collect();
                self.ask39(all, Asked::default());
            }
            "conv.suspect" if !none => self.suspect39_menu(),
            "ocr39.first" => self.find39(),
            "ocr39.all" => self.all39(),
            _ => return false,
        }
        true
    }

    /// Whether the recognition program is there; says so when it is not.
    fn has_engine39(&mut self) -> bool {
        let there = self.ocr39.engine().is_some();
        if !there {
            let text = self
                .t("pdfOcr39.missing")
                .replace("{{name}}", bo_ocr::PROGRAM);
            self.notice36(self.t("pdfEditor.recognizeText"), text);
        }
        there
    }

    /// The Recognize Text dialog: for the open document, or for the files of the list.
    fn open_ocr39(&mut self, files: bool) {
        if !self.has_engine39() {
            return;
        }
        let t = |k: &str| self.t(k);
        let n = self.page_total();
        let mut c = Vec::new();
        let mut y = 45.0;
        if !files {
            let to = On::If("range", 2);
            c.extend([
                group(t("pdfEditor8.pageRange"), [18.0, y, 545.0, 122.0]),
                radio("range", 0, 34.0, 76.0, t("pdfRound29.currentPage")),
                radio("range", 1, 34.0, 107.0, t("pdfEditor8.allPages")),
                radio("range", 2, 34.0, 138.0, t("pdfOcr39.pagesFrom")),
                edit("from", [150.0, 124.0, 65.0, 28.0], to),
                label_on(226.0, 138.0, t("pdfOcr39.to"), to),
                edit("to", [256.0, 124.0, 65.0, 28.0], to),
                label_on(
                    332.0,
                    138.0,
                    t("pdfOcr39.of").replace("{{n}}", &n.to_string()),
                    to,
                ),
            ]);
            y = 178.0;
        }
        c.extend([
            group(t("pdfOcr39.language"), [18.0, y, 545.0, 92.0]),
            check("vie", 34.0, y + 31.0, t("pdfOcr39.vietnamese")),
            check("eng", 34.0, y + 62.0, t("pdfOcr39.english")),
        ]);
        y += 103.0;
        c.extend([
            group(t("pdfOcr39.settings"), [18.0, y, 545.0, 118.0]),
            rlabel(142.0, y + 34.0, t("pdfOcr39.output"), On::Always),
            combo(
                "how",
                [150.0, y + 20.0, 396.0, 28.0],
                vec![t("pdfOcr39.searchable"), t("pdfOcr39.editable")],
                On::Always,
            ),
            label(150.0, y + 62.0, t("pdfOcr39.kept")),
        ]);
        if !files {
            c.push(check("find", 34.0, y + 92.0, t("pdfOcr39.findAll")));
        }
        y += 130.0;
        c.extend(self.ok_cancel(y, 372.0));
        let a = self.ocr39.asked.clone();
        let on = |l: &str| Val::Pick(usize::from(a.languages.contains(&l)));
        let f = Form::new(t("pdfEditor.recognizeText"), (581.0, y + 44.0), c)
            .with("range", Val::Pick(1))
            .with("from", Val::Text("1".into()))
            .with("to", Val::Text(n.to_string()))
            .with("vie", on("vie"))
            .with("eng", on("eng"))
            .with("how", Val::Pick(usize::from(a.how == OcrOutput::Editable)))
            .with("find", Val::Pick(usize::from(a.find)));
        self.form8.push((f, FormWhat::D36(Dlg36::Ocr(files))));
    }

    /// Buttons of the dialog.
    pub(crate) fn ocr39_button(&mut self, id: &str, files: bool) {
        if id == "cancel" {
            self.form8.pop();
        }
        let (Some((f, _)), "ok") = (self.form8.last(), id) else {
            return;
        };
        let languages: Vec<&'static str> = (bo_ocr::LANGUAGES.into_iter())
            .filter(|l| f.pick(l) == 1)
            .collect();
        let asked = Asked {
            languages,
            how: if f.pick("how") == 1 {
                OcrOutput::Editable
            } else {
                OcrOutput::Searchable
            },
            find: f.pick("find") == 1,
        };
        let n = self.page_total();
        let page = |id: &str| f.text(id).trim().parse::<usize>().ok();
        let pages = match f.pick("range") {
            0 => self
                .view()
                .map(|v| v.current_page()..v.current_page() + 1)
                .unwrap_or_default(),
            1 => 0..n,
            _ => match (page("from"), page("to")) {
                (Some(a), Some(b)) if a >= 1 && a <= b && b <= n => a - 1..b,
                _ => 0..0,
            },
        };
        let title = "pdfEditor.recognizeText";
        if asked.languages.is_empty() {
            self.message18(title, &self.t("pdfOcr39.noLanguage"));
            return;
        }
        if !files && pages.is_empty() {
            let text = self.t("pdfOcr39.badPages").replace("{{n}}", &n.to_string());
            self.message18(title, &text);
            return;
        }
        self.form8.pop();
        self.ocr39.asked = asked.clone();
        if files {
            self.run_files39(&asked);
        } else {
            self.ask39(pages.collect(), asked);
        }
    }

    /// Start, or ask first when the document is signed: any change ends its signatures.
    fn ask39(&mut self, pages: Vec<usize>, asked: Asked) {
        if !self.has_engine39() || pages.is_empty() {
            return;
        }
        let signed = self.view().is_some_and(|v| v.doc().has_signature());
        self.ocr39.waiting = Some((pages, asked));
        if signed {
            let text = self.t("pdfOcr39.signed");
            self.ask29(Dlg29::Signed39, "pdfEditor.recognizeText", &text);
        } else {
            self.run39();
        }
    }

    /// Read the pages that wait for it.
    pub(crate) fn run39(&mut self) {
        let (Some((pages, asked)), Some(engine)) = (self.ocr39.waiting.take(), self.ocr39.engine())
        else {
            return;
        };
        self.edit.reset(self.r.view_mut());
        // A copy without protection, only in memory.
        let copy = self.with_doc(|d| d.extract_pages(&pages, SaveOptions::default()));
        match copy {
            Ok(bytes) => {
                self.ocr39.run = Some(start(bytes, pages, &asked, &engine));
                self.progress39();
            }
            Err(e) => self.notice36(self.t("pdfEditor.recognizeText"), e),
        }
    }

    /// The dialog that shows how far it is.
    fn progress39(&mut self) {
        let Some(run) = &self.ocr39.run else {
            return;
        };
        let line = self
            .t("pdfOcr39.reading")
            .replace("{{n}}", &(run.done + 1).min(run.pages).to_string())
            .replace("{{total}}", &run.pages.to_string());
        let c = vec![
            label(24.0, 66.0, line),
            Ctl::Progress {
                r: [24.0, 86.0, 412.0, 20.0],
                done: run.done as f32 / run.pages.max(1) as f32,
            },
            button(
                "cancel",
                [345.0, 124.0, 91.0, 28.0],
                self.t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let new = Form::new(self.t("pdfEditor.recognizeText"), (460.0, 168.0), c);
        match self.form8.last_mut() {
            Some((f, FormWhat::D36(Dlg36::OcrRun))) => f.ctls = new.ctls,
            _ => self.form8.push((new, FormWhat::D36(Dlg36::OcrRun))),
        }
    }

    /// Cancel: the document is as it was before.
    pub(crate) fn stop39(&mut self) {
        self.form8.pop();
        if let Some(run) = self.ocr39.run.take() {
            if run.filled > 0 {
                let _ = self.doc_edit(|d| {
                    d.undo();
                    Ok(())
                });
                self.after_doc_edit();
            }
        }
    }

    /// Take in what was read; true when something changed.
    pub(crate) fn tick39(&mut self) -> bool {
        self.tick_files39() | self.tick_pages39()
    }

    fn tick_pages39(&mut self) -> bool {
        let Some(mut run) = self.ocr39.run.take() else {
            return false;
        };
        let (mut changed, mut over, mut failed) = (false, false, None);
        for _ in 0..PER_TICK {
            match run.rx.try_recv() {
                Ok(Said::Read(page, lines, grey)) => {
                    let how = run.how;
                    let put = self.doc_edit(|d| {
                        let n = d.put_recognized(page, &lines, how, SURE, &grey)?;
                        Ok((n, d.suspects(page)?.len()))
                    });
                    match put {
                        Ok((0, _)) => {}
                        Ok((n, doubtful)) => {
                            run.filled += 1;
                            run.words += n;
                            run.doubtful += doubtful;
                            if run.filled > 1 {
                                // All pages are one step.
                                let _ = self.doc_edit(|d| {
                                    d.merge_last_steps(2);
                                    Ok(())
                                });
                            }
                        }
                        Err(_) => run.bad += 1,
                    }
                }
                Ok(Said::Nothing) => {}
                Ok(Said::Bad) => run.bad += 1,
                Ok(Said::Failed(e)) => {
                    failed = Some(e);
                    over = true;
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    over = true;
                    break;
                }
            }
            run.done += 1;
            changed = true;
        }
        if over {
            self.over39(&run, failed);
            return true;
        }
        self.ocr39.run = Some(run);
        if changed {
            self.progress39();
        }
        changed
    }

    /// All pages were read: what came of it.
    fn over39(&mut self, run: &Run, failed: Option<String>) {
        if matches!(self.form8.last(), Some((_, FormWhat::D36(Dlg36::OcrRun)))) {
            self.form8.pop();
        }
        if run.filled > 0 {
            self.after_doc_edit();
        }
        let title = self.t("pdfEditor.recognizeText");
        if let Some(e) = failed {
            return self.notice36(title, e);
        }
        let s = self.r.strings();
        let bad = run.bad.to_string();
        if run.words == 0 {
            let text = if run.bad > 0 {
                s.fmt("pdfOcr39.unread", &[("n", &bad)])
            } else {
                self.t("pdfOcr39.nothing")
            };
            return self.notice36(title, text);
        }
        let (words, pages, doubtful) = (
            run.words.to_string(),
            run.filled.to_string(),
            run.doubtful.to_string(),
        );
        let mut text = s.fmt(
            "pdfOcr39.done",
            &[
                ("words", &words),
                ("pages", &pages),
                ("doubtful", &doubtful),
            ],
        );
        if run.bad > 0 {
            text = format!("{text} {}", s.fmt("pdfOcr39.unread", &[("n", &bad)]));
        }
        self.set_status(&text);
        if run.find && run.doubtful > 0 {
            self.find39();
        }
    }

    /// OK of the file list: ask how.
    pub(crate) fn files_ok39(&mut self) {
        if !self.ocr39.busy() {
            self.open_ocr39(true);
        }
    }

    /// Stop of the file list: the file in hand stays as it was.
    pub(crate) fn stop_files39(&mut self) {
        self.ocr39.files = None;
        self.files_fill28();
    }

    fn run_files39(&mut self, asked: &Asked) {
        let Some(engine) = self.ocr39.engine() else {
            return;
        };
        let list: Vec<(PathBuf, PathBuf, Option<&'static str>)> = self.targets28();
        let over = self.multi28.out.overwrite;
        let halt = Halt::default();
        let (stop, how, languages) = (halt.clone(), asked.how, asked.languages.clone());
        let mut read: Option<ReadPage> = None;
        let job = Job28::start(list, move |(from, to, clash)| {
            if let Some(key) = clash {
                return Err((*key).to_owned());
            }
            recognize_file((from.as_path(), to.as_path()), over, how, &stop, |g| {
                let mut r = match read.take() {
                    Some(r) => r,
                    None => stop.start(&engine, &languages)?,
                };
                let lines = read_page(&mut r, g)?;
                // After an error the next file gets a new program.
                read = Some(r);
                Ok(lines)
            })
        });
        self.ocr39.files = Some(Files { job, halt });
        self.files_fill28();
    }

    fn tick_files39(&mut self) -> bool {
        let Some(files) = &self.ocr39.files else {
            return false;
        };
        let (got, over) = files.job.take();
        if got.is_empty() && !over {
            return false;
        }
        for (k, r) in got {
            let note = match r {
                Ok((words, doubtful)) => self.r.strings().fmt(
                    "pdfOcr39.fileDone",
                    &[
                        ("words", &words.to_string()),
                        ("doubtful", &doubtful.to_string()),
                    ],
                ),
                Err(e) if e.starts_with("pdf") => self.t(&e),
                Err(e) => e,
            };
            self.multi28.note(k, note);
        }
        if over {
            self.ocr39.files = None;
        }
        self.files_fill28();
        true
    }
}

#[cfg(test)]
#[path = "editor_ocr39_tests.rs"]
pub(crate) mod tests;
