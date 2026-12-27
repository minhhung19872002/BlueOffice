//! Cells cut in one window and pasted in another: they leave the first once they are in the
//! second. The host carries the two questions between the windows.
use serde::{Deserialize, Serialize};

/// Where cut cells were pasted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutPlace {
    /// Name of the workbook.
    pub book: String,
    /// Its sheet.
    pub to: String,
    /// Top-left row (0-based).
    pub row: u32,
    /// Top-left column (0-based).
    pub col: u32,
}

/// The way to the other windows.
pub trait CutLink {
    /// A new name for cells cut in this window, by which the others find it.
    fn name(&self) -> String;
    /// Whether the window that cut `name` is there and still has them to move.
    fn held(&self, name: &str) -> bool;
    /// Tells that window they are at `place`; whether they left it.
    fn taken(&self, name: &str, place: &CutPlace) -> bool;
}

/// What became of cells another window cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutEnd {
    /// They left it.
    Moved,
    /// It did not answer: copied, they stay there.
    Copied,
    /// It kept them (changed since, protected).
    Kept,
}
