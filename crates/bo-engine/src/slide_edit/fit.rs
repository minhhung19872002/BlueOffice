//! "Shrink text on overflow" (ECMA-376 Part 1, §21.1.2.1.3 normAutofit).
//!
//! A slide shows the scale stored in the file and no other: text without one stands at its
//! full size and may run out of its box, as the reference presentation app opens such a deck.
//! The scale is worked out when the text, its format or its box is edited, and stored in the
//! same undo step ([`SlideEditor::fit_sync`]). Decks converted from another format get the
//! scales they lack once, while they are read ([`store_missing`]). The drawing part of a
//! diagram laid out here gets the final sizes of its text in the same way.

use super::geom::{node_xfrm, place_slide};
use super::ops::{node_at, PresFields};
use super::{find, Outcome, SlideEditor, SlideOp, Tx};
use bo_model::slide::{Autofit, GraphicContent, Presentation, RaisedRows, Shape, ShapeNode, Slide};
use bo_pptx::inherit::{chain, effective_body, theme_of, Level};
use bo_text::FontManager;
use std::collections::BTreeSet;

/// How far the undo history was looked at for text to fit.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Seen {
    /// Newest transaction made so far.
    newest: u64,
    /// The transaction on top of the history.
    top: u64,
    /// Its ops (typing adds to it).
    ops: usize,
}

/// Nothing stored: the text stands at its full size.
const FULL: Autofit = Autofit::Normal {
    font_scale: None,
    ln_spc_reduction: None,
};

/// The effective autofit of `s` when its text shrinks on overflow.
fn shrinks(pres: &Presentation, slide: usize, s: &Shape) -> Option<Autofit> {
    s.text.as_ref()?;
    effective_body(&chain(pres, Level::Slide(slide), s))
        .autofit
        .filter(|f| matches!(f, Autofit::Normal { .. }))
}

/// The autofit element the text of shape `id` needs, when another one is stored.
fn fitted(
    pres: &Presentation,
    slide: usize,
    id: u32,
    only_missing: bool,
    fonts: &mut FontManager,
) -> Option<(Vec<usize>, Autofit)> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, id)?;
    let Some(ShapeNode::Shape(s)) = node_at(pres, slide, &p.path) else {
        return None;
    };
    let now = shrinks(pres, slide, s)?;
    if only_missing && now != FULL {
        return None;
    }
    let (scale, reduction) = bo_pptx::shape_text_fit(pres, slide, s, p.b.w, p.b.h, fonts)?;
    let scale = (scale * 100_000.0).round() as i32;
    let reduction = (reduction * 100_000.0).round() as i32;
    let fit = Autofit::Normal {
        font_scale: (scale != 100_000).then_some(scale),
        ln_spc_reduction: (reduction > 0).then_some(reduction),
    };
    // Text that fits keeps inheriting its autofit (no new XML).
    (fit != now).then(|| (p.path.clone(), fit))
}

/// The shapes in `nodes`, with their groups' children.
fn shapes<'a>(nodes: &'a [ShapeNode], out: &mut Vec<&'a Shape>) {
    for n in nodes {
        match n {
            ShapeNode::Shape(s) => out.push(s),
            ShapeNode::Group(g) => shapes(&g.children, out),
            _ => {}
        }
    }
}

/// The groups in `nodes` changed their size or the scale of their children.
fn groups_resized(before: &[ShapeNode], after: &[ShapeNode]) -> bool {
    before.iter().zip(after).any(|(a, b)| match (a, b) {
        (ShapeNode::Group(a), ShapeNode::Group(b)) if a.nv.id == b.nv.id => {
            let size =
                |g: &bo_model::slide::GroupShape| g.props.xfrm.as_ref().map(|x| (x.ext, x.ch_ext));
            size(a) != size(b) || groups_resized(&a.children, &b.children)
        }
        _ => false,
    })
}

/// Shapes of `after` whose text may take another room than in `before`; `new` ones are added
/// when they lack a scale.
fn changed(
    pres: &Presentation,
    slide: usize,
    (before, after): (&[ShapeNode], &[ShapeNode]),
    changed: &mut BTreeSet<(usize, u32)>,
    new: &mut BTreeSet<(usize, u32)>,
) {
    let (mut old, mut now) = (Vec::new(), Vec::new());
    shapes(before, &mut old);
    shapes(after, &mut now);
    let all = groups_resized(before, after);
    let extent = |s: &Shape| {
        node_xfrm(pres, slide, &ShapeNode::Shape(Box::new(s.clone()))).and_then(|x| x.ext)
    };
    for s in now {
        let at = (slide, s.nv.id);
        match old.iter().find(|o| o.nv.id == s.nv.id) {
            None => {
                new.insert(at);
            }
            Some(o)
                if all
                    || o.text != s.text
                    || o.style != s.style
                    || o.nv.placeholder != s.nv.placeholder
                    || o.props.geometry != s.props.geometry
                    || (o.props.xfrm != s.props.xfrm && extent(o) != extent(s)) =>
            {
                changed.insert(at);
            }
            Some(_) => {}
        }
    }
}

/// What all slides draw their text with is another one than before (designs only added at the
/// end change nothing that is there).
fn restyled(before: &PresFields, after: &PresFields) -> bool {
    fn cut<T: PartialEq>(a: &[T], b: &[T]) -> bool {
        a.len() > b.len() || a != &b[..a.len()]
    }
    before.slide_size != after.slide_size
        || before.default_text_style != after.default_text_style
        || cut(&before.themes, &after.themes)
        || cut(&before.masters, &after.masters)
        || cut(&before.layouts, &after.layouts)
}

impl SlideEditor {
    fn seen_now(&self) -> Seen {
        let top = self.undo.last();
        Seen {
            newest: self.next_txn,
            top: top.map_or(0, |t| t.id),
            ops: top.map_or(0, |t| t.ops.len()),
        }
    }

    /// The undo history was joined, undone or redone: nothing in it is new.
    pub(super) fn fit_seen_now(&mut self) {
        self.fit_seen = self.seen_now();
    }

    /// After an edit: shapes that shrink their text and whose text, format or box changed
    /// store the scale they need now (same undo step). Copies keep what their original has.
    pub(super) fn fit_sync(
        &mut self,
        pres: &mut Presentation,
        out: &mut Outcome,
        fonts: &mut FontManager,
    ) {
        let (seen, now) = (self.fit_seen, self.seen_now());
        if now == seen {
            return;
        }
        self.fit_seen = now;
        let (mut edited, mut new) = (BTreeSet::new(), BTreeSet::new());
        let mut everywhere = false;
        let mut drawings = BTreeSet::new();
        for t in &self.undo {
            let from = match t.id {
                id if id > seen.newest => 0,
                id if id == seen.top => seen.ops,
                _ => continue,
            };
            for op in t.ops.iter().skip(from) {
                match op {
                    SlideOp::Nodes {
                        slide,
                        remove,
                        insert,
                        ..
                    } => changed(pres, *slide, (remove, insert), &mut edited, &mut new),
                    SlideOp::Slides {
                        index,
                        remove,
                        insert,
                    } => {
                        for (i, s) in insert.iter().enumerate() {
                            let same = |o: &&Slide| o.slide_id == s.slide_id;
                            let old = remove.iter().find(same);
                            let nodes = old.map_or(&[][..], |o| &o.data.shapes);
                            let (at, now) = (index + i, &s.data.shapes);
                            changed(pres, at, (nodes, now), &mut edited, &mut new);
                            if old.is_some_and(|o| o.layout != s.layout) {
                                let mut all = Vec::new();
                                shapes(now, &mut all);
                                edited.extend(all.iter().map(|s| (at, s.nv.id)));
                            }
                        }
                    }
                    SlideOp::Pres { before, after } => everywhere |= restyled(before, after),
                    SlideOp::Parts { insert, .. } => {
                        drawings.extend(insert.iter().map(|p| p.name.clone()));
                    }
                    SlideOp::Fields { .. } => {}
                }
            }
        }
        if everywhere {
            for (i, s) in pres.slides.iter().enumerate() {
                let mut all = Vec::new();
                shapes(&s.data.shapes, &mut all);
                edited.extend(all.iter().map(|s| (i, s.nv.id)));
            }
        }
        if out.copies {
            new.clear();
        }
        new.retain(|at| !edited.contains(at));
        let mut tx = Tx::new(pres);
        for ((slide, id), only_missing) in edited
            .into_iter()
            .map(|at| (at, false))
            .chain(new.into_iter().map(|at| (at, true)))
        {
            let Some((path, fit)) = fitted(tx.pres, slide, id, only_missing, fonts) else {
                continue;
            };
            let Some(mut n) = node_at(tx.pres, slide, &path).cloned() else {
                continue;
            };
            if let ShapeNode::Shape(s) = &mut n {
                if let Some(tb) = s.text.as_mut() {
                    tb.body_pr.autofit = Some(fit);
                }
            }
            if tx.replace_node(slide, &path, n).is_err() {
                tx.rollback();
                return;
            }
        }
        // Diagrams laid out by the edit: their drawing parts.
        for name in drawings {
            let theme = theme_of(tx.pres, Level::Slide(self.sel.slide));
            let Some(part) = tx.pres.parts.iter().find(|p| p.name == name) else {
                continue;
            };
            let kind = part.content_type.clone();
            let Some(data) = bo_pptx::diagram::fit_drawing(&part.data, theme, fonts) else {
                continue;
            };
            if super::chart::put_part(&mut tx, &name, kind.as_deref(), data).is_err() {
                tx.rollback();
                return;
            }
        }
        let ops = std::mem::take(&mut tx.ops);
        out.note(&ops);
        if let Some(last) = self.undo.last_mut() {
            last.ops.extend(ops);
        }
        self.fit_seen = self.seen_now();
    }
}

/// Rows of tables lower than their text get its height when a deck is opened, as in the reference
/// presentation app (§21.1.3.18 tr `h` is the least height). The file's heights
/// are kept beside them and written back while the table keeps its heights. A tenth of a point
/// and less is rounding and leaves the file as it is.
pub(crate) fn grow_rows(pres: &mut Presentation, fonts: &mut FontManager) {
    for slide in 0..pres.slides.len() {
        let mut nodes = std::mem::take(&mut pres.slides[slide].data.shapes);
        grow_rows_in(pres, slide, &mut nodes, fonts);
        pres.slides[slide].data.shapes = nodes;
    }
}

/// The deck with the row heights of its file, where they were not edited since.
pub(crate) fn with_stored_rows(pres: &Presentation) -> Presentation {
    fn lower(nodes: &mut [ShapeNode]) {
        for n in nodes {
            match n {
                ShapeNode::Group(g) => lower(&mut g.children),
                ShapeNode::Frame(f) => {
                    if let Some(stored) = f.with_stored_rows() {
                        **f = stored;
                    }
                }
                _ => {}
            }
        }
    }
    let mut pres = pres.clone();
    for s in &mut pres.slides {
        lower(&mut s.data.shapes);
    }
    pres
}

/// Raised rows become the rows' own height: what is written of `nodes` keeps it.
pub(super) fn keep_raised(nodes: &mut [ShapeNode]) {
    for n in nodes {
        match n {
            ShapeNode::Group(g) => keep_raised(&mut g.children),
            ShapeNode::Frame(f) => {
                if let GraphicContent::Table(t) = &mut f.content {
                    t.raised = None;
                }
            }
            _ => {}
        }
    }
}

fn grow_rows_in(
    pres: &Presentation,
    slide: usize,
    nodes: &mut [ShapeNode],
    fonts: &mut FontManager,
) {
    for n in nodes {
        match n {
            ShapeNode::Group(g) => grow_rows_in(pres, slide, &mut g.children, fonts),
            ShapeNode::Frame(f) => {
                let GraphicContent::Table(t) = &mut f.content else {
                    continue;
                };
                let needs = bo_pptx::table_row_needs(pres, slide, t, fonts);
                let stored: Vec<i64> = t.rows.iter().map(|r| r.h).collect();
                for (r, need) in t.rows.iter_mut().zip(needs) {
                    let need = (need * 12_700.0).ceil() as i64;
                    if need > r.h.saturating_add(1_270) {
                        r.h = need;
                    }
                }
                let rows: Vec<i64> = t.rows.iter().map(|r| r.h).collect();
                if rows != stored {
                    let (_, h) = super::table::size(t);
                    let frame = f
                        .xfrm
                        .ext
                        .as_mut()
                        .map(|ext| (std::mem::replace(&mut ext.1, h), h));
                    t.raised = Some(Box::new(RaisedRows {
                        stored,
                        rows,
                        frame,
                    }));
                }
            }
            _ => {}
        }
    }
}

/// Store the scale of every shape of a converted deck that shrinks its text and has none.
pub(crate) fn store_missing(pres: &mut Presentation, fonts: &mut FontManager) {
    for slide in 0..pres.slides.len() {
        let mut ids = Vec::new();
        shapes(&pres.slides[slide].data.shapes, &mut ids);
        let ids: Vec<u32> = ids.iter().map(|s| s.nv.id).collect();
        for id in ids {
            let Some((path, fit)) = fitted(pres, slide, id, true, fonts) else {
                continue;
            };
            let Some((last, parent)) = path.split_last() else {
                continue;
            };
            let node = super::ops::container_mut(pres, slide, parent)
                .ok()
                .and_then(|c| c.get_mut(*last));
            if let Some(ShapeNode::Shape(s)) = node {
                if let Some(tb) = s.text.as_mut() {
                    tb.body_pr.autofit = Some(fit);
                }
            }
        }
    }
}
