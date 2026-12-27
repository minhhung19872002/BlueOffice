//! Round 37 (a child of `ids25`): words found on a hidden layer. The reference finds them and
//! asks whether to show the layer; until then nothing is marked on the page.
use super::{check, Dlg, ReaderWindow};
use crate::reader_view::Selection;
use crate::reader_window::ReaderRequest;

/// What was answered so far.
#[derive(Default)]
pub(super) struct Veiled37 {
    /// Tab and query answered with "No".
    no: Option<(usize, String)>,
    /// The place asked about.
    at: Option<Selection>,
}

/// Layers one inside the other that a place can be hidden by.
const NESTED: usize = 16;

impl ReaderWindow {
    /// The layer that hides the characters of `s`.
    fn veil37(&mut self, s: Selection) -> Option<bo_pdfread::ObjectId> {
        let text = self.tabs.get_mut(self.active)?.view.text(s.page)?;
        let (a, b) = (s.a.min(s.b), s.a.max(s.b));
        (text.chars().get(a..=b)?.iter()).find_map(|c| c.veil)
    }

    /// The place a search went to is on a hidden layer: ask whether to show it.
    pub(crate) fn ask_veiled37(&mut self) {
        let at = self.view().and_then(crate::ReaderView::selection);
        let Some(at) = at.filter(|s| self.veil37(*s).is_some()) else {
            return;
        };
        let words = self.view().and_then(crate::ReaderView::selected_text);
        let no = (self.active, words.unwrap_or_default().to_lowercase());
        let told = !self.prefs6.prefs.ask_veiled || self.ids25.veiled37.no.as_ref() == Some(&no);
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.view.set_selection(None);
        }
        if told {
            return;
        }
        self.ids25.veiled37.at = Some(at);
        self.ids25.veiled37.no = Some(no);
        let mut f = Self::lines_form25(
            self.t("pdfVeil37.title"),
            &[self.t("pdfVeil37.ask")],
            vec![check("never", 24.0, 8.0, self.t("pdfVeil37.never"))],
            &[
                ("ok", self.t("pdfVeil37.yes")),
                ("cancel", self.t("pdfVeil37.no")),
            ],
        );
        f.default = "ok";
        self.push25(f, Dlg::Veiled37);
    }

    /// Yes shows the layer, and those around it, with the words marked. "Do not show this
    /// message again" is kept with the preferences.
    pub(super) fn answer_veiled37(&mut self, yes: bool) {
        if (self.ids25.dlg.last()).is_some_and(|(f, _)| f.pick("never") == 1) {
            self.prefs6.prefs.ask_veiled = false;
            let save = ReaderRequest::SavePreferences(self.preferences());
            self.requests.push(save);
        }
        self.pop25();
        let Some(at) = self.ids25.veiled37.at.take().filter(|_| yes) else {
            return;
        };
        self.ids25.veiled37.no = None;
        for _ in 0..NESTED {
            let Some(id) = self.veil37(at) else { break };
            if let Some(t) = self.tabs.get_mut(self.active) {
                t.view.doc_mut().show_layer(id);
                t.view.layer_shown37();
            }
        }
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.view.set_selection(Some(at));
        }
    }
}

#[cfg(test)]
#[path = "reader_find37_tests.rs"]
mod tests;
