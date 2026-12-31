//! BlueEditor round 28: several files at once. Optimize Multiple Files with its Output Options,
//! and PDF Portfolio from a list of files or blank. The two dialogs share one list (measured on
//! the reference at 125 %, `docs/ui/REPORT-editor.md` round 28); the work runs on a thread and
//! its answers come in on the window's tick.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{
    button, check, edit, group, label, label_on, radio, rlabel, Ctl, Form, Look28, On, Row28, Val,
};
use crate::editor_portfolio::{size_label, PortfolioView};
use crate::editor_window::EditorWindow;
use crate::filejobs28::{changed, name_ok, open_plain, write_whole, Job28, Output28};
use crate::reader_window::ReaderRequest;
use bo_pdfread::PdfDocument;
use std::path::{Path, PathBuf};

/// Dialogs of round 28.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dlg28 {
    /// Optimize Multiple Files.
    Optimize,
    /// Recognize Text in several files (round 39).
    Recognize,
    /// Its Output Options.
    Output,
    /// Create Portfolio.
    Portfolio,
    /// New Index Definition.
    Index,
    /// Manage Embedded Index (round 30).
    Embedded,
    /// Action Wizard: the steps of an action, a text asked for on the way, the list of
    /// actions.
    Action,
    ActionText(TextFor28),
    Manage,
}

/// What the text typed into a small dialog becomes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextFor28 {
    Panel,
    Note,
    Name,
}

/// A file of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File28 {
    pub path: PathBuf,
    size: u64,
    /// The last change as shown and as a PDF date.
    date: (String, String),
    /// What came of it.
    note: String,
}

impl File28 {
    pub(crate) fn of(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            size: std::fs::metadata(path).map_or(0, |m| m.len()),
            date: changed(path),
            note: String::new(),
        }
    }
}

/// What came of one file: bytes before and after, or the reason it was left alone.
type Done = Result<(u64, u64), String>;
/// A portfolio's bytes and the names of the files that could not be read.
type Folio = Result<(Vec<u8>, Vec<String>), String>;

#[derive(Debug, Default)]
pub(crate) struct Multi28 {
    pub files: Vec<File28>,
    pub out: Output28,
    /// The list `out` was chosen for.
    out_for: Option<Dlg28>,
    pub(crate) job: Option<Job28<Done>>,
    /// A portfolio being put together.
    folio: Option<Job28<Folio>>,
}

impl Multi28 {
    /// What came of file `k`.
    pub(crate) fn note(&mut self, k: usize, note: String) {
        if let Some(f) = self.files.get_mut(k) {
            f.note = note;
        }
    }
}

/// Optimize `from` with the settings of Reduce File Size and write the result to `to`.
fn optimize(from: &Path, to: &Path, overwrite: bool) -> Done {
    if to.exists() && !overwrite {
        return Err("pdfRound28.exists".into());
    }
    let (mut doc, before) = open_plain(from)?;
    let o = crate::editor_opt10::reduced(0);
    let enc = |rgba: &[u8], w: u32, h: u32, q: u8| bo_raster::jpeg::encode_jpeg(rgba, w, h, q);
    let (bytes, _) = doc.optimize10(&o, &enc)?;
    // Never larger than it was, and never a file that no longer opens.
    let sound = PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts())
        .is_ok_and(|d| d.page_count() == doc.page_count());
    if bytes.len() < before && sound {
        write_whole(to, &bytes)?;
        return Ok((before as u64, bytes.len() as u64));
    }
    if to != from {
        let old = std::fs::read(from).map_err(|e| e.to_string())?;
        write_whole(to, &old)?;
    }
    Ok((before as u64, before as u64))
}

/// A portfolio of `files` with a cover page saying what it is.
pub(crate) fn portfolio(
    files: &[(PathBuf, String)],
    cover: &[String],
) -> Result<(Vec<u8>, Vec<String>), String> {
    let blank = crate::editor_actions::blank_pdf();
    let mut d = PdfDocument::open(blank, bo_pdfread::standard_fonts())?;
    d.make_portfolio()?;
    let (mut got, mut missed) = (Vec::new(), Vec::new());
    for (path, date) in files {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        match std::fs::read(path) {
            Ok(b) => got.push((name.into_owned(), b, date.clone())),
            Err(_) => missed.push(name.into_owned()),
        }
    }
    if !got.is_empty() {
        d.embed_in(&got, 0, &crate::filejobs28::now28())?;
    }
    d.write_cover(0, cover)?;
    Ok((d.save()?, missed))
}

impl EditorWindow {
    /// Commands of the File page's tiles; false when `cmd` is another one.
    pub(crate) fn multi28_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "multi28.optimize" => {
                self.open_files28(Dlg28::Optimize);
            }
            "folio28.files" => {
                self.open_files28(Dlg28::Portfolio);
            }
            "folio28.blank" => self.make_folio28(),
            _ => return false,
        }
        true
    }

    pub(crate) fn open_files28(&mut self, what: Dlg28) {
        let (title, size) = match what {
            Dlg28::Optimize => ("pdfRound28.optimizeTitle", (895.0, 533.0)),
            Dlg28::Recognize => ("pdfEditor.recognizeText", (895.0, 533.0)),
            _ => ("pdfRound28.folioTitle", (706.0, 472.0)),
        };
        self.multi28.files.clear();
        if what != Dlg28::Portfolio && self.multi28.out_for.replace(what) != Some(what) {
            self.multi28.out = Output28::default();
            if what == Dlg28::Recognize {
                // The files stay; what was read goes beside them.
                self.multi28.out.after = "_ocr".into();
                self.multi28.out.overwrite = false;
            }
        }
        let f = Form::new(self.t(title), size, Vec::new());
        self.form8.push((f, FormWhat::D28(what)));
        self.files_fill28();
    }

    /// Controls and rows of the open file list.
    pub(crate) fn files_fill28(&mut self) {
        let Some((f, FormWhat::D28(what))) = self.form8.last() else {
            return;
        };
        let what = *what;
        let sel = f.pick("list28").min(self.multi28.files.len());
        let busy = self.multi28.job.is_some() || self.multi28.folio.is_some() || self.ocr39.busy();
        let on = |b: bool| if b && !busy { On::Always } else { On::Never };
        let n = self.multi28.files.len();
        let t = |k: &str| self.t(k);
        let mut c = Vec::new();
        let (list, cols, y): ([f32; 4], Vec<(&str, f32)>, f32) = match what {
            Dlg28::Optimize | Dlg28::Recognize => {
                c.push(Ctl::Box {
                    r: [13.0, 69.0, 871.0, 415.0],
                });
                c.push(button(
                    "out28",
                    [10.0, 488.0, 131.0, 30.0],
                    t("pdfRound28.outputOptions"),
                    on(true),
                ));
                (
                    [24.0, 80.0, 849.0, 356.0],
                    vec![
                        ("pdfEditor.colName", 156.0),
                        ("pdfRound28.location", 181.0),
                        ("pdfEditor.colSize", 106.0),
                        ("pdfEditor.colModified", 150.0),
                        ("pdfRound28.result", 256.0),
                    ],
                    443.0,
                )
            }
            Dlg28::Portfolio => (
                [16.0, 82.0, 674.0, 300.0],
                vec![
                    ("pdfEditor.colName", 168.0),
                    ("pdfRound28.location", 168.0),
                    ("pdfEditor.colSize", 168.0),
                    ("pdfEditor.colModified", 170.0),
                ],
                389.0,
            ),
            _ => return,
        };
        let x = if matches!(what, Dlg28::Optimize | Dlg28::Recognize) {
            24.0
        } else {
            16.0
        };
        let right = list[0] + list[2];
        c.push(button(
            "add28",
            [
                x - 11.0 + 11.0 * f32::from(u8::from(x < 20.0)),
                if x < 20.0 { 45.0 } else { 32.0 },
                93.0,
                30.0,
            ],
            t("pdfRound28.addFiles"),
            on(true),
        ));
        let total = t("pdfRound28.total").replace("{{n}}", &n.to_string());
        let ty = if x < 20.0 { 60.0 } else { 47.0 };
        c.push(rlabel(right, ty, total, On::Always));
        c.push(Ctl::Table {
            r: list,
            cols: cols.iter().map(|(k, w)| (t(k), *w)).collect(),
            rows: Vec::new(),
        });
        c.push(Ctl::ListBox {
            id: "list28",
            r: [list[0], list[1] + 27.0, list[2], list[3] - 27.0],
            items: vec![String::new(); n],
            on: On::Always,
        });
        c.push(button(
            "up28",
            [x, y, 93.0, 30.0],
            t("pdfRound28.moveUp"),
            on(sel > 1),
        ));
        c.push(button(
            "down28",
            [x + 100.0, y, 98.0, 30.0],
            t("pdfRound28.moveDown"),
            on(sel > 0 && sel < n),
        ));
        c.push(button(
            "remove28",
            [x + 205.0, y, 93.0, 30.0],
            t("pdfRound28.remove"),
            on(sel > 0),
        ));
        let (ok, oy, ox) = if matches!(what, Dlg28::Optimize | Dlg28::Recognize) {
            (t("pdfReader.ok"), 489.0, 688.0)
        } else {
            (t("pdfEditor.bsCreate"), 427.0, 497.0)
        };
        c.push(button("ok", [ox, oy, 93.0, 28.0], ok, on(n > 0)));
        let close = if busy {
            t("pdfRound28.stop")
        } else {
            t("pdfReader.cancel")
        };
        c.push(button(
            "cancel",
            [ox + 100.0, oy, 93.0, 28.0],
            close,
            On::Always,
        ));
        let rows = self
            .multi28
            .files
            .iter()
            .map(|f| {
                let name = f.path.file_name().unwrap_or_default().to_string_lossy();
                let dir = f.path.parent().unwrap_or(Path::new("")).to_string_lossy();
                let size = size_label(usize::try_from(f.size).unwrap_or(usize::MAX));
                let cells = [
                    name.into_owned(),
                    dir.into_owned(),
                    size,
                    f.date.0.clone(),
                    f.note.clone(),
                ];
                Row28 {
                    cols: cols.iter().map(|c| c.1).zip(cells).collect(),
                    ..Row28::default()
                }
            })
            .collect();
        if let Some((f, _)) = self.form8.last_mut() {
            f.ctls = c;
            f.looks.insert("list28", Look28 { height: 26.0, rows });
            f.set("list28", Val::Pick(sel));
        }
    }

    /// Files picked for the list, one call each.
    pub(crate) fn picked28(&mut self, purpose: &str, path: &Path) -> bool {
        match purpose {
            "multi28" => {
                let mine = &mut self.multi28.files;
                if !mine.iter().any(|f| f.path == path) {
                    mine.push(File28::of(path));
                }
                self.files_fill28();
            }
            "out28" => {
                if let Some((f, FormWhat::D28(Dlg28::Output))) = self.form8.last_mut() {
                    f.set("dir", Val::Text(path.to_string_lossy().into_owned()));
                    f.set("where", Val::Pick(1));
                }
            }
            "folio28" => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                match std::fs::read(path) {
                    Ok(b) => self.folio_put29(&[(name.into_owned(), b, changed(path).1)]),
                    Err(e) => self.set_status(&format!("{name}: {e}")),
                }
            }
            _ => return false,
        }
        true
    }

    /// Buttons of the round's dialogs; false when another dialog is on top.
    pub(crate) fn d28_button(&mut self, id: &'static str) -> bool {
        let Some((_, FormWhat::D28(what))) = self.form8.last() else {
            return false;
        };
        match *what {
            Dlg28::Index => self.index28_button(id),
            Dlg28::Embedded => self.embed_button30(id),
            Dlg28::Action => self.action28_button(id),
            Dlg28::ActionText(t) => self.text28_button(id, t),
            Dlg28::Manage => self.manage28_button(id),
            w => self.multi28_button(id, w),
        }
    }

    /// Buttons of the two lists and of Output Options.
    pub(crate) fn multi28_button(&mut self, id: &str, what: Dlg28) -> bool {
        let sel = self.form8.last().map_or(0, |(f, _)| f.pick("list28"));
        match (id, what) {
            ("add28", _) => {
                let filters = if matches!(what, Dlg28::Optimize | Dlg28::Recognize) {
                    vec![("PDF (*.pdf)".into(), "*.pdf".into())]
                } else {
                    vec![(self.t("pdfRound28.allFiles"), "*.*".into())]
                };
                self.push(ReaderRequest::PickFile {
                    purpose: "multi28.pathlist".into(),
                    filters,
                });
            }
            ("up28" | "down28", _) => {
                let to = if id == "up28" { sel - 1 } else { sel + 1 };
                if sel > 0 && to > 0 && to <= self.multi28.files.len() {
                    self.multi28.files.swap(sel - 1, to - 1);
                    if let Some((f, _)) = self.form8.last_mut() {
                        f.set("list28", Val::Pick(to));
                    }
                }
                self.files_fill28();
            }
            ("remove28", _) => {
                if sel > 0 && sel <= self.multi28.files.len() {
                    self.multi28.files.remove(sel - 1);
                }
                self.files_fill28();
            }
            ("out28", _) => self.open_output28(),
            ("browse28", _) => self.push(ReaderRequest::PickFile {
                purpose: "out28.dirpath".into(),
                filters: Vec::new(),
            }),
            ("ok", Dlg28::Output) => self.output_ok28(),
            ("ok", Dlg28::Optimize) if self.multi28.job.is_none() => self.run_multi28(),
            ("ok", Dlg28::Recognize) => self.files_ok39(),
            ("cancel", Dlg28::Recognize) if self.ocr39.busy() => self.stop_files39(),
            ("ok", Dlg28::Portfolio) if self.multi28.folio.is_none() => self.make_folio28(),
            ("cancel", Dlg28::Optimize) if self.multi28.job.is_some() => {
                // The file in hand is finished; the rest stay as they are.
                self.multi28.job = None;
                self.files_fill28();
            }
            ("cancel", _) => {
                self.multi28.folio = None;
                self.form8.pop();
            }
            _ => {}
        }
        true
    }

    fn open_output28(&mut self) {
        let t = |k: &str| self.t(k);
        let o = &self.multi28.out;
        let c = vec![
            group(t("pdfRound28.targetFolder"), [16.0, 45.0, 459.0, 140.0]),
            radio("where", 0, 28.0, 88.0, t("pdfRound28.sameFolder")),
            radio("where", 1, 28.0, 121.0, t("pdfRound28.otherFolder")),
            button(
                "browse28",
                [260.0, 106.0, 98.0, 30.0],
                t("pdfSearch9.browse"),
                On::Always,
            ),
            edit("dir", [28.0, 143.0, 435.0, 28.0], On::If("where", 1)),
            group(t("pdfRound28.fileNaming"), [16.0, 192.0, 459.0, 232.0]),
            radio("names", 0, 28.0, 242.0, t("pdfRound28.keepNames")),
            radio("names", 1, 28.0, 278.0, t("pdfRound28.addToNames")),
            label_on(28.0, 313.0, t("pdfRound28.before"), On::If("names", 1)),
            edit("before", [28.0, 337.0, 123.0, 28.0], On::If("names", 1)),
            label_on(
                158.0,
                351.0,
                t("pdfRound28.originalName"),
                On::If("names", 1),
            ),
            label_on(306.0, 313.0, t("pdfRound28.after"), On::If("names", 1)),
            edit("after", [306.0, 337.0, 124.0, 28.0], On::If("names", 1)),
            label(437.0, 351.0, ".pdf".into()),
            check("over", 28.0, 391.0, t("pdfRound28.overwrite")),
            button(
                "ok",
                [282.0, 432.0, 93.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [382.0, 432.0, 93.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let dir = o.folder.as_deref().unwrap_or(Path::new(""));
        let named = !(o.before.is_empty() && o.after.is_empty());
        let f = Form::new(t("pdfRound28.outputTitle"), (491.0, 477.0), c)
            .with("where", Val::Pick(usize::from(o.folder.is_some())))
            .with("dir", Val::Text(dir.to_string_lossy().into_owned()))
            .with("names", Val::Pick(usize::from(named)))
            .with("before", Val::Text(o.before.clone()))
            .with("after", Val::Text(o.after.clone()))
            .with("over", Val::Pick(usize::from(o.overwrite)));
        self.form8.push((f, FormWhat::D28(Dlg28::Output)));
    }

    /// OK of Output Options: a folder that is not there or a name Windows cannot have keeps
    /// the dialog open.
    fn output_ok28(&mut self) {
        let Some((f, _)) = self.form8.last() else {
            return;
        };
        let named = f.pick("names") == 1;
        let part = |id: &str| if named { f.text(id) } else { String::new() };
        let o = Output28 {
            folder: (f.pick("where") == 1).then(|| PathBuf::from(f.text("dir").trim())),
            before: part("before"),
            after: part("after"),
            overwrite: f.pick("over") == 1,
        };
        if o.folder.as_ref().is_some_and(|d| !d.is_dir()) {
            self.message18("pdfRound28.outputTitle", &self.t("pdfRound28.noFolder"));
        } else if !name_ok(&o.before) || !name_ok(&o.after) {
            self.message18("pdfRound28.outputTitle", &self.t("pdfRound28.badName"));
        } else {
            self.multi28.out = o;
            self.form8.pop();
        }
    }

    /// The files of the list, where their results go and why one is left alone. Files that are
    /// open here are: their window would go on showing, and later save, what the file no longer
    /// is.
    pub(crate) fn targets28(&mut self) -> Vec<(PathBuf, PathBuf, Option<&'static str>)> {
        // Windows compares names without case.
        let low = |p: &Path| p.to_string_lossy().to_lowercase();
        let open: Vec<String> = self.r.open_paths28().iter().map(|p| low(p)).collect();
        let mut taken: Vec<String> = Vec::new();
        let mut list = Vec::new();
        for f in &mut self.multi28.files {
            f.note.clear();
            let to = self.multi28.out.target(&f.path);
            // Two files that would get one name: the second is told so, not written over the
            // first.
            let name = low(&to);
            let clash = if open.contains(&name) {
                Some("pdfRound28.isOpen")
            } else {
                taken.contains(&name).then_some("pdfRound28.sameName")
            };
            list.push((f.path.clone(), to, clash));
            taken.push(name);
        }
        list
    }

    /// Start optimizing the list.
    fn run_multi28(&mut self) {
        let over = self.multi28.out.overwrite;
        let list = self.targets28();
        self.multi28.job = Some(Job28::start(list, move |(from, to, clash)| match clash {
            Some(key) => Err((*key).to_owned()),
            None => optimize(from, to, over),
        }));
        self.files_fill28();
    }

    fn make_folio28(&mut self) {
        let files: Vec<(PathBuf, String)> = self
            .multi28
            .files
            .iter()
            .map(|f| (f.path.clone(), f.date.1.clone()))
            .collect();
        let from_list = matches!(
            self.form8.last(),
            Some((_, FormWhat::D28(Dlg28::Portfolio)))
        );
        let files = if from_list { files } else { Vec::new() };
        let cover = [
            self.t("pdfRound28.folioCover"),
            self.t("pdfRound28.folioCover2"),
        ];
        self.multi28.folio = Some(Job28::start(vec![()], move |()| portfolio(&files, &cover)));
        self.files_fill28();
    }

    /// Take in what the threads finished; true when something changed.
    pub(crate) fn tick28(&mut self) -> bool {
        let mut changed = false;
        if let Some(job) = &self.multi28.job {
            let (got, over) = job.take();
            changed |= over || !got.is_empty();
            for (k, r) in got {
                let note = match r {
                    Ok((a, b)) if b < a => self
                        .t("pdfRound28.smaller")
                        .replace("{{size}}", &size_label(b as usize))
                        .replace("{{pct}}", &((a - b) * 100 / a.max(1)).to_string()),
                    Ok(_) => self.t("pdfRound28.notSmaller"),
                    Err(e) if e.starts_with("pdf") => self.t(&e),
                    Err(e) => e,
                };
                if let Some(f) = self.multi28.files.get_mut(k) {
                    f.note = note;
                }
            }
            if over {
                self.multi28.job = None;
            }
            if changed {
                self.files_fill28();
            }
        }
        if let Some(job) = &self.multi28.folio {
            let (mut got, over) = job.take();
            if let Some((_, r)) = got.pop() {
                changed = true;
                self.multi28.folio = None;
                if matches!(
                    self.form8.last(),
                    Some((_, FormWhat::D28(Dlg28::Portfolio)))
                ) {
                    self.form8.pop();
                }
                match r {
                    Ok((bytes, missed)) => {
                        let name = format!("{}.pdf", self.t("pdfRound28.folioName"));
                        self.push(ReaderRequest::OpenDocument { name, bytes });
                        if !missed.is_empty() {
                            let s = self
                                .t("pdfRound28.notRead")
                                .replace("{{names}}", &missed.join(", "));
                            self.set_status(&s);
                        }
                    }
                    Err(e) => self.set_status(&e),
                }
            } else if over {
                self.multi28.folio = None;
            }
        }
        changed | self.index28_tick() | self.embed_tick30() | self.run29_tick()
    }

    /// Show the open portfolio's files as they are now.
    pub(crate) fn portfolio_refresh28(&mut self) {
        let Some(old) = self.five.portfolio.as_ref() else {
            return;
        };
        if Some(old.tab) != self.r.key_base() {
            return;
        }
        let old = old.clone();
        self.portfolio_opened();
        self.folio29.forget();
        if let Some(p) = self.five.portfolio.as_mut() {
            let known = |id: &u32| p.folders.iter().any(|f| f.id == *id);
            let folder = Some(old.folder).filter(known).unwrap_or(0);
            let chosen = old.chosen.filter(known);
            let selected = old.selected.filter(|s| *s < p.files.len());
            *p = PortfolioView {
                files: std::mem::take(&mut p.files),
                more: std::mem::take(&mut p.more),
                folders: std::mem::take(&mut p.folders),
                folder,
                chosen,
                selected,
                ..old
            };
            let picked = p.picked();
            self.folio29.show(picked);
        }
    }

    /// Add Files and Remove of the portfolio's list.
    pub(crate) fn portfolio_edit28(&mut self, add: bool) {
        if add {
            let filters = vec![(self.t("pdfRound28.allFiles"), "*.*".into())];
            self.push(ReaderRequest::PickFile {
                purpose: "folio28.pathlist".into(),
                filters,
            });
            return;
        }
        self.folio_remove29();
    }
}
