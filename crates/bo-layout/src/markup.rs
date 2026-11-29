//! Markup area of the review display modes: change bars in the margin next to
//! lines holding tracked changes (ECMA-376 Part 1, §17.13.5) and balloons for
//! comments (§17.13.4) and, optionally, deletions and formatting changes, stacked
//! in an area to the right of each page.
//!
//! The markup is a view of the laid-out pages: it never changes the document, the
//! page geometry or the display lists used for printing / PDF export. Hosts draw it
//! next to the page (the view's page grows by [`PageMarkup::width`]).

use crate::{LayoutDocument, Line, LineSource, Page};
use bo_model::Color;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Reviewers that can be hidden at once (more are shown).
pub const MAX_HIDDEN_REVIEWERS: usize = 16;

/// What the all-markup view marks in the text. The default marks everything inline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MarkFilter {
    /// Show insertions and deletions unmarked (as if accepted).
    pub hide_ins_del: bool,
    /// Deleted text leaves the line (it is shown in a balloon instead).
    pub deletions_in_balloons: bool,
    /// Keys of reviewers whose changes are shown unmarked (`0` = free slot; set with
    /// [`MarkFilter::hide_reviewers`]).
    pub hidden: [u64; MAX_HIDDEN_REVIEWERS],
    /// Formatting marks are shown: hidden text (§17.3.2.41 vanish) is laid out with a
    /// dotted underline, as word processors show it (never set for printing).
    pub show_hidden: bool,
    /// How insertions are marked (BlueDoc's Advanced Track Changes Options): `0` underline
    /// (default), `1` nothing, `2` colour only, `3` double underline, `4` strikethrough,
    /// `5` bold, `6` italic.
    pub ins_mark: u8,
    /// How deletions are marked: `0` strikethrough (default), `1` colour only, `2` double
    /// strikethrough, `3` hidden, `4` underline, `5` double underline, `6` bold, `7` italic,
    /// `8` caret, `9` hash (both: the deleted text leaves the line).
    pub del_mark: u8,
    /// How formatted text (§17.13.5.31 rPrChange) is marked: `0` nothing (default), `1` bold,
    /// `2` italic, `3` underline, `4` double underline, `5` strikethrough, `6` double
    /// strikethrough, `7` colour only.
    pub fmt_mark: u8,
    /// Colour of formatted text (`None`: by author).
    pub fmt_color: Option<Color>,
    /// Moves are not tracked as moves: moved text is marked as an insertion / deletion.
    pub no_moves: bool,
    /// How moved-away text is marked (deletion codes; `None`: double strikethrough).
    pub move_from_mark: Option<u8>,
    /// How moved-here text is marked (insertion codes; `None`: double underline).
    pub move_to_mark: Option<u8>,
    /// Colour of moved-away text (`None`: the move colour).
    pub move_from_color: Option<Color>,
    /// Colour of moved-here text (`None`: the move colour).
    pub move_to_color: Option<Color>,
    /// Table cell highlighting: inserted, deleted, merged, split cells (`None`: defaults).
    pub cell_colors: [Option<Color>; 4],
    /// Colour of insertions instead of the author's (`None`: by author).
    pub ins_color: Option<Color>,
    /// Colour of deletions instead of the author's (`None`: by author).
    pub del_color: Option<Color>,
}

/// Stable non-zero key of an author name.
fn author_key(author: &str) -> u64 {
    bo_model::fingerprint(author).max(1)
}

impl MarkFilter {
    /// Hide the changes of `authors` (at most [`MAX_HIDDEN_REVIEWERS`]).
    pub fn hide_reviewers<'a>(&mut self, authors: impl IntoIterator<Item = &'a str>) {
        self.hidden = [0; MAX_HIDDEN_REVIEWERS];
        for (slot, a) in self.hidden.iter_mut().zip(authors) {
            *slot = author_key(a);
        }
    }

    /// The changes of `author` are shown unmarked.
    pub fn hides(&self, author: &str) -> bool {
        self.hidden[0] != 0 && self.hidden.contains(&author_key(author))
    }
}

/// Kind of a marked change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MarkKind {
    /// Inserted (or moved-to) content.
    Insert,
    /// Deleted (or moved-from) content.
    Delete,
    /// Formatting change (run, paragraph, table or section properties).
    Format,
    /// Comment.
    Comment,
}

/// A change or comment of the main text to show in the markup.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// Revision or comment id.
    pub id: i32,
    /// Kind of mark.
    pub kind: MarkKind,
    /// Start: (body paragraph id, byte offset in its index text).
    pub start: (u32, u32),
    /// End of the range (same coordinates).
    pub end: (u32, u32),
    /// Author name.
    pub author: String,
    /// Date (`ST_DateTime`).
    pub date: Option<String>,
    /// Text shown in the balloon.
    pub text: String,
    /// Resolved comment.
    pub done: bool,
    /// The mark gets a balloon (else only a change bar).
    pub balloon: bool,
    /// Colour of its balloon and connecting line instead of the author's (table cell
    /// changes are coloured by kind).
    pub color: Option<Color>,
    /// A table cell change (§17.13.5.3 cellDel, §17.13.5.4 cellIns, §17.13.5.6
    /// cellMerge): its connector starts at the right edge of the cell's row, as the
    /// reference draws it (layout round 11), not at the cell's text.
    pub cell: bool,
}

/// How the markup of a page is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkupStyle {
    /// Width of the markup area right of the page (points); `0` = no balloons.
    pub area_width: f32,
    /// Change bar colour; `None` = no change bars.
    pub bar_color: Option<Color>,
    /// Balloons are collapsed into small icons (opened by the host on demand).
    pub icons: bool,
    /// Change bars right of the text (Advanced Track Changes Options › Changed lines ›
    /// Right border) instead of left of it.
    pub bars_right: bool,
}

/// A vertical change bar in the left margin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeBar {
    /// X of the bar (points from the page's left edge).
    pub x: f32,
    /// Top (points).
    pub top: f32,
    /// Bottom (points).
    pub bottom: f32,
    /// `#rrggbb`.
    pub color: String,
}

/// A balloon (or, collapsed, an icon) in the markup area.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Balloon {
    /// Revision or comment id.
    pub id: i32,
    /// Kind of mark.
    pub kind: MarkKind,
    /// Author name.
    pub author: String,
    /// Date (`ST_DateTime`).
    pub date: Option<String>,
    /// Text of the balloon.
    pub text: String,
    /// Resolved comment.
    pub done: bool,
    /// Author colour, `#rrggbb`.
    pub color: String,
    /// Left edge (points from the page's left edge; ≥ the page width).
    pub x: f32,
    /// Top edge (points).
    pub y: f32,
    /// Width (points).
    pub w: f32,
    /// Height (points).
    pub h: f32,
    /// Anchor in the text the balloon's connector points to.
    pub anchor_x: f32,
    /// Anchor y (just under the anchor's baseline).
    pub anchor_y: f32,
    /// Collapsed into an icon (simple markup).
    pub icon: bool,
    /// How far above its anchor the balloon starts when nothing pushes it (points): 8 for
    /// text, 21.6 for a table cell change, whose anchor is its row's top (measured on the
    /// reference, layout round 11).
    #[serde(default)]
    pub rise: f32,
}

/// Markup of one page.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageMarkup {
    /// Width of the markup area right of the page (points).
    pub width: f32,
    /// Change bars.
    pub bars: Vec<ChangeBar>,
    /// Balloons, top to bottom (never overlapping).
    pub balloons: Vec<Balloon>,
}

impl PageMarkup {
    /// Nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.width == 0.0 && self.bars.is_empty() && self.balloons.is_empty()
    }
}

/// Space between stacked balloons (points).
pub const BALLOON_GAP: f32 = 4.0;
/// Balloon padding, author line and text line heights (points).
const PAD: f32 = 4.0;
const LINE_H: f32 = 10.0;
/// Average advance of the balloon font (≈7.5 pt sans-serif), points per character.
const CHAR_W: f32 = 4.0;
/// Longest balloon text shown (lines); hosts clip the rest.
const MAX_LINES: usize = 6;
/// Side of a collapsed balloon (icon).
const ICON: f32 = 12.0;

fn hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

/// Height of a balloon of width `w` holding `text` under the author line.
pub fn balloon_height(text: &str, w: f32) -> f32 {
    let per_line = ((w - 2.0 * PAD) / CHAR_W).floor().max(1.0) as usize;
    let lines: usize = text
        .split('\n')
        .map(|p| p.chars().count().div_ceil(per_line).max(1))
        .sum();
    2.0 * PAD + LINE_H * (1 + lines.min(MAX_LINES)) as f32
}

/// Ranges of the marks drawing change bars, sorted by start, with the running
/// maximum of their ends: a line overlaps some range in O(log n).
struct Ranges {
    starts: Vec<(u32, u32)>,
    max_end: Vec<(u32, u32)>,
}

impl Ranges {
    fn new(marks: &[Mark]) -> Self {
        let mut v: Vec<((u32, u32), (u32, u32))> = marks
            .iter()
            .filter(|m| m.kind != MarkKind::Comment)
            .map(|m| (m.start, m.end.max(m.start)))
            .collect();
        v.sort_unstable();
        let mut max_end = Vec::with_capacity(v.len());
        let mut cur = (0, 0);
        for &(_, e) in &v {
            cur = cur.max(e);
            max_end.push(cur);
        }
        Self {
            starts: v.into_iter().map(|r| r.0).collect(),
            max_end,
        }
    }

    /// Some range meets `[from, to]`.
    fn meets(&self, from: (u32, u32), to: (u32, u32)) -> bool {
        let n = self.starts.partition_point(|&s| s <= to);
        n > 0 && self.max_end[n - 1] >= from
    }
}

/// Body paragraph of a line.
fn body(l: &Line) -> Option<u32> {
    match l.source {
        LineSource::Body(p) => Some(p),
        _ => None,
    }
}

/// X of offset `o` in line `l` (the last caret stop at or before it).
fn caret_x(l: &Line, o: u32) -> f32 {
    l.carets
        .iter()
        .take_while(|c| c.0 <= o)
        .last()
        .or(l.carets.first())
        .map_or_else(|| l.fragments.first().map_or(0.0, |f| f.x), |c| c.1)
}

/// Right edge and top of the table row holding `l`: the caret stop and top of the
/// end-of-row line of the last row starting above its baseline.
fn row_right(page: &Page, l: &Line) -> Option<(f32, f32)> {
    let y = l.baseline;
    page.lines
        .iter()
        .filter(|r| r.source == LineSource::RowEnd && r.top <= y + 0.01)
        .max_by(|a, b| a.top.total_cmp(&b.top))
        .and_then(|r| r.carets.first().map(|c| (c.1, r.top)))
}

/// Body lines of the paragraphs in `paras`, in document order: paragraph → (page, line).
fn line_index<'a>(
    layout: &'a LayoutDocument,
    paras: &std::collections::HashSet<u32>,
) -> std::collections::HashMap<u32, Vec<(usize, &'a Line)>> {
    let mut m: std::collections::HashMap<u32, Vec<(usize, &'a Line)>> =
        std::collections::HashMap::new();
    for (pi, page) in layout.pages.iter().enumerate() {
        for l in &page.lines {
            if let Some(p) = body(l).filter(|p| paras.contains(p)) {
                m.entry(p).or_default().push((pi, l));
            }
        }
    }
    m
}

/// Page and line holding offset `o` among a paragraph's lines (its last line when
/// the offset lies past them, e.g. hidden deleted text at its end).
fn locate<'a>(lines: &[(usize, &'a Line)], o: u32) -> Option<(usize, &'a Line)> {
    lines
        .iter()
        .find(|(_, l)| l.start <= o && o <= l.end)
        .or(lines.last())
        .copied()
}

/// Left edge of the text of a page (for change bars).
fn text_left(page: &Page) -> f32 {
    page.lines
        .iter()
        .filter(|l| body(l).is_some())
        .filter_map(|l| l.carets.first().map(|c| c.1))
        .reduce(f32::min)
        .unwrap_or(72.0)
}

/// Right edge of the text of a page (for change bars on the right).
fn text_right(page: &Page) -> f32 {
    page.lines
        .iter()
        .filter(|l| body(l).is_some())
        .filter_map(|l| l.carets.iter().map(|c| c.1).reduce(f32::max))
        .reduce(f32::max)
        .unwrap_or(page.width - 72.0)
}

/// Width of a change bar as the reference draws it at 125 % DPI (2 device pixels).
const BAR_W: f32 = 1.2;

/// Left edge of the change bar of a page whose text runs from `left` to `right`
/// (points from the page's left edge). The reference word processor puts the bar in the
/// margin, `min(margin / 2, 36 pt)` from the text edge, the bar ending there on the left
/// and starting 1.2 pt before it on the right; paragraph indents, table cells and
/// zoom do not move it (measured black-box, docs/ui/REPORT.md "Dàn trang vòng 11":
/// left margins 36…144 pt → bar at 16.8 / 22.8 / … / 34.8 / 52.8 / 70.8 / 106.8 pt;
/// right margins 108 / 36 pt → 538.8 / 592.8 pt on a 612 pt page).
pub fn change_bar_x(page_width: f32, left: f32, right: f32, right_border: bool) -> f32 {
    if right_border {
        let m = (page_width - right).max(0.0);
        right + (m / 2.0).min(36.0) - BAR_W
    } else {
        let m = left.max(0.0);
        m - (m / 2.0).min(36.0) - BAR_W
    }
    .clamp(0.0, (page_width - BAR_W).max(0.0))
}

/// Left and right edges of the body text of each page of `layout` laid out from `doc`
/// (section margins with the gutter, even pages of mirrored margins shifted as the
/// flow shifts them): where change bars are measured from.
pub fn text_edges(doc: &bo_model::Document, layout: &LayoutDocument) -> Vec<(f32, f32)> {
    layout
        .pages
        .iter()
        .map(|p| {
            doc.sections.get(p.section).map_or_else(
                || (text_left(p), text_right(p)),
                |sec| {
                    let (s, dx) = crate::page::page_frame(doc, sec);
                    let dx = if p.number.is_multiple_of(2) { dx } else { 0.0 };
                    (
                        s.margin_left.to_pt() + dx,
                        p.width - s.margin_right.to_pt() + dx,
                    )
                },
            )
        })
        .collect()
}

/// Room between line `l` and the next body line below it in the same column band (the
/// paragraph's spacing): the reference's change bar runs down to the next line's top
/// (layout round 11: 25.2 pt for a 15 pt line with 10 pt spacing after, a table row's
/// bar only its height). Lines of other columns / cells beside it are not counted.
fn gap_below(page: &Page, l: &Line) -> f32 {
    let bottom = l.top + l.height;
    let x = l.carets.first().map_or(0.0, |c| c.1);
    page.lines
        .iter()
        .filter(|o| body(o).is_some() && o.top >= bottom - 0.01)
        .filter(|o| o.carets.first().is_some_and(|c| (c.1 - x).abs() < 200.0))
        .map(|o| o.top - bottom)
        .reduce(f32::min)
        .filter(|g| *g <= l.height * 1.5)
        .unwrap_or(0.0)
}

/// What change bars need from the document beyond the layout: the body bottom of each
/// page and the space after of body paragraphs (see [`page_markup_doc`]).
struct BarDoc<'d> {
    doc: &'d bo_model::Document,
    /// Lines continuing a paragraph at the top of the next page: (page index, paragraph).
    continued: HashSet<(usize, u32)>,
}

impl BarDoc<'_> {
    /// Bottom of the last line `l` of a paragraph on page `pi` when nothing follows it in
    /// its column on that page: the reference word processor runs the bar on by the
    /// paragraph's space after, up to the bottom margin (layout round 12: space after 0 /
    /// 6 / 12 / 24 pt → bar 0 / 6 / 12 / 24 pt below the line at the end of the document,
    /// before a page break and at a page's foot; 24 pt stops at the bottom margin).
    fn tail(&self, page: &Page, pi: usize, l: &Line) -> Option<f32> {
        let p = body(l)?;
        let more_here = page
            .lines
            .iter()
            .any(|o| body(o) == Some(p) && o.start >= l.end && o.top > l.top);
        if more_here || self.continued.contains(&(pi, p)) {
            return None;
        }
        let para = bo_model::index::para_by_id(self.doc, p as usize)?;
        let after = crate::style::para_props(self.doc, para)
            .space_after
            .map_or(0.0, bo_model::Twips::to_pt);
        let sec = self.doc.sections.get(page.section)?;
        let (s, _) = crate::page::page_frame(self.doc, sec);
        let limit = page.height - s.margin_bottom.to_pt();
        let bottom = l.top + l.height;
        Some((bottom + after).min(limit.max(bottom)))
    }
}

/// Change bars of a page: one per run of consecutive marked lines.
fn bars(
    page: &Page,
    ranges: &Ranges,
    color: Color,
    right: bool,
    edges: Option<(f32, f32)>,
    tail: Option<(&BarDoc<'_>, usize)>,
) -> Vec<ChangeBar> {
    let (l, r) = edges.unwrap_or_else(|| (text_left(page), text_right(page)));
    let x = change_bar_x(page.width, l, r, right);
    let mut spans: Vec<(f32, f32)> = page
        .lines
        .iter()
        .filter(|l| body(l).is_some_and(|p| ranges.meets((p, l.start), (p, l.end))))
        .map(|l| {
            let gap = gap_below(page, l);
            let bottom = match tail {
                Some((d, pi)) if gap == 0.0 => d.tail(page, pi, l).unwrap_or(l.top + l.height),
                _ => l.top + l.height + gap,
            };
            (l.top, bottom)
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::new();
    for (t, b) in spans {
        match merged.last_mut() {
            Some(m) if t <= m.1 + 2.0 => m.1 = m.1.max(b),
            _ => merged.push((t, b)),
        }
    }
    merged
        .into_iter()
        .map(|(top, bottom)| ChangeBar {
            x,
            top,
            bottom,
            color: hex(color),
        })
        .collect()
}

/// Stack balloons (sorted by anchor) so that none overlaps the next: each starts at
/// its anchor or under the previous one, then the stack is pushed up from the page
/// bottom when it overflows, and finally pushed down again where the top was reached.
pub fn stack_balloons(balloons: &mut [Balloon], page_height: f32) {
    let mut bottom = f32::NEG_INFINITY;
    for b in balloons.iter_mut() {
        b.y = (b.anchor_y - b.rise).max(bottom + BALLOON_GAP).max(0.0);
        bottom = b.y + b.h;
    }
    let mut limit = page_height - BALLOON_GAP;
    for b in balloons.iter_mut().rev() {
        if b.y + b.h > limit {
            b.y = (limit - b.h).max(0.0);
        }
        limit = b.y - BALLOON_GAP;
    }
    let mut bottom = f32::NEG_INFINITY;
    for b in balloons.iter_mut() {
        b.y = b.y.max(bottom + BALLOON_GAP);
        bottom = b.y + b.h;
    }
}

/// Markup of every page of `layout` for `marks` (main-text positions); change bars are
/// placed from the text of each page (see [`page_markup_with`]).
pub fn page_markup(
    layout: &LayoutDocument,
    marks: &[Mark],
    style: &MarkupStyle,
) -> Vec<PageMarkup> {
    page_markup_with(layout, marks, style, &[])
}

/// Markup of every page of `layout` for `marks`, change bars placed from the text
/// edges of each page ([`text_edges`]; pages past `edges` use their lines' extent).
pub fn page_markup_with(
    layout: &LayoutDocument,
    marks: &[Mark],
    style: &MarkupStyle,
    edges: &[(f32, f32)],
) -> Vec<PageMarkup> {
    markup_pages(layout, marks, style, edges, None)
}

/// Markup of every page of `layout` laid out from `doc`: change bars placed from the
/// text edges ([`text_edges`]) and run on below a paragraph's last line by its space
/// after where nothing follows it on the page (layout round 12).
pub fn page_markup_doc(
    doc: &bo_model::Document,
    layout: &LayoutDocument,
    marks: &[Mark],
    style: &MarkupStyle,
) -> Vec<PageMarkup> {
    let edges = text_edges(doc, layout);
    let continued = layout
        .pages
        .iter()
        .enumerate()
        .skip(1)
        .filter_map(|(i, p)| {
            let first = p
                .lines
                .iter()
                .filter(|l| body(l).is_some())
                .min_by(|a, b| a.top.total_cmp(&b.top))?;
            (first.start > 0).then(|| (i - 1, body(first).unwrap_or(0)))
        })
        .collect();
    let d = BarDoc { doc, continued };
    markup_pages(layout, marks, style, &edges, Some(&d))
}

fn markup_pages(
    layout: &LayoutDocument,
    marks: &[Mark],
    style: &MarkupStyle,
    edges: &[(f32, f32)],
    doc: Option<&BarDoc<'_>>,
) -> Vec<PageMarkup> {
    let ranges = Ranges::new(marks);
    let mut out: Vec<PageMarkup> = layout
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| PageMarkup {
            width: style.area_width,
            bars: style
                .bar_color
                .map(|c| {
                    bars(
                        p,
                        &ranges,
                        c,
                        style.bars_right,
                        edges.get(i).copied(),
                        doc.map(|d| (d, i)),
                    )
                })
                .unwrap_or_default(),
            balloons: Vec::new(),
        })
        .collect();
    if style.area_width > 0.0 {
        let paras = marks
            .iter()
            .filter(|m| m.balloon)
            .map(|m| m.start.0)
            .collect();
        let index = line_index(layout, &paras);
        for m in marks.iter().filter(|m| m.balloon) {
            let Some((pi, line)) = index.get(&m.start.0).and_then(|v| locate(v, m.start.1)) else {
                continue;
            };
            let page_w = layout.pages[pi].width;
            // Table cell changes: the connector leaves the row's top right corner (the
            // reference runs it along the row's top edge out of the table).
            let cell_anchor = if m.cell {
                row_right(&layout.pages[pi], line)
            } else {
                None
            };
            let (x, w, h) = if style.icons {
                (page_w + 4.0, ICON, ICON)
            } else {
                let w = (style.area_width - 16.0).max(24.0);
                (page_w + 10.0, w, balloon_height(&m.text, w))
            };
            out[pi].balloons.push(Balloon {
                id: m.id,
                kind: m.kind,
                author: m.author.clone(),
                date: m.date.clone(),
                text: m.text.clone(),
                done: m.done,
                color: hex(m
                    .color
                    .unwrap_or_else(|| crate::style::author_color(&m.author))),
                x,
                y: 0.0,
                w,
                h,
                anchor_x: cell_anchor.map_or_else(|| caret_x(line, m.start.1), |a| a.0),
                anchor_y: cell_anchor.map_or(line.baseline + 2.0, |a| a.1),
                icon: style.icons,
                rise: if cell_anchor.is_some() { 21.6 } else { 8.0 },
            });
        }
    }
    for (pm, page) in out.iter_mut().zip(&layout.pages) {
        pm.balloons.sort_by(|a, b| {
            a.anchor_y
                .total_cmp(&b.anchor_y)
                .then(a.anchor_x.total_cmp(&b.anchor_x))
        });
        stack_balloons(&mut pm.balloons, page.height);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn balloon(anchor_y: f32, h: f32) -> Balloon {
        Balloon {
            id: 0,
            kind: MarkKind::Comment,
            author: String::new(),
            date: None,
            text: String::new(),
            done: false,
            color: String::new(),
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h,
            anchor_x: 0.0,
            anchor_y,
            icon: false,
            rise: 8.0,
        }
    }

    #[test]
    fn stacked_balloons_never_overlap() {
        // Five balloons anchored on the same line near the page bottom.
        let mut v: Vec<Balloon> = (0..5).map(|_| balloon(780.0, 40.0)).collect();
        stack_balloons(&mut v, 842.0);
        for w in v.windows(2) {
            assert!(w[0].y + w[0].h + BALLOON_GAP <= w[1].y + 0.01, "{w:?}");
        }
        // Pushed up so the last one ends inside the page.
        let last = v.last().map_or(0.0, |b| b.y + b.h);
        assert!(last <= 842.0 - BALLOON_GAP + 0.01);
        // A single balloon sits at its anchor.
        let mut one = vec![balloon(200.0, 30.0)];
        stack_balloons(&mut one, 842.0);
        assert!((one[0].y - 192.0).abs() < 0.01);
    }

    #[test]
    fn balloon_height_grows_with_text() {
        let short = balloon_height("ok", 160.0);
        let long = balloon_height(&"x".repeat(200), 160.0);
        assert!((short - 28.0).abs() < 0.01);
        assert!(long > short);
        // Capped: very long texts are clipped by the host.
        assert!(balloon_height(&"x".repeat(5000), 160.0) <= 2.0 * PAD + LINE_H * 7.0 + 0.01);
    }

    #[test]
    fn reviewer_filter() {
        let mut f = MarkFilter::default();
        assert!(!f.hides("An"));
        f.hide_reviewers(["An", "Bình"]);
        assert!(f.hides("An") && f.hides("Bình") && !f.hides("Chi"));
    }
}
