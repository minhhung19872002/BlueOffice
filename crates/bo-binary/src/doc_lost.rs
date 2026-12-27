//! What a `.doc` has and [`crate::doc`] does not read yet ([MS-DOC]). A kind goes out of here
//! as soon as the reader has it.

use crate::doc::{fcl, sprms, Fib, PropRun};
use std::collections::BTreeSet;

/// Contents of a document that are not read: saving it as `.docx` leaves them out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DocLost {
    /// Tables (their text stays, as paragraphs).
    Tables,
    /// Headers and footers.
    Headers,
    /// Footnotes and endnotes.
    Footnotes,
    /// Pictures and objects in the line.
    Pictures,
    /// Shapes, text boxes and pictures beside the text.
    Shapes,
    /// Fields and hyperlinks (their last value stays, as text).
    Fields,
    /// Numbering (the numbers stay, as text).
    Numbering,
    /// Bookmarks.
    Bookmarks,
    /// Comments.
    Comments,
    /// Tracked changes (both the old and the new text stay).
    TrackedChanges,
}

impl DocLost {
    /// Its name for the user interface.
    pub fn key(self) -> &'static str {
        match self {
            DocLost::Tables => "tables",
            DocLost::Headers => "headers",
            DocLost::Footnotes => "footnotes",
            DocLost::Pictures => "pictures",
            DocLost::Shapes => "shapes",
            DocLost::Fields => "fields",
            DocLost::Numbering => "numbering",
            DocLost::Bookmarks => "bookmarks",
            DocLost::Comments => "comments",
            DocLost::TrackedChanges => "trackedChanges",
        }
    }
}

/// The parts of the document `fib` tells of; `text`: the characters of the main document,
/// `chpx` and `papx`: the direct formats of the file.
pub(crate) fn find(
    fib: &Fib,
    text: &[(u16, u32)],
    chpx: &[PropRun],
    papx: &[PropRun],
) -> BTreeSet<DocLost> {
    let mut out = BTreeSet::new();
    let mut add = |yes: bool, kind| {
        if yes {
            out.insert(kind);
        }
    };
    // §2.5.5 FibRgLw97: the lengths of the other stories.
    add(
        fib.ccp.footnotes > 0 || fib.ccp.endnotes > 0,
        DocLost::Footnotes,
    );
    add(fib.ccp.comments > 0, DocLost::Comments);
    // §2.8.? PlcfHdd: six stories of note separators, then those of the sections.
    add(fib.has_headers, DocLost::Headers);
    // §2.8.37 PlcfSpa: anchors of shapes; §2.9.? SttbfBkmk: names of bookmarks.
    let len = |i: usize| fib.fc_lcb.get(i).map_or(0, |e| e.1);
    add(len(fcl::PLC_SPA_MOM) > 0, DocLost::Shapes);
    add(len(fcl::STTBF_BKMK) > 0, DocLost::Bookmarks);
    add(text.iter().any(|c| c.0 == 0x13), DocLost::Fields);
    // The direct formats of the main document only.
    let chpx_used = used(chpx, text);
    let papx_used = used(papx, text);
    let has = |runs: &[&PropRun], skip: usize, sprm: &[u16]| {
        runs.iter().any(|r| {
            (sprms(r.grpprl.get(skip..).unwrap_or_default()).iter())
                .any(|(s, op)| sprm.contains(s) && op.iter().any(|b| *b != 0))
        })
    };
    // §2.6.2 sprmPFInTable, sprmPIlfo
    add(has(&papx_used, 2, &[0x2416]), DocLost::Tables);
    add(has(&papx_used, 2, &[0x460B]), DocLost::Numbering);
    // §2.6.1 sprmCFRMarkDel, sprmCFRMarkIns
    add(
        has(&chpx_used, 0, &[0x0800, 0x0801]),
        DocLost::TrackedChanges,
    );
    // §2.4.? a picture is U+0001 with sprmCPicLocation.
    let picture = text.iter().filter(|c| c.0 == 0x01).any(|&(_, fc)| {
        crate::doc::find_run(chpx, fc)
            .is_some_and(|i| sprms(&chpx[i].grpprl).iter().any(|(s, _)| *s == 0x6A03))
    });
    add(picture, DocLost::Pictures);
    out
}

/// The runs with characters of `text`.
fn used<'a>(runs: &'a [PropRun], text: &[(u16, u32)]) -> Vec<&'a PropRun> {
    let mut out: Vec<&PropRun> = Vec::new();
    for &(_, fc) in text {
        if out.last().is_some_and(|r| (r.start..r.end).contains(&fc)) {
            continue;
        }
        out.extend(crate::doc::find_run(runs, fc).map(|i| &runs[i]));
    }
    out
}
