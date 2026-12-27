//! The colourings and looks of a diagram that follow the theme of the document (ECMA-376 Part 1,
//! §21.4.4 `dgm:colorsDef`, §21.4.5 `dgm:styleDef`). Families, names and values are our own.

use super::{ColorLabel, ColorList, Drawn, Fill, Method, PALETTE};
use bo_model::slide::{XmlElement, XmlNode};

/// How a colouring spreads its theme colour over the nodes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// Coloured frames on the background colour.
    Lines,
    /// The same colour for all.
    Plain,
    /// From a darker to a lighter tone.
    Range,
    /// From dark to light and back.
    Cycle,
    /// More and more see-through.
    Clear,
    /// The accents 2 to 6 in turn.
    Many,
    /// From the accent towards the next one: hue (60000ths of a degree), saturation and luminance
    /// (100000ths) on the way, taken from the colours of the standard theme.
    Toward([i32; 3]),
}

/// Name, theme colour (§20.1.10.54 `ST_SchemeColorVal`) and way of every colouring, in the order
/// of the gallery.
const ALL: [(&str, &str, Way); 38] = [
    ("dark1Lines", "dk1", Way::Lines),
    ("dark2Lines", "dk2", Way::Lines),
    ("dark2", "dk2", Way::Plain),
    ("accents", "accent2", Way::Many),
    (
        "accents23",
        "accent2",
        Way::Toward([-1_455_319, -83_929, 8_627]),
    ),
    (
        "accents34",
        "accent3",
        Way::Toward([2_710_588, 100_000, -14_706]),
    ),
    (
        "accents45",
        "accent4",
        Way::Toward([9_800_887, -40_777, 9_608]),
    ),
    (
        "accents56",
        "accent5",
        Way::Toward([-6_758_534, -17_420, -11_765]),
    ),
    ("accent1Lines", "accent1", Way::Lines),
    ("accent1", "accent1", Way::Plain),
    ("accent1Range", "accent1", Way::Range),
    ("accent1Cycle", "accent1", Way::Cycle),
    ("accent1Clear", "accent1", Way::Clear),
    ("accent2Lines", "accent2", Way::Lines),
    ("accent2", "accent2", Way::Plain),
    ("accent2Range", "accent2", Way::Range),
    ("accent2Cycle", "accent2", Way::Cycle),
    ("accent2Clear", "accent2", Way::Clear),
    ("accent3Lines", "accent3", Way::Lines),
    ("accent3", "accent3", Way::Plain),
    ("accent3Range", "accent3", Way::Range),
    ("accent3Cycle", "accent3", Way::Cycle),
    ("accent3Clear", "accent3", Way::Clear),
    ("accent4Lines", "accent4", Way::Lines),
    ("accent4", "accent4", Way::Plain),
    ("accent4Range", "accent4", Way::Range),
    ("accent4Cycle", "accent4", Way::Cycle),
    ("accent4Clear", "accent4", Way::Clear),
    ("accent5Lines", "accent5", Way::Lines),
    ("accent5", "accent5", Way::Plain),
    ("accent5Range", "accent5", Way::Range),
    ("accent5Cycle", "accent5", Way::Cycle),
    ("accent5Clear", "accent5", Way::Clear),
    ("accent6Lines", "accent6", Way::Lines),
    ("accent6", "accent6", Way::Plain),
    ("accent6Range", "accent6", Way::Range),
    ("accent6Cycle", "accent6", Way::Cycle),
    ("accent6Clear", "accent6", Way::Clear),
];

/// The accents of [`Way::Many`].
const MANY: [&str; 5] = ["accent2", "accent3", "accent4", "accent5", "accent6"];

/// A colouring that follows the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette(u8);

fn color(name: &str, mods: &[(&str, i32)]) -> XmlElement {
    let el = |name: &str, val: &str| {
        let mut e = XmlElement::new(&format!("a:{name}"));
        e.attrs.push(("val".to_owned(), val.to_owned()));
        e
    };
    let mut c = el("schemeClr", name);
    c.children = mods
        .iter()
        .map(|(m, v)| XmlNode::Element(el(m, &v.to_string())))
        .collect();
    c
}

fn list(method: Method, colors: Vec<XmlElement>) -> ColorList {
    ColorList { method, colors }
}

fn one(name: &str, mods: &[(&str, i32)]) -> ColorList {
    list(Method::Repeat, vec![color(name, mods)])
}

impl ThemePalette {
    /// Every colouring in the order of the gallery.
    pub fn all() -> impl Iterator<Item = ThemePalette> {
        (0..ALL.len() as u8).map(ThemePalette)
    }

    pub(super) fn parse(name: &str) -> Option<ThemePalette> {
        Self::all().find(|p| p.name() == name)
    }

    fn entry(self) -> (&'static str, &'static str, Way) {
        ALL[usize::from(self.0) % ALL.len()]
    }

    pub(super) fn name(self) -> &'static str {
        self.entry().0
    }

    /// Coloured frames on the background colour?
    pub(super) fn lines(self) -> bool {
        self.entry().2 == Way::Lines
    }

    /// The theme colour for what BlueOffice's palette draws `default`.
    pub(super) fn base(self, default: &str) -> &'static str {
        let (_, base, way) = self.entry();
        if way == Way::Many {
            let i = PALETTE.iter().position(|c| *c == default).unwrap_or(0);
            return MANY[i % MANY.len()];
        }
        base
    }

    /// The colours of a style label (nodes, arrows `sibTrans2D1`, connectors `parChTrans…`).
    pub(super) fn label(self, name: &str) -> ColorLabel {
        let (_, base, way) = self.entry();
        let white = || one("lt1", &[]);
        let (fill, line, text_fill) = if name.starts_with("parChTrans") {
            let tone = one(base, &[("lumMod", 75_000)]);
            (tone.clone(), tone, one("dk1", &[]))
        } else if name.starts_with("node") {
            let fill = match way {
                Way::Lines => {
                    return ColorLabel {
                        name: name.to_owned(),
                        fill: white(),
                        line: one(base, &[]),
                        text_fill: one("dk1", &[]),
                    }
                }
                Way::Plain => one(base, &[]),
                Way::Range => list(
                    Method::Span,
                    vec![
                        color(base, &[("lumMod", 85_000), ("lumOff", 0)]),
                        color(base, &[("lumMod", 60_000), ("lumOff", 40_000)]),
                    ],
                ),
                Way::Cycle => list(
                    Method::Cycle,
                    vec![
                        color(base, &[("lumMod", 60_000), ("lumOff", 0)]),
                        color(base, &[("lumMod", 60_000), ("lumOff", 40_000)]),
                    ],
                ),
                Way::Clear => list(
                    Method::Span,
                    vec![
                        color(base, &[("alpha", 90_000)]),
                        color(base, &[("alpha", 55_000)]),
                    ],
                ),
                Way::Many => list(Method::Repeat, MANY.iter().map(|c| color(c, &[])).collect()),
                Way::Toward([h, s, l]) => list(
                    Method::Span,
                    vec![
                        color(base, &[("hueOff", 0), ("satOff", 0), ("lumOff", 0)]),
                        color(base, &[("hueOff", h), ("satOff", s), ("lumOff", l)]),
                    ],
                ),
            };
            (fill, white(), white())
        } else {
            // Arrows: a light tone of the nodes.
            let light = [("lumMod", 60_000), ("lumOff", 40_000)];
            let tone = if way == Way::Many {
                list(
                    Method::Repeat,
                    MANY.iter().map(|c| color(c, &light)).collect(),
                )
            } else {
                one(base, &light)
            };
            (tone.clone(), tone, one("dk1", &[]))
        };
        ColorLabel {
            name: name.to_owned(),
            fill,
            line,
            text_fill,
        }
    }
}

/// The looks of the gallery beside the plain ones, in its order.
pub const LOOKS: [(Fill, &str); 13] = [
    (Fill::Flat, "flat"),
    (Fill::Soft, "soft"),
    (Fill::Gradient, "gradient"),
    (Fill::Deep, "deep"),
    (Fill::Bevel, "bevel"),
    (Fill::Sunken, "sunken"),
    (Fill::Ridge, "ridge"),
    (Fill::Matte, "matte"),
    (Fill::Block, "block"),
    (Fill::Slab, "slab"),
    (Fill::Metal, "metal"),
    (Fill::Well, "well"),
    (Fill::Tilt, "tilt"),
];

/// Effects and solid of a look: `a:effectLst`, `a:scene3d` and `a:sp3d` (§20.1.8.26, §20.1.5.5,
/// §20.1.5.9), empty where it has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Depth {
    pub effects: &'static str,
    pub scene: &'static str,
    pub solid: &'static str,
    /// Filled with a gradient.
    pub gradient: bool,
}

const FRONT: &str = r#"<a:scene3d><a:camera prst="orthographicFront"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#;

impl Fill {
    pub(crate) fn depth(self) -> Depth {
        let solid = |solid: &'static str| Depth {
            scene: FRONT,
            solid,
            ..Depth::default()
        };
        match self {
            Fill::Solid | Fill::Outline | Fill::File | Fill::Flat => Depth::default(),
            Fill::Soft | Fill::Gradient => Depth {
                gradient: true,
                ..Depth::default()
            },
            Fill::Deep => Depth {
                effects: r#"<a:effectLst><a:outerShdw blurRad="57150" dist="25400" dir="5400000" algn="ctr" rotWithShape="0"><a:srgbClr val="000000"><a:alpha val="55000"/></a:srgbClr></a:outerShdw></a:effectLst>"#,
                gradient: true,
                ..Depth::default()
            },
            Fill::Bevel => solid(r#"<a:sp3d><a:bevelT w="88900" h="50800"/></a:sp3d>"#),
            Fill::Sunken => solid(
                r#"<a:sp3d prstMaterial="plastic"><a:bevelT w="101600" h="38100" prst="relaxedInset"/></a:sp3d>"#,
            ),
            Fill::Ridge => solid(
                r#"<a:sp3d contourW="12700"><a:bevelT w="76200" h="76200" prst="angle"/><a:contourClr><a:schemeClr val="lt1"/></a:contourClr></a:sp3d>"#,
            ),
            Fill::Matte => solid(
                r#"<a:sp3d prstMaterial="powder"><a:bevelT w="63500" h="25400" prst="softRound"/></a:sp3d>"#,
            ),
            Fill::Block => Depth {
                scene: r#"<a:scene3d><a:camera prst="isometricOffAxis2Left"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
                solid: r#"<a:sp3d extrusionH="381000"/>"#,
                ..Depth::default()
            },
            Fill::Slab => Depth {
                scene: r#"<a:scene3d><a:camera prst="obliqueTopRight"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
                solid: r#"<a:sp3d extrusionH="101600"/>"#,
                ..Depth::default()
            },
            Fill::Metal => solid(
                r#"<a:sp3d prstMaterial="metal"><a:bevelT w="127000" h="63500" prst="coolSlant"/></a:sp3d>"#,
            ),
            Fill::Well => solid(
                r#"<a:sp3d prstMaterial="softmetal"><a:bevelT w="101600" h="63500" prst="divot"/></a:sp3d>"#,
            ),
            Fill::Tilt => Depth {
                scene: r#"<a:scene3d><a:camera prst="isometricOffAxis1Top"/><a:lightRig rig="threePt" dir="t"/></a:scene3d>"#,
                solid: r#"<a:sp3d extrusionH="152400"><a:bevelT w="50800" h="25400"/></a:sp3d>"#,
                ..Depth::default()
            },
        }
    }
}

/// A colour (XML of one colour element) with more transforms (§20.1.2.3) at its end.
fn more(color: &str, mods: &str) -> String {
    if let Some(open) = color.strip_suffix("/>") {
        let name = open.trim_start_matches('<').split(' ').next();
        return format!("{open}>{mods}</{}>", name.unwrap_or("a:srgbClr"));
    }
    color.rfind("</").map_or_else(
        || color.to_owned(),
        |at| format!("{}{mods}{}", &color[..at], &color[at..]),
    )
}

/// The fill of a shape in the colour `c` with the look `fill`.
pub(super) fn paint(fill: Fill, c: &str) -> String {
    let (top, bottom) = match fill {
        // Light tones for dark text.
        Fill::Soft => (
            r#"<a:lumMod val="30000"/><a:lumOff val="70000"/>"#,
            r#"<a:lumMod val="50000"/><a:lumOff val="50000"/>"#,
        ),
        _ if fill.depth().gradient => (
            r#"<a:lumMod val="90000"/><a:lumOff val="10000"/>"#,
            r#"<a:lumMod val="80000"/>"#,
        ),
        _ => return format!("<a:solidFill>{c}</a:solidFill>"),
    };
    // §20.1.8.33 gradFill, from the top down.
    format!(
        r#"<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0">{}</a:gs><a:gs pos="100000">{}</a:gs></a:gsLst><a:lin ang="5400000" scaled="0"/></a:gradFill>"#,
        more(c, top),
        more(c, bottom)
    )
}

/// References of a style label (§20.1.4.2.10 fillRef, §20.1.4.2.8 effectRef) and its scene and
/// solid (§21.4.5.7 scene3d, §21.4.5.9 sp3d) for shapes like `d`.
pub(crate) fn style_of(d: Option<&Drawn>) -> (u8, u8, String) {
    let depth = d.map(|d| d.depth).unwrap_or_default();
    let of = |xml: &str| {
        xml.replace("<a:scene3d>", "<dgm:scene3d>")
            .replace("</a:scene3d>", "</dgm:scene3d>")
            .replace("<a:sp3d", "<dgm:sp3d")
            .replace("</a:sp3d>", "</dgm:sp3d>")
    };
    let scene = if depth.scene.is_empty() {
        of(FRONT)
    } else {
        of(depth.scene)
    };
    let solid = if depth.solid.is_empty() {
        "<dgm:sp3d/>".to_owned()
    } else {
        of(depth.solid)
    };
    (
        if depth.gradient { 3 } else { 1 },
        if depth.effects.is_empty() { 0 } else { 3 },
        scene + &solid,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{build_parts, look_of, DiagramNode, Layout, Look, Palette};
    use super::*;

    fn nodes() -> Vec<DiagramNode> {
        ["A", "B", "C", "D"]
            .iter()
            .map(|t| DiagramNode {
                text: vec![(*t).to_owned()],
                ..DiagramNode::default()
            })
            .collect()
    }

    fn parts(palette: Palette, fill: Fill, layout: Layout) -> [String; 4] {
        let look = Look {
            palette,
            fill,
            rtl: false,
        };
        let p = build_parts(&nodes(), layout, look, (6_000_000, 3_000_000), "rId9");
        // The file says which look it is.
        assert_eq!(look_of(&p.data, "/data.xml"), look);
        [p.data, p.style, p.colors, p.drawing].map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn names_lead_back_to_their_colouring_and_look() {
        for (i, p) in ThemePalette::all().enumerate() {
            assert_eq!(Palette::parse(p.name()), Some(Palette::Theme(p)));
            assert!(ThemePalette::all().take(i).all(|q| q.name() != p.name()));
        }
        for (f, name) in LOOKS {
            assert_eq!((Fill::parse(name), f.name()), (Some(f), name));
        }
        assert_eq!(
            (Palette::parse("accent7"), Fill::parse("glass")),
            (None, None)
        );
    }

    #[test]
    fn every_colouring_and_look_is_well_formed() {
        for layout in [Layout::Process, Layout::Hierarchy, Layout::PictureStrip] {
            for p in ThemePalette::all() {
                for x in parts(Palette::Theme(p), Fill::Solid, layout) {
                    bo_drawingml::dom::parse(x.as_bytes(), "/x.xml").unwrap();
                }
            }
            for (f, _) in LOOKS {
                for x in parts(Palette::Colorful, f, layout) {
                    bo_drawingml::dom::parse(x.as_bytes(), "/x.xml").unwrap();
                }
            }
        }
    }

    #[test]
    fn colours_are_those_of_the_theme() {
        let of = |name: &str| {
            let p = ThemePalette::parse(name).unwrap();
            parts(Palette::Theme(p), Fill::Solid, Layout::Process)[3].clone()
        };
        let plain = of("accent4");
        assert!(plain.contains(r#"<a:solidFill><a:schemeClr val="accent4"/></a:solidFill>"#));
        // In turn: the four nodes have four accents.
        let many = of("accents");
        for a in ["accent2", "accent3", "accent4", "accent5"] {
            let fill = format!(r#"<a:solidFill><a:schemeClr val="{a}"/></a:solidFill>"#);
            assert!(many.contains(&fill), "{a}");
        }
        // Frames: white inside, dark text.
        let lines = of("accent4Lines");
        assert!(lines.contains(r#"<a:solidFill><a:schemeClr val="lt1"/></a:solidFill>"#));
        assert!(lines.contains(r#"<a:schemeClr val="dk1"/>"#));
        // Tones from dark to light.
        let range = of("accent1Range");
        assert!(range.contains(r#"<a:lumMod val="85000"/><a:lumOff val="0"/>"#));
        assert!(range.contains(r#"<a:lumMod val="60000"/><a:lumOff val="40000"/>"#));
    }

    #[test]
    fn looks_are_effects_and_solids_in_the_order_of_the_schema() {
        let p = Palette::Colorful;
        let [_, style, _, deep] = parts(p, Fill::Deep, Layout::Process);
        let at = |x: &str, what: &str| x.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at(&deep, "<a:gradFill") < at(&deep, "<a:ln ") && deep.contains("<a:outerShdw "));
        assert!(style.contains(r#"<a:effectRef idx="3">"#));
        let [_, style, _, bevel] = parts(p, Fill::Bevel, Layout::Process);
        assert!(at(&bevel, "</a:ln>") < at(&bevel, "<a:scene3d>"));
        assert!(at(&bevel, "</a:scene3d>") < at(&bevel, "<a:sp3d>"));
        assert!(style.contains("<dgm:sp3d><a:bevelT "));
        let [.., flat] = parts(p, Fill::Flat, Layout::List);
        assert!(!flat.contains("<a:ln w="));
    }
}
