//! Writing a field's properties back (ISO 32000-1 §12.7, §12.5.6.19): only what differs from
//! what the file says is written, so entries the Properties dialog does not show (export
//! values, a button's picture, actions of other kinds, fonts of the form, dash patterns) and
//! values it shows more coarsely stay exactly as they were.
use super::{
    action_dict, action_of, format_scripts, get, js_action, js_str, n, notation_script, nums,
    obj_text, resolve, text_obj, Dictionary, FieldAction, FieldActionKind, FieldCalc, FieldKind,
    FieldProps, FieldValidate, FormField, Object, ObjectId, PdfDocument, BIT_COMB, BIT_COMMIT,
    BIT_EDIT, BIT_FILE_SELECT, BIT_MULTILINE, BIT_MULTI_SELECT, BIT_NO_SCROLL, BIT_NO_SPELL,
    BIT_PASSWORD, BIT_READ_ONLY, BIT_REQUIRED, BIT_RICH, BIT_SORT, FIELD_FONTS, TRIGGERS,
};
use crate::objects::NewImage;
use crate::widget_look15::{acro_form, drawn_only};

const BIT_UNISON: i64 = 1 << 25;

/// Mark characters of check boxes and radio buttons (`/MK /CA`, ZapfDingbats) in the order of
/// [`FieldProps::mark`]: check, circle, cross, diamond, square, star.
pub(crate) const MARKS: [char; 6] = ['4', 'l', '8', 'u', 'n', 'H'];

/// Highlighting modes (`/H`, §12.5.6.19 Table 188) in the order of [`FieldProps::highlight`]:
/// none, invert, outline, push.
const HIGHLIGHTS: [&[u8]; 4] = [b"N", b"I", b"O", b"P"];

/// Resource names of [`FIELD_FONTS`] and their base fonts (§9.6.2.2).
const BASE_FONTS: [(&str, &str); 12] = [
    ("TiRo", "Times-Roman"),
    ("TiBo", "Times-Bold"),
    ("TiIt", "Times-Italic"),
    ("TiBI", "Times-BoldItalic"),
    ("Helv", "Helvetica"),
    ("HeBo", "Helvetica-Bold"),
    ("HeOb", "Helvetica-Oblique"),
    ("HeBO", "Helvetica-BoldOblique"),
    ("Cour", "Courier"),
    ("CoBo", "Courier-Bold"),
    ("CoOb", "Courier-Oblique"),
    ("CoBO", "Courier-BoldOblique"),
];

/// Longest chain of actions read (§12.6.2 `/Next`).
const MAX_CHAIN: usize = 64;

fn put(d: &mut Dictionary, key: &str, text: &str) {
    if text.is_empty() {
        d.remove(key.as_bytes());
    } else {
        d.set(key, text_obj(text));
    }
}

/// `/DA` with its font and size, or its colour, replaced; everything else as it is.
fn merged_da(old: &str, font: Option<(&str, f32)>, color: Option<[f32; 3]>) -> String {
    let mut parts: Vec<String> = old.split_whitespace().map(str::to_owned).collect();
    if let Some((res, size)) = font {
        let new = [format!("/{res}"), n(size)];
        match parts.iter().position(|p| p == "Tf").filter(|i| *i >= 2) {
            Some(i) => {
                parts.splice(i - 2..i, new);
            }
            None => {
                parts.splice(0..0, new.into_iter().chain(["Tf".to_owned()]));
            }
        }
    }
    if let Some([r, g, b]) = color {
        for (op, count) in [("g", 1), ("rg", 3), ("k", 4)] {
            while let Some(i) = parts.iter().position(|p| p == op) {
                parts.drain(i.saturating_sub(count)..=i);
            }
        }
        parts.extend([n(r), n(g), n(b), "rg".to_owned()]);
    }
    parts.join(" ")
}

/// The actions `a` starts, in the order they run, each without its `/Next`.
pub(super) fn chain(doc: &crate::store::Document, a: &Dictionary) -> Vec<Dictionary> {
    let mut out: Vec<Dictionary> = Vec::new();
    let mut todo = vec![a.clone()];
    while let Some(mut d) = todo.pop() {
        if out.len() >= MAX_CHAIN {
            break;
        }
        let next: Vec<Dictionary> = match get(doc, &d, b"Next") {
            Some(Object::Dictionary(x)) => vec![x.clone()],
            Some(Object::Array(v)) => v
                .iter()
                .take(MAX_CHAIN)
                .filter_map(|o| resolve(doc, o).as_dict().ok().cloned())
                .collect(),
            _ => Vec::new(),
        };
        d.remove(b"Next");
        out.push(d);
        if todo.len() < MAX_CHAIN {
            todo.extend(next.into_iter().rev());
        }
    }
    out
}

fn kind_of(doc: &crate::store::Document, a: Dictionary, pages: &[ObjectId]) -> FieldActionKind {
    action_of(doc, &a, pages).unwrap_or_else(|| FieldActionKind::Other {
        name: get(doc, &a, b"S").map(obj_text).unwrap_or_default(),
        action: a,
    })
}

impl PdfDocument {
    /// The dictionary under `key` of object `id`, wherever it is stored.
    fn part(&self, id: ObjectId, key: &[u8]) -> Dictionary {
        self.doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| get(&self.doc, d, key))
            .and_then(|o| o.as_dict().ok())
            .cloned()
            .unwrap_or_default()
    }

    /// Every action of widget `f` as the file has it: trigger, what it does, its dictionary.
    pub(crate) fn raw_actions(&self, f: &FormField) -> Vec<(FieldAction, Dictionary)> {
        let pages = self.pages.iter().map(|p| p.id).collect::<Vec<_>>();
        let mut out = Vec::new();
        let mut add = |trigger: &str, d: &Dictionary| {
            for raw in chain(&self.doc, d) {
                let action = FieldAction {
                    trigger: trigger.to_owned(),
                    kind: kind_of(&self.doc, raw.clone(), &pages),
                };
                out.push((action, raw));
            }
        };
        let own = self.part(f.widget, b"A");
        if !own.is_empty() {
            add("U", &own);
        }
        let aa = self.part(f.widget, b"AA");
        for t in TRIGGERS {
            if let Some(d) = get(&self.doc, &aa, t.as_bytes()).and_then(|o| o.as_dict().ok()) {
                add(t, d);
            }
        }
        out
    }

    /// What the options of a choice field stand for (§12.7.5.4 Table 234), one per option.
    pub(super) fn export_values(&self, f: &FormField) -> Vec<String> {
        let opt = self.attr(f, b"Opt");
        opt.as_ref()
            .and_then(|o| o.as_array().ok())
            .map(|a| {
                a.iter()
                    .map(|o| match resolve(&self.doc, o) {
                        Object::Array(pair) => pair
                            .first()
                            .map(|x| obj_text(resolve(&self.doc, x)))
                            .unwrap_or_default(),
                        x => obj_text(x),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// What only this module's part of the properties reads: marks, highlight, layout, export
    /// values, captions of the other states, actions.
    pub(super) fn more_props(&self, f: &FormField, p: &mut FieldProps) {
        let mk = self.part(f.widget, b"MK");
        let text = |k: &[u8]| get(&self.doc, &mk, k).map(obj_text).unwrap_or_default();
        let index = |v: usize| u8::try_from(v).unwrap_or(0);
        p.mark = text(b"CA")
            .chars()
            .next()
            .and_then(|c| MARKS.iter().position(|m| *m == c))
            .map_or(u8::from(f.kind == FieldKind::Radio), index);
        p.highlight = self
            .attr(f, b"H")
            .and_then(|o| {
                let h = o.as_name().ok()?;
                // `T` (toggle) is the older name of push.
                let h = if h == b"T" { b"P".as_slice() } else { h };
                HIGHLIGHTS.iter().position(|x| *x == h)
            })
            .map_or(1, index);
        p.layout = get(&self.doc, &mk, b"TP")
            .and_then(|o| o.as_i64().ok())
            .and_then(|t| u8::try_from(t).ok())
            .filter(|t| *t < 7)
            .unwrap_or(0);
        p.caption_down = text(b"AC");
        p.caption_over = text(b"RC");
        p.exports = self.export_values(f);
        p.actions = self.raw_actions(f).into_iter().map(|(a, _)| a).collect();
        if f.kind == FieldKind::Radio {
            let flags = self.attr(f, b"Ff").and_then(|o| o.as_i64().ok());
            p.unison = flags.is_some_and(|v| v & BIT_UNISON != 0);
            // The same bit means rich text in a text field.
            p.rich = false;
        }
    }

    /// The form's resources have the standard font `res` (§12.7.3 `/DR`), so that every reader
    /// can show text set in it.
    fn give_form_font(&mut self, res: &str) {
        let Some((_, base)) = BASE_FONTS.iter().find(|(r, _)| *r == res) else {
            return;
        };
        let Some(mut acro) = acro_form(&self.doc).cloned() else {
            return;
        };
        let inner = |doc: &crate::store::Document, d: &Dictionary, k: &[u8]| {
            get(doc, d, k)
                .and_then(|o| o.as_dict().ok())
                .cloned()
                .unwrap_or_default()
        };
        let mut dr = inner(&self.doc, &acro, b"DR");
        let mut fonts = inner(&self.doc, &dr, b"Font");
        if fonts.has(res.as_bytes()) {
            return;
        }
        let mut font = Dictionary::new();
        font.set("Type", Object::Name(b"Font".to_vec()));
        font.set("Subtype", Object::Name(b"Type1".to_vec()));
        font.set("BaseFont", Object::Name(base.as_bytes().to_vec()));
        font.set("Encoding", Object::Name(b"WinAnsiEncoding".to_vec()));
        fonts.set(res, font);
        dr.set("Font", fonts);
        acro.set("DR", dr);
        let Ok(root) = self.doc.trailer.get(b"Root").and_then(Object::as_reference) else {
            return;
        };
        let at = self
            .doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"AcroForm").ok())
            .and_then(|o| o.as_reference().ok());
        self.touch(at.unwrap_or(root));
        match at {
            Some(id) => {
                if let Ok(d) = self.doc.get_dictionary_mut(id) {
                    *d = acro;
                }
            }
            None => {
                if let Ok(c) = self.doc.get_dictionary_mut(root) {
                    c.set("AcroForm", acro);
                }
            }
        }
    }

    /// Write `p` to the field of widget `f` and, when its look changes, redraw its appearance
    /// (one undo step). What `p` leaves as [`Self::field_props`] reads it is not touched.
    ///
    /// # Errors
    /// When the name is empty or the box too small.
    pub fn set_field_props(&mut self, f: &FormField, p: &FieldProps) -> Result<(), String> {
        if p.name.trim().is_empty() {
            return Err("the field needs a name".into());
        }
        if p.rect[2] - p.rect[0] < 1.0 || p.rect[3] - p.rect[1] < 1.0 {
            return Err("the field is too small".into());
        }
        let was = self.field_props(f);
        let border = self.border31(f.widget);
        // A mark of a cross reference that moves: the one before it leads there.
        let refs = if p.rect == was.rect {
            Vec::new()
        } else {
            self.refs_of(&[f])
        };
        self.begin("field properties");
        self.touch(f.field);
        self.touch(f.widget);
        self.write_field(f, p, &was);
        self.write_text_style(f, p, &was);
        self.write_scripts(f, p, &was);
        self.write_widget(f, p, &was);
        if p.actions != was.actions {
            self.write_actions(f, p);
        }
        let r = if self.needs_new_look(f, p, &was, border) {
            self.widget_appearance31(f.widget, export_of(p).as_bytes(), border)
        } else {
            Ok(())
        };
        let r = r.and_then(|()| self.rejoin_refs(&refs));
        self.commit();
        r
    }

    /// [`Self::set_field_props`] with the push button's picture set (JPEG or PNG) or taken away
    /// (`/MK /I`, §12.5.6.19 Table 189), as one undo step.
    ///
    /// # Errors
    /// As [`Self::set_field_props`], or when the picture cannot be read.
    pub fn set_field_props_picture(
        &mut self,
        f: &FormField,
        p: &FieldProps,
        picture: Option<NewImage<'_>>,
    ) -> Result<(), String> {
        if f.kind != FieldKind::Button {
            return self.set_field_props(f, p);
        }
        self.begin("field properties");
        let r = (|| {
            self.set_field_props(f, p)?;
            let icon = picture.map(|b| self.icon_form(b)).transpose()?;
            self.touch(f.widget);
            let mut mk = self.part(f.widget, b"MK");
            if let Some(id) = icon {
                mk.set("I", Object::Reference(id));
            } else {
                // Pictures of the other states go with it, and one that is only drawn.
                for k in [b"I".as_slice(), b"RI", b"IX", b"IF"] {
                    mk.remove(k);
                }
                self.set_part(f.widget, b"AP", Dictionary::new());
            }
            self.set_part(f.widget, b"MK", mk);
            self.widget_appearance15(f.widget, b"Yes")
        })();
        self.commit();
        r
    }

    /// A form XObject that shows a picture at one unit a pixel (icons are forms).
    fn icon_form(&mut self, picture: NewImage<'_>) -> Result<ObjectId, String> {
        let (w, h) = crate::image_size(picture.0).ok_or("the picture cannot be read")?;
        let image = self.image_xobject(picture)?;
        let mut names = Dictionary::new();
        names.set("Im", Object::Reference(image));
        let mut res = Dictionary::new();
        res.set("XObject", names);
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"XObject".to_vec()));
        d.set("Subtype", Object::Name(b"Form".to_vec()));
        d.set("BBox", nums(&[0.0, 0.0, w as f32, h as f32]));
        d.set("Resources", res);
        let s = format!("{w} 0 0 {h} 0 0 cm /Im Do");
        Ok(self.add(Object::Stream(lopdf::Stream::new(d, s.into_bytes()))))
    }

    /// Whether push button `f` has a picture: named, or only in its drawing.
    #[must_use]
    pub fn has_button_picture(&self, f: &FormField) -> bool {
        self.part(f.widget, b"MK").has(b"I")
            || self.drawn_picture31(f.widget, self.border31(f.widget))
    }

    /// Name, tooltip, flags, options and default value.
    fn write_field(&mut self, f: &FormField, p: &FieldProps, was: &FieldProps) {
        let old_flags = self
            .attr(f, b"Ff")
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let flags = flags_of(f.kind, old_flags, p);
        // The field's own value follows the renamed "on" state.
        let renamed = matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio)
            && p.export_value != was.export_value;
        let names_state = |o: Option<Object>| {
            o.and_then(|o| o.as_name().ok().map(<[u8]>::to_vec)) == f.on_state && renamed
        };
        let chosen = f.on_state.is_some() && names_state(self.attr(f, b"V"));
        let on = Object::Name(export_of(p).as_bytes().to_vec());
        let Ok(d) = self.doc.get_dictionary_mut(f.field) else {
            return;
        };
        if p.name != was.name {
            d.set("T", text_obj(p.name.trim()));
        }
        if p.tooltip != was.tooltip {
            put(d, "TU", &p.tooltip);
        }
        if flags != old_flags {
            d.set("Ff", flags);
        }
        if chosen {
            d.set("V", on.clone());
        }
        match f.kind {
            FieldKind::Text | FieldKind::Combo | FieldKind::List => {
                if p.default_value != was.default_value {
                    put(d, "DV", &p.default_value);
                }
            }
            FieldKind::CheckBox | FieldKind::Radio => {
                if p.default_on && (renamed || !was.default_on) {
                    d.set("DV", on);
                } else if !p.default_on && was.default_on {
                    d.set("DV", Object::Name(b"Off".to_vec()));
                }
            }
            _ => {}
        }
        if f.kind == FieldKind::Text && p.max_len != was.max_len {
            if p.max_len > 0 {
                d.set("MaxLen", i64::from(p.max_len));
            } else {
                d.remove(b"MaxLen");
            }
        }
        if matches!(f.kind, FieldKind::Combo | FieldKind::List)
            && (p.options != was.options || p.exports != was.exports || (p.sort && !was.sort))
        {
            d.set("Opt", options_of(p));
            // Indices of the chosen options and the first one shown (§12.7.5.4 Table 234).
            d.remove(b"I");
            d.remove(b"TI");
        }
    }

    /// Font, size, colour and alignment, where the widget takes them from.
    fn write_text_style(&mut self, f: &FormField, p: &FieldProps, was: &FieldProps) {
        if f.kind == FieldKind::Signature {
            return;
        }
        let own = |doc: &PdfDocument, key: &[u8]| {
            f.widget != f.field
                && (matches!(
                    f.kind,
                    FieldKind::CheckBox | FieldKind::Radio | FieldKind::Button
                ) || doc.doc.get_dictionary(f.widget).is_ok_and(|d| d.has(key)))
        };
        let font = p.font != was.font || (p.font_size - was.font_size).abs() > 1e-4;
        let color = p.text_color != was.text_color;
        let old = self.attr(f, b"DA").map(|o| obj_text(&o));
        if font || color || old.is_none() {
            let res = FIELD_FONTS
                .iter()
                .find(|(n, _)| *n == p.font)
                .map_or(p.font.as_str(), |(_, r)| *r)
                .to_owned();
            let old = old
                .or_else(|| {
                    acro_form(&self.doc)
                        .and_then(|a| get(&self.doc, a, b"DA"))
                        .map(obj_text)
                })
                .unwrap_or_default();
            let bare = !old.split_whitespace().any(|t| t == "Tf");
            let da = merged_da(
                &old,
                (font || bare).then_some((res.as_str(), p.font_size)),
                color.then_some(p.text_color),
            );
            if p.font != was.font || bare {
                self.give_form_font(&res);
            }
            let id = if own(self, b"DA") { f.widget } else { f.field };
            if let Ok(d) = self.doc.get_dictionary_mut(id) {
                d.set("DA", text_obj(&da));
            }
        }
        if p.align != was.align {
            let id = if own(self, b"Q") { f.widget } else { f.field };
            if let Ok(d) = self.doc.get_dictionary_mut(id) {
                d.set("Q", i64::from(p.align.min(2)));
            }
        }
    }

    /// Format, validation and calculation (`/AA /F /K /V /C`, §12.6.3 Table 196).
    fn write_scripts(&mut self, f: &FormField, p: &FieldProps, was: &FieldProps) {
        let mut new: Vec<(&[u8], String)> = Vec::new();
        if p.format != was.format {
            let (show, key) = format_scripts(&p.format);
            new.push((b"F", show));
            new.push((b"K", key));
        }
        if p.validate != was.validate {
            new.push((b"V", validate_script(&p.validate)));
        }
        if p.calculate != was.calculate {
            new.push((b"C", calculate_script(&p.calculate)));
        }
        if new.is_empty() {
            return;
        }
        let mut aa = self.part(f.field, b"AA");
        for (k, js) in &new {
            if js.is_empty() {
                aa.remove(k);
            } else {
                aa.set(k.to_vec(), js_action(js));
            }
        }
        self.set_part(f.field, b"AA", aa);
        if f.widget != f.field {
            // A script kept in the widget no longer counts.
            let mut aa = self.part(f.widget, b"AA");
            let before = aa.len();
            for (k, _) in &new {
                aa.remove(k);
            }
            if aa.len() != before {
                self.set_part(f.widget, b"AA", aa);
            }
        }
    }

    fn set_part(&mut self, id: ObjectId, key: &[u8], part: Dictionary) {
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            if part.is_empty() {
                d.remove(key);
            } else {
                d.set(key.to_vec(), part);
            }
        }
    }

    /// Visibility, box, colours, border, captions and highlight of the widget.
    fn write_widget(&mut self, f: &FormField, p: &FieldProps, was: &FieldProps) {
        let mk0 = self.part(f.widget, b"MK");
        let mut mk = mk0.clone();
        if p.rotation != was.rotation {
            mk.set("R", i64::from(p.rotation % 360));
        }
        let shown = |p: &FieldProps| p.border_color.filter(|_| p.thickness > 0);
        if shown(p) != shown(was) {
            match shown(p) {
                Some(c) => mk.set("BC", nums(&c)),
                None => {
                    mk.remove(b"BC");
                }
            }
        }
        if p.fill_color != was.fill_color {
            match p.fill_color {
                Some(c) => mk.set("BG", nums(&c)),
                None => {
                    mk.remove(b"BG");
                }
            }
        }
        match f.kind {
            FieldKind::Button => {
                if p.caption != was.caption {
                    put(&mut mk, "CA", &p.caption);
                }
                if p.caption_down != was.caption_down {
                    put(&mut mk, "AC", &p.caption_down);
                }
                if p.caption_over != was.caption_over {
                    put(&mut mk, "RC", &p.caption_over);
                }
                if p.layout != was.layout {
                    mk.set("TP", i64::from(p.layout.min(6)));
                }
            }
            FieldKind::CheckBox | FieldKind::Radio if p.mark != was.mark => {
                let c = MARKS.get(usize::from(p.mark)).copied().unwrap_or('4');
                mk.set("CA", text_obj(&c.to_string()));
            }
            _ => {}
        }
        if mk != mk0 {
            self.set_part(f.widget, b"MK", mk);
        }
        // Border (§12.5.4 Table 168): only the changed part of it.
        if p.line_style != was.line_style || p.thickness != was.thickness {
            let mut bs = self.part(f.widget, b"BS");
            bs.set(
                "S",
                Object::Name(vec![b"SDBIU"[usize::from(p.line_style.min(4))]]),
            );
            if p.thickness != was.thickness || !bs.has(b"W") {
                bs.set("W", i64::from(p.thickness.min(3)));
            }
            if p.line_style != 1 {
                bs.remove(b"D");
            } else if !bs.has(b"D") {
                bs.set("D", vec![Object::Integer(3)]);
            }
            self.set_part(f.widget, b"BS", bs);
        }
        let Ok(d) = self.doc.get_dictionary_mut(f.widget) else {
            return;
        };
        if p.visibility != was.visibility || p.locked != was.locked {
            let old = d.get(b"F").and_then(Object::as_i64).unwrap_or(4);
            let mut flags = old & !(2 | 4 | 32 | 128);
            flags |= match p.visibility {
                1 => 2,
                2 => 0,
                3 => 32 | 4,
                _ => 4,
            };
            if p.locked {
                flags |= 128;
            }
            d.set("F", flags);
        }
        if p.rect != was.rect {
            d.set("Rect", nums(&p.rect));
        }
        if p.highlight != was.highlight {
            let h = HIGHLIGHTS.get(usize::from(p.highlight)).copied();
            d.set("H", Object::Name(h.unwrap_or(b"I").to_vec()));
        }
    }

    /// The actions of the widget: those the file had keep their own dictionaries.
    fn write_actions(&mut self, f: &FormField, p: &FieldProps) {
        let pages = self.pages.iter().map(|p| p.id).collect::<Vec<_>>();
        let mut old = self.raw_actions(f);
        let own = self.doc.get_dictionary(f.widget).is_ok_and(|d| d.has(b"A"));
        let mut aa = self.part(f.widget, b"AA");
        for t in TRIGGERS {
            let mut list: Vec<Dictionary> = p
                .actions
                .iter()
                .filter(|a| a.trigger == t)
                .map(|a| match old.iter().position(|(o, _)| o.kind == a.kind) {
                    Some(i) => old.swap_remove(i).1,
                    None => action_dict(&a.kind, &pages),
                })
                .collect();
            let first = if list.is_empty() {
                None
            } else {
                let mut first = list.remove(0);
                // The rest run after it, in order (§12.6.2 Table 193).
                if !list.is_empty() {
                    let rest: Vec<Object> = list.into_iter().map(Object::Dictionary).collect();
                    first.set("Next", rest);
                }
                Some(first)
            };
            aa.remove(t.as_bytes());
            match first {
                // A click's action stays where it was: `/A` wins over `/AA /U`.
                Some(a) if t == "U" && own => self.set_part(f.widget, b"A", a),
                None if t == "U" => self.set_part(f.widget, b"A", Dictionary::new()),
                Some(a) => aa.set(t, a),
                None => {}
            }
        }
        self.set_part(f.widget, b"AA", aa);
    }

    /// Whether the widget's drawing no longer shows what `p` says. A signature's drawing
    /// stays; a push button's may hold a picture the dictionaries do not name, which a new size
    /// alone scales (§12.5.5). `border`: width of the border in the drawing.
    fn needs_new_look(&self, f: &FormField, p: &FieldProps, was: &FieldProps, border: f32) -> bool {
        let widget = self.doc.get_dictionary(f.widget).ok();
        if self.part(f.widget, b"AP").is_empty() {
            return true;
        }
        if f.kind == FieldKind::Signature && self.attr(f, b"V").is_some() {
            return false;
        }
        let keeps = widget.is_some_and(|d| drawn_only(&self.doc, d))
            || (f.kind == FieldKind::Button && self.drawn_picture31(f.widget, border));
        let size = |r: [f32; 4]| [r[2] - r[0], r[3] - r[1]];
        let ([a, b], [c, d]) = (size(p.rect), size(was.rect));
        if !keeps && ((a - c).abs() > 0.01 || (b - d).abs() > 0.01) {
            return true;
        }
        let mut same_look = FieldProps {
            rotation: p.rotation,
            line_style: p.line_style,
            thickness: p.thickness,
            border_color: p.border_color,
            fill_color: p.fill_color,
            font_size: p.font_size,
            text_color: p.text_color,
            font: p.font.clone(),
            align: p.align,
            max_len: p.max_len,
            password: p.password,
            comb: p.comb,
            multiline: p.multiline,
            options: p.options.clone(),
            sort: p.sort,
            export_value: p.export_value.clone(),
            mark: p.mark,
            layout: p.layout,
            ..was.clone()
        };
        if f.kind == FieldKind::Button {
            same_look.caption.clone_from(&p.caption);
        }
        same_look != *was
    }
}

/// The name of the "on" state.
fn export_of(p: &FieldProps) -> &str {
    let on = p.export_value.trim();
    if on.is_empty() {
        "Yes"
    } else {
        on
    }
}

/// `/Opt`: a text, or a pair when the option stands for another value.
fn options_of(p: &FieldProps) -> Vec<Object> {
    let mut list: Vec<(&str, &str)> = p
        .options
        .iter()
        .enumerate()
        .map(|(i, o)| {
            let export = p.exports.get(i).map_or(o.as_str(), String::as_str);
            (o.as_str(), if export.is_empty() { o } else { export })
        })
        .collect();
    if p.sort {
        list.sort_unstable();
    }
    list.into_iter()
        .map(|(shown, export)| {
            if shown == export {
                text_obj(shown)
            } else {
                Object::Array(vec![text_obj(export), text_obj(shown)])
            }
        })
        .collect()
}

/// Field flags (§12.7.4.1 Table 221 and the tables of each kind): bits the dialog does not
/// show stay.
fn flags_of(kind: FieldKind, old: i64, p: &FieldProps) -> i64 {
    let mut list = vec![(BIT_READ_ONLY, p.read_only), (BIT_REQUIRED, p.required)];
    match kind {
        FieldKind::Text => list.extend([
            (BIT_MULTILINE, p.multiline),
            (BIT_PASSWORD, p.password),
            (BIT_FILE_SELECT, p.file_select),
            (BIT_NO_SPELL, !p.spell_check),
            (BIT_NO_SCROLL, !p.scroll),
            (BIT_COMB, p.comb && p.max_len > 0),
            (BIT_RICH, p.rich),
        ]),
        FieldKind::Combo => list.extend([
            (BIT_EDIT, p.editable),
            (BIT_SORT, p.sort),
            (BIT_NO_SPELL, !p.spell_check),
            (BIT_COMMIT, p.commit_now),
        ]),
        FieldKind::List => list.extend([
            (BIT_SORT, p.sort),
            (BIT_MULTI_SELECT, p.multi_select),
            (BIT_COMMIT, p.commit_now),
        ]),
        FieldKind::Radio => list.push((BIT_UNISON, p.unison)),
        _ => {}
    }
    list.into_iter()
        .fold(old, |f, (bit, on)| if on { f | bit } else { f & !bit })
}

fn validate_script(v: &FieldValidate) -> String {
    match v {
        FieldValidate::None => String::new(),
        FieldValidate::Range(a, b) => format!(
            "AFRange_Validate({}, {}, {}, {});",
            a.is_some(),
            a.unwrap_or(0.0),
            b.is_some(),
            b.unwrap_or(0.0)
        ),
        FieldValidate::Script(s) => s.clone(),
    }
}

fn calculate_script(c: &FieldCalc) -> String {
    match c {
        FieldCalc::None => String::new(),
        FieldCalc::Simple(op, names) => format!(
            "AFSimple_Calculate(\"{op}\", new Array ({}));",
            names
                .iter()
                .map(|n| format!("\"{}\"", js_str(n)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        FieldCalc::Notation(e) => notation_script(e),
        FieldCalc::Script(s) => s.clone(),
    }
}
