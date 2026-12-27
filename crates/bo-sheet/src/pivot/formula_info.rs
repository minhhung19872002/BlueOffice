//! Pivot table reports as the formula engine reads them for `GETPIVOTDATA`
//! (ECMA-376 Part 1, §18.17.7 GETPIVOTDATA).

use bo_formula::{Area, PivotAxisField, PivotInfo, PivotValueCell, Value};
use bo_model::sheet::{CellValue, PivotCache, PivotTable, Workbook};

use super::{
    axis_items, cache_source, date_system, layout_in, occupied, pivot_at, refresh_cache,
    value_name, PivotLabels, PivotLayout, PivotSpec,
};

/// Whether any formula of the workbook calls `GETPIVOTDATA` (the reports are only
/// computed for workbooks that read them).
pub(crate) fn workbook_reads_pivots(wb: &Workbook) -> bool {
    const NAME: &[u8] = b"GETPIVOTDATA";
    wb.sheets.iter().any(|ws| !ws.pivots.is_empty())
        && wb.sheets.iter().any(|ws| {
            ws.cells.values().any(|c| {
                c.formula.as_ref().is_some_and(|f| {
                    f.text
                        .as_bytes()
                        .windows(NAME.len())
                        .any(|w| w.eq_ignore_ascii_case(NAME))
                })
            })
        })
}

/// The cache of `pt` with its records: a cache read from a file keeps its records part
/// opaque, so they are read from the source again into a scratch copy (the workbook
/// itself is not changed).
fn cache_with_records(wb: &Workbook, pt: &PivotTable, labels: &PivotLabels) -> Option<PivotCache> {
    let cache = wb.pivot_caches.iter().find(|c| c.cache_id == pt.cache_id)?;
    if cache.dirty || !cache.records.is_empty() {
        return Some(cache.clone());
    }
    let (si, _) = cache_source(wb, cache)?;
    let mut scratch = Workbook {
        sheets: vec![wb.sheets.get(si)?.clone()],
        defined_names: wb.defined_names.clone(),
        date1904: wb.date1904,
        pivot_caches: vec![cache.clone()],
        ..Workbook::default()
    };
    refresh_cache(&mut scratch, cache.cache_id, labels, None).ok()?;
    scratch.pivot_caches.pop()
}

fn caption(v: &CellValue, labels: &PivotLabels, wb: &Workbook) -> Value {
    match v {
        CellValue::Empty => Value::Text(labels.blank.clone()),
        v => crate::formula::to_value(v, date_system(wb)),
    }
}

/// One report, `None` when it cannot be computed (over the data model, source missing).
fn report(wb: &Workbook, sheet: usize, pt: &PivotTable, labels: &PivotLabels) -> Option<PivotInfo> {
    if crate::datamodel::pivot::is_model_cache(wb, pt.cache_id) {
        return None;
    }
    let cache = cache_with_records(wb, pt, labels)?;
    let spec = PivotSpec::of_in(wb, pt);
    let lay = layout_in(&cache, &spec, labels, date_system(wb)).ok()?;
    let axis = |fields: &[u32]| -> Vec<PivotAxisField> {
        fields
            .iter()
            .filter_map(|&f| cache.fields.get(f as usize))
            .map(|f| PivotAxisField {
                name: f.name.clone(),
                items: axis_items(f)
                    .iter()
                    .map(|v| caption(v, labels, wb))
                    .collect(),
            })
            .collect()
    };
    let data_fields = spec
        .values
        .iter()
        .map(|d| {
            let mut names = vec![value_name(&cache, d)];
            if let Some(f) = cache.fields.get(d.field as usize) {
                names.push(f.name.clone());
            }
            names
        })
        .collect();
    let body = pt.location.first;
    let mut cells = Vec::new();
    for (row, row_path) in &lay.value_rows {
        let on_rows = lay
            .data_rows
            .iter()
            .find(|(r, _)| r == row)
            .map(|(_, vi)| *vi);
        for ((col, vi), col_path) in lay.data_cols.iter().zip(&lay.col_keys) {
            cells.push(PivotValueCell {
                row: body.row + row,
                col: body.col + col,
                data: on_rows.unwrap_or(*vi),
                row_path: row_path.clone(),
                col_path: col_path.clone(),
            });
        }
    }
    let area = occupied(pt);
    Some(PivotInfo {
        area: Area::new(
            sheet,
            area.first.row,
            area.first.col,
            area.last.row,
            area.last.col,
        ),
        data_fields,
        row_fields: axis(&spec.rows),
        col_fields: axis(&spec.cols),
        cells,
    })
}

/// The field a report cell belongs to (the reference's Active Field box).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ActiveField {
    /// Name shown in the box: the field's, or the value field's ("Sum of Price").
    pub name: String,
    /// Cache field of a row, column or filter cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<u32>,
    /// Value field (index into the values) of a value cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<usize>,
}

/// The active field of cell (`row`, `col`): the filter or axis field whose label the cell
/// holds, or the value field it totals; an unlabelled cell belongs to the outer row field.
/// `None` outside a report, or for one without fields.
#[must_use]
pub fn active_field(wb: &Workbook, sheet: usize, row: u32, col: u32) -> Option<ActiveField> {
    let ws = wb.sheets.get(sheet)?;
    let pt = ws.pivots.get(pivot_at(ws, row, col)?)?;
    let spec = PivotSpec::of_in(wb, pt);
    let cache = wb.pivot_caches.iter().find(|c| c.cache_id == pt.cache_id)?;
    let axis = |f: u32| {
        cache.fields.get(f as usize).map(|x| ActiveField {
            name: x.name.clone(),
            field: Some(f),
            value: None,
        })
    };
    let value = |i: usize| {
        spec.values.get(i).map(|d| ActiveField {
            name: value_name(cache, d),
            field: None,
            value: Some(i),
        })
    };
    let first = spec.rows.first().or_else(|| spec.cols.first()).copied();
    let outer = || first.and_then(axis).or_else(|| value(0));
    let body = pt.location.first;
    if row < body.row {
        // Report filters, one per line, above a blank line (§18.10.1.63 pageFields).
        let line = row.checked_sub(occupied(pt).first.row)? as usize;
        return spec
            .filters
            .get(line)
            .and_then(|f| axis(f.field))
            .or_else(outer);
    }
    let labels = PivotLabels::default();
    // A report over the data model (or without its source) has no layout to look into.
    let layout = (!crate::datamodel::pivot::is_model_cache(wb, pt.cache_id))
        .then(|| cache_with_records(wb, pt, &labels))
        .flatten()
        .and_then(|c| layout_in(&c, &spec, &labels, date_system(wb)).ok());
    let Some(lay) = layout else {
        return outer();
    };
    let (r, c) = (row - body.row, col.checked_sub(body.col)?);
    if let Some((_, _, f)) = lay.label_fields.iter().find(|l| (l.0, l.1) == (r, c)) {
        return axis(*f);
    }
    if c >= lay.first_data_col {
        let on_row = lay.data_rows.iter().find(|x| x.0 == r).map(|x| x.1);
        let on_col = lay.data_cols.iter().find(|x| x.0 == c).map(|x| x.1);
        let names_row = spec.cols.is_empty() || (spec.values.len() > 1 && !spec.data_on_rows);
        if r >= lay.first_data_row || (names_row && r + 1 == lay.first_data_row) {
            return value(on_row.or(on_col).unwrap_or(0)).or_else(outer);
        }
        // Column headers: one line per column field under the caption line.
        let level = (r.saturating_sub(1) as usize).min(spec.cols.len().saturating_sub(1));
        return spec.cols.get(level).and_then(|f| axis(*f)).or_else(outer);
    }
    if spec.layout != PivotLayout::Compact {
        // The column of the value names belongs to no field.
        let place = super::drill::values_level(
            &spec.rows,
            spec.values.len(),
            spec.data_on_rows,
            spec.data_position,
        );
        let level = match place {
            Some(p) if c as usize == p => return outer(),
            Some(p) if c as usize > p => c as usize - 1,
            _ => c as usize,
        };
        return spec.rows.get(level).and_then(|f| axis(*f)).or_else(outer);
    }
    outer()
}

/// Every pivot table report of the workbook that can be computed.
pub(crate) fn formula_pivots(wb: &Workbook) -> Vec<PivotInfo> {
    let labels = PivotLabels::default();
    let mut out = Vec::new();
    for (si, ws) in wb.sheets.iter().enumerate() {
        for pt in &ws.pivots {
            if let Some(info) = report(wb, si, pt, &labels) {
                out.push(info);
            }
        }
    }
    out
}
