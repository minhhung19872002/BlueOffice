//! Data validation (ECMA-376 Part 1, §18.3.1.32 `dataValidation`): in-cell
//! dropdown lists and checking user input against the rule.
//!
//! * `type` (§18.18.21 `ST_DataValidationType`): `whole`, `decimal`, `list`,
//!   `date`, `time`, `textLength`, `custom`;
//! * `operator` (§18.18.20 `ST_DataValidationOperator`, default `between`);
//! * `errorStyle` (§18.18.18): `stop` rejects the input, `warning` and
//!   `information` only report it.

use crate::calc::FormulaAdjuster;
use crate::cells::{resolve_ref, ModelCells};
use crate::formula::BoFormula;
use crate::numfmt::Locale;
use crate::render::format_cell;
use bo_formula::Value;
use bo_model::sheet::{CellRange, CellRef, CellValue, DataValidation, Workbook, Worksheet};
use serde::{Deserialize, Serialize};

/// Maximum number of items offered by a list dropdown.
pub const MAX_LIST_ITEMS: usize = 1_000;

/// Why an input was refused (or only flagged, for non-`stop` styles).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rejection {
    /// Title of the error alert (`errorTitle`).
    pub title: String,
    /// Text of the error alert (`error`).
    pub message: String,
    /// `stop` / `warning` / `information`.
    pub style: String,
}

impl Rejection {
    /// Whether the input must be refused.
    pub fn blocks(&self) -> bool {
        self.style == "stop"
    }
}

/// The validation rule covering a cell (the last matching one wins, as
/// later rules replace earlier ones when edited).
pub fn rule_at(wb: &Workbook, sheet: usize, row: u32, col: u32) -> Option<&DataValidation> {
    let at = CellRef::new(row, col);
    wb.sheets
        .get(sheet)?
        .data_validations
        .iter()
        .rev()
        .find(|dv| dv.sqref.iter().any(|r| r.contains(at)))
}

/// The first cell of the first range of a rule: the cell its formulas are written for.
#[must_use]
pub fn origin(dv: &DataValidation) -> (u32, u32) {
    dv.sqref
        .first()
        .map_or((0, 0), |r| (r.first.row, r.first.col))
}

/// Fields of comma separated values, the quoted ones with commas and doubled quotes.
fn csv_fields(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => {
                it.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    out.push(field);
    out
}

/// Items written in the rule itself (§18.3.1.32: the formula is a string literal `"a,b,c"`,
/// or [`DataValidation::list_csv`] when an item has a comma). `None`: the list is a formula.
#[must_use]
pub fn inline_items(dv: &DataValidation) -> Option<Vec<String>> {
    let items = if let Some(csv) = &dv.list_csv {
        csv_fields(csv)
    } else {
        let t = dv.formula1.as_deref()?.trim();
        let inner = t.strip_prefix('"')?.strip_suffix('"')?;
        inner
            .replace("\"\"", "\"")
            .split(',')
            .map(str::to_owned)
            .collect()
    };
    Some(
        items
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

/// The first formula and [`DataValidation::list_csv`] of a list of `items`.
#[must_use]
pub fn inline_list(items: &[String]) -> (String, Option<String>) {
    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let csv = items.iter().any(|i| i.contains(',')).then(|| {
        let fields: Vec<String> = items
            .iter()
            .map(|i| {
                if i.contains([',', '"']) {
                    quote(i)
                } else {
                    i.clone()
                }
            })
            .collect();
        fields.join(",")
    });
    (quote(&items.join(",")), csv)
}

/// Items of a `list` rule in cell `at`: inline values or the displayed text of the source
/// range, which may depend on the cell (`=A2:A9`, `=INDIRECT(B2)`).
pub fn list_items(
    wb: &Workbook,
    sheet: usize,
    dv: &DataValidation,
    at: (u32, u32),
    locale: &Locale,
    now: Option<f64>,
) -> Vec<String> {
    if let Some(items) = inline_items(dv) {
        return items.into_iter().take(MAX_LIST_ITEMS).collect();
    }
    let Some(f) = dv.formula1.as_deref() else {
        return Vec::new();
    };
    let source = ModelCells::new(wb, now)
        .area_at(sheet, f, origin(dv), at.0, at.1)
        .or_else(|| resolve_ref(wb, sheet, f));
    let Some((si, range)) = source else {
        return Vec::new();
    };
    let Some(ws) = wb.sheets.get(si) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    // Only cells with something in them, in reading order.
    let rows = (range.first.row, 0)..=(range.last.row, u32::MAX);
    for (&(_, c), cell) in ws.cells.range(rows) {
        if c < range.first.col || c > range.last.col {
            continue;
        }
        let t = format_cell(wb, cell, locale).text;
        if !t.is_empty() {
            out.push(t);
        }
        if out.len() >= MAX_LIST_ITEMS {
            break;
        }
    }
    out
}

/// Whether the cell shows a dropdown arrow (`showDropDown` = 1 *hides* it).
pub fn has_dropdown(dv: &DataValidation) -> bool {
    dv.kind.as_deref() == Some("list") && !dv.show_drop_down
}

/// Checks `value` (already parsed from the user input) for the cell.
pub fn check(
    wb: &Workbook,
    sheet: usize,
    row: u32,
    col: u32,
    value: &CellValue,
    locale: &Locale,
    now: Option<f64>,
) -> Result<(), Rejection> {
    let Some(dv) = rule_at(wb, sheet, row, col) else {
        return Ok(());
    };
    let kind = dv.kind.as_deref().unwrap_or("none");
    if kind == "none" {
        return Ok(());
    }
    let blank = match value {
        CellValue::Empty => true,
        CellValue::Text(t) => t.is_empty(),
        _ => false,
    };
    if blank {
        return if dv.allow_blank {
            Ok(())
        } else {
            Err(reject(dv))
        };
    }
    let m = ModelCells::new(wb, now);
    let origin = origin(dv);
    // Thresholds are written for the top-left cell of the rule.
    let shift = |f: Option<&str>| -> Option<f64> {
        let f = f?;
        if let Ok(n) = f.trim().parse::<f64>() {
            return Some(n);
        }
        m.eval_at(sheet, f, origin, row, col)
            .first()
            .as_number()
            .ok()
    };
    let ok = match kind {
        "list" => {
            let text = match value {
                CellValue::Number(_) | CellValue::Bool(_) => {
                    format_cell(wb, &bo_model::sheet::Cell::new(value.clone()), locale).text
                }
                other => other.as_text().unwrap_or_default(),
            };
            let items = list_items(wb, sheet, dv, (row, col), locale, now);
            items
                .iter()
                .any(|i| i.to_lowercase() == text.to_lowercase())
        }
        "custom" => {
            // Evaluate with the candidate value in place of the cell.
            let mut tmp = wb.clone();
            if let Some(ws) = tmp.sheets.get_mut(sheet) {
                ws.cells.entry((row, col)).or_default().value = value.clone();
            }
            let m2 = ModelCells::new(&tmp, now);
            let f = dv.formula1.as_deref().unwrap_or("TRUE");
            matches!(
                m2.eval_at(sheet, f, origin, row, col).first(),
                Value::Bool(true)
            ) || matches!(m2.eval_at(sheet, f, origin, row, col).first(), Value::Number(n) if *n != 0.0)
        }
        _ => {
            let x = match (kind, value) {
                ("textLength", v) => v
                    .as_text()
                    .or_else(|| match v {
                        CellValue::Number(n) => Some(format!("{n}")),
                        _ => None,
                    })
                    .map(|t| t.chars().count() as f64),
                (_, CellValue::Number(n)) => Some(*n),
                _ => None,
            };
            match x {
                None => false,
                Some(x) if kind == "whole" && x.fract() != 0.0 => false,
                Some(x) => {
                    let a = shift(dv.formula1.as_deref());
                    let b = shift(dv.formula2.as_deref());
                    compare(dv.operator.as_deref().unwrap_or("between"), x, a, b)
                }
            }
        }
    };
    if ok {
        Ok(())
    } else {
        Err(reject(dv))
    }
}

fn compare(op: &str, x: f64, a: Option<f64>, b: Option<f64>) -> bool {
    let Some(a) = a else { return true };
    match op {
        "between" | "notBetween" => {
            let b = b.unwrap_or(a);
            let (lo, hi) = (a.min(b), a.max(b));
            let inside = x >= lo && x <= hi;
            inside == (op == "between")
        }
        "equal" => (x - a).abs() < 1e-12,
        "notEqual" => (x - a).abs() >= 1e-12,
        "greaterThan" => x > a,
        "greaterThanOrEqual" => x >= a,
        "lessThan" => x < a,
        "lessThanOrEqual" => x <= a,
        _ => true,
    }
}

fn reject(dv: &DataValidation) -> Rejection {
    Rejection {
        title: dv.error_title.clone().unwrap_or_default(),
        message: dv.error.clone().unwrap_or_default(),
        style: dv.error_style.clone().unwrap_or_else(|| "stop".into()),
    }
}

/// A validation rule created from the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationSpec {
    /// `list`, `whole`, `decimal`, `date`, `time`, `textLength`, `custom` or `none` (remove).
    pub kind: String,
    /// Comparison operator (§18.18.20 `ST_DataValidationOperator`); `None` = `between`.
    #[serde(default)]
    pub operator: Option<String>,
    /// List source (`a,b,c` or `=$A$1:$A$5`) or first threshold.
    #[serde(default)]
    pub formula1: String,
    /// Second threshold, for `between` / `notBetween`.
    #[serde(default)]
    pub formula2: Option<String>,
    /// Empty cells are accepted (`allowBlank`).
    #[serde(default = "yes")]
    pub allow_blank: bool,
    /// Title of the error alert.
    #[serde(default)]
    pub error_title: Option<String>,
    /// Text of the error alert.
    #[serde(default)]
    pub error: Option<String>,
    /// `stop` (default), `warning` or `information`.
    #[serde(default)]
    pub error_style: Option<String>,
    /// Input message shown when the cell is selected (`prompt`).
    #[serde(default)]
    pub prompt: Option<String>,
    /// Title of the input message (`promptTitle`).
    #[serde(default)]
    pub prompt_title: Option<String>,
    /// Show the input message when the cell is selected (`showInputMessage`).
    #[serde(default = "yes")]
    pub show_input: bool,
    /// Show the error alert after invalid data is entered (`showErrorMessage`).
    #[serde(default = "yes")]
    pub show_error: bool,
    /// Lists: offer the in-cell drop-down (`showDropDown` false, §18.3.1.32).
    #[serde(default = "yes")]
    pub in_cell_dropdown: bool,
}

fn yes() -> bool {
    true
}

fn subtract(r: CellRange, cut: CellRange) -> Vec<CellRange> {
    let disjoint = r.last.row < cut.first.row
        || cut.last.row < r.first.row
        || r.last.col < cut.first.col
        || cut.last.col < r.first.col;
    if disjoint {
        return vec![r];
    }
    let mut out = Vec::new();
    let mk = |r0, c0, r1, c1| CellRange::new(CellRef::new(r0, c0), CellRef::new(r1, c1));
    if r.first.row < cut.first.row {
        out.push(mk(r.first.row, r.first.col, cut.first.row - 1, r.last.col));
    }
    if r.last.row > cut.last.row {
        out.push(mk(cut.last.row + 1, r.first.col, r.last.row, r.last.col));
    }
    let (m0, m1) = (r.first.row.max(cut.first.row), r.last.row.min(cut.last.row));
    if r.first.col < cut.first.col {
        out.push(mk(m0, r.first.col, m1, cut.first.col - 1));
    }
    if r.last.col > cut.last.col {
        out.push(mk(m0, cut.last.col + 1, m1, r.last.col));
    }
    out
}

/// `f` written for `to` instead of `from`.
#[must_use]
pub fn rebase(f: &str, from: (u32, u32), to: (u32, u32)) -> String {
    let (dr, dc) = (
        i64::from(to.0) - i64::from(from.0),
        i64::from(to.1) - i64::from(from.1),
    );
    BoFormula::default()
        .translate(f, dr, dc)
        .unwrap_or_else(|| f.to_owned())
}

/// Takes the cells of `cut` out of every rule of the sheet. What is left of a rule keeps
/// testing the same cells: its formulas follow the cell they are written for.
pub fn cut_rules(ws: &mut Worksheet, cut: &[CellRange]) {
    for dv in &mut ws.data_validations {
        let was = origin(dv);
        for &c in cut {
            dv.sqref = dv.sqref.iter().flat_map(|r| subtract(*r, c)).collect();
        }
        let now = origin(dv);
        if now != was && !dv.sqref.is_empty() {
            for f in [&mut dv.formula1, &mut dv.formula2].into_iter().flatten() {
                *f = rebase(f, was, now);
            }
        }
    }
    ws.data_validations.retain(|dv| !dv.sqref.is_empty());
}

/// The parts of `ranges` in none of the ranges before them.
#[must_use]
pub fn disjoint(ranges: &[CellRange]) -> Vec<CellRange> {
    let mut out: Vec<CellRange> = Vec::new();
    for &r in ranges {
        let mut parts = vec![r];
        for o in &out {
            parts = parts.iter().flat_map(|p| subtract(*p, *o)).collect();
        }
        out.extend(parts);
    }
    out
}

/// The parts of `ranges` outside `cut`.
#[must_use]
pub fn without(ranges: &[CellRange], cut: &[CellRange]) -> Vec<CellRange> {
    let mut left = ranges.to_vec();
    for &c in cut {
        left = left.iter().flat_map(|r| subtract(*r, c)).collect();
    }
    left
}

/// A list or comparison without its formula.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissingFormula;

/// The rule a [`ValidationSpec`] asks for on `ranges` (not empty), its formulas written for
/// their first cell. `None`: any value is allowed and there is no message to show, so no
/// rule is needed.
///
/// # Errors
/// [`MissingFormula`] when a rule that compares or lists has no formula.
pub fn rule_of(
    spec: &ValidationSpec,
    ranges: &[CellRange],
) -> Result<Option<DataValidation>, MissingFormula> {
    let text = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
    let mut dv = DataValidation {
        sqref: ranges.to_vec(),
        kind: Some(spec.kind.clone()),
        allow_blank: spec.allow_blank,
        show_input_message: spec.show_input,
        show_error_message: spec.show_error,
        prompt: text(&spec.prompt),
        prompt_title: text(&spec.prompt_title),
        error: text(&spec.error),
        error_title: text(&spec.error_title),
        error_style: spec.error_style.clone().filter(|s| s != "stop"),
        ..DataValidation::default()
    };
    if spec.kind == "none" {
        // Any value with a message keeps a rule of type none (§18.18.21).
        let said = [&dv.prompt, &dv.prompt_title, &dv.error, &dv.error_title];
        return Ok(said.iter().any(|t| t.is_some()).then_some(dv));
    }
    let f1 = spec.formula1.trim();
    if spec.kind == "list" && !f1.starts_with('=') {
        // Inline list → quoted literal (§18.3.1.32).
        dv.formula1 = Some(format!("\"{}\"", f1.replace('"', "\"\"")));
    } else {
        dv.formula1 = Some(f1.trim_start_matches('=').to_owned());
    }
    if f1.trim_start_matches('=').is_empty() {
        return Err(MissingFormula);
    }
    if !matches!(spec.kind.as_str(), "list" | "custom") {
        dv.operator = spec.operator.clone().filter(|o| o != "between");
    }
    dv.show_drop_down = spec.kind == "list" && !spec.in_cell_dropdown;
    dv.formula2 = spec
        .formula2
        .as_deref()
        .map(|f| f.trim().trim_start_matches('=').to_owned())
        .filter(|f| !f.is_empty());
    Ok(Some(dv))
}

/// Sets (or with kind `none` removes) the validation of `ranges`, one rule whose formulas are
/// written for the first cell of the first; other rules lose those cells.
pub fn set_rule(
    wb: &mut Workbook,
    sheet: usize,
    ranges: &[CellRange],
    spec: &ValidationSpec,
) -> bool {
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return false;
    };
    let ranges = disjoint(ranges);
    let Ok(rule) = rule_of(spec, &ranges) else {
        return false;
    };
    cut_rules(ws, &ranges);
    ws.data_validations
        .extend(rule.filter(|r| !r.sqref.is_empty()));
    true
}

/// Value conversion used by callers that only have formula values.
pub fn cell_value_of(v: &Value) -> CellValue {
    match v {
        Value::Number(n) => CellValue::Number(*n),
        Value::Text(t) => CellValue::Text(t.clone()),
        Value::Bool(b) => CellValue::Bool(*b),
        _ => CellValue::Empty,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::Cell;

    fn rng(s: &str) -> CellRange {
        CellRange::parse(s).unwrap()
    }

    fn spec(kind: &str, f1: &str) -> ValidationSpec {
        ValidationSpec {
            kind: kind.into(),
            operator: None,
            formula1: f1.into(),
            formula2: None,
            allow_blank: true,
            error_title: Some("Sai".into()),
            error: Some("Giá trị không hợp lệ".into()),
            error_style: None,
            prompt: None,
            prompt_title: None,
            show_input: true,
            show_error: true,
            in_cell_dropdown: true,
        }
    }

    fn none() -> ValidationSpec {
        ValidationSpec {
            error: None,
            error_title: None,
            ..spec("none", "")
        }
    }

    #[test]
    fn lists_inline_and_from_range() {
        let mut wb = Workbook::new();
        let vi = Locale::VI_VN;
        assert!(set_rule(
            &mut wb,
            0,
            &[rng("A1:A10")],
            &spec("list", "Hà Nội, Huế,Đà Nẵng")
        ));
        let dv = rule_at(&wb, 0, 3, 0).unwrap().clone();
        assert!(has_dropdown(&dv));
        assert_eq!(
            list_items(&wb, 0, &dv, origin(&dv), &vi, None),
            vec!["Hà Nội", "Huế", "Đà Nẵng"]
        );
        let ok = |wb: &Workbook, v: &str| check(wb, 0, 3, 0, &CellValue::Text(v.into()), &vi, None);
        assert!(ok(&wb, "huế").is_ok());
        let err = ok(&wb, "Sài Gòn").unwrap_err();
        assert!(err.blocks());
        assert_eq!(err.message, "Giá trị không hợp lệ");
        assert!(ok(&wb, "").is_ok(), "blank allowed");
        // Range source.
        wb.sheets[0].set_cell(0, 5, Cell::new(CellValue::Number(1.5)));
        wb.sheets[0].set_cell(1, 5, Cell::new(CellValue::Text("x".into())));
        set_rule(&mut wb, 0, &[rng("B1")], &spec("list", "=$F$1:$F$3"));
        let dv = rule_at(&wb, 0, 0, 1).unwrap().clone();
        assert_eq!(
            list_items(&wb, 0, &dv, origin(&dv), &vi, None),
            vec!["1,5", "x"]
        );
        assert!(check(&wb, 0, 0, 1, &CellValue::Number(1.5), &vi, None).is_ok());
        // Removing.
        set_rule(&mut wb, 0, &[rng("A1:A10")], &none());
        assert!(rule_at(&wb, 0, 3, 0).is_none());
        assert!(rule_at(&wb, 0, 0, 1).is_some());
    }

    #[test]
    fn numbers_lengths_and_custom() {
        let mut wb = Workbook::new();
        let vi = Locale::VI_VN;
        let mut s = spec("whole", "1");
        s.formula2 = Some("10".into());
        set_rule(&mut wb, 0, &[rng("A1:A5")], &s);
        let c = |wb: &Workbook, r, v: CellValue| check(wb, 0, r, 0, &v, &vi, None).is_ok();
        assert!(c(&wb, 0, CellValue::Number(5.0)));
        assert!(!c(&wb, 0, CellValue::Number(5.5)));
        assert!(!c(&wb, 0, CellValue::Number(11.0)));
        assert!(!c(&wb, 0, CellValue::Text("abc".into())));
        let mut s = spec("textLength", "3");
        s.operator = Some("lessThanOrEqual".into());
        s.error_style = Some("warning".into());
        set_rule(&mut wb, 0, &[rng("B1")], &s);
        let r = check(&wb, 0, 0, 1, &CellValue::Text("abcd".into()), &vi, None).unwrap_err();
        assert!(!r.blocks());
        // Custom: relative to the top-left cell.
        set_rule(&mut wb, 0, &[rng("C1:C3")], &spec("custom", "=C1>D1"));
        wb.sheets[0].set_cell(1, 3, Cell::new(CellValue::Number(5.0)));
        assert!(check(&wb, 0, 1, 2, &CellValue::Number(6.0), &vi, None).is_ok());
        assert!(check(&wb, 0, 1, 2, &CellValue::Number(4.0), &vi, None).is_err());
        assert_eq!(subtract(rng("A1:C3"), rng("B2")).len(), 4);
        assert_eq!(cell_value_of(&Value::Bool(true)), CellValue::Bool(true));
    }

    // source: ECMA-376 Part 1, §18.3.1.32 dataValidation (relative to the first cell)
    #[test]
    fn what_is_left_of_a_rule_tests_the_same_cells() {
        let mut wb = Workbook::new();
        let vi = Locale::VI_VN;
        set_rule(&mut wb, 0, &[rng("C1:C9")], &spec("custom", "=C1>D1"));
        set_rule(&mut wb, 0, &[rng("C1:C3")], &none());
        let dv = rule_at(&wb, 0, 3, 2).unwrap();
        assert_eq!(dv.sqref, vec![rng("C4:C9")]);
        assert_eq!(dv.formula1.as_deref(), Some("C4>D4"));
        assert!(rule_at(&wb, 0, 0, 2).is_none());
        // Several ranges are one rule, each cell reading its own row.
        set_rule(
            &mut wb,
            0,
            &[rng("F5:F6"), rng("F1"), rng("F6:F7")],
            &spec("custom", "=F5>G5"),
        );
        let dv = rule_at(&wb, 0, 6, 5).unwrap();
        assert_eq!(dv.sqref, vec![rng("F5:F6"), rng("F1"), rng("F7")]);
        wb.sheets[0].set_a1("G1", CellValue::Number(5.0));
        let c = |v| check(&wb, 0, 0, 5, &CellValue::Number(v), &vi, None).is_ok();
        assert!(c(6.0) && !c(4.0));
    }

    #[test]
    fn lists_follow_their_cell_and_keep_items_with_commas() {
        let mut wb = Workbook::new();
        let en = Locale::EN_US;
        for (a, v) in [("A1", "x"), ("A2", "y"), ("B1", "z"), ("D2", "B1:B2")] {
            wb.sheets[0].set_a1(a, CellValue::Text(v.into()));
        }
        set_rule(&mut wb, 0, &[rng("F1:G2")], &spec("list", "=A1:A2"));
        let dv = wb.sheets[0].data_validations[0].clone();
        let items = |dv: &DataValidation, at| list_items(&wb, 0, dv, at, &en, None);
        assert_eq!(items(&dv, (0, 5)), ["x", "y"]);
        assert_eq!(items(&dv, (1, 5)), ["y"]);
        assert_eq!(items(&dv, (0, 6)), ["z"]);
        let indirect = DataValidation {
            formula1: Some("INDIRECT(D1)".into()),
            ..dv
        };
        assert_eq!(items(&indirect, (1, 5)), ["z"]);
        let list: Vec<String> = ["1,5", "2", "a \"b\""].map(str::to_owned).to_vec();
        let (formula1, csv) = inline_list(&list);
        assert_eq!(formula1, r#""1,5,2,a ""b""""#);
        assert_eq!(csv.as_deref(), Some(r#""1,5",2,"a ""b""""#));
        let dv = DataValidation {
            formula1: Some(formula1),
            list_csv: csv,
            ..DataValidation::default()
        };
        assert_eq!(inline_items(&dv), Some(list));
        assert_eq!(inline_list(&["a".into(), "b".into()]).1, None);
    }
}
