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
    let cp = find_local(&dom, "contentPart")?;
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
    let rot = if img.rotation == 0 {
        String::new()
    } else {
        format!(" rot=\"{}\"", img.rotation)
    };
    // §20.1.2.2.17 graphicData; [MS-DOCX] w14:nvContentPartPr / w14:cNvContentPartPr / w14:xfrm
    // (an a:CT_Transform2D: §20.1.7.6).
    format!(
        "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{WPI_NS}\"><w14:contentPart xmlns:w14=\"{W14_NS}\" xmlns:r=\"{R_NS}\" r:id=\"{rid}\"><w14:nvContentPartPr><w14:cNvContentPartPr/></w14:nvContentPartPr><w14:xfrm{rot}><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{}\" cy=\"{}\"/></w14:xfrm></w14:contentPart></a:graphicData></a:graphic>",
        img.width.0.max(1),
        img.height.0.max(1)
    )
}

/// The frame in its choice, with the VML `fallback`.
pub(crate) fn alternate(frame: &str, fallback: &str) -> String {
    format!(
        "<mc:AlternateContent xmlns:mc=\"{MC_NS}\"><mc:Choice xmlns:wpi=\"{WPI_NS}\" Requires=\"wpi\">{frame}</mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent>"
    )
}

/// The strokes as a `v:shape` (ECMA-376 Part 4, §19.1.2.19) in a `w:pict`: one path in the colour
/// and nominal width of the first stroke. `place` is the shape's position style.
pub(crate) fn fallback_vml(ink: &[u8], img: &Image, id: u32, place: &str) -> Option<String> {
    let traces = InkDoc::parse(ink)?.traces();
    let first = traces.iter().find(|t| !t.samples.is_empty())?;
    let (w, h) = (
        f64::from(img.width.to_pt()).max(0.01),
        f64::from(img.height.to_pt()).max(0.01),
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
        "<w:pict xmlns:v=\"{V_NS}\"><v:shape id=\"BlueOfficeInk{id}\" style=\"{place}\" coordsize=\"{},{}\" path=\"{path}\" filled=\"f\" strokecolor=\"#{}\" strokeweight=\"{}pt\"><v:stroke{opacity} joinstyle=\"round\" endcap=\"round\"/></v:shape></w:pict>",
        u(w).max(1),
        u(h).max(1),
        first.brush.hex(),
        (width * 100.0).round() / 100.0,
    ))
}
