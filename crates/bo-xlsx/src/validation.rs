//! Data validation rules of a worksheet as other spreadsheets store them (ECMA-376 Part 1,
//! §18.3.1.32 `dataValidation`; [MS-XLSX] x14 `CT_DataValidation` in the worksheet `extLst`).
//!
//! * A rule whose formulas name another sheet is kept in `x14:dataValidations`
//!   ([`DataValidation::ext`]).
//! * An inline list with items the comma cannot separate (`1,5`) is an `x12ac:list` in an
//!   `mc:AlternateContent`, with the comma separated text as its fallback
//!   ([`DataValidation::list_csv`]).
//! * The formulas are written for the top-left corner of the box round all ranges of the rule,
//!   which need not be a cell of the rule. The model writes them for the first cell of the
//!   first range; [`from_file`] and [`for_file`] convert.

use crate::cf_ext::{split_ext, XNode};
use crate::xml::{a, a_opt, a_raw, a_true, attrs, for_children, lname, read_text, take, take_bool};
use crate::Result;
use bo_model::sheet::{sqref_to_string, CellRange, CellRef, DataValidation, RawAttr, Worksheet};
use bo_opc::xml::{escape, XmlReader};
use std::borrow::Cow;
use std::fmt::Write as _;

/// `ext/@uri` of `x14:dataValidations` in a worksheet `extLst`.
const EXT_DV: &str = "{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}";
const X14_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const XM_NS: &str = "http://schemas.microsoft.com/office/excel/2006/main";
const X12AC_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2011/1/ac";
const MC_NS: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";

/// The top-left corner of the box round `sqref`.
fn corner(sqref: &[CellRange]) -> Option<CellRef> {
    let row = sqref.iter().map(|r| r.first.row).min()?;
    let col = sqref.iter().map(|r| r.first.col).min()?;
    Some(CellRef::new(row, col))
}

/// The formulas of `dv` written for `to` instead of `from`. `None`: a relative reference
/// would leave the sheet.
fn moved(dv: &DataValidation, from: CellRef, to: CellRef) -> Option<DataValidation> {
    let (dr, dc) = (
        i64::from(to.row) - i64::from(from.row),
        i64::from(to.col) - i64::from(from.col),
    );
    let mut out = dv.clone();
    for f in [&mut out.formula1, &mut out.formula2].into_iter().flatten() {
        let Ok(expr) = bo_formula::parse(f) else {
            continue;
        };
        let next = bo_formula::offset_relative(&expr, dr, dc);
        if next != expr {
            let text = bo_formula::format(&next);
            if text.matches("#REF!").count() > f.matches("#REF!").count() {
                return None;
            }
            *f = text;
        }
    }
    Some(out)
}

/// A rule as read: its formulas written for the first cell of its first range.
fn from_file(dv: DataValidation) -> DataValidation {
    match (corner(&dv.sqref), dv.sqref.first().map(|r| r.first)) {
        (Some(c), Some(f)) if c != f => moved(&dv, c, f).unwrap_or(dv),
        _ => dv,
    }
}

/// A rule as it is written: its formulas for the corner of its ranges, or a rule for each
/// range when they cannot be written for it.
fn for_file(dv: &DataValidation) -> Vec<Cow<'_, DataValidation>> {
    let (Some(c), Some(f)) = (corner(&dv.sqref), dv.sqref.first().map(|r| r.first)) else {
        return vec![Cow::Borrowed(dv)];
    };
    if c == f {
        return vec![Cow::Borrowed(dv)];
    }
    if let Some(d) = moved(dv, f, c) {
        return vec![Cow::Owned(d)];
    }
    let parts = dv.sqref.iter().enumerate().map(|(i, r)| {
        let mut d = moved(dv, f, r.first).unwrap_or_else(|| dv.clone());
        d.sqref = vec![*r];
        if i > 0 {
            // `xr:uid` names one rule.
            d.attrs.retain(|(k, _)| k != "xr:uid");
        }
        Cow::Owned(d)
    });
    parts.collect()
}

/// The attributes both schemas have in common, taken out of `at`.
fn from_attrs(mut at: Vec<RawAttr>) -> DataValidation {
    let mut dv = DataValidation {
        kind: take(&mut at, "type"),
        operator: take(&mut at, "operator"),
        allow_blank: take_bool(&mut at, "allowBlank").unwrap_or(false),
        show_input_message: take_bool(&mut at, "showInputMessage").unwrap_or(false),
        show_error_message: take_bool(&mut at, "showErrorMessage").unwrap_or(false),
        show_drop_down: take_bool(&mut at, "showDropDown").unwrap_or(false),
        error_style: take(&mut at, "errorStyle"),
        error_title: take(&mut at, "errorTitle"),
        error: take(&mut at, "error"),
        prompt_title: take(&mut at, "promptTitle"),
        prompt: take(&mut at, "prompt"),
        ..DataValidation::default()
    };
    dv.attrs = at;
    dv
}

/// §18.3.1.32 dataValidation.
pub(crate) fn read(
    r: &mut XmlReader<'_>,
    e: &quick_xml::events::BytesStart<'_>,
    empty: bool,
) -> Result<DataValidation> {
    let mut at = attrs(e);
    let sqref = CellRange::parse_sqref(&take(&mut at, "sqref").unwrap_or_default());
    let mut dv = DataValidation {
        sqref,
        ..from_attrs(at)
    };
    if !empty {
        for_children(r, |r, e, empty| {
            if lname(e) == "AlternateContent" && !empty {
                // mc:Choice (x12ac:list) and mc:Fallback (formula1).
                return for_children(r, |r, e, empty| {
                    if empty || !matches!(lname(e).as_str(), "Choice" | "Fallback") {
                        return Ok(());
                    }
                    for_children(r, |r, e, empty| read_formula(r, e, empty, &mut dv))
                });
            }
            read_formula(r, e, empty, &mut dv)
        })?;
    }
    Ok(from_file(dv))
}

/// `formula1` / `formula2` (CT_Formula text) or `x12ac:list`.
fn read_formula(
    r: &mut XmlReader<'_>,
    e: &quick_xml::events::BytesStart<'_>,
    empty: bool,
    dv: &mut DataValidation,
) -> Result<()> {
    if empty {
        return Ok(());
    }
    match lname(e).as_str() {
        "formula1" => dv.formula1 = Some(bo_formula::from_storage(&read_text(r)?)),
        "formula2" => dv.formula2 = Some(bo_formula::from_storage(&read_text(r)?)),
        "list" => dv.list_csv = Some(read_text(r)?),
        _ => {}
    }
    Ok(())
}

/// [MS-XLSX] x14 `CT_DataValidation`. `None`: something in it is not understood.
fn read_ext(n: &XNode) -> Option<DataValidation> {
    if n.local != "dataValidation" {
        return None;
    }
    let mut dv = from_attrs(n.attrs.clone());
    dv.ext = true;
    for c in &n.children {
        let formula = || Some(bo_formula::from_storage(c.child("f")?.text.trim()));
        match c.local.as_str() {
            "formula1" => dv.formula1 = Some(formula()?),
            "formula2" => dv.formula2 = Some(formula()?),
            "sqref" => dv.sqref = CellRange::parse_sqref(c.text.trim()),
            _ => return None,
        }
    }
    (!dv.sqref.is_empty()).then(|| from_file(dv))
}

/// Moves the `x14:dataValidations` of the worksheet's raw `extLst` into its rules. An
/// extension that is not understood stays as it is.
pub(crate) fn extract(ws: &mut Worksheet) {
    let Some(i) = (ws.unknown.iter()).position(|u| u.after == "extLst" && u.xml.contains(EXT_DV))
    else {
        return;
    };
    let Some((exts, rest)) = split_ext(&ws.unknown[i].xml, EXT_DV) else {
        return;
    };
    let mut rules = Vec::new();
    for list in exts.iter().flat_map(|e| &e.children) {
        let plain = (list.attrs.iter()).all(|(k, _)| k == "count" || k.starts_with("xmlns"));
        if list.local != "dataValidations" || !plain {
            return;
        }
        for n in &list.children {
            let Some(dv) = read_ext(n) else { return };
            rules.push(dv);
        }
    }
    if rules.is_empty() {
        return;
    }
    ws.data_validations.extend(rules);
    match rest {
        Some(xml) => ws.unknown[i].xml = xml,
        None => {
            ws.unknown.remove(i);
        }
    }
}

fn write_attrs(out: &mut String, dv: &DataValidation) {
    a_opt(out, "type", dv.kind.as_ref());
    a_opt(out, "errorStyle", dv.error_style.as_ref());
    a_opt(out, "operator", dv.operator.as_ref());
    a_true(out, "allowBlank", dv.allow_blank);
    a_true(out, "showDropDown", dv.show_drop_down);
    a_true(out, "showInputMessage", dv.show_input_message);
    a_true(out, "showErrorMessage", dv.show_error_message);
    a_opt(out, "errorTitle", dv.error_title.as_ref());
    a_opt(out, "error", dv.error.as_ref());
    a_opt(out, "promptTitle", dv.prompt_title.as_ref());
    a_opt(out, "prompt", dv.prompt.as_ref());
}

fn formulas(dv: &DataValidation) -> impl Iterator<Item = (&'static str, String)> + '_ {
    [("formula1", &dv.formula1), ("formula2", &dv.formula2)]
        .into_iter()
        .filter_map(|(k, f)| Some((k, escape(&bo_formula::to_storage(f.as_ref()?)))))
}

/// §18.3.1.33 dataValidations, without the rules of the extension.
pub(crate) fn write(out: &mut String, ws: &Worksheet) {
    let rules: Vec<_> = (ws.data_validations.iter())
        .filter(|d| !d.ext)
        .flat_map(for_file)
        .collect();
    if rules.is_empty() {
        return;
    }
    out.push_str("<dataValidations");
    a(out, "count", &rules.len().to_string());
    a_raw(out, &ws.data_validations_attrs);
    out.push('>');
    for dv in &rules {
        out.push_str("<dataValidation");
        write_attrs(out, dv);
        a(out, "sqref", &sqref_to_string(&dv.sqref));
        a_raw(out, &dv.attrs);
        out.push('>');
        for (name, f) in formulas(dv) {
            let formula = format!("<{name}>{f}</{name}>");
            match dv.list_csv.as_deref().filter(|_| name == "formula1") {
                Some(csv) => {
                    let _ = write!(
                        out,
                        "<mc:AlternateContent xmlns:x12ac=\"{X12AC_NS}\" xmlns:mc=\"{MC_NS}\"><mc:Choice Requires=\"x12ac\"><x12ac:list>{}</x12ac:list></mc:Choice><mc:Fallback>{formula}</mc:Fallback></mc:AlternateContent>",
                        escape(csv)
                    );
                }
                None => out.push_str(&formula),
            }
        }
        out.push_str("</dataValidation>");
    }
    out.push_str("</dataValidations>");
}

/// The worksheet `ext` with the rules kept in the extension.
pub(crate) fn sheet_ext(ws: &Worksheet) -> Option<String> {
    let rules: Vec<_> = (ws.data_validations.iter())
        .filter(|d| d.ext)
        .flat_map(for_file)
        .collect();
    if rules.is_empty() {
        return None;
    }
    let mut out = format!(
        "<ext uri=\"{EXT_DV}\" xmlns:x14=\"{X14_NS}\"><x14:dataValidations count=\"{}\" xmlns:xm=\"{XM_NS}\">",
        rules.len()
    );
    for dv in &rules {
        out.push_str("<x14:dataValidation");
        write_attrs(&mut out, dv);
        a_raw(&mut out, &dv.attrs);
        out.push('>');
        for (name, f) in formulas(dv) {
            let _ = write!(out, "<x14:{name}><xm:f>{f}</xm:f></x14:{name}>");
        }
        let _ = write!(
            out,
            "<xm:sqref>{}</xm:sqref></x14:dataValidation>",
            sqref_to_string(&dv.sqref)
        );
    }
    out.push_str("</x14:dataValidations></ext>");
    Some(out)
}
