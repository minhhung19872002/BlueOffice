//! BlueDoc round 27 (docs/ui/REPORT.md "Vòng 27"): the keys round 26 left — Insert (overtype
//! or paste as File › Options › Advanced says; Shift+Insert pastes, Ctrl+Insert copies) and
//! the numeric keypad's bindings of the reference (Ctrl+Num− en dash, Ctrl+Alt+Num− em dash,
//! Ctrl+Num5 select all, Alt+Num5 select the table, Alt+Shift+Num5 Normal style,
//! Alt+Shift+Num+ / Num− expand / collapse in Outline view, Ctrl+Alt+Num+ Customize
//! Keyboard); F6 / Shift+F6 moving the keyboard between the window's regions (document, open
//! panes, status bar, ribbon) as the reference's NextPane / PrevPane; F1 BlueDoc Help. A child
//! module of the shell.
use super::DocWindow;
use crate::{Input, Key, Mods, Painter, TextMeasure};
use bo_edit::{Pos, Selection};
use bo_engine::edit::Command;
use bo_render::Rgba;

#[cfg(test)]
#[path = "doc_r27_tests.rs"]
mod tests;

/// A region the keyboard can be in besides the document (F6 / Shift+F6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    /// The Navigation pane (its search box takes the keys).
    Nav,
    /// The pane docked at the right (Format pane, comments, spelling).
    RightPane,
    /// The status bar with item `n` focused.
    Status(usize),
    /// The ribbon (its key tips).
    Ribbon,
}

/// Round-27 state of the window.
#[derive(Default)]
pub(super) struct R27 {
    /// Where the keyboard is (`None`: the document).
    pub(super) region: Option<Region>,
    /// Record Macro › Keyboard: the macro to record once its key is assigned.
    pending_record: Option<String>,
    /// Insert › Equation › Ink Equation: the writing pad.
    pub(super) ink: Option<crate::doc_ink27::InkPad>,
}

/// The macro name of a Record Macro spec (`{"name":…}`).
fn macro_name(spec: &str) -> String {
    serde_json::from_str::<serde_json::Value>(spec)
        .ok()
        .and_then(|v| v["name"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "Macro1".into())
}

/// Status bar items F6 walks: page, words, proofing, language, the three views.
const STATUS_ITEMS: usize = 7;

impl DocWindow {
    /// Keys of round 27; `None` lets the input through. Runs after menus and dialogs, before
    /// the key tips and round 26.
    pub(super) fn r27_input(&mut self, input: &Input, text: &dyn TextMeasure) -> Option<bool> {
        if self.read_mode.is_some() || self.backstage.is_some() {
            return None;
        }
        if self.r27.ink.is_some() {
            return Some(self.r27_ink_input(input));
        }
        let Input::Key(k, m) = input else {
            if let Input::Text(s) = input {
                self.r27_overtype(s);
            }
            if matches!(input, Input::Press { .. }) {
                self.r27.region = None;
            }
            return None;
        };
        let (k, m) = (*k, *m);
        let plain = !m.ctrl && !m.alt && !m.shift;
        // A key assigned to a recorded macro runs it (Customize Keyboard › Macros).
        if self.r3.form.is_none() && self.menu.is_none() {
            if let Some(name) = crate::doc_forms::r17::key_name(k, m).and_then(|n| {
                self.r17
                    .keys
                    .iter()
                    .find(|(key, t)| *key == n && t.starts_with("macro:"))
                    .map(|(_, t)| t["macro:".len()..].to_owned())
            }) {
                return Some(self.r26_run_macro(&name));
            }
        }
        if k == Key::F(6) && !m.ctrl && !m.alt {
            return Some(self.r27_cycle(!m.shift, text));
        }
        if let Some(r) = self.r27.region {
            if let Some(done) = self.r27_region_key(r, k, m, text) {
                return Some(done);
            }
        }
        Some(match (k, m.ctrl, m.alt, m.shift) {
            (Key::F(1), false, false, false) => self.r27_help(),
            // Ctrl+Alt+Enter: style separator; Ctrl+Alt+K: AutoFormat.
            (Key::Enter, true, true, false) => self.view.run_command(Command::InsertStyleSeparator),
            (Key::Letter('k'), true, true, false) => {
                self.r27_open(crate::doc_forms::DocFormKind::AutoFormat27)
            }
            (Key::Insert, false, false, true) => self.action("edit.paste"),
            (Key::Insert, true, false, false) => self.action("edit.copy"),
            (Key::Insert, false, false, false) if plain => self.r27_insert_key(),
            // Ctrl+Num− an en dash, Ctrl+Alt+Num− an em dash (the reference's "–" / "—").
            (Key::NumMinus, true, false, false) => self.r27_insert("\u{2013}"),
            (Key::NumMinus, true, true, false) => self.r27_insert("\u{2014}"),
            (Key::Num5, true, false, false) => self.action("edit.selectAll"),
            (Key::Num5, false, true, false) => self.action("table.select.table"),
            (Key::Num5, false, true, true) => {
                self.handle(Input::Key(Key::Letter('n'), ctrl_shift()), text)
            }
            (Key::NumPlus | Key::NumMinus, false, true, true) => {
                let c = if k == Key::NumPlus { '+' } else { '-' };
                self.handle(Input::Key(Key::Letter(c), m), text)
            }
            // Ctrl+Alt+Num+: Customize Keyboard (the reference then waits for a command).
            (Key::NumPlus, true, true, false) => {
                self.r27_open(crate::doc_forms::DocFormKind::CustomizeKeyboard)
            }
            _ => return None,
        })
    }

    fn r27_insert(&mut self, s: &str) -> bool {
        self.view
            .run_command(Command::InsertText { text: s.into() })
    }

    pub(super) fn r27_open(&mut self, kind: crate::doc_forms::DocFormKind) -> bool {
        self.menu = None;
        let c = self.form_context();
        let f = crate::doc_forms::open(kind, &self.strings, &c);
        self.r3.form = Some(f);
        self.relayout_pending = true;
        true
    }

    /// Insert alone: toggles overtype when Options › Advanced › "Use the Insert key to
    /// control overtype mode" is on, else pastes when "Use the Insert key for paste" is on,
    /// else nothing (the reference's defaults: both off).
    fn r27_insert_key(&mut self) -> bool {
        let x = &self.r6.prefs.extra;
        if x.insert_overtype {
            self.r6.prefs.extra.overtype = !x.overtype;
            true
        } else if x.insert_paste {
            self.action("edit.paste")
        } else {
            false
        }
    }

    /// Overtype: typed text replaces as many characters after the caret (not past the end
    /// of the paragraph).
    fn r27_overtype(&mut self, s: &str) {
        if !self.r6.prefs.extra.overtype {
            return;
        }
        let Some(sel) = self
            .view
            .engine()
            .session()
            .map(|x| x.selection().ordered())
        else {
            return;
        };
        if sel.0 != sel.1 {
            return;
        }
        let at = sel.1;
        let Some(para) = self
            .view
            .engine()
            .session()
            .and_then(|x| x.para_text(at.para))
        else {
            return;
        };
        let n = s.chars().count();
        let end = para.get(at.offset..).map_or(at.offset, |rest| {
            at.offset + rest.chars().take(n).map(char::len_utf8).sum::<usize>()
        });
        if end > at.offset {
            self.view.run_command(Command::SetSelection {
                selection: Selection {
                    anchor: at,
                    focus: Pos {
                        para: at.para,
                        offset: end,
                    },
                },
            });
        }
    }

    /// The regions F6 goes through, in order after the document.
    fn r27_regions(&self) -> Vec<Region> {
        let mut out = Vec::new();
        if self.nav.is_some() {
            out.push(Region::Nav);
        }
        if self.r21.fmt.is_some() || self.comments_pane.is_some() || self.spell_pane.is_some() {
            out.push(Region::RightPane);
        }
        out.push(Region::Status(0));
        out.push(Region::Ribbon);
        out
    }

    /// F6 (`next`) / Shift+F6: the keyboard goes to the next / previous region.
    fn r27_cycle(&mut self, next: bool, text: &dyn TextMeasure) -> bool {
        let regions = self.r27_regions();
        let same = |a: Region, b: Region| std::mem::discriminant(&a) == std::mem::discriminant(&b);
        let cur = self
            .r27
            .region
            .and_then(|r| regions.iter().position(|x| same(*x, r)));
        // Positions: 0 = the document, 1.. = the regions.
        let n = regions.len() + 1;
        let at = cur.map_or(0, |i| i + 1);
        let to = if next { (at + 1) % n } else { (at + n - 1) % n };
        self.r27_leave(text);
        self.r27.region = if to == 0 { None } else { Some(regions[to - 1]) };
        match self.r27.region {
            Some(Region::Nav) => {
                if let Some(nav) = self.nav.as_mut() {
                    nav.focus = true;
                }
            }
            Some(Region::Ribbon) => {
                // The ribbon takes the keyboard with its key tips, as after F10 (the F10
                // goes through while no region holds the keyboard).
                self.r27.region = None;
                self.handle(Input::Key(Key::F(10), Mods::default()), text);
                self.r25_focus_active_tab();
                self.r27.region = Some(Region::Ribbon);
            }
            _ => {}
        }
        true
    }

    /// The keyboard leaves its region.
    fn r27_leave(&mut self, text: &dyn TextMeasure) {
        match self.r27.region {
            Some(Region::Nav) => {
                if let Some(nav) = self.nav.as_mut() {
                    nav.focus = false;
                }
            }
            Some(Region::Ribbon) => {
                for _ in 0..4 {
                    if !self.r25_active() {
                        break;
                    }
                    self.handle(Input::Key(Key::Escape, Mods::default()), text);
                }
            }
            _ => {}
        }
    }

    /// A key while the keyboard is in region `r` (`None`: it goes on as usual).
    fn r27_region_key(
        &mut self,
        r: Region,
        k: Key,
        m: Mods,
        text: &dyn TextMeasure,
    ) -> Option<bool> {
        match r {
            Region::Status(i) => Some(match k {
                Key::Left | Key::Up => {
                    self.r27.region = Some(Region::Status((i + STATUS_ITEMS - 1) % STATUS_ITEMS));
                    true
                }
                Key::Right | Key::Down | Key::Tab => {
                    self.r27.region = Some(Region::Status((i + 1) % STATUS_ITEMS));
                    true
                }
                Key::Escape => {
                    self.r27.region = None;
                    true
                }
                Key::Enter | Key::Letter(' ') => {
                    let [x, y, w, h] = self.r27_status_rect(i, text);
                    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                    self.r27.region = None;
                    let a = self.handle(
                        Input::Press {
                            x: cx,
                            y: cy,
                            count: 1,
                            shift: false,
                        },
                        text,
                    );
                    let b = self.handle(Input::Release { x: cx, y: cy }, text);
                    a || b
                }
                // Other keys stay in the status bar (as the reference's).
                _ => !m.ctrl,
            }),
            Region::Ribbon => {
                if self.r25_active() {
                    None
                } else {
                    // The key tips ended (a command ran or Esc): back in the document.
                    self.r27.region = None;
                    None
                }
            }
            Region::RightPane => {
                if k == Key::Escape {
                    self.r27.region = None;
                    return Some(true);
                }
                None
            }
            Region::Nav => {
                if self.nav.as_ref().is_none_or(|n| !n.focus) {
                    self.r27.region = None;
                }
                None
            }
        }
    }

    /// Window rectangle of status bar item `i` (page, words, proofing, language, views).
    fn r27_status_rect(&mut self, i: usize, text: &dyn TextMeasure) -> [f32; 4] {
        self.layout_status(text);
        let sh = self.status_h();
        let top = self.size.1 - sh;
        let px = |v: f32| (v * self.scale).round();
        let [words_x, book_x, lang_x] = self.status_x;
        match i {
            0 => [px(12.0) - px(4.0), top, words_x - px(12.0) - px(9.0), sh],
            1 => [words_x - px(4.0), top, book_x - words_x - px(46.0), sh],
            2 => [book_x - px(4.0), top, px(24.0), sh],
            3 => [lang_x - px(4.0), top, px(110.0), sh],
            v => self
                .view_rects
                .get(v - 4)
                .copied()
                .unwrap_or([0.0, top, 1.0, sh]),
        }
    }

    /// Input while the Ink Equation pad is open (it takes everything, as a dialog).
    fn r27_ink_input(&mut self, input: &Input) -> bool {
        use crate::doc_ink27::{InkPad, PadOut};
        let r = InkPad::rect(self.size.0, self.size.1, self.scale);
        let k = self.scale;
        let Some(pad) = self.r27.ink.as_mut() else {
            return false;
        };
        match input {
            Input::Press { x, y, .. } => match pad.press(r, k, *x, *y) {
                PadOut::None => false,
                PadOut::Redraw => true,
                PadOut::Close => {
                    self.r27.ink = None;
                    true
                }
                PadOut::Insert => {
                    // No recognition: a new equation at the caret to type the formula in.
                    self.r27.ink = None;
                    self.action("insert.equation.new")
                }
            },
            Input::Drag { x, y } => pad.drag(r, k, *x, *y),
            Input::Release { .. } => {
                pad.release();
                false
            }
            Input::Key(Key::Escape, _) => {
                self.r27.ink = None;
                true
            }
            _ => false,
        }
    }

    /// Paint the focus frame of the region the keyboard is in, and the Ink Equation pad.
    pub(super) fn r27_paint(&self, p: &mut dyn Painter) {
        if let Some(pad) = &self.r27.ink {
            let r = crate::doc_ink27::InkPad::rect(self.size.0, self.size.1, self.scale);
            let t = |k: &str, en: &str| self.t(k, en);
            pad.paint(p, r, self.scale, &t);
        }
        let Some(r) = self.r27.region else {
            return;
        };
        let k = self.scale;
        let rect = match r {
            Region::Status(i) => {
                let sh = self.status_h();
                let top = self.size.1 - sh;
                let px = |v: f32| (v * k).round();
                let [words_x, book_x, lang_x] = self.status_x;
                match i {
                    0 => [px(8.0), top + px(2.0), words_x - px(17.0), sh - px(4.0)],
                    1 => [
                        words_x - px(4.0),
                        top + px(2.0),
                        book_x - words_x - px(46.0),
                        sh - px(4.0),
                    ],
                    2 => [book_x - px(4.0), top + px(2.0), px(24.0), sh - px(4.0)],
                    3 => [lang_x - px(4.0), top + px(2.0), px(110.0), sh - px(4.0)],
                    v => self.view_rects.get(v - 4).copied().unwrap_or([0.0; 4]),
                }
            }
            Region::RightPane => {
                let x = self.doc_right();
                let top = self.chrome_bottom();
                [x, top, self.size.0 - x, self.size.1 - self.status_h() - top]
            }
            Region::Nav | Region::Ribbon => return,
        };
        // A 2 px dark frame, as the reference's keyboard focus.
        let d = (2.0 * k).round().max(1.0);
        let c = Rgba(0x26, 0x26, 0x26, 255);
        let [x, y, w, h] = rect;
        p.fill_rect(x, y, w, d, c);
        p.fill_rect(x, y + h - d, w, d, c);
        p.fill_rect(x, y, d, h, c);
        p.fill_rect(x + w - d, y, d, h, c);
    }

    /// F1: BlueDoc Help.
    fn r27_help(&mut self) -> bool {
        self.r27_open(crate::doc_forms::DocFormKind::Help27)
    }

    /// Interface commands of round 27 (`None`: not one of them).
    pub(super) fn r27_action(&mut self, id: &str) -> Option<bool> {
        Some(match id {
            "help.show" | "r27.help" => self.r27_help(),
            "insert.equation.ink" | "eq.ink" => {
                self.menu = None;
                self.r27.ink = Some(crate::doc_ink27::InkPad::default());
                true
            }
            // Format › AutoFormat… (Ctrl+Alt+K) and AutoFormat Now.
            "format.autoFormat" | "r27.autoFormat" => {
                self.r27_open(crate::doc_forms::DocFormKind::AutoFormat27)
            }
            "format.autoFormatNow" | "r27.autoFormatNow" => {
                self.view.run_command(Command::AutoFormatDocument)
            }
            // AutoFormat and review each change: the changes are tracked, to accept or
            // reject one by one (Review › Accept / Reject).
            "r27.autoFormatReview" => {
                let was = self
                    .view
                    .engine()
                    .session()
                    .is_some_and(bo_edit::Session::track_changes);
                if !was {
                    self.view.run_command(Command::SetTrackChanges { on: true });
                }
                let r = self.view.run_command(Command::AutoFormatDocument);
                if !was {
                    self.view
                        .run_command(Command::SetTrackChanges { on: false });
                }
                r
            }
            "r27.autoFormatOptions" => self.action("tools.autoCorrect"),
            _ if id.starts_with("macro:") => {
                let name = id["macro:".len()..].split('|').next().unwrap_or("");
                self.r26_run_macro(name)
            }
            _ if id.starts_with("r27.recordButton:") => {
                self.r3.form = None;
                let spec = &id["r27.recordButton:".len()..];
                let name = macro_name(spec);
                // The button on the Quick Access Toolbar: the macro's name as its tip, the
                // macros symbol (the reference adds Normal.NewMacros.<name>).
                let entry = format!("macro:{name}|{name}|view.macros");
                let mut p = self.r6.prefs.clone();
                if !p
                    .quick
                    .iter()
                    .any(|q| q.starts_with(&format!("macro:{name}|")))
                {
                    p.quick.push(entry);
                }
                self.r6_set_quick(&p.quick);
                self.r6_store_prefs(p);
                self.action(&format!("r26.startRecording:{spec}"))
            }
            _ if id.starts_with("r27.recordKeyboard:") => {
                let spec = &id["r27.recordKeyboard:".len()..];
                let name = macro_name(spec);
                self.r27.pending_record = Some(spec.to_owned());
                self.menu = None;
                let mut c = self.form_context();
                c.extra["r17"]["styleName"] = serde_json::json!(format!("macro:{name}"));
                c.extra["r17"]["keys"] = serde_json::json!(self.r17.keys);
                let f = crate::doc_forms::open(
                    crate::doc_forms::DocFormKind::CustomizeKeyboard,
                    &self.strings,
                    &c,
                );
                self.r3.form = Some(f);
                self.relayout_pending = true;
                true
            }
            // Customize Keyboard › Assign for a macro: the key runs it; recording starts.
            _ if id.starts_with("r17.key.assign:") && id.contains("\u{1f}macro:") => {
                let spec = &id["r17.key.assign:".len()..];
                let Some((key, target)) = spec.split_once('\u{1f}') else {
                    return Some(false);
                };
                let target = target.trim_end_matches("\u{1f}doc").to_owned();
                self.r17.keys.retain(|(k, _)| k != key);
                self.r17.keys.push((key.to_owned(), target));
                self.r17_save_keys();
                if let Some(spec) = self.r27.pending_record.take() {
                    self.r3.form = None;
                    return Some(self.action(&format!("r26.startRecording:{spec}")));
                }
                true
            }
            _ => return None,
        })
    }
}

fn ctrl_shift() -> Mods {
    Mods {
        ctrl: true,
        shift: true,
        alt: false,
    }
}
