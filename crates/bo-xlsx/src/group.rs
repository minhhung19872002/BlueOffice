//! Groups of shapes in sheet drawings (CORE-SMART-004 "Convert to shapes"): an `xdr:grpSp`
//! (ECMA-376 Part 1, §20.5.2.17) in a two-cell anchor (§20.5.2.33) holding `xdr:sp` shapes
//! (§20.5.2.29: `nvSpPr`, `spPr`, `style`, `txBody`) and nested groups. Shape properties and text
//! bodies are DrawingML (§20.1, §21.1.2), as in a diagram's drawing part.
//!
//! In the model a group is its `xdr:grpSp` element as text
//! ([`bo_model::sheet::SheetShapeGroup::grp_sp`]) whose pictures name their image part. Groups,
//! pictures (§20.5.2.25), shapes and connectors (§20.5.2.13) are read from the sheet drawing and
//! stay there as read, only their anchor follows the model; a new group is written as a new
//! anchor with image relationships of the drawing part.

use crate::camera;
use crate::chart::{anchor_cell, parse_dom, Node};
use crate::draw_order;
use crate::equation;
use crate::ink;
use crate::shape_link;
use bo_model::sheet::{ChartInGroup, ControlPlacement, SheetShapeGroup, Workbook, Worksheet};
use bo_opc::xml::escape;
use bo_opc::{resolve_target, Package, Relationship, TargetMode};
use std::borrow::Cow;
use std::fmt::Write as _;

const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL_IMAGE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// Elements whose children are in the spreadsheet drawing namespace; everything deeper is
/// DrawingML (`a:`).
fn xdr_parent(name: &str) -> bool {
    matches!(
        name,
        "grpSp" | "sp" | "pic" | "cxnSp" | "nvSpPr" | "nvGrpSpPr" | "nvPicPr" | "nvCxnSpPr"
    )
}

const C_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

/// The `c:chart@r:id` (§21.2.2.29) of a §20.5.2.16 `graphicFrame`; `None`: it holds another
/// object.
fn chart_id(frame: &Node) -> Option<&str> {
    let data = frame.path(&["graphic", "graphicData"])?;
    (data.attr("uri") == Some(C_NS)).then(|| data.child("chart")?.attr("id"))?
}

/// A chart in a group (§20.5.2.16 graphicFrame): `id` is what its `c:chart@r:id` reads, `frame`
/// its `xdr:xfrm` with what is in it, `props` the attributes of its `cNvPr` (§20.5.2.8).
#[must_use]
pub fn chart_frame(id: &str, props: &[(&str, &str)], frame: &str) -> String {
    let mut out = "<xdr:graphicFrame macro=\"\"><xdr:nvGraphicFramePr><xdr:cNvPr".to_owned();
    for (k, v) in props {
        let _ = write!(out, " {k}=\"{}\"", escape(v));
    }
    let _ = write!(
        out,
        "/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>{frame}<a:graphic><a:graphicData uri=\"{C_NS}\"><c:chart xmlns:c=\"{C_NS}\" xmlns:r=\"{R_NS}\" r:id=\"{}\"/></a:graphicData></a:graphic></xdr:graphicFrame>",
        escape(id)
    );
    out
}

/// [`chart_frame`] of the frame `n` of a file; `false`: no chart that is known here.
fn write_chart(n: &Node, part: &dyn Fn(&str) -> Option<String>, out: &mut String) -> bool {
    let props = n.path(&["nvGraphicFramePr", "cNvPr"]);
    let (Some(id), Some(x), Some(props)) = (chart_id(n).and_then(part), n.child("xfrm"), props)
    else {
        return false;
    };
    let mut frame = "<xdr:xfrm>".to_owned();
    for c in &x.children {
        if !write(c, false, part, &mut frame) {
            return false;
        }
    }
    frame.push_str("</xdr:xfrm>");
    let props: Vec<(&str, &str)> = (props.attrs.iter())
        .filter(|(k, _)| !k.starts_with("xmlns"))
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    out.push_str(&chart_frame(&id, &props, &frame));
    true
}

/// The charts in the group `grp_sp`: what their `c:chart@r:id` reads and their boxes (left, top,
/// width, height) as parts of the group's box.
#[must_use]
pub fn charts_in(grp_sp: &str) -> Vec<(String, [f64; 4])> {
    fn walk(grp: &Node, [x, y, w, h]: [f64; 4], out: &mut Vec<(String, [f64; 4])>) {
        #[allow(clippy::cast_precision_loss)]
        let pair = |n: Option<&Node>, a: &str, b: &str| {
            let v = |k: &str| n?.attr(k)?.trim().parse::<i64>().ok().map(|v| v as f64);
            Some((v(a)?, v(b)?))
        };
        let Some(space) = grp.path(&["grpSpPr", "xfrm"]) else {
            return;
        };
        // §20.1.7.2 chOff, §20.1.7.1 chExt: the space the children are placed in.
        let first = |a: &str, b: &str| space.child(a).or_else(|| space.child(b));
        let off = pair(first("chOff", "off"), "x", "y");
        let ext = pair(first("chExt", "ext"), "cx", "cy");
        let (Some((ox, oy)), Some((ow, oh))) = (off, ext) else {
            return;
        };
        let part = |v: f64, of: f64| if of > 0.0 { v / of } else { 0.0 };
        for c in &grp.children {
            let xfrm = match c.name.as_str() {
                "graphicFrame" => c.child("xfrm"),
                "grpSp" => c.path(&["grpSpPr", "xfrm"]),
                _ => None,
            };
            let at = pair(xfrm.and_then(|n| n.child("off")), "x", "y");
            let size = pair(xfrm.and_then(|n| n.child("ext")), "cx", "cy");
            let (Some((cx, cy)), Some((cw, ch))) = (at, size) else {
                continue;
            };
            let r = [
                x + part(cx - ox, ow) * w,
                y + part(cy - oy, oh) * h,
                part(cw, ow) * w,
                part(ch, oh) * h,
            ];
            if c.name == "grpSp" {
                walk(c, r, out);
            } else if let Some(id) = chart_id(c) {
                out.push((id.to_owned(), r));
            }
        }
    }
    let mut out = Vec::new();
    if grp_sp.contains("<c:chart ") {
        if let Some(n) = parse_dom(grp_sp.as_bytes(), "drawing") {
            walk(&n, [0.0, 0.0, 1.0, 1.0], &mut out);
        }
    }
    out
}

/// What the `c:chart@r:id` of the frame `xml` ([`chart_frame`]) reads.
#[must_use]
pub fn frame_chart(xml: &str) -> Option<String> {
    let n = parse_dom(xml.as_bytes(), "drawing")?;
    chart_id(&n).map(str::to_owned)
}

/// Tie the charts of `ws` that the group with `key` shows to it, where it has them.
pub fn link_charts(ws: &mut Worksheet, key: &str) {
    let Some(g) = ws.shape_groups.iter().find(|g| g.key == key) else {
        return;
    };
    for (id, rect) in charts_in(&g.grp_sp) {
        let own = |c: &bo_model::sheet::Chart| match &c.in_group {
            Some(g) => g.id == id,
            None => c.part == id,
        };
        if let Some(c) = ws.charts.iter_mut().find(|c| own(c)) {
            c.in_group = Some(ChartInGroup {
                key: key.to_owned(),
                id,
                rect,
            });
        }
    }
}

/// Serialize `n` (an element of an `xdr:grpSp`, itself in the `xdr` namespace when `xdr`);
/// `false` when it holds something that is not drawn from here (a graphic frame of something
/// other than a chart, alternate content). Extensions (`extLst`) are left out, the file keeps them,
/// but for the link of a picture to cells ([`camera`]).
fn write(n: &Node, xdr: bool, blip: &dyn Fn(&str) -> Option<String>, out: &mut String) -> bool {
    if xdr {
        match n.name.as_str() {
            "graphicFrame" => return write_chart(n, blip, out),
            "grpSp" => {
                if n.children.iter().any(|c| {
                    !matches!(
                        c.name.as_str(),
                        "nvGrpSpPr"
                            | "grpSpPr"
                            | "sp"
                            | "grpSp"
                            | "pic"
                            | "cxnSp"
                            | "graphicFrame"
                            | "extLst"
                    )
                }) {
                    return false;
                }
            }
            _ if n.child("AlternateContent").is_some() => return false,
            _ => {}
        }
    }
    if !xdr && equation::is_zone(n) {
        return equation::write_zone(n, &|c, out| write(c, false, blip, out), out);
    }
    let prefix = if xdr { "xdr" } else { "a" };
    let _ = write!(out, "<{prefix}:{}", n.name);
    for (k, v) in &n.attrs {
        if k == "xmlns" || k.starts_with("xmlns:") {
            continue;
        }
        // §20.1.8.13 blip: the picture is named by its image part.
        if n.name == "blip" && (k == "r:embed" || k == "r:link") {
            if let Some(part) = blip(v) {
                let _ = write!(out, " {k}=\"{}\"", escape(&part));
            }
            continue;
        }
        // §21.1.2.3.5 hlinkClick: the link says where it goes.
        if shape_link::is_link(&n.name) && k == "r:id" {
            let to = blip(v).unwrap_or_default();
            let _ = write!(out, " r:id=\"{}\"", escape(&to));
            continue;
        }
        let _ = write!(out, " {k}=\"{}\"", escape(v));
    }
    if n.children.is_empty() && n.text.is_empty() {
        out.push_str("/>");
        return true;
    }
    out.push('>');
    if n.children.is_empty() {
        out.push_str(&escape(&n.text));
    }
    let inner = xdr && xdr_parent(&n.name);
    for c in n.children.iter().filter(|c| c.name != "extLst") {
        if !write(c, inner, blip, out) {
            return false;
        }
    }
    if n.name == "cNvPicPr" {
        // The link of a picture to cells is part of what it shows.
        if let Some(r) = camera::range(n) {
            out.push_str(&camera::extension(r));
        }
    }
    let _ = write!(out, "</{prefix}:{}>", n.name);
    true
}

/// The markers and size of `anchor` in the form of the model.
fn read_anchor(anchor: &Node, g: &mut SheetShapeGroup) {
    let num = |n: Option<&Node>, name: &str| -> i64 {
        n.and_then(|n| n.child(name))
            .and_then(|c| c.text.trim().parse().ok())
            .unwrap_or(0)
    };
    let pair = |n: Option<&Node>, a: &str, b: &str| -> Option<(i64, i64)> {
        let n = n?;
        Some((
            n.attr(a)?.trim().parse().ok()?,
            n.attr(b)?.trim().parse().ok()?,
        ))
    };
    let (from, to) = (anchor.child("from"), anchor.child("to"));
    g.from = from.map(anchor_cell).unwrap_or_default();
    g.from_off = (num(from, "colOff"), num(from, "rowOff"));
    g.to = to.map(anchor_cell);
    g.to_off = (num(to, "colOff"), num(to, "rowOff"));
    let size = || pair(anchor.child("ext"), "cx", "cy");
    g.placement = match anchor.name.as_str() {
        // §20.5.2.24 oneCellAnchor.
        "oneCellAnchor" => {
            g.ext = size();
            ControlPlacement::Move
        }
        // §20.5.2.1 absoluteAnchor.
        "absoluteAnchor" => {
            g.ext = size();
            g.from_off = pair(anchor.child("pos"), "x", "y").unwrap_or_default();
            ControlPlacement::Fixed
        }
        // §20.5.2.33 twoCellAnchor@editAs, §20.5.3.2 ST_EditAs.
        _ => match anchor.attr("editAs") {
            Some("oneCell") => ControlPlacement::Move,
            Some("absolute") => ControlPlacement::Fixed,
            _ => ControlPlacement::MoveAndSize,
        },
    };
}

/// The object of an anchor drawn from here: a group, a shape, a picture or a connector.
fn object(anchor: &Node) -> Option<&Node> {
    anchor
        .children
        .iter()
        .find(|c| matches!(c.name.as_str(), "grpSp" | "sp" | "pic" | "cxnSp"))
        .or_else(|| equation::object(anchor))
}

/// Whether the object is hidden (`cNvPr@hidden`, §20.5.2.8).
fn is_hidden(object: &Node) -> bool {
    object
        .children
        .iter()
        .find_map(|c| c.child("cNvPr"))
        .and_then(|c| c.attr("hidden"))
        .is_some_and(|v| matches!(v.trim(), "1" | "true"))
}

/// The groups, shapes, pictures and connectors in the drawing of a worksheet; an object with a
/// part that is not drawn from here stays opaque.
pub(crate) fn read_groups(
    pkg: &Package,
    sheet_part: &str,
    rels: &[Relationship],
) -> Vec<SheetShapeGroup> {
    let mut out = Vec::new();
    for rel in rels {
        if rel.mode != TargetMode::Internal || !rel.rel_type.ends_with("/drawing") {
            continue;
        }
        let drawing = resolve_target(sheet_part, &rel.target);
        let Some(dom) = pkg
            .part(&drawing)
            .and_then(|p| parse_dom(&p.data, &drawing))
        else {
            continue;
        };
        let drels = pkg.relationships(&drawing).unwrap_or_default();
        let blip = |id: &str| {
            if let Some(to) = (drels.iter())
                .find(|r| r.id == id)
                .and_then(shape_link::target_of)
            {
                return Some(to);
            }
            drels
                .iter()
                .find(|r| r.id == id && r.mode == TargetMode::Internal)
                .map(|r| resolve_target(&drawing, &r.target))
                .filter(|p| pkg.part(p).is_some())
        };
        for (i, anchor) in dom.children.iter().enumerate() {
            let anchor = camera::anchor(anchor);
            let (xml, hidden) = if let Some(cp) = ink::content_part(anchor) {
                let part = ink::rid(cp).and_then(blip);
                let drawn = part.and_then(|p| ink::read(cp, &p, &pkg.part(&p)?.data));
                let Some(xml) = drawn else {
                    continue;
                };
                (xml, ink::is_hidden(cp))
            } else {
                let Some(grp) = object(anchor) else {
                    continue;
                };
                let mut xml = String::new();
                if !write(grp, true, &blip, &mut xml) {
                    continue;
                }
                (xml, is_hidden(grp))
            };
            let mut g = SheetShapeGroup {
                hidden,
                // Unique in the workbook: the drawing part and the anchor's place in it.
                key: format!("{drawing}#group{i}"),
                grp_sp: xml,
                images: Vec::new(),
                in_file: true,
                ..Default::default()
            };
            read_anchor(anchor, &mut g);
            out.push(g);
        }
    }
    out
}

/// The drawing part `data` with the anchors of its groups, shapes and pictures where the model
/// has them; `None` when they are there. Only the markers, place and size are rewritten, and the
/// range of a linked picture.
pub(crate) fn synced(data: &[u8], part: &str, ws: &Worksheet) -> Option<Vec<u8>> {
    if !ws.shape_groups.iter().any(|g| g.in_file) {
        return None;
    }
    let text = std::str::from_utf8(data).ok()?;
    let dom = parse_dom(data, part)?;
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let list = draw_order::anchors(data)?;
    let shapes = draw_order::shapes_of(&list, ws);
    for ((a, node), shape) in list.iter().zip(&dom.children).zip(shapes) {
        let Some(g) = shape.and_then(|i| ws.shape_groups.get(i)) else {
            continue;
        };
        let node = camera::anchor(node);
        let mut was = SheetShapeGroup::default();
        read_anchor(node, &mut was);
        let moved = (was.from, was.from_off, was.to, was.to_off, was.ext)
            != (g.from, g.from_off, g.to, g.to_off, g.ext);
        // The cells a linked picture shows moved.
        let range = camera::range_in(&g.grp_sp).filter(|r| camera::range(node) != Some(r.as_str()));
        if !moved && range.is_none() {
            continue;
        }
        let mut anchor = text[a.start..a.end].to_owned();
        if moved {
            anchor = with_anchor(&anchor, g);
        }
        if let Some(new) = range.and_then(|r| camera::with_range(&anchor, &r)) {
            anchor = new;
        }
        out.push_str(&text[done..a.start]);
        out.push_str(&anchor);
        done = a.end;
    }
    (done > 0).then(|| {
        out.push_str(&text[done..]);
        out.into_bytes()
    })
}

/// The anchor element `anchor` with the markers, place and size of `g`.
fn with_anchor(anchor: &str, g: &SheetShapeGroup) -> String {
    // The anchor itself: alternate content may be around it.
    let name = anchor
        .split('<')
        .map(|t| t.split(|c: char| c.is_whitespace() || c == '>').next())
        .find_map(|n| n.filter(|n| n.ends_with("Anchor")))
        .unwrap_or_default();
    let p = name
        .rsplit_once(':')
        .map_or(String::new(), |(p, _)| format!("{p}:"));
    let mut out = anchor.to_owned();
    let mut put = |tag: &str, with: String| {
        let Some(s) = [' ', '>', '/']
            .iter()
            .filter_map(|c| out.find(&format!("<{p}{tag}{c}")))
            .min()
        else {
            return;
        };
        let close = format!("</{p}{tag}>");
        let open_end = out[s..].find('>').map_or(out.len(), |i| s + i + 1);
        let e = if out[..open_end].ends_with("/>") {
            open_end
        } else {
            out[s..]
                .find(&close)
                .map_or(open_end, |i| s + i + close.len())
        };
        out.replace_range(s..e, &with);
    };
    let marker = |tag: &str, c: bo_model::sheet::CellRef, off: (i64, i64)| {
        format!(
            "<{p}{tag}><{p}col>{}</{p}col><{p}colOff>{}</{p}colOff><{p}row>{}</{p}row><{p}rowOff>{}</{p}rowOff></{p}{tag}>",
            c.col, off.0, c.row, off.1
        )
    };
    put("from", marker("from", g.from, g.from_off));
    if let Some(to) = g.to {
        put("to", marker("to", to, g.to_off));
    }
    put(
        "pos",
        format!("<{p}pos x=\"{}\" y=\"{}\"/>", g.from_off.0, g.from_off.1),
    );
    if let Some((cx, cy)) = g.ext {
        put("ext", format!("<{p}ext cx=\"{cx}\" cy=\"{cy}\"/>"));
    }
    out
}

/// Delete group, shape or picture `index` of `sheet`, with its anchor when it is in the file and
/// with the charts in it.
pub fn remove_shape(wb: &mut Workbook, sheet: usize, index: usize) -> bool {
    each_chart(wb, sheet, index, &|wb, i| {
        crate::chart_write::remove_chart(wb, sheet, i)
    }) && take_anchor(wb, sheet, index)
}

/// Take group `index` out of `sheet`; its charts stay in the list, without an anchor and still
/// tied to it, for the group that takes its place.
pub fn take_shape(wb: &mut Workbook, sheet: usize, index: usize) -> bool {
    each_chart(wb, sheet, index, &|wb, i| {
        let Some(c) = crate::chart_write::detach_chart(wb, sheet, i) else {
            return false;
        };
        wb.sheets[sheet].charts.insert(i, c);
        true
    }) && take_anchor(wb, sheet, index)
}

/// Runs `f` on the charts in group `index`, the last one first.
fn each_chart(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    f: &dyn Fn(&mut Workbook, usize) -> bool,
) -> bool {
    let Some(ws) = wb.sheets.get(sheet) else {
        return false;
    };
    let Some(g) = ws.shape_groups.get(index) else {
        return false;
    };
    let own: Vec<usize> = (ws.charts.iter().enumerate())
        .filter(|(_, c)| c.in_group.as_ref().is_some_and(|x| x.key == g.key))
        .map(|(i, _)| i)
        .collect();
    own.into_iter().rev().all(|i| f(wb, i))
}

fn take_anchor(wb: &mut Workbook, sheet: usize, index: usize) -> bool {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return false;
    };
    let Some((in_file, drawn)) =
        (ws.shape_groups.get(index)).map(|g| (g.in_file, ink::part_of(&g.grp_sp).is_some()))
    else {
        return false;
    };
    let mut gone = None;
    let mut parts = ws
        .rels
        .iter()
        .filter(|r| !r.external && r.rel_type.ends_with("/drawing"));
    let removed = !in_file
        || parts.any(|r| {
            let Some(part) = wb.opaque.parts.iter_mut().find(|p| p.name == r.target) else {
                return false;
            };
            let list = draw_order::anchors(&part.data).unwrap_or_default();
            let at = draw_order::shapes_of(&list, ws)
                .iter()
                .position(|s| *s == Some(index));
            let Some(a) = at.and_then(|i| list.get(i)) else {
                return false;
            };
            let cut: Vec<u8> = part.data.drain(a.start..a.end).collect();
            gone = drawn.then(|| (part.name.clone(), cut));
            true
        });
    if removed {
        ws.shape_groups.remove(index);
    }
    if let Some((drawing, anchor)) = gone {
        ink::forget(wb, &drawing, &anchor);
    }
    removed
}

/// Change the element of object `index` of `sheet` with `change`, on the drawn copy and on the
/// original in the drawing part, which has what the copy leaves out (`extLst`) and may use other
/// prefixes. `false`: there is no such object, or `change` refused it.
pub fn edit_object(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    change: &dyn Fn(&str) -> Option<String>,
) -> bool {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return false;
    };
    let Some(g) = ws.shape_groups.get(index) else {
        return false;
    };
    let Some(drawn) = change(&g.grp_sp) else {
        return false;
    };
    if g.in_file && ink::part_of(&g.grp_sp).is_some() {
        // The file has a content part, not the shape that is drawn: it is written anew.
        let mut new = g.clone();
        new.hidden = parse_dom(drawn.as_bytes(), "drawing").is_some_and(|n| is_hidden(&n));
        new.grp_sp = drawn;
        new.in_file = false;
        new.shape_id = None;
        if let Some(name) = ink::part_of(&new.grp_sp) {
            // Taking the anchor out drops the part.
            let part = wb.opaque.parts.iter().find(|p| p.name == name);
            new.images
                .extend(part.map(|p| (name.to_owned(), p.data.clone())));
        }
        let taken = take_anchor(wb, sheet, index);
        if taken {
            wb.sheets[sheet].shape_groups.insert(index, new);
        }
        return taken;
    }
    let edited = !g.in_file
        || ws
            .rels
            .iter()
            .filter(|r| !r.external && r.rel_type.ends_with("/drawing"))
            .any(|r| {
                let Some(part) = wb.opaque.parts.iter_mut().find(|p| p.name == r.target) else {
                    return false;
                };
                let list = draw_order::anchors(&part.data).unwrap_or_default();
                let at = draw_order::shapes_of(&list, ws)
                    .iter()
                    .position(|s| *s == Some(index));
                let Some(a) = at.and_then(|i| list.get(i)) else {
                    return false;
                };
                let Some((start, end)) = object_range(&part.data, a.start, a.end) else {
                    return false;
                };
                let Some(new) = std::str::from_utf8(&part.data[start..end])
                    .ok()
                    .and_then(change)
                else {
                    return false;
                };
                let grown = new.len();
                part.data.splice(start..end, new.into_bytes());
                let limit = a.end - (end - start) + grown;
                equation::follow(&mut part.data, (start, start + grown), limit);
                true
            });
    if edited {
        if let Some(g) = ws.shape_groups.get_mut(index) {
            g.hidden = parse_dom(drawn.as_bytes(), "drawing").is_some_and(|n| is_hidden(&n));
            g.grp_sp = drawn;
        }
    }
    edited
}

/// Where the object of the anchor at `start..end` of a drawing part is.
fn object_range(data: &[u8], start: usize, end: usize) -> Option<(usize, usize)> {
    let text = std::str::from_utf8(data).ok()?;
    let els = crate::xmlpatch::index(data, "drawing")?;
    let anchor = els.iter().position(|e| e.start == start)?;
    // The parent is the anchor, or one in alternate content.
    // An equation stands in alternate content inside its anchor.
    let of = |p: usize| {
        p == anchor
            || (p > anchor && matches!(els[p].local.as_str(), "Choice"))
            || (p > anchor && els[p].local.ends_with("Anchor"))
    };
    let e = els.iter().find(|e| {
        e.parent.is_some_and(of) && matches!(e.local.as_str(), "grpSp" | "sp" | "pic" | "cxnSp")
    })?;
    let e_end = if e.empty {
        e.tag_end
    } else {
        e.inner_end + text[e.inner_end..].find('>')? + 1
    };
    (e_end <= end).then_some((e.start, e_end))
}

/// Groups of `ws` that are not in the file yet.
pub(crate) fn new_groups(ws: &Worksheet) -> Vec<&SheetShapeGroup> {
    ws.shape_groups.iter().filter(|g| !g.in_file).collect()
}

/// Content type of an image part by its extension.
pub(crate) fn image_type(name: &str) -> &'static str {
    if ink::is_ink_name(name) {
        return ink::CONTENT_TYPE;
    }
    match name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("bmp") => "image/bmp",
        Some("emf") => "image/x-emf",
        Some("wmf") => "image/x-wmf",
        _ => "image/png",
    }
}

/// `grp_sp` with every picture fill's part name replaced by a relationship id of the drawing
/// part (`rel`: part name → id) and its `cNvPr@id`s (§20.5.2.8) numbered from `next`.
fn finish(grp_sp: &str, next: &mut u32, rel: &mut dyn FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(grp_sp.len() + 64);
    let mut rest = grp_sp;
    let mut pictures = false;
    loop {
        let embed = rest.find(" r:embed=\"/");
        let id = rest.find("<xdr:cNvPr id=\"");
        match (embed, id) {
            (Some(e), i) if i.is_none_or(|i| e < i) => {
                let start = e + " r:embed=\"".len();
                let end = rest[start..].find('"').map_or(rest.len(), |k| start + k);
                out.push_str(&rest[..start]);
                out.push_str(&rel(&rest[start..end]));
                pictures = true;
                rest = &rest[end..];
            }
            (_, Some(i)) => {
                let start = i + "<xdr:cNvPr id=\"".len();
                let end = rest[start..].find('"').map_or(rest.len(), |k| start + k);
                out.push_str(&rest[..start]);
                let _ = write!(out, "{next}");
                *next += 1;
                rest = &rest[end..];
            }
            _ => break,
        }
    }
    out.push_str(rest);
    if pictures {
        // The relationship namespace may be undeclared in the drawing part.
        if let Some(i) = out.find([' ', '>']) {
            out.insert_str(i, &format!(" xmlns:r=\"{R_NS}\""));
        }
    }
    out
}

/// Add the image relationships of the new groups `groups` to the `.rels` part `rels` of the
/// drawing part `dpath` (`chart_rel`: the relationship of a chart by the key of its group and its
/// id there), push the image parts they add (those `exists` does not know) to
/// `out_parts` and return the new `.rels` bytes and the anchors.
pub(crate) fn append_new(
    rels: Vec<u8>,
    dpath: &str,
    groups: &[&SheetShapeGroup],
    chart_rel: &dyn Fn(&str, &str) -> Option<String>,
    first_shape_id: u32,
    exists: &dyn Fn(&str) -> bool,
    out_parts: &mut Vec<(String, Option<String>, Vec<u8>)>,
) -> (Vec<u8>, String) {
    let mut base = String::from_utf8(rels).unwrap_or_default();
    let mut add = String::new();
    let mut anchors = String::new();
    let mut next = first_shape_id;
    let mut ids: Vec<(String, String)> = Vec::new();
    let mut n = 1;
    for g in groups {
        let mut rel = |part: &str| {
            if let Some((_, id)) = ids.iter().find(|(p, _)| p == part) {
                return id.clone();
            }
            let id = loop {
                let id = format!("rIdP{n}");
                n += 1;
                if !base.contains(&format!("\"{id}\"")) {
                    break id;
                }
            };
            let _ = write!(
                add,
                "<Relationship Id=\"{id}\" Type=\"{}\" Target=\"{}\"/>",
                if ink::is_ink_name(part) {
                    ink::REL_TYPE
                } else {
                    REL_IMAGE
                },
                escape(&crate::write::relative_target(dpath, part))
            );
            ids.push((part.to_owned(), id.clone()));
            id
        };
        // A group holds the shapes of its ink, not the ink.
        let own = if ink::part_of(&g.grp_sp).is_some() {
            Cow::Borrowed(&g.grp_sp)
        } else {
            Cow::Owned(ink::as_shapes(&g.grp_sp))
        };
        let grp = finish(&own, &mut next, &mut rel);
        let mut grp = shape_link::finish(&grp, &mut base);
        for (id, _) in charts_in(&g.grp_sp) {
            let attr = |v: &str| format!(" r:id=\"{}\"", escape(v));
            if let Some(rel) = chart_rel(&g.key, &id) {
                grp = grp.replacen(&attr(&id), &attr(&rel), 1);
            }
        }
        let grp = ink::in_anchor(equation::in_anchor(grp));
        let to = g.to.unwrap_or(bo_model::sheet::CellRef::new(
            g.from.row.saturating_add(10),
            g.from.col.saturating_add(6),
        ));
        // §20.5.3.2 ST_EditAs; `twoCell` is the default.
        let follows = match g.placement {
            ControlPlacement::Move => " editAs=\"oneCell\"",
            ControlPlacement::MoveAndSize => "",
            ControlPlacement::Fixed => " editAs=\"absolute\"",
        };
        let _ = write!(
            anchors,
            "<xdr:twoCellAnchor{follows}><xdr:from><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:from><xdr:to><xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff></xdr:to>{grp}<xdr:clientData/></xdr:twoCellAnchor>",
            g.from.col, g.from_off.0, g.from.row, g.from_off.1, to.col, g.to_off.0, to.row, g.to_off.1
        );
        for (name, bytes) in &g.images {
            // Strokes that became shapes are gone.
            if ink::is_ink_name(name) && ink::part_of(&own) != Some(name.as_str()) {
                continue;
            }
            if !exists(name) && out_parts.iter().all(|(p, _, _)| p != name) {
                out_parts.push((
                    name.clone(),
                    Some(image_type(name).to_owned()),
                    bytes.clone(),
                ));
            }
        }
    }
    if !add.is_empty() {
        base = match base.rfind("</Relationships>") {
            Some(i) => format!("{}{add}{}", &base[..i], &base[i..]),
            None => format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{add}</Relationships>"
            ),
        };
    }
    (base.into_bytes(), anchors)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const GRP: &str = r#"<xdr:grpSp><xdr:nvGrpSpPr><xdr:cNvPr id="1" name="Group 1"/><xdr:cNvGrpSpPr/></xdr:nvGrpSpPr><xdr:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="4000" cy="2000"/><a:chOff x="0" y="0"/><a:chExt cx="4000" cy="2000"/></a:xfrm></xdr:grpSpPr><xdr:sp macro="" textlink=""><xdr:nvSpPr><xdr:cNvPr id="2" name="Shape 2"/><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000" cy="500"/></a:xfrm><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:embed="/xl/media/image4.png"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></xdr:spPr><xdr:txBody><a:bodyPr anchor="ctr"/><a:lstStyle/><a:p><a:r><a:rPr lang="vi-VN" sz="1200"/><a:t>Một &amp; hai</a:t></a:r></a:p></xdr:txBody></xdr:sp></xdr:grpSp>"#;

    // source: ECMA-376 Part 1, §20.5.2.17 grpSp / §20.5.2.29 sp in a §20.5.2.33 twoCellAnchor;
    // §20.5.2.8 cNvPr@id; Part 2 relationships for the picture fill's image.
    #[test]
    fn a_new_group_is_an_anchor_with_image_relationships_and_fresh_ids() {
        let g = SheetShapeGroup {
            from: bo_model::sheet::CellRef::new(2, 1),
            to: Some(bo_model::sheet::CellRef::new(12, 7)),
            key: "/xl/shapegroups/drawing1.xml".into(),
            grp_sp: GRP.into(),
            images: vec![("/xl/media/image4.png".into(), vec![1, 2, 3])],
            in_file: false,
            ..Default::default()
        };
        let mut parts = Vec::new();
        let (rels, anchors) = append_new(
            br#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdP1" Type="t" Target="x"/></Relationships>"#.to_vec(),
            "/xl/drawings/drawing1.xml",
            &[&g, &g],
            &|_, _| None,
            40,
            &|_| false,
            &mut parts,
        );
        let rels = String::from_utf8(rels).unwrap();
        // One relationship for the image both groups show; the id in use is skipped.
        assert_eq!(rels.matches("relationships/image").count(), 1);
        assert!(rels.contains(r#"<Relationship Id="rIdP2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="../media/image4.png"/>"#), "{rels}");
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].1.as_deref(), Some("image/png"));
        assert_eq!(anchors.matches("<xdr:twoCellAnchor ").count(), 2);
        assert!(anchors.contains(
            "<xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row>"
        ));
        assert!(anchors.contains(&format!(
            r#"<xdr:grpSp xmlns:r="{R_NS}"><xdr:nvGrpSpPr><xdr:cNvPr id="40" name="Group 1"/>"#
        )));
        for id in 40..44 {
            assert_eq!(
                anchors.matches(&format!(r#"<xdr:cNvPr id="{id}""#)).count(),
                1
            );
        }
        assert_eq!(anchors.matches(r#"<a:blip r:embed="rIdP2"/>"#).count(), 2);
        // Read back from a drawing part: the same element, the picture by its part name.
        let drawing = format!(
            r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{anchors}</xdr:wsDr>"#
        );
        let dom = parse_dom(drawing.as_bytes(), "/xl/drawings/drawing1.xml").unwrap();
        let grp = dom.children[0].child("grpSp").unwrap();
        let mut back = String::new();
        assert!(write(
            grp,
            true,
            &|id| (id == "rIdP2").then(|| "/xl/media/image4.png".to_owned()),
            &mut back
        ));
        assert_eq!(
            back,
            GRP.replace(r#"id="1""#, r#"id="40""#)
                .replace(r#"id="2""#, r#"id="41""#)
        );
        // A picture or a connector in a group is read; a chart is not drawn from here.
        for (child, read) in [("pic", true), ("cxnSp", true), ("graphicFrame", false)] {
            let xml = format!(
                r#"<xdr:grpSp xmlns:xdr="x"><xdr:nvGrpSpPr/><xdr:grpSpPr/><xdr:{child}/></xdr:grpSp>"#
            );
            let group = parse_dom(xml.as_bytes(), "/d").unwrap();
            assert_eq!(write(&group, true, &|_| None, &mut String::new()), read);
        }
    }

    // Files of other software repeat `cNvPr@id` (§20.5.2.8): the objects are told apart.
    #[test]
    fn objects_with_the_same_id_are_told_apart() {
        use bo_model::sheet::{CellRef, OpaquePart, OpaqueRel};
        let anchor = |name: &str, col: u32| {
            format!(
                r#"<xdr:oneCellAnchor><xdr:from><xdr:col>{col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>0</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:ext cx="9" cy="9"/><xdr:sp><xdr:nvSpPr><xdr:cNvPr id="1" name="{name}"/></xdr:nvSpPr></xdr:sp><xdr:clientData/></xdr:oneCellAnchor>"#
            )
        };
        let mut wb = Workbook::new();
        let part = "/xl/drawings/drawing1.xml";
        wb.sheets[0].rels.push(OpaqueRel {
            id: "rId1".into(),
            rel_type: "http://x/drawing".into(),
            target: part.into(),
            external: false,
        });
        wb.opaque.parts.push(OpaquePart {
            name: part.into(),
            content_type: None,
            data: format!(
                r#"<xdr:wsDr xmlns:xdr="x">{}{}{}</xdr:wsDr>"#,
                anchor("A", 0),
                anchor("B", 1),
                anchor("C", 2)
            )
            .into_bytes(),
        });
        let shape = |col| SheetShapeGroup {
            from: CellRef::new(0, col),
            ext: Some((9, 9)),
            placement: ControlPlacement::Move,
            shape_id: Some(1),
            in_file: true,
            ..Default::default()
        };
        wb.sheets[0].shape_groups = vec![shape(0), shape(1), shape(2)];
        assert!(synced(&wb.opaque.parts[0].data, part, &wb.sheets[0]).is_none());
        assert!(remove_shape(&mut wb, 0, 1));
        assert!(!remove_shape(&mut wb, 0, 2));
        wb.sheets[0].shape_groups[1].from = CellRef::new(7, 5);
        let out = synced(&wb.opaque.parts[0].data, part, &wb.sheets[0]).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(!out.contains(r#"name="B""#));
        assert!(out.contains(&anchor("A", 0)));
        assert!(out.contains(&anchor("C", 5).replace("<xdr:row>0<", "<xdr:row>7<")));
    }
}
