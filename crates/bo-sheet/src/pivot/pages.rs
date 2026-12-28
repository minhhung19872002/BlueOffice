//! Show Report Filter Pages: the report once for every item of a report filter, each on a new
//! sheet named after its item (ECMA-376 Part 1, §18.10.1 `pageFields`).

use super::{axis_items, ensure_records, new_pivot_name, render, value_text, PivotLabels};
use bo_model::sheet::{CellValue, PivotFilter, Workbook, Worksheet};

/// Most sheets made at once.
const MAX_PAGES: usize = 250;

/// A sheet name of `item`: without the characters a name cannot have, at most 31 letters and
/// used by no other sheet.
fn page_name(wb: &Workbook, item: &str) -> String {
    let clean: String = item
        .chars()
        .map(|c| {
            if matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim().trim_matches('\'');
    let base = if clean.is_empty() { "_" } else { clean };
    let taken = |n: &str| {
        wb.sheets
            .iter()
            .any(|s| s.name.to_lowercase() == n.to_lowercase())
    };
    let cut = |n: usize| base.chars().take(n).collect::<String>();
    let mut name = cut(31);
    let mut k = 2;
    while taken(&name) {
        name = format!("{} ({k})", cut(31 - 3 - k.to_string().len()));
        k += 1;
    }
    name
}

/// Adds a sheet behind the others for every item the filter `field` of pivot `index` lets
/// through; the reports share the cache. Returns how many.
///
/// # Errors
/// When `field` is no report filter or a report cannot be laid out.
pub fn show_pages(
    wb: &mut Workbook,
    sheet: usize,
    index: usize,
    field: u32,
    labels: &PivotLabels,
) -> Result<usize, String> {
    let cache_id = ensure_records(wb, sheet, index, labels)?;
    let pt = wb.sheets[sheet].pivots[index].clone();
    let at = (pt.filters.iter())
        .position(|f| f.field == field)
        .ok_or("select a report filter")?;
    let items: Vec<CellValue> = if pt.filters[at].selected.is_empty() {
        (wb.pivot_caches.iter())
            .find(|c| c.cache_id == cache_id)
            .and_then(|c| c.fields.get(field as usize))
            .map(|f| axis_items(f).to_vec())
            .unwrap_or_default()
    } else {
        pt.filters[at].selected.clone()
    };
    if items.len() > MAX_PAGES {
        return Err("the report filter has too many items".into());
    }
    let count = items.len();
    for item in items {
        let text = value_text(&item);
        let name = page_name(
            wb,
            if text.is_empty() {
                &labels.blank
            } else {
                &text
            },
        );
        let mut page = pt.clone();
        page.part = String::new();
        page.name = new_pivot_name(wb, labels);
        page.dirty = true;
        page.filters[at] = PivotFilter {
            field,
            selected: vec![item],
        };
        wb.sheets.push(Worksheet {
            name,
            pivots: vec![page],
            ..Worksheet::default()
        });
        render(wb, wb.sheets.len() - 1, 0, labels)?;
    }
    Ok(count)
}
