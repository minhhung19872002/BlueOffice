//! Duplicate (Ctrl+D) keeps the distance the last copies were moved by: duplicate, move the
//! copy where it belongs, and every further Ctrl+D continues the row.

use super::geom::{find, place_slide, Rect};
use super::{cmd_duplicate, Outcome, SlideEditor, SlideSel};
use bo_model::slide::Presentation;

/// Offset of the first copies, in points.
pub(super) const OFFSET: f64 = 12.0;

/// Copies made by Duplicate and still selected.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Copies {
    /// The copies (slide and shapes).
    of: SlideSel,
    /// Top-left corner of what they were copied from, slide points.
    from: (f64, f64),
}

/// Top-left corner of the selected shapes.
fn corner(pres: &Presentation, sel: &SlideSel) -> Option<(f64, f64)> {
    let placed = place_slide(pres, sel.slide);
    let boxes = sel.ids.iter().filter_map(|id| find(&placed, *id));
    Rect::union_all(boxes.map(|p| p.b.bounds())).map(|r| (r.x, r.y))
}

/// Before each command: another selection ends the row.
pub(super) fn keep(ed: &mut SlideEditor) {
    if ed.duplicated.as_ref().is_some_and(|c| c.of != ed.sel) {
        ed.duplicated = None;
    }
}

/// Duplicate the selected shapes.
pub(super) fn run(ed: &mut SlideEditor, pres: &mut Presentation, out: &mut Outcome) {
    let from = corner(pres, &ed.sel);
    let offset = match (&ed.duplicated, from) {
        // Copies put exactly on what they were copied from would hide the next ones.
        (Some(last), Some((x, y))) if (x - last.from.0).hypot(y - last.from.1) > 0.5 => {
            (x - last.from.0, y - last.from.1)
        }
        _ => (OFFSET, OFFSET),
    };
    ed.mutate(pres, out, |tx, sel| cmd_duplicate(tx, sel, offset));
    if out.error.is_none() {
        ed.duplicated = from.map(|from| Copies {
            of: ed.sel.clone(),
            from,
        });
    }
}
