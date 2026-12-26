//! The comment list from day to day (round 31, a child of `reader_window`): Up and Down walk
//! the list, Enter edits, a comment chosen on the page or by key is brought into sight, the last
//! reply can be changed or taken back, search and filter end with their document.
use super::panels8::{Hit, Panels8};
use super::{inside, Panel, ReaderWindow};
use crate::popup::{Choice, MenuItem};
use crate::{Input, Key, Painter, TextMeasure, TextStyle};
use bo_pdfread::Annot;
use bo_render::{PathSeg, Rgba};

/// State of the comment list.
#[derive(Debug, Default)]
pub(crate) struct Comments31 {
    /// The last press was in the list: it has the arrow keys.
    keys: bool,
    /// The comment last brought into sight.
    shown: Option<Annot>,
}

/// Paints nothing: the list lays itself out while it is painted.
pub(crate) struct Nowhere;

impl Painter for Nowhere {
    fn clear(&mut self, _: Rgba) {}
    fn fill_rect(&mut self, _: f32, _: f32, _: f32, _: f32, _: Rgba) {}
    fn page(&mut self, _: usize, _: i32, _: i32) {}
    fn text(&mut self, _: &str, _: f32, _: f32, _: TextStyle, _: Rgba) {}
    fn path(&mut self, _: &[PathSeg], _: Option<Rgba>, _: Option<(Rgba, f32)>) {}
    fn push_clip(&mut self, _: f32, _: f32, _: f32, _: f32) {}
    fn pop_clip(&mut self) {}
}

impl ReaderWindow {
    /// Select comment `a` and show its place on the page.
    pub(crate) fn select_comment31(&mut self, a: &Annot) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        t.view.go_to(a.page, Some((a.rect[1] - 40.0).max(0.0)));
        let all = t.view.doc().annotations();
        self.extra.selected = all.into_iter().find(|x| x.same_comment(a));
    }

    /// The keys of the comment list.
    pub(crate) fn route_comments31(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if let Input::Press { x, y, .. } = *input {
            self.comments31.keys =
                self.panel_open() == Some(Panel::Comments) && inside(self.panel_rect, x, y);
            return None;
        }
        let typing = self.panels8.reply.is_some() || self.panels8.search_focus;
        if !self.comments31.keys || typing || self.modal_open() {
            return None;
        }
        let selected = self.extra.selected.is_some();
        match input {
            Input::Key(Key::Up, mods) if !mods.ctrl => self.panel_command8("cm.prev", m),
            Input::Key(Key::Down, mods) if !mods.ctrl => self.panel_command8("cm.next", m),
            Input::Key(Key::Enter, _) if selected => self.run_command("comment.edit", m),
            _ => return None,
        }
        Some(true)
    }

    /// Bring the selected comment's card into sight when another one was selected.
    pub(crate) fn reveal31(&mut self, r: [f32; 4], panel: Panel) {
        if panel != Panel::Comments {
            return;
        }
        let Some(a) = self.extra.selected.clone() else {
            self.comments31.shown = None;
            return;
        };
        if self
            .comments31
            .shown
            .as_ref()
            .is_some_and(|s| s.same_comment(&a))
        {
            return;
        }
        self.comments31.shown = Some(a.clone());
        self.paint_panel8(&mut Nowhere, r, panel);
        let card = self.panels8.rows.iter().find_map(|(b, h)| match h {
            Hit::Card(c) if c.same_comment(&a) => Some(*b),
            _ => None,
        });
        let Some(b) = card else { return };
        let top = r[1] + self.px(142.0 / 1.25);
        let below = b[1] + b[3] - (r[1] + r[3]);
        let by = if b[1] < top {
            b[1] - top
        } else if below > 0.0 {
            below.min(b[1] - top)
        } else {
            return;
        };
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.panel_scroll = (t.panel_scroll + by).max(0.0);
        }
    }

    /// The comment list has the arrow keys.
    pub(crate) fn comments_have_keys31(&self) -> bool {
        self.comments31.keys && self.panel_open() == Some(Panel::Comments)
    }

    /// How far the open panel scrolls.
    pub(crate) fn panel_limit31(&self) -> f32 {
        match self.r15.panel_bar30 {
            Some((b, tall)) => (tall - b[3]).max(0.0),
            None if self.panel_open() == Some(Panel::Comments) => 0.0,
            None => f32::MAX,
        }
    }

    /// Room the panel's scroll bar takes from the cards.
    pub(crate) fn bar_room31(&self) -> f32 {
        if self.r15.panel_bar30.is_some() {
            self.px(8.0)
        } else {
            0.0
        }
    }

    /// The last thing said to the selected comment.
    fn last_reply31(&self) -> Option<Annot> {
        let a = self.extra.selected.as_ref()?;
        let doc = self.view()?.doc();
        let thread = doc
            .comment_threads()
            .into_iter()
            .find(|t| t.comment.same_comment(a))?;
        thread.replies.into_iter().rfind(|r| !doc.is_state_reply(r))
    }

    /// Menu rows for the last reply.
    pub(crate) fn reply_items31(&self) -> Vec<MenuItem> {
        if self.last_reply31().is_none() {
            return Vec::new();
        }
        [
            ("comment.editReply31", "pdfComments31.editReply"),
            ("comment.deleteReply31", "pdfComments31.deleteReply"),
        ]
        .into_iter()
        .map(|(cmd, key)| MenuItem {
            label: self.t(key),
            choice: Choice::Command(cmd.to_owned()),
            checked: false,
            dim: false,
        })
        .collect()
    }

    pub(crate) fn edit_reply31(&mut self, m: &dyn TextMeasure) {
        if let Some(r) = self.last_reply31() {
            self.ask_comment_text(r, false, m);
        }
    }

    pub(crate) fn delete_reply31(&mut self) {
        let Some(r) = self.last_reply31() else { return };
        let rect = self.extra.selected.as_ref().map(|a| a.rect);
        if let Some(t) = self.tabs.get_mut(self.active) {
            if let Err(e) = t.view.doc_mut().delete_annotation(&r) {
                self.status = e;
            }
        }
        self.after_comment_change(rect, (0.0, 0.0));
    }

    /// Another document comes to the front: what was looked for in this one's comments ends
    /// (a filter on a person would hide everything there). The order stays.
    pub(crate) fn leave_comments31(&mut self) {
        let sort = self.panels8.sort;
        let (case, word) = self.find_options8();
        self.panels8 = Panels8::default();
        self.panels8.sort = sort;
        self.set_find_options8(case, word);
        self.comments31 = Comments31::default();
    }
}

#[cfg(test)]
#[path = "reader_comments31_tests.rs"]
mod tests;
