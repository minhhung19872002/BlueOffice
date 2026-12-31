//! An embedded object of a document as RTF has it (`\objdata`): the structure of an OLE 1.0
//! embedded object ([MS-OLEDS] §2.2.5) around the compound file of the object.

use bo_model::ole::OleObject;
use std::io::{Cursor, Write as _};

/// Largest object that goes along.
const MAX: usize = 16 << 20;

/// The class of the documents of office programs that are a package (ECMA-376) as they are
/// embedded, by program.
fn class_id(prog_id: &str) -> Option<&'static str> {
    Some(match prog_id {
        "Word.Document.12" => "f4754c9b-64f5-4b40-8af4-679732ac0607",
        "Excel.Sheet.12" => "00020830-0000-0000-c000-000000000046",
        "PowerPoint.Show.12" => "cf4f55f4-8f87-4d47-80bb-5808164bb3f8",
        "PowerPoint.Slide.12" => "048eb43e-2059-422f-95e0-557da96038af",
        _ => return None,
    })
}

/// The data of `ole`, whose part is `bytes`; `None` when it has no form there: a link, whose file
/// is nobody's business, or a file of a program that is not known here.
pub(crate) fn embedded(ole: &OleObject, bytes: &[u8]) -> Option<Vec<u8>> {
    let name = ole.prog_id.as_str();
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-');
    if ole.link.is_some() || bytes.len() > MAX || name.is_empty() || !name.bytes().all(plain) {
        return None;
    }
    let file = if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        bytes.to_vec()
    } else if bytes.starts_with(b"PK") {
        let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).ok()?;
        file.set_storage_clsid("/", class_id(name)?.parse().ok()?)
            .ok()?;
        file.create_stream("/Package").ok()?.write_all(bytes).ok()?;
        file.flush().ok()?;
        file.into_inner().into_inner()
    } else {
        return None;
    };
    let mut out = Vec::with_capacity(file.len() + 64);
    let mut put = |n: u32| out.extend(n.to_le_bytes());
    // §2.2.4 ObjectHeader: version, embedded, class, and no names of topic and item.
    put(0x0501);
    put(2);
    put(u32::try_from(name.len() + 1).ok()?);
    out.extend(name.as_bytes());
    out.push(0);
    out.extend([0; 8]);
    out.extend(u32::try_from(file.len()).ok()?.to_le_bytes());
    out.extend(&file);
    // §2.2.1: no picture of its own, the text of the group has it.
    out.extend(0x0501_u32.to_le_bytes());
    out.extend([0; 4]);
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Read as _;

    #[test]
    fn a_workbook_is_an_object_of_its_program() {
        let mut ole = OleObject {
            prog_id: "Excel.Sheet.12".into(),
            package: "/word/embeddings/a.xlsx".into(),
            ..OleObject::default()
        };
        let data = embedded(&ole, b"PK book").unwrap();
        assert_eq!(data[..12], [1, 5, 0, 0, 2, 0, 0, 0, 15, 0, 0, 0]);
        assert_eq!(&data[12..27], b"Excel.Sheet.12\0");
        let n = u32::from_le_bytes(data[35..39].try_into().unwrap()) as usize;
        assert_eq!(data.len(), 39 + n + 8);
        let mut file = cfb::CompoundFile::open(Cursor::new(&data[39..39 + n])).unwrap();
        assert!(!file.root_entry().clsid().is_nil());
        let mut book = Vec::new();
        file.open_stream("/Package")
            .unwrap()
            .read_to_end(&mut book)
            .unwrap();
        assert_eq!(book, b"PK book");
        // Nothing else has a form.
        assert!(embedded(&ole, b"MZ").is_none());
        ole.prog_id = "Un{known".into();
        assert!(embedded(&ole, b"PK book").is_none());
        ole.prog_id = "Excel.Sheet.12".into();
        ole.link = Some(bo_model::ole::OleLink::default());
        assert!(embedded(&ole, b"PK book").is_none());
    }
}
