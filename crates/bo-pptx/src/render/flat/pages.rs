//! What masters and layouts put on slides, flattened: the master pages of an `.odp`.

use super::{
    clr_map_of, fill_picture, gradient, level_data, make_ctx, node, pattern, rgb, FlatGradient,
    FlatPaint, FlatPattern, FlatShape, Frame, Level, RenderOptions,
};
use bo_model::slide::{
    Background, ParaProps, Paragraph, Presentation, RunProps, ShapeNode, TextBody, TextRun,
};

/// What fills a slide behind its shapes (§19.3.1.1 bg).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatBackground {
    /// Solid colour (the first stop of a gradient, the lines of a pattern).
    pub color: Option<[u8; 3]>,
    /// Gradient.
    pub gradient: Option<FlatGradient>,
    /// Picture ([`FlatShape::fill_picture`]).
    pub picture: Option<(Vec<u8>, String, bool)>,
    /// Pattern.
    pub pattern: Option<FlatPattern>,
}

/// A master (§19.3.1.42 sldMaster) or layout (§19.3.1.39 sldLayout).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlatPage {
    /// Name: of its theme for a master.
    pub name: String,
    /// What a layout is for (§19.7.15 ST_SlideLayoutType).
    pub kind: Option<String>,
    /// The master of a layout.
    pub master: usize,
    /// What its slides show, back to front, and then its placeholders: where they are and how
    /// they write, those of text with a line of every level.
    pub shapes: Vec<FlatShape>,
    /// How many of them slides show.
    pub behind: usize,
    /// How many of those are the master's, for a layout.
    pub of_master: usize,
    /// A layout without the shapes of its master (§19.3.1.39 showMasterSp).
    pub hides_master: bool,
    /// The background is that of the layout, not of its master.
    pub own_background: bool,
    /// Its background.
    pub background: FlatBackground,
}

/// The background of the first of `levels` that has one, in the colours of `of`, and that level.
pub(super) fn background(
    pres: &Presentation,
    levels: &[Level],
    of: Level,
    index: usize,
) -> Option<(Level, FlatBackground)> {
    let opts = RenderOptions::default();
    for lv in levels {
        let Some((data, rels, part)) = level_data(pres, *lv) else {
            continue;
        };
        let Some(bg) = &data.background else {
            continue;
        };
        let cx = make_ctx(pres, of, rels, part, index, &opts);
        let (fill, ph) = match bg {
            Background::Props { fill, .. } => (Some(fill.clone()), None),
            // §19.3.1.4 bgRef.
            Background::Ref { idx, color } => {
                let ph = color
                    .as_ref()
                    .map(|c| bo_drawingml::color::resolve(c, &cx.colors(None)));
                let fill = cx
                    .theme
                    .and_then(|t| super::super::theme_fill(t, *idx as usize));
                (fill, ph)
            }
        };
        let fill = fill.as_ref();
        let color = match rgb(&cx, fill, ph) {
            FlatPaint::Solid(c) => Some(c),
            FlatPaint::None => None,
        };
        let out = FlatBackground {
            color,
            gradient: gradient(&cx, fill, ph),
            picture: fill_picture(&cx, fill),
            pattern: pattern(&cx, fill, ph),
        };
        return Some((*lv, out));
    }
    None
}

/// Every master and every layout of the deck.
pub(super) fn pages(pres: &Presentation) -> (Vec<FlatPage>, Vec<FlatPage>) {
    let masters = (0..pres.masters.len())
        .map(|m| FlatPage {
            name: super::theme_of(pres, Level::Master(m))
                .and_then(|t| t.name.clone())
                .unwrap_or_default(),
            master: m,
            ..page(pres, &[Level::Master(m)], &[Level::Master(m)], 0)
        })
        .collect();
    let layouts = pres.layouts.iter().enumerate().map(|(i, l)| {
        let (own, master) = (Level::Layout(i), Level::Master(l.master));
        let hides_master = l.show_master_sp == Some(false);
        let mut shown = vec![master, own];
        if hides_master {
            shown.remove(0);
        }
        let user = pres.slides.iter().position(|s| s.layout == i);
        FlatPage {
            name: l.data.name.clone().unwrap_or_default(),
            kind: l.kind.clone(),
            master: l.master,
            hides_master,
            own_background: l.data.background.is_some(),
            ..page(pres, &shown, &[own, master], user.unwrap_or(0))
        }
    });
    (masters, layouts.collect())
}

/// The shapes of `shown`, the last of which is the page itself, and the background of the first
/// of `grounds` that has one; numbers are those of slide `index`.
fn page(pres: &Presentation, shown: &[Level], grounds: &[Level], index: usize) -> FlatPage {
    let opts = RenderOptions::default();
    let mut out = FlatPage::default();
    let Some(own) = shown.last() else {
        return out;
    };
    for lv in shown {
        out.of_master = out.shapes.len();
        let Some((data, rels, part)) = level_data(pres, *lv) else {
            continue;
        };
        let mut cx = make_ctx(pres, *lv, rels, part, index, &opts);
        cx.clr_map = clr_map_of(pres, *own);
        for n in &data.shapes {
            if !super::super::is_placeholder(n) {
                node(&cx, n, Frame::root(), 0, &mut None, &mut out.shapes);
            }
        }
    }
    out.behind = out.shapes.len();
    if let Some((data, rels, part)) = level_data(pres, *own) {
        let cx = make_ctx(pres, *own, rels, part, index, &opts);
        for n in &data.shapes {
            let ShapeNode::Shape(s) = n else { continue };
            let Some(ph) = &s.nv.placeholder else {
                continue;
            };
            let kind = ph.kind.as_deref().unwrap_or("obj");
            let mut s = s.clone();
            let own = s.text.take();
            let written = own.iter().any(|t| {
                let mut texts = t.paragraphs.iter().map(Paragraph::text);
                texts.any(|t| !t.trim().is_empty())
            });
            let fills = matches!(kind, "pic" | "clipArt" | "chart" | "tbl" | "media" | "dgm");
            let foot = matches!(kind, "dt" | "ftr" | "sldNum");
            s.text = match kind {
                "title" | "ctrTitle" => Some(sample(own.as_ref(), 1)),
                "subTitle" | "body" | "obj" => Some(sample(own.as_ref(), 5)),
                _ if foot && written => own,
                _ if foot || fills => Some(sample(own.as_ref(), 1)),
                _ => continue,
            };
            let first = out.shapes.len();
            let list = &mut out.shapes;
            node(&cx, &ShapeNode::Shape(s), Frame::root(), 0, &mut None, list);
            for s in &mut list[first..] {
                s.vacant |= fills;
                // The sample only kept the box from being left out.
                if fills || (foot && !written) {
                    s.paragraphs.clear();
                }
            }
        }
    }
    if let Some((_, b)) = background(pres, grounds, *own, index) {
        out.background = b;
    }
    out
}

/// The text of a placeholder with one line for each of `levels` levels: its own first of that
/// level, or the number of the level.
fn sample(old: Option<&TextBody>, levels: u8) -> TextBody {
    let line = |lvl: u8| {
        (old.iter().flat_map(|t| &t.paragraphs))
            .find(|p| p.props.as_ref().and_then(|p| p.lvl).unwrap_or(0) == lvl)
            .map(Paragraph::text)
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| (lvl + 1).to_string())
    };
    let paragraphs = (0..levels)
        .map(|lvl| Paragraph {
            props: Some(ParaProps {
                lvl: Some(lvl),
                ..ParaProps::default()
            }),
            runs: vec![TextRun::Run {
                props: RunProps::default(),
                text: line(lvl),
            }],
            end_props: None,
        })
        .collect();
    TextBody {
        body_pr: old.map(|t| t.body_pr.clone()).unwrap_or_default(),
        list_style: old.and_then(|t| t.list_style.clone()),
        paragraphs,
    }
}
