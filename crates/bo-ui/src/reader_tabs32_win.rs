//! Round 32 (a child of `reader_window`): Ctrl+Tab and Ctrl+Shift+Tab go to the next and the
//! previous document tab, the Start tab among them, as in the reference; files that come from
//! outside (another start of the app, a drop) wait for an open dialog and show their tab when
//! they are open already.
use super::{Input, ReaderWindow};
use crate::{Key, TextMeasure};
use std::path::Path;

impl ReaderWindow {
    /// The tab a Ctrl+Tab goes to: 0 the Start tab, `i + 1` document `i`.
    pub(crate) fn tab_key32(&self, input: &Input) -> Option<usize> {
        let Input::Key(Key::Tab, mods) = input else {
            return None;
        };
        if !mods.ctrl || self.tabs.is_empty() || self.busy32() {
            return None;
        }
        let n = self.tabs.len() + 1;
        let now = if self.show_start { 0 } else { self.active + 1 };
        Some((now + if mods.shift { n - 1 } else { 1 }) % n)
    }

    /// What a click on tab `k` (see [`Self::tab_key32`]) is made of; `None` for a tab without
    /// a place in the row.
    pub(crate) fn tab_clicks32(&self, k: usize) -> Option<[Input; 2]> {
        let r = match k.checked_sub(1) {
            None => self.start_tab,
            Some(i) => self.doc_tab_rects.get(i)?.0,
        };
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        let (count, shift) = (1, false);
        (r[2] > 1.0).then_some([Input::Press { x, y, count, shift }, Input::Release { x, y }])
    }

    /// Go to tab `k` without a click on it.
    pub(crate) fn show_tab32(&mut self, k: usize, m: &dyn TextMeasure) {
        match k.checked_sub(1) {
            Some(i) => {
                self.run_command(&format!("docTab18.{i}"), m);
            }
            None => {
                self.end_typed20();
                self.show_start = true;
                self.relayout(m);
            }
        }
    }

    /// A dialog is open: no other document may come to the front.
    pub(crate) fn busy32(&self) -> bool {
        self.modal_open() || self.covered24() || self.dialog_open5()
    }

    /// Show the tab of the file at `path`; false when it is not open.
    pub(crate) fn show_open32(&mut self, path: &Path) -> bool {
        let same = |p: &Path| {
            let low = |p: &Path| p.to_string_lossy().to_lowercase();
            low(p) == low(path)
        };
        let i = self
            .tabs
            .iter()
            .position(|t| t.path.as_deref().is_some_and(same));
        if let Some(i) = i {
            self.select_tab(i);
        }
        i.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ReaderWindow, Tool};
    use crate::reader_tests::{pdf, Fixed, Rec};
    use crate::{Input, Key, Mods};
    use bo_pdfread::PdfDocument;
    use std::path::{Path, PathBuf};

    fn window(names: &[&str]) -> ReaderWindow {
        let mut w = ReaderWindow::new("en-US");
        w.handle(Input::Scale(1.25), &Fixed);
        let (width, height) = (1500.0, 1100.0);
        w.handle(Input::Resize { width, height }, &Fixed);
        for n in names {
            let doc = PdfDocument::open(pdf(1), bo_pdfread::standard_fonts()).expect("pdf");
            w.open(doc, n, Some(PathBuf::from(format!("C:\\t\\{n}"))));
        }
        w.paint(&mut Rec::default());
        w
    }

    fn tab(w: &mut ReaderWindow, shift: bool) -> String {
        let mods = Mods {
            ctrl: true,
            shift,
            ..Mods::default()
        };
        w.handle(Input::Key(Key::Tab, mods), &Fixed);
        w.paint(&mut Rec::default());
        let title = w.title();
        title.split(" - ").next().unwrap_or_default().to_owned()
    }

    #[test]
    fn ctrl_tab_goes_round_the_tabs_and_start() {
        let mut w = window(&["a.pdf", "b.pdf"]);
        assert_eq!(tab(&mut w, true), "a.pdf");
        assert_eq!(tab(&mut w, false), "b.pdf");
        tab(&mut w, false);
        assert!(w.show_start, "after the last one comes Start");
        assert_eq!(tab(&mut w, false), "a.pdf");
        tab(&mut w, true);
        assert!(w.show_start);
        assert_eq!(tab(&mut w, true), "b.pdf");
        assert_eq!(w.tool, Tool::Hand);
        // Not behind a dialog.
        w.run_command("sign.ids", &Fixed);
        assert!(w.busy32());
        assert_eq!(tab(&mut w, false), "b.pdf");
    }

    #[test]
    fn a_file_that_is_open_shows_its_tab() {
        let mut w = window(&["a.pdf", "b.pdf"]);
        assert!(w.show_open32(Path::new(r"c:\T\A.pdf")));
        assert_eq!((w.active, w.tabs.len()), (0, 2));
        assert!(!w.show_open32(Path::new(r"C:\t\c.pdf")));
    }
}
