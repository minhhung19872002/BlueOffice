//! Round 33: the commands a locked document leaves grey (measured on both reference apps), and
//! the Fill & Sign tab in BlueEditor.
use super::{ReaderRequest, ReaderWindow};
use crate::popup::{Choice, MenuItem};
use crate::{Input, Key, TextMeasure};

/// Label key of the Fill & Sign tab; in BlueEditor also the name of its contextual tab.
pub(crate) const FILL_KEY: &str = "pdfFill.tab";

/// Commands that change the document: grey when a signature locks it. Those that only read,
/// export, or ask for pages first stay on, as in the reference.
const CHANGES: &[&str] = &[
    // Comments.
    "tool.highlight",
    "tool.strikeout",
    "tool.squiggly",
    "tool.underline",
    "tool.note",
    "tool.textbox",
    "comment.replace",
    "comment.insert",
    "comment.file",
    "comment.eraser",
    "comment.areaHighlight",
    "comment.import",
    "comment.keep",
    "draw.typewriter",
    "draw.callout",
    "draw.pencil",
    "menu.drawing",
    "menu.measure",
    "menu.stamp",
    "menu.customStamp",
    "cm.file",
    "cm.typewriter",
    "cm.callout",
    "cm.drawing",
    "cm.pencil",
    "cm.measure",
    "cm.stamp",
    "cm.createMenu",
    "cm.import",
    // Forms.
    "form.reset",
    "form.import",
    "form.importData",
    "form.settings",
    "menu.formSettings",
    "form.recognize",
    "form.assistant",
    "form.pageTemplates",
    "form.xfa",
    "form.calcOrder",
    "form.tooltip",
    // Fill & Sign, Protect.
    "fill.applyAll",
    "fill.text",
    "fill.comb",
    "menu.fillPredef",
    "fill.check",
    "fill.line",
    "fill.cross",
    "fill.box",
    "fill.dot",
    "prot.timestamp",
    "prot.whiteout",
    "prot.hiddenMenu",
    // Edit.
    "ed.bookmark",
    "ed.editText",
    "ed.editObjectMenu",
    "ed.linkJoin",
    "ed.spell",
    "ed.addText",
    "ed.addImageMenu",
    "ed.addShapes",
    "ed.reflow",
    "ed.articleBox",
    "ed.webLinks",
    "ed.link",
    "ed.crossRef",
    "ed.imageAnnot",
    "ed.media",
    "ed.add3d",
    "ed.ocr",
    "ocr39.file",
    "conv.quickOcr",
    "conv.suspect",
    "view.transitions",
    // Pages.
    "org.rotateMenu",
    "org.delete",
    "org.reverse",
    "org.rearrange",
    "org.move",
    "org.duplicate",
    "org.replace",
    "org.swap",
    "org.crop",
    "org.resize",
    "org.flatten",
    "org.watermark",
    "org.background",
    "org.headerFooter",
    "org.pageNumbers",
];

/// Whether `id` changes the document.
pub(super) fn changes(id: &str) -> bool {
    CHANGES.contains(&id)
        || id.starts_with("fd.")
        || (id.starts_with("acc.")
            && !matches!(id, "acc.check" | "acc.report" | "acc.setup" | "acc.option"))
}

impl ReaderWindow {
    /// Form › Import: choose a file with form data.
    pub(super) fn pick_form33(&mut self) {
        self.requests.push(ReaderRequest::PickFile {
            purpose: "form33".into(),
            filters: vec![(
                self.t("pdfRound33.formFiles"),
                "*.fdf;*.xfdf;*.csv".to_owned(),
            )],
        });
    }

    /// Fill the fields from the file chosen (one undo step).
    pub(super) fn import_form33(&mut self, bytes: &[u8]) {
        let author = self.author.clone();
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        match t.view.doc_mut().import_data(bytes, &author) {
            Ok(r) => {
                let n = r.fields.to_string();
                self.status = self.strings.fmt("pdfRound33.formFilled", &[("n", &n)]);
            }
            Err(e) => self.status = e,
        }
        self.document_changed();
    }

    /// Form › Export › To File: the values of the fields as FDF.
    pub(super) fn export_form33(&mut self) {
        let name = format!("{}.fdf", self.doc_stem24());
        if let Some(bytes) = self.view().map(|v| v.doc().fields_fdf()) {
            self.requests.push(ReaderRequest::SaveBytes { name, bytes });
        }
    }

    /// Form › Export › Via Email: a new message to attach the saved data to, as for comments.
    pub(super) fn mail_form33(&mut self) {
        let name = self.tabs.get(self.active).map(|t| t.name.clone());
        let args = [("name", name.as_deref().unwrap_or_default())];
        let subject = self.strings.fmt("pdfRound33.formSubject", &args);
        let subject = super::r12::mail_escape12(&subject);
        let url = format!("mailto:?subject={subject}");
        self.requests.push(ReaderRequest::OpenUrl(url));
    }

    /// `id` is grey because a signature allows no change of the active document.
    pub(crate) fn locked33(&self, id: &str) -> bool {
        (changes(id) && self.sealed32()) || self.denied35(id)
    }

    /// Place of the Fill & Sign tab on the ribbon, when it is there.
    pub(crate) fn fill_tab33(&self) -> Option<usize> {
        match &self.profile {
            None => Some(super::tabs5::FILL_TAB),
            Some(p) => p.tabs.iter().position(|t| *t == FILL_KEY),
        }
    }

    /// Show (and select) or take away the Fill & Sign tab.
    pub(super) fn set_fill_tab33(&mut self, show: bool, m: &dyn TextMeasure) {
        let old = self.fill_tab33();
        self.tabs5.fill_mode = show;
        if let Some(p) = &mut self.profile {
            p.tabs.retain(|t| *t != FILL_KEY);
            if show {
                p.tabs.push(FILL_KEY);
            }
        }
        if show {
            if let Some(tab) = self.fill_tab33() {
                self.ribbon_tab = tab;
            }
        } else if old == Some(self.ribbon_tab) {
            self.ribbon_tab = 0;
        }
        self.relayout(m);
    }

    /// Another contextual tab took the place of BlueEditor's Fill & Sign tab.
    pub(crate) fn check_fill33(&mut self) {
        if self.tabs5.fill_mode && self.fill_tab33().is_none() {
            self.tabs5.fill_mode = false;
            self.drop_fill33();
        }
    }

    /// A Fill & Sign tool is chosen, or its text is being typed.
    pub(crate) fn fill_busy33(&self) -> bool {
        self.eleven.mark.is_some()
            || self.eleven.placing.is_some()
            || self.eleven.typing.is_some()
            || self.tabs5.fill.is_some()
    }

    /// Put the Fill & Sign tool down (another tool was chosen).
    pub(crate) fn drop_fill33(&mut self) {
        if self.fill_busy33() {
            self.clear_fill11();
            self.tabs5.fill = None;
        }
    }

    /// BlueEditor: this input is for the Fill & Sign tools or their dialogs.
    pub(crate) fn wants_fill33(&self, input: &Input) -> bool {
        if matches!(
            input,
            Input::Resize { .. } | Input::Scale(_) | Input::Maximized(_) | Input::Tick
        ) {
            return false;
        }
        if self.eleven.dialog.is_some() || self.twelve.pw_prompt.is_some() {
            return true;
        }
        if self.over34() || !self.showing_doc() || self.behind24() {
            return false;
        }
        let typing = self.eleven.typing.is_some();
        match *input {
            Input::Press { x, y, .. } => {
                self.on_gallery33(x, y) || (self.fill_busy33() && inside(self.doc_rect, x, y))
            }
            Input::Move { .. } => self.eleven.placing.is_some(),
            Input::Key(Key::Escape, _) => self.fill_busy33(),
            Input::Text(_) | Input::Key(Key::Enter | Key::Backspace, _) => typing,
            _ => false,
        }
    }

    /// A context menu at `r` with lines before the rows `lines`; rows of `sub24.*` commands open
    /// a cascade.
    pub(crate) fn cascade_menu33(&mut self, items: Vec<MenuItem>, lines: Vec<usize>, r: [f32; 4]) {
        let opens = |i: &MenuItem| match &i.choice {
            Choice::Command(c) => c.starts_with(super::menus24::SUB24),
            _ => false,
        };
        let arrows = items.iter().map(opens).collect();
        let menu = self
            .context_menu9(items, r)
            .with_decor(Vec::new(), lines)
            .with_arrows(arrows, self.theme.hover);
        self.menu = Some((menu, "field"));
    }

    /// BlueEditor's option to start more than one window; `true` when it changed.
    pub(crate) fn set_multi33(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.prefs6.prefs.multi, on) != on
    }

    pub(crate) fn multi33(&self) -> bool {
        self.prefs6.prefs.multi
    }
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}
