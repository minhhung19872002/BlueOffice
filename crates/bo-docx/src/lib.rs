//! WordprocessingML (`.docx`) support.
//!
//! Phase 1 implements a reader for the subset needed by the first layout engine
//! (paragraphs, runs, basic run/paragraph properties, page setup, document defaults)
//! and a minimal writer used to produce test documents. Full styles, numbering,
//! tables, drawings and lossless round-trip of unknown elements arrive in Phase 2.
#![forbid(unsafe_code)]

mod canvas;
mod clip_canvas;
mod custom_xml;
pub mod diagram;
mod forms;
mod frame;
mod fxcopy28;
mod group;
mod group_text;
mod ink;
mod keymap;
mod linefmt;
mod mentions;
mod ole;
mod page_fill;
pub mod picstyle;
mod picture;
mod plain_controls;
mod reader;
mod shape;
mod shape_defaults;
mod shape_ids;
mod shapestyle;
pub mod sigline;
mod story_end;
pub(crate) mod textfx;
mod writer;

pub use canvas::{
    canvas_ink, canvas_space, canvas_without_ink, edit_canvas, empty_canvas, is_canvas, CanvasInk,
    CanvasItem,
};
pub use clip_canvas::document_of_canvas;
pub use group::{canvas_shape, charts_as_pictures, group_shapes, ungroup_shapes, Ungrouped};
pub use reader::read_docx;
pub use writer::glossary::CT_GLOSSARY;
pub use writer::write_docx;

/// Errors produced while reading a `.docx`.
#[derive(Debug, thiserror::Error)]
pub enum DocxError {
    /// Error from the OPC package layer.
    #[error(transparent)]
    Opc(#[from] bo_opc::OpcError),
    /// The package has no main document part.
    #[error("package has no main document part (officeDocument relationship)")]
    NoMainDocument,
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, DocxError>;

/// Content type of the main document part (ECMA-376 Part 1, §11.3.10).
pub const CT_DOCUMENT: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml";
/// Content type of the styles part (ECMA-376 Part 1, §11.3.12).
pub const CT_STYLES: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml";
