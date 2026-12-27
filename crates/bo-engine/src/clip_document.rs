//! The document a word processor puts on the clipboard with its copy ("Embed Source"): a
//! compound file ([MS-CFB]) whose stream `Package` is the file an embedded object made of the
//! copy would hold ([MS-OLEDS]).

use bo_model::Document;
use std::io::{Cursor, Read as _};

/// Largest document that is read.
const MAX: u64 = 256 << 20;

/// The document in `data`; `None` when there is none that can be read.
pub(crate) fn read(data: &[u8]) -> Option<Document> {
    let mut package = Vec::new();
    let mut file = cfb::CompoundFile::open(Cursor::new(data)).ok()?;
    let stream = file.open_stream("/Package").ok()?;
    stream.take(MAX).read_to_end(&mut package).ok()?;
    bo_docx::read_docx(&package).ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn the_document_in_a_compound_file() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/corpus/doc/r13-23-bieu-do.docx"
        );
        let docx = std::fs::read(path).unwrap();
        let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        file.create_stream("/Package")
            .unwrap()
            .write_all(&docx)
            .unwrap();
        file.flush().unwrap();
        let ole = file.into_inner().into_inner();
        let doc = read(&ole).unwrap();
        let open = "<p>a</p><span>b</span>";
        let all = |html: &str| -> serde_json::Value {
            let clip = bo_edit::Session::clip_of_file(doc.clone(), html).unwrap();
            serde_json::from_str(&clip).unwrap()
        };
        let (a, b) = (all("<p>a</p>"), all(open));
        let blocks = |v: &serde_json::Value| v["blocks"].as_array().unwrap().len();
        // Closed: the mark of the last paragraph comes along.
        assert_eq!(blocks(&a), blocks(&b) + 1);
        let parts = a["parcel"]["parts"].as_object().unwrap();
        assert_eq!(
            parts
                .keys()
                .filter(|k| k.starts_with("/word/charts/chart"))
                .count(),
            3
        );
        assert!(read(b"").is_none() && read(&docx).is_none());
        assert!(read(&ole[..ole.len() / 2]).is_none());
    }
}
