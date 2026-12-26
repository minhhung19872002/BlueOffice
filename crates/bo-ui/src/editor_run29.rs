//! BlueEditor round 29: the Run Action pane of the Action Wizard, docked at the right of the
//! document as in the reference (measured at 125 %, `docs/ui/REPORT-editor.md` round 29): a tab
//! with a close box, the files to be processed, the button that adds more, Start / Stop /
//! Resume, and the steps under their panels. A step runs the command a click would run; when
//! the user leaves its dialog the action stands still with a mark at that step.
use crate::editor_action28::{tool_of, Step28, FILE29};
use crate::editor_ask29::Dlg29;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{paint_band29, text_w, Val};
use crate::editor_window::{inside, EditorWindow, Estimate};
use crate::popup::{Choice, MenuItem};
use crate::reader_window::ReaderRequest;
use crate::{Input, Painter, TextStyle};
use bo_render::{PathSeg, Rgba};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What the button that adds files does: command and label.
pub(crate) const ADDS: [(&str, &str); 3] = [
    ("run29.files", "pdfRound29.addFiles"),
    ("run29.folder", "pdfRound29.addFolder"),
    ("run29.open", "pdfRound29.addOpen"),
];

/// Width of the pane in logical pixels (392 at 125 %).
const WIDTH: f32 = 313.6;
/// Most file rows shown at once.
const ROWS: usize = 6;

const INK: Rgba = Rgba(0, 0, 0, 255);
const DIM: Rgba = Rgba(0xA0, 0xA0, 0xA0, 255);
const EDGE: Rgba = Rgba(0x8A, 0x8A, 0x8A, 255);
const LINE: Rgba = Rgba(0xD8, 0xD8, 0xD8, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const GO: Rgba = Rgba(0x2C, 0x6F, 0xB0, 255);
const NOW: Rgba = Rgba(0xB3, 0xD0, 0xE2, 255);

/// An action being run: the files (none: the open document) and where it stands.
#[derive(Debug, Default)]
pub(crate) struct Run29 {
    pub action: usize,
    files: Vec<PathBuf>,
    /// File and step to do next; `None` before Start and after the end.
    pub at: Option<(usize, usize)>,
    /// Stands still until Resume.
    paused: bool,
    /// The step whose dialog was left without OK.
    warn: Option<usize>,
    /// A step's dialog is open.
    waiting: bool,
    left: bool,
    /// Waiting for the file to be opened since.
    opening: Option<Instant>,
    done: bool,
    failed: Vec<usize>,
    /// Document (its key) the steps are for.
    tab: usize,
    scroll: f32,
    tall: f32,
    first: usize,
    hits: Vec<([f32; 4], String)>,
}

impl EditorWindow {
    /// Show the pane for action `k`.
    pub(crate) fn open_run29(&mut self, k: usize) {
        let Some(a) = self.act28.list.get(k) else {
            return;
        };
        let mut run = Run29 {
            action: k,
            ..Run29::default()
        };
        for f in &a.files {
            if f.is_dir() {
                add_folder(&mut run.files, f);
            } else {
                run.files.push(f.clone());
            }
        }
        self.act28.run = Some(run);
        self.r.drop_search19();
        self.sync_format();
    }

    /// Width the pane takes at the right; `None` when no action is being run.
    pub(crate) fn run29_width(&self) -> Option<f32> {
        (self.act28.run.is_some() && self.r.search_pane19() <= 0.0).then_some(WIDTH)
    }

    /// Commands of the pane; false when `cmd` is another one.
    pub(crate) fn run29_command(&mut self, cmd: &str) -> bool {
        let Some(what) = cmd.strip_prefix("run29.") else {
            return false;
        };
        if let Some(k) = what.strip_prefix("drop.").and_then(|k| k.parse().ok()) {
            if let Some(run) = self.act28.run.as_mut() {
                if k < run.files.len() {
                    run.files.remove(k);
                    run.failed.clear();
                    run.done = false;
                }
            }
            return true;
        }
        let pdf = || vec![("PDF (*.pdf)".to_owned(), "*.pdf".to_owned())];
        match what {
            "files" | "folder" => {
                let kind = if what == "files" {
                    "pathlist"
                } else {
                    "dirpath"
                };
                self.push(ReaderRequest::PickFile {
                    purpose: format!("run29.{kind}"),
                    filters: pdf(),
                });
            }
            "open" => {
                for p in self.r.open_paths28() {
                    self.run29_picked("run29", &p);
                }
            }
            "add" => {
                let k = self.act28.run.as_ref().map_or(0, |r| r.action);
                let how = self.act28.list.get(k).map_or(0, |a| a.adds);
                return self.run29_command(ADDS[how.min(2)].0);
            }
            "menu" => self.run29_menu(),
            "go" => self.run29_go(),
            "close" => {
                let busy = self.act28.run.as_ref().is_some_and(|r| r.at.is_some());
                if busy {
                    self.ask_leave29();
                } else {
                    self.end_run29();
                }
            }
            _ => {}
        }
        true
    }

    /// Close the pane.
    pub(crate) fn end_run29(&mut self) {
        self.act28.run = None;
        self.sync_format();
    }

    fn run29_menu(&mut self) {
        let Some(run) = &self.act28.run else { return };
        let Some(r) = run.hits.iter().find(|h| h.1 == "run29.add").map(|h| h.0) else {
            return;
        };
        let items = ADDS
            .iter()
            .map(|(cmd, key)| MenuItem {
                label: self.t(key),
                choice: Choice::Command((*cmd).to_owned()),
                checked: false,
                dim: false,
            })
            .collect();
        self.r.menu_at(items, r, "run29.menu");
    }

    /// Start, Stop or Resume.
    fn run29_go(&mut self) {
        let Some(run) = self.act28.run.as_mut() else {
            return;
        };
        match (run.at, run.paused) {
            (Some(_), false) => run.paused = true,
            (Some(_), true) => {
                run.paused = false;
                run.warn = None;
            }
            (None, _) => {
                run.done = false;
                run.paused = false;
                run.warn = None;
                run.failed.clear();
                self.run29_from(0);
            }
        }
    }

    /// Files and folders picked for the pane; false for other purposes.
    pub(crate) fn run29_picked(&mut self, purpose: &str, path: &Path) -> bool {
        if purpose != "run29" {
            return false;
        }
        if let Some(run) = self.act28.run.as_mut() {
            if path.is_dir() {
                add_folder(&mut run.files, path);
            } else if !run.files.iter().any(|f| f == path) {
                run.files.push(path.to_path_buf());
            }
            run.done = false;
        }
        true
    }

    /// Go on with file `k`, or end.
    fn run29_from(&mut self, k: usize) {
        let tab = self.r.key_base().unwrap_or_default();
        let Some(run) = self.act28.run.as_mut() else {
            return;
        };
        if k > 0 && k >= run.files.len() {
            run.at = None;
            run.done = true;
            return;
        }
        run.at = Some((k, 0));
        run.tab = tab;
        run.opening = None;
        if let Some(f) = run.files.get(k).cloned() {
            run.opening = Some(Instant::now());
            self.push(ReaderRequest::Open(Some(f)));
        }
    }

    /// Cancel of the dialog of the step that waits.
    pub(crate) fn run29_cancelled(&mut self, id: &str) {
        let message = matches!(
            self.form8.last(),
            Some((_, FormWhat::C18(crate::editor_check18::Dlg18::Message)))
        );
        if id != "cancel" || self.form8.len() != 1 || message {
            return;
        }
        if let Some(run) = self.act28.run.as_mut().filter(|r| r.waiting) {
            run.left = true;
        }
    }

    /// The file of a running Insert or Replace step was picked: its dialog opens.
    pub(crate) fn run29_file(&mut self, path: &Path) {
        let Some(run) = self.act28.run.as_mut() else {
            return;
        };
        let Some((file, at)) = run.at.filter(|_| run.paused) else {
            return;
        };
        let action = run.action;
        let step = self.act28.list.get(action).and_then(|a| a.steps.get(at));
        let Some(Step28::Tool { cmd, vals, .. }) = step.cloned() else {
            return;
        };
        if let Err(e) = self.open_file_step29(cmd, path) {
            self.message18("pdfRound28.run", &e);
            return;
        }
        self.apply_vals28(&vals);
        if let Some(run) = self.act28.run.as_mut() {
            run.paused = false;
            run.warn = None;
            run.waiting = true;
            run.at = Some((file, at + 1));
        }
    }

    /// Nothing is open over the document that waits for the user.
    fn free29(&self) -> bool {
        self.form8.is_empty()
            && self.dialog.is_none()
            && self.dialog2.is_none()
            && self.trans.is_none()
            && self.colors17.is_none()
            && self.act28.picking.is_none()
            && !self.r.modal_open()
            && !self.r.extra_modal()
    }

    /// One step of the running action, when no dialog waits for the user.
    pub(crate) fn run29_tick(&mut self) -> bool {
        const PATIENCE: Duration = Duration::from_secs(20);
        if !self.free29() {
            return false;
        }
        let here = self.r.path().map(Path::to_path_buf);
        let tab = self.r.key_base().unwrap_or_default();
        let Some(run) = self.act28.run.as_mut() else {
            return false;
        };
        let Some((file, at)) = run.at else {
            return false;
        };
        if std::mem::take(&mut run.waiting) && std::mem::take(&mut run.left) {
            // Left without OK: stand still at that step.
            run.paused = true;
            run.warn = Some(at.saturating_sub(1));
            run.at = Some((file, at.saturating_sub(1)));
            return true;
        }
        if run.paused {
            return false;
        }
        if let Some(since) = run.opening {
            if here.is_some() && here.as_ref() == run.files.get(file) {
                run.opening = None;
                run.tab = tab;
            } else if since.elapsed() > PATIENCE {
                // Not opened (an error, or a password not given): the next one.
                run.failed.push(file);
                self.run29_from(file + 1);
                return true;
            } else {
                return false;
            }
        }
        // A step before this one opened other documents: back to the one being worked on.
        if run.tab != tab {
            let Some(to) = self.r.key_of25(run.tab) else {
                // It was closed: its steps are not for another document.
                run.failed.push(file);
                self.run29_from(file + 1);
                return true;
            };
            self.r.select_tab(to);
            self.follow33();
        }
        let Some(run) = self.act28.run.as_mut() else {
            return false;
        };
        let steps = self.act28.list.get(run.action).map(|a| &a.steps);
        let Some(next) = steps.and_then(|s| s.get(at).cloned()) else {
            self.run29_from(file + 1);
            return true;
        };
        run.at = Some((file, at + 1));
        if let Step28::Tool { cmd, ask, vals } = next {
            self.run_step29((file, at), cmd, ask, &vals);
        }
        true
    }

    fn run_step29(
        &mut self,
        at: (usize, usize),
        cmd: &'static str,
        ask: bool,
        vals: &[(&'static str, Val)],
    ) {
        let stand_still = |w: &mut Self, warn: bool| {
            if let Some(run) = w.act28.run.as_mut() {
                run.at = Some(at);
                run.paused = true;
                run.warn = warn.then_some(at.1);
            }
        };
        let depth = self.form8.len();
        if matches!(cmd, "org.insertFile" | "org.replace") {
            let kept = vals.iter().find_map(|(k, v)| match v {
                Val::Text(t) if *k == FILE29 && !t.is_empty() => Some(PathBuf::from(t)),
                _ => None,
            });
            let Some(file) = kept.filter(|_| !ask) else {
                // The step waits for its file; no file: Resume asks again.
                stand_still(self, false);
                self.pick_step29();
                return;
            };
            if let Err(e) = self.open_file_step29(cmd, &file) {
                stand_still(self, true);
                self.message18("pdfRound28.run", &e);
                return;
            }
        } else {
            self.open_step29(cmd, vals);
        }
        if self.form8.len() <= depth {
            return;
        }
        self.apply_vals28(&vals.to_vec());
        if ask {
            if let Some(run) = self.act28.run.as_mut() {
                run.waiting = true;
                run.left = false;
            }
        } else {
            // Nothing is asked: not where to save either.
            self.act28.quiet = true;
            self.form8_button("ok");
            self.act28.quiet = false;
        }
    }

    // ---- Dialogs of the steps ----

    /// Open the dialog of step `cmd`, or run it when it has none.
    pub(crate) fn open_step29(&mut self, cmd: &'static str, _vals: &[(&'static str, Val)]) {
        match cmd {
            // The list of files before the numbering is the action's own here.
            "org8.add.bates" => self.open_bates_options(),
            "org.crop" => self.open_crop9(),
            "org.delete" => self.open_delete9(),
            "org.extract" => self.open_extract(),
            "act29.scan" => self.open_scan29(),
            "act29.open" => self.open_view29(),
            _ => self.run(cmd, &Estimate),
        }
    }

    /// Ask for the file of an Insert or Replace step.
    pub(crate) fn pick_step29(&mut self) {
        self.push(ReaderRequest::PickFile {
            purpose: "step29.pathlist".into(),
            filters: vec![("PDF (*.pdf)".into(), "*.pdf".into())],
        });
    }

    /// Open Insert Pages or Replace Pages for file `path`.
    pub(crate) fn open_file_step29(&mut self, cmd: &str, path: &Path) -> Result<(), String> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let bytes = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        if bo_pdfread::PdfDocument::needs_password(&bytes) {
            return Err(format!("{name}: {}", self.t("pdfEditor.passwordProtected")));
        }
        bo_pdfread::PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts())
            .map_err(|e| format!("{name}: {e}"))?;
        if cmd == "org.replace" {
            self.pages9_file_picked("replacePages", &name, &bytes);
        } else {
            self.open_insert(Some((name.into_owned(), bytes)));
        }
        Ok(())
    }

    // ---- The pane ----

    /// Input over the pane; false when it is elsewhere.
    pub(crate) fn run29_input(&mut self, input: &Input) -> bool {
        if self.run29_width().is_none() || self.r.modal_open() || self.bs.open {
            return false;
        }
        let pane = self.r.right_pane_rect();
        let (px, py) = self.pointer();
        match *input {
            Input::Wheel(d) if inside(pane, px, py) => {
                if let Some(run) = self.act28.run.as_mut() {
                    let most = (run.tall - pane[3]).max(0.0);
                    if most > 0.0 {
                        run.scroll = (run.scroll + d).clamp(0.0, most);
                    } else if d > 0.0 {
                        run.first = (run.first + 1).min(run.files.len().saturating_sub(ROWS));
                    } else {
                        run.first = run.first.saturating_sub(1);
                    }
                }
                true
            }
            Input::Press { x, y, .. } if inside(pane, x, y) => {
                let hit = self.act28.run.as_ref().and_then(|r| {
                    let h = r.hits.iter().find(|h| inside(h.0, x, y));
                    h.map(|h| h.1.clone())
                });
                if let Some(cmd) = hit {
                    self.run29_command(&cmd);
                }
                true
            }
            _ => false,
        }
    }

    /// Draw the pane; true when it has the place of the Format pane.
    #[allow(clippy::too_many_lines)]
    pub(crate) fn paint_run29(&mut self, p: &mut dyn Painter) -> bool {
        if self.run29_width().is_none() {
            return false;
        }
        let r = self.r.right_pane_rect();
        let Some(mut run) = self.act28.run.take() else {
            return false;
        };
        let s = self.r.ui_scale() / 1.25;
        let q = |v: f32| (v * s).round();
        let text = TextStyle {
            size: (14.4 * s).round(),
            bold: false,
        };
        let bold = TextStyle { bold: true, ..text };
        let mid = |y: f32, h: f32| (y + (h - text.size * 1.33) / 2.0).round();
        run.hits.clear();
        p.push_clip(r[0], r[1], r[2], r[3]);
        p.fill_rect(r[0], r[1], r[2], r[3], WHITE);
        p.fill_rect(r[0], r[1], 1.0, r[3], LINE);
        let head = q(39.0);
        // What is under the tab scrolls.
        let top = r[1] + head;
        p.push_clip(r[0] + 1.0, top, r[2] - 1.0, r[3] - head);
        let mut y = top - run.scroll.round();
        let (x0, w) = (r[0] + q(12.0), r[2] - q(25.0));
        p.text(
            &self.t("pdfRound28.filesToProcess"),
            x0,
            mid(y + q(8.0), q(24.0)),
            text,
            INK,
        );
        y += q(41.0);
        // The files.
        let busy = run.at.is_some();
        let names: Vec<String> = if run.files.is_empty() {
            let name = self.r.tab_name(self.r.active_tab()).map(str::to_owned);
            vec![name.unwrap_or_else(|| self.t("pdfRound28.noFile"))]
        } else {
            let name = |f: &PathBuf| f.file_name().unwrap_or_default().to_owned();
            run.files
                .iter()
                .map(|f| name(f).to_string_lossy().into_owned())
                .collect()
        };
        let rows = names.len().min(ROWS);
        run.first = run.first.min(names.len() - rows);
        #[allow(clippy::cast_precision_loss)]
        let h = q(23.0) * rows as f32 + 2.0;
        p.fill_rect(x0, y, w, h, EDGE);
        p.fill_rect(x0 + 1.0, y + 1.0, w - 2.0, h - 2.0, WHITE);
        for (k, name) in names.iter().enumerate().skip(run.first).take(rows) {
            #[allow(clippy::cast_precision_loss)]
            let ry = y + 1.0 + q(23.0) * (k - run.first) as f32;
            let is = q(18.0);
            let iy = (ry + (q(23.0) - is) / 2.0).round();
            crate::reader_icons::menu_icon_editor(p, "file", x0 + q(5.0), iy, is, false);
            let mut end = x0 + w - q(6.0);
            if !run.files.is_empty() {
                let mark = if run.failed.contains(&k) {
                    self.t("pdfRound28.failed")
                } else if run.done || run.at.is_some_and(|at| at.0 > k) {
                    self.t("pdfRound28.finished")
                } else {
                    String::new()
                };
                if !busy {
                    let b = [end - q(16.0), ry, q(20.0), q(23.0)];
                    paint_cross(p, end - q(10.0), ry + q(11.5), q(3.5), EDGE);
                    run.hits.push((b, format!("run29.drop.{k}")));
                    end -= q(20.0);
                }
                if !mark.is_empty() {
                    end -= text_w(&mark, text.size);
                    p.text(&mark, end.round(), mid(ry, q(23.0)), text, GO);
                }
            }
            let x = x0 + q(27.0);
            p.push_clip(x, ry, (end - x - q(4.0)).max(0.0), q(23.0));
            p.text(name, x, mid(ry, q(23.0)), text, INK);
            p.pop_clip();
        }
        y += h + q(5.0);
        // The button that adds files, its arrow opening the other ways.
        let b = [x0 + 1.0, y, w - 2.0, q(34.0)];
        let ink = if busy { DIM } else { INK };
        let round = |r: [f32; 4]| crate::reader_window::rounded(r[0], r[1], r[2], r[3], q(3.0));
        p.path(&round(b), Some(LINE), None);
        let inner = [b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0];
        p.path(&round(inner), Some(WHITE), None);
        let is = q(20.0);
        let iy = (y + (b[3] - is) / 2.0).round();
        crate::reader_icons::menu_icon_editor(p, "attachAdd", b[0] + q(8.0), iy, is, busy);
        let how = self.act28.list.get(run.action).map_or(0, |a| a.adds);
        let label = self.t(ADDS[how.min(2)].1);
        p.text(&label, b[0] + q(35.0), mid(y, b[3]), text, ink);
        let split = b[0] + b[2] - q(22.0);
        p.fill_rect(split, y + q(5.0), 1.0, b[3] - q(10.0), EDGE);
        let (ax, ay, a) = (split + q(11.0), y + b[3] / 2.0, q(4.0));
        p.path(
            &[
                PathSeg::M(ax - a, ay - a / 2.0),
                PathSeg::L(ax + a, ay - a / 2.0),
                PathSeg::L(ax, ay + a / 2.0),
                PathSeg::Z,
            ],
            Some(ink),
            None,
        );
        if !busy {
            let arrow = [split, y, q(22.0), b[3]];
            run.hits.push((arrow, "run29.menu".into()));
            run.hits.push((b, "run29.add".into()));
        }
        y += q(38.0);
        // Start, Stop or Resume.
        let ready = !run.files.is_empty() || self.r.view().is_some();
        let go = self.t(match (busy, run.paused) {
            (true, false) => "pdfRound28.stop",
            (true, true) => "pdfRound29.resume",
            _ => "pdfRound28.start",
        });
        let b = [x0, y, q(184.0), q(37.0)];
        p.fill_rect(b[0], b[1], b[2], b[3], if ready { GO } else { LINE });
        let tx = (b[0] + (b[2] - text_w(&go, text.size) * 1.06) / 2.0).round();
        p.text(&go, tx, mid(y, b[3]), bold, WHITE);
        if ready {
            run.hits.push((b, "run29.go".into()));
        }
        if run.done {
            let s = self.t("pdfRound28.finished");
            p.text(&s, b[0] + b[2] + q(14.0), mid(y, b[3]), text, INK);
        }
        y += q(49.0);
        // The steps.
        let now = run.at.map(|at| {
            let back = usize::from(run.waiting || !self.form8.is_empty());
            at.1.saturating_sub(back)
        });
        let steps = self.act28.list.get(run.action).map(|a| a.steps.clone());
        for (k, step) in steps.unwrap_or_default().iter().enumerate() {
            let name = self.step_name28(step);
            let row = [r[0] + 1.0, y, r[2] - 1.0, q(37.0)];
            match step {
                Step28::Panel(_) => paint_band29(p, row, &name, s),
                Step28::Divider => {
                    p.fill_rect(x0, y + q(18.0), w, 1.0, INK);
                }
                Step28::Note(_) => {
                    for (i, l) in wrap(&name, w, text.size).iter().enumerate() {
                        if i > 0 {
                            y += q(21.0);
                        }
                        p.text(l, x0, mid(y, q(37.0)), text, INK);
                    }
                }
                Step28::Tool { cmd, .. } => {
                    if now == Some(k) {
                        p.fill_rect(row[0], row[1], row[2], row[3], NOW);
                    }
                    let icon = tool_of(cmd).map_or("", |t| t.icon);
                    let iy = (y + (q(37.0) - is) / 2.0).round();
                    crate::reader_icons::menu_icon_editor(p, icon, x0, iy, is, !ready);
                    let ink = if ready { INK } else { DIM };
                    p.text(&name, x0 + q(24.0), mid(y, q(37.0)), text, ink);
                    let end = r[0] + r[2] - q(26.0);
                    if run.warn == Some(k) {
                        paint_warning(p, end, y + q(18.0), q(8.0));
                    } else if run.done || run.at.is_some() && now.is_some_and(|n| n > k) {
                        let c = y + q(18.0);
                        p.path(
                            &[
                                PathSeg::M(end - q(5.0), c),
                                PathSeg::L(end - q(1.0), c + q(4.0)),
                                PathSeg::L(end + q(6.0), c - q(4.0)),
                            ],
                            None,
                            Some((Rgba(0x3B, 0x9C, 0x5A, 255), (1.6 * s).max(1.2))),
                        );
                    }
                }
            }
            y += q(37.0);
        }
        run.tall = y + run.scroll.round() - r[1] + q(8.0);
        run.scroll = run.scroll.min((run.tall - r[3]).max(0.0));
        p.pop_clip();
        self.paint_run_tab29(p, r, s, &mut run);
        p.pop_clip();
        self.act28.run = Some(run);
        true
    }

    /// The pane's tab with its close box.
    fn paint_run_tab29(&self, p: &mut dyn Painter, r: [f32; 4], s: f32, run: &mut Run29) {
        let q = |v: f32| (v * s).round();
        let style = TextStyle {
            size: (14.4 * s).round(),
            bold: false,
        };
        let title = self.t("pdfRound28.run");
        let w = (text_w(&title, style.size) + q(56.0)).round();
        let tab = [r[0] + q(5.0), r[1] + q(4.0), w, q(34.0)];
        let base = tab[1] + tab[3];
        p.fill_rect(
            r[0] + 1.0,
            r[1],
            r[2],
            base - r[1],
            Rgba(255, 255, 255, 255),
        );
        p.fill_rect(r[0], base, tab[0] - r[0], 1.0, LINE);
        p.fill_rect(tab[0] + w, base, r[0] + r[2] - tab[0] - w, 1.0, LINE);
        p.fill_rect(tab[0], tab[1], 1.0, tab[3], LINE);
        p.fill_rect(tab[0] + w - 1.0, tab[1], 1.0, tab[3], LINE);
        p.fill_rect(tab[0], tab[1], w, 1.0, LINE);
        let ty = (tab[1] + (tab[3] - style.size * 1.33) / 2.0).round();
        p.text(
            &title,
            tab[0] + q(13.0),
            ty,
            style,
            self.r.theme().accent_text,
        );
        let (cx, cy) = (tab[0] + w - q(16.0), tab[1] + q(16.0));
        paint_cross(p, cx, cy, q(5.0), Rgba(0x40, 0x40, 0x40, 255));
        let hit = [cx - q(10.0), cy - q(10.0), q(20.0), q(20.0)];
        run.hits.insert(0, (hit, "run29.close".into()));
        // What the scrolled part left under the tab is not in reach.
        run.hits.retain(|h| h.1 == "run29.close" || h.0[1] >= base);
    }
}

/// The PDFs of a folder, by name.
fn add_folder(files: &mut Vec<PathBuf>, dir: &Path) {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
        .collect();
    found.sort();
    for f in found {
        if !files.contains(&f) {
            files.push(f);
        }
    }
}

/// Lines of `t` no wider than `w`.
fn wrap(t: &str, w: f32, size: f32) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in t.split_whitespace() {
        let last = out.last().cloned().unwrap_or_default();
        let longer = if last.is_empty() {
            word.to_owned()
        } else {
            format!("{last} {word}")
        };
        if text_w(&longer, size) <= w || last.is_empty() {
            if let Some(l) = out.last_mut() {
                *l = longer;
            }
        } else {
            out.push(word.to_owned());
        }
    }
    out
}

fn paint_cross(p: &mut dyn Painter, x: f32, y: f32, a: f32, ink: Rgba) {
    p.path(
        &[
            PathSeg::M(x - a, y - a),
            PathSeg::L(x + a, y + a),
            PathSeg::M(x + a, y - a),
            PathSeg::L(x - a, y + a),
        ],
        None,
        Some((ink, 1.2)),
    );
}

/// An amber triangle with "!" (our own drawing).
fn paint_warning(p: &mut dyn Painter, x: f32, y: f32, a: f32) {
    p.path(
        &[
            PathSeg::M(x, y - a),
            PathSeg::L(x + a, y + a * 0.8),
            PathSeg::L(x - a, y + a * 0.8),
            PathSeg::Z,
        ],
        Some(Rgba(0xF2, 0xB2, 0x2C, 255)),
        None,
    );
    let w = (a / 5.0).max(1.0).round();
    p.fill_rect((x - w / 2.0).round(), y - a * 0.35, w, a * 0.6, INK);
    p.fill_rect((x - w / 2.0).round(), y + a * 0.45, w, w, INK);
}

impl EditorWindow {
    /// Leaving an action that is not complete.
    fn ask_leave29(&mut self) {
        let text = self.t("pdfRound29.leaveRun");
        self.ask29(Dlg29::Leave, "pdfRound28.run", &text);
    }
}

#[cfg(test)]
#[path = "editor_run29_tests.rs"]
mod tests;
