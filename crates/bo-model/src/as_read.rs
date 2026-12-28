//! What of a package was unused already when it was read. Saving leaves out what the file used
//! then and uses no more (deleted pictures, charts, slides, sheets), and keeps the rest.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The state of a package just read; empty for a new file.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AsRead {
    /// The relationships could not be followed: nothing may be left out.
    pub unfollowed: bool,
    /// Relationships to content that nothing in their part names: part, id and target.
    pub unnamed: BTreeSet<(String, String, String)>,
    /// Relationships to ink that their part names.
    pub ink: BTreeSet<(String, String, String)>,
    /// Parts nothing leads to.
    pub stray: BTreeSet<String>,
    /// Names of the parts that belong to nothing in the file: nothing leads to them, or only a
    /// relationship that nothing names. Saving keeps them; Check for Issues lists them.
    pub unused: BTreeSet<String>,
    /// Caches and values nothing uses, by names of the format.
    pub loose: BTreeSet<String>,
    /// Fingerprint of what the preview picture of the file shows; `None` without a preview.
    pub preview: Option<u64>,
    /// Fingerprint of the titles the extended properties list.
    pub titles: Option<u64>,
}

/// Not a part of the content: a file is the same whatever it had unused.
impl PartialEq for AsRead {
    fn eq(&self, _: &AsRead) -> bool {
        true
    }
}

impl Eq for AsRead {}
