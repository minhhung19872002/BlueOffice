//! Slicers and timelines of a `.xlsb` as the parts of an `.xlsx`.
//!
//! [MS-XLSB] §2.1.7.47 and §2.1.7.48 (the slicer caches and the slicers of a sheet) say what
//! `slicerCacheDefinition` and `slicers` of [MS-XLSX] say, so they are written out as those.
//! The parts of timelines are XML in both. Slicers over a cube are not read.

use std::collections::HashSet;
use std::fmt::Write as _;

use crate::bytes::{u32_at, u8_at};
use crate::xlsb::{records, wide_string};
use crate::xlsb_pivot::{esc, number, switch, text, whole, xml_name, NS, NS_X14};
use crate::{malformed, Result};
use bo_model::sheet::OpaquePart;
use bo_opc::{resolve_target, Package, TargetMode};
use bo_xlsx::FilterKind;

const NS_X15: &str = "http://schemas.microsoft.com/office/spreadsheetml/2010/11/main";
const NS_MC: &str = "http://schemas.openxmlformats.org/markup-compatibility/2006";
const CT: &str = "application/vnd.ms-excel.";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";

/// The slicers and timelines of a workbook, ready for an `.xlsx`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slicers {
    /// Every part.
    pub parts: Vec<OpaquePart>,
    /// The cache parts of the workbook.
    pub caches: Vec<(String, FilterKind)>,
    /// The number of a sheet and a part with slicers or timelines on it.
    pub sheets: Vec<(usize, String, FilterKind)>,
    /// Frames in the drawing of a sheet whose slicer is not read: number of the sheet, name.
    pub gone: Vec<(usize, String)>,
    /// The caches that slicers may name.
    names: HashSet<String>,
    /// Those over tables.
    tables: HashSet<String>,
}

/// The bits both kinds of slicer caches have (§2.4.210, §2.4.229): order, items without data,
/// custom lists.
fn order(a: &mut String, flags: u8) {
    if flags & 3 == 2 {
        text(a, "sortOrder", "descending");
    }
    switch(a, "customListSort", flags & 0x10 != 0, true);
}

fn cross_filter(a: &mut String, flags: u8) {
    match flags >> 2 & 3 {
        0 => text(a, "crossFilter", "none"),
        2 => text(a, "crossFilter", "showItemsWithNoData"),
        _ => {}
    }
}

/// A slicer cache part: its XML, its name, whether it filters a table.
fn cache(b: &[u8]) -> Result<(String, String, bool)> {
    let mut head = None;
    let (mut pivots, mut data, mut table) = (String::new(), String::new(), String::new());
    let (mut items, mut count) = (String::new(), 0u32);
    for rec in records(b) {
        let d = rec.data;
        match rec.typ {
            // §2.4.205 BrtBeginSlicerCacheDef
            1077 => {
                let (name, used) = wide_string(d, 0)?;
                head = Some((name, wide_string(d, used)?.0));
            }
            // §2.4.804 BrtSlicerCachePivotTables
            1085 => {
                let mut at = 4;
                for _ in 0..u32_at(d, 0)? {
                    let (name, used) = wide_string(d, at + 4)?;
                    pivots.push_str("<pivotTable");
                    number(&mut pivots, "tabId", u32_at(d, at)?);
                    text(&mut pivots, "name", &name);
                    pivots.push_str("/>");
                    at += 4 + used;
                }
            }
            // BrtBeginSlicerCacheOlapImpl
            1086 => return Err(malformed("a slicer over a cube")),
            // §2.4.210 BrtBeginSlicerCacheNative
            1100 => {
                let flags = u8_at(d, 8)?;
                number(&mut data, "pivotCacheId", u32_at(d, 4)?);
                order(&mut data, flags);
                switch(&mut data, "showMissing", flags & 0x20 != 0, true);
                cross_filter(&mut data, flags);
            }
            // §2.4.802 BrtSlicerCacheNativeItem
            1102 => {
                let total = u32_at(d, 0)?;
                for one in d.get(4..).unwrap_or_default().chunks_exact(5) {
                    let flags = one[4];
                    let _ = write!(items, "<i x=\"{}\"", u32_at(one, 0)?);
                    switch(&mut items, "s", flags & 1 != 0, false);
                    switch(&mut items, "nd", flags & 2 != 0, false);
                    items.push_str("/>");
                    count += 1;
                }
                if count != total {
                    return Err(malformed("the items of a slicer"));
                }
            }
            // §2.4.229 BrtBeginTableSlicerCache
            2077 => {
                let flags = u8_at(d, 12)?;
                number(&mut table, "tableId", u32_at(d, 8)?);
                number(&mut table, "column", u32_at(d, 4)?);
                order(&mut table, flags);
                cross_filter(&mut table, flags);
            }
            _ => {}
        }
    }
    let (name, source) = head.ok_or_else(|| malformed("a slicer cache without a definition"))?;
    let over_table = !table.is_empty();
    let mut out = format!("{HEAD}<slicerCacheDefinition xmlns=\"{NS_X14}\" xmlns:mc=\"{NS_MC}\" mc:Ignorable=\"x\" xmlns:x=\"{NS}\"");
    text(&mut out, "name", &name);
    text(&mut out, "sourceName", &source);
    out.push('>');
    if over_table {
        // [MS-XLSX] x15:tableSlicerCache
        let _ = write!(out, "<extLst><x:ext uri=\"{{2F2917AC-EB37-4324-AD4E-5DD8C200BD13}}\" xmlns:x15=\"{NS_X15}\"><x15:tableSlicerCache{table}/></x:ext></extLst>");
    } else if data.is_empty() {
        return Err(malformed("a slicer cache without a source"));
    } else {
        let _ = write!(out, "<pivotTables>{pivots}</pivotTables><data><tabular{data}><items count=\"{count}\">{items}</items></tabular></data>");
    }
    out.push_str("</slicerCacheDefinition>");
    Ok((out, name, over_table))
}

impl Slicers {
    fn put(&mut self, name: &str, kind: &str, data: Vec<u8>) {
        self.parts.push(OpaquePart {
            name: name.to_owned(),
            content_type: Some(format!("{CT}{kind}+xml")),
            data,
        });
    }

    /// The caches the workbook `book` names.
    ///
    /// # Errors
    /// A cache that is damaged or over a cube; the others are read all the same.
    pub(crate) fn caches(&mut self, pkg: &Package, book: &str) -> Result<()> {
        let mut out = Ok(());
        for r in pkg.relationships(book).unwrap_or_default() {
            if r.mode != TargetMode::Internal {
                continue;
            }
            let name = resolve_target(book, &r.target);
            let Some(part) = pkg.part(&name) else {
                continue;
            };
            if r.rel_type.ends_with("/slicerCache") {
                let read = cache(&part.data).and_then(|(xml, n, t)| Ok((whole(xml)?, n, t)));
                match read {
                    Ok((xml, called, over_table)) => {
                        let to = xml_name(&name);
                        self.put(&to, "slicerCache", xml);
                        self.caches.push((
                            to,
                            if over_table {
                                self.tables.insert(called.clone());
                                FilterKind::Table
                            } else {
                                FilterKind::Pivot
                            },
                        ));
                        self.names.insert(called);
                    }
                    Err(e) => out = Err(e),
                }
            } else if r.rel_type.ends_with("/timelineCache") {
                self.put(&name, "timelineCache", part.data.clone());
                self.caches.push((name, FilterKind::Timeline));
            }
        }
        // The lists of the workbook have this order ([MS-XLSX] §2.3.2).
        self.caches.sort_by_key(|(_, kind)| match kind {
            FilterKind::Pivot => 0,
            FilterKind::Timeline => 1,
            FilterKind::Table => 2,
        });
        out
    }

    /// The slicers and timelines of the sheet number `sheet` in the part `name`.
    ///
    /// # Errors
    /// A slicer that is damaged or whose cache was not read; the others are read all the same.
    pub(crate) fn sheet(&mut self, pkg: &Package, sheet: usize, name: &str) -> Result<()> {
        let mut out = Ok(());
        for r in pkg.relationships(name).unwrap_or_default() {
            if r.mode != TargetMode::Internal {
                continue;
            }
            let name = resolve_target(name, &r.target);
            let Some(part) = pkg.part(&name) else {
                continue;
            };
            if r.rel_type.ends_with("/slicer") {
                if let Err(e) = self.slicers(sheet, &name, &part.data) {
                    out = Err(e);
                }
            } else if r.rel_type.ends_with("/timeline") {
                self.put(&name, "timeline", part.data.clone());
                self.sheets.push((sheet, name, FilterKind::Timeline));
            }
        }
        out
    }

    /// §2.4.204 BrtBeginSlicer: the slicers of one part.
    fn slicers(&mut self, sheet: usize, name: &str, b: &[u8]) -> Result<()> {
        let mut all = String::new();
        let mut kind = FilterKind::Pivot;
        let mut lost = false;
        for rec in records(b).filter(|r| r.typ == 1083) {
            let d = rec.data;
            let flags = u8_at(d, 0)?;
            let mut at = 17;
            let mut next = |there: bool| -> Result<Option<String>> {
                if !there {
                    return Ok(None);
                }
                let (s, used) = wide_string(d, at)?;
                at += used;
                Ok(Some(s))
            };
            let called = next(true)?.unwrap_or_default();
            let cache = next(true)?.unwrap_or_default();
            if !self.names.contains(&cache) {
                self.gone.push((sheet, called));
                lost = true;
                continue;
            }
            if self.tables.contains(&cache) {
                kind = FilterKind::Table;
            }
            let _ = write!(
                all,
                "<slicer name=\"{}\" cache=\"{}\"",
                esc(&called),
                esc(&cache)
            );
            if let Some(caption) = next(flags & 2 != 0)? {
                text(&mut all, "caption", &caption);
            }
            let style = next(flags & 4 != 0)?;
            for (name, off, default) in [("startItem", 1, 0), ("columnCount", 5, 1)] {
                let v = u32_at(d, off)?;
                if v != default {
                    number(&mut all, name, v);
                }
            }
            switch(&mut all, "showCaption", flags & 1 != 0, true);
            if let Some(style) = style {
                text(&mut all, "style", &style);
            }
            switch(&mut all, "lockedPosition", flags & 8 != 0, false);
            number(&mut all, "rowHeight", u32_at(d, 13)?);
            all.push_str("/>");
        }
        if !all.is_empty() {
            let xml = format!("{HEAD}<slicers xmlns=\"{NS_X14}\" xmlns:mc=\"{NS_MC}\" mc:Ignorable=\"x\" xmlns:x=\"{NS}\">{all}</slicers>");
            let to = xml_name(name);
            self.put(&to, "slicer", whole(xml)?);
            self.sheets.push((sheet, to, kind));
        }
        if lost {
            return Err(malformed("a slicer without its cache"));
        }
        Ok(())
    }
}
