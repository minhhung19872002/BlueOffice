//! BlueDoc round 10 context menus of the document (docs/ui/REPORT.md "Vòng 10"), rows and
//! access keys as the reference shows them (posted right-clicks into its own instance, rows read
//! with UI Automation): on text, on a misspelt word (suggestions first), in a table, on a picture
//! and on a hyperlink, with the mini toolbar above the menu (below it when there is no room).
//! Rows the reference has and BlueDoc cannot do yet (Copy Link to Location, Read Aloud,
//! Translate, Synonyms) are left out rather than shown dead. A child module of the shell.
use super::{Choice, DocWindow, Menu, MenuItem, Request};
use crate::popup::MenuLook;
use crate::{Input, Painter, TextMeasure, TextStyle};
use bo_render::{PathSeg, Rgba};

/// Rows of an open context menu that BlueDoc draws itself and the mini toolbar.
pub(super) struct Ctx {
    /// The menu these belong to (its box): another menu opening hides them.
    menu: [f32; 4],
    /// Row of the "Paste Options:" heading, the next row holds the paste icons.
    paste_head: Option<usize>,
    /// The mini toolbar.
    bar: Option<MiniBar>,
    /// The hyperlink under the pointer (Open / Copy Hyperlink).
    link: Option<String>,
    /// Paste modes valid for the clipboard's content (indexes into `PASTE_MODES`).
    paste_modes: Vec<usize>,
    /// Rows whose icon BlueDoc draws itself (Font…, Paragraph…).
    glyphs: Vec<(usize, &'static str)>,
    /// Text typed in "Search the menus".
    query: String,
    /// The menu and its overlays while search results replace it.
    saved: Option<Saved>,
    /// The word under the pointer (paragraph, byte range) and its synonyms.
    syn: Option<((usize, usize, usize), Vec<String>)>,
}

#[cfg(test)]
impl Ctx {
    /// The mini toolbar's box.
    pub(super) fn bar_rect(&self) -> Option<[f32; 4]> {
        self.bar.as_ref().map(|b| b.rect)
    }

    /// Paste modes offered.
    pub(super) fn paste_modes(&self) -> &[usize] {
        &self.paste_modes
    }

    /// The box of mini toolbar button `id`.
    pub(super) fn button(&self, id: &str) -> Option<[f32; 4]> {
        let bar = self.bar.as_ref()?;
        bar.buttons.iter().find(|(b, _)| *b == id).map(|(_, r)| *r)
    }
}

/// The menu, its paste heading row and own-icon rows, kept while search results replace it.
type Saved = (Menu, Option<usize>, Vec<(usize, &'static str)>);

/// The mini toolbar: buttons with their boxes (window pixels).
struct MiniBar {
    rect: [f32; 4],
    buttons: Vec<(&'static str, [f32; 4])>,
    font: String,
    size: String,
    pressed: Option<usize>,
}

/// Paste option icons in the menu's paste row, as on the reference (keep source formatting,
/// merge formatting, keep text only).
const PASTE_MODES: [&str; 3] = ["paste.keep", "paste.merge", "paste.text"];

/// Reference measurements at 125 % (device pixels; scaled by `scale / 1.25`).
mod m {
    /// Gap between the mini toolbar and the menu.
    pub const GAP: f32 = 19.0;
    /// Mini toolbar size (text): 456 × 94; (picture) 114 × 94.
    pub const BAR: (f32, f32) = (456.0, 94.0);
    pub const BAR_PICTURE: (f32, f32) = (114.0, 94.0);
    /// In a table: 545 × 94 (Insert / Delete in place of Styles).
    pub const BAR_TABLE: (f32, f32) = (545.0, 94.0);
}

const BAR_FRAME: Rgba = Rgba(0xC6, 0xC6, 0xC6, 255);
const COMBO_FRAME: Rgba = Rgba(0xAB, 0xAB, 0xAB, 255);
const HEAD_FILL: Rgba = Rgba(0xE8, 0xE8, 0xE8, 255);
const HOVER: Rgba = Rgba(0xE5, 0xF1, 0xFB, 255);

/// One row being built.
struct Row {
    label: String,
    id: String,
    icon: Option<&'static str>,
    dim: bool,
    arrow: bool,
    sep: bool,
}

impl DocWindow {
    fn r10_label(&self, key: &str) -> String {
        self.strings.get(&format!("docCtx.{key}")).to_owned()
    }

    fn r10_row(&self, key: &str, id: &str, icon: Option<&'static str>) -> Row {
        Row {
            label: self.r10_label(key),
            id: id.to_owned(),
            icon,
            dim: false,
            arrow: false,
            sep: false,
        }
    }

    /// Open the context menu for window point (`x`, `y`) (right-click, Shift+F10, menu key).
    pub(super) fn r10_context_menu(&mut self, x: f32, y: f32, text: &dyn TextMeasure) {
        self.r10.pointer = (x, y);
        // A right-click outside the selection puts the caret there first (the menu is for what
        // is under the pointer: a hyperlink, a table cell), as on the reference.
        if let Some((page, px, py)) = self.r8_page_point(x, y) {
            if !self.r10_in_selection(page, px, py) {
                // As a click: a picture under the pointer is selected.
                self.view.run_command(bo_engine::edit::Command::Click {
                    page,
                    x: px,
                    y: py,
                    extend: false,
                    count: 1,
                });
            }
        }
        let f = self.view.format().clone();
        // Round 28: a selected shape can be cut and copied, as the reference.
        let selected = self.view.has_selection()
            || self
                .view
                .engine()
                .session()
                .and_then(bo_edit::Session::tools_shape)
                .is_some();
        let picture = f.picture.is_some() || f.picture_tools;
        let table = f.table.is_some();
        let link = f.link.clone().filter(|l| !l.is_empty());
        self.spell_menu = if picture {
            None
        } else {
            // Round 28: the reference does not ask for a capital at the start of a table
            // cell (its mouse-opened menu on "cell" has no correction).
            self.view
                .spell_at(x, y)
                .filter(|i| !(table && i.rule == Some("capitalize")))
        };
        // "Search the menus" box on top, as on the reference.
        let mut rows: Vec<Row> = vec![Row {
            label: String::new(),
            id: "ctx.none".into(),
            icon: None,
            dim: false,
            arrow: false,
            sep: false,
        }];
        // A misspelt word: its corrections, then Ignore All / Add to Dictionary.
        if let Some(info) = self.spell_menu.clone() {
            for (i, s) in info.suggestions.iter().take(5).enumerate() {
                rows.push(Row {
                    label: s.clone(),
                    id: format!("spell.use.{i}"),
                    icon: None,
                    dim: false,
                    arrow: false,
                    sep: false,
                });
            }
            if info.suggestions.is_empty() {
                let mut r = self.r10_row("noSuggestions", "ctx.none", None);
                r.dim = true;
                rows.push(r);
            }
            if info.rule.is_none() {
                let mut r = self.r10_row("ignoreAll", "spell.ignoreAll", None);
                r.sep = true;
                rows.push(r);
                rows.push(self.r10_row("addDictionary", "spell.addToDictionary", None));
            }
        }
        let first = rows.len() - 1;
        let mut cut = self.r10_row("cut", "edit.cut", Some("edit.cut"));
        cut.dim = !selected;
        cut.sep = first > 0;
        rows.push(cut);
        let mut copy = self.r10_row("copy", "edit.copy", Some("edit.copy"));
        copy.dim = !selected;
        rows.push(copy);
        // Round 28: Copy as Markdown after Copy (not for pictures or shapes).
        if !picture && !self.context.shape {
            rows.push(Row {
                label: self.r28_t("doc28.copyMarkdown", "Copy as &Markdown"),
                id: "r28.copyMarkdown".into(),
                icon: None,
                dim: !selected,
                arrow: false,
                sep: false,
            });
        }
        let head = rows.len();
        // Only the paste options the clipboard's content allows (text only: Keep Text Only).
        let (internal, html, plain) = self.r10.clip_kinds;
        let paste_modes: Vec<usize> = if internal || html {
            vec![0, 1, 2]
        } else if plain {
            vec![2]
        } else {
            Vec::new()
        };
        let mut paste = self.r10_row("pasteOptions", "ctx.none", Some("edit.paste"));
        paste.dim = paste_modes.is_empty();
        rows.push(paste);
        if !paste_modes.is_empty() {
            rows.push(Row {
                label: String::new(),
                id: "ctx.pasteRow".into(),
                icon: None,
                dim: false,
                arrow: false,
                sep: false,
            });
        }
        let mut glyphs: Vec<(usize, &'static str)> = Vec::new();
        let syn = if picture {
            None
        } else {
            self.r10_word_synonyms(x, y)
        };
        // Round 28: the reference's rows by context, in its order (UI Automation on its
        // menus, docs/ui/REPORT.md "Vòng 28"): what is under the caret decides the middle
        // groups — a field, a hyperlink, a comment, a list paragraph, a tracked change, an
        // equation, a table cell, a misspelt word, a header — and objects have their own.
        // The click above may have just selected a shape (the context is refreshed later).
        let shape = self.context.shape
            || self
                .view
                .engine()
                .session()
                .and_then(bo_edit::Session::tools_shape)
                .is_some();
        let header = self.context.story.is_some();
        let equation = self.context.equation && !picture && !shape;
        // A grammar / capitalisation flag keeps the context's own rows.
        let spelled = self.spell_menu.as_ref().is_some_and(|i| i.rule.is_none());
        let field_rows = self.r23_ctx_rows(0);
        let list_rows = self.r28_list_rows();
        let change_rows = self.r28_change_rows();
        let comment = self.view.comment_at_caret().is_some();
        let row = |label: String, id: &str, sep: bool| Row {
            label,
            id: id.to_owned(),
            icon: None,
            dim: false,
            arrow: false,
            sep,
        };
        let sub = |label: String, id: &str, sep: bool| Row {
            label,
            id: id.to_owned(),
            icon: None,
            dim: false,
            arrow: true,
            sep,
        };
        let dim = |label: String, id: &str, sep: bool| Row {
            label,
            id: id.to_owned(),
            icon: None,
            dim: true,
            arrow: false,
            sep,
        };
        let t = |k: &str, en: &str| self.r28_t(k, en);
        if !picture && !shape && !header {
            rows.push(row(
                t("doc28.copyLinkLocation", "Copy Lin&k to Location..."),
                "r28.copyLinkLocation",
                true,
            ));
        }
        // Font… / Paragraph… with their own icons.
        let font_para = |rows: &mut Vec<Row>, glyphs: &mut Vec<(usize, &'static str)>| {
            let mut r = self.r10_row("font", "format.fontDialog", None);
            r.sep = true;
            glyphs.push((rows.len(), "ctx.font"));
            rows.push(r);
            glyphs.push((rows.len(), "ctx.para"));
            rows.push(self.r10_row("paragraph", "format.paragraphSettings", None));
        };
        // Search "…", Synonyms ▸, Read Aloud, Translate.
        let lookup = |rows: &mut Vec<Row>, with_syn: bool| {
            // Round 28: Search "…" only for a selection (the reference's mouse-opened menu
            // on a caret has none).
            let search = if self.view.has_selection() {
                self.r24_ctx_rows(0)
            } else {
                Vec::new()
            };
            let start = rows.len();
            for (label, id) in search {
                rows.push(row(label, &id, false));
            }
            if with_syn && syn.is_some() {
                let mut r = self.r10_row("synonyms", "ctx.sub.syn", None);
                r.arrow = true;
                rows.push(r);
            }
            for (label, id) in self.r24_ctx_rows(1) {
                let mut r = row(label, &id, false);
                // The reference's Read Aloud is unavailable in a header.
                r.dim = header && id == "r24.readAloud";
                rows.push(r);
            }
            if let Some(r) = rows.get_mut(start) {
                r.sep = true;
            }
        };
        let link_comment = |rows: &mut Vec<Row>, link_row: bool| {
            if link_row {
                let mut r = self.r10_row("link", "insert.link", Some("insert.link"));
                r.sep = true;
                rows.push(r);
            }
            let mut r = self.r10_row("newComment", "review.newComment", Some("review.newComment"));
            r.sep = !link_row;
            r.dim = header;
            rows.push(r);
        };
        // Bring to Front ▸ / Send to Back ▸ / Group ▸, Link, Caption, Wrap Text ▸.
        let arrange = |rows: &mut Vec<Row>| {
            rows.push(Row {
                arrow: true,
                ..dim(t("doc28.group", "&Group"), "ctx.none", true)
            });
            rows.push(sub(
                t("doc28.bringToFront", "Bring to Fro&nt"),
                "r28.sub.front",
                false,
            ));
            rows.push(sub(
                t("doc28.sendToBack", "Send to Bac&k"),
                "r28.sub.back",
                false,
            ));
            let mut r = self.r10_row("link", "insert.link", Some("insert.link"));
            r.sep = true;
            rows.push(r);
            let mut r = self.r10_row("caption", "references.insertCaption", None);
            r.sep = true;
            rows.push(r);
            let mut r = self.r10_row("wrapText", "ctx.sub.wrap", None);
            r.arrow = true;
            rows.push(r);
        };
        if shape {
            let text_box = self.r28_shape_has_text();
            rows.push(row(
                if text_box {
                    t("doc28.editText", "Edit Te&xt")
                } else {
                    t("doc28.addText", "Add Te&xt")
                },
                "r28.shapeText",
                true,
            ));
            rows.push(row(
                t("doc28.editPoints", "&Edit Points"),
                "r29.editPoints",
                false,
            ));
            arrange(&mut rows);
            rows.push(row(self.r10_label("altText"), "picture.altText", true));
            rows.push(row(
                if text_box {
                    t("doc28.defaultTextBox", "Set as &Default Text Box Style")
                } else {
                    t("doc28.defaultShape", "Set as &Default Shape Style")
                },
                if text_box {
                    "r29.setDefaultTextBox"
                } else {
                    "r29.setDefaultShape"
                },
                false,
            ));
            rows.push(row(
                t("doc28.moreLayout", "More Layout Optio&ns..."),
                "picture.layoutOptions",
                false,
            ));
            rows.push(self.r10_row("formatShape", "fp21.formatShape", None));
        } else if picture {
            rows.push(dim(
                t("doc28.convertEquation", "Con&vert to Equation"),
                "ctx.none",
                true,
            ));
            rows.push(dim(
                t("doc28.convertAllEquations", "Convert &All to Equations"),
                "ctx.none",
                false,
            ));
            rows.push(dim(
                t("doc28.editPicture", "E&dit Picture"),
                "ctx.none",
                true,
            ));
            rows.push(row(
                t("doc28.saveAsPicture", "Save as Picture..."),
                "r28.saveAsPicture",
                false,
            ));
            let mut r = self.r10_row("changePicture", "r28.sub.change", None);
            r.arrow = true;
            rows.push(r);
            arrange(&mut rows);
            rows.push(row(self.r10_label("altText"), "picture.altText", true));
            rows.push(self.r10_row("sizePosition", "picture.layoutOptions", None));
            // Round 22: Format Picture… opens the Format Picture pane.
            rows.push(self.r10_row("formatPicture", "fp22.formatPicture", None));
        } else if spelled {
            // A misspelt word: Add to AutoCorrect ▸ after the dictionary rows; no Font… or
            // Synonyms (the reference's menu).
            if self.r28_spell_word().is_some() {
                let at = rows
                    .iter()
                    .position(|r| r.id == "edit.cut")
                    .unwrap_or(rows.len());
                rows.insert(
                    at,
                    sub(
                        t("doc28.addAutoCorrect", "Add to Auto&Correct"),
                        "r28.sub.autocorrect",
                        true,
                    ),
                );
                if let Some(p) = rows.get_mut(at + 1) {
                    p.sep = true;
                }
            }
            let start = rows.len();
            for (label, id) in self.r24_ctx_rows(1) {
                rows.push(row(label, &id, false));
            }
            if let Some(r) = rows.get_mut(start) {
                r.sep = true;
            }
            link_comment(&mut rows, link.is_none());
        } else if equation {
            rows.push(row(
                t("doc28.professional", "&Professional"),
                "eq.convert.professional",
                true,
            ));
            rows.push(row(
                t("doc28.linear", "&Linear"),
                "eq.convert.linear",
                false,
            ));
            rows.push(row(
                t("doc28.saveEquation", "&Save as New Equation..."),
                "r24.saveQuickPart",
                false,
            ));
            font_para(&mut rows, &mut glyphs);
        } else if !field_rows.is_empty() {
            for (i, (label, id)) in field_rows.into_iter().enumerate() {
                rows.push(row(label, &id, i == 0));
                if i == 0 {
                    rows.push(row(
                        t("doc28.editField", "&Edit Field..."),
                        "insert.quickParts.field",
                        false,
                    ));
                }
            }
            font_para(&mut rows, &mut glyphs);
        } else if !change_rows.is_empty() {
            for (i, (label, id)) in change_rows.into_iter().enumerate() {
                rows.push(row(label, &id, i == 0));
            }
            rows.push(row(
                t("doc28.trackChanges", "&Track Changes"),
                "review.trackChanges",
                false,
            ));
            link_comment(&mut rows, true);
        } else if table {
            lookup(&mut rows, true);
            let mut r = self.r10_row("insert", "ctx.sub.insert", None);
            r.arrow = true;
            r.sep = true;
            rows.push(r);
            rows.push(self.r10_row("deleteCells", "table.deleteCell", None));
            glyphs.push((rows.len(), "ctx.split"));
            rows.push(self.r10_row("splitCells", "table.splitCell", None));
            let mut r = self.r10_row("borderStyles", "ctx.sub.borders", None);
            r.arrow = true;
            r.sep = true;
            rows.push(r);
            glyphs.push((rows.len(), "ctx.textdir"));
            rows.push(self.r10_row("textDirection", "table.textDirection", None));
            glyphs.push((rows.len(), "ctx.props"));
            rows.push(self.r10_row("tableProperties", "table.properties", None));
            link_comment(&mut rows, true);
        } else {
            if link.is_some() {
                let mut r = self.r10_row("editLink", "insert.link", Some("insert.link"));
                r.sep = true;
                rows.push(r);
                rows.push(self.r10_row("openLink", "ctx.link.open", None));
                rows.push(self.r10_row("copyLink", "ctx.link.copy", None));
                rows.push(self.r10_row("removeLink", "ctx.link.remove", None));
            } else if comment {
                rows.push(row(
                    t("doc28.editComment", "&Edit Comment"),
                    "r28.editComment",
                    true,
                ));
                rows.push(row(
                    t("doc28.replyComment", "&Reply To Comment"),
                    "r28.replyComment",
                    false,
                ));
                rows.push(row(
                    self.r28_t("doc23.deleteComment", "Delete Comment"),
                    "review.deleteComment",
                    false,
                ));
                rows.push(row(
                    t("doc28.resolveComment", "Resol&ve Comment"),
                    "r28.resolveComment",
                    false,
                ));
            } else if !list_rows.is_empty() {
                for (i, (label, id, off)) in list_rows.into_iter().enumerate() {
                    let mut r = row(label, &id, i == 0);
                    r.dim = off;
                    rows.push(r);
                }
            }
            font_para(&mut rows, &mut glyphs);
            lookup(&mut rows, true);
            link_comment(&mut rows, link.is_none());
        }
        // Round 29: inside an equation the reference's menu has no "Search the menus" box.
        let head = if equation && rows.first().is_some_and(|r| r.label.is_empty()) {
            rows.remove(0);
            for g in &mut glyphs {
                g.0 -= 1;
            }
            head - 1
        } else {
            head
        };
        // Round 28: the object rows show their ribbon commands' icons, as the reference.
        for r in &mut rows {
            if r.icon.is_none() {
                r.icon = match r.id.as_str() {
                    "r28.shapeText" => Some("insert.textBox"),
                    "r28.sub.front" => Some("picture.bringForward"),
                    "r28.sub.back" => Some("picture.sendBackward"),
                    "references.insertCaption" => Some("references.insertCaption"),
                    "ctx.sub.wrap" => Some("picture.wrap"),
                    "picture.altText" => Some("picture.altText"),
                    "picture.layoutOptions" => Some("picture.position"),
                    "r28.sub.change" => Some("picture.change"),
                    "r28.copyLinkLocation" => Some("insert.link"),
                    "r28.editComment" | "r28.replyComment" => Some("review.newComment"),
                    "review.deleteComment" => Some("review.deleteComment"),
                    "r28.resolveComment" => Some("review.resolveComment"),
                    "review.accept" => Some("review.accept"),
                    "review.reject" => Some("review.reject"),
                    "review.trackChanges" => Some("review.trackChanges"),
                    "r24.readAloud" => Some("review.readAloud"),
                    "r24.translate" => Some("review.translate"),
                    "ctx.sub.syn" => Some("review.thesaurus"),
                    _ => None,
                };
            }
        }
        let items = rows
            .iter()
            .map(|r| MenuItem {
                label: r.label.clone(),
                choice: Choice::Command(r.id.clone()),
                checked: false,
                dim: r.dim,
            })
            .collect();
        let icons = rows.iter().map(|r| r.icon).collect();
        let seps = rows
            .iter()
            .enumerate()
            .filter(|(_, r)| r.sep)
            .map(|(i, _)| i)
            .collect();
        let arrows = rows.iter().map(|r| r.arrow).collect();
        // Rows 36 px and 342 px wide at 125 % (UI Automation on the reference's menu).
        let look = MenuLook {
            item_h: 36.0 / 1.25,
            min_w: 342.0 / 1.25,
            ..MenuLook::default()
        };
        let menu = Menu::open_with(items, [x, y - 2.0, 1.0, 0.0], self.size, self.scale, look)
            .with_decor(icons, seps)
            .with_arrows(arrows, self.theme.hover)
            .with_soft_shadow()
            .with_access_keys(text, false);
        let rect = menu.rect();
        self.menu = Some(menu);
        let bar = Some(self.r10_minibar(rect, picture, table, &f));
        self.r10.ctx = Some(Ctx {
            menu: rect,
            paste_head: Some(head),
            bar,
            link,
            paste_modes,
            glyphs,
            query: String::new(),
            saved: None,
            syn,
        });
    }

    /// Lay out the mini toolbar next to a menu at `menu` (above, else below).
    fn r10_minibar(
        &self,
        menu: [f32; 4],
        picture: bool,
        table: bool,
        f: &bo_edit::FormatState,
    ) -> MiniBar {
        let k = self.scale / 1.25;
        // Round 29: a shape's bar is Style, Fill, Outline, as the reference's.
        let shape = picture && self.r29_shape_selected();
        let (bw, bh) = if shape {
            (180.0, 94.0)
        } else if picture {
            m::BAR_PICTURE
        } else if table {
            m::BAR_TABLE
        } else {
            m::BAR
        };
        let (w, h) = ((bw * k).round(), (bh * k).round());
        let gap = (m::GAP * k).round();
        // On the click's side away from the menu, as the reference: above it when the menu
        // opens downward (and there is room), below the menu when it opens upward.
        let above = menu[1] - gap - h;
        let down = menu[1] + 1.0 >= self.r10.pointer.1 - (4.0 * k).round();
        let y = if down && above >= self.view_top() {
            above
        } else {
            menu[1] + menu[3] + gap
        };
        let x = menu[0].min((self.size.0 - w).max(0.0));
        let b = |id: &'static str, bx: f32, by: f32, bw: f32, bh: f32| {
            (
                id,
                [
                    x + (bx * k).round(),
                    y + (by * k).round(),
                    (bw * k).round(),
                    (bh * k).round(),
                ],
            )
        };
        let buttons = if table && !picture {
            vec![
                b("format.fontDialog", 5.0, 8.0, 102.0, 36.0),
                b("ctx.size", 107.0, 8.0, 68.0, 36.0),
                b("format.growStep", 175.0, 9.0, 32.0, 34.0),
                b("format.shrinkStep", 207.0, 9.0, 32.0, 34.0),
                b("format.bullets", 239.0, 9.0, 53.0, 34.0),
                b("format.numbering", 292.0, 9.0, 53.0, 34.0),
                b("format.bold", 5.0, 51.0, 32.0, 34.0),
                b("format.italic", 37.0, 51.0, 32.0, 34.0),
                b("format.highlight", 101.0, 51.0, 53.0, 34.0),
                b("format.color", 154.0, 51.0, 53.0, 34.0),
                b("format.painter", 313.0, 51.0, 32.0, 34.0),
                b("ctx.sub.insert", 346.0, 5.0, 58.0, 84.0),
                b("table.deleteCell", 404.0, 5.0, 58.0, 84.0),
                b("review.newComment", 463.0, 5.0, 77.0, 84.0),
            ]
        } else if shape {
            vec![
                b("shape.styleMore", 5.0, 5.0, 58.0, 84.0),
                b("shape.fill", 63.0, 5.0, 54.0, 84.0),
                b("shape.outline", 117.0, 5.0, 58.0, 84.0),
            ]
        } else if picture {
            vec![
                b("picture.quickStyles", 5.0, 5.0, 58.0, 84.0),
                b("picture.crop", 63.0, 5.0, 46.0, 84.0),
            ]
        } else {
            vec![
                b("format.fontDialog", 5.0, 8.0, 144.0, 36.0),
                b("ctx.size", 149.0, 8.0, 68.0, 36.0),
                b("format.growStep", 217.0, 9.0, 32.0, 34.0),
                b("format.shrinkStep", 249.0, 9.0, 32.0, 34.0),
                b("format.painter", 281.0, 9.0, 32.0, 34.0),
                b("format.bold", 5.0, 51.0, 32.0, 34.0),
                b("format.italic", 37.0, 51.0, 32.0, 34.0),
                b("format.underline", 69.0, 51.0, 32.0, 34.0),
                b("format.highlight", 101.0, 51.0, 53.0, 34.0),
                b("format.color", 154.0, 51.0, 53.0, 34.0),
                b("format.bullets", 207.0, 51.0, 53.0, 34.0),
                b("format.numbering", 260.0, 51.0, 53.0, 34.0),
                b("view.stylesPane", 314.0, 5.0, 58.0, 84.0),
                b("review.newComment", 373.0, 5.0, 77.0, 84.0),
            ]
        };
        let size = f.size_half_points.map_or_else(String::new, |h| {
            if h % 2 == 0 {
                (h / 2).to_string()
            } else {
                format!("{}.5", h / 2)
            }
        });
        MiniBar {
            rect: [x, y, w, h],
            buttons,
            // The theme's body font when the text has none of its own, as "Calibri (Body)".
            font: f.font.clone().unwrap_or_else(|| {
                self.view
                    .engine()
                    .session()
                    .map(|s| s.doc().theme_fonts.minor_latin.clone())
                    .filter(|n| !n.is_empty())
                    .map_or_else(String::new, |n| format!("{n} {}", self.r10_label("body")))
            }),
            size,
            pressed: None,
        }
    }

    /// Our context menu is the open menu.
    fn r10_ctx_open(&self) -> bool {
        match (&self.menu, &self.r10.ctx) {
            (Some(menu), Some(c)) => menu.rect() == c.menu,
            _ => false,
        }
    }

    /// Pointer input on the mini toolbar or the paste icons while our menu is open; `None`
    /// passes it on to the menu.
    pub(super) fn r10_menu_input(&mut self, input: &Input) -> Option<bool> {
        if !self.r10_ctx_open() {
            return None;
        }
        match input {
            Input::Text(t) if !t.chars().any(char::is_control) => {
                let mut q = self.r10.ctx.as_ref()?.query.clone();
                q.push_str(t);
                self.r10_search(&q);
                return Some(true);
            }
            Input::Key(crate::Key::Backspace, _) => {
                let mut q = self.r10.ctx.as_ref()?.query.clone();
                q.pop();
                self.r10_search(&q);
                return Some(true);
            }
            _ => {}
        }
        let ctx = self.r10.ctx.as_mut()?;
        match *input {
            Input::Press { x, y, .. } => {
                let bar = ctx.bar.as_mut()?;
                if !inside(bar.rect, x, y) {
                    return None;
                }
                bar.pressed = bar.buttons.iter().position(|(_, r)| inside(*r, x, y));
                Some(true)
            }
            Input::Release { x, y } => {
                let bar = ctx.bar.as_mut()?;
                let pressed = bar.pressed.take()?;
                let (id, r) = bar.buttons.get(pressed).copied()?;
                if !inside(r, x, y) {
                    return Some(true);
                }
                self.menu = None;
                self.r10.ctx = None;
                let id = if id == "ctx.size" {
                    "format.fontDialog"
                } else {
                    id
                };
                self.r10_run(id);
                Some(true)
            }
            _ => None,
        }
    }

    /// Run a context-menu row's command.
    fn r10_run(&mut self, id: &str) -> bool {
        self.action(id)
    }

    /// The round's context-menu commands (`None`: not one of them).
    pub(super) fn r10_action(&mut self, id: &str) -> Option<bool> {
        let ctx_link = self.r10.ctx.as_ref().and_then(|c| c.link.clone());
        Some(match id {
            "ctx.none" => false,
            "ctx.pasteRow" => {
                // The icon under the pointer (keep / merge / text).
                let (x, _) = self.r10.pointer;
                let modes = self
                    .r10
                    .ctx
                    .as_ref()
                    .map(|c| c.paste_modes.clone())
                    .unwrap_or_default();
                let i = self.r10_paste_icon_at(x).unwrap_or(0);
                self.r10.ctx = None;
                match modes.get(i) {
                    Some(&m) => self.action(PASTE_MODES[m]),
                    None => false,
                }
            }
            "ctx.link.open" => {
                if let Some(url) = ctx_link.filter(|u| is_web(u)) {
                    self.requests.push(Request::OpenUrl(url));
                }
                false
            }
            "ctx.link.copy" => {
                if let Some(url) = ctx_link {
                    self.requests.push(Request::SetClipboard {
                        text: url,
                        html: String::new(),
                        internal: String::new(),
                    });
                }
                false
            }
            "ctx.link.remove" => {
                // The whole link: select it first when the caret is only inside it.
                self.view.run_command(bo_engine::edit::Command::SetLink {
                    target: String::new(),
                    display: String::new(),
                })
            }
            "ctx.sub.insert" | "ctx.sub.wrap" | "ctx.sub.borders" => {
                self.r10_submenu(id);
                true
            }
            "ctx.sub.syn" => {
                self.r10.syn = self.r10.ctx.as_mut().and_then(|c| c.syn.take());
                self.r10_syn_menu();
                true
            }
            _ if id.starts_with("ctx.syn.") => {
                let i: usize = id["ctx.syn.".len()..].parse().ok()?;
                let ((para, a, b), words) = self.r10.syn.take()?;
                let word = words.get(i)?;
                self.view.replace_range(para, a, b, word)
            }
            _ => return None,
        })
    }

    /// Open the Insert (table) or Wrap Text (picture) sub-menu beside the row chosen.
    fn r10_submenu(&mut self, id: &str) {
        let rows: &[(&str, &str)] = if id == "ctx.sub.borders" {
            &[
                ("bordersAll", "table.bordersAll"),
                ("bordersOutside", "table.bordersOutside"),
                ("bordersInside", "table.bordersInside"),
                ("bordersNone", "table.bordersNone"),
                ("borderPainter", "table.borderPainter"),
            ]
        } else if id == "ctx.sub.insert" {
            &[
                ("insertAbove", "table.insertRowAbove"),
                ("insertBelow", "table.insertRowBelow"),
                ("insertLeft", "table.insertColumnLeft"),
                ("insertRight", "table.insertColumnRight"),
            ]
        } else {
            &[
                ("wrapInline", "picture.wrap.inline"),
                ("wrapSquare", "picture.wrap.square"),
                ("wrapTight", "picture.wrap.tight"),
                ("wrapThrough", "picture.wrap.through"),
                ("wrapTopBottom", "picture.wrap.topAndBottom"),
                ("wrapBehind", "picture.wrap.behind"),
                ("wrapFront", "picture.wrap.inFront"),
            ]
        };
        let anchor =
            self.r10
                .ctx
                .as_ref()
                .map_or([self.r10.pointer.0, self.r10.pointer.1, 1.0, 0.0], |c| {
                    let (x, y) = self.r10.pointer;
                    let _ = x;
                    [c.menu[0] + c.menu[2] - 2.0, y - 12.0, 1.0, 0.0]
                });
        let items = rows
            .iter()
            .map(|(k, id)| MenuItem {
                label: self.r10_label(k),
                choice: Choice::Command((*id).to_owned()),
                checked: false,
                dim: false,
            })
            .collect();
        self.menu = Some(Menu::open(items, anchor, self.size, self.scale));
        self.r10.ctx = None;
    }

    /// The word under window point (`x`, `y`) and its synonyms (thesaurus, English).
    fn r10_word_synonyms(&self, x: f32, y: f32) -> Option<((usize, usize, usize), Vec<String>)> {
        let (page, px, py) = self.r8_page_point(x, y)?;
        let at = bo_engine::nav::hit_test(self.view.engine().layout()?, page, px, py)?;
        let text = self.view.engine().session()?.para_text(at.para)?;
        let w = bo_spell::words(&text)
            .into_iter()
            .find(|r| r.start <= at.offset && at.offset <= r.end)?;
        let word = text.get(w.clone())?;
        if !word.chars().all(char::is_alphabetic) {
            return None;
        }
        let syn = crate::thesaurus10::synonyms(word, 8);
        (!syn.is_empty()).then_some(((at.para, w.start, w.end), syn))
    }

    /// The Synonyms sub-menu beside the context menu.
    fn r10_syn_menu(&mut self) {
        let Some((_, words)) = &self.r10.syn else {
            return;
        };
        let anchor =
            self.r10
                .ctx
                .as_ref()
                .map_or([self.r10.pointer.0, self.r10.pointer.1, 1.0, 0.0], |c| {
                    [
                        c.menu[0] + c.menu[2] - 2.0,
                        self.r10.pointer.1 - 12.0,
                        1.0,
                        0.0,
                    ]
                });
        let items = words
            .iter()
            .enumerate()
            .map(|(i, w)| MenuItem {
                label: w.clone(),
                choice: Choice::Command(format!("ctx.syn.{i}")),
                checked: false,
                dim: false,
            })
            .collect();
        self.menu = Some(Menu::open(items, anchor, self.size, self.scale));
        self.r10.ctx = None;
    }

    /// "Search the menus": rows of the commands whose names hold `q` (the menu again when
    /// it is empty).
    fn r10_search(&mut self, q: &str) {
        let Some(ctx) = self.r10.ctx.as_mut() else {
            return;
        };
        ctx.query = q.to_owned();
        if q.is_empty() {
            if let Some((menu, head, glyphs)) = ctx.saved.take() {
                ctx.menu = menu.rect();
                ctx.paste_head = head;
                ctx.glyphs = glyphs;
                self.menu = Some(menu);
            }
            return;
        }
        if ctx.saved.is_none() {
            if let Some(menu) = self.menu.take() {
                ctx.saved = Some((menu, ctx.paste_head.take(), std::mem::take(&mut ctx.glyphs)));
            }
        }
        let rect = ctx.saved.as_ref().map_or([0.0; 4], |s| s.0.rect());
        let needle = q.to_lowercase();
        let mut hits: Vec<(String, String)> = self
            .strings
            .with_prefix("commands.")
            .filter(|(k, v)| {
                let id = &k["commands.".len()..];
                [
                    "edit.",
                    "format.",
                    "insert.",
                    "layout.",
                    "references.",
                    "review.",
                    "view.",
                    "table.",
                ]
                .iter()
                .any(|p| id.starts_with(p))
                    && v.to_lowercase().contains(&needle)
            })
            .map(|(k, v)| (v.to_owned(), k["commands.".len()..].to_owned()))
            .collect();
        hits.sort();
        hits.dedup_by(|a, b| a.0 == b.0);
        hits.truncate(10);
        let mut items = vec![MenuItem {
            label: String::new(),
            choice: Choice::Command("ctx.none".into()),
            checked: false,
            dim: false,
        }];
        items.extend(hits.into_iter().map(|(label, id)| MenuItem {
            label,
            choice: Choice::Command(id),
            checked: false,
            dim: false,
        }));
        let look = MenuLook {
            item_h: 36.0 / 1.25,
            min_w: 342.0 / 1.25,
            ..MenuLook::default()
        };
        let menu = Menu::open_with(
            items,
            [rect[0], rect[1], 1.0, 0.0],
            self.size,
            self.scale,
            look,
        )
        .with_soft_shadow();
        if let Some(ctx) = self.r10.ctx.as_mut() {
            ctx.menu = menu.rect();
        }
        self.menu = Some(menu);
    }

    /// The theme the context menu is drawn with: dimmed rows light grey as on the reference.
    pub(super) fn r10_menu_theme(&self) -> std::borrow::Cow<'_, crate::theme::Theme> {
        if self.r10_ctx_open() {
            let mut t = self.theme.clone();
            t.text_muted = Rgba(0xA0, 0xA0, 0xA0, 255);
            std::borrow::Cow::Owned(t)
        } else {
            std::borrow::Cow::Borrowed(&self.theme)
        }
    }

    /// Which paste icon is at window x (the paste row).
    fn r10_paste_icon_at(&self, x: f32) -> Option<usize> {
        let menu = self.menu.as_ref()?;
        let rect = menu.rect();
        let k = self.scale / 1.25;
        let x0 = rect[0] + (46.0 * k).round();
        let step = (40.0 * k).round();
        let i = ((x - x0) / step).floor();
        (0.0..3.0).contains(&i).then_some(i as usize)
    }

    /// Draw the paste heading and icons over our menu, and the mini toolbar.
    pub(super) fn r10_paint_menu(&self, p: &mut dyn Painter) {
        if !self.r10_ctx_open() {
            return;
        }
        let (Some(menu), Some(ctx)) = (&self.menu, &self.r10.ctx) else {
            return;
        };
        let s = self.scale;
        let k = s / 1.25;
        let t = &self.theme;
        // "Search the menus" box in the first row (none inside an equation, round 29).
        if menu.items().first().is_some_and(|i| i.label.is_empty()) {
            let [rx, ry, rw, rh] = menu.row_rect(0);
            p.fill_rect(rx, ry, rw, rh, Rgba(255, 255, 255, 255));
            let inset = (6.0 * k).round();
            let (bx, by, bw, bh) = (
                rx + inset,
                ry + (3.0 * k).round(),
                rw - 2.0 * inset,
                rh - (6.0 * k).round(),
            );
            p.fill_rect(bx, by, bw, bh, Rgba(0xAB, 0xAB, 0xAB, 255));
            p.fill_rect(
                bx + 1.0,
                by + 1.0,
                bw - 2.0,
                bh - 2.0,
                Rgba(255, 255, 255, 255),
            );
            let style = TextStyle {
                size: (12.0 * s).round(),
                bold: false,
            };
            let (label, color) = if ctx.query.is_empty() {
                (self.r10_label("searchMenus"), Rgba(0x60, 0x60, 0x60, 255))
            } else {
                (ctx.query.clone(), t.text)
            };
            p.text(
                &label,
                bx + (7.0 * k).round(),
                by + (bh - style.size * 1.33) / 2.0,
                style,
                color,
            );
        }
        for (row, glyph) in &ctx.glyphs {
            let [rx, ry, _, rh] = menu.row_rect(*row);
            let size = (16.0 * s).round();
            own_icon(
                p,
                glyph,
                rx + (6.0 * s).round(),
                (ry + (rh - size) / 2.0).round(),
                size,
            );
        }
        if let Some(head) = ctx.paste_head {
            let [hx, hy, hw, hh] = menu.row_rect(head);
            let pad = (4.0 * s).round();
            let text_x = hx + (34.0 * s).round();
            p.fill_rect(
                text_x - (6.0 * s).round(),
                hy,
                hw - (text_x - hx) + (6.0 * s).round() - pad,
                hh,
                HEAD_FILL,
            );
            let style = TextStyle {
                size: (13.0 * s).round(),
                bold: true,
            };
            p.text(
                &self.r10_label("pasteOptions"),
                text_x,
                hy + (hh - style.size * 1.33) / 2.0,
                style,
                t.text,
            );
            let [_, ry, _, rh] = menu.row_rect(head + 1);
            let size = (24.0 * k).round();
            for (i, &mode) in ctx.paste_modes.iter().enumerate() {
                let ix = hx + (46.0 * k).round() + i as f32 * (40.0 * k).round();
                let iy = (ry + (rh - size) / 2.0).round();
                let hover = menu.hovered() == Some(head + 1)
                    && self.r10_paste_icon_at(self.r10.pointer.0) == Some(i);
                if hover {
                    p.fill_rect(ix - 4.0, iy - 4.0, size + 8.0, size + 8.0, HOVER);
                }
                paste_icon(p, ix, iy, size, mode);
            }
        }
        if let Some(bar) = &ctx.bar {
            self.r10_paint_bar(p, bar);
        }
    }

    fn r10_paint_bar(&self, p: &mut dyn Painter, bar: &MiniBar) {
        let s = self.scale;
        let t = &self.theme;
        let [x, y, w, h] = bar.rect;
        for (o, a) in [(3.0, 14u8), (2.0, 22), (1.0, 30)] {
            let o = (o * s).round();
            p.fill_rect(
                x - o + s,
                y - o + 2.0 * s,
                w + 2.0 * o,
                h + 2.0 * o,
                Rgba(0, 0, 0, a),
            );
        }
        p.fill_rect(x, y, w, h, BAR_FRAME);
        p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, Rgba(255, 255, 255, 255));
        let style = TextStyle {
            size: (12.0 * s).round(),
            bold: false,
        };
        let f = self.view.format();
        let (px, py) = self.r10.pointer;
        for (i, (id, r)) in bar.buttons.iter().enumerate() {
            let [bx, by, bw, bh] = *r;
            let hover = inside(*r, px, py);
            let on = match *id {
                "format.bold" => f.bold,
                "format.italic" => f.italic,
                "format.underline" => f.underline,
                "format.bullets" => f.bullets,
                "format.numbering" => f.numbering,
                _ => false,
            };
            if hover || on || bar.pressed == Some(i) {
                p.fill_rect(
                    bx,
                    by,
                    bw,
                    bh,
                    if on {
                        Rgba(0xC5, 0xC5, 0xC5, 255)
                    } else {
                        HOVER
                    },
                );
            }
            match *id {
                "format.fontDialog" | "ctx.size" => {
                    // A combo box: frame, value, drop-down arrow.
                    let inset = (2.0 * s).round();
                    let (cx, cy, cw, ch) =
                        (bx + inset, by + inset, bw - 2.0 * inset, bh - 2.0 * inset);
                    p.fill_rect(cx, cy, cw, ch, COMBO_FRAME);
                    p.fill_rect(
                        cx + 1.0,
                        cy + 1.0,
                        cw - 2.0,
                        ch - 2.0,
                        Rgba(255, 255, 255, 255),
                    );
                    let value = if *id == "ctx.size" {
                        &bar.size
                    } else {
                        &bar.font
                    };
                    p.push_clip(cx + 1.0, cy, cw - (22.0 * s).round(), ch);
                    p.text(
                        value,
                        cx + (5.0 * s).round(),
                        cy + (ch - style.size * 1.33) / 2.0,
                        style,
                        t.text,
                    );
                    p.pop_clip();
                    arrow_down(p, cx + cw - (12.0 * s).round(), cy + ch / 2.0, s, t.text);
                }
                "view.stylesPane"
                | "review.newComment"
                | "picture.quickStyles"
                | "picture.crop"
                | "shape.styleMore"
                | "shape.fill"
                | "shape.outline"
                | "ctx.sub.insert"
                | "table.deleteCell" => {
                    let size = (32.0 * s / 1.25 * 1.0).round();
                    let icon = match *id {
                        "review.newComment" => "review.newComment",
                        "view.stylesPane" => "styles",
                        "ctx.sub.insert" => "table.insertRowBelow",
                        "table.deleteCell" => "table.deleteRow",
                        other => other,
                    };
                    let ix = (bx + (bw - size) / 2.0).round();
                    if self.icons.has(icon) {
                        self.icons
                            .draw(p, icon, ix, by + (6.0 * s).round(), size, colors(t, true));
                    }
                    let label = match *id {
                        "shape.fill" => self.r28_t("doc29.fillBtn", "Fill"),
                        "shape.outline" => self.r28_t("doc29.outlineBtn", "Outline"),
                        "shape.styleMore" => self.r10_label("style"),
                        _ => String::new(),
                    };
                    let label = if !label.is_empty() {
                        label
                    } else {
                        self.r10_label(match *id {
                            "review.newComment" => "newCommentBtn",
                            "picture.crop" => "crop",
                            "picture.quickStyles" => "style",
                            "ctx.sub.insert" => "insertBtn",
                            "table.deleteCell" => "deleteBtn",
                            _ => "styles",
                        })
                    };
                    let mut ly = by + size + (10.0 * s).round();
                    for part in label.split(' ') {
                        let tw = part.chars().count() as f32 * style.size * 0.5;
                        p.text(part, (bx + (bw - tw) / 2.0).round(), ly, style, t.text);
                        ly += (style.size * 1.25).round();
                    }
                }
                _ => {
                    let size = (16.0 * s).round();
                    let main_w = (32.0 * s / 1.25).round();
                    let ix = (bx + (main_w - size) / 2.0).round();
                    let iy = (by + (bh - size) / 2.0).round();
                    glyph(p, &self.icons, t, id, ix, iy, size, s);
                    if bw > main_w + 1.0 {
                        arrow_down(
                            p,
                            bx + main_w + (8.0 * s / 1.25).round(),
                            by + bh / 2.0,
                            s,
                            t.text,
                        );
                    }
                }
            }
        }
    }
}

fn inside(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
}

fn is_web(u: &str) -> bool {
    let l = u.to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://") || l.starts_with("mailto:")
}

fn colors(t: &crate::theme::Theme, on: bool) -> crate::icons::IconColors {
    crate::icons::IconColors {
        ink: t.text,
        accent: t.accent,
        on: t.accent_on,
        tinted: on,
    }
}

fn arrow_down(p: &mut dyn Painter, cx: f32, cy: f32, s: f32, c: Rgba) {
    let (w, h) = ((4.0 * s).round(), (2.0 * s).round());
    p.path(
        &[
            PathSeg::M(cx - w, cy - h / 2.0),
            PathSeg::L(cx, cy + h),
            PathSeg::L(cx + w, cy - h / 2.0),
        ],
        None,
        Some((c, s.max(1.0))),
    );
}

/// A toolbar button's face: the shared icon when there is one, else a letter of our own
/// (bold B, italic I, underlined U, "A" over a colour bar for highlight / font colour).
#[allow(clippy::too_many_arguments)]
fn glyph(
    p: &mut dyn Painter,
    icons: &crate::icons::Icons,
    t: &crate::theme::Theme,
    id: &str,
    x: f32,
    y: f32,
    size: f32,
    s: f32,
) {
    // Letters of our own for the text buttons (dark, with the colour bars), shared icons else.
    let letter = matches!(
        id,
        "format.bold"
            | "format.italic"
            | "format.underline"
            | "format.highlight"
            | "format.color"
            | "format.growStep"
            | "format.shrinkStep"
    );
    if icons.has(id) && !letter {
        icons.draw(p, id, x, y, size, colors(t, true));
        return;
    }
    let style = TextStyle {
        size: (15.0 * s).round(),
        bold: matches!(id, "format.bold" | "format.underline" | "format.color"),
    };
    let (letter, bar) = match id {
        "format.bold" => ("B", None),
        "format.italic" => ("I", None),
        "format.underline" => ("U", Some(Rgba(0x26, 0x26, 0x26, 255))),
        "format.highlight" => ("ab", Some(Rgba(0xFF, 0xFF, 0x00, 255))),
        "format.color" => ("A", Some(Rgba(0xFF, 0x00, 0x00, 255))),
        "format.growStep" | "format.shrinkStep" => {
            // A large / small "A" with a little triangle up / down at its top right.
            let grow = id == "format.growStep";
            let st = TextStyle {
                size: ((if grow { 17.0 } else { 13.0 }) * s).round(),
                bold: false,
            };
            let ink = Rgba(0x26, 0x26, 0x26, 255);
            let ty = y + size - st.size * 1.15;
            p.text("A", x, ty, st, ink);
            let (ax, ay, aw) = (x + size * 0.85, y + size * 0.2, (3.0 * s).round());
            let tip = if grow { ay - aw } else { ay + aw };
            p.path(
                &[
                    PathSeg::M(ax - aw, ay),
                    PathSeg::L(ax, tip),
                    PathSeg::L(ax + aw, ay),
                    PathSeg::Z,
                ],
                Some(ink),
                None,
            );
            return;
        }
        _ => ("", None),
    };
    let ty = y + (size - style.size * 1.33) / 2.0 - (2.0 * s).round();
    // Dark letters as the reference's (its B / I / U are near black, B bold).
    let ink = Rgba(0x26, 0x26, 0x26, 255);
    let _ = t;
    p.text(letter, x + (2.0 * s).round(), ty, style, ink);
    if let Some(c) = bar {
        let h = if id == "format.underline" {
            1.0
        } else {
            (3.0 * s).round()
        };
        p.fill_rect(x, (y + size - h).round(), size, h, c);
    }
}

/// Row icons of our own drawing: Font… (a capital A over a baseline) and Paragraph… (lines
/// beside a pilcrow).
fn own_icon(p: &mut dyn Painter, name: &str, x: f32, y: f32, size: f32) {
    let u = size / 16.0;
    let ink = Rgba(0x44, 0x44, 0x44, 255);
    let w = u.max(1.0);
    if matches!(name, "ctx.split" | "ctx.props") {
        // A grid: split cells (one cell with a dividing line) / table properties (2 × 2).
        p.fill_rect(x + 2.0 * u, y + 3.0 * u, 12.0 * u, w, ink);
        p.fill_rect(x + 2.0 * u, y + 13.0 * u, 12.0 * u, w, ink);
        p.fill_rect(x + 2.0 * u, y + 3.0 * u, w, 10.0 * u, ink);
        p.fill_rect(x + 14.0 * u, y + 3.0 * u, w, 10.0 * u + w, ink);
        p.fill_rect(x + 8.0 * u, y + 3.0 * u, w, 10.0 * u, ink);
        if name == "ctx.props" {
            p.fill_rect(x + 2.0 * u, y + 8.0 * u, 12.0 * u, w, ink);
        }
        return;
    }
    if name == "ctx.textdir" {
        // Lines of text turned upright with an arrow down beside them.
        for i in 0..3 {
            p.fill_rect(
                x + (2.0 + 3.0 * i as f32) * u,
                y + 2.0 * u,
                w,
                10.0 * u,
                ink,
            );
        }
        p.fill_rect(x + 12.0 * u, y + 2.0 * u, w, 11.0 * u, ink);
        p.path(
            &[
                PathSeg::M(x + 10.0 * u, y + 11.0 * u),
                PathSeg::L(x + 12.5 * u, y + 14.0 * u),
                PathSeg::L(x + 15.0 * u, y + 11.0 * u),
            ],
            None,
            Some((ink, w)),
        );
        return;
    }
    if name == "ctx.font" {
        p.path(
            &[
                PathSeg::M(x + 3.0 * u, y + 13.0 * u),
                PathSeg::L(x + 8.0 * u, y + 2.0 * u),
                PathSeg::L(x + 13.0 * u, y + 13.0 * u),
                PathSeg::M(x + 5.0 * u, y + 9.0 * u),
                PathSeg::L(x + 11.0 * u, y + 9.0 * u),
            ],
            None,
            Some((ink, w * 1.3)),
        );
    } else {
        for (i, len) in [10.0, 10.0, 7.0, 10.0].iter().enumerate() {
            p.fill_rect(x + u, y + (3.0 + 3.0 * i as f32) * u, len * u, w, ink);
        }
        p.fill_rect(x + 13.0 * u, y + 2.0 * u, w, 12.0 * u, ink);
        p.fill_rect(x + 11.0 * u, y + 2.0 * u, 3.0 * u, 3.0 * u, ink);
    }
}

/// Paste option icons of our own: a clipboard with a page (keep source formatting), with a
/// brush mark (merge) and with an "A" (text only).
fn paste_icon(p: &mut dyn Painter, x: f32, y: f32, size: f32, kind: usize) {
    let u = size / 24.0;
    let board = Rgba(0x8A, 0x6A, 0x3A, 255);
    let clip = Rgba(0xF0, 0xB4, 0x3C, 255);
    let ink = Rgba(0x44, 0x44, 0x44, 255);
    p.fill_rect(x + 3.0 * u, y + 3.0 * u, 14.0 * u, 18.0 * u, board);
    p.fill_rect(x + 4.0 * u, y + 4.0 * u, 12.0 * u, 16.0 * u, clip);
    p.fill_rect(x + 7.0 * u, y + 2.0 * u, 6.0 * u, 3.0 * u, ink);
    p.fill_rect(x + 10.0 * u, y + 10.0 * u, 12.0 * u, 13.0 * u, ink);
    p.fill_rect(
        x + 11.0 * u,
        y + 11.0 * u,
        10.0 * u,
        11.0 * u,
        Rgba(255, 255, 255, 255),
    );
    match kind {
        0 => {
            for k in 0..3 {
                p.fill_rect(
                    x + 13.0 * u,
                    y + (14.0 + 2.5 * k as f32) * u,
                    6.0 * u,
                    u.max(1.0),
                    ink,
                );
            }
        }
        1 => {
            p.fill_rect(
                x + 13.0 * u,
                y + 13.0 * u,
                6.0 * u,
                3.0 * u,
                Rgba(0x2B, 0x7C, 0xD3, 255),
            );
            p.fill_rect(x + 15.0 * u, y + 16.0 * u, 2.0 * u, 4.0 * u, ink);
        }
        _ => {
            p.path(
                &[
                    PathSeg::M(x + 12.5 * u, y + 21.0 * u),
                    PathSeg::L(x + 16.0 * u, y + 12.5 * u),
                    PathSeg::L(x + 19.5 * u, y + 21.0 * u),
                    PathSeg::M(x + 13.8 * u, y + 18.0 * u),
                    PathSeg::L(x + 18.2 * u, y + 18.0 * u),
                ],
                None,
                Some((ink, u.max(1.0))),
            );
        }
    }
}
