//! Settings of the slide view kept in the file: the spacing of the grid, snapping to it and the
//! drawing guides (ECMA-376 Part 1, §19.2.2.18 viewPr, §19.2.2.3 gridSpacing, §19.2.2.1
//! cSldViewPr@snapToGrid / @showGuides, §19.2.2.5 guideLst). Newer files repeat the guides in
//! the presentation part ([MS-PPTX] `p15:sldGuideLst`), which wins there.
//!
//! - `setViewProps`: what is left out stays; one step to undo.

use super::ops::Tx;
use super::{ensure_part_as, refuse, Outcome, SlideEditResult, R};
use crate::{EngineError, Result};
use bo_drawingml::dom;
use bo_model::slide::{Presentation, RawPart, XmlElement, XmlNode};
use serde::{Deserialize, Serialize};

const EMU_PT: f64 = 12_700.0;
/// Guides are placed in eighths of a point (measured: 100 pt is written as 800).
const GUIDE_PT: f64 = 8.0;
const REL: &str = "viewProps";
const PART: &str = "/ppt/viewProps.xml";
const CT: &str = "application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml";
const NS_P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// [MS-PPTX] extension of `p:presentation` with the guides of the slides.
const GUIDES_URI: &str = "{EFAFB233-063F-42B5-8137-9DF3F51BA10A}";
const NS_P15: &str = "http://schemas.microsoft.com/office/powerpoint/2012/main";
/// Finest and widest grid, points (the reference takes no others).
const SPACING: (f64, f64) = (2.834_65, 144.0);
const MAX_GUIDES: usize = 200;

/// Drawing guides, points from the left and top of the slide.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Guides {
    /// Vertical lines.
    pub x: Vec<f64>,
    /// Horizontal lines.
    pub y: Vec<f64>,
}

/// The settings as the file has them.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViewProps {
    /// Points between two lines of the grid.
    pub spacing: f64,
    /// Objects snap to the grid.
    pub snap: bool,
    /// The guides are shown.
    pub show_guides: bool,
    /// The guides; left out while the file has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guides: Option<Guides>,
}

/// `setViewProps`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SetViewProps {
    /// Points between two lines of the grid.
    pub spacing: Option<f64>,
    /// Snap to the grid.
    pub snap: Option<bool>,
    /// Show the guides.
    pub show_guides: Option<bool>,
    /// All guides, in place of those there are.
    pub guides: Option<Guides>,
}

impl SetViewProps {
    /// Parses a JSON command when it is this one.
    pub fn parse(json: &str) -> Option<Result<SetViewProps>> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        (v.get("cmd")?.as_str()? == "setViewProps")
            .then(|| serde_json::from_value(v).map_err(|e| EngineError::BadCommand(e.to_string())))
    }
}

fn part_name(pres: &Presentation) -> String {
    pres.info
        .rels
        .iter()
        .find(|r| r.rel_type.ends_with("/viewProps") && !r.external)
        .map_or_else(
            || PART.to_owned(),
            |r| bo_opc::resolve_target(&pres.info.part_name, &r.target),
        )
}

fn root(pres: &Presentation) -> Option<XmlElement> {
    let name = part_name(pres);
    dom::parse(pres.part_data(&name)?, &name).ok()
}

fn kid<'a>(e: &'a XmlElement, local: &str) -> Option<&'a XmlElement> {
    e.elements().find(|c| c.local() == local)
}

fn on(e: Option<&XmlElement>, name: &str, default: bool) -> bool {
    match e.and_then(|e| e.attr(name)) {
        Some(v) => matches!(v, "1" | "true"),
        None => default,
    }
}

/// The guides in a `guideLst` or `sldGuideLst` (§19.2.2.4 guide).
fn guides_of(list: &XmlElement) -> Option<Guides> {
    let mut g = Guides::default();
    for e in list
        .elements()
        .filter(|e| e.local() == "guide")
        .take(MAX_GUIDES)
    {
        let pos = e.attr("pos").and_then(|v| v.trim().parse::<f64>().ok());
        let at = pos.unwrap_or(0.0) / GUIDE_PT;
        // §19.2.2.4: vertical unless told otherwise.
        if e.attr("orient") == Some("horz") {
            g.y.push(at);
        } else {
            g.x.push(at);
        }
    }
    (!g.x.is_empty() || !g.y.is_empty()).then_some(g)
}

fn ext_list(pres: &Presentation) -> Option<&XmlElement> {
    pres.extra
        .iter()
        .map(|x| &x.xml)
        .find(|x| x.local() == "extLst")
}

fn is_guides_ext(e: &XmlElement) -> bool {
    e.attr("uri")
        .is_some_and(|u| u.eq_ignore_ascii_case(GUIDES_URI))
}

/// The settings of the slide view; `None` when the file has none.
pub fn read(pres: &Presentation) -> Option<ViewProps> {
    let newer = ext_list(pres)
        .and_then(|l| l.elements().find(|e| is_guides_ext(e)))
        .and_then(|e| kid(e, "sldGuideLst"))
        .and_then(guides_of);
    let root = root(pres);
    if root.is_none() && newer.is_none() {
        return None;
    }
    let root = root.as_ref();
    let slide = root
        .and_then(|r| kid(r, "slideViewPr"))
        .and_then(|s| kid(s, "cSldViewPr"));
    let spacing = root
        .and_then(|r| kid(r, "gridSpacing"))
        .and_then(|g| g.attr("cx")?.trim().parse::<f64>().ok())
        .filter(|v| *v > 0.0)
        .map_or(6.0, |v| v / EMU_PT);
    Some(ViewProps {
        spacing: spacing.clamp(1.0, SPACING.1),
        snap: on(slide, "snapToGrid", true),
        show_guides: on(slide, "showGuides", false),
        guides: newer.or_else(|| slide.and_then(|s| kid(s, "guideLst")).and_then(guides_of)),
    })
}

fn el(name: &str, attrs: &[(&str, String)]) -> XmlElement {
    let mut e = XmlElement::new(name);
    e.attrs = attrs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    e
}

/// The child `local` of `e`, added before the first of `after` when missing.
fn child_mut<'a>(
    e: &'a mut XmlElement,
    local: &str,
    prefix: &str,
    after: &[&str],
) -> Option<&'a mut XmlElement> {
    let found = |n: &XmlNode| matches!(n, XmlNode::Element(c) if c.local() == local);
    if !e.children.iter().any(found) {
        let at = e
            .children
            .iter()
            .position(|n| matches!(n, XmlNode::Element(c) if after.contains(&c.local())))
            .unwrap_or(e.children.len());
        let new = XmlNode::Element(XmlElement::new(&format!("{prefix}{local}")));
        e.children.insert(at, new);
    }
    e.children.iter_mut().find_map(|n| match n {
        XmlNode::Element(c) if c.local() == local => Some(c),
        _ => None,
    })
}

fn set_attr(e: &mut XmlElement, name: &str, v: Option<&str>) {
    e.attrs.retain(|(k, _)| k != name);
    if let Some(v) = v {
        e.attrs.push((name.to_owned(), v.to_owned()));
    }
}

/// §19.2.2.2 cViewPr has a scale and an origin.
fn common_view(prefix: &str) -> XmlElement {
    let mut c = el(&format!("{prefix}cViewPr"), &[("varScale", "1".into())]);
    let mut scale = XmlElement::new(&format!("{prefix}scale"));
    for n in ["a:sx", "a:sy"] {
        let r = el(n, &[("n", "100".into()), ("d", "100".into())]);
        scale.children.push(XmlNode::Element(r));
    }
    let origin = el(
        &format!("{prefix}origin"),
        &[("x", "0".into()), ("y", "0".into())],
    );
    c.children = vec![XmlNode::Element(scale), XmlNode::Element(origin)];
    c
}

/// `(horizontal, eighths of a point)` of every guide.
fn positions(g: &Guides) -> Vec<(bool, i64)> {
    let at = |v: &f64| (v.clamp(-4000.0, 8000.0) * GUIDE_PT).round() as i64;
    let y = g.y.iter().map(|v| (true, at(v)));
    y.chain(g.x.iter().map(|v| (false, at(v)))).collect()
}

fn write_part(old: Option<XmlElement>, s: &SetViewProps) -> Option<XmlElement> {
    let mut root = old.unwrap_or_else(|| {
        el(
            "p:viewPr",
            &[
                ("xmlns:a", NS_A.into()),
                ("xmlns:r", NS_R.into()),
                ("xmlns:p", NS_P.into()),
            ],
        )
    });
    let prefix = root
        .name
        .split_once(':')
        .map_or(String::new(), |(p, _)| format!("{p}:"));
    if let Some(v) = s.spacing {
        let v = ((v * EMU_PT).round() as i64).to_string();
        let g = child_mut(&mut root, "gridSpacing", &prefix, &["extLst"])?;
        set_attr(g, "cx", Some(&v));
        set_attr(g, "cy", Some(&v));
    }
    if s.snap.is_some() || s.show_guides.is_some() || s.guides.is_some() {
        if !root.attrs.iter().any(|(k, _)| k == "xmlns:a") {
            root.attrs.push(("xmlns:a".into(), NS_A.into()));
        }
        // §19.2.2.18: the order of the views.
        let after = [
            "outlineViewPr",
            "notesTextViewPr",
            "sorterViewPr",
            "notesViewPr",
            "gridSpacing",
            "extLst",
        ];
        let view = child_mut(&mut root, "slideViewPr", &prefix, &after)?;
        let c = child_mut(view, "cSldViewPr", &prefix, &["extLst"])?;
        if kid(c, "cViewPr").is_none() {
            c.children.insert(0, XmlNode::Element(common_view(&prefix)));
        }
        if let Some(snap) = s.snap {
            set_attr(c, "snapToGrid", (!snap).then_some("0"));
        }
        if let Some(show) = s.show_guides {
            set_attr(c, "showGuides", show.then_some("1"));
        }
        if let Some(g) = &s.guides {
            let list = child_mut(c, "guideLst", &prefix, &[])?;
            list.children = positions(g)
                .into_iter()
                .map(|(horz, pos)| {
                    let mut e = XmlElement::new(&format!("{prefix}guide"));
                    set_attr(&mut e, "orient", horz.then_some("horz"));
                    set_attr(&mut e, "pos", Some(&pos.to_string()));
                    XmlNode::Element(e)
                })
                .collect();
        }
    }
    Some(root)
}

/// The guides in the presentation part.
fn write_ext(tx: &mut Tx<'_>, g: &Guides) -> R<()> {
    let before = super::ops::PresFields::of(tx.pres);
    let mut after = before.clone();
    let mut list = el("p15:sldGuideLst", &[("xmlns:p15", NS_P15.into())]);
    for (i, (horz, pos)) in positions(g).into_iter().enumerate() {
        let mut e = el("p15:guide", &[("id", (i + 1).to_string())]);
        set_attr(&mut e, "orient", horz.then_some("horz"));
        set_attr(&mut e, "pos", Some(&pos.to_string()));
        set_attr(&mut e, "userDrawn", Some("1"));
        let mut clr = XmlElement::new("p15:clr");
        clr.children.push(XmlNode::Element(el(
            "a:srgbClr",
            &[("xmlns:a", NS_A.into()), ("val", "A4A3A4".into())],
        )));
        e.children.push(XmlNode::Element(clr));
        list.children.push(XmlNode::Element(e));
    }
    let mut ext = el("p:ext", &[("uri", GUIDES_URI.into())]);
    ext.children.push(XmlNode::Element(list));
    let at = after.extra.iter().position(|x| x.xml.local() == "extLst");
    let at = at.unwrap_or_else(|| {
        let list = XmlElement::new("p:extLst");
        after.extra.push(bo_pptx::presentation_extra(list));
        after.extra.len() - 1
    });
    let holder = &mut after.extra[at].xml;
    holder
        .children
        .retain(|n| !matches!(n, XmlNode::Element(e) if is_guides_ext(e)));
    holder.children.push(XmlNode::Element(ext));
    if after != before {
        tx.op(super::ops::SlideOp::Pres {
            before: Box::new(before),
            after: Box::new(after),
        })?;
    }
    Ok(())
}

fn change(tx: &mut Tx<'_>, s: &SetViewProps) -> R<()> {
    let bad = |v: &f64| !v.is_finite();
    if s.spacing.is_some_and(|v| bad(&v) || v <= 0.0) {
        return refuse("badValue");
    }
    if let Some(g) = &s.guides {
        if g.x.iter().chain(&g.y).any(bad) || g.x.len() + g.y.len() > MAX_GUIDES {
            return refuse("badValue");
        }
    }
    let s = SetViewProps {
        spacing: s.spacing.map(|v| v.clamp(SPACING.0, SPACING.1)),
        ..s.clone()
    };
    let old = root(tx.pres);
    let Some(new) = write_part(old.clone(), &s) else {
        return refuse("badValue");
    };
    if old.as_ref() != Some(&new) {
        let part = RawPart {
            name: part_name(tx.pres),
            content_type: Some(CT.into()),
            data: dom::to_part_xml(&new),
        };
        ensure_part_as(tx, part, REL)?;
    }
    if let Some(g) = &s.guides {
        write_ext(tx, g)?;
    }
    Ok(())
}

impl crate::Engine {
    /// Run `setViewProps`.
    pub fn slide_view_props_command(&mut self, cmd: &SetViewProps) -> Result<SlideEditResult> {
        let mut out = Outcome::default();
        let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
        self.slides.clamp(pres);
        let depth = self.slides.undo.len();
        self.slides.mutate(pres, &mut out, |tx, _| change(tx, cmd));
        // Guides shown or snapping switched do not ask for saving; spacing and guides do.
        if cmd.spacing.is_none() && cmd.guides.is_none() {
            self.slides.mark_view_only(depth);
        }
        let mut r = self.finish_slide_command(out)?;
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }
}
