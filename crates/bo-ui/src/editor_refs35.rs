//! Cross References (round 35): marks with one label on several places of the document, each
//! leading to the next. A click places a mark and a box for the label beside the first one;
//! further clicks place more, a double click or Enter ends the label, Esc gives it up. The panel
//! lists the labels and changes them. Behaviour measured on the reference editor.
use crate::editor_tools::{BoxTool, ToolAsk};
use crate::editor_window::{inside, EditorWindow};
use crate::popup::{Choice, MenuItem};
use crate::reader_window::{rounded, Ref35};
use crate::{Input, Key, Painter, TextMeasure, TextStyle};
use bo_pdfread::{FieldProps, FormField, REF_MARK};
use bo_render::Rgba;

/// What new marks look like: white on a dark orange of our own.
const FILL: [f32; 3] = [0.7, 0.33, 0.06];
const EDGE: [f32; 3] = [0.55; 3];
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const TEXT: Rgba = Rgba(30, 30, 30, 255);
const FRAME: Rgba = Rgba(150, 150, 150, 255);

/// The label being placed.
#[derive(Default)]
pub(crate) struct Refs35Edit {
    /// Page and top left corner (page points) of its marks.
    pub(crate) draft: Vec<(usize, [f32; 2])>,
    pub(crate) label: String,
    /// The label is still the one suggested: typing replaces it.
    fresh: bool,
    /// Width of the label in its box.
    width: f32,
    /// A press on the page or the label's box was used; so are its drag and release.
    held: bool,
    /// The tool was chosen when last looked at.
    chosen: bool,
    /// Looks saved with "Use Current Properties as New Defaults".
    look: Option<FieldProps>,
}

fn colour(c: [f32; 3]) -> Rgba {
    // In 0..=255 after the clamp.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgba(b(c[0]), b(c[1]), b(c[2]), 255)
}

impl EditorWindow {
    fn placing35(&self) -> bool {
        self.tools.tool == Some(BoxTool::CrossRef)
    }

    fn look35(&self) -> FieldProps {
        self.refs35.look.clone().unwrap_or_else(|| FieldProps {
            fill_color: Some(FILL),
            border_color: Some(EDGE),
            thickness: 1,
            text_color: [1.0; 3],
            font: "Helvetica".into(),
            ..FieldProps::default()
        })
    }

    fn label_style35(&self) -> TextStyle {
        TextStyle {
            size: 12.0 * self.ui_scale(),
            bold: false,
        }
    }

    /// Box of the label being typed: above the first mark, or below it without room.
    pub(crate) fn label_box35(&self) -> Option<[f32; 4]> {
        let &(page, [x, y]) = self.refs35.draft.first()?;
        let mark = [x, y, x + REF_MARK[0], y + REF_MARK[1]];
        let at = self.view()?.doc_rect_to_window(page, mark)?;
        let (area, s) = (self.doc_area(), self.ui_scale());
        let (w, h, gap) = (230.0 * s, 44.0 * s, 8.0 * s);
        let above = at[1] - gap - h;
        let top = if above < area[1] {
            at[1] + at[3] + gap
        } else {
            above
        };
        let end = (area[0] + area[2] - w).max(area[0]);
        let low = (area[1] + area[3] - h).max(area[1]);
        Some([at[0].clamp(area[0], end), top.clamp(area[1], low), w, h])
    }

    /// Clicks and keys while the tool is chosen; true when used.
    pub(crate) fn refs35_input(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        if !self.placing35() || !self.showing_doc() || self.organize_on() || self.r.modal_open() {
            return false;
        }
        let some = !self.refs35.draft.is_empty();
        match input {
            Input::Press { x, y, count, .. } => {
                let on_label = self.label_box35().is_some_and(|b| inside(b, *x, *y));
                if !on_label && !inside(self.doc_area(), *x, *y) {
                    return false;
                }
                self.refs35.held = true;
                if on_label {
                    self.refs35.fresh = false;
                } else if *count >= 2 && self.refs35.draft.len() > 1 {
                    self.finish_refs35();
                } else if *count < 2 {
                    self.place35(*x, *y, m);
                }
            }
            Input::Drag { .. } if self.refs35.held => {}
            Input::Release { .. } if self.refs35.held => self.refs35.held = false,
            Input::Context { x, y } if inside(self.doc_area(), *x, *y) => {
                if some {
                    let item = |key: &str, cmd: &str, dim| MenuItem {
                        label: self.t(key),
                        choice: Choice::Command(cmd.to_owned()),
                        checked: false,
                        dim,
                    };
                    let one = self.refs35.draft.len() < 2;
                    let items = vec![
                        item("pdfRefs35.done", "ref35.done", one),
                        item("pdfRefs35.cancel", "ref35.cancel", false),
                    ];
                    self.menu_items(items, [*x, *y, 0.0, 0.0]);
                }
            }
            Input::Text(s) if some => {
                if std::mem::take(&mut self.refs35.fresh) {
                    self.refs35.label.clear();
                }
                let typed = s.chars().filter(|c| !c.is_control());
                self.refs35.label.extend(typed);
                self.measure35(m);
            }
            Input::Key(Key::Backspace | Key::Delete, _) if some => {
                if std::mem::take(&mut self.refs35.fresh) {
                    self.refs35.label.clear();
                } else {
                    self.refs35.label.pop();
                }
                self.measure35(m);
            }
            Input::Key(Key::Letter('z'), k) if some && k.ctrl => {
                self.refs35.draft.pop();
            }
            Input::Key(Key::Enter, _) if some => {
                self.finish_refs35();
            }
            Input::Key(Key::Escape, _) => {
                if some {
                    self.refs35.draft.clear();
                } else {
                    self.tools.tool = None;
                }
            }
            _ => return false,
        }
        self.sync();
        true
    }

    fn measure35(&mut self, m: &dyn TextMeasure) {
        self.refs35.width = m.measure(&self.refs35.label, self.label_style35()).0;
    }

    /// A mark with its lower left corner at window point `x`, `y`, inside the page.
    fn place35(&mut self, x: f32, y: f32, m: &dyn TextMeasure) {
        let Some((page, px, py)) = self.view().and_then(|v| v.window_to_doc(x, y)) else {
            return;
        };
        let Some((b, free)) = self.view().map(|v| {
            let b = v.doc().page_box(page);
            ([b[2] - b[0], b[3] - b[1]], v.doc().free_ref_label())
        }) else {
            return;
        };
        let at = [
            px.min(b[0] - REF_MARK[0]).max(0.0),
            (py - REF_MARK[1]).min(b[1] - REF_MARK[1]).max(0.0),
        ];
        if self.refs35.draft.is_empty() {
            self.refs35.label = free;
            self.refs35.fresh = true;
            self.measure35(m);
        }
        self.refs35.draft.push((page, at));
    }

    /// The marks placed so far become a cross reference; a single one leads nowhere and goes.
    pub(crate) fn finish_refs35(&mut self) {
        let at = std::mem::take(&mut self.refs35.draft);
        if at.len() < 2 {
            return;
        }
        let (label, look) = (std::mem::take(&mut self.refs35.label), self.look35());
        match self.doc_edit(|d| d.add_ref_group(&label, &at, &look)) {
            Ok(label) => {
                self.r.refs35.selected = Some((label, None));
                self.after_doc_edit();
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// Another tool was chosen: what was placed stays.
    pub(crate) fn sync_refs35(&mut self) {
        if self.placing35() {
            self.refs35.chosen = true;
            return;
        }
        if !self.refs35.draft.is_empty() {
            self.finish_refs35();
        }
        if std::mem::take(&mut self.refs35.chosen) {
            let hint = self.t("pdfRefs35.hint");
            self.r.drop_hint35(&hint);
        }
    }

    /// The label selected in the panel and its marks, or the one mark selected.
    fn picked35(&mut self) -> Option<(bo_pdfread::RefGroup, Option<usize>)> {
        let (label, mark): Ref35 = self.r.refs35.selected.clone()?;
        let list = self.r.refs35();
        let g = list.iter().find(|g| g.label == label)?.clone();
        Some((g, mark))
    }

    fn picked_mark35(&mut self) -> Option<FormField> {
        let (g, k) = self.picked35()?;
        g.marks.get(k?).cloned()
    }

    /// Commands of the panel and of the menu over the page; false when `cmd` is not one.
    pub(crate) fn refs35_command(&mut self, cmd: &str) -> bool {
        let Some(what) = cmd.strip_prefix("ref35.") else {
            return false;
        };
        match what {
            "done" => self.finish_refs35(),
            "cancel" => self.refs35.draft.clear(),
            "show" => self.show35(),
            "menu" => {
                self.show35();
                self.menu35();
            }
            // The rest changes the document.
            _ if !self.r.enabled("ed.crossRef") => {}
            "new" => {
                if !self.placing35() {
                    self.choose_box_tool(BoxTool::CrossRef);
                }
            }
            "props" => {
                if let Some(f) = self.picked_mark35() {
                    self.open_field_props11(&f);
                }
            }
            "defaults" => {
                if let Some(f) = self.picked_mark35() {
                    self.refs35.look = self.view().map(|v| v.doc().field_props(&f));
                }
            }
            "rename" => {
                if let Some((g, _)) = self.picked35() {
                    let fields = vec![(self.t("pdfRefs35.label"), g.label)];
                    self.tools_dialog(ToolAsk::RefRename, "pdfRefs35.rename", fields);
                }
            }
            "delete" => {
                let Some((g, k)) = self.picked35() else {
                    return true;
                };
                let gone = match k {
                    Some(k) => g.marks.get(k..=k).unwrap_or_default().to_vec(),
                    None => g.marks,
                };
                match self.doc_edit(|d| d.delete_fields(&gone)) {
                    Ok(()) => {
                        self.r.refs35.selected = None;
                        self.after_doc_edit();
                    }
                    Err(e) => self.set_status(&e),
                }
            }
            _ => return false,
        }
        true
    }

    /// The answer of the Rename dialog.
    pub(crate) fn rename35(&mut self, label: &str) {
        let Some((g, k)) = self.picked35() else {
            return;
        };
        if label.trim().is_empty() || label.trim() == g.label {
            return;
        }
        match self.doc_edit(|d| d.rename_ref_group(&g, label)) {
            Ok(label) => {
                self.r.refs35.selected = Some((label, k));
                self.after_doc_edit();
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// Bring the selected mark into sight.
    fn show35(&mut self) {
        let Some(f) = self.picked_mark35() else {
            return;
        };
        if let Some(v) = self.r.view_mut() {
            v.go_to(f.page, Some((f.rect[1] - 40.0).max(0.0)));
        }
    }

    fn menu35(&mut self) {
        let mark = self.picked_mark35().is_some();
        let free = self.r.enabled("ed.crossRef");
        let item = |key: &str, cmd: &str, on: bool| MenuItem {
            label: self.t(key),
            choice: Choice::Command(cmd.to_owned()),
            checked: false,
            dim: !(on && free),
        };
        let items = vec![
            item("pdfEditor12.properties", "ref35.props", mark),
            item("pdfRefs35.renameMenu", "ref35.rename", true),
            item("pdfEditor12.delete", "ref35.delete", true),
            item("pdfEditor12.defaults", "ref35.defaults", mark),
        ];
        let (x, y) = self.r.refs35.at;
        self.menu_items(items, [x, y, 0.0, 0.0]);
    }

    /// The marks being placed with their label's box, and the mark selected in the panel.
    pub(crate) fn paint_refs35(&mut self, p: &mut dyn Painter) {
        if !self.showing_doc() || self.organize_on() {
            return;
        }
        let area = self.doc_area();
        if self.r.refs_open35() && self.refs35.draft.is_empty() {
            let picked = self.picked_mark35();
            let at = picked.and_then(|f| self.view()?.doc_rect_to_window(f.page, f.rect));
            if let Some(w) = at {
                let accent = self.accent();
                p.push_clip(area[0], area[1], area[2], area[3]);
                let b = rounded(w[0] - 2.0, w[1] - 2.0, w[2] + 4.0, w[3] + 4.0, 0.0);
                p.path(&b, None, Some((accent, 2.0)));
                p.pop_clip();
                self.r.paint_open_menu(p);
            }
        }
        if self.refs35.draft.is_empty() {
            return;
        }
        p.push_clip(area[0], area[1], area[2], area[3]);
        self.paint_marks35(p);
        self.paint_label35(p);
        p.pop_clip();
        self.r.paint_open_menu(p);
    }

    fn paint_marks35(&self, p: &mut dyn Painter) {
        let Some(v) = self.view() else { return };
        let look = self.look35();
        let label = self.refs35.label.trim();
        // The page keeps its own colours in dark mode.
        p.raw_colours(true);
        for &(page, [x, y]) in &self.refs35.draft {
            let mark = [x, y, x + REF_MARK[0], y + REF_MARK[1]];
            let Some(w) = v.doc_rect_to_window(page, mark) else {
                continue;
            };
            p.path(
                &rounded(w[0], w[1], w[2], w[3], 0.0),
                look.fill_color.map(colour),
                look.border_color.map(|c| (colour(c), 1.0)),
            );
            // As large as the box allows (about half an em a letter).
            let n = label.chars().count().max(1) as f32;
            let size = (w[3] * 0.72).min(w[2] * 0.9 / (n * 0.55));
            let st = TextStyle { size, bold: false };
            let tx = w[0] + (w[2] - n * size * 0.5).max(0.0) / 2.0;
            let ty = w[1] + (w[3] - size * 1.33) / 2.0;
            p.text(label, tx, ty, st, colour(look.text_color));
        }
        p.raw_colours(false);
    }

    fn paint_label35(&self, p: &mut dyn Painter) {
        let Some(b) = self.label_box35() else { return };
        let (s, st) = (self.ui_scale(), self.label_style35());
        p.path(
            &rounded(b[0], b[1], b[2], b[3], 3.0 * s),
            Some(Rgba(247, 247, 247, 255)),
            Some((self.accent(), 1.0)),
        );
        let ty = (b[1] + (b[3] - st.size * 1.33) / 2.0).round();
        let name = self.t("pdfRefs35.label");
        p.text(&name, b[0] + 10.0 * s, ty, st, TEXT);
        let field = [
            b[0] + 66.0 * s,
            b[1] + 10.0 * s,
            b[2] - 76.0 * s,
            b[3] - 20.0 * s,
        ];
        p.path(
            &rounded(field[0], field[1], field[2], field[3], 0.0),
            Some(WHITE),
            Some((FRAME, 1.0)),
        );
        p.push_clip(field[0] + 1.0, field[1], field[2] - 2.0, field[3]);
        // The end of a long label stays in sight.
        let room = field[2] - 12.0 * s;
        let x = field[0] + 5.0 * s - (self.refs35.width - room).max(0.0);
        if self.refs35.fresh {
            let w = self.refs35.width;
            let (top, tall) = (field[1] + 3.0 * s, field[3] - 6.0 * s);
            p.fill_rect(x, top, w, tall, Rgba(0, 120, 215, 255));
        }
        let ink = if self.refs35.fresh { WHITE } else { TEXT };
        p.text(&self.refs35.label, x, ty, st, ink);
        let caret = (x + self.refs35.width + 1.0).round();
        let tall = field[3] - 8.0 * s;
        p.fill_rect(caret, field[1] + 4.0 * s, 1.0_f32.max(s), tall, TEXT);
        p.pop_clip();
    }
}

#[cfg(test)]
#[path = "editor_refs35_tests.rs"]
mod tests;
