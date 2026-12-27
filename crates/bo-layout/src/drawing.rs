//! Shapes and text boxes (ECMA-376 Part 1, §20.1.9 shape geometry; §17.17.1
//! txbxContent): the outline comes from the preset geometry engine of `bo-drawingml`,
//! the text is stacked like a table cell inside the text rectangle minus the body
//! insets (§21.1.2.1.1 bodyPr lIns/tIns/rIns/bIns, anchor).

use crate::blocks::{stack_blocks, Ctx};
use crate::paragraph::WrapZone;
use crate::types::{Layer, Line, LineRotation, LineSource, Page, PageItem, PathCmd, ShapePath};
use crate::LayoutError;
use bo_drawingml::geom::{eval_preset, rect_geometry, FillMode, Seg};
use bo_model::slide::Guide;
use bo_model::{Image, Shape, ShapeArt, TextAnchor, TextPath};
use bo_text::PathCmd as OutlineCmd;
use std::sync::Arc;

/// Inner text rectangle of a text box before its rotation, relative to its outer
/// drawing frame, and its text direction in degrees (0, 90 for `vert`, -90 for
/// `vert270`; §21.1.2.1.1 bodyPr vert). Linked text-box stories use this to continue a
/// line in the next frame.
fn linked_text_box(img: &Image, shape: &Shape) -> ([f32; 4], i32) {
    let turn = match shape.style.as_deref().and_then(|s| s.vert.as_deref()) {
        Some("vert") => 90,
        Some("vert270") => -90,
        _ => 0,
    };
    let (w, h) = (
        img.width.to_pt().max(0.0) as f64,
        img.height.to_pt().max(0.0) as f64,
    );
    let av: Vec<Guide> = shape
        .adjust
        .iter()
        .map(|(n, v)| Guide {
            name: n.clone(),
            fmla: format!("val {v}"),
        })
        .collect();
    let geom = eval_preset(&shape.preset, &av, w, h)
        .and_then(Result::ok)
        .unwrap_or_else(|| rect_geometry(w, h));
    let [l, t, r, b] = geom.text_rect.map(|v| v as f32);
    let [il, it, ir, ib] = text_insets(shape);
    let inner_w = ((r - l).abs() - il - ir).max(1.0);
    let inner_h = ((b - t).abs() - it - ib).max(0.0);
    ([l.min(r) + il, t.min(b) + it, inner_w, inner_h], turn)
}

/// Body insets of a shape's text (§21.1.2.1.1 bodyPr lIns/tIns/rIns/bIns), counted from
/// the inner edge of its outline: the text moves in by half the line width on every side
/// (black-box: a 6 pt outline moves the first line 3 pt down and right, none keeps it at
/// the inset).
fn text_insets(shape: &Shape) -> [f32; 4] {
    let half = shape
        .line
        .as_ref()
        .map_or(0.0, |l| l.width.to_pt().max(0.0) / 2.0);
    shape.insets.map(|v| v.to_pt() + half)
}

#[derive(Clone, Copy)]
struct LinkedFrame {
    para: u32,
    at: u32,
    page: usize,
    x: f32,
    y: f32,
    inner: [f32; 4],
    turn: i32,
    /// Outer size of the box (points).
    size: (f32, f32),
    /// Turn of horizontal text with the shape (rotation, a vertical flip), degrees.
    spin: f32,
}

/// Turn of a shape's horizontal text (black-box: the lines turn with the shape about the
/// box centre, a vertical flip turns them upside down).
fn text_spin(img: &Image, shape: &Shape) -> f32 {
    crate::blocks::rotation_of(img) + if shape.flip_v { 180.0 } else { 0.0 }
}

/// Frames of the linked text-box story that `shape` heads (`wps:txbx` with an id that
/// later `wps:linkedTxbx` boxes continue), in sequence order: (line length, room across
/// the lines, text direction) of each frame's text rectangle. `None` unless the frames
/// share one direction and their line lengths differ (equal lengths keep the line breaks
/// of the first box).
pub(crate) fn chain_frames(
    doc: &bo_model::Document,
    shape: &Shape,
) -> Option<Vec<(f32, f32, f32)>> {
    let link = shape.text_link.as_deref().filter(|l| l.seq == 0)?;
    shape.text.as_ref()?;
    let chain = bo_model::index::linked_text_box_chain(doc, link.id)?;
    if chain.len() < 2 {
        return None;
    }
    let mut frames = Vec::with_capacity(chain.len());
    let mut first_turn = None;
    for &(para, at, _) in &chain {
        let image = bo_model::index::body_drawing_at(doc, para, at)?;
        let (inner, turn) = linked_text_box(image, image.shape.as_deref()?);
        if *first_turn.get_or_insert(turn) != turn {
            return None;
        }
        frames.push(if turn == 0 {
            (inner[2], inner[3], turn as f32)
        } else {
            (inner[3], inner[2], turn as f32)
        });
    }
    if frames.iter().all(|f| (f.0 - frames[0].0).abs() < 0.01) {
        return None;
    }
    Some(frames)
}

/// The frame each line of a linked story goes to, as [`flow_linked_text_boxes`] pours
/// them: `lines` are (top, height) across the story in its stack, `rooms` the room of
/// each frame across its lines, `used` what the first frame has used before the first
/// line. A line goes on to the next frame when it does not fit in the room left.
fn pour_plan(lines: &[(f32, f32)], rooms: &[f32], mut used: f32) -> Vec<usize> {
    let mut frame = 0usize;
    let mut previous_bottom: Option<f32> = None;
    let mut plan = Vec::with_capacity(lines.len());
    for &(top, height) in lines {
        let mut gap = previous_bottom.map_or(0.0, |bottom| (top - bottom).max(0.0));
        while used + gap + height > rooms[frame] + 0.01 && frame + 1 < rooms.len() {
            frame += 1;
            used = 0.0;
            gap = 0.0;
        }
        plan.push(frame);
        used += gap + height;
        previous_bottom = Some(top + height);
    }
    plan
}

/// Stack a linked story whose frames have different line lengths (black-box: the
/// reference breaks the lines of a chain of 100, 300 and 180 pt boxes at each box's
/// width, a paragraph continuing in the next box with that box's width). The story is
/// laid out at the longest line length with zones narrowing each run of lines to the
/// frame it is poured into; where the frames start in the stack is found again until it
/// settles (a line that does not fit at the bottom of a frame opens the next one).
fn stack_linked_story(
    ctx: &mut Ctx<'_>,
    blocks: &[bo_model::Block],
    frames: &[(f32, f32, f32)],
) -> Result<(crate::blocks::Stack, f32), LayoutError> {
    let widest = frames.iter().map(|f| f.0).fold(1.0f32, f32::max);
    let vertical = frames[0].2 != 0.0;
    // Columns of vertical text stand further apart once laid (spread_vertical).
    let k = if vertical { VERTICAL_LINE_SCALE } else { 1.0 };
    let rooms: Vec<f32> = frames.iter().map(|f| f.1).collect();
    let mut starts: Vec<f32> = frames
        .iter()
        .scan(0.0f32, |at, f| {
            let s = *at;
            *at += f.1 / k;
            Some(s)
        })
        .collect();
    let mut st = None;
    for _ in 0..6 {
        let zones: Vec<WrapZone> = frames
            .iter()
            .enumerate()
            .filter(|(_, f)| f.0 < widest - 0.01)
            .map(|(i, f)| WrapZone {
                top: starts[i],
                bottom: starts.get(i + 1).copied().unwrap_or(f32::MAX / 4.0),
                left: f.0,
                right: widest + 10_000.0,
                side: bo_model::WrapText::Left,
                outline: None,
            })
            .collect();
        ctx.story_zones = Some(zones);
        let stack = stack_blocks(ctx, blocks, widest, false, None);
        ctx.story_zones = None;
        let stack = stack?;
        let lines: Vec<(f32, f32)> = stack
            .bands
            .iter()
            .flat_map(|(top, band)| band.lines.iter().map(move |l| (top + l.top, l.height)))
            .collect();
        let scaled: Vec<(f32, f32)> = lines.iter().map(|&(t, h)| (t * k, h * k)).collect();
        let used = if vertical {
            0.0
        } else {
            scaled.first().map_or(0.0, |l| l.0.max(0.0))
        };
        let plan = pour_plan(&scaled, &rooms, used);
        let mut next = starts.clone();
        for (i, slot) in next.iter_mut().enumerate().skip(1) {
            if let Some(j) = plan.iter().position(|&f| f >= i) {
                if plan[j] == i {
                    *slot = lines[j].0;
                }
            }
        }
        // Frames that get no line follow the previous one.
        for i in 1..next.len() {
            if next[i] < next[i - 1] {
                next[i] = next[i - 1] + rooms[i - 1] / k;
            }
        }
        let settled = next.iter().zip(&starts).all(|(a, b)| (a - b).abs() < 0.01);
        st = Some(stack);
        if settled {
            break;
        }
        starts = next;
    }
    match st {
        Some(stack) => Ok((stack, widest)),
        None => Err(LayoutError::NoFonts),
    }
}

impl LinkedFrame {
    /// The text rectangle on the page: overset text is cut at its edge.
    fn clip(&self) -> [f32; 4] {
        let [l, t, w, h] = self.inner;
        [self.x + l, self.y + t, w, h]
    }
}

/// Page-space bounding box `[x0, y0, x1, y1]` of a line as drawn (after its rotation).
fn drawn_box(line: &Line) -> [f32; 4] {
    let x0 = line.fragments.iter().map(|f| f.x).fold(f32::MAX, f32::min);
    let x1 = line
        .fragments
        .iter()
        .map(|f| f.x + f.width)
        .fold(f32::MIN, f32::max);
    let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (0.0, 0.0) };
    let (y0, y1) = (line.top, line.top + line.height);
    let Some(r) = line.rotation else {
        return [x0, y0, x1, y1];
    };
    let pts = [
        r.apply(x0, y0),
        r.apply(x1, y0),
        r.apply(x0, y1),
        r.apply(x1, y1),
    ];
    pts.iter().fold(
        [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
        |[a, b, c, d], &(x, y)| [a.min(x), b.min(y), c.max(x), d.max(y)],
    )
}

/// Columns of vertical text (text boxes, table cells) stand further apart than the same
/// lines laid horizontally (black-box, single spacing; table cells 13.246 against 12.885: Cambria 11 pt 13.245 against 12.896 pt,
/// Times New Roman 11 pt 12.968 against 12.649, Calibri 11 pt 13.753 against 13.428,
/// Cambria 22 pt 26.5 against 25.79; 1.15 and double spacing scale alike).
const VERTICAL_LINE_SCALE: f32 = 1.026;

/// The stacked lines of vertical text spread by [`VERTICAL_LINE_SCALE`]: each line
/// keeps its place in the stack scaled and takes the extra room before its text (the
/// first column stands that much further from the start edge). Returns the bands and the
/// new stack depth.
pub(crate) fn spread_vertical(
    bands: Vec<(f32, crate::blocks::Band)>,
    depth: f32,
) -> (Vec<(f32, crate::blocks::Band)>, f32) {
    let k = VERTICAL_LINE_SCALE;
    let bands = bands
        .into_iter()
        .map(|(top, mut band)| {
            for l in &mut band.lines {
                let (t, h) = (l.top, l.height);
                // Absolute place in the stack: band top + line top.
                let new_t = (top + t) * k - top;
                l.translate(0.0, new_t - t + h * (k - 1.0));
                l.top = new_t;
                l.height = h * k;
            }
            (top, band)
        })
        .collect();
    (bands, depth * k)
}

/// `first`, then a turn of `degrees` about `centre`: one rotation by the sum of the angles
/// about the point that both together leave fixed.
fn compose(first: LineRotation, degrees: f32, centre: (f32, f32)) -> LineRotation {
    let total = first.degrees + degrees;
    // Where the pair takes the origin is the translation of the combined map
    // x ↦ R(total)·x + t; its fixed point q solves (I − R(total))·q = t.
    let second = LineRotation {
        degrees,
        cx: centre.0,
        cy: centre.1,
    };
    let (tx, ty) = {
        let (x, y) = first.apply(0.0, 0.0);
        second.apply(x, y)
    };
    let (s, c) = total.to_radians().sin_cos();
    // I − R = [[1 − c, s], [−s, 1 − c]]; det = (1 − c)² + s².
    let det = (1.0 - c) * (1.0 - c) + s * s;
    if det.abs() < 1e-9 {
        return LineRotation {
            degrees: total,
            ..first
        };
    }
    let qx = ((1.0 - c) * tx - s * ty) / det;
    let qy = (s * tx + (1.0 - c) * ty) / det;
    LineRotation {
        degrees: total,
        cx: qx,
        cy: qy,
    }
}

/// `rect` (drawn coordinates) in the line's own coordinates, before its rotation.
pub(crate) fn own_rect(line: &Line, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    let Some(r) = line.rotation else {
        return [x, y, w, h];
    };
    let pts = [
        r.invert(x, y),
        r.invert(x + w, y),
        r.invert(x, y + h),
        r.invert(x + w, y + h),
    ];
    let [a, b, c, d] = pts.iter().fold(
        [f32::MAX, f32::MAX, f32::MIN, f32::MIN],
        |[a, b, c, d], &(px, py)| [a.min(px), b.min(py), c.max(px), d.max(py)],
    );
    [a, b, c - a, d - b]
}

/// Pour the columns of a vertical linked story (`turn` 90: first column at the right,
/// next ones to its left; -90: from the left) into `frames` in order. Columns keep
/// their line breaks and the gaps between them; a column that does not fit across the
/// frame's inner width goes to the next frame, and the last frame cuts overset text at
/// the edge of its text rectangle (black-box: the reference shows the following columns
/// in the second box, the one that does not fit cut inside the insets).
fn flow_vertical(frames: &[LinkedFrame], lines: Vec<Line>, pages: &mut [Page]) {
    let root = frames[0];
    let source_y = root.y + root.inner[1];
    let forward = root.turn > 0;
    let mut frame = 0usize;
    let mut used = 0.0f32;
    let mut previous: Option<[f32; 4]> = None;
    for mut line in lines {
        let b = drawn_box(&line);
        let thick = b[2] - b[0];
        let mut gap = previous.map_or(0.0, |p| {
            if forward {
                (p[0] - b[2]).max(0.0)
            } else {
                (b[0] - p[2]).max(0.0)
            }
        });
        loop {
            let room = frames[frame].inner[2];
            if used + gap + thick <= room + 0.01 || frame + 1 == frames.len() {
                break;
            }
            frame += 1;
            used = 0.0;
            gap = 0.0;
        }
        // Overset text of the last frame: a column that starts inside it is drawn cut
        // at the edge of the text rectangle, later ones are dropped.
        if used + gap >= frames[frame].inner[2] {
            break;
        }
        let target = frames[frame];
        let left = target.x + target.inner[0];
        let x = if forward {
            left + target.inner[2] - used - gap - thick
        } else {
            left + used + gap
        };
        let dx = x - b[0];
        let dy = target.y + target.inner[1] - source_y;
        line.translate(dx, dy);
        line.clip = Some(own_rect(&line, target.clip()));
        if let LineSource::TextBox { para, at, .. } = &mut line.source {
            *para = target.para;
            *at = target.at;
        }
        pages[target.page].lines.push(line);
        used += gap + thick;
        previous = Some(b);
    }
}

/// Find the visible frame for a body text box. The first full-size shape item is
/// the frame outline; later shape items, if any, are text effects and must not be
/// mistaken for a second linked box.
fn linked_frame(pages: &[Page], image: &Image, para: u32, at: u32) -> Option<(usize, f32, f32)> {
    let (w, h) = (image.width.to_pt(), image.height.to_pt());
    pages.iter().enumerate().find_map(|(pi, page)| {
        page.items.iter().find_map(|item| match item {
            PageItem::Shape {
                x,
                y,
                w: item_w,
                h: item_h,
                source: LineSource::TextBox { para: p, at: a, .. },
                ..
            } if *p == para
                && *a == at
                && (*item_w - w).abs() < 0.1
                && (*item_h - h).abs() < 0.1 =>
            {
                Some((pi, *x, *y))
            }
            _ => None,
        })
    })
}

/// Continue a linked DrawingML text-box story through its following frames.
///
/// Word stores the blocks only in the first `wps:txbx`; every `linkedTxbx` merely
/// supplies another frame. Normal paragraph layout therefore builds all lines at the
/// first frame. Once the frames have their final page positions this pass pours those
/// lines into the available horizontal rectangles in sequence. It deliberately keeps
/// the original line breaks: each shape can be on a different page, while rewrapping
/// partially consumed paragraphs requires a story-level line breaker. The common case
/// (linked columns with equal widths) is exact, retains caret offsets, and never lets
/// text paint outside the last linked box.
pub(crate) fn flow_linked_text_boxes(doc: &bo_model::Document, pages: &mut [Page]) {
    let mut ids = std::collections::BTreeSet::new();
    for path in bo_model::index::body_paragraphs(doc) {
        let Some(paragraph) = bo_model::index::para_at(doc, &path) else {
            continue;
        };
        for run in &paragraph.runs {
            for item in &run.content {
                let Some(link) = (match item {
                    bo_model::RunContent::Image(image) => image
                        .shape
                        .as_deref()
                        .and_then(|shape| shape.text_link.as_deref()),
                    _ => None,
                }) else {
                    continue;
                };
                ids.insert(link.id);
            }
        }
    }
    for id in ids {
        let Some(chain) = bo_model::index::linked_text_box_chain(doc, id) else {
            continue;
        };
        if chain.len() < 2 {
            continue;
        }
        let mut frames = Vec::with_capacity(chain.len());
        for &(para, at, _) in &chain {
            let Some(image) = bo_model::index::body_drawing_at(doc, para, at) else {
                break;
            };
            let Some(shape) = image.shape.as_deref() else {
                break;
            };
            let (inner, turn) = linked_text_box(image, shape);
            let Some((page, x, y)) = linked_frame(pages, image, para as u32, at as u32) else {
                break;
            };
            frames.push(LinkedFrame {
                para: para as u32,
                at: at as u32,
                page,
                x,
                y,
                inner,
                turn,
                size: (image.width.to_pt(), image.height.to_pt()),
                spin: text_spin(image, shape),
            });
        }
        // Every frame of a chain takes the direction of the story (mixed directions are
        // left in their single boxes); vertical chains are not turned with their shapes.
        if frames.len() != chain.len()
            || frames.iter().any(|f| f.turn != frames[0].turn)
            || (frames[0].turn != 0 && frames.iter().any(|f| f.spin != 0.0))
        {
            continue;
        }
        let root = frames[0];
        let mut lines = Vec::new();
        for page in pages.iter() {
            lines.extend(page.lines.iter().filter_map(|line| match line.source {
                LineSource::TextBox { para, at, .. } if para == root.para && at == root.at => {
                    Some(line.clone())
                }
                _ => None,
            }));
        }
        if lines.is_empty() {
            continue;
        }
        // Do not discard the original lines until every target frame was found. A
        // malformed document can have duplicate sequence numbers, and must remain
        // visible rather than losing text.
        for page in pages.iter_mut() {
            page.lines.retain(|line| {
                !matches!(line.source, LineSource::TextBox { para, at, .. } if para == root.para && at == root.at)
            });
        }
        if root.turn != 0 {
            flow_vertical(&frames, lines, pages);
            continue;
        }
        let source_x = root.x + root.inner[0];
        let source_y = root.y + root.inner[1];
        // Text effects drawn as page items (highlight, underline, shading) of the story's
        // lines go with their lines (black-box: a highlighted, underlined run continues so
        // in the next box).
        let mut effects = story_items(&mut pages[root.page], &root, &lines);
        let mut frame = 0usize;
        let mut used = (lines[0].top - source_y).max(0.0);
        let mut previous_bottom = None;
        for (li, mut line) in lines.into_iter().enumerate() {
            let mut gap = previous_bottom.map_or(0.0, |bottom: f32| (line.top - bottom).max(0.0));
            loop {
                let room = frames[frame].inner[3];
                if used + gap + line.height <= room + 0.01 || frame + 1 == frames.len() {
                    break;
                }
                frame += 1;
                used = 0.0;
                gap = 0.0;
            }
            // The final frame cuts overset text at its text rectangle, matching a
            // fixed-size Word text box: a line that starts inside it is kept, later ones
            // dropped.
            if used + gap >= frames[frame].inner[3] {
                break;
            }
            let target = frames[frame];
            let dx = target.x + target.inner[0] - source_x;
            let dy = target.y + target.inner[1] + used + gap - line.top;
            line.translate(dx, dy);
            line.clip = Some(target.clip());
            // Lines turn with the shape of the frame they stand in, about its centre.
            line.rotation = (target.spin != 0.0).then(|| LineRotation {
                degrees: target.spin,
                cx: target.x + target.size.0 / 2.0,
                cy: target.y + target.size.1 / 2.0,
            });
            for item in effects.iter_mut().filter(|(l, _)| *l == li) {
                item.1.translate(dx, dy);
            }
            let moved: Vec<PageItem> = effects
                .iter()
                .filter(|(l, _)| *l == li)
                .map(|(_, i)| i.clone())
                .collect();
            pages[target.page].items.extend(moved);
            if let LineSource::TextBox { para, at, .. } = &mut line.source {
                *para = target.para;
                *at = target.at;
            }
            pages[target.page].lines.push(line.clone());
            used += gap + line.height;
            previous_bottom = Some(line.top + line.height - dy);
        }
    }
}

/// Take the page items of the first box's story lines (highlight and shading rectangles,
/// underline and strike rules) off `page`, each with the index of the line it belongs
/// to: items after the first box's frame item, within the story's left edge and the
/// widest line, and inside a line's band.
fn story_items(page: &mut Page, root: &LinkedFrame, lines: &[Line]) -> Vec<(usize, PageItem)> {
    let Some(start) = page.items.iter().position(|item| {
        matches!(item, PageItem::Shape { source: LineSource::TextBox { para, at, .. }, .. }
            if *para == root.para && *at == root.at)
    }) else {
        return Vec::new();
    };
    let left = root.x + root.inner[0] - 1.0;
    let right = lines
        .iter()
        .flat_map(|l| l.fragments.iter().map(|f| f.x + f.width))
        .fold(left + root.inner[2], f32::max)
        + 1.0;
    let line_of = |item: &PageItem| -> Option<usize> {
        let (x0, x1, y0, y1) = match item {
            PageItem::Rect { x, y, w, h, .. } => (*x, x + w, *y, y + h),
            PageItem::Rule { x1, y1, x2, y2, .. } => {
                (x1.min(*x2), x1.max(*x2), y1.min(*y2), y1.max(*y2))
            }
            _ => return None,
        };
        if x0 < left || x1 > right {
            return None;
        }
        let mid = f32::midpoint(y0, y1);
        lines.iter().position(|l| {
            y0 >= l.top - 0.5
                && y1 <= l.top + l.height + 0.5
                && mid >= l.top
                && mid <= l.top + l.height
        })
    };
    let mut taken = Vec::new();
    let mut kept = Vec::with_capacity(page.items.len());
    for (i, item) in std::mem::take(&mut page.items).into_iter().enumerate() {
        match (i > start).then(|| line_of(&item)).flatten() {
            Some(l) => taken.push((l, item)),
            None => kept.push(item),
        }
    }
    page.items = kept;
    taken
}

/// What a shape draws, relative to the top-left corner of its box.
#[derive(Debug, Clone, Default)]
pub(crate) struct Drawing {
    pub items: Vec<PageItem>,
    /// Text box lines ([`LineSource::TextBox`] with `para` 0: relative to the paragraph
    /// holding the shape, rebased like body lines).
    pub lines: Vec<Line>,
}

impl Drawing {
    /// Items and lines moved to (`x`, `y`); text box lines get body paragraph `para`
    /// (or [`LineSource::NO_PARA`]).
    pub fn placed(&self, x: f32, y: f32, para: Option<u32>) -> (Vec<PageItem>, Vec<Line>) {
        let items = self
            .items
            .iter()
            .cloned()
            .map(|mut i| {
                i.translate(x, y);
                if let Some(LineSource::TextBox { para: p, .. }) = i.source_mut() {
                    *p = para.unwrap_or(LineSource::NO_PARA);
                }
                i
            })
            .collect();
        let lines = self
            .lines
            .iter()
            .cloned()
            .map(|mut l| {
                l.translate(x, y);
                if let LineSource::TextBox { para: p, .. } = &mut l.source {
                    *p = para.unwrap_or(LineSource::NO_PARA);
                }
                l
            })
            .collect();
        (items, lines)
    }
}

/// An anchored (floating) drawing object of a paragraph.
#[derive(Debug, Clone)]
pub(crate) struct Float {
    pub img: Image,
    /// Its shape / text box, when it is not a picture.
    pub drawing: Option<Arc<Drawing>>,
    /// Relative body paragraph id of the anchor paragraph (text box lines).
    pub para: Option<u32>,
}

/// Paint layer of a drawing object (`behindDoc`, §20.4.2.3).
pub(crate) fn layer_of(img: &Image) -> Layer {
    if img.anchor.as_ref().is_some_and(|a| a.behind) {
        Layer::Back
    } else {
        Layer::Front
    }
}

/// Lay out a shape of `img` (anchored at index offset `at` of its paragraph).
pub(crate) fn shape_drawing(
    ctx: &mut Ctx<'_>,
    img: &Image,
    shape: &Shape,
    at: u32,
    column: f32,
) -> Result<Drawing, LayoutError> {
    let (w, h) = (
        img.width.to_pt().max(0.0) as f64,
        img.height.to_pt().max(0.0) as f64,
    );
    let av: Vec<Guide> = shape
        .adjust
        .iter()
        .map(|(n, v)| Guide {
            name: n.clone(),
            fmla: format!("val {v}"),
        })
        .collect();
    // §20.1.9.18 prstGeom (unknown presets and errors: the bounding rectangle); round 27:
    // §20.1.9.8 custGeom of a freeform.
    let geom = crate::linefmt::custom_geometry(shape, w, h)
        .or_else(|| eval_preset(&shape.preset, &av, w, h).and_then(Result::ok))
        .unwrap_or_else(|| rect_geometry(w, h));
    // §20.1.7.6 xfrm: flips, then rotation about the box centre.
    let (cx, cy) = (w / 2.0, h / 2.0);
    let rot = f64::from(img.rotation) / 60_000.0 * std::f64::consts::PI / 180.0;
    let (sin, cos) = rot.sin_cos();
    let tf = |x: f64, y: f64| -> (f32, f32) {
        let x = if shape.flip_h { w - x } else { x };
        let y = if shape.flip_v { h - y } else { y };
        let (dx, dy) = (x - cx, y - cy);
        (
            (cx + dx * cos - dy * sin) as f32,
            (cy + dx * sin + dy * cos) as f32,
        )
    };
    if let Some(line) = shape.art.as_ref().and_then(|a| a.signature_line.as_deref()) {
        return Ok(crate::sigline::signature_line_drawing(
            ctx.fonts, img, line, at,
        ));
    }
    if let Some(art) = &shape.art {
        return Ok(art_drawing(ctx, img, shape, art, at, &tf));
    }
    let mut paths = Vec::new();
    for p in &geom.paths {
        let segs: Vec<PathCmd> = p
            .segs
            .iter()
            .map(|s| match *s {
                Seg::Move(x, y) => {
                    let (x, y) = tf(x, y);
                    PathCmd::M(x, y)
                }
                Seg::Line(x, y) => {
                    let (x, y) = tf(x, y);
                    PathCmd::L(x, y)
                }
                Seg::Quad(a, b, x, y) => {
                    let ((a, b), (x, y)) = (tf(a, b), tf(x, y));
                    PathCmd::Q(a, b, x, y)
                }
                Seg::Cubic(a, b, c, d, x, y) => {
                    let ((a, b), (c, d), (x, y)) = (tf(a, b), tf(c, d), tf(x, y));
                    PathCmd::C(a, b, c, d, x, y)
                }
                Seg::Close => PathCmd::Z,
            })
            .collect();
        let fill = if p.fill == FillMode::None {
            None
        } else {
            shape.fill
        };
        let stroke = if p.stroke {
            shape
                .line
                .as_ref()
                .map(|l| (l.width.to_pt().max(0.25), l.color, l.dash.clone()))
        } else {
            None
        };
        if fill.is_some() || stroke.is_some() {
            paths.push(ShapePath {
                segs,
                fill,
                stroke,
                style: None,
            });
        }
    }
    // Round 20: gradient / picture fills, transparency and Shape Effects.
    if let Some(st) = shape.style.as_deref().filter(|s| !s.is_empty()) {
        // Round 22: a linear gradient turns with the shape (§20.1.8.33 rotWithShape, the
        // default); the outline is already turned, the gradient's box is not.
        let turned;
        let st = match &st.gradient {
            Some(g) if img.rotation != 0 && st.rot_with_shape != Some(false) => {
                let mut c = st.clone();
                if let Some(cg) = c.gradient.as_mut() {
                    cg.angle = (g.angle + img.rotation).rem_euclid(21_600_000);
                }
                turned = c;
                &turned
            }
            _ => st,
        };
        paths = crate::shapestyle::styled(ctx.doc, st, paths, w as f32, h as f32);
        // Round 27: arrows, cap, join, compound type, gradient line.
        if let Some(f) = &st.line_format {
            crate::linefmt::apply(f, &mut paths, w as f32, h as f32);
        }
    }
    let mut out = Drawing::default();
    // A transparent text box still needs a page item: it supplies its selectable frame
    // and, for a linked story, the target rectangle of a following `linkedTxbx`.
    // Renderers simply emit no command for an empty path list.
    if !paths.is_empty() || shape.text.is_some() || shape.text_link.is_some() {
        out.items.push(PageItem::Shape {
            x: 0.0,
            y: 0.0,
            w: w as f32,
            h: h as f32,
            paths,
            source: LineSource::TextBox {
                para: 0,
                at,
                sub: 0,
            },
            layer: layer_of(img),
            alpha: 1.0,
            z: 0,
        });
    }
    let Some(blocks) = &shape.text else {
        return Ok(out);
    };
    // Text rectangle of the geometry (§20.1.9.22 rect) minus the insets.
    let [l, t, r, b] = geom.text_rect.map(|v| v as f32);
    let [il, it, ir, ib] = text_insets(shape);
    let (x0, y0) = (l.min(r) + il, t.min(b) + it);
    let inner_w = ((r - l).abs() - il - ir).max(1.0);
    let inner_h = ((b - t).abs() - it - ib).max(0.0);
    // Round 22: text direction, Wrap text in shape and Resize shape to fit text
    // (§21.1.2.1.1 bodyPr vert / wrap, §21.1.2.1.4 spAutoFit).
    let body = shape.style.as_deref();
    let turn = match body.and_then(|b| b.vert.as_deref()) {
        Some("vert") => 90,
        Some("vert270") => -90,
        _ => 0,
    };
    let no_wrap = body.is_some_and(|b| b.no_wrap);
    let line_len = if turn == 0 { inner_w } else { inner_h.max(1.0) };
    // Text that does not wrap in the shape (§21.1.2.1.1 bodyPr wrap="none") still breaks
    // at the column width less the insets, and the box takes the width of its longest
    // line (black-box: "Hi" makes a 150 pt box 25.75 pt wide; a long story breaks at the
    // 432 pt column and the box grows to 432.7 pt).
    let fit_width = no_wrap && turn == 0 && img.rotation == 0;
    let wrap_w = if fit_width {
        let raw = shape.insets.map(bo_model::Emu::to_pt);
        (column - raw[0] - raw[2]).max(1.0)
    } else if no_wrap {
        20_000.0
    } else {
        line_len
    };
    let saved = (ctx.textbox.replace((at, 0)), ctx.other_lists.clone());
    // The first box of a linked story with frames of other widths (§17.17.1, [MS-ODRAWXML]
    // linkedTxbx): its lines break at the width of the frame each goes to.
    let chain = if no_wrap {
        None
    } else {
        chain_frames(ctx.doc, shape)
    };
    let st = match &chain {
        Some(frames) => stack_linked_story(ctx, blocks, frames).map(|(st, _)| st),
        None => stack_blocks(ctx, blocks, wrap_w, false, None),
    };
    ctx.textbox = saved.0;
    ctx.other_lists = saved.1;
    let st = st?;
    // §21.1.2.1.4 spAutoFit: the box takes the height of its text, more or less than the
    // stored one (measured, layout round 18: stale heights in both directions).
    let resize = body.is_some_and(|b| b.auto_fit)
        && turn == 0
        && img.rotation == 0
        && (st.h - inner_h).abs() > 0.5;
    let grow = if resize { st.h - inner_h } else { 0.0 };
    let inner_h = inner_h + grow;
    if turn != 0 {
        // The lines run down (or up) the box; the anchor places the stack across it.
        // The first column stands at the start edge even when the columns overflow the
        // box (black-box: vert keeps "FirstMarker…" at the right of the text rectangle and
        // the overset columns run on to the left, cut at its edge).
        let (bands, thick) = spread_vertical(st.bands, st.h);
        let room = inner_w - thick;
        let along = match (shape.anchor, turn > 0) {
            (TextAnchor::Center, _) => room.max(0.0) / 2.0,
            (TextAnchor::Top, true) | (TextAnchor::Bottom, false) => room,
            _ => 0.0,
        };
        let band = crate::blocks::rotate_content(bands, turn, thick, line_len, along);
        let band = band.translated(x0, y0);
        out.lines.extend(band.lines);
        out.items.extend(band.items);
    } else {
        let dy = match shape.anchor {
            TextAnchor::Top => 0.0,
            TextAnchor::Center => ((inner_h - st.h) / 2.0).max(0.0),
            TextAnchor::Bottom => (inner_h - st.h).max(0.0),
        };
        for (top, band) in &st.bands {
            let band = band.translated(x0, y0 + dy + top);
            out.lines.extend(band.lines);
            out.items.extend(band.items);
        }
    }
    // Highlight and shading of the box's text are painted with the box, over its fill
    // (black-box: a highlighted run in a white-filled text box shows its highlight; on
    // the page's back layer the fill covered it).
    let own_layer = layer_of(img);
    for item in out.items.iter_mut().skip(1) {
        if let PageItem::Rect { layer, .. } = item {
            *layer = own_layer;
        }
    }
    // The outline takes the height of the text, from its top down.
    if resize {
        if let Some(PageItem::Shape { h: sh, paths, .. }) = out.items.first_mut() {
            *sh += grow;
            let k = (h as f32 + grow) / (h as f32).max(1.0);
            for p in paths.iter_mut() {
                for c in &mut p.segs {
                    scale_y(c, k);
                }
            }
        }
    }
    let mut inner_w = inner_w;
    if fit_width && !out.lines.is_empty() {
        // Ink extent of each line (left, width), trailing spaces left out.
        let extent = |l: &Line| {
            let inked = l.fragments.iter().filter(|f| !f.text.trim().is_empty());
            let left = inked.clone().map(|f| f.x).fold(f32::MAX, f32::min);
            let right = inked.map(|f| f.x + f.width).fold(f32::MIN, f32::max);
            (left <= right).then_some((left, right - left))
        };
        // A story broken at the column width keeps the whole width (432.7 pt above),
        // a shorter one takes its longest line, its centred or right-aligned lines placed
        // again in that width (black-box: "Hi" centred over "Hello wide world").
        let paragraphs = blocks
            .iter()
            .filter(|b| matches!(b, bo_model::Block::Paragraph(_)))
            .count();
        let longest = if out.lines.len() > paragraphs {
            wrap_w
        } else {
            let longest = out
                .lines
                .iter()
                .filter_map(|l| extent(l).map(|e| e.1))
                .fold(0.0f32, f32::max);
            for l in &mut out.lines {
                let Some((left, lw)) = extent(l) else {
                    continue;
                };
                let free = wrap_w - lw;
                if free > 0.01 {
                    let off = left - x0;
                    let moved = off * (longest - lw) / free;
                    l.translate(moved - off, 0.0);
                }
            }
            longest
        };
        let new_w = (longest + il + ir).max(1.0);
        if let Some(PageItem::Shape { w: sw, paths, .. }) = out.items.first_mut() {
            let k = new_w / (w as f32).max(1.0);
            *sw = new_w;
            for p in paths.iter_mut() {
                for c in &mut p.segs {
                    scale_x(c, k);
                }
            }
        }
        inner_w = longest;
    }
    // Horizontal text of a rotated shape turns with it about the box centre (black-box: a
    // text box rotated 30° shows its lines at 30°; §20.1.7.6 xfrm rot). Vertical text of a
    // rotated shape keeps its own quarter turn only.
    // A vertical flip turns the text upside down (black-box: flipV shows the lines rotated
    // 180°, flipH leaves them as they are).
    let spin = crate::blocks::rotation_of(img) + if shape.flip_v { 180.0 } else { 0.0 };
    if turn == 0 && spin != 0.0 {
        for l in &mut out.lines {
            l.rotation = Some(LineRotation {
                degrees: spin,
                cx: w as f32 / 2.0,
                cy: h as f32 / 2.0,
            });
        }
    }
    // A fixed-size box cuts overset text at the edge of its text rectangle (inside the
    // insets; black-box: a vertical column that does not fit is cut 7.2 pt inside the
    // border); text that does not wrap in a quarter-turned shape is left as it is.
    if !no_wrap || fit_width {
        let rect = [x0, y0, inner_w, inner_h];
        for l in &mut out.lines {
            // The box rectangle is in unrotated shape coordinates: lines turned with the
            // shape share them, quarter-turned columns take the rectangle back through
            // their own turn.
            l.clip = Some(if turn == 0 { rect } else { own_rect(l, rect) });
        }
    }
    // Vertical text of a rotated shape: its quarter turn, then the shape's turn about the
    // box centre, as one rotation about the point both leave fixed.
    if turn != 0 && spin != 0.0 {
        let centre = (w as f32 / 2.0, h as f32 / 2.0);
        for l in &mut out.lines {
            if let Some(r) = l.rotation {
                l.rotation = Some(compose(r, spin, centre));
            }
        }
    }
    // Round 22: Text Effects › Transform — the text drawn warped (§20.1.9.19 prstTxWarp).
    if let Some(name) = body.and_then(|b| b.warp.as_deref()) {
        let bx = [x0, y0, x0 + inner_w, y0 + inner_h.max(1.0)];
        let paths = crate::shapestyle::warp_text(ctx.fonts, name, &mut out.lines, bx);
        if !paths.is_empty() {
            out.items.push(PageItem::Shape {
                x: 0.0,
                y: 0.0,
                w: w as f32,
                h: h as f32,
                paths,
                source: LineSource::TextBox {
                    para: 0,
                    at,
                    sub: 0,
                },
                layer: layer_of(img),
                alpha: 1.0,
                z: 0,
            });
        }
    }
    // Round 20: a reflection shows the shape's text too (mirrored glyph outlines).
    if let Some(st) = shape.style.as_deref() {
        let paths =
            crate::shapestyle::text_reflection(ctx.fonts, st, &out.lines, w as f32, h as f32);
        if !paths.is_empty() {
            out.items.push(PageItem::Shape {
                x: 0.0,
                y: 0.0,
                w: w as f32,
                h: h as f32,
                paths,
                source: LineSource::TextBox {
                    para: 0,
                    at,
                    sub: 0,
                },
                layer: layer_of(img),
                alpha: 1.0,
                z: 0,
            });
        }
    }
    Ok(out)
}

/// Shape with decorative content (VML watermarks): a text path stretched over the
/// box (ECMA-376 Part 4, §19.1.2.23 textpath `fitshape`) drawn as glyph outlines
/// filled with the shape fill, or a picture fill (§19.1.2.11 imagedata) drawn as a
/// picture; both with the fill opacity (§19.1.2.5 fill `opacity`).
fn art_drawing(
    ctx: &mut Ctx<'_>,
    img: &Image,
    shape: &Shape,
    art: &ShapeArt,
    at: u32,
    tf: &dyn Fn(f64, f64) -> (f32, f32),
) -> Drawing {
    let (w, h) = (img.width.to_pt().max(0.0), img.height.to_pt().max(0.0));
    let mut out = Drawing::default();
    let mut alpha = f32::from(art.opacity.min(1000)) / 1000.0;
    if let Some(media) = &art.picture {
        // A washed-out picture is drawn faintly over the page.
        if art.washout {
            alpha *= WASHOUT_ALPHA;
        }
        out.items.push(PageItem::Image {
            x: 0.0,
            y: 0.0,
            w,
            h,
            media: media.clone(),
            crop: None,
            rotation: crate::blocks::rotation_of(img),
            layer: layer_of(img),
            alpha,
            z: 0,
            body: false,
        });
        return out;
    }
    let (Some(t), Some(fill)) = (&art.text, shape.fill) else {
        return out;
    };
    let mut segs = text_path_outline(ctx, t, f64::from(w), f64::from(h), tf);
    if segs.is_empty() {
        return out;
    }
    // Layout round 11 (docs/ui/REPORT.md "Dàn trang vòng 11", 11 watermarks written by the
    // reference word processor, read in its PDF export): a turned, trimmed text path
    // centred on its anchor has the bounding box of its turned ink centred there — the
    // vertical centre of that box sat at the margins' centre within 0.3 pt in every sample,
    // the horizontal one within 6 pt — not the turned box's centre (up to 12.6 pt off).
    // Layout round 16: the 6 pt are those of the long texts. The offsets recorded in rounds
    // 11 and 12 (box centre right for CONFIDENTIAL and DO NOT COPY both ways and for TOP
    // SECRET horizontally, ink centre right for DRAFT, ASAP and SAMPLE) are what the ink of
    // these texts gives with a long, low box (`LONG_TEXT_PATH`) kept in its place
    // horizontally. URGENT lies halfway: 4 pt off either way.
    let turned = img.rotation.rem_euclid(90 * 60_000) != 0;
    if t.trim && turned {
        let anchor = img.anchor.as_ref();
        let centred = |a: Option<&String>| a.is_some_and(|a| a == "center");
        let (cx, cy) = (
            centred(anchor.and_then(|a| a.h_align.as_ref())) && w < LONG_TEXT_PATH * h,
            centred(anchor.and_then(|a| a.v_align.as_ref())),
        );
        if cx || cy {
            centre_ink(&mut segs, (w / 2.0, h / 2.0), (cx, cy));
        }
    }
    out.items.push(PageItem::Shape {
        x: 0.0,
        y: 0.0,
        w,
        h,
        paths: vec![ShapePath {
            segs,
            fill: Some(fill),
            stroke: None,
            style: None,
        }],
        source: LineSource::TextBox {
            para: 0,
            at,
            sub: 0,
        },
        layer: layer_of(img),
        alpha,
        z: 0,
    });
    out
}

/// Width to height of the box from which a turned text path counts as long: between
/// URGENT (2.33) and DO NOT COPY (3.0) at the sizes the reference gives them.
const LONG_TEXT_PATH: f32 = 2.7;

/// Move the outline `segs` so the bounding box of its on-curve points is centred on
/// `centre` along the axes asked for.
fn centre_ink(segs: &mut [PathCmd], centre: (f32, f32), axes: (bool, bool)) {
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for s in segs.iter() {
        let p = match *s {
            PathCmd::M(x, y)
            | PathCmd::L(x, y)
            | PathCmd::Q(_, _, x, y)
            | PathCmd::C(_, _, _, _, x, y) => (x, y),
            PathCmd::Z => continue,
        };
        b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)];
    }
    if b[2] < b[0] {
        return;
    }
    let dx = if axes.0 {
        centre.0 - b[0].midpoint(b[2])
    } else {
        0.0
    };
    let dy = if axes.1 {
        centre.1 - b[1].midpoint(b[3])
    } else {
        0.0
    };
    for s in segs.iter_mut() {
        match s {
            PathCmd::M(x, y) | PathCmd::L(x, y) => {
                *x += dx;
                *y += dy;
            }
            PathCmd::Q(a, b, x, y) => {
                *a += dx;
                *b += dy;
                *x += dx;
                *y += dy;
            }
            PathCmd::C(a, b, c, d, x, y) => {
                *a += dx;
                *b += dy;
                *c += dx;
                *d += dy;
                *x += dx;
                *y += dy;
            }
            PathCmd::Z => {}
        }
    }
}

/// Opacity of a washed-out picture (VML imagedata gain / blacklevel).
pub(crate) const WASHOUT_ALPHA: f32 = 0.3;

/// Glyph outlines of a text path stretched to fill the `w`×`h` box: the advance of
/// the text spans the width and ascender-to-descender spans the height; `tf` maps
/// box coordinates (flips, rotation).
pub(crate) fn text_path_outline(
    ctx: &mut Ctx<'_>,
    t: &TextPath,
    w: f64,
    h: f64,
    tf: &dyn Fn(f64, f64) -> (f32, f32),
) -> Vec<PathCmd> {
    let family = if t.font.is_empty() {
        "Calibri"
    } else {
        t.font.as_str()
    };
    let Some(face) = ctx
        .fonts
        .resolve(family, t.bold, t.italic)
        .or_else(|| ctx.fonts.resolve("Calibri", t.bold, t.italic))
    else {
        return Vec::new();
    };
    let text = t.text.replace(['\r', '\n'], " ");
    let glyphs = ctx.fonts.shape(face, &text);
    let info = ctx.fonts.info(face);
    let upem = f64::from(info.units_per_em.max(1));
    let advance: f64 = glyphs.iter().map(|g| f64::from(g.x_advance)).sum();
    // Glyph outlines in font units (y up), each moved to its pen position.
    let mut placed: Vec<(f64, f64, Vec<OutlineCmd>)> = Vec::with_capacity(glyphs.len());
    let mut pen = 0.0f64;
    for g in glyphs.iter() {
        let ox = pen + f64::from(g.x_offset);
        placed.push((
            ox,
            f64::from(g.y_offset),
            ctx.fonts.outline(face, g.glyph_id),
        ));
        pen += f64::from(g.x_advance);
    }
    // Measured black-box in the reference word processor's PDF export (docs/ui/REPORT.md
    // "Dàn trang vòng 7", watermarks it wrote itself): with §19.1.2.23 `trim` the ink of
    // the text fills the box both ways; without it the advance spans the width, the em
    // spans the height and the baseline sits 0.9745 × ascent / (ascent + descent) of the
    // box from its top (Calibri 0.731, Times New Roman 0.784, Arial 0.788 of the height).
    let (sx, sy, x0, y0) = if t.trim {
        let mut ink = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for (ox, oy, cmds) in &placed {
            for c in cmds {
                let pts: &[(f32, f32)] = &match *c {
                    OutlineCmd::MoveTo(x, y) | OutlineCmd::LineTo(x, y) => vec![(x, y)],
                    OutlineCmd::QuadTo(a, b, x, y) => vec![(a, b), (x, y)],
                    OutlineCmd::CubicTo(a, b, c, d, x, y) => vec![(a, b), (c, d), (x, y)],
                    OutlineCmd::Close => vec![],
                };
                for &(x, y) in pts {
                    let (x, y) = (ox + f64::from(x), oy + f64::from(y));
                    ink = [ink[0].min(x), ink[1].min(y), ink[2].max(x), ink[3].max(y)];
                }
            }
        }
        if ink[2] <= ink[0] || ink[3] <= ink[1] {
            return Vec::new();
        }
        (w / (ink[2] - ink[0]), h / (ink[3] - ink[1]), ink[0], ink[3])
    } else {
        let (asc, desc) = text_path_metrics(ctx.fonts, face);
        if advance <= 0.0 || asc + desc <= 0.0 {
            return Vec::new();
        }
        let sy = h / upem;
        // The baseline's height above the box top in font units.
        let base = 0.9745 * asc / (asc + desc) * h / sy;
        (w / advance, sy, 0.0, base)
    };
    let mut segs = Vec::new();
    for (ox, oy, cmds) in placed {
        // Font units, y up → box points, y down from the top of the box.
        let p = |x: f32, y: f32| tf((ox + f64::from(x) - x0) * sx, (y0 - oy - f64::from(y)) * sy);
        for c in cmds {
            segs.push(match c {
                OutlineCmd::MoveTo(x, y) => {
                    let (x, y) = p(x, y);
                    PathCmd::M(x, y)
                }
                OutlineCmd::LineTo(x, y) => {
                    let (x, y) = p(x, y);
                    PathCmd::L(x, y)
                }
                OutlineCmd::QuadTo(a, b, x, y) => {
                    let ((a, b), (x, y)) = (p(a, b), p(x, y));
                    PathCmd::Q(a, b, x, y)
                }
                OutlineCmd::CubicTo(a, b, c, d, x, y) => {
                    let ((a, b), (c, d), (x, y)) = (p(a, b), p(c, d), p(x, y));
                    PathCmd::C(a, b, c, d, x, y)
                }
                OutlineCmd::Close => PathCmd::Z,
            });
        }
    }
    segs
}

/// Ascent and descent (font units, both positive) a text path is fitted with: the
/// typographic ones when they span exactly one em (Calibri and its stand-in Carlito,
/// whose `hhea` metrics differ from Calibri's), else the `hhea` ones.
fn text_path_metrics(fonts: &bo_text::FontManager, face: bo_text::FaceId) -> (f64, f64) {
    let info = fonts.info(face);
    let hhea = (f64::from(info.ascender), -f64::from(info.descender));
    let typo = fonts.face(face).and_then(|f| {
        Some((
            f64::from(f.typographic_ascender()?),
            -f64::from(f.typographic_descender()?),
        ))
    });
    match typo {
        Some((a, d)) if (a + d - f64::from(info.units_per_em)).abs() < 1.0 => (a, d),
        _ => hhea,
    }
}

/// Stretch a path command vertically by `k` from the box top (Resize shape to fit text).
fn scale_x(c: &mut PathCmd, k: f32) {
    match c {
        PathCmd::M(x, _) | PathCmd::L(x, _) => *x *= k,
        PathCmd::Q(a, _, x, _) => {
            *a *= k;
            *x *= k;
        }
        PathCmd::C(a, _, c2, _, x, _) => {
            *a *= k;
            *c2 *= k;
            *x *= k;
        }
        PathCmd::Z => {}
    }
}

fn scale_y(c: &mut PathCmd, k: f32) {
    match c {
        PathCmd::M(_, y) | PathCmd::L(_, y) => *y *= k,
        PathCmd::Q(_, b, _, y) => {
            *b *= k;
            *y *= k;
        }
        PathCmd::C(_, b, _, d, _, y) => {
            *b *= k;
            *d *= k;
            *y *= k;
        }
        PathCmd::Z => {}
    }
}

#[cfg(test)]
mod compose_tests {
    use super::{compose, LineRotation};

    #[test]
    fn composed_turn_matches_the_two_turns_in_turn() {
        let first = LineRotation {
            degrees: 90.0,
            cx: 12.0,
            cy: 12.0,
        };
        let second = LineRotation {
            degrees: 30.0,
            cx: 20.0,
            cy: 75.0,
        };
        let both = compose(first, 30.0, (20.0, 75.0));
        for (x, y) in [(0.0, 0.0), (40.0, 5.0), (-3.0, 100.0)] {
            let (ax, ay) = first.apply(x, y);
            let (ex, ey) = second.apply(ax, ay);
            let (gx, gy) = both.apply(x, y);
            assert!((ex - gx).abs() < 1e-3 && (ey - gy).abs() < 1e-3, "{x},{y}");
        }
    }
}
