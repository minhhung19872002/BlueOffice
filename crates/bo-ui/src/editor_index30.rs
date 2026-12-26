//! BlueEditor round 30: File › Index › Manage Embedded Index. A search index of the open
//! document is kept in the document itself (`bo_pdfread::EmbeddedIndex`): embed, update and
//! remove, with the reference's states, measured at 125 %. Embedding saves the document, as
//! the reference does; removing waits for the next save.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, group, label, Ctl, Form, On};
use crate::editor_multi28::Dlg28;
use crate::editor_window::EditorWindow;
use crate::reader_window::ReaderRequest;
use bo_pdfread::IndexState;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

/// Pages are read for this long between two frames.
const SLICE: Duration = Duration::from_millis(40);

#[derive(Debug)]
pub(crate) struct Embed30 {
    state: IndexState,
    /// Pages read so far while the index is made.
    pages: Option<Vec<(u64, BTreeSet<String>)>>,
    /// The document's edits when reading began: a change ends it.
    edits: u32,
    status: &'static str,
    percent: Option<usize>,
}

impl Default for Embed30 {
    fn default() -> Self {
        Self {
            state: IndexState::Missing,
            pages: None,
            edits: 0,
            status: "pdfRound30.ready",
            percent: None,
        }
    }
}

impl EditorWindow {
    pub(crate) fn open_embed30(&mut self) {
        let Some(v) = self.r.view() else { return };
        self.embed30 = Embed30 {
            state: v.doc().index_state(),
            ..Embed30::default()
        };
        let f = Form::new(self.t("pdfRound30.embedded"), (768.0, 362.0), Vec::new());
        self.form8.push((f, FormWhat::D28(Dlg28::Embedded)));
        self.embed_fill30();
    }

    pub(crate) fn embed_fill30(&mut self) {
        let e = &self.embed30;
        let busy = e.pages.is_some();
        let has = e.state != IndexState::Missing;
        let on = |b: bool| if b { On::Always } else { On::Never };
        let t = |k: &str| self.t(k);
        let head = match e.state {
            _ if busy => String::new(),
            IndexState::Missing => t("pdfRound30.noIndex"),
            IndexState::Valid => t("pdfRound30.validIndex"),
            IndexState::Outdated => t("pdfRound30.oldIndex"),
        };
        let right = |x: f32, y: f32, text: String| Ctl::Label {
            x,
            y,
            text,
            right: true,
            on: On::Always,
        };
        let done = e.percent.map_or_else(String::new, |p| format!("{p} %"));
        let b = |id, x: f32, y: f32, w: f32, key: &str, o: bool| {
            button(id, [x, y, w, 41.0], t(key), on(o))
        };
        let c = vec![
            label(22.0, 73.0, head),
            group(String::new(), [22.0, 107.0, 527.0, 152.0]),
            right(142.0, 141.0, t("pdfRound30.status")),
            label(149.0, 141.0, t(e.status)),
            right(142.0, 178.0, t("pdfRound30.progress")),
            label(149.0, 178.0, done),
            Ctl::Progress {
                r: [49.0, 215.0, 472.0, 23.0],
                done: e.percent.unwrap_or(0) as f32 / 100.0,
            },
            b(
                "embed30",
                562.0,
                108.0,
                181.0,
                "pdfRound30.embed",
                !has && !busy,
            ),
            b(
                "remove30",
                562.0,
                171.0,
                181.0,
                "pdfRound30.remove",
                has && !busy,
            ),
            b(
                "update30",
                562.0,
                233.0,
                181.0,
                "pdfRound30.update",
                has && !busy,
            ),
            b("stop30", 212.0, 306.0, 141.0, "pdfRound28.stop", busy),
            b("cancel", 409.0, 306.0, 141.0, "pdfReader.ok", !busy),
        ];
        if let Some((f, FormWhat::D28(Dlg28::Embedded))) = self.form8.last_mut() {
            f.ctls = c;
            f.default = if has || busy { "cancel" } else { "embed30" };
        }
    }

    pub(crate) fn embed_button30(&mut self, id: &str) -> bool {
        match id {
            "embed30" | "update30" => {
                self.embed30.pages = Some(Vec::new());
                self.embed30.edits = self.r.view().map_or(0, |v| v.doc().edit_count());
                self.embed30.status = "pdfRound30.reading";
                self.embed30.percent = Some(0);
            }
            "stop30" => {
                self.embed30.pages = None;
                self.embed30.status = "pdfRound28.stopped";
                self.embed30.percent = None;
            }
            "remove30" => {
                let gone = self
                    .r
                    .view_mut()
                    .is_some_and(|v| v.doc_mut().remove_index());
                if gone {
                    self.r.document_changed();
                    self.embed30 = Embed30::default();
                    self.embed_fill30();
                    self.show_notice30(self.t("pdfRound30.removed"));
                    return true;
                }
            }
            "cancel" => {
                self.form8.pop();
                return true;
            }
            _ => {}
        }
        self.embed_fill30();
        true
    }

    /// Another document comes to the front (round 33): the index is for the one before.
    pub(crate) fn stop_embed33(&mut self) {
        if self.embed30.pages.is_some() {
            self.embed_button30("stop30");
        }
    }

    /// Read more pages; the last one writes the index and saves.
    pub(crate) fn embed_tick30(&mut self) -> bool {
        let Some(mut pages) = self.embed30.pages.take() else {
            return false;
        };
        let edits = self.embed30.edits;
        let Some(v) = self.r.view_mut().filter(|v| v.doc().edit_count() == edits) else {
            self.embed_button30("stop30");
            return true;
        };
        let (t0, n) = (Instant::now(), v.page_count());
        while pages.len() < n {
            let i = pages.len();
            pages.push((v.doc().page_mark(i), v.page_words30(i)));
            if t0.elapsed() > SLICE {
                break;
            }
        }
        if pages.len() < n {
            self.embed30.percent = Some(pages.len() * 100 / n);
            self.embed30.pages = Some(pages);
        } else {
            match v.doc_mut().embed_index(&pages) {
                Ok(()) => {
                    self.embed30.state = v.doc().index_state();
                    self.embed30.status = "pdfRound30.done";
                    self.embed30.percent = Some(100);
                    self.r.document_changed();
                    self.push(ReaderRequest::Save);
                }
                Err(e) => {
                    self.set_status(&e);
                    self.embed_button30("stop30");
                }
            }
        }
        self.embed_fill30();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor_tests::{window, Fixed};
    use crate::Input;

    #[test]
    fn an_index_is_embedded_used_by_the_search_and_removed() {
        let mut w = window(12);
        w.backstage_command("index30.open");
        let on = |w: &EditorWindow, id: &str| {
            let (f, _) = w.form8.last().expect("dialog");
            f.ctls.iter().any(
                |c| matches!(c, Ctl::Button { id: b, on, .. } if *b == id && *on == On::Always),
            )
        };
        assert!(on(&w, "embed30") && !on(&w, "remove30") && !on(&w, "stop30"));
        w.embed_button30("embed30");
        assert!(on(&w, "stop30") && !on(&w, "cancel"));
        for _ in 0..500 {
            w.handle(Input::Tick, &Fixed);
            if w.embed30.pages.is_none() {
                break;
            }
        }
        assert_eq!(w.embed30.state, IndexState::Valid);
        assert!(w.take_requests().contains(&ReaderRequest::Save));
        assert!(on(&w, "remove30") && on(&w, "update30") && !on(&w, "embed30"));
        w.embed_button30("cancel");
        // The same places with and without it, and only the page with the words is read.
        let v = w.r.view_mut().expect("view");
        assert_eq!(v.find("page 7", false, false), 1);
        assert_eq!(v.pages_read30(), 1);
        assert!(v.find("page", false, false) >= 12);
        w.backstage_command("index30.open");
        w.embed_button30("remove30");
        assert_eq!(w.embed30.state, IndexState::Missing);
        let v = w.r.view_mut().expect("view");
        assert_eq!(v.find("page 7", false, false), 1);
        assert_eq!(v.pages_read30(), 12);
    }
}
