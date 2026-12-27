//! Recovery copies of a workbook opened from an `.xls` or `.xlsb`: they know what the original
//! has that was not read, so that the question before saving is asked for them as well.

use super::{EngineError, Result, SheetEngine, Workbook};
use bo_binary::Lost;
use bo_opc::{Limits, Package, Relationship, TargetMode};

/// The format [`SheetEngine::save`] takes for such a copy: an `.xlsx` with the list in it.
pub(super) const FORMAT: &str = "recovery";
const PART: &str = "/docProps/losses.xml";
const REL: &str = "urn:x-bluestar:recovery-losses";

impl SheetEngine {
    /// What the original has that was not read; `None`: nothing.
    pub(crate) fn unread_list(&self) -> Option<String> {
        (!self.lost.is_empty()).then(|| self.lost.join(" "))
    }
}

/// The `.xlsx` package `bytes` with `list` in it.
pub(crate) fn with_list(bytes: &[u8], list: &str) -> Result<Vec<u8>> {
    let bad = |e: bo_opc::OpcError| EngineError::Format(e.to_string());
    let mut pkg = Package::read(bytes, &Limits::default()).map_err(bad)?;
    let data = format!("<losses>{list}</losses>").into_bytes();
    pkg.add_part(PART, "application/xml", data).map_err(bad)?;
    let mut rels = pkg.relationships("/").map_err(bad)?;
    rels.push(Relationship {
        id: "rIdLosses".into(),
        rel_type: REL.into(),
        target: PART.into(),
        mode: TargetMode::Internal,
    });
    pkg.set_relationships("/", &rels);
    pkg.write().map_err(bad)
}

/// Takes the list out of a workbook that was read: only a copy has it, no file saved from one.
pub(super) fn take(wb: &mut Workbook) -> Vec<&'static str> {
    let rels = &mut wb.opaque.package_rels;
    let Some(i) = rels.iter().position(|r| r.rel_type == REL) else {
        return Vec::new();
    };
    let part = rels.remove(i).target;
    let parts = &mut wb.opaque.parts;
    let Some(i) = parts.iter().position(|p| p.name == part) else {
        return Vec::new();
    };
    let data = parts.remove(i).data;
    let text = String::from_utf8_lossy(&data);
    let words: Vec<&str> = text.split(['<', '>', ' ']).collect();
    Lost::ALL
        .into_iter()
        .map(Lost::key)
        .filter(|k| words.contains(k))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn opened(bytes: &[u8]) -> SheetEngine {
        let mut e = SheetEngine::new();
        e.open(bytes, "copy.xlsx").unwrap();
        e
    }

    fn has_list(bytes: &[u8]) -> bool {
        let pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).unwrap();
        pkg.parts().iter().any(|p| p.name == PART)
    }

    /// A copy has lost what the workbook lost and says so, also one of a copy, and one with a
    /// password; a file saved from either does not carry the list.
    #[test]
    fn a_copy_knows_what_its_original_has_more() {
        let mut e = SheetEngine::new();
        e.new_workbook("Book1.xlsx").unwrap();
        assert!(!has_list(&e.save(FORMAT, 0).unwrap()), "nothing is lost");
        e.lost = vec!["charts", "pivotTables"];
        let mut copy = opened(&e.save(FORMAT, 0).unwrap());
        assert_eq!(copy.info().unwrap().lost, ["charts", "pivotTables"]);
        let again = opened(&copy.save(FORMAT, 0).unwrap());
        assert_eq!(again.info().unwrap().lost, copy.info().unwrap().lost);
        let aside = e.save_recovery_later().unwrap().write().unwrap();
        assert!(has_list(&aside), "one written on another thread too");
        for e in [&mut e, &mut copy] {
            let saved = e.save("xlsx", 0).unwrap();
            assert!(!has_list(&saved));
            assert_eq!(opened(&saved).info().unwrap().lost, [] as [&str; 0]);
        }
        e.set_save_password(Some("a"));
        let locked = e.save(FORMAT, 0).unwrap();
        let mut open = SheetEngine::new();
        open.open_with_password(&locked, "copy.xlsx", Some("a"))
            .unwrap();
        assert_eq!(open.info().unwrap().lost.len(), 2);
    }
}
