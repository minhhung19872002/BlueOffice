//! Pivot tables of a `.xlsb` as the parts of an `.xlsx`.
//!
//! The records ([MS-XLSB] §2.1.7.38 to §2.1.7.40: the cache, its rows, the table) say what the
//! elements of ECMA-376 Part 1, §18.10 say, so they are written out as those. Tables over a cube,
//! an external connection or several ranges are not read.

use crate::bytes::{f64_at, i32_at, slice, u16_at, u32_at, u8_at};
use crate::filters::XlsbFilter;
use crate::sheet::error_text;
use crate::xls_formula::{fmt_number, formula_to_text_with, Dialect, FormulaCtx};
use crate::xlsb::{records, wide_string};
use crate::xlsb_rule::{self, Area};
use crate::{malformed, Result};
use bo_model::sheet::OpaquePart;
use bo_opc::{rels_part_name, resolve_target, Package, TargetMode};
use std::fmt::Write as _;

pub(crate) const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
pub(crate) const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
pub(crate) const NS_X14: &str = "http://schemas.microsoft.com/office/spreadsheetml/2009/9/main";
const CT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.";
/// Fields of one cache; a sheet has no more columns.
const MAX_FIELDS: usize = 16_384;
/// Text of one part.
const MAX_TEXT: usize = 256 << 20;

/// `ST_GroupBy` (§18.10.1.77) by number.
pub(crate) const BY: [&str; 8] = [
    "range", "seconds", "minutes", "hours", "days", "months", "quarters", "years",
];
/// §2.5.28 DataConsolidationFunction as `ST_DataConsolidateFunction`.
pub(crate) const FUNCTIONS: [&str; 11] = [
    "sum",
    "count",
    "average",
    "max",
    "min",
    "product",
    "countNums",
    "stdDev",
    "stdDevp",
    "var",
    "varp",
];
/// §2.5.134 ShowDataAs as `ST_ShowDataAs`.
pub(crate) const SHOWN: [&str; 9] = [
    "normal",
    "difference",
    "percent",
    "percentDiff",
    "runTotal",
    "percentOfRow",
    "percentOfCol",
    "percentOfTotal",
    "index",
];
/// The subtotals of a field besides the usual one, in the order of their bits.
pub(crate) const SUBTOTALS: [&str; 11] = [
    "sumSubtotal",
    "countASubtotal",
    "avgSubtotal",
    "maxSubtotal",
    "minSubtotal",
    "productSubtotal",
    "countSubtotal",
    "stdDevSubtotal",
    "stdDevPSubtotal",
    "varSubtotal",
    "varPSubtotal",
];
/// §2.5.104 PivotFilterType as §18.18.59 `ST_PivotFilterType`, from 1 on.
const TYPES: [&str; 65] = [
    "count",
    "percent",
    "sum",
    "captionEqual",
    "captionNotEqual",
    "captionBeginsWith",
    "captionNotBeginsWith",
    "captionEndsWith",
    "captionNotEndsWith",
    "captionContains",
    "captionNotContains",
    "captionGreaterThan",
    "captionGreaterThanOrEqual",
    "captionLessThan",
    "captionLessThanOrEqual",
    "captionBetween",
    "captionNotBetween",
    "valueEqual",
    "valueNotEqual",
    "valueGreaterThan",
    "valueGreaterThanOrEqual",
    "valueLessThan",
    "valueLessThanOrEqual",
    "valueBetween",
    "valueNotBetween",
    "dateEqual",
    "dateOlderThan",
    "dateNewerThan",
    "dateBetween",
    "tomorrow",
    "today",
    "yesterday",
    "nextWeek",
    "thisWeek",
    "lastWeek",
    "nextMonth",
    "thisMonth",
    "lastMonth",
    "nextQuarter",
    "thisQuarter",
    "lastQuarter",
    "nextYear",
    "thisYear",
    "lastYear",
    "yearToDate",
    "Q1",
    "Q2",
    "Q3",
    "Q4",
    "M1",
    "M2",
    "M3",
    "M4",
    "M5",
    "M6",
    "M7",
    "M8",
    "M9",
    "M10",
    "M11",
    "M12",
    "dateNotEqual",
    "dateOlderThanOrEqual",
    "dateNewerThanOrEqual",
    "dateNotBetween",
];

pub(crate) fn filter_type(typ: u32) -> Result<&'static str> {
    let name = (typ as usize).checked_sub(1).and_then(|k| TYPES.get(k));
    name.copied()
        .ok_or_else(|| malformed("a filter of a pivot table"))
}

/// The pivot caches of a workbook and the pivot tables of its sheets, ready for an `.xlsx`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pivots {
    /// Every part, with those that hold the relationships.
    pub parts: Vec<OpaquePart>,
    /// The number of a cache in the workbook and its definition part.
    pub caches: Vec<(u32, String)>,
    /// The number of a sheet and the part of a table on it.
    pub tables: Vec<(usize, String)>,
}

/// Text as an attribute; what XML cannot hold is left out.
pub(crate) fn esc(s: &str) -> String {
    let clean: String = (s.chars())
        .filter(|c| *c >= ' ' || matches!(c, '\n' | '\r' | '\t'))
        .filter(|c| !matches!(c, '\u{FFFE}' | '\u{FFFF}'))
        .collect();
    bo_opc::xml::escape(&clean)
        .replace('\r', "&#13;")
        .replace('\n', "&#10;")
        .replace('\t', "&#9;")
}

pub(crate) fn text(out: &mut String, name: &str, value: &str) {
    let _ = write!(out, " {name}=\"{}\"", esc(value));
}

pub(crate) fn number(out: &mut String, name: &str, value: impl std::fmt::Display) {
    let _ = write!(out, " {name}=\"{value}\"");
}

/// A switch, when it is not what the file format takes for granted.
pub(crate) fn switch(out: &mut String, name: &str, on: bool, default: bool) {
    if on != default {
        number(out, name, u8::from(on));
    }
}

/// Reads the strings behind the fixed part of a record one after the other.
struct Strings<'a> {
    d: &'a [u8],
    at: usize,
}

impl Strings<'_> {
    fn next(&mut self) -> Result<String> {
        let (s, used) = wide_string(self.d, self.at)?;
        self.at += used;
        Ok(s)
    }

    fn next_if(&mut self, there: bool) -> Result<Option<String>> {
        there.then(|| self.next()).transpose()
    }
}

/// §2.5.101 PCDIDateTime; day 0 is that of a time alone.
pub(crate) fn date_time(d: &[u8], off: usize) -> Result<String> {
    let (year, month) = (u16_at(d, off)?, u16_at(d, off + 2)?);
    let at = |k| u8_at(d, off + k);
    let (day, hour, min, sec) = (at(4)?, at(5)?, at(6)?, at(7)?);
    if !(1..=12).contains(&month) || day > 31 || hour > 23 || min > 59 || sec > 59 {
        return Err(malformed("a date of a pivot cache"));
    }
    if day == 0 {
        return Ok(format!("1899-12-30T{hour:02}:{min:02}:{sec:02}"));
    }
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}"
    ))
}

/// What the values of a field are when they stand in the rows themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inline {
    Index,
    Number,
    Date,
    Text,
}

/// §2.5.100 PCDIAddlInfo: what a value of a list is besides, as attributes (§18.10.1.85 s).
fn besides(typ: u32, d: &[u8]) -> Result<String> {
    let at = match typ {
        27 => 0,
        28 | 32 => 8,
        29 | 30 => 1,
        31 => wide_string(d, 0)?.1,
        _ => return Ok(String::new()),
    };
    let mut a = String::new();
    let flags = u16_at(d, at)?;
    switch(&mut a, "u", flags & 1 != 0, false);
    switch(&mut a, "f", flags & 2 != 0, false);
    Ok(a)
}

/// One value of a list or of a row (BrtPCDI*; BrtPCDIA*, the same with what it is besides).
fn item(out: &mut String, typ: u32, d: &[u8]) -> Result<bool> {
    let more = besides(typ, d)?;
    let _ = match typ {
        20 | 27 => write!(out, "<m{more}/>"),
        21 | 28 => write!(out, "<n v=\"{}\"{more}/>", f64_at(d, 0)?),
        22 | 29 => write!(out, "<b v=\"{}\"{more}/>", u8::from(u8_at(d, 0)? != 0)),
        23 | 30 => write!(out, "<e v=\"{}\"{more}/>", esc(&error_text(u8_at(d, 0)?))),
        24 | 31 => write!(out, "<s v=\"{}\"{more}/>", esc(&wide_string(d, 0)?.0)),
        25 | 32 => write!(out, "<d v=\"{}\"{more}/>", date_time(d, 0)?),
        26 => write!(out, "<x v=\"{}\"/>", u32_at(d, 0)?),
        _ => return Ok(false),
    };
    Ok(true)
}

/// §2.4.142 BrtBeginPCDIRun: values of one type.
fn run(out: &mut String, names: &mut Vec<String>, d: &[u8]) -> Result<()> {
    let count = u32_at(d, 2)? as usize;
    let mut at = 6;
    let kind = u16_at(d, 0)?;
    for _ in 0..count {
        let (typ, size) = match kind {
            0x01 => (21, 8),
            0x02 => (24, wide_string(d, at)?.1),
            0x10 => (23, 1),
            0x20 => (25, 8),
            _ => return Err(malformed("values of a pivot cache")),
        };
        let one = slice(d, at, size)?;
        item(out, typ, one)?;
        names.extend(item_name(typ, one)?);
        at += size;
        if out.len() > MAX_TEXT {
            return Err(malformed("a pivot cache too large"));
        }
    }
    Ok(())
}

/// The day of a serial number, as §18.10.1.77 rangePr and §18.10.1.90 sharedItems write it.
fn day(serial: f64) -> Result<String> {
    if !(0.0..2_958_466.0).contains(&serial) {
        return Err(malformed("a date of a pivot cache"));
    }
    Ok(bo_xlsx::serial_to_iso(serial))
}

/// A value of a list as formulas name it (`Region[North]`).
fn item_name(typ: u32, d: &[u8]) -> Result<Option<String>> {
    Ok(Some(match typ {
        20 | 27 => "(blank)".to_owned(),
        21 | 28 => fmt_number(f64_at(d, 0)?),
        22 | 29 => if u8_at(d, 0)? != 0 { "TRUE" } else { "FALSE" }.to_owned(),
        23 | 30 => error_text(u8_at(d, 0)?),
        24 | 31 => wide_string(d, 0)?.0,
        25 | 32 => date_time(d, 0)?,
        _ => return Ok(None),
    }))
}

/// A field name in a formula: quoted when it is not one word.
pub(crate) fn field_name(name: &str) -> String {
    let mut chars = name.chars();
    let plain = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '.');
    if plain {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', "''"))
    }
}

/// A field while its records come.
#[derive(Default)]
struct Field {
    name: String,
    attrs: String,
    formula: Option<(Vec<u8>, Vec<u8>)>,
    /// The fields the formula names.
    used: Vec<u32>,
    shared: String,
    items: String,
    /// The values of the list, in its order.
    names: Vec<String>,
    group: String,
    derived: bool,
    inline: Option<Inline>,
}

/// The definition of a cache; the kinds of the values its rows hold.
struct Definition {
    /// Up to the relationship of the rows, and after it.
    xml: (String, String),
    kinds: Vec<Inline>,
    /// The relationship to the file the values come from.
    file: Option<String>,
}

/// §2.4.168 BrtBeginPivotCacheDef.
fn definition_attrs(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    let (flags, more) = (u8_at(d, 3)?, u8_at(d, 16)?);
    let bit = |k: u8| flags >> k & 1 != 0;
    switch(&mut a, "invalid", bit(1), false);
    switch(&mut a, "saveData", bit(0), true);
    switch(&mut a, "refreshOnLoad", bit(2), false);
    switch(&mut a, "optimizeMemory", bit(3), false);
    switch(&mut a, "enableRefresh", bit(4), true);
    let mut names = Strings { d, at: 21 };
    if let Some(who) = names.next_if(more & 1 != 0)? {
        text(&mut a, "refreshedBy", &who);
    }
    let date = f64_at(d, 8)?;
    if date.is_finite() && date > 0.0 {
        number(&mut a, "refreshedDate", date);
    }
    switch(&mut a, "backgroundQuery", bit(5), false);
    let ghosts = u32_at(d, 4)?;
    if ghosts <= 1_048_576 {
        number(&mut a, "missingItemsLimit", ghosts);
    }
    number(&mut a, "createdVersion", u8_at(d, 2)?);
    number(&mut a, "refreshedVersion", u8_at(d, 0)?);
    number(&mut a, "minRefreshableVersion", u8_at(d, 1)?);
    if bit(0) {
        number(&mut a, "recordCount", u32_at(d, 17)?);
    }
    switch(&mut a, "upgradeOnRefresh", bit(6), false);
    Ok(a)
}

/// Relationship of a cache to the file its values come from.
const FILE_REL: &str = "rId2";

/// Where the values of a cache come from (§18.10.1.95 worksheetSource).
struct Source {
    attrs: String,
    /// The relationship to another file.
    file: Option<String>,
}

/// §2.4.167 BrtBeginPCDSRange.
fn source(d: &[u8]) -> Result<Source> {
    let mut a = String::new();
    let named = u8_at(d, 0)? & 1 != 0;
    let load = u8_at(d, 2)?;
    let mut s = Strings { d, at: 3 };
    let sheet = s.next_if(load & 2 != 0)?;
    // The file the values come from.
    let file = s.next_if(load & 1 != 0)?;
    if named {
        let name = s.next()?;
        let built_in = u8_at(d, 1)? & 1 != 0 && !name.starts_with("_xlnm.");
        let prefix = if built_in { "_xlnm." } else { "" };
        text(&mut a, "name", &format!("{prefix}{name}"));
    } else {
        let range = crate::xlsb_look::rfx(d, s.at);
        let range = range.ok_or_else(|| malformed("source of a pivot table"))?;
        text(&mut a, "ref", &range.to_string());
    }
    if let Some(sheet) = sheet {
        text(&mut a, "sheet", &sheet);
    }
    if file.is_some() {
        text(&mut a, "r:id", FILE_REL);
    }
    Ok(Source { attrs: a, file })
}

/// §2.4.131 BrtBeginPCDFAtbl as the attributes of sharedItems, and what a row holds.
fn shared_attrs(d: &[u8]) -> Result<(String, Inline)> {
    let flags = u16_at(d, 0)?;
    let count = u32_at(d, 2)?;
    let bit = |k: u32| flags >> k & 1 != 0;
    let mut a = String::new();
    switch(&mut a, "containsSemiMixedTypes", bit(0), true);
    switch(&mut a, "containsNonDate", bit(1), true);
    switch(&mut a, "containsDate", bit(2), false);
    switch(&mut a, "containsString", bit(3), true);
    switch(&mut a, "containsBlank", bit(4), false);
    switch(&mut a, "containsMixedTypes", bit(5), false);
    switch(&mut a, "containsNumber", bit(6), false);
    switch(&mut a, "containsInteger", bit(7), false);
    if bit(8) {
        let (min, max) = (f64_at(d, 6)?, f64_at(d, 14)?);
        if bit(2) && !bit(5) {
            text(&mut a, "minDate", &day(min)?);
            text(&mut a, "maxDate", &day(max)?);
        } else {
            number(&mut a, "minValue", min);
            number(&mut a, "maxValue", max);
        }
    }
    switch(&mut a, "longText", bit(9), false);
    if count > 0 {
        number(&mut a, "count", count);
    }
    let kind = match () {
        () if count > 0 => Inline::Index,
        () if bit(6) => Inline::Number,
        () if bit(2) && !bit(3) => Inline::Date,
        () => Inline::Text,
    };
    Ok((a, kind))
}

/// §2.4.134 BrtBeginPCDFGRange.
fn range_group(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    let by = BY.get(usize::from(u8_at(d, 0)?));
    let by = by.ok_or_else(|| malformed("a group of a pivot table"))?;
    let flags = u8_at(d, 1)?;
    switch(&mut a, "autoStart", flags & 1 != 0, true);
    switch(&mut a, "autoEnd", flags & 2 != 0, true);
    if *by != "range" {
        text(&mut a, "groupBy", by);
    }
    let (start, end, step) = (f64_at(d, 2)?, f64_at(d, 10)?, f64_at(d, 18)?);
    if flags & 4 != 0 {
        text(&mut a, "startDate", &day(start)?);
        text(&mut a, "endDate", &day(end)?);
    } else {
        number(&mut a, "startNum", start);
        number(&mut a, "endNum", end);
    }
    if (step - 1.0).abs() > f64::EPSILON {
        number(&mut a, "groupInterval", step);
    }
    Ok(a)
}

/// §2.4.132 BrtBeginPCDField.
fn field(d: &[u8]) -> Result<Field> {
    let (flags, more) = (u8_at(d, 0)?, u8_at(d, 1)?);
    if flags & 0x10 != 0 || u32_at(d, 16)? != 0 {
        return Err(malformed("a field of a cube"));
    }
    let mut s = Strings { d, at: 20 };
    let name = s.next()?;
    let mut attrs = String::new();
    text(&mut attrs, "name", &name);
    if let Some(caption) = s.next_if(flags & 8 != 0)? {
        text(&mut attrs, "caption", &caption);
    }
    let formula = if more & 1 != 0 {
        let cce = u32_at(d, s.at)? as usize;
        let rgce = slice(d, s.at + 4, cce)?.to_vec();
        let cb = u32_at(d, s.at + 4 + cce)? as usize;
        Some((rgce, slice(d, s.at + 8 + cce, cb)?.to_vec()))
    } else {
        None
    };
    let format = Some(u32_at(d, 2)?).filter(|f| *f != u32::MAX).unwrap_or(0);
    number(&mut attrs, "numFmtId", format);
    switch(&mut attrs, "serverField", flags & 1 != 0, false);
    switch(&mut attrs, "uniqueList", flags & 2 == 0, true);
    switch(&mut attrs, "databaseField", flags & 4 != 0, true);
    Ok(Field {
        name,
        attrs,
        formula,
        derived: flags & 4 == 0,
        ..Field::default()
    })
}

/// The text of a formula of a cache, which names `names` (`PtgSxName`).
fn parsed_formula((rgce, rgcb): &(Vec<u8>, Vec<u8>), names: Vec<String>) -> Result<String> {
    let ctx = FormulaCtx {
        pivot_names: names,
        ..FormulaCtx::default()
    };
    formula_to_text_with(Dialect::Biff12, rgce, rgcb, &ctx, (0, 0))
}

/// A calculated item while its records come.
#[derive(Default)]
struct CalcItem {
    formula: (Vec<u8>, Vec<u8>),
    names: Vec<String>,
    /// The item itself, a `pivotArea`.
    place: String,
    area: Option<Area>,
}

/// The records of the calculated items (§2.4.124 BrtBeginPCDCalcItem).
fn calculated_item(items: &mut Vec<CalcItem>, typ: u32, d: &[u8], fields: &[Field]) -> Result<()> {
    if typ == 245 {
        let cce = u32_at(d, 4)? as usize;
        let rgce = slice(d, 8, cce)?.to_vec();
        let cb = u32_at(d, 8 + cce)? as usize;
        let rgcb = slice(d, 12 + cce, cb)?.to_vec();
        items.push(CalcItem {
            formula: (rgce, rgcb),
            ..CalcItem::default()
        });
        return Ok(());
    }
    let Some(i) = items.last_mut() else {
        return Ok(());
    };
    if let Some(area) = &mut i.area {
        if let Some(xml) = area.record(typ, d)? {
            i.place = xml;
            i.area = None;
        }
        return Ok(());
    }
    match typ {
        xlsb_rule::BEGIN => i.area = Some(xlsb_rule::begin(d)?),
        // §2.4.178 BrtBeginPNPair: an item, by its number in the list or by its place in the
        // table (`Region[1]`, `Region[-1]`).
        259 => {
            let flags = u8_at(d, 0)?;
            let (field, item) = (u32_at(d, 1)? as usize, i32_at(d, 5)?);
            let field = fields.get(field);
            let field = field.ok_or_else(|| malformed("an item of a pivot cache"))?;
            let name = if flags & 1 == 0 {
                let name = usize::try_from(item).ok().and_then(|k| field.names.get(k));
                field_name(name.ok_or_else(|| malformed("an item of a pivot cache"))?)
            } else if flags & 2 != 0 {
                format!("{item:+}")
            } else {
                (item + 1).to_string()
            };
            i.names.push(format!("{}[{name}]", field_name(&field.name)));
        }
        _ => {}
    }
    Ok(())
}

fn definition(b: &[u8]) -> Result<Definition> {
    let mut head = None;
    let mut from = None;
    let mut fields: Vec<Field> = Vec::new();
    let mut calculated: Option<Vec<CalcItem>> = None;
    let mut ext = String::new();
    // Only the formulas of calculated items name values.
    let named = records(b).any(|r| r.typ == 243);
    // Where values go: to the list of the field or to that of its group.
    let mut in_group = false;
    for rec in records(b) {
        let d = rec.data;
        if fields.len() > MAX_FIELDS {
            return Err(malformed("fields of a pivot cache"));
        }
        match rec.typ {
            179 => head = Some(definition_attrs(d)?),
            185 if u32_at(d, 0)? != 0 => return Err(malformed("source of a pivot cache")),
            187 => from = Some(source(d)?),
            183 => {
                fields.push(field(d)?);
                in_group = false;
                continue;
            }
            // BrtBeginPCDHierarchies: a cube
            195 => return Err(malformed("a pivot cache of another kind")),
            243 => {
                calculated = Some(Vec::new());
                continue;
            }
            // §2.4.123 BrtBeginPCD14: the number slicers know the cache by
            1066 => {
                let id = u32_at(d, 5)?;
                if id != 0 {
                    ext = format!("<extLst><ext uri=\"{{725AE2AE-9491-48be-B2B4-4EB974FC3084}}\" xmlns:x14=\"{NS_X14}\"><x14:pivotCacheDefinition pivotCacheId=\"{id}\"/></ext></extLst>");
                }
                continue;
            }
            _ => {}
        }
        if let Some(items) = &mut calculated {
            calculated_item(items, rec.typ, d, &fields)?;
            continue;
        }
        let Some(f) = fields.last_mut() else {
            continue;
        };
        match rec.typ {
            189 => {
                let (attrs, kind) = shared_attrs(d)?;
                f.shared = attrs;
                f.inline = Some(kind);
            }
            191 if in_group || !named => run(
                if in_group { &mut f.group } else { &mut f.items },
                &mut Vec::new(),
                d,
            )?,
            191 => run(&mut f.items, &mut f.names, d)?,
            // BrtBeginPName: the field a formula names.
            255 => f.used.push(u32_at(d, 0)?),
            219 => {
                f.group.push_str("<fieldGroup");
                for (name, off) in [("par", 0), ("base", 4)] {
                    let id = u32_at(d, off)?;
                    if id != u32::MAX {
                        number(&mut f.group, name, id);
                    }
                }
                f.group.push('>');
                in_group = true;
            }
            223 => {
                let attrs = range_group(d)?;
                let _ = write!(f.group, "<rangePr{attrs}/>");
            }
            225 => {
                let _ = write!(f.group, "<discretePr count=\"{}\">", u32_at(d, 0)?);
            }
            226 => f.group.push_str("</discretePr>"),
            221 => {
                let _ = write!(f.group, "<groupItems count=\"{}\">", u32_at(d, 0)?);
            }
            222 => f.group.push_str("</groupItems>"),
            220 => {
                f.group.push_str("</fieldGroup>");
                in_group = false;
            }
            typ @ 20..=32 => {
                if in_group {
                    item(&mut f.group, typ, d)?;
                } else {
                    item(&mut f.items, typ, d)?;
                    if named {
                        f.names.extend(item_name(typ, d)?);
                    }
                }
            }
            _ => {}
        }
        if f.items.len() + f.group.len() > MAX_TEXT {
            return Err(malformed("a pivot cache too large"));
        }
    }
    let head = head.ok_or_else(|| malformed("a pivot cache without a definition"))?;
    let from = from.ok_or_else(|| malformed("a pivot cache without a source"))?;
    let kinds = (fields.iter().filter(|f| !f.derived))
        .map(|f| f.inline.unwrap_or(Inline::Text))
        .collect();
    let mut rest = format!(
        "{head}><cacheSource type=\"worksheet\"><worksheetSource{}/></cacheSource><cacheFields count=\"{}\">",
        from.attrs,
        fields.len()
    );
    let names: Vec<String> = fields.iter().map(|f| field_name(&f.name)).collect();
    for f in fields {
        let _ = write!(rest, "<cacheField{}", f.attrs);
        if let Some(tokens) = f.formula {
            let used = (f.used.iter()).map(|i| names.get(*i as usize).cloned());
            let used = used.map(|n| n.unwrap_or_else(|| "#NAME?".into())).collect();
            let formula = parsed_formula(&tokens, used)?;
            text(&mut rest, "formula", &formula);
        }
        rest.push('>');
        if f.inline.is_some() {
            let _ = write!(rest, "<sharedItems{}>{}</sharedItems>", f.shared, f.items);
        }
        rest.push_str(&f.group);
        rest.push_str("</cacheField>");
    }
    rest.push_str("</cacheFields>");
    // §18.10.1.9 calculatedItems
    if let Some(items) = calculated.filter(|i| !i.is_empty()) {
        let _ = write!(rest, "<calculatedItems count=\"{}\">", items.len());
        for i in items {
            rest.push_str("<calculatedItem");
            let formula = parsed_formula(&i.formula, i.names)?;
            text(&mut rest, "formula", &formula);
            let _ = write!(rest, ">{}</calculatedItem>", i.place);
        }
        rest.push_str("</calculatedItems>");
    }
    let _ = write!(rest, "{ext}</pivotCacheDefinition>");
    let start = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotCacheDefinition xmlns=\"{NS}\" xmlns:r=\"{NS_R}\""
    );
    Ok(Definition {
        xml: (start, rest),
        kinds,
        file: from.file,
    })
}

/// The rows of a cache: BrtPCRRecord with the values of every field one after the other, or
/// BrtPCRRecordDt followed by a record of each.
fn rows(b: &[u8], kinds: &[Inline]) -> Result<String> {
    let mut out = String::new();
    let mut count = 0usize;
    let mut open = false;
    for rec in records(b) {
        let d = rec.data;
        if matches!(rec.typ, 33 | 34 | 194) && open {
            out.push_str("</r>");
            open = false;
        }
        match rec.typ {
            33 => {
                out.push_str("<r>");
                let mut at = 0;
                for kind in kinds {
                    let (typ, size) = match kind {
                        Inline::Index => (26, 4),
                        Inline::Number => (21, 8),
                        Inline::Date => (25, 8),
                        Inline::Text => (24, wide_string(d, at)?.1),
                    };
                    item(&mut out, typ, slice(d, at, size)?)?;
                    at += size;
                }
                out.push_str("</r>");
                count += 1;
            }
            34 => {
                out.push_str("<r>");
                open = true;
                count += 1;
            }
            typ if open => {
                item(&mut out, typ, d)?;
            }
            _ => {}
        }
        if out.len() > MAX_TEXT {
            return Err(malformed("a pivot cache too large"));
        }
    }
    if open {
        out.push_str("</r>");
    }
    Ok(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotCacheRecords xmlns=\"{NS}\" xmlns:r=\"{NS_R}\" count=\"{count}\">{out}</pivotCacheRecords>"
    ))
}

/// §2.5.105 PivotItemType as §18.18.43 `ST_ItemType`; 0: a value.
const ITEM_TYPES: [&str; 14] = [
    "default", "sum", "countA", "avg", "max", "min", "product", "count", "stdDev", "stdDevP",
    "var", "varP", "grand", "blank",
];

fn item_type(out: &mut String, typ: u8) -> Result<()> {
    if let Some(k) = usize::from(typ).checked_sub(1) {
        let name = ITEM_TYPES.get(k);
        let name = name.ok_or_else(|| malformed("an item of a pivot table"))?;
        text(out, "t", name);
    }
    Ok(())
}

/// Bits of a record from byte `from` on.
pub(crate) fn bits(d: &[u8], from: usize) -> impl Fn(usize) -> bool + '_ {
    move |k| d.get(from + k / 8).is_some_and(|b| b >> (k % 8) & 1 != 0)
}

/// §2.4.278 BrtBeginSXView: its attributes and the number of the cache.
fn view(d: &[u8]) -> Result<(String, u32)> {
    let mut a = String::new();
    // Bit 0 is the first after the version.
    let bit = bits(d, 1);
    let cache = u32_at(d, 28)?;
    let mut s = Strings { d, at: 32 };
    text(&mut a, "name", &s.next()?);
    number(&mut a, "cacheId", cache);
    switch(&mut a, "dataOnRows", u8_at(d, 12)? & 1 != 0, false);
    let place = u32_at(d, 16)?;
    if place != u32::MAX {
        number(&mut a, "dataPosition", place);
    }
    let auto_format = u16_at(d, 20)?;
    // 1: none.
    if auto_format > 1 {
        number(&mut a, "autoFormatId", auto_format);
    }
    // The number its next chart gets.
    let chart_format = u32_at(d, 24)?;
    if chart_format != 0 {
        number(&mut a, "chartFormat", chart_format);
    }
    for (k, name) in [
        (48, "applyNumberFormats"),
        (51, "applyBorderFormats"),
        (49, "applyFontFormats"),
        (52, "applyPatternFormats"),
        (50, "applyAlignmentFormats"),
        (53, "applyWidthHeightFormats"),
    ] {
        number(&mut a, name, u8::from(bit(k)));
    }
    let data = s.next_if(bit(43))?;
    text(&mut a, "dataCaption", data.as_deref().unwrap_or("Values"));
    let mut named = |a: &mut String, name: &str, there: bool| -> Result<()> {
        if let Some(v) = s.next_if(there)? {
            text(a, name, &v);
        }
        Ok(())
    };
    named(&mut a, "grandTotalCaption", bit(44))?;
    named(&mut a, "errorCaption", bit(33) && !bit(62))?;
    named(&mut a, "missingCaption", bit(34) && !bit(63))?;
    switch(&mut a, "showError", bit(33), false);
    switch(&mut a, "showMissing", bit(34), true);
    named(&mut a, "pageStyle", bit(45))?;
    named(&mut a, "pivotTableStyle", bit(46))?;
    named(&mut a, "vacatedStyle", bit(47))?;
    named(&mut a, "tag", bit(54))?;
    named(&mut a, "colHeaderCaption", bit(67))?;
    named(&mut a, "rowHeaderCaption", bit(66))?;
    number(&mut a, "updatedVersion", u8_at(d, 14)?);
    number(&mut a, "minRefreshableVersion", u8_at(d, 15)?);
    number(&mut a, "createdVersion", u8_at(d, 0)?);
    // §18.10.1.73 pivotTableDefinition: the switch, its bit, whether the bit says the opposite,
    // what holds without it.
    for (name, k, inverse, default) in [
        ("showItems", 0, false, true),
        ("editData", 1, false, false),
        ("disableFieldList", 2, false, false),
        ("showCalcMbrs", 4, true, true),
        ("visualTotals", 5, true, true),
        ("showMultipleLabel", 6, false, true),
        ("showDataDropDown", 8, true, true),
        ("showDrill", 12, true, true),
        ("printDrill", 13, false, false),
        ("showMemberPropertyTips", 14, false, true),
        ("showDataTips", 15, true, true),
        ("enableWizard", 28, false, true),
        ("enableDrill", 29, false, true),
        ("enableFieldProperties", 30, false, true),
        ("preserveFormatting", 31, false, true),
        ("useAutoFormatting", 32, false, false),
        ("pageOverThenDown", 35, false, false),
        ("subtotalHiddenItems", 36, false, false),
        ("rowGrandTotals", 37, false, true),
        ("colGrandTotals", 38, false, true),
        ("fieldPrintTitles", 39, false, false),
        ("itemPrintTitles", 41, false, false),
        ("mergeItem", 42, false, false),
        ("showDropZones", 24, true, true),
        ("showEmptyRow", 26, false, false),
        ("showEmptyCol", 27, false, false),
        ("showHeaders", 23, true, true),
        ("compact", 56, false, true),
        ("outline", 57, false, false),
        ("outlineData", 58, false, false),
        ("compactData", 59, false, true),
        ("published", 61, false, false),
        ("gridDropZones", 60, true, false),
        ("immersive", 64, true, true),
        ("multipleFieldFilters", 65, true, true),
        ("fieldListSortAscending", 68, false, false),
        ("customListSort", 70, true, true),
    ] {
        switch(&mut a, name, bit(k) != inverse, default);
    }
    let wrap = u8_at(d, 13)?;
    if wrap != 0 {
        number(&mut a, "pageWrap", wrap);
    }
    let indent = u8_at(d, 3)? & 0x7F;
    if indent != 1 {
        number(&mut a, "indent", indent);
    }
    Ok((a, cache))
}

/// §2.4.253 BrtBeginSXLocation.
fn location(d: &[u8]) -> Result<String> {
    let range = crate::xlsb_look::rfx(d, 0).ok_or_else(|| malformed("place of a pivot table"))?;
    let mut a = String::new();
    text(&mut a, "ref", &range.to_string());
    for (name, off, from) in [
        ("firstHeaderRow", 16, range.first.row),
        ("firstDataRow", 20, range.first.row),
        ("firstDataCol", 24, range.first.col),
    ] {
        number(&mut a, name, u32_at(d, off)?.saturating_sub(from));
    }
    for (name, off) in [("rowPageCount", 28), ("colPageCount", 32)] {
        let count = u32_at(d, off)?;
        if count != 0 {
            number(&mut a, name, count);
        }
    }
    Ok(a)
}

/// §2.4.273 BrtBeginSXVD.
fn pivot_field(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    let axis = u8_at(d, 0)?;
    let (sub, flag, more) = (bits(d, 1), bits(d, 3), bits(d, 8));
    let mut s = Strings { d, at: 20 };
    if let Some(name) = s.next_if(flag(5))? {
        text(&mut a, "name", &name);
    }
    let axis_name = match axis & 7 {
        0 => None,
        1 => Some("axisRow"),
        2 => Some("axisCol"),
        _ => Some("axisPage"),
    };
    if let Some(axis) = axis_name {
        text(&mut a, "axis", axis);
    }
    switch(&mut a, "dataField", axis & 8 != 0, false);
    if let Some(caption) = s.next_if(flag(6))? {
        text(&mut a, "subtotalCaption", &caption);
    }
    switch(&mut a, "showDropDowns", !flag(1), true);
    switch(&mut a, "compact", flag(4), true);
    let format = u32_at(d, 4)?;
    if format != 0 && format != u32::MAX {
        number(&mut a, "numFmtId", format);
    }
    for (name, k, inverse, default) in [
        ("outline", 6, false, true),
        ("subtotalTop", 8, false, true),
        ("dragToRow", 0, false, true),
        ("dragToCol", 1, false, true),
        ("multipleItemSelectionAllowed", 19, false, false),
        ("dragToPage", 2, false, true),
        ("dragToData", 4, false, true),
        ("dragOff", 3, false, true),
        ("showAll", 5, false, true),
        ("insertBlankRow", 7, false, false),
        ("serverField", 9, false, false),
        ("insertPageBreak", 11, false, false),
        ("autoShow", 14, false, false),
        ("topAutoShow", 15, false, true),
        ("measureFilter", 17, false, false),
        ("includeNewItemsInFilter", 18, true, false),
    ] {
        switch(&mut a, name, more(k) != inverse, default);
    }
    let shown = u32_at(d, 12)?;
    if shown != 10 && shown <= 1_048_576 {
        number(&mut a, "itemPageCount", shown);
    }
    if more(12) {
        let way = if more(13) { "ascending" } else { "descending" };
        text(&mut a, "sortType", way);
    }
    let rank = u32_at(d, 16)?;
    if more(14) && rank != u32::MAX {
        number(&mut a, "rankBy", rank);
    }
    // With subtotals of its own a field has no other.
    if !(1..12).any(&sub) {
        switch(&mut a, "defaultSubtotal", sub(0), true);
    }
    for (k, name) in SUBTOTALS.iter().enumerate() {
        switch(&mut a, name, sub(k + 1), false);
    }
    Ok(a)
}

/// §2.4.277 BrtBeginSXVI.
fn pivot_item(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    let flags = u16_at(d, 1)?;
    let bit = |k: u32| flags >> k & 1 != 0;
    let mut s = Strings { d, at: 7 };
    if let Some(name) = s.next_if(bit(4))? {
        text(&mut a, "n", &name);
    }
    let typ = u8_at(d, 0)?;
    item_type(&mut a, typ)?;
    switch(&mut a, "h", bit(0), false);
    switch(&mut a, "sd", !bit(1), true);
    switch(&mut a, "f", bit(2), false);
    switch(&mut a, "m", bit(3), false);
    if typ == 0 {
        number(&mut a, "x", u32_at(d, 3)?);
    }
    Ok(a)
}

/// §2.4.252 BrtBeginSXLI: a line of the rows or of the columns.
fn line(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    item_type(&mut a, u8_at(d, 2)?)?;
    let reuse = u16_at(d, 0)?;
    if reuse != 0 {
        number(&mut a, "r", reuse);
    }
    let data = u32_at(d, 8)?;
    if data != 0 && data != u32::MAX {
        number(&mut a, "i", data);
    }
    Ok(a)
}

/// §2.4.244 BrtBeginSXDI.
fn data_field(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    let mut s = Strings { d, at: 25 };
    if let Some(name) = s.next_if(u8_at(d, 24)? != 0)? {
        text(&mut a, "name", &name);
    }
    number(&mut a, "fld", u32_at(d, 0)?);
    let pick = |list: &[&'static str], off: usize| -> Result<&'static str> {
        let name = list.get(u32_at(d, off)? as usize).copied();
        name.ok_or_else(|| malformed("a value of a pivot table"))
    };
    let function = pick(&FUNCTIONS, 4)?;
    if function != "sum" {
        text(&mut a, "subtotal", function);
    }
    let shown = pick(&SHOWN, 8)?;
    if shown != "normal" {
        text(&mut a, "showDataAs", shown);
    }
    #[allow(clippy::cast_possible_wrap)]
    number(&mut a, "baseField", u32_at(d, 12)? as i32);
    number(&mut a, "baseItem", u32_at(d, 16)?);
    let format = u32_at(d, 20)?;
    if format != 0 && format != u32::MAX {
        number(&mut a, "numFmtId", format);
    }
    Ok(a)
}

/// §2.4.248 BrtBeginSXFILTER.
fn filter(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    number(&mut a, "fld", u32_at(d, 0)?);
    text(&mut a, "type", filter_type(u32_at(d, 8)?)?);
    #[allow(clippy::cast_possible_wrap)]
    number(&mut a, "evalOrder", u32_at(d, 12)? as i32);
    number(&mut a, "id", u32_at(d, 16)?);
    let measure = u32_at(d, 20)?;
    if measure != u32::MAX {
        number(&mut a, "iMeasureFld", measure);
    }
    let flags = u16_at(d, 28)?;
    let mut s = Strings { d, at: 30 };
    for (k, name) in ["name", "description", "stringValue1", "stringValue2"]
        .iter()
        .enumerate()
    {
        if let Some(v) = s.next_if(flags >> k & 1 != 0)? {
            text(&mut a, name, &v);
        }
    }
    Ok(a)
}

/// The numbers of a record from `off` on.
fn numbers(d: &[u8], off: usize) -> impl Iterator<Item = u32> + '_ {
    let rest = d.get(off..).unwrap_or_default();
    rest.chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}

/// §18.10.1.5 autoSortScope: the value a field is sorted by.
pub(crate) fn sorted_by(value: u32) -> String {
    format!("<autoSortScope><pivotArea dataOnly=\"0\" outline=\"0\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"{value}\"/></reference></references></pivotArea></autoSortScope>")
}

/// The table of a part, and the number of its cache.
fn table(b: &[u8], dxfs: usize) -> Result<(String, u32)> {
    let mut cache = None;
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotTableDefinition xmlns=\"{NS}\""
    );
    // What follows the attributes, in the order of the schema.
    let (mut place, mut fields, mut lines) = (String::new(), String::new(), String::new());
    let (mut pages, mut data, mut style) = (String::new(), String::new(), String::new());
    let (mut filters, mut exts) = (String::new(), String::new());
    let mut auto = XlsbFilter::default();
    // Within: the sort of a field, a filter, one value field.
    let (mut sort, mut in_filter, mut open_data) = (false, false, false);
    // §18.10.1.33 formats, §18.10.1.19 conditionalFormats, §18.10.1.13 chartFormats
    let mut looks = String::new();
    let mut area: Option<Area> = None;
    let mut newer = false;
    let mut fill_down = false;
    let count = |tag: &str, d: &[u8]| -> Result<String> {
        Ok(format!("<{tag} count=\"{}\">", u32_at(d, 0)?))
    };
    for rec in records(b) {
        let d = rec.data;
        if in_filter {
            if rec.typ == 602 {
                in_filter = false;
                let f = std::mem::take(&mut auto).finish(dxfs);
                let f = f.ok_or_else(|| malformed("a filter of a pivot table"))?;
                filters.push_str(&bo_xlsx::auto_filter_xml(&f));
                filters.push_str("</filter>");
            } else {
                auto.record(rec.typ, d)?;
            }
            continue;
        }
        // Rules of the 2010 extension: conditional formats keep to their cells.
        if newer {
            newer = rec.typ != 1150;
            continue;
        }
        if let Some(rule) = &mut area {
            if let Some(xml) = rule.record(rec.typ, d)? {
                if sort { &mut fields } else { &mut looks }.push_str(&xml);
                area = None;
            }
            continue;
        }
        match rec.typ {
            280 => {
                let (attrs, id) = view(d)?;
                out.push_str(&attrs);
                cache = Some(id);
            }
            314 => place = format!("<location{}/>", location(d)?),
            287 => fields.push_str(&count("pivotFields", d)?),
            288 => fields.push_str("</pivotFields>"),
            285 => {
                let _ = write!(fields, "<pivotField{}>", pivot_field(d)?);
                fill_down = false;
            }
            283 => fields.push_str(&count("items", d)?),
            284 => fields.push_str("</items>"),
            282 => {
                let _ = write!(fields, "<item{}/>", pivot_item(d)?);
            }
            459 => {
                fields.push_str("<autoSortScope>");
                sort = true;
            }
            460 => {
                fields.push_str("</autoSortScope>");
                sort = false;
            }
            xlsb_rule::BEGIN => area = Some(xlsb_rule::begin(d)?),
            305 => looks.push_str(&count("formats", d)?),
            306 => looks.push_str("</formats>"),
            // §2.4.246 BrtBeginSXFormat
            303 => {
                looks.push_str("<format");
                let dxf = u32_at(d, 2)?;
                if u16_at(d, 0)? == 0 {
                    text(&mut looks, "action", "blank");
                } else if (dxf as usize) < dxfs {
                    number(&mut looks, "dxfId", dxf);
                }
                looks.push('>');
            }
            304 => looks.push_str("</format>"),
            560 => looks.push_str(&count("conditionalFormats", d)?),
            561 => looks.push_str("</conditionalFormats>"),
            // §2.4.238 BrtBeginSXCondFmt
            558 => {
                looks.push_str("<conditionalFormat");
                match u32_at(d, 0)? {
                    1 => text(&mut looks, "scope", "data"),
                    2 => text(&mut looks, "scope", "field"),
                    _ => {}
                }
                match u32_at(d, 4)? {
                    1 => text(&mut looks, "type", "all"),
                    2 => text(&mut looks, "type", "row"),
                    3 => text(&mut looks, "type", "column"),
                    _ => {}
                }
                number(&mut looks, "priority", u32_at(d, 8)?);
                looks.push('>');
            }
            559 => looks.push_str("</conditionalFormat>"),
            641 => looks.push_str(&count("pivotAreas", d)?),
            642 => looks.push_str("</pivotAreas>"),
            483 => looks.push_str(&count("chartFormats", d)?),
            484 => looks.push_str("</chartFormats>"),
            // §2.4.242 BrtBeginSXCrtFormat
            481 => {
                looks.push_str("<chartFormat");
                number(&mut looks, "chart", u32_at(d, 0)?);
                number(&mut looks, "format", u32_at(d, 4)?);
                switch(&mut looks, "series", u32_at(d, 8)? != 0, false);
                looks.push('>');
            }
            482 => looks.push_str("</chartFormat>"),
            1149 => newer = true,
            // BrtSXVD14
            1061 => fill_down = u32_at(d, 4)? != 0,
            286 => {
                if fill_down {
                    let _ = write!(fields, "<extLst><ext uri=\"{{2946ED86-A175-432a-8AC1-64E0C546D7DE}}\" xmlns:x14=\"{NS_X14}\"><x14:pivotField fillDownLabels=\"1\"/></ext></extLst>");
                    fill_down = false;
                }
                fields.push_str("</pivotField>");
            }
            309 | 311 => {
                let tag = if rec.typ == 309 {
                    "rowFields"
                } else {
                    "colFields"
                };
                lines.push_str(&count(tag, d)?);
                #[allow(clippy::cast_possible_wrap)]
                for x in numbers(d, 4) {
                    let _ = write!(lines, "<field x=\"{}\"/>", x as i32);
                }
                let _ = write!(lines, "</{tag}>");
            }
            299 => lines.push_str(&count("rowItems", d)?),
            300 => lines.push_str("</rowItems>"),
            301 => lines.push_str(&count("colItems", d)?),
            302 => lines.push_str("</colItems>"),
            297 => {
                let _ = write!(lines, "<i{}>", line(d)?);
            }
            298 => lines.push_str("</i>"),
            388 => {
                for v in numbers(d, 0) {
                    lines.push_str("<x");
                    if v != 0 {
                        number(&mut lines, "v", v);
                    }
                    lines.push_str("/>");
                }
            }
            291 => pages.push_str(&count("pageFields", d)?),
            292 => pages.push_str("</pageFields>"),
            289 => {
                let _ = write!(pages, "<pageField fld=\"{}\"", u32_at(d, 0)?);
                let item = u32_at(d, 4)?;
                if item <= 0x0010_0000 {
                    number(&mut pages, "item", item);
                }
                pages.push_str(" hier=\"-1\"/>");
            }
            295 => data.push_str(&count("dataFields", d)?),
            296 => data.push_str("</dataFields>"),
            293 => {
                let _ = write!(data, "<dataField{}>", data_field(d)?);
                open_data = true;
            }
            // BrtSXDI14
            1044 if open_data => {
                const SHOWN: [&str; 6] = [
                    "percentOfParentRow",
                    "percentOfParentCol",
                    "percentOfParent",
                    "percentOfRunningTotal",
                    "rankAscending",
                    "rankDescending",
                ];
                let shown = (u32_at(d, 4)? as usize).checked_sub(9);
                if let Some(shown) = shown.and_then(|k| SHOWN.get(k)) {
                    let _ = write!(data, "<extLst><ext uri=\"{{E15A36E0-9728-4e99-A89B-3F7291B0FE68}}\" xmlns:x14=\"{NS_X14}\"><x14:dataField pivotShowAs=\"{shown}\"/></ext></extLst>");
                }
            }
            294 => {
                data.push_str("</dataField>");
                open_data = false;
            }
            // BrtTableStyleClient
            513 => {
                let flags = u16_at(d, 0)?;
                let (name, _) = wide_string(d, 2)?;
                style.push_str("<pivotTableStyleInfo");
                if !name.is_empty() {
                    text(&mut style, "name", &name);
                }
                for (k, name) in [
                    (4, "showRowHeaders"),
                    (5, "showColHeaders"),
                    (2, "showRowStripes"),
                    (3, "showColStripes"),
                    (1, "showLastColumn"),
                ] {
                    number(&mut style, name, flags >> k & 1);
                }
                style.push_str("/>");
            }
            599 => filters.push_str(&count("filters", d)?),
            600 => filters.push_str("</filters>"),
            601 => {
                let _ = write!(filters, "<filter{}>", filter(d)?);
                in_filter = true;
            }
            // BrtBeginSXView14
            1062 => {
                let mut a = String::new();
                let mut s = Strings { d, at: 9 };
                for name in ["altText", "altTextSummary"] {
                    let v = s.next()?;
                    if !v.is_empty() {
                        text(&mut a, name, &v);
                    }
                }
                let flags = u8_at(d, 4)?;
                switch(&mut a, "fillDownLabelsDefault", flags & 1 != 0, false);
                switch(&mut a, "hideValuesRow", flags & 0x10 == 0, false);
                if !a.is_empty() {
                    exts = format!("<extLst><ext uri=\"{{962EF5D1-5CA2-4c93-8EF4-DBF5C05439D2}}\" xmlns:x14=\"{NS_X14}\"><x14:pivotTableDefinition{a}/></ext></extLst>");
                }
            }
            _ => {}
        }
    }
    let cache = cache.ok_or_else(|| malformed("a part without a pivot table"))?;
    if sort || in_filter || newer || area.is_some() || place.is_empty() {
        return Err(malformed("a pivot table cut short"));
    }
    let _ = write!(
        out,
        ">{place}{fields}{lines}{pages}{data}{looks}{style}{filters}{exts}</pivotTableDefinition>"
    );
    Ok((out, cache))
}

/// The same part name with the ending of an XML part.
pub(crate) fn xml_name(name: &str) -> String {
    format!("{}.xml", name.strip_suffix(".bin").unwrap_or(name))
}

/// Relationships: number, kind, target.
fn rels(list: &[(&str, &str, String, TargetMode)]) -> Vec<u8> {
    let mut out = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">".to_owned();
    for (id, kind, target, mode) in list {
        let mode = match mode {
            TargetMode::External => " TargetMode=\"External\"",
            TargetMode::Internal => "",
        };
        let _ = write!(
            out,
            "<Relationship Id=\"{id}\" Type=\"{NS_R}/{kind}\" Target=\"{}\"{mode}/>",
            esc(target)
        );
    }
    out.push_str("</Relationships>");
    out.into_bytes()
}

/// The only relationship of a part.
fn one_rel(kind: &str, target: &str) -> Vec<u8> {
    rels(&[("rId1", kind, target.to_owned(), TargetMode::Internal)])
}

/// A part written from records that may end in the middle of a table: what is not closed is not
/// kept, it would spoil the whole workbook it is saved in.
pub(crate) fn whole(xml: String) -> Result<Vec<u8>> {
    if bo_opc::xml::well_formed(&xml) {
        Ok(xml.into_bytes())
    } else {
        Err(malformed("a pivot table cut short"))
    }
}

impl Pivots {
    fn put(&mut self, name: &str, kind: Option<&str>, data: Vec<u8>) {
        self.parts.push(OpaquePart {
            name: name.to_owned(),
            content_type: kind.map(|k| format!("{CT}{k}+xml")),
            data,
        });
    }

    /// The cache `id` as parts of the usual names, with its rows when there are any.
    pub(crate) fn add_cache(&mut self, id: u32, definition: Vec<u8>, rows: Option<Vec<u8>>) {
        let to = format!("/xl/pivotCache/pivotCacheDefinition{id}.xml");
        if let Some(rows) = rows {
            let at = format!("/xl/pivotCache/pivotCacheRecords{id}.xml");
            self.put(&at, Some("pivotCacheRecords"), rows);
            self.put(
                &rels_part_name(&to),
                None,
                one_rel("pivotCacheRecords", &at),
            );
        }
        self.put(&to, Some("pivotCacheDefinition"), definition);
        self.caches.push((id, to));
    }

    /// The next table, on the sheet `sheet`; false when there is no cache `id`.
    pub(crate) fn add_table(&mut self, sheet: usize, id: u32, xml: Vec<u8>) -> bool {
        let Some((_, cache)) = self.caches.iter().find(|c| c.0 == id) else {
            return false;
        };
        let links = one_rel("pivotCacheDefinition", cache);
        let to = format!("/xl/pivotTables/pivotTable{}.xml", self.tables.len() + 1);
        self.put(&to, Some("pivotTable"), xml);
        self.put(&rels_part_name(&to), None, links);
        self.tables.push((sheet, to));
        true
    }

    /// The cache `id` in the part `name`.
    ///
    /// # Errors
    /// One that is damaged or of a kind that is not read.
    pub(crate) fn cache(&mut self, pkg: &Package, id: u32, name: &str) -> Result<()> {
        let part = (pkg.part(name)).ok_or_else(|| malformed("a pivot cache without a part"))?;
        let d = definition(&part.data)?;
        let to = xml_name(name);
        let links = pkg.relationships(name).unwrap_or_default();
        let records = links
            .iter()
            .find(|r| r.mode == TargetMode::Internal && r.rel_type.ends_with("/pivotCacheRecords"));
        let records = records.map(|r| resolve_target(name, &r.target));
        let mut link = "";
        let mut out = Vec::new();
        if let Some(id) = &d.file {
            let file = links.iter().find(|r| r.id == *id);
            let file = file.ok_or_else(|| malformed("a pivot cache without its file"))?;
            out.push((FILE_REL, "externalLinkPath", file.target.clone(), file.mode));
        }
        let mut values = None;
        if let Some(part) = records.as_deref().and_then(|n| pkg.part(n)) {
            let xml = whole(rows(&part.data, &d.kinds)?)?;
            values = Some((xml_name(&part.name), xml));
            link = " r:id=\"rId1\"";
        }
        let (head, rest) = d.xml;
        let xml = whole(format!("{head}{link}{rest}"))?;
        if let Some((at, values)) = values {
            self.put(&at, Some("pivotCacheRecords"), values);
            out.push(("rId1", "pivotCacheRecords", at, TargetMode::Internal));
        }
        if !out.is_empty() {
            self.put(&rels_part_name(&to), None, rels(&out));
        }
        self.put(&to, Some("pivotCacheDefinition"), xml);
        self.caches.push((id, to));
        Ok(())
    }

    /// The table in the part `name`, on the sheet `sheet`; its cache comes before.
    ///
    /// # Errors
    /// One that is damaged, or whose cache was not read.
    pub(crate) fn table(
        &mut self,
        pkg: &Package,
        sheet: usize,
        name: &str,
        dxfs: usize,
    ) -> Result<()> {
        let part = (pkg.part(name)).ok_or_else(|| malformed("a pivot table without a part"))?;
        let (xml, id) = table(&part.data, dxfs)?;
        let xml = whole(xml)?;
        let cache = self.caches.iter().find(|c| c.0 == id);
        let cache = cache.ok_or_else(|| malformed("a pivot table without its cache"))?;
        let cache = cache.1.clone();
        let to = xml_name(name);
        self.put(&to, Some("pivotTable"), xml);
        self.put(
            &rels_part_name(&to),
            None,
            rels(&[("rId1", "pivotCacheDefinition", cache, TargetMode::Internal)]),
        );
        self.tables.push((sheet, to));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::sheet::Lost;
    use crate::xlsb::records;
    use bo_opc::{Limits, Package};

    const FILE: &[u8] = include_bytes!("../../bo-engine/tests/fixtures/pivots.xlsb");

    /// One record as the file has it (§2.1.4).
    fn put(out: &mut Vec<u8>, typ: u32, data: &[u8]) {
        let mut number = |mut n: u32| loop {
            let low = (n & 0x7F) as u8;
            n >>= 7;
            out.push(low | if n > 0 { 0x80 } else { 0 });
            if n == 0 {
                break;
            }
        };
        number(typ);
        number(data.len() as u32);
        out.extend_from_slice(data);
    }

    #[test]
    fn a_pivot_table_with_a_record_missing_is_whole_or_lost() {
        let pkg = Package::read(FILE, &Limits::default()).unwrap();
        let all = crate::read_xlsb_package(&pkg).unwrap();
        assert!(!all.lost.contains(&Lost::PivotTables));
        let (mut kept, mut lost) = (0, 0);
        for part in pkg.parts() {
            let name = part.name.to_ascii_lowercase();
            if !name.contains("pivot") || !name.ends_with(".bin") {
                continue;
            }
            let recs: Vec<_> = records(&part.data).collect();
            // Each kind of record once: the last of its kind.
            let mut kinds: Vec<u32> = recs.iter().map(|r| r.typ).collect();
            kinds.sort_unstable();
            kinds.dedup();
            for typ in kinds {
                let gone = recs.iter().rposition(|r| r.typ == typ).unwrap();
                for cut in [false, true] {
                    let mut data = Vec::new();
                    for (i, r) in recs.iter().enumerate() {
                        if i < gone || (i > gone && !cut) {
                            put(&mut data, r.typ, r.data);
                        }
                    }
                    let mut pkg = pkg.clone();
                    pkg.put_part(&part.name, data);
                    let Ok(wb) = crate::read_xlsb_package(&pkg) else {
                        continue;
                    };
                    for p in &wb.pivots.parts {
                        let xml = std::str::from_utf8(&p.data).unwrap();
                        assert!(bo_opc::xml::well_formed(xml), "{name} without {typ}");
                    }
                    if wb.pivots.tables.len() == all.pivots.tables.len() {
                        kept += 1;
                    } else {
                        assert!(wb.lost.contains(&Lost::PivotTables), "{name} {typ}");
                        lost += 1;
                    }
                }
            }
        }
        assert!(kept > 5 && lost > 5, "{kept} {lost}");
    }
}
