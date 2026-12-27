//! Conditional formatting of table styles (ECMA-376 Part 1, §17.7.6 table styles, §17.7.6.6
//! `tblStylePr`): the parts of a style, the parts a table asks for (§17.4.56 `tblLook`) and which
//! of them a cell gets, lowest first.
//!
//! The order and the band rules follow the desktop word processor, measured black-box on
//! exported pages: header and total rows win over the first and last columns, vertical bands
//! over horizontal ones; a style without a band size (§17.7.6.7 `tblStyleRowBandSize`, §17.7.6.5
//! `tblStyleColBandSize`) has no bands; bands start after the header row only when the style
//! formats that row; a table without `tblLook` is drawn as with `04A0`.

use crate::write::{
    Block, Borders, CellProps, Document, ParaProps, Raw, RunProps, StyleKind, StyleSheet, Table,
    TableView,
};
use serde::{Deserialize, Serialize};

/// Part of a table a style formats on its own (§17.18.89 `ST_TblStyleOverrideType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TablePartKind {
    /// The whole table (`wholeTable`, or `w:tcPr` of the style itself).
    Whole,
    /// Odd horizontal bands (`band1Horz`).
    Band1Horz,
    /// Even horizontal bands (`band2Horz`).
    Band2Horz,
    /// Odd vertical bands (`band1Vert`).
    Band1Vert,
    /// Even vertical bands (`band2Vert`).
    Band2Vert,
    /// First column (`firstCol`).
    FirstCol,
    /// Last column (`lastCol`).
    LastCol,
    /// Header row (`firstRow`).
    FirstRow,
    /// Total row (`lastRow`).
    LastRow,
    /// Top left cell (`nwCell`).
    NwCell,
    /// Top right cell (`neCell`).
    NeCell,
    /// Bottom left cell (`swCell`).
    SwCell,
    /// Bottom right cell (`seCell`).
    SeCell,
}

impl TablePartKind {
    /// The part named by `w:tblStylePr/@w:type`.
    pub fn parse(v: &str) -> Option<TablePartKind> {
        use TablePartKind as K;
        Some(match v {
            "wholeTable" => K::Whole,
            "band1Horz" => K::Band1Horz,
            "band2Horz" => K::Band2Horz,
            "band1Vert" => K::Band1Vert,
            "band2Vert" => K::Band2Vert,
            "firstCol" => K::FirstCol,
            "lastCol" => K::LastCol,
            "firstRow" => K::FirstRow,
            "lastRow" => K::LastRow,
            "nwCell" => K::NwCell,
            "neCell" => K::NeCell,
            "swCell" => K::SwCell,
            "seCell" => K::SeCell,
            _ => return None,
        })
    }

    /// `ST_TblStyleOverrideType` name.
    pub fn as_str(self) -> &'static str {
        use TablePartKind as K;
        match self {
            K::Whole => "wholeTable",
            K::Band1Horz => "band1Horz",
            K::Band2Horz => "band2Horz",
            K::Band1Vert => "band1Vert",
            K::Band2Vert => "band2Vert",
            K::FirstCol => "firstCol",
            K::LastCol => "lastCol",
            K::FirstRow => "firstRow",
            K::LastRow => "lastRow",
            K::NwCell => "nwCell",
            K::NeCell => "neCell",
            K::SwCell => "swCell",
            K::SeCell => "seCell",
        }
    }
}

/// Formatting of one part (`w:tblStylePr`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TablePart {
    /// The part.
    pub kind: TablePartKind,
    /// Paragraph properties (`w:pPr`).
    pub ppr: ParaProps,
    /// Run properties (`w:rPr`).
    pub rpr: RunProps,
    /// Shading, borders and vertical alignment (`w:tcPr`).
    pub cell: CellProps,
}

impl TablePart {
    /// An empty part.
    pub fn new(kind: TablePartKind) -> TablePart {
        TablePart {
            kind,
            ppr: ParaProps::default(),
            rpr: RunProps::default(),
            cell: CellProps::default(),
        }
    }
}

/// The parts a table shows (§17.4.56 `tblLook`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct TableLook {
    /// Header row.
    pub first_row: bool,
    /// Total row.
    pub last_row: bool,
    /// First column.
    pub first_col: bool,
    /// Last column.
    pub last_col: bool,
    /// Horizontal bands.
    pub h_band: bool,
    /// Vertical bands.
    pub v_band: bool,
}

impl TableLook {
    /// From the bits of `w:tblLook/@w:val`.
    pub fn from_bits(v: u32) -> TableLook {
        TableLook {
            first_row: v & 0x20 != 0,
            last_row: v & 0x40 != 0,
            first_col: v & 0x80 != 0,
            last_col: v & 0x100 != 0,
            h_band: v & 0x200 == 0,
            v_band: v & 0x400 == 0,
        }
    }

    /// The look of `t`: `w:tblLook` is kept verbatim among the unknown properties.
    pub fn of(t: &Table) -> TableLook {
        let Some(x) = element(&t.props.unknown, "tblLook") else {
            return TableLook::from_bits(0x04A0);
        };
        let bits = attribute(x, "val").and_then(|v| u32::from_str_radix(v, 16).ok());
        let mut look = TableLook::from_bits(bits.unwrap_or(0));
        let flag = |name: &str| attribute(x, name).map(|v| matches!(v, "1" | "true" | "on"));
        let set = |slot: &mut bool, v: Option<bool>| {
            if let Some(v) = v {
                *slot = v;
            }
        };
        set(&mut look.first_row, flag("firstRow"));
        set(&mut look.last_row, flag("lastRow"));
        set(&mut look.first_col, flag("firstColumn"));
        set(&mut look.last_col, flag("lastColumn"));
        set(&mut look.h_band, flag("noHBand").map(|v| !v));
        set(&mut look.v_band, flag("noVBand").map(|v| !v));
        look
    }
}

/// The start tag of element `name` among elements kept verbatim, whatever its prefix.
fn element<'a>(raw: &'a [Raw], name: &str) -> Option<&'a str> {
    raw.iter().find_map(|r| {
        let x: &str = &r.xml;
        let tag = x.trim_start().strip_prefix('<')?;
        let tag = &tag[..tag.find('>')?];
        let id = tag.split([' ', '\t', '\n', '\r', '/']).next()?;
        (id.rsplit(':').next() == Some(name)).then_some(tag)
    })
}

/// Attribute `name` of a start tag, whatever its prefix.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    tag.split_ascii_whitespace().find_map(|a| {
        let (k, v) = a.split_once('=')?;
        (k.rsplit(':').next() == Some(name))
            .then(|| v.trim_end_matches('/').trim_matches(['"', '\'']))
    })
}

/// A table style with its base styles folded in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableStyle {
    /// Run properties of the whole table.
    pub rpr: RunProps,
    /// Parts, each at most once.
    pub parts: Vec<TablePart>,
    /// Rows of a horizontal band (0: no bands).
    pub row_band: usize,
    /// Columns of a vertical band (0: no bands).
    pub col_band: usize,
}

/// `own` over `base`, edge by edge.
fn over(own: Option<&Borders>, base: Option<&Borders>) -> Option<Borders> {
    let (Some(a), Some(b)) = (own, base) else {
        return own.or(base).cloned();
    };
    Some(Borders {
        top: a.top.clone().or_else(|| b.top.clone()),
        left: a.left.clone().or_else(|| b.left.clone()),
        bottom: a.bottom.clone().or_else(|| b.bottom.clone()),
        right: a.right.clone().or_else(|| b.right.clone()),
        inside_h: a.inside_h.clone().or_else(|| b.inside_h.clone()),
        inside_v: a.inside_v.clone().or_else(|| b.inside_v.clone()),
    })
}

impl StyleSheet {
    /// Table style `id` with what it is based on, `None` when it formats neither text nor
    /// parts (then only its borders and paragraph properties count).
    pub fn table_style(&self, id: &str) -> Option<TableStyle> {
        let mut out = TableStyle {
            rpr: RunProps::default(),
            parts: Vec::new(),
            row_band: 0,
            col_band: 0,
        };
        for s in self.chain(id) {
            if s.kind != StyleKind::Table {
                continue;
            }
            out.rpr = s.rpr.inherit(&out.rpr);
            if let Some(p) = &s.tblpr {
                let size = |name: &str| {
                    element(&p.unknown, name)
                        .and_then(|x| attribute(x, "val"))
                        .and_then(|v| v.parse::<usize>().ok())
                };
                out.row_band = size("tblStyleRowBandSize").unwrap_or(out.row_band);
                out.col_band = size("tblStyleColBandSize").unwrap_or(out.col_band);
            }
            for p in &s.table_parts {
                let Some(q) = out.parts.iter_mut().find(|q| q.kind == p.kind) else {
                    out.parts.push(p.clone());
                    continue;
                };
                q.ppr = p.ppr.inherit(&q.ppr);
                q.rpr = p.rpr.inherit(&q.rpr);
                if p.cell.shading.is_some() || p.cell.shading_pattern.is_some() {
                    q.cell.shading = p.cell.shading;
                    q.cell.shading_theme.clone_from(&p.cell.shading_theme);
                    q.cell.shading_pattern.clone_from(&p.cell.shading_pattern);
                }
                q.cell.borders = over(p.cell.borders.as_ref(), q.cell.borders.as_ref());
                q.cell.v_align = p.cell.v_align.or(q.cell.v_align);
            }
        }
        (!out.parts.is_empty() || out.rpr != RunProps::default()).then_some(out)
    }
}

impl StyleSheet {
    /// `t` with the fills its style gives its cells (§17.7.6) as fills of the cells, for
    /// formats without table styles; `None` when that changes nothing.
    pub fn with_style_fills(&self, t: &Table) -> Option<Table> {
        let fills = StyleFills::new(self, t)?;
        let mut out = t.clone();
        for (r, row) in out.rows.iter_mut().enumerate() {
            for (c, cell) in row.cells.iter_mut().enumerate() {
                if let Some(f) = fills.of(t, r, c) {
                    cell.props.shading = f.shading;
                    cell.props.shading_theme.clone_from(&f.shading_theme);
                    cell.props.shading_pattern.clone_from(&f.shading_pattern);
                }
            }
        }
        (out != *t).then_some(out)
    }

    /// The fill colour cell `cell` of row `row` of `t` shows: its own, else its style's.
    pub fn cell_fill(&self, t: &Table, row: usize, cell: usize) -> Option<crate::Color> {
        let own = &t.rows.get(row)?.cells.get(cell)?.props;
        if own.shading.is_some() || own.shading_pattern.is_some() {
            return own.shading;
        }
        StyleFills::new(self, t)?.of(t, row, cell)?.shading
    }
}

/// The fills of a table's style, cell by cell.
struct StyleFills {
    style: TableStyle,
    look: TableLook,
    geo: crate::TableGeometry,
    cols: usize,
}

impl StyleFills {
    fn new(sheet: &StyleSheet, t: &Table) -> Option<StyleFills> {
        let style = sheet.table_style(t.props.style.as_deref()?)?;
        let geo = t.geometry(TableView::Markup);
        let cols = (geo.rows.iter().flatten())
            .map(|p| p.start + p.span)
            .max()
            .unwrap_or(0);
        Some(StyleFills {
            style,
            look: TableLook::of(t),
            geo,
            cols,
        })
    }

    /// Formatting with the fill the style gives a cell without a fill of its own.
    fn of(&self, t: &Table, row: usize, cell: usize) -> Option<&CellProps> {
        let own = &t.rows.get(row)?.cells.get(cell)?.props;
        if own.shading.is_some() || own.shading_pattern.is_some() {
            return None;
        }
        let p = self.geo.rows.get(row)?.get(cell)?;
        let at = CellAt {
            row,
            rows: t.rows.len(),
            col: p.start,
            span: p.span,
            cols: self.cols,
        };
        (self.style.applied(self.look, at).into_iter())
            .map(|a| &a.part.cell)
            .rfind(|f| f.shading.is_some() || f.shading_pattern.is_some())
    }
}

impl Document {
    /// The document with the fills of its table styles on the cells
    /// ([`StyleSheet::with_style_fills`]); `None` when no table has any.
    pub fn with_table_style_fills(&self) -> Option<Document> {
        fn walk(styles: &StyleSheet, blocks: &mut [Block], changed: &mut bool) {
            for b in blocks {
                let Block::Table(t) = b else {
                    continue;
                };
                if let Some(new) = styles.with_style_fills(t) {
                    *t = new;
                    *changed = true;
                }
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    walk(styles, &mut c.blocks, changed);
                }
            }
        }
        let has_parts = |s: &crate::Style| !s.table_parts.is_empty();
        if !self.styles.styles.iter().any(has_parts) {
            return None;
        }
        let mut out = self.clone();
        let mut changed = false;
        for s in &mut out.sections {
            walk(&self.styles, &mut s.blocks, &mut changed);
        }
        changed.then_some(out)
    }
}

/// Where a cell is: its row and first column, the rows and columns of the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellAt {
    /// Row.
    pub row: usize,
    /// Rows of the table.
    pub rows: usize,
    /// First grid column.
    pub col: usize,
    /// Grid columns covered.
    pub span: usize,
    /// Grid columns of the table.
    pub cols: usize,
}

/// A part as it applies to one cell: whether the cell lies on each edge of the part (top,
/// right, bottom, left), so that its outer borders or its inside lines count.
#[derive(Debug, Clone, Copy)]
pub struct AppliedPart<'a> {
    /// The part.
    pub part: &'a TablePart,
    /// Top, right, bottom, left edge of the part.
    pub edge: [bool; 4],
}

impl TableStyle {
    fn part(&self, kind: TablePartKind) -> Option<&TablePart> {
        self.parts.iter().find(|p| p.kind == kind)
    }

    /// The parts that format the cell at `at`, lowest first.
    pub fn applied(&self, look: TableLook, at: CellAt) -> Vec<AppliedPart<'_>> {
        use TablePartKind as K;
        let last = |i: usize, n: usize| i + 1 >= n;
        let right = at.col + at.span.max(1);
        let (top, bottom) = (at.row == 0, last(at.row, at.rows));
        let (left, end) = (at.col == 0, right >= at.cols);
        let mut out = Vec::new();
        let mut add = |kind: K, edge: [bool; 4]| {
            if let Some(part) = self.part(kind) {
                out.push(AppliedPart { part, edge });
            }
        };
        add(K::Whole, [top, end, bottom, left]);
        // Bands leave out a header row or first column the style formats.
        let head = usize::from(look.first_row && self.part(K::FirstRow).is_some());
        let side = usize::from(look.first_col && self.part(K::FirstCol).is_some());
        if look.h_band && self.row_band > 0 && at.row >= head {
            let i = at.row - head;
            let kind = [K::Band1Horz, K::Band2Horz][i / self.row_band % 2];
            let first = i.is_multiple_of(self.row_band);
            let end_of = last(i % self.row_band, self.row_band) || bottom;
            add(kind, [first, end, end_of, left]);
        }
        if look.v_band && self.col_band > 0 && at.col >= side {
            let i = at.col - side;
            let kind = [K::Band1Vert, K::Band2Vert][i / self.col_band % 2];
            let first = i.is_multiple_of(self.col_band);
            let end_of = (right - side).is_multiple_of(self.col_band) || end;
            add(kind, [top, end_of, bottom, first]);
        }
        let first_col = look.first_col && left;
        let last_col = look.last_col && end;
        let first_row = look.first_row && top;
        let last_row = look.last_row && bottom;
        if first_col {
            add(K::FirstCol, [top, true, bottom, true]);
        }
        if last_col {
            add(K::LastCol, [top, true, bottom, true]);
        }
        if last_row {
            add(K::LastRow, [true, end, true, left]);
        }
        if first_row {
            add(K::FirstRow, [true, end, true, left]);
        }
        for (on, kind) in [
            (first_row && first_col, K::NwCell),
            (first_row && last_col, K::NeCell),
            (last_row && first_col, K::SwCell),
            (last_row && last_col, K::SeCell),
        ] {
            if on {
                add(kind, [true; 4]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TablePartKind as K;

    fn style(kinds: &[K], row_band: usize, col_band: usize) -> TableStyle {
        TableStyle {
            rpr: RunProps::default(),
            parts: kinds.iter().map(|k| TablePart::new(*k)).collect(),
            row_band,
            col_band,
        }
    }

    /// The part that wins at each cell of a 6 × 5 table.
    fn winners(s: &TableStyle, look: u32) -> Vec<Vec<Option<K>>> {
        (0..6)
            .map(|row| {
                (0..5)
                    .map(|col| {
                        let at = CellAt {
                            row,
                            rows: 6,
                            col,
                            span: 1,
                            cols: 5,
                        };
                        let l = s.applied(TableLook::from_bits(look), at);
                        l.last().map(|a| a.part.kind)
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn rows_win_over_columns_and_corners_over_both() {
        let all = [
            K::Band1Horz,
            K::Band2Horz,
            K::FirstRow,
            K::LastRow,
            K::FirstCol,
            K::LastCol,
            K::NwCell,
            K::SeCell,
        ];
        let w = winners(&style(&all, 1, 1), 0x05E0);
        assert_eq!(w[0][0], Some(K::NwCell));
        assert_eq!(w[0][4], Some(K::FirstRow));
        assert_eq!(w[5][0], Some(K::LastRow));
        assert_eq!(w[5][4], Some(K::SeCell));
        assert_eq!(w[1][0], Some(K::FirstCol));
        assert_eq!(w[1][1], Some(K::Band1Horz));
        assert_eq!(w[2][1], Some(K::Band2Horz));
        assert_eq!(w[2][4], Some(K::LastCol));
        // A corner needs both its row and its column.
        assert_eq!(winners(&style(&all, 1, 1), 0x0420)[0][0], Some(K::FirstRow));
    }

    #[test]
    fn bands_need_a_size_and_start_after_a_formatted_header() {
        let bands = [K::Band1Horz, K::Band2Horz];
        assert_eq!(winners(&style(&bands, 0, 0), 0x0420)[2][2], None);
        // No header part: the first band starts at the top, two rows high.
        let w = winners(&style(&bands, 2, 0), 0x0420);
        let col: Vec<_> = w.iter().map(|r| r[0].unwrap()).collect();
        let (a, b) = (K::Band1Horz, K::Band2Horz);
        assert_eq!(col, [a, a, b, b, a, a]);
        let v = [K::Band1Vert, K::Band2Vert, K::Band1Horz];
        assert_eq!(winners(&style(&v, 1, 1), 0)[0][1], Some(K::Band2Vert));
    }

    #[test]
    fn look_is_read_from_the_table() {
        let mut t = Table::default();
        assert_eq!(TableLook::of(&t), TableLook::from_bits(0x04A0));
        t.props.unknown = vec![Raw::new(
            r#"<w:tblLook w:val="0000" w:firstRow="1" w:noVBand="1"/>"#,
            0,
        )];
        let l = TableLook::of(&t);
        assert!(l.first_row && l.h_band && !l.v_band && !l.first_col);
    }
}
