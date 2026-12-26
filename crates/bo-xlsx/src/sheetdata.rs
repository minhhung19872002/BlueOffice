//! `sheetData` (ECMA-376 Part 1, §18.3.1.80): rows (§18.3.1.73) and cells (§18.3.1.4).
//!
//! Nearly all of a big workbook is this one element, so it has its own reader:
//!
//! * cells written the usual way (`<c r="B2" s="1" t="s"><v>5</v></c>`) are scanned
//!   directly ([`plain_cell`]); anything else — formulas, inline strings, entities,
//!   prefixes, unknown attributes — goes through the XML reader, with the same result;
//! * on native builds a big sheet is cut at row starts and its pieces are read by
//!   several threads ([`parallel`]); whatever does not look right in a piece makes the
//!   whole element be read again in order, so errors and odd files are unchanged;
//! * cells arriving in order fill the nodes of the cell map ([`Fill`]).

use crate::xml::{
    attrs, for_children, pbool, read_text, read_text_into, take, take_bool, take_length, take_u32,
    xstring_decode,
};
use crate::{Result, XlsxError};
use bo_model::sheet::{
    Cell, CellError, CellRef, CellValue, Formula, FormulaKind, RowInfo, Worksheet, MAX_COLS,
    MAX_ROWS,
};
use bo_opc::xml::XmlReader;
use quick_xml::events::{BytesStart, Event};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

/// §18.18.11 ST_CellType (`n` and unknown values read as numbers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellType {
    Number,
    Shared,
    Bool,
    Error,
    Str,
    InlineStr,
    Date,
}

impl CellType {
    fn parse(v: &str) -> CellType {
        match v {
            "s" => CellType::Shared,
            "b" => CellType::Bool,
            "e" => CellType::Error,
            "str" => CellType::Str,
            "inlineStr" => CellType::InlineStr,
            "d" => CellType::Date,
            _ => CellType::Number,
        }
    }
}

/// Most bytes of text the cells may take from the shared strings, short ones not counted: each
/// cell has a copy, so a small file can name one long string a million times.
const MAX_SHARED_TEXT: usize = 512 << 20;
/// Longest text that is not counted.
const SHORT_TEXT: usize = 64;

/// The shared string table (§18.4.9) while cells are read.
#[derive(Default)]
pub(crate) struct Strings {
    items: Vec<CellValue>,
    /// Bytes of text copied into cells.
    copied: AtomicUsize,
}

impl From<Vec<CellValue>> for Strings {
    fn from(items: Vec<CellValue>) -> Strings {
        Strings {
            items,
            copied: AtomicUsize::new(0),
        }
    }
}

impl Strings {
    /// String `i`; nothing past [`MAX_SHARED_TEXT`], which [`Self::check`] then reports.
    fn get(&self, i: usize) -> Option<CellValue> {
        let v = self.items.get(i)?;
        let size = match v {
            CellValue::Text(t) => t.len(),
            CellValue::RichText(runs) => runs.iter().map(|r| r.text.len() + SHORT_TEXT).sum(),
            _ => 0,
        };
        if size > SHORT_TEXT && self.copied.fetch_add(size, Ordering::Relaxed) > MAX_SHARED_TEXT {
            return None;
        }
        Some(v.clone())
    }

    /// An error when a text was left out.
    fn check(&self) -> Result<()> {
        if self.copied.load(Ordering::Relaxed) > MAX_SHARED_TEXT {
            return Err(XlsxError::TooMuchText);
        }
        Ok(())
    }
}

/// Reads the content of the `sheetData` element whose start tag was just read.
pub(crate) fn read(r: &mut XmlReader<'_>, sst: &Strings, ws: &mut Worksheet) -> Result<()> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let before = sst.copied.load(Ordering::Relaxed);
        if let Some(n) = parallel::read(r, sst, ws) {
            // The end tag is left to the caller.
            r.advance(n);
            return sst.check();
        }
        // What the pieces copied is gone, and the element is read again.
        sst.copied.store(before, Ordering::Relaxed);
    }
    let mut next_row = Some(0);
    let mut out = Target::new(ws);
    for_children(r, |r, e, empty| {
        read_row(r, e, empty, sst, &mut next_row, &mut out)
    })?;
    out.cells.finish();
    sst.check()
}

/// Receives rows and cells in document order.
trait Sink {
    fn row(&mut self, row: u32, info: RowInfo);
    fn cell(&mut self, at: (u32, u32), cell: Cell);
}

/// The worksheet being read.
struct Target<'a> {
    rows: &'a mut BTreeMap<u32, RowInfo>,
    cells: Fill<'a>,
}

impl<'a> Target<'a> {
    fn new(ws: &'a mut Worksheet) -> Self {
        Target {
            rows: &mut ws.rows,
            cells: Fill::new(&mut ws.cells),
        }
    }
}

impl Sink for Target<'_> {
    fn row(&mut self, row: u32, info: RowInfo) {
        self.rows.insert(row, info);
    }
    fn cell(&mut self, at: (u32, u32), cell: Cell) {
        self.cells.push(at, cell);
    }
}

/// Fills a `BTreeMap` with cells that arrive in ascending order.
///
/// Inserting ascending keys leaves the nodes of the map little more than half full: a
/// full leaf (11 entries) is split after its sixth entry and nothing is ever added to the
/// left part again. With 160 bytes per entry that is most of the memory of a big sheet.
/// Of every 12 entries this therefore inserts the first six and the last one at once —
/// they become one leaf and its separator — and the five in between a little later, when
/// that leaf has been split off and has room for exactly them.
///
/// Only the memory depends on how the standard library splits nodes, never the content:
/// every entry is inserted by key, and entries out of order are inserted as they come.
struct Fill<'a> {
    map: &'a mut BTreeMap<(u32, u32), Cell>,
    /// Entries held back, of the current and the previous group.
    held: std::collections::VecDeque<((u32, u32), Cell)>,
    last: Option<(u32, u32)>,
    /// Position in the group of 12; `None` once an entry came out of order.
    n: Option<u8>,
}

impl<'a> Fill<'a> {
    fn new(map: &'a mut BTreeMap<(u32, u32), Cell>) -> Self {
        let n = map.is_empty().then_some(0);
        Fill {
            map,
            held: std::collections::VecDeque::with_capacity(12),
            last: None,
            n,
        }
    }

    fn push(&mut self, at: (u32, u32), cell: Cell) {
        if self.last.is_some_and(|l| at <= l) {
            self.finish();
            self.n = None;
        }
        self.last = Some(at);
        let Some(n) = self.n else {
            self.map.insert(at, cell);
            return;
        };
        if n == 0 && self.held.len() > 5 {
            for (k, c) in self.held.drain(..5) {
                self.map.insert(k, c);
            }
        }
        if (6..11).contains(&n) {
            self.held.push_back((at, cell));
        } else {
            self.map.insert(at, cell);
        }
        self.n = Some((n + 1) % 12);
    }

    fn finish(&mut self) {
        for (k, c) in self.held.drain(..) {
            self.map.insert(k, c);
        }
    }
}

/// One child of `sheetData`. `next_row` is the row a `row` element without `r` stands
/// for; `None` (unknown: a piece of the sheet) makes such a row an error.
fn read_row(
    r: &mut XmlReader<'_>,
    e: &BytesStart<'_>,
    empty: bool,
    sst: &Strings,
    next_row: &mut Option<u32>,
    out: &mut impl Sink,
) -> Result<()> {
    if e.local_name().as_ref() != "row" {
        return Ok(());
    }
    let (row, info) = if let Some(row) = plain_row(e) {
        (Some(row), None)
    } else {
        let (row, info) = row_info(e);
        (row, Some(info))
    };
    let row = row
        .or(*next_row)
        .ok_or_else(|| XlsxError::Opc(r.err("row without a number")))?;
    *next_row = Some(row + 1);
    if let Some(info) = info.filter(|i| *i != RowInfo::default()) {
        out.row(row, info);
    }
    if empty {
        return Ok(());
    }
    let mut next_col: u32 = 0;
    // Text of `v`, reused from cell to cell.
    let mut vbuf = String::new();
    let end = r.depth() - 1;
    loop {
        if let Some(rest) = r.rest() {
            let mut n = 0;
            while let Some((used, col, cell)) = plain_cell(&rest[n..], next_col, sst) {
                n += used;
                next_col = col + 1;
                if col < MAX_COLS {
                    out.cell((row, col), cell);
                }
            }
            if n > 0 {
                r.advance(n);
            }
        }
        let (e, empty) = match r.read()? {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(_) if r.depth() == end => return Ok(()),
            Event::Eof => return Err(XlsxError::Opc(r.err("unexpected end of document"))),
            _ => continue,
        };
        let depth = r.depth();
        if e.local_name().as_ref() == "c" {
            let (col, cell) = read_cell(r, &e, empty, next_col, sst, &mut vbuf)?;
            next_col = col + 1;
            if col < MAX_COLS {
                out.cell((row, col), cell);
            }
        }
        if !empty && r.depth() == depth {
            r.skip_element()?;
        }
    }
}

/// The zero-based row of a `row` with nothing to keep: only `r` and `spans`.
fn plain_row(e: &BytesStart<'_>) -> Option<u32> {
    let mut row = None;
    for a in e.attributes().flatten() {
        match a.key.as_ref() {
            "r" => row = Some(a.value.parse::<u32>().ok()?),
            "spans" => {}
            _ => return None,
        }
    }
    row.filter(|v| (1..=MAX_ROWS).contains(v)).map(|v| v - 1)
}

/// Number (zero-based, when valid) and properties of a `row` (§18.3.1.73).
fn row_info(e: &BytesStart<'_>) -> (Option<u32>, RowInfo) {
    let mut at = attrs(e);
    let row = take_u32(&mut at, "r")
        .filter(|v| (1..=MAX_ROWS).contains(v))
        .map(|v| v - 1);
    take(&mut at, "spans");
    let custom_format = take_bool(&mut at, "customFormat").unwrap_or(false);
    let s = take_u32(&mut at, "s");
    let info = RowInfo {
        height: take_length(&mut at, "ht"),
        custom_height: take_bool(&mut at, "customHeight").unwrap_or(false),
        hidden: take_bool(&mut at, "hidden").unwrap_or(false),
        outline_level: take_u32(&mut at, "outlineLevel").unwrap_or(0) as u8,
        collapsed: take_bool(&mut at, "collapsed").unwrap_or(false),
        style: if custom_format { s } else { None },
        thick_top: take_bool(&mut at, "thickTop").unwrap_or(false),
        thick_bot: take_bool(&mut at, "thickBot").unwrap_or(false),
        attrs: at,
    };
    (row, info)
}

/// Scans one cell written the usual way at the start of `rest` (white space before it is
/// passed over): attributes `r`, `s` and `t` without entities, and nothing but a `v` in
/// it. Returns the bytes used, the column and the cell; `None` leaves the cell to
/// [`read_cell`], which reads the same from it.
fn plain_cell(rest: &[u8], next_col: u32, sst: &Strings) -> Option<(usize, u32, Cell)> {
    let start = rest.iter().position(|b| !b" \t\r\n".contains(b))?;
    let mut p = rest[start..].strip_prefix(b"<c")?;
    let (mut col, mut style, mut kind) = (None, None, None);
    let empty = loop {
        match p {
            [b'>', tail @ ..] => {
                p = tail;
                break false;
            }
            [b'/', b'>', tail @ ..] => {
                p = tail;
                break true;
            }
            [b' ', name, b'=', b'"', tail @ ..] => {
                // The values read here are short: a column, seven digits, `str`.
                let len = tail.iter().take(12).position(|b| *b == b'"')?;
                let value = &tail[..len];
                match name {
                    b'r' if col.is_none() => col = Some(plain_col(value)?),
                    b's' if style.is_none() => style = Some(u32::try_from(digits(value)?).ok()?),
                    b't' if kind.is_none() => {
                        kind = Some(match value {
                            b"s" => CellType::Shared,
                            b"n" => CellType::Number,
                            b"str" => CellType::Str,
                            b"b" => CellType::Bool,
                            b"e" => CellType::Error,
                            _ => return None,
                        });
                    }
                    _ => return None,
                }
                p = &tail[len + 1..];
            }
            _ => return None,
        }
    };
    let mut value = CellValue::Empty;
    if !empty {
        if let Some(text) = p.strip_prefix(b"<v>") {
            let len = text.iter().position(|b| matches!(b, b'<' | b'&' | b'\r'))?;
            p = text[len..].strip_prefix(b"</v>")?;
            let text = &text[..len];
            let kind = kind.unwrap_or(CellType::Number);
            value = match (kind, digits(text)) {
                // Up to 15 digits convert exactly.
                (CellType::Number, Some(n)) => CellValue::Number(n as f64),
                _ => typed_value(kind, std::str::from_utf8(text).ok()?, sst),
            };
        }
        p = p.strip_prefix(b"</c>")?;
    }
    let cell = Cell {
        value,
        style: style.unwrap_or(0),
        ..Cell::default()
    };
    Some((rest.len() - p.len(), col.unwrap_or(next_col), cell))
}

/// The number written with one to 15 decimal digits.
fn digits(s: &[u8]) -> Option<u64> {
    if s.is_empty() || s.len() > 15 {
        return None;
    }
    s.iter().try_fold(0u64, |n, b| {
        b.is_ascii_digit().then(|| n * 10 + u64::from(b - b'0'))
    })
}

/// Zero-based column of a plain reference such as `B2`.
fn plain_col(s: &[u8]) -> Option<u32> {
    let letters = s.iter().take_while(|b| b.is_ascii_uppercase()).count();
    if !(1..=3).contains(&letters) {
        return None;
    }
    let row = digits(&s[letters..])?;
    let col = s[..letters]
        .iter()
        .fold(0, |n, b| n * 26 + u32::from(b - b'A') + 1);
    ((1..=u64::from(MAX_ROWS)).contains(&row) && col <= MAX_COLS).then(|| col - 1)
}

/// The value of a cell of type `t` whose `v` holds `v` (§18.18.11 ST_CellType).
fn typed_value(t: CellType, v: &str, sst: &Strings) -> CellValue {
    match t {
        CellType::Shared => v
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|i| sst.get(i))
            .unwrap_or_else(|| CellValue::Text(String::new())),
        CellType::Bool => CellValue::Bool(pbool(v.trim())),
        CellType::Error => CellValue::Error(CellError::parse(v.trim())),
        CellType::Str => CellValue::Text(xstring_decode(v)),
        CellType::Date => CellValue::Date(v.to_owned()),
        CellType::Number | CellType::InlineStr => match v.trim().parse::<f64>() {
            Ok(n) if n.is_finite() => CellValue::Number(n),
            _ => CellValue::Error(CellError::Value),
        },
    }
}

/// A `c` element (§18.3.1.4) through the XML reader: its column and content.
fn read_cell(
    r: &mut XmlReader<'_>,
    e: &BytesStart<'_>,
    empty: bool,
    next_col: u32,
    sst: &Strings,
    vbuf: &mut String,
) -> Result<(u32, Cell)> {
    // §18.3.1.4 c attributes, read without building an attribute list.
    let (mut col, mut t) = (None, CellType::Number);
    let mut cell = Cell::default();
    for a in e.attributes().flatten() {
        let raw: &str = &a.value;
        // Entity references are rare in these attributes: unescape only then.
        let unescaped;
        let val: &str = if raw.contains('&') {
            unescaped = bo_opc::xml::unescape(raw);
            &unescaped
        } else {
            raw
        };
        let num = || val.trim().parse::<u32>().ok();
        match a.key.local_name().as_ref() {
            "r" => col = CellRef::parse(val).map(|c| c.col),
            "t" => t = CellType::parse(val),
            "s" => cell.style = num().unwrap_or(0),
            "cm" => cell.cm = num(),
            "vm" => cell.vm = num(),
            "ph" => cell.show_phonetic = pbool(val),
            _ => {}
        }
    }
    let col = col.unwrap_or(next_col);
    let mut has_v = false;
    let mut inline: Option<CellValue> = None;
    vbuf.clear();
    if !empty {
        for_children(r, |r, e, empty| {
            match e.local_name().as_ref() {
                // §18.3.1.96 v
                "v" => {
                    vbuf.clear();
                    if !empty {
                        read_text_into(r, vbuf)?;
                    }
                    has_v = true;
                }
                // §18.3.1.40 f
                "f" => {
                    let mut fa = attrs(e);
                    let ft = take(&mut fa, "t");
                    let range = take(&mut fa, "ref");
                    let si = take_u32(&mut fa, "si");
                    let ca = take_bool(&mut fa, "ca").unwrap_or(false);
                    let kind = match ft.as_deref() {
                        Some("shared") => FormulaKind::Shared {
                            index: si.unwrap_or(0),
                            range,
                        },
                        Some("array") => FormulaKind::Array {
                            range: range.unwrap_or_default(),
                        },
                        Some("dataTable") => FormulaKind::DataTable {
                            range: range.unwrap_or_default(),
                        },
                        _ => {
                            if let Some(rg) = range {
                                fa.push(("ref".into(), rg));
                            }
                            if let Some(si) = si {
                                fa.push(("si".into(), si.to_string()));
                            }
                            FormulaKind::Normal
                        }
                    };
                    let text = if empty {
                        String::new()
                    } else {
                        bo_formula::from_storage(&read_text(r)?)
                    };
                    // A cell of a volatile array's range has an empty `<f ca="1"/>` (observed in
                    // files of the reference): it is a result, not a formula of its own.
                    if !(text.is_empty() && kind == FormulaKind::Normal) {
                        cell.formula = Some(
                            Formula {
                                text,
                                kind,
                                calc_always: ca,
                                attrs: fa,
                                dynamic: false,
                            }
                            .into(),
                        );
                    }
                }
                // §18.3.1.53 is (inline rich string)
                "is" if !empty => inline = Some(crate::read::read_rich(r)?),
                _ => {}
            }
            Ok(())
        })?;
    }
    cell.value = match (t, has_v) {
        (CellType::InlineStr, _) => inline.unwrap_or(CellValue::Empty),
        (_, false) => CellValue::Empty,
        (t, true) => typed_value(t, vbuf, sst),
    };
    Ok((col, cell))
}

/// Reading the rows of a big sheet with several threads.
#[cfg(not(target_arch = "wasm32"))]
mod parallel {
    use super::{read_row, Cell, Result, RowInfo, Sink, Strings, Target, Worksheet, XlsxError};
    use bo_opc::xml::XmlReader;
    use quick_xml::events::Event;
    use std::sync::mpsc::sync_channel;

    /// Below this many bytes of `sheetData` threads gain nothing noticeable.
    const MIN: usize = 4 << 20;
    /// Size of a piece: small enough that the pieces waiting to be stored take little
    /// memory (a cell takes about five times its XML).
    const PIECE: usize = 1 << 20;
    const MAX_THREADS: usize = 8;

    #[derive(Default)]
    struct Piece {
        rows: Vec<(u32, RowInfo)>,
        cells: Vec<((u32, u32), Cell)>,
    }

    impl Sink for Piece {
        fn row(&mut self, row: u32, info: RowInfo) {
            self.rows.push((row, info));
        }
        fn cell(&mut self, at: (u32, u32), cell: Cell) {
            self.cells.push((at, cell));
        }
    }

    /// Reads the rows before `</sheetData>` into `ws`; returns the bytes they take, or
    /// `None` (nothing stored) to have the element read in order: it is small, there is one
    /// processor, or a piece is not made of complete, numbered rows.
    pub(super) fn read(r: &XmlReader<'_>, sst: &Strings, ws: &mut Worksheet) -> Option<usize> {
        let threads = std::thread::available_parallelism()
            .map_or(1, usize::from)
            .min(MAX_THREADS);
        let rest = r.rest()?;
        if threads < 2 || rest.len() < MIN {
            return None;
        }
        // From the back: little follows the rows. A later occurrence (in a comment, say)
        // leaves the real end tag in the last piece, which then fails.
        let end = rfind(rest, b"</sheetData>")?;
        if end < MIN {
            return None;
        }
        read_pieces(&pieces(&rest[..end], PIECE), threads, r.depth(), sst, ws).then_some(end)
    }

    /// Cuts `rows` before `<row ` about every `size` bytes. A cut inside a comment, a
    /// CDATA section or a quoted value leaves an unfinished token in the piece before it.
    pub(super) fn pieces(rows: &[u8], size: usize) -> Vec<&[u8]> {
        let mut out = Vec::with_capacity(rows.len() / size + 1);
        let mut rest = rows;
        while rest.len() > size {
            let Some(at) = rest[size..].windows(5).position(|w| w == b"<row ") else {
                break;
            };
            let (piece, tail) = rest.split_at(size + at);
            out.push(piece);
            rest = tail;
        }
        out.push(rest);
        out
    }

    pub(super) fn read_pieces(
        pieces: &[&[u8]],
        threads: usize,
        depth: usize,
        sst: &Strings,
        ws: &mut Worksheet,
    ) -> bool {
        let done = std::thread::scope(|s| {
            // Thread `t` reads the pieces t, t + threads, … and waits while its last one has
            // not been taken: the pieces are stored in order and few exist at a time.
            let results: Vec<_> = (0..threads)
                .map(|t| {
                    let (tx, rx) = sync_channel(1);
                    s.spawn(move || {
                        for piece in pieces.iter().skip(t).step_by(threads) {
                            let read = read_piece(piece, depth, sst);
                            let failed = read.is_err();
                            if tx.send(read).is_err() || failed {
                                return;
                            }
                        }
                    });
                    rx
                })
                .collect();
            let mut out = Target::new(ws);
            for i in 0..pieces.len() {
                let Ok(Ok(piece)) = results[i % threads].recv() else {
                    return false;
                };
                for (row, info) in piece.rows {
                    out.row(row, info);
                }
                for (at, cell) in piece.cells {
                    out.cell(at, cell);
                }
            }
            out.cells.finish();
            true
        });
        if !done {
            ws.rows.clear();
            ws.cells.clear();
        }
        done
    }

    fn read_piece(xml: &[u8], depth: usize, sst: &Strings) -> Result<Piece> {
        let mut out = Piece::default();
        let mut next_row = None;
        let mut r = XmlReader::at_depth(xml, "", depth);
        loop {
            let (e, empty) = match r.read()? {
                Event::Start(e) => (e, false),
                Event::Empty(e) => (e, true),
                Event::Eof if r.depth() == depth => return Ok(out),
                Event::Eof | Event::End(_) => {
                    return Err(XlsxError::Opc(r.err("not made of complete rows")))
                }
                _ => continue,
            };
            let d = r.depth();
            read_row(&mut r, &e, empty, sst, &mut next_row, &mut out)?;
            if !empty && r.depth() == d {
                r.skip_element()?;
            }
        }
    }

    fn rfind(data: &[u8], what: &[u8]) -> Option<usize> {
        data.windows(what.len()).rposition(|w| w == what)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sst() -> Strings {
        Strings::from(vec![
            CellValue::Text("a".into()),
            CellValue::Text("ế _x0041_".into()),
            CellValue::RichText(vec![bo_model::sheet::TextRun {
                text: "r".into(),
                font: None,
            }]),
        ])
    }

    #[test]
    fn one_long_string_named_by_many_cells() {
        let sst = Strings::from(vec![
            CellValue::Text("x".repeat(1 << 20)),
            CellValue::Text("y".into()),
        ]);
        for _ in 0..513 {
            assert!(sst.get(0).is_some());
        }
        assert!(sst.check().is_err());
        assert!(sst.get(0).is_none());
        assert!(sst.get(1).is_some());
        assert!(sst.get(2).is_none());
    }

    fn sheet(rows: &str) -> std::result::Result<Worksheet, String> {
        let xml = format!("<sheetData>{rows}</sheetData>");
        let mut r = XmlReader::new(xml.as_bytes(), "/s.xml");
        r.read().unwrap();
        let mut ws = Worksheet::default();
        read(&mut r, &sst(), &mut ws).map_err(|e| e.to_string())?;
        assert_eq!(r.depth(), 0);
        Ok(ws)
    }

    fn cut(rows: &str, size: usize) -> Option<Worksheet> {
        let mut ws = Worksheet::default();
        let pieces = parallel::pieces(rows.as_bytes(), size);
        assert_eq!(pieces.concat(), rows.as_bytes());
        parallel::read_pieces(&pieces, 3, 1, &sst(), &mut ws).then_some(ws)
    }

    /// An unknown attribute on every cell keeps [`plain_cell`] away from it.
    fn without_scanner(rows: &str) -> String {
        rows.replace("<c", "<c zz=\"1\"")
    }

    #[test]
    fn plain_cells_are_scanned() {
        let sst = sst();
        let cell = |xml: &str| plain_cell(xml.as_bytes(), 7, &sst);
        let (n, col, c) = cell("<c r=\"AB12\" s=\"3\"><v>1.5</v></c><c").unwrap();
        assert_eq!((n, col), (32, 27));
        assert_eq!(c, Cell::new(CellValue::Number(1.5)).with_style(3));
        let (n, col, c) = cell(" \n<c t=\"s\"><v>1</v></c>").unwrap();
        assert_eq!((n, col), (23, 7));
        assert_eq!(c.value, sst.items[1]);
        assert_eq!(cell("<c r=\"XFD1\"/>").unwrap().1, MAX_COLS - 1);
        for other in [
            "<c r=\"XFE1\"/>",
            "<c r=\"A0\"/>",
            "<c r=\"$A$1\"/>",
            "<c r=\"a1\"/>",
            "<c r=\"A1\" r=\"B1\"/>",
            "<c r=\"A1\"><f>1</f><v>1</v></c>",
            "<c t=\"str\"><v>a&amp;b</v></c>",
            "<c t=\"str\"><v>a\r\nb</v></c>",
            "<c t=\"d\"><v>2026-01-01</v></c>",
            "<c ><v>1</v></c>",
            "<c><v>1</v> </c>",
            "<c><v>1</v>",
            "<cc><v>1</v></cc>",
            "<c",
            "</row>",
            "",
        ] {
            assert!(cell(other).is_none(), "{other}");
        }
    }

    /// The scanner, the threads and the plain XML reader agree on generated rows, odd
    /// ones included.
    #[test]
    fn every_way_of_reading_gives_the_same_sheet() {
        const CELLS: &[&str] = &[
            "<c r=\"@\"><v>12</v></c>",
            "<c r=\"@\" s=\"4\"><v>-1.25E-3</v></c>",
            "<c r=\"@\" t=\"s\"><v>1</v></c>",
            "<c r=\"@\" s=\"1\" t=\"s\"><v>2</v></c>",
            "<c r=\"@\" t=\"s\"><v>99</v></c>",
            "<c r=\"@\" t=\"str\"><v> x_x0041_ế </v></c>",
            "<c r=\"@\" t=\"b\"><v>1</v></c>",
            "<c r=\"@\" t=\"e\"><v>#N/A</v></c>",
            "<c r=\"@\" s=\"2\"/>",
            "<c r=\"@\"></c>",
            "<c><v>007</v></c>",
            "<c t=\"n\"><v>12345678901234567890</v></c>",
            "<c><v>abc</v></c>",
            "<c><v/></c>",
            "<c><v></v></c>",
            "<c r=\"$C$3\"><v>1</v></c>",
            "<c r=\"b2\"><v>1</v></c>",
            "<c r=\"ZZZZ1\"><v>1</v></c>",
            "<c r=\"XFD9\"><v>1</v></c><c><v>5</v></c>",
            "<c r=\"@\" s=\"&#49;\"><v>1</v></c>",
            "<c r=\"@\" cm=\"1\" vm=\"2\" ph=\"1\"><v>1</v></c>",
            "<c r=\"@\"><f>A1+1</f><v>3</v></c>",
            "<c r=\"@\"><f t=\"shared\" ref=\"A1:A3\" si=\"0\">B1</f><v>3</v></c>",
            "<c r=\"@\" t=\"inlineStr\"><is><t>in</t></is></c>",
            "<c r=\"@\" t=\"str\"><v>a&lt;b\r\n</v></c>",
            "<c r=\"@\" t=\"d\"><v>2026-12-26</v></c>",
            "<c r=\"@\"><v>1</v><extLst><ext/></extLst></c>",
            "<!-- <c r=\"A1\"/> -->",
            " \n ",
            "<x><c r=\"A1\"><v>9</v></c></x>",
        ];
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut below = |n: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % n as u64) as usize
        };
        for round in 0..200 {
            let mut rows = String::new();
            let mut row = 0;
            for _ in 0..below(40) {
                // Mostly ascending; now and then the same row again or an earlier one.
                row = match below(12) {
                    0 => row,
                    1 => row / 2,
                    _ => row + 1 + below(3) as u32,
                };
                let n = row + 1;
                rows.push_str(&match below(6) {
                    0 => format!("<row r=\"{n}\" spans=\"1:3\" ht=\"20\" customHeight=\"1\">"),
                    1 => format!("<row r=\"{n}\" s=\"2\" customFormat=\"1\" x:dy=\"0.2\">"),
                    2 => format!("<row r=\"{n}\"/><row r=\"{n}\">"),
                    _ => format!("<row r=\"{n}\" spans=\"1:3\">"),
                });
                let mut col = 0;
                for _ in 0..below(30) {
                    let c = CELLS[if below(3) == 0 {
                        below(CELLS.len())
                    } else {
                        below(4)
                    }];
                    let at = CellRef::new(row, col).to_string();
                    rows.push_str(&c.replace('@', &at));
                    col += 1 + below(2) as u32;
                }
                rows.push_str("</row>");
            }
            let whole = sheet(&rows).unwrap();
            assert_eq!(whole, sheet(&without_scanner(&rows)).unwrap(), "{round}");
            for size in [1, 200, 1500] {
                assert_eq!(Some(&whole), cut(&rows, size).as_ref(), "{round} {size}");
            }
        }
    }

    /// Whatever a piece cannot judge alone is refused, not guessed.
    #[test]
    fn odd_sheets_are_not_read_in_pieces() {
        let row = |n: u32| format!("<row r=\"{n}\"><c><v>{n}</v></c></row>");
        let fine = row(1) + &row(2) + &row(3);
        assert_eq!(cut(&fine, 1), sheet(&fine).ok());
        for odd in [
            // Rows without a number count from the row before.
            row(1) + "<row spans=\"1:1\"><c><v>5</v></c></row>",
            // Cuts inside a comment, a CDATA section and a quoted value.
            row(1) + "<!-- <row r=\"8\"/> -->" + &row(2),
            row(1) + "<![CDATA[ <row r=\"8\"/> ]]>" + &row(2),
            row(1) + "<x a=\" <row r='8'/> \"/>" + &row(2),
            // Rows inside another element are not rows of the sheet.
            row(1) + "<x>" + &row(7) + "</x>" + &row(2),
        ] {
            assert!(cut(&odd, 1).is_none(), "{odd}");
            assert!(sheet(&odd).is_ok(), "{odd}");
        }
        for broken in [row(1) + "<row r=\"2\"><c></row>", row(1) + "</x>" + &row(2)] {
            assert!(cut(&broken, 1).is_none());
            assert!(sheet(&broken).is_err());
        }
    }

    #[test]
    fn filled_maps_equal_inserted_ones() {
        for len in [0, 1, 5, 6, 11, 12, 13, 23, 24, 25, 400] {
            for swap in [None, Some(3), Some(17)] {
                let mut keys: Vec<(u32, u32)> = (0..len).map(|i| (i / 7, i % 7)).collect();
                if let Some(at) = swap.filter(|s| s + 9 < keys.len()) {
                    keys.swap(at, at + 9);
                    keys.push(keys[at]);
                }
                let cell = |i: usize| Cell::new(CellValue::Number(i as f64));
                let mut want = BTreeMap::new();
                let mut got = BTreeMap::new();
                let mut fill = Fill::new(&mut got);
                for (i, k) in keys.iter().enumerate() {
                    want.insert(*k, cell(i));
                    fill.push(*k, cell(i));
                }
                fill.finish();
                assert_eq!(got, want);
            }
        }
    }
}
