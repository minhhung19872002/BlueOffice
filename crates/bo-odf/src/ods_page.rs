//! Page setup of spreadsheet tables: ODF 1.3 Part 3, §16.5 `style:page-layout` (paper, margins,
//! scaling, what is printed) and §16.9 `style:master-page` with its headers and footers
//! (§16.10–16.12, regions §16.15–16.17, fields §7.3). A table uses a master page through the
//! `style:master-page-name` of its table style (§19.507).

use std::collections::HashMap;

use crate::dom::{escape, Element};
use crate::ns::{FO, STYLE, TEXT};
use crate::ods::write_text;

/// A piece of header or footer text.
#[derive(Debug, Clone, PartialEq)]
pub enum HfPart {
    /// Literal text (`\n` starts a new paragraph).
    Text(String),
    /// §7.3.3 `text:page-number`.
    Page,
    /// §7.5.18.8 `text:page-count`.
    Pages,
    /// §7.3.2 `text:date`.
    Date,
    /// §7.3.3 `text:time`.
    Time,
    /// §7.3.11 `text:sheet-name`.
    Sheet,
    /// §7.3.10 `text:file-name` (`text:display="name-and-extension"`).
    File,
    /// The folder: `text:file-name text:display="path"`.
    Path,
}

/// The left, centre and right regions of a header or footer.
pub type HfRegions = [Vec<HfPart>; 3];

/// Headers or footers of a page style.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HfSet {
    /// Every page (odd pages when `even` is set).
    pub odd: Option<HfRegions>,
    /// Even (left) pages: `style:header-left`.
    pub even: Option<HfRegions>,
    /// The first page: `style:header-first`.
    pub first: Option<HfRegions>,
}

/// Page margins in points, measured like a spreadsheet's page margins: `top` / `bottom` reach
/// the body, `header` / `footer` the header and footer.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Margins {
    /// Left margin.
    pub left: f64,
    /// Right margin.
    pub right: f64,
    /// Page top to the body.
    pub top: f64,
    /// Body to the page bottom.
    pub bottom: f64,
    /// Page top to the header.
    pub header: f64,
    /// Footer to the page bottom.
    pub footer: f64,
}

/// Page setup of one table.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageSetup {
    /// Paper (width, height) in points, portrait.
    pub paper: Option<(f64, f64)>,
    /// `style:print-orientation="landscape"`.
    pub landscape: bool,
    /// Margins.
    pub margins: Option<Margins>,
    /// `style:scale-to` percentage.
    pub scale: Option<u32>,
    /// `style:scale-to-X` / `style:scale-to-Y`: pages across and down (0 = any).
    pub fit: Option<(u32, u32)>,
    /// `style:first-page-number`.
    pub first_page: Option<u32>,
    /// `style:print` contains `grid`.
    pub grid: bool,
    /// `style:print` contains `headers` (row and column headings).
    pub headings: bool,
    /// `style:table-centering` horizontal.
    pub center_h: bool,
    /// `style:table-centering` vertical.
    pub center_v: bool,
    /// Headers.
    pub header: HfSet,
    /// Footers.
    pub footer: HfSet,
}

fn pt(v: f64) -> String {
    format!("{}pt", crate::units::fmt_num(v.max(0.0), 2))
}

fn write_region(out: &mut String, el: &str, parts: &[HfPart]) {
    if parts.is_empty() {
        return;
    }
    out.push_str(&format!("<style:{el}><text:p>"));
    for p in parts {
        match p {
            HfPart::Text(t) => {
                for (i, line) in t.split('\n').enumerate() {
                    if i > 0 {
                        out.push_str("</text:p><text:p>");
                    }
                    write_text(out, line);
                }
            }
            HfPart::Page => out.push_str("<text:page-number>1</text:page-number>"),
            HfPart::Pages => out.push_str("<text:page-count>1</text:page-count>"),
            HfPart::Date => out.push_str("<text:date/>"),
            HfPart::Time => out.push_str("<text:time/>"),
            HfPart::Sheet => out.push_str("<text:sheet-name>???</text:sheet-name>"),
            HfPart::File => out.push_str(
                r#"<text:file-name text:display="name-and-extension">???</text:file-name>"#,
            ),
            HfPart::Path => {
                out.push_str(r#"<text:file-name text:display="path">???</text:file-name>"#);
            }
        }
    }
    out.push_str(&format!("</text:p></style:{el}>"));
}

fn write_hf(out: &mut String, el: &str, regions: Option<&HfRegions>) {
    let Some(r) = regions else {
        return;
    };
    out.push_str(&format!("<style:{el}>"));
    if r.iter().all(Vec::is_empty) {
        out.push_str("<text:p/>");
    } else {
        write_region(out, "region-left", &r[0]);
        write_region(out, "region-center", &r[1]);
        write_region(out, "region-right", &r[2]);
    }
    out.push_str(&format!("</style:{el}>"));
}

/// `style:page-layout` named `name`, for styles.xml's automatic styles.
pub(crate) fn write_page_layout(out: &mut String, name: &str, p: &PageSetup) {
    out.push_str(&format!(
        r#"<style:page-layout style:name="{}"><style:page-layout-properties"#,
        escape(name)
    ));
    if let Some((w, h)) = p.paper {
        let (w, h) = if p.landscape { (h, w) } else { (w, h) };
        out.push_str(&format!(
            r#" fo:page-width="{}" fo:page-height="{}""#,
            pt(w),
            pt(h)
        ));
    }
    out.push_str(&format!(
        r#" style:print-orientation="{}""#,
        if p.landscape { "landscape" } else { "portrait" }
    ));
    let has_header = p.header.odd.is_some();
    let has_footer = p.footer.odd.is_some();
    if let Some(m) = p.margins {
        out.push_str(&format!(
            r#" fo:margin-left="{}" fo:margin-right="{}" fo:margin-top="{}" fo:margin-bottom="{}""#,
            pt(m.left),
            pt(m.right),
            pt(if has_header { m.header } else { m.top }),
            pt(if has_footer { m.footer } else { m.bottom })
        ));
    }
    let mut print = vec!["objects", "charts", "drawings", "zero-values"];
    if p.grid {
        print.insert(0, "grid");
    }
    if p.headings {
        print.insert(0, "headers");
    }
    out.push_str(&format!(r#" style:print="{}""#, print.join(" ")));
    if let Some(n) = p.first_page.filter(|&n| n > 0) {
        out.push_str(&format!(r#" style:first-page-number="{n}""#));
    }
    // 0 pages (any number) is written as a missing attribute.
    if let Some((x, y)) = p.fit {
        if x > 0 {
            out.push_str(&format!(r#" style:scale-to-X="{x}""#));
        }
        if y > 0 {
            out.push_str(&format!(r#" style:scale-to-Y="{y}""#));
        }
    } else if let Some(s) = p.scale {
        out.push_str(&format!(r#" style:scale-to="{}%""#, s.clamp(10, 400)));
    }
    let centering = match (p.center_h, p.center_v) {
        (true, true) => "both",
        (true, false) => "horizontal",
        (false, true) => "vertical",
        (false, false) => "none",
    };
    out.push_str(&format!(r#" style:table-centering="{centering}"/>"#));
    // §16.7 style:header-style: the space between the header and the body.
    let m = p.margins.unwrap_or_default();
    for (el, on, gap) in [
        ("header-style", has_header, m.top - m.header),
        ("footer-style", has_footer, m.bottom - m.footer),
    ] {
        if on {
            out.push_str(&format!(
                r#"<style:{el}><style:header-footer-properties fo:min-height="0pt" fo:margin-{}="{}"/></style:{el}>"#,
                if el == "header-style" { "bottom" } else { "top" },
                pt(gap)
            ));
        }
    }
    out.push_str("</style:page-layout>");
}

/// `style:master-page` named `name` using page layout `layout`.
pub(crate) fn write_master_page(out: &mut String, name: &str, layout: &str, p: &PageSetup) {
    out.push_str(&format!(
        r#"<style:master-page style:name="{}" style:page-layout-name="{}">"#,
        escape(name),
        escape(layout)
    ));
    if p.header.odd.is_some() {
        write_hf(out, "header", p.header.odd.as_ref());
        write_hf(out, "header-left", p.header.even.as_ref());
        write_hf(out, "header-first", p.header.first.as_ref());
    }
    if p.footer.odd.is_some() {
        write_hf(out, "footer", p.footer.odd.as_ref());
        write_hf(out, "footer-left", p.footer.even.as_ref());
        write_hf(out, "footer-first", p.footer.first.as_ref());
    }
    out.push_str("</style:master-page>");
}

fn length(e: &Element, ns: &str, name: &str) -> Option<f64> {
    e.attr(ns, name)
        .and_then(crate::units::parse_length)
        .map(|t| f64::from(t.0) / 20.0)
}

fn read_parts(p: &Element, out: &mut Vec<HfPart>) {
    for node in &p.children {
        match node {
            crate::dom::Node::Text(t) => push_text(out, t),
            crate::dom::Node::Element(e) => {
                let part = match (e.ns.as_str(), e.name.as_str()) {
                    (TEXT, "page-number") => Some(HfPart::Page),
                    (TEXT, "page-count") => Some(HfPart::Pages),
                    (TEXT, "date") => Some(HfPart::Date),
                    (TEXT, "time") => Some(HfPart::Time),
                    (TEXT, "sheet-name") => Some(HfPart::Sheet),
                    (TEXT, "file-name") => match e.attr(TEXT, "display") {
                        Some("path") => Some(HfPart::Path),
                        Some("full") => {
                            out.push(HfPart::Path);
                            Some(HfPart::File)
                        }
                        _ => Some(HfPart::File),
                    },
                    (TEXT, "title") => Some(HfPart::File),
                    (TEXT, "s") => {
                        let n = e
                            .attr(TEXT, "c")
                            .and_then(|c| c.parse().ok())
                            .unwrap_or(1usize);
                        push_text(out, &" ".repeat(n.min(100)));
                        None
                    }
                    (TEXT, "tab") => {
                        push_text(out, "\t");
                        None
                    }
                    (TEXT, "line-break") => {
                        push_text(out, "\n");
                        None
                    }
                    _ => {
                        read_parts(e, out);
                        None
                    }
                };
                if let Some(part) = part {
                    if out.len() < 1000 {
                        out.push(part);
                    }
                }
            }
        }
    }
}

fn push_text(out: &mut Vec<HfPart>, t: &str) {
    if t.is_empty() {
        return;
    }
    if let Some(HfPart::Text(last)) = out.last_mut() {
        if last.len() < 10_000 {
            last.push_str(t);
        }
    } else if out.len() < 1000 {
        out.push(HfPart::Text(t.to_owned()));
    }
}

fn read_paragraphs(e: &Element) -> Vec<HfPart> {
    let mut out = Vec::new();
    for (i, p) in e.children_named(TEXT, "p").enumerate() {
        if i > 0 {
            push_text(&mut out, "\n");
        }
        read_parts(p, &mut out);
    }
    out
}

fn read_hf(e: &Element) -> Option<HfRegions> {
    if e.attr(STYLE, "display") == Some("false") {
        return None;
    }
    let left = e.child(STYLE, "region-left");
    let center = e.child(STYLE, "region-center");
    let right = e.child(STYLE, "region-right");
    if left.is_none() && center.is_none() && right.is_none() {
        // Text without regions is centred.
        return Some([Vec::new(), read_paragraphs(e), Vec::new()]);
    }
    Some([
        left.map(read_paragraphs).unwrap_or_default(),
        center.map(read_paragraphs).unwrap_or_default(),
        right.map(read_paragraphs).unwrap_or_default(),
    ])
}

/// Page setups of styles.xml's master pages, by master page name.
pub(crate) fn read_master_pages(styles: &Element) -> HashMap<String, PageSetup> {
    let layouts: HashMap<&str, &Element> = styles
        .child(crate::ns::OFFICE, "automatic-styles")
        .into_iter()
        .chain(styles.child(crate::ns::OFFICE, "styles"))
        .flat_map(|a| a.children_named(STYLE, "page-layout"))
        .filter_map(|l| Some((l.attr(STYLE, "name")?, l)))
        .collect();
    let mut out = HashMap::new();
    let Some(masters) = styles.child(crate::ns::OFFICE, "master-styles") else {
        return out;
    };
    for mp in masters.children_named(STYLE, "master-page").take(1000) {
        let Some(name) = mp.attr(STYLE, "name") else {
            continue;
        };
        let mut p = PageSetup {
            header: HfSet {
                odd: mp.child(STYLE, "header").and_then(read_hf),
                even: mp.child(STYLE, "header-left").and_then(read_hf),
                first: mp.child(STYLE, "header-first").and_then(read_hf),
            },
            footer: HfSet {
                odd: mp.child(STYLE, "footer").and_then(read_hf),
                even: mp.child(STYLE, "footer-left").and_then(read_hf),
                first: mp.child(STYLE, "footer-first").and_then(read_hf),
            },
            ..PageSetup::default()
        };
        if let Some(layout) = mp
            .attr(STYLE, "page-layout-name")
            .and_then(|n| layouts.get(n))
        {
            read_layout(layout, &mut p);
        }
        out.insert(name.to_owned(), p);
    }
    out
}

fn read_layout(layout: &Element, p: &mut PageSetup) {
    let Some(props) = layout.child(STYLE, "page-layout-properties") else {
        return;
    };
    p.landscape = props.attr(STYLE, "print-orientation") == Some("landscape");
    if let (Some(w), Some(h)) = (
        length(props, FO, "page-width"),
        length(props, FO, "page-height"),
    ) {
        if w > 0.0 && h > 0.0 {
            p.paper = Some((w.min(h), w.max(h)));
            if props.attr(STYLE, "print-orientation").is_none() {
                p.landscape = w > h;
            }
        }
    }
    let print = props.attr(STYLE, "print").unwrap_or_default();
    p.grid = print.split_whitespace().any(|w| w == "grid");
    p.headings = print.split_whitespace().any(|w| w == "headers");
    let centering = props.attr(STYLE, "table-centering").unwrap_or("none");
    p.center_h = matches!(centering, "horizontal" | "both");
    p.center_v = matches!(centering, "vertical" | "both");
    let pages = |n: &str| {
        props
            .attr(STYLE, n)
            .and_then(|v| v.trim().parse::<u32>().ok())
    };
    p.first_page = pages("first-page-number").filter(|&n| n > 0);
    let (x, y) = (pages("scale-to-X"), pages("scale-to-Y"));
    if x.is_some() || y.is_some() {
        p.fit = Some((x.unwrap_or(0).min(32_767), y.unwrap_or(0).min(32_767)));
    } else if let Some(n) = pages("scale-to-pages") {
        p.fit = Some((n.min(32_767), n.min(32_767)));
    } else if let Some(s) = props
        .attr(STYLE, "scale-to")
        .and_then(|v| v.trim().trim_end_matches('%').trim().parse::<f64>().ok())
    {
        if s.is_finite() {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let s = s.round().clamp(10.0, 400.0) as u32;
            p.scale = Some(s);
        }
    }
    let side = |n: &str| length(props, FO, n).or_else(|| length(props, FO, "margin"));
    let (left, right, top, bottom) = (
        side("margin-left"),
        side("margin-right"),
        side("margin-top"),
        side("margin-bottom"),
    );
    if left.is_none() && right.is_none() && top.is_none() && bottom.is_none() {
        return;
    }
    let (top, bottom) = (top.unwrap_or(0.0), bottom.unwrap_or(0.0));
    // The body starts after the header's height and spacing.
    let extent = |el: &str, gap: &str| {
        layout
            .child(STYLE, el)
            .and_then(|s| s.child(STYLE, "header-footer-properties"))
            .map_or(0.0, |h| {
                length(h, FO, "min-height")
                    .unwrap_or(0.0)
                    .max(length(h, FO, "height").unwrap_or(0.0))
                    + length(h, FO, gap).unwrap_or(0.0)
            })
    };
    let (hx, fx) = if p.header.odd.is_some() || p.footer.odd.is_some() {
        (
            if p.header.odd.is_some() {
                extent("header-style", "margin-bottom")
            } else {
                0.0
            },
            if p.footer.odd.is_some() {
                extent("footer-style", "margin-top")
            } else {
                0.0
            },
        )
    } else {
        (0.0, 0.0)
    };
    // Without a header the distance to it is not stored: use the usual 0.3 in.
    let (header, footer) = (
        if p.header.odd.is_some() {
            top
        } else {
            top.min(21.6)
        },
        if p.footer.odd.is_some() {
            bottom
        } else {
            bottom.min(21.6)
        },
    );
    p.margins = Some(Margins {
        left: left.unwrap_or(0.0),
        right: right.unwrap_or(0.0),
        top: top + hx,
        bottom: bottom + fx,
        header,
        footer,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_setup_round_trips() {
        let regions = |c: Vec<HfPart>| {
            [
                Vec::new(),
                c,
                vec![HfPart::Page, HfPart::Text(" / ".into()), HfPart::Pages],
            ]
        };
        let p = PageSetup {
            paper: Some((595.3, 841.9)),
            landscape: true,
            margins: Some(Margins {
                left: 50.4,
                right: 50.4,
                top: 54.0,
                bottom: 54.0,
                header: 21.6,
                footer: 21.6,
            }),
            fit: Some((1, 0)),
            grid: true,
            center_h: true,
            header: HfSet {
                odd: Some(regions(vec![
                    HfPart::Sheet,
                    HfPart::Text(" – Bảng\nDòng 2".into()),
                ])),
                even: Some(regions(vec![HfPart::File])),
                first: None,
            },
            footer: HfSet {
                odd: Some([
                    vec![HfPart::Date, HfPart::Text(" ".into()), HfPart::Time],
                    Vec::new(),
                    vec![HfPart::Path],
                ]),
                ..HfSet::default()
            },
            ..PageSetup::default()
        };
        let mut styles = format!(
            "<office:document-styles {}><office:automatic-styles>",
            crate::odt_write::XMLNS
        );
        write_page_layout(&mut styles, "pm1", &p);
        styles.push_str("</office:automatic-styles><office:master-styles>");
        write_master_page(&mut styles, "Mp1", "pm1", &p);
        styles.push_str("</office:master-styles></office:document-styles>");
        let el = crate::dom::parse(styles.as_bytes(), "styles.xml").unwrap();
        let back = read_master_pages(&el).remove("Mp1").unwrap();
        let mut want = p.clone();
        want.paper = Some((595.3, 841.9));
        let m = back.margins.unwrap();
        assert!(
            (m.top - 54.0).abs() < 0.1 && (m.header - 21.6).abs() < 0.1,
            "{m:?}"
        );
        want.margins = back.margins;
        assert_eq!(back, want);
    }
}
