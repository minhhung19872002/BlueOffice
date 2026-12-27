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

/// Colour variants offered by BlueSlide.
// `0xRRGGBB` reads best without digit separators.
#[allow(clippy::unreadable_literal)]
pub const COLOR_SETS: &[ColorSet] = &[
    ColorSet {
        id: "harbor",
        name: "BlueOffice Harbor",
        c: [
            0x000000, 0xFFFFFF, 0x14324F, 0xE8EEF4, 0x1B6CA8, 0x2BA3C4, 0xF2A541, 0x5C946E,
            0x8E6C8A, 0xD9534F, 0x1B6CA8, 0x6F5A8C,
        ],
    },
    ColorSet {
        id: "lotus",
        name: "BlueOffice Lotus",
        c: [
            0x000000, 0xFFFFFF, 0x4A2040, 0xF7EEF3, 0xC2185B, 0xF48FB1, 0x7CB342, 0xFFB300,
            0x5C6BC0, 0x8D6E63, 0xAD1457, 0x6A1B9A,
        ],
    },
    ColorSet {
        id: "bamboo",
        name: "BlueOffice Bamboo",
        c: [
            0x000000, 0xFFFFFF, 0x1E3B2A, 0xEEF4EC, 0x2E7D32, 0x9CCC65, 0x00897B, 0xFBC02D,
            0x6D4C41, 0x558B2F, 0x00695C, 0x4E342E,
        ],
    },
    ColorSet {
        id: "ember",
        name: "BlueOffice Ember",
        c: [
            0x000000, 0xFFFFFF, 0x3E2723, 0xFBEFE6, 0xD84315, 0xFF8F00, 0x6D4C41, 0xC62828,
            0x8D6E63, 0xFFCA28, 0xBF360C, 0x795548,
        ],
    },
    ColorSet {
        id: "slate",
        name: "BlueOffice Slate",
        c: [
            0x000000, 0xFFFFFF, 0x263238, 0xECEFF1, 0x455A64, 0x78909C, 0x26A69A, 0xEF6C00,
            0x5E35B1, 0x9E9D24, 0x0277BD, 0x5E35B1,
        ],
    },
    ColorSet {
        id: "tide",
        name: "BlueOffice Tide",
        c: [
            0x000000, 0xFFFFFF, 0x0B3C49, 0xE6F3F5, 0x0E7C86, 0x32A7B5, 0x7BC8A4, 0xF4B942,
            0x3D5A80, 0xE76F51, 0x0E7C86, 0x6B5B95,
        ],
    },
    ColorSet {
        id: "lantern",
        name: "BlueOffice Lantern",
        c: [
            0x000000, 0xFFFFFF, 0x4A1C1C, 0xFDF3E3, 0xB3261E, 0xE08E1B, 0xF2C14E, 0x7A8450,
            0x9C4A2F, 0x5B3A5E, 0xB3261E, 0x7B4B94,
        ],
    },
    ColorSet {
        id: "granite",
        name: "BlueOffice Granite",
        c: [
            0x000000, 0xFFFFFF, 0x2B2F36, 0xEDEFF2, 0x3F5E8C, 0x8A9BB0, 0xB0894F, 0x5E7F73,
            0x7B5E7B, 0xA34A4A, 0x2F5FA8, 0x6E5494,
        ],
    },
    ColorSet {
        id: "meadow",
        name: "BlueOffice Meadow",
        c: [
            0x000000, 0xFFFFFF, 0x234E2C, 0xF3F7E9, 0x5B8C2A, 0xA3B84C, 0x2F8F83, 0xE3B23C,
            0xC8693D, 0x6A7FB2, 0x2B7A4B, 0x6D5A8D,
        ],
    },
    ColorSet {
        id: "saffron",
        name: "BlueOffice Saffron",
        c: [
            0x000000, 0xFFFFFF, 0x4B3207, 0xFFF6DD, 0xD68A00, 0xF2B632, 0xA6611A, 0x6B8E4E,
            0x3E7CB1, 0xB5483A, 0xA65E00, 0x7A5C99,
        ],
    },
    ColorSet {
        id: "orchid",
        name: "BlueOffice Orchid",
        c: [
            0x000000, 0xFFFFFF, 0x3A2352, 0xF4EEF9, 0x7B3FA0, 0xB07CC6, 0xD65A9A, 0x4C8BB5,
            0x5FA37A, 0xE0A03B, 0x6A2C91, 0xA0457A,
        ],
    },
    ColorSet {
        id: "coral",
        name: "BlueOffice Coral",
        c: [
            0x000000, 0xFFFFFF, 0x5A2331, 0xFFF0EC, 0xE4572E, 0xF28F79, 0x2E8C9A, 0xF3C65F,
            0x7D5BA6, 0x5F9E6E, 0xC43D18, 0x7D4E8C,
        ],
    },
    ColorSet {
        id: "indigo",
        name: "BlueOffice Indigo",
        c: [
            0x000000, 0xFFFFFF, 0x1F2457, 0xECEEFA, 0x3843A8, 0x6F7BDB, 0x2A9DB5, 0xE39A3B,
            0xB1497B, 0x5A9C5E, 0x3843A8, 0x7A3E9D,
        ],
    },
    ColorSet {
        id: "terracotta",
        name: "BlueOffice Terracotta",
        c: [
            0x000000, 0xFFFFFF, 0x47281C, 0xF8EEE7, 0xB1532D, 0xD98E62, 0x7F8F55, 0x3F7F86,
            0xC9A13B, 0x7B4A57, 0x9A431F, 0x6C557F,
        ],
    },
    ColorSet {
        id: "frost",
        name: "BlueOffice Frost",
        c: [
            0x000000, 0xFFFFFF, 0x24435C, 0xEFF6FA, 0x4A90B8, 0x8FC1DA, 0x5FB3A8, 0xA7B8C4,
            0x7484C4, 0xD98C5F, 0x2C78A6, 0x6C6FB0,
        ],
    },
    ColorSet {
        id: "cacao",
        name: "BlueOffice Cacao",
        c: [
            0x000000, 0xFFFFFF, 0x33211A, 0xF5EFE8, 0x6F4530, 0xA47551, 0xC9A66B, 0x7C8B5A,
            0x4F7480, 0xA24A3C, 0x7F4A2B, 0x6A4C74,
        ],
    },
    ColorSet {
        id: "lagoon",
        name: "BlueOffice Lagoon",
        c: [
            0x000000, 0xFFFFFF, 0x073B4C, 0xE4F7F6, 0x118A8F, 0x3CC2B5, 0xF2C94C, 0xEF7F5B,
            0x2F6DB5, 0x8A63B8, 0x0B7A80, 0x7552A3,
        ],
    },
    ColorSet {
        id: "dusk",
        name: "BlueOffice Dusk",
        c: [
            0x000000, 0xFFFFFF, 0x2C2447, 0xF1EEF6, 0x5D4E9C, 0x9A86C9, 0xD9779A, 0xE6A15C,
            0x4B8FA6, 0x6D9E72, 0x5546A0, 0x9B4F86,
        ],
    },
    ColorSet {
        id: "citrus",
        name: "BlueOffice Citrus",
        c: [
            0x000000, 0xFFFFFF, 0x3B4A0F, 0xF9FBE7, 0x8AA612, 0xD3C321, 0xF29F2E, 0xE2622B,
            0x3E9C78, 0x3D7EA6, 0x647A00, 0x8B5A8F,
        ],
    },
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
