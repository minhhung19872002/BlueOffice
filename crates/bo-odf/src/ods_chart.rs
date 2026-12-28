//! Charts on a sheet (ODF 1.3 Part 3, §11 Charts): each chart is a chart sub-document
//! `Object N/content.xml` (`office:chart` holding a `chart:chart`) that a cell-anchored
//! `draw:frame` embeds with a `draw:object`. The data are named by cell range addresses of the
//! spreadsheet (`chart:values-cell-range-address`, `chart:categories`, `chart:domain`).

use crate::dom::{self, escape, Element};
use crate::ns::{OFFICE, STYLE, TABLE, TEXT};
use crate::ods::SheetImage;

/// `chart:` namespace.
pub(crate) const CHART: &str = "urn:oasis:names:tc:opendocument:xmlns:chart:1.0";
/// Media type of a chart sub-document (ODF 1.3 Part 2, §4 manifest).
pub(crate) const MIME_CHART: &str = "application/vnd.oasis.opendocument.chart";

/// The files of the chart object `dir` with their media types. Its styles are all in the
/// content; the presentation program shows no chart whose object has no `styles.xml`, though
/// (measured 2026-12-28 with decks that differ in this part only).
pub(crate) fn object_files(dir: &str, content: String) -> [(String, &'static str, Vec<u8>); 3] {
    let styles = r#"<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" office:version="1.3"/>"#;
    [
        (format!("{dir}/"), MIME_CHART, Vec::new()),
        (format!("{dir}/styles.xml"), "text/xml", styles.into()),
        (format!("{dir}/content.xml"), "text/xml", content.into()),
    ]
}

/// One `chart:series`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdsChartSeries {
    /// `chart:values-cell-range-address` (bubble charts: the bubble sizes).
    pub values: Option<String>,
    /// `chart:label-cell-address`: the cell holding the series name.
    pub label: Option<String>,
    /// `chart:class` when it differs from the chart's (a combination chart).
    pub class: Option<String>,
    /// `chart:domain` ranges: the X values of a scatter series; Y then X of a bubble series.
    pub domains: Vec<String>,
    /// `chart:attached-axis="secondary-y"`.
    pub secondary: bool,
    /// Fill and line colour (`draw:fill-color` / `svg:stroke-color`), `RRGGBB`.
    pub color: Option<String>,
}

/// A chart on a sheet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetChart {
    /// Where the frame is (`href` is the object's directory, `Object N`, given on write).
    pub frame: SheetImage,
    /// `chart:class` without its prefix: `bar`, `line`, `area`, `circle`, `ring`, `scatter`,
    /// `radar`, `filled-radar`, `bubble`, `stock`, `surface`.
    pub class: String,
    /// `chart:vertical`: bars run horizontally.
    pub vertical: bool,
    /// `chart:stacked`.
    pub stacked: bool,
    /// `chart:percentage`.
    pub percentage: bool,
    /// `chart:three-dimensional`.
    pub three_d: bool,
    /// `chart:title`.
    pub title: Option<String>,
    /// `chart:legend-position` (`start`, `end`, `top`, `bottom`, `top-end`, …); `None`: no legend.
    pub legend: Option<String>,
    /// Title of the category (X) axis.
    pub x_title: Option<String>,
    /// Title of the value (Y) axis.
    pub y_title: Option<String>,
    /// `chart:categories` of the X axis.
    pub categories: Option<String>,
    /// The series.
    pub series: Vec<OdsChartSeries>,
}

fn title(out: &mut String, t: Option<&String>) {
    if let Some(t) = t {
        // One text:p (§11.8 chart:title); lines are split by text:line-break.
        out.push_str("<chart:title><text:p>");
        for (i, line) in t.split('\n').enumerate() {
            if i > 0 {
                out.push_str("<text:line-break/>");
            }
            out.push_str(&escape(line));
        }
        out.push_str("</text:p></chart:title>");
    }
}

/// `Object N/content.xml` of chart `c`.
pub(crate) fn chart_content_xml(c: &SheetChart) -> String {
    content_xml(c, &[], &[])
}

/// `Object N/content.xml` of a chart in a text or presentation, with its data in a table.
pub(crate) fn own_chart_xml(c: &OdpChart) -> String {
    content_xml(&c.chart, &c.points, &c.rows)
}

/// §11.1: the table of a chart that has no spreadsheet around it.
fn local_table(out: &mut String, rows: &[Vec<(String, Option<f64>)>]) {
    let Some(cols) = rows.iter().map(Vec::len).max().filter(|n| *n > 0) else {
        return;
    };
    out.push_str(&format!(
        r#"<table:table table:name="{LOCAL_TABLE}"><table:table-header-columns><table:table-column/></table:table-header-columns>"#
    ));
    if cols > 1 {
        out.push_str(&format!(
            r#"<table:table-columns><table:table-column table:number-columns-repeated="{}"/></table:table-columns>"#,
            cols - 1
        ));
    }
    for (i, r) in rows.iter().enumerate() {
        out.push_str(match i {
            0 => "<table:table-header-rows><table:table-row>",
            1 => "<table:table-rows><table:table-row>",
            _ => "<table:table-row>",
        });
        for c in 0..cols {
            match r.get(c) {
                Some((t, Some(v))) if v.is_finite() => out.push_str(&format!(
                    r#"<table:table-cell office:value-type="float" office:value="{v}"><text:p>{}</text:p></table:table-cell>"#,
                    escape(t)
                )),
                Some((t, _)) if !t.is_empty() => out.push_str(&format!(
                    r#"<table:table-cell office:value-type="string"><text:p>{}</text:p></table:table-cell>"#,
                    escape(t)
                )),
                _ => out.push_str("<table:table-cell><text:p/></table:table-cell>"),
            }
        }
        out.push_str("</table:table-row>");
        if i == 0 {
            out.push_str("</table:table-header-rows>");
        }
    }
    if rows.len() > 1 {
        out.push_str("</table:table-rows>");
    }
    out.push_str("</table:table>");
}

/// Name of the table of a chart with its own data.
const LOCAL_TABLE: &str = "local-table";

fn content_xml(
    c: &SheetChart,
    points: &[Vec<Option<String>>],
    rows: &[Vec<(String, Option<f64>)>],
) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {} xmlns:chart=\"{CHART}\">",
        crate::odt_write::XMLNS
    );
    // §17.22 style:chart-properties of the plot area; §17.15 graphic properties of the series.
    out.push_str("<office:automatic-styles>");
    let mut props = String::new();
    for (on, name) in [
        (c.vertical, "vertical"),
        (c.stacked, "stacked"),
        (c.percentage, "percentage"),
        (c.three_d, "three-dimensional"),
    ] {
        if on {
            props.push_str(&format!(r#" chart:{name}="true""#));
        }
    }
    out.push_str(&format!(
        r#"<style:style style:name="pa" style:family="chart"><style:chart-properties{props}/></style:style>"#
    ));
    for (i, s) in c.series.iter().enumerate() {
        if let Some(col) = &s.color {
            let col = escape(col);
            out.push_str(&format!(
                r##"<style:style style:name="s{}" style:family="chart"><style:graphic-properties draw:fill-color="#{col}" svg:stroke-color="#{col}"/></style:style>"##,
                i + 1
            ));
        }
    }
    let point = |i: usize| points.get(i).map_or(&[][..], Vec::as_slice);
    for i in 0..c.series.len() {
        for (k, col) in point(i).iter().enumerate() {
            if let Some(col) = col {
                out.push_str(&format!(
                    r##"<style:style style:name="s{}p{}" style:family="chart"><style:graphic-properties draw:fill="solid" draw:fill-color="#{}"/></style:style>"##,
                    i + 1,
                    k + 1,
                    escape(col)
                ));
            }
        }
    }
    out.push_str("</office:automatic-styles><office:body><office:chart>");
    out.push_str(&format!(
        r#"<chart:chart svg:width="{}pt" svg:height="{}pt" chart:class="chart:{}">"#,
        crate::units::fmt_num(c.frame.width.max(1.0), 2),
        crate::units::fmt_num(c.frame.height.max(1.0), 2),
        escape(&c.class)
    ));
    title(&mut out, c.title.as_ref());
    if let Some(p) = &c.legend {
        out.push_str(&format!(
            r#"<chart:legend chart:legend-position="{}"/>"#,
            escape(p)
        ));
    }
    out.push_str(r#"<chart:plot-area chart:style-name="pa">"#);
    out.push_str(r#"<chart:axis chart:dimension="x" chart:name="primary-x">"#);
    title(&mut out, c.x_title.as_ref());
    if let Some(cat) = &c.categories {
        out.push_str(&format!(
            r#"<chart:categories table:cell-range-address="{}"/>"#,
            escape(cat)
        ));
    }
    out.push_str(r#"</chart:axis><chart:axis chart:dimension="y" chart:name="primary-y">"#);
    title(&mut out, c.y_title.as_ref());
    out.push_str("</chart:axis>");
    if c.series.iter().any(|s| s.secondary) {
        out.push_str(r#"<chart:axis chart:dimension="y" chart:name="secondary-y"/>"#);
    }
    for (i, s) in c.series.iter().enumerate() {
        out.push_str("<chart:series");
        if let Some(v) = &s.values {
            out.push_str(&format!(
                r#" chart:values-cell-range-address="{}""#,
                escape(v)
            ));
        }
        if let Some(l) = &s.label {
            out.push_str(&format!(r#" chart:label-cell-address="{}""#, escape(l)));
        }
        if let Some(k) = &s.class {
            out.push_str(&format!(r#" chart:class="chart:{}""#, escape(k)));
        }
        if s.secondary {
            out.push_str(r#" chart:attached-axis="secondary-y""#);
        }
        if s.color.is_some() {
            out.push_str(&format!(r#" chart:style-name="s{}""#, i + 1));
        }
        out.push('>');
        for d in &s.domains {
            out.push_str(&format!(
                r#"<chart:domain table:cell-range-address="{}"/>"#,
                escape(d)
            ));
        }
        for (k, col) in point(i).iter().enumerate() {
            match col {
                Some(_) => out.push_str(&format!(
                    r#"<chart:data-point chart:style-name="s{}p{}"/>"#,
                    i + 1,
                    k + 1
                )),
                None => out.push_str("<chart:data-point/>"),
            }
        }
        out.push_str("</chart:series>");
    }
    out.push_str("</chart:plot-area>");
    local_table(&mut out, rows);
    out.push_str("</chart:chart></office:chart></office:body></office:document-content>");
    out
}

fn class_of(v: Option<&str>) -> Option<String> {
    let v = v?.trim();
    Some(v.rsplit_once(':').map_or(v, |(_, l)| l).to_owned())
}

fn title_of(el: &Element) -> Option<String> {
    let t = el.child(CHART, "title")?;
    let text = t
        .elements()
        .filter(|p| p.is(TEXT, "p"))
        .map(crate::ods::paragraph_text)
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}

/// The chart of a parsed `Object N/content.xml` (`frame` stays default).
pub(crate) fn read_chart(doc: &Element) -> Option<SheetChart> {
    let chart = doc
        .child(OFFICE, "body")?
        .child(OFFICE, "chart")?
        .child(CHART, "chart")?;
    let styles: Vec<&Element> = doc
        .child(OFFICE, "automatic-styles")
        .map(|a| a.children_named(STYLE, "style").collect())
        .unwrap_or_default();
    let style = |name: Option<&str>| {
        name.and_then(|n| {
            styles
                .iter()
                .find(|s| s.attr(STYLE, "name") == Some(n))
                .copied()
        })
    };
    let mut c = SheetChart {
        class: class_of(chart.attr(CHART, "class")).unwrap_or_else(|| "bar".into()),
        title: title_of(chart),
        legend: chart
            .child(CHART, "legend")
            .map(|l| l.attr(CHART, "legend-position").unwrap_or("end").to_owned()),
        ..SheetChart::default()
    };
    let plot = chart.child(CHART, "plot-area")?;
    if let Some(p) =
        style(plot.attr(CHART, "style-name")).and_then(|s| s.child(STYLE, "chart-properties"))
    {
        let flag = |a: &str| p.attr(CHART, a) == Some("true");
        c.vertical = flag("vertical");
        c.stacked = flag("stacked");
        c.percentage = flag("percentage");
        c.three_d = flag("three-dimensional");
    }
    for axis in plot.children_named(CHART, "axis") {
        match axis.attr(CHART, "dimension") {
            Some("x") if c.x_title.is_none() && c.categories.is_none() => {
                c.x_title = title_of(axis);
                c.categories = axis
                    .child(CHART, "categories")
                    .and_then(|k| k.attr(TABLE, "cell-range-address"))
                    .map(str::to_owned);
            }
            Some("y") if axis.attr(CHART, "name") != Some("secondary-y") && c.y_title.is_none() => {
                c.y_title = title_of(axis);
            }
            _ => {}
        }
    }
    for s in plot.children_named(CHART, "series").take(255) {
        let color = style(s.attr(CHART, "style-name"))
            .and_then(|st| st.child(STYLE, "graphic-properties"))
            .and_then(|g| {
                g.attr(crate::ns::DRAW, "fill-color")
                    .or_else(|| g.attr(crate::ns::SVG, "stroke-color"))
            })
            .map(|v| v.trim_start_matches('#').to_ascii_uppercase())
            .filter(|v| v.len() == 6 && v.chars().all(|ch| ch.is_ascii_hexdigit()));
        let class = class_of(s.attr(CHART, "class")).filter(|k| *k != c.class);
        c.series.push(OdsChartSeries {
            values: s
                .attr(CHART, "values-cell-range-address")
                .map(str::to_owned),
            label: s.attr(CHART, "label-cell-address").map(str::to_owned),
            class,
            domains: s
                .children_named(CHART, "domain")
                .filter_map(|d| d.attr(TABLE, "cell-range-address"))
                .take(2)
                .map(str::to_owned)
                .collect(),
            secondary: s.attr(CHART, "attached-axis") == Some("secondary-y"),
            color,
        });
    }
    Some(c)
}

/// Parses `Object N/content.xml`.
pub(crate) fn parse_chart(data: &[u8], part: &str) -> Option<SheetChart> {
    read_chart(&dom::parse(data, part).ok()?)
}

/// A chart with its own data: one in a text or presentation, whose cell ranges are those of
/// the `table:table` inside the `chart:chart` (§11.1).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OdpChart {
    /// The chart.
    pub chart: SheetChart,
    /// The rows of its table: what the cells show, and the number of those that have one.
    pub rows: Vec<Vec<(String, Option<f64>)>>,
    /// Colours of the data points by series (`chart:data-point`), `RRGGBB`.
    pub points: Vec<Vec<Option<String>>>,
}

impl OdpChart {
    /// The range of column `col` of its table from row `first` to `last` (all from 0).
    #[must_use]
    pub fn range(col: usize, first: usize, last: usize) -> String {
        let mut name = String::new();
        let mut n = col + 1;
        while n > 0 {
            let digit = u8::try_from((n - 1) % 26).unwrap_or(0);
            name.insert(0, char::from(b'A' + digit));
            n = (n - 1) / 26;
        }
        let (a, b) = (first + 1, last.max(first) + 1);
        if a == b {
            format!("{LOCAL_TABLE}.${name}${a}")
        } else {
            format!("{LOCAL_TABLE}.${name}${a}:.${name}${b}")
        }
    }

    /// The cells of a range of its table (`local-table.$A$2:.$A$5`), in reading order.
    pub fn cells(&self, range: &str) -> Vec<(String, Option<f64>)> {
        let Some((_, area)) = crate::odf_ranges(range).into_iter().next() else {
            return Vec::new();
        };
        let (first, last) = area.split_once(':').unwrap_or((&area, &area));
        let (Some((r0, c0)), Some((r1, c1))) = (cell(first), cell(last)) else {
            return Vec::new();
        };
        self.rows
            .iter()
            .take(r1.saturating_add(1))
            .skip(r0)
            .flat_map(|row| {
                (c0..=c1.min(c0.saturating_add(1024)))
                    .map(|c| row.get(c).cloned().unwrap_or_default())
            })
            .collect()
    }
}

/// Row and column of `$B$3`, from 0.
fn cell(a1: &str) -> Option<(usize, usize)> {
    let a1 = a1.replace('$', "");
    let split = a1.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = a1.split_at(split);
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let col = letters.bytes().try_fold(0usize, |n, b| {
        let b = b.to_ascii_uppercase();
        b.is_ascii_uppercase()
            .then(|| n * 26 + usize::from(b - b'A') + 1)
    })?;
    Some((digits.parse::<usize>().ok()?.checked_sub(1)?, col - 1))
}

/// The chart and table of a chart document.
pub(crate) fn own_chart(doc: &Element) -> Option<OdpChart> {
    /// Most cells of the table.
    const MAX: usize = 1 << 20;
    let chart = read_chart(doc)?;
    let el = doc
        .child(OFFICE, "body")?
        .child(OFFICE, "chart")?
        .child(CHART, "chart")?;
    let mut rows = Vec::new();
    let mut left = MAX;
    let table = el.child(TABLE, "table")?;
    // The rows may stand in groups (§9.1.11 – §9.1.13).
    let lists = table.elements().flat_map(|e| {
        let inner = e.children_named(TABLE, "table-row");
        std::iter::once(e)
            .filter(|e| e.is(TABLE, "table-row"))
            .chain(inner)
    });
    for r in lists {
        let mut row = Vec::new();
        for c in r.children_named(TABLE, "table-cell") {
            let n = c
                .attr(TABLE, "number-columns-repeated")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(1)
                .clamp(1, 1024)
                .min(left);
            left -= n;
            let text: Vec<String> = c
                .children_named(TEXT, "p")
                .map(crate::ods::paragraph_text)
                .collect();
            let value = c
                .attr(OFFICE, "value")
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite());
            let text = match value {
                Some(v) if text.is_empty() => v.to_string(),
                _ => text.join("\n"),
            };
            row.extend(std::iter::repeat_n((text, value), n));
        }
        rows.push(row);
        if left == 0 {
            break;
        }
    }
    let colour = |name: Option<&str>| {
        let c = doc
            .child(OFFICE, "automatic-styles")?
            .children_named(STYLE, "style")
            .find(|s| name.is_some() && s.attr(STYLE, "name") == name)?
            .child(STYLE, "graphic-properties")?
            .attr(crate::ns::DRAW, "fill-color")?
            .strip_prefix('#')?
            .to_ascii_uppercase();
        (c.len() == 6 && c.chars().all(|ch| ch.is_ascii_hexdigit())).then_some(c)
    };
    let plot = el.child(CHART, "plot-area")?;
    let points = plot
        .children_named(CHART, "series")
        .take(chart.series.len())
        .map(|s| {
            let mut out = Vec::new();
            for p in s.children_named(CHART, "data-point") {
                let n = p
                    .attr(CHART, "repeated")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(1)
                    .clamp(1, 1024);
                let c = colour(p.attr(CHART, "style-name"));
                out.extend(std::iter::repeat_n(c, n));
                if out.len() > 4096 {
                    break;
                }
            }
            out
        })
        .collect();
    Some(OdpChart {
        chart,
        rows,
        points,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chart_object_has_a_styles_part() {
        let files = object_files("Object 1", String::new());
        let names = files.each_ref().map(|f| f.0.as_str());
        let parts = ["Object 1/", "Object 1/styles.xml", "Object 1/content.xml"];
        assert_eq!(names, parts);
        let styles = crate::dom::parse(&files[1].2, "styles.xml").unwrap();
        assert!(styles.is(crate::ns::OFFICE, "document-styles"));
    }
}
