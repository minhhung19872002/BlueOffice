//! The keys and the order of a legend (§21.2.2.93), and its rows in the automatic layout, measured
//! on exports of the reference presentation app: 9, 12 and 18 pt, at the bottom and at the right.

use super::{
    auto_layout, elements, hline, rect, stacked, text_width, Align, ChartKind, ChartPlot, Command,
    LabelFn, Look, Rgba, Ser, TEXT,
};

/// Length of the line in the key of a line series, in points whatever the text size.
pub(super) const LINE_KEY: f64 = 19.2;
/// From the start of that line to the text.
pub(super) const LINE_TEXT: f64 = 21.25;

/// One entry of a legend.
pub(super) struct Entry<'a> {
    pub name: String,
    pub color: Rgba,
    /// A line instead of a square: its width, and the series with the markers on it.
    pub line: Option<(f64, Option<&'a Ser>)>,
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
            let line = matches!(p.kind, ChartKind::Line)
                || (p.kind == ChartKind::Radar && p.style.as_deref() != Some("filled"));
            ss.iter().map(move |s| Entry {
                name: s.name.clone(),
                color: s.color,
                line: line.then(|| (s.opts.line_w.unwrap_or(look.line_w), Some(s))),
            })
        })
        .collect();
    if let [(p, _)] = plots {
        if last_first(p) {
            out.reverse();
        }
    }
    out
}

/// The key of `e` from `x` on, `size` points square, centred on `y`.
pub(super) fn key(
    e: &Entry<'_>,
    (x, y): (f64, f64),
    size: f64,
    look: &Look,
    out: &mut Vec<Command>,
) {
    let Some((w, s)) = e.line else {
        out.push(rect(x, y - size / 2.0, size, size, e.color));
        return;
    };
    out.push(hline(x, x + LINE_KEY, y, e.color, w));
    if let Some(s) = s {
        let mid = [(x + LINE_KEY / 2.0, y)];
        if !elements::own_markers(s, &mid, out) {
            look.markers(&mid, e.color, out);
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
        let any_line = entries.iter().any(|e| e.line.is_some());
        let text_at = |e: &Entry<'_>| if e.line.is_some() { LINE_TEXT } else { at };
        let gap = |e: &Entry<'_>| {
            if e.line.is_some() {
                6.5 + 0.36 * font
            } else {
                gap
            }
        };
        let total: f64 = entries
            .iter()
            .zip(&widths)
            .map(|(e, wi)| text_at(e) + wi + gap(e))
            .sum::<f64>()
            - entries.last().map_or(0.0, gap);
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
            key(e, (x, y + row / 2.0), size, look, out);
            let tx = x + text_at(e);
            label(
                &e.name,
                [tx, y - lift, tx + wi + font, y + row - lift],
                Align::Left,
                font,
                TEXT,
                out,
            );
            x = tx + wi + gap(e);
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
    let any_line = entries.iter().any(|e| e.line.is_some());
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
        key(e, (x, ky), size, look, out);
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
