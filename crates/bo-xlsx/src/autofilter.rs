//! Worksheet AutoFilter (ECMA-376 Part 1, §18.3.1.2 `autoFilter`, §18.3.2 filter elements).
//!
//! Criteria the model represents (`filters` with plain values or date groups,
//! `customFilters`, `top10`, `dynamicFilter`, `colorFilter`, `iconFilter`) are
//! parsed, as is a `sortState` (§18.3.1.92) the writer reproduces byte for byte;
//! anything else (extension elements, extra attributes) is kept as verbatim XML so
//! the element round-trips losslessly.

use crate::xml::{
    a, a_opt, a_raw, a_true, attrs, capture, emit_ordered, fmt_f64, for_children, lname,
    push_unknown, root, take, take_bool, take_f64, take_u32,
};
use crate::Result;
use bo_model::sheet::{
    col_to_letters, AutoFilter, CellRange, CellRef, ColumnFilter, CustomFilter, DateGroup,
    FilterColumn, RawXml, SortCondition, SortState, Worksheet,
};
use bo_opc::xml::XmlReader;
use quick_xml::events::BytesStart;

/// Child sequence of `autoFilter` (§18.3.1.2 CT_AutoFilter).
const AUTOFILTER_SCHEMA: &[&str] = &["filterColumn", "sortState", "extLst"];

/// Read an `autoFilter` element whose start tag `e` was just consumed.
pub(crate) fn read_auto_filter(
    r: &mut XmlReader<'_>,
    e: &BytesStart<'_>,
    empty: bool,
) -> Result<AutoFilter> {
    let mut at = attrs(e);
    let mut af = AutoFilter {
        range: take(&mut at, "ref")
            .and_then(|s| CellRange::parse(&s))
            .unwrap_or_default(),
        attrs: at,
        ..AutoFilter::default()
    };
    if empty {
        return Ok(af);
    }
    let mut prev = String::new();
    let mut unknown: Vec<RawXml> = Vec::new();
    for_children(r, |r, e, empty| {
        let name = lname(e);
        let xml = capture(r, e, empty)?;
        if name == "filterColumn" {
            if let Some(fc) = parse_filter_column(&xml) {
                af.columns.push(fc);
                prev = name;
                return Ok(());
            }
            // Malformed column (no colId): kept verbatim.
        }
        if name == "sortState" && af.sort_state.is_none() {
            if let Some(ss) = parse_sort_state(&xml) {
                // Only a state the writer reproduces exactly is modelled (lossless).
                let mut again = String::new();
                write_sort_state(&mut again, &ss);
                if again == xml {
                    af.sort_state = Some(ss);
                    prev = name;
                    return Ok(());
                }
            }
        }
        push_unknown(&mut unknown, &mut prev, AUTOFILTER_SCHEMA, &name, xml);
        Ok(())
    })?;
    af.unknown = unknown;
    Ok(af)
}

/// §18.3.2.7 filterColumn, from its captured XML. `None` for a malformed column
/// (no `colId`, unknown attributes).
fn parse_filter_column(xml: &str) -> Option<FilterColumn> {
    let mut r = XmlReader::new(xml.as_bytes(), "filterColumn");
    let (e, empty) = root(&mut r).ok()?;
    let mut at = attrs(&e);
    let col_id = take_u32(&mut at, "colId")?;
    let mut fc = FilterColumn {
        col_id,
        hidden_button: take_bool(&mut at, "hiddenButton").unwrap_or(false),
        show_button: take_bool(&mut at, "showButton"),
        filter: ColumnFilter::None,
    };
    if !at.is_empty() {
        return None;
    }
    if !empty {
        let mut raws: Vec<String> = Vec::new();
        for_children(&mut r, |r, e, empty| {
            raws.push(capture(r, e, empty)?);
            Ok(())
        })
        .ok()?;
        fc.filter = match raws.as_slice() {
            [] => ColumnFilter::None,
            [one] => parse_criterion(one).unwrap_or_else(|| ColumnFilter::Raw(one.clone())),
            many => ColumnFilter::Raw(many.concat()),
        };
    }
    Some(fc)
}

/// Parse a captured criterion element; `None` when the model cannot represent it exactly.
fn parse_criterion(xml: &str) -> Option<ColumnFilter> {
    let mut r = XmlReader::new(xml.as_bytes(), "filterColumn");
    let (e, empty) = root(&mut r).ok()?;
    let mut at = attrs(&e);
    // Prefixed (extension) elements are kept raw.
    if e.name().as_ref().contains(':') {
        return None;
    }
    match lname(&e).as_str() {
        // §18.3.2.8 filters / §18.3.2.6 filter
        "filters" => {
            let blank = take_bool(&mut at, "blank").unwrap_or(false);
            if !at.is_empty() {
                return None;
            }
            let mut values = Vec::new();
            let mut groups = Vec::new();
            let mut ok = true;
            if !empty {
                for_children(&mut r, |_, c, _| {
                    let mut ca = attrs(c);
                    match lname(c).as_str() {
                        "filter" => match take(&mut ca, "val") {
                            Some(v) if ca.is_empty() => values.push(v),
                            _ => ok = false,
                        },
                        // §18.3.2.4 dateGroupItem
                        "dateGroupItem" => {
                            let g = DateGroup {
                                year: take_u32(&mut ca, "year").unwrap_or(0),
                                month: take_u32(&mut ca, "month"),
                                day: take_u32(&mut ca, "day"),
                                hour: take_u32(&mut ca, "hour"),
                                minute: take_u32(&mut ca, "minute"),
                                second: take_u32(&mut ca, "second"),
                                grouping: take(&mut ca, "dateTimeGrouping").unwrap_or_default(),
                            };
                            if ca.is_empty() && !g.grouping.is_empty() {
                                groups.push(g);
                            } else {
                                ok = false;
                            }
                        }
                        _ => ok = false,
                    }
                    Ok(())
                })
                .ok()?;
            }
            if !ok {
                return None;
            }
            Some(if groups.is_empty() {
                ColumnFilter::Values { values, blank }
            } else {
                ColumnFilter::DateGroups {
                    values,
                    blank,
                    groups,
                }
            })
        }
        // §18.3.2.5 dynamicFilter
        "dynamicFilter" if empty => {
            let kind = take(&mut at, "type")?;
            let val = take_f64(&mut at, "val");
            let max_val = take_f64(&mut at, "maxVal");
            at.is_empty()
                .then_some(ColumnFilter::Dynamic { kind, val, max_val })
        }
        // §18.3.2.1 colorFilter
        "colorFilter" if empty => {
            let dxf_id = take_u32(&mut at, "dxfId");
            let cell_color = take_bool(&mut at, "cellColor").unwrap_or(true);
            at.is_empty()
                .then_some(ColumnFilter::Color { dxf_id, cell_color })
        }
        // §18.3.2.3 customFilters / §18.3.2.2 customFilter
        "customFilters" => {
            let and = take_bool(&mut at, "and").unwrap_or(false);
            if !at.is_empty() {
                return None;
            }
            let mut conditions = Vec::new();
            let mut ok = true;
            if !empty {
                for_children(&mut r, |_, c, _| {
                    let mut ca = attrs(c);
                    let operator = take(&mut ca, "operator");
                    let val = take(&mut ca, "val").unwrap_or_default();
                    if lname(c) == "customFilter" && ca.is_empty() {
                        conditions.push(CustomFilter { operator, val });
                    } else {
                        ok = false;
                    }
                    Ok(())
                })
                .ok()?;
            }
            ok.then_some(ColumnFilter::Custom { and, conditions })
        }
        // §18.3.2.9 iconFilter
        "iconFilter" if empty => {
            let icon_set = take(&mut at, "iconSet")?;
            let icon_id = take_u32(&mut at, "iconId");
            at.is_empty()
                .then_some(ColumnFilter::Icon { icon_set, icon_id })
        }
        // §18.3.2.10 top10
        "top10" if empty => {
            let top = take_bool(&mut at, "top").unwrap_or(true);
            let percent = take_bool(&mut at, "percent").unwrap_or(false);
            let val = take_f64(&mut at, "val")?;
            let filter_val = take_f64(&mut at, "filterVal");
            at.is_empty().then_some(ColumnFilter::Top10 {
                top,
                percent,
                val,
                filter_val,
            })
        }
        _ => None,
    }
}

/// Parse a verbatim `autoFilter` element (a table part's §18.5.1.2 `table/autoFilter`, kept
/// as XML in the model) into the AutoFilter model; `None` when it is not one.
#[must_use]
pub fn parse_auto_filter_xml(xml: &str) -> Option<AutoFilter> {
    let mut r = XmlReader::new(xml.as_bytes(), "autoFilter");
    let (e, empty) = root(&mut r).ok()?;
    if lname(&e) != "autoFilter" {
        return None;
    }
    read_auto_filter(&mut r, &e, empty).ok()
}

/// Serialize an AutoFilter model back to an `autoFilter` element (§18.3.1.2).
#[must_use]
pub fn auto_filter_xml(af: &AutoFilter) -> String {
    let mut out = String::new();
    write_auto_filter(&mut out, af);
    out
}

/// The hidden built-in name that gives the range of a sheet's filter (§18.2.5 `definedName`).
/// Excel takes the range from it when it saves the workbook as `.xls`, where the filter
/// records have none ([MS-XLS] §2.4.32 AutoFilterInfo).
pub(crate) const FILTER_DATABASE: &str = "_xlnm._FilterDatabase";

/// What [`FILTER_DATABASE`] holds for a sheet with a filter: `'Sheet'!$A$1:$B$9`.
pub(crate) fn filter_database(ws: &Worksheet) -> Option<String> {
    let CellRange { first, last } = ws.auto_filter.as_ref()?.range;
    let cell = |c: CellRef| format!("${}${}", col_to_letters(c.col), u64::from(c.row) + 1);
    let sheet = ws.name.replace('\'', "''");
    Some(format!("'{sheet}'!{}:{}", cell(first), cell(last)))
}

/// Write an `autoFilter` element.
pub(crate) fn write_auto_filter(out: &mut String, af: &AutoFilter) {
    out.push_str("<autoFilter");
    a(out, "ref", &af.range.to_string());
    a_raw(out, &af.attrs);
    if af.columns.is_empty() && af.unknown.is_empty() && af.sort_state.is_none() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    emit_ordered(out, AUTOFILTER_SCHEMA, &af.unknown, |slot, out| {
        if slot == "filterColumn" {
            for fc in &af.columns {
                write_filter_column(out, fc);
            }
        } else if slot == "sortState" {
            if let Some(ss) = &af.sort_state {
                write_sort_state(out, ss);
            }
        }
    });
    out.push_str("</autoFilter>");
}

fn write_filter_column(out: &mut String, fc: &FilterColumn) {
    out.push_str("<filterColumn");
    a(out, "colId", &fc.col_id.to_string());
    a_true(out, "hiddenButton", fc.hidden_button);
    if let Some(b) = fc.show_button {
        a(out, "showButton", if b { "1" } else { "0" });
    }
    if fc.filter == ColumnFilter::None {
        out.push_str("/>");
        return;
    }
    out.push('>');
    match &fc.filter {
        ColumnFilter::None => {}
        ColumnFilter::Values { values, blank } => {
            out.push_str("<filters");
            a_true(out, "blank", *blank);
            if values.is_empty() {
                out.push_str("/>");
            } else {
                out.push('>');
                for v in values {
                    out.push_str("<filter");
                    a(out, "val", v);
                    out.push_str("/>");
                }
                out.push_str("</filters>");
            }
        }
        ColumnFilter::Custom { and, conditions } => {
            out.push_str("<customFilters");
            a_true(out, "and", *and);
            out.push('>');
            for c in conditions {
                out.push_str("<customFilter");
                a_opt(out, "operator", c.operator.as_ref());
                a(out, "val", &c.val);
                out.push_str("/>");
            }
            out.push_str("</customFilters>");
        }
        ColumnFilter::Top10 {
            top,
            percent,
            val,
            filter_val,
        } => {
            out.push_str("<top10");
            if !*top {
                a(out, "top", "0");
            }
            a_true(out, "percent", *percent);
            a(out, "val", &fmt_f64(*val));
            if let Some(fv) = filter_val {
                a(out, "filterVal", &fmt_f64(*fv));
            }
            out.push_str("/>");
        }
        ColumnFilter::DateGroups {
            values,
            blank,
            groups,
        } => {
            out.push_str("<filters");
            a_true(out, "blank", *blank);
            out.push('>');
            for v in values {
                out.push_str("<filter");
                a(out, "val", v);
                out.push_str("/>");
            }
            for g in groups {
                out.push_str("<dateGroupItem");
                a(out, "year", &g.year.to_string());
                a_opt(out, "month", g.month.as_ref());
                a_opt(out, "day", g.day.as_ref());
                a_opt(out, "hour", g.hour.as_ref());
                a_opt(out, "minute", g.minute.as_ref());
                a_opt(out, "second", g.second.as_ref());
                a(out, "dateTimeGrouping", &g.grouping);
                out.push_str("/>");
            }
            out.push_str("</filters>");
        }
        ColumnFilter::Dynamic { kind, val, max_val } => {
            out.push_str("<dynamicFilter");
            a(out, "type", kind);
            if let Some(v) = val {
                a(out, "val", &fmt_f64(*v));
            }
            if let Some(v) = max_val {
                a(out, "maxVal", &fmt_f64(*v));
            }
            out.push_str("/>");
        }
        ColumnFilter::Color { dxf_id, cell_color } => {
            out.push_str("<colorFilter");
            a_opt(out, "dxfId", dxf_id.as_ref());
            if !*cell_color {
                a(out, "cellColor", "0");
            }
            out.push_str("/>");
        }
        ColumnFilter::Icon { icon_set, icon_id } => {
            out.push_str("<iconFilter");
            a(out, "iconSet", icon_set);
            a_opt(out, "iconId", icon_id.as_ref());
            out.push_str("/>");
        }
        ColumnFilter::Raw(xml) => out.push_str(xml),
    }
    out.push_str("</filterColumn>");
}

/// §18.3.1.92 sortState / §18.3.1.91 sortCondition from captured XML; `None` when an
/// attribute or child is not modelled.
pub(crate) fn parse_sort_state(xml: &str) -> Option<SortState> {
    let mut r = XmlReader::new(xml.as_bytes(), "sortState");
    let (e, empty) = root(&mut r).ok()?;
    if e.name().as_ref() != "sortState" {
        return None;
    }
    let mut at = attrs(&e);
    let mut ss = SortState {
        range: CellRange::parse(&take(&mut at, "ref")?)?,
        column_sort: take_bool(&mut at, "columnSort").unwrap_or(false),
        case_sensitive: take_bool(&mut at, "caseSensitive").unwrap_or(false),
        sort_method: take(&mut at, "sortMethod"),
        conditions: Vec::new(),
    };
    if !at.is_empty() {
        return None;
    }
    if !empty {
        let mut ok = true;
        for_children(&mut r, |r, c, empty| {
            let mut ca = attrs(c);
            if c.name().as_ref() != "sortCondition" || !empty {
                ok = false;
                let _ = capture(r, c, empty)?;
                return Ok(());
            }
            let cond = SortCondition {
                descending: take_bool(&mut ca, "descending").unwrap_or(false),
                sort_by: take(&mut ca, "sortBy"),
                range: take(&mut ca, "ref")
                    .and_then(|s| CellRange::parse(&s))
                    .unwrap_or_default(),
                custom_list: take(&mut ca, "customList"),
                dxf_id: take_u32(&mut ca, "dxfId"),
                icon_set: take(&mut ca, "iconSet"),
                icon_id: take_u32(&mut ca, "iconId"),
            };
            if ca.is_empty() {
                ss.conditions.push(cond);
            } else {
                ok = false;
            }
            Ok(())
        })
        .ok()?;
        if !ok {
            return None;
        }
    }
    Some(ss)
}

/// Write a `sortState` (§18.3.1.92) with its `sortCondition` children (§18.3.1.91),
/// attributes in schema order.
pub(crate) fn write_sort_state(out: &mut String, ss: &SortState) {
    out.push_str("<sortState");
    a_true(out, "columnSort", ss.column_sort);
    a_true(out, "caseSensitive", ss.case_sensitive);
    a_opt(out, "sortMethod", ss.sort_method.as_ref());
    a(out, "ref", &ss.range.to_string());
    if ss.conditions.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for c in &ss.conditions {
        out.push_str("<sortCondition");
        a_true(out, "descending", c.descending);
        a_opt(out, "sortBy", c.sort_by.as_ref());
        a(out, "ref", &c.range.to_string());
        a_opt(out, "customList", c.custom_list.as_ref());
        a_opt(out, "dxfId", c.dxf_id.as_ref());
        a_opt(out, "iconSet", c.icon_set.as_ref());
        a_opt(out, "iconId", c.icon_id.as_ref());
        out.push_str("/>");
    }
    out.push_str("</sortState>");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rt(xml: &str) -> (AutoFilter, String) {
        let mut r = XmlReader::new(xml.as_bytes(), "t");
        let (e, empty) = root(&mut r).unwrap();
        let af = read_auto_filter(&mut r, &e, empty).unwrap();
        let mut out = String::new();
        write_auto_filter(&mut out, &af);
        (af, out)
    }

    #[test]
    fn table_filter_xml_round_trips() {
        let xml = r#"<autoFilter ref="B2:D9"><filterColumn colId="1"><filters><filter val="x"/></filters></filterColumn></autoFilter>"#;
        let af = parse_auto_filter_xml(xml).unwrap();
        assert_eq!(af.range, CellRange::parse("B2:D9").unwrap());
        assert_eq!(af.columns[0].col_id, 1);
        assert_eq!(auto_filter_xml(&af), xml);
        assert!(parse_auto_filter_xml("<sortState/>").is_none());
    }

    #[test]
    fn values_custom_top10_and_raw() {
        let xml = r#"<autoFilter ref="A1:D10"><filterColumn colId="0"><filters blank="1"><filter val="Hà Nội"/><filter val="5"/></filters></filterColumn><filterColumn colId="1"><customFilters and="1"><customFilter operator="greaterThan" val="10"/><customFilter operator="lessThanOrEqual" val="20"/></customFilters></filterColumn><filterColumn colId="2"><top10 percent="1" val="10" filterVal="45"/></filterColumn><filterColumn colId="3"><dynamicFilter type="aboveAverage" val="3.5"/></filterColumn><sortState ref="A2:D10"><sortCondition ref="A2:A10"/></sortState></autoFilter>"#;
        let (af, out) = rt(xml);
        assert_eq!(af.range, CellRange::parse("A1:D10").unwrap());
        assert_eq!(
            af.columns[0].filter,
            ColumnFilter::Values {
                values: vec!["Hà Nội".into(), "5".into()],
                blank: true
            }
        );
        assert!(
            matches!(af.columns[1].filter, ColumnFilter::Custom { and: true, ref conditions } if conditions.len() == 2)
        );
        assert_eq!(
            af.columns[2].filter,
            ColumnFilter::Top10 {
                top: true,
                percent: true,
                val: 10.0,
                filter_val: Some(45.0)
            }
        );
        assert_eq!(
            af.columns[3].filter,
            ColumnFilter::Dynamic {
                kind: "aboveAverage".into(),
                val: Some(3.5),
                max_val: None
            }
        );
        assert_eq!(af.unknown.len(), 0);
        let ss = af.sort_state.as_ref().unwrap();
        assert_eq!(ss.range, CellRange::parse("A2:D10").unwrap());
        assert_eq!(ss.conditions.len(), 1);
        assert_eq!(out, xml);
    }

    #[test]
    fn date_groups_dynamic_and_colour_filters() {
        let xml = r#"<autoFilter ref="A1:C5"><filterColumn colId="0"><filters blank="1"><filter val="x"/><dateGroupItem year="2024" month="3" dateTimeGrouping="month"/><dateGroupItem year="2025" dateTimeGrouping="year"/></filters></filterColumn><filterColumn colId="1"><colorFilter dxfId="2"/></filterColumn><filterColumn colId="2"><dynamicFilter type="thisMonth"/></filterColumn></autoFilter>"#;
        let (af, out) = rt(xml);
        match &af.columns[0].filter {
            ColumnFilter::DateGroups {
                values,
                blank,
                groups,
            } => {
                assert_eq!((values.len(), *blank, groups.len()), (1, true, 2));
                assert_eq!((groups[0].year, groups[0].month), (2024, Some(3)));
                assert_eq!(groups[1].grouping, "year");
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(
            af.columns[1].filter,
            ColumnFilter::Color {
                dxf_id: Some(2),
                cell_color: true
            }
        );
        assert!(
            matches!(&af.columns[2].filter, ColumnFilter::Dynamic { kind, .. } if kind == "thisMonth")
        );
        assert_eq!(out, xml);
        // ISO values are not modelled: kept raw.
        let raw = r#"<autoFilter ref="A1:A5"><filterColumn colId="0"><dynamicFilter type="aboveAverage" valIso="2024-01-01T00:00:00"/></filterColumn></autoFilter>"#;
        let (af, out) = rt(raw);
        assert!(matches!(af.columns[0].filter, ColumnFilter::Raw(_)));
        assert_eq!(out, raw);
        let (_, out) = rt(r#"<autoFilter ref="A1:B2"/>"#);
        assert_eq!(out, r#"<autoFilter ref="A1:B2"/>"#);
    }

    // source: ECMA-376 Part 1, §18.3.2.9 iconFilter, §18.3.1.92 sortState, §18.3.1.91 sortCondition
    #[test]
    fn icon_filter_and_sort_state() {
        let xml = r#"<autoFilter ref="A1:C9"><filterColumn colId="1"><iconFilter iconSet="3Arrows" iconId="2"/></filterColumn><filterColumn colId="2"><iconFilter iconSet="3Flags"/></filterColumn><sortState caseSensitive="1" ref="A2:C9"><sortCondition descending="1" sortBy="icon" ref="B2:B9" iconSet="3Arrows" iconId="0"/><sortCondition ref="A2:A9" customList="Thấp,Vừa,Cao"/><sortCondition sortBy="cellColor" ref="C2:C9" dxfId="4"/></sortState></autoFilter>"#;
        let (af, out) = rt(xml);
        assert_eq!(
            af.columns[0].filter,
            ColumnFilter::Icon {
                icon_set: "3Arrows".into(),
                icon_id: Some(2)
            }
        );
        assert_eq!(
            af.columns[1].filter,
            ColumnFilter::Icon {
                icon_set: "3Flags".into(),
                icon_id: None
            }
        );
        let ss = af.sort_state.as_ref().unwrap();
        assert!(ss.case_sensitive && !ss.column_sort);
        assert_eq!(ss.conditions[0].sort_by.as_deref(), Some("icon"));
        assert_eq!(ss.conditions[0].icon_id, Some(0));
        assert!(ss.conditions[0].descending);
        assert_eq!(
            ss.conditions[1].custom_list.as_deref(),
            Some("Thấp,Vừa,Cao")
        );
        assert_eq!(ss.conditions[2].dxf_id, Some(4));
        assert_eq!(out, xml);
        // Left-to-right state; a state with an unmodelled attribute order stays raw.
        let lr = r#"<autoFilter ref="A1:D2"><sortState columnSort="1" ref="B1:D2"><sortCondition ref="B2:D2"/></sortState></autoFilter>"#;
        let (af, out) = rt(lr);
        assert!(af.sort_state.as_ref().unwrap().column_sort);
        assert_eq!(out, lr);
        let odd = r#"<autoFilter ref="A1:D2"><sortState ref="B1:D2" columnSort="1"><sortCondition ref="B2:D2"/></sortState></autoFilter>"#;
        let (af, out) = rt(odd);
        assert!(af.sort_state.is_none());
        assert_eq!(af.unknown.len(), 1);
        assert_eq!(out, odd);
    }
}
