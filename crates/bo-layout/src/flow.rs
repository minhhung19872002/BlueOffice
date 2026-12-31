//! Pagination of the main story: sections, columns, keep rules, widow/orphan
//! control, tables split across pages, anchored pictures and footnotes.

use crate::blocks::{
    auto_frame_width, build_para, cut_cell, deco_items_joined, grow_rows, layout_table, regroup,
    rewrap_para, row_band, row_notes, split_row, stack_blocks, stack_note, Band, Brk, CellBox, Ctx,
    Deco, Joined, ParaBlock, RowBox, Stack, TableBox,
};
use crate::cellwrap::CellRoom;
use crate::drawing::Float;
use crate::page::page_frame;
use crate::paragraph::{WrapZone, MIN_SEGMENT};
use crate::style::ListCounters;
use crate::types::{Layer, Line, LineRotation, LineSource, NoteKey, Page, PageItem};
use crate::LayoutError;
use bo_model::{
    Block, CellVAlign, Color, Document, DropCap, Emu, FrameProps, LineNumberRestart, LineNumbering,
    NotePos, PageSetup, Paragraph, Section, SectionBreak, Twips, Wrap, WrapText,
};
use std::borrow::Cow;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

const EPS: f32 = 0.01;
/// Space reserved above the footnote area for the separator (ECMA-376 Part 1, §17.11.23
/// separator) when it has not been measured ([`note_separator`]).
const NOTE_SEPARATOR: f32 = 12.0;

/// Spacing between two adjacent paragraphs ([`collapse_spacing`]).
fn paragraph_gap(previous: &ParaBlock, next: &ParaBlock) -> f32 {
    let same = previous.style == next.style;
    let after = if same && previous.contextual {
        0.0
    } else {
        previous.space_after
    };
    let before = if same && next.contextual {
        0.0
    } else {
        next.space_before
    };
    after + (before - previous.space_after).max(0.0)
}

#[derive(Debug, Clone, PartialEq)]
struct Prev {
    style: Option<String>,
    contextual: bool,
    after: f32,
    /// The paragraph shares its box with the next one (§17.3.1.24, [`Deco::groups_with`]).
    group: Option<OpenGroup>,
}

/// A line of the current page a paragraph starts or ends with, for evening out columns.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    /// The space above the paragraph in the middle of a column, and what of it stays at the
    /// top of one.
    Start { line: usize, gap: f32, top: f32 },
    /// The space after it.
    End { line: usize, after: f32 },
}

/// End of a paragraph whose box goes on into the next paragraph.
#[derive(Debug, Clone, PartialEq)]
struct OpenGroup {
    deco: Deco,
    /// Page index, column x and bottom of its last segment.
    page: usize,
    col_x: f32,
    y: f32,
}

/// Lay paragraph `p` out again for a column of width `w` continuing it after its
/// first `placed` lines (ECMA-376 Part 1, §17.6.3 `col/@w`: unequal columns): the
/// placed `parts` (top, bottom, width) keep their widths, the rest takes `w`. `None`
/// when the placed lines would not come out the same.
fn rewrap_across_columns(
    ctx: &mut Ctx<'_>,
    p: &Paragraph,
    pb: &ParaBlock,
    parts: &[(f32, f32, f32)],
    from: f32,
    w: f32,
    placed: usize,
) -> Result<Option<ParaBlock>, LayoutError> {
    let wide = parts.iter().map(|q| q.2).fold(w, f32::max);
    let zone = |top: f32, bottom: f32, width: f32| WrapZone {
        top,
        bottom,
        left: width,
        right: wide + 1.0,
        side: WrapText::Left,
        outline: None,
    };
    let mut zones: Vec<WrapZone> = parts
        .iter()
        .filter(|q| q.2 < wide - 0.01)
        .map(|q| zone(q.0, q.1 - 0.01, q.2))
        .collect();
    if w < wide - 0.01 {
        zones.push(zone(from, f32::MAX / 4.0, w));
    }
    let again = rewrap_para(ctx, p, pb, wide, &zones)?;
    let end = |b: &ParaBlock| {
        b.lines
            .get(placed.wrapping_sub(1))
            .and_then(|l| l.lines.first())
            .map(|l| l.end)
    };
    Ok((again.lines.len() > placed && end(&again) == end(pb)).then_some(again))
}

/// Spacing between two paragraphs (ECMA-376 Part 1, §17.3.1.33 spacing `w:before` /
/// `w:after`). The reference word processor keeps the larger of the previous paragraph's
/// space after and the next one's space before rather than their sum (measured black-box
/// with 12/6, 6/12 and 12/12 pt: 12 pt each time, docs/ui/REPORT.md Fidelity round 1).
/// `y` already holds `added_after` (the previous paragraph's own space after); it is taken
/// back, and the space still to add above the next paragraph is returned.
///
/// §17.3.1.9 contextualSpacing leaves out the paragraph's own part only (`after` or `before`
/// is 0 then): the space before still counts just as far as it exceeds the space after of
/// the paragraph above, left out or not (measured, layout round 17: 64 combinations of 0, 6,
/// 12 and 20 pt; 12 after without it and 12 before give no space at all).
pub(crate) fn collapse_spacing(y: &mut f32, added_after: f32, after: f32, before: f32) -> f32 {
    *y -= added_after;
    after + (before - added_after).max(0.0)
}

/// Header and footer of a section as its pages' text sees them, of the default, first and
/// even variants.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct HfHeights {
    /// (header height, footer height).
    pub heights: [(f32, f32); 3],
    /// Areas of their floating objects: the body text keeps clear of them as of its own
    /// (§20.4.2.17–19 wrapSquare, wrapTight, wrapTopAndBottom; 48 cases measured in modes 11,
    /// 14 and 15, layout round 18).
    pub zones: [Vec<Excl>; 3],
}

/// Pagination state between two top-level blocks, without the pages themselves.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Snap {
    setup: PageSetup,
    section: usize,
    cols: Vec<(f32, f32)>,
    col: usize,
    top: f32,
    bottom: f32,
    y: f32,
    col_has_content: bool,
    page_has_content: bool,
    notes_on_page: Vec<NoteKey>,
    note_cols: Vec<(f32, f32)>,
    col_notes: bool,
    closed_low: f32,
    note_floor: f32,
    foot_h: f32,
    foot_slack: f32,
    kept_slack: f32,
    chain_over: bool,
    page_after: f32,
    carry: Vec<(NoteKey, usize)>,
    /// Widths the notes of `carry` and `notes_on_page` are broken at.
    note_widths: Vec<f32>,
    text_bottom: Option<f32>,
    excl: Vec<(f32, f32)>,
    sides: Vec<SideZone>,
    float_tables: Vec<FloatTable>,
    page_dx: f32,
    v_align: bo_model::PageVAlign,
    prev: Option<Prev>,
    lists: ListCounters,
    other_lists: ListCounters,
    /// Length of [`Flow::foot_order`].
    pub foot_keys: usize,
    cols_top: f32,
    cols_low: f32,
    line_no: u32,
    drop_lines: DropLines,
    col_break: bool,
    /// Section-mark lines of the current page ([`Flow::mark_lines`]).
    marks: Vec<usize>,
    col_fresh: bool,
    ties: Vec<usize>,
    edges: Vec<Edge>,
}

/// Lines of a finished page or section moved after they were placed (balanced columns,
/// §17.6.23 vAlign, mirrored margins) or a page laid out again: the lines from `from` on
/// are not where the blocks of the sections before `before` put them, so the layout cannot
/// resume, or meet the previous one, among them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Moved {
    pub page: usize,
    pub from: usize,
    pub before: usize,
}

/// Whether the content placed before `cp` (a checkpoint in `section`) was moved later.
pub(crate) fn moved_since(moved: &[Moved], section: usize, cp: &Checkpoint) -> bool {
    moved.iter().any(|m| {
        m.page == cp.page
            && section < m.before
            && (cp.lines > m.from || (m.from == 0 && cp.items > 0))
    })
}

/// Drop cap lines waiting for the end of the page (compared by place for resyncing).
#[derive(Debug, Clone, Default)]
pub(crate) struct DropLines(Vec<Line>);

impl PartialEq for DropLines {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(&other.0)
                .all(|(a, b)| a.top == b.top && a.start == b.start && a.end == b.end)
    }
}

/// Where the flow stood before a top-level block (incremental layout, prompt §5.4).
#[derive(Debug, Clone)]
pub(crate) struct Checkpoint {
    pub snap: Snap,
    /// Displayed number of the current page.
    pub number: u32,
    /// Index of the current page and its line / item counts at that moment.
    pub page: usize,
    pub lines: usize,
    pub items: usize,
    /// Next body paragraph id.
    pub next_id: u32,
}

fn note_widths(
    carry: &[(NoteKey, usize)],
    on_page: &[NoteKey],
    cache: &HashMap<NoteKey, Stack>,
) -> Vec<f32> {
    let keys = carry.iter().map(|c| &c.0).chain(on_page);
    keys.map(|k| cache.get(k).map_or(0.0, |s| s.width))
        .collect()
}

impl Checkpoint {
    /// Taken on a page laid out again for its multi-column footnote area: a layout
    /// resuming here would keep an area found with the old content.
    pub fn has_note_floor(&self) -> bool {
        self.snap.note_floor > 0.0
    }

    /// The notes of the page are still broken as they were here: one that later moved to
    /// columns of another width was broken again, and a layout resuming here would show it so.
    pub fn keeps_notes(&self, cache: &HashMap<NoteKey, Stack>) -> bool {
        note_widths(&self.snap.carry, &self.snap.notes_on_page, cache) == self.snap.note_widths
    }
}

/// A pure paragraph built by an earlier layout, reusable at the same width.
pub(crate) struct CachedPara {
    pub width: f32,
    /// Line pitch of the document grid it was built with (§17.6.5).
    pub grid: Option<f32>,
    /// Character grid it was built with (§17.6.5).
    pub chars: crate::paragraph::CharGrid,
    pub block: Arc<ParaBlock>,
}

/// The new flow reached a state of the previous layout: everything after is reused.
#[derive(Debug)]
pub(crate) struct Resync {
    pub section: usize,
    pub block: usize,
    /// The previous layout's checkpoint at that boundary.
    pub old: Checkpoint,
    /// The new flow's checkpoint at the same boundary.
    pub new: Checkpoint,
}

/// One part of a note in the footnote area of a multi-column page: lines `from..to` of
/// note `note` (index into the page's note sequence) in column `col`, `y` below the
/// area's first line.
#[derive(Debug, Clone, Copy, PartialEq)]
struct NotePiece {
    note: usize,
    from: usize,
    to: usize,
    col: usize,
    y: f32,
}

/// Keys of the objects outside the cells of a table start here (see [`Flow::place_outer`]).
const OUTER_KEYS: usize = 1 << 20;

/// How often one page may be laid out again for its floats and footnotes.
const MAX_PAGE_RESTARTS: u32 = 200;

/// Pieces of a footnote area, the first line that does not fit (note, line) and the
/// tallest column (see [`plan_notes`]).
type NotePlan = (Vec<NotePiece>, Option<(usize, usize)>, f32);

/// The footnote area of a multi-column page (measured, layout rounds 14–15, r14-15 /
/// r14-24): the page's notes, at the column width, flow from the first column to the
/// next under one separator (in the first column), every column's part starting at the
/// same height; the area is as low as lets every note fit, with widow / orphan control
/// (a note split between columns keeps at least two lines on each side); the body of
/// every column ends above it. `lines`: the line heights of each note. Returns the
/// pieces, the first line that does not fit (note, line) and the tallest column; with
/// `strict`, `None` when the notes do not fit.
fn plan_notes(lines: &[Vec<f32>], ncols: usize, cap: f32, strict: bool) -> Option<NotePlan> {
    let mut pieces = Vec::new();
    let (mut col, mut used, mut tallest) = (0, 0.0_f32, 0.0_f32);
    for (ni, ls) in lines.iter().enumerate() {
        let n = ls.len();
        let mut i = 0;
        while i < n {
            let mut k = 0;
            let mut h = 0.0;
            while i + k < n && used + h + ls[i + k] <= cap + EPS {
                h += ls[i + k];
                k += 1;
            }
            let rest = n - i - k;
            if rest > 0 && k > 0 {
                // Widow: the part left for the next column keeps two lines.
                if rest < 2 {
                    k = k.saturating_sub(2 - rest);
                }
                // Orphan: a note starting at a column bottom brings two lines.
                if i == 0 && k < 2 {
                    k = 0;
                }
            }
            if k == 0 && used <= EPS {
                // Not even a line fits an empty column: place one anyway.
                if strict {
                    return None;
                }
                k = 1;
            }
            if k > 0 {
                let h: f32 = ls[i..i + k].iter().sum();
                pieces.push(NotePiece {
                    note: ni,
                    from: i,
                    to: i + k,
                    col,
                    y: used,
                });
                used += h;
                tallest = tallest.max(used);
                i += k;
            }
            if i < n {
                col += 1;
                used = 0.0;
                if col >= ncols {
                    if strict {
                        return None;
                    }
                    return Some((pieces, Some((ni, i)), tallest));
                }
            }
        }
    }
    Some((pieces, None, tallest))
}

/// The lowest column height (above the separator) that fits `lines` in `ncols` columns.
fn balanced_notes_height(lines: &[Vec<f32>], ncols: usize) -> f32 {
    let total: f32 = lines.iter().flatten().sum();
    if total <= 0.0 {
        return 0.0;
    }
    let (mut lo, mut hi) = (0.0_f32, total);
    for _ in 0..40 {
        let mid = f32::midpoint(lo, hi);
        if plan_notes(lines, ncols, mid, true).is_some() {
            hi = mid;
        } else {
            lo = mid;
        }
        if hi - lo < 0.01 {
            break;
        }
    }
    plan_notes(lines, ncols, hi, true).map_or(total, |p| p.2)
}

/// Pagination state.
pub(crate) struct Flow {
    pub pages: Vec<Page>,
    /// Lines of drop caps placed on the current page: written after the page's text, as
    /// the reference word processor's export orders them (frames after the body).
    drop_lines: DropLines,
    setup: PageSetup,
    section: usize,
    number: u32,
    /// (x, width) of each text column.
    cols: Vec<(f32, f32)>,
    col: usize,
    top: f32,
    bottom: f32,
    y: f32,
    col_has_content: bool,
    page_has_content: bool,
    notes_on_page: Vec<NoteKey>,
    /// Compatibility mode 15 and later ([`bo_model::Document::modern_layout`]).
    modern: bool,
    /// Columns of the current page's footnote area: those of the section of its first note
    /// (empty before it, see [`Flow::note_columns`]).
    note_cols: Vec<(f32, f32)>,
    /// A finished column of the current page has footnotes of its own
    /// ([`Flow::notes_under_columns`]).
    col_notes: bool,
    /// Lowest body bottom of the finished columns of the current page (multi-column
    /// footnote area, see [`plan_notes`]).
    closed_low: f32,
    /// Footnote area the current page keeps at least (multi-column sections: found when a
    /// note referenced in a later column grew the area under earlier columns).
    note_floor: f32,
    /// `note_floor` of each page laid out again for its footnote area (page index, height).
    floors: Vec<(usize, f32)>,
    /// The current page is laid out again with a taller footnote area.
    note_restart: bool,
    foot_h: f32,
    /// Part of the footnote area that may continue on the next page: the last note
    /// beyond its first line (a note starts on the page of its reference).
    foot_slack: f32,
    /// Footnote slack of the first lines of the next paragraph, which are kept with a line
    /// whose note may be parted.
    kept_slack: f32,
    /// A page has begun since the first paragraph of the current keepNext chain: this one
    /// holds nothing but the chain, which cannot move on.
    chain_over: bool,
    /// The next paragraph is of the same style and this one leaves out its space after
    /// (§17.3.1.9 contextualSpacing).
    no_after: bool,
    /// Space after of the last paragraph before the current page (see [`Flow::new_page`]).
    page_after: f32,
    /// Lines of empty section-mark paragraphs (page, line index): no room, so the
    /// balancing of the next section's columns leaves them out.
    mark_lines: Vec<(usize, usize)>,
    /// Nothing of the current section is in the current column yet.
    col_fresh: bool,
    /// Lines of the current page that stay in one column with the line after them
    /// (sections of several columns only, see [`Flow::balance_columns`]).
    ties: Vec<usize>,
    /// Where paragraphs start and end on the current page (sections of several columns only,
    /// see [`Flow::balance_columns`]).
    edges: Vec<Edge>,
    /// Height of the footnote separator paragraph (§17.11.23) and where its rule is drawn
    /// below its top ([`note_separator`]).
    pub(crate) sep_h: f32,
    pub(crate) sep_rule: f32,
    /// Space before of the separator paragraph (part of `sep_h`): the endnote separator
    /// after the last body line does without it ([`note_separator`]).
    pub(crate) sep_before: f32,
    /// Footnotes continued from the previous page: (note, first band shown here).
    carry: Vec<(NoteKey, usize)>,
    /// Bottom of the lowest body line on the current page (any column); part of the
    /// checkpoints because the footnote area depends on it.
    text_bottom: Option<f32>,
    /// Footnote continuation notice (`w:footnote w:type="continuationNotice"`).
    notice: Option<Stack>,
    /// Vertical ranges on the current page occupied by top-and-bottom pictures.
    excl: Vec<(f32, f32)>,
    /// Areas of square/tight-wrapped pictures on the current page (text flows beside them).
    sides: Vec<SideZone>,
    /// Wrap areas of pictures anchored further down a page but placed above their paragraph:
    /// (page index, anchor key, area), applied when the page is laid out again (round 13).
    back_floats: Vec<(usize, (u32, usize), Excl)>,
    /// A picture above its paragraph overlaps text already on the page: lay the page out again.
    back_restart: bool,
    /// The first line of its page such a picture catches.
    caught_line: Option<usize>,
    /// Pictures of `back_floats` whose paragraph left the page once the text above flowed
    /// around them: they go to the next page with it and the text above stays as it was
    /// (page index, anchor key; layout round 18).
    sent_on: Vec<(usize, (u32, usize))>,
    /// The page such a picture has just left.
    left_page: Option<usize>,
    /// Pictures placed so far: (page index, anchor key, top of the paragraph they were
    /// placed from).
    placed_floats: Vec<(usize, (u32, usize), f32)>,
    /// Pictures of a page laid out again keep the places of the first pass.
    pinned_floats: Vec<(usize, (u32, usize), f32)>,
    /// Floating tables placed on the current page (§17.4.56 tblOverlap).
    float_tables: Vec<FloatTable>,
    /// How far even pages of the current section move right (mirror margins, book
    /// fold: [`crate::page::page_frame`]).
    page_dx: f32,
    /// §17.6.23 vAlign of the current section.
    v_align: bo_model::PageVAlign,
    pub foot_cache: HashMap<NoteKey, Stack>,
    prev: Option<Prev>,
    /// Page index at which each section started on a fresh page.
    pub section_start: Vec<Option<usize>>,
    /// (header height, footer height) per section and variant, used to push the body.
    pub hf_heights: Vec<HfHeights>,
    /// §17.10.1 evenAndOddHeaders: even pages show the even header/footer.
    pub even_odd: bool,
    /// §17.10.6 titlePg of the current section.
    title_page: bool,
    /// A column break (§17.3.3.1 `w:br w:type="column"`) placed the current columns'
    /// content: they keep their layout (no balancing).
    col_break: bool,
    /// Body id of the first paragraph of the block being placed (lines carry relative ids).
    id_base: u32,
    /// Notes in the order their stacks were computed (`foot_cache` keys).
    pub foot_order: Vec<NoteKey>,
    /// Pure paragraphs built by the previous layout, per section and block.
    pub built: Vec<Vec<Option<CachedPara>>>,
    /// Checkpoint before each top-level block (`None` while a keepNext lookahead is
    /// pending). Slots at or after `resync_from` still hold the previous layout's.
    pub cps: Vec<Vec<Option<Checkpoint>>>,
    /// Per section, the first block boundary where the flow may re-synchronise with
    /// the previous layout (`usize::MAX`: never; empty: full layout).
    pub resync_from: Vec<usize>,
    /// Pages with lines moved after they were placed.
    pub moved: Vec<Moved>,
    /// Those of the previous layout.
    pub old_moved: Vec<Moved>,
    /// Per section, how many checkpoint slots this run has written: a page laid out again
    /// passes them a second time, when they no longer hold the previous layout's.
    written: Vec<usize>,
    /// Note order of the previous layout (re-synchronisation needs the same prefix).
    pub old_foot_order: Vec<NoteKey>,
    /// Footnotes with changed text: the layout meets the previous one only past them.
    pub changed_notes: Vec<NoteKey>,
    /// Re-synchronisation may change the displayed numbers of reused pages.
    pub allow_renumber: bool,
    /// Set when the flow stopped because it re-synchronised.
    pub resynced: Option<Resync>,
    /// Footnotes of the current section go right below the text (§17.11.21 pos beneathText).
    beneath: bool,
    /// §17.6.4 `w:sep` of the current section: a line between the columns.
    separator: bool,
    /// Top of the current section's columns on this page.
    cols_top: f32,
    /// Bottom of the lowest content of the current columns on this page.
    cols_low: f32,
    /// §17.6.8 lnNumType of the current section.
    line_numbers: Option<LineNumbering>,
    /// Number of the last numbered line.
    line_no: u32,
    /// Shaped line numbers by value.
    number_cache: HashMap<u32, Band>,
    /// A drop cap waiting for its paragraph (§17.3.1.11 framePr `w:dropCap`).
    drop: Option<PendingDrop>,
    /// Vertical section (§17.6.20 textDirection): the physical page and the turn
    /// that takes the pages laid out with swapped axes to it.
    vertical: Option<(PageSetup, LineRotation)>,
}

/// A drop cap paragraph laid out, placed beside the next paragraph's first lines.
struct PendingDrop {
    /// Its lines stacked (relative body ids).
    band: Band,
    /// Body id of the drop cap paragraph.
    base: u32,
    /// Width of its text.
    width: f32,
    frame: FrameProps,
}

/// Line numbers are this far left of the text when the distance is automatic.
const LINE_NUMBER_GAP: f32 = 18.0;

/// Geometry of a section's body area.
fn body_area(setup: &PageSetup, hf: (f32, f32)) -> (f32, f32) {
    let page_h = setup.height.to_pt();
    let mt = setup.margin_top.to_pt();
    let mb = setup.margin_bottom.to_pt();
    // §17.6.11 pgMar: a negative top/bottom margin is exact (the header does not push the body).
    let top = if mt < 0.0 {
        -mt
    } else {
        mt.max(setup.header.to_pt() + hf.0)
    };
    let bottom = if mb < 0.0 {
        page_h + mb
    } else {
        page_h - mb.max(setup.footer.to_pt() + hf.1)
    };
    (top, bottom.max(top + 36.0))
}

/// Column boxes (§17.6.4 cols): equal widths separated by `space`, or the widths
/// and spaces of each §17.6.3 col (`w:equalWidth` false), as given.
pub(crate) fn columns(setup: &PageSetup, sec: &Section) -> Vec<(f32, f32)> {
    let left = setup.margin_left.to_pt();
    let width =
        (setup.width.to_pt() - setup.margin_left.to_pt() - setup.margin_right.to_pt()).max(36.0);
    let c = &sec.columns;
    if c.unequal() {
        let defs = &c.cols[..c.len()];
        // Widths wider than the text area are kept as given: the reference word
        // processor lets the last column run into the right margin (measured black-box,
        // gen-06: 2000 / 3000 / 3646 twips + 2 × 360 on a 9026-twip line).
        let mut x = left;
        let mut out = Vec::with_capacity(defs.len());
        for d in defs {
            let w = d.width.to_pt().max(18.0);
            out.push((x, w));
            x += w + d.space.to_pt().max(0.0);
        }
        return out;
    }
    let n = c.len();
    let space = c.space.to_pt().max(0.0);
    let w = ((width - space * (n - 1) as f32) / n as f32).max(18.0);
    (0..n).map(|i| (left + i as f32 * (w + space), w)).collect()
}

/// Page setup with swapped axes for a vertical section (ECMA-376 Part 1, §17.6.20
/// textDirection) and the turn back to the page: lines run along the virtual
/// width (`tbRl`: top to bottom, stacked right to left; `btLr`: bottom to top,
/// stacked left to right). The body area is that of the physical page (`top`,
/// `bottom` from its header and footer).
pub(crate) fn vertical_setup(
    phys: &PageSetup,
    top: f32,
    bottom: f32,
    rot: i32,
) -> (PageSetup, LineRotation) {
    let (w, h) = (phys.width, phys.height);
    let tw = |pt: f32| Twips((pt * 20.0).round() as i32);
    let (ml, mr) = (phys.margin_left, phys.margin_right);
    let (start, end) = if rot > 0 {
        (tw(top), Twips((h.0 - tw(bottom).0).max(0)))
    } else {
        (Twips((h.0 - tw(bottom).0).max(0)), tw(top))
    };
    let (first, last) = if rot > 0 { (mr, ml) } else { (ml, mr) };
    let v = PageSetup {
        width: h,
        height: w,
        margin_left: start,
        margin_right: end,
        margin_top: first,
        margin_bottom: last,
        header: Twips(0),
        footer: Twips(0),
    };
    // Clockwise about (W/2, W/2) takes (x, y) to (W - y, x); anticlockwise about
    // (H/2, H/2) takes it to (y, H - x).
    let r = if rot > 0 {
        let c = w.to_pt() / 2.0;
        LineRotation {
            degrees: 90.0,
            cx: c,
            cy: c,
        }
    } else {
        let c = h.to_pt() / 2.0;
        LineRotation {
            degrees: -90.0,
            cx: c,
            cy: c,
        }
    };
    (v, r)
}

/// What the place of an object text flows around depends on besides its anchor.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct FloatRoom {
    /// Lowest place of its bottom edge: that of the text area, before compatibility mode 15
    /// that of the page.
    bottom: Option<f32>,
    /// Highest place of its top edge, from compatibility mode 15 on: the top of the text area
    /// (measured, layout round 19).
    top: Option<f32>,
    /// Where the first line of its paragraph starts beside the objects of earlier paragraphs:
    /// before compatibility mode 15 offsets from the column count from there.
    pushed: f32,
    /// Compatibility mode 15 or later.
    pub modern: bool,
}

impl FloatRoom {
    /// Room without an object that stands above.
    pub(crate) fn plain(modern: bool) -> Self {
        Self {
            modern,
            ..Self::default()
        }
    }

    /// Offset of the anchor `a` from the top `y` of its paragraph for an object `h` high,
    /// moved up to end inside the room (measured, layout round 18: 960 places near the page
    /// end). An offset from another place, or an object higher than the room, stays.
    fn lifted(self, a: &bo_model::Anchor, y: f32, h: f32) -> f32 {
        let own = a.y.to_pt();
        match self.bottom {
            Some(b) if a.wrap != Wrap::None && a.v_relative == "paragraph" && own + h <= b => {
                own.min((b - h - y).max(-y))
            }
            _ => own,
        }
    }
}

/// Position of an anchored picture (§20.4.2.3 anchor, §20.4.2.10 positionH, §20.4.2.11 positionV).
pub(crate) fn float_item(
    f: &Float,
    setup: &PageSetup,
    col_x: f32,
    para_top: f32,
    room: FloatRoom,
) -> (Vec<PageItem>, Vec<Line>, Option<Excl>) {
    let img = &f.img;
    let w = img.width.to_pt();
    let h = img.height.to_pt();
    let draw = |x: f32, y: f32, layer: Layer| -> (Vec<PageItem>, Vec<Line>) {
        if let Some(d) = &f.drawing {
            return d.placed(x, y, f.para);
        }
        // Round 19: with its picture style (border, effects).
        let mut items = crate::picstyle::picture_items(img, x, y, w, h, layer, 1.0, 0);
        // A picture anchored in the body (not in a header or footer).
        if f.para.is_some() {
            crate::picstyle::mark_body(&mut items);
        }
        (items, Vec::new())
    };
    let Some(a) = &img.anchor else {
        let (items, lines) = draw(col_x, para_top, Layer::Front);
        return (items, lines, None);
    };
    // Reference area of positionH / positionV (§20.4.3.4 ST_RelFromH, §20.4.3.5
    // ST_RelFromV): (start, extent).
    let page_w = setup.width.to_pt();
    let page_h = setup.height.to_pt();
    let (ml, mr) = (setup.margin_left.to_pt(), setup.margin_right.to_pt());
    let (mt, mb) = (
        setup.margin_top.to_pt().abs(),
        setup.margin_bottom.to_pt().abs(),
    );
    let href = match a.h_relative.as_str() {
        "page" => (0.0, page_w),
        "leftMargin" | "insideMargin" => (0.0, ml),
        "rightMargin" | "outsideMargin" => (page_w - mr, mr),
        "margin" => (ml, page_w - ml - mr),
        _ => (col_x, page_w - ml - mr),
    };
    let vref = match a.v_relative.as_str() {
        "page" => (0.0, page_h),
        "topMargin" | "insideMargin" => (0.0, mt),
        "margin" => (mt, page_h - mt - mb),
        "bottomMargin" | "outsideMargin" => (page_h - mb, mb),
        _ => (para_top, 0.0),
    };
    // §20.4.2.1 / §20.4.2.2 align replaces the offset.
    let aligned = |al: &str, (start, ext): (f32, f32), size: f32| match al {
        "center" => start + (ext - size) / 2.0,
        "right" | "bottom" | "outside" => start + ext - size,
        _ => start,
    };
    let x = match &a.h_align {
        Some(al) => aligned(al, href, w),
        None if a.h_relative == "column" => href.0 + room.pushed + a.x.to_pt(),
        None => href.0 + a.x.to_pt(),
    };
    // An object text flows around stays between the side edges of the page (measured,
    // layout round 18: offsets from -120 to 480 pt; one without wrapping goes past them).
    let x = if a.wrap == Wrap::None {
        x
    } else {
        x.min(page_w - w).max(0.0)
    };
    let y = if let Some(al) = &a.v_align {
        aligned(al, vref, h)
    } else {
        let y = vref.0 + room.lifted(a, para_top, h);
        match room.top {
            Some(t) if a.wrap != Wrap::None && a.v_relative == "paragraph" => y.max(t),
            _ => y,
        }
    };
    let (mut items, lines) = draw(x, y, if a.behind { Layer::Back } else { Layer::Front });
    // §20.4.2.3 relativeHeight: the stacking order among floating objects.
    let z = a.relative_height.saturating_add(1);
    for i in &mut items {
        i.set_z(z);
    }
    let excl = wrap_area(a, (x, y), (w, h), room.modern);
    (items, lines, excl)
}

/// The area text keeps clear of around an object of anchor `a` at (`x`, `y`), `w` × `h`.
pub(crate) fn wrap_area(
    a: &bo_model::Anchor,
    (x, y): (f32, f32),
    (w, h): (f32, f32),
    modern: bool,
) -> Option<Excl> {
    let [dt, db, dl, dr] = a.dist.map(Emu::to_pt);
    // §20.4.2.6 effectExtent: square and top-and-bottom wrapping start from the box with
    // the room its effects take (measured, layout round 14 / r13-29: a text box with a
    // 1.5 pt outline and effectExtent r = 12 700 EMU puts the text beside it 1 pt + distR
    // right of its extent).
    let [el, et, er, eb] = a.effect.map(Emu::to_pt);
    match a.wrap {
        Wrap::None => None,
        // §20.4.2.19 wrapTopAndBottom: no text beside the picture.
        Wrap::TopAndBottom => Some(Excl::Band(y - et - dt, y + h + eb + db)),
        // §20.4.2.17 wrapSquare: the picture's box plus distT/B/L/R.
        Wrap::Square => Some(Excl::Side(SideZone {
            y0: y - et - dt,
            y1: y + h + eb + db,
            x0: x - el - dl,
            x1: x + w + er + dr,
            side: a.wrap_text,
            outline: None,
        })),
        // §20.4.2.20 wrapTight: text follows the edges of the wrap polygon
        // (§20.4.2.16, in 21 600ths of the extent) plus distL/R line by line. From
        // compatibility mode 15 on a line also keeps distT/B from the polygon (measured,
        // layout round 20: 7 polygons, the text beside a slope moves by distB times it);
        // before it they do not apply. The zone is the polygon's bounding box.
        Wrap::Tight | Wrap::Through => {
            let (dt, db) = if modern { (dt, db) } else { (0.0, 0.0) };
            let [px0, py0, px1, py1] = a
                .polygon
                .map_or([0.0, 0.0, 1.0, 1.0], |p| p.map(|v| v as f32 / 21_600.0));
            let outline = (a.polygon_points.len() >= 3).then(|| Outline {
                points: a
                    .polygon_points
                    .iter()
                    .map(|&(px, py)| (x + w * px as f32 / 21_600.0, y + h * py as f32 / 21_600.0))
                    .collect(),
                pad: (dl, dr),
                reach: (dt, db),
            });
            Some(Excl::Side(SideZone {
                y0: y + h * py0.min(py1) - dt,
                y1: y + h * py0.max(py1) + db,
                x0: x + w * px0.min(px1) - dl,
                x1: x + w * px0.max(px1) + dr,
                side: a.wrap_text,
                outline,
            }))
        }
    }
}

/// Revision of the run holding floating picture `img` in `p`: (author colour,
/// deleted).
fn float_revision(
    p: &Paragraph,
    img: &bo_model::Image,
    marks: &crate::MarkFilter,
) -> Option<(Color, bool)> {
    let r = p.runs.iter().find(|r| {
        r.content
            .iter()
            .any(|c| matches!(c, bo_model::RunContent::Image(i) if **i == *img))
    })?;
    let mark = r.props.del.as_ref().or(r.props.ins.as_ref())?;
    if marks.hide_ins_del || marks.hides(&mark.info.author) {
        return None;
    }
    match (&r.props.del, &r.props.ins) {
        (Some(d), _) => Some((crate::style::author_color(&d.info.author), true)),
        (None, Some(i)) => Some((crate::style::author_color(&i.info.author), false)),
        _ => None,
    }
}

/// Frame (and, for a deleted picture, cross) around a tracked floating picture.
fn float_frame(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    (color, deleted): (Color, bool),
    out: &mut Vec<PageItem>,
) {
    let mut seg = |x1: f32, y1: f32, x2: f32, y2: f32| {
        out.push(PageItem::Rule {
            x1,
            y1,
            x2,
            y2,
            width: 1.5,
            color,
            style: if deleted { "dashed" } else { "single" }.into(),
        });
    };
    seg(x, y, x + w, y);
    seg(x, y + h, x + w, y + h);
    seg(x, y, x, y + h);
    seg(x + w, y, x + w, y + h);
    if deleted {
        seg(x, y, x + w, y + h);
        seg(x, y + h, x + w, y);
    }
}

/// Area of a square/tight-wrapped picture on the page (points, distances included).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SideZone {
    pub y0: f32,
    pub y1: f32,
    pub x0: f32,
    pub x1: f32,
    pub side: WrapText,
    /// Tight wrap: the wrap polygon on the page (points) and `distL`/`distR`;
    /// lines are kept clear of the polygon's extent at their height only.
    pub outline: Option<Outline>,
}

/// Move the body of `page` down for §17.6.23 vAlign with `free` points left below it:
/// half for `center`, all for `bottom`; `both` spreads it over the gaps between the
/// paragraphs (lines and items below a paragraph's first line move with it).
fn align_body(page: &mut Page, v: bo_model::PageVAlign, free: f32) {
    use bo_model::PageVAlign;
    let shift_of: Box<dyn Fn(f32) -> f32> = match v {
        PageVAlign::Top => return,
        PageVAlign::Center => Box::new(move |_| free / 2.0),
        PageVAlign::Bottom => Box::new(move |_| free),
        PageVAlign::Both => {
            // Tops of the paragraphs, in page order.
            let mut tops: Vec<(Option<LineSource>, f32)> = Vec::new();
            for l in &page.lines {
                let src = match l.source {
                    LineSource::Body(_) => Some(l.source),
                    _ => None,
                };
                if src.is_none() || tops.last().map(|t| t.0) != Some(src) {
                    tops.push((src, l.top));
                }
            }
            let mut starts: Vec<f32> = tops.iter().map(|t| t.1).collect();
            starts.sort_by(f32::total_cmp);
            starts.dedup_by(|a, b| (*a - *b).abs() < 0.01);
            if starts.len() < 2 {
                return;
            }
            let step = free / (starts.len() - 1) as f32;
            Box::new(move |y| {
                let k = starts.iter().rposition(|&t| t <= y + 0.01).unwrap_or(0);
                step * k as f32
            })
        }
    };
    for l in &mut page.lines {
        let dy = shift_of(l.top);
        l.translate(0.0, dy);
    }
    for it in &mut page.items {
        let y = match it {
            PageItem::Rect { y, .. } | PageItem::Image { y, .. } | PageItem::Shape { y, .. } => *y,
            PageItem::Rule { y1, y2, .. } => y1.min(*y2),
        };
        it.translate(0.0, shift_of(y));
    }
}

/// A floating table on the page (points): its box and its distances from text
/// (§17.4.58 tblpPr), and whether it forbids overlap (§17.4.56 tblOverlap `never`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FloatTable {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    /// left, right, top, bottom distances from text.
    pub dist: [f32; 4],
    pub never: bool,
}

impl FloatTable {
    /// Whether a table box at (`x`, `y`) `w` × `h` with distances `d` comes closer to
    /// this one than both tables' distances allow.
    fn hits(&self, x: f32, y: f32, w: f32, h: f32, d: [f32; 4]) -> bool {
        const EPS: f32 = 0.01;
        x - d[0] < self.x1 + self.dist[1] - EPS
            && x + w + d[1] > self.x0 - self.dist[0] + EPS
            && y - d[2] < self.y1 + self.dist[3] - EPS
            && y + h + d[3] > self.y0 - self.dist[2] + EPS
    }
}

/// Moves a floating table at (`x`, `y`) `w` × `h` (distances `d`) clear of the tables
/// already on the page where either forbids overlap (§17.4.56 tblOverlap `never`), as
/// the reference word processor does (measured black-box in its PDF export,
/// docs/ui/REPORT.md "Dàn trang vòng 6"): beside the table it hits — the nearer side
/// that stays on the page, `rightFromText` + `leftFromText` away, never back the way it
/// came — else below it (`bottomFromText` + `topFromText`), keeping its x.
#[allow(clippy::too_many_arguments)]
pub(crate) fn clear_float_tables(
    tables: &[FloatTable],
    never: bool,
    mut x: f32,
    mut y: f32,
    w: f32,
    h: f32,
    d: [f32; 4],
    page_w: f32,
) -> (f32, f32) {
    // Direction of the last sideways move: -1 left, 1 right, 0 none since moving down.
    let mut dir = 0i8;
    for _ in 0..32 {
        let Some(o) = tables
            .iter()
            .find(|o| (never || o.never) && o.hits(x, y, w, h, d))
        else {
            break;
        };
        let on_page = |cx: f32| cx - d[0] >= -0.01 && cx + w + d[1] <= page_w + 0.01;
        let right = o.x1 + o.dist[1] + d[0];
        let left = o.x0 - o.dist[0] - d[1] - w;
        let side = [(right, 1i8), (left, -1i8)]
            .into_iter()
            .filter(|&(cx, s)| on_page(cx) && dir != -s)
            .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()));
        if let Some((cx, s)) = side {
            x = cx;
            dir = s;
        } else {
            y = o.y1 + o.dist[3] + d[2];
            dir = 0;
        }
    }
    (x, y)
}

/// Wrap polygon of a tight-wrapped picture (ECMA-376 Part 1, §20.4.2.16) with
/// the left / right distances from text (§20.4.2.20 `distL` `distR`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outline {
    pub points: std::sync::Arc<[(f32, f32)]>,
    pub pad: (f32, f32),
    /// Distances kept above and below it.
    pub reach: (f32, f32),
}

impl Outline {
    /// The same outline moved by `(-dx, -dy)`.
    pub(crate) fn offset(&self, dx: f32, dy: f32) -> Outline {
        Outline {
            points: self.points.iter().map(|&(x, y)| (x - dx, y - dy)).collect(),
            pad: self.pad,
            reach: self.reach,
        }
    }

    /// Horizontal extent `(left, right)` of the polygon between heights `y0`
    /// and `y1`, distances included; `None` when the polygon does not reach
    /// that band.
    pub(crate) fn extent(&self, y0: f32, y1: f32) -> Option<(f32, f32)> {
        let (y0, y1) = (y0 - self.reach.1, y1 + self.reach.0);
        let pts = &self.points;
        let n = pts.len();
        let mut lo = f32::INFINITY;
        let mut hi = f32::NEG_INFINITY;
        for i in 0..n {
            let (ax, ay) = pts[i];
            let (bx, by) = pts[(i + 1) % n];
            // The part of edge a→b inside the band.
            let (t0, t1) = if (by - ay).abs() < f32::EPSILON {
                if ay < y0 || ay > y1 {
                    continue;
                }
                (0.0, 1.0)
            } else {
                let ta = ((y0 - ay) / (by - ay)).clamp(0.0, 1.0);
                let tb = ((y1 - ay) / (by - ay)).clamp(0.0, 1.0);
                let (t0, t1) = (ta.min(tb), ta.max(tb));
                let ym = ay + (by - ay) * (t0 + t1) / 2.0;
                if ym < y0 - 0.001 || ym > y1 + 0.001 {
                    continue;
                }
                (t0, t1)
            };
            for t in [t0, t1] {
                let x = ax + (bx - ax) * t;
                lo = lo.min(x);
                hi = hi.max(x);
            }
        }
        (lo <= hi).then_some((lo - self.pad.0, hi + self.pad.1))
    }
}

/// Text exclusion of an anchored picture.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Excl {
    /// Lines skip this vertical range (top and bottom).
    Band(f32, f32),
    /// Lines flow beside this area.
    Side(SideZone),
}

enum Built {
    Para(Arc<ParaBlock>),
    Table(TableBox),
    Skip,
}

impl Flow {
    pub fn new(hf_heights: Vec<HfHeights>, sections: usize) -> Flow {
        Flow {
            pages: Vec::new(),
            setup: PageSetup::default(),
            section: 0,
            number: 0,
            cols: vec![(0.0, 100.0)],
            col: 0,
            top: 0.0,
            bottom: 0.0,
            y: 0.0,
            col_has_content: false,
            page_has_content: false,
            notes_on_page: Vec::new(),
            modern: true,
            note_cols: Vec::new(),
            col_notes: false,
            closed_low: 0.0,
            note_floor: 0.0,
            floors: Vec::new(),
            note_restart: false,
            foot_h: 0.0,
            foot_slack: 0.0,
            kept_slack: 0.0,
            chain_over: false,
            no_after: false,
            page_after: 0.0,
            mark_lines: Vec::new(),
            col_fresh: true,
            ties: Vec::new(),
            edges: Vec::new(),
            sep_h: NOTE_SEPARATOR,
            sep_rule: NOTE_SEPARATOR / 2.0,
            sep_before: 0.0,
            carry: Vec::new(),
            text_bottom: None,
            notice: None,
            excl: Vec::new(),
            sides: Vec::new(),
            back_floats: Vec::new(),
            back_restart: false,
            caught_line: None,
            sent_on: Vec::new(),
            left_page: None,
            placed_floats: Vec::new(),
            pinned_floats: Vec::new(),
            drop_lines: DropLines::default(),
            float_tables: Vec::new(),
            page_dx: 0.0,
            v_align: bo_model::PageVAlign::Top,
            foot_cache: HashMap::new(),
            prev: None,
            section_start: vec![None; sections],
            hf_heights,
            even_odd: false,
            title_page: false,
            col_break: false,
            id_base: 0,
            foot_order: Vec::new(),
            built: Vec::new(),
            cps: Vec::new(),
            resync_from: Vec::new(),
            moved: Vec::new(),
            old_moved: Vec::new(),
            written: vec![0; sections],
            old_foot_order: Vec::new(),
            changed_notes: Vec::new(),
            allow_renumber: false,
            resynced: None,
            beneath: false,
            separator: false,
            cols_top: 0.0,
            cols_low: 0.0,
            line_numbers: None,
            line_no: 0,
            number_cache: HashMap::new(),
            drop: None,
            vertical: None,
        }
    }

    /// The current state.
    fn checkpoint(&self, ctx: &Ctx<'_>) -> Checkpoint {
        let (lines, items) = self
            .pages
            .last()
            .map_or((0, 0), |p| (p.lines.len(), p.items.len()));
        Checkpoint {
            snap: Snap {
                setup: self.setup,
                section: self.section,
                cols: self.cols.clone(),
                col: self.col,
                top: self.top,
                bottom: self.bottom,
                y: self.y,
                col_has_content: self.col_has_content,
                page_has_content: self.page_has_content,
                notes_on_page: self.notes_on_page.clone(),
                note_cols: self.note_cols.clone(),
                col_notes: self.col_notes,
                closed_low: self.closed_low,
                note_floor: self.note_floor,
                foot_h: self.foot_h,
                foot_slack: self.foot_slack,
                kept_slack: self.kept_slack,
                chain_over: self.chain_over,
                page_after: self.page_after,
                carry: self.carry.clone(),
                note_widths: note_widths(&self.carry, &self.notes_on_page, &self.foot_cache),
                text_bottom: self.text_bottom,
                excl: self.excl.clone(),
                sides: self.sides.clone(),
                float_tables: self.float_tables.clone(),
                page_dx: self.page_dx,
                v_align: self.v_align,
                prev: self.prev.clone(),
                lists: ctx.lists.clone(),
                other_lists: ctx.other_lists.clone(),
                foot_keys: self.foot_order.len(),
                cols_top: self.cols_top,
                cols_low: self.cols_low,
                line_no: self.line_no,
                drop_lines: self.drop_lines.clone(),
                col_break: self.col_break,
                marks: self
                    .mark_lines
                    .iter()
                    .filter(|m| m.0 + 1 == self.pages.len())
                    .map(|m| m.1)
                    .collect(),
                col_fresh: self.col_fresh,
                ties: self.ties.clone(),
                edges: self.edges.clone(),
            },
            number: self.number,
            page: self.pages.len().saturating_sub(1),
            lines,
            items,
            next_id: ctx.next_id,
        }
    }

    /// Continue from `cp` (the caller has restored the pages up to `cp.page`).
    pub fn restore(&mut self, ctx: &mut Ctx<'_>, cp: &Checkpoint) {
        let s = &cp.snap;
        self.setup = s.setup;
        self.section = s.section;
        self.cols.clone_from(&s.cols);
        self.col = s.col;
        self.top = s.top;
        self.bottom = s.bottom;
        self.y = s.y;
        self.col_has_content = s.col_has_content;
        self.page_has_content = s.page_has_content;
        self.notes_on_page.clone_from(&s.notes_on_page);
        self.note_cols.clone_from(&s.note_cols);
        self.col_notes = s.col_notes;
        self.closed_low = s.closed_low;
        self.note_floor = s.note_floor;
        self.foot_h = s.foot_h;
        self.foot_slack = s.foot_slack;
        self.kept_slack = s.kept_slack;
        self.chain_over = s.chain_over;
        self.page_after = s.page_after;
        self.carry.clone_from(&s.carry);
        self.text_bottom = s.text_bottom;
        self.excl.clone_from(&s.excl);
        self.sides.clone_from(&s.sides);
        self.float_tables.clone_from(&s.float_tables);
        self.page_dx = s.page_dx;
        self.v_align = s.v_align;
        self.prev.clone_from(&s.prev);
        self.cols_top = s.cols_top;
        self.cols_low = s.cols_low;
        self.line_no = s.line_no;
        self.drop_lines.clone_from(&s.drop_lines);
        self.col_break = s.col_break;
        self.col_fresh = s.col_fresh;
        self.ties.clone_from(&s.ties);
        self.edges.clone_from(&s.edges);
        self.mark_lines.retain(|m| m.0 != cp.page);
        self.mark_lines
            .extend(s.marks.iter().map(|&i| (cp.page, i)));
        if let Some(sec) = ctx.doc.sections.get(s.section) {
            self.separator = sec.columns.separator;
            self.line_numbers = sec.line_numbers;
        }
        self.drop = None;
        self.number = cp.number;
        ctx.lists.clone_from(&s.lists);
        ctx.other_lists.clone_from(&s.other_lists);
        ctx.next_id = cp.next_id;
    }

    /// Record the checkpoint before block `k` of section `si`; returns `true` (and
    /// stops the flow) when it matches the previous layout's checkpoint there.
    fn boundary(&mut self, ctx: &Ctx<'_>, si: usize, k: usize, pending: bool) -> bool {
        if self.cps.get(si).is_none_or(|v| k >= v.len()) {
            return false;
        }
        if pending {
            self.cps[si][k] = None;
            if let Some(w) = self.written.get_mut(si) {
                *w = (*w).max(k + 1);
            }
            return false;
        }
        let new = self.checkpoint(ctx);
        if self.written.len() <= si {
            self.written.resize(si + 1, 0);
        }
        let eligible = self.resync_from.get(si).is_some_and(|&from| k >= from)
            && k >= self.written[si]
            && !self.changed_notes.iter().any(|&n| self.on_page(n));
        self.written[si] = self.written[si].max(k + 1);
        let slot = &mut self.cps[si][k];
        if eligible {
            if let Some(old) = slot.take() {
                let n = new.snap.foot_keys;
                let same = old.snap == new.snap
                    && !moved_since(&self.old_moved, si, &old)
                    && self.old_foot_order.get(..n) == Some(&self.foot_order[..n])
                    && (old.number == new.number || self.allow_renumber);
                if same {
                    *slot = Some(new.clone());
                    self.resynced = Some(Resync {
                        section: si,
                        block: k,
                        old,
                        new,
                    });
                    return true;
                }
            }
        }
        *slot = Some(new);
        false
    }

    fn col_x(&self) -> f32 {
        self.cols[self.col].0
    }

    fn col_w(&self) -> f32 {
        self.cols[self.col].1
    }

    fn push_page(&mut self) {
        let phys = self.vertical.map_or(self.setup, |v| v.0);
        self.pages.push(Page {
            width: phys.width.to_pt(),
            height: phys.height.to_pt(),
            lines: Vec::new(),
            items: Vec::new(),
            number: self.number,
            section: self.section,
            decor: crate::types::PageDecor::default(),
        });
        self.chain_over = true;
        self.col = 0;
        self.y = self.top;
        self.cols_top = self.top;
        self.cols_low = self.top;
        // §17.18.47 newPage: numbering starts again on each page.
        if let Some(ln) = self.line_numbers {
            if ln.restart == LineNumberRestart::NewPage {
                self.line_no = ln.start;
            }
        }
        self.col_has_content = false;
        self.col_fresh = true;
        self.ties.clear();
        self.edges.clear();
        self.page_has_content = false;
        self.col_break = false;
        self.col_notes = false;
        self.closed_low = 0.0;
        let index = self.pages.len().saturating_sub(1);
        self.note_floor = self.floor_of(index);
        self.open_note_area();
        self.excl.clear();
        self.sides.clear();
        self.seed_back_floats();
        self.float_tables.clear();
        self.page_after = self.prev.as_ref().map_or(0.0, |p| p.after);
        self.prev = None;
    }

    /// An empty footnote area, but for the notes continued from the previous page or column
    /// (ECMA-376 Part 1, §17.11.1 continuationSeparator).
    fn open_note_area(&mut self) {
        self.notes_on_page.clear();
        self.note_cols.clear();
        self.foot_h = 0.0;
        self.foot_slack = 0.0;
        self.kept_slack = 0.0;
        self.text_bottom = None;
        if !self.carry.is_empty() {
            self.note_cols.clone_from(&self.cols);
        }
        if self.per_column_notes() {
            self.foot_h = self.flowed_height(&self.carry.clone());
        } else if !self.carry.is_empty() {
            self.foot_h = self.sep_h;
            for &(key, from) in &self.carry {
                let (rem, first) = self.remaining(key, from);
                self.foot_h += rem;
                self.foot_slack = rem - first;
            }
        }
    }

    /// Height of note `key` from band `from` on, and of the lines that stay together there
    /// ([`note_head`]).
    fn remaining(&self, key: NoteKey, from: usize) -> (f32, f32) {
        let Some(st) = self.foot_cache.get(&key) else {
            return (0.0, 0.0);
        };
        let top = st.bands.get(from).map_or(st.h, |b| b.0);
        ((st.h - top).max(0.0), note_head(&st.bands, from))
    }

    /// Place the footnotes of the current page at its bottom. When the text took the
    /// space of the last note beyond its first line, the notes are placed below the
    /// text and what does not fit continues on the next page (ECMA-376 Part 1,
    /// §17.11.1 continuationSeparator; the continuation notice, §17.18.33
    /// `continuationNotice`, ends the part shown here).
    fn finish_page(&mut self) {
        self.flush_drops();
        self.close_columns();
        self.place_page_notes();
        self.align_page();
        self.turn_page();
    }

    /// Vertical alignment of the body on the page (ECMA-376 Part 1, §17.6.23 vAlign) and
    /// the mirrored margins of even pages, applied once the page's body is complete
    /// (before its header and footer are added), as the reference word processor does
    /// (measured in its PDF export, docs/ui/REPORT.md "Dàn trang vòng 6"): `center` /
    /// `bottom` move the whole body by half / all of the room left below its last line,
    /// `both` spreads that room evenly between its paragraphs.
    fn align_page(&mut self) {
        if self.vertical.is_some() {
            return;
        }
        let (top, bottom, v_align, dx) = (self.top, self.bottom, self.v_align, self.page_dx);
        if v_align != bo_model::PageVAlign::Top
            || (dx.abs() > 0.001
                && self
                    .pages
                    .last()
                    .is_some_and(|p| p.number.is_multiple_of(2)))
        {
            self.moved.push(Moved {
                page: self.pages.len().saturating_sub(1),
                from: 0,
                before: usize::MAX,
            });
        }
        let Some(page) = self.pages.last_mut() else {
            return;
        };
        if v_align != bo_model::PageVAlign::Top
            && !page
                .lines
                .iter()
                .any(|l| matches!(l.source, LineSource::Note { .. }))
        {
            let low = page
                .lines
                .iter()
                .map(|l| l.top + l.height)
                .fold(top, f32::max);
            let free = bottom - low;
            if free > 0.01 {
                align_body(page, v_align, free);
            }
        }
        if dx.abs() > 0.001 && page.number.is_multiple_of(2) {
            for l in &mut page.lines {
                l.translate(dx, 0.0);
            }
            for it in &mut page.items {
                it.translate(dx, 0.0);
            }
        }
    }

    /// Balance the columns of a section ended by a continuous section break on this page
    /// (ECMA-376 Part 1, §17.18.77 `continuous`): the reference word processor evens out
    /// the columns' heights there instead of filling the first column (measured
    /// black-box, docs/ui/REPORT.md Fidelity round 1). The section's lines on this page
    /// are poured again, in order, into columns of the smallest height that holds them;
    /// shading and borders move with their lines. Pages with tables or floating objects
    /// in the columns keep their layout.
    ///
    /// `before`: the section starting now (`usize::MAX` at the end of the document).
    fn balance_columns(&mut self, before: usize) {
        self.flush_drops();
        let n = self.cols.len();
        if n >= 2 && self.vertical.is_none() {
            if let Some(p) = self.pages.last() {
                let top = self.cols_top - EPS;
                let from = p.lines.iter().position(|l| l.top >= top);
                self.moved.push(Moved {
                    page: self.pages.len() - 1,
                    from: from.unwrap_or(p.lines.len()),
                    before,
                });
            }
        }
        if n < 2
            || self.vertical.is_some()
            || std::mem::take(&mut self.col_break)
            || self.keeps_column_notes()
        {
            return;
        }
        let top = self.cols_top;
        let cols = self.cols.clone();
        let page_idx = self.pages.len().saturating_sub(1);
        let marks = &self.mark_lines;
        let edges = &self.edges;
        let Some(page) = self.pages.last_mut() else {
            return;
        };
        let col_of = |x: f32| cols.iter().rposition(|&(cx, _)| x >= cx - 1.0).unwrap_or(0);
        // Lines of this section's columns: (line index, column).
        let mut mine: Vec<(usize, usize)> = Vec::new();
        for (i, l) in page.lines.iter().enumerate() {
            if l.top < top - EPS || l.rotation.is_some() || marks.contains(&(page_idx, i)) {
                continue;
            }
            if l.source == LineSource::RowEnd {
                return;
            }
            let x = l
                .fragments
                .iter()
                .map(|f| f.x)
                .fold(f32::MAX, f32::min)
                .min(l.carets.first().map_or(f32::MAX, |c| c.1));
            let c = if x < f32::MAX {
                col_of(x)
            } else {
                mine.last().map_or(0, |m| m.1)
            };
            mine.push((i, c));
        }
        let in_region = |y: f32| y >= top - EPS;
        if page.items.iter().any(|it| {
            matches!(it, PageItem::Image { y, .. } | PageItem::Shape { y, .. } if in_region(*y))
        }) {
            return;
        }
        if mine.len() < 2 {
            return;
        }
        mine.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then(page.lines[a.0].top.total_cmp(&page.lines[b.0].top))
        });
        let start = |i: usize| {
            edges.iter().find_map(|e| match *e {
                Edge::Start { line, gap, top } if line == i => Some((gap, top)),
                _ => None,
            })
        };
        let end = |i: usize| {
            let after = edges.iter().find_map(|e| match *e {
                Edge::End { line, after } if line == i => Some(after),
                _ => None,
            });
            after.unwrap_or(0.0)
        };
        // Units: (line, its column, space above it within its column, height).
        let mut units: Vec<(usize, usize, f32, f32)> = Vec::new();
        let mut prev: Option<(usize, f32)> = None;
        for &(i, c) in &mine {
            let l = &page.lines[i];
            let gap = match prev {
                Some((pc, bottom)) if pc == c => (l.top - bottom).max(0.0),
                Some(_) => start(i).map_or(0.0, |s| s.0),
                None => 0.0,
            };
            units.push((i, c, gap, l.height));
            prev = Some((c, l.top + l.height));
        }
        let lead = mine
            .first()
            .map_or(0.0, |m| (page.lines[m.0].top - top).max(0.0));
        // Lines that stay with the one after them (§17.3.1.14 keepNext, §17.3.1.15 keepLines,
        // §17.3.1.44 widowControl) do so in balanced columns too: the columns get the
        // smallest height that holds the lines so (measured black-box, docs/ui/REPORT.md
        // "Dàn trang vòng 3", office-16, and round 17: 4 + heading + 4 + 4 lines in two
        // columns give 7 + 6, kept paragraphs of 4 + 5 + 4 lines give 9 + 4).
        let groups: Vec<std::ops::Range<usize>> = {
            let mut out = Vec::new();
            let mut from = 0;
            for (k, &(i, ..)) in units.iter().enumerate() {
                if k + 1 == units.len() || !self.ties.contains(&i) {
                    out.push(from..k + 1);
                    from = k + 1;
                }
            }
            out
        };
        let slack = if self.modern { -0.05 } else { 0.05 };
        let fill = |limit: f32| -> Option<Vec<(usize, f32)>> {
            let mut out: Vec<(usize, f32)> = Vec::with_capacity(units.len());
            let (mut col, mut y) = (0usize, 0.0f32);
            for g in &groups {
                let inner: f32 = units[g.clone()].iter().map(|u| u.2 + u.3).sum();
                let first_gap = units[g.start].2;
                let h = inner - first_gap;
                let mut from = if g.start == 0 { lead } else { y + first_gap };
                if from + h > limit + slack {
                    // Its space before counts at the top of the next column too, as far as it
                    // exceeds the space after above.
                    col += 1;
                    from = start(units[g.start].0).map_or(0.0, |s| s.1);
                    if g.start == 0 || col >= n || from + h > limit + slack {
                        return None;
                    }
                }
                y = from;
                for (k, &(_, _, gap, line)) in units[g.clone()].iter().enumerate() {
                    if k > 0 {
                        y += gap;
                    }
                    out.push((col, y));
                    y += line;
                }
            }
            Some(out)
        };
        // The columns start as high as their share of the text, the last space after
        // included, and grow by the average height of a line until all of it fits, its last
        // space after not counted; from compatibility mode 15 on by less, and text exactly as
        // high as they are does not fit (measured, layout round 20: 577 of 597 sections of
        // two and three columns in mode 14, 533 of 592 in mode 15, where the step is not known exactly).
        let last_after = end(units[units.len() - 1].0);
        let total: f32 = lead + units.iter().map(|u| u.2 + u.3).sum::<f32>() + last_after;
        let step = (total / units.len() as f32 * if self.modern { 0.75 } else { 1.0 }).max(0.5);
        let room = self.bottom - self.foot_h - top;
        let mut limit = total / n as f32;
        let plan = loop {
            if let Some(p) = fill(limit.min(room)) {
                break p;
            }
            if limit >= room {
                return;
            }
            limit += step;
        };
        let ends: Vec<f32> = units.iter().map(|u| end(u.0)).collect();
        // Move the lines, and the shading / border items beside them.
        let mut moves: Vec<(f32, f32, f32, f32, usize, f32, f32)> = Vec::new();
        for (&(i, c, _, _), &(nc, ny)) in units.iter().zip(&plan) {
            let l = &mut page.lines[i];
            let dx = cols[nc].0 - cols[c].0;
            let dy = top + ny - l.top;
            moves.push((
                l.top,
                l.top + l.height,
                cols[c].0,
                cols[c].0 + cols[c].1,
                c,
                dx,
                dy,
            ));
            if dx.abs() > EPS || dy.abs() > EPS {
                l.translate(dx, dy);
            }
        }
        for it in &mut page.items {
            let (x, y) = match it {
                PageItem::Rect { x, y, .. } => (*x, *y),
                PageItem::Rule { x1, y1, .. } => (*x1, *y1),
                _ => continue,
            };
            if !in_region(y) {
                continue;
            }
            if let Some(m) = moves
                .iter()
                .find(|m| y >= m.0 - EPS && y < m.1 - EPS && x >= m.2 - 1.0 && x <= m.3 + 1.0)
            {
                it.translate(m.5, m.6);
            }
        }
        let low = plan
            .iter()
            .zip(&units)
            .map(|(&(_, ny), u)| top + ny + u.3)
            .fold(top, f32::max);
        self.cols_low = low;
        // The next section starts below the space after of the paragraph every column ends
        // with, before mode 15 not further down than the columns were made; its space before
        // is less by the last space after (measured, layout round 20).
        let mut below = plan
            .iter()
            .zip(&units)
            .zip(&ends)
            .map(|((&(_, ny), u), after)| top + ny + u.3 + after)
            .fold(low, f32::max);
        if !self.modern {
            below = below.min(top + limit).max(low);
        }
        // Spacing taken back between paragraphs of one style (§17.3.1.9).
        let dropped = self.prev.as_ref().filter(|p| p.contextual);
        self.y = below + dropped.map_or(0.0, |p| p.after);
    }

    /// Balance columns of unequal widths (ECMA-376 Part 1, §17.6.3 `col/@w`) before a
    /// continuous section break: lines cannot move between columns of other widths, so
    /// the section — when it began on this page and holds only paragraphs — is laid out
    /// again with the columns' bottom raised to the lowest height that still holds it
    /// on this page (the reference word processor's balanced columns, measured
    /// black-box, docs/ui/REPORT.md "Dàn trang vòng 2").
    fn balance_unequal_columns(
        &mut self,
        ctx: &mut Ctx<'_>,
        si: usize,
        start: &Checkpoint,
    ) -> Result<(), LayoutError> {
        let doc = ctx.doc;
        let (Some(sec), Some(next)) = (doc.sections.get(si), doc.sections.get(si + 1)) else {
            return Ok(());
        };
        let continuous = next.break_type == SectionBreak::Continuous
            && next.page.width == sec.page.width
            && next.page.height == sec.page.height
            && next.text_direction == sec.text_direction;
        let n = self.cols.len();
        let unequal = self.cols.iter().any(|c| (c.1 - self.cols[0].1).abs() > EPS);
        if !continuous
            || !unequal
            || n < 2
            || self.vertical.is_some()
            || self.col_break
            || self.drop.is_some()
            || self.pages.len() != start.page + 1
            || self.notes_on_page != start.snap.notes_on_page
            || self.keeps_column_notes()
            || !sec.blocks.iter().all(|b| matches!(b, Block::Paragraph(_)))
        {
            return Ok(());
        }
        // A document's first section starts before its first page exists.
        let top = start.snap.cols_top.max(self.top);
        let tallest = self.pages.last().map_or(0.0, |p| {
            p.lines[start.lines.min(p.lines.len())..]
                .iter()
                .fold(0.0f32, |m, l| m.max(l.height))
        });
        let full = self.bottom;
        let used = self.cols_low - top;
        // The lowest column bottom that keeps the section on this page (bisection to
        // half a point; the columns' widths make the line count depend on it).
        let (mut lo, mut hi) = (tallest, used);
        while hi - lo > 0.5 {
            let mid = f32::midpoint(lo, hi);
            self.rewind(ctx, start);
            self.bottom = top + mid;
            self.place_section_paragraphs(ctx, si)?;
            if self.pages.len() == start.page + 1 {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        self.rewind(ctx, start);
        self.bottom = if hi < used - EPS { top + hi } else { full };
        let mark = self.place_section_paragraphs(ctx, si)?;
        self.bottom = full;
        // The empty paragraph carrying the section break does not lower the columns
        // (measured black-box: the next section follows the lowest text line).
        if let (Some(m), Some(page)) = (mark, self.pages.last()) {
            if self.pages.len() == start.page + 1 {
                self.cols_low = page.lines[start.lines.min(m)..m]
                    .iter()
                    .filter(|l| l.top >= top - EPS)
                    .map(|l| l.top + l.height)
                    .fold(top, f32::max);
            }
        }
        // As after moving lines ([`Flow::balance_columns`]): the next section starts
        // below the lowest column, the last paragraph's space after kept below it.
        self.y = self.cols_low + self.prev.as_ref().map_or(0.0, |p| p.after);
        // Balanced already: the section break leaves the columns as they are.
        self.col_break = true;
        // The trial layouts recorded no reusable checkpoints in this section.
        if let Some(v) = self.cps.get_mut(si) {
            for c in v.iter_mut() {
                *c = None;
            }
        }
        Ok(())
    }

    /// A picture placed above the top of its paragraph whose wrap area overlaps lines
    /// already on the page: the reference word processor wraps the text above the anchor
    /// around it too (r13-16: a text box anchored three paragraphs down beside the first
    /// lines). Its area is kept for the page and the page is laid out again (once per
    /// picture, or when it moved by more than a point). `spaced`: the end of the space after
    /// that belongs to the line above ([`Flow::catches_line_above`]).
    fn note_back_float(&mut self, key: (u32, usize), e: &Excl, spaced: Option<f32>) {
        let y0 = excl_top(e);
        let y1 = match e {
            Excl::Band(_, b) => *b,
            Excl::Side(z) => z.y1,
        };
        if y0 >= self.y - 0.5 {
            return;
        }
        let page = self.pages.len().saturating_sub(1);
        let overlaps = self.pages.last().and_then(|p| {
            p.lines.iter().position(|l| {
                matches!(l.source, LineSource::Body(_))
                    && l.top < y1.min(self.y)
                    && l.top + l.height > y0
            })
        });
        self.caught_line = overlaps;
        let e = if overlaps.is_some() {
            e.clone()
        } else if let Some(caught) = spaced.and_then(|end| self.catches_line_above(e, end)) {
            caught
        } else {
            return;
        };
        self.back_floats.push((page, key, e));
        self.back_restart = true;
    }

    /// The area `e` of an object of the paragraph about to be placed, reaching up to the last
    /// line above when it starts in the space after that line, which ends at `end`: before
    /// compatibility mode 15 that space belongs to the line (measured, layout round 19;
    /// rectangular areas).
    fn catches_line_above(&self, e: &Excl, end: f32) -> Option<Excl> {
        let line = self
            .pages
            .last()?
            .lines
            .iter()
            .rev()
            .find(|l| matches!(l.source, LineSource::Body(_)))?;
        let bottom = line.top + line.height;
        let from = excl_top(e);
        if from < bottom - EPS || from >= end - EPS {
            return None;
        }
        let y0 = line.top + 0.2;
        match e {
            Excl::Band(_, y1) => Some(Excl::Band(y0, *y1)),
            Excl::Side(z) if z.outline.is_none() => Some(Excl::Side(SideZone { y0, ..z.clone() })),
            Excl::Side(_) => None,
        }
    }

    /// Whether an object stands beside a line of the current column from `y0` to `y1`.
    fn beside_object(&self, y0: f32, y1: f32) -> bool {
        let (x0, x1) = (self.col_x(), self.col_x() + self.col_w());
        self.sides
            .iter()
            .any(|z| z.y1 > y0 + EPS && z.y0 < y1 - EPS && z.x1 > x0 && z.x0 < x1)
    }

    /// Whether text from here on in this column meets an object it flows around.
    fn objects_ahead(&self) -> bool {
        self.beside_object(self.y, f32::MAX)
    }

    /// The wrap areas of pictures placed above their paragraphs on the current page.
    fn seed_back_floats(&mut self) {
        let page = self.pages.len().saturating_sub(1);
        let mut seen: Vec<(u32, usize)> = Vec::new();
        for (p, k, e) in self.back_floats.iter().rev() {
            if *p != page || seen.contains(k) {
                continue;
            }
            seen.push(*k);
            match e {
                Excl::Band(a, b) => self.excl.push((*a, *b)),
                Excl::Side(z) => self.sides.push(z.clone()),
            }
        }
    }

    /// Back to `start` on its page (pages and content placed since are dropped).
    fn rewind(&mut self, ctx: &mut Ctx<'_>, start: &Checkpoint) {
        self.pages.truncate(start.page + 1);
        if let Some(page) = self.pages.last_mut() {
            page.lines.truncate(start.lines);
            page.items.truncate(start.items);
        }
        self.mark_lines
            .retain(|&(pg, i)| pg < start.page || (pg == start.page && i < start.lines));
        // Their stacks go too: they are made, and listed, again when the notes are placed.
        let kept = start.snap.foot_keys.min(self.foot_order.len());
        for key in self.foot_order.drain(kept..) {
            self.foot_cache.remove(&key);
        }
        self.floors.retain(|(p, _)| *p <= start.page);
        self.moved
            .retain(|m| m.page < start.page || (m.page == start.page && m.from < start.lines));
        self.restore(ctx, start);
    }

    /// Place the paragraphs of section `si` from its start (see
    /// [`Flow::balance_unequal_columns`]). Returns the page's line count before the
    /// section's last paragraph when that paragraph is empty (it only carries the
    /// section break).
    fn place_section_paragraphs(
        &mut self,
        ctx: &mut Ctx<'_>,
        si: usize,
    ) -> Result<Option<usize>, LayoutError> {
        let doc = ctx.doc;
        let Some(sec) = doc.sections.get(si) else {
            return Ok(None);
        };
        let mut mark = None;
        self.no_after = false;
        for (k, b) in sec.blocks.iter().enumerate() {
            let (built, base) = self.build(ctx, si, k, b)?;
            self.id_base = base;
            if let (Built::Para(pb), Block::Paragraph(p)) = (&built, b) {
                if k + 1 == sec.blocks.len() && p.plain_text().is_empty() {
                    mark = self.pages.last().map(|pg| pg.lines.len());
                }
                self.place_para(ctx, pb, &Keep::default(), Some(p), false)?;
            }
        }
        Ok(mark)
    }

    /// Whether the empty paragraph `pb` holding a section break does not fit below the text
    /// of its column.
    fn overruns(&self, pb: &ParaBlock) -> bool {
        self.col_has_content
            && !pb.page_break_before
            && self.y + pb.space_before + pb.height() > self.bottom - self.foot_h
    }

    /// Place the empty paragraph that only carries a section break before a continuous
    /// section (ECMA-376 Part 1, §17.6.17 sectPr in pPr, §17.6.22 type continuous): the
    /// reference word processor gives it no height and no spacing — the next section's
    /// first line follows the previous text line with the spacing between those two
    /// paragraphs (measured black-box, docs/ui/REPORT.md "Dàn trang vòng 3", cal-32:
    /// one → one, one → two and two → one columns, with and without space after).
    fn place_section_mark(
        &mut self,
        ctx: &mut Ctx<'_>,
        pb: &ParaBlock,
        src: Option<&Paragraph>,
    ) -> Result<(), LayoutError> {
        let mut mark = pb.clone();
        mark.space_before = 0.0;
        mark.space_after = 0.0;
        mark.page_break_before = false;
        mark.deco = None;
        for l in &mut mark.lines {
            l.h = 0.0;
            l.text_h = 0.0;
        }
        let prev = self.prev.clone();
        let y = self.y;
        let from = (
            self.pages.len(),
            self.pages.last().map_or(0, |p| p.lines.len()),
        );
        self.place_para(ctx, &mark, &Keep::default(), src, false)?;
        if self.pages.len() == from.0 {
            let to = self.pages.last().map_or(0, |p| p.lines.len());
            let pg = from.0.saturating_sub(1);
            self.mark_lines.extend((from.1..to).map(|i| (pg, i)));
        }
        // The spacing between the paragraphs around the mark collapses as if it were not there.
        self.y = self.y.max(y);
        self.prev = prev;
        Ok(())
    }

    /// Separator lines between the current columns (ECMA-376 Part 1, §17.6.4
    /// `w:sep`), as tall as the longest column on this page.
    fn close_columns(&mut self) {
        // The columns run down through the notes under them.
        if self.keeps_column_notes() {
            self.cols_low = self.cols_low.max(self.bottom);
        }
        if self.separator && self.cols.len() > 1 && self.cols_low > self.cols_top + EPS {
            let (y1, y2) = (self.cols_top, self.cols_low);
            let xs: Vec<f32> = self
                .cols
                .windows(2)
                .map(|w| (w[0].0 + w[0].1 + w[1].0) / 2.0)
                .collect();
            if let Some(page) = self.pages.last_mut() {
                for x in xs {
                    page.items.push(PageItem::Rule {
                        x1: x,
                        y1,
                        x2: x,
                        y2,
                        width: 0.5,
                        color: Color::BLACK,
                        style: "single".into(),
                    });
                }
            }
        }
        self.cols_top = self.cols_low.max(self.y);
    }

    /// Turn the page of a vertical section (§17.6.20 textDirection) from its
    /// swapped axes to the physical page.
    fn turn_page(&mut self) {
        let Some((_, r)) = self.vertical else {
            return;
        };
        let Some(page) = self.pages.last_mut() else {
            return;
        };
        for l in &mut page.lines {
            if l.rotation.is_none() {
                l.rotation = Some(r);
            }
            l.cell = None;
        }
        for it in &mut page.items {
            crate::blocks::rotate_item(it, &r);
        }
    }

    fn place_page_notes(&mut self) {
        if self.notes_on_page.is_empty() && self.carry.is_empty() {
            return;
        }
        if self.per_column_notes() {
            self.place_flowed_notes();
            return;
        }
        let under_columns = self.notes_under_columns();
        let (x, full_w) = if under_columns {
            (self.col_x(), self.col_w())
        } else {
            (self.cols[0].0, self.text_width())
        };
        let mut y = self.bottom - self.foot_h;
        let Some(page) = self.pages.last_mut() else {
            return;
        };
        let text = self.text_bottom;
        let split = text.is_some_and(|t| t > y + EPS);
        if split {
            y = text.unwrap_or(y);
        } else if self.beneath {
            // §17.11.21 pos beneathText: below the last text line of the page.
            if let Some(t) = text {
                y = y.min(t);
            }
        }
        let notice_h = self.notice.as_ref().map_or(0.0, |n| n.h);
        let limit = self.bottom - if split { notice_h } else { 0.0 };
        let rule = self.sep_rule;
        let sep = |page: &mut Page, y: f32, w: f32| {
            page.items.push(PageItem::Rule {
                x1: x,
                y1: y + rule,
                x2: x + w,
                y2: y + rule,
                width: 0.5,
                color: Color::BLACK,
                style: "single".into(),
            });
        };
        // §17.11.1 continuationSeparator spans the text width; §17.11.23 separator.
        let short = full_w.min(144.0);
        let sep_w = if self.carry.is_empty() { short } else { full_w };
        let sep_y = y;
        let mut placed: Vec<Band> = Vec::new();
        y += self.sep_h;
        let entries: Vec<(NoteKey, usize)> = self
            .carry
            .iter()
            .copied()
            .chain(self.notes_on_page.iter().map(|k| (*k, 0)))
            .collect();
        let mut carry: Vec<(NoteKey, usize)> = Vec::new();
        let mut placed_any = false;
        for (key, from) in entries {
            if !carry.is_empty() {
                carry.push((key, from));
                continue;
            }
            let Some(st) = self.foot_cache.get(&key) else {
                continue;
            };
            let top0 = st.bands.get(from).map_or(st.h, |b| b.0);
            // §17.3.1.44 widowControl holds in notes too: neither the first nor the last
            // line of a paragraph is parted from its neighbour.
            let cut = (from..st.bands.len())
                .filter(|_| split)
                .find(|&i| {
                    let (top, band) = &st.bands[i];
                    (placed_any || i > from) && y + top - top0 + band.h > limit + EPS
                })
                .map(|i| {
                    let mut at = i;
                    while at > from && note_tied(&st.bands, at) {
                        at -= 1;
                    }
                    if at == from && !placed_any {
                        i
                    } else {
                        at
                    }
                });
            carry.extend(cut.map(|i| (key, i)));
            let end = cut.unwrap_or(st.bands.len());
            for (top, band) in &st.bands[from.min(end)..end] {
                let by = y + top - top0;
                let mut b = band.translated(x, by);
                b.set_other();
                placed.push(b);
                placed_any = true;
            }
            if carry.is_empty() {
                y += st.h - top0;
            } else if let Some(&(_, i)) = carry.first() {
                y += st.bands.get(i).map_or(0.0, |b| b.0) - top0;
            }
        }
        // Notes under their column stand on its bottom when lines went on to the next column
        // (measured, layout round 18); those of a page keep their place under the text.
        let drop = if split && !carry.is_empty() && under_columns {
            (limit - y).max(0.0)
        } else {
            0.0
        };
        y += drop;
        sep(page, sep_y + drop, sep_w);
        for b in placed {
            let b = if drop > 0.0 {
                b.translated(0.0, drop)
            } else {
                b
            };
            page.lines.extend(b.lines);
            page.items.extend(b.items);
        }
        if !carry.is_empty() {
            if let Some(n) = &self.notice {
                for (top, band) in &n.bands {
                    let mut b = band.translated(x, y + top);
                    b.set_other();
                    page.lines.extend(b.lines);
                    page.items.extend(b.items);
                }
            }
        }
        self.carry = carry;
    }

    /// The page's notes in their order: those continued from the previous page (from
    /// their band), then those referenced on it.
    fn page_note_seq(&self) -> Vec<(NoteKey, usize)> {
        self.carry
            .iter()
            .copied()
            .chain(self.notes_on_page.iter().map(|k| (*k, 0)))
            .collect()
    }

    /// Line heights of each note of `seq` from its first band on.
    fn note_lines(&self, seq: &[(NoteKey, usize)]) -> Vec<Vec<f32>> {
        seq.iter()
            .map(|&(key, from)| {
                self.foot_cache.get(&key).map_or_else(Vec::new, |st| {
                    let n = st.bands.len();
                    (from..n)
                        .map(|i| {
                            let next = st.bands.get(i + 1).map_or(st.h, |b| b.0);
                            (next - st.bands[i].0).max(0.0)
                        })
                        .collect()
                })
            })
            .collect()
    }

    /// Height of a multi-column page's footnote area holding `seq` (separator included,
    /// at least the page's floor; see [`plan_notes`]).
    fn flowed_height(&self, seq: &[(NoteKey, usize)]) -> f32 {
        let lines = self.note_lines(seq);
        let h = if lines.iter().all(Vec::is_empty) {
            0.0
        } else {
            self.sep_h + balanced_notes_height(&lines, self.note_columns().len().max(1))
        };
        h.max(self.note_floor)
    }

    /// Footnote area of a multi-column page with the notes of `extra` added.
    fn flowed_area(&mut self, ctx: &mut Ctx<'_>, extra: &[NoteKey]) -> Result<f32, LayoutError> {
        let mut seq = self.page_note_seq();
        for key in extra {
            if key.0 || seq.iter().any(|(k, _)| k == key) {
                continue;
            }
            self.note_stack(ctx, *key)?;
            seq.push((*key, 0));
        }
        Ok(self.flowed_height(&seq))
    }

    fn floor_of(&self, page: usize) -> f32 {
        self.floors
            .iter()
            .rev()
            .find(|(p, _)| *p == page)
            .map_or(0.0, |f| f.1)
    }

    /// Footnotes of a multi-column page flowed through its columns (see [`plan_notes`]);
    /// what does not fit continues on the next page.
    fn place_flowed_notes(&mut self) {
        let seq = self.page_note_seq();
        let lines = self.note_lines(&seq);
        let cols = self.note_columns().to_vec();
        let ncols = cols.len().max(1);
        let cap = (self.foot_h - self.sep_h).max(0.0);
        let Some((pieces, overflow, _)) = plan_notes(&lines, ncols, cap, false) else {
            return;
        };
        let continued = !self.carry.is_empty();
        let (rule, sep_h, bottom, foot_h) = (self.sep_rule, self.sep_h, self.bottom, self.foot_h);
        let Some(page) = self.pages.last_mut() else {
            return;
        };
        let y0 = bottom - foot_h;
        let (x0, w0) = cols[0];
        // §17.11.23 separator (§17.11.1 continuationSeparator: the column width), in the
        // first column only.
        page.items.push(PageItem::Rule {
            x1: x0,
            y1: y0 + rule,
            x2: x0 + if continued { w0 } else { w0.min(144.0) },
            y2: y0 + rule,
            width: 0.5,
            color: Color::BLACK,
            style: "single".into(),
        });
        let top = y0 + sep_h;
        for p in &pieces {
            let (key, start) = seq[p.note];
            let Some(st) = self.foot_cache.get(&key) else {
                continue;
            };
            let x = cols.get(p.col).map_or(x0, |c| c.0);
            let first = start + p.from;
            let top0 = st.bands.get(first).map_or(st.h, |b| b.0);
            for (t, band) in st.bands.iter().take(start + p.to).skip(first) {
                let mut b = band.translated(x, top + p.y + t - top0);
                b.set_other();
                page.lines.extend(b.lines);
                page.items.extend(b.items);
            }
        }
        self.carry = match overflow {
            Some((ni, line)) => {
                let mut c = vec![(seq[ni].0, seq[ni].1 + line)];
                c.extend(seq.iter().skip(ni + 1).copied());
                c
            }
            None => Vec::new(),
        };
    }

    fn new_page(&mut self) {
        self.finish_page();
        self.number += 1;
        self.push_page();
        self.page_area();
    }

    fn next_column(&mut self) {
        if self.col + 1 < self.cols.len() {
            // The page's footnote area stays under every column.
            if self.per_column_notes() {
                self.closed_low = self.closed_low.max(self.y);
            }
            let own = self.notes_under_columns();
            if own {
                self.flush_drops();
                self.col_notes = self.keeps_column_notes();
                self.place_page_notes();
            }
            self.col += 1;
            if own {
                self.open_note_area();
            }
            // Columns of a section starting on this page begin below the previous one.
            self.y = self.cols_top;
            self.col_has_content = false;
            self.col_fresh = true;
            self.prev = None;
        } else {
            self.new_page();
        }
    }

    /// The column is empty but starts below the top of the page, under an earlier section
    /// (§17.18.77 `continuous`).
    fn short_column(&self) -> bool {
        self.col_fresh && self.cols_top > self.top + EPS
    }

    /// Whether what does not fit here finds more room further on.
    fn room_ahead(&self) -> bool {
        self.col_has_content || self.short_column()
    }

    /// Go to where content that does not fit here may fit. The other columns of a section
    /// that starts below another one are as short as an empty one: such content opens the
    /// next page, not the next column (measured black-box, layout round 17: 70 sections of
    /// two and three columns under 28–34 of a page's 35 lines).
    fn next_room(&mut self) {
        if self.short_column() {
            self.new_page();
        } else {
            self.next_column();
        }
    }

    /// Height added to the footnote area by placing content that references `notes`,
    /// and the footnote slack after it (see [`Flow::foot_slack`]).
    fn notes_need(
        &mut self,
        ctx: &mut Ctx<'_>,
        notes: &[NoteKey],
    ) -> Result<(f32, f32), LayoutError> {
        if self.per_column_notes() {
            let area = self.flowed_area(ctx, notes)?;
            return Ok(((area - self.foot_h).max(0.0), 0.0));
        }
        let mut add = 0.0;
        let mut slack = self.foot_slack;
        let mut first_head = None;
        let mut seen: Vec<NoteKey> = Vec::new();
        for key in notes {
            if key.0 || self.on_page(*key) || seen.contains(key) {
                continue;
            }
            seen.push(*key);
            let h = self.note_stack(ctx, *key)?;
            add += h;
            let head = self.remaining(*key, 0).1;
            slack = h - head;
            first_head.get_or_insert(head);
        }
        if let (Some(head), false) = (first_head, ctx.doc.modern_layout()) {
            slack = add - head;
        }
        if add > 0.0 && self.foot_h <= 0.0 {
            add += self.sep_h;
        }
        Ok((add, slack))
    }

    /// As [`Flow::notes_need`], with the slack left to the content after the last of `notes`
    /// ([`Flow::later_slack`]).
    fn kept_notes(
        &mut self,
        ctx: &mut Ctx<'_>,
        notes: &[NoteKey],
    ) -> Result<(f32, f32), LayoutError> {
        let (add, _) = self.notes_need(ctx, notes)?;
        let last = notes.iter().rev().find(|k| !k.0 && !self.on_page(**k));
        let slack = match last {
            Some(_) if self.per_column_notes() => 0.0,
            Some(key) => {
                let h = self.note_stack(ctx, *key)?;
                self.later_slack(h, self.remaining(*key, 0).1)
            }
            None => self.foot_slack,
        };
        Ok((add, slack))
    }

    /// The room the footnotes `keys` of a chain of kept paragraphs and those of the lines
    /// `head` it ends with take together, and the part of the last one that may go on on the
    /// next page: a note of `head`, with `partial` one of the paragraphs before too.
    fn chain_notes(
        &mut self,
        ctx: &mut Ctx<'_>,
        keys: &[NoteKey],
        head: &[NoteKey],
        partial: bool,
    ) -> Result<(f32, f32), LayoutError> {
        let (add, _) = self.notes_need(ctx, &[keys, head].concat())?;
        let new = |k: &NoteKey| !k.0 && !self.on_page(*k) && !keys.contains(k);
        let slack = if head.iter().any(new) {
            self.notes_need(ctx, head)?.1
        } else if partial {
            self.notes_need(ctx, keys)?.1
        } else {
            self.kept_notes(ctx, keys)?.1
        };
        Ok((add, slack))
    }

    /// The note is already in this page's footnote area.
    fn on_page(&self, key: NoteKey) -> bool {
        self.notes_on_page.contains(&key) || self.carry.iter().any(|c| c.0 == key)
    }

    /// Footnotes flow through the columns at their width (see [`plan_notes`]).
    fn per_column_notes(&self) -> bool {
        self.modern
            && (self.cols.len() > 1 || self.note_cols.len() > 1)
            && !self.beneath
            && self.vertical.is_none()
    }

    /// The columns the page's footnotes flow through: those of the section its first note
    /// is in, also for the notes of the sections after it (measured, layout round 18: 27
    /// pairs of sections of one to three columns).
    fn note_columns(&self) -> &[(f32, f32)] {
        if self.note_cols.is_empty() {
            &self.cols
        } else {
            &self.note_cols
        }
    }

    /// Before compatibility mode 15 every column has its notes under itself, with a
    /// separator of its own; what does not fit continues under the next column (measured,
    /// layout round 18).
    fn notes_under_columns(&self) -> bool {
        !self.modern && self.cols.len() > 1 && !self.beneath && self.vertical.is_none()
    }

    /// Whether the current page has notes placed under its columns.
    fn keeps_column_notes(&self) -> bool {
        self.notes_under_columns()
            && (self.col_notes || !self.notes_on_page.is_empty() || !self.carry.is_empty())
    }

    /// Width between the margins.
    fn text_width(&self) -> f32 {
        (self.setup.width.to_pt()
            - self.setup.margin_left.to_pt()
            - self.setup.margin_right.to_pt())
        .max(36.0)
    }

    /// Width the current page's notes are broken at.
    fn note_width(&self) -> f32 {
        if self.notes_under_columns() || (self.per_column_notes() && self.note_cols.is_empty()) {
            self.col_w().max(36.0)
        } else if self.per_column_notes() {
            // Columns of different widths: the one the note is in, as before.
            let c = self
                .note_cols
                .get(self.col)
                .filter(|_| self.note_cols == self.cols);
            c.or(self.note_cols.first()).map_or(36.0, |c| c.1).max(36.0)
        } else {
            self.text_width()
        }
    }

    /// Whether a note broken at `width` can stand on the current page as it is.
    fn fits_notes(&self, width: f32) -> bool {
        let same = |w: f32| (w.max(36.0) - width).abs() < EPS;
        if self.per_column_notes() {
            self.note_columns().iter().any(|c| same(c.1))
        } else {
            same(self.note_width())
        }
    }

    fn note_stack(&mut self, ctx: &mut Ctx<'_>, key: NoteKey) -> Result<f32, LayoutError> {
        let known = self.foot_cache.get(&key).map(|s| (s.h, s.width));
        if let Some((h, w)) = known {
            if self.on_page(key) || self.fits_notes(w) {
                return Ok(h);
            }
        } else {
            self.foot_order.push(key);
        }
        let width = self.note_width();
        let blocks = if key.0 {
            ctx.doc.endnotes.get(&key.1)
        } else {
            ctx.doc.footnotes.get(&key.1)
        };
        let mark = ctx.notes.get(&key).cloned();
        let mut st = match blocks {
            Some(b) => stack_note(ctx, key, b, width, mark.as_deref())?,
            None => Stack::default(),
        };
        st.width = width;
        let h = st.h;
        self.foot_cache.insert(key, st);
        Ok(h)
    }

    fn register_notes(&mut self, ctx: &mut Ctx<'_>, notes: &[NoteKey]) -> Result<(), LayoutError> {
        if self.note_cols.is_empty() && notes.iter().any(|k| !k.0) {
            self.note_cols.clone_from(&self.cols);
        }
        if self.per_column_notes() {
            let mut added = false;
            for key in notes {
                if key.0 || self.on_page(*key) {
                    continue;
                }
                self.note_stack(ctx, *key)?;
                self.notes_on_page.push(*key);
                added = true;
            }
            if added {
                self.foot_h = self.flowed_area(ctx, &[])?;
                self.foot_slack = 0.0;
                // The grown area runs under text of the finished columns: the page is laid
                // out again with that area (see `Flow::run`).
                if self.closed_low > self.bottom - self.foot_h + EPS
                    && self.foot_h > self.note_floor + EPS
                {
                    let page = self.pages.len().saturating_sub(1);
                    self.floors.push((page, self.foot_h));
                    self.note_restart = true;
                }
            }
            return Ok(());
        }
        for key in notes {
            if key.0 || self.on_page(*key) {
                continue;
            }
            let h = self.note_stack(ctx, *key)?;
            if self.foot_h <= 0.0 {
                self.foot_h += self.sep_h;
            }
            self.foot_h += h;
            self.foot_slack = self.later_slack(h, self.remaining(*key, 0).1);
            self.notes_on_page.push(*key);
        }
        Ok(())
    }

    fn skip_excl(&self, mut y: f32, h: f32) -> f32 {
        for _ in 0..16 {
            let mut moved = false;
            for &(a, b) in &self.excl {
                if y < b - EPS && y + h > a + EPS {
                    y = b;
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        y
    }

    /// Where a line `h` high at the current position starts beside the wrapped objects of
    /// earlier paragraphs on the page, from the column's left edge; `lead` as for
    /// [`Flow::zones_here`].
    fn pushed_start(&self, h: f32, lead: f32) -> f32 {
        let page = self.pages.len().saturating_sub(1);
        // Objects of this paragraph already have their area when they catch lines above.
        let own = |z: &SideZone| {
            self.back_floats.iter().any(|(p, k, e)| {
                *p == page && k.0 == self.id_base && matches!(e, Excl::Side(s) if s == z)
            })
        };
        let cx = self.col_x();
        let mut zones: Vec<(f32, f32)> = self
            .sides
            .iter()
            .filter(|z| z.y0 < self.y + h - EPS && z.y1 > self.y - lead + EPS && !own(z))
            .map(|z| (z.x0 - cx, z.x1 - cx))
            .collect();
        zones.sort_by(|a, b| a.0.total_cmp(&b.0));
        zones.iter().fold(0.0, |x, &(left, right)| {
            if left - x < MIN_SEGMENT && right > x {
                right
            } else {
                x
            }
        })
    }

    /// Whether the picture of anchor `a`, from `at` to `below` the top of its paragraph `pb`,
    /// leaves no room under it for the lines the paragraph starts with, `lead` its extra space
    /// before: §20.4.2.19
    /// wrapTopAndBottom over the first line. The picture then goes to the next page with its
    /// text. Its distance from the text above may push the last line there under it as well
    /// (measured, layout round 18: 600 places).
    fn pushes_text_off(
        &self,
        pb: &ParaBlock,
        a: &bo_model::Anchor,
        (at, below): (f32, f32),
        lead: f32,
    ) -> bool {
        let origin = self.y - lead;
        let above = at - a.dist[0].to_pt() - a.effect[1].to_pt();
        if a.wrap != bo_model::Wrap::TopAndBottom
            || pb.lines.first().is_none_or(|l| above >= lead + l.h)
        {
            return false;
        }
        let top = origin + below + a.dist[1].to_pt() + a.effect[3].to_pt() + lead;
        let caught = |l: &&Line| {
            matches!(l.source, LineSource::Body(_))
                && l.top < origin - EPS
                && l.top + l.height > origin + above + EPS
        };
        let over: f32 = match self.pages.last() {
            Some(p) if above < -0.5 => p.lines.iter().filter(caught).map(|l| l.height).sum(),
            _ => 0.0,
        };
        let head = kept_head(pb, false) + over;
        head + below <= self.full_height() && !self.fits(top, head, 0.0, self.foot_slack)
    }

    /// Emit a band at (current column x, `y`).
    fn put(&mut self, ctx: &mut Ctx<'_>, band: &Band, y: f32) -> Result<(), LayoutError> {
        self.register_notes(ctx, &band.notes)?;
        let b = band.translated_ids(self.col_x(), y, self.id_base);
        if let Some(t) = b
            .lines
            .iter()
            .filter(|l| matches!(l.source, LineSource::Body(_)))
            .map(|l| l.top + l.height)
            .reduce(f32::max)
        {
            // The spacing below the last line may lie in the notes: see `fit_count`.
            let t = if ctx.doc.modern_layout() {
                t
            } else {
                t.min(y + band.text_h)
            };
            self.text_bottom = Some(self.text_bottom.map_or(t, |x| x.max(t)));
        }
        if let Some(page) = self.pages.last_mut() {
            page.lines.extend(b.lines);
            page.items.extend(b.items);
        }
        self.y = y + band.h;
        self.cols_low = self.cols_low.max(self.y);
        self.col_has_content = true;
        self.col_fresh = false;
        self.page_has_content = true;
        Ok(())
    }

    /// Number body line `line` just placed at `y` (ECMA-376 Part 1, §17.6.8
    /// lnNumType): every counted line advances the number, multiples of
    /// `countBy` are drawn right-aligned `distance` left of the column.
    fn number_line(&mut self, ctx: &mut Ctx<'_>, line: &Band, y: f32) -> Result<(), LayoutError> {
        let Some(ln) = self.line_numbers else {
            return Ok(());
        };
        let Some(base) = line
            .lines
            .iter()
            .find(|l| matches!(l.source, LineSource::Body(_)))
            .map(|l| l.baseline)
        else {
            return Ok(());
        };
        self.line_no += 1;
        let n = self.line_no;
        if !n.is_multiple_of(u32::from(ln.count_by.max(1))) {
            return Ok(());
        }
        let band = if let Some(b) = self.number_cache.get(&n) {
            b.clone()
        } else {
            let b = number_band(ctx, n)?;
            self.number_cache.insert(n, b.clone());
            b
        };
        let Some(first) = band.lines.first() else {
            return Ok(());
        };
        let right = first
            .fragments
            .iter()
            .map(|f| f.x + f.width)
            .fold(0.0f32, f32::max);
        let gap = ln.distance.map_or(LINE_NUMBER_GAP, Twips::to_pt);
        let dx = self.col_x() - gap - right;
        let dy = y + base - first.baseline;
        let b = band.translated(dx, dy);
        if let Some(page) = self.pages.last_mut() {
            page.lines.extend(b.lines);
            page.items.extend(b.items);
        }
        Ok(())
    }

    /// Write the drop cap lines waiting for the end of the page's text.
    fn flush_drops(&mut self) {
        let lines = std::mem::take(&mut self.drop_lines).0;
        if let Some(page) = self.pages.last_mut() {
            page.lines.extend(lines);
        }
    }

    /// Place a waiting drop cap beside paragraph `pb` starting at the current
    /// position (ECMA-376 Part 1, §17.3.1.11 framePr): its own line from the paragraph's
    /// top, at least `lines` lines of `pb` tall; `drop` (and `margin` anchored to the
    /// text) keeps those lines `hSpace` clear of it, `margin` puts it in the left margin.
    fn place_drop(&mut self, d: &PendingDrop, pb: &ParaBlock) {
        let Some(first) = pb.lines.first() else {
            return;
        };
        let lh = first.h.max(1.0);
        let n = f32::from(d.frame.lines.max(1));
        let gap = d.frame.h_space.to_pt().max(0.0);
        // A margin drop cap anchored to the text stands at the text's edge like a dropped one.
        let dropped = d.frame.drop_cap == DropCap::Drop || d.frame.text_anchor;
        let x = if dropped {
            self.col_x()
        } else {
            self.col_x() - d.width - gap
        };
        // The letter's own line (its exact spacing, its §17.3.2.24 position) starts at the
        // frame top, the top of the paragraph it drops into (measured in the reference
        // export: gen-14 T / B / V with lowered letters, layout-01 N / T of a natural
        // height) — not on the lines-th baseline.
        let dy = self.y;
        let b = d.band.translated_ids(x, dy, d.base);
        self.drop_lines.0.extend(b.lines);
        if let Some(page) = self.pages.last_mut() {
            page.items.extend(b.items);
        }
        self.page_has_content = true;
        if dropped {
            let cx = self.col_x();
            self.sides.push(SideZone {
                y0: self.y,
                // A letter taller than its lines lines (no exact spacing) keeps the text
                // beside it down to its own line's bottom.
                y1: self.y + (n * lh).max(d.band.h) - 0.5,
                x0: cx - 1.0,
                x1: cx + d.width + gap,
                side: WrapText::Right,
                outline: None,
            });
        }
    }

    /// Whether the extra spacing of the last line must stay out of a footnote area on this
    /// page (see [`Flow::fit_count`]).
    fn keeps_clear_of_notes(&self, ctx: &Ctx<'_>) -> bool {
        self.foot_h > 0.0 && ctx.doc.modern_layout()
    }

    /// Content `h` tall fits at `y` with `notes_add` more footnote height, of which
    /// `slack` may continue on the next page.
    fn fits(&self, y: f32, h: f32, notes_add: f32, slack: f32) -> bool {
        y + h <= self.bottom - self.foot_h - notes_add + slack + EPS
    }

    /// Place an unsplittable band, moving to the next column/page when needed.
    fn place_band(&mut self, ctx: &mut Ctx<'_>, band: &Band) -> Result<(), LayoutError> {
        loop {
            let (add, slack) = self.notes_need(ctx, &band.notes)?;
            let y = self.skip_excl(self.y, band.h);
            if self.fits(y, band.h, add, slack) || !self.room_ahead() {
                self.put(ctx, band, y)?;
                break;
            }
            self.next_room();
        }
        match band.brk {
            Brk::Page => self.new_page(),
            Brk::Column => {
                self.col_break = true;
                self.next_column();
            }
            Brk::None => {}
        }
        Ok(())
    }

    /// The wrapped pictures beside a paragraph that starts at the current position. Its extra
    /// space before, `lead`, belongs to its first line: what stands only beside that space
    /// stands beside the line (measured, layout round 19: 112 places; rectangular areas).
    fn zones_here(&self, lead: f32) -> Vec<WrapZone> {
        let (top, cx) = (self.y, self.col_x());
        let mut zones: Vec<WrapZone> = self
            .sides
            .iter()
            .filter(|z| z.y1 > top || z.outline.is_none() && z.y1 > top - lead + EPS)
            .map(|z| WrapZone {
                top: z.y0 - top,
                bottom: (z.y1 - top).max(0.2),
                left: z.x0 - cx,
                right: z.x1 - cx,
                side: z.side,
                outline: z.outline.as_ref().map(|o| o.offset(cx, top)),
            })
            .collect();
        if !zones.is_empty() {
            // The lines go around the objects where these leave them.
            let bands = self.excl.iter().filter(|b| b.1 > top);
            zones.extend(bands.map(|&(a, b)| WrapZone::band(a - top, b - top)));
        }
        zones
    }

    /// How many of `lines` fit from the current position; `after`: the space after the last of
    /// them. `tied`: whether a line stays with the one after it.
    fn fit_count(
        &mut self,
        ctx: &mut Ctx<'_>,
        lines: &[Band],
        after: f32,
        tied: impl Fn(usize) -> bool,
    ) -> Result<usize, LayoutError> {
        let mut y = self.y;
        let mut foot = self.foot_h;
        let mut slack = self.foot_slack;
        // Lines that stay together (§17.3.1.14, §17.3.1.15, §17.3.1.44) share the slack of a
        // note one of them refers to (measured, 1320 places per mode).
        let mut held = self.kept_slack;
        let mut seen: Vec<NoteKey> = self.notes_on_page.clone();
        seen.extend(self.carry.iter().map(|c| c.0));
        let flowed = self.per_column_notes();
        let mut extra: Vec<NoteKey> = Vec::new();
        let modern = ctx.doc.modern_layout();
        for (i, l) in lines.iter().enumerate() {
            // The line holding a note's reference may leave the note's rest to the next
            // page; the lines after it only when the note could not fit on one page. Of
            // several notes of one line, the last must start on the page; before
            // compatibility mode 15 only the first (measured, layout round 17: notes of
            // 3 + 3, 1 + 6 and 6 + 1 lines).
            if i > 0 && !tied(i - 1) {
                held = 0.0;
            }
            let mut here = slack.max(held);
            let mut earlier = None;
            for key in &l.notes {
                if flowed && !key.0 && !seen.contains(key) {
                    seen.push(*key);
                    extra.push(*key);
                    foot = self.flowed_area(ctx, &extra)?;
                    here = 0.0;
                } else if !key.0 && !seen.contains(key) {
                    if foot <= 0.0 {
                        foot += self.sep_h;
                    }
                    let h = self.note_stack(ctx, *key)?;
                    foot += h;
                    let first = self.remaining(*key, 0).1;
                    here = match earlier {
                        Some(e) if !modern => e + h,
                        _ => h - first,
                    };
                    earlier = Some(here);
                    slack = self.later_slack(h, first);
                    held = here;
                    seen.push(*key);
                }
            }
            let own = if i + 1 == lines.len() { after } else { 0.0 };
            // Before compatibility mode 15 the space after belongs to the last line.
            let ly = self.skip_excl(y, l.text_h + if modern { 0.0 } else { own });
            // The extra space a multiple of single spacing adds below the text may pass the
            // bottom margin (only the text must fit), but not into a footnote area on the
            // page: measured black-box, docs/ui/REPORT.md "Dàn trang vòng 3" (cal-31:
            // Calibri 11 pt at 1.15 / 1.5 lines, with and without footnotes); before
            // compatibility mode 15 it may (layout round 17, two files of 125 and 134 lines).
            // Nor may the space after the paragraph, in older modes too where its last line
            // refers to the note (28 series of 100 places measured, layout round 20).
            let mut need = if foot > 0.0 && modern { l.h } else { l.text_h };
            if foot > 0.0 && !self.no_after && (modern || earlier.is_some()) {
                need += own;
            }
            if ly + need > self.bottom - foot + here + EPS {
                return Ok(i);
            }
            y = ly + l.h;
            if l.brk != Brk::None {
                return Ok(i + 1);
            }
        }
        Ok(lines.len())
    }

    /// Part of a footnote `h` tall (first band `first`) that body lines placed after its
    /// reference may push to the next page. The reference word processor keeps a note
    /// that fits on a page whole with its reference and moves the following body lines
    /// to the next page instead (measured black-box, notes-05: 24-paragraph note); only
    /// a note too tall for that continues on the next page (§17.11.1
    /// continuationSeparator).
    fn later_slack(&self, h: f32, first: f32) -> f32 {
        if h + self.sep_h + 2.0 * first < self.full_height() {
            0.0
        } else {
            h - first
        }
    }

    fn full_height(&self) -> f32 {
        self.bottom - self.top
    }

    /// Place a paragraph applying spacing, keep and widow rules
    /// (ECMA-376 Part 1, §17.3.1.14 keepNext, §17.3.1.15 keepLines, §17.3.1.44 widowControl).
    /// `keep`: the room it needs with the blocks kept with it ([`Flow::chain_need`]).
    fn place_para(
        &mut self,
        ctx: &mut Ctx<'_>,
        pb: &ParaBlock,
        keep: &Keep,
        src: Option<&Paragraph>,
        joined_below: bool,
    ) -> Result<(), LayoutError> {
        let modern = ctx.doc.modern_layout();
        // Before compatibility mode 15 the space before stays after a page break of the
        // paragraph's own, less the space after above it (measured, layout round 19).
        let mut kept_after = None;
        if pb.page_break_before && self.page_has_content {
            if !modern {
                kept_after = Some(self.prev.as_ref().map_or(0.0, |p| p.after));
            }
            self.new_page();
        }
        // §17.3.1.24: a paragraph sharing its box with the one above and / or below.
        let open = self
            .prev
            .as_ref()
            .and_then(|p| p.group.clone())
            .filter(|g| pb.deco.as_ref().is_some_and(|d| g.deco.groups_with(d)));
        let joined_above = open.is_some();
        let grouped =
            (joined_above || joined_below).then(|| regroup(pb, joined_above, joined_below));
        let pb = grouped.as_ref().unwrap_or(pb);
        let mut before = pb.space_before;
        // The part of the space before that exceeds the space after above. It belongs to the
        // first line; objects are placed from its top (measured, layout round 19).
        let mut lead = 0.0;
        let mut edge = (0.0, 0.0);
        if let Some(p) = &self.prev {
            let mut after = p.after;
            if p.style == pb.style {
                // §17.3.1.9 contextualSpacing: no spacing between paragraphs of the same style.
                if pb.contextual {
                    before = 0.0;
                }
                if p.contextual {
                    after = 0.0;
                }
            }
            // As `collapse_spacing` leaves between the two in one column.
            let more = (before - p.after).max(0.0);
            edge = (after + more, more);
            if self.col_has_content {
                lead = (before - p.after).max(0.0);
                before = collapse_spacing(&mut self.y, p.after, after, before);
            }
        } else if self.col_has_content {
            lead = before;
        }
        // Space before is dropped at the top of a page or column, except at the start of a
        // section's first page (the document start, a new-page section break): measured
        // black-box in the reference word processor (docs/ui/REPORT.md, Fidelity round 1) —
        // natural, hard and (from compatibility mode 15 on) §17.3.1.23 pageBreakBefore page
        // breaks all drop it.
        let section_top = !self.page_has_content
            && self.col == 0
            && self.section_start.get(self.section).copied().flatten()
                == self.pages.len().checked_sub(1);
        if self.col_has_content {
            self.y += before;
        } else if section_top {
            // The previous section's last space after, spent on its page, still counts
            // against this space before (cal-36: after 6 / before 12 pt leaves 6 pt; after
            // 12 / before 12 leaves none).
            lead = (before - self.page_after).max(0.0);
            self.y += lead;
        } else if let Some(after) = kept_after {
            lead = (before - after).max(0.0);
            self.y += lead;
        }
        let total = pb.height();
        let full = self.full_height();
        let whole = pb.keep_lines || pb.keep_next && !splits(pb);
        let left = self.bottom - self.foot_h + self.foot_slack - self.y;
        let (need, noted) = keep.needs(left);
        let clear = self.keeps_clear_of_notes(ctx);
        // Its space after keeps clear of the notes as well ([`Flow::fit_count`]).
        let spare = if self.no_after || pb.keep_next {
            0.0
        } else {
            pb.space_after
        };
        let need = need.or_else(|| {
            let end = if clear { spare } else { 0.0 };
            (whole && total <= full).then(|| total - loose_end(&pb.lines, clear) + end)
        });
        // §17.3.1.15 keepLines: with its footnotes, the last of which may be parted, wherever
        // its reference is (measured, 300 places per mode).
        let with = if whole && pb.lines.iter().any(|l| !l.notes.is_empty()) {
            let (add, slack) = self.notes_need(ctx, &note_keys(&pb.lines))?;
            (total + add - slack <= full).then_some((add, slack))
        } else {
            None
        };
        let above_slack = self.foot_slack.max(self.kept_slack);
        let over = |h: f32| !self.fits(self.y, h, 0.0, above_slack);
        let end = total + if modern { spare } else { 0.0 };
        let parted = with.is_some_and(|(add, slack)| !self.fits(self.y, end, add, slack));
        // On a page filled by the chain alone the notes do not move it (one page measured,
        // which even sends the whole note on: docs/ui/REPORT.md, left as it is).
        let notes = !self.chain_over && (noted.is_some_and(|h| h <= full && over(h)) || parted);
        if self.room_ahead() && (need.is_some_and(over) || notes) {
            self.next_room();
            lead = 0.0;
        }

        // A wrapped picture placed relative to the paragraph that would run below the
        // bottom margin is lifted to end there, unless it then stands beside the first line:
        // that takes its paragraph to the next page (measured black-box in the reference
        // word processor, gen-16: an 81 pt square-wrapped picture 1 pt too low moves its
        // paragraph; docs/ui/REPORT.md "Dàn trang vòng 6", "vòng 18"). Before compatibility
        // mode 15 it stays, inside the page.
        let room = FloatRoom {
            top: modern.then_some(self.top),
            bottom: Some(if modern {
                self.bottom - self.foot_h
            } else {
                self.setup.height.to_pt()
            }),
            pushed: 0.0,
            modern,
        };
        if self.room_ahead() && !pb.page_break_before {
            let full = self.full_height();
            // One that has its place on this page from the pass before stays there.
            let page = self.pages.len().saturating_sub(1);
            let placed = |fi: usize| {
                let key = (self.id_base, fi);
                self.pinned_floats
                    .iter()
                    .any(|(p, k, _)| *p == page && *k == key)
            };
            let overflows = pb.floats.iter().enumerate().any(|(fi, f)| {
                f.img
                    .anchor
                    .as_ref()
                    .filter(|_| !placed(fi))
                    .is_some_and(|a| {
                        let h = f.img.height.to_pt();
                        let at = room.lifted(a, self.y - lead, h);
                        let below = at + h;
                        let first = lead + pb.lines.first().map_or(0.0, |l| l.text_h);
                        let beside = at - a.dist[0].to_pt() - a.effect[1].to_pt() < first - EPS;
                        a.v_relative == "paragraph"
                            && a.v_align.is_none()
                            && !a.behind
                            && a.wrap != bo_model::Wrap::None
                            && below <= full
                            && (modern && beside && at + 0.01 < a.y.to_pt()
                                || self.pushes_text_off(pb, a, (at, below), lead))
                    })
            });
            // Objects go to the next page with the lines their paragraph starts with.
            let head = kept_head(pb, false);
            let moves = !pb.floats.is_empty()
                && head <= full
                && !self.fits(self.y, head, 0.0, self.foot_slack);
            if overflows || moves {
                self.next_room();
                lead = 0.0;
            }
        }
        if !self.sent_on.is_empty() && self.room_ahead() {
            let page = self.pages.len().saturating_sub(1);
            let here = |k: &(u32, usize)| k.0 == self.id_base && k.1 < pb.floats.len();
            if self.sent_on.iter().any(|(p, k)| *p == page && here(k)) {
                self.next_room();
                lead = 0.0;
            }
        }
        if let Some(d) = self.drop.take() {
            self.place_drop(&d, pb);
        }
        // Anchored pictures are positioned relative to the top of the paragraph, its extra space
        // before included.
        let origin = self.y - lead;
        let mut float_items = Vec::new();
        let mut float_lines = Vec::new();
        let first_h = pb.lines.first().map_or(0.0, |l| l.h);
        let room = FloatRoom {
            pushed: if modern {
                0.0
            } else {
                self.pushed_start(first_h, lead)
            },
            ..room
        };
        for (fi, img) in pb.floats.iter().enumerate() {
            let key = (self.id_base, fi);
            let page = self.pages.len().saturating_sub(1);
            // Laid out again for a picture above its paragraph: every picture of the page
            // keeps the place it took in the first pass (the reference does not move them
            // with the text the wrap pushed down — r13-16), but for those the text does not
            // flow around: they go with their paragraph (measured, layout round 19).
            let pinned = self
                .pinned_floats
                .iter()
                .find(|(p, k, _)| *p == page && *k == key)
                .filter(|_| {
                    let a = img.img.anchor.as_ref();
                    a.is_some_and(|a| a.wrap != Wrap::None)
                })
                .map(|&(_, _, y)| y);
            let top = pinned.unwrap_or(origin);
            let (items, lines, excl) = float_item(img, &self.setup, self.col_x(), top, room);
            self.placed_floats.push((page, key, top));
            let left = |(p, k, _): &(usize, (u32, usize), Excl)| *p < page && *k == key;
            if let Some(from) = self.back_floats.iter().find(|b| left(b)).map(|b| b.0) {
                self.back_floats.retain(|b| !left(b));
                self.sent_on.push((from, key));
                self.left_page = Some(from);
                self.back_restart = true;
            }
            if pinned.is_none() {
                if let Some(e) = &excl {
                    self.note_back_float(key, e, (!modern).then_some(origin));
                }
            }
            // A tracked floating picture (inserted / deleted, or both sides of a move
            // §17.13.5.22 moveFrom / §17.13.5.25 moveTo) is framed in markup.
            if ctx.view == crate::RevisionView::Markup {
                if let (Some(rev), Some(PageItem::Image { x, y, w, h, .. })) = (
                    src.and_then(|p| float_revision(p, &img.img, &ctx.marks)),
                    // Round 19: the picture itself is its last image (effect images come first).
                    items
                        .iter()
                        .rev()
                        .find(|i| matches!(i, PageItem::Image { .. })),
                ) {
                    float_frame(*x, *y, *w, *h, rev, &mut float_items);
                }
            }
            float_items.extend(items.into_iter().map(|mut i| {
                if let Some(s) = i.source_mut() {
                    s.rebase(self.id_base);
                }
                i
            }));
            float_lines.extend(lines.into_iter().map(|mut l| {
                l.source.rebase(self.id_base);
                l
            }));
            match excl {
                Some(Excl::Band(a, b)) => self.excl.push((a, b)),
                Some(Excl::Side(z)) => {
                    // Too narrow on the allowed side(s) for text: behave as top and bottom.
                    let room_l = z.x0 - self.col_x();
                    let room_r = self.col_x() + self.col_w() - z.x1;
                    let room = match z.side {
                        WrapText::Left => room_l,
                        WrapText::Right => room_r,
                        WrapText::BothSides | WrapText::Largest => room_l.max(room_r),
                    };
                    if room < MIN_SEGMENT {
                        self.excl.push((z.y0, z.y1));
                    } else {
                        self.sides.push(z);
                    }
                }
                None => {}
            }
        }
        if let Some(page) = self.pages.last_mut() {
            page.items.extend(float_items);
            page.lines.extend(float_lines);
        }
        // The first line goes below a top-and-bottom object with its extra space before, also
        // where the top of a page dropped that space.
        let at_top = !self.col_has_content && lead <= 0.0;
        let space = if at_top { pb.space_before } else { lead };
        if let Some(first) = pb.lines.first().filter(|_| space > 0.0) {
            let y = self.skip_excl(origin, lead + first.text_h);
            if y > origin + EPS {
                self.y = y + space;
            }
        }
        // Lines beside square/tight-wrapped pictures are laid out again around them.
        let mut around: Vec<WrapZone> = Vec::new();
        let rewrapped;
        let pb = match src {
            Some(p)
                if self.sides.iter().any(|z| z.y1 > self.y - lead)
                    || (self.col_w() - pb.width).abs() > 0.01 =>
            {
                let mut zones = self.zones_here(lead);
                let mut again = rewrap_para(ctx, p, pb, self.col_w(), &zones)?;
                if !modern && reach_last_line(&mut zones, &again) {
                    again = rewrap_para(ctx, p, pb, self.col_w(), &zones)?;
                }
                rewrapped = if joined_above || joined_below {
                    regroup(&again, joined_above, joined_below)
                } else {
                    again
                };
                around = zones;
                &rewrapped
            }
            _ => pb,
        };

        let first = pb;
        let wrapped = self.sides.iter().any(|z| z.y1 > self.y - lead);
        // Laid out again when it continues in a column of another width.
        let mut owned: Option<ParaBlock> = None;
        // Placed parts of the paragraph: (top, bottom, width) from its first line's top.
        let mut parts: Vec<(f32, f32, f32)> = Vec::new();
        let mut part_w = self.col_w();
        let mut n = pb.lines.len();
        let mut i = 0;
        let mut segments: Vec<(usize, f32, f32, f32)> = Vec::new(); // (page, col x, y0, y1)
        let mut ends_on_break = false;
        while i < n {
            // Wrap zones above the line placed next (a drop cap of an earlier section on the
            // page) do not stop the re-wrap.
            let clear = self.sides.iter().all(|z| z.y1 <= self.y + 0.01);
            if (self.col_w() - part_w).abs() > 0.01 && clear {
                if let Some(p) = src {
                    let cur = owned.as_ref().unwrap_or(first);
                    let from: f32 = cur.lines[..i].iter().map(|b| b.h).sum();
                    if i > 0 {
                        let start = parts.last().map_or(0.0, |q| q.1);
                        parts.push((start, from, part_w));
                    }
                    part_w = self.col_w();
                    if let Some(again) =
                        rewrap_across_columns(ctx, p, cur, &parts, from, part_w, i)?
                    {
                        n = again.lines.len();
                        owned = Some(again);
                    }
                }
            }
            let pb = owned.as_ref().unwrap_or(first);
            // Before compatibility mode 15 the space after belongs to the last line.
            let tail = if modern { 0.0 } else { pb.space_after };
            let fit = self.fit_count(ctx, &pb.lines[i..], pb.space_after, |j| {
                let j = i + j;
                pb.keep_lines || pb.widow_control && (j == 0 || j + 2 == n)
            })?;
            let remaining = n - i;
            let mut take = fit.min(remaining);
            let breaks_inside = pb.lines[i..i + take].iter().any(|l| l.brk != Brk::None);
            // §17.3.1.14: the paragraph ends here but the block it is kept with does not
            // fit: the last lines widow control keeps together go with that block.
            if let Some((after, below)) = keep
                .after
                .as_ref()
                .filter(|_| take == remaining && !breaks_inside)
            {
                let rest: f32 = pb.lines[i..].iter().map(|l| l.h).sum();
                let tail = 1 + usize::from(pb.widow_control);
                // The footnotes take their room first (measured, 432 places of 1 to 3 note
                // lines).
                let own = note_keys(&pb.lines[i..]);
                let last = pb.lines[n - tail.min(n)..].iter();
                let ends = last.flat_map(|l| &l.notes).any(|k| !k.0);
                let (add, slack) = self.chain_notes(ctx, &own, below, ends)?;
                if splits(pb) && remaining > tail && !self.fits(self.y, rest + after, add, slack) {
                    take = remaining - tail;
                }
            }
            // Before compatibility mode 15 the space after the paragraph belongs to its last
            // line beside an object: both must fit (measured, layout round 19).
            if !modern && take == remaining && !breaks_inside && pb.space_after > 0.0 {
                let rest: f32 = pb.lines[i..].iter().map(|l| l.h).sum();
                let last = pb.lines.last().map_or(0.0, |l| l.h);
                let end = self.y + rest;
                if self.beside_object(end - last, end + pb.space_after)
                    && !self.fits(self.y, rest + pb.space_after, 0.0, self.foot_slack)
                {
                    take -= 1;
                }
            }
            if take < remaining && !breaks_inside {
                // From compatibility mode 15 on the last line of a page or column that ends
                // inside a word goes to the next one, once: the line above may end so
                // (measured, layout round 20: 47 of 47 columns, the only line of the paragraph
                // there too; not at an optional hyphen, and mode 14 has no such rule).
                if modern && take >= 1 && pb.lines[i + take - 1].hyphenated {
                    take -= 1;
                }
                if pb.widow_control && remaining >= 2 {
                    if remaining - take == 1 && take >= 1 {
                        take -= 1; // widow: never leave the last line alone
                    }
                    if take == 1 && i == 0 {
                        take = 0; // orphan: never leave the first line alone
                    }
                }
                if take == 0 && self.room_ahead() {
                    self.next_room();
                    // Nothing of it stands beside the pictures it was wrapped around: the
                    // whole paragraph is laid out for the place it starts in (measured,
                    // layout round 17). So it is where an object anchored further down stands
                    // at the top of the new page (layout round 20).
                    let wrapped = wrapped || self.objects_ahead();
                    if let Some(p) = src.filter(|_| i == 0 && wrapped && first.floats.is_empty()) {
                        let again =
                            rewrap_para(ctx, p, first, self.col_w(), &self.zones_here(0.0))?;
                        let again = if joined_above || joined_below {
                            regroup(&again, joined_above, joined_below)
                        } else {
                            again
                        };
                        part_w = self.col_w();
                        n = again.lines.len();
                        owned = Some(again);
                    }
                    continue;
                }
                take = take.max(1);
            }
            let page_idx = self.pages.len() - 1;
            let col_x = self.col_x();
            // From compatibility mode 15 on the next paragraph's first lines still belong to
            // the lines of this one that hold a note.
            let ending = if modern && pb.keep_next && i + take == n {
                let from = if whole { 0 } else { n.saturating_sub(2) };
                let last = note_keys(&pb.lines[from.max(i)..]);
                let new = last.iter().any(|k| !k.0 && !self.on_page(*k));
                let slack = self.notes_need(ctx, &last)?.1;
                if new {
                    slack
                } else {
                    self.kept_slack
                }
            } else {
                0.0
            };
            let mut y0 = None;
            for line in &pb.lines[i..i + take] {
                let own = if i + 1 == n { tail } else { 0.0 };
                let y = self.skip_excl(self.y, line.text_h + own);
                y0.get_or_insert(y);
                if self.cols.len() > 1 {
                    let line = self.pages.last().map_or(0, |p| p.lines.len());
                    if i == 0 {
                        let (gap, top) = edge;
                        self.edges.push(Edge::Start { line, gap, top });
                    }
                    if i + 1 == n {
                        let after = if pb.contextual { 0.0 } else { pb.space_after };
                        self.edges.push(Edge::End { line, after });
                    }
                }
                self.put(ctx, line, y)?;
                if self.cols.len() > 1 {
                    // §17.3.1.14 keepNext, §17.3.1.15 keepLines, §17.3.1.44 widowControl.
                    let tied = pb.keep_next
                        || i + 1 < n
                            && (pb.keep_lines || pb.widow_control && (i == 0 || i + 2 == n));
                    if let (true, Some(page)) = (tied, self.pages.last()) {
                        self.ties.push(page.lines.len().saturating_sub(1));
                    }
                }
                if pb.numbered {
                    self.number_line(ctx, line, y)?;
                }
                i += 1;
                if line.brk != Brk::None {
                    break;
                }
            }
            if let Some(y0) = y0 {
                segments.push((page_idx, col_x, y0, self.y));
            }
            self.kept_slack = ending;
            let last = &pb.lines[i - 1];
            ends_on_break = i == n && last.brk != Brk::None;
            match last.brk {
                Brk::Page => self.new_page(),
                Brk::Column => {
                    self.col_break = true;
                    self.next_column();
                }
                Brk::None if i < n => {
                    self.next_column();
                    // The lines that go on in the next column no longer stand beside the
                    // pictures of this one (measured, layout round 18).
                    let cur = owned.as_ref().unwrap_or(first);
                    let from: f32 = cur.lines[..i].iter().map(|b| b.h).sum();
                    let same = (self.col_w() - part_w).abs() <= 0.01;
                    let beside = around.iter().any(|z| z.bottom > from) || self.objects_ahead();
                    if let Some(p) = src.filter(|_| same && beside) {
                        let mut zones: Vec<WrapZone> = around
                            .iter()
                            .filter(|z| z.top < from - 0.01)
                            .map(|z| WrapZone {
                                bottom: z.bottom.min(from - 0.01),
                                ..z.clone()
                            })
                            .collect();
                        zones.extend(self.zones_here(0.0).into_iter().map(|z| WrapZone {
                            top: z.top.max(0.0) + from,
                            bottom: z.bottom + from,
                            outline: z.outline.as_ref().map(|o| o.offset(0.0, -from)),
                            ..z
                        }));
                        let again = rewrap_para(ctx, p, cur, part_w, &zones)?;
                        let end = |b: &ParaBlock| {
                            let l = b.lines.get(i - 1).and_then(|l| l.lines.last());
                            l.map(|l| l.end)
                        };
                        if again.lines.len() > i && end(&again) == end(cur) {
                            let again = if joined_above || joined_below {
                                regroup(&again, joined_above, joined_below)
                            } else {
                                again
                            };
                            n = again.lines.len();
                            owned = Some(again);
                            around = zones;
                        }
                    }
                }
                Brk::None => {}
            }
        }
        let pb = first;
        let mut group = None;
        if let Some(d) = &pb.deco {
            let count = segments.len();
            for (si, &(pi, cx, y0, y1)) in segments.iter().enumerate() {
                let mut j = Joined {
                    above: si == 0 && joined_above,
                    from: y0,
                    shade_from: false,
                    below: si + 1 == count && joined_below,
                };
                // Sides and shading run through the spacing from the paragraph above.
                if let Some(g) = open
                    .as_ref()
                    .filter(|g| j.above && g.page == pi && (g.col_x - cx).abs() < EPS && g.y <= y0)
                {
                    j.from = g.y;
                    j.shade_from = g.deco.shading == d.shading && g.deco.pattern == d.pattern;
                }
                let mut items = Vec::new();
                deco_items_joined(d, y0, y1, j, &mut items);
                if let Some(page) = self.pages.get_mut(pi) {
                    for mut it in items {
                        it.translate(cx, 0.0);
                        page.items.push(it);
                    }
                }
                if j.below {
                    group = Some(OpenGroup {
                        deco: d.clone(),
                        page: pi,
                        col_x: cx,
                        y: y1,
                    });
                }
            }
        }
        if ends_on_break {
            // A paragraph ending in a page / column break (§17.3.3.1 br) leaves its space
            // after behind: the next page starts with the next paragraph at the margin
            // (measured black-box, docs/ui/REPORT.md "Dàn trang vòng 3", office-04).
            return Ok(());
        }
        self.y += pb.space_after;
        self.prev = Some(Prev {
            style: pb.style.clone(),
            contextual: pb.contextual,
            after: pb.space_after,
            group,
        });
        Ok(())
    }

    fn place_row(
        &mut self,
        ctx: &mut Ctx<'_>,
        mut band: Band,
        repeat: bool,
    ) -> Result<(), LayoutError> {
        if repeat {
            band.set_other();
            band.notes.clear();
        }
        let y = self.y;
        self.put(ctx, &band, y)
    }

    /// Fits the vertically merged cells (§17.4.84 vMerge) of row `idx` of `tb`, about to be
    /// placed at the current position, to the rows and the part of a row that still stand
    /// on this page: they show the lines that fit there, aligned (§17.4.83 vAlign) within
    /// that part; the rest is put in `carries` for the next page. The rows measured on this
    /// page start with `start`.
    ///
    /// Measured in the reference word processor (layout round 18: 640 merges of 3 and 5
    /// rows over a page end, 2 to 26 lines).
    fn cut_merged(
        &self,
        tb: &mut Cow<'_, TableBox>,
        (start, idx): (usize, usize),
        row: &mut RowBox,
        carries: &mut Vec<Carry>,
    ) {
        let mut cut = false;
        for c in &mut row.cells {
            if c.rows_spanned < 2 || c.span_below <= 0.0 {
                continue;
            }
            let end = (idx + c.rows_spanned - 1).min(tb.rows.len() - 1);
            let mut below = 0.0f32;
            let mut whole = true;
            for (k, r) in tb.rows.iter().enumerate().take(end + 1).skip(idx + 1) {
                let y = self.y + row.h + below;
                if self.fits(y, r.h + r.closing, 0.0, 0.0) {
                    below += r.h;
                    continue;
                }
                whole = false;
                let avail = self.bottom - self.foot_h - y;
                if k == end && self.fits(y, r.own_h + r.closing, 0.0, 0.0) {
                    // The last row fits, the merged text does not: it takes the room left.
                    let limit = row.h + below + avail - r.closing - c.margins[2] - c.margins[3];
                    let shown = cut_cell(c, limit).0;
                    let mut part = c.clone();
                    part.set_part(shown, c.v_align);
                    below += (part.need() - row.h - below).max(r.own_h);
                } else if !r.cant_split && avail > 6.0 {
                    let part = split_row(r, avail).map_or(0.0, |(a, _)| a.h);
                    if k == end && part > 0.0 {
                        // The first part of the last row grows with the merged text too.
                        let limit = row.h + below + avail - r.closing - c.margins[2] - c.margins[3];
                        let mut shown = c.clone();
                        shown.set_part(cut_cell(c, limit).0, c.v_align);
                        below += (shown.need() - row.h - below).max(part);
                    } else {
                        below += part;
                    }
                }
                break;
            }
            if whole {
                continue;
            }
            let (a, b) = cut_cell(c, row.h + below - c.margins[2] - c.margins[3]);
            if !b.is_empty() {
                let mut rest = c.clone();
                rest.set_part(b, CellVAlign::Top);
                carries.push(Carry { end, cell: rest });
                c.set_part(a, c.v_align);
                cut = true;
            }
            c.span_below = below;
        }
        if cut {
            let to = merge_end(&tb.rows, idx);
            let rows = &mut tb.to_mut().rows;
            rows[idx] = row.clone();
            grow_rows(rows, start, idx + 1, to);
        }
    }

    /// Rows `start..idx` of `tb` end this column: the merged cells going on below get their
    /// bottom line.
    fn close_merged(&mut self, tb: &TableBox, start: usize, idx: usize) {
        if let (true, Some(page)) = (idx > start, self.pages.last_mut()) {
            let row = &tb.rows[idx - 1];
            page.items
                .extend(crate::blocks::merged_closing(row, tb.x, self.y));
        }
    }

    /// Row `idx` of `tb`, or the `row` left of it, goes on in the next column: it takes the
    /// rest of the vertically merged cells it continues, and the rows they end in are
    /// measured from here on.
    fn resume_merged(
        tb: &mut Cow<'_, TableBox>,
        idx: usize,
        row: &mut RowBox,
        carries: &mut Vec<Carry>,
    ) {
        let part = row.h < tb.rows[idx].h - 0.01;
        let linked = |c: &CellBox| c.continued || (part && c.rows_spanned > 1);
        if carries.is_empty() && !row.cells.iter().any(linked) {
            return;
        }
        for carry in std::mem::take(carries) {
            let place = row
                .cells
                .iter_mut()
                .find(|c| c.continued && (c.x - carry.cell.x).abs() < 0.05);
            let (Some(c), true) = (place, carry.end >= idx) else {
                carries.push(carry);
                continue;
            };
            let Carry { end, cell } = carry;
            c.margins = cell.margins;
            c.set_part(cell.content, CellVAlign::Top);
            c.continued = false;
            c.rows_spanned = end - idx + 1;
            if end == idx {
                row.own_h = row
                    .own_h
                    .max(cell.content_h + cell.margins[2] + cell.margins[3]);
            }
        }
        let to = merge_end(&tb.rows, idx);
        let rows = &mut tb.to_mut().rows;
        rows[idx] = row.clone();
        grow_rows(rows, idx, idx, to);
        *row = rows[idx].clone();
    }

    /// Places the objects of the rows of `tb` from `idx` on that lie outside the table, where
    /// the rows of this page would stand without them; text around them keeps clear of them.
    /// Returns the heights the rows have to pass.
    ///
    /// §20.4.2.3 `layoutInCell` off before compatibility mode 15: the object counts from the
    /// column, not from its cell, and every row that meets it goes below it, those above its
    /// own row too (measured, 112 tables). Text above the table flows around it as well: the
    /// page is laid out again and the object keeps its first place ([`Flow::note_back_float`]).
    fn place_outer(&mut self, tb: &TableBox, idx: usize) -> Vec<(f32, f32)> {
        let mut passed = Vec::new();
        let room = CellRoom {
            width: self.col_w(),
            margins: (
                self.setup.margin_left.to_pt(),
                self.setup.margin_right.to_pt(),
            ),
            page: true,
            tops: None,
        };
        let (cx, right) = (self.col_x(), tb.x + tb.grid.iter().sum::<f32>());
        let page = self.pages.len().saturating_sub(1);
        let mut top = self.y;
        // Keys apart from those of the pictures of paragraphs.
        let mut key = OUTER_KEYS + tb.rows[..idx].iter().map(|r| r.outer.len()).sum::<usize>();
        for row in &tb.rows[idx..] {
            if top > self.y + EPS && !self.fits(top, row.h, 0.0, self.foot_slack) {
                break;
            }
            for o in &row.outer {
                let id = (self.id_base, key);
                key += 1;
                let same = |p: usize, k: (u32, usize)| p == page && k == id;
                let pinned = self.pinned_floats.iter().find(|(p, k, _)| same(*p, *k));
                let pinned = pinned
                    .filter(|_| o.anchor.wrap != Wrap::None)
                    .map(|&(_, _, y)| y);
                let from = pinned.unwrap_or(top);
                self.placed_floats.push((page, id, from));
                // Pushed to this page with its row by the text around it: the page before is
                // laid out again without it.
                let left = |(p, k, _): &(usize, (u32, usize), Excl)| *p < page && *k == id;
                if let Some(old) = self.back_floats.iter().find(|b| left(b)).map(|b| b.0) {
                    self.back_floats.retain(|b| !left(b));
                    self.sent_on.push((old, id));
                    self.left_page = Some(old);
                    self.back_restart = true;
                }
                let (x, y) = (cx + room.object_x(&o.anchor, o.size.0), from + o.y);
                let b = o.band.translated_ids(x, y, self.id_base);
                if let Some(page) = self.pages.last_mut() {
                    page.items.extend(b.items);
                    page.lines.extend(b.lines);
                }
                let Some(area) = wrap_area(&o.anchor, (x, y), o.size, false) else {
                    continue;
                };
                let area = match area {
                    // No room for text on its sides.
                    Excl::Side(z) if (z.x0 - cx).max(cx + self.col_w() - z.x1) < MIN_SEGMENT => {
                        Excl::Band(z.y0, z.y1)
                    }
                    a => a,
                };
                if pinned.is_none() && !self.sent_on.iter().any(|(p, k)| same(*p, *k)) {
                    self.note_back_float(id, &area, None);
                }
                match area {
                    Excl::Band(a, b) => {
                        passed.push((a, b));
                        self.excl.push((a, b));
                    }
                    Excl::Side(z) => {
                        if z.x1 > cx + tb.x + EPS && z.x0 < cx + right - EPS {
                            passed.push((z.y0, z.y1));
                        }
                        self.sides.push(z);
                    }
                }
            }
            top += row.h;
        }
        passed.sort_by(|a, b| a.0.total_cmp(&b.0));
        passed
    }

    /// Place a table row by row; rows split across pages unless `cantSplit`, and
    /// `tblHeader` rows repeat at the top of each page (§17.4.49 tblHeader).
    /// `chained`: the paragraph above keeps with the table; `tail`: the room needed below it
    /// when its last row keeps with what follows.
    fn place_table(
        &mut self,
        ctx: &mut Ctx<'_>,
        tb: &TableBox,
        chained: bool,
        tail: f32,
    ) -> Result<(), LayoutError> {
        if let Some(f) = &tb.float {
            return self.place_floating_table(ctx, tb, f);
        }
        let header_count = tb.rows.iter().take_while(|r| r.header).count();
        let mut tb = Cow::Borrowed(tb);
        // What the merged cells cut at the end of this column show in the next one, and the
        // first row of the table in this column.
        let mut carries: Vec<Carry> = Vec::new();
        let mut start = 0;
        let mut idx = 0;
        // Objects outside the table: the page and column they were placed on, what rows pass.
        let outer = tb.rows.iter().any(|r| !r.outer.is_empty());
        let mut outer_at = None;
        let mut passed: Vec<(f32, f32)> = Vec::new();
        while idx < tb.rows.len() {
            if outer {
                let here = (self.pages.len(), self.col);
                if outer_at != Some(here) {
                    outer_at = Some(here);
                    passed = self.place_outer(&tb, idx);
                }
                for &(a, b) in &passed {
                    if self.y < b - EPS && self.y + tb.rows[idx].h >= a - EPS {
                        self.y = b;
                    }
                }
            }
            let whole = &tb.rows[idx];
            let plain = |c: &CellBox| !c.continued && c.rows_spanned < 2;
            if carries.is_empty() && whole.cells.iter().all(plain) && !row_keeps(ctx.doc, &tb, idx)
            {
                // Most rows: placed as they are, without a copy to cut.
                let (add, slack) = self.notes_need(ctx, &row_notes(whole))?;
                let y = self.skip_excl(self.y, whole.h);
                if self.fits(y, whole.h + whole.closing, add, slack) {
                    self.y = y;
                    self.place_row(ctx, row_band(whole, whole.h, tb.x, false, false), false)?;
                    idx += 1;
                    continue;
                }
            }
            let mut row = tb.rows[idx].clone();
            let mut continuation = false;
            // The row (or what is left of it) was moved to this column and nothing of it is
            // placed yet: it is placed here whatever its height, so every column passed
            // takes a part of the table.
            let mut moved = false;
            let mut short = self.cols.len();
            // §17.3.1.14 keepNext on rows: a chain of rows starting here moves as a whole.
            // The chain of the paragraphs above covers the first row; the current layout
            // looks again at the table alone (measured, layout round 17: a caption and a
            // table longer than a page stay on one page only before compatibility mode 15).
            let starts = match idx.checked_sub(1) {
                Some(above) => !row_keeps(ctx.doc, &tb, above),
                None => !chained || ctx.doc.modern_layout(),
            };
            if starts && self.room_ahead() && row_keeps(ctx.doc, &tb, idx) {
                let need = rows_need(ctx.doc, &tb, idx, tail, self.full_height());
                if !self.fits(self.y, need, 0.0, self.foot_slack) {
                    self.close_merged(&tb, start, idx);
                    self.next_room();
                    start = idx;
                    Self::resume_merged(&mut tb, idx, &mut row, &mut carries);
                    self.repeat_headers(ctx, &tb, header_count, idx, &row)?;
                    continuation = idx > 0;
                }
            }
            loop {
                let notes = row_notes(&row);
                let (add, slack) = self.notes_need(ctx, &notes)?;
                self.y = self.skip_excl(self.y, row.h);
                if self.fits(self.y, row.h + row.closing, add, slack) {
                    self.cut_merged(&mut tb, (start, idx), &mut row, &mut carries);
                    self.place_row(ctx, row_band(&row, row.h, tb.x, continuation, false), false)?;
                    // The merged text the last row left no room for goes on alone.
                    if !carries.iter().any(|c| c.end == idx) {
                        break;
                    }
                    for c in &mut row.cells {
                        c.set_part(Vec::new(), CellVAlign::Top);
                        c.continued = true;
                    }
                    row.own_h = 1.0;
                    row.h = 1.0;
                    self.next_column();
                    start = idx;
                    Self::resume_merged(&mut tb, idx, &mut row, &mut carries);
                    self.repeat_headers(ctx, &tb, header_count, idx, &row)?;
                    continuation = true;
                    moved = true;
                    continue;
                }
                let avail = self.bottom - self.foot_h - add + slack - self.y;
                // A heading row (§17.4.78 tblHeader) goes on to the next page whole; one taller
                // than a page is split there (measured, layout round 19).
                let whole = row.cant_split || (row.header && !moved && self.col_has_content);
                if !whole && avail > 6.0 {
                    if let Some((mut a, mut b)) = split_row(&row, avail) {
                        a.h =
                            a.h.max(merged_need(&tb.rows, start, idx).min(avail - row.closing));
                        self.place_row(ctx, row_band(&a, a.h, tb.x, continuation, true), false)?;
                        self.next_column();
                        start = idx;
                        Self::resume_merged(&mut tb, idx, &mut b, &mut carries);
                        self.repeat_headers(ctx, &tb, header_count, idx, &b)?;
                        row = b;
                        continuation = true;
                        moved = true;
                        continue;
                    }
                }
                // An empty column that starts below the top of the page (a continuous section)
                // is passed for a full one by a table repeating its headers.
                let pass = !self.col_has_content
                    && header_count > 0
                    && idx >= header_count
                    && self.cols_top > self.top + EPS
                    && short > 0;
                if (moved || !self.col_has_content) && !pass {
                    self.place_row(ctx, row_band(&row, row.h, tb.x, continuation, false), false)?;
                    break;
                }
                short = short.saturating_sub(usize::from(pass));
                self.close_merged(&tb, start, idx);
                self.next_column();
                start = idx;
                Self::resume_merged(&mut tb, idx, &mut row, &mut carries);
                self.repeat_headers(ctx, &tb, header_count, idx, &row)?;
                moved = true;
                continuation = continuation || idx > 0;
            }
            idx += 1;
        }
        self.prev = None;
        Ok(())
    }

    /// Place one floating paragraph without advancing the body flow. The subsequent
    /// paragraphs use the same exclusion zones as floating tables and pictures.
    fn place_floating_paragraph(
        &mut self,
        ctx: &mut Ctx<'_>,
        entries: &[(&ParaBlock, &Paragraph, u32)],
        frame: &bo_model::FloatingFrame,
    ) -> Result<(), LayoutError> {
        let Some((first, _, _)) = entries.first() else {
            return Ok(());
        };
        if first.page_break_before && self.page_has_content {
            self.new_page();
        }
        let width = frame
            .width
            .filter(|w| w.0 > 0)
            .map_or_else(
                || {
                    if entries.len() > 1 {
                        first.width
                    } else {
                        (auto_frame_width(ctx.doc, first, entries[0].1) + EPS).min(first.width)
                    }
                },
                Twips::to_pt,
            )
            .max(1.0);
        let mut paragraphs = Vec::with_capacity(entries.len());
        for &(pb, src, base) in entries {
            let paragraph = if (width - pb.width).abs() > EPS {
                std::borrow::Cow::Owned(rewrap_para(ctx, src, pb, width, &[])?)
            } else {
                std::borrow::Cow::Borrowed(pb)
            };
            paragraphs.push((paragraph, base));
        }
        // Paragraphs of one frame sharing a border box (§17.3.1.24 pBdr): one box with
        // the `between` line where they meet, the top / bottom border room only at the
        // ends (black-box: two bordered paragraphs of a frame show one box and the
        // between line, the second 16.7 pt below the first at 13.8 pt lines).
        let joins: Vec<(bool, bool)> = (0..paragraphs.len())
            .map(|i| {
                let groups = |a: usize, b: usize| match (
                    paragraphs[a].0.deco.as_ref(),
                    paragraphs[b].0.deco.as_ref(),
                ) {
                    (Some(x), Some(y)) => x.groups_with(y),
                    _ => false,
                };
                (
                    i > 0 && groups(i - 1, i),
                    i + 1 < paragraphs.len() && groups(i, i + 1),
                )
            })
            .collect();
        let grouped = joins.iter().any(|&(a, b)| a || b);
        for (i, &(above, below)) in joins.iter().enumerate() {
            if above || below {
                let again = regroup(&paragraphs[i].0, above, below);
                paragraphs[i].0 = std::borrow::Cow::Owned(again);
            }
        }
        let pb = &paragraphs[0].0;
        let content_height: f32 = paragraphs
            .iter()
            .enumerate()
            .map(|(i, (p, _))| {
                p.height()
                    + if i == 0 {
                        0.0
                    } else {
                        paragraph_gap(&paragraphs[i - 1].0, p)
                    }
            })
            .sum();
        let height = frame
            .height
            .filter(|h| h.0 > 0)
            .map_or(content_height, |h| {
                let specified = h.to_pt().max(0.0);
                if frame.height_rule.as_deref() == Some("exact") {
                    specified
                } else {
                    specified.max(content_height)
                }
            });
        let s = &self.setup;
        let (pw, ph) = (s.width.to_pt(), s.height.to_pt());
        let (ml, mr) = (s.margin_left.to_pt(), s.margin_right.to_pt());
        let (mt, mb) = (s.margin_top.to_pt().abs(), s.margin_bottom.to_pt().abs());
        let href = match frame.h_anchor.as_deref() {
            Some("page") => (0.0, pw),
            Some("margin") => (ml, pw - ml - mr),
            _ => (self.col_x(), self.col_w()),
        };
        let vref = match frame.v_anchor.as_deref() {
            Some("page") => (0.0, ph),
            Some("margin") => (mt, ph - mt - mb),
            _ => (self.y, 0.0),
        };
        let odd_page = !self.number.is_multiple_of(2);
        let x = match frame.x_align.as_deref() {
            Some("center") => href.0 + (href.1 - width) / 2.0,
            Some("right") => href.0 + href.1 - width,
            Some("outside") if odd_page => href.0 + href.1 - width,
            Some("inside") if !odd_page => href.0 + href.1 - width,
            Some("left" | "inside" | "outside") => href.0,
            _ => href.0 + frame.x.map_or(0.0, Twips::to_pt),
        };
        let y = if !matches!(frame.v_anchor.as_deref(), Some("page" | "margin"))
            && frame.y_align.is_some()
        {
            // The reference treats vertical alignment relative to text as inline.
            self.y
        } else {
            let inset = if frame.v_anchor.as_deref() == Some("page") {
                18.0
            } else {
                0.0
            };
            match frame.y_align.as_deref() {
                Some("center") => vref.0 + (vref.1 - height) / 2.0,
                Some("bottom") => vref.0 + vref.1 - height,
                Some("outside") if odd_page => vref.0 + vref.1 - height - inset,
                Some("inside") if !odd_page => vref.0 + vref.1 - height - inset,
                Some("inside" | "outside") => vref.0 + inset,
                Some("top") => vref.0,
                _ => vref.0 + frame.y.map_or(0.0, Twips::to_pt),
            }
        };
        let mut top = y;
        for (index, (paragraph, base)) in paragraphs.iter().enumerate() {
            if index > 0 {
                top += paragraph_gap(&paragraphs[index - 1].0, paragraph);
            }
            for image in &paragraph.floats {
                // A floating picture anchored in a frame paragraph is placed from the
                // column and from the frame's `w:y` taken from the page top, and nothing
                // wraps around it (black-box, docs/ui/REPORT.md "Dàn trang vòng 10": offsets
                // 20 pt / 20 pt put it at (92, 20) for a frame without `w:y` and at
                // (92, 92) for `w:y` 1440, over the text beside the frame).
                let frame_y = frame.y.map_or(0.0, Twips::to_pt);
                let (mut items, mut lines, _) = float_item(
                    image,
                    &self.setup,
                    self.col_x(),
                    frame_y,
                    FloatRoom::default(),
                );
                for item in &mut items {
                    if let Some(source) = item.source_mut() {
                        source.rebase(*base);
                    }
                }
                for line in &mut lines {
                    line.source.rebase(*base);
                }
                if let Some(page) = self.pages.last_mut() {
                    page.items.extend(items);
                    page.lines.extend(lines);
                }
            }
            for line in &paragraph.lines {
                self.register_notes(ctx, &line.notes)?;
                let b = line.translated_ids(x, top, *base);
                if let Some(page) = self.pages.last_mut() {
                    page.lines.extend(b.lines);
                    page.items.extend(b.items);
                }
                top += line.h;
            }
        }
        if grouped {
            // Each paragraph's part of the shared box, the last one down to the frame's
            // bottom.
            let mut items = Vec::new();
            let mut top = y;
            let mut previous_end = y;
            for (i, (paragraph, _)) in paragraphs.iter().enumerate() {
                if i > 0 {
                    top += paragraph_gap(&paragraphs[i - 1].0, paragraph);
                }
                let mut bottom = top + paragraph.height();
                if i + 1 == paragraphs.len() {
                    bottom = bottom.max(y + height);
                }
                if let Some(deco) = &paragraph.deco {
                    let (above, below) = joins[i];
                    deco_items_joined(
                        deco,
                        top,
                        bottom,
                        Joined {
                            above,
                            from: previous_end,
                            shade_from: false,
                            below,
                        },
                        &mut items,
                    );
                }
                previous_end = bottom;
                top = bottom;
            }
            if let Some(page) = self.pages.last_mut() {
                for mut item in items {
                    item.translate(x, 0.0);
                    page.items.push(item);
                }
            }
        } else if let Some(deco) = &pb.deco {
            let mut items = Vec::new();
            deco_items_joined(
                deco,
                y,
                y + height,
                Joined {
                    above: false,
                    from: y,
                    shade_from: false,
                    below: false,
                },
                &mut items,
            );
            if let Some(page) = self.pages.last_mut() {
                for mut item in items {
                    item.translate(x, 0.0);
                    page.items.push(item);
                }
            }
        }
        let hs = frame.h_space.map_or(0.0, Twips::to_pt).max(0.0);
        let vs = frame.v_space.map_or(0.0, Twips::to_pt).max(0.0);
        let (left, right) = pb
            .deco
            .as_ref()
            .and_then(Deco::border_outer_x)
            .map_or((0.0, width), |(left, right)| {
                (left.min(0.0), right.max(width))
            });
        let mut z = SideZone {
            x0: x + left - hs,
            x1: x + right + hs,
            y0: y - vs,
            y1: y + height + vs,
            side: WrapText::BothSides,
            outline: None,
        };
        match frame.wrap.as_deref() {
            Some("none") => {}
            Some("notBeside") => self.excl.push((z.y0, z.y1)),
            _ => {
                // Frames leave a side narrower than one inch empty (measured in
                // the reference at 71.5 pt versus 72 pt); pictures use a different limit.
                let left_fits = z.x0 - self.col_x() + EPS >= 72.0;
                let right_fits = self.col_x() + self.col_w() - z.x1 + EPS >= 72.0;
                match (left_fits, right_fits) {
                    (false, false) => self.excl.push((z.y0, z.y1)),
                    (true, false) => {
                        z.side = WrapText::Left;
                        self.sides.push(z);
                    }
                    (false, true) => {
                        z.side = WrapText::Right;
                        self.sides.push(z);
                    }
                    (true, true) => self.sides.push(z),
                }
            }
        }
        self.page_has_content = true;
        self.prev = None;
        Ok(())
    }

    /// Place a floating table (ECMA-376 Part 1, §17.4.58 tblpPr) at its anchor
    /// position, whole on the current page, and let the following text wrap around
    /// it on both sides, `leftFromText` / `rightFromText` / `topFromText` /
    /// `bottomFromText` away. The flow position does not move.
    fn place_floating_table(
        &mut self,
        ctx: &mut Ctx<'_>,
        tb: &TableBox,
        f: &bo_model::TableFloat,
    ) -> Result<(), LayoutError> {
        let w = tb
            .rows
            .iter()
            .filter_map(|r| r.cells.last().map(|c| c.x + c.w))
            .fold(0.0f32, f32::max);
        let h: f32 = tb.rows.iter().map(|r| r.h).sum();
        let s = &self.setup;
        let (page_w, page_h) = (s.width.to_pt(), s.height.to_pt());
        let (ml, mr) = (s.margin_left.to_pt(), s.margin_right.to_pt());
        let (mt, mb) = (s.margin_top.to_pt().abs(), s.margin_bottom.to_pt().abs());
        // §17.18.35 ST_HAnchor / §17.18.100 ST_VAnchor: (start, extent) of the reference.
        let href = match f.horz_anchor.as_deref() {
            Some("page") => (0.0, page_w),
            Some("margin") => (ml, page_w - ml - mr),
            _ => (self.col_x(), self.col_w()),
        };
        let vref = match f.vert_anchor.as_deref() {
            Some("page") => (0.0, page_h),
            Some("margin") => (mt, page_h - mt - mb),
            _ => (self.y, 0.0),
        };
        // The outer edges of the table's side borders sit on the position and bound the
        // text beside it (measured, layout round 15, r14-09: a 0.5 pt grid at the margin
        // draws its left line from 72.0 to 72.48 pt and the text beside it starts
        // rightFromText after the right line's outer edge).
        let half = |edge: usize, last: bool| {
            tb.rows
                .iter()
                .filter_map(|r| {
                    if last {
                        r.cells.last()
                    } else {
                        r.cells.first()
                    }
                })
                .filter_map(|c| c.edges[edge].as_ref())
                .map(|b| b.size as f32 / 16.0)
                .fold(0.0f32, f32::max)
        };
        let (bl, br) = (half(3, false), half(1, true));
        // §17.18.106 ST_XAlign / §17.18.109 ST_YAlign replace the offsets.
        let x = match f.x_align.as_deref() {
            Some("center") => href.0 + (href.1 - w) / 2.0,
            Some("right" | "outside") => href.0 + href.1 - w - br,
            Some("left" | "inside") => href.0 + bl,
            _ => href.0 + f.x.to_pt() + bl,
        };
        let y = match f.y_align.as_deref() {
            Some("top" | "inside") => vref.0,
            Some("center") => vref.0 + (vref.1 - h) / 2.0,
            Some("bottom" | "outside") => vref.0 + vref.1 - h,
            _ => vref.0 + f.y.to_pt(),
        };
        let dist = [
            f.left_from_text.to_pt(),
            f.right_from_text.to_pt(),
            f.top_from_text.to_pt(),
            f.bottom_from_text.to_pt(),
        ];
        let (x, y) = clear_float_tables(
            &self.float_tables,
            tb.overlap_never,
            x,
            y,
            w,
            h,
            dist,
            page_w,
        );
        self.float_tables.push(FloatTable {
            x0: x,
            y0: y,
            x1: x + w,
            y1: y + h,
            dist,
            never: tb.overlap_never,
        });
        let mut top = y;
        for row in &tb.rows {
            let band = row_band(row, row.h, 0.0, false, false);
            self.register_notes(ctx, &band.notes)?;
            let b = band.translated_ids(x, top, self.id_base);
            if let Some(page) = self.pages.last_mut() {
                page.lines.extend(b.lines);
                page.items.extend(b.items);
            }
            top += row.h;
        }
        self.page_has_content = true;
        let z = SideZone {
            y0: y - f.top_from_text.to_pt(),
            y1: y + h + f.bottom_from_text.to_pt(),
            x0: x - bl - f.left_from_text.to_pt(),
            x1: x + w + br + f.right_from_text.to_pt(),
            side: WrapText::BothSides,
            outline: None,
        };
        // No room for text beside the table: text continues below it.
        let room = (z.x0 - self.col_x()).max(self.col_x() + self.col_w() - z.x1);
        if room < MIN_SEGMENT {
            self.excl.push((z.y0, z.y1));
        } else {
            self.sides.push(z);
        }
        self.prev = None;
        Ok(())
    }

    fn repeat_headers(
        &mut self,
        ctx: &mut Ctx<'_>,
        tb: &TableBox,
        header_count: usize,
        idx: usize,
        row: &crate::blocks::RowBox,
    ) -> Result<(), LayoutError> {
        if idx < header_count || header_count == 0 {
            return Ok(());
        }
        // Headers that leave no room for any part of `row` are not repeated: the row takes
        // the column alone (with them it would move on for ever).
        let headers: f32 = tb.rows[..header_count].iter().map(|r| r.h).sum();
        let (add, slack) = self.notes_need(ctx, &row_notes(row))?;
        let y = self.skip_excl(self.y + headers, row.h);
        if !self.fits(y, row.h + row.closing, add, slack) {
            let avail = self.bottom - self.foot_h - add + slack - y;
            if row.cant_split || avail <= 6.0 || split_row(row, avail).is_none() {
                return Ok(());
            }
        }
        for r in &tb.rows[..header_count] {
            self.place_row(ctx, row_band(r, r.h, tb.x, false, false), true)?;
        }
        Ok(())
    }

    /// Room needed from block `k` on by the blocks kept together there (ECMA-376 Part 1,
    /// §17.3.1.14 keepNext): the paragraphs with keepNext, the rows whose first paragraph
    /// has it whole, and the part of the first block without it that must share the page.
    /// `cur`: block `k`, or `None` to count only what follows it. Blocks built on the way
    /// go to `ahead`; the count stops once it is more than a page.
    ///
    /// A keepNext paragraph that may split ([`splits`]) only keeps its first lines with the
    /// block above and its last lines with the one below. Before compatibility mode 15 that
    /// holds when it does not end on the page; one that does moves whole (measured, 270
    /// cases of 1 to 8 lines per mode).
    ///
    /// Measured black-box in the reference word processor (docs/ui/REPORT.md, layout
    /// round 17, 46 cases on a 35-line page): chains of 5 paragraphs, paragraph + table +
    /// paragraph + table, and chains longer than a page all start on the next page; one with
    /// a paragraph taller than a page stays and that paragraph splits.
    fn chain_need(
        &mut self,
        ctx: &mut Ctx<'_>,
        si: usize,
        blocks: &[Block],
        k: usize,
        cur: Option<&Built>,
        ahead: &mut VecDeque<(Built, u32)>,
    ) -> Result<Keep, LayoutError> {
        let full = self.full_height();
        let modern = ctx.doc.modern_layout();
        let noted = self.keeps_clear_of_notes(ctx);
        let mut keep = Keep::default();
        // The footnotes of the chain so far, and their room.
        let mut keys: Vec<NoteKey> = Vec::new();
        let mut foot = 0.0f32;
        let mut need = 0.0f32;
        // The paragraph above in the chain; its space after is not in `need` yet.
        let mut above: Option<ParaBlock> = None;
        let first = k + usize::from(cur.is_none());
        for j in first..blocks.len() {
            let is_cur = j == k && cur.is_some();
            let mut last = if is_cur { k } else { j };
            loop {
                while ahead.len() < last - k {
                    let i = k + 1 + ahead.len();
                    let b = self.build(ctx, si, i, &blocks[i])?;
                    ahead.push_back(b);
                }
                // A paragraph that leaves out its space after above its own style: with the
                // paragraph below.
                let this = cur
                    .filter(|_| is_cur)
                    .or_else(|| ahead.get(j.wrapping_sub(k + 1)).map(|b| &b.0));
                let more = matches!(this, Some(Built::Para(p)) if p.contextual);
                if last > j || !more || j + 1 >= blocks.len() {
                    break;
                }
                last = j + 1;
            }
            let built = match cur {
                Some(c) if is_cur => c,
                _ => match ahead.get(j - k - 1) {
                    Some((b, _)) => b,
                    None => return Ok(keep.ends(need, foot, keys)),
                },
            };
            let below = match ahead.get(j - k) {
                Some((Built::Para(n), _)) => Some(n.as_ref()),
                _ => None,
            };
            match built {
                Built::Skip => {}
                Built::Para(p) => {
                    let breaks = p.lines.iter().any(|b| b.brk != Brk::None);
                    if p.frame.is_some()
                        || p.floating_frame.is_some()
                        || (j > k && p.page_break_before)
                    {
                        return Ok(keep.ends(need, foot, keys));
                    }
                    if j > first {
                        need += above
                            .as_ref()
                            .map_or(p.space_before, |a| paragraph_gap(a, p));
                    } else if cur.is_none() {
                        need += p.space_before;
                    }
                    let whole = p.height();
                    // The notes of its first lines share the page with them; the last of these
                    // may be parted.
                    let head = note_keys(&p.lines[..kept_lines(p)]);
                    let (add, slack) = self.chain_notes(ctx, &keys, &head, modern)?;
                    let mut head_foot = add - slack + self.foot_slack;
                    let mut top = need + kept_head(p, noted);
                    if !p.keep_next || breaks || whole > full || modern && splits(p) {
                        // A last paragraph that is kept whole keeps its space after clear of
                        // the notes ([`Flow::fit_count`]).
                        if modern && !p.keep_next && kept_lines(p) == p.lines.len() {
                            let after = after_above(p, below);
                            if noted {
                                top += after;
                            } else if head_foot > 0.0 {
                                head_foot += after;
                            }
                        }
                        keys.extend(head);
                        return Ok(keep.ends(top, head_foot, keys));
                    }
                    // Before compatibility mode 15 the chain takes its notes whole.
                    keys.extend(note_keys(&p.lines));
                    let (add, slack) = self.chain_notes(ctx, &keys, &[], modern)?;
                    foot = add - slack + self.foot_slack;
                    if splits(p) {
                        let end = need + whole;
                        keep.stops.push((end - loose_end(&p.lines, noted), top));
                        keep.noted_stops.push((
                            end + foot - loose_end(&p.lines, noted || foot > 0.0),
                            top + head_foot,
                        ));
                    }
                    need += whole;
                    above = Some(ParaBlock {
                        lines: Vec::new(),
                        ..p.as_ref().clone()
                    });
                }
                Built::Table(t) => {
                    if t.float.is_some() || t.rows.is_empty() {
                        return Ok(keep.ends(need, foot, keys));
                    }
                    let last = row_keeps(ctx.doc, t, t.rows.len() - 1);
                    need += above.take().map_or(0.0, |a| a.space_after)
                        + rows_need(ctx.doc, t, 0, 0.0, full);
                    if !last || !(0..t.rows.len()).all(|i| row_keeps(ctx.doc, t, i)) {
                        return Ok(keep.ends(need, foot, keys));
                    }
                }
            }
            if need > full {
                break;
            }
        }
        Ok(keep.ends(need, foot, keys))
    }

    /// Build block `k` of section `si`; returns it with the body id of its first paragraph.
    fn build(
        &mut self,
        ctx: &mut Ctx<'_>,
        si: usize,
        k: usize,
        b: &Block,
    ) -> Result<(Built, u32), LayoutError> {
        ctx.fields.page = self.number;
        ctx.fields.page_format = ctx
            .doc
            .sections
            .get(si)
            .map_or_else(Default::default, |s| s.layout.page_number_format);
        let base = ctx.next_id;
        ctx.id_origin = base;
        // A view's collapsed heading content (round 15): no room, the body ids still count.
        if crate::hidden15::is_hidden(ctx.doc, si, k) {
            ctx.next_id += crate::hidden15::para_count(b);
            return Ok((Built::Skip, base));
        }
        // Round 28: a paragraph after a style separator is laid out on its line.
        if crate::stylesep28::joins_previous(ctx.doc, si, k) {
            return Ok((Built::Skip, base));
        }
        let width = self.col_w();
        // §17.6.5 docGrid of the section: body lines snap to its line pitch (kept for the
        // block's later re-layouts around floats; only body lines use it).
        ctx.line_grid = ctx
            .doc
            .sections
            .get(si)
            .and_then(|s| s.layout.doc_grid)
            .filter(|g| g.kind.snaps_lines())
            .map(|g| g.line_pitch.to_pt());
        ctx.char_grid = crate::paragraph::CharGrid::of_section(ctx.doc, si);
        let run_in = crate::stylesep28::run_in(ctx.doc, si, k);
        let built = match b {
            Block::Paragraph(p) if !run_in.is_empty() => {
                let mut pb = build_para(ctx, p, width, true, None)?;
                for q in run_in {
                    crate::stylesep28::append(ctx, &mut pb, q, width)?;
                }
                Built::Para(Arc::new(pb))
            }
            Block::Paragraph(p) => {
                let cached = self
                    .built
                    .get(si)
                    .and_then(|v| v.get(k))
                    .and_then(Option::as_ref)
                    .filter(|c| {
                        c.width == width && c.grid == ctx.line_grid && c.chars == ctx.char_grid
                    })
                    .map(|c| c.block.clone());
                if let Some(pb) = cached {
                    ctx.next_id += 1;
                    Built::Para(pb)
                } else {
                    let pb = Arc::new(build_para(ctx, p, width, true, None)?);
                    if pb.pure {
                        if let Some(slot) = self.built.get_mut(si).and_then(|v| v.get_mut(k)) {
                            *slot = Some(CachedPara {
                                width,
                                grid: ctx.line_grid,
                                chars: ctx.char_grid,
                                block: pb.clone(),
                            });
                        }
                    }
                    Built::Para(pb)
                }
            }
            Block::Table(t) => Built::Table(layout_table(ctx, t, width, true)?),
            Block::Opaque(_) => Built::Skip,
        };
        Ok((built, base))
    }

    /// Start section `si`.
    fn start_section(&mut self, doc: &Document, si: usize, sec: &Section, first: bool) {
        let phys = self.vertical.map_or(self.setup, |v| v.0);
        let same_size = phys.width == sec.page.width && phys.height == sec.page.height;
        let rot = sec
            .text_direction
            .map_or(0, bo_model::TextDirection::rotation);
        let same_dir = self.vertical.map_or(0, |v| v.1.degrees as i32) == rot;
        // §17.18.77: a section starts in the next column only when it has as many columns as
        // the one before; else on the next page. Before compatibility mode 15 a section
        // whose last page has footnotes ends that page (measured, layout round 18: 64
        // pairs of sections in modes 11 to 15).
        let next_column = sec.break_type == SectionBreak::NextColumn
            && self.cols.len() > 1
            && self.cols == columns(&page_frame(doc, sec).0, sec);
        let has_notes = self.col_notes || !self.notes_on_page.is_empty() || !self.carry.is_empty();
        let continuous = !first
            && (next_column
                || (sec.break_type == SectionBreak::Continuous && (self.modern || !has_notes)))
            && same_size
            && same_dir;
        if !first && !continuous {
            self.finish_page();
        } else if continuous && !next_column {
            self.balance_columns(si);
            // The new columns start below the lowest text of the previous ones.
            self.close_columns();
            self.y = self.cols_top;
            self.closed_low = 0.0;
        }
        let hf = self.hf_heights.get(si).map_or((0.0, 0.0), |h| h.heights[0]);
        let (frame, dx) = page_frame(doc, sec);
        self.page_dx = dx;
        self.v_align = sec.layout.v_align;
        let (top, bottom) = body_area(&frame, hf);
        if rot == 0 {
            self.vertical = None;
            self.setup = frame;
            self.top = top;
            self.bottom = bottom;
        } else {
            let (v, r) = vertical_setup(&frame, top, bottom, rot);
            self.vertical = Some((frame, r));
            self.setup = v;
            let (vt, vb) = body_area(&v, (0.0, 0.0));
            self.top = vt;
            self.bottom = vb;
        }
        self.cols = columns(&self.setup, sec);
        self.separator = sec.columns.separator;
        // §17.6.8 lnNumType: numbering restarts with the section unless continuous.
        let prev_numbered = self.line_numbers.is_some();
        self.line_numbers = sec.line_numbers;
        if let Some(ln) = sec.line_numbers {
            if first || !prev_numbered || ln.restart == LineNumberRestart::NewSection {
                self.line_no = ln.start;
            }
        }
        if continuous {
            self.section = si;
            if next_column {
                if self.col_has_content {
                    self.next_column();
                }
                return;
            }
            self.col = 0;
            self.cols_top = self.y;
            self.cols_low = self.y;
            self.col_fresh = true;
            return;
        }
        self.section = si;
        self.number = match sec.page_number_start {
            Some(n) => n,
            None => self.number + 1,
        };
        // §17.18.77 oddPage / evenPage: insert a blank page to reach the right parity.
        let want_odd = match sec.break_type {
            SectionBreak::OddPage => Some(true),
            SectionBreak::EvenPage => Some(false),
            _ => None,
        };
        if let Some(odd) = want_odd {
            if !first && (self.number % 2 == 1) != odd {
                self.push_page();
                self.number += 1;
            }
        }
        self.title_page = sec.title_page;
        self.push_page();
        self.section_start[si] = Some(self.pages.len() - 1);
        self.page_area();
    }

    /// Body area of the fresh current page from the header and footer it shows (default,
    /// first or even variant, §17.10.5 headerReference): a taller first-page header
    /// pushes only the first page's body down, as in the reference word processor.
    fn page_area(&mut self) {
        if self.vertical.is_some() || self.page_has_content {
            return;
        }
        let Some(hf) = self.hf_heights.get(self.section) else {
            return;
        };
        let pi = self.pages.len().checked_sub(1);
        let v = if self.title_page && self.section_start.get(self.section).copied().flatten() == pi
        {
            1
        } else if self.even_odd && self.number.is_multiple_of(2) {
            2
        } else {
            0
        };
        let (top, bottom) = body_area(&self.setup, hf.heights[v]);
        for e in &hf.zones[v] {
            match e {
                Excl::Band(a, b) if *b > top && *a < bottom => self.excl.push((*a, *b)),
                Excl::Side(z) if z.y1 > top && z.y0 < bottom => self.sides.push(z.clone()),
                _ => {}
            }
        }
        self.top = top;
        self.bottom = bottom;
        self.y = top;
        self.cols_top = top;
        self.cols_low = top;
    }

    /// Paginate all sections, or continue from block `from = (section, block)` after
    /// [`Flow::restore`]. Stops early when the flow re-synchronises with the previous
    /// layout ([`Flow::resynced`]).
    pub fn run(
        &mut self,
        ctx: &mut Ctx<'_>,
        from: Option<(usize, usize)>,
    ) -> Result<(), LayoutError> {
        let doc = ctx.doc;
        self.modern = doc.modern_layout();
        if let (Some(blocks), Some(sec)) = (&doc.continuation_notice, doc.sections.first()) {
            let f = page_frame(doc, sec).0;
            let w = (f.width.to_pt() - f.margin_left.to_pt() - f.margin_right.to_pt()).max(36.0);
            self.notice = Some(stack_blocks(ctx, blocks, w, false, None)?);
        }
        let (s0, k0) = from.unwrap_or((0, 0));
        for (si, sec) in doc.sections.iter().enumerate().skip(s0) {
            let mut k = 0;
            let mut section_start = None;
            if from.is_some() && si == s0 {
                k = k0;
            } else {
                self.start_section(doc, si, sec, si == 0);
                section_start = Some(self.checkpoint(ctx));
            }
            self.beneath = doc.footnote_props(si).pos == Some(NotePos::BeneathText);
            // Blocks built ahead of their turn, in order (keepNext chains, shared boxes).
            let mut next: VecDeque<(Built, u32)> = VecDeque::new();
            // The first block that starts on the current page and the flow before it: a
            // picture found above its paragraph lays the page out again from there.
            let mut page_start: Option<(usize, Checkpoint)> = None;
            let mut page_before: Option<(usize, Checkpoint)> = None;
            // Times the current page was laid out again: a page whose floats or notes never
            // settle keeps its last layout.
            let mut again = (usize::MAX, 0u32);
            let mut may_restart = |page: usize| {
                again = (page, if again.0 == page { again.1 + 1 } else { 1 });
                again.1 <= MAX_PAGE_RESTARTS
            };
            while k < sec.blocks.len() {
                if k == 0 || !keeps_next(doc, &sec.blocks[k - 1]) {
                    self.chain_over = false;
                }
                if self.boundary(ctx, si, k, !next.is_empty() || self.drop.is_some()) {
                    return Ok(());
                }
                let here = self.pages.len().saturating_sub(1);
                if next.is_empty()
                    && self.drop.is_none()
                    && page_start.as_ref().is_none_or(|(_, cp)| cp.page != here)
                {
                    let start = (k, self.checkpoint(ctx));
                    page_before = page_start.replace(start);
                }
                let (cur, base) = match next.pop_front() {
                    Some(b) => b,
                    None => self.build(ctx, si, k, &sec.blocks[k])?,
                };
                // §17.3.1.14 keepNext: the blocks kept together from here on move together.
                let doc = ctx.doc;
                let chained = || k > 0 && keeps_next(doc, &sec.blocks[k - 1]);
                let mut keep = Keep::default();
                match &cur {
                    Built::Para(pb)
                        if pb.keep_next && pb.frame.is_none() && pb.floating_frame.is_none() =>
                    {
                        if !chained() {
                            keep =
                                self.chain_need(ctx, si, &sec.blocks, k, Some(&cur), &mut next)?;
                        }
                        if ctx.doc.modern_layout() && splits(pb) {
                            let gap = self.chain_need(ctx, si, &sec.blocks, k, None, &mut next)?;
                            let (space, before) = match next.front() {
                                Some((Built::Para(n), _)) => (paragraph_gap(pb, n), n.space_before),
                                _ => (pb.space_after, 0.0),
                            };
                            keep.after = gap
                                .total
                                .map(|t| t - before + space)
                                .filter(|a| *a <= self.full_height())
                                .map(|a| (a, gap.notes));
                        }
                    }
                    Built::Table(tb)
                        if tb.float.is_none()
                            && row_keeps(ctx.doc, tb, tb.rows.len().wrapping_sub(1)) =>
                    {
                        keep = self.chain_need(ctx, si, &sec.blocks, k, None, &mut next)?;
                    }
                    _ => {}
                }
                // §17.3.1.24: a box shared with the next paragraph (identical borders and
                // indents) loses its bottom line.
                let mut joined_below = false;
                if let Built::Para(pb) = &cur {
                    if pb.deco.is_some()
                        && matches!(sec.blocks.get(k + 1), Some(Block::Paragraph(_)))
                    {
                        if next.is_empty() {
                            next.push_back(self.build(ctx, si, k + 1, &sec.blocks[k + 1])?);
                        }
                        if let (Some(d), Some((Built::Para(n), _))) = (&pb.deco, next.front()) {
                            joined_below = !n.page_break_before
                                && n.deco.as_ref().is_some_and(|nd| d.groups_with(nd));
                        }
                    }
                }
                self.no_after = false;
                if let Built::Para(pb) = &cur {
                    // Only the footnotes of the page ask for it ([`Flow::fit_count`]).
                    let notes = self.foot_h > 0.0 || pb.lines.iter().any(|l| !l.notes.is_empty());
                    if pb.contextual && notes && k + 1 < sec.blocks.len() {
                        if next.is_empty() {
                            next.push_back(self.build(ctx, si, k + 1, &sec.blocks[k + 1])?);
                        }
                        if let Some((Built::Para(n), _)) = next.front() {
                            self.no_after = n.style == pb.style;
                        }
                    }
                }
                self.id_base = base;
                // §17.3.1.11 framePr dropCap: the paragraph is set beside the next one.
                let drop_next = matches!(sec.blocks.get(k + 1), Some(Block::Paragraph(_)));
                match &cur {
                    Built::Para(pb) if pb.floating_frame.is_some() => {
                        if let (Some(frame), Block::Paragraph(src)) =
                            (&pb.floating_frame, &sec.blocks[k])
                        {
                            let mut rest = Vec::new();
                            while let Some(Block::Paragraph(candidate)) = sec.blocks.get(k + 1) {
                                let props = crate::style::para_props(ctx.doc, candidate);
                                if props.page_break_before == Some(true)
                                    || props.floating_frame.as_deref() != Some(frame.as_ref())
                                {
                                    break;
                                }
                                let built = match next.pop_front() {
                                    Some(b) => b,
                                    None => self.build(ctx, si, k + 1, &sec.blocks[k + 1])?,
                                };
                                match built {
                                    (Built::Para(para), para_base) => {
                                        rest.push((para, candidate, para_base));
                                        k += 1;
                                    }
                                    other => {
                                        next.push_front(other);
                                        break;
                                    }
                                }
                            }
                            let mut entries = vec![(pb.as_ref(), src, base)];
                            entries.extend(
                                rest.iter()
                                    .map(|(para, source, id)| (para.as_ref(), *source, *id)),
                            );
                            self.place_floating_paragraph(ctx, &entries, frame)?;
                        }
                    }
                    Built::Para(pb) if pb.frame.is_some() && drop_next && self.drop.is_none() => {
                        self.drop = Some(pending_drop(pb, base));
                    }
                    Built::Para(pb) => {
                        let src = match &sec.blocks[k] {
                            Block::Paragraph(p) => Some(p),
                            _ => None,
                        };
                        let continuous_next = doc
                            .sections
                            .get(si + 1)
                            .is_some_and(|n| n.break_type == SectionBreak::Continuous);
                        let mark_only = k + 1 == sec.blocks.len()
                            && si + 1 < doc.sections.len()
                            && is_mark_only(pb, src);
                        if mark_only && continuous_next {
                            self.place_section_mark(ctx, pb, src)?;
                        } else if mark_only && (pb.numbered || self.overruns(pb)) {
                            // The empty paragraph holding a section break is not counted by
                            // line numbering (§17.6.8 lnNumType; measured, layout round 14
                            // r14-04: the next section continues from the last text line).
                            let mut mark = (**pb).clone();
                            mark.numbered = false;
                            if self.overruns(pb) {
                                // It takes the room there is: it never starts a page of its
                                // own (measured in modes 11 to 15, layout round 18).
                                let bottom = self.bottom - self.foot_h;
                                self.y = self.y.min(bottom);
                                mark.space_before = 0.0;
                                self.no_after = true;
                                for l in &mut mark.lines {
                                    l.h = l.h.min(bottom - self.y);
                                    l.text_h = l.text_h.min(l.h);
                                }
                            }
                            self.place_para(ctx, &mark, &Keep::default(), src, joined_below)?;
                        } else {
                            self.place_para(ctx, pb, &keep, src, joined_below)?;
                        }
                    }
                    Built::Table(tb) => {
                        self.place_table(ctx, tb, chained(), keep.total.unwrap_or(0.0))?;
                    }
                    Built::Skip => {}
                }
                k += 1;
                if std::mem::take(&mut self.back_restart) {
                    // The page a picture left (`sent_on`) may be the one before this.
                    let left = self.left_page.take();
                    if left.is_some() && page_before.as_ref().map(|p| p.1.page) == left {
                        page_start = page_before.take();
                    }
                    // Lines of a paragraph the page starts with are laid out again from the
                    // page before (measured, layout round 19).
                    let mut last = page_start.as_ref().map_or(0, |p| p.1.page);
                    let caught = self.caught_line.take().filter(|_| left.is_none());
                    let above = page_start
                        .as_ref()
                        .is_some_and(|(_, cp)| caught.is_some_and(|line| line < cp.lines));
                    if above && page_before.as_ref().is_some_and(|p| p.1.page + 1 == last) {
                        page_start = page_before.take();
                    } else if let Some((_, cp)) = &page_start {
                        last = cp.page;
                    }
                    if let Some((k0, cp)) = page_start.clone().filter(|p| may_restart(p.1.page)) {
                        let page = cp.page;
                        self.placed_floats.retain(|(p, ..)| *p <= last);
                        let first: Vec<_> = self
                            .placed_floats
                            .iter()
                            .filter(|(p, ..)| (page..=last).contains(p))
                            .copied()
                            .collect();
                        self.pinned_floats.extend(first);
                        self.rewind(ctx, &cp);
                        self.moved.extend((page..=last).map(|page| Moved {
                            page,
                            from: 0,
                            before: usize::MAX,
                        }));
                        self.seed_back_floats();
                        next.clear();
                        k = k0;
                    }
                }
                // A footnote area grown under finished columns: the page again with it.
                if std::mem::take(&mut self.note_restart) {
                    if let Some((k0, cp)) = page_start.clone().filter(|p| may_restart(p.1.page)) {
                        let page = cp.page;
                        // The floors found on this page and the next survive the rewind.
                        let keep: Vec<(usize, f32)> =
                            self.floors.iter().copied().filter(|f| f.0 > page).collect();
                        self.rewind(ctx, &cp);
                        self.floors.extend(keep);
                        self.note_floor = self.floor_of(page);
                        self.foot_h = self.foot_h.max(self.note_floor);
                        next.clear();
                        k = k0;
                    }
                }
            }
            if let Some(start) = &section_start {
                self.balance_unequal_columns(ctx, si, start)?;
            }
            // §17.11.22 pos sectEnd: the section's endnotes at its end.
            if prints_endnotes(doc, si) {
                // With those of the sections before it that let theirs wait.
                let from = (0..si).rev().find(|j| prints_endnotes(doc, *j));
                let ids: Vec<i32> = (from.map_or(0, |j| j + 1)..=si)
                    .filter(|k| doc.endnote_props(*k).pos == Some(NotePos::SectEnd))
                    .flat_map(|k| crate::endnotes_in(&doc.sections[k].blocks))
                    .collect();
                self.place_endnotes(ctx, &ids)?;
            }
        }
        if self.pages.is_empty() {
            self.number = 1;
            self.push_page();
        }
        // Endnotes of the other sections at the end of the document (docEnd, default).
        let rest: Vec<i32> = {
            let placed: std::collections::HashSet<i32> = doc
                .sections
                .iter()
                .enumerate()
                .filter(|(si, _)| {
                    // The last ones waiting go to the end of the document.
                    doc.endnote_props(*si).pos == Some(NotePos::SectEnd)
                        && (*si..doc.sections.len()).any(|j| prints_endnotes(doc, j))
                })
                .flat_map(|(_, s)| crate::endnotes_in(&s.blocks))
                .collect();
            ctx.endnote_order
                .iter()
                .copied()
                .filter(|id| !placed.contains(id))
                .collect()
        };
        // Endnotes after multi-column text: the columns are balanced first and the notes
        // flow in columns below them, balanced too (measured, layout round 14 r14-24).
        let in_columns = self.cols.len() > 1
            && self.vertical.is_none()
            && !self.keeps_column_notes()
            && rest.iter().any(|id| doc.endnotes.contains_key(id));
        if in_columns {
            self.balance_columns(usize::MAX);
            self.close_columns();
            self.col = 0;
            self.y = self.cols_top;
            // The footnote area stays; the endnote columns start below the balanced text.
            self.closed_low = 0.0;
        }
        self.place_endnotes(ctx, &rest)?;
        if in_columns {
            self.balance_columns(usize::MAX);
        }
        self.finish_page();
        // Footnotes still continuing after the last page get pages of their own.
        let mut guard = 0;
        while !self.carry.is_empty() && guard < 10_000 {
            guard += 1;
            self.number += 1;
            self.push_page();
            self.finish_page();
        }
        Ok(())
    }

    /// Endnotes at the end of the document (§17.11.4 endnotePr default position docEnd).
    fn place_endnotes(&mut self, ctx: &mut Ctx<'_>, ids: &[i32]) -> Result<(), LayoutError> {
        let keys: Vec<NoteKey> = ids
            .iter()
            .filter(|id| ctx.doc.endnotes.contains_key(id))
            .map(|id| (true, *id))
            .collect();
        if keys.is_empty() {
            return Ok(());
        }
        // Layout round 12: the endnote separator after the body text takes no space
        // before (reference PDF: Normal space before 0 / 6 / 12 pt with body lines of 1 /
        // 1.3 / 1.5 lines — the first endnote stays where it is with 0).
        let before = self.sep_before.min(self.sep_h);
        let mut sep = Band::empty(self.sep_h - before);
        sep.items.push(PageItem::Rule {
            x1: 0.0,
            y1: self.sep_rule - before,
            x2: 144.0,
            y2: self.sep_rule - before,
            width: 0.5,
            color: Color::BLACK,
            style: "single".into(),
        });
        self.place_band(ctx, &sep)?;
        for key in keys {
            let blocks = ctx.doc.endnotes.get(&key.1).cloned().unwrap_or_default();
            let mark = ctx.notes.get(&key).cloned();
            let st = stack_note(ctx, key, &blocks, self.col_w(), mark.as_deref())?;
            let mut last_bottom = 0.0f32;
            for (top, band) in &st.bands {
                // Keep the vertical gaps between bands (paragraph spacing).
                self.y += (top - last_bottom).max(0.0);
                let mut b = band.clone();
                b.set_other();
                self.place_band(ctx, &b)?;
                last_bottom = top + band.h;
            }
            self.y += (st.h - last_bottom).max(0.0);
        }
        Ok(())
    }
}

/// Before compatibility mode 15 the space after a paragraph belongs to its last line: objects
/// that start in it stand beside that line (measured, layout round 19: 144 places). Lowers the
/// tops of such `zones` of the paragraph `pb`; whether there are any.
fn reach_last_line(zones: &mut [WrapZone], pb: &ParaBlock) -> bool {
    let bottom = pb.height();
    let Some(last) = pb.lines.last().filter(|l| l.brk == Brk::None) else {
        return false;
    };
    let mut any = false;
    for z in zones {
        if !z.is_band()
            && z.outline.is_none()
            && z.top >= bottom - EPS
            && z.top < bottom + pb.space_after - EPS
        {
            z.top = bottom - last.h + 0.2;
            any = true;
        }
    }
    any
}

/// Top of a picture's wrap area.
fn excl_top(e: &Excl) -> f32 {
    match e {
        Excl::Band(a, _) => *a,
        Excl::Side(z) => z.y0,
    }
}

/// Whether block `b` keeps with the next one (§17.3.1.14 keepNext): a paragraph with the
/// property, or a table whose last row keeps ([`row_keeps`]).
fn keeps_next(doc: &Document, b: &Block) -> bool {
    match b {
        Block::Paragraph(p) => crate::style::para_props(doc, p).keep_next == Some(true),
        Block::Table(t) => {
            t.props.float.is_none()
                && t.rows
                    .last()
                    .is_some_and(|r| crate::blocks::row_keep_next(doc, t, r))
        }
        Block::Opaque(_) => false,
    }
}

/// The rest of a vertically merged cell that goes on in the next column, and the last row of
/// the merge.
struct Carry {
    end: usize,
    cell: CellBox,
}

/// Height row `idx` needs for the vertically merged cells (§17.4.84) of the rows from
/// `start` on that end in it.
fn merged_need(rows: &[RowBox], start: usize, idx: usize) -> f32 {
    let mut need = 0.0f32;
    for s in start..idx {
        let above: f32 = rows[s..idx].iter().map(|r| r.h).sum();
        for c in &rows[s].cells {
            if c.rows_spanned > 1 && s + c.rows_spanned - 1 == idx {
                need = need.max(c.need() - above);
            }
        }
    }
    need
}

/// The last of the rows joined to row `idx` by vertically merged cells (§17.4.84 vMerge).
fn merge_end(rows: &[RowBox], idx: usize) -> usize {
    let joined = rows[idx..]
        .iter()
        .take_while(|r| r.cells.iter().any(|c| c.merged_below));
    (idx + joined.count()).min(rows.len() - 1)
}

/// Whether row `i` stays on the page of the row after it: the first paragraph of its first
/// cell has §17.3.1.14 keepNext, or it is a repeated header row (§17.4.78 tblHeader) of the
/// current layout. Measured black-box (docs/ui/REPORT.md, layout round 17): the property on
/// the second cell or on the cell's second paragraph does nothing; before compatibility mode
/// 15 a header row stays alone at the bottom of a page.
fn row_keeps(doc: &Document, t: &TableBox, i: usize) -> bool {
    let Some(r) = t.rows.get(i) else {
        return false;
    };
    let header =
        doc.modern_layout() && i + 1 < t.rows.len() && t.rows[..=i].iter().all(|r| r.header);
    r.keep_next || header
}

/// Room needed from row `from` on by the rows kept together there: those that keep
/// ([`row_keeps`]) whole, then the first part of the next one, or `tail` after the last row.
/// Stops once it is more than `full`.
fn rows_need(doc: &Document, t: &TableBox, from: usize, tail: f32, full: f32) -> f32 {
    let mut need = 0.0;
    for (i, r) in t.rows.iter().enumerate().skip(from) {
        if !row_keeps(doc, t, i) || r.h > full {
            return need + crate::blocks::row_head(r);
        }
        need += r.h;
        if need > full {
            return need;
        }
    }
    need + tail
}

/// Whether widow / orphan control (§17.3.1.44) keeps line `i` of a note with the line above
/// it: the first two and the last two lines of each paragraph. Measured black-box
/// (docs/ui/REPORT.md, layout round 17: notes of 1–20 lines, 73 places): a note of three
/// lines is never parted, one of four only 2 + 2, one of six 4 + 2 where five would fit.
fn note_tied(bands: &[(f32, Band)], i: usize) -> bool {
    let source = |k: usize| {
        bands
            .get(k)
            .filter(|(_, b)| b.widow_control)
            .and_then(|(_, b)| b.lines.first())
            .map(|l| l.source)
    };
    let Some(here) = source(i) else {
        return false;
    };
    let same = |k: Option<usize>| k.and_then(source) == Some(here);
    same(i.checked_sub(1)) && (!same(i.checked_sub(2)) || !same(Some(i + 1)))
}

/// Height of the lines of a note from line `from` on that stay together ([`note_tied`]).
fn note_head(bands: &[(f32, Band)], from: usize) -> f32 {
    let Some((top, _)) = bands.get(from) else {
        return 0.0;
    };
    let mut last = from;
    while note_tied(bands, last + 1) {
        last += 1;
    }
    bands[last].0 - top + bands[last].1.h
}

/// Room a block needs with the blocks kept with it (ECMA-376 Part 1, §17.3.1.14 keepNext).
#[derive(Default)]
struct Keep {
    /// Height of the whole chain up to the lines of its last block that must share the page.
    total: Option<f32>,
    /// Paragraphs of the chain that may split instead: the height up to their end, and the
    /// height needed when that is more than the room left.
    stops: Vec<(f32, f32)>,
    /// `total` and `stops` with the room of the chain's footnotes, when it has some. The chain
    /// moves when it does not fit either way (measured, 1752 places per mode).
    noted: Option<f32>,
    noted_stops: Vec<(f32, f32)>,
    /// The chain's footnotes.
    notes: Vec<NoteKey>,
    /// Height the blocks below a paragraph that may split need with its last lines, and
    /// their footnotes.
    after: Option<(f32, Vec<NoteKey>)>,
}

impl Keep {
    /// The chain ends after `total`, with the room `foot` of its footnotes `notes`.
    fn ends(self, total: f32, foot: f32, notes: Vec<NoteKey>) -> Self {
        Self {
            total: Some(total),
            noted: (foot > 0.0).then_some(total + foot),
            notes,
            ..self
        }
    }

    /// The height that must fit in `room`, without the footnotes and with them.
    fn needs(&self, room: f32) -> (Option<f32>, Option<f32>) {
        let pick = |stops: &[(f32, f32)], total: Option<f32>| {
            let stop = stops.iter().find(|(end, _)| *end > room + EPS);
            stop.map(|(_, head)| *head).or(total)
        };
        let noted = self.noted.and_then(|t| pick(&self.noted_stops, Some(t)));
        (pick(&self.stops, self.total), noted)
    }
}

/// The space after `p` above the paragraph `below` (§17.3.1.9 contextualSpacing).
fn after_above(p: &ParaBlock, below: Option<&ParaBlock>) -> f32 {
    if p.contextual && below.is_some_and(|n| n.style == p.style) {
        0.0
    } else {
        p.space_after
    }
}

/// Whether a page may end inside the paragraph (§17.3.1.15 keepLines, §17.3.1.44
/// widowControl: two lines on both sides).
fn splits(p: &ParaBlock) -> bool {
    !p.keep_lines && p.lines.len() >= if p.widow_control { 4 } else { 2 }
}

/// How many lines [`kept_head`] counts.
fn kept_lines(n: &ParaBlock) -> usize {
    let lines = if n.keep_lines || (n.widow_control && n.lines.len() <= 3) {
        n.lines.len()
    } else if n.widow_control {
        2
    } else {
        1
    };
    lines.min(n.lines.len())
}

/// The notes referenced in `lines`, in order.
fn note_keys(lines: &[Band]) -> Vec<NoteKey> {
    lines.iter().flat_map(|l| l.notes.iter().copied()).collect()
}

/// Height of the lines of the paragraph after a §17.3.1.14 keepNext paragraph that must
/// share its page: the whole paragraph with §17.3.1.15 keepLines, the lines its own
/// §17.3.1.44 widow control would put on a page (all of a paragraph of up to three lines,
/// else two), else the first line. Measured black-box in the reference word processor
/// (r13-04: an article heading before a three-line keepLines clause moves with it;
/// docs/ui/REPORT.md "Dàn trang vòng 13").
fn kept_head(n: &ParaBlock, noted: bool) -> f32 {
    let kept = &n.lines[..kept_lines(n)];
    kept.iter().map(|l| l.h).sum::<f32>() - loose_end(kept, noted)
}

/// Extra line spacing below the last of `lines`, which may pass the bottom margin with kept
/// paragraphs as well (§17.3.1.33 line; measured, layout round 17: 360 positions of lines at
/// 1.5 spacing), unless `noted`: a footnote area it must stay clear of.
fn loose_end(lines: &[Band], noted: bool) -> f32 {
    match lines.last() {
        Some(l) if !noted => l.h - l.text_h,
        _ => 0.0,
    }
}

/// A drop cap paragraph's lines stacked into one band, with its text width.
fn pending_drop(pb: &ParaBlock, base: u32) -> PendingDrop {
    let mut band = Band::empty(pb.height());
    let mut top = 0.0;
    let mut width = 0.0f32;
    for b in &pb.lines {
        for l in &b.lines {
            for f in &l.fragments {
                width = width.max(f.x + f.width);
            }
        }
        band.absorb(b.translated(0.0, top));
        top += b.h;
    }
    PendingDrop {
        band,
        base,
        width,
        frame: pb.frame.unwrap_or(FrameProps {
            drop_cap: DropCap::Drop,
            lines: 3,
            h_space: Twips(0),
            text_anchor: false,
        }),
    }
}

/// The shaped number `n` of line numbering, in the "Line Number" character style
/// when the document defines it (ECMA-376 Part 1, §17.6.8).
fn number_band(ctx: &mut Ctx<'_>, n: u32) -> Result<Band, LayoutError> {
    let style = ctx
        .doc
        .style("LineNumber")
        .is_some()
        .then(|| "LineNumber".to_owned());
    let p = Paragraph::new(
        bo_model::ParaProps {
            space_before: Some(Twips(0)),
            space_after: Some(Twips(0)),
            indent_left: Some(Twips(0)),
            indent_right: Some(Twips(0)),
            indent_first_line: Some(Twips(0)),
            ..bo_model::ParaProps::default()
        },
        vec![bo_model::Run::text(
            n.to_string(),
            bo_model::RunProps {
                style,
                ..bo_model::RunProps::default()
            },
        )],
    );
    let saved = (ctx.note.take(), ctx.textbox.take());
    let pb = build_para(ctx, &p, 200.0, false, None);
    (ctx.note, ctx.textbox) = saved;
    let mut band = pb?
        .lines
        .into_iter()
        .next()
        .unwrap_or_else(|| Band::empty(0.0));
    band.set_other();
    Ok(band)
}

/// Header/footer lookup with inheritance from previous sections (§17.10.5 headerReference).
pub(crate) fn hf_blocks(
    doc: &bo_model::Document,
    si: usize,
    header: bool,
    variant: u8,
) -> Option<&Vec<Block>> {
    for s in doc.sections[..=si.min(doc.sections.len().saturating_sub(1))]
        .iter()
        .rev()
    {
        let set = if header { &s.headers } else { &s.footers };
        let v = match variant {
            1 => &set.first,
            2 => &set.even,
            _ => &set.default,
        };
        if let Some(b) = v {
            return Some(b);
        }
    }
    None
}

/// An empty paragraph (no text, objects or floats) that only carries its section's break.
fn is_mark_only(pb: &ParaBlock, src: Option<&Paragraph>) -> bool {
    src.is_some_and(|p| p.plain_text().is_empty())
        && pb.floats.is_empty()
        && pb.deco.is_none()
        && pb.lines.len() == 1
        && pb
            .lines
            .iter()
            .all(|l| l.items.is_empty() && l.brk == Brk::None)
}

/// Height of the footnote / endnote separator paragraph (ECMA-376 Part 1, §17.11.23
/// separator) and the offset of its rule from its top. The reference word processor lays
/// the separator out as an ordinary paragraph — the document's Normal font and space
/// before, single line, no space after (the paragraph it writes for the separator) — and
/// draws the rule a quarter of the text ascent above the baseline (measured black-box,
/// docs/ui/REPORT.md "Dàn trang vòng 3": Times New Roman 14 pt with 6 pt before reserves
/// 22.1 pt, Calibri 11 pt 13.4 pt). A file's own separator paragraph counts with all its
/// spacing and its font size (layout round 20, 18 files).
pub(crate) fn note_separator(ctx: &mut Ctx<'_>) -> Result<(f32, f32, f32), LayoutError> {
    if ctx.doc.footnotes.is_empty() && ctx.doc.endnotes.is_empty() {
        return Ok((NOTE_SEPARATOR, NOTE_SEPARATOR / 2.0, 0.0));
    }
    let own = ctx.doc.note_separator.as_deref().cloned();
    let p = own.unwrap_or_else(|| {
        Paragraph::new(
            bo_model::ParaProps {
                space_after: Some(Twips(0)),
                line_spacing: Some(bo_model::LineSpacing::Auto(240)),
                ..Default::default()
            },
            Vec::new(),
        )
    });
    let (next_id, origin, note) = (ctx.next_id, ctx.id_origin, ctx.note.take());
    let pb = crate::blocks::build_para(ctx, &p, 400.0, false, None);
    (ctx.next_id, ctx.id_origin, ctx.note) = (next_id, origin, note);
    let pb = pb?;
    let Some(line) = pb.lines.first().and_then(|b| b.lines.first()) else {
        return Ok((NOTE_SEPARATOR, NOTE_SEPARATOR / 2.0, 0.0));
    };
    let ascent = line.baseline - line.top;
    let h = pb.space_before + pb.height() + pb.space_after;
    Ok((h, pb.space_before + ascent * 0.74, pb.space_before))
}

/// Section `si` ends with endnotes: §17.11.22 pos sectEnd without §17.11.16 noEndnote.
fn prints_endnotes(doc: &Document, si: usize) -> bool {
    doc.endnote_props(si).pos == Some(NotePos::SectEnd)
        && doc.sections.get(si).is_some_and(|s| !s.layout.no_endnote)
}

#[cfg(test)]
mod tests {
    use super::{balanced_notes_height, plan_notes};

    fn notes(counts: &[usize]) -> Vec<Vec<f32>> {
        counts.iter().map(|&n| vec![10.0; n]).collect()
    }

    /// The two footnote areas measured in the reference (layout rounds 14–15): r14-24,
    /// notes of 4, 4, 4 and 3 lines in three columns take six lines per column (five would
    /// leave a single line of a note at a column bottom or top); r14-15, 7, 4 and 3 lines
    /// in two columns take seven.
    #[test]
    fn notes_flow_balanced_with_widow_control() {
        let r24 = notes(&[4, 4, 4, 3]);
        assert!((balanced_notes_height(&r24, 3) - 60.0).abs() < 0.01);
        let (pieces, over, _) = plan_notes(&r24, 3, 60.0, true).unwrap();
        assert!(over.is_none());
        let cols: Vec<(usize, usize, usize, usize)> = pieces
            .iter()
            .map(|p| (p.note, p.from, p.to, p.col))
            .collect();
        assert_eq!(
            cols,
            [
                (0, 0, 4, 0),
                (1, 0, 2, 0),
                (1, 2, 4, 1),
                (2, 0, 4, 1),
                (3, 0, 3, 2)
            ]
        );
        let r15 = notes(&[7, 4, 3]);
        assert!((balanced_notes_height(&r15, 2) - 70.0).abs() < 0.01);
        // Too little room: the rest continues on the next page.
        let (_, over, _) = plan_notes(&r15, 2, 50.0, false).unwrap();
        assert_eq!(over, Some((1, 2)));
    }
}
