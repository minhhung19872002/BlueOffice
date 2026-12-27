//! Text of a table cell around the objects anchored in it (ECMA-376 Part 1, §20.4.2.17
//! wrapSquare, §20.4.2.19 wrapTopAndBottom, §20.4.2.20 wrapTight; measured in 78 cells of
//! compatibility modes 14 and 15, docs/ui/REPORT.md "Dàn trang vòng 19").

use crate::blocks::{stack_blocks, Band, Ctx, Stack};
use crate::drawing::Float;
use crate::flow::{wrap_area, Excl, SideZone};
use crate::paragraph::{WrapZone, MIN_SEGMENT};
use crate::LayoutError;
use bo_model::{Anchor, Block, RunContent, Wrap, WrapText};

const EPS: f32 = 0.01;

/// Where the objects of a cell go.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CellRoom {
    /// Width of the cell's text.
    pub width: f32,
    /// Left and right cell margins (§17.4.42 tblCellMar).
    pub margins: (f32, f32),
}

impl CellRoom {
    /// Left edge of an object `w` wide from that of the cell's text: aligned within the text,
    /// from the edge of the cell for one placed from the page; one text flows around stays
    /// inside the cell.
    pub fn object_x(self, a: &Anchor, w: f32) -> f32 {
        let (left, right) = self.margins;
        let start = if a.h_relative == "page" { -left } else { 0.0 };
        let x = match a.h_align.as_deref() {
            Some("center") => (self.width - w) / 2.0,
            Some("right" | "outside") => self.width - w,
            Some(_) => 0.0,
            None => start + a.x.to_pt(),
        };
        if a.wrap == Wrap::None {
            x
        } else {
            x.min(self.width + right - w).max(-left)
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
            let size = (f.img.width.to_pt(), f.img.height.to_pt());
            let at = (self.room.object_x(a, size.0), top + a.y.to_pt());
            let Some(area) = wrap_area(a, at, size) else {
                continue;
            };
            let area = self.beside(area);
            // The row holds the object; from compatibility mode 15 on its distance too.
            let (y0, y1) = span(&area);
            self.low = self.low.max(if self.modern { y1 } else { at.1 + size.1 });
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
    a.wrap != Wrap::None
        && a.v_align.is_none()
        && matches!(a.v_relative.as_str(), "paragraph" | "line")
        && (modern || !a.flags.out_of_cell)
}

/// Stack the blocks of a table cell, its text around the objects anchored in it.
pub(crate) fn stack_cell(
    ctx: &mut Ctx<'_>,
    blocks: &[Block],
    body: bool,
    room: CellRoom,
) -> Result<Stack, LayoutError> {
    let modern = ctx.doc.modern_layout();
    let objects = blocks
        .iter()
        .filter_map(|b| match b {
            Block::Paragraph(p) => Some(p),
            _ => None,
        })
        .flat_map(|p| p.runs.iter().flat_map(|r| r.content.iter()))
        .filter(|c| match c {
            RunContent::Image(i) => i.anchor.as_ref().is_some_and(|a| flows(a, modern)),
            _ => false,
        })
        .count();
    if objects == 0 {
        return stack_blocks(ctx, blocks, room.width, body, None);
    }
    let start = (
        ctx.lists.clone(),
        ctx.other_lists.clone(),
        ctx.next_id,
        ctx.endnote_order.clone(),
        ctx.note,
        ctx.textbox,
    );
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
        let stack = stack_blocks(ctx, blocks, room.width, body, None);
        let done = ctx.cell_wrap.take();
        let stack = stack?;
        match done {
            Some(w) if w.again => wrap = CellWrap { again: false, ..w },
            _ => return Ok(stack),
        }
        (ctx.lists, ctx.other_lists) = (start.0.clone(), start.1.clone());
        ctx.next_id = start.2;
        ctx.endnote_order.clone_from(&start.3);
        (ctx.note, ctx.textbox) = (start.4, start.5);
    }
}
