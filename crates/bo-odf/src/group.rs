//! Groups of shapes in text documents.
//!
//! In the document model a group of shapes is a picture whose media
//! ([`bo_model::diagram::group_name`]) holds the shapes as a DrawingML shape tree in the form of a
//! diagram drawing part (`dsp:drawing`, [MS-ODRAWXML]; ECMA-376 Part 1, §20.1.2.2.22 grpSp,
//! §20.1.2.2.33 sp). ODF writes a group as `draw:g` (ODF 1.3 Part 3, §10.3.15) holding its
//! shapes, each placed by `svg:x` / `svg:y` from the group's anchor. Between the two the shapes
//! travel as [`Member`]s: a preset shape with its fill, outline, flip and text, and its box in EMU
//! of the group's frame. Nested groups are flattened into their shapes.

use crate::dom::{self, Element, Node};
use bo_model::{
    Alignment, Block, Color, Emu, HalfPoints, ParaProps, Paragraph, Run, RunContent, RunProps,
    Shape, ShapeLine, TextAnchor,
};
use std::fmt::Write as _;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const DSP: &str = "http://schemas.microsoft.com/office/drawing/2008/diagram";
const DGM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// One shape of a group: its box in EMU of the group's frame (origin at the frame's top left).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub shape: Shape,
}

/// Maps child coordinates of a group to the frame: `frame = child * scale + offset`.
#[derive(Clone, Copy)]
struct Xf {
    sx: f64,
    sy: f64,
    tx: f64,
    ty: f64,
}

impl Xf {
    fn x(self, v: f64) -> f64 {
        v * self.sx + self.tx
    }
    fn y(self, v: f64) -> f64 {
        v * self.sy + self.ty
    }
}

fn kid<'a>(e: &'a Element, ns: &str, name: &str) -> Option<&'a Element> {
    e.child(ns, name)
}

fn num(e: &Element, name: &str) -> Option<f64> {
    e.attr("", name)?.parse::<f64>().ok()
}

/// §20.1.7.6 xfrm: (off, ext, chOff, chExt).
#[allow(clippy::type_complexity)]
fn xfrm(e: Option<&Element>) -> Option<((f64, f64), (f64, f64), Option<((f64, f64), (f64, f64))>)> {
    let x = e?;
    let pair = |n: &str, a: &str, b: &str| {
        let c = kid(x, A, n)?;
        Some((num(c, a)?, num(c, b)?))
    };
    let off = pair("off", "x", "y").unwrap_or((0.0, 0.0));
    let ext = pair("ext", "cx", "cy")?;
    let ch = pair("chOff", "x", "y")
        .zip(pair("chExt", "cx", "cy"))
        .filter(|(_, (w, h))| *w > 0.0 && *h > 0.0);
    Some((off, ext, ch))
}

/// `a:srgbClr` of a fill element (§20.1.2.3.32); other colour kinds are not resolved here.
fn srgb(fill: Option<&Element>) -> Option<Color> {
    kid(fill?, A, "srgbClr")
        .and_then(|c| c.attr("", "val"))
        .and_then(Color::from_hex)
}

fn text_of(e: &Element) -> String {
    e.children
        .iter()
        .filter_map(|n| match n {
            Node::Text(t) => Some(t.as_str()),
            Node::Element(_) => None,
        })
        .collect()
}

/// §21.1.2.2.6 `a:p` → a paragraph of the model (alignment; runs' text, size, colour, bold,
/// italic).
fn paragraph(p: &Element) -> Paragraph {
    let align = match kid(p, A, "pPr").and_then(|x| x.attr("", "algn")) {
        Some("ctr") => Some(Alignment::Center),
        Some("r") => Some(Alignment::Right),
        Some("just") => Some(Alignment::Justify),
        Some("l") => Some(Alignment::Left),
        _ => None,
    };
    let mut runs = Vec::new();
    for r in p.elements() {
        match r.name.as_str() {
            "r" | "fld" => {
                let rpr = kid(r, A, "rPr");
                let on = |n: &str| {
                    rpr.and_then(|x| x.attr("", n))
                        .map(|v| v == "1" || v == "true")
                };
                let props = RunProps {
                    bold: on("b"),
                    italic: on("i"),
                    // `sz` in hundredths of a point (§21.1.2.3.9).
                    size: rpr
                        .and_then(|x| x.attr("", "sz"))
                        .and_then(|v| v.parse::<u32>().ok())
                        .map(|v| HalfPoints((v / 50).max(2))),
                    color: srgb(rpr.and_then(|x| kid(x, A, "solidFill"))),
                    ..RunProps::default()
                };
                let text = kid(r, A, "t").map(text_of).unwrap_or_default();
                runs.push(Run::text(&text, props));
            }
            "br" => runs.push(Run {
                props: RunProps::default(),
                content: vec![RunContent::LineBreak],
            }),
            _ => {}
        }
    }
    Paragraph::new(
        ParaProps {
            align,
            ..ParaProps::default()
        },
        runs,
    )
}

/// One `dsp:sp` with a preset geometry as a member.
fn member(sp: &Element, xf: Xf) -> Option<Member> {
    let pr = kid(sp, DSP, "spPr")?;
    let preset = kid(pr, A, "prstGeom")?.attr("", "prst")?.to_owned();
    let xfrm_el = kid(pr, A, "xfrm");
    let ((ox, oy), (cx, cy), _) = xfrm(xfrm_el)?;
    let flag = |n: &str| {
        xfrm_el
            .and_then(|x| x.attr("", n))
            .is_some_and(|v| v == "1" || v == "true")
    };
    let line = kid(pr, A, "ln").and_then(|ln| {
        if kid(ln, A, "noFill").is_some() {
            return None;
        }
        Some(ShapeLine {
            width: Emu(ln
                .attr("", "w")
                .and_then(|w| w.parse().ok())
                .unwrap_or(9525)),
            color: srgb(kid(ln, A, "solidFill"))?,
            dash: None,
        })
    });
    let body = kid(sp, DSP, "txBody");
    let body_pr = body.and_then(|b| kid(b, A, "bodyPr"));
    let inset = |n: &str, d: i64| {
        Emu(body_pr
            .and_then(|b| b.attr("", n))
            .and_then(|v| v.parse().ok())
            .unwrap_or(d))
    };
    let paras: Vec<Block> = body
        .map(|b| {
            b.elements()
                .filter(|p| p.is(A, "p"))
                .map(|p| Block::Paragraph(paragraph(p)))
                .collect()
        })
        .unwrap_or_default();
    #[allow(clippy::cast_possible_truncation)]
    let r = |v: f64| v.round() as i64;
    Some(Member {
        x: r(xf.x(ox)),
        y: r(xf.y(oy)),
        width: r(cx * xf.sx),
        height: r(cy * xf.sy),
        shape: Shape {
            preset,
            fill: srgb(kid(pr, A, "solidFill")),
            line,
            flip_h: flag("flipH"),
            flip_v: flag("flipV"),
            text: (!paras.is_empty()).then_some(paras),
            insets: [
                inset("lIns", 91_440),
                inset("tIns", 45_720),
                inset("rIns", 91_440),
                inset("bIns", 45_720),
            ],
            anchor: match body_pr.and_then(|b| b.attr("", "anchor")) {
                Some("ctr") => TextAnchor::Center,
                Some("b") => TextAnchor::Bottom,
                _ => TextAnchor::Top,
            },
            ..Shape::default()
        },
    })
}

fn walk(tree: &Element, xf: Xf, depth: usize, out: &mut Vec<Member>) {
    if depth > 32 {
        return;
    }
    for c in tree.elements() {
        if c.is(DSP, "sp") {
            out.extend(member(c, xf));
        } else if c.is(DSP, "grpSp") {
            let Some(((ox, oy), (cx, cy), ch)) =
                xfrm(kid(c, DSP, "grpSpPr").and_then(|g| kid(g, A, "xfrm")))
            else {
                continue;
            };
            let ((chx, chy), (chw, chh)) = ch.unwrap_or(((0.0, 0.0), (cx, cy)));
            if chw <= 0.0 || chh <= 0.0 {
                continue;
            }
            let sx = cx / chw;
            let sy = cy / chh;
            let inner = Xf {
                sx: xf.sx * sx,
                sy: xf.sy * sy,
                tx: xf.x(ox - chx * sx),
                ty: xf.y(oy - chy * sy),
            };
            walk(c, inner, depth + 1, out);
        }
    }
}

/// The shapes of shape group `drawing` (a `dsp:drawing`) placed in a frame of `frame` EMU;
/// `None` when the drawing cannot be read or holds no preset shape.
pub(crate) fn members(drawing: &[u8], frame: (i64, i64)) -> Option<Vec<Member>> {
    let root = dom::parse(drawing, "group.xml").ok()?;
    let tree = kid(&root, DSP, "spTree")?;
    #[allow(clippy::cast_precision_loss)]
    let (fw, fh) = (frame.0 as f64, frame.1 as f64);
    // The child space: the size the shapes were laid out for.
    let (cw, ch) = xfrm(kid(tree, DSP, "grpSpPr").and_then(|g| kid(g, A, "xfrm")))
        .and_then(|(_, _, c)| c)
        .map_or((fw, fh), |(_, ext)| ext);
    let (sx, sy) = if cw > 0.0 && ch > 0.0 {
        (fw / cw, fh / ch)
    } else {
        (1.0, 1.0)
    };
    let mut out = Vec::new();
    walk(
        tree,
        Xf {
            sx,
            sy,
            tx: 0.0,
            ty: 0.0,
        },
        0,
        &mut out,
    );
    (!out.is_empty()).then_some(out)
}

fn esc(s: &str) -> String {
    dom::escape(s)
}

/// A paragraph of the model → `a:p` (the inverse of [`paragraph`]).
fn a_paragraph(out: &mut String, p: &Paragraph) {
    let algn = match p.props.align {
        Some(Alignment::Center) => "ctr",
        Some(Alignment::Right) => "r",
        Some(Alignment::Justify | Alignment::Distribute) => "just",
        _ => "l",
    };
    let _ = write!(out, "<a:p><a:pPr algn=\"{algn}\"/>");
    for r in &p.runs {
        let mut attrs = String::from(" lang=\"vi-VN\"");
        if let Some(s) = r.props.size {
            let _ = write!(attrs, " sz=\"{}\"", s.0 * 50);
        }
        if r.props.bold == Some(true) {
            attrs.push_str(" b=\"1\"");
        }
        if r.props.italic == Some(true) {
            attrs.push_str(" i=\"1\"");
        }
        let fill = r.props.color.map_or_else(String::new, |c| {
            format!(
                "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                c.to_hex()
            )
        });
        let mut text = String::new();
        let flush = |out: &mut String, text: &mut String| {
            if !text.is_empty() {
                let _ = write!(
                    out,
                    "<a:r><a:rPr{attrs}>{fill}</a:rPr><a:t>{}</a:t></a:r>",
                    esc(text)
                );
                text.clear();
            }
        };
        for c in &r.content {
            match c {
                RunContent::Text(t) => text.push_str(t),
                RunContent::Tab => text.push('\t'),
                RunContent::LineBreak => {
                    flush(out, &mut text);
                    out.push_str("<a:br/>");
                }
                _ => {}
            }
        }
        flush(out, &mut text);
    }
    out.push_str("</a:p>");
}

/// The shape group media (`dsp:drawing`) of `members`, whose frame is `frame` EMU.
pub(crate) fn drawing(members: &[Member], frame: (i64, i64)) -> String {
    let (fw, fh) = frame;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<dsp:drawing xmlns:dgm=\"{DGM}\" xmlns:dsp=\"{DSP}\" xmlns:a=\"{A}\" xmlns:r=\"{R}\"><dsp:spTree><dsp:nvGrpSpPr><dsp:cNvPr id=\"0\" name=\"\"/><dsp:cNvGrpSpPr/></dsp:nvGrpSpPr><dsp:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{fw}\" cy=\"{fh}\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"{fw}\" cy=\"{fh}\"/></a:xfrm></dsp:grpSpPr>"
    );
    for (i, m) in members.iter().enumerate() {
        let id = i + 1;
        let s = &m.shape;
        let mut flips = String::new();
        if s.flip_h {
            flips.push_str(" flipH=\"1\"");
        }
        if s.flip_v {
            flips.push_str(" flipV=\"1\"");
        }
        let _ = write!(
            out,
            "<dsp:sp modelId=\"{id}\"><dsp:nvSpPr><dsp:cNvPr id=\"{id}\" name=\"\"/><dsp:cNvSpPr/></dsp:nvSpPr><dsp:spPr><a:xfrm{flips}><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm><a:prstGeom prst=\"{}\"><a:avLst/></a:prstGeom>",
            m.x,
            m.y,
            m.width,
            m.height,
            esc(&s.preset)
        );
        match s.fill {
            Some(c) => {
                let _ = write!(
                    out,
                    "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
                    c.to_hex()
                );
            }
            None => out.push_str("<a:noFill/>"),
        }
        match &s.line {
            Some(l) => {
                let _ = write!(
                    out,
                    "<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:ln>",
                    l.width.0,
                    l.color.to_hex()
                );
            }
            None => out.push_str("<a:ln><a:noFill/></a:ln>"),
        }
        out.push_str("</dsp:spPr>");
        if let Some(blocks) = &s.text {
            let anchor = match s.anchor {
                TextAnchor::Top => "t",
                TextAnchor::Center => "ctr",
                TextAnchor::Bottom => "b",
            };
            let [l, t, r, b] = s.insets;
            let _ = write!(
                out,
                "<dsp:txBody><a:bodyPr wrap=\"square\" lIns=\"{}\" tIns=\"{}\" rIns=\"{}\" bIns=\"{}\" anchor=\"{anchor}\"/><a:lstStyle/>",
                l.0, t.0, r.0, b.0
            );
            let mut any = false;
            for b in blocks {
                if let Block::Paragraph(p) = b {
                    a_paragraph(&mut out, p);
                    any = true;
                }
            }
            if !any {
                out.push_str("<a:p/>");
            }
            out.push_str("</dsp:txBody>");
        }
        out.push_str("</dsp:sp>");
    }
    out.push_str("</dsp:spTree></dsp:drawing>");
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // source: [MS-ODRAWXML] diagram drawing (dsp:drawing/dsp:spTree); ECMA-376 Part 1,
    // §20.1.7.6 xfrm (chOff/chExt scale the children of a group).
    #[test]
    fn nested_groups_are_flattened_into_the_frame() {
        let xml = format!(
            r#"<dsp:drawing xmlns:dsp="{DSP}" xmlns:a="{A}"><dsp:spTree><dsp:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="4000" cy="2000"/><a:chOff x="0" y="0"/><a:chExt cx="4000" cy="2000"/></a:xfrm></dsp:grpSpPr><dsp:grpSp><dsp:grpSpPr><a:xfrm><a:off x="1000" y="0"/><a:ext cx="2000" cy="1000"/><a:chOff x="0" y="0"/><a:chExt cx="1000" cy="500"/></a:xfrm></dsp:grpSpPr><dsp:sp><dsp:spPr><a:xfrm><a:off x="100" y="100"/><a:ext cx="200" cy="100"/></a:xfrm><a:prstGeom prst="ellipse"/><a:solidFill><a:srgbClr val="FF0000"/></a:solidFill></dsp:spPr></dsp:sp></dsp:grpSp></dsp:spTree></dsp:drawing>"#
        );
        // The frame is twice the child space: everything doubles.
        let m = members(xml.as_bytes(), (8000, 4000)).unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(
            (m[0].x, m[0].y, m[0].width, m[0].height),
            (2400, 400, 800, 400)
        );
        assert_eq!(m[0].shape.preset, "ellipse");
        assert_eq!(m[0].shape.fill, Color::from_hex("FF0000"));
    }

    #[test]
    fn members_survive_a_drawing() {
        let shape = Shape {
            preset: "roundRect".into(),
            fill: Color::from_hex("1F6FB2"),
            line: Some(ShapeLine {
                width: Emu(12_700),
                color: Color::from_hex("FFFFFF").unwrap(),
                dash: None,
            }),
            flip_h: true,
            text: Some(vec![Block::Paragraph(Paragraph::new(
                ParaProps {
                    align: Some(Alignment::Center),
                    ..ParaProps::default()
                },
                vec![Run::text(
                    "Bước & 1",
                    RunProps {
                        bold: Some(true),
                        size: Some(HalfPoints(28)),
                        color: Color::from_hex("FFFFFF"),
                        ..RunProps::default()
                    },
                )],
            ))]),
            insets: [Emu(91_440), Emu(45_720), Emu(91_440), Emu(45_720)],
            anchor: TextAnchor::Center,
            ..Shape::default()
        };
        let ms = vec![
            Member {
                x: 0,
                y: 0,
                width: 1000,
                height: 500,
                shape: shape.clone(),
            },
            Member {
                x: 2000,
                y: 100,
                width: 500,
                height: 500,
                shape: Shape {
                    preset: "ellipse".into(),
                    insets: shape.insets,
                    ..Shape::default()
                },
            },
        ];
        let xml = drawing(&ms, (2500, 600));
        assert_eq!(members(xml.as_bytes(), (2500, 600)).unwrap(), ms);
    }
}
