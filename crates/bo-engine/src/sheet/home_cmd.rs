//! Commands of the Home tab that look for cells or work on several ranges: Go To Special,
//! the Find list, clearing comments and links, filling upwards and across sheets, and the
//! pictures of the icon sets.

use super::cmd::{At, Recalc, Rng};
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, Fill, FormulaKind, SheetColor, Workbook, Worksheet,
};
use bo_render::{Command, Paint, PathSeg, Rgba};
use bo_sheet::style::StylePatch;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;

/// What Go To Special looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SpecialKind {
    /// Cells with a note or a comment.
    Comments,
    /// Typed values.
    Constants,
    /// Formulas.
    Formulas,
    /// Empty cells of the used area.
    Blanks,
    /// The array formula of the active cell.
    CurrentArray,
    /// Cells of each row that differ from the one in the column of the active cell.
    RowDifferences,
    /// Cells of each column that differ from the one in the row of the active cell.
    ColumnDifferences,
    /// Cells of the sheet the formulas of the selection read.
    Precedents,
    /// Formulas of the sheet that read the selection.
    Dependents,
    /// The last used cell.
    LastCell,
    /// Cells in shown rows and columns.
    Visible,
    /// Cells with conditional formatting.
    ConditionalFormats,
    /// Cells with a validation rule.
    Validation,
}

/// Kinds of values Constants and Formulas select.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ValueKinds {
    /// Numbers and dates.
    pub numbers: bool,
    /// Text.
    pub text: bool,
    /// `TRUE` and `FALSE`.
    pub logicals: bool,
    /// Errors.
    pub errors: bool,
}

impl Default for ValueKinds {
    fn default() -> Self {
        ValueKinds {
            numbers: true,
            text: true,
            logicals: true,
            errors: true,
        }
    }
}

impl ValueKinds {
    fn takes(self, v: &CellValue) -> bool {
        match v {
            CellValue::Empty => false,
            CellValue::Number(_) => self.numbers,
            CellValue::Bool(_) => self.logicals,
            CellValue::Error(_) => self.errors,
            _ => self.text,
        }
    }
}

/// Where Find looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LookIn {
    /// The text typed: formulas and constants.
    #[default]
    Formulas,
    /// The text shown.
    Values,
    /// Notes.
    Notes,
    /// Comments.
    Comments,
}

/// What Find looks for.
#[derive(Debug, Clone, PartialEq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FindSpec {
    /// Text, with `*`, `?` and `~`; empty with a format: every cell of the format.
    pub query: String,
    /// Capitals matter.
    pub match_case: bool,
    /// The whole cell, not a part of it.
    pub whole_cell: bool,
    /// What is searched.
    pub look_in: LookIn,
    /// Down the columns instead of along the rows.
    pub by_columns: bool,
    /// One sheet; absent: the workbook.
    pub sheet: Option<usize>,
    /// Only these cells of the sheet (a selection of several); empty: all.
    pub ranges: Vec<Rng>,
    /// Formatting the cells must have.
    pub format: Option<StylePatch>,
}

/// Most ranges a selection is made of.
const MAX_RANGES: usize = 8192;
/// Most cells of a selection whose empty cells are looked at for formulas that read them.
const MAX_LINKED: u64 = 100_000;
/// Most cells listed by Find.
const MAX_FOUND: usize = 10_000;

fn bad(msg: impl Into<String>) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// The rectangles covering `cells`: runs of a row, joined with equal runs below.
pub(crate) fn rectangles(cells: &BTreeSet<(u32, u32)>) -> Vec<CellRange> {
    let mut done: Vec<CellRange> = Vec::new();
    // Rectangles that reach the row before, by their columns.
    let mut open: HashMap<(u32, u32), CellRange> = HashMap::new();
    let mut runs: Vec<(u32, u32, u32)> = Vec::new();
    for &(r, c) in cells {
        match runs.last_mut() {
            Some((row, _, last)) if *row == r && *last + 1 == c => *last = c,
            _ => runs.push((r, c, c)),
        }
    }
    for (r, a, b) in runs {
        let grown = open.get_mut(&(a, b)).filter(|x| x.last.row + 1 == r);
        if let Some(x) = grown {
            x.last.row = r;
        } else {
            let new = CellRange::new(CellRef::new(r, a), CellRef::new(r, b));
            done.extend(open.insert((a, b), new));
        }
    }
    done.extend(open.into_values());
    done.sort_by_key(|r| (r.first.row, r.first.col));
    done
}

fn overlap(a: CellRange, b: CellRange) -> Option<CellRange> {
    let first = CellRef::new(a.first.row.max(b.first.row), a.first.col.max(b.first.col));
    let last = CellRef::new(a.last.row.min(b.last.row), a.last.col.min(b.last.col));
    (first.row <= last.row && first.col <= last.col).then(|| CellRange::new(first, last))
}

/// Runs of the shown rows or columns of `a..=b`.
fn shown(a: u32, b: u32, hidden: impl Fn(u32) -> bool) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for i in (a..=b).filter(|i| !hidden(*i)) {
        match out.last_mut() {
            Some((_, last)) if *last + 1 == i => *last = i,
            _ => out.push((i, i)),
        }
    }
    out
}

/// What two cells are compared by: the formula as it would read in one place, or the value.
fn content(ws: &Worksheet, at: (u32, u32)) -> Option<String> {
    let c = ws.cells.get(&at)?;
    match (&c.formula, &c.value) {
        (Some(f), _) if !f.text.is_empty() => Some(format!(
            "={}",
            bo_sheet::validation::rebase(&f.text, at, (0, 0))
        )),
        (_, CellValue::Empty) => None,
        (_, v) => Some(format!("{v:?}")),
    }
}

fn differences(
    ws: &Worksheet,
    areas: &[CellRange],
    active: CellRef,
    by_row: bool,
) -> BTreeSet<(u32, u32)> {
    let mut out = BTreeSet::new();
    let used = ws.used_range();
    for a in areas {
        let Some(a) = used.and_then(|u| overlap(*a, u)) else {
            continue;
        };
        for r in a.first.row..=a.last.row {
            for c in a.first.col..=a.last.col {
                let base = if by_row {
                    (r, active.col)
                } else {
                    (active.row, c)
                };
                // The formulas are compared as copies: both read from the same place.
                if (r, c) != base && content(ws, (r, c)) != content(ws, base) {
                    out.insert((r, c));
                }
            }
        }
    }
    out
}

impl SheetEngine {
    /// Go To Special: the ranges found in `ranges`, or in the whole sheet for one cell.
    pub(super) fn special_cells(
        &self,
        sheet: usize,
        ranges: &[Rng],
        active: CellRef,
        kind: SpecialKind,
        values: ValueKinds,
        (same, first): (bool, bool),
    ) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        let used = ws
            .used_range()
            .unwrap_or_else(|| CellRange::new(CellRef::new(0, 0), CellRef::new(0, 0)));
        let picked: Vec<CellRange> = ranges.iter().copied().map(Rng::range).collect();
        let one = match picked.as_slice() {
            [] => true,
            [r] => r.first == r.last || ws.merge_at(r.first) == Some(r),
            _ => false,
        };
        let whole = CellRange::new(CellRef::new(0, 0), CellRef::new(u32::MAX - 1, u32::MAX - 1));
        let areas = if one { vec![whole] } else { picked };
        let inside = |c: CellRef| areas.iter().any(|a| a.contains(c));
        let cells = |f: &dyn Fn(&Cell) -> bool| -> BTreeSet<(u32, u32)> {
            ws.cells
                .iter()
                .filter(|(&(r, c), cell)| inside(CellRef::new(r, c)) && f(cell))
                .map(|(&k, _)| k)
                .collect()
        };
        let is_formula = |c: &Cell| c.formula.is_some();
        let clipped = |list: Vec<CellRange>| -> Vec<CellRange> {
            let parts: Vec<CellRange> = list
                .iter()
                .flat_map(|r| areas.iter().filter_map(|a| overlap(*r, *a)))
                .collect();
            bo_sheet::validation::disjoint(&parts)
        };
        let mut on = sheet;
        let found = match kind {
            SpecialKind::Constants => {
                rectangles(&cells(&|c| !is_formula(c) && values.takes(&c.value)))
            }
            SpecialKind::Formulas => {
                rectangles(&cells(&|c| is_formula(c) && values.takes(&c.value)))
            }
            SpecialKind::Comments => {
                let notes = ws.comments.iter().map(|c| c.cell);
                let threads = ws.threaded_comments.iter().map(|c| c.cell);
                let all = notes.chain(threads).filter(|c| inside(*c));
                rectangles(&all.map(|c| (c.row, c.col)).collect())
            }
            SpecialKind::Blanks => blanks(ws, used, &areas)?,
            SpecialKind::CurrentArray => array_of(ws, active).into_iter().collect(),
            SpecialKind::RowDifferences | SpecialKind::ColumnDifferences => {
                let by_row = kind == SpecialKind::RowDifferences;
                rectangles(&differences(ws, &areas, active, by_row))
            }
            SpecialKind::Precedents | SpecialKind::Dependents => {
                let from: Vec<CellRange> = ranges.iter().copied().map(Rng::range).collect();
                let dependents = kind == SpecialKind::Dependents;
                let (s, list) = self.linked(sheet, &from, dependents, same, first)?;
                on = s;
                list
            }
            SpecialKind::LastCell => vec![CellRange::new(used.last, used.last)],
            SpecialKind::Visible => {
                let areas = if one { vec![used] } else { areas.clone() };
                visible(ws, &areas)
            }
            SpecialKind::ConditionalFormats => {
                let at = |cf: &bo_model::sheet::ConditionalFormat| {
                    cf.sqref.iter().any(|r| r.contains(active))
                };
                let all = ws.conditional_formats.iter();
                clipped(
                    all.filter(|cf| !same || at(cf))
                        .flat_map(|cf| cf.sqref.clone())
                        .collect(),
                )
            }
            SpecialKind::Validation => {
                let at = |dv: &bo_model::sheet::DataValidation| {
                    dv.sqref.iter().any(|r| r.contains(active))
                };
                let all = ws.data_validations.iter();
                clipped(
                    all.filter(|dv| !same || at(dv))
                        .flat_map(|dv| dv.sqref.clone())
                        .collect(),
                )
            }
        };
        if found.len() > MAX_RANGES {
            return Ok(json!({ "ranges": [], "tooMany": true }));
        }
        let ranges: Vec<Rng> = found.into_iter().map(Rng::of).collect();
        let mut out = json!({ "ranges": ranges, "tooMany": false });
        if on != sheet {
            out["sheet"] = json!(on);
        }
        Ok(out)
    }

    /// Cells linked by formulas with those of `from`, as `{ sheet, ranges }`: those of `sheet`,
    /// or of another one when it has none. `direct`: one step only; `first`: those of the sheet
    /// the first link leads to.
    fn linked(
        &self,
        sheet: usize,
        from: &[CellRange],
        dependents: bool,
        direct: bool,
        first: bool,
    ) -> Result<(usize, Vec<CellRange>)> {
        let wb = self.wb()?;
        let Some(fw) = self.live.engine() else {
            return Ok((sheet, Vec::new()));
        };
        let formulas_in = |s: usize, r: CellRange| {
            wb.sheets
                .get(s)
                .into_iter()
                .flat_map(move |ws| {
                    let rows = (r.first.row, r.first.col)..=(r.last.row, r.last.col);
                    ws.cells.range(rows)
                })
                .filter(move |(&(row, col), c)| {
                    c.formula.is_some() && r.contains(CellRef::new(row, col))
                })
                .map(move |(&(row, col), _)| (s, row, col))
        };
        let mut next: VecDeque<(usize, u32, u32)> = VecDeque::new();
        for &r in from {
            if !dependents {
                next.extend(formulas_in(sheet, r));
            } else if u64::from(r.rows()) * u64::from(r.cols()) <= MAX_LINKED {
                // An empty cell may have formulas that read it.
                for row in r.first.row..=r.last.row {
                    next.extend((r.first.col..=r.last.col).map(|col| (sheet, row, col)));
                }
            } else {
                let cells = self.sheet(sheet)?.cells.keys();
                next.extend(
                    cells
                        .filter(|&&(row, col)| r.contains(CellRef::new(row, col)))
                        .map(|&(row, col)| (sheet, row, col)),
                );
            }
        }
        let mut seen: BTreeSet<(usize, u32, u32)> = next.iter().copied().collect();
        // The sheets in the order they are met.
        let mut found: Vec<(usize, BTreeSet<[u32; 4]>)> = Vec::new();
        let mut add = |s: usize, r: CellRange| {
            let i = found.iter().position(|f| f.0 == s).unwrap_or_else(|| {
                found.push((s, BTreeSet::new()));
                found.len() - 1
            });
            found[i]
                .1
                .insert([r.first.row, r.first.col, r.last.row, r.last.col])
        };
        while let Some((s, row, col)) = next.pop_front() {
            if dependents {
                for d in fw.direct_dependents(s, row, col) {
                    let at = (d.sheet, d.row, d.col);
                    add(d.sheet, CellRange::single(CellRef::new(d.row, d.col)));
                    if !direct && seen.insert(at) {
                        next.push_back(at);
                    }
                }
                continue;
            }
            for a in fw.direct_precedents(s, row, col) {
                let r = CellRange::new(CellRef::new(a.r1, a.c1), CellRef::new(a.r2, a.c2));
                if add(a.sheet, r) && !direct {
                    next.extend(formulas_in(a.sheet, r).filter(|k| seen.insert(*k)));
                }
            }
        }
        let own = found
            .iter()
            .position(|f| !first && f.0 == sheet)
            .unwrap_or(0);
        Ok(found.get(own).map_or((sheet, Vec::new()), |(s, areas)| {
            let list = if dependents {
                rectangles(&areas.iter().map(|r| (r[0], r[1])).collect())
            } else {
                let ranges: Vec<CellRange> = areas
                    .iter()
                    .map(|r| CellRange::new(CellRef::new(r[0], r[1]), CellRef::new(r[2], r[3])))
                    .collect();
                bo_sheet::validation::disjoint(&ranges)
            };
            (*s, list)
        }))
    }

    /// Every cell a search finds, in reading order: `[{ sheet, row, col }]`.
    pub(super) fn find_all(&self, spec: &FindSpec) -> Result<Vec<At>> {
        let wb = self.wb()?;
        if spec.query.is_empty() && spec.format.is_none() {
            return Ok(Vec::new());
        }
        let pattern = Pattern::new(&spec.query, spec.match_case, spec.whole_cell);
        let mut formats = spec
            .format
            .as_ref()
            .map(|p| FormatMatch::new(wb, p.clone()));
        let within: Vec<CellRange> = spec.ranges.iter().copied().map(Rng::range).collect();
        let mut out = Vec::new();
        for (si, ws) in wb.sheets.iter().enumerate() {
            if spec.sheet.is_some_and(|s| s != si) {
                continue;
            }
            let mut found: BTreeSet<(u32, u32)> = BTreeSet::new();
            let mut take = |at: (u32, u32), text: Option<&str>| {
                let hit = spec.query.is_empty() || text.is_some_and(|t| pattern.matches(t));
                let cell = CellRef::new(at.0, at.1);
                let inside = within.is_empty() || within.iter().any(|r| r.contains(cell));
                if !hit || !inside || bo_sheet::merged::covering(&ws.merges, at.0, at.1).is_some() {
                    return;
                }
                let style = bo_sheet::style_area::style_at(ws, at.0, at.1);
                if formats.as_mut().is_none_or(|f| f.matches(style)) {
                    found.insert(at);
                }
            };
            match spec.look_in {
                LookIn::Notes => {
                    for c in ws
                        .comments
                        .iter()
                        .filter(|c| super::notes_cmd::is_note(ws, c))
                    {
                        let text: String = c.text.iter().map(|r| r.text.as_str()).collect();
                        take((c.cell.row, c.cell.col), Some(&text));
                    }
                }
                LookIn::Comments => {
                    for c in &ws.threaded_comments {
                        take((c.cell.row, c.cell.col), Some(&c.text));
                    }
                }
                LookIn::Formulas => {
                    for (&at, cell) in &ws.cells {
                        take(at, Some(&self.input_of(cell)));
                    }
                }
                LookIn::Values => {
                    for (&at, cell) in &ws.cells {
                        let shown = bo_sheet::render::format_cell(wb, cell, &self.locale).text;
                        take(at, Some(&shown));
                    }
                }
            }
            let mut found: Vec<(u32, u32)> = found.into_iter().collect();
            if spec.by_columns {
                found.sort_by_key(|&(r, c)| (c, r));
            }
            out.extend(found.into_iter().map(|(row, col)| At {
                sheet: si,
                row,
                col,
            }));
            if out.len() >= MAX_FOUND {
                out.truncate(MAX_FOUND);
                break;
            }
        }
        Ok(out)
    }

    /// Replaces what a search finds in the typed text; with a format the cells take it. A
    /// search for a format alone changes only the formatting.
    pub(super) fn replace_cells(
        &mut self,
        spec: &FindSpec,
        with: &str,
        format: Option<&StylePatch>,
        at: Option<At>,
    ) -> Result<Value> {
        let spec = FindSpec {
            look_in: LookIn::Formulas,
            ..spec.clone()
        };
        let mut found = self.find_all(&spec)?;
        if let Some(at) = at {
            found.retain(|f| *f == at);
        }
        let pattern = Pattern::new(&spec.query, spec.match_case, spec.whole_cell);
        let mut texts: std::collections::BTreeMap<usize, Vec<(u32, u32, String)>> =
            std::collections::BTreeMap::new();
        if !spec.query.is_empty() {
            let wb = self.wb()?;
            for f in &found {
                let Some(cell) = wb.sheets.get(f.sheet).and_then(|s| s.cell(f.row, f.col)) else {
                    continue;
                };
                let mut new = pattern.replace(&self.input_of(cell), with);
                if super::is_quoted(&wb.styles, cell) {
                    new.insert(0, '\'');
                }
                texts.entry(f.sheet).or_default().push((f.row, f.col, new));
            }
        }
        let since = self.history_len();
        for (sheet, cells) in texts {
            self.set_inputs(sheet, &cells)?;
        }
        if let Some(patch) = format.filter(|_| !found.is_empty()) {
            self.edit(found[0].sheet, Recalc::No, |wb, _| {
                for f in &found {
                    let cell = CellRef::new(f.row, f.col);
                    bo_sheet::style::apply_patch(wb, f.sheet, CellRange::new(cell, cell), patch);
                }
                Ok(Value::Null)
            })?;
            self.invalidate(None);
        }
        self.merge_history_since(since);
        Ok(json!({ "count": found.len() }))
    }

    /// The Find list: the cells with what they show and hold.
    pub(super) fn find_cells(&self, spec: &FindSpec) -> Result<Value> {
        let found = self.find_all(spec)?;
        let wb = self.wb()?;
        let rows: Vec<Value> = found
            .iter()
            .filter_map(|at| {
                let ws = wb.sheets.get(at.sheet)?;
                let cell = ws.cell(at.row, at.col);
                let shown = cell.map(|c| bo_sheet::render::format_cell(wb, c, &self.locale).text);
                let formula = cell
                    .filter(|c| c.formula.is_some())
                    .map(|c| self.input_of(c));
                Some(json!({
                    "sheet": at.sheet,
                    "row": at.row,
                    "col": at.col,
                    "sheetName": ws.name,
                    "name": name_of(wb, at),
                    "value": shown.unwrap_or_default(),
                    "formula": formula.unwrap_or_default(),
                }))
            })
            .collect();
        Ok(json!({ "matches": rows, "more": found.len() >= MAX_FOUND }))
    }

    /// Clear › Comments and Notes: one step for both.
    pub(super) fn clear_comments(&mut self, sheet: usize, ranges: &[Rng]) -> Result<Value> {
        let ranges: Vec<CellRange> = ranges.iter().copied().map(Rng::range).collect();
        let inside = |c: CellRef| ranges.iter().any(|r| r.contains(c));
        let ws = self.sheet(sheet)?;
        let n = ws.comments.iter().filter(|c| inside(c.cell)).count()
            + ws.threaded_comments
                .iter()
                .filter(|c| inside(c.cell))
                .count();
        if n > 0 {
            self.edit(sheet, Recalc::No, |wb, _| {
                let ws = &mut wb.sheets[sheet];
                ws.comments.retain(|c| !inside(c.cell));
                ws.threaded_comments.retain(|c| !inside(c.cell));
                Ok(Value::Null)
            })?;
        }
        Ok(json!({ "deleted": n }))
    }

    /// Clear › Hyperlinks: the cells keep their text and formatting (§18.3.1.47).
    pub(super) fn clear_links(&mut self, sheet: usize, ranges: &[Rng]) -> Result<Value> {
        let cut: Vec<CellRange> = ranges.iter().copied().map(Rng::range).collect();
        let hit = |r: &CellRange| cut.iter().any(|c| overlap(*c, *r).is_some());
        let n = self
            .sheet(sheet)?
            .hyperlinks
            .iter()
            .filter(|h| hit(&h.range))
            .count();
        if n == 0 {
            return Ok(json!({ "removed": 0 }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            let ws = &mut wb.sheets[sheet];
            let old = std::mem::take(&mut ws.hyperlinks);
            for h in old {
                // A link over more cells stays on the others.
                for range in bo_sheet::validation::without(&[h.range], &cut) {
                    ws.hyperlinks
                        .push(bo_model::sheet::Hyperlink { range, ..h.clone() });
                }
            }
            Ok(json!({ "removed": n }))
        })
    }

    /// Fill › Up / Left: the last row or column copied over the ones before it; one row or
    /// column alone is copied from the neighbour below or on the right.
    pub(super) fn fill_back(&mut self, sheet: usize, r: CellRange, up: bool) -> Result<Value> {
        self.sheet(sheet)?;
        let mut target = r;
        if up && r.rows() == 1 {
            target.last.row += 1;
        } else if !up && r.cols() == 1 {
            target.last.col += 1;
        }
        if target.last.row >= bo_model::sheet::MAX_ROWS
            || target.last.col >= bo_model::sheet::MAX_COLS
        {
            return Ok(json!({ "ok": false }));
        }
        let mut source = target;
        if up {
            source.first.row = target.last.row;
        } else {
            source.first.col = target.last.col;
        }
        let locale = self.locale;
        self.edit(sheet, Recalc::Range(sheet, target), |wb, adj| {
            let done = bo_sheet::fill::autofill_with(
                wb,
                sheet,
                source,
                target,
                &locale,
                adj,
                bo_sheet::fill::FillMode::Copy,
            );
            Ok(json!({ "ok": done }))
        })
    }

    /// The ten colours of the theme a picker offers, `RRGGBB` by their `clrMap` name.
    pub(super) fn theme_colors(&self) -> Result<Value> {
        // SpreadsheetML indexes the theme lt1, dk1, lt2, dk2, accent1 … (§18.8.3 color).
        const SLOTS: [&str; 10] = [
            "bg1", "tx1", "bg2", "tx2", "accent1", "accent2", "accent3", "accent4", "accent5",
            "accent6",
        ];
        let theme = self.wb()?.theme.as_ref();
        let named = (0..).zip(SLOTS).map(|(i, slot)| {
            let rgb = bo_sheet::color::hex(bo_sheet::color::theme_rgb(i, theme));
            (slot.to_owned(), Value::from(rgb))
        });
        Ok(Value::Object(named.collect()))
    }

    /// The standard column width in characters, set first when `width` is given (§18.3.1.81
    /// `sheetFormatPr/@defaultColWidth`); columns with a width of their own keep it.
    pub(super) fn default_width(&mut self, sheet: usize, width: Option<f64>) -> Result<Value> {
        let metrics = self.geometry(sheet)?.metrics;
        let mdw = metrics.mdw_px.max(1.0);
        if let Some(chars) = width {
            // Characters → pixels: the digits plus the 5 px padding, as for one column.
            let px = (chars.clamp(0.0, 255.0) * mdw).round() + 5.0;
            let pt = px * bo_sheet::geometry::PT_PER_PX;
            self.edit(sheet, Recalc::No, |wb, _| {
                bo_sheet::shapes::keeping_sizes(&mut wb.sheets[sheet], metrics, |ws| {
                    ws.format.default_col_width = Some(bo_sheet::rowcol::pt_to_width(&metrics, pt));
                });
                Ok(Value::Null)
            })?;
        }
        let ws = self.sheet(sheet)?;
        let px = (metrics.default_col_pt(ws) / bo_sheet::geometry::PT_PER_PX).round();
        let chars = (((px - 5.0).max(0.0) / mdw) * 100.0).round() / 100.0;
        Ok(json!({ "size": chars }))
    }

    /// Fill › Justify: the texts of the first column flow together and are broken at the width
    /// of the range; an empty cell separates paragraphs. Without `extend`, a text longer than
    /// the range changes nothing and its number of rows comes back.
    pub(super) fn justify(&mut self, sheet: usize, r: CellRange, extend: bool) -> Result<Value> {
        let g = self.geometry(sheet)?;
        let width: f64 = (r.first.col..=r.last.col).map(|c| g.col_width(c)).sum();
        let ws = self.sheet(sheet)?;
        let mut paragraphs: Vec<String> = vec![String::new()];
        for row in r.first.row..=r.last.row {
            let cell = ws.cell(row, r.first.col);
            let text = match cell.map(|c| (&c.formula, &c.value)) {
                None | Some((None, CellValue::Empty)) => String::new(),
                Some((None, CellValue::Text(_) | CellValue::RichText(_))) => {
                    cell.map(|c| self.input_of(c)).unwrap_or_default()
                }
                Some(_) => return Ok(json!({ "ok": false, "problem": "notText" })),
            };
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let new = text.is_empty();
            let Some(last) = paragraphs.last_mut() else {
                break;
            };
            if new {
                paragraphs.push(String::new());
            } else {
                if !last.is_empty() {
                    last.push(' ');
                }
                last.push_str(&text);
            }
        }
        while paragraphs.last().is_some_and(String::is_empty) {
            paragraphs.pop();
        }
        if paragraphs.is_empty() {
            return Ok(json!({ "ok": false, "problem": "notText" }));
        }
        let style = ws
            .cell(r.first.row, r.first.col)
            .cloned()
            .unwrap_or_default();
        let Some(wb) = self.wb.as_deref() else {
            return Err(EngineError::NoDocument);
        };
        let mut lines: Vec<String> = Vec::new();
        for (i, p) in paragraphs.iter().enumerate() {
            if i > 0 {
                lines.push(String::new());
            }
            if !p.is_empty() {
                let room = width - 4.0;
                lines.extend(
                    bo_sheet::render::text_lines(wb, &style, &mut self.fonts, p, room)
                        .into_iter()
                        .map(|l| l.trim_end().to_owned()),
                );
            }
        }
        let rows = u32::try_from(lines.len()).unwrap_or(u32::MAX);
        if rows > r.rows() && !extend {
            return Ok(json!({ "ok": false, "problem": "longer", "rows": rows }));
        }
        let last = r.first.row.saturating_add(rows.max(r.rows()) - 1);
        if last >= bo_model::sheet::MAX_ROWS {
            return Err(bad("the text does not fit on the sheet"));
        }
        let area = CellRange::new(r.first, CellRef::new(last, r.first.col));
        self.edit(sheet, Recalc::Range(sheet, area), |wb, _| {
            let ws = &mut wb.sheets[sheet];
            for (row, i) in (r.first.row..=last).zip(0..) {
                let text = lines.get(i).filter(|l| !l.is_empty());
                match text {
                    Some(l) => {
                        let cell = ws.cells.entry((row, r.first.col)).or_default();
                        cell.formula = None;
                        cell.value = CellValue::Text(l.clone());
                    }
                    None => {
                        if let Some(cell) = ws.cells.get_mut(&(row, r.first.col)) {
                            cell.formula = None;
                            cell.value = CellValue::Empty;
                        }
                    }
                }
            }
            Ok(json!({ "ok": true, "range": Rng::of(area) }))
        })
    }

    /// Fill › Across Worksheets: the cells of `range` at the same place on other sheets.
    pub(super) fn fill_sheets(
        &mut self,
        sheet: usize,
        range: CellRange,
        sheets: &[usize],
        contents: bool,
        formats: bool,
    ) -> Result<Value> {
        let n = self.wb()?.sheets.len();
        self.sheet(sheet)?;
        let to: Vec<usize> = sheets.iter().copied().filter(|s| *s != sheet).collect();
        if to.iter().any(|s| *s >= n) {
            return Err(bad("no such sheet"));
        }
        if to.is_empty() || !(contents || formats) {
            return Ok(json!({ "ok": false }));
        }
        let stored: BTreeSet<(u32, u32)> = to
            .iter()
            .chain([&sheet])
            .flat_map(|s| {
                let ws = self.wb.as_deref().map(|w| &w.sheets[*s]);
                ws.map(|ws| {
                    ws.cells
                        .range((range.first.row, 0)..=(range.last.row, u32::MAX))
                        .map(|(&k, _)| k)
                        .filter(|k| range.contains(CellRef::new(k.0, k.1)))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .collect();
        self.edit(sheet, Recalc::All, |wb, _| {
            for &at in &stored {
                let from = wb.sheets[sheet].cells.get(&at).cloned().unwrap_or_default();
                for &t in &to {
                    let mut new = wb.sheets[t].cells.get(&at).cloned().unwrap_or_default();
                    if contents {
                        new.value = from.value.clone();
                        new.formula = from.formula.clone();
                    }
                    if formats {
                        new.style = from.style;
                    }
                    let empty = matches!(new.value, CellValue::Empty)
                        && new.formula.is_none()
                        && new.style == 0;
                    if empty {
                        wb.sheets[t].cells.remove(&at);
                    } else {
                        wb.sheets[t].cells.insert(at, new);
                    }
                }
            }
            Ok(Value::Null)
        })?;
        self.invalidate(None);
        Ok(json!({ "ok": true }))
    }
}

fn blanks(ws: &Worksheet, used: CellRange, areas: &[CellRange]) -> Result<Vec<CellRange>> {
    let mut out = BTreeSet::new();
    for a in areas.iter().filter_map(|a| overlap(*a, used)) {
        if u64::from(a.rows()) * u64::from(a.cols()) > 4_000_000 {
            return Err(bad("too many cells"));
        }
        for r in a.first.row..=a.last.row {
            for c in a.first.col..=a.last.col {
                let empty = ws
                    .cells
                    .get(&(r, c))
                    .is_none_or(|x| x.formula.is_none() && matches!(x.value, CellValue::Empty));
                if empty && bo_sheet::merged::covering(&ws.merges, r, c).is_none() {
                    out.insert((r, c));
                }
            }
        }
    }
    Ok(rectangles(&out))
}

/// The cells of the array formula or data table that fills `at`.
fn array_of(ws: &Worksheet, at: CellRef) -> Option<CellRange> {
    ws.cells.values().find_map(|c| {
        let (FormulaKind::Array { range } | FormulaKind::DataTable { range }) =
            &c.formula.as_ref()?.kind
        else {
            return None;
        };
        CellRange::parse(range).filter(|r| r.contains(at))
    })
}

fn visible(ws: &Worksheet, areas: &[CellRange]) -> Vec<CellRange> {
    let mut out = Vec::new();
    for a in areas {
        // Rows without a record are shown: only the stored ones have to be looked at.
        let hidden: BTreeSet<u32> = ws
            .rows
            .range(a.first.row..=a.last.row)
            .filter(|(_, r)| r.hidden)
            .map(|(&i, _)| i)
            .collect();
        let mut rows = Vec::new();
        let mut from = a.first.row;
        for h in hidden {
            if h > from {
                rows.push((from, h - 1));
            }
            from = h + 1;
        }
        if from <= a.last.row {
            rows.push((from, a.last.row));
        }
        let cols = shown(a.first.col, a.last.col, |c| {
            ws.cols.iter().any(|x| x.hidden && x.min <= c && c <= x.max)
        });
        for &(r0, r1) in &rows {
            for &(c0, c1) in &cols {
                out.push(CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1)));
            }
        }
    }
    out
}

/// The defined name of exactly this cell.
fn name_of(wb: &Workbook, at: &At) -> String {
    let cell = CellRange::new(CellRef::new(at.row, at.col), CellRef::new(at.row, at.col));
    let target = bo_sheet::cells::abs_ref(&wb.sheets[at.sheet].name, cell);
    wb.defined_names
        .iter()
        .find(|d| !d.hidden && d.formula == target)
        .map(|d| d.name.clone())
        .unwrap_or_default()
}

/// Text to find: `*` any characters, `?` one, `~` before one of them takes it as it is.
struct Pattern {
    parts: Vec<Part>,
    match_case: bool,
    whole: bool,
}

#[derive(PartialEq)]
enum Part {
    Char(char),
    One,
    Any,
}

impl Pattern {
    fn new(query: &str, match_case: bool, whole: bool) -> Self {
        let mut parts = Vec::new();
        let folded = if match_case {
            query.to_owned()
        } else {
            query.to_lowercase()
        };
        let mut chars = folded.chars().peekable();
        while let Some(c) = chars.next() {
            let escaped = c == '~' && matches!(chars.peek(), Some('*' | '?' | '~'));
            parts.push(match c {
                _ if escaped => Part::Char(chars.next().unwrap_or(c)),
                '*' => Part::Any,
                '?' => Part::One,
                _ => Part::Char(c),
            });
        }
        if !whole {
            // A part of the cell: anything before and after it.
            parts.insert(0, Part::Any);
            parts.push(Part::Any);
        }
        Pattern {
            parts,
            match_case,
            whole,
        }
    }

    /// `text` with every match replaced: the longest one from each place on.
    fn replace(&self, text: &str, with: &str) -> String {
        if self.whole {
            return if self.matches(text) { with } else { text }.to_owned();
        }
        let core = &self.parts[1..self.parts.len() - 1];
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        while i < chars.len() {
            if let Some(n) = longest(core, &chars[i..], self.match_case).filter(|n| *n > 0) {
                out.push_str(with);
                i += n;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    }

    fn matches(&self, text: &str) -> bool {
        if self.whole && self.parts.is_empty() {
            return text.is_empty();
        }
        let text: Vec<char> = if self.match_case {
            text.chars().collect()
        } else {
            text.to_lowercase().chars().collect()
        };
        // Greedy matching with one way back: the last `*`.
        let (mut t, mut p) = (0, 0);
        let mut back: Option<(usize, usize)> = None;
        while t < text.len() {
            match self.parts.get(p) {
                Some(Part::Any) => {
                    back = Some((p, t));
                    p += 1;
                }
                Some(Part::One) => {
                    t += 1;
                    p += 1;
                }
                Some(Part::Char(c)) if *c == text[t] => {
                    t += 1;
                    p += 1;
                }
                _ => {
                    let Some((star, from)) = back else {
                        return false;
                    };
                    back = Some((star, from + 1));
                    p = star + 1;
                    t = from + 1;
                }
            }
        }
        self.parts[p..].iter().all(|x| *x == Part::Any)
    }
}

/// Length of the longest start of `text` that `parts` match.
fn longest(parts: &[Part], text: &[char], match_case: bool) -> Option<usize> {
    let same = |a: char, b: char| a == b || (!match_case && b.to_lowercase().eq([a]));
    // Lengths reached after each part.
    let mut at = vec![false; text.len() + 1];
    at[0] = true;
    for p in parts {
        let mut next = vec![false; text.len() + 1];
        match p {
            Part::Any => {
                if let Some(first) = at.iter().position(|x| *x) {
                    next[first..].fill(true);
                }
            }
            Part::One => next[1..].copy_from_slice(&at[..text.len()]),
            Part::Char(c) => {
                for (i, t) in text.iter().enumerate() {
                    next[i + 1] = at[i] && same(*c, *t);
                }
            }
        }
        at = next;
    }
    at.iter().rposition(|x| *x)
}

/// Whether a style has the formatting of a patch: the patch then changes nothing.
struct FormatMatch {
    styles: bo_model::sheet::Stylesheet,
    theme: Option<bo_model::sheet::ThemeColors>,
    patch: StylePatch,
    seen: HashMap<u32, bool>,
}

impl FormatMatch {
    fn new(wb: &Workbook, patch: StylePatch) -> Self {
        FormatMatch {
            styles: wb.styles.clone(),
            theme: wb.theme.clone(),
            patch,
            seen: HashMap::new(),
        }
    }

    fn matches(&mut self, style: u32) -> bool {
        if let Some(&known) = self.seen.get(&style) {
            return known;
        }
        let new = bo_sheet::style::patched_xf(&mut self.styles, style, &self.patch);
        let same = new == style || self.look(new) == self.look(style);
        self.seen.insert(style, same);
        same
    }

    /// What a style looks like, whatever records it is made of: a colour of the theme is the
    /// same as its digits (measured).
    fn look(&self, style: u32) -> String {
        let s = &self.styles;
        let x = s.xf(style).cloned().unwrap_or_default();
        let font = s.fonts.get(x.font_id as usize).cloned().map(|mut f| {
            f.scheme = None;
            f.color = f.color.map(|c| self.shown(c));
            f
        });
        let fill = s.fills.get(x.fill_id as usize).cloned().map(|f| match f {
            Fill::Pattern(mut p) => {
                p.fg = p.fg.map(|c| self.shown(c));
                // A solid fill shows its foreground only (§18.8.32).
                let solid = p.pattern.as_deref() == Some("solid");
                p.bg = p.bg.filter(|_| !solid).map(|c| self.shown(c));
                Fill::Pattern(p)
            }
            gradient @ Fill::Gradient(_) => gradient,
        });
        let protection = x.protection.clone().unwrap_or_default();
        let alignment = x.alignment.clone().unwrap_or_default();
        format!(
            "{} {font:?} {fill:?} {alignment:?} {protection:?}",
            x.num_fmt_id
        )
    }

    fn shown(&self, c: SheetColor) -> SheetColor {
        match bo_sheet::color::resolve_color(&c, self.theme.as_ref()) {
            Some(Rgba(r, g, b, _)) => SheetColor::rgb(&format!("{r:02X}{g:02X}{b:02X}")),
            None => c,
        }
    }
}

fn hex(c: Rgba) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

/// Every icon of every set as the inside of an SVG with `viewBox="0 0 16 16"`, lowest first.
pub(super) fn icon_pictures() -> Value {
    let sets: serde_json::Map<String, Value> = bo_sheet::icons::ICON_SETS
        .iter()
        .map(|set| {
            let n = bo_sheet::icons::icon_count(set);
            let icons: Vec<String> = (0..n)
                .map(|i| svg_of(&bo_sheet::icons::icon(set, i, n, 1.0, 1.0, 14.0)))
                .collect();
            ((*set).to_owned(), json!(icons))
        })
        .collect();
    Value::Object(sets)
}

fn svg_of(commands: &[Command]) -> String {
    let mut out = String::new();
    for c in commands {
        // Writing to a string cannot fail.
        let _ = match c {
            Command::Path { segs, fill, stroke } => {
                let mut d = String::new();
                for s in segs {
                    let _ = match s {
                        PathSeg::M(x, y) => write!(d, "M{x:.2} {y:.2}"),
                        PathSeg::L(x, y) => write!(d, "L{x:.2} {y:.2}"),
                        PathSeg::Q(a, b, x, y) => write!(d, "Q{a:.2} {b:.2} {x:.2} {y:.2}"),
                        PathSeg::C(a, b, e, f, x, y) => {
                            write!(d, "C{a:.2} {b:.2} {e:.2} {f:.2} {x:.2} {y:.2}")
                        }
                        PathSeg::Z => write!(d, "Z"),
                    };
                }
                let fill = match fill {
                    Some(Paint::Solid { color }) => hex(*color),
                    _ => "none".into(),
                };
                let line = stroke.as_ref().map_or(String::new(), |s| {
                    format!(" stroke=\"{}\" stroke-width=\"{:.2}\"", hex(s.color), s.width)
                });
                write!(out, "<path d=\"{d}\" fill=\"{fill}\"{line}/>")
            }
            Command::Line {
                x1,
                y1,
                x2,
                y2,
                width,
                color,
                ..
            } => write!(
                out,
                "<path d=\"M{x1:.2} {y1:.2}L{x2:.2} {y2:.2}\" stroke=\"{}\" stroke-width=\"{width:.2}\"/>",
                hex(*color)
            ),
            Command::FillRect { x, y, w, h, color } => write!(
                out,
                "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" fill=\"{}\"/>",
                hex(*color)
            ),
            _ => Ok(()),
        };
    }
    out
}

#[cfg(test)]
#[path = "home_cmd_tests.rs"]
mod tests;
