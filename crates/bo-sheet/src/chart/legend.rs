//! The keys and the order of a legend (§21.2.2.93), and its rows in the automatic layout, measured
//! on exports of the reference presentation app: 9, 12 and 18 pt, at the bottom and at the right.

use super::{
    auto_layout, circle, elements, hline, polyline, rect, stacked, text_width, Align, ChartKind,
    ChartPlot, Command, LabelFn, Look, Paint, Rgba, Ser, TEXT,
};

/// Length of the line in the key of a line series, in points whatever the text size.
pub(super) const LINE_KEY: f64 = 19.2;
/// From the start of that line to the text.
pub(super) const LINE_TEXT: f64 = 21.25;

/// One entry of a legend.
pub(super) struct Entry<'a> {
    pub name: String,
    pub color: Rgba,
    /// A line instead of a square: its width (0 = markers only), and the series with the markers on
    /// it.
    pub line: Option<(f64, Option<&'a Ser>)>,
    /// The point the entry is of, in a chart with varied colours.
    pub point: usize,
    pub shape: Shape,
}

/// The shape of a key that is no line.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Shape {
    Square,
    /// Bubbles.
    Disc,
    /// The outline of a square 0.75 pt wide (wireframe surfaces).
    Hollow,
    /// A square with an outline of this colour and width (slices).
    Edged(Rgba, f64),
}

/// The keys are as wide as a line: one of them shows a line.
pub(super) fn wide(entries: &[Entry<'_>]) -> bool {
    entries
        .iter()
        .any(|e| e.line.as_ref().is_some_and(|(w, _)| *w > 0.0))
}

/// The series of `plots` in the order of the legend at `pos`, with their keys. Clustered bars are
/// listed from the last to the first, as they stand from the top down; at a side so are stacked
/// columns and areas.
pub(super) fn series<'a>(
    plots: &[(&'a ChartPlot, &'a Vec<Ser>)],
    pos: Option<&str>,
    look: &Look,
) -> Vec<Entry<'a>> {
    let side = matches!(pos, Some("l" | "r" | "tr"));
    let last_first = |p: &ChartPlot| match p.kind {
        ChartKind::Bar if p.bar_dir.as_deref() == Some("bar") => !stacked(p),
        ChartKind::Bar | ChartKind::Area => side && stacked(p),
        _ => false,
    };
    let mut out: Vec<Entry<'a>> = plots
        .iter()
        .flat_map(|(p, ss)| {
            // The tapes of a 3-D chart have squares.
            let line = (p.kind == ChartKind::Line && !p.three_d)
                || matches!(p.kind, ChartKind::Scatter | ChartKind::Stock)
                || (p.kind == ChartKind::Radar && p.style.as_deref() != Some("filled"));
            let auto = look.line_w;
            ss.iter().flat_map(move |s| {
                // Varied colours (§21.2.2.227): the points are listed.
                let n = if s.marks.is_empty() { 1 } else { s.vals.len() };
                (0..n).map(move |i| Entry {
                    name: if s.marks.is_empty() {
                        s.name.clone()
                    } else {
                        let c = s.cats.get(i).filter(|c| !c.is_empty());
                        c.cloned().unwrap_or_else(|| (i + 1).to_string())
                    },
                    color: s.point(i),
                    line: line.then(|| {
                        let w = s.opts.line_w.unwrap_or(auto);
                        // The series of a stock chart have no line, only the markers they name.
                        let none = s.opts.no_line || p.kind == ChartKind::Stock;
                        (if none { 0.0 } else { w }, Some(s))
                    }),
                    point: i,
                    shape: if p.kind == ChartKind::Bubble {
                        Shape::Disc
                    } else {
                        Shape::Square
                    },
                })
            })
        })
        .collect();
    if let [(p, _)] = plots {
        // The points of varied colours keep their order.
        if last_first(p) && out.iter().all(|e| e.point == 0) {
            out.reverse();
        }
    }
    out
}

/// The key of `e` from `x` on, `size` points square (as wide as a line in a legend with lines:
/// `wide`), centred on `y`.
pub(super) fn key(
    e: &Entry<'_>,
    (x, y): (f64, f64),
    (size, wide): (f64, bool),
    (look, font): (&Look, f64),
    out: &mut Vec<Command>,
) {
    let Some((w, s)) = e.line else {
        let across = if wide { LINE_KEY } else { size };
        let top = y - size / 2.0;
        let corners = [
            (x, top),
            (x + across, top),
            (x + across, top + size),
            (x, top + size),
            (x, top),
        ];
        match e.shape {
            Shape::Disc => out.push(Command::Path {
                segs: circle(x + across / 2.0, y, size / 2.0),
                fill: Some(Paint::Solid { color: e.color }),
                stroke: None,
            }),
            Shape::Hollow => out.push(polyline(&corners, e.color, 0.75)),
            Shape::Square => out.push(rect(x, top, across, size, e.color)),
            Shape::Edged(c, w) => {
                out.push(rect(x, top, across, size, e.color));
                out.push(polyline(&corners, c, w));
            }
        }
        return;
    };
    if w > 0.0 {
        // At most 4 pt wide.
        let from = out.len();
        out.push(hline(x, x + LINE_KEY, y, e.color, w.min(4.0)));
        if let Some(s) = s {
            s.opts.fx.dash(from, out);
        }
    }
    if let Some(s) = s {
        let mid = (x + if wide { LINE_KEY / 2.0 } else { 0.39 * font }, y);
        if !elements::key_marker(s, e.point, mid, font, out) {
            look.markers(&[mid], s.mark(e.point), out);
        }
    }
}

/// Draws the legend at `pos` of a chart `w` × `h` points within `area`; returns the room it leaves.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    entries: &[Entry<'_>],
    (pos, overlay, titled): (&str, bool, bool),
    (w, h): (f64, f64),
    font: f64,
    look: &Look,
    [mut left, mut top, mut right, mut bottom]: [f64; 4],
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> [f64; 4] {
    if entries.is_empty() {
        return [left, top, right, bottom];
    }
    let page = look.page;
    let row = if page {
        auto_layout::legend_row(font)
    } else {
        font * 1.6
    };
    let lift = if page { auto_layout::LIFT * font } else { 0.0 };
    let widths: Vec<f64> = entries
        .iter()
        .map(|e| text_width(label, &e.name, font))
        .collect();
    if pos == "b" || pos == "t" {
        // Entries packed and centred: the key, the text from the key's left edge, the next key.
        let (size, at, gap) = if page {
            (0.549 * font, 0.8 * font, 0.84 * font)
        } else {
            (0.5 * font, 0.72 * font, 0.85 * font)
        };
        let any_line = wide(entries);
        let text_at = if any_line { LINE_TEXT } else { at };
        let gap = if any_line { 6.5 + 0.36 * font } else { gap };
        let total: f64 = entries
            .iter()
            .zip(&widths)
            .map(|(_, wi)| text_at + wi + gap)
            .sum::<f64>()
            - gap;
        let y = match (pos, page) {
            ("b", true) => h - row - auto_layout::EDGE,
            ("b", false) => h - row - 4.0,
            // Nearer to the title, or to the edge, than the plot is.
            (_, true) => top - auto_layout::MARGIN + auto_layout::EDGE * f64::from(titled),
            (_, false) => top,
        };
        let shift = match (page, any_line) {
            (false, _) => 0.0,
            (true, true) => 1.8,
            (true, false) => 0.14 * font + 0.55,
        };
        let mut x = ((w - total) / 2.0 + shift).max(4.0);
        for (e, wi) in entries.iter().zip(&widths) {
            key(e, (x, y + row / 2.0), (size, any_line), (look, font), out);
            let tx = x + text_at;
            label(
                &e.name,
                [tx, y - lift, tx + wi + font, y + row - lift],
                Align::Left,
                font,
                TEXT,
                out,
            );
            x = tx + wi + gap;
        }
        if overlay {
        } else if pos == "b" {
            bottom = y - if page { auto_layout::MARGIN } else { 2.0 };
        } else if page {
            top = y + row + auto_layout::MARGIN;
        } else {
            top += row + 2.0;
        }
        return [left, top, right, bottom];
    }
    // §21.2.2.94 legendPos `l`: at the left, else at the right.
    let at_left = pos == "l";
    let any_line = wide(entries);
    let (size, at) = match (page, any_line) {
        (true, false) => (font * 0.549, font * 0.8),
        (false, false) => (font * 0.8, font * 1.1),
        (true, true) => (font * 0.549, LINE_TEXT),
        (false, true) => (font * 0.8, LINE_TEXT),
    };
    // On a page as wide as the longest name asks for, 10 pt from the edge.
    let names = widths.iter().fold(0.0_f64, |m, w| m.max(*w));
    let lw = if page {
        (names + at + 10.0).min(w * 0.4)
    } else {
        (w * 0.24).clamp(40.0, 140.0)
    };
    let total = row * entries.len() as f64;
    let mut y = top + ((bottom - top) - total).max(0.0) / 2.0;
    let x = match (at_left, page) {
        (true, true) => 10.0,
        (true, false) => 4.0,
        (false, _) => w - lw,
    };
    for e in entries {
        let ky = if page {
            y + row / 2.0
        } else {
            y + row * 0.3 + size / 2.0
        };
        key(e, (x, ky), (size, any_line), (look, font), out);
        label(
            &e.name,
            [x + at, y - lift, x + lw - 2.0, y + row - lift],
            Align::Left,
            font,
            TEXT,
            out,
        );
        y += row;
    }
    // From the legend to the plot.
    let gap = match (page, any_line) {
        (false, _) => 6.0,
        (true, true) => 15.5,
        (true, false) => 13.4 + 0.26 * font,
    };
    if overlay {
    } else if at_left {
        left = lw + gap;
    } else {
        right = w - lw - gap;
    }
    [left, top, right, bottom]
}
