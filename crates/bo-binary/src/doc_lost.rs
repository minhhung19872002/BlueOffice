//! What a `.doc` has and [`crate::doc`] does not read yet ([MS-DOC]). A kind goes out of here
//! as soon as the reader has it.

use crate::doc::{fcl, Fib};
use std::collections::BTreeSet;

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

/// The parts of the document `fib` tells of; the reader finds others on its way.
pub(crate) fn find(fib: &Fib) -> BTreeSet<DocLost> {
    // §2.8.37 PlcfSpa: anchors of shapes.
    let len = |i: usize| fib.fc_lcb.get(i).map_or(0, |e| e.1);
    let shapes = [fcl::PLC_SPA_MOM, fcl::PLC_SPA_HDR];
    let shapes = shapes.iter().any(|i| len(*i) > 0);
    shapes.then_some(DocLost::Shapes).into_iter().collect()
}
