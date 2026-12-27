//! Filter arrows and what they filter by.
//!
//! `.xls`: [MS-XLS] §2.4.31 AutoFilter, §2.4.29 AutoFilter12 and its ContinueFrt12 records, §2.4.32
//! AutoFilterInfo. `.xlsb`: [MS-XLSB] §2.1.7.x: BrtBeginAFilter to BrtEndAFilter. The model is that of
//! ECMA-376 Part 1, §18.3.1.2 autoFilter.

use crate::bytes::{f64_at, slice, u16_at, u32_at, u8_at};
use crate::look::{intern, palette_in_dxf};
use crate::rules::{dxfn, ICONS, MAX_DXFS};
use crate::sheet::{Cell, CellValue};
use crate::xls::{records, BOF, EOF, OBJ};
use crate::{malformed, Result};
use bo_model::sheet::{
    AutoFilter, CellError, CellRange, CellRef, ColumnFilter, CustomFilter, DateGroup, Dxf,
    FilterColumn, SheetColor,
};
use std::collections::{BTreeSet, HashSet};

const AUTO_FILTER: u16 = 0x009E;
const AUTO_FILTER12: u16 = 0x087E;
const CONTINUE_FRT12: u16 = 0x087F;

/// More columns than a sheet of either format has cannot filter.
const MAX_COLUMNS: usize = 16_384;
/// Values of one list; the program itself shows 10,000.
const MAX_VALUES: usize = 65_536;

/// The dynamic filters by number, from 8 on (1 and 2: above and below the average).
const DYNAMIC: [&str; 32] = [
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
];

const GROUPINGS: [&str; 6] = ["year", "month", "day", "hour", "minute", "second"];

fn dynamic(n: u32) -> Option<String> {
    let name = match n {
        1 => "aboveAverage",
        2 => "belowAverage",
        n => DYNAMIC.get(n.checked_sub(8)? as usize)?,
    };
    Some(name.to_owned())
}

/// §18.18.31 `ST_FilterOperator` by the sign of a condition; equal is not written.
fn operator(sign: u8) -> Option<String> {
    let name = match sign {
        1 => "lessThan",
        3 => "lessThanOrEqual",
        4 => "greaterThan",
        5 => "notEqual",
        6 => "greaterThanOrEqual",
        _ => return None,
    };
    Some(name.to_owned())
}

/// One condition as both formats have it: what kind of value, the sign, the value.
struct Condition {
    kind: u8,
    sign: u8,
    number: Option<f64>,
    text: String,
}

impl Condition {
    /// The ten bytes at `off`; a text follows elsewhere.
    fn read(d: &[u8], off: usize) -> Result<Self> {
        let kind = u8_at(d, off)?;
        let mut out = Condition {
            kind,
            sign: u8_at(d, off + 1)?,
            number: None,
            text: String::new(),
        };
        match kind {
            2 => out.number = Some(crate::sheet::rk_to_f64(u32_at(d, off + 2)?)),
            4 => out.number = Some(f64_at(d, off + 2)?),
            8 => {
                let v = u8_at(d, off + 2)?;
                out.text = match u8_at(d, off + 3)? {
                    0 if v == 0 => "FALSE".into(),
                    0 => "TRUE".into(),
                    _ => CellError::parse(&crate::sheet::error_text(v))
                        .as_str()
                        .into(),
                };
            }
            _ => {}
        }
        if let Some(n) = out.number {
            out.text = n.to_string();
        }
        Ok(out)
    }

    fn blank(&self) -> bool {
        self.kind == 0x0C
    }

    fn equal(&self) -> bool {
        self.sign == 2 && self.kind != 0x0E
    }

    fn custom(self) -> CustomFilter {
        match self.kind {
            // Empty cells, and all but them.
            0x0C => CustomFilter {
                operator: None,
                val: " ".into(),
            },
            0x0E => CustomFilter {
                operator: Some("notEqual".into()),
                val: " ".into(),
            },
            _ => CustomFilter {
                operator: operator(self.sign),
                val: self.text,
            },
        }
    }
}

/// A date of a list and how much of it counts: the same bytes in both formats.
fn date_group(d: &[u8], off: usize) -> Result<DateGroup> {
    let level = u32_at(d, off + 20)? as usize;
    let grouping = GROUPINGS
        .get(level)
        .ok_or_else(|| malformed("grouping of a date"))?;
    let part = |n: usize, at: usize| -> Result<Option<u32>> {
        let v = u32::from(u16_at(d, off + at)?);
        Ok((level >= n).then_some(v))
    };
    Ok(DateGroup {
        year: u16_at(d, off)?.into(),
        month: part(1, 2)?,
        day: part(2, 4)?,
        hour: part(3, 8)?,
        minute: part(4, 10)?,
        second: part(5, 12)?,
        grouping: (*grouping).to_owned(),
    })
}

/// A list of values, with dates or without.
fn list(values: Vec<String>, blank: bool, groups: Vec<DateGroup>) -> ColumnFilter {
    if groups.is_empty() {
        ColumnFilter::Values { values, blank }
    } else {
        ColumnFilter::DateGroups {
            values,
            blank,
            groups,
        }
    }
}

/// The newer record of a column of a `.xls` and what follows it.
#[derive(Debug, Default)]
struct Newer {
    dynamic: Option<String>,
    conditions: u32,
    dates: u32,
    values: Vec<String>,
    blank: bool,
    numbers: Vec<f64>,
    groups: Vec<DateGroup>,
}

impl Newer {
    fn filter(self) -> ColumnFilter {
        match self.dynamic {
            Some(kind) => ColumnFilter::Dynamic {
                kind,
                val: self.numbers.first().copied(),
                max_val: self.numbers.get(1).copied(),
            },
            None => list(self.values, self.blank, self.groups),
        }
    }
}

/// The filter of a sheet of a `.xls`.
#[derive(Debug, Default)]
pub(crate) struct XlsFilter {
    columns: Vec<FilterColumn>,
    newer: Option<Newer>,
    /// Something of it could not be read.
    pub incomplete: bool,
}

impl XlsFilter {
    pub fn record(&mut self, typ: u16, d: &[u8], dxfs: &mut Vec<Dxf>, palette: &[SheetColor]) {
        let read = match typ {
            AUTO_FILTER => self.older(d),
            AUTO_FILTER12 => self.newer(d, dxfs, palette),
            CONTINUE_FRT12 => self.value(d),
            _ => return,
        };
        if read.is_err() {
            self.incomplete = true;
        }
    }

    /// Column `col_id` has no arrow.
    pub fn hide(&mut self, col_id: u32) {
        let column = FilterColumn {
            col_id,
            hidden_button: true,
            ..FilterColumn::default()
        };
        self.incomplete |= self.push(column).is_err();
    }

    /// Puts the values read so far in their column.
    fn settle(&mut self) {
        if let (Some(newer), Some(column)) = (self.newer.take(), self.columns.last_mut()) {
            self.incomplete |= newer.conditions + newer.dates > 0;
            column.filter = newer.filter();
        }
    }

    fn push(&mut self, column: FilterColumn) -> Result<()> {
        self.settle();
        // The older record of a column comes first; the newer one says it all again.
        self.columns.retain(|c| c.col_id != column.col_id);
        if self.columns.len() >= 256 {
            return Err(malformed("columns of a filter"));
        }
        self.columns.push(column);
        Ok(())
    }

    fn older(&mut self, d: &[u8]) -> Result<()> {
        let flags = u16_at(d, 2)?;
        let (one, two) = (Condition::read(d, 4)?, Condition::read(d, 14)?);
        let mut at = 24;
        let mut conditions = Vec::new();
        for (k, mut c) in [(8, one), (18, two)] {
            if c.kind == 6 {
                let chars = u8_at(d, k + 2)?;
                let wide = u8_at(d, at)? & 1 != 0;
                let len = usize::from(chars) * if wide { 2 } else { 1 };
                let b = slice(d, at + 1, len)?;
                c.text = if wide {
                    crate::bytes::utf16(b)
                } else {
                    crate::bytes::latin1(b)
                };
                at += 1 + len;
            }
            if c.kind != 0 {
                conditions.push(c);
            }
        }
        let filter = if flags & 0x10 != 0 {
            ColumnFilter::Top10 {
                top: flags & 0x20 != 0,
                percent: flags & 0x40 != 0,
                val: f64::from(flags >> 7),
                filter_val: conditions.first().and_then(|c| c.number),
            }
        } else if conditions.is_empty() {
            ColumnFilter::None
        } else if flags & 0x0C != 0 && conditions.iter().all(Condition::equal) {
            // Values taken from the list as they are, not patterns.
            let blank = conditions.iter().any(Condition::blank);
            let values = conditions.into_iter().filter(|c| !c.blank());
            list(values.map(|c| c.text).collect(), blank, Vec::new())
        } else {
            ColumnFilter::Custom {
                and: flags.trailing_zeros() >= 2 && conditions.len() > 1,
                conditions: conditions.into_iter().map(Condition::custom).collect(),
            }
        };
        self.push(FilterColumn {
            col_id: u16_at(d, 0)?.into(),
            filter,
            ..FilterColumn::default()
        })
    }

    fn newer(&mut self, d: &[u8], dxfs: &mut Vec<Dxf>, palette: &[SheetColor]) -> Result<()> {
        let mut column = FilterColumn {
            col_id: u16_at(d, 12)?.into(),
            hidden_button: u32_at(d, 14)? != 0,
            ..FilterColumn::default()
        };
        let kind = u32_at(d, 18)?;
        let mut newer = None;
        match kind {
            0 => {
                let which = u32_at(d, 22)?;
                let name = dynamic(which);
                if which != 0 && name.is_none() {
                    return Err(malformed("kind of a filter"));
                }
                newer = Some(Newer {
                    dynamic: name,
                    conditions: u32_at(d, 26)?.min(MAX_VALUES as u32),
                    dates: u32_at(d, 30)?.min(MAX_VALUES as u32),
                    ..Newer::default()
                });
            }
            1 | 2 => {
                let (_, mut dxf) = dxfn(d, 60, d.len().checked_sub(60))?;
                palette_in_dxf(&mut dxf, palette);
                if dxfs.len() >= MAX_DXFS && !dxfs.contains(&dxf) {
                    return Err(malformed("formats"));
                }
                column.filter = ColumnFilter::Color {
                    dxf_id: Some(intern(dxfs, dxf)),
                    cell_color: kind == 1,
                };
            }
            3 => column.filter = icon(u32_at(d, 60)?, u32_at(d, 64)?)?,
            _ => return Err(malformed("kind of a filter")),
        }
        self.push(column)?;
        self.newer = newer;
        Ok(())
    }

    /// A value or a date of the list of the column before.
    fn value(&mut self, d: &[u8]) -> Result<()> {
        let Some(newer) = &mut self.newer else {
            return Ok(());
        };
        if newer.conditions > 0 {
            newer.conditions -= 1;
            let c = Condition::read(d, 12)?;
            if c.blank() {
                newer.blank = true;
            } else if newer.dynamic.is_some() {
                newer.numbers.extend(c.number);
            } else if c.kind == 6 {
                let wide = u8_at(d, 22)? & 1 != 0;
                let chars = usize::from(u8_at(d, 14)?);
                let b = slice(d, 23, chars * if wide { 2 } else { 1 })?;
                newer.values.push(if wide {
                    crate::bytes::utf16(b)
                } else {
                    crate::bytes::latin1(b)
                });
            } else {
                newer.values.push(c.text);
            }
        } else if newer.dates > 0 {
            newer.dates -= 1;
            newer.groups.push(date_group(d, 12)?);
        }
        Ok(())
    }

    /// The filter over `range`, the one the hidden name of the sheet gives.
    pub fn finish(mut self, range: CellRange) -> (AutoFilter, bool) {
        self.settle();
        let out = AutoFilter {
            range,
            columns: self.columns,
            ..AutoFilter::default()
        };
        (out, self.incomplete)
    }
}

/// The header of the filter of the sheet at `pos`: the cells its arrows stand on (§2.4.181 Obj
/// with `fUIObj`), as many side by side as §2.4.32 AutoFilterInfo says.
pub(crate) fn header(stream: &[u8], pos: usize) -> Option<CellRange> {
    const INFO: u16 = 0x009D;
    const MSO_DRAWING: u16 = 0x00EC;
    // The record header of [MS-XLS] §2.5.193 OfficeArtClientAnchorSheet: 18 bytes.
    const ANCHOR: [u8; 8] = [0, 0, 0x10, 0xF0, 18, 0, 0, 0];
    let (mut count, mut at, mut depth) = (0u16, None, 0usize);
    let mut arrows: BTreeSet<(u16, u16)> = BTreeSet::new();
    for rec in records(stream, pos) {
        match rec.typ {
            BOF => depth += 1,
            EOF if depth <= 1 => break,
            EOF => depth -= 1,
            _ if depth != 1 => {}
            INFO => count = u16_at(rec.data, 0).ok()?,
            MSO_DRAWING => {
                let anchor = rec.data.windows(8).rposition(|w| w == ANCHOR);
                at = anchor.and_then(|i| {
                    let (col, row) = (u16_at(rec.data, i + 10), u16_at(rec.data, i + 14));
                    Some((row.ok()?, col.ok()?))
                });
            }
            OBJ => {
                let part = |off| u16_at(rec.data, off).unwrap_or(0);
                // A drop-down list of the program itself: a filter or a validation list.
                if part(4) == 0x14 && part(8) & 0x0100 != 0 {
                    arrows.extend(at.take());
                }
            }
            _ => {}
        }
    }
    if count == 0 {
        return None;
    }
    let whole = |&&(row, col): &&(u16, u16)| {
        (0..count).all(|i| {
            col.checked_add(i)
                .is_some_and(|c| arrows.contains(&(row, c)))
        })
    };
    let &(row, col) = arrows.iter().find(whole)?;
    let cell = |col: u16| CellRef {
        row: row.into(),
        col: col.into(),
    };
    Some(CellRange {
        first: cell(col),
        last: cell(col + (count - 1)),
    })
}

/// The range of a filter with this header: the rows below it up to the first empty one.
pub(crate) fn below(mut header: CellRange, cells: &[Cell]) -> CellRange {
    let columns = header.first.col..=header.last.col;
    let filled = |c: &&Cell| columns.contains(&c.col) && c.value != CellValue::Empty;
    let rows: HashSet<u32> = cells.iter().filter(filled).map(|c| c.row).collect();
    while rows.contains(&(header.last.row + 1)) {
        header.last.row += 1;
    }
    header
}

/// The condition of a filter of a pivot table ([MS-XLS] §2.4.273.86, from `cft` on) as the
/// filter of one column; `texts`: what the first and the second condition compare with.
pub(crate) fn pivot_filter(d: &[u8], texts: &[Option<String>; 2]) -> Result<AutoFilter> {
    let (kind, count) = (u32_at(d, 0)?, u32_at(d, 4)?.min(2));
    let mut conditions = Vec::new();
    if kind != 3 {
        for (k, text) in texts.iter().enumerate().take(count as usize) {
            let mut c = Condition::read(d, 8 + 10 * k)?;
            if c.kind == 6 {
                c.text = text.clone().unwrap_or_default();
            }
            conditions.push(c);
        }
    }
    let filter = match kind {
        // §2.5.292 XlsFilter_Top10
        3 => ColumnFilter::Top10 {
            top: u16_at(d, 12)? & 1 != 0,
            percent: u32_at(d, 8)? == 2,
            val: f64_at(d, 14)?,
            filter_val: None,
        },
        8..=39 => ColumnFilter::Dynamic {
            kind: dynamic(kind).unwrap_or_default(),
            val: conditions.first().and_then(|c| c.number),
            max_val: conditions.get(1).and_then(|c| c.number),
        },
        _ => ColumnFilter::Custom {
            and: u32_at(d, 28)? == 1,
            conditions: conditions.into_iter().map(Condition::custom).collect(),
        },
    };
    let place = CellRange {
        first: CellRef { row: 0, col: 0 },
        last: CellRef { row: 0, col: 0 },
    };
    Ok(AutoFilter {
        range: place,
        columns: vec![FilterColumn {
            filter,
            ..FilterColumn::default()
        }],
        ..AutoFilter::default()
    })
}

fn icon(set: u32, icon: u32) -> Result<ColumnFilter> {
    Ok(ColumnFilter::Icon {
        icon_set: (*ICONS
            .get(set as usize)
            .ok_or_else(|| malformed("icons of a filter"))?)
        .into(),
        icon_id: (icon < 5).then_some(icon),
    })
}

/// The filter of a sheet of a `.xlsb`.
#[derive(Debug, Default)]
pub(crate) struct XlsbFilter {
    filter: Option<AutoFilter>,
    /// The filter has ended; another one belongs to a table or to a saved view.
    done: bool,
    dates: Vec<DateGroup>,
    values: usize,
}

const BRT_BEGIN_A_FILTER: u32 = 161;
const BRT_END_A_FILTER: u32 = 162;

impl XlsbFilter {
    pub fn record(&mut self, typ: u32, d: &[u8]) -> Result<()> {
        if self.done || !(BRT_BEGIN_A_FILTER..=175).contains(&typ) {
            return Ok(());
        }
        if typ == BRT_BEGIN_A_FILTER {
            let range =
                crate::xlsb_look::rfx(d, 0).ok_or_else(|| malformed("range of a filter"))?;
            self.filter = Some(AutoFilter {
                range,
                ..AutoFilter::default()
            });
            return Ok(());
        }
        let Some(filter) = &mut self.filter else {
            return Ok(());
        };
        if typ == BRT_END_A_FILTER {
            self.done = true;
            return Ok(());
        }
        // BrtBeginFilterColumn
        if typ == 163 {
            if filter.columns.len() >= MAX_COLUMNS {
                return Err(malformed("columns of a filter"));
            }
            let flags = u16_at(d, 4)?;
            filter.columns.push(FilterColumn {
                col_id: u32_at(d, 0)?,
                hidden_button: flags & 1 != 0,
                show_button: (flags & 2 != 0).then_some(false),
                filter: ColumnFilter::None,
            });
            return Ok(());
        }
        let Some(column) = filter.columns.last_mut() else {
            return Ok(());
        };
        let to = &mut column.filter;
        match typ {
            // BrtBeginFilters
            165 => *to = list(Vec::new(), u32_at(d, 0)? != 0, Vec::new()),
            // BrtFilter
            167 => {
                let (text, _) = crate::xlsb::wide_string(d, 0)?;
                self.values += 1;
                if self.values > MAX_VALUES * 16 {
                    return Err(malformed("values of a filter"));
                }
                if let ColumnFilter::Values { values, .. }
                | ColumnFilter::DateGroups { values, .. } = to
                {
                    values.push(text);
                }
            }
            // BrtAFilterDateGroupItem
            175 => {
                self.values += 1;
                if self.values > MAX_VALUES * 16 {
                    return Err(malformed("values of a filter"));
                }
                self.dates.push(date_group(d, 0)?);
            }
            // BrtEndFilters
            166 => {
                let dates = std::mem::take(&mut self.dates);
                if let ColumnFilter::Values { values, blank } = to {
                    *to = list(std::mem::take(values), *blank, dates);
                }
            }
            // BrtColorFilter
            168 => {
                *to = ColumnFilter::Color {
                    dxf_id: Some(u32_at(d, 0)?).filter(|v| *v != u32::MAX),
                    cell_color: u32_at(d, 4)? != 0,
                };
            }
            // BrtIconFilter
            169 => *to = icon(u32_at(d, 0)?, u32_at(d, 4)?)?,
            // BrtTop10Filter
            170 => {
                let flags = u8_at(d, 0)?;
                *to = ColumnFilter::Top10 {
                    top: flags & 1 != 0,
                    percent: flags & 2 != 0,
                    val: f64_at(d, 1)?,
                    filter_val: Some(f64_at(d, 9)?),
                };
            }
            // BrtDynamicFilter
            171 => {
                let has = u8_at(d, 4)? & 1 != 0;
                let kind = u32_at(d, 0)?;
                let max = f64_at(d, 13)?;
                *to = ColumnFilter::Dynamic {
                    kind: dynamic(kind).ok_or_else(|| malformed("kind of a filter"))?,
                    val: has.then_some(f64_at(d, 5)?),
                    max_val: (has && kind > 2).then_some(max),
                };
            }
            // BrtBeginCustomFilters
            172 => {
                *to = ColumnFilter::Custom {
                    and: u32_at(d, 0)? != 0,
                    conditions: Vec::new(),
                };
            }
            // BrtCustomFilter
            174 => {
                let mut c = Condition::read(d, 0)?;
                if c.kind == 6 {
                    c.text = crate::xlsb::wide_string(d, 10)?.0;
                }
                if let ColumnFilter::Custom { conditions, .. } = to {
                    if conditions.len() >= 2 {
                        return Err(malformed("conditions of a filter"));
                    }
                    conditions.push(c.custom());
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// The filter, its formats among the first `dxfs`.
    pub fn finish(self, dxfs: usize) -> Option<AutoFilter> {
        let mut filter = self.filter?;
        for c in &mut filter.columns {
            if let ColumnFilter::Color { dxf_id, .. } = &mut c.filter {
                *dxf_id = dxf_id.filter(|id| (*id as usize) < dxfs);
            }
        }
        Some(filter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..300)) {
            let mut f = XlsFilter::default();
            let mut dxfs = Vec::new();
            for typ in [AUTO_FILTER, AUTO_FILTER12, CONTINUE_FRT12, CONTINUE_FRT12] {
                f.record(typ, &data, &mut dxfs, &[]);
            }
            let _ = f.finish(CellRange::default());
            let mut f = XlsbFilter::default();
            let range = [0u8; 16];
            let _ = f.record(BRT_BEGIN_A_FILTER, &range);
            let _ = f.record(163, &[0; 6]);
            for typ in 163..=175 {
                let _ = f.record(typ, &data);
            }
            let _ = f.finish(0);
        }
    }

    #[test]
    fn values_the_file_promises_but_does_not_have_are_told() {
        let mut d = vec![0u8; 60];
        d[26] = 2;
        let mut f = XlsFilter::default();
        f.record(AUTO_FILTER12, &d, &mut Vec::new(), &[]);
        assert!(f.finish(CellRange::default()).1);
    }
}
