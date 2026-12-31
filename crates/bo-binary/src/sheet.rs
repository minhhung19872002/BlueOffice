//! Intermediate spreadsheet types shared by the `.xls` and `.xlsb` readers.
//!
//! These are deliberately simple; mapping onto the BlueSheet model is done by
//! the integration layer. How cells look is already in the terms of the model.

use crate::xls_draw::Drawn;
use bo_model::sheet::{OpaquePart, RawXml, Stylesheet, TextRun, Worksheet as Frame};
use std::collections::BTreeSet;

/// A workbook.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Workbook {
    /// Worksheets in tab order.
    pub sheets: Vec<Worksheet>,
    /// Dates use the 1904 system ([MS-XLS] §2.4.77 Date1904 / [MS-XLSB] BrtWbProp).
    pub date1904: bool,
    /// Defined names (workbook and sheet scope).
    pub names: Vec<DefinedName>,
    /// The file carries VBA or XLM macros (preserved, never executed).
    pub has_macros: bool,
    /// Formats of cells ([`Cell::style`]) and cell styles.
    pub styles: Stylesheet,
    /// The theme part (DrawingML), when the file has one.
    pub theme: Option<Vec<u8>>,
    /// Index of the sheet shown first.
    pub active: u32,
    /// The part with the people of comments ([MS-XLSX]), when the file has one.
    pub persons: Option<Vec<u8>>,
    /// `workbookProtection`.
    pub protection: Option<RawXml>,
    /// Pictures of a `.xls`: the parts [`Object::Element`] names.
    ///
    /// [`Object::Element`]: crate::Object::Element
    pub images: Vec<(String, Vec<u8>)>,
    /// What the file has and the readers leave out.
    pub lost: BTreeSet<Lost>,
    /// Pivot tables, as the parts of an `.xlsx`.
    pub pivots: crate::Pivots,
    /// Slicers and timelines of a `.xlsb`.
    pub slicers: crate::Slicers,
    /// The workbooks its formulas read; `[1]` is the first.
    pub links: Vec<bo_model::sheet::ExternalLink>,
}

/// Contents of a sheet that are not read: saving the workbook drops them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lost {
    /// Conditional formats.
    ConditionalFormats,
    /// Rules for what may be typed.
    Validation,
    /// AutoFilter.
    Filters,
    /// Sheet protection.
    Protection,
    /// Pictures.
    Pictures,
    /// Charts and chart sheets.
    Charts,
    /// Shapes and text boxes.
    Shapes,
    /// Buttons, check boxes and other controls.
    Controls,
    /// Pivot tables.
    PivotTables,
    /// Tables.
    Tables,
    /// Notes and comments.
    Notes,
    /// Sparklines.
    Sparklines,
    /// Slicers.
    Slicers,
    /// Connections to other sources of data.
    Connections,
    /// Sheets of Excel 4.0 macros.
    MacroSheets,
}

impl Lost {
    /// Every kind.
    pub const ALL: [Lost; 15] = [
        Lost::ConditionalFormats,
        Lost::Validation,
        Lost::Filters,
        Lost::Protection,
        Lost::Pictures,
        Lost::Charts,
        Lost::Shapes,
        Lost::Controls,
        Lost::PivotTables,
        Lost::Tables,
        Lost::Notes,
        Lost::Sparklines,
        Lost::Slicers,
        Lost::Connections,
        Lost::MacroSheets,
    ];

    /// Its name for the user interface.
    pub fn key(self) -> &'static str {
        match self {
            Lost::ConditionalFormats => "conditionalFormats",
            Lost::Validation => "validation",
            Lost::Filters => "filters",
            Lost::Protection => "protection",
            Lost::Pictures => "pictures",
            Lost::Charts => "charts",
            Lost::Shapes => "shapes",
            Lost::Controls => "controls",
            Lost::PivotTables => "pivotTables",
            Lost::Tables => "tables",
            Lost::Notes => "notes",
            Lost::Sparklines => "sparklines",
            Lost::Slicers => "slicers",
            Lost::Connections => "connections",
            Lost::MacroSheets => "macroSheets",
        }
    }
}

impl Workbook {
    /// Number format code of a cell when not "General".
    pub fn number_format(&self, cell: &Cell) -> Option<&str> {
        let id = self.styles.cell_xfs.get(cell.style as usize)?.num_fmt_id;
        (self.styles.num_fmts.iter().find(|f| f.id == id))
            .map(|f| f.code.as_str())
            .or_else(|| builtin_format(u16::try_from(id).ok()?))
    }
}

/// A defined name ([MS-XLS] §2.4.150 Lbl / [MS-XLSB] BrtName).
#[derive(Debug, Clone, PartialEq)]
pub struct DefinedName {
    /// Name as written in the file; a built-in one without `_xlnm.`.
    pub name: String,
    /// Formula text without `=`, when it could be decoded.
    pub formula: Option<String>,
    /// 0-based sheet index for sheet-scoped names.
    pub sheet: Option<u32>,
    /// One of the names Excel gives a meaning, such as the print area.
    pub builtin: bool,
    /// Not shown to the user.
    pub hidden: bool,
}

/// A worksheet or a chart sheet (macro sheets are skipped).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Worksheet {
    /// Sheet tab name.
    pub name: String,
    /// Whether the sheet is hidden (`hsState` ≠ visible).
    pub hidden: bool,
    /// Cells in file order (row-major in practice).
    pub cells: Vec<Cell>,
    /// Notes of cells ([MS-XLS] §2.4.179 Note).
    pub notes: Vec<Note>,
    /// The boxes of the notes of a `.xlsb`: its VML drawing. The notes are in `frame`.
    pub note_boxes: Option<Vec<u8>>,
    /// Comments with their answers of a `.xlsb`: the part of an `.xlsx`.
    pub threads: Option<Vec<u8>>,
    /// Its drawing (the first part) with charts and pictures, as parts of an `.xlsx`.
    pub drawing: Vec<OpaquePart>,
    /// Pictures, shapes and charts of a `.xls`, the lowest first.
    pub drawn: Vec<Drawn>,
    /// A chart sheet: its chart is in `drawing` (`.xlsb`) or here (`.xls`).
    pub chart_sheet: bool,
    /// The chart of a chart sheet of a `.xls`.
    pub chart: Option<Box<bo_model::sheet::Chart>>,
    /// Columns, rows, merged cells, view, links and page setup; no cells.
    pub frame: Frame,
}

/// A note of a cell.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    /// 0-based row.
    pub row: u32,
    /// 0-based column.
    pub col: u32,
    /// Who wrote it.
    pub author: String,
    /// Its text, lines ended by `\n`.
    pub text: String,
    /// The same text in pieces of one look each; empty when the file does not say.
    pub runs: Vec<TextRun>,
    /// Always shown.
    pub visible: bool,
    /// Its box, when the file has one.
    pub shape: Option<NoteShape>,
}

/// The box of a note ([MS-XLS] §2.5.193 OfficeArtClientAnchorSheet).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteShape {
    /// First column, 1/1024 of its width, first row, 1/256 of its height; then the same of the
    /// last column and row.
    pub anchor: [u16; 8],
    /// Keeps its place when cells move.
    pub keeps_place: bool,
    /// Keeps its size when cells are resized.
    pub keeps_size: bool,
    /// Fill as `RRGGBB`; `None`: the colour of notes.
    pub fill: Option<String>,
}

impl Worksheet {
    /// The sheet as RFC 4180 CSV of the cached values (`\n` line ends). Each
    /// row ends at its last non-empty cell; missing rows are empty lines.
    pub fn to_csv(&self) -> String {
        let mut cells: Vec<&Cell> = self
            .cells
            .iter()
            .filter(|c| c.value != CellValue::Empty)
            .collect();
        cells.sort_by_key(|c| (c.row, c.col));
        let mut out = String::new();
        let mut row = 0u32;
        let mut col = 0u32;
        for c in cells {
            while row < c.row {
                out.push('\n');
                row += 1;
                col = 0;
            }
            if c.col < col {
                continue; // duplicate cell
            }
            // `col` fields are already written on this row.
            let commas = if col == 0 { c.col } else { c.col - col + 1 };
            for _ in 0..commas {
                out.push(',');
            }
            let text = match &c.value {
                CellValue::Empty => String::new(),
                CellValue::Number(v) => crate::xls_formula::fmt_number(*v),
                CellValue::Text(t) => t.clone(),
                CellValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
                CellValue::Error(e) => e.clone(),
            };
            if text.contains([',', '"', '\n', '\r']) {
                out.push('"');
                out.push_str(&text.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(&text);
            }
            col = c.col + 1;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }
}

/// A cell (0-based row/column).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cell {
    /// 0-based row index.
    pub row: u32,
    /// 0-based column index.
    pub col: u32,
    /// Value, or the cached result for formula cells.
    pub value: CellValue,
    /// Formula text without the leading `=` (A1 style), when available.
    pub formula: Option<String>,
    /// The cells its array formula fills: first and last row, first and last column.
    pub array: Option<[u32; 4]>,
    /// Index of its format in the `cell_xfs` of [`Workbook::styles`].
    pub style: u32,
    /// The text in pieces of one look each; empty when it has only the look of the cell.
    pub runs: Vec<TextRun>,
}

/// A cell value.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum CellValue {
    /// No value.
    #[default]
    Empty,
    /// Numeric value (dates are serial numbers).
    Number(f64),
    /// String value.
    Text(String),
    /// Boolean value.
    Bool(bool),
    /// Error literal such as `#DIV/0!`.
    Error(String),
}

/// Error literal for a BErr / error code ([MS-XLS] §2.5.97.2 BErr).
pub fn error_text(code: u8) -> String {
    match code {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0F => "#VALUE!",
        0x17 => "#REF!",
        0x1D => "#NAME?",
        0x24 => "#NUM!",
        0x2A => "#N/A",
        0x2B => "#GETTING_DATA",
        _ => "#ERR!",
    }
    .to_owned()
}

/// Decode an RkNumber ([MS-XLS] §2.5.217, [MS-XLSB] §2.5.122).
pub fn rk_to_f64(rk: u32) -> f64 {
    let x100 = rk & 1 != 0;
    let v = if rk & 2 != 0 {
        f64::from((rk as i32) >> 2)
    } else {
        f64::from_bits(u64::from(rk & 0xFFFF_FFFC) << 32)
    };
    if x100 {
        v / 100.0
    } else {
        v
    }
}

/// Built-in number formats (ECMA-376 Part 1, §18.8.30 numFmt; [MS-XLS] §2.4.126).
pub fn builtin_format(id: u16) -> Option<&'static str> {
    Some(match id {
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => "mm-dd-yy",
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => "m/d/yy h:mm",
        37 => "#,##0 ;(#,##0)",
        38 => "#,##0 ;[Red](#,##0)",
        39 => "#,##0.00;(#,##0.00)",
        40 => "#,##0.00;[Red](#,##0.00)",
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mmss.0",
        48 => "##0.0E+0",
        49 => "@",
        _ => return None,
    })
}

/// Column letters (0 → `A`).
pub fn col_name(mut col: u32) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (col % 26) as u8);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    s.reverse();
    String::from_utf8_lossy(&s).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rk_numbers() {
        // [MS-XLS] §2.5.217 examples: integer 1 with fInt, 1.0 as IEEE high bits.
        assert_eq!(rk_to_f64((1 << 2) | 2), 1.0);
        assert_eq!(rk_to_f64(((-5i32 << 2) as u32) | 2), -5.0);
        assert_eq!(rk_to_f64((1234 << 2) | 3), 12.34);
        let hi = (1.5f64.to_bits() >> 32) as u32;
        assert_eq!(rk_to_f64(hi), 1.5);
        assert_eq!(rk_to_f64(hi | 1), 0.015);
    }

    #[test]
    fn columns() {
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(25), "Z");
        assert_eq!(col_name(26), "AA");
        assert_eq!(col_name(255), "IV");
        assert_eq!(col_name(16_383), "XFD");
    }
}
