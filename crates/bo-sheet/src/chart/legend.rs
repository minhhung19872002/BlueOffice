//! The keys and the order of a legend (§21.2.2.93), and its rows in the automatic layout, measured
//! on exports of the reference presentation app: 9, 12 and 18 pt, at the bottom and at the right.

use super::{
    auto_layout, circle, elements, hline, polyline, rect, stacked, text_width, Align, ChartKind,
    ChartPlot, Command, LabelFn, Look, Paint, PathSeg, Rgba, Ser, Stroke, TEXT,
};

/// Length of the line in the key of a line series, in points whatever the text size.
pub(super) const LINE_KEY: f64 = 19.2;
/// From the start of that line to the text.
pub(super) const LINE_TEXT: f64 = 21.25;
/// The same of a legend with dotted lines: two dots more, whatever the text size (measured at 9 and
/// 12 pt).
const DOTTED_KEY: f64 = 25.2;
const DOTTED_TEXT: f64 = 28.0;

/// One entry of a legend.
pub(super) struct Entry<'a> {
    pub name: String,
    pub color: Rgba,
    /// A line instead of a square: its width (0 = markers only), and the series with the markers on
    /// it.
    pub line: Option<(f64, Option<&'a Ser>)>,
    /// The line is made of round dots (trend lines).
    pub dotted: bool,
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

/// The length of the lines in the keys of `entries`.
pub(super) fn line_key(entries: &[Entry<'_>]) -> f64 {
    if entries.iter().any(|e| e.dotted) {
        DOTTED_KEY
    } else {
        LINE_KEY
    }
}

/// From the start of such a line to the text.
pub(super) fn line_text(entries: &[Entry<'_>]) -> f64 {
    if entries.iter().any(|e| e.dotted) {
        DOTTED_TEXT
    } else {
        LINE_TEXT
    }
}

/// Columns and rows of a legend over or under the plot with more entries than fit side by side.
pub(super) struct Grid {
    columns: usize,
    pub rows: usize,
    pitch: f64,
    left: f64,
}

/// The grid of entries of `widths` points beside keys that take `key`, in a chart `w` points wide where
/// they would be `total` long in one row; `None` when they fit. Each column is as wide as the widest
/// name asks for (measured: 132.6 pt for one of 101 at 12 pt, four columns on 640 pt; 107.5 for one of
/// 76 at 9 pt, three on 432, where four would leave 2 pt).
pub(super) fn grid(widths: &[f64], key: f64, total: f64, w: f64) -> Option<Grid> {
    let room = w - 2.0 * auto_layout::EDGE;
    if total <= room {
        return None;
    }
    let pitch = key + widths.iter().fold(0.0_f64, |m, w| m.max(*w)) + 3.6;
    let columns = ((room / pitch).floor() as usize).clamp(1, widths.len().max(1));
    Some(Grid {
        columns,
        rows: widths.len().div_ceil(columns),
        pitch,
        left: (w - columns as f64 * pitch) / 2.0 + 3.9,
    })
}

impl Grid {
    /// Where entry `i` starts, and how far its row is over the last one with rows `row` points high.
    pub(super) fn at(&self, i: usize, row: f64) -> (f64, f64) {
        let (y, x) = (i / self.columns, i % self.columns);
        (
            self.left + x as f64 * self.pitch,
            (self.rows - 1 - y) as f64 * row,
        )
    }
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
    plots
        .iter()
        .flat_map(|(p, ss)| {
            // The tapes of a 3-D chart have squares.
            let line = (p.kind == ChartKind::Line && !p.three_d)
                || matches!(p.kind, ChartKind::Scatter | ChartKind::Stock)
                || (p.kind == ChartKind::Radar && p.style.as_deref() != Some("filled"));
            let auto = look.line_w;
            let group = ss.iter().flat_map(move |s| {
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
                    dotted: false,
                    point: i,
                    shape: if p.kind == ChartKind::Bubble {
                        Shape::Disc
                    } else {
                        Shape::Square
                    },
                })
            });
            let mut group: Vec<Entry<'a>> = group.collect();
            // Each group by itself. The points of varied colours keep their order.
            if last_first(p) && group.iter().all(|e| e.point == 0) {
                group.reverse();
            }
            group
        })
        .collect()
}

/// The key of `e` from `x` on, `size` points square (as `long` as the lines in a legend with lines),
/// centred on `y`.
pub(super) fn key(
    e: &Entry<'_>,
    (x, y): (f64, f64),
    (size, long): (f64, Option<f64>),
    (look, font): (&Look, f64),
    out: &mut Vec<Command>,
) {
    let Some((w, s)) = e.line else {
        let across = long.unwrap_or(size);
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
        let line = hline(x, x + long.unwrap_or(LINE_KEY), y, e.color, w.min(4.0));
        out.push(if e.dotted { dots(line) } else { line });
    }
    if let Some(s) = s {
        let mid = (x + long.map_or(0.39 * font, |l| l / 2.0), y);
        if !elements::key_marker(s, e.point, mid, font, out) {
            look.markers(&[mid], s.mark(e.point), out);
        }
    }
}

/// `line` in round dots, as trend lines are (§20.1.10.48 sysDot).
fn dots(line: Command) -> Command {
    let Command::Line {
        x1,
        y1,
        x2,
        y2,
        color,
        width,
        ..
    } = line
    else {
        return line;
    };
    Command::Path {
        segs: vec![PathSeg::M(x1, y1), PathSeg::L(x2, y2)],
        fill: None,
        stroke: Some(Stroke {
            width,
            color,
            dash: vec![0.1, 2.9],
            cap: "round".into(),
            join: "round".into(),
        }),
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
        let text_at = if any_line { line_text(entries) } else { at };
        let long = any_line.then(|| line_key(entries));
        let gap = if any_line { 6.5 + 0.36 * font } else { gap };
        // Names of less than four letters stand closer (measured at 12 pt: 3.4 pt for one, 2.4 for
        // two, none from four on).
        let gaps: Vec<f64> = entries
            .iter()
            .map(|e| {
                let short = 4_usize.saturating_sub(e.name.chars().count().max(1));
                gap - if page {
                    0.097 * font * short as f64
                } else {
                    0.0
                }
            })
            .collect();
        let total: f64 = widths
            .iter()
            .zip(&gaps)
            .map(|(wi, gap)| text_at + wi + gap)
            .sum::<f64>()
            - gaps.last().unwrap_or(&gap);
        if let Some(g) = grid(&widths, text_at, total, w) {
            let high = g.rows as f64 * row;
            // The last row stands a little nearer to the edge than a single one.
            let y = match pos {
                "b" => h - high - auto_layout::EDGE + 1.2,
                _ if page => top - auto_layout::MARGIN + auto_layout::EDGE * f64::from(titled),
                _ => top,
            };
            for (i, (e, wi)) in entries.iter().zip(&widths).enumerate() {
                let (x, up) = g.at(i, row);
                let y = y + high - row - up;
                key(e, (x, y + row / 2.0), (size, long), (look, font), out);
                let place = [
                    x + text_at,
                    y - lift,
                    x + text_at + wi + font,
                    y + row - lift,
                ];
                label(&e.name, place, Align::Left, font, TEXT, out);
            }
            if !overlay && pos == "b" {
                bottom = y - auto_layout::MARGIN;
            } else if !overlay {
                top = y + high + auto_layout::MARGIN;
            }
            return [left, top, right, bottom];
        }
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
        for ((e, wi), gap) in entries.iter().zip(&widths).zip(&gaps) {
            key(e, (x, y + row / 2.0), (size, long), (look, font), out);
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
        (true, true) => (font * 0.549, line_text(entries)),
        (false, true) => (font * 0.8, line_text(entries)),
    };
    let long = any_line.then(|| line_key(entries));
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
        key(e, (x, ky), (size, long), (look, font), out);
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
