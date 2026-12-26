//! Paste Special for one side of the copied cells: number formats, column widths, notes,
//! validation rules, or links to the cells (ECMA-376 Part 1, §18.8.31, §18.3.1.13, §18.7,
//! §18.3.1.32). The host combines them with the other pastes in one `batch`.

use super::cmd::{Clip, Recalc, Rng};
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{Cell, CellRange, CellRef, CellValue, Formula, Workbook, MAX_COLS, MAX_ROWS};
use bo_sheet::validation::{cut_rules, origin, rebase};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What is pasted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PasteAspect {
    /// Number formats; the rest of the formatting stays.
    NumberFormats,
    /// Widths of the copied columns.
    Widths,
    /// Notes of the copied cells.
    Comments,
    /// Data validation rules.
    Validation,
    /// `=Sheet!A1` for every copied cell.
    Link,
}

/// Where a paste goes: the copied block repeated over the selection when it fits.
fn target_of(
    clip: &Clip,
    at: CellRef,
    selected: Option<CellRange>,
    transpose: bool,
) -> Result<(CellRange, u32, u32)> {
    let (h, w) = if transpose {
        (clip.range.cols(), clip.range.rows())
    } else {
        (clip.range.rows(), clip.range.cols())
    };
    let fits = |t: &CellRange| {
        t.first == at && t.rows().is_multiple_of(h) && t.cols().is_multiple_of(w) && !clip.cut
    };
    let (rows, cols) = selected
        .filter(fits)
        .map_or((h, w), |t| (t.rows(), t.cols()));
    let last = (
        u64::from(at.row) + u64::from(rows) - 1,
        u64::from(at.col) + u64::from(cols) - 1,
    );
    if last.0 >= u64::from(MAX_ROWS) || last.1 >= u64::from(MAX_COLS) {
        return Err(EngineError::Sheet("paste area outside the sheet".into()));
    }
    if u64::from(rows) * u64::from(cols) > 4_000_000 {
        return Err(EngineError::Sheet("paste area too large".into()));
    }
    let last = CellRef::new(at.row + rows - 1, at.col + cols - 1);
    Ok((CellRange::new(at, last), h, w))
}

/// Top-left cells of the repeated blocks.
fn blocks(target: CellRange, h: u32, w: u32) -> Vec<CellRef> {
    (target.first.row..=target.last.row)
        .step_by(h.max(1) as usize)
        .flat_map(|r| {
            (target.first.col..=target.last.col)
                .step_by(w.max(1) as usize)
                .map(move |c| CellRef::new(r, c))
        })
        .collect()
}

/// `r` of the copied range, in the block at `top`.
fn moved(clip: CellRange, r: CellRange, top: CellRef, transpose: bool) -> CellRange {
    let cell = |c: CellRef| {
        let (dr, dc) = (c.row - clip.first.row, c.col - clip.first.col);
        let (dr, dc) = if transpose { (dc, dr) } else { (dr, dc) };
        CellRef::new(top.row + dr, top.col + dc)
    };
    CellRange::new(cell(r.first), cell(r.last))
}

fn common(a: CellRange, b: CellRange) -> Option<CellRange> {
    let first = CellRef::new(a.first.row.max(b.first.row), a.first.col.max(b.first.col));
    let last = CellRef::new(a.last.row.min(b.last.row), a.last.col.min(b.last.col));
    (first.row <= last.row && first.col <= last.col).then(|| CellRange::new(first, last))
}

/// Gives `target` the validation rules of the copied cells, and only those.
pub(super) fn paste_validation(
    wb: &mut Workbook,
    sheet: usize,
    clip: &Clip,
    target: CellRange,
    (h, w): (u32, u32),
    transpose: bool,
) {
    let Some(source) = wb.sheets.get(clip.sheet) else {
        return;
    };
    let mut new = Vec::new();
    for dv in &source.data_validations {
        let parts: Vec<CellRange> = dv
            .sqref
            .iter()
            .filter_map(|r| common(*r, clip.range))
            .collect();
        if parts.is_empty() {
            continue;
        }
        let was = origin(dv);
        let first = parts[0].first;
        for top in blocks(target, h, w) {
            let mut dv = dv.clone();
            dv.sqref = parts
                .iter()
                .map(|p| moved(clip.range, *p, top, transpose))
                .collect();
            // The first cell keeps its place in the rule; the others follow it.
            let at_first = moved(clip.range, CellRange::new(first, first), top, transpose).first;
            for f in [&mut dv.formula1, &mut dv.formula2].into_iter().flatten() {
                let here = rebase(f, was, (first.row, first.col));
                *f = rebase(&here, (first.row, first.col), (at_first.row, at_first.col));
            }
            new.push(dv);
        }
    }
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return;
    };
    cut_rules(ws, &[target]);
    ws.data_validations.extend(new);
}

impl SheetEngine {
    /// Pastes one aspect of the internal clipboard at `at`; `null` without a clipboard.
    pub(super) fn paste_aspect(
        &mut self,
        sheet: usize,
        at: CellRef,
        aspect: PasteAspect,
        transpose: bool,
        selected: Option<Rng>,
    ) -> Result<Value> {
        let Some(clip) = self.clip.clone() else {
            return Ok(Value::Null);
        };
        self.sheet(sheet)?;
        let (target, h, w) = target_of(&clip, at, selected.map(Rng::range), transpose)?;
        if aspect == PasteAspect::Widths {
            return self.paste_widths(sheet, &clip, target);
        }
        let recalc = if aspect == PasteAspect::Link {
            Recalc::Range(sheet, target)
        } else {
            Recalc::No
        };
        self.edit(sheet, recalc, |wb, _| {
            match aspect {
                PasteAspect::Comments => super::notes_cmd::paste_notes(
                    wb,
                    sheet,
                    target,
                    &clip,
                    (h, w),
                    transpose,
                    false,
                ),
                PasteAspect::Validation => {
                    paste_validation(wb, sheet, &clip, target, (h, w), transpose);
                }
                PasteAspect::NumberFormats => {
                    paste_number_formats(wb, sheet, &clip, target, (h, w), transpose);
                }
                PasteAspect::Link => link_cells(wb, sheet, &clip, target, (h, w), transpose),
                PasteAspect::Widths => {}
            }
            Ok(json!({ "range": Rng::of(target) }))
        })
    }

    /// Every column of the target takes the width of the copied one, the standard width too.
    fn paste_widths(&mut self, sheet: usize, clip: &Clip, target: CellRange) -> Result<Value> {
        let n = clip.range.cols();
        let g = self.geometry(clip.sheet)?;
        let widths: Vec<f64> = (0..n)
            .map(|c| g.col_width(clip.range.first.col + c))
            .collect();
        let metrics = self.geometry(sheet)?.metrics;
        self.edit(sheet, Recalc::No, |wb, _| {
            for c in target.first.col..=target.last.col {
                let pt = widths[((c - target.first.col) % n) as usize];
                bo_sheet::rowcol::set_col_width(&mut wb.sheets[sheet], &metrics, c, c, pt);
            }
            Ok(json!({ "range": Rng::of(target) }))
        })
    }
}

/// Calls `f(source offset, target cell)` for every cell of the target.
fn each_cell(
    target: CellRange,
    (h, w): (u32, u32),
    transpose: bool,
    mut f: impl FnMut((u32, u32), (u32, u32)),
) {
    for top in blocks(target, h, w) {
        for r in 0..h {
            for c in 0..w {
                let from = if transpose { (c, r) } else { (r, c) };
                f(from, (top.row + r, top.col + c));
            }
        }
    }
}

fn paste_number_formats(
    wb: &mut Workbook,
    sheet: usize,
    clip: &Clip,
    target: CellRange,
    size: (u32, u32),
    transpose: bool,
) {
    let from: std::collections::HashMap<(u32, u32), u32> = clip
        .cells
        .iter()
        .map(|(r, c, cell)| ((*r, *c), cell.style))
        .collect();
    let Workbook { sheets, styles, .. } = wb;
    let ws = &mut sheets[sheet];
    let mut memo = std::collections::HashMap::new();
    each_cell(target, size, transpose, |src, (r, c)| {
        let id = styles
            .xf(from.get(&src).copied().unwrap_or(0))
            .map_or(0, |x| x.num_fmt_id);
        let old = bo_sheet::style_area::style_at(ws, r, c);
        let new = *memo.entry((old, id)).or_insert_with(|| {
            let mut x = styles.xf(old).cloned().unwrap_or_default();
            if x.num_fmt_id == id {
                return old;
            }
            x.num_fmt_id = id;
            x.apply_number_format = Some(true);
            styles.add_xf(x)
        });
        if new != old {
            ws.cells.entry((r, c)).or_default().style = new;
        }
    });
}

fn link_cells(
    wb: &mut Workbook,
    sheet: usize,
    clip: &Clip,
    target: CellRange,
    size: (u32, u32),
    transpose: bool,
) {
    let prefix = if clip.sheet == sheet {
        String::new()
    } else {
        wb.sheets
            .get(clip.sheet)
            .map(|s| format!("{}!", bo_sheet::cells::quote_sheet(&s.name)))
            .unwrap_or_default()
    };
    // One cell is linked with a fixed address, a block with one that can be copied on.
    let single = clip.range.first == clip.range.last;
    let ws = &mut wb.sheets[sheet];
    each_cell(target, size, transpose, |(dr, dc), at| {
        let (row, col) = (clip.range.first.row + dr, clip.range.first.col + dc);
        let letters = bo_model::sheet::col_to_letters(col);
        let text = if single {
            format!("{prefix}${letters}${}", row + 1)
        } else {
            format!("{prefix}{letters}{}", row + 1)
        };
        let cell: &mut Cell = ws.cells.entry(at).or_default();
        cell.value = CellValue::Empty;
        cell.formula = Some(Formula::normal(&text));
    });
}
