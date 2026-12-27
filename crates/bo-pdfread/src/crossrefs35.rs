//! Cross references: marks with one label on several places of the document, each leading to
//! the next one and the last back to the first. Each mark is a push button (ISO 32000-1
//! §12.7.4.2.2) whose go-to action (§12.6.4.2) shows the next mark; the marks of a label are the
//! kids of one field (§12.7.3.1). A field is recognised by that ring alone, so marks that other
//! applications placed this way are found too.
use crate::annot::text_obj;
use crate::field_props::FieldProps;
use crate::{
    action_target, resolve, FieldKind, FormField, LinkTarget, NewField, NewFieldKind, PdfDocument,
};
use lopdf::{Dictionary, Object, ObjectId};

/// Size of a new mark in points.
pub const REF_MARK: [f32; 2] = [32.0, 14.0];
/// How far (points) an action may lead from the top of the mark it means.
const NEAR: f32 = 2.0;

/// The marks of one label, in the order they lead to each other.
#[derive(Debug, Clone, PartialEq)]
pub struct RefGroup {
    /// The label: the name of the field.
    pub label: String,
    /// The marks.
    pub marks: Vec<FormField>,
    pub(crate) parent: ObjectId,
}

impl PdfDocument {
    /// The field above the widget of push button `f`, when the widget is a mark with a go-to
    /// action.
    fn ref_parent(&self, f: &FormField) -> Option<ObjectId> {
        if f.kind != FieldKind::Button {
            return None;
        }
        let d = self.doc.get_dictionary(f.widget).ok()?;
        self.mark_target(f)?;
        d.get(b"Parent").ok()?.as_reference().ok()
    }

    /// Page and top (page points) the click action of `f` leads to.
    fn mark_target(&self, f: &FormField) -> Option<(usize, f32)> {
        let d = self.doc.get_dictionary(f.widget).ok()?;
        let a = resolve(&self.doc, d.get(b"A").ok()?).as_dict().ok()?;
        match action_target(&self.doc, a, &crate::places39::Places::new(&self.pages))? {
            LinkTarget::Page { index, top } => Some((index, top?)),
            LinkTarget::Uri(_) => None,
        }
    }

    /// The cross references of the document, in the order of its fields.
    #[must_use]
    pub fn ref_groups(&self) -> Vec<RefGroup> {
        let mut out: Vec<RefGroup> = Vec::new();
        for f in self.form_fields() {
            let Some(parent) = self.ref_parent(&f) else {
                continue;
            };
            match out.iter_mut().find(|g| g.parent == parent) {
                Some(g) => g.marks.push(f),
                None => out.push(RefGroup {
                    label: self.ref_label(parent),
                    marks: vec![f],
                    parent,
                }),
            }
        }
        out.retain(|g| self.is_ring(&g.marks));
        out
    }

    fn ref_label(&self, parent: ObjectId) -> String {
        self.doc
            .get_dictionary(parent)
            .ok()
            .and_then(|d| resolve(&self.doc, d.get(b"T").ok()?).as_str().ok())
            .map(crate::text_string)
            .unwrap_or_default()
    }

    /// Whether each of `marks` leads to the next one.
    fn is_ring(&self, marks: &[FormField]) -> bool {
        marks.iter().enumerate().all(|(k, f)| {
            let next = &marks[(k + 1) % marks.len()];
            self.mark_target(f)
                .is_some_and(|(page, top)| page == next.page && (top - next.rect[1]).abs() < NEAR)
        })
    }

    /// The label a new cross reference gets when none is typed: `R-01`, `R-02`…
    #[must_use]
    pub fn free_ref_label(&self) -> String {
        let names = self.top_names();
        (1..=names.len() + 1)
            .map(|k| format!("R-{k:02}"))
            .find(|n| !names.contains(n))
            .unwrap_or_default()
    }

    /// First parts of the field names: those no new field may take.
    fn top_names(&self) -> Vec<String> {
        self.form_fields()
            .iter()
            .map(|f| f.name.split('.').next().unwrap_or_default().to_owned())
            .collect()
    }

    /// `label` as the name of a field (no full stop, §12.7.3.2) nothing else has.
    fn ref_name(&self, label: &str, but: Option<&str>) -> String {
        let label = label.trim().replace('.', "_");
        if label.is_empty() {
            return self.free_ref_label();
        }
        let names = self.top_names();
        let taken = |n: &String| Some(n.as_str()) != but && names.contains(n);
        std::iter::once(label.clone())
            .chain((2..=names.len() + 2).map(|k| format!("{label}-{k}")))
            .find(|n| !taken(n))
            .unwrap_or(label)
    }

    /// Place the marks of a new cross reference with their top left corners at `at` (page and
    /// page points), with the colours, border and font of `look`; one undo step. The label it got.
    ///
    /// # Errors
    /// When there is no place, or a page is missing.
    pub fn add_ref_group(
        &mut self,
        label: &str,
        at: &[(usize, [f32; 2])],
        look: &FieldProps,
    ) -> Result<String, String> {
        if at.is_empty() {
            return Err("no place for the cross reference".into());
        }
        if at.iter().any(|a| a.0 >= self.pages.len()) {
            return Err("no such page".into());
        }
        let label = self.ref_name(label, None);
        let was = self.group_on12("cross reference");
        let r = self.place_marks(&label, at, look);
        self.group_off12(was);
        r.map(|()| label)
    }

    fn place_marks(
        &mut self,
        label: &str,
        at: &[(usize, [f32; 2])],
        look: &FieldProps,
    ) -> Result<(), String> {
        let mut ids = Vec::new();
        for (page, [x, y]) in at {
            let name = self.free_field_name("mark");
            self.add_field(&NewField {
                kind: NewFieldKind::Button,
                page: *page,
                rect: [*x, *y, x + REF_MARK[0], y + REF_MARK[1]],
                name: name.clone(),
                tooltip: String::new(),
                options: vec![label.to_owned()],
                required: false,
                read_only: false,
            })?;
            let f = self
                .form_fields()
                .into_iter()
                .find(|f| f.name == name)
                .ok_or("the mark was not placed")?;
            let p = FieldProps {
                fill_color: look.fill_color,
                border_color: look.border_color,
                thickness: look.thickness,
                line_style: look.line_style,
                text_color: look.text_color,
                font_size: look.font_size,
                font: look.font.clone(),
                ..self.field_props(&f)
            };
            self.set_field_props(&f, &p)?;
            ids.push(f.widget);
        }
        let mut parent = Dictionary::new();
        parent.set("T", text_obj(label));
        let kids: Vec<Object> = ids.iter().map(|id| Object::Reference(*id)).collect();
        parent.set("Kids", kids);
        let parent = self.add(Object::Dictionary(parent));
        self.swap_top_fields(&ids, Some(parent))?;
        for (k, id) in ids.iter().enumerate() {
            self.touch(*id);
            let d = self
                .doc
                .get_dictionary_mut(*id)
                .map_err(|e| e.to_string())?;
            d.set("T", text_obj(&(k + 1).to_string()));
            d.set("Parent", Object::Reference(parent));
        }
        self.join_ring(&ids)
    }

    /// `parent` (or nothing) takes the place of the fields `ids` in the AcroForm's `/Fields`.
    fn swap_top_fields(
        &mut self,
        ids: &[ObjectId],
        parent: Option<ObjectId>,
    ) -> Result<(), String> {
        let root = self
            .doc
            .trailer
            .get(b"Root")
            .and_then(Object::as_reference)
            .map_err(|e| e.to_string())?;
        let form = self
            .doc
            .get_dictionary(root)
            .ok()
            .and_then(|c| c.get(b"AcroForm").ok().cloned());
        let holder = match form {
            Some(Object::Reference(id)) => id,
            _ => root,
        };
        let list = {
            let d = self.doc.get_dictionary(holder).map_err(|e| e.to_string())?;
            let form = if holder == root {
                d.get(b"AcroForm").and_then(Object::as_dict)
            } else {
                Ok(d)
            };
            form.and_then(|f| f.get(b"Fields"))
                .ok()
                .cloned()
                .ok_or("no form")?
        };
        let mut fields = resolve(&self.doc, &list)
            .as_array()
            .map_err(|e| e.to_string())?
            .clone();
        fields.retain(|o| !o.as_reference().is_ok_and(|id| ids.contains(&id)));
        fields.extend(parent.map(Object::Reference));
        if let Object::Reference(id) = list {
            self.touch(id);
            if let Ok(o) = self.doc.get_object_mut(id) {
                *o = Object::Array(fields);
            }
            return Ok(());
        }
        self.touch(holder);
        let d = self
            .doc
            .get_dictionary_mut(holder)
            .map_err(|e| e.to_string())?;
        if holder == root {
            if let Ok(Object::Dictionary(f)) = d.get_mut(b"AcroForm") {
                f.set("Fields", fields);
            }
        } else {
            d.set("Fields", fields);
        }
        Ok(())
    }

    /// Make each widget of `ids` lead to the next one.
    fn join_ring(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let fields = self.form_fields();
        let marks: Vec<&FormField> = ids
            .iter()
            .filter_map(|id| fields.iter().find(|f| f.widget == *id))
            .collect();
        for (k, f) in marks.iter().enumerate() {
            let next = marks[(k + 1) % marks.len()];
            let mut a = Dictionary::new();
            a.set("Type", Object::Name(b"Action".to_vec()));
            a.set("S", Object::Name(b"GoTo".to_vec()));
            a.set("D", self.dest_array(next.page, Some(next.rect[1]))?);
            self.touch(f.widget);
            self.doc
                .get_dictionary_mut(f.widget)
                .map_err(|e| e.to_string())?
                .set("A", a);
        }
        Ok(())
    }

    /// The cross references with one of `fields` in them, to join again with
    /// [`Self::rejoin_refs`] after the marks moved or went.
    pub(crate) fn refs_of(&self, fields: &[&FormField]) -> Vec<RefGroup> {
        let parents: Vec<ObjectId> = fields.iter().filter_map(|f| self.ref_parent(f)).collect();
        if parents.is_empty() {
            return Vec::new();
        }
        let mut list = self.ref_groups();
        list.retain(|g| parents.contains(&g.parent));
        list
    }

    /// Join the marks that are left of `groups`; without any, the field goes too.
    pub(crate) fn rejoin_refs(&mut self, groups: &[RefGroup]) -> Result<(), String> {
        for g in groups {
            let ids: Vec<ObjectId> = g.marks.iter().map(|m| m.widget).collect();
            if ids.is_empty() {
                self.swap_top_fields(&[g.parent], None)?;
            }
            self.join_ring(&ids)?;
        }
        Ok(())
    }

    /// Give cross reference `g` another label, on every mark; one undo step. The label it got.
    ///
    /// # Errors
    /// When the document cannot be changed.
    pub fn rename_ref_group(&mut self, g: &RefGroup, label: &str) -> Result<String, String> {
        let label = self.ref_name(label, Some(&g.label));
        let was = self.group_on12("cross reference");
        let r = (|| {
            for f in &g.marks {
                let p = FieldProps {
                    caption: label.clone(),
                    ..self.field_props(f)
                };
                self.set_field_props(f, &p)?;
            }
            self.touch(g.parent);
            self.doc
                .get_dictionary_mut(g.parent)
                .map_err(|e| e.to_string())?
                .set("T", text_obj(&label));
            Ok(())
        })();
        self.group_off12(was);
        r.map(|()| label)
    }
}

#[cfg(test)]
#[path = "crossrefs35_tests.rs"]
mod tests;
