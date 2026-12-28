//! Round 37: a page of another PDF laid over (or under) a page as a layer (ISO 32000-1 §8.11,
//! §8.10): a form `XObject` in the page's content, marked with an optional content group.
use crate::annot::text_obj;
use crate::interp::{apply, invert, mul};
use crate::store::Document;
use crate::{inherited, page_content, page_matrix, resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, Stream, StringFormat};
use std::collections::HashMap;

/// The layer the page goes to.
#[derive(Debug, Clone, PartialEq)]
pub enum LayerTo {
    /// A new layer with this name, under heading `group` of the list (its place among the
    /// headings), or on its own.
    New {
        /// Its name.
        name: String,
        /// The heading.
        group: Option<usize>,
    },
    /// This layer of the document.
    Existing(usize),
    /// The layers of the page itself come with it.
    Copy,
}

/// Where a distance starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    /// The left or the top edge.
    Start,
    /// The middle.
    #[default]
    Center,
    /// The right or the bottom edge.
    End,
}

/// How a page is laid over another one.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerImport {
    /// Page of the other document.
    pub from: usize,
    /// Page it goes to.
    pub page: usize,
    /// Its layer.
    pub to: LayerTo,
    /// Degrees counter-clockwise.
    pub angle: f32,
    /// Its size: 1 is its own, or with `relative` the largest that fits the page.
    pub scale: f32,
    /// `scale` counts from the size that fits the page.
    pub relative: bool,
    /// Distance across (points) and where from; to the right from the left edge or the middle,
    /// to the left from the right edge.
    pub across: (f32, Anchor),
    /// Distance up or down (points): up from the middle and the bottom edge, down from the top.
    pub along: (f32, Anchor),
    /// Opacity 0–1.
    pub opacity: f32,
    /// Drawn under the content of the page.
    pub behind: bool,
}

/// References followed one in the other.
const DEPTH: usize = 64;

/// Copy `o` of `src` into the document, with what it refers to; `map` has what is there already.
fn graft(
    dst: &mut PdfDocument,
    src: &Document,
    o: &Object,
    map: &mut HashMap<ObjectId, ObjectId>,
    depth: usize,
) -> Object {
    if depth == 0 {
        return Object::Null;
    }
    let mut dict = |dst: &mut PdfDocument, d: &Dictionary| {
        let mut out = Dictionary::new();
        for (k, v) in d {
            // Its place in the other document's tags; the length is counted anew.
            if !matches!(k.as_slice(), b"StructParents" | b"StructParent" | b"Length") {
                out.set(k.clone(), graft(dst, src, v, map, depth - 1));
            }
        }
        out
    };
    match o {
        Object::Dictionary(d) => Object::Dictionary(dict(dst, d)),
        Object::Stream(s) => {
            let d = dict(dst, &s.dict);
            let data = src.data(s).unwrap_or_default().into_owned();
            Object::Stream(Stream::new(d, data).with_compression(false))
        }
        Object::Array(a) => Object::Array(
            a.iter()
                .map(|v| graft(dst, src, v, map, depth - 1))
                .collect(),
        ),
        Object::Reference(r) => {
            if let Some(id) = map.get(r) {
                return Object::Reference(*id);
            }
            let Some(target) = src.objects.get(r) else {
                return Object::Null;
            };
            // Not another page, nor through one the whole other document.
            let kind = target.as_dict().and_then(|d| d.get(b"Type"));
            if matches!(
                kind.and_then(Object::as_name),
                Ok(b"Page" | b"Pages" | b"Catalog")
            ) {
                return Object::Null;
            }
            let id = dst.add(Object::Null);
            map.insert(*r, id);
            let new = graft(dst, src, target, map, depth - 1);
            dst.doc.objects.insert(id, new);
            Object::Reference(id)
        }
        o => o.clone(),
    }
}

/// Put `id` under heading `at` of the layer list; `false` without such a heading.
fn under_heading(order: &mut [Object], id: ObjectId, at: &mut usize, depth: usize) -> bool {
    if depth == 0 {
        return false;
    }
    for o in order {
        let Object::Array(a) = o else { continue };
        if matches!(a.first(), Some(Object::String(..))) {
            if *at == 0 {
                a.push(Object::Reference(id));
                return true;
            }
            *at -= 1;
        }
        if under_heading(a, id, at, depth - 1) {
            return true;
        }
    }
    false
}

/// The matrix `[a b c d e f]` as operands.
fn operands(m: [f32; 6]) -> String {
    m.map(|v| format!("{v:.5}")).join(" ")
}

impl LayerImport {
    /// Where the middle of the page laid on goes and its size factor, for a page of `size`
    /// points on one of `target` points, both as shown; from the bottom left corner.
    fn place(&self, size: (f32, f32), target: (f32, f32)) -> ((f32, f32), f32) {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let w = (size.0 * cos).abs() + (size.1 * sin).abs();
        let h = (size.0 * sin).abs() + (size.1 * cos).abs();
        let fit = (target.0 / w.max(1e-3)).min(target.1 / h.max(1e-3));
        let scale = self.scale * if self.relative { fit } else { 1.0 };
        let (w, h) = (w * scale, h * scale);
        let (dx, dy) = (self.across.0, self.along.0);
        let x = match self.across.1 {
            Anchor::Start => dx + w / 2.0,
            Anchor::Center => target.0 / 2.0 + dx,
            Anchor::End => target.0 - dx - w / 2.0,
        };
        let y = match self.along.1 {
            Anchor::Start => target.1 - dy - h / 2.0,
            Anchor::Center => target.1 / 2.0 + dy,
            Anchor::End => dy + h / 2.0,
        };
        ((x, y), scale)
    }
}

impl PdfDocument {
    /// Headings of the layer list a new layer can be put under.
    #[must_use]
    pub fn layer_headings(&self) -> Vec<String> {
        let rows = self.layers().into_iter();
        rows.filter(|r| r.group.is_none())
            .map(|r| r.label)
            .collect()
    }

    /// Lay a page of `src` over (or under) a page as a layer; one undo step. Comments and
    /// fields of that page come with it as they look, not to be edited any more.
    ///
    /// # Errors
    /// There is no such page or layer, or `src` cannot be read.
    pub fn import_layer(&mut self, src: &mut Self, how: &LayerImport) -> Result<(), String> {
        let target = self.pages.get(how.page).ok_or("no such page")?.clone();
        let own = match &how.to {
            LayerTo::Existing(g) => Some(self.layer_id(*g)?),
            _ => None,
        };
        let copy = how.to == LayerTo::Copy;
        let listed = src.layer_groups();
        let hidden = src.hidden.clone();
        src.flatten_pages(&[how.from])?;
        if !copy && !listed.is_empty() {
            // What its own layers hide does not come with it.
            src.flatten_layers()?;
        }
        let page = src.pages.get(how.from).ok_or("no such page")?.clone();
        let dict = src.doc.get_dictionary(page.id).map_err(|e| e.to_string())?;
        let content = page_content(&src.doc, dict);
        let res = inherited(&src.doc, dict, b"Resources").cloned();
        if let Some(e) = src.fault() {
            return Err(e.to_owned());
        }
        self.begin("import layer");
        let mut map = HashMap::new();
        let res = res.map_or_else(
            || Object::Dictionary(Dictionary::new()),
            |r| graft(self, &src.doc, &r, &mut map, DEPTH),
        );
        // The form: the page as its content draws it, cut to its visible part.
        let mut form = Dictionary::new();
        form.set("Type", Object::Name(b"XObject".to_vec()));
        form.set("Subtype", Object::Name(b"Form".to_vec()));
        form.set("BBox", page.crop.map(Object::Real).to_vec());
        form.set("Resources", res);
        let mut group = Dictionary::new();
        group.set("Type", Object::Name(b"Group".to_vec()));
        group.set("S", Object::Name(b"Transparency".to_vec()));
        form.set("Group", group);
        let form = self.add(Object::Stream(Stream::new(form, Vec::new())));
        self.set_stream(form, content);
        let r = self
            .draw_layer(how, own, form, &page, &target)
            .and_then(|new| {
                // The layers in the list: the new one, or those of the page.
                let new: Vec<(ObjectId, bool)> = if copy {
                    let come = |g: &ObjectId| Some((*map.get(g)?, !hidden.contains(g)));
                    listed.iter().filter_map(come).collect()
                } else {
                    new.into_iter().map(|g| (g, true)).collect()
                };
                self.list_layers(&new, how)
            });
        self.commit();
        r
    }

    /// Draw `form` on the page; the group made for it.
    fn draw_layer(
        &mut self,
        how: &LayerImport,
        own: Option<ObjectId>,
        form: ObjectId,
        page: &crate::PageInfo,
        target: &crate::PageInfo,
    ) -> Result<Option<ObjectId>, String> {
        let mut made = None;
        let group = match &how.to {
            LayerTo::New { name, .. } => {
                let mut g = Dictionary::new();
                g.set("Type", Object::Name(b"OCG".to_vec()));
                g.set("Name", text_obj(name));
                made = Some(self.add(Object::Dictionary(g)));
                made
            }
            _ => own,
        };
        let ((x, y), scale) = how.place((page.width, page.height), (target.width, target.height));
        let (sin, cos) = how.angle.to_radians().sin_cos();
        let (sin, cos) = (sin * scale, cos * scale);
        // Both pages as shown have their origin at the top left; between them y goes up.
        let mut m = page_matrix(page.crop, page.rotate);
        m = mul(
            m,
            [1.0, 0.0, 0.0, -1.0, -page.width / 2.0, page.height / 2.0],
        );
        m = mul(m, [cos, sin, -sin, cos, x, y]);
        m = mul(m, [1.0, 0.0, 0.0, -1.0, 0.0, target.height]);
        let back = invert(page_matrix(target.crop, target.rotate)).ok_or("page matrix")?;
        m = mul(m, back);
        debug_assert!(apply(m, 0.0, 0.0).0.is_finite());
        let name = self.add_resource(how.page, b"XObject", "BoIm", form)?;
        let mut draw = format!("{} cm /{} Do", operands(m), String::from_utf8_lossy(&name));
        if how.opacity < 1.0 {
            let gs = self.watermark_gs(how.page, how.opacity.max(0.0))?;
            draw = format!("/{} gs {draw}", String::from_utf8_lossy(&gs));
        }
        draw = format!("q {draw} Q\n");
        if let Some(g) = group {
            let name = self.add_resource(how.page, b"Properties", "BoLy", g)?;
            let name = String::from_utf8_lossy(&name).into_owned();
            draw = format!("/OC /{name} BDC {draw}EMC\n");
        }
        let (sid, content) = self.page_stream(how.page)?;
        let mut out = Vec::with_capacity(content.len() + draw.len());
        if how.behind {
            out.extend_from_slice(draw.as_bytes());
        }
        out.extend_from_slice(&content);
        if !how.behind {
            out.extend_from_slice(draw.as_bytes());
        }
        self.set_stream(sid, out);
        Ok(made)
    }

    /// Put new layers, each shown or not, into the document's list.
    fn list_layers(&mut self, new: &[(ObjectId, bool)], how: &LayerImport) -> Result<(), String> {
        if new.is_empty() {
            return Ok(());
        }
        let all = self.layer_groups();
        let (hidden, doc) = (&mut self.hidden, &self.doc);
        hidden.extend(new.iter().filter(|g| !g.1).map(|g| g.0));
        // A list that is an object of its own stands in the catalog after this.
        let listed = |d: &Dictionary, key: &[u8]| match d.get(key).map(|o| resolve(doc, o)) {
            Ok(Object::Array(a)) => Some(a.clone()),
            _ => None,
        };
        let mut lists = None;
        if let Some(p) = self.oc_properties() {
            let d = p.get(b"D").ok().map(|o| resolve(doc, o));
            let d = d.and_then(|o| o.as_dict().ok());
            lists = d.map(|d| (listed(d, b"Order"), listed(d, b"OFF")));
        }
        let (order, off) = lists.unwrap_or_default();
        let refs = |ids: &[ObjectId]| ids.iter().copied().map(Object::Reference).collect();
        let mut order: Vec<Object> = order.unwrap_or_else(|| refs(&all));
        let mut off = off.unwrap_or_default();
        for (id, on) in new {
            let heading = match how.to {
                LayerTo::New { group, .. } => group,
                _ => None,
            };
            if !heading.is_some_and(|mut at| under_heading(&mut order, *id, &mut at, DEPTH)) {
                order.push(Object::Reference(*id));
            }
            if !on {
                off.push(Object::Reference(*id));
            }
        }
        self.edit_layers(|p| {
            let mut groups: Vec<Object> = refs(&all);
            groups.extend(new.iter().map(|g| Object::Reference(g.0)));
            p.set("OCGs", groups);
            if let Ok(Object::Dictionary(d)) = p.get_mut(b"D") {
                d.set("Order", order);
                if !off.is_empty() {
                    d.set("OFF", off);
                }
                if d.get(b"BaseState").and_then(Object::as_name).ok() == Some(b"OFF") {
                    let mut on = match d.get(b"ON") {
                        Ok(Object::Array(a)) => a.clone(),
                        _ => Vec::new(),
                    };
                    on.extend(new.iter().filter(|g| g.1).map(|g| Object::Reference(g.0)));
                    d.set("ON", on);
                }
                if !d.has(b"Name") {
                    let name = Object::String(b"Layers".to_vec(), StringFormat::Literal);
                    d.set("Name", name);
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::build_pdf;
    use crate::{standard_fonts, RenderOptions};

    fn doc(objs: &[String]) -> PdfDocument {
        let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
        PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens")
    }

    fn stream(s: &str) -> String {
        format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len())
    }

    /// 200 × 400 points, turned by a quarter; one layer under a heading.
    fn target() -> PdfDocument {
        doc(&[
            "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R] \
             /D << /Order [[(Plans) 5 0 R]] >> >> >>"
                .to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 200] /Rotate 90 /Contents 4 0 R >>"
                .to_owned(),
            stream("0 0 5 5 re f"),
            "<< /Type /OCG /Name (Walls) >>".to_owned(),
        ])
    }

    /// 100 × 100 points: a bar at the lower left on layer Marks, one on the hidden Notes.
    fn source() -> PdfDocument {
        doc(&[
            "<< /Type /Catalog /Pages 2 0 R /OCProperties << /OCGs [5 0 R 6 0 R] \
             /D << /OFF [6 0 R] >> >> >>"
                .to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] \
             /Resources << /Properties << /a 5 0 R /b 6 0 R >> >> >>"
                .to_owned(),
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_owned(),
            stream("/OC /a BDC 0 0 20 10 re f EMC /OC /b BDC 50 50 20 10 re f EMC"),
            "<< /Type /OCG /Name (Marks) >>".to_owned(),
            "<< /Type /OCG /Name (Notes) >>".to_owned(),
        ])
    }

    fn how(to: LayerTo) -> LayerImport {
        LayerImport {
            from: 0,
            page: 0,
            to,
            angle: 0.0,
            scale: 1.0,
            relative: true,
            across: (0.0, Anchor::Center),
            along: (0.0, Anchor::Center),
            opacity: 1.0,
            behind: false,
        }
    }

    fn rows(d: &PdfDocument) -> Vec<(String, usize, bool)> {
        let row = |r: crate::LayerRow| (r.label, r.depth, r.on);
        d.layers().into_iter().map(row).collect()
    }

    /// Boxes of the paths drawn on the page, left, top, right, bottom.
    fn boxes(d: &mut PdfDocument) -> Vec<[i32; 4]> {
        let objects = d.page_objects(0).expect("objects");
        objects
            .iter()
            .map(|o| o.bbox.map(|v| v.round() as i32))
            .collect()
    }

    #[test]
    fn a_page_becomes_a_layer_where_it_is_wanted() {
        let mut d = target();
        let new = |group| LayerTo::New {
            name: "Új réteg".into(),
            group,
        };
        d.import_layer(&mut source(), &how(new(Some(0))))
            .expect("imports");
        let want = |n: &str, depth| (n.to_owned(), depth, true);
        let listed = [want("Plans", 0), want("Walls", 1), want("Új réteg", 1)];
        assert_eq!(rows(&d), listed);
        let mut e = PdfDocument::open(d.save().expect("saves"), standard_fonts()).expect("opens");
        assert_eq!(rows(&e), listed);
        // As wide as the page, in the middle of its height: the bar at its lower left.
        assert!(
            boxes(&mut e).contains(&[0, 280, 40, 300]),
            "{:?}",
            boxes(&mut e)
        );
        // What the other document hid is not in it.
        let all = crate::forms_tests::all_bytes(&d.save().expect("saves"));
        assert!(!all.windows(8).any(|w| w == b"50 50 20"));
        // Off, it is not drawn; undone, it is not there.
        let drawn = |d: &mut PdfDocument| {
            let p = d.render(0, RenderOptions::default()).expect("renders");
            p.list.commands.len()
        };
        let on = drawn(&mut d);
        d.set_layer_on(1, false);
        assert!(drawn(&mut d) < on);
        assert!(d.undo());
        assert_eq!(rows(&d).len(), 2);
    }

    #[test]
    fn places_and_sizes() {
        let mut h = how(LayerTo::Copy);
        let place = |h: &LayerImport| h.place((300.0, 200.0), (612.0, 792.0));
        assert_eq!(place(&h), ((306.0, 396.0), 2.04));
        h.scale = 0.5;
        h.relative = false;
        h.across = (10.0, Anchor::Start);
        h.along = (20.0, Anchor::Start);
        assert_eq!(place(&h), ((85.0, 722.0), 0.5));
        h.across.1 = Anchor::End;
        h.along.1 = Anchor::End;
        assert_eq!(place(&h), ((527.0, 70.0), 0.5));
        h.angle = 90.0;
        let ((x, y), _) = place(&h);
        assert!((x - 552.0).abs() < 1e-2 && (y - 95.0).abs() < 1e-2);
    }

    #[test]
    fn layers_come_along_or_content_goes_to_one_there_is() {
        let mut d = target();
        d.import_layer(&mut source(), &how(LayerTo::Copy))
            .expect("imports");
        let mut names: Vec<_> = rows(&d).into_iter().map(|r| (r.0, r.2)).collect();
        let want = [
            ("Plans", true),
            ("Walls", true),
            ("Marks", true),
            ("Notes", false),
        ];
        assert_eq!(names, want.map(|(n, on)| (n.to_owned(), on)));
        let e = PdfDocument::open(d.save().expect("saves"), standard_fonts()).expect("opens");
        names = rows(&e).into_iter().map(|r| (r.0, r.2)).collect();
        assert_eq!(names, want.map(|(n, on)| (n.to_owned(), on)));

        let mut d = target();
        let mut h = how(LayerTo::Existing(0));
        h.opacity = 0.5;
        h.behind = true;
        h.angle = 45.0;
        d.import_layer(&mut source(), &h).expect("imports");
        assert_eq!(rows(&d).len(), 2);
        let before = d.render(0, RenderOptions::default()).expect("renders");
        d.set_layer_on(0, false);
        let after = d.render(0, RenderOptions::default()).expect("renders");
        assert!(after.list.commands.len() < before.list.commands.len());
        assert!(d
            .import_layer(&mut source(), &how(LayerTo::Existing(7)))
            .is_err());
    }
}
