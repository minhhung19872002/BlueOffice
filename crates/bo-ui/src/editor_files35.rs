//! Attachments panel of `BlueEditor` (round 35): describe the selected file, or take it out.
use crate::editor_tools::ToolAsk;
use crate::editor_window::EditorWindow;
use bo_pdfread::Attachment;

impl EditorWindow {
    fn attachment35(&self) -> Option<Attachment> {
        let i = self.r.attachment_picked35()?;
        self.view()?.doc().attachments().into_iter().nth(i)
    }

    /// `att.describe` and `att.delete`; false when `cmd` is another command.
    pub(crate) fn files35_command(&mut self, cmd: &str) -> bool {
        if !matches!(cmd, "att.describe" | "att.delete") {
            return false;
        }
        let Some(a) = self.attachment35() else {
            return true;
        };
        if cmd == "att.describe" {
            let fields = vec![(self.t("pdfPanels.description"), a.description)];
            self.tools_dialog(ToolAsk::Describe, "pdfPanels.describe", fields);
            return true;
        }
        match self.doc_edit(|d| d.remove_attachment(&a)) {
            Ok(()) => {
                self.r.drop_attachment35();
                self.after_doc_edit();
            }
            Err(e) => self.set_status(&e),
        }
        true
    }

    /// The answer of the description dialog.
    pub(crate) fn described35(&mut self, note: &str) {
        let Some(a) = self.attachment35() else {
            return;
        };
        match self.doc_edit(|d| d.describe_attachment(&a, note)) {
            Ok(()) => self.after_doc_edit(),
            Err(e) => self.set_status(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_tests::{window, Fixed};
    use crate::reader_window::comments31::Nowhere;
    use crate::reader_window::Panel;
    use crate::Input;

    #[test]
    fn a_new_document_is_saved_under_its_own_name() {
        let mut w = window(1);
        for (name, file) in [
            ("Combined.pdf", "Combined.pdf"),
            ("Price: 5/6.PDF", "Price_ 5_6.pdf"),
            ("Hoá đơn", "Hoá đơn.pdf"),
            ("", "document.pdf"),
        ] {
            let doc = bo_pdfread::PdfDocument::open(
                crate::editor_actions::blank_pdf(),
                bo_pdfread::standard_fonts(),
            );
            w.open(doc.expect("pdf"), name, None);
            assert_eq!(crate::PdfWindow::new_name(&w), file);
        }
    }

    #[test]
    fn the_selected_file_is_described_and_deleted() {
        let mut w = window(1);
        let file = ("a.txt".to_owned(), b"text".to_vec(), String::new());
        w.doc_edit(|d| d.embed_files(&[file])).expect("file");
        w.after_doc_edit();
        w.run("nav.attachments", &Fixed);
        assert_eq!(w.r.panel(), Some(Panel::Attachments));
        w.paint(&mut Nowhere);
        // Nothing is selected: nothing happens.
        w.run("att.delete", &Fixed);
        let b = w.r.attachment_row35(0).expect("row");
        let (x, y) = (b[0] + 20.0, b[1] + b[3] / 2.0);
        let (count, shift) = (1, false);
        w.handle(Input::Press { x, y, count, shift }, &Fixed);
        w.handle(Input::Release { x, y }, &Fixed);
        w.run("att.describe", &Fixed);
        assert!(w.dialog2.take().is_some());
        w.described35("Terms");
        let list = |w: &crate::EditorWindow| w.view().expect("view").doc().attachments();
        assert_eq!(list(&w)[0].description, "Terms");
        w.run("att.delete", &Fixed);
        assert_eq!(list(&w).len(), 0);
        w.undo(true);
        assert_eq!(list(&w).len(), 1);
    }
}
