//! Ink in WordprocessingML: a `w:drawing` (ECMA-376 Part 1, §17.3.3.9) whose
//! `a:graphicData` holds a `w14:contentPart` naming an InkML part ([MS-DOCX] contentPart,
//! [MS-ODRAWXML] §1.3.2, §2.1.4), inside `mc:AlternateContent` (ECMA-376 Part 3, §10.2.1)
//! with a VML drawing of the same strokes for consumers that do not know ink.
//!
//! In the document model it is a [`bo_model::Image`] whose media is the ink part
//! ([`bo_model::ink`]); the InkML itself is read, drawn and written by
//! [`bo_drawingml::ink`], shared with BlueSlide.

use bo_drawingml::ink::{InkDoc, Placement};
use bo_model::Image;
use std::fmt::Write as _;

/// `Requires` namespace of the choice and `a:graphicData@uri` ([MS-ODRAWXML] wordprocessingInk).
const WPI_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingInk";
/// [MS-DOCX] §2.2 namespace of `w14:contentPart`.
const W14_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordml";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const V_NS: &str = "urn:schemas-microsoft-com:vml";

/// Relationship id of the only thing a drawing shows when that is ink: the content part of
/// the drawing in `xml` (ink among the shapes of a group or canvas stays with them).
pub(crate) fn content_part_rid(xml: &str, part: &str) -> Option<String> {
    use crate::shape::find_local;
    if !xml.contains(":contentPart") {
        return None;
    }
    let dom = bo_drawingml::dom::parse(xml.as_bytes(), part).ok()?;
    if find_local(&dom, "wgp").is_some() || find_local(&dom, "wpc").is_some() {
        return None;
    }
    rid_of(find_local(&dom, "contentPart")?)
}

/// `r:id` of a content part, whatever the prefix.
pub(crate) fn rid_of(cp: &bo_model::slide::XmlElement) -> Option<String> {
    cp.attrs
        .iter()
        .find(|(k, _)| k.ends_with(":id") && k != "xml:id")
        .map(|(_, v)| v.clone())
}

/// Are `bytes` an InkML document with at least one stroke?
pub(crate) fn is_ink(bytes: &[u8]) -> bool {
    InkDoc::parse(bytes).is_some_and(|d| d.traces().iter().any(|t| !t.samples.is_empty()))
}

/// What the source XML of an ink frame was read for: it is written back while this is the same.
pub(crate) fn ink_fingerprint(img: &Image) -> u64 {
    bo_model::fingerprint(&(
        &img.media,
        img.width,
        img.height,
        &img.anchor,
        img.rotation,
        &img.description,
    ))
}

/// `a:graphic` of an ink frame: the content part of relationship `rid`.
pub(crate) fn ink_graphic(img: &Image, rid: &str) -> String {
    let rot = crate::canvas::turn(img.rotation);
    // §20.1.2.2.17 graphicData; [MS-DOCX] w14:nvContentPartPr / w14:cNvContentPartPr / w14:xfrm
    // (an a:CT_Transform2D: §20.1.7.6).
    format!(
        "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{WPI_NS}\"><w14:contentPart xmlns:w14=\"{W14_NS}\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"><w14:nvContentPartPr><w14:cNvContentPartPr/></w14:nvContentPartPr><w14:xfrm{rot}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></w14:xfrm></w14:contentPart></a:graphicData></a:graphic>",
        img.width.0.max(1),
        img.height.0.max(1)
    )
}

/// Ink on a canvas in its choice ([MS-ODRAWXML] wordprocessingInk): the content part of
/// relationship `rid` with its frame; for consumers that do not know ink, its strokes as a shape.
pub(crate) fn ink_node(id: u32, rid: &str, i: &crate::canvas::CanvasInk, ink: &[u8]) -> String {
    let [x, y, w, h] = i.rect;
    let rot = crate::canvas::turn(i.rotation);
    let fallback = freeform(ink, i, id).unwrap_or_default();
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:wpi=\"{WPI_NS}\" Requires=\"wpi\"><w14:contentPart xmlns:w14=\"{W14_NS}\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"><w14:nvContentPartPr><w14:cNvPr id=\"{id}\" name=\"Ink {id}\"/><w14:cNvContentPartPr/></w14:nvContentPartPr><w14:xfrm{rot}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{}\" cy=\"{}\"/></w14:xfrm></w14:contentPart></mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>",
        w.max(1),
        h.max(1)
    )
}

/// The frame in its choice, with the VML `fallback`.
pub(crate) fn alternate(frame: &str, fallback: &str) -> String {
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:wpi=\"{WPI_NS}\" Requires=\"wpi\">{frame}</mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"
    )
}

/// The strokes as a `v:shape` in a `w:pict`; `place` is the shape's position style.
pub(crate) fn fallback_vml(ink: &[u8], img: &Image, id: u32, place: &str) -> Option<String> {
    let shape = vml_shape(
        ink,
        (img.width.0, img.height.0),
        &format!("BlueOfficeInk{id}"),
        place,
    )?;
    Some(format!("<w:pict xmlns:v=\"{V_NS}\">{shape}</w:pict>"))
}

/// The strokes as a `wps:wsp` with a path of its own (ECMA-376 Part 1, §20.1.9.8 custGeom) in the
/// colour and nominal width of the first stroke.
fn freeform(ink: &[u8], i: &crate::canvas::CanvasInk, id: u32) -> Option<String> {
    let traces = InkDoc::parse(ink)?.traces();
    let first = traces.iter().find(|t| !t.samples.is_empty())?;
    let [x, y, w, h] = i.rect;
    let (w, h) = (w.max(1), h.max(1));
    let fit = Placement::fit(&traces, w as f64, h as f64)?;
    let mut path = String::new();
    for t in traces.iter().filter(|t| !t.samples.is_empty()) {
        // A dot is a line to itself, so that the round cap shows.
        let dot = (t.samples.len() == 1).then(|| &t.samples[0]);
        for (n, s) in t.samples.iter().chain(dot).enumerate() {
            let (px, py) = fit.map(s.x, s.y);
            let to = if n == 0 { "moveTo" } else { "lnTo" };
            let _ = write!(
                path,
                "<a:{to}><a:pt x=\"{}\" y=\"{}\"/></a:{to}>",
                px.round() as i64,
                py.round() as i64
            );
        }
    }
    let alpha = match first.brush.opacity() {
        o if o < 1.0 => format!("<a:alpha val=\"{}\"/>", (o * 100_000.0).round() as i64),
        _ => String::new(),
    };
    // §20.1.2.2.24 ln: width in EMU, at most 1584 points.
    let width = (first.brush.width * fit.scale.0.midpoint(fit.scale.1)).clamp(3_175.0, 2.0e7);
    Some(format!(
        "<wps:wsp><wps:cNvPr id=\"{id}\" name=\"Ink {id}\"/><wps:cNvSpPr/><wps:spPr><a:xfrm{}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l=\"0\" t=\"0\" r=\"r\" b=\"b\"/><a:pathLst><a:path w=\"{w}\" h=\"{h}\" fill=\"none\">{path}</a:path></a:pathLst></a:custGeom><a:noFill/><a:ln w=\"{}\" cap=\"rnd\"><a:solidFill><a:srgbClr val=\"{}\">{alpha}</a:srgbClr></a:solidFill><a:round/></a:ln></wps:spPr><wps:bodyPr/></wps:wsp>",
        crate::canvas::turn(i.rotation),
        width.round() as i64,
        first.brush.hex(),
    ))
}

/// The strokes in a frame of (`w`, `h`) EMU as a `v:shape` (ECMA-376 Part 4, §19.1.2.19): one path
/// in the colour and nominal width of the first stroke.
pub(crate) fn vml_shape(ink: &[u8], (w, h): (i64, i64), id: &str, place: &str) -> Option<String> {
    let traces = InkDoc::parse(ink)?.traces();
    let first = traces.iter().find(|t| !t.samples.is_empty())?;
    let (w, h) = (
        (w as f64 / 12_700.0).max(0.01),
        (h as f64 / 12_700.0).max(0.01),
    );
    let fit = Placement::fit(&traces, w, h)?;
    // Path coordinates in hundredths of a point (§19.1.2.19 coordsize).
    let u = |v: f64| (v * 100.0).round() as i64;
    let mut path = String::new();
    for t in traces.iter().filter(|t| !t.samples.is_empty()) {
        for (i, s) in t.samples.iter().enumerate() {
            let (x, y) = fit.map(s.x, s.y);
            let _ = write!(path, "{}{},{}", if i == 0 { "m" } else { "l" }, u(x), u(y));
        }
        if t.samples.len() == 1 {
            // A dot is a line to itself, so that the round cap shows.
            let (x, y) = fit.map(t.samples[0].x, t.samples[0].y);
            let _ = write!(path, "l{},{}", u(x), u(y));
        }
    }
    path.push('e');
    let opacity = first.brush.opacity();
    let opacity = if opacity < 1.0 {
        format!(" opacity=\"{opacity}\"")
    } else {
        String::new()
    };
    let width = (first.brush.width * fit.scale.0.midpoint(fit.scale.1)).clamp(0.25, 200.0);
    // §19.1.2.21 stroke: round ends and joins.
    Some(format!(
        "<v:shape id=\"{id}\" style=\"{place}\" coordsize=\"{},{}\" path=\"{path}\" filled=\"f\" strokecolor=\"#{}\" strokeweight=\"{}pt\"><v:stroke{opacity} joinstyle=\"round\" endcap=\"round\"/></v:shape>",
        u(w).max(1),
        u(h).max(1),
        first.brush.hex(),
        (width * 100.0).round() / 100.0,
    ))
}
