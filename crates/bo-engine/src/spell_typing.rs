//! The word being typed gets no spelling or grammar mark until the caret leaves it.
//!
//! Measured on the reference word processor (own window, keys 90 ms apart): an unfinished word has
//! no mark however long the pause; a comma or full stop right before the caret still belongs to it;
//! a space, Enter or a caret movement out of it brings the mark. A word that has its mark already
//! keeps it while it is edited.

use crate::edit::Command;
use crate::Engine;
use std::ops::Range;

/// The word at the caret since an edit there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TypedWord {
    para: usize,
    start: usize,
    /// Its marks are held back (it had none when the typing began).
    held: bool,
}

/// The characters around `at` up to the next white space on both sides.
fn token(text: &str, at: usize) -> Option<Range<usize>> {
    let (before, after) = (text.get(..at)?, text.get(at..)?);
    let start = before
        .char_indices()
        .rfind(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    let end = after
        .find(char::is_whitespace)
        .map_or(text.len(), |i| at + i);
    (start < end).then_some(start..end)
}

impl Engine {
    /// The word at the caret of the main text.
    fn caret_word(&self) -> Option<(usize, Range<usize>)> {
        if self.hf.is_some() || self.note.is_some() || self.textbox.is_some() {
            return None;
        }
        let s = self.session.as_ref()?;
        let sel = s.selection();
        if !sel.is_collapsed() {
            return None;
        }
        let at = sel.focus;
        Some((at.para, token(&s.para_text(at.para)?, at.offset)?))
    }

    /// Whether `cmd` types; to be asked before it runs.
    pub(crate) fn types_a_word(cmd: &Command) -> bool {
        matches!(
            cmd,
            Command::InsertText { .. } | Command::DeleteBackward | Command::DeleteForward
        )
    }

    /// After every command: follow the word being typed, or forget it once the caret left it.
    pub(crate) fn follow_typed_word(&mut self, typed: bool) {
        if !typed && self.spell.typed.is_none() {
            return;
        }
        let word = self.caret_word();
        let same = |w: &TypedWord| {
            word.as_ref()
                .is_some_and(|(p, r)| *p == w.para && r.start == w.start)
        };
        if let Some(w) = self.spell.typed.filter(same) {
            self.spell.typed = Some(w);
            return;
        }
        self.spell.typed = word.filter(|_| typed).map(|(para, r)| TypedWord {
            para,
            start: r.start,
            held: !self
                .spell
                .marked
                .iter()
                .any(|(p, m)| *p == para && m.start < r.end && r.start < m.end),
        });
    }

    /// Paragraph and range whose marks are held back.
    pub(crate) fn held_word(&self) -> Option<(usize, Range<usize>)> {
        let w = self.spell.typed.filter(|w| w.held)?;
        self.caret_word()
            .filter(|(p, r)| *p == w.para && r.start == w.start)
    }
}

#[cfg(test)]
mod tests {
    use super::token;
    use crate::edit::Command;
    use crate::Engine;
    use serde_json::{json, Value};

    fn run(e: &mut Engine, v: Value) -> Value {
        let c: Command = serde_json::from_value(v).expect("command");
        serde_json::to_value(e.command(c).expect("run")).expect("json")
    }

    fn typed(e: &mut Engine, text: &str) {
        for c in text.chars() {
            run(e, json!({"cmd":"insertText","text":c.to_string()}));
        }
    }

    /// Marks and whether the word at the caret was left out.
    fn marks(e: &mut Engine) -> (usize, bool) {
        let r = run(e, json!({"cmd":"spelling"}));
        (
            r["spelling"].as_array().expect("marks").len(),
            r["spellingHeld"] == json!(true),
        )
    }

    fn engine() -> Engine {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").expect("new");
        e
    }

    #[test]
    fn a_word_reaches_to_the_white_space() {
        assert_eq!(token("one two. x", 6), Some(4..8));
        assert_eq!(token("one ", 4), None);
        assert_eq!(token("à b", 2), Some(0..2));
        assert_eq!(token("à", 1), None);
    }

    // source: when the reference draws its marks (this file's head)
    #[test]
    fn the_word_being_typed_has_no_mark_until_the_caret_leaves_it() {
        let mut e = engine();
        typed(&mut e, "The kwesty");
        assert_eq!(marks(&mut e), (0, true));
        typed(&mut e, ",");
        assert_eq!(marks(&mut e), (0, true));
        typed(&mut e, " ");
        assert_eq!(marks(&mut e), (1, false));
        typed(&mut e, "brazt");
        assert_eq!(marks(&mut e), (1, true));
        // Inside the word it stays held; once left, it is marked for good.
        run(&mut e, json!({"cmd":"move","motion":"left"}));
        assert_eq!(marks(&mut e), (1, true));
        run(&mut e, json!({"cmd":"move","motion":"lineStart"}));
        assert_eq!(marks(&mut e), (2, false));
        run(&mut e, json!({"cmd":"move","motion":"lineEnd"}));
        assert_eq!(marks(&mut e), (2, false));
        run(&mut e, json!({"cmd":"splitParagraph"}));
        typed(&mut e, "Gronk");
        assert_eq!(marks(&mut e), (2, true));
        run(&mut e, json!({"cmd":"splitParagraph"}));
        assert_eq!(marks(&mut e), (3, false));
    }

    #[test]
    fn a_marked_word_keeps_its_mark_while_it_is_edited() {
        let mut e = engine();
        typed(&mut e, "The kwesty ");
        assert_eq!(marks(&mut e).0, 1);
        run(&mut e, json!({"cmd":"move","motion":"left"}));
        for _ in 0..3 {
            typed(&mut e, "q");
            assert_eq!(marks(&mut e), (1, false));
        }
    }
}
