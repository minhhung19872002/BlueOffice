//! Several selected ranges (Ctrl + press): the last one is the selection proper, with the
//! active cell; the others are kept here.

use super::{Bounds, SheetView, SEL_GREEN, SEL_TINT};
use crate::Painter;
use bo_model::sheet::{CellRange, CellRef};
use serde_json::{json, Value};

/// Most ranges of a selection: every command runs on each of them.
const MOST: usize = 256;
/// The engine says the same when it cannot copy the ranges as one block.
const REFUSED: &str = "not possible with several areas";

/// Commands that treat each selected range by itself.
const EACH: &[&str] = &[
    "format",
    "borders",
    "merge",
    "unmerge",
    "clearFormats",
    "clearCf",
    "cellStyle",
    "fillDir",
];
/// Commands with one rule for all ranges, and the name of the field for the others.
const TOGETHER: &[(&str, &str)] = &[("addCf", "more"), ("setValidation", "also")];
/// Commands that would change only one of the ranges.
const ONE: &[&str] = &[
    "shiftCells",
    "sort",
    "textToColumns",
    "removeDuplicates",
    "createTable",
    "subtotal",
    "fillSeries",
    "dataTable",
];

fn json_of((r0, c0, r1, c1): Bounds) -> Value {
    json!({ "r0": r0, "c0": c0, "r1": r1, "c1": c1 })
}

pub(super) fn cells_of((r0, c0, r1, c1): Bounds) -> CellRange {
    CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1))
}

impl SheetView {
    /// The text for a command that does not work with several ranges.
    pub fn set_refused(&mut self, text: String) {
        self.refused = text;
    }

    pub(super) fn in_words(&self, error: String) -> String {
        if error.ends_with(REFUSED) && !self.refused.is_empty() {
            return self.refused.clone();
        }
        error
    }

    /// A press begins a new range: with Ctrl the ones before stay selected.
    pub(super) fn next_range(&mut self, shift: bool) {
        if shift {
            return;
        }
        if !self.mouse_ctrl {
            self.areas.clear();
            return;
        }
        let last = self.range_bounds();
        if !self.areas.contains(&last) && self.areas.len() + 1 < MOST {
            self.areas.push(last);
        }
    }

    /// The selected ranges, the one with the active cell first, each once.
    pub fn all_ranges(&self) -> Vec<Bounds> {
        let own = self.range_bounds();
        let others = self.areas.iter().copied().filter(|a| *a != own);
        std::iter::once(own).chain(others).collect()
    }

    /// Whether the cell is in one of the ranges other than the active one.
    pub(super) fn in_areas(&self, r: u32, c: u32) -> bool {
        (self.areas.iter())
            .any(|&(r0, c0, r1, c1)| (r0..=r1).contains(&r) && (c0..=c1).contains(&c))
    }

    /// Past the last cell of a range, Enter and Tab go on in the next one: its first cell.
    pub(super) fn go_to_next_range(&mut self) -> bool {
        if self.areas.is_empty() {
            return false;
        }
        let own = self.range_bounds();
        let (r0, c0, r1, c1) = self.areas.remove(0);
        self.areas.push(own);
        self.anchor = (r0, c0);
        self.extent = (r1, c1);
        self.active = (r0, c0);
        true
    }

    /// `cmd` for every selected range, as one undo step; an error when it is one that works
    /// on a single range.
    pub(super) fn on_ranges(&self, mut cmd: Value) -> Result<Value, String> {
        let all = self.all_ranges();
        if all.len() < 2 {
            return Ok(cmd);
        }
        if cmd["cmd"] == "batch" {
            let inner = cmd["cmds"].as_array_mut().map(std::mem::take);
            let mut cmds = Vec::new();
            for c in inner.unwrap_or_default() {
                cmds.extend(self.for_each(c, &all)?);
            }
            cmd["cmds"] = Value::Array(cmds);
            return Ok(cmd);
        }
        let mut cmds = self.for_each(cmd, &all)?;
        Ok(if cmds.len() == 1 {
            cmds.remove(0)
        } else {
            json!({ "cmd": "batch", "sheet": self.sheet, "cmds": cmds })
        })
    }

    fn for_each(&self, mut cmd: Value, all: &[Bounds]) -> Result<Vec<Value>, String> {
        let name = cmd["cmd"].as_str().unwrap_or_default().to_owned();
        if ONE.contains(&name.as_str()) {
            return Err(REFUSED.to_owned());
        }
        // Another sheet, or cells that are not the selection.
        let elsewhere = cmd.get("sheet").is_some_and(|s| *s != json!(self.sheet));
        if elsewhere || cmd["range"] != self.rng() {
            return Ok(vec![cmd]);
        }
        if let Some((_, more)) = TOGETHER.iter().find(|t| t.0 == name) {
            let own = cmd[*more].as_array_mut().map(std::mem::take);
            let mut list = own.unwrap_or_default();
            list.extend(all[1..].iter().copied().map(json_of));
            cmd[*more] = Value::Array(list);
            return Ok(vec![cmd]);
        }
        if !EACH.contains(&name.as_str()) {
            return Ok(vec![cmd]);
        }
        let with = |b: &Bounds| {
            let mut c = cmd.clone();
            c["range"] = json_of(*b);
            c
        };
        Ok(all.iter().map(with).collect())
    }

    /// Tint and thin frame of the ranges other than the active one.
    pub(super) fn paint_areas(&self, p: &mut dyn Painter) {
        for &[l, t, r, b] in &self.area_rects {
            p.fill_rect(l + 1.0, t + 1.0, r - l - 1.0, b - t - 1.0, SEL_TINT);
            p.fill_rect(l, t, r - l + 1.0, 1.0, SEL_GREEN);
            p.fill_rect(l, b, r - l + 1.0, 1.0, SEL_GREEN);
            p.fill_rect(l, t, 1.0, b - t + 1.0, SEL_GREEN);
            p.fill_rect(r, t, 1.0, b - t + 1.0, SEL_GREEN);
        }
    }
}
