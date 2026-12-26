//! Set as Default Shape / Text Box / Line: the look of an object becomes the one new objects
//! of its kind start with. The theme of the slide keeps it (ECMA-376 Part 1, §20.1.6.7
//! objectDefaults: §20.1.4.1.27 spDef, §20.1.4.1.28 txDef, §20.1.4.1.20 lnDef).

use super::geom::place_slide;
use super::hit::is_text_box;
use super::ops::{self, Tx};
use super::{master, refuse, selected, EditError, SlideSel, R};
use bo_drawingml::dom::El;
use bo_drawingml::{props, text, theme};
use bo_model::slide::{
    BodyProps, Fill, ListStyle, ParaProps, Presentation, Shape, ShapeNode, ShapeProps, TextRun,
};

fn kind_of(n: &ShapeNode) -> Option<&'static str> {
    match n {
        ShapeNode::Shape(s) if is_text_box(s) => Some("a:txDef"),
        ShapeNode::Shape(_) => Some("a:spDef"),
        ShapeNode::Connector(_) => Some("a:lnDef"),
        _ => None,
    }
}

/// Properties a new object takes over: not where it is, nor its geometry. A picture fill
/// belongs to the slide's relationships and stays out.
fn look(p: &ShapeProps) -> ShapeProps {
    ShapeProps {
        xfrm: None,
        geometry: None,
        fill: p.fill.clone().filter(|f| !matches!(f, Fill::Picture(_))),
        ..p.clone()
    }
}

/// The text of `s` as a list style: its first paragraph and run.
fn text_look(s: &Shape) -> ListStyle {
    let mut out = s
        .text
        .as_ref()
        .and_then(|t| t.list_style.clone())
        .unwrap_or_default();
    let Some(p) = s.text.as_ref().and_then(|t| t.paragraphs.first()) else {
        return out;
    };
    let run = p.runs.iter().find_map(|r| match r {
        TextRun::Run { props, .. } => Some(props.clone()),
        _ => None,
    });
    let mut level = ParaProps {
        lvl: None,
        ..p.props.clone().unwrap_or_default()
    };
    if let Some(mut r) = run.or_else(|| p.end_props.clone()) {
        // Links and proofing belong to that text only.
        r.lang = None;
        r.attrs.retain(|(k, _)| k != "dirty" && k != "err");
        r.extra.retain(|x| !x.xml.name.starts_with("a:hlink"));
        level.def_rpr = Some(r);
    }
    out.levels[0] = Some(level);
    out
}

/// Make the selected object the default of its kind.
pub fn cmd_set(tx: &mut Tx<'_>, sel: &SlideSel) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items = selected(&placed, &sel.ids);
    let [one] = items.as_slice() else {
        return refuse("noShape");
    };
    let node = ops::node_at(tx.pres, sel.slide, &one.path).ok_or(EditError::Refused("noShape"))?;
    let kind = kind_of(node).ok_or(EditError::Refused("noShape"))?;
    let (sp_pr, body, list, style) = match node {
        ShapeNode::Shape(s) => (
            look(&s.props),
            s.text
                .as_ref()
                .map_or_else(BodyProps::default, |t| t.body_pr.clone()),
            text_look(s),
            s.style.clone(),
        ),
        ShapeNode::Connector(c) => (
            look(&c.props),
            BodyProps::default(),
            ListStyle::default(),
            c.style.clone(),
        ),
        _ => return refuse("noShape"),
    };
    let mut el = El::new(kind)
        .child(props::write_sp_pr(&sp_pr, "a:spPr"))
        .child(text::write_body_pr(&body))
        .child(text::write_list_style(&list, "a:lstStyle"));
    if let Some(s) = &style {
        el = el.child(props::write_style(s, "a:style"));
    }
    let el = el.done();
    let m = master::current_master(tx.pres, sel, false).ok_or(EditError::Refused("noMaster"))?;
    master::pres_edit(tx, |p| {
        let t = p.masters.get(m).map(|x| x.theme);
        let t = t
            .and_then(|t| p.themes.get_mut(t))
            .ok_or(EditError::Refused("noTheme"))?;
        theme::set_object_default(t, el);
        Ok(())
    })
}

/// A new object in the look set as default for its kind.
pub fn apply(pres: &Presentation, slide: usize, node: &mut ShapeNode) {
    let level = bo_pptx::inherit::Level::Slide(slide);
    let Some(def) = kind_of(node)
        .and_then(|k| theme::object_default(bo_pptx::inherit::theme_of(pres, level)?, k))
    else {
        return;
    };
    let style = def.child("a:style").map(props::parse_style);
    let take = |own: &mut ShapeProps| {
        if let Some(sp) = def.child("a:spPr").map(props::parse_sp_pr) {
            *own = ShapeProps {
                xfrm: own.xfrm.take(),
                geometry: own.geometry.take(),
                ..sp
            };
        }
    };
    match node {
        ShapeNode::Shape(s) => {
            take(&mut s.props);
            if style.is_some() {
                s.style = style;
            }
            if let Some(t) = &mut s.text {
                if let Some(b) = def.child("a:bodyPr") {
                    t.body_pr = text::parse_body_pr(b);
                }
                if let Some(l) = def.child("a:lstStyle").map(text::parse_list_style) {
                    // What the new paragraph says itself would hide the default.
                    let own = l.levels[0].as_ref();
                    let aligned = own.is_some_and(|p| p.algn.is_some());
                    let sized = own
                        .and_then(|p| p.def_rpr.as_ref())
                        .is_some_and(|r| r.sz.is_some());
                    for p in &mut t.paragraphs {
                        if let (true, Some(own)) = (aligned, &mut p.props) {
                            own.algn = None;
                        }
                        if sized {
                            for r in &mut p.runs {
                                if let TextRun::Run { props, .. } = r {
                                    props.sz = None;
                                }
                            }
                            if let Some(e) = &mut p.end_props {
                                e.sz = None;
                            }
                        }
                    }
                    t.list_style = Some(l);
                }
            }
        }
        ShapeNode::Connector(c) => {
            take(&mut c.props);
            if style.is_some() {
                c.style = style;
            }
        }
        _ => {}
    }
}
