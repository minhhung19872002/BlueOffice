//! What the window tells assistive technology (round 31, a child of `reader_window`), beside
//! rounds 12 to 17: form fields, the rows of the side panel, document tabs, the message and
//! fields of dialogs, and the keyboard focus of all of them. Hosts read it through
//! `PdfWindow::accessibility`, `access_focus` and `invoke`.
use super::keys7::KeyLevel;
use super::panels8::Hit;
use super::{inside, kind_label, Panel, PanelRow, ReaderWindow};
use crate::dialog::Dialog;
use crate::{AccessItem, AccessRole, Input, TextMeasure};
use bo_pdfread::{Annot, FieldKind, FormField, OutlineItem};

/// The part of `r` inside `clip`, if any.
pub(super) fn clipped(r: [f32; 4], clip: [f32; 4]) -> Option<[f32; 4]> {
    let (x, y) = (r[0].max(clip[0]), r[1].max(clip[1]));
    let w = (r[0] + r[2]).min(clip[0] + clip[2]) - x;
    let h = (r[1] + r[3]).min(clip[1] + clip[3]) - y;
    (w > 0.0 && h > 0.0).then_some([x, y, w, h])
}

fn field_key(f: &FormField) -> String {
    let (n, g) = f.object_number();
    format!("field:{n}.{g}")
}

fn comment_key(a: &Annot) -> String {
    match a.object_number() {
        Some((n, g)) => format!("comment:{n}.{g}"),
        None => format!("comment:p{}.{:?}", a.page, a.rect),
    }
}

fn mark_key(path: &[usize]) -> String {
    let path: Vec<String> = path.iter().map(ToString::to_string).collect();
    format!("mark:{}", path.join("."))
}

fn mark<'a>(items: &'a [OutlineItem], path: &[usize]) -> Option<&'a OutlineItem> {
    let (first, rest) = path.split_first()?;
    let it = items.get(*first)?;
    if rest.is_empty() {
        Some(it)
    } else {
        mark(&it.children, rest)
    }
}

impl ReaderWindow {
    /// The dialog of the shared kind over the window, whichever part opened it.
    pub(super) fn dialog31(&self) -> Option<&Dialog> {
        let p = &self.prefs6;
        self.dialog
            .as_ref()
            .map(|d| &d.0)
            .or(self.extra.text.as_ref().map(|d| &d.0))
            .or(self.tabs4.search_dialog.as_ref())
            .or(self.tabs4.field_dialog.as_ref().map(|d| &d.0))
            .or(self.tabs5.dialog.as_ref().map(|d| &d.0))
            .or(p.batch_ask.as_ref())
            .or(p.author_ask.as_ref())
            .or(p.caret_ask.as_ref().map(|d| &d.0))
            .or(self.panels8.asking31())
    }

    pub(crate) fn state31(&self, name: &str, key: &str) -> String {
        format!("{name}, {}", self.t(key))
    }

    /// The elements of the window. What takes the pointer first comes first: a menu's rows,
    /// a dialog's controls, then the rest (not usable while a dialog is over it).
    pub fn accessibility31(&self) -> Vec<AccessItem> {
        let (over, mut out): (Vec<_>, Vec<_>) = self.accessibility17().into_iter().partition(|i| {
            i.key.contains("menu") && !i.key.starts_with("cmd:")
                || i.key.starts_with("sub")
                || i.key.starts_with("dialog")
        });
        let (menus, _): (Vec<_>, Vec<_>) =
            over.into_iter().partition(|i| !i.key.starts_with("dialog"));
        // The cascade lies over the menu; rows before the box that holds them.
        let rank = |i: &AccessItem| {
            u8::from(!i.key.starts_with("sub")) * 2 + u8::from(i.role == AccessRole::Menu)
        };
        let mut front = menus;
        front.sort_by_key(rank);
        front.extend(self.dialog_items31());
        front.extend(self.sign_items33());
        front.extend(self.own_items31());
        let at = out.iter().position(|i| i.role == AccessRole::Document);
        let mut inner = self.doc_tab_items31();
        inner.extend(self.panel_items31());
        inner.extend(self.note_items31());
        inner.extend(self.field_items31());
        let at = at.unwrap_or(out.len());
        out.splice(at..at, inner);
        out.retain(|i| !self.under_file31(i.rect));
        if self.covered24() || self.panels8.filtering31() || self.panels8.asking31().is_some() {
            for i in &mut out {
                i.enabled = false;
            }
        }
        front.extend(out);
        front
    }

    fn dialog_items31(&self) -> Vec<AccessItem> {
        self.dialog31()
            .map_or_else(Vec::new, |d| self.dialog_parts31(d))
    }

    /// The elements of dialog `d`.
    pub(crate) fn dialog_parts31(&self, d: &Dialog) -> Vec<AccessItem> {
        let item = |key, name, role, rect, selected| AccessItem {
            key,
            name,
            role,
            rect,
            enabled: true,
            selected,
        };
        let mut out = Vec::new();
        for (i, (label, r, on)) in d.access_tabs31().into_iter().enumerate() {
            out.push(item(
                format!("dialogtab:{i}"),
                label,
                AccessRole::Tab,
                r,
                on,
            ));
        }
        for f in d.access_fields31() {
            let (name, role) = match (f.check, f.value) {
                (Some(on), _) => {
                    let state = if on { "checked" } else { "unchecked" };
                    let box_ = self.state31(&f.label, "pdfA11y31.checkBox");
                    (
                        self.state31(&box_, &format!("pdfA11y31.{state}")),
                        AccessRole::Button,
                    )
                }
                (None, Some(v)) if !v.is_empty() => (format!("{}: {v}", f.label), AccessRole::Edit),
                _ => (f.label, AccessRole::Edit),
            };
            let on = f.check == Some(true);
            out.push(item(
                format!("dialogfield:{}", f.index),
                name,
                role,
                f.rect,
                on,
            ));
        }
        let (title, rect, buttons) = d.access_parts();
        for (i, (label, r)) in buttons.into_iter().enumerate() {
            let key = format!("dialogbtn:{i}");
            out.push(item(key, label, AccessRole::Button, r, false));
        }
        let mut name = if title.is_empty() {
            self.t("pdfReader17.dialog")
        } else {
            title.to_owned()
        };
        let message = d.access_message31();
        if !message.is_empty() {
            name = format!("{name}. {message}");
        }
        out.push(item("dialog".into(), name, AccessRole::Window, rect, false));
        out
    }

    fn doc_tab_items31(&self) -> Vec<AccessItem> {
        let rects = self.doc_tab_rects.iter().zip(&self.tabs).enumerate();
        rects
            .filter(|(_, ((r, _), _))| r[2] > 0.0)
            .map(|(i, ((r, _), t))| AccessItem {
                key: format!("doctab:{i}"),
                name: if t.view.modified() {
                    self.state31(&t.name, "pdfA11y31.changed")
                } else {
                    t.name.clone()
                },
                role: AccessRole::Tab,
                rect: *r,
                enabled: true,
                selected: i == self.active && !self.show_start,
            })
            .collect()
    }

    /// The rows of the bookmarks, page thumbnails and comments in sight.
    fn panel_items31(&self) -> Vec<AccessItem> {
        let (Some(panel), Some(t)) = (self.panel_open(), self.tabs.get(self.active)) else {
            return Vec::new();
        };
        let r = self.panel_rect;
        if r[2] <= 0.0 || !self.showing_doc() {
            return Vec::new();
        }
        let row = |key, name, rect, selected| AccessItem {
            key,
            name,
            role: AccessRole::Button,
            rect,
            enabled: true,
            selected,
        };
        if panel == Panel::Comments {
            let list = self.panels8.rows.iter().filter_map(|(b, h)| {
                let a = match h {
                    Hit::Card(a) => a,
                    Hit::ReplyBox | Hit::SendReply => {
                        let send = *h == Hit::SendReply;
                        let (key, name) = if send {
                            ("reply:send", "pdfPanels.sendReply")
                        } else {
                            ("reply:box", "pdfPanels.addReply")
                        };
                        let role = if send {
                            AccessRole::Button
                        } else {
                            AccessRole::Edit
                        };
                        let r = clipped(*b, r)?;
                        let item = row(key.into(), self.t(name), r, false);
                        return Some(AccessItem { role, ..item });
                    }
                    Hit::Mark => {
                        let a = self.extra.selected.as_ref()?;
                        let on = self.view()?.doc().comment_state(a).marked;
                        let state = if on { "checked" } else { "unchecked" };
                        let name = self.t("pdfPanels.mark");
                        let name = self.state31(&name, "pdfA11y31.checkBox");
                        let name = self.state31(&name, &format!("pdfA11y31.{state}"));
                        return Some(row("reply:mark".into(), name, clipped(*b, r)?, on));
                    }
                    _ => return None,
                };
                let kind = self.t(kind_label(a.kind));
                let args = [
                    ("kind", kind.as_str()),
                    ("author", a.author.as_str()),
                    ("page", &(a.page + 1).to_string()),
                    ("text", a.contents.as_str()),
                ];
                let on = self.extra.selected.as_ref();
                Some(row(
                    comment_key(a),
                    self.strings.fmt("pdfA11y31.comment", &args),
                    clipped(*b, r)?,
                    on.is_some_and(|s| s.same_comment(a)),
                ))
            });
            let mut out = self.data_items31(panel);
            out.extend(list);
            return out;
        }
        if matches!(panel, Panel::Layers | Panel::Attachments) {
            return self.data_items31(panel);
        }
        if panel == Panel::Refs {
            return self.ref_items35();
        }
        let current = t.view.current_page();
        let rows = self.panel_rows.iter().filter_map(|(y, h, what)| {
            let b = clipped([r[0], *y, r[2], *h], r)?;
            match what {
                PanelRow::Outline(path, _, toggle) if panel == Panel::Bookmarks => {
                    let mut name = mark(&t.outline, path)?.title.clone();
                    if toggle.is_some() {
                        let open = t.expanded.contains(path);
                        let key = if open { "expanded" } else { "collapsed" };
                        name = self.state31(&name, &format!("pdfA11y31.{key}"));
                    }
                    let on = self.selected_outline.as_ref() == Some(path);
                    Some(row(mark_key(path), name, b, on))
                }
                PanelRow::Page(i) if panel == Panel::Pages => {
                    let name = format!(
                        "{} {}",
                        self.t("pdfReader.page"),
                        super::page_label_short(t.view.doc(), *i)
                    );
                    Some(row(
                        format!("thumb:{i}"),
                        name,
                        b,
                        self.marked31(*i, current),
                    ))
                }
                PanelRow::Extra(cmd) if !cmd.is_empty() => {
                    let e = if panel == Panel::Report {
                        &self.report_panel
                    } else {
                        &self.extra_panel
                    };
                    let of = e.as_ref()?.rows.iter().find(|r| r.3 == *cmd)?;
                    let parts = [of.1.as_str()].into_iter().chain(of.2.lines());
                    let parts: Vec<&str> = parts.filter(|s| !s.is_empty()).collect();
                    Some(row(format!("extra:{cmd}"), parts.join(", "), b, false))
                }
                _ => None,
            }
        });
        rows.collect()
    }

    /// The form fields in sight: name, value or state.
    fn field_items31(&self) -> Vec<AccessItem> {
        let Some(v) = self.view().filter(|_| self.showing_doc()) else {
            return Vec::new();
        };
        let pages = v.visible_pages();
        let doc = v.doc();
        let fields = doc.form_fields().into_iter();
        fields
            .filter(|f| pages.contains(&f.page) && doc.field_on_view(f))
            .filter_map(|f| {
                let rect = clipped(v.doc_rect_to_window(f.page, f.rect)?, self.doc_rect)?;
                let role = match f.kind {
                    FieldKind::Text | FieldKind::Combo => AccessRole::Edit,
                    _ => AccessRole::Button,
                };
                Some(AccessItem {
                    key: field_key(&f),
                    name: self.field_name31(&f),
                    role,
                    rect,
                    enabled: !f.read_only,
                    selected: f.checked,
                })
            })
            .collect()
    }

    /// What a form field is called and says: its tooltip (ISO 32000-1 Table 220 `/TU`, the
    /// name for assistive technology) or name, its kind and its value or state.
    fn field_name31(&self, f: &FormField) -> String {
        let props = self.view().map(|v| v.doc().field_props(f));
        let tip = props.as_ref().map_or("", |p| p.tooltip.trim());
        let mut name = if tip.is_empty() { &f.name } else { tip }.to_owned();
        let kind = match f.kind {
            FieldKind::CheckBox => "checkBox",
            FieldKind::Radio => "radio",
            FieldKind::Combo => "combo",
            FieldKind::List => "list",
            FieldKind::Signature => "signature",
            _ => "",
        };
        if !kind.is_empty() {
            name = self.state31(&name, &format!("pdfA11y31.{kind}"));
        }
        match f.kind {
            FieldKind::CheckBox | FieldKind::Radio => {
                let key = if f.checked { "checked" } else { "unchecked" };
                name = self.state31(&name, &format!("pdfA11y31.{key}"));
            }
            // A password is not read out.
            _ if props.as_ref().is_some_and(|p| p.password) => {
                name = self.state31(&name, "pdfA11y31.password");
            }
            FieldKind::Button => {}
            _ => {
                let typed = self.eleven.edit.as_ref().filter(|e| e.f.same_widget(f));
                let value = typed.map_or(f.value.as_str(), |e| e.text.as_str());
                if !value.is_empty() {
                    name = format!("{name}: {value}");
                }
            }
        }
        if props.as_ref().is_some_and(|p| p.required) {
            name = self.state31(&name, "pdfA11y31.required");
        }
        name
    }

    /// Key of the element with the keyboard focus.
    pub fn access_focus31(&self) -> Option<String> {
        if self.menu.is_none() {
            if let Some(d) = self.dialog31() {
                let shown = d.access_fields31();
                let on = d.access_focus31();
                return Some(match on.filter(|i| shown.iter().any(|f| f.index == *i)) {
                    Some(i) => format!("dialogfield:{i}"),
                    None => "dialog".into(),
                });
            }
        }
        if self.menu.is_none() {
            if let Some(key) = self.own_focus31() {
                return Some(key);
            }
        }
        if self.menu.is_none() && self.showing_doc() && !self.covered24() {
            if let Some((n, g)) = self.note_typed31() {
                return Some(format!("note:{n}.{g}:text"));
            }
            match self.keys7 {
                KeyLevel::Tabs { focus } => return Some(format!("tab:{focus}")),
                KeyLevel::Items { focus } => {
                    if let Some((id, _)) = self.key_items().get(focus) {
                        return Some(format!("cmd:{id}"));
                    }
                }
                KeyLevel::Off => {}
            }
            if let Some(f) = &self.eleven.focus {
                return Some(field_key(f));
            }
            if self.comments_have_keys31() {
                if let Some(a) = &self.extra.selected {
                    return Some(comment_key(a));
                }
            }
        }
        self.access_focus17()
    }

    /// Do what a click on element `key` does.
    pub fn invoke31(&mut self, key: &str, m: &dyn TextMeasure) -> bool {
        let front = ["dialog", "own:"].iter().any(|p| key.starts_with(p))
            || key.contains("menu")
            || key.starts_with("sub");
        if self.covered24() && !front {
            return false;
        }
        let own = [
            "dialog", "own:", "doctab:", "mark:", "thumb:", "comment:", "field:", "panel:",
            "layer:", "file:", "note:", "reply:", "extra:",
        ];
        if key.starts_with("tab:") && !self.file_backstage {
            // File shows its page as a click does; any other tab leaves it.
            if key == "tab:0" && self.tabs5.backstage.is_none() {
                self.open_reader_backstage();
                return true;
            }
            self.close_reader_backstage();
            if key == "tab:0" {
                return true;
            }
        }
        if !own.iter().any(|p| key.starts_with(p)) {
            return self.invoke17(key, m);
        }
        let item = self.accessibility31().into_iter().find(|i| i.key == key);
        let Some(i) = item.filter(|i| i.enabled && i.role != AccessRole::Window) else {
            return false;
        };
        let (x, y) = (i.rect[0] + i.rect[2] / 2.0, i.rect[1] + i.rect[3] / 2.0);
        if key.starts_with("field:") && !inside(self.doc_rect, x, y) {
            return false;
        }
        self.handle(Input::Move { x, y }, m);
        let (count, shift) = (1, false);
        self.handle(Input::Press { x, y, count, shift }, m);
        self.handle(Input::Release { x, y }, m);
        true
    }
}

#[cfg(test)]
#[path = "reader_access31_tests.rs"]
mod tests;
