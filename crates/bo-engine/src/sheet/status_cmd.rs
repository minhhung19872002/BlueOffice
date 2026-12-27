//! The figures of the status bar as texts.

use bo_model::sheet::CellValue;
use serde_json::{json, Value};

use super::SheetEngine;

/// Characters a figure of the General format has at most, measured black-box: 412522.6303,
/// 3.333333333, 5E+11.
const GENERAL: usize = 11;

impl SheetEngine {
    /// Adds the sum, average, minimum and maximum of `stats` as `texts` in the number format of
    /// the active cell, a date or an amount as well as a plain number (measured black-box).
    pub(super) fn stats_texts(&self, sheet: usize, active: (u32, u32), stats: &mut Value) {
        let Some(wb) = self.workbook() else { return };
        let mut cell = (wb.sheets.get(sheet))
            .and_then(|ws| ws.cells.get(&active))
            .cloned()
            .unwrap_or_default();
        let format = wb.styles.xf(cell.style).map_or(0, |x| x.num_fmt_id);
        // §18.8.30: General and text.
        let general = matches!(format, 0 | 49);
        let mut texts = serde_json::Map::new();
        for name in ["sum", "average", "min", "max"] {
            let Some(n) = stats.get(name).and_then(Value::as_f64) else {
                continue;
            };
            let text = if general {
                bo_sheet::render::general_text(n, self.locale.decimal, GENERAL)
            } else {
                cell.value = CellValue::Number(n);
                bo_sheet::render::format_cell(wb, &cell, &self.locale).text
            };
            texts.insert(name.into(), json!(text.trim()));
        }
        stats["texts"] = Value::Object(texts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_are_in_the_format_of_the_active_cell() {
        let mut e = SheetEngine::new();
        e.new_workbook("a.xlsx").unwrap();
        e.set_locale("en-US");
        let mut run = |c: Value| -> Value {
            serde_json::from_str(&e.exec_json(&c.to_string()).unwrap()).unwrap()
        };
        let columns: [(&str, &[&str]); 4] = [
            ("General", &["1000", "2000", "1234567.891"]),
            ("$#,##0.00", &["1000", "2000", "2500.5"]),
            ("yyyy-mm-dd", &["46023", "46024", "46025"]),
            ("General", &["1000000000000", "3"]),
        ];
        for (c, (code, values)) in columns.iter().enumerate() {
            for (r, v) in values.iter().enumerate() {
                run(json!({"cmd": "setInputs", "sheet": 0, "cells": [[r, c, v]]}));
            }
            run(json!({"cmd": "format", "sheet": 0,
                "range": {"r0": 0, "c0": c, "r1": 0, "c1": c}, "patch": {"numFmt": code}}));
        }
        let mut figures = |c: usize, r1: u32| {
            run(json!({"cmd": "rangeStats", "sheet": 0, "active": [0, c],
                "ranges": [{"r0": 0, "c0": c, "r1": r1, "c1": c}]}))["texts"]
                .clone()
        };
        let t = figures(0, 2);
        assert_eq!(
            (&t["average"], &t["sum"]),
            (&json!("412522.6303"), &json!("1237567.891"))
        );
        let t = figures(1, 2);
        assert_eq!(
            (&t["average"], &t["sum"]),
            (&json!("$1,833.50"), &json!("$5,500.50"))
        );
        let t = figures(2, 2);
        assert_eq!(
            (&t["average"], &t["max"]),
            (&json!("2026-01-02"), &json!("2026-01-03"))
        );
        let t = figures(3, 1);
        assert_eq!(
            (&t["average"], &t["sum"]),
            (&json!("5E+11"), &json!("1E+12"))
        );
    }
}
