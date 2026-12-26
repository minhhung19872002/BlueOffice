//! Ink in a document: an [`crate::Image`] whose `media` is an InkML part
//! ([MS-ODRAWXML] §2.1.4 "Ink Content Part"), as a chart frame names its chart part.
//! The part's bytes are in [`crate::Document::media`]; an edit of the ink puts the new
//! bytes under a new name, so a part never changes under the frames that show it.

/// Part name of ink number `n` below `root` (`/word`).
#[must_use]
pub fn ink_name(root: &str, n: usize) -> String {
    format!("{root}/ink/ink{n}.xml")
}

/// Is `name` the media name of ink ([`ink_name`])?
#[must_use]
pub fn is_ink_name(name: &str) -> bool {
    name.rsplit_once("/ink/ink")
        .and_then(|(_, n)| n.strip_suffix(".xml"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(ink_name("/word", 3), "/word/ink/ink3.xml");
        assert!(is_ink_name("/word/ink/ink3.xml"));
        assert!(!is_ink_name("/word/ink/ink.xml"));
        assert!(!is_ink_name("/word/ink/ink3.png"));
        assert!(!is_ink_name("/word/media/image3.xml"));
    }
}
