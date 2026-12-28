//! The style and colour parts of an extended chart ([MS-ODRAWXML] 2.3 `cs:chartStyle` and
//! `cs:colorStyle`). They tell an application how to format elements added later; a desktop
//! presentation program does not open a deck whose chartex part lacks either (measured), while
//! classic charts do without. [`complete`] adds what is missing when a package is written, so a
//! file made without them is repaired by opening and saving it.

use crate::{resolve_target, Package, Relationship, Result, TargetMode};
use std::fmt::Write as _;

/// Content type of an extended chart part ([MS-ODRAWXML] 2.24 `cx:chartSpace`).
const CT_CHARTEX: &str = "application/vnd.ms-office.chartex+xml";

/// Content type of a chart style part.
pub const CT_STYLE: &str = "application/vnd.ms-office.chartstyle+xml";
/// Content type of a chart colour part.
pub const CT_COLORS: &str = "application/vnd.ms-office.chartcolorstyle+xml";
/// Relationship type chart part → style part.
pub const REL_STYLE: &str = "http://schemas.microsoft.com/office/2011/relationships/chartStyle";
/// Relationship type chart part → colour part.
pub const REL_COLORS: &str =
    "http://schemas.microsoft.com/office/2011/relationships/chartColorStyle";

const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const NS: &str = "xmlns:cs=\"http://schemas.microsoft.com/office/drawing/2012/chartStyle\" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\"";

/// The entries of `CT_ChartStyle` in the order of the schema, before and after the
/// `dataPointMarkerLayout`.
const ENTRIES: [&[&str]; 2] = [
    &[
        "axisTitle",
        "categoryAxis",
        "chartArea",
        "dataLabel",
        "dataLabelCallout",
        "dataPoint",
        "dataPoint3D",
        "dataPointLine",
        "dataPointMarker",
    ],
    &[
        "dataPointWireframe",
        "dataTable",
        "downBar",
        "dropLine",
        "errorBar",
        "floor",
        "gridlineMajor",
        "gridlineMinor",
        "hiLoLine",
        "leaderLine",
        "legend",
        "plotArea",
        "plotArea3D",
        "seriesAxis",
        "seriesLine",
        "title",
        "trendline",
        "trendlineLabel",
        "upBar",
        "valueAxis",
        "wall",
    ],
];

/// The look of one entry for charts of the type `layout` (cx:series@layoutId): references into the
/// theme, then shape and text properties. What Excel draws from it is what BlueOffice draws: pale
/// connectors, white between the cells of a tree and white names on them, boxes in a darker line, and
/// in a workbook (`framed`) a white area in a pale frame.
fn entry(name: &str, layout: &str, framed: bool) -> String {
    /// The colour of the series, from the colour part.
    const AUTO: &str = "<cs:styleClr val=\"auto\"/>";
    /// Text and lines: tints of the text colour, as BlueOffice draws a new chart.
    const INK: &str =
        "<a:schemeClr val=\"tx1\"><a:lumMod val=\"65000\"/><a:lumOff val=\"35000\"/></a:schemeClr>";
    const PALE: &str =
        "<a:schemeClr val=\"tx1\"><a:lumMod val=\"15000\"/><a:lumOff val=\"85000\"/></a:schemeClr>";
    const LIGHT: &str = "<a:schemeClr val=\"bg1\"/>";
    const DARKER: &str = "<a:schemeClr val=\"phClr\"><a:lumMod val=\"75000\"/></a:schemeClr>";
    let line = |w: u32, c: &str| {
        format!("<cs:spPr><a:ln w=\"{w}\"><a:solidFill>{c}</a:solidFill></a:ln></cs:spPr>")
    };
    let phclr = "<a:schemeClr val=\"phClr\"/>";
    let filled = format!("<cs:spPr><a:solidFill>{phclr}</a:solidFill></cs:spPr>");
    let tree = matches!(layout, "treemap" | "sunburst");
    let bordered = |w: u32, c: &str| {
        format!("<cs:spPr><a:solidFill>{phclr}</a:solidFill><a:ln w=\"{w}\"><a:solidFill>{c}</a:solidFill></a:ln></cs:spPr>")
    };
    let (ln, fill, sp) = match name {
        "chartArea" if framed => ("", "", bordered(9_525, PALE).replacen(phclr, LIGHT, 1)),
        "dataPoint" if tree => ("", AUTO, bordered(19_050, LIGHT)),
        "dataPoint" if layout == "boxWhisker" => (AUTO, AUTO, bordered(9_525, DARKER)),
        "seriesLine" if layout == "waterfall" => ("", "", line(9_525, PALE)),
        // Without a fill here a series that names no colour of its own is not seen.
        "dataPoint" | "dataPoint3D" => ("", AUTO, filled),
        "dataPointMarker" => (AUTO, AUTO, filled),
        "dataPointLine" => (AUTO, "", line(28_575, phclr)),
        "dataPointWireframe" | "trendline" => (AUTO, "", line(9_525, phclr)),
        "categoryAxis" | "gridlineMajor" | "gridlineMinor" => ("", "", line(9_525, PALE)),
        "dropLine" | "errorBar" | "hiLoLine" | "leaderLine" | "seriesLine" | "downBar"
        | "upBar" => ("", "", line(9_525, INK)),
        _ => ("", "", String::new()),
    };
    let idx = |c: &str| u8::from(!c.is_empty());
    let size = if name == "title" { 1_400 } else { 900 };
    let ink = if tree && name == "dataLabel" {
        LIGHT
    } else {
        INK
    };
    format!(
        "<cs:{name}><cs:lnRef idx=\"{}\">{ln}</cs:lnRef><cs:fillRef idx=\"{}\">{fill}</cs:fillRef><cs:effectRef idx=\"0\"/><cs:fontRef idx=\"minor\">{ink}</cs:fontRef>{sp}<cs:defRPr sz=\"{size}\"/></cs:{name}>",
        idx(ln),
        idx(fill)
    )
}

/// A style part for charts of the type `layout`: series in the colours of the theme, grey text,
/// pale grid and axis lines; in a workbook (`framed`) on white in a pale frame.
#[must_use]
pub fn style_xml(layout: &str, framed: bool) -> String {
    let mut out = format!("{HEAD}<cs:chartStyle {NS} id=\"201\">");
    for (i, names) in ENTRIES.iter().enumerate() {
        if i == 1 {
            out.push_str("<cs:dataPointMarkerLayout symbol=\"circle\" size=\"5\"/>");
        }
        for n in *names {
            out.push_str(&entry(n, layout, framed));
        }
    }
    out.push_str("</cs:chartStyle>");
    out
}

/// Elements of a chartex part that take their number in `val` ([MS-ODRAWXML] 2.24); BlueOffice
/// once wrote it as their text, which the reference programs refuse.
const VALUED: [&str; 3] = ["axisId", "binCount", "binSize"];

/// The positions of a map's colour scale ([MS-ODRAWXML] 2.24 `CT_ValueColorPositions`), by the
/// name BlueOffice once gave them: a number or percentage under that name makes the reference
/// spreadsheet refuse the workbook (measured 2026-12-24).
const POSITIONS: [(&str, &str); 3] = [
    ("min", "minPosition"),
    ("mid", "midPosition"),
    ("max", "maxPosition"),
];

/// `xml` with the elements of [`VALUED`] and [`POSITIONS`] as they belong; `None` = nothing to correct.
fn corrected(xml: &str) -> Option<String> {
    let mut out = xml.to_owned();
    for name in VALUED {
        let (open, close) = (format!("<cx:{name}>"), format!("</cx:{name}>"));
        let mut from = 0;
        while let Some(i) = out[from..].find(&open).map(|i| i + from) {
            let start = i + open.len();
            let Some(len) = out[start..].find(&close) else {
                break;
            };
            let v = out[start..start + len].trim().to_owned();
            from = start;
            if v.parse::<f64>().is_ok_and(f64::is_finite) {
                out.replace_range(
                    i..start + len + close.len(),
                    &format!("<cx:{name} val=\"{v}\"/>"),
                );
                from = i;
            }
        }
    }
    if out.contains("<cx:valueColorPositions") {
        for (old, new) in POSITIONS {
            out = out
                .replace(&format!("<cx:{old}>"), &format!("<cx:{new}>"))
                .replace(&format!("</cx:{old}>"), &format!("</cx:{new}>"));
        }
    }
    (out != xml).then_some(out)
}

/// A colour part cycling through the six accents of the theme.
#[must_use]
pub fn colors_xml() -> String {
    let mut out = format!("{HEAD}<cs:colorStyle {NS} meth=\"cycle\" id=\"10\">");
    for i in 1..=6 {
        let _ = write!(out, "<a:schemeClr val=\"accent{i}\"/>");
    }
    out.push_str("<cs:variation/></cs:colorStyle>");
    out
}

/// Give every extended chart part of `pkg` the style and the colour part it lacks, and correct
/// numbers written in the wrong place; returns how many parts were added or corrected. A complete
/// and correct chart is not touched.
pub fn complete(pkg: &mut Package) -> Result<usize> {
    let ct = pkg.content_types()?;
    let charts: Vec<String> = pkg
        .parts()
        .iter()
        .filter(|p| ct.get(&p.name) == Some(CT_CHARTEX))
        .map(|p| p.name.clone())
        .collect();
    let mut added = 0;
    for chart in charts {
        let fixed = pkg
            .part(&chart)
            .and_then(|p| std::str::from_utf8(&p.data).ok())
            .and_then(corrected);
        if let Some(xml) = fixed {
            pkg.put_part(&chart, xml.into_bytes());
            added += 1;
        }
        let layout = pkg
            .part(&chart)
            .and_then(|p| std::str::from_utf8(&p.data).ok())
            .and_then(|x| x.split_once("layoutId=\"")?.1.split_once('"'))
            .map_or_else(String::new, |(l, _)| l.to_owned());
        // Relationships that cannot be read stay as they are.
        let Ok(mut rels) = pkg.relationships(&chart) else {
            continue;
        };
        let before = rels.len();
        let dir = chart.rsplit_once('/').map_or("", |(d, _)| d).to_owned();
        for (rel_type, content_type, stem, xml) in [
            (
                REL_STYLE,
                CT_STYLE,
                "style",
                style_xml(&layout, chart.starts_with("/xl/")),
            ),
            (REL_COLORS, CT_COLORS, "colors", colors_xml()),
        ] {
            let name = match rels.iter().find(|r| r.rel_type == rel_type) {
                Some(r) if r.mode == TargetMode::External => continue,
                Some(r) => resolve_target(&chart, &r.target),
                None => {
                    let Some(n) = (1..=u32::MAX)
                        .find(|n| pkg.part(&format!("{dir}/{stem}{n}.xml")).is_none())
                    else {
                        continue;
                    };
                    let Some(id) = (1..=u32::MAX)
                        .map(|n| format!("rId{n}"))
                        .find(|id| rels.iter().all(|r| &r.id != id))
                    else {
                        continue;
                    };
                    rels.push(Relationship {
                        id,
                        rel_type: rel_type.into(),
                        target: format!("{stem}{n}.xml"),
                        mode: TargetMode::Internal,
                    });
                    format!("{dir}/{stem}{n}.xml")
                }
            };
            // A relationship may also point at a part that is not there.
            if pkg.part(&name).is_none() {
                pkg.add_part(&name, content_type, xml.into_bytes())?;
                added += 1;
            }
        }
        if rels.len() != before {
            pkg.set_relationships(&chart, &rels);
        }
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHART: &str = "/ppt/charts/chartEx1.xml";

    fn package() -> Package {
        let mut p = Package::new();
        p.add_part(CHART, CT_CHARTEX, b"<cx:chartSpace/>".to_vec())
            .unwrap();
        p
    }

    #[test]
    fn a_chart_without_style_and_colours_gets_both_once() {
        let mut p = package();
        // Names in use are left alone; so is the workbook's relationship.
        p.add_part("/ppt/charts/style1.xml", CT_STYLE, b"<other/>".to_vec())
            .unwrap();
        let book = Relationship {
            id: "rId1".into(),
            rel_type: "package".into(),
            target: "../embeddings/book.xlsx".into(),
            mode: TargetMode::Internal,
        };
        p.set_relationships(CHART, std::slice::from_ref(&book));
        assert_eq!(complete(&mut p).unwrap(), 2);
        let rels = p.relationships(CHART).unwrap();
        assert_eq!(rels[0], book);
        let of = |t: &str| p.related_part(CHART, t).unwrap().unwrap();
        assert_eq!(of(REL_STYLE), "/ppt/charts/style2.xml");
        assert_eq!(of(REL_COLORS), "/ppt/charts/colors1.xml");
        let ct = p.content_types().unwrap();
        assert_eq!(ct.get("/ppt/charts/style2.xml"), Some(CT_STYLE));
        assert_eq!(ct.get("/ppt/charts/colors1.xml"), Some(CT_COLORS));
        assert_eq!(p.part("/ppt/charts/style1.xml").unwrap().data, b"<other/>");
        let once = p.write().unwrap();
        assert_eq!(complete(&mut p).unwrap(), 0);
        assert_eq!(p.write().unwrap(), once);
    }

    #[test]
    fn parts_of_its_own_stay_and_only_the_missing_one_comes() {
        let mut p = package();
        p.add_part("/ppt/charts/style7.xml", CT_STYLE, b"<own/>".to_vec())
            .unwrap();
        let rel = |id: &str, t: &str, target: &str| Relationship {
            id: id.into(),
            rel_type: t.into(),
            target: target.into(),
            mode: TargetMode::Internal,
        };
        // The colour part is named, but not in the file.
        p.set_relationships(
            CHART,
            &[
                rel("rId1", REL_STYLE, "style7.xml"),
                rel("rId2", REL_COLORS, "colors7.xml"),
            ],
        );
        let rels = p
            .part("/ppt/charts/_rels/chartEx1.xml.rels")
            .unwrap()
            .data
            .clone();
        assert_eq!(complete(&mut p).unwrap(), 1);
        assert_eq!(p.part("/ppt/charts/style7.xml").unwrap().data, b"<own/>");
        assert!(p.part("/ppt/charts/colors7.xml").is_some());
        assert_eq!(
            p.part("/ppt/charts/_rels/chartEx1.xml.rels").unwrap().data,
            rels
        );
    }

    #[test]
    fn classic_charts_and_other_packages_are_left_alone() {
        let mut p = Package::new();
        p.add_part(
            "/xl/charts/chart1.xml",
            "application/vnd.openxmlformats-officedocument.drawingml.chart+xml",
            b"<c:chartSpace/>".to_vec(),
        )
        .unwrap();
        let before = p.write().unwrap();
        assert_eq!(complete(&mut p).unwrap(), 0);
        assert_eq!(p.write().unwrap(), before);
    }

    #[test]
    fn numbers_written_as_text_are_corrected() {
        let old = "<cx:s><cx:axisId>0</cx:axisId><cx:axisId>2</cx:axisId></cx:s><cx:binSize>2.5</cx:binSize><cx:binCount val=\"3\"/><cx:axisId></cx:axisId>";
        assert_eq!(
            corrected(old).unwrap(),
            "<cx:s><cx:axisId val=\"0\"/><cx:axisId val=\"2\"/></cx:s><cx:binSize val=\"2.5\"/><cx:binCount val=\"3\"/><cx:axisId></cx:axisId>"
        );
        assert_eq!(corrected("<cx:axisId val=\"0\"/>"), None);
        assert_eq!(corrected("<cx:binSize>9"), None);
    }

    #[test]
    fn positions_of_a_colour_scale_get_their_names() {
        let old = "<cx:valueColorPositions count=\"3\"><cx:min><cx:extremeValue/></cx:min><cx:mid><cx:number val=\"0\"/></cx:mid><cx:max><cx:extremeValue/></cx:max></cx:valueColorPositions>";
        let new = corrected(old).unwrap();
        assert_eq!(
            new,
            "<cx:valueColorPositions count=\"3\"><cx:minPosition><cx:extremeValue/></cx:minPosition><cx:midPosition><cx:number val=\"0\"/></cx:midPosition><cx:maxPosition><cx:extremeValue/></cx:maxPosition></cx:valueColorPositions>"
        );
        assert_eq!(corrected(&new), None);
        assert_eq!(corrected("<cx:min>1</cx:min>"), None);
    }

    #[test]
    fn series_without_a_colour_of_their_own_are_filled() {
        let e = entry("dataPoint", "funnel", true);
        assert!(
            e.contains("<cs:fillRef idx=\"1\"><cs:styleClr val=\"auto\"/>"),
            "{e}"
        );
    }

    #[test]
    fn both_parts_are_well_formed() {
        for xml in [
            style_xml("waterfall", true),
            style_xml("treemap", false),
            style_xml("boxWhisker", true),
            colors_xml(),
        ] {
            let mut r = crate::xml::XmlReader::new(xml.as_bytes(), "part");
            while !matches!(r.read().unwrap(), quick_xml::events::Event::Eof) {}
            assert_eq!(r.depth(), 0);
        }
    }
}
