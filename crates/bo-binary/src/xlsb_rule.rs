//! Pivot table rules of a `.xlsb` ([MS-XLSB] §2.2.5.3.9) as the `pivotArea` elements of an
//! `.xlsx` (ECMA-376 Part 1, §18.3.1.68): what a format, a conditional format, the format of a
//! chart, the sort of a field or a calculated item applies to.

use std::fmt::Write as _;

use crate::bytes::{u16_at, u32_at, u8_at};
use crate::xlsb_pivot::{number, switch, text};
use crate::{malformed, Result};

/// BrtBeginPRule and BrtEndPRule.
pub(crate) const BEGIN: u32 = 247;
const END: u32 = 248;

/// Most fields and items of one rule.
const MAX_PARTS: usize = 100_000;

/// A rule while its records come.
#[derive(Debug, Default)]
pub(crate) struct Area {
    attrs: String,
    references: String,
    fields: usize,
    parts: usize,
    /// The reference that is open has items.
    items: bool,
}

/// §2.4.186 BrtBeginPRule: a PRuleHeaderData (§2.5.111).
pub(crate) fn begin(d: &[u8]) -> Result<Area> {
    // §18.18.58 ST_PivotAreaType
    const TYPES: [&str; 7] = [
        "none", "normal", "data", "all", "origin", "button", "topRight",
    ];
    let mut a = String::new();
    let field = u32_at(d, 0)?;
    if field != u32::MAX {
        #[allow(clippy::cast_possible_wrap)]
        number(&mut a, "field", field as i32);
    }
    let kind = TYPES.get(usize::from(u8_at(d, 4)?));
    let kind = kind.ok_or_else(|| malformed("a rule of a pivot table"))?;
    if *kind != "normal" {
        text(&mut a, "type", kind);
    }
    let flags = u8_at(d, 5)?;
    let bit = |k: u8| flags >> k & 1 != 0;
    switch(&mut a, "dataOnly", bit(0), true);
    switch(&mut a, "labelOnly", bit(1), false);
    switch(&mut a, "grandRow", bit(2), false);
    switch(&mut a, "grandCol", bit(3), false);
    switch(&mut a, "cacheIndex", bit(4), false);
    switch(&mut a, "outline", bit(5), true);
    if bit(6) {
        let part = crate::xlsb_look::rfx(d, 8);
        let part = part.ok_or_else(|| malformed("a rule of a pivot table"))?;
        text(&mut a, "offset", &part.to_string());
    }
    switch(&mut a, "collapsedLevelsAreSubtotals", bit(7), false);
    let place = u16_at(d, 6)?;
    let axis = match place & 0xF {
        1 => Some("axisRow"),
        2 => Some("axisCol"),
        4 => Some("axisPage"),
        8 => Some("axisValues"),
        _ => None,
    };
    if let Some(axis) = axis {
        text(&mut a, "axis", axis);
    }
    number(&mut a, "fieldPosition", place >> 4 & 0xFF);
    Ok(Area {
        attrs: a,
        ..Area::default()
    })
}

impl Area {
    /// The next record of the rule; the element once it ends.
    pub(crate) fn record(&mut self, typ: u32, d: &[u8]) -> Result<Option<String>> {
        // §18.3.1.69 reference
        const SUBTOTALS: [&str; 12] = [
            "defaultSubtotal",
            "sumSubtotal",
            "countASubtotal",
            "avgSubtotal",
            "maxSubtotal",
            "minSubtotal",
            "productSubtotal",
            "countSubtotal",
            "stdDevSubtotal",
            "stdDevPSubtotal",
            "varSubtotal",
            "varPSubtotal",
        ];
        self.parts += 1;
        if self.parts > MAX_PARTS {
            return Err(malformed("a rule of a pivot table"));
        }
        let out = &mut self.references;
        match typ {
            // §2.4.180 BrtBeginPRFilter
            251 => {
                self.fields += 1;
                self.items = false;
                out.push_str("<reference");
                number(out, "field", u32_at(d, 0)?);
                number(out, "count", u32_at(d, 4)?);
                switch(out, "selected", u8_at(d, 10)? & 1 != 0, true);
                let flags = u16_at(d, 8)?;
                for (k, name) in SUBTOTALS.iter().enumerate() {
                    switch(out, name, flags >> (k + 1) & 1 != 0, false);
                }
            }
            // BrtBeginPRFItem
            382 => {
                if !self.items {
                    out.push('>');
                    self.items = true;
                }
                let _ = write!(out, "<x v=\"{}\"/>", u32_at(d, 0)?);
            }
            252 => out.push_str(if self.items { "</reference>" } else { "/>" }),
            END => {
                let attrs = &self.attrs;
                return Ok(Some(if self.fields == 0 {
                    format!("<pivotArea{attrs}/>")
                } else {
                    format!(
                        "<pivotArea{attrs}><references count=\"{}\">{out}</references></pivotArea>",
                        self.fields
                    )
                }));
            }
            _ => {}
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule of `records`, given as numbers and bytes.
    fn area(head: &[u8], records: &[(u32, &[u8])]) -> String {
        let mut rule = begin(head).unwrap();
        for (typ, d) in records {
            if let Some(xml) = rule.record(*typ, d).unwrap() {
                return xml;
            }
        }
        panic!("the rule has no end");
    }

    // Records and elements of one workbook saved in both formats.
    #[test]
    fn rules_are_the_areas_of_the_other_format() {
        let label = area(
            &[0xFF, 0xFF, 0xFF, 0xFF, 1, 0x22, 0, 0],
            &[
                (249, &[1, 0, 0, 0]),
                (251, &[0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1]),
                (382, &[0, 0, 0, 0]),
                (383, &[]),
                (252, &[]),
                (250, &[]),
                (248, &[]),
            ],
        );
        assert_eq!(label, "<pivotArea dataOnly=\"0\" labelOnly=\"1\" fieldPosition=\"0\"><references count=\"1\"><reference field=\"0\" count=\"1\"><x v=\"0\"/></reference></references></pivotArea>");
        let cells = area(
            &[0xFF, 0xFF, 0xFF, 0xFF, 1, 0x81, 0, 0],
            &[
                (251, &[0xFE, 0xFF, 0xFF, 0xFF, 1, 0, 0, 0, 1, 0, 0]),
                (382, &[0, 0, 0, 0]),
                (252, &[]),
                (251, &[1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0]),
                (252, &[]),
                (248, &[]),
            ],
        );
        assert_eq!(cells, "<pivotArea outline=\"0\" collapsedLevelsAreSubtotals=\"1\" fieldPosition=\"0\"><references count=\"2\"><reference field=\"4294967294\" count=\"1\" selected=\"0\"><x v=\"0\"/></reference><reference field=\"1\" count=\"0\" selected=\"0\"/></references></pivotArea>");
        let button = area(&[2, 0, 0, 0, 5, 0x22, 0x11, 0], &[(248, &[])]);
        assert_eq!(button, "<pivotArea field=\"2\" type=\"button\" dataOnly=\"0\" labelOnly=\"1\" axis=\"axisRow\" fieldPosition=\"1\"/>");
        assert!(begin(&[0xFF, 0xFF, 0xFF, 0xFF, 9, 0, 0, 0]).is_err());
    }
}
