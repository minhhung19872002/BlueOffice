//! Data Validation dialog (ECMA-376 Part 1, §18.3.1.32 `dataValidation`): the rule of a
//! selection in the user's notation, and setting it back without losing what the dialog does
//! not show.
//!
//! Formulas are shown and typed as seen from the active cell; the model writes them for the
//! first cell of the rule.

use super::cmd::{Recalc, Rng};
use super::{input_to_cell_typed, SheetEngine};
use crate::{EngineError, Result};
use bo_model::sheet::{CellRange, CellValue, DataValidation, Workbook, Worksheet};
use bo_sheet::cells::ModelCells;
use bo_sheet::numfmt::{
    format_number, parse_typed_date, parse_typed_number, FormatOptions, Locale,
};
use bo_sheet::validation::{self as dv, Rejection, ValidationSpec};
use serde_json::{json, Value};

/// Longest text of an inline list (§18.3.1.32: a string literal of a formula).
const MAX_LIST_TEXT: usize = 255;

/// How the rules of a sheet cover a selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Coverage {
    /// No cell has a rule.
    None,
    /// Every cell has the same rule.
    All,
    /// Some cells have a rule, always the same.
    Part,
    /// There are different rules.
    Mixed,
}

impl Coverage {
    fn name(self) -> &'static str {
        match self {
            Coverage::None => "none",
            Coverage::All => "all",
            Coverage::Part => "part",
            Coverage::Mixed => "mixed",
        }
    }
}

/// What makes two rules the same settings: everything but where they apply. The formulas are
/// written for a cell in the middle of the sheet, so that relative references compare.
fn settings(rule: &DataValidation) -> DataValidation {
    let from = dv::origin(rule);
    let far = |f: &Option<String>| f.as_deref().map(|f| dv::rebase(f, from, (524_288, 8_192)));
    let or = |v: &Option<String>, default: &str| v.clone().filter(|v| v != default);
    DataValidation {
        sqref: Vec::new(),
        kind: or(&rule.kind, "none"),
        operator: or(&rule.operator, "between"),
        error_style: or(&rule.error_style, "stop"),
        formula1: far(&rule.formula1),
        formula2: far(&rule.formula2),
        attrs: (rule.attrs.iter())
            .filter(|(k, _)| k != "xr:uid")
            .cloned()
            .collect(),
        ext: false,
        ..rule.clone()
    }
}

fn intersects(a: CellRange, b: CellRange) -> bool {
    a.first.row <= b.last.row
        && b.first.row <= a.last.row
        && a.first.col <= b.last.col
        && b.first.col <= a.last.col
}

/// How `ranges` are covered, and the index of the rule to show: the active cell's, else the
/// first one found.
fn survey(ws: &Worksheet, ranges: &[CellRange], at: (u32, u32)) -> (Coverage, Option<usize>) {
    let mut open = ranges.to_vec();
    let mut found: Vec<(usize, DataValidation)> = Vec::new();
    let mut shown = None;
    // Later rules win over earlier ones (`rule_at`).
    for (i, rule) in ws.data_validations.iter().enumerate().rev() {
        if !(open.iter()).any(|o| rule.sqref.iter().any(|r| intersects(*o, *r))) {
            continue;
        }
        let here = bo_model::sheet::CellRef::new(at.0, at.1);
        if shown.is_none() && rule.sqref.iter().any(|r| r.contains(here)) {
            shown = Some(i);
        }
        open = dv::without(&open, &rule.sqref);
        let key = settings(rule);
        if found.iter().all(|(_, k)| *k != key) {
            found.push((i, key));
        }
    }
    let coverage = match (found.len(), open.is_empty()) {
        (0, _) => Coverage::None,
        (1, true) => Coverage::All,
        (1, false) => Coverage::Part,
        _ => Coverage::Mixed,
    };
    (coverage, shown.or_else(|| found.first().map(|(i, _)| *i)))
}

/// What separates typed list items: the decimal comma makes it the semicolon.
fn separator(locale: &Locale) -> char {
    if locale.decimal == ',' {
        ';'
    } else {
        ','
    }
}

/// A formula of a rule as the dialog shows it: a constant in the user's notation, a list as
/// its items, anything else with `=`.
fn shown_text(f: &str, kind: &str, locale: &Locale, date1904: bool) -> String {
    let Ok(n) = f.trim().parse::<f64>() else {
        return format!("={f}");
    };
    let options = FormatOptions {
        locale: *locale,
        date1904,
    };
    let as_code = |code: &str| format_number(n, code, &options).text;
    match kind {
        "date" if n >= 0.0 && n.fract() == 0.0 => as_code(locale.short_date),
        "date" if n >= 0.0 => as_code(&format!("{} {}", locale.short_date, locale.long_time)),
        "time" if (0.0..1.0).contains(&n) => as_code(locale.long_time),
        _ => format!("{n}").replace('.', &locale.decimal.to_string()),
    }
}

/// Both formulas of `rule` as shown in cell `at`.
fn shown_texts(
    rule: &DataValidation,
    at: (u32, u32),
    locale: &Locale,
    date1904: bool,
) -> (String, String) {
    let kind = rule.kind.as_deref().unwrap_or("none");
    let text = |f: Option<&String>| {
        f.map_or_else(String::new, |f| {
            let f = dv::rebase(f, dv::origin(rule), at);
            shown_text(&f, kind, locale, date1904)
        })
    };
    let first = match dv::inline_items(rule).filter(|_| kind == "list") {
        Some(items) => items.join(&separator(locale).to_string()),
        None => text(rule.formula1.as_ref()),
    };
    (first, text(rule.formula2.as_ref()))
}

/// Why a rule cannot be set, with the field to go back to.
fn problem(code: &str, field: &str) -> Value {
    json!({ "ok": false, "problem": code, "field": field })
}

/// A typed threshold → the formula stored for it.
fn threshold(
    text: &str,
    kind: &str,
    locale: &Locale,
    date1904: bool,
) -> std::result::Result<String, &'static str> {
    let t = text.trim();
    if t.is_empty() {
        return Err("missing");
    }
    if t.starts_with('=') {
        return formula(t);
    }
    let date = || parse_typed_date(t, locale, date1904).map(|d| d.serial);
    let number = || parse_typed_number(t, locale).map(|n| n.value);
    let n = match kind {
        "date" | "time" => date().or_else(number).filter(|n| *n >= 0.0),
        _ => number(),
    };
    let Some(n) = n else {
        return Err(match kind {
            "date" => "notDate",
            "time" => "notTime",
            _ => "notNumber",
        });
    };
    match kind {
        "whole" | "textLength" if n.fract() != 0.0 => Err("notWhole"),
        "textLength" if n < 0.0 => Err("notWhole"),
        _ => Ok(format!("{n}")),
    }
}

/// A typed formula (with `=`), checked and in the notation of the file.
fn formula(typed: &str) -> std::result::Result<String, &'static str> {
    let f = typed.trim_start_matches('=').trim();
    if f.is_empty() {
        return Err("missing");
    }
    bo_formula::parse(f)
        .map(|_| f.to_owned())
        .map_err(|_| "badFormula")
}

impl SheetEngine {
    /// Why typing `input` in a cell goes against its data validation, if it does and the rule
    /// says so (`showErrorMessage`).
    pub(super) fn refusal(
        &self,
        sheet: usize,
        row: u32,
        col: u32,
        input: &str,
    ) -> Result<Option<Rejection>> {
        let wb = self.wb()?;
        let ws = self.sheet(sheet)?;
        if input.starts_with('=') {
            return Ok(None);
        }
        if dv::rule_at(wb, sheet, row, col).is_none_or(|r| !r.show_error_message) {
            return Ok(None);
        }
        let now = self.live.now();
        let locale = self.locale;
        let old = ws.cell(row, col);
        let cell = input_to_cell_typed(input, old, &locale, wb.date1904, now).0;
        let value = cell.map_or(CellValue::Empty, |c| {
            if c.formula.is_some() {
                CellValue::Empty
            } else {
                c.value
            }
        });
        Ok(dv::check(wb, sheet, row, col, &value, &locale, now).err())
    }

    /// `validationRules`: `{ coverage, rule }`.
    pub(super) fn validation_rules(
        &self,
        sheet: usize,
        ranges: &[Rng],
        at: (u32, u32),
    ) -> Result<Value> {
        let wb = self.wb()?;
        let ws = self.sheet(sheet)?;
        let ranges: Vec<CellRange> = ranges.iter().map(|r| r.range()).collect();
        let (coverage, shown) = survey(ws, &ranges, at);
        let rule = shown.map(|i| {
            let r = &ws.data_validations[i];
            let (formula1, formula2) = shown_texts(r, at, &self.locale, wb.date1904);
            json!({
                "kind": r.kind.as_deref().unwrap_or("none"),
                "operator": r.operator.as_deref().unwrap_or("between"),
                "formula1": formula1,
                "formula2": formula2,
                "allowBlank": r.allow_blank,
                "inCellDropdown": !r.show_drop_down,
                "showInput": r.show_input_message,
                "promptTitle": r.prompt_title.as_deref().unwrap_or(""),
                "prompt": r.prompt.as_deref().unwrap_or(""),
                "showError": r.show_error_message,
                "errorStyle": r.error_style.as_deref().unwrap_or("stop"),
                "errorTitle": r.error_title.as_deref().unwrap_or(""),
                "error": r.error.as_deref().unwrap_or(""),
            })
        });
        Ok(json!({ "coverage": coverage.name(), "rule": rule }))
    }

    /// `setValidationRule`: `{ ok: true }` or `{ ok: false, problem, field }`, when nothing
    /// was changed.
    pub(super) fn set_validation_rule(
        &mut self,
        sheet: usize,
        ranges: &[Rng],
        at: (u32, u32),
        spec: &ValidationSpec,
        same: bool,
        confirmed: bool,
    ) -> Result<Value> {
        let wb = self.wb()?;
        let ws = self.sheet(sheet)?;
        let locale = self.locale;
        let selected: Vec<CellRange> = ranges.iter().map(|r| r.range()).collect();
        if selected.is_empty() {
            return Err(EngineError::Sheet("no cells selected".into()));
        }
        let (coverage, shown) = survey(ws, &selected, at);
        let old = shown
            .filter(|_| coverage != Coverage::Mixed)
            .map(|i| ws.data_validations[i].clone());
        let built = build(spec, old.as_ref(), at, &locale, wb.date1904);
        let mut rule = match built {
            Ok(rule) => rule,
            Err((code, field)) => return Ok(problem(code, field)),
        };
        if let Some(rule) = &rule {
            if let Some((code, field)) = doubt(wb, sheet, rule, at, self.live.now()) {
                if !(confirmed && code == "error") {
                    return Ok(problem(code, field));
                }
            }
        }
        // The cells the rule goes to: the selection, and those with the settings shown.
        let mut cells = selected;
        if let Some(key) = old.as_ref().filter(|_| same).map(settings) {
            for r in &ws.data_validations {
                if settings(r) == key {
                    cells.extend(&r.sqref);
                }
            }
        }
        let cells = dv::disjoint(&cells);
        if let Some(rule) = &mut rule {
            let first = (cells[0].first.row, cells[0].first.col);
            for f in [&mut rule.formula1, &mut rule.formula2] {
                if let Some(f) = f {
                    *f = dv::rebase(f, at, first);
                }
            }
            rule.sqref.clone_from(&cells);
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            let ws = &mut wb.sheets[sheet];
            dv::cut_rules(ws, &cells);
            let Some(mut rule) = rule else {
                return Ok(json!({ "ok": true }));
            };
            let key = settings(&rule);
            // Cells with the same settings are one rule.
            if let Some(r) = (ws.data_validations.iter_mut()).find(|r| settings(r) == key) {
                r.sqref.extend(&rule.sqref);
                return Ok(json!({ "ok": true }));
            }
            // `xr:uid` names one rule: what is left of the old one keeps it.
            let uid = |r: &DataValidation| r.attrs.iter().find(|(k, _)| k == "xr:uid").cloned();
            if let Some(id) = uid(&rule) {
                if ws
                    .data_validations
                    .iter()
                    .any(|r| uid(r) == Some(id.clone()))
                {
                    rule.attrs.retain(|(k, _)| k != "xr:uid");
                }
            }
            ws.data_validations.push(rule);
            Ok(json!({ "ok": true }))
        })
    }
}

/// The rule of `spec` with its formulas as seen from `at`, taking from `old` (the rule that was
/// shown) what the dialog does not have and the formulas that were not touched. `Err`: the
/// problem and its field.
fn build(
    spec: &ValidationSpec,
    old: Option<&DataValidation>,
    at: (u32, u32),
    locale: &Locale,
    date1904: bool,
) -> std::result::Result<Option<DataValidation>, (&'static str, &'static str)> {
    const F1: &str = "formula1";
    const F2: &str = "formula2";
    let kind = spec.kind.as_str();
    let two = !matches!(kind, "none" | "list" | "custom")
        && matches!(
            spec.operator.as_deref(),
            None | Some("between" | "notBetween")
        );
    // `rule_of` reads the messages and flags; the formulas are read here.
    let mut plain = ValidationSpec {
        formula1: "=0".into(),
        formula2: None,
        ..spec.clone()
    };
    if kind == "none" {
        plain.operator = None;
    }
    let Ok(rule) = dv::rule_of(&plain, &[]) else {
        return Err(("missing", F1));
    };
    let Some(mut rule) = rule else {
        return Ok(None);
    };
    let kept = old.filter(|o| o.kind.as_deref().unwrap_or("none") == kind);
    let was = kept.map(|o| shown_texts(o, at, locale, date1904));
    if let Some(o) = old {
        rule.attrs.clone_from(&o.attrs);
    }
    if kind == "none" {
        rule.formula1 = None;
        rule.kind = kept.and_then(|o| o.kind.clone());
        return Ok(Some(rule));
    }
    let kept_formula = |f: &Option<String>, o: &DataValidation| {
        f.as_deref().map(|f| dv::rebase(f, dv::origin(o), at))
    };
    let typed1 = spec.formula1.trim();
    match (kept, &was) {
        (Some(o), Some((one, _))) if one.trim() == typed1 && o.formula1.is_some() => {
            rule.formula1 = kept_formula(&o.formula1, o);
            rule.list_csv.clone_from(&o.list_csv);
        }
        _ if kind == "list" && !typed1.starts_with('=') => {
            let sep = separator(locale);
            // Commas also separate when there is no semicolon.
            let sep = if typed1.contains(sep) { sep } else { ',' };
            let items: Vec<String> = (typed1.split(sep))
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            if items.is_empty() {
                return Err(("missing", F1));
            }
            let (formula, csv) = dv::inline_list(&items);
            if items.join(",").chars().count() > MAX_LIST_TEXT {
                return Err(("listTooLong", F1));
            }
            rule.formula1 = Some(formula);
            rule.list_csv = csv;
        }
        _ if kind == "list" || kind == "custom" => {
            let text = if typed1.is_empty() || typed1.starts_with('=') {
                typed1.to_owned()
            } else {
                format!("={typed1}")
            };
            rule.formula1 = Some(local_formula(&text, locale).map_err(|p| (p, F1))?);
        }
        _ => {
            let f = threshold(&localized(typed1, locale), kind, locale, date1904);
            rule.formula1 = Some(f.map_err(|p| (p, F1))?);
        }
    }
    if two {
        let typed2 = spec.formula2.as_deref().unwrap_or("").trim();
        rule.formula2 = match (kept, &was) {
            (Some(o), Some((_, two))) if two.trim() == typed2 && o.formula2.is_some() => {
                kept_formula(&o.formula2, o)
            }
            _ => {
                let f = threshold(&localized(typed2, locale), kind, locale, date1904);
                Some(f.map_err(|p| (p, F2))?)
            }
        };
    }
    rule.ext = [&rule.formula1, &rule.formula2]
        .into_iter()
        .flatten()
        .any(|f| names_sheet(f));
    Ok(Some(rule))
}

/// A typed formula in the notation of the file (`;` and decimal commas read as the user's).
fn localized(typed: &str, locale: &Locale) -> String {
    if typed.starts_with('=') {
        bo_formula::localized_input(typed, locale.decimal).unwrap_or_else(|| typed.to_owned())
    } else {
        typed.to_owned()
    }
}

fn local_formula(typed: &str, locale: &Locale) -> std::result::Result<String, &'static str> {
    formula(&localized(typed, locale))
}

/// A formula with a reference that names a sheet is kept in the worksheet extension
/// ([MS-XLSX] x14 `CT_DataValidation`).
fn names_sheet(f: &str) -> bool {
    let mut found = false;
    if let Ok(e) = bo_formula::parse(f) {
        let _ = e.map(&mut |e| {
            found |= matches!(&e, bo_formula::Expr::Ref(r) if r.sheet.is_some());
            e
        });
    }
    found
}

/// What is wrong with the values of a rule whose formulas can be read: `order` (the first is
/// above the second), `listShape` (a list of more than one row and column, or of no cells),
/// `error` (its value is an error now, which may be meant).
fn doubt(
    wb: &Workbook,
    sheet: usize,
    rule: &DataValidation,
    at: (u32, u32),
    now: Option<f64>,
) -> Option<(&'static str, &'static str)> {
    let cells = ModelCells::new(wb, now);
    let value = |f: &str| cells.eval_at(sheet, f, at, at.0, at.1);
    let one = rule.formula1.as_deref()?;
    if rule.kind.as_deref() == Some("list") {
        if dv::inline_items(rule).is_some() {
            return None;
        }
        return match cells.area_at(sheet, one, at, at.0, at.1) {
            Some((_, r)) if r.first.row == r.last.row || r.first.col == r.last.col => None,
            Some(_) => Some(("listShape", "formula1")),
            // A table name stands for its rows.
            None if bo_sheet::cells::resolve_ref(wb, sheet, one).is_some() => None,
            None if value(one).first().is_error() => Some(("error", "formula1")),
            None => Some(("listShape", "formula1")),
        };
    }
    let a = value(one);
    if a.first().is_error() {
        return Some(("error", "formula1"));
    }
    let two = rule.formula2.as_deref()?;
    let b = value(two);
    if b.first().is_error() {
        return Some(("error", "formula2"));
    }
    match (a.first().as_number(), b.first().as_number()) {
        (Ok(a), Ok(b)) if a > b => Some(("order", "formula2")),
        _ => None,
    }
}

#[cfg(test)]
#[path = "validation_cmd_tests.rs"]
mod tests;
