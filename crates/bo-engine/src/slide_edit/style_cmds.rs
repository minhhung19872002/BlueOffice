//! Commands of the ribbon that give the selection, a slide or the theme a ready-made look:
//!
//! - `quickStyle`: a shape style of the Quick Styles gallery. A theme style is a §19.3.1.46
//!   `p:style` (references into the theme's §20.1.4.1.14 fmtScheme: §20.1.4.2.19 lnRef,
//!   §20.1.4.2.10 fillRef, §20.1.4.2.8 effectRef, §20.1.4.1.17 fontRef); a preset adds its own
//!   fill and outline. The shape's own fill, outline and effects go, as they would hide it;
//! - `themeEffects`: the theme's §20.1.4.1.12 effectStyleLst from a BlueOffice effect set;
//! - `insertWordArt` / `wordArtStyle`: text with a ready-made fill, outline and shadow
//!   (§21.1.2.3.9 rPr);
//! - `styleGallery`: what the galleries show, in the colours of the slide's theme;
//! - `resetSlide` ([`super::reset`]) and `textToSmartArt` / `picturesToSmartArt` ([`super::to_smartart`]).
//!
//! Which styles are offered, and their values, are BlueOffice's own choices. Each command is
//! one undoable step.

use super::geom::{place_slide, EMU_PT};
use super::ops::{SlideOp, Tx};
use super::shape_paint::{self, EffectKind, PaintEffect, PaintFill, PaintLine, PaintTextBox};
use super::{build, insert_top, master, next_shape_id, node_clone, place_new, refuse, selected};
use super::{EditError, Outcome, Rect, SlideEditResult, SlideSel, R};
use crate::design::EFFECT_SETS;
use crate::{Engine, EngineError};
use bo_drawingml::color::{resolve, ColorContext, Rgba};
use bo_drawingml::dom::El;
use bo_drawingml::text::rpr_key;
use bo_model::slide::{
    Color, ColorMod, Effect, Extra, Fill, FontRef, GradientFill, GradientShade, GradientStop, Line,
    Paragraph, Presentation, RunProps, ShapeNode, ShapeProps, ShapeStyle, StyleRef, TextBody,
    Theme, XmlElement,
};
use bo_pptx::inherit::{clr_map_of, theme_of, Level};
use serde::{Deserialize, Serialize};

/// A command of this module (JSON bridge, ADR-0008).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StyleCommand {
    /// Read-only: the galleries in the theme of the current slide → `styleGallery`.
    StyleGallery,
    /// Shape style `style` (row × [`COLUMNS`] + column) for the selected shapes.
    QuickStyle {
        /// Index in the gallery.
        style: usize,
    },
    /// Another preset outline for the selected shapes and pictures.
    ChangeShape {
        /// §20.1.10.56 ST_ShapeType.
        preset: String,
    },
    /// Effect set `id` ([`EFFECT_SETS`]) for the theme of the current slide's master.
    ThemeEffects {
        /// Effect set.
        id: String,
        /// Every master.
        #[serde(default)]
        all: bool,
    },
    /// A new WordArt with `text`, in the middle of the slide or in `rect`.
    InsertWordArt {
        /// WordArt style.
        style: usize,
        /// Its text.
        text: String,
        /// Where (points).
        #[serde(default)]
        rect: Option<Rect>,
    },
    /// WordArt style for the text of the selected shapes (`None`: clear it).
    WordArtStyle {
        /// WordArt style.
        #[serde(default)]
        style: Option<usize>,
    },
    /// Slides back to their layout (default: the current slide).
    ResetSlide {
        /// Slide indices.
        #[serde(default)]
        slides: Option<Vec<usize>>,
    },
    /// The selected shape's text as a SmartArt in its place.
    TextToSmartArt {
        /// SmartArt layout name.
        layout: String,
        /// Colours of the diagram.
        #[serde(default)]
        colors: Option<String>,
        /// Look of the diagram.
        #[serde(default)]
        style: Option<String>,
    },
    /// The selected pictures as a SmartArt in their place, an entry for each.
    PicturesToSmartArt {
        /// SmartArt layout name (one that shows pictures).
        layout: String,
        /// Colours of the diagram.
        #[serde(default)]
        colors: Option<String>,
        /// Look of the diagram.
        #[serde(default)]
        style: Option<String>,
    },
    /// Read-only: the typefaces of the deck → `fontsUsed`.
    FontsUsed,
    /// One typeface for another in the whole deck.
    ReplaceFont {
        /// Typeface to replace.
        from: String,
        /// Its replacement.
        to: String,
    },
    /// Read-only: fill, outline and box of the selected shape → `shapeFormat`.
    ShapeFormat,
    /// Size, position and rotation of the selected shape.
    SetShapeBox {
        /// The new box.
        #[serde(rename = "box")]
        to: super::shape_box::ShapeBox,
    },
    /// Read-only: colours and patterns of the pickers → `paintPalette`.
    PaintPalette,
    /// Read-only: how the layouts look → `layoutPreviews`.
    LayoutPreviews,
    /// Fill of the selected shapes.
    SetShapeFill {
        /// The fill.
        fill: PaintFill,
    },
    /// Outline of the selected shapes.
    SetShapeLine {
        /// What changes of it.
        line: PaintLine,
    },
    /// An effect of the selected shapes, added or changed.
    SetShapeEffect {
        /// The effect.
        effect: PaintEffect,
    },
    /// An effect of the selected shapes removed.
    ClearShapeEffect {
        /// Which one.
        effect: EffectKind,
    },
    /// Fill and outline of the text of the selected shapes.
    SetTextPaint {
        /// Fill.
        #[serde(default)]
        fill: Option<PaintFill>,
        /// Outline.
        #[serde(default)]
        line: Option<PaintLine>,
    },
    /// Text box of the selected shapes.
    SetTextBox {
        /// What changes of it.
        to: PaintTextBox,
    },
    /// Read-only: the fill behind the objects of the slide → `backgroundFormat`.
    BackgroundFormat,
    /// Fill behind the objects of the slide.
    SetBackgroundPaint {
        /// The fill.
        fill: PaintFill,
        /// Every slide.
        #[serde(default)]
        all: bool,
    },
    /// Read-only: the textures of the fill pickers → `textures`.
    Textures,
    /// Keep the proportions of the selected objects, or not.
    SetLockAspect {
        /// Keep them.
        on: bool,
    },
    /// 3-D look of the selected shapes.
    SetThreeD {
        /// What changes of it.
        to: super::solid::ThreeD,
    },
    /// The selected shapes flat again.
    ResetThreeD {
        /// Only the angles and the perspective.
        #[serde(default)]
        rotation: bool,
    },
    /// The selected objects turned by `degrees`, clockwise.
    TurnShapes {
        /// How far.
        degrees: f64,
    },
    /// The selected objects mirrored.
    FlipShapes {
        /// Left to right (else top to bottom).
        horizontal: bool,
    },
    /// The selected object into the empty placeholder `id`.
    FillPlaceholder {
        /// Shape id of the placeholder.
        id: u32,
    },
}

/// Command names of [`StyleCommand`].
pub const COMMANDS: &[&str] = &[
    "styleGallery",
    "quickStyle",
    "changeShape",
    "themeEffects",
    "insertWordArt",
    "wordArtStyle",
    "resetSlide",
    "textToSmartArt",
    "picturesToSmartArt",
    "fontsUsed",
    "replaceFont",
    "shapeFormat",
    "setShapeBox",
    "paintPalette",
    "layoutPreviews",
    "setShapeFill",
    "setShapeLine",
    "setShapeEffect",
    "clearShapeEffect",
    "setTextPaint",
    "setTextBox",
    "fillPlaceholder",
    "backgroundFormat",
    "setBackgroundPaint",
    "textures",
    "setLockAspect",
    "setThreeD",
    "resetThreeD",
    "turnShapes",
    "flipShapes",
];

impl StyleCommand {
    /// The command when `json` is one of this module's; an error when its fields are wrong.
    pub fn parse(json: &str) -> Option<crate::Result<StyleCommand>> {
        #[derive(Deserialize)]
        struct Name {
            cmd: String,
        }
        let n: Name = serde_json::from_str(json).ok()?;
        COMMANDS
            .contains(&n.cmd.as_str())
            .then(|| serde_json::from_str(json).map_err(|e| EngineError::BadCommand(e.to_string())))
    }
}

// ---------------------------------------------------------------------------
// Quick Styles
// ---------------------------------------------------------------------------

/// Columns of the gallery: the theme's dark colour and its six accents.
pub const COLUMNS: [&str; 7] = [
    "dk1", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6",
];
/// Rows of theme styles; the rows after them are presets.
pub const THEME_ROWS: usize = 6;
/// All rows.
pub const ROWS: usize = 9;

fn with_mod(name: &str, m: &str, val: i32) -> Color {
    let mut c = Color::scheme(name);
    c.mods.push(ColorMod {
        name: m.to_owned(),
        val: Some(val),
    });
    c
}

/// The style of gallery entry `i`: the shape style and, for a preset, its own fill and outline.
fn quick_style(i: usize) -> Option<(ShapeStyle, Option<Fill>, Option<Line>)> {
    let (row, col) = (i / COLUMNS.len(), COLUMNS[i % COLUMNS.len()]);
    let plain = || Color::scheme(col);
    let of = |ln: (u32, Color), fill: (u32, Color), effect: u32, text: &str| ShapeStyle {
        ln_ref: StyleRef {
            idx: ln.0,
            color: Some(ln.1),
        },
        fill_ref: StyleRef {
            idx: fill.0,
            color: Some(fill.1),
        },
        effect_ref: StyleRef {
            idx: effect,
            color: Some(plain()),
        },
        font_ref: FontRef {
            idx: "minor".into(),
            color: Some(Color::scheme(text)),
        },
    };
    let no_line = || Line {
        fill: Some(Fill::None),
        ..Line::default()
    };
    let style = match row {
        // Outline in the colour on a light fill.
        0 => of((2, plain()), (1, Color::scheme("lt1")), 0, "dk1"),
        // Filled, with a darker outline.
        1 => of((2, with_mod(col, "shade", 50_000)), (1, plain()), 0, "lt1"),
        // Filled, with a light outline.
        2 => of((3, Color::scheme("lt1")), (1, plain()), 1, "lt1"),
        // Subtle, moderate and intense: the theme's fill and effect styles.
        // (Light text on the dark colour: the theme shades it only a little.)
        3 => {
            let text = if col == "dk1" { "lt1" } else { "dk1" };
            of((1, plain()), (2, plain()), 1, text)
        }
        4 => of((0, plain()), (1, plain()), 2, "lt1"),
        5 => of((0, plain()), (3, plain()), 3, "lt1"),
        // Presets: outline only; see-through fill; shaded from light to dark.
        6 => {
            let s = of((2, plain()), (0, plain()), 0, "dk1");
            return Some((s, Some(Fill::None), None));
        }
        7 => {
            let s = of((0, plain()), (1, plain()), 0, "dk1");
            let fill = Fill::Solid(with_mod(col, "alpha", 50_000));
            return Some((s, Some(fill), Some(no_line())));
        }
        8 => {
            let s = of((0, plain()), (1, plain()), 0, "lt1");
            let stop = |pos, color| GradientStop { pos, color };
            // §20.1.8.33 gradFill from top to bottom.
            let fill = Fill::Gradient(GradientFill {
                stops: vec![
                    stop(0, with_mod(col, "tint", 70_000)),
                    stop(100_000, with_mod(col, "shade", 75_000)),
                ],
                shade: Some(GradientShade::Linear {
                    ang: 5_400_000,
                    scaled: Some(false),
                }),
                rot_with_shape: Some(true),
                ..GradientFill::default()
            });
            return Some((s, Some(fill), Some(no_line())));
        }
        _ => return None,
    };
    Some((style, None, None))
}

/// Give a shape, or every shape of a group, quick style `i`; false when nothing can take it.
fn style_node(n: &mut ShapeNode, i: usize) -> bool {
    let Some((style, fill, line)) = quick_style(i) else {
        return false;
    };
    let clear = |p: &mut ShapeProps| {
        p.fill = fill.clone();
        p.line = line.clone();
        p.effects = None;
        p.extra
            .retain(|x| !matches!(x.xml.local(), "scene3d" | "sp3d" | "effectDag"));
    };
    match n {
        ShapeNode::Shape(s) => {
            clear(&mut s.props);
            s.style = Some(style);
            true
        }
        ShapeNode::Connector(c) => {
            // A line keeps its arrow ends; a light outline would not be seen on the slide.
            let ends = c
                .props
                .line
                .as_ref()
                .map(|l| (l.head.clone(), l.tail.clone()));
            clear(&mut c.props);
            c.props.fill = None;
            c.props.line = ends
                .filter(|e| e.0.is_some() || e.1.is_some())
                .map(|(head, tail)| Line {
                    head,
                    tail,
                    ..Line::default()
                });
            let mut st = style;
            st.ln_ref.idx = st.ln_ref.idx.max(1);
            st.ln_ref.color = Some(Color::scheme(COLUMNS[i % COLUMNS.len()]));
            c.style = Some(st);
            true
        }
        ShapeNode::Group(g) => {
            g.children
                .iter_mut()
                // Every child, not only up to the first that changed.
                .filter_map(|c| style_node(c, i).then_some(()))
                .count()
                > 0
        }
        _ => false,
    }
}

fn paths(tx: &Tx<'_>, sel: &SlideSel) -> R<Vec<Vec<usize>>> {
    let placed = place_slide(tx.pres, sel.slide);
    let v: Vec<Vec<usize>> = selected(&placed, &sel.ids)
        .iter()
        .map(|p| p.path.clone())
        .collect();
    if v.is_empty() {
        return refuse("noSelection");
    }
    Ok(v)
}

/// Change every selected node through `f`; refuses when it applies to none of them.
fn each_node(tx: &mut Tx<'_>, sel: &SlideSel, f: impl Fn(&mut ShapeNode) -> bool) -> R<()> {
    let mut any = false;
    for p in paths(tx, sel)? {
        let mut n = node_clone(tx.pres, sel.slide, &p)?;
        if f(&mut n) {
            tx.replace_node(sel.slide, &p, n)?;
            any = true;
        }
    }
    if any {
        Ok(())
    } else {
        refuse("noSelection")
    }
}

fn cmd_quick_style(tx: &mut Tx<'_>, sel: &SlideSel, i: usize) -> R<()> {
    if quick_style(i).is_none() {
        return refuse("badPreset");
    }
    each_node(tx, sel, |n| style_node(n, i))
}

/// §20.1.9.18 prstGeom with its own adjust values in place of the outline; box, text and formatting
/// stay.
fn cmd_change_shape(tx: &mut Tx<'_>, sel: &SlideSel, preset: &str) -> R<()> {
    if bo_drawingml::preset(preset).is_none() {
        return refuse("badPreset");
    }
    let new = bo_model::slide::Geometry::Preset {
        name: preset.to_owned(),
        av: Vec::new(),
    };
    each_node(tx, sel, |n| {
        let props = match n {
            ShapeNode::Shape(s) => &mut s.props,
            ShapeNode::Picture(p) => &mut p.props,
            _ => return false,
        };
        props.geometry = Some(new.clone());
        true
    })
}

// ---------------------------------------------------------------------------
// Theme effects
// ---------------------------------------------------------------------------

/// The three effect styles of an effect set (§20.1.4.1.11 effectStyle, subtle to intense).
fn effect_styles(lists: &[&str; 3]) -> Option<Vec<XmlElement>> {
    lists
        .iter()
        .map(|l| {
            build::parse(&format!(
                "<a:effectStyle><a:effectLst>{l}</a:effectLst></a:effectStyle>"
            ))
        })
        .collect()
}

fn cmd_theme_effects(tx: &mut Tx<'_>, sel: &SlideSel, view: bool, id: &str, all: bool) -> R<()> {
    let (_, name, lists) = EFFECT_SETS
        .iter()
        .find(|(k, ..)| *k == id)
        .ok_or(EditError::Refused("noTheme"))?;
    let styles = effect_styles(lists).ok_or(EditError::Refused("noTheme"))?;
    let m = master::current_master(tx.pres, sel, view).ok_or(EditError::Refused("noMaster"))?;
    master::pres_edit(tx, |p| {
        for t in master::themes_to_edit(p, m, all) {
            let f = &mut p.themes[t].formats;
            f.name = Some((*name).to_owned());
            f.effect_styles.clone_from(&styles);
        }
        Ok(())
    })
}

/// The effect set a theme uses, when it is one of ours.
fn effect_set_of(t: &Theme) -> Option<&'static str> {
    EFFECT_SETS
        .iter()
        .find(|(_, name, lists)| {
            t.formats.name.as_deref() == Some(*name)
                && effect_styles(lists).is_some_and(|s| s == t.formats.effect_styles)
        })
        .map(|(id, ..)| *id)
}

// ---------------------------------------------------------------------------
// WordArt
// ---------------------------------------------------------------------------

/// Fill of a WordArt style: theme colours with an optional transform.
enum Paint {
    None,
    Solid(&'static str),
    /// From a tint to a shade of one colour, top to bottom.
    Shaded(&'static str),
    /// From one colour to another, left to right.
    Blend(&'static str, &'static str),
}

/// A WordArt style: fill, outline (colour, points) and shadow (distance in points, alpha %).
type WordArt = (Paint, Option<(&'static str, f64)>, Option<(f64, i32)>);

/// The WordArt gallery, five in a row (BlueOffice's own styles).
const WORD_ART: &[WordArt] = &[
    // Plain fills.
    (Paint::Solid("tx1"), None, Some((2.0, 40))),
    (Paint::Solid("accent1"), None, Some((2.0, 40))),
    (Paint::Solid("accent2"), None, Some((2.0, 40))),
    (Paint::Solid("accent4"), None, Some((2.0, 40))),
    (Paint::Solid("accent6"), None, Some((2.0, 40))),
    // Outlined.
    (Paint::Solid("bg1"), Some(("accent1", 1.0)), None),
    (Paint::Solid("bg1"), Some(("accent2", 1.0)), None),
    (Paint::Solid("bg1"), Some(("accent5", 1.0)), None),
    (Paint::None, Some(("tx1", 1.25)), None),
    (Paint::None, Some(("accent1", 1.25)), None),
    // Shaded.
    (Paint::Shaded("accent1"), None, None),
    (Paint::Shaded("accent2"), None, None),
    (Paint::Shaded("accent3"), None, None),
    (Paint::Shaded("accent5"), None, None),
    (Paint::Shaded("tx1"), None, None),
    // Blended, outlined and lifted.
    (Paint::Blend("accent1", "accent2"), None, None),
    (Paint::Blend("accent4", "accent6"), None, None),
    (Paint::Solid("accent1"), Some(("bg1", 1.5)), Some((3.0, 50))),
    (Paint::Solid("accent2"), Some(("bg1", 1.5)), Some((3.0, 50))),
    (
        Paint::Shaded("accent6"),
        Some(("tx1", 0.75)),
        Some((3.0, 40)),
    ),
];

/// Font size of a new WordArt (points).
const WORD_ART_SIZE: f64 = 54.0;

/// How many WordArt styles there are.
pub(crate) const WORD_ART_STYLES: usize = WORD_ART.len();

fn linear(from: Color, to: Color, ang: i32) -> Fill {
    Fill::Gradient(GradientFill {
        stops: vec![
            GradientStop {
                pos: 0,
                color: from,
            },
            GradientStop {
                pos: 100_000,
                color: to,
            },
        ],
        shade: Some(GradientShade::Linear {
            ang,
            scaled: Some(false),
        }),
        ..GradientFill::default()
    })
}

fn paint_fill(p: &Paint) -> Fill {
    match p {
        Paint::None => Fill::None,
        Paint::Solid(c) => Fill::Solid(Color::scheme(c)),
        Paint::Shaded(c) => linear(
            with_mod(c, "tint", 60_000),
            with_mod(c, "shade", 80_000),
            5_400_000,
        ),
        Paint::Blend(a, b) => linear(Color::scheme(a), Color::scheme(b), 0),
    }
}

/// The §20.1.8.26 effectLst of a run with a shadow (distance in points, opacity in %).
fn text_effects(shadow: Option<(f64, i32)>) -> Option<Extra> {
    let (dist, alpha) = shadow?;
    // §20.1.8.49 outerShdw down and to the right.
    let xml = El::new("a:effectLst")
        .child(
            El::new("a:outerShdw")
                .a("blurRad", 25_400)
                .a("dist", (dist * EMU_PT).round() as i64)
                .a("dir", 2_700_000)
                .a("algn", "tl")
                .child(
                    El::new("a:srgbClr")
                        .a("val", "000000")
                        .child(El::new("a:alpha").a("val", alpha * 1000).done())
                        .done(),
                )
                .done(),
        )
        .done();
    Some(Extra {
        key: rpr_key("a:effectLst"),
        xml,
    })
}

/// Give run properties WordArt style `w` (`None`: take fill, outline and effects away).
fn word_art_run(rp: &mut RunProps, w: Option<&WordArt>) {
    rp.extra
        .retain(|e| !matches!(e.xml.local(), "effectLst" | "effectDag"));
    rp.fill = w.map(|w| paint_fill(&w.0));
    // §20.1.2.2.24 ln of the glyphs.
    rp.line = w.and_then(|w| w.1).map(|(c, pt)| Line {
        w: Some((pt * EMU_PT).round() as i64),
        fill: Some(Fill::Solid(Color::scheme(c))),
        ..Line::default()
    });
    if let Some(x) = w.and_then(|w| text_effects(w.2)) {
        rp.extra.push(x);
        rp.extra.sort_by_key(|e| e.key);
    }
}

/// Give text WordArt style `style` (`None`: cleared).
pub(super) fn word_art_text(tb: &mut bo_model::slide::TextBody, style: Option<usize>) -> R<()> {
    let w = match style {
        Some(i) => Some(WORD_ART.get(i).ok_or(EditError::Refused("badPreset"))?),
        None => None,
    };
    super::effects::each_rpr(tb, &mut |rp| word_art_run(rp, w));
    Ok(())
}

fn word_art_node(n: &mut ShapeNode, w: Option<&WordArt>) -> bool {
    match n {
        ShapeNode::Shape(s) => {
            // A shape without text keeps the look for the text it gets.
            let tb = s.text.get_or_insert_with(|| TextBody {
                paragraphs: vec![Paragraph::default()],
                ..TextBody::default()
            });
            super::effects::each_rpr(tb, &mut |rp| word_art_run(rp, w));
            true
        }
        ShapeNode::Group(g) => {
            g.children
                .iter_mut()
                .filter_map(|c| word_art_node(c, w).then_some(()))
                .count()
                > 0
        }
        _ => false,
    }
}

fn cmd_word_art(tx: &mut Tx<'_>, sel: &SlideSel, style: Option<usize>) -> R<()> {
    let w = match style {
        Some(i) => Some(WORD_ART.get(i).ok_or(EditError::Refused("badPreset"))?),
        None => None,
    };
    each_node(tx, sel, |n| word_art_node(n, w))
}

fn cmd_insert_word_art(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    style: usize,
    text: &str,
    rect: Option<Rect>,
) -> R<()> {
    let w = WORD_ART.get(style).ok_or(EditError::Refused("badPreset"))?;
    if text.trim().is_empty() {
        return refuse("emptyText");
    }
    let lines = text.lines().count().max(1) as f64;
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1) as f64;
    let (sw, _) = super::slide_size(tx.pres);
    // About 0.55 em a letter: one line on the slide where it fits.
    let width = (longest * WORD_ART_SIZE * 0.55 + 30.0).min(sw * 0.95);
    let r = place_new(tx.pres, rect, width, lines * WORD_ART_SIZE * 1.2 + 8.0);
    let id = next_shape_id(tx.pres, sel.slide);
    let mut node =
        build::text_box(id, text, r.x, r.y, r.w, r.h).ok_or(EditError::Refused("build"))?;
    if let ShapeNode::Shape(s) = &mut node {
        s.nv.name = format!("WordArt {id}");
        if let Some(tb) = s.text.as_mut() {
            for p in &mut tb.paragraphs {
                p.props.get_or_insert_with(Default::default).algn = Some("ctr".into());
            }
            super::effects::each_rpr(tb, &mut |rp| {
                rp.sz = Some((WORD_ART_SIZE * 100.0) as i32);
                rp.b = Some(true);
            });
        }
    }
    word_art_node(&mut node, Some(w));
    insert_top(tx, sel, Some(node))
}

// ---------------------------------------------------------------------------
// What the galleries show
// ---------------------------------------------------------------------------

/// A look drawn by a gallery tile. Colours are `#RRGGBBAA`.
#[derive(Debug, Clone, PartialEq, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// Fill: none, one colour, or the ends of a gradient.
    pub fill: Vec<String>,
    /// The gradient runs from left to right (else top to bottom).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub across: bool,
    /// Outline colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    /// Outline width (points).
    pub line_width: f64,
    /// Text colour (shape styles).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Shadow: right, down, blur (points) and colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow: Option<(f64, f64, f64, String)>,
    /// Glow: radius (points) and colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub glow: Option<(f64, String)>,
    /// The shadow falls inside.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inset: bool,
    /// Mirrored below.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reflection: bool,
}

/// An effect set of Design › Effects: its moderate and intense effects on an accent shape.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectChoice {
    /// Id for `themeEffects`.
    pub id: &'static str,
    /// Moderate, then intense.
    pub looks: [Look; 2],
}

/// Answer of `styleGallery`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleGalleryOut {
    /// Shape styles, row by row.
    pub quick: Vec<Look>,
    /// Columns of a row.
    pub columns: usize,
    /// Rows of theme styles (presets follow).
    pub theme_rows: usize,
    /// WordArt styles.
    pub word_art: Vec<Look>,
    /// Theme effect sets.
    pub effects: Vec<EffectChoice>,
    /// The set the theme uses (`None`: effects of its own).
    pub effect: Option<&'static str>,
}

fn css(c: Rgba) -> String {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}{:02x}", b(c.r), b(c.g), b(c.b), b(c.a))
}

fn fill_css(f: &Fill, cx: &ColorContext<'_>) -> (Vec<String>, bool) {
    match f {
        Fill::Solid(c) => (vec![css(resolve(c, cx))], false),
        Fill::Gradient(g) => {
            let ends = [g.stops.first(), g.stops.last()];
            let across = matches!(g.shade, Some(GradientShade::Linear { ang: 0, .. }));
            (
                ends.into_iter()
                    .flatten()
                    .map(|s| css(resolve(&s.color, cx)))
                    .collect(),
                across,
            )
        }
        Fill::Pattern(p) => (p.fg.iter().map(|c| css(resolve(c, cx))).collect(), false),
        Fill::None | Fill::Picture(_) | Fill::Group => (Vec::new(), false),
    }
}

fn add_effects(look: &mut Look, list: &[Effect], cx: &ColorContext<'_>) {
    let pt = |v: Option<i64>| v.unwrap_or(0) as f64 / EMU_PT;
    let attr = |x: &XmlElement, k: &str| x.attr(k).and_then(|v| v.parse::<f64>().ok());
    let polar = |dist: f64, dir: f64| {
        let a = (dir / 60_000.0).to_radians();
        (dist * a.cos(), dist * a.sin())
    };
    for e in list {
        match e {
            Effect::OuterShadow(s) => {
                let (x, y) = polar(pt(s.dist), f64::from(s.dir.unwrap_or(0)));
                let c = s.color.clone().unwrap_or_else(|| Color::srgb(0));
                look.shadow = Some((x, y, pt(s.blur_rad), css(resolve(&c, cx))));
            }
            Effect::Glow(g) => {
                let c = g.color.clone().unwrap_or_else(|| Color::srgb(0));
                look.glow = Some((pt(g.rad), css(resolve(&c, cx))));
            }
            Effect::Other(x) if x.local() == "innerShdw" => {
                let emu = |k: &str| attr(x, k).unwrap_or(0.0) / EMU_PT;
                // The direction names where the shadow falls from.
                let (dx, dy) = polar(emu("dist"), attr(x, "dir").unwrap_or(0.0));
                let c = bo_drawingml::color::find_color(x).unwrap_or_else(|| Color::srgb(0));
                look.shadow = Some((-dx, -dy, emu("blurRad"), css(resolve(&c, cx))));
                look.inset = true;
            }
            Effect::Other(x) if x.local() == "reflection" => look.reflection = true,
            Effect::Other(_) => {}
        }
    }
}

fn shape_look(i: usize, theme: Option<&Theme>, map: &[(String, String)]) -> Option<Look> {
    let (st, fill, line) = quick_style(i)?;
    let base = ColorContext {
        theme,
        clr_map: map,
        ph_clr: None,
    };
    let with = |c: &Option<Color>| ColorContext {
        ph_clr: c.as_ref().map(|c| resolve(c, &base)),
        ..base
    };
    let f = theme.map(|t| &t.formats);
    let at = |i: u32| (i as usize).checked_sub(1);
    let mut look = Look {
        text: st.font_ref.color.as_ref().map(|c| css(resolve(c, &base))),
        ..Look::default()
    };
    let cx = with(&st.fill_ref.color);
    let themed = at(st.fill_ref.idx).and_then(|i| f?.fill_styles.get(i));
    if let Some(fl) = fill.as_ref().or(themed) {
        (look.fill, look.across) = fill_css(fl, &cx);
    }
    if line.is_none() {
        if let Some(l) = at(st.ln_ref.idx).and_then(|i| f?.line_styles.get(i)) {
            let cx = with(&st.ln_ref.color);
            look.line = l
                .fill
                .as_ref()
                .and_then(|x| fill_css(x, &cx).0.into_iter().next());
            look.line_width = l.w.unwrap_or(9_525) as f64 / EMU_PT;
        }
    }
    if let Some(e) = at(st.effect_ref.idx)
        .and_then(|i| f?.effect_styles.get(i))
        .and_then(|e| e.child("a:effectLst"))
    {
        let list = bo_drawingml::props::parse_effects(e);
        add_effects(&mut look, &list, &with(&st.effect_ref.color));
    }
    Some(look)
}

/// What the galleries show on slide `slide`.
pub fn gallery(pres: &Presentation, slide: usize) -> StyleGalleryOut {
    let level = Level::Slide(slide);
    let theme = theme_of(pres, level);
    let map = clr_map_of(pres, level);
    let cx = ColorContext {
        theme,
        clr_map: &map,
        ph_clr: None,
    };
    let word_art = WORD_ART
        .iter()
        .map(|(paint, line, shadow)| {
            let (fill, across) = fill_css(&paint_fill(paint), &cx);
            Look {
                fill,
                across,
                line: line.map(|(c, _)| css(resolve(&Color::scheme(c), &cx))),
                line_width: line.map_or(0.0, |(_, w)| w),
                shadow: shadow.map(|(d, a)| {
                    let k = d / std::f64::consts::SQRT_2;
                    let c = Rgba {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: f64::from(a) / 100.0,
                    };
                    (k, k, 2.0, css(c))
                }),
                ..Look::default()
            }
        })
        .collect();
    let accent = resolve(&Color::scheme("accent1"), &cx);
    let effects = EFFECT_SETS
        .iter()
        .map(|(id, _, lists)| {
            let look = |l: &str| {
                let mut out = Look {
                    fill: vec![css(accent)],
                    ..Look::default()
                };
                if let Some(e) = build::parse(&format!("<a:effectLst>{l}</a:effectLst>")) {
                    let ph = ColorContext {
                        ph_clr: Some(accent),
                        ..cx
                    };
                    add_effects(&mut out, &bo_drawingml::props::parse_effects(&e), &ph);
                }
                out
            };
            EffectChoice {
                id,
                looks: [look(lists[1]), look(lists[2])],
            }
        })
        .collect();
    StyleGalleryOut {
        quick: (0..ROWS * COLUMNS.len())
            .filter_map(|i| shape_look(i, theme, &map))
            .collect(),
        columns: COLUMNS.len(),
        theme_rows: THEME_ROWS,
        word_art,
        effects,
        effect: theme.and_then(effect_set_of),
    }
}

impl Engine {
    /// Run a [`StyleCommand`].
    pub fn slide_style_command(&mut self, cmd: StyleCommand) -> crate::Result<SlideEditResult> {
        let mut out = Outcome::default();
        let wants_fonts = matches!(cmd, StyleCommand::FontsUsed);
        let wants_format = matches!(cmd, StyleCommand::ShapeFormat);
        let wants_palette = matches!(cmd, StyleCommand::PaintPalette);
        let wants_layouts = matches!(cmd, StyleCommand::LayoutPreviews);
        let wants_background = matches!(cmd, StyleCommand::BackgroundFormat);
        let wants_textures = matches!(cmd, StyleCommand::Textures);
        let wants_gallery = matches!(
            cmd,
            StyleCommand::StyleGallery | StyleCommand::ThemeEffects { .. }
        );
        // New part names of a collaborating replica never clash with another's.
        let _salt = build::salt_names(
            self.slide_collab
                .as_ref()
                .map(|c| build::salt_of(c.client_id())),
        );
        {
            let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
            let ed = &mut self.slides;
            ed.clamp(pres);
            let mark = ed.history_mark();
            let any_view = ed.in_any_master_view();
            let view = ed.in_master_view();
            let query = matches!(
                cmd,
                StyleCommand::StyleGallery
                    | StyleCommand::FontsUsed
                    | StyleCommand::ShapeFormat
                    | StyleCommand::PaintPalette
                    | StyleCommand::LayoutPreviews
                    | StyleCommand::BackgroundFormat
                    | StyleCommand::Textures
            );
            if !query {
                ed.text = None;
                ed.table = None;
            }
            match cmd {
                StyleCommand::StyleGallery
                | StyleCommand::FontsUsed
                | StyleCommand::ShapeFormat
                | StyleCommand::PaintPalette
                | StyleCommand::LayoutPreviews
                | StyleCommand::BackgroundFormat
                | StyleCommand::Textures => {}
                StyleCommand::SetThreeD { to } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::solid::cmd_set(tx, sel, &to)
                    });
                }
                StyleCommand::ResetThreeD { rotation } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::solid::cmd_reset(tx, sel, rotation)
                    });
                }
                StyleCommand::SetLockAspect { on } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::shape_box::cmd_lock_aspect(tx, sel, on)
                    });
                }
                StyleCommand::TurnShapes { degrees } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::turn::cmd_turn(tx, sel, degrees)
                    });
                }
                StyleCommand::FlipShapes { horizontal } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::turn::cmd_flip(tx, sel, horizontal)
                    });
                }
                StyleCommand::SetShapeFill { fill } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        shape_paint::cmd_fill(tx, sel, &fill)
                    });
                }
                StyleCommand::SetShapeLine { line } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        shape_paint::cmd_line(tx, sel, &line)
                    });
                }
                StyleCommand::SetShapeEffect { effect } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        shape_paint::cmd_effect(tx, sel, &effect)
                    });
                }
                StyleCommand::ClearShapeEffect { effect } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        shape_paint::cmd_clear_effect(tx, sel, effect)
                    });
                }
                StyleCommand::SetTextPaint { fill, line } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        shape_paint::cmd_text_paint(tx, sel, fill.as_ref(), line.as_ref())
                    });
                }
                StyleCommand::SetTextBox { to } => {
                    let fonts = &mut self.fonts;
                    ed.mutate(pres, &mut out, |tx, sel| {
                        shape_paint::cmd_text_box(tx, sel, &to)?;
                        super::refit_shapes(tx, sel.slide, &sel.ids, fonts)
                    });
                }
                StyleCommand::FillPlaceholder { id } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::fill_placeholder::cmd_fill_placeholder(tx, sel, id)
                    });
                }
                StyleCommand::ReplaceFont { from, to } => {
                    ed.mutate(pres, &mut out, |tx, _| {
                        super::replace_fonts::cmd_replace_font(tx, &from, &to)
                    });
                    out.all = true;
                }
                StyleCommand::SetShapeBox { to } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::shape_box::cmd_set_box(tx, sel, to)
                    });
                }
                StyleCommand::ThemeEffects { .. }
                | StyleCommand::SetBackgroundPaint { .. }
                | StyleCommand::ResetSlide { .. }
                | StyleCommand::TextToSmartArt { .. }
                | StyleCommand::PicturesToSmartArt { .. }
                    if ed.in_page_master_view() =>
                {
                    out.error = Some("masterView".into());
                }
                StyleCommand::SetBackgroundPaint { fill, all } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::background::cmd_background(tx, sel, view, &fill, all)
                    });
                    out.all |= all;
                }
                StyleCommand::QuickStyle { style } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_quick_style(tx, sel, style));
                }
                StyleCommand::ChangeShape { preset } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_change_shape(tx, sel, &preset));
                }
                StyleCommand::ThemeEffects { id, all } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_theme_effects(tx, sel, view, &id, all)
                    });
                    out.all = true;
                }
                StyleCommand::InsertWordArt { style, text, rect } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        cmd_insert_word_art(tx, sel, style, &text, rect)
                    });
                }
                StyleCommand::WordArtStyle { style } => {
                    ed.mutate(pres, &mut out, |tx, sel| cmd_word_art(tx, sel, style));
                }
                StyleCommand::ResetSlide { .. }
                | StyleCommand::TextToSmartArt { .. }
                | StyleCommand::PicturesToSmartArt { .. }
                    if any_view =>
                {
                    out.error = Some("masterView".into());
                }
                StyleCommand::ResetSlide { slides } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        let slides = slides.unwrap_or_else(|| vec![sel.slide]);
                        super::reset::cmd_reset(tx, &slides)
                    });
                }
                StyleCommand::TextToSmartArt {
                    layout,
                    colors,
                    style,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::to_smartart::cmd_text_to_smartart(
                            tx,
                            sel,
                            &layout,
                            (colors.as_deref(), style.as_deref()),
                        )
                    });
                }
                StyleCommand::PicturesToSmartArt {
                    layout,
                    colors,
                    style,
                } => {
                    ed.mutate(pres, &mut out, |tx, sel| {
                        super::to_smartart::cmd_pictures_to_smartart(
                            tx,
                            sel,
                            &layout,
                            (colors.as_deref(), style.as_deref()),
                        )
                    });
                }
            }
            ed.fit_sync(pres, &mut out, &mut self.fonts);
            ed.master_sync(pres, &mut out, mark, false);
            ed.clamp(pres);
        }
        let mut r = self.finish_slide_command(out)?;
        if wants_gallery {
            let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
            r.style_gallery = Some(Box::new(gallery(pres, r.slide)));
        }
        if wants_background {
            let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
            r.background_format = super::background::background_format(pres, r.slide).map(Box::new);
        }
        if wants_layouts {
            r.layout_previews = Some(self.layout_previews()?);
        }
        if wants_textures {
            r.textures = super::textures::textures();
        }
        if wants_fonts || wants_format || wants_palette {
            let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
            if wants_palette {
                r.paint_palette = Some(Box::new(shape_paint::palette(pres, r.slide)));
            } else if wants_fonts {
                r.fonts_used = Some(super::replace_fonts::fonts_used(pres));
            } else {
                r.shape_format =
                    super::shape_box::shape_format(pres, &self.slides.sel, self.slides.table)
                        .map(Box::new);
            }
        }
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }
}

/// Replace a slide as a whole (one op).
pub(super) fn replace_slide(tx: &mut Tx<'_>, index: usize, new: bo_model::slide::Slide) -> R<()> {
    let old = tx
        .pres
        .slides
        .get(index)
        .cloned()
        .ok_or(EditError::Refused("noSlide"))?;
    if old != new {
        tx.op(SlideOp::Slides {
            index,
            remove: vec![old],
            insert: vec![new],
        })?;
    }
    Ok(())
}
