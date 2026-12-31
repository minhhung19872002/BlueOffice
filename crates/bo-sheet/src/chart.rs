//! Charts on worksheets: live data from the referenced ranges (falling back to
//! the cached values of the chart part, ECMA-376 Part 1, §21.2.2.120 `numCache`)
//! and drawing into the display list.
//!
//! Supported plot groups (§21.2.2 `c:plotArea` children): bar/column (clustered,
//! stacked, percent-stacked), line, area, pie, doughnut and scatter; several
//! groups in one chart are drawn as a combo on shared axes. The palette and the
//! layout are BlueSheet's own.

use crate::cells::{abs_ref, resolve_ref};
use crate::numfmt::Locale;
use crate::render::format_cell;
use bo_model::sheet::{
    CellRange, CellRef, CellValue, Chart, ChartColor, ChartKind, ChartPlot, ChartSeries, Marker,
    Workbook,
};
use bo_render::{Command, Paint, PathSeg, Rgba, Stroke};
use std::collections::HashMap;

mod auto_layout;
#[cfg(test)]
mod automatic_tests;
mod cat_axis;
mod data_table;
mod date_axis;
mod dense;
mod elements;
#[cfg(test)]
mod elements_tests;
mod ex_style;
#[cfg(test)]
mod ex_style_tests;
mod extended;
mod legend;
mod look;
mod map;
#[cfg(test)]
mod measured_tests;
mod scales;
mod three_d;

use ex_style::Words;
use look::Look;

/// Series colours (BlueSheet palette).
pub const PALETTE: [Rgba; 8] = [
    Rgba(0x2E, 0x6D, 0xB4, 255),
    Rgba(0xF2, 0x8C, 0x28, 255),
    Rgba(0x2F, 0xA3, 0x6B, 255),
    Rgba(0xD6, 0x45, 0x45, 255),
    Rgba(0x7E, 0x57, 0xC2, 255),
    Rgba(0xC9, 0xA2, 0x27, 255),
    Rgba(0x1F, 0xA7, 0xA8, 255),
    Rgba(0x6B, 0x72, 0x80, 255),
];

const GRID: Rgba = Rgba(0xE1, 0xE4, 0xE8, 255);
const AXIS: Rgba = Rgba(0x8A, 0x90, 0x99, 255);
const TEXT: Rgba = Rgba(0x3C, 0x40, 0x43, 255);

/// Maximum number of points read from a range.
const MAX_POINTS: usize = 4_000;

/// Text alignment of a label inside its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    /// Flush with the left edge of the box.
    Left,
    /// Centred horizontally in the box.
    Center,
    /// Flush with the right edge of the box.
    Right,
}

/// Draws `text` into the box `[l, t, r, b]` (points) with a font size.
pub type LabelFn<'a> = dyn FnMut(&str, [f64; 4], Align, f64, Rgba, &mut Vec<Command>) + 'a;

/// How the letters of a label are set.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pen {
    /// Bold.
    pub bold: bool,
    /// Space added after each letter in points (§21.1.2.3.9 rPr@spc).
    pub spacing: f64,
}

/// [`LabelFn`] told how the letters are set.
pub type PenFn<'a> = dyn FnMut(&str, [f64; 4], Align, f64, Rgba, Pen, &mut Vec<Command>) + 'a;

/// Values of a range, row-major (`None` for non-numeric cells).
fn range_cells(wb: &Workbook, sheet: usize, r: CellRange) -> Vec<Option<&bo_model::sheet::Cell>> {
    let Some(ws) = wb.sheets.get(sheet) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for row in r.first.row..=r.last.row {
        for col in r.first.col..=r.last.col {
            out.push(ws.cell(row, col));
            if out.len() >= MAX_POINTS {
                return out;
            }
        }
    }
    out
}

/// Live data of a series: (name, categories, values). References that do not
/// resolve keep the cached data of the chart part.
pub fn series_data(
    wb: &Workbook,
    sheet: usize,
    s: &ChartSeries,
    locale: &Locale,
) -> (Option<String>, Vec<String>, Vec<Option<f64>>) {
    let text = |c: Option<&bo_model::sheet::Cell>| {
        c.map(|c| format_cell(wb, c, locale).text)
            .unwrap_or_default()
    };
    let name = s
        .name_ref
        .as_deref()
        .and_then(|f| resolve_ref(wb, sheet, f))
        .map(|(si, r)| text(range_cells(wb, si, r).first().copied().flatten()))
        .or_else(|| s.name.clone());
    let cats = s
        .cat_ref
        .as_deref()
        .and_then(|f| resolve_ref(wb, sheet, f))
        .map_or_else(
            || s.categories.clone(),
            |(si, r)| range_cells(wb, si, r).into_iter().map(text).collect(),
        );
    let vals = s
        .val_ref
        .as_deref()
        .and_then(|f| resolve_ref(wb, sheet, f))
        .map_or_else(
            || s.values.clone(),
            |(si, r)| {
                range_cells(wb, si, r)
                    .into_iter()
                    .map(|c| match c.map(|c| &c.value) {
                        Some(CellValue::Number(n)) => Some(*n),
                        _ => None,
                    })
                    .collect()
            },
        );
    (name, cats, vals)
}

/// Text among the values of a series counts as zero, except on a map (measured; the caches of the
/// reference spreadsheet say so too).
fn text_as_zero(
    wb: &Workbook,
    sheet: usize,
    s: &ChartSeries,
    kind: &ChartKind,
    vals: &mut [Option<f64>],
) {
    if *kind == ChartKind::RegionMap {
        return;
    }
    let Some((si, r)) = s.val_ref.as_deref().and_then(|f| resolve_ref(wb, sheet, f)) else {
        return;
    };
    for (v, c) in vals.iter_mut().zip(range_cells(wb, si, r)) {
        if c.is_some_and(|c| matches!(c.value, CellValue::Text(_))) {
            *v = Some(0.0);
        }
    }
}

/// Numbers of a referenced range (`None` for cells without a number); `None` when the reference
/// does not resolve.
fn range_numbers(wb: &Workbook, sheet: usize, f: Option<&str>) -> Option<Vec<Option<f64>>> {
    let (si, r) = resolve_ref(wb, sheet, f?)?;
    Some(
        range_cells(wb, si, r)
            .into_iter()
            .map(|c| match c.map(|c| &c.value) {
                Some(CellValue::Number(n)) => Some(*n),
                _ => None,
            })
            .collect(),
    )
}

/// Error bars with the live values of their custom ranges (plus, minus).
fn live_err_bars(
    wb: &Workbook,
    sheet: usize,
    e: &bo_model::sheet::ErrorBars,
) -> bo_model::sheet::ErrorBars {
    let mut e = e.clone();
    if let Some(v) = range_numbers(wb, sheet, e.plus_ref.as_deref()) {
        e.plus = v;
    }
    if let Some(v) = range_numbers(wb, sheet, e.minus_ref.as_deref()) {
        e.minus = v;
    }
    e
}

/// The places of the `n` points of an XY series along the X axis: its X values, or 1, 2, 3… when there
/// is text among them (measured) or none.
fn x_values(wb: &Workbook, sheet: usize, s: &ChartSeries, n: usize) -> Vec<f64> {
    let live = s
        .cat_ref
        .as_deref()
        .and_then(|f| resolve_ref(wb, sheet, f))
        .map(|(si, r)| {
            range_cells(wb, si, r)
                .into_iter()
                .map(|c| match c.map(|c| &c.value) {
                    Some(CellValue::Number(n)) => Ok(Some(*n)),
                    Some(CellValue::Text(_)) => Err(()),
                    _ => Ok(None),
                })
                .collect::<Result<Vec<Option<f64>>, ()>>()
        });
    let own = live.unwrap_or_else(|| {
        s.categories
            .iter()
            .map(|c| match c.trim() {
                "" => Ok(None),
                c => c.replace(',', ".").parse::<f64>().map(Some).map_err(|_| ()),
            })
            .collect()
    });
    let own = own.unwrap_or_default();
    (0..n)
        .map(|i| own.get(i).copied().flatten().unwrap_or((i + 1) as f64))
        .collect()
}

/// The levels of the categories of a hierarchical series (innermost first) from a range of several
/// columns, the outermost at the left. A group is named once or in every row.
fn live_levels(
    wb: &Workbook,
    sheet: usize,
    s: &ChartSeries,
    locale: &Locale,
) -> Option<Vec<Vec<String>>> {
    let (si, r) = resolve_ref(wb, sheet, s.cat_ref.as_deref()?)?;
    if r.cols() < 2 {
        return None;
    }
    let ws = wb.sheets.get(si)?;
    let mut levels: Vec<Vec<String>> = Vec::new();
    // Rows in which a group further out begins.
    let mut fresh: Vec<bool> = Vec::new();
    for c in r.first.col..=r.last.col {
        let mut column: Vec<String> = (r.first.row..=r.last.row)
            .map(|row| {
                ws.cell(row, c)
                    .map(|cell| format_cell(wb, cell, locale).text)
                    .unwrap_or_default()
            })
            .collect();
        fresh.resize(column.len(), false);
        if c < r.last.col {
            for i in 0..column.len() {
                if !column[i].is_empty() {
                    fresh[i] = fresh[i] || i == 0 || column[i] != column[i - 1];
                } else if i > 0 && !fresh[i] {
                    column[i] = column[i - 1].clone();
                }
            }
        }
        levels.insert(0, column);
    }
    Some(levels)
}

/// `chart` of sheet `si` with the values its ranges have now in its caches.
#[must_use]
pub fn with_live_caches(wb: &Workbook, si: usize, chart: &Chart, locale: &Locale) -> Chart {
    let mut c = chart.clone();
    for p in &mut c.plots {
        for s in &mut p.series {
            let (name, cats, vals) = series_data(wb, si, s, locale);
            s.name = name;
            s.categories = cats;
            s.values = vals;
            s.err_bars = s.err_bars.as_ref().map(|e| live_err_bars(wb, si, e));
            s.err_bars_x = s.err_bars_x.as_ref().map(|e| live_err_bars(wb, si, e));
        }
    }
    // A map of categories caches its value texts too.
    if let (Some(m), Some(s)) = (
        c.map.as_ref().filter(|m| m.categorical),
        c.plots.first().and_then(|p| p.series.first()),
    ) {
        let texts = map::value_texts(wb, si, s, m, locale);
        if let Some(m) = c.map.as_mut() {
            m.text_values = texts;
        }
    }
    c
}

/// Refreshes the cached values of every chart from its ranges (before saving).
pub fn refresh_caches(wb: &mut Workbook, locale: &Locale) {
    for si in 0..wb.sheets.len() {
        let updated: Vec<Chart> = (wb.sheets[si].charts.iter())
            .map(|c| with_live_caches(wb, si, c, locale))
            .collect();
        wb.sheets[si].charts = updated;
    }
}

/// The chart type names accepted by [`new_chart`].
pub const CHART_TYPES: &[&str] = &[
    "column",
    "stackedColumn",
    "percentColumn",
    "bar",
    "stackedBar",
    "percentBar",
    "line",
    "stackedLine",
    "percentLine",
    "area",
    "stackedArea",
    "percentArea",
    "pie",
    "explodedPie",
    "doughnut",
    "pieOfPie",
    "barOfPie",
    "scatter",
    "bubble",
    "radar",
    "radarMarker",
    "radarFilled",
    "stock",
    "stockUpDown",
    "stockVolume",
    "stockVolumeUpDown",
    "surface",
    "surfaceWireframe",
    "waterfall",
    "treemap",
    "sunburst",
    "histogram",
    "pareto",
    "boxWhisker",
    "funnel",
    "regionMap",
    "column3D",
    "clusteredColumn3D",
    "stackedColumn3D",
    "percentColumn3D",
    "cylinder3D",
    "cone3D",
    "pyramid3D",
    "bar3D",
    "stackedBar3D",
    "percentBar3D",
    "line3D",
    "area3D",
    "stackedArea3D",
    "percentArea3D",
    "pie3D",
    "explodedPie3D",
    "surface3D",
    "surfaceWireframe3D",
    "combo",
];

/// The [`CHART_TYPES`] name of a chart (several groups: `combo`).
#[must_use]
pub fn type_name(c: &Chart) -> &'static str {
    // Volume-high-low-close / volume-open-high-low-close: volume columns on the primary axis, the
    // §21.2.2.198 stockChart on the secondary one.
    if let [vol, stock] = c.plots.as_slice() {
        if vol.kind == ChartKind::Bar && stock.kind == ChartKind::Stock && !vol.three_d {
            return if stock.flag {
                "stockVolumeUpDown"
            } else {
                "stockVolume"
            };
        }
    }
    if c.plots.len() > 1 {
        return "combo";
    }
    let Some(p) = c.plots.first() else {
        return "column";
    };
    let g = p.grouping.as_deref();
    let horizontal = p.bar_dir.as_deref() == Some("bar");
    // 3-D groups (§21.2.2.15 bar3DChart, …; bar shape §21.2.2.177).
    if p.three_d {
        return match p.kind {
            ChartKind::Bar => match (horizontal, g, p.style.as_deref()) {
                (true, Some("stacked"), _) => "stackedBar3D",
                (true, Some("percentStacked"), _) => "percentBar3D",
                (true, _, _) => "bar3D",
                (false, Some("stacked"), _) => "stackedColumn3D",
                (false, Some("percentStacked"), _) => "percentColumn3D",
                (false, _, Some("cylinder")) => "cylinder3D",
                (false, _, Some("cone" | "coneToMax")) => "cone3D",
                (false, _, Some("pyramid" | "pyramidToMax")) => "pyramid3D",
                (false, Some("standard"), _) => "column3D",
                _ => "clusteredColumn3D",
            },
            ChartKind::Line => "line3D",
            ChartKind::Area => match g {
                Some("stacked") => "stackedArea3D",
                Some("percentStacked") => "percentArea3D",
                _ => "area3D",
            },
            ChartKind::Pie if p.series.iter().any(|s| s.explosion > 0) => "explodedPie3D",
            ChartKind::Pie => "pie3D",
            ChartKind::Surface if p.flag => "surfaceWireframe3D",
            ChartKind::Surface => "surface3D",
            _ => "column",
        };
    }
    match p.kind {
        ChartKind::Bar => match (horizontal, g) {
            (false, Some("stacked")) => "stackedColumn",
            (false, Some("percentStacked")) => "percentColumn",
            (true, Some("stacked")) => "stackedBar",
            (true, Some("percentStacked")) => "percentBar",
            (true, _) => "bar",
            _ => "column",
        },
        ChartKind::Line => match g {
            Some("stacked") => "stackedLine",
            Some("percentStacked") => "percentLine",
            _ => "line",
        },
        ChartKind::Area => match g {
            Some("stacked") => "stackedArea",
            Some("percentStacked") => "percentArea",
            _ => "area",
        },
        ChartKind::Pie if p.series.iter().any(|s| s.explosion > 0) => "explodedPie",
        ChartKind::Pie => "pie",
        ChartKind::Doughnut => "doughnut",
        ChartKind::OfPie if p.style.as_deref() == Some("bar") => "barOfPie",
        ChartKind::OfPie => "pieOfPie",
        ChartKind::Radar => match p.style.as_deref() {
            // The type without markers is written with that style and the symbol `none` too.
            Some("marker")
                if p.series
                    .iter()
                    .any(|s| s.marker.as_ref().is_none_or(|m| m.symbol != "none"))
                    || p.series.is_empty() =>
            {
                "radarMarker"
            }
            Some("filled") => "radarFilled",
            _ => "radar",
        },
        ChartKind::Stock if p.flag => "stockUpDown",
        ChartKind::Stock => "stock",
        ChartKind::Surface if p.flag => "surfaceWireframe",
        ChartKind::Surface => "surface",
        ChartKind::Scatter => "scatter",
        ChartKind::Bubble => "bubble",
        ChartKind::Waterfall => "waterfall",
        ChartKind::Treemap => "treemap",
        ChartKind::Sunburst => "sunburst",
        ChartKind::Histogram => "histogram",
        ChartKind::Pareto => "pareto",
        ChartKind::BoxWhisker => "boxWhisker",
        ChartKind::Funnel => "funnel",
        ChartKind::RegionMap => "regionMap",
        ChartKind::Other(_) => "column",
    }
}

/// The plot of a chart type name of [`CHART_TYPES`] (unknown names: clustered columns).
#[must_use]
pub fn plot_for(kind: &str) -> ChartPlot {
    // 3-D types: `column3D` stands the series one behind the other (§21.2.2.76 grouping standard),
    // `clusteredColumn3D` and the shapes (§21.2.2.177) cluster them; the others are their 2-D
    // type drawn in 3-D.
    if let Some(base) = kind.strip_suffix("3D") {
        let (base, standard, shape) = match base {
            "column" => ("column", true, None),
            "clusteredColumn" => ("column", false, None),
            "cylinder" | "cone" | "pyramid" => ("column", false, Some(base)),
            other => (other, false, None),
        };
        let mut p = plot_for(base);
        p.three_d = true;
        if standard {
            p.grouping = Some("standard".into());
        }
        if let Some(shape) = shape {
            p.style = Some(shape.into());
        }
        return p;
    }
    let (k, dir, grouping, style, flag) = match kind {
        "bar" => (ChartKind::Bar, Some("bar"), Some("clustered"), None, false),
        "stackedColumn" => (ChartKind::Bar, Some("col"), Some("stacked"), None, false),
        "percentColumn" => (
            ChartKind::Bar,
            Some("col"),
            Some("percentStacked"),
            None,
            false,
        ),
        "stackedBar" => (ChartKind::Bar, Some("bar"), Some("stacked"), None, false),
        "percentBar" => (
            ChartKind::Bar,
            Some("bar"),
            Some("percentStacked"),
            None,
            false,
        ),
        "line" => (ChartKind::Line, None, Some("standard"), None, false),
        "stackedLine" => (ChartKind::Line, None, Some("stacked"), None, false),
        "percentLine" => (ChartKind::Line, None, Some("percentStacked"), None, false),
        "area" => (ChartKind::Area, None, Some("standard"), None, false),
        "stackedArea" => (ChartKind::Area, None, Some("stacked"), None, false),
        "percentArea" => (ChartKind::Area, None, Some("percentStacked"), None, false),
        "pie" | "explodedPie" => (ChartKind::Pie, None, None, None, false),
        "doughnut" => (ChartKind::Doughnut, None, None, None, false),
        "pieOfPie" => (ChartKind::OfPie, None, None, Some("pie"), false),
        "barOfPie" => (ChartKind::OfPie, None, None, Some("bar"), false),
        "scatter" => (ChartKind::Scatter, None, None, None, false),
        "bubble" => (ChartKind::Bubble, None, None, None, false),
        "radar" => (ChartKind::Radar, None, None, Some("standard"), false),
        "radarMarker" => (ChartKind::Radar, None, None, Some("marker"), false),
        "radarFilled" => (ChartKind::Radar, None, None, Some("filled"), false),
        "stock" | "stockVolume" => (ChartKind::Stock, None, None, None, false),
        "stockUpDown" | "stockVolumeUpDown" => (ChartKind::Stock, None, None, None, true),
        "surface" => (ChartKind::Surface, None, None, None, false),
        "surfaceWireframe" => (ChartKind::Surface, None, None, None, true),
        "waterfall" => (ChartKind::Waterfall, None, None, None, false),
        "treemap" => (ChartKind::Treemap, None, None, None, false),
        "sunburst" => (ChartKind::Sunburst, None, None, None, false),
        "histogram" => (ChartKind::Histogram, None, None, None, false),
        "pareto" => (ChartKind::Pareto, None, None, None, false),
        "boxWhisker" => (ChartKind::BoxWhisker, None, None, Some("exclusive"), false),
        "funnel" => (ChartKind::Funnel, None, None, None, false),
        "regionMap" => (ChartKind::RegionMap, None, None, None, false),
        _ => (ChartKind::Bar, Some("col"), Some("clustered"), None, false),
    };
    ChartPlot {
        vary_colors: matches!(k, ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie),
        // A new doughnut's hole, as inserted by spreadsheet and presentation applications.
        hole_size: (k == ChartKind::Doughnut).then_some(INSERT_HOLE_SIZE),
        kind: k,
        bar_dir: dir.map(str::to_owned),
        grouping: grouping.map(str::to_owned),
        style: style.map(str::to_owned),
        flag,
        series: Vec::new(),
        ..ChartPlot::default()
    }
}

/// Series of a new chart of `kind`: bubble series from consecutive (value, size) series, stock charts
/// at most four series (open, high, low, close), an exploded pie's slices pushed out by a quarter of
/// the radius.
fn shape_series(kind: &str, plot: &mut ChartPlot) {
    match kind {
        "bubble" => {
            let all = std::mem::take(&mut plot.series);
            let mut it = all.into_iter();
            while let Some(mut y) = it.next() {
                if let Some(size) = it.next() {
                    y.size_ref = size.val_ref;
                    y.sizes = size.values;
                }
                plot.series.push(y);
            }
        }
        "stock" | "stockUpDown" | "stockVolume" => plot.series.truncate(4),
        "stockVolumeUpDown" => plot.series.truncate(5),
        // One series: waterfall, funnel, pareto, histogram, treemap and sunburst.
        "waterfall" | "funnel" | "pareto" | "histogram" | "treemap" | "sunburst" | "regionMap" => {
            plot.series.truncate(1);
        }
        "explodedPie" => {
            for s in &mut plot.series {
                s.explosion = 25;
            }
        }
        _ => {}
    }
}

/// Changes the chart type, keeping its series (combo: first series as
/// columns, the others as lines).
pub fn set_chart_type(chart: &mut Chart, kind: &str) {
    let before = chart.plots.first().map(|p| p.kind.clone());
    let series: Vec<ChartSeries> = chart.plots.drain(..).flat_map(|p| p.series).collect();
    chart.plots = arrange(kind, series);
    view_for_type(chart);
    labels_for_type(chart, before.as_ref());
    chart.dirty = true;
}

/// The data labels ([MS-ODRAWXML] 2.24.3 `cx:dataLabels`) a new chart of type `kind` has: the values
/// of a waterfall and of a funnel, the names in a treemap and a sunburst.
fn new_labels(kind: &ChartKind) -> Option<bo_model::chart_style::DataLabels> {
    let (value, pos) = match kind {
        ChartKind::Waterfall => (true, Some("outEnd")),
        ChartKind::Funnel => (true, None),
        ChartKind::Treemap => (false, Some("inEnd")),
        ChartKind::Sunburst => (false, Some("ctr")),
        _ => return None,
    };
    Some(bo_model::chart_style::DataLabels {
        value,
        category: !value,
        pos: pos.map(str::to_owned),
        ..bo_model::chart_style::DataLabels::default()
    })
}

/// A chart whose type was `before` and is now one that shows labels when new gets them, unless it
/// has labels of its own (other than those the type `before` brought).
pub fn labels_for_type(chart: &mut Chart, before: Option<&ChartKind>) {
    let Some(kind) = chart.plots.first().map(|p| &p.kind) else {
        return;
    };
    let labels = &chart.format.data_labels;
    let brought = labels.is_none() || *labels == before.and_then(new_labels);
    if let Some(new) = new_labels(kind).filter(|_| before != Some(kind) && brought) {
        chart.format.data_labels = Some(new);
    }
}

/// The plot groups of a chart of type `kind` holding `series`: a combo chart puts the first series in
/// columns and the others in lines; a volume stock chart (`stockVolume`, `stockVolumeUpDown`) puts the
/// first series (the volume) in columns on the primary axis and the others in a §21.2.2.198
/// stockChart on the secondary axis; every other type is one group.
#[must_use]
pub fn arrange(kind: &str, mut series: Vec<ChartSeries>) -> Vec<ChartPlot> {
    // A scatter chart shows its points, no line; the lines of the other types come back.
    for s in &mut series {
        s.no_line = kind == "scatter";
    }
    let volume = matches!(kind, "stockVolume" | "stockVolumeUpDown");
    if (kind == "combo" || volume) && series.len() > 1 {
        let mut first = plot_for("column");
        let mut rest = plot_for(if volume { kind } else { "line" });
        rest.secondary = volume;
        let mut it = series.into_iter();
        first.series.extend(it.next());
        rest.series.extend(it);
        vec![first, rest]
    } else {
        let mut p = plot_for(if kind == "combo" { "column" } else { kind });
        p.series = series;
        // A type change never drops data: only the exploded pie look is applied.
        if matches!(kind, "explodedPie" | "explodedPie3D") {
            shape_series("explodedPie", &mut p);
        }
        vec![p]
    }
}

/// The marker `m` of series `idx` as it is drawn, an automatic one by its place in the chart.
#[must_use]
pub fn shown_marker(mut m: Marker, idx: usize) -> Marker {
    elements::auto_marker(&mut m, idx, 2.25);
    m
}

/// Horizontal bars: the category axis stands at the side.
fn lies(c: &Chart) -> bool {
    c.plots
        .first()
        .is_some_and(|p| p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar"))
}

/// Size of a new axis title in hundredths of a point: 10 pt beside the 9 pt text of a new chart of a
/// sheet or a document and 13.3 pt beside the 11.97 pt of a slide (read in new charts of all three
/// reference applications), else that of the chart's text, or 10 pt.
pub fn new_axis_title_size(c: &Chart) -> u32 {
    match c.format.font_size {
        None | Some(900) => 1_000,
        Some(1_197) => 1_330,
        Some(own) => own,
    }
}

/// Axis titles added to `c` since it had the titles `had` (under the plot, beside it) get their
/// size ([`new_axis_title_size`]): a title without one is 18 pt in every application.
pub fn size_axis_titles(c: &mut Chart, had: (bool, bool)) {
    let size = Some(new_axis_title_size(c));
    let (under, beside) = if lies(c) {
        (&mut c.axes.val, &mut c.axes.cat)
    } else {
        (&mut c.axes.cat, &mut c.axes.val)
    };
    if c.x_title.is_some() && !had.0 {
        under.title_size = under.title_size.or(size);
    }
    if c.y_title.is_some() && !had.1 {
        beside.title_size = beside.title_size.or(size);
    }
}

/// A 3-D chart gets the view of a new 3-D chart (§21.2.2.228 view3D) unless it has one; a flat chart
/// drops it. Surfaces run from the first category to the last (§21.2.2.32 crossBetween `midCat`), bars
/// stand between the marks.
pub fn view_for_type(chart: &mut Chart) {
    match chart.plots.first().map(|p| &p.kind) {
        Some(ChartKind::Surface) => chart.axes.val.cross_mid = true,
        Some(ChartKind::Bar) => chart.axes.val.cross_mid = false,
        _ => {}
    }
    let pie = chart.plots.iter().all(|p| p.kind == ChartKind::Pie);
    if chart.plots.iter().any(|p| p.three_d) {
        if chart.axes.view3d.is_none() {
            chart.axes.view3d = Some(bo_model::sheet::View3D::new_chart(pie));
        }
    } else {
        chart.axes.view3d = None;
    }
}

/// A chart for the data in `range` of sheet `sheet`: the first row holds series
/// names and the first column categories when they are text (columns are series).
pub fn new_chart(wb: &Workbook, sheet: usize, range: CellRange, kind: &str) -> Option<Chart> {
    let ws = wb.sheets.get(sheet)?;
    let is_text = |r: u32, c: u32| {
        ws.cell(r, c)
            .is_some_and(|c| matches!(c.value, CellValue::Text(_) | CellValue::RichText(_)))
    };
    let header =
        range.rows() > 1 && (range.first.col..=range.last.col).any(|c| is_text(range.first.row, c));
    // Text or dates in the first column are the categories (a date axis for dates).
    let cat_col = range.cols() > 1
        && (range.first.row + u32::from(header)..=range.last.row)
            .all(|r| crate::chart_recommend::is_label(wb, ws, r, range.first.col));
    let r0 = range.first.row + u32::from(header);
    // Treemap / sunburst: every leading text column is a level of the categories.
    let text_cols = if matches!(kind, "treemap" | "sunburst") && cat_col {
        (range.first.col..=range.last.col)
            .take_while(|&c| {
                (r0..=range.last.row).all(|r| is_text(r, c) || ws.cell(r, c).is_none())
            })
            .count() as u32
    } else {
        u32::from(cat_col)
    };
    let text_cols = text_cols.min(range.cols().saturating_sub(1));
    let c0 = range.first.col + text_cols.max(u32::from(cat_col));
    if r0 > range.last.row || c0 > range.last.col {
        return None;
    }
    let name = &ws.name;
    let cat_ref = cat_col.then(|| {
        abs_ref(
            name,
            CellRange::new(
                CellRef::new(r0, range.first.col),
                CellRef::new(range.last.row, range.first.col + text_cols.max(1) - 1),
            ),
        )
    });
    let mut plot = plot_for(if kind == "combo" { "column" } else { kind });
    let first_plot_kind = kind;
    for c in c0..=range.last.col {
        plot.series.push(ChartSeries {
            name_ref: header
                .then(|| abs_ref(name, CellRange::single(CellRef::new(range.first.row, c)))),
            cat_ref: cat_ref.clone(),
            val_ref: Some(abs_ref(
                name,
                CellRange::new(CellRef::new(r0, c), CellRef::new(range.last.row, c)),
            )),
            ..ChartSeries::default()
        });
    }
    // Bubble data: X in the first column (when it holds numbers), then (Y, size) pairs;
    // scatter data: X in the first column, one Y series per other column.
    let xy = match first_plot_kind {
        "bubble" => plot.series.len() >= 3,
        "scatter" => plot.series.len() >= 2,
        _ => false,
    };
    if xy && !cat_col {
        let x = plot.series.remove(0);
        for s in &mut plot.series {
            s.cat_ref.clone_from(&x.val_ref);
        }
    }
    shape_series(
        first_plot_kind
            .strip_suffix("3D")
            .unwrap_or(first_plot_kind),
        &mut plot,
    );
    let mut chart = Chart {
        from: CellRef::new(range.first.row, range.last.col + 2),
        to: Some(CellRef::new(range.first.row + 15, range.last.col + 10)),
        plots: vec![plot],
        legend: Some("r".into()),
        dirty: true,
        ..Chart::default()
    };
    if matches!(kind, "combo" | "stockVolume" | "stockVolumeUpDown") {
        set_chart_type(&mut chart, kind);
    }
    if kind == "scatter" {
        for s in chart.plots.iter_mut().flat_map(|p| &mut p.series) {
            s.no_line = true;
        }
    }
    view_for_type(&mut chart);
    let mut data = chart.clone();
    refresh_one(wb, sheet, &mut data);
    init_map(wb, sheet, &mut data);
    Some(data)
}

/// Hole of a doughnut chart inserted from Insert › Charts: 75 % of the radius (§21.2.2.50
/// doughnutChart `holeSize`; black-box reference behaviour of spreadsheet and presentation
/// applications).
pub const INSERT_HOLE_SIZE: u32 = 75;

/// The hole of a doughnut group as a share of its radius (0 for other groups; 50 % without
/// `holeSize`).
fn hole_fraction(p: &ChartPlot) -> f64 {
    if p.kind == ChartKind::Doughnut {
        f64::from(p.hole_size.unwrap_or(50).clamp(1, 90)) / 100.0
    } else {
        0.0
    }
}

/// The look a chart inserted from Insert › Charts gets, as spreadsheet applications give it
/// (black-box reference behaviour):
/// - title: the series name when the chart plots one named series, otherwise `placeholder`
///   (the localized "Chart Title"; `None` = no title);
/// - legend: at the bottom when there are several series, for the slices of a pie, doughnut or
///   pie / bar of pie, at the top for a waterfall (increase / decrease / total) and for a treemap
///   (its top-level categories); no legend for a single series otherwise;
/// - data labels: the values of a waterfall and of a funnel, the names in a treemap and a sunburst;
/// - clustered 2-D columns 219 % apart (§21.2.2.75 gapWidth) overlapping −27 % (§21.2.2.131
///   overlap), clustered 2-D bars 182 % apart; stacked groups keep 150 % and a full overlap.
///
/// Region maps keep the defaults of their own options.
pub fn insert_look(chart: &mut Chart, placeholder: Option<&str>) {
    let Some(first) = chart.plots.first() else {
        return;
    };
    let kind = first.kind.clone();
    if kind == ChartKind::RegionMap {
        return;
    }
    let series: Vec<&ChartSeries> = chart.plots.iter().flat_map(|p| &p.series).collect();
    let one_name = match series.as_slice() {
        [s] => s.name.clone().filter(|n| !n.trim().is_empty()),
        _ => None,
    };
    chart.title = one_name.or_else(|| placeholder.map(str::to_owned).filter(|t| !t.is_empty()));
    chart.legend = match kind {
        ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie => Some("b".into()),
        ChartKind::Treemap | ChartKind::Waterfall => Some("t".into()),
        _ if series.len() > 1 => Some("b".into()),
        _ => None,
    };
    let labels = new_labels(&kind);
    if labels.is_some() {
        chart.format.data_labels = labels;
    }
    // New bubbles are a quarter clear.
    let bubbles = chart
        .plots
        .iter_mut()
        .filter(|p| p.kind == ChartKind::Bubble);
    for (i, s) in bubbles.flat_map(|p| &mut p.series).enumerate() {
        let clear = vec![("alpha".to_owned(), 75_000)];
        let accent = format!("accent{}", i % 6 + 1);
        s.fill.get_or_insert(ChartColor::SchemeMod(accent, clear));
    }
    // The closing price of a stock chart without up and down bars is a 3 pt dot, 5 pt over columns.
    let over = chart.plots.len() > 1;
    for p in &mut chart.plots {
        if p.kind == ChartKind::Stock && !p.flag {
            if let Some(s) = p.series.last_mut() {
                s.marker = Some(Marker {
                    symbol: "dot".into(),
                    size: Some(if over { 5 } else { 3 }),
                    ..Marker::default()
                });
            }
        }
    }
    let first = &chart.plots[0];
    let clustered_2d = first.kind == ChartKind::Bar
        && !first.three_d
        && matches!(first.grouping.as_deref(), None | Some("clustered"));
    // Areas run from side to side (§21.2.2.32 crossBetween `midCat`).
    if first.kind == ChartKind::Area && !first.three_d {
        chart.axes.val.cross_mid = true;
    }
    let first = &chart.plots[0];
    if clustered_2d {
        let horizontal = first.bar_dir.as_deref() == Some("bar");
        chart.format.gap_width = Some(if horizontal { 182 } else { 219 });
        if let Some(p) = chart.plots.first_mut().filter(|_| !horizontal) {
            p.overlap = Some(-27);
        }
    }
    chart.dirty = true;
}

/// The formatting of a chart new on a sheet, measured on the reference app: series in the accents of
/// the theme, 9 pt grey text under a 14 pt title, light grey lines without tick marks and a light
/// grey frame on the background colour; lines 2.25 pt, slices parted by a line of the background.
pub fn sheet_look(chart: &mut Chart) {
    use bo_model::sheet::ChartColor;
    let Some(kind) = chart.plots.first().map(|p| p.kind.clone()) else {
        return;
    };
    if kind == ChartKind::RegionMap {
        return;
    }
    // §20.1.2.3.20 lumMod, §20.1.2.3.21 lumOff.
    let grey = |part: i32| {
        let rest = ("lumOff".to_owned(), (100 - part) * 1_000);
        let mods = vec![("lumMod".to_owned(), part * 1_000), rest];
        Some(ChartColor::SchemeMod("tx1".into(), mods))
    };
    let f = &mut chart.format;
    f.palette = (1..=6)
        .map(|n| ChartColor::Scheme(format!("accent{n}")))
        .collect();
    f.text_color = grey(65);
    f.font_size = Some(900);
    f.title_size = Some(1_400);
    f.grid_color = grey(15);
    f.axis_line = grey(15);
    f.chart_fill = Some(ChartColor::Scheme("bg1".into()));
    f.chart_line = grey(15);
    match kind {
        ChartKind::Line | ChartKind::Radar => f.line_w = Some(28_575),
        ChartKind::Scatter => f.line_w = Some(19_050),
        ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie => {
            f.outline = Some(ChartColor::Scheme("bg1".into()));
            f.outline_w = 19_050;
        }
        _ => {}
    }
    for axis in [&mut chart.axes.cat, &mut chart.axes.val] {
        axis.major_tick = Some("none".into());
    }
    scatter_look(chart);
    chart.dirty = true;
}

/// A new scatter chart has gridlines both ways and darker lines (tx1 25 %) on both axes, as measured
/// on the reference app; other charts are left alone.
pub fn scatter_look(chart: &mut Chart) {
    use bo_model::sheet::ChartColor;
    if chart.plots.first().map(|p| &p.kind) != Some(&ChartKind::Scatter) {
        return;
    }
    // §20.1.2.3.20 lumMod, §20.1.2.3.21 lumOff.
    chart.format.axis_line = Some(ChartColor::SchemeMod(
        "tx1".into(),
        vec![("lumMod".into(), 25_000), ("lumOff".into(), 75_000)],
    ));
    chart.format.cat_grid = true;
}

/// Gives a region map without map options its defaults for its data (CORE-CHART-006): the area level
/// from the location names (countries, else provinces), a map of categories when the values are
/// texts, labels where they fit. Other charts are left alone.
pub fn init_map(wb: &Workbook, sheet: usize, chart: &mut Chart) {
    if chart.map.is_some() || chart.plots.first().map(|p| &p.kind) != Some(&ChartKind::RegionMap) {
        return;
    }
    let mut opts = bo_model::sheet::MapOptions {
        labels: Some("bestFitOnly".into()),
        culture_language: "vi-VN".into(),
        culture_region: "VN".into(),
        // The bundled boundaries' source (public domain).
        attribution: "Natural Earth".into(),
        ..Default::default()
    };
    if let Some(s) = chart.plots.first().and_then(|p| p.series.first()) {
        let (_, cats, vals) = series_data(wb, sheet, s, &Locale::EN_US);
        opts.level = Some(match crate::geo::guess_level(&cats) {
            crate::geo::MapLevel::Country => "countryRegion".into(),
            crate::geo::MapLevel::Province => "state".into(),
        });
        let texts = map::value_texts(wb, sheet, s, &opts, &Locale::EN_US);
        if vals.iter().all(Option::is_none) && texts.iter().any(|t| !t.trim().is_empty()) {
            opts.categorical = true;
            opts.text_values = texts;
        }
    }
    chart.map = Some(opts);
}

// ---------------------------------------------------------------------------
// Pivot charts (§21.2.2.142 `c:pivotSource`)
// ---------------------------------------------------------------------------

/// `c:pivotSource/c:name` of pivot `name` on sheet `sheet_name`.
pub fn pivot_source_name(sheet_name: &str, name: &str) -> String {
    format!("{}!{name}", crate::cells::quote_sheet(sheet_name))
}

/// Text of a report cell (number formats applied).
fn cell_text(wb: &Workbook, sheet: usize, row: u32, col: u32) -> String {
    wb.sheets
        .get(sheet)
        .and_then(|ws| ws.cell(row, col))
        .map(|c| format_cell(wb, c, &Locale::of_interface()).text)
        .unwrap_or_default()
}

/// The series of a pivot chart from the report of pivot `index` of `sheet`
/// (§18.10.1.73: `location`, `firstDataRow` / `firstDataCol`, `rowItems` /
/// `colItems`): categories are the innermost row items (outer captions joined
/// with " / "), one series per innermost column item and value field;
/// subtotals and grand totals are left out. Ranges are referenced when the
/// points are contiguous cells, otherwise the data are literals.
pub fn pivot_series(wb: &Workbook, sheet: usize, index: usize) -> Option<Vec<ChartSeries>> {
    let ws = wb.sheets.get(sheet)?;
    let pt = ws.pivots.get(index)?;
    let cache = wb.pivot_caches.iter().find(|c| c.cache_id == pt.cache_id)?;
    let r_fields = pt.rows.len();
    let c_fields = pt.cols.len();
    let k = pt.values.len();
    let dor = usize::from(pt.data_on_rows && k > 1);
    let top = pt.location.first.row + pt.first_data_row;
    let left = pt.location.first.col + pt.first_data_col;
    let values = crate::pivot::drill::values_level_of(pt);
    let label_col = |l: usize| {
        if pt.layout == bo_model::sheet::PivotLayout::Compact {
            pt.location.first.col
        } else {
            // The value names have a column of their own.
            let names = usize::from(values.is_some_and(|p| l >= p));
            pt.location.first.col + (l + names) as u32
        }
    };
    // Categories: (sheet row, caption, value index) of the innermost lines.
    let mut cur: Vec<String> = vec![String::new(); r_fields];
    let mut cats: Vec<(u32, String, usize)> = Vec::new();
    // Lines with nothing below them: innermost items and collapsed ones.
    let axis_paths = crate::pivot::drill::paths(&pt.row_items);
    let (row_paths, row_values): (Vec<_>, Vec<_>) = axis_paths
        .iter()
        .map(|p| crate::pivot::drill::split_values(p, values))
        .unzip();
    let plain = |i: usize| pt.row_items.get(i).is_some_and(|x| x.kind.is_empty());
    let own = |i: usize| crate::pivot::drill::depth(&row_paths[i], r_fields);
    for (i, it) in pt.row_items.iter().enumerate() {
        let row = top + i as u32;
        let depth = own(i);
        if it.kind.is_empty() {
            if pt.layout == bo_model::sheet::PivotLayout::Compact {
                // Not on the line of a value name.
                if values.is_none_or(|p| axis_paths[i].len() != p + 1) && depth > 0 {
                    let t = cell_text(wb, sheet, row, label_col(0));
                    if !t.is_empty() {
                        cur[depth - 1] = t;
                    }
                }
            } else {
                for (l, slot) in cur.iter_mut().enumerate().take(depth) {
                    let t = cell_text(wb, sheet, row, label_col(l));
                    if !t.is_empty() {
                        *slot = t;
                    }
                }
            }
        }
        let full = axis_paths[i].len() == r_fields + dor;
        // A collapsed item without value lines of its own: no line below it goes deeper.
        let closed = dor == usize::from(row_values[i].is_some())
            && depth > 0
            && depth < r_fields
            && !(plain(i + 1) && own(i + 1) > depth);
        let leaf = it.kind.is_empty() && (full || closed);
        if leaf {
            let caption = if r_fields == 0 {
                String::new()
            } else {
                cur[..depth].join(" / ")
            };
            let vi = row_values[i].unwrap_or(0) as usize;
            cats.push((row, caption, vi));
        }
    }
    let field_caption = |f: u32, x: u32| -> String {
        cache
            .fields
            .get(f as usize)
            .and_then(|fl| crate::pivot::axis_items(fl).get(x as usize))
            .map(crate::pivot::value_text)
            .unwrap_or_default()
    };
    let value_names: Vec<String> = pt
        .values
        .iter()
        .map(|d| crate::pivot::value_name(cache, d))
        .collect();
    // Columns: (sheet col, caption, value index) of the innermost entries.
    let mut cols: Vec<(u32, String, usize)> = Vec::new();
    for (j, it) in pt.col_items.iter().enumerate() {
        if !it.kind.is_empty() {
            continue;
        }
        let col = left + j as u32;
        let mut parts: Vec<String> = it
            .items
            .iter()
            .take(c_fields)
            .take_while(|x| **x != crate::pivot::drill::NO_ITEM)
            .enumerate()
            .map(|(l, x)| field_caption(pt.cols[l], *x))
            .collect();
        let vi = if dor == 0 && k > 1 {
            it.items.get(c_fields).copied().unwrap_or(0) as usize
        } else {
            0
        };
        if dor == 0 && (k > 1 || c_fields == 0) {
            parts.push(value_names.get(vi).cloned().unwrap_or_default());
        }
        cols.push((col, parts.join(" - "), vi));
    }
    let contiguous = |rows: &[u32]| rows.windows(2).all(|w| w[1] == w[0] + 1);
    let name = &ws.name;
    let mut out = Vec::new();
    let value_sets: Vec<usize> = if dor == 1 { (0..k).collect() } else { vec![0] };
    for (col, caption, _) in &cols {
        for &vi in &value_sets {
            let points: Vec<&(u32, String, usize)> = cats
                .iter()
                .filter(|(_, _, v)| dor == 0 || *v == vi)
                .collect();
            if points.is_empty() {
                continue;
            }
            let rows: Vec<u32> = points.iter().map(|p| p.0).collect();
            let joined = contiguous(&rows) && r_fields <= 1;
            let range = |c: u32| {
                CellRange::new(
                    CellRef::new(rows[0], c),
                    CellRef::new(rows[rows.len() - 1], c),
                )
            };
            let values: Vec<Option<f64>> = rows
                .iter()
                .map(|r| match ws.cell(*r, *col).map(|c| &c.value) {
                    Some(CellValue::Number(n)) => Some(*n),
                    _ => None,
                })
                .collect();
            let mut series_name = caption.clone();
            if dor == 1 {
                let v = value_names.get(vi).cloned().unwrap_or_default();
                series_name = if c_fields == 0 {
                    v
                } else {
                    format!("{caption} - {v}")
                };
            }
            out.push(ChartSeries {
                name: Some(series_name),
                name_ref: None,
                cat_ref: (joined && r_fields == 1).then(|| abs_ref(name, range(label_col(0)))),
                val_ref: joined.then(|| abs_ref(name, range(*col))),
                categories: points.iter().map(|p| p.1.clone()).collect(),
                values,
                ..ChartSeries::default()
            });
        }
    }
    Some(out)
}

/// Re-point every chart plotting pivot `name` of sheet `sheet` at its current
/// report (after a refresh, filter or layout change). Charts read from a file
/// get their chart part regenerated.
pub fn sync_pivot_charts(wb: &mut Workbook, sheet: usize) {
    let Some(ws) = wb.sheets.get(sheet) else {
        return;
    };
    let sheet_name = ws.name.to_lowercase();
    let names: Vec<(usize, String)> = ws
        .pivots
        .iter()
        .enumerate()
        .map(|(i, p)| (i, p.name.to_lowercase()))
        .collect();
    for si in 0..wb.sheets.len() {
        for ci in 0..wb.sheets[si].charts.len() {
            let Some((s, n)) = wb.sheets[si].charts[ci].pivot_ref() else {
                continue;
            };
            if s.to_lowercase() != sheet_name {
                continue;
            }
            let Some((pi, _)) = names.iter().find(|(_, x)| *x == n.to_lowercase()) else {
                continue;
            };
            let Some(series) = pivot_series(wb, sheet, *pi) else {
                continue;
            };
            let chart = &mut wb.sheets[si].charts[ci];
            let kept: Vec<ChartPlot> = chart.plots.clone();
            // One plot (or the first two of a combo) keep their type.
            let mut plots = if kept.is_empty() {
                vec![plot_for("column")]
            } else {
                kept
            };
            for p in &mut plots {
                p.series.clear();
            }
            if plots.len() > 1 {
                let mut it = series.into_iter();
                plots[0].series.extend(it.next());
                plots[1].series.extend(it);
                plots.truncate(2);
            } else {
                plots[0].series = series;
            }
            chart.plots = plots;
            chart.dirty = true;
        }
    }
}

/// A new pivot chart plotting pivot `index` of `sheet` (`kind` as for
/// [`new_chart`]), placed to the right of the report.
pub fn new_pivot_chart(wb: &Workbook, sheet: usize, index: usize, kind: &str) -> Option<Chart> {
    let ws = wb.sheets.get(sheet)?;
    let pt = ws.pivots.get(index)?;
    let area = crate::pivot::occupied(pt);
    let mut chart = Chart {
        from: CellRef::new(area.first.row, area.last.col + 2),
        to: Some(CellRef::new(area.first.row + 15, area.last.col + 10)),
        plots: vec![plot_for(if kind == "combo" { "column" } else { kind })],
        legend: Some("r".into()),
        dirty: true,
        pivot_source: Some(pivot_source_name(&ws.name, &pt.name)),
        ..Chart::default()
    };
    if kind == "combo" {
        let mut bars = plot_for("column");
        let lines = plot_for("line");
        bars.series.clear();
        chart.plots = vec![bars, lines];
    }
    chart.plots[0].series = pivot_series(wb, sheet, index)?;
    if kind == "combo" {
        let series: Vec<ChartSeries> = chart
            .plots
            .iter_mut()
            .flat_map(|p| p.series.drain(..))
            .collect();
        let mut it = series.into_iter();
        chart.plots[0].series.extend(it.next());
        chart.plots[1].series.extend(it);
    }
    Some(chart)
}

/// Cells covered by a one-cell or absolute anchor (§20.5.2.24 / §20.5.2.1): `from` / `to` with
/// their offsets from `pos` / `ext`.
pub fn resolve_anchor(chart: &mut Chart, g: &crate::geometry::SheetGeometry) {
    use bo_model::sheet::ChartAnchor;
    if chart.anchor == ChartAnchor::TwoCell {
        return;
    }
    let sized = chart.ext.is_some();
    let (from, to) = crate::shapes::markers_of(g, crate::shapes::chart_box(chart, g));
    if chart.anchor == ChartAnchor::Absolute && chart.pos.is_some() {
        (chart.from, chart.from_off) = from;
    }
    if sized {
        (chart.to, chart.to_off) = (Some(to.0), to.1);
    }
}

/// The pivot table a chart plots: `(sheet, index)`.
pub fn chart_pivot(wb: &Workbook, chart: &Chart) -> Option<(usize, usize)> {
    let (s, n) = chart.pivot_ref()?;
    let si = wb
        .sheets
        .iter()
        .position(|w| w.name.to_lowercase() == s.to_lowercase())?;
    let pi = wb.sheets[si]
        .pivots
        .iter()
        .position(|p| p.name.to_lowercase() == n.to_lowercase())?;
    Some((si, pi))
}

/// The cached numbers and labels of a chart on `sheet`, from its cells.
pub fn refresh_one(wb: &Workbook, sheet: usize, chart: &mut Chart) {
    for p in &mut chart.plots {
        let hierarchical = matches!(p.kind, ChartKind::Treemap | ChartKind::Sunburst);
        for s in &mut p.series {
            let (name, cats, mut vals) = series_data(wb, sheet, s, &Locale::EN_US);
            text_as_zero(wb, sheet, s, &p.kind, &mut vals);
            s.name = name;
            s.values = vals;
            // A category range of several columns holds the levels (outer column first).
            let levels = live_levels(wb, sheet, s, &Locale::EN_US);
            match levels {
                Some(l) if hierarchical => {
                    s.categories = l.first().cloned().unwrap_or_default();
                    s.levels = l;
                }
                _ => s.categories = cats,
            }
        }
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64, c: Rgba) -> Command {
    Command::FillRect {
        x: x as f32,
        y: y as f32,
        w: w.max(0.0) as f32,
        h: h.max(0.0) as f32,
        color: c,
    }
}

fn polyline(pts: &[(f64, f64)], c: Rgba, width: f64) -> Command {
    Command::Path {
        segs: pts
            .iter()
            .enumerate()
            .map(|(i, (x, y))| {
                if i == 0 {
                    PathSeg::M(*x as f32, *y as f32)
                } else {
                    PathSeg::L(*x as f32, *y as f32)
                }
            })
            .collect(),
        fill: None,
        stroke: Some(Stroke {
            width: width as f32,
            color: c,
            dash: vec![],
            cap: "round".into(),
            join: "round".into(),
        }),
    }
}

fn hline(x1: f64, x2: f64, y: f64, c: Rgba, w: f64) -> Command {
    Command::Line {
        x1: x1 as f32,
        y1: y as f32,
        x2: x2 as f32,
        y2: y as f32,
        width: w as f32,
        color: c,
        dash: None,
    }
}

fn vline(x: f64, y1: f64, y2: f64, c: Rgba, w: f64) -> Command {
    Command::Line {
        x1: x as f32,
        y1: y1 as f32,
        x2: x as f32,
        y2: y2 as f32,
        width: w as f32,
        color: c,
        dash: None,
    }
}

/// Automatic scale of a value axis over the data range `lo`..`hi`: a "nice" major unit for about
/// five steps ([`nice_step`]) and the bounds rounded out to whole units; a fixed `min` / `max`
/// (§21.2.2.111 min / §21.2.2.106 max) is kept.
fn auto_scale(lo: f64, hi: f64, min: Option<f64>, max: Option<f64>) -> (f64, f64, f64) {
    if !(lo.is_finite() && hi.is_finite()) || hi <= lo {
        let step = nice_step(hi - lo, 5.0);
        return (
            min.unwrap_or((lo / step).floor() * step),
            max.unwrap_or((hi / step).ceil() * step),
            step,
        );
    }
    // The desktop spreadsheet's automatic scale, measured on its axes through its object model
    // (5/7/4 → 0..8 by 1, 0..47 → 0..50 by 5, 0..95 → 0..100 by 10, 0..100 → 0..120 by 20,
    // 100..105 → 97..106 by 1, 19..23 → 0..25 by 5, -5..10 → -6..12 by 2, 1000..1300 →
    // 0..1400 by 200): zero is included when the data's spread is more than a sixth of its
    // largest magnitude; an end beyond zero is padded by 5 % of the span, an end that does
    // not reach zero by half the span; the major unit is 0.2 / 0.5 / 1 × 10ⁿ by the leading
    // digits of the padded span (< 2 → 0.2, < 5 → 0.5, else 1).
    let (mut a, mut b) = (lo, hi);
    if a > 0.0 && (b - a) / b > 1.0 / 6.0 {
        a = 0.0;
    }
    if b < 0.0 && (b - a) / -a > 1.0 / 6.0 {
        b = 0.0;
    }
    let span = b - a;
    let pa = match (min, a) {
        (None, a) if a < 0.0 && b > 0.0 => a - 0.05 * span,
        (None, a) if a < 0.0 => a - 0.05 * span,
        (None, a) if a > 0.0 => a - 0.5 * span,
        _ => a,
    };
    let pb = match (max, b) {
        (None, b) if b > 0.0 => b + 0.05 * span,
        (None, b) if b < 0.0 => b + 0.5 * span,
        _ => b,
    };
    let (pa, pb) = (min.unwrap_or(pa), max.unwrap_or(pb));
    let step = excel_unit(pb - pa);
    (
        min.unwrap_or((pa / step).floor() * step),
        max.unwrap_or((pb / step).ceil() * step),
        step,
    )
}

/// Major unit of the automatic scale for a padded `span` (see [`auto_scale`]).
fn excel_unit(span: f64) -> f64 {
    if span <= 0.0 || !span.is_finite() {
        return 1.0;
    }
    let p = span.log10();
    let mag = 10f64.powf(p.floor());
    let lead = span / mag;
    let k = if lead < 2.0 {
        0.2
    } else if lead < 5.0 {
        0.5
    } else {
        1.0
    };
    k * mag
}

/// "Nice" axis step (1, 2, 5 × 10ⁿ).
fn nice_step(range: f64, ticks: f64) -> f64 {
    if range <= 0.0 || !range.is_finite() {
        return 1.0;
    }
    let raw = range / ticks;
    let mag = 10f64.powf(raw.log10().floor());
    let norm = raw / mag;
    let k = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    k * mag
}

/// A number without a format of its own as the axis, the labels and the data table say it: as a cell of
/// the format General does (measured: 5.005, 9.333333333, 4.5E+43), small round ones in full
/// (0.000005).
fn fmt_num(v: f64, locale: &Locale) -> String {
    let whole = (v * 1e9).round();
    if v.abs() < 1e-4 && whole != 0.0 && (v * 1e9 - whole).abs() < 1e-6 {
        let s = format!("{:.9}", whole / 1e9);
        return s
            .trim_end_matches('0')
            .replace('.', &locale.decimal.to_string());
    }
    crate::numfmt::format_general(v, locale)
}

/// `v` with at most two decimals (shares, bins).
fn short_num(v: f64, locale: &Locale) -> String {
    if v.abs() >= 1e11 {
        return crate::numfmt::format_general(v, locale);
    }
    let s = if (v - v.round()).abs() < 1e-9 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    if locale.decimal == ',' {
        s.replace('.', ",")
    } else {
        s
    }
}

/// The categories as the chart shows them: numbers of the file in the format of their cells where the
/// axis is linked to it (§21.2.2.71 formatCode; dates, on a slide or in a document). Around a radar
/// chart, whose rim is no drawn axis, in the axis' own format as well.
fn shown_categories(
    mut cats: Vec<String>,
    chart: &Chart,
    kind: &ChartKind,
    locale: &Locale,
) -> Vec<String> {
    let axis = &chart.axes.cat;
    let own = axis.num_fmt.as_deref().filter(|f| !f.is_empty());
    let code = match kind {
        ChartKind::Scatter | ChartKind::Bubble => None,
        ChartKind::Radar => own.or(axis.source_fmt.as_deref()),
        _ if own.is_some() => None,
        _ => axis.source_fmt.as_deref(),
    };
    if let Some(code) = code {
        for c in &mut cats {
            if let Ok(v) = c.trim().parse::<f64>() {
                *c = elements::fmt_code(v, Some(code), locale);
            }
        }
    }
    cats
}

/// The places of a date axis (§21.2.2.39 dateAx) with the dates of its first series, named as its cells
/// or the axis are formatted.
fn date_places(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    locale: &Locale,
) -> Option<date_axis::Dates> {
    let axes = &chart.axes;
    let s = chart
        .plots
        .iter()
        .flat_map(|p| &p.series)
        .next()
        .filter(|_| axes.date)?;
    let range = s.cat_ref.as_deref().and_then(|f| resolve_ref(wb, sheet, f));
    let (serials, cell) = match range {
        Some((si, r)) => (
            range_numbers(wb, sheet, s.cat_ref.as_deref())?,
            range_cells(wb, si, r).first().copied().flatten(),
        ),
        None => (
            s.categories.iter().map(|c| c.trim().parse().ok()).collect(),
            None,
        ),
    };
    let full = |f: &&str| !f.is_empty();
    let code = axes.cat.num_fmt.as_deref().filter(full);
    let code = code.or(axes.cat.source_fmt.as_deref().filter(full));
    let base = axes.cat.base_unit.as_deref();
    date_axis::Dates::new(&serials, base, wb.date1904, &mut |v| {
        if let Some(code) = code {
            return elements::fmt_code(v, Some(code), locale);
        }
        if let Some(cell) = cell {
            let mut cell = cell.clone();
            cell.value = CellValue::Number(v);
            return format_cell(wb, &cell, locale).text;
        }
        crate::numfmt::serial_to_datetime(v, wb.date1904, 0).map_or_else(
            String::new,
            |d| match base {
                Some("months") => format!("{:02}/{}", d.month, d.year),
                Some("years") => d.year.to_string(),
                _ => format!("{:02}/{:02}/{}", d.day, d.month, d.year),
            },
        )
    })
}

/// Data of one plotted series.
#[derive(Clone)]
struct Ser {
    name: String,
    cats: Vec<String>,
    vals: Vec<Option<f64>>,
    /// The values of the cells where `vals` are shares of 100 % stacked groups ([`settled`]).
    raw: Vec<Option<f64>>,
    /// The ends of the points of a stacked group on its axis ([`settled`]).
    tops: Vec<Option<f64>>,
    color: Rgba,
    /// Colour of each point (pies, varied colours, `c:dPt`).
    pts: Vec<Rgba>,
    /// In a chart whose only series varies its colours (§21.2.2.227), not a pie: the automatic
    /// colour of each point. A line of its own colour keeps these for its markers.
    marks: Vec<Rgba>,
    /// The colours the file gives single points.
    own: HashMap<usize, Rgba>,
    /// Bubble sizes.
    sizes: Vec<Option<f64>>,
    /// Pie explosion (percent of the radius).
    explosion: u32,
    /// Hierarchical labels (innermost level first).
    levels: Vec<Vec<String>>,
    /// Waterfall totals.
    subtotals: Vec<usize>,
    /// Trend lines (§21.2.2.211).
    trendlines: Vec<bo_model::sheet::Trendline>,
    /// Error bars (§21.2.2.58).
    err_bars: Vec<bo_model::sheet::ErrorBars>,
    /// Places along the X axis (XY charts only).
    xs: Vec<f64>,
    /// Points left out of the drawing (a slide show building the chart element by element);
    /// empty = none.
    hidden: Vec<bool>,
    /// Line, marker and data label options of the series.
    opts: elements::SerOpts,
}

impl Ser {
    /// The colour of point `i` where the points vary, else of the series.
    fn point(&self, i: usize) -> Rgba {
        let varied = self.pts.get(i).filter(|_| !self.marks.is_empty());
        varied.copied().unwrap_or(self.color)
    }

    /// The value of point `i` as its label says it.
    fn said(&self, i: usize) -> f64 {
        let v = if self.raw.is_empty() {
            &self.vals
        } else {
            &self.raw
        };
        v.get(i).copied().flatten().unwrap_or(0.0)
    }

    /// The colour the file gives all of the points `ix`.
    fn own(&self, ix: &[usize]) -> Option<Rgba> {
        let first = self.own.get(ix.first()?)?;
        ix.iter()
            .all(|i| self.own.get(i) == Some(first))
            .then_some(*first)
    }

    /// The colour of the marker of point `i`.
    fn mark(&self, i: usize) -> Rgba {
        self.marks.get(i).copied().unwrap_or(self.color)
    }

    /// Point `i` is drawn.
    fn shown(&self, i: usize) -> bool {
        !self.hidden.get(i).copied().unwrap_or(false)
    }

    /// How far the markers of the points reach (half their size, measured 2.5 pt also on lines without).
    fn reach(&self, look: &Look) -> f64 {
        match &self.opts.marker {
            // As far as the marker it could have.
            Some(m) if m.symbol == "none" => 2.5,
            Some(m) => f64::from(m.size.unwrap_or(5).clamp(2, 72)) / 2.0,
            None if look.markers => (look.line_w * 1.6).clamp(2.0, 5.0),
            None => 2.5,
        }
    }

    /// Some points are left out.
    fn masked(&self) -> bool {
        self.hidden.iter().any(|h| *h)
    }
}

/// Which data points of a chart are drawn: `(series, point)` → shown, the series counted across
/// all plot groups in order (a slide show building the chart by series, category or element).
pub type PointMask<'a> = dyn Fn(usize, usize) -> bool + 'a;

/// Whether [`draw_chart_masked`] can leave points out of `chart`: 2-D bar, column, line, area,
/// scatter, bubble, pie and doughnut charts.
#[must_use]
pub fn maskable(chart: &Chart) -> bool {
    !chart.plots.is_empty()
        && chart.plots.iter().all(|p| {
            !p.three_d
                && matches!(
                    p.kind,
                    ChartKind::Bar
                        | ChartKind::Line
                        | ChartKind::Area
                        | ChartKind::Scatter
                        | ChartKind::Bubble
                        | ChartKind::Pie
                        | ChartKind::Doughnut
                )
        })
}

/// Resolves chart colours: a colour of the file (`Some`) or the default colour of series / point `i`
/// (`None`). Hosts with a theme resolve `ChartColor::Scheme` through it.
pub type ColorFn<'a> = dyn Fn(Option<&ChartColor>, usize) -> Rgba + 'a;

/// BlueSheet's colours: sRGB as is, theme accents `accentN` and the defaults from [`PALETTE`].
pub fn default_color(c: Option<&ChartColor>, i: usize) -> Rgba {
    // A theme colour with transforms (lumMod / lumOff greys): its base, then the transforms.
    if let Some(ChartColor::SchemeMod(name, mods)) = c {
        // Tints and shades of the text colour start from black.
        let Rgba(r, g, b, a) = if matches!(name.as_str(), "tx1" | "dk1") {
            Rgba(0, 0, 0, 255)
        } else {
            default_color(Some(&ChartColor::Scheme(name.clone())), i)
        };
        let v = bo_model::sheet::apply_color_mods(
            (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b),
            mods,
        );
        return Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, a);
    }
    match c {
        Some(ChartColor::Rgb(v)) => Rgba((v >> 16) as u8, (v >> 8) as u8, *v as u8, 255),
        Some(ChartColor::Scheme(name)) => match name
            .strip_prefix("accent")
            .and_then(|n| n.parse::<usize>().ok())
        {
            Some(n) if n >= 1 => PALETTE[(n - 1) % PALETTE.len()],
            _ if matches!(name.as_str(), "bg1" | "lt1") => Rgba(255, 255, 255, 255),
            _ => TEXT,
        },
        // Handled above.
        Some(ChartColor::SchemeMod(..)) => TEXT,
        None => PALETTE[i % PALETTE.len()],
    }
}

/// The accents of a workbook without a theme part, as the reference spreadsheet draws them (read off
/// its exports of waterfall, treemap and sunburst charts).
const DEFAULT_ACCENTS: [u32; 6] = [
    0x0044_72C4,
    0x00ED_7D31,
    0x00A5_A5A5,
    0x00FF_C000,
    0x005B_9BD5,
    0x0070_AD47,
];

/// The colours of a chart on a sheet of `wb`: those of its theme (§20.1.6.2 clrScheme), also for
/// series without a colour, else [`default_color`].
pub fn book_color(wb: &Workbook) -> impl Fn(Option<&ChartColor>, usize) -> Rgba {
    let theme: Option<Vec<u32>> = wb.theme.as_ref().and_then(|t| {
        let hex = |c: &String| u32::from_str_radix(c.trim(), 16).ok();
        t.colors.iter().take(10).map(hex).collect()
    });
    let theme = theme.filter(|t| t.len() == 10);
    move |c, i| {
        let Some(theme) = &theme else {
            return default_color(c, i);
        };
        let named = |name: &str| match name {
            "tx1" | "dk1" => Some(theme[0]),
            "bg1" | "lt1" => Some(theme[1]),
            "tx2" | "dk2" => Some(theme[2]),
            "bg2" | "lt2" => Some(theme[3]),
            _ => {
                let n = name.strip_prefix("accent")?.parse::<usize>().ok()?;
                theme[4..].get(n.checked_sub(1)?).copied()
            }
        };
        let v = match c {
            None => Some(theme[4 + i % 6]),
            Some(ChartColor::Rgb(_)) => None,
            Some(ChartColor::Scheme(name)) => named(name),
            Some(ChartColor::SchemeMod(name, mods)) => {
                named(name).map(|v| bo_model::sheet::apply_color_mods(v, mods))
            }
        };
        v.map_or_else(
            || default_color(c, i),
            |v| Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255),
        )
    }
}

/// Default text of an automatic chart title with several series (§21.2.2.210 title without
/// text), as the reference draws it with an en-US interface.
pub const AUTO_TITLE: &str = "Chart Title";

/// The title a chart shows: its own text, else for an automatic title the name of its only
/// series, else [`AUTO_TITLE`] (r13-23: three series, "Chart Title" in the reference).
pub fn shown_title(chart: &Chart) -> Option<String> {
    if let Some(t) = chart.title.as_deref().filter(|t| !t.is_empty()) {
        return Some(t.to_owned());
    }
    if !chart.auto_title {
        return None;
    }
    let series: Vec<&ChartSeries> = chart.plots.iter().flat_map(|p| &p.series).collect();
    Some(match series.as_slice() {
        [s] => s
            .name
            .clone()
            // Extended charts are not named after an only series (measured).
            .filter(|n| !n.trim().is_empty() && !chart.plots.iter().any(|p| p.kind.is_ex()))
            .unwrap_or_else(|| AUTO_TITLE.to_owned()),
        _ => AUTO_TITLE.to_owned(),
    })
}

/// Is `text`, drawn at `size` points, a bold title of the chart or of an axis? The same words in a
/// legend or beside an axis have another size or are not centred.
pub fn is_bold_title(chart: &Chart, text: &str, align: Align, size: f64) -> bool {
    let main = chart.format.title_bold;
    is_title(chart, text, align, size, main, |o| o.title_bold)
}

/// Is `text`, drawn at `size` points, a title of plain text ([`ChartFormat::title_plain`]), which is
/// set in [`PLAIN_FACE`]?
///
/// [`ChartFormat::title_plain`]: bo_model::chart_style::ChartFormat::title_plain
pub fn is_plain_title(chart: &Chart, text: &str, align: Align, size: f64) -> bool {
    let main = plain_title(chart);
    is_title(chart, text, align, size, main, |o| {
        plain_axis_title(chart, o)
    })
}

/// Is the chart's title one of plain text? The names an application gives it are not.
fn plain_title(chart: &Chart) -> bool {
    let f = &chart.format;
    chart.title.is_some()
        && !chart.plots.iter().any(|p| p.kind.is_ex())
        && f.title_plain.unwrap_or(!f.has_text_look())
}

/// The same for the title of the axis `o`.
fn plain_axis_title(chart: &Chart, o: &bo_model::sheet::AxisOptions) -> bool {
    o.title_plain.unwrap_or(!chart.format.has_text_look())
}

/// Is text of `size` points in this chart set with pair kerning (§21.1.2.3.9 rPr@kern)? From 12 pt up,
/// the same in the spreadsheet, the presentations and the documents of the reference suite (measured
/// at 10, 12, 14 and 18 pt); never in extended charts.
pub fn is_kerned(chart: &Chart, size: f64) -> bool {
    size > 11.99 && !chart.plots.iter().any(|p| p.kind.is_ex())
}

/// The typeface of titles of plain text.
pub const PLAIN_FACE: &str = "Arial";

/// Is `text` the chart's title, looked for if `main`, or that of an axis `of` picks?
fn is_title(
    chart: &Chart,
    text: &str,
    align: Align,
    size: f64,
    main: bool,
    of: impl Fn(&bo_model::sheet::AxisOptions) -> bool,
) -> bool {
    if !matches!(align, Align::Center) {
        return false;
    }
    let sized = |s: u32| (size - (f64::from(s) / 100.0).clamp(5.0, 48.0)).abs() < 0.01;
    let f = &chart.format;
    if main && f.title_size.is_none_or(sized) && shown_title(chart).is_some_and(|t| t == text) {
        return true;
    }
    let (under, beside) = if lies(chart) {
        (&chart.axes.val, &chart.axes.cat)
    } else {
        (&chart.axes.cat, &chart.axes.val)
    };
    let val2 = &chart.axes.val2;
    [
        (chart.x_title.as_deref(), under),
        (chart.y_title.as_deref(), beside),
        (val2.title.as_deref(), val2),
    ]
    .iter()
    .any(|(t, o)| of(o) && *t == Some(text) && sized(o.title_size.unwrap_or(1_800)))
}

/// Is a plot drawn as a pie (one series, a wedge per point)?
fn pie_like(k: &ChartKind) -> bool {
    matches!(k, ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie)
}

/// Draws `chart` into a `w × h` box at the origin (points) with BlueSheet's colours.
#[allow(clippy::too_many_arguments)]
pub fn draw_chart(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    w: f64,
    h: f64,
    locale: &Locale,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let mut label =
        |t: &str, r: [f64; 4], a: Align, size: f64, c: Rgba, _: Pen, out: &mut Vec<Command>| {
            label(t, r, a, size, c, out);
        };
    draw_chart_pen(wb, sheet, chart, w, h, locale, &mut label, out);
}

/// [`draw_chart`] for a host that sets letters as told.
#[allow(clippy::too_many_arguments)]
pub fn draw_chart_pen(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    w: f64,
    h: f64,
    locale: &Locale,
    label: &mut PenFn<'_>,
    out: &mut Vec<Command>,
) {
    // What a file leaves to the application has the colours of its default theme where the workbook
    // has none; charts made here are written with the colours they are drawn in, but for the
    // extended ones.
    let plain = wb.theme.is_none()
        && (chart.format.auto_series || chart.plots.first().is_some_and(|p| p.kind.is_ex()));
    let book = book_color(wb);
    let rgb = |v: u32| Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255);
    // An accent named by the file is one of that default theme too.
    let accent = |name: &str| {
        let v = match name {
            "tx2" | "dk2" => Some(0x0044_546A),
            "bg2" | "lt2" => Some(0x00E7_E6E6),
            _ => {
                let n = name.strip_prefix("accent")?.parse::<usize>().ok()?;
                DEFAULT_ACCENTS.get(n.checked_sub(1)?).copied()
            }
        };
        v.filter(|_| wb.theme.is_none())
    };
    let color = |c: Option<&ChartColor>, i: usize| {
        let own = match c {
            None => plain.then(|| DEFAULT_ACCENTS[i % DEFAULT_ACCENTS.len()]),
            Some(ChartColor::Scheme(name)) => accent(name),
            Some(ChartColor::SchemeMod(name, mods)) => {
                accent(name).map(|v| bo_model::sheet::apply_color_mods(v, mods))
            }
            Some(ChartColor::Rgb(_)) => None,
        };
        own.map_or_else(|| book(c, i), rgb)
    };
    let place = Place::Sheet;
    draw_chart_styled(
        wb, sheet, chart, w, h, locale, &color, place, None, label, out,
    );
}

/// Draws `chart` into a `w × h` box at the origin (points), colours resolved by `color`; `framed`
/// paints the white chart area with its border (sheets), otherwise the chart sits on its page (slides,
/// documents). The chart's formatting (CORE-CHART-007: palette, series treatment, areas, gridlines,
/// text colour, data labels) is applied.
#[allow(clippy::too_many_arguments)]
pub fn draw_chart_with(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    w: f64,
    h: f64,
    locale: &Locale,
    color: &ColorFn<'_>,
    framed: bool,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let place = if framed { Place::Sheet } else { Place::Slide };
    draw_chart_masked(
        wb, sheet, chart, w, h, locale, color, place, None, label, out,
    );
}

/// Is `chart` one of those the margins of [`classic_legend`] are measured on: columns, lines and
/// areas over names, with nothing else beside them? The others are laid out as on a slide, also
/// where they have no formatting (measured on 78 workbooks of the corpus).
fn upright(chart: &Chart) -> bool {
    let titled = [&chart.x_title, &chart.y_title]
        .iter()
        .any(|t| t.as_deref().is_some_and(|t| !t.is_empty()));
    let shown = |o: &bo_model::sheet::AxisOptions| {
        !o.deleted && o.label_pos.as_deref().is_none_or(|p| p == "nextTo")
    };
    !titled
        && !chart.axes.data_table
        && shown(&chart.axes.cat)
        && shown(&chart.axes.val)
        && chart.plots.iter().all(|p| {
            !p.three_d
                && !p.secondary
                && match p.kind {
                    ChartKind::Bar => p.bar_dir.as_deref() != Some("bar"),
                    ChartKind::Line | ChartKind::Area => true,
                    _ => false,
                }
        })
}

/// Where a chart stands: it decides the automatic look of the parts the chart says nothing about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    /// On a sheet: a frame around a white area, the margins of sheet charts.
    Sheet,
    /// In a document: the look of a sheet, laid out as on a slide once it is formatted.
    Document,
    /// On a slide: neither frame nor area.
    #[default]
    Slide,
}

/// [`draw_chart_with`] drawing only the data points `mask` keeps (with their data labels); axes,
/// gridlines, titles and the legend are drawn as always, at the same places.
#[allow(clippy::too_many_arguments)]
pub fn draw_chart_masked(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    w: f64,
    h: f64,
    locale: &Locale,
    color: &ColorFn<'_>,
    place: Place,
    mask: Option<&PointMask<'_>>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let mut label =
        |t: &str, r: [f64; 4], a: Align, size: f64, c: Rgba, _: Pen, out: &mut Vec<Command>| {
            label(t, r, a, size, c, out);
        };
    draw_chart_styled(
        wb, sheet, chart, w, h, locale, color, place, mask, &mut label, out,
    );
}

/// [`draw_chart_masked`] for a host that sets letters as told.
#[allow(clippy::too_many_arguments)]
pub fn draw_chart_styled(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    w: f64,
    h: f64,
    locale: &Locale,
    color: &ColorFn<'_>,
    place: Place,
    mask: Option<&PointMask<'_>>,
    label: &mut PenFn<'_>,
    out: &mut Vec<Command>,
) {
    let start = out.len();
    let fmt = &chart.format;
    // Series without a colour of their own take the format's palette.
    let pal = |c: Option<&ChartColor>, i: usize| -> Rgba {
        match (c, fmt.palette.len()) {
            (None, n) if n > 0 => color(Some(&fmt.palette[i % n]), i),
            _ => color(c, i),
        }
    };
    let framed = place != Place::Slide;
    let mut look = Look::new(fmt, &pal);
    look.own_axes =
        [&chart.axes.val, &chart.axes.val2].map(|o| o.color.as_ref().map(|c| pal(Some(c), 0)));
    look.own_minor =
        [&chart.axes.cat, &chart.axes.val].map(|o| o.minor_color.as_ref().map(|c| pal(Some(c), 0)));
    // Extended charts (waterfall, funnel, treemap…) keep narrow margins and their plot right under
    // the title on a page as well (measured).
    let extended = chart.plots.first().is_some_and(|p| p.kind.is_ex());
    if extended {
        let tree = chart
            .plots
            .iter()
            .any(|p| matches!(p.kind, ChartKind::Treemap | ChartKind::Sunburst));
        look.extended(fmt, (place, tree), &pal);
        look.plain = chart
            .plots
            .iter()
            .flat_map(|p| p.series.iter().map(|s| s.fill.is_some()))
            .collect();
        look.boxes = chart.plots.iter().any(|p| p.kind == ChartKind::BoxWhisker);
    } else {
        look.automatic(fmt, framed, wb.theme.as_ref().and_then(|t| t.line_w));
    }
    look.classic = framed && !extended && fmt.unformatted() && upright(chart);
    look.page = !extended && !look.classic;
    look.slide = place == Place::Slide;
    if let Some(usual) = chart.plots.first().and_then(|p| p.kind.ex_gap()) {
        look.gap = f64::from(fmt.gap_width.unwrap_or(usual).min(500)) / 100.0;
    }
    look.dates = date_places(wb, sheet, chart, locale);
    let ink = look.text;
    let style = look.ex.clone();
    let mut text = |t: &str, r: [f64; 4], a: Align, size: f64, c: Rgba, out: &mut Vec<Command>| {
        let (c, mut pen) = ex_style::look_of(style.as_deref(), c, ink);
        pen.bold |= is_bold_title(chart, t, a, size);
        label(t, r, a, size, c, pen, out);
    };
    // The commands of the title and of the legend.
    let mut spans = [(0, 0); 2];
    draw_body(
        wb, sheet, chart, w, h, locale, &pal, &look, mask, &mut spans, &mut text, out,
    );
    // overlay: a title or a legend over the plot is painted after it.
    let mut last = Vec::new();
    let over = [chart.title_overlay, chart.legend_overlay];
    for ((from, to), _) in spans.into_iter().zip(over).rev().filter(|s| s.1) {
        if from < to && to <= out.len() {
            last.splice(..0, out.drain(from..to));
        }
    }
    out.append(&mut last);
    if let Some(cmds) = out.get_mut(start..) {
        look.recolor(cmds);
    }
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn draw_body(
    wb: &Workbook,
    sheet: usize,
    chart: &Chart,
    w: f64,
    h: f64,
    locale: &Locale,
    color: &ColorFn<'_>,
    look: &Look,
    mask: Option<&PointMask<'_>>,
    spans: &mut [(usize, usize); 2],
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    look.draw_area_shadow(w, h, out);
    // §21.2.2.29 chart space spPr: the chart area's fill and border (§21.2.2.156 roundedCorners: one
    // path with round corners).
    // [`Look::automatic`] has filled in what the chart does not say.
    if look.rounded && (look.chart_fill.is_some() || look.chart_line.is_some()) {
        out.push(Command::Path {
            segs: look.area_path(w, h),
            fill: look.chart_fill.map(|color| Paint::Solid { color }),
            stroke: look.chart_line.map(|c| Stroke {
                width: look.frame_w as f32,
                color: c,
                dash: vec![],
                cap: "butt".into(),
                join: "round".into(),
            }),
        });
    } else if let Some(bg) = look.chart_fill {
        out.push(rect(0.0, 0.0, w, h, bg));
    } else if let Some(ex) = look.ex.as_ref().filter(|_| !chart.format.chart_no_fill) {
        let at = [0.0, 0.0, w, h];
        ex.area
            .draw(extended::box_path(at), at, color(None, 0), None, out);
    }
    if let Some(fc) = look.chart_line.filter(|_| !look.rounded) {
        let half = look.frame_w / 2.0;
        for c in [
            hline(0.0, w, half, fc, look.frame_w),
            hline(0.0, w, h - half, fc, look.frame_w),
            vline(half, 0.0, h, fc, look.frame_w),
            vline(w - half, 0.0, h, fc, look.frame_w),
        ] {
            out.push(c);
        }
    }
    // Text without a size is 10 pt whatever the chart's size, in all three reference applications.
    let font = look.font.unwrap_or(10.0);
    // The title's own size, else 18 pt for a text of its own and 1.2 times the chart's text for the
    // name of the only series (cal: office-22 variants).
    let title_size = look.title_font.unwrap_or(if chart.title.is_some() {
        18.0
    } else {
        font * 1.2
    });
    let ex_chart = chart.plots.first().is_some_and(|p| p.kind.is_ex());
    let mut top = if look.page { auto_layout::MARGIN } else { 6.0 };
    let auto = shown_title(chart);
    let title = auto.as_deref();
    let titled = title.is_some() && !chart.title_overlay;
    spans[0].0 = out.len();
    if look.classic {
        // The reference's margins (cal: 12 office-22 variants exported to PDF): the plot 11 pt
        // from the top, or at least half a label line; a title 8 pt from the top, its line
        // 1.15 em, then 12 pt (or half a label line and 5.7 pt) to the plot.
        let half = 0.575 * font;
        top = (5.25 + half).max(11.0);
        if let Some(t) = title {
            let ts = title_size;
            label(
                t,
                [0.0, 8.0, w, 8.0 + 1.15 * ts],
                Align::Center,
                ts,
                TEXT,
                out,
            );
            if !chart.title_overlay {
                top = 8.0 + 1.15 * ts + (5.7 + half).max(12.0);
            }
        }
    } else if let Some(t) = title.filter(|_| look.page) {
        let ts = title_size;
        let end = auto_layout::EDGE + auto_layout::title_height(ts, plain_title(chart));
        label(
            t,
            [0.0, auto_layout::EDGE, w, end],
            Align::Center,
            ts,
            TEXT,
            out,
        );
        if !chart.title_overlay {
            top = end + auto_layout::MARGIN;
        }
    } else if let Some(t) = title.filter(|_| ex_chart) {
        let end =
            auto_layout::EDGE + auto_layout::title_height(title_size, false) - extended::TITLE_UP;
        let style = look.ex.as_deref();
        label(
            &ex_style::spelled(style, Words::Title, t),
            [0.0, auto_layout::EDGE - extended::TITLE_UP, w, end],
            Align::Center,
            title_size,
            ex_style::ink(style, Words::Title, TEXT),
            out,
        );
        if !chart.title_overlay {
            top = end + extended::UNDER_TITLE;
        }
    } else if let Some(t) = title {
        let th = (font * 1.9).max(title_size * 1.2);
        label(
            t,
            [0.0, top, w, top + th],
            Align::Center,
            title_size,
            TEXT,
            out,
        );
        // overlay: the title takes no room of its own.
        if !chart.title_overlay {
            top += th + 2.0;
        }
    }
    spans[0].1 = out.len();
    // Series with colours (index across all plots).
    let mut idx = 0usize;
    let mut plots: Vec<(&ChartPlot, Vec<Ser>)> = Vec::new();
    for p in &chart.plots {
        let mut v = Vec::new();
        let varies = chart.varies(p);
        for s in &p.series {
            let (name, cats, mut vals) = series_data(wb, sheet, s, locale);
            text_as_zero(wb, sheet, s, &p.kind, &mut vals);
            let own = if p.kind == ChartKind::Line {
                s.line.as_ref().or(s.fill.as_ref())
            } else {
                s.fill.as_ref().or(s.line.as_ref())
            };
            let mut c = color(own, idx);
            if p.kind == ChartKind::Bubble {
                // §20.1.2.3.1 alpha: bubbles are as clear as the file says.
                let alpha = own.and_then(|c| c.mods().iter().find(|m| m.0 == "alpha"));
                c.3 = alpha.map_or(255, |m| (m.1.clamp(0, 100_000) * 255 / 100_000) as u8);
            }
            // Points: their own fill, else one colour each for pies / varied colours, else the series'.
            // (measured: the series' own fill goes before varied colours).
            let vary = varies && own.is_none();
            let fills: HashMap<usize, &ChartColor> =
                s.point_fills.iter().rev().map(|(k, c)| (*k, c)).collect();
            let pts: Vec<Rgba> = (0..vals.len())
                .map(|i| match fills.get(&i) {
                    Some(pc) => color(Some(pc), i),
                    None if vary => color(None, i),
                    None => c,
                })
                .collect();
            // Hierarchical charts label points with their innermost level (the live range spans
            // several columns).
            let levels = Some(p)
                .filter(|p| matches!(p.kind, ChartKind::Treemap | ChartKind::Sunburst))
                .and_then(|_| live_levels(wb, sheet, s, locale))
                .unwrap_or_else(|| s.levels.clone());
            let cats = match levels.first() {
                Some(inner) if matches!(p.kind, ChartKind::Treemap | ChartKind::Sunburst) => {
                    inner.clone()
                }
                _ => cats,
            };
            let cats = shown_categories(cats, chart, &p.kind, locale);
            let hidden =
                mask.map_or_else(Vec::new, |m| (0..vals.len()).map(|i| !m(idx, i)).collect());
            let xs = if matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble) {
                x_values(wb, sheet, s, vals.len())
            } else {
                Vec::new()
            };
            let mut opts = elements::SerOpts::of(s);
            let of_points = opts.point_labels.iter_mut().map(|(_, d)| d);
            for d in opts.labels.iter_mut().chain(of_points) {
                elements::resolve_ink(d, &|c| color(Some(c), idx));
            }
            // New scatter and radar charts with markers have circles of 5 pt.
            if p.kind == ChartKind::Scatter
                || (p.kind == ChartKind::Radar
                    && p.style.as_deref() == Some("marker")
                    && !look.markers)
            {
                opts.marker.get_or_insert_with(|| Marker {
                    symbol: "circle".into(),
                    ..Marker::default()
                });
            }
            if let Some(m) = &mut opts.marker {
                let auto = m.symbol == "auto";
                let line = look.line_w;
                elements::auto_marker(m, idx, line);
                opts.auto_symbol = auto;
                opts.edge = (
                    m.outline.as_ref().map(|c| color(Some(c), idx)),
                    if auto { look.thin } else { 0.75 },
                );
            }
            v.push(Ser {
                name: name.unwrap_or_else(|| format!("Series{}", idx + 1)),
                cats,
                vals,
                raw: Vec::new(),
                tops: Vec::new(),
                color: c,
                marks: if varies && !pie_like(&p.kind) {
                    (0..pts.len()).map(|i| color(None, i)).collect()
                } else {
                    Vec::new()
                },
                pts,
                own: fills
                    .iter()
                    .map(|(i, c)| (*i, color(Some(c), *i)))
                    .collect(),
                // Of the cells, whatever the file remembers of them.
                sizes: range_numbers(wb, sheet, s.size_ref.as_deref())
                    .unwrap_or_else(|| s.sizes.clone()),
                explosion: s.explosion,
                levels,
                subtotals: s.subtotals.clone(),
                trendlines: s.trendlines.clone(),
                err_bars: s
                    .err_bars
                    .iter()
                    .chain(&s.err_bars_x)
                    .map(|e| live_err_bars(wb, sheet, e))
                    .collect(),
                xs,
                hidden,
                opts,
            });
            idx += 1;
        }
        plots.push((p, v));
    }
    let places = dense::thin(&mut plots, look.dates.is_some());
    // The points left stand at the dates of their groups.
    let dated = places.zip(look.dates.as_ref()).map(|(places, d)| {
        let at: Option<Vec<usize>> = places.iter().map(|i| d.at.get(*i).copied()).collect();
        let dates = at.map(|at| d.moved(at));
        Look {
            dates,
            ..look.clone()
        }
    });
    let look = dated.as_ref().unwrap_or(look);
    // Region maps (CORE-CHART-006) draw their own legend: a colour scale or categories.
    if let Some((p, ss)) = plots
        .first()
        .filter(|(p, _)| p.kind == ChartKind::RegionMap)
    {
        let series = p.series.first().zip(ss.first());
        map::draw(
            wb,
            sheet,
            chart,
            series,
            [6.0, top, w - 6.0, h - 6.0],
            font,
            locale,
            color,
            label,
            out,
        );
        return;
    }
    let pie = plots.first().is_some_and(|(p, _)| pie_like(&p.kind));
    let surface = plots
        .first()
        .is_some_and(|(p, _)| p.kind == ChartKind::Surface);
    // The value axis of a surface, whose divisions are the bands of the legend.
    let listed = matches!(chart.legend.as_deref(), Some("b" | "t")) && !chart.legend_overlay;
    let bands = plots.first().filter(|_| surface).map(|(p, s)| {
        let high = h - top - if listed { 23.0 } else { 0.0 };
        three_d::surface_scale(p, s, &chart.axes, high, font)
    });
    let ex = plots
        .first()
        .filter(|(p, _)| p.kind.is_ex())
        .map(|(p, s)| (*p, s));
    // Legend (right or bottom).
    let key = match (plots.first(), look.outline) {
        (Some((p, _)), _) if surface && p.flag => legend::Shape::Hollow,
        (_, Some(c)) if pie => legend::Shape::Edged(c, look.outline_w),
        _ => legend::Shape::Square,
    };
    let plain = |(name, color): (String, Rgba)| legend::Entry {
        name,
        color,
        line: None,
        dotted: false,
        point: 0,
        shape: key,
    };
    let ex_names = ex.map_or_else(Vec::new, |(p, ss)| ex_entries(p, ss, locale, color));
    let entries: Vec<legend::Entry<'_>> = if ex.is_some() {
        ex_names.iter().cloned().map(plain).collect()
    } else if pie {
        plots
            .first()
            .and_then(|(_, s)| s.first())
            .map(|s| {
                s.cats
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (c.clone(), s.pts.get(i).copied().unwrap_or(s.color)))
                    .map(plain)
                    .collect()
            })
            .unwrap_or_default()
    } else if surface {
        let ticks = bands.map(|b| b.ticks()).unwrap_or_default();
        let mut all: Vec<legend::Entry<'_>> = ticks
            .windows(2)
            .enumerate()
            .map(|(i, w)| {
                let text = |v: f64| elements::fmt_tick(v, &chart.axes.val, locale);
                plain((format!("{}-{}", text(w[0]), text(w[1])), color(None, i)))
            })
            .collect();
        // Beside the plot the highest stands at the top.
        if matches!(chart.legend.as_deref(), Some("l" | "r" | "tr")) {
            all.reverse();
        }
        all
    } else {
        // Series, then their trend lines.
        let on: Vec<(&ChartPlot, &Vec<Ser>)> = plots.iter().map(|(p, s)| (*p, s)).collect();
        let mut all = legend::series(&on, chart.legend.as_deref(), look);
        all.extend(plots.iter().flat_map(|(_, s)| {
            s.iter().flat_map(|s| {
                s.trendlines.iter().map(|t| {
                    let own = t.name.clone().filter(|n| !n.is_empty());
                    let (width, color) = trend_pen(t, s, look);
                    legend::Entry {
                        name: own.unwrap_or_else(|| trend_name(t, &s.name, locale)),
                        color,
                        line: Some((width, None)),
                        dotted: !t.plain,
                        point: 0,
                        shape: legend::Shape::Square,
                    }
                })
            })
        }));
        all
    };
    let margin = if look.page { auto_layout::MARGIN } else { 6.0 };
    let mut right = w - margin;
    let mut bottom = h - margin;
    let mut left0 = margin;
    // An overlaid legend (§21.2.2.132) takes no room from the plot. One that lists the points of
    // bars or lines is never overlaid on a sheet, whatever the file says; on a slide it is (measured
    // in the spreadsheet and the presentation app).
    let by_point = |p: &ChartPlot| !pie_like(&p.kind) && chart.varies(p);
    let overlay = chart.legend_overlay && (look.slide || !chart.plots.iter().any(by_point));
    spans[1].0 = out.len();
    let below = chart.legend.as_deref() == Some("b");
    let edge = if below { bottom } else { top };
    let row = (ex.is_some() && !overlay && (below || chart.legend.as_deref() == Some("t")))
        .then(|| extended::legend_row(&ex_names, look, (w, edge, below), font, label, out))
        .flatten();
    if let Some(rest) = row {
        *(if below { &mut bottom } else { &mut top }) = rest;
    } else if let (Some(pos), true) = (
        chart.legend.as_deref().filter(|p| matches!(*p, "l" | "r")),
        ex.is_some(),
    ) {
        let room = [left0, top, right, bottom];
        let rest =
            extended::legend_column(&ex_names, look, pos == "l", (w, font), room, label, out);
        if !overlay {
            [left0, top, right, bottom] = rest;
        }
    } else if look.classic {
        // The reference: labels from 6.5 pt, the plot 11 pt from the right edge, category
        // labels from the bottom edge (`draw_xy_plain`).
        let whole = [6.5, top, w - 11.0, h];
        let rest = classic_legend(
            &entries,
            look,
            chart.legend.as_deref(),
            (w, h),
            font,
            whole,
            label,
            out,
        );
        [left0, top, right, bottom] = if overlay { whole } else { rest };
    } else if let Some(pos) = chart.legend.as_deref() {
        [left0, top, right, bottom] = legend::draw(
            &entries,
            (pos, overlay, titled),
            (w, h),
            font,
            look,
            [left0, top, right, bottom],
            label,
            out,
        );
    }
    spans[1].1 = out.len();
    // 3-D groups (§21.2.2.15 bar3DChart, …) are drawn as solids.
    let solid = plots.first().filter(|(p, _)| {
        p.kind == ChartKind::Surface
            || (p.three_d
                && matches!(
                    p.kind,
                    ChartKind::Bar | ChartKind::Line | ChartKind::Area | ChartKind::Pie
                ))
    });
    if let Some((p, ss)) = solid.filter(|_| pie || surface) {
        // §21.2.2.203 surfaceChart: a surface seen from straight above.
        let view = if surface && !p.three_d {
            bo_model::sheet::View3D {
                rot_x: 90,
                r_ang_ax: false,
                perspective: 0,
                ..bo_model::sheet::View3D::default()
            }
        } else {
            chart
                .axes
                .view3d
                .clone()
                .unwrap_or_else(|| bo_model::sheet::View3D::new_chart(pie))
        };
        three_d::draw(
            p,
            ss,
            &view,
            (&chart.axes, bands),
            [left0, top, right, bottom],
            (font, look),
            locale,
            color,
            label,
            out,
        );
        return;
    }
    if let Some((p, ss)) = ex {
        extended::draw(
            chart,
            p,
            ss,
            [left0, top, right, bottom],
            (font, locale, look),
            color,
            label,
            out,
        );
        return;
    }
    if pie {
        if let Some((p, s)) = plots.first() {
            let area = [left0, top, right, bottom];
            if p.kind == ChartKind::OfPie {
                draw_of_pie(
                    s.first(),
                    p.style.as_deref() == Some("bar"),
                    &p.of_pie.clone().unwrap_or_default(),
                    group_color(p, s.first().map_or(0, |s| s.vals.len()), color),
                    area,
                    (look, font, locale),
                    label,
                    out,
                );
            } else {
                draw_pie(
                    if p.kind == ChartKind::Doughnut {
                        s
                    } else {
                        s.get(..1).unwrap_or(s)
                    },
                    hole_fraction(p),
                    area,
                    (look, font, locale),
                    label,
                    out,
                );
            }
        }
        return;
    }
    if let Some((p, ss)) = plots.first().filter(|(p, _)| p.kind == ChartKind::Radar) {
        draw_radar(
            p,
            ss,
            [left0, top, right, bottom],
            (look, font),
            locale,
            label,
            out,
        );
        return;
    }
    // Axis titles.
    // Without a size of their own 18 pt whatever the chart's text (measured in the spreadsheet and
    // the presentation app).
    // The title under a horizontal bar chart is that of its value axis.
    let (under, beside) = if lies(chart) {
        (&chart.axes.val, &chart.axes.cat)
    } else {
        (&chart.axes.cat, &chart.axes.val)
    };
    // Room between an axis title and the labels: beside and under the plot (measured on slides).
    let gap = if look.page { (4.8, 3.9) } else { (0.0, 0.0) };
    let axis_title = |o: &bo_model::sheet::AxisOptions| {
        let size = o
            .title_size
            .map_or(18.0, |s| (f64::from(s) / 100.0).clamp(5.0, 48.0));
        let room = if look.page {
            auto_layout::title_height(size, plain_axis_title(chart, o))
        } else {
            size * 1.6
        };
        (size, room)
    };
    // Each with its place across the plot, along which it is centred.
    let mut titles: Vec<(&str, f64, AxisTitle)> = Vec::new();
    let mut left = left0;
    let bubble_side = look
        .page
        .then(|| (right - left0).min(bottom - top) + 2.0 * auto_layout::EDGE);
    if let Some(t) = chart.x_title.as_deref().filter(|t| !t.is_empty()) {
        let (size, th) = axis_title(under);
        titles.push((t, size, AxisTitle::Under(bottom - th, bottom)));
        bottom -= th + gap.1;
    }
    if let Some(t) = chart.y_title.as_deref().filter(|t| !t.is_empty()) {
        let (size, th) = axis_title(beside);
        titles.push((t, size, AxisTitle::Beside(left, left + th)));
        left += th + gap.0;
    }
    // Title of the secondary value axis, at the right.
    if let Some(t) = chart
        .axes
        .val2
        .title
        .as_deref()
        .filter(|t| !t.is_empty() && plots.iter().any(|(p, _)| p.secondary))
    {
        let (size, th) = axis_title(&chart.axes.val2);
        if lies(chart) {
            // Over the numbers of the axis, which lies over the plot.
            titles.push((t, size, AxisTitle::Under(top, top + th)));
            top += th + gap.1;
        } else {
            titles.push((t, size, AxisTitle::Beside(right - th, right)));
            right -= th + gap.0;
        }
    }
    if let Some((p, ss)) = solid {
        let view = chart
            .axes
            .view3d
            .clone()
            .unwrap_or_else(|| bo_model::sheet::View3D::new_chart(false));
        axis_titles(&titles, [left, top, right, bottom], label, out);
        three_d::draw(
            p,
            ss,
            &view,
            (&chart.axes, None),
            [left, top, right, bottom],
            (font, look),
            locale,
            color,
            label,
            out,
        );
        return;
    }
    // §21.2.2.54 dTable: a table of the values under the plot.
    let horizontal = plots
        .iter()
        .all(|(p, _)| p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar"));
    let table = chart.axes.data_table.then(|| {
        let titled = chart.x_title.as_deref().is_some_and(|t| !t.is_empty());
        let room = ([left0, left, right, bottom, h], titled);
        data_table::set(&plots, room, chart, font, look, locale, label)
    });
    let mut under = chart.axes.clone();
    let mut tabled = look.clone();
    tabled.bubble_side = bubble_side;
    let mut plot_bottom = bottom;
    if let Some(t) = &table {
        plot_bottom = t.plot_bottom;
        tabled.plot_left = t.plot_left;
        // The names stand in the head of the table, but for bars that lie.
        if !horizontal {
            under.cat.label_pos = Some("none".into());
        }
    }
    let geo = draw_xy(
        &plots,
        [left, top, right, plot_bottom],
        font,
        locale,
        &under,
        &tabled,
        label,
        out,
    );
    let plot = geo.map_or([left, top, right, plot_bottom], |(plot, _)| plot);
    axis_titles(&titles, plot, label, out);
    if let (Some(([pl, _, pr, _], n)), Some(t)) = (geo, &table) {
        // A reversed category axis reverses the table's columns with it.
        let m = elements::Mirror {
            x: (chart.axes.cat.reverse && !horizontal).then_some(left + right),
            y: None,
        };
        let (pl, pr) = if m.any() {
            (left + right - pr, left + right - pl)
        } else {
            (pl, pr)
        };
        mirrored(m, label, out, &mut |label, out| {
            t.draw((pl, pr, n), (look, font, locale), label, out);
        });
    }
}

/// Where the title of an axis stands, from and to: under the plot, or turned beside it.
enum AxisTitle {
    Under(f64, f64),
    Beside(f64, f64),
}

/// Draws the titles of the axes (text, size, place), centred on the plot `[l, t, r, b]` itself
/// (measured: 427.3 for a plot from 306.7 to 547.9, 155.9 for one from 94.8 to 217).
fn axis_titles(
    titles: &[(&str, f64, AxisTitle)],
    [l, t, r, b]: [f64; 4],
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    for (text, size, place) in titles {
        match *place {
            AxisTitle::Under(from, to) => {
                label(text, [l, from, r, to], Align::Center, *size, TEXT, out);
            }
            AxisTitle::Beside(from, to) => {
                let (cx, cy) = (f64::midpoint(from, to), f64::midpoint(t, b));
                out.push(Command::PushTransform {
                    m: [0.0, -1.0, 1.0, 0.0, cx as f32, cy as f32],
                });
                let (half, th) = ((b - t) / 2.0, (to - from) / 2.0);
                let place = [-half, -th, half, th];
                label(text, place, Align::Center, *size, TEXT, out);
                out.push(Command::PopTransform);
            }
        }
    }
}

/// Runs `draw` with the plot mirrored by `m` (a reversed axis): label boxes are mirrored as they
/// are placed, shapes after they are drawn.
fn mirrored(
    m: elements::Mirror,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
    draw: &mut dyn FnMut(&mut LabelFn<'_>, &mut Vec<Command>),
) {
    if !m.any() {
        draw(label, out);
        return;
    }
    let start = out.len();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    {
        let mut lab =
            |t: &str, r: [f64; 4], a: Align, size: f64, c: Rgba, out: &mut Vec<Command>| {
                // Text measured only, in a list of its own.
                if r[2] - r[0] >= MEASURE {
                    label(t, r, a, size, c, out);
                    return;
                }
                // Turned names stand around the origin of their matrix; above the plot they begin
                // there instead of ending.
                if let Some(Command::PushTransform { m: at }) = out.last_mut() {
                    m.turned(at);
                    let from = out.len();
                    if m.y.is_some() && a == Align::Right {
                        label(t, [-r[2], r[1], -r[0], r[3]], Align::Left, size, c, out);
                    } else {
                        label(t, r, a, size, c, out);
                    }
                    spans.push((from - start, out.len() - start));
                    return;
                }
                let from = out.len();
                label(t, m.rect(r), m.align(a), size, c, out);
                spans.push((from - start, out.len() - start));
            };
        draw(&mut lab, out);
    }
    if let Some(cmds) = out.get_mut(start..) {
        m.apply(cmds, &spans);
    }
}

/// Draws the axes and plots of a category / XY chart; returns the plot and the
/// number of categories (for the data table), `None` when there is nothing to draw. A reversed
/// axis (orientation `maxMin`) mirrors the plot along its direction.
#[allow(clippy::too_many_arguments)]
fn draw_xy(
    plots: &[(&ChartPlot, Vec<Ser>)],
    area: [f64; 4],
    font: f64,
    locale: &Locale,
    axes: &bo_model::sheet::ChartAxes,
    look: &Look,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> Option<([f64; 4], usize)> {
    let horizontal = plots
        .iter()
        .all(|(p, _)| p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar"));
    // The category axis runs across (down for horizontal bars), the value axis the other way.
    let (rev_x, rev_y) = if horizontal {
        (axes.val.reverse, axes.cat.reverse)
    } else {
        (axes.cat.reverse, axes.val.reverse)
    };
    let m = elements::Mirror {
        x: rev_x.then_some(area[0] + area[2]),
        y: rev_y.then_some(area[1] + area[3]),
    };
    let mut geo = None;
    let plots = settled(plots);
    mirrored(m, label, out, &mut |label, out| {
        geo = draw_xy_plain(&plots, area, font, locale, axes, look, label, out);
    });
    geo.map(|([l, t, r, b], n)| {
        let (l, r) = m.x.map_or((l, r), |sum| (sum - r, sum - l));
        let (t, b) = m.y.map_or((t, b), |sum| (sum - b, sum - t));
        ([l, t, r, b], n)
    })
}

/// `plots` with the shares in place of the values of 100 % stacked groups, which their axis, trend lines
/// and error bars go by, and the ends of the points in all stacked ones (measured: the standard error
/// of a series on another is that of the sums, its trend line that of its own values).
fn settled<'a>(plots: &[(&'a ChartPlot, Vec<Ser>)]) -> Vec<(&'a ChartPlot, Vec<Ser>)> {
    let mut all = plots.to_vec();
    for (p, ss) in all.iter_mut().filter(|(p, _)| stacked(p)) {
        let n = ss.iter().map(|s| s.vals.len()).max().unwrap_or(0);
        let at = |s: &Ser, i: usize| s.vals.get(i).copied().flatten();
        if p.grouping.as_deref() == Some("percentStacked") {
            for s in ss.iter_mut() {
                s.raw.clone_from(&s.vals);
            }
            for i in 0..n {
                let total: f64 = ss.iter().filter_map(|s| at(s, i)).map(f64::abs).sum();
                for v in ss.iter_mut().filter_map(|s| s.vals.get_mut(i)) {
                    *v = v.map(|v| if total > 0.0 { v / total * 100.0 } else { v });
                }
            }
        }
        // Bars below zero stand on each other downwards.
        let mut sums = vec![(0.0, 0.0); n];
        for s in ss.iter_mut() {
            s.tops = (0..s.vals.len())
                .map(|i| {
                    let v = at(s, i)?;
                    let (up, down) = &mut sums[i];
                    let sum = if v < 0.0 && p.kind == ChartKind::Bar {
                        down
                    } else {
                        up
                    };
                    *sum += v;
                    Some(*sum)
                })
                .collect();
        }
    }
    all
}

/// Bars that lie (§21.2.2.17 barDir).
fn flat(p: &ChartPlot) -> bool {
    p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar")
}

/// The series of a group stand on each other (§21.2.2.76 grouping).
fn stacked(p: &ChartPlot) -> bool {
    matches!(p.grouping.as_deref(), Some("stacked" | "percentStacked"))
}

/// Room of one label line of a value axis in ems: closer gridlines take the next coarser unit.
/// Measured through the object model of the three reference applications on 948 line and column
/// charts (15 maxima 4.3 – 900, plots 64 – 588 pt high, 8 / 12 / 18 pt labels): 1.330 em is
/// refused, 1.348 em taken, by the same rule in all three.
const VALUE_LINE_EM: f64 = 1.34;

/// The reference's automatic value scale for data `lo..=hi` on a plot `ph` points high with
/// `font`-point labels: `(min, max, unit)` (see `draw_xy_plain`). The unit is the spreadsheet's
/// ([`excel_unit`]), never a finer one however high the plot is, and coarser (1 → 2 → 5 × 10ⁿ)
/// until a label line fits between the gridlines.
fn classic_scale(lo: f64, hi: f64, ph: f64, font: f64) -> Option<(f64, f64, f64)> {
    automatic_scale(lo, hi, |n| ph / n >= VALUE_LINE_EM * font)
}

/// The automatic scale for data `lo..=hi`, of the finest unit whose number of intervals `fits`.
fn automatic_scale(lo: f64, hi: f64, fits: impl Fn(f64) -> bool) -> Option<(f64, f64, f64)> {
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
    let pa = if a > 0.0 {
        a - 0.5 * span
    } else if a < 0.0 {
        a - 0.05 * span
    } else {
        a
    };
    let pb = if b > 0.0 {
        b + 0.05 * span
    } else if b < 0.0 {
        b + 0.5 * span
    } else {
        b
    };
    fit_unit(pa, pb, excel_unit(pb - pa), fits)
}

/// The scale of a 100 % stacked chart, whose shares run over `lo..=hi` percent: no room beyond the
/// data and a tenth of the axis as the finest unit (measured with [`classic_scale`]: 0 – 100 % by
/// 10, by 20 when 10 leaves under 1.34 em; shares down to −55 % give −60 – 100 % by 20).
fn percent_scale(lo: f64, hi: f64, ph: f64, font: f64) -> Option<(f64, f64, f64)> {
    if !(lo.is_finite() && hi.is_finite()) || hi <= lo {
        return None;
    }
    // The shares add up to 100 but for rounding: the unit is that of a span just under it.
    let (lo, hi) = (lo + 1e-7, hi - 1e-7);
    fit_unit(lo, hi, excel_unit(hi - lo), |n| {
        ph / n >= VALUE_LINE_EM * font
    })
}

/// The bounds and the unit, from `step` on, whose number of intervals `fits`: one that leaves a label
/// line between the gridlines.
fn fit_unit(
    pa: f64,
    pb: f64,
    mut step: f64,
    fits: impl Fn(f64) -> bool,
) -> Option<(f64, f64, f64)> {
    for _ in 0..40 {
        let (l, h) = ((pa / step).floor() * step, (pb / step).ceil() * step);
        let n = (h - l) / step;
        if fits(n) || n <= 1.0 {
            return Some((l, h, step));
        }
        // 1 → 2 → 5 → 10 × 10ⁿ.
        let m = step / 10f64.powf((step.log10() + 1e-9).floor());
        step *= if m < 1.5 {
            2.0
        } else if m < 3.5 {
            2.5
        } else {
            2.0
        };
    }
    None
}

/// Width of the box of a text that is only measured, wider than any chart.
const MEASURE: f64 = 10_000.0;

/// Width of `text` at `size` as `label` draws it (the run origin of a right-aligned label);
/// half an em per character when the label function draws no glyph runs.
fn text_width(label: &mut LabelFn<'_>, text: &str, size: f64) -> f64 {
    text_width_in(label, text, size, TEXT)
}

/// [`text_width`] of a text in colour `ink`, which may stand for a look ([`ex_style`]).
fn text_width_in(label: &mut LabelFn<'_>, text: &str, size: f64, ink: Rgba) -> f64 {
    let mut tmp = Vec::new();
    label(
        text,
        [0.0, 0.0, MEASURE, size * 2.0],
        Align::Right,
        size,
        ink,
        &mut tmp,
    );
    tmp.iter()
        .filter_map(|c| match c {
            Command::Glyphs { x, .. } => Some(f64::from(*x)),
            _ => None,
        })
        .reduce(f64::min)
        .map_or(text.chars().count() as f64 * size * 0.5, |x| {
            (MEASURE - x).max(0.0)
        })
}

/// The legend of a chart drawn with the reference's automatic layout ([`Look::use_classic`]):
/// keys 0.5 em square, text 0.72 em after the key's left edge, 0.85 em between entries; at the
/// bottom / top a centred row (1.8 pt right of the centre, baseline 8.6 pt + 0.22 em above the
/// bottom edge), taking 1.314 em + 9.84 pt from the plot; at the right / left a column with
/// rows 1.7 em apart, 10 pt from the edge and 15.74 pt from the plot. Returns the plot's room
/// `[l, t, r, b]` (cal: 12 office-22 variants, 8 / 10 / 14 pt, 300 – 432 pt wide).
#[allow(clippy::too_many_arguments)]
fn classic_legend(
    entries: &[legend::Entry<'_>],
    look: &Look,
    pos: Option<&str>,
    (w, h): (f64, f64),
    f: f64,
    [mut l, mut t, mut r, mut b]: [f64; 4],
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> [f64; 4] {
    let Some(pos) = pos.filter(|_| !entries.is_empty()) else {
        return [l, t, r, b];
    };
    let widths: Vec<f64> = entries
        .iter()
        .map(|e| text_width(label, &e.name, f))
        .collect();
    // A line series' key: a 19.2 pt line 0.31 em over the baseline, its text 21.25 pt from the
    // key's left edge.
    let any_line = legend::wide(entries);
    let key_w = if any_line {
        legend::line_text(entries)
    } else {
        0.72 * f
    };
    let mut put = |i: usize, x: f64, base: f64, out: &mut Vec<Command>| {
        let e = &entries[i];
        let over = if e.line.is_some() { 0.31 } else { 0.35 };
        let long = any_line.then(|| legend::line_key(entries));
        legend::key(e, (x, base - over * f), (0.5 * f, long), (look, f), out);
        // A centred label box: its middle 0.34 em above the baseline.
        let mid = base - 0.34 * f;
        let tx = x + key_w;
        label(
            &e.name,
            [tx, mid - 0.6 * f, tx + widths[i] + f, mid + 0.6 * f],
            Align::Left,
            f,
            TEXT,
            out,
        );
    };
    if pos == "b" || pos == "t" {
        let total = widths.iter().map(|wi| key_w + wi).sum::<f64>()
            + 0.85 * f * (entries.len() as f64 - 1.0);
        if let Some(g) = legend::grid(&widths, key_w, total, w) {
            let band = 1.314 * f + 9.84 + (g.rows as f64 - 1.0) * auto_layout::legend_row(f);
            for i in 0..entries.len() {
                let (x, up) = g.at(i, auto_layout::legend_row(f));
                let last = if pos == "b" { h } else { t + band };
                put(i, x, last - (8.6 + 0.22 * f) - up, out);
            }
            if pos == "b" {
                b = b.min(h - band);
            } else {
                t += band;
            }
            return [l, t, r, b];
        }
        let mut x = (w - total) / 2.0 + 1.8;
        let base = if pos == "b" {
            h - (8.6 + 0.22 * f)
        } else {
            t + 0.706 * f
        };
        for (i, wi) in widths.iter().enumerate() {
            put(i, x, base, out);
            x += key_w + wi + 0.85 * f;
        }
        let band = 1.314 * f + 9.84;
        if pos == "b" {
            b = b.min(h - band);
        } else {
            t += band;
        }
    } else {
        let lw = (0..entries.len())
            .map(|i| key_w + widths[i])
            .fold(0.0, f64::max);
        let row = 1.7 * f;
        let mid = (t + h - 11.0) / 2.0;
        let n = entries.len() as f64;
        let x = if pos == "l" { 10.0 } else { w - 10.0 - lw };
        for i in 0..entries.len() {
            let base = mid + 0.34 * f + (i as f64 - (n - 1.0) / 2.0) * row;
            put(i, x, base, out);
        }
        if pos == "l" {
            l = x + lw + 15.74;
        } else {
            r = x - 15.74;
        }
    }
    [l, t, r, b]
}

/// Gives the line and the ticks of a value axis drawn from `from` on their own colour where it is not
/// that of the category axis: [`Look::recolor`] leaves them alone then.
fn own_axis(
    o: &bo_model::sheet::AxisOptions,
    own: Option<Rgba>,
    look: &Look,
    out: &mut [Command],
    from: usize,
) {
    let (c, w) = match own {
        Some(c) => (c, None),
        None if o.auto_line => (Rgba(0, 0, 0, 255), Some(look.thin as f32)),
        None => return,
    };
    for cmd in out.iter_mut().skip(from) {
        if let Command::Line { color, width, .. } = cmd {
            if *color == AXIS {
                *color = c;
                *width = w.unwrap_or(*width);
            }
        }
    }
}

#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn draw_xy_plain(
    plots: &[(&ChartPlot, Vec<Ser>)],
    [l, t, r, b]: [f64; 4],
    font: f64,
    locale: &Locale,
    axes: &bo_model::sheet::ChartAxes,
    look: &Look,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> Option<([f64; 4], usize)> {
    let scatter = plots
        .iter()
        .all(|(p, _)| matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble));
    // Bars lie flat also under a line, which keeps its categories across and its values up (measured
    // in the spreadsheet).
    let horizontal = plots.iter().any(|(p, _)| flat(p));
    let stacked_of = stacked;
    let percent_of = |p: &ChartPlot| p.grouping.as_deref() == Some("percentStacked");
    let ncat = plots
        .iter()
        .flat_map(|(_, s)| s.iter().map(|s| s.vals.len()))
        .max()
        .unwrap_or(0);
    if ncat == 0 {
        return None;
    }
    let val = |s: &Ser, i: usize| s.vals.get(i).copied().flatten().unwrap_or(0.0);
    // Value range over the plots of each value axis ([`scales::extent`]).
    let on_axis = |secondary: bool| -> Vec<(&ChartPlot, &Vec<Ser>)> {
        plots
            .iter()
            .filter(|(p, _)| p.secondary == secondary)
            .map(|(p, s)| (*p, s))
            .collect()
    };
    let ext1 = scales::extent(&on_axis(false), ncat);
    let (vmin, vmax) = (ext1.min, ext1.max);
    // §21.2.2.100 logBase: the axis runs over powers of the base (values ≤ 0 are not shown);
    // §21.2.2.111 min / §21.2.2.106 max / majorUnit fix the bounds and the unit.
    let positive_min = plots
        .iter()
        .flat_map(|(_, s)| s.iter().flat_map(|s| s.vals.iter().flatten().copied()))
        .filter(|v| *v > 0.0)
        .fold(f64::MAX, f64::min);
    // The value axis of 100 % stacked plots runs over shares: here 0..100, in the file 0..1.
    let shared = |secondary: bool| {
        let on = on_axis(secondary);
        !on.is_empty() && on.iter().all(|(p, _)| percent_of(p))
    };
    let (shares, shares2) = (shared(false), shared(true));
    let hundred = |shares: bool| if shares { 100.0 } else { 1.0 };
    let in_shares = |v: Option<f64>| v.map(|v| v * hundred(shares));
    let in_shares2 = |v: Option<f64>| v.map(|v| v * hundred(shares2));
    let tick_text = |v: f64, o: &bo_model::sheet::AxisOptions, shares: bool| {
        if shares {
            elements::fmt_share(v, o, locale)
        } else {
            elements::fmt_tick(v, o, locale)
        }
    };
    let val_text = |v: f64| tick_text(v, &axes.val, shares);
    let mut scale1 = elements::val_scale(
        vmin,
        vmax,
        positive_min,
        (in_shares(axes.min), in_shares(axes.max)),
        axes.log_base,
        in_shares(axes.val.major_unit),
    );
    // The reference's automatic scale: the data's range (zero kept out when the spread is under a
    // sixth of the largest value), padded as the spreadsheet does ([`auto_scale`]), and a unit
    // leaving a label line between gridlines ([`classic_scale`]; cal office-22: 88..96.8 → 82..98
    // by 2 on a 121 pt plot; 14 pt labels on a 123 pt plot step by 5).
    // The names of the categories as they are shown.
    let cats: Vec<String> = (0..ncat)
        .map(|i| {
            plots
                .iter()
                .flat_map(|(_, s)| s.iter())
                .find_map(|s| s.cats.get(i).filter(|c| !c.is_empty()).cloned())
                .unwrap_or_else(|| (i + 1).to_string())
        })
        // numFmt of the axis formats numeric categories.
        .map(|c| {
            match (
                axes.cat.num_fmt.as_deref().filter(|f| !f.is_empty()),
                c.trim().parse::<f64>().ok(),
            ) {
                (Some(code), Some(v)) => (elements::fmt_code(v, Some(code), locale), true),
                _ => (c, false),
            }
        })
        // §21.2.2.39 dateAx: serial-number categories shown as dates (dd/mm/yyyy; by the
        // month or the year with a baseTimeUnit of months / years).
        .map(|(c, done)| {
            match c
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|_| axes.date && !done && axes.cat.source_fmt.is_none())
            {
                Some(serial) => {
                    crate::numfmt::serial_to_datetime(serial, false, 0).map_or(c.clone(), |d| {
                        match axes.cat.base_unit.as_deref() {
                            Some("months") => format!("{:02}/{}", d.month, d.year),
                            Some("years") => format!("{}", d.year),
                            _ => format!("{:02}/{:02}/{}", d.day, d.month, d.year),
                        }
                    })
                }
                None => c,
            }
        })
        .collect();
    // On a date axis the points stand at their dates, which are as many as the axis has days, months
    // or years.
    let dates = look
        .dates
        .as_ref()
        .filter(|d| !scatter && d.at.len() >= ncat);
    let cats = dates.map_or(cats, |d| d.names.clone());
    let places = cats.len();
    let spot = |i: usize| dates.map_or(i, |d| d.at[i]) as f64;
    // Names that do not fit side by side are wrapped or turned ([`cat_axis`]): the room they take is
    // that of a plot with the value labels of its automatic scale.
    let measured = look.page || look.classic;
    let named = !axes.cat.deleted && axes.cat.label_pos.as_deref() != Some("none");
    let level = if look.page {
        auto_layout::labels_below(font)
    } else {
        1.486 * font + 8.66
    };
    let val_labels = !axes.val.deleted && axes.val.label_pos.as_deref() != Some("none");
    // Axes without labels leave the plot all the height there is.
    let half_label = if look.page && val_labels {
        auto_layout::half_label(font)
    } else {
        0.0
    };
    let ph = b - t - half_label - if named { level } else { 0.0 };
    let names = (measured && named && !horizontal && !scatter && !axes.data_table).then(|| {
        let guess = classic_scale(ext1.low, ext1.high, ph.max(1.0), font)
            .filter(|_| scale1.log.is_none() && !shares)
            .map_or(scale1, scales::fixed);
        let mut wide = guess
            .ticks()
            .into_iter()
            .map(|t| text_width(label, &val_text(guess.untf(t)), font))
            .fold(0.0, f64::max)
            + auto_layout::label_gap(font);
        if plots.iter().any(|(p, _)| p.secondary) {
            wide *= 2.0;
        }
        let slot = (r - l - wide).max(1.0) / places as f64;
        match dates {
            Some(d) => cat_axis::set_dates(d, slot, b - t, font, label),
            None => cat_axis::set(&cats, slot, b - t, font, label),
        }
    });
    // Under the plot, next to the margin.
    let room = level
        + names
            .as_ref()
            .map_or(0.0, |n| n.below - auto_layout::labels_below(font));
    let ph = (ph - if named { room - level } else { 0.0 }).max(1.0);
    // The width of the whole chart, for labels side by side.
    let whole = r - l
        + match (look.page, look.classic) {
            (true, _) => 2.0 * auto_layout::MARGIN,
            // The margins of a sheet's chart, 6.5 pt left and 11 pt right.
            (_, true) => 17.5,
            _ => 12.0,
        };
    // §21.2.2.21 bubbleScale of a chart of bubbles.
    let bubbles = plots
        .iter()
        .find(|(p, _)| p.kind == ChartKind::Bubble)
        .map(|(p, _)| f64::from(p.bubble_scale.unwrap_or(100).min(300)));
    if axes.min.is_none()
        && axes.max.is_none()
        && axes.val.major_unit.is_none()
        && scale1.log.is_none()
    {
        let fitted = match (shares, horizontal) {
            // Labels side by side need the width as those of other bars do, not the height (measured:
            // fifths in a chart of 401 pt with 10 pt labels).
            (true, true) => {
                let room = whole * VALUE_LINE_EM / scales::BAR_LABEL_EM;
                percent_scale(vmin, vmax, room, font)
            }
            (true, false) => percent_scale(vmin, vmax, ph, font),
            (false, true) => {
                let names = if axes.cat.deleted || axes.cat.label_pos.as_deref() == Some("none") {
                    0.0
                } else {
                    plots
                        .iter()
                        .flat_map(|(_, s)| s.iter().flat_map(|s| s.cats.iter()))
                        .fold(0.0_f64, |w, c| w.max(text_width(label, c, font)))
                        .min((r - l) * 0.4)
                        + auto_layout::label_gap(font)
                };
                scales::bar_scale(
                    (ext1.low, ext1.high),
                    (whole, r - l - names),
                    font,
                    &mut |v| text_width(label, &elements::fmt_tick(v, &axes.val, locale), font),
                )
            }
            _ if bubbles.is_some() => scales::bubble_scale(
                (ext1.low, ext1.high),
                bubbles.unwrap_or(100.0),
                &mut |n, _| ph / n >= VALUE_LINE_EM * font,
            ),
            _ if scatter => scales::xy_scale((ext1.low, ext1.high), &mut |n, _| {
                ph / n >= VALUE_LINE_EM * font
            }),
            _ => classic_scale(ext1.low, ext1.high, ph, font),
        };
        if let Some(s) = fitted {
            scale1 = scales::fixed(s);
        }
    }
    let log = scale1.log;
    let (vmin, vmax) = (scale1.lo, scale1.hi);
    let untf = |t: f64| scale1.untf(t);
    // Secondary value axis (§21.2.2.226 valAx crossing at the right).
    let secondary = plots.iter().any(|(p, _)| p.secondary);
    // The same automatic scale as the primary axis (measured on 210 charts with a line on it).
    let scale2 = {
        let on = on_axis(true);
        let ext = scales::extent(&on, ncat);
        let positive = on
            .iter()
            .flat_map(|(_, ss)| ss.iter().flat_map(|s| s.vals.iter().flatten().copied()))
            .filter(|v| *v > 0.0)
            .fold(f64::MAX, f64::min);
        let o = &axes.val2;
        let auto =
            o.min.is_none() && o.max.is_none() && o.log_base.is_none() && o.major_unit.is_none();
        // Over flat bars it lies as the primary one does.
        let level = horizontal && on.iter().all(|(p, _)| flat(p));
        let own = match (shares2, level) {
            (true, false) => percent_scale(ext.min, ext.max, ph, font),
            (true, true) => {
                let room = whole * VALUE_LINE_EM / scales::BAR_LABEL_EM;
                percent_scale(ext.min, ext.max, room, font)
            }
            (false, true) => {
                scales::bar_scale((ext.low, ext.high), (whole, r - l), font, &mut |v| {
                    text_width(label, &elements::fmt_tick(v, o, locale), font)
                })
            }
            _ => classic_scale(ext.low, ext.high, ph, font),
        };
        match own.filter(|_| auto && secondary) {
            Some(s) => scales::fixed(s),
            None => elements::val_scale(
                ext.min,
                ext.max,
                positive,
                (in_shares2(o.min), in_shares2(o.max)),
                o.log_base,
                in_shares2(o.major_unit),
            ),
        }
    };
    // Scatter X range.
    let xs_of = |s: &Ser| -> Vec<f64> { s.xs.clone() };
    let (mut xmin, mut xmax) = (f64::MAX, f64::MIN);
    if scatter {
        for (_, ss) in plots {
            for s in ss {
                let xs = xs_of(s);
                for x in xs.iter().chain(&scales::error_ends_x(s)) {
                    xmin = xmin.min(*x);
                    xmax = xmax.max(*x);
                }
                // forward / backward: a trend line extended past the data
                // widens the axis.
                let (a, z) = xs
                    .iter()
                    .fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(*x), z.max(*x)));
                for tl in s.trendlines.iter().filter(|_| !xs.is_empty()) {
                    xmin = xmin.min(a - tl.backward.unwrap_or(0.0).max(0.0));
                    xmax = xmax.max(z + tl.forward.unwrap_or(0.0).max(0.0));
                }
            }
        }
        if xmax <= xmin {
            xmax = xmin + 1.0;
        }
    }
    // The X axis of a scatter chart: its own unit and bounds (the category axis options).
    let x_fixed = scatter
        && (axes.cat.min.is_some() || axes.cat.max.is_some() || axes.cat.major_unit.is_some());
    let xstep = axes
        .cat
        .major_unit
        .filter(|u| scatter && u.is_finite() && *u > 0.0 && (xmax - xmin) / *u <= 400.0)
        .unwrap_or_else(|| nice_step(xmax - xmin, 5.0));
    // §21.2.2.100 logBase of the X axis.
    let x_log = axes.cat.log_base.filter(|_| scatter).map(|base| {
        let positive = plots
            .iter()
            .flat_map(|(_, ss)| ss.iter().flat_map(&xs_of))
            .filter(|x| *x > 0.0)
            .fold(f64::MAX, f64::min);
        elements::val_scale(
            xmin,
            xmax,
            positive,
            (axes.cat.min, axes.cat.max),
            Some(base),
            None,
        )
    });
    let auto_x = if scatter && !x_fixed && x_log.is_none() {
        let room = r - l - auto_layout::label_gap(font) - 2.0 * font;
        let mut wide = |v: f64| text_width(label, &elements::fmt_tick(v, &axes.cat, locale), font);
        match bubbles {
            Some(k) => scales::bubble_x_scale((xmin, xmax), k, (whole, room), font, &mut wide),
            None => scales::x_scale((xmin, xmax), (whole, room), font, &mut wide),
        }
    } else {
        None
    };
    let xstep = auto_x.map_or(xstep, |(_, _, s)| s);
    let (xmin, xmax) = if let Some((lo, hi, _)) = auto_x {
        (lo, hi)
    } else if let Some(s) = x_log {
        (s.untf(s.lo), s.untf(s.hi))
    } else if scatter {
        let lo = axes.cat.min.unwrap_or((xmin / xstep).floor() * xstep);
        let hi = axes.cat.max.unwrap_or((xmax / xstep).ceil() * xstep);
        if hi > lo {
            (lo, hi)
        } else {
            (lo, lo + xstep)
        }
    } else {
        (0.0, 1.0)
    };
    let xtol = if x_fixed { 1e-6 } else { 0.5 };
    // Position of a value of the X axis along it (0 – 1), and its major units.
    let x_frac = |x: f64| x_log.map_or((x - xmin) / (xmax - xmin), |s| s.pos(x));
    let x_ticks: Vec<f64> = match x_log {
        Some(s) => s.ticks().into_iter().map(|t| s.untf(t)).collect(),
        None if scatter => (0..60)
            .map(|k| xmin + f64::from(k) * xstep)
            .take_while(|x| *x <= xmax + xstep * xtol)
            .collect(),
        None => Vec::new(),
    };
    // Where the category axis sits on the value axis: at zero, or crossesAt /
    // §21.2.2.33 crosses of the category axis (bars and areas start there).
    let base_v = match (axes.cat.crosses_at, axes.cat.crosses.as_deref()) {
        (Some(v), _) => Some(v),
        (None, Some("max")) => Some(untf(vmax)),
        (None, Some("min")) => Some(untf(vmin)),
        _ => None,
    };
    // Columns stand on the axis also when that does not show zero.
    let floor_v = match base_v {
        Some(v) => v,
        // A logarithmic axis is crossed at one.
        None if log.is_some() => 1.0,
        None => 0.0_f64.clamp(vmin, vmax),
    };
    let zero = match base_v {
        Some(v) => scale1.pos(v).clamp(0.0, 1.0),
        None if log.is_some() => scale1.pos(1.0).clamp(0.0, 1.0),
        None => scale1.pos(0.0_f64.clamp(vmin, vmax)),
    };
    // The labels of an axis stand next to it wherever it is within the plot, unless tickLblPos says
    // otherwise.
    let beside = |o: &bo_model::sheet::AxisOptions, crossed: &bo_model::sheet::AxisOptions| {
        measured
            && !matches!(o.label_pos.as_deref(), Some("low" | "high" | "none"))
            && !o.deleted
            && crossed.crosses.as_deref() != Some("max")
            && o.crosses.as_deref() != Some("max")
    };
    let names_at = if beside(&axes.cat, &axes.cat) {
        zero
    } else {
        0.0
    };
    let vals_at = if scatter && beside(&axes.val, &axes.val) {
        let cross = axes.val.crosses_at.unwrap_or(0.0);
        x_log.map_or_else(
            || x_frac(cross.clamp(xmin, xmax)),
            |s| s.pos(axes.val.crosses_at.unwrap_or(1.0)).clamp(0.0, 1.0),
        )
    } else {
        0.0
    };
    // Length of the plot in `whole` points with labels `room` long that start `at` along it.
    let beside_labels = |whole: f64, room: f64, at: f64| {
        if at * whole >= room || at >= 1.0 {
            whole
        } else {
            (whole - room) / (1.0 - at)
        }
    };
    let label_w = font * 4.0;
    let label_h = font * 1.6;
    // tickLblPos / delete of the axes.
    let cat_labels = !axes.cat.deleted && axes.cat.label_pos.as_deref() != Some("none");
    // Value labels at the far side: `high`, or the axis crossing at the maximum (§21.2.2.33).
    let val_high = !horizontal
        && (axes.val.label_pos.as_deref() == Some("high")
            || axes.val.crosses.as_deref() == Some("max"));
    let cat_high = !horizontal && axes.cat.label_pos.as_deref() == Some("high");
    let right_w = if (secondary || val_high) && !horizontal {
        label_w
    } else {
        0.0
    };
    // The reference's automatic layout (Look::use_classic): the value labels' width and 0.85 em
    // to the plot, the category labels' baseline 1.486 em under it and 8.66 pt more to the
    // bottom (cal: office-22 variants at 8 / 10 / 14 pt).
    let classic = look.classic && !horizontal && !scatter && !cat_high && right_w == 0.0;
    let classic_w = if classic && val_labels {
        scale1
            .ticks()
            .into_iter()
            .map(|tv| text_width(label, &val_text(untf(tv)), font))
            .fold(0.0, f64::max)
            + 0.85 * font
    } else {
        0.0
    };
    let mid_cat = axes.val.cross_mid
        && !axes.data_table
        && places > 1
        && plots
            .iter()
            .all(|(p, _)| matches!(p.kind, ChartKind::Line | ChartKind::Area));
    // The automatic layout of a chart on a page: as wide as the labels ask for.
    let page = look.page && !cat_high;
    let widest = |label: &mut LabelFn<'_>, texts: &mut dyn Iterator<Item = String>| {
        texts.fold(0.0, |w: f64, t| w.max(text_width(label, &t, font)))
    };
    let ticks = |label: &mut LabelFn<'_>, s: &elements::ValScale, second: bool| {
        let (o, shares) = if second {
            (&axes.val2, shares2)
        } else {
            (&axes.val, shares)
        };
        let mut texts = s
            .ticks()
            .into_iter()
            .map(|t| tick_text(s.untf(t), o, shares));
        widest(label, &mut texts)
    };
    // The secondary axis of flat bars lies over the plot.
    let level2 = horizontal
        && secondary
        && plots.iter().all(|(p, _)| flat(p) || !p.secondary)
        && !axes.val2.deleted;
    let labels2 = secondary && !axes.val2.deleted && axes.val2.label_pos.as_deref() != Some("none");
    let over_plot = if level2 && labels2 && page {
        auto_layout::labels_above(font)
    } else {
        0.0
    };
    // dispUnitsLbl: turned beside the value labels, 3 pt from the margin and 7 from them.
    let unit = elements::unit_label(&axes.val, locale.vietnamese_names()).filter(|_| val_labels);
    let unit_beside = unit.is_some() && page && !horizontal && !val_high;
    let unit_room = if unit_beside {
        auto_layout::line(font) + 10.1
    } else {
        0.0
    };
    let page_plot = page.then(|| {
        let gap = auto_layout::label_gap(font);
        let vals = if val_labels {
            ticks(label, &scale1, false)
        } else {
            0.0
        };
        if horizontal {
            let mut names = plots
                .iter()
                .flat_map(|(_, s)| s.iter())
                .flat_map(|s| s.cats.iter().cloned());
            let names = if cat_labels {
                widest(label, &mut names).min((r - l) * 0.4) + gap
            } else {
                0.0
            };
            let right = r - vals / 2.0;
            let below = if val_labels { level } else { 0.0 };
            return (
                (right - beside_labels(right - l, names, names_at)).max(look.plot_left),
                t + over_plot,
                right,
                b - below,
            );
        }
        let (left, mut right) = match (val_labels, val_high) {
            (true, true) => (0.0, vals + gap),
            (true, false) => (vals + gap + unit_room, 0.0),
            (false, _) => (0.0, 0.0),
        };
        if labels2 {
            right += ticks(label, &scale2, true) + gap;
        } else if scatter && cat_labels {
            // Half of the last label stands out.
            let last = elements::fmt_tick(xmax, &axes.cat, locale);
            right += text_width(label, &last, font) / 2.0;
        } else if mid_cat && cat_labels {
            let last = cats.last().map_or("", String::as_str);
            right += text_width(label, last, font) / 2.0;
        }
        let below = if cat_labels { room } else { 0.0 };
        let (top, right) = (t + half_label, r - right);
        let mut from = (right - beside_labels(right - l, left, vals_at)).max(look.plot_left);
        if let Some(n) = names.as_ref().filter(|n| n.left > 0.0) {
            // A turned name starts within the chart.
            let part = if mid_cat { 0.0 } else { 0.5 / places as f64 };
            let edge = l - auto_layout::MARGIN + auto_layout::EDGE;
            from = from
                .max((edge + n.left - right * part) / (1.0 - part))
                .min(right - 1.0);
        } else if mid_cat && cat_labels {
            // So does half of the first one where the axis begins at it (measured on areas over
            // dates: 27.1 pt from the edge for a name of 32.8).
            let first = cats.first().map_or("", String::as_str);
            from = from.max((l + text_width(label, first, font) / 2.0).min(right - 1.0));
        }
        (
            from,
            top,
            right,
            top + beside_labels(b - top, below, names_at),
        )
    });
    let far_gap = if page {
        auto_layout::text_gap(font)
    } else {
        3.0
    };
    // Whether the axes have a line; tick marks stand on it.
    let cat_line = !axes.cat.deleted && axes.cat.line.unwrap_or(true);
    let val_line = |o: &bo_model::sheet::AxisOptions| {
        !o.deleted && o.line.unwrap_or(scatter || look.axis_auto)
    };
    let (val_shown, val2_shown) = (val_line(&axes.val), secondary && val_line(&axes.val2));
    let (pl, pt, pr, pb) = if let Some(p) = page_plot {
        p
    } else if classic {
        (
            l + classic_w,
            t,
            r,
            t + beside_labels(b - t, room, names_at),
        )
    } else if horizontal {
        (l + label_w * 1.4, t, r, b - label_h)
    } else if cat_high {
        (l + label_w, t + label_h, r - right_w, b - font * 0.5)
    } else {
        (l + label_w, t + font * 0.5, r - right_w, b - label_h)
    };
    let (pw, ph) = ((pr - pl).max(1.0), (pb - pt).max(1.0));
    // The box of a label under the plot.
    let under = |x0: f64, x1: f64, off: f64| {
        if page {
            let foot = if horizontal { pb } else { pb - names_at * ph };
            let mid = foot + auto_layout::label_middle(font);
            [x0, mid - 0.6 * font, x1, mid + 0.6 * font]
        } else {
            [x0, pb + off, x1, b]
        }
    };
    // On a log axis values at or below the axis minimum (bars from zero) start at the bottom.
    let vpos1 = |v: f64| scale1.pos(v);
    let vpos2 = |v: f64| scale2.pos(v);
    // §21.2.2.145 plot area spPr.
    if let Some(pf) = look.plot_fill {
        out.push(rect(pl, pt, pw, ph, pf));
    }
    // minorGridlines of the value axis, under the major ones.
    let minor = |own: Option<Rgba>| own.map_or((elements::GRID_MINOR, 0.35), |c| (c, 0.75));
    if axes.val.minor_grid {
        let (c, w) = minor(look.own_minor[1]);
        for f in scale1.minor(in_shares(axes.val.minor_unit)) {
            out.push(if horizontal {
                vline(pl + f * pw, pt, pb, c, w)
            } else {
                hline(pl, pr, pb - f * ph, c, w)
            });
        }
    }
    let lift = if page { auto_layout::LIFT * font } else { 0.0 };
    let val_from = out.len();
    // Gridlines + value labels (on a log axis, at each power of the base).
    for tv in scale1.ticks() {
        let v = untf(tv);
        let f = scale1.frac(tv);
        let text = val_text(v);
        if horizontal {
            let x = pl + f * pw;
            if look.val_grid {
                out.push(vline(x, pt, pb, GRID, 0.5));
            }
            if val_labels {
                label(
                    &text,
                    under(x - label_w / 2.0, x + label_w / 2.0, 0.0),
                    Align::Center,
                    font,
                    TEXT,
                    out,
                );
            }
            elements::tick(
                elements::major_tick(&axes.val).filter(|_| val_shown),
                (x, pb),
                true,
                -1.0,
                elements::tick_len(false, font),
                out,
            );
        } else {
            let y = pb - f * ph;
            if look.val_grid {
                out.push(hline(pl, pr, y, GRID, 0.5));
            }
            if val_labels && val_high {
                label(
                    &text,
                    [
                        pr + far_gap,
                        y - label_h / 2.0,
                        r.max(pr + label_w),
                        y + label_h / 2.0,
                    ],
                    Align::Left,
                    font,
                    TEXT,
                    out,
                );
            } else if val_labels {
                let gap = if classic { 0.85 * font } else { far_gap };
                // On a page the labels stand nearer to the edge than the margin.
                let x0 = if page { 0.0 } else { l };
                let y = y - lift;
                label(
                    &text,
                    [
                        x0,
                        y - label_h / 2.0,
                        pl + vals_at * pw - gap,
                        y + label_h / 2.0,
                    ],
                    Align::Right,
                    font,
                    TEXT,
                    out,
                );
            }
            elements::tick(
                elements::major_tick(&axes.val).filter(|_| val_shown),
                (pl + vals_at * pw, y),
                false,
                1.0,
                elements::tick_len(false, font),
                out,
            );
        }
    }
    // minorTickMark of the value axis.
    if val_shown && axes.val.minor_tick.is_some() {
        for f in scale1.minor(in_shares(axes.val.minor_unit)) {
            let (at, along_x, inward) = if horizontal {
                ((pl + f * pw, pb), true, -1.0)
            } else {
                ((pl, pb - f * ph), false, 1.0)
            };
            elements::tick(
                axes.val.minor_tick.as_deref(),
                at,
                along_x,
                inward,
                elements::tick_len(true, font),
                out,
            );
        }
    }
    own_axis(&axes.val, look.own_axes[0], look, out, val_from);
    if let Some(unit) = unit.as_ref().filter(|_| unit_beside) {
        // It ends under the top of the plot (measured: 1.4 em from the labels to its middle).
        let x = pl - auto_layout::label_gap(font) - ticks(label, &scale1, false) - 1.4 * font;
        let half = text_width(label, unit, font) / 2.0;
        let y = pt + 4.3 + half;
        out.push(Command::PushTransform {
            m: [0.0, -1.0, 1.0, 0.0, x as f32, y as f32],
        });
        let place = [-half - font, -label_h / 2.0, half + font, label_h / 2.0];
        label(unit, place, Align::Center, font, TEXT, out);
        out.push(Command::PopTransform);
    } else if let Some(unit) = &unit {
        // Elsewhere in the corner of the plot.
        label(
            unit,
            [pl + 2.0, pt, pl + label_w * 1.5, pt + label_h],
            Align::Left,
            font,
            TEXT,
            out,
        );
    }
    if labels2 && level2 {
        let from = out.len();
        for tv in scale2.ticks() {
            let x = pl + scale2.frac(tv) * pw;
            let len = elements::tick_len(false, font);
            let kind = elements::major_tick(&axes.val2).filter(|_| val2_shown);
            elements::tick(kind, (x, pt), true, 1.0, len, out);
            let mid = pt - auto_layout::ABOVE * font;
            let half = 0.6 * font;
            let place = [x - label_w / 2.0, mid - half, x + label_w / 2.0, mid + half];
            let text = tick_text(scale2.untf(tv), &axes.val2, shares2);
            label(&text, place, Align::Center, font, TEXT, out);
        }
        own_axis(&axes.val2, look.own_axes[1], look, out, from);
    } else if labels2 && !horizontal {
        let from = out.len();
        for tv in scale2.ticks() {
            let y = pb - scale2.frac(tv) * ph;
            if val2_shown {
                let len = elements::tick_len(false, font);
                elements::tick(
                    elements::major_tick(&axes.val2),
                    (pr, y),
                    false,
                    -1.0,
                    len,
                    out,
                );
            }
            label(
                &tick_text(scale2.untf(tv), &axes.val2, shares2),
                [
                    pr + far_gap,
                    y - label_h / 2.0,
                    r.max(pr + label_w),
                    y + label_h / 2.0,
                ],
                Align::Left,
                font,
                TEXT,
                out,
            );
        }
        own_axis(&axes.val2, look.own_axes[1], look, out, from);
    }
    if !cat_line {
    } else if horizontal {
        out.push(vline(pl + zero * pw, pt, pb, AXIS, 0.75));
    } else {
        out.push(hline(pl, pr, pb - zero * ph, AXIS, 0.75));
    }
    // The line of the value axes.
    if val2_shown && (level2 || !horizontal) {
        let from = out.len();
        out.push(if level2 {
            hline(pl, pr, pt, AXIS, 0.75)
        } else {
            vline(pr, pt, pb, AXIS, 0.75)
        });
        own_axis(&axes.val2, look.own_axes[1], look, out, from);
    }
    if val_shown {
        let from = out.len();
        out.push(if horizontal {
            hline(pl, pr, pb, AXIS, 0.75)
        } else {
            vline(pl + vals_at * pw, pt, pb, AXIS, 0.75)
        });
        own_axis(&axes.val, look.own_axes[0], look, out, from);
    }
    // §21.2.2.32 crossBetween `midCat`: lines and areas run from edge to edge, the first and the last
    // category on the sides of the plot.
    let mid = mid_cat && !horizontal && !scatter;
    let cuts = if mid { places - 1 } else { places };
    let slot = if horizontal { ph } else { pw } / cuts as f64;
    let px0 = if mid { pl - slot / 2.0 } else { pl };
    // §21.2.2.100 majorGridlines of the category axis: between the categories (at the X steps of
    // a scatter chart).
    if look.cat_grid {
        if scatter {
            for x in &x_ticks {
                out.push(vline(pl + x_frac(*x) * pw, pt, pb, GRID, 0.5));
            }
        } else {
            for i in 0..=cuts {
                let o = i as f64 * slot;
                out.push(if horizontal {
                    hline(pl, pr, pb - o, GRID, 0.5)
                } else {
                    vline(pl + o, pt, pb, GRID, 0.5)
                });
            }
        }
    }
    // minorGridlines of the category axis: through the middle of each category (at a
    // fifth of the X unit of a scatter chart); majorTickMark between the categories.
    if axes.cat.minor_grid {
        let (c, w) = minor(look.own_minor[0]);
        if scatter {
            let u = axes
                .cat
                .minor_unit
                .filter(|u| *u > 0.0 && (xmax - xmin) / *u <= 600.0)
                .unwrap_or(xstep / 5.0);
            let mut x = xmin + u;
            let mut guard = 0;
            while x < xmax - u * 1e-6 && guard < 600 {
                out.push(vline(pl + x_frac(x) * pw, pt, pb, c, w));
                x += u;
                guard += 1;
            }
        } else {
            for i in 0..cuts {
                let o = (i as f64 + 0.5) * slot;
                out.push(if horizontal {
                    hline(pl, pr, pb - o, c, w)
                } else {
                    vline(pl + o, pt, pb, c, w)
                });
            }
        }
    }
    let marks_from = out.len();
    if cat_line && !scatter {
        // A date axis has its marks where its names are.
        let marks = names.as_ref().and_then(|n| n.marks.as_ref());
        let marked = |i: &usize| marks.is_none_or(|m| m.binary_search(i).is_ok());
        for i in (0..=cuts).filter(marked) {
            let o = i as f64 * slot;
            let (at, along_x, inward) = if horizontal {
                ((pl + zero * pw, pb - o), false, 1.0)
            } else {
                ((pl + o, pb - zero * ph), true, -1.0)
            };
            elements::tick(
                elements::major_tick(&axes.cat).filter(|_| cat_line),
                at,
                along_x,
                inward,
                elements::tick_len(false, font),
                out,
            );
        }
    }
    // Minor marks halve the categories.
    if cat_line && !scatter && axes.cat.minor_tick.is_some() {
        for i in 0..=2 * cuts {
            let o = i as f64 * slot / 2.0;
            let (at, along_x, inward) = if horizontal {
                ((pl + zero * pw, pb - o), false, 1.0)
            } else {
                ((pl + o, pb - zero * ph), true, -1.0)
            };
            let len = elements::tick_len(true, font);
            let kind = axes.cat.minor_tick.as_deref();
            elements::tick(kind, at, along_x, inward, len, out);
        }
    }
    if scatter {
        for &x in &x_ticks {
            let px = pl + x_frac(x) * pw;
            if cat_labels {
                label(
                    &elements::fmt_tick(x, &axes.cat, locale),
                    under(px - label_w / 2.0, px + label_w / 2.0, 1.0),
                    Align::Center,
                    font,
                    TEXT,
                    out,
                );
            }
            elements::tick(
                elements::major_tick(&axes.cat).filter(|_| cat_line),
                (px, pb - zero * ph),
                true,
                -1.0,
                elements::tick_len(false, font),
                out,
            );
        }
    } else if cat_labels {
        // Thin labels out when they would overlap.
        let every = ((label_w * 0.8) / slot).ceil().max(1.0) as usize;
        // Bars thinner than a point: one label per point at most.
        let every_bar = (1.0 / slot).ceil().max(1.0) as usize;
        for (i, c) in cats.iter().enumerate() {
            if horizontal && i % every_bar != 0 {
                continue;
            }
            if horizontal {
                let y = pb - i as f64 * slot - slot;
                label(
                    c,
                    [
                        if page { 0.0 } else { l },
                        y - lift,
                        pl + names_at * pw - far_gap,
                        y + slot - lift,
                    ],
                    Align::Right,
                    font,
                    TEXT,
                    out,
                );
            } else if let Some(n) = names.as_ref().filter(|_| (page || classic) && !cat_high) {
                let foot = pb - names_at * ph;
                // Baseline 1.486 em under the plot in the margins of an unformatted chart.
                let foot = if page {
                    foot
                } else {
                    foot + 1.146 * font - auto_layout::label_middle(font)
                };
                let x = px0 + (i as f64 + 0.5) * slot;
                n.draw(i, (x, foot), font, label, out);
            } else if i % every == 0 {
                let x = px0 + i as f64 * slot;
                // tickLblPos `high`: above the plot.
                let (y0, y1) = if cat_high {
                    (t, pt - 1.0)
                } else {
                    let [_, y0, _, y1] = under(0.0, 0.0, 1.0);
                    (y0, y1)
                };
                label(
                    c,
                    [
                        x - slot * (every as f64 - 1.0) / 2.0,
                        y0,
                        x + slot * (every as f64 + 1.0) / 2.0,
                        y1,
                    ],
                    Align::Center,
                    font,
                    TEXT,
                    out,
                );
            }
        }
    }
    // Names in the middle of the plot stand over the bars that go below the crossing (observed).
    let over = if cat_labels && !scatter && names_at > 1e-6 {
        out.split_off(marks_from)
    } else {
        Vec::new()
    };
    // Lines the file says nothing about are as thin as the axes then are.
    let rule = if look.axis_auto { look.thin } else { 0.75 };
    // The labels of the points stand over the shapes of all series.
    let mut tags: Vec<Command> = Vec::new();
    // Bars first, then areas, lines and scatter on top.
    let mut order: Vec<&(&ChartPlot, Vec<Ser>)> = plots.iter().collect();
    order.sort_by_key(|(p, _)| match p.kind {
        ChartKind::Area => 0,
        ChartKind::Bar => 1,
        _ => 2,
    });
    let nbar_groups = 1.0;
    for (p, ss) in order {
        let vpos = |v: f64| if p.secondary { vpos2(v) } else { vpos1(v) };
        // What stands over flat bars keeps its categories across.
        let horizontal = flat(p);
        let slot = if horizontal { ph } else { pw } / cuts as f64;
        match p.kind {
            ChartKind::Bar => {
                let stacked = stacked_of(p);
                let gap = look.gap / nbar_groups;
                let group = cluster_width(p, slot, gap, ss.len());
                let (bar, pitch) = bar_layout(p, group, ss.len());
                for i in 0..ncat {
                    let total: f64 = ss.iter().map(|s| val(s, i).abs()).sum();
                    let (mut pos, mut neg) = (0.0, 0.0);
                    for (si, s) in ss.iter().enumerate() {
                        let mut v = val(s, i);
                        if percent_of(p) && total > 0.0 {
                            v = v / total * 100.0;
                        }
                        let (from, to) = if stacked {
                            let base = if v >= 0.0 { pos } else { neg };
                            if v >= 0.0 {
                                pos += v;
                            } else {
                                neg += v;
                            }
                            (base, base + v)
                        } else {
                            (floor_v, v)
                        };
                        // Within the plot, whatever the bounds of the axis are.
                        let (a, z) = (vpos(from).clamp(0.0, 1.0), vpos(to).clamp(0.0, 1.0));
                        let (lo, hi) = (a.min(z), a.max(z));
                        let off = spot(i) * slot
                            + (slot - group) / 2.0
                            + if stacked { 0.0 } else { si as f64 * pitch };
                        let c = s.pts.get(i).copied().unwrap_or(s.color);
                        let bx = if horizontal {
                            [pl + lo * pw, pb - off - bar, (hi - lo) * pw, bar]
                        } else {
                            [pl + off, pb - hi * ph, bar, (hi - lo) * ph]
                        };
                        if !s.shown(i) {
                            continue;
                        }
                        look.bar(bx, c, out);
                        // §21.2.2.49 data labels: at the outer end of a clustered bar, centred in
                        // a stacked one.
                        let total = if percent_of(p) { Some(v / 100.0) } else { None };
                        let cat = s.cats.get(i).map_or("", String::as_str);
                        let Some(d) = elements::labels_at(look.labels.as_ref(), s, i) else {
                            continue;
                        };
                        if let Some(text) =
                            elements::label_text(d, &s.name, cat, s.said(i), total, locale)
                        {
                            // §21.2.2.48 dLblPos: `ctr`, inside at the end / the base, else
                            // outside the end (the middle of a stacked bar).
                            let pos = d.pos.as_deref();
                            let inside = matches!(pos, Some("inEnd" | "inBase"));
                            let centre = pos == Some("ctr") || (stacked && !inside);
                            // The end of the bar is away from its base: down / left when negative.
                            let far = (to < from) != (pos == Some("inBase"));
                            // The label's box is 3 pt from the end of the bar it stands at.
                            let half = if horizontal {
                                2.0 * LABEL_GAP + text_width(label, &text, font) / 2.0
                            } else {
                                LABEL_GAP + auto_layout::title_height(font, false) / 2.0
                            };
                            let below = to < from;
                            let (x, y) = match (horizontal, centre, inside) {
                                (_, true, _) => (bx[0] + bx[2] / 2.0, bx[1] + bx[3] / 2.0),
                                (true, _, true) => (
                                    if far {
                                        bx[0] + half
                                    } else {
                                        bx[0] + bx[2] - half
                                    },
                                    bx[1] + bx[3] / 2.0,
                                ),
                                (false, _, true) => (
                                    bx[0] + bx[2] / 2.0,
                                    if far {
                                        bx[1] + bx[3] - half
                                    } else {
                                        bx[1] + half
                                    },
                                ),
                                (true, false, false) => (
                                    if below {
                                        bx[0] - half
                                    } else {
                                        bx[0] + bx[2] + half
                                    },
                                    bx[1] + bx[3] / 2.0,
                                ),
                                (false, false, false) if below => {
                                    (bx[0] + bx[2] / 2.0, bx[1] + bx[3] + half)
                                }
                                // The automatic layout: the baseline 0.66 em over the bar.
                                (false, false, false) if look.classic => {
                                    (bx[0] + bx[2] / 2.0, bx[1] - font)
                                }
                                (false, false, false) => (bx[0] + bx[2] / 2.0, bx[1] - half),
                            };
                            look::put_label(&text, x, y, font, elements::ink(d), label, &mut tags);
                        }
                    }
                }
            }
            ChartKind::Line | ChartKind::Area => {
                let stacked = stacked_of(p);
                // 100 % stacked: each category's values as a share of its total.
                let totals: Vec<f64> = (0..ncat)
                    .map(|i| ss.iter().map(|s| val(s, i).abs()).sum())
                    .collect();
                let share = |s: &Ser, i: usize| {
                    if percent_of(p) && totals[i] > 0.0 {
                        val(s, i) / totals[i] * 100.0
                    } else {
                        val(s, i)
                    }
                };
                let mut base = vec![0.0; ncat];
                for s in ss {
                    let pts: Vec<(f64, f64)> = (0..ncat)
                        .map(|i| {
                            let v = share(s, i) + if stacked { base[i] } else { 0.0 };
                            (px0 + (spot(i) + 0.5) * slot, pb - vpos(v) * ph)
                        })
                        .collect();
                    let floor = |i: usize| {
                        pb - vpos(if stacked {
                            base[i]
                        } else {
                            floor_v.clamp(vmin, vmax)
                        }) * ph
                    };
                    let line_w = s.opts.line_w.unwrap_or(look.line_w);
                    if s.masked() {
                        // Built point by point: each shown point brings the piece of line / area
                        // from the point before it.
                        for i in (1..ncat).filter(|i| s.shown(*i)) {
                            let (a, z) = (pts[i - 1], pts[i]);
                            if p.kind == ChartKind::Area {
                                let segs = vec![
                                    PathSeg::M(a.0 as f32, a.1 as f32),
                                    PathSeg::L(z.0 as f32, z.1 as f32),
                                    PathSeg::L(z.0 as f32, floor(i) as f32),
                                    PathSeg::L(a.0 as f32, floor(i - 1) as f32),
                                    PathSeg::Z,
                                ];
                                look.shape(segs, [pl, pt, pr, pb], s.color, out);
                            } else if !s.opts.no_line {
                                out.push(polyline(&[a, z], s.point(i), line_w));
                            }
                        }
                        if p.kind != ChartKind::Area {
                            for i in (0..ncat).filter(|i| s.shown(*i)) {
                                if !elements::own_markers(s, i, &pts[i..=i], out) {
                                    look.markers(&pts[i..=i], s.mark(i), out);
                                }
                            }
                        }
                    } else if p.kind == ChartKind::Area {
                        let mut segs = Vec::with_capacity(ncat * 2 + 2);
                        for (i, (x, y)) in pts.iter().enumerate() {
                            segs.push(if i == 0 {
                                PathSeg::M(*x as f32, *y as f32)
                            } else {
                                PathSeg::L(*x as f32, *y as f32)
                            });
                        }
                        for i in (0..ncat).rev() {
                            let y = pb
                                - vpos(if stacked {
                                    base[i]
                                } else {
                                    floor_v.clamp(vmin, vmax)
                                }) * ph;
                            segs.push(PathSeg::L(pts[i].0 as f32, y as f32));
                        }
                        segs.push(PathSeg::Z);
                        if look.fill == bo_model::chart_style::SeriesFill::Solid
                            && look.outline.is_none()
                            && !look.shadow
                        {
                            out.push(Command::Path {
                                segs,
                                fill: Some(Paint::Solid { color: s.color }),
                                stroke: None,
                            });
                        } else {
                            look.shape(segs, [pl, pt, pr, pb], s.color, out);
                        }
                    } else {
                        if !s.opts.no_line {
                            elements::series_line(s, 0, &pts, line_w, out);
                        }
                        if !elements::own_markers(s, 0, &pts, out) {
                            for (i, at) in pts.iter().enumerate() {
                                look.markers(&[*at], s.mark(i), out);
                            }
                        }
                    }
                    for (i, (x, y)) in pts.iter().enumerate() {
                        if !s.shown(i) {
                            continue;
                        }
                        let Some(d) = elements::labels_at(look.labels.as_ref(), s, i) else {
                            continue;
                        };
                        let cat = s.cats.get(i).map_or("", String::as_str);
                        if let Some(text) =
                            elements::label_text(d, &s.name, cat, s.said(i), None, locale)
                        {
                            // §21.2.2.48 dLblPos of a line: at the right by default. A label of an
                            // area stands in the middle of its band.
                            let (dx, dy) = if p.kind == ChartKind::Area {
                                (0.0, (floor(i) - y) / 2.0)
                            } else {
                                let pos = d.pos.as_deref().or(Some("r"));
                                label_offset(pos, &text, s.reach(look), font, label)
                            };
                            look::put_label(
                                &text,
                                x + dx,
                                y + dy,
                                font,
                                elements::ink(d),
                                label,
                                &mut tags,
                            );
                        }
                    }
                    if stacked {
                        for (i, b) in base.iter_mut().enumerate() {
                            *b += share(s, i);
                        }
                    }
                }
            }
            ChartKind::Scatter => {
                for s in ss {
                    let xs = xs_of(s);
                    // §21.2.2.162 scatterStyle: a line through the points in the order of the data
                    // unless it says it is not there; an empty point interrupts it.
                    if !s.opts.no_line {
                        let line_w = s.opts.line_w.unwrap_or(look.line_w);
                        let mut run: Vec<(f64, f64)> = Vec::new();
                        for i in 0..=xs.len() {
                            let y = s.vals.get(i).copied().flatten();
                            if let Some((x, y)) = xs.get(i).zip(y).filter(|_| s.shown(i)) {
                                let px = pl + x_frac(*x) * pw;
                                run.push((px, pb - vpos(y) * ph));
                                continue;
                            }
                            if run.len() > 1 {
                                elements::series_line(s, i - run.len(), &run, line_w, out);
                            }
                            run.clear();
                        }
                    }
                    for (i, x) in xs.iter().enumerate() {
                        let Some(y) = s.vals.get(i).copied().flatten() else {
                            continue;
                        };
                        if !s.shown(i) {
                            continue;
                        }
                        let px = pl + x_frac(*x) * pw;
                        let py = pb - vpos(y) * ph;
                        elements::own_markers(s, i, &[(px, py)], out);
                        let Some(d) = elements::labels_at(look.labels.as_ref(), s, i) else {
                            continue;
                        };
                        let cat = s.cats.get(i).map_or("", String::as_str);
                        if let Some(text) = elements::label_text(d, &s.name, cat, y, None, locale) {
                            let pos = d.pos.as_deref().or(Some("r"));
                            let (dx, dy) = label_offset(pos, &text, s.reach(look), font, label);
                            look::put_label(
                                &text,
                                px + dx,
                                py + dy,
                                font,
                                elements::ink(d),
                                label,
                                &mut tags,
                            );
                        }
                    }
                }
            }
            // §21.2.2.20 bubbleChart: circles whose area (§21.2.2.193 sizeRepresents `w`: width)
            // follows the size; the largest is s / (10/3 + s) of the side it goes by across at the
            // scale s: on a page [`Look::bubble_side`], else a little more than the plot's smaller one
            // (measured: 46.8 pt at 50 %, 82.7 at 100 % and 134.4 at 200 % of 358.5 pt).
            ChartKind::Bubble => {
                let max = ss
                    .iter()
                    .flat_map(|s| s.sizes.iter().flatten())
                    .fold(0.0_f64, |m, v| m.max(*v));
                let k = f64::from(p.bubble_scale.unwrap_or(100).min(300)) / 100.0;
                let side = look.bubble_side.unwrap_or(1.054 * pw.min(ph));
                let rmax = side * 0.5 * k / (10.0 / 3.0 + k);
                for s in ss {
                    let xs = xs_of(s);
                    for (i, x) in xs.iter().enumerate() {
                        let Some(y) = s.vals.get(i).copied().flatten() else {
                            continue;
                        };
                        // §21.2.2.182 showNegBubbles is off by default: only sizes above zero show.
                        let size = s.sizes.get(i).copied().flatten().unwrap_or(1.0);
                        if !s.shown(i) || size <= 0.0 {
                            continue;
                        }
                        let share = if max > 0.0 { size / max } else { 1.0 };
                        let radius = rmax * if p.bubble_width { share } else { share.sqrt() };
                        let (px, py) = (pl + x_frac(*x) * pw, pb - vpos(y) * ph);
                        let color = s.pts.get(i).copied().unwrap_or(s.color);
                        out.push(Command::Path {
                            segs: circle(px, py, radius),
                            fill: Some(if p.flag {
                                sphere((px, py), radius, color)
                            } else {
                                Paint::Solid { color }
                            }),
                            stroke: look.outline.map(|color| Stroke {
                                width: look.outline_w as f32,
                                color,
                                dash: vec![],
                                cap: "butt".into(),
                                join: "round".into(),
                            }),
                        });
                        let Some(d) = elements::labels_at(look.labels.as_ref(), s, i) else {
                            continue;
                        };
                        let cat = s.cats.get(i).map_or("", String::as_str);
                        if let Some(text) = elements::label_text(d, &s.name, cat, y, None, locale) {
                            let pos = d.pos.as_deref().or(Some("r"));
                            let (dx, dy) = label_offset(pos, &text, radius, font, label);
                            look::put_label(
                                &text,
                                px + dx,
                                py + dy,
                                font,
                                elements::ink(d),
                                label,
                                &mut tags,
                            );
                        }
                    }
                }
            }
            // §21.2.2.198 stockChart: high–low line per category, close tick to the right, open tick to
            // the left; with up/down bars (§21.2.2.218) a box between open and close (white up, dark
            // down). Series in order (open,) high, low, close.
            ChartKind::Stock => {
                let [first, .., last] = ss.as_slice() else {
                    continue;
                };
                // §21.2.2.75 gapWidth 150 of the up and down bars.
                let half = slot / 5.0;
                for i in 0..ncat {
                    let x = px0 + (spot(i) + 0.5) * slot;
                    let y = |s: &Ser| s.vals.get(i).copied().flatten().map(|v| pb - vpos(v) * ph);
                    // From the highest to the lowest of all series, however many there are.
                    let ends = ss.iter().filter_map(y);
                    let ends = ends.fold(None, |e: Option<(f64, f64)>, y| {
                        Some(e.map_or((y, y), |(a, z)| (a.min(y), z.max(y))))
                    });
                    if let Some((hy, ly)) = ends {
                        out.push(vline(x, hy, ly, STOCK_LINE, rule));
                    }
                    for s in ss {
                        let (Some(y), Some(d)) = (
                            y(s).filter(|_| s.shown(i)),
                            elements::labels_at(look.labels.as_ref(), s, i),
                        ) else {
                            continue;
                        };
                        let cat = s.cats.get(i).map_or("", String::as_str);
                        let text = elements::label_text(d, &s.name, cat, s.said(i), None, locale);
                        if let Some(text) = text {
                            let pos = d.pos.as_deref().or(Some("r"));
                            let (dx, dy) = label_offset(pos, &text, s.reach(look), font, label);
                            let ink = elements::ink(d);
                            look::put_label(&text, x + dx, y + dy, font, ink, label, &mut tags);
                        }
                    }
                    let (oy, cy) = (y(first), y(last));
                    if p.flag {
                        if let (Some(oy), Some(cy)) = (oy, cy) {
                            let up = cy < oy;
                            let (top, h) = (oy.min(cy), (oy - cy).abs().max(0.75));
                            let fill = if up {
                                Rgba(255, 255, 255, 255)
                            } else {
                                STOCK_LINE
                            };
                            out.push(rect(x - half, top, half * 2.0, h, fill));
                            out.push(polyline(
                                &[
                                    (x - half, top),
                                    (x + half, top),
                                    (x + half, top + h),
                                    (x - half, top + h),
                                    (x - half, top),
                                ],
                                TEXT,
                                rule,
                            ));
                            continue;
                        }
                    }
                    // The markers the series have.
                    for s in ss {
                        if let Some(y) = y(s).filter(|_| s.shown(i)) {
                            elements::own_markers(s, i, &[(x, y)], out);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // Middles of the labels of trend lines.
    let mut trend_labels: Vec<f64> = Vec::new();
    // Components (§21.2.2): drop lines, high-low lines, up/down bars, error bars, trend lines.
    for (p, ss) in plots {
        let vpos = |v: f64| if p.secondary { vpos2(v) } else { vpos1(v) };
        let horizontal = flat(p);
        let slot = if horizontal { ph } else { pw } / cuts as f64;
        let x_of = |i: usize| px0 + (spot(i) + 0.5) * slot;
        let cat_like =
            matches!(p.kind, ChartKind::Line | ChartKind::Area | ChartKind::Bar) && !horizontal;
        if cat_like && p.drop_lines {
            for s in ss {
                for (i, v) in s.vals.iter().enumerate() {
                    if let Some(v) = v {
                        out.push(vline(x_of(i), pb - vpos(*v) * ph, pb, AXIS, 0.5));
                    }
                }
            }
        }
        if p.kind == ChartKind::Line && (p.hi_low_lines || p.flag) && ss.len() > 1 {
            for i in 0..ncat {
                let vs: Vec<f64> = ss
                    .iter()
                    .filter_map(|s| s.vals.get(i).copied().flatten())
                    .collect();
                let (Some(lo), Some(hi)) = (
                    vs.iter().copied().reduce(f64::min),
                    vs.iter().copied().reduce(f64::max),
                ) else {
                    continue;
                };
                if p.hi_low_lines {
                    out.push(vline(
                        x_of(i),
                        pb - vpos(hi) * ph,
                        pb - vpos(lo) * ph,
                        TEXT,
                        rule,
                    ));
                }
                // §21.2.2.218 upDownBars between the first and the last series.
                if p.flag {
                    if let (Some(first), Some(last)) = (
                        ss.first().and_then(|s| s.vals.get(i).copied().flatten()),
                        ss.last().and_then(|s| s.vals.get(i).copied().flatten()),
                    ) {
                        let (y0, y1) = (pb - vpos(first) * ph, pb - vpos(last) * ph);
                        let fill = if last >= first {
                            Rgba(255, 255, 255, 255)
                        } else {
                            STOCK_LINE
                        };
                        // §21.2.2.75 gapWidth 150.
                        let w = slot * 0.4;
                        let (top, h) = (y0.min(y1), (y0 - y1).abs().max(0.75));
                        out.push(rect(x_of(i) - w / 2.0, top, w, h, fill));
                        out.push(polyline(
                            &[
                                (x_of(i) - w / 2.0, top),
                                (x_of(i) + w / 2.0, top),
                                (x_of(i) + w / 2.0, top + h),
                                (x_of(i) - w / 2.0, top + h),
                                (x_of(i) - w / 2.0, top),
                            ],
                            TEXT,
                            rule,
                        ));
                    }
                }
            }
        }
        let scatter_plot = matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble);
        for (si, s) in ss.iter().enumerate() {
            // X positions of the points (category centre; the bar's own centre for clustered bars).
            let bar_x = |i: usize| -> f64 {
                if p.kind == ChartKind::Bar && !stacked_of(p) {
                    let group = cluster_width(p, slot, look.gap, ss.len());
                    let (bar, pitch) = bar_layout(p, group, ss.len());
                    pl + spot(i) * slot + (slot - group) / 2.0 + si as f64 * pitch + bar / 2.0
                } else {
                    x_of(i)
                }
            };
            let xs = xs_of(s);
            let px_of = |i: usize| -> f64 {
                if scatter_plot {
                    pl + x_frac(xs[i]) * pw
                } else {
                    bar_x(i)
                }
            };
            // On another series the bars go by the sums.
            let ends = if s.tops.is_empty() { &s.vals } else { &s.tops };
            for e in &s.err_bars {
                // The caps are 4.4 pt wide whatever the bars are.
                let cap = if e.no_end_cap { 0.0 } else { 2.2 };
                let along_x = scatter_plot && e.dir.as_deref() == Some("x");
                let vs: Vec<f64> = if along_x {
                    xs.clone()
                } else {
                    ends.iter().flatten().copied().collect()
                };
                let mean = vs.iter().sum::<f64>() / vs.len().max(1) as f64;
                for (i, v) in ends.iter().enumerate() {
                    let Some(v) = v.filter(|_| s.shown(i)) else {
                        continue;
                    };
                    let v = if along_x { xs[i] } else { v };
                    // Standard-deviation bars sit around the mean of the series.
                    let centre = if e.value_type == "stdDev" { mean } else { v };
                    let (up, down) = err_amounts(e, i, v, &vs);
                    let (hi, lo) = match e.kind.as_str() {
                        "plus" => (centre + up, centre),
                        "minus" => (centre, centre - down),
                        _ => (centre + up, centre - down),
                    };
                    // The bar runs across for values along the X axis.
                    let across = horizontal || along_x;
                    let (from, to, at) = if along_x {
                        let to_px = |x: f64| pl + x_frac(x) * pw;
                        let y = s.vals[i].map_or(pb, |y| pb - vpos(y) * ph);
                        (to_px(lo), to_px(hi), y)
                    } else if horizontal {
                        let group = cluster_width(p, slot, look.gap, ss.len());
                        let (bar, pitch) = bar_layout(p, group, ss.len());
                        let y = pb
                            - spot(i) * slot
                            - (slot - group) / 2.0
                            - if stacked_of(p) {
                                0.0
                            } else {
                                si as f64 * pitch
                            }
                            - bar / 2.0;
                        (pl + vpos(lo) * pw, pl + vpos(hi) * pw, y)
                    } else {
                        (pb - vpos(lo) * ph, pb - vpos(hi) * ph, px_of(i))
                    };
                    let mut stroke = |a: f64, b: f64, at: f64, across: bool| {
                        out.push(if across {
                            hline(a, b, at, TEXT, rule)
                        } else {
                            vline(at, a, b, TEXT, rule)
                        });
                    };
                    stroke(from, to, at, across);
                    // noEndCap.
                    if cap > 0.0 && e.kind != "minus" {
                        stroke(at - cap, at + cap, to, !across);
                    }
                    if cap > 0.0 && e.kind != "plus" {
                        stroke(at - cap, at + cap, from, !across);
                    }
                }
            }
            // The markers stand on the bars.
            if !s.err_bars.is_empty()
                && (p.kind == ChartKind::Line && !stacked(p) || p.kind == ChartKind::Scatter)
            {
                for (i, v) in s.vals.iter().enumerate() {
                    if let Some(v) = v.filter(|_| s.shown(i)) {
                        elements::own_markers(s, i, &[(px_of(i), pb - vpos(v) * ph)], out);
                    }
                }
            }
            for tl in &s.trendlines {
                // The equation of shares is that of parts of one.
                let unit = hundred(percent_of(p));
                let pts: Vec<(f64, f64)> = s
                    .vals
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| {
                        v.map(|v| (if scatter_plot { xs[i] } else { spot(i) + 1.0 }, v / unit))
                    })
                    .collect();
                let Some(fit) = Fit::new(tl, &pts) else {
                    continue;
                };
                let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |(a, z), (x, _)| {
                    (a.min(*x), z.max(*x))
                });
                // forward / backward: the line extended past the data (as far
                // as the plot goes on a category axis).
                let (x0, x1) = if tl.kind == "movingAvg" {
                    (x0, x1)
                } else {
                    let a = x0 - tl.backward.unwrap_or(0.0).max(0.0);
                    let z = x1 + tl.forward.unwrap_or(0.0).max(0.0);
                    if scatter_plot {
                        (a.max(xmin), z.min(xmax))
                    } else {
                        (a.max(0.5), z.min(places as f64 + 0.5))
                    }
                };
                let to_pt = |x: f64, y: f64| {
                    let y = vpos(y * unit);
                    if horizontal {
                        return (pl + y * pw, pb - (x - 0.5) * slot);
                    }
                    let x = if scatter_plot {
                        pl + x_frac(x) * pw
                    } else {
                        px0 + (x - 0.5) * slot
                    };
                    (x, pb - y * ph)
                };
                let curve: Vec<(f64, f64)> = if tl.kind == "movingAvg" {
                    Fit::moving(&pts, tl.order.max(2) as usize)
                        .into_iter()
                        .map(|(x, y)| to_pt(x, y))
                        .collect()
                } else {
                    (0..=60)
                        .map(|k| x0 + (x1 - x0) * f64::from(k) / 60.0)
                        .filter_map(|x| {
                            fit.at(x).filter(|y| y.is_finite()).map(|y| {
                                // Not far out of the plot.
                                let (x, y) = to_pt(x, y);
                                let reach = (0.2 * pw, 0.2 * ph);
                                // A plot squeezed away in a tiny chart has no size.
                                (
                                    x.min(pr + reach.0).max(pl - reach.0),
                                    y.min(pb + reach.1).max(pt - reach.1),
                                )
                            })
                        })
                        .collect()
                };
                let (width, color) = trend_pen(tl, s, look);
                out.push(Command::Path {
                    segs: curve
                        .iter()
                        .enumerate()
                        .map(|(k, (x, y))| {
                            if k == 0 {
                                PathSeg::M(*x as f32, *y as f32)
                            } else {
                                PathSeg::L(*x as f32, *y as f32)
                            }
                        })
                        .collect(),
                    fill: None,
                    stroke: Some(Stroke {
                        width: width as f32,
                        color,
                        // §20.1.10.48 sysDot of round dots.
                        dash: if tl.plain { Vec::new() } else { vec![0.1, 2.9] },
                        cap: "round".into(),
                        join: "round".into(),
                    }),
                });
                // §21.2.2.51 dispEq / §21.2.2.50 dispRSqr near the end of the line.
                let mut lines = Vec::new();
                // A moving average has no equation or R².
                if tl.disp_eq && tl.kind != "movingAvg" {
                    lines.push(fit.equation(locale));
                }
                if tl.disp_r2 && tl.kind != "movingAvg" {
                    lines.push(format!("R^{{2}} = {}", fmt_dec(fit.r2(&pts), 4, locale)));
                }
                if let Some((x, y)) = curve.last().filter(|_| !lines.is_empty()) {
                    // One box, centred on the end of the line and 6 pt left of it (measured on the
                    // six kinds of lines), clear of the labels of the series before.
                    let row = auto_layout::line(font);
                    let half = f64::midpoint(row * lines.len() as f64, LABEL_GAP);
                    let wide = lines
                        .iter()
                        .fold(0.0_f64, |w, t| w.max(formula_width(t, font, label)));
                    let right = x - 2.0 * LABEL_GAP;
                    // At least 6 pt under the upper end of the plot (measured on two exponential
                    // lines that end above it), and not below its lower end (on two that end there).
                    let mut mid = y.min(pb - half).max(pt + 2.0 * LABEL_GAP + half);
                    while let Some(m) = trend_labels
                        .iter()
                        .find(|m: &&f64| (**m - mid).abs() < 2.0 * half)
                    {
                        mid = m - 2.0 * half;
                    }
                    trend_labels.push(mid);
                    for (k, text) in lines.iter().enumerate() {
                        let y = mid - half + f64::midpoint(LABEL_GAP, row) + k as f64 * row;
                        let own = formula_width(text, font, label);
                        let x = right - LABEL_GAP - f64::midpoint(wide, own);
                        draw_formula(text, (x, y), font, label, out);
                    }
                }
            }
        }
    }
    out.extend(over);
    out.extend(tags);
    Some(([pl, pt, pr, pb], ncat))
}

/// The pieces of a formula: text on the line, and exponents (`^{…}`).
fn formula_runs(text: &str) -> impl Iterator<Item = (&str, bool)> {
    text.split("^{").enumerate().flat_map(|(k, part)| {
        let (up, rest) = match part.split_once('}') {
            Some((up, rest)) if k > 0 => (up, rest),
            _ => ("", part),
        };
        [(up, true), (rest, false)]
            .into_iter()
            .filter(|(t, _)| !t.is_empty())
    })
}

/// Size of an exponent against its line.
const EXPONENT: f64 = 2.0 / 3.0;
/// Width of a space in ems.
const SPACE: f64 = 0.23;

fn formula_width(text: &str, font: f64, label: &mut LabelFn<'_>) -> f64 {
    formula_runs(text)
        .map(|(t, up)| run_width(t, if up { font * EXPONENT } else { font }, label))
        .sum()
}

/// Width of a piece of a formula with the spaces at its ends.
fn run_width(t: &str, size: f64, label: &mut LabelFn<'_>) -> f64 {
    text_width(label, t.trim(), size) + (t.len() - t.trim().len()) as f64 * SPACE * size
}

/// Draws a formula from `x` on, centred on `y`.
fn draw_formula(
    text: &str,
    (mut x, y): (f64, f64),
    font: f64,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    for (t, up) in formula_runs(text) {
        let size = if up { font * EXPONENT } else { font };
        let mid = if up { y - 0.27 * font } else { y };
        let w = run_width(t, size, label);
        let lead = (t.len() - t.trim_start().len()) as f64 * SPACE * size;
        label(
            t.trim(),
            [
                x + lead,
                mid - 0.7 * size,
                x + w + 2.0 * font,
                mid + 0.7 * size,
            ],
            Align::Left,
            size,
            TEXT,
            out,
        );
        x += w;
    }
}

/// Error amount of a point (§21.2.2.59 errValType).
fn err_amount(e: &bo_model::sheet::ErrorBars, v: f64, all: &[f64]) -> f64 {
    let n = all.len() as f64;
    let mean = if n > 0.0 {
        all.iter().sum::<f64>() / n
    } else {
        0.0
    };
    // Sample standard deviation (n − 1).
    let sd = if n > 1.0 {
        (all.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0)).sqrt()
    } else {
        0.0
    };
    match e.value_type.as_str() {
        "percentage" => v.abs() * e.value / 100.0,
        "stdDev" => e.value * sd,
        "stdErr" => {
            if n > 0.0 {
                sd / n.sqrt()
            } else {
                0.0
            }
        }
        _ => e.value,
    }
}

/// Error amounts (above, below) of point `i` with value `v`: the custom amounts of a `cust` set
/// (plus / minus), else [`err_amount`] both ways.
fn err_amounts(e: &bo_model::sheet::ErrorBars, i: usize, v: f64, all: &[f64]) -> (f64, f64) {
    if e.value_type == "cust" {
        let at = |pts: &[Option<f64>]| {
            // One amount for every point, or one per point.
            let p = if pts.len() == 1 {
                pts.first()
            } else {
                pts.get(i)
            };
            p.copied().flatten().map_or(0.0, f64::abs)
        };
        return (at(&e.plus), at(&e.minus));
    }
    let d = err_amount(e, v, all);
    (d, d)
}

/// Width of one bar and the distance from one bar of a category to the next, for `n` series
/// sharing a group `group` wide: bars side by side, or overlapping by overlap
/// (percent of a bar; negative = a gap between them).
/// Width of a category's cluster of bars in a category slot `slot` wide: §21.2.2.75 gapWidth
/// is a percentage of one bar's width (measured: two series at 219 % / −27 % in a 242 px
/// slot are 54 px bars, 16 px apart, 118 px between clusters), not of the cluster's.
fn cluster_width(p: &ChartPlot, slot: f64, gap: f64, n: usize) -> f64 {
    let n = n.max(1) as f64;
    let span = if matches!(p.grouping.as_deref(), Some("stacked" | "percentStacked")) {
        1.0
    } else {
        match p.overlap {
            Some(o) => 1.0 + (n - 1.0) * (1.0 - f64::from(o.clamp(-100, 100)) / 100.0),
            None => n,
        }
    };
    slot * span / (span + gap)
}

fn bar_layout(p: &ChartPlot, group: f64, n: usize) -> (f64, f64) {
    let n = n.max(1) as f64;
    if matches!(p.grouping.as_deref(), Some("stacked" | "percentStacked")) {
        return (group, group);
    }
    match p.overlap {
        Some(o) => {
            let step = 1.0 - f64::from(o.clamp(-100, 100)) / 100.0;
            let bar = group / (1.0 + (n - 1.0) * step);
            (bar, bar * step)
        }
        None => (group / n, group / n),
    }
}

/// Lines and down bars of a stock chart (text 1 at 75 %).
const STOCK_LINE: Rgba = Rgba(0x40, 0x40, 0x40, 255);

/// Free space between a data label and what it belongs to.
const LABEL_GAP: f64 = 3.0;

/// Offset of the centre of a data label from its point (§21.2.2.48 dLblPos `t`, `b`, `l`, `r`,
/// `ctr`; above by default), whose marker reaches `reach` points out. The label is a box with the
/// height of a title of its size and 3 pt beside its text (measured on 9 pt labels around 5 pt
/// markers: 12.5 pt up and down, 14.2 pt to the sides of a three-digit one).
fn label_offset(
    pos: Option<&str>,
    text: &str,
    reach: f64,
    font: f64,
    label: &mut LabelFn<'_>,
) -> (f64, f64) {
    let far = reach + LABEL_GAP;
    let up = far + auto_layout::title_height(font, false) / 2.0;
    match pos {
        Some("b") => (0.0, up),
        Some("ctr") => (0.0, 0.0),
        Some(side @ ("l" | "r")) => {
            let x = far + LABEL_GAP + text_width(label, text, font) / 2.0;
            (if side == "l" { -x } else { x }, 0.0)
        }
        _ => (0.0, -up),
    }
}

/// A number with at most `digits` decimals (trailing zeros dropped), in the locale.
fn fmt_dec(v: f64, digits: usize, locale: &Locale) -> String {
    let s = format!("{v:.digits$}");
    let s = if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    };
    if locale.decimal == ',' {
        s.replace('.', ",")
    } else {
        s
    }
}

/// A coefficient of a trend line: five digits from 1 on, four decimals under it, as a power of ten
/// where these show nothing (`12327`, `24.637`, `2.0914`, `0.0119`, `1E-05` measured).
fn fmt_coefficient(v: f64, locale: &Locale) -> String {
    let size = v.abs();
    // The sign takes the place of a decimal: `0.1235`, `-0.123`, `-12.35`; `-1E-04`.
    let places = if v < 0.0 { 3_usize } else { 4 };
    if size > 0.0 && (size < 0.5 / 10f64.powi(places as i32) || size >= 1e6) {
        let ten = size.log10().floor();
        return format!("{:.0}E{ten:+03}", v / 10f64.powf(ten));
    }
    let whole = if size < 1.0 {
        0
    } else {
        size.log10().floor() as usize
    };
    fmt_dec(v, places.saturating_sub(whole), locale)
}

/// The width and the colour of a trend line: thin and black when the file says nothing about it.
fn trend_pen(t: &bo_model::sheet::Trendline, s: &Ser, look: &Look) -> (f64, Rgba) {
    if t.plain {
        (look.thin, Rgba(0, 0, 0, 255))
    } else {
        let Rgba(r, g, b, _) = s.color;
        (1.5, Rgba(r, g, b, 255))
    }
}

/// The name of a trend line without one of its own (§21.2.2.212): its kind and its series.
fn trend_name(t: &bo_model::sheet::Trendline, series: &str, locale: &Locale) -> String {
    let vi = locale.vietnamese_names();
    let pick = |a: &str, b: &str| if vi { a.to_owned() } else { b.to_owned() };
    let kind = match t.kind.as_str() {
        "exp" => pick("Mũ", "Expon."),
        "log" => pick("Log", "Log."),
        "poly" => pick("Đa thức", "Poly."),
        "power" => pick("Lũy thừa", "Power"),
        "movingAvg" if vi => format!("TB trượt {} kỳ", t.order.max(2)),
        "movingAvg" => format!("{} per. Mov. Avg.", t.order.max(2)),
        _ => pick("Tuyến tính", "Linear"),
    };
    format!("{kind} ({series})")
}

/// A fitted trend line (§21.2.2.212 trendlineType).
struct Fit {
    kind: String,
    /// Coefficients: linear / log / exp / power (a, b); polynomial c0..cn.
    c: Vec<f64>,
}

impl Fit {
    fn new(t: &bo_model::sheet::Trendline, pts: &[(f64, f64)]) -> Option<Fit> {
        if pts.len() < 2 {
            return None;
        }
        // intercept: the fit goes through the set value at x = 0.
        let through = t.intercept.filter(|c| c.is_finite());
        let c = match (t.kind.as_str(), through) {
            ("linear", Some(c0)) => elements::fit_through(pts, c0, 1)?,
            ("poly", Some(c0)) => {
                let k = (t.order.clamp(2, 6) as usize).min(pts.len());
                elements::fit_through(pts, c0, k)?
            }
            ("exp", Some(c0)) if c0 > 0.0 => {
                let q: Vec<(f64, f64)> = pts
                    .iter()
                    .filter(|(_, y)| *y > 0.0)
                    .map(|(x, y)| (*x, y.ln()))
                    .collect();
                let c = elements::fit_through(&q, c0.ln(), 1)?;
                vec![c0, c[1]]
            }
            _ => Self::free(t, pts)?,
        };
        Some(Fit {
            kind: t.kind.clone(),
            c,
        })
    }

    /// Coefficients of the least squares fit with a free intercept.
    fn free(t: &bo_model::sheet::Trendline, pts: &[(f64, f64)]) -> Option<Vec<f64>> {
        // Linear fit of (g(x), h(y)) by the LINEST solver: returns (intercept, slope).
        let line = |pts: &[(f64, f64)]| -> Option<(f64, f64)> {
            let x: Vec<Vec<f64>> = pts.iter().map(|(x, _)| vec![*x]).collect();
            let y: Vec<f64> = pts.iter().map(|(_, y)| *y).collect();
            let (m, b) = bo_formula::linear_fit(&x, &y)?;
            Some((b, m[0]))
        };
        let c = match t.kind.as_str() {
            "exp" => {
                let q: Vec<(f64, f64)> = pts
                    .iter()
                    .filter(|(_, y)| *y > 0.0)
                    .map(|(x, y)| (*x, y.ln()))
                    .collect();
                let (a, b) = line(&q)?;
                vec![a.exp(), b]
            }
            "log" => {
                let q: Vec<(f64, f64)> = pts
                    .iter()
                    .filter(|(x, _)| *x > 0.0)
                    .map(|(x, y)| (x.ln(), *y))
                    .collect();
                let (a, b) = line(&q)?;
                vec![a, b]
            }
            "power" => {
                let q: Vec<(f64, f64)> = pts
                    .iter()
                    .filter(|(x, y)| *x > 0.0 && *y > 0.0)
                    .map(|(x, y)| (x.ln(), y.ln()))
                    .collect();
                let (a, b) = line(&q)?;
                vec![a.exp(), b]
            }
            "poly" => {
                let k = (t.order.clamp(2, 6) as usize).min(pts.len() - 1);
                // Polynomial: least squares on the powers x, x², …, xᵏ (LINEST with x^{1,2,…}).
                let x: Vec<Vec<f64>> = pts
                    .iter()
                    .map(|(x, _)| (1..=k).map(|i| x.powi(i as i32)).collect())
                    .collect();
                let y: Vec<f64> = pts.iter().map(|(_, y)| *y).collect();
                let (m, b) = bo_formula::linear_fit(&x, &y)?;
                std::iter::once(b).chain(m).collect()
            }
            "movingAvg" => Vec::new(),
            _ => {
                let (a, b) = line(pts)?;
                vec![a, b]
            }
        };
        Some(c)
    }

    fn at(&self, x: f64) -> Option<f64> {
        let c = &self.c;
        Some(match self.kind.as_str() {
            "exp" => c[0] * (c[1] * x).exp(),
            "log" if x > 0.0 => c[0] + c[1] * x.ln(),
            "power" if x > 0.0 => c[0] * x.powf(c[1]),
            // No value: log / power at x ≤ 0, moving averages (drawn point by point).
            "log" | "power" | "movingAvg" => return None,
            "poly" => c
                .iter()
                .enumerate()
                .map(|(i, k)| k * x.powi(i as i32))
                .sum(),
            _ => c[0] + c[1] * x,
        })
    }

    /// Moving average over `period` points, at each point from the `period`-th.
    fn moving(pts: &[(f64, f64)], period: usize) -> Vec<(f64, f64)> {
        pts.windows(period)
            .map(|w| {
                (
                    w[w.len() - 1].0,
                    w.iter().map(|(_, y)| y).sum::<f64>() / w.len() as f64,
                )
            })
            .collect()
    }

    /// Coefficient of determination of the fit on `pts`: for curves fitted to logarithms the square of the
    /// correlation of the values with the curve (measured: 0.9019 where the logarithms give 0.9245).
    fn r2(&self, pts: &[(f64, f64)]) -> f64 {
        let data: Vec<(f64, f64)> = pts
            .iter()
            .filter_map(|(x, y)| self.at(*x).map(|f| (*y, f)))
            .filter(|(y, f)| y.is_finite() && f.is_finite())
            .collect();
        let n = data.len() as f64;
        if n < 2.0 {
            return 0.0;
        }
        let mean = data.iter().map(|(y, _)| y).sum::<f64>() / n;
        if matches!(self.kind.as_str(), "exp" | "power") {
            let of_fit = data.iter().map(|(_, f)| f).sum::<f64>() / n;
            let sum = |k: &dyn Fn(f64, f64) -> f64| {
                let of = |(y, f): &(f64, f64)| k(y - mean, f - of_fit);
                data.iter().map(of).sum::<f64>()
            };
            let both = sum(&|y, _| y * y) * sum(&|_, f| f * f);
            return if both > 0.0 {
                sum(&|y, f| y * f).powi(2) / both
            } else {
                1.0
            };
        }
        let ss_tot: f64 = data.iter().map(|(y, _)| (y - mean).powi(2)).sum();
        let ss_res: f64 = data.iter().map(|(y, f)| (y - f).powi(2)).sum();
        if ss_tot <= 0.0 {
            1.0
        } else {
            1.0 - ss_res / ss_tot
        }
    }

    /// The equation shown on the chart: `y = 2x + 1`, `y = 3e^{0,5x}` … with its exponents between
    /// `^{` and `}`.
    fn equation(&self, locale: &Locale) -> String {
        let n = |v: f64| fmt_coefficient(v, locale);
        let c = &self.c;
        // Terms that are nothing but rounding are left out.
        let least = 1e-9 * c.iter().fold(0.0_f64, |m, k| m.max(k.abs()));
        // A sum of terms, the first without a plus; a factor of 1 is not written.
        let sum = |terms: &mut dyn Iterator<Item = (f64, String)>| {
            let mut s = String::from("y =");
            let mut first = true;
            for (k, name) in terms.filter(|t| t.0.abs() > least) {
                s.push_str(match (first, k < 0.0) {
                    (true, false) => " ",
                    (true, true) => " -",
                    (false, false) => " + ",
                    (false, true) => " - ",
                });
                // The factor of a logarithm is rounded with its sign: `-1.235ln(x) + 3.4568`.
                let log = name.starts_with("ln");
                let k = n(if log { k } else { k.abs() });
                let k = k.trim_start_matches('-');
                if k != "1" || name.is_empty() || name.starts_with("ln") {
                    s.push_str(k);
                }
                s.push_str(&name);
                first = false;
            }
            if first {
                s.push_str(" 0");
            }
            s
        };
        let power = |i: usize| match i {
            0 => String::new(),
            1 => "x".to_owned(),
            _ => format!("x^{{{i}}}"),
        };
        match self.kind.as_str() {
            "exp" => format!("y = {}e^{{{}x}}", n(c[0]), n(c[1])),
            "log" => sum(&mut [(c[1], "ln(x)".to_owned()), (c[0], String::new())].into_iter()),
            "power" => {
                let up = n(c[1]);
                let up = if up == "1" {
                    "x".to_owned()
                } else {
                    format!("x^{{{up}}}")
                };
                sum(&mut std::iter::once((c[0], up)))
            }
            "movingAvg" => String::new(),
            _ => sum(&mut c.iter().enumerate().rev().map(|(i, k)| (*k, power(i)))),
        }
    }
}

/// Wedge from `a0` sweeping `sw` radians clockwise from 12 o'clock, as cubic Béziers.
fn wedge(cx: f64, cy: f64, r: f64, inner: f64, a0: f64, sw: f64) -> Vec<PathSeg> {
    let pt = |rad: f64, a: f64| (cx + rad * a.sin(), cy - rad * a.cos());
    let arc = |segs: &mut Vec<PathSeg>, rad: f64, from: f64, sweep: f64| {
        let n = (sweep.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0) as usize;
        let d = sweep / n as f64;
        let k = 4.0 / 3.0 * (d / 4.0).tan() * rad;
        for i in 0..n {
            let s = from + d * i as f64;
            let e = s + d;
            let p0 = pt(rad, s);
            let p3 = pt(rad, e);
            let c1 = (p0.0 + k * s.cos(), p0.1 + k * s.sin());
            let c2 = (p3.0 - k * e.cos(), p3.1 - k * e.sin());
            segs.push(PathSeg::C(
                c1.0 as f32,
                c1.1 as f32,
                c2.0 as f32,
                c2.1 as f32,
                p3.0 as f32,
                p3.1 as f32,
            ));
        }
    };
    let mut segs = Vec::new();
    if inner > 0.0 {
        let s = pt(r, a0);
        segs.push(PathSeg::M(s.0 as f32, s.1 as f32));
        arc(&mut segs, r, a0, sw);
        let e = pt(inner, a0 + sw);
        segs.push(PathSeg::L(e.0 as f32, e.1 as f32));
        arc(&mut segs, inner, a0 + sw, -sw);
    } else {
        segs.push(PathSeg::M(cx as f32, cy as f32));
        let s = pt(r, a0);
        segs.push(PathSeg::L(s.0 as f32, s.1 as f32));
        arc(&mut segs, r, a0, sw);
    }
    segs.push(PathSeg::Z);
    segs
}

/// A pie, or a doughnut whose hole is `hole` of the radius (0 = a pie).
/// A pie, or a doughnut with a ring for each series, the first one inside (measured on five).
fn draw_pie(
    rings: &[Ser],
    hole: f64,
    [l, t, r, b]: [f64; 4],
    (look, font, locale): (&Look, f64, &Locale),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let sum = |s: &Ser| -> f64 { s.vals.iter().flatten().map(|v| v.max(0.0)).sum() };
    let Some(s) = rings.last().filter(|_| rings.iter().any(|s| sum(s) > 0.0)) else {
        return;
    };
    // §21.2.2.65 explosion: slices pushed out by a share of the radius (the pie shrinks to fit).
    let ex = f64::from(s.explosion.min(400)) / 100.0;
    let room = rings.iter().fold(0.0_f64, |m, s| {
        m.max(pie_room(s, hole > 0.0, look, (r - l).min(b - t)))
    });
    let inside =
        (0..s.vals.len()).any(|i| elements::labels_at(look.labels.as_ref(), s, i).is_some());
    let (rad, cy) = if look.classic && room == 0.0 {
        // The reference's automatic plot area of a pie (office-22: 123 pt between title and
        // legend → radius 56.1 pt, the centre 56.1 pt under the top); labels in the slices
        // take 0.84 em off the radius (47.7 pt), the centre stays.
        let full = (((r - l) / 2.0).min(0.4555 * (b - t)) / (1.0 + ex)).max(1.0);
        let rad = if inside {
            (full - 0.84 * font).max(1.0)
        } else {
            full
        };
        (rad, t + full * (1.0 + ex))
    } else {
        let rad = ((((r - l).min(b - t) / 2.0 - if look.page { 0.0 } else { 2.0 } - room)
            / (1.0 + ex))
            .max(1.0))
        .max(1.0);
        (rad, f64::midpoint(t, b))
    };
    // Classic margins (6.5 pt left, 11 pt right): the pie at the chart's centre.
    let cx = f64::midpoint(l, r) + if look.classic { 2.25 } else { 0.0 };
    let inner = rad * hole.clamp(0.0, 0.9);
    let ring = (rad - inner) / rings.len() as f64;
    let mut tags = Vec::new();
    for (i, s) in rings.iter().enumerate() {
        let place = Round {
            at: (cx, cy),
            rad: inner + (i + 1) as f64 * ring,
            inner: inner + i as f64 * ring,
            start: 0.0,
        };
        draw_slices(s, place, (look, font, locale), label, (out, &mut tags));
    }
    out.append(&mut tags);
}

/// Room all around a pie for labels that are or may be outside the slices, as those of a doughnut
/// are: an eighth of the radius without them and 1.4 pt, whatever their size and what they say
/// (measured: 94.6 pt are left of 109.7 and 157.0 of 181.05; 153.65 and 158.6 where our layout
/// gives 177.2 and 182.95 without labels; letters of 9, 12, 18 and 9 pt). `across` is the smaller side of the room for the pie.
fn pie_room(s: &Ser, hole: bool, look: &Look, across: f64) -> f64 {
    let labelled =
        |i: usize| elements::labels_at(look.labels.as_ref(), s, i).map(|d| d.pos.as_deref());
    let outside = (0..s.vals.len()).filter_map(labelled).any(|pos| {
        pos == Some("outEnd") || !look.classic && (hole || matches!(pos, None | Some("bestFit")))
    });
    if outside {
        across / 16.0 + 1.4
    } else {
        0.0
    }
}

/// Where a pie is.
#[derive(Clone, Copy)]
struct Round {
    at: (f64, f64),
    rad: f64,
    /// Radius of the hole.
    inner: f64,
    /// Where the first slice begins, clockwise from the top (radians).
    start: f64,
}

/// The slices of a pie or doughnut, and in a list of their own their labels.
fn draw_slices(
    s: &Ser,
    Round {
        at: (cx, cy),
        rad,
        inner,
        start,
    }: Round,
    (look, font, locale): (&Look, f64, &Locale),
    label: &mut LabelFn<'_>,
    (out, tags): (&mut Vec<Command>, &mut Vec<Command>),
) {
    let vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let total: f64 = vals.iter().sum();
    if total <= 0.0 {
        return;
    }
    let ex = f64::from(s.explosion.min(400)) / 100.0;
    let hole = inner > 0.0;
    let mut a = start;
    for (i, v) in vals.iter().enumerate() {
        let sw = v / total * std::f64::consts::TAU;
        if sw <= 0.0 {
            continue;
        }
        let mid = a + sw / 2.0;
        if !s.shown(i) {
            a += sw;
            continue;
        }
        let (ox, oy) = (rad * ex * mid.sin(), -rad * ex * mid.cos());
        let pc = s.pts.get(i).copied().unwrap_or(PALETTE[i % PALETTE.len()]);
        if look.fill == bo_model::chart_style::SeriesFill::Solid
            && look.outline.is_none()
            && !look.shadow
        {
            out.push(Command::Path {
                segs: wedge(cx + ox, cy + oy, rad, inner, a, sw),
                fill: Some(Paint::Solid { color: pc }),
                // Slices without an outline of their own have none.
                stroke: None,
            });
        } else {
            look.shape(
                wedge(cx + ox, cy + oy, rad, inner, a, sw),
                [cx - rad, cy - rad, cx + rad, cy + rad],
                pc,
                out,
            );
        }
        // §21.2.2.49 data labels, §21.2.2.48 dLblPos. Leader lines (§21.2.2.92) go to labels moved
        // from their place only.
        let cat = s.cats.get(i).map_or("", String::as_str);
        let text = elements::labels_at(look.labels.as_ref(), s, i).and_then(|d| {
            elements::label_text(d, &s.name, cat, *v, Some(v / total), locale).map(|t| (d, t))
        });
        if let Some((d, text)) = text {
            let half = (
                0.5 * text_width(label, &text, font),
                0.5 * auto_layout::line(font),
            );
            let (sin, cos) = mid.sin_cos();
            // bestFit: at the end of the slice where that is wide enough, else outside.
            let end = rad - 6.0 - half.0 * sin.abs() - half.1 * cos.abs();
            let fits = sw >= std::f64::consts::PI || 2.0 * end * (sw / 2.0).sin() >= 2.0 * half.0;
            let pos = d.pos.as_deref();
            let best = matches!(pos, None | Some("bestFit")) && !look.classic;
            let (dx, dy) = if hole {
                // A doughnut's labels sit in the middle of its ring.
                let lr = f64::midpoint(rad, inner);
                (lr * sin, lr * cos)
            } else if pos == Some("outEnd") || (best && !fits) {
                // 4 pt from the rim, the box beside the point rather than around it.
                let side = |v: f64, k: f64, half: f64| (k * v).clamp(-1.0, 1.0) * half;
                (
                    (rad + 4.0) * sin + side(sin, 2.9, half.0 + 3.9),
                    (rad + 4.0) * cos + side(cos, 1.5, half.1 + 0.4),
                )
            } else {
                let lr = match pos {
                    Some("ctr") => rad * 0.5,
                    // bestFit of the automatic layout: about 0.7 of the radius (0.68–0.76).
                    None | Some("bestFit") if look.classic => rad * 0.7,
                    _ => end,
                };
                (lr * sin, lr * cos)
            };
            look::put_label(
                &text,
                cx + ox + dx,
                cy + oy - dy,
                font,
                elements::ink(d),
                label,
                tags,
            );
        }
        a += sw;
    }
}

/// Legend entries of a chartex chart.
fn ex_entries(
    p: &ChartPlot,
    ss: &[Ser],
    locale: &Locale,
    color: &ColorFn<'_>,
) -> Vec<(String, Rgba)> {
    let vi = locale.vietnamese_names();
    match p.kind {
        ChartKind::Waterfall => [
            (if vi { "Tăng" } else { "Increase" }, 0),
            (if vi { "Giảm" } else { "Decrease" }, 1),
            (if vi { "Tổng" } else { "Total" }, 2),
        ]
        .iter()
        .map(|(t, i)| {
            // A colour of the series is that of all its bars.
            let own = p.series.first().filter(|s| s.fill.is_some());
            let all = own.and_then(|_| ss.first()).map(|s| s.color);
            ((*t).to_owned(), all.unwrap_or_else(|| color(None, *i)))
        })
        .collect(),
        ChartKind::Treemap | ChartKind::Sunburst => ss
            .first()
            .map(|s| {
                top_groups(s)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (g, _))| (g, extended::varied(color, i)))
                    .collect()
            })
            .unwrap_or_default(),
        // A funnel shows its first series only.
        ChartKind::Funnel => ss
            .iter()
            .take(1)
            .map(|s| (s.name.clone(), s.color))
            .collect(),
        _ => ss.iter().map(|s| (s.name.clone(), s.color)).collect(),
    }
}

/// Top-level groups of a hierarchical series (outermost level), in order, with their point indices.
fn top_groups(s: &Ser) -> Vec<(String, Vec<usize>)> {
    let top = s.levels.last().unwrap_or(&s.cats);
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    // Leaves stand for themselves whatever they are called.
    let grouped = s.levels.len() > 1;
    for (i, g) in top.iter().enumerate() {
        match out.iter_mut().find(|(n, _)| grouped && n == g) {
            Some((_, v)) => v.push(i),
            None => out.push((g.clone(), vec![i])),
        }
    }
    out
}

/// Histogram bins of `vals`: `count:n`, `size:w` or automatic (Scott's normal reference rule).
fn bins(vals: &[f64], style: Option<&str>) -> Vec<(f64, f64, usize)> {
    let (Some(lo), Some(hi)) = (
        vals.iter().copied().reduce(f64::min),
        vals.iter().copied().reduce(f64::max),
    ) else {
        return Vec::new();
    };
    let n = vals.len() as f64;
    let width = match style {
        Some(st) if st.starts_with("count:") => {
            let k: f64 = st[6..].trim().parse().unwrap_or(5.0);
            (hi - lo).max(1e-9) / k.max(1.0)
        }
        Some(st) if st.starts_with("size:") => st[5..].trim().parse().unwrap_or(1.0_f64).max(1e-9),
        _ => {
            let mean = vals.iter().sum::<f64>() / n;
            let squares = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>();
            let sd = (squares / (n - 1.0).max(1.0)).sqrt();
            if sd > 0.0 {
                // Of two digits, as the reference has it (8.2 for 8.213).
                let w = 3.5 * sd / n.cbrt();
                let unit = 10f64.powf(w.log10().floor() - 1.0);
                (w / unit).round() * unit
            } else {
                1.0
            }
        }
    };
    let k = (((hi - lo) / width).ceil() as usize).clamp(1, 200);
    let mut out: Vec<(f64, f64, usize)> = (0..k)
        .map(|i| (lo + width * i as f64, lo + width * (i + 1) as f64, 0))
        .collect();
    for v in vals {
        // Intervals closed on the right: (a, b]; the first one also holds its lower bound.
        let i = (((v - lo) / width).ceil() as usize)
            .saturating_sub(1)
            .min(k - 1);
        out[i].2 += 1;
    }
    out
}

/// Quartiles (exclusive or inclusive method), as used by box & whisker charts.
fn quartiles(sorted: &[f64], inclusive: bool) -> (f64, f64, f64) {
    let q = |p: f64| -> f64 {
        let n = sorted.len() as f64;
        let h = if inclusive {
            (n - 1.0) * p
        } else {
            (n + 1.0) * p - 1.0
        };
        let h = h.clamp(0.0, n - 1.0);
        let (i, f) = (h.floor() as usize, h - h.floor());
        let a = sorted[i];
        let b = sorted[(i + 1).min(sorted.len() - 1)];
        a + (b - a) * f
    };
    (q(0.25), q(0.5), q(0.75))
}

/// Treemap layout of `values` in `rect`, after Bruls, Huizing and van Wijk: a row takes one more value
/// while the cells do not get longer. The reference spreadsheet goes by the mean of the cells' ratios,
/// not by the worst, and finds a cell square that is 1.15 times as high as wide (29 of 30 treemaps of
/// three to seven values in rooms of 197 × 230 to 407 × 190 pt; the worst ratio gives 22).
fn squarify(values: &[f64], [x, y, w, h]: [f64; 4]) -> Vec<[f64; 4]> {
    let total: f64 = values.iter().sum();
    if total <= 0.0 || values.is_empty() {
        return vec![[x, y, 0.0, 0.0]; values.len()];
    }
    let scale = w * h / total;
    let areas: Vec<f64> = values.iter().map(|v| v.max(0.0) * scale).collect();
    let mut out = vec![[0.0; 4]; values.len()];
    let (mut rx, mut ry, mut rw, mut rh) = (x, y, w, h);
    let mut i = 0;
    while i < areas.len() {
        let across = rw >= rh;
        let side = if across { rh } else { rw }.max(1e-9);
        let mean = |row: &[f64]| {
            let thick = row.iter().sum::<f64>() / side;
            let ratios = row.iter().map(|a| {
                let long = a / thick;
                let k = 1.15 * if across { thick / long } else { long / thick };
                k.max(1.0 / k)
            });
            let m = ratios.sum::<f64>() / row.len() as f64;
            if m.is_finite() {
                m
            } else {
                f64::MAX
            }
        };
        let mut j = i + 1;
        while j < areas.len() && mean(&areas[i..=j]) <= mean(&areas[i..j]) {
            j += 1;
        }
        let row = &areas[i..j];
        let s: f64 = row.iter().sum();
        let thick = s / side;
        let mut off = 0.0;
        for (k, a) in row.iter().enumerate() {
            let len = if thick > 0.0 { a / thick } else { 0.0 };
            out[i + k] = if across {
                [rx, ry + off, thick, len]
            } else {
                [rx + off, ry, len, thick]
            };
            off += len;
        }
        if across {
            rx += thick;
            rw -= thick;
        } else {
            ry += thick;
            rh -= thick;
        }
        i = j;
    }
    out
}

/// The light on a bubble with the 3-D effect (§21.2.2.19 bubble3D): brightest up at the left, dark
/// at the rim on the other side (read off a bubble of 31 pt).
fn sphere((x, y): (f64, f64), r: f64, c: Rgba) -> Paint {
    // Paler for bubbles that let the page through, as those of new charts do.
    let clear = f64::from(c.3) / 255.0;
    let stop = |offset: f32, k: f64| {
        let ch = |v: u8| {
            let v = 255.0 - (255.0 - f64::from(v)) * clear;
            (if k > 1.0 {
                v + (255.0 - v) * (k - 1.0)
            } else {
                v * k
            })
            .round() as u8
        };
        bo_render::GradientStop {
            offset,
            color: Rgba(ch(c.0), ch(c.1), ch(c.2), 255),
        }
    };
    Paint::Radial {
        cx: (x - 0.15 * r) as f32,
        cy: (y - 0.35 * r) as f32,
        r: (1.381 * r) as f32,
        stops: vec![
            stop(0.0, 1.83),
            stop(0.075, 1.69),
            stop(0.125, 1.53),
            stop(0.225, 1.2),
            stop(0.275, 1.09),
            stop(0.375, 0.99),
            stop(0.575, 0.87),
            stop(0.725, 0.75),
            stop(0.825, 0.61),
            stop(0.875, 0.59),
            stop(1.0, 0.6),
        ],
    }
}

/// A circle as four cubic Béziers.
fn circle(cx: f64, cy: f64, r: f64) -> Vec<PathSeg> {
    const K: f64 = 0.552_284_75;
    let k = K * r;
    let f = |v: f64| v as f32;
    vec![
        PathSeg::M(f(cx), f(cy - r)),
        PathSeg::C(f(cx + k), f(cy - r), f(cx + r), f(cy - k), f(cx + r), f(cy)),
        PathSeg::C(f(cx + r), f(cy + k), f(cx + k), f(cy + r), f(cx), f(cy + r)),
        PathSeg::C(f(cx - k), f(cy + r), f(cx - r), f(cy + k), f(cx - r), f(cy)),
        PathSeg::C(f(cx - r), f(cy - k), f(cx - k), f(cy - r), f(cx), f(cy - r)),
        PathSeg::Z,
    ]
}

/// The colour of the slice that stands for the second plot of an `ofPieChart`: its own (§21.2.2.52
/// dPt after the last point), else that of one point more; after six the first again, lighter.
fn group_color(p: &ChartPlot, n: usize, color: &ColorFn<'_>) -> Rgba {
    let own = p
        .series
        .first()
        .and_then(|s| s.point_fills.iter().find(|(k, _)| *k == n));
    if let Some((_, c)) = own {
        return color(Some(c), n);
    }
    let Rgba(r, g, b, a) = color(None, n);
    if n < 6 {
        return Rgba(r, g, b, a);
    }
    // §20.1.2.3.34 tint of 75 % (of the light, as measured).
    let tint = |v: u8| {
        let v = (f64::from(v) / 255.0).powf(2.2);
        ((1.0 - (1.0 - v) * 0.75).powf(1.0 / 2.2) * 255.0).round() as u8
    };
    Rgba(tint(r), tint(g), tint(b), a)
}

/// §21.2.2.126 ofPieChart: the main pie with the points of the second plot gathered into one slice,
/// turned so that this slice faces the second plot, and those points as a second pie or a stacked bar
/// beside it. Which points go there follows the chart's `splitType` / `splitPos` / `custSplit`
/// (default: the last third); `secondPieSize` is the size of the second plot against the first.
///
/// Measured on five exports: a radius between two pies, half of one before a bar, which is half as
/// wide as high; both plots together fill the area and stand in its middle; the connecting lines
/// (§21.2.2.166 serLines) touch the second pie, or end at the corners of the bar.
#[allow(clippy::too_many_arguments)]
fn draw_of_pie(
    s: Option<&Ser>,
    bar: bool,
    split: &bo_model::sheet::OfPieSplit,
    other_color: Rgba,
    [l, t, r, b]: [f64; 4],
    (look, font, locale): (&Look, f64, &Locale),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let Some(s) = s else { return };
    let n = s.vals.len();
    if n < 3 {
        let text = (look, font, locale);
        draw_pie(std::slice::from_ref(s), 0.0, [l, t, r, b], text, label, out);
        return;
    }
    let vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let second = split.second(&vals);
    let color_of = |i: usize| s.pts.get(i).copied().unwrap_or(PALETTE[i % PALETTE.len()]);
    let first: Vec<usize> = (0..n).filter(|i| !second[*i]).collect();
    let rest: Vec<usize> = (0..n).filter(|i| second[*i]).collect();
    let sum = |ix: &[usize]| ix.iter().map(|i| vals[*i]).sum::<f64>();
    let other = sum(&rest);
    let total = sum(&first) + other;
    if total <= 0.0 {
        return;
    }
    let part = |ix: &[usize], more: Option<(f64, String, Rgba)>| {
        let mut p = s.clone();
        p.explosion = 0;
        // The labels go with their points; those of the gathered slice are the series'.
        p.opts = elements::SerOpts {
            labels: s.opts.labels.clone(),
            point_labels: ix
                .iter()
                .enumerate()
                .filter_map(|(k, i)| {
                    let own = s.opts.point_labels.iter().find(|(p, _)| p == i)?;
                    Some((k, own.1.clone()))
                })
                .collect(),
            ..elements::SerOpts::default()
        };
        p.hidden = Vec::new();
        p.marks = Vec::new();
        p.cats = ix
            .iter()
            .map(|i| s.cats.get(*i).cloned().unwrap_or_default())
            .collect();
        p.vals = ix.iter().map(|i| Some(vals[*i])).collect();
        p.pts = ix.iter().map(|i| color_of(*i)).collect();
        if let Some((v, name, c)) = more {
            p.vals.push(Some(v));
            p.cats.push(name);
            p.pts.push(c);
        }
        p
    };
    let name = if locale.vietnamese_names() {
        "Khác"
    } else {
        "Other"
    };
    let main = part(&first, Some((other, name.into(), other_color)));
    let labelled = look
        .labels
        .as_ref()
        .is_some_and(|d| matches!(d.pos.as_deref(), None | Some("outEnd" | "bestFit")));
    let room = if labelled { 0.9 * font + 7.0 } else { 0.0 };
    // The parts in radii: two pies with a radius between them, or a pie, half a radius and the bar.
    let size = f64::from(split.second_size.clamp(5, 200)) / 100.0;
    let (gap, across) = if bar { (0.5, size) } else { (1.0, 2.0 * size) };
    let wide = 2.0 + gap + across;
    let rad = ((r - l - 2.0 * room) / wide)
        .min((b - t - 2.0 * room) / (2.0 * size.max(1.0)))
        .max(1.0);
    let cy = f64::midpoint(t, b);
    let cx = f64::midpoint(l, r) - rad * (wide / 2.0 - 1.0);
    // The gathered slice around three o'clock, the first one after it.
    let half = other / total * std::f64::consts::PI;
    let start = std::f64::consts::FRAC_PI_2 + half;
    let text = (look, font, locale);
    let mut tags = Vec::new();
    let place = |at: (f64, f64), rad: f64| Round {
        at,
        rad,
        inner: 0.0,
        start,
    };
    if other <= 0.0 {
        draw_slices(&main, place((cx, cy), rad), text, label, (out, &mut tags));
        out.append(&mut tags);
        return;
    }
    let x = cx + rad * (1.0 + gap);
    let small = rad * size;
    // From the corners of the slice, of a slice wider than half a pie from its top and bottom.
    let half = half.min(std::f64::consts::FRAC_PI_2);
    let from = (cx + rad * half.cos(), rad * half.sin());
    let to = if bar {
        (x, small)
    } else {
        // The tangent from there to the second pie.
        let (dx, dy) = (x + small - from.0, from.1);
        let far = dx.hypot(dy).max(small);
        let turn = (small / far).asin() - dy.atan2(dx);
        (x + small - small * turn.sin(), small * turn.cos())
    };
    for up in [-1.0, 1.0] {
        let line = [(from.0, cy + up * from.1), (to.0, cy + up * to.1)];
        out.push(polyline(&line, AXIS, look.thin));
    }
    draw_slices(&main, place((cx, cy), rad), text, label, (out, &mut tags));
    let sub = part(&rest, None);
    if !bar {
        draw_slices(
            &sub,
            place((x + small, cy), small),
            text,
            label,
            (out, &mut tags),
        );
        out.append(&mut tags);
        return;
    }
    let mut y = cy - small;
    for (k, i) in rest.iter().enumerate() {
        let h = vals[*i] / other * 2.0 * small;
        out.push(rect(x, y, small, h, sub.pts[k]));
        let cat = sub.cats[k].as_str();
        let share = Some(vals[*i] / total);
        let told = elements::labels_at(look.labels.as_ref(), &sub, k).and_then(|d| {
            elements::label_text(d, &s.name, cat, vals[*i], share, locale).map(|t| (d, t))
        });
        if let Some((d, t)) = told {
            let mid = (x + small / 2.0, y + h / 2.0);
            look::put_label(&t, mid.0, mid.1, font, elements::ink(d), label, &mut tags);
        }
        y += h;
    }
    out.append(&mut tags);
}

/// §21.2.2.153 radarChart: one spoke per category, rings at the value steps; `marker` adds point
/// marks, `filled` fills each series' polygon.
#[allow(clippy::too_many_arguments)]
fn draw_radar(
    p: &ChartPlot,
    ss: &Vec<Ser>,
    [l, t, r, b]: [f64; 4],
    (look, font): (&Look, f64),
    locale: &Locale,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let ncat = ss.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    if ncat < 3 {
        return;
    }
    let ext = scales::extent(&[(p, ss)], ncat);
    let (cx, cy) = (f64::midpoint(l, r), f64::midpoint(t, b));
    // A name fits above and below the rim: a line and the gap (4.1 pt at 9 pt, 4.7 at 12),
    // of which 6.4 are in the margin.
    let gap = 2.3 + 0.2 * font;
    let names = auto_layout::line(font) + gap - 6.4;
    let rad = ((r - l).min(b - t) / 2.0 - names).max(4.0);
    let (vmin, vmax, step) = scales::tight_scale(ext.low, ext.high, rad, scales::RING_EM * font)
        .unwrap_or((ext.min, ext.max, ext.max - ext.min));
    let ang =
        |i: usize| -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * i as f64 / ncat as f64;
    let at = |i: usize, v: f64| {
        let k = (v - vmin) / (vmax - vmin) * rad;
        (cx + k * ang(i).cos(), cy + k * ang(i).sin())
    };
    // The texts stand on filled series.
    let mut texts = Vec::new();
    let mut v = vmin;
    let mut guard = 0;
    while v <= vmax + step * 0.5 && guard < 40 {
        let ring: Vec<(f64, f64)> = (0..=ncat).map(|i| at(i % ncat, v)).collect();
        out.push(polyline(&ring, GRID, look.thin));
        let (x, y) = at(0, v);
        let y = y + auto_layout::LIFT * font;
        // Before the first spoke, at the height of the ring (measured: 8.7 points at size 9).
        label(
            &fmt_num(v, locale),
            [
                x - font * 6.0,
                y - font * 0.7,
                x - font * 0.97,
                y + font * 0.7,
            ],
            Align::Right,
            font,
            TEXT,
            &mut texts,
        );
        v += step;
        guard += 1;
    }
    let cats: Vec<String> = (0..ncat)
        .map(|i| {
            ss.iter()
                .find_map(|s| s.cats.get(i).filter(|c| !c.is_empty()).cloned())
                .unwrap_or_else(|| (i + 1).to_string())
        })
        .collect();
    for (i, c) in cats.iter().enumerate() {
        // The spokes are the line of the value axis, which only charts without a format show.
        if look.classic {
            out.push(polyline(&[(cx, cy), at(i, vmax)], AXIS, look.thin));
        }
        // The name begins just outside the ring, beside it; above and below it is centred.
        let (cos, sin) = (ang(i).cos(), ang(i).sin());
        let (x, y) = (cx + (rad + gap) * cos, cy + (rad + gap) * sin);
        let half = 0.7 * font;
        let (rect, side) = if cos.abs() < 1e-6 {
            let y = y + sin * 0.5 * auto_layout::line(font);
            (
                [x - font * 8.0, y - half, x + font * 8.0, y + half],
                Align::Center,
            )
        } else if cos > 0.0 {
            ([x, y - half, x + font * 16.0, y + half], Align::Left)
        } else {
            ([x - font * 16.0, y - half, x, y + half], Align::Right)
        };
        label(c, rect, side, font, TEXT, &mut texts);
    }
    let style = p.style.as_deref().unwrap_or("standard");
    if style != "filled" {
        out.append(&mut texts);
    }
    for s in ss {
        let pts: Vec<(f64, f64)> = (0..ncat)
            .map(|i| at(i, s.vals.get(i).copied().flatten().unwrap_or(vmin)))
            .collect();
        let mut closed = pts.clone();
        closed.push(pts[0]);
        if style == "filled" {
            let mut segs: Vec<PathSeg> = closed
                .iter()
                .enumerate()
                .map(|(i, (x, y))| {
                    if i == 0 {
                        PathSeg::M(*x as f32, *y as f32)
                    } else {
                        PathSeg::L(*x as f32, *y as f32)
                    }
                })
                .collect();
            segs.push(PathSeg::Z);
            out.push(Command::Path {
                segs,
                fill: Some(Paint::Solid { color: s.color }),
                stroke: None,
            });
        }
        if style != "filled" && !s.opts.no_line {
            let w = s.opts.line_w.unwrap_or(look.line_w);
            if s.marks.is_empty() {
                out.push(polyline(&closed, s.color, w));
            } else {
                // The piece that closes the line belongs to the first point.
                for (i, piece) in closed.windows(2).enumerate() {
                    out.push(polyline(piece, s.point((i + 1) % ncat), w));
                }
            }
        }
        if style == "marker" && !elements::own_markers(s, 0, &pts, out) {
            for (i, at) in pts.iter().enumerate() {
                look.markers(&[*at], s.mark(i), out);
            }
        }
    }
    // The labels of the points stand a fifth of the radius further out (measured: 32 pt on 160 and
    // 16.4 on 81.9), whatever dLblPos is.
    for s in ss {
        for (i, v) in s.vals.iter().enumerate() {
            let (Some(v), Some(d)) = (
                v.filter(|_| s.shown(i)),
                elements::labels_at(look.labels.as_ref(), s, i),
            ) else {
                continue;
            };
            let cat = s.cats.get(i).map_or("", String::as_str);
            if let Some(text) = elements::label_text(d, &s.name, cat, v, None, locale) {
                let (x, y) = at(i, v);
                let (dx, dy) = (0.2 * rad * ang(i).cos(), 0.2 * rad * ang(i).sin());
                look::put_label(
                    &text,
                    x + dx,
                    y + dy,
                    font,
                    elements::ink(d),
                    label,
                    &mut texts,
                );
            }
        }
    }
    out.append(&mut texts);
}

#[cfg(test)]
mod tests {
    #[test]
    fn automatic_value_scale_follows_the_desktop_rule() {
        // Data 5 / 7 / 4 (zero included): 0..8 by 1, as the reference draws it.
        assert_eq!(super::auto_scale(0.0, 7.0, None, None), (0.0, 8.0, 1.0));
        assert_eq!(super::auto_scale(4.0, 7.0, None, None), (0.0, 8.0, 1.0));
        assert_eq!(
            super::auto_scale(0.0, 100.0, None, None),
            (0.0, 120.0, 20.0)
        );
        assert_eq!(super::auto_scale(0.0, 50.0, None, None), (0.0, 60.0, 10.0));
        assert_eq!(super::auto_scale(0.0, 47.0, None, None), (0.0, 50.0, 5.0));
        assert_eq!(super::auto_scale(0.0, 95.0, None, None), (0.0, 100.0, 10.0));
        assert_eq!(super::auto_scale(19.0, 23.0, None, None), (0.0, 25.0, 5.0));
        assert_eq!(super::auto_scale(-5.0, 10.0, None, None), (-6.0, 12.0, 2.0));
        assert_eq!(
            super::auto_scale(1000.0, 1300.0, None, None),
            (0.0, 1400.0, 200.0)
        );
        // A narrow band away from zero keeps its own minimum.
        assert_eq!(
            super::auto_scale(100.0, 105.0, None, None),
            (97.0, 106.0, 1.0)
        );
        // Fixed bounds stay.
        assert_eq!(
            super::auto_scale(0.0, 7.0, Some(0.0), Some(10.0)),
            (0.0, 10.0, 2.0)
        );
    }

    #[test]
    fn the_automatic_unit_leaves_room_for_the_labels() {
        // Read from the reference: data maximum, plot height, label size → axis maximum, unit.
        for (hi, ph, font, max, unit) in [
            (19.0, 338.0, 12.0, 20.0, 2.0),
            (4.3, 587.66, 8.0, 5.0, 0.5),
            (4.3, 87.66, 8.0, 5.0, 1.0),
            (4.3, 138.91, 12.0, 5.0, 1.0),
            (4.3, 78.91, 12.0, 6.0, 2.0),
            (4.3, 64.11, 18.0, 5.0, 5.0),
            (47.0, 79.8, 12.0, 60.0, 20.0),
        ] {
            let (lo, top, step) = super::classic_scale(0.0, hi, ph, font).unwrap();
            assert!(
                lo == 0.0 && (top - max).abs() < 1e-9 && (step - unit).abs() < 1e-9,
                "{hi} on {ph} pt at {font} pt: {lo}..{top} by {step}"
            );
        }
    }

    #[test]
    fn a_share_axis_ends_at_the_whole() {
        // Read from the reference: smallest share, plot height, label size → axis, unit.
        for (lo, ph, font, min, unit) in [
            (0.0, 208.91, 12.0, 0.0, 10.0),
            (0.0, 578.91, 12.0, 0.0, 10.0),
            (0.0, 138.91, 12.0, 0.0, 20.0),
            (0.0, 78.91, 12.0, 0.0, 50.0),
            (-54.7, 155.35, 12.0, -60.0, 20.0),
            (-54.7, 95.35, 12.0, -100.0, 50.0),
        ] {
            let (a, b, step) = super::percent_scale(lo, 100.0, ph, font).unwrap();
            assert!(
                (a - min).abs() < 1e-9 && (b - 100.0).abs() < 1e-9 && (step - unit).abs() < 1e-9,
                "{lo} on {ph} pt at {font} pt: {a}..{b} by {step}"
            );
        }
    }

    use super::*;
    use bo_model::sheet::Cell;

    #[test]
    fn a_chart_has_the_colours_of_the_theme() {
        let mut wb = Workbook::default();
        let rgb = |v: u32| Rgba((v >> 16) as u8, (v >> 8) as u8, v as u8, 255);
        assert_eq!(book_color(&wb)(None, 1), PALETTE[1]);
        wb.theme = Some(bo_model::sheet::ThemeColors {
            colors: (0..12).map(|i| format!("0000{i:02X}")).collect(),
            ..Default::default()
        });
        let color = book_color(&wb);
        let scheme = |n: &str| ChartColor::Scheme(n.into());
        assert_eq!(color(None, 0), rgb(4));
        assert_eq!(color(None, 7), rgb(5));
        assert_eq!(color(Some(&scheme("accent6")), 0), rgb(9));
        assert_eq!(color(Some(&scheme("bg1")), 0), rgb(1));
        assert_eq!(
            color(Some(&scheme("accent7")), 0),
            default_color(Some(&scheme("accent7")), 0)
        );
        assert_eq!(color(Some(&ChartColor::Rgb(0x12_3456)), 0), rgb(0x12_3456));
        let grey = ChartColor::SchemeMod("accent6".into(), vec![("lumMod".into(), 50_000)]);
        assert_ne!(color(Some(&grey), 0), rgb(9));
    }

    fn wb() -> Workbook {
        let mut wb = Workbook::new();
        let ws = &mut wb.sheets[0];
        ws.set_cell(0, 0, Cell::new(CellValue::Text("Tỉnh".into())));
        ws.set_cell(0, 1, Cell::new(CellValue::Text("2024".into())));
        ws.set_cell(0, 2, Cell::new(CellValue::Text("2025".into())));
        for (i, (n, a, b)) in [("HN", 10.0, 12.0), ("HUE", 5.0, 4.0), ("DN", 7.0, 9.0)]
            .iter()
            .enumerate()
        {
            let r = i as u32 + 1;
            ws.set_cell(r, 0, Cell::new(CellValue::Text((*n).into())));
            ws.set_cell(r, 1, Cell::new(CellValue::Number(*a)));
            ws.set_cell(r, 2, Cell::new(CellValue::Number(*b)));
        }
        wb
    }

    fn draw(wb: &Workbook, c: &Chart) -> (Vec<Command>, Vec<String>) {
        let mut labels = Vec::new();
        let mut out = Vec::new();
        draw_chart(
            wb,
            0,
            c,
            400.0,
            250.0,
            &Locale::VI_VN,
            &mut |t, _, _, _, _, _| labels.push(t.to_owned()),
            &mut out,
        );
        (out, labels)
    }

    /// The hole of the first doughnut wedge drawn for `c`, as a share of the radius: the first
    /// slice starts at 12 o'clock, so the centre's x is its first point's; its outer arc ends at
    /// (cx + r·sin a, …) and the inner arc starts at (cx + h·sin a, …).
    fn drawn_hole(wb: &Workbook, c: &Chart) -> f64 {
        let (out, _) = draw(wb, c);
        let segs = out
            .iter()
            .find_map(|cmd| match cmd {
                Command::Path {
                    segs,
                    fill: Some(_),
                    ..
                } if segs.len() > 3 => Some(segs),
                _ => None,
            })
            .expect("a wedge");
        let PathSeg::M(cx, _) = segs[0] else {
            panic!("wedge starts with a move")
        };
        let k = segs
            .iter()
            .position(|s| matches!(s, PathSeg::L(..)))
            .expect("inner edge");
        let (PathSeg::C(_, _, _, _, ox, _), PathSeg::L(ix, _)) = (&segs[k - 1], &segs[k]) else {
            panic!("outer arc then inner edge")
        };
        f64::from(ix - cx) / f64::from(ox - cx)
    }

    /// A doughnut inserted from Insert › Charts has a hole of 75 % of the radius (§21.2.2.50
    /// holeSize; black-box: spreadsheet applications insert doughnuts with 75), written as such,
    /// read back and drawn with it; a doughnut without a hole size keeps 50 %.
    #[test]
    fn inserted_doughnut_hole_is_three_quarters() {
        let wb = wb();
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:B4").unwrap(), "doughnut").unwrap();
        insert_look(&mut c, None);
        assert_eq!(c.plots[0].hole_size, Some(INSERT_HOLE_SIZE));
        assert_eq!(INSERT_HOLE_SIZE, 75);
        let xml = bo_xlsx::chart_write::chart_space_xml(&c);
        assert!(xml.contains("<c:holeSize val=\"75\"/>"), "{xml}");
        assert!((drawn_hole(&wb, &c) - 0.75).abs() < 1e-3);
        let mut old = c.clone();
        old.plots[0].hole_size = None;
        assert!(bo_xlsx::chart_write::chart_space_xml(&old).contains("<c:holeSize val=\"50\"/>"));
        assert!((drawn_hole(&wb, &old) - 0.5).abs() < 1e-3);
        // Pies have no hole.
        let pie = new_chart(&wb, 0, CellRange::parse("A1:B4").unwrap(), "pie").unwrap();
        assert_eq!(pie.plots[0].hole_size, None);
    }

    #[test]
    fn a_chart_new_on_a_sheet_has_the_measured_formatting() {
        let wb = wb();
        let all = CellRange::parse("A1:C4").unwrap();
        let mut c = new_chart(&wb, 0, all, "column").unwrap();
        insert_look(&mut c, Some("Title"));
        sheet_look(&mut c);
        let xml = bo_xlsx::chart_write::chart_space_xml(&c);
        for want in [
            r#"sz="1400""#,
            r#"sz="900""#,
            r#"<a:latin typeface="+mn-lt"/>"#,
            r#"<a:schemeClr val="accent2"/>"#,
            r#"<a:schemeClr val="tx1"><a:lumMod val="15000"/><a:lumOff val="85000"/></a:schemeClr>"#,
            r#"<c:majorTickMark val="none"/>"#,
            // The line of the value axis is not drawn.
            "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>",
        ] {
            assert!(xml.contains(want), "{want}: {xml}");
        }
        let mut c = new_chart(&wb, 0, all, "pie").unwrap();
        sheet_look(&mut c);
        assert!(bo_xlsx::chart_write::chart_space_xml(&c).contains(r#"<a:ln w="19050">"#));
    }

    /// Insert › Charts look: several series → placeholder title, legend at the bottom, clustered
    /// columns 219 % apart overlapping −27 %; one named series → its name as the title and no
    /// legend; pies keep a legend for their slices; bars 182 % apart; stacked groups untouched.
    #[test]
    fn inserted_charts_get_the_default_look() {
        let wb = wb();
        let all = CellRange::parse("A1:C4").unwrap();
        let one = CellRange::parse("A1:B4").unwrap();
        let mut c = new_chart(&wb, 0, all, "column").unwrap();
        insert_look(&mut c, Some("Tiêu đề biểu đồ"));
        assert_eq!(c.title.as_deref(), Some("Tiêu đề biểu đồ"));
        assert_eq!(c.legend.as_deref(), Some("b"));
        assert_eq!(
            (c.format.gap_width, c.plots[0].overlap),
            (Some(219), Some(-27))
        );
        let mut c = new_chart(&wb, 0, one, "line").unwrap();
        insert_look(&mut c, Some("Tiêu đề biểu đồ"));
        assert_eq!(
            (c.title.as_deref(), c.legend.as_deref()),
            (Some("2024"), None)
        );
        let mut c = new_chart(&wb, 0, one, "pie").unwrap();
        insert_look(&mut c, None);
        assert_eq!(
            (c.title.as_deref(), c.legend.as_deref()),
            (Some("2024"), Some("b"))
        );
        let mut c = new_chart(&wb, 0, all, "bar").unwrap();
        insert_look(&mut c, None);
        assert_eq!((c.title, c.format.gap_width), (None, Some(182)));
        assert_eq!(c.plots[0].overlap, None);
        let mut c = new_chart(&wb, 0, all, "stackedColumn").unwrap();
        insert_look(&mut c, None);
        assert_eq!((c.format.gap_width, c.plots[0].overlap), (None, None));
        // The written chart part carries the look (§21.2.2.75 gapWidth, §21.2.2.131 overlap).
        let mut c = new_chart(&wb, 0, all, "column").unwrap();
        insert_look(&mut c, None);
        let xml = bo_xlsx::chart_write::chart_space_xml(&c);
        assert!(xml.contains("<c:gapWidth val=\"219\"/><c:overlap val=\"-27\"/>"));
        assert!(xml.contains("<c:legendPos val=\"b\"/>"));
    }

    #[test]
    fn new_chart_detects_headers_and_categories() {
        let wb = wb();
        let c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "column").unwrap();
        assert_eq!(c.plots[0].series.len(), 2);
        let s = &c.plots[0].series[0];
        assert_eq!(s.val_ref.as_deref(), Some("Sheet1!$B$2:$B$4"));
        assert_eq!(s.cat_ref.as_deref(), Some("Sheet1!$A$2:$A$4"));
        assert_eq!(s.name_ref.as_deref(), Some("Sheet1!$B$1"));
        assert_eq!(s.values, vec![Some(10.0), Some(5.0), Some(7.0)]);
        assert_eq!(c.from, CellRef::new(0, 4));
        assert!(c.dirty && c.part.is_empty());
        let (out, labels) = draw(&wb, &c);
        // 2 series × 3 categories of bars (+ background).
        let bars = out
            .iter()
            .filter(|c| matches!(c, Command::FillRect { color, .. } if *color == PALETTE[0] || *color == PALETTE[1]))
            .count();
        assert_eq!(bars, 6 + 2, "bars plus legend swatches");
        assert!(labels.contains(&"HUE".to_owned()) && labels.contains(&"2025".to_owned()));
    }

    #[test]
    fn all_types_draw_and_live_values_follow_cells() {
        let mut wb = wb();
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "line").unwrap();
        c.title = Some("Doanh thu".into());
        c.x_title = Some("Tỉnh".into());
        c.y_title = Some("Tỷ".into());
        for kind in CHART_TYPES {
            set_chart_type(&mut c, kind);
            let (out, labels) = draw(&wb, &c);
            assert!(out.len() > 5, "{kind}");
            assert!(labels.contains(&"Doanh thu".to_owned()));
        }
        set_chart_type(&mut c, "combo");
        assert_eq!(c.plots.len(), 2);
        assert_eq!(c.plots[1].kind, ChartKind::Line);
        wb.sheets[0].set_cell(1, 1, Cell::new(CellValue::Number(99.0)));
        let (_, _, vals) = series_data(&wb, 0, &c.plots[0].series[0], &Locale::VI_VN);
        assert_eq!(vals[0], Some(99.0));
        wb.sheets[0].charts.push(c);
        refresh_caches(&mut wb, &Locale::VI_VN);
        assert_eq!(
            wb.sheets[0].charts[0].plots[0].series[0].values[0],
            Some(99.0)
        );
        for (v, text) in [
            (2.5, "2,5"),
            (5.005, "5,005"),
            (28.0 / 3.0, "9,333333333"),
            (0.000_005, "0,000005"),
            (-0.000_18, "-0,00018"),
            (4.5e43, "4,5E+43"),
            (0.0, "0"),
        ] {
            assert_eq!(fmt_num(v, &Locale::VI_VN), text);
        }
        assert_eq!(nice_step(470.0, 5.0), 100.0);
    }

    fn tl(kind: &str, order: u32) -> bo_model::sheet::Trendline {
        bo_model::sheet::Trendline {
            kind: kind.into(),
            order,
            disp_eq: true,
            disp_r2: true,
            ..bo_model::sheet::Trendline::default()
        }
    }

    // source: data generated from the exact functions (y = 2x + 1, y = 2e^{0.5x}, y = 3 + 2 ln x,
    // y = 4x^{1.5}, y = x² − 2x + 3); ECMA-376 Part 1, §21.2.2.212 trendlineType.
    #[test]
    fn trend_lines_recover_their_functions() {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let pts =
            |f: &dyn Fn(f64) -> f64, xs: &[f64]| xs.iter().map(|x| (*x, f(*x))).collect::<Vec<_>>();
        let lin = pts(&|x| 2.0 * x + 1.0, &[1.0, 2.0, 3.0, 4.0]);
        let f = Fit::new(&tl("linear", 0), &lin).unwrap();
        assert!(close(f.c[0], 1.0) && close(f.c[1], 2.0), "{:?}", f.c);
        assert!(close(f.r2(&lin), 1.0));
        assert_eq!(f.equation(&Locale::VI_VN), "y = 2x + 1");
        let exp = pts(&|x| 2.0 * (0.5 * x).exp(), &[0.0, 1.0, 2.0, 3.0]);
        let f = Fit::new(&tl("exp", 0), &exp).unwrap();
        assert!(close(f.c[0], 2.0) && close(f.c[1], 0.5), "{:?}", f.c);
        assert_eq!(f.equation(&Locale::VI_VN), "y = 2e^{0,5x}");
        // Measured: the sign of an exponent takes the place of a decimal.
        let f = |kind: &str, c: [f64; 2]| {
            let f = Fit {
                kind: kind.into(),
                c: c.to_vec(),
            };
            f.equation(&Locale::EN_US)
        };
        assert_eq!(f("exp", [5.0, -12.34567]), "y = 5e^{-12.35x}");
        assert_eq!(f("exp", [5.0, 12.34567]), "y = 5e^{12.346x}");
        assert_eq!(f("exp", [5.0, -0.000_123_456]), "y = 5e^{-1E-04x}");
        assert_eq!(f("power", [5.4321, -0.123_456]), "y = 5.4321x^{-0.123}");
        assert_eq!(f("log", [3.45678, -1.23456]), "y = -1.235ln(x) + 3.4568");
        assert_eq!(f("linear", [1.98766, -0.012_345]), "y = -0.0123x + 1.9877");
        assert_eq!(f("linear", [0.5, -1_234_567.8]), "y = -1E+06x + 0.5");
        // R² of the reference for curves that are fitted to logarithms.
        let xs = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let ys = [2.1, 3.9, 6.8, 7.2, 11.5, 12.1];
        let data: Vec<(f64, f64)> = xs.into_iter().zip(ys).collect();
        for (kind, want) in [
            ("exp", 0.9019),
            ("power", 0.9624),
            ("log", 0.8998),
            ("linear", 0.9624),
        ] {
            let r2 = Fit::new(&tl(kind, 0), &data).unwrap().r2(&data);
            assert!((r2 - want).abs() < 6e-5, "{kind} {r2}");
        }
        let log = pts(&|x: f64| 3.0 + 2.0 * x.ln(), &[1.0, 2.0, 4.0, 8.0]);
        let f = Fit::new(&tl("log", 0), &log).unwrap();
        assert!(close(f.c[0], 3.0) && close(f.c[1], 2.0), "{:?}", f.c);
        let pow = pts(&|x: f64| 4.0 * x.powf(1.5), &[1.0, 4.0, 9.0]);
        let f = Fit::new(&tl("power", 0), &pow).unwrap();
        assert!(
            (f.c[0] - 4.0).abs() < 1e-9 && (f.c[1] - 1.5).abs() < 1e-9,
            "{:?}",
            f.c
        );
        let poly = pts(&|x| x * x - 2.0 * x + 3.0, &[0.0, 1.0, 2.0, 3.0, 4.0]);
        let f = Fit::new(&tl("poly", 2), &poly).unwrap();
        assert!(
            close(f.c[0], 3.0) && close(f.c[1], -2.0) && close(f.c[2], 1.0),
            "{:?}",
            f.c
        );
        assert_eq!(f.equation(&Locale::EN_US), "y = x^{2} - 2x + 3");
        // Texts of the reference spreadsheet for these points.
        for (kind, ys, want) in [
            ("linear", [1.0, 2.0, 3.0], "y = x"),
            ("linear", [-1.0, -2.0, -3.0], "y = -x"),
            ("linear", [2.0, 4.0, 6.0], "y = 2x"),
            ("linear", [3.0, 2.0, 1.0], "y = -x + 4"),
            ("linear", [5.0, 5.0, 5.0], "y = 5"),
            ("power", [1.0, 2.0, 3.0], "y = x"),
            (
                "linear",
                [12_345.678, 24_691.4, 37_000.1],
                "y = 12327x + 24.637",
            ),
            ("linear", [1.234e-5, 2.51e-5, 3.6e-5], "y = 1E-05x + 8E-07"),
            (
                "linear",
                [0.012_345_6, 0.025, 0.0361],
                "y = 0.0119x + 0.0007",
            ),
        ] {
            let pts: Vec<(f64, f64)> = [1.0, 2.0, 3.0].into_iter().zip(ys).collect();
            let f = Fit::new(&tl(kind, 0), &pts).unwrap();
            assert_eq!(f.equation(&Locale::EN_US), want);
        }
        assert!(Fit::new(&tl("movingAvg", 2), &lin).is_some());
        assert_eq!(
            Fit::moving(&lin, 2),
            vec![(2.0, 4.0), (3.0, 6.0), (4.0, 8.0)]
        );
        assert!(Fit::new(&tl("linear", 0), &lin[..1]).is_none());
    }

    // source: ECMA-376 Part 1, §21.2.2.59 errValType (fixed value, percentage, standard deviation of the
    // series, standard error); sample standard deviation of 2, 4, 4, 4, 5, 5, 7, 9 is √(32/7).
    #[test]
    fn error_bar_amounts() {
        let e = |t: &str, v: f64| bo_model::sheet::ErrorBars {
            kind: "both".into(),
            value_type: t.into(),
            value: v,
            ..bo_model::sheet::ErrorBars::default()
        };
        let all = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0];
        let sd = (32.0_f64 / 7.0).sqrt();
        assert!((err_amount(&e("fixedVal", 1.5), 9.0, &all) - 1.5).abs() < 1e-12);
        assert!((err_amount(&e("percentage", 10.0), 20.0, &all) - 2.0).abs() < 1e-12);
        assert!((err_amount(&e("stdDev", 2.0), 0.0, &all) - 2.0 * sd).abs() < 1e-12);
        assert!((err_amount(&e("stdErr", 0.0), 0.0, &all) - sd / 8.0_f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn components_draw_labels_and_tables() {
        let wb = wb();
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "line").unwrap();
        c.plots[0].series[0].trendlines.push(tl("linear", 0));
        c.plots[0].series[1].err_bars = Some(bo_model::sheet::ErrorBars {
            kind: "both".into(),
            value_type: "fixedVal".into(),
            value: 1.0,
            ..bo_model::sheet::ErrorBars::default()
        });
        c.axes.data_table = true;
        let (_, labels) = draw(&wb, &c);
        // Series HN 10, HUE 5, DN 7 (2024): the R² label is shown; the table repeats the values.
        assert!(labels.iter().any(|l| l == "= 0,3553"), "{labels:?}");
        assert!(labels.iter().any(|l| l.starts_with("y = ")), "{labels:?}");
        assert!(
            labels.iter().filter(|l| *l == "12").count() >= 1,
            "{labels:?}"
        );
        // Logarithmic value axis: labels at the powers of ten.
        let mut c2 = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "column").unwrap();
        c2.axes.log_base = Some(10.0);
        let (_, labels) = draw(&wb, &c2);
        assert!(
            labels.contains(&"1".to_owned()) && labels.contains(&"10".to_owned()),
            "{labels:?}"
        );
        // Secondary axis: the second series' plot gets its own labels at the right.
        let mut c3 = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "combo").unwrap();
        c3.plots[1].secondary = true;
        let (out, _) = draw(&wb, &c3);
        assert!(out.len() > 10);
    }

    #[test]
    fn three_d_chart_types() {
        let wb = wb();
        for kind in [
            "column3D",
            "cylinder3D",
            "bar3D",
            "line3D",
            "stackedArea3D",
            "pie3D",
            "surface3D",
        ] {
            let c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), kind).unwrap();
            assert!(c.plots[0].three_d, "{kind}");
            let v = c.axes.view3d.clone().unwrap();
            // §21.2.2.228: a new pie is tilted 30°, the others seen 15° from above and turned 20°.
            assert_eq!(
                (v.rot_x, v.rot_y),
                if kind == "pie3D" { (30, 0) } else { (15, 20) },
                "{kind}"
            );
            let (out, labels) = draw(&wb, &c);
            assert!(out.len() > 8, "{kind}");
            if kind != "pie3D" {
                assert!(
                    labels.iter().any(|l| l == "HN" || l == "2024"),
                    "{kind}: {labels:?}"
                );
            }
        }
        let c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "column3D").unwrap();
        assert_eq!(c.plots[0].grouping.as_deref(), Some("standard"));
        let c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "pyramid3D").unwrap();
        assert_eq!(c.plots[0].style.as_deref(), Some("pyramid"));
        let mut c = c;
        set_chart_type(&mut c, "column");
        assert!(!c.plots[0].three_d && c.axes.view3d.is_none());
    }

    #[test]
    fn every_chart_type_is_named_back() {
        let wb = wb();
        for kind in CHART_TYPES {
            let c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), kind).unwrap();
            assert_eq!(type_name(&c), *kind);
        }
    }

    /// Labels drawn for `c` with their boxes.
    fn boxed_labels(wb: &Workbook, c: &Chart) -> (Vec<Command>, Vec<(String, [f64; 4])>) {
        let mut labels = Vec::new();
        let mut out = Vec::new();
        draw_chart(
            wb,
            0,
            c,
            400.0,
            250.0,
            &Locale::VI_VN,
            &mut |t, r, _, _, _, _| labels.push((t.to_owned(), r)),
            &mut out,
        );
        (out, labels)
    }

    /// A sheet of sessions: volume, open, high, low, close.
    fn stock_book() -> Workbook {
        let mut wb = Workbook::new();
        let ws = &mut wb.sheets[0];
        for (c, h) in ["Phiên", "KL", "Mở", "Cao", "Thấp", "Đóng"]
            .iter()
            .enumerate()
        {
            ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
        }
        let rows = [
            [1000.0, 20.0, 22.0, 19.0, 21.0],
            [3000.0, 21.0, 23.0, 20.5, 22.5],
            [2000.0, 22.5, 23.0, 20.0, 20.5],
        ];
        for (r, row) in rows.iter().enumerate() {
            let r = r as u32 + 1;
            ws.set_cell(r, 0, Cell::new(CellValue::Text(format!("N{r}"))));
            for (c, v) in row.iter().enumerate() {
                ws.set_cell(r, c as u32 + 1, Cell::new(CellValue::Number(*v)));
            }
        }
        wb
    }

    #[test]
    fn a_price_axis_is_scaled_to_its_data() {
        // source: the automatic value-axis scale (auto_scale) measured on the reference: values
        // 19..23 spread more than a sixth of 23, so the axis starts at 0 (0..25 by 5) for HLC
        // prices as for columns.
        let wb = stock_book();
        let c = new_chart(&wb, 0, CellRange::parse("C1:F4").unwrap(), "stock").unwrap();
        assert_eq!(type_name(&c), "stock");
        let (_, labels) = boxed_labels(&wb, &c);
        let left: Vec<&str> = labels
            .iter()
            .filter(|(_, r)| r[0] < 60.0)
            .map(|(t, _)| t.as_str())
            .collect();
        assert!(
            left.contains(&"0") && left.contains(&"5") && left.contains(&"25"),
            "{left:?}"
        );
        let c = new_chart(&wb, 0, CellRange::parse("C1:F4").unwrap(), "column").unwrap();
        let (_, labels) = boxed_labels(&wb, &c);
        assert!(labels.iter().any(|(t, r)| t == "0" && r[0] < 60.0));
        assert_eq!(auto_scale(19.0, 23.0, None, None), (0.0, 25.0, 5.0));
        assert_eq!(
            auto_scale(0.0, 470.0, None, Some(600.0)),
            (0.0, 600.0, 100.0)
        );
    }

    #[test]
    fn volume_stock_charts_put_prices_on_the_secondary_axis() {
        let wb = stock_book();
        // VOHLC: volume, open, high, low, close with up/down bars.
        let c = new_chart(
            &wb,
            0,
            CellRange::parse("A1:F4").unwrap(),
            "stockVolumeUpDown",
        )
        .unwrap();
        assert_eq!(c.plots.len(), 2);
        assert_eq!(c.plots[0].kind, ChartKind::Bar);
        assert_eq!(c.plots[0].series.len(), 1);
        assert!(!c.plots[0].secondary);
        assert_eq!(c.plots[1].kind, ChartKind::Stock);
        assert!(c.plots[1].secondary && c.plots[1].flag);
        assert_eq!(c.plots[1].series.len(), 4);
        assert_eq!(type_name(&c), "stockVolumeUpDown");
        let (out, labels) = boxed_labels(&wb, &c);
        // Three volume columns in the first series colour.
        let cols = out
            .iter()
            .filter(|c| matches!(c, Command::FillRect { color, .. } if *color == PALETTE[0]))
            .count();
        assert_eq!(cols, 3 + 1, "columns plus the legend swatch");
        // The primary axis counts the volume (up to 3 000), the secondary one at the right the
        // prices: 0 to 25 by 5 (the reference's automatic scale for 19..23).
        assert!(labels.iter().any(|(t, r)| t == "3000" && r[0] < 100.0));
        let right: Vec<&str> = labels
            .iter()
            .filter(|(_, r)| r[0] > 250.0 && r[0] < 360.0)
            .map(|(t, _)| t.as_str())
            .collect();
        assert!(
            ["0", "5", "10", "15", "20", "25"]
                .iter()
                .all(|v| right.contains(v)),
            "{right:?} {labels:?}"
        );
        assert!(!right.contains(&"30"), "{right:?}");
        // Up/down bars: two rising sessions (white boxes), one falling (dark).
        let boxes = out
            .iter()
            .filter(|c| {
                matches!(c, Command::FillRect { color, .. }
                if *color == Rgba(255, 255, 255, 255) || *color == TEXT)
            })
            .count();
        assert!(boxes >= 3, "{boxes}");
        // VHLC: three price series, no bars.
        let mut c2 = c.clone();
        set_chart_type(&mut c2, "stockVolume");
        assert_eq!(c2.plots[1].series.len(), 4, "a type change keeps the data");
        let c3 = new_chart(&wb, 0, CellRange::parse("A1:B4").unwrap(), "stockVolume").unwrap();
        // A single series has no volume column: a plain stock group.
        assert_eq!(type_name(&c3), "stock");
    }

    #[test]
    fn of_pie_splits_choose_the_second_plot() {
        use bo_model::sheet::OfPieSplit;
        let v = [10.0, 17.0, 24.0, 31.0, 38.0, 8.0];
        let split = |t: &str, pos: Option<f64>, custom: Vec<usize>| OfPieSplit {
            split_type: t.into(),
            pos,
            custom,
            ..OfPieSplit::default()
        };
        let idx = |s: &OfPieSplit| -> Vec<usize> {
            s.second(&v)
                .iter()
                .enumerate()
                .filter(|(_, b)| **b)
                .map(|(i, _)| i)
                .collect()
        };
        assert_eq!(idx(&OfPieSplit::default()), vec![4, 5], "auto: last third");
        assert_eq!(idx(&split("pos", Some(3.0), vec![])), vec![3, 4, 5]);
        assert_eq!(idx(&split("val", Some(15.0), vec![])), vec![0, 5]);
        // Shares of 128: 10 → 7.8 %, 8 → 6.25 %, 17 → 13.3 %.
        assert_eq!(idx(&split("percent", Some(10.0), vec![])), vec![0, 5]);
        assert_eq!(idx(&split("cust", None, vec![0, 2])), vec![0, 2]);
        // A split leaving a plot empty falls back to the default.
        assert_eq!(idx(&split("val", Some(1.0), vec![])), vec![4, 5]);
        // Drawing: the bar of the second plot holds the chosen points' colours.
        let mut wb = Workbook::new();
        let ws = &mut wb.sheets[0];
        ws.set_cell(0, 1, Cell::new(CellValue::Text("Giá trị".into())));
        for (r, x) in v.iter().enumerate() {
            let row = r as u32 + 1;
            ws.set_cell(row, 0, Cell::new(CellValue::Text(format!("P{r}"))));
            ws.set_cell(row, 1, Cell::new(CellValue::Number(*x)));
        }
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:B7").unwrap(), "barOfPie").unwrap();
        c.plots[0].of_pie = Some(split("cust", None, vec![0, 2]));
        c.legend = None;
        let (out, _) = draw(&wb, &c);
        let bars: Vec<(f32, Rgba)> = out
            .iter()
            .filter_map(|c| match c {
                Command::FillRect { x, h, color, .. } if *x > 260.0 && *h > 1.0 => {
                    Some((*h, *color))
                }
                _ => None,
            })
            .filter(|(_, c)| *c == PALETTE[0] || *c == PALETTE[2])
            .collect();
        assert_eq!(bars.len(), 2, "{bars:?}");
        // Bar heights in the ratio 10 : 24.
        let (h0, h2) = (bars[0].0, bars[1].0);
        assert!((h0 / h2 - 10.0 / 24.0).abs() < 1e-3, "{h0} {h2}");
    }

    #[test]
    fn extended_charts_have_the_same_text_sizes_everywhere() {
        // Measured: 9 pt labels under a 14 pt title on slides too, whatever the height.
        let wb = wb();
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:B4").unwrap(), "waterfall").unwrap();
        c.format = bo_model::chart_style::ChartFormat::default();
        c.title = Some("T".into());
        for h in [288.0, 378.0] {
            for place in [Place::Slide, Place::Sheet] {
                let (mut title, mut rest) = (0.0, Vec::new());
                draw_chart_masked(
                    &wb,
                    0,
                    &c,
                    576.0,
                    h,
                    &Locale::VI_VN,
                    &|_, _| Rgba(0, 0, 0, 255),
                    place,
                    None,
                    &mut |t, _, _, size, _, _| {
                        if t == "T" {
                            title = size;
                        } else {
                            rest.push(size);
                        }
                    },
                    &mut Vec::new(),
                );
                assert!((title - 14.0).abs() < 1e-6, "{title}");
                assert_ne!(rest, [] as [f64; 0]);
                assert!(rest.iter().all(|s| (s - 9.0).abs() < 1e-6), "{rest:?}");
            }
        }
    }

    #[test]
    fn chartex_data_labels_and_rounded_corners_are_drawn() {
        let wb = wb();
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:B4").unwrap(), "waterfall").unwrap();
        let (_, before) = draw(&wb, &c);
        c.format.data_labels = Some(bo_model::chart_style::DataLabels {
            value: true,
            ..Default::default()
        });
        let (_, after) = draw(&wb, &c);
        // One label per bar: 10, 5 and 7.
        for v in ["10", "5", "7"] {
            let n = |l: &[String]| l.iter().filter(|t| *t == v).count();
            assert_eq!(n(&after), n(&before) + 1, "{v}");
        }
        // Histogram bins: a count label on each column.
        set_chart_type(&mut c, "histogram");
        let (_, with) = draw(&wb, &c);
        c.format.data_labels = None;
        let (_, without) = draw(&wb, &c);
        assert!(with.len() > without.len(), "{with:?}");
        // §21.2.2.156 roundedCorners: the chart area becomes one path with curved corners.
        let mut c = new_chart(&wb, 0, CellRange::parse("A1:C4").unwrap(), "column").unwrap();
        let (square, _) = draw(&wb, &c);
        c.format.rounded = true;
        let (round, _) = draw(&wb, &c);
        let curves = |cmds: &[Command]| {
            cmds.iter()
                .take(2)
                .filter(|c| matches!(c, Command::Path { segs, .. } if segs.iter().filter(|s| matches!(s, PathSeg::C(..))).count() == 4))
                .count()
        };
        assert_eq!(curves(&square), 0);
        assert_eq!(curves(&round), 1);
    }
}
