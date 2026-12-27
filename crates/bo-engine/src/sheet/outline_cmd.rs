//! Settings of a sheet's outline (ECMA-376 Part 1, §18.3.1.61 `outlinePr`): the side the
//! summaries are on, the automatic styles, and styling the summaries that are there.
//!
//! * `outlineOptions { sheet }` → `{ below, right, styles }`;
//! * `setOutlineOptions { sheet, below?, right?, styles?, apply?, range? }` — one undo step.

use super::cmd::{summary_after, Recalc, Rng};
use super::SheetEngine;
use crate::Result;
use bo_model::sheet::Workbook;
use bo_sheet::outline_styles;
use serde::Deserialize;
use serde_json::{json, Value};

/// Fields left out stay as they are.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutlineOptions {
    /// Summary rows are below their detail.
    below: Option<bool>,
    /// Summary columns are to the right of their detail.
    right: Option<bool>,
    /// New groups style their summaries.
    styles: Option<bool>,
    /// Style the summaries of the outline now, those in `range` only when it is given.
    apply: bool,
    range: Option<Rng>,
}

/// After a new group: its summaries are styled when the sheet asks for it.
pub(super) fn style_new(wb: &mut Workbook, sheet: usize) {
    if wb.sheets.get(sheet).is_some_and(outline_styles::automatic) {
        outline_styles::apply(wb, sheet, None);
    }
}

impl SheetEngine {
    pub(super) fn outline_options(&self, sheet: usize) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        Ok(json!({
            "below": summary_after(ws, true),
            "right": summary_after(ws, false),
            "styles": outline_styles::automatic(ws),
        }))
    }

    pub(super) fn set_outline_options(
        &mut self,
        sheet: usize,
        options: &OutlineOptions,
    ) -> Result<Value> {
        self.edit(sheet, Recalc::No, |wb, _| {
            let ws = &mut wb.sheets[sheet];
            // `true` is what a file without the attribute says.
            for (new, kept) in [
                (options.below, &mut ws.props.summary_below),
                (options.right, &mut ws.props.summary_right),
            ] {
                if let Some(new) = new {
                    if kept.unwrap_or(true) != new {
                        *kept = (!new).then_some(false);
                        ws.props.present = true;
                    }
                }
            }
            if let Some(on) = options.styles {
                outline_styles::set_automatic(ws, on);
            }
            let styled =
                options.apply && outline_styles::apply(wb, sheet, options.range.map(Rng::range));
            Ok(json!({ "styled": styled }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(e: &mut SheetEngine, c: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&c.to_string()).unwrap()).unwrap()
    }

    fn style(e: &SheetEngine, row: u32, col: u32) -> String {
        let wb = e.workbook().unwrap();
        let at = bo_sheet::style_area::style_at(&wb.sheets[0], row, col);
        let id = wb.styles.xf(at).and_then(|x| x.xf_id).unwrap_or(0);
        (wb.styles.cell_styles.iter())
            .find(|s| s.xf_id == id)
            .map_or_else(String::new, |s| s.name.clone())
    }

    fn filled() -> SheetEngine {
        let mut e = SheetEngine::new();
        e.new_workbook("a.xlsx").unwrap();
        for (r, c) in (0..14).flat_map(|r| (0..8).map(move |c| (r, c))) {
            e.set_input(0, r, c, "1").unwrap();
        }
        e
    }

    fn group(e: &mut SheetEngine, rows: bool, first: u32, last: u32) {
        run(
            e,
            &json!({ "cmd": "outlineGroup", "sheet": 0, "rows": rows, "first": first, "last": last }),
        );
    }

    /// Which style a cell gets, as measured in the desktop spreadsheet: rows 5–12, 5–8 and
    /// 6–7 and columns B–E and B–C grouped.
    #[test]
    fn summaries_get_the_style_of_their_level() {
        let mut e = filled();
        for (rows, a, b) in [
            (true, 4, 7),
            (true, 4, 11),
            (true, 5, 6),
            (false, 1, 2),
            (false, 1, 4),
        ] {
            group(&mut e, rows, a, b);
        }
        assert_eq!(style(&e, 12, 0), "Normal");
        run(
            &mut e,
            &json!({ "cmd": "setOutlineOptions", "sheet": 0, "apply": true }),
        );
        for (row, col, name) in [
            (4, 0, "Normal"),
            (7, 0, "RowLevel_3"),
            (8, 0, "RowLevel_2"),
            (12, 7, "RowLevel_1"),
            (12, 8, "Normal"),
            (0, 3, "ColLevel_2"),
            (8, 3, "RowLevel_2"),
            (12, 3, "RowLevel_1"),
            (8, 5, "ColLevel_1"),
            (12, 5, "RowLevel_1"),
            (13, 5, "ColLevel_1"),
            (19, 5, "Normal"),
        ] {
            assert_eq!(style(&e, row, col), name, "{row},{col}");
        }
        // One step back; again, saved and read.
        e.undo().unwrap();
        assert_eq!(style(&e, 12, 0), "Normal");
        e.redo().unwrap();
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::new();
        back.open(&bytes, "b.xlsx").unwrap();
        assert_eq!(style(&back, 8, 0), "RowLevel_2");
        let styles = &back.workbook().unwrap().styles;
        let made = (styles.cell_styles.iter())
            .find(|s| s.name == "RowLevel_2")
            .unwrap();
        assert_eq!((made.builtin_id, made.i_level), (Some(1), Some(1)));
    }

    #[test]
    fn options_are_kept_in_the_file_and_automatic_styles_follow_new_groups() {
        let mut e = filled();
        let ask = json!({ "cmd": "outlineOptions", "sheet": 0 });
        assert_eq!(
            run(&mut e, &ask),
            json!({ "below": true, "right": true, "styles": false })
        );
        run(
            &mut e,
            &json!({ "cmd": "setOutlineOptions", "sheet": 0, "below": false, "styles": true }),
        );
        group(&mut e, true, 4, 7);
        assert_eq!(style(&e, 3, 0), "RowLevel_1");
        assert_eq!(style(&e, 8, 0), "Normal");
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::new();
        back.open(&bytes, "b.xlsx").unwrap();
        assert_eq!(
            run(&mut back, &ask),
            json!({ "below": false, "right": true, "styles": true })
        );
    }
}
