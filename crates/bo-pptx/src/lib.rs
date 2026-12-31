//! PresentationML (.pptx) ⇄ [`bo_model::slide::Presentation`] and slide rendering.
//!
//! ECMA-376 Part 1, §19 (PresentationML) and §13.3 (PresentationML parts).
//!
//! * [`read_pptx`] / [`write_pptx`]: lossless round trip — unmodelled XML is kept
//!   as opaque nodes at its original position, unmodelled parts byte-for-byte.
//! * [`inherit`]: placeholder inheritance master → layout → slide (§19.3.1.36).
//! * [`render_slide`] / [`render_thumbnail`]: slide → [`bo_render::PageList`].
#![forbid(unsafe_code)]

pub mod anim;
pub mod anim_catalog;
pub mod anim_play;
pub mod build;
pub mod canvas;
pub mod chartex_frame;
pub mod comments;
pub mod diagram;
mod diagram_defs;
pub mod diagram_layout;
mod diagram_rules;
pub mod equation_shape;
pub mod inherit;
pub mod ink;
mod kept;
mod mesh3d;
pub mod model3d;
pub mod ole;
pub use bo_drawingml::pattern;
pub mod own_parts;
mod pml;
pub mod preset_shadow;
mod read;
mod render;
mod shape_fx;
pub mod table_presets;
pub mod table_style;
mod text_layout;
pub mod three_d;
pub mod transitions;
mod wordart;
mod write;
pub mod zoom;

pub use pml::{parse_csld, parse_node, visit, write_csld, write_node, URI_TABLE};
pub use read::read_pptx;
pub use render::flat::{
    flatten, flatten_slide, flatten_slide_with, flatten_with, FlatBackground, FlatBullet, FlatCell,
    FlatDeck, FlatGradient, FlatPage, FlatPaint, FlatParagraph, FlatPattern, FlatRow, FlatRun,
    FlatShadow, FlatShape, FlatSlide, FlatTable,
};
pub use render::table::{cell_vert, table_cell_text_geometry, table_plain_edges, table_row_needs};
pub use render::{
    notes_text, render_level, render_slide, render_thumbnail, render_with, shape_text_fit,
    shape_text_geometry, text_rotation, ElementMask, NotesText, RenderOptions, ShapeRange,
};
mod text_pose;
pub use text_pose::{text_pose, TextPose};

pub use text_layout::{auto_number, link_key, text_turn, CaretLine, MathPlace, TextGeometry};
pub use write::write_pptx;

/// Relationship type namespace (transitional), ECMA-376 Part 1, §15.2.
pub(crate) const REL_NS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// Errors produced by the PresentationML reader/writer.
#[derive(Debug, thiserror::Error)]
pub enum PptxError {
    /// Error from the OPC package layer.
    #[error(transparent)]
    Opc(#[from] bo_opc::OpcError),
    /// The package has no presentation part.
    #[error("no presentation part in package")]
    NoPresentation,
    /// A referenced part is absent.
    #[error("missing part {0}")]
    MissingPart(String),
    /// The slide index is out of range.
    #[error("slide index {0} out of range")]
    NoSuchSlide(usize),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, PptxError>;

/// Is `bytes` a PresentationML package (`.pptx`, `.pptm`, `.potx`, `.potm`, `.ppsx`, `.ppsm`)?
/// Decided by the content type of the main part (ECMA-376 Part 1, §13.3.6; the
/// macro-enabled types of [MS-OFFMACRO2] are `application/vnd.ms-powerpoint.*`).
pub fn is_pptx(bytes: &[u8]) -> bool {
    let root_rels = |n: &str| n.eq_ignore_ascii_case("/_rels/.rels");
    let Ok(pkg) = bo_opc::Package::read_parts(bytes, &bo_opc::Limits::default(), root_rels) else {
        return false;
    };
    let Ok(Some(main)) = pkg.related_part("/", bo_opc::REL_OFFICE_DOCUMENT) else {
        return false;
    };
    pkg.content_types()
        .ok()
        .and_then(|ct| {
            ct.get(&main)
                .map(|t| t.contains("presentationml") || t.contains("vnd.ms-powerpoint."))
        })
        .unwrap_or(false)
}

/// Wrap an unmodelled child of `p:presentation` (e.g. `p:notesMasterIdLst`)
/// so the writer puts it at its schema position (§19.2.1.26 CT_Presentation).
pub fn presentation_extra(xml: bo_model::slide::XmlElement) -> bo_model::slide::Extra {
    let key = bo_drawingml::dom::key_for(read::PRES, &xml.name, 0);
    bo_model::slide::Extra { key, xml }
}

/// Wrap an unmodelled child of `p:sld` (its `p:extLst`) so the writer puts it at its schema
/// position (§19.3.1.38 CT_Slide).
pub fn slide_extra(xml: bo_model::slide::XmlElement) -> bo_model::slide::Extra {
    let key = bo_drawingml::dom::key_for(read::SLD, &xml.name, 0);
    bo_model::slide::Extra { key, xml }
}

/// Relationship type namespace, for parts created by editors.
pub const RELATIONSHIP_NS: &str = REL_NS;

/// Does a relationship type end with `/kind` (transitional or strict namespace)?
pub(crate) fn rel_is(rel_type: &str, kind: &str) -> bool {
    rel_type.rsplit('/').next().is_some_and(|last| last == kind)
}
