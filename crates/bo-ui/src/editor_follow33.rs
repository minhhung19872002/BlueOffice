//! The editor's own state follows the document in front (round 33). It belongs to one document,
//! known by its key (tabs move): when another one comes to the front, what is being typed ends in
//! the document it was typed in, what was chosen there is forgotten, and its redaction marks wait
//! until it is back.
use crate::editor_dlg8::FormWhat;
use crate::editor_window::EditorWindow;
use crate::reader_window::front33::works33;
use crate::Input;
use bo_pdfread::PagePlace;
use std::collections::HashMap;

/// Redaction marks: page and box in page points.
type Marks = Vec<(usize, [f32; 4])>;

#[derive(Debug, Default)]
pub(crate) struct Follow33 {
    /// Key of the document the state is about.
    of: Option<usize>,
    /// Marks of the other open documents, with the pages they were made on.
    marks: HashMap<usize, (Marks, Vec<PagePlace>)>,
    /// Pages of the document at its edit count, the ones the marks in use speak of.
    pages: Vec<PagePlace>,
    count: Option<u32>,
    /// Document the open dialog is about, while another one is in front.
    asks_for: Option<usize>,
}

impl EditorWindow {
    /// Name of the active document that no other has (its key), for lists made of it.
    pub(crate) fn doc_key33(&self) -> String {
        self.r
            .key_base()
            .map_or_else(String::new, |k| k.to_string())
    }

    /// Bring the state in step with the document in front. Called before anything uses it.
    pub(crate) fn follow33(&mut self) {
        self.change_front33();
        self.move_marks33();
    }

    /// Pages were deleted, moved, turned or cropped: the marks stay on what they cover.
    fn move_marks33(&mut self) {
        let count = self.r.view().map(|v| v.doc().edit_count());
        if count == self.follow33.count {
            return;
        }
        self.follow33.count = count;
        let now = self.r.view().map(|v| v.doc().page_places());
        let now = now.unwrap_or_default();
        let was = std::mem::replace(&mut self.follow33.pages, now);
        let now = &self.follow33.pages;
        if was == *now {
            return;
        }
        let moved = |(page, r): (usize, [f32; 4])| {
            let old = was.get(page)?;
            let i = now.iter().position(|p| p.same_page(old))?;
            Some((i, old.carry(&now[i], r)))
        };
        let marks = std::mem::take(&mut self.x.marks);
        self.x.marks = marks.into_iter().filter_map(moved).collect();
    }

    fn change_front33(&mut self) {
        let now = self.r.key_base();
        let was = self.follow33.of;
        if now == was {
            return;
        }
        if let Some(i) = was.and_then(|k| self.r.key_of25(k)) {
            // The text is put into its own document.
            let front = self.r.lend33(i);
            self.tw_commit();
            self.edit.reset(self.r.view_mut());
            self.r.lend33(front);
            if self.asks33() {
                self.follow33.asks_for = self.follow33.asks_for.or(was);
            }
        } else {
            self.tw = None;
            self.refs35.draft.clear();
            self.edit.reset(None);
        }
        let marks = std::mem::take(&mut self.x.marks);
        if let (Some(k), false) = (was, marks.is_empty()) {
            let pages = std::mem::take(&mut self.follow33.pages);
            self.follow33.marks.insert(k, (marks, pages));
        }
        self.follow33
            .marks
            .retain(|k, _| self.r.key_of25(*k).is_some());
        (self.x.marks, self.follow33.pages) = now
            .and_then(|k| self.follow33.marks.remove(&k))
            .unwrap_or_default();
        self.follow33.count = None;
        self.x.marking = None;
        self.x.selected_comment = None;
        self.x.forget_fields33();
        self.m17.sel.clear();
        self.m17.key = None;
        self.f11.selected.clear();
        self.f11.moving = None;
        self.f11.manual = None;
        self.design.drag = None;
        self.comment.points = None;
        self.rot8 = None;
        self.tools.drag = None;
        self.tools.beads.clear();
        self.tools.join.clear();
        self.clip31 = None;
        self.m26.page = None;
        self.org.leave33();
        if self.organize_on() {
            let page = self.r.view().map_or(0, crate::ReaderView::current_page);
            self.org.select_range(page, page);
        }
        self.edit.frames11.clear();
        self.pane.leave33();
        self.stop_embed33();
        self.follow33.of = now;
    }

    /// A dialog that asks about a document is open (a message does not).
    fn asks33(&self) -> bool {
        let message =
            |w: &FormWhat| matches!(w, FormWhat::C18(crate::editor_check18::Dlg18::Message));
        self.dialog.is_some()
            || self.dialog2.is_some()
            || self.trans.is_some()
            || self.colors17.is_some()
            || self.form8.iter().any(|f| !message(&f.1))
    }

    /// Before `input`: a dialog about another document than the one in front brings that one
    /// back, so its answer changes the document it was asked about.
    pub(crate) fn dialog_front33(&mut self, input: &Input) {
        self.follow33();
        let Some(key) = self.follow33.asks_for else {
            return;
        };
        if !self.asks33() {
            self.follow33.asks_for = None;
        } else if works33(input) {
            if let Some(i) = self.r.key_of25(key) {
                self.r.select_tab(i);
                self.follow33();
            }
            self.follow33.asks_for = None;
        }
    }
}

#[cfg(test)]
#[path = "editor_follow33_tests.rs"]
mod tests;
