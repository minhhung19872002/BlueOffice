//! What BlueEditor tells assistive technology (round 31): the elements of the reader window
//! under it (ribbon, side panel, tabs, form fields, menus) and, over them, the editor's own
//! dialogs, the File page, the Format pane, the calculator, the question before closing and
//! the page grid of Organize.
use crate::editor_window::EditorWindow;
use crate::{AccessItem, AccessRole, AccessText, Input, Key, Mods, TextMeasure};

/// Whether an element belongs to the document view.
fn of_page(key: &str) -> bool {
    key == "doc" || key.starts_with("field:")
}

impl EditorWindow {
    /// The More Colors dialog, of the Format pane or of Skins, unless a click on the page is
    /// to give the colour.
    fn colours31(&self) -> Option<&crate::editor_colors17::Colors17> {
        let own = self.colors17.as_ref().filter(|_| !self.k18.picking);
        own.or_else(|| self.r.skin_dialog31().filter(|_| self.bs.open))
    }

    /// What lies on top, if the editor has a dialog or the File page open.
    fn front31(&self) -> Option<Vec<AccessItem>> {
        // Printing and signing lie over all else and are told by the window under it.
        if self.r.print_open() || self.r.dialog_open25() {
            return None;
        }
        let dialog = self.dialog.as_ref().map(|d| &d.0);
        if let Some(d) = dialog.or(self.dialog2.as_ref().map(|d| &d.0)) {
            return Some(self.r.dialog_parts31(d));
        }
        if let Some(b) = &self.close_box {
            let (text, buttons) = b.access31();
            let item = |key, name: &str, role, rect| AccessItem {
                key,
                name: name.to_owned(),
                role,
                rect,
                enabled: true,
                selected: false,
            };
            let mut out: Vec<AccessItem> = buttons
                .into_iter()
                .enumerate()
                .map(|(i, (l, r))| item(format!("closebtn:{i}"), l, AccessRole::Button, r))
                .collect();
            let (w, h) = self.window_size();
            out.push(item(
                "close".into(),
                text,
                AccessRole::Window,
                [0.0, 0.0, w, h],
            ));
            return Some(out);
        }
        let t = |k: &str| self.t(k);
        if let Some(d) = &self.trans {
            return Some(self.trans_items31(d));
        }
        if let Some(d) = self.colours31() {
            let mut out = d.items31(&t);
            out.push(self.cover31(&d.title31(&t)));
            return Some(out);
        }
        if let Some((f, _)) = self.form8.last() {
            return Some(f.accessibility31(&t));
        }
        if let Some(rows) = self.styles31().or_else(|| self.pop_items31()) {
            return Some(rows);
        }
        self.bs.open.then(|| self.file_items31())
    }

    /// The pages of the Organize grid in sight.
    fn grid_items31(&self) -> Vec<AccessItem> {
        let Some(v) = self.view() else {
            return Vec::new();
        };
        let f = self.org.frame;
        let page = self.t("pdfReader.page");
        (0..v.page_count())
            .filter_map(|i| {
                let c = self.org.cell(i)?;
                let (top, end) = (c[1].max(f[1]), (c[1] + c[3]).min(f[1] + f[3]));
                (end > top).then(|| AccessItem {
                    key: format!("page:{i}"),
                    name: format!(
                        "{page} {}",
                        v.doc()
                            .page_info(i)
                            .map_or_else(|| (i + 1).to_string(), |p| p.label.clone())
                    ),
                    role: AccessRole::Button,
                    rect: [c[0], top, c[2], end - top],
                    enabled: true,
                    selected: self.org.selected.contains(&i),
                })
            })
            .collect()
    }

    /// The elements of the window; see [`crate::PdfWindow::accessibility`].
    pub(crate) fn accessibility31(&self) -> Vec<AccessItem> {
        let mut out = self.r.accessibility31();
        if self.organize_on() || self.comb9.is_some() {
            out.retain(|i| !of_page(&i.key));
            if self.comb9.is_none() {
                out.extend(self.grid_items31());
            }
        }
        if !self.bs.open {
            out.extend(self.pane_items31());
        }
        let front = self.front31();
        // The calculator is a window beside the document: only what it covers is out of reach.
        let calc = self.calc_items31();
        for i in &mut out {
            let under = i.role != AccessRole::Document && !i.key.contains("menu");
            i.enabled &= !(under && self.under_calc31(i.rect));
        }
        let Some(mut front) = front else {
            let menu = self.r.open_menu_id().is_some();
            let (first, last) = if menu { (out, calc) } else { (calc, out) };
            return first.into_iter().chain(last).collect();
        };
        // A dialog at the side leaves the document in reach; a menu lies over the dialog that
        // opened it.
        let beside = self.form8.last().is_some_and(|f| f.0.side);
        let menu = self.r.open_menu_id().is_some();
        for i in &mut out {
            // Another tab of the ribbon closes the File page.
            let tab = self.bs.open && self.form8.is_empty() && i.key.starts_with("tab:");
            i.enabled &=
                beside || tab || (menu && i.key.contains("menu") && !i.key.starts_with("cmd:"));
        }
        if menu {
            out.extend(front);
            return out;
        }
        if self.bs.open {
            front.splice(0..0, calc);
        }
        front.extend(out);
        front
    }

    /// Key of the element with the keyboard focus.
    pub(crate) fn access_focus31(&self) -> Option<String> {
        if self.r.open_menu_id().is_some() || self.r.print_open() || self.r.dialog_open25() {
            return self.r.access_focus31();
        }
        let dialog = self.dialog.as_ref().map(|d| &d.0);
        if let Some(d) = dialog.or(self.dialog2.as_ref().map(|d| &d.0)) {
            let on = d.access_focus31();
            return Some(on.map_or("dialog".into(), |i| format!("dialogfield:{i}")));
        }
        if self.close_box.is_some() {
            return Some("close".into());
        }
        if let Some((f, _)) = self.form8.last() {
            let at = f.focus.map_or("form".into(), |i| format!("form:{i}"));
            return Some(at);
        }
        if self.trans.is_some() {
            return Some("over".into());
        }
        if let Some(d) = self.colours31() {
            return Some(d.focus31());
        }
        if let Some(at) = self.style_focus31().or_else(|| self.calc_focus31()) {
            return Some(at);
        }
        if self.bs.open {
            return Some(format!("file:{}", self.bs.page));
        }
        self.r.access_focus31()
    }

    /// Text of the pages in view; none while something lies over them.
    pub(crate) fn access_text31(&mut self) -> Option<AccessText> {
        if self.organize_on() || self.comb9.is_some() || self.bs.open {
            return None;
        }
        self.r.access_text16()
    }

    /// Do what a click on element `key` does.
    pub(crate) fn invoke31(&mut self, key: &str, m: &dyn TextMeasure) -> bool {
        let item = self.accessibility31().into_iter().find(|i| i.key == key);
        let Some(i) = item.filter(|i| i.enabled) else {
            return false;
        };
        // The ribbon runs its commands itself; all else is clicked where it stands.
        if key.starts_with("cmd:") || key.starts_with("tab:") {
            if self.bs.open {
                self.close_backstage();
            }
            let used = self.r.invoke31(key, m);
            self.drain(m);
            self.sync();
            return used;
        }
        if matches!(
            i.role,
            AccessRole::Window | AccessRole::Document | AccessRole::Menu
        ) {
            return false;
        }
        // The slider follows the pointer; its arrow keys go by steps.
        if let Some(way) = key.strip_prefix("look:") {
            let k = match way {
                "less" => Some(Key::Left),
                "more" => Some(Key::Right),
                _ => None,
            };
            if let Some(k) = k {
                return self.handle(Input::Key(k, Mods::default()), m);
            }
        }
        let (x, y) = (i.rect[0] + i.rect[2] / 2.0, i.rect[1] + i.rect[3] / 2.0);
        let (count, shift) = (1, false);
        self.handle(Input::Move { x, y }, m);
        self.handle(Input::Press { x, y, count, shift }, m);
        self.handle(Input::Release { x, y }, m);
        true
    }
}

#[cfg(test)]
#[path = "editor_access31_tests.rs"]
mod tests;
