//! Links to other workbooks of a `.xls` ([MS-XLS] §2.4.271 SupBook, §2.4.105 ExternName) with
//! the values last read from them (§2.4.355 XCT, §2.4.64 CRN), as ECMA-376 Part 1, §18.14 has
//! them.

use crate::bytes::{f64_at, slice, u16_at, u8_at};
use crate::sheet::error_text;
use crate::xls::{short_xl_unicode_string, xl_unicode_string};
use bo_model::sheet::{CellError, CellValue, ExternalLink};

/// Most cached values kept of all links.
const MAX_VALUES: usize = 1 << 20;

/// The links while the records of the globals go by.
#[derive(Debug, Default)]
pub(crate) struct Links {
    /// The linked workbooks.
    pub list: Vec<ExternalLink>,
    /// Whether the SupBook read last is a workbook, and the sheet the values belong to.
    open: bool,
    sheet: usize,
    values: usize,
}

impl Links {
    /// A SupBook record: the number of the link from 1, `None` for another kind of source (the
    /// workbook itself, add-ins, DDE and OLE servers).
    pub(crate) fn book(&mut self, d: &[u8]) -> Option<usize> {
        self.open = false;
        let count = usize::from(u16_at(d, 0).ok()?);
        let cch = u16_at(d, 2).ok()?;
        if matches!(cch, 0x0401 | 0x3A01) || cch == 0 {
            return None;
        }
        let (path, used) = xl_unicode_string(d, 2).ok()?;
        let target = target(&path)?;
        let mut at = 2 + used;
        let mut sheets = Vec::new();
        for _ in 0..count {
            let Ok((name, used)) = xl_unicode_string(d, at) else {
                break;
            };
            sheets.push(name);
            at += used;
        }
        self.list.push(ExternalLink {
            target,
            cells: vec![Vec::new(); sheets.len()],
            sheets,
            ..ExternalLink::default()
        });
        self.open = true;
        self.sheet = 0;
        Some(self.list.len())
    }

    /// An ExternName record of a workbook: a defined name of it.
    pub(crate) fn name(&mut self, d: &[u8]) {
        let link = self.list.last_mut().filter(|_| self.open);
        if let (Some(l), Ok(n)) = (link, short_xl_unicode_string(d, 6)) {
            l.names.push((n, String::new()));
        }
    }

    /// An XCT record: the sheet of the CRN records after it.
    pub(crate) fn sheet(&mut self, d: &[u8]) {
        self.sheet = u16_at(d, 2).map_or(usize::MAX, usize::from);
    }

    /// A CRN record: values of cells side by side.
    pub(crate) fn values(&mut self, d: &[u8]) {
        let link = self.list.last_mut().filter(|_| self.open);
        let Some(cells) = link.and_then(|l| l.cells.get_mut(self.sheet)) else {
            return;
        };
        let (Ok(last), Ok(first), Ok(row)) = (u8_at(d, 0), u8_at(d, 1), u16_at(d, 2)) else {
            return;
        };
        let mut at = 4;
        for col in first..=last {
            // §2.5.231 SerAr: a kind and what it holds.
            let Ok(kind) = u8_at(d, at) else { return };
            let value = match kind {
                0x01 => f64_at(d, at + 1).ok().map(CellValue::Number),
                0x02 => {
                    let Ok((s, used)) = xl_unicode_string(d, at + 1) else {
                        return;
                    };
                    at += 1 + used;
                    self.values += 1;
                    if self.values > MAX_VALUES {
                        return;
                    }
                    cells.push((u32::from(row), u32::from(col), CellValue::Text(s)));
                    continue;
                }
                0x04 => u8_at(d, at + 1).ok().map(|b| CellValue::Bool(b != 0)),
                0x10 => u8_at(d, at + 1)
                    .ok()
                    .map(|e| CellValue::Error(CellError::parse(&error_text(e)))),
                _ => None,
            };
            if slice(d, at, 9).is_err() || self.values > MAX_VALUES {
                return;
            }
            at += 9;
            if let Some(v) = value {
                self.values += 1;
                cells.push((u32::from(row), u32::from(col), v));
            }
        }
    }
}

/// The target of a relationship for a virtual path (§2.5.277 VirtualPath): characters below 9
/// stand for parts of a path when it begins with 1.
fn target(path: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = path.chars();
    let mut absolute = false;
    if let Some(rest) = path.strip_prefix('\u{1}') {
        chars = rest.chars();
        while let Some(c) = chars.next() {
            match c {
                // chVolume: a drive letter, or @ for a server.
                '\u{1}' => {
                    absolute = true;
                    match chars.next()? {
                        '@' => out.push_str("\\\\"),
                        drive => {
                            out.push(drive);
                            out.push_str(":\\");
                        }
                    }
                }
                // chSameVolume, chDownDir
                '\u{2}' | '\u{3}' => out.push('\\'),
                '\u{4}' => out.push_str("..\\"),
                // chLongVolume: a length and as many characters.
                '\u{5}' => {
                    let n = u32::from(chars.next()?);
                    absolute = true;
                    out.extend(chars.by_ref().take(n as usize));
                }
                // The folders of the program: only the name of the file is known.
                '\u{6}' | '\u{7}' | '\u{8}' => {}
                c if c < ' ' => return None,
                c => out.push(c),
            }
        }
    } else {
        // A server and its topic (DDE, OLE) have chDownDir between them.
        if path.contains(|c: char| c < ' ') {
            return None;
        }
        out.extend(chars);
    }
    if out.is_empty() {
        return None;
    }
    let web = out.contains("://");
    let mut s = String::from(if absolute && !web { "file:///" } else { "" });
    for c in out.chars() {
        match c {
            '%' if !web => s.push_str("%25"),
            ' ' => s.push_str("%20"),
            '#' if !web => s.push_str("%23"),
            '\\' if !absolute => s.push('/'),
            c => s.push(c),
        }
    }
    Some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Vec<u8> {
        let mut v = u16::try_from(s.encode_utf16().count())
            .unwrap()
            .to_le_bytes()
            .to_vec();
        v.push(1);
        v.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
        v
    }

    #[test]
    fn a_link_keeps_its_file_its_sheets_and_the_values() {
        let mut l = Links::default();
        assert_eq!(l.book(&[2, 0, 0x01, 0x04]), None);
        l.values(&[0, 0, 0, 0, 1]);
        let mut d = vec![2, 0];
        d.extend(text("\u{1}\u{1}DBảng giá\u{3}Giá 1.xls"));
        d.extend(text("Bán"));
        d.extend(text("Kho"));
        assert_eq!(l.book(&d), Some(1));
        l.sheet(&[1, 0, 1, 0]);
        // Columns B to D of row 3: a number, nothing, a text.
        let mut crn = vec![3, 1, 2, 0, 1];
        crn.extend(12.5_f64.to_le_bytes());
        crn.extend([0; 9]);
        crn.push(2);
        crn.extend(text("chữ"));
        l.values(&crn);
        l.values(&crn[..7]);
        let link = &l.list[0];
        assert_eq!(link.target, "file:///D:\\Bảng%20giá\\Giá%201.xls");
        assert_eq!(link.sheets, ["Bán", "Kho"]);
        assert_eq!(
            link.cells[1],
            [
                (2, 1, CellValue::Number(12.5)),
                (2, 3, CellValue::Text("chữ".into()))
            ]
        );
    }

    #[test]
    fn paths_beside_the_workbook_and_servers() {
        assert_eq!(target("\u{1}Giá.xls").as_deref(), Some("Giá.xls"));
        assert_eq!(
            target("\u{1}\u{4}a\u{3}b.xls").as_deref(),
            Some("../a/b.xls")
        );
        assert_eq!(
            target("\u{1}\u{1}@may\u{3}kho\u{3}b.xls").as_deref(),
            Some("file:///\\\\may\\kho\\b.xls")
        );
        assert_eq!(target("Prog\u{3}topic"), None);
        assert_eq!(target("\u{1}\u{1}"), None);
    }
}
