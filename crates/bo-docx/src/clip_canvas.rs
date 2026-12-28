//! Shapes another office program copied ([`bo_drawingml::clipboard`]) as a document. As the
//! reference pastes them (measured with copies of own decks and sheets): charts and diagrams
//! stand in the line, no wider than the text; a picture alone too; all else floats in front of
//! the text in its size, placed as it was from the corner of the copy. The text of a shape
//! becomes WordprocessingML (§17.17.1 `txbxContent`), a table a table of the document.

use crate::group::{esc, kid, w_node, xml_of, R_NS, WPG_NS};
use crate::shape::WPS_NS;
use bo_drawingml::clipboard::Canvas;
use bo_drawingml::color::{find_color, resolve, ColorContext, Rgba};
use bo_model::slide::{Theme, XmlElement, XmlNode};
use bo_model::Document;
use bo_opc::{Package, Relationship, TargetMode};
use std::fmt::Write as _;

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const WP_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
const A_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const M_NS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const PIC_NS: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
const CT_NS: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
/// Text without a size (§21.1.2.3.9 rPr@sz) in hundredths of a point.
const PLAIN_SIZE: i64 = 1800;
/// Levels of text (§21.1.2.2.7 pPr@lvl).
const LEVELS: usize = 9;

/// What text is made with.
struct Look<'a> {
    theme: Option<&'a Theme>,
    /// `w:abstractNum` of the bullets and numbers met so far.
    lists: Vec<String>,
}

fn on(v: Option<&str>) -> bool {
    matches!(v, Some("1" | "true"))
}

fn num(el: Option<&XmlElement>, attr: &str) -> Option<i64> {
    el?.attr(attr)?.parse().ok()
}

/// The names §17.18.97 ST_ThemeColor gives the colours of §20.1.10.54.
fn theme_name(scheme: &str) -> Option<&'static str> {
    Some(match scheme {
        "tx1" | "dk1" => "text1",
        "bg1" | "lt1" => "background1",
        "tx2" | "dk2" => "text2",
        "bg2" | "lt2" => "background2",
        "accent1" => "accent1",
        "accent2" => "accent2",
        "accent3" => "accent3",
        "accent4" => "accent4",
        "accent5" => "accent5",
        "accent6" => "accent6",
        "hlink" => "hyperlink",
        "folHlink" => "followedHyperlink",
        _ => return None,
    })
}

impl Look<'_> {
    fn hex(&self, el: &XmlElement) -> Option<String> {
        let ctx = ColorContext {
            theme: self.theme,
            clr_map: &[],
            ph_clr: None::<Rgba>,
        };
        find_color(el).map(|c| format!("{:06X}", resolve(&c, &ctx).to_hex()))
    }

    /// §17.3.2.6 color from an element that holds a colour.
    fn color(&self, el: &XmlElement) -> String {
        let Some(hex) = self.hex(el) else {
            return String::new();
        };
        let plain = kid(el, "schemeClr").filter(|c| c.elements().next().is_none());
        let name = plain.and_then(|c| theme_name(c.attr("val")?));
        let name = name.map_or_else(String::new, |n| format!(" w:themeColor=\"{n}\""));
        format!("<w:color w:val=\"{hex}\"{name}/>")
    }

    /// §17.3.2.28 rPr from the properties in `from`, the nearest first.
    fn run(&self, from: &[&XmlElement], font: Option<&XmlElement>) -> String {
        let attr = |a: &str| from.iter().find_map(|p| p.attr(a));
        let child = |c: &str| from.iter().find_map(|p| kid(p, c));
        let mut out = String::new();
        match child("latin").and_then(|f| f.attr("typeface")).unwrap_or("+mn-lt") {
            "" => {}
            f if f.starts_with("+mj") => out.push_str("<w:rFonts w:asciiTheme=\"majorHAnsi\" w:eastAsiaTheme=\"majorEastAsia\" w:hAnsiTheme=\"majorHAnsi\" w:cstheme=\"majorBidi\"/>"),
            f if f.starts_with('+') => out.push_str("<w:rFonts w:asciiTheme=\"minorHAnsi\" w:eastAsiaTheme=\"minorEastAsia\" w:hAnsiTheme=\"minorHAnsi\" w:cstheme=\"minorBidi\"/>"),
            f => {
                let f = esc(f);
                let _ = write!(out, "<w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:eastAsia=\"{f}\" w:cs=\"{f}\"/>");
            }
        }
        if on(attr("b")) {
            out.push_str("<w:b/><w:bCs/>");
        }
        if on(attr("i")) {
            out.push_str("<w:i/><w:iCs/>");
        }
        match attr("cap") {
            Some("all") => out.push_str("<w:caps/>"),
            Some("small") => out.push_str("<w:smallCaps/>"),
            _ => {}
        }
        match attr("strike") {
            Some("sngStrike") => out.push_str("<w:strike/>"),
            Some("dblStrike") => out.push_str("<w:dstrike/>"),
            _ => {}
        }
        if let Some(c) = child("solidFill").or(font) {
            out.push_str(&self.color(c));
        }
        let size = attr("sz")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(PLAIN_SIZE);
        let half = (size / 50).clamp(2, 3276);
        let _ = write!(out, "<w:sz w:val=\"{half}\"/><w:szCs w:val=\"{half}\"/>");
        if let Some(c) = child("highlight").and_then(|h| self.hex(h)) {
            let _ = write!(
                out,
                "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{c}\"/>"
            );
        }
        let line = match attr("u") {
            None | Some("none") => "",
            Some("dbl") => "double",
            Some("heavy") => "thick",
            Some("dotted") => "dotted",
            Some("dash") => "dash",
            Some("wavy") => "wave",
            Some(_) => "single",
        };
        if !line.is_empty() {
            let _ = write!(out, "<w:u w:val=\"{line}\"/>");
        }
        match attr("baseline").and_then(|b| b.trim_end_matches('%').parse::<f64>().ok()) {
            Some(b) if b > 0.0 => out.push_str("<w:vertAlign w:val=\"superscript\"/>"),
            Some(b) if b < 0.0 => out.push_str("<w:vertAlign w:val=\"subscript\"/>"),
            _ => {}
        }
        out
    }

    /// The number of the list whose items look like the bullet of `props` (§21.1.2.4).
    fn list(&mut self, props: &[&XmlElement]) -> Option<usize> {
        // The nearest of the three kinds counts.
        let kind = props.iter().find_map(|p| {
            p.elements()
                .find(|c| matches!(c.local(), "buChar" | "buAutoNum" | "buNone" | "buBlip"))
        })?;
        let (format, text) = match kind.local() {
            "buChar" => ("bullet", kind.attr("char").unwrap_or("•").to_owned()),
            "buBlip" => ("bullet", "•".to_owned()),
            "buAutoNum" => {
                let t = kind.attr("type").unwrap_or("arabicPeriod");
                let format = match t {
                    _ if t.starts_with("alphaLc") => "lowerLetter",
                    _ if t.starts_with("alphaUc") => "upperLetter",
                    _ if t.starts_with("romanLc") => "lowerRoman",
                    _ if t.starts_with("romanUc") => "upperRoman",
                    _ => "decimal",
                };
                let text = match t {
                    _ if t.ends_with("ParenBoth") => "(%1)",
                    _ if t.ends_with("ParenR") => "%1)",
                    _ if t.ends_with("Plain") => "%1",
                    _ => "%1.",
                };
                (format, text.to_owned())
            }
            _ => return None,
        };
        let font = (props.iter())
            .find_map(|p| kid(p, "buFont"))
            .and_then(|f| f.attr("typeface"))
            .filter(|f| format == "bullet" && !f.is_empty() && !f.starts_with('+'))
            .map(esc)
            .map_or_else(String::new, |f| {
                format!(
                    "<w:rPr><w:rFonts w:ascii=\"{f}\" w:hAnsi=\"{f}\" w:hint=\"default\"/></w:rPr>"
                )
            });
        let start = num(Some(kind), "startAt").unwrap_or(1).clamp(1, 32_767);
        let level = format!(
            "<w:multiLevelType w:val=\"singleLevel\"/><w:lvl w:ilvl=\"0\"><w:start w:val=\"{start}\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/>{font}</w:lvl>",
            esc(&text)
        );
        let at = self.lists.iter().position(|l| *l == level);
        Some(at.unwrap_or_else(|| {
            self.lists.push(level);
            self.lists.len() - 1
        }))
    }

    /// §21.1.2.2.6 `a:p` as §17.3.1.22 `w:p`; `styles` are the list styles that count for it.
    fn paragraph(
        &mut self,
        p: &XmlElement,
        styles: &[&XmlElement],
        font: Option<&XmlElement>,
    ) -> String {
        let own = kid(p, "pPr");
        let lvl = usize::try_from(num(own, "lvl").unwrap_or(0))
            .unwrap_or(0)
            .min(LEVELS - 1);
        let of_level = format!("lvl{}pPr", lvl + 1);
        let props: Vec<&XmlElement> = (own.into_iter())
            .chain(styles.iter().filter_map(|s| kid(s, &of_level)))
            .chain(styles.iter().filter_map(|s| kid(s, "defPPr")))
            .collect();
        let attr = |a: &str| props.iter().find_map(|p| p.attr(a));
        let runs: Vec<&XmlElement> = (p.elements())
            .filter(|r| matches!(r.local(), "r" | "fld" | "br"))
            .collect();
        let mut out = String::from("<w:p><w:pPr>");
        let empty = runs.is_empty();
        if let Some(n) = self.list(&props).filter(|_| !empty) {
            let _ = write!(
                out,
                "<w:numPr><w:ilvl w:val=\"0\"/><w:numId w:val=\"{}\"/></w:numPr>",
                n + 1
            );
        }
        if on(attr("rtl")) {
            out.push_str("<w:bidi/>");
        }
        let size = |r: Option<&XmlElement>| {
            num(r, "sz")
                .or_else(|| props.iter().find_map(|p| num(kid(p, "defRPr"), "sz")))
                .unwrap_or(PLAIN_SIZE)
        };
        let high = runs
            .iter()
            .map(|r| size(kid(r, "rPr")))
            .max()
            .unwrap_or(PLAIN_SIZE);
        // §21.1.2.2.10 spcBef, §21.1.2.2.9 spcAft: points, or parts of the text's size.
        let space = |n: &str| {
            let s = props.iter().find_map(|p| kid(p, n))?;
            let points = num(kid(s, "spcPts"), "val").map(|v| v / 5);
            points.or_else(|| num(kid(s, "spcPct"), "val").map(|v| high * v / 100_000 * 12 / 50))
        };
        let line = props.iter().find_map(|p| kid(p, "lnSpc")).and_then(|s| {
            let exact = num(kid(s, "spcPts"), "val").map(|v| (v / 5, "exact"));
            exact.or_else(|| num(kid(s, "spcPct"), "val").map(|v| (v * 240 / 100_000, "auto")))
        });
        let (line, rule) = line.unwrap_or((240, "auto"));
        let _ = write!(
            out,
            "<w:spacing w:before=\"{}\" w:after=\"{}\" w:line=\"{}\" w:lineRule=\"{rule}\"/>",
            space("spcBef").unwrap_or(0).clamp(0, 31_680),
            space("spcAft").unwrap_or(0).clamp(0, 31_680),
            line.clamp(20, 31_680)
        );
        let twips = |a: &str| attr(a).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0) / 635;
        let (left, first) = (twips("marL"), twips("indent"));
        if (left, first) != (0, 0) {
            let first = if first < 0 {
                format!("w:hanging=\"{}\"", -first)
            } else {
                format!("w:firstLine=\"{first}\"")
            };
            let _ = write!(out, "<w:ind w:left=\"{left}\" {first}/>");
        }
        let jc = match attr("algn") {
            Some("ctr") => "center",
            Some("r") => "right",
            Some("just" | "justLow") => "both",
            Some("dist" | "thaiDist") => "distribute",
            _ => "left",
        };
        let _ = write!(out, "<w:jc w:val=\"{jc}\"/>");
        let below: Vec<&XmlElement> = props.iter().filter_map(|p| kid(p, "defRPr")).collect();
        let of = |r: Option<&XmlElement>| -> Vec<&XmlElement> {
            r.into_iter().chain(below.iter().copied()).collect()
        };
        let mark = self.run(&of(kid(p, "endParaRPr")), font);
        let _ = write!(out, "<w:rPr>{mark}</w:rPr></w:pPr>");
        for r in p.elements() {
            let props = self.run(&of(kid(r, "rPr")), font);
            match r.local() {
                "r" | "fld" => {
                    let text = kid(r, "t").map(XmlElement::text).unwrap_or_default();
                    let _ = write!(
                        out,
                        "<w:r><w:rPr>{props}</w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                        esc(&text)
                    );
                }
                "br" => {
                    let _ = write!(out, "<w:r><w:rPr>{props}</w:rPr><w:br/></w:r>");
                }
                // [MS-ODRAWXML] a14:m: an equation in the text.
                "AlternateContent" | "m" => {
                    if let Some(m) = equation(r) {
                        out.push_str(&xml_of(&m));
                    }
                }
                _ => {}
            }
        }
        out.push_str("</w:p>");
        out
    }

    fn paragraphs(&mut self, body: &XmlElement, font: Option<&XmlElement>) -> String {
        let styles: Vec<&XmlElement> = kid(body, "lstStyle").into_iter().collect();
        let paras: Vec<&XmlElement> = body.elements().filter(|c| c.local() == "p").collect();
        let mut out = String::new();
        for p in paras {
            out.push_str(&self.paragraph(p, &styles, font));
        }
        out
    }

    /// Give a shape and those in it their text as [`w_node`] takes it.
    fn shape(&mut self, el: &mut XmlElement) {
        if el.local() == "cxnSp" {
            el.name = "a:sp".into();
        }
        if el.local() == "grpSp" {
            for c in &mut el.children {
                if let XmlNode::Element(e) = c {
                    self.shape(e);
                }
            }
            return;
        }
        // §A.4.1 CT_GvmlTextShape: the text is in a `txSp`.
        let Some(body) = kid(el, "txSp").and_then(|t| kid(t, "txBody")).cloned() else {
            return;
        };
        let has_text = body.elements().any(|p| {
            p.local() == "p"
                && p.elements()
                    .any(|r| !matches!(r.local(), "pPr" | "endParaRPr"))
        });
        if has_text {
            let font = kid(el, "style").and_then(|s| kid(s, "fontRef")).cloned();
            let font = font.filter(|f| f.elements().next().is_some());
            let text = self.paragraphs(&body, font.as_ref());
            let xml = format!(
                "<w:txbxContent xmlns:w=\"{W_NS}\" xmlns:m=\"{M_NS}\">{text}</w:txbxContent>"
            );
            if let Ok(mut t) = bo_drawingml::dom::parse(xml.as_bytes(), "/text.xml") {
                t.attrs.clear();
                el.children.push(XmlNode::Element(t));
            }
        }
        let mut frame = XmlElement::new("a:txBody");
        frame.children = (body.children.into_iter())
            .filter(|c| matches!(c, XmlNode::Element(e) if e.local() == "bodyPr"))
            .collect();
        el.children.push(XmlNode::Element(frame));
    }

    /// §21.1.3.13 tbl as §17.4.37 tbl.
    fn table(&mut self, t: &XmlElement) -> String {
        let mut out =
            String::from("<w:tbl><w:tblPr><w:tblW w:w=\"0\" w:type=\"auto\"/><w:tblBorders>");
        for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
            let _ = write!(
                out,
                "<w:{side} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>"
            );
        }
        out.push_str("</w:tblBorders><w:tblLayout w:type=\"fixed\"/></w:tblPr><w:tblGrid>");
        let widths: Vec<i64> = kid(t, "tblGrid")
            .map(|g| {
                g.elements()
                    .map(|c| num(Some(c), "w").unwrap_or(0) / 635)
                    .collect()
            })
            .unwrap_or_default();
        for w in &widths {
            let _ = write!(out, "<w:gridCol w:w=\"{w}\"/>");
        }
        out.push_str("</w:tblGrid>");
        for row in t.elements().filter(|r| r.local() == "tr") {
            let h = num(Some(row), "h").unwrap_or(0) / 635;
            let _ = write!(
                out,
                "<w:tr><w:trPr><w:trHeight w:val=\"{}\"/></w:trPr>",
                h.clamp(0, 31_680)
            );
            for (i, c) in row.elements().filter(|c| c.local() == "tc").enumerate() {
                if on(c.attr("hMerge")) {
                    continue;
                }
                let span = num(Some(c), "gridSpan").unwrap_or(1).clamp(1, 63);
                let wide: i64 = widths.iter().skip(i).take(span as usize).sum();
                let _ = write!(out, "<w:tc><w:tcPr><w:tcW w:w=\"{wide}\" w:type=\"dxa\"/>");
                if span > 1 {
                    let _ = write!(out, "<w:gridSpan w:val=\"{span}\"/>");
                }
                if on(c.attr("vMerge")) {
                    out.push_str("<w:vMerge/>");
                } else if num(Some(c), "rowSpan").is_some_and(|n| n > 1) {
                    out.push_str("<w:vMerge w:val=\"restart\"/>");
                }
                let pr = kid(c, "tcPr");
                if let Some(fill) = pr
                    .and_then(|p| kid(p, "solidFill"))
                    .and_then(|f| self.hex(f))
                {
                    let _ = write!(
                        out,
                        "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"{fill}\"/>"
                    );
                }
                match pr.and_then(|p| p.attr("anchor")) {
                    Some("ctr") => out.push_str("<w:vAlign w:val=\"center\"/>"),
                    Some("b") => out.push_str("<w:vAlign w:val=\"bottom\"/>"),
                    _ => {}
                }
                out.push_str("</w:tcPr>");
                let text = kid(c, "txBody").map(|b| self.paragraphs(b, None));
                out.push_str(&text.filter(|t| !t.is_empty()).unwrap_or("<w:p/>".into()));
                out.push_str("</w:tc>");
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
        out
    }
}

/// The equation (§22.1.2.77 oMath, §22.1.2.78 oMathPara) in `el`, its text without the
/// properties only DrawingML knows.
fn equation(el: &XmlElement) -> Option<XmlElement> {
    fn plain(el: &mut XmlElement) {
        el.attrs.retain(|(k, _)| !k.starts_with("xmlns"));
        el.children
            .retain(|c| !matches!(c, XmlNode::Element(e) if e.name.starts_with("a:")));
        for c in &mut el.children {
            if let XmlNode::Element(e) = c {
                plain(e);
            }
        }
    }
    if matches!(el.name.as_str(), "m:oMath" | "m:oMathPara") {
        let mut out = el.clone();
        plain(&mut out);
        return Some(out);
    }
    el.elements()
        .filter(|c| c.local() != "Fallback")
        .find_map(equation)
}

/// Left, top, width, height of a shape in EMU (§20.1.7.6 xfrm).
fn place(el: &XmlElement) -> Option<[i64; 4]> {
    let x = crate::group::xfrm_of(el)?;
    let (off, ext) = (kid(x, "off"), kid(x, "ext"));
    let side = |v: Option<i64>| v.unwrap_or(0).clamp(0, 51_206_400);
    Some([
        num(off, "x")?,
        num(off, "y")?,
        side(num(ext, "cx")),
        side(num(ext, "cy")),
    ])
}

/// The shape `el` starts at the corner of its frame.
fn at_corner(el: &mut XmlElement) {
    for c in &mut el.children {
        let XmlNode::Element(p) = c else { continue };
        if !matches!(p.local(), "spPr" | "grpSpPr") {
            continue;
        }
        for c in &mut p.children {
            let XmlNode::Element(x) = c else { continue };
            for o in &mut x.children {
                if let XmlNode::Element(o) = o {
                    if o.name == "a:off" {
                        o.attrs = vec![("x".into(), "0".into()), ("y".into(), "0".into())];
                    }
                }
            }
        }
    }
}

/// One shape in the run of text.
struct Placed {
    /// §20.1.2.2.16 graphic.
    graphic: String,
    at: [i64; 4],
    inline: bool,
    about: String,
}

/// §17.3.3.9 drawing: in the line (§20.4.2.8 inline) no wider than `width`, or in front of the
/// text (§20.4.2.3 anchor).
fn drawing(p: &Placed, (left, top): (i64, i64), n: usize, width: i64) -> String {
    let [x, y, mut w, mut h] = p.at;
    let id = n + 1;
    let about = &p.about;
    let graphic = &p.graphic;
    if p.inline {
        if w > width && width > 0 {
            h = h * width / w;
            w = width;
        }
        return format!(
            "<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\"><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:docPr id=\"{id}\"{about}/><wp:cNvGraphicFramePr/>{graphic}</wp:inline></w:drawing></w:r>"
        );
    }
    format!(
        "<w:r><w:drawing><wp:anchor distT=\"0\" distB=\"0\" distL=\"114300\" distR=\"114300\" simplePos=\"0\" relativeHeight=\"{}\" behindDoc=\"0\" locked=\"0\" layoutInCell=\"1\" allowOverlap=\"1\"><wp:simplePos x=\"0\" y=\"0\"/><wp:positionH relativeFrom=\"column\"><wp:posOffset>{}</wp:posOffset></wp:positionH><wp:positionV relativeFrom=\"paragraph\"><wp:posOffset>{}</wp:posOffset></wp:positionV><wp:extent cx=\"{w}\" cy=\"{h}\"/><wp:wrapNone/><wp:docPr id=\"{id}\"{about}/><wp:cNvGraphicFramePr/>{graphic}</wp:anchor></w:drawing></w:r>",
        251_658_240 + 1024 * id,
        x.saturating_sub(left).clamp(-51_206_400, 51_206_400),
        y.saturating_sub(top).clamp(-51_206_400, 51_206_400),
    )
}

/// The shapes of `canvas` as a document; `width` (EMU) is that of the text they go into. `None`
/// when there are none.
#[must_use]
pub fn document_of_canvas(canvas: &Canvas, width: i64) -> Option<Document> {
    let theme =
        (canvas.theme.as_ref()).and_then(|t| bo_drawingml::theme::parse_theme(t, "theme").ok());
    let mut look = Look {
        theme: theme.as_ref(),
        lists: Vec::new(),
    };
    let mut placed: Vec<Placed> = Vec::new();
    let mut tables = String::new();
    let mut id: u32 = 1000;
    let alone = canvas.items.len() == 1;
    for item in &canvas.items {
        let mut el = item.clone();
        let Some(at) = place(&el) else { continue };
        let nv = el.elements().find(|c| c.local().starts_with("nv"));
        let nv = nv.and_then(|n| kid(n, "cNvPr"));
        let mut about = format!(
            " name=\"{}\"",
            esc(nv.and_then(|n| n.attr("name")).unwrap_or(""))
        );
        if let Some(d) = nv.and_then(|n| n.attr("descr")).filter(|d| !d.is_empty()) {
            let _ = write!(about, " descr=\"{}\"", esc(d));
        }
        let mut blip = |id: &str| Some(id.to_owned());
        let (graphic, inline) = if el.local() == "graphicFrame" {
            let Some(g) = kid(&el, "graphic") else {
                continue;
            };
            if let Some(t) = kid(g, "graphicData").and_then(|d| kid(d, "tbl")) {
                tables.push_str(&look.table(t));
                continue;
            }
            (xml_of(g), true)
        } else {
            look.shape(&mut el);
            at_corner(&mut el);
            let shape = w_node(&el, &mut id, &mut blip);
            let (uri, shape) = match el.local() {
                "pic" => (PIC_NS, shape),
                "grpSp" => {
                    // A group that stands alone is a `wgp`; it has no name of its own.
                    let from = shape.find("<wpg:cNvGrpSpPr/>")?;
                    let inner = shape[from..].strip_suffix("</wpg:grpSp>")?;
                    (WPG_NS, format!("<wpg:wgp>{inner}</wpg:wgp>"))
                }
                _ => (WPS_NS, shape),
            };
            (
                format!(
                    "<a:graphic><a:graphicData uri=\"{uri}\">{shape}</a:graphicData></a:graphic>"
                ),
                alone && el.local() == "pic",
            )
        };
        placed.push(Placed {
            graphic,
            at,
            inline,
            about,
        });
    }
    if placed.is_empty() && tables.is_empty() {
        return None;
    }
    let corner = (
        placed.iter().map(|p| p.at[0]).min().unwrap_or(0),
        placed.iter().map(|p| p.at[1]).min().unwrap_or(0),
    );
    let mut body = tables;
    body.push_str("<w:p>");
    for (n, p) in placed.iter().enumerate() {
        body.push_str(&drawing(p, corner, n, width));
    }
    body.push_str("</w:p>");
    package(canvas, &body, &look.lists)
}

/// The document with `body`, the parts of `canvas` and the lists.
fn package(canvas: &Canvas, body: &str, lists: &[String]) -> Option<Document> {
    let home = |n: &str| n.replacen("/clipboard/", "/word/", 1);
    let mut pkg = Package::new();
    let types = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"{CT_NS}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>"
    );
    pkg.put_part(bo_opc::CONTENT_TYPES, types.into_bytes());
    pkg.set_relationships(
        "/",
        &[Relationship {
            id: "rId1".into(),
            rel_type: format!("{R_NS}/officeDocument"),
            target: "word/document.xml".into(),
            mode: TargetMode::Internal,
        }],
    );
    let absolute = |rels: &[Relationship]| -> Vec<Relationship> {
        let one = |r: &Relationship| {
            let mut r = r.clone();
            if r.mode == TargetMode::Internal {
                r.target = home(&r.target);
            }
            r
        };
        rels.iter().map(one).collect()
    };
    let mut rels = absolute(&canvas.rels);
    for (name, f) in &canvas.files {
        let name = home(name);
        pkg.add_part(&name, &f.content_type, f.data.clone()).ok()?;
        if !f.rels.is_empty() {
            pkg.set_relationships(&name, &absolute(&f.rels));
        }
    }
    if !lists.is_empty() {
        let mut xml = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:numbering xmlns:w=\"{W_NS}\">"
        );
        for (n, l) in lists.iter().enumerate() {
            let _ = write!(
                xml,
                "<w:abstractNum w:abstractNumId=\"{n}\">{l}</w:abstractNum>"
            );
        }
        for n in 0..lists.len() {
            let _ = write!(
                xml,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{n}\"/></w:num>",
                n + 1
            );
        }
        xml.push_str("</w:numbering>");
        let ct = "application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml";
        pkg.add_part("/word/numbering.xml", ct, xml.into_bytes())
            .ok()?;
        rels.push(Relationship {
            id: "rIdLists".into(),
            rel_type: format!("{R_NS}/numbering"),
            target: "numbering.xml".into(),
            mode: TargetMode::Internal,
        });
    }
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<w:document xmlns:w=\"{W_NS}\" xmlns:wp=\"{WP_NS}\" xmlns:a=\"{A_NS}\" xmlns:r=\"{R_NS}\" xmlns:m=\"{M_NS}\" xmlns:wps=\"{WPS_NS}\" xmlns:wpg=\"{WPG_NS}\"><w:body>{body}<w:sectPr/></w:body></w:document>"
    );
    pkg.add_part("/word/document.xml", crate::CT_DOCUMENT, xml.into_bytes())
        .ok()?;
    pkg.set_relationships("/word/document.xml", &rels);
    crate::read_docx(&pkg.write().ok()?).ok()
}
