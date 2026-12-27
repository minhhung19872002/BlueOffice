//! Tables of a `.xls`: [MS-XLS] §2.4.114 Feature11, §2.4.115 Feature12 and the §2.4.157 List12
//! records after them. The model is that of ECMA-376 Part 1, §18.5.1.2 table.

use crate::bytes::{slice, u16_at, u32_at};
use crate::filters::XlsFilter;
use crate::look::{intern, palette_in_dxf};
use crate::rules::{dxfn, MAX_DXFS};
use crate::sheet::Cell;
use crate::xls::xl_unicode_string;
use crate::xls_formula::{formula_to_text, FormulaCtx};
use crate::{malformed, Result};
use bo_model::sheet::{CellRange, CellRef, Dxf, SheetColor, Table, TableColumn, TableStyleInfo};

const FEATURE11: u16 = 0x0872;
const CONTINUE_FRT11: u16 = 0x0875;
const LIST12: u16 = 0x0877;
const FEATURE12: u16 = 0x0878;
const AUTO_FILTER: u16 = 0x009E;
const AUTO_FILTER12: u16 = 0x087E;
const CONTINUE_FRT12: u16 = 0x087F;
/// Bytes of one table, all its records together.
const MAX_BYTES: usize = 16 << 20;

/// The aggregation of §2.5.113 Feat11FieldDataItem.ilta as §18.18.86 ST_TotalsRowFunction.
const TOTALS: [&str; 9] = [
    "average",
    "count",
    "countNums",
    "max",
    "min",
    "sum",
    "stdDev",
    "var",
    "custom",
];

/// The tables of a sheet as its records come.
#[derive(Debug, Default)]
pub(crate) struct Tables {
    /// The Feature11 / Feature12 record that is not read yet: its parts may follow.
    open: Vec<u8>,
    done: Vec<(Table, XlsFilter)>,
    /// The table the filter values that follow are of.
    filter: Option<usize>,
    /// Something could not be read.
    pub incomplete: bool,
}

impl Tables {
    /// Takes the record when it is one of a table.
    pub fn record(
        &mut self,
        typ: u16,
        d: &[u8],
        ctx: &FormulaCtx,
        dxfs: &mut Vec<Dxf>,
        palette: &[SheetColor],
    ) -> bool {
        match typ {
            FEATURE11 | FEATURE12 => {
                self.close(ctx, dxfs, palette);
                self.open = d.to_vec();
            }
            // §2.4.60 ContinueFrt11: a header of 12 bytes, then more of the record before.
            CONTINUE_FRT11 if !self.open.is_empty() => {
                if self.open.len() < MAX_BYTES {
                    self.open.extend(d.get(12..).unwrap_or_default());
                }
            }
            LIST12 => {
                self.close(ctx, dxfs, palette);
                if self.look(d, dxfs, palette).is_err() {
                    self.incomplete = true;
                }
            }
            AUTO_FILTER12 => {
                self.close(ctx, dxfs, palette);
                // idList: 0 for the filter of the sheet.
                let id = u32_at(d, 40).unwrap_or(0);
                self.filter = self.done.iter().position(|(t, _)| id != 0 && t.id == id);
                match self.filter {
                    Some(k) => self.done[k].1.record(typ, d, dxfs, palette),
                    None => return false,
                }
            }
            CONTINUE_FRT12 => match self.filter {
                Some(k) => self.done[k].1.record(typ, d, dxfs, palette),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    fn close(&mut self, ctx: &FormulaCtx, dxfs: &mut Vec<Dxf>, palette: &[SheetColor]) {
        let d = std::mem::take(&mut self.open);
        if d.is_empty() {
            return;
        }
        match table(&d, ctx, dxfs, palette) {
            Ok(Some(t)) => self.done.push(t),
            Ok(None) => {}
            Err(_) => self.incomplete = true,
        }
    }

    /// §2.4.157 List12: the formats, the style or the names of a table.
    fn look(&mut self, d: &[u8], dxfs: &mut Vec<Dxf>, palette: &[SheetColor]) -> Result<()> {
        let id = u32_at(d, 14)?;
        let Some((t, _)) = self.done.iter_mut().find(|(t, _)| t.id == id) else {
            return Ok(());
        };
        match u16_at(d, 12)? {
            // §2.5.174 List12BlockLevel
            0 => {
                let mut at = 18 + 36;
                for (size, name) in [
                    (0, "headerRowDxfId"),
                    (8, "dataDxfId"),
                    (16, "totalsRowDxfId"),
                    (24, "tableBorderDxfId"),
                    (28, "headerRowBorderDxfId"),
                    (32, "totalsRowBorderDxfId"),
                ] {
                    let size = u32_at(d, 18 + size)? as usize;
                    if let Some(id) = format(d, at, size, dxfs, palette)? {
                        t.attrs.push((name.to_owned(), id.to_string()));
                    }
                    at += size;
                }
            }
            // §2.5.176 List12TableStyleClientInfo
            1 => {
                let flags = u16_at(d, 18)?;
                let (name, _) = xl_unicode_string(d, 20)?;
                t.style = Some(TableStyleInfo {
                    name: Some(name).filter(|n| !n.is_empty()),
                    show_first_column: flags & 1 != 0,
                    show_last_column: flags & 2 != 0,
                    show_row_stripes: flags & 4 != 0,
                    show_column_stripes: flags & 8 != 0,
                });
            }
            // §2.5.175 List12DisplayName
            2 => {
                let (name, used) = xl_unicode_string(d, 18)?;
                let (comment, _) = xl_unicode_string(d, 18 + used)?;
                if !name.is_empty() {
                    t.display_name.clone_from(&name);
                    t.name = name;
                }
                if !comment.is_empty() {
                    t.attrs.push(("comment".into(), comment));
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// All of them, with their filters.
    pub fn finish(
        &mut self,
        ctx: &FormulaCtx,
        dxfs: &mut Vec<Dxf>,
        palette: &[SheetColor],
    ) -> Vec<Table> {
        self.close(ctx, dxfs, palette);
        let mut out = Vec::new();
        for (mut t, filter) in std::mem::take(&mut self.done) {
            if t.display_name.is_empty() {
                self.incomplete = true;
                continue;
            }
            if t.auto_filter.take().is_some() {
                let mut range = t.range;
                range.last.row = (range.last.row)
                    .saturating_sub(t.totals_row_count.unwrap_or(0))
                    .max(range.first.row);
                let (filter, incomplete) = filter.finish(range);
                self.incomplete |= incomplete;
                t.auto_filter = Some(bo_xlsx::auto_filter_xml(&filter));
            }
            out.push(t);
        }
        out
    }
}

/// The format of `size` bytes at `at` (§2.5.97 DXFN12List), as a number among `dxfs`.
fn format(
    d: &[u8],
    at: usize,
    size: usize,
    dxfs: &mut Vec<Dxf>,
    palette: &[SheetColor],
) -> Result<Option<u32>> {
    let bytes = slice(d, at, size)?;
    if size == 0 {
        return Ok(None);
    }
    let (_, mut dxf) = dxfn(bytes, 0, Some(size))?;
    palette_in_dxf(&mut dxf, palette);
    if dxf == Dxf::default() {
        return Ok(None);
    }
    if dxfs.len() >= MAX_DXFS && !dxfs.contains(&dxf) {
        return Err(malformed("formats"));
    }
    Ok(Some(intern(dxfs, dxf)))
}

/// A Feature11 record with all its parts; nothing for a single cell with data of an XML file.
fn table(
    d: &[u8],
    ctx: &FormulaCtx,
    dxfs: &mut Vec<Dxf>,
    palette: &[SheetColor],
) -> Result<Option<(Table, XlsFilter)>> {
    // §2.5.138 FrtRefHeaderU: the range after the type and the flags.
    let at = |k: usize| u16_at(d, 4 + 2 * k).map(u32::from);
    let range = CellRange {
        first: CellRef {
            row: at(0)?,
            col: at(2)?,
        },
        last: CellRef {
            row: at(1)?,
            col: at(3)?,
        },
    };
    if range.last.row < range.first.row || range.last.col < range.first.col {
        return Err(malformed("range of a table"));
    }
    // §2.5.266 TableFeatureType, after the ranges.
    let f = d
        .get(27 + 8 * usize::from(u16_at(d, 19)?)..)
        .unwrap_or_default();
    let source = u32_at(f, 0)?;
    let (headers, totals) = (u32_at(f, 8)? != 0, u32_at(f, 12)? != 0);
    let flags = u32_at(f, 28)?;
    if flags & 0x200 != 0 {
        return Ok(None);
    }
    let mut p = 64;
    let string = |p: &mut usize| -> Result<String> {
        let (s, used) = xl_unicode_string(f, *p)?;
        *p += used;
        Ok(s)
    };
    let name = string(&mut p)?;
    let count = u32::from(u16_at(f, p)?);
    p += 2;
    if count != range.last.col - range.first.col + 1 {
        return Err(malformed("columns of a table"));
    }
    // fLoadCSPName, fLoadEntryId
    for bit in [0x4000, 0x10_0000] {
        if flags & bit != 0 {
            string(&mut p)?;
        }
    }
    let arrows = flags & 2 != 0;
    let mut filter = XlsFilter::default();
    let base = (range.first.row, range.first.col);
    let mut columns = Vec::new();
    for k in 0..count {
        // §2.5.113 Feat11FieldDataItem
        let word = |n: usize| u32_at(f, p + 4 * n);
        let (id, function, look) = (word(0)?, word(3)? as usize, word(6)?);
        let sizes = [word(4)? as usize, word(7)? as usize];
        p += 36;
        let mut c = TableColumn {
            id,
            ..TableColumn::default()
        };
        let field = string(&mut p)?;
        c.name = string(&mut p)?;
        if c.name.is_empty() {
            c.name = field;
        }
        if let Some(id) = format(f, p, sizes[0], dxfs, palette)? {
            c.attrs.push(("totalsRowDxfId".into(), id.to_string()));
        }
        // The format of the row for new ones is that of the data.
        p += sizes[0];
        if let Some(id) = format(f, p, sizes[1], dxfs, palette)? {
            c.attrs.push(("dataDxfId".into(), id.to_string()));
        }
        p += sizes[1];
        if arrows {
            // §2.5.112 Feat11FdaAutoFilter
            let size = u32_at(f, p)? as usize;
            let record = slice(f, p + 6, size)?;
            p += 6 + size;
            if !record.is_empty() {
                // Its column is that of the table.
                let mut record = record.to_vec();
                let at = u16::try_from(k).unwrap_or(0).to_le_bytes();
                if let Some(head) = record.get_mut(..2) {
                    head.copy_from_slice(&at);
                }
                filter.record(AUTO_FILTER, &record, dxfs, palette);
            } else if look & 2 != 0 {
                filter.hide(k);
            }
        }
        if look & 4 != 0 {
            return Err(malformed("a table over an XML file"));
        }
        // §2.5.114 Feat11Fmla of a list on a server
        if look & 8 != 0 {
            p += 2 + usize::from(u16_at(f, p)?);
        }
        if look & 0x80 != 0 {
            // §2.5.198.20 ListParsedFormula, §2.5.198.19 ListParsedArrayFormula
            let size = usize::from(u16_at(f, p)?);
            let rgce = slice(f, p + 2, size)?;
            p += 2 + size;
            if look & 0x100 != 0 {
                // What follows an array formula has no size of its own.
                return Err(malformed("an array formula in the totals"));
            }
            c.totals_row_formula = formula_to_text(rgce, &[], ctx, base).ok();
        }
        if look & 0x400 != 0 {
            c.totals_row_label = Some(string(&mut p)?).filter(|s| !s.is_empty());
        }
        // §2.5.113 qsif: the column of a query.
        match source {
            1 => return Err(malformed("a list on a server")),
            3 => p += 4,
            _ => {}
        }
        if !headers {
            // §2.5.17 CachedDiskHeader
            let size = u32_at(f, p)? as usize;
            if let Some(id) = format(f, p + 4, size, dxfs, palette)? {
                c.attrs.push(("headerRowDxfId".into(), id.to_string()));
            }
            p += 4 + size;
            if look & 0x200 != 0 {
                string(&mut p)?;
            }
        }
        c.totals_row_function = (function.checked_sub(1))
            .and_then(|k| TOTALS.get(k))
            .filter(|f| **f != "custom" || c.totals_row_formula.is_some())
            .map(|f| (*f).to_owned());
        if look & 0x800 != 0 {
            // Known by the cells of the column alone, see `calculated`.
            c.calculated_formula = Some(String::new());
        }
        columns.push(c);
    }
    let table = Table {
        id: u32_at(f, 4)?,
        display_name: name.clone(),
        name,
        range,
        header_row_count: (!headers).then_some(0),
        totals_row_count: totals.then_some(1),
        // fShownTotalRow
        totals_row_shown: (!totals && flags & 0x40 == 0).then_some(false),
        columns,
        auto_filter: arrows.then(String::new),
        ..Table::default()
    };
    Ok(Some((table, filter)))
}

/// The formulas of calculated columns (§18.5.1.1 calculatedColumnFormula): a `.xls` has them
/// in the cells only. That of the first row, when the whole column has formulas.
pub(crate) fn calculated(tables: &mut [Table], cells: &[Cell]) {
    for t in tables {
        let first = t.range.first.row + t.header_row_count.unwrap_or(1);
        let last = (t.range.last.row).saturating_sub(t.totals_row_count.unwrap_or(0));
        for (k, c) in t.columns.iter_mut().enumerate() {
            if c.calculated_formula.take().is_none() || last < first {
                continue;
            }
            let col = t.range.first.col + u32::try_from(k).unwrap_or(0);
            let of = |c: &&Cell| c.col == col && (first..=last).contains(&c.row);
            let mut formulas = 0;
            let mut top = None;
            for cell in cells.iter().filter(of) {
                if let Some(f) = &cell.formula {
                    formulas += 1;
                    if cell.row == first {
                        top = Some(f.clone());
                    }
                }
            }
            if formulas == last - first + 1 {
                c.calculated_formula = top;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(
            typ in 0usize..6,
            data in proptest::collection::vec(proptest::num::u8::ANY, 0..400),
        ) {
            let types = [
                FEATURE11, CONTINUE_FRT11, LIST12, FEATURE12, AUTO_FILTER12, CONTINUE_FRT12,
            ];
            let mut t = Tables::default();
            let (ctx, mut dxfs) = (FormulaCtx::default(), Vec::new());
            for typ in [FEATURE11, types[typ], CONTINUE_FRT11] {
                t.record(typ, &data, &ctx, &mut dxfs, &[]);
            }
            t.finish(&ctx, &mut dxfs, &[]);
        }
    }

    #[test]
    fn a_single_cell_is_no_table() {
        let mut d = vec![0; 27 + 64];
        d[27 + 29] = 2;
        let got = table(&d, &FormulaCtx::default(), &mut Vec::new(), &[]);
        assert!(got.unwrap().is_none());
        d.truncate(40);
        assert!(table(&d, &FormulaCtx::default(), &mut Vec::new(), &[]).is_err());
    }

    fn text(s: &str) -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut out = u16::try_from(units.len()).unwrap().to_le_bytes().to_vec();
        out.push(1);
        out.extend(units.iter().flat_map(|u| u.to_le_bytes()));
        out
    }

    fn words(w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// A table over A1:B5 with a row of totals.
    fn made() -> Vec<u8> {
        let mut d = vec![
            0x78, 8, 1, 0, 0, 0, 4, 0, 0, 0, 1, 0, 5, 0, 0, 0, 0, 0, 0, 1, 0,
        ];
        d.extend([0; 6]);
        d.extend([0, 0, 4, 0, 0, 0, 1, 0]);
        // fAutoFilter, fShownTotalRow, fLoadEntryId
        d.extend(words(&[0, 7, 1, 1, 0, 64, 0, 0x10_0042]));
        d.extend([0; 32]);
        d.extend(text("Kho"));
        d.extend([2, 0]);
        d.extend(text("7"));
        // The name with a filter and a text as its total, then a sum of a calculated column.
        d.extend(words(&[1, 0, 0, 0, 0, 0, 0x401, 0, 0]));
        d.extend([text(""), text("Tên")].concat());
        let mut filter = vec![9, 0, 1, 0, 6, 2, 0, 0, 1, 0, 0, 0, 0, 0];
        filter.extend([0; 10]);
        filter.extend([0, b'x']);
        d.extend(words(&[u32::try_from(filter.len()).unwrap()]));
        d.extend([0, 0]);
        d.extend(filter);
        d.extend(text("Tổng"));
        d.extend(words(&[2, 0, 0, 6, 0, 0, 0x801, 0, 0]));
        d.extend([text(""), text("Số")].concat());
        d.extend([0; 6]);
        d
    }

    #[test]
    fn a_table_with_its_filter_totals_and_style() {
        let (ctx, mut dxfs) = (FormulaCtx::default(), Vec::new());
        let mut t = Tables::default();
        let d = made();
        // In two pieces, as a long one comes.
        let (a, b) = d.split_at(150);
        assert!(t.record(FEATURE12, a, &ctx, &mut dxfs, &[]));
        let more = [&[0; 12], b].concat();
        assert!(t.record(CONTINUE_FRT11, &more, &ctx, &mut dxfs, &[]));
        let head = |kind: u8| {
            let mut d = vec![0; 12];
            d.extend([kind, 0, 7, 0, 0, 0]);
            d
        };
        let mut style = head(1);
        style.extend([6, 0]);
        style.extend(text("TableStyleMedium1"));
        assert!(t.record(LIST12, &style, &ctx, &mut dxfs, &[]));
        let mut name = head(2);
        name.extend([text("KhoHàng"), text("")].concat());
        assert!(t.record(LIST12, &name, &ctx, &mut dxfs, &[]));
        let mut tables = t.finish(&ctx, &mut dxfs, &[]);
        assert!(!t.incomplete);
        let formula = |row| Cell {
            row,
            col: 1,
            formula: Some(format!("A{}*2", row + 1)),
            ..Cell::default()
        };
        calculated(&mut tables, &[1, 2, 3].map(formula));
        let [t] = &tables[..] else {
            panic!("one table")
        };
        assert_eq!(
            (t.id, &*t.display_name, &*t.range.to_string()),
            (7, "KhoHàng", "A1:B5")
        );
        assert_eq!((t.header_row_count, t.totals_row_count), (None, Some(1)));
        let style = t.style.as_ref().unwrap();
        assert_eq!(style.name.as_deref(), Some("TableStyleMedium1"));
        assert!(style.show_row_stripes && style.show_last_column && !style.show_first_column);
        let [name, sum] = &t.columns[..] else {
            panic!("two columns")
        };
        assert_eq!((&*name.name, &*sum.name), ("Tên", "Số"));
        assert_eq!(name.totals_row_label.as_deref(), Some("Tổng"));
        assert_eq!(sum.totals_row_function.as_deref(), Some("sum"));
        assert_eq!(sum.calculated_formula.as_deref(), Some("A2*2"));
        let filter = t.auto_filter.as_deref().unwrap();
        assert!(
            filter.contains("ref=\"A1:B4\"") && filter.contains("colId=\"0\""),
            "{filter}"
        );
    }
}
