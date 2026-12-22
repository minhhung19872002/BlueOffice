//! `resetSlide`: position, size and formatting of a slide's placeholders back to what the
//! layout gives them (§19.3.1.36 ph: a placeholder inherits what it does not set itself),
//! and the layout's placeholders the slide no longer has. Text, links, outline levels,
//! crops of pictures and shapes that are not placeholders stay.

use super::ops::Tx;
use super::style_cmds::replace_slide;
use super::{build, R};
use bo_drawingml::text::rpr_key;
use bo_model::slide::{
    BodyProps, GraphicContent, GraphicFrame, ListStyle, ParaProps, Picture, Presentation, RunProps,
    Shape, ShapeNode, ShapeProps, TextRun, Xfrm,
};
use bo_pptx::inherit::{chain, effective_xfrm, find_placeholder, Level};

/// Only what is not formatting: the language and links (§21.1.2.3.5 hlinkClick).
fn plain_run(rp: &RunProps) -> RunProps {
    let keep = [rpr_key("a:hlinkClick"), rpr_key("a:hlinkMouseOver")];
    RunProps {
        lang: rp.lang.clone(),
        extra: rp
            .extra
            .iter()
            .filter(|e| keep.contains(&e.key))
            .cloned()
            .collect(),
        ..RunProps::default()
    }
}

fn reset_shape(s: &mut Shape) {
    s.props = ShapeProps::default();
    s.style = None;
    let Some(tb) = s.text.as_mut() else {
        return;
    };
    tb.body_pr = BodyProps::default();
    tb.list_style = tb.list_style.as_ref().map(|_| ListStyle::default());
    for p in &mut tb.paragraphs {
        // §21.1.2.2.7 pPr: the outline level is content.
        p.props = p.props.as_ref().and_then(|x| x.lvl).map(|lvl| ParaProps {
            lvl: Some(lvl),
            ..ParaProps::default()
        });
        for r in &mut p.runs {
            match r {
                TextRun::Run { props, .. }
                | TextRun::Break { props }
                | TextRun::Field { props, .. } => *props = plain_run(props),
                TextRun::Other(_) => {}
            }
        }
        if let Some(e) = p.end_props.as_mut() {
            *e = plain_run(e);
        }
    }
}

/// The box of the placeholder `nv` stands for, from the layout or master.
fn home(pres: &Presentation, slide: usize, nv: &bo_model::slide::NonVisual) -> Option<Xfrm> {
    let probe = Shape {
        nv: nv.clone(),
        ..Shape::default()
    };
    effective_xfrm(&chain(pres, Level::Slide(slide), &probe))
}

/// Largest box of proportions `w` × `h` in `area`, centred.
fn fit(area: &Xfrm, w: i64, h: i64) -> Option<Xfrm> {
    let ((x, y), (aw, ah)) = (area.off?, area.ext?);
    if w <= 0 || h <= 0 || aw <= 0 || ah <= 0 {
        return None;
    }
    let k = (aw as f64 / w as f64).min(ah as f64 / h as f64);
    let (nw, nh) = ((w as f64 * k).round() as i64, (h as f64 * k).round() as i64);
    Some(Xfrm {
        off: Some((x + (aw - nw) / 2, y + (ah - nh) / 2)),
        ext: Some((nw, nh)),
        ..Xfrm::default()
    })
}

fn reset_picture(pres: &Presentation, slide: usize, p: &mut Picture) {
    let area = home(pres, slide, &p.nv);
    let ext = p.props.xfrm.as_ref().and_then(|x| x.ext);
    let geometry = p.props.geometry.take();
    p.props = ShapeProps {
        geometry,
        ..ShapeProps::default()
    };
    p.style = None;
    // A picture placeholder fills its box, as its crop was made for it.
    if p.nv.placeholder.as_ref().and_then(|x| x.kind.as_deref()) == Some("pic") {
        p.props.geometry = None;
        return;
    }
    // Without its own box the picture would be stretched over the placeholder's.
    p.props.xfrm = match (area, ext) {
        (Some(a), Some((w, h))) => fit(&a, w, h),
        (_, e) => e.map(|e| Xfrm {
            off: Some((0, 0)),
            ext: Some(e),
            ..Xfrm::default()
        }),
    };
}

fn reset_frame(pres: &Presentation, slide: usize, f: &mut GraphicFrame) {
    let Some(area) = home(pres, slide, &f.nv) else {
        return;
    };
    match f.content {
        // The height of a table comes from its rows.
        GraphicContent::Table(_) => f.xfrm.off = area.off,
        GraphicContent::Other(_) => {
            f.xfrm.off = area.off;
            f.xfrm.ext = area.ext;
        }
    }
}

/// Put `slides` back to their layouts.
pub(super) fn cmd_reset(tx: &mut Tx<'_>, slides: &[usize]) -> R<()> {
    for &i in slides {
        let Some(mut s) = tx.pres.slides.get(i).cloned() else {
            return super::refuse("noSlide");
        };
        let Some(lay) = tx.pres.layouts.get(s.layout) else {
            continue;
        };
        for n in &mut s.data.shapes {
            let Some(ph) = n.nv().and_then(|nv| nv.placeholder.as_ref()) else {
                continue;
            };
            // Without a counterpart there is nothing to go back to.
            if find_placeholder(&lay.data.shapes, ph, false).is_none() {
                continue;
            }
            match n {
                ShapeNode::Shape(sh) => reset_shape(sh),
                ShapeNode::Picture(p) => reset_picture(tx.pres, i, p),
                ShapeNode::Frame(f) => reset_frame(tx.pres, i, f),
                _ => {}
            }
        }
        let mut next = super::next_shape_id(tx.pres, i);
        for n in &lay.data.shapes {
            let ShapeNode::Shape(lp) = n else { continue };
            let Some(ph) = &lp.nv.placeholder else {
                continue;
            };
            // Header and footer placeholders are put on slides on purpose (Header & Footer).
            if matches!(ph.kind.as_deref(), Some("dt" | "ftr" | "sldNum" | "hdr")) {
                continue;
            }
            let present = s.data.shapes.iter().any(|x| {
                x.nv()
                    .and_then(|nv| nv.placeholder.as_ref())
                    .is_some_and(|p| find_placeholder(std::slice::from_ref(n), p, false).is_some())
            });
            if present {
                continue;
            }
            if let Some(mut p) = build::placeholder(next, ph.kind.as_deref(), ph.idx, &lp.nv.name) {
                // As the others, so that a second Reset finds nothing to do.
                if let ShapeNode::Shape(sh) = &mut p {
                    reset_shape(sh);
                }
                s.data.shapes.push(p);
                next += 1;
            }
        }
        replace_slide(tx, i, s)?;
    }
    Ok(())
}
