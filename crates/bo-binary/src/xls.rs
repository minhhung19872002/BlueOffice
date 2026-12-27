//! Excel 97–2003 workbooks ([MS-XLS] BIFF8).
//!
//! The `Workbook` stream holds the globals substream (§2.1.7.20.3: BoundSheet8,
//! SST, Format, XF, Date1904, SupBook/ExternSheet/ExternName, Lbl) followed by
//! one substream per sheet (§2.1.7.20.5) located through `BoundSheet8.lbPlyPos`.

use crate::bytes::{f64_at, latin1, slice, u16_at, u32_at, u8_at, utf16};
use crate::look::{cut_runs, from_palette, SharedText, MAX_BLANKS, MAX_RUNS};
use crate::protect::BookProtection;
use crate::sheet::{
    error_text, rk_to_f64, Cell, CellValue, DefinedName, Lost, Note, NoteShape, Workbook, Worksheet,
};
use crate::xls_formula::{builtin_name, formula_to_text, ptg_exp, FormulaCtx};
use crate::xls_links::Links;
use crate::xls_look::{read_frame, Look, RawLook};
use crate::{malformed, xls_draw, BinaryError, Cfb, Result};
use bo_model::sheet::{CellRange, SheetColor, SheetState, TextRun, INDEXED_COLORS};
use std::collections::{BTreeSet, HashMap};

/// Maximum number of cells read from one workbook (guards decompression-bomb style inputs).
pub const MAX_CELLS: usize = 20_000_000;
/// Maximum number of shared strings.
const MAX_SST: usize = 10_000_000;
/// Maximum nesting of BOF/EOF substreams inside a sheet (embedded charts).
const MAX_SUBSTREAM_DEPTH: usize = 8;

// [MS-XLS] §2.3 record numbers.
pub(crate) const BOF: u16 = 0x0809;
pub(crate) const EOF: u16 = 0x000A;
pub(crate) const CONTINUE: u16 = 0x003C;
const FILEPASS: u16 = 0x002F;
const BOUNDSHEET8: u16 = 0x0085;
const SST: u16 = 0x00FC;
pub(crate) const FONT: u16 = 0x0031;
const FORMAT: u16 = 0x041E;
pub(crate) const XF: u16 = 0x00E0;
const DATE1904: u16 = 0x0022;
const SUPBOOK: u16 = 0x01AE;
const EXTERNNAME: u16 = 0x0023;
const EXTERNSHEET: u16 = 0x0017;
const XCT: u16 = 0x0059;
const CRN: u16 = 0x005A;
const LBL: u16 = 0x0018;
const BLANK: u16 = 0x0201;
const MULBLANK: u16 = 0x00BE;
const NUMBER: u16 = 0x0203;
const RK: u16 = 0x027E;
const MULRK: u16 = 0x00BD;
const LABELSST: u16 = 0x00FD;
const LABEL: u16 = 0x0204;
const RSTRING: u16 = 0x00D6;
const BOOLERR: u16 = 0x0205;
const FORMULA: u16 = 0x0006;
const STRING: u16 = 0x0207;
const SHRFMLA: u16 = 0x04BC;
const ARRAY: u16 = 0x0221;
const NOTE: u16 = 0x001C;
pub(crate) const OBJ: u16 = 0x005D;
const MSO_DRAWING_GROUP: u16 = 0x00EB;
const MSO_DRAWING: u16 = 0x00EC;
const TXO: u16 = 0x01B6;

/// Read an `.xls` (BIFF8) workbook.
pub fn read_xls(bytes: &[u8]) -> Result<Workbook> {
    let mut cfb = Cfb::open(bytes)?;
    let has_vba = cfb.has_storage("/_VBA_PROJECT_CUR");
    let stream = if cfb.has("/Workbook") {
        cfb.read("/Workbook")?
    } else if cfb.has("/Book") {
        return Err(BinaryError::Unsupported(
            "BIFF5/BIFF7 workbooks (Excel 5.0/95)".into(),
        ));
    } else {
        return Err(BinaryError::Missing("Workbook".into()));
    };
    let mut wb = parse_with(&stream, &mut |id| {
        cfb.read(&format!("/_SX_DB_CUR/{id:04X}")).ok()
    })?;
    wb.has_macros |= has_vba;
    Ok(wb)
}

/// One BIFF record.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rec<'a> {
    pub typ: u16,
    pub data: &'a [u8],
}

/// Iterate records from `pos`; stops at the first truncated header.
pub(crate) fn records(stream: &[u8], pos: usize) -> impl Iterator<Item = Rec<'_>> + '_ {
    let mut p = pos;
    std::iter::from_fn(move || {
        let typ = u16_at(stream, p).ok()?;
        let len = u16_at(stream, p + 2).ok()? as usize;
        let data = stream.get(p + 4..p + 4 + len)?;
        p += 4 + len;
        Some(Rec { typ, data })
    })
}

/// A reader over a record followed by its CONTINUE records, implementing the
/// string-splitting rule of [MS-XLS] §2.1.7.20.2 (each continued character
/// array starts with a fresh `fHighByte` flag byte).
struct Segments<'a> {
    segs: Vec<&'a [u8]>,
    si: usize,
    pos: usize,
}

impl Segments<'_> {
    fn advance(&mut self) -> bool {
        while self.si < self.segs.len() && self.pos >= self.segs[self.si].len() {
            self.si += 1;
            self.pos = 0;
        }
        self.si < self.segs.len()
    }

    fn byte(&mut self) -> Result<u8> {
        if !self.advance() {
            return Err(malformed("SST truncated"));
        }
        let b = self.segs[self.si][self.pos];
        self.pos += 1;
        Ok(b)
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes([
            self.byte()?,
            self.byte()?,
            self.byte()?,
            self.byte()?,
        ]))
    }

    fn skip(&mut self, mut n: usize) -> Result<()> {
        while n > 0 {
            if !self.advance() {
                return Err(malformed("SST truncated"));
            }
            let avail = self.segs[self.si].len() - self.pos;
            let k = avail.min(n);
            self.pos += k;
            n -= k;
        }
        Ok(())
    }

    /// Characters of an XLUnicodeRichExtendedString (§2.5.293).
    fn chars(&mut self, cch: usize, mut high: bool) -> Result<String> {
        let mut units: Vec<u16> = Vec::with_capacity(cch.min(32_768));
        while units.len() < cch {
            if self.pos >= self.segs.get(self.si).map_or(0, |s| s.len()) {
                // Character data continues in the next CONTINUE record.
                self.si += 1;
                self.pos = 0;
                let seg = self
                    .segs
                    .get(self.si)
                    .ok_or_else(|| malformed("SST string truncated"))?;
                let flag = *seg.first().ok_or_else(|| malformed("empty CONTINUE"))?;
                high = flag & 1 != 0;
                self.pos = 1;
                continue;
            }
            let seg = self.segs[self.si];
            if high {
                let lo = *seg.get(self.pos).ok_or_else(|| malformed("SST"))?;
                let hi = *seg.get(self.pos + 1).ok_or_else(|| malformed("SST"))?;
                units.push(u16::from_le_bytes([lo, hi]));
                self.pos += 2;
            } else {
                units.push(u16::from(seg[self.pos]));
                self.pos += 1;
            }
        }
        Ok(String::from_utf16_lossy(&units))
    }

    /// One XLUnicodeRichExtendedString.
    fn rich_string(&mut self) -> Result<SharedText> {
        let cch = self.u16()? as usize;
        let flags = self.byte()?;
        let high = flags & 0x01 != 0;
        let rich = if flags & 0x08 != 0 { self.u16()? } else { 0 };
        let ext = if flags & 0x04 != 0 { self.u32()? } else { 0 };
        let text = self.chars(cch, high)?;
        // §2.5.129 FormatRun: the first character and the font.
        let mut cuts = Vec::new();
        for _ in 0..rich {
            cuts.push((self.u16()?, self.u16()?));
        }
        self.skip(ext as usize)?;
        Ok(SharedText { text, cuts })
    }
}

/// §2.4.265 SST.
fn parse_sst(segs: Vec<&[u8]>) -> Result<Vec<SharedText>> {
    let mut r = Segments {
        segs,
        si: 0,
        pos: 0,
    };
    let _total = r.u32()?;
    let unique = r.u32()? as usize;
    let mut out = Vec::with_capacity(unique.min(65_536));
    for _ in 0..unique.min(MAX_SST) {
        match r.rich_string() {
            Ok(s) => out.push(s),
            Err(_) => break,
        }
    }
    Ok(out)
}

/// §2.5.294 XLUnicodeString (cch u16, flags, characters).
pub(crate) fn xl_unicode_string(d: &[u8], off: usize) -> Result<(String, usize)> {
    let cch = u16_at(d, off)? as usize;
    let flags = u8_at(d, off + 2)?;
    if flags & 1 != 0 {
        Ok((utf16(slice(d, off + 3, cch * 2)?), 3 + cch * 2))
    } else {
        Ok((latin1(slice(d, off + 3, cch)?), 3 + cch))
    }
}

/// §2.5.240 ShortXLUnicodeString (cch u8, flags, characters).
pub(crate) fn short_xl_unicode_string(d: &[u8], off: usize) -> Result<String> {
    let cch = u8_at(d, off)? as usize;
    let flags = u8_at(d, off + 1)?;
    if flags & 1 != 0 {
        Ok(utf16(slice(d, off + 2, cch * 2)?))
    } else {
        Ok(latin1(slice(d, off + 2, cch)?))
    }
}

#[derive(Debug)]
struct BoundSheet {
    pos: u32,
    state: u8,
    kind: u8,
    name: String,
}

#[derive(Debug)]
struct RawName {
    name: String,
    flags: u16,
    itab: u16,
    rgce: Vec<u8>,
    rgcb: Vec<u8>,
}

#[derive(Debug, Default)]
struct Globals {
    /// The records of MsoDrawingGroup in one piece.
    drawings: Vec<u8>,
    guard: BookProtection,
    sheets: Vec<BoundSheet>,
    sst: Vec<SharedText>,
    formats: HashMap<u16, String>,
    raw: RawLook,
    look: Look,
    date1904: bool,
    ctx: FormulaCtx,
    links: Links,
    names: Vec<RawName>,
}

/// [MS-XLS] §2.4.28 BoundSheet8.hsState.
fn sheet_state(state: u8) -> SheetState {
    match state {
        0 => SheetState::Visible,
        2 => SheetState::VeryHidden,
        _ => SheetState::Hidden,
    }
}

/// A sheet with nothing but a chart ([MS-XLS] §2.1.7.20.2 chart sheet substream).
fn chart_sheet(
    stream: &[u8],
    bs: &BoundSheet,
    g: &Globals,
    lost: &mut BTreeSet<Lost>,
) -> Worksheet {
    let pos = bs.pos as usize;
    let mut ws = Worksheet {
        name: bs.name.clone(),
        hidden: bs.state != 0,
        chart_sheet: true,
        chart: crate::xls_chart::read(stream, pos, &|f| g.look.font(f), &g.ctx, lost).map(Box::new),
        ..Worksheet::default()
    };
    if ws.chart.is_none() {
        lost.insert(Lost::Charts);
    }
    // Only the colour of the tab; there are no cells.
    let (frame, _, _) = read_frame(stream, pos, &g.look, &g.ctx, &mut Vec::new());
    ws.frame.props.tab_color = frame.props.tab_color;
    ws.frame.state = sheet_state(bs.state);
    ws
}

/// Parse a whole BIFF8 `Workbook` stream without the caches of its pivot tables.
#[cfg(test)]
pub(crate) fn parse_workbook_stream(stream: &[u8]) -> Result<Workbook> {
    parse_with(stream, &mut |_| None)
}

/// Parse a whole BIFF8 `Workbook` stream; `cache` gives the stream of a pivot cache.
fn parse_with(stream: &[u8], cache: &mut dyn FnMut(u16) -> Option<Vec<u8>>) -> Result<Workbook> {
    let g = parse_globals(stream)?;
    let mut wb = Workbook {
        date1904: g.date1904,
        ..Workbook::default()
    };
    let mut budget = Budget {
        text: Some(crate::MAX_SHARED_TEXT),
        cells: MAX_CELLS,
        blanks: MAX_BLANKS,
        runs: MAX_RUNS,
    };
    // Sheets that point at the same records must not make the work grow with their number.
    let mut bytes = stream.len().saturating_mul(4);
    let mut dxfs = Vec::new();
    let mut gallery = xls_draw::gallery(&g.drawings);
    let mut filters = Vec::new();
    let mut pivots = crate::xls_pivot::Reader::new(stream, cache);
    let formats = &g.look.styles.num_fmts;
    let has_format = |id: u32| id < 164 || formats.iter().any(|f| f.id == id);
    // Place of each sheet of the file among those that are kept.
    let mut kept: Vec<Option<u32>> = Vec::new();
    for bs in &g.sheets {
        match bs.kind {
            // worksheet / dialog sheet
            0 => {}
            // macro sheet (XLM) or VBA module
            1 | 6 => {
                wb.has_macros = true;
                if bs.kind == 1 {
                    wb.lost.insert(Lost::MacroSheets);
                }
                kept.push(None);
                continue;
            }
            2 => {
                kept.push(u32::try_from(wb.sheets.len()).ok());
                wb.sheets.push(chart_sheet(stream, bs, &g, &mut wb.lost));
                continue;
            }
            _ => {
                kept.push(None);
                continue;
            }
        }
        kept.push(u32::try_from(wb.sheets.len()).ok());
        let pos = bs.pos as usize;
        let mut ws = Worksheet {
            name: bs.name.clone(),
            hidden: bs.state != 0,
            ..Worksheet::default()
        };
        let size = substream_len(stream, pos);
        if let Some(left) = bytes.checked_sub(size) {
            bytes = left;
            if !pivots.sheet(stream, pos, wb.sheets.len(), &has_format) {
                wb.lost.insert(Lost::PivotTables);
            }
            ws.notes = read_notes(stream, pos, &g.look);
            let (frame, filter, lost) = read_frame(stream, pos, &g.look, &g.ctx, &mut dxfs);
            ws.frame = frame;
            filters.extend(filter.map(|f| {
                let header = crate::filters::header(stream, pos);
                (wb.sheets.len(), f, header)
            }));
            crate::rules::at_home(&mut ws.frame.conditional_formats, &ws.name);
            for block in &mut ws.frame.conditional_formats {
                let mine = |p: &i32| u32::try_from(*p).is_ok_and(|p| pivots.formats.contains(&p));
                block.pivot = block.rules.iter().any(|r| mine(&r.priority));
            }
            wb.lost.extend(lost);
            let colors = |c: &SheetColor| rgb_of(c, &g.look.palette);
            ws.drawn = xls_draw::read(
                stream,
                pos,
                &g.look,
                &g.ctx,
                &mut gallery,
                &colors,
                &mut wb.lost,
            );
            // A damaged sheet substream yields an empty sheet rather than failing the book.
            if let Ok(cells) = parse_sheet(stream, pos, &g, &mut budget) {
                crate::xls_table::calculated(&mut ws.frame.tables, &cells);
                ws.cells = cells;
            } else if budget.text.is_none() {
                return Err(malformed("too much text"));
            }
        }
        ws.frame.state = sheet_state(bs.state);
        wb.sheets.push(ws);
    }
    let place = |i: u16| kept.get(usize::from(i)).copied().flatten();
    wb.active = place(g.look.active).unwrap_or(0);
    for n in &g.names {
        // fFunc, fProc: a function or a macro; Excel keeps newer functions this way too.
        if n.flags & 0x000A != 0 || n.name.starts_with("_xlfn") {
            continue;
        }
        let sheet = n.itab.checked_sub(1).map(place);
        // The sheet it belongs to is not kept.
        if sheet == Some(None) {
            continue;
        }
        wb.names.push(DefinedName {
            name: n.name.clone(),
            formula: formula_to_text(&n.rgce, &n.rgcb, &g.ctx, (0, 0)).ok(),
            sheet: sheet.flatten(),
            builtin: n.flags & 0x0020 != 0,
            hidden: n.flags & 0x0001 != 0,
        });
    }
    // The hidden name of each sheet with filter arrows gives their range, or else the arrows.
    for (i, filter, header) in filters {
        let range = wb.names.iter().find_map(|n| {
            let mine = n.sheet == u32::try_from(i).ok() && n.name.ends_with("_FilterDatabase");
            let formula = n.formula.as_deref().filter(|_| mine)?;
            CellRange::parse(formula.rsplit('!').next()?)
        });
        let cells = &wb.sheets[i].cells;
        let range = range.or_else(|| header.map(|h| crate::filters::below(h, cells)));
        let incomplete = range.is_none_or(|range| {
            let (filter, incomplete) = filter.finish(range);
            wb.sheets[i].frame.auto_filter = Some(filter);
            incomplete
        });
        if incomplete {
            wb.lost.insert(Lost::Filters);
        }
    }
    wb.protection = g.guard.finish();
    wb.pivots = pivots.pivots;
    wb.images = gallery.images;
    wb.styles = g.look.styles;
    wb.styles.dxfs = dxfs;
    wb.theme = g.look.theme;
    wb.links = g.links.list;
    Ok(wb)
}

/// What may still be read from a workbook.
struct Budget {
    /// Bytes of shared strings copied into cells; `None`: one was left out.
    text: Option<usize>,
    cells: usize,
    blanks: usize,
    runs: usize,
}

/// Bytes from `pos` to the end of the substream that begins there.
fn substream_len(stream: &[u8], pos: usize) -> usize {
    let (mut depth, mut len) = (0usize, 0);
    for rec in records(stream, pos) {
        len += 4 + rec.data.len();
        match rec.typ {
            BOF => depth += 1,
            EOF if depth <= 1 => break,
            EOF => depth -= 1,
            _ => {}
        }
    }
    len
}

/// RGB of a colour of the palette or one of its own.
fn rgb_of(c: &SheetColor, palette: &[SheetColor]) -> Option<u32> {
    let c = from_palette(c.clone(), palette);
    if let Some(rgb) = &c.rgb {
        let digits = rgb.get(rgb.len().checked_sub(6)?..)?;
        return u32::from_str_radix(digits, 16).ok();
    }
    match c.indexed? {
        i @ 0..=63 => INDEXED_COLORS.get(i as usize).copied(),
        65 => Some(0x00FF_FFFF),
        _ => Some(0),
    }
}

fn parse_globals(stream: &[u8]) -> Result<Globals> {
    let mut g = Globals::default();
    let mut it = records(stream, 0).peekable();
    let first = it
        .next()
        .ok_or_else(|| malformed("empty Workbook stream"))?;
    if first.typ != BOF {
        return Err(malformed("Workbook stream does not start with BOF"));
    }
    // §2.4.21 BOF: vers 0x0600 = BIFF8, dt 0x0005 = workbook globals.
    let vers = u16_at(first.data, 0)?;
    if vers != 0x0600 {
        return Err(BinaryError::Unsupported(format!(
            "BIFF version 0x{vers:04X}"
        )));
    }
    while let Some(rec) = it.next() {
        let d = rec.data;
        g.raw.record(rec);
        let _ = g.guard.xls(rec.typ, d);
        match rec.typ {
            EOF => break,
            // §2.4.117 FilePass: RC4 / XOR obfuscation is not implemented.
            FILEPASS => return Err(BinaryError::Encrypted),
            // §2.4.28 BoundSheet8
            BOUNDSHEET8 => {
                g.sheets.push(BoundSheet {
                    pos: u32_at(d, 0)?,
                    state: u8_at(d, 4)? & 0x03,
                    kind: u8_at(d, 5)?,
                    name: short_xl_unicode_string(d, 6)?,
                });
            }
            SST => {
                let mut segs = vec![d];
                while let Some(next) = it.peek() {
                    if next.typ != CONTINUE {
                        break;
                    }
                    segs.push(next.data);
                    it.next();
                }
                g.sst = parse_sst(segs)?;
            }
            // §2.4.171 MsoDrawingGroup, in as many records as it needs
            MSO_DRAWING_GROUP => {
                g.drawings.extend_from_slice(d);
                while let Some(next) = it.next_if(|r| r.typ == CONTINUE) {
                    g.drawings.extend_from_slice(next.data);
                }
            }
            // §2.4.126 Format
            FORMAT => {
                if let (Ok(id), Ok((s, _))) = (u16_at(d, 0), xl_unicode_string(d, 2)) {
                    g.formats.insert(id, s);
                }
            }
            // §2.4.77 Date1904
            DATE1904 => g.date1904 = u16_at(d, 0)? == 1,
            // §2.4.271 SupBook: cch 0x0401 = self-reference, 0x3A01 = add-in functions
            SUPBOOK => {
                let cch = u16_at(d, 2).unwrap_or(0);
                g.ctx.supbook_self.push(cch == 0x0401);
                g.ctx.extern_names.push(Vec::new());
                let n = g.links.book(d);
                (g.ctx.linked).push(n.and_then(|n| Some((n, g.links.list.last()?.sheets.clone()))));
            }
            // §2.4.105 ExternName: name is a ShortXLUnicodeString at offset 6
            EXTERNNAME => {
                let name = short_xl_unicode_string(d, 6).unwrap_or_default();
                if let Some(list) = g.ctx.extern_names.last_mut() {
                    list.push(name);
                }
                g.links.name(d);
            }
            XCT => g.links.sheet(d),
            CRN => g.links.values(d),
            // §2.4.106 ExternSheet / §2.5.?? XTI
            EXTERNSHEET => {
                let n = u16_at(d, 0)? as usize;
                for k in 0..n {
                    let o = 2 + 6 * k;
                    let (Ok(sup), Ok(first), Ok(last)) =
                        (u16_at(d, o), u16_at(d, o + 2), u16_at(d, o + 4))
                    else {
                        break;
                    };
                    g.ctx.xti.push((
                        u32::from(sup),
                        i32::from(first as i16),
                        i32::from(last as i16),
                    ));
                }
            }
            // §2.4.150 Lbl
            LBL => {
                if let Ok(n) = parse_lbl(d) {
                    g.ctx.names.push(n.name.clone());
                    g.names.push(n);
                } else {
                    g.ctx.names.push("#NAME?".into());
                }
            }
            _ => {}
        }
    }
    g.ctx.sheet_names = g.sheets.iter().map(|s| s.name.clone()).collect();
    g.look = std::mem::take(&mut g.raw).build(&g.formats);
    Ok(g)
}

fn parse_lbl(d: &[u8]) -> Result<RawName> {
    let flags = u16_at(d, 0)?;
    let cch = u8_at(d, 3)? as usize;
    let cce = u16_at(d, 4)? as usize;
    let itab = u16_at(d, 8)?;
    // Name: XLUnicodeStringNoCch at offset 14
    let high = u8_at(d, 14)? & 1 != 0;
    let (raw, used) = if high {
        (utf16(slice(d, 15, cch * 2)?), cch * 2)
    } else {
        (latin1(slice(d, 15, cch)?), cch)
    };
    let name = if flags & 0x0020 != 0 {
        // fBuiltin: the name is one character holding the built-in index
        let code = raw.chars().next().map_or(0xFF, |c| c as u32 as u8);
        builtin_name(code).to_owned()
    } else {
        raw
    };
    let f = 15 + used;
    let rgce = slice(d, f, cce)?.to_vec();
    let rgcb = d.get(f + cce..).unwrap_or_default().to_vec();
    Ok(RawName {
        name,
        flags,
        itab,
        rgce,
        rgcb,
    })
}

/// The notes of a sheet substream: §2.4.179 Note names the cell and the object, §2.4.329 TxO
/// after the object's §2.4.181 Obj has the text. A damaged note is left out.
fn read_notes(stream: &[u8], pos: usize, look: &Look) -> Vec<Note> {
    let mut texts: HashMap<u16, Vec<TextRun>> = HashMap::new();
    let mut notes: Vec<(u16, Note)> = Vec::new();
    let mut shapes: HashMap<u16, NoteShape> = HashMap::new();
    let mut drawn = None;
    let mut object = None;
    let mut depth = 0usize;
    let mut it = records(stream, pos).peekable();
    while let Some(rec) = it.next() {
        let d = rec.data;
        match rec.typ {
            BOF => depth += 1,
            EOF if depth <= 1 => break,
            EOF => depth -= 1,
            _ if depth != 1 => {}
            // The shape comes before its object.
            MSO_DRAWING => drawn = note_shape(d).or(drawn),
            // §2.5.143 FtCmo: ft (0x15), cb, ot (0x19: note), id.
            OBJ => {
                let shape = drawn.take();
                object = (u16_at(d, 0).ok() == Some(0x15) && u16_at(d, 4).ok() == Some(0x19))
                    .then(|| u16_at(d, 6).ok())
                    .flatten();
                if let (Some(id), Some(shape)) = (object, shape) {
                    shapes.insert(id, shape);
                }
            }
            TXO => {
                let cch = u16_at(d, 10).map_or(0, usize::from);
                let mut segs = Vec::new();
                while let Some(next) = it.next_if(|r| r.typ == CONTINUE) {
                    segs.push(next.data);
                }
                // Each CONTINUE of the text begins with its flag byte.
                let mut s = Segments {
                    segs,
                    si: 0,
                    pos: 1,
                };
                let high = s.segs.first().and_then(|x| x.first()).map(|f| f & 1 != 0);
                if let (Some(id), Some(high)) = (object.take(), high) {
                    if let Ok(text) = s.chars(cch, high) {
                        // The runs begin in a record of their own after the text.
                        let bytes = s.segs.get(s.si + 1..).unwrap_or_default().concat();
                        let size = u16_at(d, 12).map_or(0, usize::from).min(bytes.len());
                        texts.insert(id, note_runs(&text, &bytes[..size], look));
                    }
                }
            }
            NOTE => {
                let read = || -> Result<(u16, Note)> {
                    Ok((
                        u16_at(d, 6)?,
                        Note {
                            row: u32::from(u16_at(d, 0)?),
                            col: u32::from(u16_at(d, 2)?),
                            visible: u16_at(d, 4)? & 0x0002 != 0,
                            author: xl_unicode_string(d, 8)?.0,
                            text: String::new(),
                            runs: Vec::new(),
                            shape: None,
                        },
                    ))
                };
                notes.extend(read().ok());
            }
            _ => {}
        }
    }
    (notes.into_iter())
        .map(|(id, mut n)| {
            n.runs = texts.remove(&id).unwrap_or_default();
            n.text = n.runs.iter().map(|r| r.text.as_str()).collect();
            n.shape = shapes.remove(&id);
            n
        })
        .collect()
}

/// `text` cut at the §2.5.272 Run structures in `bytes`: the first character and the font of
/// each piece, 8 bytes; the last structure only ends the list.
pub(crate) fn note_runs(text: &str, bytes: &[u8], look: &Look) -> Vec<TextRun> {
    let cuts = bytes.chunks_exact(8).map_while(|run| {
        let from = usize::from(u16_at(run, 0).ok()?);
        Some((from, look.font(u16_at(run, 2).ok()?).cloned()))
    });
    let mut runs = cut_runs(text, cuts);
    if runs.is_empty() && !text.is_empty() {
        runs.push(TextRun {
            text: text.to_owned(),
            font: None,
        });
    }
    for run in &mut runs {
        run.text = run.text.replace("\r\n", "\n").replace('\r', "\n");
    }
    runs
}

/// The anchor and fill of the last shape of an MsoDrawing record ([MS-XLS] §2.4.170; records of
/// [MS-ODRAW] §2.2.1: containers are entered, the others passed over).
fn note_shape(d: &[u8]) -> Option<NoteShape> {
    const FOPT: u16 = 0xF00B;
    const CLIENT_ANCHOR: u16 = 0xF010;
    const FILL_COLOR: u16 = 0x0181;
    let (mut at, mut fill, mut found) = (0, None, None);
    while let (Ok(head), Ok(typ), Ok(len)) = (u16_at(d, at), u16_at(d, at + 2), u32_at(d, at + 4)) {
        at += 8;
        if head & 0xF == 0xF {
            continue;
        }
        let Some(body) = d.get(at..).and_then(|r| r.get(..len as usize)) else {
            break;
        };
        match typ {
            // [MS-ODRAW] §2.3.7.2 fillColor: RGB unless a flag of its last byte says otherwise.
            FOPT => {
                fill = (body.chunks_exact(6).take(usize::from(head >> 4)))
                    .find(|p| u16_at(p, 0).is_ok_and(|id| id & 0x3FFF == FILL_COLOR) && p[5] == 0)
                    .map(|p| format!("{:02X}{:02X}{:02X}", p[2], p[3], p[4]));
            }
            CLIENT_ANCHOR if body.len() >= 18 => {
                let mut anchor = [0; 8];
                for (k, v) in anchor.iter_mut().enumerate() {
                    *v = u16_at(body, 2 + 2 * k).unwrap_or(0);
                }
                let flags = u16_at(body, 0).unwrap_or(3);
                found = Some(NoteShape {
                    anchor,
                    keeps_place: flags & 1 != 0,
                    keeps_size: flags & 2 != 0,
                    fill: fill.take(),
                });
            }
            _ => {}
        }
        at += len as usize;
    }
    found
}

/// A formula cell waiting for a SHRFMLA / ARRAY record.
struct Pending {
    cell: usize,
    key: (u32, u32),
}

/// The formula of a SHRFMLA / ARRAY record; an array with the cells it fills.
struct Shared {
    rgce: Vec<u8>,
    rgcb: Vec<u8>,
    array: Option<[u32; 4]>,
}

/// Parse one worksheet substream starting at its BOF.
fn parse_sheet(stream: &[u8], pos: usize, g: &Globals, budget: &mut Budget) -> Result<Vec<Cell>> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut it = records(stream, pos);
    let first = it.next().ok_or_else(|| malformed("sheet BOF missing"))?;
    if first.typ != BOF {
        return Err(malformed("sheet substream does not start with BOF"));
    }
    let mut depth = 1usize;
    let mut string_for: Option<usize> = None;
    let mut shared: HashMap<(u32, u32), Shared> = HashMap::new();
    let mut pending: Vec<Pending> = Vec::new();

    let left = &mut budget.cells;
    let mut add = |cells: &mut Vec<Cell>, row: u16, col: u16, ixfe: u16, value| -> Result<usize> {
        *left = (left.checked_sub(1)).ok_or_else(|| malformed("too many cells"))?;
        cells.push(Cell {
            row: u32::from(row),
            col: u32::from(col),
            value,
            style: g.look.style(ixfe),
            ..Cell::default()
        });
        Ok(cells.len() - 1)
    };

    for rec in it {
        let d = rec.data;
        if depth > 1 {
            // Inside an embedded chart substream: track nesting only.
            match rec.typ {
                BOF => depth += 1,
                EOF => depth -= 1,
                _ => {}
            }
            continue;
        }
        let rc =
            || -> Result<(u16, u16, u16)> { Ok((u16_at(d, 0)?, u16_at(d, 2)?, u16_at(d, 4)?)) };
        match rec.typ {
            EOF => break,
            BOF => {
                depth += 1;
                if depth > MAX_SUBSTREAM_DEPTH {
                    return Err(malformed("substreams nested too deeply"));
                }
            }
            // §2.4.20 Blank, §2.4.174 MulBlank: cells with only a format.
            BLANK | MULBLANK => {
                let (r, c0, x) = rc()?;
                let count = if rec.typ == BLANK {
                    1
                } else {
                    d.len().saturating_sub(6) / 2
                };
                for k in 0..count {
                    let x = if k == 0 { x } else { u16_at(d, 4 + 2 * k)? };
                    let Some(left) = budget.blanks.checked_sub(1) else {
                        break;
                    };
                    budget.blanks = left;
                    add(
                        &mut cells,
                        r,
                        c0.saturating_add(k as u16),
                        x,
                        CellValue::Empty,
                    )?;
                }
            }
            // §2.4.180 Number
            NUMBER => {
                let (r, c, x) = rc()?;
                add(&mut cells, r, c, x, CellValue::Number(f64_at(d, 6)?))?;
            }
            // §2.4.220 RK
            RK => {
                let (r, c, x) = rc()?;
                add(
                    &mut cells,
                    r,
                    c,
                    x,
                    CellValue::Number(rk_to_f64(u32_at(d, 6)?)),
                )?;
            }
            // §2.4.175 MulRk
            MULRK => {
                let r = u16_at(d, 0)?;
                let c0 = u16_at(d, 2)?;
                let n = d.len().saturating_sub(6) / 6;
                for k in 0..n {
                    let o = 4 + 6 * k;
                    let x = u16_at(d, o)?;
                    let v = rk_to_f64(u32_at(d, o + 2)?);
                    add(
                        &mut cells,
                        r,
                        c0.saturating_add(k as u16),
                        x,
                        CellValue::Number(v),
                    )?;
                }
            }
            // §2.4.149 LabelSst
            LABELSST => {
                let (r, c, x) = rc()?;
                let s = g.sst.get(u32_at(d, 6)? as usize);
                let size = s.map_or(0, |s| s.text.len());
                budget.text = budget.text.and_then(|t| t.checked_sub(size));
                if budget.text.is_none() {
                    return Err(malformed("too much text"));
                }
                let text = s.map(|s| s.text.clone()).unwrap_or_default();
                let at = add(&mut cells, r, c, x, CellValue::Text(text))?;
                if let Some(s) = s {
                    cells[at].runs = s.runs(&mut budget.runs, |f| g.look.font(f));
                }
            }
            // §2.4.148 Label / §2.4.233 RString
            LABEL | RSTRING => {
                let (r, c, x) = rc()?;
                let (s, _) = xl_unicode_string(d, 6)?;
                add(&mut cells, r, c, x, CellValue::Text(s))?;
            }
            // §2.4.24 BoolErr
            BOOLERR => {
                let (r, c, x) = rc()?;
                let v = u8_at(d, 6)?;
                let value = if u8_at(d, 7)? != 0 {
                    CellValue::Error(error_text(v))
                } else {
                    CellValue::Bool(v != 0)
                };
                add(&mut cells, r, c, x, value)?;
            }
            // §2.4.127 Formula
            FORMULA => {
                let (r, c, x) = rc()?;
                let val = slice(d, 6, 8)?;
                let mut wants_string = false;
                let value = if val[6] == 0xFF && val[7] == 0xFF {
                    // §2.5.133 FormulaValue
                    match val[0] {
                        0 => {
                            wants_string = true;
                            CellValue::Text(String::new())
                        }
                        1 => CellValue::Bool(val[2] != 0),
                        2 => CellValue::Error(error_text(val[2])),
                        _ => CellValue::Text(String::new()),
                    }
                } else {
                    CellValue::Number(f64_at(d, 6)?)
                };
                let idx = add(&mut cells, r, c, x, value)?;
                if wants_string {
                    string_for = Some(idx);
                }
                // CellParsedFormula at offset 20
                let cce = u16_at(d, 20)? as usize;
                let rgce = slice(d, 22, cce)?;
                let rgcb = d.get(22 + cce..).unwrap_or_default();
                if let Some(key) = ptg_exp(rgce, crate::xls_formula::Dialect::Biff8) {
                    pending.push(Pending { cell: idx, key });
                } else {
                    cells[idx].formula =
                        formula_to_text(rgce, rgcb, &g.ctx, (u32::from(r), u32::from(c))).ok();
                }
            }
            // §2.4.268 String: cached text result of the preceding formula
            STRING => {
                if let Some(idx) = string_for.take() {
                    if let Ok((s, _)) = xl_unicode_string(d, 0) {
                        cells[idx].value = CellValue::Text(s);
                    }
                }
            }
            // §2.4.260 ShrFmla: RefU (6) + reserved + cUse, then CellParsedFormula
            SHRFMLA => {
                let key = (u32::from(u16_at(d, 0)?), u32::from(u8_at(d, 4)?));
                let cce = u16_at(d, 8)? as usize;
                let rgce = slice(d, 10, cce)?.to_vec();
                let rgcb = d.get(10 + cce..).unwrap_or_default().to_vec();
                let array = None;
                shared.insert(key, Shared { rgce, rgcb, array });
            }
            // §2.4.4 Array: RefU (6) + flags (2) + chn (4), then the formula
            ARRAY => {
                let key = (u32::from(u16_at(d, 0)?), u32::from(u8_at(d, 4)?));
                let cce = u16_at(d, 12)? as usize;
                let rgce = slice(d, 14, cce)?.to_vec();
                let rgcb = d.get(14 + cce..).unwrap_or_default().to_vec();
                let array = Some([
                    key.0,
                    u32::from(u16_at(d, 2)?),
                    key.1,
                    u32::from(u8_at(d, 5)?),
                ]);
                shared.insert(key, Shared { rgce, rgcb, array });
            }
            _ => {}
        }
    }
    for p in pending {
        if let Some(s) = shared.get(&p.key) {
            let base = (cells[p.cell].row, cells[p.cell].col);
            // The first cell of an array has the formula, the others only their values.
            if s.array.is_some() && base != p.key {
                continue;
            }
            cells[p.cell].formula = formula_to_text(&s.rgce, &s.rgcb, &g.ctx, base).ok();
            cells[p.cell].array = s.array;
        }
    }
    Ok(cells)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use bo_model::sheet::Font;

    /// Build one BIFF record.
    pub fn rec(typ: u16, data: &[u8]) -> Vec<u8> {
        let mut v = typ.to_le_bytes().to_vec();
        v.extend((data.len() as u16).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    fn bof(dt: u16) -> Vec<u8> {
        let mut d = 0x0600u16.to_le_bytes().to_vec();
        d.extend(dt.to_le_bytes());
        d.extend([0u8; 12]);
        rec(BOF, &d)
    }

    fn short_str(s: &str) -> Vec<u8> {
        let mut v = vec![s.chars().count() as u8, 1];
        for u in s.encode_utf16() {
            v.extend(u.to_le_bytes());
        }
        v
    }

    fn cell_hdr(r: u16, c: u16, x: u16) -> Vec<u8> {
        let mut v = r.to_le_bytes().to_vec();
        v.extend(c.to_le_bytes());
        v.extend(x.to_le_bytes());
        v
    }

    fn formula_rec(r: u16, c: u16, value: [u8; 8], rgce: &[u8]) -> Vec<u8> {
        let mut d = cell_hdr(r, c, 0);
        d.extend(value);
        d.extend([0, 0, 0, 0, 0, 0]); // flags + chn
        d.extend((rgce.len() as u16).to_le_bytes());
        d.extend_from_slice(rgce);
        rec(FORMULA, &d)
    }

    /// A small BIFF8 workbook stream: two sheets, SST split across CONTINUE,
    /// a custom number format, numbers, strings, booleans, errors, formulas
    /// (plain, string result, shared, 3-D) and a defined name.
    pub fn sample_stream() -> Vec<u8> {
        let mut globals = bof(0x0005);
        // Format 164 "0.000" and XF 0 (General), XF 1 (fmt 164), XF 2 (builtin 14)
        let mut f = 164u16.to_le_bytes().to_vec();
        f.extend(5u16.to_le_bytes());
        f.push(0);
        f.extend(b"0.000");
        globals.extend(rec(FORMAT, &f));
        for ifmt in [0u16, 164, 14] {
            let mut x = 0u16.to_le_bytes().to_vec();
            x.extend(ifmt.to_le_bytes());
            x.extend([0u8; 16]);
            globals.extend(rec(XF, &x));
        }
        globals.extend(rec(DATE1904, &1u16.to_le_bytes()));
        // SupBook (self, 2 sheets) + ExternSheet with XTI (0, 1, 1)
        globals.extend(rec(SUPBOOK, &[2, 0, 0x01, 0x04]));
        globals.extend(rec(EXTERNSHEET, &[1, 0, 0, 0, 1, 0, 1, 0]));
        // Lbl "Rate" → Sheet2!$A$1 (PtgRef3d)
        let mut l = vec![0, 0, 0, 4];
        l.extend(7u16.to_le_bytes()); // cce
        l.extend([0, 0, 0, 0, 0, 0, 0, 0]);
        l.push(0);
        l.extend(b"Rate");
        l.extend([0x3A, 0, 0, 0, 0, 0, 0]);
        globals.extend(rec(LBL, &l));
        // SST: "Xin chào" (UTF-16), "plain"; the second string's characters
        // continue in a CONTINUE record with a fresh flag byte.
        let mut sst = 3u32.to_le_bytes().to_vec();
        sst.extend(2u32.to_le_bytes());
        sst.extend(8u16.to_le_bytes());
        sst.push(1);
        for u in "Xin chào".encode_utf16() {
            sst.extend(u.to_le_bytes());
        }
        sst.extend(5u16.to_le_bytes());
        sst.push(0);
        sst.extend(b"pl");
        globals.extend(rec(SST, &sst));
        globals.extend(rec(CONTINUE, &[1, b'a', 0, b'i', 0, b'n', 0]));
        // BoundSheet8 placeholders; positions are patched below.
        let bs_at = globals.len();
        let mut bs1 = vec![0, 0, 0, 0, 0, 0];
        bs1.extend(short_str("Trang 1"));
        globals.extend(rec(BOUNDSHEET8, &bs1));
        let bs2_at = globals.len();
        let mut bs2 = vec![0, 0, 0, 0, 1, 0];
        bs2.extend(short_str("Sheet2"));
        globals.extend(rec(BOUNDSHEET8, &bs2));
        globals.extend(rec(EOF, &[]));

        let mut s1 = bof(0x0010);
        let mut n = cell_hdr(0, 0, 1);
        n.extend(1.25f64.to_le_bytes());
        s1.extend(rec(NUMBER, &n));
        let mut rk = cell_hdr(0, 1, 2);
        rk.extend(((45_000u32) << 2 | 2).to_le_bytes());
        s1.extend(rec(RK, &rk));
        let mut ls = cell_hdr(1, 0, 0);
        ls.extend(0u32.to_le_bytes());
        s1.extend(rec(LABELSST, &ls));
        let mut ls = cell_hdr(1, 1, 0);
        ls.extend(1u32.to_le_bytes());
        s1.extend(rec(LABELSST, &ls));
        let mut be = cell_hdr(2, 0, 0);
        be.extend([1, 0]);
        s1.extend(rec(BOOLERR, &be));
        let mut be = cell_hdr(2, 1, 0);
        be.extend([0x07, 1]);
        s1.extend(rec(BOOLERR, &be));
        // MulRk row 3: C4=1, D4=2
        let mut mr = 3u16.to_le_bytes().to_vec();
        mr.extend(2u16.to_le_bytes());
        for v in [1u32, 2] {
            mr.extend(0u16.to_le_bytes());
            mr.extend((v << 2 | 2).to_le_bytes());
        }
        mr.extend(3u16.to_le_bytes());
        s1.extend(rec(MULRK, &mr));
        // C1 = A1*2 → 2.5
        s1.extend(formula_rec(
            0,
            2,
            2.5f64.to_le_bytes(),
            &[0x24, 0, 0, 0, 0xC0, 0x1E, 2, 0, 0x05],
        ));
        // D1 = "a"&"b" with a string result in the following STRING record
        s1.extend(formula_rec(
            0,
            3,
            [0, 0, 0, 0, 0, 0, 0xFF, 0xFF],
            &[0x17, 1, 0, b'a', 0x17, 1, 0, b'b', 0x08],
        ));
        s1.extend(rec(STRING, &[2, 0, 0, b'a', b'b']));
        // E1:E2 shared formula = Sheet2!A1 + A(row)  (PtgRef3d + PtgRefN)
        let exp = [0x01, 0, 0, 4, 0];
        s1.extend(formula_rec(0, 4, 3.0f64.to_le_bytes(), &exp));
        let shr_rgce = [0x3A, 0, 0, 0, 0, 0, 0, 0x2C, 0, 0, 0xFC, 0xC0, 0x03];
        let mut shr = vec![0, 0, 1, 0, 4, 4, 0, 2];
        shr.extend((shr_rgce.len() as u16).to_le_bytes());
        shr.extend(shr_rgce);
        s1.extend(rec(SHRFMLA, &shr));
        s1.extend(formula_rec(1, 4, 4.0f64.to_le_bytes(), &exp));
        // an embedded chart substream is skipped
        s1.extend(bof(0x0020));
        let mut n = cell_hdr(9, 9, 0);
        n.extend(9.0f64.to_le_bytes());
        s1.extend(rec(NUMBER, &n));
        s1.extend(rec(EOF, &[]));
        s1.extend(rec(EOF, &[]));

        let mut s2 = bof(0x0010);
        let mut n = cell_hdr(0, 0, 0);
        n.extend(0.1f64.to_le_bytes());
        s2.extend(rec(NUMBER, &n));
        s2.extend(rec(EOF, &[]));

        let p1 = globals.len() as u32;
        let p2 = p1 + s1.len() as u32;
        globals[bs_at + 4..bs_at + 8].copy_from_slice(&p1.to_le_bytes());
        globals[bs2_at + 4..bs2_at + 8].copy_from_slice(&p2.to_le_bytes());
        let mut out = globals;
        out.extend(s1);
        out.extend(s2);
        out
    }

    pub fn sample_xls() -> Vec<u8> {
        crate::test_util::cfb_file(&[("/Workbook", sample_stream())], &[])
    }

    /// An array over F1:F2 of values of another workbook.
    #[test]
    fn an_array_formula_and_a_linked_workbook() {
        let mut globals = bof(0x0005);
        let mut book = vec![1, 0];
        for s in ["\u{1}Giá.xls", "Bảng giá"] {
            book.extend((s.encode_utf16().count() as u16).to_le_bytes());
            book.push(1);
            book.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        }
        globals.extend(rec(SUPBOOK, &book));
        globals.extend(rec(XCT, &[1, 0, 0, 0]));
        let mut crn = vec![0, 0, 0, 0, 1];
        crn.extend(7.0f64.to_le_bytes());
        globals.extend(rec(CRN, &crn));
        globals.extend(rec(EXTERNSHEET, &[1, 0, 0, 0, 0, 0, 0, 0]));
        let at = globals.len() + 4;
        let mut bs = vec![0; 6];
        bs.extend(short_str("Tính"));
        globals.extend(rec(BOUNDSHEET8, &bs));
        globals.extend(rec(EOF, &[]));
        let pos = globals.len() as u32;
        globals[at..at + 4].copy_from_slice(&pos.to_le_bytes());
        globals.extend(bof(0x0010));
        let exp = [0x01, 0, 0, 5, 0];
        globals.extend(formula_rec(0, 5, 7.0f64.to_le_bytes(), &exp));
        // PtgRef3d: $A$1 of the first sheet of the link
        let rgce = [0x3A, 0, 0, 0, 0, 0, 0];
        let mut array = vec![0, 0, 1, 0, 5, 5, 0, 0, 0, 0, 0, 0];
        array.extend((rgce.len() as u16).to_le_bytes());
        array.extend(rgce);
        globals.extend(rec(ARRAY, &array));
        globals.extend(formula_rec(1, 5, 7.0f64.to_le_bytes(), &exp));
        globals.extend(rec(EOF, &[]));

        let file = crate::test_util::cfb_file(&[("/Workbook", globals)], &[]);
        let wb = read_xls(&file).unwrap();
        let cells = &wb.sheets[0].cells;
        assert_eq!(cells[0].formula.as_deref(), Some("'[1]Bảng giá'!$A$1"));
        assert_eq!(cells[0].array, Some([0, 1, 5, 5]));
        assert_eq!((&cells[1].formula, cells[1].array), (&None, None));
        assert_eq!(cells[1].value, CellValue::Number(7.0));
        assert_eq!(wb.links[0].target, "Giá.xls");
        assert_eq!(
            wb.links[0].cells[0],
            [(0, 0, bo_model::sheet::CellValue::Number(7.0))]
        );
    }

    #[test]
    fn reads_sample_workbook() {
        let wb = read_xls(&sample_xls()).unwrap();
        assert!(wb.date1904);
        assert!(!wb.has_macros);
        assert_eq!(wb.sheets.len(), 2);
        let s = &wb.sheets[0];
        assert_eq!(s.name, "Trang 1");
        assert!(wb.sheets[1].hidden);
        let get = |r, c| s.cells.iter().find(|x| x.row == r && x.col == c).unwrap();
        assert_eq!(get(0, 0).value, CellValue::Number(1.25));
        assert_eq!(wb.number_format(get(0, 0)), Some("0.000"));
        assert_eq!(get(0, 1).value, CellValue::Number(45_000.0));
        assert_eq!(wb.number_format(get(0, 1)), Some("mm-dd-yy"));
        assert_eq!(get(1, 0).value, CellValue::Text("Xin chào".into()));
        assert_eq!(get(1, 1).value, CellValue::Text("plain".into()));
        assert_eq!(get(2, 0).value, CellValue::Bool(true));
        assert_eq!(get(2, 1).value, CellValue::Error("#DIV/0!".into()));
        assert_eq!(get(3, 3).value, CellValue::Number(2.0));
        assert_eq!(get(0, 2).formula.as_deref(), Some("A1*2"));
        assert_eq!(get(0, 3).formula.as_deref(), Some("\"a\"&\"b\""));
        assert_eq!(get(0, 3).value, CellValue::Text("ab".into()));
        assert_eq!(get(0, 4).formula.as_deref(), Some("Sheet2!$A$1+A1"));
        assert_eq!(get(1, 4).formula.as_deref(), Some("Sheet2!$A$1+A2"));
        assert!(
            s.cells.iter().all(|c| c.row != 9),
            "chart substream skipped"
        );
        assert_eq!(wb.names.len(), 1);
        assert_eq!(wb.names[0].name, "Rate");
        assert_eq!(wb.names[0].formula.as_deref(), Some("Sheet2!$A$1"));
        assert_eq!(wb.sheets[1].cells[0].value, CellValue::Number(0.1));
    }

    #[test]
    fn reads_the_notes_of_a_sheet() {
        let mut s = bof(0x0010);
        let obj = |ot: u16, id: u16| {
            let mut d = vec![0x15, 0, 0x12, 0];
            d.extend(ot.to_le_bytes());
            d.extend(id.to_le_bytes());
            d.extend([0; 14]);
            rec(OBJ, &d)
        };
        let txo = |cch: u16| {
            let mut d = vec![0; 10];
            d.extend(cch.to_le_bytes());
            d.extend([24, 0, 0, 0, 0, 0]);
            rec(TXO, &d)
        };
        // The drawing record of the note: a container, its properties (one is the fill) and its
        // anchor.
        let mut d = vec![0x0F, 0, 0x04, 0xF0, 0, 0, 0, 0];
        d.extend([0x23, 0, 0x0B, 0xF0, 12, 0, 0, 0]);
        d.extend([0xBF, 0, 8, 0, 8, 0, 0x81, 1, 0xA0, 0xE0, 0xC0, 0]);
        d.extend([0, 0, 0x10, 0xF0, 18, 0, 0, 0]);
        d.extend([2, 0, 3, 0, 192, 0, 1, 0, 139, 0, 4, 0, 77, 2, 6, 0, 117, 0]);
        s.extend(rec(MSO_DRAWING, &d));
        s.extend(obj(0x19, 7));
        s.extend(txo(5));
        // The text goes on in a second record with another width.
        s.extend(rec(CONTINUE, b"\0Lan"));
        s.extend(rec(CONTINUE, &[1, b'\n', 0, 0xD1, 0x1E]));
        // "Lan" in the first font, the rest in the one after the missing number 4.
        s.extend(rec(
            CONTINUE,
            &[
                0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 5, 0, 0, 0, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0,
            ],
        ));
        let mut font = vec![180, 0, 0x0A, 0, 81, 0, 0xBC, 2, 0, 0, 1, 0, 0, 0, 6, 0];
        font.extend(b"Tahoma");
        let mut raw = RawLook::default();
        for _ in 0..4 {
            raw.record(Rec {
                typ: FONT,
                data: &[],
            });
        }
        raw.record(Rec {
            typ: FONT,
            data: &font,
        });
        let look = raw.build(&HashMap::new());
        // The text of a box that is no note.
        s.extend(obj(0x06, 8));
        s.extend(txo(1));
        s.extend(rec(CONTINUE, b"\0x"));
        let mut note = vec![4, 0, 2, 0, 2, 0, 7, 0, 3, 0, 0];
        note.extend(b"Lan");
        s.extend(rec(NOTE, &note));
        s.extend(rec(NOTE, &[1, 0]));
        s.extend(rec(EOF, &[]));
        let got = read_notes(&s, 0, &look);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].row, got[0].col, got[0].visible), (4, 2, true));
        assert_eq!(got[0].author, "Lan");
        assert_eq!(got[0].text, "Lan\n\u{1ED1}");
        let runs: Vec<_> = got[0].runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(runs, ["Lan", "\n\u{1ED1}"]);
        let font = Font {
            name: Some("Tahoma".into()),
            size: Some(9.0),
            bold: true,
            italic: true,
            underline: Some("single".into()),
            strike: true,
            color: Some(SheetColor {
                indexed: Some(81),
                ..SheetColor::default()
            }),
            ..Font::default()
        };
        assert_eq!(got[0].runs[1].font.as_ref(), Some(&font));
        let shape = got[0].shape.as_ref().unwrap();
        assert_eq!(shape.anchor, [3, 192, 1, 139, 4, 589, 6, 117]);
        assert_eq!((shape.keeps_place, shape.keeps_size), (false, true));
        assert_eq!(shape.fill.as_deref(), Some("A0E0C0"));
    }

    #[test]
    fn filepass_is_reported() {
        let mut s = bof(0x0005);
        s.extend(rec(FILEPASS, &[0, 0]));
        s.extend(rec(EOF, &[]));
        assert!(matches!(
            parse_workbook_stream(&s),
            Err(BinaryError::Encrypted)
        ));
    }

    #[test]
    fn vba_storage_flags_macros() {
        let f = crate::test_util::cfb_file(
            &[
                ("/Workbook", sample_stream()),
                ("/_VBA_PROJECT_CUR/VBA/dir", vec![1, 2, 3]),
            ],
            &["/_VBA_PROJECT_CUR", "/_VBA_PROJECT_CUR/VBA"],
        );
        assert!(read_xls(&f).unwrap().has_macros);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(256))]
        #[test]
        fn mutated_stream_never_panics(pos in 0usize..2048, val in proptest::num::u8::ANY, cut in 0usize..2048) {
            let mut s = sample_stream();
            let i = pos % s.len();
            s[i] = val;
            let _ = parse_workbook_stream(&s);
            s.truncate(cut % (s.len() + 1));
            let _ = parse_workbook_stream(&s);
        }

        #[test]
        fn random_stream_never_panics(data in proptest::collection::vec(proptest::num::u8::ANY, 0..1024)) {
            let _ = parse_workbook_stream(&data);
            let _ = read_xls(&data);
        }
    }
}
