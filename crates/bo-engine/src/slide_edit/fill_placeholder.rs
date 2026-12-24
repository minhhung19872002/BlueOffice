//! `fillPlaceholder`: the object just inserted (the selection) goes into an empty placeholder:
//! it takes the placeholder's box, its place in the stacking order and its §19.3.1.36 `ph`, so
//! the slide's layout still knows it. A picture placeholder is covered and the overhang cropped
//! (§20.1.8.55 srcRect); elsewhere a picture lies in the middle
//! in its own size, smaller if it does not fit (measured on the reference app).

use super::geom::{find, place_slide, BoxR};
use super::ops::Tx;
use super::{apply_box, node_clone, refuse, shape_props, SlideSel, R};
use bo_model::slide::{GraphicContent, ShapeNode};

/// Crop (l, t, r, b in 1/1000 %) of a picture `w × h` so that it covers a box of `bw × bh`.
fn cover(w: f64, h: f64, bw: f64, bh: f64) -> [i32; 4] {
    let k = (bw / w).max(bh / h);
    let part = |have: f64, need: f64| ((1.0 - need / (have * k)) / 2.0 * 100_000.0).round() as i32;
    let (x, y) = (part(w, bw).max(0), part(h, bh).max(0));
    [x, y, x, y]
}

/// Put the selected object into placeholder `id` of the current slide.
pub(super) fn cmd_fill_placeholder(tx: &mut Tx<'_>, sel: &SlideSel, id: u32) -> R<()> {
    let [new] = sel.ids.as_slice() else {
        return refuse("noSelection");
    };
    let placed = place_slide(tx.pres, sel.slide);
    let (Some(to), Some(from)) = (find(&placed, id), find(&placed, *new)) else {
        return refuse("noShape");
    };
    if id == *new {
        return refuse("noShape");
    }
    let ShapeNode::Shape(place) = node_clone(tx.pres, sel.slide, &to.path)? else {
        return refuse("noPlaceholder");
    };
    let Some(ph) = place.nv.placeholder.clone() else {
        return refuse("noPlaceholder");
    };
    let mut n = node_clone(tx.pres, sel.slide, &from.path)?;
    let mut b = to.b;
    if b.w <= 0.0 || b.h <= 0.0 {
        return refuse("badBox");
    }
    let (w, h) = (from.b.w, from.b.h);
    if let ShapeNode::Picture(p) = &mut n {
        if w > 0.0 && h > 0.0 {
            if ph.kind.as_deref() == Some("pic") {
                let crop = cover(w, h, b.w, b.h);
                p.blip.src_rect = crop.iter().any(|v| *v != 0).then_some(crop);
            } else {
                let k = (b.w / w).min(b.h / h).min(1.0);
                b = BoxR {
                    w: w * k,
                    h: h * k,
                    ..b
                };
            }
        }
    }
    if let ShapeNode::Frame(f) = &n {
        // A table keeps the height of its rows, at the top of the placeholder.
        if matches!(f.content, GraphicContent::Table(_)) {
            b = BoxR {
                h,
                cy: b.cy - b.h / 2.0 + h / 2.0,
                ..b
            };
        }
    }
    apply_box(tx.pres, sel.slide, &mut n, from, &b);
    if let Some(nv) = shape_props::nv_mut(&mut n) {
        nv.placeholder = Some(ph);
    }
    // The new object is the topmost one: taking it out moves nothing before the placeholder.
    if from.path <= to.path || from.path.len() != to.path.len() {
        return refuse("noPlaceholder");
    }
    tx.remove_node(sel.slide, &from.path)?;
    tx.replace_node(sel.slide, &to.path, n)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::cover;

    #[test]
    fn a_wide_picture_loses_its_sides() {
        assert_eq!(cover(200.0, 100.0, 50.0, 50.0), [25_000, 0, 25_000, 0]);
        assert_eq!(cover(100.0, 200.0, 50.0, 50.0), [0, 25_000, 0, 25_000]);
        assert_eq!(cover(100.0, 100.0, 10.0, 10.0), [0; 4]);
    }
}
