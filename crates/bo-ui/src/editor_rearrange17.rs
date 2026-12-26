//! Organize › Rearrange (BlueEditor round 17), as the reference editor's: a question ("Pages
//! will be rearranged by bookmark order…", with "Don't ask again"), then the pages in the order
//! of the bookmarks as one undo step ([`bo_pdfread::PdfDocument::rearrange_by_bookmarks`]). The
//! command is grey when no bookmark points to a page. Positions are the reference's at 125 %.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, label, Form, On, Val};
use crate::editor_window::EditorWindow;

/// Whether the document at an edit count has page bookmarks (read once per change).
#[derive(Debug, Clone, Default)]
pub(crate) struct Marks17 {
    key: Option<(usize, usize, u32)>,
    has: bool,
}

impl EditorWindow {
    /// Rearrange has bookmarks to go by.
    pub(crate) fn rearrange17_on(&mut self) -> bool {
        let tab = self.r.key_base().unwrap_or_default();
        let Some(v) = self.r.view() else {
            return false;
        };
        let doc = v.doc();
        let key = Some((tab, doc.page_count(), doc.edit_count()));
        if self.marks17.key != key {
            self.marks17 = Marks17 {
                key,
                has: doc.has_page_bookmarks(),
            };
        }
        self.marks17.has
    }

    /// The question, or the change at once after "Don't ask again".
    pub(crate) fn open_rearrange17(&mut self) {
        if !self.rearrange17_on() {
            return;
        }
        if !self.r.ask_rearrange() {
            self.rearrange17();
            return;
        }
        let t = |k: &str| self.t(k);
        let c = vec![
            label(25.0, 83.0, t("pdfEditor17.rearrangeQ")),
            check("again", 25.0, 138.0, t("pdfEditor17.dontAsk")),
            button(
                "ok",
                [365.0, 159.0, 91.0, 28.0],
                t("pdfEditor.yes"),
                On::Always,
            ),
            button(
                "cancel",
                [465.0, 159.0, 91.0, 28.0],
                t("pdfEditor.no"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor17.rearrangeTitle"), (578.0, 204.0), c)
            .with("again", Val::Pick(0));
        self.form8.push((f, FormWhat::Rearrange17));
    }

    /// Yes.
    pub(crate) fn rearrange17_ok(&mut self, f: &Form) {
        if f.pick("again") == 1 {
            let save = self.r.stop_asking_rearrange();
            self.push(save);
        }
        self.rearrange17();
    }

    fn rearrange17(&mut self) {
        let mut moved = false;
        let r = self.doc_edit(|d| d.rearrange_by_bookmarks().map(|m| moved = m));
        match r {
            Ok(()) if moved => {
                self.after_doc_edit();
                self.org.select_range(0, 0);
            }
            Ok(()) => self.set_status(&self.t("pdfEditor17.inOrder")),
            Err(e) => self.set_status(&e),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::editor_tests::{key, window, Fixed, Rec};
    use crate::reader_window::ReaderRequest;
    use crate::{EditorWindow, Key};
    use bo_pdfread::{LinkTarget, OutlineItem};

    fn mark(page: usize) -> OutlineItem {
        OutlineItem {
            title: format!("to {page}"),
            target: Some(LinkTarget::Page {
                index: page,
                top: None,
            }),
            open: true,
            ..OutlineItem::default()
        }
    }

    fn page_texts(w: &mut EditorWindow) -> Vec<String> {
        let d = w.view_mut().expect("view").doc_mut();
        (0..d.page_count())
            .map(|i| {
                let p = d
                    .render(i, bo_pdfread::RenderOptions::default())
                    .expect("page");
                p.chars.iter().map(|c| c.text.as_str()).collect()
            })
            .collect()
    }

    /// Four pages, bookmarks to the third and the second.
    fn marked() -> EditorWindow {
        let mut w = window(4);
        w.run("tab.organize", &Fixed);
        let d = w.view_mut().expect("view").doc_mut();
        d.set_outline(&[mark(2), mark(1)]).expect("bookmarks");
        w
    }

    #[test]
    fn grey_without_bookmarks() {
        let mut w = window(3);
        w.paint(&mut Rec::default());
        assert!(!w.rearrange17_on());
        w.run("org.rearrange", &Fixed);
        assert!(w.form8.is_empty());
    }

    #[test]
    fn asks_then_reorders_in_one_step() {
        let mut w = marked();
        let before = page_texts(&mut w);
        w.run("org.rearrange", &Fixed);
        let mut rec = Rec::default();
        w.paint(&mut rec);
        for l in ["Rearrange Pages", "Don't ask again", "Yes", "No"] {
            assert!(rec.texts.iter().any(|t| t == l), "{l}: {:?}", rec.texts);
        }
        // Esc is No.
        key(&mut w, Key::Escape, false, false);
        assert!(w.form8.is_empty());
        assert_eq!(page_texts(&mut w), before);
        // Yes.
        w.run("org.rearrange", &Fixed);
        key(&mut w, Key::Enter, false, false);
        assert!(w.form8.is_empty());
        let want: Vec<String> = [2, 3, 1, 0].iter().map(|&i| before[i].clone()).collect();
        assert_eq!(page_texts(&mut w), want);
        w.run("edit.undo", &Fixed);
        assert_eq!(page_texts(&mut w), before);
        // It asks again unless told not to.
        w.run("org.rearrange", &Fixed);
        w.form8
            .last_mut()
            .expect("asks")
            .0
            .set("again", crate::editor_form8::Val::Pick(1));
        w.take_requests();
        key(&mut w, Key::Enter, false, false);
        assert!(w.take_requests().iter().any(
            |r| matches!(r, ReaderRequest::SavePreferences(t) if t.contains("askRearrange=0"))
        ));
        w.run("edit.undo", &Fixed);
        w.run("org.rearrange", &Fixed);
        assert!(w.form8.is_empty());
        assert_eq!(page_texts(&mut w), want);
    }
}
