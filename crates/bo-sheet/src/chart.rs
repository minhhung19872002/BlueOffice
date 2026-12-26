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
mod dense;
mod elements;
#[cfg(test)]
mod elements_tests;
mod legend;
mod look;
mod map;
mod scales;
mod three_d;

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

/// Refreshes the cached values of every chart from its ranges (before saving).
pub fn refresh_caches(wb: &mut Workbook, locale: &Locale) {
    for si in 0..wb.sheets.len() {
        let updated: Vec<Chart> = wb.sheets[si]
            .charts
            .iter()
            .map(|c| {
                let mut c = c.clone();
                for p in &mut c.plots {
                    for s in &mut p.series {
                        let (name, cats, vals) = series_data(wb, si, s, locale);
                        s.name = name;
                        s.categories = cats;
                        s.values = vals;
                        s.err_bars = s.err_bars.as_ref().map(|e| live_err_bars(wb, si, e));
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
            })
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
    let series: Vec<ChartSeries> = chart.plots.drain(..).flat_map(|p| p.series).collect();
    chart.plots = arrange(kind, series);
    view_for_type(chart);
    chart.dirty = true;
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

/// Axis titles added to `c` since it had the titles `had` (under the plot, beside it) get the size
/// of the chart's text, or 10 pt: a title without a size is 18 pt in every application.
pub fn size_axis_titles(c: &mut Chart, had: (bool, bool)) {
    let size = Some(c.format.font_size.unwrap_or(1_000));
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
/// drops it.
pub fn view_for_type(chart: &mut Chart) {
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
///   pie / bar of pie and for a waterfall (increase / decrease / total), at the top for a treemap
///   (its top-level categories); no legend for a single series otherwise;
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
        ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie | ChartKind::Waterfall => {
            Some("b".into())
        }
        ChartKind::Treemap => Some("t".into()),
        _ if series.len() > 1 => Some("b".into()),
        _ => None,
    };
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
        .map(|c| format_cell(wb, c, &Locale::default()).text)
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
    let label_col = |l: usize| {
        if pt.layout == bo_model::sheet::PivotLayout::Compact {
            pt.location.first.col
        } else {
            pt.location.first.col + l as u32
        }
    };
    // Categories: (sheet row, caption, value index) of the innermost lines.
    let mut cur: Vec<String> = vec![String::new(); r_fields];
    let mut cats: Vec<(u32, String, usize)> = Vec::new();
    for (i, it) in pt.row_items.iter().enumerate() {
        let row = top + i as u32;
        let depth = it.items.len().min(r_fields);
        if it.kind.is_empty() {
            if pt.layout == bo_model::sheet::PivotLayout::Compact {
                if it.items.len() <= r_fields && depth > 0 {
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
        let leaf = it.kind.is_empty() && it.items.len() == r_fields + dor;
        if leaf {
            let caption = if r_fields == 0 {
                String::new()
            } else {
                cur.join(" / ")
            };
            let vi = if dor == 1 {
                it.items.last().copied().unwrap_or(0) as usize
            } else {
                0
            };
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
            let (name, cats, vals) = series_data(wb, sheet, s, &Locale::EN_US);
            s.name = name;
            s.values = vals;
            // A category range of several columns holds the levels (outer column first).
            let levels = s
                .cat_ref
                .as_deref()
                .and_then(|f| resolve_ref(wb, sheet, f))
                .filter(|(_, r)| r.cols() > 1)
                .map(|(si, r)| {
                    (r.first.col..=r.last.col)
                        .rev()
                        .map(|c| {
                            (r.first.row..=r.last.row)
                                .map(|row| {
                                    wb.sheets[si]
                                        .cell(row, c)
                                        .map(|cell| format_cell(wb, cell, &Locale::EN_US).text)
                                        .unwrap_or_default()
                                })
                                .collect::<Vec<String>>()
                        })
                        .collect::<Vec<_>>()
                });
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

fn fmt_num(v: f64, locale: &Locale) -> String {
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

/// Data of one plotted series.
struct Ser {
    name: String,
    cats: Vec<String>,
    vals: Vec<Option<f64>>,
    color: Rgba,
    /// Colour of each point (pies, varied colours, `c:dPt`).
    pts: Vec<Rgba>,
    /// In a chart whose only series varies its colours (§21.2.2.227), not a pie: the automatic
    /// colour of each point. A line of its own colour keeps these for its markers.
    marks: Vec<Rgba>,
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
    err_bars: Option<bo_model::sheet::ErrorBars>,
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

    /// The colour of the marker of point `i`.
    fn mark(&self, i: usize) -> Rgba {
        self.marks.get(i).copied().unwrap_or(self.color)
    }

    /// Point `i` is drawn.
    fn shown(&self, i: usize) -> bool {
        !self.hidden.get(i).copied().unwrap_or(false)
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
        let Rgba(r, g, b, a) = default_color(Some(&ChartColor::Scheme(name.clone())), i);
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
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| AUTO_TITLE.to_owned()),
        _ => AUTO_TITLE.to_owned(),
    })
}

/// Is `text`, drawn at `size` points, a bold title of the chart or of an axis? The same words in a
/// legend or beside an axis have another size or are not centred.
pub fn is_bold_title(chart: &Chart, text: &str, align: Align, size: f64) -> bool {
    if !matches!(align, Align::Center) {
        return false;
    }
    let sized = |s: u32| (size - (f64::from(s) / 100.0).clamp(5.0, 48.0)).abs() < 0.01;
    let f = &chart.format;
    if f.title_bold
        && f.title_size.is_none_or(sized)
        && shown_title(chart).is_some_and(|t| t == text)
    {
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
    .any(|(t, o)| o.title_bold && *t == Some(text) && sized(o.title_size.unwrap_or(1_800)))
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
    draw_chart_with(
        wb,
        sheet,
        chart,
        w,
        h,
        locale,
        &book_color(wb),
        true,
        label,
        out,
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
    // Extended charts (waterfall, funnel, treemap…) keep narrow margins and their plot right under
    // the title on a page as well (measured).
    let extended = chart.plots.first().is_some_and(|p| p.kind.is_ex());
    if extended {
        look.extended(fmt, place == Place::Sheet);
    } else {
        look.automatic(fmt, framed, wb.theme.as_ref().and_then(|t| t.line_w));
    }
    look.classic = framed && !extended && fmt.unformatted();
    look.page = place != Place::Sheet && !extended && !look.classic;
    look.slide = place == Place::Slide;
    let ink = look.text;
    let mut text = |t: &str, r: [f64; 4], a: Align, size: f64, c: Rgba, out: &mut Vec<Command>| {
        let c = if c == TEXT { ink.unwrap_or(c) } else { c };
        label(t, r, a, size, c, out);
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
        let end = auto_layout::EDGE + auto_layout::title_height(ts);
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
            let (name, cats, vals) = series_data(wb, sheet, s, locale);
            let own = if p.kind == ChartKind::Line {
                s.line.as_ref().or(s.fill.as_ref())
            } else {
                s.fill.as_ref().or(s.line.as_ref())
            };
            let c = color(own, idx);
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
            let cats = match s.levels.first() {
                Some(inner) if matches!(p.kind, ChartKind::Treemap | ChartKind::Sunburst) => {
                    inner.clone()
                }
                _ => cats,
            };
            let cats = shown_categories(cats, chart, &p.kind, locale);
            let hidden =
                mask.map_or_else(Vec::new, |m| (0..vals.len()).map(|i| !m(idx, i)).collect());
            let mut opts = elements::SerOpts::of(s);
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
                color: c,
                marks: if varies && !pie_like(&p.kind) {
                    (0..pts.len()).map(|i| color(None, i)).collect()
                } else {
                    Vec::new()
                },
                pts,
                sizes: s.sizes.clone(),
                explosion: s.explosion,
                levels: s.levels.clone(),
                subtotals: s.subtotals.clone(),
                trendlines: s.trendlines.clone(),
                err_bars: s.err_bars.as_ref().map(|e| live_err_bars(wb, sheet, e)),
                hidden,
                opts,
            });
            idx += 1;
        }
        plots.push((p, v));
    }
    dense::thin(&mut plots);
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
    let bands = if surface {
        plots
            .first()
            .map(|(_, s)| surface_bands(s))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let ex = plots
        .first()
        .filter(|(p, _)| p.kind.is_ex())
        .map(|(p, s)| (*p, s));
    // Legend (right or bottom).
    let plain = |(name, color): (String, Rgba)| legend::Entry {
        name,
        color,
        line: None,
        point: 0,
    };
    let entries: Vec<legend::Entry<'_>> = if let Some((p, ss)) = ex {
        ex_entries(p, ss, locale, color)
            .into_iter()
            .map(plain)
            .collect()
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
        bands
            .iter()
            .enumerate()
            .map(|(i, (a, b))| {
                plain((
                    format!("{}–{}", fmt_num(*a, locale), fmt_num(*b, locale)),
                    color(None, i),
                ))
            })
            .collect()
    } else {
        // Series, then the trend lines with a name of their own (name).
        let on: Vec<(&ChartPlot, &Vec<Ser>)> = plots.iter().map(|(p, s)| (*p, s)).collect();
        let mut all = legend::series(&on, chart.legend.as_deref(), look);
        all.extend(plots.iter().flat_map(|(_, s)| {
            s.iter().flat_map(|s| {
                s.trendlines
                    .iter()
                    .filter_map(|t| t.name.clone().filter(|n| !n.is_empty()))
                    .map(|name| legend::Entry {
                        name,
                        color: s.color,
                        line: Some((1.5, None)),
                        point: 0,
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
    if look.classic {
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
        p.three_d
            && matches!(
                p.kind,
                ChartKind::Bar
                    | ChartKind::Line
                    | ChartKind::Area
                    | ChartKind::Pie
                    | ChartKind::Surface
            )
    });
    if let Some((p, ss)) = solid.filter(|_| pie || surface) {
        let view = chart
            .axes
            .view3d
            .clone()
            .unwrap_or_else(|| bo_model::sheet::View3D::new_chart(pie));
        three_d::draw(
            p,
            ss,
            &view,
            [left0, top, right, bottom],
            font,
            locale,
            color,
            label,
            out,
        );
        return;
    }
    if let Some((p, ss)) = ex {
        draw_ex(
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
                    area,
                    out,
                );
            } else {
                draw_pie(
                    s.first(),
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
    if surface {
        if let Some((_, ss)) = plots.first() {
            draw_surface(
                ss,
                &bands,
                [left0, top, right, bottom],
                font,
                color,
                label,
                out,
            );
        }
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
            auto_layout::title_height(size)
        } else {
            size * 1.6
        };
        (size, room)
    };
    let mut left = left0;
    if let Some(t) = chart.x_title.as_deref().filter(|t| !t.is_empty()) {
        let (size, th) = axis_title(under);
        label(
            t,
            [left, bottom - th, right, bottom],
            Align::Center,
            size,
            TEXT,
            out,
        );
        bottom -= th + gap.1;
    }
    if let Some(t) = chart.y_title.as_deref().filter(|t| !t.is_empty()) {
        let (size, th) = axis_title(beside);
        let (cx, cy) = (left + th / 2.0, f64::midpoint(top, bottom));
        out.push(Command::PushTransform {
            m: [0.0, -1.0, 1.0, 0.0, cx as f32, cy as f32],
        });
        let half = (bottom - top) / 2.0;
        label(
            t,
            [-half, -th / 2.0, half, th / 2.0],
            Align::Center,
            size,
            TEXT,
            out,
        );
        out.push(Command::PopTransform);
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
        let (cx, cy) = (right - th / 2.0, f64::midpoint(top, bottom));
        out.push(Command::PushTransform {
            m: [0.0, -1.0, 1.0, 0.0, cx as f32, cy as f32],
        });
        let half = (bottom - top) / 2.0;
        label(
            t,
            [-half, -th / 2.0, half, th / 2.0],
            Align::Center,
            size,
            TEXT,
            out,
        );
        out.push(Command::PopTransform);
        right -= th + gap.0;
    }
    if let Some((p, ss)) = solid {
        let view = chart
            .axes
            .view3d
            .clone()
            .unwrap_or_else(|| bo_model::sheet::View3D::new_chart(false));
        three_d::draw(
            p,
            ss,
            &view,
            [left, top, right, bottom],
            font,
            locale,
            color,
            label,
            out,
        );
        return;
    }
    // §21.2.2.54 dTable: a table of the values under the plot.
    let table_rows = if chart.axes.data_table {
        plots.iter().map(|(_, s)| s.len()).sum::<usize>() + 1
    } else {
        0
    };
    let table_h = table_rows as f64 * font * 1.6;
    let plot_bottom = bottom - table_h;
    let geo = draw_xy(
        &plots,
        [left, top, right, plot_bottom],
        font,
        locale,
        &chart.axes,
        look,
        label,
        out,
    );
    if let Some((pl, pr, n)) = geo.filter(|_| table_rows > 0) {
        // A reversed category axis reverses the table's columns with it.
        let horizontal = plots
            .iter()
            .all(|(p, _)| p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar"));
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
            data_table(
                &plots,
                [left, plot_bottom, right, bottom],
                (pl, pr, n),
                (font, !chart.axes.table_no_keys),
                locale,
                label,
                out,
            );
        });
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

/// §21.2.2.54 dTable: one row per series under the categories, with grid lines.
#[allow(clippy::too_many_arguments)]
fn data_table(
    plots: &[(&ChartPlot, Vec<Ser>)],
    [l, t, _r, b]: [f64; 4],
    (pl, pr, n): (f64, f64, usize),
    (font, keys): (f64, bool),
    locale: &Locale,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let row = font * 1.6;
    let slot = (pr - pl) / n.max(1) as f64;
    let series: Vec<&Ser> = plots.iter().flat_map(|(_, s)| s.iter()).collect();
    let mut y = t + row;
    out.push(hline(l, pr, y, GRID, 0.5));
    for s in series {
        // showKeys: the legend key beside the series name.
        if keys {
            out.push(rect(
                l + 2.0,
                y + row * 0.3,
                font * 0.8,
                font * 0.8,
                s.color,
            ));
        }
        label(
            &s.name,
            [
                l + if keys { font * 1.1 } else { 2.0 },
                y,
                pl - 2.0,
                y + row,
            ],
            Align::Left,
            font,
            TEXT,
            out,
        );
        for i in 0..n {
            if let Some(v) = s.vals.get(i).copied().flatten() {
                let x = pl + i as f64 * slot;
                label(
                    &fmt_num(v, locale),
                    [x, y, x + slot, y + row],
                    Align::Center,
                    font,
                    TEXT,
                    out,
                );
            }
        }
        y += row;
        out.push(hline(l, pr, y.min(b), GRID, 0.5));
    }
    for i in 0..=n {
        out.push(vline(pl + i as f64 * slot, t, y.min(b), GRID, 0.5));
    }
}

/// Draws the axes and plots of a category / XY chart; returns the plot's left and right edges and the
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
) -> Option<(f64, f64, usize)> {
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
    mirrored(m, label, out, &mut |label, out| {
        geo = draw_xy_plain(plots, area, font, locale, axes, look, label, out);
    });
    geo.map(|(pl, pr, n)| match m.x {
        Some(sum) => (sum - pr, sum - pl, n),
        None => (pl, pr, n),
    })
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
    fit_unit(pa, pb, excel_unit(pb - pa), ph, font)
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
    fit_unit(lo, hi, excel_unit(hi - lo), ph, font)
}

/// The bounds and the unit, from `step` on, that leave a label line between the gridlines.
fn fit_unit(pa: f64, pb: f64, mut step: f64, ph: f64, font: f64) -> Option<(f64, f64, f64)> {
    for _ in 0..40 {
        let (l, h) = ((pa / step).floor() * step, (pb / step).ceil() * step);
        if ph * step / (h - l) >= VALUE_LINE_EM * font || (h - l) / step <= 1.0 {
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
    let mut tmp = Vec::new();
    label(
        text,
        [0.0, 0.0, MEASURE, size * 2.0],
        Align::Right,
        size,
        TEXT,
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
    let key_w = |i: usize| {
        if entries[i].line.is_some() {
            legend::LINE_TEXT
        } else {
            0.72 * f
        }
    };
    let mut put = |i: usize, x: f64, base: f64, out: &mut Vec<Command>| {
        let e = &entries[i];
        let over = if e.line.is_some() { 0.31 } else { 0.35 };
        legend::key(e, (x, base - over * f), 0.5 * f, (look, f), out);
        // A centred label box: its middle 0.34 em above the baseline.
        let mid = base - 0.34 * f;
        let tx = x + key_w(i);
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
        let total = widths
            .iter()
            .enumerate()
            .map(|(i, wi)| key_w(i) + wi)
            .sum::<f64>()
            + 0.85 * f * (entries.len() as f64 - 1.0);
        let mut x = (w - total) / 2.0 + 1.8;
        let base = if pos == "b" {
            h - (8.6 + 0.22 * f)
        } else {
            t + 0.706 * f
        };
        for (i, wi) in widths.iter().enumerate() {
            put(i, x, base, out);
            x += key_w(i) + wi + 0.85 * f;
        }
        let band = 1.314 * f + 9.84;
        if pos == "b" {
            b = b.min(h - band);
        } else {
            t += band;
        }
    } else {
        let lw = (0..entries.len())
            .map(|i| key_w(i) + widths[i])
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
) -> Option<(f64, f64, usize)> {
    let scatter = plots
        .iter()
        .all(|(p, _)| matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble));
    let horizontal = plots
        .iter()
        .all(|(p, _)| p.kind == ChartKind::Bar && p.bar_dir.as_deref() == Some("bar"));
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
    let shares = plots.iter().any(|(p, _)| !p.secondary)
        && plots
            .iter()
            .filter(|(p, _)| !p.secondary)
            .all(|(p, _)| percent_of(p));
    let in_shares = |v: Option<f64>| v.map(|v| if shares { v * 100.0 } else { v });
    let val_text = |v: f64| {
        if shares {
            elements::fmt_share(v, &axes.val, locale)
        } else {
            elements::fmt_tick(v, &axes.val, locale)
        }
    };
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
    let ph = if look.page {
        b - auto_layout::labels_below(font) - t - auto_layout::half_label(font)
    } else {
        b - (1.486 * font + 8.66) - t
    }
    .max(1.0);
    // The width of the whole chart, for labels side by side.
    let whole = r - l
        + match (look.page, look.classic) {
            (true, _) => 2.0 * auto_layout::MARGIN,
            // The margins of a sheet's chart, 6.5 pt left and 11 pt right.
            (_, true) => 17.5,
            _ => 12.0,
        };
    let bubbles = plots.iter().any(|(p, _)| p.kind == ChartKind::Bubble);
    if !bubbles
        && axes.min.is_none()
        && axes.max.is_none()
        && axes.val.major_unit.is_none()
        && scale1.log.is_none()
    {
        let fitted = match (shares, horizontal) {
            // Labels side by side need the width, not the height: the finest unit.
            (true, true) => percent_scale(vmin, vmax, f64::INFINITY, font),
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
                scales::bar_scale((ext1.low, vmax), (whole, r - l - names), font, &mut |v| {
                    text_width(label, &elements::fmt_tick(v, &axes.val, locale), font)
                })
            }
            _ if scatter => {
                scales::xy_scale((ext1.low, vmax), &mut |n, _| ph / n >= VALUE_LINE_EM * font)
            }
            _ => classic_scale(ext1.low, vmax, ph, font),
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
        match classic_scale(ext.low, ext.max, ph, font).filter(|_| auto && secondary) {
            Some(s) => scales::fixed(s),
            None => elements::val_scale(
                ext.min,
                ext.max,
                positive,
                (o.min, o.max),
                o.log_base,
                o.major_unit,
            ),
        }
    };
    // Scatter X range.
    let xs_of = |s: &Ser| -> Vec<f64> {
        (0..s.vals.len())
            .map(|i| {
                s.cats
                    .get(i)
                    .and_then(|c| c.replace(',', ".").trim().parse::<f64>().ok())
                    .unwrap_or((i + 1) as f64)
            })
            .collect()
    };
    let (mut xmin, mut xmax) = (f64::MAX, f64::MIN);
    if scatter {
        for (_, ss) in plots {
            for s in ss {
                let xs = xs_of(s);
                for x in &xs {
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
    let auto_x = if scatter && !bubbles && !x_fixed {
        let room = r - l - auto_layout::label_gap(font) - 2.0 * font;
        scales::x_scale((xmin, xmax), (whole, room), font, &mut |v| {
            text_width(label, &elements::fmt_tick(v, &axes.cat, locale), font)
        })
    } else {
        None
    };
    let xstep = auto_x.map_or(xstep, |(_, _, s)| s);
    let (xmin, xmax) = if let Some((lo, hi, _)) = auto_x {
        (lo, hi)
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
    let label_w = font * 4.0;
    let label_h = font * 1.6;
    // tickLblPos / delete of the axes.
    let val_labels = !axes.val.deleted && axes.val.label_pos.as_deref() != Some("none");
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
        && ncat > 1
        && plots
            .iter()
            .all(|(p, _)| matches!(p.kind, ChartKind::Line | ChartKind::Area));
    // The automatic layout of a chart on a page: as wide as the labels ask for.
    let page = look.page && !cat_high;
    let widest = |label: &mut LabelFn<'_>, texts: &mut dyn Iterator<Item = String>| {
        texts.fold(0.0, |w: f64, t| w.max(text_width(label, &t, font)))
    };
    let ticks =
        |label: &mut LabelFn<'_>, s: &elements::ValScale, o: &bo_model::sheet::AxisOptions| {
            let mut texts = s
                .ticks()
                .into_iter()
                .map(|t| elements::fmt_tick(s.untf(t), o, locale));
            widest(label, &mut texts)
        };
    let page_plot = page.then(|| {
        let gap = auto_layout::label_gap(font);
        let below = |shown: bool| {
            if shown {
                auto_layout::labels_below(font)
            } else {
                0.0
            }
        };
        let vals = if val_labels {
            ticks(label, &scale1, &axes.val)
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
            return (l + names, t, r - vals / 2.0, b - below(val_labels));
        }
        let (left, mut right) = match (val_labels, val_high) {
            (true, true) => (0.0, vals + gap),
            (true, false) => (vals + gap, 0.0),
            (false, _) => (0.0, 0.0),
        };
        let val2 = &axes.val2;
        if secondary && !val2.deleted && val2.label_pos.as_deref() != Some("none") {
            right += ticks(label, &scale2, val2) + gap;
        } else if scatter && cat_labels {
            // Half of the last label stands out.
            let last = elements::fmt_tick(xmax, &axes.cat, locale);
            right += text_width(label, &last, font) / 2.0;
        } else if mid_cat && cat_labels {
            let last = plots
                .iter()
                .flat_map(|(_, s)| s.iter())
                .find_map(|s| s.cats.get(ncat - 1).cloned())
                .unwrap_or_default();
            right += text_width(label, &last, font) / 2.0;
        }
        let half = if val_labels {
            auto_layout::half_label(font)
        } else {
            0.0
        };
        (l + left, t + half, r - right, b - below(cat_labels))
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
        (l + classic_w, t, r, b - (1.486 * font + 8.66))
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
            let mid = pb + auto_layout::label_middle(font);
            [x0, mid - 0.6 * font, x1, mid + 0.6 * font]
        } else {
            [x0, pb + off, x1, b]
        }
    };
    // On a log axis values at or below the axis minimum (bars from zero) start at the bottom.
    let vpos1 = |v: f64| scale1.pos(v);
    let vpos2 = |v: f64| scale2.pos(v);
    let vpos = vpos1;
    // §21.2.2.145 plot area spPr.
    if let Some(pf) = look.plot_fill {
        out.push(rect(pl, pt, pw, ph, pf));
    }
    // minorGridlines of the value axis, under the major ones.
    if axes.val.minor_grid {
        for f in scale1.minor(in_shares(axes.val.minor_unit)) {
            out.push(if horizontal {
                vline(pl + f * pw, pt, pb, elements::GRID_MINOR, 0.35)
            } else {
                hline(pl, pr, pb - f * ph, elements::GRID_MINOR, 0.35)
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
                    [x0, y - label_h / 2.0, pl - gap, y + label_h / 2.0],
                    Align::Right,
                    font,
                    TEXT,
                    out,
                );
            }
            elements::tick(
                elements::major_tick(&axes.val).filter(|_| val_shown),
                (pl, y),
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
    // dispUnitsLbl: the unit of the value labels, in the corner of the plot.
    if let Some(unit) = elements::unit_label(&axes.val).filter(|_| val_labels) {
        label(
            &unit,
            [pl + 2.0, pt, pl + label_w * 1.5, pt + label_h],
            Align::Left,
            font,
            TEXT,
            out,
        );
    }
    if secondary
        && !horizontal
        && !axes.val2.deleted
        && axes.val2.label_pos.as_deref() != Some("none")
    {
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
                &elements::fmt_tick(scale2.untf(tv), &axes.val2, locale),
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
        None if log.is_some() => 0.0,
        None => 0.0_f64.clamp(vmin, vmax),
    };
    let zero = match base_v {
        Some(v) => vpos(v).clamp(0.0, 1.0),
        None if log.is_some() => 0.0,
        None => vpos(0.0_f64.clamp(vmin, vmax)),
    };
    if !cat_line {
    } else if horizontal {
        out.push(vline(pl + zero * pw, pt, pb, AXIS, 0.75));
    } else {
        out.push(hline(pl, pr, pb - zero * ph, AXIS, 0.75));
    }
    // The line of the value axes.
    if val2_shown && !horizontal {
        let from = out.len();
        out.push(vline(pr, pt, pb, AXIS, 0.75));
        own_axis(&axes.val2, look.own_axes[1], look, out, from);
    }
    if val_shown {
        let from = out.len();
        out.push(if horizontal {
            hline(pl, pr, pb, AXIS, 0.75)
        } else {
            vline(pl, pt, pb, AXIS, 0.75)
        });
        own_axis(&axes.val, look.own_axes[0], look, out, from);
    }
    // §21.2.2.32 crossBetween `midCat`: lines and areas run from edge to edge, the first and the last
    // category on the sides of the plot.
    let mid = mid_cat && !horizontal && !scatter;
    let cuts = if mid { ncat - 1 } else { ncat };
    let slot = if horizontal { ph } else { pw } / cuts as f64;
    let px0 = if mid { pl - slot / 2.0 } else { pl };
    // §21.2.2.100 majorGridlines of the category axis: between the categories (at the X steps of
    // a scatter chart).
    if look.cat_grid {
        if scatter {
            let mut x = xmin;
            let mut guard = 0;
            while x <= xmax + xstep * xtol && guard < 60 {
                out.push(vline(
                    pl + (x - xmin) / (xmax - xmin) * pw,
                    pt,
                    pb,
                    GRID,
                    0.5,
                ));
                x += xstep;
                guard += 1;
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
        if scatter {
            let u = axes
                .cat
                .minor_unit
                .filter(|u| *u > 0.0 && (xmax - xmin) / *u <= 600.0)
                .unwrap_or(xstep / 5.0);
            let mut x = xmin + u;
            let mut guard = 0;
            while x < xmax - u * 1e-6 && guard < 600 {
                out.push(vline(
                    pl + (x - xmin) / (xmax - xmin) * pw,
                    pt,
                    pb,
                    elements::GRID_MINOR,
                    0.35,
                ));
                x += u;
                guard += 1;
            }
        } else {
            for i in 0..cuts {
                let o = (i as f64 + 0.5) * slot;
                out.push(if horizontal {
                    hline(pl, pr, pb - o, elements::GRID_MINOR, 0.35)
                } else {
                    vline(pl + o, pt, pb, elements::GRID_MINOR, 0.35)
                });
            }
        }
    }
    if cat_line && !scatter {
        for i in 0..=cuts {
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
        let mut x = xmin;
        let mut guard = 0;
        while x <= xmax + xstep * xtol && guard < 60 {
            let px = pl + (x - xmin) / (xmax - xmin) * pw;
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
                (px, pb),
                true,
                -1.0,
                elements::tick_len(false, font),
                out,
            );
            x += xstep;
            guard += 1;
        }
    } else if cat_labels {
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
                    [l, y - lift, pl - far_gap, y + slot - lift],
                    Align::Right,
                    font,
                    TEXT,
                    out,
                );
            } else if i % every == 0 {
                let x = px0 + i as f64 * slot;
                // tickLblPos `high`: above the plot.
                let (y0, y1) = if cat_high {
                    (t, pt - 1.0)
                } else if classic {
                    // Baseline 1.486 em under the plot (label box centred 0.34 em above it).
                    let mid = pb + 1.146 * font;
                    (mid - 0.6 * font, mid + 0.6 * font)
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
                        let off = i as f64 * slot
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
                            elements::label_text(d, &s.name, cat, val(s, i), total, locale)
                        {
                            // §21.2.2.48 dLblPos: `ctr`, inside at the end / the base, else
                            // outside the end (the middle of a stacked bar).
                            let pos = d.pos.as_deref();
                            let inside = matches!(pos, Some("inEnd" | "inBase"));
                            let centre = pos == Some("ctr") || (stacked && !inside);
                            // The end of the bar is away from its base: down / left when negative.
                            let far = (to < from) != (pos == Some("inBase"));
                            let (x, y) = match (horizontal, centre, inside) {
                                (_, true, _) => (bx[0] + bx[2] / 2.0, bx[1] + bx[3] / 2.0),
                                (true, _, true) => (
                                    if far {
                                        bx[0] + font * 1.2
                                    } else {
                                        bx[0] + bx[2] - font * 1.2
                                    },
                                    bx[1] + bx[3] / 2.0,
                                ),
                                (false, _, true) => (
                                    bx[0] + bx[2] / 2.0,
                                    if far {
                                        bx[1] + bx[3] - font * 0.8
                                    } else {
                                        bx[1] + font * 0.8
                                    },
                                ),
                                (true, false, false) => {
                                    (bx[0] + bx[2] + font * 1.2, bx[1] + bx[3] / 2.0)
                                }
                                // The automatic layout: the baseline 0.66 em over the bar.
                                (false, false, false) if look.classic => {
                                    (bx[0] + bx[2] / 2.0, bx[1] - font)
                                }
                                (false, false, false) => (bx[0] + bx[2] / 2.0, bx[1] - font * 0.8),
                            };
                            look::put_label(&text, x, y, font, TEXT, label, out);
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
                            (px0 + (i as f64 + 0.5) * slot, pb - vpos(v) * ph)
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
                            elements::label_text(d, &s.name, cat, share(s, i), None, locale)
                        {
                            // §21.2.2.48 dLblPos of a line: above by default.
                            let (dx, dy) = point_label_offset(d.pos.as_deref(), &text, font);
                            look::put_label(&text, x + dx, y + dy, font, TEXT, label, out);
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
                                let px = pl + (x - xmin) / (xmax - xmin) * pw;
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
                        let px = pl + (x - xmin) / (xmax - xmin) * pw;
                        let py = pb - vpos(y) * ph;
                        elements::own_markers(s, i, &[(px, py)], out);
                        let Some(d) = elements::labels_at(look.labels.as_ref(), s, i) else {
                            continue;
                        };
                        let cat = s.cats.get(i).map_or("", String::as_str);
                        if let Some(text) = elements::label_text(d, &s.name, cat, y, None, locale) {
                            let (dx, dy) = point_label_offset(d.pos.as_deref(), &text, font);
                            look::put_label(&text, px + dx, py + dy, font, TEXT, label, out);
                        }
                    }
                }
            }
            // §21.2.2.20 bubbleChart: circles whose area follows the bubble size (bubbleScale 100 %:
            // the largest bubble a quarter of the plot's smaller side across).
            ChartKind::Bubble => {
                let max = ss
                    .iter()
                    .flat_map(|s| s.sizes.iter().flatten())
                    .fold(0.0_f64, |m, v| m.max(v.abs()));
                let rmax = pw.min(ph) * 0.125;
                for s in ss {
                    let xs = xs_of(s);
                    for (i, x) in xs.iter().enumerate() {
                        let Some(y) = s.vals.get(i).copied().flatten() else {
                            continue;
                        };
                        if !s.shown(i) {
                            continue;
                        }
                        let size = s.sizes.get(i).copied().flatten().unwrap_or(1.0).abs();
                        let r = if max > 0.0 {
                            (size / max).sqrt() * rmax
                        } else {
                            rmax / 2.0
                        };
                        let px = pl + (x - xmin) / (xmax - xmin) * pw;
                        let py = pb - vpos(y) * ph;
                        let Rgba(cr, cg, cb, _) = s.pts.get(i).copied().unwrap_or(s.color);
                        out.push(Command::Path {
                            segs: circle(px, py, r.max(1.0)),
                            fill: Some(Paint::Solid {
                                color: Rgba(cr, cg, cb, 190),
                            }),
                            stroke: Some(thin(Rgba(255, 255, 255, 255))),
                        });
                    }
                }
            }
            // §21.2.2.198 stockChart: high–low line per category, close tick to the right, open tick to
            // the left; with up/down bars (§21.2.2.218) a box between open and close (white up, dark
            // down). Series in order (open,) high, low, close.
            ChartKind::Stock => {
                let (open, high, low, close) = match ss.len() {
                    n if n >= 4 => (Some(&ss[0]), &ss[1], &ss[2], &ss[3]),
                    3 => (None, &ss[0], &ss[1], &ss[2]),
                    _ => continue,
                };
                let tick = slot * 0.18;
                for i in 0..ncat {
                    let x = px0 + (i as f64 + 0.5) * slot;
                    let y = |s: &Ser| s.vals.get(i).copied().flatten().map(|v| pb - vpos(v) * ph);
                    if let (Some(hy), Some(ly)) = (y(high), y(low)) {
                        out.push(vline(x, hy, ly, TEXT, 1.0));
                    }
                    let (oy, cy) = (open.and_then(y), y(close));
                    if p.flag {
                        if let (Some(oy), Some(cy)) = (oy, cy) {
                            let up = cy < oy;
                            let (top, h) = (oy.min(cy), (oy - cy).abs().max(0.75));
                            let fill = if up { Rgba(255, 255, 255, 255) } else { TEXT };
                            out.push(rect(x - tick, top, tick * 2.0, h, fill));
                            out.push(polyline(
                                &[
                                    (x - tick, top),
                                    (x + tick, top),
                                    (x + tick, top + h),
                                    (x - tick, top + h),
                                    (x - tick, top),
                                ],
                                TEXT,
                                0.75,
                            ));
                            continue;
                        }
                    }
                    if let Some(cy) = cy {
                        out.push(hline(x, x + tick, cy, TEXT, 1.0));
                    }
                    if let Some(oy) = oy {
                        out.push(hline(x - tick, x, oy, TEXT, 1.0));
                    }
                }
            }
            _ => {}
        }
    }
    // Components (§21.2.2): drop lines, high-low lines, up/down bars, error bars, trend lines.
    for (p, ss) in plots {
        let vpos = |v: f64| if p.secondary { vpos2(v) } else { vpos1(v) };
        let x_of = |i: usize| px0 + (i as f64 + 0.5) * slot;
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
                        0.75,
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
                            TEXT
                        };
                        let w = slot * 0.3;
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
                            0.75,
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
                    pl + i as f64 * slot + (slot - group) / 2.0 + si as f64 * pitch + bar / 2.0
                } else {
                    x_of(i)
                }
            };
            let xs = xs_of(s);
            let px_of = |i: usize| -> f64 {
                if scatter_plot {
                    pl + (xs[i] - xmin) / (xmax - xmin) * pw
                } else {
                    bar_x(i)
                }
            };
            if let Some(e) = &s.err_bars {
                let cap = if e.no_end_cap {
                    0.0
                } else {
                    (slot * 0.08).clamp(2.0, 6.0)
                };
                if !horizontal && scatter_plot && e.dir.as_deref() == Some("x") {
                    // errDir `x`: bars along the X axis of an XY series.
                    let all: Vec<f64> = xs.clone();
                    for (i, v) in s.vals.iter().enumerate() {
                        let Some(v) = v else { continue };
                        let (up, down) = err_amounts(e, i, xs[i], &all);
                        let (hi, lo) = match e.kind.as_str() {
                            "plus" => (xs[i] + up, xs[i]),
                            "minus" => (xs[i], xs[i] - down),
                            _ => (xs[i] + up, xs[i] - down),
                        };
                        let y = pb - vpos(*v) * ph;
                        let to_px = |x: f64| pl + (x - xmin) / (xmax - xmin) * pw;
                        out.push(hline(to_px(lo), to_px(hi), y, TEXT, 0.75));
                        if cap > 0.0 && e.kind != "minus" {
                            out.push(vline(to_px(hi), y - cap, y + cap, TEXT, 0.75));
                        }
                        if cap > 0.0 && e.kind != "plus" {
                            out.push(vline(to_px(lo), y - cap, y + cap, TEXT, 0.75));
                        }
                    }
                } else if !horizontal {
                    let vs: Vec<f64> = s.vals.iter().flatten().copied().collect();
                    let mean = if vs.is_empty() {
                        0.0
                    } else {
                        vs.iter().sum::<f64>() / vs.len() as f64
                    };
                    for (i, v) in s.vals.iter().enumerate() {
                        let Some(v) = v else { continue };
                        // Standard-deviation bars sit around the mean of the series.
                        let centre = if e.value_type == "stdDev" { mean } else { *v };
                        let (up, down) = err_amounts(e, i, *v, &vs);
                        let (hi, lo) = match e.kind.as_str() {
                            "plus" => (centre + up, centre),
                            "minus" => (centre, centre - down),
                            _ => (centre + up, centre - down),
                        };
                        let x = px_of(i);
                        let (yh, yl) = (pb - vpos(hi) * ph, pb - vpos(lo) * ph);
                        out.push(vline(x, yh, yl, TEXT, 0.75));
                        // noEndCap.
                        if cap > 0.0 && e.kind != "minus" {
                            out.push(hline(x - cap, x + cap, yh, TEXT, 0.75));
                        }
                        if cap > 0.0 && e.kind != "plus" {
                            out.push(hline(x - cap, x + cap, yl, TEXT, 0.75));
                        }
                    }
                }
            }
            for tl in &s.trendlines {
                if horizontal {
                    break;
                }
                let pts: Vec<(f64, f64)> = s
                    .vals
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| {
                        v.map(|v| (if scatter_plot { xs[i] } else { (i + 1) as f64 }, v))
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
                        (a.max(0.5), z.min(ncat as f64 + 0.5))
                    }
                };
                let to_px = |x: f64| {
                    if scatter_plot {
                        pl + (x - xmin) / (xmax - xmin) * pw
                    } else {
                        px0 + (x - 0.5) * slot
                    }
                };
                let curve: Vec<(f64, f64)> = if tl.kind == "movingAvg" {
                    Fit::moving(&pts, tl.order.max(2) as usize)
                        .into_iter()
                        .map(|(x, y)| (to_px(x), pb - vpos(y) * ph))
                        .collect()
                } else {
                    (0..=60)
                        .map(|k| x0 + (x1 - x0) * f64::from(k) / 60.0)
                        .filter_map(|x| {
                            fit.at(x)
                                .filter(|y| y.is_finite())
                                .map(|y| (to_px(x), pb - vpos(y).clamp(-0.2, 1.2) * ph))
                        })
                        .collect()
                };
                let Rgba(cr, cg, cb, _) = s.color;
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
                        width: 1.25,
                        color: Rgba(cr, cg, cb, 255),
                        dash: vec![4.0, 2.5],
                        cap: "butt".into(),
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
                    lines.push(format!("R² = {}", fmt_dec(fit.r2(&pts), 4, locale)));
                }
                if let Some((x, y)) = curve.last() {
                    // One block of labels per series, stacked upwards so that they do not overlap.
                    let lift = font * 1.4 * (lines.len() * si) as f64;
                    // A line running off the top of the plot keeps its labels inside it.
                    let above = (pt - (y - lift - font * 1.4 * lines.len() as f64)).max(0.0);
                    for (k, text) in lines.iter().enumerate() {
                        let yy = y - lift - font * 1.4 * (lines.len() - k) as f64 + above;
                        label(
                            text,
                            [x - font * 12.0, yy, *x, yy + font * 1.4],
                            Align::Right,
                            font,
                            TEXT,
                            out,
                        );
                    }
                }
            }
        }
    }
    Some((pl, pr, ncat))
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

/// Offset of the centre of a data label from its point (§21.2.2.48 dLblPos `t`, `b`, `l`, `r`,
/// `ctr`; above by default).
fn point_label_offset(pos: Option<&str>, text: &str, font: f64) -> (f64, f64) {
    let half = font * (text.chars().count() as f64 * 0.3 + 0.9);
    match pos {
        Some("b") => (0.0, font * 0.9),
        Some("l") => (-half, 0.0),
        Some("r") => (half, 0.0),
        Some("ctr") => (0.0, 0.0),
        _ => (0.0, -font * 0.9),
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

    /// Coefficient of determination of the fit on `pts` (in the fitted space for exp / power, as the
    /// spreadsheet reports it).
    fn r2(&self, pts: &[(f64, f64)]) -> f64 {
        let tr = |y: f64| {
            if matches!(self.kind.as_str(), "exp" | "power") {
                y.ln()
            } else {
                y
            }
        };
        let data: Vec<(f64, f64)> = pts
            .iter()
            .filter_map(|(x, y)| self.at(*x).map(|f| (tr(*y), tr(f))))
            .filter(|(y, f)| y.is_finite() && f.is_finite())
            .collect();
        let n = data.len() as f64;
        if n < 2.0 {
            return 0.0;
        }
        let mean = data.iter().map(|(y, _)| y).sum::<f64>() / n;
        let ss_tot: f64 = data.iter().map(|(y, _)| (y - mean).powi(2)).sum();
        let ss_res: f64 = data.iter().map(|(y, f)| (y - f).powi(2)).sum();
        if ss_tot <= 0.0 {
            1.0
        } else {
            1.0 - ss_res / ss_tot
        }
    }

    /// The equation shown on the chart (`y = 2x + 1`, `y = 3e^{0,5x}` written `y = 3e^0,5x` …).
    fn equation(&self, locale: &Locale) -> String {
        let n = |v: f64| fmt_dec(v, 4, locale);
        let signed = |v: f64| {
            if v < 0.0 {
                format!(" − {}", n(-v))
            } else {
                format!(" + {}", n(v))
            }
        };
        let c = &self.c;
        match self.kind.as_str() {
            "exp" => format!("y = {}e^{}x", n(c[0]), n(c[1])),
            "log" => format!("y = {}ln(x){}", n(c[1]), signed(c[0])),
            "power" => format!("y = {}x^{}", n(c[0]), n(c[1])),
            "poly" => {
                let mut s = String::from("y =");
                for (i, k) in c.iter().enumerate().rev() {
                    let term = match i {
                        0 => String::new(),
                        1 => "x".to_owned(),
                        _ => format!("x^{i}"),
                    };
                    if i == c.len() - 1 {
                        s.push_str(&format!(" {}{term}", n(*k)));
                    } else {
                        s.push_str(&format!("{}{term}", signed(*k)));
                    }
                }
                s
            }
            "movingAvg" => String::new(),
            _ => format!("y = {}x{}", n(c[1]), signed(c[0])),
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

/// A pie without formatting or labels (the parts of a pie of pie).
fn draw_pie_plain(s: Option<&Ser>, area: [f64; 4], out: &mut Vec<Command>) {
    let look = Look::new(
        &bo_model::chart_style::ChartFormat::default(),
        &default_color,
    );
    draw_pie(
        s,
        0.0,
        area,
        (&look, 10.0, &Locale::default()),
        &mut |_, _, _, _, _, _| {},
        out,
    );
}

/// A pie, or a doughnut whose hole is `hole` of the radius (0 = a pie).
fn draw_pie(
    s: Option<&Ser>,
    hole: f64,
    [l, t, r, b]: [f64; 4],
    (look, font, locale): (&Look, f64, &Locale),
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let Some(s) = s else { return };
    let vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let total: f64 = vals.iter().sum();
    if total <= 0.0 {
        return;
    }
    // §21.2.2.65 explosion: slices pushed out by a share of the radius (the pie shrinks to fit).
    let ex = f64::from(s.explosion.min(400)) / 100.0;
    // Labels outside the slices take room around the pie.
    let outside = (0..s.vals.len()).any(|i| {
        elements::labels_at(look.labels.as_ref(), s, i)
            .is_some_and(|d| d.pos.as_deref() == Some("outEnd"))
    });
    let room = if outside { font * 3.2 } else { 0.0 };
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
    let mut a = 0.0;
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
        // §21.2.2.49 data labels inside the slice; §21.2.2.48 dLblPos `outEnd`: outside it, with
        // a leader line.
        let cat = s.cats.get(i).map_or("", String::as_str);
        let text = elements::labels_at(look.labels.as_ref(), s, i).and_then(|d| {
            elements::label_text(d, &s.name, cat, *v, Some(v / total), locale).map(|t| (d, t))
        });
        if let Some((d, text)) = text {
            if d.pos.as_deref() == Some("outEnd") {
                let half = font * (text.chars().count() as f64 * 0.3 + 0.5);
                let lr = rad * 1.1 + font * 0.7;
                let (lx, ly) = (
                    cx + ox + lr * mid.sin() + half * mid.sin(),
                    cy + oy - lr * mid.cos(),
                );
                if d.leader_lines != Some(false) {
                    out.push(Command::Line {
                        x1: (cx + ox + rad * mid.sin()) as f32,
                        y1: (cy + oy - rad * mid.cos()) as f32,
                        x2: (cx + ox + rad * 1.08 * mid.sin()) as f32,
                        y2: (cy + oy - rad * 1.08 * mid.cos()) as f32,
                        width: 0.5,
                        color: AXIS,
                        dash: None,
                    });
                }
                look::put_label(&text, lx, ly, font, TEXT, label, out);
            } else {
                // A doughnut's labels sit in the middle of its ring.
                let lr = match (hole > 0.0, d.pos.as_deref()) {
                    (true, _) => f64::midpoint(rad, inner),
                    (false, Some("inEnd")) => rad * 0.8,
                    (false, Some("ctr")) => rad * 0.5,
                    // bestFit of the automatic layout: about 0.7 of the radius (0.68–0.76).
                    (false, _) if look.classic => rad * 0.7,
                    (false, _) => rad * 0.62,
                };
                let (lx, ly) = (cx + ox + lr * mid.sin(), cy + oy - lr * mid.cos());
                look::put_label(&text, lx, ly, font, TEXT, label, out);
            }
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
        .map(|(t, i)| ((*t).to_owned(), color(None, *i)))
        .collect(),
        ChartKind::Treemap | ChartKind::Sunburst => ss
            .first()
            .map(|s| {
                top_groups(s)
                    .into_iter()
                    .enumerate()
                    .map(|(i, (g, _))| (g, color(None, i)))
                    .collect()
            })
            .unwrap_or_default(),
        _ => ss.iter().map(|s| (s.name.clone(), s.color)).collect(),
    }
}

/// Top-level groups of a hierarchical series (outermost level), in order, with their point indices.
fn top_groups(s: &Ser) -> Vec<(String, Vec<usize>)> {
    let top = s.levels.last().unwrap_or(&s.cats);
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, g) in top.iter().enumerate() {
        match out.iter_mut().find(|(n, _)| n == g) {
            Some((_, v)) => v.push(i),
            None => out.push((g.clone(), vec![i])),
        }
    }
    out
}

/// Value axis of a plot area: gridlines and labels from `vmin` to `vmax`; returns the inner plot rect.
#[allow(clippy::too_many_arguments)]
fn value_axis(
    [l, t, r, b]: [f64; 4],
    (vmin, vmax): (f64, f64),
    font: f64,
    locale: &Locale,
    percent: bool,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) -> ([f64; 4], f64, f64) {
    let step = nice_step((vmax - vmin).max(1e-9), 5.0);
    let (vmin, vmax) = (
        (vmin / step).floor() * step,
        ((vmax / step).ceil() * step).max(vmin + step),
    );
    let label_w = font * 4.0;
    let (pl, pt, pr, pb) = (l + label_w, t + font * 0.5, r, b - font * 1.6);
    let ph = (pb - pt).max(1.0);
    let mut v = vmin;
    let mut guard = 0;
    while v <= vmax + step * 0.5 && guard < 60 {
        let y = pb - (v - vmin) / (vmax - vmin) * ph;
        out.push(hline(pl, pr, y, GRID, 0.5));
        let text = if percent {
            format!("{}%", fmt_num(v, locale))
        } else {
            fmt_num(v, locale)
        };
        label(
            &text,
            [l, y - font, pl - 3.0, y + font],
            Align::Right,
            font,
            TEXT,
            out,
        );
        v += step;
        guard += 1;
    }
    ([pl, pt, pr, pb], vmin, vmax)
}

/// Category labels under `n` slots of a plot rect.
fn cat_labels(
    cats: &[String],
    [pl, _, pr, pb]: [f64; 4],
    b: f64,
    font: f64,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let n = cats.len().max(1);
    let slot = (pr - pl) / n as f64;
    let every = ((font * 3.2) / slot).ceil().max(1.0) as usize;
    for (i, c) in cats.iter().enumerate() {
        if i % every == 0 {
            let x = pl + i as f64 * slot;
            label(
                c,
                [x - slot * 0.5, pb + 1.0, x + slot * 1.5, b],
                Align::Center,
                font,
                TEXT,
                out,
            );
        }
    }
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
            let sd = (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n.max(1.0)).sqrt();
            if sd > 0.0 {
                3.5 * sd / n.cbrt()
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

/// Squarified treemap layout (Bruls, Huizing, van Wijk) of `values` in `rect`.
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
        let side = rw.min(rh).max(1e-9);
        let worst = |row: &[f64]| {
            let s: f64 = row.iter().sum();
            let (mx, mn) = row
                .iter()
                .fold((0.0_f64, f64::MAX), |(a, b), v| (a.max(*v), b.min(*v)));
            if s <= 0.0 || mn <= 0.0 {
                f64::MAX
            } else {
                (side * side * mx / (s * s)).max(s * s / (side * side * mn))
            }
        };
        let mut j = i + 1;
        while j < areas.len() && worst(&areas[i..=j]) <= worst(&areas[i..j]) {
            j += 1;
        }
        let row = &areas[i..j];
        let s: f64 = row.iter().sum();
        let thick = s / side;
        let mut off = 0.0;
        for (k, a) in row.iter().enumerate() {
            let len = if thick > 0.0 { a / thick } else { 0.0 };
            out[i + k] = if rw >= rh {
                [rx, ry + off, thick, len]
            } else {
                [rx + off, ry, len, thick]
            };
            off += len;
        }
        if rw >= rh {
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

/// Draws a chartex chart ([MS-ODRAWXML] 2.24 layouts) in `area`.
#[allow(clippy::too_many_lines, clippy::too_many_arguments)]
fn draw_ex(
    p: &ChartPlot,
    ss: &[Ser],
    [l, t, r, b]: [f64; 4],
    (font, locale, look): (f64, &Locale, &Look),
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let Some(s) = ss.first() else { return };
    let mut vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0)).collect();
    if matches!(p.kind, ChartKind::Treemap | ChartKind::Sunburst) {
        // The labels say how many leaves there are; a damaged file has fewer values.
        let leaves = s.levels.iter().map(Vec::len).max().unwrap_or(0);
        let leaves = leaves.max(s.cats.len());
        vals.resize(vals.len().max(leaves), 0.0);
    }
    let n = vals.len();
    // Data labels ([MS-ODRAWXML] chartex cx:dataLabels): at the outer end of a column, centred with
    // `pos="ctr"` / `inEnd`.
    let centred = look
        .labels
        .as_ref()
        .and_then(|d| d.pos.as_deref())
        .is_some_and(|p| matches!(p, "ctr" | "inEnd" | "inBase"));
    let column_label = |cat: &str,
                        v: f64,
                        [x, y, w, h]: [f64; 4],
                        label: &mut LabelFn<'_>,
                        out: &mut Vec<Command>| {
        if let Some(text) = look.label_text(&s.name, cat, v, None, locale) {
            let (cy, ink) = if centred {
                (y + h / 2.0, Rgba(255, 255, 255, 255))
            } else {
                (y - font * 0.8, TEXT)
            };
            look::put_label(&text, x + w / 2.0, cy, font, ink, label, out);
        }
    };
    match p.kind {
        // Waterfall: running total; totals from zero; increases / decreases / totals coloured.
        ChartKind::Waterfall => {
            let mut run = 0.0;
            let mut bars = Vec::with_capacity(n);
            for (i, v) in vals.iter().enumerate() {
                if s.subtotals.contains(&i) {
                    bars.push((0.0, *v, 2));
                    run = *v;
                } else {
                    let from = run;
                    run += v;
                    bars.push((from, run, usize::from(*v < 0.0)));
                }
            }
            let vmin = bars.iter().fold(0.0_f64, |m, (a, z, _)| m.min(a.min(*z)));
            let vmax = bars.iter().fold(0.0_f64, |m, (a, z, _)| m.max(a.max(*z)));
            let (pa, vmin, vmax) =
                value_axis([l, t, r, b], (vmin, vmax), font, locale, false, label, out);
            let [pl, pt, pr, pb] = pa;
            let ph = pb - pt;
            let y = |v: f64| pb - (v - vmin) / (vmax - vmin) * ph;
            let slot = (pr - pl) / n.max(1) as f64;
            for (i, (a, z, k)) in bars.iter().enumerate() {
                let x = pl + i as f64 * slot + slot * 0.2;
                let (top, bot) = (y(a.max(*z)), y(a.min(*z)));
                let bx = [x, top, slot * 0.6, (bot - top).max(0.5)];
                look.bar(bx, color(None, *k), out);
                let cat = s.cats.get(i).map_or("", String::as_str);
                column_label(cat, vals[i], bx, label, out);
                // Connector to the next bar at the running level.
                if i + 1 < n {
                    out.push(hline(x + slot * 0.6, x + slot, y(*z), AXIS, 0.5));
                }
            }
            out.push(hline(pl, pr, y(0.0_f64.clamp(vmin, vmax)), AXIS, 0.75));
            cat_labels(&s.cats, pa, b, font, label, out);
        }
        // Funnel: centred bars, widest at the top, the value on each bar.
        ChartKind::Funnel => {
            let max = vals.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
            let label_w = font * 6.0;
            let (pl, pr) = (l + label_w, r);
            let slot = (b - t) / n.max(1) as f64;
            let mid = f64::midpoint(pl, pr);
            for (i, v) in vals.iter().enumerate() {
                let w = if max > 0.0 {
                    v.abs() / max * (pr - pl)
                } else {
                    0.0
                };
                let y = t + i as f64 * slot;
                let pc = s.pts.get(i).copied().unwrap_or(s.color);
                look.bar([mid - w / 2.0, y + slot * 0.08, w, slot * 0.84], pc, out);
                // The value on each bar, or what the series' data labels show.
                let cat = s.cats.get(i).map_or("", String::as_str);
                let text = if look.labels.is_some() {
                    look.label_text(&s.name, cat, *v, None, locale)
                } else {
                    Some(fmt_num(*v, locale))
                };
                if let Some(text) = text {
                    label(
                        &text,
                        [mid - w / 2.0, y, mid + w / 2.0, y + slot],
                        Align::Center,
                        font,
                        Rgba(255, 255, 255, 255),
                        out,
                    );
                }
                if let Some(c) = s.cats.get(i) {
                    label(c, [l, y, pl - 3.0, y + slot], Align::Right, font, TEXT, out);
                }
            }
        }
        // Histogram (and pareto without categories): binned counts as adjacent columns.
        ChartKind::Histogram | ChartKind::Pareto => {
            let (cats, heights): (Vec<String>, Vec<f64>) =
                if p.kind == ChartKind::Pareto && !s.cats.iter().all(String::is_empty) {
                    // Categories sorted by value, largest first.
                    let mut pairs: Vec<(String, f64)> =
                        s.cats.iter().cloned().zip(vals.iter().copied()).collect();
                    pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
                    pairs.into_iter().unzip()
                } else {
                    let bs = bins(&vals, p.style.as_deref());
                    (
                        bs.iter()
                            .map(|(a, z, _)| {
                                format!("({}, {}]", fmt_num(*a, locale), fmt_num(*z, locale))
                            })
                            .collect(),
                        bs.iter().map(|(_, _, c)| *c as f64).collect(),
                    )
                };
            let right = if p.kind == ChartKind::Pareto {
                r - font * 3.0
            } else {
                r
            };
            let vmax = heights.iter().fold(0.0_f64, |m, v| m.max(*v));
            let (pa, vmin, vmax) = value_axis(
                [l, t, right, b],
                (0.0, vmax),
                font,
                locale,
                false,
                label,
                out,
            );
            let [pl, pt, pr, pb] = pa;
            let ph = pb - pt;
            let k = heights.len().max(1);
            let slot = (pr - pl) / k as f64;
            for (i, h) in heights.iter().enumerate() {
                let top = pb - (h - vmin) / (vmax - vmin) * ph;
                let bx = [pl + i as f64 * slot + 0.5, top, slot - 1.0, pb - top];
                look.bar(bx, s.color, out);
                column_label(cats.get(i).map_or("", String::as_str), *h, bx, label, out);
            }
            cat_labels(&cats, pa, b, font, label, out);
            if p.kind == ChartKind::Pareto {
                // Cumulative share on a 0–100 % axis at the right.
                let total: f64 = heights.iter().sum();
                let mut acc = 0.0;
                let pts: Vec<(f64, f64)> = heights
                    .iter()
                    .enumerate()
                    .map(|(i, h)| {
                        acc += h;
                        let f = if total > 0.0 { acc / total } else { 0.0 };
                        (pl + (i as f64 + 0.5) * slot, pb - f * ph)
                    })
                    .collect();
                out.push(polyline(&pts, color(None, 1), 2.0));
                for k in 0..=4 {
                    let f = f64::from(k) / 4.0;
                    let y = pb - f * ph;
                    label(
                        &format!("{}%", k * 25),
                        [pr + 2.0, y - font, r, y + font],
                        Align::Left,
                        font,
                        TEXT,
                        out,
                    );
                }
            }
        }
        // Box & whisker: per category and series, quartile box, median line, mean mark, whiskers to the
        // last values within 1.5 × IQR, outliers as dots.
        ChartKind::BoxWhisker => {
            let inclusive = p.style.as_deref() == Some("inclusive");
            let mut groups: Vec<String> = Vec::new();
            for s in ss {
                for c in &s.cats {
                    if !groups.contains(c) {
                        groups.push(c.clone());
                    }
                }
            }
            if groups.is_empty() {
                groups.push(String::new());
            }
            let all: Vec<f64> = ss
                .iter()
                .flat_map(|s| s.vals.iter().flatten().copied())
                .collect();
            let (Some(lo), Some(hi)) = (
                all.iter().copied().reduce(f64::min),
                all.iter().copied().reduce(f64::max),
            ) else {
                return;
            };
            let (pa, vmin, vmax) = value_axis(
                [l, t, r, b],
                (lo.min(0.0), hi),
                font,
                locale,
                false,
                label,
                out,
            );
            let [pl, pt, pr, pb] = pa;
            let ph = pb - pt;
            let y = |v: f64| pb - (v - vmin) / (vmax - vmin) * ph;
            let slot = (pr - pl) / groups.len() as f64;
            let sub = slot * 0.8 / ss.len().max(1) as f64;
            for (gi, g) in groups.iter().enumerate() {
                for (si, s) in ss.iter().enumerate() {
                    let mut v: Vec<f64> = s
                        .cats
                        .iter()
                        .zip(&s.vals)
                        .filter(|(c, _)| *c == g || g.is_empty())
                        .filter_map(|(_, v)| *v)
                        .collect();
                    if v.is_empty() && g.is_empty() {
                        v = s.vals.iter().flatten().copied().collect();
                    }
                    if v.is_empty() {
                        continue;
                    }
                    v.sort_by(f64::total_cmp);
                    let (q1, med, q3) = quartiles(&v, inclusive);
                    let iqr = q3 - q1;
                    let (wl, wh) = (
                        v.iter()
                            .copied()
                            .find(|x| *x >= q1 - 1.5 * iqr)
                            .unwrap_or(q1),
                        v.iter()
                            .rev()
                            .copied()
                            .find(|x| *x <= q3 + 1.5 * iqr)
                            .unwrap_or(q3),
                    );
                    let mean = v.iter().sum::<f64>() / v.len() as f64;
                    let x0 = pl + gi as f64 * slot + slot * 0.1 + si as f64 * sub;
                    let (bx, bw) = (x0 + sub * 0.15, sub * 0.7);
                    let cx = bx + bw / 2.0;
                    let c = s.color;
                    out.push(vline(cx, y(wh), y(q3), c, 1.0));
                    out.push(vline(cx, y(q1), y(wl), c, 1.0));
                    out.push(hline(cx - bw * 0.25, cx + bw * 0.25, y(wh), c, 1.0));
                    out.push(hline(cx - bw * 0.25, cx + bw * 0.25, y(wl), c, 1.0));
                    let Rgba(cr, cg, cb, _) = c;
                    out.push(rect(
                        bx,
                        y(q3),
                        bw,
                        (y(q1) - y(q3)).max(0.5),
                        Rgba(cr, cg, cb, 90),
                    ));
                    out.push(polyline(
                        &[
                            (bx, y(q3)),
                            (bx + bw, y(q3)),
                            (bx + bw, y(q1)),
                            (bx, y(q1)),
                            (bx, y(q3)),
                        ],
                        c,
                        1.0,
                    ));
                    out.push(hline(bx, bx + bw, y(med), c, 1.5));
                    // Mean as an ×.
                    let (mx, my, d) = (cx, y(mean), bw * 0.12);
                    out.push(polyline(&[(mx - d, my - d), (mx + d, my + d)], c, 1.0));
                    out.push(polyline(&[(mx - d, my + d), (mx + d, my - d)], c, 1.0));
                    for o in v.iter().filter(|x| **x < wl || **x > wh) {
                        out.push(Command::Path {
                            segs: circle(cx, y(*o), 2.0),
                            fill: None,
                            stroke: Some(thin(c)),
                        });
                    }
                }
            }
            cat_labels(&groups, pa, b, font, label, out);
        }
        // Treemap: top-level groups, then their leaves, as squarified rectangles; leaf names inside.
        ChartKind::Treemap => {
            let groups = top_groups(s);
            let sums: Vec<f64> = groups
                .iter()
                .map(|(_, ix)| ix.iter().map(|i| vals[*i].max(0.0)).sum())
                .collect();
            let cells = squarify(&sums, [l, t, r - l, b - t]);
            for (gi, ((_, ix), cell)) in groups.iter().zip(&cells).enumerate() {
                let leaf_vals: Vec<f64> = ix.iter().map(|i| vals[*i].max(0.0)).collect();
                let leaves = squarify(&leaf_vals, *cell);
                let c = color(None, gi);
                for (k, lr) in ix.iter().zip(&leaves) {
                    let [x, y, w, h] = *lr;
                    out.push(rect(x, y, w, h, c));
                    out.push(polyline(
                        &[(x, y), (x + w, y), (x + w, y + h), (x, y + h), (x, y)],
                        Rgba(255, 255, 255, 255),
                        1.0,
                    ));
                    // Data labels showing the value (or the series name) add a line under the name.
                    let extra = look
                        .labels
                        .as_ref()
                        .filter(|d| d.value || d.series)
                        .map(|d| {
                            let mut parts = Vec::new();
                            if d.series {
                                parts.push(s.name.clone());
                            }
                            if d.value {
                                parts.push(fmt_num(vals[*k], locale));
                            }
                            parts.join(", ")
                        });
                    if let Some(text) = extra.filter(|_| w > font * 2.5 && h > font * 3.2) {
                        label(
                            &text,
                            [x + 2.0, y + font * 1.5, x + w - 2.0, y + font * 3.1],
                            Align::Left,
                            font * 0.9,
                            Rgba(255, 255, 255, 255),
                            out,
                        );
                    }
                    if w > font * 2.5 && h > font * 1.6 {
                        let name = s.cats.get(*k).cloned().unwrap_or_default();
                        label(
                            &name,
                            [x + 2.0, y + 1.0, x + w - 2.0, y + font * 1.6],
                            Align::Left,
                            font,
                            Rgba(255, 255, 255, 255),
                            out,
                        );
                    }
                }
            }
        }
        // Sunburst: one ring per level (outermost level at the centre), angles by leaf sizes.
        ChartKind::Sunburst => {
            let levels: Vec<&Vec<String>> = if s.levels.is_empty() {
                vec![&s.cats]
            } else {
                s.levels.iter().collect()
            };
            let depth = levels.len();
            let total: f64 = vals.iter().map(|v| v.max(0.0)).sum();
            if total <= 0.0 {
                return;
            }
            let (cx, cy) = (f64::midpoint(l, r), f64::midpoint(t, b));
            let rad = ((r - l).min(b - t) / 2.0 - 2.0).max(4.0);
            let ring = rad / depth as f64;
            let groups = top_groups(s);
            let group_of = |i: usize| {
                groups
                    .iter()
                    .position(|(_, ix)| ix.contains(&i))
                    .unwrap_or(0)
            };
            // Ring k (0 = centre) shows level depth-1-k; consecutive leaves with the same label up to that
            // level form one segment.
            for k in 0..depth {
                let lv = depth - 1 - k;
                let mut a = 0.0;
                let mut i = 0;
                while i < n {
                    let key = |j: usize| -> Vec<&str> {
                        (lv..depth)
                            .map(|d| levels[d].get(j).map_or("", String::as_str))
                            .collect()
                    };
                    let mut j = i + 1;
                    while j < n && key(j) == key(i) {
                        j += 1;
                    }
                    let v: f64 = vals[i..j].iter().map(|v| v.max(0.0)).sum();
                    let sw = v / total * std::f64::consts::TAU;
                    if sw > 0.0 {
                        let Rgba(cr, cg, cb, _) = color(None, group_of(i));
                        let alpha = (255 - k as u32 * 40).max(110) as u8;
                        out.push(Command::Path {
                            segs: wedge(cx, cy, ring * (k + 1) as f64, ring * k as f64, a, sw),
                            fill: Some(Paint::Solid {
                                color: Rgba(cr, cg, cb, alpha),
                            }),
                            stroke: Some(thin(Rgba(255, 255, 255, 255))),
                        });
                        if sw > 0.25 {
                            let mid = a + sw / 2.0;
                            let rr = ring * (k as f64 + 0.5);
                            let (x, y) = (cx + rr * mid.sin(), cy - rr * mid.cos());
                            let name = levels[lv].get(i).cloned().unwrap_or_default();
                            label(
                                &name,
                                [x - ring, y - font, x + ring, y + font],
                                Align::Center,
                                font * 0.9,
                                Rgba(255, 255, 255, 255),
                                out,
                            );
                        }
                    }
                    a += sw;
                    i = j;
                }
            }
        }
        _ => {}
    }
}

fn thin(c: Rgba) -> Stroke {
    Stroke {
        width: 0.75,
        color: c,
        dash: vec![],
        cap: "butt".into(),
        join: "round".into(),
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

/// §21.2.2.126 ofPieChart: the main pie with the points of the second plot gathered into one slice,
/// and those points as a second pie or a stacked bar beside it. Which points go there follows the
/// chart's `splitType` / `splitPos` / `custSplit` (default: the last third); `secondPieSize` scales
/// the second plot.
fn draw_of_pie(
    s: Option<&Ser>,
    bar: bool,
    split: &bo_model::sheet::OfPieSplit,
    [l, t, r, b]: [f64; 4],
    out: &mut Vec<Command>,
) {
    let Some(s) = s else { return };
    let n = s.vals.len();
    if n < 3 {
        draw_pie_plain(Some(s), [l, t, r, b], out);
        return;
    }
    let vals: Vec<f64> = s.vals.iter().map(|v| v.unwrap_or(0.0).max(0.0)).collect();
    let second = split.second(&vals);
    let color_of = |i: usize| s.pts.get(i).copied().unwrap_or(PALETTE[i % PALETTE.len()]);
    let first: Vec<usize> = (0..n).filter(|i| !second[*i]).collect();
    let rest: Vec<usize> = (0..n).filter(|i| second[*i]).collect();
    let other: f64 = rest.iter().map(|i| vals[*i]).sum();
    let other_color = Rgba(0xA0, 0xA6, 0xAE, 255);
    let plain = |vals: Vec<f64>, pts: Vec<Rgba>| Ser {
        marks: Vec::new(),
        name: s.name.clone(),
        cats: Vec::new(),
        vals: vals.into_iter().map(Some).collect(),
        color: s.color,
        pts,
        sizes: Vec::new(),
        explosion: 0,
        levels: Vec::new(),
        subtotals: Vec::new(),
        trendlines: Vec::new(),
        err_bars: None,
        opts: elements::SerOpts::default(),
        hidden: Vec::new(),
    };
    let main = plain(
        first.iter().map(|i| vals[*i]).chain([other]).collect(),
        first
            .iter()
            .map(|i| color_of(*i))
            .chain([other_color])
            .collect(),
    );
    let split_x = l + (r - l) * 0.6;
    draw_pie_plain(Some(&main), [l, t, split_x, b], out);
    if other <= 0.0 {
        return;
    }
    // The second plot is 60 % of the plot height at the default size (75 %).
    let scale = f64::from(split.second_size.clamp(5, 200)) / 75.0;
    let (cy, h) = (
        f64::midpoint(t, b),
        ((b - t) * 0.6 * scale).min((b - t) * 0.95),
    );
    let (sx0, sx1) = (split_x + (r - split_x) * 0.25, r - 4.0);
    // Connector lines from the gathered slice to the second plot.
    let main_r = ((split_x - l).min(b - t) / 2.0 - 2.0).max(1.0);
    let edge = f64::midpoint(l, split_x) + main_r * 0.9;
    out.push(polyline(
        &[(edge, cy - main_r * 0.3), (sx0, cy - h / 2.0)],
        AXIS,
        0.75,
    ));
    out.push(polyline(
        &[(edge, cy + main_r * 0.3), (sx0, cy + h / 2.0)],
        AXIS,
        0.75,
    ));
    let colors: Vec<Rgba> = rest.iter().map(|i| color_of(*i)).collect();
    if bar {
        let bw = ((sx1 - sx0) * 0.5).min(h * 0.4);
        let x = f64::midpoint(sx0, sx1) - bw / 2.0;
        let mut y = cy - h / 2.0;
        for (i, c) in rest.iter().zip(&colors) {
            let hh = vals[*i] / other * h;
            out.push(rect(x, y, bw, hh, *c));
            y += hh;
        }
    } else {
        let sub = plain(rest.iter().map(|i| vals[*i]).collect(), colors);
        draw_pie_plain(Some(&sub), [sx0, cy - h / 2.0, sx1, cy + h / 2.0], out);
    }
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
    let rad = ((r - l).min(b - t) / 2.0 - font * 2.2).max(4.0);
    let (vmin, vmax, step) = scales::tight_scale(ext.low, ext.max, rad, scales::RING_EM * font)
        .unwrap_or((ext.min, ext.max, ext.max - ext.min));
    let ang =
        |i: usize| -std::f64::consts::FRAC_PI_2 + std::f64::consts::TAU * i as f64 / ncat as f64;
    let at = |i: usize, v: f64| {
        let k = (v - vmin) / (vmax - vmin) * rad;
        (cx + k * ang(i).cos(), cy + k * ang(i).sin())
    };
    let mut v = vmin;
    let mut guard = 0;
    while v <= vmax + step * 0.5 && guard < 40 {
        let ring: Vec<(f64, f64)> = (0..=ncat).map(|i| at(i % ncat, v)).collect();
        out.push(polyline(&ring, GRID, look.thin));
        let (x, y) = at(0, v);
        label(
            &fmt_num(v, locale),
            // Before the first spoke, at the height of the ring (measured).
            [
                x - font * 6.0,
                y - font * 0.7,
                x - font * 1.1,
                y + font * 0.7,
            ],
            Align::Right,
            font,
            TEXT,
            out,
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
        out.push(polyline(&[(cx, cy), at(i, vmax)], AXIS, look.thin));
        let (x, y) = (
            cx + (rad + font * 1.2) * ang(i).cos(),
            cy + (rad + font * 1.2) * ang(i).sin(),
        );
        label(
            c,
            [x - font * 5.0, y - font, x + font * 5.0, y + font],
            Align::Center,
            font,
            TEXT,
            out,
        );
    }
    let style = p.style.as_deref().unwrap_or("standard");
    for s in ss {
        let pts: Vec<(f64, f64)> = (0..ncat)
            .map(|i| at(i, s.vals.get(i).copied().flatten().unwrap_or(vmin)))
            .collect();
        let mut closed = pts.clone();
        closed.push(pts[0]);
        if style == "filled" {
            let Rgba(cr, cg, cb, _) = s.color;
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
                fill: Some(Paint::Solid {
                    color: Rgba(cr, cg, cb, 140),
                }),
                stroke: None,
            });
        }
        if !s.opts.no_line {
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
}

/// Value bands of a surface chart: a nice step over the values (at most 8 bands).
fn surface_bands(ss: &[Ser]) -> Vec<(f64, f64)> {
    let vals: Vec<f64> = ss
        .iter()
        .flat_map(|s| s.vals.iter().flatten().copied())
        .collect();
    let (Some(lo), Some(hi)) = (
        vals.iter().copied().reduce(f64::min),
        vals.iter().copied().reduce(f64::max),
    ) else {
        return Vec::new();
    };
    let step = nice_step((hi - lo).max(1e-9), 5.0);
    let (lo, hi) = (
        (lo / step).floor() * step,
        ((hi / step).ceil() * step).max(lo + step),
    );
    let n = (((hi - lo) / step).round() as usize).clamp(1, 8);
    let step = (hi - lo) / n as f64;
    (0..n)
        .map(|i| (lo + step * i as f64, lo + step * (i + 1) as f64))
        .collect()
}

/// §21.2.2.203 surfaceChart, seen from above (as the contour view): categories across, series down,
/// each cell coloured by the value band of its value.
#[allow(clippy::too_many_arguments)]
fn draw_surface(
    ss: &[Ser],
    bands: &[(f64, f64)],
    [l, t, r, b]: [f64; 4],
    font: f64,
    color: &ColorFn<'_>,
    label: &mut LabelFn<'_>,
    out: &mut Vec<Command>,
) {
    let ncat = ss.iter().map(|s| s.vals.len()).max().unwrap_or(0);
    if ncat == 0 || ss.is_empty() || bands.is_empty() {
        return;
    }
    let (pl, pt, pr, pb) = (l + font * 5.0, t + font * 0.5, r, b - font * 1.8);
    let (cw, ch) = ((pr - pl) / ncat as f64, (pb - pt) / ss.len() as f64);
    let band = |v: f64| {
        bands
            .iter()
            .position(|(a, z)| v >= *a && v <= *z)
            .unwrap_or(if v < bands[0].0 { 0 } else { bands.len() - 1 })
    };
    for (si, s) in ss.iter().enumerate() {
        let y = pb - (si + 1) as f64 * ch;
        label(
            &s.name,
            [l, y, pl - 3.0, y + ch],
            Align::Right,
            font,
            TEXT,
            out,
        );
        for i in 0..ncat {
            if let Some(v) = s.vals.get(i).copied().flatten() {
                out.push(rect(
                    pl + i as f64 * cw,
                    y,
                    cw + 0.3,
                    ch + 0.3,
                    color(None, band(v)),
                ));
            }
        }
    }
    for i in 0..ncat {
        let c = ss
            .iter()
            .find_map(|s| s.cats.get(i).filter(|c| !c.is_empty()).cloned())
            .unwrap_or_else(|| (i + 1).to_string());
        let x = pl + i as f64 * cw;
        label(&c, [x, pb + 1.0, x + cw, b], Align::Center, font, TEXT, out);
    }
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
        assert_eq!(fmt_num(2.5, &Locale::VI_VN), "2,5");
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
        assert_eq!(f.equation(&Locale::VI_VN), "y = 2e^0,5x");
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
        assert_eq!(f.equation(&Locale::EN_US), "y = 1x^2 − 2x + 3");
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
        assert!(labels.iter().any(|l| l.starts_with("R² = ")), "{labels:?}");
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
            .filter(|(_, r)| r[0] > 300.0 && r[2] < 350.0)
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
