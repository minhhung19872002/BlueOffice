//! Extended charts ([MS-ODRAWXML] 2.24, namespace `http://schemas.microsoft.com/office/drawing/2014/chartex`):
//! waterfall, treemap, sunburst, histogram, pareto, box & whisker and funnel. A `cx:chartSpace` keeps its
//! data in `cx:chartData/cx:data` (string and numeric dimensions with cached points) and its series in
//! `cx:chart/cx:plotArea/cx:plotAreaRegion/cx:series@layoutId`.

use crate::chart::Node;
use crate::chart_format as cf;
use bo_model::chart_style::{ChartFormat, DataLabels, PartStyle, StyleEntry, StyleFill};
use bo_model::sheet::{Chart, ChartColor, ChartKind, ChartPlot, ChartSeries};
use bo_opc::xml::escape;
use std::fmt::Write;

/// Chartex namespace.
pub const CX_NS: &str = "http://schemas.microsoft.com/office/drawing/2014/chartex";
/// Content type of a chartex part.
pub const CT_CHARTEX: &str = "application/vnd.ms-office.chartex+xml";
/// Relationship type from a drawing to a chartex part.
pub const REL_CHARTEX: &str = "http://schemas.microsoft.com/office/2014/relationships/chartEx";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const R_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A data dimension of `cx:data`: its kind (`cat`, `val`, `size` …), formula and levels of points.
struct Dim {
    ty: String,
    f: Option<String>,
    /// Levels, each `ptCount` long (missing points `None`).
    levels: Vec<Vec<Option<String>>>,
}

fn dims(data: &Node) -> Vec<Dim> {
    data.children
        .iter()
        .filter(|d| d.name == "strDim" || d.name == "numDim")
        .map(|d| Dim {
            ty: d.attr("type").unwrap_or("val").to_owned(),
            f: d.child("f")
                .map(|f| f.text.trim().to_owned())
                .filter(|f| !f.is_empty()),
            levels: d
                .children
                .iter()
                .filter(|l| l.name == "lvl")
                .map(|l| {
                    let declared = l.attr("ptCount").and_then(|v| v.trim().parse().ok());
                    let declared = declared.unwrap_or(0usize).min(100_000);
                    let last = l
                        .children
                        .iter()
                        .filter(|p| p.name == "pt")
                        .filter_map(|p| p.attr("idx")?.trim().parse::<usize>().ok())
                        .filter(|i| *i < declared)
                        .max()
                        .map_or(0, |i| i + 1);
                    let n = crate::chart::point_count(declared, last);
                    let mut v = vec![None; n];
                    for p in l.children.iter().filter(|p| p.name == "pt") {
                        if let Some(i) = p.attr("idx").and_then(|i| i.trim().parse::<usize>().ok())
                        {
                            if i < n {
                                v[i] = Some(p.text.clone());
                            }
                        }
                    }
                    v
                })
                .collect(),
        })
        .collect()
}

fn text_of(n: &Node) -> String {
    let mut out = n.text.clone();
    for c in &n.children {
        out.push_str(&text_of(c));
    }
    out
}

/// The text of a `cx:tx`: rich text, or the value of its `cx:txData`, whose formula is no part of it.
fn words(tx: &Node) -> String {
    match tx.child("txData") {
        Some(d) => d.child("v").map(text_of).unwrap_or_default(),
        None => text_of(tx),
    }
}

/// The chart of a `cx:chartSpace` (`dom` its root).
pub(crate) fn parse_chartex(dom: &Node, raw: &[u8], part: &str) -> Option<Chart> {
    let raw = std::str::from_utf8(raw).ok();
    let data: Vec<(String, Vec<Dim>)> = dom
        .child("chartData")?
        .children
        .iter()
        .filter(|d| d.name == "data")
        .map(|d| (d.attr("id").unwrap_or("0").to_owned(), dims(d)))
        .collect();
    let chart = dom.child("chart")?;
    let mut out = Chart {
        part: part.to_owned(),
        ..Chart::default()
    };
    out.title = chart
        .child("title")
        .and_then(|t| t.child("tx"))
        .map(words)
        .map(|t| t.trim().to_owned())
        .filter(|t| !t.is_empty());
    // A title without text is there with the application's words.
    out.auto_title = out.title.is_none() && chart.child("title").is_some();
    out.legend = chart
        .child("legend")
        .map(|l| l.attr("pos").unwrap_or("t").to_owned());
    let region = chart.child("plotArea")?.child("plotAreaRegion")?;
    let series: Vec<&Node> = region
        .children
        .iter()
        .filter(|s| s.name == "series")
        .collect();
    let pareto = series
        .iter()
        .any(|s| s.attr("layoutId") == Some("paretoLine"));
    let mut plot = ChartPlot::default();
    let mut labels = None;
    let mut part_line = None;
    let mut ex = bo_model::chart_style::ExSwitches::default();
    for s in series {
        let layout = s.attr("layoutId").unwrap_or("");
        let kind = match layout {
            "waterfall" => ChartKind::Waterfall,
            "treemap" => ChartKind::Treemap,
            "sunburst" => ChartKind::Sunburst,
            "funnel" => ChartKind::Funnel,
            "regionMap" => ChartKind::RegionMap,
            "boxWhisker" => ChartKind::BoxWhisker,
            "clusteredColumn" if pareto => ChartKind::Pareto,
            "clusteredColumn" => ChartKind::Histogram,
            // The pareto line is drawn from its owner series.
            "paretoLine" => continue,
            other => ChartKind::Other(other.to_owned()),
        };
        plot.kind = kind;
        let mut cs = ChartSeries {
            name: s
                .child("tx")
                .map(words)
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty()),
            ..ChartSeries::default()
        };
        // spPr / dataPt: the series' and points' own colours; dataLabels: what the labels show.
        cs.fill = s.child("spPr").and_then(cf::fill_color);
        if let Some(sp) = s.child("spPr").filter(|sp| sp.child("ln").is_some()) {
            part_line.get_or_insert_with(|| line_of(sp));
        }
        cs.point_fills = s
            .children
            .iter()
            .filter(|d| d.name == "dataPt")
            .filter_map(|d| {
                let k = d.attr("idx")?.trim().parse().ok()?;
                Some((k, d.child("spPr").and_then(cf::fill_color)?))
            })
            .collect();
        if plot.kind != ChartKind::RegionMap && labels.is_none() {
            labels = labels_of(s);
        }
        let id = s.child("dataId").and_then(|d| d.attr("val")).unwrap_or("0");
        let mut map =
            (plot.kind == ChartKind::RegionMap).then(|| crate::chartex_map::parse(s, raw));
        if let Some((_, ds)) = data.iter().find(|(i, _)| i == id) {
            for d in ds {
                match d.ty.as_str() {
                    // A map of categories: `cx:strDim type="colorStr"`.
                    "colorStr" => {
                        if let Some(m) = map.as_mut() {
                            m.categorical = true;
                            m.text_values = d
                                .levels
                                .first()
                                .map(|l| l.iter().map(|p| p.clone().unwrap_or_default()).collect())
                                .unwrap_or_default();
                            // No numbers: one missing value per point.
                            cs.values = vec![None; m.text_values.len()];
                        }
                        cs.val_ref.clone_from(&d.f);
                    }
                    "cat" => {
                        cs.cat_ref.clone_from(&d.f);
                        cs.levels = d
                            .levels
                            .iter()
                            .map(|l| l.iter().map(|p| p.clone().unwrap_or_default()).collect())
                            .collect();
                        cs.categories = cs.levels.first().cloned().unwrap_or_default();
                    }
                    "val" | "size" | "y" | "colorVal" => {
                        cs.val_ref.clone_from(&d.f);
                        cs.values = d
                            .levels
                            .first()
                            .map(|l| {
                                l.iter()
                                    .map(|p| {
                                        p.as_deref().and_then(|v| v.trim().parse::<f64>().ok())
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                    }
                    _ => {}
                }
            }
        }
        if matches!(plot.kind, ChartKind::Treemap | ChartKind::Sunburst) {
            cs.point_fills = leaf_fills(&cs.levels, &cs.point_fills);
        }
        if let Some(lp) = s.child("layoutPr") {
            let seen = |name: &str| {
                let v = lp.child("visibility")?.attr(name)?;
                Some(v == "1" || v == "true")
            };
            ex.no_connectors |= seen("connectorLines") == Some(false);
            ex.no_mean |= seen("meanMarker") == Some(false);
            ex.mean_line |= seen("meanLine") == Some(true);
            // On unless it says otherwise.
            ex.points |= plot.kind == ChartKind::BoxWhisker && seen("nonoutliers") != Some(false);
            ex.banner |=
                lp.child("parentLabelLayout").and_then(|p| p.attr("val")) == Some("banner");
            if let Some(st) = lp.child("subtotals") {
                cs.subtotals = st
                    .children
                    .iter()
                    .filter(|i| i.name == "idx")
                    .filter_map(|i| i.attr("val").and_then(|v| v.trim().parse().ok()))
                    .collect();
            }
            // Histogram bins: `count:n` or `size:w` (automatic when absent).
            if let Some(b) = lp.child("binning") {
                // The bin count / size is the element's text (an attribute in some writers).
                let value = |n: &Node| {
                    let t = n.text.trim();
                    if t.is_empty() {
                        n.attr("val").map(|v| v.trim().to_owned())
                    } else {
                        Some(t.to_owned())
                    }
                };
                plot.style = b
                    .child("binCount")
                    .and_then(value)
                    .map(|v| format!("count:{v}"))
                    .or_else(|| {
                        b.child("binSize")
                            .and_then(value)
                            .map(|v| format!("size:{v}"))
                    });
            }
            if let Some(q) = lp
                .child("statistics")
                .and_then(|st| st.attr("quartileMethod"))
            {
                plot.style = Some(q.to_owned());
            }
        }
        plot.series.push(cs);
        if let Some(m) = map {
            out.map.get_or_insert(m);
        }
    }
    // cx:catScaling@gapWidth: a share of a bar; what the type has anyway is not kept.
    let gap = plot.kind.ex_gap().and_then(|usual| {
        let axes = chart.child("plotArea")?.children.iter();
        let mut scales = axes.filter_map(|a| a.child("catScaling")?.attr("gapWidth"));
        let gap = scales.next()?.trim().parse::<f64>().ok()?;
        let gap = (gap.clamp(0.0, 5.0) * 100.0).round() as u32;
        (gap != usual).then_some(gap)
    });
    out.plots = vec![plot];
    // Chart space and plot area shape / text properties (the same elements as a c:chartSpace).
    out.format = cf::read_format(dom, chart);
    // Not an element of [MS-ODRAWXML] 2.24 chartSpace.
    out.format.rounded = false;
    out.format.ex = ex;
    read_axes(chart, &mut out);
    out.format.data_labels = labels;
    out.format.gap_width = gap;
    out.format.part_line = part_line;
    // The size every title has that says none.
    out.format.title_size = out.format.title_size.filter(|s| *s != TITLE_SIZE);
    Some(out)
}

/// The line of shape properties: its colour (`None` = none) and its width in EMU, 9525 where the file
/// gives none (measured: 0.75 pt).
fn line_of(sp: &Node) -> (Option<ChartColor>, u32) {
    let width = sp
        .child("ln")
        .and_then(|l| l.attr("w")?.trim().parse().ok());
    (cf::line_color(sp), width.unwrap_or(9_525))
}

/// The words of an axis title without text, in the reference with an English interface.
const AXIS_TITLE: &str = "Axis Title";

/// `cx:axis` ([MS-ODRAWXML] 2.24): which are shown, their gridlines, labels and titles.
fn read_axes(chart: &Node, out: &mut Chart) {
    let axes = chart.child("plotArea").map_or(&[][..], |p| &p.children);
    let of = |scaling: &str| {
        axes.iter()
            .find(|a| a.name == "axis" && a.child(scaling).is_some())
    };
    let title = |a: &Node| {
        let text = a.child("title")?.child("tx").map(words).unwrap_or_default();
        let text = text.trim();
        Some(if text.is_empty() { AXIS_TITLE } else { text }.to_owned())
    };
    let hidden = |a: &Node| matches!(a.attr("hidden"), Some("1" | "true"));
    let bare = |a: &Node| a.child("tickLabels").is_none().then(|| "none".to_owned());
    if let Some(a) = of("catScaling") {
        out.axes.cat.deleted = hidden(a);
        out.axes.cat.label_pos = bare(a);
        out.format.cat_grid = a.child("majorGridlines").is_some();
        out.x_title = title(a);
    }
    if let Some(a) = of("valScaling") {
        out.axes.val.deleted = hidden(a);
        out.axes.val.label_pos = bare(a);
        out.format.hide_val_grid = a.child("majorGridlines").is_none();
        out.y_title = title(a);
    }
}

/// A fill of shape properties or of a line.
fn fill_of(n: &Node) -> StyleFill {
    let color = |name: &str| n.child(name).and_then(cf::color_of);
    if let Some(c) = color("solidFill") {
        return StyleFill::Solid(c);
    }
    if let Some(g) = n.child("gradFill") {
        let mut stops: Vec<(u32, ChartColor)> = g
            .child("gsLst")
            .into_iter()
            .flat_map(|l| &l.children)
            .filter_map(|s| {
                let pos = s.attr("pos")?.trim().parse::<u32>().ok()?;
                Some((pos.min(100_000), cf::color_of(s)?))
            })
            .take(100)
            .collect();
        stops.sort_by_key(|s| s.0);
        let turn = |l: &Node| l.attr("ang").and_then(|a| a.trim().parse().ok());
        let angle = if g.child("path").is_some() {
            None
        } else {
            Some(g.child("lin").and_then(turn).unwrap_or(0))
        };
        if !stops.is_empty() {
            return StyleFill::Gradient(stops, angle);
        }
    }
    if let Some(p) = n.child("pattFill") {
        let part = |name: &str| p.child(name).and_then(cf::color_of);
        if let (Some(preset), Some(fg), Some(bg)) = (p.attr("prst"), part("fgClr"), part("bgClr")) {
            return StyleFill::Pattern(preset.to_owned(), fg, bg);
        }
    }
    StyleFill::None
}

/// One entry of a style part ([MS-ODRAWXML] 2.24 CT_StyleEntry).
fn style_entry(e: &Node) -> StyleEntry {
    let sp = e.child("spPr");
    let text = e.child("defRPr");
    let attr = |n: &str| text.and_then(|t| t.attr(n));
    StyleEntry {
        fill: sp.map(fill_of).unwrap_or_default(),
        line: sp.and_then(|s| s.child("ln")).and_then(|l| {
            let w = l.attr("w").and_then(|w| w.trim().parse().ok());
            let f = fill_of(l);
            // Without a width .75 pt (measured).
            (f != StyleFill::None).then(|| (f, w.unwrap_or(9_525)))
        }),
        color: e.child("fontRef").and_then(cf::color_of),
        size: attr("sz").and_then(|v| v.trim().parse().ok()).unwrap_or(0),
        bold: matches!(attr("b"), Some("1" | "true")),
        caps: attr("cap") == Some("all"),
        spacing: attr("spc").and_then(|v| v.trim().parse().ok()).unwrap_or(0),
        inset: e.child("bodyPr").is_some_and(|b| b.attr("lIns").is_some()),
    }
}

/// A chart style part ([MS-ODRAWXML] 2.24 cs:chartStyle).
pub(crate) fn part_style(style: &[u8], name: &str) -> Option<PartStyle> {
    let dom = crate::chart::parse_dom(style, name).filter(|d| d.name == "chartStyle")?;
    let entry = |n: &str| dom.child(n).map(style_entry).unwrap_or_default();
    let mods = dom.child("chartArea").and_then(|a| a.attr("mods"));
    let may = |m: &str| mods.is_some_and(|l| l.split_whitespace().any(|x| x == m));
    Some(PartStyle {
        area: entry("chartArea"),
        area_optional: (may("allowNoFillOverride"), may("allowNoLineOverride")),
        point: entry("dataPoint"),
        point_line: entry("dataPointLine"),
        title: entry("title"),
        axis_title: entry("axisTitle"),
        category: entry("categoryAxis"),
        value: entry("valueAxis"),
        grid: entry("gridlineMajor"),
        series_line: entry("seriesLine"),
        legend: entry("legend"),
        label: entry("dataLabel"),
    })
}

/// Size of the title of an extended chart in hundredths of a point.
const TITLE_SIZE: u32 = 1_400;

/// The place of each leaf of a tree among all its nodes: a branch comes before its branches and
/// leaves, as `cx:dataPt@idx` counts them (measured: with branches of 3, 2 and 3 leaves 0, 4 and 7
/// are the branches). Beside it the nodes of the branches above, the topmost first.
fn tree_nodes(levels: &[Vec<String>]) -> Vec<(usize, Vec<usize>)> {
    let Some((leaves, above)) = levels.split_first() else {
        return Vec::new();
    };
    let name = |l: &Vec<String>, i: usize| l.get(i).cloned().unwrap_or_default();
    let mut next = 0;
    let mut open: Vec<(String, usize)> = Vec::new();
    (0..leaves.len())
        .map(|i| {
            for (depth, level) in above.iter().rev().enumerate() {
                let n = name(level, i);
                if open.get(depth).is_none_or(|o| o.0 != n) {
                    open.truncate(depth);
                    open.push((n, next));
                    next += 1;
                }
            }
            next += 1;
            (next - 1, open.iter().map(|o| o.1).collect())
        })
        .collect()
}

/// The colours of the leaves from those of the nodes of a tree: their own, else that of the nearest
/// branch.
fn leaf_fills(levels: &[Vec<String>], fills: &[(usize, ChartColor)]) -> Vec<(usize, ChartColor)> {
    let of = |n: usize| fills.iter().find(|f| f.0 == n).map(|f| f.1.clone());
    tree_nodes(levels)
        .into_iter()
        .enumerate()
        .filter_map(|(i, (leaf, above))| {
            let c = of(leaf).or_else(|| above.iter().rev().find_map(|n| of(*n)))?;
            Some((i, c))
        })
        .collect()
}

/// `cx:txPr` of one element (or its `cx:rich` with the `text` of a title), where the chart's text has
/// a look of its own. The reference spreadsheet takes neither the text properties of the chart space
/// nor default run properties alone: each element says its own, and once more at the end of the
/// paragraph (measured on a funnel). Labels keep their colour, which goes with the shape under them.
fn text_pr(fmt: &ChartFormat, tag: &str, text: Option<&str>) -> String {
    let own = text.is_some() && (fmt.title_size.is_some() || fmt.title_bold);
    if fmt.font_size.is_none() && !fmt.has_text_look() && !own {
        return String::new();
    }
    let size = match text {
        Some(_) => fmt.title_size.unwrap_or(TITLE_SIZE),
        None => fmt.font_size.unwrap_or(900),
    };
    let bold = if text.is_some() && fmt.title_bold {
        " b=\"1\""
    } else {
        ""
    };
    let attrs = format!("sz=\"{}\"{bold}", size.clamp(100, 400_000));
    let look = if tag == LABELS {
        String::new()
    } else {
        cf::text_props(fmt)
    };
    let end = match text {
        Some(t) => format!(
            "<a:r><a:rPr lang=\"en-US\" {attrs}>{look}</a:rPr><a:t>{}</a:t></a:r>",
            escape(t)
        ),
        None => format!("<a:endParaRPr lang=\"en-US\" {attrs}>{look}</a:endParaRPr>"),
    };
    let tag = if text.is_some() { "cx:rich" } else { "cx:txPr" };
    format!("<{tag}><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr {attrs}>{look}</a:defRPr></a:pPr>{end}</a:p></{tag}>")
}

/// [`text_pr`] of data labels.
const LABELS: &str = "dataLabels";

fn str_dim(out: &mut String, f: Option<&str>, levels: &[Vec<String>]) {
    str_dim_of(out, "cat", f, levels);
}

fn str_dim_of(out: &mut String, ty: &str, f: Option<&str>, levels: &[Vec<String>]) {
    let _ = write!(out, "<cx:strDim type=\"{ty}\">");
    if let Some(f) = f {
        let _ = write!(out, "<cx:f>{}</cx:f>", escape(f));
    }
    for l in levels {
        let _ = write!(out, "<cx:lvl ptCount=\"{}\">", l.len());
        for (i, v) in l.iter().enumerate() {
            let _ = write!(out, "<cx:pt idx=\"{i}\">{}</cx:pt>", escape(v));
        }
        out.push_str("</cx:lvl>");
    }
    out.push_str("</cx:strDim>");
}

fn num_dim(out: &mut String, ty: &str, f: Option<&str>, vals: &[Option<f64>]) {
    let _ = write!(out, "<cx:numDim type=\"{ty}\">");
    if let Some(f) = f {
        let _ = write!(out, "<cx:f>{}</cx:f>", escape(f));
    }
    let _ = write!(
        out,
        "<cx:lvl ptCount=\"{}\" formatCode=\"General\">",
        vals.len()
    );
    for (i, v) in vals.iter().enumerate() {
        if let Some(v) = v {
            let _ = write!(out, "<cx:pt idx=\"{i}\">{v}</cx:pt>");
        }
    }
    out.push_str("</cx:lvl></cx:numDim>");
}

fn text_data(out: &mut String, tag: &str, text: &str) {
    let _ = write!(
        out,
        "<cx:{tag}><cx:txData><cx:v>{}</cx:v></cx:txData></cx:{tag}>",
        escape(text)
    );
}

/// The `mc:Choice@Requires` prefix and namespace a chartex frame of `kind` needs ([MS-ODRAWXML]
/// namespaces: funnels came with the 2015/10/21 chartex namespace, region maps with the 2016/5/10
/// one, the other layouts with the 2015/9/8 one).
#[must_use]
pub fn requires(kind: Option<&ChartKind>) -> (&'static str, &'static str) {
    match kind {
        Some(ChartKind::Funnel) => (
            "cx2",
            "http://schemas.microsoft.com/office/drawing/2015/10/21/chartex",
        ),
        Some(ChartKind::RegionMap) => (
            "cx4",
            "http://schemas.microsoft.com/office/drawing/2016/5/10/chartex",
        ),
        _ => (
            "cx1",
            "http://schemas.microsoft.com/office/drawing/2015/9/8/chartex",
        ),
    }
}

/// The `cx:chartSpace` part of a chartex `chart` ([MS-ODRAWXML] 2.24; children in schema order).
#[must_use]
pub fn chartex_space_xml(chart: &Chart) -> String {
    chartex_space_xml_with(chart, None)
}

/// [`chartex_space_xml`] with a `cx:externalData` reference (relationship `external`) to an
/// embedded workbook holding the data (first child of `cx:chartData`).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn chartex_space_xml_with(chart: &Chart, external: Option<&str>) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n");
    let _ = write!(
        out,
        "<cx:chartSpace xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" xmlns:cx=\"{CX_NS}\"><cx:chartData>"
    );
    if let Some(rid) = external {
        let _ = write!(out, "<cx:externalData r:id=\"{}\"/>", escape(rid));
    }
    let plot = chart.plots.first();
    let kind = plot.map_or(ChartKind::Waterfall, |p| p.kind.clone());
    let series: Vec<&ChartSeries> = plot.map(|p| p.series.iter().collect()).unwrap_or_default();
    for (i, s) in series.iter().enumerate() {
        let _ = write!(out, "<cx:data id=\"{i}\">");
        let hierarchical = matches!(kind, ChartKind::Treemap | ChartKind::Sunburst);
        // Histograms bin raw values: no categories.
        if kind != ChartKind::Histogram {
            let levels: Vec<Vec<String>> = if s.levels.is_empty() {
                vec![s.categories.clone()]
            } else {
                s.levels.clone()
            };
            str_dim(&mut out, s.cat_ref.as_deref(), &levels);
        }
        match (&kind, chart.map.as_ref()) {
            // [MS-ODRAWXML] chartex ST_StringDimensionType colorStr: a map of categories.
            (ChartKind::RegionMap, Some(m)) if m.categorical => {
                str_dim_of(
                    &mut out,
                    "colorStr",
                    s.val_ref.as_deref(),
                    std::slice::from_ref(&m.text_values),
                );
            }
            // ST_NumericDimensionType colorVal: the values of a map's colour scale.
            (ChartKind::RegionMap, _) => {
                num_dim(&mut out, "colorVal", s.val_ref.as_deref(), &s.values);
            }
            _ => num_dim(
                &mut out,
                if hierarchical { "size" } else { "val" },
                s.val_ref.as_deref(),
                &s.values,
            ),
        }
        out.push_str("</cx:data>");
    }
    if series.is_empty() {
        out.push_str("<cx:data id=\"0\"><cx:numDim type=\"val\"><cx:lvl ptCount=\"0\" formatCode=\"General\"/></cx:numDim></cx:data>");
    }
    out.push_str("</cx:chartData><cx:chart>");
    if let Some(t) = chart.title.as_deref().filter(|t| !t.is_empty()) {
        out.push_str("<cx:title pos=\"t\" align=\"ctr\" overlay=\"0\">");
        let rich = text_pr(&chart.format, "title", Some(t));
        if rich.is_empty() {
            text_data(&mut out, "tx", t);
        } else {
            let _ = write!(out, "<cx:tx>{rich}</cx:tx>");
        }
        out.push_str("</cx:title>");
    } else if chart.auto_title {
        out.push_str("<cx:title pos=\"t\" align=\"ctr\" overlay=\"0\"/>");
    }
    out.push_str("<cx:plotArea><cx:plotAreaRegion>");
    let layout = match kind {
        ChartKind::Treemap => "treemap",
        ChartKind::Sunburst => "sunburst",
        ChartKind::Funnel => "funnel",
        ChartKind::BoxWhisker => "boxWhisker",
        ChartKind::Histogram | ChartKind::Pareto => "clusteredColumn",
        ChartKind::RegionMap => "regionMap",
        _ => "waterfall",
    };
    let map_opts = chart.map.clone().unwrap_or_default();
    for (i, s) in series.iter().enumerate() {
        // These show one series; without @hidden the reference presentation app draws the others
        // over it.
        let one = matches!(
            kind,
            ChartKind::Waterfall | ChartKind::Treemap | ChartKind::Sunburst | ChartKind::Funnel
        );
        let hidden = if one && i > 0 { " hidden=\"1\"" } else { "" };
        let _ = write!(
            out,
            "<cx:series layoutId=\"{layout}\"{hidden} uniqueId=\"{{B1E50FF3-0000-4000-8000-{i:012X}}}\">"
        );
        if let Some(n) = s.name.as_deref().filter(|n| !n.is_empty()) {
            text_data(&mut out, "tx", n);
        }
        // CT_Series: tx, spPr, valueColors, valueColorPositions, dataPt*, dataLabels, dataId.
        let fmt = &chart.format;
        // These colour their points themselves (rise / fall / total, top branch): a colour of the
        // palette on the series would paint all of them alike. That is wanted of a palette of one.
        let by_point = matches!(
            kind,
            ChartKind::Waterfall | ChartKind::Treemap | ChartKind::Sunburst
        );
        let own = s.fill.clone().or_else(|| match fmt.palette.len() {
            0 => None,
            n if by_point && n > 1 => None,
            n => fmt.palette.get(i % n).cloned(),
        });
        if let Some(c) = own.filter(|_| kind != ChartKind::RegionMap) {
            out.push_str(&cf::cx_sp_pr(&cf::series_sp_pr(&c, fmt, false)));
        }
        if kind == ChartKind::RegionMap {
            if !map_opts.categorical {
                crate::chartex_map::write_scale(&mut out, &map_opts.scale);
            }
            crate::chartex_map::write_labels(&mut out, &map_opts);
        } else {
            // dataPt: the colour of one point; in a tree the branches are counted too.
            let nodes = match kind {
                ChartKind::Treemap | ChartKind::Sunburst => tree_nodes(&s.levels),
                _ => Vec::new(),
            };
            for (k, c) in &s.point_fills {
                let k = nodes.get(*k).map_or(*k, |n| n.0);
                let _ = write!(
                    out,
                    "<cx:dataPt idx=\"{k}\">{}</cx:dataPt>",
                    cf::cx_sp_pr(&cf::series_sp_pr(c, fmt, false))
                );
            }
            data_labels(&mut out, fmt, &kind);
        }
        let _ = write!(out, "<cx:dataId val=\"{i}\"/>");
        match kind {
            ChartKind::RegionMap => crate::chartex_map::write_layout(&mut out, &map_opts),
            ChartKind::Waterfall => {
                let _ = write!(
                    out,
                    "<cx:layoutPr><cx:visibility connectorLines=\"{}\"/>",
                    u8::from(!fmt.ex.no_connectors)
                );
                if !s.subtotals.is_empty() {
                    out.push_str("<cx:subtotals>");
                    for k in &s.subtotals {
                        let _ = write!(out, "<cx:idx val=\"{k}\"/>");
                    }
                    out.push_str("</cx:subtotals>");
                }
                out.push_str("</cx:layoutPr>");
            }
            ChartKind::Treemap => {
                let _ = write!(
                    out,
                    "<cx:layoutPr><cx:parentLabelLayout val=\"{}\"/></cx:layoutPr>",
                    if fmt.ex.banner {
                        "banner"
                    } else {
                        "overlapping"
                    }
                );
            }
            ChartKind::BoxWhisker => {
                let q = plot
                    .and_then(|p| p.style.as_deref())
                    .filter(|q| *q == "inclusive")
                    .unwrap_or("exclusive");
                let _ = write!(
                    out,
                    "<cx:layoutPr><cx:visibility meanLine=\"{}\" meanMarker=\"{}\" nonoutliers=\"{}\" outliers=\"1\"/><cx:statistics quartileMethod=\"{q}\"/></cx:layoutPr>",
                    u8::from(fmt.ex.mean_line),
                    u8::from(!fmt.ex.no_mean),
                    u8::from(fmt.ex.points)
                );
            }
            ChartKind::Histogram => {
                out.push_str("<cx:layoutPr><cx:binning intervalClosed=\"r\">");
                match plot.and_then(|p| p.style.as_deref()) {
                    Some(st) if st.starts_with("count:") => {
                        let _ = write!(out, "<cx:binCount val=\"{}\"/>", &st[6..]);
                    }
                    Some(st) if st.starts_with("size:") => {
                        let _ = write!(out, "<cx:binSize val=\"{}\"/>", &st[5..]);
                    }
                    _ => {}
                }
                out.push_str("</cx:binning></cx:layoutPr>");
            }
            ChartKind::Pareto => out.push_str("<cx:layoutPr><cx:aggregation/></cx:layoutPr>"),
            _ => {}
        }
        if matches!(kind, ChartKind::Pareto) {
            out.push_str("<cx:axisId val=\"1\"/>");
        }
        out.push_str("</cx:series>");
        if kind == ChartKind::Pareto {
            // @ownerIdx counts the series of the lines too.
            let owner = 2 * i;
            let _ = write!(
                out,
                "<cx:series layoutId=\"paretoLine\" ownerIdx=\"{owner}\" uniqueId=\"{{B1E50FF4-0000-4000-8000-{i:012X}}}\"><cx:axisId val=\"2\"/></cx:series>"
            );
        }
    }
    out.push_str("</cx:plotAreaRegion>");
    // As a share of a bar.
    let gap = kind
        .ex_gap()
        .map(|usual| f64::from(chart.format.gap_width.unwrap_or(usual)) / 100.0);
    if let Some(gap) = gap {
        axis_xml(
            &mut out,
            chart,
            true,
            &format!("<cx:catScaling gapWidth=\"{gap}\"/>"),
        );
        if kind != ChartKind::Funnel {
            axis_xml(&mut out, chart, false, "<cx:valScaling/>");
        }
    }
    if kind == ChartKind::Pareto {
        let _ = write!(
            out,
            "<cx:axis id=\"2\"><cx:valScaling max=\"1\" min=\"0\"/><cx:units unit=\"percentage\"/><cx:tickLabels/>{}</cx:axis>",
            text_pr(&chart.format, "axis", None)
        );
    }
    // CT_PlotArea: plotAreaRegion, axis*, spPr.
    let plot_sp = cf::plot_sp_pr(&chart.format);
    if !plot_sp.is_empty() {
        out.push_str(&cf::cx_sp_pr(&plot_sp));
    }
    out.push_str("</cx:plotArea>");
    if let Some(pos) = &chart.legend {
        let pos = match pos.as_str() {
            "l" | "r" | "b" | "t" => pos.as_str(),
            _ => "t",
        };
        let _ = write!(
            out,
            "<cx:legend pos=\"{pos}\" align=\"ctr\" overlay=\"0\">{}</cx:legend>",
            text_pr(&chart.format, "legend", None)
        );
    }
    out.push_str("</cx:chart>");
    // CT_ChartSpace: chartData, chart, spPr, txPr.
    out.push_str(&cf::space_props_in(&chart.format, "cx"));
    out.push_str("</cx:chartSpace>");
    out
}

/// `cx:axis` of the categories (`cat`) or of the values: CT_Axis has its scaling, title, gridlines
/// and labels in this order.
fn axis_xml(out: &mut String, chart: &Chart, cat: bool, scaling: &str) {
    let fmt = &chart.format;
    let (o, title, grid) = if cat {
        (&chart.axes.cat, &chart.x_title, fmt.cat_grid)
    } else {
        (&chart.axes.val, &chart.y_title, !fmt.hide_val_grid)
    };
    let hidden = if o.deleted { " hidden=\"1\"" } else { "" };
    let _ = write!(out, "<cx:axis id=\"{}\"{hidden}>{scaling}", u8::from(!cat));
    if let Some(t) = title.as_deref().filter(|t| !t.is_empty()) {
        out.push_str("<cx:title>");
        text_data(out, "tx", t);
        out.push_str("</cx:title>");
    }
    if grid {
        out.push_str("<cx:majorGridlines/>");
    }
    if o.label_pos.as_deref() != Some("none") {
        out.push_str("<cx:tickLabels/>");
    }
    let _ = write!(out, "{}</cx:axis>", text_pr(fmt, "axis", None));
}

/// Chartex `ST_DataLabelPos` values.
const LABEL_POS: [&str; 9] = [
    "bestFit", "b", "ctr", "inBase", "inEnd", "l", "outEnd", "r", "t",
];

/// `cx:dataLabels` of a series (CT_DataLabels: `pos` attribute, `cx:visibility` with the
/// seriesName / categoryName / value switches) from the chart's data labels.
fn data_labels(out: &mut String, fmt: &ChartFormat, kind: &ChartKind) {
    let Some(d) = fmt.data_labels.as_ref().filter(|d| d.any()) else {
        return;
    };
    out.push_str("<cx:dataLabels");
    // Hierarchical layouts place their labels inside the shapes: no position.
    if !matches!(kind, ChartKind::Treemap | ChartKind::Sunburst) {
        if let Some(p) = d.pos.as_deref().filter(|p| LABEL_POS.contains(p)) {
            let _ = write!(out, " pos=\"{p}\"");
        }
    }
    let b = |v: bool| u8::from(v);
    let _ = write!(
        out,
        ">{}<cx:visibility seriesName=\"{}\" categoryName=\"{}\" value=\"{}\"/></cx:dataLabels>",
        text_pr(fmt, LABELS, None),
        b(d.series),
        b(d.category),
        b(d.value || d.percent)
    );
}

/// The `cx:dataLabels` of a series as the chart's data labels (`None`: no labels shown).
fn labels_of(s: &Node) -> Option<DataLabels> {
    let d = s.child("dataLabels")?;
    let on = |name: &str| {
        d.child("visibility")
            .and_then(|v| v.attr(name))
            .is_some_and(|v| v == "1" || v == "true")
    };
    let l = DataLabels {
        value: on("value"),
        category: on("categoryName"),
        series: on("seriesName"),
        percent: false,
        pos: d.attr("pos").map(str::to_owned),
        ..DataLabels::default()
    };
    l.any().then_some(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: u32) -> ChartColor {
        ChartColor::Rgb(c)
    }

    /// Branches of 3, 2 and 3 leaves.
    fn tree() -> Vec<Vec<String>> {
        let own = |v: [&str; 8]| v.iter().map(|x| (*x).to_owned()).collect();
        vec![
            own(["a", "b", "c", "d", "e", "f", "g", "h"]),
            own(["A", "A", "A", "B", "B", "C", "C", "C"]),
        ]
    }

    #[test]
    fn points_of_a_tree_are_counted_with_their_branches() {
        let nodes: Vec<usize> = tree_nodes(&tree()).iter().map(|n| n.0).collect();
        assert_eq!(nodes, [1, 2, 3, 5, 6, 8, 9, 10]);
        // A branch colours its leaves, but for those with a colour of their own.
        let fills = [(0, rgb(1)), (2, rgb(2)), (5, rgb(3)), (8, rgb(4))];
        assert_eq!(
            leaf_fills(&tree(), &fills),
            [
                (0, rgb(1)),
                (1, rgb(2)),
                (2, rgb(1)),
                (3, rgb(3)),
                (5, rgb(4))
            ]
        );
        assert_eq!(tree_nodes(&[]), []);
    }

    #[test]
    fn series_that_are_not_shown_say_so() {
        for (kind, hidden) in [
            (ChartKind::Waterfall, 2),
            (ChartKind::Treemap, 2),
            (ChartKind::Sunburst, 2),
            (ChartKind::Funnel, 2),
            (ChartKind::Histogram, 0),
            (ChartKind::Pareto, 0),
        ] {
            let c = Chart {
                plots: vec![ChartPlot {
                    kind: kind.clone(),
                    series: vec![ChartSeries::default(); 3],
                    ..ChartPlot::default()
                }],
                ..Chart::default()
            };
            let xml = chartex_space_xml(&c);
            assert_eq!(xml.matches(" hidden=\"1\"").count(), hidden, "{kind:?}");
            // The line of a series names it by its place among all of them.
            let owners: Vec<&str> = xml.split("ownerIdx=\"").skip(1).map(|p| &p[..1]).collect();
            let want: &[&str] = if kind == ChartKind::Pareto {
                &["0", "2", "4"]
            } else {
                &[]
            };
            assert_eq!(owners, want);
        }
    }

    #[test]
    fn each_element_says_the_look_of_its_text() {
        let mut c = Chart {
            title: Some("T".into()),
            legend: Some("r".into()),
            plots: vec![ChartPlot {
                kind: ChartKind::Waterfall,
                series: vec![ChartSeries::default()],
                ..ChartPlot::default()
            }],
            ..Chart::default()
        };
        let plain = chartex_space_xml(&c);
        assert!(!plain.contains("defRPr") && plain.contains("gapWidth=\"0.5\""));
        c.format.font_size = Some(1_200);
        c.format.gap_width = Some(80);
        let xml = chartex_space_xml(&c);
        // The chart itself, two axes and the legend; the title keeps its size.
        assert_eq!(xml.matches("<a:defRPr sz=\"1200\"").count(), 4, "{xml}");
        assert_eq!(
            xml.matches("<a:endParaRPr lang=\"en-US\" sz=\"1200\"")
                .count(),
            3
        );
        assert!(xml.contains("<a:rPr lang=\"en-US\" sz=\"1400\">"));
        assert!(xml.contains("gapWidth=\"0.8\""));
    }

    #[test]
    fn lines_of_the_parts_come_from_the_series_or_the_style_part() {
        let c = Chart {
            plots: vec![ChartPlot {
                kind: ChartKind::Treemap,
                series: vec![ChartSeries::default()],
                ..ChartPlot::default()
            }],
            ..Chart::default()
        };
        let read = |xml: &str, line: &str| {
            let style = format!(
                "<cs:chartStyle xmlns:cs=\"http://schemas.microsoft.com/office/drawing/2012/chartStyle\" \
                 xmlns:a=\"{}\"><cs:dataPoint><cs:spPr>{line}</cs:spPr></cs:dataPoint></cs:chartStyle>",
                "http://schemas.openxmlformats.org/drawingml/2006/main"
            );
            let rels = || {
                vec![bo_opc::Relationship {
                    id: "rId1".into(),
                    rel_type: bo_opc::chart_style::REL_STYLE.into(),
                    target: "style3.xml".into(),
                    mode: bo_opc::TargetMode::Internal,
                }]
            };
            let part = "/xl/charts/chartEx1.xml";
            crate::chart_write::parse_styled_chart(xml.as_bytes(), part, rels, |n| {
                (n == "/xl/charts/style3.xml").then_some(style.as_bytes())
            })
            .unwrap()
            .format
        };
        let xml = chartex_space_xml(&c);
        let white = |w| Some((StyleFill::Solid(ChartColor::Scheme("lt1".into())), w));
        let of_style = |line: &str| read(&xml, line).part_style.unwrap().point.line;
        let area = |mods: &str| {
            let style =
                format!("<cs:chartStyle xmlns:cs=\"urn:c\"><cs:chartArea{mods}/></cs:chartStyle>");
            part_style(style.as_bytes(), "/style1.xml")
                .unwrap()
                .area_optional
        };
        assert_eq!(area(""), (false, false));
        assert_eq!(
            area(" mods=\"allowNoFillOverride allowNoLineOverride\""),
            (true, true)
        );
        let fill = "<a:solidFill><a:schemeClr val=\"lt1\"/></a:solidFill></a:ln>";
        assert_eq!(
            of_style(&format!("<a:ln w=\"19050\">{fill}")),
            white(19_050)
        );
        assert_eq!(of_style(&format!("<a:ln>{fill}")), white(9_525));
        assert_eq!(of_style(""), None);
        assert_eq!(read(&xml, "").part_line, None);
        // The series' own goes before the style.
        let own = "<cx:spPr><a:ln w=\"12700\"><a:noFill/></a:ln></cx:spPr><cx:dataId";
        let xml = xml.replacen("<cx:dataId", own, 1);
        let both = read(&xml, &format!("<a:ln>{fill}"));
        assert_eq!(both.part_line, Some((None, 12_700)));
    }
}
