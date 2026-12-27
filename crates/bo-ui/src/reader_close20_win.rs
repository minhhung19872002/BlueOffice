//! Closing a changed document in BlueReader asks to save it first (round 20): filled fields and
//! comments were lost before. The same question as BlueEditor's (`editor_close`), for the
//! tab's close button, Ctrl+W, File › Close and the window's close button.
use super::{ReaderRequest, ReaderWindow};
use crate::dialog::DialogButton;
use crate::editor_close::{CloseBox, Closing};
use crate::{Input, Painter, Request};

/// State of the question.
#[derive(Debug, Default)]
pub(crate) struct Close20 {
    pub(crate) shown: Option<CloseBox>,
    /// The tab closes once the host has saved it.
    after_save: Option<usize>,
}

impl ReaderWindow {
    /// Put text still being typed (a form field, Add Text, a pop-up note) into the document:
    /// before it is saved, printed or asked to close.
    pub(crate) fn commit_typed20(&mut self) {
        self.keep_field11();
        self.commit_typing11();
        self.commit_edit10();
    }

    /// A comment or field value is being typed in its own dialog: it is finished or cancelled
    /// before the window closes.
    pub(crate) fn typing_dialog20(&self) -> bool {
        self.asking19() || self.tabs4.field_dialog.is_some()
    }

    /// [`Self::commit_typed20`] before another document comes to the front: typing ends.
    pub(crate) fn end_typed20(&mut self) {
        self.commit_typed20();
        self.eleven.edit = None;
        self.eleven.focus = None;
        self.leave_comments31();
    }

    /// The host is still saving the tab to close.
    pub(crate) fn saving24(&self) -> bool {
        self.close20.after_save.is_some()
    }

    fn unsaved20(&self, i: usize) -> bool {
        self.tabs.get(i).is_some_and(|t| t.view.modified())
    }

    fn ask20(&mut self, what: Closing) {
        let (Closing::Tab(i) | Closing::Window(i)) = what;
        self.select_tab(i);
        let name = self.doc_tab_name(i).unwrap_or_default().to_owned();
        self.close20.shown = Some(CloseBox::new(what, &name, &|k| self.t(k)));
    }

    /// Tab `i` is asked to close; true when the question is shown instead.
    pub(crate) fn hold_tab20(&mut self, i: usize) -> bool {
        if self.profile.is_some() {
            return false;
        }
        self.commit_typed20();
        if !self.unsaved20(i) {
            return false;
        }
        self.ask20(Closing::Tab(i));
        true
    }

    /// The window is asked to close: false while a changed document needs an answer.
    pub fn close_requested(&mut self) -> bool {
        if self.profile.is_some() {
            return true;
        }
        if self.close20.shown.is_some() || self.typing_dialog20() || self.unsaved_told36() {
            return false;
        }
        self.commit_typed20();
        if let Some(i) = (0..self.tabs.len()).find(|&i| self.unsaved20(i)) {
            self.ask20(Closing::Window(i));
            return false;
        }
        for i in 0..self.tabs.len() {
            self.leave_place24(i);
        }
        true
    }

    /// Input while the question is shown; true when it was used.
    pub(crate) fn input20(&mut self, input: &Input) -> bool {
        let Some(b) = self.close20.shown.as_mut() else {
            return false;
        };
        let what = b.what;
        if CloseBox::passes(input) {
            return false;
        }
        let pick = b.input(input);
        if let Some(answer) = pick {
            self.close20.shown = None;
            self.answer20(what, answer);
        }
        true
    }

    fn answer20(&mut self, what: Closing, answer: DialogButton) {
        let (Closing::Tab(i) | Closing::Window(i)) = what;
        match answer {
            DialogButton::Ok => {
                // The host saves now; then the tab closes (`saved20`) or the window asks again
                // (for the next changed document, or for this one when it was not saved).
                self.requests.push(ReaderRequest::Save);
                match what {
                    Closing::Tab(_) => self.close20.after_save = Some(i),
                    Closing::Window(_) => self.requests.push(ReaderRequest::Window(Request::Close)),
                }
            }
            DialogButton::Extra(3) => {
                self.close_tab_now(i);
                if let Closing::Window(_) = what {
                    self.requests.push(ReaderRequest::Window(Request::Close));
                }
            }
            _ => {}
        }
    }

    /// Before a frame: close the tab whose document was saved (a failed or cancelled save
    /// keeps it).
    pub(crate) fn saved20(&mut self) {
        if let Some(i) = self.close20.after_save.take() {
            if !self.unsaved20(i) {
                self.close_tab_now(i);
            }
        }
    }

    pub(crate) fn paint_question20(&mut self, p: &mut dyn Painter) {
        let look = (self.ui_scale(), self.theme().accent_strong);
        let (size, app) = (self.size, self.app_name());
        if let Some(b) = self.close20.shown.as_mut() {
            b.paint(p, app, look, size);
        }
    }
}
