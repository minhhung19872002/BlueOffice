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
    pub(super) no_borders: bool,
    /// The conditional formats of the target stay beside the pasted ones.
    pub(super) merge_rules: bool,
    /// Pictures, charts and shapes over the copied cells stay behind.
    pub(super) cells_only: bool,
}

impl SheetEngine {
    /// Prepare the extras of a paste at column `col` (before the edit).
    pub(super) fn paste_extras(
        &mut self,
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
        let cols = (self.wb()?.sheets.get(clip.sheet)).map_or(&[][..], |ws| ws.cols.as_slice());
        for i in 0..clip.range.cols() {
            let from = clip.source(0, i).col;
            let own = cols.iter().find(|c| c.min <= from && from <= c.max);
            if let Some(c) = own.filter(|c| c.width.is_some() || c.hidden) {
                out.widths.push((col + i, c.clone()));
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
