//! Drawing canvases ([MS-ODRAWXML] wordprocessingCanvas, CORE-INK-001): a `w:drawing` whose
//! `a:graphicData` holds a `wpc:wpc` with shapes, pictures, groups and ink (`w14:contentPart`)
//! that move and are saved together.
//!
//! In the document model a canvas is a shape group (see the `group` module) whose tree is marked
//! as one, and which may be empty; ink is a `dsp:contentPart` node of it naming its InkML part
//! ([`bo_model::ink`]). A canvas keeps no scale of its own: what it holds is written at the size
//! it is shown at.

use crate::group::{
    child_space, drawing_xml, group_shapes, group_xfrm, is_node, kid, pair, w_node, xfrm_of,
    xml_of, R_NS,
};
use bo_model::slide::{XmlElement, XmlNode};
use bo_model::Image;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// `a:graphicData@uri` ([MS-ODRAWXML] wordprocessingCanvas).
pub(crate) const WPC_NS: &str =
    "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const V_NS: &str = "urn:schemas-microsoft-com:vml";
/// Attribute of the root of a canvas's tree, which is never a part of a file.
const MARK: &str = "canvas";

/// Ink on a canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasInk {
    /// Its number among the ink of the canvas.
    pub index: usize,
    /// The InkML part.
    pub part: String,
    /// Left, top, width and height of its unturned frame in the space of the canvas.
    pub rect: [i64; 4],
    /// 60 000ths of a degree (§20.1.10.3 ST_Angle).
    pub rotation: i32,
}

/// Something put on a canvas.
#[derive(Debug, Clone)]
pub enum CanvasItem {
    /// Ink (its `index` is not used).
    Ink(CanvasInk),
    /// A shape or picture with its left and top in the space of the canvas.
    Object(Box<Image>, (i64, i64)),
}

/// The tree of an empty canvas of `size` EMU.
#[must_use]
pub fn empty_canvas(size: (i64, i64)) -> Vec<u8> {
    marked(&group_xfrm((0, 0), size, size), "")
}

pub(crate) fn marked(gr_pr: &str, body: &str) -> Vec<u8> {
    drawing_xml(gr_pr, body)
        .replacen("<dsp:drawing ", &format!("<dsp:drawing {MARK}=\"1\" "), 1)
        .into_bytes()
}

fn root(tree: &[u8]) -> Option<XmlElement> {
    bo_drawingml::dom::parse(tree, "/canvas.xml").ok()
}

/// Is the tree of a shape group that of a canvas?
#[must_use]
pub fn is_canvas(tree: &[u8]) -> bool {
    let head = &tree[..tree.len().min(600)];
    let mark = format!("<dsp:drawing {MARK}=");
    head.windows(mark.len()).any(|w| w == mark.as_bytes())
}

/// Width and height of the space of a group or canvas.
#[must_use]
pub fn canvas_space(tree: &[u8]) -> Option<(i64, i64)> {
    child_space(kid(&root(tree)?, "spTree")?)
}

fn ink_of(el: &XmlElement, index: usize) -> Option<CanvasInk> {
    let x = xfrm_of(el)?;
    let (left, top) = pair(kid(x, "off"), "x", "y")?;
    let (w, h) = pair(kid(x, "ext"), "cx", "cy")?;
    Some(CanvasInk {
        index,
        part: el.attr("r:id")?.to_owned(),
        rect: [left, top, w, h],
        rotation: x.attr("rot").and_then(|v| v.parse().ok()).unwrap_or(0),
    })
}

/// The ink of a canvas, bottom one first.
#[must_use]
pub fn canvas_ink(tree: &[u8]) -> Vec<CanvasInk> {
    let Some(root) = root(tree) else {
        return Vec::new();
    };
    let Some(tree) = kid(&root, "spTree") else {
        return Vec::new();
    };
    tree.elements()
        .filter(|c| c.local() == "contentPart")
        .enumerate()
        .filter_map(|(i, el)| ink_of(el, i))
        .collect()
}

pub(crate) fn turn(rotation: i32) -> String {
    if rotation == 0 {
        String::new()
    } else {
        format!(" rot=\"{rotation}\"")
    }
}

/// The node of ink in a tree.
pub(crate) fn ink_node(ink: &CanvasInk) -> String {
    let [x, y, w, h] = ink.rect;
    format!(
        "<dsp:contentPart xmlns:r=\"{R_NS}\" r:id=\"{}\"><dsp:xfrm{}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{}\" cy=\"{}\"/></dsp:xfrm></dsp:contentPart>",
        crate::group::esc(&ink.part),
        turn(ink.rotation),
        w.max(1),
        h.max(1)
    )
}

fn item_xml(item: &CanvasItem) -> Option<String> {
    match item {
        CanvasItem::Ink(i) => Some(ink_node(i)),
        CanvasItem::Object(img, at) => {
            let one = group_shapes(&[(img.as_ref().clone(), *at)], (1, 1), &|_| None)?;
            let root = root(&one)?;
            let tree = kid(&root, "spTree")?;
            Some(tree.elements().filter(|c| is_node(c)).map(xml_of).collect())
        }
    }
}

/// A canvas with other things in the place of some of its ink (by [`CanvasInk::index`]; nothing
/// takes it out) and `add` on top. `None` when something has no place on a canvas.
#[must_use]
pub fn edit_canvas(
    tree: &[u8],
    replace: &BTreeMap<usize, Vec<CanvasItem>>,
    add: &[CanvasItem],
) -> Option<Vec<u8>> {
    let root = root(tree)?;
    let sp = kid(&root, "spTree")?;
    let mut body = String::new();
    let mut n = 0;
    for el in sp.elements().filter(|c| is_node(c)) {
        if el.local() == "contentPart" {
            let to = replace.get(&n);
            n += 1;
            if let Some(items) = to {
                for i in items {
                    body.push_str(&item_xml(i)?);
                }
                continue;
            }
        }
        body.push_str(&xml_of(el));
    }
    for i in add {
        body.push_str(&item_xml(i)?);
    }
    Some(marked(&xml_of(kid(sp, "grpSpPr")?), &body))
}

/// The tree of a canvas without its ink: for what draws or writes the shapes only. `None`: it
/// holds no ink.
#[must_use]
pub fn canvas_without_ink(tree: &[u8]) -> Option<Vec<u8>> {
    let all: BTreeMap<_, _> = canvas_ink(tree)
        .into_iter()
        .map(|i| (i.index, Vec::new()))
        .collect();
    if all.is_empty() {
        return None;
    }
    edit_canvas(tree, &all, &[])
}

/// Scale the frame (§20.1.7.6 xfrm `off`, `ext`) of a node of a tree.
fn scale(el: &mut XmlElement, k: (f64, f64)) {
    for c in &mut el.children {
        let XmlNode::Element(e) = c else { continue };
        match e.local() {
            "off" | "ext" if el.name.ends_with("xfrm") => {
                for (name, v) in &mut e.attrs {
                    let k = if name.ends_with('x') { k.0 } else { k.1 };
                    if let Ok(n) = v.parse::<i64>() {
                        *v = ((n as f64 * k).round() as i64).to_string();
                    }
                }
            }
            "spPr" | "grpSpPr" | "xfrm" => scale(e, k),
            _ => {}
        }
    }
}

/// The nodes of canvas `tree` at the size (`cx`, `cy`) it is shown at.
fn shown(tree: &[u8], (cx, cy): (i64, i64)) -> Option<Vec<XmlElement>> {
    let root = root(tree)?;
    let sp = kid(&root, "spTree")?;
    let (w, h) = child_space(sp).unwrap_or((cx, cy));
    let k = (cx as f64 / w as f64, cy as f64 / h as f64);
    Some(
        sp.elements()
            .filter(|c| is_node(c))
            .map(|c| {
                let mut c = c.clone();
                if w != cx || h != cy {
                    scale(&mut c, k);
                }
                c
            })
            .collect(),
    )
}

/// The `a:graphic` holding the `wpc:wpc` of canvas `tree` in a frame of `size` EMU; `id` and
/// `blip` as for [`crate::group::group_graphic`], `blip` also giving the ids of ink parts, whose
/// InkML `part` gives.
pub(crate) fn canvas_graphic(
    tree: &[u8],
    size: (i64, i64),
    id: &mut u32,
    blip: &mut dyn FnMut(&str) -> Option<String>,
    part: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<String> {
    let mut out = format!(
        "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{WPC_NS}\"><wpc:wpc xmlns:wpc=\"{WPC_NS}\" xmlns:wpg=\"{}\" xmlns:wps=\"{}\"><wpc:bg/><wpc:whole/>",
        crate::group::WPG_NS,
        crate::shape::WPS_NS
    );
    for c in shown(tree, size)? {
        if c.local() == "contentPart" {
            let Some(i) = ink_of(&c, 0) else { continue };
            if let (Some(rid), Some(ink)) = (blip(&i.part), part(&i.part)) {
                out.push_str(&crate::ink::ink_node(*id, &rid, &i, &ink));
                *id += 1;
            }
            continue;
        }
        let xml = w_node(&c, id, blip);
        // [MS-ODRAWXML] wordprocessingCanvas: a group on a canvas is a `wpg:wgp`.
        if c.local() == "grpSp" {
            let inner = xml
                .strip_prefix("<wpg:grpSp>")
                .and_then(|x| x.strip_suffix("</wpg:grpSp>"))?;
            let _ = write!(out, "<wpg:wgp>{inner}</wpg:wgp>");
        } else {
            out.push_str(&xml);
        }
    }
    out.push_str("</wpc:wpc></a:graphicData></a:graphic>");
    Some(out)
}

/// The canvas frame in its choice (ECMA-376 Part 3, §10.2.1); for consumers without canvases
/// the ink as a `v:group` (Part 4, §19.1.2.7) in the place `place`. `part` gives InkML.
pub(crate) fn alternate(
    frame: &str,
    tree: &[u8],
    size: (i64, i64),
    id: u32,
    place: &str,
    part: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> String {
    let (cx, cy) = (size.0.max(1), size.1.max(1));
    let mut inner = String::new();
    for (n, el) in shown(tree, (cx, cy))
        .unwrap_or_default()
        .iter()
        .filter(|e| e.local() == "contentPart")
        .enumerate()
    {
        let Some(shape) = ink_of(el, n).and_then(|i| {
            let [x, y, w, h] = i.rect;
            // Hundredths of a point, as the group's space below.
            let u = |v: i64| v / 127;
            let mut at = format!(
                "position:absolute;left:{};top:{};width:{};height:{}",
                u(x),
                u(y),
                u(w).max(1),
                u(h).max(1)
            );
            if i.rotation != 0 {
                let _ = write!(at, ";rotation:{}", f64::from(i.rotation) / 60_000.0);
            }
            crate::ink::vml_shape(
                &part(&i.part)?,
                (w, h),
                &format!("BlueOfficeInk{id}_{n}"),
                &at,
            )
        }) else {
            continue;
        };
        inner.push_str(&shape);
    }
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:wpc=\"{WPC_NS}\" Requires=\"wpc\">{frame}</mc:Choice><mc:Fallback><w:pict xmlns:v=\"{V_NS}\"><v:group id=\"BlueOfficeCanvas{id}\" style=\"{place}\" coordsize=\"{},{}\">{inner}</v:group></w:pict></mc:Fallback></mc:AlternateContent>",
        (cx / 127).max(1),
        (cy / 127).max(1)
    )
}

/// Does a canvas have a background or outline that is drawn ([MS-ODRAWXML] `bg`, `whole`)?
fn painted(el: &XmlElement) -> bool {
    el.elements().any(|c| match c.local() {
        "noFill" => false,
        "ln" => c
            .elements()
            .any(|f| matches!(f.local(), "solidFill" | "gradFill" | "pattFill")),
        "effectLst" | "effectDag" => c.elements().next().is_some(),
        _ => true,
    })
}

/// The nodes of a `wpc:wpc` that make a canvas: `None` when it shows something the model does
/// not hold (a background, an outline).
pub(crate) fn nodes(wpc: &XmlElement) -> Option<Vec<&XmlElement>> {
    let mut out = Vec::new();
    for c in wpc.elements() {
        match c.local() {
            "bg" | "whole" if painted(c) => return None,
            "bg" | "whole" | "extLst" => {}
            _ => out.push(c),
        }
    }
    Some(out)
}
