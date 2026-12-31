//! Block building: paragraphs → line bands, tables → row bands, and unpaged
//! stacking of block lists (table cells, headers/footers, notes).
//!
//! A [`Band`] is a vertical slice of content that is never split across pages
//! (one line of a paragraph, one row of a nested table). Coordinates inside a
//! band are relative to its top-left corner (x = 0 is the left edge of the
//! content box the band was laid out for).

use crate::cellwrap::{stack_around, CellRoom, CellWrap, StoryState};
use crate::drawing::Float;
use crate::paragraph::{
    layout_paragraph, FieldContext, LayoutCache, ParaInput, RelLine, WrapZone, MEASURE_WIDTH,
};
use crate::style::{para_props, ListCounters};
use crate::types::{Layer, Line, LineRotation, LineSource, NoteKey, PageItem};
use crate::{LayoutError, RevisionView};
use bo_model::{
    Block, Border, Borders, CellPlace, CellVAlign, Color, Document, HeightRule, Image, ParaProps,
    Paragraph, RunContent, Table, TableGeometry, TableView, TableWidth, TextAnchor, Twips, VMerge,
};
use bo_text::FontManager;
use std::collections::HashMap;

/// Default left/right cell margin (ECMA-376 Part 1, §17.4.42 tblCellMar; application default 0.08").
pub(crate) const DEFAULT_CELL_MARGIN: f32 = 5.4;

/// Shared layout state.
pub(crate) struct Ctx<'a> {
    pub doc: &'a Document,
    pub fonts: &'a mut FontManager,
    pub cache: &'a mut LayoutCache,
    /// List counters of the main story.
    pub lists: ListCounters,
    /// List counters of headers, footers and notes.
    pub other_lists: ListCounters,
    pub notes: HashMap<NoteKey, String>,
    pub fields: FieldContext,
    pub default_tab: f32,
    /// Next body paragraph id (document order, see `bo_model::index::body_paragraphs`).
    pub next_id: u32,
    /// Id of the first paragraph of the top-level block being built: body lines carry
    /// ids relative to it so a built block can be placed again under another id.
    pub id_origin: u32,
    /// Endnote ids in order of first reference.
    pub endnote_order: Vec<i32>,
    /// How tracked changes are shown.
    pub view: RevisionView,
    /// Markup filter of the all-markup view (see [`crate::MarkFilter`]).
    pub marks: crate::MarkFilter,
    /// Note being stacked and its next paragraph index (note lines carry
    /// [`LineSource::Note`]).
    pub note: Option<(NoteKey, u32)>,
    /// Text box being stacked: (index offset of the shape in its paragraph, next
    /// paragraph index); its lines carry [`LineSource::TextBox`].
    pub textbox: Option<(u32, u32)>,
    /// Line widths of a linked text-box story poured through frames of different widths
    /// (`wps:linkedTxbx`): zones in the coordinates of the next stack (y from its top,
    /// x from its left) narrowing its lines to the frame each will stand in. Taken by
    /// that stack only (nested stacks such as table cells do not see them).
    pub story_zones: Option<Vec<WrapZone>>,
    /// Objects the text of the next stack, a table cell, flows around. Taken by that stack
    /// only, as [`Ctx::story_zones`].
    pub cell_wrap: Option<CellWrap>,
    /// Shading behind the paragraphs being stacked (a table cell's fill): auto-coloured
    /// text on a dark one is drawn white (see `crate::style::auto_text_on`).
    pub background: Option<Color>,
    /// The blocks laid out are inside a table cell.
    pub in_cell: bool,
    /// The blocks laid out are vertical text of a box or a cell.
    pub vertical: bool,
    /// Line pitch of the section's document grid (§17.6.5 docGrid `lines` /
    /// `linesAndChars`) for the body paragraphs being built, in points.
    pub line_grid: Option<f32>,
    /// Extra advance of every character of the body paragraphs being built in a section
    /// with a character grid (§17.6.5 docGrid `linesAndChars`, `w:charSpace` / 4096 pt).
    pub char_grid: crate::paragraph::CharGrid,
}

/// Break requested after a band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Brk {
    None,
    Page,
    Column,
}

/// Unsplittable slice of content.
#[derive(Debug, Clone)]
pub(crate) struct Band {
    pub h: f32,
    /// Height that must stay clear of top-and-bottom wrapped objects (§20.4.2.19
    /// wrapTopAndBottom): `h` but for lines whose extra line spacing may overlap them.
    pub text_h: f32,
    pub lines: Vec<Line>,
    pub items: Vec<PageItem>,
    pub notes: Vec<NoteKey>,
    pub brk: Brk,
    /// A text line of a paragraph with widow control (§17.3.1.44 widowControl): a
    /// table row split keeps at least two of its lines on each side.
    pub widow_control: bool,
    /// See [`RelLine::hyphenated`].
    pub hyphenated: bool,
    /// Space after its paragraph below the last line in a table cell: a page takes that
    /// line only with it (measured, layout round 17: 216 rows split between two pages).
    pub after: f32,
}

impl Band {
    pub fn empty(h: f32) -> Band {
        Band {
            h,
            text_h: h,
            lines: Vec::new(),
            items: Vec::new(),
            notes: Vec::new(),
            brk: Brk::None,
            widow_control: false,
            hyphenated: false,
            after: 0.0,
        }
    }

    /// Copy moved by (`dx`, `dy`).
    pub fn translated(&self, dx: f32, dy: f32) -> Band {
        self.translated_ids(dx, dy, 0)
    }

    /// Copy moved by (`dx`, `dy`) whose relative body ids are rebased on `base`.
    pub fn translated_ids(&self, dx: f32, dy: f32, base: u32) -> Band {
        let mut b = self.clone();
        for l in &mut b.lines {
            l.translate(dx, dy);
            l.source.rebase(base);
        }
        for i in &mut b.items {
            i.translate(dx, dy);
            if let Some(s) = i.source_mut() {
                s.rebase(base);
            }
        }
        b
    }

    /// Mark all body lines as non-body (repeated header rows, notes, headers); note
    /// lines keep their note source.
    pub fn set_other(&mut self) {
        for l in &mut self.lines {
            l.source.detach();
        }
        for i in &mut self.items {
            if let Some(s) = i.source_mut() {
                s.detach();
            }
        }
    }

    /// Append another band's content (already positioned in this band's space).
    pub fn absorb(&mut self, other: Band) {
        self.lines.extend(other.lines);
        self.items.extend(other.items);
        self.notes.extend(other.notes);
    }
}

/// Paragraph decoration (ECMA-376 Part 1, §17.3.1.24 pBdr, §17.3.1.31 shd).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Deco {
    pub shading: Option<Color>,
    /// Screen pattern of the shading (§17.18.78).
    pub pattern: Option<crate::ShadePattern>,
    pub borders: Option<Borders>,
    pub x0: f32,
    pub x1: f32,
}

/// A laid-out paragraph ready for placement.
#[derive(Clone)]
pub(crate) struct ParaBlock {
    pub lines: Vec<Band>,
    pub space_before: f32,
    pub space_after: f32,
    pub page_break_before: bool,
    pub keep_next: bool,
    pub keep_lines: bool,
    pub widow_control: bool,
    pub contextual: bool,
    pub style: Option<String>,
    pub deco: Option<Deco>,
    pub floats: Vec<Float>,
    /// Depends only on the paragraph and the width: no list label, fields or note
    /// references (so it can be reused by the incremental layout).
    pub pure: bool,
    /// List label (kept to lay the paragraph out again around wrapped pictures).
    pub label: Option<(String, bo_model::RunProps, String)>,
    /// Drop cap frame (ECMA-376 Part 1, §17.3.1.11 framePr `w:dropCap`).
    pub frame: Option<bo_model::FrameProps>,
    /// Floating paragraph frame, distinct from a drop cap.
    pub floating_frame: Option<Box<bo_model::FloatingFrame>>,
    /// Lines counted by line numbering (§17.3.1.35 suppressLineNumbers off).
    pub numbered: bool,
    /// Width the lines were laid out for (columns of unequal width lay it out again).
    pub width: f32,
}

impl ParaBlock {
    pub fn height(&self) -> f32 {
        self.lines.iter().map(|b| b.h).sum()
    }
}

/// Natural width of a paragraph frame before applying the column width limit.
pub(crate) fn auto_frame_width(doc: &Document, paragraph: &ParaBlock, source: &Paragraph) -> f32 {
    let props = para_props(doc, source);
    let indent = props.indent_left.map_or(0.0, Twips::to_pt).max(0.0)
        + props.indent_right.map_or(0.0, Twips::to_pt).max(0.0)
        + props.indent_first_line.map_or(0.0, Twips::to_pt).max(0.0);
    paragraph
        .lines
        .iter()
        .flat_map(|band| &band.lines)
        .map(|line| {
            let left = line
                .fragments
                .iter()
                .map(|f| f.x)
                .fold(f32::INFINITY, f32::min);
            let right = line
                .fragments
                .iter()
                .map(|f| f.x + f.width)
                .fold(f32::NEG_INFINITY, f32::max);
            if left.is_finite() && right.is_finite() {
                (right - left).max(0.0) + indent
            } else {
                indent
            }
        })
        .fold(0.0f32, f32::max)
}

/// Crop fractions l,t,r,b from `a:srcRect` (1/1000 of a percent, DrawingML §20.1.8.55).
pub(crate) fn crop_of(img: &Image) -> Option<[f32; 4]> {
    // The display image of a flipped picture is the mirrored media (§20.1.7.6 xfrm
    // flipH / flipV): the crop is applied to the mirrored picture, so its sides swap.
    let (fh, fv) = img
        .format
        .as_deref()
        .map_or((false, false), |f| (f.flip_h, f.flip_v));
    img.crop.map(|c| {
        let [l, t, r, b] = c.map(|v| v as f32 / 100_000.0);
        let (l, r) = if fh { (r, l) } else { (l, r) };
        let (t, b) = if fv { (b, t) } else { (t, b) };
        [l, t, r, b]
    })
}

/// Rotation in degrees from `a:xfrm/@rot` (60 000ths of a degree, §20.1.7.6).
pub(crate) fn rotation_of(img: &Image) -> f32 {
    img.rotation as f32 / 60_000.0
}

fn rel_line_band(rl: &RelLine, source: LineSource) -> Band {
    let fragments = rl
        .fragments
        .iter()
        .cloned()
        .map(|mut f| {
            f.y = rl.baseline;
            f
        })
        .collect();
    let mut items = Vec::new();
    for &(x, w, color, pattern) in &rl.highlights {
        items.push(PageItem::Rect {
            x,
            y: rl.baseline - rl.ascent,
            w,
            h: rl.ascent + rl.descent,
            color,
            layer: Layer::Back,
            pattern,
        });
    }
    // §17.3.2.4 bdr: a box around the run, `space` points away from the text.
    for (x, w, b) in &rl.borders {
        let pad = b.space as f32;
        let (x0, x1) = (x - pad, x + w + pad);
        let (y0, y1) = (rl.baseline - rl.ascent, rl.baseline + rl.descent);
        let width = (b.size as f32 / 8.0).max(0.25);
        let color = b.color.unwrap_or(bo_model::Color::BLACK);
        for (a, bb, c, d) in [
            (x0, y0, x1, y0),
            (x0, y1, x1, y1),
            (x0, y0, x0, y1),
            (x1, y0, x1, y1),
        ] {
            items.push(PageItem::Rule {
                x1: a,
                y1: bb,
                x2: c,
                y2: d,
                width,
                color,
                style: b.style.clone(),
            });
        }
    }
    let mut boxed = Vec::new();
    for o in &rl.objects {
        let y = rl.baseline - o.h;
        if let Some(d) = &o.drawing {
            // Inline shape / text box (its text lines follow the paragraph line).
            let para = match source {
                LineSource::Body(id) => Some(id),
                _ => None,
            };
            let (its, lines) = d.placed(o.x, y, para);
            items.extend(its);
            boxed.extend(lines);
        } else {
            // Round 19: with its picture style (border, effects).
            // Inside the room its effects take (§20.4.2.6 effectExtent).
            let [el, et, er, eb] = crate::picstyle::extent_pt(&o.image);
            let mut pics = crate::picstyle::picture_items(
                &o.image,
                o.x + el,
                y + et,
                (o.w - el - er).max(0.1),
                (o.h - et - eb).max(0.1),
                Layer::Front,
                1.0,
                0,
            );
            if matches!(source, LineSource::Body(_)) {
                crate::picstyle::mark_body(&mut pics);
            }
            items.extend(pics);
        }
        // A tracked picture is framed in its author's colour, a deleted one crossed out.
        if let Some((color, deleted)) = o.revision {
            let (x0, y0, x1, y1) = (o.x, y, o.x + o.w, rl.baseline);
            let mut seg = |a: f32, b: f32, c: f32, d: f32| {
                items.push(PageItem::Rule {
                    x1: a,
                    y1: b,
                    x2: c,
                    y2: d,
                    width: 1.5,
                    color,
                    style: "single".into(),
                });
            };
            seg(x0, y0, x1, y0);
            seg(x0, y1, x1, y1);
            seg(x0, y0, x0, y1);
            seg(x1, y0, x1, y1);
            if deleted {
                seg(x0, y0, x1, y1);
                seg(x0, y1, x1, y0);
            }
        }
    }
    let mut lines = vec![Line {
        top: 0.0,
        height: rl.height,
        baseline: rl.baseline,
        fragments,
        source,
        start: rl.start,
        end: rl.end,
        carets: rl.carets.clone(),
        rotation: None,
        clip: None,
        cell: None,
    }];
    lines.extend(boxed);
    Band {
        h: rl.height,
        text_h: rl.text_h,
        lines,
        items,
        notes: rl.notes.clone(),
        brk: if rl.page_break_after {
            Brk::Page
        } else if rl.column_break_after {
            Brk::Column
        } else {
            Brk::None
        },
        widow_control: false,
        hyphenated: rl.hyphenated,
        after: 0.0,
    }
}

/// A line of single / multiple spacing in a section with a document grid (§17.6.5 docGrid
/// `lines`, §17.3.1.32 snapToGrid): it takes as many grid lines as its single-spaced
/// height needs, times the multiple, with the text centred in it. Measured black-box in
/// the reference word processor (docs/ui/REPORT.md "Dàn trang vòng 14", `grid-*`: pitch
/// 23.25 pt, Times New Roman / Calibri 8–28 pt at 1 / 1.15 / 1.5 / 2 lines: steps of
/// 23.25 / 26.74 / 34.88 / 46.5 pt, 28 pt text two grid lines, baselines within 0.1 pt);
/// exact spacing keeps its height.
fn grid_line(l: &RelLine, pitch: f32, v: u32) -> RelLine {
    let m = (v as f32 / 240.0).max(0.0);
    // Single-spaced height of the line (its text and objects).
    let natural = l.text_h.min(l.height).max(0.0);
    let n = ((natural - 0.01) / pitch).ceil().max(1.0);
    let h = pitch * n * m.max(1.0);
    let single_base = if m < 1.0 && m > 0.0 {
        l.baseline / m
    } else {
        l.baseline
    };
    RelLine {
        height: h,
        text_h: natural.min(h),
        baseline: (h - natural) / 2.0 + single_base,
        ..l.clone()
    }
}

/// Lay out one paragraph for a content box of `width` points.
pub(crate) fn build_para(
    ctx: &mut Ctx<'_>,
    p: &Paragraph,
    width: f32,
    body: bool,
    note_mark: Option<&str>,
) -> Result<ParaBlock, LayoutError> {
    let props = para_props(ctx.doc, p);
    let label = {
        let lists = if body {
            &mut ctx.lists
        } else {
            &mut ctx.other_lists
        };
        props
            .num
            .and_then(|n| crate::style::file_label(lists, ctx.doc, n))
    };
    let pure = props.num.is_none()
        && !p.runs.iter().any(|r| {
            r.content.iter().any(|c| {
                matches!(
                    c,
                    RunContent::Field { .. }
                        | RunContent::FootnoteRef(_)
                        | RunContent::EndnoteRef(_)
                )
            })
        });
    let source = if body {
        let id = ctx.next_id - ctx.id_origin;
        ctx.next_id += 1;
        LineSource::Body(id)
    } else if let Some(((endnote, id), next)) = ctx.note.as_mut() {
        let para = *next;
        *next += 1;
        LineSource::Note {
            endnote: *endnote,
            id: *id,
            para,
        }
    } else if let Some((at, next)) = ctx.textbox.as_mut() {
        let sub = *next;
        *next += 1;
        LineSource::TextBox {
            para: 0,
            at: *at,
            sub,
        }
    } else {
        LineSource::Other
    };
    para_block(ctx, p, props, label, source, width, note_mark, pure, &[])
}

/// Lay a top-level body paragraph out again so that its lines flow around wrapped
/// pictures (same list label and id as `pb`, built by [`build_para`]).
pub(crate) fn rewrap_para(
    ctx: &mut Ctx<'_>,
    p: &Paragraph,
    pb: &ParaBlock,
    width: f32,
    zones: &[WrapZone],
) -> Result<ParaBlock, LayoutError> {
    let props = para_props(ctx.doc, p);
    let source = LineSource::Body(0);
    para_block(
        ctx,
        p,
        props,
        pb.label.clone(),
        source,
        width,
        None,
        pb.pure,
        zones,
    )
}

/// Lay a paragraph of a text-box story out again within `zones`, its lines keeping the
/// source (text box, note, …) and list label they were built with.
fn rewrap_story_para(
    ctx: &mut Ctx<'_>,
    p: &Paragraph,
    pb: &ParaBlock,
    width: f32,
    zones: &[WrapZone],
) -> Result<ParaBlock, LayoutError> {
    let props = para_props(ctx.doc, p);
    let source = pb
        .lines
        .iter()
        .flat_map(|band| band.lines.iter())
        .map(|l| l.source)
        .next()
        .unwrap_or(LineSource::Other);
    para_block(
        ctx,
        p,
        props,
        pb.label.clone(),
        source,
        width,
        None,
        pb.pure,
        zones,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn para_block(
    ctx: &mut Ctx<'_>,
    p: &Paragraph,
    props: bo_model::ParaProps,
    label: Option<(String, bo_model::RunProps, String)>,
    source: LineSource,
    width: f32,
    note_mark: Option<&str>,
    pure: bool,
    wrap: &[WrapZone],
) -> Result<ParaBlock, LayoutError> {
    let floating_frame = props.floating_frame.clone();
    let char_grid = if props.snap_to_grid.unwrap_or(true) && matches!(source, LineSource::Body(_)) {
        ctx.char_grid
    } else {
        crate::paragraph::CharGrid::None
    };
    let inp = ParaInput {
        doc: ctx.doc,
        para: p,
        props,
        label: label.clone(),
        width,
        fields: ctx.fields,
        default_tab: ctx.default_tab,
        in_cell: ctx.in_cell,
        vertical: ctx.vertical,
        note_numbers: &ctx.notes,
        note_mark,
        view: ctx.view,
        marks: ctx.marks,
        wrap,
        background: ctx.background,
        char_grid,
    };
    let spacing = inp.props.line_spacing.unwrap_or_default();
    let snap = inp.props.snap_to_grid.unwrap_or(true);
    let pl = layout_paragraph(&inp, ctx.fonts, ctx.cache)?;
    let grid = ctx
        .line_grid
        .filter(|p| *p > 0.0 && snap && matches!(source, LineSource::Body(_)));
    let mut lines: Vec<Band> = pl
        .lines
        .iter()
        .map(|l| match (grid, spacing) {
            (Some(pitch), bo_model::LineSpacing::Auto(v)) => {
                rel_line_band(&grid_line(l, pitch, v), source)
            }
            _ => rel_line_band(l, source),
        })
        .collect();
    // The box takes room above the first line and below the last (§17.3.1.24 pBdr):
    // the line and its `w:space` (and the shadow's band), measured black-box in the
    // reference word processor's PDF export (docs/ui/REPORT.md "Dàn trang vòng 6").
    if let Some(b) = &pl.borders {
        let (top, bottom) = box_room(b);
        if top > 0.0 {
            if let Some(first) = lines.first_mut() {
                let mut moved = first.translated(0.0, top);
                moved.h += top;
                moved.text_h += top;
                *first = moved;
            }
        }
        if let Some(last) = lines.last_mut().filter(|_| bottom > 0.0) {
            last.h += bottom;
            last.text_h += bottom;
        }
    }
    let visible_borders = pl.borders.as_ref().is_some_and(|b| {
        [&b.top, &b.left, &b.bottom, &b.right]
            .iter()
            .any(|e| e.as_ref().is_some_and(Border::is_visible))
    });
    let deco = (pl.shading.is_some() || visible_borders).then(|| Deco {
        shading: pl.shading,
        pattern: pl.shading_pattern,
        borders: pl.borders.clone(),
        x0: pl.indent_left,
        x1: width - pl.indent_right,
    });
    Ok(ParaBlock {
        lines,
        space_before: pl.space_before,
        space_after: pl.space_after,
        page_break_before: pl.page_break_before,
        keep_next: pl.keep_next,
        keep_lines: pl.keep_lines,
        widow_control: pl.widow_control,
        contextual: pl.contextual_spacing,
        style: pl.style.clone(),
        deco,
        floats: pl
            .floats
            .iter()
            .cloned()
            .map(|mut f| {
                f.para = match source {
                    LineSource::Body(id) => Some(id),
                    _ => None,
                };
                f
            })
            .collect(),
        pure,
        label,
        frame: pl.frame,
        floating_frame,
        width,
        numbered: pl.numbered,
    })
}

/// Width in points of a border (`w:sz` is in eighths of a point, §17.3.4).
pub(crate) fn border_width(b: &Border) -> f32 {
    (b.size as f32 / 8.0).max(0.25)
}

fn rule(b: &Border, x1: f32, y1: f32, x2: f32, y2: f32) -> PageItem {
    PageItem::Rule {
        x1,
        y1,
        x2,
        y2,
        width: border_width(b),
        color: b.color.unwrap_or(Color::BLACK),
        style: b.style.clone(),
    }
}

impl Deco {
    /// Outer horizontal edges of a paragraph border, including its shadow.
    pub(crate) fn border_outer_x(&self) -> Option<(f32, f32)> {
        let borders = self.borders.as_ref()?;
        let left = edge(borders.left.as_ref());
        let right = edge(borders.right.as_ref());
        let x0 = self.x0 - left.as_ref().map_or(0.0, |(b, w)| b.space as f32 + 1.4 + w);
        let x1 = self.x1
            + right.as_ref().map_or(0.0, |(b, w)| {
                b.space as f32 + 1.5 + w + if b.shadow { *w } else { 0.0 }
            });
        Some((x0, x1))
    }

    /// Visible box lines (top, left, bottom or right).
    fn has_box(&self) -> bool {
        self.borders.as_ref().is_some_and(|b| {
            [&b.top, &b.left, &b.bottom, &b.right]
                .iter()
                .any(|e| e.as_ref().is_some_and(Border::is_visible))
        })
    }

    /// Whether the next paragraph shares this one's box (§17.3.1.24 pBdr: consecutive
    /// paragraphs with identical borders and indents form one box, the `w:between` line
    /// separating them) or, without a box, its shading (§17.3.1.31) — measured black-box
    /// in the reference word processor's PDF export (docs/ui/REPORT.md "Dàn trang vòng 7"):
    /// another indent or border size starts a new box.
    pub(crate) fn groups_with(&self, next: &Deco) -> bool {
        (self.x0 - next.x0).abs() < 0.01
            && (self.x1 - next.x1).abs() < 0.01
            && self.borders == next.borders
            && (self.has_box()
                || (self.shading.is_some()
                    && self.shading == next.shading
                    && self.pattern == next.pattern))
    }

    /// Horizontal extent of the shading: the text column grown to the inner edges of the
    /// box lines (`w:space` + 1.4 pt left, + 1.5 pt right; 1.44 / 1.57 pt without lines in
    /// the reference export).
    fn shade_x(&self) -> (f32, f32) {
        let side =
            |e: Option<&Border>| e.filter(|e| e.is_visible()).map_or(0.0, |e| e.space as f32);
        let b = self.borders.as_ref();
        (
            self.x0 - side(b.and_then(|b| b.left.as_ref())) - 1.4,
            self.x1 + side(b.and_then(|b| b.right.as_ref())) + 1.5,
        )
    }
}

/// Place of a paragraph segment in a group of paragraphs sharing a box (see
/// [`Deco::groups_with`]).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Joined {
    /// The paragraph above shares the box: no top line (the `between` line instead);
    /// sides and shading start at `from` (the end of the paragraph above, so they run
    /// through the spacing between the two).
    pub above: bool,
    /// Top of the sides / shading when `above` (≤ the segment top).
    pub from: f32,
    /// The shading runs from `from` too (same shading as the paragraph above).
    pub shade_from: bool,
    /// The paragraph below shares the box: no bottom line.
    pub below: bool,
}

/// Shading and border items of a paragraph segment spanning `y0..y1` in a group of
/// paragraphs sharing a box.
pub(crate) fn deco_items_joined(d: &Deco, y0: f32, y1: f32, j: Joined, out: &mut Vec<PageItem>) {
    if let Some(color) = d.shading {
        let (x0, x1) = d.shade_x();
        let top = if j.above && j.shade_from { j.from } else { y0 };
        out.push(PageItem::Rect {
            x: x0,
            y: top,
            w: (x1 - x0).max(0.0),
            h: (y1 - top).max(0.0),
            color,
            layer: Layer::Back,
            pattern: d.pattern,
        });
    }
    if let Some(b) = &d.borders {
        box_items(b, d, y0, y1, j, out);
    }
}

/// Room of the `w:between` line (§17.3.1.24): above a paragraph joined to the one
/// above, the line and its `w:space`; below a paragraph joined to the one below, the
/// `w:space` — the line sits after the spacing between the two (measured black-box,
/// docs/ui/REPORT.md "Dàn trang vòng 7").
fn between_room(b: &Borders) -> (f32, f32) {
    edge(b.inside_h.as_ref()).map_or((0.0, 0.0), |(e, x)| {
        let space = e.space as f32;
        (x + space, space)
    })
}

/// `pb` with its box room changed for a group of paragraphs sharing a box: a paragraph
/// joined above loses the top line's room for the `between` line's, one joined below
/// the bottom line's for the `between` space.
pub(crate) fn regroup(pb: &ParaBlock, above: bool, below: bool) -> ParaBlock {
    let mut out = pb.clone();
    let Some(b) = pb.deco.as_ref().and_then(|d| d.borders.as_ref()) else {
        return out;
    };
    let (top, bottom) = box_room(b);
    let (b_top, b_bottom) = between_room(b);
    if above {
        if let Some(first) = out.lines.first_mut() {
            let dy = b_top - top;
            let mut moved = first.translated(0.0, dy);
            moved.h += dy;
            moved.text_h += dy;
            *first = moved;
        }
    }
    if below {
        if let Some(last) = out.lines.last_mut() {
            let dy = b_bottom - bottom;
            last.h += dy;
            last.text_h += dy;
        }
    }
    out
}

/// Distance across a border line as drawn (`double`: two strokes and the gap between).
fn border_extent(b: &Border) -> f32 {
    let w = border_width(b);
    match b.style.as_str() {
        "double" => 3.0 * w,
        "thick" => 1.5 * w,
        _ => w,
    }
}

/// Visible edge with its drawn extent.
fn edge(e: Option<&Border>) -> Option<(Border, f32)> {
    e.cloned().filter(Border::is_visible).map(|b| {
        let x = border_extent(&b);
        (b, x)
    })
}

/// Whether a paragraph box has a shadow (§17.18.2 CT_Border `w:shadow` on its right or
/// bottom edge).
fn box_shadow(b: &Borders) -> bool {
    [&b.right, &b.bottom]
        .iter()
        .any(|e| e.as_ref().is_some_and(|e| e.shadow && e.is_visible()))
}

/// Room a paragraph box takes above its first line and below its last: line extent +
/// `w:space`, and the line extent again for a shadowed box.
pub(crate) fn box_room(b: &Borders) -> (f32, f32) {
    let shadow = box_shadow(b);
    let room = |e: Option<&Border>| {
        edge(e).map_or(0.0, |(b, x)| {
            x + b.space as f32 + if shadow { x } else { 0.0 }
        })
    };
    (room(b.top.as_ref()), room(b.bottom.as_ref()))
}

/// Lines of a paragraph box (§17.3.1.24 pBdr) around a segment `y0..y1` (its room
/// above / below included, see [`box_room`]), as the reference word processor exports
/// them: the top line's outer edge on the segment top (one line extent lower with a
/// shadow), the bottom one's on the segment bottom (one extent higher with a shadow);
/// the left line's inner edge `w:space` + 1.4 pt left of the text, the right one's
/// `w:space` + 1.5 pt right of it; top and bottom lines run between the outer edges of
/// the side lines, side lines between the outer edges of the top and bottom ones. A
/// shadow is a black band as wide as the line right outside the right / bottom line —
/// the right one from the top line's inner edge down past the bottom band.
fn box_items(b: &Borders, d: &Deco, y0: f32, y1: f32, j: Joined, out: &mut Vec<PageItem>) {
    let shadow = box_shadow(b) && !j.above && !j.below;
    let (top, bottom, left, right) = (
        edge(b.top.as_ref()),
        edge(b.bottom.as_ref()),
        edge(b.left.as_ref()),
        edge(b.right.as_ref()),
    );
    let lift = |e: &Option<(Border, f32)>| {
        e.as_ref()
            .map_or(0.0, |(_, x)| if shadow { *x } else { 0.0 })
    };
    // Outer edges of the box.
    let yt = y0 + lift(&top);
    let yb = y1 - lift(&bottom);
    let xl = d.x0 - left.as_ref().map_or(0.0, |(b, x)| b.space as f32 + 1.4 + x);
    let xr = d.x1
        + right
            .as_ref()
            .map_or(0.0, |(b, x)| b.space as f32 + 1.5 + x);
    match &top {
        Some((e, x)) if !j.above => {
            let y = yt + x / 2.0;
            out.push(rule(e, xl, y, xr, y));
        }
        _ => {}
    }
    if j.above {
        // The `between` line on the segment top, across the box like a top line.
        if let Some((e, x)) = edge(b.inside_h.as_ref()) {
            let y = y0 + x / 2.0;
            out.push(rule(&e, xl, y, xr, y));
        }
    }
    match &bottom {
        Some((e, x)) if !j.below => {
            let y = yb - x / 2.0;
            out.push(rule(e, xl, y, xr, y));
        }
        _ => {}
    }
    // Sides run on through the spacing to the paragraph below's sides.
    let side_top = if j.above { j.from.min(yt) } else { yt };
    if let Some((e, x)) = &left {
        let xc = xl + x / 2.0;
        out.push(rule(e, xc, side_top, xc, yb));
    }
    if let Some((e, x)) = &right {
        let xc = xr - x / 2.0;
        out.push(rule(e, xc, side_top, xc, yb));
    }
    if !shadow {
        return;
    }
    let shade = |x: f32, y: f32, w: f32, h: f32| PageItem::Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
        color: Color::BLACK,
        layer: Layer::Front,
        pattern: None,
    };
    let rw = right
        .as_ref()
        .filter(|(e, _)| e.shadow)
        .map_or(0.0, |(_, x)| *x);
    let bw = bottom
        .as_ref()
        .filter(|(e, _)| e.shadow)
        .map_or(0.0, |(_, x)| *x);
    if rw > 0.0 {
        let from = yt + top.as_ref().map_or(0.0, |(_, x)| *x);
        out.push(shade(xr, from, rw, yb + bw - from));
    }
    if bw > 0.0 {
        let from = xl + left.as_ref().map_or(0.0, |(_, x)| *x);
        out.push(shade(from, yb, xr + rw - from, bw));
    }
}

/// Content stacked without pagination.
#[derive(Debug, Default, Clone)]
pub(crate) struct Stack {
    /// (top, band) pairs, top relative to the stack top.
    pub bands: Vec<(f32, Band)>,
    pub h: f32,
    /// Width a note was broken at.
    pub width: f32,
    /// Header / footer frames anchored to the page or the margins.
    pub placed: Vec<PlacedFrame>,
    /// Anchored pictures with the top of their anchor paragraph.
    pub floats: Vec<(f32, Float)>,
}

/// Stack the blocks of note `key` (its lines carry [`LineSource::Note`]).
pub(crate) fn stack_note(
    ctx: &mut Ctx<'_>,
    key: NoteKey,
    blocks: &[Block],
    width: f32,
    note_mark: Option<&str>,
) -> Result<Stack, LayoutError> {
    let saved = ctx.note.replace((key, 0));
    let st = stack_blocks(ctx, blocks, width, false, note_mark);
    ctx.note = saved;
    st
}

/// Stack `blocks` in a box `width` points wide.
pub(crate) fn stack_blocks(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    width: f32,
    body: bool,
    note_mark: Option<&str>,
) -> Result<Stack, LayoutError> {
    stack_blocks_impl(ctx, blocks, width, body, note_mark, false)
}

/// Stack a header or footer, whose floating frames do not advance its text flow; with `body`
/// its paragraphs are numbered like the body's. From compatibility mode 15 on its text flows
/// around its own objects (measured, layout round 19: 126 headers and 42 footers).
pub(crate) fn stack_header_footer(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    width: f32,
    setup: &bo_model::PageSetup,
    header: bool,
    body: bool,
) -> Result<Stack, LayoutError> {
    if !ctx.doc.modern_layout() {
        return stack_blocks_impl(ctx, blocks, width, body, None, true);
    }
    let page_h = setup.height.to_pt();
    // The tops of the page, its text area and its bottom margin seen from a story at `top`.
    let room = |top: Option<f32>| CellRoom {
        width,
        margins: (setup.margin_left.to_pt(), setup.margin_right.to_pt()),
        page: true,
        tops: top.map(|top| {
            (
                -top,
                setup.margin_top.to_pt().abs() - top,
                page_h - setup.margin_bottom.to_pt().abs() - top,
            )
        }),
    };
    let stack = |ctx: &mut Ctx<'_>, top: Option<f32>| {
        stack_around(ctx, blocks, room(top), |ctx| {
            stack_blocks_impl(ctx, blocks, width, body, None, true)
        })
    };
    if header {
        return stack(ctx, Some(setup.header.to_pt()));
    }
    // A footer stands where it would without the objects placed by the page; its text then
    // flows around them from there, past the foot of the page if need be (measured, layout
    // round 20: 42 footers).
    let before = StoryState::of(ctx);
    let first = stack(ctx, None)?;
    let by_page = first.floats.iter().any(|(_, f)| {
        f.img.anchor.as_ref().is_some_and(|a| {
            a.wrap != bo_model::Wrap::None
                && matches!(
                    a.v_relative.as_str(),
                    "page" | "topMargin" | "margin" | "bottomMargin"
                )
        })
    });
    if !by_page {
        return Ok(first);
    }
    before.restore(ctx);
    let mut st = stack(ctx, Some(page_h - setup.footer.to_pt() - first.h))?;
    st.h = first.h;
    Ok(st)
}

fn header_frame(
    doc: &Document,
    p: &Paragraph,
    inherited: bool,
) -> Option<Box<bo_model::FloatingFrame>> {
    // A paragraph's own framePr overlays its style's one attribute by attribute.
    let frame = if inherited {
        para_props(doc, p).floating_frame
    } else {
        p.props.floating_frame.clone()
    };
    // Frames anchored to the page or the margins are placed on the page by the header
    // and footer pass ([`Stack::placed`]); text-anchored ones inside the story.
    frame.filter(|f| {
        !text_anchored(f)
            || matches!(
                f.x_align.as_deref(),
                None | Some("left" | "center" | "right")
            )
    })
}

/// A header / footer frame placed in the story (both anchors `text`, the default).
fn text_anchored(f: &bo_model::FloatingFrame) -> bool {
    matches!(f.h_anchor.as_deref(), None | Some("text"))
        && matches!(f.v_anchor.as_deref(), None | Some("text"))
}

/// Bands of a header / footer frame anchored to the page or the margins (§17.3.1.11
/// framePr `w:hAnchor` / `w:vAnchor` `page` / `margin`), placed on the page once its
/// geometry is known.
#[derive(Debug, Clone)]
pub(crate) struct PlacedFrame {
    /// Bands `start..end` of the stack.
    pub start: usize,
    pub end: usize,
    pub frame: Box<bo_model::FloatingFrame>,
    /// Frame width (points).
    pub width: f32,
    /// Where the stack put the frame's top-left corner (relative to the stack).
    pub origin: (f32, f32),
}

type HeaderFrameGroup = (
    Box<bo_model::FloatingFrame>,
    f32,
    (Option<String>, bool, f32),
);

/// Measure consecutive auto-width header frames as one shared box.
fn header_auto_widths(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    width: f32,
    inherited: bool,
) -> Result<Vec<Option<f32>>, LayoutError> {
    let mut widths = vec![None; blocks.len()];
    let mut start = 0;
    while start < blocks.len() {
        let Some(Block::Paragraph(first)) = blocks.get(start) else {
            start += 1;
            continue;
        };
        let Some(frame) =
            header_frame(ctx.doc, first, inherited).filter(|f| f.width.is_none_or(|w| w.0 <= 0))
        else {
            start += 1;
            continue;
        };
        let mut end = start;
        let mut measured = 0.0f32;
        while let Some(Block::Paragraph(p)) = blocks.get(end) {
            if header_frame(ctx.doc, p, inherited).as_deref() != Some(frame.as_ref()) {
                break;
            }
            let props = para_props(ctx.doc, p);
            if props.num.is_some() {
                measured = width;
            } else {
                let pb = para_block(
                    ctx,
                    p,
                    props,
                    None,
                    LineSource::Other,
                    width,
                    None,
                    false,
                    &[],
                )?;
                measured = measured.max(auto_frame_width(ctx.doc, &pb, p));
            }
            end += 1;
        }
        // A multi-paragraph auto-width frame in a header spans the text area;
        // a single-paragraph frame sizes to its content (reference measurements).
        let measured = if end - start > 1 {
            width
        } else {
            (measured + 0.01).min(width)
        }
        .max(1.0);
        for slot in &mut widths[start..end] {
            *slot = Some(measured);
        }
        start = end;
    }
    Ok(widths)
}

fn stack_blocks_impl(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    width: f32,
    body: bool,
    note_mark: Option<&str>,
    header_footer: bool,
) -> Result<Stack, LayoutError> {
    let mut st = Stack::default();
    let story = ctx.story_zones.take();
    let mut cell = ctx.cell_wrap.take();
    let inherited_frames = header_footer
        && (ctx.doc.default_para.floating_frame.is_some()
            || ctx
                .doc
                .styles
                .styles
                .iter()
                .any(|style| style.ppr.floating_frame.is_some())
            || ctx
                .doc
                .numbering
                .abstracts
                .iter()
                .flat_map(|list| &list.levels)
                .any(|level| level.ppr.floating_frame.is_some()));
    let has_frames = header_footer
        && (inherited_frames
            || blocks.iter().any(
                |block| matches!(block, Block::Paragraph(p) if p.props.floating_frame.is_some()),
            ));
    let auto_widths = if has_frames {
        header_auto_widths(ctx, blocks, width, inherited_frames)?
    } else {
        Vec::new()
    };
    let mut y = 0.0f32;
    let mut prev: Option<(Option<String>, bool, f32)> = None;
    let mut first_para = true;
    // §17.3.1.24: the paragraph built ahead (to know whether it shares the box of the one
    // before) and the box left open by the previous paragraph (its deco, its bottom).
    let mut ahead: Option<ParaBlock> = None;
    let mut open: Option<(Deco, f32)> = None;
    let mut frame_group: Option<HeaderFrameGroup> = None;
    for (k, b) in blocks.iter().enumerate() {
        match b {
            Block::Paragraph(p) => {
                let old_y = y;
                let frame = header_footer
                    .then(|| header_frame(ctx.doc, p, inherited_frames))
                    .flatten();
                let group = frame.as_ref().and_then(|f| {
                    frame_group
                        .as_ref()
                        .filter(|(previous, _, _)| previous == f)
                        .map(|(_, offset, previous)| (*offset, previous.clone()))
                });
                let mut frame_offset = group.as_ref().map_or(0.0, |(offset, _)| *offset);
                if frame.is_none() {
                    frame_group = None;
                }
                let old_prev = frame.as_ref().and_then(|_| prev.clone());
                let old_open = frame.as_ref().and_then(|_| open.clone());
                let paragraph_width = auto_widths.get(k).copied().flatten().unwrap_or_else(|| {
                    frame
                        .as_ref()
                        .and_then(|f| f.width)
                        .filter(|w| w.0 > 0)
                        .map_or(width, Twips::to_pt)
                        .max(1.0)
                });
                // The note number mark belongs to the first paragraph of a note only.
                let mark = if first_para { note_mark } else { None };
                first_para = false;
                let pb = match ahead.take() {
                    Some(pb) => pb,
                    None => build_para(ctx, p, paragraph_width, body, mark)?,
                };
                let joined_above = open
                    .as_ref()
                    .filter(|(g, _)| pb.deco.as_ref().is_some_and(|d| g.groups_with(d)))
                    .cloned();
                let mut joined_below = false;
                if let (Some(d), Some(Block::Paragraph(np))) = (&pb.deco, blocks.get(k + 1)) {
                    let next_width =
                        if let Some(measured) = auto_widths.get(k + 1).copied().flatten() {
                            measured
                        } else if header_footer {
                            header_frame(ctx.doc, np, inherited_frames)
                                .and_then(|f| f.width)
                                .filter(|w| w.0 > 0)
                                .map_or(width, Twips::to_pt)
                                .max(1.0)
                        } else {
                            width
                        };
                    let n = build_para(ctx, np, next_width, body, None)?;
                    joined_below =
                        !n.page_break_before && n.deco.as_ref().is_some_and(|nd| d.groups_with(nd));
                    ahead = Some(n);
                }
                let pb = if joined_above.is_some() || joined_below {
                    regroup(&pb, joined_above.is_some(), joined_below)
                } else {
                    pb
                };
                let mut before = pb.space_before;
                // Objects are placed from the top of the space before that exceeds the space
                // after above (measured in table cells, layout round 19).
                let mut lead = before;
                let spacing_prev = group
                    .as_ref()
                    .map(|(_, previous)| previous)
                    .or(prev.as_ref());
                if let Some((ps, pc, pa)) = spacing_prev {
                    let mut after = *pa;
                    // §17.3.1.9 contextualSpacing: ignore spacing between paragraphs of the same style.
                    if *ps == pb.style {
                        if pb.contextual {
                            before = 0.0;
                        }
                        if *pc {
                            after = 0.0;
                        }
                    }
                    lead = (before - *pa).max(0.0);
                    before = if group.is_some() {
                        crate::flow::collapse_spacing(&mut frame_offset, *pa, after, before)
                    } else {
                        crate::flow::collapse_spacing(&mut y, *pa, after, before)
                    };
                }
                y += before + frame_offset;
                // A linked story: the paragraph broken again at the width of the frame each
                // of its lines stands in.
                let pb = match &story {
                    Some(zones) if frame.is_none() => {
                        let local: Vec<WrapZone> = zones
                            .iter()
                            .filter(|z| z.bottom > y)
                            .map(|z| WrapZone {
                                top: z.top - y,
                                bottom: z.bottom - y,
                                ..z.clone()
                            })
                            .collect();
                        if local.is_empty() {
                            pb
                        } else {
                            let again = rewrap_story_para(ctx, p, &pb, paragraph_width, &local)?;
                            if joined_above.is_some() || joined_below {
                                regroup(&again, joined_above.is_some(), joined_below)
                            } else {
                                again
                            }
                        }
                    }
                    _ => pb,
                };
                // Objects of the paragraph, and its lines around those of the cell.
                let mut tops = Vec::new();
                let pb = match &mut cell {
                    Some(c) if frame.is_none() => {
                        if !c.place(k, &pb.floats, y - lead, &st.bands, &mut tops) {
                            break;
                        }
                        let first = pb.lines.first().map_or(0.0, |l| l.text_h);
                        y = c.skip(y - lead, lead + first) + lead;
                        let local = c.zones(y, lead);
                        if local.is_empty() {
                            pb
                        } else {
                            let again = rewrap_story_para(ctx, p, &pb, paragraph_width, &local)?;
                            if joined_above.is_some() || joined_below {
                                regroup(&again, joined_above.is_some(), joined_below)
                            } else {
                                again
                            }
                        }
                    }
                    _ => pb,
                };
                let y0 = y;
                let first_idx = st.bands.len();
                // The empty paragraph that must follow a nested table at the end of a cell
                // (§17.4.65 tc) takes no room, whatever its spacing, size and borders;
                // measured, layout round 17.
                let hidden = ctx.in_cell
                    && k > 0
                    && k + 1 == blocks.len()
                    && matches!(blocks[k - 1], Block::Table(_))
                    && p.runs.iter().all(|r| r.content.is_empty())
                    && pb.label.is_none();
                if hidden {
                    y -= before + frame_offset;
                }
                for mut band in pb.lines {
                    if hidden {
                        (band.h, band.text_h) = (0.0, 0.0);
                    }
                    let h = band.h;
                    band.widow_control = pb.widow_control && !band.lines.is_empty();
                    if let Some(c) = cell.as_ref().filter(|_| !hidden) {
                        y = c.skip(y, band.text_h);
                    }
                    st.bands.push((y, band));
                    y += h;
                }
                open = None;
                if let Some(d) = pb.deco.as_ref().filter(|_| !hidden) {
                    if let Some((top, band)) = st.bands.get_mut(first_idx) {
                        let mut j = Joined {
                            above: joined_above.is_some(),
                            from: 0.0,
                            shade_from: false,
                            below: joined_below,
                        };
                        // Sides and shading run through the spacing from the paragraph above.
                        if let Some((g, end)) = &joined_above {
                            j.from = (end - *top).min(0.0);
                            j.shade_from = g.shading == d.shading && g.pattern == d.pattern;
                        }
                        let mut items = Vec::new();
                        deco_items_joined(d, 0.0, y - *top, j, &mut items);
                        band.items.extend(items);
                    }
                    if joined_below {
                        open = Some((d.clone(), y));
                    }
                }
                for (i, f) in pb.floats.into_iter().enumerate() {
                    st.floats
                        .push((tops.get(i).copied().unwrap_or(y0 - lead), f));
                }
                if !hidden {
                    y += pb.space_after;
                    let dropped = pb.contextual
                        && matches!(blocks.get(k + 1), Some(Block::Paragraph(n))
                            if n.props.style == p.props.style);
                    if let Some((_, band)) = st.bands[first_idx..].last_mut() {
                        band.after = if dropped { 0.0 } else { pb.space_after };
                    }
                }
                let frame_previous = frame
                    .as_ref()
                    .map(|_| (pb.style.clone(), pb.contextual, pb.space_after));
                prev = Some((pb.style, pb.contextual, pb.space_after));
                if let (Some(frame), Some(frame_previous)) = (frame, frame_previous) {
                    frame_group = Some((frame.clone(), y - old_y, frame_previous));
                    let dx = match frame.x_align.as_deref() {
                        Some("left") => 0.0,
                        Some("center") => (width - paragraph_width) / 2.0,
                        Some("right") => width - paragraph_width,
                        _ => frame.x.map_or(0.0, Twips::to_pt),
                    };
                    let dy = if frame.y_align.is_some() {
                        0.0
                    } else {
                        frame.y.map_or(0.0, Twips::to_pt)
                    };
                    for (top, band) in st.bands.iter_mut().skip(first_idx) {
                        *top += dy;
                        *band = band.translated(dx, 0.0);
                    }
                    if !text_anchored(&frame) {
                        st.placed.push(PlacedFrame {
                            start: first_idx,
                            end: st.bands.len(),
                            frame: frame.clone(),
                            width: paragraph_width,
                            origin: (dx, old_y + dy),
                        });
                    }
                    y = old_y;
                    prev = old_prev;
                    open = old_open;
                }
            }
            Block::Table(t) => {
                frame_group = None;
                let tb = layout_table(ctx, t, width, body)?;
                for row in &tb.rows {
                    let band = row_band(row, row.h, tb.x, false, false);
                    let h = band.h;
                    st.bands.push((y, band));
                    y += h;
                }
                prev = None;
                open = None;
            }
            Block::Opaque(_) => {
                frame_group = None;
            }
        }
    }
    st.h = y.max(cell.as_ref().map_or(0.0, |c| c.low));
    ctx.story_zones = story;
    ctx.cell_wrap = cell;
    Ok(st)
}

// ------------------------------------------------------------------ tables

thread_local! {
    /// Lay out table gridlines ([`GRID_STYLE`] rules on cell edges without a border) for a
    /// view that shows them (BlueDoc's View Gridlines); off by default, never drawn by
    /// `bo-render` (the view draws them over the page). Per thread: the engine lays out on
    /// the thread that owns it.
    static TABLE_GRID: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Style name of a table gridline rule (view only, not part of the document).
pub const GRID_STYLE: &str = "viewGrid";

/// Turn [`GRID_STYLE`] rules on or off for later layouts on this thread.
pub fn set_table_grid(on: bool) {
    TABLE_GRID.with(|g| g.set(on));
}

/// A gridline rule from (`x1`, `y1`) to (`x2`, `y2`).
fn grid_rule(x1: f32, y1: f32, x2: f32, y2: f32) -> PageItem {
    PageItem::Rule {
        x1,
        y1,
        x2,
        y2,
        width: 0.5,
        color: Color {
            r: 0x93,
            g: 0x93,
            b: 0x93,
        },
        style: GRID_STYLE.into(),
    }
}

/// A laid-out cell.
#[derive(Debug, Clone)]
pub(crate) struct CellBox {
    /// Left edge relative to the table's left edge.
    pub x: f32,
    pub w: f32,
    pub content: Vec<(f32, Band)>,
    pub content_h: f32,
    /// left, right, top, bottom
    pub margins: [f32; 4],
    pub shading: Option<Color>,
    /// Screen pattern of the shading (§17.18.78).
    pub pattern: Option<crate::ShadePattern>,
    /// top, right, bottom, left (visible borders only)
    pub edges: [Option<Border>; 4],
    /// Diagonal borders (visible only): top-left to bottom-right (§17.4.80 tl2br) and
    /// top-right to bottom-left (§17.4.79 tr2bl).
    pub diagonals: [Option<Border>; 2],
    pub v_align: CellVAlign,
    /// `vMerge` continuation (content drawn by the restart cell above).
    pub continued: bool,
    /// The cell below (same grid column) continues this cell's merge.
    pub merged_below: bool,
    /// Rows a vMerge restart cell spans (1 otherwise) and the height of the rows below
    /// this one that it spans, set once all rows are measured: §17.4.84 vAlign centres /
    /// bottom-aligns its content in the whole merged cell, as the reference word processor
    /// does (measured black-box, docs/ui/REPORT.md "Dàn trang vòng 3", office-17).
    pub rows_spanned: usize,
    pub span_below: f32,
    /// Highlight of a tracked cell in markup (§17.13.5.4 cellIns, §17.13.5.3 cellDel,
    /// §17.13.5.6 cellMerge): the Advanced Track Changes Options colour of its kind.
    pub revision: Option<Color>,
    /// Table with cell spacing (§17.4.44 tblCellSpacing): room above and below the
    /// cell's own box inside the row band (0 otherwise); the cell then draws all four of
    /// its edges around that box.
    pub inset: [f32; 2],
}

/// Default table cell highlighting of the Advanced Track Changes Options: inserted,
/// deleted, merged and split cells (measured on the reference in all markup: #E1F2FA,
/// #FCE6F4, #FEF4DE, #FCE3D0; docs/ui/REPORT.md "Dàn trang vòng 10").
pub const CELL_HIGHLIGHT: [Color; 4] = [
    Color {
        r: 0xE1,
        g: 0xF2,
        b: 0xFA,
    },
    Color {
        r: 0xFC,
        g: 0xE6,
        b: 0xF4,
    },
    Color {
        r: 0xFE,
        g: 0xF4,
        b: 0xDE,
    },
    Color {
        r: 0xFC,
        g: 0xE3,
        b: 0xD0,
    },
];

/// Highlight of a tracked cell (§17.13.5.4 cellIns, §17.13.5.3 cellDel, §17.13.5.6
/// cellMerge): a `cellMerge` with a revised `w:vMerge` is a merged cell, one with only
/// `w:vMergeOrig` a split cell (black-box: the reference labels them "Merged Cells" /
/// "Split Cells"). Hidden reviewers' cells stay plain.
pub(crate) fn cell_highlight(p: &bo_model::CellProps, marks: &crate::MarkFilter) -> Option<Color> {
    let (kind, info) = if let Some(m) = &p.del {
        (1, &m.info)
    } else if let Some(m) = &p.ins {
        (0, &m.info)
    } else if let Some(m) = &p.merge {
        (if m.v_merge.is_some() { 2 } else { 3 }, &m.info)
    } else {
        return None;
    };
    if marks.hide_ins_del || marks.hides(&info.author) {
        return None;
    }
    Some(marks.cell_colors[kind].unwrap_or(CELL_HIGHLIGHT[kind]))
}

/// Whether the object of anchor `a` in a table cell is placed on the page.
fn out_of_cell(a: &bo_model::Anchor, doc: &Document) -> bool {
    !doc.modern_layout()
        && a.flags.out_of_cell
        && a.v_align.is_none()
        && matches!(a.v_relative.as_str(), "paragraph" | "line")
}

/// A laid-out row.
#[derive(Debug, Clone)]
pub(crate) struct RowBox {
    pub h: f32,
    /// `h` without what a vertical merge ending in this row adds to it.
    pub own_h: f32,
    /// The part of `h` its borders take, which a set height leaves out (§17.4.81 trHeight).
    pub borders: f32,
    /// Room its bottom border needs below it at a page end; the table's last row has it
    /// inside its height (measured, layout round 18: borders of 0.5 to 3 pt, 1100 rows).
    pub closing: f32,
    pub cells: Vec<CellBox>,
    pub header: bool,
    pub cant_split: bool,
    /// The first paragraph of the row's first cell has §17.3.1.14 keepNext.
    pub keep_next: bool,
    /// Height set exactly (§17.18.37 `exact`): text that needs more is cut off.
    pub exact: bool,
    /// The table's last row: its bottom border lies inside its height.
    pub last: bool,
    /// Tracked row insertion/deletion in markup (§17.13.5.19, §17.13.5.12): (author
    /// colour, deleted).
    pub revision: Option<(Color, bool)>,
    /// Colour of a change bar for tracked cell/table property changes (§17.13.5.36,
    /// §17.13.5.34).
    pub changed: Option<Color>,
    /// Table with cell spacing (§17.4.44 tblCellSpacing): the table's own border frame.
    pub frame: Option<Box<SpacedFrame>>,
    /// Objects anchored in its cells that lie outside the table.
    pub outer: Vec<OuterObject>,
}

/// An object anchored in a table cell that is placed on the page instead (§20.4.2.3 anchor
/// `layoutInCell` off, before compatibility mode 15).
#[derive(Debug, Clone)]
pub(crate) struct OuterObject {
    pub anchor: Box<bo_model::Anchor>,
    pub size: (f32, f32),
    /// Top from that of the row.
    pub y: f32,
    /// Its picture or drawing from (0, 0).
    pub band: Band,
}

/// Border frame of a table with cell spacing around one row's band: side lines at
/// `x0` / `x1` (relative to the table's x), the top line on the first row, the bottom
/// line on the last.
#[derive(Debug, Clone)]
pub(crate) struct SpacedFrame {
    pub x0: f32,
    pub x1: f32,
    /// top, right, bottom, left (visible only)
    pub edges: [Option<Border>; 4],
    pub first: bool,
    pub last: bool,
}

/// A laid-out table.
#[derive(Debug, Clone)]
pub(crate) struct TableBox {
    /// Width of every grid column.
    pub grid: Vec<f32>,
    /// Offset of the table's left edge from the content box left.
    pub x: f32,
    pub rows: Vec<RowBox>,
    /// Floating position (§17.4.58 tblpPr) of a table the text wraps around.
    pub float: Option<bo_model::TableFloat>,
    /// §17.4.56 tblOverlap `never`: no other floating table may overlap this one.
    pub overlap_never: bool,
}

/// Paragraph properties of the table's style chain (ECMA-376 Part 1, §17.7.6 table
/// styles: a table style's `w:pPr` applies to the paragraphs of its cells), `None` when
/// it sets none.
pub(crate) fn table_style_ppr(doc: &Document, t: &Table) -> Option<ParaProps> {
    let id = t.props.style.as_ref()?;
    let mut p = ParaProps::default();
    for s in doc.styles.chain(id) {
        p = s.ppr.inherit(&p);
    }
    (p != ParaProps::default()).then_some(p)
}

/// The paragraphs of a cell with the table style's paragraph properties `tp` under
/// their own (§17.7.2 style hierarchy: document defaults, then table style, then
/// paragraph style, then direct formatting). Values the paragraph style sets win over
/// the table style; nested tables apply their own style.
pub(crate) fn with_table_ppr(doc: &Document, blocks: &[Block], tp: &ParaProps) -> Vec<Block> {
    blocks
        .iter()
        .map(|b| match b {
            Block::Paragraph(p) => {
                let style_id = p.props.style.clone().or_else(|| {
                    doc.styles
                        .default_of(bo_model::StyleKind::Paragraph)
                        .map(|s| s.id.clone())
                });
                let style = style_id
                    .as_deref()
                    .map(|id| doc.styles.resolve_paragraph(id).0)
                    .unwrap_or_default();
                let mut props = p.props.inherit(&style.inherit(tp));
                props.style.clone_from(&p.props.style);
                props.num = p.props.num;
                let mut q = p.clone();
                q.props = props;
                Block::Paragraph(q)
            }
            other => other.clone(),
        })
        .collect()
}

fn table_borders(doc: &Document, t: &Table) -> Borders {
    if let Some(b) = &t.props.borders {
        return b.clone();
    }
    // Table style chain (§17.7.6 table styles): nearest style that defines borders.
    if let Some(id) = &t.props.style {
        for s in doc.styles.chain(id).iter().rev() {
            if let Some(b) = s.tblpr.as_ref().and_then(|p| p.borders.clone()) {
                return b;
            }
        }
    }
    Borders::default()
}

/// Space a table may take (points between its outer grid lines). Measured black-box
/// (docs/ui/REPORT.md, layout round 17: 510 tables with borders of 0–6 pt, cell margins,
/// indents, nested in a cell): from compatibility mode 15 on the outer edges of the borders
/// stay inside the text, before it the cell margins hang out on both sides.
struct TableRoom {
    /// What an automatic width (§17.4.63 tblW `auto`) may fill at most, `None` in a cell.
    auto: Option<f32>,
    /// What 100 % (§17.4.63 tblW `pct`) stands for, before `border` is taken off.
    percent: f32,
    border: f32,
}

impl TableRoom {
    fn new(ctx: &Ctx<'_>, t: &Table, avail: f32) -> TableRoom {
        let b = table_borders(ctx.doc, t);
        let half = |b: &Option<Border>| {
            b.as_ref()
                .filter(|b| b.is_visible())
                .map_or(0.0, |b| b.size as f32 / 16.0)
        };
        let (left, right) = (half(&b.left), half(&b.right));
        let indent = match t.props.align {
            Some(bo_model::Alignment::Center | bo_model::Alignment::Right) => 0.0,
            _ => t.props.indent.map_or(0.0, Twips::to_pt),
        };
        if ctx.in_cell {
            return TableRoom {
                auto: None,
                percent: avail,
                border: left + right,
            };
        }
        if ctx.doc.modern_layout() {
            return TableRoom {
                auto: Some(avail - indent - left - right),
                percent: avail,
                border: left + right,
            };
        }
        let (ml, mr) = t
            .props
            .cell_margin
            .map_or((DEFAULT_CELL_MARGIN, DEFAULT_CELL_MARGIN), |(l, r)| {
                (l.to_pt(), r.to_pt())
            });
        let outer = avail + ml.max(left) + mr.max(right);
        TableRoom {
            auto: Some(outer - indent),
            percent: outer,
            border: 0.0,
        }
    }
}

/// Columns of an automatic layout whose preferred widths add up to more than an automatic
/// table width may fill: each gives way in proportion to what it has beyond its longest word
/// (cell margins included), a column narrower than its word grows to it (measured with the
/// tables of [`TableRoom`]: 45 / 45 / 300 / 150 pt columns with text become 45.7 / 45.7 /
/// 238.1 / 122.8 of 452.55).
fn fit_columns(
    ctx: &mut Ctx<'_>,
    t: &Table,
    geo: &TableGeometry,
    grid: &mut [f32],
    room: &TableRoom,
    body: bool,
) -> Result<(), LayoutError> {
    let auto = !matches!(t.props.width, Some(TableWidth::Pct(_)))
        && !matches!(t.props.width, Some(TableWidth::Dxa(w)) if w.0 > 0);
    let (Some(target), true, false) = (room.auto, auto, t.props.fixed_layout) else {
        return Ok(());
    };
    let total: f32 = grid.iter().sum();
    if total <= target + 0.01 || target <= 0.0 {
        return Ok(());
    }
    let columns = vec![true; grid.len()];
    let (min, _) = content_widths(ctx, t, geo, &columns, body)?;
    let want: Vec<f32> = grid.iter().zip(&min).map(|(g, m)| g.max(*m)).collect();
    let (sum, low): (f32, f32) = (want.iter().sum(), min.iter().sum());
    let k = if sum - low > 0.01 {
        ((target - low) / (sum - low)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    for ((g, w), m) in grid.iter_mut().zip(&want).zip(&min) {
        *g = m + (w - m) * k;
    }
    Ok(())
}

fn grid_widths(t: &Table, geo: &TableGeometry, avail: f32, room: &TableRoom) -> Vec<f32> {
    let mut grid: Vec<f32> = geo.grid.iter().map(|w| w.to_pt().max(0.0)).collect();
    let cols_in_rows = geo
        .rows
        .iter()
        .map(|r| r.iter().map(|c| c.start + c.span).max().unwrap_or(0))
        .max()
        .unwrap_or(0);
    if grid.iter().sum::<f32>() <= 0.5 || grid.len() < cols_in_rows {
        // No usable tblGrid (§17.4.49): derive from the first row's cell widths or split evenly.
        let n = cols_in_rows.max(1);
        let first: Vec<f32> = t
            .rows
            .first()
            .filter(|r| r.props.before.is_none())
            .map(|r| {
                r.cells
                    .iter()
                    .flat_map(|c| {
                        let span = c.props.grid_span.max(1) as usize;
                        let w = match c.props.width {
                            Some(TableWidth::Dxa(w)) => w.to_pt() / span as f32,
                            Some(TableWidth::Pct(p)) => avail * p as f32 / 5000.0 / span as f32,
                            _ => 0.0,
                        };
                        std::iter::repeat_n(w, span)
                    })
                    .collect()
            })
            .unwrap_or_default();
        grid = if first.len() == n && first.iter().all(|w| *w > 0.5) {
            first
        } else {
            vec![avail / n as f32; n]
        };
    }
    // The columns are those the single-column cells ask for when the grid says otherwise
    // (§17.4.72 tcW over §17.4.16 gridCol; black-box: a 4000-twip tcW in a 8640-twip grid
    // column draws a 200 pt cell, fixed or autofit; layout round 20: from one twip on, and
    // the widest of the cells of a column), and are then scaled to
    // the table's own width when it has one (3040 of 7040 twips in a table of 7000: 3022).
    let own = match t.props.width {
        None | Some(TableWidth::Auto | TableWidth::Dxa(Twips(0))) => None,
        Some(TableWidth::Dxa(w)) => Some(w.to_pt()),
        Some(TableWidth::Pct(_)) => Some(-1.0),
    };
    let stored: f32 = grid.iter().sum();
    if own.is_none_or(|w| (w - stored).abs() < 0.03) {
        let mut asked: Vec<Option<Option<f32>>> = vec![None; grid.len()];
        for (row, places) in t.rows.iter().zip(&geo.rows) {
            for (cell, place) in row.cells.iter().zip(places) {
                if place.hidden || place.span != 1 || place.start >= grid.len() {
                    continue;
                }
                let w = match cell.props.width {
                    Some(TableWidth::Dxa(w)) if w.0 > 0 => Some(w.to_pt()),
                    _ => None,
                };
                let slot = &mut asked[place.start];
                *slot = match *slot {
                    None => Some(w),
                    Some(prev) => Some(prev.zip(w).map(|(a, b)| a.max(b))),
                };
            }
        }
        if own.is_none() || asked.iter().all(|a| matches!(a, Some(Some(_)))) {
            for (g, a) in grid.iter_mut().zip(&asked) {
                if let Some(Some(w)) = a {
                    *g = *w;
                }
            }
            let asked: f32 = grid.iter().sum();
            if own.is_some() && asked > 0.0 && (asked - stored).abs() > 0.01 {
                for g in &mut grid {
                    *g *= stored / asked;
                }
            }
        }
    }
    // Percentage table width (§17.4.64 tblW type="pct"): scale the grid.
    let total: f32 = grid.iter().sum();
    let target = match t.props.width {
        Some(TableWidth::Pct(p)) if p > 0 => Some((room.percent - room.border) * p as f32 / 5000.0),
        Some(TableWidth::Dxa(w)) if w.0 > 0 && t.grid.is_empty() => Some(w.to_pt()),
        _ => None,
    };
    if let Some(target) = target {
        if total > 0.0 {
            let k = target / total;
            for g in &mut grid {
                *g *= k;
            }
        }
    }
    grid
}

/// AutoFit to contents (ECMA-376 Part 1, §17.4.53 tblLayout `autofit`, §17.4.72 tcW
/// `auto`): columns whose cells give no preferred width are sized by their content as
/// the reference word processor does — each takes its widest unwrapped line when all
/// fit beside the other columns, else its longest word plus a share of the room left in
/// proportion to how much more its lines want (cell margins included). Columns with a
/// preferred width keep their grid width.
fn autofit_columns(
    ctx: &mut Ctx<'_>,
    t: &Table,
    geo: &TableGeometry,
    grid: &mut [f32],
    avail: f32,
    body: bool,
) -> Result<(), LayoutError> {
    if t.props.fixed_layout
        || matches!(t.props.width, Some(TableWidth::Pct(_)))
        || matches!(t.props.width, Some(TableWidth::Dxa(w)) if w.0 > 0)
    {
        return Ok(());
    }
    let n = grid.len();
    let (ml, mr) = t
        .props
        .cell_margin
        .map_or((DEFAULT_CELL_MARGIN, DEFAULT_CELL_MARGIN), |(l, r)| {
            (l.to_pt(), r.to_pt())
        });
    // A column is sized by content when every single-column cell in it has no width.
    let mut auto = vec![None::<bool>; n];
    for (ri, places) in geo.rows.iter().enumerate() {
        for (k, pl) in places.iter().enumerate() {
            if pl.span != 1 || pl.hidden || pl.start >= n {
                continue;
            }
            let Some(cell) = t.rows.get(ri).and_then(|r| r.cells.get(k)) else {
                continue;
            };
            let free = match cell.props.width {
                None | Some(TableWidth::Auto) => true,
                Some(TableWidth::Dxa(w)) => w.0 <= 0,
                Some(TableWidth::Pct(p)) => p == 0,
            };
            let a = &mut auto[pl.start];
            *a = Some(a.unwrap_or(true) && free);
        }
    }
    if !auto.contains(&Some(true)) {
        return Ok(());
    }
    let sized: Vec<bool> = auto.iter().map(|a| *a == Some(true)).collect();
    let (min, max) = content_widths(ctx, t, geo, &sized, body)?;
    let fixed: f32 = (0..n)
        .filter(|&c| auto[c] != Some(true))
        .map(|c| grid[c])
        .sum();
    let room = (avail - fixed).max(0.0);
    let cols: Vec<usize> = (0..n).filter(|&c| auto[c] == Some(true)).collect();
    let sum_max: f32 = cols.iter().map(|&c| max[c]).sum();
    let sum_min: f32 = cols.iter().map(|&c| min[c]).sum();
    for &c in &cols {
        grid[c] = if sum_max <= room {
            max[c]
        } else if sum_min >= room || sum_max - sum_min < 0.01 {
            min[c]
        } else {
            min[c] + (max[c] - min[c]) * (room - sum_min) / (sum_max - sum_min)
        }
        .max(ml + mr + 1.0);
    }
    Ok(())
}

/// Width of the longest word and of the widest unwrapped line of each of the `wanted` grid
/// columns, cell margins included (cells spanning several columns are left out).
fn content_widths(
    ctx: &mut Ctx<'_>,
    t: &Table,
    geo: &TableGeometry,
    wanted: &[bool],
    body: bool,
) -> Result<(Vec<f32>, Vec<f32>), LayoutError> {
    let n = wanted.len();
    let (ml, mr) = t
        .props
        .cell_margin
        .map_or((DEFAULT_CELL_MARGIN, DEFAULT_CELL_MARGIN), |(l, r)| {
            (l.to_pt(), r.to_pt())
        });
    let table_ppr = table_style_ppr(ctx.doc, t);
    let mut min = vec![0.0f32; n];
    let mut max = vec![0.0f32; n];
    for (ri, places) in geo.rows.iter().enumerate() {
        for (k, pl) in places.iter().enumerate() {
            if pl.span != 1 || pl.hidden || pl.start >= n || !wanted[pl.start] {
                continue;
            }
            let Some(cell) = t.rows.get(ri).and_then(|r| r.cells.get(k)) else {
                continue;
            };
            let styled;
            let blocks: &[Block] = match &table_ppr {
                Some(tp) => {
                    styled = with_table_ppr(ctx.doc, &cell.blocks, tp);
                    &styled
                }
                None => &cell.blocks,
            };
            let st = measure_stack(ctx, blocks, MEASURE_WIDTH, body)?;
            let (lo, hi) = (longest_word(&st.bands), widest_line(&st.bands));
            min[pl.start] = min[pl.start].max(lo + ml + mr);
            max[pl.start] = max[pl.start].max(hi + ml + mr);
        }
    }
    Ok((min, max))
}

/// Right edge of the widest line in `bands` (points from the box's left edge).
fn widest_line(bands: &[(f32, Band)]) -> f32 {
    bands
        .iter()
        .flat_map(|(_, b)| &b.lines)
        .flat_map(|l| &l.fragments)
        .map(|f| f.x + f.width)
        .fold(0.0f32, f32::max)
}

/// Width of the widest word (run of glyphs between spaces) in `bands`: the narrowest a
/// column can be without breaking a word.
fn longest_word(bands: &[(f32, Band)]) -> f32 {
    let mut best = 0.0f32;
    for f in bands
        .iter()
        .flat_map(|(_, b)| &b.lines)
        .flat_map(|l| &l.fragments)
    {
        let mut start: Option<f32> = None;
        for g in f.glyphs.iter() {
            let space = f
                .text
                .get(g.cluster as usize..)
                .and_then(|t| t.chars().next())
                .is_some_and(char::is_whitespace);
            if space {
                if let Some(s) = start.take() {
                    best = best.max(g.x - s);
                }
            } else if start.is_none() {
                start = Some(g.x);
            }
        }
        if let Some(s) = start {
            best = best.max(f.width - s);
        }
    }
    best
}

/// Stack `blocks` at `width` without side effects on `ctx` (ids, list counters).
fn measure_stack(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    width: f32,
    body: bool,
) -> Result<Stack, LayoutError> {
    let saved = (
        ctx.next_id,
        ctx.lists.clone(),
        ctx.other_lists.clone(),
        ctx.endnote_order.len(),
        ctx.note,
        ctx.textbox,
    );
    let st = stack_blocks(ctx, blocks, width, body, None);
    ctx.next_id = saved.0;
    ctx.lists = saved.1;
    ctx.other_lists = saved.2;
    ctx.endnote_order.truncate(saved.3);
    ctx.note = saved.4;
    ctx.textbox = saved.5;
    st
}

/// Stack `blocks` at `width` without side effects on `ctx` (ids, list counters):
/// the widest line and the height.
fn measure_blocks(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    width: f32,
    body: bool,
) -> Result<(f32, f32), LayoutError> {
    let saved = (
        ctx.next_id,
        ctx.lists.clone(),
        ctx.other_lists.clone(),
        ctx.endnote_order.len(),
        ctx.note,
        ctx.textbox,
    );
    let st = stack_blocks(ctx, blocks, width, body, None);
    ctx.next_id = saved.0;
    ctx.lists = saved.1;
    ctx.other_lists = saved.2;
    ctx.endnote_order.truncate(saved.3);
    ctx.note = saved.4;
    ctx.textbox = saved.5;
    let st = st?;
    Ok((widest_line(&st.bands), st.h))
}

/// Line length of a vertical cell whose row has no set height: its longest line,
/// at least as long as the stack is thick (an empty cell keeps a square shape).
fn natural_length(ctx: &mut Ctx<'_>, blocks: &[Block], body: bool) -> Result<f32, LayoutError> {
    let (w, h) = measure_blocks(ctx, blocks, MEASURE_WIDTH, body)?;
    Ok((w + 0.5).max(h).max(6.0))
}

/// Where a rotation takes a page item (rectangles and rules exactly; pictures and
/// shapes turn about their centre).
pub(crate) fn rotate_item(it: &mut PageItem, r: &LineRotation) {
    match it {
        PageItem::Rect { x, y, w, h, .. } => {
            let (ax, ay) = r.apply(*x, *y);
            let (bx, by) = r.apply(*x + *w, *y + *h);
            (*x, *y, *w, *h) = (ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs());
        }
        PageItem::Rule { x1, y1, x2, y2, .. } => {
            (*x1, *y1) = r.apply(*x1, *y1);
            (*x2, *y2) = r.apply(*x2, *y2);
        }
        PageItem::Image {
            x,
            y,
            w,
            h,
            rotation,
            ..
        } => {
            let (cx, cy) = r.apply(*x + *w / 2.0, *y + *h / 2.0);
            (*x, *y) = (cx - *w / 2.0, cy - *h / 2.0);
            *rotation += r.degrees;
        }
        PageItem::Shape { x, y, w, h, .. } => {
            let (cx, cy) = r.apply(*x + *w / 2.0, *y + *h / 2.0);
            (*x, *y) = (cx - *w / 2.0, cy - *h / 2.0);
        }
    }
}

/// Turn the content of a vertical cell (ECMA-376 Part 1, §17.4.72 textDirection):
/// lines `len` long stacked `thick` deep become columns; `rot` 90 = top to bottom
/// (first line on the right), -90 = bottom to top (first line on the left). The
/// result is one band `len` tall, moved `shift` points right.
pub(crate) fn rotate_content(
    bands: Vec<(f32, Band)>,
    rot: i32,
    thick: f32,
    len: f32,
    shift: f32,
) -> Band {
    let mut all = Band::empty(len);
    for (top, b) in bands {
        all.absorb(b.translated(0.0, top));
    }
    // A quarter turn about (p, p) takes the box [0, len] × [0, thick] to
    // [0, thick] × [0, len]: p = thick / 2 clockwise, len / 2 anticlockwise.
    let r = if rot > 0 {
        LineRotation {
            degrees: 90.0,
            cx: thick / 2.0,
            cy: thick / 2.0,
        }
    } else {
        LineRotation {
            degrees: -90.0,
            cx: len / 2.0,
            cy: len / 2.0,
        }
    };
    for l in &mut all.lines {
        l.rotation = Some(r);
    }
    for it in &mut all.items {
        rotate_item(it, &r);
    }
    all.translated(shift, 0.0)
}

/// Measurements of a table for the table tools (points).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableMeasure {
    /// Laid-out width of every grid column.
    pub grid: Vec<f32>,
    /// Laid-out height of every row.
    pub row_heights: Vec<f32>,
    /// The part of every row's height its borders take: a set height does not hold it.
    pub row_borders: Vec<f32>,
    /// Width of each grid column with no line wrapped (plus the cell margins).
    pub max_widths: Vec<f32>,
}

/// Measure `t` laid out in a box `avail` points wide: row heights and the content
/// widths of each grid column (cells spanning several columns widen the columns they
/// cover when they need more room).
pub(crate) fn measure_table(
    ctx: &mut Ctx<'_>,
    t: &Table,
    avail: f32,
) -> Result<TableMeasure, LayoutError> {
    let tb = layout_table(ctx, t, avail, false)?;
    let (ml, mr) = t
        .props
        .cell_margin
        .map_or((DEFAULT_CELL_MARGIN, DEFAULT_CELL_MARGIN), |(l, r)| {
            (l.to_pt(), r.to_pt())
        });
    let cols = t.grid.len().max(
        t.rows
            .iter()
            .map(|r| {
                let cells = r.cells.iter().map(|c| c.props.grid_span.max(1) as usize);
                r.props.before.cols as usize + cells.sum::<usize>()
            })
            .max()
            .unwrap_or(0),
    );
    let mut max_widths = vec![ml + mr; cols];
    // Cells spanning several grid columns (§17.4.17 gridSpan): (first column, span, width).
    let mut spans: Vec<(usize, usize, f32)> = Vec::new();
    for row in &t.rows {
        let mut g = row.props.before.cols as usize;
        for c in &row.cells {
            let n = c.props.grid_span.max(1) as usize;
            if c.props.v_merge != Some(VMerge::Continue) && g + n <= cols {
                let (wide, _) = measure_blocks(ctx, &c.blocks, MEASURE_WIDTH, false)?;
                if n == 1 {
                    max_widths[g] = max_widths[g].max(wide + ml + mr);
                } else {
                    spans.push((g, n, wide + ml + mr));
                }
            }
            g += n;
        }
    }
    // Then the spanning cells, narrowest spans first: what a cell needs beyond the
    // columns it covers is shared among them in proportion to their widths.
    spans.sort_by_key(|s| s.1);
    for (g, n, need) in spans {
        let cover = &mut max_widths[g..g + n];
        let have: f32 = cover.iter().sum();
        if need > have {
            let extra = need - have;
            for w in cover.iter_mut() {
                *w += if have > 0.0 {
                    extra * *w / have
                } else {
                    extra / n as f32
                };
            }
        }
    }
    Ok(TableMeasure {
        grid: tb.grid.clone(),
        row_heights: tb.rows.iter().map(|r| r.h).collect(),
        row_borders: tb.rows.iter().map(|r| r.borders).collect(),
        max_widths,
    })
}

/// Lay out a table (ECMA-376 Part 1, §17.4.38 tbl) for a content box `avail` points wide.
pub(crate) fn layout_table(
    ctx: &mut Ctx<'_>,
    t: &Table,
    avail: f32,
    body: bool,
) -> Result<TableBox, LayoutError> {
    // Tracked structural changes (§17.13.5): the cells and grid of the view.
    let geo = t.geometry(match ctx.view {
        RevisionView::Markup => TableView::Markup,
        RevisionView::Final => TableView::Final,
        RevisionView::Original => TableView::Original,
    });
    // §17.7.6: what the table style gives each cell, under the cell's own formatting.
    let styled_table = crate::tablestyle::styled(ctx.doc, t, &geo);
    let t = styled_table.as_ref().unwrap_or(t);
    let room = TableRoom::new(ctx, t, avail);
    let mut grid = grid_widths(t, &geo, avail, &room);
    let nested = std::mem::replace(&mut ctx.in_cell, true);
    autofit_columns(ctx, t, &geo, &mut grid, room.auto.unwrap_or(avail), body)?;
    fit_columns(ctx, t, &geo, &mut grid, &room, body)?;
    ctx.in_cell = nested;
    let ncols = grid.len();
    let total: f32 = grid.iter().sum();
    let indent = t.props.indent.map_or(0.0, Twips::to_pt);
    let (ml, mr) = t
        .props
        .cell_margin
        .map_or((DEFAULT_CELL_MARGIN, DEFAULT_CELL_MARGIN), |(l, r)| {
            (l.to_pt(), r.to_pt())
        });
    // §17.4.29 jc on tables. §17.4.50 tblInd: before compatibility mode 15 ([MS-DOCX]
    // §2.3.1 compatSetting) the indent places the first cell's text, so the table edge
    // sits one left cell margin (§17.4.43 tblCellMar) left of it — the cell text lines up
    // with the body text, as the desktop word processor draws such files; from mode 15 on
    // it places the table edge.
    let tb = table_borders(ctx.doc, t);
    // From mode 15 the indent places the outer edge of the table's left border: grid line,
    // border centre and cell text all sit half that border's width further right (measured
    // on the reference's PDFs, office-09 / office-36: a 0.5 pt left border spans 85.1–85.58
    // pt from an 85.05 pt margin, cell text 0.24 pt right of grid + cell margin).
    let half_left = tb
        .left
        .as_ref()
        .filter(|b| !matches!(b.style.as_str(), "nil" | "none"))
        .map_or(0.0, |b| b.size as f32 / 16.0);
    let x = match t.props.align {
        Some(bo_model::Alignment::Center) => (avail - total) / 2.0,
        Some(bo_model::Alignment::Right) => avail - total,
        _ if !ctx.doc.modern_layout() => indent - ml,
        _ => indent + half_left,
    };
    // §17.4.1 bidiVisual: a right-to-left table starts at the right margin: its indent counts
    // from there and left / right are the other way round (measured on the reference).
    let bidi_visual = t.props.is_right_to_left();
    let x = if bidi_visual { avail - total - x } else { x };
    let table_ppr = table_style_ppr(ctx.doc, t);
    let (cell_top, cell_bottom) = t
        .props
        .cell_margin_vertical
        .map_or((0.0, 0.0), |(a, b)| (a.to_pt(), b.to_pt()));
    let nrows = t.rows.len();
    // §17.4.44 tblCellSpacing: cells drawn apart inside the table's own border frame,
    // measured black-box in the reference word processor's PDF export (docs/ui/REPORT.md
    // "Dàn trang vòng 7", cs-a … cs-f): twice the spacing between the frame and the cells
    // and between cells (both ways), the cells sharing what is left in proportion to
    // their grid columns; each cell draws its own four edges.
    let spacing = (t.props.cell_spacing())
        .map(|s| s.0 as f32 / 20.0)
        .filter(|s| *s > 0.0);
    let visible = |b: &Option<Border>| b.clone().filter(Border::is_visible);
    let frame_edges = [
        visible(&tb.top),
        visible(&tb.right),
        visible(&tb.bottom),
        visible(&tb.left),
    ];
    let half_cell = [&tb.inside_v, &tb.left]
        .iter()
        .find_map(|b| b.as_ref().filter(|b| b.is_visible()))
        .map_or(0.0, |b| border_width(b) / 2.0);
    let spaced_x = |s: f32, g: usize, span: usize| -> (f32, f32) {
        let step = 2.0 * s + 2.0 * half_cell;
        let room = total - 2.0 * (2.0 * s + half_cell) - ncols.saturating_sub(1) as f32 * step;
        let k = room.max(1.0) / total.max(1.0);
        let x = 2.0 * s + half_cell + grid.iter().take(g).map(|w| w * k + step).sum::<f32>();
        let end = (g + span).min(ncols);
        let w = grid[g.min(end)..end].iter().map(|w| w * k).sum::<f32>()
            + span.saturating_sub(1) as f32 * step;
        (x, w)
    };

    // Placement of each cell in the view, per row.
    let place_at = |ri: usize, g: usize| -> Option<&CellPlace> {
        geo.rows.get(ri)?.iter().find(|c| c.start == g && !c.hidden)
    };
    // Number of rows a vMerge restart cell spans (§17.4.85).
    let span_rows = |ri: usize, g: usize| -> usize {
        let mut k = 1;
        while ri + k < nrows
            && place_at(ri + k, g).is_some_and(|c| c.v_merge == Some(VMerge::Continue))
        {
            k += 1;
        }
        k
    };
    let markup = ctx.view == RevisionView::Markup;

    let mut rows: Vec<RowBox> = Vec::with_capacity(nrows);
    let mut tall: Vec<(usize, usize, f32)> = Vec::new(); // (first row, span, needed height)
    for (ri, row) in t.rows.iter().enumerate() {
        let mut cells: Vec<CellBox> = Vec::with_capacity(row.cells.len());
        // With the cell each is in.
        let mut outer_objects: Vec<(usize, OuterObject)> = Vec::new();
        let mut h = 0.0f32;
        let mut row_top_border = 0.0f32;
        let mut row_bottom_border = 0.0f32;
        for (ci, cell) in row.cells.iter().enumerate() {
            let pl = geo.rows[ri].get(ci).copied().unwrap_or(CellPlace {
                start: 0,
                span: 1,
                hidden: false,
                v_merge: cell.props.v_merge,
            });
            let (g, span) = (pl.start, pl.span);
            let cx: f32 = grid.iter().take(g).sum();
            let w: f32 = if pl.hidden {
                0.0
            } else if g < ncols {
                grid[g..(g + span).min(ncols)].iter().sum()
            } else {
                avail / ncols.max(1) as f32
            };
            let (cx, w) = match spacing {
                Some(s) if !pl.hidden && g < ncols => spaced_x(s, g, span),
                _ => (cx, w),
            };
            // §17.4.1 bidiVisual: the first column on the right (layout round 14, r14-21).
            let cx = if bidi_visual { total - cx - w } else { cx };
            let continued = pl.v_merge == Some(VMerge::Continue);
            // ECMA-376 Part 1, §17.4.72 textDirection: vertical lines as long as the
            // row's height (§17.4.81 trHeight), else as long as the longest line.
            let rot = match cell.props.text_direction {
                Some(d) if !continued && !pl.hidden => d.rotation(),
                _ => 0,
            };
            let mut vlen = 0.0f32;
            let styled;
            let cell_blocks: &[Block] = match &table_ppr {
                Some(tp) => {
                    styled = with_table_ppr(ctx.doc, &cell.blocks, tp);
                    &styled
                }
                None => &cell.blocks,
            };
            let room = |w: f32| CellRoom {
                width: (w - ml - mr).max(1.0),
                margins: (ml, mr),
                page: false,
                tops: None,
            };
            let saved_background = ctx.background;
            let nested = std::mem::replace(&mut ctx.in_cell, true);
            let outer = std::mem::replace(&mut ctx.vertical, rot != 0);
            if let Some(fill) = crate::charfx::mixed_shading(
                cell.props.shading,
                cell.props.shading_pattern.as_ref(),
            ) {
                ctx.background = Some(fill);
            }
            let stack = if continued {
                // Merged into the cell above: nothing to lay out, but its paragraphs keep
                // their numbers, or every later one would take its neighbour's.
                ctx.next_id += cell_blocks
                    .iter()
                    .map(crate::hidden15::para_count)
                    .sum::<u32>();
                Stack::default()
            } else if rot != 0 {
                vlen = match row.props.height {
                    Some((v, _)) if v.to_pt() > 1.0 => v.to_pt(),
                    _ => natural_length(ctx, cell_blocks, body)?,
                };
                stack_blocks(ctx, cell_blocks, vlen.max(1.0), body, None)?
            } else {
                // Hidden cells are laid out too (at an ordinary width): their
                // paragraphs keep their ids.
                let lw = if pl.hidden {
                    avail / ncols.max(1) as f32
                } else {
                    w
                };
                let room = room(lw);
                stack_around(ctx, cell_blocks, room, |ctx| {
                    stack_blocks(ctx, cell_blocks, room.width, body, None)
                })?
            };
            ctx.background = saved_background;
            ctx.in_cell = nested;
            ctx.vertical = outer;
            let mut stack = stack;
            if pl.hidden {
                stack = Stack::default();
            }
            let mut content = stack.bands;
            if !ctx.doc.modern_layout() {
                // §17.3.1.44 widowControl counts inside table cells from compatibility mode
                // 15 on (measured, layout round 17: 4 lines part as 3 + 1 and 1 + 3 in mode 14).
                for (_, band) in &mut content {
                    band.widow_control = false;
                }
            }
            // Floating pictures inside cells are positioned relative to the cell (approximation).
            for (top, f) in stack.floats {
                let img = &f.img;
                let anchor = img.anchor.as_ref();
                let on_page = anchor.filter(|a| {
                    body && !nested
                        && rot == 0
                        && t.props.float.is_none()
                        && out_of_cell(a, ctx.doc)
                });
                let (ix, iy) = anchor.map_or((0.0, 0.0), |a| {
                    // From compatibility mode 15 on an object text flows around stays below
                    // the top of the cell (measured, 24 of 24 cells).
                    let inside = ctx.doc.modern_layout()
                        && a.wrap != bo_model::Wrap::None
                        && a.v_relative == "paragraph"
                        && a.v_align.is_none();
                    let y = a.y.to_pt();
                    (
                        room(w).object_x(a, img.width.to_pt()),
                        if inside { y.max(-top) } else { y },
                    )
                });
                let ix = if on_page.is_some() { 0.0 } else { ix };
                let mut band = Band::empty(0.0);
                let mut place = |band: Band| match on_page {
                    Some(a) => outer_objects.push((
                        cells.len(),
                        OuterObject {
                            anchor: Box::new(a.clone()),
                            size: (img.width.to_pt(), img.height.to_pt()),
                            y: top + iy,
                            band,
                        },
                    )),
                    None => content.push((top + iy, band)),
                };
                if let Some(d) = &f.drawing {
                    let (items, lines) = d.placed(ix, 0.0, f.para);
                    band.items.extend(items);
                    band.lines.extend(lines);
                    place(band);
                    continue;
                }
                band.items.extend(crate::picstyle::picture_items(
                    img,
                    ix,
                    0.0,
                    img.width.to_pt(),
                    img.height.to_pt(),
                    if img.anchor.as_ref().is_some_and(|a| a.behind) {
                        Layer::Back
                    } else {
                        Layer::Front
                    },
                    1.0,
                    0,
                ));
                place(band);
            }
            let mut content_h = stack.h;
            let mut v_align = cell.props.v_align.unwrap_or(CellVAlign::Top);
            if rot != 0 {
                // The stacked lines turn into columns `stack.h` wide; §17.4.84 vAlign
                // then places them across the cell (top = where the lines begin).
                let anchor = match v_align {
                    CellVAlign::Center => TextAnchor::Center,
                    CellVAlign::Bottom => TextAnchor::Bottom,
                    CellVAlign::Top => TextAnchor::Top,
                };
                let modern = ctx.doc.modern_layout();
                let shift = crate::drawing::across(w - ml - mr - stack.h, anchor, rot > 0, modern);
                let columns = std::mem::take(&mut content);
                let mut turned = rotate_content(columns, rot, stack.h, vlen, shift);
                // Overset columns are cut at the cell's left and right edges (black-box:
                // the reference shows only the columns inside a fixed-height tbRl cell).
                for l in &mut turned.lines {
                    l.clip = Some(crate::drawing::own_rect(l, [-ml, -1.0, w, vlen + 2.0]));
                }
                content = vec![(0.0, turned)];
                content_h = vlen;
                // Bottom-to-top lines start at the bottom of the cell.
                v_align = if rot > 0 {
                    CellVAlign::Top
                } else {
                    CellVAlign::Bottom
                };
            }
            let first_row = ri == 0;
            let last_row = ri + 1 == nrows;
            // The edge of a row that leaves grid columns empty (§17.4.15 gridBefore, §17.4.14
            // gridAfter) is an outer edge too.
            let first_col = g <= row.props.before.cols as usize;
            let last_col = g + span + row.props.after.cols as usize >= ncols;
            let own = cell.props.borders.as_ref();
            let pick = |own_e: Option<&Option<Border>>,
                        outer: &Option<Border>,
                        inner: &Option<Border>,
                        is_outer: bool| {
                own_e
                    .and_then(Clone::clone)
                    .or_else(|| {
                        if is_outer {
                            outer.clone()
                        } else {
                            inner.clone()
                        }
                    })
                    .filter(Border::is_visible)
            };
            let mut edges = [
                pick(own.map(|b| &b.top), &tb.top, &tb.inside_h, first_row),
                pick(own.map(|b| &b.right), &tb.right, &tb.inside_v, last_col),
                pick(own.map(|b| &b.bottom), &tb.bottom, &tb.inside_h, last_row),
                pick(own.map(|b| &b.left), &tb.left, &tb.inside_v, first_col),
            ];
            let merged_below = !pl.hidden
                && ri + 1 < nrows
                && place_at(ri + 1, g).is_some_and(|c| c.v_merge == Some(VMerge::Continue));
            let rows_spanned = if continued || pl.hidden {
                1
            } else {
                span_rows(ri, g)
            };
            // §17.4.66: the wider of the two borders between rows is the one drawn; none on
            // one side leaves the other side's.
            if spacing.is_none() && !first_row && !continued && !pl.hidden {
                let above = rows
                    .last()
                    .into_iter()
                    .flat_map(|r: &RowBox| &r.cells)
                    .filter(|c| !c.merged_below && c.x < cx + w - 0.05 && c.x + c.w > cx + 0.05)
                    .filter_map(|c| c.edges[2].as_ref())
                    .max_by(|a, b| border_extent(a).total_cmp(&border_extent(b)));
                if let Some(b) = above {
                    if border_extent(b) > edges[0].as_ref().map_or(0.0, border_extent) {
                        edges[0] = Some(b.clone());
                    }
                }
            }
            // The row's content starts below its top border and the table's bottom
            // border closes the last row: the reference word processor makes a single-line
            // Table Grid row 0.5 pt (sz 4) taller than its line (measured black-box,
            // docs/ui/REPORT.md Fidelity round 1; §17.4.38 tcBorders, §17.4.39 tblBorders).
            let bw = |b: &Option<Border>| b.as_ref().map_or(0.0, border_extent);
            // §17.4.42 tblCellMar top / bottom add to the borders (measured black-box:
            // 7.2 / 3.6 pt margins make a Table Grid row 0.48 + 10.8 pt taller than its line).
            let inset = match spacing {
                Some(s) => [
                    2.0 * s + if first_row { bw(&frame_edges[0]) } else { 0.0 },
                    if last_row {
                        2.0 * s + bw(&frame_edges[2])
                    } else {
                        0.0
                    },
                ],
                None => [0.0, 0.0],
            };
            if !continued && !pl.hidden {
                row_top_border = row_top_border.max(bw(&edges[0]));
            }
            if last_row && spacing.is_none() {
                row_bottom_border = row_bottom_border.max(bw(&edges[2]));
            }
            let mt = inset[0] + bw(&edges[0]) + cell_top;
            let mb = if spacing.is_some() {
                bw(&edges[2]) + inset[1]
            } else if last_row {
                bw(&edges[2])
            } else {
                0.0
            } + cell_bottom;
            let needed = content_h + mt + mb;
            if rows_spanned > 1 {
                tall.push((ri, rows_spanned, needed));
            } else if !continued {
                h = h.max(needed);
            }
            // §17.13.5.4 cellIns / §17.13.5.3 cellDel / §17.13.5.6 cellMerge shown in markup.
            let revision = markup
                .then(|| cell_highlight(&cell.props, &ctx.marks))
                .flatten();
            cells.push(CellBox {
                x: cx,
                w,
                content,
                content_h,
                margins: [ml, mr, mt, mb],
                shading: if pl.hidden {
                    None
                } else {
                    crate::charfx::mixed_shading(
                        cell.props.shading,
                        cell.props.shading_pattern.as_ref(),
                    )
                },
                pattern: if pl.hidden {
                    None
                } else {
                    crate::charfx::shade_pattern(
                        cell.props.shading,
                        cell.props.shading_pattern.as_ref(),
                    )
                },
                edges: if pl.hidden {
                    [None, None, None, None]
                } else {
                    edges
                },
                diagonals: if pl.hidden || continued {
                    [None, None]
                } else {
                    cell.props
                        .diagonals
                        .clone()
                        .map(|d| d.filter(Border::is_visible))
                },
                v_align,
                continued,
                merged_below,
                rows_spanned,
                span_below: 0.0,
                revision,
                inset,
            });
        }
        // The widest border of the row moves the text of all its cells (measured black-box:
        // one cell of two with a 4.5 pt line above it, both texts 3.5 pt lower).
        if spacing.is_none() {
            let extent = |b: &Option<Border>| b.as_ref().map_or(0.0, border_extent);
            for c in &mut cells {
                let top = row_top_border - extent(&c.edges[0]);
                let bottom = if ri + 1 == nrows {
                    row_bottom_border - extent(&c.edges[2])
                } else {
                    0.0
                };
                if c.continued || top + bottom <= 0.0 {
                    continue;
                }
                c.margins[2] += top.max(0.0);
                c.margins[3] += bottom.max(0.0);
                if c.rows_spanned == 1 {
                    h = h.max(c.content_h + c.margins[2] + c.margins[3]);
                }
            }
        }
        // Row height rule (§17.4.81 trHeight).
        match row.props.height {
            Some((v, HeightRule::Exact)) => h = v.to_pt(),
            // An at-least height is measured between the row's borders (an exact one
            // includes them): layout round 12, reference PDF — rows of 600 twips under
            // sz 4 / 12 borders 30.48 / 31.47 pt apart at least, exact rows 30 pt; the
            // table's last row also leaves its bottom border out (sz 12: the next line is a\n            // further 1.44 pt lower).
            Some((v, HeightRule::AtLeast)) => {
                h = h.max(v.to_pt() + row_top_border + row_bottom_border);
            }
            None => {}
        }
        // Tracked rows (§17.13.5.19 ins / §17.13.5.12 del in trPr): hidden in the final
        // / original views (their paragraphs keep their ids), tinted in markup.
        let hidden = match ctx.view {
            RevisionView::Markup => false,
            RevisionView::Final => row.props.del.is_some(),
            RevisionView::Original => row.props.ins.is_some(),
        };
        if hidden {
            for c in &mut cells {
                c.content.clear();
                c.content_h = 0.0;
                c.shading = None;
                c.edges = [None, None, None, None];
                c.diagonals = [None, None];
            }
            h = 0.0;
        }
        // Hidden reviewers' rows, and all of them with insertions and deletions hidden, stay
        // plain (as their text and cells do).
        let shown = |author: &str| !ctx.marks.hide_ins_del && !ctx.marks.hides(author);
        let revision = match (&row.props.del, &row.props.ins) {
            (Some(m), _) if markup && !shown(&m.info.author) => None,
            (None, Some(m)) if markup && !shown(&m.info.author) => None,
            (Some(m), _) if markup => Some((crate::style::author_color(&m.info.author), true)),
            (None, Some(m)) if markup => Some((crate::style::author_color(&m.info.author), false)),
            _ => None,
        };
        // Change bar: cell/row/table property changes and grid changes. Inserted, deleted,
        // merged and split cells are highlighted instead; their changed-line bar is the
        // markup's own (black-box: the reference draws only its grey bar in the margin
        // beside them, the one it draws for changed text).
        let changed = row
            .cells
            .iter()
            .find_map(|c| c.props.change.as_ref().map(|ch| &ch.info))
            .or(row.props.change.as_ref().map(|ch| &ch.info))
            .or(t.props.change.as_ref().map(|ch| &ch.info))
            .filter(|i| markup && !ctx.marks.hides(&i.author))
            .map(|i| crate::style::author_color(&i.author));
        // §17.13.5.37 trPrChange: the original view repeats the previous header rows.
        let header = match (&row.props.change, ctx.view) {
            (Some(ch), RevisionView::Original) => ch.header,
            _ => row.props.header,
        };
        // §17.4.78: only the rows from the first one on are headings.
        let header = header && rows.iter().all(|r| r.header);
        let outer = outer_objects
            .into_iter()
            .filter(|_| !hidden)
            .map(|(cell, o)| OuterObject {
                y: o.y + cells.get(cell).map_or(0.0, |c| c.margins[2]),
                ..o
            })
            .collect();
        rows.push(RowBox {
            outer,
            h: if hidden { 0.0 } else { h.max(1.0) },
            own_h: if hidden { 0.0 } else { h.max(1.0) },
            borders: match row.props.height {
                _ if hidden => 0.0,
                Some((_, HeightRule::Exact)) => 0.0,
                _ => row_top_border + row_bottom_border,
            },
            closing: match row.props.height {
                _ if hidden || spacing.is_some() || ri + 1 == nrows => 0.0,
                Some((_, HeightRule::Exact)) => 0.0,
                _ => cells
                    .iter()
                    .filter_map(|c| c.edges[2].as_ref())
                    .map(border_extent)
                    .fold(0.0, f32::max),
            },
            cells,
            header,
            cant_split: row.props.cant_split,
            keep_next: row_keep_next(ctx.doc, t, row),
            exact: matches!(row.props.height, Some((_, HeightRule::Exact))),
            last: ri + 1 == nrows,
            revision,
            changed,
            frame: spacing.map(|_| {
                Box::new(SpacedFrame {
                    x0: 0.0,
                    x1: total,
                    edges: frame_edges.clone(),
                    first: ri == 0,
                    last: ri + 1 == nrows,
                })
            }),
        });
    }
    for (ri, span, need) in tall {
        let end = (ri + span).min(rows.len());
        let have: f32 = rows[ri..end].iter().map(|r| r.h).sum();
        if need > have {
            if let Some(last) = rows.get_mut(end - 1) {
                last.h += need - have;
            }
        }
    }
    for ri in 0..rows.len() {
        for ci in 0..rows[ri].cells.len() {
            let span = rows[ri].cells[ci].rows_spanned;
            if span > 1 {
                let end = (ri + span).min(rows.len());
                let below: f32 = rows[ri + 1..end].iter().map(|r| r.h).sum();
                rows[ri].cells[ci].span_below = below;
            }
        }
    }
    Ok(TableBox {
        x,
        grid,
        rows,
        float: t.props.float.clone(),
        overlap_never: t.props.overlap.as_deref() == Some("never"),
    })
}

/// Render a row (or a split part of it) `h` tall as a band. `force_top` / `force_bottom`
/// draw the edge even where a merge or page split would normally hide it.
pub(crate) fn row_band(
    row: &RowBox,
    h: f32,
    table_x: f32,
    force_top: bool,
    force_bottom: bool,
) -> Band {
    let mut band = Band::empty(h);
    let mut row_end = None;
    if let (Some(first), Some(last)) = (row.cells.first(), row.cells.last()) {
        let (rx0, rx1) = (table_x + first.x, table_x + last.x + last.w);
        // The end-of-row mark's place: right of the row, as tall as the first line of
        // its last cell.
        let mt = last.margins[2];
        let (top, lh, base) = last
            .content
            .iter()
            .find_map(|(t, b)| {
                b.lines
                    .first()
                    .map(|l| (mt + t + l.top, l.height, mt + t + l.baseline))
            })
            .unwrap_or((mt, h.min(14.0), mt + h.min(14.0) * 0.8));
        row_end = Some(Line {
            top,
            height: lh,
            baseline: base,
            fragments: Vec::new(),
            source: LineSource::RowEnd,
            start: 0,
            end: 0,
            carets: vec![(0, rx1)].into(),
            rotation: None,
            clip: None,
            cell: None,
        });
        if let Some((color, deleted)) = row.revision {
            // Light tint of the author's colour behind the row; deleted rows struck out.
            let tint = |c: u8| (f32::from(c) * 0.2 + 255.0 * 0.8) as u8;
            band.items.push(PageItem::Rect {
                x: rx0,
                y: 0.0,
                w: rx1 - rx0,
                h,
                color: Color {
                    r: tint(color.r),
                    g: tint(color.g),
                    b: tint(color.b),
                },
                layer: Layer::Back,
                pattern: None,
            });
            if deleted {
                band.items.push(PageItem::Rule {
                    x1: rx0,
                    y1: h / 2.0,
                    x2: rx1,
                    y2: h / 2.0,
                    width: 1.0,
                    color,
                    style: "single".into(),
                });
            }
        }
        if let Some(color) = row.changed.or(row.revision.map(|r| r.0)) {
            // Change bar left of the table.
            band.items.push(PageItem::Rule {
                x1: rx0 - 6.0,
                y1: 0.0,
                x2: rx0 - 6.0,
                y2: h,
                width: 1.5,
                color,
                style: "single".into(),
            });
        }
    }
    for c in &row.cells {
        let x0 = table_x + c.x;
        let x1 = x0 + c.w;
        if let Some(color) = c.revision {
            // Tracked cell: the whole cell filled with its highlight (no cross-out).
            band.items.push(PageItem::Rect {
                x: x0,
                y: 0.0,
                w: c.w,
                h,
                color,
                layer: Layer::Back,
                pattern: None,
            });
        }
        let spaced = row.frame.is_some();
        let (cy0, cy1) = if spaced {
            (c.inset[0], (h - c.inset[1]).max(c.inset[0]))
        } else {
            (0.0, h)
        };
        if let Some(color) = c.shading {
            band.items.push(PageItem::Rect {
                x: x0,
                y: cy0,
                w: c.w,
                h: cy1 - cy0,
                color,
                layer: Layer::Back,
                pattern: c.pattern,
            });
        }
        if !c.continued {
            let [ml, _, mt, mb] = c.margins;
            let free = (h + c.span_below - mt - mb - c.content_h).max(0.0);
            // §17.4.84 vAlign
            let dy = mt
                + match c.v_align {
                    CellVAlign::Top => 0.0,
                    CellVAlign::Center => free / 2.0,
                    CellVAlign::Bottom => free,
                };
            for (top, b) in &c.content {
                let (from, first) = (band.lines.len(), band.items.len());
                band.absorb(b.translated(x0 + ml, dy + top));
                if row.exact {
                    for item in &mut band.items[first..] {
                        cut_picture(item, h + c.span_below);
                    }
                }
                for l in &mut band.lines[from..] {
                    // The lines of a table in the cell keep their own cell.
                    let cell = *l.cell.get_or_insert([x0, 0.0, c.w, h + c.span_below]);
                    let low = cell[1] + cell[3];
                    if row.exact && l.rotation.is_none() && l.top + l.height > low + 0.01 {
                        // Only the height is cut: the text may hang out of the cell's sides.
                        l.clip
                            .get_or_insert([x0 - c.w, 0.0, 3.0 * c.w, h + c.span_below]);
                    }
                }
            }
        }
        let [top, right, bottom, left] = &c.edges;
        // A line between rows lies below their boundary and the table's last one above its
        // end, in the room left for it, so it never covers text (measured black-box).
        let below = |b: &Border, y: f32| y + border_extent(b) / 2.0;
        if spaced {
            // §17.4.44: every cell is boxed on its own.
            if let Some(b) = top {
                band.items.push(rule(b, x0, cy0, x1, cy0));
            }
            if let Some(b) = bottom {
                band.items.push(rule(b, x0, cy1, x1, cy1));
            }
            if let Some(b) = left {
                band.items.push(rule(b, x0, cy0, x0, cy1));
            }
            if let Some(b) = right {
                band.items.push(rule(b, x1, cy0, x1, cy1));
            }
            continue;
        }
        if let Some(b) = top.as_ref().filter(|_| force_top || !c.continued) {
            let y = below(b, 0.0);
            band.items.push(rule(b, x0, y, x1, y));
        }
        if let Some(b) = bottom.as_ref().filter(|_| force_bottom || !c.merged_below) {
            let y = below(b, if row.last { h - border_extent(b) } else { h });
            band.items.push(rule(b, x0, y, x1, y));
        }
        if let Some(b) = left {
            band.items.push(rule(b, x0, 0.0, x0, h));
        }
        if let Some(b) = right {
            band.items.push(rule(b, x1, 0.0, x1, h));
        }
        // Diagonal borders run corner to corner across the whole (merged) cell box
        // (§17.4.80 tl2br, §17.4.79 tr2bl); a vMerge continuation has none of its own.
        // The reference word processor joins the inner corners of the cell's borders
        // (measured in its PDF export: the line starts where the top and left border
        // strokes end).
        if c.diagonals.iter().any(Option::is_some) {
            let half = |e: &Option<Border>| e.as_ref().map_or(0.0, |b| border_width(b) / 2.0);
            let bottom = if c.edges[2].is_some() {
                &c.edges[2]
            } else {
                &c.edges[0]
            };
            let (l, r) = (x0 + half(left), x1 - half(right));
            let extent = |e: &Option<Border>| e.as_ref().map_or(0.0, border_extent);
            let end = if row.last { extent(bottom) } else { 0.0 };
            let (t, b) = (extent(top), h + c.span_below - end);
            if let Some(d) = &c.diagonals[0] {
                band.items.push(rule(d, l, t, r, b));
            }
            if let Some(d) = &c.diagonals[1] {
                band.items.push(rule(d, r, t, l, b));
            }
        }
        // Gridlines where a cell edge has no border (View Gridlines).
        if TABLE_GRID.with(std::cell::Cell::get) {
            if top.is_none() && (force_top || !c.continued) {
                band.items.push(grid_rule(x0, 0.0, x1, 0.0));
            }
            if bottom.is_none() && (force_bottom || !c.merged_below) {
                band.items.push(grid_rule(x0, h, x1, h));
            }
            if left.is_none() {
                band.items.push(grid_rule(x0, 0.0, x0, h));
            }
            if right.is_none() {
                band.items.push(grid_rule(x1, 0.0, x1, h));
            }
        }
    }
    // The table's own frame around cells set apart (§17.4.44 tblCellSpacing).
    if let Some(f) = &row.frame {
        let (x0, x1) = (table_x + f.x0, table_x + f.x1);
        let [top, right, bottom, left] = &f.edges;
        if let Some(b) = top.as_ref().filter(|_| f.first || force_top) {
            band.items.push(rule(b, x0, 0.0, x1, 0.0));
        }
        if let Some(b) = bottom.as_ref().filter(|_| f.last || force_bottom) {
            band.items.push(rule(b, x0, h, x1, h));
        }
        if let Some(b) = left {
            band.items.push(rule(b, x0, 0.0, x0, h));
        }
        if let Some(b) = right {
            band.items.push(rule(b, x1, 0.0, x1, h));
        }
    }
    // After the cells' lines (the first line of a row stays its first cell's).
    band.lines.extend(row_end);
    band
}

/// Cut an inline picture at `low`, the end of its row of exact height (§17.18.37).
fn cut_picture(item: &mut PageItem, low: f32) {
    let PageItem::Image {
        y,
        h,
        crop,
        rotation,
        z: 0,
        ..
    } = item
    else {
        return;
    };
    if *rotation != 0.0 || *y + *h <= low + 0.01 || *h <= 0.0 {
        return;
    }
    let left = (low - *y).max(0.0);
    let c = crop.get_or_insert([0.0; 4]);
    // The part of the picture shown so far loses its lower end.
    c[3] += (1.0 - c[1] - c[3]) * (1.0 - left / *h);
    *h = left;
}

/// The lines under the vertically merged cells of `row`, `y` its end, where the next page
/// goes on with them (§17.4.84 vMerge; reference, layout round 18).
pub(crate) fn merged_closing(row: &RowBox, table_x: f32, y: f32) -> Vec<PageItem> {
    row.cells
        .iter()
        .filter(|c| c.merged_below && row.frame.is_none())
        .filter_map(|c| {
            let b = c.edges[2].as_ref()?;
            let (x, y) = (table_x + c.x, y + border_extent(b) / 2.0);
            Some(rule(b, x, y, x + c.w, y))
        })
        .collect()
}

/// Notes referenced anywhere in a row.
pub(crate) fn row_notes(row: &RowBox) -> Vec<NoteKey> {
    row.cells
        .iter()
        .flat_map(|c| c.content.iter().flat_map(|(_, b)| b.notes.iter().copied()))
        .collect()
}

/// Bands of a cell with their tops.
type Bands = Vec<(f32, Band)>;

/// Widow / orphan control of the paragraph a row split cuts through (ECMA-376 Part 1,
/// §17.3.1.44 widowControl), as the body flow does: one line left after the break
/// takes another with it, and a paragraph's first line alone before the break moves
/// on. `a` / `b` are a cell's bands before / after the break, in content order.
fn keep_widow_lines(mut a: Bands, mut b: Bands) -> (Bands, Bands) {
    let para = |band: &Band| {
        band.widow_control
            .then(|| band.lines.first().map(|l| l.source))
            .flatten()
    };
    let Some(src) = b.first().and_then(|(_, band)| para(band)) else {
        return (a, b);
    };
    let before = a
        .iter()
        .rev()
        .take_while(|(_, band)| para(band) == Some(src))
        .count();
    if before == 0 {
        return (a, b);
    }
    let after = b
        .iter()
        .take_while(|(_, band)| para(band) == Some(src))
        .count();
    let mut take = before;
    if after == 1 && take >= 2 {
        take -= 1; // widow: never leave the last line alone
    }
    let starts_here = a[a.len() - before]
        .1
        .lines
        .first()
        .is_some_and(|l| l.start == 0);
    if take == 1 && starts_here {
        take = 0; // orphan: never leave the first line alone
    }
    let moved = a.split_off(a.len() - (before - take));
    b.splice(0..0, moved);
    (a, b)
}

/// Whether the first paragraph of the row's first cell has §17.3.1.14 keepNext, itself or
/// through its table's style.
pub(crate) fn row_keep_next(doc: &Document, t: &Table, row: &bo_model::Row) -> bool {
    let Some(Block::Paragraph(p)) = row.cells.first().and_then(|c| c.blocks.first()) else {
        return false;
    };
    crate::style::para_props(doc, p)
        .keep_next
        .or_else(|| table_style_ppr(doc, t).and_then(|s| s.keep_next))
        .unwrap_or(false)
}

/// Height of the smallest part of a row that a page may end with (§17.4.6 cantSplit): the
/// lines each cell keeps together at its top, else the whole row.
pub(crate) fn row_head(row: &RowBox) -> f32 {
    if row.cant_split || row.header {
        return row.h + row.closing;
    }
    let mut ends: Vec<f32> = row
        .cells
        .iter()
        .flat_map(|c| {
            let room = c.margins[2] + c.margins[3];
            c.content
                .iter()
                .map(move |(top, b)| top + b.h + b.after + room)
        })
        .filter(|h| *h > 6.0 && *h < row.h)
        .collect();
    ends.sort_by(f32::total_cmp);
    ends.into_iter()
        .take(64)
        .find_map(|h| split_row(row, h + row.closing).map(|(a, _)| a.h))
        .unwrap_or(row.h)
        + row.closing
}

/// Split a row so that the first part is `avail` tall (ECMA-376 Part 1, §17.4.6 cantSplit
/// unset: rows may break across pages). Returns `None` when nothing fits or nothing remains.
pub(crate) fn split_row(row: &RowBox, avail: f32) -> Option<(RowBox, RowBox)> {
    let avail = avail - row.closing;
    let mut first = row.clone();
    let mut rest = row.clone();
    let mut any_first = false;
    let mut any_rest = false;
    let mut rest_h = 0.0f32;
    let mut first_h = 0.0f32;
    // A cell merged with those of the rows below (§17.4.84 vMerge) takes what the others
    // leave it (measured, layout round 18: 640 cases).
    let merged = |c: &CellBox| c.rows_spanned > 1;
    for (ci, c) in row.cells.iter().enumerate().filter(|(_, c)| !merged(c)) {
        let [_, _, mt, mb] = c.margins;
        let (a, b) = cut_bands(&c.content, avail - mt - mb, false);
        // A cell that would show nothing before the break (its first line or picture is too
        // tall, or widow control takes its lines along) moves the whole row on (measured
        // black-box, layout round 17: 55 rows beside a 100 pt line, 3 and 4 line paragraphs).
        if a.iter().all(|(_, band)| band.lines.is_empty())
            && b.iter().any(|(_, band)| !band.lines.is_empty())
        {
            return None;
        }
        any_first |= !a.is_empty();
        any_rest |= !b.is_empty();
        first_h = first_h.max(bands_height(&a) + mt + mb);
        rest_h = rest_h.max(bands_height(&b) + mt + mb);
        // The first part is aligned in its own height, the rest starts at the top (measured,
        // layout round 19: 60 rows).
        first.cells[ci].set_part(a, c.v_align);
        rest.cells[ci].set_part(b, CellVAlign::Top);
    }
    if !any_first || !any_rest {
        return None;
    }
    // The part before the break ends below its last line (its bottom border drawn
    // there, as in the reference word processor), not at the page bottom.
    first.h = first_h.min(avail);
    rest.h = rest_h.max(1.0);
    first.own_h = first.h;
    rest.own_h = rest.h;
    for (ci, c) in row.cells.iter().enumerate().filter(|(_, c)| merged(c)) {
        let (a, b) = cut_cell(c, first.h - c.margins[2] - c.margins[3]);
        first.cells[ci].set_part(a, c.v_align);
        rest.cells[ci].set_part(b, CellVAlign::Top);
    }
    Some((first, rest))
}

/// Height of the content `bands` of a cell.
fn bands_height(bands: &[(f32, Band)]) -> f32 {
    bands
        .iter()
        .map(|(t, band)| t + band.h + band.after)
        .fold(0.0f32, f32::max)
}

/// The content of a merged cell that ends above `limit`, and the rest from 0 on. The space
/// after a paragraph (§17.3.1.33) may be cut off (measured, layout round 18).
pub(crate) fn cut_cell(c: &CellBox, limit: f32) -> (Bands, Bands) {
    cut_bands(&c.content, limit, true)
}

fn cut_bands(content: &[(f32, Band)], limit: f32, cut_after: bool) -> (Bands, Bands) {
    let end = |top: f32, band: &Band| top + band.h + if cut_after { 0.0 } else { band.after };
    let (mut a, b): (Bands, Bands) = content
        .iter()
        .cloned()
        .partition(|(top, band)| end(*top, band) <= limit + 0.01);
    for (top, band) in &mut a {
        band.after = band.after.min((limit - *top - band.h).max(0.0));
    }
    let (a, b) = keep_widow_lines(a, b);
    let base = b.iter().map(|(t, _)| *t).fold(f32::INFINITY, f32::min);
    let b = b.into_iter().map(|(t, band)| (t - base, band)).collect();
    (a, b)
}

impl CellBox {
    /// Shows only the part `content` of its content.
    pub(crate) fn set_part(&mut self, content: Bands, v_align: CellVAlign) {
        self.content_h = bands_height(&content);
        self.content = content;
        self.v_align = v_align;
        self.span_below = 0.0;
    }

    /// Height its content needs.
    pub(crate) fn need(&self) -> f32 {
        self.content_h + self.margins[2] + self.margins[3]
    }
}

/// Measures the rows `from..=to` again: each has its own height, and the last row of a
/// vertical merge starting in `start..` grows by what the merged content needs more.
pub(crate) fn grow_rows(rows: &mut [RowBox], start: usize, from: usize, to: usize) {
    let to = to.min(rows.len().saturating_sub(1));
    for r in rows.iter_mut().take(to + 1).skip(from) {
        r.h = r.own_h;
    }
    let merges = |rows: &[RowBox], s: usize| -> Vec<(usize, usize, f32)> {
        rows.get(s).map_or(Vec::new(), |r| {
            let cells = r.cells.iter().enumerate();
            cells
                .filter(|(_, c)| c.rows_spanned > 1)
                .map(|(ci, c)| (ci, (s + c.rows_spanned - 1).min(to), c.need()))
                .collect()
        })
    };
    for s in start..=to {
        for (_, end, need) in merges(rows, s) {
            let have: f32 = rows[s..=end].iter().map(|r| r.h).sum();
            if end >= from && need > have {
                rows[end].h += need - have;
            }
        }
    }
    for s in from..=to {
        for (ci, end, _) in merges(rows, s) {
            rows[s].cells[ci].span_below = rows[s + 1..=end].iter().map(|r| r.h).sum();
        }
    }
}

#[cfg(test)]
mod cut_tests {
    use super::{cut_picture, Layer, PageItem};

    #[test]
    fn a_picture_ends_with_its_row_of_exact_height() {
        let picture = |y: f32, crop| PageItem::Image {
            x: 0.0,
            y,
            w: 40.0,
            h: 100.0,
            media: "m".into(),
            crop,
            rotation: 0.0,
            layer: Layer::Front,
            alpha: 1.0,
            z: 0,
            body: true,
        };
        let cut = |y, crop| {
            let mut item = picture(y, crop);
            cut_picture(&mut item, 60.0);
            let PageItem::Image { h, crop, .. } = item else {
                panic!("picture");
            };
            (h, crop)
        };
        assert_eq!(cut(-50.0, None), (100.0, None));
        assert_eq!(cut(10.0, None), (50.0, Some([0.0, 0.0, 0.0, 0.5])));
        // Half of what an own crop leaves.
        assert_eq!(
            cut(10.0, Some([0.0, 0.25, 0.0, 0.25])),
            (50.0, Some([0.0, 0.25, 0.0, 0.5]))
        );
    }
}
