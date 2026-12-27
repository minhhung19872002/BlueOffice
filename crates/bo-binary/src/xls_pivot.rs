//! Pivot tables of a `.xls` as the parts of an `.xlsx`.
//!
//! The cache is a stream of its own ([MS-XLS] §2.1.7.12), the table stands among the records of
//! its sheet (§2.1.7.20.5, from SxView on). They say what the elements of ECMA-376 Part 1, §18.10
//! say and are written out as those, like the ones of a `.xlsb` (`xlsb_pivot.rs`). Tables over a
//! cube, an external connection, several ranges or another file are not read.

use crate::bytes::{f64_at, latin1, slice, u16_at, u32_at, u8_at, utf16};
use crate::filters::pivot_filter;
use crate::sheet::error_text;
use crate::xls::{records, xl_unicode_string};
use crate::xls_formula::{formula_to_text, FormulaCtx};
use crate::xlsb_pivot::{
    bits, date_time, esc, field_name, filter_type, number, sorted_by, switch, text, whole, Pivots,
    BY, FUNCTIONS, NS, NS_R, SHOWN, SUBTOTALS,
};
use crate::{malformed, Result};
use bo_model::sheet::{CellRange, CellRef};
use std::borrow::Cow;
use std::fmt::Write as _;

const EOF: u16 = 0x000A;
const BOF: u16 = 0x0809;
const CONTINUE: u16 = 0x003C;
/// Fields of one cache, values of one field.
const MAX_FIELDS: usize = 4096;
/// Text of one part.
const MAX_TEXT: usize = 256 << 20;

/// `ST_ItemType` (§18.18.43) of the lines of a table, [MS-XLS] §2.5.259 SXLIItem.itmType.
const LINES: [&str; 14] = [
    "default", "sum", "countA", "count", "avg", "max", "min", "product", "stdDev", "stdDevP",
    "var", "varP", "grand", "blank",
];
/// The same of the items of a field, §2.4.312 SXVI.itmType.
const ITEMS: [&str; 12] = [
    "default", "sum", "countA", "avg", "max", "min", "product", "count", "stdDev", "stdDevP",
    "var", "varP",
];

type Records<'a> = Vec<(u16, Cow<'a, [u8]>)>;

/// The records of the substream at `pos`, those of what is inside it left out, each with its
/// Continue records.
fn whole_records(stream: &[u8], pos: usize) -> Records<'_> {
    let mut out: Records<'_> = Vec::new();
    let mut depth = 0usize;
    for rec in records(stream, pos) {
        match rec.typ {
            BOF => depth += 1,
            EOF if depth <= 1 => break,
            EOF => depth -= 1,
            _ if depth > 1 => {}
            CONTINUE => {
                if let Some((_, d)) = out.last_mut() {
                    d.to_mut().extend_from_slice(rec.data);
                }
            }
            typ => out.push((typ, Cow::Borrowed(rec.data))),
        }
    }
    out
}

/// §2.5.296 XLUnicodeStringNoCch of `count` characters, and its size.
fn chars(d: &[u8], off: usize, count: u16) -> Result<(String, usize)> {
    let count = usize::from(count);
    Ok(if u8_at(d, off)? & 1 != 0 {
        (utf16(slice(d, off + 1, count * 2)?), 1 + count * 2)
    } else {
        (latin1(slice(d, off + 1, count)?), 1 + count)
    })
}

/// The same, or nothing when the count is 0xFFFF.
fn chars_if(d: &[u8], off: usize, count: u16) -> Result<(Option<String>, usize)> {
    if count == u16::MAX {
        return Ok((None, 0));
    }
    chars(d, off, count).map(|(s, used)| (Some(s), used))
}

/// One value of a cache.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Nil,
    Number(f64),
    Bool(bool),
    Error(u8),
    Text(String),
    Date(String),
}

impl Value {
    /// The SXOPER production of §2.1.7.12.
    fn read(typ: u16, d: &[u8]) -> Result<Option<Value>> {
        Ok(Some(match typ {
            0xC9 => Value::Number(f64_at(d, 0)?),
            0xCA => Value::Bool(u8_at(d, 0)? != 0),
            0xCB => Value::Error(u8_at(d, 0)?),
            0xCD => Value::Text(chars_if(d, 2, u16_at(d, 0)?)?.0.unwrap_or_default()),
            0xCE => Value::Date(date_time(d, 0)?),
            0xCF => Value::Nil,
            _ => return Ok(None),
        }))
    }

    fn write(&self, out: &mut String, more: &str) {
        let _ = match self {
            Value::Nil => write!(out, "<m{more}/>"),
            Value::Number(n) => write!(out, "<n v=\"{n}\"{more}/>"),
            Value::Bool(b) => write!(out, "<b v=\"{}\"{more}/>", u8::from(*b)),
            Value::Error(e) => write!(out, "<e v=\"{}\"{more}/>", esc(&error_text(*e))),
            Value::Text(s) => write!(out, "<s v=\"{}\"{more}/>", esc(s)),
            Value::Date(d) => write!(out, "<d v=\"{d}\"{more}/>"),
        };
    }

    /// As a formula names the item.
    fn caption(&self) -> String {
        match self {
            Value::Nil => "(blank)".into(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.into(),
            Value::Error(e) => error_text(*e),
            Value::Text(s) | Value::Date(s) => s.clone(),
        }
    }
}

/// §18.10.1.90 sharedItems: what kinds of values there are.
#[derive(Default)]
struct Kinds {
    blank: bool,
    text: bool,
    date: Option<(String, String)>,
    number: Option<(f64, f64)>,
    fraction: bool,
}

impl Kinds {
    fn add(&mut self, v: &Value) {
        match v {
            Value::Nil => self.blank = true,
            Value::Number(n) => {
                self.fraction |= n.fract() != 0.0;
                let (min, max) = self.number.unwrap_or((*n, *n));
                self.number = Some((min.min(*n), max.max(*n)));
            }
            Value::Date(d) => {
                let (min, max) = self.date.get_or_insert_with(|| (d.clone(), d.clone()));
                if *d < *min {
                    min.clone_from(d);
                }
                if *d > *max {
                    max.clone_from(d);
                }
            }
            _ => self.text = true,
        }
    }

    fn attrs(&self) -> String {
        let (number_there, date_there) = (self.number.is_some(), self.date.is_some());
        let kinds = u8::from(self.text) + u8::from(number_there) + u8::from(date_there);
        let mut a = String::new();
        if kinds == 0 && !self.blank {
            return a;
        }
        switch(
            &mut a,
            "containsSemiMixedTypes",
            self.text || self.blank,
            true,
        );
        switch(&mut a, "containsNonDate", !date_there || kinds > 1, true);
        switch(&mut a, "containsDate", date_there, false);
        switch(&mut a, "containsString", self.text, true);
        switch(&mut a, "containsBlank", self.blank, false);
        switch(&mut a, "containsMixedTypes", kinds > 1, false);
        switch(&mut a, "containsNumber", number_there, false);
        switch(
            &mut a,
            "containsInteger",
            number_there && !self.fraction,
            false,
        );
        if let Some((min, max)) = self.number {
            number(&mut a, "minValue", min);
            number(&mut a, "maxValue", max);
        } else if let Some((min, max)) = self.date.as_ref().filter(|_| kinds == 1) {
            text(&mut a, "minDate", min);
            text(&mut a, "maxDate", max);
        }
        a
    }
}

/// A field of a cache (§2.4.283 SXFDB and what follows it).
#[derive(Default)]
struct Field {
    flags: u16,
    name: String,
    parent: Option<u16>,
    base: Option<u16>,
    /// How many of the values come from grouping; they stand first.
    grouped: usize,
    groups: Vec<Value>,
    values: Vec<Value>,
    range: Option<String>,
    /// Numbers and dates of the range still to come.
    range_left: usize,
    range_at: usize,
    /// For each value of the base field the group it is in.
    places: Vec<u16>,
    formula: Option<usize>,
}

impl Field {
    fn new(d: &[u8]) -> Result<Field> {
        let flags = u16_at(d, 0)?;
        let there = |off: usize| u16_at(d, off).map(|v| Some(v).filter(|v| *v != u16::MAX));
        let grouped = usize::from(u16_at(d, 8)?);
        Ok(Field {
            flags,
            name: xl_unicode_string(d, 14)?.0,
            parent: there(2)?.filter(|_| flags & 8 != 0),
            base: there(4)?.filter(|_| grouped > 0),
            grouped,
            ..Field::default()
        })
    }

    fn put(&mut self, v: Value) -> Result<()> {
        if self.range_left > 0 {
            return self.range(&v);
        }
        if self.groups.len() < self.grouped {
            self.groups.push(v);
        } else {
            self.values.push(v);
        }
        if self.values.len() > 1 << 20 {
            return Err(malformed("values of a pivot cache"));
        }
        Ok(())
    }

    /// §2.4.300 SXRng as §18.10.1.77 rangePr.
    fn begin_range(&mut self, d: &[u8]) -> Result<()> {
        let flags = u16_at(d, 0)?;
        let by = BY[usize::from(flags >> 2 & 7)];
        let mut a = String::new();
        switch(&mut a, "autoStart", flags & 1 != 0, true);
        switch(&mut a, "autoEnd", flags & 2 != 0, true);
        if by != "range" {
            text(&mut a, "groupBy", by);
        }
        self.range = Some(a);
        (self.range_left, self.range_at) = (3, 0);
        Ok(())
    }

    fn range(&mut self, v: &Value) -> Result<()> {
        let a = self.range.get_or_insert_with(String::new);
        match (v, self.range_at) {
            (Value::Number(n), k @ 0..=1) => {
                number(a, ["startNum", "endNum"][k], n);
            }
            (Value::Date(d), k @ 0..=1) => {
                text(a, ["startDate", "endDate"][k], d);
            }
            (Value::Number(n), 2) => {
                if (n - 1.0).abs() > f64::EPSILON {
                    number(a, "groupInterval", n);
                }
            }
            _ => return Err(malformed("a group of a pivot table")),
        }
        self.range_at += 1;
        self.range_left -= 1;
        Ok(())
    }

    /// §18.10.1.33 fieldGroup.
    fn group(&self, out: &mut String) {
        if self.parent.is_none() && self.grouped == 0 {
            return;
        }
        out.push_str("<fieldGroup");
        for (name, id) in [("par", self.parent), ("base", self.base)] {
            if let Some(id) = id {
                number(out, name, id);
            }
        }
        out.push('>');
        if let Some(range) = &self.range {
            let _ = write!(out, "<rangePr{range}/>");
        } else if !self.places.is_empty() {
            let _ = write!(out, "<discretePr count=\"{}\">", self.places.len());
            for place in &self.places {
                let _ = write!(out, "<x v=\"{place}\"/>");
            }
            out.push_str("</discretePr>");
        }
        if self.grouped > 0 {
            let _ = write!(out, "<groupItems count=\"{}\">", self.groups.len());
            for v in &self.groups {
                v.write(out, "");
            }
            out.push_str("</groupItems>");
        }
        out.push_str("</fieldGroup>");
    }

    /// The items the items of a table point at.
    fn items(&self) -> &[Value] {
        if self.grouped > 0 {
            &self.groups
        } else {
            &self.values
        }
    }
}

/// A field, and the item of a field.
type FormulaName = (Option<u16>, Option<(u16, u16)>);

/// §2.4.286 SxFmla with its names, and for a calculated item what it is.
#[derive(Default)]
struct Formula {
    rgce: Vec<u8>,
    /// Fields (§2.4.294 SxName) and items (§2.4.297 SXPair).
    names: Vec<FormulaName>,
    /// The item it is: the field and the numbers of items (§2.4.285 SxFilt, §2.4.291 SxItm).
    item: Vec<(u16, Vec<u16>)>,
    of_item: bool,
}

impl Formula {
    fn text(&self, fields: &[Field]) -> Result<String> {
        let name = |(field, item): &FormulaName| {
            let field_of = |k: u16| fields.get(usize::from(k));
            if let Some((field, item)) = item {
                let of = field_of(*field)?;
                let caption = field_name(&of.items().get(usize::from(*item))?.caption());
                // The item of another field needs its name.
                let own = self.item.iter().any(|(f, _)| f == field);
                return Some(if own {
                    caption
                } else {
                    format!("{}[{caption}]", field_name(&of.name))
                });
            }
            field_of((*field)?).map(|f| field_name(&f.name))
        };
        let ctx = FormulaCtx {
            pivot_names: (self.names.iter())
                .map(|n| name(n).unwrap_or_else(|| "#NAME?".into()))
                .collect(),
            ..FormulaCtx::default()
        };
        formula_to_text(&self.rgce, &[], &ctx, (0, 0))
    }
}

/// What the workbook itself says of a cache (§2.1.7.20.3 PIVOTCACHEDEFINITION).
pub(crate) struct CacheHead {
    /// The stream it is in.
    pub stream: u16,
    source: Result<String>,
    versions: Option<(u8, u8)>,
    ghosts: u32,
}

/// The caches the globals of a workbook name, in the order the tables count them.
pub(crate) fn heads(stream: &[u8]) -> Vec<CacheHead> {
    let mut out: Vec<CacheHead> = Vec::new();
    for (typ, d) in whole_records(stream, 0) {
        if typ == 0xD5 && out.len() < 4096 {
            out.push(CacheHead {
                stream: u16_at(&d, 0).unwrap_or(0),
                source: Err(malformed("source of a pivot cache")),
                versions: None,
                ghosts: u32::MAX,
            });
        }
        let Some(head) = out.last_mut() else {
            continue;
        };
        match typ {
            0x51 => head.source = range_source(&d),
            0x52 => head.source = name_source(&d),
            // SXAddl_SXCCache_SXDVer10Info
            0x864 if d.get(4..6) == Some(&[3, 2]) => {
                head.versions = u8_at(&d, 16).ok().zip(u8_at(&d, 17).ok());
                head.ghosts = u32_at(&d, 12).unwrap_or(u32::MAX);
            }
            _ => {}
        }
    }
    out
}

/// §2.5.75 DConFile that names a sheet of this workbook.
fn own_sheet(d: &[u8], off: usize, count: u16) -> Result<String> {
    let (s, _) = chars(d, off, count)?;
    match s.strip_prefix('\u{2}') {
        Some(sheet) => Ok(sheet.to_owned()),
        None => Err(malformed("a pivot table over another file")),
    }
}

/// §2.4.86 DConRef.
fn range_source(d: &[u8]) -> Result<String> {
    let range = CellRange {
        first: CellRef {
            row: u16_at(d, 0)?.into(),
            col: u8_at(d, 4)?.into(),
        },
        last: CellRef {
            row: u16_at(d, 2)?.into(),
            col: u8_at(d, 5)?.into(),
        },
    };
    let mut a = String::new();
    text(&mut a, "ref", &range.to_string());
    text(&mut a, "sheet", &own_sheet(d, 8, u16_at(d, 6)?)?);
    Ok(a)
}

/// §2.4.85 DConName.
fn name_source(d: &[u8]) -> Result<String> {
    let (name, used) = xl_unicode_string(d, 0)?;
    let count = u16_at(d, used)?;
    let mut a = String::new();
    text(&mut a, "name", &name);
    if count > 0 {
        text(&mut a, "sheet", &own_sheet(d, used + 2, count)?);
    }
    Ok(a)
}

/// A cache as two parts, and the names of its fields.
struct Cache {
    definition: String,
    rows: Option<String>,
    fields: Vec<String>,
}

#[allow(clippy::too_many_lines)]
fn cache(stream: &[u8], head: &CacheHead) -> Result<Cache> {
    let Ok(source) = &head.source else {
        return Err(malformed("source of a pivot cache"));
    };
    let mut db = None;
    let mut date = 0.0;
    let mut fields: Vec<Field> = Vec::new();
    let mut formulas: Vec<Formula> = Vec::new();
    let mut lines: Vec<(Vec<u8>, Vec<Value>)> = Vec::new();
    let mut in_rows = false;
    let mut size = 0usize;
    for (typ, d) in whole_records(stream, 0) {
        let d = &d[..];
        match typ {
            0xC6 => db = Some(d.to_vec()),
            0x122 => date = f64_at(d, 0)?,
            0xC7 => {
                if fields.len() >= MAX_FIELDS {
                    return Err(malformed("fields of a pivot cache"));
                }
                fields.push(Field::new(d)?);
            }
            0xF9 => {
                let rgce = slice(d, 4, u16_at(d, 0)?.into())?.to_vec();
                if let Some(f) = fields.last_mut() {
                    f.formula = Some(formulas.len());
                }
                formulas.push(Formula {
                    rgce,
                    ..Formula::default()
                });
            }
            0xF6 | 0xF8 | 0xF2 | 0xF5 | 0x103 => {
                let f = (formulas.last_mut()).ok_or_else(|| malformed("a pivot formula"))?;
                match typ {
                    0xF6 => f
                        .names
                        .push((Some(u16_at(d, 2)?).filter(|v| *v != u16::MAX), None)),
                    0xF8 => {
                        // By its place among those that are shown: not known here.
                        if u16_at(d, 6)? & 8 != 0 {
                            return Err(malformed("an item by its place"));
                        }
                        if let Some(name) = f.names.last_mut() {
                            name.1 = Some((u16_at(d, 0)?, u16_at(d, 2)?));
                        }
                    }
                    0xF2 => {
                        let field = u32_at(d, 0)? >> 16 & 0x3FF;
                        f.item.push((u16::try_from(field).unwrap_or(0), Vec::new()));
                    }
                    0xF5 => {
                        if let Some((_, items)) = f.item.last_mut() {
                            items.extend(
                                d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])),
                            );
                        }
                    }
                    _ => f.of_item = true,
                }
            }
            0xD8 => {
                if let Some(f) = fields.last_mut() {
                    f.begin_range(d)?;
                }
            }
            0xD9 => {
                if let Some(f) = fields.last_mut() {
                    f.places
                        .extend(d.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])));
                }
            }
            // SXInt: the step of a group of dates
            0xCC => {
                if let Some(f) = fields.last_mut() {
                    let step = u16_at(d, 0)?;
                    f.put(Value::Number(f64::from(step)))?;
                }
            }
            0xC8 => {
                in_rows = true;
                lines.push((d.to_vec(), Vec::new()));
            }
            _ => {
                let Some(v) = Value::read(typ, d)? else {
                    continue;
                };
                size += d.len();
                if size > MAX_TEXT {
                    return Err(malformed("a pivot cache too large"));
                }
                if in_rows {
                    if let Some((_, values)) = lines.last_mut() {
                        values.push(v);
                    }
                } else if let Some(f) = fields.last_mut() {
                    f.put(v)?;
                }
            }
        }
    }
    let db = db.ok_or_else(|| malformed("a pivot cache without a definition"))?;
    let own = usize::from(u16_at(&db, 10)?).min(fields.len());
    if fields.len() != usize::from(u16_at(&db, 12)?) {
        return Err(malformed("fields of a pivot cache"));
    }
    let rows = rows(&fields[..own], &lines)?;
    // §2.4.275 SXDB
    let flags = u16_at(&db, 6)?;
    let (last, min) = head.versions.unwrap_or((0, 0));
    let version = |v: u8| if v == u8::MAX { 0 } else { v };
    let mut a = String::new();
    // Older programs are kept from a cache of a newer one by these two.
    let newer = version(last) >= 3;
    switch(&mut a, "invalid", flags & 2 != 0 && !newer, false);
    switch(&mut a, "saveData", rows.is_some(), true);
    switch(&mut a, "refreshOnLoad", flags & 4 != 0, false);
    switch(&mut a, "optimizeMemory", flags & 8 != 0, false);
    switch(&mut a, "enableRefresh", flags & 0x20 != 0 || newer, true);
    let (who, _) = chars_if(&db, 20, u16_at(&db, 18)?)?;
    if let Some(who) = who {
        text(&mut a, "refreshedBy", &who);
    }
    if date.is_finite() && date > 0.0 {
        number(&mut a, "refreshedDate", date);
    }
    if head.ghosts <= 1_048_576 {
        number(&mut a, "missingItemsLimit", head.ghosts);
    }
    for (name, v) in [
        ("createdVersion", last),
        ("refreshedVersion", last),
        ("minRefreshableVersion", min),
    ] {
        number(&mut a, name, version(v));
    }
    if rows.is_some() {
        number(&mut a, "recordCount", lines.len());
    }
    let link = if rows.is_some() { " r:id=\"rId1\"" } else { "" };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotCacheDefinition xmlns=\"{NS}\" xmlns:r=\"{NS_R}\"{link}{a}><cacheSource type=\"worksheet\"><worksheetSource{source}/></cacheSource><cacheFields count=\"{}\">",
        fields.len()
    );
    // The items that are formulas.
    let calculated = |field: usize, item: usize| {
        let mut all = formulas.iter().filter(|f| f.of_item);
        all.any(|f| {
            f.item.iter().any(|(at, items)| {
                usize::from(*at) == field && items.iter().any(|i| usize::from(*i) == item)
            })
        })
    };
    let mut inline: Vec<Kinds> = (0..own).map(|_| Kinds::default()).collect();
    let loose = |k: usize| fields[k].flags & 1 == 0;
    let loose: Vec<usize> = (0..own).filter(|k| loose(*k)).collect();
    for (_, values) in &lines {
        for (k, v) in loose.iter().zip(values) {
            inline[*k].add(v);
        }
    }
    for (k, f) in fields.iter().enumerate() {
        let mut kinds = Kinds::default();
        f.values.iter().for_each(|v| kinds.add(v));
        let dates = |k: &Kinds| k.date.is_some() && k.number.is_none() && !k.text;
        let loose = inline.get(k).filter(|_| loose.contains(&k));
        let format = if dates(loose.unwrap_or(&kinds)) {
            14
        } else {
            0
        };
        out.push_str("<cacheField");
        text(&mut out, "name", &f.name);
        number(&mut out, "numFmtId", format);
        switch(&mut out, "databaseField", k < own, true);
        let formula = f.formula.and_then(|i| formulas.get(i));
        if let Some(formula) = formula.filter(|_| f.flags & 0x8000 != 0) {
            text(&mut out, "formula", &formula.text(&fields)?);
        }
        out.push('>');
        if let Some(kinds) = loose {
            let _ = write!(out, "<sharedItems{}/>", kinds.attrs());
        } else if k < own {
            let _ = write!(
                out,
                "<sharedItems{} count=\"{}\">",
                kinds.attrs(),
                f.values.len()
            );
            for (i, v) in f.values.iter().enumerate() {
                v.write(&mut out, if calculated(k, i) { " f=\"1\"" } else { "" });
            }
            out.push_str("</sharedItems>");
        }
        f.group(&mut out);
        out.push_str("</cacheField>");
        if out.len() > MAX_TEXT {
            return Err(malformed("a pivot cache too large"));
        }
    }
    out.push_str("</cacheFields>");
    let of_items: Vec<&Formula> = formulas.iter().filter(|f| f.of_item).collect();
    if !of_items.is_empty() {
        // §18.10.1.8 calculatedItems
        let _ = write!(out, "<calculatedItems count=\"{}\">", of_items.len());
        for f in of_items {
            out.push_str("<calculatedItem");
            text(&mut out, "formula", &f.text(&fields)?);
            let _ = write!(out, "><pivotArea cacheIndex=\"1\" outline=\"0\" fieldPosition=\"0\"><references count=\"{}\">", f.item.len());
            for (field, items) in &f.item {
                let _ = write!(
                    out,
                    "<reference field=\"{field}\" count=\"{}\">",
                    items.len()
                );
                for i in items {
                    let _ = write!(out, "<x v=\"{i}\"/>");
                }
                out.push_str("</reference>");
            }
            out.push_str("</references></pivotArea></calculatedItem>");
        }
        out.push_str("</calculatedItems>");
    }
    out.push_str("</pivotCacheDefinition>");
    Ok(Cache {
        definition: out,
        rows,
        fields: fields.into_iter().map(|f| f.name).collect(),
    })
}

/// The rows of a cache (§2.4.276 SXDBB and the values after it) as §18.10.1.67
/// pivotCacheRecords; nothing when the file has none.
fn rows(fields: &[Field], lines: &[(Vec<u8>, Vec<Value>)]) -> Result<Option<String>> {
    if lines.is_empty() {
        return Ok(None);
    }
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotCacheRecords xmlns=\"{NS}\" xmlns:r=\"{NS_R}\" count=\"{}\">",
        lines.len()
    );
    for (blob, values) in lines {
        out.push_str("<r>");
        let (mut at, mut values) = (0, values.iter());
        for f in fields {
            // fAllAtoms: a number of a value in the list, of two bytes with fShortIitms
            if f.flags & 1 == 0 {
                values.next().unwrap_or(&Value::Nil).write(&mut out, "");
                continue;
            }
            let k = if f.flags & 0x200 == 0 {
                usize::from(u8_at(blob, at)?)
            } else {
                usize::from(u16_at(blob, at)?)
            };
            at += if f.flags & 0x200 == 0 { 1 } else { 2 };
            if k >= f.values.len() {
                return Err(malformed("a row of a pivot cache"));
            }
            let _ = write!(out, "<x v=\"{k}\"/>");
        }
        out.push_str("</r>");
        if out.len() > MAX_TEXT {
            return Err(malformed("a pivot cache too large"));
        }
    }
    out.push_str("</pivotCacheRecords>");
    Ok(Some(out))
}

/// A field of a table (§2.4.309 Sxvd to §2.4.310 SXVDEx).
#[derive(Default)]
struct PivotField {
    attrs: String,
    items: Vec<String>,
    /// On the axis of the pages.
    page: bool,
    hidden: bool,
    sort: Option<u16>,
    /// §2.4.273.33: what newer programs say; `None` in files of older ones.
    compact: bool,
    inclusive: Option<bool>,
    no_arrow: bool,
}

/// A filter (§2.4.273.82 and what follows it).
#[derive(Default)]
struct Filter {
    attrs: String,
    strings: [Option<String>; 2],
    /// What the cells are compared with, and its texts.
    data: Vec<u8>,
    texts: [Option<String>; 2],
}

/// The table that begins with the SxView `records[0]`: its part and the place of its cache.
#[allow(clippy::too_many_lines)]
fn table(
    records: &[(u16, Cow<'_, [u8]>)],
    caches: &[Option<Vec<String>>],
    has_format: &dyn Fn(u32) -> bool,
) -> Result<(String, usize, Vec<u32>)> {
    let view = records.first().map_or(&[][..], |r| &r.1[..]);
    let v = |k: usize| u16_at(view, k);
    let cache = usize::from(v(14)?);
    let names = caches.get(cache).and_then(Option::as_ref);
    let names = names.ok_or_else(|| malformed("a pivot table without its cache"))?;
    let (rows, cols) = (usize::from(v(24)?), usize::from(v(26)?));
    let flags = v(36)?;
    let (name, used) = chars(view, 44, v(40)?)?;
    let (caption, _) = chars(view, 44 + used, v(42)?)?;
    let mut fields: Vec<PivotField> = Vec::new();
    let (mut axes, mut lines, mut values) = (Vec::new(), Vec::new(), Vec::new());
    let mut pages = String::new();
    let (mut ex, mut ex9): (&[u8], &[u8]) = (&[], &[]);
    let (mut info10, mut info12): (&[u8], &[u8]) = (&[], &[]);
    let (mut style, mut heads) = (String::new(), [None, None]);
    let mut filters: Vec<Filter> = Vec::new();
    let mut versions = (0, 0);
    // The field the additional records are of.
    let mut current = None;
    let format = |a: &mut String, id: u16| {
        if id != 0 && has_format(id.into()) {
            number(a, "numFmtId", id);
        }
    };
    for (typ, d) in records.iter().skip(1) {
        let d = &d[..];
        match typ {
            0xB1 => {
                if fields.len() >= MAX_FIELDS {
                    return Err(malformed("fields of a pivot table"));
                }
                fields.push(pivot_field(d)?);
            }
            0xB2 => {
                let f = (fields.last_mut()).ok_or_else(|| malformed("an item of no field"))?;
                f.hidden |= u16_at(d, 2)? & 1 != 0;
                f.items.push(pivot_item(d)?);
            }
            0x100 => {
                let f = (fields.last_mut()).ok_or_else(|| malformed("a pivot field"))?;
                more_of_field(f, d)?;
                format(&mut f.attrs, u16_at(d, 8)?);
            }
            0xB4 => axes.push(d),
            0xB5 => lines.push(d),
            0xB6 => {
                let _ = write!(pages, "<pageFields count=\"{}\">", d.len() / 6);
                for p in d.chunks_exact(6) {
                    let _ = write!(pages, "<pageField fld=\"{}\"", u16_at(p, 0)?);
                    let item = u16_at(p, 2)?;
                    if item < 0x7FFD {
                        number(&mut pages, "item", item);
                    }
                    pages.push_str(" hier=\"-1\"/>");
                }
                pages.push_str("</pageFields>");
            }
            0xC5 => {
                let mut a = value_field(d)?;
                format(&mut a, u16_at(d, 10)?);
                values.push(a);
            }
            0xF1 => ex = d,
            0x810 => ex9 = d,
            // §2.4.211 QsiSXTag of a pivot table: the versions
            0x802 if u16_at(d, 4)? == 1 => versions = (u8_at(d, 12)?, u8_at(d, 13)?),
            0x864 => {
                let string = || xl_unicode_string(d, 12).map(|s| s.0);
                match (u8_at(d, 4)?, u8_at(d, 5)?) {
                    (0, 0x02) => info10 = d,
                    (0, 0x19) => info12 = d,
                    (0, 0x1E) => style = table_style(d)?,
                    (0, kind @ 0x21..=0x22) => {
                        heads[usize::from(kind - 0x21)] = Some(string()?);
                    }
                    (0x01 | 0x17, 0) => {
                        let name = string()?;
                        current = (0..fields.len().min(names.len())).find(|k| names[*k] == name);
                    }
                    (0x01, 0x02) => {
                        if let Some(k) = current {
                            fields[k].no_arrow = u8_at(d, 6)? & 1 != 0;
                        }
                    }
                    (0x17, 0x19) => {
                        if let Some(k) = current {
                            let flags = u8_at(d, 6)?;
                            fields[k].compact = flags & 8 != 0;
                            fields[k].inclusive = Some(flags & 0x20 != 0);
                        }
                    }
                    (0x1D, 0) => {
                        let mut f = Filter::default();
                        number(&mut f.attrs, "id", u32_at(d, 6)?);
                        filters.push(f);
                    }
                    (0x1D, kind) => {
                        if let Some(f) = filters.last_mut() {
                            filter_part(f, kind, d)?;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if fields.len() != usize::from(v(22)?) || fields.len() != names.len() {
        return Err(malformed("fields of a pivot table"));
    }

    // §18.10.1.73 pivotTableDefinition
    let mut a = String::new();
    text(&mut a, "name", &name);
    number(&mut a, "cacheId", cache + 1);
    switch(&mut a, "dataOnRows", v(18)? & 1 != 0, false);
    let place = v(20)?;
    if place != u16::MAX {
        number(&mut a, "dataPosition", place);
    }
    let auto_format = u16_at(ex9, 12).ok().filter(|f| *f != 1);
    let auto_format = auto_format.map_or_else(|| v(38), Ok)?;
    if auto_format > 1 {
        number(&mut a, "autoFormatId", auto_format);
    }
    for (k, name) in [
        (4, "applyNumberFormats"),
        (7, "applyBorderFormats"),
        (5, "applyFontFormats"),
        (8, "applyPatternFormats"),
        (6, "applyAlignmentFormats"),
        (9, "applyWidthHeightFormats"),
    ] {
        number(&mut a, name, flags >> k & 1);
    }
    text(&mut a, "dataCaption", &caption);
    if let Ok((s, _)) = xl_unicode_string(ex9, 14) {
        if !s.is_empty() {
            text(&mut a, "grandTotalCaption", &s);
        }
    }
    view_strings(&mut a, ex)?;
    for (name, v) in ["rowHeaderCaption", "colHeaderCaption"].iter().zip(&heads) {
        if let Some(v) = v {
            text(&mut a, name, v);
        }
    }
    number(&mut a, "updatedVersion", versions.0);
    number(&mut a, "minRefreshableVersion", versions.1);
    number(&mut a, "createdVersion", u8_at(info10, 6).unwrap_or(0));
    let (page, on) = (bits(ex, 14), bits(ex, 16));
    let (old, view9) = (bits(info10, 7), bits(ex9, 8));
    let (new, main) = (bits(info12, 6), bits(view, 36));
    for (name, on, default) in [
        ("rowGrandTotals", main(0), true),
        ("colGrandTotals", main(1), true),
        ("useAutoFormatting", main(3), false),
        ("fieldPrintTitles", view9(1), false),
        ("itemPrintTitles", view9(5), false),
        ("compact", new(0), true),
        ("outline", new(1), false),
        ("outlineData", new(2), false),
        ("compactData", new(3), true),
        ("gridDropZones", !new(4), false),
        ("published", new(5), false),
        ("immersive", !new(6), true),
        ("multipleFieldFilters", !new(7), true),
        ("fieldListSortAscending", new(8), false),
        ("customListSort", !new(10), true),
        ("showDrill", !new(20), true),
        ("printDrill", new(21), false),
        ("showMemberPropertyTips", new(22), true),
        ("showDataTips", !new(23), true),
        ("showHeaders", !new(31), true),
    ] {
        switch(&mut a, name, on, default);
    }
    if !info10.is_empty() {
        for (name, on, default) in [
            ("showItems", old(0), true),
            ("editData", old(1), false),
            ("disableFieldList", old(2), false),
            ("showCalcMbrs", !old(4), true),
            ("visualTotals", !old(5), true),
            ("showMultipleLabel", old(6), true),
            ("showDataDropDown", !old(8), true),
        ] {
            switch(&mut a, name, on, default);
        }
    }
    if !ex.is_empty() {
        for (name, on, default) in [
            ("pageOverThenDown", page(0), false),
            ("enableWizard", on(0), true),
            ("enableDrill", on(1), true),
            ("enableFieldProperties", on(2), true),
            ("preserveFormatting", on(3), true),
            ("mergeItem", on(4), false),
            ("showError", on(5), false),
            ("showMissing", on(6), true),
            ("subtotalHiddenItems", on(7), false),
        ] {
            switch(&mut a, name, on, default);
        }
        let wrap = u16_at(ex, 14)? >> 1 & 0xFF;
        if wrap != 0 {
            number(&mut a, "pageWrap", wrap);
        }
    }
    let indent = u8_at(info12, 9).unwrap_or(0) & 0x7F;
    if indent != 1 {
        number(&mut a, "indent", indent);
    }

    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<pivotTableDefinition xmlns=\"{NS}\"{a}>"
    );
    location(&mut out, view, ex)?;
    let _ = write!(out, "<pivotFields count=\"{}\">", fields.len());
    for f in &fields {
        write_field(&mut out, f);
    }
    out.push_str("</pivotFields>");
    let (mut axes, mut lines) = (axes.into_iter(), lines.into_iter());
    let counts = [(rows, v(32)?), (cols, v(34)?)];
    for ((fields, count), tag) in counts.into_iter().zip(["row", "col"]) {
        if fields > 0 {
            let _ = write!(out, "<{tag}Fields count=\"{fields}\">");
            let axis = axes.next().unwrap_or_default();
            for k in 0..fields {
                // -2: the values
                let field = i16::from_le_bytes(u16_at(axis, 2 * k)?.to_le_bytes());
                let _ = write!(out, "<field x=\"{field}\"/>");
            }
            let _ = write!(out, "</{tag}Fields>");
        }
        let items = lines.next().unwrap_or_default();
        if count > 0 {
            let _ = write!(out, "<{tag}Items count=\"{count}\">");
            let size = 8 + 2 * fields;
            let mut before: &[u8] = &[];
            for k in 0..usize::from(count) {
                let d = slice(items, k * size, size)?;
                line(&mut out, d, before)?;
                before = d;
            }
            let _ = write!(out, "</{tag}Items>");
        }
    }
    out.push_str(&pages);
    if !values.is_empty() {
        let _ = write!(out, "<dataFields count=\"{}\">", values.len());
        for v in &values {
            let _ = write!(out, "<dataField{v}/>");
        }
        out.push_str("</dataFields>");
    }
    let (formats, priorities) = crate::xls_pivot_cf::read(records)?;
    out.push_str(&formats);
    out.push_str(&style);
    let filters = filters.iter().filter(|f| !f.data.is_empty());
    let filters: Vec<&Filter> = filters.collect();
    if !filters.is_empty() {
        let _ = write!(out, "<filters count=\"{}\">", filters.len());
        for f in filters {
            let af = pivot_filter(&f.data, &f.texts)?;
            let mut a = f.attrs.clone();
            for (name, s) in ["stringValue1", "stringValue2"].iter().zip(&f.strings) {
                if let Some(s) = s {
                    text(&mut a, name, s);
                }
            }
            let _ = write!(
                out,
                "<filter{a} evalOrder=\"-1\">{}</filter>",
                bo_xlsx::auto_filter_xml(&af)
            );
        }
        out.push_str("</filters>");
    }
    out.push_str("</pivotTableDefinition>");
    Ok((out, cache, priorities))
}

/// §2.4.313 SxView as §18.10.1.49 location.
fn location(out: &mut String, view: &[u8], ex: &[u8]) -> Result<()> {
    let v = |k: usize| u16_at(view, k).map(u32::from);
    let range = CellRange {
        first: CellRef {
            row: v(0)?,
            col: v(4)?,
        },
        last: CellRef {
            row: v(2)?,
            col: v(6)?,
        },
    };
    if range.last.row < range.first.row || range.last.col < range.first.col {
        return Err(malformed("place of a pivot table"));
    }
    out.push_str("<location");
    text(out, "ref", &range.to_string());
    for (name, off, from) in [
        ("firstHeaderRow", 8, range.first.row),
        ("firstDataRow", 10, range.first.row),
        ("firstDataCol", 12, range.first.col),
    ] {
        number(out, name, v(off)?.saturating_sub(from));
    }
    for (name, off) in [("rowPageCount", 10), ("colPageCount", 12)] {
        let count = u16_at(ex, off).unwrap_or(0);
        if count != 0 {
            number(out, name, count);
        }
    }
    out.push_str("/>");
    Ok(())
}

/// The texts of §2.4.282 SXEx.
fn view_strings(a: &mut String, d: &[u8]) -> Result<()> {
    if d.is_empty() {
        return Ok(());
    }
    let mut at = 24;
    for (name, count) in [
        ("errorCaption", 2),
        ("missingCaption", 4),
        ("tag", 6),
        ("pageStyle", 18),
        ("pivotTableStyle", 20),
        ("vacatedStyle", 22),
    ] {
        let (s, used) = chars_if(d, at, u16_at(d, count)?)?;
        at += used;
        if let Some(s) = s {
            text(a, name, &s);
        }
    }
    Ok(())
}

/// §2.4.273.107: the style, as §18.10.1.74 pivotTableStyleInfo.
fn table_style(d: &[u8]) -> Result<String> {
    let flags = u16_at(d, 12)?;
    // LPWideString: the number of characters and UTF-16
    let name = utf16(slice(d, 16, usize::from(u16_at(d, 14)?) * 2)?);
    let mut out = String::from("<pivotTableStyleInfo");
    if !name.is_empty() {
        text(&mut out, "name", &name);
    }
    for (k, name) in [
        (4, "showRowHeaders"),
        (5, "showColHeaders"),
        (2, "showRowStripes"),
        (3, "showColStripes"),
        (1, "showLastColumn"),
    ] {
        number(&mut out, name, flags >> k & 1);
    }
    out.push_str("/>");
    Ok(out)
}

/// §2.4.309 Sxvd.
fn pivot_field(d: &[u8]) -> Result<PivotField> {
    let axis = u16_at(d, 0)?;
    let (name, _) = chars_if(d, 10, u16_at(d, 8)?)?;
    let mut a = String::new();
    if let Some(name) = &name {
        text(&mut a, "name", name);
    }
    let place = [(1, "axisRow"), (2, "axisCol"), (4, "axisPage")];
    if let Some((_, axis)) = place.iter().find(|(bit, _)| axis & bit != 0) {
        text(&mut a, "axis", axis);
    }
    switch(&mut a, "dataField", axis & 8 != 0, false);
    let sub = bits(d, 4);
    // With subtotals of its own a field has no other.
    if !(1..12).any(&sub) {
        switch(&mut a, "defaultSubtotal", sub(0), true);
    }
    for (k, name) in SUBTOTALS.iter().enumerate() {
        switch(&mut a, name, sub(k + 1), false);
    }
    Ok(PivotField {
        attrs: a,
        page: axis & 4 != 0,
        ..PivotField::default()
    })
}

/// §2.4.310 SXVDEx.
fn more_of_field(f: &mut PivotField, d: &[u8]) -> Result<()> {
    let bit = bits(d, 0);
    let a = &mut f.attrs;
    for (name, on, default) in [
        ("showAll", bit(0), true),
        ("dragToRow", bit(1), true),
        ("dragToCol", bit(2), true),
        ("dragToPage", bit(3), true),
        ("dragOff", bit(4), true),
        ("dragToData", !bit(5), true),
        ("serverField", bit(7), false),
        ("autoShow", bit(11), false),
        ("topAutoShow", bit(12) || !bit(11), true),
        ("insertPageBreak", bit(14), false),
        ("outline", bit(21), true),
        ("insertBlankRow", bit(22), false),
        ("subtotalTop", bit(23), true),
    ] {
        switch(a, name, on, default);
    }
    let shown = u8_at(d, 3)?;
    if shown != 10 {
        number(a, "itemPageCount", shown);
    }
    let place = |off: usize| u16_at(d, off).map(|v| Some(v).filter(|v| *v < 0x7FFF));
    if bit(9) {
        let way = if bit(10) { "ascending" } else { "descending" };
        text(a, "sortType", way);
        f.sort = place(4)?;
    }
    if let Some(rank) = place(6)?.filter(|_| bit(11)) {
        number(a, "rankBy", rank);
    }
    // §2.5.261 SXVDEx_Opt
    if let Ok((Some(name), _)) = u16_at(d, 10).and_then(|n| chars_if(d, 20, n)) {
        text(a, "subtotalCaption", &name);
    }
    Ok(())
}

fn write_field(out: &mut String, f: &PivotField) {
    out.push_str("<pivotField");
    out.push_str(&f.attrs);
    switch(out, "compact", f.compact, true);
    switch(out, "showDropDowns", !f.no_arrow, true);
    switch(
        out,
        "multipleItemSelectionAllowed",
        f.page && f.hidden,
        false,
    );
    switch(
        out,
        "includeNewItemsInFilter",
        f.inclusive == Some(false),
        false,
    );
    if f.items.is_empty() && f.sort.is_none() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    if !f.items.is_empty() {
        let _ = write!(out, "<items count=\"{}\">", f.items.len());
        for i in &f.items {
            let _ = write!(out, "<item{i}/>");
        }
        out.push_str("</items>");
    }
    if let Some(value) = f.sort {
        out.push_str(&sorted_by(value.into()));
    }
    out.push_str("</pivotField>");
}

/// §2.4.312 SXVI.
fn pivot_item(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    if let (Some(name), _) = chars_if(d, 8, u16_at(d, 6)?)? {
        text(&mut a, "n", &name);
    }
    let typ = usize::from(u16_at(d, 0)?);
    let bit = bits(d, 2);
    if let Some(k) = typ.checked_sub(1) {
        let name = ITEMS.get(k);
        let name = name.ok_or_else(|| malformed("an item of a pivot table"))?;
        text(&mut a, "t", name);
    }
    switch(&mut a, "h", bit(0), false);
    switch(&mut a, "sd", !bit(1), true);
    switch(&mut a, "f", bit(3), false);
    switch(&mut a, "m", bit(4), false);
    if typ == 0 {
        number(&mut a, "x", u16_at(d, 4)?);
    }
    Ok(a)
}

/// The items of a line, unless it is one that does not say them: fGrand, a blank line.
fn line_items(d: &[u8]) -> Option<&[u8]> {
    let (typ, count) = (u16_at(d, 2).ok()? & 0x7FFF, usize::from(u16_at(d, 4).ok()?));
    let bare = u16_at(d, 6).ok()? & 0x800 != 0 || typ == 14;
    let items = d.get(8..)?;
    (!bare).then(|| &items[..items.len().min(2 * count)])
}

/// §2.5.259 SXLIItem as §18.10.1.44 i, after the line `before`.
fn line(out: &mut String, d: &[u8], before: &[u8]) -> Result<()> {
    let (mut reuse, typ) = (u16_at(d, 0)?, u16_at(d, 2)? & 0x7FFF);
    let (count, flags) = (usize::from(u16_at(d, 4)?), u16_at(d, 6)?);
    // The items it has in common with that line are often repeated here: `r` counts them.
    if let (0, Some(a), Some(b)) = (reuse, line_items(d), line_items(before)) {
        let same = (a.chunks_exact(2).zip(b.chunks_exact(2)))
            .take_while(|(a, b)| a == b)
            .count();
        reuse = u16::try_from(same.min(count.saturating_sub(1))).unwrap_or(0);
    }
    out.push_str("<i");
    if let Some(k) = usize::from(typ).checked_sub(1) {
        let name = LINES.get(k);
        text(
            out,
            "t",
            name.ok_or_else(|| malformed("a line of a pivot table"))?,
        );
    }
    if reuse != 0 {
        number(out, "r", reuse);
    }
    let data = flags >> 1 & 0xFF;
    if data != 0 {
        number(out, "i", data);
    }
    // fGrand, a blank line: what the numbers are is not said.
    let bare = flags & 0x800 != 0 || typ == 14;
    let from = usize::from(reuse);
    let to = count.min((d.len() - 8) / 2);
    if from >= to {
        out.push_str("/>");
        return Ok(());
    }
    out.push('>');
    for k in from..to {
        let v = if bare { 0 } else { u16_at(d, 8 + 2 * k)? };
        match v {
            0 => out.push_str("<x/>"),
            // no item
            0x7FFF => out.push_str("<x v=\"1048832\"/>"),
            v => {
                let _ = write!(out, "<x v=\"{v}\"/>");
            }
        }
    }
    out.push_str("</i>");
    Ok(())
}

/// §2.4.278 SXDI as §18.10.1.22 dataField.
fn value_field(d: &[u8]) -> Result<String> {
    let mut a = String::new();
    if let (Some(name), _) = chars_if(d, 14, u16_at(d, 12)?)? {
        text(&mut a, "name", &name);
    }
    number(&mut a, "fld", u16_at(d, 0)?);
    let pick = |list: &[&'static str], off: usize| -> Result<&'static str> {
        let name = list.get(usize::from(u16_at(d, off)?)).copied();
        name.ok_or_else(|| malformed("a value of a pivot table"))
    };
    let function = pick(&FUNCTIONS, 2)?;
    if function != "sum" {
        text(&mut a, "subtotal", function);
    }
    let shown = pick(&SHOWN, 4)?;
    if shown != "normal" {
        text(&mut a, "showDataAs", shown);
    }
    let based = matches!(u16_at(d, 4)?, 1..=4);
    let (field, item) = if based {
        (u16_at(d, 6)?, u16_at(d, 8)?)
    } else {
        (0, 0)
    };
    number(&mut a, "baseField", field);
    let item = match item {
        // the item before, the item after
        0x7FFB => 1_048_828,
        0x7FFC => 1_048_829,
        v => u32::from(v),
    };
    number(&mut a, "baseItem", item);
    Ok(a)
}

/// The records of §2.2.5.1.1.1.21 SxcSXFilter12.
fn filter_part(f: &mut Filter, kind: u8, d: &[u8]) -> Result<()> {
    let string = || xl_unicode_string(d, 12).map(|s| Some(s.0));
    match kind {
        0x38 => {
            let typ = u32_at(d, 20)?;
            number(&mut f.attrs, "fld", u32_at(d, 12)?);
            text(&mut f.attrs, "type", filter_type(typ)?);
            // Those by a value name it.
            if matches!(typ, 1..=3 | 18..=25) {
                number(&mut f.attrs, "iMeasureFld", u32_at(d, 28)?);
            }
        }
        0x2F => text(&mut f.attrs, "name", &xl_unicode_string(d, 12)?.0),
        0x39 => text(&mut f.attrs, "description", &xl_unicode_string(d, 12)?.0),
        0x3A => f.strings[0] = string()?,
        0x3B => f.strings[1] = string()?,
        0x3C => f.data = d.get(12..).unwrap_or_default().to_vec(),
        0x3D => f.texts[0] = string()?,
        0x3E => f.texts[1] = string()?,
        _ => {}
    }
    Ok(())
}

/// Reads the caches and the tables of a workbook.
pub(crate) struct Reader {
    heads: Vec<CacheHead>,
    /// The names of the fields of each cache that was read.
    fields: Vec<Option<Vec<String>>>,
    pub pivots: Pivots,
    /// The priorities of the conditional formats that belong to the tables of the last sheet.
    pub formats: Vec<u32>,
}

impl Reader {
    /// The caches of `stream`, each from the stream `open` gives for its number.
    pub fn new(stream: &[u8], open: &mut dyn FnMut(u16) -> Option<Vec<u8>>) -> Reader {
        let mut out = Reader {
            heads: heads(stream),
            fields: Vec::new(),
            pivots: Pivots::default(),
            formats: Vec::new(),
        };
        for k in 0..out.heads.len() {
            let head = &out.heads[k];
            let read = open(head.stream).and_then(|b| cache(&b, head).ok());
            let fields = read.and_then(|c| {
                let id = u32::try_from(k + 1).ok()?;
                let rows = c.rows.map(whole).transpose().ok()?;
                (out.pivots).add_cache(id, whole(c.definition).ok()?, rows);
                Some(c.fields)
            });
            out.fields.push(fields);
        }
        out
    }

    /// The tables of the sheet at `pos`, number `sheet` of the workbook; false when one of them
    /// was not read.
    pub fn sheet(
        &mut self,
        stream: &[u8],
        pos: usize,
        sheet: usize,
        has_format: &dyn Fn(u32) -> bool,
    ) -> bool {
        self.formats.clear();
        let all = whole_records(stream, pos);
        let starts: Vec<usize> = (0..all.len()).filter(|k| all[*k].0 == 0xB0).collect();
        let mut good = true;
        for (n, from) in starts.iter().enumerate() {
            let to = starts.get(n + 1).copied().unwrap_or(all.len());
            let read = table(&all[*from..to], &self.fields, has_format)
                .and_then(|(xml, cache, formats)| Ok((whole(xml)?, cache, formats)));
            match read {
                Ok((xml, cache, formats)) => {
                    let id = u32::try_from(cache + 1).unwrap_or(0);
                    good &= self.pivots.add_table(sheet, id, xml);
                    self.formats.extend(formats);
                }
                Err(_) => good = false,
            }
        }
        good
    }
}
