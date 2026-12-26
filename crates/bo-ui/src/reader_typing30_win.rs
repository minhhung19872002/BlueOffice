//! Typing in a form field on the page (round 30, a child of `reader_fill11_win`): the text
//! stands in the field's own font and place, so it does not move when the field is left; lines
//! wrap while typing; the mouse, Shift with the keys and Ctrl select; Ctrl+A, C, X and V work.
use super::{ReaderWindow, INK};
use crate::input::Mods;
use crate::popup::{Choice, Menu, MenuItem, MenuLook};
use crate::reader_window::popups10::{word_at, word_left, word_right};
use crate::reader_window::ReaderRequest;
use crate::{Input, Key, Painter};
use bo_pdfread::{FormField, Typed, TypingRule};
use bo_render::{PathSeg, Rgba};

const SELECTED: Rgba = Rgba(0, 51, 113, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);

/// What became of an input while a field may be typed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Typing30 {
    /// No field is typed in.
    Idle,
    /// The field leaves it to the window.
    Window,
    Used,
}

/// A text field being typed in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FieldEdit {
    pub(crate) f: FormField,
    pub(crate) text: String,
    /// The text the field had when it was entered.
    start: String,
    /// What the field's format lets be typed.
    rule: TypingRule,
    /// Caret as a character index, and where the selection started.
    pub(crate) caret: usize,
    pub(crate) anchor: usize,
    /// The mouse is selecting.
    pub(crate) selecting: bool,
    /// Paste was asked for: the clipboard's text goes into the field.
    pub(crate) pasting: bool,
    /// Where Up and Down keep to, in points.
    pub(crate) goal: Option<f32>,
}

fn byte(t: &str, c: usize) -> usize {
    t.char_indices().nth(c).map_or(t.len(), |(b, _)| b)
}

fn chars(t: &str, b: usize) -> usize {
    t[..b].chars().count()
}

impl FieldEdit {
    /// `f` entered: with Tab its whole value is selected.
    /// `value` is its value as it is typed over, `rule` what its format takes.
    pub(crate) fn new(f: FormField, value: &str, rule: TypingRule, by_tab: bool) -> Self {
        let text = value.replace("\r\n", "\n").replace('\r', "\n");
        let caret = text.chars().count();
        Self {
            f,
            start: text.clone(),
            rule,
            text,
            caret,
            anchor: if by_tab { 0 } else { caret },
            selecting: false,
            pasting: false,
            goal: None,
        }
    }

    /// The selected characters, in text order.
    pub(crate) fn marked(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    /// All the text is selected.
    #[cfg(test)]
    pub(crate) fn all(&self) -> bool {
        !self.text.is_empty() && self.marked() == (0, self.text.chars().count())
    }

    /// Typing changed the value.
    pub(crate) fn changed(&self) -> bool {
        self.text != self.start
    }

    fn go(&mut self, to: usize, extend: bool) {
        self.caret = to;
        if !extend {
            self.anchor = to;
        }
        self.goal = None;
    }

    /// Written into the document as it stands; typing goes on.
    pub(crate) fn kept(mut self, f: FormField) -> Self {
        self.start.clone_from(&self.text);
        Self { f, ..self }
    }

    /// Put `s` in the place of the selection; the field takes `limit` characters at most, and
    /// only what its format allows. Letters with loose marks are joined (`e` + ◌̂ + ◌́ → `ế`), so
    /// each counts and is taken away as one.
    fn put(&mut self, s: &str, limit: Option<usize>) {
        use unicode_normalization::UnicodeNormalization;
        let s: String = s.replace("\r\n", "\n").replace('\r', "\n").nfc().collect();
        let (a, b) = self.marked();
        let keep = self.text.chars().count() - (b - a);
        let room = limit.map_or(usize::MAX, |l| l.saturating_sub(keep));
        let clean: String = s
            .chars()
            .filter(|c| self.f.multiline || *c != '\n')
            .take(room)
            .collect();
        let (from, to) = (byte(&self.text, a), byte(&self.text, b));
        let mut text = self.text.clone();
        text.replace_range(from..to, &clean);
        if !clean.is_empty() && !self.rule.takes(&text) {
            return;
        }
        self.text = text;
        self.go(a + clean.chars().count(), false);
    }

    /// `k` moves the caret or takes text away; `false` when it does neither.
    fn key(&mut self, k: Key, mods: Mods, lines: &Typed) -> bool {
        let (a, b) = self.marked();
        let n = self.text.chars().count();
        let at = byte(&self.text, self.caret);
        let word = |f: fn(&str, usize) -> usize| chars(&self.text, f(&self.text, at));
        // An arrow without Shift leaves a selection at that end.
        let leaves = a < b && !mods.shift;
        let (left, right) = (
            if mods.ctrl {
                word(word_left)
            } else {
                self.caret.saturating_sub(1)
            },
            if mods.ctrl {
                word(word_right)
            } else {
                (self.caret + 1).min(n)
            },
        );
        let row = row_of(lines, self.caret);
        let ends = |i: usize| {
            lines
                .lines
                .get(i)
                .map_or((0, n), |l| (l.start, l.start + shown_len(lines, i)))
        };
        let to = match k {
            Key::Left if leaves => a,
            Key::Right if leaves => b,
            Key::Left => left,
            Key::Right => right,
            Key::Home if mods.ctrl => 0,
            Key::End if mods.ctrl => n,
            Key::Home => ends(row).0,
            Key::End => ends(row).1,
            Key::Up | Key::Down if self.f.multiline => {
                let x = self.goal.unwrap_or_else(|| place(lines, self.caret).0);
                let to = match (k, row) {
                    (Key::Up, 0) => 0,
                    (Key::Up, _) => nearest(lines, row - 1, x),
                    _ if row + 1 >= lines.lines.len() => n,
                    _ => nearest(lines, row + 1, x),
                };
                self.go(to, mods.shift);
                self.goal = Some(x);
                return true;
            }
            Key::Backspace | Key::Delete => {
                if a == b {
                    self.anchor = if k == Key::Backspace { left } else { right };
                }
                self.put("", None);
                return true;
            }
            _ => return false,
        };
        self.go(to, mods.shift);
        true
    }
}

/// The line the caret at `at` stands in.
fn row_of(t: &Typed, at: usize) -> usize {
    t.lines.iter().rposition(|l| l.start <= at).unwrap_or(0)
}

/// Characters of line `i` the caret can stand after: a wrapped line's last space is not one.
fn shown_len(t: &Typed, i: usize) -> usize {
    let Some(l) = t.lines.get(i) else { return 0 };
    let n = l.text.chars().count();
    let wrapped = t.lines.get(i + 1).is_some_and(|m| m.start == l.start + n);
    n - usize::from(wrapped && n > 0)
}

/// Place of the caret at `at`: x and baseline in points from the field's top left corner.
fn place(t: &Typed, at: usize) -> (f32, f32) {
    let Some(l) = t.lines.get(row_of(t, at)) else {
        return (0.0, 0.0);
    };
    let i = (at - l.start.min(at)).min(l.stops.len().max(1) - 1);
    (l.stops.get(i).copied().unwrap_or_default(), l.base)
}

/// Caret position in line `row` nearest to `x`.
fn nearest(t: &Typed, row: usize, x: f32) -> usize {
    let Some(l) = t.lines.get(row) else { return 0 };
    let near = l.stops.iter().take(shown_len(t, row) + 1).enumerate();
    let best = near.min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()));
    l.start + best.map_or(0, |b| b.0)
}

impl ReaderWindow {
    /// The text being typed as laid out, the field in the window and how far it is scrolled
    /// (points right and down) to keep the caret in it.
    fn laid30(&self, e: &FieldEdit) -> Option<(Typed, [f32; 4], (f32, f32))> {
        let v = self.view()?;
        let t = v.doc().field_typing(&e.f, &e.text)?;
        let r = v.doc_rect_to_window(e.f.page, e.f.rect)?;
        let (w, h) = (r[2] / v.px_per_pt(), r[3] / v.px_per_pt());
        let (x, base) = place(&t, e.caret);
        let across = if t.comb || e.f.multiline {
            0.0
        } else {
            (x + t.inset + 1.0 - w).max(0.0)
        };
        let down = if e.f.multiline {
            (base + t.size * 0.25 + t.inset - h).max(0.0)
        } else {
            0.0
        };
        Some((t, r, (across, down)))
    }

    /// The character boundary at a window point.
    fn at30(&self, x: f32, y: f32) -> Option<usize> {
        let e = self.eleven.edit.as_ref()?;
        let (t, r, (dx, dy)) = self.laid30(e)?;
        let s = self.view()?.px_per_pt();
        let (x, y) = ((x - r[0]) / s + dx, (y - r[1]) / s + dy);
        let top = t.lines.first()?.base - t.size * 0.905;
        let row = ((y - top) / t.leading).max(0.0) as usize;
        Some(nearest(&t, row.min(t.lines.len() - 1), x))
    }

    /// A press in the field being typed in.
    pub(super) fn press_field30(&mut self, x: f32, y: f32, count: u8, shift: bool) {
        let Some(at) = self.at30(x, y) else { return };
        let Some(e) = self.eleven.edit.as_mut() else {
            return;
        };
        match count {
            0 | 1 => {
                e.go(at, shift);
                e.selecting = true;
            }
            2 => {
                let (a, b) = word_at(&e.text, byte(&e.text, at));
                let (a, b) = (chars(&e.text, a), chars(&e.text, b));
                e.go(b, false);
                e.anchor = a;
            }
            _ => {
                e.go(e.text.chars().count(), false);
                e.anchor = 0;
            }
        }
    }

    /// Input of the field being typed in.
    pub(super) fn typing30(&mut self, input: &Input) -> Typing30 {
        let at = match *input {
            Input::Drag { x, y } => self.at30(x, y),
            _ => None,
        };
        let laid = self.eleven.edit.as_ref().and_then(|e| self.laid30(e));
        let limit = self
            .eleven
            .edit
            .as_ref()
            .and_then(|e| self.view()?.doc().field_limit(&e.f));
        let Some(e) = self.eleven.edit.as_mut() else {
            return Typing30::Idle;
        };
        let used = match *input {
            Input::Drag { .. } if e.selecting => {
                e.go(at.unwrap_or(e.caret), true);
                true
            }
            Input::Release { .. } if e.selecting => {
                e.selecting = false;
                true
            }
            Input::Text(ref s) => {
                e.put(s, limit);
                true
            }
            Input::Key(Key::Letter(c), mods) if mods.ctrl && !mods.alt => {
                self.letter30(c).is_some()
            }
            Input::Key(Key::Letter(_), mods) if mods.ctrl => false,
            Input::Key(Key::Enter, mods) => {
                if e.f.multiline && !mods.ctrl {
                    e.put("\n", limit);
                } else {
                    let was = self.eleven.edit.clone();
                    if self.commit_field11() {
                        if let Some(f) = self.eleven.focus.clone() {
                            self.refocus11(&f);
                        }
                    } else {
                        // Not taken: it can be put right where it stands.
                        self.eleven.edit = was;
                    }
                }
                true
            }
            Input::Key(Key::Escape, _) => {
                // Typing is dropped, the field keeps its value.
                self.eleven.edit = None;
                self.eleven.focus = None;
                true
            }
            Input::Key(k, mods) => {
                if let Some((t, ..)) = laid {
                    e.key(k, mods, &t);
                }
                true
            }
            _ => false,
        };
        if used {
            Typing30::Used
        } else {
            Typing30::Window
        }
    }

    /// Ctrl+A, C, X and V work in the field (nothing leaves a password field).
    fn letter30(&mut self, c: char) -> Option<bool> {
        let secret = self
            .eleven
            .edit
            .as_ref()
            .and_then(|e| self.laid30(e).map(|l| (e, l.0)))
            .is_some_and(|(e, t)| {
                let shown: usize = t.lines.iter().map(|l| l.text.matches('*').count()).sum();
                shown > e.text.matches('*').count()
            });
        let e = self.eleven.edit.as_mut()?;
        let (a, b) = e.marked();
        match c {
            'a' => {
                e.go(e.text.chars().count(), false);
                e.anchor = 0;
            }
            'c' | 'x' => {
                if a < b && !secret {
                    let s = e.text[byte(&e.text, a)..byte(&e.text, b)].to_owned();
                    if c == 'x' {
                        e.put("", None);
                    }
                    self.requests.push(ReaderRequest::Copy(s));
                }
            }
            'v' => {
                e.pasting = true;
                self.requests
                    .push(ReaderRequest::Command("host.paste10".into()));
            }
            _ => return None,
        }
        Some(true)
    }

    /// The clipboard's text asked for by Ctrl+V in a field; `false` when none was.
    pub(crate) fn paste30(&mut self, text: &str) -> bool {
        let limit = self
            .eleven
            .edit
            .as_ref()
            .and_then(|e| self.view()?.doc().field_limit(&e.f));
        let Some(e) = self.eleven.edit.as_mut().filter(|e| e.pasting) else {
            return false;
        };
        e.pasting = false;
        e.put(text, limit);
        true
    }

    /// Whether typing changed a field that is not written yet.
    pub(crate) fn typed30(&self) -> bool {
        self.eleven.edit.as_ref().is_some_and(FieldEdit::changed)
    }

    /// The field's own frame stays while it is typed in (measured, round 33).
    fn paint_frame33(&self, p: &mut dyn Painter, f: &FormField, r: [f32; 4], s: f32) {
        let Some((c, width)) = self.view().and_then(|v| v.doc().field_frame(f)) else {
            return;
        };
        let (ink, w) = (Rgba(c[0], c[1], c[2], 255), (width * s).round().max(1.0));
        let [x, y, rw, rh] = r.map(f32::round);
        for b in [
            [x, y, rw, w],
            [x, y + rh - w, rw, w],
            [x, y, w, rh],
            [x + rw - w, y, w, rh],
        ] {
            p.fill_rect(b[0], b[1], b[2], b[3], ink);
        }
    }

    /// The field white, its text, the selection and the caret.
    pub(super) fn paint_typing30(&self, p: &mut dyn Painter, e: &FieldEdit) {
        let Some((t, r, (dx, dy))) = self.laid30(e) else {
            return;
        };
        let s = self.view().map_or(1.0, super::super::ReaderView::px_per_pt);
        p.fill_rect(
            r[0].round(),
            r[1].round(),
            r[2].round(),
            r[3].round(),
            WHITE,
        );
        self.paint_frame33(p, &e.f, r, s);
        p.push_clip(r[0], r[1], r[2], r[3]);
        let size = t.size * s;
        let (from, to) = e.marked();
        for (i, l) in t.lines.iter().enumerate() {
            let base = (r[1] + (l.base - dy) * s).round();
            if base < r[1] - size || base > r[1] + r[3] + size {
                continue;
            }
            let x = |k: usize| r[0] + (l.stops.get(k).copied().unwrap_or_default() - dx) * s;
            let line = |p: &mut dyn Painter, ink: Rgba| {
                if t.comb {
                    for (k, c) in l.text.chars().enumerate() {
                        glyphs(p, c.encode_utf8(&mut [0; 4]), &t, (x(k), base), s, ink);
                    }
                } else {
                    glyphs(p, l.text.trim_end(), &t, (x(0), base), s, ink);
                }
            };
            line(p, INK);
            let end = l.start + shown_len(&t, i);
            let (a, b) = (from.max(l.start), to.min(end));
            if a < b {
                let (xa, xb) = (x(a - l.start).round(), x(b - l.start).round());
                let top = base - size * 0.95;
                p.fill_rect(xa, top, xb - xa, size * 1.2, SELECTED);
                p.push_clip(xa, top, xb - xa, size * 1.2);
                line(p, WHITE);
                p.pop_clip();
            }
        }
        if from == to {
            let (x, base) = place(&t, e.caret);
            let (x, base) = (r[0] + (x - dx) * s, r[1] + (base - dy) * s);
            p.fill_rect(
                x.round(),
                (base - size * 0.95).round(),
                1.0,
                size * 1.2,
                INK,
            );
        }
        p.pop_clip();
    }
}

/// The list a field opens (measured, round 33): as wide as the field, in the field's own letters,
/// black on white in a black frame, the row pointed at white on navy.
impl ReaderWindow {
    pub(crate) fn list_menu33(&self, items: Vec<MenuItem>, r: [f32; 4], f: &FormField) -> Menu {
        let s = self.view().map_or(1.0, super::super::ReaderView::px_per_pt);
        let typed = self.view().and_then(|v| v.doc().field_typing(f, "Hg"));
        let size = typed.map_or(12.0, |t| t.size) * s / self.scale;
        let look = MenuLook {
            item_h: (size * 1.15).max(12.0),
            text: size,
            text_x: (4.0, 4.0),
            pad: 1.6,
            min_w: 0.0,
            char_w: 7.0,
            ..MenuLook::default()
        };
        // It hangs from the field's edge.
        let gap = (2.0 * self.scale).round();
        let at = [r[0], r[1] + gap, r[2], (r[3] - 2.0 * gap).max(0.0)];
        Menu::open_with(items, at, self.size, self.scale, look)
    }

    /// Paint `menu` when it is the list of a field.
    pub(crate) fn paint_list33(&self, p: &mut dyn Painter, menu: &Menu) -> bool {
        let first = menu.items().first().map(|i| &i.choice);
        if !matches!(first, Some(Choice::Command(c)) if c.starts_with("field.choice")) {
            return false;
        }
        let field = self.tabs4.choice_field.as_ref();
        let typed = field.and_then(|f| self.view()?.doc().field_typing(f, "Hg"));
        let Some(t) = typed else { return false };
        let s = self.view().map_or(1.0, super::super::ReaderView::px_per_pt);
        let [x, y, w, h] = menu.rect();
        let line = self.px(1.6).max(1.0);
        p.fill_rect(x, y, w, h, INK);
        let inner = [x + line, y + line, w - 2.0 * line, h - 2.0 * line];
        p.fill_rect(inner[0], inner[1], inner[2], inner[3], WHITE);
        p.push_clip(inner[0], inner[1], inner[2], inner[3]);
        for (i, item) in menu.items().iter().enumerate() {
            let [_, ry, _, rh] = menu.row_rect(i);
            if ry + rh < y || ry > y + h {
                continue;
            }
            let on = menu.hovered() == Some(i);
            if on {
                p.fill_rect(inner[0], ry, inner[2], rh, SELECTED);
            }
            let base = (ry + rh / 2.0 + t.size * s * 0.355).round();
            let at = (inner[0] + self.px(1.6), base);
            glyphs(p, &item.label, &t, at, s, if on { WHITE } else { INK });
        }
        p.pop_clip();
        true
    }
}

/// `text` in the field's face with its baseline starting at `at`.
fn glyphs(p: &mut dyn Painter, text: &str, t: &Typed, at: (f32, f32), s: f32, ink: Rgba) {
    let k = t.size * s;
    let (x0, y0) = at;
    let (x, y) = (|v: f32| x0 + v * k, |v: f32| y0 + v * k);
    let segs: Vec<PathSeg> = bo_pdfread::typed_outline(text, t.face)
        .into_iter()
        .map(|g| match g {
            PathSeg::M(a, b) => PathSeg::M(x(a), y(b)),
            PathSeg::L(a, b) => PathSeg::L(x(a), y(b)),
            PathSeg::Q(a, b, c, d) => PathSeg::Q(x(a), y(b), x(c), y(d)),
            PathSeg::C(a, b, c, d, e, f) => PathSeg::C(x(a), y(b), x(c), y(d), x(e), y(f)),
            PathSeg::Z => PathSeg::Z,
        })
        .collect();
    if !segs.is_empty() {
        p.path(&segs, Some(ink), None);
    }
}
