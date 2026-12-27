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

#[cfg(test)]
mod tests {
    use super::*;
    use bo_engine::SheetEngine;
    use bo_ui::{Input, Key, Mods, Request, SheetView, SheetWindow, TextMeasure, TextStyle};

    struct Fixed;
    impl TextMeasure for Fixed {
        fn measure(&self, text: &str, style: TextStyle) -> (f32, f32) {
            #[allow(clippy::cast_precision_loss)]
            let n = text.chars().count() as f32;
            (n * style.size * 0.5, style.size * 1.33)
        }
    }

    fn window(cells: &[(u32, u32, &str)]) -> SheetWindow {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").expect("workbook");
        for (r, c, text) in cells {
            e.set_input(0, *r, *c, text).expect("input");
        }
        SheetWindow::new(SheetView::new(e), "en-US", "Book1.xlsx")
    }

    fn copy(w: &mut SheetWindow, to: (u32, u32)) {
        w.view_mut().select((0, 0), to, (0, 0));
        let ctrl = Mods {
            ctrl: true,
            ..Mods::default()
        };
        w.handle(Input::Key(Key::Letter('c'), ctrl), &Fixed);
        for r in w.take_requests() {
            if let Request::SetClipboard {
                text,
                html,
                internal,
            } = r
            {
                set_cells(&text, &html, &internal);
            }
        }
    }

    fn paste(w: &mut SheetWindow, at: (u32, u32)) {
        w.view_mut().select(at, at, at);
        let (cells, there) = read_cells();
        w.paste_forms(
            cells.as_deref(),
            there.xml.as_deref(),
            there.html.as_deref(),
            there.text,
        );
    }

    fn input(w: &SheetWindow, r: u32, c: u32) -> String {
        let cell = w.view().engine().cell(0, r, c);
        cell.map(|c| c.input).unwrap_or_default()
    }

    /// Only on build machines: it replaces what the clipboard holds.
    #[test]
    fn cells_go_through_the_clipboard_of_the_system() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let mut a = window(&[(0, 0, "2"), (0, 1, "=A1*3")]);
        let mut b = window(&[]);
        copy(&mut a, (0, 1));
        paste(&mut b, (3, 3));
        assert_eq!(input(&b, 3, 4), "=D4*3");
        // Other programs find a table and its text.
        let (_, there) = read_cells();
        assert_eq!(there.text.as_deref(), Some("2\t6\r\n"));
        assert!(there.html.is_some_and(|h| h.contains("<table")));
        // A later copy takes the place of the first in both windows.
        let mut c = window(&[(0, 0, "new")]);
        copy(&mut c, (0, 0));
        paste(&mut a, (5, 0));
        paste(&mut b, (5, 0));
        assert_eq!(
            (input(&a, 5, 0), input(&b, 5, 0)),
            ("new".into(), "new".into())
        );
        // The table and the text of another program.
        set_cells("7\t8", "<table><tr><td>7</td><td>8</td></tr></table>", "");
        paste(&mut b, (7, 0));
        assert_eq!(input(&b, 7, 1), "8");
        set_cells("9\t10", "", "");
        paste(&mut b, (8, 0));
        assert_eq!(input(&b, 8, 1), "10");
    }
}
