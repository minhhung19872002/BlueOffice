//! What lies over the page — a menu, a list, a ribbon group shown below its button, a dialog —
//! keeps the pointer: a click on it, the click beside it that closes it, a right click, the
//! wheel and the second half of a double click never reach the page (round 34).
use super::{inside, ReaderWindow};
use crate::popup::Choice;
use crate::{Input, TextMeasure};

/// The pointer does something, more than moving.
pub(crate) fn pointer34(input: &Input) -> bool {
    matches!(
        input,
        Input::Press { .. }
            | Input::Release { .. }
            | Input::Drag { .. }
            | Input::Context { .. }
            | Input::Wheel(_)
            | Input::Zoom(_)
    )
}

impl ReaderWindow {
    /// A dialog of this window is open.
    pub(crate) fn dialog_over34(&self) -> bool {
        self.covered24()
            || self.eleven.dialog.is_some()
            || self.twelve.pw_prompt.is_some()
            || self.panels8.filtering31()
            || self.panels8.asking31().is_some()
            || self.close20.shown.is_some()
            || self.open34().1
    }

    /// A list or ribbon group is open that a click on the ribbon closes and passes.
    pub(crate) fn passing34(&self) -> bool {
        self.r15.box30.is_some() || self.fold_open21()
    }

    /// Something lies over the page.
    pub(crate) fn over34(&self) -> bool {
        self.modal_open() || self.passing34() || self.open34().0
    }

    /// A press on the ribbon.
    pub(crate) fn on_ribbon34(&self, input: &Input) -> bool {
        matches!(*input, Input::Press { y, .. } if y <= self.ribbon_bottom())
    }

    /// The rest of a click that closed something: its release and its second press.
    pub(crate) fn spent34(&mut self, input: &Input) -> bool {
        match *input {
            Input::Press { count, .. } => {
                self.spent34 &= count > 1;
                self.spent34
            }
            Input::Drag { .. } | Input::Release { .. } => self.spent34,
            _ => false,
        }
    }

    /// `input` closed what lay over the page.
    pub(crate) fn closed34(&mut self, input: &Input) {
        self.spent34 = matches!(input, Input::Press { .. } | Input::Release { .. });
    }

    /// The pointer while a menu, a list or a ribbon group is open; `Some(redraw)` when taken.
    pub(crate) fn layer34(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if !pointer34(input) {
            return None;
        }
        if self.menu.is_some() {
            return Some(self.menu_pointer34(input, m));
        }
        if self.dialog_over34() || !self.passing34() {
            return None;
        }
        let rect = match &self.r15.box30 {
            Some(b) => b.rect,
            None => self.r21.fold.pop,
        };
        let at = match *input {
            Input::Press { x, y, .. } if !self.on_ribbon34(input) => (x, y),
            Input::Context { x, y } => (x, y),
            Input::Wheel(_) | Input::Zoom(_) => return Some(false),
            _ => return None,
        };
        if inside(rect, at.0, at.1) {
            // A right click on it does nothing.
            return matches!(input, Input::Context { .. }).then_some(false);
        }
        if self.r15.box30.take().is_some() {
            self.search_focus = false;
        } else {
            self.close_fold21(m);
        }
        Some(true)
    }

    fn menu_pointer34(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        // A click ends keyboard access to the ribbon.
        if matches!(input, Input::Press { .. }) {
            self.keys7 = super::keys7::KeyLevel::Off;
        }
        if let Some(redraw) = self.route17(input, m) {
            return redraw;
        }
        let Some((menu, _)) = self.menu.as_mut() else {
            return true;
        };
        match *input {
            Input::Drag { x, y } => menu.hover(x, y),
            Input::Press { x, y, .. } => {
                if menu.contains(x, y) {
                    menu.press(x, y);
                } else {
                    self.menu = None;
                }
                true
            }
            Input::Release { x, y } => {
                if let Some(c) = menu.release(x, y) {
                    self.menu = None;
                    if let Choice::Command(cmd) = c {
                        self.command(&cmd, m);
                    }
                }
                true
            }
            Input::Context { x, y } => {
                let sub = self.r17.sub.as_ref();
                let beside = !menu.contains(x, y) && !sub.is_some_and(|s| s.0.contains(x, y));
                if beside {
                    self.menu = None;
                }
                beside
            }
            Input::Wheel(dy) => menu.wheel(dy),
            _ => false,
        }
    }
}

#[cfg(test)]
#[path = "reader_layer34_tests.rs"]
mod tests;
