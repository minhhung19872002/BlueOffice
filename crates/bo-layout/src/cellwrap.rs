//! Text of a table cell, a header or a footer around the objects anchored in it (ECMA-376
//! Part 1, §20.4.2.17 wrapSquare, §20.4.2.19 wrapTopAndBottom, §20.4.2.20 wrapTight; measured
//! in 78 cells, 126 headers and 42 footers of compatibility modes 14 and 15, docs/ui/REPORT.md "Dàn trang
//! vòng 19").

use crate::blocks::{Band, Ctx, Stack};
use crate::drawing::Float;
use crate::flow::{wrap_area, Excl, SideZone};
use crate::paragraph::{WrapZone, MIN_SEGMENT};
use crate::style::ListCounters;
use crate::types::NoteKey;
use crate::LayoutError;
use bo_model::{Anchor, Block, RunContent, Wrap, WrapText};

const EPS: f32 = 0.01;

/// Where the objects of a cell, a header or a footer go.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CellRoom {
    /// Width of the text.
    pub width: f32,
    /// Left and right cell margins (§17.4.42 tblCellMar) or page margins.
    pub margins: (f32, f32),
    /// A header or footer rather than a cell.
    pub page: bool,
    /// Tops of the page, of its text area and of its bottom margin from the top of a header or
    /// footer (§20.4.3.5 ST_RelFromV).
    pub tops: Option<(f32, f32, f32)>,
}

impl CellRoom {
    /// Left edge of an object `w` wide from that of the cell's text: aligned within the text,
    /// from the edge of the cell for one placed from the page; one text flows around stays
    /// inside the cell or the page.
    pub fn object_x(self, a: &Anchor, w: f32) -> f32 {
        let (left, right) = self.margins;
        // Reference area (§20.4.3.4 ST_RelFromH): start, extent.
        let area = match a.h_relative.as_str() {
            "page" if self.page => (-left, left + self.width + right),
            "leftMargin" | "insideMargin" if self.page => (-left, left),
            "rightMargin" | "outsideMargin" if self.page => (self.width, right),
            _ => (0.0, self.width),
        };
        let x = match a.h_align.as_deref() {
            Some("center") => area.0 + (area.1 - w) / 2.0,
            Some("right" | "outside") => area.0 + area.1 - w,
            Some(_) => area.0,
            None if a.h_relative == "page" => a.x.to_pt() - left,
            None => area.0 + a.x.to_pt(),
        };
        if a.wrap == Wrap::None {
            x
        } else {
            x.min(self.width + right - w).max(-left)
        }
    }

    /// Where the vertical offset of anchor `a` counts from for a paragraph at `top`; `None` for
    /// an object the text does not flow around here.
    fn origin(self, a: &Anchor, top: f32) -> Option<f32> {
        match (a.v_relative.as_str(), self.tops) {
            ("paragraph" | "line", _) => Some(top),
            ("page" | "topMargin", Some((page, ..))) => Some(page),
            ("margin", Some((_, margin, _))) => Some(margin),
            ("bottomMargin", Some((.., bottom))) => Some(bottom),
            _ => None,
        }
    }
}

/// An object of the cell: (block, index in its paragraph).
type Key = (usize, usize);

/// Objects placed in a cell while its text is stacked.
#[derive(Debug, Clone)]
pub(crate) struct CellWrap {
    room: CellRoom,
    modern: bool,
    /// Tops of the paragraphs of the objects placed so far, as they were first placed.
    pins: Vec<(Key, f32)>,
    /// Areas text keeps clear of.
    areas: Vec<(Key, Excl)>,
    /// Lowest place the row must reach.
    pub low: f32,
    /// The text above an object runs into it: to be laid out again.
    again: bool,
}

impl CellWrap {
    /// Place the `floats` of block `k`, whose paragraph starts at `top`, and append the tops
    /// they are placed from. False when text of `bands` above runs into one of them.
    pub fn place(
        &mut self,
        k: usize,
        floats: &[Float],
        top: f32,
        bands: &[(f32, Band)],
        tops: &mut Vec<f32>,
    ) -> bool {
        for (i, f) in floats.iter().enumerate() {
            let key = (k, i);
            let pinned = self.pins.iter().find(|p| p.0 == key).map(|p| p.1);
            let top = pinned.unwrap_or(top);
            tops.push(top);
            let Some(a) = f.img.anchor.as_ref().filter(|a| flows(a, self.modern)) else {
                continue;
            };
            let Some(from) = self.room.origin(a, top) else {
                continue;
            };
            let size = (f.img.width.to_pt(), f.img.height.to_pt());
            let mut at = (self.room.object_x(a, size.0), from + a.y.to_pt());
            // In a cell it stays below the top (measured, 24 of 24 cells).
            if self.modern && !self.room.page {
                at.1 = at.1.max(0.0);
            }
            let Some(area) = wrap_area(a, at, size, self.modern) else {
                continue;
            };
            let area = self.beside(area);
            // The row holds the object; from compatibility mode 15 on its distance too.
            let (y0, y1) = span(&area);
            if !self.room.page {
                self.low = self.low.max(if self.modern { y1 } else { at.1 + size.1 });
            }
            if pinned.is_some() {
                continue;
            }
            self.pins.push((key, top));
            self.areas.push((key, area));
            let meets = |(t, b): &(f32, Band)| {
                !b.lines.is_empty() && *t < y1 - EPS && *t + b.text_h > y0 + EPS
            };
            if bands.iter().any(meets) {
                self.again = true;
                return false;
            }
        }
        true
    }

    /// An object that leaves no room for text on its sides takes the whole width.
    fn beside(&self, area: Excl) -> Excl {
        let Excl::Side(z) = area else { return area };
        let (left, right) = (z.x0, self.room.width - z.x1);
        let room = match z.side {
            WrapText::Left => left,
            WrapText::Right => right,
            WrapText::BothSides | WrapText::Largest => left.max(right),
        };
        if room < MIN_SEGMENT {
            Excl::Band(z.y0, z.y1)
        } else {
            Excl::Side(z)
        }
    }

    /// Where a line `h` high goes from `y` on: below the objects that take the whole width.
    pub fn skip(&self, mut y: f32, h: f32) -> f32 {
        for _ in 0..=self.areas.len() {
            let below = self.areas.iter().find_map(|(_, e)| match e {
                Excl::Band(a, b) if y < b - EPS && y + h > a + EPS => Some(*b),
                _ => None,
            });
            match below {
                Some(b) => y = b,
                None => break,
            }
        }
        y
    }

    /// The objects beside a paragraph that starts at `y` with an extra space before of `lead`.
    pub fn zones(&self, y: f32, lead: f32) -> Vec<WrapZone> {
        let side = |z: &SideZone| WrapZone {
            top: z.y0 - y,
            bottom: (z.y1 - y).max(0.2),
            left: z.x0,
            right: z.x1,
            side: z.side,
            outline: z.outline.as_ref().map(|o| o.offset(0.0, y)),
        };
        let mut zones: Vec<WrapZone> = self
            .areas
            .iter()
            .filter_map(|(_, e)| match e {
                Excl::Side(z) if z.y1 > y + EPS || z.outline.is_none() && z.y1 > y - lead + EPS => {
                    Some(side(z))
                }
                _ => None,
            })
            .collect();
        if !zones.is_empty() {
            zones.extend(self.areas.iter().filter_map(|(_, e)| match e {
                Excl::Band(a, b) if *b > y => Some(WrapZone::band(a - y, b - y)),
                _ => None,
            }));
        }
        zones
    }
}

/// Top and bottom of an area.
fn span(e: &Excl) -> (f32, f32) {
    match e {
        Excl::Band(a, b) => (*a, *b),
        Excl::Side(z) => (z.y0, z.y1),
    }
}

/// Whether text of the cell flows around the object of anchor `a`. Before compatibility mode
/// 15 one with `layoutInCell` off (§20.4.2.3) lies outside the cell.
fn flows(a: &Anchor, modern: bool) -> bool {
    a.wrap != Wrap::None && a.v_align.is_none() && (modern || !a.flags.out_of_cell)
}

/// What stacking a story changes in the context: put back before it is laid out again.
pub(crate) struct StoryState {
    lists: ListCounters,
    other_lists: ListCounters,
    next_id: u32,
    endnotes: Vec<i32>,
    note: Option<(NoteKey, u32)>,
    textbox: Option<(u32, u32)>,
}

impl StoryState {
    pub fn of(ctx: &Ctx<'_>) -> StoryState {
        StoryState {
            lists: ctx.lists.clone(),
            other_lists: ctx.other_lists.clone(),
            next_id: ctx.next_id,
            endnotes: ctx.endnote_order.clone(),
            note: ctx.note,
            textbox: ctx.textbox,
        }
    }

    pub fn restore(&self, ctx: &mut Ctx<'_>) {
        (ctx.lists, ctx.other_lists) = (self.lists.clone(), self.other_lists.clone());
        ctx.next_id = self.next_id;
        ctx.endnote_order.clone_from(&self.endnotes);
        (ctx.note, ctx.textbox) = (self.note, self.textbox);
    }
}

/// Stack the `blocks` of a table cell, a header or a footer with `stack`, the text around the
/// objects anchored in it.
pub(crate) fn stack_around<F>(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    room: CellRoom,
    stack: F,
) -> Result<Stack, LayoutError>
where
    F: Fn(&mut Ctx<'_>) -> Result<Stack, LayoutError>,
{
    let modern = ctx.doc.modern_layout();
    let objects = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .flat_map(|p| p.runs.iter().flat_map(|r| r.content.iter()))
        .filter(|c| match c {
            RunContent::Image(i) => i
                .anchor
                .as_ref()
                .is_some_and(|a| flows(a, modern) && room.origin(a, 0.0).is_some()),
            _ => false,
        })
        .count();
    if objects == 0 {
        return stack(ctx);
    }
    let start = StoryState::of(ctx);
    let mut wrap = CellWrap {
        room,
        modern,
        pins: Vec::new(),
        areas: Vec::new(),
        low: 0.0,
        again: false,
    };
    // Each pass places one more object for good.
    loop {
        ctx.cell_wrap = Some(wrap);
        let laid = stack(ctx);
        let done = ctx.cell_wrap.take();
        let laid = laid?;
        match done {
            Some(w) if w.again => wrap = CellWrap { again: false, ..w },
            _ => return Ok(laid),
        }
        start.restore(ctx);
    }
}
