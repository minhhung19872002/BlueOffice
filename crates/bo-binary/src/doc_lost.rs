//! What a `.doc` has and [`crate::doc`] does not read yet ([MS-DOC]). A kind goes out of here
//! as soon as the reader has it.

/// Contents of a document that are not read: saving it as `.docx` leaves them out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocLost {
    /// Pictures in the line of a kind that is not known.
    Pictures,
    /// Embedded and linked objects (their picture stays).
    Objects,
    /// Shapes, text boxes and pictures beside the text.
    Shapes,
}

impl DocLost {
    /// Its name for the user interface.
    pub fn key(self) -> &'static str {
        match self {
            DocLost::Pictures => "pictures",
            DocLost::Objects => "objects",
            DocLost::Shapes => "shapes",
        }
    }
}
