//! BlueOffice document model.
//!
//! The model stores values in the units used by the file-format specifications
//! (twips, half-points, EMU). Conversion to device pixels happens only in the
//! rendering layer (see `bo-render`).
//!
//! Phase 1 covers the word-processing subset needed to lay out simple documents:
//! sections with page setup, paragraphs and runs with basic formatting.
#![forbid(unsafe_code)]

pub mod as_read;
pub mod change;
pub mod chart_fx;
pub mod chart_part;
pub mod chart_style;
pub mod custom_xml;
pub mod diagram;
pub mod enclose;
pub mod eq;
pub mod field;
pub mod field_marks;
pub mod form;
pub mod glossary;
pub mod index;
pub mod ink;
pub mod list_counters;
pub mod math_settings;
pub mod mention;
pub mod ole;
pub mod picture;
pub mod picture_style;
pub mod relative;
pub mod run_fx;
pub mod shape_style;
pub mod sheet;
pub mod sigline;
pub mod slide;
pub mod table_style;
pub mod theme_color;
pub mod theme_refresh;
pub mod units;
pub mod write;

pub use form::{DocProtection, FormField, FormFieldKind};
pub use math_settings::MathSettings;
pub use sigline::{SignatureLine, SignedLine};
pub use theme_color::ThemeColorRef;
pub use units::{Emu, HalfPoints, Twips};
pub use write::{
    fingerprint, format_number, AbstractNum, Alignment, Anchor, AnchorFlags, Block, Border,
    Borders, Cell, CellMerge, CellPlace, CellProps, CellPropsChange, CellVAlign, Color, ColumnDef,
    Columns, Comment, ContentControl, ControlKind, DocDesign, Document, DropCap, FloatingFrame,
    FrameProps, GridChange, GridSkip, HeaderFooter, HeightRule, HfParts, Hyphenation, Image, Lang,
    Level, LineNumberRestart, LineNumbering, LineSpacing, LinkExtra, MergeKind, NotePos, NoteProps,
    NoteRestart, Num, NumFormat, NumRef, NumStyleLink, Numbering, ObjectLabel, ObjectLink,
    PageBorder, PageBorderDisplay, PageBorders, PageSetup, ParaProps, ParaPropsChange, Paragraph,
    PictureBullet, Raw, RevMark, RevisionInfo, Row, RowProps, RowPropsChange, Run, RunContent,
    RunProps, RunPropsChange, Section, SectionBreak, SectionChange, Shape, ShapeArt, ShapeDefaults,
    ShapeLine, SourcePackage, Style, StyleKind, StyleSheet, TabAlign, TabLeader, TabStop, Table,
    TableFloat, TableGeometry, TableProps, TablePropsChange, TableView, TableWidth, TextAnchor,
    TextBoxLink, TextDirection, TextPath, ThemeFonts, Underline, VMerge, VertAlign, Wrap, WrapText,
};
pub use write::{
    DocGrid, DocGridType, PageFill, PageFillKind, PageNumberFormat, PageVAlign, PagesSettings,
    SectionLayout,
};
