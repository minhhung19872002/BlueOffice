//! Recommended pivot tables: which fields of a list are worth summing by which others, each with
//! the first lines of its report as a preview. Our own ranking.

use super::cmd::Rng;
use crate::{EngineError, Result};
use bo_model::sheet::{CellRange, CellValue, Workbook};
use bo_sheet::pivot::PivotLabels;
use serde_json::{json, Value};
use std::collections::HashMap;

/// Most items a row field of a recommendation has.
const MAX_ITEMS: usize = 60;

/// What a column of the source is good for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Role {
    /// Groups the records: the number of its items.
    Category(usize),
    /// Can be summed.
    Number,
    /// Neither (names, identifiers, dates of single days).
    Other,
}

/// Headers of numbers that say which record it is rather than how much.
fn names_a_record(header: &str) -> bool {
    let h = header.trim().to_lowercase();
    let last = h.split_whitespace().last().unwrap_or_default();
    ["id", "no", "no.", "code", "year", "stt", "năm", "số tt"].contains(&last)
        || h.starts_with("mã ")
        || h.starts_with("số thứ tự")
        || h.ends_with("_id")
}

fn role(header: &str, column: &[&CellValue], date: bool) -> Role {
    let full: Vec<&&CellValue> = column
        .iter()
        .filter(|v| !matches!(v, CellValue::Empty))
        .collect();
    if full.is_empty() {
        return Role::Other;
    }
    let numbers = full
        .iter()
        .filter(|v| matches!(v, CellValue::Number(_)))
        .count();
    if numbers == full.len() && !date && !names_a_record(header) {
        return Role::Number;
    }
    if date {
        return Role::Other;
    }
    let mut items: Vec<String> = full.iter().map(|v| label(v)).collect();
    items.sort_unstable();
    items.dedup();
    // One of its own for every record: it says which record it is.
    if items.len() == full.len() && names_a_record(header) {
        return Role::Other;
    }
    // Repeats itself: groups of at least two records on average, a short list more freely.
    if items.len() <= MAX_ITEMS && (items.len() * 2 <= full.len() || column.len() <= 12) {
        Role::Category(items.len())
    } else {
        Role::Other
    }
}

fn label(v: &CellValue) -> String {
    match v {
        CellValue::Number(n) => n.to_string(),
        other => other.as_text().unwrap_or_default(),
    }
}

/// Recommendations for the list `r` of a sheet, the best first.
pub(super) fn recommend(wb: &Workbook, sheet: usize, r: CellRange, limit: usize) -> Result<Value> {
    let ws = wb
        .sheets
        .get(sheet)
        .ok_or(EngineError::PageOutOfRange(sheet))?;
    let answer = |fields: &[String], records: usize, pivots: Vec<Value>| json!({ "range": Rng::of(r), "fields": fields, "records": records, "pivots": pivots });
    if r.rows() < 2 || r.cols() < 2 {
        return Ok(answer(&[], 0, Vec::new()));
    }
    let (names, records) =
        bo_sheet::pivot::source_data(ws, r, &PivotLabels::default()).map_err(EngineError::Sheet)?;
    let roles: Vec<Role> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let column: Vec<&CellValue> = records.iter().filter_map(|rec| rec.get(i)).collect();
            #[allow(clippy::cast_possible_truncation)]
            let at = r.first.col + i as u32;
            let date = bo_sheet::chart_recommend::is_date(wb, ws, r.first.row + 1, at);
            role(name, &column, date)
        })
        .collect();
    let mut rows: Vec<(usize, usize)> = roles
        .iter()
        .enumerate()
        .filter_map(|(i, role)| match role {
            Role::Category(n) => Some((i, *n)),
            _ => None,
        })
        .collect();
    // Few items, but more than one, are read best; a report with a line for every record
    // only repeats the list.
    rows.sort_by_key(|(i, n)| (*n < 2 || *n == records.len(), n.abs_diff(6), *i));
    let numbers: Vec<usize> = (0..roles.len())
        .filter(|i| roles[*i] == Role::Number)
        .collect();
    let mut picks: Vec<(usize, usize, &str)> = Vec::new();
    for &value in &numbers {
        for &(row, _) in &rows {
            picks.push((row, value, "sum"));
        }
    }
    for &(row, _) in &rows {
        picks.push((row, row, "count"));
    }
    // Every row field once before the next value.
    if numbers.len() > 1 {
        let n = rows.len().max(1);
        picks[..n * numbers.len()].sort_by_key(|(row, value, _)| {
            let a = rows.iter().position(|(r, _)| r == row).unwrap_or(0);
            let b = numbers.iter().position(|v| v == value).unwrap_or(0);
            (a + b, b)
        });
    }
    let pivots = picks
        .into_iter()
        .take(limit)
        .map(|(row, value, function)| {
            let (lines, total) = preview(&records, row, value, function == "sum");
            json!({
                "rows": [row],
                "values": [{ "field": value, "function": function }],
                "items": lines.len(),
                "lines": lines.into_iter().take(6).collect::<Vec<_>>(),
                "total": total,
            })
        })
        .collect();
    Ok(answer(&names, records.len(), pivots))
}

/// Items in ascending order with their sum or count, and the grand total.
fn preview(
    records: &[Vec<CellValue>],
    row: usize,
    value: usize,
    sum: bool,
) -> (Vec<(String, f64)>, f64) {
    let mut by: HashMap<String, f64> = HashMap::new();
    let mut total = 0.0;
    for rec in records {
        let (Some(item), Some(v)) = (rec.get(row), rec.get(value)) else {
            continue;
        };
        let add = match v {
            CellValue::Number(n) if sum => *n,
            CellValue::Empty => 0.0,
            _ if sum => 0.0,
            _ => 1.0,
        };
        *by.entry(label(item)).or_default() += add;
        total += add;
    }
    let mut lines: Vec<(String, f64)> = by.into_iter().collect();
    lines.sort_by(|a, b| match (a.0.parse::<f64>(), b.0.parse::<f64>()) {
        (Ok(x), Ok(y)) => x.total_cmp(&y),
        _ => a.0.to_lowercase().cmp(&b.0.to_lowercase()),
    });
    (lines, total)
}
