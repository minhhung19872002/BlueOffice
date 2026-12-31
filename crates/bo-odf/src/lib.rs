//! OpenDocument Format (OASIS ODF 1.3) support.
//!
//! * `.odt` — read into / write from [`bo_model::Document`] ([`read_odt`], [`write_odt`]):
//!   paragraphs and headings, spans with automatic styles (bold, italic,
//!   underline, strike-through, size, font, colour), paragraph alignment,
//!   indents, spacing, line height, page breaks and page layout per section.
//! * `.ods` — cells of every table into [`SpreadsheetDoc`] and back
//!   ([`read_ods`], [`write_ods`]).
//! * `.odp` — text frames and notes of every slide into [`Presentation`] and
//!   back ([`read_odp`], [`write_odp`]).
//!
//! Packages follow ODF 1.3 Part 2 (Packages): the `mimetype` entry is written
//! first and uncompressed, and `META-INF/manifest.xml` lists every file.
#![forbid(unsafe_code)]

mod address;
mod dom;
mod formula;
mod group;
mod numfmt;
mod odp;
mod odp_anim;
mod odp_connector;
mod odp_geom;
mod odp_shapes;
mod odp_write;
mod ods;
mod ods_chart;
mod ods_cond;
mod ods_extra;
mod ods_page;
mod ods_pivot;
mod ods_shape;
mod ods_validation;
mod odt_fields;
mod odt_objects;
mod odt_read;
mod odt_revision;
mod odt_toc;
mod odt_write;
mod outline;
mod package;
mod picture;
mod styles;
mod units;

pub use address::{a1_to_odf_ranges, odf_ranges, odf_to_a1_ranges};
pub use formula::{from_openformula, to_openformula};
pub use odp::{read_odp, write_odp, Presentation, Slide, TextFrame};
pub use odp_anim::{OdpAnim, OdpAnimClass};
pub use odp_connector::{glue_points, line_ends, OdpConnector};
pub use odp_shapes::{
    read_odp_deck, OdpAutofit, OdpBackground, OdpCell, OdpComment, OdpDash, OdpDeck, OdpField,
    OdpFillPicture, OdpGradient, OdpGroup, OdpHatch, OdpLevel, OdpMarker, OdpMaster, OdpMedia,
    OdpOriginalTransition, OdpParagraph, OdpPath, OdpRow, OdpRun, OdpSeg, OdpShadow, OdpShape,
    OdpSlide, OdpSpacing, OdpTable, OdpTransition, Paint,
};
pub use odp_write::write_odp_deck;
pub use ods::{
    read_ods, write_ods, Cell, CellComment, CellStyle, CellValue, ColumnRange, DatabaseRange,
    FilterCondition, Matrix, MergedRange, NamedExpression, NumberStyle, Protection, RowRange,
    Sheet, SheetImage, SpreadsheetDoc, StyleMap, TextSpan, TextStyle,
};
pub use ods_chart::{OdpChart, OdsChartSeries, SheetChart};
pub use ods_cond::{CondBar, CondEntry, CondFormat, CondRule};
pub use ods_extra::{CellFill, SparklineGroup, ThreadComment, SPARKLINE_COLORS, SPARKLINE_FLAGS};
pub use ods_page::{HfPart, HfRegions, HfSet, Margins, PageSetup};
pub use ods_pivot::{DataPilotField, DataPilotTable};
pub use ods_shape::{SheetGroup, SheetShape};
pub use ods_validation::{ContentValidation, ValidationArea, ValidationMessage};
pub use odt_read::{read_odt, read_odt_with_charts};
pub use odt_write::{write_odt, write_odt_with};
pub use package::{detect_mimetype, OdfPackage};

/// `mimetype` of text documents (ODF 1.3 Part 1, Appendix C).
pub const MIME_ODT: &str = "application/vnd.oasis.opendocument.text";
/// `mimetype` of spreadsheets.
pub const MIME_ODS: &str = "application/vnd.oasis.opendocument.spreadsheet";
/// `mimetype` of presentations.
pub const MIME_ODP: &str = "application/vnd.oasis.opendocument.presentation";

/// Errors produced by this crate.
#[derive(Debug, thiserror::Error)]
pub enum OdfError {
    /// The ZIP container could not be read.
    #[error("not a valid ZIP container: {0}")]
    Zip(String),
    /// Reading or writing the stream failed.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// A size or entry-count safety limit was hit.
    #[error("package limit exceeded: {0}")]
    LimitExceeded(String),
    /// A required package entry is absent.
    #[error("missing package entry: {0}")]
    Missing(String),
    /// An XML part is not well formed.
    #[error("malformed XML in {part}: {message}")]
    Xml {
        /// Name of the offending part.
        part: String,
        /// Parser error message.
        message: String,
    },
    /// The `mimetype` does not match the requested document type.
    #[error("unexpected document type: {0}")]
    WrongType(String),
}

impl From<zip::result::ZipError> for OdfError {
    fn from(e: zip::result::ZipError) -> Self {
        OdfError::Zip(e.to_string())
    }
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, OdfError>;

/// XML namespaces (ODF 1.3 Part 3, §1.5 / Part 2 §4).
pub mod ns {
    /// `office:` namespace.
    pub const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
    /// `style:` namespace.
    pub const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
    /// `loext:` namespace: extensions of ODF 1.3 readers and writers agree on.
    pub const LOEXT: &str = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";
    /// `field:` namespace: field marks text document producers agree on beside ODF.
    pub const FIELD: &str = "urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0";
    /// Our own namespace, for what neither ODF nor `loext:` has a name for.
    pub const BO: &str = "urn:bluestar:names:office:xmlns:1.0";
    /// `text:` namespace.
    pub const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
    /// `table:` namespace.
    pub const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
    /// `draw:` namespace.
    pub const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
    /// XLink (ODF 1.3 Part 3, §19.910 xlink:href).
    pub const XLINK: &str = "http://www.w3.org/1999/xlink";
    /// `fo:` namespace (XSL-FO compatible attributes).
    pub const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
    /// `svg:` namespace (SVG compatible attributes).
    pub const SVG: &str = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
    /// `presentation:` namespace.
    pub const PRESENTATION: &str = "urn:oasis:names:tc:opendocument:xmlns:presentation:1.0";
    /// `smil:` namespace (SMIL 2.0 compatible transition attributes).
    pub const SMIL: &str = "urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0";
    /// `meta:` namespace.
    pub const META: &str = "urn:oasis:names:tc:opendocument:xmlns:meta:1.0";
    /// `manifest:` namespace (`META-INF/manifest.xml`).
    pub const MANIFEST: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0";
    /// `of:` namespace (OpenFormula formulas).
    pub const OF: &str = "urn:oasis:names:tc:opendocument:xmlns:of:1.2";
    /// LibreOffice's extensions of spreadsheets.
    pub const CALCEXT: &str =
        "urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0";
    /// §3.10 application settings (`settings.xml`).
    pub const CONFIG: &str = "urn:oasis:names:tc:opendocument:xmlns:config:1.0";
    /// Dublin Core (`dc:creator`, `dc:date`).
    pub const DC: &str = "http://purl.org/dc/elements/1.1/";
    /// ODF 1.3 Part 3, §16.29 data styles.
    pub const NUMBER: &str = "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0";
}
