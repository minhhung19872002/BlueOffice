//! §21.2.2.54 dTable: a table of the values under the plot, measured in the reference spreadsheet on
//! ten charts of 418 × 242 and 338 × 282 pt, and at 12 pt with titles of the axes on slides.

use super::{
    auto_layout, elements, fmt_num, hline, legend, text_width, vline, Align, LabelFn, Look, Ser,
    GRID, TEXT,
};
use crate::numfmt::Locale;
use bo_model::sheet::{Chart, ChartKind, ChartPlot};
use bo_render::{Command, Rgba};

/// What a row is higher than its line of text.
const ROW: f64 = 3.35;
/// The same of the head, once however many lines it has, in sizes of the font.
const HEAD: f64 = 0.316;
/// From the plot of bars that lie to the table, beside the room for the numbers under the plot.
const UNDER_NUMBERS: f64 = 18.1;
/// The same with a title under the table.
const UNDER_NUMBERS_TITLED: f64 = 12.0;
/// Lines and sides of columns without a look.
const PLAIN_LINE: Rgba = Rgba(0x8A, 0x8A, 0x8A, 255);

/// A data table with its place under a plot.
pub(super) struct Table<'a> {
    /// Lines of the names over the columns.
    head: Vec<Vec<String>>,
    /// Series with their keys in the legend, from the top down.
    rows: Vec<(&'a Ser, Option<legend::Entry<'a>>)>,
    /// Width of the column of the series' names.
    names: f64,
    /// Where the names start in it.
    indent: f64,
    /// How far it reaches beyond a plot of bars that lie.
    over: f64,
    /// Top and bottom.
    span: (f64, f64),
    /// The lowest the plot (with the numbers of bars that lie) reaches.
    pub plot_bottom: f64,
    /// The leftmost the plot starts.
    pub plot_left: f64,
}

/// Lays the table out in a chart `h` points high whose plot may reach from `left` to `right` and down
/// to `bottom`, over the title of an axis if `titled`. The names may reach to `edge`, beside such
/// titles.
pub(super) fn set<'a>(
    plots: &'a [(&'a ChartPlot, Vec<Ser>)],
    ([edge, left, right, bottom, h], titled): ([f64; 5], bool),
    chart: &Chart,
    font: f64,
    look: &Look,
    locale: &Locale,
    label: &mut LabelFn<'_>,
) -> Table<'a> {
    let lies = plots
        .iter()
        .all(|(p, _)| p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar"));
    let keys = !chart.axes.table_no_keys;
    // Each group is listed as it stands, from the top down (measured on bars, columns, lines and areas
    // side by side and on each other, with a group on the secondary axis).
    let (mut series, mut entries): (Vec<&Ser>, Vec<legend::Entry<'a>>) = (Vec::new(), Vec::new());
    for (p, ss) in plots {
        let (down, lying) = (super::stacked(p), super::flat(p));
        let from = series.len();
        series.extend(ss);
        if down != lying {
            series[from..].reverse();
        }
        let from = entries.len();
        entries.extend(legend::series(&[(*p, ss)], None, look));
        // The legend has bars that lie in this order already.
        if down && !lying {
            entries[from..].reverse();
        }
    }
    let lines = keys && entries.iter().any(|e| e.line.is_some());
    let indent = match (keys, lines) {
        (false, _) => 1.9,
        (true, false) => 0.7 + 1.067 * font,
        (true, true) => 24.4,
    };
    let widest = series
        .iter()
        .fold(0.0_f64, |w, s| w.max(text_width(label, &s.name, font)));
    let names = (indent + widest + 1.3 + 0.1 * font).min((right - left) / 2.0);
    // 5 pt from the edge of the chart, 11 with the numbers of bars that lie over it.
    let free = (h - bottom - auto_layout::MARGIN).abs() < 0.1;
    let out = auto_layout::MARGIN - 5.0;
    let foot = match (lies, titled) {
        (true, true) => bottom - 1.8,
        (false, true) => bottom + 4.2,
        (false, false) if free => bottom + out,
        _ => bottom,
    };
    let over = if lies && titled { 0.73 * font } else { 0.0 };
    // The numbers and the title of the axis stand between, and the names may cover the title.
    let plot_left = edge + names + if lies { over } else { out };
    let n = series.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    let slot = (right - plot_left).max(1.0) / n.max(1) as f64;
    let own = chart.axes.cat.num_fmt.as_deref().filter(|f| !f.is_empty());
    let head: Vec<Vec<String>> = (0..n)
        .map(|i| {
            let mut named = series.iter().filter_map(|s| s.cats.get(i));
            let name = named.find(|c| !c.is_empty()).cloned();
            let name = name.unwrap_or_else(|| (i + 1).to_string());
            let name = match (own, name.trim().parse::<f64>(), &look.dates) {
                (Some(code), Ok(v), _) => elements::fmt_code(v, Some(code), locale),
                (_, _, Some(d)) => (d.at.get(i).and_then(|k| d.names.get(*k)))
                    .cloned()
                    .unwrap_or(name),
                _ => name,
            };
            broken(&name, slot - 4.0, font, label)
        })
        .collect();
    let line = auto_layout::line(font);
    let deep = head.iter().map(Vec::len).max().unwrap_or(1).max(1) as f64;
    let head_h = deep * line + if lies { 0.0 } else { HEAD * font };
    let top = foot - series.len() as f64 * (line + ROW) - head_h;
    let mut entries = if keys && entries.len() == series.len() {
        entries
    } else {
        Vec::new()
    }
    .into_iter();
    Table {
        head,
        rows: series.into_iter().map(|s| (s, entries.next())).collect(),
        names,
        indent,
        over,
        span: (top, foot),
        plot_bottom: match (lies, titled) {
            (true, true) => top - UNDER_NUMBERS_TITLED,
            (true, false) => top - UNDER_NUMBERS,
            _ => top,
        },
        plot_left,
    }
}

/// `v` with at most six digits, as cells of the table show it (93.530768 → 93.5308).
fn general(v: f64, locale: &Locale) -> String {
    if v == 0.0 || !v.is_finite() || v.abs() < 1e-4 || v.abs() >= 1e5 {
        return fmt_num(v, locale);
    }
    let digits = (5.0 - v.abs().log10().floor()).clamp(0.0, 9.0) as usize;
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        &s
    };
    if locale.decimal == ',' {
        s.replace('.', ",")
    } else {
        s.to_owned()
    }
}

/// `text` in lines at most `room` wide, broken between words, long words anywhere.
fn broken(text: &str, room: f64, font: f64, label: &mut LabelFn<'_>) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let joined = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if text_width(label, &joined, font) <= room {
            line = joined;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        for c in word.chars() {
            line.push(c);
            if line.chars().count() > 1 && text_width(label, &line, font) > room {
                line.pop();
                lines.push(std::mem::replace(&mut line, c.to_string()));
            }
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

impl Table<'_> {
    /// Draws it under a plot from `pl` to `pr` with `n` categories.
    pub(super) fn draw(
        &self,
        (pl, pr, n): (f64, f64, usize),
        (look, font, locale): (&Look, f64, &Locale),
        label: &mut LabelFn<'_>,
        out: &mut Vec<Command>,
    ) {
        let (color, width) = if look.axis_auto {
            (PLAIN_LINE, 0.5)
        } else {
            (GRID, 0.75)
        };
        let (top, foot) = self.span;
        let (pl, pr) = (pl - self.over, pr + self.over);
        let line = auto_layout::line(font);
        let row = line + ROW;
        let slot = (pr - pl) / n.max(1) as f64;
        let left = pl - self.names;
        let body = foot - self.rows.len() as f64 * row;
        let mut text = |t: &str, x: f64, w: f64, mid: f64, a: Align, out: &mut Vec<Command>| {
            let y = mid - auto_layout::LIFT * font;
            let place = [x, y - 0.8 * font, x + w, y + 0.8 * font];
            label(t, place, a, font, TEXT, out);
        };
        if self.plot_bottom < top {
            out.push(hline(pl, pr, top, color, width));
        }
        for (i, lines) in self.head.iter().enumerate().take(n) {
            let x = pl + i as f64 * slot;
            for (k, t) in lines.iter().enumerate() {
                let mid = top + 1.8 + (k as f64 + 0.5) * line;
                text(t, x, slot, mid, Align::Center, out);
            }
        }
        for (k, (s, key)) in self.rows.iter().enumerate() {
            let y = body + k as f64 * row;
            let mid = y + row / 2.0;
            out.push(hline(left, pr, y, color, width));
            if let Some(e) = key {
                let square = if e.line.is_some() {
                    3.2
                } else {
                    0.8 + 0.267 * font
                };
                let at = (left + square, mid);
                legend::key(e, at, (0.549 * font, None), (look, font), out);
            }
            let room = self.names - self.indent + font;
            text(&s.name, left + self.indent, room, mid, Align::Left, out);
            for i in 0..n {
                let Some(v) = s.vals.get(i).copied().flatten() else {
                    continue;
                };
                let v = match s.opts.labels.as_ref().and_then(|l| l.num_fmt.as_deref()) {
                    Some(f) => elements::fmt_code(v, Some(f), locale),
                    None => general(v, locale),
                };
                let x = pl + i as f64 * slot;
                text(&v, x, slot, mid, Align::Center, out);
            }
        }
        out.push(hline(left, pr, foot, color, width));
        out.push(vline(left, body, foot, color, width));
        for i in 0..=n {
            out.push(vline(pl + i as f64 * slot, top, foot, color, width));
        }
    }
}
