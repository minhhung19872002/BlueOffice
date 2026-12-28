//! The themes, colour sets and font sets of the Design tab (ECMA-376 Part 1, §20.1.6.9 theme,
//! §20.1.6.2 clrScheme, §20.1.4.1.18 fontScheme). Palettes, pairings and names are our own.

use super::build;
use bo_model::slide::Theme;

/// §20.1.6.2 clrScheme slots in schema order.
pub(super) const SLOTS: [&str; 12] = [
    "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
    "hlink", "folHlink",
];

/// A colour scheme: the twelve slots of [`SLOTS`].
pub struct ColorSet {
    /// Stable id (UI label key).
    pub id: &'static str,
    /// Scheme name written to the file.
    pub name: &'static str,
    /// `0xRRGGBB` per slot.
    pub c: [u32; 12],
}

/// A font scheme (Latin typefaces of headings and body text).
pub struct FontSet {
    /// Stable id.
    pub id: &'static str,
    /// Scheme name written to the file.
    pub name: &'static str,
    /// Heading typeface (`majorFont`).
    pub major: &'static str,
    /// Body typeface (`minorFont`).
    pub minor: &'static str,
}

/// The colours of theme `id` of [`bo_edit::design::THEMES`], the common table of all apps.
const fn own(id: &str) -> ColorSet {
    let all = bo_edit::design::THEMES;
    let mut i = 0;
    while !same(all[i].id, id) {
        i += 1;
    }
    let mut c = [0; 12];
    let mut k = 0;
    while k < 12 {
        c[k] = rgb(all[i].colors[k]);
        k += 1;
    }
    ColorSet {
        id: all[i].id,
        name: all[i].name,
        c,
    }
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// `RRGGBB` in capitals as a number.
const fn rgb(hex: &str) -> u32 {
    let hex = hex.as_bytes();
    let mut v = 0;
    let mut i = 0;
    while i < hex.len() {
        let digit = if hex[i] <= b'9' {
            hex[i] - b'0'
        } else {
            hex[i] - b'A' + 10
        };
        v = v * 16 + digit as u32;
        i += 1;
    }
    v
}

/// Colour variants offered by BlueSlide.
// `0xRRGGBB` reads best without digit separators.
#[allow(clippy::unreadable_literal)]
pub const COLOR_SETS: &[ColorSet] = &[
    own("harbor"),
    own("lotus"),
    own("bamboo"),
    own("ember"),
    own("slate"),
    own("tide"),
    own("lantern"),
    own("granite"),
    own("meadow"),
    own("saffron"),
    own("orchid"),
    own("coral"),
    own("indigo"),
    own("terracotta"),
    own("frost"),
    own("cacao"),
    own("lagoon"),
    own("dusk"),
    own("citrus"),
    own("ocean"),
    own("sunset"),
    ColorSet {
        id: "mono",
        name: "BlueOffice Mono",
        c: [
            0x000000, 0xFFFFFF, 0x212121, 0xEEEEEE, 0x424242, 0x616161, 0x757575, 0x9E9E9E,
            0xBDBDBD, 0x303030, 0x424242, 0x757575,
        ],
    },
    // The colours of a new presentation (`bo_pptx::build`), to come back to them.
    ColorSet {
        id: "blueslide",
        name: STANDARD,
        c: [
            0x000000, 0xFFFFFF, 0x1F3864, 0xE7E6E6, 0x4472C4, 0xED7D31, 0xA5A5A5, 0xFFC000,
            0x5B9BD5, 0x70AD47, 0x0563C1, 0x954F72,
        ],
    },
];

/// The theme of a new presentation (`bo_pptx::build`): not in [`THEMES`], its variants are.
pub const STANDARD: &str = "BlueSlide";

/// Variants of [`STANDARD`], as [`ThemeDef::variants`].
pub const STANDARD_VARIANTS: [(&str, &str); 4] = [
    ("light", "blueslide"),
    ("tint", "lagoon"),
    ("deep", "blueslide"),
    ("dark", "orchid"),
];

/// Font variants (bundled typefaces, ADR-0003).
pub const FONT_SETS: &[FontSet] = &[
    FontSet {
        id: "carlito",
        name: "BlueOffice Carlito",
        major: "Carlito",
        minor: "Carlito",
    },
    FontSet {
        id: "caladea",
        name: "BlueOffice Caladea",
        major: "Caladea",
        minor: "Carlito",
    },
    FontSet {
        id: "liberation",
        name: "BlueOffice Liberation",
        major: "Liberation Sans",
        minor: "Liberation Sans",
    },
    FontSet {
        id: "tinos",
        name: "BlueOffice Tinos",
        major: "Tinos",
        minor: "Liberation Sans",
    },
    FontSet {
        id: "carlitoCaladea",
        name: "BlueOffice Carlito Caladea",
        major: "Carlito",
        minor: "Caladea",
    },
    FontSet {
        id: "caladeaPair",
        name: "BlueOffice Caladea Pair",
        major: "Caladea",
        minor: "Caladea",
    },
    FontSet {
        id: "tinosPair",
        name: "BlueOffice Tinos Pair",
        major: "Tinos",
        minor: "Tinos",
    },
    FontSet {
        id: "liberationTinos",
        name: "BlueOffice Liberation Tinos",
        major: "Liberation Sans",
        minor: "Tinos",
    },
    FontSet {
        id: "tinosCarlito",
        name: "BlueOffice Tinos Carlito",
        major: "Tinos",
        minor: "Carlito",
    },
    FontSet {
        id: "caladeaLiberation",
        name: "BlueOffice Caladea Liberation",
        major: "Caladea",
        minor: "Liberation Sans",
    },
];

/// A BlueOffice theme: a colour and a font scheme; `theme_look` has its background and shapes.
pub struct ThemeDef {
    /// Stable id.
    pub id: &'static str,
    /// Theme name written to the file.
    pub name: &'static str,
    /// [`COLOR_SETS`] id.
    pub colors: &'static str,
    /// [`FONT_SETS`] id.
    pub fonts: &'static str,
    /// Its variants: a ground ([`super::master`] `GROUNDS`) and a [`COLOR_SETS`] id each.
    pub variants: [(&'static str, &'static str); 4],
}

/// Themes offered on the Design tab.
pub const THEMES: &[ThemeDef] = &[
    ThemeDef {
        id: "harbor",
        name: "BlueOffice Harbor",
        colors: "harbor",
        fonts: "carlito",
        variants: [
            ("light", "harbor"),
            ("tint", "tide"),
            ("deep", "harbor"),
            ("dark", "indigo"),
        ],
    },
    ThemeDef {
        id: "lotus",
        name: "BlueOffice Lotus",
        colors: "lotus",
        fonts: "caladea",
        variants: [
            ("light", "lotus"),
            ("tint", "orchid"),
            ("deep", "lotus"),
            ("dark", "dusk"),
        ],
    },
    ThemeDef {
        id: "bamboo",
        name: "BlueOffice Bamboo",
        colors: "bamboo",
        fonts: "liberation",
        variants: [
            ("light", "bamboo"),
            ("tint", "meadow"),
            ("deep", "bamboo"),
            ("dark", "citrus"),
        ],
    },
    ThemeDef {
        id: "ember",
        name: "BlueOffice Ember",
        colors: "ember",
        fonts: "tinos",
        variants: [
            ("light", "ember"),
            ("tint", "saffron"),
            ("deep", "ember"),
            ("dark", "terracotta"),
        ],
    },
    ThemeDef {
        id: "slate",
        name: "BlueOffice Slate",
        colors: "slate",
        fonts: "liberation",
        variants: [
            ("light", "slate"),
            ("tint", "frost"),
            ("deep", "slate"),
            ("dark", "granite"),
        ],
    },
    ThemeDef {
        id: "tide",
        name: "BlueOffice Tide",
        colors: "tide",
        fonts: "carlito",
        variants: [
            ("light", "tide"),
            ("tint", "lagoon"),
            ("deep", "tide"),
            ("dark", "harbor"),
        ],
    },
    ThemeDef {
        id: "lantern",
        name: "BlueOffice Lantern",
        colors: "lantern",
        fonts: "caladeaPair",
        variants: [
            ("light", "lantern"),
            ("tint", "coral"),
            ("deep", "lantern"),
            ("dark", "cacao"),
        ],
    },
    ThemeDef {
        id: "granite",
        name: "BlueOffice Granite",
        colors: "granite",
        fonts: "tinosCarlito",
        variants: [
            ("light", "granite"),
            ("tint", "mono"),
            ("deep", "granite"),
            ("dark", "slate"),
        ],
    },
    ThemeDef {
        id: "meadow",
        name: "BlueOffice Meadow",
        colors: "meadow",
        fonts: "carlitoCaladea",
        variants: [
            ("light", "meadow"),
            ("tint", "bamboo"),
            ("deep", "meadow"),
            ("dark", "tide"),
        ],
    },
    ThemeDef {
        id: "ocean",
        name: "BlueOffice Ocean",
        colors: "ocean",
        fonts: "caladea",
        variants: [
            ("light", "ocean"),
            ("tint", "frost"),
            ("deep", "ocean"),
            ("dark", "lagoon"),
        ],
    },
    ThemeDef {
        id: "sunset",
        name: "BlueOffice Sunset",
        colors: "sunset",
        fonts: "liberationTinos",
        variants: [
            ("light", "sunset"),
            ("tint", "coral"),
            ("deep", "sunset"),
            ("dark", "dusk"),
        ],
    },
];

/// Theme part markup (§20.1.6.9 theme) of a built-in theme.
fn theme_xml(name: &str, c: &ColorSet, f: &FontSet) -> String {
    let mut clr = String::new();
    for (slot, v) in SLOTS.iter().zip(c.c) {
        clr.push_str(&format!(
            r#"<a:{slot}><a:srgbClr val="{v:06X}"/></a:{slot}>"#
        ));
    }
    let ln = |w: u32| {
        format!(
            r#"<a:ln w="{w}" cap="flat" cmpd="sng" algn="ctr"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill><a:prstDash val="solid"/><a:miter lim="800000"/></a:ln>"#
        )
    };
    let font = |tag: &str, face: &str| {
        format!(
            r#"<a:{tag}><a:latin typeface="{face}"/><a:ea typeface=""/><a:cs typeface=""/></a:{tag}>"#
        )
    };
    format!(
        concat!(
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{name}">"#,
            r#"<a:themeElements><a:clrScheme name="{cn}">{clr}</a:clrScheme>"#,
            r#"<a:fontScheme name="{fname}">{major}{minor}</a:fontScheme>"#,
            r#"<a:fmtScheme name="{name}"><a:fillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
            r#"<a:solidFill><a:schemeClr val="phClr"><a:tint val="50000"/></a:schemeClr></a:solidFill>"#,
            r#"<a:solidFill><a:schemeClr val="phClr"><a:shade val="80000"/></a:schemeClr></a:solidFill></a:fillStyleLst>"#,
            r#"<a:lnStyleLst>{l1}{l2}{l3}</a:lnStyleLst>"#,
            r#"<a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst>"#,
            r#"<a:bgFillStyleLst><a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#,
            r#"<a:solidFill><a:schemeClr val="phClr"><a:tint val="95000"/></a:schemeClr></a:solidFill>"#,
            r#"<a:solidFill><a:schemeClr val="phClr"><a:tint val="93000"/></a:schemeClr></a:solidFill></a:bgFillStyleLst></a:fmtScheme>"#,
            r#"</a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#
        ),
        name = build::esc(name),
        cn = build::esc(c.name),
        clr = clr,
        fname = build::esc(f.name),
        major = font("majorFont", f.major),
        minor = font("minorFont", f.minor),
        l1 = ln(6350),
        l2 = ln(12700),
        l3 = ln(19050),
    )
}

/// A built-in theme as a model theme.
pub fn builtin_theme(id: &str) -> Option<Theme> {
    let d = THEMES.iter().find(|t| t.id == id)?;
    let c = COLOR_SETS.iter().find(|c| c.id == d.colors)?;
    let f = FONT_SETS.iter().find(|f| f.id == d.fonts)?;
    bo_drawingml::theme::parse_theme(theme_xml(d.name, c, f).as_bytes(), "/ppt/theme/theme1.xml")
        .ok()
}
