//! Arrange › Rotate: quarter turns and mirroring of the selected objects (ECMA-376 Part 1,
//! §20.1.7.6 xfrm `rot`, `flipH`, `flipV`), each about its own centre.

use super::geom::{place_slide, BoxR};
use super::ops::Tx;
use super::{apply_box, node_clone, refuse, selected, toggle_flips, Placed, SlideSel, R};
use bo_model::slide::ShapeNode;

/// Every selected object that can be turned gets the box `turn` makes of its own, then `flip`
/// (left to right, top to bottom). Tables, charts and diagrams (§19.3.1.21 graphicFrame)
/// stand upright.
fn each(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    turn: impl Fn(&BoxR) -> BoxR,
    flip: (bool, bool),
) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let items: Vec<Placed> = selected(&placed, &sel.ids).into_iter().cloned().collect();
    let mut any = false;
    for p in items {
        let mut n = node_clone(tx.pres, sel.slide, &p.path)?;
        if matches!(n, ShapeNode::Frame(_) | ShapeNode::Other(_)) {
            continue;
        }
        // An inherited box becomes the object's own.
        apply_box(tx.pres, sel.slide, &mut n, &p, &turn(&p.b));
        toggle_flips(&mut n, flip.0, flip.1);
        tx.replace_node(sel.slide, &p.path, n)?;
        any = true;
    }
    if any {
        Ok(())
    } else {
        refuse("noSelection")
    }
}

/// `turnShapes`: `degrees` more, clockwise.
pub(super) fn cmd_turn(tx: &mut Tx<'_>, sel: &SlideSel, degrees: f64) -> R<()> {
    if !degrees.is_finite() {
        return refuse("badAngle");
    }
    let turn = |b: &BoxR| BoxR {
        rot: (b.rot + degrees).rem_euclid(360.0),
        ..*b
    };
    each(tx, sel, turn, (false, false))
}

/// `flipShapes`: mirrored left to right (`horizontal`) or top to bottom, as seen: a turned
/// object leans the other way afterwards.
pub(super) fn cmd_flip(tx: &mut Tx<'_>, sel: &SlideSel, horizontal: bool) -> R<()> {
    let turn = |b: &BoxR| BoxR {
        rot: (-b.rot).rem_euclid(360.0),
        ..*b
    };
    each(tx, sel, turn, (horizontal, !horizontal))
}
