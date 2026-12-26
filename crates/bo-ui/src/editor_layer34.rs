//! `BlueEditor`: clicks stay with the menus, palettes and dialogs over the page (round 34).
use crate::reader_window::pointer34;
use crate::{EditorWindow, Input};

impl EditorWindow {
    /// Something lies over the page that `input` belongs to.
    pub(crate) fn covered34(&self, input: &Input) -> bool {
        let passing = self.r.passing34() || self.grid34();
        self.r.modal_open() || self.boxes34() || (passing && !self.r.on_ribbon34(input))
    }

    /// The shapes or the stamps are shown below their button.
    fn grid34(&self) -> bool {
        self.s11.grid.is_some() || self.st12.palette.is_some()
    }

    /// A dialog, a colour palette or the line styles are open.
    fn boxes34(&self) -> bool {
        self.dialog_open()
            || self.close_box.is_some()
            || self.k18.menu.is_some()
            || self.f16.pop.is_some()
    }

    pub(crate) fn over34(&self) -> bool {
        self.r.over34() || self.boxes34() || self.grid34()
    }

    /// Before `input`: a click while something lies over the page, and whether that is the
    /// list of the command search.
    pub(crate) fn click34(&self, input: &Input) -> Option<(Input, bool)> {
        let over = pointer34(input) && self.over34();
        over.then(|| (input.clone(), self.r.open_menu_id() == Some("search")))
    }

    /// After it: the rest of a click that closed something is spent.
    pub(crate) fn clicked34(&mut self, click: &Input, search: bool) {
        if self.over34() {
            return;
        }
        self.r.closed34(click);
        // A click beside the results ends the command search.
        if let (Input::Press { x, y, .. } | Input::Context { x, y }, true) = (click, search) {
            let b = self.search_box();
            self.tools.search_on = *x >= b[0] && *x < b[0] + b[2] && *y >= b[1] && *y < b[1] + b[3];
        }
    }
}
