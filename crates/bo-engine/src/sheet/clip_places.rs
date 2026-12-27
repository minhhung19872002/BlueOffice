//! The cells a paste writes: every cell of a block, or of a large one (whole columns and rows)
//! only those with something in them on one side or the other.

use super::cmd::{Clip, MAX_CLIP_CELLS};
use crate::{EngineError, Result};
use bo_model::sheet::{CellRange, Worksheet};
use bo_sheet::line_copy::styled_blanks;

/// One cell to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Place {
    /// Offsets in the copied block.
    pub from: (u32, u32),
    /// Top-left cell of the copy it belongs to.
    pub tile: (u32, u32),
    /// The cell.
    pub to: (u32, u32),
}

/// A block copied once or several times.
#[derive(Debug, Clone, Copy)]
pub(super) struct Places {
    /// Top-left cell of the first copy.
    pub at: (u32, u32),
    /// Rows and columns of the copied block.
    pub from: (u32, u32),
    /// Copies down and across.
    pub tiles: (u32, u32),
    /// Rows and columns are swapped.
    pub transpose: bool,
}

impl Places {
    fn size(&self) -> (u32, u32) {
        if self.transpose {
            (self.from.1, self.from.0)
        } else {
            self.from
        }
    }

    fn tops(self) -> impl Iterator<Item = (u32, u32)> {
        let (h, w) = self.size();
        (0..self.tiles.0).flat_map(move |i| {
            (0..self.tiles.1).map(move |j| (self.at.0 + i * h, self.at.1 + j * w))
        })
    }

    fn place(&self, tile: (u32, u32), from: (u32, u32)) -> Place {
        let (r, c) = if self.transpose {
            (from.1, from.0)
        } else {
            from
        };
        Place {
            from,
            tile,
            to: (tile.0 + r, tile.1 + c),
        }
    }

    /// Every cell, copy by copy.
    pub(super) fn all(self) -> impl Iterator<Item = Place> {
        let (rows, cols) = self.from;
        self.tops().flat_map(move |tile| {
            (0..rows).flat_map(move |r| (0..cols).map(move |c| self.place(tile, (r, c))))
        })
    }

    /// The cells with something in them: the copied ones, those at the target, and with
    /// `looks` the empty ones that look like a formatted row or column which the copied lines
    /// (`lined`) did not give its format.
    pub(super) fn used(
        self,
        ws: &Worksheet,
        clip: &Clip,
        target: &CellRange,
        (looks, lined): (bool, bool),
    ) -> Result<Vec<Place>> {
        let too_large = || EngineError::Sheet("paste area too large".into());
        let copies = self.tiles.0 as usize * self.tiles.1 as usize;
        if clip.cells.len().saturating_mul(copies) > MAX_CLIP_CELLS {
            return Err(too_large());
        }
        let (h, w) = self.size();
        let mut out: Vec<Place> = self
            .tops()
            .flat_map(|tile| {
                clip.cells
                    .iter()
                    .map(move |(r, c, _)| self.place(tile, (*r, *c)))
            })
            .collect();
        let mut there = |r: u32, c: u32| {
            let d = (r - self.at.0, c - self.at.1);
            let tile = (r - d.0 % h, c - d.1 % w);
            let d = (r - tile.0, c - tile.1);
            let from = if self.transpose { (d.1, d.0) } else { d };
            out.push(self.place(tile, from));
            out.len() <= 2 * MAX_CLIP_CELLS
        };
        let rows = (target.first.row, 0)..=(target.last.row, u32::MAX);
        for (&(r, c), _) in ws.cells.range(rows) {
            if (target.first.col..=target.last.col).contains(&c) && !there(r, c) {
                return Err(too_large());
            }
        }
        if looks {
            let has = |f: fn(&bo_sheet::line_copy::Lines) -> bool| {
                lined && clip.lines.as_ref().is_some_and(f)
            };
            let cols = !has(|l| l.cols.is_some());
            let rows = !has(|l| l.rows.is_some());
            let blanks = styled_blanks(ws, target, cols, rows, MAX_CLIP_CELLS);
            for (r, c, _) in blanks.ok_or_else(too_large)? {
                there(r, c);
            }
        }
        out.sort_unstable_by_key(|p| p.to);
        out.dedup_by_key(|p| p.to);
        Ok(out)
    }
}
