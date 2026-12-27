//! Filling a form day to day (round 31, a child of `reader_window`): values go through the
//! field's format, range and calculations (`bo_pdfread::fill31`); combo boxes take their own
//! text where they allow it; lists take several rows; arrows walk radio groups; letters find an
//! option; push buttons do what is safe to do.
use super::ReaderWindow;
use crate::dialog::{Dialog, DialogButton, DialogKind};
use crate::{Input, Key, TextMeasure};
use bo_pdfread::{FieldKind, FillError, FormField, PdfDocument, Pressed};

/// Width of a combo box's ▾ button in points, with its border.
const DROP_W: f32 = 12.0;

/// The row of a list box the keyboard is at, and where a Shift range starts.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ListAt31 {
    at: usize,
    from: usize,
}

/// Letters typed to find an option.
#[derive(Debug, Clone, Default)]
pub(crate) struct Find31 {
    letters: String,
    since: Option<std::time::Instant>,
}

/// State of round 31.
#[derive(Debug, Default)]
pub(crate) struct Fill31 {
    list: ListAt31,
    find: Find31,
}

fn plain_number(v: f64) -> String {
    bo_pdfread::calc_text(v)
}

impl ReaderWindow {
    /// Change the document with `change`, then work out the calculated fields, as one undo
    /// step. False when the field did not take the value (the user is told why).
    pub(crate) fn fill31(
        &mut self,
        f: &FormField,
        change: impl FnOnce(&mut PdfDocument) -> Result<(), FillError>,
    ) -> bool {
        self.fill_then33(f, change, |d| d.recalculate().map(|_| ()))
    }

    /// [`Self::fill31`] with the calculation to do.
    fn fill_then33(
        &mut self,
        f: &FormField,
        change: impl FnOnce(&mut PdfDocument) -> Result<(), FillError>,
        calculate: impl FnOnce(&mut PdfDocument) -> Result<(), String>,
    ) -> bool {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return false;
        };
        let doc = t.view.doc_mut();
        let edits = doc.edit_count();
        doc.begin_group("fill field");
        let taken = change(doc);
        // A calculation that fails does not undo the value: the page shows what is there.
        let calculated = match taken {
            Ok(()) => calculate(doc),
            Err(_) => Ok(()),
        };
        doc.end_group();
        self.fields_changed31(edits);
        if let Err(e) = calculated {
            self.refused31(f, &FillError::Other(e));
        }
        match taken {
            Ok(()) => true,
            Err(e) => {
                self.refused31(f, &e);
                false
            }
        }
    }

    /// Fields changed since the document had `edits` edits: draw them again.
    fn fields_changed31(&mut self, edits: u32) {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        if t.view.doc().edit_count() == edits {
            return;
        }
        match t.view.doc().filled_places() {
            Some(places) => t.view.fields_changed31(&places),
            None => self.document_changed(),
        }
    }

    /// Tell why a value was not taken.
    fn refused31(&mut self, f: &FormField, e: &FillError) {
        let name = f.name.as_str();
        let text = match e {
            FillError::Format(like) => self
                .t("pdfFill31.format")
                .replace("{{name}}", name)
                .replace("{{example}}", like),
            FillError::Range(lo, hi) => {
                let key = match (lo, hi) {
                    (Some(_), None) => "pdfFill31.atLeast",
                    (None, Some(_)) => "pdfFill31.atMost",
                    _ => "pdfFill31.between",
                };
                self.t(key)
                    .replace("{{name}}", name)
                    .replace("{{low}}", &lo.map(plain_number).unwrap_or_default())
                    .replace("{{high}}", &hi.map(plain_number).unwrap_or_default())
            }
            FillError::Other(e) => {
                self.status.clone_from(e);
                return;
            }
        };
        self.message31(text);
    }

    /// A message box of the form.
    fn message31(&mut self, text: String) {
        let mut d = Dialog::new(
            DialogKind::WordCount,
            self.t("pdfFill31.title"),
            Vec::new(),
            vec![(self.t("pdfReader.ok"), DialogButton::Ok)],
            vec![text],
        );
        d.layout(&crate::editor_window::Estimate, self.size, self.scale);
        self.dialog = Some((d, None));
    }

    /// Whether the field is typed in: text fields, and combo boxes that allow own text.
    pub(crate) fn typed_in31(&self, f: &FormField) -> bool {
        match f.kind {
            FieldKind::Text => true,
            FieldKind::Combo => self.view().is_some_and(|v| v.doc().fill_traits(f).editable),
            _ => false,
        }
    }

    /// The field as it is now.
    pub(crate) fn field_now31(&self, f: &FormField) -> Option<FormField> {
        let all = self.view()?.doc().form_fields();
        all.into_iter().find(|g| g.same_widget(f))
    }

    /// Whether a press at window x stands on a combo box's ▾.
    pub(crate) fn on_drop31(&self, f: &FormField, x: f32) -> bool {
        self.view().is_some_and(|v| {
            v.doc_rect_to_window(f.page, f.rect)
                .is_some_and(|r| x >= r[0] + r[2] - (DROP_W * v.px_per_pt()).min(r[2] / 2.0))
        })
    }

    /// Press row `k` of a list box. A list that takes several rows turns the row on or off
    /// (Shift: the rows from the last one pressed).
    pub(crate) fn press_row31(&mut self, f: &FormField, k: usize, shift: bool) {
        if k >= f.options.len() {
            return;
        }
        let several = self.view().is_some_and(|v| v.doc().fill_traits(f).several);
        let from = self.fill31.list.from;
        self.fill31.list.at = k;
        if !(several && shift) {
            self.fill31.list.from = k;
        }
        let rows = match (several, shift) {
            (false, _) => vec![k],
            (true, true) => (from.min(k)..=from.max(k)).collect(),
            (true, false) => {
                let mut rows = self
                    .view()
                    .map(|v| v.doc().chosen_rows(f))
                    .unwrap_or_default();
                if rows.contains(&k) {
                    rows.retain(|r| *r != k);
                } else {
                    rows.push(k);
                }
                rows
            }
        };
        self.fill31(f, |d| d.fill_rows(f, &rows));
    }

    /// Press a check box or radio button (`Space` does the same).
    pub(crate) fn press_mark31(&mut self, f: &FormField) {
        let on = match f.kind {
            FieldKind::Radio => {
                let clears = self.view().is_some_and(|v| v.doc().fill_traits(f).clears);
                !(f.checked && clears)
            }
            _ => !f.checked,
        };
        if f.checked == on {
            return;
        }
        self.fill31(f, |d| d.fill_mark(f, on));
    }

    /// Press a push button; false when it has nothing to do.
    pub(crate) fn press_button31(&mut self, f: &FormField, m: &dyn TextMeasure) -> bool {
        let Some(t) = self.tabs.get_mut(self.active) else {
            return false;
        };
        let edits = t.view.doc().edit_count();
        let Some(p) = t.view.doc_mut().press_button(f) else {
            return false;
        };
        match p {
            Pressed::Done => self.fields_changed31(edits),
            Pressed::Page(i, top) => t.view.go_to(i, top),
            Pressed::Link(u) => self.confirm_url(u, m),
            Pressed::Named(n) => {
                let cmd = match n.as_str() {
                    "NextPage" => "page.next",
                    "PrevPage" => "page.prev",
                    "FirstPage" => "page.first",
                    "LastPage" => "page.last",
                    "Print" => "file.print",
                    "SaveAs" => "file.saveAs",
                    "Find" => "find",
                    _ => {
                        self.message31(self.t("pdfFill31.notRun"));
                        return true;
                    }
                };
                self.run_command(cmd, m);
            }
            Pressed::NotRun => self.message31(self.t("pdfFill31.notRun")),
        }
        true
    }

    /// Choose option `k` of a combo or list box from the keyboard.
    fn choose31(&mut self, f: &FormField, k: usize) {
        let Some(v) = f.options.get(k).cloned() else {
            return;
        };
        if f.kind == FieldKind::List {
            self.fill31.list = ListAt31 { at: k, from: k };
            self.fill31(f, |d| d.fill_rows(f, &[k]));
        } else {
            self.fill31(f, |d| d.fill_text(f, &v));
        }
    }

    /// The option chosen now.
    fn chosen31(&self, f: &FormField) -> Option<usize> {
        let doc = self.view()?.doc();
        if f.kind == FieldKind::List {
            let rows = doc.chosen_rows(f);
            let at = self.fill31.list.at;
            return if rows.contains(&at) {
                Some(at)
            } else {
                rows.first().copied()
            };
        }
        let v = doc.typed_value(f);
        f.options.iter().position(|o| *o == v)
    }

    /// Keys of a choice field, a radio group or a button that has the keyboard; `None` leaves
    /// the input to the window.
    pub(crate) fn choice_keys31(
        &mut self,
        f: &FormField,
        input: &Input,
        m: &dyn TextMeasure,
    ) -> Option<bool> {
        let choice = matches!(f.kind, FieldKind::Combo | FieldKind::List);
        match *input {
            Input::Text(ref s) if s == " " && self.fill31.find.letters.is_empty() => {
                match f.kind {
                    FieldKind::CheckBox | FieldKind::Radio => self.press_mark31(f),
                    FieldKind::Combo => self.fill_field(f.clone(), m),
                    FieldKind::List => self.press_row31(f, self.fill31.list.at, false),
                    FieldKind::Button => return Some(self.press_button31(f, m)),
                    _ => {}
                }
                Some(true)
            }
            Input::Text(ref s) if choice => {
                self.find_option31(f, s);
                Some(true)
            }
            Input::Key(Key::Enter, _) if f.kind == FieldKind::Button => {
                Some(self.press_button31(f, m))
            }
            Input::Key(Key::Down, mods) if mods.alt && f.kind == FieldKind::Combo => {
                self.fill_field(f.clone(), m);
                Some(true)
            }
            Input::Key(k @ (Key::Up | Key::Down | Key::Home | Key::End), mods) if choice => {
                let last = f.options.len().checked_sub(1)?;
                let several = self.view().is_some_and(|v| v.doc().fill_traits(f).several);
                let cur = if several && (mods.ctrl || mods.shift) {
                    Some(self.fill31.list.at)
                } else {
                    self.chosen31(f)
                };
                let to = match (k, cur) {
                    (Key::End, _) => last,
                    (Key::Home, _) | (_, None) => 0,
                    (Key::Down, Some(i)) => (i + 1).min(last),
                    (_, Some(i)) => i.saturating_sub(1),
                };
                if several && mods.ctrl {
                    // Only the place moves; Space turns its row on or off.
                    self.fill31.list = ListAt31 { at: to, from: to };
                } else if several && mods.shift {
                    self.press_row31(f, to, true);
                } else if cur != Some(to) {
                    self.choose31(f, to);
                }
                Some(true)
            }
            Input::Key(k @ (Key::Up | Key::Down | Key::Left | Key::Right), _)
                if f.kind == FieldKind::Radio =>
            {
                let group: Vec<FormField> = self
                    .view()?
                    .doc()
                    .form_fields()
                    .into_iter()
                    .filter(|g| g.same_field(f))
                    .collect();
                let i = group.iter().position(|g| g.same_widget(f))?;
                let n = group.len();
                let next = match k {
                    Key::Down | Key::Right => (i + 1) % n,
                    _ => (i + n - 1) % n,
                };
                let g = group[next].clone();
                if !g.checked {
                    self.fill31(&g, |d| d.fill_mark(&g, true));
                }
                self.eleven.focus = Some(g);
                Some(true)
            }
            _ => None,
        }
    }

    /// Letters typed within a second find the option that starts with them; the same letter
    /// again goes to the next one.
    fn find_option31(&mut self, f: &FormField, typed: &str) {
        let fold = |s: &str| {
            use unicode_normalization::UnicodeNormalization;
            s.nfc().collect::<String>().to_lowercase()
        };
        let now = std::time::Instant::now();
        let find = &mut self.fill31.find;
        if find
            .since
            .is_none_or(|t| now.duration_since(t).as_millis() > 1000)
        {
            find.letters.clear();
        }
        find.since = Some(now);
        let again = find.letters == fold(typed);
        if !again {
            find.letters.push_str(&fold(typed));
        }
        let letters = find.letters.clone();
        let from = self
            .chosen31(f)
            .map_or(0, |i| i + usize::from(again || letters == fold(typed)));
        let n = f.options.len();
        let hit = (0..n)
            .map(|i| (from + i) % n)
            .find(|i| fold(&f.options[*i]).starts_with(&letters));
        if let Some(k) = hit {
            self.choose31(f, k);
        }
    }

    /// Give the fields their default values back (Form › Reset Form); typing under way is
    /// dropped with them.
    pub(crate) fn reset_form31(&mut self) {
        self.eleven.edit = None;
        self.eleven.focus = None;
        let Some(t) = self.tabs.get_mut(self.active) else {
            return;
        };
        let edits = t.view.doc().edit_count();
        if let Err(e) = t.view.doc_mut().reset_to_defaults(None) {
            self.status = e;
        }
        self.fields_changed31(edits);
    }
}

#[cfg(test)]
#[path = "reader_fill31_tests.rs"]
mod tests;
