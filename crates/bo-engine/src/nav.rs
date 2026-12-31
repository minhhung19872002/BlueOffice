//! Caret geometry, hit testing and caret movement over a laid-out document.
//!
//! Positions are `bo_edit::Pos` (body paragraph id + index-text offset); layout
//! lines carry the same ids (`LineSource::Body`) and caret stops.

use bo_edit::{Pos, Selection};
use bo_layout::{LayoutDocument, Line, LineSource};
use serde::Serialize;

/// Caret box on a page (points).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CaretRect {
    /// 0-based page index.
    pub page: usize,
    /// Left of the caret in points from the page's left edge.
    pub x: f32,
    /// Top of the caret in points from the page's top edge.
    pub y: f32,
    /// Caret height in points.
    pub h: f32,
}

/// Selection highlight rectangle on a page (points).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SelRect {
    /// 0-based page index.
    pub page: usize,
    /// Left edge in points from the page's left edge.
    pub x: f32,
    /// Top edge in points from the page's top edge.
    pub y: f32,
    /// Width in points.
    pub w: f32,
    /// Height in points.
    pub h: f32,
}

/// Width shown for a selected paragraph mark.
const MARK_W: f32 = 4.0;

/// Text story positions refer to: the body, or one footnote/endnote whose
/// paragraphs are numbered in document order inside the note (§17.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Story {
    /// The main document body.
    #[default]
    Body,
    /// One footnote or endnote.
    Note {
        /// `true` = endnote, `false` = footnote.
        endnote: bool,
        /// Note id (`w:id`).
        id: i32,
    },
    /// The text box at index offset `at` of body paragraph `para` (§17.17.1).
    TextBox {
        /// Body paragraph id of the anchor.
        para: u32,
        /// Index-text offset of the anchor in that paragraph.
        at: u32,
    },
}

thread_local! {
    /// Story the navigation functions work on (set with [`with_story`]).
    static STORY: std::cell::Cell<Story> = const { std::cell::Cell::new(Story::Body) };
}

/// Run `f` with the navigation functions working on the lines of `story`.
pub fn with_story<R>(story: Story, f: impl FnOnce() -> R) -> R {
    let saved = STORY.with(|s| s.replace(story));
    let r = f();
    STORY.with(|s| s.set(saved));
    r
}

pub(crate) fn body_id(l: &Line) -> Option<usize> {
    match (l.source, STORY.with(std::cell::Cell::get)) {
        (LineSource::Body(id), Story::Body) => Some(id as usize),
        (LineSource::Note { endnote, id, para }, Story::Note { endnote: e, id: i })
            if endnote == e && id == i =>
        {
            Some(para as usize)
        }
        (LineSource::TextBox { para, at, sub }, Story::TextBox { para: p, at: a })
            if para == p && at == a =>
        {
            Some(sub as usize)
        }
        _ => None,
    }
}

/// Note shown by a line, if any.
pub fn note_of(l: &Line) -> Option<(bool, i32)> {
    match l.source {
        LineSource::Note { endnote, id, .. } => Some((endnote, id)),
        _ => None,
    }
}

/// All lines of the current story in placement order with their page.
pub fn body_lines(layout: &LayoutDocument) -> Vec<(usize, &Line)> {
    layout
        .pages
        .iter()
        .enumerate()
        .flat_map(|(pi, p)| {
            p.lines
                .iter()
                .filter(|l| body_id(l).is_some())
                .map(move |l| (pi, l))
        })
        .collect()
}

/// x of the caret stop at `offset` in a line (nearest stop at or before it).
pub fn caret_x(line: &Line, offset: usize) -> f32 {
    let off = offset as u32;
    let mut x = line.carets.first().map_or(0.0, |c| c.1);
    for (o, cx) in line.carets.iter() {
        if o <= off {
            x = cx;
        } else {
            break;
        }
    }
    x
}

fn right_x(line: &Line) -> f32 {
    line.carets.last().map_or(0.0, |c| c.1)
}

/// The line showing `pos` (a position at a soft line end belongs to the next line).
pub(crate) fn line_of<'l>(
    lines: &[(usize, &'l Line)],
    pos: Pos,
) -> Option<(usize, usize, &'l Line)> {
    let mut best: Option<(usize, usize, &Line)> = None;
    for (i, &(pi, l)) in lines.iter().enumerate() {
        if body_id(l) != Some(pos.para) {
            continue;
        }
        let (s, e) = (l.start as usize, l.end as usize);
        if pos.offset >= s && pos.offset < e {
            return Some((i, pi, l));
        }
        if pos.offset >= s || best.is_none() {
            best = Some((i, pi, l));
        }
    }
    best
}

/// Caret rectangle for a position.
pub fn caret_rect(layout: &LayoutDocument, pos: Pos) -> Option<CaretRect> {
    let lines = body_lines(layout);
    let (_, page, l) = line_of(&lines, pos)?;
    let x = caret_x(l, pos.offset);
    // Vertical text (§17.4.72 textDirection): a short bar where the caret turns to.
    if let Some(r) = l.rotation {
        let (cx, cy) = r.apply(x, l.top + l.height / 2.0);
        return Some(CaretRect {
            page,
            x: cx,
            y: cy - 2.0,
            h: 4.0,
        });
    }
    Some(CaretRect {
        page,
        x,
        y: l.top,
        h: l.height,
    })
}

/// Where an inline object at `pos` stands: its page, the caret x at its start and the baseline of its
/// line (equations are placed on the baseline, CORE-MATH-010). `None` for rotated (vertical) lines.
pub fn object_origin(layout: &LayoutDocument, pos: Pos) -> Option<(usize, f32, f32)> {
    let lines = body_lines(layout);
    let (_, page, l) = line_of(&lines, pos)?;
    if l.rotation.is_some() {
        return None;
    }
    Some((page, caret_x(l, pos.offset), l.baseline))
}

/// Width of the inline object at `pos` as laid out.
pub fn object_width(layout: &LayoutDocument, pos: Pos) -> Option<f32> {
    let lines = body_lines(layout);
    let (_, _, l) = line_of(&lines, pos)?;
    let end = caret_x(l, pos.offset + '\u{FFFC}'.len_utf8());
    Some(end - caret_x(l, pos.offset)).filter(|w| *w > 0.0)
}

/// Top and height of the line holding `pos` (`None` for rotated lines).
pub fn line_band(layout: &LayoutDocument, pos: Pos) -> Option<(f32, f32)> {
    let lines = body_lines(layout);
    let (_, _, l) = line_of(&lines, pos)?;
    l.rotation.is_none().then_some((l.top, l.height))
}

/// Vertical extent of the paragraph holding `pos` on the page of its caret:
/// `x` is the left edge of its lines, `y`/`h` span from the top of its first
/// line to the bottom of its last line on that page (presence bars).
pub fn paragraph_band(layout: &LayoutDocument, pos: Pos) -> Option<CaretRect> {
    let lines = body_lines(layout);
    let (_, page, _) = line_of(&lines, pos)?;
    let (mut x, mut top, mut bottom) = (f32::MAX, f32::MAX, f32::MIN);
    for &(pi, l) in &lines {
        if pi != page || body_id(l) != Some(pos.para) || l.rotation.is_some() {
            continue;
        }
        x = x.min(l.carets.first().map_or(0.0, |c| c.1));
        top = top.min(l.top);
        bottom = bottom.max(l.top + l.height);
    }
    (top <= bottom).then_some(CaretRect {
        page,
        x,
        y: top,
        h: bottom - top,
    })
}

/// Axis-aligned box of a rectangle of a rotated line.
fn rotated_rect(
    r: &bo_layout::LineRotation,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> (f32, f32, f32, f32) {
    let (ax, ay) = r.apply(x, y);
    let (bx, by) = r.apply(x + w, y + h);
    (ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs())
}

/// Most space after a paragraph that its last line's highlight covers (points).
pub(crate) const MAX_SPACE_AFTER: f32 = 36.0;

/// Highlight rectangles of a selection.
pub fn selection_rects(layout: &LayoutDocument, sel: Selection) -> Vec<SelRect> {
    if sel.is_collapsed() {
        return Vec::new();
    }
    let (a, b) = sel.ordered();
    let mut out = Vec::new();
    let lines = body_lines(layout);
    for (i, &(page, l)) in lines.iter().enumerate() {
        let Some(id) = body_id(l) else { continue };
        if id < a.para || id > b.para {
            continue;
        }
        let (ls, le) = (l.start as usize, l.end as usize);
        let s = if id == a.para { a.offset.max(ls) } else { ls };
        let e = if id == b.para { b.offset.min(le) } else { le };
        let continues = id < b.para && le >= s;
        if e < s || (e == s && !continues) {
            continue;
        }
        let x0 = caret_x(l, s);
        let mut x1 = caret_x(l, e);
        // Selection running past this paragraph's last line includes the paragraph mark.
        if continues && e == le {
            x1 = x1.max(right_x(l)) + MARK_W;
        }
        // The last line of a paragraph is highlighted down through the paragraph's space
        // after (to the next paragraph's first line below it on the page), as the desktop
        // word processor does (measured: a 24 px line + 17 px space after at 125 %).
        let mut h = l.height;
        if let Some(&(np, next)) = lines.get(i + 1) {
            let below = next.top - (l.top + l.height);
            if np == page
                && body_id(next) != Some(id)
                && l.rotation.is_none()
                && below > 0.0
                && below <= MAX_SPACE_AFTER
            {
                h += below;
            }
        }
        let (x, y, w, h) = (x0, l.top, (x1 - x0).max(0.5), h);
        let (x, y, w, h) = match &l.rotation {
            Some(r) => rotated_rect(r, x, y, w, h),
            None => (x, y, w, h),
        };
        out.push(SelRect { page, x, y, w, h });
    }
    out
}

/// The highlight on the screen: as [`selection_rects`], but a table cell is filled to its edges
/// once all of it and something beside it is selected, as on the reference.
pub fn shown_rects(layout: &LayoutDocument, s: &bo_edit::Session, sel: Selection) -> Vec<SelRect> {
    let parts = s.selected_parts(sel);
    let mut out: Vec<SelRect> = parts
        .ranges
        .iter()
        .flat_map(|r| part_rects(layout, *r, parts.cells))
        .collect();
    mark_whole_rows(layout, &mut out);
    out
}

/// Width of the end mark of a row in the highlight (points), measured: 10 px at 125 %.
const ROW_MARK_W: f32 = 6.0;

/// A row that is selected from its first cell to its last shows its end mark too: the fill of
/// the last cell goes on past the edge of the table.
fn mark_whole_rows(layout: &LayoutDocument, fills: &mut [SelRect]) {
    let mut pages: std::collections::BTreeMap<usize, Vec<SelRect>> =
        fills.iter().map(|f| (f.page, Vec::new())).collect();
    for (page, l) in body_lines(layout) {
        if let (Some([x, y, w, h]), None, Some(cells)) = (l.cell, &l.rotation, pages.get_mut(&page))
        {
            let c = SelRect { page, x, y, w, h };
            if !cells.contains(&c) {
                cells.push(c);
            }
        }
    }
    // `b` starts where `a` ends, in one of its rows.
    let beside = |a: &SelRect, b: &SelRect| {
        (a.x + a.w - b.x).abs() < 1.0 && a.y < b.y + b.h - 0.5 && b.y < a.y + a.h - 0.5
    };
    let filled = fills.to_vec();
    for f in fills {
        let cells = pages.get(&f.page).map_or(&[][..], Vec::as_slice);
        if !cells.contains(f) || cells.iter().any(|c| beside(f, c)) {
            continue;
        }
        // To the left up to the first cell, all of them filled.
        let mut row = vec![*f];
        let mut i = 0;
        while let Some(c) = row.get(i).copied() {
            i += 1;
            for left in cells.iter().filter(|l| beside(l, &c)) {
                if !row.contains(left) {
                    row.push(*left);
                }
            }
        }
        if row.iter().all(|c| filled.contains(c)) {
            f.w += ROW_MARK_W;
        }
    }
}

/// [`shown_rects`] of one stretch; `cells`: it is made of whole cells, perhaps one only.
fn part_rects(layout: &LayoutDocument, sel: Selection, cells: bool) -> Vec<SelRect> {
    let text = selection_rects(layout, sel);
    let mut cells = whole_cells(layout, sel, cells);
    if cells.is_empty() {
        return text;
    }
    let mut out = Vec::with_capacity(text.len());
    for r in text {
        let inside = |c: &SelRect| {
            (c.x - 0.5..=c.x + c.w + 0.5).contains(&r.x) && (c.y - 0.5..c.y + c.h).contains(&r.y)
        };
        match cells
            .get_mut(&r.page)
            .and_then(|on| on.iter_mut().find(|(c, _)| inside(c)))
        {
            Some((c, shown)) => {
                if !std::mem::replace(shown, true) {
                    out.push(*c);
                }
            }
            None => out.push(r),
        }
    }
    // A last cell without text has no piece of its own.
    let rest = cells.into_values().flatten();
    out.extend(rest.filter(|(_, shown)| !shown).map(|(c, _)| c));
    out
}

/// The cells that lie in `sel` with something beside them (`always`: or alone), by page; the cells of a table inside
/// one of them are part of it.
fn whole_cells(
    layout: &LayoutDocument,
    sel: Selection,
    always: bool,
) -> std::collections::BTreeMap<usize, Vec<(SelRect, bool)>> {
    let (a, b) = sel.ordered();
    let mut found: std::collections::BTreeMap<(usize, [u32; 4]), (Pos, Pos)> =
        std::collections::BTreeMap::new();
    if always || a.para != b.para {
        for (page, l) in body_lines(layout) {
            let (Some(id), Some(cell), None) = (body_id(l), l.cell, &l.rotation) else {
                continue;
            };
            let (from, to) = (Pos::new(id, l.start as usize), Pos::new(id, l.end as usize));
            let e = found
                .entry((page, cell.map(f32::to_bits)))
                .or_insert((from, to));
            *e = (e.0.min(from), e.1.max(to));
        }
    }
    let mut out: std::collections::BTreeMap<usize, Vec<(SelRect, bool)>> =
        std::collections::BTreeMap::new();
    for ((page, cell), (from, to)) in found {
        if a <= from && to <= b && (always || a < from || to < b) {
            let [x, y, w, h] = cell.map(f32::from_bits);
            out.entry(page)
                .or_default()
                .push((SelRect { page, x, y, w, h }, false));
        }
    }
    for on in out.values_mut() {
        let all = on.clone();
        on.retain(|(c, _)| {
            !all.iter().any(|(o, _)| {
                o.w * o.h > c.w * c.h
                    && o.x <= c.x
                    && o.y <= c.y
                    && c.x + c.w <= o.x + o.w
                    && c.y + c.h <= o.y + o.h
            })
        });
    }
    out
}

/// Rectangles of a range, one per line, the line's own height only (no paragraph spacing
/// below the last line): comment anchors are tinted this high on the reference (24 px for
/// an 11 pt line at 125 %, where the selection also takes the space after).
pub fn text_rects(layout: &LayoutDocument, sel: Selection) -> Vec<SelRect> {
    let lines = body_lines(layout);
    let mut out = Vec::new();
    for mut r in selection_rects(layout, sel) {
        let line = lines
            .iter()
            .find(|(p, l)| *p == r.page && (l.top - r.y).abs() < 0.01 && l.rotation.is_none());
        if let Some((_, l)) = line {
            r.h = r.h.min(l.height);
        }
        out.push(r);
    }
    out
}

/// Nearest caret stop to `x` in a line.
pub(crate) fn offset_at(l: &Line, x: f32) -> usize {
    let mut best = (l.start, f32::INFINITY);
    for (o, cx) in l.carets.iter() {
        let d = (cx - x).abs();
        if d < best.1 {
            best = (o, d);
        }
    }
    best.0 as usize
}

/// The point is on the mark of the check box control around the caret ([MS-DOCX]
/// w14:checkbox): inside the rectangle of its content.
pub fn click_on_checkbox(
    layout: &LayoutDocument,
    s: &bo_edit::Session,
    page: usize,
    x: f32,
    y: f32,
) -> bool {
    let Some((cc, para, from, to)) = s.inline_control_range() else {
        return false;
    };
    if !matches!(cc.kind, bo_model::ControlKind::Checkbox { .. }) || from >= to {
        return false;
    }
    let sel = Selection {
        anchor: Pos::new(para, from),
        focus: Pos::new(para, to),
    };
    selection_rects(layout, sel)
        .iter()
        .any(|r| r.page == page && x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h)
}

/// The picture under a point of a page (CORE-PIC-001: a click on a picture selects it, as in
/// word processors): the topmost picture box there that is not behind the text, found among
/// the main-text paragraphs of the page. Only the body story has pictures to select.
pub fn picture_at(
    layout: &LayoutDocument,
    s: &bo_edit::Session,
    page: usize,
    x: f32,
    y: f32,
) -> Option<Selection> {
    if STORY.with(std::cell::Cell::get) != Story::Body {
        return None;
    }
    let p = layout.pages.get(page)?;
    let media = p.items.iter().rev().find_map(|it| match it {
        bo_layout::PageItem::Image {
            x: ix,
            y: iy,
            w,
            h,
            media,
            layer,
            ..
        } if *layer != bo_layout::Layer::Back
            && x >= *ix
            && x <= ix + w
            && y >= *iy
            && y <= iy + h =>
        {
            Some(media.as_str())
        }
        _ => None,
    })?;
    let mut paras: Vec<usize> = p.lines.iter().filter_map(body_id).collect();
    paras.sort_unstable();
    paras.dedup();
    s.picture_selection(&paras, media)
}

/// Points around a shape's frame that count as its border for a click (round 22).
pub(crate) const SHAPE_BORDER_PT: f32 = 3.0;

/// `true` when (`x`, `y`) lies on the border band of the frame (`sx`, `sy`, `w`, `h`):
/// within 2 pt outside it or [`SHAPE_BORDER_PT`] inside it.
pub(crate) fn on_frame_border(sx: f32, sy: f32, w: f32, h: f32, x: f32, y: f32) -> bool {
    let out = 2.0;
    let inside_outer = x >= sx - out && x <= sx + w + out && y >= sy - out && y <= sy + h + out;
    let b = SHAPE_BORDER_PT.min(w / 3.0).min(h / 3.0);
    let inside_inner = x > sx + b && x < sx + w - b && y > sy + b && y < sy + h - b;
    inside_outer && !inside_inner
}

/// Turn of a drawing object in degrees clockwise, 0 to 360 (§20.1.7.6 xfrm rot).
pub(crate) fn turn_degrees(img: &bo_model::Image) -> f32 {
    ((f64::from(img.rotation) / 60_000.0).rem_euclid(360.0)) as f32
}

/// Page point (`x`, `y`) turned back about the centre of `frame` (`[x, y, w, h]`), which is
/// turned by `degrees`: it can then be compared with the frame before the turn.
pub(crate) fn turned_back(frame: [f32; 4], degrees: f32, x: f32, y: f32) -> (f32, f32) {
    if degrees == 0.0 {
        return (x, y);
    }
    let (cx, cy) = (frame[0] + frame[2] / 2.0, frame[1] + frame[3] / 2.0);
    let (sin, cos) = (-degrees).to_radians().sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}

/// A drawing shape selected by a click (round 22, like the reference word processor): a
/// click on the border of any shape, or anywhere inside a shape without a text box,
/// selects the whole object instead of placing the caret.
pub fn shape_at(
    layout: &LayoutDocument,
    s: &bo_edit::Session,
    page: usize,
    x: f32,
    y: f32,
) -> Option<Selection> {
    if STORY.with(std::cell::Cell::get) != Story::Body {
        return None;
    }
    let p = layout.pages.get(page)?;
    p.items.iter().rev().find_map(|it| {
        let bo_layout::PageItem::Shape {
            x: sx,
            y: sy,
            w,
            h,
            source: LineSource::TextBox { para, at, .. },
            layer,
            ..
        } = it
        else {
            return None;
        };
        if *para == LineSource::NO_PARA || *layer == bo_layout::Layer::Back {
            return None;
        }
        let img = s.drawing(*para as usize, *at as usize)?;
        // A turned shape: the box is the one before the turn.
        let (x, y) = turned_back([*sx, *sy, *w, *h], turn_degrees(img), x, y);
        let inside = x >= *sx && x <= sx + w && y >= *sy && y <= sy + h;
        let border = on_frame_border(*sx, *sy, *w, *h, x, y);
        if !inside && !border {
            return None;
        }
        let text_box = img.shape.as_ref().is_some_and(|sh| sh.text.is_some());
        (border || !text_box)
            .then(|| s.drawing_selection(*para as usize, *at as usize))
            .flatten()
    })
}

/// Position under a point of a page (nearest line, then nearest caret stop).
pub fn hit_test(layout: &LayoutDocument, page: usize, x: f32, y: f32) -> Option<Pos> {
    let p = layout.pages.get(page)?;
    let mut best: Option<(&Line, f32, f32)> = None;
    // Inside a table only the text of the cell under the point counts (the inner cell of a
    // table in a cell).
    let under = |l: &Line| {
        l.cell
            .filter(|c| x >= c[0] && x < c[0] + c[2] && y >= c[1] && y < c[1] + c[3])
            .map(|c| c[2] * c[3])
    };
    let lines = || p.lines.iter().filter(|l| body_id(l).is_some());
    let inner = lines().filter_map(under).min_by(f32::total_cmp);
    for l in lines().filter(|l| inner.is_none_or(|a| under(l).is_some_and(|b| b <= a + 0.01))) {
        // Vertical text (§17.4.72): measure in the line's own, unrotated frame.
        let (x, y) = l.rotation.map_or((x, y), |r| r.invert(x, y));
        let dy = if y < l.top {
            l.top - y
        } else if y > l.top + l.height {
            y - l.top - l.height
        } else {
            0.0
        };
        let (lx0, lx1) = (l.carets.first().map_or(0.0, |c| c.1), right_x(l));
        let dx = if x < lx0 {
            lx0 - x
        } else if x > lx1 {
            x - lx1
        } else {
            0.0
        };
        // Vertical distance dominates; horizontal breaks ties (table cells side by side).
        let score = dy * 1000.0 + dx;
        if best.is_none_or(|b| score < b.1) {
            best = Some((l, score, x));
        }
    }
    let (l, _, lx) = best.or_else(|| {
        // Page without body text: snap to the nearest body line of other pages.
        let lines = body_lines(layout);
        let after = lines.iter().find(|(pi, _)| *pi >= page).or(lines.last())?;
        Some((after.1, 0.0, x))
    })?;
    Some(Pos::new(body_id(l)?, offset_at(l, lx)))
}

/// Caret movement kinds handled with layout information.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Motion {
    /// One character left.
    Left,
    /// One character right.
    Right,
    /// To the start of the previous word.
    WordLeft,
    /// To the start of the next word.
    WordRight,
    /// One line up.
    Up,
    /// One line down.
    Down,
    /// To the start of the line (Home).
    LineStart,
    /// To the end of the line (End).
    LineEnd,
    /// One page up.
    PageUp,
    /// One page down.
    PageDown,
    /// To the start of the document (Ctrl+Home).
    DocStart,
    /// To the end of the document (Ctrl+End).
    DocEnd,
    /// To the start of this paragraph, or of the previous one when already there (Ctrl+Up).
    ParaUp,
    /// To the start of the next paragraph (Ctrl+Down).
    ParaDown,
    /// To the first cell of the table row (Alt+Home).
    RowStart,
    /// To the last cell of the table row (Alt+End).
    RowEnd,
    /// To the first cell of the table column (Alt+PageUp).
    ColumnStart,
    /// To the last cell of the table column (Alt+PageDown).
    ColumnEnd,
}

impl Motion {
    /// The end of a table row or column it goes to.
    pub(crate) fn table_end(self) -> Option<bo_edit::TableEnd> {
        use bo_edit::TableEnd;
        match self {
            Motion::RowStart => Some(TableEnd::RowStart),
            Motion::RowEnd => Some(TableEnd::RowEnd),
            Motion::ColumnStart => Some(TableEnd::ColumnStart),
            Motion::ColumnEnd => Some(TableEnd::ColumnEnd),
            _ => None,
        }
    }
}

/// Selection of a mouse drag from what the click selected (`origin`, in `unit`s: 1 character,
/// 2 word, 3 paragraph) to `p`. Like word processors, a character drag that leaves the word it
/// started in selects whole words (the first word from its start, the word under the pointer
/// with its spaces); a drag after a double / triple click extends by words / paragraphs.
pub fn drag_selection(s: &bo_edit::Session, origin: Selection, unit: u8, p: Pos) -> Selection {
    let (o0, o1) = origin.ordered();
    let forward = p >= o0;
    let ord = |sel: Selection| sel.ordered();
    match unit {
        3 => {
            let at = s.paragraph_at(p);
            if forward {
                Selection {
                    anchor: o0,
                    focus: ord(at).1.max(o1),
                }
            } else {
                Selection {
                    anchor: o1,
                    focus: ord(at).0,
                }
            }
        }
        2 => {
            if forward {
                Selection {
                    anchor: o0,
                    focus: ord(s.word_select_at(p)).1.max(o1),
                }
            } else {
                Selection {
                    anchor: o1,
                    focus: ord(s.word_at(p)).0.min(o0),
                }
            }
        }
        _ => {
            let first = s.word_at(o0);
            let (w0, w1) = first.ordered();
            let inside = p >= w0 && p <= w1;
            if inside || w0 == w1 {
                return Selection {
                    anchor: o0,
                    focus: p,
                };
            }
            if forward {
                Selection {
                    anchor: w0,
                    focus: ord(s.word_select_at(p)).1,
                }
            } else {
                Selection {
                    anchor: ord(s.word_select_at(o0)).1,
                    focus: ord(s.word_at(p)).0,
                }
            }
        }
    }
}

/// Vertical/line motions; `goal_x` keeps the column across consecutive up/down moves.
pub fn vertical(
    layout: &LayoutDocument,
    from: Pos,
    motion: Motion,
    goal_x: Option<f32>,
) -> Option<(Pos, f32)> {
    let lines = body_lines(layout);
    let (i, page, l) = line_of(&lines, from)?;
    let x = goal_x.unwrap_or_else(|| caret_x(l, from.offset));
    let pick = |j: usize| -> Option<(Pos, f32)> {
        let (_, t) = lines.get(j)?;
        Some((Pos::new(body_id(t)?, offset_at(t, x)), x))
    };
    match motion {
        Motion::Up => pick(line_beside(&lines, i, x, false)?),
        Motion::Down => pick(line_beside(&lines, i, x, true)?),
        Motion::LineStart => Some((
            Pos::new(from.para, l.start as usize),
            l.carets.first().map_or(0.0, |c| c.1),
        )),
        Motion::LineEnd => {
            // Stop before a trailing space that wrapped the line.
            let end = l.end as usize;
            Some((Pos::new(from.para, end), right_x(l)))
        }
        Motion::PageUp | Motion::PageDown => {
            let target = if motion == Motion::PageDown {
                page + 1
            } else {
                page.checked_sub(1)?
            };
            if target >= layout.pages.len() {
                return lines
                    .last()
                    .and_then(|(_, t)| Some((Pos::new(body_id(t)?, t.end as usize), x)));
            }
            hit_test(layout, target, x, l.top + l.height / 2.0).map(|p| (p, x))
        }
        _ => None,
    }
}

/// The line under (`down`) or above line `i`. In a table that is one of the same cell, else the
/// near one of the cell of the next row at `x`, not the cell beside it.
fn line_beside(lines: &[(usize, &Line)], i: usize, x: f32, down: bool) -> Option<usize> {
    const E: f32 = 0.5;
    let (page, l) = *lines.get(i)?;
    let mut order: Box<dyn Iterator<Item = usize>> = if down {
        Box::new(i + 1..lines.len())
    } else {
        Box::new((0..i).rev())
    };
    let inside = |j: usize| {
        let ((p, _), Some(c), Some(o)) = (lines[j], l.cell, lines[j].1.cell) else {
            return false;
        };
        p == page
            && o[0] >= c[0] - E
            && o[1] >= c[1] - E
            && o[0] + o[2] <= c[0] + c[2] + E
            && o[1] + o[3] <= c[1] + c[3] + E
    };
    let beyond = |j: usize| {
        let (p, t) = lines[j];
        let Some(c) = l.cell else { return true };
        if p != page {
            return true;
        }
        let (top, bottom) = t
            .cell
            .map_or((t.top, t.top + t.height), |o| (o[1], o[1] + o[3]));
        if down {
            top >= c[1] + c[3] - E
        } else {
            bottom <= c[1] + E
        }
    };
    let next = order.find(|&j| inside(j) || beyond(j))?;
    let (p, t) = lines[next];
    let Some(row) = t.cell.filter(|_| !inside(next) || t.cell != l.cell) else {
        return Some(next);
    };
    // The cell of that row at `x`, or the nearest to it.
    let y = if down {
        row[1] + E
    } else {
        row[1] + row[3] - E
    };
    let off = |c: &[f32; 4]| (c[0] - x).max(x - c[0] - c[2]).max(0.0);
    let in_row = |c: &[f32; 4]| c[1] <= y && y <= c[1] + c[3];
    let cell = lines
        .iter()
        .filter(|(q, _)| *q == p)
        .filter_map(|(_, t)| t.cell)
        .filter(in_row)
        .min_by(|a, b| off(a).total_cmp(&off(b)))?;
    let of_cell = |j: &usize| lines[*j].0 == p && lines[*j].1.cell == Some(cell);
    if down {
        (0..lines.len()).find(of_cell)
    } else {
        (0..lines.len()).rev().find(of_cell)
    }
}

/// PageUp / PageDown by one screen: the line at height `at.1` of page `at.0`, in the column
/// kept from `goal_x`. The caret always moves on: by a line when the point is on the line it
/// is on (a row taller than the window), to the end or the start of the text when there is none.
pub fn screen_move(
    layout: &LayoutDocument,
    from: Pos,
    at: (usize, f32),
    down: bool,
    goal_x: Option<f32>,
) -> Option<(Pos, f32)> {
    let lines = body_lines(layout);
    let (i, _, l) = line_of(&lines, from)?;
    let x = goal_x.unwrap_or_else(|| caret_x(l, from.offset));
    let page = at.0.min(layout.pages.len().saturating_sub(1));
    if let Some(p) = hit_test(layout, page, x, at.1) {
        let (j, ..) = line_of(&lines, p)?;
        if (down && j > i) || (!down && j < i) {
            return Some((p, x));
        }
    }
    let next = if down { Some(i + 1) } else { i.checked_sub(1) };
    let to = match next.and_then(|n| lines.get(n)) {
        Some((_, t)) => Pos::new(body_id(t)?, offset_at(t, x)),
        None if down => {
            let (_, t) = lines.last()?;
            Pos::new(body_id(t)?, t.end as usize)
        }
        None => {
            let (_, t) = lines.first()?;
            Pos::new(body_id(t)?, t.start as usize)
        }
    };
    Some((to, x))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_layout::{Fragment, Page};

    fn line(id: u32, top: f32, start: u32, end: u32, x0: f32) -> Line {
        Line {
            top,
            height: 10.0,
            baseline: top + 8.0,
            fragments: Vec::<Fragment>::new(),
            source: LineSource::Body(id),
            start,
            end,
            carets: (start..=end)
                .map(|o| (o, x0 + (o - start) as f32 * 5.0))
                .collect::<Vec<_>>()
                .into(),
            rotation: None,
            clip: None,
            cell: None,
        }
    }

    fn layout() -> LayoutDocument {
        LayoutDocument {
            pages: vec![
                Page {
                    width: 100.0,
                    height: 100.0,
                    lines: vec![line(0, 10.0, 0, 4, 10.0), line(0, 20.0, 4, 8, 10.0)],
                    items: vec![],
                    number: 1,
                    section: 0,
                    decor: bo_layout::PageDecor::default(),
                },
                Page {
                    width: 100.0,
                    height: 100.0,
                    lines: vec![line(1, 10.0, 0, 3, 10.0)],
                    items: vec![],
                    number: 2,
                    section: 0,
                    decor: bo_layout::PageDecor::default(),
                },
            ],
        }
    }

    #[test]
    fn caret_and_hits() {
        let l = layout();
        let c = caret_rect(&l, Pos::new(0, 4)).unwrap();
        assert_eq!((c.page, c.x, c.y), (0, 10.0, 20.0)); // soft line end → next line
        let c = caret_rect(&l, Pos::new(0, 8)).unwrap();
        assert_eq!((c.x, c.y), (30.0, 20.0));
        assert_eq!(hit_test(&l, 0, 21.0, 12.0), Some(Pos::new(0, 2)));
        assert_eq!(hit_test(&l, 0, 99.0, 95.0), Some(Pos::new(0, 8)));
        assert_eq!(hit_test(&l, 1, 0.0, 0.0), Some(Pos::new(1, 0)));
        assert!(hit_test(&l, 9, 0.0, 0.0).is_none());
    }

    #[test]
    fn rects_and_motion() {
        let l = layout();
        let sel = Selection {
            anchor: Pos::new(0, 2),
            focus: Pos::new(1, 1),
        };
        let r = selection_rects(&l, sel);
        assert_eq!(r.len(), 3);
        assert_eq!(r[2].page, 1);
        let (p, x) = vertical(&l, Pos::new(0, 1), Motion::Down, None).unwrap();
        assert_eq!(p, Pos::new(0, 5));
        let (p, _) = vertical(&l, p, Motion::Down, Some(x)).unwrap();
        assert_eq!(p, Pos::new(1, 1));
        assert!(vertical(&l, Pos::new(0, 0), Motion::Up, None).is_none());
        let (p, _) = vertical(&l, Pos::new(0, 5), Motion::LineStart, None).unwrap();
        assert_eq!(p, Pos::new(0, 4));
        let (p, _) = vertical(&l, Pos::new(0, 1), Motion::PageDown, None).unwrap();
        assert_eq!(p.para, 1);
    }

    #[test]
    fn a_screen_move_always_goes_on() {
        let l = layout();
        let down = |from, at| screen_move(&l, from, at, true, Some(20.0)).unwrap().0;
        let up = |from, at| screen_move(&l, from, at, false, Some(20.0)).unwrap().0;
        // To the line at the height, in the kept column.
        assert_eq!(down(Pos::new(0, 0), (0, 22.0)), Pos::new(0, 6));
        assert_eq!(down(Pos::new(0, 0), (1, 12.0)), Pos::new(1, 2));
        assert_eq!(up(Pos::new(1, 0), (0, 12.0)), Pos::new(0, 2));
        // The point is on the caret's own line: the next one; past the last page: its last line.
        assert_eq!(down(Pos::new(0, 5), (0, 90.0)), Pos::new(1, 2));
        assert_eq!(down(Pos::new(0, 0), (9, 90.0)), Pos::new(1, 2));
        // No line left: the end and the start of the text.
        assert_eq!(down(Pos::new(1, 0), (1, 99.0)), Pos::new(1, 3));
        assert_eq!(up(Pos::new(0, 3), (0, 0.0)), Pos::new(0, 0));
    }

    #[test]
    fn up_and_down_go_to_the_cell_of_the_next_row() {
        // Text, two rows of two cells (the first with two lines), text.
        let mut l = layout();
        let cell = |id, x: f32, y: f32, h: f32, top: f32| Line {
            cell: Some([x, y, 100.0, h]),
            ..line(id, top, 0, 3, x + 5.0)
        };
        l.pages[0].lines = vec![
            line(0, 10.0, 0, 3, 150.0),
            cell(1, 0.0, 50.0, 40.0, 52.0),
            cell(2, 0.0, 50.0, 40.0, 70.0),
            cell(3, 100.0, 50.0, 40.0, 52.0),
            cell(4, 0.0, 90.0, 20.0, 92.0),
            cell(5, 100.0, 90.0, 20.0, 92.0),
            line(6, 120.0, 0, 3, 10.0),
        ];
        l.pages.truncate(1);
        let go = |id, m| vertical(&l, Pos::new(id, 1), m, None).map(|(p, _)| p.para);
        let down: Vec<_> = (0..7).map(|id| go(id, Motion::Down)).collect();
        assert_eq!(
            down,
            [3, 2, 4, 5, 6, 6]
                .map(Some)
                .into_iter()
                .chain([None])
                .collect::<Vec<_>>()
        );
        let up: Vec<_> = (0..7).map(|id| go(id, Motion::Up)).collect();
        assert_eq!(up[1..], [0, 1, 0, 2, 3, 4].map(Some));
        assert_eq!(up[0], None);
    }

    #[test]
    fn whole_cells_are_filled_to_their_edges() {
        // Two cells side by side, then a paragraph below the table.
        let mut l = layout();
        let cell = |id, x: f32| Line {
            cell: Some([x, 50.0, 100.0, 20.0]),
            ..line(id, 52.0, 0, 3, x + 5.0)
        };
        l.pages[0].lines = vec![cell(0, 0.0), cell(1, 100.0), line(2, 80.0, 0, 3, 10.0)];
        l.pages.truncate(1);
        let sel = |a: Pos, b: Pos| {
            let s = Selection {
                anchor: a,
                focus: b,
            };
            let r = part_rects(&l, s, false);
            r.iter().map(|r| (r.x, r.w)).collect::<Vec<_>>()
        };
        let cells = [(0.0, 100.0), (100.0, 100.0)];
        assert_eq!(sel(Pos::new(0, 0), Pos::new(1, 3)), cells);
        assert_eq!(sel(Pos::new(0, 0), Pos::new(2, 2))[..2], cells);
        // Part of a cell, or one cell only: its text.
        assert_eq!(sel(Pos::new(0, 1), Pos::new(1, 3))[1], cells[1]);
        assert_ne!(sel(Pos::new(0, 1), Pos::new(1, 3))[0], cells[0]);
        assert_ne!(sel(Pos::new(0, 0), Pos::new(0, 3)), cells[..1]);
        // An empty last cell too.
        l.pages[0].lines[1] = Line {
            cell: Some([100.0, 50.0, 100.0, 20.0]),
            ..line(1, 52.0, 0, 0, 105.0)
        };
        let s = Selection {
            anchor: Pos::new(0, 0),
            focus: Pos::new(1, 0),
        };
        assert_eq!(part_rects(&l, s, false).len(), 2);
    }

    #[test]
    fn last_line_highlight_covers_the_space_after() {
        // Paragraph 0 (two lines) then paragraph 1 eight points lower.
        let mut l = layout();
        l.pages[0].lines.push(line(1, 38.0, 0, 3, 10.0));
        let sel = |a: Pos, b: Pos| {
            selection_rects(
                &l,
                Selection {
                    anchor: a,
                    focus: b,
                },
            )
        };
        // The first line keeps its own height; the last one runs down to the next paragraph.
        let r = sel(Pos::new(0, 0), Pos::new(0, 2));
        assert_eq!((r[0].y, r[0].h), (10.0, 10.0));
        let r = sel(Pos::new(0, 5), Pos::new(0, 7));
        assert_eq!((r[0].y, r[0].h), (20.0, 18.0));
        // A paragraph's last line on a page with nothing below keeps its height.
        let r = sel(Pos::new(1, 0), Pos::new(1, 2));
        assert_eq!(r[0].h, 10.0);
    }

    #[test]
    fn drag_extends_by_words_once_it_leaves_the_first_word() {
        use bo_model::{Block, Document, ParaProps, Paragraph, Run, RunProps, Section};
        let text = "một hai ba bốn";
        let doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(text, RunProps::default())],
            ))])],
            ..Default::default()
        };
        let s = bo_edit::Session::new(doc);
        let at = |o: usize| Pos::new(0, o);
        let span = |sel: Selection| (sel.anchor.offset, sel.focus.offset);
        let start = "mộ".len();
        let click = Selection::caret(at(start));
        // Inside the first word: by characters.
        assert_eq!(span(drag_selection(&s, click, 1, at(1))), (start, 1));
        // Into the second word: whole words, the word under the pointer with its space.
        let hai = "một h".len();
        assert_eq!(
            span(drag_selection(&s, click, 1, at(hai))),
            (0, "một hai ".len())
        );
        // Backwards past the first word from the third one.
        let click = Selection::caret(at("một hai b".len()));
        assert_eq!(
            span(drag_selection(&s, click, 1, at(1))),
            ("một hai ba ".len(), 0)
        );
        // After a double click: by words.
        let word = s.word_select_at(at(1));
        assert_eq!(
            span(drag_selection(&s, word, 2, at("một hai b".len()))),
            (0, "một hai ba ".len())
        );
        // After a triple click: by paragraphs.
        let para = s.paragraph_at(at(1));
        assert_eq!(span(drag_selection(&s, para, 3, at(3))), (0, text.len()));
    }
}
