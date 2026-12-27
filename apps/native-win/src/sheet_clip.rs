//! BlueSheet's cells on the system clipboard.

/// Cells of BlueSheet on the clipboard, the same in the web version (`CLIP_MIME.sheet`).
const CELLS: &str = "application/x-blueoffice-cells+json";

/// Put cells on the clipboard: text, a table, and the form other windows read.
pub fn set_cells(text: &str, html: &str, cells: &str) {
    let table = html
        .find("<table")
        .zip(html.rfind("</table>"))
        .and_then(|(a, b)| html.get(a..b + "</table>".len()));
    // Spreadsheets read the `x:` attributes of a page that declares them.
    let page = table.map(|t| {
        format!(
            "<html xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><body>\
             <!--StartFragment-->{t}<!--EndFragment--></body></html>"
        )
    });
    let mut forms = bo_clipboard::Forms {
        text: Some(text.to_owned()),
        html: page,
        ..bo_clipboard::Forms::default()
    };
    if !cells.is_empty() {
        forms.own.push((CELLS.to_owned(), cells.to_owned()));
    }
    if bo_clipboard::write(&forms) == Err(bo_clipboard::Error::Refused) {
        // Too much for the system: the text at least.
        let _ = bo_clipboard::write(&bo_clipboard::Forms {
            text: forms.text,
            ..bo_clipboard::Forms::default()
        });
    }
}

/// What is on the clipboard and the cells of BlueSheet in it.
pub fn read_cells() -> (Option<String>, bo_clipboard::Forms) {
    let mut forms = bo_clipboard::read(&[CELLS]).unwrap_or_default();
    (forms.own.pop().map(|(_, cells)| cells), forms)
}
