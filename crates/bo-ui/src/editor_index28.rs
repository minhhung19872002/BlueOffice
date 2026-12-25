//! BlueEditor round 28: File › Index. The New Index Definition dialog (measured on the
//! reference at 125 %) over [`crate::pdf_index28::Index28`]: folders to read and to leave out,
//! Build, Rebuild and Purge. The index is built on a thread; Advanced Search reads it.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, edit, group, label, Ctl, Form, On, Val};
use crate::editor_multi28::Dlg28;
use crate::editor_window::EditorWindow;
use crate::pdf_index28::{words, Index28};
use crate::reader_window::ReaderRequest;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;

/// An index being built: how far it is, and the way to stop it.
#[derive(Debug)]
struct Build28 {
    rx: Receiver<Option<Index28>>,
    at: Arc<(AtomicUsize, AtomicUsize)>,
    stop: Arc<AtomicBool>,
    seen: usize,
}

impl Drop for Build28 {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[derive(Debug, Default)]
pub(crate) struct IndexState28 {
    def: Index28,
    path: Option<PathBuf>,
    build: Option<Build28>,
    /// Build once the file has a name: `Some(true)` reads every file again.
    then: Option<bool>,
    status: String,
}

impl IndexState28 {
    #[cfg(test)]
    pub(crate) fn busy(&self) -> bool {
        self.build.is_some()
    }
}

const FILTER: &str = "*.bpix";

impl EditorWindow {
    pub(crate) fn open_index28(&mut self) {
        self.index28 = IndexState28::default();
        let f = Form::new(self.t("pdfRound28.indexTitle"), (752.0, 830.0), Vec::new());
        self.form8.push((f, FormWhat::D28(Dlg28::Index)));
        self.index_fill28(true);
    }

    /// The dialog's controls; `texts`: also title and description, from the definition.
    fn index_fill28(&mut self, texts: bool) {
        let Some((f, FormWhat::D28(Dlg28::Index))) = self.form8.last() else {
            return;
        };
        let s = &self.index28;
        let busy = s.build.is_some();
        let on = |b: bool| if b && !busy { On::Always } else { On::Never };
        let t = |k: &str| self.t(k);
        let name = s
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or_else(|| t("pdfEditor.untitled"), |n| n.to_string_lossy().into());
        let paths = |v: &[PathBuf]| -> Vec<String> {
            v.iter().map(|p| p.to_string_lossy().into_owned()).collect()
        };
        let has = !s.def.folders.is_empty();
        let b = |id, x: f32, y: f32, key: &str, o: On| button(id, [x, y, 125.0, 35.0], t(key), o);
        let c = vec![
            label(
                32.0,
                72.0,
                t("pdfRound28.indexFile").replace("{{name}}", &name),
            ),
            label(32.0, 134.0, t("pdfRound28.indexName")),
            edit("title", [132.0, 117.0, 432.0, 35.0], on(true)),
            label(32.0, 180.0, t("pdfRound28.indexNote")),
            Ctl::Edit {
                id: "note",
                r: [32.0, 197.0, 532.0, 128.0],
                multi: true,
                on: on(true),
            },
            b("save28", 584.0, 55.0, "pdfReader.save", on(true)),
            b("saveAs28", 584.0, 100.0, "pdfReader.saveAs", on(true)),
            b("open28", 584.0, 142.0, "pdfReader.open", on(true)),
            b("options28", 584.0, 237.0, "pdfRound28.options", on(true)),
            group(t("pdfRound28.include"), [22.0, 347.0, 710.0, 193.0]),
            Ctl::ListBox {
                id: "in28",
                r: [32.0, 380.0, 532.0, 150.0],
                items: paths(&s.def.folders),
                on: on(true),
            },
            b("addIn28", 584.0, 385.0, "pdfRound28.addDots", on(true)),
            b(
                "delIn28",
                584.0,
                437.0,
                "pdfRound28.remove",
                on(f.pick("in28") > 0),
            ),
            group(t("pdfRound28.exclude"), [22.0, 555.0, 710.0, 193.0]),
            Ctl::ListBox {
                id: "ex28",
                r: [32.0, 585.0, 532.0, 150.0],
                items: paths(&s.def.without),
                on: on(true),
            },
            b("addEx28", 584.0, 590.0, "pdfRound28.addDots", on(has)),
            b(
                "delEx28",
                584.0,
                640.0,
                "pdfRound28.remove",
                on(f.pick("ex28") > 0),
            ),
            label(32.0, 758.0, s.status.clone()),
            b("build28", 64.0, 775.0, "pdfRound28.build", on(has)),
            b("rebuild28", 222.0, 775.0, "pdfRound28.rebuild", on(has)),
            b(
                "purge28",
                379.0,
                775.0,
                "pdfRound28.purge",
                on(!s.def.files.is_empty()),
            ),
            b(
                "cancel",
                537.0,
                775.0,
                if busy {
                    "pdfRound28.stop"
                } else {
                    "pdfReader.close"
                },
                On::Always,
            ),
        ];
        let (title, note) = (s.def.title.clone(), s.def.note.clone());
        if let Some((f, _)) = self.form8.last_mut() {
            f.ctls = c;
            f.default = "build28";
            if texts {
                f.set("title", Val::Text(title));
                f.set("note", Val::Text(note));
            }
        }
    }

    /// Buttons follow the chosen rows.
    pub(crate) fn index_refill28(&mut self) {
        self.index_texts28();
        self.index_fill28(false);
    }

    /// Take title and description out of the dialog.
    fn index_texts28(&mut self) {
        if let Some((f, FormWhat::D28(Dlg28::Index))) = self.form8.last() {
            self.index28.def.title = f.text("title");
            self.index28.def.note = f.text("note");
        }
    }

    pub(crate) fn index28_button(&mut self, id: &str) -> bool {
        self.index_texts28();
        self.index28.then = None;
        let (a, b) = self
            .form8
            .last()
            .map_or((0, 0), |(f, _)| (f.pick("in28"), f.pick("ex28")));
        match id {
            "save28" if self.index28.path.is_some() => self.index_store28(),
            "save28" | "saveAs28" => self.index_name28(),
            "open28" => {
                let filters = vec![(self.t("pdfRound28.indexKind"), FILTER.into())];
                self.push(ReaderRequest::PickFile {
                    purpose: "index28".into(),
                    filters,
                });
            }
            "options28" => self.index_options28(),
            "addIn28" | "addEx28" => self.push(ReaderRequest::PickFile {
                purpose: format!("{id}.dirpath"),
                filters: Vec::new(),
            }),
            "delIn28" if a > 0 && a <= self.index28.def.folders.len() => {
                self.index28.def.folders.remove(a - 1);
            }
            "delEx28" if b > 0 && b <= self.index28.def.without.len() => {
                self.index28.def.without.remove(b - 1);
            }
            "build28" | "rebuild28" => {
                let fresh = id == "rebuild28";
                if self.index28.path.is_none() {
                    // An index lives in a file: ask for its name first.
                    self.index28.then = Some(fresh);
                    self.index_name28();
                } else {
                    self.index_build28(fresh);
                }
            }
            "purge28" => {
                self.index28.def.purge();
                self.index_store28();
            }
            "cancel" => {
                if self.index28.build.take().is_none() {
                    self.form8.pop();
                    return true;
                }
                self.index28.status = self.t("pdfRound28.stopped");
            }
            _ => {}
        }
        self.index_fill28(false);
        true
    }

    fn index_name28(&mut self) {
        let title = &self.index28.def.title;
        let stem = if title.is_empty() || !crate::filejobs28::name_ok(title) {
            self.t("pdfEditor.untitled")
        } else {
            title.clone()
        };
        let bytes = self.index28.def.to_text().into_bytes();
        self.push(ReaderRequest::SaveThen {
            purpose: "index28.saved".into(),
            name: format!("{stem}.bpix"),
            bytes,
        });
    }

    fn index_store28(&mut self) {
        let Some(path) = self.index28.path.clone() else {
            return;
        };
        self.index28.status = match self.index28.def.save(&path) {
            Ok(()) => self
                .t("pdfRound28.indexed")
                .replace("{{files}}", &self.index28.def.files.len().to_string())
                .replace("{{words}}", &self.index28.def.word_count().to_string()),
            Err(e) => e,
        };
    }

    fn index_build28(&mut self, fresh: bool) {
        let mut def = self.index28.def.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let at = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let stop = Arc::new(AtomicBool::new(false));
        let (told, halt) = (Arc::clone(&at), Arc::clone(&stop));
        std::thread::spawn(move || {
            let whole = def.build(fresh, |done, total| {
                told.1.store(total, Ordering::Relaxed);
                told.0.store(done, Ordering::Relaxed);
                !halt.load(Ordering::Relaxed)
            });
            let _ = tx.send(whole.then_some(def));
        });
        self.index28.build = Some(Build28 {
            rx,
            at,
            stop,
            seen: usize::MAX,
        });
        self.index28.status = self.t("pdfRound28.indexing");
    }

    pub(crate) fn index28_tick(&mut self) -> bool {
        let Some(b) = self.index28.build.as_mut() else {
            return false;
        };
        match b.rx.try_recv() {
            Err(TryRecvError::Empty) => {
                let done = b.at.0.load(Ordering::Relaxed);
                if done == b.seen {
                    return false;
                }
                b.seen = done;
                let total = b.at.1.load(Ordering::Relaxed);
                self.index28.status = format!("{} {done} / {total}", self.t("pdfRound28.indexing"));
            }
            Ok(Some(def)) => {
                self.index28.build = None;
                self.index28.def = def;
                self.index_store28();
            }
            _ => {
                self.index28.build = None;
                self.index28.status = self.t("pdfRound28.stopped");
            }
        }
        self.index_fill28(false);
        true
    }

    /// Files and folders picked for the dialog.
    pub(crate) fn index28_picked(&mut self, purpose: &str, path: &Path) -> bool {
        match purpose {
            "index28" => {
                match Index28::load(path) {
                    Ok(def) => {
                        self.index28 = IndexState28 {
                            def,
                            path: Some(path.to_path_buf()),
                            ..IndexState28::default()
                        };
                        self.index28.status = String::new();
                    }
                    Err(e) => {
                        self.index28.status = if e.starts_with("pdf") { self.t(&e) } else { e }
                    }
                }
                self.index_fill28(true);
                return true;
            }
            "index28.saved" => {
                self.index28.path = Some(path.to_path_buf());
                if let Some(fresh) = self.index28.then.take() {
                    self.index_build28(fresh);
                }
            }
            "addIn28" => {
                let v = &mut self.index28.def.folders;
                if !v.iter().any(|p| p == path) {
                    v.push(path.to_path_buf());
                }
            }
            "addEx28" => {
                // Only a folder inside one that is read can be left out.
                let d = &mut self.index28.def;
                if !d.folders.iter().any(|f| path.starts_with(f) && path != f) {
                    self.index28.status = self.t("pdfRound28.notInside");
                } else if !d.without.iter().any(|p| p == path) {
                    d.without.push(path.to_path_buf());
                }
            }
            _ => return false,
        }
        self.index_fill28(false);
        true
    }

    fn index_options28(&mut self) {
        let t = |k: &str| self.t(k);
        let c = vec![
            check("numbers", 28.0, 70.0, t("pdfRound28.noNumbers")),
            label(28.0, 112.0, t("pdfRound28.stopWords")),
            Ctl::Edit {
                id: "stop",
                r: [28.0, 130.0, 464.0, 130.0],
                multi: true,
                on: On::Always,
            },
            button(
                "ok",
                [300.0, 280.0, 93.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [400.0, 280.0, 93.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let d = &self.index28.def;
        let f = Form::new(t("pdfRound28.options"), (520.0, 325.0), c)
            .with("numbers", Val::Pick(usize::from(d.no_numbers)))
            .with("stop", Val::Text(d.stop.join(" ")));
        self.form8.push((f, FormWhat::D28(Dlg28::IndexOptions)));
    }

    pub(crate) fn index_options_button28(&mut self, id: &str) -> bool {
        if id != "ok" && id != "cancel" {
            return true;
        }
        let Some((f, _)) = self.form8.pop() else {
            return true;
        };
        if id == "ok" {
            let d = &mut self.index28.def;
            d.no_numbers = f.pick("numbers") == 1;
            d.stop = words(&f.text("stop"));
        }
        true
    }
}
