//! Select Data and Refresh Data of a chart on a slide: which cells of its embedded workbook
//! (ECMA-376 Part 1, §21.2.2.63 externalData) the series, their names and the category labels
//! come from (§21.2.2.215 tx, §21.2.2.24 cat, §21.2.2.224 val). The workbook itself stays as it
//! is; the rules for reading a range are those of the spreadsheet (`sheet::chart_data_cmd`).

use super::chart::{
    chart_part_of, chart_xml, data_of, is_ex, put_part, read_rels, series_of, store, workbook,
    REL_PACKAGE,
};
use super::geom::{find, place_slide};
use super::ops::{node_at, Tx};
use super::{EditError, SlideSel, R};
use crate::sheet::chart_data_cmd::{
    describe, plotted, preview, replace_series, NewSource, SeriesSpec,
};
use bo_model::sheet::{Chart, Workbook};
use bo_model::slide::Presentation;
use bo_opc::TargetMode;
use bo_sheet::numfmt::Locale;
use serde::Deserialize;
use serde_json::Value;

/// The data a chart is asked to plot (all absent = the cells it has, read again).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SourceSpec {
    /// One range of the embedded workbook (`=Sheet1!$A$1:$D$5`).
    pub range: Option<String>,
    /// Each row of the range is a series (default: as now).
    pub by_row: Option<bool>,
    /// The series one by one.
    pub series: Option<Vec<SeriesSpec>>,
    /// Category labels of every series; empty = none.
    pub categories: Option<String>,
}

/// The chart part of shape `id`, the chart in it and the workbook with its data.
struct Opened {
    part: String,
    /// The embedded workbook's relationship; `None` = the file has none, `wb` was made from the
    /// values kept in the chart.
    rid: Option<String>,
    wb: Workbook,
    chart: Chart,
}

/// The embedded workbook of a chart part: its relationship and its part.
pub(super) fn book_of(pres: &Presentation, part: &str) -> Option<(String, String)> {
    read_rels(pres, part)
        .into_iter()
        .find(|r| r.rel_type == REL_PACKAGE && r.mode == TargetMode::Internal)
        .map(|r| (r.id, bo_opc::resolve_target(part, &r.target)))
}

fn open(pres: &Presentation, slide: usize, id: u32) -> Option<Opened> {
    let placed = place_slide(pres, slide);
    let n = node_at(pres, slide, &find(&placed, id)?.path)?;
    let part = chart_part_of(pres, slide, n)?;
    let mut chart = bo_xlsx::chart_write::parse_chart_part(pres.part_data(&part)?, &part)?;
    let book = book_of(pres, &part)
        .and_then(|(rid, name)| Some((rid, crate::slide_edit::chart_book::read(pres, &name)?)));
    if let Some((rid, wb)) = book {
        return Some(Opened {
            part,
            rid: Some(rid),
            wb,
            chart,
        });
    }
    let d = data_of(&chart);
    let wb =
        bo_xlsx::read_xlsx(&workbook(&d, crate::slide_edit::chart_kinds::numeric(&chart)).ok()?)
            .ok()?;
    let refs = series_of(&d);
    for (s, r) in chart.plots.iter_mut().flat_map(|p| &mut p.series).zip(refs) {
        (s.name_ref, s.cat_ref, s.val_ref) = (r.name_ref, r.cat_ref, r.val_ref);
    }
    Some(Opened {
        part,
        rid: None,
        wb,
        chart,
    })
}

/// What chart `id` plots, or would plot over `range`: `range`, `byRow`, `series` (name and
/// references) and `categories`, as Select Data of the spreadsheet gives them.
pub(super) fn chart_source(
    pres: &Presentation,
    slide: usize,
    id: u32,
    range: Option<&str>,
    by_row: Option<bool>,
) -> Result<Value, &'static str> {
    let o = open(pres, slide, id).ok_or("noChart")?;
    match range {
        Some(r) => preview(
            &o.wb,
            0,
            &o.chart,
            r.trim(),
            by_row,
            &Locale::of_interface(),
        )
        .map_err(|_| "badRange"),
        None => Ok(describe(&o.wb, 0, &o.chart, &o.chart)),
    }
}

/// Plot other cells of the embedded workbook, or read the present ones again.
pub(super) fn cmd_set_chart_source(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    id: Option<u32>,
    spec: &SourceSpec,
) -> R<()> {
    let id = match (id, sel.ids.as_slice()) {
        (Some(i), _) => i,
        (None, [i]) => *i,
        _ => return Err(EditError::Refused("noChart")),
    };
    let mut o = open(tx.pres, sel.slide, id).ok_or(EditError::Refused("noChart"))?;
    let series = plotted(
        &o.wb,
        0,
        &o.chart,
        NewSource {
            range: spec.range.as_deref().map(str::trim),
            by_row: spec.by_row,
            series: spec.series.as_deref(),
            categories: spec.categories.as_deref(),
        },
        &Locale::of_interface(),
    )
    .map_err(|_| EditError::Refused("badRange"))?;
    if o.rid.is_none() {
        let book = book_of(tx.pres, &o.part).and_then(|(_, name)| tx.pres.part_data(&name));
        if book.is_some_and(super::chart_book::keeps) {
            return Err(EditError::Refused(super::chart_book::LOCKED));
        }
        // The chart gets the workbook its values were read from.
        store(tx, &o.part, &o.chart, &data_of(&o.chart))?;
        o.rid = book_of(tx.pres, &o.part).map(|(rid, _)| rid);
    }
    replace_series(&mut o.chart, series);
    write(tx, &o.part, &o.chart, o.rid.as_deref().unwrap_or_default())
}

/// Write only the chart part; its workbook stays.
fn write(tx: &mut Tx<'_>, part: &str, c: &Chart, rid: &str) -> R<()> {
    let ct = if is_ex(c) {
        bo_xlsx::chartex::CT_CHARTEX
    } else {
        bo_xlsx::chart_write::CT_CHART
    };
    put_part(tx, part, Some(ct), chart_xml(c, rid))
}

/// Chart `new`, changed from `old` in its look, type or texts but not in its data, written with
/// the cells `old` plots: the embedded workbook keeps what the chart does not show. `order` =
/// where each series of `new` was in `old`. `false` = the series are others, or there is no
/// workbook.
pub(super) fn keep_source(
    tx: &mut Tx<'_>,
    part: &str,
    old: &Chart,
    new: &Chart,
    order: &[usize],
) -> R<bool> {
    let Some((rid, _)) = book_of(tx.pres, part) else {
        return Ok(false);
    };
    let Some(c) = kept(old, new, order) else {
        return Ok(false);
    };
    write(tx, part, &c, &rid)?;
    Ok(true)
}

/// `new` with the cells `old` plots; `None` = its series are others.
pub(crate) fn kept(old: &Chart, new: &Chart, order: &[usize]) -> Option<Chart> {
    let mut c = new.clone();
    let was: Vec<_> = old.plots.iter().flat_map(|p| &p.series).collect();
    let before: Vec<_> = order.iter().filter_map(|&i| was.get(i)).collect();
    let after: Vec<_> = c.plots.iter_mut().flat_map(|p| &mut p.series).collect();
    let same = was.len() == after.len()
        && before.len() == after.len()
        && before.iter().zip(&after).all(|(b, a)| {
            b.val_ref.is_some() && b.values == a.values && {
                let name = |s: &Option<String>| s.clone().unwrap_or_default();
                name(&b.name) == name(&a.name)
            }
        });
    if !same {
        return None;
    }
    for (a, b) in after.into_iter().zip(before) {
        a.name_ref.clone_from(&b.name_ref);
        a.cat_ref.clone_from(&b.cat_ref);
        a.val_ref.clone_from(&b.val_ref);
        a.name.clone_from(&b.name);
        a.categories.clone_from(&b.categories);
    }
    Some(c)
}
