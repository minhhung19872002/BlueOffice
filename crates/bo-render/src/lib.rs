//! Display list: a backend-independent list of drawing commands per page.
//!
//! The web canvas (`packages/canvas-host`), the PNG rasterizer (`bo-raster`) and
//! the PDF writer (`bo-pdf`) all consume the same display list, so what is shown
//! on screen is what is printed and exported (prompt §5.5).
//!
//! Coordinates are points (1/72 inch), origin top-left, y down. Conversion to
//! device pixels (zoom × devicePixelRatio) happens in each backend.
#![forbid(unsafe_code)]

pub mod diff;
pub mod image;
pub mod linefmt;
pub mod metafile;
mod page_fill;
pub mod pathgrad;
mod textfx;

pub use diff::{changed_region, Change};
pub use image::{ImageSource, Media};

use bo_layout::{Fragment, Layer, LayoutDocument, Line, LineSource, Page, PageItem, PathCmd};
use bo_model::Underline;
use bo_text::FontManager;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// RGBA colour, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl From<bo_model::Color> for Rgba {
    fn from(c: bo_model::Color) -> Self {
        Rgba(c.r, c.g, c.b, 255)
    }
}

/// A glyph: `[glyph id, x, y, cluster]` relative to the run origin.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Glyph(pub u16, pub f32, pub f32, pub u32);

/// Drawing command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum Command {
    /// Filled axis-aligned rectangle.
    FillRect {
        /// Left edge (points).
        x: f32,
        /// Top edge (points).
        y: f32,
        /// Width (points).
        w: f32,
        /// Height (points).
        h: f32,
        /// Fill colour.
        color: Rgba,
    },
    /// Straight line segment; `dash` = (on, off) lengths for dashed/dotted lines.
    Line {
        /// Start x (points).
        x1: f32,
        /// Start y (points).
        y1: f32,
        /// End x (points).
        x2: f32,
        /// End y (points).
        y2: f32,
        /// Stroke width (points).
        width: f32,
        /// Stroke colour.
        color: Rgba,
        /// (on, off) dash lengths in points; `None` = solid.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dash: Option<[f32; 2]>,
    },

    /// Glyph run: `face` indexes the engine's font list; `size` in points.
    Glyphs {
        /// Index into the engine's font list.
        face: u32,
        /// Font size (points).
        size: f32,
        /// Run origin x (points).
        x: f32,
        /// Run origin y on the baseline (points).
        y: f32,
        /// Text colour.
        color: Rgba,
        /// Source text of the run (for selection, search and PDF text).
        text: String,
        /// Positioned glyphs relative to the run origin.
        glyphs: Vec<Glyph>,
    },
    /// Intersect the clip with a rectangle (paired with `PopClip`).
    PushClip {
        /// Left edge (points).
        x: f32,
        /// Top edge (points).
        y: f32,
        /// Width (points).
        w: f32,
        /// Height (points).
        h: f32,
    },
    /// Restore the clip saved by the matching `PushClip` / `PushClipPath`.
    PopClip,
    /// Picture drawn into the `w`×`h` box at (`x`, `y`). `image` is an id the host
    /// resolves to PNG/JPEG bytes (`Engine::image_bytes`: a slide media id or a
    /// document media part such as `/word/media/image1.png`); `crop` = l,t,r,b
    /// fractions of the source cut away; `rotation` in degrees clockwise about the box centre.
    Image {
        /// Left edge of the box (points).
        x: f32,
        /// Top edge of the box (points).
        y: f32,
        /// Box width (points).
        w: f32,
        /// Box height (points).
        h: f32,
        /// Picture id resolved by the host.
        image: String,
        /// Left, top, right, bottom fractions of the source cut away.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        crop: Option<[f32; 4]>,
        /// Clockwise rotation in degrees about the box centre.
        #[serde(default, skip_serializing_if = "is_zero")]
        rotation: f32,
    },
    /// Filled and/or stroked vector path (DrawingML shapes, ECMA-376 Part 1, §20.1.9).
    /// Coordinates are already in page points (after the current transform).
    Path {
        /// Path segments (points).
        segs: Vec<PathSeg>,
        /// Fill paint, if filled.
        fill: Option<Paint>,
        /// Stroke, if outlined.
        stroke: Option<Stroke>,
    },
    /// Concatenate an affine transform `[a, b, c, d, e, f]`
    /// (`x' = a·x + c·y + e`, `y' = b·x + d·y + f`) onto the current one (paired with `PopTransform`).
    PushTransform {
        /// Affine matrix `[a, b, c, d, e, f]`.
        m: [f32; 6],
    },
    /// Restore the transform saved by the matching `PushTransform`.
    PopTransform,
    /// Intersect the clip with a path (nonzero rule; paired with `PopClip`).
    PushClipPath {
        /// Clip path segments (points).
        segs: Vec<PathSeg>,
    },
    /// Multiply the opacity of the following commands by `alpha` (0..=1),
    /// paired with `PopOpacity` (DrawingML §20.1.8.4 alphaModFix of pictures).
    PushOpacity {
        /// Opacity factor in 0..=1.
        alpha: f32,
    },
    /// Restore the opacity saved by the matching `PushOpacity`.
    PopOpacity,
    /// Filled path blurred by `radius` points (soft shadow, §20.1.8.49
    /// outerShdw@blurRad); grown by `spread` points first (outline stroked
    /// `2 × spread` wide: glow, §20.1.8.32); coordinates as `Path`.
    BlurPath {
        /// Path segments (points).
        segs: Vec<PathSeg>,
        /// Shadow/glow colour.
        color: Rgba,
        /// Blur radius (points).
        radius: f32,
        /// Outline growth before blurring (points).
        #[serde(default, skip_serializing_if = "is_zero")]
        spread: f32,
    },
    /// Start a transparency group (paired with `PopGroup`): the commands up to the matching
    /// `PopGroup` are composited onto what is below with `blend` (ISO 32000-1 §11.3.5) and,
    /// when `mask` is set, through that soft mask (§11.6.5). Backends without blending draw
    /// the group as if it were plain content.
    PushGroup {
        /// Separable or non-separable blend mode; `None` = Normal.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        blend: Option<BlendMode>,
        /// Soft mask, in the coordinate space of this command; groups drawn through the same
        /// one share it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mask: Option<Arc<SoftMask>>,
        /// Knockout group (§11.4.6.2, `/K true`): each object inside replaces what earlier
        /// objects of the group painted instead of compositing over them.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        knockout: bool,
        /// Isolated group (§11.4.5, `/I true`): its objects composite with each other on a
        /// transparent start, not with what is below; the result then goes over it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        isolated: bool,
    },
    /// End the group started by the matching `PushGroup`.
    PopGroup,
    /// Shading pattern (ECMA-376 Part 1, §17.18.78) over the rectangle the preceding
    /// `FillRect` filled with the pattern's mixed colour: screen backends tile `tile`
    /// (8 × 8 device pixels, anchored at the page's top-left device pixel; bit 7 of a
    /// row = left column, set bits `fg`, others `bg`). Print, PDF and SVG draw it only when
    /// `paper` is set; otherwise they keep the mix, as the reference word processor's
    /// export reads.
    FillPattern {
        /// Left edge (points).
        x: f32,
        /// Top edge (points).
        y: f32,
        /// Width (points).
        w: f32,
        /// Height (points).
        h: f32,
        /// Tile rows, top to bottom.
        tile: [u8; 8],
        /// Pattern colour.
        fg: Rgba,
        /// Fill colour.
        bg: Rgba,
        /// §20.1.8.47 pattFill of slides: drawn on paper too, and everywhere in pixels of
        /// [`PAPER_PIXEL`] from the page origin (measured: the pattern grows with the slide).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        paper: bool,
    },
}

/// Side of a pattern pixel in print and exports, points (96 pixels to the inch).
pub const PAPER_PIXEL: f32 = 0.75;

/// The set bits of a pattern tile as `(column, row, length)` runs.
pub fn tile_runs(tile: &[u8; 8]) -> Vec<(u8, u8, u8)> {
    let mut out = Vec::new();
    for (y, row) in (0u8..).zip(tile) {
        let mut x = 0u8;
        while x < 8 {
            let len = (x..8).take_while(|i| row & (0x80 >> i) != 0).count() as u8;
            if len > 0 {
                out.push((x, y, len));
            }
            x += len.max(1);
        }
    }
    out
}

/// Blend modes of ISO 32000-1 §11.3.5 (Table 136/137).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlendMode {
    /// `Multiply`.
    Multiply,
    /// `Screen`.
    Screen,
    /// `Overlay`.
    Overlay,
    /// `Darken`.
    Darken,
    /// `Lighten`.
    Lighten,
    /// `ColorDodge`.
    ColorDodge,
    /// `ColorBurn`.
    ColorBurn,
    /// `HardLight`.
    HardLight,
    /// `SoftLight`.
    SoftLight,
    /// `Difference`.
    Difference,
    /// `Exclusion`.
    Exclusion,
    /// `Hue`.
    Hue,
    /// `Saturation`.
    Saturation,
    /// `Color`.
    Color,
    /// `Luminosity`.
    Luminosity,
}

/// The outline `segs` of ink in `color`: `opacity` as plain paint, or, for a highlighter,
/// `multiply` as its opacity when its colour multiplies with what is below.
pub fn push_ink(
    out: &mut Vec<Command>,
    segs: Vec<PathSeg>,
    color: [u8; 3],
    opacity: f64,
    multiply: Option<f64>,
) {
    let a = (multiply.unwrap_or(opacity).clamp(0.0, 1.0) * 255.0).round() as u8;
    let path = Command::Path {
        segs,
        fill: Some(Paint::Solid {
            color: Rgba(color[0], color[1], color[2], a),
        }),
        stroke: None,
    };
    if multiply.is_none() {
        out.push(path);
        return;
    }
    out.extend([
        Command::PushGroup {
            blend: Some(BlendMode::Multiply),
            mask: None,
            knockout: false,
            isolated: false,
        },
        path,
        Command::PopGroup,
    ]);
}

impl BlendMode {
    /// The mode for a PDF blend mode name (`None` for Normal, Compatible and unknown names).
    #[must_use]
    pub fn from_pdf_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"Multiply" => Self::Multiply,
            b"Screen" => Self::Screen,
            b"Overlay" => Self::Overlay,
            b"Darken" => Self::Darken,
            b"Lighten" => Self::Lighten,
            b"ColorDodge" => Self::ColorDodge,
            b"ColorBurn" => Self::ColorBurn,
            b"HardLight" => Self::HardLight,
            b"SoftLight" => Self::SoftLight,
            b"Difference" => Self::Difference,
            b"Exclusion" => Self::Exclusion,
            b"Hue" => Self::Hue,
            b"Saturation" => Self::Saturation,
            b"Color" => Self::Color,
            b"Luminosity" => Self::Luminosity,
            _ => return None,
        })
    }
}

/// Soft mask of a group (ISO 32000-1 §11.6.5.2): the mask's opacity is the alpha
/// (`luminosity == false`) or the luminosity of `commands` drawn over `backdrop`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SoftMask {
    /// Luminosity mask (`/S /Luminosity`) rather than alpha mask.
    pub luminosity: bool,
    /// Backdrop colour of a luminosity mask (`/BC`), also its value outside the drawing.
    pub backdrop: Rgba,
    /// The mask group's drawing.
    pub commands: Vec<Command>,
}

/// Path segment; JSON: `{"M":[x,y]}`, `{"L":[x,y]}`, `{"C":[x1,y1,x2,y2,x,y]}`, `{"Q":[x1,y1,x,y]}`, `"Z"`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PathSeg {
    /// Move to.
    M(f32, f32),
    /// Line to.
    L(f32, f32),
    /// Quadratic Bézier.
    Q(f32, f32, f32, f32),
    /// Cubic Bézier.
    C(f32, f32, f32, f32, f32, f32),
    /// Close subpath.
    Z,
}

/// Gradient colour stop; `offset` in 0..=1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// Position along the gradient in 0..=1.
    pub offset: f32,
    /// Colour at this stop.
    pub color: Rgba,
}

/// Fill paint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Paint {
    /// Uniform colour.
    Solid {
        /// Fill colour.
        color: Rgba,
    },
    /// Linear gradient from (x1,y1) to (x2,y2), pad spread.
    Linear {
        /// Start x (points).
        x1: f32,
        /// Start y (points).
        y1: f32,
        /// End x (points).
        x2: f32,
        /// End y (points).
        y2: f32,
        /// Colour stops in increasing offset.
        stops: Vec<GradientStop>,
    },
    /// Radial gradient centred at (cx,cy) with radius r, pad spread.
    Radial {
        /// Centre x (points).
        cx: f32,
        /// Centre y (points).
        cy: f32,
        /// Radius (points).
        r: f32,
        /// Colour stops from centre outwards.
        stops: Vec<GradientStop>,
    },
}

/// Stroke style. `dash` lengths are in points (empty = solid).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    /// Line width (points).
    pub width: f32,
    /// Stroke colour.
    pub color: Rgba,
    /// Dash pattern lengths (points); empty = solid.
    pub dash: Vec<f32>,
    /// `"butt" | "round" | "square"`.
    pub cap: String,
    /// `"miter" | "round" | "bevel"`.
    pub join: String,
}

/// Commands of one page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageList {
    /// Page width (points).
    pub width: f32,
    /// Page height (points).
    pub height: f32,
    /// Drawing commands in painting order.
    pub commands: Vec<Command>,
}

/// Display list of a whole document.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DisplayList {
    /// Pages in document order.
    pub pages: Vec<PageList>,
}

impl PageList {
    /// JSON encoding used across the WASM / Tauri bridge.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// Dash pattern of a border style (ECMA-376 Part 1, §17.18.2 `ST_Border`).
fn border_dash(style: &str, width: f32) -> Option<[f32; 2]> {
    match style {
        "dotted" => Some([width, width * 2.0]),
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" | "dashDotStroked" => {
            Some([width * 3.0, width * 2.0])
        }
        _ => None,
    }
}

fn item_commands(item: &PageItem, out: &mut Vec<Command>) {
    // Semi-transparent items (watermarks) are wrapped in an opacity group.
    let alpha = match item {
        PageItem::Image { alpha, .. } | PageItem::Shape { alpha, .. } => *alpha,
        _ => 1.0,
    };
    if alpha < 0.999 {
        out.push(Command::PushOpacity {
            alpha: alpha.clamp(0.0, 1.0),
        });
        item_commands_opaque(item, out);
        out.push(Command::PopOpacity);
    } else {
        item_commands_opaque(item, out);
    }
}

fn item_commands_opaque(item: &PageItem, out: &mut Vec<Command>) {
    match item {
        PageItem::Rect {
            x,
            y,
            w,
            h,
            color,
            pattern,
            ..
        } => {
            out.push(Command::FillRect {
                x: *x,
                y: *y,
                w: *w,
                h: *h,
                color: (*color).into(),
            });
            // §17.18.78: screens draw the device-pixel pattern over the mixed colour.
            if let Some(p) = pattern {
                out.push(Command::FillPattern {
                    x: *x,
                    y: *y,
                    w: *w,
                    h: *h,
                    tile: p.tile,
                    fg: p.fg.into(),
                    bg: p.bg.into(),
                    paper: false,
                });
            }
        }
        PageItem::Rule {
            x1,
            y1,
            x2,
            y2,
            width,
            color,
            style,
        } => {
            // Table gridlines are drawn by the view over the page, never into it.
            if style == bo_layout::GRID_STYLE {
                return;
            }
            let color: Rgba = (*color).into();
            let mut line = |off: f32, w: f32| {
                let horizontal = (y1 - y2).abs() < f32::EPSILON;
                let (dx, dy) = if horizontal { (0.0, off) } else { (off, 0.0) };
                out.push(Command::Line {
                    x1: x1 + dx,
                    y1: y1 + dy,
                    x2: x2 + dx,
                    y2: y2 + dy,
                    width: w,
                    color,
                    dash: border_dash(style, w),
                });
            };
            if (x1 - x2).abs() >= f32::EPSILON && (y1 - y2).abs() >= f32::EPSILON {
                // Diagonal cell borders (§17.4.80 tl2br, §17.4.79 tr2bl): the reference word
                // processor strokes them as one line — `double` three border widths wide,
                // `thick` two, compound lines one, dotted / dashed ones as hairlines with
                // short dashes (0.14 pt; dots 0.14 / 0.14, dashes 0.42 / 0.14), whatever
                // their size (measured in its PDF export).
                let (w, dash) = match style.as_str() {
                    "double" => (*width * 3.0, None),
                    "thick" => (*width * 2.0, None),
                    "dotted" => (0.14, Some([0.14, 0.14])),
                    s if border_dash(s, 1.0).is_some() => (0.14, Some([0.42, 0.14])),
                    _ => (*width, None),
                };
                out.push(Command::Line {
                    x1: *x1,
                    y1: *y1,
                    x2: *x2,
                    y2: *y2,
                    width: w,
                    color,
                    dash,
                });
                return;
            }
            match style.as_str() {
                // Double line (§17.18.2 ST_Border `double`): two strokes of the border
                // width with a gap of the same width, as desktop word processors draw it —
                // thinner strokes merged into one line on screen.
                "double" => {
                    line(-*width, *width);
                    line(*width, *width);
                }
                "thinThickSmallGap" | "thickThinSmallGap" => {
                    let w = (width / 3.0).max(0.25);
                    line(-w, w);
                    line(w, w);
                }
                "thick" => line(0.0, *width * 1.5),
                _ => line(0.0, *width),
            }
        }
        PageItem::Image {
            x,
            y,
            w,
            h,
            media,
            crop,
            rotation,
            ..
        } => out.push(Command::Image {
            x: *x,
            y: *y,
            w: *w,
            h: *h,
            image: media.clone(),
            crop: *crop,
            rotation: *rotation,
        }),
        PageItem::Shape { x, y, paths, .. } => {
            for p in paths {
                let segs = shape_segs(&p.segs, *x, *y);
                // Round 20: gradient / picture paint, transparency, blur and clip.
                if let Some(st) = p.style.as_deref() {
                    styled_path_commands(p, st, segs, *x, *y, out);
                    continue;
                }
                out.push(Command::Path {
                    segs,
                    fill: p.fill.map(|c| Paint::Solid { color: c.into() }),
                    stroke: p.stroke.as_ref().map(|(w, c, dash)| Stroke {
                        width: *w,
                        color: (*c).into(),
                        dash: shape_dash(dash.as_deref(), *w),
                        cap: "butt".into(),
                        join: "miter".into(),
                    }),
                });
            }
        }
    }
}

/// Shape path segments moved to the shape box at (`x`, `y`).
fn shape_segs(segs: &[PathCmd], x: f32, y: f32) -> Vec<PathSeg> {
    segs.iter()
        .map(|s| match *s {
            PathCmd::M(a, b) => PathSeg::M(x + a, y + b),
            PathCmd::L(a, b) => PathSeg::L(x + a, y + b),
            PathCmd::Q(a, b, c, d) => PathSeg::Q(x + a, y + b, x + c, y + d),
            PathCmd::C(a, b, c, d, e, f) => PathSeg::C(x + a, y + b, x + c, y + d, x + e, y + f),
            PathCmd::Z => PathSeg::Z,
        })
        .collect()
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn with_alpha(c: bo_model::Color, a: f32) -> Rgba {
    Rgba(c.r, c.g, c.b, (a.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A shape path with a [`bo_layout::PathStyle`] (Shape Format fills and effects, BlueDoc
/// round 20): clipped, faded, drawn as a blurred silhouette or with a gradient / picture
/// paint, then stroked.
fn styled_path_commands(
    p: &bo_layout::ShapePath,
    st: &bo_layout::PathStyle,
    segs: Vec<PathSeg>,
    x: f32,
    y: f32,
    out: &mut Vec<Command>,
) {
    use bo_layout::PathPaint;
    if let Some(clip) = &st.clip {
        out.push(Command::PushClipPath {
            segs: shape_segs(clip, x, y),
        });
    }
    let faded = st.opacity < 0.999;
    if faded {
        out.push(Command::PushOpacity {
            alpha: st.opacity.clamp(0.0, 1.0),
        });
    }
    let stroke = p
        .stroke
        .as_ref()
        .filter(|_| st.line_alpha > 0.001)
        .map(|(w, c, dash)| Stroke {
            width: *w,
            color: with_alpha(*c, st.line_alpha),
            dash: shape_dash(dash.as_deref(), *w),
            cap: "butt".into(),
            join: "miter".into(),
        });
    // Round 27: a line format draws the stroke itself, after the fill.
    let deco = st.line.as_deref().zip(stroke.clone());
    let stroke = if deco.is_some() { None } else { stroke };
    let line_segs = deco.as_ref().map(|_| segs.clone());
    if let (Some((radius, spread)), Some(c)) = (st.blur, p.fill) {
        out.push(Command::BlurPath {
            segs,
            color: with_alpha(c, st.fill_alpha),
            radius,
            spread,
        });
    } else {
        let stops = |v: &[bo_layout::PaintStop]| -> Vec<GradientStop> {
            v.iter()
                .map(|(o, c, a)| GradientStop {
                    offset: o.clamp(0.0, 1.0),
                    color: with_alpha(*c, a * st.fill_alpha),
                })
                .collect()
        };
        let fill = p.fill.and_then(|c| match &st.paint {
            None => Some(Paint::Solid {
                color: with_alpha(c, st.fill_alpha),
            }),
            Some(PathPaint::Linear {
                x1,
                y1,
                x2,
                y2,
                stops: s,
            }) => Some(Paint::Linear {
                x1: x + x1,
                y1: y + y1,
                x2: x + x2,
                y2: y + y2,
                stops: stops(s),
            }),
            Some(PathPaint::Radial {
                cx,
                cy,
                r,
                stops: s,
                ..
            }) => Some(Paint::Radial {
                cx: x + cx,
                cy: y + cy,
                r: *r,
                stops: stops(s),
            }),
            Some(PathPaint::Picture { .. } | PathPaint::Pattern { .. }) => None,
        });
        let rectangles = match (&st.paint, &fill) {
            (Some(PathPaint::Radial { rect: Some(b), .. }), Some(Paint::Radial { stops, .. })) => {
                let [w, h, l, t, r, b] = b.map(f64::from);
                let (x, y) = (f64::from(x), f64::from(y));
                let frame = pathgrad::Frame {
                    corners: [(x, y), (x + w, y), (x, y + h)],
                    inner: [l, t, r, b],
                };
                pathgrad::fill(&segs, &frame, stops)
            }
            _ => None,
        };
        if let Some(cmds) = rectangles {
            out.extend(cmds);
            if stroke.is_some() {
                out.push(Command::Path {
                    segs,
                    fill: None,
                    stroke,
                });
            }
        } else if let (Some(PathPaint::Pattern { rect, tile, fg, bg }), Some(_)) =
            (&st.paint, p.fill)
        {
            // §20.1.8.47 pattFill: the pixels of the pattern inside the outline.
            let color = |(c, a): (bo_model::Color, f32)| with_alpha(c, a * st.fill_alpha);
            out.push(Command::PushClipPath { segs: segs.clone() });
            out.push(Command::FillPattern {
                x: x + rect[0],
                y: y + rect[1],
                w: rect[2],
                h: rect[3],
                tile: *tile,
                fg: color(*fg),
                bg: color(*bg),
                paper: true,
            });
            out.push(Command::PopClip);
            if stroke.is_some() {
                out.push(Command::Path {
                    segs,
                    fill: None,
                    stroke,
                });
            }
        } else if let (
            Some(PathPaint::Picture {
                media,
                rect,
                tile,
                alpha,
            }),
            Some(_),
        ) = (&st.paint, p.fill)
        {
            // §20.1.8.14 blipFill: the picture inside the outline, stretched or tiled.
            out.push(Command::PushClipPath { segs: segs.clone() });
            let a = (alpha * st.fill_alpha).clamp(0.0, 1.0);
            if a < 0.999 {
                out.push(Command::PushOpacity { alpha: a });
            }
            let [rx, ry, rw, rh] = *rect;
            match tile {
                Some((tw, th)) if *tw > 0.5 && *th > 0.5 => {
                    // At most 40 × 40 tiles.
                    let (tw, th) = (&tw.max(rw / 40.0), &th.max(rh / 40.0));
                    let mut ty = 0.0;
                    while ty < rh {
                        let mut tx = 0.0;
                        while tx < rw {
                            out.push(Command::Image {
                                x: x + rx + tx,
                                y: y + ry + ty,
                                w: *tw,
                                h: *th,
                                image: media.clone(),
                                crop: None,
                                rotation: 0.0,
                            });
                            tx += tw;
                        }
                        ty += th;
                    }
                }
                _ => out.push(Command::Image {
                    x: x + rx,
                    y: y + ry,
                    w: rw,
                    h: rh,
                    image: media.clone(),
                    crop: None,
                    rotation: 0.0,
                }),
            }
            if a < 0.999 {
                out.push(Command::PopOpacity);
            }
            out.push(Command::PopClip);
            if stroke.is_some() {
                out.push(Command::Path {
                    segs,
                    fill: None,
                    stroke,
                });
            }
        } else if fill.is_some() || stroke.is_some() {
            out.push(Command::Path { segs, fill, stroke });
        }
    }
    if let (Some((d, s)), Some(segs)) = (deco, line_segs) {
        linefmt::commands(&segs, &s, d, st.line_alpha, (x, y), out);
    }
    if faded {
        out.push(Command::PopOpacity);
    }
    if st.clip.is_some() {
        out.push(Command::PopClip);
    }
}

/// Dash lengths of a preset line dash (ECMA-376 Part 1, §20.1.10.48
/// `ST_PresetLineDashVal`, in multiples of the line width).
fn shape_dash(name: Option<&str>, w: f32) -> Vec<f32> {
    let pat: &[f32] = match name {
        Some("dot" | "sysDot") => &[1.0, 1.0],
        Some("dash" | "sysDash") => &[4.0, 3.0],
        Some("lgDash") => &[8.0, 3.0],
        Some("dashDot" | "sysDashDot") => &[4.0, 3.0, 1.0, 3.0],
        Some("lgDashDot") => &[8.0, 3.0, 1.0, 3.0],
        Some("lgDashDotDot" | "sysDashDotDot") => &[8.0, 3.0, 1.0, 3.0, 1.0, 3.0],
        _ => &[],
    };
    pat.iter().map(|v| v * w.max(0.5)).collect()
}

/// Horizontal spans `(x0, x1)` of a fragment that carry ink: the whole fragment, or
/// for `words` underlining (§17.18.99) only the runs of non-space characters.
fn underline_spans(f: &bo_layout::Fragment, words: bool) -> Vec<(f32, f32)> {
    if !words {
        return vec![(f.x, f.x + f.width)];
    }
    let mut out = Vec::new();
    let mut cur: Option<(f32, f32)> = None;
    for (i, g) in f.glyphs.iter().enumerate() {
        let next = f.glyphs.get(i + 1).map_or(f.width, |n| n.x);
        let space = f
            .text
            .get(g.cluster as usize..)
            .and_then(|s| s.chars().next())
            .is_some_and(char::is_whitespace);
        if space {
            out.extend(cur.take());
        } else {
            let (x0, x1) = (f.x + g.x, f.x + next.max(g.x));
            cur = Some(cur.map_or((x0, x1), |(a, _)| (a, x1)));
        }
    }
    out.extend(cur);
    out
}

/// Wavy line from `x0` to `x1` around `y` (quadratic arcs).
fn wave(x0: f32, x1: f32, y: f32, amp: f32) -> Vec<PathSeg> {
    let step = (amp * 4.0).max(1.5);
    let mut segs = vec![PathSeg::M(x0, y)];
    let mut x = x0;
    let mut up = true;
    while x < x1 - 0.01 {
        let nx = (x + step).min(x1);
        let cy = if up { y - amp * 2.0 } else { y + amp * 2.0 };
        segs.push(PathSeg::Q(f32::midpoint(x, nx), cy, nx, y));
        x = nx;
        up = !up;
    }
    segs
}

/// Underline of a fragment in every `ST_Underline` style (ECMA-376 Part 1, §17.18.99):
/// heavy styles are twice as thick, dashes and dots are stroke dash patterns.
fn underline_commands(
    f: &bo_layout::Fragment,
    uy: f32,
    t: f32,
    color: Rgba,
    out: &mut Vec<Command>,
) {
    use Underline as U;
    let heavy = matches!(
        f.underline,
        U::Thick
            | U::DottedHeavy
            | U::DashedHeavy
            | U::DashLongHeavy
            | U::DashDotHeavy
            | U::DashDotDotHeavy
            | U::WavyHeavy
    );
    let w = if heavy { t * 2.0 } else { t };
    let dash: Vec<f32> = match f.underline {
        U::Dotted | U::DottedHeavy => vec![w, w * 2.0],
        U::Dash | U::DashedHeavy => vec![w * 4.0, w * 2.0],
        U::DashLong | U::DashLongHeavy => vec![w * 8.0, w * 3.0],
        U::DotDash | U::DashDotHeavy => vec![w * 4.0, w * 2.0, w, w * 2.0],
        U::DotDotDash | U::DashDotDotHeavy => vec![w * 4.0, w * 2.0, w, w * 2.0, w, w * 2.0],
        _ => Vec::new(),
    };
    let stroke = |width: f32, dash: Vec<f32>| Stroke {
        width,
        color,
        dash,
        cap: "butt".into(),
        join: "miter".into(),
    };
    for (x0, x1) in underline_spans(f, f.underline == U::Words) {
        if x1 - x0 <= 0.01 {
            continue;
        }
        let mut line = |y: f32, width: f32| {
            out.push(Command::Line {
                x1: x0,
                y1: y,
                x2: x1,
                y2: y,
                width,
                color,
                dash: None,
            });
        };
        match f.underline {
            U::None => {}
            U::Single | U::Words | U::Thick => line(uy, w),
            U::Double => {
                line(uy - t, t);
                line(uy + t * 1.5, t);
            }
            U::Wave | U::WavyHeavy => out.push(Command::Path {
                segs: wave(x0, x1, uy + w * 0.5, w * 0.75),
                fill: None,
                stroke: Some(stroke(w, Vec::new())),
            }),
            U::WavyDouble => {
                for dy in [-t * 0.8, t * 1.6] {
                    out.push(Command::Path {
                        segs: wave(x0, x1, uy + dy, t * 0.6),
                        fill: None,
                        stroke: Some(stroke(t, Vec::new())),
                    });
                }
            }
            _ => out.push(Command::Path {
                segs: vec![PathSeg::M(x0, uy), PathSeg::L(x1, uy)],
                fill: None,
                stroke: Some(stroke(w, dash.clone())),
            }),
        }
    }
}

/// The leader `f` of a tab (§17.3.1.37 tab), `room` points of which lie before it, on the grid
/// of the reference: its glyphs stand at whole steps from the left edge of the page, so that
/// those of all lines are one below the other. A step is the width of the glyph in units of
/// 1/600 inch, at the size in the same units (measured, layout round 20: 238 lines, 5 fonts,
/// also in table cells; dots, hyphens and underscores).
fn leader_on_grid(f: &Fragment, room: f32) -> Option<Fragment> {
    const UNIT: f32 = 72.0 / 600.0;
    let (first, second) = (f.glyphs.first()?, f.glyphs.get(1)?);
    let own = second.x - first.x;
    if f.size <= 0.0
        || own <= 0.0
        || f.fx
            .as_deref()
            .is_some_and(|x| (x.scale_x - 1.0).abs() > 1e-6)
    {
        return None;
    }
    // Halves are rounded up.
    let step = ((f.size / UNIT).round() * own / f.size + 0.501).floor() * UNIT;
    if step <= 0.0 {
        return None;
    }
    let from = ((f.x - room) / step - 0.01).ceil();
    let to = ((f.x + f.width) / step + 0.01).floor();
    let count = (to - from).max(0.0) as usize;
    let sign = f.text.chars().next()?;
    let glyphs = (0..count).map(|i| bo_layout::GlyphPos {
        x: i as f32 * step,
        cluster: (i * sign.len_utf8()) as u32,
        ..*first
    });
    Some(Fragment {
        x: from * step,
        width: count as f32 * step,
        text: sign.to_string().repeat(count).into(),
        glyphs: glyphs.collect::<Vec<_>>().into(),
        ..f.clone()
    })
}

fn line_commands(line: &Line, fonts: &FontManager, commands: &mut Vec<Command>) {
    // Vertical text in a table cell (ECMA-376 Part 1, §17.4.72 textDirection).
    if let Some(r) = line.rotation.filter(|_| !line.fragments.is_empty()) {
        commands.push(Command::PushTransform { m: r.matrix() });
    }
    // Text box text cut at its text rectangle (in the line's own, unrotated coordinates).
    let clip = line.clip.filter(|_| !line.fragments.is_empty());
    if let Some([x, y, w, h]) = clip {
        commands.push(Command::PushClip { x, y, w, h });
    }
    for f in &line.fragments {
        let on_grid = f.leader.filter(|_| line.rotation.is_none());
        let on_grid = on_grid.and_then(|room| leader_on_grid(f, room));
        let f = on_grid.as_ref().unwrap_or(f);
        let color: Rgba = f.color.into();
        let fx = f.fx.as_deref();
        let inked = !f.glyphs.is_empty() && !f.text.trim().is_empty();
        let slanted = inked && f.slant;
        if slanted {
            // About the baseline, a third of the height (measured on the reference's pages).
            commands.push(Command::PushTransform {
                m: [1.0, 0.0, -1.0 / 3.0, 1.0, f.y / 3.0, 0.0],
            });
        }
        if let (Some(fx), true) = (fx, inked) {
            textfx::behind(f, fx, color, fonts, commands);
        }
        if inked {
            // §17.3.2.43 w: glyphs scaled horizontally about the fragment origin
            // (positions are already scaled by layout).
            let sx = fx.map_or(1.0, |x| x.scale_x);
            let scaled = (sx - 1.0).abs() > 1e-6;
            if scaled {
                commands.push(Command::PushTransform {
                    m: [sx, 0.0, 0.0, 1.0, (1.0 - sx) * f.x, 0.0],
                });
            }
            commands.push(Command::Glyphs {
                face: f.face.0,
                size: f.size,
                x: f.x,
                y: f.y,
                color: fx.map_or(color, |x| textfx::glyph_color(x, color)),
                text: f.text.to_string(),
                glyphs: f
                    .glyphs
                    .iter()
                    .map(|g| Glyph(g.id, g.x / sx, g.y, g.cluster))
                    .collect(),
            });
            if scaled {
                commands.push(Command::PopTransform);
            }
            if let Some(fx) = fx {
                textfx::front(f, fx, color, fonts, commands);
            }
        }
        if slanted {
            commands.push(Command::PopTransform);
        }
        let info = fonts.info(f.face);
        let scale = f.size / f32::from(info.units_per_em);
        let thickness = (f32::from(info.underline_thickness) * scale).max(0.5);
        // Underline: ECMA-376 Part 1, §17.3.2.40; position from the font's `post` table.
        let uy = f.y - f32::from(info.underline_position) * scale;
        // §17.3.2.40 u @w:color: the underline's own colour when set.
        let ul_color = fx.and_then(|x| x.underline_color).map_or(color, Rgba::from);
        underline_commands(f, uy, thickness, ul_color, commands);
        let mut deco = |y: f32, width: f32, dash: Option<[f32; 2]>| {
            commands.push(Command::Line {
                x1: f.x,
                y1: y,
                x2: f.x + f.width,
                y2: y,
                width,
                color,
                dash,
            });
        };
        let sy = f.y - f32::from(info.strikeout_position) * scale;
        if f.strike {
            deco(sy, thickness, None);
        }
        if f.double_strike {
            deco(sy - thickness, thickness, None);
            deco(sy + thickness, thickness, None);
        }
    }
    if clip.is_some() {
        commands.push(Command::PopClip);
    }
    if line.rotation.is_some() && !line.fragments.is_empty() {
        commands.push(Command::PopTransform);
    }
}

/// Build the display list for a laid-out document. Paint order per page:
/// back items (shading, highlights, behind-text pictures) → text → front items
/// (borders, pictures).
pub fn build_display_list(layout: &LayoutDocument, fonts: &FontManager) -> DisplayList {
    let pages = layout
        .pages
        .iter()
        .map(|page| build_page_list(page, fonts))
        .collect();
    DisplayList { pages }
}

/// Display list of one laid-out page (see [`build_display_list`]).
pub fn build_page_list(page: &Page, fonts: &FontManager) -> PageList {
    page_list(page, fonts, None)
}

/// What a range of a page's commands draws (for the logical structure of
/// tagged PDF: ranges follow the source lines and pictures of the layout).
#[derive(Debug, Clone, PartialEq)]
pub enum SpanSource {
    /// A text line (its paragraph is `LineSource`).
    Line(LineSource),
    /// A picture with this media id.
    Image(String),
}

/// Commands `start..end` of a page list come from `source`.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandSpan {
    /// First command.
    pub start: usize,
    /// End (exclusive).
    pub end: usize,
    /// Origin of the commands.
    pub source: SpanSource,
}

/// [`build_page_list`] plus the source of each text line and picture, in
/// painting order (commands of page decoration, shapes and rules have none).
pub fn build_page_list_spans(page: &Page, fonts: &FontManager) -> (PageList, Vec<CommandSpan>) {
    let mut spans = Vec::new();
    let list = page_list(page, fonts, Some(&mut spans));
    (list, spans)
}

fn page_list(
    page: &Page,
    fonts: &FontManager,
    mut spans: Option<&mut Vec<CommandSpan>>,
) -> PageList {
    let mut commands = Vec::new();
    let mut span = |commands: &Vec<Command>, start: usize, source: SpanSource| {
        if let Some(s) = spans.as_deref_mut() {
            if commands.len() > start {
                s.push(CommandSpan {
                    start,
                    end: commands.len(),
                    source,
                });
            }
        }
    };
    let item_source = |item: &PageItem| match item {
        PageItem::Image { media, .. } => Some(SpanSource::Image(media.clone())),
        _ => None,
    };
    // Page colour (ECMA-376 Part 1, §17.2.1 background) under everything.
    if let Some(c) = page.decor.background {
        commands.push(Command::FillRect {
            x: 0.0,
            y: 0.0,
            w: page.width,
            h: page.height,
            color: c.into(),
        });
    }
    // Fill effect over it (Part 4, §19.1.2.5 fill of the VML page background).
    if let Some(fill) = &page.decor.fill {
        page_fill::commands(fill, page.width, page.height, &mut commands);
    }
    // Page borders behind the text (§17.6.10 pgBorders zOrder="back").
    if page.decor.borders_behind {
        for item in &page.decor.borders {
            item_commands(item, &mut commands);
        }
    }
    // Floating objects in their stacking order (§20.4.2.3 relativeHeight).
    for item in bo_layout::stacked(&page.items, Layer::Back) {
        let start = commands.len();
        item_commands(item, &mut commands);
        if let Some(src) = item_source(item) {
            span(&commands, start, src);
        }
    }
    let boxed = |l: &Line| matches!(l.source, LineSource::TextBox { .. });
    for line in page.lines.iter().filter(|l| !boxed(l)) {
        let start = commands.len();
        line_commands(line, fonts, &mut commands);
        span(&commands, start, SpanSource::Line(line.source));
    }
    // Floating objects in their stacking order (§20.4.2.3 relativeHeight).
    for item in bo_layout::stacked(&page.items, Layer::Front) {
        let start = commands.len();
        item_commands(item, &mut commands);
        if let Some(src) = item_source(item) {
            span(&commands, start, src);
        }
    }
    if !page.decor.borders_behind {
        for item in &page.decor.borders {
            item_commands(item, &mut commands);
        }
    }
    // Text box text goes over its shape (§17.17.1 txbxContent).
    for line in page.lines.iter().filter(|l| boxed(l)) {
        let start = commands.len();
        line_commands(line, fonts, &mut commands);
        span(&commands, start, SpanSource::Line(line.source));
    }
    PageList {
        width: page.width,
        height: page.height,
        commands,
    }
}

/// Media part names referenced by a page list.
pub fn media_of(page: &PageList) -> Vec<&str> {
    let mut v: Vec<&str> = page
        .commands
        .iter()
        .filter_map(|c| match c {
            Command::Image { image, .. } => Some(image.as_str()),
            _ => None,
        })
        .collect();
    v.sort_unstable();
    v.dedup();
    v
}
#[cfg(test)]
mod tests {
    use super::*;

    /// §17.3.1.37 tab `w:leader`: dots stand at whole steps from the left edge of the page.
    #[test]
    fn leader_dots_stand_on_a_grid_of_the_page() {
        let dots = |x: f32, room: f32, n: usize| {
            // Tahoma at 10.5 pt: 3.1787 pt wide, drawn 27/600 inch apart.
            let own = 3.1787f32;
            let glyphs = (0..n).map(|i| bo_layout::GlyphPos {
                id: 7,
                x: i as f32 * own,
                y: 0.0,
                cluster: i as u32,
            });
            let f = Fragment {
                face: bo_text::FaceId(0),
                size: 10.5,
                x,
                y: 50.0,
                width: n as f32 * own,
                color: bo_model::Color::BLACK,
                underline: Underline::None,
                strike: false,
                double_strike: false,
                text: ".".repeat(n).into(),
                glyphs: glyphs.collect(),
                link: None,
                fx: None,
                slant: false,
                leader: Some(room),
            };
            super::leader_on_grid(&f, room).unwrap()
        };
        // Two lines measured: 90 dots from 191.18 to 479.59, 57 from 294.89 to 476.35 pt.
        for (x, room, n, first, count) in [
            (193.398, 2.84, 92, 191.16, 90),
            (295.742, 2.38, 58, 294.84, 57),
        ] {
            let f = dots(x, room, n);
            assert!((f.x - first).abs() < 0.05, "{}", f.x);
            assert_eq!((f.glyphs.len(), f.text.len()), (count, count));
            assert!((f.glyphs[1].x - 3.24).abs() < 0.001);
            assert!(f.x >= x - room - 0.05 && f.x + f.width <= x + n as f32 * 3.1787 + 0.05);
        }
    }

    /// Page colour first, borders behind the text before it, watermarks wrapped in
    /// an opacity group (ECMA-376 Part 1, §17.2.1, §17.6.10).
    #[test]
    fn page_decor_paint_order() {
        let rule = PageItem::Rule {
            x1: 0.0,
            y1: 5.0,
            x2: 10.0,
            y2: 5.0,
            width: 1.0,
            color: bo_model::Color::BLACK,
            style: "single".into(),
        };
        let wm = PageItem::Image {
            x: 1.0,
            y: 1.0,
            w: 5.0,
            h: 5.0,
            media: "/word/media/w.png".into(),
            crop: None,
            rotation: 0.0,
            layer: Layer::Back,
            alpha: 0.3,
            z: 0,
            body: false,
        };
        let mut page = Page {
            width: 100.0,
            height: 200.0,
            lines: Vec::new(),
            items: vec![wm],
            number: 1,
            section: 0,
            decor: bo_layout::PageDecor {
                background: bo_model::Color::from_hex("FDF6E3"),
                borders: vec![rule],
                borders_behind: true,
                fill: None,
            },
        };
        let fm = FontManager::new();
        let c = build_page_list(&page, &fm).commands;
        assert!(matches!(
            c[0],
            Command::FillRect { x, y, w, h, color: Rgba(0xFD, 0xF6, 0xE3, 255) }
                if x == 0.0 && y == 0.0 && w == 100.0 && h == 200.0
        ));
        assert!(matches!(c[1], Command::Line { .. }));
        assert!(matches!(c[2], Command::PushOpacity { alpha } if (alpha - 0.3).abs() < 1e-6));
        assert!(matches!(c[3], Command::Image { .. }));
        assert!(matches!(c[4], Command::PopOpacity));
        // In front of the text: the borders come last.
        page.decor.borders_behind = false;
        let c = build_page_list(&page, &fm).commands;
        assert!(matches!(c.last(), Some(Command::Line { .. })));
    }

    /// §17.18.2 `double`: two strokes of the border width, one width apart (a ½ pt
    /// border is 1.5 pt overall), so both stay visible on screen.
    #[test]
    fn double_border_strokes_keep_the_border_width() {
        let page = Page {
            width: 100.0,
            height: 200.0,
            lines: Vec::new(),
            items: Vec::new(),
            number: 1,
            section: 0,
            decor: bo_layout::PageDecor {
                background: None,
                borders: vec![PageItem::Rule {
                    x1: 0.0,
                    y1: 50.0,
                    x2: 80.0,
                    y2: 50.0,
                    width: 0.5,
                    color: bo_model::Color::BLACK,
                    style: "double".into(),
                }],
                borders_behind: true,
                fill: None,
            },
        };
        let lines: Vec<(f32, f32)> = build_page_list(&page, &FontManager::new())
            .commands
            .iter()
            .filter_map(|c| match c {
                Command::Line { y1, width, .. } => Some((*y1, *width)),
                _ => None,
            })
            .collect();
        assert_eq!(lines, vec![(49.5, 0.5), (50.5, 0.5)]);
    }

    #[test]
    fn json_shape() {
        let p = PageList {
            width: 10.0,
            height: 20.0,
            commands: vec![
                Command::Glyphs {
                    face: 1,
                    size: 12.0,
                    x: 1.0,
                    y: 2.0,
                    color: Rgba(0, 0, 0, 255),
                    text: "A".into(),
                    glyphs: vec![Glyph(36, 0.0, 0.0, 0)],
                },
                Command::PopClip,
                Command::Image {
                    x: 0.0,
                    y: 0.0,
                    w: 10.0,
                    h: 10.0,
                    image: "/word/media/a.png".into(),
                    crop: None,
                    rotation: 0.0,
                },
                Command::Line {
                    x1: 0.0,
                    y1: 0.0,
                    x2: 1.0,
                    y2: 0.0,
                    width: 1.0,
                    color: Rgba(0, 0, 0, 255),
                    dash: None,
                },
            ],
        };
        let j = p.to_json();
        assert!(j.contains(
            r#"{"op":"image","x":0.0,"y":0.0,"w":10.0,"h":10.0,"image":"/word/media/a.png"}"#
        ));
        assert!(!j.contains("dash"));
        assert_eq!(media_of(&p), vec!["/word/media/a.png"]);
        assert!(j.contains(r#""op":"glyphs""#));
        assert!(j.contains(r#""glyphs":[[36,0.0,0.0,0]]"#));
        assert!(j.contains(r#"{"op":"popClip"}"#));
        let back: PageList = serde_json::from_str(&j).unwrap();
        assert_eq!(back, p);
    }

    #[test]
    fn json_shape_vector_commands() {
        let p = PageList {
            width: 10.0,
            height: 20.0,
            commands: vec![
                Command::Image {
                    x: 1.0,
                    y: 2.0,
                    w: 3.0,
                    h: 4.0,
                    image: "/ppt/media/image1.png".into(),
                    crop: Some([0.1, 0.0, 0.0, 0.2]),
                    rotation: 0.0,
                },
                Command::PushTransform {
                    m: [1.0, 0.0, 0.0, 1.0, 5.0, 6.0],
                },
                Command::Path {
                    segs: vec![PathSeg::M(0.0, 0.0), PathSeg::L(1.0, 0.0), PathSeg::Z],
                    fill: Some(Paint::Solid {
                        color: Rgba(1, 2, 3, 255),
                    }),
                    stroke: Some(Stroke {
                        width: 1.0,
                        color: Rgba(0, 0, 0, 255),
                        dash: vec![],
                        cap: "butt".into(),
                        join: "miter".into(),
                    }),
                },
                Command::PopTransform,
            ],
        };
        let j = p.to_json();
        assert!(j.contains(r#""op":"image""#));
        assert!(j.contains(r#""image":"/ppt/media/image1.png""#));
        assert!(j.contains(r#""op":"pushTransform","m":[1.0,0.0,0.0,1.0,5.0,6.0]"#));
        assert!(j.contains(r#""segs":[{"M":[0.0,0.0]},{"L":[1.0,0.0]},"Z"]"#));
        assert!(j.contains(r#""fill":{"type":"solid","color":[1,2,3,255]}"#));
        assert!(j.contains(r#"{"op":"popTransform"}"#));
        let back: PageList = serde_json::from_str(&j).unwrap();
        assert_eq!(back, p);
    }
}
