//! Pages dragged between open documents (Organize, round 5): pages dropped on another document's
//! tab are copied to its end, one undo step of that document. Copy, Cut and Paste of pages are
//! in `editor_marks27.rs`.
use crate::editor_window::EditorWindow;
use bo_pdfread::SaveOptions;

impl EditorWindow {
    /// Copy the selected pages to the end of document tab `tab`.
    pub(crate) fn copy_pages_to_tab(&mut self, tab: usize) {
        let pages = self.selected_pages();
        let Some(v) = self.r.view() else { return };
        let bytes = match v.doc().extract_pages(&pages, SaveOptions::default()) {
            Ok(b) => b,
            Err(e) => {
                self.r.set_status(&e);
                return;
            }
        };
        let name = self.r.tab_name(tab).unwrap_or_default().to_owned();
        let Some(other) = self.r.tab_view_mut(tab) else {
            return;
        };
        match other.doc_mut().append_pdf(&bytes) {
            Ok(n) => {
                other.document_changed();
                let msg = format!("{name}: +{n}");
                self.r.set_status(&msg);
            }
            Err(e) => self.r.set_status(&e),
        }
    }
}
