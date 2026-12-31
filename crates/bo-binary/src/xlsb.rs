//! Excel binary workbooks (`.xlsb`, [MS-XLSB]).
//!
//! An OPC package whose parts are BIFF12 record streams (§2.1.4): the
//! workbook part (BrtBundleSh, BrtWbProp, BrtExternSheet, BrtName), shared
//! strings (BrtSSTItem), styles (BrtFmt, BrtXF inside BrtBeginCellXFs) and one
//! part per worksheet (BrtRowHdr + BrtCell* / BrtFmla* records).

use crate::bytes::{f64_at, slice, u16_at, u32_at, u8_at, utf16};
use crate::look::{SharedText, MAX_BLANKS, MAX_COLS, MAX_ROWS, MAX_RUNS};
use crate::sheet::{
    error_text, rk_to_f64, Cell, CellValue, DefinedName, Lost, Workbook, Worksheet,
};
use crate::xls_formula::{builtin_name, formula_to_text_with, ptg_exp, Dialect, FormulaCtx};
use crate::xlsb_look::{read_frame, read_styles, Look};
use crate::{malformed, BinaryError, Result};
use bo_model::sheet::{CellRef, Comment, SheetState, TextRun};
use bo_opc::{Limits, Package, Relationship, TargetMode};
use std::collections::HashSet;

/// Maximum number of cells read from one workbook.
pub const MAX_CELLS: usize = 20_000_000;

// [MS-XLSB] §2.3 record types.
pub(crate) const BRT_ROW_HDR: u32 = 0;
pub(crate) const BRT_CELL_BLANK: u32 = 1;
const BRT_CELL_RK: u32 = 2;
pub(crate) const BRT_CELL_ERROR: u32 = 3;
pub(crate) const BRT_CELL_BOOL: u32 = 4;
pub(crate) const BRT_CELL_REAL: u32 = 5;
pub(crate) const BRT_CELL_ST: u32 = 6;
const BRT_CELL_ISST: u32 = 7;
pub(crate) const BRT_FMLA_STRING: u32 = 8;
pub(crate) const BRT_FMLA_NUM: u32 = 9;
pub(crate) const BRT_FMLA_BOOL: u32 = 10;
pub(crate) const BRT_FMLA_ERROR: u32 = 11;
const BRT_SST_ITEM: u32 = 19;
const BRT_NAME: u32 = 39;
pub(crate) const BRT_FMT: u32 = 44;
pub(crate) const BRT_XF: u32 = 47;
const BRT_WB_PROP: u32 = 153;
pub(crate) const BRT_BUNDLE_SH: u32 = 156;
const BRT_EXTERN_SHEET: u32 = 362;
const BRT_ARR_FMLA: u32 = 426;
const BRT_SHR_FMLA: u32 = 427;
pub(crate) const BRT_CELL_R_STRING: u32 = 62;
const BRT_BOOK_VIEW: u32 = 158;
const BRT_COMMENT_AUTHOR: u32 = 632;
const BRT_BEGIN_COMMENT: u32 = 635;
const BRT_COMMENT_TEXT: u32 = 637;

/// One BIFF12 record.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rec<'a> {
    pub typ: u32,
    pub data: &'a [u8],
}

/// Iterate BIFF12 records (§2.1.4: variable-length type and size, 7 bits per byte).
pub(crate) fn records(b: &[u8]) -> impl Iterator<Item = Rec<'_>> + '_ {
    let mut p = 0usize;
    std::iter::from_fn(move || {
        let mut typ = 0u32;
        for k in 0..2 {
            let byte = *b.get(p)?;
            p += 1;
            typ |= u32::from(byte & 0x7F) << (7 * k);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let mut len = 0usize;
        for k in 0..4 {
            let byte = *b.get(p)?;
            p += 1;
            len |= usize::from(byte & 0x7F) << (7 * k);
            if byte & 0x80 == 0 {
                break;
            }
        }
        let data = b.get(p..p.checked_add(len)?)?;
        p += len;
        Some(Rec { typ, data })
    })
}

/// Encode one BIFF12 record (§2.1.4).
pub(crate) fn record(typ: u32, data: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() + 6);
    if typ < 0x80 {
        v.push(typ as u8);
    } else {
        v.push((typ & 0x7F) as u8 | 0x80);
        v.push((typ >> 7) as u8);
    }
    let mut len = data.len();
    loop {
        let b = (len & 0x7F) as u8;
        len >>= 7;
        if len == 0 {
            v.push(b);
            break;
        }
        v.push(b | 0x80);
    }
    v.extend_from_slice(data);
    v
}

/// §2.5.166 XLWideString: cch (4 bytes) + UTF-16 characters. Returns (text, bytes used).
pub(crate) fn wide_string(d: &[u8], off: usize) -> Result<(String, usize)> {
    let cch = u32_at(d, off)? as usize;
    if cch == 0xFFFF_FFFF {
        // XLNullableWideString null value
        return Ok((String::new(), 4));
    }
    let bytes = cch
        .checked_mul(2)
        .ok_or_else(|| malformed("string length overflow"))?;
    Ok((utf16(slice(d, off + 4, bytes)?), 4 + bytes))
}

/// Read an `.xlsb` workbook.
pub fn read_xlsb(bytes: &[u8]) -> Result<Workbook> {
    let pkg = Package::read(bytes, &Limits::default())?;
    read_xlsb_package(&pkg)
}

/// Read an `.xlsb` workbook from an opened package.
pub fn read_xlsb_package(pkg: &Package) -> Result<Workbook> {
    let wb_name = pkg
        .related_part("/", bo_opc::REL_OFFICE_DOCUMENT)?
        .ok_or_else(|| BinaryError::Missing("workbook part".into()))?;
    let wb_data = &pkg
        .part(&wb_name)
        .ok_or_else(|| BinaryError::Missing(wb_name.clone()))?
        .data;
    let rels = pkg.relationships(&wb_name)?;
    let target_of = |id: &str| {
        rels.iter()
            .find(|r| r.id == id)
            .map(|r| bo_opc::resolve_target(&wb_name, &r.target))
    };
    let by_type = |suffix: &str| {
        rels.iter()
            .find(|r| r.rel_type.ends_with(suffix))
            .and_then(|r| pkg.part(&bo_opc::resolve_target(&wb_name, &r.target)))
    };

    let mut wb = Workbook {
        has_macros: pkg
            .parts()
            .iter()
            .any(|p| p.name.to_ascii_lowercase().ends_with("vbaproject.bin")),
        ..Workbook::default()
    };
    let mut ctx = FormulaCtx::default();
    // (name, state, part name, chart sheet)
    let mut sheets: Vec<(String, u32, Option<String>, bool)> = Vec::new();
    // iTabId of each: what slicers and timelines know a sheet by.
    let mut ids: Vec<u32> = Vec::new();
    let mut raw_names: Vec<RawName> = Vec::new();
    let mut guard = crate::protect::BookProtection::default();
    let mut caches: Vec<(u32, String)> = Vec::new();
    for rec in records(wb_data) {
        let d = rec.data;
        match rec.typ {
            // §2.4.304 BrtWbProp: f1904 is bit 0
            BRT_WB_PROP => wb.date1904 = u32_at(d, 0).unwrap_or(0) & 1 != 0,
            // §2.4.302 BrtBundleSh
            BRT_BUNDLE_SH => {
                let hs = u32_at(d, 0)?;
                let (rel_id, used) = wide_string(d, 8)?;
                let (name, _) = wide_string(d, 8 + used)?;
                let is_chart =
                    (rels.iter()).any(|r| r.id == rel_id && r.rel_type.ends_with("/chartsheet"));
                sheets.push((name, hs, target_of(&rel_id), is_chart));
                ids.push(u32_at(d, 4)?);
            }
            // BrtBeginPivotCacheID
            386 => {
                if let (Ok(id), Ok((rel_id, _))) = (u32_at(d, 0), wide_string(d, 4)) {
                    caches.push((id, rel_id));
                }
            }
            // BrtBookProtection, BrtBookProtectionIso
            534 | 677 => {
                let _ = guard.xlsb(rec.typ, d);
            }
            // BrtBookView: the window (16 bytes), the width of the tabs, first tab, active tab.
            BRT_BOOK_VIEW => wb.active = u32_at(d, 24).unwrap_or(0),
            // §2.4.? BrtExternSheet: cXti then Xti (iSupBook, firstSheet, lastSheet)
            BRT_EXTERN_SHEET => {
                let n = u32_at(d, 0)? as usize;
                for k in 0..n.min(65_536) {
                    let o = 4 + 12 * k;
                    let (Ok(s), Ok(a), Ok(b)) = (u32_at(d, o), u32_at(d, o + 4), u32_at(d, o + 8))
                    else {
                        break;
                    };
                    ctx.xti.push((s, a as i32, b as i32));
                }
            }
            // §2.4.? BrtName: flags (4), chKey (1), itab (4), name, NameParsedFormula
            BRT_NAME => match parse_name(d) {
                Ok(n) => {
                    ctx.names.push(n.name.clone());
                    raw_names.push(n);
                }
                Err(_) => ctx.names.push("#NAME?".into()),
            },
            _ => {}
        }
    }
    ctx.sheet_names = sheets.iter().map(|s| s.0.clone()).collect();
    let look = read_styles(by_type("/styles").map_or(&[][..], |p| &p.data));
    let dxfs = look.styles.dxfs.len();
    // Before any formula: one may name a table of a later sheet.
    let mut tables = Vec::new();
    for (i, (_, _, target, _)) in sheets.iter().enumerate() {
        for part in target.iter().flat_map(|t| related_parts(pkg, t, "/table")) {
            match pkg
                .part(&part)
                .map(|p| crate::xlsb_table::read(&p.data, dxfs))
            {
                Some(Ok(t)) => {
                    ctx.lists.push(t.list_ref());
                    tables.push((i, t));
                }
                _ => {
                    wb.lost.insert(Lost::Tables);
                }
            }
        }
    }
    // The parts are in any order; the numbers are those of making them.
    tables.sort_by_key(|(sheet, t)| (*sheet, t.list_ref().id));
    for (id, rel_id) in caches {
        // One that is not read: the tables over it are missing, which says enough.
        if let Some(name) = target_of(&rel_id) {
            let _ = wb.pivots.cache(pkg, id, &name);
        }
    }
    for (i, (_, _, target, _)) in sheets.iter().enumerate() {
        for part in target
            .iter()
            .flat_map(|t| related_parts(pkg, t, "/pivotTable"))
        {
            if wb.pivots.table(pkg, i, &part, dxfs).is_err() {
                wb.lost.insert(Lost::PivotTables);
            }
        }
    }

    if wb.slicers.caches(pkg, &wb_name).is_err() {
        wb.lost.insert(Lost::Slicers);
    }
    for (i, (_, _, target, _)) in sheets.iter().enumerate() {
        let Some(target) = target else {
            continue;
        };
        if wb.slicers.sheet(pkg, i, target).is_err() {
            wb.lost.insert(Lost::Slicers);
        }
    }
    if rels.iter().any(|r| r.rel_type.ends_with("/connections")) {
        wb.lost.insert(Lost::Connections);
    }

    let sst: Vec<SharedText> = by_type("/sharedStrings")
        .map(|p| {
            records(&p.data)
                .filter(|r| r.typ == BRT_SST_ITEM)
                .map(|r| rich_str(r.data, 0).unwrap_or_default())
                .collect()
        })
        .unwrap_or_default();
    wb.theme = by_type("/theme").map(|p| p.data.clone());
    wb.persons = by_type("/person").map(|p| p.data.clone());

    let mut budget = Budget {
        text: Some(crate::MAX_SHARED_TEXT),
        cells: MAX_CELLS,
        blanks: MAX_BLANKS,
        runs: MAX_RUNS,
    };
    let types = pkg.content_types().unwrap_or_default();
    let mut seen = HashSet::new();
    for ((name, state, target, is_chart), id) in sheets.into_iter().zip(ids) {
        let mut ws = Worksheet {
            name,
            hidden: state != 0,
            ..Worksheet::default()
        };
        // Chart sheets and missing parts produce an empty sheet.
        let part = (target.as_deref()).filter(|t| !is_chart && seen.insert((*t).to_owned()));
        if let Some(part) = part.and_then(|t| pkg.part(t)) {
            let sheet_rels = pkg.relationships(&part.name).unwrap_or_default();
            let (frame, lost) = read_frame(&part.data, &sheet_rels, &look, &ctx);
            ws.frame = frame;
            wb.lost.extend(lost);
            wb.lost.extend(lost_parts(&sheet_rels));
            let drawing = sheet_rels
                .iter()
                .find(|r| r.rel_type.ends_with("/drawing") && r.mode == TargetMode::Internal);
            if let Some(r) = drawing {
                let name = bo_opc::resolve_target(&part.name, &r.target);
                ws.drawing = crate::xlsb_parts::drawing(pkg, &types, &name);
            }
            let related = |kind: &str| {
                let of = |r: &&Relationship| {
                    r.rel_type.ends_with(kind) && r.mode == TargetMode::Internal
                };
                let r = sheet_rels.iter().find(of)?;
                pkg.part(&bo_opc::resolve_target(&part.name, &r.target))
            };
            if let Some(p) = related("/comments") {
                ws.frame.comments = read_comments(&p.data, &look, &mut budget);
                ws.note_boxes = related("/vmlDrawing").map(|p| p.data.clone());
                ws.threads = related("/threadedComment").map(|p| p.data.clone());
            }
            let cells = parse_sheet(&part.data, &ctx, &sst, &look, &mut budget);
            if budget.text.is_none() {
                return Err(malformed("too much text"));
            }
            if let Ok(cells) = cells {
                ws.cells = cells;
            }
        }
        if is_chart {
            ws.chart_sheet = true;
            let names = target
                .iter()
                .flat_map(|t| related_parts(pkg, t, "/drawing"));
            let mut drawings = names.map(|n| crate::xlsb_parts::drawing(pkg, &types, &n));
            ws.drawing = drawings.next().unwrap_or_default();
            if ws.drawing.is_empty() {
                wb.lost.insert(Lost::Charts);
            }
            // BrtCsProp: flags, the colour of the tab.
            let part = target.as_deref().and_then(|t| pkg.part(t));
            let rec = part.and_then(|p| records(&p.data).find(|r| r.typ == 651));
            ws.frame.props.tab_color = rec.and_then(|r| crate::xlsb_look::tab_color(r.data, 2));
        }
        ws.frame.sheet_id = id;
        ws.frame.state = match state {
            0 => SheetState::Visible,
            2 => SheetState::VeryHidden,
            _ => SheetState::Hidden,
        };
        wb.sheets.push(ws);
    }
    for (i, t) in tables {
        wb.sheets[i].frame.tables.push(t.finish(&ctx));
    }
    for n in raw_names {
        // fFunc, fProc: a function or a macro.
        if n.flags & 0x0A != 0 || n.name.starts_with("_xlfn") {
            continue;
        }
        wb.names.push(DefinedName {
            formula: formula_to_text_with(Dialect::Biff12, &n.rgce, &n.rgcb, &ctx, (0, 0)).ok(),
            name: n.name,
            sheet: n.sheet,
            builtin: n.flags & 0x20 != 0,
            hidden: n.flags & 0x01 != 0,
        });
    }
    wb.protection = guard.finish();
    wb.styles = look.styles;
    Ok(wb)
}

/// The parts of the kind `kind` a sheet names.
fn related_parts(pkg: &Package, sheet: &str, kind: &str) -> Vec<String> {
    let rels = pkg.relationships(sheet).unwrap_or_default();
    (rels.iter())
        .filter(|r| r.rel_type.ends_with(kind) && r.mode == TargetMode::Internal)
        .map(|r| bo_opc::resolve_target(sheet, &r.target))
        .collect()
}

/// What the parts of a sheet hold that is not read.
fn lost_parts(rels: &[Relationship]) -> Vec<Lost> {
    let mut out = Vec::new();
    for r in rels {
        let kind = r.rel_type.rsplit('/').next().unwrap_or_default();
        match kind {
            "control" | "ctrlProp" => out.push(Lost::Controls),
            _ => {}
        }
    }
    out
}

/// What may still be read from a workbook.
struct Budget {
    /// Bytes of shared strings copied into cells; `None`: one was left out.
    text: Option<usize>,
    cells: usize,
    blanks: usize,
    runs: usize,
}

/// §2.5.121 RichStr: flags, the text, then where fonts begin (position and font, 4 bytes each).
fn rich_str(d: &[u8], off: usize) -> Result<SharedText> {
    let flags = u8_at(d, off)?;
    let (text, used) = wide_string(d, off + 1)?;
    let at = off + 1 + used;
    let count = if flags & 1 != 0 {
        u32_at(d, at).unwrap_or(0).min(32_768) as usize
    } else {
        0
    };
    let cuts = (0..count)
        .map_while(|k| {
            let at = at + 4 + 4 * k;
            Some((u16_at(d, at).ok()?, u16_at(d, at + 2).ok()?))
        })
        .collect();
    Ok(SharedText { text, cuts })
}

/// The notes of a sheet: BrtCommentAuthor (§2.4.325), then of each note BrtBeginComment (author,
/// the cell as an UncheckedRfX) and BrtCommentText (RichStr). A damaged one is left out.
fn read_comments(b: &[u8], look: &Look, budget: &mut Budget) -> Vec<Comment> {
    let mut authors: Vec<String> = Vec::new();
    let mut out: Vec<Comment> = Vec::new();
    let mut open: Option<(String, CellRef)> = None;
    for Rec { typ, data: d } in records(b) {
        match typ {
            BRT_COMMENT_AUTHOR => {
                let name = wide_string(d, 0).map(|s| s.0);
                authors.push(name.unwrap_or_default());
            }
            BRT_BEGIN_COMMENT => {
                let read = || -> Result<(String, CellRef)> {
                    let author = authors.get(u32_at(d, 0)? as usize);
                    let (row, col) = (u32_at(d, 4)?, u32_at(d, 12)?);
                    if row >= 1_048_576 || col >= 16_384 {
                        return Err(malformed("a note outside the sheet"));
                    }
                    Ok((author.cloned().unwrap_or_default(), CellRef::new(row, col)))
                };
                open = read().ok();
            }
            BRT_COMMENT_TEXT => {
                let (Some((author, cell)), Ok(text)) = (open.take(), rich_str(d, 0)) else {
                    continue;
                };
                let Some(left) = budget.cells.checked_sub(1) else {
                    break;
                };
                budget.cells = left;
                let font = |f| look.styles.fonts.get(usize::from(f));
                let mut runs = text.runs(&mut budget.runs, font);
                if runs.is_empty() {
                    runs.push(TextRun {
                        text: text.text,
                        font: None,
                    });
                }
                out.push(Comment {
                    cell,
                    author,
                    text: runs,
                    note: None,
                });
            }
            _ => {}
        }
    }
    out
}

/// BrtName as in the file.
struct RawName {
    name: String,
    flags: u32,
    sheet: Option<u32>,
    rgce: Vec<u8>,
    rgcb: Vec<u8>,
}

fn parse_name(d: &[u8]) -> Result<RawName> {
    let flags = u32_at(d, 0)?;
    let itab = u32_at(d, 5)?;
    let (raw, used) = wide_string(d, 9)?;
    let name = if flags & 0x20 != 0 {
        // The whole name, or one character with its number as in .xls.
        let mut chars = raw.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c < ' ' => builtin_name(c as u8).to_owned(),
            _ => raw.trim_start_matches("_xlnm.").to_owned(),
        }
    } else {
        raw
    };
    let f = 9 + used;
    let cce = u32_at(d, f)? as usize;
    let rgce = slice(d, f + 4, cce)?.to_vec();
    let rgcb = match u32_at(d, f + 4 + cce) {
        Ok(cb) => slice(d, f + 8 + cce, cb as usize)
            .map(<[u8]>::to_vec)
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    Ok(RawName {
        name,
        flags,
        sheet: (itab != 0xFFFF_FFFF).then_some(itab),
        rgce,
        rgcb,
    })
}

/// A rectangle from BrtShrFmla / BrtArrFmla (RfX: rwFirst, rwLast, colFirst, colLast).
struct SharedFormula {
    r1: u32,
    r2: u32,
    c1: u32,
    c2: u32,
    rgce: Vec<u8>,
    rgcb: Vec<u8>,
    array: bool,
}

/// §2.5.? CellParsedFormula (BIFF12): cce (4), rgce, cb (4), rgcb.
fn parsed_formula(d: &[u8], off: usize) -> Result<(&[u8], &[u8])> {
    let cce = u32_at(d, off)? as usize;
    let rgce = slice(d, off + 4, cce)?;
    let rgcb = match u32_at(d, off + 4 + cce) {
        Ok(cb) => slice(d, off + 8 + cce, cb as usize).unwrap_or_default(),
        Err(_) => &[],
    };
    Ok((rgce, rgcb))
}

fn parse_sheet(
    b: &[u8],
    ctx: &FormulaCtx,
    sst: &[SharedText],
    look: &Look,
    budget: &mut Budget,
) -> Result<Vec<Cell>> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut row = 0u32;
    let mut shared: Vec<SharedFormula> = Vec::new();
    let mut pending: Vec<(usize, u32)> = Vec::new();
    for rec in records(b) {
        let d = rec.data;
        if rec.typ == BRT_ROW_HDR {
            row = u32_at(d, 0)?;
            continue;
        }
        if matches!(rec.typ, BRT_SHR_FMLA | BRT_ARR_FMLA) {
            let (r1, r2, c1, c2) = (u32_at(d, 0)?, u32_at(d, 4)?, u32_at(d, 8)?, u32_at(d, 12)?);
            // BrtArrFmla has a 1-byte flags field before the formula.
            let off = if rec.typ == BRT_ARR_FMLA { 17 } else { 16 };
            if let Ok((rgce, rgcb)) = parsed_formula(d, off) {
                shared.push(SharedFormula {
                    r1,
                    r2,
                    c1,
                    c2,
                    rgce: rgce.to_vec(),
                    rgcb: rgcb.to_vec(),
                    array: rec.typ == BRT_ARR_FMLA,
                });
            }
            continue;
        }
        if !(BRT_CELL_BLANK..=BRT_FMLA_ERROR).contains(&rec.typ) && rec.typ != BRT_CELL_R_STRING {
            continue;
        }
        // §2.5.9 Cell: column (4) + iStyleRef (24 bits) + flags (8 bits)
        let col = u32_at(d, 0)?;
        // A damaged record outside the sheet (§2.2.1: 1 048 576 rows, 16 384 columns).
        if row >= MAX_ROWS || col >= MAX_COLS {
            continue;
        }
        let style = u32_at(d, 4)? & 0x00FF_FFFF;
        let mut runs = Vec::new();
        let mut shared_text = |s: &SharedText| {
            budget.text = budget.text.and_then(|t| t.checked_sub(s.text.len()));
            if budget.text.is_none() {
                return CellValue::Empty;
            }
            runs = s.runs(&mut budget.runs, |f| look.styles.fonts.get(usize::from(f)));
            CellValue::Text(s.text.clone())
        };
        let (value, formula_at) = match rec.typ {
            BRT_CELL_BLANK => {
                let Some(left) = budget.blanks.checked_sub(1) else {
                    continue;
                };
                budget.blanks = left;
                (CellValue::Empty, None)
            }
            BRT_CELL_R_STRING => (shared_text(&rich_str(d, 8)?), None),
            BRT_CELL_RK => (CellValue::Number(rk_to_f64(u32_at(d, 8)?)), None),
            BRT_CELL_ERROR => (CellValue::Error(error_text(u8_at(d, 8)?)), None),
            BRT_CELL_BOOL => (CellValue::Bool(u8_at(d, 8)? != 0), None),
            BRT_CELL_REAL => (CellValue::Number(f64_at(d, 8)?), None),
            BRT_CELL_ST => (CellValue::Text(wide_string(d, 8)?.0), None),
            BRT_CELL_ISST => (
                (sst.get(u32_at(d, 8)? as usize))
                    .map_or_else(|| CellValue::Text(String::new()), shared_text),
                None,
            ),
            BRT_FMLA_STRING => {
                let (s, used) = wide_string(d, 8)?;
                (CellValue::Text(s), Some(8 + used + 2))
            }
            BRT_FMLA_NUM => (CellValue::Number(f64_at(d, 8)?), Some(18)),
            BRT_FMLA_BOOL => (CellValue::Bool(u8_at(d, 8)? != 0), Some(11)),
            _ => (CellValue::Error(error_text(u8_at(d, 8)?)), Some(11)),
        };
        budget.cells = (budget.cells.checked_sub(1)).ok_or_else(|| malformed("too many cells"))?;
        let mut cell = Cell {
            row,
            col,
            value,
            formula: None,
            array: None,
            style: look.style(style),
            runs,
        };
        if let Some(off) = formula_at {
            if let Ok((rgce, rgcb)) = parsed_formula(d, off) {
                if let Some((r, _)) = ptg_exp(rgce, Dialect::Biff12) {
                    pending.push((cells.len(), r));
                } else {
                    cell.formula =
                        formula_to_text_with(Dialect::Biff12, rgce, rgcb, ctx, (row, col)).ok();
                }
            }
        }
        cells.push(cell);
    }
    for (idx, r) in pending {
        let (row, col) = (cells[idx].row, cells[idx].col);
        if let Some(f) = shared
            .iter()
            .find(|f| f.r1 == r && (f.r1..=f.r2).contains(&row) && (f.c1..=f.c2).contains(&col))
        {
            if f.array {
                // The first cell of an array has the formula, the others only their values.
                if (row, col) != (f.r1, f.c1) {
                    continue;
                }
                cells[idx].array = Some([f.r1, f.r2, f.c1, f.c2]);
            }
            cells[idx].formula =
                formula_to_text_with(Dialect::Biff12, &f.rgce, &f.rgcb, ctx, (row, col)).ok();
        }
    }
    Ok(cells)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) use super::record as brt;

    pub fn ws(s: &str) -> Vec<u8> {
        let units: Vec<u16> = s.encode_utf16().collect();
        let mut v = (units.len() as u32).to_le_bytes().to_vec();
        for u in units {
            v.extend(u.to_le_bytes());
        }
        v
    }

    fn cell(col: u32, style: u32) -> Vec<u8> {
        let mut v = col.to_le_bytes().to_vec();
        v.extend(style.to_le_bytes());
        v
    }

    fn fmla(rgce: &[u8]) -> Vec<u8> {
        let mut v = (rgce.len() as u32).to_le_bytes().to_vec();
        v.extend_from_slice(rgce);
        v.extend(0u32.to_le_bytes());
        v
    }

    pub fn sample_xlsb() -> Vec<u8> {
        let mut wbb = brt(BRT_WB_PROP, &1u32.to_le_bytes());
        let mut bs = 0u32.to_le_bytes().to_vec();
        bs.extend(1u32.to_le_bytes());
        bs.extend(ws("rId1"));
        bs.extend(ws("Dữ liệu"));
        wbb.extend(brt(BRT_BUNDLE_SH, &bs));
        let mut bs = 1u32.to_le_bytes().to_vec();
        bs.extend(2u32.to_le_bytes());
        bs.extend(ws("rId9"));
        bs.extend(ws("Ẩn"));
        wbb.extend(brt(BRT_BUNDLE_SH, &bs));
        let mut xs = 1u32.to_le_bytes().to_vec();
        xs.extend([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        wbb.extend(brt(BRT_EXTERN_SHEET, &xs));

        let mut sst = Vec::new();
        for s in ["xin chào", "two"] {
            let mut d = vec![0u8];
            d.extend(ws(s));
            sst.extend(brt(BRT_SST_ITEM, &d));
        }

        let mut sty = Vec::new();
        let mut f = 170u16.to_le_bytes().to_vec();
        f.extend(ws("#,##0.0"));
        sty.extend(brt(BRT_FMT, &f));
        sty.extend(brt(617, &1u32.to_le_bytes()));
        for ifmt in [0u16, 170] {
            let mut x = 0u16.to_le_bytes().to_vec();
            x.extend(ifmt.to_le_bytes());
            x.extend([0u8; 12]);
            sty.extend(brt(BRT_XF, &x));
        }
        sty.extend(brt(618, &[]));

        let mut sh = brt(BRT_ROW_HDR, &[0; 17]);
        let mut c = cell(0, 1);
        c.extend(1234.5f64.to_le_bytes());
        sh.extend(brt(BRT_CELL_REAL, &c));
        let mut c = cell(1, 0);
        c.extend(0u32.to_le_bytes());
        sh.extend(brt(BRT_CELL_ISST, &c));
        let mut c = cell(2, 0);
        c.extend(((7u32 << 2) | 2).to_le_bytes());
        sh.extend(brt(BRT_CELL_RK, &c));
        let mut row = 4u32.to_le_bytes().to_vec();
        row.extend([0u8; 13]);
        sh.extend(brt(BRT_ROW_HDR, &row));
        let mut c = cell(0, 0);
        c.push(1);
        sh.extend(brt(BRT_CELL_BOOL, &c));
        let mut c = cell(1, 0);
        c.push(0x2A);
        sh.extend(brt(BRT_CELL_ERROR, &c));
        let mut c = cell(2, 0);
        c.extend(ws("inline"));
        sh.extend(brt(BRT_CELL_ST, &c));
        // D5 = SUM(A1:C1) → BrtFmlaNum
        let mut rgce = vec![0x25];
        for v in [0u32, 0] {
            rgce.extend(v.to_le_bytes());
        }
        rgce.extend(0xC000u16.to_le_bytes());
        rgce.extend(0xC002u16.to_le_bytes());
        rgce.extend([0x42, 1, 4, 0]);
        let mut c = cell(3, 0);
        c.extend(1241.5f64.to_le_bytes());
        c.extend(0u16.to_le_bytes());
        c.extend(fmla(&rgce));
        sh.extend(brt(BRT_FMLA_NUM, &c));
        // E5 = "a"&B1 → BrtFmlaString
        let mut rgce = vec![0x17, 1, 0, b'a', 0];
        rgce.push(0x24);
        rgce.extend(0u32.to_le_bytes());
        rgce.extend(0xC001u16.to_le_bytes());
        rgce.push(0x08);
        let mut c = cell(4, 0);
        c.extend(ws("axin chào"));
        c.extend(0u16.to_le_bytes());
        c.extend(fmla(&rgce));
        sh.extend(brt(BRT_FMLA_STRING, &c));

        let mut pkg = Package::new();
        let ct = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="bin" ContentType="application/vnd.ms-excel.sheet.binary.macroEnabled.main"/></Types>"#;
        pkg.put_part("/[Content_Types].xml", ct.as_bytes().to_vec());
        pkg.put_part("/_rels/.rels", br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.bin"/></Relationships>"#.to_vec());
        pkg.put_part("/xl/_rels/workbook.bin.rels", br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.bin"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.bin"/><Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.bin"/></Relationships>"#.to_vec());
        pkg.put_part("/xl/workbook.bin", wbb);
        pkg.put_part("/xl/sharedStrings.bin", sst);
        pkg.put_part("/xl/styles.bin", sty);
        pkg.put_part("/xl/worksheets/sheet1.bin", sh);
        pkg.write().unwrap()
    }

    #[test]
    fn record_header_encoding() {
        let mut b = brt(617, &[9; 200]);
        b.extend(brt(3, &[]));
        let recs: Vec<_> = records(&b).collect();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].typ, 617);
        assert_eq!(recs[0].data.len(), 200);
        assert_eq!(recs[1].typ, 3);
        // truncated stream ends the iteration
        assert_eq!(records(&b[..10]).count(), 0);
    }

    #[test]
    fn reads_sample() {
        let wb = read_xlsb(&sample_xlsb()).unwrap();
        assert!(wb.date1904);
        assert!(!wb.has_macros);
        assert_eq!(wb.sheets.len(), 2);
        assert_eq!(wb.sheets[0].name, "Dữ liệu");
        assert!(!wb.sheets[0].hidden);
        assert!(wb.sheets[1].hidden);
        assert_eq!(wb.sheets[1].cells, Vec::new());
        let s = &wb.sheets[0];
        let get = |r, c| s.cells.iter().find(|x| x.row == r && x.col == c).unwrap();
        assert_eq!(get(0, 0).value, CellValue::Number(1234.5));
        assert_eq!(wb.number_format(get(0, 0)), Some("#,##0.0"));
        assert_eq!(get(0, 1).value, CellValue::Text("xin chào".into()));
        assert_eq!(get(0, 2).value, CellValue::Number(7.0));
        assert_eq!(get(4, 0).value, CellValue::Bool(true));
        assert_eq!(get(4, 1).value, CellValue::Error("#N/A".into()));
        assert_eq!(get(4, 2).value, CellValue::Text("inline".into()));
        assert_eq!(get(4, 3).formula.as_deref(), Some("SUM(A1:C1)"));
        assert_eq!(get(4, 3).value, CellValue::Number(1241.5));
        assert_eq!(get(4, 4).formula.as_deref(), Some("\"a\"&B1"));
        assert_eq!(get(4, 4).value, CellValue::Text("axin chào".into()));
    }

    #[test]
    fn cells_outside_the_sheet_are_left_out() {
        let row = |r: u32| brt(BRT_ROW_HDR, &r.to_le_bytes());
        let number = |c: u32| {
            let mut d = c.to_le_bytes().to_vec();
            d.extend(0u32.to_le_bytes());
            d.extend(1.0f64.to_le_bytes());
            brt(BRT_CELL_REAL, &d)
        };
        let mut b = Vec::new();
        for r in [0, MAX_ROWS - 1, MAX_ROWS, u32::MAX] {
            b.extend(row(r));
            for c in [0, MAX_COLS - 1, MAX_COLS, u32::MAX] {
                b.extend(number(c));
            }
        }
        let mut budget = Budget {
            text: Some(1000),
            cells: 1000,
            blanks: 1000,
            runs: 1000,
        };
        let look = read_styles(&[]);
        let cells = parse_sheet(&b, &FormulaCtx::default(), &[], &look, &mut budget).unwrap();
        let at: Vec<_> = cells.iter().map(|c| (c.row, c.col)).collect();
        let (r, c) = (MAX_ROWS - 1, MAX_COLS - 1);
        assert_eq!(at, [(0, 0), (0, c), (r, 0), (r, c)]);
    }

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..2048)) {
            let ctx = FormulaCtx::default();
            let mut budget = Budget { text: Some(1000), cells: 1000, blanks: 1000, runs: 1000 };
            let _ = parse_sheet(&data, &ctx, &[], &read_styles(&data), &mut budget);
            let _ = read_xlsb(&data);
        }
    }
}
