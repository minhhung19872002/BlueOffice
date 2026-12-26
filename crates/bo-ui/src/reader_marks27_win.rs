//! Bookmarks of both PDF windows (a child of `reader_window`): titles in their own colour and
//! style (ISO 32000-2 §12.3.3 `/C`, `/F`), long titles wrapped, and, in BlueEditor, the look
//! new bookmarks get, export and import (XML) and what the Properties dialog changes.
use super::marks9::parent_of;
use super::{ReaderRequest, ReaderWindow};
use crate::{Painter, TextStyle};
use bo_pdfread::{FieldActionKind, OutlineItem};
use bo_render::Rgba;

/// The host's file for Import Bookmarks.
pub(crate) const PICK27: &str = "bookmarks27";
/// Most lines of a wrapped title.
const LINES: usize = 8;

/// Colour, bold and italic of a bookmark.
pub(crate) type Look27 = (Option<[f32; 3]>, bool, bool);

/// The action a bookmark gets with its look.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Action27 {
    /// As it is.
    Keep,
    /// Nothing happens when it is clicked.
    Clear,
    Set(FieldActionKind),
}

/// State of this module.
#[derive(Debug, Default)]
pub(crate) struct Marks27 {
    /// Long titles take several lines.
    wrap: bool,
    /// Words the panel showed without knowing their width.
    unknown: Vec<(String, TextStyle)>,
    /// The look new bookmarks get.
    pub(super) look: Look27,
}

/// The same titles in the same places; where they lead and how they look may differ.
pub(super) fn same_tree(a: &[OutlineItem], b: &[OutlineItem]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.title == y.title && same_tree(&x.children, &y.children))
}

impl ReaderWindow {
    pub(super) fn wrapped27(&self) -> bool {
        self.marks27.wrap
    }

    /// `title` in lines of `room` device px: one line unless titles wrap.
    pub(super) fn title_lines27(&mut self, title: &str, st: TextStyle, room: f32) -> Vec<String> {
        if !self.marks27.wrap {
            return vec![title.to_owned()];
        }
        let mut lines: Vec<String> = Vec::new();
        let mut line = String::new();
        let mut used = 0.0;
        let space = st.size * 0.27;
        for word in title.split(' ') {
            let known = (word.to_owned(), (st.size * 100.0) as u32, st.bold);
            if !self.widths.contains_key(&known) {
                self.marks27.unknown.push((word.to_owned(), st));
            }
            let w = self.width_of(word, st);
            if !line.is_empty() && used + space + w > room && lines.len() + 1 < LINES {
                lines.push(std::mem::take(&mut line));
                used = 0.0;
            }
            if !line.is_empty() {
                line.push(' ');
                used += space;
            }
            line.push_str(word);
            used += w;
        }
        lines.push(line);
        lines
    }

    /// Width of a title's line.
    pub(super) fn title_w27(&mut self, line: &str, st: TextStyle) -> f32 {
        let known = (line.to_owned(), (st.size * 100.0) as u32, st.bold);
        if !self.widths.contains_key(&known) {
            self.marks27.unknown.push((line.to_owned(), st));
        }
        self.width_of(line, st)
    }

    /// Long titles are broken into lines.
    pub(crate) fn wraps31(&self) -> bool {
        self.marks27.wrap
    }

    /// Width of a title drawn or about to be.
    pub(crate) fn title_w31(&mut self, title: &str, st: TextStyle) -> f32 {
        self.title_w27(title, st)
    }

    /// Measure the words the panel asked for; true when it must be drawn again.
    pub(super) fn measure_marks27(&mut self, m: &dyn crate::TextMeasure) -> bool {
        let list = std::mem::take(&mut self.marks27.unknown);
        for (word, st) in &list {
            // Bold titles are drawn at weight 700, wider than the bold of the interface.
            let f = crate::Font {
                family: "",
                size: st.size,
                weight: if st.bold { 700 } else { 400 },
                italic: false,
                underline: false,
            };
            let key = (word.clone(), (st.size * 100.0) as u32, st.bold);
            self.widths.insert(key, m.measure_font(word, &f).0);
        }
        !list.is_empty()
    }

    /// One line of a bookmark's title.
    pub(super) fn paint_title27(
        p: &mut dyn Painter,
        text: &str,
        (x, y): (f32, f32),
        st: TextStyle,
        (color, bold, italic): Look27,
        chosen: bool,
    ) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ink = if chosen {
            super::WHITE
        } else {
            color.map_or(super::TEXT, |c| {
                let v = |k: usize| (c[k].clamp(0.0, 1.0) * 255.0).round() as u8;
                Rgba(v(0), v(1), v(2), 255)
            })
        };
        if bold || italic {
            let f = crate::Font {
                family: "",
                size: st.size,
                weight: if bold { 700 } else { 400 },
                italic,
                underline: false,
            };
            p.text_font(text, x, y, &f, ink);
        } else {
            p.text(text, x, y, st, ink);
        }
    }

    /// The selected bookmark: its path and what it is.
    pub(crate) fn bookmark27(&self) -> Option<(Vec<usize>, OutlineItem)> {
        let path = self.selected_outline.clone()?;
        let mut items = self.outline9();
        let (list, i) = parent_of(&mut items, &path)?;
        let item = list[i].clone();
        Some((path, item))
    }

    /// Give the bookmark at `path` another look and action (one undo step).
    pub(crate) fn change_bookmark27(&mut self, path: &[usize], look: Look27, action: &Action27) {
        let mut items = self.outline9();
        let Some((list, i)) = parent_of(&mut items, path) else {
            return;
        };
        let same = (list[i].color, list[i].bold, list[i].italic) == look;
        if same && *action == Action27::Keep {
            return;
        }
        (list[i].color, list[i].bold, list[i].italic) = look;
        let id = list[i].id;
        if let Some(d) = self.view_mut().map(super::ReaderView::doc_mut) {
            d.begin_group("bookmarks");
        }
        self.write_outline9(&items, Some(path.to_vec()));
        let r = self.view_mut().map(|v| {
            let d = v.doc_mut();
            let r = match (action, id) {
                (Action27::Clear, Some(id)) => d.set_outline_action(id, None),
                (Action27::Set(a), Some(id)) => d.set_outline_action(id, Some(a)),
                _ => Ok(()),
            };
            d.end_group();
            r
        });
        if let Some(Err(e)) = r {
            self.status = e;
        }
        self.reread27(Some(path.to_vec()));
    }

    /// Select the bookmark at `path`.
    pub(crate) fn select_bookmark27(&mut self, path: &[usize]) {
        self.selected_outline = Some(path.to_vec());
    }

    /// The outline changed in the document: show it, the open branches as they were.
    fn reread27(&mut self, select: Option<Vec<usize>>) {
        let open = self.tabs.get(self.active).map(|t| t.expanded.clone());
        self.document_changed();
        if let (Some(t), Some(open)) = (self.tabs.get_mut(self.active), open) {
            t.expanded = open;
        }
        self.selected_outline = select;
    }

    /// Commands of this module; `true` when handled.
    pub(super) fn marks_command27(&mut self, cmd: &str) -> bool {
        match cmd {
            "bm27.wrap" => self.marks27.wrap = !self.marks27.wrap,
            "bm27.newLook" => {
                if let Some((_, b)) = self.bookmark27() {
                    self.marks27.look = (b.color, b.bold, b.italic);
                    self.status = self.t("pdfRound27.lookKept");
                }
            }
            "bm27.exportAll" | "bm27.export" => {
                let items = if cmd == "bm27.export" {
                    self.bookmark27().map(|b| vec![b.1]).unwrap_or_default()
                } else {
                    self.outline9()
                };
                let Some(t) = self.tabs.get(self.active) else {
                    return true;
                };
                if items.is_empty() {
                    self.status = self.t("pdfRound27.noBookmarks");
                    return true;
                }
                let stem = t.name.strip_suffix(".pdf").unwrap_or(&t.name);
                self.requests.push(ReaderRequest::SaveBytes {
                    name: format!("{stem}_bkm.xml"),
                    bytes: t.view.doc().export_bookmarks(&items).into_bytes(),
                });
            }
            "bm27.import" => self.requests.push(ReaderRequest::PickFile {
                purpose: PICK27.into(),
                filters: vec![("XML (*.xml)".into(), "*.xml".into())],
            }),
            // Dialogs of BlueEditor.
            "bm27.properties" | "bm27.contents" if self.profile.is_some() => {
                self.requests.push(ReaderRequest::Command(cmd.to_owned()));
            }
            _ => return false,
        }
        true
    }

    /// Show the Bookmarks panel (tests).
    #[cfg(test)]
    pub(crate) fn show_bookmarks27(&mut self) {
        self.set_panel(Some(super::Panel::Bookmarks));
    }

    /// Heights of the panel's rows (tests).
    #[cfg(test)]
    pub(crate) fn row_heights27(&self) -> Vec<f32> {
        self.panel_rows.iter().map(|r| r.1).collect()
    }

    /// The file of Import Bookmarks.
    pub(crate) fn bookmarks_picked27(&mut self, name: &str, bytes: &[u8]) {
        let r = self.view_mut().map(|v| v.doc_mut().import_bookmarks(bytes));
        match r {
            Some(Ok(n)) => {
                self.reread27(None);
                self.status = self
                    .t("pdfRound27.imported")
                    .replace("{{n}}", &n.to_string());
            }
            Some(Err(_)) => {
                self.status = format!("{name}: {}", self.t("pdfRound27.noBookmarksInFile"));
            }
            None => {}
        }
    }
}
