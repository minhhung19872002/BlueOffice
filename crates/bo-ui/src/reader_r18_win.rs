//! Round 18 of the PDF windows (a child of `reader_window`), measured on the reference reader and
//! editor at 125 %:
//!
//! - Window frame: 9 px of chrome round BlueReader's content while the window is not maximised;
//!   none in BlueEditor.
//! - Ribbon: collapses to its tabs (chevron, double click on a tab, Ctrl+F1); the Comment tab's
//!   groups turn into labelled rows from the right when the window is too narrow.
//! - Title bar: Customize Quick Access menu. Document tabs: a list of the open documents.
use super::{Control, Kind, ReaderRequest, ReaderWindow};
use crate::popup::{Choice, MenuItem};
use crate::{Font, Painter, TextMeasure};
use bo_render::PathSeg;

/// Width of the window frame (logical px).
const FRAME: f32 = 7.2;

/// The quick access commands: id, icon, name in the Customize menu, and whether BlueReader
/// has [`CREATE`] in its place.
const QUICK: [(&str, &str, &str, bool); 7] = [
    ("file.open", "open", "pdfReader.open", false),
    ("file.save", "save", "pdfReader.save", false),
    ("file.print", "print", "pdfReader.print", false),
    ("file.new18", "newFile", "pdfTip.file.new18", true),
    ("edit.undo", "undo", "pdfRound18.undo", false),
    ("edit.redo", "redo", "pdfRound18.redo", false),
    ("menu.touch19", "touch", "pdfRound19.touchMouse", false),
];

/// BlueReader's Create PDF.
const CREATE: (&str, &str, &str) = ("menu.create19", "newFile", "pdfRound19.create");

/// Commands of the Comment tab whose rows carry no name when squeezed (the reference's last
/// column); their names stay as tooltips and in the full-width ribbon.
const NAMELESS: [&str; 3] = ["comment.fdfMail", "menu.commentOptions", "comment.keep"];

/// Groups of the Comment tab in the order they turn into rows.
const SQUEEZE_READER: [&[&str]; 4] = [
    &[
        "comment.summarize",
        "comment.import",
        "menu.commentExport",
        "comment.fdfMail",
        "menu.commentOptions",
        "comment.keep",
    ],
    &["menu.drawing", "draw.pencil", "comment.eraser"],
    &["draw.typewriter", "tool.textbox", "draw.callout"],
    &["tool.note", "comment.file"],
];
const SQUEEZE_EDITOR: [&[&str]; 5] = [
    &[
        "cm.summary",
        "cm.import",
        "cm.exportMenu",
        "comment.fdfMail",
        "menu.commentOptions",
        "comment.keep",
    ],
    &["cm.stamp", "cm.createMenu"],
    &["cm.drawing", "cm.pencil", "comment.eraser"],
    &["cm.typewriter", "tool.textbox", "cm.callout"],
    &["tool.note", "cm.file"],
];

/// Space added before ribbon items (tab, item, device px at 125 %) so that buttons and
/// separators stand where the reference reader's and editor's do in a 1500 px window; the
/// labels' own widths leave drifts of up to 24 px over a tab.
const NUDGE_READER: &[(usize, &str, f32)] = &[
    (0, "home.snapshot", 2.0),
    (0, "menu.zoom", 2.0),
    (0, "menu.fit", 4.0),
    (0, "view.reflow", 2.0),
    (0, "menu.rotate", 2.0),
    (0, "sep2", 2.0),
    (0, "sepEnd", 4.0),
    (1, "sep2", -4.0),
    (1, "comment.file", 4.0),
    (1, "sep3", 4.0),
    (1, "tool.textbox", -2.0),
    (1, "comment.eraser", 4.0),
    (1, "sep8", 3.0),
    (1, "comment.areaHighlight", -2.0),
    (1, "menu.customStamp", 4.0),
    (1, "sep12c", 3.0),
    (2, "sep0", -4.0),
    (2, "view.reverse", -2.0),
    (2, "view.night", 2.0),
    (2, "view.textViewer", 2.0),
    (2, "sep1", 2.0),
    (2, "sep2", 2.0),
    (2, "sep5", 10.0),
    (2, "view.autoScroll", -9.0),
    (2, "sep12a", 4.0),
    (2, "sep3", 4.0),
    (2, "view.wordCount", -2.0),
    (2, "menu.viewSetting", 2.0),
    (2, "sepEnd", 4.0),
    (3, "form.toSheet", 3.0),
    (3, "form.export", 2.0),
    (3, "sep2", 2.0),
    (3, "menu.formSettings", 3.0),
    (3, "sepEnd", 7.0),
    (4, "prot.sign", 7.0),
    (4, "prot.timestamp", 4.0),
];
/// The same for BlueEditor's tabs.
const NUDGE_EDITOR: &[(usize, &str, f32)] = &[
    (0, "sep1", 3.0),
    (0, "menu.zoom", -2.0),
    (0, "view.reflow", -2.0),
    (0, "menu.rotate", -3.0),
    (0, "sep2", 2.0),
    (0, "sep3", 4.0),
    (0, "sep4", 4.0),
    (0, "org.rotateMenu", -2.0),
    (0, "sep5", 6.0),
    (0, "ed.scanner", -4.0),
    (0, "ed.ocr", -2.0),
    (0, "sep6", 2.0),
    (0, "form.fill", -2.0),
    (0, "sep7", 4.0),
    (1, "conv.create", -2.0),
    (1, "conv.scanner", -2.0),
    (1, "conv.clipboard", -3.0),
    (1, "conv.web", -4.0),
    (1, "conv.portfolio", 2.0),
    (1, "conv.combine", -3.0),
    (1, "conv.templateMenu", -2.0),
    (1, "sep2", 4.0),
    (1, "conv.exportImages", -3.0),
    (1, "sep3", 2.0),
    (1, "conv.officeMenu", -2.0),
    (1, "conv.html", -4.0),
    (1, "conv.otherMenu", -4.0),
    (1, "sep4", 4.0),
    (1, "conv.ocr", -4.0),
    (1, "conv.quickOcr", -6.0),
    (1, "conv.suspect", -2.0),
    (1, "sep5", 3.0),
    (1, "conv.preflight", -2.0),
    (1, "sep6", 4.0),
    (2, "ed.spell", -4.0),
    (2, "ed.searchReplace", -4.0),
    (2, "ed.addText", 2.0),
    (2, "ed.addShapes", -2.0),
    (2, "ed.articleBox", -2.0),
    (2, "sep5", 2.0),
    (2, "ed.webLinks", -3.0),
    (2, "ed.crossRef", -2.0),
    (2, "sep6", 2.0),
    (2, "cm.file", -3.0),
    (2, "ed.imageAnnot", -5.0),
    (2, "ed.media", -5.0),
    (3, "org.rotateMenu", -3.0),
    (3, "org.resize", -5.0),
    (3, "sep3", 2.0),
    (3, "org.flatten", -2.0),
    (3, "sep4", 4.0),
    (3, "org.headerFooter", -4.0),
    (3, "org.bates", -4.0),
    (3, "org.pageNumbers", -2.0),
    (3, "sep5", 3.0),
    (4, "cm.file", 2.0),
    (4, "sep3", 3.0),
    (4, "sep4", 4.0),
    (4, "comment.areaHighlight", -3.0),
    (4, "comment.searchHighlight", -4.0),
    (4, "sep6", 2.0),
    (4, "sep10", -6.0),
    (5, "view.readMode", -4.0),
    (5, "view.reverse", -4.0),
    (5, "view.night", -5.0),
    (5, "view.textViewer", -3.0),
    (5, "sep2", 2.0),
    (5, "menu.rotate", -4.0),
    (5, "sep2b", 2.0),
    (5, "view.rulers", -3.0),
    (5, "sep3", 3.0),
    (5, "sep4", 14.0),
    (5, "view.autoScroll", -2.0),
    (5, "sep5", 4.0),
    (5, "view.transitions", -2.0),
    (5, "sep5b", 2.0),
    (5, "sep6", 4.0),
    (5, "menu.read", -2.0),
    (5, "sep7", 6.0),
    (5, "view.wordCount", -2.0),
    (5, "sep8", 2.0),
    (5, "menu.viewSetting", -2.0),
    (5, "sep9", 4.0),
    (6, "form.recognize", -3.0),
    (6, "form.assistant", -4.0),
    (6, "sep2", 2.0),
    (6, "form.pageTemplates", -2.0),
    (6, "form.xfa", -6.0),
    (6, "form.calcOrder", -4.0),
    (6, "form.tooltip", -2.0),
    (6, "sep4", 4.0),
    (6, "form.reset", -4.0),
    (6, "form.toSheetMenu", -2.0),
    (6, "form.importData", -2.0),
    (6, "sep5", 4.0),
    (6, "form.actions", 8.0),
    (6, "sep6", 14.0),
    (6, "form.settings", -2.0),
    (6, "sep7", 2.0),
    (7, "prot.redactMenu", -2.0),
    (7, "prot.protRedactMenu", -2.0),
    (7, "sep2", 4.0),
    (7, "prot.hiddenMenu", -3.0),
    (7, "sep3", 2.0),
    (7, "prot.secureMenu", -3.0),
    (7, "sep4", 4.0),
    (7, "prot.restrictMenu", -2.0),
    (7, "prot.batchEncrypt", -3.0),
    (7, "prot.settingsMenu", -2.0),
    (7, "sep5a", 4.0),
    (7, "prot.sensMenu", -2.0),
    (7, "sep5", 4.0),
    (7, "form.fill", -2.0),
    (7, "prot.timestamp", -4.0),
    (7, "prot.validate", -2.0),
    (7, "sep6", 5.0),
];

/// State of the round 18 additions.
#[derive(Debug, Default)]
pub(crate) struct R18 {
    /// The ribbon is collapsed to its tabs.
    pub(crate) hidden: bool,
    /// Collapsed, but shown until the next press outside (a tab was clicked).
    pub(crate) peek: bool,
    /// The document tab list button.
    list: [f32; 4],
}

impl ReaderWindow {
    /// Width of the frame shown round the content (device px).
    pub(crate) fn frame18(&self) -> f32 {
        if self.look.framed && !self.maximized {
            self.px(FRAME)
        } else {
            0.0
        }
    }

    /// What the measured positions (taken with the frame) lose without it.
    pub(crate) fn trim18(&self) -> f32 {
        self.px(FRAME) - self.frame18()
    }

    /// Distance `v` (logical px, measured with the frame) from a side of the window.
    pub(crate) fn ox18(&self, v: f32) -> f32 {
        self.px(v) - self.trim18()
    }

    /// Centre line of the title bar's content.
    pub(crate) fn title_mid18(&self) -> f32 {
        f32::midpoint(self.frame18(), self.title_h())
    }

    /// Ribbon tab labels are true bold.
    pub(crate) fn tab_font18(&self) -> Font<'static> {
        Font {
            family: "",
            size: self.style(self.look.tab_font, true).size,
            weight: 700,
            italic: false,
            underline: false,
        }
    }

    /// Corner radius and text size of the title search / Find box: a pill in the editor.
    pub(crate) fn search_radius18(&self) -> f32 {
        if self.look.search_in_tabs.is_some() {
            (self.search[3] - 1.0) / 2.0
        } else {
            self.px(4.0)
        }
    }

    pub(crate) fn search_font18(&self) -> f32 {
        if self.look.search_in_tabs.is_some() {
            16.0
        } else {
            13.0
        }
    }

    /// Status bar and View tab page icons, drawn larger than the other small ones.
    pub(crate) fn layout_icon18(icon: &str) -> bool {
        matches!(
            icon,
            "single"
                | "continuous"
                | "facing"
                | "contFacing"
                | "cover"
                | "split"
                | "first"
                | "prev"
                | "next"
                | "last"
                | "prevView"
                | "nextView"
        )
    }

    /// Quick access commands shown in the title bar.
    pub(crate) fn quick18(&self) -> Vec<(&'static str, &'static str)> {
        let shown = self.prefs6.prefs.quick;
        QUICK
            .iter()
            .enumerate()
            .filter(|(i, _)| shown & (1 << i) != 0)
            .map(|(_, q)| {
                if q.3 && self.profile.is_none() {
                    (CREATE.0, CREATE.1)
                } else {
                    (q.0, q.1)
                }
            })
            .collect()
    }

    // ---- Ribbon -------------------------------------------------------------------------------

    /// Only the ribbon's tabs show.
    pub(crate) fn ribbon_hidden18(&self) -> bool {
        self.r18.hidden && !self.r18.peek
    }

    /// Lay out the ribbon body: the Comment tab's groups become rows until it fits.
    pub(crate) fn lay_ribbon18(&mut self, m: &dyn TextMeasure) {
        if self.ribbon_hidden18() {
            return;
        }
        let mut items = self.ribbon_items();
        // The reference closes the last group with a separator on every tab.
        if !matches!(items.last(), None | Some((_, Kind::Sep))) {
            items.push(("sepEnd", Kind::Sep));
        }
        let groups: &[&[&str]] = if self.profile.is_some() {
            &SQUEEZE_EDITOR
        } else {
            &SQUEEZE_READER
        };
        let comment = items.iter().any(|(id, _)| *id == "comment.fdfMail");
        let steps = if comment { groups.len() } else { 0 };
        let first = self.controls.len();
        let limit = self.size.0 - self.ox18(32.0);
        for level in 0..=steps {
            self.controls.truncate(first);
            let squeezed = squeeze(&items, &groups[..level]);
            if self.lay_items(&squeezed, m) <= limit {
                return;
            }
        }
        if comment {
            // Still too wide: the last group becomes one button with a menu.
            self.controls.truncate(first);
            let rest: Vec<_> = squeeze(&items, groups)
                .into_iter()
                .filter_map(|(id, kind)| match id {
                    "comment.fdfMail" => Some((
                        "menu.comments18",
                        Kind::Big("commentOptions", "pdfComment12.manage", true),
                    )),
                    _ if groups[0].contains(&id) => None,
                    _ => Some((id, kind)),
                })
                .collect();
            self.lay_items(&rest, m);
        }
    }

    /// The commands of the Comment tab's last group, for its one-button form.
    fn comment_menu18(&self) -> Vec<(&'static str, &'static str)> {
        let mut v = if self.profile.is_some() {
            vec![
                ("cm.summary", "pdfEditor.summarize"),
                ("cm.import", "pdfComment.import"),
                ("cm.exportXfdf", "pdfEditor.exportCommentsXfdf"),
                ("cm.exportHighlights", "pdfEditor.exportHighlights"),
            ]
        } else {
            vec![
                ("comment.summarize", "pdfComment.summarize"),
                ("comment.import", "pdfComment.import"),
                ("comment.exportFdf", "pdfComment.exportFdf"),
                ("comment.exportXfdf", "pdfComment.exportXfdf"),
            ]
        };
        v.extend([
            ("comment.fdfMail", "pdfComment12.fdfMail"),
            ("draw.props", "pdfDraw.properties"),
            ("panel.comments", "pdfComment.list"),
        ]);
        v
    }

    /// Space added before ribbon item `id` (logical px), measured on the reference.
    pub(crate) fn nudge18(&self, id: &str) -> f32 {
        let table = if self.profile.is_none() {
            NUDGE_READER
        } else {
            NUDGE_EDITOR
        };
        let px125 = table
            .iter()
            .find(|n| n.0 == self.ribbon_tab && n.1 == id)
            .map_or(0.0, |n| n.2);
        self.nudge14(id) + px125 / 1.25
    }

    /// Place the round 18 buttons: ribbon chevron and document list.
    pub(crate) fn lay_shell18(&mut self) {
        let w = self.size.0;
        let s = self.px(17.6);
        let hidden = self.ribbon_hidden18();
        let cy = if hidden {
            self.tabs_y() + self.px(self.look.tab_h) / 2.0
        } else {
            self.ribbon_bottom() - self.px(9.6)
        };
        let cx = w - self.ox18(20.0);
        self.controls.push(Control {
            id: "ribbon.toggle",
            kind: Kind::Small(if hidden { "ribbonShow" } else { "ribbonHide" }),
            r: [(cx - s / 2.0).round(), (cy - s / 2.0).round(), s, s],
        });
        self.lay_find19();
        self.r18.list = [0.0; 4];
        if self.tabs.is_empty() {
            return;
        }
        let ty = self.ribbon_bottom() + 1.0 + self.px(self.look.doc_tabs_h) / 2.0;
        let right = self.right_pane_rect()[2];
        let cx = w - right - self.ox18(16.8);
        self.r18.list = [(cx - s / 2.0).round(), (ty - s / 2.0).round(), s, s];
        // Drawn with the document tabs, which cover the ribbon controls' layer.
        self.controls.push(Control {
            id: "menu.docTabs18",
            kind: Kind::Small(""),
            r: self.r18.list,
        });
    }

    /// A press on ribbon tab `i`: shows it; a double click collapses or restores the ribbon.
    pub(crate) fn tab_click18(&mut self, i: usize, count: u8, m: &dyn TextMeasure) {
        if count >= 2 {
            self.r18.hidden = !self.r18.hidden;
            self.r18.peek = false;
        } else {
            self.r18.peek = self.r18.hidden && !(self.r18.peek && i == self.ribbon_tab);
        }
        self.ribbon_tab = i;
        self.relayout(m);
    }

    /// A press below a ribbon shown only for a moment collapses it again.
    pub(crate) fn unpeek18(&mut self, y: f32, m: &dyn TextMeasure) {
        if self.r18.hidden && self.r18.peek && y > self.ribbon_bottom() {
            self.r18.peek = false;
            self.relayout(m);
        }
    }

    /// Keyboard access opened the current tab: its commands must show.
    pub(crate) fn peek18(&mut self, m: &dyn TextMeasure) {
        if self.ribbon_hidden18() {
            self.r18.peek = true;
            self.relayout(m);
        }
    }

    // ---- Commands -----------------------------------------------------------------------------

    pub(crate) fn enabled18(&self, id: &str) -> Option<bool> {
        match id {
            "menu.quick18" | "ribbon.toggle" | "menu.docTabs18" => Some(true),
            "file.new18" => Some(self.profile.is_some()),
            "menu.comments18" => Some(self.showing_doc()),
            _ => None,
        }
    }

    /// A click on a round 18 button that opens a menu: `true` when it was one.
    pub(crate) fn click18(&mut self, id: &'static str, r: [f32; 4], _m: &dyn TextMeasure) -> bool {
        let item = |label: String, cmd: String, checked: bool| MenuItem {
            label,
            choice: Choice::Command(cmd),
            checked,
            dim: false,
        };
        let items: Vec<MenuItem> = match id {
            "menu.quick18" => {
                let shown = self.prefs6.prefs.quick;
                let mut v: Vec<MenuItem> = QUICK
                    .iter()
                    .enumerate()
                    .map(|(i, q)| {
                        let name = if q.3 && self.profile.is_none() {
                            CREATE.2
                        } else {
                            q.2
                        };
                        item(self.t(name), format!("quick18.{i}"), shown & (1 << i) != 0)
                    })
                    .collect();
                v.push(item(
                    self.t("pdfRound18.collapseRibbon"),
                    "ribbon.toggle".into(),
                    self.r18.hidden,
                ));
                v
            }
            "menu.comments18" => self
                .comment_menu18()
                .into_iter()
                .map(|(cmd, key)| item(self.t(key), cmd.to_owned(), false))
                .collect(),
            "menu.docTabs18" => self
                .tabs
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    let on = i == self.active && !self.show_start;
                    item(t.name.clone(), format!("docTab18.{i}"), on)
                })
                .collect(),
            _ => match self.menu19(id) {
                Some(v) => v,
                None => return false,
            },
        };
        self.menu = Some((self.reader_menu(items, r), id));
        true
    }

    /// Round 18's commands: `true` when handled.
    pub(crate) fn command18(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        let index = |prefix: &str| {
            cmd.strip_prefix(prefix)
                .and_then(|v| v.parse::<usize>().ok())
        };
        if let Some(i) = index("quick18.").filter(|i| *i < QUICK.len()) {
            self.prefs6.prefs.quick ^= 1 << i;
            self.requests
                .push(ReaderRequest::SavePreferences(self.preferences()));
            self.relayout(m);
            return true;
        }
        if let Some(i) = index("docTab18.").filter(|i| *i < self.tabs.len()) {
            self.end_typed20();
            self.active = i;
            self.show_start = false;
            self.relayout(m);
            return true;
        }
        match cmd {
            "ribbon.toggle" => {
                self.r18.hidden = !self.r18.hidden;
                self.r18.peek = false;
                self.relayout(m);
            }
            "file.new18" => self
                .requests
                .push(ReaderRequest::Command("conv.blank".into())),
            _ => return false,
        }
        true
    }

    /// An Assistant tool is in use (windows built on this one keep their own tool state).
    pub(crate) fn assisting18(&self) -> bool {
        self.twelve.assist.is_some()
    }

    /// Quick access commands stored by the host, for windows with their own preferences.
    pub(crate) fn set_quick18(&mut self, text: &str) {
        let p = super::prefs6::Prefs::from_text(text);
        self.prefs6.prefs.quick = p.quick;
        self.prefs6.prefs.touch = p.touch;
    }

    // ---- Paint --------------------------------------------------------------------------------

    /// Window frame and the document list button.
    pub(crate) fn paint_shell18(&self, p: &mut dyn Painter) {
        if !self.normal_mode18() {
            return;
        }
        let f = self.frame18();
        if f > 0.0 {
            let (w, h) = self.size;
            let c = self.look.chrome;
            p.fill_rect(1.0, 1.0, f - 1.0, h - 2.0, c);
            p.fill_rect(w - f, 1.0, f - 1.0, h - 2.0, c);
            p.fill_rect(1.0, h - f, w - 2.0, f - 1.0, self.look.nav_bg);
        }
        self.paint_quick19(p);
        let r = self.r18.list;
        if r[2] > 0.0 {
            if self.hover == Some("menu.docTabs18") {
                let round = super::rounded(r[0], r[1], r[2], r[3], self.px(2.4));
                p.path(&round, Some(self.look.hover), None);
            }
            let s = self.px(4.0);
            super::tri(
                p,
                r[0] + r[2] / 2.0 - s,
                r[1] + r[3] / 2.0 - s / 2.0,
                s,
                self.look.label_ink,
            );
        }
    }
}

/// `items` with the commands of `groups` as rows of small icons and names.
fn squeeze(items: &[(&'static str, Kind)], groups: &[&[&str]]) -> Vec<(&'static str, Kind)> {
    items
        .iter()
        .map(|&(id, kind)| match kind {
            Kind::Big(icon, label, drop) if groups.iter().any(|g| g.contains(&id)) => {
                let label = if NAMELESS.contains(&id) { "" } else { label };
                (id, Kind::Row(icon, label, drop))
            }
            _ => (id, kind),
        })
        .collect()
}

/// Outline of a document tab: rounded at the top, straight sides down to `y + h`.
pub(crate) fn tab_shape18(x: f32, y: f32, w: f32, h: f32, r: f32) -> Vec<PathSeg> {
    vec![
        PathSeg::M(x, y + h),
        PathSeg::L(x, y + r),
        PathSeg::Q(x, y, x + r, y),
        PathSeg::L(x + w - r, y),
        PathSeg::Q(x + w, y, x + w, y + r),
        PathSeg::L(x + w, y + h),
    ]
}

#[cfg(test)]
#[path = "reader_r18_tests.rs"]
mod tests;
