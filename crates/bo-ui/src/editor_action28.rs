//! BlueEditor round 28: the Action Wizard. An action is a list of steps — commands of the
//! editor with settings kept from their dialogs, instructions, panels and dividers — run on the
//! open document or on files opened one after another. The dialogs follow the reference's
//! layout (measured at 125 %, `docs/ui/REPORT-editor.md` round 28); a step runs the same command
//! and dialog a click would, so nothing here changes a document in a way of its own. Passwords
//! are never kept: such steps always ask.
use crate::editor_dlg8::FormWhat;
use crate::editor_dlg8b::{esc, intern, presets_file, text_val, unesc, val_text};
use crate::editor_form8::{button, edit, label, rlabel, Ctl, Form, Look28, On, Row28, Val};
use crate::editor_multi28::{Dlg28, TextFor28};
use crate::editor_window::{EditorWindow, Estimate};
use crate::reader_window::ReaderRequest;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A command an action can hold: command, label key, icon, whether its dialog's settings can be
/// kept (else it asks each time, or has nothing to ask).
struct Tool28 {
    cmd: &'static str,
    key: &'static str,
    icon: &'static str,
    keeps: bool,
    /// Always waits for the user.
    asks: bool,
}

const fn tool(cmd: &'static str, key: &'static str, icon: &'static str) -> Tool28 {
    Tool28 {
        cmd,
        key,
        icon,
        keeps: false,
        asks: false,
    }
}

const fn keeps(cmd: &'static str, key: &'static str, icon: &'static str) -> Tool28 {
    Tool28 {
        keeps: true,
        ..tool(cmd, key, icon)
    }
}

const fn asks(cmd: &'static str, key: &'static str, icon: &'static str) -> Tool28 {
    Tool28 {
        asks: true,
        ..tool(cmd, key, icon)
    }
}

/// The tools by group.
const TOOLS: [(&str, &[Tool28]); 5] = [
    (
        "pdfRound28.gAccess",
        &[
            asks("acc.check", "pdfRound28.tFullCheck", "accCheck"),
            tool("acc.autotag", "pdfRound28.tAutotag", "accTag"),
            asks("acc.alt", "pdfRound28.tAlt", "accAlt"),
        ],
    ),
    (
        "pdfRound28.gForm",
        &[tool("form.recognize", "pdfRound28.tFields", "formPdf")],
    ),
    (
        "pdfRound28.gProtect",
        &[
            asks(
                "prot.searchRedact",
                "pdfRound28.tSearchRedact",
                "searchReplace",
            ),
            tool("prot.applyRedact", "pdfRound28.tApplyRedact", "applyRedact"),
            asks("prot.password", "pdfRound28.tPassword", "secure"),
            asks("prot.hiddenData", "pdfRound28.tHidden", "hiddenData"),
            tool("prot.sanitize", "pdfRound28.tSanitize", "sensitivity"),
        ],
    ),
    (
        "pdfRound28.gPages",
        &[
            keeps(
                "org8.add.headerFooter",
                "pdfRound28.tHeader",
                "headerFooter",
            ),
            tool(
                "org8.remove.headerFooter",
                "pdfRound28.tHeaderOff",
                "headerFooter",
            ),
            keeps("org8.add.watermark", "pdfRound28.tWatermark", "watermark"),
            tool(
                "org8.remove.watermark",
                "pdfRound28.tWatermarkOff",
                "watermark",
            ),
            keeps(
                "org8.add.background",
                "pdfRound28.tBackground",
                "background",
            ),
            tool(
                "org8.remove.background",
                "pdfRound28.tBackgroundOff",
                "background",
            ),
            keeps("conv9.rotateMulti", "pdfRound28.tRotate", "edRotatePages"),
            keeps("org.insertBlank", "pdfRound28.tInsertBlank", "edInsertPage"),
            asks("org.extract", "pdfRound28.tExtract", "extractPage"),
            asks("org.delete", "pdfRound28.tDelete", "deletePage"),
        ],
    ),
    (
        "pdfRound28.gFile",
        &[
            asks("conv.preflight", "pdfRound28.tPreflight", "preflight"),
            keeps("file.reduceSize", "pdfRound28.tReduce", "file"),
            tool("file.save", "pdfRound28.tSave", "save"),
        ],
    ),
];

fn tool_of(cmd: &str) -> Option<&'static Tool28> {
    TOOLS.iter().flat_map(|g| g.1).find(|t| t.cmd == cmd)
}

type Vals = Vec<(&'static str, Val)>;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step28 {
    Tool {
        cmd: &'static str,
        ask: bool,
        vals: Vals,
    },
    Panel(String),
    Note(String),
    Divider,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Action28 {
    pub name: String,
    pub steps: Vec<Step28>,
}

/// An action being run: the files (none: the open document), where it stands.
#[derive(Debug, Default)]
struct Run28 {
    action: usize,
    files: Vec<PathBuf>,
    /// File and step; `None` before Start and after the end.
    at: Option<(usize, usize)>,
    /// Waiting for the file to be opened since.
    opening: Option<Instant>,
    done: bool,
    failed: Vec<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct Actions28 {
    list: Vec<Action28>,
    loaded: bool,
    /// The action in the dialog and its place in the list (`None`: a new one).
    draft: Action28,
    place: Option<usize>,
    /// The step the dialog's box was last painted for.
    shown: usize,
    /// Folded groups of the tools.
    folded: Vec<usize>,
    /// The step whose settings the dialog on top is asked for, and that dialog's depth.
    capture: Option<(usize, usize)>,
    run: Option<Run28>,
}

/// Actions as text: a line per action (`A`) followed by one per step.
fn to_text(list: &[Action28]) -> String {
    let mut s = String::from("# BlueEditor actions (round 28)\n");
    for a in list {
        s.push_str(&format!("A\t{}\n", esc(&a.name)));
        for st in &a.steps {
            match st {
                Step28::Tool { cmd, ask, vals } => {
                    s.push_str(&format!("T\t{cmd}\t{}", u8::from(*ask)));
                    for (k, v) in vals {
                        s.push_str(&format!("\t{k}={}", val_text(v)));
                    }
                }
                Step28::Panel(t) => s.push_str(&format!("P\t{}", esc(t))),
                Step28::Note(t) => s.push_str(&format!("N\t{}", esc(t))),
                Step28::Divider => s.push('D'),
            }
            s.push('\n');
        }
    }
    s
}

/// Read [`to_text`]; lines that are not understood (a tool of another version) are left out.
fn from_text(s: &str) -> Vec<Action28> {
    let mut list: Vec<Action28> = Vec::new();
    for l in s.lines() {
        let mut p = l.split('\t');
        let (kind, one) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        if kind == "A" {
            list.push(Action28 {
                name: unesc(one),
                steps: Vec::new(),
            });
            continue;
        }
        let Some(a) = list.last_mut() else { continue };
        match kind {
            "T" => {
                let Some(t) = tool_of(one) else { continue };
                let ask = p.next() == Some("1") || t.asks;
                let vals = p
                    .filter_map(|f| {
                        let (k, v) = f.split_once('=')?;
                        Some((intern(k), text_val(v)?))
                    })
                    .collect();
                a.steps.push(Step28::Tool {
                    cmd: t.cmd,
                    ask,
                    vals,
                });
            }
            "P" => a.steps.push(Step28::Panel(unesc(one))),
            "N" => a.steps.push(Step28::Note(unesc(one))),
            "D" => a.steps.push(Step28::Divider),
            _ => {}
        }
    }
    list
}

fn actions_file() -> Option<PathBuf> {
    presets_file().map(|f| f.with_file_name("editor-actions.txt"))
}

fn step(cmd: &'static str) -> Step28 {
    let asks = tool_of(cmd).is_some_and(|t| t.asks || t.keeps);
    Step28::Tool {
        cmd,
        ask: asks,
        vals: Vec::new(),
    }
}

impl EditorWindow {
    /// The actions, read once; a first start has four to begin with.
    pub(crate) fn ensure_actions28(&mut self) {
        if self.act28.loaded {
            return;
        }
        self.act28.loaded = true;
        let kept = actions_file().and_then(|f| std::fs::read_to_string(f).ok());
        self.act28.list = kept.map_or_else(
            || {
                let make = |key: &str, cmds: &[&'static str]| Action28 {
                    name: self.t(key),
                    steps: cmds.iter().map(|c| step(c)).collect(),
                };
                vec![
                    make(
                        "pdfRound28.aDistribute",
                        &[
                            "org8.add.headerFooter",
                            "org8.add.watermark",
                            "prot.hiddenData",
                            "file.save",
                        ],
                    ),
                    make(
                        "pdfRound28.aAccessible",
                        &["acc.autotag", "acc.alt", "acc.check"],
                    ),
                    make(
                        "pdfRound28.aSensitive",
                        &[
                            "prot.searchRedact",
                            "prot.applyRedact",
                            "prot.sanitize",
                            "file.save",
                        ],
                    ),
                    make(
                        "pdfRound28.aArchive",
                        &["org8.add.headerFooter", "file.reduceSize"],
                    ),
                ]
            },
            |s| from_text(&s),
        );
        self.names28();
    }

    /// The File page lists the names.
    fn names28(&mut self) {
        self.r.actions28 = self.act28.list.iter().map(|a| a.name.clone()).collect();
    }

    fn store_actions28(&mut self) {
        self.names28();
        let Some(f) = actions_file() else { return };
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let text = to_text(&self.act28.list);
        if let Err(e) = crate::filejobs28::write_whole(&f, text.as_bytes()) {
            self.set_status(&e);
        }
    }

    /// Commands of the File page; false when `cmd` is another one.
    pub(crate) fn act28_command(&mut self, cmd: &str) -> bool {
        self.ensure_actions28();
        match cmd {
            "act28.create" => self.edit_action28(None),
            "act28.manage" => {
                let f = Form::new(self.t("pdfRound28.manage"), (560.0, 460.0), Vec::new());
                self.form8.push((f, FormWhat::D28(Dlg28::Manage)));
                self.manage_fill28(1);
            }
            _ => {
                let Some(k) = cmd
                    .strip_prefix("act28.run.")
                    .and_then(|k| k.parse::<usize>().ok())
                    .filter(|k| *k < self.act28.list.len())
                else {
                    return false;
                };
                self.act28.run = Some(Run28 {
                    action: k,
                    ..Run28::default()
                });
                let mut f = Form::new(self.t("pdfRound28.run"), (400.0, 640.0), Vec::new());
                f.side = true;
                f.default = "start28";
                self.form8.push((f, FormWhat::D28(Dlg28::Run)));
                self.run_fill28();
            }
        }
        true
    }

    fn step_name28(&self, s: &Step28) -> String {
        match s {
            Step28::Tool { cmd, .. } => tool_of(cmd).map_or_else(String::new, |t| self.t(t.key)),
            Step28::Panel(t) | Step28::Note(t) => t.clone(),
            Step28::Divider => "—".repeat(24),
        }
    }

    // ---- Create and edit ----

    fn edit_action28(&mut self, place: Option<usize>) {
        self.act28.place = place;
        self.act28.draft = place
            .and_then(|k| self.act28.list.get(k).cloned())
            .unwrap_or_default();
        let title = if place.is_some() {
            "pdfRound28.editAction"
        } else {
            "pdfRound28.createAction"
        };
        let f = Form::new(self.t(title), (1135.0, 850.0), Vec::new());
        self.form8.push((f, FormWhat::D28(Dlg28::Action)));
        self.action_fill28(None);
    }

    /// The tree's lines: group, or group and tool.
    fn tool_lines28(&self) -> Vec<(usize, Option<&'static Tool28>)> {
        let mut out = Vec::new();
        for (g, (_, tools)) in TOOLS.iter().enumerate() {
            out.push((g, None));
            if !self.act28.folded.contains(&g) {
                out.extend(tools.iter().map(|t| (g, Some(t))));
            }
        }
        out
    }

    fn action_fill28(&mut self, choose: Option<usize>) {
        let Some((f, FormWhat::D28(Dlg28::Action))) = self.form8.last() else {
            return;
        };
        let steps = &self.act28.draft.steps;
        let n = steps.len();
        let sel = choose.unwrap_or_else(|| f.pick("steps28")).min(n);
        let lines = self.tool_lines28();
        let chosen = f.pick("tools28").checked_sub(1);
        let can_add = chosen
            .and_then(|k| lines.get(k))
            .is_some_and(|l| l.1.is_some());
        let on = |b: bool| if b { On::Always } else { On::Never };
        let t = |k: &str| self.t(k);
        let names: Vec<String> = lines
            .iter()
            .map(|(g, l)| l.map_or_else(|| t(TOOLS[*g].0), |l| t(l.key)))
            .collect();
        let tree = lines
            .iter()
            .map(|(g, l)| Row28 {
                icon: l.map_or("", |l| l.icon),
                fold: l.is_none().then(|| !self.act28.folded.contains(g)),
                indent: if l.is_some() { 14.0 } else { 0.0 },
                ..Row28::default()
            })
            .collect();
        let step_rows = steps
            .iter()
            .map(|s| match s {
                Step28::Tool { cmd, ask, .. } => Row28 {
                    icon: tool_of(cmd).map_or("", |t| t.icon),
                    right: if *ask {
                        t("pdfRound28.asksUser")
                    } else {
                        String::new()
                    },
                    indent: 14.0,
                    ..Row28::default()
                },
                _ => Row28::default(),
            })
            .collect();
        let step_names = steps.iter().map(|s| self.step_name28(s)).collect();
        let picked = sel.checked_sub(1).and_then(|k| steps.get(k));
        let (free, ask, sets) = match picked {
            Some(Step28::Tool { cmd, ask, .. }) => {
                let t = tool_of(cmd);
                (
                    t.is_some_and(|t| t.keeps),
                    *ask,
                    t.is_some_and(|t| t.keeps) && !*ask,
                )
            }
            _ => (false, false, false),
        };
        let b = |id, y: f32, key: &str, o: On| button(id, [943.0, y, 135.0, 35.0], t(key), o);
        let c = vec![
            label(36.0, 66.0, t("pdfRound28.chooseTools")),
            Ctl::ListBox {
                id: "tools28",
                r: [36.0, 92.0, 360.0, 690.0],
                items: names,
                on: On::Always,
            },
            button(
                "addTool28",
                [426.0, 380.0, 102.0, 40.0],
                t("pdfRound28.addTool"),
                on(can_add),
            ),
            label(556.0, 66.0, t("pdfRound28.stepsToShow")),
            Ctl::ListBox {
                id: "steps28",
                r: [556.0, 92.0, 355.0, 640.0],
                items: step_names,
                on: On::Always,
            },
            Ctl::Check {
                id: "ask28",
                x: 556.0,
                y: 758.0,
                label: t("pdfRound28.promptUser"),
                on: on(free),
            },
            button(
                "settings28",
                [741.0, 742.0, 170.0, 32.0],
                t("pdfRound28.specify"),
                on(sets),
            ),
            b("panel28", 95.0, "pdfRound28.addPanel", On::Always),
            b("note28", 175.0, "pdfRound28.addNote", On::Always),
            b("line28", 255.0, "pdfRound28.addDivider", On::Always),
            b("up28", 335.0, "pdfRound28.moveUp", on(sel > 1)),
            b(
                "down28",
                415.0,
                "pdfRound28.moveDown",
                on(sel > 0 && sel < n),
            ),
            b("remove28", 495.0, "pdfRound28.remove", on(sel > 0)),
            button(
                "ok",
                [788.0, 795.0, 125.0, 35.0],
                t("pdfReader.save"),
                on(n > 0),
            ),
            button(
                "cancel",
                [961.0, 795.0, 125.0, 35.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        if let Some((f, _)) = self.form8.last_mut() {
            f.ctls = c;
            for (id, rows) in [("tools28", tree), ("steps28", step_rows)] {
                f.looks.insert(id, Look28 { height: 32.0, rows });
            }
            f.set("steps28", Val::Pick(sel));
            f.set("ask28", Val::Pick(usize::from(ask)));
        }
        self.act28.shown = sel;
    }

    /// Lists and boxes of the dialog changed: buttons and marks follow.
    pub(crate) fn action_after_input28(&mut self) {
        let Some((f, FormWhat::D28(what))) = self.form8.last_mut() else {
            return;
        };
        match what {
            Dlg28::Action => {
                let part = std::mem::take(&mut f.part);
                let (line, sel, ask) = (f.pick("tools28"), f.pick("steps28"), f.pick("ask28") == 1);
                if part == 1 {
                    if let Some((g, None)) = line
                        .checked_sub(1)
                        .and_then(|k| self.tool_lines28().get(k).copied())
                    {
                        let folded = &mut self.act28.folded;
                        if let Some(k) = folded.iter().position(|x| *x == g) {
                            folded.remove(k);
                        } else {
                            folded.push(g);
                        }
                    }
                }
                // The box belongs to the step it was painted for.
                let hot = self.act28.shown == sel;
                if let (true, Some(Step28::Tool { cmd, ask: a, .. })) = (
                    hot,
                    sel.checked_sub(1)
                        .and_then(|k| self.act28.draft.steps.get_mut(k)),
                ) {
                    if tool_of(cmd).is_some_and(|t| t.keeps) {
                        *a = ask;
                    }
                }
                self.action_fill28(None);
            }
            Dlg28::Manage => {
                let k = f.pick("acts28");
                self.manage_fill28(k);
            }
            Dlg28::Optimize | Dlg28::Portfolio => self.files_fill28(),
            Dlg28::Index => self.index_refill28(),
            Dlg28::Run => self.run_fill28(),
            _ => {}
        }
    }

    pub(crate) fn action28_button(&mut self, id: &'static str) -> bool {
        let Some((f, _)) = self.form8.last() else {
            return true;
        };
        let (sel, line) = (f.pick("steps28"), f.pick("tools28"));
        let mut choose = sel;
        match id {
            "addTool28" => {
                let t = line
                    .checked_sub(1)
                    .and_then(|k| self.tool_lines28().get(k).and_then(|l| l.1));
                if let Some(t) = t {
                    choose = self.add_step28(step(t.cmd));
                }
            }
            "panel28" => {
                self.ask_text28(TextFor28::Panel, "");
                return true;
            }
            "note28" => {
                self.ask_text28(TextFor28::Note, "");
                return true;
            }
            "line28" => choose = self.add_step28(Step28::Divider),
            "up28" if sel > 1 => {
                self.act28.draft.steps.swap(sel - 1, sel - 2);
                choose = sel - 1;
            }
            "down28" if sel > 0 && sel < self.act28.draft.steps.len() => {
                self.act28.draft.steps.swap(sel - 1, sel);
                choose = sel + 1;
            }
            "remove28" if sel > 0 && sel <= self.act28.draft.steps.len() => {
                self.act28.draft.steps.remove(sel - 1);
            }
            "settings28" => {
                self.capture_open28(sel - 1);
                return true;
            }
            "ok" if !self.act28.draft.steps.is_empty() => {
                let name = self.act28.draft.name.clone();
                self.ask_text28(TextFor28::Name, &name);
                return true;
            }
            "cancel" => {
                self.form8.pop();
                return true;
            }
            _ => {}
        }
        self.action_fill28(Some(choose));
        true
    }

    /// Put a step after the chosen one; its place, from 1.
    fn add_step28(&mut self, s: Step28) -> usize {
        let sel = self
            .form8
            .iter()
            .rev()
            .find(|f| matches!(f.1, FormWhat::D28(Dlg28::Action)))
            .map_or(0, |(f, _)| f.pick("steps28"));
        let steps = &mut self.act28.draft.steps;
        let at = if sel == 0 {
            steps.len()
        } else {
            sel.min(steps.len())
        };
        steps.insert(at, s);
        at + 1
    }

    fn ask_text28(&mut self, what: TextFor28, text: &str) {
        let (title, say) = match what {
            TextFor28::Panel => ("pdfRound28.addPanel", "pdfRound28.panelName"),
            TextFor28::Note => ("pdfRound28.addNote", "pdfRound28.noteText"),
            TextFor28::Name => ("pdfRound28.saveAction", "pdfRound28.actionName"),
        };
        let c = vec![
            label(17.0, 62.0, self.t(say)),
            edit("text", [17.0, 80.0, 420.0, 28.0], On::Always),
            button(
                "ok",
                [246.0, 125.0, 91.0, 28.0],
                self.t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [346.0, 125.0, 91.0, 28.0],
                self.t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(self.t(title), (454.0, 170.0), c)
            .with("text", Val::Text(text.to_owned()))
            .focused("text");
        self.form8.push((f, FormWhat::D28(Dlg28::ActionText(what))));
    }

    pub(crate) fn text28_button(&mut self, id: &str, what: TextFor28) -> bool {
        let text = self
            .form8
            .last()
            .map_or_else(String::new, |(f, _)| f.text("text").trim().to_owned());
        if id == "ok" && text.is_empty() {
            return true;
        }
        self.form8.pop();
        if id != "ok" {
            return true;
        }
        let choose = match what {
            TextFor28::Panel => self.add_step28(Step28::Panel(text)),
            TextFor28::Note => self.add_step28(Step28::Note(text)),
            TextFor28::Name => {
                self.form8.pop();
                let mut a = std::mem::take(&mut self.act28.draft);
                a.name = text;
                match self.act28.place.and_then(|k| self.act28.list.get_mut(k)) {
                    Some(old) => *old = a,
                    None => self.act28.list.push(a),
                }
                self.store_actions28();
                if matches!(self.form8.last(), Some((_, FormWhat::D28(Dlg28::Manage)))) {
                    let k = self.act28.place.map_or(self.act28.list.len(), |k| k + 1);
                    self.manage_fill28(k);
                }
                return true;
            }
        };
        self.action_fill28(Some(choose));
        true
    }

    // ---- Settings of a step ----

    /// Open the step's own dialog to take its settings from; it needs an open document.
    fn capture_open28(&mut self, k: usize) {
        let Some(Step28::Tool { cmd, vals, .. }) = self.act28.draft.steps.get(k).cloned() else {
            return;
        };
        if self.r.view().is_none() {
            let text = self.t("pdfRound28.needDocument");
            self.message18("pdfRound28.specify", &text);
            return;
        }
        let depth = self.form8.len();
        self.run(cmd, &Estimate);
        if self.form8.len() > depth {
            self.apply_vals28(&vals);
            self.act28.capture = Some((k, self.form8.len()));
        }
    }

    /// Fill the dialog on top with kept settings.
    fn apply_vals28(&mut self, vals: &Vals) {
        if let Some((f, _)) = self.form8.last_mut() {
            for (k, v) in vals {
                f.set(k, v.clone());
            }
        }
    }

    /// OK or Cancel of a dialog opened for its settings; true when it was that one.
    pub(crate) fn capture_button28(&mut self, id: &str) -> bool {
        let Some((k, depth)) = self.act28.capture else {
            return false;
        };
        if self.form8.len() < depth {
            self.act28.capture = None;
            return false;
        }
        if self.form8.len() != depth || !matches!(id, "ok" | "cancel") {
            return false;
        }
        self.act28.capture = None;
        let Some((f, _)) = self.form8.pop() else {
            return true;
        };
        if id == "ok" {
            let secret = f.secret.clone();
            let kept = f
                .vals
                .into_iter()
                .filter(|(k, _)| !secret.contains(k))
                .collect();
            if let Some(Step28::Tool { vals, .. }) = self.act28.draft.steps.get_mut(k) {
                *vals = kept;
            }
        }
        true
    }

    // ---- Manage ----

    fn manage_fill28(&mut self, choose: usize) {
        let n = self.act28.list.len();
        let sel = choose.min(n);
        let t = |k: &str| self.t(k);
        let on = |b: bool| if b { On::Always } else { On::Never };
        let b = |id, y: f32, key: &str, o: On| button(id, [404.0, y, 135.0, 32.0], t(key), o);
        let c = vec![
            label(20.0, 58.0, t("pdfRound28.actionsList")),
            Ctl::ListBox {
                id: "acts28",
                r: [20.0, 76.0, 364.0, 320.0],
                items: self.act28.list.iter().map(|a| a.name.clone()).collect(),
                on: On::Always,
            },
            b("new28", 76.0, "pdfRound28.newAction", On::Always),
            b("edit28", 118.0, "pdfRound28.edit", on(sel > 0)),
            b("copy28", 160.0, "pdfRound28.copy", on(sel > 0)),
            b("up28", 202.0, "pdfRound28.moveUp", on(sel > 1)),
            b(
                "down28",
                244.0,
                "pdfRound28.moveDown",
                on(sel > 0 && sel < n),
            ),
            b("remove28", 286.0, "pdfRound28.remove", on(sel > 0)),
            button(
                "cancel",
                [404.0, 412.0, 135.0, 32.0],
                t("pdfReader.close"),
                On::Always,
            ),
        ];
        let look = Look28 {
            height: 32.0,
            rows: vec![Row28::default(); n],
        };
        if let Some((f, FormWhat::D28(Dlg28::Manage))) = self.form8.last_mut() {
            f.ctls = c;
            f.looks.insert("acts28", look);
            f.set("acts28", Val::Pick(sel));
        }
    }

    pub(crate) fn manage28_button(&mut self, id: &str) -> bool {
        let sel = self.form8.last().map_or(0, |(f, _)| f.pick("acts28"));
        let list = &mut self.act28.list;
        let at = sel.checked_sub(1).filter(|k| *k < list.len());
        let choose = match (id, at) {
            ("new28", _) => {
                self.edit_action28(None);
                return true;
            }
            ("edit28", Some(k)) => {
                self.edit_action28(Some(k));
                return true;
            }
            ("copy28", Some(k)) => {
                let mut a = list[k].clone();
                a.name.push_str(" (2)");
                list.insert(k + 1, a);
                k + 2
            }
            ("up28", Some(k)) if k > 0 => {
                list.swap(k, k - 1);
                k
            }
            ("down28", Some(k)) if k + 1 < list.len() => {
                list.swap(k, k + 1);
                k + 2
            }
            ("remove28", Some(k)) => {
                list.remove(k);
                sel
            }
            ("cancel", _) => {
                self.form8.pop();
                return true;
            }
            _ => return true,
        };
        self.store_actions28();
        self.manage_fill28(choose);
        true
    }

    // ---- Run ----

    fn run_fill28(&mut self) {
        let Some(run) = &self.act28.run else { return };
        let Some(a) = self.act28.list.get(run.action) else {
            return;
        };
        let t = |k: &str| self.t(k);
        let busy = run.at.is_some();
        let on = |b: bool| if b { On::Always } else { On::Never };
        let (files, marks): (Vec<String>, Vec<Row28>) = if run.files.is_empty() {
            let name = self.r.tab_name(self.r.active_tab());
            let name = name.map_or_else(|| t("pdfRound28.noFile"), str::to_owned);
            (vec![name], vec![Row28::default()])
        } else {
            run.files
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    let name = p.file_name().unwrap_or_default().to_string_lossy();
                    let right = if run.failed.contains(&k) {
                        t("pdfRound28.failed")
                    } else if run.done || run.at.is_some_and(|at| at.0 > k) {
                        t("pdfRound28.finished")
                    } else {
                        String::new()
                    };
                    let row = Row28 {
                        right,
                        ..Row28::default()
                    };
                    (name.into_owned(), row)
                })
                .unzip()
        };
        let done = |k: usize| run.done || run.at.is_some_and(|at| at.1 > k);
        let rows = a
            .steps
            .iter()
            .enumerate()
            .map(|(k, s)| Row28 {
                check: matches!(s, Step28::Tool { .. }).then(|| done(k)),
                ..Row28::default()
            })
            .collect();
        let ready = !run.files.is_empty() || self.r.view().is_some();
        let go = if busy {
            "pdfRound28.stop"
        } else {
            "pdfRound28.start"
        };
        let c = vec![
            label(20.0, 58.0, a.name.clone()),
            label(20.0, 92.0, t("pdfRound28.filesToProcess")),
            rlabel(
                380.0,
                92.0,
                if run.done {
                    t("pdfRound28.finished")
                } else {
                    String::new()
                },
                On::Always,
            ),
            Ctl::ListBox {
                id: "files28",
                r: [20.0, 108.0, 360.0, 118.0],
                items: files,
                on: On::Always,
            },
            button(
                "addRun28",
                [20.0, 236.0, 120.0, 30.0],
                t("pdfRound28.addFiles"),
                on(!busy),
            ),
            button(
                "clearRun28",
                [150.0, 236.0, 120.0, 30.0],
                t("pdfRound28.clear"),
                on(!busy && !run.files.is_empty()),
            ),
            label(20.0, 292.0, t("pdfRound28.steps")),
            Ctl::ListBox {
                id: "todo28",
                r: [20.0, 308.0, 360.0, 268.0],
                items: a.steps.iter().map(|s| self.step_name28(s)).collect(),
                on: On::Always,
            },
            button("start28", [146.0, 592.0, 110.0, 32.0], t(go), on(ready)),
            button(
                "cancel",
                [270.0, 592.0, 110.0, 32.0],
                t("pdfReader.close"),
                on(!busy),
            ),
        ];
        let now = run.at.map_or(0, |at| at.1 + 1);
        if let Some((f, FormWhat::D28(Dlg28::Run))) = self.form8.last_mut() {
            f.ctls = c;
            f.looks.insert(
                "files28",
                Look28 {
                    height: 26.0,
                    rows: marks,
                },
            );
            f.looks.insert("todo28", Look28 { height: 30.0, rows });
            if busy {
                f.set("todo28", Val::Pick(now));
            }
        }
    }

    pub(crate) fn run28_button(&mut self, id: &str) -> bool {
        let Some(run) = self.act28.run.as_mut() else {
            self.form8.pop();
            return true;
        };
        match id {
            "addRun28" => {
                let filters = vec![("PDF (*.pdf)".into(), "*.pdf".into())];
                self.push(ReaderRequest::PickFile {
                    purpose: "run28.pathlist".into(),
                    filters,
                });
            }
            "clearRun28" => run.files.clear(),
            "start28" => {
                if run.at.take().is_none() {
                    run.done = false;
                    run.failed.clear();
                    self.run_file28(0);
                }
            }
            "cancel" => {
                self.act28.run = None;
                self.form8.pop();
                return true;
            }
            _ => {}
        }
        self.run_fill28();
        true
    }

    pub(crate) fn run28_picked(&mut self, purpose: &str, path: &Path) -> bool {
        if purpose != "run28" {
            return false;
        }
        if let Some(run) = self.act28.run.as_mut() {
            if !run.files.iter().any(|f| f == path) {
                run.files.push(path.to_path_buf());
            }
            run.done = false;
        }
        self.run_fill28();
        true
    }

    /// Go on with file `k`, or end.
    fn run_file28(&mut self, k: usize) {
        let Some(run) = self.act28.run.as_mut() else {
            return;
        };
        if k > 0 && k >= run.files.len() {
            run.at = None;
            run.done = true;
            return;
        }
        run.at = Some((k, 0));
        run.opening = None;
        if let Some(f) = run.files.get(k).cloned() {
            run.opening = Some(Instant::now());
            self.push(ReaderRequest::Open(Some(f)));
        }
    }

    /// One step of the running action, when no dialog waits for the user.
    pub(crate) fn act28_tick(&mut self) -> bool {
        const PATIENCE: Duration = Duration::from_secs(20);
        let Some((file, at)) = self.act28.run.as_ref().and_then(|r| r.at) else {
            return false;
        };
        let free = matches!(self.form8.last(), Some((_, FormWhat::D28(Dlg28::Run))))
            && self.dialog.is_none()
            && self.dialog2.is_none()
            && self.trans.is_none()
            && self.colors17.is_none();
        if !free {
            return false;
        }
        let Some(run) = self.act28.run.as_mut() else {
            return false;
        };
        if let Some(since) = run.opening {
            let there = self.r.path().zip(run.files.get(file));
            if there.is_some_and(|(a, b)| a == b) {
                run.opening = None;
            } else if since.elapsed() > PATIENCE {
                // Not opened (an error, or a password not given): the next one.
                run.failed.push(file);
                self.run_file28(file + 1);
                self.run_fill28();
                return true;
            } else {
                return false;
            }
        }
        let next = self
            .act28
            .list
            .get(run.action)
            .and_then(|a| a.steps.get(at).cloned());
        let Some(next) = next else {
            self.run_file28(file + 1);
            self.run_fill28();
            return true;
        };
        run.at = Some((file, at + 1));
        if let Step28::Tool { cmd, ask, vals } = next {
            let depth = self.form8.len();
            self.run(cmd, &Estimate);
            if self.form8.len() > depth {
                self.apply_vals28(&vals);
                if !ask {
                    self.form8_button("ok");
                }
            }
        }
        self.run_fill28();
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn actions_are_kept_as_text() {
        let list = vec![Action28 {
            name: "Một\thai".into(),
            steps: vec![
                Step28::Tool {
                    cmd: "org8.add.watermark",
                    ask: false,
                    vals: vec![
                        ("text", Val::Text("a=b\nc".into())),
                        ("color", Val::Color([1, 2, 3])),
                        ("where", Val::Pick(2)),
                    ],
                },
                Step28::Panel("P".into()),
                Step28::Note("đọc kỹ".into()),
                Step28::Divider,
                step("prot.password"),
            ],
        }];
        assert_eq!(from_text(&to_text(&list)), list);
        // A tool that is gone and lines before the first action are left out; a password step
        // asks whatever the file says.
        let odd = from_text("P\tx\nA\tq\nT\tno.such\t0\nT\tprot.password\t0\n");
        assert_eq!(odd[0].steps, [step("prot.password")]);
        assert_eq!(odd.len(), 1);
    }
}
