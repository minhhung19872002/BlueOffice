//! Design tab: page colour (ECMA-376 Part 1, §17.2.1 background with §17.15.1.32
//! displayBackgroundShape), page borders (§17.6.10 pgBorders), watermarks (a VML
//! text-path or picture shape behind the text in the headers, Part 4 §19.1),
//! document themes (DrawingML §20.1.6.9 theme with BlueOffice's own palettes and
//! font pairs) and paragraph-spacing style sets. Every change is one undo step.

use crate::{EditError, Op, Result, Session, SetupScope, Tx};
use bo_model::theme_color::{ColorSpec, ThemeColorRef};
use bo_model::{
    Anchor, Block, Border, Color, DocDesign, Emu, HalfPoints, Image, LineSpacing, PageBorder,
    PageBorderDisplay, PageBorders, ParaProps, Paragraph, Run, RunContent, RunProps, Section,
    Shape, ShapeArt, Style, StyleKind, StyleSheet, TextPath, ThemeFonts, Twips, Wrap,
};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::sync::Arc;

/// Page borders sent by hosts: one line or art style on the chosen edges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageBordersSpec {
    /// §17.18.2 `ST_Border` value: a line style (`single`, `double`, `dotted`, …)
    /// or an art border (`basicBlackDots`, …).
    pub style: String,
    /// Width: eighths of a point for line styles, points (1–31) for art borders.
    pub size: u32,
    /// `RRGGBB`; absent = automatic.
    #[serde(default)]
    pub color: Option<String>,
    /// Distance from the text or the page edge, in points (0–31).
    #[serde(default)]
    pub space: u32,
    /// The distance of each edge (top, left, bottom, right) when they are not all `space`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spaces: Option<[u32; 4]>,
    /// Edges drawn: top, left, bottom, right (default all four).
    #[serde(default = "all_sides")]
    pub sides: [bool; 4],
    /// Measure `space` from the page edge (§17.18.64 `page`) instead of the text.
    #[serde(default)]
    pub offset_from_page: bool,
    /// Pages showing the borders.
    #[serde(default)]
    pub display: PageBorderDisplay,
    /// Draw behind the text (§17.18.65 `back`).
    #[serde(default)]
    pub behind: bool,
    /// Shadow on the edges (`w:shadow`).
    #[serde(default)]
    pub shadow: bool,
    /// Borders measured from the text go around the header (document setting, absent
    /// §17.15.1.18 bordersDoNotSurroundHeader); `None` keeps the setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surround_header: Option<bool>,
    /// The same for the footer (§17.15.1.19 bordersDoNotSurroundFooter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surround_footer: Option<bool>,
}

fn all_sides() -> [bool; 4] {
    [true; 4]
}

impl PageBordersSpec {
    /// The model page borders (spacing clamped to the schema's 0–31 points).
    pub fn to_model(&self) -> PageBorders {
        let (color, theme) = ColorSpec::split(self.color.as_deref());
        let line = Border {
            style: self.style.clone(),
            size: self
                .size
                .clamp(1, if is_art(&self.style) { 31 } else { 96 }),
            color,
            theme,
            space: self.space.min(31),
            shadow: false,
            frame: false,
        };
        let edge = |i: usize| {
            self.sides[i].then(|| PageBorder {
                line: Border {
                    space: self.spaces.map_or(self.space, |s| s[i]).min(31),
                    ..line.clone()
                },
                shadow: self.shadow,
                frame: false,
            })
        };
        PageBorders {
            top: edge(0),
            left: edge(1),
            bottom: edge(2),
            right: edge(3),
            offset_from_page: self.offset_from_page,
            display: self.display,
            behind: self.behind,
        }
    }
}

fn is_art(style: &str) -> bool {
    Border {
        style: style.to_owned(),
        size: 1,
        color: None,
        theme: None,
        space: 0,
        shadow: false,
        frame: false,
    }
    .is_art()
}

/// A watermark ready to insert: what it draws and its box (sized by the host from
/// font metrics or the picture's pixel size).
#[derive(Debug, Clone, PartialEq)]
pub struct Watermark {
    /// Text path, or picture with washout.
    pub art: ShapeArt,
    /// Fill of the text (ignored for pictures).
    pub fill: Option<Color>,
    /// Box width.
    pub width: Emu,
    /// Box height.
    pub height: Emu,
    /// Rotation in 60 000ths of a degree (315° = diagonal rising to the right).
    pub rotation: i32,
    /// New picture bytes to add as a media part (part name, bytes).
    pub media: Option<(String, Arc<Vec<u8>>)>,
}

/// Watermark found in the document (for the Design tab).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatermarkInfo {
    /// Text of a text watermark.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Font of a text watermark.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    /// `RRGGBB` fill of a text watermark.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A picture watermark.
    pub picture: bool,
    /// The picture is washed out.
    pub washout: bool,
    /// Opacity below 1 (semi-transparent text).
    pub semitransparent: bool,
    /// Rotated (diagonal) rather than horizontal.
    pub diagonal: bool,
}

/// A BlueOffice document theme: palette and font pair of its own design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeDef {
    /// Id used by hosts.
    pub id: &'static str,
    /// Name written in the theme part (`a:theme/@name`).
    pub name: &'static str,
    /// dk1, lt1, dk2, lt2, accent1–6, hlink, folHlink (`RRGGBB`).
    pub colors: [&'static str; 12],
    /// Heading (major) typeface.
    pub major: &'static str,
    /// Body (minor) typeface.
    pub minor: &'static str,
}

/// The BlueOffice themes (own names, palettes and font pairs).
pub const THEMES: &[ThemeDef] = &[
    ThemeDef {
        id: "ocean",
        name: "BlueOffice Ocean",
        colors: [
            "000000", "FFFFFF", "1B3A5C", "E7EEF5", "1F6FB2", "2BA3A0", "F2A541", "D9534F",
            "6C5CA8", "7A8B99", "1F6FB2", "6C5CA8",
        ],
        major: "Cambria",
        minor: "Calibri",
    },
    ThemeDef {
        id: "bamboo",
        name: "BlueOffice Bamboo",
        colors: [
            "000000", "FFFFFF", "23412B", "EEF3E8", "3C7D3A", "8DB03F", "C9A227", "7B5E3B",
            "2F7F79", "A04E3A", "2F7F79", "7B5E3B",
        ],
        major: "Times New Roman",
        minor: "Times New Roman",
    },
    ThemeDef {
        id: "sunset",
        name: "BlueOffice Sunset",
        colors: [
            "000000", "FFFFFF", "4A2B2B", "FBF0E6", "D9603B", "F2994A", "E0B33A", "A23B5C",
            "6E4B8B", "3B7EA1", "3B7EA1", "6E4B8B",
        ],
        major: "Arial",
        minor: "Arial",
    },
    ThemeDef {
        id: "slate",
        name: "BlueOffice Slate",
        colors: [
            "000000", "FFFFFF", "2F3A44", "ECEFF1", "4F6D7A", "9AA5AE", "C5A880", "6B8F71",
            "A86B6B", "56748F", "4F6D7A", "A86B6B",
        ],
        major: "Calibri",
        minor: "Calibri",
    },
    // The names and palettes below are those of BlueSlide (`slide_edit::theme_library`).
    ThemeDef {
        id: "harbor",
        name: "BlueOffice Harbor",
        colors: [
            "000000", "FFFFFF", "14324F", "E8EEF4", "1B6CA8", "2BA3C4", "F2A541", "5C946E",
            "8E6C8A", "D9534F", "1B6CA8", "6F5A8C",
        ],
        major: "Georgia",
        minor: "Verdana",
    },
    ThemeDef {
        id: "lotus",
        name: "BlueOffice Lotus",
        colors: [
            "000000", "FFFFFF", "4A2040", "F7EEF3", "C2185B", "F48FB1", "7CB342", "FFB300",
            "5C6BC0", "8D6E63", "AD1457", "6A1B9A",
        ],
        major: "Constantia",
        minor: "Corbel",
    },
    ThemeDef {
        id: "ember",
        name: "BlueOffice Ember",
        colors: [
            "000000", "FFFFFF", "3E2723", "FBEFE6", "D84315", "FF8F00", "6D4C41", "C62828",
            "8D6E63", "FFCA28", "BF360C", "795548",
        ],
        major: "Trebuchet MS",
        minor: "Trebuchet MS",
    },
    ThemeDef {
        id: "tide",
        name: "BlueOffice Tide",
        colors: [
            "000000", "FFFFFF", "0B3C49", "E6F3F5", "0E7C86", "32A7B5", "7BC8A4", "F4B942",
            "3D5A80", "E76F51", "0E7C86", "6B5B95",
        ],
        major: "Segoe UI",
        minor: "Segoe UI",
    },
    ThemeDef {
        id: "lantern",
        name: "BlueOffice Lantern",
        colors: [
            "000000", "FFFFFF", "4A1C1C", "FDF3E3", "B3261E", "E08E1B", "F2C14E", "7A8450",
            "9C4A2F", "5B3A5E", "B3261E", "7B4B94",
        ],
        major: "Palatino Linotype",
        minor: "Segoe UI",
    },
    ThemeDef {
        id: "granite",
        name: "BlueOffice Granite",
        colors: [
            "000000", "FFFFFF", "2B2F36", "EDEFF2", "3F5E8C", "8A9BB0", "B0894F", "5E7F73",
            "7B5E7B", "A34A4A", "2F5FA8", "6E5494",
        ],
        major: "Bahnschrift",
        minor: "Segoe UI",
    },
    ThemeDef {
        id: "meadow",
        name: "BlueOffice Meadow",
        colors: [
            "000000", "FFFFFF", "234E2C", "F3F7E9", "5B8C2A", "A3B84C", "2F8F83", "E3B23C",
            "C8693D", "6A7FB2", "2B7A4B", "6D5A8D",
        ],
        major: "Cambria",
        minor: "Cambria",
    },
    ThemeDef {
        id: "saffron",
        name: "BlueOffice Saffron",
        colors: [
            "000000", "FFFFFF", "4B3207", "FFF6DD", "D68A00", "F2B632", "A6611A", "6B8E4E",
            "3E7CB1", "B5483A", "A65E00", "7A5C99",
        ],
        major: "Candara",
        minor: "Constantia",
    },
    ThemeDef {
        id: "orchid",
        name: "BlueOffice Orchid",
        colors: [
            "000000", "FFFFFF", "3A2352", "F4EEF9", "7B3FA0", "B07CC6", "D65A9A", "4C8BB5",
            "5FA37A", "E0A03B", "6A2C91", "A0457A",
        ],
        major: "Candara",
        minor: "Candara",
    },
    ThemeDef {
        id: "coral",
        name: "BlueOffice Coral",
        colors: [
            "000000", "FFFFFF", "5A2331", "FFF0EC", "E4572E", "F28F79", "2E8C9A", "F3C65F",
            "7D5BA6", "5F9E6E", "C43D18", "7D4E8C",
        ],
        major: "Verdana",
        minor: "Verdana",
    },
    ThemeDef {
        id: "indigo",
        name: "BlueOffice Indigo",
        colors: [
            "000000", "FFFFFF", "1F2457", "ECEEFA", "3843A8", "6F7BDB", "2A9DB5", "E39A3B",
            "B1497B", "5A9C5E", "3843A8", "7A3E9D",
        ],
        major: "Tahoma",
        minor: "Tahoma",
    },
    ThemeDef {
        id: "terracotta",
        name: "BlueOffice Terracotta",
        colors: [
            "000000", "FFFFFF", "47281C", "F8EEE7", "B1532D", "D98E62", "7F8F55", "3F7F86",
            "C9A13B", "7B4A57", "9A431F", "6C557F",
        ],
        major: "Georgia",
        minor: "Georgia",
    },
    ThemeDef {
        id: "frost",
        name: "BlueOffice Frost",
        colors: [
            "000000", "FFFFFF", "24435C", "EFF6FA", "4A90B8", "8FC1DA", "5FB3A8", "A7B8C4",
            "7484C4", "D98C5F", "2C78A6", "6C6FB0",
        ],
        major: "Corbel",
        minor: "Corbel",
    },
    ThemeDef {
        id: "cacao",
        name: "BlueOffice Cacao",
        colors: [
            "000000", "FFFFFF", "33211A", "F5EFE8", "6F4530", "A47551", "C9A66B", "7C8B5A",
            "4F7480", "A24A3C", "7F4A2B", "6A4C74",
        ],
        major: "Palatino Linotype",
        minor: "Palatino Linotype",
    },
    ThemeDef {
        id: "lagoon",
        name: "BlueOffice Lagoon",
        colors: [
            "000000", "FFFFFF", "073B4C", "E4F7F6", "118A8F", "3CC2B5", "F2C94C", "EF7F5B",
            "2F6DB5", "8A63B8", "0B7A80", "7552A3",
        ],
        major: "Segoe UI",
        minor: "Calibri",
    },
    ThemeDef {
        id: "dusk",
        name: "BlueOffice Dusk",
        colors: [
            "000000", "FFFFFF", "2C2447", "F1EEF6", "5D4E9C", "9A86C9", "D9779A", "E6A15C",
            "4B8FA6", "6D9E72", "5546A0", "9B4F86",
        ],
        major: "Constantia",
        minor: "Calibri",
    },
    ThemeDef {
        id: "citrus",
        name: "BlueOffice Citrus",
        colors: [
            "000000", "FFFFFF", "3B4A0F", "F9FBE7", "8AA612", "D3C321", "F29F2E", "E2622B",
            "3E9C78", "3D7EA6", "647A00", "8B5A8F",
        ],
        major: "Trebuchet MS",
        minor: "Arial",
    },
];

/// A paragraph-spacing style set: Normal's space after and line spacing, and the
/// space before Heading 1 (twips; line in 240ths).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyleSetDef {
    /// Id used by hosts.
    pub id: &'static str,
    /// Space after a Normal paragraph (twips).
    pub after: i32,
    /// Line spacing of Normal (240ths of a line).
    pub line: u32,
    /// Space before Heading 1 (twips).
    pub heading_before: i32,
}

/// The BlueOffice style sets, from tight to loose.
pub const STYLE_SETS: &[StyleSetDef] = &[
    StyleSetDef {
        id: "compact",
        after: 0,
        line: 240,
        heading_before: 240,
    },
    StyleSetDef {
        id: "snug",
        after: 60,
        line: 252,
        heading_before: 300,
    },
    StyleSetDef {
        id: "balanced",
        after: 120,
        line: 276,
        heading_before: 360,
    },
    StyleSetDef {
        id: "roomy",
        after: 180,
        line: 312,
        heading_before: 420,
    },
    StyleSetDef {
        id: "airy",
        after: 200,
        line: 360,
        heading_before: 480,
    },
    StyleSetDef {
        id: "double",
        after: 240,
        line: 480,
        heading_before: 480,
    },
];

/// The colour scheme slots of BlueOffice theme `t` (§20.1.6.2 clrScheme), which
/// resolve the theme colours of runs (§17.3.2.6).
fn theme_colors(t: &ThemeDef) -> Vec<(String, Color)> {
    const NAMES: [&str; 12] = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    NAMES
        .iter()
        .zip(t.colors)
        .filter_map(|(n, c)| Some(((*n).to_owned(), Color::from_hex(c)?)))
        .collect()
}

/// Theme colour `name` (`accent1`, with `+TT` / `-SS`, see [`ColorSpec`]) in the document's theme.
pub(crate) fn accent_color(doc: &bo_model::Document, name: &str) -> ColorSpec {
    let theme = ThemeColorRef::parse(name);
    let color = theme
        .as_ref()
        .and_then(|r| r.resolve_mapped(&doc.theme_slots(), &doc.design.color_map));
    ColorSpec {
        color: color.unwrap_or(Color::BLACK),
        theme,
    }
}

/// The ten colours the colour pickers build their theme part from, by `ST_ThemeColor` value
/// (§17.18.97), in the document's theme and colour mapping.
#[must_use]
pub fn picker_colors(doc: &bo_model::Document) -> Vec<(String, String)> {
    const NAMES: [&str; 10] = [
        "background1",
        "text1",
        "background2",
        "text2",
        "accent1",
        "accent2",
        "accent3",
        "accent4",
        "accent5",
        "accent6",
    ];
    let slots = doc.theme_slots();
    NAMES
        .iter()
        .filter_map(|name| {
            let r = ThemeColorRef {
                name: (*name).to_owned(),
                ..ThemeColorRef::default()
            };
            let c = r.resolve_mapped(&slots, &doc.design.color_map)?;
            Some(((*name).to_owned(), c.to_hex()))
        })
        .collect()
}

/// Theme part (DrawingML §20.1.6.9 theme: §20.1.4.1.9 clrScheme, §20.1.4.1.18
/// fontScheme, §20.1.4.1.14 fmtScheme) of a BlueOffice theme.
pub fn theme_xml(t: &ThemeDef) -> String {
    const NAMES: [&str; 12] = [
        "dk1", "lt1", "dk2", "lt2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    let mut clr = String::new();
    for (n, c) in NAMES.iter().zip(t.colors) {
        // §20.1.2.3.32 srgbClr for every slot (dk1/lt1 included).
        let _ = write!(clr, "<a:{n}><a:srgbClr val=\"{c}\"/></a:{n}>");
    }
    let font = |tag: &str, face: &str| {
        format!("<a:{tag}><a:latin typeface=\"{face}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:{tag}>")
    };
    // §20.1.4.1.14 fmtScheme: three fill, line, effect and background fill styles.
    let fills = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let mut lines = String::new();
    for w in [6350, 12700, 19050] {
        let _ = write!(
            lines,
            "<a:ln w=\"{w}\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>"
        );
    }
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"{name}\"><a:themeElements><a:clrScheme name=\"{name}\">{clr}</a:clrScheme><a:fontScheme name=\"{name}\">{major}{minor}</a:fontScheme><a:fmtScheme name=\"{name}\"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        name = t.name,
        major = font("majorFont", t.major),
        minor = font("minorFont", t.minor),
    )
}

/// Heading-like paragraph styles recoloured by a theme (accent 1; the title in dk2).
const HEADINGS: &[&str] = &[
    "Title", "Subtitle", "Heading1", "Heading2", "Heading3", "Heading4", "Heading5", "Heading6",
    "Heading7", "Heading8", "Heading9",
];

/// The family a theme font (§17.18.96 ST_Theme) shows; a document without a font scheme
/// uses its body font.
pub fn theme_font(doc: &bo_model::Document, slot: &str) -> String {
    doc.theme_fonts
        .resolve(slot)
        .map(str::to_owned)
        .or_else(|| doc.style("Normal").and_then(|s| s.rpr.font.clone()))
        .or_else(|| doc.default_run.font.clone())
        .unwrap_or_else(|| "Times New Roman".to_owned())
}

fn set_theme_font(r: &mut RunProps, slot: &str) {
    r.font = None;
    r.font_h_ansi = None;
    r.theme_ascii = Some(slot.to_owned());
    r.theme_h_ansi = Some(slot.to_owned());
}

/// `sheet` with the fonts and colours of theme `t`: headings in the major font and
/// accent colour, Normal in the minor font.
fn themed_styles(sheet: &StyleSheet, t: &ThemeDef) -> StyleSheet {
    let mut out = sheet.clone();
    let accent = Color::from_hex(t.colors[4]);
    let dk2 = Color::from_hex(t.colors[2]);
    let linked: Vec<(String, Option<String>)> = out
        .styles
        .iter()
        .map(|s| (s.id.clone(), s.linked.clone()))
        .collect();
    let link_of = |id: &str| {
        linked
            .iter()
            .find(|(i, _)| i == id)
            .and_then(|(_, l)| l.clone())
    };
    for s in &mut out.styles {
        let heading = HEADINGS.contains(&s.id.as_str())
            || HEADINGS
                .iter()
                .any(|h| link_of(h).as_deref() == Some(s.id.as_str()));
        if heading && matches!(s.kind, StyleKind::Paragraph | StyleKind::Character) {
            set_theme_font(&mut s.rpr, "majorHAnsi");
            let title = s.id.starts_with("Title");
            s.rpr.color = if title { dk2 } else { accent };
            // §17.3.2.6 themeColor: the heading colour follows later theme changes.
            s.rpr.theme_color = Some(bo_model::ThemeColorRef {
                name: if title { "text2" } else { "accent1" }.to_owned(),
                ..Default::default()
            });
        } else if s.kind == StyleKind::Paragraph && s.is_default {
            set_theme_font(&mut s.rpr, "minorHAnsi");
        }
    }
    out
}

/// `sheet` with the spacing of style set `set` (Normal created when missing).
fn spaced_styles(sheet: &StyleSheet, set: &StyleSetDef) -> StyleSheet {
    let mut out = with_spacing(sheet, None, Some(set.after), Some(set.line));
    if let Some(h) = out.styles.iter_mut().find(|s| s.id == "Heading1") {
        h.ppr.space_before = Some(Twips(set.heading_before));
    }
    out
}

/// The default paragraph style with this spacing (§17.3.1.33; `None`: what the document
/// defaults say); one is made when there is none.
fn with_spacing(
    sheet: &StyleSheet,
    before: Option<i32>,
    after: Option<i32>,
    line: Option<u32>,
) -> StyleSheet {
    let mut out = sheet.clone();
    let found = out
        .styles
        .iter()
        .position(|s| s.kind == StyleKind::Paragraph && s.is_default);
    let normal = found.unwrap_or_else(|| {
        let mut n = Style::new("Normal", "Normal", StyleKind::Paragraph);
        n.is_default = true;
        out.styles.insert(0, n);
        0
    });
    let p = &mut out.styles[normal].ppr;
    p.space_before = before.map(Twips);
    p.space_after = after.map(Twips);
    p.line_spacing = line.map(LineSpacing::Auto);
    out
}

/// Look of a heading-like style in a document style set: size (half-points), bold, all
/// capitals (§17.3.2.5 caps), character spacing (twips, §17.3.2.35).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadLook {
    /// Font size in half-points.
    pub size: u32,
    /// Bold.
    pub bold: bool,
    /// All capitals.
    pub caps: bool,
    /// Character spacing in twips (0 = normal).
    pub spacing: i32,
}

/// A document style set (Design › Document Formatting gallery): the look of Title,
/// Heading 1 and Heading 2. Fonts and colours keep following the theme. Bluestar's own
/// sets and names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocStyleSetDef {
    /// Id used by hosts.
    pub id: &'static str,
    /// Title.
    pub title: HeadLook,
    /// Heading 1.
    pub heading1: HeadLook,
    /// Heading 2.
    pub heading2: HeadLook,
}

const fn look(size: u32, bold: bool, caps: bool, spacing: i32) -> HeadLook {
    HeadLook {
        size,
        bold,
        caps,
        spacing,
    }
}

/// The BlueOffice document style sets, in gallery order.
pub const DOC_STYLE_SETS: &[DocStyleSetDef] = &[
    DocStyleSetDef {
        id: "standard",
        title: look(56, false, false, 0),
        heading1: look(32, false, false, 0),
        heading2: look(26, false, false, 0),
    },
    DocStyleSetDef {
        id: "capital",
        title: look(52, false, true, 20),
        heading1: look(28, true, true, 10),
        heading2: look(24, true, false, 0),
    },
    DocStyleSetDef {
        id: "lotus",
        title: look(64, true, false, -10),
        heading1: look(30, true, false, 0),
        heading2: look(26, true, false, 0),
    },
    DocStyleSetDef {
        id: "river",
        title: look(48, false, false, 0),
        heading1: look(28, false, true, 20),
        heading2: look(24, false, true, 10),
    },
    DocStyleSetDef {
        id: "harbor",
        title: look(60, true, true, 0),
        heading1: look(32, true, false, 0),
        heading2: look(28, false, false, 0),
    },
    DocStyleSetDef {
        id: "quiet",
        title: look(44, false, false, 0),
        heading1: look(26, false, false, 0),
        heading2: look(24, false, false, 0),
    },
    DocStyleSetDef {
        id: "bold",
        title: look(72, true, false, 0),
        heading1: look(36, true, false, 0),
        heading2: look(28, true, false, 0),
    },
];

/// Id and name (§17.7.4.17) of the styles a document style set restyles, in the order of its looks.
const HEADS: [(&str, &str); 3] = [
    ("Title", "Title"),
    ("Heading1", "heading 1"),
    ("Heading2", "heading 2"),
];

/// How Title, Heading 1 and Heading 2 look in `sheet` now, inherited formatting included: what
/// "Save as a New Style Set" keeps.
#[must_use]
pub fn head_looks(sheet: &StyleSheet) -> [HeadLook; 3] {
    HEADS.map(|(id, _)| {
        let (_, r) = sheet.resolve_paragraph(id);
        HeadLook {
            // §17.3.2.38: 10 points when nothing gives a size.
            size: r.size.map_or(20, |s| s.0),
            bold: r.bold == Some(true),
            caps: r.caps == Some(true),
            spacing: r.spacing.map_or(0, |s| s.0),
        }
    })
}

/// `sheet` with the Title / Heading 1 / Heading 2 looks of document style set `set`
/// (missing styles are added, based on Normal, followed by Normal; §17.7.4.17).
fn styled_heads(sheet: &StyleSheet, heads: [HeadLook; 3]) -> StyleSheet {
    let mut out = sheet.clone();
    let normal = out
        .styles
        .iter()
        .find(|s| s.kind == StyleKind::Paragraph && s.is_default)
        .map(|s| s.id.clone());
    for ((id, name), l) in HEADS.into_iter().zip(heads) {
        let i = if let Some(i) = out.styles.iter().position(|s| s.id == id) {
            i
        } else {
            let mut st = Style::new(id, name, StyleKind::Paragraph);
            st.based_on.clone_from(&normal);
            st.next.clone_from(&normal);
            out.styles.push(st);
            out.styles.len() - 1
        };
        let s = &mut out.styles[i];
        s.rpr.size = Some(HalfPoints(l.size));
        s.rpr.bold = Some(l.bold);
        s.rpr.caps = Some(l.caps);
        s.rpr.spacing = (l.spacing != 0).then_some(Twips(l.spacing));
    }
    out
}

/// Is `img` a watermark shape?
///
/// The VML shapes say so by their id (read into [`ShapeArt::watermark`]); a DrawingML one
/// (§20.4.2.3 anchor) is a floating object behind the text named a watermark (§20.4.2.5 docPr
/// `name`), the only mark other word processors leave on it.
fn is_watermark(img: &Image) -> bool {
    let named = || {
        img.label
            .as_ref()
            .is_some_and(|l| l.name.to_ascii_lowercase().contains("watermark"))
    };
    img.shape
        .as_ref()
        .and_then(|s| s.art.as_ref())
        .is_some_and(|a| a.watermark)
        || (img.anchor.as_ref().is_some_and(|a| a.behind) && named())
}

/// `blocks` without watermark shapes (runs left empty are dropped); `None` when
/// there was none.
fn strip_watermarks(blocks: &[Block]) -> Option<Vec<Block>> {
    let mut out = blocks.to_vec();
    let mut found = false;
    for b in &mut out {
        if let Block::Paragraph(p) = b {
            p.runs = std::mem::take(&mut p.runs)
                .into_iter()
                .filter_map(|mut r| {
                    let before = r.content.len();
                    r.content
                        .retain(|c| !matches!(c, RunContent::Image(i) if is_watermark(i)));
                    if r.content.len() != before {
                        found = true;
                        // A run that held only the watermark goes too.
                        if r.content.is_empty() {
                            return None;
                        }
                    }
                    Some(r)
                })
                .collect();
        }
    }
    found.then_some(out)
}

/// The watermark shapes of `blocks`.
fn watermarks_in(blocks: &[Block]) -> impl Iterator<Item = &Image> {
    blocks.iter().flat_map(|b| {
        b.as_paragraph()
            .into_iter()
            .flat_map(|p| p.runs.iter())
            .flat_map(|r| r.content.iter())
            .filter_map(|c| match c {
                RunContent::Image(i) if is_watermark(i) => Some(&**i),
                _ => None,
            })
    })
}

/// `blocks` with the watermark run at the start of the first paragraph.
fn with_watermark(blocks: &[Block], run: &Run, empty_para: &Paragraph) -> Vec<Block> {
    let mut out = blocks.to_vec();
    if let Some(Block::Paragraph(p)) = out.first_mut() {
        p.runs.insert(0, run.clone());
    } else {
        let mut p = empty_para.clone();
        p.runs.insert(0, run.clone());
        out.insert(0, Block::Paragraph(p));
    }
    out
}

/// Replace the design; the colours that refer to the theme (§17.18.97 `ST_ThemeColor`) follow
/// when its colours change.
fn push_design(
    tx: &mut Tx<'_>,
    old: (DocDesign, ThemeFonts),
    new: (DocDesign, ThemeFonts),
) -> Result<()> {
    let recolour = old.0.theme_colors != new.0.theme_colors || old.0.color_map != new.0.color_map;
    tx.push(Op::Design {
        old: Box::new(old),
        new: Box::new(new),
    })?;
    if recolour {
        let (old, new) = tx.doc.themed_colors();
        if old != new {
            tx.push(Op::ThemedColors { old, new })?;
        }
    }
    Ok(())
}

impl Session {
    /// Set or remove the page colour (§17.2.1 background); a colour also turns on
    /// §17.15.1.32 displayBackgroundShape so other applications show it.
    pub fn set_page_color(&mut self, color: Option<ColorSpec>) -> Result<()> {
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        let (color, theme) = color.map_or((None, None), |c| (Some(c.color), c.theme));
        new.0.background = color;
        new.0.background_theme = theme;
        new.0.background_fill = None;
        if color.is_some() {
            new.0.display_background_shape = true;
        }
        self.design_op(old, new)
    }

    /// Set the page colour with a fill effect (gradient, texture, pattern, picture: the VML
    /// page background, ECMA-376 Part 4 §19.1.2.5) and, for a picture, add its media part
    /// (one undo step). `fill: None` keeps the plain colour. A page colour without a fill
    /// effect ([`Self::set_page_color`]) removes the effect.
    pub fn set_page_fill(
        &mut self,
        color: Option<Color>,
        fill: Option<bo_model::PageFill>,
        media: Option<&(String, std::sync::Arc<Vec<u8>>)>,
    ) -> Result<()> {
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        new.0.background = color.or(Some(Color::WHITE));
        new.0.background_theme = None;
        new.0.background_fill = fill;
        new.0.display_background_shape = true;
        if old == new && media.is_none() {
            return Ok(());
        }
        self.edit(|tx, sel| {
            if let Some((name, bytes)) = media {
                if !tx.doc.media.contains_key(name) {
                    tx.push(Op::Media {
                        name: name.clone(),
                        old: None,
                        new: Some(bytes.clone()),
                    })?;
                }
            }
            tx.push(Op::Design {
                old: Box::new(old),
                new: Box::new(new),
            })?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// Apply a theme part read from a theme file (`.thmx`) or another document
    /// (DrawingML §20.1.6.9 theme, written as the document's theme part §14.2.7)
    /// with its font scheme (§20.1.4.1.18) and colour scheme slots (§20.1.6.2, the theme
    /// colours of runs) in one undo step (CORE-FMT-001).
    pub fn apply_theme_xml(
        &mut self,
        xml: &str,
        fonts: ThemeFonts,
        colors: Vec<(String, Color)>,
    ) -> Result<()> {
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        new.0.theme_xml = Some(xml.into());
        new.0.theme_id = None;
        new.0.theme_colors = colors;
        new.1 = fonts;
        self.design_op(old, new)
    }

    /// The look new shapes start with, one undo step.
    pub(crate) fn apply_shape_defaults(&mut self, set: bo_model::ShapeDefaults) -> Result<()> {
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        new.0.shape_defaults = set;
        self.design_op(old, new)
    }

    /// Apply BlueOffice theme `id` (theme part, theme fonts, heading colours and
    /// fonts) in one undo step.
    pub fn apply_theme(&mut self, id: &str) -> Result<()> {
        let t = THEMES
            .iter()
            .find(|t| t.id == id)
            .ok_or(EditError::BadPath)?;
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        new.0.theme_xml = Some(theme_xml(t).into());
        new.0.theme_id = Some(t.id.to_owned());
        new.0.theme_colors = theme_colors(t);
        new.1 = ThemeFonts {
            major_latin: t.major.to_owned(),
            minor_latin: t.minor.to_owned(),
            ..old.1.clone()
        };
        self.edit(|tx, sel| {
            push_design(tx, old, new)?;
            let styles = themed_styles(&tx.doc.styles, t);
            if styles != tx.doc.styles {
                tx.push(Op::Styles {
                    old: Box::new(tx.doc.styles.clone()),
                    new: Box::new(styles),
                })?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// Round 22: assign shortcut `key` ([MS-DOCX] keymap code) to paragraph style `style`
    /// in the document, or remove it (`None`); one undo step.
    pub fn set_style_key(&mut self, key: u16, style: Option<&str>) -> Result<()> {
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        new.0.key_map.retain(|(k, _)| *k != key);
        if let Some(st) = style.filter(|s| !s.trim().is_empty()) {
            new.0.key_map.push((key, st.to_owned()));
        }
        if new == old {
            return Ok(());
        }
        self.edit(|tx, sel| {
            tx.push(Op::Design {
                old: Box::new(old),
                new: Box::new(new),
            })?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// Apply style set `id` (paragraph spacing of Normal and Heading 1).
    pub fn apply_style_set(&mut self, id: &str) -> Result<()> {
        let set = STYLE_SETS
            .iter()
            .find(|s| s.id == id)
            .ok_or(EditError::BadPath)?;
        let styles = spaced_styles(&self.doc.styles, set);
        self.restyle(styles, Some(set.id))
    }

    /// Paragraph Spacing › Custom: the spacing of the default paragraph style, before and after
    /// in twips and the line in 240ths (§17.3.1.33); `None` everywhere takes it off again, so
    /// that the document defaults hold.
    pub fn set_default_spacing(
        &mut self,
        before: Option<i32>,
        after: Option<i32>,
        line: Option<u32>,
    ) -> Result<()> {
        // The widest spacing and the lines word processors take: 1584 pt and 132 lines.
        let points = |v: Option<i32>| v.map(|v| v.clamp(0, 31_680));
        let line = line.map(|v| v.clamp(1, 31_680));
        let styles = with_spacing(&self.doc.styles, points(before), points(after), line);
        self.restyle(styles, None)
    }

    /// Put `styles` and the name of their spacing set in, one undo step.
    fn restyle(&mut self, styles: StyleSheet, set: Option<&str>) -> Result<()> {
        let old = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new = old.clone();
        new.0.style_set = set.map(str::to_owned);
        self.edit(|tx, sel| {
            if styles != tx.doc.styles {
                tx.push(Op::Styles {
                    old: Box::new(tx.doc.styles.clone()),
                    new: Box::new(styles),
                })?;
            }
            if new != old {
                tx.push(Op::Design {
                    old: Box::new(old),
                    new: Box::new(new),
                })?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// Apply document style set `id` (Title / Heading 1 / Heading 2 looks; one undo step).
    pub fn apply_document_style_set(&mut self, id: &str) -> Result<()> {
        let set = DOC_STYLE_SETS
            .iter()
            .find(|s| s.id == id)
            .ok_or(EditError::BadPath)?;
        self.apply_head_looks([set.title, set.heading1, set.heading2])
    }

    /// Give Title, Heading 1 and Heading 2 these looks (an own style set; one undo step).
    pub fn apply_head_looks(&mut self, mut heads: [HeadLook; 3]) -> Result<()> {
        for l in &mut heads {
            // Sizes of 1 to 1638 points and character spacing of up to 1584.
            l.size = l.size.clamp(2, 3276);
            l.spacing = l.spacing.clamp(-31_680, 31_680);
        }
        let styles = styled_heads(&self.doc.styles, heads);
        if styles == self.doc.styles {
            return Ok(());
        }
        self.edit(|tx, sel| {
            tx.push(Op::Styles {
                old: Box::new(tx.doc.styles.clone()),
                new: Box::new(styles),
            })?;
            Ok(sel)
        })?;
        Ok(())
    }

    fn design_op(
        &mut self,
        old: (DocDesign, ThemeFonts),
        new: (DocDesign, ThemeFonts),
    ) -> Result<()> {
        if old == new {
            return Ok(());
        }
        self.edit(|tx, sel| {
            push_design(tx, old, new)?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// Page borders of the caret's section.
    pub fn page_borders(&self) -> Option<&PageBorders> {
        let si = self.section_state().index;
        self.doc.sections.get(si)?.page_borders.as_ref()
    }

    /// Set (`None`: remove) the page borders of the caret's section or of every
    /// section (§17.6.10; one undo step).
    pub fn set_page_borders(
        &mut self,
        spec: Option<&PageBordersSpec>,
        scope: SetupScope,
    ) -> Result<()> {
        let current = self.section_state().index;
        let targets: Vec<usize> = match scope {
            SetupScope::Section => vec![current],
            SetupScope::Document => (0..self.doc.sections.len()).collect(),
            SetupScope::Forward => (current..self.doc.sections.len()).collect(),
        };
        let pb = spec
            .filter(|s| !matches!(s.style.as_str(), "none" | "nil") && s.sides.contains(&true))
            .map(PageBordersSpec::to_model);
        // §17.15.1.18 / §17.15.1.19: document settings sent with the borders.
        let design = (self.doc.design.clone(), self.doc.theme_fonts.clone());
        let mut new_design = design.clone();
        if let Some(on) = spec.and_then(|s| s.surround_header) {
            new_design.0.borders_do_not_surround_header = !on;
        }
        if let Some(on) = spec.and_then(|s| s.surround_footer) {
            new_design.0.borders_do_not_surround_footer = !on;
        }
        self.edit(|tx, sel| {
            if new_design != design {
                tx.push(Op::Design {
                    old: Box::new(design),
                    new: Box::new(new_design),
                })?;
            }
            for si in targets {
                let old = tx.doc.sections.get(si).cloned().ok_or(EditError::BadPath)?;
                let mut new = old.clone();
                new.page_borders.clone_from(&pb);
                if new != old {
                    tx.push(Op::Sections {
                        index: si,
                        remove: vec![old],
                        insert: vec![new],
                    })?;
                }
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// The watermark of the document (the first one found in a header).
    pub fn watermark(&self) -> Option<WatermarkInfo> {
        let img = self.doc.sections.iter().find_map(|s| {
            [&s.headers.default, &s.headers.first, &s.headers.even]
                .into_iter()
                .flatten()
                .find_map(|b| watermarks_in(b).next())
        })?;
        let shape = img.shape.as_ref();
        let Some((shape, art)) = shape.and_then(|s| s.art.as_ref().map(|a| (s, a))) else {
            // DrawingML: the text of a box, or a picture.
            let lines: Vec<&Paragraph> = (shape.and_then(|s| s.text.as_ref()).into_iter())
                .flatten()
                .filter_map(Block::as_paragraph)
                .collect();
            let text: Vec<String> = lines.iter().map(|p| p.plain_text()).collect();
            let run = lines.iter().flat_map(|p| &p.runs).next();
            return Some(WatermarkInfo {
                text: shape.map(|_| text.join("\n")),
                font: run.and_then(|r| r.props.font.clone()),
                color: run.and_then(|r| r.props.color).map(Color::to_hex),
                picture: shape.is_none(),
                washout: false,
                semitransparent: false,
                diagonal: img.rotation != 0,
            });
        };
        Some(WatermarkInfo {
            text: art.text.as_ref().map(|t| t.text.clone()),
            font: art.text.as_ref().map(|t| t.font.clone()),
            color: art.text.as_ref().and(shape.fill).map(Color::to_hex),
            picture: art.picture.is_some(),
            washout: art.washout,
            semitransparent: art.opacity < 1000,
            diagonal: img.rotation != 0,
        })
    }

    /// Replace the watermarks of every header by `wm` (`None`: remove them): the
    /// default header of the first section (created if needed) and every header a
    /// section defines get it, so it shows on every page (one undo step).
    pub fn set_watermark(&mut self, wm: Option<&Watermark>) -> Result<()> {
        let header_style = self.doc.style("Header").map(|_| "Header".to_owned());
        let empty_para = Paragraph::new(
            ParaProps {
                style: header_style,
                ..ParaProps::default()
            },
            Vec::new(),
        );
        let run = wm.map(|w| {
            let mut art = w.art.clone();
            art.watermark = true;
            let img = Image {
                label: None,
                media: String::new(),
                width: w.width,
                height: w.height,
                // Centred on the margins, behind the text, no wrapping.
                anchor: Some(Anchor {
                    h_relative: "margin".into(),
                    v_relative: "margin".into(),
                    h_align: Some("center".into()),
                    v_align: Some("center".into()),
                    wrap: Wrap::None,
                    behind: true,
                    ..Anchor::default()
                }),
                crop: None,
                rotation: w.rotation,
                description: art
                    .text
                    .as_ref()
                    .map_or_else(String::new, |t| t.text.clone()),
                shape: Some(Box::new(Shape {
                    preset: "rect".into(),
                    fill: if art.picture.is_some() { None } else { w.fill },
                    insets: [Emu(0); 4],
                    vml: true,
                    art: Some(Box::new(art)),
                    ..Shape::default()
                })),
                format: None,
                src: None,
                ole: None,
            };
            Run {
                props: RunProps::default(),
                content: vec![RunContent::Image(Box::new(img))],
            }
        });
        let media = wm.and_then(|w| w.media.clone());
        self.edit(|tx, sel| {
            if let Some((name, bytes)) = &media {
                if !tx.doc.media.contains_key(name) {
                    tx.push(Op::Media {
                        name: name.clone(),
                        old: None,
                        new: Some(bytes.clone()),
                    })?;
                }
            }
            let n = tx.doc.sections.len();
            for si in 0..n {
                let old = tx.doc.sections[si].clone();
                let mut new: Section = old.clone();
                for set in [
                    &mut new.headers.default,
                    &mut new.headers.first,
                    &mut new.headers.even,
                ] {
                    if let Some(b) = set.as_ref().and_then(|b| strip_watermarks(b)) {
                        *set = Some(b);
                    }
                }
                if let Some(run) = &run {
                    if si == 0 && new.headers.default.is_none() {
                        new.headers.default = Some(Vec::new());
                    }
                    for set in [
                        &mut new.headers.default,
                        &mut new.headers.first,
                        &mut new.headers.even,
                    ] {
                        if let Some(b) = set.as_ref() {
                            *set = Some(with_watermark(b, run, &empty_para));
                        }
                    }
                }
                if new != old {
                    tx.push(Op::Sections {
                        index: si,
                        remove: vec![old],
                        insert: vec![new],
                    })?;
                }
            }
            Ok(sel)
        })?;
        Ok(())
    }
}

/// Text watermark content (Part 4, §19.1.2.23 textpath) for hosts building a
/// [`Watermark`].
pub fn text_art(
    text: &str,
    font: &str,
    bold: bool,
    italic: bool,
    semitransparent: bool,
) -> ShapeArt {
    ShapeArt {
        text: Some(TextPath {
            text: text.to_owned(),
            font: font.to_owned(),
            bold,
            italic,
            ..TextPath::default()
        }),
        opacity: if semitransparent { 500 } else { 1000 },
        watermark: true,
        ..ShapeArt::default()
    }
}

/// Picture watermark content (§19.1.2.11 imagedata) for media part `name`.
pub fn picture_art(name: &str, washout: bool) -> ShapeArt {
    ShapeArt {
        picture: Some(name.to_owned()),
        washout,
        watermark: true,
        ..ShapeArt::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::{Document, HeaderFooter};

    fn para(text: &str) -> Block {
        Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(text, RunProps::default())],
        ))
    }

    fn session(sections: usize) -> Session {
        let mut styles = StyleSheet::default();
        let mut normal = Style::new("Normal", "Normal", StyleKind::Paragraph);
        normal.is_default = true;
        styles.styles.push(normal);
        let mut h1 = Style::new("Heading1", "heading 1", StyleKind::Paragraph);
        h1.based_on = Some("Normal".into());
        h1.rpr.color = Color::from_hex("112233");
        styles.styles.push(h1);
        Session::new(Document {
            sections: (0..sections)
                .map(|i| Section::new(vec![para(&format!("Phần {i}"))]))
                .collect(),
            styles,
            ..Document::default()
        })
    }

    fn text_wm(text: &str) -> Watermark {
        Watermark {
            art: text_art(text, "Calibri", false, false, true),
            fill: Color::from_hex("C0C0C0"),
            width: Emu::from_pt(400.0),
            height: Emu::from_pt(100.0),
            rotation: 315 * 60_000,
            media: None,
        }
    }

    fn count_watermarks(s: &Session) -> usize {
        s.doc()
            .sections
            .iter()
            .flat_map(|sec| [&sec.headers.default, &sec.headers.first, &sec.headers.even])
            .flatten()
            .map(|b| watermarks_in(b).count())
            .sum()
    }

    #[test]
    fn page_colour_undo_redo() {
        let mut s = session(1);
        s.set_page_color(ColorSpec::parse("FDF6E3")).unwrap();
        assert_eq!(s.doc().design.background, Color::from_hex("FDF6E3"));
        assert!(s.doc().design.display_background_shape);
        assert!(s.undo());
        assert_eq!(s.doc().design.background, None);
        assert!(!s.doc().design.display_background_shape);
        assert!(s.redo());
        assert_eq!(s.doc().design.background, Color::from_hex("FDF6E3"));
        s.set_page_color(None).unwrap();
        assert_eq!(s.doc().design.background, None);
    }

    #[test]
    fn page_borders_scope_and_removal() {
        let mut s = session(2);
        let spec = PageBordersSpec {
            style: "basicBlackDots".into(),
            size: 50,
            color: Some("1F6FB2".into()),
            space: 40,
            spaces: Some([40, 4, 12, 4]),
            sides: [true, false, true, false],
            offset_from_page: true,
            display: PageBorderDisplay::FirstPage,
            behind: true,
            shadow: false,
            surround_header: Some(false),
            surround_footer: None,
        };
        s.set_page_borders(Some(&spec), SetupScope::Document)
            .unwrap();
        // §17.15.1.18 set in the same undo step; the footer setting kept.
        assert!(s.doc().design.borders_do_not_surround_header);
        assert!(!s.doc().design.borders_do_not_surround_footer);
        for sec in &s.doc().sections {
            let pb = sec.page_borders.as_ref().unwrap();
            // Art width clamped to 31 pt, spacing to 31 pt (§17.6.10 ranges).
            let top = pb.top.as_ref().unwrap();
            assert_eq!((top.line.size, top.line.space), (31, 31));
            assert_eq!(pb.bottom.as_ref().unwrap().line.space, 12);
            assert!(pb.left.is_none() && pb.bottom.is_some() && pb.right.is_none());
            assert!(pb.behind && pb.offset_from_page);
        }
        assert!(s.undo());
        assert!(s
            .doc()
            .sections
            .iter()
            .all(|sec| sec.page_borders.is_none()));
        assert!(!s.doc().design.borders_do_not_surround_header);
        assert!(s.redo());
        assert!(s.doc().design.borders_do_not_surround_header);
        // Removing on the caret's section only.
        s.set_page_borders(None, SetupScope::Section).unwrap();
        assert!(s.doc().sections[0].page_borders.is_none());
        assert!(s.doc().sections[1].page_borders.is_some());
    }

    #[test]
    fn watermark_in_every_header_then_removed() {
        let mut s = session(2);
        // Section 1 has its own default and first-page headers.
        s.doc.sections[1].headers = HeaderFooter {
            default: Some(vec![para("Tiêu đề 2")]),
            first: Some(vec![para("Trang đầu")]),
            even: None,
        };
        s.set_watermark(Some(&text_wm("MẬT"))).unwrap();
        // Section 0 gets a default header; section 1 both of its headers.
        assert_eq!(count_watermarks(&s), 3);
        assert_eq!(s.watermark().and_then(|w| w.text).as_deref(), Some("MẬT"));
        // The existing header text stays after the watermark run.
        let h = s.doc().sections[1].headers.default.as_ref().unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!(
            h[0].as_paragraph().unwrap().plain_text(),
            "\u{FFFC}Tiêu đề 2"
        );
        // Replacing keeps one watermark per header.
        s.set_watermark(Some(&text_wm("BẢN SAO"))).unwrap();
        assert_eq!(count_watermarks(&s), 3);
        assert_eq!(
            s.watermark().and_then(|w| w.text).as_deref(),
            Some("BẢN SAO")
        );
        s.set_watermark(None).unwrap();
        assert_eq!(count_watermarks(&s), 0);
        assert_eq!(
            s.doc().sections[1].headers.default.as_ref().unwrap()[0]
                .as_paragraph()
                .unwrap()
                .plain_text(),
            "Tiêu đề 2"
        );
        // Three undo steps back to the first watermark.
        assert!(s.undo());
        assert!(s.undo());
        assert_eq!(s.watermark().and_then(|w| w.text).as_deref(), Some("MẬT"));
        assert!(s.undo());
        assert_eq!(count_watermarks(&s), 0);
        assert!(s.doc().sections[0].headers.default.is_none());
    }

    #[test]
    fn picture_watermark_adds_its_media() {
        let mut s = session(1);
        let wm = Watermark {
            art: picture_art("/word/media/watermark1.png", true),
            fill: None,
            width: Emu::from_pt(200.0),
            height: Emu::from_pt(100.0),
            rotation: 0,
            media: Some(("/word/media/watermark1.png".into(), Arc::new(vec![1, 2, 3]))),
        };
        s.set_watermark(Some(&wm)).unwrap();
        assert!(s.doc().media.contains_key("/word/media/watermark1.png"));
        let info = s.watermark().unwrap();
        assert!(info.picture && info.washout);
        assert!(s.undo());
        assert!(!s.doc().media.contains_key("/word/media/watermark1.png"));
    }

    #[test]
    fn theme_and_style_set() {
        let mut s = session(1);
        s.apply_theme("bamboo").unwrap();
        let d = s.doc();
        assert_eq!(d.design.theme_id.as_deref(), Some("bamboo"));
        assert_eq!(d.theme_fonts.major_latin, "Times New Roman");
        let xml = d.design.theme_xml.as_deref().unwrap();
        assert!(xml.contains("name=\"BlueOffice Bamboo\""));
        assert!(xml.contains("<a:accent1><a:srgbClr val=\"3C7D3A\"/></a:accent1>"));
        // Heading 1 takes accent 1 and the major font; Normal the minor font.
        let h1 = d.style("Heading1").unwrap();
        assert_eq!(h1.rpr.color, Color::from_hex("3C7D3A"));
        assert_eq!(h1.rpr.theme_ascii.as_deref(), Some("majorHAnsi"));
        assert_eq!(
            d.style("Normal").unwrap().rpr.theme_ascii.as_deref(),
            Some("minorHAnsi")
        );
        // One undo step restores fonts, colours and the theme part.
        assert!(s.undo());
        assert_eq!(s.doc().design.theme_xml, None);
        assert_eq!(
            s.doc().style("Heading1").unwrap().rpr.color,
            Color::from_hex("112233")
        );
        s.apply_style_set("airy").unwrap();
        let n = s.doc().style("Normal").unwrap();
        assert_eq!(n.ppr.space_after, Some(Twips(200)));
        assert_eq!(n.ppr.line_spacing, Some(LineSpacing::Auto(360)));
        assert_eq!(
            s.doc().style("Heading1").unwrap().ppr.space_before,
            Some(Twips(480))
        );
        assert!(s.apply_theme("nope").is_err());
        // Custom spacing, and none of its own again.
        s.set_default_spacing(Some(60), Some(140), Some(300))
            .unwrap();
        let p = &s.doc().style("Normal").unwrap().ppr;
        assert_eq!(
            (p.space_before, p.space_after, p.line_spacing.clone()),
            (
                Some(Twips(60)),
                Some(Twips(140)),
                Some(LineSpacing::Auto(300))
            )
        );
        assert_eq!(s.doc().design.style_set, None);
        s.set_default_spacing(None, None, None).unwrap();
        let p = &s.doc().style("Normal").unwrap().ppr;
        assert_eq!((p.space_after, p.line_spacing.clone()), (None, None));
        assert!(s.undo());
        assert_eq!(
            s.doc().style("Normal").unwrap().ppr.space_after,
            Some(Twips(140))
        );
    }

    #[test]
    fn document_style_set_restyles_title_and_headings() {
        let mut s = session(1);
        let before = s.doc().styles.clone();
        s.apply_document_style_set("capital").unwrap();
        let h1 = s.doc().style("Heading1").unwrap();
        assert_eq!(h1.rpr.size, Some(HalfPoints(28)));
        assert_eq!(h1.rpr.bold, Some(true));
        assert_eq!(h1.rpr.caps, Some(true));
        assert_eq!(h1.rpr.spacing, Some(Twips(10)));
        // The looks are read back as they were put in, and put in again they change nothing.
        let looks = head_looks(&s.doc().styles);
        assert_eq!(looks[1], look(28, true, true, 10));
        let same = s.doc().styles.clone();
        s.apply_head_looks(looks).unwrap();
        assert_eq!(s.doc().styles, same);
        assert_eq!(
            s.doc().style("Title").unwrap().rpr.size,
            Some(HalfPoints(52))
        );
        assert!(s.doc().style("Heading2").is_some());
        assert!(s.undo());
        assert_eq!(s.doc().styles, before);
        assert!(s.apply_document_style_set("nope").is_err());
        assert_eq!(DOC_STYLE_SETS.len(), 7);
    }

    #[test]
    fn every_theme_part_parses() {
        // Each theme has its own name and its own palette.
        for (i, a) in THEMES.iter().enumerate() {
            for b in &THEMES[..i] {
                assert!(a.id != b.id && a.name != b.name && a.colors != b.colors);
            }
        }
        for t in THEMES {
            let xml = theme_xml(t);
            let th =
                bo_drawingml::theme::parse_theme(xml.as_bytes(), "/word/theme/theme1.xml").unwrap();
            assert_eq!(th.fonts.major.latin.typeface, t.major);
            assert_eq!(th.fonts.minor.latin.typeface, t.minor);
        }
    }

    /// A DrawingML watermark (a text box or a picture named so behind the text) is the
    /// document's watermark: it is shown, replaced and removed as one; other objects stay.
    #[test]
    fn a_drawingml_watermark_is_replaced_and_removed() {
        let mut s = session(1);
        s.set_watermark(Some(&text_wm("X"))).unwrap();
        let sample = (s.doc.sections[0].headers.default.as_ref())
            .and_then(|b| watermarks_in(b).next().cloned())
            .unwrap();
        let named = |name: &str, behind: bool| {
            let mut img = sample.clone();
            let shape = img.shape.as_mut().unwrap();
            shape.art = None;
            shape.text = Some(vec![para("NHÁP")]);
            img.anchor.as_mut().unwrap().behind = behind;
            img.label = Some(Box::new(bo_model::ObjectLabel {
                name: name.into(),
                hidden: false,
                ..Default::default()
            }));
            Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run {
                    content: vec![RunContent::Image(Box::new(img))],
                    ..Run::default()
                }],
            ))
        };
        s.doc.sections[0].headers.default = Some(vec![
            named("PowerPlusWaterMarkObject1", true),
            named("Logo", true),
            named("Watermark in front", false),
        ]);
        let w = s.watermark().unwrap();
        assert_eq!((w.text.as_deref(), w.picture), (Some("NHÁP"), false));
        assert!(w.diagonal);
        s.set_watermark(Some(&text_wm("MẬT"))).unwrap();
        assert_eq!(count_watermarks(&s), 1);
        assert_eq!(s.watermark().and_then(|w| w.text).as_deref(), Some("MẬT"));
        s.set_watermark(None).unwrap();
        assert_eq!(s.watermark(), None);
        let h = s.doc().sections[0].headers.default.as_ref().unwrap();
        let left: usize = (h.iter().filter_map(Block::as_paragraph))
            .map(|p| p.runs.iter().filter(|r| !r.content.is_empty()).count())
            .sum();
        assert_eq!(left, 2);
    }
}
