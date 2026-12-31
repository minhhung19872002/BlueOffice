//! Chart formatting (CORE-CHART-007): writing and reading the shape and text properties of a
//! `c:chartSpace` that make up a chart style, colour variation and quick layout
//! ([`bo_model::chart_style::ChartFormat`]).
//!
//! Elements (ECMA-376 Part 1): §21.2.2.197 `c:spPr` (→ §20.1.2.2.35 CT_ShapeProperties: fill,
//! §20.1.2.2.24 `a:ln`, §20.1.8.25 `a:effectLst`), §21.2.2.216 `c:txPr` (→ §21.1.2.3.2 `a:defRPr`),
//! §21.2.2.100 `c:majorGridlines`, §21.2.2.49 `c:dLbls`, §21.2.2.156 `c:roundedCorners`.
//!
//! Chart style and colour parts ([MS-ODRAWXML] 2.3 `cs:chartStyle` / `cs:colorStyle`, namespace
//! `http://schemas.microsoft.com/office/drawing/2012/chartStyle`) are related from the chart part
//! and stay in the package untouched: they only describe how an application formats elements
//! added later, while the formatting written here is explicit on every element and takes
//! precedence ([MS-ODRAWXML] 2.3.1).

use crate::chart::{flag, Node};
use bo_model::chart_style::{ChartFormat, DataLabels, SeriesFill};
use bo_model::sheet::{ChartColor, ChartKind, ChartPlot};
use bo_opc::xml::escape;
use std::fmt::Write as _;

/// Default series line width (2.25 pt) and outline width (0.75 pt) in EMU.
pub(crate) const LINE_W: u32 = 28_575;
const OUTLINE_W: u32 = 9_525;

/// A colour element (§20.1.2.3.32 srgbClr / §20.1.2.3.29 schemeClr) with colour transforms
/// (§20.1.2.3 lumMod, lumOff, alpha…) as children.
pub(crate) fn color_el(c: &ChartColor, mods: &str) -> String {
    let (tag, val) = match c {
        ChartColor::Rgb(v) => ("srgbClr", format!("{:06X}", v & 0xFF_FFFF)),
        ChartColor::Scheme(n) | ChartColor::SchemeMod(n, _) => ("schemeClr", escape(n)),
    };
    let own = mods_xml(c);
    let mods = format!("{own}{mods}");
    if mods.is_empty() {
        format!("<a:{tag} val=\"{val}\"/>")
    } else {
        format!("<a:{tag} val=\"{val}\">{mods}</a:{tag}>")
    }
}

fn solid(c: &ChartColor) -> String {
    format!("<a:solidFill>{}</a:solidFill>", color_el(c, ""))
}

/// `xml` (shape properties, a marker) with the colour `c` left to the application.
pub(crate) fn without_color(xml: &str, c: &ChartColor) -> String {
    xml.replace(&solid(c), "")
}

/// §20.1.2.2.24 ln with a solid colour.
fn ln(c: &ChartColor, w: u32) -> String {
    format!("<a:ln w=\"{w}\">{}</a:ln>", solid(c))
}

/// §20.1.8.49 outerShdw: a soft drop shadow below the shape.
const SHADOW: &str = "<a:effectLst><a:outerShdw blurRad=\"38100\" dist=\"19050\" dir=\"5400000\" algn=\"t\" rotWithShape=\"0\"><a:srgbClr val=\"000000\"><a:alpha val=\"35000\"/></a:srgbClr></a:outerShdw></a:effectLst>";

/// The shadow of the chart area and of the letters, down and to the right (the reference's first
/// outer shadow: 4 pt soft, 3 pt away, 40 % black).
const OFFSET_SHADOW: &str = "<a:effectLst><a:outerShdw blurRad=\"50800\" dist=\"38100\" dir=\"2700000\" algn=\"tl\" rotWithShape=\"0\"><a:srgbClr val=\"000000\"><a:alpha val=\"40000\"/></a:srgbClr></a:outerShdw></a:effectLst>";

/// The `c:spPr` of a series (or data point) in colour `c` with the treatment of `fmt`.
pub(crate) fn series_sp_pr(c: &ChartColor, fmt: &ChartFormat, line: bool) -> String {
    series_sp_pr_w(c, fmt, line, None, false)
}

/// [`series_sp_pr`] with a line width of the series' own (EMU), or without its line (`no_line`).
pub(crate) fn series_sp_pr_w(
    c: &ChartColor,
    fmt: &ChartFormat,
    line: bool,
    own_w: Option<u32>,
    no_line: bool,
) -> String {
    let mut out = String::from("<c:spPr>");
    if line {
        let w = own_w.or(fmt.line_w).unwrap_or(LINE_W).min(20_116_800);
        let _ = write!(
            out,
            "<a:ln w=\"{w}\" cap=\"rnd\">{}<a:round/></a:ln>",
            if no_line {
                "<a:noFill/>".to_owned()
            } else {
                solid(c)
            }
        );
    } else {
        let ow = if fmt.outline_w == 0 {
            OUTLINE_W
        } else {
            fmt.outline_w
        };
        match fmt.series_fill {
            SeriesFill::Solid => out.push_str(&solid(c)),
            // §20.1.8.33 gradFill: §20.1.8.37 gsLst of two §20.1.8.36 gs stops, §20.1.8.41 lin.
            SeriesFill::Gradient => {
                let _ = write!(
                    out,
                    "<a:gradFill rotWithShape=\"1\"><a:gsLst><a:gs pos=\"0\">{}</a:gs><a:gs pos=\"100000\">{}</a:gs></a:gsLst><a:lin ang=\"5400000\" scaled=\"0\"/></a:gradFill>",
                    color_el(c, "<a:lumMod val=\"60000\"/><a:lumOff val=\"40000\"/>"),
                    color_el(c, "")
                );
            }
            SeriesFill::Soft => {
                let _ = write!(
                    out,
                    "<a:solidFill>{}</a:solidFill>",
                    color_el(c, "<a:alpha val=\"65000\"/>")
                );
            }
            SeriesFill::Outline => out.push_str("<a:noFill/>"),
        }
        match (&fmt.series_fill, &fmt.outline) {
            (SeriesFill::Outline, _) => out.push_str(&ln(c, ow.max(19_050))),
            (_, Some(o)) => out.push_str(&ln(o, ow)),
            _ => {}
        }
    }
    if fmt.shadow {
        out.push_str(SHADOW);
    }
    out.push_str("</c:spPr>");
    out
}

/// §21.2.2.106 marker of a series with a marker of its own (§21.2.2.174 symbol, size).
pub(crate) fn own_marker(c: &ChartColor, m: &bo_model::sheet::Marker) -> String {
    let symbol = match m.symbol.as_str() {
        s @ ("circle" | "dash" | "diamond" | "dot" | "plus" | "square" | "star" | "triangle"
        | "x" | "auto") => s,
        _ => "none",
    };
    if symbol == "none" {
        return "<c:marker><c:symbol val=\"none\"/></c:marker>".to_owned();
    }
    if symbol == "auto" {
        // Said by leaving the symbol out.
        return m.size.map_or_else(String::new, |s| {
            format!("<c:marker><c:size val=\"{}\"/></c:marker>", s.clamp(2, 72))
        });
    }
    format!(
        "<c:marker><c:symbol val=\"{symbol}\"/><c:size val=\"{}\"/><c:spPr>{}{}</c:spPr></c:marker>",
        m.size.unwrap_or(5).clamp(2, 72),
        solid(c),
        ln(m.outline.as_ref().unwrap_or(c), OUTLINE_W)
    )
}

/// §21.2.2.106 marker of a line / radar series.
pub(crate) fn marker(c: &ChartColor, fmt: &ChartFormat) -> String {
    if fmt.markers {
        format!(
            "<c:marker><c:symbol val=\"circle\"/><c:size val=\"6\"/><c:spPr>{}{}</c:spPr></c:marker>",
            solid(c),
            ln(&ChartColor::Rgb(0xFF_FFFF), OUTLINE_W)
        )
    } else {
        "<c:marker><c:symbol val=\"none\"/></c:marker>".to_owned()
    }
}

/// §21.2.2.49 dLbls of a chart group (placed right after its `c:ser` elements). `dLblPos` is only
/// written where §21.2.2.48 allows it for the group.
pub(crate) fn data_labels(fmt: &ChartFormat, plot: &ChartPlot) -> String {
    let Some(d) = fmt.data_labels.as_ref().filter(|d| d.any()) else {
        return String::new();
    };
    labels_xml(Some(d), &[], plot)
}

/// The settings of one label set (CT_DLbls group / CT_DLbl, in schema order): numFmt, dLblPos, the
/// show switches and separator; `leader` adds showLeaderLines (dLbls of pies only).
fn label_body(d: &DataLabels, plot: &ChartPlot, leader: bool) -> String {
    let kind = &plot.kind;
    let pie = matches!(
        kind,
        ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie
    );
    let stacked = matches!(plot.grouping.as_deref(), Some("stacked" | "percentStacked"));
    let pos = d.pos.as_deref().filter(|p| match kind {
        // A position on bars, lines or areas with depth is refused, as is one on areas, doughnuts and
        // radars (each value of ST_DLblPos opened on each kind of chart).
        ChartKind::Bar | ChartKind::Line if plot.three_d => false,
        ChartKind::Pie | ChartKind::OfPie => {
            matches!(*p, "bestFit" | "ctr" | "inEnd" | "outEnd")
        }
        ChartKind::Bar if stacked => matches!(*p, "ctr" | "inEnd" | "inBase"),
        ChartKind::Bar => matches!(*p, "ctr" | "inEnd" | "inBase" | "outEnd"),
        ChartKind::Line | ChartKind::Scatter | ChartKind::Bubble | ChartKind::Stock => {
            matches!(*p, "t" | "b" | "l" | "r" | "ctr")
        }
        _ => false,
    });
    let mut out = String::new();
    if let Some(code) = d.num_fmt.as_deref().filter(|c| !c.is_empty()) {
        let _ = write!(
            out,
            "<c:numFmt formatCode=\"{}\" sourceLinked=\"0\"/>",
            escape(code)
        );
    }
    if let Some(c) = &d.color {
        let _ = write!(
            out,
            "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr><a:solidFill>{}</a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>",
            color_el(c, "")
        );
    }
    if let Some(p) = pos {
        let _ = write!(out, "<c:dLblPos val=\"{p}\"/>");
    }
    let b = |v: bool| u8::from(v);
    let _ = write!(
        out,
        "<c:showLegendKey val=\"0\"/><c:showVal val=\"{}\"/><c:showCatName val=\"{}\"/><c:showSerName val=\"{}\"/><c:showPercent val=\"{}\"/><c:showBubbleSize val=\"0\"/>",
        b(d.value),
        b(d.category),
        b(d.series),
        b(d.percent && pie)
    );
    if let Some(sep) = d.separator.as_deref().filter(|s| !s.is_empty()) {
        let _ = write!(out, "<c:separator>{}</c:separator>", escape(sep));
    }
    if pie && leader {
        let _ = write!(
            out,
            "<c:showLeaderLines val=\"{}\"/>",
            b(d.leader_lines.unwrap_or(true))
        );
    }
    out
}

/// A `c:dLbls` element: the labels of single points (dLbl; one that shows nothing is
/// `c:delete`d), then the settings of all (`None`, or showing nothing: `c:delete` — every switch
/// off when points keep labels of their own). Empty when there is nothing to write.
pub(crate) fn labels_xml(
    all: Option<&DataLabels>,
    points: &[(usize, DataLabels)],
    plot: &ChartPlot,
) -> String {
    if plot.kind == ChartKind::Surface || (all.is_none() && points.is_empty()) {
        return String::new();
    }
    let mut out = String::from("<c:dLbls>");
    let mut pts: Vec<&(usize, DataLabels)> = points.iter().collect();
    pts.sort_by_key(|(i, _)| *i);
    pts.dedup_by_key(|(i, _)| *i);
    for (i, d) in pts {
        let _ = write!(out, "<c:dLbl><c:idx val=\"{i}\"/>");
        if d.any() {
            out.push_str(&label_body(d, plot, false));
        } else {
            out.push_str("<c:delete val=\"1\"/>");
        }
        out.push_str("</c:dLbl>");
    }
    match all.filter(|d| d.any()) {
        Some(d) => out.push_str(&label_body(d, plot, true)),
        None if points.is_empty() => out.push_str("<c:delete val=\"1\"/>"),
        None => out.push_str(&label_body(&DataLabels::default(), plot, true)),
    }
    out.push_str("</c:dLbls>");
    out
}

/// §21.2.2.100 majorGridlines (with its line when the format colours it).
pub(crate) fn gridlines(fmt: &ChartFormat) -> String {
    match &fmt.grid_color {
        Some(c) => format!(
            "<c:majorGridlines><c:spPr>{}</c:spPr></c:majorGridlines>",
            ln(c, fmt.grid_w.unwrap_or(OUTLINE_W))
        ),
        None => "<c:majorGridlines/>".to_owned(),
    }
}

/// §21.2.2.100 minorGridlines: the line of the major ones unless they have a colour of their own.
pub(crate) fn minor_gridlines(fmt: &ChartFormat, own: Option<&ChartColor>) -> String {
    let xml = match own {
        Some(c) => gridlines(&ChartFormat {
            grid_color: Some(c.clone()),
            grid_w: fmt.grid_w,
            ..ChartFormat::default()
        }),
        None => gridlines(fmt),
    };
    xml.replace("majorGridlines", "minorGridlines")
}

/// `c:spPr` of an axis: its line in the format's colour, or none (`shown`).
pub(crate) fn axis_sp_pr(fmt: &ChartFormat, shown: bool) -> String {
    match &fmt.axis_line {
        _ if !shown => "<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>".to_owned(),
        Some(c) => format!("<c:spPr>{}</c:spPr>", ln(c, OUTLINE_W)),
        None => String::new(),
    }
}

/// `c:spPr` of a value axis: its own colour, else no line where the other axis has a formatted one
/// unless `line` says so, as the chart is drawn here.
pub(crate) fn val_axis_sp_pr(
    fmt: &ChartFormat,
    o: &bo_model::sheet::AxisOptions,
    line: Option<bool>,
) -> String {
    match (&o.color, o.line != Some(false)) {
        (Some(c), true) => format!("<c:spPr>{}</c:spPr>", ln(c, OUTLINE_W)),
        (None, true) if o.auto_line => String::new(),
        _ => axis_sp_pr(fmt, line.unwrap_or(fmt.axis_line.is_none())),
    }
}

/// `c:spPr` of the plot area (§21.2.2.145): `a:noFill` without a plot fill, nothing where the file
/// read said nothing (`ChartFormat::plot_auto`: white over a coloured chart area).
pub(crate) fn plot_sp_pr(fmt: &ChartFormat) -> String {
    match &fmt.plot_fill {
        Some(c) => format!("<c:spPr>{}</c:spPr>", solid(c)),
        None if fmt.classic || fmt.plot_auto => String::new(),
        None => "<c:spPr><a:noFill/></c:spPr>".to_owned(),
    }
}

/// `c:spPr` and `c:txPr` of the chart space (§21.2.2.29: after `c:chart`).
pub(crate) fn space_props(fmt: &ChartFormat) -> String {
    space_props_in(fmt, "c")
}

/// A `c:spPr` (from [`series_sp_pr`] and the like) as the same shape properties under the chartex
/// prefix `cx` ([MS-ODRAWXML] chartex `CT_ShapeProperties` is the DrawingML one).
pub(crate) fn cx_sp_pr(c_sp_pr: &str) -> String {
    let inner = c_sp_pr
        .strip_prefix("<c:spPr>")
        .and_then(|s| s.strip_suffix("</c:spPr>"))
        .unwrap_or("");
    format!("<cx:spPr>{inner}</cx:spPr>")
}

/// The children of the `a:defRPr` with the look of the chart's text
/// (§21.1.2.3.2 CT_TextCharacterProperties: ln, fill, effects, then §21.1.2.3.7 latin).
pub(crate) fn text_props(fmt: &ChartFormat) -> String {
    let mut out = String::new();
    if let Some(c) = &fmt.text_line {
        out.push_str(&ln(c, OUTLINE_W));
    }
    if let Some(c) = &fmt.text_color {
        out.push_str(&solid(c));
    }
    if fmt.text_shadow {
        out.push_str(OFFSET_SHADOW);
    }
    let face = fmt.font_face.as_deref().unwrap_or("+mn-lt");
    let _ = write!(out, "<a:latin typeface=\"{}\"/>", escape(face));
    out
}

/// `spPr` and `txPr` of a chart space under namespace prefix `p` (`c` for §21.2.2.29, `cx` for a
/// chartex `cx:chartSpace`, where they also follow the chart).
pub(crate) fn space_props_in(fmt: &ChartFormat, p: &str) -> String {
    let mut out = String::new();
    let none = fmt.chart_no_fill || fmt.chart_no_line;
    if fmt.chart_fill.is_some() || fmt.chart_line.is_some() || fmt.chart_shadow || none {
        let _ = write!(out, "<{p}:spPr>");
        if fmt.chart_no_fill && fmt.chart_fill.is_none() {
            out.push_str("<a:noFill/>");
        }
        if let Some(c) = &fmt.chart_fill {
            out.push_str(&solid(c));
        }
        if let Some(c) = &fmt.chart_line {
            out.push_str(&ln(c, OUTLINE_W));
        } else if fmt.chart_no_line {
            out.push_str("<a:ln><a:noFill/></a:ln>");
        }
        if fmt.chart_shadow {
            out.push_str(OFFSET_SHADOW);
        }
        let _ = write!(out, "</{p}:spPr>");
    }
    if fmt.font_size.is_some() || fmt.has_text_look() {
        // §21.1.2.3.2 defRPr: sz in hundredths of a point (100..=400000).
        let _ = write!(
            out,
            "<{p}:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr"
        );
        if let Some(sz) = fmt.font_size {
            let _ = write!(out, " sz=\"{}\"", sz.clamp(100, 400_000));
        }
        out.push('>');
        out.push_str(&text_props(fmt));
        let _ = write!(
            out,
            "</a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></{p}:txPr>"
        );
    }
    out
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

/// Colour of a fill element: §20.1.8.54 solidFill, or the last stop of a §20.1.8.33 gradFill.
pub(crate) fn fill_color(sp: &Node) -> Option<ChartColor> {
    if let Some(f) = sp.child("solidFill") {
        return color_of(f);
    }
    let g = sp.child("gradFill")?.child("gsLst")?;
    g.children
        .iter()
        .rfind(|c| c.name == "gs")
        .and_then(color_of)
}

/// `a:srgbClr` / `a:schemeClr` child of a fill or stop; a theme colour keeps its transforms
/// (§20.1.2.3 lumMod, lumOff, …: the reference's grey gridlines and labels are `tx1` with
/// lumMod / lumOff).
pub(crate) fn color_of(fill: &Node) -> Option<ChartColor> {
    if let Some(c) = fill.child("srgbClr") {
        return c
            .attr("val")
            .and_then(|v| u32::from_str_radix(v.trim(), 16).ok())
            .map(ChartColor::Rgb);
    }
    let c = fill.child("schemeClr")?;
    let name = c.attr("val")?.to_owned();
    let mods: Vec<(String, i32)> = c
        .children
        .iter()
        .filter_map(|m| {
            let v = m.attr("val")?.trim().parse::<i32>().ok()?;
            Some((m.name.clone(), v))
        })
        .collect();
    Some(if mods.is_empty() {
        ChartColor::Scheme(name)
    } else {
        ChartColor::SchemeMod(name, mods)
    })
}

/// The transforms of a colour as `a:*` child elements (§20.1.2.3).
pub(crate) fn mods_xml(c: &ChartColor) -> String {
    let mut out = String::new();
    for (n, v) in c.mods() {
        out.push_str(&format!("<a:{} val=\"{v}\"/>", escape(n)));
    }
    out
}

fn ln_of(sp: &Node) -> Option<(ChartColor, Option<u32>)> {
    let l = sp.child("ln")?;
    let c = l.child("solidFill").and_then(color_of)?;
    Some((c, l.attr("w").and_then(|w| w.trim().parse().ok())))
}

/// The line of shape properties says it is not there (§20.1.8.44 noFill).
pub(crate) fn no_line(sp: &Node) -> bool {
    sp.child("ln").is_some_and(|l| l.child("noFill").is_some())
}

/// The settings of a `c:dLbls` / `c:dLbl` element; one that is deleted or shows nothing reads as
/// the default (nothing shown).
pub(crate) fn labels_all(d: &Node) -> DataLabels {
    // Labels are there unless this says otherwise: `c:delete` without `val` does not (measured).
    if d.child("delete")
        .and_then(|c| c.attr("val"))
        .is_some_and(|v| v == "1" || v == "true")
    {
        return DataLabels::default();
    }
    let l = DataLabels {
        value: flag(d, "showVal"),
        percent: flag(d, "showPercent"),
        category: flag(d, "showCatName"),
        series: flag(d, "showSerName"),
        pos: d
            .child("dLblPos")
            .and_then(|p| p.attr("val"))
            .map(str::to_owned),
        // On by default where it is written (pies): only "off" is kept.
        leader_lines: d
            .child("showLeaderLines")
            .and_then(|c| c.attr("val"))
            .filter(|v| *v == "0" || *v == "false")
            .map(|_| false),
        num_fmt: d
            .child("numFmt")
            .filter(|n| {
                !n.attr("sourceLinked")
                    .is_some_and(|v| v == "1" || v == "true")
            })
            .and_then(|n| n.attr("formatCode"))
            .map(str::to_owned),
        separator: d
            .child("separator")
            .map(|s| s.text.clone())
            .filter(|s| !s.is_empty()),
        color: d
            .path(&["txPr", "p", "pPr", "defRPr", "solidFill"])
            .and_then(color_of),
    };
    if l.any() {
        l
    } else {
        DataLabels::default()
    }
}

fn labels_of(d: &Node) -> Option<DataLabels> {
    let l = labels_all(d);
    l.any().then_some(l)
}

/// No `c:spPr` (§21.2.2.197) on the chart space, the plot area, the axes or their gridlines.
fn unformatted(dom: &Node, chart: &Node) -> bool {
    if dom.child("spPr").is_some() {
        return false;
    }
    let Some(pa) = chart.child("plotArea") else {
        return true;
    };
    pa.child("spPr").is_none()
        && pa
            .children
            .iter()
            .filter(|c| matches!(c.name.as_str(), "catAx" | "valAx" | "dateAx" | "serAx"))
            .all(|a| {
                a.child("spPr").is_none()
                    && ["majorGridlines", "minorGridlines"]
                        .iter()
                        .all(|g| a.child(g).and_then(|g| g.child("spPr")).is_none())
            })
}

/// Gridlines that are drawn (their line is not `a:noFill`).
fn shown_grid(g: &Node) -> bool {
    !g.child("spPr").is_some_and(no_line)
}

/// An outer shadow (§20.1.8.49) in the effects of shape or text properties.
fn casts_shadow(props: &Node) -> bool {
    props
        .child("effectLst")
        .is_some_and(|e| e.child("outerShdw").is_some())
}

/// The formatting of a parsed `c:chartSpace` (`dom`) with its `c:chart` element.
pub(crate) fn read_format(dom: &Node, chart: &Node) -> ChartFormat {
    let mut f = ChartFormat {
        rounded: flag(dom, "roundedCorners"),
        classic: unformatted(dom, chart),
        tinted: tinted(dom),
        style: style_of(dom),
        ..ChartFormat::default()
    };
    if let Some(sp) = dom.child("spPr") {
        f.chart_fill = sp.child("solidFill").and_then(color_of);
        f.chart_line = ln_of(sp).map(|(c, _)| c);
        f.chart_no_fill = sp.child("noFill").is_some();
        f.chart_no_line = no_line(sp);
        f.chart_shadow = casts_shadow(sp);
    }
    if let Some(d) = dom
        .child("txPr")
        .and_then(|t| t.child("p"))
        .and_then(|p| p.child("pPr"))
        .and_then(|p| p.child("defRPr"))
    {
        f.text_color = d.child("solidFill").and_then(color_of);
        f.text_line = ln_of(d).map(|(c, _)| c);
        f.text_shadow = casts_shadow(d);
        f.font_size = d.attr("sz").and_then(|s| s.trim().parse().ok());
        // §21.1.2.3.7 latin; theme references (`+mn-lt`) stay with the theme's font.
        f.font_face = d
            .child("latin")
            .and_then(|l| l.attr("typeface"))
            .filter(|t| !t.is_empty() && !t.starts_with('+'))
            .map(str::to_owned);
    }
    if let Some(t) = chart.child("title") {
        f.title_size = text_size(t);
        f.title_bold = text_bold(t).unwrap_or(false);
        // Not for the extended charts of [MS-ODRAWXML] (chartSpace with chartData).
        if automatic_text(t) && dom.child("chartData").is_none() {
            f.title_bold = text_bold(t).unwrap_or(true);
            f.title_size = f.title_size.or(Some(automatic_title_size(dom)));
        }
        f.title_size = own_size(t, f.title_size);
    }
    let Some(pa) = chart.child("plotArea") else {
        return f;
    };
    f.plot_auto = !pa.child("spPr").is_some_and(|sp| {
        ["noFill", "solidFill", "gradFill", "pattFill", "blipFill"]
            .iter()
            .any(|k| sp.child(k).is_some())
    });
    f.plot_fill = pa
        .child("spPr")
        .and_then(|sp| sp.child("solidFill"))
        .and_then(color_of);
    let axes: Vec<&Node> = pa
        .children
        .iter()
        .filter(|c| matches!(c.name.as_str(), "catAx" | "valAx" | "dateAx"))
        .collect();
    // Without a chart-wide text size / colour (chartSpace txPr), the axes' and legend's own
    // text properties (§21.2.2.216 txPr) give them: the reference's default charts set 9 pt
    // grey (tx1 lumMod 65 % lumOff 35 %) on each element (r13-23).
    if f.font_size.is_none() || f.text_color.is_none() {
        let own = axes
            .iter()
            .copied()
            .chain(chart.child("legend"))
            .find_map(|n| {
                n.child("txPr")
                    .and_then(|t| t.child("p"))
                    .and_then(|p| p.child("pPr"))
                    .and_then(|p| p.child("defRPr"))
            });
        if let Some(d) = own {
            if f.font_size.is_none() {
                f.font_size = d.attr("sz").and_then(|s| s.trim().parse().ok());
            }
            if f.text_color.is_none() {
                f.text_color = d.child("solidFill").and_then(color_of);
            }
        }
    }
    let vals: Vec<&&Node> = axes.iter().filter(|a| a.name == "valAx").collect();
    // Scatter / bubble charts: two value axes, the first being X.
    let (cat, val) = match axes.iter().find(|a| a.name != "valAx") {
        Some(c) => (Some(*c), vals.first().map(|v| **v)),
        None if vals.len() >= 2 => (Some(*vals[0]), Some(*vals[1])),
        None => (None, vals.first().map(|v| **v)),
    };
    if let Some(v) = val {
        let g = v.child("majorGridlines");
        // Gridlines without a line are none.
        f.hide_val_grid = !g.is_some_and(shown_grid);
        if let Some((c, w)) = g.and_then(|g| g.child("spPr")).and_then(ln_of) {
            f.grid_color = Some(c);
            f.grid_w = w;
        }
    }
    if let Some(c) = cat {
        f.cat_grid = c.child("majorGridlines").is_some_and(shown_grid);
        f.axis_line = c.child("spPr").and_then(ln_of).map(|(c, _)| c);
    }
    let Some(g) = pa.children.iter().find(|c| c.name.ends_with("Chart")) else {
        return f;
    };
    let line = g.name.starts_with("line") || g.name == "scatterChart" || g.name == "radarChart";
    if g.name.starts_with("bar") {
        f.gap_width = g
            .child("gapWidth")
            .and_then(|w| w.attr("val"))
            .and_then(|v| v.trim().parse().ok())
            .filter(|w| *w != 150);
    }
    let ser = g.children.iter().find(|c| c.name == "ser");
    f.data_labels = g.child("dLbls").and_then(labels_of);
    let Some(s) = ser else { return f };
    // Pies keep their treatment on the data points.
    let sp = s.child("spPr").or_else(|| {
        s.children
            .iter()
            .find(|c| c.name == "dPt")
            .and_then(|d| d.child("spPr"))
    });
    if let Some(sp) = sp {
        f.shadow = sp
            .child("effectLst")
            .is_some_and(|e| e.child("outerShdw").is_some());
        if line {
            f.line_w = sp
                .child("ln")
                .and_then(|l| l.attr("w"))
                .and_then(|w| w.trim().parse().ok());
        } else {
            let alpha = sp
                .child("solidFill")
                .and_then(|s| s.children.first())
                .is_some_and(|c| c.child("alpha").is_some());
            f.series_fill = if sp.child("gradFill").is_some() {
                SeriesFill::Gradient
            } else if alpha && g.name != "bubbleChart" {
                SeriesFill::Soft
            } else if sp.child("noFill").is_some() && sp.child("ln").is_some() {
                SeriesFill::Outline
            } else {
                SeriesFill::Solid
            };
            if let Some((c, w)) = ln_of(sp) {
                if f.series_fill != SeriesFill::Outline {
                    f.outline = Some(c);
                }
                f.outline_w = w.unwrap_or(0);
            }
        }
    }
    if line {
        f.markers = s
            .child("marker")
            .and_then(|m| m.child("symbol"))
            .and_then(|y| y.attr("val"))
            .is_some_and(|v| v != "none" && v != "auto");
    }
    f
}

/// The text size a title says (§21.1.2.3.9 rPr, §21.1.2.3.2 defRPr `sz`), hundredths of a point.
pub(crate) fn text_size(title: &Node) -> Option<u32> {
    let mut runs = Vec::new();
    collect(title, "rPr", &mut runs);
    collect(title, "defRPr", &mut runs);
    runs.iter()
        .find_map(|r| r.attr("sz").and_then(|s| s.trim().parse::<u32>().ok()))
        .filter(|s| (100..=400_000).contains(s))
}

/// The 18 pt of a title that says it is plain ([`says_plain`]) are those of one that says nothing.
fn own_size(title: &Node, size: Option<u32>) -> Option<u32> {
    size.filter(|s| *s != 1_800 || !says_plain(title))
}

/// Bold text in a title, where it says so.
fn text_bold(title: &Node) -> Option<bool> {
    let mut runs = Vec::new();
    collect(title, "rPr", &mut runs);
    collect(title, "defRPr", &mut runs);
    runs.iter()
        .find_map(|r| r.attr("b"))
        .map(|b| b == "1" || b == "true")
}

/// Does what a title leaves out come from the chart? It does where the paragraph has default run
/// properties (§21.1.2.3.2 defRPr) or the title no text of its own; else the text is plain and 18 pt
/// (measured in all three reference apps with the same parts).
fn automatic_text(title: &Node) -> bool {
    title.path(&["tx", "rich", "p"]).is_none_or(|p| {
        p.child("pPr")
            .is_some_and(|pr| pr.child("defRPr").is_some())
    })
}

/// Is a title plain text, with neither default run properties nor a typeface (§21.1.2.3.7 latin)? Its
/// letters are Arial whatever the theme and the chart's text say (measured in all three reference
/// apps); so is one that says as much ([`PLAIN_TEXT`]). `None` where it is as the text of a chart
/// with the look `f` is written.
pub(crate) fn plain_text(title: &Node, f: &ChartFormat) -> Option<bool> {
    title.path(&["tx", "rich"])?;
    let mut faces = Vec::new();
    collect(title, "latin", &mut faces);
    let plain = if automatic_text(title) {
        says_plain(title)
    } else {
        faces.is_empty()
    };
    (plain == f.has_text_look()).then_some(plain)
}

/// What a title without default run properties looks like (§21.1.2.3.7 latin), for a title with them.
pub(crate) const PLAIN_TEXT: &str =
    "<a:solidFill><a:srgbClr val=\"000000\"/></a:solidFill><a:latin typeface=\"Arial\"/>";

/// The default run properties of a title are black Arial, as [`PLAIN_TEXT`], and nothing else has a
/// typeface or a colour.
fn says_plain(title: &Node) -> bool {
    let (mut faces, mut fills) = (Vec::new(), Vec::new());
    collect(title, "latin", &mut faces);
    collect(title, "solidFill", &mut fills);
    let own = title.path(&["tx", "rich", "p", "pPr", "defRPr"]);
    let black = own
        .and_then(|d| d.path(&["solidFill", "srgbClr"]))
        .and_then(|c| c.attr("val"));
    let arial = own
        .and_then(|d| d.child("latin"))
        .and_then(|l| l.attr("typeface"));
    (faces.len(), fills.len()) == (1, 1) && black == Some("000000") && arial == Some("Arial")
}

/// The chart part has a `c14:style` ([MS-ODRAWXML]) in its `mc:AlternateContent`.
fn tinted(dom: &Node) -> bool {
    dom.child("AlternateContent")
        .and_then(|a| a.child("Choice"))
        .is_some_and(|c| c.child("style").is_some())
}

/// The number of the chart's style: `c14:style` (101 – 148), else §21.2.2.203 style.
fn style_of(dom: &Node) -> Option<u8> {
    let number = |n: &Node| n.val_of("style").and_then(|v| v.trim().parse::<u8>().ok());
    dom.path(&["AlternateContent", "Choice"])
        .and_then(number)
        .and_then(|v| v.checked_sub(100))
        .or_else(|| number(dom))
        .filter(|v| (1..=48).contains(v))
}

/// Text size of the whole chart (`c:chartSpace/c:txPr`).
fn chart_size(dom: &Node) -> Option<u32> {
    dom.path(&["txPr", "p", "pPr", "defRPr"])
        .and_then(|d| d.attr("sz"))
        .and_then(|s| s.trim().parse().ok())
}

/// Size of an automatic chart title: 1.2 times the chart's text where that has a size, else 18 pt
/// with a `c14:style` and 10 pt without (measured).
fn automatic_title_size(dom: &Node) -> u32 {
    match chart_size(dom) {
        Some(s) => s.saturating_mul(6) / 5,
        None if tinted(dom) => 1_800,
        None => 1_000,
    }
}

/// The look of an automatic title without a title element.
pub(crate) fn automatic_title(f: &mut ChartFormat, dom: &Node) {
    f.title_bold = true;
    f.title_size = Some(automatic_title_size(dom));
}

/// Size and weight of an axis title: an automatic one is bold in the size of the chart's text.
pub(crate) fn axis_title_text(title: &Node, dom: &Node) -> (Option<u32>, bool) {
    let auto = automatic_text(title);
    let size = text_size(title);
    let size = size.or_else(|| auto.then(|| chart_size(dom).unwrap_or(1_000)));
    (own_size(title, size), text_bold(title).unwrap_or(auto))
}

/// The solid colour of the line in shape properties.
pub(crate) fn line_color(sp: &Node) -> Option<ChartColor> {
    ln_of(sp).map(|(c, _)| c)
}

fn collect<'a>(n: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for c in &n.children {
        if c.name == name {
            out.push(c);
        }
        collect(c, name, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::sheet::{Chart, ChartSeries};

    fn chart(kind: ChartKind, fmt: ChartFormat) -> Chart {
        Chart {
            title: Some("T".into()),
            legend: Some("b".into()),
            plots: vec![ChartPlot {
                kind,
                bar_dir: Some("col".into()),
                series: vec![
                    ChartSeries {
                        name: Some("A".into()),
                        categories: vec!["x".into(), "y".into()],
                        values: vec![Some(1.0), Some(2.0)],
                        ..ChartSeries::default()
                    },
                    ChartSeries {
                        name: Some("B".into()),
                        categories: vec!["x".into(), "y".into()],
                        values: vec![Some(3.0), Some(4.0)],
                        ..ChartSeries::default()
                    },
                ],
                ..ChartPlot::default()
            }],
            format: fmt,
            ..Chart::default()
        }
    }

    fn full() -> ChartFormat {
        ChartFormat {
            palette: vec![ChartColor::Rgb(0x11_2233), ChartColor::Rgb(0x44_5566)],
            series_fill: SeriesFill::Gradient,
            outline: Some(ChartColor::Rgb(0xFF_FFFF)),
            outline_w: 12_700,
            shadow: true,
            gap_width: Some(80),
            chart_fill: Some(ChartColor::Rgb(0x10_2030)),
            chart_line: Some(ChartColor::Rgb(0x20_3040)),
            plot_fill: Some(ChartColor::Rgb(0x30_4050)),
            grid_color: Some(ChartColor::Rgb(0x40_5060)),
            grid_w: Some(6_350),
            axis_line: Some(ChartColor::Rgb(0x50_6070)),
            text_color: Some(ChartColor::Rgb(0xEE_EEEE)),
            font_size: Some(1_100),
            font_face: Some("Times New Roman".into()),
            title_bold: true,
            title_size: Some(1_200),
            rounded: true,
            hide_val_grid: false,
            cat_grid: true,
            data_labels: Some(DataLabels {
                value: true,
                pos: Some("outEnd".into()),
                ..DataLabels::default()
            }),
            ..ChartFormat::default()
        }
    }

    #[test]
    fn format_round_trips_through_the_chart_part() {
        let c = chart(ChartKind::Bar, full());
        let xml = crate::chart_write::chart_space_xml(&c);
        // Palette colours are written on the series (§21.2.2.150 ser spPr).
        assert!(xml.contains("<a:srgbClr val=\"112233\">"), "{xml}");
        assert!(xml.contains("<a:ln w=\"12700\"><a:solidFill><a:srgbClr val=\"FFFFFF\"/>"));
        assert!(xml.contains("<c:gapWidth val=\"80\"/>"));
        assert!(xml.contains("<c:dLblPos val=\"outEnd\"/>"));
        let back = crate::chart::parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        let want = ChartFormat {
            palette: vec![],
            ..full()
        };
        assert_eq!(back.format, want);
        assert_eq!(
            back.plots[0].series[1].fill,
            Some(ChartColor::Rgb(0x44_5566))
        );
    }

    #[test]
    fn line_treatment_and_hidden_grid() {
        let fmt = ChartFormat {
            line_w: Some(38_100),
            markers: true,
            hide_val_grid: true,
            series_fill: SeriesFill::Solid,
            ..ChartFormat::default()
        };
        let c = chart(ChartKind::Line, fmt.clone());
        let xml = crate::chart_write::chart_space_xml(&c);
        assert!(!xml.contains("majorGridlines"));
        assert!(xml.contains("<c:symbol val=\"circle\"/>"));
        let back = crate::chart::parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert_eq!(back.format, fmt);
    }

    // §21.2.2.197 spPr: a chart part formatting none of its chart area, plot area, axes and
    // gridlines is "classic" (drawn with the automatic formatting); BlueOffice's own charts keep
    // an a:noFill plot area so they read back as formatted; a classic chart stays classic.
    #[test]
    fn unformatted_chart_parts_read_as_classic() {
        let c = chart(ChartKind::Bar, ChartFormat::default());
        let xml = crate::chart_write::chart_space_xml(&c);
        assert!(
            xml.contains("<c:spPr><a:noFill/></c:spPr></c:plotArea>"),
            "{xml}"
        );
        let back = crate::chart::parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert!(!back.format.classic);
        let bare = xml.replace("<c:spPr><a:noFill/></c:spPr></c:plotArea>", "</c:plotArea>");
        let back = crate::chart::parse_chart_space(bare.as_bytes(), "/c.xml").unwrap();
        assert!(back.format.classic);
        let again = crate::chart_write::chart_space_xml(&back);
        assert!(
            !again.contains("<a:noFill/></c:spPr></c:plotArea>"),
            "{again}"
        );
        // Gridlines with a line of their own are formatting.
        let grid = bare.replace(
            "<c:majorGridlines/>",
            "<c:majorGridlines><c:spPr><a:ln><a:solidFill><a:srgbClr val=\"D9D9D9\"/></a:solidFill></a:ln></c:spPr></c:majorGridlines>",
        );
        assert_ne!(grid, bare);
        let back = crate::chart::parse_chart_space(grid.as_bytes(), "/c.xml").unwrap();
        assert!(!back.format.classic);
    }

    // §21.1.2.3.7 latin of the chart space's txPr and the title runs' size (§21.1.2.3.9 sz).
    #[test]
    fn chart_typeface_and_title_size_are_read() {
        let c = chart(ChartKind::Bar, ChartFormat::default());
        let xml = crate::chart_write::chart_space_xml(&c).replace(
            "</c:chartSpace>",
            "<c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"1000\"><a:latin typeface=\"Times New Roman\"/></a:defRPr></a:pPr><a:endParaRPr lang=\"vi-VN\"/></a:p></c:txPr></c:chartSpace>",
        );
        let xml = xml.replacen(
            "<a:r><a:rPr lang=\"en-US\" sz=\"1800\" b=\"0\"/><a:t>T</a:t>",
            "<a:r><a:rPr lang=\"vi-VN\" sz=\"1200\" b=\"1\"/><a:t>T</a:t>",
            1,
        );
        let back = crate::chart::parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert_eq!(back.format.font_face.as_deref(), Some("Times New Roman"));
        assert_eq!(back.format.font_size, Some(1000));
        assert_eq!(back.format.title_size, Some(1200));
        assert!(back.format.title_bold);
        // A theme reference stays with the theme.
        let theme = xml.replace("typeface=\"Times New Roman\"", "typeface=\"+mn-lt\"");
        let back = crate::chart::parse_chart_space(theme.as_bytes(), "/c.xml").unwrap();
        assert_eq!(back.format.font_face, None);
    }

    // §20.1.2.3 colour transforms of theme colours, §21.2.2.210 an automatic title, and the
    // axes' own text properties (r13-23: the reference's default chart).
    #[test]
    fn theme_colour_transforms_and_automatic_title_are_kept() {
        let mut c = chart(ChartKind::Bar, ChartFormat::default());
        c.title = None;
        c.auto_title = true;
        let grey = "<a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"15000\"/><a:lumOff val=\"85000\"/></a:schemeClr></a:solidFill>";
        let xml = crate::chart_write::chart_space_xml(&c);
        assert!(xml
            .contains("<c:title><c:overlay val=\"0\"/></c:title><c:autoTitleDeleted val=\"0\"/>"));
        let xml = xml.replace(
            "<c:majorGridlines/>",
            &format!("<c:majorGridlines><c:spPr><a:ln w=\"9525\">{grey}</a:ln></c:spPr></c:majorGridlines>"),
        );
        let xml = xml.replace(
            "<c:axId val=\"2\"/>",
            "<c:axId val=\"2\"/><c:txPr><a:bodyPr/><a:lstStyle/><a:p><a:pPr><a:defRPr sz=\"900\"><a:solidFill><a:schemeClr val=\"tx1\"><a:lumMod val=\"65000\"/><a:lumOff val=\"35000\"/></a:schemeClr></a:solidFill></a:defRPr></a:pPr><a:endParaRPr lang=\"en-US\"/></a:p></c:txPr>",
        );
        let back = crate::chart::parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert!(back.auto_title);
        assert_eq!(back.title, None);
        let tx1 = |l: i32, o: i32| {
            ChartColor::SchemeMod(
                "tx1".into(),
                vec![("lumMod".into(), l), ("lumOff".into(), o)],
            )
        };
        assert_eq!(back.format.grid_color, Some(tx1(15_000, 85_000)));
        assert_eq!(
            bo_model::sheet::apply_color_mods(0, back.format.grid_color.as_ref().unwrap().mods()),
            0xD9_D9D9
        );
        assert_eq!(
            bo_model::sheet::apply_color_mods(0, tx1(65_000, 35_000).mods()),
            0x59_5959
        );
        // The axes' 9 pt grey when the chart space sets no text properties.
        if back.format.font_size.is_some() {
            assert_eq!(back.format.font_size, Some(900));
            assert_eq!(back.format.text_color, Some(tx1(65_000, 35_000)));
        }
        // Written back with the transforms.
        assert!(color_el(&tx1(15_000, 85_000), "").contains("<a:lumMod val=\"15000\"/>"));
        // The title shown: one series' name, else the default text.
        let expected = if back.plots[0].series.len() == 1 {
            back.plots[0].series[0].name.clone()
        } else {
            Some(bo_sheet::chart::AUTO_TITLE.to_owned())
        };
        assert_eq!(bo_sheet::chart::shown_title(&back), expected);
        let mut deleted = back.clone();
        deleted.auto_title = false;
        assert_eq!(bo_sheet::chart::shown_title(&deleted), None);
    }
}
