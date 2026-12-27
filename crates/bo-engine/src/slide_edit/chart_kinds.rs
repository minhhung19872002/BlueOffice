//! The chart types of the Insert Chart window that are more than a chart group (§21.2.2.145
//! plotArea): scatter charts with and without lines (§21.2.2.162 scatterStyle, §21.2.2.194 smooth),
//! lines with markers (§21.2.2.106 marker), bubbles with their sizes, and combinations of groups.

use super::chart::{series_of, ChartData, SeriesData};
use bo_model::sheet::{Chart, ChartKind, ChartPlot, ChartSeries, Marker};
use serde::{Deserialize, Serialize};

/// The type names this module adds to those of `bo_sheet::chart`.
pub(crate) const KINDS: &[&str] = &[
    "lineMarker",
    "stackedLineMarker",
    "percentLineMarker",
    "scatter",
    "scatterSmoothMarker",
    "scatterSmooth",
    "scatterLinesMarker",
    "scatterLines",
    "bubble",
    "combo",
    "comboSecondary",
    "comboAreaColumn",
    "comboCustom",
];

/// The type and the axis of one series of a combination.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComboSeries {
    /// `column`, `stackedColumn`, `line`, `lineMarker`, `area` or `stackedArea`.
    pub kind: String,
    /// On the secondary value axis.
    #[serde(default)]
    pub secondary: bool,
}

/// The types a series of a combination can have.
const COMBO_KINDS: &[&str] = &[
    "column",
    "stackedColumn",
    "line",
    "lineMarker",
    "area",
    "stackedArea",
];

fn marked(s: &ChartSeries) -> bool {
    s.marker.as_ref().is_some_and(|m| m.symbol != "none")
}

/// The name of a type with markers or lines of its own; `None` where `bo_sheet::chart::type_name`
/// says it all.
pub(crate) fn name_of(c: &Chart) -> Option<&'static str> {
    let [p] = c.plots.as_slice() else {
        let stock = c.plots.iter().any(|p| p.kind == ChartKind::Stock);
        return combo_of(c).filter(|_| !stock).map(|list| {
            ["combo", "comboSecondary", "comboAreaColumn"]
                .into_iter()
                .find(|k| preset(k, list.len()).as_ref() == Some(&list))
                .unwrap_or("comboCustom")
        });
    };
    match p.kind {
        ChartKind::Line if !p.three_d => {
            let shown = |s: &ChartSeries| s.marker.is_none() && c.format.markers || marked(s);
            let on = !p.series.is_empty() && p.series.iter().all(shown);
            on.then_some(match p.grouping.as_deref() {
                Some("stacked") => "stackedLineMarker",
                Some("percentStacked") => "percentLineMarker",
                _ => "lineMarker",
            })
        }
        ChartKind::Scatter => {
            let all = |f: fn(&ChartSeries) -> bool| p.series.iter().all(f);
            // Without a marker of its own a series has the circles of a new chart.
            let none = all(|s| s.marker.as_ref().is_some_and(|m| m.symbol == "none"));
            Some(match (all(|s| s.no_line), all(|s| s.smooth), none) {
                (true, _, _) => "scatter",
                (_, true, false) => "scatterSmoothMarker",
                (_, true, true) => "scatterSmooth",
                (_, false, false) => "scatterLinesMarker",
                (_, false, true) => "scatterLines",
            })
        }
        ChartKind::Bubble => Some("bubble"),
        _ => None,
    }
}

/// Gives the series of `plots` the markers and lines of the type `kind` (other types than those with
/// lines keep neither).
pub(crate) fn shape(kind: &str, plots: &mut [ChartPlot]) {
    let circle = || {
        Some(Marker {
            symbol: "circle".into(),
            size: Some(5),
            outline: None,
        })
    };
    let none = || {
        Some(Marker {
            symbol: "none".into(),
            ..Marker::default()
        })
    };
    for s in plots.iter_mut().flat_map(|p| &mut p.series) {
        s.no_line = kind == "scatter";
        s.smooth = kind.starts_with("scatterSmooth");
        s.marker = match kind {
            "scatter" => circle(),
            _ if kind.ends_with("Marker") && kind != "radarMarker" => circle(),
            "scatterSmooth" | "scatterLines" | "line" | "stackedLine" | "percentLine" => none(),
            _ => None,
        };
    }
}

/// The groups of a chart of type `kind` over the grid `d`; `None` for a type of
/// `bo_sheet::chart::plot_for`.
pub(crate) fn plots(kind: &str, d: &ChartData) -> Option<Vec<ChartPlot>> {
    if let Some(list) = preset(kind, d.series.len()) {
        return combine(&list, series_of(d));
    }
    if !KINDS.contains(&kind) {
        return None;
    }
    let base = match kind {
        _ if kind.starts_with("scatter") => "scatter",
        _ => kind.strip_suffix("Marker").unwrap_or(kind),
    };
    let mut p = bo_sheet::chart::plot_for(base);
    p.series = series_of(d);
    if kind == "bubble" {
        p.series = paired(p.series);
    }
    let mut out = vec![p];
    shape(kind, &mut out);
    Some(out)
}

/// Bubbles come from pairs of columns: Y, then the size (§21.2.2.22 bubbleSize).
fn paired(all: Vec<ChartSeries>) -> Vec<ChartSeries> {
    let mut out = Vec::new();
    let mut it = all.into_iter();
    while let Some(mut y) = it.next() {
        if let Some(size) = it.next() {
            y.size_ref = size.val_ref;
            y.sizes = size.values;
        }
        out.push(y);
    }
    out
}

/// The columns of the grid the series of `c` take.
pub(crate) fn columns(c: &Chart) -> Vec<SeriesData> {
    let mut out = Vec::new();
    for p in &c.plots {
        for s in &p.series {
            out.push(SeriesData {
                name: s.name.clone().unwrap_or_default(),
                values: s.values.clone(),
            });
            if p.kind == ChartKind::Bubble {
                out.push(SeriesData {
                    name: "Size".into(),
                    values: if s.sizes.is_empty() {
                        vec![Some(1.0); s.values.len()]
                    } else {
                        s.sizes.clone()
                    },
                });
            }
        }
    }
    out
}

/// The series of the grid `d` as those of `c` refer to it.
pub(crate) fn references(c: &Chart, d: &ChartData) -> Vec<ChartSeries> {
    let all = series_of(d);
    if c.plots.iter().any(|p| p.kind == ChartKind::Bubble) {
        paired(all)
    } else {
        all
    }
}

/// The categories of a scatter or bubble chart are numbers.
pub(crate) fn numeric(c: &Chart) -> bool {
    !c.plots.is_empty()
        && c.plots
            .iter()
            .all(|p| matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble))
}

/// The series of the combination `kind` of `n` series: the first half (rounded up) in the first type
/// (measured on the reference app: two of three are columns).
fn preset(kind: &str, n: usize) -> Option<Vec<ComboSeries>> {
    let (first, rest, secondary) = match kind {
        "combo" | "comboCustom" => ("column", "line", false),
        "comboSecondary" => ("column", "line", true),
        "comboAreaColumn" => ("stackedArea", "column", false),
        _ => return None,
    };
    let half = n.div_ceil(2);
    Some(
        (0..n)
            .map(|i| ComboSeries {
                kind: if i < half { first } else { rest }.to_owned(),
                secondary: secondary && i >= half,
            })
            .collect(),
    )
}

/// The type and axis of each series of a chart of several groups; `None` when a combination of this
/// module does not describe it.
pub(crate) fn combo_of(c: &Chart) -> Option<Vec<ComboSeries>> {
    if c.plots.len() < 2 {
        return None;
    }
    let mut out = Vec::new();
    for p in &c.plots {
        let stacked = match p.grouping.as_deref() {
            Some("stacked") => true,
            Some("percentStacked") => return None,
            _ => false,
        };
        if p.three_d || p.bar_dir.as_deref() == Some("bar") {
            return None;
        }
        for s in &p.series {
            let marker = s.marker.is_none() && c.format.markers || marked(s);
            let kind = match (&p.kind, stacked) {
                (ChartKind::Bar, false) => "column",
                (ChartKind::Bar, true) => "stackedColumn",
                (ChartKind::Area, false) => "area",
                (ChartKind::Area, true) => "stackedArea",
                (ChartKind::Line, false) if marker => "lineMarker",
                (ChartKind::Line, false) => "line",
                _ => return None,
            };
            out.push(ComboSeries {
                kind: kind.to_owned(),
                secondary: p.secondary,
            });
        }
    }
    Some(out)
}

/// `series` in the groups `list` asks for: one per type and axis (lines with and without markers
/// share one), areas under columns under lines. `None` for an unknown type, or when nothing is left
/// on the primary axis.
pub(crate) fn combine(list: &[ComboSeries], series: Vec<ChartSeries>) -> Option<Vec<ChartPlot>> {
    if list.len() != series.len()
        || list.iter().all(|s| s.secondary)
        || list.iter().any(|s| !COMBO_KINDS.contains(&s.kind.as_str()))
    {
        return None;
    }
    let group = |s: &ComboSeries| s.kind.strip_suffix("Marker").unwrap_or(&s.kind).to_owned();
    let mut plots: Vec<(String, ChartPlot)> = Vec::new();
    for (want, s) in list.iter().zip(series) {
        let kind = group(want);
        let mut one = [ChartPlot {
            series: vec![s],
            ..ChartPlot::default()
        }];
        shape(&want.kind, &mut one);
        let at = plots
            .iter()
            .position(|(k, p)| *k == kind && p.secondary == want.secondary);
        let at = at.unwrap_or_else(|| {
            let mut p = bo_sheet::chart::plot_for(&kind);
            p.secondary = want.secondary;
            plots.push((kind, p));
            plots.len() - 1
        });
        plots[at].1.series.extend(one[0].series.pop());
    }
    // The primary axis first, as the reader expects it.
    plots.sort_by_key(|(_, p)| {
        let layer = match p.kind {
            ChartKind::Area => 0,
            ChartKind::Bar => 1,
            _ => 2,
        };
        (p.secondary, layer)
    });
    Some(plots.into_iter().map(|(_, p)| p).collect())
}

/// `d` with its series in the order of the groups `list` asks for: the workbook lists them as the
/// chart does. With the groups, where each of the series was.
pub(crate) fn in_order(
    list: &[ComboSeries],
    d: &mut ChartData,
) -> Option<(Vec<ChartPlot>, Vec<usize>)> {
    let plots = combine(list, series_of(d))?;
    let was = series_of(d);
    let order: Vec<usize> = (plots.iter().flat_map(|p| &p.series))
        .filter_map(|s| was.iter().position(|o| o.val_ref == s.val_ref))
        .collect();
    let (columns, list): (Vec<SeriesData>, Vec<ComboSeries>) = order
        .iter()
        .filter_map(|&i| Some((d.series.get(i)?.clone(), list.get(i)?.clone())))
        .unzip();
    d.series = columns;
    Some((combine(&list, series_of(d))?, order))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::chart::{chart_xml, data_of, kind_name, plots_of};
    use super::*;

    fn grid(n: usize) -> ChartData {
        ChartData {
            categories: ["0.7", "1.8", "2.6"].map(String::from).to_vec(),
            series: (0..n)
                .map(|i| SeriesData {
                    name: format!("S{}", i + 1),
                    values: vec![Some(2.7), Some(3.2 + i as f64), Some(0.8)],
                })
                .collect(),
        }
    }

    fn written(c: &Chart) -> Chart {
        let part = "/ppt/charts/chart1.xml";
        bo_xlsx::chart_write::parse_chart_part(&chart_xml(c, "rId1"), part).unwrap()
    }

    #[test]
    fn every_type_is_written_and_read_as_itself() {
        for kind in KINDS.iter().filter(|k| **k != "comboCustom") {
            let mut c = Chart {
                plots: plots_of(kind, None, &grid(4)).unwrap(),
                ..Chart::default()
            };
            assert_eq!(kind_name(&c), *kind);
            super::super::chart::first_look(&mut c, None);
            let back = written(&c);
            assert_eq!(kind_name(&back), *kind);
            assert_eq!(data_of(&back).series.len(), 4, "{kind}");
        }
    }

    #[test]
    fn bubbles_take_pairs_of_columns() {
        let plots = plots_of("bubble", None, &grid(3)).unwrap();
        let s = &plots[0].series;
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].size_ref.as_deref(), Some("Sheet1!$C$2:$C$4"));
        assert_eq!(s[0].sizes, [Some(2.7), Some(4.2), Some(0.8)]);
        assert_eq!(s[1].sizes, []);
    }

    #[test]
    fn two_of_three_series_are_columns() {
        let plots = plots_of("comboSecondary", None, &grid(3)).unwrap();
        let counts: Vec<_> = plots
            .iter()
            .map(|p| (p.series.len(), p.secondary))
            .collect();
        assert_eq!(counts, [(2, false), (1, true)]);
    }

    #[test]
    fn a_custom_combination_orders_the_grid_by_its_groups() {
        let s = |kind: &str, secondary| ComboSeries {
            kind: kind.into(),
            secondary,
        };
        let list = [s("lineMarker", false), s("column", false), s("line", true)];
        let mut d = grid(3);
        let (plots, order) = in_order(&list, &mut d).unwrap();
        assert_eq!(order, [1, 0, 2]);
        let names: Vec<_> = d.series.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["S2", "S1", "S3"]);
        let c = Chart {
            plots,
            ..Chart::default()
        };
        assert_eq!(kind_name(&c), "comboCustom");
        let want = [s("column", false), s("lineMarker", false), s("line", true)];
        assert_eq!(combo_of(&written(&c)).unwrap(), want);
        // Something has to stand on the primary axis.
        assert!(combine(&[s("line", true)], series_of(&grid(1))).is_none());
        assert!(combine(&[s("pie", false)], series_of(&grid(1))).is_none());
    }
}
