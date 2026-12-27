//! Round 36: what the menu of the Layers panel does (ISO 32000-1 §8.11 optional content): back to
//! the document's own visibility, the states for printing and exporting, the layers of a page,
//! and changes: name, first state and lock, merge, flatten, delete with the content.
use crate::annot::text_obj;
use crate::interp::ocg_off;
use crate::store::Document;
use crate::{resolve, HiddenData, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::HashSet;

/// Nesting followed in `/Order`, in forms inside forms and in objects.
const DEPTH: usize = 32;

/// States kept in the document for the layers (§8.11.4.4 usage dictionaries).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerStates {
    /// As the document opens.
    Initial,
    /// As it prints.
    Print,
    /// As it is exported.
    Export,
    /// Every layer shown.
    All,
}

/// What a layer is, for its properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerInfo {
    /// As the panel lists it.
    pub name: String,
    /// Shown when the document opens.
    pub on: bool,
    /// Its visibility cannot be changed in the panel.
    pub locked: bool,
}

/// `o` with the arrays it refers to in the place of the references.
fn inlined(doc: &Document, o: &Object, depth: usize) -> Object {
    if depth == 0 {
        return Object::Null;
    }
    match o {
        Object::Reference(_) => match resolve(doc, o) {
            a @ Object::Array(_) => inlined(doc, a, depth - 1),
            _ => o.clone(),
        },
        Object::Array(a) => Object::Array(a.iter().map(|o| inlined(doc, o, depth - 1)).collect()),
        Object::Dictionary(d) => {
            let mut out = Dictionary::new();
            for (k, v) in d {
                out.set(k.clone(), inlined(doc, v, depth - 1));
            }
            Object::Dictionary(out)
        }
        _ => o.clone(),
    }
}

/// Take references to `id` out of the arrays in `o`; a labelled group left empty goes too.
fn strip(o: &mut Object, id: ObjectId) {
    match o {
        Object::Array(a) => {
            let mut gone = false;
            let mut out = Vec::with_capacity(a.len());
            for mut o in std::mem::take(a) {
                if o.as_reference().ok() == Some(id) {
                    gone = true;
                    continue;
                }
                strip(&mut o, id);
                match o {
                    // The children of a layer in `/Order` stand in the array after it: they
                    // take its place.
                    Object::Array(kids)
                        if gone && !matches!(kids.first(), Some(Object::String(..))) =>
                    {
                        out.extend(kids);
                    }
                    Object::Array(kids) if kids.iter().all(|k| matches!(k, Object::String(..))) => {
                    }
                    o => out.push(o),
                }
                gone = false;
            }
            *a = out;
        }
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| strip(v, id)),
        _ => {}
    }
}

fn mentions(o: &Object, id: ObjectId, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    match o {
        Object::Reference(r) => *r == id,
        Object::Array(a) => a.iter().any(|o| mentions(o, id, depth - 1)),
        Object::Dictionary(d) => d.iter().any(|(_, v)| mentions(v, id, depth - 1)),
        Object::Stream(s) => s.dict.iter().any(|(_, v)| mentions(v, id, depth - 1)),
        _ => false,
    }
}

fn swap(o: &mut Object, from: ObjectId, to: ObjectId, depth: usize) {
    if depth == 0 {
        return;
    }
    match o {
        Object::Reference(r) if *r == from => *r = to,
        Object::Array(a) => a.iter_mut().for_each(|o| swap(o, from, to, depth - 1)),
        Object::Dictionary(d) => d.iter_mut().for_each(|(_, v)| swap(v, from, to, depth - 1)),
        Object::Stream(s) => (s.dict.iter_mut()).for_each(|(_, v)| swap(v, from, to, depth - 1)),
        _ => {}
    }
}

/// Whether content marked `o` belongs to layer `id` alone. Content that several layers decide
/// about stays when one of them goes.
fn alone(doc: &Document, o: &Object, id: ObjectId) -> bool {
    if o.as_reference().is_ok_and(|r| r == id) {
        return true;
    }
    let Ok(d) = resolve(doc, o).as_dict() else {
        return false;
    };
    let policy = d.get(b"P").and_then(Object::as_name).unwrap_or(b"AnyOn");
    d.get(b"Type").and_then(Object::as_name).ok() == Some(b"OCMD")
        && !d.has(b"VE")
        && matches!(policy, b"AnyOn" | b"AllOn")
        && match d.get(b"OCGs").map(|o| (o, resolve(doc, o))) {
            Ok((_, Object::Array(a))) => {
                !a.is_empty() && a.iter().all(|o| o.as_reference().is_ok_and(|r| r == id))
            }
            Ok((o, _)) => o.as_reference().is_ok_and(|r| r == id),
            Err(_) => false,
        }
}

impl PdfDocument {
    fn layer_id(&self, group: usize) -> Result<ObjectId, String> {
        let id = self.layer_groups().get(group).copied();
        id.ok_or_else(|| "no such layer".into())
    }

    /// Show the layers as the document says (the panel's view of it; not saved).
    pub fn set_layer_states(&mut self, what: LayerStates) {
        self.hidden = match what {
            LayerStates::Initial => crate::hidden_groups(&self.doc),
            LayerStates::Print => self.print_hidden(),
            LayerStates::Export => self.usage_hidden(b"Export", b"ExportState"),
            LayerStates::All => HashSet::new(),
        };
    }

    /// Layers with content or annotations on page `index`.
    pub fn layers_on_page(&self, index: usize) -> HashSet<usize> {
        let groups = self.layer_groups();
        let mut found: HashSet<ObjectId> = HashSet::new();
        let Some(page) = (self.pages.get(index)).and_then(|p| self.doc.get_dictionary(p.id).ok())
        else {
            return HashSet::new();
        };
        if let Some(r) = crate::inherited(&self.doc, page, b"Resources") {
            self.layers_in(r, &mut found, &mut HashSet::new(), DEPTH);
        }
        let annots = page.get(b"Annots").ok().map(|o| resolve(&self.doc, o));
        for a in annots.and_then(|a| a.as_array().ok()).into_iter().flatten() {
            if let Ok(oc) = resolve(&self.doc, a).as_dict().and_then(|d| d.get(b"OC")) {
                self.layers_of(oc, &mut found);
            }
        }
        (groups.iter().enumerate())
            .filter(|(_, g)| found.contains(*g))
            .map(|(i, _)| i)
            .collect()
    }

    /// The groups `oc`, a group or a membership dictionary, stands for.
    fn layers_of(&self, oc: &Object, found: &mut HashSet<ObjectId>) {
        found.extend(oc.as_reference().ok());
        let of = resolve(&self.doc, oc)
            .as_dict()
            .and_then(|d| d.get(b"OCGs"));
        match of.map(|o| (o, resolve(&self.doc, o))) {
            Ok((_, Object::Array(a))) => {
                found.extend(a.iter().filter_map(|o| o.as_reference().ok()));
            }
            Ok((o, _)) => found.extend(o.as_reference().ok()),
            Err(_) => {}
        }
    }

    fn layers_in(
        &self,
        res: &Object,
        found: &mut HashSet<ObjectId>,
        seen: &mut HashSet<ObjectId>,
        depth: usize,
    ) {
        let Ok(res) = resolve(&self.doc, res).as_dict() else {
            return;
        };
        let part = |k: &[u8]| {
            res.get(k)
                .ok()
                .and_then(|o| resolve(&self.doc, o).as_dict().ok())
        };
        for (_, v) in part(b"Properties").into_iter().flatten() {
            self.layers_of(v, found);
        }
        for (_, v) in part(b"XObject").into_iter().flatten() {
            if depth == 0 || v.as_reference().is_ok_and(|r| !seen.insert(r)) {
                continue;
            }
            let Ok(s) = resolve(&self.doc, v).as_stream() else {
                continue;
            };
            if let Ok(oc) = s.dict.get(b"OC") {
                self.layers_of(oc, found);
            }
            if let Ok(r) = s.dict.get(b"Resources") {
                self.layers_in(r, found, seen, depth - 1);
            }
        }
    }

    /// Name, first state and lock of layer `group`.
    pub fn layer_info(&self, group: usize) -> Option<LayerInfo> {
        let id = self.layer_id(group).ok()?;
        let row = self.layers().into_iter().find(|r| r.group == Some(group));
        let name = self.doc.get_dictionary(id).ok()?.get(b"Name").ok()?;
        Some(LayerInfo {
            name: resolve(&self.doc, name)
                .as_str()
                .map(crate::text_string)
                .unwrap_or_default(),
            on: !crate::hidden_groups(&self.doc).contains(&id),
            locked: row.is_some_and(|r| r.locked),
        })
    }

    /// The document's layer data after `f`, written into the catalog in one piece.
    fn edit_layers(&mut self, f: impl FnOnce(&mut Dictionary)) -> Result<(), String> {
        let root = self.catalog_root()?;
        let mut props = (self.oc_properties()).map_or_else(Dictionary::new, |p| {
            match inlined(&self.doc, &Object::Dictionary(p.clone()), DEPTH) {
                Object::Dictionary(d) => d,
                _ => Dictionary::new(),
            }
        });
        let d = props.get(b"D").ok().map(|o| resolve(&self.doc, o));
        let d = d
            .and_then(|o| o.as_dict().ok())
            .cloned()
            .unwrap_or_default();
        props.set("D", inlined(&self.doc, &Object::Dictionary(d), DEPTH));
        f(&mut props);
        self.touch(root);
        let c = self.doc.get_dictionary_mut(root);
        c.map_err(|e| e.to_string())?.set("OCProperties", props);
        Ok(())
    }

    /// Change the name, the first state and the lock of layer `group`.
    ///
    /// # Errors
    /// There is no such layer.
    pub fn set_layer_info(&mut self, group: usize, to: &LayerInfo) -> Result<(), String> {
        let id = self.layer_id(group)?;
        self.begin("layer");
        self.touch(id);
        if let Ok(g) = self.doc.get_dictionary_mut(id) {
            g.set("Name", text_obj(&to.name));
        }
        let r = self.edit_layers(|p| {
            let Ok(Object::Dictionary(d)) = p.get_mut(b"D") else {
                return;
            };
            for (key, has) in [("ON", to.on), ("OFF", !to.on), ("Locked", to.locked)] {
                let mut a = match d.get(key.as_bytes()) {
                    Ok(Object::Array(a)) => a.clone(),
                    _ => Vec::new(),
                };
                a.retain(|o| o.as_reference().ok() != Some(id));
                if has {
                    a.push(Object::Reference(id));
                }
                if a.is_empty() {
                    d.remove(key.as_bytes());
                } else {
                    d.set(key, a);
                }
            }
        });
        self.commit();
        r
    }

    /// Delete layer `group` with everything that is on it alone.
    ///
    /// # Errors
    /// There is no such layer, or the content of a page cannot be read.
    pub fn delete_layer(&mut self, group: usize) -> Result<(), String> {
        let id = self.layer_id(group)?;
        self.begin("delete layer");
        // Not kept in the older part of the file either.
        self.for_good();
        let r = self
            .remove_marked(&|doc, o| alone(doc, o, id))
            .and_then(|()| self.edit_layers(|p| p.iter_mut().for_each(|(_, v)| strip(v, id))));
        self.commit();
        // It stays among the hidden ones: Undo brings it back as it was.
        self.refresh_pages();
        r
    }

    /// The content of layer `from` goes to layer `to`.
    ///
    /// # Errors
    /// There is no such layer.
    pub fn merge_layers(&mut self, from: usize, to: usize) -> Result<(), String> {
        let (a, b) = (self.layer_id(from)?, self.layer_id(to)?);
        if a == b {
            return Ok(());
        }
        self.begin("merge layers");
        // First the list of layers, which then stands in the catalog and has `to` once.
        let r = self.edit_layers(|p| p.iter_mut().for_each(|(_, v)| strip(v, a)));
        let ids: Vec<ObjectId> = (self.doc.objects.iter())
            .filter(|(_, o)| mentions(o, a, DEPTH))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            self.touch(id);
            if let Some(o) = self.doc.objects.get_mut(&id) {
                swap(o, a, b, DEPTH);
            }
        }
        self.commit();
        self.refresh_pages();
        r
    }

    /// What is shown stays without layers; what is hidden goes.
    ///
    /// # Errors
    /// The content of a page cannot be read.
    pub fn flatten_layers(&mut self) -> Result<(), String> {
        self.remove_hidden_data(HiddenData {
            hidden_layers: true,
            ..HiddenData::default()
        })
    }

    /// Whether content marked `o` is off when the groups `off` are.
    pub(crate) fn off_test(off: HashSet<ObjectId>) -> impl Fn(&Document, &Object) -> bool {
        move |doc, o| ocg_off(doc, &off, o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::build_pdf;
    use crate::{standard_fonts, RenderOptions};

    /// Layers A (with B under it), B (off) and C on two pages; the second has only C.
    fn layered() -> PdfDocument {
        let stream = |s: &str| format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len());
        let bar = |p: &str, x: u32| format!("/OC /{p} BDC {x} 10 20 20 re f EMC ");
        let page = |c: u32, props: &str| {
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents {c} 0 R \
                 /Resources << /Properties << {props} >> >> >>"
            )
        };
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R /OCProperties 10 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_owned(),
            page(5, "/a 7 0 R /b 8 0 R /m 11 0 R"),
            page(6, "/c 9 0 R"),
            stream(&(bar("a", 10) + &bar("b", 40) + &bar("m", 70))),
            stream(&bar("c", 10)),
            "<< /Type /OCG /Name (A) >>".to_owned(),
            "<< /Type /OCG /Name (B) /Usage << /Print << /PrintState /ON >> >> >>".to_owned(),
            "<< /Type /OCG /Name (C) >>".to_owned(),
            "<< /OCGs [7 0 R 8 0 R 9 0 R] /D 12 0 R >>".to_owned(),
            "<< /Type /OCMD /OCGs [7 0 R 9 0 R] >>".to_owned(),
            "<< /OFF [8 0 R] /Order 13 0 R >>".to_owned(),
            "[7 0 R [8 0 R] 9 0 R]".to_owned(),
        ];
        let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
        PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens")
    }

    fn bars(d: &mut PdfDocument, page: usize) -> usize {
        let p = d.render(page, RenderOptions::default()).expect("renders");
        p.list.commands.len()
    }

    fn rows(d: &PdfDocument) -> Vec<(String, usize, bool)> {
        let row = |r: crate::LayerRow| (r.label, r.depth, r.on);
        d.layers().into_iter().map(row).collect()
    }

    fn again(d: &mut PdfDocument) -> PdfDocument {
        PdfDocument::open(d.save().expect("saves"), standard_fonts()).expect("opens")
    }

    #[test]
    fn states_and_pages_of_layers() {
        let mut d = layered();
        let ground = bars(&mut d, 0) - 2;
        d.set_layer_states(LayerStates::Print);
        assert_eq!(bars(&mut d, 0) - ground, 3);
        d.set_layer_states(LayerStates::Initial);
        assert_eq!(bars(&mut d, 0) - ground, 2);
        d.set_layer_states(LayerStates::All);
        assert_eq!(bars(&mut d, 0) - ground, 3);
        assert_eq!(d.layers_on_page(0), HashSet::from([0, 1, 2]));
        assert_eq!(d.layers_on_page(1), HashSet::from([2]));
        assert!(!d.modified());
    }

    #[test]
    fn a_layer_is_deleted_with_its_content_and_its_children_stay() {
        let mut d = layered();
        let ground = bars(&mut d, 0) - 2;
        d.delete_layer(0).expect("deleted");
        assert!(d.undo());
        assert_eq!((d.layer_count(), bars(&mut d, 0) - ground), (3, 2));
        d.delete_layer(0).expect("deleted");
        // What C decides about too is still there.
        assert_eq!(bars(&mut d, 0) - ground, 1);
        let mut e = again(&mut d);
        let want = vec![("B".to_owned(), 0, false), ("C".to_owned(), 0, true)];
        assert_eq!(rows(&e), want);
        assert_eq!(bars(&mut e, 0) - ground, 1);
        // Saved, it is gone for good.
        assert!(!d.can_undo());
        assert!(d.delete_layer(9).is_err());
    }

    #[test]
    fn layers_are_merged_renamed_and_flattened() {
        let mut d = layered();
        let ground = bars(&mut d, 0) - 2;
        // The hidden B goes to C, which shows.
        d.merge_layers(1, 2).expect("merged");
        assert!(d.undo());
        assert_eq!((rows(&d)[1].2, bars(&mut d, 0) - ground), (false, 2));
        d.merge_layers(1, 2).expect("merged");
        let mut e = again(&mut d);
        assert_eq!(rows(&e).len(), 2);
        assert_eq!(bars(&mut e, 0) - ground, 3);
        let info = LayerInfo {
            name: "Bản vẽ".into(),
            on: false,
            locked: true,
        };
        e.set_layer_info(1, &info).expect("set");
        let mut f = again(&mut e);
        assert_eq!(f.layer_info(1), Some(info));
        assert_eq!(bars(&mut f, 0) - ground, 2);
        f.flatten_layers().expect("flattened");
        let mut g = again(&mut f);
        assert_eq!((g.layer_count(), bars(&mut g, 0) - ground), (0, 2));
    }
}
