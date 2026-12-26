//! Print dialog of BlueReader / BlueEditor, round 31: the dialog opens before the printer
//! drivers have answered. While the chosen printer is being asked for its paper, Properties
//! and OK are greyed and the paper size reads as pending; Cancel, the other settings and
//! another printer stay usable. A printer that gives no answer is told, and the dialog goes on
//! with Letter paper as it does for a printer without a known paper.
use super::{Paper, Part, PrintDialog, TEXT};
use crate::{Painter, Strings};

/// What is known of a printer's paper.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PaperAnswer {
    /// Nothing asked: the host does not know printers' papers.
    #[default]
    Unasked,
    /// The driver has been asked and has not answered yet.
    Asking,
    /// The driver's paper.
    Known(Paper),
    /// The driver failed or took too long.
    Silent,
}

impl PrintDialog {
    /// The answer of printer `name`; a printer that is not in the list is ignored.
    pub fn set_answer(&mut self, name: &str, answer: PaperAnswer) {
        if let Some(i) = self.printers.iter().position(|p| p == name) {
            if self.answers.len() <= i {
                self.answers.resize(i + 1, PaperAnswer::Unasked);
            }
            let news = std::mem::replace(&mut self.answers[i], answer) != answer;
            if news && i == self.printer {
                self.printer_known33();
            }
        }
    }

    /// What is known of the chosen printer.
    pub fn answer(&self) -> PaperAnswer {
        self.answers.get(self.printer).copied().unwrap_or_default()
    }

    /// The host asks the drivers and has not asked the chosen printer's yet.
    pub(crate) fn wants_paper31(&self) -> bool {
        !self.answers.is_empty() && self.answer() == PaperAnswer::Unasked
    }

    /// The chosen printer is still being asked: OK and Properties wait for it.
    pub(super) fn waiting31(&self) -> bool {
        self.answer() == PaperAnswer::Asking
    }

    /// The driver's paper of the chosen printer.
    pub(super) fn known_paper31(&self) -> Option<Paper> {
        match self.answer() {
            PaperAnswer::Known(p) => Some(p),
            _ => None,
        }
    }

    /// Properties and OK, grey while the printer is asked, and what is wrong with it beside
    /// them.
    pub(super) fn paint_waiting31(&self, p: &mut dyn Painter, s: &Strings) {
        let off = self.waiting31();
        if off {
            self.button_off(p, Part::Properties, s.get("pdfPrint.properties"));
            self.button_off(p, Part::Ok, s.get("pdfPrint.ok"));
        } else {
            self.button(p, Part::Properties, s.get("pdfPrint.properties"), false);
            self.button(p, Part::Ok, s.get("pdfPrint.ok"), true);
        }
        let key = match self.answer() {
            PaperAnswer::Asking => "pdfRound31.printerAsking",
            PaperAnswer::Silent => "pdfRound31.printerSilent",
            _ => return,
        };
        let r = self.rect(Part::PageSetting);
        self.text_in(p, s.get(key), r, r[2] + self.px(16.0), TEXT);
    }
}

#[cfg(test)]
#[path = "reader_print31_tests.rs"]
mod tests;
