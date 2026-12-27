//! Extra BlueSheet paste options (CORE-PASTE-001): keep the copied columns'
//! widths (ECMA-376 Part 1, §18.3.1.13 col `@width`) and paste without borders
//! (§18.8.4 border), applied in the same undo step as the paste.

use super::SheetEngine;
use crate::Result;
use bo_model::sheet::{CellRange, ColInfo, Workbook};
use bo_sheet::style::{BorderPreset, BorderSpec};

/// What a paste does besides the cells.
#[derive(Debug, Clone, Default)]
pub(super) struct PasteExtras {
    /// Destination column of each copied column with a width of its own, and its record.
    widths: Vec<(u32, ColInfo)>,
    /// Remove the borders of the pasted cells.
    no_borders: bool,
    /// The conditional formats of the target stay beside the pasted ones.
    pub(super) merge_rules: bool,
}

impl SheetEngine {
    /// Prepare the extras of a paste at column `col` of `sheet` (before the edit).
    pub(super) fn paste_extras(
        &mut self,
        sheet: usize,
        col: u32,
        transpose: bool,
        col_widths: bool,
        no_borders: bool,
    ) -> Result<PasteExtras> {
        let mut out = PasteExtras {
            no_borders,
            ..PasteExtras::default()
        };
        // Transposed columns become rows: no width to carry over.
        let Some(clip) = self.clip.clone().filter(|_| col_widths && !transpose) else {
            return Ok(out);
        };
        let (first, last) = (clip.range.first.col, clip.range.last.col);
        let src = self.wb()?.sheets.get(clip.sheet);
        for c in src.map_or(&[][..], |ws| ws.cols.as_slice()) {
            if c.width.is_none() && !c.hidden {
                continue;
            }
            for i in c.min.max(first)..=c.max.min(last) {
                out.widths.push((col + (i - first), c.clone()));
            }
        }
        Ok(out)
    }
}

/// Apply the extras to the pasted `target` range (inside the paste's edit).
pub(super) fn apply(wb: &mut Workbook, sheet: usize, target: CellRange, extras: &PasteExtras) {
    if extras.no_borders {
        let spec = BorderSpec {
            preset: BorderPreset::None,
            style: String::new(),
            color: None,
        };
        bo_sheet::style::apply_borders(wb, sheet, target, &spec);
    }
    if let Some(ws) = wb.sheets.get_mut(sheet) {
        for (c, from) in &extras.widths {
            bo_sheet::line_copy::set_width(ws, *c, from);
        }
    }
}
