//! Conditional formats that belong to a pivot table ([MS-XLS] §2.4.273.69 SXDSXCondFmt and
//! the rules after it) as ECMA-376 Part 1, §18.10.1.16 conditionalFormats. The formats
//! themselves are those of the sheet with the same priority.

use crate::bytes::{u16_at, u32_at, u8_at};
use crate::Result;
use bo_model::sheet::col_to_letters;
use std::borrow::Cow;
use std::fmt::Write as _;

/// Most formats, and most areas and references of one.
const MAX: usize = 4096;

/// §2.4.273.77 grbitSbt from its second bit on, as §18.3.1.72 reference names them.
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

#[derive(Default)]
struct Format {
    attrs: String,
    areas: Vec<Area>,
}

#[derive(Default)]
struct Area {
    attrs: String,
    references: Vec<(String, Vec<u16>)>,
}

/// `conditionalFormats` of the table with these records, and the priorities of the formats.
pub(crate) fn read(records: &[(u16, Cow<'_, [u8]>)]) -> Result<(String, Vec<u32>)> {
    let mut all: Vec<Format> = Vec::new();
    let mut priorities = Vec::new();
    let mut open = false;
    for (_, d) in records.iter().filter(|(typ, _)| *typ == 0x864) {
        let kind = (u8_at(d, 4)?, u8_at(d, 5)?);
        match kind {
            (0x1B, 0x35) if all.len() < MAX => {
                priorities.push(u32_at(d, 20)?);
                all.push(format(d)?);
                open = true;
                continue;
            }
            (0x1B, 0xFF) => open = false,
            _ => {}
        }
        let Some(areas) = all.last_mut().filter(|_| open).map(|f| &mut f.areas) else {
            continue;
        };
        match kind {
            (0x0C, 0x13) if areas.len() < MAX => areas.push(area(d)?),
            (0x0D, 0x14) => {
                let refs = areas.last_mut().map(|a| &mut a.references);
                if let Some(refs) = refs.filter(|r| r.len() < MAX) {
                    refs.push((reference(d)?, Vec::new()));
                }
            }
            (0x0D, 0x15) => {
                let last = areas.last_mut().and_then(|a| a.references.last_mut());
                if let Some((_, items)) = last {
                    let own = d.get(12..).unwrap_or_default().chunks_exact(2);
                    items.extend(own.map(|c| u16::from_le_bytes([c[0], c[1]])));
                }
            }
            _ => {}
        }
    }
    Ok((xml(&all), priorities))
}

fn xml(all: &[Format]) -> String {
    let mut out = String::new();
    if all.is_empty() {
        return out;
    }
    let _ = write!(out, "<conditionalFormats count=\"{}\">", all.len());
    for f in all {
        let (attrs, count) = (&f.attrs, f.areas.len());
        let _ = write!(
            out,
            "<conditionalFormat{attrs}><pivotAreas count=\"{count}\">"
        );
        for a in &f.areas {
            let _ = write!(out, "<pivotArea{}", a.attrs);
            if a.references.is_empty() {
                out.push_str("/>");
                continue;
            }
            let _ = write!(out, "><references count=\"{}\">", a.references.len());
            for (attrs, items) in &a.references {
                let _ = write!(out, "<reference{attrs} count=\"{}\">", items.len());
                for x in items {
                    let _ = write!(out, "<x v=\"{x}\"/>");
                }
                out.push_str("</reference>");
            }
            out.push_str("</references></pivotArea>");
        }
        out.push_str("</pivotAreas></conditionalFormat>");
    }
    out.push_str("</conditionalFormats>");
    out
}

/// §18.10.1.15 conditionalFormat
fn format(d: &[u8]) -> Result<Format> {
    let mut a = String::new();
    a.push_str(match u32_at(d, 12)? {
        1 => " scope=\"data\"",
        2 => " scope=\"field\"",
        _ => "",
    });
    a.push_str(match u32_at(d, 16)? {
        1 => " type=\"all\"",
        2 => " type=\"row\"",
        3 => " type=\"column\"",
        _ => "",
    });
    let _ = write!(a, " priority=\"{}\"", u32_at(d, 20)?);
    Ok(Format {
        attrs: a,
        areas: Vec::new(),
    })
}

/// §2.4.273.99 SXDSXrule as §18.3.1.68 pivotArea.
fn area(d: &[u8]) -> Result<Area> {
    let (kind, flags, more) = (u8_at(d, 12)? >> 4, u8_at(d, 13)?, u32_at(d, 14)?);
    let mut a = String::new();
    let field = u32_at(d, 30)?;
    if field < 0x100 {
        let _ = write!(a, " field=\"{field}\"");
    }
    let name = match kind {
        0 => Some("none"),
        2 => Some("data"),
        3 => Some("all"),
        4 => Some("origin"),
        5 => Some("button"),
        6 => Some("topRight"),
        _ => None,
    };
    if let Some(name) = name {
        let _ = write!(a, " type=\"{name}\"");
    }
    let bit = |k: u8| flags >> k & 1 != 0;
    for (on, text) in [
        (!bit(1), " dataOnly=\"0\""),
        (bit(2), " labelOnly=\"1\""),
        (bit(3), " grandRow=\"1\""),
        (bit(4), " grandCol=\"1\""),
        // fLineMode, after the 1 + 15 bits of fFuzzy and what is reserved
        (more >> 17 & 1 == 0, " outline=\"0\""),
        (more & 1 != 0, " collapsedLevelsAreSubtotals=\"1\""),
    ] {
        if on {
            a.push_str(text);
        }
    }
    // fPart: the cells from the first one of the area on
    if bit(0) {
        let v = |k: usize| u8_at(d, k).map(u32::from);
        let _ = write!(
            a,
            " offset=\"{}{}:{}{}\"",
            col_to_letters(v(20)?),
            v(18)? + 1,
            col_to_letters(v(21)?),
            v(19)? + 1
        );
    }
    let place = if field < 0x100 { u32_at(d, 26)? } else { 0 };
    let _ = write!(a, " fieldPosition=\"{place}\"");
    Ok(Area {
        attrs: a,
        references: Vec::new(),
    })
}

/// §2.4.273.77 SXDSXfilt as §18.3.1.72 reference; -2, the field of the values, is
/// 4294967294 there.
fn reference(d: &[u8]) -> Result<String> {
    let mut a = format!(" field=\"{}\"", u32_at(d, 20)?);
    if u16_at(d, 12)? & 0x10 == 0 {
        a.push_str(" selected=\"0\"");
    }
    let subtotals = u16_at(d, 14)?;
    for (k, name) in SUBTOTALS.iter().enumerate() {
        if subtotals >> (k + 1) & 1 != 0 {
            let _ = write!(a, " {name}=\"1\"");
        }
    }
    Ok(a)
}
