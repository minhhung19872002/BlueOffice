//! Round 38: Split Document as the reference does it: the parts go beside the file (or into the
//! folder of Output Options) without asking for each name, a message says how many there are,
//! nothing that is there already is written over, and more files can be split at once.
use crate::editor_dlg8::{page_groups, FormWhat};
use crate::editor_fields12::SplitOut;
use crate::editor_form8::{button, rlabel, Ctl, Form, Look28, On, Row28, Val};
use crate::editor_policies36::Dlg36;
use crate::editor_portfolio::size_label;
use crate::editor_window::EditorWindow;
use crate::reader_window::ReaderRequest;
use bo_pdfread::{LinkTarget, PdfDocument};
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub(crate) struct Split38 {
    /// Files of "Select More Files" (none: only the document shown), and the list being made.
    pub files: Vec<PathBuf>,
    draft: Vec<PathBuf>,
    /// What to say when the parts are written.
    told: Option<String>,
}

/// Page and title of the top-level bookmarks.
fn chapters(doc: &PdfDocument) -> Vec<(usize, String)> {
    let page = |t: Option<&LinkTarget>| match t {
        Some(LinkTarget::Page { index, .. }) => Some(*index),
        _ => None,
    };
    let all = doc.outline();
    all.iter()
        .filter_map(|o| Some((page(o.target.as_ref())?, o.title.clone())))
        .collect()
}

/// Parts under `limit` bytes; a page alone may be larger. The end of each is searched for: a
/// part made anew for every page of a long document took minutes.
fn by_size(doc: &PdfDocument, limit: usize) -> Vec<Vec<usize>> {
    let n = doc.page_count();
    let fits = |a: usize, b: usize| {
        let pages: Vec<usize> = (a..b).collect();
        let part = doc.extract_pages(&pages, doc.file_style());
        part.is_ok_and(|p| p.len() <= limit)
    };
    let (mut out, mut a) = (Vec::new(), 0);
    while a < n {
        // `good` pages fit, `bad` do not (or there are no more).
        let (mut good, mut step) = (a + 1, 1);
        let mut bad = n + 1;
        while good < n && bad > n {
            let to = (good + step).min(n);
            if fits(a, to) {
                good = to;
                step *= 2;
            } else {
                bad = to;
            }
        }
        while bad <= n && bad - good > 1 {
            let mid = good.midpoint(bad);
            if fits(a, mid) {
                good = mid;
            } else {
                bad = mid;
            }
        }
        out.push((a..good).collect());
        a = good;
    }
    out
}

/// Page groups of `doc` for the way chosen in the dialog.
fn groups(doc: &mut PdfDocument, f: &Form) -> Vec<Vec<usize>> {
    let n = doc.page_count();
    match f.pick("by") {
        0 => {
            let every = (f.num("pages", 1.0) as usize).max(1);
            (0..n)
                .step_by(every)
                .map(|s| (s..(s + every).min(n)).collect())
                .collect()
        }
        1 => by_size(doc, (f.num("mb", 1.0) * 1_048_576.0) as usize),
        2 => page_groups(&f.text("range"), n),
        3 => {
            let mut starts: Vec<usize> = chapters(doc).into_iter().map(|c| c.0).collect();
            starts.push(0);
            starts.sort_unstable();
            starts.dedup();
            let end = |k: usize| starts.get(k + 1).copied().unwrap_or(n);
            let parts = starts.iter().enumerate().map(|(k, s)| (*s..end(k)));
            parts
                .map(Iterator::collect)
                .filter(|g: &Vec<usize>| !g.is_empty())
                .collect()
        }
        _ => {
            // Blank pages separate the parts and are left out.
            let mut out: Vec<Vec<usize>> = vec![Vec::new()];
            for p in 0..n {
                let page = doc.render(p, bo_pdfread::RenderOptions::default());
                if page.is_ok_and(|p| p.list.commands.is_empty()) {
                    out.push(Vec::new());
                } else if let Some(last) = out.last_mut() {
                    last.push(p);
                }
            }
            out.retain(|g| !g.is_empty());
            out
        }
    }
}

/// The parts of `doc`, called `stem`, with their names.
fn parts(
    doc: &mut PdfDocument,
    stem: &str,
    f: &Form,
    out: &SplitOut,
) -> Result<Vec<(String, Vec<u8>)>, String> {
    let groups = groups(doc, f);
    let titles = if f.pick("by") == 3 {
        chapters(doc)
    } else {
        Vec::new()
    };
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, g) in groups.iter().enumerate() {
        let title = titles.iter().find(|t| Some(&t.0) == g.first());
        let mut name = out.name(stem, i + 1, title.map(|t| t.1.as_str()));
        // Two chapters of the same name.
        let taken = |n: &str| {
            let n = n.to_lowercase();
            files.iter().any(|f| f.0.to_lowercase() == n)
        };
        if taken(&name) {
            let base = name.strip_suffix(".pdf").unwrap_or(&name).to_owned();
            let mut all = (2..).map(|k| format!("{base} ({k}).pdf"));
            name = all.find(|n| !taken(n)).unwrap_or(name);
        }
        files.push((name, doc.extract_pages(g, doc.file_style())?));
    }
    Ok(files)
}

impl EditorWindow {
    /// Page groups of Split Document for the chosen way.
    #[cfg(test)]
    pub(crate) fn split_groups(&mut self, f: &Form) -> Vec<Vec<usize>> {
        self.r
            .view_mut()
            .map_or_else(Vec::new, |v| groups(v.doc_mut(), f))
    }

    /// OK of Split Document.
    pub(crate) fn split_ok(&mut self, f: &Form) {
        let own = self.r.path().map(Path::to_path_buf);
        let more = std::mem::take(&mut self.split38.files);
        let out = self.f12.out.clone();
        let title = self.t("pdfEditor8.splitTitle");
        let folder = out.dir.trim();
        if !folder.is_empty() && !Path::new(folder).is_dir() {
            return self.notice36(title, self.t("pdfRound28.noFolder"));
        }
        if own.is_none() && more.is_empty() {
            // In no file yet: the folder is asked for unless one is set.
            let stem = self.doc_name();
            let Some(v) = self.r.view_mut() else { return };
            match parts(v.doc_mut(), &stem, f, &out) {
                Ok(files) if files.is_empty() => {}
                Ok(files) if folder.is_empty() => self.push(ReaderRequest::SaveMany(files)),
                Ok(files) => self.write38(&title, files, &stem),
                Err(e) => self.r.set_status(&e),
            }
            return;
        }
        let list = if more.is_empty() {
            own.iter().cloned().collect()
        } else {
            more
        };
        let mut all = Vec::new();
        for path in &list {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let made = if own.as_ref() == Some(path) {
                let Some(v) = self.r.view_mut() else { return };
                parts(v.doc_mut(), &stem, f, &out)
            } else {
                self.open38(path)
                    .and_then(|mut d| parts(&mut d, &stem, f, &out))
            };
            match made {
                Ok(files) => {
                    let dir = path.parent().unwrap_or(Path::new(""));
                    let full = |n: String| dir.join(n).to_string_lossy().into_owned();
                    all.extend(files.into_iter().map(|(n, b)| (full(n), b)));
                }
                Err(e) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    return self.notice36(title, format!("{name}: {e}"));
                }
            }
        }
        let shown = match &list[..] {
            [one] => one.file_name().unwrap_or_default().to_string_lossy().into(),
            _ => {
                let n = list.len().to_string();
                self.t("pdfSplit38.files").replace("{{n}}", &n)
            }
        };
        self.write38(&title, all, &shown);
    }

    fn open38(&self, path: &Path) -> Result<PdfDocument, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        if PdfDocument::needs_password(&bytes) {
            return Err(self.t("pdfEditor.passwordProtected"));
        }
        PdfDocument::open(bytes, bo_pdfread::standard_fonts())
    }

    /// Write the parts of `shown`, unless one of them would take the place of a file.
    fn write38(&mut self, title: &str, files: Vec<(String, Vec<u8>)>, shown: &str) {
        let there = files.iter().find(|f| Path::new(&f.0).exists());
        if let Some((name, _)) = there.filter(|_| self.f12.out.no_overwrite) {
            let text = self.t("pdfSplit38.there").replace("{{name}}", name);
            return self.notice36(title.to_owned(), text);
        }
        if files.is_empty() {
            return;
        }
        let n = files.len().to_string();
        let text = self.t("pdfSplit38.done").replace("{{name}}", shown);
        self.split38.told = Some(text.replace("{{n}}", &n));
        let files = files.into_iter().map(|(n, b)| (PathBuf::from(n), b));
        self.push(ReaderRequest::WriteMany(files.collect()));
    }

    /// The host wrote the files of [`ReaderRequest::WriteMany`], or could not.
    pub(crate) fn files_written38(&mut self, ok: bool) {
        if let Some(text) = self.split38.told.take().filter(|_| ok) {
            self.notice36(self.t("pdfEditor8.splitTitle"), text);
        }
    }

    /// Buttons of Split Document and its Output Options that ask for files or a folder.
    pub(crate) fn split38_button(&mut self, id: &str) -> bool {
        match (id, self.form8.last().map(|f| &f.1)) {
            ("more", Some(FormWhat::Split)) => {
                let own = self.r.path().map(Path::to_path_buf);
                self.split38.draft = if self.split38.files.is_empty() {
                    own.into_iter().collect()
                } else {
                    self.split38.files.clone()
                };
                let f = Form::new(self.t("pdfSplit38.select"), (655.0, 519.0), Vec::new());
                self.form8.push((f, FormWhat::D36(Dlg36::SplitFiles)));
                self.fill38();
            }
            ("browse", Some(FormWhat::R12(crate::editor_fields12::Dlg12::Output))) => {
                self.push(ReaderRequest::PickFile {
                    purpose: "split38folder.dirpath".into(),
                    filters: Vec::new(),
                });
            }
            _ => return false,
        }
        true
    }

    /// Controls and rows of Select Files (655 × 519 px at 125 %, measured on the reference).
    fn fill38(&mut self) {
        let t = |k: &str| self.t(k);
        let files = &self.split38.draft;
        let n = files.len();
        let sel = self.form8.last().map_or(0, |f| f.0.pick("list38")).min(n);
        let on = |b: bool| if b { On::Always } else { On::Never };
        let cols = [
            (t("pdfEditor.colName"), 187.0),
            (t("pdfRound28.location"), 286.0),
            (t("pdfEditor.colSize"), 126.0),
        ];
        let list = [18.0, 80.0, 619.0, 347.0];
        let all = On::Always;
        let ctls = vec![
            button(
                "add",
                [18.0, 43.0, 137.0, 30.0],
                t("pdfRound28.addFiles"),
                all,
            ),
            rlabel(
                637.0,
                58.0,
                t("pdfRound28.total").replace("{{n}}", &n.to_string()),
                all,
            ),
            Ctl::Table {
                r: list,
                cols: cols.to_vec(),
                rows: Vec::new(),
            },
            Ctl::ListBox {
                id: "list38",
                r: [list[0], list[1] + 27.0, list[2], list[3] - 27.0],
                items: vec![String::new(); n],
                on: all,
            },
            button(
                "up",
                [18.0, 434.0, 93.0, 30.0],
                t("pdfRound28.moveUp"),
                on(sel > 1),
            ),
            button(
                "down",
                [118.0, 434.0, 100.0, 30.0],
                t("pdfRound28.moveDown"),
                on(sel > 0 && sel < n),
            ),
            button(
                "remove",
                [225.0, 434.0, 93.0, 30.0],
                t("pdfRound28.remove"),
                on(sel > 0),
            ),
            button(
                "ok",
                [444.0, 472.0, 93.0, 28.0],
                t("pdfReader.ok"),
                on(n > 0),
            ),
            button(
                "cancel",
                [544.0, 472.0, 93.0, 28.0],
                t("pdfReader.cancel"),
                all,
            ),
        ];
        let rows = files
            .iter()
            .map(|p| {
                let size = std::fs::metadata(p).map_or(0, |m| m.len());
                let cells = [
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    p.parent()
                        .unwrap_or(Path::new(""))
                        .to_string_lossy()
                        .into_owned(),
                    size_label(usize::try_from(size).unwrap_or(usize::MAX)),
                ];
                Row28 {
                    cols: cols.iter().map(|c| c.1).zip(cells).collect(),
                    ..Row28::default()
                }
            })
            .collect();
        if let Some((f, _)) = self.form8.last_mut() {
            f.ctls = ctls;
            f.looks.insert("list38", Look28 { height: 26.0, rows });
            f.set("list38", Val::Pick(sel));
        }
    }

    pub(crate) fn files38_button(&mut self, id: &str) {
        let sel = self.form8.last().map_or(0, |f| f.0.pick("list38"));
        let n = self.split38.draft.len();
        match id {
            "add" => self.push(ReaderRequest::PickFile {
                purpose: "split38.pathlist".into(),
                filters: vec![("PDF (*.pdf)".into(), "*.pdf".into())],
            }),
            "up" | "down" => {
                let to = if id == "up" {
                    sel.saturating_sub(1)
                } else {
                    sel + 1
                };
                if sel > 0 && to > 0 && to <= n {
                    self.split38.draft.swap(sel - 1, to - 1);
                    if let Some((f, _)) = self.form8.last_mut() {
                        f.set("list38", Val::Pick(to));
                    }
                }
            }
            "remove" if sel > 0 && sel <= n => {
                self.split38.draft.remove(sel - 1);
            }
            "ok" if n > 0 => {
                self.split38.files = std::mem::take(&mut self.split38.draft);
                self.form8.pop();
                return;
            }
            "cancel" => {
                self.form8.pop();
                return;
            }
            _ => {}
        }
        self.fill38();
    }

    /// A file for the list, or the folder of Output Options.
    pub(crate) fn split38_picked(&mut self, purpose: &str, path: &Path) -> bool {
        match (purpose, self.form8.last_mut()) {
            ("split38", Some((_, FormWhat::D36(Dlg36::SplitFiles)))) => {
                if !self.split38.draft.iter().any(|p| p == path) {
                    self.split38.draft.push(path.to_path_buf());
                }
                self.fill38();
            }
            ("split38folder", Some((f, _))) => {
                f.set("dir", Val::Text(path.to_string_lossy().into_owned()));
                f.set("folder", Val::Pick(1));
            }
            ("split38" | "split38folder", _) => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
#[path = "editor_split38_tests.rs"]
mod tests;
