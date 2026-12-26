//! Another document comes to the front (round 33): the one way `active` changes for good.
//! What is being typed goes into the document it was typed in; what was chosen in it is
//! forgotten; a dialog about it brings it back before it does anything.
use super::ReaderWindow;
use crate::Input;

/// Another document came to the front while a dialog of this one (its key) was open.
#[derive(Debug, Default)]
pub(super) struct Front33 {
    asks_for: Option<usize>,
}

/// Input that works a dialog (a move of the pointer does not).
pub(crate) fn works33(input: &Input) -> bool {
    matches!(input, Input::Press { .. } | Input::Key(..) | Input::Text(_))
}

impl ReaderWindow {
    /// Bring document tab `i` to the front.
    pub(super) fn front33(&mut self, i: usize) {
        if i != self.active && self.active < self.tabs.len() {
            self.end_typed20();
            self.leave33();
            if self.doc_dialog33() {
                self.front33.asks_for = self.front33.asks_for.or(self.key_base());
            }
        }
        self.active = i;
    }

    /// Forget what was chosen or half done in the active document.
    pub(super) fn leave33(&mut self) {
        self.finish_rename9(true);
        self.extra.selected = None;
        self.extra.moving = None;
        self.drag = None;
        self.selected_outline = None;
        self.leave_notes33();
        self.leave_draw33();
        self.leave_box33();
        self.leave_place33();
        self.leave_sign33();
        self.leave_marks33();
    }

    /// A dialog about the active document is open.
    fn doc_dialog33(&self) -> bool {
        self.dialog.as_ref().is_some_and(|d| d.1.is_some())
            || self.extra.print.is_some()
            || self.extra.text.is_some()
            || self.draw.text.is_some()
            || self.tabs4.field_dialog.is_some()
            || self.tabs5.dialog.is_some()
            || self.dialog_open25()
    }

    /// Before `input`: a dialog about another document than the one in front brings that one
    /// back.
    pub(super) fn dialog_front33(&mut self, input: &Input) {
        let Some(key) = self.front33.asks_for else {
            return;
        };
        if !self.doc_dialog33() {
            self.front33.asks_for = None;
        } else if works33(input) {
            self.front33.asks_for = None;
            if let Some(i) = self.key_of25(key) {
                self.select_tab(i);
            }
            self.front33.asks_for = None;
        }
    }

    /// Put tab `i` in front for the window built on this one, which puts it back.
    pub(crate) fn lend33(&mut self, i: usize) -> usize {
        std::mem::replace(&mut self.active, i)
    }
}

#[cfg(test)]
#[path = "reader_front33_tests.rs"]
mod tests;
