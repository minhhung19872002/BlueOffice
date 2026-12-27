//! Cross References panel (round 35, `BlueEditor`): the labels of the document and their marks as
//! a tree, with the tools that make, change and list them. The window around this one does the
//! work ([`crate::editor_refs35`]); measured on the reference editor at 125 %.
use super::{inside, Panel, ReaderRequest, ReaderWindow, TEXT, WHITE};
use crate::popup::{Choice, MenuItem};
use crate::reader_icons::{self, Ink};
use crate::{AccessItem, AccessRole};
use crate::{Painter, TextMeasure};
use bo_pdfread::RefGroup;
use bo_render::Rgba;
use std::collections::HashSet;

const LINE: Rgba = Rgba(222, 222, 222, 255);
const PICKED: Rgba = Rgba(0, 120, 215, 255);
const TREE: Rgba = Rgba(170, 170, 170, 255);

/// A label, or one of its marks.
pub(crate) type Ref35 = (String, Option<usize>);

#[derive(Default)]
pub(crate) struct Refs35 {
    /// Labels whose marks are not shown.
    closed: HashSet<String>,
    pub(crate) selected: Option<Ref35>,
    /// Where the panel was pressed last (its menu opens there).
    pub(crate) at: (f32, f32),
    by_label: bool,
    /// Steps the text is larger (or smaller) than usual.
    larger: i8,
    /// Rows drawn last, and the boxes that open and close a label.
    pub(crate) rows: Vec<([f32; 4], Ref35)>,
    boxes: Vec<([f32; 4], String)>,
    list: Option<((usize, u32), Vec<RefGroup>)>,
}

impl ReaderWindow {
    /// The cross references of the document in front, in the order of the panel.
    pub(crate) fn refs35(&mut self) -> &[RefGroup] {
        let Some(t) = self.tabs.get(self.active) else {
            return &[];
        };
        let doc = t.view.doc();
        let key = (t.key_base, doc.edit_count());
        if self.refs35.list.as_ref().map(|l| l.0) != Some(key) {
            let mut list = doc.ref_groups();
            if self.refs35.by_label {
                list.sort_by_key(|g| g.label.to_lowercase());
            }
            self.refs35.list = Some((key, list));
        }
        let (picked, list) = (&mut self.refs35.selected, &self.refs35.list);
        let list = list.as_ref().map_or(&[][..], |l| &l.1);
        // What is gone is not selected any more.
        if picked.as_ref().is_some_and(|(label, mark)| {
            !list
                .iter()
                .any(|g| g.label == *label && mark.is_none_or(|k| k < g.marks.len()))
        }) {
            *picked = None;
        }
        list
    }

    pub(super) fn paint_refs35(&mut self, p: &mut dyn Painter, r: [f32; 4]) {
        let any = !self.refs35().is_empty();
        let q = |s: &Self, v: f32| s.px(v / 1.25);
        let picked = self.refs35.selected.clone();
        let mark = picked.as_ref().is_some_and(|s| s.1.is_some());
        let free = !self.locked33("ed.crossRef");
        let is = q(self, 22.0);
        let cy = (r[1] + q(self, 52.5) - is / 2.0).round();
        for (k, (id, icon, on)) in [
            ("ref35.new", "bmAdd26", free),
            ("ref35.delete", "bmDelete26", free && picked.is_some()),
            ("ref35.props", "props35", free && mark),
            ("ref35.larger", "textLarger", any && self.refs35.larger < 4),
            (
                "ref35.smaller",
                "textSmaller",
                any && self.refs35.larger > -2,
            ),
            ("ref35.sort", "sort19", any),
        ]
        .into_iter()
        .enumerate()
        {
            let x = (r[0] + q(self, 20.5 + 30.0 * k as f32) - is / 2.0).round();
            self.tool8(p, id, icon, [x, cy, is, is], on);
        }
        let sep = r[1] + q(self, 72.0);
        p.fill_rect(r[0] + q(self, 10.0), sep, r[2] - q(self, 19.0), 1.0, LINE);
        p.push_clip(r[0], sep + 1.0, r[2], r[3] - (sep + 1.0 - r[1]));
        let st = self.refs_style35();
        let is = q(self, 20.0).max(st.size);
        let pitch = q(self, 24.0).max(st.size * 1.5) + self.px(self.touch19(6.0));
        let ink = Ink {
            ink: self.look.label_ink,
            accent: self.theme.accent,
        };
        let scroll = self.tabs.get(self.active).map_or(0.0, |t| t.panel_scroll);
        let mut y = r[1] + q(self, 90.0) - scroll;
        let groups = self.refs35.list.as_ref().map_or(&[][..], |l| &l.1);
        let (mut rows, mut boxes) = (Vec::new(), Vec::new());
        let row = |p: &mut dyn Painter, x: f32, y: f32, icon: &str, text: &str, on: bool| {
            reader_icons::draw(p, icon, x, (y + (pitch - is) / 2.0).round(), is, ink);
            let tx = x + is + q(self, 4.0);
            if on {
                let w = self.width_of(text, st) + q(self, 6.0);
                p.fill_rect(tx - q(self, 3.0), y + 1.0, w, pitch - 2.0, PICKED);
            }
            let ty = (y + (pitch - st.size * 1.33) / 2.0).round();
            p.text(text, tx, ty, st, if on { WHITE } else { TEXT });
        };
        let is_on = |of: &Ref35| picked.as_ref() == Some(of);
        for g in groups {
            let open = !self.refs35.closed.contains(&g.label);
            let h = q(self, 5.0).round();
            let cx = (r[0] + q(self, 13.0)).round() + 0.5;
            let cy = (y + pitch / 2.0).round() + 0.5;
            p.path(
                &super::rounded(cx - h, cy - h, 2.0 * h, 2.0 * h, 0.0),
                Some(WHITE),
                Some((Rgba(150, 150, 150, 255), 1.0)),
            );
            p.fill_rect(cx - h + 2.5, cy - 0.5, 2.0 * h - 5.0, 1.0, TEXT);
            if !open {
                p.fill_rect(cx - 0.5, cy - h + 2.5, 1.0, 2.0 * h - 5.0, TEXT);
            }
            boxes.push(([r[0], y, q(self, 24.0), pitch], g.label.clone()));
            let of = (g.label.clone(), None);
            row(p, r[0] + q(self, 25.0), y, "crossRef", &g.label, is_on(&of));
            rows.push(([r[0], y, r[2], pitch], of));
            y += pitch;
            if !open {
                continue;
            }
            for k in 0..g.marks.len() {
                let x = r[0] + q(self, 35.0);
                let half = if k + 1 == g.marks.len() { 0.5 } else { 1.0 };
                p.fill_rect(x.round(), y, 1.0, pitch * half, TREE);
                let mid = (y + pitch / 2.0).round();
                p.fill_rect(x.round(), mid, q(self, 11.0), 1.0, TREE);
                let of = (g.label.clone(), Some(k));
                let name = format!("{}.{}", g.label, k + 1);
                row(p, r[0] + q(self, 48.0), y, "refMark35", &name, is_on(&of));
                rows.push(([r[0], y, r[2], pitch], of));
                y += pitch;
            }
        }
        if groups.is_empty() {
            let text = self.t("pdfRefs35.none");
            let st = self.style(12.5, false);
            p.text(&text, r[0] + q(self, 11.0), y, st, super::MUTED);
        }
        p.pop_clip();
        self.refs35.rows = rows;
        self.refs35.boxes = boxes;
        let top = sep + 1.0;
        self.paint_panel_bar30(p, top, y + scroll - top);
    }

    /// Width of the selected row's text.
    pub(super) fn measure_refs35(&mut self, m: &dyn TextMeasure) {
        let name = match &self.refs35.selected {
            Some((label, None)) => label.clone(),
            Some((label, Some(k))) => format!("{label}.{}", k + 1),
            None => return,
        };
        let st = self.refs_style35();
        self.measure(m, &name, st);
    }

    fn refs_style35(&self) -> crate::TextStyle {
        self.style(14.0 + 1.5 * f32::from(self.refs35.larger), false)
    }

    /// Tools of the panel; `b`: the button.
    pub(super) fn ref_tool35(&mut self, id: &str, b: [f32; 4]) -> bool {
        match id {
            "ref35.larger" => self.refs35.larger += 1,
            "ref35.smaller" => self.refs35.larger -= 1,
            "ref35.sort" => {
                let on = self.refs35.by_label;
                let item = |key: &str, cmd: &str, checked| MenuItem {
                    label: self.t(key),
                    choice: Choice::Command(cmd.to_owned()),
                    checked,
                    dim: false,
                };
                let items = vec![
                    item("pdfRefs35.byLabel", "ref35.byLabel", on),
                    item("pdfRefs35.byOrder", "ref35.byOrder", !on),
                ];
                self.menu_at(items, b, "ref35.sort");
            }
            "ref35.new" | "ref35.delete" | "ref35.props" => {
                self.requests.push(ReaderRequest::Command(id.to_owned()));
            }
            _ => return false,
        }
        true
    }

    /// The order chosen in the menu.
    pub(super) fn ref_order35(&mut self, by_label: bool) {
        self.refs35.by_label = by_label;
        self.refs35.list = None;
    }

    /// A press (`context`: with the right button) in the panel.
    pub(super) fn ref_press35(&mut self, x: f32, y: f32, context: bool) {
        // Rows scrolled up lie under the tools.
        if y < self.panel_rect[1] + self.px(72.0 / 1.25) {
            return;
        }
        self.refs35.at = (x, y);
        let boxes = &self.refs35.boxes;
        if let Some((_, label)) = boxes.iter().find(|(b, _)| inside(*b, x, y)) {
            let label = label.clone();
            if !self.refs35.closed.remove(&label) {
                self.refs35.closed.insert(label);
            }
            return;
        }
        let row = self.refs35.rows.iter().find(|(b, _)| inside(*b, x, y));
        self.refs35.selected = row.map(|r| r.1.clone());
        if self.refs35.selected.is_some() {
            let cmd = if context { "ref35.menu" } else { "ref35.show" };
            self.requests.push(ReaderRequest::Command(cmd.into()));
        }
    }

    /// Tools and rows for assistive technology.
    pub(super) fn ref_items35(&self) -> Vec<AccessItem> {
        let r = self.panel_rect;
        let tools = self.panels8.tools31().iter().map(|(id, b, on)| AccessItem {
            key: format!("panel:{id}"),
            name: self.t(&format!("pdfTip.{id}")),
            role: AccessRole::Button,
            rect: *b,
            enabled: *on,
            selected: false,
        });
        let marks = self.refs35.list.as_ref().map_or(&[][..], |l| &l.1);
        let rows = self.refs35.rows.iter().filter_map(|(b, of)| {
            let mut b = super::access31::clipped(*b, r)?;
            // Beside the box that opens the label.
            let edge = self.px(20.0).min(b[2]);
            b = [b[0] + edge, b[1], b[2] - edge, b[3]];
            let (key, name) = match of.1 {
                None => (format!("panel:ref:{}", of.0), of.0.clone()),
                Some(k) => {
                    let g = marks.iter().find(|g| g.label == of.0)?;
                    let page = (g.marks.get(k)?.page + 1).to_string();
                    let label = format!("{}.{}", of.0, k + 1);
                    let args = [("label", label.as_str()), ("page", page.as_str())];
                    let name = self.strings.fmt("pdfRefs35.mark", &args);
                    (format!("panel:ref:{}:{k}", of.0), name)
                }
            };
            Some(AccessItem {
                key,
                name,
                role: AccessRole::Button,
                rect: b,
                enabled: true,
                selected: self.refs35.selected.as_ref() == Some(of),
            })
        });
        tools.chain(rows).collect()
    }

    /// The hint `line` is out of date.
    pub(crate) fn drop_hint35(&mut self, line: &str) {
        if self.status == line {
            self.status.clear();
        }
    }

    /// The panel is open.
    pub(crate) fn refs_open35(&self) -> bool {
        self.panel_open() == Some(Panel::Refs)
    }
}
