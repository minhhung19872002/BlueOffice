//! BlueDoc round 26 (docs/ui/REPORT.md "Vòng 26"): every key binding of the reference word
//! processor. The reference's table was read from its own instance on a scratch document
//! (`Application.FindKey` over every modifier × key: 267 bindings, no customisations) and the
//! bindings that differ from its public shortcut page were pressed for real in that instance
//! (Ctrl+= / Ctrl+- / Ctrl+0 zoom by 10 % and back to 100 %, Ctrl+Shift+- subscript,
//! Ctrl+Shift+V keeps text only, Ctrl+Shift+C does nothing, Ctrl+Alt+C / Ctrl+Alt+V copy and
//! paste formatting, Ctrl+Alt+- an optional hyphen, Ctrl+Shift+F / P the Font dialog). A child
//! module of the shell so the window's state is at hand.
use super::DocWindow;
use crate::{Input, Key, Mods, Painter, Request, TextMeasure, TextStyle};
use bo_edit::{CharFormat, ParaFormat, Pos, Selection};
use bo_engine::edit::Command;
use serde_json::json;

#[cfg(test)]
#[path = "doc_r26_tests.rs"]
mod tests;

/// One default tab stop (0.5", §17.15.1.25 defaultTabStop): Ctrl+T / Ctrl+Shift+T steps.
const TAB_STEP: i32 = 720;

/// Round-26 state of the window.
#[derive(Default)]
pub(super) struct R26 {
    /// The spike (Ctrl+F3): the cut pieces in order (plain text, HTML, internal form).
    spike: Vec<(String, String, String)>,
    /// F2 / Shift+F2: the text waiting to be moved (copied with `true`) to the caret.
    pending: Option<(Pos, Pos, bool)>,
    /// Shift+F5: the last edit positions, newest last.
    edits: Vec<Pos>,
    /// Shift+F5 presses since the last edit.
    back: usize,
    /// F8 steps: the selection before each, for Shift+F8.
    grown: Vec<(Pos, Pos)>,
    /// Alt+F9: every field shows its code.
    codes: bool,
    /// Macros BlueDoc recorded (name, description, commands), kept by the host.
    pub(super) macros: Vec<Macro>,
    /// The macro being recorded: name and description.
    recording: Option<(String, String)>,
    /// The auto-hide bar showed at the last input (the status bar's layout follows it).
    bar_was: bool,
}

/// A recorded macro: its name, description and the engine commands it runs.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Macro {
    pub(super) name: String,
    #[serde(default)]
    pub(super) description: String,
    pub(super) commands: Vec<serde_json::Value>,
}

/// Ctrl only, Ctrl+Shift, Ctrl+Alt, Ctrl+Alt+Shift, Alt only, Alt+Shift, Shift only.
#[derive(Clone, Copy, PartialEq, Eq)]
enum M {
    C,
    Cs,
    Ca,
    Cas,
    A,
    As,
    S,
    N,
}

fn mods(m: Mods) -> M {
    match (m.ctrl, m.alt, m.shift) {
        (true, false, false) => M::C,
        (true, false, true) => M::Cs,
        (true, true, false) => M::Ca,
        (true, true, true) => M::Cas,
        (false, true, false) => M::A,
        (false, true, true) => M::As,
        (false, false, true) => M::S,
        (false, false, false) => M::N,
    }
}

/// Alt+X: the hex code before `end` of `text` (up to 6 digits, an optional `U+` before them)
/// as its character, or the character before `end` as 4+ upper-case hex digits — as the
/// reference's ToggleCharacterCode (measured: "é" → "00E9", "1e9" → "ǩ", "U+00e9" → "é").
pub(crate) fn toggle_code(text: &str, end: usize) -> Option<(usize, String)> {
    let before = text.get(..end)?;
    let digits: String = before
        .chars()
        .rev()
        .take_while(char::is_ascii_hexdigit)
        .take(6)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if !digits.is_empty() {
        if let Some(c) = u32::from_str_radix(&digits, 16)
            .ok()
            .filter(|v| *v >= 0x20)
            .and_then(char::from_u32)
        {
            let mut start = end - digits.len();
            if before[..start].ends_with("U+") || before[..start].ends_with("u+") {
                start -= 2;
            }
            return Some((start, c.to_string()));
        }
    }
    let c = before.chars().next_back()?;
    Some((end - c.len_utf8(), format!("{:04X}", u32::from(c))))
}

/// Keys the Outline view leaves to the window: its level / expand / first-line keys
/// (Alt+Shift+A, L, 1–9, +, -), the view keys (Ctrl+Alt+P / O / N) and zoom (Ctrl+= / - / 0).
pub(super) fn outline_passes(input: &Input) -> bool {
    match input {
        Input::Key(Key::Letter(c), m) => match mods(*m) {
            M::As => matches!(c, 'a' | 'l' | '1'..='9' | '+' | '-'),
            M::Ca => matches!(c, 'p' | 'o' | 'n'),
            M::C => matches!(c, '+' | '-' | '0'),
            _ => false,
        },
        // Round 27: Alt+Shift+Num+ / Num− (expand / collapse, as Alt+Shift+= / -).
        Input::Key(Key::NumPlus | Key::NumMinus, m) => mods(*m) == M::As,
        _ => false,
    }
}

impl DocWindow {
    fn r26_tr(&self, key: &str, en: &str) -> String {
        self.t(&format!("doc26.{key}"), en)
    }

    fn r26_sel(&self) -> Option<(Pos, Pos)> {
        self.view
            .engine()
            .session()
            .map(|s| s.selection().ordered())
    }

    fn r26_select(&mut self, a: Pos, b: Pos) -> bool {
        self.view.run_command(Command::SetSelection {
            selection: Selection {
                anchor: a,
                focus: b,
            },
        })
    }

    fn r26_text(&mut self, f: CharFormat) -> bool {
        let cmd = Command::FormatText { format: f };
        self.r8.last = Some(cmd.clone());
        self.view.run_command(cmd)
    }

    fn r26_insert(&mut self, text: &str) -> bool {
        self.view
            .run_command(Command::InsertText { text: text.into() })
    }

    fn r26_zoom(&mut self, to: Option<f32>, text: &dyn TextMeasure) -> bool {
        let z = match to {
            Some(step) => ((self.view.zoom() + step) * 10.0).round() / 10.0,
            None => 1.0,
        };
        self.zoom_to(z.clamp(0.1, 5.0), text)
    }

    /// Input the round-26 keys take; `None` lets it through. Runs after menus, dialogs and
    /// key tips, before the window's own Ctrl shortcuts and the document.
    pub(super) fn r26_input(&mut self, input: &Input, text: &dyn TextMeasure) -> Option<bool> {
        if self.read_mode.is_some() || self.backstage.is_some() {
            return None;
        }
        if let Some(r) = self.r26_bar_press(input) {
            return Some(r);
        }
        if self.nav.as_ref().is_some_and(|n| n.focus)
            && matches!(
                input,
                Input::Text(_) | Input::Key(_, Mods { ctrl: false, .. })
            )
        {
            return None;
        }
        match input {
            Input::Text(_) => {
                self.r26.pending = None;
                self.r26_note_edit();
                None
            }
            Input::Key(k, m) => {
                if matches!(k, Key::Backspace | Key::Delete | Key::Enter) && !m.ctrl && !m.alt {
                    if self.r26.pending.is_some() && *k == Key::Enter {
                        return Some(self.r26_finish_move());
                    }
                    self.r26_note_edit();
                }
                if *k == Key::Escape && self.r26.pending.take().is_some() {
                    return Some(true);
                }
                self.r26_key(*k, *m, text)
            }
            _ => None,
        }
    }

    /// An edit at the caret: remembered for Shift+F5 (the reference keeps the last few).
    fn r26_note_edit(&mut self) {
        self.r26.back = 0;
        let Some((_, b)) = self.r26_sel() else {
            return;
        };
        let near = self
            .r26
            .edits
            .last()
            .is_some_and(|p| p.para == b.para && p.offset.abs_diff(b.offset) <= 1);
        if near {
            if let Some(p) = self.r26.edits.last_mut() {
                *p = b;
            }
            return;
        }
        self.r26.edits.push(b);
        if self.r26.edits.len() > 4 {
            self.r26.edits.remove(0);
        }
    }

    /// Shift+F5 / Ctrl+Alt+Z: the previous edit position, going round the last four.
    fn r26_go_back(&mut self) -> bool {
        let n = self.r26.edits.len();
        if n == 0 {
            return false;
        }
        let caret = self.r26_sel().map(|s| s.1);
        let mut i = n - 1 - self.r26.back % n;
        // The first press from the newest edit's own place goes one further.
        if self.r26.back == 0 && caret == Some(self.r26.edits[i]) && n > 1 {
            self.r26.back += 1;
            i = n - 1 - self.r26.back % n;
        }
        self.r26.back += 1;
        let p = self.r26.edits[i];
        let p = self.r26_clamp(p);
        self.r26_select(p, p)
    }

    fn r26_clamp(&self, p: Pos) -> Pos {
        let Some(s) = self.view.engine().session() else {
            return p;
        };
        let last = s.paragraph_count().saturating_sub(1);
        let para = p.para.min(last);
        let len = s.para_text(para).map_or(0, |t| t.len());
        let mut off = p.offset.min(len);
        let t = s.para_text(para).unwrap_or_default();
        while off > 0 && !t.is_char_boundary(off) {
            off -= 1;
        }
        Pos::new(para, off)
    }

    /// F2 / Shift+F2, then Enter: move (copy) the selection to the caret.
    fn r26_finish_move(&mut self) -> bool {
        let Some((a, b, copy)) = self.r26.pending.take() else {
            return false;
        };
        let Some((to, _)) = self.r26_sel() else {
            return false;
        };
        if to > a && to < b {
            return true;
        }
        self.r26_select(a, b);
        self.view.run_command(Command::MoveText { to, copy })
    }

    /// Shift+F8: the selection before the last F8 step, else one unit smaller (document →
    /// paragraph → sentence → word → the caret), as the reference's ShrinkSelection.
    fn r26_shrink(&mut self) -> bool {
        if let Some((a, b)) = self.r26.grown.pop() {
            self.r8.extend = self.r8.extend.map(|n| n.saturating_sub(1).max(1));
            return self.r26_select(a, b);
        }
        let Some(s) = self.view.engine().session() else {
            return false;
        };
        let sel = s.selection();
        let (a, b) = sel.ordered();
        if a == b {
            return false;
        }
        let focus = sel.focus;
        let at = if focus == b && b.offset == 0 && b.para > a.para {
            Pos::new(b.para - 1, 0)
        } else {
            focus
        };
        let para = (
            Pos::new(at.para, 0),
            Pos::new(at.para, s.para_text(at.para).map_or(0, |t| t.len())),
        );
        let sentence = s.sentence_at(at).ordered();
        let word = s.word_at(at).ordered();
        let next = if a.para != b.para {
            para
        } else if (a, b) != sentence && a <= sentence.0 && b >= sentence.1 && (a, b) != word {
            sentence
        } else if (a, b) != word && a <= word.0 && b >= word.1 {
            word
        } else {
            (a, a)
        };
        self.r26_select(next.0, next.1)
    }

    /// Ctrl+T / Ctrl+Shift+T: the left indent to the next (previous) default tab stop with the
    /// first line kept where it was (measured: 0 / 0 → 36 / −36 pt → 72 / −72 pt; a 36 pt first
    /// line → left 36, first 0).
    fn r26_hang(&mut self, more: bool) -> bool {
        let f = self.view.format();
        let (left, right, first) = (f.indent_left, f.indent_right, f.first_line);
        let at = left + first;
        let new_left = if more {
            (left / TAB_STEP + 1) * TAB_STEP
        } else if left % TAB_STEP != 0 {
            (left / TAB_STEP) * TAB_STEP
        } else {
            (left - TAB_STEP).max(0)
        };
        let first_line = (at - new_left).max(-new_left);
        let cmd = Command::FormatParagraph {
            format: ParaFormat::Indents {
                left: new_left,
                right,
                first_line,
            },
        };
        self.r8.last = Some(cmd.clone());
        self.view.run_command(cmd)
    }

    /// Alt+X at the caret (a selection of hex digits converts too).
    fn r26_toggle_code(&mut self) -> bool {
        let Some(s) = self.view.engine().session() else {
            return false;
        };
        let (a, b) = s.selection().ordered();
        if a.para != b.para {
            return false;
        }
        let text = s.para_text(b.para).unwrap_or_default();
        let Some((start, repl)) = toggle_code(&text, b.offset) else {
            return false;
        };
        if a != b && a.offset != start {
            return false;
        }
        self.r26_select(Pos::new(b.para, start), b);
        self.r26_insert(&repl)
    }

    /// Ctrl+F3: cut the selection onto the spike.
    fn r26_spike(&mut self) -> bool {
        if !self.view.has_selection() {
            return false;
        }
        let Some(clip) = self.view.exec(Command::Cut).and_then(|r| r.clip) else {
            return false;
        };
        self.r26.spike.push((clip.text, clip.html, clip.internal));
        true
    }

    /// Ctrl+Shift+F3: insert the spike's pieces, each in its own paragraph, and empty it.
    fn r26_insert_spike(&mut self) -> bool {
        let pieces = std::mem::take(&mut self.r26.spike);
        if pieces.is_empty() {
            return false;
        }
        for (text, html, internal) in pieces {
            let ends = text.ends_with('\n') || text.ends_with('\r');
            self.view.run_command(Command::Paste {
                internal: (!internal.is_empty()).then_some(internal),
                html: (!html.is_empty()).then_some(html),
                text: Some(text),
                mode: None,
            });
            if !ends {
                self.view.run_command(Command::SplitParagraph);
            }
        }
        true
    }

    /// F3: the AutoText entry named by the word before the caret replaces it.
    fn r26_autotext(&mut self) -> bool {
        let Some(s) = self.view.engine().session() else {
            return false;
        };
        let (a, b) = s.selection().ordered();
        let text = s.para_text(b.para).unwrap_or_default();
        let name: String = if a == b {
            let before = text.get(..b.offset).unwrap_or("");
            let word = before
                .rsplit(char::is_whitespace)
                .next()
                .unwrap_or("")
                .to_owned();
            word
        } else if a.para == b.para {
            text.get(a.offset..b.offset).unwrap_or("").to_owned()
        } else {
            String::new()
        };
        if name.is_empty() {
            return false;
        }
        let blocks = self
            .view
            .run_json(&json!({ "cmd": "buildingBlocks" }))
            .and_then(|v| v["blocks"]["list"].as_array().cloned())
            .unwrap_or_default();
        let lower = name.to_lowercase();
        let found = blocks
            .iter()
            .filter(|b| b["gallery"] == "autoTxt")
            .find(|b| {
                b["name"]
                    .as_str()
                    .is_some_and(|n| n.to_lowercase() == lower)
            })
            .or_else(|| {
                // The reference accepts an unambiguous beginning of a name too.
                let starts: Vec<_> = blocks
                    .iter()
                    .filter(|b| {
                        b["gallery"] == "autoTxt"
                            && b["name"]
                                .as_str()
                                .is_some_and(|n| n.to_lowercase().starts_with(&lower))
                    })
                    .collect();
                (starts.len() == 1).then(|| starts[0])
            });
        let Some(key) = found.and_then(|b| b["key"].as_str()).map(str::to_owned) else {
            return false;
        };
        let start = if a == b {
            Pos::new(b.para, b.offset - name.len())
        } else {
            a
        };
        self.r26_select(start, b);
        self.view.run_command(Command::DeleteBackward);
        self.view
            .run_json(&json!({ "cmd": "insertBuildingBlock", "key": key }))
            .is_some()
    }

    /// Alt+Shift+O / Ctrl+Shift+S dialogs.
    fn r26_open(&mut self, kind: crate::doc_forms::DocFormKind) -> bool {
        self.menu = None;
        let mut c = self.form_context();
        c.extra["r26"]["style"] = json!(self.view.format().style.clone());
        let f = crate::doc_forms::open(kind, &self.strings, &c);
        self.r3.form = Some(f);
        self.relayout_pending = true;
        true
    }

    /// Ids the round-26 dialogs run (`ui.action`).
    pub(super) fn r26_action(&mut self, id: &str) -> Option<bool> {
        if let Some(r) = self.r26_macro_action(id) {
            return Some(r);
        }
        if let Some(sid) = id.strip_prefix("r26.modifyStyle:") {
            return Some(self.action(&format!("styles.modify:{sid}")));
        }
        None
    }

    /// The round-26 keys; `None` lets the key through.
    #[allow(clippy::too_many_lines)] // one arm per key binding
    fn r26_key(&mut self, k: Key, m: Mods, text: &dyn TextMeasure) -> Option<bool> {
        use crate::doc_forms::DocFormKind as K;
        let outline = self.r3.outline.is_some();
        Some(match (mods(m), k) {
            // Zoom (measured: 100 → 110 → 100 → 90 %).
            (M::C, Key::Letter('+')) => self.r26_zoom(Some(0.1), text),
            (M::C, Key::Letter('-')) => self.r26_zoom(Some(-0.1), text),
            (M::C, Key::Letter('0')) => self.r26_zoom(None, text),
            // Fields: Ctrl+3 / Ctrl+4 lock and unlock, Ctrl+6 unlinks (as Ctrl+F11 /
            // Ctrl+Shift+F11 / Ctrl+Shift+F9).
            (M::C, Key::Letter('3') | Key::F(11)) => {
                self.view.run_command(Command::LockFields { lock: true })
            }
            (M::C, Key::Letter('4')) | (M::Cs, Key::F(11)) => {
                self.view.run_command(Command::LockFields { lock: false })
            }
            (M::C, Key::Letter('6')) | (M::Cs, Key::F(9)) => {
                self.view.run_command(Command::UnlinkFields)
            }
            (M::C, Key::Letter('t')) => self.r26_hang(true),
            (M::Cs, Key::Letter('t')) => self.r26_hang(false),
            (M::Cs, Key::Letter('-')) => self.r26_text(CharFormat::Subscript),
            // Unbound on the reference (format copy moved to Ctrl+Alt+C).
            (M::Cs, Key::Letter('c')) => false,
            (M::Cs, Key::Letter('v')) => self.r3_action("paste.text").unwrap_or(false),
            (M::Cs, Key::Letter('f' | 'p')) => self.action("format.fontSettings"),
            (M::Cs, Key::Letter('s')) => self.r26_open(K::ApplyStyles26),
            (M::Cs, Key::Letter('w')) => {
                let words = self.view.format().advanced.underline == "words";
                self.r26_text(CharFormat::Advanced {
                    patch: Box::new(bo_edit::charfx::CharAdvancedPatch {
                        underline: Some(if words { "none" } else { "words" }.into()),
                        ..Default::default()
                    }),
                })
            }
            // ECMA-376 Part 1, §17.3.2.26 rFonts: the Symbol face.
            (M::Cs, Key::Letter('q')) => self.r26_text(CharFormat::Font {
                name: "Symbol".into(),
            }),
            (M::Cs, Key::Letter('8')) => self.action("view.formattingMarks"),
            (M::Cs, Key::Letter('g')) => self.action("review.wordCount"),
            (M::Cs, Key::Letter('r')) => {
                self.layout_status(text);
                true
            }
            (M::Cs, Key::Letter('b')) => self.r26_text(CharFormat::Bold),
            (M::Cs, Key::Letter('i')) => self.r26_text(CharFormat::Italic),
            (M::Cs, Key::Letter('u')) => self.r26_text(CharFormat::Underline),
            (M::Cs, Key::Letter('z')) => self.r26_text(CharFormat::Clear),
            (M::Cs, Key::Letter('o')) => self.action("r24.search"),
            (M::Cs, Key::F(3)) => self.r26_insert_spike(),
            (M::Cs, Key::F(5)) => self.action("insert.bookmarkDialog"),
            (M::Cs | M::As, Key::F(6)) => {
                self.requests.push(Request::CycleWindow(false));
                false
            }
            (M::C | M::A, Key::F(6)) => {
                self.requests.push(Request::CycleWindow(true));
                false
            }
            // Copy / paste formatting (the reference's Format Painter keys).
            (M::Ca, Key::Letter('c')) => {
                self.painter = false;
                self.painter_lock = false;
                self.view.run_command(Command::PickFormat)
            }
            (M::Ca, Key::Letter('v')) => self.view.run_command(Command::ApplyFormat),
            // §17.3.3.29 softHyphen (measured: U+001F, the reference's optional hyphen).
            (M::Ca, Key::Letter('-')) => self.r26_insert("\u{ad}"),
            (M::Ca, Key::Letter('.')) => self.r26_insert("\u{2026}"),
            (M::Ca, Key::Letter('e')) => self.r26_insert("\u{20ac}"),
            (M::Cas, Key::Letter('1')) => self.r26_insert("\u{a1}"),
            (M::Cas, Key::Letter('/')) => self.r26_insert("\u{bf}"),
            (M::Ca, Key::Letter('h')) => self.action("format.highlight"),
            (M::Ca, Key::Letter('l')) => self.view.run_command(Command::InsertField {
                instr: "LISTNUM".into(),
            }),
            (M::Ca, Key::Letter('p')) => {
                if outline {
                    self.action("outline.close");
                }
                self.action("view.printLayout")
            }
            (M::Ca, Key::Letter('o')) => {
                if outline {
                    true
                } else {
                    self.action("view.outline")
                }
            }
            (M::Ca, Key::Letter('n')) => {
                if outline {
                    self.action("outline.close");
                }
                self.action("view.draft")
            }
            (M::Ca, Key::Letter('i')) | (M::C, Key::F(2)) => self.open_file_screen("print"),
            (M::Ca, Key::Letter('s')) => {
                if self.r5.split.is_some() {
                    true
                } else {
                    self.action("view.split")
                }
            }
            (M::As, Key::Letter('c')) => {
                if self.r5.split.is_some() {
                    self.action("view.split")
                } else {
                    false
                }
            }
            (M::Ca, Key::Letter('z')) | (M::S, Key::F(5)) => self.r26_go_back(),
            (M::Ca, Key::Letter('y')) | (M::S, Key::F(4)) => {
                let q = self.find.as_ref().map(|f| f.0.clone());
                match q {
                    Some(q) => {
                        self.find_next(&q);
                        true
                    }
                    None => false,
                }
            }
            (M::Ca, Key::Letter(' ')) => self.action("review.readAloud"),
            (M::Ca, Key::F(2)) => {
                self.requests.push(Request::Open);
                true
            }
            (M::Cas, Key::Letter('v')) | (M::N, Key::F(3)) => self.r26_autotext(),
            (M::Cas, Key::PageUp | Key::PageDown) => self.view.handle(Input::Key(
                k,
                Mods {
                    ctrl: true,
                    alt: true,
                    shift: true,
                },
            )),
            // Alt keys.
            (M::A, Key::Letter('+')) => self.action("insert.equation.new"),
            (M::A, Key::Letter('x')) => self.r26_toggle_code(),
            (M::A, Key::Backspace) => self.action("edit.undo"),
            (M::As, Key::Backspace) => self.action("edit.redo"),
            (M::A, Key::Enter) => match self.r8.last.clone() {
                Some(cmd) => self.view.run_command(cmd),
                None => false,
            },
            (M::A, Key::Up | Key::Down) => self.view.handle(Input::Key(
                if k == Key::Up {
                    Key::PageUp
                } else {
                    Key::PageDown
                },
                Mods {
                    ctrl: true,
                    ..Mods::default()
                },
            )),
            (M::A, Key::F(1)) | (M::N, Key::F(11)) => {
                self.view.run_command(Command::NextField { forward: true })
            }
            (M::As, Key::F(1)) | (M::S, Key::F(11)) => {
                self.view.run_command(Command::NextField { forward: false })
            }
            (M::A, Key::F(3)) => self.action("r24.saveAutoText"),
            (M::A, Key::F(8)) => self.action("view.macros.view"),
            (M::A, Key::F(11)) => self.action("r17.macroSource"),
            (M::A, Key::F(9)) => {
                self.r26.codes = !self.r26.codes;
                let on = self.r26.codes;
                self.view.run_command(Command::ShowFieldCodes { on })
            }
            (M::C | M::A, Key::F(5)) => {
                if self.title.maximized() {
                    self.requests.push(Request::ToggleMaximize);
                }
                false
            }
            (M::C, Key::F(10)) => {
                self.requests.push(Request::ToggleMaximize);
                false
            }
            (M::As, Key::F(2)) => {
                self.requests.push(Request::Save);
                true
            }
            (M::As, Key::F(9)) => match self.view.format().link.clone() {
                Some(url) if url.starts_with("http") || url.starts_with("mailto:") => {
                    self.requests.push(Request::OpenUrl(url));
                    true
                }
                _ => false,
            },
            (M::As, Key::Home | Key::End | Key::PageUp | Key::PageDown) => {
                self.view.handle(Input::Key(
                    k,
                    Mods {
                        alt: true,
                        shift: true,
                        ctrl: false,
                    },
                ))
            }
            // Alt+Shift letters: TOC entry, mail merge, header link, fields, outline.
            (M::As, Key::Letter('o')) => self.r26_open(K::MarkToc26),
            (M::As, Key::Letter('k')) => self.action("mailings.checkErrors"),
            (M::As, Key::Letter('n')) => self.action("mailings.finish.edit"),
            (M::As, Key::Letter('m')) => self.action("mailings.finish.print"),
            (M::As, Key::Letter('e')) => self.action("mailings.editRecipients"),
            (M::As, Key::Letter('f')) => self.action("mailings.insertField"),
            (M::As, Key::Letter('r')) => self.action("hf.linkToPrevious"),
            (M::As, Key::Letter('u')) | (M::N, Key::F(9)) => {
                self.r3_run(vec![json!({ "cmd": "updateFields", "selection": true })])
            }
            (M::As, Key::Letter('a')) if outline => self.action("outline.level.all"),
            (M::As, Key::Letter('l')) if outline => self.action("outline.firstLine"),
            (M::As, Key::Letter(d @ '1'..='9')) if outline => {
                self.action(&format!("outline.level.{d}"))
            }
            // ToggleHeading: expand the heading, or collapse it when it is open.
            (M::As, Key::Letter('+')) if outline => {
                self.action("outline.expand") || self.action("outline.collapse")
            }
            (M::As, Key::Letter('-')) if outline => self.action("outline.collapse"),
            // Elsewhere a nonbreaking hyphen (measured: U+001E, §17.3.3.18 noBreakHyphen).
            (M::As, Key::Letter('-')) => self.r26_insert("\u{2011}"),
            // Function keys.
            (M::N | M::S, Key::F(2)) => {
                let Some((a, b)) = self.r26_sel().filter(|(a, b)| a != b) else {
                    return Some(false);
                };
                self.r26.pending = Some((a, b, m.shift));
                true
            }
            (M::N, Key::F(8)) => {
                if let Some(s) = self.r26_sel() {
                    self.r26.grown.push(s);
                }
                return None;
            }
            (M::S, Key::F(8)) => self.r26_shrink(),
            (M::S, Key::F(9)) => self.view.run_command(Command::ToggleFieldCodes),
            (M::C, Key::F(3)) => self.r26_spike(),
            (M::C, Key::F(9)) => {
                if self.view.has_selection() {
                    self.view.run_command(Command::InsertFieldFromSelection)
                } else {
                    self.view.run_command(Command::InsertEmptyField)
                }
            }
            (M::S, Key::Delete) => self.action("edit.cut"),
            _ => return None,
        })
    }

    /// The status bar's prompt while F2 / Shift+F2 waits for the target.
    pub(super) fn r26_paint(&self, p: &mut dyn Painter) {
        self.r26_paint_recorder(p);
        let Some((_, _, copy)) = self.r26.pending else {
            return;
        };
        let msg = if copy {
            self.r26_tr("copyWhere", "Copy to where?")
        } else {
            self.r26_tr("moveWhere", "Move to where?")
        };
        let sh = self.status_h();
        let y = self.size.1 - sh;
        let w = self.status_x[1].max((200.0 * self.scale).round());
        p.fill_rect(0.0, y + 1.0, w, sh - 1.0, self.theme.ribbon);
        let style = TextStyle {
            size: (12.0 * self.scale).round(),
            bold: false,
        };
        let ty = y + (sh - style.size * 1.33) / 2.0;
        p.text(
            &msg,
            (12.0 * self.scale).round(),
            ty,
            style,
            self.theme.text,
        );
    }
}

impl DocWindow {
    /// The macros the host kept (`bluedoc-macros.json`, written on [`Request::SaveMacros`]).
    pub fn load_macros(&mut self, text: &str) {
        if let Ok(list) = serde_json::from_str::<Vec<Macro>>(text) {
            self.r26.macros = list;
        }
    }

    /// `extra["r26"]` of the dialogs: the recorded macros and the next free macro name.
    pub(super) fn r26_form_extra(&self) -> serde_json::Value {
        let next = (1..10_000)
            .map(|n| format!("Macro{n}"))
            .find(|n| {
                !self
                    .r26
                    .macros
                    .iter()
                    .any(|m| m.name.eq_ignore_ascii_case(n))
            })
            .unwrap_or_else(|| "Macro1".into());
        json!({
            "macros": self.r26.macros.iter()
                .map(|m| json!({ "name": m.name, "description": m.description }))
                .collect::<Vec<_>>(),
            "next": next,
        })
    }

    fn r26_save_macros(&mut self) {
        if let Ok(text) = serde_json::to_string_pretty(&self.r26.macros) {
            self.requests.push(Request::SaveMacros(text));
        }
    }

    /// View › Macros ▾ with the recorder's state: Record Macro… / Stop Recording, Pause
    /// Recording / Resume Recorder (dimmed while not recording), as the reference.
    fn r26_macros_menu(&mut self) -> bool {
        use crate::popup::{Choice, Menu, MenuItem};
        let anchor = self
            .ribbon
            .rect_of(crate::ribbon::RibbonHit::Command("view.macros"))
            .unwrap_or([self.size.0 / 2.0, 120.0, 40.0, 30.0]);
        let rec = self.view.recording();
        let row = |label: String, id: &str, dim: bool| MenuItem {
            label,
            choice: Choice::Command(id.to_owned()),
            checked: false,
            dim,
        };
        let items = vec![
            row(
                self.t("docR4.m.view_macros_view", "View Macros"),
                "view.macros.view",
                false,
            ),
            row(
                if rec.is_some() {
                    self.r26_tr("stopRecording", "Stop Recording")
                } else {
                    self.t("docR4.m.view_macros_record", "Record Macro...")
                },
                "view.macros.record",
                false,
            ),
            row(
                if rec == Some(true) {
                    self.r26_tr("resumeRecorder", "Resume Recorder")
                } else {
                    self.t("docR4.m.view_macros_pause", "Pause Recording")
                },
                "view.macros.pause",
                rec.is_none(),
            ),
        ];
        let at = [anchor[0], anchor[1] + anchor[3], anchor[2], 0.0];
        self.menu = Some(Menu::open(items, at, self.size, self.scale));
        true
    }

    fn r26_macro_action(&mut self, id: &str) -> Option<bool> {
        Some(match id {
            "view.macros" => self.r26_macros_menu(),
            // The round-26 dialogs by id (scripts; the keys are Alt+Shift+O and Ctrl+Shift+S).
            "r26.markToc" => self.r26_open(crate::doc_forms::DocFormKind::MarkToc26),
            "r26.applyStyles" => self.r26_open(crate::doc_forms::DocFormKind::ApplyStyles26),
            _ if id.starts_with("r26.bullet:") || id.starts_with("r26.numfmt:") => {
                self.r26_define_list(id)
            }
            // Review › Language › Language Preferences…: File › Options › Language.
            "review.language.prefs" => {
                self.menu = None;
                self.action("options:4")
            }
            // Insert Citation › Add New Placeholder…: the next free PlaceholderN tag.
            "references.citation.placeholder" => {
                self.menu = None;
                let tags: Vec<String> = self
                    .view
                    .run_json(&json!({ "cmd": "citeState" }))
                    .and_then(|v| v["cite"]["sources"].as_array().cloned())
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|s| s["tag"].as_str().map(str::to_lowercase))
                    .collect();
                let next = (1..10_000)
                    .map(|n| format!("Placeholder{n}"))
                    .find(|t| !tags.contains(&t.to_lowercase()))
                    .unwrap_or_else(|| "Placeholder1".into());
                self.menu = None;
                let mut c = self.form_context();
                c.extra["r26"]["placeholder"] = json!(next);
                let f = crate::doc_forms::open(
                    crate::doc_forms::DocFormKind::Placeholder26,
                    &self.strings,
                    &c,
                );
                self.r3.form = Some(f);
                self.relayout_pending = true;
                true
            }
            "view.macros.record" => {
                self.menu = None;
                match self.view.stop_recording() {
                    Some(commands) => {
                        let (name, description) = self.r26.recording.take().unwrap_or_default();
                        self.r26
                            .macros
                            .retain(|m| !m.name.eq_ignore_ascii_case(&name));
                        self.r26.macros.push(Macro {
                            name,
                            description,
                            commands,
                        });
                        self.r26_save_macros();
                        true
                    }
                    None => self.r26_open(crate::doc_forms::DocFormKind::RecordMacro26),
                }
            }
            "view.macros.pause" => {
                self.menu = None;
                match self.view.recording() {
                    Some(paused) => {
                        self.view.pause_recording(!paused);
                        true
                    }
                    None => false,
                }
            }
            _ => {
                if let Some(spec) = id.strip_prefix("r26.startRecording:") {
                    let v: serde_json::Value = serde_json::from_str(spec).unwrap_or_default();
                    let name = v["name"].as_str().unwrap_or("Macro1").to_owned();
                    let desc = v["description"].as_str().unwrap_or("").to_owned();
                    self.r26.recording = Some((name, desc));
                    self.view.start_recording();
                    return Some(true);
                }
                if let Some(name) = id.strip_prefix("r26.runMacro:") {
                    return Some(self.r26_run_macro(name));
                }
                if let Some(name) = id.strip_prefix("r26.deleteMacro:") {
                    let before = self.r26.macros.len();
                    self.r26.macros.retain(|m| m.name != name);
                    if self.r26.macros.len() != before {
                        self.r26_save_macros();
                    }
                    return Some(self.r3_open_form(crate::doc_forms::DocFormKind::Macros));
                }
                return None;
            }
        })
    }

    /// Define New Bullet / Number Format OK: a new list with the first level's label
    /// aligned as chosen (§17.9.7 lvlJc), the other levels as the round-23 lists.
    fn r26_define_list(&mut self, id: &str) -> bool {
        self.menu = None;
        self.r22.gallery = None;
        let (align, format, text) = if let Some(v) = id.strip_prefix("r26.bullet:") {
            let (a, ch) = v.split_once('|').unwrap_or(("left", v));
            (a.to_owned(), "bullet".to_owned(), ch.to_owned())
        } else {
            let v = id.strip_prefix("r26.numfmt:").unwrap_or("");
            let mut p = v.splitn(3, '|');
            let a = p.next().unwrap_or("left").to_owned();
            let f = p.next().unwrap_or("decimal").to_owned();
            let t = p.next().unwrap_or("%1.").to_owned();
            (a, f, t)
        };
        let levels: Vec<serde_json::Value> = (0..9)
            .map(|i| {
                if i == 0 {
                    json!({ "format": format, "text": text, "indent": 720, "hanging": 360,
                        "align": align })
                } else if format == "bullet" {
                    let b = ["\u{25CB}", "\u{25A0}", "\u{25CF}"][(i - 1) % 3];
                    json!({ "format": "bullet", "text": b,
                        "indent": 720 * (i + 1), "hanging": 360 })
                } else {
                    let f = ["lowerLetter", "lowerRoman", "decimal"][(i - 1) % 3];
                    json!({ "format": f, "text": format!("%{}.", i + 1),
                        "indent": 720 * (i + 1), "hanging": 360 })
                }
            })
            .collect();
        self.r3_run(vec![
            json!({ "cmd": "defineList", "levels": levels, "apply": true }),
        ])
    }

    /// Run a recorded macro: its events again, in order (not recorded themselves): typed
    /// text and keys go to the document, command ids to the window, JSON to the engine.
    pub(super) fn r26_run_macro(&mut self, name: &str) -> bool {
        let Some(m) = self.r26.macros.iter().find(|m| m.name == name).cloned() else {
            return false;
        };
        self.menu = None;
        self.r3.form = None;
        // Running a macro while recording another: its events are not recorded again.
        let recording = self.view.recording() == Some(false);
        if recording {
            self.view.pause_recording(true);
        }
        let mut ran = false;
        for e in &m.commands {
            if let Some(t) = e["text"].as_str() {
                ran |= self.r8_doc_input(Input::Text(t.to_owned()));
            } else if let Some((k, m)) = e["key"].as_str().and_then(key_of) {
                ran |= self.r8_doc_input(Input::Key(k, m));
            } else if let Some(id) = e["action"].as_str() {
                ran |= self.action(id);
                // Menus and dialogs the command opened: their choices are recorded after it.
                self.menu = None;
            } else if e.get("cmd").is_some() {
                ran |= self.view.run_json(e).is_some();
                self.r3.form = None;
            }
        }
        self.menu = None;
        self.r3.form = None;
        if recording {
            self.view.pause_recording(false);
        }
        self.styles.clear();
        self.relayout_pending = true;
        ran
    }

    /// No menu, dialog or File screen takes the input: it goes to the document.
    fn r26_doc_input(&self) -> bool {
        self.menu.is_none()
            && self.dialog.is_none()
            && self.r3.form.is_none()
            && self.find_dialog.is_none()
            && self.borders_dialog.is_none()
            && self.backstage.is_none()
            && self.read_mode.is_none()
    }

    /// Typed text or a key for a macro being recorded (`true`: inside a recorded event).
    pub(super) fn r26_rec_begin_input(&mut self, input: &Input) -> bool {
        if self.view.recording().is_none() || !self.r26_doc_input() {
            return false;
        }
        let event = match input {
            Input::Text(t) => json!({ "text": t }),
            Input::Key(k, m) => match spec_of(*k, *m) {
                Some(s) => json!({ "key": s }),
                None => return false,
            },
            _ => return false,
        };
        self.view.begin_recorded(event)
    }

    /// A command id for a macro being recorded (not the recorder's own).
    pub(super) fn r26_rec_begin_action(&mut self, id: &str) -> bool {
        if self.view.recording().is_none()
            || id.starts_with("view.macros")
            || id.starts_with("r26.")
            || id.starts_with("file")
        {
            return false;
        }
        self.view.begin_recorded(json!({ "action": id }))
    }
    /// The status bar's macro recording button: a square while recording (the reference's
    /// Stop Recording), in place of the dot.
    pub(super) fn r26_paint_recorder(&self, p: &mut dyn Painter) {
        if self.view.recording().is_none() {
            return;
        }
        let sh = self.status_h();
        let y = self.size.1 - sh;
        let s = (9.0 * self.scale).round();
        let x = self.status_x[1] - (40.0 * self.scale).round();
        let bg = self.theme.ribbon;
        p.fill_rect(x - s, y + 1.0, 3.0 * s, sh - 1.0, bg);
        p.fill_rect(x, y + ((sh - s) / 2.0).round(), s, s, self.theme.text);
    }
}
/// The auto-hide bar measured on the reference at 125 %: 30 px of #E6E6E6, a #C6C6C6 line
/// under it; Close 40 px at the right, Ribbon Display Options 40 px left of it, the `…` of
/// Show the Ribbon (three 4 px #7E7E7E dots 9 px apart) left of that.
const BAR_BG: bo_render::Rgba = bo_render::Rgba(0xe6, 0xe6, 0xe6, 255);
const BAR_LINE: bo_render::Rgba = bo_render::Rgba(0xc6, 0xc6, 0xc6, 255);
const BAR_DOTS: bo_render::Rgba = bo_render::Rgba(0x7e, 0x7e, 0x7e, 255);

impl DocWindow {
    /// The ribbon auto-hides (the thin bar replaces the title bar).
    pub(super) fn r26_bar(&self) -> bool {
        self.r24.auto_hide && self.read_mode.is_none() && !self.r4.focus && self.backstage.is_none()
    }

    /// The bar shows (the ribbon is not floating in).
    pub(super) fn r26_bar_hidden(&self) -> bool {
        self.r26_bar() && !self.r24.auto_shown
    }

    /// Lay the window out again when the bar shows or the ribbon floats in.
    pub(super) fn r26_sync_bar(&mut self) {
        let now = self.r26_bar_hidden();
        if now != self.r26.bar_was {
            self.r26.bar_was = now;
            self.relayout_pending = true;
        }
    }

    /// Height of the bar with its line (31 px at 125 %).
    pub(super) fn r26_bar_h(&self) -> f32 {
        (24.0 * self.scale).round() + 1.0
    }

    /// Button `i` of the bar from the right (0 Close, 1 Ribbon Display Options, 2 `…`).
    pub(super) fn r26_bar_button(&self, i: usize) -> Option<[f32; 4]> {
        if !self.r26_bar_hidden() {
            return None;
        }
        let w = (32.0 * self.scale).round();
        let right = self.size.0 - (i as f32 + 1.0) * w - if i == 2 { 1.0 } else { 0.0 };
        Some([right, 0.0, w, self.r26_bar_h() - 1.0])
    }

    /// Where the `…` dots are drawn.
    pub(super) fn r26_dots_rect(&self) -> Option<[f32; 4]> {
        self.r26_bar_button(2)
    }

    /// Dot size, spacing and ink (the bar's measured ones, else the title bar's).
    pub(super) fn r26_dots(&self) -> (f32, f32, bo_render::Rgba) {
        if self.r26_bar_hidden() {
            let d = (3.2 * self.scale).round();
            (d, (7.2 * self.scale).round(), BAR_DOTS)
        } else {
            let d = (3.0 * self.scale).max(2.0);
            (d, 2.0 * d, self.theme.text)
        }
    }

    /// A press on the bar left of its buttons shows the ribbon; `None` off the bar.
    pub(super) fn r26_bar_reveal(&self, x: f32, y: f32) -> Option<bool> {
        let display = self.r26_bar_button(1)?;
        Some(y < self.r26_bar_h() && x < display[0])
    }

    /// The bar (under the buttons r24 draws on it) and its Close button.
    pub(super) fn r26_paint_bar(&self, p: &mut dyn Painter) {
        if !self.r26_bar_hidden() {
            return;
        }
        let h = self.r26_bar_h();
        p.fill_rect(0.0, 0.0, self.size.0, h - 1.0, BAR_BG);
        p.fill_rect(0.0, h - 1.0, self.size.0, 1.0, BAR_LINE);
        if let Some([x, y, w, bh]) = self.r26_bar_button(0) {
            // Close: an X of 14 px at 125 % (measured) in the window buttons' ink.
            let (cx, cy) = ((x + w / 2.0).round(), (y + bh / 2.0).round());
            let a = (5.6 * self.scale).round();
            let ink = bo_render::Rgba(0x1a, 0x1a, 0x1a, 255);
            let stroke = Some((ink, (self.scale).round().max(1.0)));
            p.path(
                &[
                    bo_render::PathSeg::M(cx - a, cy - a),
                    bo_render::PathSeg::L(cx + a, cy + a),
                    bo_render::PathSeg::M(cx + a, cy - a),
                    bo_render::PathSeg::L(cx - a, cy + a),
                ],
                None,
                stroke,
            );
        }
    }

    /// The title bar over the document while the auto-hidden ribbon floats in.
    pub(super) fn r26_paint_peek_title(&self, p: &mut dyn Painter) {
        if !(self.r26_bar() && self.r24.auto_shown) {
            return;
        }
        self.title.paint(
            p,
            &self.theme,
            &self.icons,
            &self.strings,
            &self.name,
            self.view.modified(),
            self.view.format(),
        );
    }

    /// Close on the bar (the window has no caption buttons while it fills the screen).
    pub(super) fn r26_bar_press(&mut self, input: &Input) -> Option<bool> {
        let Input::Press { x, y, .. } = *input else {
            return None;
        };
        let [bx, by, bw, bh] = self.r26_bar_button(0)?;
        if x >= bx && x < bx + bw && y >= by && y < by + bh {
            self.requests.push(Request::Close);
            return Some(true);
        }
        None
    }
}

/// A key as text ("Ctrl+Shift+F3") for a recorded macro.
pub(crate) fn spec_of(k: Key, m: Mods) -> Option<String> {
    let key = match k {
        Key::Left => "Left".to_owned(),
        Key::Right => "Right".to_owned(),
        Key::Up => "Up".to_owned(),
        Key::Down => "Down".to_owned(),
        Key::Home => "Home".to_owned(),
        Key::End => "End".to_owned(),
        Key::PageUp => "PageUp".to_owned(),
        Key::PageDown => "PageDown".to_owned(),
        Key::Backspace => "Backspace".to_owned(),
        Key::Delete => "Delete".to_owned(),
        Key::Enter => "Enter".to_owned(),
        Key::Tab => "Tab".to_owned(),
        Key::Escape => return None,
        Key::Letter(' ') => "Space".to_owned(),
        Key::Letter(c) => c.to_string(),
        Key::F(n) => format!("F{n}"),
        // Round 27: Insert and the keypad.
        Key::Insert => "Insert".to_owned(),
        Key::NumPlus => "NumPlus".to_owned(),
        Key::NumMinus => "NumMinus".to_owned(),
        Key::NumStar => "NumStar".to_owned(),
        Key::Num5 => "Num5".to_owned(),
    };
    let mut s = String::new();
    for (on, name) in [(m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            s.push_str(name);
        }
    }
    s.push_str(&key);
    Some(s)
}

/// The key of [`spec_of`]'s text.
pub(crate) fn key_of(spec: &str) -> Option<(Key, Mods)> {
    let mut m = Mods::default();
    let mut rest = spec;
    loop {
        if let Some(r) = rest.strip_prefix("Ctrl+") {
            m.ctrl = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Alt+") {
            m.alt = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("Shift+") {
            m.shift = true;
            rest = r;
        } else {
            break;
        }
    }
    let k = match rest {
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Enter" => Key::Enter,
        "Tab" => Key::Tab,
        "Space" => Key::Letter(' '),
        "Insert" => Key::Insert,
        "NumPlus" => Key::NumPlus,
        "NumMinus" => Key::NumMinus,
        "NumStar" => Key::NumStar,
        "Num5" => Key::Num5,
        f if f.len() > 1 && f.starts_with('F') => Key::F(f[1..].parse().ok()?),
        c => {
            let mut it = c.chars();
            let ch = it.next()?;
            if it.next().is_some() {
                return None;
            }
            Key::Letter(ch)
        }
    };
    Some((k, m))
}
