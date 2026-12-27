//! Copied cells that were not one range: several areas, or the rows a filter shows. They are
//! pasted as one block of values with formats, as on the reference (measured through its
//! object model).

use super::cmd::Clip;
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{CellRange, CellRef, Comment, Worksheet};
use bo_sheet::rule_copy::RuleCopy;
use serde_json::{json, Value};

/// Most ranges whose rules are copied one by one.
const MAX_RULES: usize = 1_000;
/// Most areas of a selection.
const MAX_AREAS: usize = 1_000;
/// Copying areas that do not make one block together, or cutting several.
pub const AREAS: &str = "not possible with several areas";

/// A range of the sheet and where it is in the block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    pub from: CellRange,
    pub at: (u32, u32),
}

fn bad() -> EngineError {
    EngineError::Sheet(AREAS.into())
}

/// The ranges of consecutive rows of `range` that `hidden` leaves.
pub(super) fn shown(range: &CellRange, last: u32, hidden: impl Fn(u32) -> bool) -> Vec<Part> {
    let mut out: Vec<Part> = Vec::new();
    let rows = (range.first.row..=last).filter(|r| !hidden(*r));
    for (at, r) in (0..).zip(rows) {
        match out.last_mut().filter(|p| p.from.last.row + 1 == r) {
            Some(p) => p.from.last.row = r,
            None => out.push(Part {
                from: CellRange::new(
                    CellRef::new(r, range.first.col),
                    CellRef::new(r, range.last.col),
                ),
                at: (at, 0),
            }),
        }
    }
    out
}

/// The notes of the parts, where the block would have them from `first` on.
pub(super) fn notes(ws: &Worksheet, parts: &[Part], first: CellRef) -> Vec<Comment> {
    let mut out = Vec::new();
    for p in parts {
        for mut n in super::notes_cmd::notes_in(ws, &p.from) {
            n.note = Some(n.shape());
            n.move_to(CellRef::new(
                first.row + p.at.0 + (n.cell.row - p.from.first.row),
                first.col + p.at.1 + (n.cell.col - p.from.first.col),
            ));
            out.push(n);
        }
    }
    out
}

impl Clip {
    /// Whether the block was not one range.
    pub(super) fn in_parts(&self) -> bool {
        !self.parts.is_empty()
    }

    /// The cell the one at `(row, column)` of the block was copied from.
    pub(super) fn source(&self, row: u32, col: u32) -> CellRef {
        let of = |p: &Part| {
            let c = CellRef::new(
                p.from.first.row + row.checked_sub(p.at.0)?,
                p.from.first.col + col.checked_sub(p.at.1)?,
            );
            p.from.contains(c).then_some(c)
        };
        let first = self.range.first;
        (self.parts.iter().find_map(of))
            .unwrap_or_else(|| CellRef::new(first.row + row, first.col + col))
    }

    /// The range a picture of the block shows; none of several areas.
    pub(super) fn pictured(&self) -> Option<CellRange> {
        let (Some(a), Some(b)) = (self.parts.first(), self.parts.last()) else {
            return Some(self.range);
        };
        (!self.areas).then(|| CellRange::new(a.from.first, b.from.last))
    }

    /// The copies of the rules of the block into `target`, which it fills once or repeatedly.
    pub(super) fn rules_for(
        &self,
        sheet: usize,
        target: CellRange,
        transpose: bool,
        cut: bool,
    ) -> Vec<RuleCopy> {
        if !self.in_parts() {
            return vec![self.rules_to(sheet, target, transpose, cut)];
        }
        let swap = |(r, c): (u32, u32)| if transpose { (c, r) } else { (r, c) };
        let (h, w) = swap((self.range.rows(), self.range.cols()));
        let tops = (target.first.row..=target.last.row).step_by(h.max(1) as usize);
        let lefts = (target.first.col..=target.last.col).step_by(w.max(1) as usize);
        let tiles = tops.flat_map(|r| lefts.clone().map(move |c| (r, c)));
        let copies = tiles.flat_map(|(r, c)| self.parts.iter().map(move |p| (r, c, p)));
        copies
            .take(MAX_RULES)
            .map(|(r, c, p)| {
                let (dr, dc) = swap(p.at);
                let (rows, cols) = swap((p.from.rows(), p.from.cols()));
                let first = CellRef::new(r + dr, c + dc);
                let last = CellRef::new(first.row + rows - 1, first.col + cols - 1);
                RuleCopy {
                    from_sheet: self.sheet,
                    from: p.from,
                    to_sheet: sheet,
                    to: CellRange::new(first, last),
                    transpose,
                    cut,
                }
            })
            .collect()
    }
}

impl SheetEngine {
    /// Copies the cells of several areas as one block: they have the same rows, the same
    /// columns, or are the crossings of some rows and columns.
    pub(super) fn copy_areas(
        &mut self,
        sheet: usize,
        areas: &[CellRange],
        cut: bool,
    ) -> Result<Value> {
        let mut list: Vec<CellRange> = Vec::new();
        for a in areas {
            if !list.contains(a) {
                list.push(*a);
            }
        }
        if let [one] = list[..] {
            return self.copy(sheet, one, cut);
        }
        if cut || list.len() > MAX_AREAS || list.is_empty() {
            return Err(bad());
        }
        // Every pair of a row band and a column band is there once.
        let mut rows: Vec<(u32, u32)> = list.iter().map(|a| (a.first.row, a.last.row)).collect();
        let mut cols: Vec<(u32, u32)> = list.iter().map(|a| (a.first.col, a.last.col)).collect();
        for bands in [&mut rows, &mut cols] {
            bands.sort_unstable();
            bands.dedup();
            if bands.windows(2).any(|w| w[0].1 >= w[1].0) {
                return Err(bad());
            }
        }
        if rows.len() * cols.len() != list.len() {
            return Err(bad());
        }
        let mut block: Option<Clip> = None;
        let mut at = (0, 0);
        for r in &rows {
            at.1 = 0;
            let mut height = 0;
            for c in &cols {
                let area = CellRange::new(CellRef::new(r.0, c.0), CellRef::new(r.1, c.1));
                self.copy(sheet, area, false)?;
                let Some(clip) = self.clip.take() else {
                    return Err(bad());
                };
                height = clip.range.rows();
                let width = clip.range.cols();
                join(&mut block, clip, at);
                at.1 += width;
            }
            at.0 += height;
        }
        let Some(mut clip) = block else {
            return Err(bad());
        };
        if clip.cells.len() > super::cmd::MAX_CLIP_CELLS {
            return Err(EngineError::Sheet("selection too large to copy".into()));
        }
        clip.range.last = CellRef::new(
            clip.range.first.row + at.0 - 1,
            clip.range.first.col + at.1 - 1,
        );
        clip.cells.sort_by_key(|(r, c, _)| (*r, *c));
        let text = self.block_text(&clip)?;
        self.clip = Some(clip);
        Ok(json!({ "text": text }))
    }

    /// The block as lines of text, as far as it is filled.
    fn block_text(&self, clip: &Clip) -> Result<String> {
        let wb = self.wb()?;
        let last = clip.cells.iter().map(|(_, c, _)| *c).max().unwrap_or(0);
        let mut out = String::new();
        let mut at = (0, 0);
        for (r, c, cell) in &clip.cells {
            while at.0 < *r {
                out.extend(std::iter::repeat_n('\t', (last - at.1) as usize));
                out.push_str("\r\n");
                at = (at.0 + 1, 0);
            }
            out.extend(std::iter::repeat_n('\t', (c - at.1) as usize));
            at.1 = *c;
            let shown = bo_sheet::render::format_cell(wb, cell, &self.locale).text;
            out.push_str(&super::cmd::tsv_field(&shown));
        }
        out.extend(std::iter::repeat_n('\t', (last - at.1) as usize));
        Ok(out)
    }
}

/// Puts the copied `area` at `at` into the block.
fn join(block: &mut Option<Clip>, area: Clip, at: (u32, u32)) {
    let from = area.range;
    let block = block.get_or_insert_with(|| Clip {
        cells: Vec::new(),
        merges: Vec::new(),
        notes: Vec::new(),
        parts: Vec::new(),
        lines: None,
        areas: true,
        ..area.clone()
    });
    // The parts of a filtered area are parts of the block.
    let parts = if area.in_parts() {
        area.parts
    } else {
        vec![Part { from, at: (0, 0) }]
    };
    block.parts.extend(parts.into_iter().map(|p| Part {
        at: (p.at.0 + at.0, p.at.1 + at.1),
        ..p
    }));
    block
        .cells
        .extend(area.cells.into_iter().map(|(r, c, mut cell)| {
            cell.formula = None;
            (r + at.0, c + at.1, cell)
        }));
    let place = |c: CellRef| CellRef::new(c.row + at.0, c.col + at.1);
    (block.merges).extend(
        area.merges
            .iter()
            .map(|m| CellRange::new(place(m.first), place(m.last))),
    );
    let first = block.range.first;
    block.notes.extend(area.notes.into_iter().map(|mut n| {
        n.note = Some(n.shape());
        n.move_to(CellRef::new(
            first.row + at.0 + (n.cell.row - from.first.row),
            first.col + at.1 + (n.cell.col - from.first.col),
        ));
        n
    }));
}
