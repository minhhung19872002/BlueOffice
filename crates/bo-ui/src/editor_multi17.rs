//! Selecting several comments and the Format pane's Arrange section for them (BlueEditor round
//! 17), measured on the reference editor (`docs/ui/REPORT-editor.md`, "Vòng 17").
//!
//! Select Annotation drags a frame that picks every comment it touches; Ctrl+click adds or
//! removes one. The first picked comment (filled handles) is what Alignment and Match Size go
//! by, Distribute spaces the centres, Page Center moves the selection as a whole. One comment
//! enables Page Center, two Alignment and Match Size, three Distribute. Text markup belongs to
//! its text: it is not moved. Lengths are logical pixels from the pane's corner; the icons are
//! our own drawings.
use crate::editor_arrange::union_box;
use crate::editor_format::TEXT;
use crate::editor_window::{inside, EditorWindow};
use crate::reader_icons::{self, Ink};
use crate::reader_window::{resized_box, Tool};
use crate::{Input, Key, Painter, TextMeasure, TextStyle};
use bo_pdfread::{Annot, AnnotKind};
use bo_render::Rgba;

const GREY: Rgba = Rgba(170, 170, 170, 255);
const SUB: Rgba = Rgba(118, 118, 118, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);

/// A drag in progress, in window pixels (from x, from y, to x, to y).
#[derive(Debug, Clone, Copy)]
enum Dragging {
    /// The selection frame.
    Band([f32; 4]),
    /// Moving the selection.
    Move([f32; 4]),
    /// Resizing selected comment `.0` by handle `.1`.
    Size(usize, u8, [f32; 4]),
}

/// The selected comments.
#[derive(Debug, Default)]
pub(crate) struct Multi17 {
    /// Select Annotation is on: a drag on the page picks comments.
    pub annot_tool: bool,
    pub sel: Vec<Annot>,
    /// Document and edit count the selection was read at.
    pub(crate) key: Option<(usize, u32)>,
    drag: Option<Dragging>,
}

/// Whether arranging moves comments of this kind (text markup stays on its text).
fn movable(k: AnnotKind) -> bool {
    !is_text_markup(k)
}

pub(crate) fn is_text_markup(k: AnnotKind) -> bool {
    matches!(
        k,
        AnnotKind::Highlight | AnnotKind::Underline | AnnotKind::StrikeOut | AnnotKind::Squiggly
    )
}

/// One button of the section: command, icon, centre x.
type Button = (&'static str, &'static str, f32);

/// A row: label, comments needed, label y and button y below the section's heading, buttons.
struct Row {
    label: &'static str,
    needs: usize,
    label_y: f32,
    y: f32,
    buttons: &'static [Button],
}

const ROWS: [Row; 4] = [
    Row {
        label: "pdfEditor.pageCenter",
        needs: 1,
        label_y: 20.8,
        y: 65.6,
        buttons: &[
            ("cm17.pageDown", "cmPageDown", 33.6),
            ("cm17.pageAcross", "cmPageAcross", 105.6),
            ("cm17.pageBoth", "cmPageBoth", 177.6),
        ],
    },
    Row {
        label: "pdfEditor.alignment",
        needs: 2,
        label_y: 95.2,
        y: 131.2,
        buttons: &[
            ("cm17.center", "objAlignCenter", 33.6),
            ("cm17.middle", "objAlignMiddle", 81.6),
            ("cm17.left", "objAlignLeft", 131.2),
            ("cm17.right", "objAlignRight", 181.6),
            ("cm17.top", "objAlignTop", 231.2),
            ("cm17.bottom", "objAlignBottom", 281.6),
        ],
    },
    Row {
        label: "pdfEditor.distribute",
        needs: 3,
        label_y: 160.8,
        y: 197.6,
        buttons: &[
            ("cm17.distDown", "objDistDown", 33.6),
            ("cm17.distAcross", "objDistAcross", 103.2),
        ],
    },
    Row {
        label: "pdfEditor17.matchSize",
        needs: 2,
        label_y: 227.2,
        y: 269.6,
        buttons: &[
            ("cm17.sameHeight", "cmSameHeight", 37.6),
            ("cm17.sameWidth", "cmSameWidth", 104.8),
            ("cm17.sameSize", "cmSameSize", 182.4),
        ],
    },
];

/// New boxes of `boxes` (left, top, right, bottom; the first is the one gone by) for a
/// command on a page of size `page`; `None` when it needs more of them.
fn arranged(cmd: &str, boxes: &[[f32; 4]], page: (f32, f32)) -> Option<Vec<[f32; 4]>> {
    let row = ROWS.iter().find(|r| r.buttons.iter().any(|b| b.0 == cmd))?;
    if boxes.len() < row.needs {
        return None;
    }
    let first = *boxes.first()?;
    let mid = |b: &[f32; 4]| (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
    let by = |b: &[f32; 4], dx: f32, dy: f32| [b[0] + dx, b[1] + dy, b[2] + dx, b[3] + dy];
    let (fx, fy) = mid(&first);
    let each = |f: &dyn Fn(&[f32; 4]) -> [f32; 4]| Some(boxes.iter().map(f).collect());
    match cmd {
        "cm17.pageDown" | "cm17.pageAcross" | "cm17.pageBoth" => {
            let (cx, cy) = mid(&union_box(boxes)?);
            let dx = if cmd == "cm17.pageDown" {
                0.0
            } else {
                page.0 / 2.0 - cx
            };
            let dy = if cmd == "cm17.pageAcross" {
                0.0
            } else {
                page.1 / 2.0 - cy
            };
            each(&|b| by(b, dx, dy))
        }
        "cm17.center" => each(&|b| by(b, fx - mid(b).0, 0.0)),
        "cm17.middle" => each(&|b| by(b, 0.0, fy - mid(b).1)),
        "cm17.left" => each(&|b| by(b, first[0] - b[0], 0.0)),
        "cm17.right" => each(&|b| by(b, first[2] - b[2], 0.0)),
        "cm17.top" => each(&|b| by(b, 0.0, first[1] - b[1])),
        "cm17.bottom" => each(&|b| by(b, 0.0, first[3] - b[3])),
        "cm17.distDown" | "cm17.distAcross" => {
            let across = cmd == "cm17.distAcross";
            let at = |b: &[f32; 4]| if across { mid(b).0 } else { mid(b).1 };
            let mut order: Vec<usize> = (0..boxes.len()).collect();
            order.sort_by(|&i, &j| at(&boxes[i]).total_cmp(&at(&boxes[j])));
            let lo = at(&boxes[*order.first()?]);
            let hi = at(&boxes[*order.last()?]);
            #[allow(clippy::cast_precision_loss)]
            let step = (hi - lo) / (order.len() - 1) as f32;
            let mut out = boxes.to_vec();
            for (k, &i) in order.iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let d = lo + step * k as f32 - at(&boxes[i]);
                out[i] = if across {
                    by(&boxes[i], d, 0.0)
                } else {
                    by(&boxes[i], 0.0, d)
                };
            }
            Some(out)
        }
        _ => {
            let (w, h) = (first[2] - first[0], first[3] - first[1]);
            each(&|b| {
                let w = if cmd == "cm17.sameHeight" {
                    b[2] - b[0]
                } else {
                    w
                };
                let h = if cmd == "cm17.sameWidth" {
                    b[3] - b[1]
                } else {
                    h
                };
                [b[0], b[1], b[0] + w, b[1] + h]
            })
        }
    }
}

/// Window rectangle (x, y, w, h) of a drag, from any corner.
fn band(d: [f32; 4]) -> [f32; 4] {
    [
        d[0].min(d[2]),
        d[1].min(d[3]),
        (d[2] - d[0]).abs(),
        (d[3] - d[1]).abs(),
    ]
}

/// Handle centres of window box `b`, clockwise from the top left (as `resized_box` counts).
fn grips(b: [f32; 4]) -> [(f32, f32); 8] {
    let (l, t, r, bo) = (b[0], b[1], b[0] + b[2], b[1] + b[3]);
    let (cx, cy) = (l.midpoint(r), t.midpoint(bo));
    [
        (l, t),
        (cx, t),
        (r, t),
        (r, cy),
        (r, bo),
        (cx, bo),
        (l, bo),
        (l, cy),
    ]
}

impl EditorWindow {
    /// The hand or a select tool is on and nothing else takes the page.
    pub(crate) fn idle17(&self) -> bool {
        self.edit_tool().is_none()
            && self.comment.tool.is_none()
            && self.design.tool.is_none()
            && self.tools.tool.is_none()
            && !self.r.placing25()
            && !self.r.assisting18()
            && self.r.showing_doc()
            && !self.organize_on()
            && matches!(self.r.current_tool(), Tool::Hand | Tool::Select)
    }

    /// Keep the selection true: gone with its document or its tool, read again after edits.
    pub(crate) fn sync17(&mut self) {
        if self.r.current_tool() != Tool::Select {
            self.m17.annot_tool = false;
        }
        if !self.idle17() {
            self.m17.sel.clear();
            self.m17.drag = None;
        }
        let tab = self.r.key_base().unwrap_or_default();
        let key = self.r.view().map(|v| (tab, v.doc().edit_count()));
        if key != self.m17.key {
            let same = self.m17.key.map(|k| k.0) == key.map(|k| k.0);
            let sel = std::mem::take(&mut self.m17.sel);
            if let (true, Some(v)) = (same, self.r.view()) {
                let now = |a: &Annot| v.doc().annotation_now(a);
                self.m17.sel = sel.iter().filter_map(now).collect();
            }
            self.m17.key = key;
        }
        self.x.selected_comment = match &self.m17.sel[..] {
            [a] => Some(a.clone()),
            _ => None,
        };
        self.sync18();
        if !self.m17.sel.is_empty() {
            self.strip15 = true;
            // The open pane stays, greyed, when the selection ends.
            self.comment_pane8 |= self.format_open8;
        }
    }

    /// The kind whose look the Format pane shows for the selection.
    pub(crate) fn sel_kind17(&self) -> Option<AnnotKind> {
        self.m17.sel.first().map(|a| a.kind)
    }

    fn comment_at17(&self, x: f32, y: f32) -> Option<Annot> {
        let v = self.r.view()?;
        let (page, px, py) = v.window_to_doc(x, y)?;
        let area = |a: &Annot| (a.rect[2] - a.rect[0]) * (a.rect[3] - a.rect[1]);
        v.doc()
            .annotations()
            .into_iter()
            .filter(|a| {
                let r = a.rect;
                a.page == page && px >= r[0] && px <= r[2] && py >= r[1] && py <= r[3]
            })
            .min_by(|a, b| area(a).total_cmp(&area(b)))
    }

    /// Window box of a comment.
    fn box17(&self, a: &Annot) -> Option<[f32; 4]> {
        self.r.view()?.doc_rect_to_window(a.page, a.rect)
    }

    /// Handles show for this comment (text markup has none; none on a turned view).
    fn has_grips17(&self, a: &Annot) -> bool {
        movable(a.kind)
            && a.kind != AnnotKind::Note
            && self
                .r
                .view()
                .is_some_and(|v| v.rotation().is_multiple_of(360))
    }

    fn grip_at17(&self, x: f32, y: f32) -> Option<(usize, u8)> {
        let reach = (4.0 * self.r.ui_scale()).round() + 1.0;
        self.m17.sel.iter().enumerate().find_map(|(i, a)| {
            if !self.has_grips17(a) {
                return None;
            }
            let g = grips(self.box17(a)?)
                .iter()
                .position(|(gx, gy)| (x - gx).abs() <= reach && (y - gy).abs() <= reach)?;
            Some((i, u8::try_from(g).ok()?))
        })
    }

    /// Input for picking, moving, resizing and deleting comments; true when used.
    pub(crate) fn multi17_input(&mut self, input: &Input, m: &dyn TextMeasure) -> bool {
        if !self.idle17() {
            return false;
        }
        match *input {
            Input::Press { x, y, count, .. } if inside(self.r.doc_area(), x, y) => {
                self.press17(x, y, count, m)
            }
            Input::Drag { x, y } => {
                let Some(Dragging::Band(d) | Dragging::Move(d) | Dragging::Size(_, _, d)) =
                    self.m17.drag.as_mut()
                else {
                    return false;
                };
                (d[2], d[3]) = (x, y);
                true
            }
            Input::Release { x, y } => {
                let Some(mut drag) = self.m17.drag.take() else {
                    return false;
                };
                let (Dragging::Band(d) | Dragging::Move(d) | Dragging::Size(_, _, d)) = &mut drag;
                (d[2], d[3]) = (x, y);
                self.dropped17(drag);
                true
            }
            Input::Key(Key::Delete, _) if !self.m17.sel.is_empty() => {
                let sel = std::mem::take(&mut self.m17.sel);
                let r = self.doc_edit(|d| d.delete_annotations(&sel));
                self.edit_result(r);
                true
            }
            Input::Key(Key::Escape, _) if !self.m17.sel.is_empty() => {
                self.m17.sel.clear();
                self.m17.drag = None;
                true
            }
            Input::Key(Key::Letter('a'), k) if k.ctrl && self.m17.annot_tool => {
                self.m17.sel = self.r.view().map_or_else(Vec::new, |v| {
                    let page = v.current_page();
                    let mut l = v.doc().annotations();
                    l.retain(|a| a.page == page);
                    l
                });
                true
            }
            _ => false,
        }
    }

    fn press17(&mut self, x: f32, y: f32, count: u8, m: &dyn TextMeasure) -> bool {
        if let Some(cmd) = self.bar_hit18(x, y) {
            let _ = self.arrange17_command(cmd) || self.command18(cmd);
            return true;
        }
        let at = [x, y, x, y];
        let hit = self.comment_at17(x, y);
        if self.edit.mods.ctrl {
            let Some(a) = hit else {
                return self.m17.annot_tool;
            };
            let sel = &mut self.m17.sel;
            if let Some(i) = sel.iter().position(|b| *b == a) {
                sel.remove(i);
            } else {
                // One page at a time: they are arranged on it.
                sel.retain(|b| b.page == a.page);
                sel.push(a);
            }
            return true;
        }
        if count == 1 {
            if let Some((i, g)) = self.grip_at17(x, y) {
                self.m17.drag = Some(Dragging::Size(i, g, at));
                return true;
            }
            if self.m17.sel.len() > 1 && hit.is_some_and(|a| self.m17.sel.contains(&a)) {
                self.m17.drag = Some(Dragging::Move(at));
                return true;
            }
        }
        self.m17.sel.clear();
        if self.press_field_or_comment(x, y, count, m) {
            if let Some(a) = self.x.selected_comment.clone() {
                if count == 1 && movable(a.kind) {
                    self.m17.drag = Some(Dragging::Move(at));
                }
                self.m17.sel = vec![a];
            }
            return true;
        }
        if self.m17.annot_tool {
            self.m17.drag = Some(Dragging::Band(at));
        }
        self.m17.annot_tool
    }

    fn dropped17(&mut self, drag: Dragging) {
        match drag {
            Dragging::Band(d) => {
                let b = band(d);
                let Some(v) = self.r.view() else { return };
                let page = v
                    .page_at(d[0], d[1])
                    .or_else(|| v.page_at(d[2], d[3]))
                    .map_or_else(|| v.current_page(), |p| p.0);
                if b[2] + b[3] < 4.0 {
                    return;
                }
                let touches = |a: &Annot| {
                    v.doc_rect_to_window(page, a.rect).is_some_and(|r| {
                        r[0] < b[0] + b[2]
                            && r[0] + r[2] > b[0]
                            && r[1] < b[1] + b[3]
                            && r[1] + r[3] > b[1]
                    })
                };
                let mut l = v.doc().annotations();
                l.retain(|a| a.page == page && touches(a));
                self.m17.sel = l;
            }
            Dragging::Move(d) => {
                let (dx, dy) = (d[2] - d[0], d[3] - d[1]);
                if dx.abs() + dy.abs() <= 3.0 {
                    // A click on one of several leaves only that one.
                    if self.m17.sel.len() > 1 {
                        self.m17.sel = self.comment_at17(d[0], d[1]).into_iter().collect();
                    }
                    return;
                }
                let Some(v) = self.r.view() else { return };
                let s = v.px_per_pt().max(0.01);
                let (px, py) = match (v.window_to_doc(d[0], d[1]), v.window_to_doc(d[2], d[3])) {
                    (Some((p, ax, ay)), Some((q, bx, by))) if p == q => (bx - ax, by - ay),
                    _ => (dx / s, dy / s),
                };
                let to = |r: [f32; 4]| [r[0] + px, r[1] + py, r[2] + px, r[3] + py];
                let list: Vec<(Annot, [f32; 4])> = self
                    .m17
                    .sel
                    .iter()
                    .filter(|a| movable(a.kind))
                    .map(|a| (a.clone(), to(a.rect)))
                    .collect();
                self.place17(&list);
            }
            Dragging::Size(i, g, d) => {
                if (d[2] - d[0]).abs() + (d[3] - d[1]).abs() <= 1.0 {
                    return;
                }
                let (Some(a), Some(v)) = (self.m17.sel.get(i).cloned(), self.r.view()) else {
                    return;
                };
                let s = v.px_per_pt().max(0.01);
                let r = a.rect;
                let nb = resized_box(
                    [r[0], r[1], r[2] - r[0], r[3] - r[1]],
                    g,
                    (d[2] - d[0]) / s,
                    (d[3] - d[1]) / s,
                    self.edit.mods.shift,
                );
                let to = [nb[0], nb[1], nb[0] + nb[2].max(3.0), nb[1] + nb[3].max(3.0)];
                self.place17(&[(a, to)]);
            }
        }
    }

    fn place17(&mut self, list: &[(Annot, [f32; 4])]) {
        let r = self.doc_edit(|d| d.place_annotations(list));
        self.edit_result(r);
    }

    /// Give the selected comments a look (`None` keeps each one's own).
    pub(crate) fn restyle17(
        &mut self,
        color: Option<[u8; 3]>,
        opacity: Option<u8>,
        width: Option<f32>,
    ) {
        let sel = self.m17.sel.clone();
        let o = opacity.map(|v| f32::from(v) / 100.0);
        let r = self.doc_edit(|d| d.restyle_annotations(&sel, color, o, width));
        self.edit_result(r);
        self.sync17();
    }

    /// Give the selected notes the icon `name`.
    pub(crate) fn set_icons17(&mut self, name: &str) {
        let sel = self.m17.sel.clone();
        let r = self.doc_edit(|d| {
            let before = d.edit_count();
            let mut done = Ok(());
            for a in sel.iter().filter(|a| a.kind == AnnotKind::Note) {
                let o = d.annotation_opacity(a);
                done = done.and(d.set_note_style(a, name, o));
            }
            let n = d.edit_count().saturating_sub(before);
            d.merge_last_steps(usize::try_from(n).unwrap_or(0));
            done
        });
        self.edit_result(r);
        self.sync17();
    }

    /// Commands of the Arrange section (`cm17.*`).
    pub(crate) fn arrange17_command(&mut self, cmd: &str) -> bool {
        if !cmd.starts_with("cm17.") {
            return false;
        }
        let mut sel = self.m17.sel.clone();
        sel.retain(|a| movable(a.kind));
        let boxes: Vec<[f32; 4]> = sel.iter().map(|a| a.rect).collect();
        let size = sel.first().and_then(|a| {
            let p = self.r.view()?.doc().page_info(a.page)?;
            Some((p.width, p.height))
        });
        if let Some(to) = size.and_then(|s| arranged(cmd, &boxes, s)) {
            let list: Vec<(Annot, [f32; 4])> = sel.into_iter().zip(to).collect();
            self.place17(&list);
        }
        true
    }

    /// The Arrange section, its heading at `ty`; Match Size only for drawn comments.
    pub(crate) fn paint_arrange17(&mut self, p: &mut dyn Painter, x0: f32, ty: f32, shape: bool) {
        let k = self.ui_scale();
        let px = |v: f32| (v * k).round();
        let sub = TextStyle {
            size: 16.0 / 1.375 * k,
            bold: false,
        };
        let n = self.m17.sel.iter().filter(|a| movable(a.kind)).count();
        self.section_heading(p, x0, ty, "pdfEditor.arrange");
        for row in &ROWS[..if shape { 4 } else { 3 }] {
            p.text(
                &self.t(row.label),
                x0 + px(20.0),
                ty + px(row.label_y),
                sub,
                SUB,
            );
            let on = n >= row.needs;
            let ink = if on { TEXT } else { GREY };
            for (cmd, icon, x) in row.buttons {
                let (cx, cy) = (x0 + px(*x), ty + px(row.y));
                let (s, b) = (px(21.6), px(25.6));
                reader_icons::draw_weight(
                    p,
                    icon,
                    (cx - s / 2.0).round(),
                    (cy - s / 2.0).round(),
                    s,
                    Ink { ink, accent: ink },
                    0.9,
                );
                if on {
                    self.pane
                        .hits
                        .push(([cx - b / 2.0, cy - b / 2.0, b, b], cmd));
                }
            }
        }
    }

    /// The selected comments' outlines and handles, and the selection frame.
    pub(crate) fn paint_multi17(&self, p: &mut dyn Painter) {
        let Some(v) = self.r.view() else { return };
        if self.m17.sel.is_empty() && self.m17.drag.is_none() {
            return;
        }
        let accent = self.r.theme().accent;
        let f = v.frame();
        p.push_clip(f[0], f[1], f[2], f[3]);
        let boxes: Vec<Option<[f32; 4]>> = self
            .m17
            .sel
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let mut b = self.box17(a)?;
                match self.m17.drag {
                    Some(Dragging::Move(d)) if movable(a.kind) => {
                        b[0] += d[2] - d[0];
                        b[1] += d[3] - d[1];
                    }
                    Some(Dragging::Size(j, g, d)) if i == j => {
                        b = resized_box(b, g, d[2] - d[0], d[3] - d[1], self.edit.mods.shift);
                    }
                    _ => {}
                }
                Some(b.map(f32::round))
            })
            .collect();
        let edges: Vec<[f32; 4]> = boxes
            .iter()
            .flatten()
            .map(|b| [b[0], b[1], b[0] + b[2], b[1] + b[3]])
            .collect();
        if let Some(u) = union_box(&edges) {
            dotted(p, [u[0], u[1], u[2] - u[0], u[3] - u[1]], TEXT);
        }
        let h = (2.4 * self.r.ui_scale()).round();
        for (i, (a, b)) in self.m17.sel.iter().zip(&boxes).enumerate() {
            let Some(b) = b else { continue };
            if edges.len() > 1 {
                dotted(p, *b, accent);
            }
            if !self.has_grips17(a) {
                continue;
            }
            for (x, y) in grips(*b) {
                let (x, y, w) = (x.round() - h, y.round() - h, 2.0 * h + 1.0);
                p.fill_rect(x, y, w, w, accent);
                if i > 0 {
                    p.fill_rect(x + 1.0, y + 1.0, w - 2.0, w - 2.0, WHITE);
                }
            }
        }
        if let Some(Dragging::Band(d)) = self.m17.drag {
            let b = band(d);
            p.fill_rect(
                b[0],
                b[1],
                b[2],
                b[3],
                Rgba(accent.0, accent.1, accent.2, 24),
            );
            dotted(p, b, accent);
        }
        if self.m17.drag.is_none() {
            self.paint_bar18(p);
        }
        p.pop_clip();
    }
}

/// A dotted frame (2 px on, 2 px off).
fn dotted(p: &mut dyn Painter, b: [f32; 4], c: Rgba) {
    let (l, t, r, bo) = (
        b[0].round(),
        b[1].round(),
        (b[0] + b[2]).round(),
        (b[1] + b[3]).round(),
    );
    let mut x = l;
    while x < r {
        let w = 2.0_f32.min(r - x);
        p.fill_rect(x, t, w, 1.0, c);
        p.fill_rect(x, bo - 1.0, w, 1.0, c);
        x += 4.0;
    }
    let mut y = t;
    while y < bo {
        let h = 2.0_f32.min(bo - y);
        p.fill_rect(l, y, 1.0, h, c);
        p.fill_rect(r - 1.0, y, 1.0, h, c);
        y += 4.0;
    }
}

#[cfg(test)]
mod tests {
    use super::arranged;

    const B: [[f32; 4]; 3] = [
        [60.0, 112.0, 160.0, 192.0],
        [220.0, 172.0, 290.0, 232.0],
        [380.0, 272.0, 540.0, 312.0],
    ];

    fn run(cmd: &str, n: usize) -> Vec<[f32; 4]> {
        arranged(cmd, &B[..n], (612.0, 792.0)).expect(cmd)
    }

    /// The boxes and results measured on the reference editor (a PDF of three squares).
    #[test]
    fn arranging_goes_by_the_first_and_by_centres() {
        assert_eq!(run("cm17.left", 3)[2], [60.0, 272.0, 220.0, 312.0]);
        assert_eq!(run("cm17.right", 2)[1], [90.0, 172.0, 160.0, 232.0]);
        assert_eq!(run("cm17.bottom", 2)[1], [220.0, 132.0, 290.0, 192.0]);
        assert_eq!(run("cm17.center", 2)[1], [75.0, 172.0, 145.0, 232.0]);
        // Centres 152, 202, 292 → the middle one at 222.
        assert_eq!(run("cm17.distDown", 3)[1], [220.0, 192.0, 290.0, 252.0]);
        // Centres 110, 255, 460 → 285.
        assert_eq!(run("cm17.distAcross", 3)[1], [250.0, 172.0, 320.0, 232.0]);
        // The whole selection moves to the page's centre.
        let c = run("cm17.pageBoth", 3);
        assert_eq!(c[0], [66.0, 296.0, 166.0, 376.0]);
        assert_eq!(c[2], [386.0, 456.0, 546.0, 496.0]);
        assert_eq!(run("cm17.sameSize", 2)[1], [220.0, 172.0, 320.0, 252.0]);
        assert_eq!(run("cm17.sameWidth", 2)[1], [220.0, 172.0, 320.0, 232.0]);
    }

    #[test]
    fn too_few_comments_do_nothing() {
        for (cmd, n) in [("cm17.left", 1), ("cm17.distDown", 2), ("cm17.pageBoth", 0)] {
            assert!(arranged(cmd, &B[..n], (612.0, 792.0)).is_none(), "{cmd}");
        }
    }
}
