//! `textToSmartArt`: the paragraphs of the selected shape as a SmartArt (§21.4 DrawingML
//! diagrams) in its place; indented paragraphs become the children of the one above.
//! `picturesToSmartArt`: the selected pictures as one, an entry without text for each.

use super::geom::{find, place_slide, Rect};
use super::ops::Tx;
use super::picture::{image_of, picture_at, picture_paths};
use super::smartart::{cmd_insert_smartart, SmartItem};
use super::{node_clone, refuse, SlideSel, R};
use base64::Engine as _;
use bo_model::slide::{Placeholder, ShapeNode, TextBody};

/// The outline of a text body: one item per paragraph with text, no level skipped.
fn outline(tb: &TextBody) -> Vec<SmartItem> {
    let mut out: Vec<SmartItem> = Vec::new();
    for p in &tb.paragraphs {
        let text = p.text().replace('\n', " ").trim().to_owned();
        if text.is_empty() {
            continue;
        }
        let want = p.props.as_ref().and_then(|x| x.lvl).map_or(0, usize::from);
        let most = out.last().map_or(0, |l| l.level + 1);
        out.push(SmartItem {
            text,
            level: want.min(most),
            ..SmartItem::default()
        });
    }
    out
}

pub(super) fn cmd_text_to_smartart(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    layout: &str,
    look: (Option<&str>, Option<&str>),
) -> R<()> {
    let [id] = *sel.ids.as_slice() else {
        return refuse("noText");
    };
    let placed = place_slide(tx.pres, sel.slide);
    let Some(p) = find(&placed, id) else {
        return refuse("noText");
    };
    let (path, rect) = (p.path.clone(), p.b.bounds());
    let ShapeNode::Shape(s) = node_clone(tx.pres, sel.slide, &path)? else {
        return refuse("noText");
    };
    let items = s.text.as_ref().map(outline).unwrap_or_default();
    if items.is_empty() {
        return refuse("noText");
    }
    super::cmd_delete(tx, sel)?;
    cmd_insert_smartart(tx, sel, layout, &items, look, Some(rect))?;
    // Same place in the stacking order and, for a placeholder, the same placeholder
    // (§19.3.1.21 graphicFrame: nvPr/ph), so its empty prompt does not come back.
    to_place(tx, sel, path.first().copied(), s.nv.placeholder)
}

/// The diagram just inserted on top to `at` in the stacking order.
fn to_place(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    at: Option<usize>,
    placeholder: Option<Placeholder>,
) -> R<()> {
    let last = tx
        .pres
        .slides
        .get(sel.slide)
        .map_or(0, |s| s.data.shapes.len())
        .saturating_sub(1);
    let mut n = tx.remove_node(sel.slide, &[last])?;
    if let ShapeNode::Frame(f) = &mut n {
        f.nv.placeholder = placeholder;
    }
    tx.insert_nodes(sel.slide, &[], at.map_or(last, |i| i.min(last)), vec![n])?;
    Ok(())
}

pub(super) fn cmd_pictures_to_smartart(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    layout: &str,
    look: (Option<&str>, Option<&str>),
) -> R<()> {
    let paths = picture_paths(tx.pres, sel);
    if paths.is_empty() || paths.len() != sel.ids.len() {
        return refuse("noPicture");
    }
    let mut items = Vec::new();
    for path in &paths {
        let pic = picture_at(tx.pres, sel.slide, path)?;
        let Some((_, data)) = image_of(tx.pres, sel.slide, &pic) else {
            return refuse("badPicture");
        };
        let mime = match bo_render::image::sniff(&data) {
            bo_render::image::Format::Png => "png",
            bo_render::image::Format::Jpeg => "jpeg",
            bo_render::image::Format::Other => return refuse("badPicture"),
        };
        items.push(SmartItem {
            picture: Some(format!(
                "data:image/{mime};base64,{}",
                base64::engine::general_purpose::STANDARD.encode(&data)
            )),
            // The picture keeps what was cut off it (§20.1.8.55 srcRect).
            crop: pic.blip.src_rect,
            ..SmartItem::default()
        });
    }
    let placed = place_slide(tx.pres, sel.slide);
    let all: Vec<Rect> = sel
        .ids
        .iter()
        .filter_map(|id| find(&placed, *id))
        .map(|p| p.b.bounds())
        .collect();
    let (x, y) = all
        .iter()
        .fold((f64::MAX, f64::MAX), |(x, y), r| (x.min(r.x), y.min(r.y)));
    let (right, bottom) = all.iter().fold((f64::MIN, f64::MIN), |(a, b), r| {
        (a.max(r.x + r.w), b.max(r.y + r.h))
    });
    let rect = Rect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    };
    super::cmd_delete(tx, sel)?;
    cmd_insert_smartart(tx, sel, layout, &items, look, Some(rect))?;
    let at = paths.iter().filter_map(|p| p.first().copied()).min();
    to_place(tx, sel, at, None)
}
