//! Theme colours of runs (ECMA-376 Part 1, §17.3.2.6 color: `w:themeColor`,
//! `w:themeTint`, `w:themeShade`) resolved against the document theme's colour
//! scheme (DrawingML §20.1.6.2 clrScheme) — so a theme change recolours the text.

use crate::write::Color;
use serde::{Deserialize, Serialize};

/// A run colour taken from the theme (§17.3.2.6 color attributes).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeColorRef {
    /// `w:themeColor` (§17.18.97 `ST_ThemeColor`: `accent1`, `text1`, `dark2`, …).
    pub name: String,
    /// `w:themeTint` (§17.18.38 `ST_UcharHexNumber`): lighten towards white.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint: Option<u8>,
    /// `w:themeShade`: darken towards black.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shade: Option<u8>,
}

/// The colour scheme slot (§20.1.6.2: `dk1` … `folHlink`) of an `ST_ThemeColor` value,
/// with the default colour scheme mapping (§17.15.1.20 clrSchemeMapping:
/// background1 → light1, text1 → dark1, background2 → light2, text2 → dark2).
#[must_use]
pub fn scheme_slot(name: &str) -> Option<&'static str> {
    Some(match name {
        "dark1" | "text1" => "dk1",
        "light1" | "background1" => "lt1",
        "dark2" | "text2" => "dk2",
        "light2" | "background2" => "lt2",
        "accent1" => "accent1",
        "accent2" => "accent2",
        "accent3" => "accent3",
        "accent4" => "accent4",
        "accent5" => "accent5",
        "accent6" => "accent6",
        "hyperlink" => "hlink",
        "followedHyperlink" => "folHlink",
        _ => return None,
    })
}

/// The entries of a `w:clrSchemeMapping` (§17.15.1.20) that are not the default mapping, as
/// (`ST_ThemeColor` value, `ST_WmlColorSchemeIndex` value), from its attributes.
#[must_use]
pub fn scheme_map<'a>(attrs: impl Iterator<Item = (&'a str, &'a str)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = attrs
        .filter_map(|(k, v)| {
            let name = match k {
                "bg1" => "background1",
                "t1" => "text1",
                "bg2" => "background2",
                "t2" => "text2",
                "accent1" | "accent2" | "accent3" | "accent4" | "accent5" | "accent6"
                | "hyperlink" | "followedHyperlink" => k,
                _ => return None,
            };
            (scheme_slot(v)? != scheme_slot(name)?).then(|| (name.to_owned(), v.to_owned()))
        })
        .collect();
    out.sort();
    out
}

/// Colour scheme (§20.1.6.2) of a document without a theme part: BlueOffice's first theme.
const DEFAULT_SCHEME: [(&str, &str); 12] = [
    ("dk1", "000000"),
    ("lt1", "FFFFFF"),
    ("dk2", "1B3A5C"),
    ("lt2", "E7EEF5"),
    ("accent1", "1F6FB2"),
    ("accent2", "2BA3A0"),
    ("accent3", "F2A541"),
    ("accent4", "D9534F"),
    ("accent5", "6C5CA8"),
    ("accent6", "7A8B99"),
    ("hlink", "1F6FB2"),
    ("folHlink", "6C5CA8"),
];

impl crate::Document {
    /// Colour scheme slots theme colours are chosen from: the document's, or the default
    /// ones when it has no theme yet.
    #[must_use]
    pub fn theme_slots(&self) -> Vec<(String, Color)> {
        if !self.design.theme_colors.is_empty() {
            return self.design.theme_colors.clone();
        }
        DEFAULT_SCHEME
            .iter()
            .filter_map(|(n, c)| Some(((*n).to_owned(), Color::from_hex(c)?)))
            .collect()
    }
}

/// A colour as hosts send it: `RRGGBB`, or with the theme colour it comes from as
/// `RRGGBB@name`, `RRGGBB@name+TT` (`w:themeTint` `TT`) or `RRGGBB@name-SS`
/// (`w:themeShade` `SS`), e.g. `D9E2F3@accent1+33`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColorSpec {
    /// The colour in the present theme.
    pub color: Color,
    /// The theme colour, when it is one.
    pub theme: Option<ThemeColorRef>,
}

impl ColorSpec {
    /// Parse a colour; an unknown theme colour leaves the plain one.
    #[must_use]
    pub fn parse(s: &str) -> Option<ColorSpec> {
        let color = Color::from_hex(s)?;
        let theme = s.split_once('@').and_then(|(_, t)| ThemeColorRef::parse(t));
        Some(ColorSpec { color, theme })
    }

    /// Colour and theme colour of an optional value, for the two fields of a property.
    #[must_use]
    pub fn split(s: Option<&str>) -> (Option<Color>, Option<ThemeColorRef>) {
        s.and_then(ColorSpec::parse)
            .map_or((None, None), |c| (Some(c.color), c.theme))
    }

    /// The text of a colour and its theme colour ([`ColorSpec::parse`] reads it back).
    #[must_use]
    pub fn text(color: Option<Color>, theme: Option<&ThemeColorRef>) -> Option<String> {
        let hex = color?.to_hex();
        Some(match theme {
            Some(t) if scheme_slot(&t.name).is_some() => format!("{hex}@{}", t.text()),
            _ => hex,
        })
    }
}

impl ThemeColorRef {
    /// Parse `name`, `name+TT` or `name-SS` (see [`ColorSpec`]).
    #[must_use]
    pub fn parse(s: &str) -> Option<ThemeColorRef> {
        let byte = |v: &str| u8::from_str_radix(v, 16).ok();
        let (name, tint, shade) = if let Some((n, v)) = s.split_once('+') {
            (n, Some(byte(v)?), None)
        } else if let Some((n, v)) = s.split_once('-') {
            (n, None, Some(byte(v)?))
        } else {
            (s, None, None)
        };
        scheme_slot(name)?;
        Some(ThemeColorRef {
            name: name.to_owned(),
            tint,
            shade,
        })
    }

    /// The text [`Self::parse`] reads.
    #[must_use]
    pub fn text(&self) -> String {
        match (self.tint, self.shade) {
            (Some(t), _) => format!("{}+{t:02X}", self.name),
            (None, Some(s)) => format!("{}-{s:02X}", self.name),
            (None, None) => self.name.clone(),
        }
    }

    /// The colour in a theme whose scheme is `slots` (`(slot, sRGB)` pairs), `None`
    /// when the slot is missing (`none` included).
    #[must_use]
    pub fn resolve(&self, slots: &[(String, Color)]) -> Option<Color> {
        self.resolve_mapped(slots, &[])
    }

    /// [`Self::resolve`] with the document's colour scheme mapping `map` (§17.15.1.20
    /// clrSchemeMapping: `(ST_ThemeColor, scheme colour)` pairs that are not the default ones).
    #[must_use]
    pub fn resolve_mapped(
        &self,
        slots: &[(String, Color)],
        map: &[(String, String)],
    ) -> Option<Color> {
        let name = map
            .iter()
            .find(|(k, _)| *k == self.name)
            .map_or(self.name.as_str(), |(_, v)| v);
        let slot = scheme_slot(name)?;
        let base = slots.iter().find(|(k, _)| k == slot)?.1;
        Some(self.apply(base))
    }

    /// `base` with the tint / shade applied on its HSL luminance: a tint `t` (of 255)
    /// gives L·t + (1 − t), a shade `s` gives L·s. The channels are cut, not rounded, as in
    /// the colours the reference word processor stores (`4472C4` with tint 33: `D9E2F3`).
    #[must_use]
    pub fn apply(&self, base: Color) -> Color {
        if self.tint.is_none() && self.shade.is_none() {
            return base;
        }
        let (h, s, mut l) = rgb_to_hsl(base);
        if let Some(t) = self.tint {
            let t = f64::from(t) / 255.0;
            l = l * t + (1.0 - t);
        }
        if let Some(sh) = self.shade {
            l *= f64::from(sh) / 255.0;
        }
        hsl_to_rgb(h, s, l.clamp(0.0, 1.0))
    }
}

fn rgb_to_hsl(c: Color) -> (f64, f64, f64) {
    let (r, g, b) = (
        f64::from(c.r) / 255.0,
        f64::from(c.g) / 255.0,
        f64::from(c.b) / 255.0,
    );
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = f64::midpoint(max, min);
    let d = max - min;
    if d.abs() < f64::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - r).abs() < f64::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f64::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_rgb(h: f64, s: f64, l: f64) -> Color {
    fn hue(p: f64, q: f64, mut t: f64) -> f64 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    }
    let (r, g, b) = if s.abs() < f64::EPSILON {
        (l, l, l)
    } else {
        let q = if l < 0.5 {
            l * (1.0 + s)
        } else {
            l + s - l * s
        };
        let p = 2.0 * l - q;
        (
            hue(p, q, h + 1.0 / 3.0),
            hue(p, q, h),
            hue(p, q, h - 1.0 / 3.0),
        )
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = |v: f64| (v * 255.0 + 1e-6).floor().clamp(0.0, 255.0) as u8;
    Color {
        r: byte(r),
        g: byte(g),
        b: byte(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots() -> Vec<(String, Color)> {
        vec![
            ("dk1".into(), Color { r: 0, g: 0, b: 0 }),
            ("lt1".into(), Color::WHITE),
            (
                "accent1".into(),
                Color {
                    r: 0x44,
                    g: 0x72,
                    b: 0xC4,
                },
            ),
        ]
    }

    #[test]
    fn slots_and_mapping() {
        let r = |n: &str| {
            ThemeColorRef {
                name: n.into(),
                ..ThemeColorRef::default()
            }
            .resolve(&slots())
        };
        assert_eq!(r("accent1"), Color::from_hex("4472C4"));
        assert_eq!(r("text1"), Some(Color::BLACK));
        assert_eq!(r("background1"), Some(Color::WHITE));
        assert_eq!(r("accent2"), None);
        assert_eq!(r("none"), None);
    }

    #[test]
    fn tint_and_shade_on_luminance() {
        // Black with a half tint: L = 0·0.5 + 0.5 → mid grey.
        let c = ThemeColorRef {
            name: "text1".into(),
            tint: Some(0x80),
            shade: None,
        };
        assert_eq!(c.resolve(&slots()), Color::from_hex("7F7F7F"));
        // White shaded to 0xBF (75 %): L = 0.749 → light grey.
        let c = ThemeColorRef {
            name: "background1".into(),
            tint: None,
            shade: Some(0xBF),
        };
        assert_eq!(c.resolve(&slots()), Color::from_hex("BFBFBF"));
        // accent1 shaded keeps its hue, gets darker.
        let c = ThemeColorRef {
            name: "accent1".into(),
            tint: None,
            shade: Some(0x80),
        }
        .resolve(&slots())
        .unwrap();
        assert!(c.b > c.r && u32::from(c.b) < 0xC4);
    }

    #[test]
    fn colours_with_a_theme_reference_as_text() {
        for s in [
            "D9E2F3@accent1+33",
            "BFBFBF@background1-BF",
            "4472C4@accent1",
            "4472C4",
        ] {
            let c = ColorSpec::parse(s).unwrap();
            assert_eq!(
                ColorSpec::text(Some(c.color), c.theme.as_ref()).as_deref(),
                Some(s)
            );
            if let Some(t) = &c.theme {
                assert_eq!(t.resolve(&slots()), Some(c.color), "{s}");
            }
        }
        assert_eq!(ColorSpec::parse("4472C4@other+33").unwrap().theme, None);
        assert_eq!(ColorSpec::parse("auto"), None);
        assert_eq!(ColorSpec::split(None), (None, None));
        // The colours stored by the reference word processor for accent 1 `4472C4`.
        for (t, hex) in [
            ("accent1+66", "B4C6E7"),
            ("accent1+99", "8EAADB"),
            ("accent1-BF", "2F5496"),
            ("accent1-80", "1F3864"),
        ] {
            let c = ThemeColorRef::parse(t).unwrap().resolve(&slots());
            assert_eq!(c, Color::from_hex(hex), "{t}");
        }
    }

    #[test]
    fn a_colour_scheme_mapping_swaps_text_and_background() {
        let map = scheme_map(
            [
                ("bg1", "dark1"),
                ("t1", "light1"),
                ("bg2", "light2"),
                ("x", "dark1"),
                ("t2", "?"),
            ]
            .into_iter(),
        );
        assert_eq!(
            map,
            [
                ("background1".to_owned(), "dark1".to_owned()),
                ("text1".to_owned(), "light1".to_owned())
            ]
        );
        let text = ThemeColorRef {
            name: "text1".into(),
            ..ThemeColorRef::default()
        };
        let white = ThemeColorRef {
            name: "light1".into(),
            ..ThemeColorRef::default()
        };
        assert_eq!(text.resolve_mapped(&slots(), &map), white.resolve(&slots()));
        assert_ne!(text.resolve(&slots()), white.resolve(&slots()));
    }
}
