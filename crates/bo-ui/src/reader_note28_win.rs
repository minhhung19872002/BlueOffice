//! Typing in a pop-up note (round 28, a child of `reader_popups10_win`): the caret goes where
//! the mouse clicks and where the arrow keys, Home and End take it; dragging, Shift with the
//! keys, a double and a triple click select; typing replaces the selection (its colour is
//! measured on the reference: 0, 51, 113 under white text).
use super::{font, PopupNote, BODY_BOTTOM, BODY_FONT, BODY_LINE, BODY_PAD, BODY_SIDE};
use super::{BODY_TEXT_Y, BODY_TOP, INK};
use crate::input::Mods;
use crate::reader_window::{ReaderRequest, ReaderWindow};
use crate::{Font, Input, Key, Painter, TextMeasure};
use bo_render::Rgba;

const SELECTED: Rgba = Rgba(0, 51, 113, 255);
const SELECTED_INK: Rgba = Rgba(255, 255, 255, 255);

/// Caret, selection and scroll of the note being typed in (byte offsets in its text).
#[derive(Debug, Default)]
pub(crate) struct NoteCaret {
    /// Where the selection started, and the caret.
    anchor: usize,
    pub(super) caret: usize,
    /// The mouse is selecting.
    pub(super) selecting: bool,
    /// Where Up / Down keep to (pixels from the line's start).
    goal: Option<f32>,
    /// First line shown.
    top: usize,
    /// Drawing, measured after every input: the caret (line, x) and the selected part of each
    /// line (line, from, to).
    at: (usize, f32),
    marks: Vec<(usize, f32, f32)>,
    /// Paste was asked for: the clipboard's text goes into the note.
    pub(super) pasting: bool,
}

/// Wrap `text` into the byte ranges of lines no wider than `w` (words, then characters); the
/// space at a break belongs to neither line.
pub(super) fn ranges(text: &str, w: f32, m: &dyn TextMeasure, f: &Font<'_>) -> Vec<(usize, usize)> {
    let fits = |a: usize, b: usize| m.measure_font(&text[a..b], f).0 <= w;
    let mut out = Vec::new();
    let mut start = 0;
    for para in text.split(['\n', '\r']) {
        let (mut a, mut b) = (start, start);
        let mut empty = true;
        let mut at = start;
        for word in para.split(' ') {
            let end = at + word.len();
            if fits(a, end) {
                b = end;
            } else {
                if !empty {
                    out.push((a, b));
                }
                // A word wider than the line breaks between characters.
                a = at;
                for (i, c) in word.char_indices() {
                    if at + i > a && !fits(a, at + i + c.len_utf8()) {
                        out.push((a, at + i));
                        a = at + i;
                    }
                }
                b = end;
            }
            empty = false;
            at = end + 1;
        }
        out.push((a, b));
        start += para.len() + 1;
    }
    out
}

/// The line `at` stands in.
fn line_of(lines: &[(usize, usize)], at: usize) -> usize {
    lines.iter().rposition(|l| l.0 <= at).unwrap_or(0)
}

fn before(text: &str, at: usize) -> usize {
    text[..at].char_indices().next_back().map_or(0, |c| c.0)
}

fn after(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
}

/// Whether a word starts at `at`.
fn word_start(text: &str, at: usize) -> bool {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    word(text[at..].chars().next()) && !word(text[..at].chars().next_back())
}

pub(crate) fn word_left(text: &str, mut at: usize) -> usize {
    while at > 0 {
        at = before(text, at);
        if word_start(text, at) {
            break;
        }
    }
    at
}

pub(crate) fn word_right(text: &str, mut at: usize) -> usize {
    while at < text.len() {
        at = after(text, at);
        if word_start(text, at) {
            break;
        }
    }
    at
}

/// The word (or the run of other characters) around `at`.
pub(crate) fn word_at(text: &str, at: usize) -> (usize, usize) {
    let kind = |c: char| (c.is_alphanumeric() || c == '_', c.is_whitespace());
    let Some(k) = text[at..].chars().next().or(text[..at].chars().next_back()) else {
        return (0, 0);
    };
    let same = |c: &char| kind(*c) == kind(k) && *c != '\n';
    let left = text[..at].chars().rev().take_while(same);
    let right = text[at..].chars().take_while(same);
    (
        at - left.map(char::len_utf8).sum::<usize>(),
        at + right.map(char::len_utf8).sum::<usize>(),
    )
}

impl ReaderWindow {
    fn note_font28(&self) -> Font<'static> {
        font((BODY_FONT * self.scale * 1.25).round() / 1.25)
    }

    /// Width text wraps at in a note.
    pub(super) fn note_width28(&self, n: &PopupNote) -> f32 {
        (self.note_size(n).0 - 2.0 * self.px(BODY_SIDE + BODY_PAD) - 2.0).max(1.0)
    }

    /// The note's text is typed in: the caret stands at its end.
    pub(super) fn begin_note28(&mut self, n: PopupNote, text: String) {
        let end = text.len();
        self.ten.caret = NoteCaret {
            anchor: end,
            caret: end,
            ..NoteCaret::default()
        };
        self.ten.editing = Some((n, text));
    }

    fn lines28(&self, m: &dyn TextMeasure) -> Vec<(usize, usize)> {
        self.ten.editing.as_ref().map_or_else(Vec::new, |(n, t)| {
            ranges(t, self.note_width28(n), m, &self.note_font28())
        })
    }

    /// The selection, in text order.
    fn marked28(&self) -> (usize, usize) {
        let c = &self.ten.caret;
        (c.anchor.min(c.caret), c.anchor.max(c.caret))
    }

    fn go28(&mut self, to: usize, extend: bool) {
        let c = &mut self.ten.caret;
        c.caret = to;
        if !extend {
            c.anchor = to;
        }
        c.goal = None;
    }

    /// Put `s` in the place of the selection.
    pub(super) fn insert28(&mut self, s: &str) {
        let (a, b) = self.marked28();
        if let Some((_, t)) = self.ten.editing.as_mut() {
            t.replace_range(a..b, s);
            self.go28(a + s.len(), false);
        }
    }

    /// Offset in line `l` nearest to `x` pixels from its start.
    fn column28(&self, l: (usize, usize), x: f32, m: &dyn TextMeasure) -> usize {
        let Some((_, t)) = &self.ten.editing else {
            return 0;
        };
        let f = self.note_font28();
        let mut last = (l.0, 0.0);
        for (i, c) in t[l.0..l.1].char_indices() {
            let end = l.0 + i + c.len_utf8();
            let w = m.measure_font(&t[l.0..end], &f).0;
            if x < f32::midpoint(last.1, w) {
                break;
            }
            last = (end, w);
        }
        last.0
    }

    fn offset28(&self, x: f32, y: f32, m: &dyn TextMeasure) -> Option<usize> {
        let (n, _) = self.ten.editing.as_ref()?;
        let b = self.note_box(n)?;
        let lines = self.lines28(m);
        let row = ((y - b[1] - self.px(BODY_TOP + BODY_TEXT_Y)) / self.px(BODY_LINE)).floor();
        let row = row as i64 + self.ten.caret.top as i64;
        let row = usize::try_from(row)
            .unwrap_or(0)
            .min(lines.len().max(1) - 1);
        let left = b[0] + 1.0 + self.px(BODY_SIDE) + self.px(BODY_PAD);
        Some(self.column28(*lines.get(row)?, x - left, m))
    }

    /// A press in the text of the note being typed in.
    pub(super) fn press28(&mut self, x: f32, y: f32, count: u8, shift: bool, m: &dyn TextMeasure) {
        let Some(at) = self.offset28(x, y, m) else {
            return;
        };
        match count {
            0 | 1 => {
                self.go28(at, shift);
                self.ten.caret.selecting = true;
            }
            k => {
                let Some((_, t)) = &self.ten.editing else {
                    return;
                };
                let (a, b) = if k == 2 {
                    word_at(t, at)
                } else {
                    let a = t[..at].rfind('\n').map_or(0, |i| i + 1);
                    (a, t[at..].find('\n').map_or(t.len(), |i| at + i))
                };
                self.go28(b, false);
                self.ten.caret.anchor = a;
            }
        }
    }

    /// Input of the note being typed in; `Some(redraw)` when it takes it.
    pub(super) fn route28(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        self.ten.editing.as_ref()?;
        match *input {
            Input::Drag { x, y } if self.ten.caret.selecting => {
                let at = self.offset28(x, y, m)?;
                self.go28(at, true);
                Some(true)
            }
            Input::Release { .. } if self.ten.caret.selecting => {
                self.ten.caret.selecting = false;
                Some(true)
            }
            Input::Text(ref s) => {
                self.insert28(s);
                Some(true)
            }
            Input::Key(Key::Letter(c), mods) if mods.ctrl && !mods.alt => self.letter28(c),
            Input::Key(Key::Letter(_), mods) if mods.ctrl => None,
            Input::Key(Key::Escape, _) => {
                self.commit_edit10();
                Some(true)
            }
            Input::Key(k, mods) => {
                self.key28(k, mods, m);
                Some(true)
            }
            _ => None,
        }
    }

    /// Ctrl+A, C, X and V work in the note; other shortcuts end typing first.
    fn letter28(&mut self, c: char) -> Option<bool> {
        let (a, b) = self.marked28();
        match c {
            'a' => {
                let n = self.ten.editing.as_ref().map_or(0, |e| e.1.len());
                self.go28(n, false);
                self.ten.caret.anchor = 0;
            }
            'c' | 'x' => {
                let (_, t) = self.ten.editing.as_ref()?;
                if a < b {
                    let s = t[a..b].to_owned();
                    self.requests.push(ReaderRequest::Copy(s));
                    if c == 'x' {
                        self.insert28("");
                    }
                }
            }
            'v' => {
                self.ten.caret.pasting = true;
                self.requests
                    .push(ReaderRequest::Command("host.paste10".into()));
            }
            _ => return None,
        }
        Some(true)
    }

    /// A note is being typed in.
    pub(crate) fn typing_note28(&self) -> bool {
        self.ten.editing.is_some()
    }

    /// Whether `c` with Ctrl belongs to the note being typed in.
    pub(super) fn takes_letter28(&self, c: char, mods: Mods) -> bool {
        self.ten.editing.is_some() && !mods.alt && matches!(c, 'a' | 'c' | 'x' | 'v')
    }

    fn key28(&mut self, k: Key, mods: Mods, m: &dyn TextMeasure) {
        let Some((_, t)) = &self.ten.editing else {
            return;
        };
        let (a, b) = self.marked28();
        let at = self.ten.caret.caret;
        // An arrow without Shift leaves a selection at that end.
        let leaves = a < b && !mods.shift;
        let to = match k {
            Key::Left if leaves => a,
            Key::Right if leaves => b,
            Key::Left if mods.ctrl => word_left(t, at),
            Key::Right if mods.ctrl => word_right(t, at),
            Key::Left => before(t, at),
            Key::Right => after(t, at),
            Key::Home if mods.ctrl => 0,
            Key::End if mods.ctrl => t.len(),
            Key::Home | Key::End => {
                let lines = self.lines28(m);
                let l = lines.get(line_of(&lines, at)).copied().unwrap_or((0, 0));
                if k == Key::Home {
                    l.0
                } else {
                    l.1
                }
            }
            Key::Up | Key::Down => {
                let lines = self.lines28(m);
                let i = line_of(&lines, at);
                let x = self.ten.caret.goal.unwrap_or(self.ten.caret.at.1);
                let next = if k == Key::Up {
                    i.checked_sub(1)
                } else {
                    Some(i + 1)
                };
                let to = match next.map(|i| lines.get(i)) {
                    Some(Some(l)) => self.column28(*l, x, m),
                    Some(None) => t.len(),
                    None => 0,
                };
                self.go28(to, mods.shift);
                self.ten.caret.goal = Some(x);
                return;
            }
            Key::Backspace | Key::Delete => {
                if a == b {
                    let to = match (k, mods.ctrl) {
                        (Key::Backspace, false) => before(t, at),
                        (Key::Backspace, true) => word_left(t, at),
                        (_, false) => after(t, at),
                        (_, true) => word_right(t, at),
                    };
                    self.ten.caret.anchor = to;
                }
                self.insert28("");
                return;
            }
            Key::Enter => {
                self.insert28("\n");
                return;
            }
            _ => return,
        };
        self.go28(to, mods.shift);
    }

    /// Measure the caret and the selection, and keep the caret in the note's text area.
    pub(super) fn measure28(&mut self, m: &dyn TextMeasure) {
        let Some((n, t)) = &self.ten.editing else {
            return;
        };
        let f = self.note_font28();
        let lines = self.lines28(m);
        let x = |l: (usize, usize), at: usize| m.measure_font(&t[l.0..at.clamp(l.0, l.1)], &f).0;
        let caret = self.ten.caret.caret;
        let row = line_of(&lines, caret);
        let at = (row, lines.get(row).map_or(0.0, |l| x(*l, caret)));
        let (a, b) = self.marked28();
        let marks = lines
            .iter()
            .enumerate()
            .filter(|(_, l)| a < b && l.0 < b && l.1 > a)
            .map(|(i, l)| (i, x(*l, a), x(*l, b)))
            .collect();
        let room = self.note_size(n).1 - self.px(BODY_TOP + BODY_BOTTOM + BODY_TEXT_Y) - 1.0;
        let shown = ((room / self.px(BODY_LINE)) as usize).max(1);
        let c = &mut self.ten.caret;
        (c.at, c.marks) = (at, marks);
        c.top = c.top.min(row).max((row + 1).saturating_sub(shown));
    }

    /// First line shown of note `n`.
    pub(super) fn top28(&self, n: &PopupNote) -> usize {
        match &self.ten.editing {
            Some((e, _)) if e.id == n.id => self.ten.caret.top,
            _ => 0,
        }
    }

    /// The selection and the caret over the lines, whose first shown one starts at (x, y).
    pub(super) fn paint28(&self, p: &mut dyn Painter, lines: &[String], x: f32, y: f32) {
        let (c, f) = (&self.ten.caret, self.note_font28());
        let pitch = self.px(BODY_LINE);
        let row = |i: usize| y + (i as f32 - c.top as f32) * pitch;
        for &(i, from, to) in &c.marks {
            let (a, b) = ((x + from).round(), (x + to).round());
            if let (Some(l), true) = (lines.get(i), i >= c.top && b > a) {
                p.fill_rect(a, row(i).round(), b - a, pitch.round(), SELECTED);
                p.push_clip(a, row(i).round(), b - a, pitch.round());
                p.text_font(l, x, row(i), &f, SELECTED_INK);
                p.pop_clip();
            }
        }
        if c.marks.is_empty() {
            p.fill_rect((x + c.at.1).round(), row(c.at.0), 1.0, f.size * 1.2, INK);
        }
    }
}

#[cfg(test)]
#[path = "reader_note28_tests.rs"]
mod tests;
