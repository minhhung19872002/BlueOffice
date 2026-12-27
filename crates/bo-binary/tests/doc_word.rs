//! `.doc` files written by the reference word processor from texts of our own
//! (`tests/data/doc-*.doc`, no personal data), one per kind of content.

use bo_binary::{read_doc_lost, DocLost};
use bo_model::Document;

fn open(name: &str) -> (Document, Vec<DocLost>) {
    let path = format!("{}/tests/data/{name}.doc", env!("CARGO_MANIFEST_DIR"));
    let (doc, lost) = read_doc_lost(&std::fs::read(path).unwrap()).unwrap();
    (doc, lost.into_iter().collect())
}

/// What the reader leaves out is told, and only that.
#[test]
fn what_is_not_read_is_told() {
    use DocLost::{
        Bookmarks, Comments, Fields, Footnotes, Headers, Numbering, Pictures, Shapes, Tables,
        TrackedChanges,
    };
    let kinds: [(&str, &[DocLost]); 8] = [
        ("doc-tables", &[Tables]),
        ("doc-headers", &[Headers]),
        ("doc-notes", &[Footnotes]),
        ("doc-fields", &[Fields, Bookmarks]),
        ("doc-lists", &[Numbering]),
        ("doc-pictures", &[Pictures]),
        ("doc-changes", &[Comments, TrackedChanges]),
        ("doc-shapes", &[Shapes]),
    ];
    for (name, lost) in kinds {
        assert_eq!(open(name).1, lost, "{name}");
    }
}
