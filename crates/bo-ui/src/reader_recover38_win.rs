//! Copies of changed documents that outlive a crash (round 38): what the host has to keep, the
//! question at the next start and opening a copy again.
use super::ids25::Dlg;
use super::{ReaderRequest, ReaderWindow};
use bo_pdfread::PdfDocument;
use std::path::PathBuf;

/// Names listed in the question; the others are counted.
const LISTED: usize = 6;

/// A document with changes that are in no file yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsavedDoc {
    /// The same for as long as its tab is open.
    pub key: usize,
    /// Name of its tab.
    pub name: String,
    /// Its file.
    pub path: Option<PathBuf>,
    /// Edits so far ([`PdfDocument::edit_count`]).
    pub edits: u32,
    /// Times something was taken out of it for good ([`PdfDocument::purge_count`]).
    pub purges: u32,
    /// Text on its page that is still being typed, for [`crate::PdfWindow::open_recovered`].
    pub typing: String,
}

impl ReaderWindow {
    /// Documents with unsaved changes; `typing` is still typed in the one in front.
    pub(crate) fn unsaved_docs38(&self, typing: &str) -> Vec<UnsavedDoc> {
        let all = self.tabs.iter().enumerate();
        all.filter_map(|(i, t)| {
            let typing = if i == self.active { typing } else { "" };
            (t.view.modified() || !typing.is_empty()).then(|| UnsavedDoc {
                key: t.key_base,
                name: t.name.clone(),
                path: t.path.clone(),
                edits: t.view.doc().edit_count(),
                purges: t.view.doc().purge_count(),
                typing: typing.to_owned(),
            })
        })
        .collect()
    }

    /// Whether a tab that is not in front has the file `path`.
    pub(crate) fn open_elsewhere39(&self, path: &std::path::Path) -> bool {
        let low = |p: &std::path::Path| p.to_string_lossy().to_lowercase();
        let all = self.tabs.iter().enumerate();
        all.filter(|(i, _)| *i != self.active)
            .filter_map(|(_, t)| t.path.as_deref())
            .any(|p| low(p) == low(path))
    }

    /// The document of the tab with `key`.
    pub(crate) fn document38(&self, key: usize) -> Option<&PdfDocument> {
        let t = self.tabs.iter().find(|t| t.key_base == key)?;
        Some(t.view.doc())
    }

    /// Copies of the documents `names` were left by a crash: ask what to do with them
    /// ([`ReaderRequest::Recover`]). Escape keeps them for the next start.
    pub(crate) fn offer_recovery38(&mut self, names: &[String]) {
        let mut lines = vec![self.t("pdfRecover38.kept")];
        lines.extend(names.iter().take(LISTED).map(|n| format!("•  {n}")));
        if names.len() > LISTED {
            let n = (names.len() - LISTED).to_string();
            lines.push(self.strings.fmt("pdfRecover38.more", &[("n", &n)]));
        }
        lines.push(self.t("pdfRecover38.how"));
        lines.push(self.t("pdfRecover38.holds"));
        let mut f = Self::lines_form25(
            self.t("pdfRecover38.title"),
            &lines,
            Vec::new(),
            &[
                ("ok", self.t("pdfRecover38.open")),
                ("drop", self.t("pdfRecover38.delete")),
                ("cancel", self.t("pdfRecover38.later")),
            ],
        );
        f.default = "ok";
        self.push25(f, Dlg::Recover38);
    }

    /// `doc` in place of the document in front, whose content it has.
    pub(crate) fn replace_front39(&mut self, doc: PdfDocument, name: &str, path: PathBuf) {
        let old = self.tabs.get(self.active).map(|t| t.key_base);
        self.open(doc, name, Some(path));
        self.close_key39(old);
    }

    /// Close the tab with key `old` without asking.
    pub(crate) fn close_key39(&mut self, old: Option<usize>) {
        if let Some(i) = old.and_then(|k| self.tabs.iter().position(|t| t.key_base == k)) {
            self.close_tab_now(i);
        }
    }

    /// A button of that question.
    pub(crate) fn recover38(&mut self, open: bool) {
        self.pop25();
        self.requests.push(ReaderRequest::Recover(open));
    }

    /// The document in front is a copy of a crash: in no file yet, and Save asks for a name
    /// instead of writing over the file it was made from.
    pub(crate) fn mark_recovered38(&mut self) {
        if let Some(v) = self.view_mut() {
            v.doc_mut().mark_unsaved();
            v.doc_mut().set_recovered(true);
        }
    }
}

#[cfg(test)]
#[path = "reader_recover38_tests.rs"]
mod tests;
