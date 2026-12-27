//! The extended charts ([MS-ODRAWXML] 2.24 chartex: waterfall, funnel, histogram, Pareto, box and
//! whisker, treemap, sunburst). Their places are measured in points on exports of the reference
//! spreadsheet, on charts of 502 × 290 with labels of 9 pt and a title of 14.

use super::look::PartLine;
use super::{
    auto_layout, bins, circle, classic_scale, fmt_num, hline, look, polyline, quartiles, rect,
    squarify, text_width, top_groups, vline, wedge, Align, ColorFn, LabelFn, Look, Ser, AXIS, GRID,
    TEXT,
};
use crate::numfmt::Locale;
use bo_model::sheet::{ChartKind, ChartPlot};
use bo_render::{Command, Paint, PathSeg, Rgba, Stroke};

/// Free space at the edges of the chart.
const EDGE: f64 = auto_layout::EDGE;
/// From the text beside a plot to the plot.
const GAP: f64 = 6.4;
const WHITE: Rgba = Rgba(255, 255, 255, 255);

/// From the bottom of the title to the plot (a funnel begins 27.4 pt down, under 14 pt).
pub(super) const UNDER_TITLE: f64 = 3.3;
/// How much higher than in other charts the title stands.
pub(super) const TITLE_UP: f64 = 2.0;

/// The legend above the plot (the place it has unless moved) or `below` it: one centred row with keys
/// of 7.1 pt at the `edge` of the room of the plot.
/// Those of a treemap or a sunburst are outlined like its parts (`line`).
/// Returns where the plot may begin or end, `None` when the row is too wide.
pub(super) fn legend_row(
    entries: &[(String, Rgba)],
    line: PartLine,
    (w, edge, below): (f64, f64, bool),
    font: f64,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> Option<f64> {
    let (key, near, far) = (0.79 * font, 0.44 * font, 0.82 * font);
    let widths: Vec<f64> = entries
        .iter()
        .map(|e| text_width(label, &e.0, font))
        .collect();
    let n = entries.len() as f64;
    let whole = widths.iter().sum::<f64>() + n * (key + near + far) - far;
    if entries.is_empty() || whole > w - 2.0 * EDGE {
        return None;
    }
    // Measured on charts of 576 × 288 pt of four kinds.
    let (mid, rest) = if below {
        (edge - 1.32 * font, edge - 3.2 * font)
    } else {
        (edge + 1.26 * font, edge + 3.1 * font)
    };
    let mut x = (w - whole) / 2.0;
    for ((name, color), wide) in entries.iter().zip(widths) {
        out.push(part([x, mid - key / 2.0, key, key], *color, line));
        x += key + near;
        let y = mid + 0.05 * font;
        let r = [x, y - 0.7 * font, x + wide + font, y + 0.7 * font];
        label(name, r, Align::Left, font, TEXT, out);
        x += wide + far;
    }
    Some(rest)
}

/// The legend in a column at the right, or at the left: keys as in [`legend_row`], rows of two ems
/// about the middle of the room under the title, 10.4 pt from the edge and 13.85 from the plot, at the
/// left 14.5 and 9.4 (measured on charts of 401 × 218 and 576 × 288 pt). Returns the room it leaves.
pub(super) fn legend_column(
    entries: &[(String, Rgba)],
    line: PartLine,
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
    let (key, near) = (0.79 * font, 0.44 * font);
    let names = entries
        .iter()
        .fold(0.0_f64, |m, e| m.max(text_width(label, &e.0, font)))
        .min(0.4 * w);
    let wide = key + near + names;
    let x = if at_left { outer } else { w - outer - wide };
    let row = 2.0 * font;
    let first = f64::midpoint(t, b) - (entries.len() as f64 - 1.0) / 2.0 * row;
    for (i, (name, color)) in entries.iter().enumerate() {
        let mid = first + i as f64 * row;
        out.push(part([x, mid - key / 2.0, key, key], *color, line));
        let (tx, y) = (x + key + near, mid + 0.05 * font);
        let place = [tx, y - 0.7 * font, tx + names + font, y + 0.7 * font];
        label(name, place, Align::Left, font, TEXT, out);
    }
    if at_left {
        [x + wide + inner, t, r, b]
    } else {
        [l, t, x - inner, b]
    }
}

/// The room between the plot and the chart's edges, and the scale of the value axis.
struct Plot {
    area: [f64; 4],
    scale: (f64, f64, f64),
}

impl Plot {
    /// A plot with categories under it and values from `lo` to `hi` beside it, in `[l, t, r, b]`;
    /// with a second axis, whose longest label is `second` wide, both stand further inside.
    fn new(
        [l, t, r, b]: [f64; 4],
        (lo, hi): (f64, f64),
        second: Option<f64>,
        (font, locale): (f64, &Locale),
        label: &mut LabelFn<'_>,
    ) -> Plot {
        // Half a label above, a line of names below.
        let top = t + 0.49 * font;
        let bottom = b - auto_layout::line(font) - EDGE;
        let hi = if hi > lo { hi } else { lo + 1.0 };
        let scale = classic_scale(lo, hi, bottom - top, font).unwrap_or((lo, hi, hi - lo));
        let widest = steps(scale).into_iter().fold(0.0_f64, |w, v| {
            w.max(text_width(label, &fmt_num(v, locale), font))
        });
        let inner = if second.is_some() { GAP } else { 0.0 };
        let right = second.map_or(0.0, |w| w + 2.0 * GAP);
        let left = (l + inner + widest + GAP).min(r - 1.0);
        Plot {
            area: [
                left,
                top,
                (r - right).max(left + 1.0),
                bottom.max(top + 1.0),
            ],
            scale,
        }
    }

    fn y(&self, v: f64) -> f64 {
        let ([_, t, _, b], (lo, hi, _)) = (self.area, self.scale);
        b - ((v - lo) / (hi - lo)).clamp(0.0, 1.0) * (b - t)
    }

    fn slot(&self, n: usize) -> f64 {
        (self.area[2] - self.area[0]) / n.max(1) as f64
    }

    /// Gridlines and the labels of the values.
    fn grid(
        &self,
        look: &Look,
        (font, locale): (f64, &Locale),
        label: &mut LabelFn<'_>,
        out: &mut Vec<Command>,
    ) {
        let [l, _, r, _] = self.area;
        for v in steps(self.scale) {
            let y = self.y(v);
            if look.val_grid {
                out.push(hline(l, r, y, GRID, 0.75));
            }
            beside(&fmt_num(v, locale), (l, y), true, font, label, out);
        }
    }

    /// The lines of the axes.
    fn lines(&self, second: bool, out: &mut Vec<Command>) {
        let [l, t, r, b] = self.area;
        let y = self.y(0.0);
        out.push(hline(l, r, y, AXIS, 0.75));
        out.push(vline(l, t, b, AXIS, 0.75));
        if second {
            out.push(vline(r, t, b, AXIS, 0.75));
        }
    }

    /// The names of the categories under their slots, as many as fit.
    fn names(&self, names: &[String], font: f64, label: &mut LabelFn<'_>, out: &mut Vec<Command>) {
        let [l, _, _, b] = self.area;
        let slot = self.slot(names.len());
        let widest = names
            .iter()
            .fold(0.0_f64, |w, n| w.max(text_width(label, n, font)));
        let every = ((widest + 0.3 * font) / slot).ceil().clamp(1.0, 1e6) as usize;
        let mid = b + EDGE + 0.76 * font;
        for (i, n) in names.iter().enumerate().step_by(every) {
            let x = l + (i as f64 + 0.5) * slot;
            let half = widest / 2.0 + font;
            let r = [x - half, mid - 0.7 * font, x + half, mid + 0.7 * font];
            label(n, r, Align::Center, font, TEXT, out);
        }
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
    font: f64,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let y = y + 0.04 * font;
    let (a, b) = (y - 0.7 * font, y + 0.7 * font);
    if left {
        let r = [x - GAP - 20.0 * font, a, x - GAP, b];
        label(text, r, Align::Right, font, TEXT, out);
    } else {
        let r = [x + GAP, a, x + GAP + 20.0 * font, b];
        label(text, r, Align::Left, font, TEXT, out);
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

/// A cell of a treemap, or a key of its legend, with the line around it.
fn part(place: [f64; 4], fill: Rgba, line: PartLine) -> Command {
    match line.around(fill) {
        Some((c, w)) => framed(place, fill, border(c, w as f32)),
        None => rect(place[0], place[1], place[2], place[3], fill),
    }
}

/// A rectangle with an outline.
fn framed([x, y, w, h]: [f64; 4], fill: Rgba, line: Stroke) -> Command {
    let at = |a: f64, b: f64| (a as f32, b as f32);
    let (a, c) = (at(x, y), at(x + w, y + h));
    Command::Path {
        segs: vec![
            PathSeg::M(a.0, a.1),
            PathSeg::L(c.0, a.1),
            PathSeg::L(c.0, c.1),
            PathSeg::L(a.0, c.1),
            PathSeg::Z,
        ],
        fill: Some(Paint::Solid { color: fill }),
        stroke: Some(line),
    }
}

/// Indices of `v`, the largest first.
fn descending(v: &[f64]) -> Vec<usize> {
    let mut ix: Vec<usize> = (0..v.len()).collect();
    ix.sort_by(|a, b| v[*b].total_cmp(&v[*a]));
    ix
}

/// Draws an extended chart in the area `[l, t, r, b]` between the title or the legend and the edges.
pub(super) fn draw(
    p: &ChartPlot,
    ss: &[Ser],
    area: [f64; 4],
    (font, locale, look): (f64, &Locale, &Look),
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let Some(s) = ss.first() else { return };
    let mut vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0)).collect();
    let text = (font, locale);
    match p.kind {
        ChartKind::Waterfall => waterfall(s, &vals, area, (text, look), color, label, out),
        ChartKind::Funnel => funnel(s, &vals, area, (text, look), label, out),
        ChartKind::Histogram | ChartKind::Pareto => {
            columns(p, s, &vals, area, (text, look), color, label, out);
        }
        ChartKind::BoxWhisker => boxes(p, ss, area, (text, look), label, out),
        ChartKind::Treemap | ChartKind::Sunburst => {
            // The labels say how many leaves there are; a damaged file has fewer values.
            let leaves = s.levels.iter().map(Vec::len).max().unwrap_or(0);
            vals.resize(vals.len().max(leaves).max(s.cats.len()), 0.0);
            for v in &mut vals {
                *v = v.max(0.0);
            }
            if p.kind == ChartKind::Treemap {
                treemap(s, &vals, area, (text, look), color, label, out);
            } else {
                sunburst(s, &vals, area, (font, look), color, label, out);
            }
        }
        _ => {}
    }
}

/// The data label of a column ([MS-ODRAWXML] cx:dataLabels): beyond its end, or within it with
/// `pos="ctr"` / `inEnd`.
#[allow(clippy::too_many_arguments)]
fn column_label(
    s: &Ser,
    (i, v): (usize, f64),
    cat: Option<&String>,
    [x, y, w, h]: [f64; 4],
    ((font, locale), look): ((f64, &Locale), &Look),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let cat = cat.or(s.cats.get(i)).map_or("", String::as_str);
    let Some(text) = look.label_text(&s.name, cat, v, None, locale) else {
        return;
    };
    let pos = look.labels.as_ref().and_then(|d| d.pos.as_deref());
    let (at, ink) = if pos.is_some_and(|p| matches!(p, "ctr" | "inEnd" | "inBase")) {
        (y + h / 2.0, WHITE)
    } else if v < 0.0 {
        (y + h + 0.66 * font, TEXT)
    } else {
        (y - 0.58 * font, TEXT)
    };
    look::put_label(&text, x + w / 2.0, at, font, ink, label, out);
}

/// Waterfall: each value goes on from where the one before it ended; totals stand on zero. The bars
/// have gaps of half their width unless the file says otherwise.
fn waterfall(
    s: &Ser,
    vals: &[f64],
    area: [f64; 4],
    (text, look): ((f64, &Locale), &Look),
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
    let plot = Plot::new(area, (lo, hi), None, text, label);
    plot.grid(look, text, label, out);
    let slot = plot.slot(bars.len());
    let bar = slot / (1.0 + look.gap);
    let left = |i: usize| plot.area[0] + i as f64 * slot + (slot - bar) / 2.0;
    for (i, (a, z, k)) in bars.iter().enumerate() {
        let (top, bottom) = (plot.y(a.max(*z)), plot.y(a.min(*z)));
        let b = [left(i), top, bar, (bottom - top).max(0.5)];
        look.bar(b, s.own(&[i]).unwrap_or_else(|| color(None, *k)), out);
        // A line to the next bar at the level reached.
        if i + 1 < bars.len() {
            out.push(hline(left(i) + bar, left(i + 1), plot.y(*z), GRID, 0.75));
        }
        column_label(s, (i, vals[i]), None, b, (text, look), label, out);
    }
    plot.lines(false, out);
    plot.names(&s.cats, text.0, label, out);
}

/// Funnel: centred bars with gaps of .06 of their height, the value on each.
fn funnel(
    s: &Ser,
    vals: &[f64],
    [l, t, r, b]: [f64; 4],
    ((font, locale), look): ((f64, &Locale), &Look),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let max = vals.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let widest = s
        .cats
        .iter()
        .fold(0.0_f64, |w, c| w.max(text_width(label, c, font)));
    let left = if widest > 0.0 {
        l + widest.min((r - l) * 0.4) + GAP
    } else {
        l
    };
    let slot = (b - t) / vals.len().max(1) as f64;
    let bar = slot / 1.06;
    let mid = f64::midpoint(left, r);
    for (i, v) in vals.iter().enumerate() {
        let w = if max > 0.0 {
            v.abs() / max * (r - left)
        } else {
            0.0
        };
        let y = t + (i as f64 + 0.5) * slot;
        let c = s.pts.get(i).copied().unwrap_or(s.color);
        look.bar([mid - w / 2.0, y - bar / 2.0, w, bar], c, out);
        let cat = s.cats.get(i).map_or("", String::as_str);
        if let Some(text) = look.label_text(&s.name, cat, *v, None, locale) {
            // Dark beside a bar too short for it.
            let ink = if text_width(label, &text, font) <= w {
                WHITE
            } else {
                TEXT
            };
            look::put_label(&text, mid, y, font, ink, label, out);
        }
        beside(cat, (left, y), true, font, label, out);
    }
    out.push(vline(left, t, b, AXIS, 0.75));
}

/// Histogram and Pareto chart: columns that touch, for bins of the values or for categories by their
/// value; the Pareto line runs over the sums' shares on an axis of its own.
#[allow(clippy::too_many_arguments)]
fn columns(
    p: &ChartPlot,
    s: &Ser,
    vals: &[f64],
    area: [f64; 4],
    (text, look): ((f64, &Locale), &Look),
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let (font, locale) = text;
    let pareto = p.kind == ChartKind::Pareto;
    let (cats, heights): (Vec<String>, Vec<f64>) = if pareto && !s.cats.iter().all(String::is_empty)
    {
        descending(vals)
            .into_iter()
            .map(|i| (s.cats.get(i).cloned().unwrap_or_default(), vals[i]))
            .unzip()
    } else {
        bins(vals, p.style.as_deref())
            .into_iter()
            .enumerate()
            .map(|(i, (a, z, n))| {
                // The first bin holds its lower bound.
                let open = if i == 0 { '[' } else { '(' };
                let name = format!("{open}{}, {}]", fmt_num(a, locale), fmt_num(z, locale));
                (name, n as f64)
            })
            .unzip()
    };
    let max = heights.iter().fold(0.0_f64, |m, v| m.max(*v));
    let second = pareto.then(|| text_width(label, "100%", font));
    let plot = Plot::new(area, (0.0, max), second, text, label);
    plot.grid(look, text, label, out);
    let [l, t, r, b] = plot.area;
    let slot = plot.slot(heights.len());
    for (i, v) in heights.iter().enumerate() {
        let y = plot.y(*v);
        // A hair of light between the columns.
        let c = [l + i as f64 * slot, y, slot - 0.12, b - y];
        look.bar(c, s.color, out);
        column_label(s, (i, *v), cats.get(i), c, (text, look), label, out);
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
        out.push(polyline(&line, color(None, 1), 2.25));
        let step = [10, 20, 50]
            .into_iter()
            .find(|s| (b - t) * f64::from(*s) / 100.0 >= 1.3 * auto_layout::line(font))
            .unwrap_or(100);
        for k in (0..=100).step_by(step as usize) {
            let y = b - f64::from(k) / 100.0 * (b - t);
            beside(&format!("{k}%"), (r, y), false, font, label, out);
        }
    }
    plot.lines(pareto, out);
    plot.names(&cats, font, label, out);
}

/// Box and whisker chart: for each category and series the box between the quartiles, the median, the
/// mean as a cross, whiskers to the last values within 1.5 box heights, and the values beyond them.
fn boxes(
    p: &ChartPlot,
    ss: &[Ser],
    area: [f64; 4],
    (text, look): ((f64, &Locale), &Look),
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
    let plot = Plot::new(area, (lo.min(0.0), hi), None, text, label);
    plot.grid(look, text, label, out);
    // Half of a category is free unless the file says otherwise; a fifth of a box between two boxes.
    let slot = plot.slot(groups.len());
    let k = ss.len().max(1) as f64;
    let group = slot / (1.0 + look.gap);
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
            let c = darker(s.color);
            for (end, from) in [(low, q1), (high, q3)] {
                let (y, cap) = (plot.y(end), 0.15 * wide);
                out.push(vline(mid, y, plot.y(from), c, 0.75));
                out.push(hline(mid - cap, mid + cap, y, c, 0.75));
            }
            let (top, bottom) = (plot.y(q3), plot.y(q1));
            let frame = [x, top, wide, (bottom - top).max(0.5)];
            out.push(framed(frame, s.color, border(c, 0.75)));
            out.push(hline(x, x + wide, plot.y(median), c, 0.75));
            let (y, d) = (plot.y(mean), 3.0);
            out.push(polyline(&[(mid - d, y - d), (mid + d, y + d)], c, 0.75));
            out.push(polyline(&[(mid - d, y + d), (mid + d, y - d)], c, 0.75));
            for o in v.iter().filter(|x| **x < low || **x > high) {
                out.push(Command::Path {
                    segs: circle(mid, plot.y(*o), 1.5),
                    fill: Some(Paint::Solid { color: s.color }),
                    stroke: Some(border(c, 0.75)),
                });
            }
        }
    }
    plot.lines(false, out);
    plot.names(&groups, text.0, label, out);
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
/// is named at the top left, the leaf at the bottom left.
fn treemap(
    s: &Ser,
    vals: &[f64],
    [l, t, r, b]: [f64; 4],
    ((font, locale), look): ((f64, &Locale), &Look),
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let groups = by_size(s, vals);
    let sizes = |ix: &[usize]| ix.iter().map(|i| vals[*i]).collect::<Vec<f64>>();
    let sums: Vec<f64> = groups.iter().map(|g| sizes(&g.2).iter().sum()).collect();
    let deep = s.levels.len() > 1;
    for ((g, name, ix), cell) in groups.iter().zip(squarify(&sums, [l, t, r - l, b - t])) {
        let c = color(None, *g);
        for (k, (leaf, place)) in ix.iter().zip(squarify(&sizes(ix), cell)).enumerate() {
            let [x, y, w, h] = place;
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let c = s.own(&[*leaf]).unwrap_or(c);
            out.push(part(place, c, look.part_line));
            // A name that does not fit is left out.
            let mut put = |text: &str, mid: f64, out: &mut Vec<Command>| {
                if text_width(label, text, font) + 0.8 * font <= w && h >= 1.6 * font {
                    let r = [
                        x + 0.42 * font,
                        mid - 0.7 * font,
                        x + w + font,
                        mid + 0.7 * font,
                    ];
                    label(text, r, Align::Left, font, WHITE, out);
                }
            };
            let cat = s.cats.get(*leaf).map_or("", String::as_str);
            let text = look.label_text(&s.name, cat, vals[*leaf], None, locale);
            if let Some(text) = text {
                put(&text, y + h - 0.94 * font, out);
            }
            // The groups are named where the leaves are.
            let named = look.labels.as_ref().is_some_and(|d| d.category);
            if named && k == 0 && deep && h >= 2.8 * font {
                put(name, y + 1.12 * font, out);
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
    (font, look): (f64, &Look),
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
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
    let (cx, cy) = (f64::midpoint(l, r), f64::midpoint(t, b));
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
            let fill = s.own(part).unwrap_or_else(|| color(None, group));
            let line = look.part_line.around(fill);
            out.push(Command::Path {
                segs: wedge(cx, cy, inner + ring, inner, from, sweep),
                fill: Some(Paint::Solid { color: fill }),
                stroke: line.map(|(c, w)| border(c, w as f32)),
            });
            if !look.labels.as_ref().is_some_and(|d| d.category) {
                continue;
            }
            let wide = text_width(label, text, font);
            let middle = inner + ring / 2.0;
            if wide > ring - 0.4 * font || sweep.min(3.0) * middle < 1.2 * font {
                continue;
            }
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
                    (cx + middle * mid.sin()) as f32,
                    (cy - middle * mid.cos()) as f32,
                ],
            });
            let half = wide / 2.0 + font;
            let place = [-half, -0.7 * font, half, 0.7 * font];
            label(text, place, Align::Center, font, WHITE, out);
            out.push(Command::PopTransform);
        }
    }
}
