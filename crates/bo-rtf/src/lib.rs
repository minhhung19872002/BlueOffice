//! Rich Text Format (Rich Text Format Specification 1.9.1, a published specification) as programs
//! exchange it over the clipboard.
//!
//! Everything read here is untrusted: nothing is run or fetched, embedded objects are dropped,
//! nesting and sizes are bounded, and no input makes the reader fail or panic.
#![forbid(unsafe_code)]

mod read;
mod write;

pub use read::{pictures, read, Picture};
pub use write::{write, Member, Other};

/// The name in [`bo_model::Document::media`] of the drawing package of the picture `media`: the
/// chart or diagram the picture shows, for programs that take it.
pub fn package_name(media: &str) -> String {
    format!("{media}.package")
}

/// The bytes are RTF.
pub fn is_rtf(bytes: &[u8]) -> bool {
    bytes.trim_ascii_start().starts_with(b"{\\rtf")
}
