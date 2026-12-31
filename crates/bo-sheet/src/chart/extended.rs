//! The extended charts ([MS-ODRAWXML] 2.24 chartex: waterfall, funnel, histogram, Pareto, box and
//! whisker, treemap, sunburst). Their places are measured in points on exports of the reference
//! spreadsheet, on charts of 502 × 290 with labels of 9 pt and a title of 14.

use super::ex_style::{ink, readable, size, spelled, unite, ExFill, Words};
use super::{
    auto_layout, automatic_scale, bins, circle, fmt_num, hline, look, polyline, quartiles, rect,
    short_num, squarify, text_width_in, top_groups, vline, wedge, Align, ColorFn, LabelFn, Look,
    Ser, AXIS, GRID, TEXT,
};
use crate::numfmt::Locale;
use bo_model::sheet::{AxisOptions, Chart, ChartKind, ChartPlot};
use bo_render::{Command, Paint, PathSeg, Rgba, Stroke};

/// Free space at the edges of the chart.
const EDGE: f64 = auto_layout::EDGE;
/// From the text beside a plot to the plot.
const GAP: f64 = 6.4;
/// Height of the band with the name of a group of a treemap in ems.
const BAND: f64 = 2.05;
const WHITE: Rgba = Rgba(255, 255, 255, 255);
/// Size of the keys of a legend and from one to its name, whatever the size of the text.
const KEY: f64 = 7.1;
const NEAR: f64 = 3.9;

/// From the bottom of the title to the plot (a funnel begins 27.4 pt down, under 14 pt).
pub(super) const UNDER_TITLE: f64 = 3.3;
/// How much higher than in other charts the title stands.
pub(super) const TITLE_UP: f64 = 2.0;

/// The legend above the plot (the place it has unless moved) or `below` it: one centred row with keys
/// of 7.1 pt at the `edge` of the room of the plot.
/// They are painted like the parts of the chart.
/// Returns where the plot may begin or end, `None` when the row is too wide.
pub(super) fn legend_row(
    entries: &[(String, Rgba)],
    look: &Look,
    (w, edge, below): (f64, f64, bool),
    font: f64,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> Option<f64> {
    let (font, ink) = of(look, Words::Legend, font, TEXT);
    let (key, near, far) = (KEY, NEAR, 7.3);
    let widths: Vec<f64> = entries
        .iter()
        .map(|e| text_width_in(label, &e.0, font, ink))
        .collect();
    let n = entries.len() as f64;
    let whole = widths.iter().sum::<f64>() + n * (key + near + far) - far;
    if entries.is_empty() || whole > w - 2.0 * EDGE {
        return None;
    }
    // Measured on charts of 576 × 288 pt of four kinds at 9 pt, and at 12 pt on slides.
    let (mid, rest) = if below {
        (edge - 12.0, edge - 28.8)
    } else {
        (edge + 11.4, edge + 27.9)
    };
    let mut x = (w - whole) / 2.0;
    legend_box(look, [x, mid, x + whole, mid], out);
    for (i, ((name, color), wide)) in entries.iter().zip(widths).enumerate() {
        legend_key(look, [x, mid - key / 2.0, key, key], (i, *color), out);
        x += key + near;
        let y = mid + 0.05 * font;
        let r = [x, y - 0.7 * font, x + wide + font, y + 0.7 * font];
        label(name, r, Align::Left, font, ink, out);
        x += wide + far;
    }
    Some(rest)
}

/// The legend in a column at the right, or at the left: keys as in [`legend_row`], rows of two ems
/// about the middle of the room under the title, 10.4 pt from the edge and 13.85 from the plot, at the
/// left 14.5 and 9.4 (measured on charts of 401 × 218 and 576 × 288 pt). Returns the room it leaves.
pub(super) fn legend_column(
    entries: &[(String, Rgba)],
    look: &Look,
    at_left: bool,
    (w, font): (f64, f64),
    [l, t, r, b]: [f64; 4],
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> [f64; 4] {
    let (outer, inner) = if at_left { (14.5, 9.4) } else { (10.4, 13.85) };
    if entries.is_empty() {
        return [l, t, r, b];
    }
    let (font, ink) = of(look, Words::Legend, font, TEXT);
    let (key, near) = (KEY, NEAR);
    let names = entries
        .iter()
        .fold(0.0_f64, |m, e| m.max(text_width_in(label, &e.0, font, ink)))
        .min(0.4 * w);
    let wide = key + near + names;
    let x = if at_left { outer } else { w - outer - wide };
    let row = 2.0 * font;
    let first = f64::midpoint(t, b) - (entries.len() as f64 - 1.0) / 2.0 * row;
    let last = first + (entries.len() as f64 - 1.0) * row;
    legend_box(look, [x, first, x + wide, last], out);
    for (i, (name, color)) in entries.iter().enumerate() {
        let mid = first + i as f64 * row;
        legend_key(look, [x, mid - key / 2.0, key, key], (i, *color), out);
        let (tx, y) = (x + key + near, mid + 0.05 * font);
        let place = [tx, y - 0.7 * font, tx + names + font, y + 0.7 * font];
        label(name, place, Align::Left, font, ink, out);
    }
    if at_left {
        [x + wide + inner, t, r, b]
    } else {
        [l, t, x - inner, b]
    }
}

/// The fill behind the legend: 9 pt before the first key, 5.4 after the last name and 12.3 beyond the
/// middle of the rows (measured on the styles that have one).
fn legend_box(look: &Look, [l, first, r, last]: [f64; 4], out: &mut Vec<Command>) {
    if let Some(ex) = &look.ex {
        let at = [l - 9.0, first - 12.3, r + 5.4, last + 12.3];
        let [x, y] = [at[0], at[1]];
        let segs = box_path([x, y, at[2] - x, at[3] - y]);
        ex.legend.draw(segs, at, WHITE, None, out);
    }
}

/// The key of entry `i` of the legend, of colour `c`.
fn legend_key(look: &Look, place: [f64; 4], (i, c): (usize, Rgba), out: &mut Vec<Command>) {
    let line = if look.boxes && look.ex.is_some() {
        Some(box_line(look, c))
    } else {
        look.part_line.around(c)
    };
    match &look.ex {
        Some(ex) if !own_fill(look, i) => paint(&ex.point, place, c, line, out),
        _ => out.push(part(place, c, line)),
    }
}

/// The size and the colour of the text `w`, `font` and `usual` without a style part.
fn of(look: &Look, w: Words, font: f64, usual: Rgba) -> (f64, Rgba) {
    let style = look.ex.as_deref();
    (size(style, w, font), ink(style, w, usual))
}

/// Has series `i` a fill of its own?
fn own_fill(look: &Look, i: usize) -> bool {
    let of = look.plain.get(i).or(look.plain.last());
    of.copied().unwrap_or(false)
}

/// What the plots of the extended charts are drawn with.
#[derive(Clone, Copy)]
struct Cx<'a> {
    chart: &'a Chart,
    look: &'a Look,
    font: f64,
    locale: &'a Locale,
}

impl Cx<'_> {
    fn of(&self, w: Words) -> (f64, Rgba) {
        of(self.look, w, self.font, TEXT)
    }

    /// A bar, a cell or a ring part of colour `c`, which is its own when `plain`.
    fn bar(&self, place: [f64; 4], (c, plain): (Rgba, bool), out: &mut Vec<Command>) {
        let line = self.look.part_line.around(c);
        match &self.look.ex {
            Some(ex) if !plain => paint(&ex.point, place, c, line, out),
            _ if line.is_some() => out.push(part(place, c, line)),
            _ => self.look.bar(place, c, out),
        }
    }
}

/// Are the labels of an axis shown?
fn labelled(o: &AxisOptions) -> bool {
    !o.deleted && o.label_pos.as_deref() != Some("none")
}

/// Height of a line of labels of a value axis: whole pixels of 1.22 em (measured with 9 pt labels on
/// plots 14 to 128 pt high).
fn value_line(font: f64) -> f64 {
    (1.22 * font / 0.75).floor() * 0.75
}

/// The room between the plot and the chart's edges, and the scale of the value axis.
struct Plot {
    area: [f64; 4],
    scale: (f64, f64, f64),
    /// The labels of the values are shown.
    values: bool,
}

impl Plot {
    /// A plot with categories under it and values from `lo` to `hi` beside it, in `[l, t, r, b]`;
    /// with a second axis, whose longest label is `second` wide, both stand further inside.
    ///
    /// The values take the finest unit that leaves a line of labels between the gridlines but one; the
    /// labels are shown only where they all have a line (measured on a sweep of 30 heights and on
    /// the 24 styles of histograms, waterfalls and box charts).
    fn new(
        cx: Cx<'_>,
        room: [f64; 4],
        (lo, hi): (f64, f64),
        second: Option<f64>,
        label: &mut LabelFn<'_>,
        out: &mut Vec<Command>,
    ) -> Plot {
        let [l, t, r, b] = titles_room(cx, room);
        let ((font, ink), (names, _)) = (cx.of(Words::Values), cx.of(Words::Categories));
        let axes = &cx.chart.axes;
        // Half a label above, a line of names below.
        let mut top = t + 0.49 * font;
        let bottom = if labelled(&axes.cat) {
            b - auto_layout::line(names) - EDGE
        } else {
            b
        };
        let hi = if hi > lo { hi } else { lo + 1.0 };
        let (high, line) = (bottom - top, value_line(font));
        // Labels that are not wanted ask for no room.
        let shown = labelled(&axes.val);
        let scale = automatic_scale(lo, hi, |n| !shown || high >= (n - 1.0) * line).unwrap_or((
            lo,
            hi,
            hi - lo,
        ));
        let values = shown && high >= (steps(scale).len() as f64 - 1.0) * line - 1e-6;
        let mut left = l;
        if values {
            let widest = steps(scale).into_iter().fold(0.0_f64, |w, v| {
                w.max(text_width_in(label, &fmt_num(v, cx.locale), font, ink))
            });
            let inner = if second.is_some() { GAP } else { 0.0 };
            left += inner + widest + GAP;
        } else {
            top = t;
        }
        let right = second.map_or(0.0, |w| w + 2.0 * GAP);
        let left = left.min(r - 1.0);
        let area = [
            left,
            top,
            (r - right).max(left + 1.0),
            bottom.max(top + 1.0),
        ];
        titles(cx, room, area, label, out);
        Plot {
            area,
            scale,
            values,
        }
    }

    fn y(&self, v: f64) -> f64 {
        let ([_, t, _, b], (lo, hi, _)) = (self.area, self.scale);
        b - ((v - lo) / (hi - lo)).clamp(0.0, 1.0) * (b - t)
    }

    fn slot(&self, n: usize) -> f64 {
        (self.area[2] - self.area[0]) / n.max(1) as f64
    }

    /// Gridlines, `n` slots of them along the categories, and the labels of the values.
    fn grid(&self, cx: Cx<'_>, n: usize, label: &mut LabelFn<'_>, out: &mut Vec<Command>) {
        let [l, t, r, b] = self.area;
        // The line of the style part, unless the chart has a colour of its own.
        let line = |at: f64| match cx.look.ex.as_ref().filter(|_| cx.look.grid.is_none()) {
            Some(ex) => ex.grid(at),
            None => Some((GRID, 0.75)),
        };
        if cx.look.cat_grid && n < 1_000 {
            if let Some((c, w)) = line(0.5) {
                let slot = self.slot(n);
                out.extend((0..=n).map(|i| vline(l + i as f64 * slot, t, b, c, w)));
            }
        }
        for v in steps(self.scale) {
            let y = self.y(v);
            if cx.look.val_grid {
                if let Some((c, w)) = line((y - t) / (b - t)) {
                    out.push(hline(l, r, y, c, w));
                }
            }
            if self.values {
                let text = fmt_num(v, cx.locale);
                beside(&text, (l, y), true, cx.of(Words::Values), label, out);
            }
        }
    }

    /// The lines of the axes, at the bottom of the plot also where that is not zero (measured).
    fn lines(&self, cx: Cx<'_>, second: bool, out: &mut Vec<Command>) {
        if cx.look.ex.is_some() && cx.look.axis.is_none() {
            return;
        }
        let [l, t, r, b] = self.area;
        if !cx.chart.axes.cat.deleted {
            out.push(hline(l, r, b, AXIS, 0.75));
        }
        if !cx.chart.axes.val.deleted {
            out.push(vline(l, t, b, AXIS, 0.75));
        }
        if second {
            out.push(vline(r, t, b, AXIS, 0.75));
        }
    }

    /// The names of the categories under their slots, as many as fit.
    fn names(&self, cx: Cx<'_>, names: &[String], label: &mut LabelFn<'_>, out: &mut Vec<Command>) {
        if !labelled(&cx.chart.axes.cat) {
            return;
        }
        let (font, ink) = cx.of(Words::Categories);
        let [l, _, _, b] = self.area;
        let slot = self.slot(names.len());
        let widest = names
            .iter()
            .fold(0.0_f64, |w, n| w.max(text_width_in(label, n, font, ink)));
        let every = ((widest + 0.3 * font) / slot).ceil().clamp(1.0, 1e6) as usize;
        let mid = b + EDGE + 0.76 * font;
        for (i, n) in names.iter().enumerate().step_by(every) {
            let x = l + (i as f64 + 0.5) * slot;
            let half = widest / 2.0 + font;
            let r = [x - half, mid - 0.7 * font, x + half, mid + 0.7 * font];
            label(n, r, Align::Center, font, ink, out);
        }
    }
}

/// The titles of the axis under and of the one beside a plot; those of a funnel's names stand beside it.
fn axis_titles<'a>(cx: Cx<'a>) -> (Option<&'a str>, Option<&'a str>) {
    let shown = |t: &'a Option<String>| t.as_deref().filter(|t| !t.is_empty());
    let (x, y) = (shown(&cx.chart.x_title), shown(&cx.chart.y_title));
    let kind = cx.chart.plots.first().map(|p| &p.kind);
    if kind == Some(&ChartKind::Funnel) {
        (None, x)
    } else {
        (x, y)
    }
}

/// `room` without the lines of the axis titles: each takes a line and the space beside a plot
/// (17.4 pt at 9 pt, measured).
fn titles_room(cx: Cx<'_>, [l, t, r, b]: [f64; 4]) -> [f64; 4] {
    let (under, beside) = axis_titles(cx);
    let line = auto_layout::line(cx.of(Words::AxisTitle).0) + GAP;
    let on = |t: Option<&str>| if t.is_some() { line } else { 0.0 };
    [
        (l + on(beside)).min(r - 1.0),
        t,
        r,
        (b - on(under)).max(t + 1.0),
    ]
}

/// The axis titles at the edges of `room`, about the middle of the plot `area`.
fn titles(
    cx: Cx<'_>,
    room: [f64; 4],
    [l, t, r, b]: [f64; 4],
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let (under, beside) = axis_titles(cx);
    let (font, ink) = cx.of(Words::AxisTitle);
    let style = cx.look.ex.as_deref();
    let half = 0.7 * font;
    if let Some(t) = under {
        let mid = room[3] - auto_layout::line(font) + 0.76 * font;
        let place = [l, mid - half, r, mid + half];
        let text = spelled(style, Words::AxisTitle, t);
        label(&text, place, Align::Center, font, ink, out);
    }
    if let Some(text) = beside {
        // Read from the bottom up.
        let (x, y) = (room[0] + half, f64::midpoint(t, b));
        out.push(Command::PushTransform {
            m: [0.0, -1.0, 1.0, 0.0, x as f32, y as f32],
        });
        let long = (b - t) / 2.0;
        let text = spelled(style, Words::AxisTitle, text);
        label(
            &text,
            [-long, -half, long, half],
            Align::Center,
            font,
            ink,
            out,
        );
        out.push(Command::PopTransform);
    }
}

/// The ticks of a scale.
fn steps((lo, hi, step): (f64, f64, f64)) -> Vec<f64> {
    let n = ((hi - lo) / step.max(1e-300)).round().clamp(1.0, 200.0) as usize;
    (0..=n).map(|k| lo + step * k as f64).collect()
}

/// A label left or right of `x`, centred on `y`.
fn beside(
    text: &str,
    (x, y): (f64, f64),
    left: bool,
    (font, ink): (f64, Rgba),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let y = y + 0.04 * font;
    let (a, b) = (y - 0.7 * font, y + 0.7 * font);
    if left {
        let r = [x - GAP - 20.0 * font, a, x - GAP, b];
        label(text, r, Align::Right, font, ink, out);
    } else {
        let r = [x + GAP, a, x + GAP + 20.0 * font, b];
        label(text, r, Align::Left, font, ink, out);
    }
}

/// The outline and the lines of a box: its colour, four fifths as bright.
fn darker(Rgba(r, g, b, a): Rgba) -> Rgba {
    let k = |v: u8| (f64::from(v) * 0.797).round() as u8;
    Rgba(k(r), k(g), k(b), a)
}

fn border(c: Rgba, width: f32) -> Stroke {
    Stroke {
        width,
        color: c,
        dash: vec![],
        cap: "butt".into(),
        join: "miter".into(),
    }
}

/// The colour and the width of the lines of a box of colour `c`. A line of the colour of the fill is
/// darker (measured on the eight styles).
fn box_line(look: &Look, c: Rgba) -> (Rgba, f64) {
    let Some(ex) = &look.ex else {
        return look.part_line.around(c).unwrap_or((darker(c), 0.75));
    };
    match look.part_line.around(c) {
        Some((line, w)) if ex.same(c, line) => (darker(line), w),
        Some(line) => line,
        None => ex.point_line(c),
    }
}

/// A rectangle of one colour with the line around it.
fn part(place: [f64; 4], fill: Rgba, line: Option<(Rgba, f64)>) -> Command {
    match line {
        Some((c, w)) => framed(place, fill, border(c, w as f32)),
        None => rect(place[0], place[1], place[2], place[3], fill),
    }
}

/// A rectangle painted as the style part says.
fn paint(
    fill: &ExFill,
    [x, y, w, h]: [f64; 4],
    c: Rgba,
    line: Option<(Rgba, f64)>,
    out: &mut Vec<Command>,
) {
    if let (Some(flat), None) = (fill.flat(c), line) {
        out.push(rect(x, y, w, h, flat));
        return;
    }
    let segs = box_path([x, y, w, h]);
    fill.draw(segs, [x, y, x + w, y + h], c, line, out);
}

/// The outline of a rectangle.
pub(super) fn box_path([x, y, w, h]: [f64; 4]) -> Vec<PathSeg> {
    let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
    vec![
        PathSeg::M(x0, y0),
        PathSeg::L(x1, y0),
        PathSeg::L(x1, y1),
        PathSeg::L(x0, y1),
        PathSeg::Z,
    ]
}

/// A rectangle with an outline.
fn framed(place: [f64; 4], fill: Rgba, line: Stroke) -> Command {
    Command::Path {
        segs: box_path(place),
        fill: Some(Paint::Solid { color: fill }),
        stroke: Some(line),
    }
}

/// `text` in lines at most `room` wide: broken between words, a longer word between letters. Empty
/// where not even a letter fits.
fn broken(text: &str, room: f64, (font, ink): (f64, Rgba), label: &mut LabelFn<'_>) -> Vec<String> {
    let mut fits = |t: &str| text_width_in(label, t, font, ink) <= room;
    if fits(text) || text.chars().count() > 200 {
        return vec![text.to_owned()];
    }
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(last) = lines.last_mut() {
            let both = format!("{last} {word}");
            if fits(&both) {
                *last = both;
                continue;
            }
        }
        let mut line = String::new();
        for c in word.chars() {
            line.push(c);
            if !fits(&line) {
                line.pop();
                if line.is_empty() {
                    return Vec::new();
                }
                lines.push(std::mem::replace(&mut line, c.to_string()));
            }
        }
        lines.push(line);
    }
    lines
}

/// Indices of `v`, the largest first.
fn descending(v: &[f64]) -> Vec<usize> {
    let mut ix: Vec<usize> = (0..v.len()).collect();
    ix.sort_by(|a, b| v[*b].total_cmp(&v[*a]));
    ix
}

/// Draws an extended chart in the area `[l, t, r, b]` between the title or the legend and the edges.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    chart: &Chart,
    p: &ChartPlot,
    ss: &[Ser],
    area: [f64; 4],
    (font, locale, look): (f64, &Locale, &Look),
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let Some(s) = ss.first() else { return };
    let from = out.len();
    let mut vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0)).collect();
    let cx = Cx {
        chart,
        look,
        font,
        locale,
    };
    match p.kind {
        ChartKind::Waterfall => waterfall(s, &vals, area, cx, color, label, out),
        ChartKind::Funnel => funnel(s, &vals, area, cx, label, out),
        ChartKind::Histogram | ChartKind::Pareto => {
            columns(p, ss, area, cx, color, label, out);
        }
        ChartKind::BoxWhisker => boxes(p, ss, area, cx, label, out),
        ChartKind::Treemap | ChartKind::Sunburst => {
            // The labels say how many leaves there are; a damaged file has fewer values.
            let leaves = s.levels.iter().map(Vec::len).max().unwrap_or(0);
            vals.resize(vals.len().max(leaves).max(s.cats.len()), 0.0);
            for v in &mut vals {
                *v = v.max(0.0);
            }
            if p.kind == ChartKind::Treemap {
                treemap(s, &vals, area, cx, color, label, out);
            } else {
                sunburst(s, &vals, area, cx, color, label, out);
            }
        }
        _ => {}
    }
    if look.ex.is_some() {
        if let Some(cmds) = out.get_mut(from..) {
            unite(cmds);
        }
    }
}

/// The data label of a column ([MS-ODRAWXML] cx:dataLabels): beyond its end, or within it with
/// `pos="ctr"` / `inEnd` / `inBase`, or right of it with `r`.
fn column_label(
    s: &Ser,
    (i, v): (usize, f64),
    cat: Option<&String>,
    [x, y, w, h]: [f64; 4],
    (cx, top): (Cx<'_>, f64),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let look = cx.look;
    let cat = cat.or(s.cats.get(i)).map_or("", String::as_str);
    let Some(text) = look.label_text(&s.name, cat, v, None, cx.locale) else {
        return;
    };
    let pos = look.labels.as_ref().and_then(|d| d.pos.as_deref());
    let (font, inside) = of(look, Words::Labels, cx.font, WHITE);
    let (_, outside) = of(look, Words::Labels, cx.font, TEXT);
    let mut mid = x + w / 2.0;
    // Half a line from the end of the bar, whose colour decides that of the text where its middle is
    // on the bar.
    let near = 0.62 * font;
    let within = |at: f64| {
        let on = at >= y && at <= y + h;
        let ink = match look.ex.as_ref().filter(|_| on) {
            Some(ex) => ex.inside(s.color),
            None => inside,
        };
        (at, ink)
    };
    let (at, ink) = match pos {
        Some("ctr") => within(y + h / 2.0),
        Some("inEnd") if v < 0.0 => within(y + h - near),
        Some("inBase") if v >= 0.0 => within(y + h - near),
        Some("inEnd" | "inBase") => within(y + near),
        Some("r") => {
            mid = x + w + text_width_in(label, &text, font, outside) / 2.0;
            (y + h / 2.0, outside)
        }
        _ if v < 0.0 => (y + h + 0.66 * font, outside),
        // Not beyond the top of the plot (measured).
        _ => ((y - 0.58 * font).max(top + 0.5 * font), outside),
    };
    look::put_label(&text, mid, at, font, ink, label, out);
}

/// Waterfall: each value goes on from where the one before it ended; totals stand on zero. The bars
/// have gaps of half their width unless the file says otherwise.
fn waterfall(
    s: &Ser,
    vals: &[f64],
    area: [f64; 4],
    cx: Cx<'_>,
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let mut run = 0.0;
    let bars: Vec<(f64, f64, usize)> = vals
        .iter()
        .enumerate()
        .map(|(i, v)| {
            if s.subtotals.contains(&i) {
                run = *v;
                return (0.0, run, 2);
            }
            let from = run;
            run += v;
            (from, run, usize::from(*v < 0.0))
        })
        .collect();
    let (lo, hi) = bars.iter().fold((0.0_f64, 0.0_f64), |(lo, hi), (a, z, _)| {
        (lo.min(a.min(*z)), hi.max(a.max(*z)))
    });
    let plot = Plot::new(cx, area, (lo, hi), None, label, out);
    plot.grid(cx, bars.len(), label, out);
    let slot = plot.slot(bars.len());
    let bar = slot / (1.0 + cx.look.gap);
    let joins = cx.look.ex.as_ref().map_or((GRID, 0.75), |ex| ex.connector);
    let left = |i: usize| plot.area[0] + i as f64 * slot + (slot - bar) / 2.0;
    for (i, (a, z, k)) in bars.iter().enumerate() {
        let (top, bottom) = (plot.y(a.max(*z)), plot.y(a.min(*z)));
        let b = [left(i), top, bar, (bottom - top).max(0.5)];
        let own = s.own(&[i]);
        // A colour of the series is that of all its bars.
        let all = own_fill(cx.look, 0).then_some(s.color);
        let own = own.or(all);
        let c = (own.unwrap_or_else(|| color(None, *k)), own.is_some());
        cx.bar(b, c, out);
        // A line to the next bar at the level reached.
        if i + 1 < bars.len() && !cx.chart.format.ex.no_connectors {
            let (c, w) = joins;
            out.push(hline(left(i) + bar, left(i + 1), plot.y(*z), c, w));
        }
        column_label(s, (i, vals[i]), None, b, (cx, plot.area[1]), label, out);
    }
    plot.lines(cx, false, out);
    plot.names(cx, &s.cats, label, out);
}

/// The automatic colour of group `i` of a treemap or sunburst: after the six of the palette they
/// come again darker, lighter and so on (`cs:variation` of a colour style; measured on 36 parts).
pub(crate) fn varied(color: &ColorFn<'_>, i: usize) -> Rgba {
    const MODS: [&[(&str, i32)]; 9] = [
        &[],
        &[("lumMod", 60_000)],
        &[("lumMod", 80_000), ("lumOff", 20_000)],
        &[("lumMod", 80_000)],
        &[("lumMod", 60_000), ("lumOff", 40_000)],
        &[("lumMod", 50_000)],
        &[("lumMod", 70_000), ("lumOff", 30_000)],
        &[("lumMod", 70_000)],
        &[("lumMod", 50_000), ("lumOff", 50_000)],
    ];
    let own = color(None, i % 6);
    let mods: Vec<(String, i32)> = (MODS[i / 6 % MODS.len()].iter())
        .map(|(name, v)| ((*name).to_owned(), *v))
        .collect();
    if mods.is_empty() {
        return own;
    }
    let Rgba(r, g, b, a) = own;
    let rgb = bo_model::sheet::apply_color_mods(u32::from_be_bytes([0, r, g, b]), &mods);
    let [_, r, g, b] = rgb.to_be_bytes();
    Rgba(r, g, b, a)
}

/// Funnel: centred bars with gaps of .06 of their height unless the file says otherwise, the value on
/// each. A negative value has neither bar nor label (measured in both reference applications).
fn funnel(
    s: &Ser,
    vals: &[f64],
    room: [f64; 4],
    cx: Cx<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let look = cx.look;
    let [l, t, r, b] = titles_room(cx, room);
    let max = vals.iter().fold(0.0_f64, |m, v| m.max(*v));
    let named = labelled(&cx.chart.axes.cat);
    let (font, ink) = cx.of(Words::Categories);
    let widest = s
        .cats
        .iter()
        .fold(0.0_f64, |w, c| w.max(text_width_in(label, c, font, ink)));
    let left = if widest > 0.0 && named {
        l + widest.min((r - l) * 0.4) + GAP
    } else {
        l
    };
    let slot = (b - t) / vals.len().max(1) as f64;
    let bar = slot / (1.0 + look.gap);
    let mid = f64::midpoint(left, r);
    titles(cx, room, [left, t, r, b], label, out);
    for (i, v) in vals.iter().enumerate() {
        let y = t + (i as f64 + 0.5) * slot;
        let cat = s.cats.get(i).map_or("", String::as_str);
        if named {
            beside(cat, (left, y), true, (font, ink), label, out);
        }
        if *v < 0.0 {
            continue;
        }
        let w = if max > 0.0 { v / max * (r - left) } else { 0.0 };
        let c = s.pts.get(i).copied().unwrap_or(s.color);
        let plain = s.own(&[i]).is_some() || own_fill(look, 0);
        cx.bar([mid - w / 2.0, y - bar / 2.0, w, bar], (c, plain), out);
        let (font, inside) = of(look, Words::Labels, cx.font, WHITE);
        // A bar lower than a line has none (measured: 9.4 pt without, 12.6 with).
        let text = look.label_text(&s.name, cat, *v, None, cx.locale);
        // Nor has one narrower than the label (measured: 39.0 pt for 40.0; 53.3 for 51.9 has it).
        let fits = |t: &String| {
            bar >= auto_layout::line(font) && text_width_in(label, t, font, inside) <= w
        };
        if let Some(text) = text.filter(fits) {
            let ink = (look.ex.as_ref()).map_or(inside, |ex| ex.inside(s.color));
            look::put_label(&text, mid, y, font, ink, label, out);
        }
    }
    if !cx.chart.axes.cat.deleted && (look.ex.is_none() || look.axis.is_some()) {
        out.push(vline(left, t, b, AXIS, 0.75));
    }
}

/// Histogram and Pareto chart: columns that touch, for bins of the values or for categories by their
/// value; the Pareto line runs over the sums' shares on an axis of its own. Several series stand side
/// by side, each with its own bins or order under the names of the first (measured on five).
fn columns(
    p: &ChartPlot,
    ss: &[Ser],
    area: [f64; 4],
    cx: Cx<'_>,
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let locale = cx.locale;
    let values = cx.of(Words::Values);
    let pareto = p.kind == ChartKind::Pareto;
    let parts = |s: &Ser| -> (Vec<String>, Vec<f64>) {
        let vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0)).collect();
        if pareto && !s.cats.iter().all(String::is_empty) {
            return descending(&vals)
                .into_iter()
                .map(|i| (s.cats.get(i).cloned().unwrap_or_default(), vals[i]))
                .unzip();
        }
        bins(&vals, p.style.as_deref())
            .into_iter()
            .enumerate()
            .map(|(i, (a, z, n))| {
                // The first bin holds its lower bound.
                let open = if i == 0 { '[' } else { '(' };
                let name = format!("{open}{}, {}]", short_num(a, locale), short_num(z, locale));
                (name, n as f64)
            })
            .unzip()
    };
    let (names, heights): (Vec<Vec<String>>, Vec<Vec<f64>>) = ss.iter().map(parts).unzip();
    let max = heights.iter().flatten().fold(0.0_f64, |m, v| m.max(*v));
    let count = heights.iter().map(Vec::len).max().unwrap_or(0);
    let second = pareto.then(|| text_width_in(label, "100%", values.0, values.1));
    let plot = Plot::new(cx, area, (0.0, max), second, label, out);
    plot.grid(cx, count, label, out);
    let [l, t, r, b] = plot.area;
    let slot = plot.slot(count);
    let group = slot / (1.0 + cx.look.gap);
    // A fifth of a column between two of a group, as between boxes.
    let k = ss.len().max(1) as f64;
    let bar = group / (k + 0.2 * (k - 1.0));
    for (si, (s, heights)) in ss.iter().zip(&heights).enumerate() {
        for (i, v) in heights.iter().enumerate() {
            let y = plot.y(*v);
            let x = l + i as f64 * slot + (slot - group) / 2.0 + si as f64 * 1.2 * bar;
            // A hair of light between columns that touch.
            let c = [x, y, bar.min(slot - 0.12), b - y];
            cx.bar(c, (s.color, own_fill(cx.look, si)), out);
            let cat = names[si].get(i);
            column_label(s, (i, *v), cat, c, (cx, t), label, out);
        }
        if pareto {
            let total: f64 = heights.iter().sum();
            let mut sum = 0.0;
            let line: Vec<(f64, f64)> = heights
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    sum += v;
                    let share = if total > 0.0 { sum / total } else { 0.0 };
                    (l + (i as f64 + 0.5) * slot, b - share * (b - t))
                })
                .collect();
            // The line is a series of its own after that of the columns.
            out.push(polyline(&line, color(None, 2 * si + 1), 2.25));
        }
    }
    if pareto {
        let step = [10, 20, 50]
            .into_iter()
            .find(|s| (b - t) * f64::from(*s) / 100.0 >= 1.3 * auto_layout::line(values.0))
            .unwrap_or(100);
        for k in (0..=100).step_by(step as usize) {
            let y = b - f64::from(k) / 100.0 * (b - t);
            beside(&format!("{k}%"), (r, y), false, values, label, out);
        }
    }
    let cats = names.into_iter().next().unwrap_or_default();
    plot.lines(cx, pareto, out);
    plot.names(cx, &cats, label, out);
}

/// Box and whisker chart: for each category and series the box between the quartiles, the median, the
/// mean as a cross, whiskers to the last values within 1.5 box heights, and the values beyond them.
fn boxes(
    p: &ChartPlot,
    ss: &[Ser],
    area: [f64; 4],
    cx: Cx<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let inclusive = p.style.as_deref() == Some("inclusive");
    let mut groups: Vec<String> = Vec::new();
    for c in ss.iter().flat_map(|s| &s.cats) {
        if !groups.contains(c) {
            groups.push(c.clone());
        }
    }
    if groups.is_empty() {
        groups.push(String::new());
    }
    let all = || ss.iter().flat_map(|s| s.vals.iter().flatten().copied());
    let (Some(lo), Some(hi)) = (all().reduce(f64::min), all().reduce(f64::max)) else {
        return;
    };
    let plot = Plot::new(cx, area, (lo.min(0.0), hi), None, label, out);
    plot.grid(cx, groups.len(), label, out);
    let switches = cx.chart.format.ex;
    let mut means: Vec<Vec<(f64, f64)>> = vec![Vec::new(); ss.len()];
    let mut marks: Vec<(String, String, f64, f64)> = Vec::new();
    // Half of a category is free unless the file says otherwise; a fifth of a box between two boxes.
    let slot = plot.slot(groups.len());
    let k = ss.len().max(1) as f64;
    let group = slot / (1.0 + cx.look.gap);
    let wide = group / (k + 0.2 * (k - 1.0));
    for (gi, g) in groups.iter().enumerate() {
        for (si, s) in ss.iter().enumerate() {
            let mut v: Vec<f64> = if g.is_empty() {
                s.vals.iter().flatten().copied().collect()
            } else {
                s.cats
                    .iter()
                    .zip(&s.vals)
                    .filter(|(c, _)| *c == g)
                    .filter_map(|(_, v)| *v)
                    .collect()
            };
            if v.is_empty() {
                continue;
            }
            v.sort_by(f64::total_cmp);
            let (q1, median, q3) = quartiles(&v, inclusive);
            let reach = 1.5 * (q3 - q1);
            let low = v.iter().find(|x| **x >= q1 - reach).map_or(q1, |x| *x);
            let high = v.iter().rfind(|x| **x <= q3 + reach).map_or(q3, |x| *x);
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            let x = plot.area[0] + (gi as f64 + 0.5) * slot - group / 2.0 + si as f64 * 1.2 * wide;
            let mid = x + wide / 2.0;
            let (c, line) = box_line(cx.look, s.color);
            for (end, from) in [(low, q1), (high, q3)] {
                let (y, cap) = (plot.y(end), 0.15 * wide);
                out.push(vline(mid, y, plot.y(from), c, line));
                out.push(hline(mid - cap, mid + cap, y, c, line));
            }
            let (top, bottom) = (plot.y(q3), plot.y(q1));
            let frame = [x, top, wide, bottom - top];
            match &cx.look.ex {
                Some(ex) if !own_fill(cx.look, si) => {
                    paint(&ex.point, frame, s.color, Some((c, line)), out);
                }
                _ => out.push(part(frame, s.color, Some((c, line)))),
            }
            out.push(hline(x, x + wide, plot.y(median), c, line));
            let (y, d) = (plot.y(mean), 3.0);
            if !switches.no_mean {
                out.push(polyline(&[(mid - d, y - d), (mid + d, y + d)], c, line));
                out.push(polyline(&[(mid - d, y + d), (mid + d, y - d)], c, line));
            }
            means[si].push((mid, y));
            // The labels stand on every line of a box and on its mean.
            let at = [low, q1, median, mean, q3, high];
            marks.extend(at.map(|v| (s.name.clone(), g.clone(), v, mid)));
            let lone = |x: f64| x < low || x > high || (switches.points && x > low && x < high);
            for o in v.iter().filter(|x| lone(**x)) {
                out.push(Command::Path {
                    segs: circle(mid, plot.y(*o), 1.5),
                    fill: Some(Paint::Solid { color: s.color }),
                    stroke: Some(border(c, line as f32)),
                });
            }
        }
    }
    if switches.mean_line {
        for (s, at) in ss.iter().zip(means).filter(|(_, at)| at.len() > 1) {
            let (c, line) = box_line(cx.look, s.color);
            out.push(polyline(&at, c, line));
        }
    }
    let (font, ink) = cx.of(Words::Labels);
    for (series, cat, v, x) in marks {
        let text = cx.look.label_text(&series, &cat, v, None, cx.locale);
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            look::put_label(&text, x, plot.y(v), font, ink, label, out);
        }
    }
    plot.lines(cx, false, out);
    plot.names(cx, &groups, label, out);
}

/// The box around the part of a ring from the angle `from` on.
fn bounds([x, y]: [f64; 2], radii: [f64; 2], from: f64, sweep: f64) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for r in radii {
        for k in 0..=64 {
            let (sin, cos) = (from + sweep * f64::from(k) / 64.0).sin_cos();
            let (px, py) = (x + r * sin, y - r * cos);
            b = [b[0].min(px), b[1].min(py), b[2].max(px), b[3].max(py)];
        }
    }
    b
}

/// The top groups with their points, both by size, the largest first: place in the file, name, points.
fn by_size(s: &Ser, vals: &[f64]) -> Vec<(usize, String, Vec<usize>)> {
    let groups = top_groups(s);
    let sum = |ix: &[usize]| ix.iter().map(|i| vals[*i]).sum::<f64>();
    let sums: Vec<f64> = groups.iter().map(|g| sum(&g.1)).collect();
    descending(&sums)
        .into_iter()
        .map(|g| {
            let (name, mut ix) = groups[g].clone();
            ix.sort_by(|a, b| vals[*b].total_cmp(&vals[*a]));
            (g, name, ix)
        })
        .collect()
}

/// Treemap: a rectangle for each top group, in it one for each leaf, both the largest first; the group
/// is named at the top left, the leaf at the bottom left; names too wide are broken. With
/// `parentLabelLayout="banner"` the group is named in a band above its leaves.
fn treemap(
    s: &Ser,
    vals: &[f64],
    [l, t, r, b]: [f64; 4],
    cx: Cx<'_>,
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let look = cx.look;
    let (font, ink) = of(look, Words::Labels, cx.font, WHITE);
    let style = look.ex.as_deref();
    let (inset, line) = (style.is_some_and(|s| s.inset), auto_layout::line(font));
    let (side, down) = if inset { (3.0, 1.5) } else { (0.0, 0.0) };
    let groups = by_size(s, vals);
    let sizes = |ix: &[usize]| ix.iter().map(|i| vals[*i]).collect::<Vec<f64>>();
    let sums: Vec<f64> = groups.iter().map(|g| sizes(&g.2).iter().sum()).collect();
    let deep = s.levels.len() > 1;
    let banner = cx.chart.format.ex.banner && deep;
    for ((g, name, ix), mut cell) in groups.iter().zip(squarify(&sums, [l, t, r - l, b - t])) {
        let c = varied(color, *g);
        if banner && cell[3] > 2.0 * BAND * font {
            let band = [cell[0], cell[1], cell[2], BAND * font];
            cell[1] += band[3];
            cell[3] -= band[3];
            let words = of(look, Words::Labels, font, TEXT);
            if let Some(ex) = style {
                paint(&ex.band, band, c, ex.band_line, out);
            }
            if text_width_in(label, name, words.0, words.1) + 0.8 * font <= cell[2] {
                let mid = band[1] + band[3] / 2.0;
                let x = cell[0] + 0.42 * font + side;
                let place = [x, mid - 0.7 * font, x + cell[2], mid + 0.7 * font];
                label(name, place, Align::Left, words.0, words.1, out);
            }
        }
        for (k, (leaf, place)) in ix.iter().zip(squarify(&sizes(ix), cell)).enumerate() {
            let [x, y, w, h] = place;
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let own = s.own(&[*leaf]);
            cx.bar(place, (own.unwrap_or(c), own.is_some()), out);
            let mut lines =
                |text: &str| broken(text, w - 0.8 * font - 2.0 * side, (font, ink), label);
            let cat = s.cats.get(*leaf).map_or("", String::as_str);
            let text = look.label_text(&s.name, cat, vals[*leaf], None, cx.locale);
            let leaf = text.map(|t| lines(&t)).unwrap_or_default();
            // The groups are named where the leaves are.
            let named = look.labels.as_ref().is_some_and(|d| d.category);
            let group = if named && k == 0 && deep && !banner {
                lines(name)
            } else {
                Vec::new()
            };
            // Lines that do not fit are left out, those of the group first (measured on a sweep: a leaf
            // in 13.6 pt, both in 37.5 and not in 33.7).
            let fits = |n: usize, more: f64| h >= n as f64 * line + more * font;
            let leaf_on = fits(leaf.len(), 0.14);
            let group_on = fits(leaf.len() + group.len(), 1.6);
            let bottom = y + h - 0.94 * font - down - (leaf.len() as f64 - 1.0) * line;
            let mut put = |lines: &[String], first: f64, out: &mut Vec<Command>| {
                let left = x + 0.42 * font + side;
                // Broken lines are centred on each other.
                let widths: Vec<f64> = lines
                    .iter()
                    .map(|t| text_width_in(label, t, font, ink))
                    .collect();
                let wide = widths.iter().fold(0.0_f64, |m, w| m.max(*w));
                for (i, (text, own)) in lines.iter().zip(widths).enumerate() {
                    let mid = first + i as f64 * line;
                    let left = left + (wide - own) / 2.0;
                    let r = [left, mid - 0.7 * font, x + w + font, mid + 0.7 * font];
                    label(text, r, Align::Left, font, ink, out);
                }
            };
            if leaf_on {
                put(&leaf, bottom, out);
            }
            if group_on {
                put(&group, y + 1.12 * font + down, out);
            }
        }
    }
}

/// Sunburst: a ring for each level around a hole as wide as the rings, the outermost level inside;
/// clockwise from the top, the largest first. The names, where labels show them, run along the radius.
fn sunburst(
    s: &Ser,
    vals: &[f64],
    [l, t, r, b]: [f64; 4],
    cx: Cx<'_>,
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let look = cx.look;
    let (font, ink) = of(look, Words::Labels, cx.font, WHITE);
    let inset = look.ex.as_ref().is_some_and(|s| s.inset);
    let (side, down) = if inset { (3.0, 1.5) } else { (0.0, 0.0) };
    let levels: Vec<&Vec<String>> = if s.levels.is_empty() {
        vec![&s.cats]
    } else {
        s.levels.iter().collect()
    };
    let depth = levels.len();
    let total: f64 = vals.iter().sum();
    if total <= 0.0 {
        return;
    }
    let (mx, my) = (f64::midpoint(l, r), f64::midpoint(t, b));
    let ring = ((r - l).min(b - t) / 2.0).max(4.0) / (depth + 1) as f64;
    let name = |level: usize, i: usize| levels[level].get(i).map_or("", String::as_str);
    // The leaves in order: every level by the sizes of its groups.
    let mut parts = vec![(0..vals.len()).collect::<Vec<usize>>()];
    for level in (0..depth).rev() {
        parts = parts
            .into_iter()
            .flat_map(|part| {
                let mut subs: Vec<(f64, Vec<usize>)> = Vec::new();
                for i in part {
                    let same = |sub: &(f64, Vec<usize>)| name(level, sub.1[0]) == name(level, i);
                    // Leaves stand for themselves whatever they are called.
                    match subs.iter_mut().find(|sub| level > 0 && same(sub)) {
                        Some(sub) => {
                            sub.0 += vals[i];
                            sub.1.push(i);
                        }
                        None => subs.push((vals[i], vec![i])),
                    }
                }
                subs.sort_by(|a, b| b.0.total_cmp(&a.0));
                subs.into_iter().map(|sub| sub.1)
            })
            .collect();
        // The ring of this level.
        let inner = (depth - level) as f64 * ring;
        let mut at = 0.0;
        for part in &parts {
            let sweep = part.iter().map(|i| vals[*i]).sum::<f64>() / total * std::f64::consts::TAU;
            if sweep <= 0.0 {
                continue;
            }
            let (from, mid) = (at, at + sweep / 2.0);
            at += sweep;
            let text = name(level, part[0]);
            // A branch that ends before this level leaves its place free.
            if text.is_empty() {
                continue;
            }
            let group = top_groups(s)
                .iter()
                .position(|g| g.1.contains(&part[0]))
                .unwrap_or(0);
            let own = s.own(part);
            let fill = own.unwrap_or_else(|| varied(color, group));
            let line = look.part_line.around(fill);
            let segs = wedge(mx, my, inner + ring, inner, from, sweep);
            match look.ex.as_ref().filter(|_| own.is_none()) {
                Some(ex) => {
                    let at = bounds([mx, my], [inner, inner + ring], from, sweep);
                    ex.point.draw(segs, at, fill, line, out);
                }
                None => out.push(Command::Path {
                    segs,
                    fill: Some(Paint::Solid { color: fill }),
                    stroke: line.map(|(c, w)| border(c, w as f32)),
                }),
            }
            let Some(labels) = look.labels.as_ref().filter(|d| d.category || level == 0) else {
                continue;
            };
            // The value stands with the leaves, also without the names.
            let text = if level == 0 && (labels.value || labels.series) {
                look.label_text(&s.name, text, vals[part[0]], None, cx.locale)
                    .unwrap_or_default()
            } else if labels.category {
                text.to_owned()
            } else {
                String::new()
            };
            let middle = inner + ring / 2.0;
            let lines = broken(&text, ring + 0.2 - 2.0 * side, (font, ink), label);
            // The corners nearest to the middle are on the part.
            let wide = lines
                .iter()
                .fold(0.0_f64, |m, t| m.max(text_width_in(label, t, font, ink)));
            let half = lines.len() as f64 * auto_layout::line(font) / 2.0 + down;
            let free = if sweep < 3.0 {
                (middle - wide / 2.0) * (sweep / 2.0).tan()
            } else {
                f64::MAX
            };
            // Not on the line around the part either (measured: a name in a corner 6.0 pt high is left
            // out, in one of 6.7 drawn).
            if lines.is_empty() || half + 0.75 > free {
                continue;
            }
            let ink = match look.ex.as_ref().filter(|_| own.is_none()) {
                Some(ex) => ex.inside_ring(color(None, 0), fill),
                None => readable(ink, fill),
            };
            // Outwards on the right, inwards on the left.
            let turn = mid
                + std::f64::consts::FRAC_PI_2
                    * if mid <= std::f64::consts::PI {
                        -1.0
                    } else {
                        1.0
                    };
            let (sin, cos) = turn.sin_cos();
            out.push(Command::PushTransform {
                m: [
                    cos as f32,
                    sin as f32,
                    -sin as f32,
                    cos as f32,
                    (mx + middle * mid.sin()) as f32,
                    (my - middle * mid.cos()) as f32,
                ],
            });
            let half = ring / 2.0 + font;
            for (i, text) in lines.iter().enumerate() {
                let y = (i as f64 - (lines.len() as f64 - 1.0) / 2.0) * auto_layout::line(font);
                let place = [-half, y - 0.7 * font, half, y + 0.7 * font];
                label(text, place, Align::Center, font, ink, out);
            }
            out.push(Command::PopTransform);
        }
    }
}
