//! Replacing the rows of a table that an outside source fills (a Get & Transform query,
//! SHEET-PQ-001) without losing what people added to it.
//!
//! * the columns the source filled last time are recognized by name, or by column id
//!   (ECMA-376 Part 1, §18.5.1.3 `tableColumn/@id`) and content when their header was
//!   renamed; every other column belongs to the user and stays;
//! * a value typed next to a row follows that row: rows are matched by the values of all
//!   source columns, then by the first column that identifies the rows;
//! * calculated columns (§18.5.1.1 `calculatedColumnFormula`) fill the new rows, other
//!   formulas move with their row, and references into the table follow its columns;
//! * cells right of or below the table make room instead of being overwritten;
//! * notes, comments, links, conditional formats, data validations and sparklines of the
//!   table follow its rows and columns ([`follow`]).

mod follow;

use crate::calc::FormulaAdjuster;
use crate::table::{data_rows, has_header, has_totals, rewrite_formulas, unique_name};
use bo_formula::{format, offset_relative, parse, CellAddr, ErrorKind, Expr, RefKind, Reference};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, Formula, FormulaKind, Table, TableColumn, Workbook,
    Worksheet, MAX_COLS, MAX_ROWS,
};
use std::collections::{HashMap, HashSet, VecDeque};

/// A column the source filled.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceColumn {
    /// Name in the source's result.
    pub name: String,
    /// `tableColumn/@id` of the column it was written to.
    pub id: u32,
    /// Digest of the values written ([`digest`]).
    pub digest: String,
}

/// The new contents.
pub struct NewRows<'a> {
    /// Column names of the result (unique).
    pub columns: &'a [String],
    /// Number of rows.
    pub rows: usize,
    /// The cell of a row and column (`None`: empty).
    pub cell: &'a dyn Fn(usize, usize) -> Option<Cell>,
}

/// What a reload did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reloaded {
    /// The source columns as now written, to pass to the next reload.
    pub columns: Vec<SourceColumn>,
    /// Typed values of the user's columns, notes and comments that went away with their rows.
    pub lost: usize,
}

/// Comparable content of a cell value.
fn content(v: &CellValue) -> String {
    match v {
        CellValue::Empty => String::new(),
        CellValue::Number(n) => format!("n{n}"),
        CellValue::Bool(b) => format!("b{b}"),
        CellValue::Error(e) => format!("e{}", e.as_str()),
        other => match other.as_text() {
            Some(s) if !s.is_empty() => format!("t{s}"),
            _ => String::new(),
        },
    }
}

fn content_at(ws: &Worksheet, row: u32, col: u32) -> String {
    ws.cells
        .get(&(row, col))
        .map_or_else(String::new, |c| content(&c.value))
}

/// FNV-1a digest of the data cells `r0..=r1` of a column.
fn digest(ws: &Worksheet, col: u32, r0: u32, r1: u32) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |b: u8| h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    for r in r0..=r1 {
        content_at(ws, r, col).bytes().for_each(&mut eat);
        eat(0);
    }
    format!("{h:016x}")
}

/// The source columns of table (`sheet`, `ti`), whose first `names.len()` columns were just
/// written under `names`.
#[must_use]
pub fn source_columns(
    wb: &Workbook,
    sheet: usize,
    ti: usize,
    names: &[String],
) -> Vec<SourceColumn> {
    let ws = &wb.sheets[sheet];
    let t = &ws.tables[ti];
    let (a, b) = data_rows(t).unwrap_or((1, 0));
    names
        .iter()
        .zip(&t.columns)
        .enumerate()
        .map(|(k, (n, c))| SourceColumn {
            name: n.clone(),
            id: c.id,
            digest: digest(ws, t.range.first.col + k as u32, a, b),
        })
        .collect()
}

/// Which source column each table column holds (`None`: the user's).
fn origins(
    ws: &Worksheet,
    t: &Table,
    known: &[SourceColumn],
    now: &[String],
) -> Vec<Option<String>> {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    let (a, b) = data_rows(t).unwrap_or((1, 0));
    // A file written before the columns were recorded: the names of the result decide.
    if known.is_empty() {
        return (t.columns.iter())
            .map(|c| now.iter().find(|n| same(n, &c.name)).cloned())
            .collect();
    }
    let mut out: Vec<Option<String>> = vec![None; t.columns.len()];
    let mut free: Vec<&SourceColumn> = known.iter().collect();
    let mut assign = |hit: &dyn Fn(usize, &TableColumn, &SourceColumn) -> bool| {
        for (i, c) in t.columns.iter().enumerate() {
            if out[i].is_none() {
                if let Some(p) = free.iter().position(|k| hit(i, c, k)) {
                    out[i] = Some(free.remove(p).name.clone());
                }
            }
        }
    };
    assign(&|_, c, k| k.id == c.id && same(&k.name, &c.name));
    // A renamed header: the same column id, still holding what was written.
    assign(&|i, c, k| k.id == c.id && k.digest == digest(ws, t.range.first.col + i as u32, a, b));
    assign(&|_, c, k| same(&k.name, &c.name));
    out
}

/// A column of the new layout.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Column of the result.
    Source(usize),
    /// Column of the old table that belongs to the user.
    User(usize),
}

/// The result's columns in their order; a user column stays after the source column it
/// followed, and those at the end of the table stay at its end.
fn layout(from: &[Option<String>], now: &[String]) -> Vec<Slot> {
    let place = |name: &String| {
        now.iter()
            .position(|n| n.to_lowercase() == name.to_lowercase())
    };
    let last_source = from
        .iter()
        .rposition(|o| o.as_ref().and_then(place).is_some());
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); now.len() + 1];
    let mut tail = Vec::new();
    let mut anchor = 0;
    for (k, o) in from.iter().enumerate() {
        match o {
            Some(name) => anchor = place(name).map_or(anchor, |p| p + 1),
            None if last_source.is_none_or(|l| k > l) => tail.push(k),
            None => after[anchor].push(k),
        }
    }
    let mut out: Vec<Slot> = after[0].iter().map(|&k| Slot::User(k)).collect();
    for q in 0..now.len() {
        out.push(Slot::Source(q));
        out.extend(after[q + 1].iter().map(|&k| Slot::User(k)));
    }
    out.extend(tail.into_iter().map(Slot::User));
    out
}

/// The old row of every new row. `shared`: old column index and result column.
fn match_rows(
    ws: &Worksheet,
    t: &Table,
    new: &NewRows<'_>,
    shared: &[(usize, usize)],
) -> Vec<Option<u32>> {
    let mut out = vec![None; new.rows];
    let Some((a, b)) = data_rows(t).filter(|_| !shared.is_empty()) else {
        return out;
    };
    let old_col = |k: usize| t.range.first.col + k as u32;
    let new_text =
        |r: usize, q: usize| (new.cell)(r, q).map_or_else(String::new, |c| content(&c.value));
    // Rows whose every source value is unchanged; repeated rows pair up in order.
    let mut whole: HashMap<Vec<String>, VecDeque<u32>> = HashMap::new();
    for r in a..=b {
        let key = shared
            .iter()
            .map(|&(k, _)| content_at(ws, r, old_col(k)))
            .collect();
        whole.entry(key).or_default().push_back(r);
    }
    let mut used = HashSet::new();
    for (r, slot) in out.iter_mut().enumerate() {
        let key: Vec<String> = shared.iter().map(|&(_, q)| new_text(r, q)).collect();
        *slot = whole.get_mut(&key).and_then(VecDeque::pop_front);
        used.extend(*slot);
    }
    if out.iter().all(Option::is_some) {
        return out;
    }
    // The others by the first column with a different value in every row, before and now.
    for &(k, q) in shared {
        let mut old: HashMap<String, u32> = HashMap::new();
        let mut seen = HashSet::new();
        let distinct = (a..=b).all(|r| {
            let v = content_at(ws, r, old_col(k));
            !v.is_empty() && old.insert(v, r).is_none()
        }) && (0..new.rows).all(|r| {
            let v = new_text(r, q);
            !v.is_empty() && seen.insert(v)
        });
        // A column with nothing in common identifies nothing.
        if !distinct || !old.keys().any(|v| seen.contains(v)) {
            continue;
        }
        for (r, slot) in out.iter_mut().enumerate().filter(|(_, s)| s.is_none()) {
            *slot = old
                .get(&new_text(r, q))
                .copied()
                .filter(|o| used.insert(*o));
        }
        break;
    }
    out
}

/// Give followers of shared formulas (§18.3.1.40) their own text.
fn unshare(ws: &mut Worksheet) {
    let mut masters: HashMap<u32, (u32, u32, Expr)> = HashMap::new();
    for (&(r, c), cell) in &ws.cells {
        if let Some(Formula {
            kind: FormulaKind::Shared { index, .. },
            text,
            ..
        }) = cell.formula.as_deref()
        {
            if let (false, Ok(e)) = (text.is_empty(), parse(text)) {
                masters.entry(*index).or_insert((r, c, e));
            }
        }
    }
    if masters.is_empty() {
        return;
    }
    for (&(r, c), cell) in &mut ws.cells {
        let Some(f) = &mut cell.formula else { continue };
        let FormulaKind::Shared { index, .. } = f.kind else {
            continue;
        };
        if f.text.is_empty() {
            let Some((mr, mc, e)) = masters.get(&index) else {
                continue;
            };
            let (dr, dc) = (i64::from(r) - i64::from(*mr), i64::from(c) - i64::from(*mc));
            f.text = format(&offset_relative(e, dr, dc));
        }
        f.kind = FormulaKind::Normal;
    }
}

/// Point references into `area` of sheet `sheet` at the new place of their columns
/// (`to`: by old column offset; `None`: gone).
fn move_columns(wb: &mut Workbook, sheet: usize, area: CellRange, to: &[Option<u32>]) {
    let name = wb.sheets[sheet].name.to_lowercase();
    let inside = |a: &CellAddr| {
        (area.first.row..=area.last.row).contains(&a.row)
            && (area.first.col..=area.last.col).contains(&a.col)
    };
    let place = |c: u32| to.get((c - area.first.col) as usize).copied().flatten();
    rewrite_formulas(wb, &mut |e, site| {
        let Expr::Ref(Reference { sheet: s, kind }) = e else {
            return e;
        };
        let here = match &s {
            None => site.sheet == Some(sheet),
            Some(s) => s.last.is_none() && s.first.to_lowercase() == name,
        };
        let kind = match kind {
            RefKind::Cell(a) if here && inside(&a) => {
                place(a.col).map(|col| RefKind::Cell(CellAddr { col, ..a }))
            }
            RefKind::Range(a, b) if here && inside(&a) && inside(&b) => {
                let cols = (a.col.min(b.col)..=a.col.max(b.col)).filter_map(place);
                let (lo, hi) = cols.fold((u32::MAX, 0), |(l, h), c| (l.min(c), h.max(c)));
                (lo <= hi).then_some(RefKind::Range(
                    CellAddr { col: lo, ..a },
                    CellAddr { col: hi, ..b },
                ))
            }
            other => Some(other),
        };
        kind.map_or(Expr::Error(ErrorKind::Ref), |kind| {
            Expr::Ref(Reference { sheet: s, kind })
        })
    });
}

fn crosses(a: &CellRange, b: &CellRange) -> bool {
    a.first.row <= b.last.row
        && b.first.row <= a.last.row
        && a.first.col <= b.last.col
        && b.first.col <= a.last.col
}

/// Move the cells of `area` out of the way (down or right) when some are filled.
fn make_room(
    wb: &mut Workbook,
    sheet: usize,
    ti: usize,
    area: CellRange,
    down: bool,
    adj: &dyn FormulaAdjuster,
) -> Result<(), String> {
    let ws = &wb.sheets[sheet];
    let filled = ws
        .cells
        .range((area.first.row, 0)..=(area.last.row, u32::MAX))
        .any(|(&(_, c), x)| {
            (area.first.col..=area.last.col).contains(&c)
                && (x.formula.is_some() || !matches!(x.value, CellValue::Empty))
        });
    if !filled {
        return Ok(());
    }
    // Everything further along moves too: other tables and reports cannot be cut in two.
    let mut path = area;
    if down {
        path.last.row = MAX_ROWS - 1;
    } else {
        path.last.col = MAX_COLS - 1;
    }
    let blocked = (ws.tables.iter().enumerate()).any(|(i, t)| i != ti && crosses(&t.range, &path))
        || ws.pivots.iter().any(|p| crosses(&p.location, &path))
        || (ws.merges.iter()).any(|m| {
            crosses(m, &path)
                && if down {
                    m.first.col < path.first.col || m.last.col > path.last.col
                } else {
                    m.first.row < path.first.row || m.last.row > path.last.row
                }
        });
    if blocked {
        return Err("the result does not fit: cells next to the table are in use".into());
    }
    crate::ops::shift_cells(wb, sheet, area, down, true, adj).map_err(|e| e.to_string())
}

/// Replace the source columns of the table at (`sheet`, `ti`) with `new`. `known`: the source
/// columns as the last load left them (empty: not recorded).
///
/// # Errors
/// The result has no columns, or does not fit on the sheet.
pub fn reload(
    wb: &mut Workbook,
    sheet: usize,
    ti: usize,
    new: &NewRows<'_>,
    known: &[SourceColumn],
    adj: &dyn FormulaAdjuster,
) -> Result<Reloaded, String> {
    if new.columns.is_empty() {
        return Err("the result has no columns".into());
    }
    let ws = wb.sheets.get(sheet).ok_or("no such sheet")?;
    let old = ws.tables.get(ti).ok_or("no such table")?.clone();
    let from = origins(ws, &old, known, new.columns);
    let slots = layout(&from, new.columns);
    let source_of = |q: usize| {
        from.iter().position(|o| {
            o.as_ref()
                .is_some_and(|n| n.to_lowercase() == new.columns[q].to_lowercase())
        })
    };

    // The new range, with room for it.
    let at = old.range.first;
    let header = u32::from(has_header(&old));
    let totals = u32::from(has_totals(&old));
    let rows = u32::try_from(new.rows.max(1)).map_err(|_| "too many rows")?;
    let last = CellRef::new(
        at.row.saturating_add(header + totals + rows - 1),
        at.col + slots.len() as u32 - 1,
    );
    if last.row >= MAX_ROWS || last.col >= MAX_COLS {
        return Err("the result does not fit on the sheet".into());
    }
    let range = CellRange::new(at, last);
    if (ws.tables.iter().enumerate()).any(|(k, x)| k != ti && crosses(&x.range, &range)) {
        return Err("the result would overlap a table".into());
    }
    if last.col > old.range.last.col {
        let bottom = last.row.max(old.range.last.row);
        let area = CellRange::new(
            CellRef::new(at.row, old.range.last.col + 1),
            CellRef::new(bottom, last.col),
        );
        make_room(wb, sheet, ti, area, false, adj)?;
    }
    if last.row > old.range.last.row {
        let area = CellRange::new(
            CellRef::new(old.range.last.row + 1, at.col),
            CellRef::new(last.row, last.col.max(old.range.last.col)),
        );
        make_room(wb, sheet, ti, area, true, adj)?;
    }

    // References follow the columns before anything moves.
    if wb.sheets[sheet]
        .cells
        .range((at.row, 0)..=(old.range.last.row, u32::MAX))
        .any(|(&(_, c), x)| {
            old.range.first.col <= c
                && c <= old.range.last.col
                && x.formula
                    .as_ref()
                    .is_some_and(|f| matches!(f.kind, FormulaKind::Shared { .. }))
        })
    {
        unshare(&mut wb.sheets[sheet]);
    }
    let to: Vec<Option<u32>> = (0..old.columns.len())
        .map(|k| {
            let p = slots.iter().position(|s| match *s {
                Slot::User(u) => u == k,
                Slot::Source(q) => source_of(q) == Some(k),
            })?;
            Some(at.col + p as u32)
        })
        .collect();
    if (to.iter().enumerate()).any(|(k, c)| *c != Some(at.col + k as u32)) {
        move_columns(wb, sheet, old.range, &to);
    }

    let shared: Vec<(usize, usize)> = (0..new.columns.len())
        .filter_map(|q| Some((source_of(q)?, q)))
        .collect();
    let ws = &mut wb.sheets[sheet];
    let has_user = slots.iter().any(|s| matches!(s, Slot::User(_)));
    let matched = if has_user || follow::any(ws, &old) {
        match_rows(ws, &old, new, &shared)
    } else {
        vec![None; new.rows]
    };

    // Lift the old cells out.
    let keys: Vec<(u32, u32)> = ws
        .cells
        .range((at.row, 0)..=(old.range.last.row, u32::MAX))
        .map(|(k, _)| *k)
        .filter(|&(_, c)| (old.range.first.col..=old.range.last.col).contains(&c))
        .collect();
    let mut lifted: HashMap<(u32, u32), Cell> = HashMap::with_capacity(keys.len());
    for k in keys {
        if let Some(c) = ws.cells.remove(&k) {
            lifted.insert(k, c);
        }
    }
    let old_first = at.row + header;
    // Columns after the move, with the formulas `move_columns` rewrote.
    let before = ws.tables[ti].columns.clone();
    let mut next_id = (before.iter().map(|c| c.id))
        .chain(known.iter().map(|k| k.id))
        .max()
        .unwrap_or(0)
        + 1;
    let mut columns: Vec<TableColumn> = Vec::with_capacity(slots.len());
    let mut written: Vec<SourceColumn> = Vec::new();
    let mut lost = 0;
    let kept: Vec<String> = slots
        .iter()
        .filter_map(|s| match *s {
            Slot::User(k) => Some(before[k].name.clone()),
            Slot::Source(_) => None,
        })
        .collect();
    for (p, slot) in slots.iter().enumerate() {
        let col = at.col + p as u32;
        let old_k = match *slot {
            Slot::User(k) => Some(k),
            Slot::Source(q) => source_of(q),
        };
        let old_col = old_k.map(|k| old.range.first.col + k as u32);
        let column = match *slot {
            Slot::User(k) => before[k].clone(),
            Slot::Source(q) => {
                let mut c = old_k.map_or_else(TableColumn::default, |k| before[k].clone());
                if c.id == 0 {
                    c.id = next_id;
                    next_id += 1;
                }
                // A renamed header keeps its name; another one follows the source's spelling.
                let renamed = !known.is_empty()
                    && old_k.is_some_and(|k| {
                        before[k].name.to_lowercase() != new.columns[q].to_lowercase()
                    });
                if !renamed {
                    c.name.clone_from(&new.columns[q]);
                }
                let taken: Vec<String> = (kept.iter().cloned())
                    .chain(columns.iter().map(|x| x.name.clone()))
                    .collect();
                c.name = unique_name(&c.name, &taken);
                c
            }
        };
        // The look of the first row goes for rows the table did not have.
        let look = old_col
            .and_then(|c| lifted.get(&(old_first, c)))
            .map_or(0, |c| c.style);
        if header > 0 {
            let style = old_col
                .and_then(|c| lifted.get(&(at.row, c)))
                .map_or(0, |c| c.style);
            let mut cell = Cell::new(CellValue::Text(column.name.clone()));
            cell.style = style;
            ws.cells.insert((at.row, col), cell);
        }
        match *slot {
            Slot::Source(q) => {
                for r in 0..new.rows {
                    if let Some(mut cell) = (new.cell)(r, q) {
                        if look != 0 {
                            cell.style = look;
                        }
                        ws.cells.insert((old_first + r as u32, col), cell);
                    }
                }
                written.push(SourceColumn {
                    name: new.columns[q].clone(),
                    id: column.id,
                    digest: String::new(),
                });
            }
            Slot::User(k) => {
                let base = column
                    .calculated_formula
                    .as_deref()
                    .and_then(|f| parse(f).ok());
                let from_col = old.range.first.col + k as u32;
                for (r, o) in matched.iter().enumerate() {
                    let row = old_first + r as u32;
                    if let Some(o) = o {
                        if let Some(cell) = lifted.remove(&(*o, from_col)) {
                            let cell = moved_cell(cell, i64::from(row) - i64::from(*o));
                            ws.cells.insert((row, col), cell);
                        }
                        continue;
                    }
                    let formula = base.as_ref().map(|e| {
                        format(&offset_relative(
                            e,
                            i64::from(row) - i64::from(old_first),
                            0,
                        ))
                    });
                    if formula.is_some() || look != 0 {
                        ws.cells.insert(
                            (row, col),
                            Cell {
                                formula: formula.as_deref().map(|f| Formula::normal(f).into()),
                                style: look,
                                ..Cell::default()
                            },
                        );
                    }
                }
                if let Some((a, b)) = data_rows(&old) {
                    lost += (a..=b)
                        .filter_map(|r| lifted.get(&(r, from_col)))
                        .filter(|c| c.formula.is_none() && !matches!(c.value, CellValue::Empty))
                        .count();
                }
            }
        }
        if totals > 0 {
            if let Some(cell) = old_col.and_then(|c| lifted.remove(&(old.range.last.row, c))) {
                ws.cells.insert((last.row, col), cell);
            }
        }
        columns.push(column);
    }
    let first = data_rows(&old).map_or(old_first, |(a, _)| a);
    lost += follow::follow(
        ws,
        &follow::Moves::new(&old, (first, last.row - totals), to, &matched),
    );
    let positions: HashMap<u32, u32> = (columns.iter().enumerate())
        .map(|(p, c)| (c.id, at.col + p as u32))
        .collect();
    for s in &mut written {
        if let Some(col) = positions.get(&s.id) {
            s.digest = digest(ws, *col, old_first, last.row - totals);
        }
    }
    let tab = &mut ws.tables[ti];
    tab.range = range;
    tab.columns = columns;
    if tab.auto_filter.is_some() {
        let af = CellRange::new(at, CellRef::new(last.row - totals, last.col));
        tab.auto_filter = Some(format!("<autoFilter ref=\"{af}\"/>"));
    }
    Ok(Reloaded {
        columns: written,
        lost,
    })
}

/// `cell` moved by `rows` rows; the relative references of its formula move along.
fn moved_cell(mut cell: Cell, rows: i64) -> Cell {
    if rows != 0 {
        if let Some(f) = &mut cell.formula {
            if let Ok(e) = parse(&f.text) {
                f.text = format(&offset_relative(&e, rows, 0));
            }
        }
    }
    cell
}
