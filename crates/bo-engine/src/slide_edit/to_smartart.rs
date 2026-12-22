//! `textToSmartArt`: the paragraphs of the selected shape as a SmartArt (§21.4 DrawingML
//! diagrams) in its place; indented paragraphs become the children of the one above.

use super::geom::{find, place_slide};
use super::ops::Tx;
use super::smartart::{cmd_insert_smartart, SmartItem};
use super::{node_clone, refuse, SlideSel, R};
use bo_model::slide::{ShapeNode, TextBody};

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
    let last = tx
        .pres
        .slides
        .get(sel.slide)
        .map_or(0, |s| s.data.shapes.len())
        .saturating_sub(1);
    let mut n = tx.remove_node(sel.slide, &[last])?;
    if let ShapeNode::Frame(f) = &mut n {
        f.nv.placeholder.clone_from(&s.nv.placeholder);
    }
    tx.insert_nodes(
        sel.slide,
        &[],
        path.first().map_or(last, |i| (*i).min(last)),
        vec![n],
    )?;
    Ok(())
}
