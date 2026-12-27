//! Filling a form day to day (ISO 32000-2 §12.7): values go in through the field's built-in
//! format, range and mask, are stored plain and shown formatted; calculations read formatted
//! sources, groups and simplified field notation; choices store their export value
//! (§12.7.5.4 Table 234); several rows of a list; check boxes of one name with different
//! states; reset to the default values (§12.7.6.3); the order Tab visits the fields.
use crate::annot::text_obj;
use crate::field_props::{color_of, obj_text, FieldActionKind, FieldCalc, FieldValidate};
use crate::forms::{FieldKind, FormField};
use crate::widget_look15::{acro_form, attr, border_width};
use crate::{resolve, LinkTarget, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};

#[path = "fillfmt31.rs"]
mod fmt;
use fmt::Rule;

/// Why a field did not take a value.
#[derive(Debug, Clone, PartialEq)]
pub enum FillError {
    /// Not what the field's format takes; an example or the pattern it wants.
    Format(String),
    /// Outside the range allowed.
    Range(Option<f64>, Option<f64>),
    /// Read-only, gone or not writable.
    Other(String),
}

/// What a push button did.
#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    /// It changed the form.
    Done,
    /// Show this page, from this height (page points) when the action names one.
    Page(usize, Option<f32>),
    /// Open this address.
    Link(String),
    /// Run this named action (`NextPage`, `Print`…).
    Named(String),
    /// Its action is not one that is run (scripts, sending, other programs).
    NotRun,
}

/// How a choice or button field behaves while it is filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FillTraits {
    /// A combo box that takes text of one's own.
    pub editable: bool,
    /// A list with several rows chosen.
    pub several: bool,
    /// Pressing the chosen radio button clears it (`NoToggleToOff` is not set, Table 229).
    pub clears: bool,
}

const EDIT: i64 = 1 << 18;
const SEVERAL: i64 = 1 << 21;
const NO_TOGGLE_OFF: i64 = 1 << 14;
const IN_UNISON: i64 = 1 << 25;

impl FormField {
    /// Number and generation of the field's widget.
    #[must_use]
    pub fn object_number(&self) -> (u32, u16) {
        self.widget
    }
}

impl PdfDocument {
    fn attr31(&self, f: &FormField, key: &[u8]) -> Option<Object> {
        attr(&self.doc, self.doc.get_dictionary(f.widget).ok()?, key).cloned()
    }

    fn flags31(&self, f: &FormField) -> i64 {
        self.attr31(f, b"Ff")
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
    }

    /// The script of trigger `key` in the field's additional actions.
    fn script31(&self, f: &FormField, key: &[u8]) -> String {
        let read = || {
            let aa = self.attr31(f, b"AA")?;
            let a = resolve(&self.doc, aa.as_dict().ok()?.get(key).ok()?);
            Some(
                match resolve(&self.doc, a.as_dict().ok()?.get(b"JS").ok()?) {
                    Object::Stream(s) => {
                        crate::text_string(&crate::filters::stream_bytes(&self.doc, s).ok()?)
                    }
                    o => obj_text(o),
                },
            )
        };
        read().unwrap_or_default()
    }

    fn rule31(&self, f: &FormField) -> Rule {
        match f.kind {
            FieldKind::Text | FieldKind::Combo => {
                fmt::rule(&self.script31(f, b"F"), &self.script31(f, b"K"))
            }
            _ => Rule::Plain,
        }
    }

    /// Options of a choice field: export value, shown text.
    fn options31(&self, f: &FormField) -> Vec<(String, String)> {
        let Some(Object::Array(a)) = self.attr31(f, b"Opt") else {
            return Vec::new();
        };
        a.iter()
            .map(|o| match resolve(&self.doc, o) {
                Object::Array(p) => {
                    let at = |i: usize| p.get(i).map(|x| obj_text(resolve(&self.doc, x)));
                    let export = at(0).unwrap_or_default();
                    (export.clone(), at(1).unwrap_or(export))
                }
                x => (obj_text(x), obj_text(x)),
            })
            .collect()
    }

    /// How the field behaves while it is filled.
    #[must_use]
    pub fn fill_traits(&self, f: &FormField) -> FillTraits {
        let flags = self.flags31(f);
        FillTraits {
            editable: f.kind == FieldKind::Combo && flags & EDIT != 0,
            several: f.kind == FieldKind::List && flags & SEVERAL != 0,
            clears: f.kind == FieldKind::Radio && flags & NO_TOGGLE_OFF == 0,
        }
    }

    /// Colour and width in points of the frame round the field's box (`/MK /BC`, §12.5.6.19
    /// Table 192); it stays while the field is typed in.
    #[must_use]
    pub fn field_frame(&self, f: &FormField) -> Option<([u8; 3], f32)> {
        let d = self.doc.get_dictionary(f.widget).ok()?;
        let mk = resolve(&self.doc, d.get(b"MK").ok()?).as_dict().ok()?;
        let c = color_of(Some(resolve(&self.doc, mk.get(b"BC").ok()?)))?;
        let width = border_width(&self.doc, d);
        (width > 0.0).then(|| (c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8), width))
    }

    /// The value as it is typed over: a combo box's shown text, a number with the field's own
    /// decimal mark, else the stored value.
    #[must_use]
    pub fn typed_value(&self, f: &FormField) -> String {
        let v = match self.attr31(f, b"V") {
            // A long text may be a stream (§7.9.3).
            Some(Object::Stream(s)) => crate::filters::stream_bytes(&self.doc, &s)
                .map(|b| crate::text_string(&b))
                .unwrap_or_default(),
            _ => f.value.clone(),
        };
        let v = match f.kind {
            FieldKind::Combo => self
                .options31(f)
                .into_iter()
                .find(|(e, _)| *e == v)
                .map_or(v, |o| o.1),
            _ => v,
        };
        self.rule31(f).edit(&v)
    }

    /// Whether the field can go on being typed in from `text`.
    #[must_use]
    pub fn takes_typing(&self, f: &FormField, text: &str) -> bool {
        self.rule31(f).takes(text)
    }

    /// What typing in `f` is held to; read once when the field is entered.
    #[must_use]
    pub fn typing_rule(&self, f: &FormField) -> TypingRule {
        TypingRule(self.rule31(f))
    }

    /// Whether the widget is on the page for the user (§12.5.3 Hidden, NoView).
    #[must_use]
    pub fn field_on_view(&self, f: &FormField) -> bool {
        self.doc
            .get_dictionary(f.widget)
            .ok()
            .and_then(|d| d.get(b"F").ok())
            .and_then(|o| o.as_i64().ok())
            .is_none_or(|v| v & (2 | 32) == 0)
    }

    /// Widgets that show the field's value: its own, and those of fields of the same full name
    /// (joined files have them; §12.7.4.2 makes them one field).
    fn widgets31(&self, f: &FormField) -> Vec<FormField> {
        self.form_fields()
            .into_iter()
            .filter(|x| x.field == f.field || (x.name == f.name && x.kind == f.kind))
            .collect()
    }

    /// Store `v` and give every widget its look with the text `shown`.
    fn write31(
        &mut self,
        f: &FormField,
        v: Option<&Object>,
        shown: Option<&(String, bool)>,
        rows: Option<&[usize]>,
    ) -> Result<(), String> {
        let widgets = self.widgets31(f);
        let mut fields: Vec<ObjectId> = widgets.iter().map(|w| w.field).collect();
        fields.dedup();
        for id in fields {
            self.touch(id);
            if let Ok(d) = self.doc.get_dictionary_mut(id) {
                match v {
                    Some(v) => d.set("V", v.clone()),
                    None => {
                        d.remove(b"V");
                    }
                }
                // The chosen rows follow the value (Table 234); rich text would hide it.
                d.remove(b"I");
                d.remove(b"RV");
                if let Some(r) = rows.filter(|r| !r.is_empty()) {
                    let r = r.iter().filter_map(|i| i64::try_from(*i).ok());
                    d.set("I", Object::Array(r.map(Object::Integer).collect()));
                }
            }
        }
        for w in widgets {
            let Some((text, red)) = shown else {
                self.widget_appearance15(w.widget, b"")?;
                continue;
            };
            // The look is made from the widget's own entries, so they hold what is shown while
            // it is made.
            self.touch(w.widget);
            let da = self
                .attr31(&w, b"DA")
                .or_else(|| acro_form(&self.doc)?.get(b"DA").ok().cloned())
                .map(|o| obj_text(resolve(&self.doc, &o)))
                .unwrap_or_default();
            let d = self
                .doc
                .get_dictionary_mut(w.widget)
                .map_err(|e| e.to_string())?;
            let kept = [b"V".as_slice(), b"DA"].map(|k| d.get(k).ok().cloned());
            d.set("V", text_obj(text));
            if *red {
                d.set("DA", text_obj(&format!("{da} 1 0 0 rg")));
            }
            let made = self.widget_appearance15(w.widget, b"");
            if let Ok(d) = self.doc.get_dictionary_mut(w.widget) {
                for (k, old) in [b"V".as_slice(), b"DA"].into_iter().zip(kept) {
                    match old {
                        Some(o) => d.set(k, o),
                        None => {
                            d.remove(k);
                        }
                    }
                }
            }
            made?;
        }
        Ok(())
    }

    /// Store plain value `v` of a text field or combo box.
    fn store31(&mut self, f: &FormField, v: &str) -> Result<(), String> {
        let rule = self.rule31(f);
        let shown = match f.kind {
            FieldKind::Combo => self
                .options31(f)
                .into_iter()
                .find(|(e, _)| e == v)
                .map_or_else(|| v.to_owned(), |o| o.1),
            _ => v.to_owned(),
        };
        let shown = (rule != Rule::Plain).then(|| rule.show(&shown));
        self.write31(f, Some(&text_obj(v)), shown.as_ref(), None)
    }

    /// Fill a text field or combo box with what was typed or chosen (the shown text of an
    /// option stores its export value).
    ///
    /// # Errors
    /// The format or the range does not take it, or the field is read-only.
    pub fn fill_text(&mut self, f: &FormField, typed: &str) -> Result<(), FillError> {
        if f.read_only {
            return Err(FillError::Other("the field is read-only".into()));
        }
        if f.kind == FieldKind::List {
            let row = self.options31(f).iter().position(|o| o.1 == typed);
            return self.fill_rows(f, row.as_slice());
        }
        let rule = self.rule31(f);
        let option = (f.kind == FieldKind::Combo)
            .then(|| self.options31(f).into_iter().find(|o| o.1 == typed))
            .flatten();
        let v = match option {
            Some((export, _)) => export,
            None => rule
                .store(typed)
                .ok_or_else(|| FillError::Format(rule.example()))?,
        };
        if let FieldValidate::Range(lo, hi) = self.field_props(f).validate {
            if !v.trim().is_empty() {
                let inside = fmt::stored_number(&v, &rule)
                    .is_some_and(|x| lo.is_none_or(|l| x >= l) && hi.is_none_or(|h| x <= h));
                if !inside {
                    return Err(FillError::Range(lo, hi));
                }
            }
        }
        self.begin("fill field");
        let r = self.store31(f, &v);
        self.commit();
        r.map_err(FillError::Other)
    }

    /// Rows chosen in a list box.
    #[must_use]
    pub fn chosen_rows(&self, f: &FormField) -> Vec<usize> {
        let values: Vec<String> = match self.attr31(f, b"V") {
            Some(Object::Array(a)) => a.iter().map(|o| obj_text(resolve(&self.doc, o))).collect(),
            Some(o) => vec![obj_text(&o)],
            None => return Vec::new(),
        };
        let options = self.options31(f);
        (0..options.len())
            .filter(|&i| values.contains(&options[i].0) || values.contains(&options[i].1))
            .collect()
    }

    /// Choose `rows` of a list box: one value, or an array of them when there are several.
    ///
    /// # Errors
    /// The field is read-only.
    pub fn fill_rows(&mut self, f: &FormField, rows: &[usize]) -> Result<(), FillError> {
        if f.read_only {
            return Err(FillError::Other("the field is read-only".into()));
        }
        let options = self.options31(f);
        let mut rows: Vec<usize> = rows
            .iter()
            .copied()
            .filter(|i| *i < options.len())
            .collect();
        rows.sort_unstable();
        rows.dedup();
        let mut values: Vec<Object> = rows.iter().map(|i| text_obj(&options[*i].0)).collect();
        let v = match values.len() {
            0 => None,
            1 => values.pop(),
            _ => Some(Object::Array(values)),
        };
        self.begin("fill field");
        let r = self.write31(f, v.as_ref(), None, Some(&rows));
        self.commit();
        r.map_err(FillError::Other)
    }

    /// Turn a check box or radio button on or off. Check boxes of one name turn on together
    /// only where their states have the same name (§12.7.5.2.3).
    ///
    /// # Errors
    /// The field is read-only or cannot be written.
    pub fn fill_mark(&mut self, f: &FormField, on: bool) -> Result<(), FillError> {
        if f.read_only {
            return Err(FillError::Other("the field is read-only".into()));
        }
        let widgets = self.widgets31(f);
        if widgets.iter().any(|w| w.on_state.is_none()) {
            // The states are made first.
            return self.set_field_checked(f, on).map_err(FillError::Other);
        }
        let state = f.on_state.clone().unwrap_or_default();
        let together = f.kind == FieldKind::CheckBox || self.flags31(f) & IN_UNISON != 0;
        self.begin("fill field");
        for w in &widgets {
            let lit = on
                && w.on_state.as_deref() == Some(state.as_slice())
                && (together || w.widget == f.widget);
            let v = if on { state.clone() } else { b"Off".to_vec() };
            self.touch(w.field);
            if let Ok(d) = self.doc.get_dictionary_mut(w.field) {
                d.set("V", Object::Name(v));
            }
            self.touch(w.widget);
            if let Ok(d) = self.doc.get_dictionary_mut(w.widget) {
                let s = if lit { state.clone() } else { b"Off".to_vec() };
                d.set("AS", Object::Name(s));
            }
        }
        self.commit();
        Ok(())
    }

    /// The number a calculation reads from the fields called `name`: a group's fields all
    /// count.
    fn numbers31(&self, fields: &[FormField], name: &str) -> Vec<f64> {
        let prefix = format!("{name}.");
        let exact = fields.iter().any(|f| f.name == name);
        let mut seen: Vec<&str> = Vec::new();
        let mut out = Vec::new();
        for f in fields {
            let named = if exact {
                f.name == name
            } else {
                f.name.starts_with(&prefix)
            };
            if !named || seen.contains(&f.name.as_str()) {
                continue;
            }
            match f.kind {
                FieldKind::Text | FieldKind::Combo => {
                    let v = fmt::stored_number(&f.value, &self.rule31(f));
                    out.push(v.unwrap_or(0.0));
                }
                // A mark counts as its export value.
                FieldKind::CheckBox | FieldKind::Radio => {
                    out.push(f.value.trim().parse().unwrap_or(0.0));
                }
                _ => continue,
            }
            seen.push(&f.name);
        }
        out
    }

    /// Work out the calculated fields in their order (`/CO`, §12.7.3 Table 224): the simple
    /// calculations and simplified field notation. Returns how many values changed.
    ///
    /// # Errors
    /// A field cannot be written.
    pub fn recalculate(&mut self) -> Result<usize, String> {
        let order: Vec<ObjectId> = acro_form(&self.doc)
            .and_then(|a| a.get(b"CO").ok())
            .and_then(|o| resolve(&self.doc, o).as_array().ok())
            .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
            .unwrap_or_default();
        let mut changed = 0;
        for id in order {
            let fields = self.form_fields();
            let Some(target) = fields.iter().find(|f| f.field == id || f.widget == id) else {
                continue;
            };
            let v = match self.field_props(target).calculate {
                FieldCalc::Simple(op, names) => {
                    let all: Vec<f64> = names
                        .iter()
                        .flat_map(|n| self.numbers31(&fields, n))
                        .collect();
                    Some(match op.as_str() {
                        _ if all.is_empty() => 0.0,
                        "PRD" => all.iter().product(),
                        "AVG" => all.iter().sum::<f64>() / all.len() as f64,
                        "MIN" => all.iter().copied().fold(f64::INFINITY, f64::min),
                        "MAX" => all.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        _ => all.iter().sum(),
                    })
                }
                FieldCalc::Notation(e) => {
                    fmt::notation(&e, &|n| self.numbers31(&fields, n).iter().sum())
                }
                _ => continue,
            };
            let text = v.map(crate::calc_text).unwrap_or_default();
            if target.value == text {
                continue;
            }
            let f = target.clone();
            self.begin("fill field");
            let r = self.store31(&f, &text);
            self.commit();
            r?;
            changed += 1;
        }
        Ok(changed)
    }

    /// Give fields their default values back (`/DV`, §12.7.6.3), or empty them; `only`: those
    /// of these names (and below them). Calculated fields follow.
    ///
    /// # Errors
    /// A field cannot be written.
    pub fn reset_to_defaults(&mut self, only: Option<&[String]>) -> Result<(), String> {
        self.begin_group("reset form");
        let r = self.reset31(only);
        self.end_group();
        r
    }

    fn reset31(&mut self, only: Option<&[String]>) -> Result<(), String> {
        let mut seen = std::collections::HashSet::new();
        for f in self.form_fields() {
            let named = only.is_none_or(|n| {
                n.iter()
                    .any(|n| f.name == *n || f.name.starts_with(&format!("{n}.")))
            });
            if !named || !seen.insert(f.field) {
                continue;
            }
            let dv = self.attr31(&f, b"DV");
            match f.kind {
                FieldKind::Text | FieldKind::Combo => match dv.map(|o| obj_text(&o)) {
                    Some(v) if !v.is_empty() => self.store31(&f, &v)?,
                    _ => self.write31(&f, None, None, None)?,
                },
                FieldKind::List => self.write31(&f, dv.as_ref(), None, None)?,
                FieldKind::CheckBox | FieldKind::Radio => {
                    let state = dv.map(|o| obj_text(&o)).filter(|s| s != "Off");
                    let widgets = self.widgets31(&f);
                    let on = state.and_then(|s| {
                        widgets
                            .iter()
                            .find(|w| w.on_state.as_deref() == Some(s.as_bytes()))
                    });
                    let lit = on.is_some();
                    let w = FormField {
                        read_only: false,
                        ..on.unwrap_or(&f).clone()
                    };
                    self.fill_mark(&w, lit)
                        .map_err(|e| format!("cannot reset {}: {e:?}", w.name))?;
                }
                FieldKind::Button | FieldKind::Signature => {}
            }
        }
        self.recalculate().map(|_| ())
    }

    /// The fields in the order Tab visits them: page by page; `/Tabs` R by rows and C by
    /// columns (boxes that overlap by half are in one), else as the page lists them; one stop
    /// per radio group; push buttons that do something are stops too.
    #[must_use]
    pub fn fill_order(&self) -> Vec<FormField> {
        let mut pages: Vec<Vec<FormField>> = vec![Vec::new(); self.pages.len()];
        for f in self.form_fields() {
            let stop = match f.kind {
                FieldKind::Signature => false,
                FieldKind::Button => self
                    .doc
                    .get_dictionary(f.widget)
                    .is_ok_and(|d| d.has(b"A") || d.has(b"AA")),
                _ => true,
            };
            if stop && !f.read_only && self.field_on_view(&f) {
                if let Some(p) = pages.get_mut(f.page) {
                    p.push(f);
                }
            }
        }
        let mut out: Vec<FormField> = Vec::new();
        for (i, mut on_page) in pages.into_iter().enumerate() {
            if on_page.is_empty() {
                continue;
            }
            let page = self.doc.get_dictionary(self.pages[i].id).ok();
            let tabs = page
                .and_then(|d| d.get(b"Tabs").ok())
                .and_then(|t| resolve(&self.doc, t).as_name().ok())
                .unwrap_or_default();
            match tabs {
                b"R" => on_page = in_bands(on_page, 1),
                b"C" => on_page = in_bands(on_page, 0),
                _ => {
                    let listed: std::collections::HashMap<ObjectId, usize> = page
                        .and_then(|d| d.get(b"Annots").ok())
                        .and_then(|o| resolve(&self.doc, o).as_array().ok())
                        .map(|a| {
                            a.iter()
                                .enumerate()
                                .filter_map(|(i, o)| Some((o.as_reference().ok()?, i)))
                                .collect()
                        })
                        .unwrap_or_default();
                    on_page.sort_by_key(|f| listed.get(&f.widget).copied().unwrap_or(usize::MAX));
                }
            }
            for f in on_page {
                let group = (f.kind == FieldKind::Radio)
                    .then(|| out.iter().position(|o| o.field == f.field))
                    .flatten();
                match group {
                    // The chosen button stands for the group.
                    Some(k) if f.checked && !out[k].checked => out[k] = f,
                    Some(_) => {}
                    None => out.push(f),
                }
            }
        }
        out
    }

    /// Press a push button: reset, hide and show are done here, the rest is for the caller.
    pub fn press_button(&mut self, f: &FormField) -> Option<Pressed> {
        if f.kind != FieldKind::Button {
            return None;
        }
        // What the action is about is read from the action chosen: it may be the widget's own
        // or one of its additional actions.
        let (chosen, raw) = self
            .raw_actions(f)
            .into_iter()
            .find(|(a, _)| a.trigger == "U" || a.trigger == "D")?;
        // A place in the document, however it is written (§12.3.2).
        if raw.get(b"S").and_then(Object::as_name).ok() == Some(b"GoTo".as_slice()) {
            if let Some(LinkTarget::Page { index, top }) =
                crate::action_target(&self.doc, &raw, &crate::places39::Places::new(&self.pages))
            {
                return Some(Pressed::Page(index, top));
            }
        }
        Some(match chosen.kind {
            FieldActionKind::ResetForm => {
                let names = self.reset_names31(&raw);
                match self.reset_to_defaults(names.as_deref()) {
                    Ok(()) => Pressed::Done,
                    Err(_) => Pressed::NotRun,
                }
            }
            FieldActionKind::ShowHide(..) => {
                let (names, hide) = self.hide_target(&raw);
                match self.hide_fields(&names, hide) {
                    Ok(n) if n > 0 => Pressed::Done,
                    _ => Pressed::NotRun,
                }
            }
            FieldActionKind::GoTo(p) => Pressed::Page(p, None),
            FieldActionKind::WebLink(u) => Pressed::Link(u),
            FieldActionKind::MenuItem(n) => Pressed::Named(n),
            _ => Pressed::NotRun,
        })
    }

    /// Names reset action `a` is about (`/Fields`, `/Flags` bit 1: all but these); `None`: every
    /// field.
    fn reset_names31(&self, a: &Dictionary) -> Option<Vec<String>> {
        let list = resolve(&self.doc, a.get(b"Fields").ok()?).as_array().ok()?;
        let fields = self.form_fields();
        let names: Vec<String> = list
            .iter()
            .filter_map(|o| match o.as_reference() {
                Ok(id) => fields
                    .iter()
                    .find(|x| x.field == id || x.widget == id)
                    .map(|x| x.name.clone()),
                Err(_) => Some(obj_text(o)),
            })
            .collect();
        let but = a
            .get(b"Flags")
            .and_then(Object::as_i64)
            .is_ok_and(|v| v & 1 != 0);
        Some(if but {
            let out = |x: &str| {
                names
                    .iter()
                    .any(|n| x == n || x.starts_with(&format!("{n}.")))
            };
            fields
                .into_iter()
                .map(|x| x.name)
                .filter(|x| !out(x))
                .collect()
        } else {
            names
        })
    }
}

/// What typing in a field is held to.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TypingRule(Rule);

impl TypingRule {
    /// Whether typing can go on from `text`.
    #[must_use]
    pub fn takes(&self, text: &str) -> bool {
        self.0.takes(text)
    }
}

/// Boxes in rows (`axis` 1) or columns (0): boxes that overlap the first of a band by half are
/// in it, and stand in it by their place across.
fn in_bands(mut fields: Vec<FormField>, axis: usize) -> Vec<FormField> {
    let across = 1 - axis;
    fields.sort_by(|a, b| a.rect[axis].total_cmp(&b.rect[axis]));
    let mut bands: Vec<Vec<FormField>> = Vec::new();
    for f in fields {
        let (lo, hi) = (f.rect[axis], f.rect[axis + 2]);
        let same = bands.last().and_then(|b| b.first()).is_some_and(|g| {
            let (glo, ghi) = (g.rect[axis], g.rect[axis + 2]);
            hi.min(ghi) - lo.max(glo) >= (hi - lo).min(ghi - glo) / 2.0
        });
        match bands.last_mut().filter(|_| same) {
            Some(b) => b.push(f),
            None => bands.push(vec![f]),
        }
    }
    for b in &mut bands {
        b.sort_by(|a, b| a.rect[across].total_cmp(&b.rect[across]));
    }
    bands.concat()
}

#[cfg(test)]
#[path = "fill31_tests.rs"]
mod tests;
