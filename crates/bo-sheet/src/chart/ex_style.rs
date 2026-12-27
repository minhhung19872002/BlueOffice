//! The look an extended chart takes from its style part ([MS-ODRAWXML] 2.24 cs:chartStyle), resolved
//! for drawing. Colours, gradients and patterns are measured on exports of all 49 styles the reference
//! spreadsheet offers for the extended types; the presentation app draws the same parts the same way.

use super::look::PartLine;
use super::{ColorFn, Pen, TEXT};
use bo_drawingml::color::apply_mods;
use bo_model::chart_style::{PartStyle, StyleEntry, StyleFill};
use bo_model::sheet::ChartColor;
use bo_model::slide::ColorMod;
use bo_render::{Command, GradientStop, Paint, PathSeg, Rgba, Stroke};

/// EMU per point.
const EMU_PT: f64 = 12_700.0;

/// The texts of an extended chart.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Words {
    Title,
    AxisTitle,
    Categories,
    Values,
    Legend,
    Labels,
}

impl Words {
    const ALL: [Words; 6] = [
        Words::Title,
        Words::AxisTitle,
        Words::Categories,
        Words::Values,
        Words::Legend,
        Words::Labels,
    ];

    /// The stand-in colour text is drawn in until its look is put in.
    fn mark(self) -> Rgba {
        Rgba(1, 2, 3, 0x50 + self as u8)
    }

    /// What text of colour `c` is.
    fn of(c: Rgba) -> Option<Words> {
        Words::ALL.into_iter().find(|w| w.mark() == c)
    }
}

/// A colour: fixed, or made of that of the part it is on.
#[derive(Clone)]
pub(crate) enum Tone {
    Fixed(Rgba),
    Own(Vec<ColorMod>),
}

/// `c` with the transforms `mods` (§20.1.2.3), tints and shades in linear light.
fn changed(Rgba(r, g, b, a): Rgba, mods: &[ColorMod]) -> Rgba {
    let part = |v: u8| f64::from(v) / 255.0;
    let c = apply_mods(
        bo_drawingml::Rgba {
            r: part(r),
            g: part(g),
            b: part(b),
            a: part(a),
        },
        mods,
    );
    let [r, g, b, a] = c.to_u8();
    Rgba(r, g, b, a)
}

impl Tone {
    pub(crate) fn new(c: &ChartColor, color: &ColorFn<'_>) -> Tone {
        let Some(name) = c.scheme_name() else {
            return Tone::Fixed(color(Some(c), 0));
        };
        let mods: Vec<ColorMod> = c
            .mods()
            .iter()
            .map(|(name, val)| ColorMod {
                name: name.clone(),
                val: Some(*val),
            })
            .collect();
        if name == "phClr" {
            return Tone::Own(mods);
        }
        let base = color(Some(&ChartColor::SchemeMod(name.to_owned(), Vec::new())), 0);
        Tone::Fixed(changed(base, &mods))
    }

    pub(crate) fn on(&self, own: Rgba) -> Rgba {
        match self {
            Tone::Fixed(c) => *c,
            Tone::Own(mods) => changed(own, mods),
        }
    }
}

/// A fill of the style part.
#[derive(Clone)]
pub(crate) enum ExFill {
    None,
    Solid(Tone),
    /// Stops (0 to 1) and the angle in radians, `None` = a circle.
    Gradient(Vec<(f64, Tone)>, Option<f64>),
    Pattern([u8; 8], Tone, Tone),
}

impl ExFill {
    fn new(f: &StyleFill, color: &ColorFn<'_>) -> ExFill {
        let tone = |c: &ChartColor| Tone::new(c, color);
        match f {
            StyleFill::None => ExFill::None,
            StyleFill::Solid(c) => ExFill::Solid(tone(c)),
            StyleFill::Gradient(stops, angle) => ExFill::Gradient(
                stops
                    .iter()
                    .map(|(at, c)| (f64::from(*at) / 100_000.0, tone(c)))
                    .collect(),
                angle.map(|a| (f64::from(a) / 60_000.0).to_radians()),
            ),
            StyleFill::Pattern(preset, fg, bg) => bo_drawingml::pattern::tile(preset).map_or_else(
                || ExFill::Solid(tone(fg)),
                |t| ExFill::Pattern(t, tone(fg), tone(bg)),
            ),
        }
    }

    /// The one colour of the fill on a part of colour `own`.
    fn flat(&self, own: Rgba) -> Option<Rgba> {
        match self {
            ExFill::Solid(c) => Some(c.on(own)),
            _ => None,
        }
    }

    /// The colour `at` (0 to 1) along the fill: gridlines take theirs from a gradient by their height.
    fn along(&self, own: Rgba, at: f64) -> Option<Rgba> {
        let ExFill::Gradient(stops, _) = self else {
            return self.flat(own);
        };
        let next = stops.iter().position(|s| s.0 >= at);
        let (a, b) = match next {
            Some(0) => (stops.first()?, stops.first()?),
            Some(i) => (stops.get(i - 1)?, stops.get(i)?),
            None => (stops.last()?, stops.last()?),
        };
        let k = if b.0 > a.0 {
            (at - a.0) / (b.0 - a.0)
        } else {
            0.0
        };
        let (x, y) = (a.1.on(own), b.1.on(own));
        let mix = |p: u8, q: u8| (f64::from(p) + (f64::from(q) - f64::from(p)) * k).round() as u8;
        Some(Rgba(
            mix(x.0, y.0),
            mix(x.1, y.1),
            mix(x.2, y.2),
            mix(x.3, y.3),
        ))
    }

    /// The paint on a part of colour `own` in the box `[l, t, r, b]`; none for patterns.
    fn paint(&self, own: Rgba, [l, t, r, b]: [f64; 4]) -> Option<Paint> {
        let ExFill::Gradient(stops, angle) = self else {
            return self.flat(own).map(|color| Paint::Solid { color });
        };
        let stops = stops
            .iter()
            .map(|(at, c)| GradientStop {
                offset: *at as f32,
                color: c.on(own),
            })
            .collect();
        let (cx, cy) = (f64::midpoint(l, r), f64::midpoint(t, b));
        Some(match angle {
            // To the corners, from the middle wherever §20.1.8.31 fillToRect is (measured).
            None => Paint::Radial {
                cx: cx as f32,
                cy: cy as f32,
                r: ((r - l).hypot(b - t) / 2.0) as f32,
                stops,
            },
            Some(a) => {
                let (sin, cos) = a.sin_cos();
                let half = f64::midpoint((r - l) * cos.abs(), (b - t) * sin.abs());
                Paint::Linear {
                    x1: (cx - half * cos) as f32,
                    y1: (cy - half * sin) as f32,
                    x2: (cx + half * cos) as f32,
                    y2: (cy + half * sin) as f32,
                    stops,
                }
            }
        })
    }

    /// Paints `segs`, whose box is `at`, on a part of colour `own`, with the line `around` it.
    pub(crate) fn draw(
        &self,
        segs: Vec<PathSeg>,
        at: [f64; 4],
        own: Rgba,
        around: Option<(Rgba, f64)>,
        out: &mut Vec<Command>,
    ) {
        if let ExFill::Pattern(tile, fg, bg) = self {
            let (fg, bg) = (fg.on(own), bg.on(own));
            let k = bo_drawingml::pattern::coverage(*tile);
            let mix = |f: u8, b: u8| (f64::from(f) * k + f64::from(b) * (1.0 - k)).round() as u8;
            let [x, y, w, h] = [at[0], at[1], at[2] - at[0], at[3] - at[1]].map(|v| v as f32);
            out.push(Command::PushClipPath { segs: segs.clone() });
            out.push(Command::FillRect {
                x,
                y,
                w,
                h,
                color: Rgba(mix(fg.0, bg.0), mix(fg.1, bg.1), mix(fg.2, bg.2), 255),
            });
            out.push(Command::FillPattern {
                x,
                y,
                w,
                h,
                tile: *tile,
                fg,
                bg,
                paper: true,
            });
            out.push(Command::PopClip);
        }
        let fill = self.paint(own, at);
        let stroke = around.map(|(color, w)| Stroke {
            width: w as f32,
            color,
            dash: vec![],
            cap: "butt".into(),
            join: "miter".into(),
        });
        if fill.is_some() || stroke.is_some() {
            out.push(Command::Path { segs, fill, stroke });
        }
    }
}

/// How one of the texts looks.
#[derive(Clone, Copy)]
struct Ink {
    color: Rgba,
    size: f64,
    pen: Pen,
    caps: bool,
}

impl Ink {
    fn new(e: &StyleEntry, own: Rgba, color: &ColorFn<'_>) -> Ink {
        Ink {
            color: e
                .color
                .as_ref()
                .map_or(Rgba(0, 0, 0, 255), |c| Tone::new(c, color).on(own)),
            size: if e.size == 0 {
                10.0
            } else {
                (f64::from(e.size) / 100.0).clamp(5.0, 48.0)
            },
            pen: Pen {
                bold: e.bold,
                spacing: f64::from(e.spacing.clamp(-1_000, 1_000)) / 100.0,
            },
            caps: e.caps,
        }
    }
}

/// A line of the style part, its width in points.
type ExLine = Option<(ExFill, f64)>;

fn line(e: &StyleEntry, color: &ColorFn<'_>) -> ExLine {
    let (f, w) = e.line.as_ref()?;
    let w = (f64::from(*w) / EMU_PT).clamp(0.0, 12.0);
    Some((ExFill::new(f, color), w))
}

/// The look of an extended chart from its style part.
#[derive(Clone)]
pub(crate) struct ExStyle {
    /// The colour of the first series: that of everything beside the data.
    first: Rgba,
    pub area: ExFill,
    pub area_line: Option<(Rgba, f64)>,
    pub legend: ExFill,
    /// The points; what the file colours itself is plain.
    pub point: ExFill,
    point_line: ExLine,
    grid: ExLine,
    /// Both axes take the line of the categories (measured).
    axis: Option<(Rgba, f64)>,
    pub connector: (Rgba, f64),
    /// The band with the name of a group of a treemap.
    pub band: ExFill,
    pub band_line: Option<(Rgba, f64)>,
    inks: [Ink; 6],
    /// Labels of the points stand further inside.
    pub inset: bool,
}

impl ExStyle {
    /// `font`: the size the chart itself gives its texts but the title.
    pub(crate) fn new(s: &PartStyle, font: Option<f64>, color: &ColorFn<'_>) -> ExStyle {
        let first = color(None, 0);
        let plain = |l: ExLine| l.and_then(|(f, w)| Some((f.along(first, 0.0)?, w)));
        let fill = |e: &StyleEntry| ExFill::new(&e.fill, color);
        let ink = |e: &StyleEntry| Ink::new(e, first, color);
        let texts = [
            &s.title,
            &s.axis_title,
            &s.category,
            &s.value,
            &s.legend,
            &s.label,
        ];
        ExStyle {
            first,
            area: fill(&s.area),
            area_line: plain(line(&s.area, color)),
            legend: fill(&s.legend),
            point: fill(&s.point),
            point_line: line(&s.point_line, color),
            grid: line(&s.grid, color),
            axis: plain(line(&s.category, color)),
            // Without a line of their own they are black (measured).
            connector: plain(line(&s.series_line, color)).unwrap_or((Rgba(0, 0, 0, 255), 0.75)),
            band: fill(&s.axis_title),
            band_line: plain(line(&s.axis_title, color)),
            inks: std::array::from_fn(|i| {
                let mut ink = ink(texts[i]);
                if i > 0 {
                    ink.size = font.unwrap_or(ink.size);
                }
                ink
            }),
            inset: s.label.inset,
        }
    }

    /// The colour and the width of the gridline `at` (0 = top, 1 = bottom of the plot).
    pub(crate) fn grid(&self, at: f64) -> Option<(Rgba, f64)> {
        let (f, w) = self.grid.as_ref()?;
        Some((f.along(self.first, at)?, *w))
    }

    /// The lines of a box whose fill `own` has no line around it.
    pub(crate) fn point_line(&self, own: Rgba) -> (Rgba, f64) {
        let of = |(f, w): &(ExFill, f64)| Some((f.along(own, 0.0)?, *w));
        self.point_line.as_ref().and_then(of).unwrap_or((own, 2.25))
    }

    pub(crate) fn axis(&self) -> Option<(Rgba, f64)> {
        self.axis
    }

    /// Does the fill of a point match its line? The lines of a box are darker then; a gradient counts
    /// as white (measured on the eight styles of box charts).
    pub(crate) fn same(&self, own: Rgba, line: Rgba) -> bool {
        match &self.point {
            ExFill::Gradient(..) => line == Rgba(255, 255, 255, 255),
            f => f.flat(own) == Some(line),
        }
    }
}

/// The size of the text `w`, `usual` without a style part.
pub(crate) fn size(style: Option<&ExStyle>, w: Words, usual: f64) -> f64 {
    style.map_or(usual, |s| s.inks[w as usize].size)
}

/// The colour to draw the text `w` in: a stand-in for its look in the style part, else `usual`.
pub(crate) fn ink(style: Option<&ExStyle>, w: Words, usual: Rgba) -> Rgba {
    style.map_or(usual, |_| w.mark())
}

/// `text` as the style part writes the text `w`.
pub(crate) fn spelled(style: Option<&ExStyle>, w: Words, text: &str) -> String {
    if style.is_some_and(|s| s.inks[w as usize].caps) {
        text.to_uppercase()
    } else {
        text.to_owned()
    }
}

/// The look of text drawn in `c`: a stand-in of [`ink`], or the automatic colour of texts, which `own`
/// replaces.
pub(crate) fn look_of(style: Option<&ExStyle>, c: Rgba, own: Option<Rgba>) -> (Rgba, Pen) {
    // The words of a region map have no entry: they look like the names of categories.
    let known = Words::of(c).or((style.is_some() && c == TEXT).then_some(Words::Categories));
    match (style, known) {
        (Some(s), Some(w)) => {
            let i = s.inks[w as usize];
            // A colour of the chart's own goes first, but for the labels on the points.
            let c = own.filter(|_| w != Words::Labels).unwrap_or(i.color);
            (c, i.pen)
        }
        _ if c == TEXT => (own.unwrap_or(c), Pen::default()),
        _ => (c, Pen::default()),
    }
}

/// The line around a point of colour `own`: what the series says, else the style part.
pub(crate) fn part_line(own: Option<PartLine>, s: &PartStyle, color: &ColorFn<'_>) -> PartLine {
    if let Some(l) = own {
        return l;
    }
    let Some((StyleFill::Solid(c), w)) = &s.point.line else {
        return PartLine::None;
    };
    PartLine::told(Some(c), *w, color)
}
