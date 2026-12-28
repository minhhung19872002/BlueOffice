//! Equations on slides (`docs/parity/BACKLOG.md` CORE-MATH-009): insert one, read the ones of a
//! box back in the linear format and change their content. An equation is an Office Math zone
//! (ECMA-376 Part 1, §22.1.2.77 oMath) in an `a14:m` of a paragraph ([MS-ODRAWXML] 2.6); the box
//! stands in an `mc:AlternateContent` (ECMA-376 Part 3, §10.2.1) whose fallback shows the linear
//! text to applications without equations.

use bo_model::slide::{
    Paragraph, RunProps, Shape, ShapeNode, TextBody, TextFont, TextRun, XmlElement, XmlNode,
};
use serde_json::{json, Value};

use super::ops::Tx;
use super::text::{para_ranges, run_len, split_at};
use super::{build, edit_table, node_clone, text_target, EditError, Rect, SlideSel, R};
use crate::equation as eq;

/// Longest equation taken from a dialog.
const MAX_TEXT: usize = 10_000;
/// Size of a new equation in points, as of new text boxes.
const SIZE: f32 = 18.0;

/// A text that holds equations: of shape `id`, or of its table cell (row, grid column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    pub id: u32,
    pub cell: Option<(usize, usize)>,
}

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

/// The math zone of equation `index` of a shape as XML.
pub(super) fn zone_xml(s: &Shape, index: usize) -> Option<String> {
    zones(s).nth(index).and_then(omml)
}

/// Number of equations of a shape.
pub(super) fn count(s: &Shape) -> usize {
    zones(s).count()
}

/// Where equation `index` stands in the editing text of a shape, in which it has no length.
pub(super) fn offset_of(s: &Shape, index: usize) -> usize {
    let Some(body) = &s.text else { return 0 };
    let mut left = index;
    for (p, &(start, _)) in body.paragraphs.iter().zip(&para_ranges(body)) {
        let mut at = start;
        for r in &p.runs {
            match r {
                TextRun::Other(el) if el.local() == "m" && left == 0 => return at,
                TextRun::Other(el) if el.local() == "m" => left -= 1,
                r => at += run_len(r),
            }
        }
    }
    0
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

/// What a new equation holds.
#[derive(Debug, Clone, Copy)]
pub(super) enum Content<'a> {
    /// Nothing yet: it is typed in place.
    Blank,
    /// This text, as LaTeX or UnicodeMath.
    Text(&'a str, bool),
}

impl Content<'_> {
    /// Its math zone.
    fn xml(self, display: bool) -> String {
        match self {
            Content::Blank => eq::wrap(&bo_math::to_omml(&[]), display),
            Content::Text(text, latex) => eq::build(text.trim(), latex, display),
        }
    }
}

/// `content` as the math zone of a slide, its runs with `props`.
fn zone(content: Content<'_>, display: bool, props: Option<&XmlElement>) -> R<XmlElement> {
    if let Content::Text(text, _) = content {
        let text = text.trim();
        if text.is_empty() || text.len() > MAX_TEXT {
            return Err(EditError::Refused("badText"));
        }
    }
    let mut z = build::parse(&content.xml(display)).ok_or(EditError::Refused("build"))?;
    if let Some(p) = props {
        stamp(&mut z, p);
    }
    Ok(z)
}

/// `text` as a math zone, its runs with `props`: for the boxes of a sheet.
pub(crate) fn text_zone(
    text: &str,
    latex: bool,
    display: bool,
    props: Option<&XmlElement>,
) -> R<XmlElement> {
    zone(Content::Text(text, latex), display, props)
}

/// A zone with nothing in it yet.
pub(crate) fn blank_zone(display: bool) -> R<XmlElement> {
    zone(Content::Blank, display, None)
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
    at: Place,
    index: usize,
    text: &str,
    latex: bool,
) -> R<()> {
    let placed = super::place_slide(tx.pres, sel.slide);
    let old =
        super::math::text_at(tx.pres, sel.slide, &placed, at).and_then(|s| zone_xml(&s, index));
    let display = eq::is_display(&old.ok_or(EditError::Refused("noEquation"))?);
    let new = zone(Content::Text(text, latex), display, None)?;
    let mut xml = String::new();
    bo_drawingml::dom::write_element(&new, &mut xml);
    put(tx, sel, at, index, &xml)
}

/// The paragraph and the run of equation `index` of a text.
fn seat(body: &TextBody, index: usize) -> Option<(usize, usize)> {
    body.paragraphs
        .iter()
        .enumerate()
        .flat_map(|(k, p)| p.runs.iter().enumerate().map(move |(i, r)| (k, i, r)))
        .filter(|(_, _, r)| matches!(r, TextRun::Other(el) if el.local() == "m"))
        .nth(index)
        .map(|(k, i, _)| (k, i))
}

/// The text of `at` changed by `change`, which gets the paragraph and the run of its equation
/// `index`; its fallback follows.
fn change(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    at: Place,
    index: usize,
    change: impl FnOnce(&mut Paragraph, usize) -> R<()>,
) -> R<()> {
    const NONE: EditError = EditError::Refused("noEquation");
    if let Some((r, c)) = at.cell {
        // The writer makes the fallback of a table with equations.
        let mut done = Err(NONE);
        edit_table(tx, sel, at.id, |t| {
            let cell = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c));
            if let Some(body) = cell.and_then(|c| c.text.as_mut()) {
                if let Some((k, i)) = seat(body, index) {
                    done = change(&mut body.paragraphs[k], i);
                }
            }
            true
        })?;
        return done;
    }
    let path = text_target(tx, sel, Some(at.id))?;
    let mut n = node_clone(tx.pres, sel.slide, &path)?;
    let ShapeNode::Shape(s) = &mut n else {
        return Err(NONE);
    };
    let body = s.text.as_mut().ok_or(NONE)?;
    let (k, i) = seat(body, index).ok_or(NONE)?;
    change(&mut body.paragraphs[k], i)?;
    let all: Vec<XmlElement> = zones(s).cloned().collect();
    if all.is_empty() {
        // Nothing an application without equations could not read.
        s.alt = None;
    } else if s.alt.is_some() {
        // Another number of equations: the choice is written anew.
        let same = s
            .alt
            .as_deref()
            .is_some_and(|a| choice_zones(a) == all.len());
        if same {
            if let Some(alt) = &mut s.alt {
                refresh_alternate(alt, &all);
            }
        } else {
            s.alt = None;
            let alt = wrap(&bo_pptx::write_node(&n))?;
            if let ShapeNode::Shape(s) = &mut n {
                s.alt = Some(Box::new(alt));
            }
        }
    }
    tx.replace_node(sel.slide, &path, n)?;
    Ok(())
}

/// Number of equations in the choice of an alternate content.
fn choice_zones(alt: &XmlElement) -> usize {
    fn all(e: &XmlElement) -> usize {
        e.elements()
            .map(|c| if c.local() == "m" { 1 } else { all(c) })
            .sum()
    }
    alt.elements()
        .find(|c| c.local() == "Choice")
        .map_or(0, all)
}

/// Equation `index` of the box becomes the math zone `xml`; runs that say nothing about their look
/// get that of the equation before, else of the text around it.
pub(super) fn put(tx: &mut Tx<'_>, sel: &SlideSel, at: Place, index: usize, xml: &str) -> R<()> {
    let mut new = build::parse(xml).ok_or(EditError::Refused("build"))?;
    change(tx, sel, at, index, |p, i| {
        let around = props_at(p, i);
        let Some(TextRun::Other(m)) = p.runs.get_mut(i) else {
            return Err(EditError::Refused("noEquation"));
        };
        stamp(&mut new, &props_of(m).unwrap_or(around));
        for c in &mut m.children {
            if let XmlNode::Element(e) = c {
                if matches!(e.local(), "oMathPara" | "oMath") {
                    *e = new;
                    break;
                }
            }
        }
        Ok(())
    })
}

/// Takes equation `index` out of a text.
pub(super) fn remove(tx: &mut Tx<'_>, sel: &SlideSel, at: Place, index: usize) -> R<()> {
    change(tx, sel, at, index, |p, i| {
        p.runs.remove(i);
        Ok(())
    })
}

/// Smallest new equation box: its height is that of a line of 18 pt, as measured.
pub(super) const MIN_BOX: (f64, f64) = (14.4, 21.81);

/// Width and height of an equation in letters of `size` points.
fn extent(content: Content<'_>, size: f32, fonts: &mut bo_text::FontManager) -> (f64, f64) {
    let face = fonts
        .resolve("cambria", false, false)
        .unwrap_or(bo_text::FaceId(0));
    let g = bo_layout::layout_equation(&content.xml(true), size, fonts, face);
    g.map_or((0.0, 0.0), |g| (f64::from(g.w), f64::from(g.asc + g.desc)))
}

/// Width and height of the equation `text` in letters of `size` points.
pub(crate) fn text_extent(
    text: &str,
    latex: bool,
    size: f32,
    fonts: &mut bo_text::FontManager,
) -> (f64, f64) {
    extent(Content::Text(text, latex), size, fonts)
}

/// Width and height of a new equation box; it has no insets (§21.1.2.1.1 bodyPr).
pub(super) fn size(content: Content<'_>, fonts: &mut bo_text::FontManager) -> (f64, f64) {
    let (w, h) = extent(content, SIZE, fonts);
    (w.max(MIN_BOX.0), h.max(MIN_BOX.1))
}

/// Where a new equation box stands: its left and top edges 36 pt before the middle of the slide,
/// whatever its content and what lies there (measured in the reference application on slides of
/// 960 × 540, 720 × 540, 800 × 400 and 500 × 900 pt).
pub(super) fn place((sw, sh): (f64, f64), rect: Option<Rect>, w: f64, h: f64) -> Rect {
    rect.filter(|r| r.w > 0.0 && r.h > 0.0).unwrap_or(Rect {
        x: (sw / 2.0 - 36.0).max(0.0),
        y: (sh / 2.0 - 36.0).max(0.0),
        w,
        h,
    })
}

/// The properties of the characters at place `i` of a paragraph's runs, as those of an equation.
fn props_at(p: &Paragraph, i: usize) -> XmlElement {
    let near = |r: &TextRun| match r {
        TextRun::Run { props, .. } | TextRun::Field { props, .. } => Some(props.clone()),
        _ => None,
    };
    let own = p.runs[..i].iter().rev().find_map(near);
    let own = own.or_else(|| p.runs[i..].iter().find_map(near));
    let props = RunProps {
        i: Some(true),
        latin: Some(TextFont {
            typeface: "Cambria Math".into(),
            attrs: Vec::new(),
        }),
        ..own.or_else(|| p.end_props.clone()).unwrap_or_default()
    };
    bo_drawingml::text::write_rpr(&props, "a:rPr")
}

/// The alternate content a shape with an equation stands in, its fallback the linear text.
fn wrap(sp: &XmlElement) -> R<XmlElement> {
    let mut xml = String::new();
    bo_drawingml::dom::write_element(sp, &mut xml);
    let mut alt = build::parse(&format!(
        concat!(
            r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006">"#,
            r#"<mc:Choice xmlns:a14="http://schemas.microsoft.com/office/drawing/2010/main" Requires="a14">{}</mc:Choice>"#,
            r#"<mc:Fallback/></mc:AlternateContent>"#
        ),
        xml
    ))
    .ok_or(EditError::Refused("build"))?;
    refresh_alternate(&mut alt, &[]);
    Ok(alt)
}

/// `insertEquation` into a text: in place of the characters `range`, or at the start of the text;
/// after the equations of a box that holds nothing else. Returns which equation of the text it is;
/// `None`: the shape takes no text (a picture, a line, a table without a cell, a group).
pub(super) fn cmd_insert(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    at: Place,
    range: Option<(usize, usize)>,
    content: Content<'_>,
) -> R<Option<usize>> {
    if let Some((r, c)) = at.cell {
        let mut new = Ok(None);
        edit_table(tx, sel, at.id, |t| {
            if let Some(cell) = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                let body = cell.text.get_or_insert_with(TextBody::default);
                new = put_new(body, false, range, content).map(Some);
            }
            true
        })?;
        return new;
    }
    let path = text_target(tx, sel, Some(at.id))?;
    let mut n = node_clone(tx.pres, sel.slide, &path)?;
    let ShapeNode::Shape(s) = &mut n else {
        return Ok(None);
    };
    let only = zones(s).next().is_some() && s.text.as_ref().is_some_and(|t| t.text().is_empty());
    let body = s.text.get_or_insert_with(TextBody::default);
    let index = put_new(body, only, range, content)?;
    s.alt = None;
    let alt = wrap(&bo_pptx::write_node(&n))?;
    if let ShapeNode::Shape(s) = &mut n {
        s.alt = Some(Box::new(alt));
    }
    tx.replace_node(sel.slide, &path, n)?;
    Ok(Some(index))
}

/// A new equation in a text, which has `only` equations; which one it is.
fn put_new(
    body: &mut TextBody,
    only: bool,
    range: Option<(usize, usize)>,
    content: Content<'_>,
) -> R<usize> {
    if body.paragraphs.is_empty() {
        body.paragraphs.push(Paragraph::default());
    }
    let (start, end) = range.unwrap_or((0, 0));
    let ranges = para_ranges(body);
    let at = ranges
        .iter()
        .rposition(|&(a, _)| a <= start)
        .unwrap_or_default();
    let (a, b) = ranges.get(at).copied().unwrap_or_default();
    let p = &mut body.paragraphs[at];
    // A selection over several paragraphs: the part in its first one.
    let (from, to) = (start.min(b) - a, end.min(b).max(start.min(b)) - a);
    split_at(p, from);
    split_at(p, to);
    let index = |p: &Paragraph, chars: usize| {
        let mut left = chars;
        p.runs
            .iter()
            .position(|r| {
                let len = run_len(r);
                let here = left == 0 || len > left;
                left = left.saturating_sub(len);
                here
            })
            .unwrap_or(p.runs.len())
    };
    let i = if only && range.is_none() {
        p.runs.len()
    } else {
        index(p, from)
    };
    let props = props_at(p, i);
    if to > from {
        let j = index(p, to).max(i);
        p.runs.drain(i..j);
    }
    // In a line of text an equation has the inline form (§22.1.2.77 oMath without oMathPara).
    let z = zone(content, false, Some(&props))?;
    let mut xml = String::new();
    bo_drawingml::dom::write_element(&z, &mut xml);
    let m = build::parse(&format!("<a14:m>{xml}</a14:m>")).ok_or(EditError::Refused("build"))?;
    p.runs.insert(i, TextRun::Other(m));
    let math = |r: &&TextRun| matches!(r, TextRun::Other(el) if el.local() == "m");
    let before = body.paragraphs[..at].iter().flat_map(|p| &p.runs);
    Ok(before
        .chain(&body.paragraphs[at].runs[..i])
        .filter(math)
        .count())
}

/// A box with one display equation at `rect` (x, y, width, height in points).
pub(super) fn node(id: u32, content: Content<'_>, [x, y, w, h]: [f64; 4]) -> R<ShapeNode> {
    let z = zone(content, true, new_props(SIZE).as_ref())?;
    let mut xml = String::new();
    bo_drawingml::dom::write_element(&z, &mut xml);
    let emu = |pt: f64| (pt * 12_700.0).round() as i64;
    let sp = format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="TextBox {id}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm>"#,
            r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/></p:spPr>"#,
            r#"<p:txBody><a:bodyPr wrap="none" lIns="0" tIns="0" rIns="0" bIns="0" rtlCol="0"><a:spAutoFit/></a:bodyPr><a:lstStyle/>"#,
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
    let sp = build::parse(&sp).ok_or(EditError::Refused("build"))?;
    Ok(bo_pptx::parse_node(&wrap(&sp)?))
}
