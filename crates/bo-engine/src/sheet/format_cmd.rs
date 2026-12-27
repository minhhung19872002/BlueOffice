//! Format Cells dialog (ECMA-376 Part 1, §18.8 Styles): what the selected cells share, samples
//! of number formats, and one edit for the whole dialog.

use super::cmd::{Recalc, Rng};
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{CellRange, CellValue};
use bo_sheet::cell_format::{range_format, set_edges, EdgeSpec};
use bo_sheet::numfmt::{format_value, FormatOptions};
use bo_sheet::style::{apply_patch, StylePatch};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A number format to show.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NumberSample {
    /// Format code (§18.8.31).
    pub code: String,
    /// Number to show; absent: the value of the cell.
    #[serde(default)]
    pub value: Option<f64>,
}

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::Sheet(msg.into())
}

fn cell_ranges(ranges: &[Rng]) -> Vec<CellRange> {
    ranges.iter().copied().map(Rng::range).collect()
}

/// A code the format language can read (§18.8.31): quotes and brackets closed, at most four
/// sections, and no letters that stand for nothing (they need quotes).
pub(crate) fn readable_code(code: &str) -> bool {
    let mut sections = 1;
    let mut chars = code.chars().peekable();
    let mut word = String::new();
    let known = |w: &str| {
        let w = w.to_ascii_lowercase();
        w.is_empty()
            || w == "general"
            || w == "am"
            || w == "pm"
            || w.chars().all(|c| "dmyhsegabnpr".contains(c))
    };
    while let Some(c) = chars.next() {
        if c.is_ascii_alphabetic() {
            word.push(c);
            continue;
        }
        if !known(&word) {
            return false;
        }
        word.clear();
        match c {
            '"' => {
                if !chars.by_ref().any(|x| x == '"') {
                    return false;
                }
            }
            '[' => {
                if !chars.by_ref().any(|x| x == ']') {
                    return false;
                }
            }
            '\\' | '_' | '*' => {
                if chars.next().is_none() {
                    return false;
                }
            }
            ';' => sections += 1,
            _ => {}
        }
    }
    known(&word) && sections <= 4
}

impl SheetEngine {
    /// The formatting the cells of `ranges` share; `null` for what differs.
    pub(super) fn range_format(&self, sheet: usize, ranges: &[Rng]) -> Result<Value> {
        self.sheet(sheet)?;
        let locale = *self.number_locale();
        let state = range_format(self.wb()?, sheet, &cell_ranges(ranges), &locale);
        serde_json::to_value(state).map_err(|e| bad(e.to_string()))
    }

    /// Values shown in number formats: `[{ text, color, valid }]`.
    pub(super) fn number_samples(
        &self,
        sheet: usize,
        row: u32,
        col: u32,
        items: &[NumberSample],
    ) -> Result<Value> {
        let own = self
            .sheet(sheet)?
            .cell(row, col)
            .map_or(CellValue::Empty, |c| c.value.clone());
        let opts = FormatOptions {
            locale: *self.number_locale(),
            date1904: self.wb()?.date1904,
        };
        Ok(items
            .iter()
            .map(|i| {
                let valid = readable_code(&i.code);
                let value = i.value.map_or_else(|| own.clone(), CellValue::Number);
                let code = if valid { i.code.as_str() } else { "General" };
                let f = format_value(&value, code, &opts);
                let color = f.color.map(|c| {
                    let (r, g, b) = c.rgb();
                    format!("{r:02X}{g:02X}{b:02X}")
                });
                let text = if f.invalid { "########".into() } else { f.text };
                json!({ "text": text, "color": color, "valid": valid })
            })
            .collect())
    }

    /// Takes own number formats out of the workbook; cells that had one show their value in
    /// the General format, as in the reference.
    pub(super) fn drop_number_formats(&mut self, sheet: usize, codes: &[String]) -> Result<Value> {
        self.edit(sheet, Recalc::No, |wb, _| {
            Ok(json!({ "deleted": bo_sheet::cell_format::drop_number_formats(wb, codes) }))
        })
    }

    /// Everything Format Cells changes, as one step.
    pub(super) fn set_range_format(
        &mut self,
        sheet: usize,
        ranges: &[Rng],
        patch: &StylePatch,
        edges: &[EdgeSpec],
    ) -> Result<Value> {
        if patch.num_fmt.as_deref().is_some_and(|c| !readable_code(c)) {
            return Ok(json!({ "ok": false, "problem": "numFmt" }));
        }
        let ranges = cell_ranges(ranges);
        self.edit(sheet, Recalc::No, |wb, _| {
            let styled = *patch != StylePatch::default();
            for r in &ranges {
                if styled && !apply_patch(wb, sheet, *r, patch) || !set_edges(wb, sheet, *r, edges)
                {
                    return Err(bad("range too large"));
                }
            }
            Ok(json!({ "ok": true }))
        })
    }
}

#[cfg(test)]
#[path = "format_cmd_tests.rs"]
mod tests;
