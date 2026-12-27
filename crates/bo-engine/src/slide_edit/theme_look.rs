//! What a built-in theme puts on the slide masters besides its colours and fonts: a background
//! (ECMA-376 Part 1, §19.3.1.1 bg), a title colour (§19.3.1.49 titleStyle) and a few shapes
//! behind the placeholders of the master and of its title layout. The drawings are our own; all
//! colours are scheme colours, so colour variants change them too.
//!
//! The shapes carry [`MARK`] in their name: the next theme takes them away again and leaves
//! what the user drew on the master.

use bo_model::slide::{Background, Color, CommonSlideData, Fill, ParaProps, RunProps, ShapeNode};
use serde::Serialize;
use std::fmt::Write as _;

use super::master::{pres_edit, view_targets, Target};
use super::ops::{SlideOp, Tx};
use super::{build, refuse, R};

/// Start of the names of theme shapes.
const MARK: &str = "BlueOffice Theme ";

/// A shape of a look: preset geometry, box as parts of the slide, scheme colour(s), opacity %.
type Decor = (
    &'static str,
    [f64; 4],
    &'static str,
    Option<&'static str>,
    u32,
);

struct Look {
    /// Theme id ([`super::master::THEMES`]).
    id: &'static str,
    /// Scheme colour of the background and, for a gradient downwards, the one it ends in.
    background: (&'static str, Option<&'static str>),
    /// On every slide.
    master: &'static [Decor],
    /// On title slides, over those of the master.
    title: &'static [Decor],
}

// The placeholders of our masters keep 6.9 % at the sides and 5 % at the top free.
const LOOKS: &[Look] = &[
    Look {
        id: "harbor",
        background: ("bg1", None),
        master: &[
            ("rect", [0.0, 0.0, 0.022, 1.0], "accent1", None, 100),
            ("rect", [0.022, 0.0, 0.006, 1.0], "accent2", None, 100),
        ],
        title: &[("rect", [0.028, 0.81, 0.972, 0.07], "tx2", None, 100)],
    },
    Look {
        id: "lotus",
        background: ("bg1", Some("bg2")),
        master: &[
            ("ellipse", [0.9, -0.1, 0.16, 0.284], "accent1", None, 20),
            ("ellipse", [0.955, 0.06, 0.07, 0.124], "accent2", None, 30),
        ],
        title: &[
            ("ellipse", [-0.12, 0.62, 0.42, 0.747], "accent1", None, 15),
            ("ellipse", [0.1, 0.82, 0.22, 0.391], "accent2", None, 20),
        ],
    },
    Look {
        id: "bamboo",
        background: ("bg1", None),
        master: &[
            ("rect", [0.962, 0.0, 0.009, 1.0], "accent1", None, 100),
            ("rect", [0.976, 0.0, 0.006, 0.72], "accent2", None, 100),
            ("rect", [0.987, 0.0, 0.004, 0.45], "accent3", None, 100),
        ],
        title: &[("rect", [0.0, 0.81, 0.962, 0.012], "accent1", None, 100)],
    },
    Look {
        id: "ember",
        background: ("bg2", None),
        master: &[(
            "rect",
            [0.0, 0.0, 1.0, 0.024],
            "accent1",
            Some("accent2"),
            100,
        )],
        title: &[(
            "rect",
            [0.0, 0.81, 1.0, 0.08],
            "accent1",
            Some("accent2"),
            100,
        )],
    },
    Look {
        id: "slate",
        background: ("bg1", None),
        master: &[
            ("rect", [0.0, 0.0, 1.0, 0.008], "accent2", None, 100),
            ("rect", [0.0, 0.0, 0.069, 0.024], "accent1", None, 100),
        ],
        title: &[
            ("rect", [0.069, 0.81, 0.862, 0.006], "accent2", None, 100),
            ("rect", [0.069, 0.81, 0.12, 0.018], "accent3", None, 100),
        ],
    },
    Look {
        id: "tide",
        background: ("bg1", None),
        master: &[
            ("rect", [0.0, 0.976, 1.0, 0.024], "accent1", None, 100),
            ("rect", [0.0, 0.964, 0.62, 0.012], "accent2", None, 60),
            ("rect", [0.0, 0.952, 0.34, 0.012], "accent3", None, 60),
        ],
        title: &[
            ("wave", [-0.04, 0.8, 1.08, 0.17], "accent2", None, 35),
            ("wave", [-0.08, 0.85, 1.16, 0.18], "accent1", None, 85),
        ],
    },
    Look {
        id: "lantern",
        background: ("bg1", Some("bg2")),
        master: &[
            ("rect", [0.0, 0.0, 0.012, 1.0], "accent1", None, 100),
            ("ellipse", [0.935, 0.03, 0.045, 0.08], "accent2", None, 70),
        ],
        title: &[
            ("ellipse", [0.8, 0.06, 0.12, 0.213], "accent2", None, 45),
            ("ellipse", [0.73, 0.16, 0.06, 0.107], "accent3", None, 55),
            ("rect", [0.012, 0.82, 0.988, 0.01], "accent1", None, 100),
        ],
    },
    Look {
        id: "granite",
        background: ("bg1", None),
        master: &[
            ("rect", [0.0, 0.0, 1.0, 0.018], "tx2", None, 100),
            ("rect", [0.931, 0.018, 0.035, 0.03], "accent3", None, 100),
        ],
        title: &[
            ("rect", [0.0, 0.8, 0.5, 0.012], "tx2", None, 100),
            ("rect", [0.5, 0.8, 0.5, 0.012], "accent3", None, 100),
        ],
    },
    Look {
        id: "meadow",
        background: ("bg2", None),
        master: &[
            ("rtTriangle", [0.0, 0.86, 0.1, 0.14], "accent1", None, 80),
            ("rtTriangle", [0.0, 0.9, 0.16, 0.1], "accent2", None, 60),
        ],
        title: &[
            ("ellipse", [-0.1, 0.84, 0.7, 0.5], "accent2", None, 55),
            ("ellipse", [0.35, 0.87, 0.8, 0.5], "accent1", None, 80),
        ],
    },
    Look {
        id: "ocean",
        background: ("bg1", Some("bg2")),
        master: &[("wave", [-0.04, 0.95, 1.08, 0.08], "accent2", None, 45)],
        title: &[
            ("wave", [-0.06, 0.78, 1.12, 0.16], "accent2", None, 40),
            ("wave", [-0.02, 0.84, 1.08, 0.2], "accent1", None, 85),
        ],
    },
    Look {
        id: "sunset",
        background: ("bg1", Some("bg2")),
        master: &[(
            "rect",
            [0.0, 0.97, 1.0, 0.03],
            "accent4",
            Some("accent2"),
            100,
        )],
        title: &[
            ("ellipse", [0.72, 0.62, 0.2, 0.356], "accent2", None, 70),
            (
                "rect",
                [0.0, 0.82, 1.0, 0.18],
                "accent4",
                Some("accent1"),
                100,
            ),
        ],
    },
];

/// The fill of a decor or background (§20.1.8.54 solidFill, §20.1.8.33 gradFill).
fn fill_xml(from: &str, to: Option<&str>, opacity: u32, angle: u32) -> String {
    let clr = |c: &str| {
        let alpha = if opacity < 100 {
            format!(r#"<a:alpha val="{}"/>"#, opacity * 1000)
        } else {
            String::new()
        };
        format!(r#"<a:schemeClr val="{c}">{alpha}</a:schemeClr>"#)
    };
    match to {
        None => format!("<a:solidFill>{}</a:solidFill>", clr(from)),
        Some(to) => format!(
            r#"<a:gradFill rotWithShape="1"><a:gsLst><a:gs pos="0">{}</a:gs><a:gs pos="100000">{}</a:gs></a:gsLst><a:lin ang="{angle}" scaled="0"/></a:gradFill>"#,
            clr(from),
            clr(to)
        ),
    }
}

fn background(look: &Look) -> Option<Background> {
    let (from, to) = look.background;
    Some(Background::Props {
        fill: match to {
            None => Fill::Solid(Color::scheme(from)),
            Some(_) => bo_drawingml::props::parse_fill(&build::parse(&fill_xml(
                from, to, 100, 5_400_000,
            ))?)?,
        },
        shade_to_title: None,
        extra: Vec::new(),
    })
}

fn is_ours(n: &ShapeNode) -> bool {
    n.nv().is_some_and(|nv| nv.name.starts_with(MARK))
}

/// Takes the shapes of an earlier look away; whether there were any.
fn strip(d: &mut CommonSlideData) -> bool {
    let n = d.shapes.len();
    d.shapes.retain(|s| !is_ours(s));
    d.shapes.len() != n
}

/// The shapes of `decor` behind the others.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn add(d: &mut CommonSlideData, decor: &[Decor], (cx, cy): (i64, i64)) -> R<()> {
    let mut id = d.tree_nv.id.max(1);
    bo_pptx::visit(&d.shapes, &mut |n| id = id.max(n.nv().map_or(0, |v| v.id)));
    let mut nodes = Vec::new();
    for (i, (geometry, [x, y, w, h], from, to, opacity)) in decor.iter().enumerate() {
        let part = |v: f64, of: i64| (v * of as f64).round() as i64;
        let mut xml = String::new();
        let _ = write!(
            xml,
            concat!(
                r#"<p:sp><p:nvSpPr><p:cNvPr id="{}" name="{}{}"/><p:cNvSpPr/><p:nvPr userDrawn="1"/></p:nvSpPr>"#,
                r#"<p:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#,
                r#"<a:prstGeom prst="{}"><a:avLst/></a:prstGeom>{}<a:ln><a:noFill/></a:ln></p:spPr></p:sp>"#
            ),
            id.saturating_add(1 + i as u32),
            MARK,
            i + 1,
            part(*x, cx),
            part(*y, cy),
            part(*w, cx),
            part(*h, cy),
            geometry,
            fill_xml(from, *to, *opacity, 0),
        );
        match build::parse(&xml) {
            Some(el) => nodes.push(bo_pptx::parse_node(&el)),
            None => return refuse("build"),
        }
    }
    d.shapes.splice(0..0, nodes);
    Ok(())
}

/// A master (`title` false) or title layout with the look; `None` only takes the earlier look
/// away. `keep_background`: the new theme brought one.
fn restyle(
    d: &mut CommonSlideData,
    look: Option<&Look>,
    title: bool,
    size: (i64, i64),
    keep_background: bool,
) -> R<()> {
    let had = strip(d);
    if let Some(l) = look {
        add(d, if title { l.title } else { l.master }, size)?;
        if !title {
            d.background = background(l);
        }
    } else if had && !title && !keep_background {
        d.background = Some(Background::Ref {
            idx: 1001,
            color: Some(Color::scheme("bg1")),
        });
    }
    Ok(())
}

/// The masters `m` (or `all`) and their title layouts in the look of the built-in theme `id`;
/// `None`: a theme from a file, which takes an earlier look away. `view`: the master view is
/// open, where masters and layouts are the slides.
pub(super) fn put(
    tx: &mut Tx<'_>,
    id: Option<&str>,
    m: usize,
    all: bool,
    view: bool,
    keep_background: bool,
) -> R<()> {
    let look = id.and_then(|id| LOOKS.iter().find(|l| l.id == id));
    let size = (tx.pres.slide_size.cx, tx.pres.slide_size.cy);
    let is_title = |kind: Option<&String>| kind.is_some_and(|k| k == "title");
    if view {
        for (i, t) in view_targets(tx.pres).into_iter().enumerate() {
            let title =
                match t {
                    Target::Master(x) if all || x == m => false,
                    Target::Layout(l)
                        if tx.pres.layouts.get(l).is_some_and(|l| {
                            (all || l.master == m) && is_title(l.kind.as_ref())
                        }) =>
                    {
                        true
                    }
                    _ => continue,
                };
            let Some(old) = tx.pres.slides.get(i).cloned() else {
                return refuse("noMaster");
            };
            let mut new = old.clone();
            restyle(&mut new.data, look, title, size, keep_background)?;
            if new != old {
                tx.op(SlideOp::Slides {
                    index: i,
                    remove: vec![old],
                    insert: vec![new],
                })?;
            }
        }
    }
    pres_edit(tx, |p| {
        for (i, x) in p.masters.iter_mut().enumerate() {
            if !all && i != m {
                continue;
            }
            if !view {
                restyle(&mut x.data, look, false, size, keep_background)?;
            }
            if look.is_some() {
                let level = x.text_styles.title.get_or_insert_default().levels[0]
                    .get_or_insert_with(ParaProps::default);
                level.def_rpr.get_or_insert_with(RunProps::default).fill =
                    Some(Fill::Solid(Color::scheme("tx2")));
            }
        }
        if !view {
            for l in &mut p.layouts {
                if (all || l.master == m) && is_title(l.kind.as_ref()) {
                    restyle(&mut l.data, look, true, size, keep_background)?;
                }
            }
        }
        Ok(())
    })
}

/// A shape of the preview of a theme: its box in percent of the slide.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DecorOut {
    /// An ellipse rather than a rectangle.
    pub round: bool,
    /// The preset of any other shape (§20.1.10.56 ST_ShapeType).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<&'static str>,
    /// Left, top, width and height.
    pub rect: [f64; 4],
    /// `RRGGBB`.
    pub color: String,
    /// The colour a gradient to the right ends in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Percent.
    pub opacity: u32,
}

/// The title slide of theme `id` for the gallery: background, its end colour and shapes;
/// `rgb` gives a slot of the theme's colour scheme.
pub(super) fn preview(
    id: &str,
    rgb: &dyn Fn(&str) -> String,
) -> (Option<[String; 2]>, Vec<DecorOut>) {
    let Some(l) = LOOKS.iter().find(|l| l.id == id) else {
        return (None, Vec::new());
    };
    let (from, to) = l.background;
    let decor = l
        .master
        .iter()
        .chain(l.title)
        .map(|(geometry, r, from, to, opacity)| DecorOut {
            round: *geometry == "ellipse",
            shape: (!matches!(*geometry, "ellipse" | "rect")).then_some(*geometry),
            rect: r.map(|v| (v * 1000.0).round() / 10.0),
            color: rgb(from),
            to: to.map(rgb),
            opacity: *opacity,
        })
        .collect();
    (Some([rgb(from), rgb(to.unwrap_or(from))]), decor)
}
