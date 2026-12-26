//! The boxes of cell notes in the sheet's VML drawing (ECMA-376 Part 4, §19.4.2.12
//! `ClientData`, `ObjectType="Note"`). A box is patched only where the model differs from the
//! file, so that the look an untouched note has in the file stays byte for byte.

use std::collections::HashSet;
use std::fmt::Write as _;

use bo_model::sheet::{
    CellRef, Comment, ControlAnchor, ControlPlacement, NoteBox, OpaqueRel, RawXml, Worksheet,
};
use bo_opc::{Relationship, TargetMode};

use crate::formctl::{
    attr_of, set_attr, tags, vml_anchor, vml_shapes, TagKind, VmlShape, WriteCtx, CT_VML, REL_VML,
};

const SHAPETYPE_202: &str = "<v:shapetype id=\"_x0000_t202\" coordsize=\"21600,21600\" o:spt=\"202\" path=\"m,l,21600r21600,l21600,xe\"><v:stroke joinstyle=\"miter\"/><v:path gradientshapeok=\"t\" o:connecttype=\"rect\"/></v:shapetype>";

/// The relationship id of the sheet's `legacyDrawing` (§18.3.1.51).
fn legacy_id(unknown: &[RawXml]) -> Option<String> {
    unknown.iter().find_map(|u| {
        let ts = tags(&u.xml);
        let t = ts.first().filter(|t| t.local(&u.xml) == "legacyDrawing")?;
        attr_of(t.text(&u.xml), "r:id")
    })
}

/// `#RGB` or `#RRGGBB` (a palette index may follow); other names are the colour of notes.
fn colour(v: &str) -> Option<String> {
    let hex = v.split_whitespace().next()?.strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => Some(hex.to_ascii_uppercase()),
        3 => Some(
            hex.to_ascii_uppercase()
                .chars()
                .flat_map(|c| [c, c])
                .collect(),
        ),
        _ => None,
    }
}

/// The place of a note without `Anchor` (as some script libraries write them): beside its cell,
/// with the size of the shape's style, over columns and rows of the usual size.
fn style_anchor(cell: CellRef, style: &str) -> ControlAnchor {
    const COL: f64 = 64.0;
    const ROW: f64 = 20.0;
    let mut a = NoteBox::beside(cell).anchor;
    let px = |name: &str| {
        let v = (style.split(';'))
            .filter_map(|p| p.split_once(':'))
            .find(|(n, _)| n.trim() == name)?
            .1
            .trim();
        let (v, k) = match v.strip_suffix("px") {
            Some(v) => (v, 1.0),
            None => (v.strip_suffix("pt")?, 96.0 / 72.0),
        };
        let v = v.trim().parse::<f64>().ok()? * k;
        (v > 0.0 && v < 4000.0).then_some(v)
    };
    let (Some(w), Some(h)) = (px("width"), px("height")) else {
        return a;
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let end = |first: u32, off: i64, size: f64, unit: f64| {
        let v = off as f64 / 9525.0 + size;
        let n = (v / unit).floor();
        (first + n as u32, ((v - n * unit).round() as i64) * 9525)
    };
    let (col, x) = end(a.from.col, a.from_off.0, w, COL);
    let (row, y) = end(a.from.row, a.from_off.1, h, ROW);
    if col < 16_384 && row < 1_048_576 {
        a.to = CellRef::new(row, col);
        a.to_off = (x, y);
    }
    a
}

/// The cell and the box of a `Note` shape.
fn note_of(xml: &str, s: &VmlShape) -> Option<(CellRef, NoteBox)> {
    if s.object_type.as_deref() != Some("Note") {
        return None;
    }
    let at = |name| s.tag(name)?.trim().parse::<u32>().ok();
    let cell = CellRef::new(at("Row")?, at("Column")?);
    let on = |name| {
        s.tag(name)
            .is_some_and(|v| !matches!(v.trim(), "f" | "False" | "false" | "0"))
    };
    let head = &xml[s.span.0..s.span.1];
    let head = &head[..head.find('>').map_or(head.len(), |i| i + 1)];
    let style = attr_of(head, "style").unwrap_or_default();
    let fill = attr_of(head, "fillcolor")
        .and_then(|c| colour(&c))
        // The colour of notes itself.
        .filter(|c| c != "FFFFE1");
    Some((
        cell,
        NoteBox {
            shape_id: s.id,
            visible: on("Visible"),
            anchor: (s.anchor()).unwrap_or_else(|| style_anchor(cell, &style)),
            // Measured: the element says that the box does *not* follow.
            placement: match (on("MoveWithCells"), on("SizeWithCells")) {
                (true, _) => ControlPlacement::Fixed,
                (false, true) => ControlPlacement::Move,
                (false, false) => ControlPlacement::MoveAndSize,
            },
            fill,
        },
    ))
}

/// Gives the notes of a sheet the boxes of its VML drawing; returns the numbers of their shapes.
/// A note left without one gets a new box when others have theirs, and the note of a thread
/// always: BlueSheet wrote those without before 2026-12-25, and the desktop spreadsheet refuses
/// the file (some notes with a box) or shows no comment (none with a box).
pub(crate) fn read_boxes(
    comments: &mut [Comment],
    rels: &[OpaqueRel],
    unknown: &[RawXml],
    get: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<u32> {
    let ids = file_boxes(comments, rels, unknown, get);
    for c in comments.iter_mut() {
        if c.note.is_none() && (!ids.is_empty() || c.is_thread()) {
            c.note = Some(NoteBox::beside(c.cell));
        }
    }
    ids
}

/// The notes and comments of a workbook that comes from another format (`.xlsb`, whose boxes and
/// threads are the same parts as those of an `.xlsx`): `ws` has the notes, `boxes` is the VML
/// drawing with their boxes and `threads` the part of the comments with answers.
pub fn attach_notes(ws: &mut Worksheet, boxes: Option<&[u8]>, threads: Option<&[u8]>) {
    if let Some(data) = boxes {
        boxes_in(&String::from_utf8_lossy(data), &mut ws.comments);
    }
    for c in &mut ws.comments {
        // The drawing itself does not come along: each box is a new shape.
        let b = c.note.get_or_insert_with(|| NoteBox::beside(c.cell));
        b.shape_id = 0;
    }
    if let Some(data) = threads {
        ws.threaded_comments = crate::threaded::read_threaded(data, "threadedComment");
    }
}

fn file_boxes(
    comments: &mut [Comment],
    rels: &[OpaqueRel],
    unknown: &[RawXml],
    get: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Vec<u32> {
    if comments.is_empty() {
        return Vec::new();
    }
    let Some(data) = legacy_id(unknown)
        .and_then(|id| (rels.iter()).find(|r| r.id == id && !r.external && r.rel_type == REL_VML))
        .and_then(|r| get(&r.target))
    else {
        return Vec::new();
    };
    boxes_in(&String::from_utf8_lossy(&data), comments)
}

/// Gives the notes their boxes in the VML drawing `xml`; returns the numbers of those shapes.
fn boxes_in(xml: &str, comments: &mut [Comment]) -> Vec<u32> {
    let mut ids = Vec::new();
    for s in vml_shapes(xml) {
        if let Some((cell, shape)) = note_of(xml, &s) {
            let own = |c: &&mut Comment| c.cell == cell && c.note.is_none();
            if let Some(c) = comments.iter_mut().find(own) {
                ids.push(shape.shape_id);
                c.note = Some(shape);
            }
        }
    }
    ids
}

/// `xml` (a shape) with the text of the client data element `name` set; `None` removes it, a
/// missing one is added at the end of the client data.
fn set_client(xml: &str, name: &str, value: Option<&str>) -> String {
    let ts = tags(xml);
    let Some(from) = ts
        .iter()
        .position(|t| t.kind == TagKind::Open && t.local(xml) == "ClientData")
    else {
        return xml.to_owned();
    };
    let prefix = ts[from].qname(xml).split_once(':').map_or("", |(p, _)| p);
    let q = if prefix.is_empty() {
        name.to_owned()
    } else {
        format!("{prefix}:{name}")
    };
    let new = match value {
        None => String::new(),
        Some("") => format!("<{q}/>"),
        Some(v) => format!("<{q}>{v}</{q}>"),
    };
    let rest = || ts.iter().enumerate().skip(from + 1);
    let end = rest()
        .find(|(_, t)| t.kind == TagKind::Close && t.local(xml) == "ClientData")
        .map_or(xml.len(), |(_, t)| t.start);
    let old = rest()
        .take_while(|(_, t)| t.start < end)
        .find(|(_, t)| t.kind != TagKind::Close && t.local(xml) == name)
        .map(|(k, t)| {
            let close = (t.kind == TagKind::Open)
                .then(|| ts.get(k + 1).filter(|c| c.kind == TagKind::Close))
                .flatten();
            (t.start, close.map_or(t.end, |c| c.end))
        });
    let (s, e) = old.unwrap_or((end, end));
    format!("{}{new}{}", &xml[..s], &xml[e..])
}

/// The first tag of a shape with the visibility of its style set.
fn patch_head(xml: &str, visible: bool) -> String {
    let Some(end) = xml.find('>').map(|i| i + 1) else {
        return xml.to_owned();
    };
    let word = if visible { "visible" } else { "hidden" };
    let style = attr_of(&xml[..end], "style").unwrap_or_default();
    let mut parts: Vec<String> = style
        .split(';')
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty() && !p.starts_with("visibility"))
        .collect();
    parts.push(format!("visibility:{word}"));
    let head = set_attr(&xml[..end], "style", Some(&parts.join(";")));
    format!("{head}{}", &xml[end..])
}

/// `xml` (the shape `s` of a note) as `c` says; what is the same in both stays.
fn patched(xml: &str, old: &(CellRef, NoteBox), c: &Comment) -> String {
    let (cell, was) = old;
    let now = c.shape();
    let mut out = xml.to_owned();
    if was.visible != now.visible {
        out = patch_head(&out, now.visible);
    }
    if was.anchor != now.anchor {
        out = set_client(&out, "Anchor", Some(&vml_anchor(&now.anchor)));
    }
    if cell.row != c.cell.row {
        out = set_client(&out, "Row", Some(&c.cell.row.to_string()));
    }
    if cell.col != c.cell.col {
        out = set_client(&out, "Column", Some(&c.cell.col.to_string()));
    }
    if was.visible != now.visible {
        out = set_client(&out, "Visible", now.visible.then_some(""));
    }
    out
}

/// `shapes` with the namespaces they use declared on each of them, where the root of `drawing`
/// has other prefixes (some programs declare them on every shape).
fn declared(drawing: &str, shapes: String) -> String {
    let ts = tags(drawing);
    let root = ts.first().map_or("", |t| t.text(drawing));
    if ["xmlns:v", "xmlns:o", "xmlns:x"]
        .iter()
        .all(|n| attr_of(root, n).is_some())
    {
        return shapes;
    }
    let ns = "xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"";
    shapes
        .replace("<v:shapetype ", &format!("<v:shapetype {ns} "))
        .replace("<v:shape ", &format!("<v:shape {ns} "))
}

/// The shape of a note that has none in the file.
fn shape_xml(c: &Comment, id: u32, z: usize) -> String {
    let b = c.shape();
    let fill = b.fill.as_deref().unwrap_or("FFFFE1");
    let visibility = if b.visible { "visible" } else { "hidden" };
    let mut out = format!(
        "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t202\" style=\"position:absolute;margin-left:59.25pt;margin-top:1.5pt;width:115.2pt;height:70.8pt;z-index:{z};visibility:{visibility}\" fillcolor=\"#{fill}\" o:insetmode=\"auto\"><v:fill color2=\"#{fill}\"/><v:shadow on=\"t\" color=\"black\" obscured=\"t\"/><v:path o:connecttype=\"none\"/><v:textbox style=\"mso-direction-alt:auto\"><div style=\"text-align:left\"></div></v:textbox><x:ClientData ObjectType=\"Note\">"
    );
    if b.placement == ControlPlacement::Fixed {
        out.push_str("<x:MoveWithCells/>");
    }
    if b.placement != ControlPlacement::MoveAndSize {
        out.push_str("<x:SizeWithCells/>");
    }
    let _ = write!(
        out,
        "<x:Anchor>{}</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>{}</x:Row><x:Column>{}</x:Column>",
        vml_anchor(&b.anchor),
        c.cell.row,
        c.cell.col
    );
    if b.visible {
        out.push_str("<x:Visible/>");
    }
    out.push_str("</x:ClientData></v:shape>");
    out
}

/// Writes the boxes of the sheet's notes into its VML drawing, a new one when it has none;
/// returns the sheet's unknown children to write (with `legacyDrawing` when it is new).
pub(crate) fn write_boxes(
    ws: &Worksheet,
    mut unknown: Vec<RawXml>,
    ctx: &mut WriteCtx<'_>,
    fresh: &mut dyn FnMut(&str, &str) -> String,
    alloc_rel: &mut dyn FnMut() -> String,
) -> Vec<RawXml> {
    let legacy = legacy_id(&unknown);
    // The part of the file, or the one new form controls have just got.
    let in_file = legacy.as_ref().and_then(|id| {
        (ws.rels.iter())
            .find(|r| r.id == *id && r.rel_type == REL_VML)
            .map(|r| r.target.clone())
    });
    let new_part = legacy
        .as_ref()
        .filter(|_| in_file.is_none())
        .and_then(|id| {
            let target = &ctx.rels.iter().find(|r| r.id == *id)?.target;
            ctx.out_parts
                .iter()
                .position(|(n, ..)| crate::write::relative_target(ctx.sheet_path, n) == *target)
        });
    let was = match (&in_file, new_part) {
        (Some(p), _) => ctx.current(p),
        (None, Some(i)) => Some(ctx.out_parts[i].2.clone()),
        _ => None,
    };
    let Some(was) = was.map(|d| String::from_utf8_lossy(&d).into_owned()) else {
        // A note the file has without a box stays without one.
        if !ws.comments.iter().any(|c| c.note.is_some()) {
            return unknown;
        }
        let block = *ctx.block;
        *ctx.block += 1;
        let shapes: String = (ws.comments.iter().filter(|c| c.note.is_some()))
            .zip(1u32..)
            .map(|(c, n)| shape_xml(c, block * 1024 + n, n as usize))
            .collect();
        let part = fresh("/xl/drawings/vmlDrawing", "vml");
        // A drawing the file names but does not have is replaced.
        let rid = alloc_rel();
        ctx.rels.push(Relationship {
            id: rid.clone(),
            rel_type: REL_VML.into(),
            target: crate::write::relative_target(ctx.sheet_path, &part),
            mode: TargetMode::Internal,
        });
        let xml = format!(
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"{block}\"/></o:shapelayout>{SHAPETYPE_202}{shapes}</xml>"
        );
        (ctx.out_parts).push((part, Some(CT_VML.into()), xml.into_bytes()));
        if legacy.is_some() {
            unknown.retain(|u| {
                let ts = tags(&u.xml);
                ts.first().map(|t| t.local(&u.xml)) != Some("legacyDrawing")
            });
        }
        unknown.push(RawXml {
            after: "legacyDrawing".into(),
            xml: format!("<legacyDrawing r:id=\"{rid}\"/>"),
        });
        return unknown;
    };

    let shapes = vml_shapes(&was);
    // Notes that have their shape, by place in the list.
    let mut found: HashSet<usize> = HashSet::new();
    let mut edits: Vec<((usize, usize), String)> = Vec::new();
    for s in &shapes {
        let Some(old) = note_of(&was, s) else {
            continue;
        };
        // By the number of the shape; by the cell where a program wrote no numbers.
        let own = ws.comments.iter().enumerate().find(|(k, c)| {
            let same = |b: &NoteBox| b.shape_id == s.id && (s.id != 0 || c.cell == old.0);
            !found.contains(k) && c.note.as_ref().is_some_and(same)
        });
        let xml = &was[s.span.0..s.span.1];
        if own.is_none() && !ws.note_shapes.contains(&s.id) {
            continue;
        }
        let new = own.map_or_else(String::new, |(k, c)| {
            found.insert(k);
            patched(xml, &old, c)
        });
        if new != xml {
            edits.push((s.span, new));
        }
    }
    let mut id = shapes.iter().map(|s| s.id).max().unwrap_or(0);
    if id == 0 {
        id = *ctx.block * 1024;
        *ctx.block += 1;
    }
    let mut added = String::new();
    for (z, c) in ws.comments.iter().enumerate() {
        if c.note.is_some() && !found.contains(&z) {
            id += 1;
            added.push_str(&shape_xml(c, id, z + 1));
        }
    }
    if edits.is_empty() && added.is_empty() {
        return unknown;
    }
    let mut out = was.clone();
    if !added.is_empty() {
        let ts = tags(&was);
        let at = (ts.iter().rev())
            .find(|t| t.kind == TagKind::Close)
            .map_or(was.len(), |t| t.start);
        let kind = if was.contains("_x0000_t202") {
            ""
        } else {
            SHAPETYPE_202
        };
        let new = declared(&was, format!("{kind}{added}"));
        out.insert_str(at, &new);
    }
    edits.sort_by_key(|((s, _), _)| *s);
    for ((s, e), new) in edits.into_iter().rev() {
        out.replace_range(s..e, &new);
    }
    match (in_file, new_part) {
        (Some(p), _) => {
            ctx.overrides.insert(p, out.into_bytes());
        }
        (None, Some(i)) => ctx.out_parts[i].2 = out.into_bytes(),
        _ => {}
    }
    unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: &str = "<v:shape id=\"_x0000_s1025\" type=\"#_x0000_t202\" style='position:absolute;visibility:hidden' fillcolor=\"#a0e0c0\" o:insetmode=\"auto\"><v:fill color2=\"x\"/><x:ClientData ObjectType=\"Note\"><x:MoveWithCells/><x:SizeWithCells/><x:Anchor>\n 2, 12, 0, 11, 4, 37, 5, 9</x:Anchor><x:AutoFill>False</x:AutoFill><x:Row>1</x:Row><x:Column>1</x:Column></x:ClientData></v:shape>";

    fn comment(note: NoteBox, cell: CellRef) -> Comment {
        Comment {
            cell,
            author: String::new(),
            text: Vec::new(),
            note: Some(note),
        }
    }

    #[test]
    fn reads_a_box_and_leaves_an_untouched_one() {
        let s = &vml_shapes(SHAPE)[0];
        let old = note_of(SHAPE, s).unwrap();
        assert_eq!(old.0, CellRef::new(1, 1));
        assert_eq!(old.1.anchor, NoteBox::beside(old.0).anchor);
        assert_eq!(old.1.placement, ControlPlacement::Fixed);
        assert_eq!(old.1.fill.as_deref(), Some("A0E0C0"));
        assert!(!old.1.visible);
        let same = comment(old.1.clone(), old.0);
        assert_eq!(patched(SHAPE, &old, &same), SHAPE);
    }

    #[test]
    fn patches_only_what_changed() {
        let old = note_of(SHAPE, &vml_shapes(SHAPE)[0]).unwrap();
        let mut c = comment(old.1.clone(), old.0);
        c.move_to(CellRef::new(4, 1));
        c.note.as_mut().unwrap().visible = true;
        let new = patched(SHAPE, &old, &c);
        let back = note_of(&new, &vml_shapes(&new)[0]).unwrap();
        assert_eq!((back.0, Some(&back.1)), (c.cell, c.note.as_ref()));
        assert!(new.contains("visibility:visible") && new.contains("<v:fill color2=\"x\"/>"));
        // Hidden again: as it was, but for the place.
        c.note.as_mut().unwrap().visible = false;
        let again = patched(&new, &back, &c);
        assert!(again.contains("visibility:hidden") && !again.contains("Visible"));
    }

    #[test]
    fn reads_other_prefixes_and_declares_its_own() {
        // As a common script library writes it: prefixes on every element and no anchor.
        let xml = "<xml><n0:shape xmlns:n0=\"urn:schemas-microsoft-com:vml\" id=\"_x0000_s1026\"><n2:ClientData xmlns:n2=\"urn:schemas-microsoft-com:office:excel\" ObjectType=\"Note\"><n2:Row>4</n2:Row><n2:Column>1</n2:Column></n2:ClientData></n0:shape></xml>";
        let old = note_of(xml, &vml_shapes(xml)[0]).unwrap();
        assert_eq!((old.0, old.1.shape_id), (CellRef::new(4, 1), 1026));
        assert_eq!(old.1.anchor, NoteBox::beside(old.0).anchor);
        // 144 × 79 pixels from 12, 11 in C4.
        let a = style_anchor(
            old.0,
            "position:absolute; margin-left:59.25pt;width:144px;height:79px",
        );
        assert_eq!((a.from, a.to), (CellRef::new(3, 2), CellRef::new(7, 4)));
        assert_eq!(a.to_off, (28 * 9525, 10 * 9525));
        let new = declared(xml, "<v:shape id=\"a\"/>".into());
        assert!(new.starts_with("<v:shape xmlns:v="));
        let own = "<xml xmlns:v=\"a\" xmlns:o=\"b\" xmlns:x=\"c\"/>";
        assert_eq!(declared(own, "<v:shape/>".into()), "<v:shape/>");
        // A moved note of such a file gets its anchor with the prefix of the file.
        let mut c = comment(old.1.clone(), old.0);
        c.move_to(CellRef::new(6, 1));
        assert!(patched(xml, &old, &c).contains("<n2:Anchor>"));
    }

    #[test]
    fn reads_short_colours_and_names() {
        assert_eq!(colour("#fc0").as_deref(), Some("FFCC00"));
        assert_eq!(colour("#FFFFE1 [80]").as_deref(), Some("FFFFE1"));
        assert_eq!(colour("infoBackground [80]"), None);
    }
}
