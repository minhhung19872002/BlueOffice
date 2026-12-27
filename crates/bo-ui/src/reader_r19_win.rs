//! Round 19 of the PDF windows (a child of `reader_window`), behaviour observed on the reference
//! reader and editor with posted clicks on scratch copies:
//!
//! - Keep Tool Selected: a comment tool goes back to the Hand after one comment unless the button
//!   is pressed; it is grey without such a tool. Text markup tools start with it pressed. The
//!   pencil and the eraser always stay on and leave the button grey.
//! - BlueEditor's Find box: a menu of searches at its left, the search options at its right.
//! - Navigation panels Security and Fields (BlueEditor).
//! - Quick access: Create PDF (BlueReader) and Mouse / Touch mode.
use super::{inside, Control, Kind, Panel, ReaderRequest, ReaderWindow, Tool, TEXT, WHITE};
use crate::popup::{Choice, MenuItem};
use crate::reader_icons::{self, Ink};
use crate::{Input, Painter, TextMeasure};
use bo_pdfread::{AnnotKind, FieldKind, FormField};
use bo_render::Rgba;
use std::collections::{HashMap, HashSet};

/// Link text of the Security panel, the panels' separator, and the selected row (text, fill).
const LINK: Rgba = Rgba(0, 0, 204, 255);
const LINE: Rgba = Rgba(222, 222, 222, 255);
const PICKED: Rgba = Rgba(0, 120, 215, 255);

/// Order of the fields in the Fields panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum FieldOrder {
    #[default]
    Tab,
    Alphabetic,
}

/// What a row of the round 19 panels does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Row19 {
    Page(usize),
    Field(usize),
    Details,
}

/// State of the round 19 additions.
#[derive(Default)]
pub(crate) struct R19 {
    /// Keep Tool Selected by tool, where it was changed from the tool's default.
    keep: HashMap<&'static str, bool>,
    /// One-comment tool of a window built on this one.
    pub(crate) host_tool: Option<&'static str>,
    /// Find also in bookmarks / comments.
    pub(crate) find_bookmarks: bool,
    pub(crate) find_comments: bool,
    pub(crate) order: FieldOrder,
    /// Pages open in the Fields panel.
    open_pages: HashSet<usize>,
    /// Field selected on the page (index in the document's field list).
    pub(crate) field: Option<usize>,
    pub(crate) rows: Vec<([f32; 4], Row19)>,
    /// The document's fields, by document and edit count.
    list: Option<((usize, u32), Vec<FormField>)>,
}

/// A one-comment tool in use before an input, the document's edit count, and whether the
/// input can place a comment.
pub(crate) type Placing = Option<(&'static str, usize, u32)>;

/// `fields` of `page` (index, field) in the order the Tab key visits them (§12.5, `/Tabs`).
pub(crate) fn tab_sorted<'f>(
    fields: &'f [FormField],
    page: usize,
    tabs: &str,
) -> Vec<(usize, &'f FormField)> {
    let mut v: Vec<_> = fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.page == page)
        .collect();
    match tabs {
        "R" => v.sort_by(|a, b| {
            (a.1.rect[1].total_cmp(&b.1.rect[1])).then(a.1.rect[0].total_cmp(&b.1.rect[0]))
        }),
        "C" => v.sort_by(|a, b| {
            (a.1.rect[0].total_cmp(&b.1.rect[0])).then(a.1.rect[1].total_cmp(&b.1.rect[1]))
        }),
        _ => {}
    }
    v
}

fn field_icon(k: FieldKind) -> &'static str {
    match k {
        FieldKind::Text => "fieldText",
        FieldKind::CheckBox => "fieldCheck",
        FieldKind::Radio => "fieldRadio",
        FieldKind::Combo => "fieldCombo",
        FieldKind::List => "fieldList",
        FieldKind::Button => "fieldButton",
        FieldKind::Signature => "fieldSignature",
    }
}

impl ReaderWindow {
    // ---- Keep Tool Selected -------------------------------------------------------------------

    /// The tool in use that ends after one comment.
    pub(crate) fn one_shot19(&self) -> Option<&'static str> {
        if self.r19.host_tool.is_some() {
            return self.r19.host_tool;
        }
        match self.tool {
            Tool::Markup(AnnotKind::Highlight) => return Some("tool.highlight"),
            Tool::Markup(AnnotKind::Underline) => return Some("tool.underline"),
            Tool::Markup(AnnotKind::StrikeOut) => return Some("tool.strikeout"),
            Tool::Markup(_) => return Some("tool.squiggly"),
            Tool::Note => return Some("tool.note"),
            Tool::TextBox => return Some("tool.textbox"),
            Tool::Rectangle => return Some("tool.rectangle"),
            Tool::Hand | Tool::Select => {}
        }
        self.draw_one_shot19()
            .or_else(|| self.box_one_shot19())
            .or_else(|| self.tabs5.attach.then_some("comment.file"))
    }

    /// Whether `tool` stays on after a comment.
    pub(crate) fn kept19(&self, tool: &str) -> bool {
        self.r19.keep.get(tool).copied().unwrap_or(matches!(
            tool,
            "tool.highlight" | "tool.underline" | "tool.strikeout" | "tool.squiggly"
        ))
    }

    /// Before an input that may place a comment (`dialog`: a comment's text is being asked).
    pub(crate) fn before_keep19(&self, input: &Input, dialog: bool) -> Placing {
        let can = match *input {
            Input::Press { x, y, .. } | Input::Release { x, y } => {
                dialog || inside(self.doc_rect, x, y)
            }
            Input::Key(..) => dialog || self.draw_clicks19(),
            _ => false,
        };
        let edits = self.tabs.get(self.active)?.view.doc().edit_count();
        let tool = self.one_shot19()?;
        can.then_some((tool, self.active, edits))
    }

    /// A comment's text is being asked for.
    pub(crate) fn asking19(&self) -> bool {
        self.dialog.is_some() || self.draw_asks19()
    }

    /// After that input: `true` when the tool placed its comment and has to go.
    pub(crate) fn placed19(&self, before: Placing) -> bool {
        let Some((tool, tab, edits)) = before else {
            return false;
        };
        self.active == tab
            && self.one_shot19() == Some(tool)
            && !self.kept19(tool)
            && self
                .tabs
                .get(tab)
                .is_some_and(|t| t.view.doc().edit_count() != edits)
    }

    /// Back to the Hand.
    pub(crate) fn drop_tool19(&mut self) {
        self.tool = Tool::Hand;
        self.drop_draw19();
        self.drop_box19();
    }

    // ---- Touch mode ---------------------------------------------------------------------------

    /// `v` in touch mode, else nothing: extra room between controls.
    pub(crate) fn touch19(&self, v: f32) -> f32 {
        if self.prefs6.prefs.touch {
            v
        } else {
            0.0
        }
    }

    /// Distance between quick access icons (logical px).
    pub(crate) fn quick_step19(&self) -> f32 {
        self.look.quick_step + self.touch19(10.0)
    }

    /// Extra width of a quick access button with an arrow (logical px).
    pub(crate) fn quick_arrow19(&self, id: &str) -> f32 {
        match id {
            "menu.touch19" if self.profile.is_some() => 11.2,
            "menu.touch19" => 16.0,
            _ => 0.0,
        }
    }

    /// Right end of the quick access icons (device px).
    pub(crate) fn quick_end19(&self) -> f32 {
        if self.quick_below27() {
            // The title starts beside the app's mark.
            return self.ox18(46.4) - self.px(6.4);
        }
        let quick = self.quick18();
        self.ox18(self.look.quick_x)
            + quick.len() as f32 * self.px(self.quick_step19())
            + quick
                .iter()
                .map(|q| self.px(self.quick_arrow19(q.0)))
                .sum::<f32>()
    }

    // ---- Find box -----------------------------------------------------------------------------

    /// The two buttons beside BlueEditor's Find box.
    pub(crate) fn lay_find19(&mut self) {
        if self.look.search_in_tabs.is_none() || self.show_start || self.tabs.is_empty() {
            return;
        }
        let s = self.search;
        // 125 %: icon and arrow x 1307–1345 (box from 1350), the options at x 1481.
        let w = self.px(32.8);
        let h = self.px(22.4);
        let y = (s[1] + (s[3] - h) / 2.0).round();
        self.controls.push(Control {
            id: "menu.findKind19",
            kind: Kind::Row("findKinds", "", true),
            r: [s[0] - w - self.px(4.0), y, w, h],
        });
        let w = self.px(16.0);
        self.controls.push(Control {
            id: "menu.findMore19",
            kind: Kind::Small("more3"),
            r: [s[0] + s[2] + self.px(8.0), y, w, h],
        });
    }

    /// Search bookmarks or comments too: the results show in the Advanced Search pane.
    /// `true` when it ran.
    pub(crate) fn find_wide19(&mut self) -> bool {
        if !(self.r19.find_bookmarks || self.r19.find_comments)
            || self.search_text.trim().is_empty()
        {
            return false;
        }
        self.search9.query.clone_from(&self.search_text);
        self.open_search9();
        let (case, word) = self.find_options8();
        self.search9.focus = false;
        self.search9.in_folder = false;
        self.search9.case = case;
        self.search9.marks = self.find_marks8();
        self.search9.whole = word;
        self.search9.bookmarks = self.r19.find_bookmarks;
        self.search9.comments = self.r19.find_comments;
        self.run_search9();
        true
    }

    /// Width of the Advanced Search pane when it shows (logical px).
    pub(crate) fn search_pane19(&self) -> f32 {
        if self.search9.open {
            super::search9::PANE_W
        } else {
            0.0
        }
    }

    /// Another pane takes the place of Advanced Search.
    pub(crate) fn drop_search19(&mut self) {
        self.search9.open = false;
        self.search9.focus = false;
    }

    // ---- Commands -----------------------------------------------------------------------------

    pub(crate) fn enabled19(&self, id: &str) -> Option<bool> {
        match id {
            "menu.touch19" | "menu.create19" | "menu.findKind19" | "menu.findMore19"
            | "nav.security" | "nav.fields" => Some(true),
            "comment.keep" => Some(self.one_shot19().is_some()),
            _ => None,
        }
    }

    /// Rows of a round 19 menu.
    pub(crate) fn menu19(&self, id: &str) -> Option<Vec<MenuItem>> {
        let item = |key: &str, cmd: &str, checked: bool| MenuItem {
            label: self.t(key),
            choice: Choice::Command(cmd.to_owned()),
            checked,
            dim: false,
        };
        let touch = self.prefs6.prefs.touch;
        let (case, word) = self.find_options8();
        Some(match id {
            "menu.touch19" => vec![
                item("pdfRound19.mouseMode", "touch19.off", !touch),
                item("pdfRound19.touchMode", "touch19.on", touch),
            ],
            "menu.create19" => vec![
                item("pdfRound19.fromPicture", "create19.picture", false),
                item("pdfRound19.fromClipboard", "create19.clipboard", false),
                item("pdfRound19.blankPage", "create19.blank", false),
            ],
            "menu.findKind19" => vec![
                item("pdfSearch9.menu", "search.advanced", false),
                item("pdfRound19.searchReplace", "find19.replace", false),
                item("pdfRound19.searchRedact", "find19.redact", false),
                item(
                    "pdfRound19.searchHighlight",
                    "comment.searchHighlight",
                    false,
                ),
            ],
            "menu.findMore19" => vec![
                item("pdfPanels.wholeWords", "find.word", word),
                item("pdfPanels.matchCase", "find.case", case),
                item("pdfPanels.ignoreMarks", "find.marks", self.find_marks8()),
                item(
                    "pdfRound19.includeBookmarks",
                    "find19.bookmarks",
                    self.r19.find_bookmarks,
                ),
                item(
                    "pdfRound19.includeComments",
                    "find19.comments",
                    self.r19.find_comments,
                ),
                item(
                    "pdfRound19.highlightAll",
                    "find19.all",
                    self.prefs6.prefs.find_all,
                ),
            ],
            "fields19.sort" => {
                let o = self.r19.order;
                vec![
                    item(
                        "pdfRound19.alphabetic",
                        "fields19.alpha",
                        o == FieldOrder::Alphabetic,
                    ),
                    item("pdfRound19.tabOrder", "fields19.tab", o == FieldOrder::Tab),
                ]
            }
            _ => return None,
        })
    }

    /// Round 19's commands: `true` when handled.
    pub(crate) fn command19(&mut self, cmd: &str, m: &dyn TextMeasure) -> bool {
        match cmd {
            "comment.keep" => {
                if let Some(t) = self.one_shot19() {
                    let on = !self.kept19(t);
                    self.r19.keep.insert(t, on);
                }
            }
            "touch19.on" | "touch19.off" => {
                self.prefs6.prefs.touch = cmd == "touch19.on";
                self.requests
                    .push(ReaderRequest::SavePreferences(self.preferences()));
                self.relayout(m);
            }
            "create19.picture" => self.requests.push(ReaderRequest::PickFile {
                purpose: "create19".into(),
                filters: vec![(self.t("pdfRound19.pictures"), "*.png;*.jpg;*.jpeg".into())],
            }),
            "create19.clipboard" => self
                .requests
                .push(ReaderRequest::Command("host.clipboardImage".into())),
            "create19.blank" => {
                let name = format!("{}.pdf", self.t("pdfEditor.untitled"));
                self.requests.push(ReaderRequest::OpenDocument {
                    name,
                    bytes: crate::editor_actions::blank_pdf(),
                });
            }
            "find19.replace" => self
                .requests
                .push(ReaderRequest::Command("ed.searchReplace".into())),
            "find19.redact" => self
                .requests
                .push(ReaderRequest::Command("prot.searchRedact".into())),
            "find19.bookmarks" => self.r19.find_bookmarks = !self.r19.find_bookmarks,
            "find19.comments" => self.r19.find_comments = !self.r19.find_comments,
            "find19.all" => {
                self.prefs6.prefs.find_all = !self.prefs6.prefs.find_all;
                let save = ReaderRequest::SavePreferences(self.preferences());
                self.requests.push(save);
            }
            "fields19.alpha" => self.r19.order = FieldOrder::Alphabetic,
            "fields19.tab" => self.r19.order = FieldOrder::Tab,
            "nav.security" => self.toggle_panel(Panel::Security),
            "nav.fields" => self.toggle_panel(Panel::Fields),
            "nav.refs35" => self.toggle_panel(Panel::Refs),
            "ref35.byLabel" => self.ref_order35(true),
            "ref35.byOrder" => self.ref_order35(false),
            "nav.articles" => self.toggle_panel(Panel::Articles),
            _ => return false,
        }
        true
    }

    /// A picture for Create PDF; `true` when it was ours.
    pub(crate) fn file_picked19(
        &mut self,
        purpose: &str,
        path: &std::path::Path,
        bytes: &[u8],
    ) -> bool {
        let (name, png) = match purpose {
            "create19" => (
                path.file_stem()
                    .map_or_else(|| "picture".into(), |s| s.to_string_lossy().into_owned()),
                Some(bytes.to_vec()),
            ),
            "clipboardImage" => (
                self.t("pdfEditor.clipboardName"),
                bo_raster::codecs::decode_dib(bytes).and_then(bo_raster::rgba_to_png),
            ),
            _ => return false,
        };
        match png
            .ok_or_else(|| self.t("pdfEditor.noClipboardImage"))
            .and_then(|p| crate::editor_more::picture_pdf(&p))
        {
            Ok(bytes) => self.requests.push(ReaderRequest::OpenDocument {
                name: format!("{name}.pdf"),
                bytes,
            }),
            Err(e) => self.status = e,
        }
        true
    }

    // ---- Security and Fields panels -----------------------------------------------------------

    /// Tools of the Fields panel.
    pub(crate) fn panel_tool19(&mut self, id: &str, b: [f32; 4]) -> bool {
        match id {
            "fields19.sort" => {
                if let Some(items) = self.menu19(id) {
                    self.menu_at(items, b, "fields19.sort");
                }
            }
            "fields19.order" => self
                .requests
                .push(ReaderRequest::Command("fld19.orderMenu".into())),
            _ => return false,
        }
        true
    }

    /// A press (`context`: with the right button) in one of the two panels.
    pub(crate) fn panel_press19(&mut self, x: f32, y: f32, context: bool) {
        let Some(row) = self
            .r19
            .rows
            .iter()
            .find(|(b, _)| inside(*b, x, y))
            .map(|r| r.1)
        else {
            return;
        };
        match row {
            Row19::Page(i) if !context => {
                if !self.r19.open_pages.remove(&i) {
                    self.r19.open_pages.insert(i);
                }
            }
            Row19::Field(i) => {
                let what = if context { "menu" } else { "select" };
                self.requests
                    .push(ReaderRequest::Command(format!("fld19.{what}.{i}")));
            }
            Row19::Details if !context => self
                .requests
                .push(ReaderRequest::Command("sec19.details".into())),
            Row19::Page(_) | Row19::Details => {}
        }
    }

    pub(crate) fn paint_security19(&mut self, p: &mut dyn Painter, r: [f32; 4]) {
        self.r19.rows.clear();
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let info = t.view.doc().security_info();
        let st = self.style(13.0, false);
        let q = |v: f32| self.px(v / 1.25);
        let line = |p: &mut dyn Painter, s: &str, x: f32, cy: f32, c: Rgba| {
            p.text(s, x, (cy - st.size * 1.33 / 2.0).round(), st, c);
        };
        p.push_clip(r[0], r[1], r[2], r[3]);
        let text = match &info {
            Some(_) => self.t("pdfRound19.encrypted"),
            None => self.t("pdfRound19.notEncrypted"),
        };
        line(p, &text, r[0] + q(9.0), r[1] + q(58.0), TEXT);
        let mut y = r[1] + q(88.0);
        if let Some(i) = &info {
            let allowed = |bit: u32| i.permissions & (1 << (bit - 1)) != 0;
            line(p, &i.algorithm, r[0] + q(25.0), y, TEXT);
            y += q(26.0);
            // Permission bits: ISO 32000-1, table 22.
            for (key, bit) in [
                ("pdfEditor10.printing", 3),
                ("pdfEditor10.changing", 4),
                ("pdfEditor10.copying", 5),
                ("pdfEditor10.commenting", 6),
                ("pdfEditor10.fillingFields", 9),
                ("pdfEditor10.assembly", 11),
            ] {
                let state = self.t(if allowed(bit) {
                    "pdfEditor10.allowed"
                } else {
                    "pdfEditor10.notAllowed"
                });
                let name = self.t(key);
                let name = name.trim_end_matches(':');
                line(p, &format!("{name}: {state}"), r[0] + q(25.0), y, TEXT);
                y += q(24.0);
            }
        }
        let link = self.t("pdfRound19.permissionDetails");
        line(p, &link, r[0] + q(25.0), y, LINK);
        p.pop_clip();
        self.r19.rows.push((
            [r[0] + q(25.0), y - q(12.0), r[2] - q(30.0), q(24.0)],
            Row19::Details,
        ));
    }

    /// The document's fields by page, and the tools above them (the caller draws those).
    pub(crate) fn paint_fields19(&mut self, p: &mut dyn Painter, r: [f32; 4]) {
        self.r19.rows.clear();
        let Some(t) = self.tabs.get(self.active) else {
            return;
        };
        let doc = t.view.doc();
        let key = (t.key_base, doc.edit_count());
        let fields = match self.r19.list.take() {
            Some((k, list)) if k == key => list,
            _ => doc.form_fields(),
        };
        let mut pages: Vec<usize> = fields.iter().map(|f| f.page).collect();
        pages.sort_unstable();
        pages.dedup();
        let st = self.style(14.0, false);
        let q = |v: f32| self.px(v / 1.25);
        let ink = Ink {
            ink: self.look.label_ink,
            accent: self.look.label_ink,
        };
        let sep = r[1] + q(72.0);
        p.fill_rect(r[0] + q(10.0), sep, r[2] - q(19.0), 1.0, LINE);
        p.push_clip(r[0], sep + 1.0, r[2], r[3] - (sep + 1.0 - r[1]));
        let pitch = q(24.0) + self.px(self.touch19(6.0));
        let is = q(20.0);
        let mut y = r[1] + q(90.0) - t.panel_scroll;
        let mut rows = Vec::new();
        let ty = |y: f32| (y + (pitch - st.size * 1.33) / 2.0).round();
        let iy = |y: f32| (y + (pitch - is) / 2.0).round();
        for page in pages {
            let open = self.r19.open_pages.contains(&page);
            // Box with + or −.
            let (cx, cy, h) = (
                (r[0] + q(13.0)).round() + 0.5,
                (y + pitch / 2.0).round() + 0.5,
                q(5.0).round(),
            );
            p.path(
                &super::rounded(cx - h, cy - h, 2.0 * h, 2.0 * h, 0.0),
                Some(WHITE),
                Some((Rgba(150, 150, 150, 255), 1.0)),
            );
            p.fill_rect(cx - h + 2.5, cy - 0.5, 2.0 * h - 5.0, 1.0, TEXT);
            if !open {
                p.fill_rect(cx - 0.5, cy - h + 2.5, 1.0, 2.0 * h - 5.0, TEXT);
            }
            reader_icons::draw(p, "fieldsPage", r[0] + q(25.0), iy(y), is, ink);
            let label = self
                .t("pdfRound19.page")
                .replace("{n}", &(page + 1).to_string());
            p.text(&label, r[0] + q(51.0), ty(y), st, TEXT);
            rows.push(([r[0], y, r[2], pitch], Row19::Page(page)));
            y += pitch;
            if !open {
                continue;
            }
            let mut list = tab_sorted(&fields, page, &doc.tab_order(page));
            if self.r19.order == FieldOrder::Alphabetic {
                list.sort_by_key(|(_, f)| f.name.to_lowercase());
            }
            for (i, f) in list {
                let sel = self.r19.field == Some(i);
                if sel {
                    let x = r[0] + q(71.0);
                    let w = self.width_of(&f.name, st) + q(6.0);
                    p.fill_rect(x, y + 1.0, w, pitch - 2.0, PICKED);
                }
                reader_icons::draw(p, field_icon(f.kind), r[0] + q(48.0), iy(y), is, ink);
                let c = if sel { WHITE } else { TEXT };
                p.text(&f.name, r[0] + q(74.0), ty(y), st, c);
                rows.push(([r[0], y, r[2], pitch], Row19::Field(i)));
                y += pitch;
            }
        }
        p.pop_clip();
        self.r19.rows = rows;
        self.r19.list = Some((key, fields));
    }

    /// Width of the selected field's name.
    pub(crate) fn measure19(&mut self, m: &dyn TextMeasure) {
        let Some(name) = self
            .r19
            .field
            .and_then(|i| self.r19.list.as_ref()?.1.get(i))
            .map(|f| f.name.clone())
        else {
            return;
        };
        let st = self.style(14.0, false);
        self.measure(m, &name, st);
    }

    /// The arrow of the touch mode button, drawn over the title bar.
    pub(crate) fn paint_quick19(&self, p: &mut dyn Painter) {
        let Some(r) = self.control_rect("menu.touch19") else {
            return;
        };
        let s = self.px(3.2);
        let x = r[0] + self.px(self.quick_step19()) - self.px(3.2);
        let ink = if self.profile.is_some() && !self.quick_below27() {
            WHITE
        } else {
            self.look.label_ink
        };
        super::tri(p, x, r[1] + r[3] / 2.0 - s / 2.0, s, ink);
    }
}

#[cfg(test)]
#[path = "reader_r19_tests.rs"]
mod tests;
