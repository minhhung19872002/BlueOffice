//! Copied cells for another window or program: the block as a small workbook of its own
//! (ECMA-376 Part 1, §18.2.27) with its objects and the values its formulas read elsewhere,
//! and such a block pasted into this workbook. What arrives is untrusted: it is read by the
//! file readers, within limits.
//!
//! Measured on the reference between two workbooks: references to sheets of the source become
//! links to it (§18.14), those without a sheet stay without one, names the target does not
//! have come along, rules keep the references to their own sheet and those to another one are
//! left out, named cell styles come along, theme colours are those of the target.

use super::cmd::{non_empty, Clip, PasteMode, SheetCommand};
use super::paste_aspect::PasteAspect;
use super::shapes_copy::Copied;
use super::{links_cmd, SheetEngine, UndoEntry};
use crate::{EngineError, Result};
use base64::Engine as _;
use bo_formula::{format, parse, same_name, Expr, SheetRef};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, Chart, DefinedName, ExternalLink, RowInfo, Table,
    Workbook, Worksheet, MAX_COLS, MAX_ROWS,
};
use bo_sheet::line_copy::Lines;
use bo_sheet::merged::{overlaps, within};
use bo_sheet::numfmt::Locale;
use bo_sheet::style_import::StyleImport;
use bo_sheet::table_copy::{free_name as free_table, plain, renamed};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Version of the format.
const VERSION: u32 = 1;
/// Most cells put on the clipboard for other windows (they are written at every copy).
const MAX_CELLS: usize = 200_000;
/// Most cells read from the clipboard.
const MAX_READ_CELLS: usize = 1_000_000;
/// Most values of other sheets that go along.
const MAX_LINKED: usize = 50_000;
/// Longest text read from the clipboard, and longest one written.
const MAX_READ: usize = 64 << 20;
const MAX_WRITE: usize = 16 << 20;
/// Most names that come along.
const MAX_NAMES: usize = 1_000;
/// Most objects that come along.
const MAX_OBJECTS: usize = 1_000;
/// Longest text of a cell (§18.18.94 `ST_Xstring` in a cell of the reference).
const MAX_TEXT: usize = 32_767;
/// Longest name of cut cells, and of a workbook they went to.
const MAX_TOKEN: usize = 100;
const MAX_NAME: usize = 4_096;
/// Characters a sheet name has not (§18.2.19 `sheet/@name` as the reference limits it).
const NOT_IN_SHEET_NAMES: [char; 7] = ['[', ']', ':', '*', '?', '/', '\\'];

fn bad(msg: &str) -> EngineError {
    EngineError::Sheet(msg.into())
}

/// A sheet formulas read, as far as its values are there.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LinkedSheet {
    name: String,
    cells: Vec<(u32, u32, CellValue)>,
    /// Only the cells the copied formulas name where they are.
    #[serde(default)]
    partial: bool,
}

/// A workbook formulas read.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct LinkedBook {
    target: String,
    sheets: Vec<LinkedSheet>,
}

/// The block as it travels.
#[derive(Debug, Serialize, Deserialize)]
struct Data {
    v: u32,
    /// The block as a workbook of one sheet, base64.
    book: String,
    range: [u32; 4],
    /// The source, then the workbooks it links in their order.
    #[serde(default)]
    links: Vec<LinkedBook>,
    #[serde(default)]
    objects: Vec<Copied>,
    /// The cells were cut; what their window calls them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cut: Option<String>,
}

/// A block from another workbook.
#[derive(Debug)]
pub struct Foreign {
    /// One sheet with the cells where they were.
    book: Workbook,
    links: Vec<LinkedBook>,
    objects: Vec<Copied>,
    cut: Option<String>,
}

/// `(link number, sheet)`: 0 for a sheet of the workbook itself.
fn book_of(name: &str) -> Option<(usize, &str)> {
    let Some(rest) = name.strip_prefix('[') else {
        return Some((0, name));
    };
    let (n, sheet) = rest.split_once(']')?;
    Some((n.parse().ok()?, sheet))
}

/// `text` with every sheet of it named by `fix` (empty: no sheet); `None` when one has no
/// name there, or the formula reads what has no reference in another workbook.
fn relink(text: &str, fix: &mut dyn FnMut(&str) -> Option<String>) -> Option<String> {
    relink_with(text, &[], fix)
}

/// [`relink`] of a formula that may read the tables `tables`.
fn relink_with(
    text: &str,
    tables: &[Table],
    fix: &mut dyn FnMut(&str) -> Option<String>,
) -> Option<String> {
    let expr = parse(text).ok()?;
    let mut lost = false;
    let mut sheet = |s: Option<SheetRef>| -> Option<SheetRef> {
        let s = s?;
        let name = if s.last.is_some() {
            None
        } else {
            fix(&s.first)
        };
        lost |= name.is_none();
        name.filter(|n| !n.is_empty()).map(SheetRef::single)
    };
    let mut table = false;
    let out = expr.map(&mut |e| match e {
        Expr::Ref(mut r) => {
            r.sheet = sheet(r.sheet.take());
            Expr::Ref(r)
        }
        Expr::Name { sheet: s, name } => Expr::Name {
            sheet: sheet(s),
            name,
        },
        Expr::Structured(s) => {
            let here = |n: &String| tables.iter().any(|t| same_name(&t.display_name, n));
            table |= !s.table.as_ref().is_some_and(here);
            Expr::Structured(s)
        }
        e => e,
    });
    if lost || table {
        None
    } else if out == expr {
        Some(text.to_owned())
    } else {
        Some(format(&out))
    }
}

/// Names `text` uses, with the sheet they are said to be of.
fn names_in(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(expr) = parse(text) {
        expr.walk(&mut |e| {
            if let Expr::Name { name, .. } = e {
                // `Sheet1!#REF!` is no name.
                if e.is_error() {
                    return;
                }
                out.push(name.clone());
            }
        });
    }
    out
}

/// The target of a link to the workbook called `name` (a file name or a path).
fn target_of(name: &str) -> String {
    let escaped = name.replace('%', "%25").replace(' ', "%20");
    let drive = name.as_bytes().get(1) == Some(&b':');
    if drive || name.starts_with("\\\\") {
        format!("file:///{escaped}")
    } else {
        escaped
    }
}

impl Books<'_> {
    /// The values formulas `texts` read on other sheets, by workbook.
    fn linked(&self, texts: &[String], own: &str) -> Vec<LinkedBook> {
        type Areas = Vec<(u32, u32, u32, u32)>;
        let mut used: BTreeMap<(usize, String), (String, Areas)> = BTreeMap::new();
        for t in texts {
            let Ok(expr) = parse(t) else { continue };
            expr.walk(&mut |e| {
                let (sheet, area) = match e {
                    Expr::Ref(r) => (r.sheet.as_ref(), Some(r.bounds())),
                    Expr::Name { sheet, .. } => (sheet.as_ref(), None),
                    _ => (None, None),
                };
                let Some((n, name)) = sheet.and_then(|s| book_of(&s.first)) else {
                    return;
                };
                let slot = used
                    .entry((n, name.to_lowercase()))
                    .or_insert_with(|| (name.to_owned(), Vec::new()));
                slot.1.extend(area);
            });
        }
        let mut out = vec![LinkedBook::default(); self.0.external_links.len() + 1];
        for (to, from) in out[1..].iter_mut().zip(&self.0.external_links) {
            to.target.clone_from(&from.target);
        }
        out[0].sheets.push(LinkedSheet {
            name: own.to_owned(),
            ..LinkedSheet::default()
        });
        let mut left = MAX_LINKED;
        for ((n, _), (name, areas)) in used {
            let Some(book) = out.get_mut(n) else { continue };
            let all: Vec<(u32, u32, &CellValue)> = if n == 0 {
                let Some(ws) = self.0.sheet(&name) else {
                    continue;
                };
                let some = ws.cells.iter().filter(|(_, c)| c.value != CellValue::Empty);
                some.take(left + 1)
                    .map(|(&(r, c), cell)| (r, c, &cell.value))
                    .collect()
            } else {
                let link = &self.0.external_links[n - 1];
                let at = link.sheets.iter().position(|s| same_name(s, &name));
                let cells = at.and_then(|i| link.cells.get(i));
                let Some(cells) = cells else { continue };
                cells.iter().map(|(r, c, v)| (*r, *c, v)).collect()
            };
            let mut sheet = LinkedSheet {
                name,
                partial: all.len() > left,
                cells: Vec::new(),
            };
            let named = |r: u32, c: u32| {
                (areas.iter()).any(|a| (a.0..=a.2).contains(&r) && (a.1..=a.3).contains(&c))
            };
            for (r, c, v) in all {
                if left == 0 {
                    break;
                }
                if !sheet.partial || named(r, c) {
                    left -= 1;
                    sheet.cells.push((r, c, v.clone()));
                }
            }
            match book
                .sheets
                .iter_mut()
                .find(|s| same_name(&s.name, &sheet.name))
            {
                Some(s) => *s = sheet,
                None => book.sheets.push(sheet),
            }
        }
        out
    }
}

/// The workbook formulas are of.
struct Books<'a>(&'a Workbook);

/// The sheet with what is copied from it only.
fn slim(ws: &Worksheet, clip: &Clip) -> Worksheet {
    let range = &clip.range;
    let over = |r: &CellRange| overlaps(r, range);
    let mut out = Worksheet::new(&ws.name);
    out.sheet_id = 1;
    out.format = ws.format.clone();
    // Kept attributes have prefixes the root of this sheet does not declare (`x14ac:`).
    out.format.attrs.clear();
    out.cols.clone_from(&ws.cols);
    out.rows = (ws.rows.range(..=range.last.row))
        .map(|(r, i)| {
            let attrs = Vec::new();
            (*r, RowInfo { attrs, ..i.clone() })
        })
        .collect();
    for (r, c, cell) in &clip.cells {
        let at = (range.first.row + r, range.first.col + c);
        out.cells.insert(at, cell.clone());
    }
    let place = |r: &CellRange| {
        let at = |c: CellRef| CellRef::new(range.first.row + c.row, range.first.col + c.col);
        CellRange::new(at(r.first), at(r.last))
    };
    out.merges = clip.merges.iter().map(place).collect();
    out.comments.clone_from(&clip.notes);
    for c in &out.comments {
        if !out.comment_authors.contains(&c.author) {
            out.comment_authors.push(c.author.clone());
        }
    }
    if clip.in_parts() {
        // The block is not what is at `range`.
        out.cols.clear();
        out.rows.clear();
        return out;
    }
    let tables = ws.tables.iter().filter(|t| within(&t.range, range));
    out.tables = tables.map(plain).collect();
    let links = ws.hyperlinks.iter().filter(|h| over(&h.range));
    out.hyperlinks = links.cloned().collect();
    let rules = ws.data_validations.iter();
    out.data_validations = rules
        .filter(|d| d.sqref.iter().any(over))
        .cloned()
        .collect();
    let rules = ws.conditional_formats.iter();
    out.conditional_formats = rules
        .filter(|d| d.sqref.iter().any(over))
        .cloned()
        .collect();
    for g in &ws.sparkline_groups {
        let mut g = g.clone();
        g.sparklines.retain(|s| range.contains(s.location));
        if !g.sparklines.is_empty() {
            out.sparkline_groups.push(g);
        }
    }
    out
}

impl SheetEngine {
    /// The copied cells for other windows and programs: `{ data, html, left }`; `left`: they
    /// are too many to go there as more than text. `name`: the file they are of; `cut`: what
    /// cut cells are called.
    pub(super) fn clip_data(&mut self, name: &str, cut: Option<String>) -> Result<Value> {
        let Some(clip) = self.clip.clone() else {
            return Ok(Value::Null);
        };
        if clip.foreign.is_some() || clip.sheet >= self.wb()?.sheets.len() {
            return Ok(Value::Null);
        }
        if clip.cells.len() > MAX_CELLS {
            return Ok(json!({ "left": true }));
        }
        let mut objects = Vec::new();
        if !clip.in_parts() {
            let over = self.objects_over(clip.sheet, clip.range)?;
            objects = self.objects_data(clip.sheet, &over).unwrap_or_default();
        }
        let mut left = objects.len() > MAX_OBJECTS;
        objects.truncate(MAX_OBJECTS);
        let wb = self.wb()?;
        for o in &mut objects {
            o.take_values(wb, clip.sheet, &self.locale);
        }
        let ws = &wb.sheets[clip.sheet];
        let mut book = Workbook {
            sheets: vec![slim(ws, &clip)],
            styles: wb.styles.clone(),
            date1904: wb.date1904,
            ..Workbook::default()
        };
        book.defined_names = used_names(wb, clip.sheet, &book.sheets[0]);
        let mut texts: Vec<String> = (book.sheets[0].cells.values())
            .filter_map(|c| c.formula.as_ref().map(|f| f.text.clone()))
            .filter(|t| t.contains('!'))
            .collect();
        texts.extend(book.defined_names.iter().map(|n| n.formula.clone()));
        // Charts read a linked workbook by its kept cells (§18.14.10): the reference does not
        // find the workbook of a chart when its sheet has none.
        texts.extend(objects.iter().flat_map(Copied::refs).cloned());
        let mut links = Books(wb).linked(&texts, &ws.name);
        links[0].target = target_of(name);
        // Cut cells go on reading the cells that stay.
        let mut cut = cut.filter(|c| clip.cut && c.len() <= MAX_TOKEN);
        if cut.is_some() {
            match read_here(ws, &clip) {
                Some(cells) => {
                    // They read what they read where they were, so no other cell counts.
                    let here = &mut links[0].sheets[0];
                    here.partial = false;
                    let more = std::mem::take(&mut here.cells);
                    let all: BTreeMap<(u32, u32), CellValue> = (more.into_iter())
                        .chain(cells)
                        .map(|(r, c, v)| ((r, c), v))
                        .collect();
                    here.cells = all.into_iter().map(|((r, c), v)| (r, c, v)).collect();
                }
                None => cut = None,
            }
        }
        let html = bo_html::sheet::write_range_html(&book, 0, clip.range, &self.locale);
        let bytes = bo_xlsx::write_xlsx(&book).map_err(|e| EngineError::Sheet(e.to_string()))?;
        let r = clip.range;
        let mut data = Data {
            v: VERSION,
            book: base64::engine::general_purpose::STANDARD.encode(bytes),
            range: [r.first.row, r.first.col, r.last.row, r.last.col],
            links,
            objects,
            cut,
        };
        let mut text = serde_json::to_string(&data).map_err(|e| bad(&e.to_string()))?;
        if text.len() > MAX_WRITE && !data.objects.is_empty() {
            // Large pictures stay behind rather than the cells.
            data.objects.clear();
            left = true;
            text = serde_json::to_string(&data).map_err(|e| bad(&e.to_string()))?;
        }
        if text.len() > MAX_WRITE {
            return Ok(json!({ "left": true, "html": html }));
        }
        Ok(json!({ "data": text, "html": html, "left": left }))
    }

    /// Takes cells of another window (`data`) or program (`xml`, `html`) as the copied ones;
    /// whether there are any.
    pub(super) fn take_clip(
        &mut self,
        data: Option<&str>,
        html: Option<&str>,
        xml: Option<&str>,
        copy: bool,
    ) -> Result<Value> {
        self.wb()?;
        let mut clip = match (data.or(xml), html) {
            (Some(d), _) if data.is_some() => from_data(d)?,
            (Some(x), _) => from_xml(x)?,
            (None, Some(h)) => from_html(h, &self.locale, self.wb()?.date1904, self.live.now())?,
            (None, None) => None,
        };
        let taken = clip.is_some();
        let mut out = json!({ "taken": taken });
        if let Some(c) = &mut clip {
            c.cut &= !copy;
            if let Some(f) = c.foreign.as_ref().filter(|_| c.cut) {
                out["cut"] = json!(f.cut);
            }
        }
        if taken {
            self.clip = clip;
        }
        Ok(out)
    }

    /// Runs paste command `cmd` with the block as a sheet of this workbook, which is gone
    /// again afterwards: one undo step.
    pub(super) fn paste_foreign(&mut self, cmd: SheetCommand) -> Result<Value> {
        let Some((clip, from)) =
            (self.clip.clone()).and_then(|c| c.foreign.clone().map(|f| (c, f)))
        else {
            return Ok(Value::Null);
        };
        if matches!(cmd, SheetCommand::PastePicture { linked: true, .. }) {
            return Ok(Value::Null);
        }
        let before = Box::new(self.wb()?.clone());
        let depth = self.undo.len();
        let redo = std::mem::take(&mut self.redo);
        let count = before.sheets.len();
        let out = self.enter(&clip, &from, &cmd).and_then(|()| self.exec(cmd));
        self.undo.truncate(depth);
        let done = out.as_ref().is_ok_and(|v| !v.is_null());
        // Cut cells are pasted once.
        self.clip = Some(clip).filter(|c| !(done && c.cut));
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        if done {
            drop_sheets(wb, count);
            links_cmd::keep_used(wb, &before.external_links);
            self.live.reload(wb);
            self.push_undo(UndoEntry::Workbook(before));
        } else {
            *wb = *before;
            self.live.reload(wb);
            self.redo = redo;
        }
        self.invalidate(None);
        out
    }

    /// The cut cells are at `at` of sheet `to` of the workbook `book` now: they leave this one,
    /// and references to them become links to that workbook (measured on the reference). One
    /// undo step; nothing changes when the cells are not the ones cut any more.
    pub(super) fn cut_taken(&mut self, book: &str, to: &str, at: (u32, u32)) -> Result<Value> {
        let kept = Ok(json!({ "removed": false }));
        let Some(clip) = self.clip.clone() else {
            return kept;
        };
        let name = !to.is_empty() && to.chars().count() <= 31 && !to.contains(NOT_IN_SHEET_NAMES);
        if !clip.cut || clip.foreign.is_some() || !name || book.is_empty() || book.len() > MAX_NAME
        {
            return kept;
        }
        let wb = self.wb()?;
        let same = wb
            .sheets
            .get(clip.sheet)
            .is_some_and(|ws| unchanged(ws, &clip));
        if !same || tables_read_elsewhere(wb, &clip) {
            return kept;
        }
        let before = Box::new(wb.clone());
        let depth = self.undo.len();
        let redo = std::mem::take(&mut self.redo);
        let count = before.sheets.len();
        let link = |cells| ExternalLink {
            target: target_of(book),
            sheets: vec![to.to_owned()],
            cells: vec![cells],
            ..ExternalLink::default()
        };
        // The other sheet as one of this workbook, for as long as the cells move there.
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let number = bo_xlsx::extlink::add(wb, link(Vec::new())) + 1;
        wb.sheets.push(Worksheet::new(&format!("[{number}]{to}")));
        self.invalidate(None);
        let paste = json!({ "cmd": "paste", "sheet": count, "row": at.0, "col": at.1 });
        let out = serde_json::from_value(paste)
            .map_err(|e| bad(&e.to_string()))
            .and_then(|cmd| self.exec(cmd));
        self.undo.truncate(depth);
        let done = out.as_ref().is_ok_and(|v| !v.is_null());
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        if done {
            let cells = (wb.sheets[count].cells.iter())
                .filter(|(_, c)| c.value != CellValue::Empty)
                .map(|(&(r, c), cell)| (r, c, cell.value.clone()))
                .collect();
            drop_sheets(wb, count);
            bo_xlsx::extlink::add(wb, link(cells));
            links_cmd::keep_used(wb, &before.external_links);
            self.live.reload(wb);
            self.push_undo(UndoEntry::Workbook(before));
            self.clip = None;
        } else {
            *wb = *before;
            self.live.reload(wb);
            self.redo = redo;
            self.clip = Some(clip);
        }
        self.invalidate(None);
        out.map(|_| json!({ "removed": done }))
    }

    /// Adds the block as the last sheet, written for this workbook, and makes it the copied
    /// one.
    fn enter(&mut self, clip: &Clip, from: &Foreign, cmd: &SheetCommand) -> Result<()> {
        let (to, formulas, linked) = match cmd {
            SheetCommand::Paste { sheet, mode, .. } => {
                let formulas = matches!(mode, PasteMode::All | PasteMode::Formulas);
                (*sheet, formulas, false)
            }
            SheetCommand::PasteAspect { sheet, aspect, .. } => {
                (*sheet, false, *aspect == PasteAspect::Link)
            }
            SheetCommand::PastePicture { sheet, .. } => (*sheet, false, false),
            _ => return Err(bad("nothing to paste")),
        };
        let to_name = self.sheet(to)?.name.clone();
        let source = &from.book.sheets[0];
        let own = source.name.clone();
        let mut linker = Linker {
            books: &from.links,
            numbers: vec![None; from.links.len()],
        };
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let index = wb.sheets.len();

        // The columns and rows first: the objects are placed on them.
        let mut ws = Worksheet::new(&free_name(wb));
        ws.format = source.format.clone();
        ws.cols.clone_from(&source.cols);
        ws.rows.clone_from(&source.rows);
        wb.sheets.push(ws);
        self.invalidate(None);
        if formulas && !from.objects.is_empty() {
            self.put_copies(index, &from.objects)?;
        }
        let wb = self.wb.as_deref_mut().ok_or(EngineError::NoDocument)?;
        let mut sheets = std::mem::take(&mut wb.sheets);
        for c in &mut sheets[index].charts {
            for s in c.plots.iter_mut().flat_map(|p| &mut p.series) {
                let refs = [&mut s.name_ref, &mut s.cat_ref, &mut s.val_ref];
                for r in refs.into_iter().flatten() {
                    if let Some(t) = relink(r, &mut |s| linker.sheet(wb, s)) {
                        *r = t;
                    }
                }
            }
        }

        // The names, then the cells: a name the target has is that one.
        let mut lost: Vec<String> = Vec::new();
        for n in from.book.defined_names.iter().filter(|_| formulas) {
            let there = |d: &DefinedName| {
                same_name(&d.name, &n.name) && d.local_sheet.is_none_or(|s| s as usize == to)
            };
            if wb.defined_names.iter().any(there) {
                continue;
            }
            let local = n.local_sheet.is_some();
            let text = relink(&n.formula, &mut |s| {
                if local && same_name(s, &own) {
                    Some(to_name.clone())
                } else {
                    linker.sheet(wb, s)
                }
            });
            match text {
                Some(formula) => wb.defined_names.push(DefinedName {
                    name: n.name.clone(),
                    formula,
                    local_sheet: local.then(|| u32::try_from(to).unwrap_or_default()),
                    ..DefinedName::default()
                }),
                None => lost.push(n.name.clone()),
            }
        }
        // A table keeps its name where that is free.
        let mut tables = source.tables.clone();
        tables.retain(|t| within(&t.range, &clip.range));
        tables.truncate(MAX_NAMES);
        let mut called = Vec::new();
        let mut used: Vec<String> = Vec::new();
        // The names are compared with those of the tables there.
        std::mem::swap(&mut wb.sheets, &mut sheets);
        for (k, t) in (1..).zip(&mut tables) {
            *t = plain(t);
            let valid = bo_sheet::table::valid_table_name(&t.display_name)
                && !used.iter().any(|n| same_name(n, &t.display_name));
            let old = t.display_name.clone();
            if !valid || bo_sheet::table::name_taken(wb, &old, None) {
                let base = if valid { old.as_str() } else { "Table" };
                t.display_name = free_table(wb, base, k);
                called.push((old, t.display_name.clone()));
            }
            t.name.clone_from(&t.display_name);
            used.push(t.name.clone());
        }
        std::mem::swap(&mut wb.sheets, &mut sheets);
        let mut import = StyleImport::default();
        let mut style =
            |wb: &mut Workbook, s: u32| import.format(&mut wb.styles, &from.book.styles, s);
        for c in &mut sheets[index].cols {
            c.style = c.style.map(|s| style(wb, s));
        }
        for r in sheets[index].rows.values_mut() {
            r.style = r.style.map(|s| style(wb, s));
        }
        let mut cells = clip.cells.clone();
        for (_, _, cell) in &mut cells {
            cell.style = style(wb, cell.style);
            let Some(f) = cell.formula.as_mut() else {
                continue;
            };
            // What cannot be linked keeps its value.
            let used = |t: &str| {
                lost.is_empty()
                    || !names_in(t)
                        .iter()
                        .any(|n| lost.iter().any(|l| same_name(l, n)))
            };
            let text = if formulas && used(&f.text) {
                let text = relink_with(&f.text, &source.tables, &mut |s| linker.sheet(wb, s));
                text.map(|t| renamed(&t, &called).unwrap_or(t))
            } else {
                None
            };
            match text {
                Some(t) => f.text = t,
                None => cell.formula = None,
            }
        }
        for c in tables.iter_mut().flat_map(|t| &mut t.columns) {
            for f in [&mut c.calculated_formula, &mut c.totals_row_formula] {
                *f = f.take().and_then(|f| {
                    let text = relink_with(&f, &source.tables, &mut |s| linker.sheet(wb, s))?;
                    Some(renamed(&text, &called).unwrap_or(text))
                });
            }
        }
        // References of rules without the name of their own sheet; other sheets are out of
        // reach (`linker` is not asked).
        let mut here = |s: &str| same_name(s, &own).then(String::new);
        let mut rules = source.conditional_formats.clone();
        for cf in &mut rules {
            cf.rules.retain_mut(|r| {
                r.dxf_id = r
                    .dxf_id
                    .and_then(|d| import.dxf(&mut wb.styles, &from.book.styles, d));
                r.formulas.iter_mut().all(|f| {
                    let text = relink(f, &mut here);
                    text.map(|t| *f = t).is_some()
                })
            });
        }
        rules.retain(|cf| !cf.rules.is_empty());
        let mut validation = source.data_validations.clone();
        validation.retain_mut(|d| {
            let texts = [&mut d.formula1, &mut d.formula2];
            texts.into_iter().flatten().all(|f| {
                let text = relink(f, &mut here);
                text.map(|t| *f = t).is_some()
            })
        });
        let mut groups = source.sparkline_groups.clone();
        for g in &mut groups {
            let mut name = |s: &str| same_name(s, &own).then(|| to_name.clone());
            g.date_range = g.date_range.as_deref().and_then(|t| relink(t, &mut name));
            for s in &mut g.sparklines {
                s.formula = s.formula.as_deref().and_then(|t| relink(t, &mut name));
            }
        }
        if linked || (clip.cut && formulas) {
            linker.sheet(wb, &own);
        }
        let number = linker.numbers.first().copied().flatten();
        let ws = &mut sheets[index];
        if let Some(n) = number {
            // A link to the cells names them so.
            ws.name = format!("[{n}]{own}");
            if linked {
                let values = (source.cells.iter())
                    .filter(|(_, c)| c.value != CellValue::Empty)
                    .map(|(&(r, c), cell)| (r, c, cell.value.clone()))
                    .collect();
                let link = ExternalLink {
                    target: from.links[0].target.clone(),
                    sheets: vec![own.clone()],
                    cells: vec![values],
                    ..ExternalLink::default()
                };
                bo_xlsx::extlink::add(wb, link);
            }
        }
        for (r, c, cell) in &cells {
            let at = (clip.range.first.row + r, clip.range.first.col + c);
            ws.cells.insert(at, cell.clone());
        }
        ws.merges.clone_from(&source.merges);
        ws.comments.clone_from(&source.comments);
        ws.comment_authors.clone_from(&source.comment_authors);
        ws.hyperlinks.clone_from(&source.hyperlinks);
        ws.conditional_formats = rules;
        ws.data_validations = validation;
        ws.sparkline_groups = groups;
        ws.tables = tables;
        let lines = Lines::of(ws, &clip.range);
        wb.sheets = sheets;
        self.invalidate(None);
        self.clip = Some(Clip {
            sheet: index,
            cells,
            lines,
            foreign: None,
            ..clip.clone()
        });
        Ok(())
    }
}

/// Takes the sheets from `count` on away, with the parts of their charts: nothing else refers
/// to those.
fn drop_sheets(wb: &mut Workbook, count: usize) {
    for i in count..wb.sheets.len() {
        while bo_xlsx::chart_write::remove_chart(wb, i, 0) {}
    }
    wb.sheets.truncate(count);
}

/// The values the formulas of the cut cells read on their own sheet beside them; `None`: too
/// many.
fn read_here(ws: &Worksheet, clip: &Clip) -> Option<Vec<(u32, u32, CellValue)>> {
    let mut found: BTreeMap<(u32, u32), CellValue> = BTreeMap::new();
    let mut seen: BTreeSet<(u32, u32, u32, u32)> = BTreeSet::new();
    let mut looked = 0usize;
    for (_, _, cell) in &clip.cells {
        let Some(f) = &cell.formula else { continue };
        let Ok(expr) = parse(&f.text) else { continue };
        expr.walk(&mut |e| {
            if let Expr::Ref(r) = e {
                let own = |s: &SheetRef| s.last.is_none() && same_name(&s.first, &ws.name);
                if r.sheet.as_ref().is_none_or(own) {
                    seen.insert(r.bounds());
                }
            }
        });
    }
    for (r0, c0, r1, c1) in seen {
        for (&(r, c), cell) in ws.cells.range((r0, c0)..=(r1, c1)) {
            looked += 1;
            if looked > MAX_READ_CELLS {
                return None;
            }
            if (c0..=c1).contains(&c) && cell.value != CellValue::Empty {
                found.insert((r, c), cell.value.clone());
                if found.len() > MAX_LINKED {
                    return None;
                }
            }
        }
    }
    Some(found.into_iter().map(|((r, c), v)| (r, c, v)).collect())
}

/// Whether the cut cells are still what was cut. Results of formulas may differ.
fn unchanged(ws: &Worksheet, clip: &Clip) -> bool {
    let first = clip.range.first;
    let was: BTreeMap<(u32, u32), &Cell> = (clip.cells.iter())
        .filter(|(_, _, c)| non_empty(c))
        .map(|(r, c, cell)| ((first.row + r, first.col + c), cell))
        .collect();
    let rows = (first.row, 0)..=(clip.range.last.row, u32::MAX);
    let mut now = (ws.cells.range(rows))
        .filter(|(&(r, c), cell)| non_empty(cell) && clip.range.contains(CellRef::new(r, c)));
    let mut n = 0;
    let same = now.all(|(at, cell)| {
        n += 1;
        let text = |c: &Cell| c.formula.as_ref().map(|f| f.text.clone());
        was.get(at).is_some_and(|old| {
            text(old) == text(cell) && (cell.formula.is_some() || old.value == cell.value)
        })
    });
    same && n == was.len()
}

/// Whether formulas that stay read a table that would leave: a table of another workbook has
/// no reference here.
fn tables_read_elsewhere(wb: &Workbook, clip: &Clip) -> bool {
    let Some(ws) = wb.sheets.get(clip.sheet) else {
        return false;
    };
    let names: Vec<&str> = (ws.tables.iter())
        .filter(|t| within(&t.range, &clip.range))
        .map(|t| t.display_name.as_str())
        .collect();
    if names.is_empty() {
        return false;
    }
    let reads = |text: &str| {
        let mut found = false;
        if let Ok(expr) = parse(text) {
            expr.walk(&mut |e| {
                found |= match e {
                    Expr::Structured(s) => {
                        (s.table.as_ref()).is_some_and(|t| names.iter().any(|n| same_name(n, t)))
                    }
                    Expr::Name { name, .. } => names.iter().any(|n| same_name(n, name)),
                    _ => false,
                };
            });
        }
        found
    };
    wb.defined_names.iter().any(|n| reads(&n.formula))
        || (wb.sheets.iter().enumerate()).any(|(i, s)| {
            s.cells.iter().any(|(&(r, c), cell)| {
                let leaves = i == clip.sheet && clip.range.contains(CellRef::new(r, c));
                !leaves && cell.formula.as_ref().is_some_and(|f| reads(&f.text))
            })
        })
}

/// A name no sheet has.
fn free_name(wb: &Workbook) -> String {
    (0..=usize::MAX)
        .map(|n| format!("[0]{n}"))
        .find(|n| wb.sheet(n).is_none())
        .unwrap_or_default()
}

/// The workbooks of the block as links of this one, made when they are used.
struct Linker<'a> {
    books: &'a [LinkedBook],
    numbers: Vec<Option<usize>>,
}

impl Linker<'_> {
    /// Sheet `name` of the source as this workbook names it.
    fn sheet(&mut self, wb: &mut Workbook, name: &str) -> Option<String> {
        let (n, sheet) = book_of(name)?;
        let book = self.books.get(n)?;
        let known = book.sheets.iter().find(|s| same_name(&s.name, sheet))?;
        if known.partial || book.target.is_empty() {
            return None;
        }
        let number = if let Some(k) = self.numbers[n] {
            k
        } else {
            let whole = book.sheets.iter().filter(|s| !s.partial);
            let link = ExternalLink {
                target: book.target.clone(),
                sheets: whole.clone().map(|s| s.name.clone()).collect(),
                cells: whole.map(|s| s.cells.clone()).collect(),
                ..ExternalLink::default()
            };
            bo_xlsx::extlink::add(wb, link) + 1
        };
        self.numbers[n] = Some(number);
        Some(format!("[{number}]{}", known.name))
    }
}

/// The workbook charts copied alone are of, for another workbook: they go on reading its cells
/// as a link (§18.14.7 `externalBook`), as charts copied with their cells do.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ChartSource {
    links: Vec<LinkedBook>,
}

impl ChartSource {
    /// Of `objects` of the sheet `own` of `wb`, a file called `name`; `None` without charts.
    pub(super) fn of(
        wb: &Workbook,
        own: &str,
        name: &str,
        objects: &[Copied],
    ) -> Option<ChartSource> {
        let texts: Vec<String> = objects.iter().flat_map(Copied::refs).cloned().collect();
        if texts.is_empty() {
            return None;
        }
        let mut links = Books(wb).linked(&texts, own);
        links[0].target = target_of(name);
        Some(ChartSource { links })
    }

    /// The references of `charts`, now in `wb`, become links; one that cannot be a link goes,
    /// and the chart shows the values it brought instead of cells that happen to be there.
    pub(super) fn relink(&self, wb: &mut Workbook, charts: &mut [Chart]) {
        let mut linker = Linker {
            books: &self.links,
            numbers: vec![None; self.links.len()],
        };
        for c in charts {
            for s in c.plots.iter_mut().flat_map(|p| &mut p.series) {
                for r in [&mut s.name_ref, &mut s.cat_ref, &mut s.val_ref] {
                    *r = (r.take()).and_then(|t| relink(&t, &mut |s| linker.sheet(wb, s)));
                }
            }
            c.dirty = true;
        }
    }
}

/// The names the formulas of `ws` use, and those these use; of sheet `sheet` alone: with a
/// `local_sheet` of 0.
fn used_names(wb: &Workbook, sheet: usize, ws: &Worksheet) -> Vec<DefinedName> {
    let mut out: Vec<DefinedName> = Vec::new();
    if wb.defined_names.is_empty() {
        return out;
    }
    let texts = ws.cells.values().filter_map(|c| c.formula.as_ref());
    let mut open: Vec<String> = texts.flat_map(|f| names_in(&f.text)).collect();
    while let Some(name) = open.pop() {
        if out.len() >= MAX_NAMES || out.iter().any(|n| same_name(&n.name, &name)) {
            continue;
        }
        let of = |local: Option<u32>| {
            let same = |n: &&DefinedName| n.local_sheet == local && same_name(&n.name, &name);
            wb.defined_names.iter().find(same)
        };
        let own = u32::try_from(sheet).ok().and_then(|s| of(Some(s)));
        let Some(n) = own.or_else(|| of(None)) else {
            continue;
        };
        open.extend(names_in(&n.formula));
        out.push(DefinedName {
            name: n.name.clone(),
            formula: n.formula.clone(),
            local_sheet: own.map(|_| 0),
            ..DefinedName::default()
        });
    }
    out
}

/// The workbooks a block reads, its objects, and the name of cut cells.
type Rest = (Vec<LinkedBook>, Vec<Copied>, Option<String>);

/// The cells of `range` as copied from a workbook with them only.
fn clip_of(book: Workbook, range: CellRange, rest: Rest) -> Option<Clip> {
    let ws = book.sheets.first()?;
    let cells: Vec<_> = (ws
        .cells
        .range((range.first.row, 0)..=(range.last.row, u32::MAX)))
    .filter(|((_, c), _)| (range.first.col..=range.last.col).contains(c))
    .map(|(&(r, c), cell)| (r - range.first.row, c - range.first.col, cell.clone()))
    .collect();
    if cells.len() > MAX_READ_CELLS {
        return None;
    }
    let inside = |r: &CellRange| range.contains(r.first) && range.contains(r.last);
    let at = |c: CellRef| CellRef::new(c.row - range.first.row, c.col - range.first.col);
    Some(Clip {
        sheet: usize::MAX,
        range,
        cells,
        cut: rest.2.is_some(),
        merges: (ws.merges.iter().filter(|m| inside(m)))
            .map(|m| CellRange::new(at(m.first), at(m.last)))
            .collect(),
        notes: (ws.comments.iter().filter(|n| range.contains(n.cell)))
            .cloned()
            .collect(),
        lines: Lines::of(ws, &range),
        foreign: Some(Arc::new(Foreign {
            book,
            links: rest.0,
            objects: rest.1,
            cut: rest.2,
        })),
        parts: Vec::new(),
        areas: false,
    })
}

fn from_data(text: &str) -> Result<Option<Clip>> {
    let not = || bad("not copied cells");
    if text.len() > MAX_READ {
        return Err(not());
    }
    let data: Data = serde_json::from_str(text).map_err(|_| not())?;
    let [r0, c0, r1, c1] = data.range;
    if data.v != VERSION || r0 > r1 || c0 > c1 || r1 >= MAX_ROWS || c1 >= MAX_COLS {
        return Err(not());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(&data.book)
        .map_err(|_| not())?;
    let mut book = bo_xlsx::read_xlsx(&bytes).map_err(|_| not())?;
    book.sheets.truncate(1);
    book.defined_names.truncate(MAX_NAMES);
    let mut links = data.links;
    let mut left = MAX_LINKED;
    for sheet in links.iter_mut().flat_map(|b| &mut b.sheets) {
        sheet.cells.retain(|(r, c, v)| {
            let long = matches!(v, CellValue::Text(t) if t.len() > 4 * MAX_TEXT);
            *r < MAX_ROWS && *c < MAX_COLS && !long
        });
        sheet.partial |= sheet.cells.len() > left;
        sheet.cells.truncate(left);
        left -= sheet.cells.len();
    }
    let mut objects = data.objects;
    objects.truncate(MAX_OBJECTS);
    objects.retain(Copied::placed);
    let range = CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1));
    // Without the cells they read beside them they can only be copied.
    let own = book.sheets.first().map_or("", |s| s.name.as_str());
    let whole = links.first().is_some_and(|b| {
        let known = |s: &LinkedSheet| !s.partial && same_name(&s.name, own);
        !b.target.is_empty() && b.sheets.iter().any(known)
    });
    let cut = data.cut.filter(|c| whole && c.len() <= MAX_TOKEN);
    clip_of(book, range, (links, objects, cut))
        .map(Some)
        .ok_or_else(not)
}

/// The first sheet of a workbook as XML, as another spreadsheet copies it: what its formulas
/// read on other sheets is not there, those keep their values.
fn from_xml(text: &str) -> Result<Option<Clip>> {
    let not = || bad("not copied cells");
    if text.len() > MAX_READ {
        return Err(not());
    }
    let xml = text.trim_end_matches('\0');
    let mut book = bo_xlsx::xml2003::read_xml_spreadsheet(xml.as_bytes()).map_err(|_| not())?;
    book.sheets.truncate(1);
    book.defined_names.clear();
    Ok(all_of(book))
}

/// The used cells of the only sheet of `book`, from its corner.
fn all_of(book: Workbook) -> Option<Clip> {
    let ws = book.sheets.first()?;
    let mut last = ws.used_range()?.last;
    for m in &ws.merges {
        last = CellRef::new(last.row.max(m.last.row), last.col.max(m.last.col));
    }
    let range = CellRange::new(CellRef::new(0, 0), last);
    clip_of(book, range, (Vec::new(), Vec::new(), None))
}

/// The first table of an HTML page; `None` without one (its text is pasted then).
fn from_html(
    text: &str,
    locale: &Locale,
    date1904: bool,
    now: Option<f64>,
) -> Result<Option<Clip>> {
    if text.len() > MAX_READ {
        return Err(bad("not copied cells"));
    }
    let Some(mut book) = bo_html::sheet::read_table_html(text) else {
        return Ok(None);
    };
    let (sheets, styles) = (&mut book.sheets, &mut book.styles);
    for cell in sheets.iter_mut().flat_map(|s| s.cells.values_mut()) {
        // A formula is written for cells this one does not have.
        cell.formula = None;
        let CellValue::Text(text) = &cell.value else {
            continue;
        };
        if text.starts_with(['=', '\'']) {
            continue;
        }
        // Numbers and dates as people here write them, as when text is pasted.
        let (typed, fmt) = super::input_to_cell_typed(text, Some(cell), locale, date1904, now);
        if let Some(typed) = typed {
            cell.value = typed.value;
        }
        if let Some(f) = fmt {
            cell.style = super::date_style(styles, cell.style, &f, locale);
        }
    }
    Ok(all_of(book))
}
