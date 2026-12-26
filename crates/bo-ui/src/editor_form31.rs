//! What a [`Form`] tells assistive technology (a child of `editor_form8`): its controls with
//! the text beside them as their name, their value or state, and the rows of its lists.
use super::{Ctl, Form, Hit, IconKind, Val};
use crate::{AccessItem, AccessRole};

/// How far a label's line may be from the middle of its box (at 125 %).
const LINE: f32 = 14.0;

impl Form {
    fn scale31(&self) -> f32 {
        self.frame[2] / self.size.0.max(1.0)
    }

    /// The box of control `i` in the form (at 125 %), where it has one.
    fn own_box31(c: &Ctl) -> Option<[f32; 4]> {
        match c {
            Ctl::Edit { r, .. }
            | Ctl::Spin { r, .. }
            | Ctl::Combo { r, .. }
            | Ctl::Button { r, .. }
            | Ctl::IconButton { r, .. }
            | Ctl::Swatch { r, .. }
            | Ctl::Icon { r, .. }
            | Ctl::Slider { r, .. }
            | Ctl::ListBox { r, .. } => Some(*r),
            Ctl::Radio { x, y, label, .. } | Ctl::Check { x, y, label, .. } => {
                Some([*x, y - 12.0, 25.0 + super::text_w(label, 14.4), 24.0])
            }
            _ => None,
        }
    }

    /// The label that names the box `r`: the nearest on its line to the left, else the one
    /// right above it. Its control index.
    fn label_of31(&self, r: [f32; 4]) -> Option<usize> {
        let mid = r[1] + r[3].min(32.0) / 2.0;
        let mut best: Option<(f32, usize)> = None;
        for (i, c) in self.ctls.iter().enumerate() {
            let Ctl::Label {
                x, y, text, right, ..
            } = c
            else {
                continue;
            };
            if text.trim().is_empty() {
                continue;
            }
            let w = super::text_w(text, 14.4);
            let (from, to) = if *right { (x - w, *x) } else { (*x, x + w) };
            let far = if (y - mid).abs() <= LINE && to <= r[0] + 12.0 {
                r[0] - to
            } else if *y < r[1] && r[1] - y <= 26.0 && from < r[0] + r[2] && to > r[0] - 4.0 {
                400.0 + r[1] - y
            } else {
                continue;
            };
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, i));
            }
        }
        best.map(|b| b.1)
    }

    /// Name of the boxed control `c`: its own text or the label beside it.
    fn name31(&self, c: &Ctl, t: &dyn Fn(&str) -> String) -> String {
        match c {
            Ctl::Button { label, .. }
            | Ctl::IconButton { label, .. }
            | Ctl::Radio { label, .. }
            | Ctl::Check { label, .. }
            | Ctl::PanelRow { label, .. }
            | Ctl::Side { label, .. }
            | Ctl::Tab { label, .. }
            | Ctl::Link { text: label, .. } => label.clone(),
            Ctl::Icon { icon, .. } => t(match icon {
                IconKind::TextStyle => "pdfEditor31.a11yStyle",
                IconKind::Dynamic => "pdfEditor31.a11yInsert",
                IconKind::SavePreset => "pdfEditor31.a11ySave",
                IconKind::LoadPreset => "pdfEditor31.a11yLoad",
                IconKind::DeletePreset => "pdfEditor31.a11yDelete",
            }),
            _ => {
                let label = Self::own_box31(c).and_then(|r| self.label_of31(r));
                match label.and_then(|i| self.ctls.get(i)) {
                    Some(Ctl::Label { text, .. }) => text.trim().trim_end_matches(':').to_owned(),
                    _ => String::new(),
                }
            }
        }
    }

    /// Name with value or state, kind and whether it is on.
    fn spoken31(&self, c: &Ctl, t: &dyn Fn(&str) -> String) -> (String, AccessRole, bool) {
        let name = self.name31(c, t);
        let kind = |k: &str| {
            let k = t(&format!("pdfA11y31.{k}"));
            if name.is_empty() {
                k
            } else {
                format!("{name}, {k}")
            }
        };
        let with = |name: &str, v: String| match (name.is_empty(), v.is_empty()) {
            (_, true) => name.to_owned(),
            (true, false) => v,
            _ => format!("{name}: {v}"),
        };
        let state = |on: bool| {
            t(if on {
                "pdfA11y31.checked"
            } else {
                "pdfA11y31.unchecked"
            })
        };
        match c {
            // A password is not read out.
            Ctl::Edit { id, .. } if self.secret.contains(id) => {
                (kind("password"), AccessRole::Edit, false)
            }
            Ctl::Edit { id, .. } | Ctl::Spin { id, .. } | Ctl::Slider { id, .. } => {
                (with(&name, self.text(id)), AccessRole::Edit, false)
            }
            Ctl::Combo { id, items, .. } => {
                let v = items.get(self.pick(id)).cloned().unwrap_or_default();
                (with(&kind("combo"), v), AccessRole::Button, false)
            }
            Ctl::Check { id, .. } | Ctl::PanelRow { check: id, .. } => {
                let on = self.pick(id) > 0;
                let name = format!("{}, {}", kind("checkBox"), state(on));
                (name, AccessRole::Button, on)
            }
            Ctl::Radio { id, k, .. } => {
                let on = self.pick(id) == *k;
                let name = format!("{}, {}", kind("radio"), state(on));
                (name, AccessRole::Button, on)
            }
            Ctl::Swatch { id, .. } => {
                let v = match self.vals.get(id) {
                    Some(Val::Text(s)) if s == "none" => t("pdfEditor31.a11yNoColour"),
                    _ => {
                        let [r, g, b] = self.color(id);
                        format!("{} #{r:02X}{g:02X}{b:02X}", t("pdfEditor31.a11yColour"))
                    }
                };
                (with(&name, v), AccessRole::Button, false)
            }
            _ => (name, AccessRole::Button, false),
        }
    }

    /// Row `k` of control `i`: its text, kind and whether it is chosen.
    fn row31(&self, i: usize, k: usize) -> Option<(String, AccessRole, bool)> {
        Some(match self.ctls.get(i)? {
            Ctl::Combo { id, items, .. } => (
                items.get(k)?.clone(),
                AccessRole::MenuItem,
                self.pick(id) == k,
            ),
            Ctl::ListBox { id, items, .. } => {
                let look = self.looks.get(id).and_then(|l| l.rows.get(k));
                let mut name = items.get(k)?.clone();
                if let Some(row) = look {
                    let cols: Vec<&str> = row.cols.iter().map(|c| c.1.as_str()).collect();
                    if !cols.is_empty() {
                        name = cols.join(", ");
                    }
                    if !row.right.is_empty() {
                        name = format!("{name}, {}", row.right);
                    }
                }
                (name, AccessRole::Button, self.pick(id) == k + 1)
            }
            Ctl::Table { rows, .. } => (
                rows.get(k)?.join(", "),
                AccessRole::Button,
                self.vals.contains_key("row") && self.pick("row") == k,
            ),
            Ctl::Tree { rows, .. } => {
                let name = rows.get(k / 2)?.text.clone();
                (name, AccessRole::Button, self.pick("tree") == k / 2)
            }
            Ctl::Tab { label, .. } => (label.clone(), AccessRole::Tab, self.pick("tab") == k),
            Ctl::PanelRow { label, .. } => {
                (label.clone(), AccessRole::Tab, self.pick("panel") == k)
            }
            Ctl::Side { label, chosen, .. } => (label.clone(), AccessRole::Button, *chosen),
            _ => return None,
        })
    }

    /// The elements, as last painted: what takes the pointer first comes first, the window
    /// with its other texts last.
    pub(crate) fn accessibility31(&self, t: &dyn Fn(&str) -> String) -> Vec<AccessItem> {
        let mut out = Vec::new();
        let mut add = |key: String, (name, role, selected), rect: [f32; 4], enabled| {
            out.push(AccessItem {
                key,
                name,
                role,
                rect,
                enabled,
                selected,
            });
        };
        let state = |name: &str, key: &str| format!("{name}, {}", t(key));
        let mut live = vec![false; self.ctls.len()];
        for (r, h) in &self.hits {
            match *h {
                Hit::Close => add(
                    "form:close".into(),
                    (t("pdfReader.close"), AccessRole::Button, false),
                    *r,
                    true,
                ),
                Hit::Ctl(i) => {
                    live[i] = true;
                    add(
                        format!("form:{i}"),
                        self.spoken31(&self.ctls[i], t),
                        *r,
                        true,
                    );
                }
                Hit::SpinArrow(i, up) => {
                    let (key, dir) = if up {
                        ("a11yUp", "up")
                    } else {
                        ("a11yDown", "down")
                    };
                    let name = self.name31(&self.ctls[i], t);
                    let name = state(&name, &format!("pdfEditor31.{key}"));
                    add(
                        format!("form:{i}.{dir}"),
                        (name, AccessRole::Button, false),
                        *r,
                        true,
                    );
                }
                Hit::Item(i, k) => {
                    live[i] = true;
                    let Some(mut row) = self.row31(i, k) else {
                        continue;
                    };
                    if matches!(self.ctls[i], Ctl::Tree { .. }) && k % 2 == 1 {
                        row = (state(&row.0, "pdfEditor31.a11yOpen"), row.1, false);
                    }
                    add(format!("form:{i}.{k}"), row, *r, true);
                }
                Hit::Part(i, k, part) => {
                    let Some((name, role, _)) = self.row31(i, k) else {
                        continue;
                    };
                    let row = match &self.ctls[i] {
                        Ctl::ListBox { id, .. } => self.looks.get(id).and_then(|l| l.rows.get(k)),
                        _ => None,
                    };
                    let (key, on) = match (part, row) {
                        (1, Some(r)) if r.fold == Some(true) => ("pdfA11y31.expanded", false),
                        (1, _) => ("pdfA11y31.collapsed", false),
                        (_, Some(r)) if r.check == Some(true) => ("pdfA11y31.checked", true),
                        _ => ("pdfA11y31.unchecked", false),
                    };
                    let name = state(&name, key);
                    add(format!("form:{i}.{k}.{part}"), (name, role, on), *r, true);
                }
            }
        }
        // What cannot be used now is there too, dim.
        let s = self.scale31();
        for (i, c) in self.ctls.iter().enumerate().filter(|(i, _)| !live[*i]) {
            if self.ctl_on(c) {
                continue;
            }
            if let Some(r) = Self::own_box31(c) {
                let r = [
                    self.frame[0] + r[0] * s,
                    self.frame[1] + r[1] * s,
                    r[2] * s,
                    r[3] * s,
                ];
                add(format!("form:{i}"), self.spoken31(c, t), r, false);
            }
        }
        let boxes = self.ctls.iter().filter_map(Self::own_box31);
        let names: Vec<usize> = boxes.filter_map(|r| self.label_of31(r)).collect();
        let mut text = vec![self.title.clone()];
        for (i, c) in self.ctls.iter().enumerate() {
            match c {
                Ctl::Label { text: l, .. } if !names.contains(&i) => text.push(l.clone()),
                Ctl::Strong { text: l, .. } => text.push(l.clone()),
                _ => {}
            }
        }
        text.retain(|l| !l.trim().is_empty());
        let name = text.join(". ");
        add(
            "form".into(),
            (name, AccessRole::Window, false),
            self.frame,
            true,
        );
        out
    }
}
