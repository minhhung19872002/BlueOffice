//! Protection of a sheet and of the structure of a workbook, as the elements an `.xlsx` has for
//! them (ECMA-376 Part 1, §18.3.1.85 sheetProtection, §18.2.29 workbookProtection).
//!
//! [MS-XLS] §2.4.207 Protect, §2.4.180 ObjProtect, §2.4.253 ScenProtect, §2.4.191 Password,
//! §2.4.112 FeatHdr; [MS-XLSB] BrtSheetProtection, BrtSheetProtectionIso, BrtBookProtection,
//! BrtBookProtectionIso.

use crate::bytes::{slice, u16_at, u32_at};
use crate::Result;
use base64::Engine as _;
use bo_model::sheet::RawXml;
use std::fmt::Write as _;

/// What may stay allowed, in the order of the bits of FeatHdr and the fields of BrtSheetProtection,
/// and whether it is forbidden when nothing is said.
const WHAT: [(&str, bool); 15] = [
    ("objects", false),
    ("scenarios", false),
    ("formatCells", true),
    ("formatColumns", true),
    ("formatRows", true),
    ("insertColumns", true),
    ("insertRows", true),
    ("insertHyperlinks", true),
    ("deleteColumns", true),
    ("deleteRows", true),
    ("selectLockedCells", false),
    ("sort", true),
    ("autoFilter", true),
    ("pivotTables", true),
    ("selectUnlockedCells", false),
];

/// The usual: nothing but choosing cells.
const USUAL: u32 = 0x4403;

/// A password kept as a salted hash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Hash {
    algorithm: String,
    value: String,
    salt: String,
    spin: u32,
}

impl Hash {
    /// Hash, salt and algorithm from `off`; `None` without a password.
    fn read(d: &[u8], off: usize, spin: u32) -> Result<(Option<Self>, usize)> {
        let bytes = |off: usize| -> Result<(String, usize)> {
            let len = u32_at(d, off)? as usize;
            let b = slice(d, off + 4, len)?;
            let text = base64::engine::general_purpose::STANDARD.encode(b);
            Ok((text, off + 4 + len))
        };
        let (value, at) = bytes(off)?;
        let (salt, at) = bytes(at)?;
        let (algorithm, size) = crate::xlsb::wide_string(d, at)?;
        let out = Hash {
            algorithm,
            value,
            salt,
            spin,
        };
        let plain = |s: &str| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let known = !out.value.is_empty() && !out.algorithm.is_empty() && plain(&out.algorithm);
        Ok((known.then_some(out), at + size))
    }

    /// The attributes, their names after `prefix` when there is one.
    fn write(&self, prefix: &str, out: &mut String) {
        for (name, value) in [
            ("algorithmName", self.algorithm.as_str()),
            ("hashValue", &self.value),
            ("saltValue", &self.salt),
            ("spinCount", &self.spin.to_string()),
        ] {
            let mut name = name.to_owned();
            if !prefix.is_empty() {
                name[..1].make_ascii_uppercase();
            }
            let _ = write!(out, " {prefix}{name}=\"{value}\"");
        }
    }
}

/// Protection of a sheet.
#[derive(Debug, Default)]
pub(crate) struct SheetProtection {
    locked: bool,
    password: u16,
    hash: Option<Hash>,
    /// Bits of [`WHAT`] that are allowed.
    allowed: Option<u32>,
    objects: bool,
    scenarios: bool,
    /// Ranges with a password of their own.
    pub ranges: bool,
}

impl SheetProtection {
    pub fn xls(&mut self, typ: u16, d: &[u8]) -> Result<()> {
        match typ {
            0x0012 => self.locked = u16_at(d, 0)? == 1,
            0x0013 => self.password = u16_at(d, 0)?,
            0x0063 => self.objects = u16_at(d, 0)? == 1,
            0x00DD => self.scenarios = u16_at(d, 0)? == 1,
            // The kind of feature: 2, protection.
            0x0867 if u16_at(d, 12)? == 2 && u32_at(d, 15)? == u32::MAX => {
                self.allowed = Some(u32_at(d, 19)?);
            }
            0x0868 if u16_at(d, 12)? == 2 => self.ranges = true,
            _ => {}
        }
        Ok(())
    }

    pub fn xlsb(&mut self, typ: u32, d: &[u8]) -> Result<()> {
        // The fields after the password.
        let fields = |off: usize| -> Result<(bool, u32)> {
            let mut allowed = 0;
            for k in 0..WHAT.len() {
                allowed |= u32::from(u32_at(d, off + 4 + 4 * k)? != 0) << k;
            }
            Ok((u32_at(d, off)? != 0, allowed))
        };
        match typ {
            535 => {
                let (locked, allowed) = fields(2)?;
                self.locked = locked;
                self.allowed = Some(allowed);
                self.password = u16_at(d, 0)?;
            }
            678 => {
                let (locked, allowed) = fields(4)?;
                self.locked = locked;
                self.allowed = Some(allowed);
                self.hash = Hash::read(d, 68, u32_at(d, 0)?)?.0;
            }
            536 | 679 => self.ranges = true,
            _ => {}
        }
        Ok(())
    }

    pub fn finish(self) -> Option<RawXml> {
        if !self.locked {
            return None;
        }
        let allowed = self
            .allowed
            .unwrap_or_else(|| USUAL & !(u32::from(self.objects) | u32::from(self.scenarios) << 1));
        let mut a = String::new();
        password(self.hash.as_ref(), "", self.password, &mut a);
        a.push_str(" sheet=\"1\"");
        for (k, (name, usual)) in WHAT.iter().enumerate() {
            let forbidden = allowed & 1 << k == 0;
            if forbidden != *usual {
                let _ = write!(a, " {name}=\"{}\"", u8::from(forbidden));
            }
        }
        Some(RawXml {
            after: "sheetProtection".into(),
            xml: format!("<sheetProtection{a}/>"),
        })
    }
}

fn password(hash: Option<&Hash>, prefix: &str, short: u16, out: &mut String) {
    if let Some(hash) = hash {
        hash.write(prefix, out);
    } else if short != 0 {
        let name = if prefix.is_empty() {
            "password".to_owned()
        } else {
            format!("{prefix}Password")
        };
        let _ = write!(out, " {name}=\"{short:04X}\"");
    }
}

/// Protection of the structure of a workbook.
#[derive(Debug, Default)]
pub(crate) struct BookProtection {
    structure: bool,
    windows: bool,
    password: u16,
    hash: Option<Hash>,
}

impl BookProtection {
    pub fn xls(&mut self, typ: u16, d: &[u8]) -> Result<()> {
        match typ {
            0x0012 => self.structure = u16_at(d, 0)? == 1,
            0x0013 => self.password = u16_at(d, 0)?,
            0x0019 => self.windows = u16_at(d, 0)? == 1,
            _ => {}
        }
        Ok(())
    }

    pub fn xlsb(&mut self, typ: u32, d: &[u8]) -> Result<()> {
        let mut lock = |flags: u16| {
            self.structure = flags & 1 != 0;
            self.windows = flags & 2 != 0;
        };
        match typ {
            534 => {
                lock(u16_at(d, 4)?);
                self.password = u16_at(d, 0)?;
            }
            677 => {
                lock(u16_at(d, 8)?);
                self.hash = Hash::read(d, 10, u32_at(d, 0)?)?.0;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn finish(self) -> Option<RawXml> {
        if !self.structure && !self.windows {
            return None;
        }
        let mut a = String::new();
        password(self.hash.as_ref(), "workbook", self.password, &mut a);
        if self.structure {
            a.push_str(" lockStructure=\"1\"");
        }
        if self.windows {
            a.push_str(" lockWindows=\"1\"");
        }
        Some(RawXml {
            after: "workbookProtection".into(),
            xml: format!("<workbookProtection{a}/>"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn random_records_never_panic(data in proptest::collection::vec(proptest::num::u8::ANY, 0..300)) {
            let (mut s, mut b) = (SheetProtection::default(), BookProtection::default());
            for typ in [0x12, 0x13, 0x19, 0x63, 0xDD, 0x867, 0x868] {
                let _ = s.xls(typ, &data);
                let _ = b.xls(typ, &data);
            }
            for typ in 534..700 {
                let _ = s.xlsb(typ, &data);
                let _ = b.xlsb(typ, &data);
            }
            let _ = (s.finish(), b.finish());
        }
    }

    #[test]
    fn a_file_of_an_older_program_forbids_all_but_choosing_cells() {
        let mut s = SheetProtection::default();
        for (typ, d) in [(0x12, [1, 0]), (0x63, [1, 0]), (0x13, [0x1A, 0xCC])] {
            s.xls(typ, &d).unwrap();
        }
        assert_eq!(
            s.finish().unwrap().xml,
            r#"<sheetProtection password="CC1A" sheet="1" objects="1"/>"#
        );
    }
}
