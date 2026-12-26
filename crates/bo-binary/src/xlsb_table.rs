//! Tables of a `.xlsb`: the parts [MS-XLSB] §2.1.7.51 lets a sheet name, BrtBeginList to
//! BrtEndList. The model is that of ECMA-376 Part 1, §18.5.1.2 table.

use crate::bytes::{slice, u16_at, u32_at, u8_at};
use crate::filters::XlsbFilter;
use crate::xls_formula::{formula_to_text_with, Dialect, FormulaCtx, ListRef};
use crate::xlsb::{records, wide_string};
use crate::{malformed, Result};
use bo_model::sheet::{Table, TableColumn, TableStyleInfo};

const BRT_BEGIN_LIST: u32 = 343;
const BRT_BEGIN_LIST_COL: u32 = 347;
const BRT_LIST_CC_FMLA: u32 = 351;
const BRT_LIST_TR_FMLA: u32 = 352;
const BRT_TABLE_STYLE_CLIENT: u32 = 513;
/// As many as a sheet has columns.
const MAX_COLUMNS: usize = 16_384;

/// §2.5.88 `ListTotalRowFunction` as §18.18.86 `ST_TotalsRowFunction`; 0: none.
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

type Bytes = (Vec<u8>, Vec<u8>);

/// A table whose formulas are not read yet: they name other tables.
pub(crate) struct RawTable {
    table: Table,
    /// Of each column: the calculated one, that of the totals row.
    formulas: Vec<[Option<Bytes>; 2]>,
}

/// Strings and format numbers of a record as attributes of the table or of a column.
fn looks(
    d: &[u8],
    ids: usize,
    id_names: &[&str],
    dxfs: usize,
    at: &mut usize,
    style_names: &[&str],
) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (k, name) in id_names.iter().enumerate() {
        if let Ok(id) = u32_at(d, ids + 4 * k) {
            if (id as usize) < dxfs {
                out.push(((*name).to_owned(), id.to_string()));
            }
        }
    }
    for name in style_names {
        let Ok((text, used)) = wide_string(d, *at) else {
            break;
        };
        *at += used;
        if !text.is_empty() {
            out.push(((*name).to_owned(), text));
        }
    }
    out
}

/// §2.4.100 BrtBeginList.
fn table(d: &[u8], dxfs: usize) -> Result<Table> {
    let range = crate::xlsb_look::rfx(d, 0).ok_or_else(|| malformed("range of a table"))?;
    let flags = u32_at(d, 32)?;
    if flags & 2 != 0 {
        return Err(malformed("a single cell is no table"));
    }
    let mut at = 64;
    let (name, used) = wide_string(d, at)?;
    at += used;
    let (display_name, used) = wide_string(d, at)?;
    at += used;
    let (comment, used) = wide_string(d, at)?;
    at += used;
    if display_name.is_empty() {
        return Err(malformed("a table without a name"));
    }
    let mut attrs = looks(
        d,
        36,
        &[
            "headerRowDxfId",
            "dataDxfId",
            "totalsRowDxfId",
            "tableBorderDxfId",
            "headerRowBorderDxfId",
            "totalsRowBorderDxfId",
        ],
        dxfs,
        &mut at,
        &["headerRowCellStyle", "dataCellStyle", "totalsRowCellStyle"],
    );
    if !comment.is_empty() {
        attrs.push(("comment".into(), comment));
    }
    let totals = u32_at(d, 28)? != 0;
    Ok(Table {
        id: u32_at(d, 20)?,
        name: if name.is_empty() {
            display_name.clone()
        } else {
            name
        },
        display_name,
        range,
        header_row_count: (u32_at(d, 24)? == 0).then_some(0),
        totals_row_count: totals.then_some(1),
        totals_row_shown: (!totals && flags & 1 == 0).then_some(false),
        attrs,
        ..Table::default()
    })
}

/// §2.4.101 BrtBeginListCol.
fn column(d: &[u8], dxfs: usize) -> Result<TableColumn> {
    let mut at = 24;
    let (_, used) = wide_string(d, at)?;
    at += used;
    let (name, used) = wide_string(d, at)?;
    at += used;
    let (label, used) = wide_string(d, at)?;
    at += used;
    let function = (u32_at(d, 4)? as usize)
        .checked_sub(1)
        .and_then(|k| TOTALS.get(k));
    Ok(TableColumn {
        id: u32_at(d, 0)?,
        name,
        totals_row_function: function.map(|f| (*f).to_owned()),
        totals_row_label: Some(label).filter(|l| !l.is_empty()),
        attrs: looks(
            d,
            8,
            &["headerRowDxfId", "dataDxfId", "totalsRowDxfId"],
            dxfs,
            &mut at,
            &["headerRowCellStyle", "dataCellStyle", "totalsRowCellStyle"],
        ),
        ..TableColumn::default()
    })
}

/// §2.4.706 BrtListCCFmla, BrtListTrFmla: flags, then a ListParsedFormula.
fn formula(d: &[u8]) -> Result<Bytes> {
    let cce = u32_at(d, 1)? as usize;
    let rgce = slice(d, 5, cce)?.to_vec();
    let cb = u32_at(d, 5 + cce).unwrap_or(0) as usize;
    let rgcb = slice(d, 9 + cce, cb).unwrap_or_default().to_vec();
    Ok((rgce, rgcb))
}

/// The table of a part; `dxfs`: how many formats the workbook has.
pub(crate) fn read(b: &[u8], dxfs: usize) -> Result<RawTable> {
    let mut out: Option<Table> = None;
    let mut formulas: Vec<[Option<Bytes>; 2]> = Vec::new();
    let mut filter = XlsbFilter::default();
    for rec in records(b) {
        let d = rec.data;
        let Some(t) = &mut out else {
            if rec.typ == BRT_BEGIN_LIST {
                out = Some(table(d, dxfs)?);
            }
            continue;
        };
        match rec.typ {
            BRT_BEGIN_LIST_COL if t.columns.len() < MAX_COLUMNS => {
                t.columns.push(column(d, dxfs)?);
                formulas.push([None, None]);
            }
            BRT_LIST_CC_FMLA | BRT_LIST_TR_FMLA => {
                if let (Some(last), Ok(f)) = (formulas.last_mut(), formula(d)) {
                    last[usize::from(rec.typ == BRT_LIST_TR_FMLA)] = Some(f);
                }
            }
            // §2.4.849
            BRT_TABLE_STYLE_CLIENT => {
                let flags = u16_at(d, 0)?;
                let (name, _) = wide_string(d, 2)?;
                t.style = Some(TableStyleInfo {
                    name: Some(name).filter(|n| !n.is_empty()),
                    show_first_column: flags & 1 != 0,
                    show_last_column: flags & 2 != 0,
                    show_row_stripes: flags & 4 != 0,
                    show_column_stripes: flags & 8 != 0,
                });
            }
            typ => filter.record(typ, d)?,
        }
    }
    let mut table = out.ok_or_else(|| malformed("a part without a table"))?;
    let width = (table.range.last.col - table.range.first.col + 1) as usize;
    if table.columns.len() != width {
        return Err(malformed("columns of a table"));
    }
    table.auto_filter = filter.finish(dxfs).map(|f| bo_xlsx::auto_filter_xml(&f));
    Ok(RawTable { table, formulas })
}

impl RawTable {
    /// How formulas name it.
    pub fn list_ref(&self) -> ListRef {
        ListRef {
            id: self.table.id,
            name: self.table.display_name.clone(),
            columns: self.table.columns.iter().map(|c| c.name.clone()).collect(),
        }
    }

    /// The table with its formulas, now that `ctx` knows every table.
    pub fn finish(self, ctx: &FormulaCtx) -> Table {
        let mut table = self.table;
        let base = (table.range.first.row, table.range.first.col);
        let text = |f: Option<Bytes>| {
            let (rgce, rgcb) = f?;
            formula_to_text_with(Dialect::Biff12, &rgce, &rgcb, ctx, base).ok()
        };
        for (c, [calculated, totals]) in table.columns.iter_mut().zip(self.formulas) {
            c.calculated_formula = text(calculated);
            c.totals_row_formula = text(totals);
            // A formula of one's own that cannot be read: the cell has it still.
            if c.totals_row_formula.is_none() && c.totals_row_function.as_deref() == Some("custom")
            {
                c.totals_row_function = None;
            }
        }
        table
    }
}

/// A column name inside brackets (§18.17.2.3: `[`, `]`, `#` and `'` after a `'`).
fn bracketed(name: &str) -> String {
    let mut out = String::from("[");
    for c in name.chars() {
        if matches!(c, '[' | ']' | '#' | '\'' | '@') {
            out.push('\'');
        }
        out.push(c);
    }
    out.push(']');
    out
}

/// §2.5.98.52 PtgList after its first two bytes: a structured reference as a file has it.
pub(crate) fn list_text(d: &[u8], lists: &[ListRef]) -> Result<String> {
    u8_at(d, 11)?;
    let flags = u16_at(d, 2)?;
    // invalid; nonresident: a table of another file.
    if flags & 0x1000 != 0 {
        return Ok("#REF!".into());
    }
    if flags & 0x2000 != 0 {
        return Err(malformed("a table of another file"));
    }
    let id = u32_at(d, 4)?;
    let Some(list) = lists.iter().find(|l| l.id == id) else {
        return Ok("#REF!".into());
    };
    let column = |off: usize| -> Result<String> {
        let name = list.columns.get(usize::from(u16_at(d, off)?));
        name.map(|n| bracketed(n))
            .ok_or_else(|| malformed("column of a table"))
    };
    let mut parts: Vec<String> = Vec::new();
    // §2.5.98.73 PtgRowType
    parts.extend(
        match (flags >> 2) & 0x1F {
            0x01 => &["[#All]"][..],
            0x02 => &["[#Headers]"],
            0x06 => &["[#Headers]", "[#Data]"],
            0x08 => &["[#Totals]"],
            0x0C => &["[#Data]", "[#Totals]"],
            0x10 => &["[#This Row]"],
            _ => &[],
        }
        .iter()
        .map(|s| (*s).to_owned()),
    );
    match flags & 3 {
        1 => parts.push(column(8)?),
        2 => parts.push(format!("{}:{}", column(8)?, column(10)?)),
        _ => {}
    }
    let name = &list.name;
    Ok(match parts.as_slice() {
        [] => format!("{name}[]"),
        [one] if flags & 3 != 2 => format!("{name}{one}"),
        many => format!("{name}[{}]", many.join(",")),
    })
}
