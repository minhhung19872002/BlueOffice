//! Format of the pictures, shapes and groups over the cells. A drawing on a sheet
//! (ECMA-376 Part 1, §20.5.2) has the same DrawingML properties as one on a slide (§19.3.1), so
//! the objects are put on a slide with the workbook's theme, the slide's command runs there, and
//! what it changed goes back to the sheet.

use super::cmd::Recalc;
use super::shape_arrange::{frame_of, place_frame, read_box, set_frame, turn_of};
use super::shape_xml::{self, attr, find, find_mut, local, set_attr};
use super::shapes_copy::{image_name, new_key};
use super::smartart_cmd::image_bytes;
use super::{shape_theme, SheetEngine};
use crate::doc_picstyle::{self, PicStyleCommand};
use crate::slide_edit::math::CaretState;
use crate::{Engine, EngineError, Result};
use bo_model::sheet::Workbook;
use bo_model::slide::{Presentation, RawPart, Rel, XmlElement, XmlNode};
use serde_json::{json, Value};

/// Commands that only answer.
const QUERIES: &[&str] = &[
    "shapeFormat",
    "paintPalette",
    "styleGallery",
    "pictureInfo",
    "picturePreviews",
    "pictureArtisticPreviews",
    "pictureBackgroundPreview",
];

/// Commands that change the format of the objects and leave them where they are in the list.
const EDITS: &[&str] = &[
    "setShapeFill",
    "setShapeLine",
    "setShapeEffect",
    "clearShapeEffect",
    "setShapeBox",
    "setTextPaint",
    "setTextBox",
    "quickStyle",
    "wordArtStyle",
    "shapeEffects",
    "formatText",
    "pictureFx",
    "pictureCrop",
    "pictureCropAspect",
    "pictureCropShape",
    "pictureFill",
    "pictureFit",
    "pictureChange",
    "pictureReset",
    "pictureCompress",
    "pictureStyle",
    "pictureRemoveBackground",
];

const IMAGE_REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// Ids of the objects on the slide start here: over those of what is inside groups.
const FIRST_ID: u32 = 900_000;

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

fn name_of(command: &Value) -> &str {
    command
        .get("cmd")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// Whether `command` changes objects.
pub(super) fn edits(command: &Value) -> bool {
    let warps = command.pointer("/op/kind").and_then(Value::as_str) == Some("warpPreviews");
    !warps && !QUERIES.contains(&name_of(command))
}

/// Commands that change the element itself: the picture styles of documents and the shape.
enum Direct {
    Style(PicStyleCommand),
    /// Another preset geometry (§20.1.9.18 prstGeom).
    Geometry(String),
}

impl Direct {
    fn parse(command: &Value) -> Option<Direct> {
        if name_of(command) == "changeShape" {
            let preset = command.get("preset").and_then(Value::as_str)?;
            return Some(Direct::Geometry(preset.to_owned()));
        }
        PicStyleCommand::parse(command).map(Direct::Style)
    }
}

fn set_geometry(e: &mut XmlElement, preset: &str) -> Result<()> {
    if bo_drawingml::preset(preset).is_none() {
        return Err(bad("unknown shape"));
    }
    let Some(props) = find_mut(e, "spPr") else {
        return Ok(());
    };
    let new = XmlNode::Element(XmlElement {
        name: "a:prstGeom".into(),
        attrs: vec![("prst".into(), preset.into())],
        children: vec![XmlNode::Element(XmlElement::new("a:avLst"))],
    });
    let is = |c: &XmlNode, names: &[&str]| matches!(c, XmlNode::Element(e) if names.contains(&local(&e.name)));
    let old = (props.children.iter()).position(|c| is(c, &["prstGeom", "custGeom"]));
    if let Some(i) = old {
        props.children[i] = new;
    } else {
        // §20.1.2.2.35: the geometry follows the transform.
        let at = usize::from(props.children.first().is_some_and(|c| is(c, &["xfrm"])));
        props.children.insert(at, new);
    }
    Ok(())
}

/// The relationship id and bytes of the picture of `e` without its artistic effect.
fn original(e: &XmlElement) -> Option<&str> {
    let blip = find(find(e, "blipFill")?, "blip")?;
    let layer = find(blip, "extLst")
        .into_iter()
        .flat_map(shape_xml::elements)
        .filter_map(|x| find(find(x, "imgProps")?, "imgLayer"))
        .find_map(|l| attr(l, "r:embed"));
    layer.or_else(|| attr(blip, "r:embed"))
}

/// The image part of a picture, with its artistic effect.
pub(super) fn picture_part(xml: &str) -> Option<String> {
    let e = shape_xml::parse(xml)?;
    (local(&e.name) == "pic")
        .then(|| attr(find(find(&e, "blipFill")?, "blip")?, "r:embed").map(str::to_owned))?
}

/// Runs a direct command on `e`, an object of the slide of `pres`.
fn direct(
    pres: &mut Presentation,
    names: &mut Vec<(String, String)>,
    e: &mut XmlElement,
    how: &Direct,
) -> Result<()> {
    let style = match how {
        Direct::Geometry(preset) => {
            return match local(&e.name) {
                "sp" | "pic" => set_geometry(e, preset),
                _ => Ok(()),
            }
        }
        Direct::Style(style) => style,
    };
    if local(&e.name) != "pic" {
        return Ok(());
    }
    let first = original(e).map(str::to_owned);
    let mut shape = None;
    let mut art = None;
    bo_docx::picstyle::restyle(
        e,
        first
            .as_deref()
            .filter(|_| matches!(style, PicStyleCommand::Artistic(n) if n != "none")),
        |f| {
            doc_picstyle::apply(style, f)?;
            shape.clone_from(&f.shape);
            art = f.artistic.as_ref().map(|a| (a.name.clone(), a.amount()));
            Ok(())
        },
    )
    .map_err(|e: String| bad(&e))?;
    if matches!(style, PicStyleCommand::Quick(_)) {
        set_geometry(e, shape.as_deref().unwrap_or("rect"))?;
    }
    let (PicStyleCommand::Artistic(_), Some(first)) = (style, first) else {
        return Ok(());
    };
    // The picture shown is a copy drawn with the effect; the layer has the original.
    let embed = if let Some((name, amount)) = art {
        let part = (names.iter().find(|(r, _)| *r == first)).map(|(_, p)| p.clone());
        let bytes = part
            .and_then(|p| pres.part_data(&p))
            .ok_or_else(|| bad("no picture"))?;
        let id = format!("x{}art={name}@{amount}", bo_model::picture::FX_MARK);
        let png = bo_raster::picfx::derive_id_png(bytes, &id).ok_or_else(|| bad("badEffect"))?;
        let part = format!("/ppt/media/artistic{}.png", names.len());
        pres.parts.push(RawPart {
            name: part.clone(),
            content_type: None,
            data: png,
        });
        let rid = format!("rIdSheet{}", names.len());
        names.push((rid.clone(), part));
        rid
    } else {
        first
    };
    if let Some(blip) = find_mut(e, "blipFill").and_then(|f| find_mut(f, "blip")) {
        set_attr(blip, "r:embed", Some(embed));
    }
    Ok(())
}

fn is_object(name: &str) -> bool {
    matches!(local(name), "sp" | "pic" | "cxnSp" | "grpSp")
}

/// Runs `f` on every element of `el`, outside first.
fn walk(el: &mut XmlElement, f: &mut dyn FnMut(&mut XmlElement)) {
    f(el);
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            walk(e, f);
        }
    }
}

/// Attributes of the objects in `el` that a slide does not have (§20.5.2.29 `macro`, `textlink`,
/// `fLocksText`, `fPublished`), outside first.
type Own = Vec<Vec<(String, String)>>;

/// `el` as an object of a slide.
fn to_slide(el: &mut XmlElement) -> Own {
    let mut own = Vec::new();
    walk(el, &mut |e| {
        if let Some(n) = e.name.strip_prefix("xdr:") {
            e.name = format!("p:{n}");
            if is_object(&e.name) {
                own.push(std::mem::take(&mut e.attrs));
            }
        }
    });
    own
}

/// `el` of a slide as an object of a sheet; `None`: it is no longer the same object.
fn to_sheet(el: &mut XmlElement, own: Own) -> Option<()> {
    let mut own = own.into_iter();
    let mut same = true;
    walk(el, &mut |e| {
        // §19.3.1.33 nvPr is of slides only.
        e.children
            .retain(|c| !matches!(c, XmlNode::Element(c) if c.name == "p:nvPr"));
        if let Some(n) = e.name.strip_prefix("p:") {
            e.name = format!("xdr:{n}");
            if is_object(&e.name) {
                match own.next() {
                    Some(attrs) => e.attrs = attrs,
                    None => same = false,
                }
            }
        }
    });
    (same && own.next().is_none()).then_some(())
}

/// Renames what relationships of pictures point to.
fn rename(el: &mut XmlElement, to: &dyn Fn(&str) -> Option<String>) {
    walk(el, &mut |e| {
        for (k, v) in &mut e.attrs {
            if matches!(k.as_str(), "r:embed" | "r:link") {
                if let Some(new) = to(v) {
                    *v = new;
                }
            }
        }
    });
}

/// Puts what differs between `was` and `new` into the element `file` of the drawing part, which
/// keeps its extensions and its relationships. `None`: that cannot be told apart.
fn merge(file: &mut XmlElement, was: &XmlElement, new: &XmlElement) -> Option<()> {
    if was == new {
        return Some(());
    }
    if !file.name.starts_with("xdr:") || local(&file.name) != local(&new.name) {
        return None;
    }
    if local(&new.name) == "grpSp" {
        let objects = |e: &XmlElement| -> Vec<usize> {
            (e.children.iter().enumerate())
                .filter(|(_, c)| matches!(c, XmlNode::Element(e) if is_object(&e.name)))
                .map(|(i, _)| i)
                .collect()
        };
        let (f, w, n) = (objects(file), objects(was), objects(new));
        if f.len() != n.len() || w.len() != n.len() {
            return None;
        }
        for ((f, w), n) in f.into_iter().zip(w).zip(n) {
            let (XmlNode::Element(f), XmlNode::Element(w), XmlNode::Element(n)) =
                (&mut file.children[f], &was.children[w], &new.children[n])
            else {
                return None;
            };
            merge(f, w, n)?;
        }
    }
    for part in ["spPr", "grpSpPr", "blipFill", "style", "txBody"] {
        let (w, n) = (find(was, part), find(new, part));
        if w == n {
            continue;
        }
        let mut n = n?.clone();
        // A picture of the file has a relationship there, a new one has none yet.
        let old = find(file, part);
        let blip = |e: &XmlElement| find(e, "blip").cloned();
        match (
            w.and_then(blip),
            old.and_then(blip),
            find_mut(&mut n, "blip"),
        ) {
            (Some(w), Some(old), Some(n)) if attr(&w, "r:embed") == attr(n, "r:embed") => {
                set_attr(n, "r:embed", attr(&old, "r:embed").map(str::to_owned));
                // §20.1.2.2.15 extLst: the original of a vector picture, for one.
                if let Some(ext) = find(&old, "extLst") {
                    if find(n, "extLst").is_none() {
                        n.children.push(XmlNode::Element(ext.clone()));
                    }
                }
            }
            (None, None, None) => {}
            _ => return None,
        }
        if shape_xml::to_text(&n).contains("r:embed=\"/") {
            return None;
        }
        if let Some(e) = find_mut(file, part) {
            *e = n;
            continue;
        }
        // §20.5.2.29: style and text follow the properties, in this order.
        let after = |l: &str| l == "spPr" || (part == "txBody" && l == "style");
        let at = (file.children.iter())
            .rposition(|c| matches!(c, XmlNode::Element(e) if after(local(&e.name))))?;
        file.children.insert(at + 1, XmlNode::Element(n));
    }
    Some(())
}

/// A deck with one empty slide in the theme of `wb`.
fn deck(wb: &Workbook) -> Result<Presentation> {
    let bytes = crate::slide_edit::album::new_deck("")?;
    let mut pres = bo_pptx::read_pptx(&bytes)?;
    if let Some(s) = pres.slides.first_mut() {
        s.data.shapes.clear();
    }
    if let Some(theme) = shape_theme(wb) {
        for t in &mut pres.themes {
            let info = std::mem::take(&mut t.info);
            let formats = std::mem::take(&mut t.formats);
            *t = theme.clone();
            t.info = info;
            // A workbook without a theme part has colours only.
            if t.formats == bo_model::slide::FormatScheme::default() {
                t.formats = formats;
            }
        }
    }
    Ok(pres)
}

/// An object on the slide.
struct Placed {
    index: usize,
    /// `cNvPr@id` on the sheet.
    id: Option<String>,
    own: Own,
    /// As it is on the slide, to see whether it changed.
    was: XmlElement,
}

impl SheetEngine {
    /// Runs the slide command `command` on objects `indexes`: `{ result, changed }`, where
    /// `result` is what a slide answers.
    pub(super) fn format_shapes(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        command: &Value,
    ) -> Result<Value> {
        self.run_on_slide(sheet, indexes, command, &mut None)
    }

    /// [`SheetEngine::format_shapes`]; with `math`, a command of the math caret, which stands
    /// where `math` says and afterwards what it says. `gone`: the command took the object away.
    pub(super) fn run_on_slide(
        &mut self,
        sheet: usize,
        indexes: &[usize],
        command: &Value,
        math: &mut Option<(Option<CaretState>, bool)>,
    ) -> Result<Value> {
        let name = name_of(command);
        let own = Direct::parse(command);
        if math.is_none() && own.is_none() && !QUERIES.contains(&name) && !EDITS.contains(&name) {
            return Err(EngineError::BadCommand(format!("not for a sheet: {name}")));
        }
        let geom = self.geometry(sheet)?.clone();
        let wb = self.wb.as_deref().ok_or(EngineError::NoDocument)?;
        let mut pres = deck(wb)?;
        let mut placed = Vec::new();
        let mut names: Vec<(String, String)> = Vec::new();
        for (n, &index) in (0u32..).zip(indexes) {
            let g =
                (wb.sheets[sheet].shape_groups.get(index)).ok_or_else(|| bad("no such object"))?;
            let mut e = shape_xml::parse(&g.grp_sp).ok_or_else(|| bad("no such object"))?;
            // Its box is the anchor's: what is in the element may be old.
            let t = turn_of(&e);
            set_frame(&mut e, frame_of(g, t.rot, &geom), t);
            let props = shape_xml::props_mut(&mut e).ok_or_else(|| bad("no such object"))?;
            let id = attr(props, "id").map(str::to_owned);
            set_attr(props, "id", Some((FIRST_ID + n).to_string()));
            let own = to_slide(&mut e);
            let slide = pres.slides.first_mut().ok_or(EngineError::NoDocument)?;
            let mut parts = Vec::new();
            walk(&mut e, &mut |x| {
                for (k, part) in &mut x.attrs {
                    if k != "r:embed" {
                        continue;
                    }
                    let known = names
                        .iter()
                        .find(|(_, p)| p == part)
                        .map(|(r, _)| r.clone());
                    let rid = known.unwrap_or_else(|| {
                        let rid = format!("rIdSheet{}", names.len());
                        slide.info.rels.push(Rel {
                            id: rid.clone(),
                            rel_type: IMAGE_REL.into(),
                            target: part.clone(),
                            external: false,
                        });
                        names.push((rid.clone(), part.clone()));
                        parts.push(part.clone());
                        rid
                    });
                    *part = rid;
                }
            });
            let node = bo_pptx::parse_node(&e);
            let was = bo_pptx::write_node(&node);
            slide.data.shapes.push(node);
            for p in parts {
                let own = g.images.iter().find(|(n, _)| *n == p).map(|(_, b)| &b[..]);
                if let Some(data) = own.or_else(|| image_bytes(wb, &p)) {
                    pres.parts.push(RawPart {
                        name: p,
                        content_type: None,
                        data: data.to_vec(),
                    });
                }
            }
            placed.push(Placed {
                index,
                id,
                own,
                was,
            });
        }
        let (pres, answer, nodes) = if let Some(how) = own {
            let mut nodes = Vec::new();
            for p in &placed {
                let mut e = p.was.clone();
                direct(&mut pres, &mut names, &mut e, &how)?;
                nodes.push(e);
            }
            (pres, json!({}), nodes)
        } else {
            let (pres, answer) = self.on_slide(pres, placed.len(), command, math)?;
            let shapes = pres.slides.first().map_or(&[][..], |s| &s.data.shapes);
            let nodes = shapes.iter().map(bo_pptx::write_node).collect();
            (pres, answer, nodes)
        };
        let refused = answer.get("error").is_some_and(|e| !e.is_null());
        if !edits(command) || refused || nodes.len() != placed.len() {
            let gone = math.is_some() && !refused && nodes.is_empty();
            return Ok(json!({ "result": answer, "changed": false, "gone": gone }));
        }
        let mut changed = Vec::new();
        for (p, now) in placed.into_iter().zip(nodes) {
            if now != p.was {
                changed.push((p, now));
            }
        }
        if changed.is_empty() {
            return Ok(json!({ "result": answer, "changed": false }));
        }
        let rels = pres.slides.first().map_or(&[][..], |s| &s.info.rels);
        let part_of = |rid: &str| -> Option<String> {
            if let Some((_, p)) = names.iter().find(|(r, _)| r == rid) {
                return Some(p.clone());
            }
            let r = rels.iter().find(|r| r.id == rid && !r.external)?;
            let slide = &pres.slides.first()?.info.part_name;
            Some(bo_opc::resolve_target(slide, &r.target))
        };
        self.edit(sheet, Recalc::No, |wb, _| {
            for (p, mut now) in changed {
                let Placed {
                    index,
                    id,
                    own,
                    mut was,
                } = p;
                rename(&mut was, &part_of);
                rename(&mut now, &part_of);
                for (e, own) in [(&mut was, own.clone()), (&mut now, own)] {
                    to_sheet(e, own).ok_or_else(|| bad("the object cannot be changed so"))?;
                    if let Some(p) = shape_xml::props_mut(e) {
                        set_attr(p, "id", id.clone());
                    }
                }
                let images = new_images(wb, &pres, &mut now)?;
                put_back(wb, sheet, index, &was, &now, images)?;
                let t = turn_of(&now);
                let at = shape_xml::frame(&now).and_then(|x| read_box(x, ["off", "ext"]));
                let before = shape_xml::frame(&was).and_then(|x| read_box(x, ["off", "ext"]));
                let g = wb.sheets[sheet]
                    .shape_groups
                    .get_mut(index)
                    .ok_or_else(|| bad("no such object"))?;
                if let Some(r) = at.filter(|_| at != before || t != turn_of(&was)) {
                    place_frame(g, t.rot, &geom, r);
                }
            }
            Ok(json!({ "result": answer, "changed": true }))
        })
    }

    /// Runs `command` on the first slide of `pres`, its `count` objects selected.
    fn on_slide(
        &mut self,
        pres: Presentation,
        count: usize,
        command: &Value,
        math: &mut Option<(Option<CaretState>, bool)>,
    ) -> Result<(Presentation, Value)> {
        let mut e = Engine::new();
        // Text effects and boxes that fit their text are measured with the sheet's fonts.
        std::mem::swap(&mut e.fonts, &mut self.fonts);
        let ids: Vec<u32> = (0u32..).take(count).map(|n| FIRST_ID + n).collect();
        let done = e
            .load_presentation(pres, "shapes.pptx")
            .and_then(|_| e.slide_command_json(&json!({ "cmd": "select", "ids": ids }).to_string()))
            .and_then(|_| {
                if let Some((caret, latex)) = math {
                    e.place_math(FIRST_ID, caret.as_ref(), *latex);
                }
                e.slide_command_json(&command.to_string())
            });
        if let Some((caret, _)) = math {
            *caret = e.math_state();
        }
        std::mem::swap(&mut e.fonts, &mut self.fonts);
        let answer = serde_json::from_str(&done?).unwrap_or_default();
        Ok((e.pres.take().ok_or(EngineError::NoDocument)?, answer))
    }
}

/// Pictures of `el` the workbook does not have, under the names they get there.
fn new_images(
    wb: &Workbook,
    pres: &Presentation,
    el: &mut XmlElement,
) -> Result<Vec<(String, Vec<u8>)>> {
    let mut images: Vec<(String, Vec<u8>)> = Vec::new();
    let mut failed = None;
    walk(el, &mut |e| {
        for (k, part) in &mut e.attrs {
            if k != "r:embed" || image_bytes(wb, part).is_some() {
                continue;
            }
            let Some(data) = pres.part_data(part) else {
                continue;
            };
            if let Some((name, _)) = images.iter().find(|(_, b)| b == data) {
                part.clone_from(name);
                continue;
            }
            match image_name(wb, part, data) {
                Ok(mut name) => {
                    // Two new ones do not get the same free name.
                    while images.iter().any(|(n, _)| *n == name) {
                        let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "png"));
                        name = format!("{stem}_1.{ext}");
                    }
                    images.push((name.clone(), data.to_vec()));
                    *part = name;
                }
                Err(e) => failed = Some(e),
            }
        }
    });
    failed.map_or(Ok(images), Err)
}

/// The properties of a shape and of those in it, without places and turns.
fn look(obj: &XmlElement) -> Vec<String> {
    let mut out = Vec::new();
    for e in shape_xml::elements(obj) {
        match local(&e.name) {
            "sp" | "grpSp" => out.extend(look(e)),
            "spPr" => out.extend(
                shape_xml::elements(e)
                    .filter(|p| local(&p.name) != "xfrm")
                    .map(shape_xml::to_text),
            ),
            "style" | "txBody" => out.push(shape_xml::to_text(e)),
            _ => {}
        }
    }
    out
}

/// Writes object `index`, in the drawing part too when it is there.
fn put_back(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    was: &XmlElement,
    now: &XmlElement,
    images: Vec<(String, Vec<u8>)>,
) -> Result<()> {
    let missing = || bad("no such object");
    let g = wb.sheets[sheet]
        .shape_groups
        .get(index)
        .ok_or_else(missing)?
        .clone();
    let mut xml = shape_xml::to_text(now);
    if bo_xlsx::ink::part_of(&xml).is_some() && look(was) != look(now) {
        // Strokes have no fill, outline or effect of a shape: with one the ink becomes a shape.
        xml = bo_xlsx::ink::as_shapes(&xml);
    }
    if g.in_file && images.is_empty() {
        let kept = bo_xlsx::group::edit_object(wb, sheet, index, &|x| {
            if x == g.grp_sp {
                return Some(xml.clone());
            }
            let mut file = shape_xml::parse(x)?;
            merge(&mut file, was, now)?;
            Some(shape_xml::to_text(&file))
        });
        if kept {
            return Ok(());
        }
    }
    // Written anew in its place: one with a picture the drawing part has no relationship to.
    let mut new = g.clone();
    new.grp_sp = xml;
    if g.in_file {
        if !bo_xlsx::group::take_shape(wb, sheet, index) {
            return Err(missing());
        }
        new.in_file = false;
        new.shape_id = None;
        new.key = new_key(wb);
        let key = new.key.clone();
        let ws = &mut wb.sheets[sheet];
        ws.shape_groups.insert(index, new);
        bo_xlsx::group::link_charts(ws, &key);
    } else {
        *wb.sheets[sheet]
            .shape_groups
            .get_mut(index)
            .ok_or_else(missing)? = new;
    }
    let g = &mut wb.sheets[sheet].shape_groups[index];
    g.images.extend(images);
    Ok(())
}
