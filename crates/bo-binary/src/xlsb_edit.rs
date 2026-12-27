//! New values in the cells of a binary workbook ([MS-XLSB]) that stays what it is: only the
//! records of those cells are written, every other record and part is kept as it was (macros,
//! controls, drawings and whatever else is not read).

use crate::bytes::u32_at;
use crate::sheet::{error_text, CellValue};
use crate::xlsb::{
    record, records, wide_string, BRT_BUNDLE_SH, BRT_CELL_BLANK, BRT_CELL_BOOL, BRT_CELL_ERROR,
    BRT_CELL_REAL, BRT_CELL_R_STRING, BRT_CELL_ST, BRT_FMLA_BOOL, BRT_FMLA_ERROR, BRT_FMLA_NUM,
    BRT_FMLA_STRING, BRT_ROW_HDR,
};
use crate::{malformed, BinaryError, Result};
use bo_opc::{Limits, Package};
use std::collections::BTreeMap;

const BRT_BEGIN_SHEET_DATA: u32 = 145;
const BRT_END_SHEET_DATA: u32 = 146;
const BRT_WS_DIM: u32 = 148;
const BRT_ARR_FMLA: u32 = 426;
const BRT_SHR_FMLA: u32 = 427;
/// Height of a new row: 15 points in twentieths.
const ROW_HEIGHT: u16 = 300;

/// The new value of one cell.
#[derive(Debug, Clone, PartialEq)]
pub struct CellEdit {
    /// Name of its sheet.
    pub sheet: String,
    /// 0-based row.
    pub row: u32,
    /// 0-based column.
    pub col: u32,
    /// What it holds now; for a formula, its result.
    pub value: CellValue,
    /// It has a formula, which stays.
    pub formula: bool,
}

type Edits<'a> = BTreeMap<(u32, u32), &'a CellEdit>;

fn text(s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect();
    let mut v = u32::try_from(units.len())
        .unwrap_or_default()
        .to_le_bytes()
        .to_vec();
    v.extend(units.into_iter().flat_map(u16::to_le_bytes));
    v
}

fn error_code(name: &str) -> Result<u8> {
    (0..=u8::MAX)
        .find(|c| error_text(*c) == name)
        .ok_or_else(|| malformed("unknown error value"))
}

/// The record of a cell with `head` (§2.5.9 Cell: column, style) that holds a value.
fn plain(head: &[u8], v: &CellValue) -> Result<Vec<u8>> {
    let (typ, data) = match v {
        CellValue::Empty => (BRT_CELL_BLANK, Vec::new()),
        CellValue::Number(n) => (BRT_CELL_REAL, n.to_le_bytes().to_vec()),
        CellValue::Text(s) => (BRT_CELL_ST, text(s)),
        CellValue::Bool(b) => (BRT_CELL_BOOL, vec![u8::from(*b)]),
        CellValue::Error(e) => (BRT_CELL_ERROR, vec![error_code(e)?]),
    };
    Ok(record(typ, &[head, &data].concat()))
}

/// The record of a formula with the new result `v` (§2.4 BrtFmlaNum, BrtFmlaString, …: the cell,
/// the result, then the flags and the formula, which are kept).
fn result(typ: u32, d: &[u8], v: &CellValue) -> Result<Vec<u8>> {
    let head = d.get(..8).ok_or_else(|| malformed("short cell"))?;
    let used = match typ {
        BRT_FMLA_STRING => wide_string(d, 8)?.1,
        BRT_FMLA_NUM => 8,
        _ => 1,
    };
    let rest = d.get(8 + used..).ok_or_else(|| malformed("short cell"))?;
    let (typ, data) = match v {
        CellValue::Empty => (BRT_FMLA_NUM, 0f64.to_le_bytes().to_vec()),
        CellValue::Number(n) => (BRT_FMLA_NUM, n.to_le_bytes().to_vec()),
        CellValue::Text(s) => (BRT_FMLA_STRING, text(s)),
        CellValue::Bool(b) => (BRT_FMLA_BOOL, vec![u8::from(*b)]),
        CellValue::Error(e) => (BRT_FMLA_ERROR, vec![error_code(e)?]),
    };
    Ok(record(typ, &[head, &data, rest].concat()))
}

/// A row header (§2.4 BrtRowHdr) whose column spans reach `cols` as well.
fn row_header(d: &[u8], cols: &[u32]) -> Result<Vec<u8>> {
    let n = u32_at(d, 13)?.min(16);
    let mut spans: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    let mut at = 17;
    for _ in 0..n {
        let (a, b) = (u32_at(d, at)?, u32_at(d, at + 4)?);
        spans.insert(a / 1024, (a, b));
        at += 8;
    }
    // Without spans none are needed.
    if n > 0 {
        for c in cols {
            let s = spans.entry(c / 1024).or_insert((*c, *c));
            *s = (s.0.min(*c), s.1.max(*c));
        }
    }
    let mut out = d.get(..13).ok_or_else(|| malformed("short row"))?.to_vec();
    out.extend(u32::try_from(spans.len()).unwrap_or_default().to_le_bytes());
    for (a, b) in spans.values() {
        out.extend(a.to_le_bytes());
        out.extend(b.to_le_bytes());
    }
    out.extend(d.get(at..).unwrap_or_default());
    Ok(record(BRT_ROW_HDR, &out))
}

/// Cells that were not there: `edits` with a value, in order.
fn new_cells(out: &mut Vec<u8>, edits: &[&CellEdit]) -> Result<()> {
    for e in edits {
        if e.formula {
            return Err(BinaryError::Missing("formula of a new cell".into()));
        }
        if e.value != CellValue::Empty {
            let head = [e.col.to_le_bytes(), [0; 4]].concat();
            out.extend(plain(&head, &e.value)?);
        }
    }
    Ok(())
}

/// Rows that were not there, before row `end`.
fn new_rows(out: &mut Vec<u8>, edits: &mut Edits<'_>, end: u32) -> Result<()> {
    while let Some((&(row, _), _)) = edits.first_key_value().filter(|((r, _), _)| *r < end) {
        let cells = take(edits, row, u32::MAX);
        if cells.iter().all(|e| e.value == CellValue::Empty) {
            continue;
        }
        let mut d = row.to_le_bytes().to_vec();
        d.extend([0; 4]);
        d.extend(ROW_HEIGHT.to_le_bytes());
        d.extend([0; 7]);
        out.extend(record(BRT_ROW_HDR, &d));
        new_cells(out, &cells)?;
    }
    Ok(())
}

/// The edits of `row` before column `end`, taken out.
fn take<'a>(edits: &mut Edits<'a>, row: u32, end: u32) -> Vec<&'a CellEdit> {
    let keys: Vec<_> = edits.range((row, 0)..(row, end)).map(|(k, _)| *k).collect();
    keys.iter().filter_map(|k| edits.remove(k)).collect()
}

fn sheet_part(b: &[u8], mut edits: Edits<'_>) -> Result<Vec<u8>> {
    // Reading stops at a damaged record: writing would lose what follows.
    let whole: usize = records(b).map(|r| record(r.typ, r.data).len()).sum();
    if whole != b.len() {
        return Err(malformed("records of a sheet"));
    }
    let new: Vec<_> = (edits.values())
        .filter(|e| e.value != CellValue::Empty)
        .map(|e| (e.row, e.col))
        .collect();
    let mut out = Vec::with_capacity(b.len() + 32 * edits.len());
    // Records that belong to the row or cell after them.
    let mut ahead: Vec<u8> = Vec::new();
    let mut inside = false;
    let mut row = None;
    for rec in records(b) {
        let d = rec.data;
        if rec.typ == BRT_WS_DIM && d.len() >= 16 {
            let mut v = [u32_at(d, 0)?, u32_at(d, 4)?, u32_at(d, 8)?, u32_at(d, 12)?];
            for (r, c) in &new {
                v = [v[0].min(*r), v[1].max(*r), v[2].min(*c), v[3].max(*c)];
            }
            out.extend(record(
                rec.typ,
                &v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>(),
            ));
            continue;
        }
        if rec.typ == BRT_BEGIN_SHEET_DATA {
            inside = true;
        } else if inside {
            match rec.typ {
                BRT_ROW_HDR | BRT_END_SHEET_DATA => {
                    if let Some(r) = row {
                        new_cells(&mut out, &take(&mut edits, r, u32::MAX))?;
                    }
                    let end = rec.typ == BRT_END_SHEET_DATA;
                    let next = if end { u32::MAX } else { u32_at(d, 0)? };
                    new_rows(&mut out, &mut edits, next)?;
                    out.append(&mut ahead);
                    if end {
                        inside = false;
                    } else {
                        row = Some(next);
                        let cols: Vec<u32> = (new.iter().filter(|(r, _)| *r == next))
                            .map(|(_, c)| *c)
                            .collect();
                        out.extend(row_header(d, &cols)?);
                        continue;
                    }
                }
                BRT_CELL_BLANK..=BRT_FMLA_ERROR | BRT_CELL_R_STRING => {
                    let r = row.ok_or_else(|| malformed("cell without a row"))?;
                    let col = u32_at(d, 0)?;
                    new_cells(&mut out, &take(&mut edits, r, col))?;
                    out.append(&mut ahead);
                    if let Some(e) = edits.remove(&(r, col)) {
                        let had = (BRT_FMLA_STRING..=BRT_FMLA_ERROR).contains(&rec.typ);
                        if had != e.formula {
                            return Err(BinaryError::Missing("formula of a cell".into()));
                        }
                        out.extend(if had {
                            result(rec.typ, d, &e.value)?
                        } else {
                            plain(d.get(..8).unwrap_or_default(), &e.value)?
                        });
                        continue;
                    }
                }
                BRT_ARR_FMLA | BRT_SHR_FMLA => {}
                _ => {
                    ahead.extend(record(rec.typ, d));
                    continue;
                }
            }
        }
        out.extend(record(rec.typ, d));
    }
    if edits.is_empty() {
        Ok(out)
    } else {
        Err(BinaryError::Missing("cells of a sheet".into()))
    }
}

/// The workbook `bytes` with the values `edits` in its cells. An error where that takes more than
/// new values: a formula that comes or goes.
pub fn set_cells(bytes: &[u8], edits: &[CellEdit]) -> Result<Vec<u8>> {
    let mut pkg = Package::read(bytes, &Limits::default())?;
    let main = pkg
        .related_part("/", bo_opc::REL_OFFICE_DOCUMENT)?
        .ok_or_else(|| BinaryError::Missing("workbook part".into()))?;
    let rels = pkg.relationships(&main)?;
    let mut parts: Vec<(String, String)> = Vec::new();
    let book = pkg
        .part(&main)
        .ok_or_else(|| BinaryError::Missing(main.clone()))?;
    for rec in records(&book.data).filter(|r| r.typ == BRT_BUNDLE_SH) {
        let (id, used) = wide_string(rec.data, 8)?;
        let (name, _) = wide_string(rec.data, 8 + used)?;
        if let Some(r) = rels.iter().find(|r| r.id == id) {
            parts.push((name, bo_opc::resolve_target(&main, &r.target)));
        }
    }
    let mut by_sheet: BTreeMap<&str, Edits<'_>> = BTreeMap::new();
    for e in edits {
        by_sheet
            .entry(&e.sheet)
            .or_default()
            .insert((e.row, e.col), e);
    }
    for (name, cells) in by_sheet {
        let part = parts
            .iter()
            .find(|(n, _)| n == name)
            .and_then(|(_, p)| pkg.part(p))
            .ok_or_else(|| BinaryError::Missing(name.to_owned()))?;
        let (part, data) = (part.name.clone(), sheet_part(&part.data, cells)?);
        pkg.put_part(&part, data);
    }
    Ok(pkg.write()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xlsb::read_xlsb;
    use crate::xlsb::tests::sample_xlsb;

    fn edit(row: u32, col: u32, value: CellValue, formula: bool) -> CellEdit {
        CellEdit {
            sheet: "Dữ liệu".into(),
            row,
            col,
            value,
            formula,
        }
    }

    #[test]
    fn new_values_go_in_and_all_else_stays() {
        let number = CellValue::Number;
        let edits = [
            edit(0, 0, number(2.5), false),
            edit(0, 1, CellValue::Text("mới".into()), false),
            edit(0, 5, number(9.0), false),
            edit(2, 1, number(4.0), false),
            edit(4, 3, number(9.5), true),
            edit(4, 4, CellValue::Text("amới".into()), true),
            edit(7, 0, CellValue::Bool(true), false),
            edit(8, 0, CellValue::Empty, false),
        ];
        let was = sample_with_sheet_data();
        let bytes = set_cells(&was, &edits).unwrap();
        let (old, new) = (read_xlsb(&was).unwrap(), read_xlsb(&bytes).unwrap());
        let at = |w: &crate::Workbook, r: u32, c: u32| {
            (w.sheets[0].cells.iter())
                .find(|x| (x.row, x.col) == (r, c))
                .map(|x| (x.value.clone(), x.formula.clone(), x.style))
        };
        for e in &edits {
            let got = at(&new, e.row, e.col);
            if e.value == CellValue::Empty {
                assert_eq!(got, None);
                continue;
            }
            let (value, formula, style) = got.unwrap();
            assert_eq!(value, e.value);
            assert_eq!(formula.is_some(), e.formula);
            if let Some((_, f, s)) = at(&old, e.row, e.col) {
                assert_eq!((formula, style), (f, s));
            }
        }
        assert_eq!(at(&new, 4, 2), at(&old, 4, 2));
        assert_eq!(new.sheets[0].cells.len(), old.sheets[0].cells.len() + 3);
        // Records in the order of rows and columns.
        let places: Vec<_> = (new.sheets[0].cells.iter())
            .map(|c| (c.row, c.col))
            .collect();
        assert!(places.windows(2).all(|w| w[0] < w[1]), "{places:?}");
    }

    #[test]
    fn a_formula_is_not_typed_over() {
        let was = sample_with_sheet_data();
        assert!(set_cells(&was, &[edit(4, 3, CellValue::Number(1.0), false)]).is_err());
        assert!(set_cells(&was, &[edit(0, 0, CellValue::Number(1.0), true)]).is_err());
    }

    /// The sample with its rows where a sheet of a file has them.
    fn sample_with_sheet_data() -> Vec<u8> {
        let mut pkg = Package::read(&sample_xlsb(), &Limits::default()).unwrap();
        let name = "/xl/worksheets/sheet1.bin";
        let rows = pkg.part(name).unwrap().data.clone();
        let mut b = record(BRT_BEGIN_SHEET_DATA, &[]);
        b.extend(rows);
        b.extend(record(BRT_END_SHEET_DATA, &[]));
        pkg.put_part(name, b);
        pkg.write().unwrap()
    }
}
