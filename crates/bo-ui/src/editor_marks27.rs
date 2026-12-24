//! BlueEditor round 27: pages copied and pasted within a document and between open documents
//! (the window keeps them, not the Windows clipboard), the Properties dialog of a bookmark, a
//! contents page made from the bookmarks, and pop-up notes on the page.
use crate::editor_dlg8::FormWhat;
use crate::editor_fields12::Dlg12;
use crate::editor_form8::{button, combo, edit, group, label, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::reader_window::marks27::{Action27, PICK27};
use crate::{Input, TextMeasure};
use bo_pdfread::{FieldActionKind, SaveOptions};

/// Colours of the Properties dialog: key of the name, colour.
const COLORS: [(&str, [u8; 3]); 8] = [
    ("pdfRound27.black", [0, 0, 0]),
    ("pdfRound27.red", [255, 0, 0]),
    ("pdfRound27.orange", [237, 125, 49]),
    ("pdfRound27.green", [0, 128, 0]),
    ("pdfRound27.teal", [0, 128, 128]),
    ("pdfRound27.blue", [0, 0, 255]),
    ("pdfRound27.purple", [128, 0, 128]),
    ("pdfRound27.grey", [128, 128, 128]),
];

/// Copied pages.
#[derive(Debug, Clone)]
pub(crate) struct PageClip {
    /// The pages as a document of their own.
    bytes: Vec<u8>,
    /// Where they come from while that document is unchanged: tab, state, pages.
    source: Option<(usize, State, Vec<usize>)>,
}

/// Edits, pages and size of the file: what tells a changed document.
type State = (u32, usize, usize);

fn hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn from_hex(s: &str) -> Option<[u8; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 || !s.is_ascii() {
        return None;
    }
    let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
    Some([v(0)?, v(2)?, v(4)?])
}

fn rgb(c: [f32; 3]) -> [u8; 3] {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

impl EditorWindow {
    fn state27(&self) -> Option<(usize, State)> {
        let tab = self.r.key_base()?;
        let d = self.view()?.doc();
        Some((tab, (d.edit_count(), d.page_count(), d.bytes().len())))
    }

    /// Copy (or cut) the selected pages.
    pub(crate) fn copy_pages(&mut self, cut: bool) {
        let mut pages = self.target_pages();
        pages.sort_unstable();
        pages.dedup();
        let state = self.state27();
        let Some(v) = self.view() else { return };
        let n = v.page_count();
        if pages.is_empty() {
            return;
        }
        let bytes = match v.doc().extract_pages(&pages, SaveOptions::default()) {
            Ok(b) => b,
            Err(e) => return self.set_status(&e),
        };
        self.page_clip = Some(PageClip {
            bytes,
            source: state.map(|(tab, s)| (tab, s, pages.clone())),
        });
        // A document keeps at least one page.
        if cut && pages.len() < n {
            if let Err(e) = self.doc_edit(|d| d.delete_pages(&pages)) {
                return self.set_status(&e);
            }
            self.after_doc_edit();
            let first = pages[0].min(n - pages.len() - 1);
            self.org.select_range(first, first);
        }
        let msg = format!("{} {}", pages.len(), self.t("pdfEditor.pagesCopied"));
        self.set_status(&msg);
    }

    /// Insert the copied pages after the selection (or the current page). Pages of the same
    /// document are copied inside it, so their links to other pages keep working.
    pub(crate) fn paste_pages(&mut self) {
        let Some(mut clip) = self.page_clip.take() else {
            return;
        };
        let at = self.target_pages().last().map_or(0, |p| p + 1);
        let now = self.state27();
        let source = clip.source.take();
        let own = source.filter(|s| now == Some((s.0, s.1)));
        let done = match &own {
            Some((.., pages)) => self.doc_edit(|d| {
                let copies = d.duplicate_pages(pages)?;
                // Where the place is once the copies stand behind their pages.
                let to = at + pages.iter().filter(|p| **p < at).count();
                let steps = d.edit_count();
                let r = d.move_pages(&copies, to);
                if d.edit_count() > steps {
                    d.merge_last_steps(2);
                }
                r.map(|()| pages.len())
            }),
            None => self.doc_edit(|d| d.insert_pdf(at, &clip.bytes, None)),
        };
        match done {
            Ok(n) => {
                self.after_doc_edit();
                self.org.select_range(at, at + n.saturating_sub(1));
                let text = format!("{n} {}", self.t("pdfEditor.pagesPasted"));
                self.set_status(&text);
                if let (Some((.., pages)), Some((tab, state))) = (own, self.state27()) {
                    let moved = |p: usize| if p >= at { p + n } else { p };
                    clip.source = Some((tab, state, pages.into_iter().map(moved).collect()));
                }
            }
            Err(e) => self.set_status(&e),
        }
        self.page_clip = Some(clip);
    }

    /// Commands of this module; false when `cmd` is not one.
    pub(crate) fn marks27_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "pages27.copy" => self.copy_pages(false),
            "pages27.paste" => self.paste_pages(),
            "bm27.properties" => self.open_bookmark27(),
            "bm27.contents" => self.open_contents27(),
            _ => return false,
        }
        true
    }

    /// What an action does, in words.
    fn action_words27(&self, a: &FieldActionKind) -> String {
        let (k, v) = match a {
            FieldActionKind::GoTo(p) => ("pdfEditor11.actGoTo", (p + 1).to_string()),
            FieldActionKind::WebLink(s) => ("pdfEditor11.actWeb", s.clone()),
            FieldActionKind::OpenFile(s) => ("pdfEditor11.actFile", s.clone()),
            FieldActionKind::MenuItem(s) => ("pdfEditor11.actMenu", s.clone()),
            FieldActionKind::ImportData(s) => ("pdfEditor11.actImport", s.clone()),
            FieldActionKind::JavaScript(_) => ("pdfEditor11.actJs", String::new()),
            FieldActionKind::ShowHide(n, _) => ("pdfEditor11.actShowHide", n.clone()),
            FieldActionKind::Submit(s) => ("pdfEditor11.actSubmit", s.clone()),
            FieldActionKind::ResetForm => ("pdfEditor11.actReset", String::new()),
        };
        let v: String = v.chars().take(40).collect();
        let k = self.t(k);
        if v.is_empty() {
            k
        } else {
            format!("{k}: {v}")
        }
    }

    /// Properties of the selected bookmark.
    fn open_bookmark27(&mut self) {
        let Some((path, b)) = self.r.bookmark27() else {
            return;
        };
        let action =
            b.id.and_then(|id| self.view().and_then(|v| v.doc().outline_action(id)));
        let t = |k: &str| self.t(k);
        let color = b.color.map_or([0; 3], rgb);
        let named = COLORS.iter().position(|c| c.1 == color);
        let mut colors: Vec<String> = COLORS.iter().map(|c| t(c.0)).collect();
        colors.push(t("pdfRound27.otherColour"));
        let now = action
            .as_ref()
            .map_or_else(|| t("pdfRound27.asItIs"), |a| self.action_words27(a));
        let kinds = vec![
            format!("{} {now}", t("pdfRound27.keep")),
            t("pdfRound27.nothing"),
            t("pdfEditor11.actGoTo"),
            t("pdfEditor11.actWeb"),
            t("pdfEditor11.actFile"),
            t("pdfEditor11.actJs"),
        ];
        let shown: String = b.title.chars().take(52).collect();
        let c: Vec<Ctl> = vec![
            label(20.0, 54.0, shown),
            group(t("pdfRound27.appearance"), [16.0, 80.0, 448.0, 104.0]),
            label(30.0, 114.0, t("pdfRound27.style")),
            combo(
                "style",
                [130.0, 100.0, 190.0, 28.0],
                vec![
                    t("pdfRound27.plain"),
                    t("pdfRound27.bold"),
                    t("pdfRound27.italic"),
                    t("pdfRound27.boldItalic"),
                ],
                On::Always,
            ),
            label(30.0, 152.0, t("pdfRound27.colour")),
            combo("color", [130.0, 138.0, 190.0, 28.0], colors, On::Always),
            edit(
                "hex",
                [332.0, 138.0, 112.0, 28.0],
                On::If("color", COLORS.len()),
            ),
            group(t("pdfEditor11.actions"), [16.0, 202.0, 448.0, 104.0]),
            label(30.0, 236.0, t("pdfEditor11.action")),
            combo("action", [130.0, 222.0, 314.0, 28.0], kinds, On::Always),
            label(30.0, 274.0, t("pdfRound27.value")),
            edit("value", [130.0, 260.0, 314.0, 28.0], On::IfNot("action", 0)),
            button(
                "ok",
                [250.0, 324.0, 102.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [362.0, 324.0, 102.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let value = match &action {
            Some(FieldActionKind::GoTo(p)) => (p + 1).to_string(),
            Some(
                FieldActionKind::WebLink(s)
                | FieldActionKind::OpenFile(s)
                | FieldActionKind::JavaScript(s),
            ) => s.clone(),
            _ => String::new(),
        };
        let style = usize::from(b.bold) + 2 * usize::from(b.italic);
        let f = Form::new(t("pdfRound27.bookmarkProperties"), (480.0, 368.0), c)
            .with("style", Val::Pick(style))
            .with("color", Val::Pick(named.unwrap_or(COLORS.len())))
            .with("hex", Val::Text(hex(color)))
            .with("action", Val::Pick(0))
            .with("value", Val::Text(value));
        self.form8.push((f, FormWhat::R12(Dlg12::Bookmark27(path))));
    }

    /// OK of the Properties dialog; false keeps it open (a value cannot be used).
    pub(crate) fn bookmark27_ok(&mut self, f: &Form, path: &[usize]) {
        let color = match COLORS.get(f.pick("color")) {
            Some(c) => Some(c.1),
            None => from_hex(&f.text("hex")),
        };
        let v = f.text("value").trim().to_owned();
        let pages = self.page_total();
        let action = match f.pick("action") {
            0 => Some(Action27::Keep),
            1 => Some(Action27::Clear),
            _ if v.is_empty() => None,
            2 => v
                .parse::<usize>()
                .ok()
                .filter(|p| (1..=pages).contains(p))
                .map(|p| Action27::Set(FieldActionKind::GoTo(p - 1))),
            3 => Some(Action27::Set(FieldActionKind::WebLink(v))),
            4 => Some(Action27::Set(FieldActionKind::OpenFile(v))),
            _ => Some(Action27::Set(FieldActionKind::JavaScript(v))),
        };
        let (Some(color), Some(action)) = (color, action) else {
            // Shown again with what was typed.
            self.form8
                .push((f.clone(), FormWhat::R12(Dlg12::Bookmark27(path.to_vec()))));
            let text = self.t("pdfRound27.badValue");
            return self.set_status(&text);
        };
        let color = (color != [0; 3]).then(|| color.map(|v| f32::from(v) / 255.0));
        let style = f.pick("style");
        let look = (color, style & 1 != 0, style & 2 != 0);
        self.r.change_bookmark27(path, look, &action);
        self.after_doc_edit();
        self.r.select_bookmark27(path);
    }

    /// Contents page from the bookmarks.
    fn open_contents27(&mut self) {
        let t = |k: &str| self.t(k);
        let mut levels: Vec<String> = (1..=5)
            .map(|n| t("pdfRound27.levels").replace("{{n}}", &n.to_string()))
            .collect();
        levels.push(t("pdfRound27.allLevels"));
        let c = vec![
            label(20.0, 62.0, t("pdfRound27.contentsTitle")),
            edit("title", [150.0, 48.0, 290.0, 28.0], On::Always),
            label(20.0, 104.0, t("pdfRound27.contentsLevels")),
            combo("levels", [150.0, 90.0, 290.0, 28.0], levels, On::Always),
            label(20.0, 142.0, t("pdfRound27.contentsPlace")),
            button(
                "ok",
                [228.0, 164.0, 102.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [338.0, 164.0, 102.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfRound27.contents"), (460.0, 210.0), c)
            .with("title", Val::Text(t("pdfRound27.contentsName")))
            .with("levels", Val::Pick(4))
            .focused("title");
        self.form8.push((f, FormWhat::R12(Dlg12::Contents27)));
    }

    pub(crate) fn contents27_ok(&mut self, f: &Form) {
        let title = f.text("title");
        let levels = if f.pick("levels") == 5 {
            usize::MAX
        } else {
            f.pick("levels") + 1
        };
        let r = self.doc_edit(|d| {
            let items = d.outline();
            d.add_contents_page(title.trim(), &items, levels)
        });
        match r {
            Ok(_) => {
                self.after_doc_edit();
                self.org.select_range(0, 0);
                if let Some(v) = self.r.view_mut() {
                    v.go_to(0, None);
                }
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// The file of Import Bookmarks; true when it was one.
    pub(crate) fn file_picked27(&mut self, purpose: &str, name: &str, bytes: &[u8]) -> bool {
        if purpose != PICK27 {
            return false;
        }
        self.r.bookmarks_picked27(name, bytes);
        self.sync();
        true
    }

    /// Input for a pop-up note on the page; `None` when it is not for one.
    pub(crate) fn notes27_input(&mut self, input: &Input, m: &dyn TextMeasure) -> Option<bool> {
        if self.organize_on() || !self.r.showing_doc() || self.r.modal_open() {
            return None;
        }
        self.r
            .wants_note27(input)
            .then(|| self.r.handle(input.clone(), m))
    }
}

#[cfg(test)]
#[path = "editor_marks27_tests.rs"]
mod tests;
