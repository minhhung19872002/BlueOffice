//! Pictures of objects that other programs cannot draw (charts, diagrams, shapes, cropped
//! pictures), for the web page and the RTF of a copy. The host draws them. Charts and diagrams go
//! along as the package office programs take, so that they stay what they are there.

use crate::parts::Source;
use bo_drawingml::clipboard;
use bo_drawingml::dom::El;
use bo_model::slide::{XmlElement, XmlNode};
use bo_model::{chart_part, diagram, Block, Document, Emu, Image, RunContent};
use bo_opc::{Relationship, TargetMode};
use std::collections::HashMap;
use std::sync::Arc;

/// Objects that are drawn for one copy; those after them are left out.
const MAX: usize = 300;

/// A shape of a group.
#[derive(Debug, Clone)]
pub struct Member {
    /// The shape with its text, or the picture.
    pub image: Image,
    /// Its left and top in the group, in EMU.
    pub at: (i64, i64),
    /// The shapes of a group in the group.
    pub members: Vec<Member>,
}

/// The picture of an object.
#[derive(Debug, Clone)]
pub struct DrawnObject {
    /// PNG.
    pub png: Arc<Vec<u8>>,
    /// Width it is shown with.
    pub width: Emu,
    /// Height it is shown with.
    pub height: Emu,
    /// The chart or diagram itself ([`clipboard::Object::package`]).
    pub package: Option<Arc<Vec<u8>>>,
    /// The shape or group itself for the clipboard, its pictures and charts named by their part.
    pub shape: Option<XmlElement>,
    /// The shapes of a group, the lowest first.
    pub members: Vec<Member>,
}

/// Most bytes of the packages of one copy.
const MAX_PACKED: usize = 32 << 20;

/// Pictures by the fingerprint of the object ([`bo_model::fingerprint`]).
pub type Drawn = HashMap<u64, DrawnObject>;

/// The kind of a picture that browsers show.
pub(crate) fn web_kind(bytes: &[u8]) -> Option<&'static str> {
    Some(match bytes {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, ..] => "jpeg",
        [b'G', b'I', b'F', b'8', ..] => "gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "webp",
        _ => return None,
    })
}

/// The file of `i` is all there is to show. What was cut off a cropped one is nobody's business.
pub(crate) fn is_plain(doc: &Document, i: &Image) -> bool {
    i.shape.is_none()
        && i.crop.is_none()
        && i.rotation == 0
        && (doc.media.get(&i.media)).is_some_and(|b| web_kind(b).is_some())
}

/// The shapes of the group `i` when all of them can go as such; else none.
pub(crate) fn members_of<'d>(doc: &Document, i: &Image, drawn: &'d Drawn) -> &'d [Member] {
    fn can(doc: &Document, m: &Member) -> bool {
        if m.members.is_empty() {
            crate::live::shape_of(&m.image).is_some()
                || (m.image.format.is_none() && m.image.ole.is_none() && is_plain(doc, &m.image))
        } else {
            m.members.iter().all(|m| can(doc, m))
        }
    }
    if !diagram::is_group_name(&i.media) {
        return &[];
    }
    let all = (drawn.get(&bo_model::fingerprint(i))).map_or(&[][..], |d| &d.members);
    if all.iter().all(|m| can(doc, m)) {
        all
    } else {
        &[]
    }
}

/// RTF has the kind of the picture of `i`.
pub(crate) fn rtf_kind(doc: &Document, i: &Image) -> bool {
    (doc.media.get(&i.media)).is_some_and(|b| matches!(web_kind(b), Some("png" | "jpeg")))
}

/// The objects in `blocks` that need a picture, each once; for RTF also those of kinds it does not
/// have.
pub(crate) fn to_draw(doc: &Document, blocks: &[Block], rtf: bool) -> Vec<Image> {
    fn walk(
        (doc, rtf): (&Document, bool),
        blocks: &[Block],
        out: &mut HashMap<u64, usize>,
        list: &mut Vec<Image>,
    ) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for c in p.runs.iter().flat_map(|r| &r.content) {
                        let RunContent::Image(i) = c else { continue };
                        // The text of a box goes as text, with what is in it.
                        let text = crate::live::shape_of(i).and_then(|s| s.text.as_ref());
                        if let Some(text) = text {
                            walk((doc, rtf), text, out, list);
                        }
                        if list.len() < MAX && !(is_plain(doc, i) && (!rtf || rtf_kind(doc, i))) {
                            let next = list.len();
                            let key = bo_model::fingerprint(&**i);
                            if *out.entry(key).or_insert(next) == next {
                                list.push((**i).clone());
                            }
                        }
                    }
                }
                Block::Table(t) => {
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        walk((doc, rtf), &c.blocks, out, list);
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut list = Vec::new();
    walk((doc, rtf), blocks, &mut HashMap::new(), &mut list);
    list
}

/// Give the pictures of the charts and diagrams among `objects` of `doc` their packages.
pub(crate) fn pack(source: &Source<'_>, doc: &Document, objects: &[Image], drawn: &mut Drawn) {
    let from = clipboard::Source {
        bytes: &|n| source.bytes(n).map(|b| b.to_vec()),
        rels: &|n| source.rels(n),
    };
    let mut theme = None;
    let mut left = MAX_PACKED;
    for i in objects {
        let Some(d) = drawn.get_mut(&bo_model::fingerprint(i)) else {
            continue;
        };
        let object = if chart_part::is_chart_name(&i.media) {
            clipboard::Object::chart(&i.media, &from)
        } else if diagram::split_name(&i.media).is_some() {
            (source.diagram(i)).and_then(|p| clipboard::Object::diagram(&p, &from))
        } else {
            None
        };
        let Some(mut o) = object else { continue };
        (o.width, o.height) = (i.width.0, i.height.0);
        o.description.clone_from(&i.description);
        if let Some(l) = &i.label {
            o.name.clone_from(&l.name);
        }
        let theme = theme.get_or_insert_with(|| source.theme());
        let package = o.package(theme.as_deref(), &doc.design.color_map);
        if let Some(p) = package.filter(|p| p.len() <= left) {
            left -= p.len();
            d.package = Some(Arc::new(p));
        }
    }
}

/// Put the pictures in the place of their objects in `blocks`. A floating shape that can go as
/// such stays one, its picture is its media.
pub(crate) fn replace(doc: &mut Document, blocks: &mut [Block], drawn: &Drawn) {
    // From the outside in: what is in a box is part of what the box is known by.
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
                    if let RunContent::Image(i) = c {
                        put_picture(doc, i, drawn);
                    }
                }
            }
            Block::Table(t) => {
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    replace(doc, &mut c.blocks, drawn);
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// The name of the picture of the object with this fingerprint.
pub(crate) fn picture_name(key: u64) -> String {
    format!("/drawn/{key:x}.png")
}

fn put_picture(doc: &mut Document, i: &mut Image, drawn: &Drawn) {
    let key = bo_model::fingerprint(&*i);
    let d = drawn.get(&key);
    let name = picture_name(key);
    if let Some(d) = d {
        doc.media.insert(name.clone(), d.png.clone());
        if let Some(p) = &d.package {
            doc.media.insert(bo_rtf::package_name(&name), p.clone());
        }
    }
    if i.anchor.is_some() && crate::live::shape_of(i).is_some() {
        if d.is_some() {
            i.media = name;
        }
        if let Some(text) = i.shape.as_mut().and_then(|s| s.text.as_mut()) {
            replace(doc, text, drawn);
        }
        return;
    }
    let Some(d) = d else { return };
    i.media = name;
    (i.width, i.height) = (d.width, d.height);
    // An embedded object is still one: this is its picture.
    (i.shape, i.crop, i.format) = (None, None, None);
    i.rotation = 0;
}

/// The objects of a copy that has nothing else.
fn only_objects(blocks: &[Block]) -> Option<Vec<&Image>> {
    let mut out = Vec::new();
    for b in blocks {
        let Block::Paragraph(p) = b else {
            return None;
        };
        for c in p.runs.iter().flat_map(|r| &r.content) {
            match c {
                RunContent::Image(i) => out.push(&**i),
                RunContent::Text(t) if t.is_empty() => {}
                _ => return None,
            }
        }
    }
    (1..=MAX).contains(&out.len()).then_some(out)
}

/// §20.1.2.2.30 pic with the picture `id`.
fn picture(i: &Image, id: &str, n: usize) -> bo_model::slide::XmlElement {
    let el = El::new;
    let label = i.label.as_ref().map(|l| l.name.clone());
    let name = label.filter(|l| !l.is_empty());
    let name = name.unwrap_or_else(|| format!("Picture {n}"));
    let mut about = el("a:cNvPr").a("id", n + 1).a("name", name);
    if !i.description.is_empty() {
        about = about.a("descr", &i.description);
    }
    let shape = el("a:prstGeom").a("prst", "rect");
    el("a:pic")
        .child(
            el("a:nvPicPr")
                .child(about.done())
                .child(el("a:cNvPicPr").done())
                .done(),
        )
        .child(
            el("a:blipFill")
                .child(el("a:blip").a("r:embed", id).done())
                .child(el("a:stretch").child(el("a:fillRect").done()).done())
                .done(),
        )
        .child(
            el("a:spPr")
                .child(
                    el("a:xfrm")
                        .child(el("a:off").a("x", 0).a("y", 0).done())
                        .child(el("a:ext").a("cx", i.width.0).a("cy", i.height.0).done())
                        .done(),
                )
                .child(shape.child(el("a:avLst").done()).done())
                .done(),
        )
        .done()
}

/// The parts `el` names, each as a relationship of that name.
fn named_parts(el: &XmlElement, out: &mut Vec<Relationship>) {
    for (_, v) in (el.attrs.iter()).filter(|(k, v)| k.starts_with("r:") && !v.is_empty()) {
        if !out.iter().any(|r| r.id == *v) {
            let kind = if chart_part::is_chart_name(v) {
                "chart"
            } else {
                "image"
            };
            out.push(Relationship {
                id: v.clone(),
                rel_type: format!(
                    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}"
                ),
                target: v.clone(),
                mode: TargetMode::Internal,
            });
        }
    }
    el.elements().for_each(|c| named_parts(c, out));
}

/// Give every shape in `el` a number of its own (§20.1.2.2.8 cNvPr).
fn number(el: &mut XmlElement, last: &mut usize) {
    if el.name == "a:cNvPr" {
        *last += 1;
        el.attrs.retain(|(k, _)| k != "id");
        el.attrs.insert(0, ("id".into(), last.to_string()));
    }
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            number(e, last);
        }
    }
}

/// Put a shape with its first corner `y` below the top.
fn lower(el: &mut XmlElement, y: i64) {
    for c in &mut el.children {
        let XmlNode::Element(e) = c else { continue };
        if e.name == "a:off" {
            e.attrs = vec![("x".into(), "0".into()), ("y".into(), y.to_string())];
            return;
        }
        if matches!(e.name.as_str(), "a:spPr" | "a:grpSpPr" | "a:xfrm") {
            lower(e, y);
        }
    }
}

/// A copy ([`crate::Clip::internal`]) that is only pictures, charts and diagrams as the drawing
/// office programs share; `None` for any other. `draw` makes pictures of the objects that have
/// no other form there.
pub fn drawing_of_clip(
    json: &str,
    draw: &mut dyn FnMut(&Document, &[Image]) -> Drawn,
) -> Option<Vec<u8>> {
    const OWNER: &str = "/clipboard/drawings/drawing1.xml";
    let clip = crate::paste::parse_clip(json).ok()?;
    let doc = clip.document()?;
    let objects = only_objects(&clip.blocks)?;
    let source = Source::new(&doc, None);
    let to_draw = to_draw(&doc, &clip.blocks, false);
    let mut drawn = Drawn::new();
    if !to_draw.is_empty() {
        drawn = draw(&doc, &to_draw);
        pack(&source, &doc, &to_draw, &mut drawn);
    }
    let mut canvas = clipboard::Canvas::default();
    let (mut wide, mut y) = (0, 0);
    for (n, i) in objects.into_iter().enumerate() {
        let d = drawn.get(&bo_model::fingerprint(i));
        let from = d.and_then(|d| clipboard::read_canvas(d.package.as_ref()?));
        if let Some(mut el) = d.and_then(|d| d.shape.clone()) {
            let mut rels = Vec::new();
            named_parts(&el, &mut rels);
            let from = clipboard::Source {
                bytes: &|n| source.bytes(n).map(|b| b.to_vec()),
                rels: &|n| {
                    if n == OWNER {
                        rels.clone()
                    } else {
                        source.rels(n)
                    }
                },
            };
            lower(&mut el, y);
            // Else its picture.
            if canvas.add(el, OWNER, &from, true) {
                wide = wide.max(i.width.0);
                y += i.height.0;
                continue;
            }
        }
        let (w, h) = d.map_or((i.width.0, i.height.0), |d| (d.width.0, d.height.0));
        if let Some(from) = from {
            let source = clipboard::Source {
                bytes: &|n| from.files.get(n).map(|f| f.data.clone()),
                rels: &|n| {
                    if n == OWNER {
                        return from.rels.clone();
                    }
                    from.files
                        .get(n)
                        .map(|f| f.rels.clone())
                        .unwrap_or_default()
                },
            };
            for mut el in from.items.iter().cloned() {
                lower(&mut el, y);
                if !canvas.add(el, OWNER, &source, true) {
                    return None;
                }
            }
        } else {
            let data = match d {
                Some(d) => d.png.to_vec(),
                None => doc.media.get(&i.media)?.to_vec(),
            };
            let id = canvas.picture("", web_kind(&data)?, data)?;
            let shown = Image {
                width: Emu(w),
                height: Emu(h),
                ..i.clone()
            };
            let mut el = picture(&shown, &id, n + 1);
            lower(&mut el, y);
            canvas.items.push(el);
        }
        wide = wide.max(w);
        y += h;
    }
    let mut id = 1;
    for el in &mut canvas.items {
        number(el, &mut id);
    }
    canvas.bounds = [0, 0, wide, y];
    canvas.package(source.theme().as_deref(), &doc.design.color_map)
}

impl crate::Session {
    /// The objects of `c`, content of this document, that need a picture for other programs.
    pub fn objects_to_draw(&self, c: &crate::ClipBlocks) -> Vec<Image> {
        let mut out = to_draw(&self.doc, &c.blocks, false);
        for note in c.footnotes.values().chain(c.endnotes.values()) {
            out.extend(to_draw(&self.doc, note, false));
        }
        out.truncate(MAX);
        out
    }

    /// Pictures of `objects` for the next copies.
    pub fn set_drawn(&mut self, objects: &[Image], mut drawn: Drawn) {
        if !drawn.is_empty() {
            let file = self.file.as_deref().or(self.doc.source.as_deref());
            pack(
                &Source::new(&self.doc, file),
                &self.doc,
                objects,
                &mut drawn,
            );
        }
        self.drawn = drawn;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use bo_model::{Emu, Image};

    /// An image of `w` by `h` points that shows nothing.
    pub(crate) fn blank(w: f32, h: f32) -> Image {
        Image {
            media: String::new(),
            width: Emu::from_pt(w),
            height: Emu::from_pt(h),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            label: None,
            src: None,
        }
    }
}
