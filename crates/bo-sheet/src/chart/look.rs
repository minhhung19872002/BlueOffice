//! Chart formatting resolved for drawing (CORE-CHART-007): the colours, widths and switches of
//! a [`ChartFormat`] (series treatment, chart and plot area, gridlines, text, data labels) as
//! the renderer uses them, and the painting of filled series shapes.

use super::ex_style::{self, ExStyle, Tone, Words};
use super::{fmt_num, Align, ColorFn, LabelFn, Place, AXIS, GRID};
use crate::numfmt::Locale;
use bo_model::chart_style::{ChartFormat, DataLabels, SeriesFill};
use bo_model::sheet::ChartColor;
use bo_render::{Command, Paint, PathSeg, Rgba, Stroke};

/// EMU per point.
const EMU_PT: f64 = 12_700.0;

/// The line around the parts of an extended chart.
#[derive(Clone)]
pub(crate) enum PartLine {
    None,
    /// A colour, which may be made of that of the part itself, and a width in points.
    Of(Tone, f64),
}

impl PartLine {
    /// The line of colour `c` (`None` = no line), `w` EMU wide.
    pub(crate) fn told(c: Option<&ChartColor>, w: u32, color: &ColorFn<'_>) -> PartLine {
        let w = (f64::from(w) / EMU_PT).clamp(0.0, 12.0);
        c.map_or(PartLine::None, |c| PartLine::Of(Tone::new(c, color), w))
    }

    /// The colour and the width around a part filled with `fill`.
    pub(crate) fn around(&self, fill: Rgba) -> Option<(Rgba, f64)> {
        match self {
            PartLine::None => None,
            PartLine::Of(c, w) => Some((c.on(fill), *w)),
        }
    }
}

/// The look of one chart.
#[derive(Clone)]
pub(crate) struct Look {
    pub fill: SeriesFill,
    pub outline: Option<Rgba>,
    pub outline_w: f64,
    /// The line around the parts of an extended chart ([`ChartFormat::part_line`]).
    pub part_line: PartLine,
    /// What the style part of an extended chart says.
    pub ex: Option<Box<ExStyle>>,
    /// Series of an extended chart that have a fill of their own, which goes before the style part.
    pub plain: Vec<bool>,
    /// The parts of the chart are boxes.
    pub boxes: bool,
    pub line_w: f64,
    pub markers: bool,
    pub shadow: bool,
    /// Gap between bar groups as a share of a bar (§21.2.2.75 gapWidth / 100).
    pub gap: f64,
    pub chart_fill: Option<Rgba>,
    pub chart_line: Option<Rgba>,
    pub area_shadow: bool,
    pub plot_fill: Option<Rgba>,
    pub grid: Option<Rgba>,
    pub grid_w: Option<f64>,
    pub axis: Option<Rgba>,
    pub text: Option<Rgba>,
    /// Base font size in points.
    pub font: Option<f64>,
    /// Title size in points (the title's own runs).
    pub title_font: Option<f64>,
    pub val_grid: bool,
    pub cat_grid: bool,
    pub labels: Option<DataLabels>,
    /// §21.2.2.156 roundedCorners of the chart area.
    pub rounded: bool,
    /// Axis line width in points (`None` = the renderer's).
    pub axis_w: Option<f64>,
    /// The axis lines have no colour of their own.
    pub axis_auto: bool,
    /// Line colours the value axes say themselves (primary, secondary).
    pub own_axes: [Option<Rgba>; 2],
    /// Colours of minor gridlines that are not that of the major ones (categories, values).
    pub own_minor: [Option<Rgba>; 2],
    /// Colour of minor gridlines where the gridlines are automatic.
    pub auto_minor: Option<Rgba>,
    /// Width of the automatic lines in points: that of the first line style of the theme
    /// (§20.1.4.1.21 lnStyleLst), half a point without one.
    pub thin: f64,
    /// Width of the chart area's border in points: a border of the file's own (§21.2.2.29 spPr ln,
    /// written 9525 EMU) is 0.75 pt, as the reference draws the default chart's `#D9D9D9` frame
    /// (r13-23).
    pub frame_w: f64,
    /// The reference's margins in documents and on sheets ([`super::classic_legend`],
    /// `draw_xy_plain`), for charts without formatting.
    pub classic: bool,
    /// The automatic layout of a chart on a slide or a page ([`super::auto_layout`]).
    pub page: bool,
    /// On a slide.
    pub slide: bool,
    /// The plot starts no further left (beside the names of a data table).
    pub plot_left: f64,
    /// What the bubbles of a chart on a page go by: the smaller side of the area between the title and
    /// the legend, with the titles of the axes and 6 pt more all around (measured: 358.5 pt in a
    /// chart of 640 × 426.6, 178.1 in one of 401.3 × 217.8, 231.4 in one of 501.6 × 290.4).
    pub bubble_side: Option<f64>,
    /// The places of a date axis (§21.2.2.39).
    pub dates: Option<super::date_axis::Dates>,
}

impl Look {
    pub(crate) fn new(f: &ChartFormat, color: &ColorFn<'_>) -> Look {
        let c = |x: &Option<bo_model::sheet::ChartColor>| x.as_ref().map(|x| color(Some(x), 0));
        Look {
            fill: f.series_fill,
            outline: c(&f.outline),
            outline_w: if f.outline_w == 0 {
                0.75
            } else {
                f64::from(f.outline_w) / EMU_PT
            },
            part_line: PartLine::None,
            ex: None,
            plain: Vec::new(),
            boxes: false,
            line_w: f
                .line_w
                .map_or(2.0, |w| (f64::from(w) / EMU_PT).clamp(0.25, 12.0)),
            markers: f.markers,
            shadow: f.shadow,
            gap: f64::from(f.gap_width.unwrap_or(150).min(500)) / 100.0,
            chart_fill: c(&f.chart_fill),
            chart_line: c(&f.chart_line),
            area_shadow: f.chart_shadow,
            plot_fill: c(&f.plot_fill),
            grid: c(&f.grid_color),
            grid_w: f.grid_w.map(|w| f64::from(w) / EMU_PT),
            axis: c(&f.axis_line),
            text: c(&f.text_color),
            font: f.font_size.map(|s| (f64::from(s) / 100.0).clamp(5.0, 28.0)),
            title_font: f
                .title_size
                .map(|s| (f64::from(s) / 100.0).clamp(5.0, 48.0)),
            val_grid: !f.hide_val_grid,
            cat_grid: f.cat_grid,
            labels: f.data_labels.clone().filter(DataLabels::any).map(|mut d| {
                super::elements::resolve_ink(&mut d, &|c| color(Some(c), 0));
                d
            }),
            rounded: f.rounded,
            axis_w: None,
            own_axes: [None; 2],
            own_minor: [None; 2],
            auto_minor: None,
            axis_auto: f.axis_line.is_none(),
            thin: 0.5,
            frame_w: 0.75,
            classic: false,
            page: false,
            slide: false,
            plot_left: 0.0,
            bubble_side: None,
            dates: None,
        }
    }

    /// The automatic look of each part the chart says nothing about, whatever its other parts are
    /// (black-box: exports of one chart with none, one or another of its parts formatted, from the
    /// three reference applications): black text, gridlines and axis lines — `#898989` where the part
    /// has a `c14:style` ([`ChartFormat::tinted`]; the colours in the vector exports) — as wide as the
    /// first line style of the theme (`theme_w`, EMU; measured with 3175 – 19050), series lines three times
    /// that (five or seven times with the bolder styles); in documents and on sheets (`framed`) a white area in a `#898989`
    /// frame, on slides neither.
    pub(crate) fn automatic(&mut self, f: &ChartFormat, framed: bool, theme_w: Option<u32>) {
        const BLACK: Rgba = Rgba(0, 0, 0, 255);
        const WHITE: Rgba = Rgba(255, 255, 255, 255);
        const GREY: Rgba = Rgba(0x89, 0x89, 0x89, 255);
        let rule = if f.tinted { GREY } else { BLACK };
        let line = theme_w.map_or(0.5, |w| (f64::from(w) / EMU_PT).clamp(0.1, 12.0));
        self.thin = line;
        if f.line_w.is_none() {
            // §21.2.2.203 style, measured with 19 of the 48.
            let times = match f.style {
                None | Some(..=8) => 3.0,
                Some(25..=32) => 7.0,
                Some(_) => 5.0,
            };
            self.line_w = times * line;
        }
        self.text.get_or_insert(BLACK);
        if self.grid.is_none() {
            // Half as dark in linear light (measured: #BCBCBC beside black).
            self.auto_minor = Some(half_light(rule));
            self.grid_w.get_or_insert(line);
        }
        self.grid.get_or_insert(rule);
        if self.axis.is_none() {
            self.axis_w = Some(line);
        }
        self.axis_auto = self.axis.is_none();
        self.axis.get_or_insert(rule);
        if framed {
            if !f.chart_no_line && self.chart_line.is_none() {
                self.chart_line = Some(GREY);
                self.frame_w = line;
            }
            if !f.chart_no_fill {
                self.chart_fill.get_or_insert(WHITE);
            }
            if f.plot_auto {
                self.plot_fill
                    .get_or_insert(self.chart_fill.map_or(Rgba(0, 0, 0, 0), |_| WHITE));
            }
        }
    }

    /// The parts an extended chart ([MS-ODRAWXML] chartex: waterfall, funnel, treemap…)
    /// says nothing about: a white area in a light frame in documents and on sheets; 9 pt text and a
    /// 14 pt title everywhere (measured on slides with charts 288 and 378 pt high). The text is a
    /// 65 % tint of the theme's text colour (#595959), lines and frame are one of 15 % (#D9D9D9) and
    /// .75 pt wide, on sheets and on slides alike.
    ///
    /// Where the file has a style part, that says all of this.
    pub(crate) fn extended(
        &mut self,
        f: &ChartFormat,
        (place, tree): (Place, bool),
        color: &ColorFn<'_>,
    ) {
        let framed = place == Place::Sheet;
        let own = f
            .part_line
            .as_ref()
            .map(|(c, w)| PartLine::told(c.as_ref(), *w, color));
        if let Some(s) = &f.part_style {
            let mut ex = ExStyle::new(s, self.font, color);
            if place == Place::Slide {
                ex.leave_out(s.area_optional);
            }
            self.part_line = ex_style::part_line(own, s, color);
            self.title_font
                .get_or_insert(ex_style::size(Some(&ex), Words::Title, 14.0));
            self.font.get_or_insert(9.0);
            if self.chart_line.is_none() && !f.chart_no_line {
                if let Some((c, w)) = ex.area_line {
                    self.chart_line = Some(c);
                    self.frame_w = w;
                }
            }
            if let Some((c, w)) = ex.axis() {
                self.axis.get_or_insert(c);
                self.axis_w = Some(w);
            }
            self.ex = Some(Box::new(ex));
            return;
        }
        // What a new chart has.
        self.part_line = own.unwrap_or(if tree {
            PartLine::Of(Tone::Fixed(Rgba(255, 255, 255, 255)), 1.5)
        } else {
            PartLine::None
        });
        let grey = |part: i32| {
            let mods = vec![
                ("lumMod".to_owned(), part * 1_000),
                ("lumOff".to_owned(), (100 - part) * 1_000),
            ];
            color(Some(&ChartColor::SchemeMod("tx1".into(), mods)), 0)
        };
        let light = grey(15);
        self.text.get_or_insert_with(|| grey(65));
        self.grid.get_or_insert(light);
        self.axis.get_or_insert(light);
        if framed {
            if !f.chart_no_fill {
                self.chart_fill.get_or_insert(Rgba(255, 255, 255, 255));
            }
            if !f.chart_no_line && self.chart_line.is_none() {
                self.chart_line = Some(light);
                self.frame_w = 0.75;
            }
        }
        let font = *self.font.get_or_insert(9.0);
        self.title_font.get_or_insert(font * 14.0 / 9.0);
    }

    /// §20.1.8.49 outerShdw of the chart area: 4 pt soft, 3 pt down and to the right, 40 % black,
    /// around the area only, also when that has no fill (measured on the reference app).
    pub(crate) fn draw_area_shadow(&self, w: f64, h: f64, out: &mut Vec<Command>) {
        const BLUR: f32 = 4.0;
        if !self.area_shadow {
            return;
        }
        let off = (3.0 * std::f64::consts::FRAC_1_SQRT_2) as f32;
        let (x1, y1, room) = (w as f32, h as f32, off + 2.0 * BLUR);
        // The area is a hole in the clip: it goes round the other way.
        let mut around = vec![
            PathSeg::M(-room, -room),
            PathSeg::L(x1 + room, -room),
            PathSeg::L(x1 + room, y1 + room),
            PathSeg::L(-room, y1 + room),
            PathSeg::Z,
        ];
        around.extend([
            PathSeg::M(0.0, 0.0),
            PathSeg::L(0.0, y1),
            PathSeg::L(x1, y1),
            PathSeg::L(x1, 0.0),
            PathSeg::Z,
        ]);
        out.push(Command::PushClipPath { segs: around });
        out.push(Command::BlurPath {
            segs: vec![
                PathSeg::M(off, off),
                PathSeg::L(x1 + off, off),
                PathSeg::L(x1 + off, y1 + off),
                PathSeg::L(off, y1 + off),
                PathSeg::Z,
            ],
            color: Rgba(0, 0, 0, 102),
            radius: BLUR,
            spread: 0.0,
        });
        out.push(Command::PopClip);
    }

    /// The chart area outline (`w × h` at the origin, inset by half the line): square corners, or
    /// with §21.2.2.156 roundedCorners quarter circles of a radius of 6 % of the shorter side (at
    /// most 10 pt) — BlueOffice's rendering of the flag, which the schema leaves to the application.
    pub(crate) fn area_path(&self, w: f64, h: f64) -> Vec<PathSeg> {
        let (x0, y0, x1, y1) = (0.25, 0.25, w - 0.25, h - 0.25);
        let f = |v: f64| v as f32;
        if !self.rounded {
            return vec![
                PathSeg::M(f(x0), f(y0)),
                PathSeg::L(f(x1), f(y0)),
                PathSeg::L(f(x1), f(y1)),
                PathSeg::L(f(x0), f(y1)),
                PathSeg::Z,
            ];
        }
        let r = (w.min(h) * 0.06).clamp(0.0, 10.0);
        // Cubic Bézier quarter circle: control points at 0.5523 r from the corner's ends.
        let k = r * (1.0 - 0.552_284_75);
        vec![
            PathSeg::M(f(x0 + r), f(y0)),
            PathSeg::L(f(x1 - r), f(y0)),
            PathSeg::C(f(x1 - k), f(y0), f(x1), f(y0 + k), f(x1), f(y0 + r)),
            PathSeg::L(f(x1), f(y1 - r)),
            PathSeg::C(f(x1), f(y1 - k), f(x1 - k), f(y1), f(x1 - r), f(y1)),
            PathSeg::L(f(x0 + r), f(y1)),
            PathSeg::C(f(x0 + k), f(y1), f(x0), f(y1 - k), f(x0), f(y1 - r)),
            PathSeg::L(f(x0), f(y0 + r)),
            PathSeg::C(f(x0), f(y0 + k), f(x0 + k), f(y0), f(x0 + r), f(y0)),
            PathSeg::Z,
        ]
    }

    /// Gridlines and axis lines drawn by the plot renderers in their default colours take the
    /// format's colours.
    pub(crate) fn recolor(&self, cmds: &mut [Command]) {
        let map = |c: &mut Rgba, w: &mut f32| {
            if *c == GRID {
                if let Some(g) = self.grid {
                    *c = g;
                }
                if let Some(gw) = self.grid_w {
                    *w = gw as f32;
                }
            } else if *c == super::elements::GRID_MINOR {
                // Minor gridlines say the line of the major ones (§21.2.2.109), or their own.
                if let Some(g) = self.auto_minor.or(self.grid) {
                    *c = g;
                }
                if let Some(gw) = self.grid_w {
                    *w = gw as f32;
                }
            } else if *c == AXIS {
                if let Some(a) = self.axis {
                    *c = a;
                }
                if let Some(aw) = self.axis_w {
                    *w = aw as f32;
                }
            }
        };
        for cmd in cmds {
            match cmd {
                Command::Line { color, width, .. } => map(color, width),
                Command::Path {
                    stroke: Some(s), ..
                } => map(&mut s.color, &mut s.width),
                _ => {}
            }
        }
    }

    /// Paints a filled series shape (`segs`, bounding box `bbox` = l, t, r, b) in colour `c`:
    /// shadow, fill treatment and outline.
    pub(crate) fn shape(
        &self,
        segs: Vec<PathSeg>,
        bbox: [f64; 4],
        c: Rgba,
        out: &mut Vec<Command>,
    ) {
        if self.shadow {
            let off = |s: &PathSeg| match *s {
                PathSeg::M(x, y) => PathSeg::M(x + 1.0, y + 1.5),
                PathSeg::L(x, y) => PathSeg::L(x + 1.0, y + 1.5),
                PathSeg::Q(a, b, x, y) => PathSeg::Q(a + 1.0, b + 1.5, x + 1.0, y + 1.5),
                PathSeg::C(a, b, c2, d, x, y) => {
                    PathSeg::C(a + 1.0, b + 1.5, c2 + 1.0, d + 1.5, x + 1.0, y + 1.5)
                }
                PathSeg::Z => PathSeg::Z,
            };
            out.push(Command::Path {
                segs: segs.iter().map(off).collect(),
                fill: Some(Paint::Solid {
                    color: Rgba(0, 0, 0, 70),
                }),
                stroke: None,
            });
        }
        let Rgba(r, g, b, _) = c;
        let fill = match self.fill {
            SeriesFill::Solid => Some(Paint::Solid { color: c }),
            SeriesFill::Soft => Some(Paint::Solid {
                color: Rgba(r, g, b, 166),
            }),
            // A lighter tint at the top (lumMod 60 % + lumOff 40 %) down to the colour.
            SeriesFill::Gradient => Some(Paint::Linear {
                x1: bbox[0] as f32,
                y1: bbox[1] as f32,
                x2: bbox[0] as f32,
                y2: bbox[3] as f32,
                stops: {
                    let Rgba(r0, g0, b0, a0) = tint(c, 0.4);
                    super::ex_style::shaded(vec![(0.0, [r0, g0, b0, a0]), (1.0, [r, g, b, c.3])])
                },
            }),
            SeriesFill::Outline => None,
        };
        let stroke = match (self.fill, self.outline) {
            (SeriesFill::Outline, _) => Some(stroke(c, self.outline_w.max(1.5))),
            (_, Some(o)) => Some(stroke(o, self.outline_w)),
            _ => None,
        };
        out.push(Command::Path { segs, fill, stroke });
    }

    /// A filled rectangle series shape (bars, columns).
    pub(crate) fn bar(&self, [x, y, w, h]: [f64; 4], c: Rgba, out: &mut Vec<Command>) {
        if self.fill == SeriesFill::Solid && self.outline.is_none() && !self.shadow {
            out.push(super::rect(x, y, w, h, c));
            return;
        }
        let (w, h) = (w.max(0.0), h.max(0.0));
        let segs = vec![
            PathSeg::M(x as f32, y as f32),
            PathSeg::L((x + w) as f32, y as f32),
            PathSeg::L((x + w) as f32, (y + h) as f32),
            PathSeg::L(x as f32, (y + h) as f32),
            PathSeg::Z,
        ];
        self.shape(segs, [x, y, x + w, y + h], c, out);
    }

    /// Line markers (§21.2.2.106): small circles at the points.
    pub(crate) fn markers(&self, pts: &[(f64, f64)], c: Rgba, out: &mut Vec<Command>) {
        if !self.markers {
            return;
        }
        let r = (self.line_w * 1.6).clamp(2.0, 5.0);
        for (x, y) in pts {
            out.push(Command::Path {
                segs: super::circle(*x, *y, r),
                fill: Some(Paint::Solid { color: c }),
                stroke: Some(stroke(Rgba(255, 255, 255, 255), 0.75)),
            });
        }
    }

    /// Text of a data label (§21.2.2.49): series name, category, value and percentage, joined by
    /// `", "`.
    pub(crate) fn label_text(
        &self,
        series: &str,
        cat: &str,
        v: f64,
        percent: Option<f64>,
        locale: &Locale,
    ) -> Option<String> {
        let d = self.labels.as_ref()?;
        let mut parts = Vec::new();
        if d.series {
            parts.push(series.to_owned());
        }
        if d.category {
            parts.push(cat.to_owned());
        }
        if d.value {
            parts.push(fmt_num(v, locale));
        }
        if let Some(p) = percent.filter(|_| d.percent) {
            parts.push(format!("{}%", (p * 100.0).round()));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

/// Draws a data label centred on `(x, y)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn put_label(
    text: &str,
    x: f64,
    y: f64,
    font: f64,
    ink: Rgba,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let w = font * (text.chars().count() as f64 * 0.6 + 1.0);
    label(
        text,
        [x - w / 2.0, y - font * 0.7, x + w / 2.0, y + font * 0.7],
        Align::Center,
        font,
        ink,
        out,
    );
}

fn stroke(c: Rgba, w: f64) -> Stroke {
    Stroke {
        width: w as f32,
        color: c,
        dash: vec![],
        cap: "butt".into(),
        join: "miter".into(),
    }
}

/// The colour halfway to white in linear light.
fn half_light(Rgba(r, g, b, a): Rgba) -> Rgba {
    let half = |v: u8| {
        let v = f64::from(v) / 255.0;
        let light = if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        };
        let out = 1.055 * f64::midpoint(light, 1.0).powf(1.0 / 2.4) - 0.055;
        (out * 255.0).round() as u8
    };
    Rgba(half(r), half(g), half(b), a)
}

/// `c` lightened towards white by `k` (0..=1).
pub(crate) fn tint(Rgba(r, g, b, a): Rgba, k: f64) -> Rgba {
    let t = |v: u8| {
        (f64::from(v) + (255.0 - f64::from(v)) * k)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Rgba(t(r), t(g), t(b), a)
}
