//! Which kind of workbook an embedded package is (ECMA-376 Part 1, §15.2.11): Office opens the data
//! of a chart only when the name and the content type of the part say what is in it.

use crate::{Limits, Package};

/// Content types of the workbook part (ECMA-376 Part 1, §12.3.23; [MS-OFFMACRO2] §2.2; [MS-XLSB])
/// and the extension of a file that has it.
const KINDS: [(&str, &str); 3] = [
    (
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml",
        "xlsx",
    ),
    (
        "application/vnd.ms-excel.sheet.macroEnabled.main+xml",
        "xlsm",
    ),
    (
        "application/vnd.ms-excel.sheet.binary.macroEnabled.main",
        "xlsb",
    ),
];

/// What the bytes of an embedded workbook are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddedBook {
    /// A workbook of this extension: `xlsx`, `xlsm` or `xlsb`.
    Known(&'static str),
    /// A whole file of another kind: encrypted ([MS-OFFCRYPTO] §2.3), an older or another format.
    Other,
    /// Nothing that can be read.
    Broken,
}

/// Looks into the content types of `bytes`.
#[must_use]
pub fn embedded_book(bytes: &[u8]) -> EmbeddedBook {
    // [MS-CFB] §2.2: an encrypted package or a workbook of Excel 97.
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        return EmbeddedBook::Other;
    }
    let Ok(pkg) = Package::read_parts(bytes, &Limits::default(), |_| false) else {
        return EmbeddedBook::Broken;
    };
    let Ok(types) = pkg.content_types() else {
        return EmbeddedBook::Other;
    };
    (types.overrides.iter().map(|o| &o.1))
        .chain(types.defaults.iter().map(|d| &d.1))
        .find_map(|t| KINDS.iter().find(|k| k.0.eq_ignore_ascii_case(t)))
        .map_or(EmbeddedBook::Other, |k| EmbeddedBook::Known(k.1))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn book(name: &str, content_type: &str) -> Vec<u8> {
        let mut p = Package::new();
        p.add_part(name, content_type, b"<workbook/>".to_vec())
            .unwrap();
        p.write().unwrap()
    }

    #[test]
    fn the_kind_is_that_of_the_workbook_part() {
        for (content_type, ext) in KINDS {
            let b = book("/xl/workbook.xml", content_type);
            assert_eq!(embedded_book(&b), EmbeddedBook::Known(ext));
        }
        let other = book("/word/document.xml", "application/xml");
        assert_eq!(embedded_book(&other), EmbeddedBook::Other);
        let cfb = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0];
        assert_eq!(embedded_book(&cfb), EmbeddedBook::Other);
        for bytes in [&b""[..], b"PK", &other[..other.len() / 2]] {
            assert_eq!(embedded_book(bytes), EmbeddedBook::Broken);
        }
    }
}
