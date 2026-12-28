//! Several selected ranges (Ctrl + press): the last one is the selection proper, with the
//! active cell; the others are kept here.

use super::{Bounds, SheetView, SEL_GREEN, SEL_TINT};
use crate::Painter;
use bo_model::sheet::{CellRange, CellRef, MAX_COLS, MAX_ROWS};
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
/// Commands on columns or rows (`rows`, `first`, `last`): those of every selected range.
const LINES: &[&str] = &["autofit", "resize", "hide"];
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

/// What is left of `a` without `b`: below, right, left and above, the order the reference
/// keeps them in (measured: the last range of a selection has the active cell).
fn without(a: Bounds, b: Bounds) -> Vec<Bounds> {
    let (top, bottom) = (a.0.max(b.0), a.2.min(b.2));
    let (left, right) = (a.1.max(b.1), a.3.min(b.3));
    if top > bottom || left > right {
        return vec![a];
    }
    let mut out = Vec::new();
    if bottom < a.2 {
        out.push((bottom + 1, a.1, a.2, a.3));
    }
    if right < a.3 {
        out.push((top, right + 1, bottom, a.3));
    }
    if a.1 < left {
        out.push((top, a.1, bottom, left - 1));
    }
    if a.0 < top {
        out.push((a.0, a.1, top - 1, a.3));
    }
    out
}

/// The rows (else columns) of `ranges`, each once: first and last of every run.
fn lines_of(rows: bool, ranges: &[Bounds]) -> Vec<(u32, u32)> {
    let mut all: Vec<(u32, u32)> = (ranges.iter())
        .map(|&(r0, c0, r1, c1)| if rows { (r0, r1) } else { (c0, c1) })
        .collect();
    all.sort_unstable();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (first, last) in all {
        match out.last_mut() {
            Some(run) if first <= run.1.saturating_add(1) => run.1 = run.1.max(last),
            _ => out.push((first, last)),
        }
    }
    out
}

fn on_lines(cmd: &Value, runs: &[(u32, u32)]) -> Vec<Value> {
    let with = |&(first, last): &(u32, u32)| {
        let mut c = cmd.clone();
        c["first"] = json!(first);
        c["last"] = json!(last);
        c
    };
    runs.iter().map(with).collect()
}

/// AutoFit Column Width: whole columns fit all their cells, selected cells only themselves
/// (measured on the reference).
fn fit_columns(cmd: &Value, all: &[Bounds]) -> Vec<Value> {
    let with = |&(r0, c0, r1, c1): &Bounds| {
        let mut c = on_lines(cmd, &[(c0, c1)]).remove(0);
        if r0 != 0 || r1 != MAX_ROWS - 1 {
            c["within"] = json!([r0, r1]);
        }
        c
    };
    all.iter().map(with).collect()
}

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

    /// A press on `cells` begins a new range: with Ctrl the ones before stay selected, and
    /// what is dragged over from a selected cell leaves the selection.
    pub(super) fn next_range(&mut self, shift: bool, cells: Bounds) {
        self.taking = false;
        if shift {
            return;
        }
        if !self.mouse_ctrl {
            self.areas.clear();
            return;
        }
        let last = self.range_bounds();
        let inside = |a: &Bounds| without(cells, *a).is_empty();
        self.taking = self.all_ranges().iter().any(inside);
        if !self.areas.contains(&last) && self.areas.len() + 1 < MOST {
            self.areas.push(last);
        }
    }

    /// The mouse is up after a press on a selected cell with Ctrl: the marked cells are taken
    /// out of the selection. The last cells stay: something is always selected.
    pub(super) fn take_out(&mut self) {
        if !std::mem::take(&mut self.taking) || self.edit.is_some() {
            return;
        }
        let gone = self.range_bounds();
        let mut left: Vec<Bounds> = Vec::new();
        for piece in self.areas.iter().flat_map(|a| without(*a, gone)) {
            if !left.contains(&piece) {
                left.push(piece);
            }
        }
        if left.len() > MOST {
            return;
        }
        self.areas.clear();
        if let Some((r0, c0, r1, c1)) = left.pop() {
            self.areas = left;
            self.anchor = (r0, c0);
            self.extent = (r1, c1);
            self.active = (r0, c0);
        }
        self.refresh();
    }

    /// `cmd` for the column (row) whose edge was dragged or pressed twice: for all wholly
    /// selected ones when it is one of them.
    pub(super) fn run_at_edge(&mut self, rows: bool, index: u32, mut cmd: Value) -> bool {
        let whole: Vec<Bounds> = (self.all_ranges().into_iter())
            .filter(|&(r0, c0, r1, c1)| {
                if rows {
                    c0 == 0 && c1 == MAX_COLS - 1
                } else {
                    r0 == 0 && r1 == MAX_ROWS - 1
                }
            })
            .collect();
        let mut runs = lines_of(rows, &whole);
        if !runs.iter().any(|r| (r.0..=r.1).contains(&index)) {
            runs = vec![(index, index)];
        }
        cmd["rows"] = json!(rows);
        cmd["sheet"] = json!(self.sheet);
        let mut cmds = on_lines(&cmd, &runs);
        self.run_as_is(if cmds.len() == 1 {
            cmds.remove(0)
        } else {
            json!({ "cmd": "batch", "cmds": cmds })
        })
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
        if all.len() < 2 && cmd["cmd"] != "autofit" {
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
        if !elsewhere && LINES.contains(&name.as_str()) {
            let rows = cmd["rows"] == true;
            let own = lines_of(rows, &all[..1])[0];
            if name == "autofit" && !rows && cmd["first"] == own.0 && cmd["last"] == own.1 {
                return Ok(fit_columns(&cmd, all));
            }
            if cmd["first"] == own.0 && cmd["last"] == own.1 {
                return Ok(on_lines(&cmd, &lines_of(rows, all)));
            }
        }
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
