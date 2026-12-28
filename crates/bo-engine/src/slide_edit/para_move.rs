//! Alt+Shift+↑ / ↓: the selected paragraphs change places with the one before or after them.

use super::geom::{find, place_slide};
use super::ops::Tx;
use super::rich::TextSel;
use super::{edit_table, node_clone, refuse, text, EditError, SlideSel, R};
use bo_model::slide::{ShapeNode, TextBody};

/// Moves the paragraphs (§21.1.2.2.6 p) the characters `a..=b` touch one place up or down, with
/// their formatting. The characters they moved by; `None` at the first or last place.
fn shift(tb: &mut TextBody, a: usize, b: usize, up: bool) -> Option<usize> {
    let ranges = text::para_ranges(tb);
    let touched = |&(s, e): &(usize, usize)| b >= s && a <= e;
    let first = ranges.iter().position(touched)?;
    let last = ranges.iter().rposition(touched)?;
    let other = if up { first.checked_sub(1)? } else { last + 1 };
    let (s, e) = *ranges.get(other)?;
    let p = tb.paragraphs.remove(other);
    tb.paragraphs.insert(if up { last } else { first }, p);
    Some(e - s + 1)
}

/// The command; the text selection stays on the paragraphs that moved.
pub(super) fn run(tx: &mut Tx<'_>, sel: &SlideSel, ts: TextSel, up: bool) -> R<TextSel> {
    let (a, b) = (ts.start.min(ts.end), ts.start.max(ts.end));
    let mut by = None;
    if let Some((r, c)) = ts.cell {
        edit_table(tx, sel, ts.id, |t| {
            let cell = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c));
            by = cell
                .and_then(|c| c.text.as_mut())
                .and_then(|tb| shift(tb, a, b, up));
            true
        })?;
    } else {
        let path = find(&place_slide(tx.pres, sel.slide), ts.id)
            .map(|p| p.path.clone())
            .ok_or(EditError::Refused("noShape"))?;
        let mut n = node_clone(tx.pres, sel.slide, &path)?;
        let ShapeNode::Shape(s) = &mut n else {
            return refuse("noText");
        };
        by = s.text.as_mut().and_then(|tb| shift(tb, a, b, up));
        if by.is_some() {
            tx.replace_node(sel.slide, &path, n)?;
        }
    }
    let at = |x: usize| match by {
        Some(n) if up => x.saturating_sub(n),
        Some(n) => x + n,
        None => x,
    };
    Ok(TextSel {
        start: at(ts.start),
        end: at(ts.end),
        ..ts
    })
}
