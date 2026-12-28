//! What an automatic value axis covers, measured through the object model of the reference
//! presentation app on 1 059 charts (columns, lines, areas, bars, 3-D columns, radar and scatter
//! charts, secondary axes; data from zero and narrow bands away from it; 8 / 12 / 18 pt labels).

use super::elements::ValScale;
use super::{excel_unit, stacked, ChartKind, ChartPlot, Ser};

/// Room of one label of a horizontal value axis, as a share of the chart's width, in ems: 4.06 is
/// refused, 4.14 taken.
pub(crate) const BAR_LABEL_EM: f64 = 4.1;
/// Room of one ring label of a radar chart along its radius in ems (1.16 – 1.28 fit).
pub(crate) const RING_EM: f64 = 1.23;
/// Room of one label line along the wall of a 3-D chart in ems: 1.351 is refused, 1.36 taken.
pub(crate) const WALL_EM: f64 = 1.355;

/// [`WALL_EM`] for a kind of chart: at 9 pt columns up to 5 step by 0.5 in a chart 288 pt high, not in
/// 287; lines in one of 296 pt, not in 292.
pub(crate) fn wall_em(kind: &ChartKind) -> f64 {
    match kind {
        ChartKind::Bar => WALL_EM - 0.012,
        ChartKind::Line => WALL_EM + 0.008,
        _ => WALL_EM,
    }
}

/// The values an axis has to show.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Extent {
    /// Lowest and highest value, zero included.
    pub min: f64,
    pub max: f64,
    /// Lowest value drawn (the first of a stack counts); `min` when there is nothing to narrow.
    pub low: f64,
    /// Highest value drawn: below zero where all are; `max` otherwise.
    pub high: f64,
}

/// The ends of the error bars of `s` along the value axis (§21.2.2.55): those the bars have, around
/// the mean of the series for standard deviations.
fn error_ends(s: &Ser) -> Vec<f64> {
    let of_y = |e: &&bo_model::sheet::ErrorBars| e.dir.as_deref() != Some("x");
    let Some(e) = s.err_bars.iter().find(of_y) else {
        return Vec::new();
    };
    ends_of(e, if s.tops.is_empty() { &s.vals } else { &s.tops })
}

/// The ends of the X error bars of `s`.
pub(crate) fn error_ends_x(s: &Ser) -> Vec<f64> {
    let of_x = |e: &&bo_model::sheet::ErrorBars| e.dir.as_deref() == Some("x");
    let Some(e) = s.err_bars.iter().find(of_x) else {
        return Vec::new();
    };
    let xs: Vec<Option<f64>> = s.xs.iter().copied().map(Some).collect();
    ends_of(e, &xs)
}

fn ends_of(e: &bo_model::sheet::ErrorBars, vals: &[Option<f64>]) -> Vec<f64> {
    let vs: Vec<f64> = vals.iter().flatten().copied().collect();
    let mean = vs.iter().sum::<f64>() / vs.len().max(1) as f64;
    let mut out = Vec::new();
    for (i, v) in vals.iter().enumerate() {
        let Some(v) = v else { continue };
        let (up, down) = super::err_amounts(e, i, *v, &vs);
        let centre = if e.value_type == "stdDev" { mean } else { *v };
        if e.kind != "minus" {
            out.push(centre + up);
        }
        if e.kind != "plus" {
            out.push(centre - down);
        }
    }
    out
}

/// The lowest and the highest value of the trend lines of `s` where they are drawn (§21.2.2.211),
/// their extensions included.
fn trend_ends(s: &Ser, xy: bool) -> Vec<f64> {
    let mut out = Vec::new();
    if s.trendlines.is_empty() {
        return out;
    }
    let x_of = |i: usize| {
        let own = s.xs.get(i).filter(|_| xy);
        own.copied().unwrap_or((i + 1) as f64)
    };
    let pts: Vec<(f64, f64)> = s
        .vals
        .iter()
        .enumerate()
        .filter_map(|(i, v)| v.map(|v| (x_of(i), v)))
        .collect();
    let (lo, hi) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, z), p| (a.min(p.0), z.max(p.0)));
    for t in s.trendlines.iter().filter(|t| t.kind != "movingAvg") {
        let Some(fit) = super::Fit::new(t, &pts) else {
            continue;
        };
        let a = lo - t.backward.unwrap_or(0.0).max(0.0);
        let z = hi + t.forward.unwrap_or(0.0).max(0.0);
        let (a, z) = if xy {
            (a, z)
        } else {
            (a.max(0.5), z.min(s.vals.len() as f64 + 0.5))
        };
        let ys: Vec<f64> = (0..=60)
            .filter_map(|k| fit.at(a + (z - a) * f64::from(k) / 60.0))
            .filter(|y| y.is_finite())
            .collect();
        out.extend(ys.iter().copied().reduce(f64::min));
        out.extend(ys.iter().copied().reduce(f64::max));
    }
    out
}

/// The extent of the plots `on` one axis over `ncat` categories: stacked groups summed, percent
/// groups as shares, prices (stock groups only) without zero, error bars included.
pub(crate) fn extent(on: &[(&ChartPlot, &Vec<Ser>)], ncat: usize) -> Extent {
    let prices = !on.is_empty() && on.iter().all(|(p, _)| p.kind == ChartKind::Stock);
    let (mut min, mut max) = if prices {
        (f64::INFINITY, f64::NEG_INFINITY)
    } else {
        (0.0_f64, 0.0_f64)
    };
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let at = |s: &Ser, i: usize| s.vals.get(i).copied().flatten();
    for (p, ss) in on {
        let percent = p.grouping.as_deref() == Some("percentStacked");
        for i in 0..ncat {
            if stacked(p) {
                let total: f64 = ss.iter().filter_map(|s| at(s, i)).map(f64::abs).sum();
                let (mut pos, mut neg) = (0.0, 0.0);
                for v in ss.iter().filter_map(|s| at(s, i)) {
                    let v = if percent && total > 0.0 {
                        v / total * 100.0
                    } else {
                        v
                    };
                    if v >= 0.0 {
                        pos += v;
                        low = low.min(pos);
                        high = high.max(pos);
                    } else {
                        neg += v;
                        low = low.min(neg);
                        high = high.max(neg);
                    }
                }
                max = max.max(pos);
                min = min.min(neg);
            } else {
                // Empty points do not count.
                for v in ss.iter().filter_map(|s| at(s, i)) {
                    max = max.max(v);
                    min = min.min(v);
                    low = low.min(v);
                    high = high.max(v);
                }
            }
        }
    }
    if !min.is_finite() || !max.is_finite() {
        (min, max) = (0.0, 0.0);
    }
    // Error bars and trend lines widen the range by what is drawn of them.
    for (p, ss) in on {
        let xy = matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble);
        for s in *ss {
            for v in error_ends(s).into_iter().chain(trend_ends(s, xy)) {
                max = max.max(v);
                min = min.min(v);
                low = low.min(v);
                high = high.max(v);
            }
        }
    }
    if max <= min {
        max = min + 1.0;
    }
    let percent = on
        .iter()
        .any(|(p, _)| p.grouping.as_deref() == Some("percentStacked"));
    if percent || !low.is_finite() || low >= max {
        low = min;
    }
    if percent || !high.is_finite() || high <= min {
        high = max;
    }
    Extent {
        min,
        max,
        low,
        high,
    }
}

/// `lo..=hi` with zero taken in when it is near (the data spread over more than a sixth of their
/// largest magnitude), and the free space beyond the data: `far` of the span at an end that does not
/// reach zero, `near` at the end away from zero.
fn padded(lo: f64, hi: f64, far: f64, near: f64) -> Option<(f64, f64)> {
    if !(lo.is_finite() && hi.is_finite()) || hi <= lo {
        return None;
    }
    let (mut a, mut b) = (lo, hi);
    if a > 0.0 && (b - a) / b > 1.0 / 6.0 {
        a = 0.0;
    }
    if b < 0.0 && (b - a) / -a > 1.0 / 6.0 {
        b = 0.0;
    }
    let span = b - a;
    let pad = |v: f64, towards_zero: bool| match (v == 0.0, towards_zero) {
        (true, _) => 0.0,
        (_, true) => far * span,
        (_, false) => near * span,
    };
    Some((a - pad(a, a > 0.0), b + pad(b, b < 0.0)))
}

/// The first unit from `step` on (1 → 2 → 5 × 10ⁿ) for which `fits(divisions, top)`; one division
/// always fits.
pub(super) fn fit(
    (a, b): (f64, f64),
    mut step: f64,
    fits: &mut dyn FnMut(f64, f64) -> bool,
) -> Option<(f64, f64, f64)> {
    for _ in 0..40 {
        // A bound on a whole unit stays there in spite of rounding.
        let (l, h) = (
            (a / step + 1e-9).floor() * step,
            (b / step - 1e-9).ceil() * step,
        );
        let n = (h - l) / step;
        if n <= 1.0 + 1e-9 || fits(n, h) {
            return Some((l, h, step));
        }
        let m = step / 10f64.powf((step.log10() + 1e-9).floor());
        step *= if (1.5..3.5).contains(&m) { 2.5 } else { 2.0 };
    }
    None
}

/// The scale of a value axis along the bottom (horizontal bars): labels side by side over the plot,
/// each with 4.1 em of the chart's `width`. `label_w` is the width of the label of a value.
pub(crate) fn bar_scale(
    (lo, hi): (f64, f64),
    (width, plot): (f64, f64),
    font: f64,
    label_w: &mut dyn FnMut(f64) -> f64,
) -> Option<(f64, f64, f64)> {
    let (a, b) = padded(lo, hi, 0.5, 0.05)?;
    fit((a, b), excel_unit(b - a), &mut |n, top| {
        width / n >= BAR_LABEL_EM * font && plot / n >= label_w(top)
    })
}

/// The scale of an axis of a scatter chart (§21.2.2.161): 5 % free at both ends.
pub(crate) fn xy_scale(
    (lo, hi): (f64, f64),
    fits: &mut dyn FnMut(f64, f64) -> bool,
) -> Option<(f64, f64, f64)> {
    let (a, b) = padded(lo, hi, 0.05, 0.05)?;
    fit((a, b), excel_unit(b - a), fits)
}

/// The labels of a horizontal scatter axis fit as those of [`bar_scale`] do; an axis away from zero
/// counts one division less for the width (144 charts measured, 18 of them on such an axis).
pub(crate) fn x_scale(
    range: (f64, f64),
    (width, plot): (f64, f64),
    font: f64,
    label_w: &mut dyn FnMut(f64) -> f64,
) -> Option<(f64, f64, f64)> {
    let (a, b) = padded(range.0, range.1, 0.05, 0.05)?;
    let away = if a > 0.0 || b < 0.0 { 1.0 } else { 0.0 };
    xy_scale(range, &mut |n, top| {
        width / (n - away) >= BAR_LABEL_EM * font && plot / n >= label_w(top)
    })
}

/// The values the axes of a bubble chart (§21.2.2.20) cover: `scale` percent (§21.2.2.21 bubbleScale)
/// of a sixth of the data's span free at both ends, whatever the bubbles' sizes and the plot's shape;
/// zero, when it is near the data, stays the end of the axis unless a bubble there would reach beyond
/// it (768 charts measured: 1 – 10 → −2 – 12, 3 – 10 at 200 % → −2 – 14, 9 – 10 at 200 % → 8.6 – 10.4,
/// 10 – 45 → 0 – 60).
fn bubble_room(lo: f64, hi: f64, scale: f64) -> Option<(f64, f64)> {
    if !(lo.is_finite() && hi.is_finite()) || hi <= lo {
        return None;
    }
    let near_zero = |near: f64, far: f64| near > 0.0 && (far - near) / far > 1.0 / 6.0;
    let (low_zero, high_zero) = (near_zero(lo, hi), near_zero(-hi, -lo));
    let span = if high_zero { 0.0 } else { hi } - if low_zero { 0.0 } else { lo };
    let pad = scale / 600.0 * span;
    let (a, b) = (lo - pad, hi + pad);
    Some((
        if low_zero { a.min(0.0) } else { a },
        if high_zero { b.max(0.0) } else { b },
    ))
}

/// The scale of an axis of a bubble chart ([`bubble_room`]).
pub(crate) fn bubble_scale(
    (lo, hi): (f64, f64),
    scale: f64,
    fits: &mut dyn FnMut(f64, f64) -> bool,
) -> Option<(f64, f64, f64)> {
    let (a, b) = bubble_room(lo, hi, scale)?;
    fit((a, b), excel_unit(b - a), fits)
}

/// [`bubble_scale`] for the labels of a horizontal axis (see [`x_scale`]).
pub(crate) fn bubble_x_scale(
    range: (f64, f64),
    scale: f64,
    (width, plot): (f64, f64),
    font: f64,
    label_w: &mut dyn FnMut(f64) -> f64,
) -> Option<(f64, f64, f64)> {
    let (a, b) = bubble_room(range.0, range.1, scale)?;
    let away = if a > 0.0 || b < 0.0 { 1.0 } else { 0.0 };
    bubble_scale(range, scale, &mut |n, top| {
        width / (n - away) >= BAR_LABEL_EM * font && plot / n >= label_w(top)
    })
}

/// The scale of radar and 3-D charts: nothing free above the data; a division takes `room` ems of
/// the `length` of the axis.
pub(crate) fn tight_scale(lo: f64, hi: f64, length: f64, room: f64) -> Option<(f64, f64, f64)> {
    let (a, b) = padded(lo, hi, 0.5, 0.0)?;
    // A span of 5 or 100 is divided as one just under it: into tenths.
    fit((a, b), excel_unit((b - a) * (1.0 - 1e-9)), &mut |n, _| {
        length / n >= room
    })
}

/// A scale from its bounds and unit.
pub(crate) fn fixed((lo, hi, step): (f64, f64, f64)) -> ValScale {
    super::elements::val_scale(lo, hi, f64::MAX, (Some(lo), Some(hi)), None, Some(step))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// Half an em a digit, as the labels of the measured charts.
    fn digits(font: f64) -> impl FnMut(f64) -> f64 {
        move |v| 0.507 * font * v.to_string().len() as f64
    }

    /// Rows `(data maximum, label size, chart width, plot width) → (maximum, unit)` read off the
    /// reference.
    #[test]
    fn bars_step_by_the_room_of_their_labels() {
        let rows = [
            (4.3, 8.0, 160.0, 128.85, 6.0, 2.0),
            (4.3, 8.0, 220.0, 188.85, 5.0, 1.0),
            (4.3, 8.0, 400.0, 368.85, 5.0, 0.5),
            (4.3, 18.0, 220.0, 171.78, 5.0, 5.0),
            (5.0, 18.0, 300.0, 251.78, 6.0, 2.0),
            (9.0, 12.0, 520.0, 478.98, 10.0, 1.0),
            (12.0, 18.0, 520.0, 467.22, 14.0, 2.0),
            (47.0, 12.0, 160.0, 118.98, 60.0, 20.0),
            (130.0, 18.0, 160.0, 102.66, 200.0, 100.0),
            (900.0, 12.0, 220.0, 172.9, 1000.0, 500.0),
            (5850.0, 8.0, 220.0, 182.76, 8000.0, 2000.0),
            (12500.0, 18.0, 520.0, 453.53, 14000.0, 2000.0),
        ];
        for (hi, font, width, plot, max, unit) in rows {
            let (lo, top, step) =
                bar_scale((0.0, hi), (width, plot), font, &mut digits(font)).unwrap();
            assert!(
                lo == 0.0 && (top - max).abs() < 1e-9 * max && (step - unit).abs() < 1e-9 * unit,
                "{hi} at {font} pt on {width}: {lo}..{top} by {step}"
            );
        }
    }

    #[test]
    fn scatter_axes_stay_close_to_the_data() {
        let y = |lo, hi, ph: f64, font: f64| {
            xy_scale((lo, hi), &mut |n, _| ph / n >= 1.34 * font).unwrap()
        };
        assert_eq!(y(100.0, 105.0, 298.0, 8.0), (99.0, 106.0, 1.0));
        assert_eq!(y(5150.0, 5850.0, 289.0, 12.0), (5100.0, 5900.0, 100.0));
        assert_eq!(y(90.0, 108.0, 289.0, 12.0), (88.0, 110.0, 2.0));
        assert_eq!(y(90.0, 108.0, 194.0, 18.0), (85.0, 110.0, 5.0));
        // Spread over more than a sixth: from zero.
        assert_eq!(y(95.0, 120.0, 298.0, 8.0), (0.0, 140.0, 20.0));
    }

    /// X axes of scatter charts on sheets, read through the object model of the reference spreadsheet:
    /// data, label size, width of the chart and of the plot → bounds and unit (every fourth of the
    /// 144 measured).
    #[test]
    fn scatter_x_axes_step_by_the_width_of_the_chart() {
        let rows = [
            [0.0, 3.0, 8.0, 220.0, 182.95, 0.0, 4.0, 1.0],
            [0.0, 3.0, 8.0, 640.0, 599.92, 0.0, 3.5, 0.5],
            [0.0, 3.0, 10.0, 360.0, 314.27, 0.0, 3.5, 0.5],
            [0.0, 3.0, 14.0, 220.0, 168.28, 0.0, 4.0, 2.0],
            [0.0, 3.0, 14.0, 640.0, 582.98, 0.0, 3.5, 0.5],
            [1.0, 3.4, 8.0, 360.0, 322.95, 0.0, 4.0, 0.5],
            [1.0, 3.4, 10.0, 220.0, 178.05, 0.0, 4.0, 1.0],
            [1.0, 3.4, 10.0, 640.0, 598.05, 0.0, 4.0, 0.5],
            [1.0, 3.4, 14.0, 360.0, 308.28, 0.0, 4.0, 1.0],
            [10.0, 47.0, 8.0, 220.0, 182.91, 0.0, 50.0, 10.0],
            [10.0, 47.0, 8.0, 640.0, 602.91, 0.0, 50.0, 5.0],
            [10.0, 47.0, 10.0, 360.0, 318.01, 0.0, 50.0, 10.0],
            [10.0, 47.0, 14.0, 220.0, 168.23, 0.0, 60.0, 20.0],
            [10.0, 47.0, 14.0, 640.0, 588.23, 0.0, 50.0, 5.0],
            [100.0, 105.0, 8.0, 360.0, 316.83, 99.0, 106.0, 1.0],
            [100.0, 105.0, 10.0, 220.0, 170.41, 98.0, 106.0, 2.0],
            [100.0, 105.0, 10.0, 640.0, 590.41, 99.0, 106.0, 1.0],
            [100.0, 105.0, 14.0, 360.0, 297.58, 99.0, 106.0, 1.0],
            [0.1, 0.35, 8.0, 220.0, 175.87, 0.0, 0.4, 0.1],
            [0.1, 0.35, 8.0, 640.0, 595.87, 0.0, 0.4, 0.05],
            [0.1, 0.35, 10.0, 360.0, 309.2, 0.0, 0.4, 0.05],
            [0.1, 0.35, 14.0, 220.0, 155.89, 0.0, 0.4, 0.2],
            [0.1, 0.35, 14.0, 640.0, 575.89, 0.0, 0.4, 0.05],
            [1000.0, 5850.0, 8.0, 360.0, 310.75, 0.0, 7000.0, 1000.0],
            [1000.0, 5850.0, 10.0, 220.0, 162.8, 0.0, 8000.0, 2000.0],
            [1000.0, 5850.0, 10.0, 640.0, 582.8, 0.0, 7000.0, 1000.0],
            [1000.0, 5850.0, 14.0, 360.0, 286.94, 0.0, 8000.0, 2000.0],
            [5.0, 19.0, 8.0, 220.0, 182.91, 0.0, 20.0, 5.0],
            [5.0, 19.0, 8.0, 640.0, 602.91, 0.0, 20.0, 2.0],
            [5.0, 19.0, 10.0, 360.0, 318.01, 0.0, 20.0, 5.0],
            [5.0, 19.0, 14.0, 220.0, 168.23, 0.0, 20.0, 10.0],
            [5.0, 19.0, 14.0, 640.0, 588.23, 0.0, 20.0, 2.0],
            [1.0, 130.0, 8.0, 360.0, 316.83, 0.0, 140.0, 20.0],
            [1.0, 130.0, 10.0, 220.0, 170.41, 0.0, 150.0, 50.0],
            [1.0, 130.0, 10.0, 640.0, 590.41, 0.0, 140.0, 20.0],
            [1.0, 130.0, 14.0, 360.0, 297.58, 0.0, 150.0, 50.0],
        ];
        for [lo, hi, font, width, plot, min, max, unit] in rows {
            let (a, b, step) = x_scale((lo, hi), (width, plot), font, &mut digits(font)).unwrap();
            let near = |x: f64, y: f64| (x - y).abs() < 1e-9 * max;
            assert!(
                near(a, min) && near(b, max) && near(step, unit),
                "{lo}..{hi} at {font} pt on {width}: {a}..{b} by {step}"
            );
        }
    }

    #[test]
    fn rings_and_walls_end_at_the_data() {
        // Radar, a plot 264 / 252 / 233 pt high.
        let ring = |lo, hi, ph: f64, f: f64| tight_scale(lo, hi, ph / 2.0, RING_EM * f).unwrap();
        assert_eq!(ring(100.0, 105.0, 264.0, 8.0), (97.0, 105.0, 1.0));
        assert_eq!(ring(95.0, 120.0, 252.0, 12.0), (0.0, 120.0, 20.0));
        assert_eq!(ring(95.0, 120.0, 233.0, 18.0), (0.0, 150.0, 50.0));
        // Walls of charts 287 and 288 pt (columns), 292 and 296 pt high (lines), 9 pt.
        let step = |kind, length: f64| {
            tight_scale(1.8, 5.0, length, wall_em(&kind) * 9.0)
                .unwrap()
                .2
        };
        assert_eq!(step(ChartKind::Bar, 120.4), 1.0);
        assert_eq!(step(ChartKind::Bar, 121.0), 0.5);
        assert_eq!(step(ChartKind::Line, 122.2), 1.0);
        assert_eq!(step(ChartKind::Line, 124.5), 0.5);
        // 3-D columns.
        let wall = |lo, hi, ph: f64, f: f64| tight_scale(lo, hi, ph, WALL_EM * f).unwrap();
        // Walls of the length they have on the page: line charts of 9 pt, columns of 9 and 12 pt,
        // stacked columns of 9 pt.
        assert_eq!(wall(1.8, 5.0, 121.6, 9.0), (0.0, 5.0, 1.0));
        assert_eq!(wall(1.8, 5.0, 122.4, 9.0), (0.0, 5.0, 0.5));
        assert_eq!(wall(1.8, 5.0, 214.2, 12.0), (0.0, 5.0, 0.5));
        assert_eq!(wall(0.0, 100.0, 177.5, 9.0), (0.0, 100.0, 10.0));
        assert_eq!(wall(0.0, 12.3, 176.9, 9.0), (0.0, 14.0, 2.0));
        assert_eq!(wall(0.0, 44.0, 147.3, 12.0), (0.0, 45.0, 5.0));
        assert_eq!(wall(100.0, 105.0, 230.0, 8.0), (97.0, 105.0, 1.0));
        assert_eq!(wall(82.0, 99.0, 222.0, 12.0), (0.0, 100.0, 10.0));
        assert_eq!(wall(82.0, 99.0, 209.0, 18.0), (0.0, 100.0, 20.0));
    }
}
