//! Saving a file that was signed (ECMA-376 Part 2, §12): a signature holds for the bytes of the
//! parts. A file without a change is saved as it was opened, byte for byte, so its signatures
//! go on being valid; a changed one is saved without them, as the reference does.

use crate::{EngineError, Result};
use bo_opc::signatures;

/// The signed file that is open.
#[derive(Debug, Clone)]
pub(crate) struct SignedFile {
    /// Its package as opened (not encrypted).
    bytes: Vec<u8>,
    /// What saving gave right after opening ([`key`]); until it is known nothing is settled.
    saved: Option<u64>,
}

impl SignedFile {
    /// `None` when `bytes` are not signed.
    pub(crate) fn new(bytes: &[u8]) -> Option<SignedFile> {
        signatures::signed(bytes).then(|| SignedFile {
            bytes: bytes.to_vec(),
            saved: None,
        })
    }

    /// `out` is what saving gives without a change. A file that cannot be saved has none.
    pub(crate) fn unchanged(&mut self, out: &Result<Vec<u8>>) {
        self.saved = Some(out.as_ref().map_or(0, |b| key(b)));
    }
}

/// `out`, a package to be written, as it goes into the file.
pub(crate) fn settle(out: Vec<u8>, file: Option<&SignedFile>) -> Result<Vec<u8>> {
    if !signatures::signed(&out) {
        return Ok(out);
    }
    match file.map(|f| (f, f.saved)) {
        Some((_, None)) => Ok(out),
        Some((f, Some(saved))) if saved == key(&out) => Ok(f.bytes.clone()),
        _ => signatures::without(&out).map_err(|e| EngineError::Format(e.to_string())),
    }
}

/// Tells packages apart by their parts, but not by the results of formulas: a cell with the time
/// of day is no change.
fn key(bytes: &[u8]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match bo_opc::Package::read(bytes, &bo_opc::Limits::default()) {
        Ok(pkg) => {
            for p in pkg.parts() {
                p.name.hash(&mut h);
                match std::str::from_utf8(&p.data) {
                    Ok(xml) if p.name.starts_with("/xl/worksheets/") => {
                        without_results(xml).hash(&mut h);
                    }
                    _ => p.data.hash(&mut h),
                }
            }
        }
        Err(_) => bytes.hash(&mut h),
    }
    h.finish()
}

/// The XML of a sheet without the values (§18.3.1.96) and types of the cells with a formula.
fn without_results(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(at) = rest.find("<c ") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let tag = rest.find('>').map_or(rest.len(), |i| i + 1);
        let end = if rest[..tag].ends_with("/>") {
            tag
        } else {
            rest.find("</c>").map_or(rest.len(), |i| i + 4)
        };
        let cell = &rest[..end];
        rest = &rest[end..];
        let formula = cell.find("<f>").or_else(|| cell.find("<f "));
        let Some(f) = formula else {
            out.push_str(cell);
            continue;
        };
        // The address and the format stay.
        for part in cell[..tag].split(' ').filter(|a| !a.starts_with("t=")) {
            out.push_str(part.trim_end_matches('>'));
            out.push(' ');
        }
        let value = cell[f..].find("<v>").map_or(cell.len(), |i| f + i);
        out.push_str(&cell[f..value]);
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::without_results;

    #[test]
    fn results_do_not_count() {
        let of = |t: &str, v: &str, f: &str| {
            without_results(&format!(
                r#"<row><c r="A1" s="2"{t}><f>{f}</f><v>{v}</v></c><c r="B1"/><c r="C1"><v>4</v></c></row>"#
            ))
        };
        assert_eq!(of("", "1", "NOW()"), of(r#" t="str""#, "x", "NOW()"));
        assert_ne!(of("", "1", "NOW()"), of("", "1", "TODAY()"));
        assert!(of("", "1", "NOW()").contains(r#"<c r="C1"><v>4</v></c></row>"#));
    }
}
