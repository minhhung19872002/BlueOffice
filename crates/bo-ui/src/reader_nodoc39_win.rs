//! Round 39: what works while no document is open, in both apps as in their references. Some
//! commands need none; others ask for the document first and then go on with it. The menus open
//! with only such rows usable.
use super::{ReaderRequest, ReaderWindow};
use crate::popup::Choice;
use crate::TextMeasure;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Buttons whose menu opens without a document, with the rows that need one greyed.
const MENUS: [&str; 15] = [
    "menu.viewSetting",
    "form.toSheet",
    "form.toSheetMenu",
    "org.watermark",
    "org.background",
    "org.headerFooter",
    "org.bates",
    "prot.redactMenu",
    "prot.protRedactMenu",
    "prot.secureMenu",
    "prot.restrictMenu",
    "prot.settingsMenu",
    "prot.sensMenu",
    "prot.signMenu",
    "prot.sign",
];
/// Commands that need no document.
const FREE: [&str; 7] = [
    "cm.calculator",
    "form.combine24",
    "prot.policies",
    "share.tracker",
    "sign.ids",
    "sign.trusted",
    "sub24.status",
];
/// Commands that ask for the document.
const FIRST: [&str; 4] = [
    "comment.searchHighlight",
    "org.interleave",
    "prot.searchRedact",
    "view.compare",
];
/// The document a command waits for has this long to open: it may ask for a password.
const PATIENCE: Duration = Duration::from_secs(180);
const PURPOSE: &str = "first39";

/// A command waiting for its document.
#[derive(Default)]
pub(crate) struct First39 {
    asked: Option<String>,
    opening: Option<(String, PathBuf, Instant)>,
}

impl ReaderWindow {
    fn asks39(&self, cmd: &str) -> bool {
        FIRST.contains(&cmd)
            || cmd.starts_with("org8.add.")
            || cmd.starts_with("org8.remove.")
            // BlueReader joins reviews and does not start them.
            || (cmd == "share.sharedReview" && self.profile.is_some())
    }

    /// Nothing is open and `id` works all the same.
    pub(super) fn free39(&self, id: &str) -> bool {
        self.tabs.is_empty() && (MENUS.contains(&id) || FREE.contains(&id) || self.asks39(id))
    }

    /// Without a document: grey the rows of the menu just opened that need one.
    pub(super) fn dim_rows39(&mut self) {
        let Some((mut menu, id)) = self.menu.take() else {
            return;
        };
        if self.tabs.is_empty() && MENUS.contains(&id) {
            menu.dim_where(|c| {
                !matches!(c, Choice::Command(c) if FREE.contains(&c.as_str()) || self.asks39(c))
            });
        }
        self.menu = Some((menu, id));
    }

    /// `cmd` needs a document and none is open: ask for one; true when it does.
    pub(super) fn open_first39(&mut self, cmd: &str) -> bool {
        if !self.tabs.is_empty() || !self.asks39(cmd) {
            return false;
        }
        self.first39.asked = Some(cmd.to_owned());
        self.first39.opening = None;
        self.requests.push(ReaderRequest::PickFile {
            purpose: PURPOSE.into(),
            filters: vec![("PDF (*.pdf)".into(), "*.pdf".into())],
        });
        true
    }

    pub(super) fn first39_picked(&mut self, purpose: &str, path: &Path) -> bool {
        if purpose != PURPOSE {
            return false;
        }
        if let Some(cmd) = self.first39.asked.take() {
            self.first39.opening = Some((cmd, path.to_path_buf(), Instant::now()));
            self.requests.push(ReaderRequest::OpenWithPassword {
                path: path.to_path_buf(),
                password: String::new(),
            });
        }
        true
    }

    /// The document is there: go on with the command that asked for it (on each tick).
    pub(super) fn tick_first39(&mut self, m: &dyn TextMeasure) -> bool {
        let Some((_, path, since)) = &self.first39.opening else {
            return false;
        };
        let here = self.showing_doc() && self.path() == Some(path.as_path());
        if !here && since.elapsed() < PATIENCE && self.tabs.is_empty() {
            return false;
        }
        if here && self.busy32() {
            return false;
        }
        let Some((cmd, ..)) = self.first39.opening.take() else {
            return false;
        };
        if here && self.enabled(&cmd) {
            self.command(&cmd, m);
        }
        here
    }
}

#[cfg(test)]
#[path = "reader_nodoc39_tests.rs"]
mod tests;
