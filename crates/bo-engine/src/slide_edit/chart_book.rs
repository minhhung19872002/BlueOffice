//! Edit Data of a chart on a slide: what changed in the grid goes into the cells its series refer
//! to (ECMA-376 Part 1, §21.2.2.215 tx, §21.2.2.24 cat, §21.2.2.224 val), as if it was typed into
//! the embedded workbook (§21.2.2.63 externalData). Formulas, formats, tables and the other sheets
//! stay; what depends on the cells is calculated again and shows in the chart.

use super::chart::{chart_xml, data_of, is_ex, put_part, ChartData, CT_XLSX};
use super::chart_source::book_of;
use super::ops::Tx;
use super::R;
use crate::SheetEngine;
use bo_model::sheet::{CellRange, CellRef, CellValue, Chart, ChartKind, ChartSeries, Workbook};
use bo_sheet::cells::{abs_ref, resolve_ref};
use bo_sheet::numfmt::Locale;
use std::collections::BTreeSet;

/// A column of the grid as the chart has it: the values of a series, or the sizes of its bubbles.
struct Line {
    name: String,
    name_ref: Option<String>,
    val_ref: Option<String>,
    cat_ref: Option<String>,
    values: Vec<Option<f64>>,
}

fn lines(c: &Chart) -> Vec<Line> {
    let mut out = Vec::new();
    for p in &c.plots {
        for s in &p.series {
            out.push(Line {
                name: s.name.clone().unwrap_or_default(),
                name_ref: s.name_ref.clone(),
                val_ref: s.val_ref.clone(),
                cat_ref: s.cat_ref.clone(),
                values: s.values.clone(),
            });
            if p.kind == ChartKind::Bubble {
                out.push(Line {
                    name: "Size".into(),
                    name_ref: None,
                    val_ref: s.size_ref.clone(),
                    cat_ref: None,
                    values: s.sizes.clone(),
                });
            }
        }
    }
    out
}

/// Which old column each new one is; `None` = it is new. A column taken out or put between
/// others leaves the rest where they are.
fn matched(old: &[Line], d: &ChartData, order: &[usize]) -> Vec<Option<usize>> {
    let same = |i: usize, k: usize| {
        let (o, n) = (&old[i], &d.series[k]);
        o.name == n.name && o.values.iter().zip(&n.values).all(|(a, b)| a == b)
    };
    let new = d.series.len();
    let straight = order.iter().take(new).enumerate().all(|(k, i)| k == *i);
    if straight && new != old.len() {
        let mut out = vec![None; new];
        let (mut i, mut k) = (0, 0);
        while i < old.len() && k < new {
            if same(i, k) {
                out[k] = Some(i);
                i += 1;
                k += 1;
            } else if new < old.len() {
                i += 1;
            } else {
                k += 1;
            }
        }
        if out.iter().flatten().count() == new.min(old.len()) {
            return out;
        }
    }
    (0..new)
        .map(|k| order.get(k).copied().filter(|i| *i < old.len()))
        .collect()
}

/// A line of cells: one row or one column of a sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    down: bool,
    /// The column of a line going down, the row of one going across.
    major: u32,
    start: u32,
}

impl Span {
    fn at(self, i: usize) -> (u32, u32) {
        let minor = self
            .start
            .saturating_add(u32::try_from(i).unwrap_or(u32::MAX));
        self.cell(minor)
    }

    fn cell(self, minor: u32) -> (u32, u32) {
        if self.down {
            (minor, self.major)
        } else {
            (self.major, minor)
        }
    }

    fn reference(self, sheet: &str, n: usize) -> String {
        let (a, b) = (self.at(0), self.at(n.saturating_sub(1)));
        abs_ref(
            sheet,
            CellRange::new(CellRef::new(a.0, a.1), CellRef::new(b.0, b.1)),
        )
    }
}

/// What to type and where the chart finds its data afterwards.
struct Plan {
    sheet: usize,
    cells: Vec<(u32, u32, String)>,
    /// Name and values of each column of the grid.
    refs: Vec<(Option<String>, String)>,
    /// Categories of each column of the grid.
    cats: Vec<Option<String>>,
}

/// The text as it is typed to be read as itself: `1-2` is no date, `=a` no formula.
fn typed(text: &str, was: Option<&CellValue>, name: bool) -> String {
    let number = text.trim().parse::<f64>().is_ok();
    // A date stands as a number in its cell: it stays one.
    let in_number = matches!(was, Some(CellValue::Number(_)));
    let read = text.starts_with(['=', '+', '-', '@', '\''])
        || text.chars().any(|c| c.is_ascii_digit())
        || text.eq_ignore_ascii_case("true")
        || text.eq_ignore_ascii_case("false");
    if read && (name || !(number || in_number)) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

/// `None`: the cells cannot take the grid (several rows of labels, references to other files, a
/// longer grid that would run over other cells).
#[allow(clippy::too_many_lines)]
fn plan(wb: &Workbook, old: &Chart, d: &ChartData, order: &[usize]) -> Option<Plan> {
    let was = lines(old);
    let before = data_of(old).categories;
    let (n0, n) = (before.len(), d.categories.len());
    let ranges: Vec<(usize, CellRange)> = was
        .iter()
        .map(|l| resolve_ref(wb, 0, l.val_ref.as_deref()?))
        .collect::<Option<_>>()?;
    let sheet = ranges.first()?.0;
    let down = !ranges.iter().any(|(_, r)| r.cols() > 1);
    let span = |r: &CellRange| {
        let (one, long) = if down {
            (r.cols(), r.rows())
        } else {
            (r.rows(), r.cols())
        };
        (one == 1 && usize::try_from(long) == Ok(n0)).then_some(Span {
            down,
            major: if down { r.first.col } else { r.first.row },
            start: if down { r.first.row } else { r.first.col },
        })
    };
    let spans: Vec<Span> = ranges
        .iter()
        .map(|(s, r)| span(r).filter(|_| *s == sheet))
        .collect::<Option<_>>()?;
    let ws = wb.sheets.get(sheet)?;
    let value = |(r, c): (u32, u32)| ws.cell(r, c).map(|c| &c.value);
    let free = |(r, c): (u32, u32)| {
        ws.cell(r, c)
            .is_none_or(|c| c.formula.is_none() && c.value == CellValue::Empty)
    };
    let one_cell = |f: &str| {
        let (s, r) = resolve_ref(wb, 0, f)?;
        (s == sheet && r.first == r.last).then_some((r.first.row, r.first.col))
    };

    let mut cells = Vec::new();
    let mut clear: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut kept: BTreeSet<(u32, u32)> = BTreeSet::new();

    // The categories: every line of labels that shows those of the grid.
    let changed = d.categories != before;
    let mut labels: Vec<(String, Span)> = Vec::new();
    if changed {
        for f in was.iter().filter_map(|l| l.cat_ref.as_deref()) {
            if labels.iter().any(|(g, _)| g == f) {
                continue;
            }
            let (s, r) = resolve_ref(wb, 0, f)?;
            labels.push((f.to_owned(), span(&r).filter(|_| s == sheet)?));
        }
        let numbered = (d.categories.iter().enumerate()).all(|(i, c)| *c == (i + 1).to_string());
        // X values of their own for each series cannot be told from one column.
        if labels.len() > 1 || (labels.is_empty() && !numbered) {
            return None;
        }
    }
    for (_, l) in &labels {
        for (i, c) in d.categories.iter().enumerate() {
            let at = l.at(i);
            if i >= n0 && !free(at) {
                return None;
            }
            if before.get(i) != Some(c) {
                cells.push((at.0, at.1, typed(c, value(at), false)));
            }
            kept.insert(at);
        }
        clear.extend((n..n0).map(|i| l.at(i)));
    }
    let resized = |f: &str| {
        labels
            .iter()
            .find(|(g, _)| g == f && n != n0)
            .map_or_else(|| f.to_owned(), |(_, l)| l.reference(&ws.name, n))
    };

    let map = matched(&was, d, order);
    let first = *spans.first()?;
    let name_at = was.first()?.name_ref.as_deref().and_then(one_cell);
    let name_minor = name_at
        .map(|(r, c)| if down { r } else { c })
        .or_else(|| first.start.checked_sub(1));
    let mut last = (spans.iter().chain(labels.iter().map(|(_, l)| l)))
        .map(|s| s.major)
        .max()?;
    let mut refs = Vec::new();
    let mut cats = Vec::new();
    for (s, from) in d.series.iter().zip(&map) {
        let (at, old, name_ref) = if let Some(i) = *from {
            let l = &was[i];
            if let (true, Some(f)) = (l.name != s.name, l.name_ref.as_deref()) {
                let c = one_cell(f)?;
                cells.push((c.0, c.1, typed(&s.name, value(c), true)));
            }
            let f = l.val_ref.clone().filter(|_| n == n0);
            cats.push(l.cat_ref.as_deref().map(resized));
            refs.push((
                l.name_ref.clone(),
                f.unwrap_or_else(|| spans[i].reference(&ws.name, n)),
            ));
            (spans[i], Some(l), l.name_ref.as_deref().and_then(one_cell))
        } else {
            // The next free line beside the data.
            let at = (last + 1..last + 200)
                .map(|major| Span { major, ..first })
                .find(|a| {
                    (0..n).all(|i| free(a.at(i))) && name_minor.is_none_or(|m| free(a.cell(m)))
                })?;
            last = at.major;
            let name = name_minor.map(|m| at.cell(m));
            if let Some(c) = name {
                cells.push((c.0, c.1, typed(&s.name, None, true)));
            }
            cats.push(was[0].cat_ref.as_deref().map(resized));
            refs.push((
                name.map(|(r, c)| {
                    abs_ref(
                        &ws.name,
                        CellRange::new(CellRef::new(r, c), CellRef::new(r, c)),
                    )
                }),
                at.reference(&ws.name, n),
            ));
            (at, None, name)
        };
        kept.extend(name_ref);
        for i in 0..n {
            let (cell, new) = (at.at(i), s.values.get(i).copied().flatten());
            if i >= n0 && !free(cell) {
                return None;
            }
            let had = old.and_then(|l| l.values.get(i).copied().flatten());
            if had != new {
                cells.push((
                    cell.0,
                    cell.1,
                    new.map_or_else(String::new, |v| v.to_string()),
                ));
            }
            kept.insert(cell);
        }
        clear.extend((n..n0).map(|i| at.at(i)));
    }
    // A series taken out of the grid is gone from the sheet too, unless a formula may need it; a
    // table keeps its header.
    let formulas = (wb.sheets.iter()).any(|s| s.cells.values().any(|c| c.formula.is_some()));
    let gone = |i: &usize| !formulas && !map.contains(&Some(*i));
    for (i, l) in was.iter().enumerate().filter(|(i, _)| gone(i)) {
        clear.extend((0..n0).map(|k| spans[i].at(k)));
        clear.extend(l.name_ref.as_deref().and_then(one_cell).filter(|(r, c)| {
            !(ws.tables.iter()).any(|t| {
                (t.range.first.row..=t.range.last.row).contains(r)
                    && (t.range.first.col..=t.range.last.col).contains(c)
            })
        }));
    }
    cells.extend(
        clear
            .difference(&kept)
            .filter(|c| !free(**c))
            .map(|c| (c.0, c.1, String::new())),
    );
    Some(Plan {
        sheet,
        cells,
        refs,
        cats,
    })
}

/// The grid on a sheet of its own, beside those the workbook has: nothing of them is lost.
fn own_sheet(e: &mut SheetEngine, d: &ChartData) -> crate::Result<Plan> {
    let taken: Vec<String> = (e.workbook().iter().flat_map(|w| &w.sheets))
        .map(|s| s.name.to_lowercase())
        .collect();
    // One more than there are sheets: one of them is free.
    let name = (1..=taken.len() + 1)
        .map(|n| format!("Data{n}"))
        .find(|n| !taken.contains(&n.to_lowercase()))
        .unwrap_or_default();
    let sheet = e.add_sheet(Some(&name))?;
    let line = |major| Span {
        down: true,
        major,
        start: 1,
    };
    let n = d.categories.len();
    let mut cells = Vec::new();
    for (i, c) in d.categories.iter().enumerate() {
        let at = line(0).at(i);
        cells.push((at.0, at.1, typed(c, None, false)));
    }
    let mut refs = Vec::new();
    for (l, s) in (1..).map(line).zip(&d.series) {
        let c = l.cell(0);
        cells.push((c.0, c.1, typed(&s.name, None, true)));
        for (i, v) in s.values.iter().enumerate() {
            if let Some(v) = v {
                let at = l.at(i);
                cells.push((at.0, at.1, v.to_string()));
            }
        }
        let head = Span { start: 0, ..l };
        refs.push((Some(head.reference(&name, 1)), l.reference(&name, n)));
    }
    let cats = vec![Some(line(0).reference(&name, n)); refs.len()];
    Ok(Plan {
        sheet,
        cells,
        refs,
        cats,
    })
}

/// The series of `c` with the references of `p` and what their cells show now.
fn refer(c: &mut Chart, p: &Plan, wb: &Workbook, old: &Chart, n: usize) {
    let locale = Locale::of_interface();
    let levels: Vec<_> = (old.plots.iter().flat_map(|p| &p.series))
        .filter(|s| !s.levels.is_empty())
        .map(|s| (s.cat_ref.clone(), s.levels.clone()))
        .collect();
    let read = |s: &ChartSeries| bo_sheet::chart::series_data(wb, p.sheet, s, &locale);
    let mut at = 0;
    for plot in &mut c.plots {
        for s in &mut plot.series {
            let Some((name, val)) = p.refs.get(at) else {
                return;
            };
            s.name_ref.clone_from(name);
            s.val_ref = Some(val.clone());
            s.cat_ref = p.cats.get(at).cloned().flatten();
            let (name, cats, vals) = read(s);
            if s.name_ref.is_some() {
                s.name = name;
            }
            if let Some((_, l)) = levels.iter().find(|(f, _)| f.is_some() && *f == s.cat_ref) {
                // Several rows of labels, as they were.
                s.levels.clone_from(l);
            } else if s.cat_ref.is_some() && cats.len() == n {
                s.categories = cats;
            }
            // Fewer: rows hidden in the sheet.
            if vals.len() == n {
                s.values = vals;
            }
            at += 1;
            if plot.kind == ChartKind::Bubble {
                if let Some((_, f)) = p.refs.get(at) {
                    s.size_ref = Some(f.clone());
                    let (_, _, sizes) = read(&ChartSeries {
                        val_ref: s.size_ref.clone(),
                        ..ChartSeries::default()
                    });
                    if sizes.len() == n {
                        s.sizes = sizes;
                    }
                }
                at += 1;
            }
        }
    }
}

/// The workbook with the grid `d` in it, and `new` referring to it. `None`: not a workbook that
/// can be changed.
fn edited(
    book: &[u8],
    old: &Chart,
    new: &Chart,
    d: &ChartData,
    order: &[usize],
) -> Option<(Vec<u8>, Chart)> {
    let open = || {
        let mut e = SheetEngine::new();
        // The numbers of the grid are written with a point.
        e.set_locale("en-US");
        e.open(book, "data.xlsx").ok()?;
        Some(e)
    };
    let mut e = open()?;
    let mut p = plan(e.workbook()?, old, d, order);
    if let Some(q) = &p {
        if q.cells.is_empty() {
            let mut c = new.clone();
            refer(&mut c, q, e.workbook()?, old, d.categories.len());
            return Some((book.to_vec(), c));
        }
        if e.set_inputs(q.sheet, &q.cells).is_err() {
            // Protected, or part of an array formula.
            p = None;
            e = open()?;
        }
    }
    let p = if let Some(p) = p {
        p
    } else {
        let p = own_sheet(&mut e, d).ok()?;
        e.set_inputs(p.sheet, &p.cells).ok()?;
        p
    };
    let mut c = new.clone();
    refer(&mut c, &p, e.workbook()?, old, d.categories.len());
    let bytes = e.save("xlsx", 0).ok()?;
    Some((bytes, c))
}

/// Writes chart `new` with its grid `d`, changed from `old`, to `part`: only the cells that
/// changed are written in its workbook. `order` = where each series was in `old`. `false`: it has
/// no workbook that can be changed.
pub(super) fn write_data(
    tx: &mut Tx<'_>,
    part: &str,
    old: &Chart,
    new: &Chart,
    d: &ChartData,
    order: &[usize],
) -> R<bool> {
    let Some((rid, name)) = book_of(tx.pres, part) else {
        return Ok(false);
    };
    let book = (tx.pres.parts.iter())
        .find(|p| p.name.eq_ignore_ascii_case(&name))
        .filter(|p| p.content_type.as_deref().is_none_or(|t| t == CT_XLSX));
    let Some((bytes, c)) = book.and_then(|b| edited(&b.data, old, new, d, order)) else {
        return Ok(false);
    };
    put_part(tx, &name, Some(CT_XLSX), bytes)?;
    let ct = if is_ex(&c) {
        bo_xlsx::chartex::CT_CHARTEX
    } else {
        bo_xlsx::chart_write::CT_CHART
    };
    put_part(tx, part, Some(ct), chart_xml(&c, &rid))?;
    Ok(true)
}

#[cfg(test)]
#[path = "chart_book_tests.rs"]
mod tests;
