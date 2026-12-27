//! Table styles by the theme's colours in Table Design: eight designs of our own, each in the text
//! colour and the six accents. The style's colours are theme colours (ECMA-376 Part 1, §17.3.2.6,
//! §17.4.32 `w:themeFill`), so another theme recolours the tables.

use bo_model::table_style::{TablePart, TablePartKind as K};
use bo_model::theme_color::ThemeColorRef;
use bo_model::{Border, Borders, Color, Raw, Style, StyleKind, StyleSheet, TableProps};

/// The theme colours a design comes in.
pub const SLOTS: [&str; 7] = [
    "text1", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
];

/// Which lines the table has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lines {
    None,
    /// Above and below the table.
    Ends,
    /// Between the rows and at the ends.
    Rows,
    /// Around the table only.
    Box,
    All,
}

/// How far a colour is from the theme's: percent lighter (+) or darker (−).
type Lum = i8;

struct Design {
    id: &'static str,
    lines: Lines,
    line: Lum,
    /// Eighths of a point.
    size: u32,
    /// Fill of the whole table.
    body: Option<Lum>,
    /// Fill of the header and total rows.
    head: Option<Lum>,
    /// The first and last columns are filled like the header.
    side: bool,
    band: Option<Lum>,
    /// Width of the line below the header.
    rule: u32,
}

/// The designs, in gallery order (`packages/editor/src/TableSets.tsx` draws their previews).
#[rustfmt::skip]
const DESIGNS: [Design; 8] = [
    Design { id: "rules",  lines: Lines::Ends, line: 0,  size: 8,  body: None,     head: None,      side: false, band: Some(80), rule: 8 },
    Design { id: "ledger", lines: Lines::Rows, line: 60, size: 4,  body: None,     head: None,      side: false, band: None,     rule: 12 },
    Design { id: "frame",  lines: Lines::Box,  line: 0,  size: 12, body: None,     head: Some(80),  side: false, band: None,     rule: 4 },
    Design { id: "mesh",   lines: Lines::All,  line: 40, size: 4,  body: None,     head: Some(60),  side: false, band: Some(80), rule: 8 },
    Design { id: "soft",   lines: Lines::None, line: 0,  size: 0,  body: None,     head: Some(60),  side: false, band: Some(80), rule: 12 },
    Design { id: "banner", lines: Lines::Rows, line: 40, size: 4,  body: None,     head: Some(0),   side: false, band: Some(80), rule: 0 },
    Design { id: "block",  lines: Lines::None, line: 0,  size: 0,  body: Some(80), head: Some(0),   side: true,  band: Some(60), rule: 0 },
    Design { id: "night",  lines: Lines::None, line: 0,  size: 0,  body: Some(-25), head: Some(-50), side: false, band: Some(0),  rule: 0 },
];

/// The theme colour `slot`, `lum` percent lighter or darker. Black has nothing darker: the text
/// colour gets lighter instead.
fn themed(slot: &str, lum: Lum) -> ThemeColorRef {
    let lum = if slot == "text1" && lum <= 0 {
        // A dark fill in the text colour: 0 → 35 %, −25 → 25 %, −50 → 5 % lighter.
        match lum {
            0 => 35,
            -25 => 25,
            _ => 5,
        }
    } else {
        lum
    };
    let byte = |rest: u8| u8::try_from((u16::from(rest) * 255 + 50) / 100).unwrap_or(u8::MAX);
    let left = 100u8.saturating_sub(lum.unsigned_abs());
    ThemeColorRef {
        name: slot.to_owned(),
        tint: (lum > 0).then(|| byte(left)),
        shade: (lum < 0).then(|| byte(left)),
    }
}

/// Text on a dark fill.
fn white() -> ThemeColorRef {
    ThemeColorRef {
        name: "background1".to_owned(),
        ..ThemeColorRef::default()
    }
}

fn find(preset: &str) -> Option<(&'static Design, &'static str)> {
    let (id, slot) = preset.split_once('-')?;
    let slot = SLOTS.into_iter().find(|s| *s == slot)?;
    Some((DESIGNS.iter().find(|d| d.id == id)?, slot))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
        .unwrap_or_default()
}

/// Id and name of the style of preset `preset` (`banner-accent1`).
pub(crate) fn names(preset: &str) -> Option<(String, String)> {
    let (d, slot) = find(preset)?;
    let id = format!("Bluestar{}{}", capital(d.id), capital(slot));
    let colour = match slot.strip_prefix("accent") {
        Some(n) => format!("Accent {n}"),
        None => "Text".to_owned(),
    };
    Some((id, format!("Bluestar {} {colour}", capital(d.id))))
}

/// The preset whose style is `id`.
pub(crate) fn preset_of(id: &str) -> Option<String> {
    let rest = id.strip_prefix("Bluestar")?;
    DESIGNS.iter().find_map(|d| {
        let slot = rest.strip_prefix(capital(d.id).as_str())?;
        let slot = SLOTS.into_iter().find(|s| capital(s) == slot)?;
        Some(format!("{}-{slot}", d.id))
    })
}

/// The table style of preset `preset` in the theme colours `slots`.
pub(crate) fn style(preset: &str, sheet: &StyleSheet, slots: &[(String, Color)]) -> Option<Style> {
    let (d, slot) = find(preset)?;
    let (id, name) = names(preset)?;
    let mut st = Style::new(&id, &name, StyleKind::Table);
    st.custom = true;
    st.quick = false;
    st.based_on = sheet.default_of(StyleKind::Table).map(|s| s.id.clone());

    let line = |lum: Lum, size: u32| {
        let theme = themed(slot, lum);
        let mut b = Border::single(size);
        b.color = theme.resolve(slots);
        b.theme = Some(theme);
        b
    };
    let on = |yes: bool| {
        Some(if yes {
            line(d.line, d.size)
        } else {
            crate::table::nil_border()
        })
    };
    let l = d.lines;
    let ends = l != Lines::None;
    let sides = matches!(l, Lines::Box | Lines::All);
    let mut props = TableProps {
        borders: Some(Borders {
            top: on(ends),
            bottom: on(ends),
            left: on(sides),
            right: on(sides),
            inside_h: on(matches!(l, Lines::Rows | Lines::All)),
            inside_v: on(l == Lines::All),
        }),
        ..TableProps::default()
    };
    // §17.7.6.7, §17.7.6.5: bands of one row and one column.
    for n in ["tblStyleRowBandSize", "tblStyleColBandSize"] {
        let xml = format!("<w:{n} w:val=\"1\"/>");
        props.unknown.push(Raw::new(xml, 0));
    }
    st.tblpr = Some(props);

    let part = |kind: K, fill: Option<Lum>| {
        let mut p = TablePart::new(kind);
        if let Some(lum) = fill {
            let theme = themed(slot, lum);
            p.cell.shading = theme.resolve(slots);
            p.cell.shading_theme = Some(theme);
            if lum <= 0 {
                p.rpr.color = white().resolve(slots);
                p.rpr.theme_color = Some(white());
            }
        }
        p
    };
    if d.body.is_some() {
        st.table_parts.push(part(K::Whole, d.body));
    }
    for (kind, edge) in [(K::FirstRow, true), (K::LastRow, false)] {
        let mut p = part(kind, d.head);
        p.rpr.bold = Some(true);
        if d.rule > 0 {
            let b = Some(line(0, d.rule));
            // The header has its line below, the total row above.
            p.cell.borders = Some(if edge {
                Borders {
                    bottom: b,
                    ..Borders::default()
                }
            } else {
                Borders {
                    top: b,
                    ..Borders::default()
                }
            });
        }
        st.table_parts.push(p);
    }
    for kind in [K::FirstCol, K::LastCol] {
        let mut p = part(kind, d.head.filter(|_| d.side));
        p.rpr.bold = Some(true);
        st.table_parts.push(p);
    }
    if d.band.is_some() {
        st.table_parts.push(part(K::Band1Vert, d.band));
        st.table_parts.push(part(K::Band1Horz, d.band));
    }
    Some(st)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots() -> Vec<(String, Color)> {
        bo_model::Document::default().theme_slots()
    }

    #[test]
    fn every_design_in_every_colour_has_its_own_style() {
        let mut ids = std::collections::BTreeSet::new();
        for d in &DESIGNS {
            for slot in SLOTS {
                let preset = format!("{}-{slot}", d.id);
                let st = style(&preset, &StyleSheet::default(), &slots()).unwrap();
                assert_eq!(preset_of(&st.id).as_deref(), Some(preset.as_str()));
                // Every fill is a theme colour with its present value.
                for p in &st.table_parts {
                    assert_eq!(p.cell.shading.is_some(), p.cell.shading_theme.is_some());
                }
                ids.insert(st.id);
            }
        }
        assert_eq!(ids.len(), 56);
        assert!(names("banner-accent7").is_none());
        assert!(names("other-accent1").is_none());
        assert_eq!(preset_of("BluestarGridBlue"), None);
    }

    #[test]
    fn lighter_and_darker_as_the_colour_picker() {
        assert_eq!(themed("accent1", 80).tint, Some(0x33));
        assert_eq!(themed("accent1", 60).tint, Some(0x66));
        assert_eq!(themed("accent1", 40).tint, Some(0x99));
        assert_eq!(themed("accent1", -25).shade, Some(0xBF));
        assert_eq!(themed("accent1", -50).shade, Some(0x80));
        assert_eq!(themed("accent1", 0).text(), "accent1");
    }
}
