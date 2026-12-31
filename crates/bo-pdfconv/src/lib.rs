//! PDF pages to editable Office files.
//!
//! A PDF page only has characters at places and lines between them. [`analyse`] finds what a
//! writer would have made them from: paragraphs that go over lines, columns and pages, lists,
//! tables with merged cells that go on over pages, texts side by side, headers, footers and
//! page numbers, pictures. [`to_docx`], [`to_xlsx`] and [`to_pptx`] write that as
//! WordprocessingML, SpreadsheetML and PresentationML (ECMA-376 Part 1).
mod docx;
mod fonts;
mod layout;
mod marks;
mod package;
mod page;
mod pages;
mod para;
mod pictures;
mod pptx;
mod table;
mod weight;
mod xlsx;

pub use docx::to_docx;
pub use pages::analyse;
pub use pptx::to_pptx;
pub use xlsx::{cells, to_xlsx};

#[cfg(test)]
mod tests;

/// Look of characters.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    /// Font family.
    pub family: String,
    /// Size in points.
    pub size: f32,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Struck out.
    pub strike: bool,
    /// Text colour.
    pub color: [u8; 3],
    /// 1 superscript, -1 subscript.
    pub script: i8,
    /// Web address behind the text.
    pub link: Option<String>,
    /// Name of the form field the text is the value of.
    pub field: Option<String>,
    /// The frame around that field.
    pub frame: Option<Border>,
    /// The text is the page number (1) or the number of pages (2).
    pub number: u8,
}

/// Text of one look.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Run {
    /// Its text; a tab character goes to the next tab stop.
    pub text: String,
    /// Its look.
    pub style: Style,
}

/// Alignment of a paragraph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    /// Left.
    #[default]
    Left,
    /// Centred.
    Center,
    /// Right.
    Right,
    /// Both sides.
    Justify,
}

/// The mark of a list item.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// A bullet character.
    Bullet(char),
    /// A number with what stands before and after it, and its format (`decimal`, …).
    Number {
        /// The number.
        value: u32,
        /// ECMA-376 `ST_NumberFormat` name.
        format: &'static str,
        /// Character after it.
        after: char,
    },
}

/// A paragraph.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Para {
    /// Its text.
    pub runs: Vec<Run>,
    /// Box on the page: left, top, right, bottom.
    pub rect: [f32; 4],
    /// Baselines of its first and last line.
    pub base: (f32, f32),
    /// Alignment.
    pub align: Align,
    /// First line against the others (points, negative when it hangs out).
    pub first: f32,
    /// Distance of the text from the left and the right edge of its column.
    pub indent: (f32, f32),
    /// Distance of its baselines (0 for one line).
    pub pitch: f32,
    /// Space above it.
    pub before: f32,
    /// Lines on the page.
    pub lines: usize,
    /// Size of most of its text.
    pub size: f32,
    /// Heading level, 0 for body text.
    pub heading: u8,
    /// It is an item of a list; the mark is no longer in the text.
    pub mark: Option<Mark>,
    /// Tab stops: distance from the left edge of the column, and whether the text ends there.
    pub tabs: Vec<(f32, bool)>,
    /// Its last line goes up to the right edge: it may go on in the next column or page.
    pub full: bool,
}

impl Para {
    /// Its text.
    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
}

/// A picture.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pic {
    /// Box on the page.
    pub rect: [f32; 4],
    /// The page picture it is, when it is shown whole and upright.
    pub(crate) image: Option<String>,
    /// The file and its extension.
    pub data: Vec<u8>,
    /// `png` or `jpg`.
    pub ext: &'static str,
    /// Text lies over it.
    pub behind: bool,
}

/// A line of a border.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    /// Width in points.
    pub width: f32,
    /// Colour.
    pub color: [u8; 3],
}

/// Where the content of a cell stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    /// At the top.
    #[default]
    Top,
    /// In the middle.
    Middle,
    /// At the bottom.
    Bottom,
}

/// A cell of a table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Cell {
    /// First column and row.
    pub at: (usize, usize),
    /// Columns and rows it takes.
    pub span: (usize, usize),
    /// Paragraphs and pictures in it.
    pub blocks: Vec<Block>,
    /// Background.
    pub fill: Option<[u8; 3]>,
    /// Borders: left, top, right, bottom.
    pub borders: [Option<Border>; 4],
    /// Vertical place of the content.
    pub anchor: Anchor,
}

impl Cell {
    /// Its text, a line per paragraph.
    pub fn text(&self) -> String {
        let l: Vec<String> = self
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Para(p) => Some(p.text()),
                _ => None,
            })
            .collect();
        l.join("\n")
    }
}

/// A table.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Table {
    /// Box on the (first) page.
    pub rect: [f32; 4],
    /// Column edges, one more than columns.
    pub xs: Vec<f32>,
    /// Row heights.
    pub rows: Vec<f32>,
    /// Cells by row, then column.
    pub cells: Vec<Cell>,
    /// Rows repeated on every page.
    pub head: usize,
    /// Only texts side by side: a letter head, a place for signatures.
    pub plain: bool,
    /// Space above it.
    pub before: f32,
}

/// A part of the content.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// A paragraph.
    Para(Para),
    /// A table.
    Table(Table),
    /// A picture.
    Pic(Pic),
    /// A line across: its box and look.
    Rule([f32; 4], Border),
}

/// A part of a page from edge to edge, in one or more columns.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Zone {
    /// Left and right edge of each column.
    pub edges: Vec<(f32, f32)>,
    /// Content of each column.
    pub columns: Vec<Vec<Block>>,
}

/// Text standing on its side: box, text and look, and whether it reads upwards.
#[derive(Debug, Clone, PartialEq)]
pub struct Turned {
    /// Box on the page.
    pub rect: [f32; 4],
    /// Text.
    pub run: Run,
    /// It reads from the bottom to the top.
    pub up: bool,
}

/// A page.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sheet {
    /// Width and height in points.
    pub size: (f32, f32),
    /// Content from top to bottom.
    pub zones: Vec<Zone>,
    /// Lines repeated at the top of the pages.
    pub header: Vec<Block>,
    /// Lines repeated at the bottom of the pages.
    pub footer: Vec<Block>,
    /// Text on its side.
    pub turned: Vec<Turned>,
    /// Colour of the whole page.
    pub ground: Option<[u8; 3]>,
    /// Pictures and drawings behind the text.
    pub behind: Vec<Pic>,
    /// It starts on a new page although the one before had room.
    pub new_page: bool,
}

/// What [`analyse`] found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Document {
    /// The pages.
    pub pages: Vec<Sheet>,
    /// Font and size of most of the text.
    pub body: (String, f32),
    /// Left, top, right and bottom margin.
    pub margins: [f32; 4],
    /// The text is Vietnamese or another language with decimal commas.
    pub comma: bool,
    /// Number of the first page.
    pub first_number: i32,
}
