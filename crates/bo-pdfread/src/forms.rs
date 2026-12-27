//! Interactive forms for BlueEditor's Fill & Sign and Form tab (ISO 32000-1 §12.7): the
//! AcroForm field tree with each widget's page and box, filling text fields, check boxes,
//! radio buttons and choice fields (value and a new appearance stream, text in the embedded
//! Unicode font so Vietnamese shows), resetting and flattening (appearances drawn into the
//! page content, widgets and the AcroForm removed).
use crate::interp::{mul, IDENTITY, M};
use crate::{page_matrix, resolve, text_string, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, StringFormat};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// The form fields of a document, and the pages they were placed on.
pub(crate) struct FieldList {
    pages: Vec<(ObjectId, [f32; 4], u16)>,
    fields: Arc<Vec<FormField>>,
}

/// Kind of a form field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Text field.
    Text,
    /// Check box.
    CheckBox,
    /// One button of a radio group.
    Radio,
    /// Drop-down list.
    Combo,
    /// List box.
    List,
    /// Push button.
    Button,
    /// Signature field.
    Signature,
}

/// One widget of a form field.
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    /// Fully qualified name (`a.b.c`).
    pub name: String,
    /// Kind.
    pub kind: FieldKind,
    /// Page index of the widget.
    pub page: usize,
    /// Widget box in page points (left, top, right, bottom).
    pub rect: [f32; 4],
    /// Text value (text and choice fields), or the selected state (buttons).
    pub value: String,
    /// Choices (combo and list boxes).
    pub options: Vec<String>,
    /// Check box / radio button: this widget is on.
    pub checked: bool,
    /// Read-only field.
    pub read_only: bool,
    /// Multi-line text field.
    pub multiline: bool,
    pub(crate) field: ObjectId,
    pub(crate) widget: ObjectId,
    /// Name of the widget's "on" appearance state.
    pub(crate) on_state: Option<Vec<u8>>,
}

impl FormField {
    /// The widget's object number and generation, for [`crate::RenderExtra::plain_widget`].
    #[must_use]
    pub fn widget_number(&self) -> (u32, u16) {
        self.widget
    }
}

fn get<'a>(doc: &'a crate::store::Document, d: &'a Dictionary, k: &[u8]) -> Option<&'a Object> {
    d.get(k).ok().map(|o| resolve(doc, o))
}

/// An attribute of a field, inherited from its parents (§12.7.3.1).
fn field_attr(doc: &crate::store::Document, id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut cur = id;
    for _ in 0..32 {
        let d = doc.get_dictionary(cur).ok()?;
        // A null value is the same as the key being absent (§7.3.9): PyMuPDF writes
        // `/FT null /T null` on radio buttons whose field is the parent.
        if let Some(v) = get(doc, d, key).filter(|v| !matches!(v, Object::Null)) {
            return Some(v.clone());
        }
        cur = d.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn on_state(doc: &crate::store::Document, w: &Dictionary) -> Option<Vec<u8>> {
    let ap = get(doc, w, b"AP")?.as_dict().ok()?;
    let n = get(doc, ap, b"N")?.as_dict().ok()?;
    n.iter()
        .map(|(k, _)| k.clone())
        .find(|k| k.as_slice() != b"Off")
}

fn text_obj(s: &str) -> Object {
    if s.is_ascii() {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut b = vec![0xfe, 0xff];
        b.extend(s.encode_utf16().flat_map(u16::to_be_bytes));
        Object::String(b, StringFormat::Hexadecimal)
    }
}

fn obj_text(o: &Object) -> String {
    match o {
        Object::String(s, _) => text_string(s),
        Object::Name(n) => String::from_utf8_lossy(n).into_owned(),
        _ => String::new(),
    }
}

fn rect_of(doc: &crate::store::Document, d: &Dictionary) -> Option<[f32; 4]> {
    let a = get(doc, d, b"Rect")?.as_array().ok()?;
    let v: Vec<f32> = a
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    let [x0, y0, x1, y1] = <[f32; 4]>::try_from(v.as_slice()).ok()?;
    Some([x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)])
}

impl PdfDocument {
    /// Whether the document has form fields (cheaper than reading them).
    pub fn has_fields(&self) -> bool {
        let doc = &self.doc;
        doc.catalog()
            .ok()
            .and_then(|c| get(doc, c, b"AcroForm"))
            .and_then(|a| a.as_dict().ok())
            .and_then(|a| get(doc, a, b"Fields"))
            .and_then(|f| f.as_array().ok())
            .is_some_and(|f| !f.is_empty())
    }

    /// Signature fields nobody has signed yet (no `/V`, ISO 32000-1 §12.7.4.5).
    pub fn unsigned_fields(&self) -> Vec<FormField> {
        self.form_fields()
            .into_iter()
            .filter(|f| {
                f.kind == FieldKind::Signature && field_attr(&self.doc, f.field, b"V").is_none()
            })
            .collect()
    }

    /// A signature field has its signature.
    pub(crate) fn signed_fields(&self) -> bool {
        self.field_list().iter().any(|f| {
            f.kind == FieldKind::Signature && field_attr(&self.doc, f.field, b"V").is_some()
        })
    }

    /// Widgets of every form field, in field tree order.
    pub fn form_fields(&self) -> Vec<FormField> {
        self.field_list().as_ref().clone()
    }

    /// [`Self::form_fields`] kept until the document or its pages change: a window asks for it
    /// several times for each key typed, and a form may have thousands of fields.
    pub(crate) fn field_list(&self) -> Arc<Vec<FormField>> {
        let mut kept = self
            .doc
            .fields
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let page = |p: &crate::PageInfo| (p.id, p.crop, p.rotate);
        if let Some(l) = kept.as_ref() {
            if l.pages.iter().copied().eq(self.pages.iter().map(page)) {
                return l.fields.clone();
            }
        }
        let fields = Arc::new(self.read_fields());
        *kept = Some(Arc::new(FieldList {
            pages: self.pages.iter().map(page).collect(),
            fields: fields.clone(),
        }));
        fields
    }

    fn read_fields(&self) -> Vec<FormField> {
        let doc = &self.doc;
        let Some(fields) = doc
            .catalog()
            .ok()
            .and_then(|c| get(doc, c, b"AcroForm"))
            .and_then(|a| a.as_dict().ok())
            .and_then(|a| get(doc, a, b"Fields"))
            .and_then(|f| f.as_array().ok())
        else {
            return Vec::new();
        };
        // Widget → page index.
        let mut page_of: HashMap<ObjectId, usize> = HashMap::new();
        for (i, p) in self.pages.iter().enumerate() {
            if let Some(a) = doc
                .get_dictionary(p.id)
                .ok()
                .and_then(|d| get(doc, d, b"Annots"))
                .and_then(|a| a.as_array().ok())
            {
                for o in a {
                    if let Ok(r) = o.as_reference() {
                        page_of.insert(r, i);
                    }
                }
            }
        }
        let mut out = Vec::new();
        let mut stack: Vec<(ObjectId, String, u32)> = fields
            .iter()
            .rev()
            .filter_map(|o| o.as_reference().ok())
            .map(|r| (r, String::new(), 0))
            .collect();
        let mut seen = std::collections::HashSet::new();
        while let Some((id, parent, depth)) = stack.pop() {
            if depth > 32 || !seen.insert(id) || out.len() > 10_000 {
                continue;
            }
            let Ok(d) = doc.get_dictionary(id) else {
                continue;
            };
            let part = get(doc, d, b"T").map(obj_text).unwrap_or_default();
            let name = match (parent.is_empty(), part.is_empty()) {
                (true, _) => part,
                (false, true) => parent.clone(),
                (false, false) => format!("{parent}.{part}"),
            };
            let kids: Vec<ObjectId> = get(doc, d, b"Kids")
                .and_then(|k| k.as_array().ok())
                .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
                .unwrap_or_default();
            // Kids that are fields (have /T) are walked; widget kids belong to this field.
            let widget_kids: Vec<ObjectId> = kids
                .iter()
                .copied()
                .filter(|k| {
                    doc.get_dictionary(*k).is_ok_and(|kd| {
                        // `/T null` is no name (§7.3.9).
                        let named = kd.get(b"T").is_ok_and(|t| !matches!(t, Object::Null));
                        !named && (kd.has(b"Rect") || kd.has(b"Subtype"))
                    })
                })
                .collect();
            let own: HashSet<ObjectId> = widget_kids.iter().copied().collect();
            for k in kids.iter().rev() {
                if !own.contains(k) {
                    stack.push((*k, name.clone(), depth + 1));
                }
            }
            let widgets: Vec<ObjectId> = if d.has(b"Rect") {
                vec![id]
            } else {
                widget_kids
            };
            if widgets.is_empty() {
                continue;
            }
            let ft = field_attr(doc, id, b"FT");
            let flags = field_attr(doc, id, b"Ff")
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0);
            let kind = match ft.as_ref().and_then(|o| o.as_name().ok()) {
                Some(b"Tx") => FieldKind::Text,
                Some(b"Btn") if flags & (1 << 16) != 0 => FieldKind::Button,
                Some(b"Btn") if flags & (1 << 15) != 0 => FieldKind::Radio,
                Some(b"Btn") => FieldKind::CheckBox,
                Some(b"Ch") if flags & (1 << 17) != 0 => FieldKind::Combo,
                Some(b"Ch") => FieldKind::List,
                Some(b"Sig") => FieldKind::Signature,
                _ => continue,
            };
            let v = field_attr(doc, id, b"V");
            let value = v.as_ref().map(obj_text).unwrap_or_default();
            let options: Vec<String> = field_attr(doc, id, b"Opt")
                .and_then(|o| o.as_array().ok().cloned())
                .map(|a| {
                    a.iter()
                        .map(|o| match resolve(doc, o) {
                            Object::Array(pair) => pair
                                .get(1)
                                .or_else(|| pair.first())
                                .map(|x| obj_text(resolve(doc, x)))
                                .unwrap_or_default(),
                            x => obj_text(x),
                        })
                        .collect()
                })
                .unwrap_or_default();
            for w in widgets {
                let Ok(wd) = doc.get_dictionary(w) else {
                    continue;
                };
                let Some(r) = rect_of(doc, wd) else { continue };
                let page = page_of.get(&w).copied().or_else(|| {
                    let p = wd.get(b"P").ok()?.as_reference().ok()?;
                    self.pages.iter().position(|i| i.id == p)
                });
                let Some(page) = page else { continue };
                let info = &self.pages[page];
                let rect = crate::device_rect(page_matrix(info.crop, info.rotate), r);
                let on = on_state(doc, wd);
                let checked = matches!(kind, FieldKind::CheckBox | FieldKind::Radio)
                    && match on.as_deref() {
                        Some(s) => get(doc, wd, b"AS").and_then(|a| a.as_name().ok()) == Some(s),
                        None => crate::widget_look15::marked(doc, wd, kind, v.as_ref()),
                    };
                out.push(FormField {
                    name: name.clone(),
                    kind,
                    page,
                    rect,
                    value: value.clone(),
                    options: options.clone(),
                    checked,
                    read_only: flags & 1 != 0,
                    multiline: kind == FieldKind::Text && flags & (1 << 12) != 0,
                    field: id,
                    widget: w,
                    on_state: on,
                });
            }
        }
        out
    }

    /// Set a text or choice field's value (every widget of the field gets a new appearance).
    pub fn set_field_text(&mut self, f: &FormField, value: &str) -> Result<(), String> {
        if f.read_only {
            return Err("the field is read-only".into());
        }
        self.begin("fill field");
        let r = (|| {
            self.touch(f.field);
            if let Ok(d) = self.doc.get_dictionary_mut(f.field) {
                d.set("V", text_obj(value));
                // The chosen rows' indices follow the value (§12.7.5.4 Table 234).
                d.remove(b"I");
            }
            let widgets: Vec<FormField> = self
                .form_fields()
                .into_iter()
                .filter(|x| x.field == f.field)
                .collect();
            for w in widgets {
                self.widget_appearance15(w.widget, b"")?;
            }
            Ok(())
        })();
        self.commit();
        r
    }

    /// Turn a check box on or off, or choose this radio button (`on` true).
    pub fn set_field_checked(&mut self, f: &FormField, on: bool) -> Result<(), String> {
        if f.read_only {
            return Err("the field is read-only".into());
        }
        self.begin("fill field");
        let of_field = |me: &Self| -> Vec<FormField> {
            me.form_fields()
                .into_iter()
                .filter(|x| x.field == f.field)
                .collect()
        };
        let mut widgets = of_field(self);
        // A button without appearance states gets them: a check box `Yes`, radio buttons their
        // place in the group (§12.7.5.2.3, §12.7.5.2.4).
        let mut made = false;
        for (i, w) in widgets.iter().enumerate() {
            if w.on_state.is_none() {
                let name = if w.kind == FieldKind::Radio {
                    i.to_string()
                } else {
                    "Yes".to_owned()
                };
                made |= self.widget_appearance15(w.widget, name.as_bytes()).is_ok();
            }
        }
        if made {
            widgets = of_field(self);
        }
        let state = widgets
            .iter()
            .find(|w| w.widget == f.widget)
            .and_then(|w| w.on_state.clone())
            .unwrap_or_else(|| b"Yes".to_vec());
        let value = if on { state.clone() } else { b"Off".to_vec() };
        self.touch(f.field);
        if let Ok(d) = self.doc.get_dictionary_mut(f.field) {
            d.set("V", Object::Name(value.clone()));
        }
        for w in widgets {
            let this = w.widget == f.widget || f.kind == FieldKind::CheckBox;
            let s = match (&w.on_state, this && on) {
                (Some(s), true) if f.kind == FieldKind::Radio => s.clone(),
                (Some(_), true) => value.clone(),
                _ => b"Off".to_vec(),
            };
            self.touch(w.widget);
            if let Ok(d) = self.doc.get_dictionary_mut(w.widget) {
                d.set("AS", Object::Name(s));
            }
        }
        self.commit();
        Ok(())
    }

    /// Clear every field (text empty, buttons off, choices unset).
    pub fn reset_form(&mut self) -> Result<(), String> {
        let fields = self.form_fields();
        self.begin("reset form");
        let r = (|| {
            for f in &fields {
                match f.kind {
                    FieldKind::Text | FieldKind::Combo | FieldKind::List => {
                        if field_attr(&self.doc, f.field, b"V").is_some() {
                            self.touch(f.field);
                            if let Ok(d) = self.doc.get_dictionary_mut(f.field) {
                                d.remove(b"V");
                                d.remove(b"I");
                            }
                        }
                        self.widget_appearance15(f.widget, b"")?;
                    }
                    FieldKind::CheckBox | FieldKind::Radio => {
                        self.touch(f.field);
                        if let Ok(d) = self.doc.get_dictionary_mut(f.field) {
                            d.set("V", Object::Name(b"Off".to_vec()));
                        }
                        self.touch(f.widget);
                        if let Ok(d) = self.doc.get_dictionary_mut(f.widget) {
                            d.set("AS", Object::Name(b"Off".to_vec()));
                        }
                    }
                    _ => {}
                }
            }
            Ok(())
        })();
        self.commit();
        r
    }

    /// Draw every widget's appearance into its page and remove the form (fields can no longer
    /// be changed). Returns how many widgets were flattened.
    pub fn flatten_form(&mut self) -> Result<usize, String> {
        let fields = self.form_fields();
        if fields.is_empty() {
            return Ok(0);
        }
        self.begin("flatten form");
        let r = (|| {
            for f in &fields {
                if self.lacks_appearance15(f.widget) {
                    let on = f.on_state.clone().unwrap_or_else(|| b"Yes".to_vec());
                    self.widget_appearance15(f.widget, &on)?;
                }
            }
            let mut by_page: HashMap<usize, Vec<FormField>> = HashMap::new();
            for f in fields {
                by_page.entry(f.page).or_default().push(f);
            }
            let mut n = 0;
            let mut pages: Vec<usize> = by_page.keys().copied().collect();
            pages.sort_unstable();
            for page in pages {
                let mut tail = String::new();
                let mut widgets = Vec::new();
                for f in &by_page[&page] {
                    widgets.push(f.widget);
                    let Some((ap, m)) = self.widget_placement(f.widget) else {
                        continue;
                    };
                    let name = self.add_resource(page, b"XObject", "BoFx", ap)?;
                    tail.push_str(&format!(
                        "\nq {} {} {} {} {} {} cm /{} Do Q\n",
                        m[0],
                        m[1],
                        m[2],
                        m[3],
                        m[4],
                        m[5],
                        String::from_utf8_lossy(&name)
                    ));
                    n += 1;
                }
                let (sid, content) = self.page_stream(page)?;
                self.write_page(sid, content, Vec::new(), tail.as_bytes());
                self.remove_annots(page, &widgets)?;
            }
            let root = self
                .doc
                .trailer
                .get(b"Root")
                .and_then(Object::as_reference)
                .map_err(|e| e.to_string())?;
            self.touch(root);
            if let Ok(c) = self.doc.get_dictionary_mut(root) {
                c.remove(b"AcroForm");
            }
            Ok(n)
        })();
        self.commit();
        r
    }

    /// The appearance stream a widget shows and the matrix placing its box on `/Rect`
    /// (Algorithm 8.1), in default user space.
    pub(crate) fn widget_placement(&self, widget: ObjectId) -> Option<(ObjectId, M)> {
        let doc = &self.doc;
        let d = doc.get_dictionary(widget).ok()?;
        if get(doc, d, b"F")
            .and_then(|f| f.as_i64().ok())
            .is_some_and(|f| f & 2 != 0)
        {
            return None;
        }
        let rect = rect_of(doc, d)?;
        let ap = get(doc, d, b"AP")?.as_dict().ok()?;
        let n = ap.get(b"N").ok()?;
        let id = match n {
            Object::Reference(r) if doc.get_object(*r).is_ok_and(|o| o.as_stream().is_ok()) => *r,
            o => {
                let states = resolve(doc, o).as_dict().ok()?;
                let st = get(doc, d, b"AS")?.as_name().ok()?;
                states.get(st).ok()?.as_reference().ok()?
            }
        };
        let s = doc.get_object(id).ok()?.as_stream().ok()?;
        let nums = |k: &[u8]| -> Vec<f32> {
            s.dict
                .get(k)
                .ok()
                .map(|o| resolve(doc, o))
                .and_then(|o| o.as_array().ok())
                .map(|a| {
                    a.iter()
                        .filter_map(|o| resolve(doc, o).as_float().ok())
                        .collect()
                })
                .unwrap_or_default()
        };
        let matrix = <[f32; 6]>::try_from(nums(b"Matrix").as_slice()).unwrap_or(IDENTITY);
        let bbox = <[f32; 4]>::try_from(nums(b"BBox").as_slice()).ok()?;
        let pts = [
            crate::interp::apply(matrix, bbox[0], bbox[1]),
            crate::interp::apply(matrix, bbox[2], bbox[3]),
            crate::interp::apply(matrix, bbox[0], bbox[3]),
            crate::interp::apply(matrix, bbox[2], bbox[1]),
        ];
        let x0 = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
        let x1 = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
        let y0 = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let y1 = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
        if !(x1 - x0 > 1e-3 && y1 - y0 > 1e-3) {
            return None;
        }
        let sx = (rect[2] - rect[0]) / (x1 - x0);
        let sy = (rect[3] - rect[1]) / (y1 - y0);
        // The XObject applies its own /Matrix; the placement maps the transformed box.
        let a = [sx, 0.0, 0.0, sy, rect[0] - x0 * sx, rect[1] - y0 * sy];
        Some((id, mul(IDENTITY, a)))
    }

    /// Remove annotation references `ids` from page `index`'s `/Annots`.
    pub(crate) fn remove_annots(&mut self, index: usize, ids: &[ObjectId]) -> Result<(), String> {
        let page_id = self.pages.get(index).ok_or("no such page")?.id;
        self.edit.gone_parts.extend(ids);
        let annots = self
            .doc
            .get_dictionary(page_id)
            .map_err(|e| e.to_string())?
            .get(b"Annots")
            .ok()
            .cloned();
        let keep = |a: &mut Vec<Object>| {
            a.retain(|o| o.as_reference().map_or(true, |r| !ids.contains(&r)));
        };
        match annots {
            Some(Object::Reference(r)) => {
                self.touch(r);
                if let Ok(Object::Array(a)) = self.doc.get_object_mut(r) {
                    keep(a);
                }
            }
            Some(Object::Array(_)) => {
                self.touch(page_id);
                if let Ok(d) = self.doc.get_dictionary_mut(page_id) {
                    if let Ok(Object::Array(a)) = d.get_mut(b"Annots") {
                        keep(a);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
