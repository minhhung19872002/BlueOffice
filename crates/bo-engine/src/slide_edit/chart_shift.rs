//! Rows and columns put into the middle of the grid of Edit Data, or taken out of it: the same
//! happens in the sheet the chart reads, so that the cells below and beside move and the formulas
//! follow them (ECMA-376 Part 1, §18.17.2.3), as when it is done in the spreadsheet itself.

use super::{data_of, layout, lines, matched, Layout};
use crate::slide_edit::chart::ChartData;
use crate::SheetEngine;
use bo_model::sheet::{CellRange, CellRef, CellValue, Chart, ChartKind, Workbook, Worksheet};
use bo_sheet::calc::FormulaAdjuster;
use bo_sheet::cells::{abs_ref, resolve_ref};
use serde::{Deserialize, Serialize};

/// Where the rows and columns of a new grid were in the grid it was typed into.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GridFrom {
    /// For each category its old row; `None` = it is new.
    pub rows: Vec<Option<usize>>,
    /// For each series its old column.
    pub cols: Vec<Option<usize>>,
    /// The grid as it was shown: only what differs from it was typed.
    #[serde(default)]
    pub was: Option<ChartData>,
}

/// Which old row and column each new one is.
pub(super) struct Moves {
    pub rows: Vec<Option<usize>>,
    pub cols: Vec<Option<usize>>,
}

/// The old lines in their order, each once.
fn ordered(v: &[Option<usize>], n0: usize) -> bool {
    let old: Vec<usize> = v.iter().flatten().copied().collect();
    old.windows(2).all(|w| w[0] < w[1]) && old.last().is_none_or(|l| *l < n0)
}

/// What became of the rows and columns of `old`, told by `from` or by what is still the same.
pub(super) fn moves(old: &Chart, d: &ChartData, order: &[usize], from: Option<&GridFrom>) -> Moves {
    let was = lines(old);
    let before = data_of(old).categories;
    let (n0, n) = (before.len(), d.categories.len());
    if let Some(f) = from.filter(|f| f.rows.len() == n && ordered(&f.rows, n0)) {
        let cols = (0..d.series.len())
            .map(|k| order.get(k).copied().filter(|i| *i < was.len()))
            .collect();
        return Moves {
            rows: f.rows.clone(),
            cols,
        };
    }
    let cols = matched(&was, d, order);
    let same = |i: usize, k: usize| {
        before[i] == d.categories[k]
            && cols.iter().zip(&d.series).all(|(from, s)| {
                from.is_none_or(|j| {
                    was[j].values.get(i).copied().flatten() == s.values.get(k).copied().flatten()
                })
            })
    };
    let least = n.min(n0);
    let head = (0..least).take_while(|i| same(*i, *i)).count();
    let tail = (0..least - head)
        .take_while(|i| same(n0 - 1 - i, n - 1 - i))
        .count();
    let rows = if n != n0 && head + tail == least {
        let gap = |k: usize| (n > n0 && k < head + (n - n0)).then_some(());
        (0..n)
            .map(|k| match k {
                k if k < head => Some(k),
                k if gap(k).is_some() => None,
                k => (k + n0).checked_sub(n),
            })
            .collect()
    } else {
        (0..n).map(|k| Some(k).filter(|k| *k < n0)).collect()
    };
    Moves { rows, cols }
}

/// The chart and its cells after the rows and columns moved.
pub(super) struct Shifted {
    /// The chart as it was, with the references of its cells now; new rows are empty.
    pub old: Chart,
    /// The place of each new series between others.
    pub places: Vec<Option<u32>>,
    /// The sheet was changed.
    pub moved: bool,
}

/// `old` with what was shown in the grid when it was typed into.
fn shown(old: &Chart, from: Option<&GridFrom>) -> ChartData {
    let d = data_of(old);
    from.and_then(|f| f.was.as_ref())
        .filter(|w| w.series.len() == d.series.len() && w.categories.len() == d.categories.len())
        .cloned()
        .unwrap_or(d)
}

/// `c` showing the grid `d` (sizes of bubbles are columns of their own).
fn showing(c: &mut Chart, d: &ChartData) {
    let mut cols = d.series.iter();
    for p in &mut c.plots {
        for s in &mut p.series {
            let Some(col) = cols.next() else { return };
            if s.name.as_deref().unwrap_or_default() != col.name {
                s.name = Some(col.name.clone());
            }
            s.values.clone_from(&col.values);
            s.categories.clone_from(&d.categories);
            if p.kind == ChartKind::Bubble {
                let Some(col) = cols.next() else { return };
                s.sizes.clone_from(&col.values);
            }
        }
    }
}

/// The references of `c` to cells of `sheet`, changed by `f`.
fn relocate(c: &mut Chart, wb: &Workbook, sheet: usize, f: impl Fn(CellRange) -> CellRange) {
    let Some(ws) = wb.sheets.get(sheet) else {
        return;
    };
    for s in c.plots.iter_mut().flat_map(|p| &mut p.series) {
        for r in [
            &mut s.name_ref,
            &mut s.cat_ref,
            &mut s.val_ref,
            &mut s.size_ref,
        ] {
            let Some((at, was)) = r.as_deref().and_then(|t| resolve_ref(wb, 0, t)) else {
                continue;
            };
            let now = f(was);
            if at == sheet && now != was {
                *r = Some(abs_ref(&ws.name, now));
            }
        }
    }
}

fn filled(ws: &Worksheet, row: u32, col: u32) -> bool {
    ws.cell(row, col)
        .is_some_and(|c| c.formula.is_some() || c.value != CellValue::Empty)
}

/// Columns (rows, for a grid lying across) that belong to the grid at `l`: its own, those of its
/// table, and those beside it without a gap.
fn band(ws: &Worksheet, l: &Layout, majors: &[u32], n0: u32) -> (u32, u32) {
    let (from, to) = (l.start.saturating_sub(1), l.start + n0 - 1);
    let mut lo = majors.iter().copied().min().unwrap_or_default();
    let mut hi = majors.iter().copied().max().unwrap_or_default();
    for t in ws.tables.iter().filter(|_| l.down) {
        let r = t.range;
        if r.first.row <= to && r.last.row >= from && r.first.col <= hi && r.last.col >= lo {
            (lo, hi) = (lo.min(r.first.col), hi.max(r.last.col));
        }
    }
    let used = |major: u32| {
        (from..=to).any(|m| {
            let (r, c) = if l.down { (m, major) } else { (major, m) };
            filled(ws, r, c)
        })
    };
    while lo > 0 && used(lo - 1) {
        lo -= 1;
    }
    while used(hi + 1) {
        hi += 1;
    }
    (lo, hi)
}

/// Lines `at..at + count` taken out: whole, or only the cells of the grid where there are others
/// on them that it has nothing to do with.
fn take_out(e: &mut SheetEngine, l: &Layout, at: u32, count: u32, band: (u32, u32)) -> Option<()> {
    let ws = e.workbook()?.sheets.get(l.sheet)?;
    let others = ws.cells.iter().any(|(&(r, c), cell)| {
        let (minor, major) = if l.down { (r, c) } else { (c, r) };
        (at..at + count).contains(&minor)
            && !(band.0..=band.1).contains(&major)
            && (cell.formula.is_some() || cell.value != CellValue::Empty)
    });
    if !others {
        return e.structural(l.sheet, l.down, at, count, true).ok();
    }
    let (first, last) = ((at, band.0), (at + count - 1, band.1));
    let turn = |(minor, major): (u32, u32)| {
        if l.down {
            (minor, major)
        } else {
            (major, minor)
        }
    };
    let ((r0, c0), (r1, c1)) = (turn(first), turn(last));
    let cmd = serde_json::json!({
        "cmd": "shiftCells", "sheet": l.sheet, "down": l.down, "insert": false,
        "range": { "r0": r0, "c0": c0, "r1": r1, "c1": c1 },
    });
    e.exec_json(&cmd.to_string()).ok().map(|_| ())
}

/// Runs of new lines with others after them: where each begins and how many it has.
fn gaps(v: &[Option<usize>]) -> Vec<(usize, usize)> {
    let end = v.iter().rposition(Option::is_some).unwrap_or(0);
    let mut out: Vec<(usize, usize)> = Vec::new();
    for k in (0..end).filter(|k| v[*k].is_none()) {
        match out.last_mut() {
            Some((at, n)) if *at + *n == k => *n += 1,
            _ => out.push((k, 1)),
        }
    }
    out
}

/// The formulas of the calculated columns of a table (§18.5.1.1 calculatedColumnFormula) in the
/// new rows `new` of it; the grid leaves these cells empty.
fn calculated(
    ws: &Worksheet,
    l: &Layout,
    m: &Moves,
    d: &ChartData,
    majors: &[u32],
) -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    let row = |k: usize| l.start + u32::try_from(k).unwrap_or(u32::MAX);
    let tables = (ws.tables.iter())
        .filter(|t| l.down && (t.range.first.row..=t.range.last.row).contains(&l.start));
    for t in tables {
        for (col, c) in (t.range.first.col..).zip(&t.columns) {
            if c.calculated_formula.is_none() {
                continue;
            }
            let typed = |k: usize| {
                m.cols.iter().zip(&d.series).any(|(from, s)| {
                    from.is_some_and(|j| majors.get(j) == Some(&col))
                        && s.values.get(k).copied().flatten().is_some()
                })
            };
            let Some((k0, f)) = (m.rows.iter().enumerate())
                .filter(|(_, r)| r.is_some())
                .find_map(|(k, _)| Some((k, &ws.cell(row(k), col)?.formula.as_ref()?.text)))
            else {
                continue;
            };
            for (at, n) in gaps(&m.rows) {
                for k in (at..at + n).filter(|k| !typed(*k)) {
                    let by = i64::from(row(k)) - i64::from(row(k0));
                    let text = bo_sheet::formula::BoFormula::default()
                        .translate(f, by, 0)
                        .unwrap_or_else(|| f.clone());
                    out.push((row(k), col, format!("={text}")));
                }
            }
        }
    }
    out
}

/// Moves the cells of the sheet as the rows and columns of the grid moved. `None`: they cannot;
/// the workbook may be half changed.
pub(super) fn apply(
    e: &mut SheetEngine,
    old: &Chart,
    d: &ChartData,
    m: &Moves,
    from: Option<&GridFrom>,
) -> Option<Shifted> {
    let base = shown(old, from);
    let mut out = Shifted {
        old: old.clone(),
        places: vec![None; d.series.len()],
        moved: false,
    };
    let last = m.rows.iter().flatten().max().copied();
    let gone: Vec<usize> = (0..last.unwrap_or(0))
        .filter(|i| !m.rows.contains(&Some(*i)))
        .collect();
    let (rows, cols) = (gaps(&m.rows), gaps(&m.cols));
    if (rows.is_empty() && gone.is_empty() && cols.is_empty())
        || !ordered(&m.rows, base.categories.len())
    {
        showing(&mut out.old, &base);
        return Some(out);
    }
    let n0 = base.categories.len();
    let was = lines(old);
    let l = layout(e.workbook()?, &was, n0)?;
    if l.spans.iter().any(|s| s.start != l.start) {
        return None;
    }
    let mut majors: Vec<u32> = l.spans.iter().map(|s| s.major).collect();
    // Labels move with the values only when they are on the same lines.
    let mut all = majors.clone();
    for f in was.iter().filter_map(|x| x.cat_ref.as_deref()) {
        let (s, r) = resolve_ref(e.workbook()?, 0, f)?;
        let (a, b) = if l.down {
            (r.first, r.last)
        } else {
            (turned(r.first), turned(r.last))
        };
        if s != l.sheet || a.row != l.start || usize::try_from(b.row - a.row + 1) != Ok(n0) {
            return None;
        }
        all.extend([a.col, b.col]);
    }
    let int = |i: usize| u32::try_from(i).ok();
    let belt = band(e.workbook()?.sheets.get(l.sheet)?, &l, &all, int(n0)?);
    for i in gone.iter().rev() {
        take_out(e, &l, l.start + int(*i)?, 1, belt)?;
    }
    for (at, n) in &rows {
        e.structural(l.sheet, l.down, l.start + int(*at)?, int(*n)?, false)
            .ok()?;
    }
    // The grid as it is before anything is typed: its rows, new ones empty, then those that go.
    let end = m
        .rows
        .iter()
        .rposition(Option::is_some)
        .map_or(0, |k| k + 1);
    let left = last.map_or(0, |i| i + 1)..n0;
    let source: Vec<Option<usize>> = (m.rows[..end].iter().copied())
        .chain(left.map(Some))
        .collect();
    let mut now = base.clone();
    now.categories = (source.iter())
        .map(|i| i.map_or_else(String::new, |i| base.categories[i].clone()))
        .collect();
    for (s, b) in now.series.iter_mut().zip(&base.series) {
        s.values = (source.iter())
            .map(|i| i.and_then(|i| b.values.get(i).copied().flatten()))
            .collect();
    }
    let (start, stop) = (l.start, l.start + int(source.len())? - 1);
    let wb = e.workbook()?;
    relocate(&mut out.old, wb, l.sheet, |r| {
        let (a, b) = if l.down {
            (r.first, r.last)
        } else {
            (turned(r.first), turned(r.last))
        };
        // A name stands before the values.
        if a.row != start {
            return r;
        }
        let (a, b) = (CellRef::new(start, a.col), CellRef::new(stop, b.col));
        if l.down {
            CellRange::new(a, b)
        } else {
            CellRange::new(turned(a), turned(b))
        }
    });
    // New series in front of the one after them.
    for (at, n) in &cols {
        let next = m.cols[at + n]?;
        let major = *majors.get(next)?;
        let count = int(*n)?;
        e.structural(l.sheet, !l.down, major, count, false).ok()?;
        let beyond = |c: u32| if c >= major { c + count } else { c };
        for c in majors.iter_mut().chain(out.places.iter_mut().flatten()) {
            *c = beyond(*c);
        }
        relocate(&mut out.old, e.workbook()?, l.sheet, |r| {
            let f = |c: CellRef| {
                if l.down {
                    CellRef::new(c.row, beyond(c.col))
                } else {
                    CellRef::new(beyond(c.row), c.col)
                }
            };
            CellRange::new(f(r.first), f(r.last))
        });
        for (k, major) in (*at..at + n).zip(major..) {
            out.places[k] = Some(major);
        }
    }
    let formulas = calculated(e.workbook()?.sheets.get(l.sheet)?, &l, m, d, &majors);
    if !formulas.is_empty() {
        e.set_inputs(l.sheet, &formulas).ok()?;
    }
    showing(&mut out.old, &now);
    out.moved = true;
    Some(out)
}

/// Row and column of a cell exchanged.
fn turned(c: CellRef) -> CellRef {
    CellRef::new(c.col, c.row)
}
