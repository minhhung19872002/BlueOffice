//! Tables of a `.doc` ([MS-DOC] §2.4.3 Overview of Tables, §2.6.3 Table Properties).
//!
//! The text of a table is a run of paragraphs with a table depth; the mark that ends a row
//! carries what the row looks like ([`RowLook`]), its cells by the position of their edges.

use crate::bytes::{i16_at, u16_at, u32_at, u8_at};
use crate::doc::{ico_color, sprms};
use bo_model::{
    Alignment, Block, Border, Borders, Cell, CellProps, CellVAlign, Color, GridSkip, HeightRule,
    Paragraph, Raw, RevMark, RevisionInfo, Row, RowProps, RowPropsChange, Table, TableFloat,
    TableProps, TableWidth, TextDirection, Twips, VMerge,
};
use std::iter::Peekable;

/// Most columns of a row (§2.9.321 TDefTableOperand.NumberOfColumns).
const MAX_COLS: usize = 63;
/// Deepest nesting followed; deeper text stays in the cell it is in.
const MAX_DEPTH: u32 = 16;
/// Edges as near as this (twips) are the same column of the grid.
const SAME_EDGE: i32 = 5;

/// What ends a paragraph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum End {
    /// The paragraph only.
    Paragraph,
    /// The last paragraph of a cell.
    Cell,
    /// The mark after the cells of a row; it has no text of its own.
    Row(Box<RowLook>),
}

/// A paragraph with its place in the tables.
#[derive(Debug, Clone)]
pub(crate) struct Par {
    pub para: Paragraph,
    /// Tables around it (0: none).
    pub depth: u32,
    pub end: End,
}

/// One cell of [`RowLook`] (§2.9.313 TC80 and the sprms for ranges of cells).
#[derive(Debug, Clone, Default, PartialEq)]
struct CellLook {
    /// §2.9.317 TCGRF.horzMerge
    joined: u8,
    /// §2.9.342 VerticalMergeFlag
    down: u8,
    align: u8,
    flow: u8,
    /// Top, left, bottom, right, then the two diagonals.
    borders: [Option<Border>; 6],
    fill: Option<Color>,
}

/// The properties of a row.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct RowLook {
    /// The id of the table style.
    pub style: Option<String>,
    /// The row was inserted, deleted.
    pub changes: [Option<RevMark>; 2],
    /// Who changed its formats, and the row before that.
    pub format: Option<(RevisionInfo, Box<RowLook>)>,
    /// Edges of the cells from the left margin of the text, one more than there are cells.
    edges: Vec<i32>,
    cells: Vec<CellLook>,
    /// Top, left, bottom, right, between rows, between columns.
    borders: [Option<Border>; 6],
    align: Option<Alignment>,
    gap: i32,
    header: bool,
    whole: bool,
    height: i32,
    width: Option<TableWidth>,
    autofit: bool,
    rtl: bool,
    /// Top, left, bottom, right.
    margins: [Option<i32>; 4],
    spacing: i32,
    float: Option<TableFloat>,
}

/// §2.9.? BrcType as ECMA-376 Part 1, §17.18.2 ST_Border names it.
fn border_style(t: u8) -> &'static str {
    match t {
        0 | 0xFF => "nil",
        2 => "thick",
        3 => "double",
        6 => "dotted",
        7 => "dashed",
        8 => "dotDash",
        9 => "dotDotDash",
        10 => "triple",
        11 => "thinThickSmallGap",
        12 => "thickThinSmallGap",
        13 => "thinThickThinSmallGap",
        14 => "thinThickMediumGap",
        15 => "thickThinMediumGap",
        16 => "thinThickThinMediumGap",
        17 => "thinThickLargeGap",
        18 => "thickThinLargeGap",
        19 => "thinThickThinLargeGap",
        20 => "wave",
        21 => "doubleWave",
        22 => "dashSmallGap",
        23 => "dashDotStroked",
        24 => "threeDEmboss",
        25 => "threeDEngrave",
        26 => "outset",
        27 => "inset",
        _ => "single",
    }
}

fn border(width: u8, kind: u8, color: Option<Color>, tail: u8) -> Border {
    Border {
        style: border_style(kind).to_owned(),
        size: u32::from(width),
        color,
        space: u32::from(tail & 0x1F),
        shadow: tail & 0x20 != 0,
        frame: tail & 0x40 != 0,
        theme: None,
    }
}

/// §2.9.16 Brc80: width, kind, colour of the palette, distance. All bits: no border is said.
pub(crate) fn brc80(d: &[u8]) -> Option<Border> {
    let b = d.get(..4)?;
    (b != [0xFF; 4]).then(|| border(b[0], b[1], ico_color(b[2]), b[3]))
}

/// §2.9.15 Brc: a colour of its own, width, kind, distance.
pub(crate) fn brc(d: &[u8]) -> Option<Border> {
    let b = d.get(..8)?;
    (b[4..] != [0xFF; 4]).then(|| border(b[4], b[5], colorref(b), b[6]))
}

/// §2.9.43 COLORREF; `None`: automatic.
pub(crate) fn colorref(d: &[u8]) -> Option<Color> {
    let c = d.get(..4)?;
    (c[3] == 0).then(|| Color {
        r: c[0],
        g: c[1],
        b: c[2],
    })
}

/// The colour a pattern (§2.9.121 Ipat) of two colours gives from afar.
pub(crate) fn mixed(fore: Option<Color>, back: Option<Color>, pattern: u16) -> Option<Color> {
    let share = match pattern {
        0 | 0xFFFF => return back,
        1 => 100,
        2 => 5,
        3 => 10,
        4 => 20,
        5 => 25,
        7 => 40,
        8 => 50,
        9 => 60,
        10 => 70,
        11 => 75,
        12 => 80,
        13 => 90,
        35 => 3,
        36 => 8,
        37 => 13,
        38 => 15,
        39 => 18,
        40 => 23,
        41 => 28,
        42 => 33,
        43 => 35,
        44 => 38,
        45 => 43,
        46 => 45,
        47 => 48,
        48 => 53,
        49 => 55,
        50 => 58,
        51 => 63,
        52 => 65,
        53 => 68,
        54 => 73,
        55 => 78,
        56 => 83,
        57 => 85,
        58 => 88,
        59 => 93,
        60 => 95,
        61 => 98,
        // Stripes and grids.
        _ => 30,
    };
    let f = fore.unwrap_or(Color { r: 0, g: 0, b: 0 });
    let b = back.unwrap_or(Color {
        r: 255,
        g: 255,
        b: 255,
    });
    let mix = |f: u8, b: u8| {
        let v = (u32::from(f) * share + u32::from(b) * (100 - share)) / 100;
        u8::try_from(v).unwrap_or(u8::MAX)
    };
    Some(Color {
        r: mix(f.r, b.r),
        g: mix(f.g, b.g),
        b: mix(f.b, b.b),
    })
}

/// §2.9.249 SHD: two colours and a pattern, 10 bytes.
pub(crate) fn shd(d: &[u8]) -> Option<Color> {
    mixed(
        colorref(d),
        colorref(d.get(4..)?),
        u16_at(d, 8).unwrap_or(0),
    )
}

/// §2.9.248 Shd80: the same with colours of the palette.
pub(crate) fn shd80(v: u16) -> Option<Color> {
    if v == 0xFFFF {
        return None;
    }
    let ico = |v: u16| ico_color(u8::try_from(v & 0x1F).unwrap_or(0));
    mixed(ico(v), ico(v >> 5), v >> 10)
}

/// §2.9.85 FtsWWidth_Table: a unit and a number.
fn width(d: &[u8]) -> Option<TableWidth> {
    let v = i32::from(i16_at(d, 1).ok()?);
    match u8_at(d, 0).ok()? {
        1 => Some(TableWidth::Auto),
        2 => u32::try_from(v).ok().map(TableWidth::Pct),
        3 => Some(TableWidth::Dxa(Twips(v))),
        _ => None,
    }
}

impl RowLook {
    /// The cells of an ItcFirstLim at the start of `d`.
    fn range(&mut self, d: &[u8]) -> impl Iterator<Item = &mut CellLook> {
        let first = d.first().copied().map_or(0, usize::from);
        let lim = d.get(1).copied().map_or(0, usize::from);
        (self.cells.iter_mut().take(lim)).skip(first)
    }

    fn height(&self) -> Option<(Twips, HeightRule)> {
        match self.height {
            0 => None,
            h if h < 0 => Some((Twips(-h), HeightRule::Exact)),
            h => Some((Twips(h), HeightRule::AtLeast)),
        }
    }

    /// Applies the table properties among `grpprl`.
    pub(crate) fn apply(&mut self, grpprl: &[u8]) {
        for (sprm, op) in sprms(grpprl) {
            let int = i32::from(i16_at(op, 0).unwrap_or(0));
            let on = op.first().is_some_and(|b| *b != 0);
            // The operand after the count of its bytes.
            let var = op.get(1..).unwrap_or_default();
            match sprm {
                // sprmTDefTable
                0xD608 => self.define(op.get(2..).unwrap_or_default()),
                // sprmTJc90, sprmTJc
                0x5400 | 0x548A => {
                    self.align = match int {
                        1 => Some(Alignment::Center),
                        2 => Some(Alignment::Right),
                        _ => None,
                    }
                }
                // sprmTDxaLeft, sprmTDxaGapHalf
                0x9601 => {
                    let by = int - self.gap - self.edges.first().copied().unwrap_or(0);
                    self.edges.iter_mut().for_each(|e| *e += by);
                }
                0x9602 => self.gap = int,
                // sprmTFCantSplit90, sprmTFCantSplit
                0x3403 | 0x3466 => self.whole = on,
                0x3404 => self.header = on,
                0x9407 => self.height = int,
                0x3615 => self.autofit = on,
                0x560B | 0x5664 => self.rtl = on,
                0xF614 => self.width = width(op),
                // sprmTTableBorders80, sprmTTableBorders
                0xD605 => {
                    for (b, d) in self.borders.iter_mut().zip(var.chunks_exact(4)) {
                        *b = brc80(d).filter(|b| b.style != "nil");
                    }
                }
                0xD613 => {
                    for (b, d) in self.borders.iter_mut().zip(var.chunks_exact(8)) {
                        *b = brc(d).filter(|b| b.style != "nil");
                    }
                }
                // sprmTDefTableShd80; sprmTDefTableShd and for the cells from 23 and 45 on
                0xD609 => {
                    for (c, d) in self.cells.iter_mut().zip(var.chunks_exact(2)) {
                        c.fill = shd80(u16::from_le_bytes([d[0], d[1]]));
                    }
                }
                0xD612 | 0xD616 | 0xD60C => {
                    let from = match sprm {
                        0xD612 => 0,
                        0xD616 => 22,
                        _ => 44,
                    };
                    for (c, d) in (self.cells.iter_mut().skip(from)).zip(var.chunks_exact(10)) {
                        c.fill = shd(d);
                    }
                }
                // sprmTSetShd
                0xD62D => {
                    let fill = shd(var.get(2..).unwrap_or_default());
                    self.range(var).for_each(|c| c.fill = fill);
                }
                // sprmTBrcTopCv, sprmTBrcLeftCv, sprmTBrcBottomCv, sprmTBrcRightCv
                0xD61A..=0xD61D => {
                    let side = usize::from(sprm - 0xD61A);
                    for (c, d) in self.cells.iter_mut().zip(var.chunks_exact(4)) {
                        if let Some(b) = &mut c.borders[side] {
                            b.color = colorref(d);
                        }
                    }
                }
                // sprmTSetBrc80, sprmTSetBrc: a range, the sides, a border
                0xD620 | 0xD62F => {
                    let sides = var.get(2).copied().unwrap_or(0);
                    let d = var.get(3..).unwrap_or_default();
                    let line = if sprm == 0xD620 { brc80(d) } else { brc(d) };
                    for c in self.range(var) {
                        for (k, b) in c.borders.iter_mut().enumerate() {
                            if sides & (1 << k) != 0 {
                                b.clone_from(&line);
                            }
                        }
                    }
                }
                // sprmTMerge, sprmTSplit
                0x5624 | 0x5625 => {
                    let mut first = true;
                    for c in self.range(op) {
                        c.joined = match (sprm, first) {
                            (0x5625, _) => 0,
                            (_, true) => 2,
                            _ => 1,
                        };
                        first = false;
                    }
                }
                // sprmTTextFlow
                0x7629 => {
                    let flow = op.get(2).copied().unwrap_or(0);
                    self.range(op).for_each(|c| c.flow = flow);
                }
                // sprmTVertMerge: one cell and how it goes on
                0xD62B => {
                    if let (Some(&c), Some(&v)) = (var.first(), var.get(1)) {
                        if let Some(c) = self.cells.get_mut(usize::from(c)) {
                            c.down = v;
                        }
                    }
                }
                // sprmTVertAlign
                0xD62C => {
                    let align = var.get(2).copied().unwrap_or(0);
                    self.range(var).for_each(|c| c.align = align);
                }
                // sprmTCellPaddingDefault, sprmTCellSpacingDefault: §2.9.47 CSSA
                0xD634 | 0xD633 => {
                    let (Some(&sides), Some(3), Ok(w)) = (var.get(2), var.get(3), u16_at(var, 4))
                    else {
                        continue;
                    };
                    if sprm == 0xD633 {
                        self.spacing = i32::from(w);
                        continue;
                    }
                    for (k, m) in self.margins.iter_mut().enumerate() {
                        if sides & (1 << k) != 0 {
                            *m = Some(i32::from(w));
                        }
                    }
                }
                _ => self.apply_float(sprm, op),
            }
        }
    }

    /// The place of a table beside the text (sprmTPc and what follows it).
    fn apply_float(&mut self, sprm: u16, op: &[u8]) {
        if !matches!(sprm, 0x360D | 0x940E..=0x9411 | 0x941E | 0x941F) {
            return;
        }
        let v = u16_at(op, 0).unwrap_or(0);
        let int = Twips(i32::from(v.cast_signed()));
        let f = self.float.get_or_insert_with(|| TableFloat {
            left_from_text: Twips(0),
            right_from_text: Twips(0),
            top_from_text: Twips(0),
            bottom_from_text: Twips(0),
            horz_anchor: Some("text".into()),
            vert_anchor: Some("page".into()),
            x: Twips(0),
            x_align: None,
            y: Twips(0),
            y_align: None,
        });
        let named = |names: [&str; 5]| {
            // §22.9.2.18 ST_XAlign, §22.9.2.20 ST_YAlign: 0xFFFC, 0xFFF8, …
            let k = usize::from(u16::MAX - v) / 4;
            (v >= 0xFFEC && v.is_multiple_of(4)).then(|| names[k].to_owned())
        };
        match sprm {
            // §2.9.210 PositionCodeOperand: two bits each of the anchors.
            0x360D => {
                let b = op.first().copied().unwrap_or(0);
                let (vert, horz) = (["margin", "page", "text"], ["text", "margin", "page"]);
                let name = |n: [&str; 3], k: u8| n.get(usize::from(k & 3)).map(|s| (*s).to_owned());
                f.vert_anchor = name(vert, b >> 4);
                f.horz_anchor = name(horz, b >> 6);
            }
            // Positions are stored one more than they are.
            0x940E => {
                f.x_align = named(["center", "right", "inside", "outside", "outside"]);
                f.x = Twips(if f.x_align.is_some() { 0 } else { int.0 - 1 });
                if v == 0 {
                    (f.x, f.x_align) = (Twips(0), Some("left".into()));
                }
            }
            0x940F => {
                f.y_align = named(["top", "center", "bottom", "inside", "outside"]);
                f.y = Twips(if f.y_align.is_some() { 0 } else { int.0 - 1 });
                if v == 0 {
                    (f.y, f.y_align) = (Twips(0), Some("inline".into()));
                }
            }
            0x9410 => f.left_from_text = int,
            0x9411 => f.top_from_text = int,
            0x941E => f.right_from_text = int,
            _ => f.bottom_from_text = int,
        }
    }

    /// §2.9.321 TDefTableOperand after its size: the columns, their edges, a TC80 for each.
    fn define(&mut self, d: &[u8]) {
        let n = d.first().copied().map_or(0, usize::from).min(MAX_COLS);
        self.edges = (0..=n)
            .map_while(|k| i16_at(d, 1 + 2 * k).ok().map(i32::from))
            .collect();
        for k in 1..self.edges.len() {
            self.edges[k] = self.edges[k].max(self.edges[k - 1]);
        }
        let n = self.edges.len().saturating_sub(1);
        self.cells = (0..n)
            .map(|k| {
                let tc = d.get(1 + 2 * (n + 1) + 20 * k..).unwrap_or_default();
                let Ok(bits) = u16_at(tc, 0) else {
                    return CellLook::default();
                };
                let part = |at: u16, mask: u16| u8::try_from(bits >> at & mask).unwrap_or(0);
                let mut c = CellLook {
                    joined: part(0, 3),
                    flow: part(2, 7),
                    down: part(5, 3),
                    align: part(7, 3),
                    ..CellLook::default()
                };
                for (side, b) in c.borders.iter_mut().take(4).enumerate() {
                    // Nothing at all says as little as every bit does.
                    let bytes = tc.get(4 + 4 * side..).unwrap_or_default();
                    *b = brc80(bytes).filter(|_| u32_at(bytes, 0).is_ok_and(|v| v != 0));
                }
                c
            })
            .collect();
    }

    fn table_props(&self) -> TableProps {
        let margin = |k: usize, or: i32| Twips(self.margins[k].unwrap_or(or));
        let [top, left, bottom, right, inside_h, inside_v] = self.borders.clone();
        let mut props = TableProps {
            style: self.style.clone(),
            width: Some(self.width.unwrap_or(TableWidth::Auto)),
            align: self.align,
            indent: (self.align.is_none() && self.float.is_none())
                .then(|| Twips(self.edges.first().copied().unwrap_or(0) + margin(1, 108).0)),
            borders: self.borders.iter().any(Option::is_some).then_some(Borders {
                top,
                left,
                bottom,
                right,
                inside_h,
                inside_v,
            }),
            fixed_layout: !self.autofit,
            cell_margin: Some((margin(1, 108), margin(3, 108))),
            cell_margin_vertical: (self.margins[0].is_some() || self.margins[2].is_some())
                .then(|| (margin(0, 0), margin(2, 0))),
            float: self.float.clone(),
            ..TableProps::default()
        };
        if self.rtl {
            props.unknown.push(Raw::new("<w:bidiVisual/>", 0));
        }
        if self.spacing > 0 {
            props.set_cell_spacing(Some(Twips(self.spacing)));
        }
        props
    }
}

/// `pars` as blocks, those with a depth as tables.
pub(crate) fn blocks(pars: Vec<Par>) -> Vec<Block> {
    level(&mut pars.into_iter().peekable(), 0)
}

fn level(pars: &mut Peekable<std::vec::IntoIter<Par>>, depth: u32) -> Vec<Block> {
    let mut out = Vec::new();
    while let Some(p) = pars.peek() {
        if p.depth > depth && depth < MAX_DEPTH {
            out.push(Block::Table(table(pars, depth + 1)));
        } else if let Some(p) = pars.next() {
            if !matches!(p.end, End::Row(_)) {
                out.push(Block::Paragraph(p.para));
            }
        }
    }
    out
}

/// The rows at the head of `pars` that are `depth` deep.
fn table(pars: &mut Peekable<std::vec::IntoIter<Par>>, depth: u32) -> Table {
    let mut rows: Vec<(RowLook, Vec<Vec<Block>>)> = Vec::new();
    let mut cells: Vec<Vec<Block>> = Vec::new();
    let mut cell: Vec<Block> = Vec::new();
    while let Some(p) = pars.next_if(|p| p.depth >= depth) {
        if p.depth > depth && depth < MAX_DEPTH {
            // One paragraph is taken already: it leads those of the inner table.
            let mut inner = vec![p];
            while let Some(p) = pars.next_if(|p| p.depth > depth) {
                inner.push(p);
            }
            cell.push(Block::Table(table(
                &mut inner.into_iter().peekable(),
                depth + 1,
            )));
            continue;
        }
        match p.end {
            End::Row(look) => {
                if !cell.is_empty() {
                    cells.push(std::mem::take(&mut cell));
                }
                rows.push((*look, std::mem::take(&mut cells)));
            }
            end => {
                cell.push(Block::Paragraph(p.para));
                if end == End::Cell {
                    cells.push(std::mem::take(&mut cell));
                }
            }
        }
    }
    // A damaged file: cells without the end of their row.
    if !cell.is_empty() {
        cells.push(cell);
    }
    if !cells.is_empty() {
        rows.push((RowLook::default(), cells));
    }
    build(rows)
}

fn build(mut rows: Vec<(RowLook, Vec<Vec<Block>>)>) -> Table {
    // Each cell needs edges.
    for (look, cells) in &mut rows {
        let n = look.cells.len().max(cells.len()).max(1);
        look.cells.resize(n, CellLook::default());
        while look.edges.len() <= n {
            let last = look.edges.last().map_or(-108, |e| e + 1440);
            look.edges.push(last);
        }
    }
    let mut all: Vec<i32> = rows.iter().flat_map(|r| r.0.edges.clone()).collect();
    all.sort_unstable();
    let mut grid: Vec<i32> = Vec::new();
    for e in all {
        if grid.last().is_none_or(|g| e - g > SAME_EDGE) {
            grid.push(e);
        }
    }
    // The column line an edge is on.
    let line = |e: i32| grid.partition_point(|g| *g <= e).saturating_sub(1);
    let left = grid.first().copied().unwrap_or(0);
    let mut props = rows.first().map(|r| r.0.table_props()).unwrap_or_default();
    if let (Some(i), Some(first)) = (&mut props.indent, rows.first()) {
        i.0 += left - first.0.edges.first().copied().unwrap_or(left);
    }
    let whole = rows
        .first()
        .map(|r| r.0.borders.clone())
        .unwrap_or_default();
    let count = rows.len();
    let out = (rows.into_iter().enumerate())
        .map(|(n, (mut look, cells))| {
            let [ins, del] = std::mem::take(&mut look.changes);
            let (first, last) = (line(look.edges[0]), line(look.edges[look.cells.len()]));
            let skip = |a: usize, b: usize| GridSkip {
                cols: u32::try_from(b.saturating_sub(a)).unwrap_or(0),
                width: (b > a).then(|| TableWidth::Dxa(Twips(grid[b] - grid[a]))),
            };
            let props = RowProps {
                header: look.header,
                cant_split: look.whole,
                height: look.height(),
                before: skip(0, first),
                after: skip(last, grid.len().saturating_sub(1)),
                ins,
                del,
                // §17.13.5.37 trPrChange
                change: look.format.take().map(|(info, old)| {
                    Box::new(RowPropsChange {
                        info,
                        header: old.header,
                        cant_split: old.whole,
                        height: old.height(),
                    })
                }),
                ..RowProps::default()
            };
            // Borders of the row where they are not those of the table.
            let own = (look.borders != whole).then_some(&look.borders);
            let place = Place { n, count, own };
            Row {
                props,
                cells: row_cells(&look, cells, &line, &place),
            }
        })
        .collect();
    Table {
        props,
        grid: grid.windows(2).map(|w| Twips(w[1] - w[0])).collect(),
        grid_change: None,
        rows: out,
        src: None,
    }
}

/// Where a row is in its table and the borders it has of its own.
struct Place<'a> {
    n: usize,
    count: usize,
    own: Option<&'a [Option<Border>; 6]>,
}

fn row_cells(
    look: &RowLook,
    cells: Vec<Vec<Block>>,
    line: &dyn Fn(i32) -> usize,
    at: &Place<'_>,
) -> Vec<Cell> {
    let mut texts = cells.into_iter();
    let mut out: Vec<Cell> = Vec::new();
    let n = look.cells.len();
    for (k, c) in look.cells.iter().enumerate() {
        let mut blocks = texts.next().unwrap_or_default();
        let (from, to) = (look.edges[k], look.edges[k + 1]);
        let span = line(to).saturating_sub(line(from));
        if (c.joined == 1 || span == 0) && !out.is_empty() {
            // Its room goes to the cell before it.
            if let Some(last) = out.last_mut() {
                last.props.grid_span += u32::try_from(span).unwrap_or(0);
                if let Some(TableWidth::Dxa(w)) = &mut last.props.width {
                    w.0 += to - from;
                }
                if let (Some(b), Some(right)) = (&mut last.props.borders, &c.borders[3]) {
                    b.right = Some(right.clone());
                }
            }
            continue;
        }
        let side = |s: usize, outer: bool, inner: usize| {
            let row = at
                .own
                .and_then(|b| b[if outer { s } else { inner }].clone());
            c.borders[s].clone().or(row)
        };
        let borders = Borders {
            top: side(0, at.n == 0, 4),
            left: side(1, k == 0, 5),
            bottom: side(2, at.n + 1 == at.count, 4),
            right: side(3, k + 1 == n, 5),
            ..Borders::default()
        };
        if !matches!(blocks.last(), Some(Block::Paragraph(_))) {
            // ECMA-376 Part 1, §17.4.65 tc: a cell ends with a paragraph.
            blocks.push(Block::Paragraph(Paragraph::default()));
        }
        out.push(Cell {
            props: CellProps {
                width: Some(TableWidth::Dxa(Twips(to - from))),
                grid_span: u32::try_from(span).unwrap_or(1).max(1),
                v_merge: match c.down {
                    0 => None,
                    1 => Some(VMerge::Continue),
                    _ => Some(VMerge::Restart),
                },
                shading: c.fill,
                borders: (borders != Borders::default()).then_some(borders),
                diagonals: [c.borders[4].clone(), c.borders[5].clone()],
                v_align: match c.align {
                    1 => Some(CellVAlign::Center),
                    2 => Some(CellVAlign::Bottom),
                    _ => None,
                },
                // §2.9.323 TextFlow
                text_direction: match c.flow {
                    1 => Some(TextDirection::TbRl),
                    3 => Some(TextDirection::BtLr),
                    4 => Some(TextDirection::LrTbV),
                    5 => Some(TextDirection::TbRlV),
                    _ => None,
                },
                ..CellProps::default()
            },
            blocks,
        });
    }
    out
}
