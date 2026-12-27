//! Equations on slides (`docs/parity/BACKLOG.md` CORE-MATH-009): insert one, read the ones of a
//! box back in the linear format and change their content. An equation is an Office Math zone
//! (ECMA-376 Part 1, §22.1.2.77 oMath) in an `a14:m` of a paragraph ([MS-ODRAWXML] 2.6); the box
//! stands in an `mc:AlternateContent` (ECMA-376 Part 3, §10.2.1) whose fallback shows the linear
//! text to applications without equations.

use bo_model::slide::{Shape, ShapeNode, TextRun, XmlElement, XmlNode};
use serde_json::{json, Value};

use super::ops::Tx;
use super::{build, node_clone, text_target, EditError, SlideSel, R};
use crate::equation as eq;

/// Longest equation taken from a dialog.
const MAX_TEXT: usize = 10_000;
/// Size of a new equation in points, as of new text boxes.
const SIZE: f32 = 18.0;

/// The `a14:m` elements of a shape's text, in reading order.
fn zones(s: &Shape) -> impl Iterator<Item = &XmlElement> {
    s.text
        .iter()
        .flat_map(|t| &t.paragraphs)
        .flat_map(|p| &p.runs)
        .filter_map(|r| match r {
            TextRun::Other(el) if el.local() == "m" => Some(el),
            _ => None,
        })
}

/// The math zone of an `a14:m` as XML.
pub(crate) fn omml(m: &XmlElement) -> Option<String> {
    let zone = m
        .elements()
        .find(|e| matches!(e.local(), "oMathPara" | "oMath"))?;
    let mut xml = String::new();
    bo_drawingml::dom::write_element(zone, &mut xml);
    Some(xml)
}

/// Answer of `equation`: the equations of shape `s` and the templates of new ones.
pub(super) fn describe(
    id: Option<u32>,
    s: Option<&Shape>,
    fonts: &mut bo_text::FontManager,
) -> Value {
    let items: Vec<Value> = s
        .into_iter()
        .flat_map(zones)
        .map(|m| {
            omml(m)
                .and_then(|x| eq::info(&x, false))
                .map_or(Value::Null, |i| json!(i))
        })
        .collect();
    json!({
        "id": id,
        "items": items,
        "templates": eq::templates(fonts),
    })
}

/// Run properties of a new equation (§21.1.2.3.9 rPr) of `size` points: the math font, letters
/// in italic.
pub(crate) fn new_props(size: f32) -> Option<XmlElement> {
    build::parse(&format!(
        r#"<a:rPr lang="{}" sz="{}" i="1" dirty="0"><a:latin typeface="Cambria Math"/></a:rPr>"#,
        build::LANG,
        (size * 100.0) as i32,
    ))
}

/// The DrawingML run properties of the first run of a zone: its size, colour and language.
pub(crate) fn props_of(e: &XmlElement) -> Option<XmlElement> {
    e.elements().find_map(|c| {
        if e.local() == "r" && c.name == "a:rPr" {
            Some(c.clone())
        } else {
            props_of(c)
        }
    })
}

/// Gives every math run without DrawingML properties `props`; they stand after `m:rPr`
/// (§22.1.2.98 r).
fn stamp(e: &mut XmlElement, props: &XmlElement) {
    if e.name == "m:r" {
        if !e.elements().any(|c| c.name == "a:rPr") {
            let after = usize::from(
                matches!(e.children.first(), Some(XmlNode::Element(c)) if c.name == "m:rPr"),
            );
            e.children.insert(after, XmlNode::Element(props.clone()));
        }
        return;
    }
    for c in &mut e.children {
        if let XmlNode::Element(c) = c {
            stamp(c, props);
        }
    }
}

/// `text` as the math zone of a slide, its runs with `props`.
pub(crate) fn zone(
    text: &str,
    latex: bool,
    display: bool,
    props: Option<&XmlElement>,
) -> R<XmlElement> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_TEXT {
        return Err(EditError::Refused("badText"));
    }
    let mut z =
        build::parse(&eq::build(text, latex, display)).ok_or(EditError::Refused("build"))?;
    if let Some(p) = props {
        stamp(&mut z, p);
    }
    Ok(z)
}

/// The box of a choice as its fallback shows it: each equation is a run of its linear text.
fn plain(e: &mut XmlElement) {
    for c in &mut e.children {
        let XmlNode::Element(c) = c else { continue };
        if c.local() != "m" {
            plain(c);
            continue;
        }
        let linear = omml(c).and_then(|x| eq::info(&x, false)).map(|i| i.linear);
        let rpr = props_of(c).map_or_else(String::new, |p| {
            let mut s = String::new();
            bo_drawingml::dom::write_element(&p, &mut s);
            s
        });
        let run = format!(
            "<a:r>{rpr}<a:t>{}</a:t></a:r>",
            build::esc(&linear.unwrap_or_default())
        );
        if let Some(run) = build::parse(&run) {
            *c = run;
        }
    }
}

/// `alt` with `zones` in the box of its choice, and a fallback made of that box: the picture it
/// had shows the equation as it was before.
fn refresh_alternate(alt: &mut XmlElement, zones: &[XmlElement]) {
    fn put(e: &mut XmlElement, zones: &mut std::slice::Iter<'_, XmlElement>) {
        for c in &mut e.children {
            let XmlNode::Element(c) = c else { continue };
            if c.local() == "m" {
                if let Some(z) = zones.next() {
                    *c = z.clone();
                }
            } else {
                put(c, zones);
            }
        }
    }
    let mut fallback = None;
    for c in &mut alt.children {
        let XmlNode::Element(c) = c else { continue };
        if c.local() == "Choice" {
            put(c, &mut zones.iter());
            let mut kids = c.children.clone();
            for k in &mut kids {
                if let XmlNode::Element(k) = k {
                    plain(k);
                }
            }
            fallback = Some(kids);
        } else if c.local() == "Fallback" {
            if let Some(f) = fallback.take() {
                c.children = f;
            }
        }
    }
}

/// `setEquation`: equation `index` of the box gets the content `text`.
pub(super) fn cmd_set(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    id: Option<u32>,
    index: usize,
    text: &str,
    latex: bool,
) -> R<()> {
    let path = text_target(tx, sel, id)?;
    let mut n = node_clone(tx.pres, sel.slide, &path)?;
    let ShapeNode::Shape(s) = &mut n else {
        return Err(EditError::Refused("noEquation"));
    };
    let m = s
        .text
        .iter_mut()
        .flat_map(|t| &mut t.paragraphs)
        .flat_map(|p| &mut p.runs)
        .filter_map(|r| match r {
            TextRun::Other(el) if el.local() == "m" => Some(el),
            _ => None,
        })
        .nth(index)
        .ok_or(EditError::Refused("noEquation"))?;
    let display = omml(m).is_some_and(|x| eq::is_display(&x));
    let new = zone(text, latex, display, props_of(m).as_ref())?;
    for c in &mut m.children {
        if let XmlNode::Element(e) = c {
            if matches!(e.local(), "oMathPara" | "oMath") {
                *e = new;
                break;
            }
        }
    }
    let all: Vec<XmlElement> = zones(s).cloned().collect();
    if let Some(alt) = &mut s.alt {
        refresh_alternate(alt, &all);
    }
    tx.replace_node(sel.slide, &path, n)?;
    Ok(())
}

/// Width and height of a new equation box, its insets (§21.1.2.1.1 bodyPr) included.
pub(super) fn size(text: &str, latex: bool, fonts: &mut bo_text::FontManager) -> (f64, f64) {
    let (w, h) = extent(text, latex, SIZE, fonts);
    ((w + 14.4).max(28.8), (h + 7.2).max(28.8))
}

/// Width and height of the equation `text` in letters of `size` points.
pub(crate) fn extent(
    text: &str,
    latex: bool,
    size: f32,
    fonts: &mut bo_text::FontManager,
) -> (f64, f64) {
    let face = fonts
        .resolve("cambria", false, false)
        .unwrap_or(bo_text::FaceId(0));
    let g = bo_layout::layout_equation(&eq::build(text, latex, true), size, fonts, face);
    g.map_or((0.0, 0.0), |g| (f64::from(g.w), f64::from(g.asc + g.desc)))
}

/// A box with one display equation at `rect` (x, y, width, height in points).
pub(super) fn node(id: u32, text: &str, latex: bool, [x, y, w, h]: [f64; 4]) -> R<ShapeNode> {
    let z = zone(text, latex, true, new_props(SIZE).as_ref())?;
    let mut xml = String::new();
    bo_drawingml::dom::write_element(&z, &mut xml);
    let emu = |pt: f64| (pt * 12_700.0).round() as i64;
    let sp = format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="TextBox {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>"#,
            r#"<p:txBody><a:bodyPr wrap="none" rtlCol="0"><a:spAutoFit/></a:bodyPr><a:lstStyle/>"#,
            r#"<a:p><a14:m>{xml}</a14:m><a:endParaRPr lang="{lang}" dirty="0"/></a:p></p:txBody></p:sp>"#
        ),
        id = id,
        x = emu(x),
        y = emu(y),
        w = emu(w),
        h = emu(h),
        xml = xml,
        lang = build::LANG,
    );
    let mut alt = build::parse(&format!(
        concat!(
            r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
            r#"<mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14">{sp}</mc:Choice>"#,
            r#"<mc:Fallback/></mc:AlternateContent>"#
        ),
        sp = sp,
    ))
    .ok_or(EditError::Refused("build"))?;
    refresh_alternate(&mut alt, &[]);
    Ok(bo_pptx::parse_node(&alt))
}
