//! Groups of shapes in WordprocessingML: a `w:drawing` (ECMA-376 Part 1, §17.3.3.9) whose
//! `a:graphicData@uri` is the wordprocessing group namespace and holds a `wpg:wgp`
//! ([MS-ODRAWXML] wordprocessingGroup: `cNvGrpSpPr`, `grpSpPr`, then `wps:wsp` shapes and nested
//! `wpg:grpSp` groups). This is what "Convert to shapes" makes of a diagram in BlueDoc
//! (CORE-SMART-004).
//!
//! In the document model a group is an [`bo_model::Image`] whose media
//! ([`bo_model::diagram::group_name`]) holds the shapes as a DrawingML shape tree in the form of a
//! diagram drawing part (`dsp:drawing`): that is what the shape renderer draws. Here the tree is
//! written as a `wpg:wgp` and a `wpg:wgp` of preset shapes with text is read into one. The two
//! differ in their text: a `wps:wsp` holds WordprocessingML paragraphs (`wps:txbx` /
//! `w:txbxContent`, §17.17.1), a DrawingML shape a text body (`a:p`, §21.1.2); paragraph
//! alignment and the runs' text, size, colour, bold and italic are carried over.

use bo_drawingml::dom::write_element;
use bo_model::picture::PictureFormat;
use bo_model::slide::{XmlElement, XmlNode};
use bo_model::{
    Alignment, Block, Color, Emu, HalfPoints, Image, LineSpacing, ParaProps, Paragraph, Run,
    RunContent, RunProps, Twips, Underline,
};
use std::fmt::Write as _;

pub(crate) const WPG_NS: &str = "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup";
const WPS_NS: &str = crate::shape::WPS_NS;
/// §20.2 pictures.
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
pub(crate) const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const DGM_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const DSP_NS: &str = "http://schemas.microsoft.com/office/drawing/2008/diagram";

pub(crate) fn kid<'a>(el: &'a XmlElement, local: &str) -> Option<&'a XmlElement> {
    el.elements().find(|c| c.local() == local)
}

pub(crate) fn esc(s: &str) -> String {
    bo_opc::xml::escape(s)
}

pub(crate) fn xml_of(el: &XmlElement) -> String {
    let mut s = String::new();
    write_element(el, &mut s);
    s
}

/// `el` renamed to `name`, namespace declarations dropped, picture fills (`a:blip@r:embed`,
/// §20.1.8.13) mapped through `blip` (the relationship namespace is declared on the blip).
fn renamed(
    el: &XmlElement,
    name: &str,
    blip: &mut dyn FnMut(&str) -> Option<String>,
) -> XmlElement {
    fn walk(el: &XmlElement, blip: &mut dyn FnMut(&str) -> Option<String>) -> XmlElement {
        let mut out = XmlElement::new(&el.name);
        let is_blip = el.local() == "blip";
        for (k, v) in &el.attrs {
            if k == "xmlns" || k.starts_with("xmlns:") {
                continue;
            }
            if is_blip && (k == "r:embed" || k == "r:link") {
                if let Some(to) = blip(v) {
                    out.attrs.push(("xmlns:r".into(), R_NS.into()));
                    out.attrs.push((k.clone(), to));
                }
                continue;
            }
            out.attrs.push((k.clone(), v.clone()));
        }
        for c in &el.children {
            out.children.push(match c {
                // Extensions use prefixes declared on elements that are renamed away.
                XmlNode::Element(e) if e.local() == "extLst" => continue,
                XmlNode::Element(e) => XmlNode::Element(walk(e, blip)),
                XmlNode::Text(t) => XmlNode::Text(t.clone()),
            });
        }
        out
    }
    let mut out = walk(el, blip);
    out.name = name.to_owned();
    out
}

/// The inverse of [`a_spacing`]: single lines without space between where nothing is said.
fn w_spacing(p: &XmlElement) -> String {
    let val = |outer: &str, inner: &str| {
        kid(kid(kid(p, "pPr")?, outer)?, inner)?
            .attr("val")?
            .parse::<u32>()
            .ok()
    };
    let twips = |outer: &str| val(outer, "spcPts").unwrap_or(0).min(158_400) / 5;
    let (line, rule) = match (val("lnSpc", "spcPct"), val("lnSpc", "spcPts")) {
        (Some(pct), _) => ((pct.min(13_200_000) * 3 + 625) / 1250, "auto"),
        (None, Some(pts)) => (pts.min(158_400) / 5, "exact"),
        (None, None) => (240, "auto"),
    };
    format!(
        "<w:spacing w:before=\"{}\" w:after=\"{}\" w:line=\"{line}\" w:lineRule=\"{rule}\"/>",
        twips("spcBef"),
        twips("spcAft")
    )
}

/// §21.1.2.2.6 `a:p` → §17.3.1.22 `w:p`: alignment (§21.1.2.2.7 pPr@algn → §17.3.1.13 jc) and runs
/// (§21.1.2.3.8 r: text, §21.1.2.3.9 rPr@sz / @b / @i and a plain RGB fill → §17.3.2 sz, b, i,
/// color).
fn w_paragraph(p: &XmlElement) -> String {
    let jc = match kid(p, "pPr").and_then(|pp| pp.attr("algn")) {
        Some("ctr") => "center",
        Some("r") => "right",
        Some("just") => "both",
        _ => "left",
    };
    let mut out = format!("<w:p><w:pPr>{}<w:jc w:val=\"{jc}\"/></w:pPr>", w_spacing(p));
    for r in p.elements() {
        match r.local() {
            "r" | "fld" => {
                let rpr = kid(r, "rPr");
                let on = |a: &str| {
                    rpr.and_then(|x| x.attr(a))
                        .is_some_and(|v| v == "1" || v == "true")
                };
                let mut props = String::new();
                // §21.1.2.3.7 latin → §17.3.2.26 rFonts; `+mn-lt` names a theme font.
                if let Some(f) = rpr
                    .and_then(|x| kid(x, "latin"))
                    .and_then(|f| f.attr("typeface"))
                    .filter(|f| !f.is_empty() && !f.starts_with('+'))
                {
                    let f = esc(f);
                    let _ = write!(
                        props,
                        "<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/>"
                    );
                }
                if on("b") {
                    props.push_str("<w:b/>");
                }
                if on("i") {
                    props.push_str("<w:i/>");
                }
                if let Some(hex) = rpr
                    .and_then(|x| kid(x, "solidFill"))
                    .and_then(|f| kid(f, "srgbClr"))
                    .and_then(|c| c.attr("val"))
                    .filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
                {
                    let _ = write!(props, "<w:color w:val=\"{hex}\"/>");
                }
                // `sz` is in hundredths of a point, `w:sz` in half-points.
                if let Some(sz) = rpr
                    .and_then(|x| x.attr("sz"))
                    .and_then(|v| v.parse::<u32>().ok())
                {
                    let half = (sz / 50).max(2);
                    let _ = write!(props, "<w:sz w:val=\"{half}\"/><w:szCs w:val=\"{half}\"/>");
                }
                if rpr.and_then(|x| x.attr("u")).is_some_and(|u| u != "none") {
                    props.push_str("<w:u w:val=\"single\"/>");
                }
                let text = kid(r, "t").map(XmlElement::text).unwrap_or_default();
                let _ = write!(
                    out,
                    "<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                    esc(&text)
                );
            }
            "br" => out.push_str("<w:r><w:br/></w:r>"),
            _ => {}
        }
    }
    out.push_str("</w:p>");
    out
}

/// A shape, picture, chart, group or (on a canvas) ink of a `dsp:spTree`.
pub(crate) fn is_node(el: &XmlElement) -> bool {
    matches!(
        el.local(),
        "sp" | "pic" | "grpSp" | "graphicFrame" | "contentPart"
    )
}

/// The `a:xfrm` of a node (§20.1.7.6; a frame has its own).
pub(crate) fn xfrm_of(el: &XmlElement) -> Option<&XmlElement> {
    kid(el, "xfrm").or_else(|| {
        kid(el, "spPr")
            .or_else(|| kid(el, "grpSpPr"))
            .and_then(|p| kid(p, "xfrm"))
    })
}

/// `r:id` of the chart (§21.2.2.27 chart) a graphic frame shows; `None` for other frames.
fn chart_of(el: &XmlElement) -> Option<&str> {
    let c = kid(kid(kid(el, "graphic")?, "graphicData")?, "chart")?;
    (!c.name.starts_with("cx:"))
        .then(|| c.attr("r:id"))
        .flatten()
}

/// `a:graphic` with the chart of relationship `rid` (in a group's media: its part name).
fn chart_graphic(rid: &str) -> String {
    let uri = bo_model::chart_part::URI_CHART;
    format!(
        "<a:graphic><a:graphicData uri=\"{uri}\"><c:chart xmlns:c=\"{uri}\" xmlns:r=\"{R_NS}\" r:id=\"{}\"/></a:graphicData></a:graphic>",
        esc(rid)
    )
}

/// Position and size of a frame as `name` (§20.1.7.6 xfrm).
fn frame_xfrm(name: &str, (x, y): (i64, i64), (cx, cy): (i64, i64)) -> String {
    format!("<{name}><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></{name}>")
}

/// The chart part `part` as a node of a shape tree.
fn chart_node(
    part: &str,
    name: &str,
    descr: &str,
    at: (i64, i64),
    ext: (i64, i64),
    n: u32,
) -> String {
    format!(
        "<dsp:graphicFrame><dsp:nvGraphicFramePr><dsp:cNvPr id=\"{n}\" name=\"{name}\"{descr}/><dsp:cNvGraphicFramePr/></dsp:nvGraphicFramePr>{}{}</dsp:graphicFrame>",
        frame_xfrm("dsp:xfrm", at, ext),
        chart_graphic(part)
    )
}

/// A chart part and its size in EMU.
pub type ChartSize = (String, (i64, i64));

/// Chart parts in a group's media with their sizes in EMU, and the media with every chart as a
/// picture of the same name: what draws the shape tree draws pictures, the caller draws the
/// charts. `None` when the group holds no chart.
#[must_use]
pub fn charts_as_pictures(drawing: &[u8]) -> Option<(Vec<u8>, Vec<ChartSize>)> {
    fn walk(el: &mut XmlElement, out: &mut Vec<ChartSize>) {
        for c in &mut el.children {
            let XmlNode::Element(e) = c else { continue };
            if e.local() != "graphicFrame" {
                walk(e, out);
                continue;
            }
            let Some(part) = chart_of(e).map(str::to_owned) else {
                continue;
            };
            let x = xfrm_of(e);
            let at = pair(x.and_then(|x| kid(x, "off")), "x", "y").unwrap_or((0, 0));
            let ext = pair(x.and_then(|x| kid(x, "ext")), "cx", "cy").unwrap_or((0, 0));
            let xml = format!(
                "<dsp:pic><dsp:nvPicPr><dsp:cNvPr id=\"1\" name=\"\"/><dsp:cNvPicPr/></dsp:nvPicPr><dsp:blipFill><a:blip xmlns:r=\"{R_NS}\" r:embed=\"{}\"/><a:stretch><a:fillRect/></a:stretch></dsp:blipFill><dsp:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></dsp:spPr></dsp:pic>",
                esc(&part),
                frame_xfrm("a:xfrm", at, ext)
            );
            if let Ok(pic) = bo_drawingml::dom::parse(xml.as_bytes(), "/chart.xml") {
                *e = pic;
                out.push((part, ext));
            }
        }
    }
    let mut root = bo_drawingml::dom::parse(drawing, "/group.xml").ok()?;
    let mut charts = Vec::new();
    walk(&mut root, &mut charts);
    (!charts.is_empty()).then(|| (xml_of(&root).into_bytes(), charts))
}

/// `descr="…"` of a picture's alternative text (§19.3.1.12 cNvPr).
fn descr(cnv: Option<&XmlElement>) -> String {
    cnv.and_then(|c| c.attr("descr"))
        .filter(|d| !d.is_empty())
        .map_or_else(String::new, |d| format!(" descr=\"{}\"", esc(d)))
}

/// Name given to the shape by the user (`cNvPr@name` in `nv`); names made up by an application
/// (`Shape 3`) count as none.
fn own_name(cnv: Option<&XmlElement>) -> Option<String> {
    let l = bo_model::ObjectLabel::read(cnv?.attr("name")?, false)?;
    (!l.name.is_empty()).then_some(l.name)
}

#[allow(clippy::single_match_else)]
/// One `dsp:sp` → `wps:wsp`, or `dsp:grpSp` → `wpg:grpSp` (`id`: the next free drawing id).
pub(crate) fn w_node(
    el: &XmlElement,
    id: &mut u32,
    blip: &mut dyn FnMut(&str) -> Option<String>,
) -> String {
    let me = *id;
    *id += 1;
    let name = |nv: &str, kind: &str| {
        let own = own_name(kid(el, nv).and_then(|n| kid(n, "cNvPr")));
        own.map_or_else(|| format!("{kind} {me}"), |n| esc(&n))
    };
    match el.local() {
        "grpSp" => {
            let pr = kid(el, "grpSpPr").map_or_else(
                || "<wpg:grpSpPr/>".to_owned(),
                |p| xml_of(&renamed(p, "wpg:grpSpPr", blip)),
            );
            let mut out = format!(
                "<wpg:grpSp><wpg:cNvPr id=\"{me}\" name=\"{}\"/><wpg:cNvGrpSpPr/>{pr}",
                name("nvGrpSpPr", "Group")
            );
            for c in el.elements().filter(|c| is_node(c)) {
                out.push_str(&w_node(c, id, blip));
            }
            out.push_str("</wpg:grpSp>");
            out
        }
        // [MS-ODRAWXML] wpg:graphicFrame: cNvPr, cNvFrPr, xfrm, a:graphic.
        "graphicFrame" => {
            let x = xfrm_of(el);
            let at = pair(x.and_then(|x| kid(x, "off")), "x", "y").unwrap_or((0, 0));
            let ext = pair(x.and_then(|x| kid(x, "ext")), "cx", "cy").unwrap_or((0, 0));
            let Some(rid) = chart_of(el).and_then(&mut *blip) else {
                return String::new();
            };
            format!(
                "<wpg:graphicFrame><wpg:cNvPr id=\"{me}\" name=\"{}\"{}/><wpg:cNvFrPr/>{}{}</wpg:graphicFrame>",
                name("nvGraphicFramePr", "Chart"),
                descr(kid(el, "nvGraphicFramePr").and_then(|n| kid(n, "cNvPr"))),
                frame_xfrm("wpg:xfrm", at, ext),
                chart_graphic(&rid)
            )
        }
        // §20.2.2.5 pic: nvPicPr, blipFill, spPr.
        "pic" => {
            let part = |local: &str, blip: &mut dyn FnMut(&str) -> Option<String>| {
                kid(el, local).map_or_else(
                    || format!("<pic:{local}/>"),
                    |p| xml_of(&renamed(p, &format!("pic:{local}"), blip)),
                )
            };
            let fill = part("blipFill", blip);
            let sp_pr = part("spPr", blip);
            format!(
                "<pic:pic xmlns:pic=\"{PIC_NS}\"><pic:nvPicPr><pic:cNvPr id=\"{me}\" name=\"{}\"{}/><pic:cNvPicPr/></pic:nvPicPr>{fill}{sp_pr}</pic:pic>",
                name("nvPicPr", "Picture"),
                descr(kid(el, "nvPicPr").and_then(|n| kid(n, "cNvPr")))
            )
        }
        _ => {
            // [MS-ODRAWXML] wsp: cNvPr?, cNvSpPr, spPr, style?, txbx?, bodyPr.
            let mut out = format!(
                "<wps:wsp><wps:cNvPr id=\"{me}\" name=\"{}\"/><wps:cNvSpPr/>",
                name("nvSpPr", "Shape")
            );
            match kid(el, "spPr") {
                Some(p) => out.push_str(&xml_of(&renamed(p, "wps:spPr", blip))),
                None => out.push_str("<wps:spPr/>"),
            }
            if let Some(s) = kid(el, "style") {
                out.push_str(&xml_of(&renamed(s, "wps:style", blip)));
            }
            let body = kid(el, "txBody");
            // Text that is WordprocessingML already.
            if let Some(t) = kid(el, "txbxContent") {
                let _ = write!(out, "<wps:txbx>{}</wps:txbx>", xml_of(t));
            }
            let paras: Vec<&XmlElement> = body
                .map(|b| b.elements().filter(|c| c.local() == "p").collect())
                .unwrap_or_default();
            if !paras.is_empty() {
                out.push_str("<wps:txbx><w:txbxContent>");
                for p in paras {
                    out.push_str(&w_paragraph(p));
                }
                out.push_str("</w:txbxContent></wps:txbx>");
            }
            match body.and_then(|b| kid(b, "bodyPr")) {
                Some(b) => out.push_str(&xml_of(&renamed(b, "wps:bodyPr", blip))),
                None => out.push_str("<wps:bodyPr/>"),
            }
            out.push_str("</wps:wsp>");
            out
        }
    }
}

/// The `a:graphic` holding the `wpg:wgp` of shape group `drawing` (the group's media: a
/// `dsp:drawing`) for a frame of `cx` × `cy` EMU. `id` is the next free drawing id (advanced by
/// the ids the shapes take); `blip` gives the relationship id of an image part.
pub(crate) fn group_graphic(
    drawing: &[u8],
    (cx, cy): (i64, i64),
    id: &mut u32,
    blip: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<String> {
    let root = bo_drawingml::dom::parse(drawing, "/group.xml").ok()?;
    let tree = kid(&root, "spTree")?;
    // The child space: the size the shapes were laid out for.
    let ch = kid(tree, "grpSpPr")
        .and_then(|g| kid(g, "xfrm"))
        .and_then(|x| kid(x, "chExt"))
        .and_then(|e| {
            Some((
                e.attr("cx")?.parse::<i64>().ok()?,
                e.attr("cy")?.parse::<i64>().ok()?,
            ))
        })
        .filter(|(w, h)| *w > 0 && *h > 0)
        .unwrap_or((cx, cy));
    let mut out = format!(
        "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{WPG_NS}\"><wpg:wgp xmlns:wpg=\"{WPG_NS}\" xmlns:wps=\"{WPS_NS}\"><wpg:cNvGrpSpPr/><wpg:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{}\" cy=\"{}\"/></a:xfrm></wpg:grpSpPr>",
        ch.0, ch.1
    );
    for c in tree.elements().filter(|c| is_node(c)) {
        out.push_str(&w_node(c, id, blip));
    }
    out.push_str("</wpg:wgp></a:graphicData></a:graphic>");
    Some(out)
}

/// The runs of paragraph `p` in order, those in links, fields and accepted insertions with them;
/// an equation gives its text.
fn runs_of<'e>(p: &'e XmlElement, out: &mut Vec<&'e XmlElement>) {
    for c in p.elements() {
        match c.local() {
            "r" => out.push(c),
            // §17.16.22 hyperlink, §17.16.19 fldSimple, §17.13.5.18 ins, §17.5.1.9 smartTag,
            // §17.5.2.31 sdt, §22.1.2.77 oMath and what it is made of.
            "hyperlink" | "fldSimple" | "ins" | "moveTo" | "smartTag" | "sdt" | "sdtContent" => {
                runs_of(c, out);
            }
            _ if c.name.starts_with("m:") => runs_of(c, out),
            _ => {}
        }
    }
}

/// §17.3.1.33 `w:spacing` of a paragraph → §21.1.2.2.5 lnSpc, §21.1.2.2.10 spcBef, §21.1.2.2.9
/// spcAft, where it is more than single lines without space between.
fn a_spacing(p: &XmlElement) -> String {
    let Some(sp) = kid(p, "pPr").and_then(|pp| kid(pp, "spacing")) else {
        return String::new();
    };
    let num = |n: &str| sp.attr(n).and_then(|v| v.parse::<u32>().ok());
    let mut out = String::new();
    if let Some(line) = num("w:line").filter(|l| (1..=31_680).contains(l)) {
        match sp.attr("w:lineRule") {
            Some("exact") => {
                let _ = write!(out, "<a:lnSpc><a:spcPts val=\"{}\"/></a:lnSpc>", line * 5);
            }
            // "At least" has no counterpart: single spacing.
            Some("atLeast") => {}
            _ if line == 240 => {}
            _ => {
                let _ = write!(
                    out,
                    "<a:lnSpc><a:spcPct val=\"{}\"/></a:lnSpc>",
                    line * 1250 / 3
                );
            }
        }
    }
    for (from, to) in [("w:before", "spcBef"), ("w:after", "spcAft")] {
        if let Some(v) = num(from).filter(|v| (1..=31_680).contains(v)) {
            let _ = write!(out, "<a:{to}><a:spcPts val=\"{}\"/></a:{to}>", v * 5);
        }
    }
    out
}

/// §17.3.1.22 `w:p` → §21.1.2.2.6 `a:p` (the inverse of [`w_paragraph`]).
fn a_paragraph(p: &XmlElement) -> String {
    let algn = match kid(p, "pPr")
        .and_then(|pp| kid(pp, "jc"))
        .and_then(|j| j.attr("w:val"))
    {
        Some("center") => "ctr",
        Some("right" | "end") => "r",
        Some("both" | "distribute") => "just",
        _ => "l",
    };
    let mut out = match a_spacing(p) {
        s if s.is_empty() => format!("<a:p><a:pPr algn=\"{algn}\"/>"),
        s => format!("<a:p><a:pPr algn=\"{algn}\">{s}</a:pPr>"),
    };
    let mut runs = Vec::new();
    runs_of(p, &mut runs);
    for r in runs {
        let rpr = kid(r, "rPr");
        let on = |n: &str| {
            rpr.and_then(|x| kid(x, n))
                .is_some_and(|e| !matches!(e.attr("w:val"), Some("0" | "false" | "off")))
        };
        let mut attrs = String::from(" lang=\"vi-VN\"");
        if let Some(half) = rpr
            .and_then(|x| kid(x, "sz"))
            .and_then(|s| s.attr("w:val"))
            .and_then(|v| v.parse::<u32>().ok())
        {
            let _ = write!(attrs, " sz=\"{}\"", half * 50);
        }
        if on("b") {
            attrs.push_str(" b=\"1\"");
        }
        if on("i") {
            attrs.push_str(" i=\"1\"");
        }
        let fill = rpr
            .and_then(|x| kid(x, "color"))
            .and_then(|c| c.attr("w:val"))
            .filter(|v| v.len() == 6 && v.bytes().all(|b| b.is_ascii_hexdigit()))
            .map(|hex| format!("<a:solidFill><a:srgbClr val=\"{hex}\"/></a:solidFill>"))
            .unwrap_or_default();
        if rpr
            .and_then(|x| kid(x, "u"))
            .and_then(|u| u.attr("w:val"))
            .is_some_and(|u| u != "none")
        {
            attrs.push_str(" u=\"sng\"");
        }
        let font = rpr
            .and_then(|x| kid(x, "rFonts"))
            .and_then(|f| f.attr("w:ascii"))
            .map(|f| format!("<a:latin typeface=\"{}\"/>", esc(f)))
            .unwrap_or_default();
        for c in r.elements() {
            match c.local() {
                "t" => {
                    let _ = write!(
                        out,
                        "<a:r><a:rPr{attrs}>{fill}{font}</a:rPr><a:t>{}</a:t></a:r>",
                        esc(&c.text())
                    );
                }
                "br" => out.push_str("<a:br/>"),
                _ => {}
            }
        }
    }
    out.push_str("</a:p>");
    out
}

/// One `wps:wsp` → `dsp:sp`, or `wpg:grpSp` → `dsp:grpSp`; `None` when the node is something a
/// group of shapes with text and pictures does not hold (a canvas, a linked text box, a text box
/// with a table).
fn d_node(
    el: &XmlElement,
    n: &mut u32,
    blip: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<String> {
    *n += 1;
    let me = *n;
    let name = own_name(kid(el, "cNvPr")).map_or_else(String::new, |n| esc(&n));
    match el.local() {
        // On a canvas a group is a `wpg:wgp`.
        "grpSp" | "wgp" => {
            let pr = kid(el, "grpSpPr").map_or_else(
                || "<dsp:grpSpPr/>".to_owned(),
                |p| xml_of(&renamed(p, "dsp:grpSpPr", blip)),
            );
            let mut out = format!(
                "<dsp:grpSp><dsp:nvGrpSpPr><dsp:cNvPr id=\"{me}\" name=\"{name}\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr>{pr}"
            );
            for c in el.elements() {
                match c.local() {
                    "cNvPr" | "cNvGrpSpPr" | "grpSpPr" | "extLst" => {}
                    _ => out.push_str(&d_node(c, n, blip)?),
                }
            }
            out.push_str("</dsp:grpSp>");
            Some(out)
        }
        "wsp" => {
            let sp_pr = kid(el, "spPr")?;
            // A preset or a freeform (§20.1.9.8 custGeom).
            kid(sp_pr, "prstGeom").or_else(|| kid(sp_pr, "custGeom"))?;
            if kid(el, "linkedTxbx").is_some() {
                return None;
            }
            let mut out = format!(
                "<dsp:sp modelId=\"{me}\"><dsp:nvSpPr><dsp:cNvPr id=\"{me}\" name=\"{name}\"/><dsp:cNvSpPr/></dsp:nvSpPr>{}",
                xml_of(&renamed(sp_pr, "dsp:spPr", blip))
            );
            if let Some(s) = kid(el, "style") {
                out.push_str(&xml_of(&renamed(s, "dsp:style", blip)));
            }
            let content = kid(el, "txbx").and_then(|t| kid(t, "txbxContent"));
            if let Some(content) = content {
                if content.elements().any(|b| b.local() != "p") {
                    return None;
                }
                let body = kid(el, "bodyPr").map_or_else(
                    || "<a:bodyPr/>".to_owned(),
                    |b| xml_of(&renamed(b, "a:bodyPr", blip)),
                );
                let _ = write!(out, "<dsp:txBody>{body}<a:lstStyle/>");
                for p in content.elements() {
                    out.push_str(&a_paragraph(p));
                }
                out.push_str("</dsp:txBody>");
            }
            out.push_str("</dsp:sp>");
            Some(out)
        }
        "graphicFrame" => {
            let x = xfrm_of(el)?;
            let part = blip(chart_of(el)?)?;
            if !bo_model::chart_part::is_chart_name(&part) {
                return None;
            }
            Some(chart_node(
                &part,
                &name,
                &descr(kid(el, "cNvPr")),
                pair(kid(x, "off"), "x", "y")?,
                pair(kid(x, "ext"), "cx", "cy")?,
                me,
            ))
        }
        "pic" => {
            let nv = kid(el, "nvPicPr").and_then(|n| kid(n, "cNvPr"));
            let own = own_name(nv).map_or_else(String::new, |n| esc(&n));
            let fill = kid(el, "blipFill")?;
            // A picture whose image is not in the package shows nothing.
            let id = kid(fill, "blip")?.attr("r:embed")?;
            blip(id)?;
            Some(format!(
                "<dsp:pic><dsp:nvPicPr><dsp:cNvPr id=\"{me}\" name=\"{own}\"{}/><dsp:cNvPicPr/></dsp:nvPicPr>{}{}</dsp:pic>",
                descr(nv),
                xml_of(&renamed(fill, "dsp:blipFill", blip)),
                xml_of(&renamed(kid(el, "spPr")?, "dsp:spPr", blip))
            ))
        }
        _ => None,
    }
}

/// The shapes of a `wpg:wgp` as a shape group's media (`dsp:drawing`); `None` unless it is a
/// group of shapes with text and pictures (anything else keeps the reader's previous handling).
/// `blip` gives the image part name of a relationship id of the part holding the drawing.
pub(crate) fn drawing_from_wgp(
    wgp: &XmlElement,
    blip: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<String> {
    let pr = kid(wgp, "grpSpPr")?;
    let mut body = String::new();
    let mut n = 0;
    let mut shapes = 0;
    for c in wgp.elements() {
        match c.local() {
            "cNvPr" | "cNvGrpSpPr" | "grpSpPr" | "extLst" => {}
            _ => {
                body.push_str(&d_node(c, &mut n, blip)?);
                shapes += 1;
            }
        }
    }
    if shapes == 0 {
        return None;
    }
    Some(drawing_xml(
        &xml_of(&renamed(pr, "dsp:grpSpPr", blip)),
        &body,
    ))
}

/// The things on a `wpc:wpc` as a canvas's media (`crate::canvas`); `size`: its extent. `blip` as
/// for [`drawing_from_wgp`], for ink giving the media name of its part. `None` when it shows
/// something the model does not hold.
pub(crate) fn drawing_from_wpc(
    wpc: &XmlElement,
    size: (i64, i64),
    blip: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<Vec<u8>> {
    let mut body = String::new();
    let mut n = 0;
    for c in crate::canvas::nodes(wpc)? {
        // ECMA-376 Part 3, §10.2.1: ink stands in a choice of its own.
        let c = if c.local() == "AlternateContent" {
            kid(c, "Choice")?.elements().next()?
        } else {
            c
        };
        if c.local() != "contentPart" {
            body.push_str(&d_node(c, &mut n, blip)?);
            continue;
        }
        n += 1;
        let (rid, x) = (crate::ink::rid_of(c)?, kid(c, "xfrm")?);
        let (left, top) = pair(kid(x, "off"), "x", "y")?;
        let (w, h) = pair(kid(x, "ext"), "cx", "cy")?;
        body.push_str(&crate::canvas::ink_node(&crate::canvas::CanvasInk {
            index: 0,
            part: blip(&rid)?,
            rect: [left, top, w, h],
            rotation: x.attr("rot").and_then(|v| v.parse().ok()).unwrap_or(0),
        }));
    }
    Some(crate::canvas::marked(
        &group_xfrm((0, 0), size, size),
        &body,
    ))
}

/// One drawing object taken out of a group ([`ungroup_shapes`]).
#[derive(Debug, Clone)]
pub struct Ungrouped {
    /// The shape, or the frame of a nested group (its media is in `group`).
    pub image: Image,
    /// Left and top in the group's frame (EMU).
    pub at: (i64, i64),
    /// Shape tree of a nested group.
    pub group: Option<Vec<u8>>,
}

pub(crate) fn drawing_xml(gr_pr: &str, body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<dsp:drawing xmlns:dgm=\"{DGM_NS}\" xmlns:dsp=\"{DSP_NS}\" xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr>{gr_pr}{body}</dsp:spTree></dsp:drawing>"
    )
}

/// §20.1.7.5 group xfrm: place and size of the group, and the space its shapes are laid out in.
pub(crate) fn group_xfrm((x, y): (i64, i64), (w, h): (i64, i64), (cw, ch): (i64, i64)) -> String {
    format!(
        "<dsp:grpSpPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{cw}\" cy=\"{ch}\"/></a:xfrm></dsp:grpSpPr>"
    )
}

/// `w:p` elements of a text box as a group holds them (alignment, line breaks and the runs'
/// font, size, colour, bold, italic, underline); `None` when it holds more than paragraphs.
/// Run properties are taken as they are: resolve styles first.
fn text_xml(blocks: &[Block]) -> Option<String> {
    let mut out = String::new();
    for b in blocks {
        let Block::Paragraph(p) = b else { return None };
        let jc = match p.props.align {
            Some(Alignment::Center) => "center",
            Some(Alignment::Right) => "right",
            Some(Alignment::Justify | Alignment::Distribute) => "both",
            _ => "left",
        };
        let _ = write!(out, "<w:p><w:pPr><w:jc w:val=\"{jc}\"/></w:pPr>");
        for r in p.runs.iter().filter(|r| r.props.del.is_none()) {
            let mut pr = String::new();
            if let Some(f) = &r.props.font {
                let _ = write!(pr, "<w:rFonts w:ascii=\"{}\"/>", esc(f));
            }
            if r.props.bold == Some(true) {
                pr.push_str("<w:b/>");
            }
            if r.props.italic == Some(true) {
                pr.push_str("<w:i/>");
            }
            if let Some(c) = r.props.color {
                let _ = write!(pr, "<w:color w:val=\"{}\"/>", c.to_hex());
            }
            if let Some(s) = r.props.size {
                let _ = write!(pr, "<w:sz w:val=\"{}\"/>", s.0);
            }
            if r.props.underline.is_some_and(|u| u != Underline::None) {
                pr.push_str("<w:u w:val=\"single\"/>");
            }
            let _ = write!(out, "<w:r><w:rPr>{pr}</w:rPr>");
            for c in &r.content {
                match c {
                    RunContent::LineBreak => out.push_str("<w:br/>"),
                    // Drawings and controls inside a text box have no place in a group.
                    RunContent::Image(_) => return None,
                    c => {
                        let mut s = String::new();
                        c.push_text(&mut s);
                        if !s.is_empty() {
                            let _ = write!(out, "<w:t>{}</w:t>", esc(&s));
                        }
                    }
                }
            }
            out.push_str("</w:r>");
        }
        out.push_str("</w:p>");
    }
    Some(out)
}

/// The shape tree (media of a [`bo_model::diagram::group_name`]) of a group of `size` EMU holding
/// `items`: shapes, text boxes and groups with their left and top in the group, bottom one first.
/// `None` when one of them has no place in a group: WordArt drawn along a path, a linked text box,
/// a text box holding a table, an extended chart, a diagram, an embedded object. `media` gives the shape tree of a group.
#[must_use]
pub fn group_shapes(
    items: &[(Image, (i64, i64))],
    size: (i64, i64),
    media: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let mut body = String::new();
    let mut n = 0;
    for (img, at) in items {
        let ext = (img.width.0, img.height.0);
        let name = img.label.as_ref().map_or("", |l| l.name.as_str());
        let Some(s) = &img.shape else {
            if bo_model::chart_part::is_chart_name(&img.media) {
                if bo_model::chart_part::is_chartex_xml(&media(&img.media)?) {
                    return None;
                }
                n += 1;
                let descr = if img.description.is_empty() {
                    String::new()
                } else {
                    format!(" descr=\"{}\"", esc(&img.description))
                };
                body.push_str(&chart_node(&img.media, &esc(name), &descr, *at, ext, n));
                continue;
            }
            if !bo_model::diagram::is_group_name(&img.media) {
                n += 1;
                body.push_str(&picture_node(img, *at, n)?);
                continue;
            }
            let bytes = media(&img.media)?;
            if crate::canvas::is_canvas(&bytes) {
                return None;
            }
            let root = bo_drawingml::dom::parse(&bytes, "/group.xml").ok()?;
            let tree = kid(&root, "spTree")?;
            let ch = child_space(tree).unwrap_or(ext);
            n += 1;
            let _ = write!(
                body,
                "<dsp:grpSp><dsp:nvGrpSpPr><dsp:cNvPr id=\"{n}\" name=\"{}\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr>{}",
                esc(name),
                group_xfrm(*at, ext, ch)
            );
            for c in tree.elements().filter(|c| is_node(c)) {
                body.push_str(&xml_of(c));
            }
            body.push_str("</dsp:grpSp>");
            continue;
        };
        if s.art.is_some() || s.text_link.is_some() {
            return None;
        }
        let text = match &s.text {
            Some(b) => Some(text_xml(b)?),
            None => None,
        };
        let fill = s
            .style
            .as_deref()
            .and_then(|st| st.picture.as_ref())
            .map(|p| p.media.as_str());
        let xml = crate::shape::shape_graphic(img, s, 0, text.as_deref(), fill);
        let dom = bo_drawingml::dom::parse(xml.as_bytes(), "/shape.xml").ok()?;
        let mut wsp = crate::shape::find_local(&dom, "wsp")?.clone();
        place(&mut wsp, *at);
        let mut cnv = XmlElement::new("wps:cNvPr");
        cnv.attrs = vec![("name".into(), name.to_owned())];
        wsp.children.insert(0, XmlNode::Element(cnv));
        body.push_str(&d_node(&wsp, &mut n, &mut |part| Some(part.to_owned()))?);
    }
    (n > 0).then(|| drawing_xml(&group_xfrm((0, 0), size, size), &body).into_bytes())
}

/// The shape, text box or group `img` as the clipboard of office programs has it (ECMA-376 Part 1,
/// §A.4.1 `CT_GvmlShape`, `CT_GvmlGroupShape`), pictures and charts in it named by their part.
/// `None` as for [`group_shapes`]; the text has the look its runs have of their own.
#[must_use]
pub fn canvas_shape(img: &Image, media: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<XmlElement> {
    let size = (img.width.0, img.height.0);
    let tree = group_shapes(&[(img.clone(), (0, 0))], size, media)?;
    let root = bo_drawingml::dom::parse(&tree, "/shape.xml").ok()?;
    let node = kid(&root, "spTree")?.elements().find(|c| is_node(c))?;
    canvas_node(node)
}

fn canvas_node(el: &XmlElement) -> Option<XmlElement> {
    let named = |e: &XmlElement| {
        let mut e = e.clone();
        e.name = format!("a:{}", e.local());
        e
    };
    let mut out = XmlElement::new(&format!("a:{}", el.local()));
    let mut add = |e: XmlElement| out.children.push(XmlNode::Element(e));
    match el.local() {
        "grpSp" => {
            for c in el.elements() {
                match c.local() {
                    "nvGrpSpPr" => add(about(c)),
                    "grpSpPr" => add(named(c)),
                    _ if is_node(c) => add(canvas_node(c)?),
                    _ => {}
                }
            }
        }
        "sp" => {
            add(about(kid(el, "nvSpPr")?));
            add(named(kid(el, "spPr")?));
            if let Some(t) = kid(el, "txBody") {
                // §20.1.2.2.41 txSp: the text in the box of the shape itself.
                let mut text = XmlElement::new("a:txSp");
                text.children = vec![
                    XmlNode::Element(named(t)),
                    XmlNode::Element(XmlElement::new("a:useSpRect")),
                ];
                add(text);
            }
            if let Some(s) = kid(el, "style") {
                add(named(s));
            }
        }
        "pic" => {
            add(about(kid(el, "nvPicPr")?));
            add(named(kid(el, "blipFill")?));
            add(named(kid(el, "spPr")?));
        }
        "graphicFrame" => {
            add(about(kid(el, "nvGraphicFramePr")?));
            add(named(kid(el, "graphic")?));
            add(named(kid(el, "xfrm")?));
        }
        _ => return None,
    }
    Some(out)
}

/// `nvSpPr` and the like with what is in it. A name is needed there.
fn about(el: &XmlElement) -> XmlElement {
    let mut out = XmlElement::new(&format!("a:{}", el.local()));
    for c in el.elements() {
        let mut c = c.clone();
        c.name = format!("a:{}", c.local());
        if c.local() == "cNvPr" && c.attr("name").is_none_or(str::is_empty) {
            let id = c.attr("id").unwrap_or("1").to_owned();
            c.attrs.retain(|(k, _)| k != "name");
            c.attrs.push(("name".into(), format!("Shape {id}")));
        }
        out.children.push(XmlNode::Element(c));
    }
    out
}

/// The picture `img` as a node of a shape tree, its image named by part. Its artistic effect is
/// kept as drawn, and a removed background stays removed; neither can be changed afterwards.
fn picture_node(img: &Image, at: (i64, i64), n: u32) -> Option<String> {
    if img.ole.is_some()
        || bo_model::chart_part::is_chart_name(&img.media)
        || bo_model::diagram::split_name(&img.media).is_some()
    {
        return None;
    }
    let mut f = img.format.as_deref().cloned().unwrap_or_default();
    let shown = f.artistic.take().and_then(|a| a.rendered);
    f.removal = None;
    f.svg = None;
    let name = img.label.as_ref().map_or("", |l| l.name.as_str());
    let descr = if img.description.is_empty() {
        String::new()
    } else {
        format!(" descr=\"{}\"", esc(&img.description))
    };
    let crop = img.crop.map_or_else(String::new, |[l, t, r, b]| {
        format!("<a:srcRect l=\"{l}\" t=\"{t}\" r=\"{r}\" b=\"{b}\"/>")
    });
    let mut turn = String::new();
    if img.rotation != 0 {
        let _ = write!(turn, " rot=\"{}\"", img.rotation);
    }
    if f.flip_h {
        turn.push_str(" flipH=\"1\"");
    }
    if f.flip_v {
        turn.push_str(" flipV=\"1\"");
    }
    let xml = format!(
        "<dsp:pic><dsp:nvPicPr><dsp:cNvPr id=\"{n}\" name=\"{}\"{descr}/><dsp:cNvPicPr/></dsp:nvPicPr><dsp:blipFill><a:blip xmlns:r=\"{R_NS}\" r:embed=\"{}\">{}</a:blip>{crop}<a:stretch><a:fillRect/></a:stretch></dsp:blipFill><dsp:spPr><a:xfrm{turn}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{}\"><a:avLst/></a:prstGeom>{}</dsp:spPr></dsp:pic>",
        esc(name),
        esc(shown.as_deref().unwrap_or(&img.media)),
        crate::picture::blip_children_xml(&f, None, None, None),
        at.0,
        at.1,
        img.width.0,
        img.height.0,
        esc(f.shape.as_deref().unwrap_or("rect")),
        crate::picstyle::sp_pr_xml(&f)
    );
    // Without the extensions of the colour changes: their prefixes are not declared here.
    let dom = bo_drawingml::dom::parse(xml.as_bytes(), "/picture.xml").ok()?;
    Some(xml_of(&renamed(&dom, "dsp:pic", &mut |part| {
        Some(part.to_owned())
    })))
}

/// Move the shape `el` to `at` in its group (§20.1.7.4 off).
fn place(el: &mut XmlElement, at: (i64, i64)) {
    for c in &mut el.children {
        let XmlNode::Element(e) = c else { continue };
        match e.local() {
            "off" => {
                e.attrs = vec![
                    ("x".into(), at.0.to_string()),
                    ("y".into(), at.1.to_string()),
                ];
                return;
            }
            "spPr" | "grpSpPr" | "xfrm" => place(e, at),
            _ => {}
        }
    }
}

pub(crate) fn pair(el: Option<&XmlElement>, a: &str, b: &str) -> Option<(i64, i64)> {
    let el = el?;
    Some((el.attr(a)?.parse().ok()?, el.attr(b)?.parse().ok()?))
}

/// Size the shapes of a group were laid out for (§20.1.7.2 chExt).
pub(crate) fn child_space(group: &XmlElement) -> Option<(i64, i64)> {
    let x = kid(group, "grpSpPr").and_then(|g| kid(g, "xfrm"))?;
    pair(kid(x, "chExt"), "cx", "cy").filter(|(w, h)| *w > 0 && *h > 0)
}

/// §21.1.2.2.6 `a:p` → a paragraph of a text box (the inverse of [`text_xml`]).
fn text_paragraph(p: &XmlElement) -> Paragraph {
    let align = match kid(p, "pPr").and_then(|pp| pp.attr("algn")) {
        Some("ctr") => Alignment::Center,
        Some("r") => Alignment::Right,
        Some("just" | "dist") => Alignment::Justify,
        _ => Alignment::Left,
    };
    let mut runs: Vec<Run> = Vec::new();
    for r in p.elements() {
        match r.local() {
            "r" | "fld" => {
                let rpr = kid(r, "rPr");
                let attr = |a: &str| rpr.and_then(|x| x.attr(a));
                let on = |a: &str| matches!(attr(a), Some("1" | "true")).then_some(true);
                let font = rpr
                    .and_then(|x| kid(x, "latin"))
                    .and_then(|f| f.attr("typeface"))
                    .filter(|f| !f.is_empty() && !f.starts_with('+'))
                    .map(str::to_owned);
                let props = RunProps {
                    font_east_asia: font.clone(),
                    font_cs: font.clone(),
                    font,
                    bold: on("b"),
                    italic: on("i"),
                    underline: attr("u")
                        .is_some_and(|u| u != "none")
                        .then_some(Underline::Single),
                    size: attr("sz")
                        .and_then(|v| v.parse::<u32>().ok())
                        .map(|v| HalfPoints((v / 50).max(2))),
                    color: rpr
                        .and_then(|x| kid(x, "solidFill"))
                        .and_then(|f| kid(f, "srgbClr"))
                        .and_then(|c| c.attr("val"))
                        .and_then(Color::from_hex),
                    ..RunProps::default()
                };
                let text = kid(r, "t").map(XmlElement::text).unwrap_or_default();
                runs.push(Run::text(text, props));
            }
            "br" => runs.push(Run {
                props: RunProps::default(),
                content: vec![RunContent::LineBreak],
            }),
            _ => {}
        }
    }
    // As the shapes of a group are laid out: no space around the paragraphs, single lines.
    let props = ParaProps {
        align: Some(align),
        space_before: Some(Twips(0)),
        space_after: Some(Twips(0)),
        line_spacing: Some(LineSpacing::Auto(240)),
        ..ParaProps::default()
    };
    Paragraph::new(props, runs)
}

/// The shapes of a group's media `drawing` shown in a frame of `size` EMU, bottom one first; a
/// nested group comes out as a group of its own. `None` when the tree cannot be read.
#[must_use]
pub fn ungroup_shapes(
    drawing: &[u8],
    size: (i64, i64),
    theme: Option<&bo_model::slide::Theme>,
) -> Option<Vec<Ungrouped>> {
    let root = bo_drawingml::dom::parse(drawing, "/group.xml").ok()?;
    let tree = kid(&root, "spTree")?;
    let ch = child_space(tree).unwrap_or(size);
    let k = (size.0 as f64 / ch.0 as f64, size.1 as f64 / ch.1 as f64);
    let mut out = Vec::new();
    for el in tree.elements().filter(|c| is_node(c)) {
        let nested = el.local() == "grpSp";
        let picture = el.local() == "pic";
        let ink = el.local() == "contentPart";
        let chart = el.local() == "graphicFrame";
        let nv = match el.local() {
            "grpSp" => "nvGrpSpPr",
            "pic" => "nvPicPr",
            "graphicFrame" => "nvGraphicFramePr",
            _ => "nvSpPr",
        };
        let x = xfrm_of(el)?;
        let (ox, oy) = pair(kid(x, "off"), "x", "y")?;
        let (cx, cy) = pair(kid(x, "ext"), "cx", "cy")?;
        let scale = |v: i64, k: f64| (v as f64 * k).round() as i64;
        let ext = (scale(cx, k.0), scale(cy, k.1));
        let mut image = Image {
            media: String::new(),
            width: Emu(ext.0),
            height: Emu(ext.1),
            anchor: None,
            crop: None,
            rotation: x.attr("rot").and_then(|v| v.parse().ok()).unwrap_or(0),
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            label: own_name(kid(el, nv).and_then(|n| kid(n, "cNvPr")))
                .and_then(|n| bo_model::ObjectLabel::read(&n, false)),
            src: None,
        };
        let group = if nested {
            // The shapes keep the space they were laid out for, moved to its corner.
            let (dx, dy) = pair(kid(x, "chOff"), "x", "y").unwrap_or((0, 0));
            let mut body = String::new();
            for c in el.elements().filter(|c| is_node(c)) {
                let mut c = c.clone();
                let off = pair(xfrm_of(&c).and_then(|x| kid(x, "off")), "x", "y")?;
                place(&mut c, (off.0 - dx, off.1 - dy));
                body.push_str(&xml_of(&c));
            }
            let space = child_space(el).unwrap_or((cx, cy));
            Some(drawing_xml(&group_xfrm((0, 0), ext, space), &body).into_bytes())
        } else if chart {
            chart_of(el)?.clone_into(&mut image.media);
            kid(el, nv)
                .and_then(|n| kid(n, "cNvPr"))
                .and_then(|c| c.attr("descr"))
                .unwrap_or_default()
                .clone_into(&mut image.description);
            None
        } else if ink {
            el.attr("r:id")?.clone_into(&mut image.media);
            None
        } else if picture {
            let p = crate::picture::props_of(el);
            image.media = p.embed?;
            image.crop = p.crop;
            image.format = (p.format != PictureFormat::default()).then(|| Box::new(p.format));
            kid(el, nv)
                .and_then(|n| kid(n, "cNvPr"))
                .and_then(|c| c.attr("descr"))
                .unwrap_or_default()
                .clone_into(&mut image.description);
            None
        } else {
            let mut id = 1;
            let xml = w_node(el, &mut id, &mut |part| Some(part.to_owned()));
            let wsp = bo_drawingml::dom::parse(xml.as_bytes(), "/shape.xml").ok()?;
            let mut shape = crate::shape::shape_from_wsp(&wsp, theme);
            shape.text_link = None;
            shape.text = kid(el, "txBody").map(|b| {
                b.elements()
                    .filter(|p| p.local() == "p")
                    .map(|p| Block::Paragraph(text_paragraph(p)))
                    .collect()
            });
            image.shape = Some(Box::new(shape));
            None
        };
        out.push(Ungrouped {
            image,
            at: (scale(ox, k.0), scale(oy, k.1)),
            group,
        });
    }
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const DRAWING: &str = r#"<dsp:drawing xmlns:dgm="d" xmlns:dsp="http://schemas.microsoft.com/office/drawing/2008/diagram" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="r"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id="0" name=""/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="4000" cy="2000"/><a:chOff x="0" y="0"/><a:chExt cx="4000" cy="2000"/></a:xfrm></dsp:grpSpPr><dsp:sp modelId="1"><dsp:nvSpPr><dsp:cNvPr id="1" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="1000" cy="500"/></a:xfrm><a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val="1F6FB2"/></a:solidFill><a:ln w="12700"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:ln></dsp:spPr><dsp:txBody><a:bodyPr anchor="ctr" wrap="square"><a:normAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="vi-VN" sz="1400" b="1"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>Bước &amp; 1</a:t></a:r></a:p></dsp:txBody></dsp:sp><dsp:sp modelId="2"><dsp:nvSpPr><dsp:cNvPr id="2" name=""/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm><a:off x="2000" y="0"/><a:ext cx="500" cy="500"/></a:xfrm><a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom><a:blipFill><a:blip r:embed="/word/media/image7.png"/><a:stretch><a:fillRect/></a:stretch></a:blipFill></dsp:spPr></dsp:sp></dsp:spTree></dsp:drawing>"#;

    // source: [MS-ODRAWXML] wordprocessingGroup (wgp: cNvGrpSpPr, grpSpPr, wsp…) and
    // wordprocessingShape (wsp: cNvPr, cNvSpPr, spPr, style, txbx, bodyPr); ECMA-376 Part 1,
    // §17.17.1 txbxContent, §17.3.2 run properties (sz in half-points).
    #[test]
    fn a_group_goes_to_the_clipboard_with_its_text() {
        let mut img = Image {
            media: bo_model::diagram::group_name("/word", 1),
            width: Emu(8000),
            height: Emu(4000),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            label: None,
            src: None,
        };
        let media = |_: &str| Some(DRAWING.as_bytes().to_vec());
        let x = xml_of(&canvas_shape(&img, &media).unwrap());
        assert!(x.starts_with("<a:grpSp><a:nvGrpSpPr><a:cNvPr "), "{x}");
        assert!(!x.contains("dsp:") && !x.contains("name=\"\""), "{x}");
        assert!(x.contains("<a:txSp><a:txBody><a:bodyPr "), "{x}");
        assert!(x.contains("Bước &amp; 1") && x.contains("</a:txBody><a:useSpRect/></a:txSp>"));
        assert!(x.contains("r:embed=\"/word/media/image7.png\""), "{x}");
        // Nothing to show.
        img.media = "/word/media/none.bin".into();
        img.ole = Some(Box::default());
        assert!(canvas_shape(&img, &media).is_none());
    }

    #[test]
    fn spacing_of_grouped_text_is_read_and_written_back() {
        for (spacing, inner) in [
            (
                r#"w:before="0" w:after="0" w:line="240" w:lineRule="auto""#,
                "",
            ),
            (
                r#"w:before="120" w:after="160" w:line="259" w:lineRule="auto""#,
                r#"<a:lnSpc><a:spcPct val="107916"/></a:lnSpc><a:spcBef><a:spcPts val="600"/></a:spcBef><a:spcAft><a:spcPts val="800"/></a:spcAft>"#,
            ),
            (
                r#"w:before="0" w:after="0" w:line="300" w:lineRule="exact""#,
                r#"<a:lnSpc><a:spcPts val="1500"/></a:lnSpc>"#,
            ),
        ] {
            let parse = |xml: String| bo_drawingml::dom::parse(xml.as_bytes(), "/x").unwrap();
            let w = parse(format!(
                r#"<w:p xmlns:w="w"><w:pPr><w:spacing {spacing}/></w:pPr></w:p>"#
            ));
            let a = a_paragraph(&w);
            assert!(
                a.contains(&format!(
                    "algn=\"l\"{}",
                    if inner.is_empty() { "/>" } else { ">" }
                )),
                "{a}"
            );
            assert!(a.contains(inner), "{a}");
            let a = parse(a.replacen("<a:p>", r#"<a:p xmlns:a="a">"#, 1));
            assert!(w_paragraph(&a).contains(&format!("<w:spacing {spacing}/>")));
        }
    }

    #[test]
    fn a_shape_tree_is_written_as_a_group_and_read_back() {
        let mut id = 5;
        let mut rel = |name: &str| Some(format!("rId-of-{}", name.rsplit('/').next().unwrap()));
        let g = group_graphic(DRAWING.as_bytes(), (8000, 4000), &mut id, &mut rel).unwrap();
        assert_eq!(id, 7, "two drawing ids taken");
        assert!(g.starts_with(&format!(
            "<a:graphic xmlns:a=\"{A_NS}\"><a:graphicData uri=\"{WPG_NS}\"><wpg:wgp "
        )));
        // The frame is twice the size the shapes were laid out for: the child space scales them.
        assert!(g.contains(
            r#"<a:ext cx="8000" cy="4000"/><a:chOff x="0" y="0"/><a:chExt cx="4000" cy="2000"/>"#
        ));
        assert!(g.contains(
            r#"<wps:wsp><wps:cNvPr id="5" name="Shape 5"/><wps:cNvSpPr/><wps:spPr><a:xfrm>"#
        ));
        // 14 pt bold white centred text as WordprocessingML: sz 28 half-points.
        assert!(g.contains(r#"<wps:txbx><w:txbxContent><w:p><w:pPr><w:spacing w:before="0" w:after="0" w:line="240" w:lineRule="auto"/><w:jc w:val="center"/></w:pPr><w:r><w:rPr><w:b/><w:color w:val="FFFFFF"/><w:sz w:val="28"/><w:szCs w:val="28"/></w:rPr><w:t xml:space="preserve">Bước &amp; 1</w:t></w:r></w:p></w:txbxContent></wps:txbx><wps:bodyPr anchor="ctr" wrap="square"><a:normAutofit/></wps:bodyPr></wps:wsp>"#), "{g}");
        // The picture fill names a relationship; a shape without text still has its bodyPr.
        assert!(g.contains(&format!(
            r#"<a:blip xmlns:r="{R_NS}" r:embed="rId-of-image7.png"/>"#
        )));
        assert!(g.ends_with(
            "</a:blipFill></wps:spPr><wps:bodyPr/></wps:wsp></wpg:wgp></a:graphicData></a:graphic>"
        ));
        // Read back: the same shapes, text and picture (by part name).
        let dom = bo_drawingml::dom::parse(
            format!("<x xmlns:w=\"w\" xmlns:a=\"a\">{g}</x>")
                .replace("xmlns:a=\"http", "xmlns:a2=\"http")
                .as_bytes(),
            "/x",
        )
        .unwrap();
        let wgp = crate::shape::find_local(&dom, "wgp").unwrap();
        let mut back =
            |rid: &str| Some(format!("/word/media/{}", rid.trim_start_matches("rId-of-")));
        let d = drawing_from_wgp(wgp, &mut back).unwrap();
        assert!(d.contains(r#"<a:chExt cx="4000" cy="2000"/>"#));
        assert!(d.contains(r#"<a:prstGeom prst="roundRect">"#));
        assert!(d.contains(r#"<a:p><a:pPr algn="ctr"/><a:r><a:rPr lang="vi-VN" sz="1400" b="1"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>Bước &amp; 1</a:t></a:r></a:p>"#), "{d}");
        assert!(d.contains(r#"r:embed="/word/media/image7.png""#));
        // A picture without an image is not taken.
        let other = bo_drawingml::dom::parse(
            br#"<wpg:wgp xmlns:wpg="g" xmlns:pic="p"><wpg:cNvGrpSpPr/><wpg:grpSpPr/><pic:pic/></wpg:wgp>"#,
            "/x",
        )
        .unwrap();
        assert!(drawing_from_wgp(&other, &mut back).is_none());
        let empty = bo_drawingml::dom::parse(
            br#"<wpg:wgp xmlns:wpg="g"><wpg:cNvGrpSpPr/><wpg:grpSpPr/></wpg:wgp>"#,
            "/x",
        )
        .unwrap();
        assert!(drawing_from_wgp(&empty, &mut back).is_none());
    }

    // ECMA-376 Part 1, §20.2.2.5 pic in a group: crop, turn, border and alternative text.
    #[test]
    fn a_picture_in_a_group_is_written_and_comes_out_again() {
        let img = Image {
            media: "/word/media/a&b.png".into(),
            width: Emu(2000),
            height: Emu(1000),
            anchor: None,
            crop: Some([1000, 0, 2000, 0]),
            rotation: 5_400_000,
            description: "Two \"cats\"".into(),
            shape: None,
            format: Some(Box::new(PictureFormat {
                flip_h: true,
                shape: Some("ellipse".into()),
                ..PictureFormat::default()
            })),
            ole: None,
            label: None,
            src: None,
        };
        let items = [(img.clone(), (0, 0)), (img, (3000, 500))];
        let tree = group_shapes(&items, (5000, 1500), &|_| None).unwrap();
        let mut id = 1;
        let g = group_graphic(&tree, (5000, 1500), &mut id, &mut |_| Some("rId9".into())).unwrap();
        assert_eq!(g.matches("<pic:pic ").count(), 2, "{g}");
        assert!(g.contains("r:embed=\"rId9\""), "{g}");
        let dom = bo_drawingml::dom::parse(g.as_bytes(), "/x").unwrap();
        let wgp = crate::shape::find_local(&dom, "wgp").unwrap();
        let back = drawing_from_wgp(wgp, &mut |_| {
            Some("/word/media/a&amp;b.png".replace("&amp;", "&"))
        });
        let out = ungroup_shapes(back.unwrap().as_bytes(), (10_000, 3000), None).unwrap();
        assert_eq!(out.len(), 2);
        let p = &out[1];
        assert_eq!(p.at, (6000, 1000));
        assert_eq!((p.image.width.0, p.image.height.0), (4000, 2000));
        assert_eq!(p.image.media, "/word/media/a&b.png");
        assert_eq!(p.image.crop, Some([1000, 0, 2000, 0]));
        assert_eq!(p.image.rotation, 5_400_000);
        assert_eq!(p.image.description, "Two \"cats\"");
        let f = p.image.format.as_deref().unwrap();
        assert!(f.flip_h);
        assert_eq!(f.shape.as_deref(), Some("ellipse"));
    }

    // ECMA-376 Part 1, §20.1.9.8 custGeom: a freeform in a group.
    #[test]
    fn a_freeform_in_a_group_keeps_its_path() {
        let geom = r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="r" b="b"/><a:pathLst><a:path w="10" h="5"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="10" y="5"/></a:lnTo></a:path></a:pathLst></a:custGeom>"#;
        let xml = DRAWING.replace(
            r#"<a:prstGeom prst="roundRect"><a:avLst/></a:prstGeom>"#,
            geom,
        );
        let out = ungroup_shapes(xml.as_bytes(), (4000, 2000), None).unwrap();
        let cust = out[0].image.shape.as_ref().unwrap();
        assert!(cust.style.as_ref().is_some_and(|s| s.cust_geom.is_some()));
        let items: Vec<_> = out.into_iter().map(|u| (u.image, u.at)).collect();
        let tree = group_shapes(&items, (4000, 2000), &|_| None).unwrap();
        assert!(String::from_utf8(tree)
            .unwrap()
            .contains(r#"<a:pt x="10" y="5"/>"#));
    }
}
