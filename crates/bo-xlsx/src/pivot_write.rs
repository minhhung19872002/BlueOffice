//! PivotTable writer (ECMA-376 Part 1, §18.10): pivot cache definition
//! (§18.10.1.67), pivot cache records (§18.10.1.68) and pivot table definition
//! (§18.10.1.73) parts for new and refreshed pivots.
//!
//! The generated parts describe the report BlueSheet writes into the sheet
//! (layout, subtotals, grand totals, `rowItems` / `colItems`, filters, "show
//! values as", style); `refreshOnLoad` asks consumers to rebuild their own
//! layout from the cache when the file is opened. Settings that only exist in
//! the Office 2010 schema (`fillDownLabels`, the newer "show values as"
//! calculations) are written as `x14` extensions ([MS-XLSX] `CT_PivotFieldExtension`, `CT_DataField` x14).

use crate::pivot::{date_field, iso_to_serial_in, serial_to_iso_in};
use crate::styles::SML_NS;
use crate::xml::{a, fmt_f64};
use bo_model::sheet::{
    CellValue, PivotAxisItem, PivotCache, PivotCacheField, PivotFieldFilter, PivotFieldGroup,
    PivotFilterType, PivotGroupBy, PivotItemKey, PivotLayout, PivotShowAs, PivotSort, PivotTable,
    Stylesheet,
};
use bo_opc::xml::escape;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Pivot table part content type (§12.3.11).
pub const CT_PIVOT_TABLE: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotTable+xml";
/// Pivot cache definition part content type (§12.3.12).
pub const CT_PIVOT_CACHE_DEFINITION: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheDefinition+xml";
/// Pivot cache records part content type (§12.3.13).
pub const CT_PIVOT_CACHE_RECORDS: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.pivotCacheRecords+xml";
/// Relationship types (§12.3.11–13).
pub const REL_PIVOT_TABLE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotTable";
/// Relationship type of the pivot cache definition part.
pub const REL_PIVOT_CACHE_DEFINITION: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheDefinition";
/// Relationship type of the pivot cache records part.
pub const REL_PIVOT_CACHE_RECORDS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/pivotCacheRecords";

const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const X14_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
/// `ext/@uri` of `x14:pivotField` and `x14:dataField` ([MS-XLSX] extLst extension URIs).
const EXT_PIVOT_FIELD: &str = "{2946ED86-A175-432a-8AC1-64E0C546D7DE}";
/// `ext/@uri` of `x14:pivotTableDefinition` ([MS-XLSX] extLst extension URIs).
const EXT_PIVOT_TABLE: &str = "{962EF5D1-5CA2-4c93-8EF4-DBF5C05439D2}";
const EXT_DATA_FIELD: &str = "{E15A36E0-9728-4e99-A89B-3F7291B0FE68}";
/// `ext/@uri` of `x14:pivotCacheDefinition` ([MS-XLSX] extLst extension URIs).
const EXT_CACHE_DEFINITION: &str = "{725AE2AE-9491-48be-B2B4-4EB974FC3084}";
/// `ext/@uri` of `x15:timelinePivotCacheDefinition` ([MS-XLSX] extLst extension URIs).
const EXT_TIMELINE_CACHE_DEFINITION: &str = "{A2CB5862-8E78-49c6-8D9D-AF26E26ADB89}";
const X15_NS: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";
const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// Index of each shared item of a field by grouping key.
fn item_index(items: &[CellValue]) -> HashMap<PivotItemKey, usize> {
    let mut m = HashMap::with_capacity(items.len());
    for (i, v) in items.iter().enumerate() {
        m.entry(PivotItemKey::of(v)).or_insert(i);
    }
    m
}

/// One shared item / inline record value (§18.10.1.90 children).
fn item_xml(out: &mut String, v: &CellValue, calculated: bool) {
    match v {
        CellValue::Empty => out.push_str("<m/>"),
        CellValue::Number(n) => {
            let _ = write!(out, "<n v=\"{}\"/>", fmt_f64(*n));
        }
        CellValue::Bool(b) => {
            let _ = write!(out, "<b v=\"{}\"/>", u8::from(*b));
        }
        CellValue::Error(e) => {
            let _ = write!(out, "<e v=\"{}\"/>", escape(e.as_str()));
        }
        CellValue::Date(d) => {
            let _ = write!(out, "<d v=\"{}\"/>", escape(d));
        }
        other => {
            let t = other.as_text().unwrap_or_default();
            // §18.10.1.85 s/@f: a calculated item; its pivot table does not open without the mark.
            let f = if calculated { " f=\"1\"" } else { "" };
            let _ = write!(out, "<s v=\"{}\"{f}/>", escape(&t));
        }
    }
}

/// Items of a date field as dates (`d`, §18.10.1.21); serials are in the workbook's date
/// system (§18.17.4.1). `None`: not all are dates (or blank) a file can hold. Unless `grouped`,
/// each must come back as the same number (a file keeps whole seconds), as items are told apart
/// by their value.
fn as_dates(items: &[CellValue], date1904: bool, grouped: bool) -> Option<Vec<CellValue>> {
    // From 1900-03-01, where the two date systems agree, or a time alone.
    let days = if date1904 {
        0.0..2_957_004.0
    } else {
        61.0..2_958_466.0
    };
    let date = |v: &CellValue| match v {
        CellValue::Number(_) if grouped => true,
        CellValue::Number(n) => {
            (days.contains(n) || (0.0..1.0).contains(n))
                && iso_to_serial_in(&serial_to_iso_in(*n, date1904), date1904) == Some(*n)
        }
        CellValue::Date(_) | CellValue::Empty => true,
        _ => false,
    };
    if !items.iter().all(date) && !grouped {
        return None;
    }
    let dates = items
        .iter()
        .map(|v| match v {
            CellValue::Number(n) => CellValue::Date(serial_to_iso_in(*n, date1904)),
            o => o.clone(),
        })
        .collect();
    Some(dates)
}

/// `sharedItems` (§18.10.1.90) with the type flags of its items.
fn shared_items_xml(out: &mut String, items: &[CellValue], calculated: &[PivotItemKey]) {
    let mut numbers = 0usize;
    let mut dates = 0usize;
    let mut integers = true;
    let mut text = false;
    let mut blank = false;
    let mut other = false;
    let (mut min, mut max) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut min_d, mut max_d) = (String::new(), String::new());
    for v in items {
        match v {
            CellValue::Number(n) => {
                numbers += 1;
                integers &= n.fract() == 0.0;
                min = min.min(*n);
                max = max.max(*n);
            }
            CellValue::Date(d) => {
                dates += 1;
                if min_d.is_empty() || *d < min_d {
                    min_d.clone_from(d);
                }
                if max_d.is_empty() || *d > max_d {
                    max_d.clone_from(d);
                }
            }
            CellValue::Empty => blank = true,
            CellValue::Bool(_) | CellValue::Error(_) => other = true,
            _ => text = true,
        }
    }
    out.push_str("<sharedItems");
    if dates > 0 && numbers == 0 && !text && !other {
        // Dates only (plus blanks), §18.10.1.90 containsDate / containsNonDate.
        a(out, "containsSemiMixedTypes", if blank { "1" } else { "0" });
        a(out, "containsNonDate", "0");
        a(out, "containsDate", "1");
        a(out, "containsString", "0");
        a(out, "minDate", &min_d);
        a(out, "maxDate", &max_d);
    } else if dates > 0 {
        // Dates with other values (written as Excel does): numbers are not mentioned.
        if !text && !other {
            if !blank {
                a(out, "containsSemiMixedTypes", "0");
            }
            a(out, "containsString", "0");
        }
        a(out, "containsDate", "1");
        a(out, "containsMixedTypes", "1");
        a(out, "minDate", &min_d);
        a(out, "maxDate", &max_d);
    } else if numbers > 0 {
        // Numbers only (plus blanks): not "semi-mixed" unless text is present.
        if !text && !other {
            a(out, "containsSemiMixedTypes", if blank { "1" } else { "0" });
            a(out, "containsString", "0");
        }
        if text || other {
            a(out, "containsMixedTypes", "1");
        }
        a(out, "containsNumber", "1");
        if integers {
            a(out, "containsInteger", "1");
        }
        a(out, "minValue", &fmt_f64(min));
        a(out, "maxValue", &fmt_f64(max));
    }
    // Logical values and errors count as text here: containsString="0" is refused with them.
    if blank {
        a(out, "containsBlank", "1");
    }
    if items.is_empty() {
        out.push_str("/>");
        return;
    }
    let _ = write!(out, " count=\"{}\">", items.len());
    for v in items {
        let calc = !calculated.is_empty() && calculated.contains(&PivotItemKey::of(v));
        item_xml(out, v, calc);
    }
    out.push_str("</sharedItems>");
}

/// `fieldGroup` (§18.10.1.27): `rangePr` (§18.10.1.77), `discretePr`
/// (§18.10.1.26), `groupItems` (§18.10.1.37).
fn field_group_xml(out: &mut String, g: &PivotFieldGroup, date1904: bool) {
    out.push_str("<fieldGroup");
    if let Some(p) = g.par {
        a(out, "par", &p.to_string());
    }
    if let Some(b) = g.base {
        a(out, "base", &b.to_string());
    }
    out.push('>');
    if let Some(r) = &g.range {
        out.push_str("<rangePr");
        if !r.auto_start {
            a(out, "autoStart", "0");
        }
        if !r.auto_end {
            a(out, "autoEnd", "0");
        }
        if r.group_by != PivotGroupBy::Range {
            a(out, "groupBy", r.group_by.as_str());
        }
        if r.dates {
            // xsd:dateTime: the same instant whatever the date system.
            a(out, "startDate", &serial_to_iso_in(r.start, date1904));
            a(out, "endDate", &serial_to_iso_in(r.end, date1904));
        } else {
            a(out, "startNum", &fmt_f64(r.start));
            a(out, "endNum", &fmt_f64(r.end));
        }
        if r.interval != 1.0 {
            a(out, "groupInterval", &fmt_f64(r.interval));
        }
        out.push_str("/>");
    }
    if !g.discrete.is_empty() {
        let _ = write!(out, "<discretePr count=\"{}\">", g.discrete.len());
        for x in &g.discrete {
            let _ = write!(out, "<x v=\"{x}\"/>");
        }
        out.push_str("</discretePr>");
    }
    if !g.items.is_empty() {
        let _ = write!(out, "<groupItems count=\"{}\">", g.items.len());
        for v in &g.items {
            item_xml(out, v, false);
        }
        out.push_str("</groupItems>");
    }
    out.push_str("</fieldGroup>");
}

/// Version of a pivot table and its cache (§18.10.1.67, §18.10.1.73 `createdVersion`): the
/// desktop spreadsheet drops slicers of a table older than 4 and timelines of one older than 5
/// without a word.
pub(crate) const VERSION: &str = "6";

/// The `pivotCacheDefinition` part; `records_rid` is the relationship id of the
/// records part. `date1904`: the workbook's date system (`workbookPr/@date1904`),
/// in which the serials of the cache are counted.
pub fn cache_definition_xml(
    cache: &PivotCache,
    records_rid: &str,
    styles: &Stylesheet,
    date1904: bool,
) -> String {
    let mut out = String::from(XML_DECL);
    out.push_str("<pivotCacheDefinition");
    a(&mut out, "xmlns", SML_NS);
    a(&mut out, "xmlns:r", R_NS);
    a(&mut out, "r:id", records_rid);
    if cache.model {
        // §18.10.1.67 enableRefresh: the fields of a data model report are columns of several
        // tables. Another program knows the one source table only, finds none of the fields
        // in it and would leave an empty report.
        a(&mut out, "enableRefresh", "0");
    } else {
        a(&mut out, "refreshOnLoad", "1");
    }
    a(&mut out, "createdVersion", VERSION);
    a(&mut out, "refreshedVersion", VERSION);
    a(&mut out, "minRefreshableVersion", "3");
    a(&mut out, "recordCount", &cache.records.len().to_string());
    out.push_str("><cacheSource type=\"worksheet\"><worksheetSource");
    if let Some(r) = &cache.source_ref {
        a(&mut out, "ref", r);
    }
    if let Some(n) = &cache.source_name {
        a(&mut out, "name", n);
    }
    if let Some(s) = &cache.source_sheet {
        a(&mut out, "sheet", s);
    }
    let _ = write!(
        out,
        "/></cacheSource><cacheFields count=\"{}\">",
        cache.fields.len()
    );
    for (i, f) in cache.fields.iter().enumerate() {
        // §18.10.1.3 cacheField
        out.push_str("<cacheField");
        a(&mut out, "name", &f.name);
        a(&mut out, "numFmtId", &f.num_fmt_id.to_string());
        if let Some(formula) = &f.formula {
            a(&mut out, "formula", formula);
        }
        if f.derived {
            a(&mut out, "databaseField", "0");
        }
        out.push('>');
        if !f.derived {
            let calculated: Vec<PivotItemKey> = (cache.calculated_items.iter())
                .filter(|c| c.field as usize == i)
                .map(|c| PivotItemKey::of(&CellValue::Text(c.name.clone())))
                .collect();
            let dates = date_field(styles, f, i).then(|| {
                as_dates(
                    &f.items,
                    date1904,
                    f.group.as_ref().is_some_and(|g| g.range.is_some()),
                )
            });
            let dates = dates.flatten();
            shared_items_xml(&mut out, dates.as_ref().unwrap_or(&f.items), &calculated);
        }
        if let Some(g) = &f.group {
            field_group_xml(&mut out, g, date1904);
        }
        out.push_str("</cacheField>");
    }
    out.push_str("</cacheFields>");
    calculated_items_xml(&mut out, cache);
    out.push_str(&cache_ext_lst(cache));
    out.push_str("</pivotCacheDefinition>");
    out
}

/// The `ext` elements of [`cache_ext_lst`] (`with_id`, `with_timeline`: which ones).
fn cache_exts(cache: &PivotCache, with_id: bool, with_timeline: bool) -> String {
    let mut out = String::new();
    if let Some(id) = cache.ext_id.filter(|_| with_id) {
        let _ = write!(
            out,
            "<ext uri=\"{EXT_CACHE_DEFINITION}\" xmlns:x14=\"{X14_NS}\"><x14:pivotCacheDefinition pivotCacheId=\"{id}\"/></ext>"
        );
    }
    if cache.timeline_data && with_timeline {
        let _ = write!(
            out,
            "<ext uri=\"{EXT_TIMELINE_CACHE_DEFINITION}\" xmlns:x15=\"{X15_NS}\"><x15:timelinePivotCacheDefinition timelineData=\"1\"/></ext>"
        );
    }
    out
}

/// The `extLst` of a cache definition ([MS-XLSX] pivot cache definition extensions):
/// `x14:pivotCacheDefinition/@pivotCacheId`, by which slicer and timeline caches name the
/// cache, and `x15:timelinePivotCacheDefinition` for a cache with timelines. Empty when the
/// cache has neither.
#[must_use]
pub fn cache_ext_lst(cache: &PivotCache) -> String {
    let exts = cache_exts(cache, true, true);
    if exts.is_empty() {
        return exts;
    }
    format!("<extLst>{exts}</extLst>")
}

/// A cache definition part kept as read, with the extensions of [`cache_ext_lst`] it lacks
/// (a slicer or timeline was added to a cache that had none). `None`: nothing to add.
#[must_use]
pub fn patch_cache_ext(xml: &str, cache: &PivotCache) -> Option<String> {
    cache.ext_id?;
    let add = cache_exts(
        cache,
        !xml.contains("pivotCacheId="),
        !xml.contains("timelinePivotCacheDefinition"),
    );
    if add.is_empty() {
        return None;
    }
    // The root's own `extLst` is its last child; without one it is added before the end tag.
    let end = xml.rfind("</")?;
    let root_close = &xml[end..];
    let prefix = root_close
        .trim_start_matches("</")
        .split_once(':')
        .map_or(String::new(), |(p, _)| format!("{p}:"));
    // The new `ext` elements take the prefix of the part's main namespace.
    let add = add
        .replace("<ext ", &format!("<{prefix}ext "))
        .replace("</ext>", &format!("</{prefix}ext>"));
    let body = &xml[..end];
    let own_ext = format!("</{prefix}extLst>");
    if body.trim_end().ends_with(&own_ext) {
        let k = body.rfind(&own_ext)?;
        return Some(format!("{}{add}{}", &xml[..k], &xml[k..]));
    }
    Some(format!(
        "{body}<{prefix}extLst>{add}</{prefix}extLst>{root_close}"
    ))
}

/// `calculatedItems` (§18.10.1.9): each `calculatedItem` (§18.10.1.8) names
/// its item through a `pivotArea` (§18.3.1.68) referencing the cache item.
fn calculated_items_xml(out: &mut String, cache: &PivotCache) {
    let list: Vec<(u32, usize, &str)> = cache
        .calculated_items
        .iter()
        .filter_map(|ci| {
            let key = PivotItemKey::of(&CellValue::Text(ci.name.clone()));
            let x = cache
                .fields
                .get(ci.field as usize)?
                .items
                .iter()
                .position(|v| PivotItemKey::of(v) == key)?;
            Some((ci.field, x, ci.formula.as_str()))
        })
        .collect();
    if list.is_empty() {
        return;
    }
    let _ = write!(out, "<calculatedItems count=\"{}\">", list.len());
    for (field, x, formula) in list {
        out.push_str("<calculatedItem");
        a(out, "formula", formula);
        let _ = write!(
            out,
            "><pivotArea cacheIndex=\"1\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"{field}\" count=\"1\"><x v=\"{x}\"/></reference></references></pivotArea></calculatedItem>"
        );
    }
    out.push_str("</calculatedItems>");
}

/// The `pivotCacheRecords` part: every value of a database field is an index
/// into its shared items (`x`), or inline when the field has none.
pub fn cache_records_xml(cache: &PivotCache) -> String {
    let index: Vec<HashMap<PivotItemKey, usize>> =
        cache.fields.iter().map(|f| item_index(&f.items)).collect();
    let mut out = String::from(XML_DECL);
    out.push_str("<pivotCacheRecords");
    a(&mut out, "xmlns", SML_NS);
    a(&mut out, "xmlns:r", R_NS);
    let _ = write!(out, " count=\"{}\">", cache.records.len());
    for rec in cache.records.iter() {
        out.push_str("<r>");
        for (i, f) in cache.fields.iter().enumerate().filter(|(_, f)| !f.derived) {
            let v = rec.get(i).unwrap_or(&CellValue::Empty);
            match index.get(i).and_then(|m| m.get(&PivotItemKey::of(v))) {
                Some(x) if !f.items.is_empty() => {
                    let _ = write!(out, "<x v=\"{x}\"/>");
                }
                _ => item_xml(&mut out, v, false),
            }
        }
        out.push_str("</r>");
    }
    out.push_str("</pivotCacheRecords>");
    out
}

/// Items of a field as the axis shows them (group captions when grouped).
fn axis_values(f: &PivotCacheField) -> &[CellValue] {
    match &f.group {
        Some(g) if g.range.is_some() || !g.discrete.is_empty() => &g.items,
        _ => &f.items,
    }
}

/// `rowItems` / `colItems` (§18.10.1.84 / §18.10.1.10).
fn axis_items_xml(out: &mut String, tag: &str, items: &[PivotAxisItem]) {
    if items.is_empty() {
        return;
    }
    let _ = write!(out, "<{tag} count=\"{}\">", items.len());
    for it in items {
        out.push_str("<i");
        if !it.kind.is_empty() {
            a(out, "t", &it.kind);
        }
        if it.repeat > 0 {
            a(out, "r", &it.repeat.to_string());
        }
        if it.data_index > 0 {
            a(out, "i", &it.data_index.to_string());
        }
        if it.items.is_empty() {
            out.push_str("/>");
            continue;
        }
        out.push('>');
        for x in &it.items {
            if *x == 0 {
                out.push_str("<x/>");
            } else {
                let _ = write!(out, "<x v=\"{x}\"/>");
            }
        }
        out.push_str("</i>");
    }
    let _ = write!(out, "</{tag}>");
}

/// The AutoFilter criteria of a label / value / top-N filter (§18.10.1.35 →
/// §18.3.2 `filterColumn`).
fn filter_xml(out: &mut String, f: &PivotFieldFilter, id: usize) {
    use PivotFilterType as T;
    out.push_str("<filter");
    a(out, "fld", &f.field.to_string());
    a(out, "type", f.kind.as_str());
    a(out, "evalOrder", "-1");
    a(out, "id", &id.to_string());
    if !f.kind.is_caption() && !f.kind.is_date() {
        a(out, "iMeasureFld", &f.measure.to_string());
    }
    if f.kind.is_caption() {
        a(out, "stringValue1", &f.value1);
        if matches!(f.kind, T::CaptionBetween | T::CaptionNotBetween) {
            a(out, "stringValue2", &f.value2);
        }
    }
    out.push_str("><autoFilter ref=\"A1\"><filterColumn colId=\"0\">");
    let custom = |out: &mut String, and: bool, list: &[(&str, String)]| {
        out.push_str("<customFilters");
        if and {
            a(out, "and", "1");
        }
        out.push('>');
        for (op, val) in list {
            out.push_str("<customFilter");
            if !op.is_empty() {
                a(out, "operator", op);
            }
            a(out, "val", val);
            out.push_str("/>");
        }
        out.push_str("</customFilters>");
    };
    let (v1, v2) = (f.value1.clone(), f.value2.clone());
    match f.kind {
        T::Count | T::Percent | T::Sum => {
            out.push_str("<top10");
            if !f.top {
                a(out, "top", "0");
            }
            if f.kind == T::Percent {
                a(out, "percent", "1");
            }
            a(out, "val", &fmt_f64(f.count));
            a(out, "filterVal", &fmt_f64(f.count));
            out.push_str("/>");
        }
        // Date filters use serial dates (§18.3.2.2 customFilter).
        T::CaptionEqual | T::ValueEqual | T::DateEqual => custom(out, false, &[("", v1)]),
        T::CaptionNotEqual | T::ValueNotEqual | T::DateNotEqual => {
            custom(out, false, &[("notEqual", v1)]);
        }
        T::CaptionBeginsWith => custom(out, false, &[("", format!("{v1}*"))]),
        T::CaptionNotBeginsWith => custom(out, false, &[("notEqual", format!("{v1}*"))]),
        T::CaptionEndsWith => custom(out, false, &[("", format!("*{v1}"))]),
        T::CaptionNotEndsWith => custom(out, false, &[("notEqual", format!("*{v1}"))]),
        T::CaptionContains => custom(out, false, &[("", format!("*{v1}*"))]),
        T::CaptionNotContains => custom(out, false, &[("notEqual", format!("*{v1}*"))]),
        T::CaptionGreaterThan | T::ValueGreaterThan | T::DateNewerThan => {
            custom(out, false, &[("greaterThan", v1)]);
        }
        T::CaptionGreaterThanOrEqual | T::ValueGreaterThanOrEqual | T::DateNewerThanOrEqual => {
            custom(out, false, &[("greaterThanOrEqual", v1)]);
        }
        T::CaptionLessThan | T::ValueLessThan | T::DateOlderThan => {
            custom(out, false, &[("lessThan", v1)]);
        }
        T::CaptionLessThanOrEqual | T::ValueLessThanOrEqual | T::DateOlderThanOrEqual => {
            custom(out, false, &[("lessThanOrEqual", v1)]);
        }
        T::CaptionBetween | T::ValueBetween | T::DateBetween => custom(
            out,
            true,
            &[("greaterThanOrEqual", v1), ("lessThanOrEqual", v2)],
        ),
        T::CaptionNotBetween | T::ValueNotBetween | T::DateNotBetween => {
            custom(out, false, &[("lessThan", v1), ("greaterThan", v2)]);
        }
        // Relative periods, quarters and months as a dynamic filter
        // (§18.3.2.5 dynamicFilter, §18.18.26 ST_DynamicFilterType).
        _ => {
            out.push_str("<dynamicFilter");
            a(out, "type", f.kind.as_str());
            out.push_str("/>");
        }
    }
    out.push_str("</filterColumn></autoFilter></filter>");
}

/// The `pivotTableDefinition` part of `pt` over `cache`.
pub fn pivot_table_xml(pt: &PivotTable, cache: &PivotCache) -> String {
    let mut out = String::from(XML_DECL);
    out.push_str("<pivotTableDefinition");
    a(&mut out, "xmlns", SML_NS);
    a(&mut out, "name", &pt.name);
    a(&mut out, "cacheId", &pt.cache_id.to_string());
    a(&mut out, "applyNumberFormats", "0");
    a(&mut out, "applyBorderFormats", "0");
    a(&mut out, "applyFontFormats", "0");
    a(&mut out, "applyPatternFormats", "0");
    a(&mut out, "applyAlignmentFormats", "0");
    a(&mut out, "applyWidthHeightFormats", "1");
    a(&mut out, "dataCaption", &pt.data_caption);
    if pt.data_on_rows {
        a(&mut out, "dataOnRows", "1");
    }
    // Only a place other than the innermost is written, as the reference does.
    let data_place = pt
        .data_position
        .filter(|p| pt.data_on_rows && pt.values.len() > 1 && (*p as usize) < pt.rows.len());
    if let Some(p) = data_place {
        a(&mut out, "dataPosition", &p.to_string());
    }
    // The attributes name the line that is shown, not what it totals: the reference writes
    // rowGrandTotals="0" for no total row, colGrandTotals="0" for no total column.
    if !pt.col_grand_totals {
        a(&mut out, "rowGrandTotals", "0");
    }
    if !pt.row_grand_totals {
        a(&mut out, "colGrandTotals", "0");
    }
    a(&mut out, "updatedVersion", VERSION);
    a(&mut out, "minRefreshableVersion", "3");
    a(&mut out, "createdVersion", VERSION);
    let o = &pt.options;
    if o.autofit {
        a(&mut out, "useAutoFormatting", "1");
    }
    if o.item_print_titles {
        a(&mut out, "itemPrintTitles", "1");
    }
    // §18.10.1.73 report options (written when not the schema default).
    let flags = [
        ("mergeItem", o.merge_item, false),
        ("pageOverThenDown", o.page_over_then_down, false),
        ("showError", o.show_error, false),
        ("showMissing", o.show_missing, true),
        ("preserveFormatting", o.preserve_formatting, true),
        ("subtotalHiddenItems", o.subtotal_hidden_items, false),
        ("multipleFieldFilters", o.multiple_field_filters, true),
        ("customListSort", o.custom_list_sort, true),
        ("showDrill", o.show_drill, true),
        ("showDataTips", o.show_data_tips, true),
        ("showHeaders", o.show_headers, true),
        ("fieldListSortAscending", o.field_list_sort_ascending, false),
        ("printDrill", o.print_drill, false),
        ("fieldPrintTitles", o.field_print_titles, false),
    ];
    for (name, on, default) in flags {
        if on != default {
            a(&mut out, name, if on { "1" } else { "0" });
        }
    }
    if o.show_error && !o.error_caption.is_empty() {
        a(&mut out, "errorCaption", &o.error_caption);
    }
    if o.show_missing && !o.missing_caption.is_empty() {
        a(&mut out, "missingCaption", &o.missing_caption);
    }
    if o.page_wrap > 0 {
        a(&mut out, "pageWrap", &o.page_wrap.to_string());
    }
    // Compact layout keeps the default indent of one character per level.
    if pt.layout != PivotLayout::Compact {
        a(&mut out, "indent", "0");
    } else if o.indent != 1 {
        a(&mut out, "indent", &o.indent.saturating_sub(1).to_string());
    }
    // §18.10.1.73 compact / compactData / outline / outlineData.
    match pt.layout {
        PivotLayout::Compact => {
            a(&mut out, "outline", "1");
            a(&mut out, "outlineData", "1");
        }
        PivotLayout::Outline => {
            a(&mut out, "compact", "0");
            a(&mut out, "compactData", "0");
            a(&mut out, "outline", "1");
            a(&mut out, "outlineData", "1");
        }
        PivotLayout::Tabular => {
            a(&mut out, "compact", "0");
            a(&mut out, "compactData", "0");
        }
    }
    // The classic layout: one more line without column fields, so never by itself.
    if o.grid_drop_zones {
        a(&mut out, "gridDropZones", "1");
    }
    out.push('>');
    // §18.10.1.49 location
    out.push_str("<location");
    a(&mut out, "ref", &pt.location.to_string());
    a(&mut out, "firstHeaderRow", &pt.first_header_row.to_string());
    a(&mut out, "firstDataRow", &pt.first_data_row.to_string());
    a(&mut out, "firstDataCol", &pt.first_data_col.to_string());
    // A field is on one axis only: a filter of a row or column field is written as the items the
    // field hides, a second place for the field makes the file unreadable elsewhere.
    let on_axis = |f: u32| pt.rows.contains(&f) || pt.cols.contains(&f);
    let pages: Vec<_> = pt.filters.iter().filter(|p| !on_axis(p.field)).collect();
    if !pages.is_empty() {
        a(&mut out, "rowPageCount", &pages.len().to_string());
        a(&mut out, "colPageCount", "1");
    }
    out.push_str("/>");
    // §18.10.1.76 pivotFields: one per cache field.
    let _ = write!(out, "<pivotFields count=\"{}\">", cache.fields.len());
    for (i, f) in cache.fields.iter().enumerate() {
        let i = i as u32;
        let opts = pt.field(i);
        let axis = if pt.rows.contains(&i) {
            Some("axisRow")
        } else if pt.cols.contains(&i) {
            Some("axisCol")
        } else if pt.filters.iter().any(|p| p.field == i) {
            Some("axisPage")
        } else {
            None
        };
        out.push_str("<pivotField");
        if let Some(n) = &opts.name {
            a(&mut out, "name", n);
        }
        if let Some(ax) = axis {
            a(&mut out, "axis", ax);
        }
        if pt.values.iter().any(|d| d.field == i) {
            a(&mut out, "dataField", "1");
        }
        // §18.10.1.69 compact (default true) / outline (default true).
        match pt.layout {
            PivotLayout::Compact => {}
            PivotLayout::Outline => a(&mut out, "compact", "0"),
            PivotLayout::Tabular => {
                a(&mut out, "compact", "0");
                a(&mut out, "outline", "0");
            }
        }
        let filter = pt.filters.iter().find(|p| p.field == i);
        let least = usize::from(!on_axis(i));
        let multi = filter.is_some_and(|p| p.selected.len() > least);
        if multi && !on_axis(i) {
            a(&mut out, "multipleItemSelectionAllowed", "1");
        }
        if !opts.show_all {
            a(&mut out, "showAll", "0");
        }
        if opts.include_new_items {
            a(&mut out, "includeNewItemsInFilter", "1");
        }
        if opts.page_break {
            a(&mut out, "insertPageBreak", "1");
        }
        if opts.blank_row {
            a(&mut out, "insertBlankRow", "1");
        }
        if opts.sort != PivotSort::Manual {
            a(&mut out, "sortType", opts.sort.as_str());
        }
        if !opts.subtotal {
            a(&mut out, "defaultSubtotal", "0");
        }
        if !opts.subtotal_top {
            a(&mut out, "subtotalTop", "0");
        }
        let values = axis_values(f);
        // A field outside the report keeps its items when some are hidden (a slicer filters
        // it): `item/@h` is where the hidden items are stored.
        let has_items = (axis.is_some() || !opts.hidden.is_empty()) && !values.is_empty();
        let has_sort = opts.sort_by.is_some();
        if !has_items && !has_sort && !opts.repeat_labels {
            out.push_str("/>");
            continue;
        }
        out.push('>');
        if has_items {
            let shown: Vec<PivotItemKey> = filter
                .filter(|_| multi)
                .map(|p| p.selected.iter().map(PivotItemKey::of).collect())
                .unwrap_or_default();
            let hidden: Vec<PivotItemKey> = if filter.is_some() && !on_axis(i) {
                Vec::new()
            } else {
                opts.hidden.iter().map(PivotItemKey::of).collect()
            };
            let collapsed: Vec<PivotItemKey> =
                opts.collapsed.iter().map(PivotItemKey::of).collect();
            // Page fields have the default item too: without it the report is "repaired".
            let subtotal = opts.subtotal;
            let n = values.len() + usize::from(subtotal);
            // §18.10.1.45 items / §18.10.1.43 item
            let _ = write!(out, "<items count=\"{n}\">");
            for (x, v) in values.iter().enumerate() {
                let key = PivotItemKey::of(v);
                // §18.10.1.45 item/@f: a calculated item.
                let calc = cache.calculated_items.iter().any(|c| {
                    c.field == i && PivotItemKey::of(&CellValue::Text(c.name.clone())) == key
                });
                let f_attr = if calc { " f=\"1\"" } else { "" };
                // §18.10.1.45 item/@sd: a collapsed item.
                let sd = if collapsed.contains(&key) {
                    " sd=\"0\""
                } else {
                    ""
                };
                if (!shown.is_empty() && !shown.contains(&key)) || hidden.contains(&key) {
                    let _ = write!(out, "<item h=\"1\"{sd}{f_attr} x=\"{x}\"/>");
                } else {
                    let _ = write!(out, "<item{sd}{f_attr} x=\"{x}\"/>");
                }
            }
            if subtotal {
                out.push_str("<item t=\"default\"/>");
            }
            out.push_str("</items>");
        }
        if let Some(v) = opts.sort_by {
            // §18.10.1.6 autoSortScope → pivotArea (§18.3.1.68) on the data field.
            let _ = write!(
                out,
                "<autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"{v}\"/></reference></references></pivotArea></autoSortScope>"
            );
        }
        if opts.repeat_labels {
            let _ = write!(
                out,
                "<extLst><ext uri=\"{EXT_PIVOT_FIELD}\" xmlns:x14=\"{X14_NS}\"><x14:pivotField fillDownLabels=\"1\"/></ext></extLst>"
            );
        }
        out.push_str("</pivotField>");
    }
    out.push_str("</pivotFields>");
    let data_axis = pt.values.len() > 1;
    // `data`: the place of the values pseudo-field on the axis.
    let axis_fields = |out: &mut String, tag: &str, fields: &[u32], data: Option<usize>| {
        let mut levels: Vec<i64> = fields.iter().map(|f| i64::from(*f)).collect();
        if let Some(p) = data {
            levels.insert(p.min(levels.len()), -2);
        }
        if levels.is_empty() {
            return;
        }
        let _ = write!(out, "<{tag} count=\"{}\">", levels.len());
        for f in levels {
            let _ = write!(out, "<field x=\"{f}\"/>");
        }
        let _ = write!(out, "</{tag}>");
    };
    axis_fields(
        &mut out,
        "rowFields",
        &pt.rows,
        (data_axis && pt.data_on_rows).then(|| data_place.map_or(pt.rows.len(), |p| p as usize)),
    );
    axis_items_xml(&mut out, "rowItems", &pt.row_items);
    axis_fields(
        &mut out,
        "colFields",
        &pt.cols,
        (data_axis && !pt.data_on_rows).then_some(pt.cols.len()),
    );
    axis_items_xml(&mut out, "colItems", &pt.col_items);
    if !pages.is_empty() {
        let _ = write!(out, "<pageFields count=\"{}\">", pages.len());
        for p in pages {
            out.push_str("<pageField");
            a(&mut out, "fld", &p.field.to_string());
            if let [one] = p.selected.as_slice() {
                let key = PivotItemKey::of(one);
                if let Some(x) = cache.fields.get(p.field as usize).and_then(|f| {
                    axis_values(f)
                        .iter()
                        .position(|v| PivotItemKey::of(v) == key)
                }) {
                    a(&mut out, "item", &x.to_string());
                }
            }
            a(&mut out, "hier", "-1");
            out.push_str("/>");
        }
        out.push_str("</pageFields>");
    }
    if !pt.values.is_empty() {
        let _ = write!(out, "<dataFields count=\"{}\">", pt.values.len());
        for d in &pt.values {
            // §18.10.1.21 dataField
            out.push_str("<dataField");
            // The reference leaves the header of a calculated field empty when it has no name.
            let calculated = (cache.fields.get(d.field as usize))
                .filter(|f| f.formula.is_some())
                .map(|_| d.caption(cache));
            if let Some(n) = d.name.as_ref().or(calculated.as_ref()) {
                a(&mut out, "name", n);
            }
            a(&mut out, "fld", &d.field.to_string());
            if d.function != bo_model::sheet::PivotFunction::Sum {
                a(&mut out, "subtotal", d.function.as_str());
            }
            if d.show_as != PivotShowAs::Normal && !d.show_as.is_x14() {
                a(&mut out, "showDataAs", d.show_as.as_str());
            }
            a(&mut out, "baseField", &d.base_field.to_string());
            a(&mut out, "baseItem", &d.base_item.to_string());
            if let Some(n) = d.num_fmt_id {
                a(&mut out, "numFmtId", &n.to_string());
            }
            if d.show_as.is_x14() {
                let _ = write!(
                    out,
                    "><extLst><ext uri=\"{EXT_DATA_FIELD}\" xmlns:x14=\"{X14_NS}\"><x14:dataField pivotShowAs=\"{}\"/></ext></extLst></dataField>",
                    d.show_as.as_str()
                );
            } else {
                out.push_str("/>");
            }
        }
        out.push_str("</dataFields>");
    }
    if !pt.conditional_formats.is_empty() {
        // §18.10.1.16 conditionalFormats: scope of the sheet's pivot cfRules (by priority).
        let _ = write!(
            out,
            "<conditionalFormats count=\"{}\">",
            pt.conditional_formats.len()
        );
        for c in &pt.conditional_formats {
            // §18.10.1.15 conditionalFormat
            out.push_str("<conditionalFormat");
            if let Some(s) = &c.scope {
                a(&mut out, "scope", s);
            }
            if let Some(k) = &c.kind {
                a(&mut out, "type", k);
            }
            a(&mut out, "priority", &c.priority.to_string());
            let _ = write!(out, "><pivotAreas count=\"{}\">", c.areas.len());
            for p in &c.areas {
                out.push_str(p);
            }
            out.push_str("</pivotAreas></conditionalFormat>");
        }
        out.push_str("</conditionalFormats>");
    }
    if let Some(s) = &pt.style {
        // §18.10.1 pivotTableStyleInfo
        out.push_str("<pivotTableStyleInfo");
        a(&mut out, "name", &s.name);
        let b = |v: bool| if v { "1" } else { "0" };
        a(&mut out, "showRowHeaders", b(s.show_row_headers));
        a(&mut out, "showColHeaders", b(s.show_col_headers));
        a(&mut out, "showRowStripes", b(s.show_row_stripes));
        a(&mut out, "showColStripes", b(s.show_col_stripes));
        a(&mut out, "showLastColumn", b(s.show_last_column));
        out.push_str("/>");
    }
    if !pt.field_filters.is_empty() {
        let _ = write!(out, "<filters count=\"{}\">", pt.field_filters.len());
        for (i, f) in pt.field_filters.iter().enumerate() {
            filter_xml(&mut out, f, i + 1);
        }
        out.push_str("</filters>");
    }
    // [MS-XLSX] 2.6.1 x14:pivotTableDefinition: alternative text, and no line for the "Values"
    // caption. Our reports have none; without the switch the reference adds it on refresh when
    // several value columns stand side by side, over the cells below.
    let _ = write!(
        out,
        "<extLst><ext uri=\"{EXT_PIVOT_TABLE}\" xmlns:x14=\"{X14_NS}\"><x14:pivotTableDefinition"
    );
    if !o.alt_text.is_empty() {
        a(&mut out, "altText", &o.alt_text);
    }
    if !o.alt_text_summary.is_empty() {
        a(&mut out, "altTextSummary", &o.alt_text_summary);
    }
    a(&mut out, "hideValuesRow", "1");
    out.push_str("/></ext></extLst>");
    out.push_str("</pivotTableDefinition>");
    out
}

/// A relationships part with one relationship `rId1` of `rel_type` to `target`.
pub fn single_rels_xml(rel_type: &str, target: &str) -> String {
    format!(
        "{XML_DECL}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"{rel_type}\" Target=\"{}\"/></Relationships>",
        escape(target)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // §18.10.1.90 sharedItems: the flags the reference takes for each mix of items.
    #[test]
    fn flags_of_mixed_shared_items() {
        let date = CellValue::Date("2026-01-15T00:00:00".into());
        let text = CellValue::Text("x".into());
        let xml = |items: &[CellValue]| {
            let mut out = String::new();
            shared_items_xml(&mut out, items, &[]);
            out[..=out.find('>').unwrap_or(0)].to_owned()
        };
        assert_eq!(xml(&[CellValue::Bool(true)]), r#"<sharedItems count="1">"#);
        assert_eq!(
            xml(&[date.clone(), text.clone()]),
            r#"<sharedItems containsDate="1" containsMixedTypes="1" minDate="2026-01-15T00:00:00" maxDate="2026-01-15T00:00:00" count="2">"#
        );
        // Numbers beside dates stay numbers.
        let number = CellValue::Number(7.123_456_789);
        assert_eq!(
            xml(&[date.clone(), number.clone()]),
            r#"<sharedItems containsSemiMixedTypes="0" containsString="0" containsDate="1" containsMixedTypes="1" minDate="2026-01-15T00:00:00" maxDate="2026-01-15T00:00:00" count="2">"#
        );
        assert_eq!(
            xml(&[date, number, text]),
            r#"<sharedItems containsDate="1" containsMixedTypes="1" minDate="2026-01-15T00:00:00" maxDate="2026-01-15T00:00:00" count="3">"#
        );
    }
}
