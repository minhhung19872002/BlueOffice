//! BlueEditor's To Office: the document as an editable Word, Excel or PowerPoint file
//! (`bo_pdfconv` finds the paragraphs, tables and columns).
use crate::editor_window::EditorWindow;
use bo_pdfread::PdfDocument;

/// The document as the Office format of `cmd`: extension and file.
fn office(cmd: &str, d: &mut PdfDocument) -> Result<Vec<u8>, String> {
    let found = bo_pdfconv::analyse(d, cmd != "conv.slides", &mut |_| true)?;
    match cmd {
        "conv.excel" => bo_pdfconv::to_xlsx(&found),
        "conv.slides" => bo_pdfconv::to_pptx(&found),
        _ => bo_pdfconv::to_docx(&found),
    }
}

/// Rows, columns and texts of the document's cells.
pub(crate) fn pdf_cells(d: &mut PdfDocument) -> Result<Vec<(u32, u32, String)>, String> {
    bo_pdfconv::analyse(d, true, &mut |_| true).map(|f| bo_pdfconv::cells(&f))
}

impl EditorWindow {
    /// To Word, To Excel, To PowerPoint.
    pub(crate) fn office_out40(&mut self, cmd: &str) {
        let ext = match cmd {
            "conv.excel" => "xlsx",
            "conv.slides" => "pptx",
            _ => "docx",
        };
        let name = format!("{}.{ext}", self.doc_stem());
        let r = self.with_doc(|d| office(cmd, d));
        self.save_result(name, r);
    }
}
