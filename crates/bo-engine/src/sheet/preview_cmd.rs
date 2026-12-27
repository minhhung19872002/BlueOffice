//! Live preview of the galleries: the grid is drawn as after a change of the look of cells,
//! the workbook, its history and what is saved stay as they are.

use super::cmd::SheetCommand;
use super::wb_slot::WbSlot;
use super::SheetEngine;
use crate::Result;
use bo_sheet::geometry::SheetGeometry;
use serde_json::{json, Value};

/// The workbook is copied for a preview: none in a larger one, the pointer would stick.
const MAX_CELLS: usize = 300_000;

/// The workbook as the grid shows it now.
pub(super) struct Preview {
    wb: Option<WbSlot>,
    geometry: Vec<Option<SheetGeometry>>,
}

/// Whether a command changes the look of cells and nothing that is calculated.
fn only_looks(c: &SheetCommand) -> bool {
    use SheetCommand as C;
    match c {
        C::Format { .. }
        | C::Borders { .. }
        | C::CellStyle { .. }
        | C::AddCf { pivot: false, .. }
        | C::TableUpdate { .. } => true,
        C::Batch { cmds } => cmds.iter().all(only_looks),
        _ => false,
    }
}

impl SheetEngine {
    /// Shows the cells as after `edit` until the next edit, or as they are (`None`).
    /// `{ shown }`.
    pub(super) fn preview_edit(&mut self, edit: Option<SheetCommand>) -> Result<Value> {
        self.preview = None;
        let Some(edit) = edit.filter(only_looks) else {
            return Ok(json!({ "shown": false }));
        };
        let wb = self.wb()?;
        if wb.sheets.iter().map(|s| s.cells.len()).sum::<usize>() > MAX_CELLS {
            return Ok(json!({ "shown": false }));
        }
        let copy = WbSlot::new(wb.clone());
        let real = self.wb.replace(copy);
        let (undo, redo) = (
            std::mem::take(&mut self.undo),
            std::mem::take(&mut self.redo),
        );
        let collab = self.collab.take();
        let kept = self.geometry.clone();
        let done = self.exec(edit);
        self.preview = Some(Preview {
            wb: std::mem::replace(&mut self.wb, real),
            geometry: std::mem::replace(&mut self.geometry, kept),
        });
        self.undo = undo;
        self.redo = redo;
        self.collab = collab;
        if done.is_err() {
            // A protected sheet, a table that is gone: the cells as they are.
            self.preview = None;
        }
        Ok(json!({ "shown": self.preview.is_some() }))
    }

    /// Puts the previewed workbook in the place of the open one, and back.
    pub(super) fn swap_preview(&mut self) {
        if let Some(p) = &mut self.preview {
            std::mem::swap(&mut self.wb, &mut p.wb);
            std::mem::swap(&mut self.geometry, &mut p.geometry);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ViewRequest;
    use super::*;
    use bo_render::Command;

    fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
        serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
    }

    /// Cells painted in the colour `FF0000`.
    fn red(e: &mut SheetEngine) -> usize {
        let page = e
            .render(&ViewRequest {
                sheet: 0,
                scroll_x: 0.0,
                scroll_y: 0.0,
                width: 400.0,
                height: 200.0,
            })
            .unwrap();
        let hit = |c: &&Command| {
            matches!(c, Command::FillRect { color, .. }
                if (color.0, color.1, color.2) == (255, 0, 0))
        };
        page.commands.iter().filter(hit).count()
    }

    #[test]
    fn a_preview_is_only_on_the_screen() {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("a.xlsx").unwrap();
        e.set_input(0, 0, 0, "1").unwrap();
        let steps = e.history_len();
        let fill = json!({ "cmd": "format", "sheet": 0,
            "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 }, "patch": { "fillColor": "FF0000" } });
        let show = json!({ "cmd": "preview", "edit": fill });
        assert_eq!(run(&mut e, &show)["shown"], true);
        assert!(red(&mut e) > 0);
        // Not in the workbook, its history or the file.
        assert_eq!(e.history_len(), steps);
        let bytes = e.save("xlsx", 0).unwrap();
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "a.xlsx").unwrap();
        assert_eq!(red(&mut back), 0);
        assert_eq!(run(&mut e, &json!({ "cmd": "preview" }))["shown"], false);
        assert_eq!(red(&mut e), 0);
        // An edit ends it, and so does undo.
        run(&mut e, &show);
        e.set_input(0, 1, 0, "2").unwrap();
        assert_eq!(red(&mut e), 0);
        run(&mut e, &show);
        e.undo().unwrap();
        assert_eq!(red(&mut e), 0);
        // What changes values is not previewed.
        let clear = json!({ "cmd": "preview", "edit":
            { "cmd": "clearContents", "sheet": 0, "range": { "r0": 0, "c0": 0, "r1": 0, "c1": 0 } } });
        assert!(e
            .exec_json(&clear.to_string())
            .map_or(true, |r| r.contains("false")));
        assert_eq!(e.cell(0, 0, 0).unwrap().input, "1");
    }
}
