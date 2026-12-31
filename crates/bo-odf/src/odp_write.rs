//! `.odp` slides with their drawing (ODF 1.3 Part 3), the inverse of
//! [`crate::read_odp_deck`]: the page size (§16.5 `style:page-layout`), each slide a
//! `draw:page` (§10.1.4) with its background (§16.12 drawing-page style), shapes in z-order
//! (§10.4.2 `draw:frame` with a §10.4.3 `draw:text-box` or a §10.4.4 `draw:image`, §10.6.1
//! `draw:custom-shape`, §10.3.3 `draw:line`), positions (§19.573 `svg:x`, §19.575 `svg:y`,
//! §19.229 `draw:transform` for a rotated shape), graphic styles (§20.97 `draw:fill`,
//! §20.106 `draw:fill-color`, §20.153 `draw:stroke`, §20.395 `svg:stroke-color`, §20.396
//! `svg:stroke-width`, §20.168 `draw:textarea-vertical-align`), paragraphs and lists with
//! their alignment (§20.216 `fo:text-align`) and runs (§20.190 `fo:font-weight`, §20.188
//! `fo:font-style`, §20.183 `fo:font-size`, §20.180 `fo:color`, §20.389
//! `style:text-underline-style`, §20.322 `style:font-name`), and the speaker notes
//! (§16.33 `presentation:notes`). Tables are a `table:table` in a `draw:frame` (§9.1.2) with
//! column, row and cell styles (§17.16 `style:table-column-properties`, §17.17
//! `style:table-row-properties`, §17.18 `style:table-cell-properties`).

use crate::dom::escape;
use crate::odp_shapes::{
    number_format, OdpAutofit, OdpCell, OdpComment, OdpDash, OdpDeck, OdpField, OdpFillPicture,
    OdpGradient, OdpHatch, OdpMarker, OdpMaster, OdpParagraph, OdpRun, OdpShape, OdpSlide,
    OdpSpacing, OdpTable, Paint,
};
use crate::ods::write_text;
use crate::package::{link_from_package, meta_xml, OdfPackage};
use crate::units::fmt_num;
use crate::{Result, MIME_ODP};
use std::collections::HashMap;
use std::fmt::Write as _;

const NS_PRESENTATION: &str = r#"xmlns:script="urn:oasis:names:tc:opendocument:xmlns:script:1.0" xmlns:presentation="urn:oasis:names:tc:opendocument:xmlns:presentation:1.0" xmlns:smil="urn:oasis:names:tc:opendocument:xmlns:smil-compatible:1.0" xmlns:anim="urn:oasis:names:tc:opendocument:xmlns:animation:1.0" xmlns:officeooo="http://openoffice.org/2009/office""#;

/// An ODF length in points of `emu` (1 pt = 12 700 EMU).
pub(crate) fn pt(emu: i64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let v = emu as f64 / 12_700.0;
    format!("{}pt", fmt_num(v, 3))
}

/// Automatic styles in first-use order, shared by identical property sets.
#[derive(Default)]
struct Styles {
    /// (family, properties XML) → name.
    names: HashMap<(&'static str, String), String>,
    xml: String,
    counts: HashMap<&'static str, usize>,
    /// Font family → font-face name.
    fonts: Vec<String>,
    /// Slide and shape whose paragraphs get ids: an effect plays on some of them.
    paragraph_ids: Option<(usize, usize)>,
    /// Named gradients of `office:styles` (§16.40), in first-use order.
    gradients: Vec<OdpGradient>,
    /// Named hatches of `office:styles` (§16.39), without their background, in first-use
    /// order.
    hatches: Vec<OdpHatch>,
    /// Named dashes (§16.38), in first-use order.
    dashes: Vec<OdpDash>,
    /// Named markers (§16.37) by shape and length / width in percent.
    markers: Vec<(String, i64)>,
    /// Pictures of fills (§16.42 `draw:fill-image`) by their path, in first-use order.
    images: Vec<String>,
    /// Automatic list styles (`L1`, …), in first-use order.
    lists: Vec<ListKind>,
    /// How many of them `styles.xml` has.
    lists_out: usize,
}

/// What a list marks its items with.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Mark {
    None,
    Bullet(BulletLook),
    /// Scheme and first number.
    Number(String, i32),
}

/// Character, font, colour and size in percent of a bullet; `None`: as the text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct BulletLook {
    char: Option<String>,
    font: Option<String>,
    color: Option<String>,
    size: Option<i32>,
}

/// An automatic list style: every level has the same mark and, when given, the same margin of
/// the text and label width.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListKind {
    mark: Mark,
    indents: Option<(i64, i64)>,
}

/// The `svg:d` of a marker in a `100 × h` view box, tip at the top centre (§16.37: the
/// top of the marker points away from the line).
fn marker_path(kind: &str, h: i64) -> String {
    let (m, q) = (h / 2, h / 4);
    match kind {
        "stealth" => format!("M 50 0 L 100 {h} L 50 {} L 0 {h} Z", h * 3 / 5),
        "arrow" => format!("M 50 0 L 100 {h} L 80 {h} L 50 {q} L 20 {h} L 0 {h} Z"),
        "diamond" => format!("M 50 0 L 100 {m} L 50 {h} L 0 {m} Z"),
        "oval" => {
            // Four quarter arcs as cubic Béziers (k = 0.5523).
            let k = h * 5523 / 20000;
            format!(
                "M 50 0 C 78 0 100 {} 100 {m} C 100 {} 78 {h} 50 {h} C 22 {h} 0 {} 0 {m} C 0 {} 22 0 50 0 Z",
                m - k,
                m + k,
                m + k,
                m - k
            )
        }
        _ => format!("M 50 0 L 100 {h} L 0 {h} Z"),
    }
}

impl Styles {
    /// The automatic styles so far, for `styles.xml`: the master pages do not see those of
    /// `content.xml`, which goes on with names of its own.
    fn take_automatic(&mut self) -> String {
        let out = std::mem::take(&mut self.xml) + &self.lists_xml();
        self.names.clear();
        self.lists_out = self.lists.len();
        out
    }

    /// `office:font-face-decls` (§3.14).
    fn fonts_xml(&self) -> String {
        let mut fonts = String::new();
        for (i, f) in self.fonts.iter().enumerate() {
            let _ = write!(
                fonts,
                r#"<style:font-face style:name="F{}" svg:font-family="{}"/>"#,
                i + 1,
                escape(&format!("'{f}'"))
            );
        }
        format!("<office:font-face-decls>{fonts}</office:font-face-decls>")
    }

    fn get(&mut self, family: &'static str, prefix: &str, props: String) -> String {
        if let Some(n) = self.names.get(&(family, props.clone())) {
            return n.clone();
        }
        let c = self.counts.entry(family).or_insert(0);
        *c += 1;
        let name = format!("{prefix}{c}");
        let _ = write!(
            self.xml,
            r#"<style:style style:name="{name}" style:family="{family}">{props}</style:style>"#
        );
        self.names.insert((family, props), name.clone());
        name
    }

    fn font(&mut self, family: &str) -> String {
        let i = self
            .fonts
            .iter()
            .position(|f| f == family)
            .unwrap_or_else(|| {
                self.fonts.push(family.to_owned());
                self.fonts.len() - 1
            });
        format!("F{}", i + 1)
    }

    /// The name of a gradient (`Gradient_N`), registered on first use.
    fn gradient(&mut self, g: &OdpGradient) -> String {
        let i = self
            .gradients
            .iter()
            .position(|x| x == g)
            .unwrap_or_else(|| {
                self.gradients.push(g.clone());
                self.gradients.len() - 1
            });
        format!("Gradient_{}", i + 1)
    }

    /// The `office:styles` gradients (§16.40 `draw:gradient`: §20.150 style, §20.98 angle,
    /// §20.152 start / §20.94 end colour, §20.86 / §20.87 centre).
    fn gradients_xml(&self) -> String {
        let mut out = String::new();
        for (i, g) in self.gradients.iter().enumerate() {
            let style = match g.style.as_str() {
                s @ ("axial" | "radial" | "ellipsoid" | "square" | "rectangular") => s,
                _ => "linear",
            };
            let _ = write!(
                out,
                r##"<draw:gradient draw:name="Gradient_{}" draw:style="{style}" draw:cx="{}%" draw:cy="{}%" draw:start-color="#{}" draw:end-color="#{}" draw:start-intensity="100%" draw:end-intensity="100%" draw:angle="{}deg" draw:border="0%"/>"##,
                i + 1,
                g.center.0.min(100),
                g.center.1.min(100),
                g.start,
                g.end,
                fmt_num(f64::from(g.angle.rem_euclid(3600)) / 10.0, 1)
            );
        }
        out
    }

    /// The name of a hatch (`Hatch_N`), registered on first use.
    fn hatch(&mut self, h: &OdpHatch) -> String {
        let key = OdpHatch {
            background: None,
            ..h.clone()
        };
        let i = self
            .hatches
            .iter()
            .position(|x| *x == key)
            .unwrap_or_else(|| {
                self.hatches.push(key);
                self.hatches.len() - 1
            });
        format!("Hatch_{}", i + 1)
    }

    /// The `office:styles` hatches (§16.39 `draw:hatch`: §20.151 style, §20.85 colour,
    /// §20.93 distance, §20.146 rotation).
    fn hatches_xml(&self) -> String {
        let mut out = String::new();
        for (i, h) in self.hatches.iter().enumerate() {
            let style = match h.style.as_str() {
                s @ ("double" | "triple") => s,
                _ => "single",
            };
            let _ = write!(
                out,
                r##"<draw:hatch draw:name="Hatch_{}" draw:style="{style}" draw:color="#{}" draw:distance="{}" draw:rotation="{}"/>"##,
                i + 1,
                h.color,
                pt(h.distance.max(0)),
                h.rotation.rem_euclid(3600)
            );
        }
        out
    }

    /// The name of a dash (`Dash_N`), registered on first use.
    fn dash(&mut self, d: &OdpDash) -> String {
        let i = self.dashes.iter().position(|x| x == d).unwrap_or_else(|| {
            self.dashes.push(d.clone());
            self.dashes.len() - 1
        });
        format!("Dash_{}", i + 1)
    }

    /// The name of a marker (`BO_<kind>_<length per 100 width>`), registered on first use.
    fn marker(&mut self, m: &OdpMarker) -> String {
        let kind = match m.kind.as_str() {
            k @ ("stealth" | "arrow" | "diamond" | "oval") => k,
            _ => "triangle",
        };
        let h = (m.length.max(1) * 100 / m.width.max(1)).clamp(10, 1000);
        let key = (kind.to_owned(), h);
        if !self.markers.contains(&key) {
            self.markers.push(key);
        }
        format!("BO_{kind}_{h}")
    }

    /// The `office:styles` dashes (§16.38) and markers (§16.37).
    fn lines_xml(&self) -> String {
        let mut out = String::new();
        for (i, d) in self.dashes.iter().enumerate() {
            let _ = write!(
                out,
                r#"<draw:stroke-dash draw:name="Dash_{}" draw:style="{}" draw:dots1="{}" draw:dots1-length="{}%""#,
                i + 1,
                if d.style == "round" { "round" } else { "rect" },
                d.dots1.max(1),
                d.dots1_length
            );
            if d.dots2 > 0 {
                let _ = write!(
                    out,
                    r#" draw:dots2="{}" draw:dots2-length="{}%""#,
                    d.dots2, d.dots2_length
                );
            }
            let _ = write!(out, r#" draw:distance="{}%"/>"#, d.distance);
        }
        for (kind, h) in &self.markers {
            let _ = write!(
                out,
                r#"<draw:marker draw:name="BO_{kind}_{h}" svg:viewBox="0 0 100 {h}" svg:d="{}"/>"#,
                marker_path(kind, *h)
            );
        }
        out
    }

    /// `draw:fill="bitmap"` with the picture, registered on first use.
    fn picture_fill(&mut self, pics: &mut Pictures, p: &OdpFillPicture) -> String {
        let ((data, ext), tile) = p;
        let path = pics.add(data, ext);
        let i = self
            .images
            .iter()
            .position(|x| *x == path)
            .unwrap_or_else(|| {
                self.images.push(path);
                self.images.len() - 1
            });
        // §20.355 style:repeat.
        let repeat = if *tile { "repeat" } else { "stretch" };
        format!(
            r#" draw:fill="bitmap" draw:fill-image-name="Picture_{}" style:repeat="{repeat}""#,
            i + 1
        )
    }

    /// The `office:styles` pictures of fills.
    fn images_xml(&self) -> String {
        let mut out = String::new();
        for (i, path) in self.images.iter().enumerate() {
            let _ = write!(
                out,
                r#"<draw:fill-image draw:name="Picture_{}" xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#,
                i + 1,
                escape(path)
            );
        }
        out
    }

    fn graphic(&mut self, s: &OdpShape, pics: &mut Pictures) -> String {
        let mut g = String::new();
        if let Some(p) = &s.fill_picture {
            g.push_str(&self.picture_fill(pics, p));
        }
        if let Some(o) = s.fill_opacity {
            // §20.110 draw:opacity.
            let _ = write!(
                g,
                r#" draw:opacity="{}%""#,
                fmt_num(f64::from(o.clamp(0, 100_000)) / 1000.0, 3)
            );
        }
        if let Some(h) = &s.hatch {
            let name = self.hatch(h);
            let _ = write!(g, r#" draw:fill="hatch" draw:fill-hatch-name="{name}""#);
            match &h.background {
                Some(c) => {
                    let _ = write!(
                        g,
                        r##" draw:fill-hatch-solid="true" draw:fill-color="#{c}""##
                    );
                }
                None => g.push_str(r#" draw:fill-hatch-solid="false""#),
            }
        }
        if let Some(gr) = s.gradient.as_ref().filter(|_| s.hatch.is_none()) {
            let name = self.gradient(gr);
            let _ = write!(
                g,
                r#" draw:fill="gradient" draw:fill-gradient-name="{name}""#
            );
        }
        match &s.fill {
            _ if s.gradient.is_some() || s.hatch.is_some() || s.fill_picture.is_some() => {}
            Paint::Inherit => {}
            Paint::None => g.push_str(r#" draw:fill="none""#),
            Paint::Solid(c) => {
                let _ = write!(g, r##" draw:fill="solid" draw:fill-color="#{c}""##);
            }
        }
        match &s.stroke {
            Paint::Inherit => {}
            Paint::None => g.push_str(r#" draw:stroke="none""#),
            Paint::Solid(c) => {
                if let Some(d) = &s.dash {
                    let name = self.dash(d);
                    let _ = write!(
                        g,
                        r##" draw:stroke="dash" draw:stroke-dash="{name}" svg:stroke-color="#{c}""##
                    );
                } else {
                    let _ = write!(g, r##" draw:stroke="solid" svg:stroke-color="#{c}""##);
                }
                for (attr, m) in [("start", &s.marker_start), ("end", &s.marker_end)] {
                    if let Some(m) = m {
                        let name = self.marker(m);
                        let _ = write!(
                            g,
                            r#" draw:marker-{attr}="{name}" draw:marker-{attr}-width="{}" draw:marker-{attr}-center="false""#,
                            pt(m.width.max(1))
                        );
                    }
                }
            }
        }
        if let Some(sh) = &s.shadow {
            // §20.136–§20.139 shadow, offset, colour and opacity.
            let _ = write!(
                g,
                r##" draw:shadow="visible" draw:shadow-offset-x="{}" draw:shadow-offset-y="{}" draw:shadow-color="#{}" draw:shadow-opacity="{}%""##,
                pt(sh.dx),
                pt(sh.dy),
                sh.color,
                sh.opacity.min(100)
            );
        }
        if let Some(w) = s
            .stroke_width
            .filter(|_| matches!(s.stroke, Paint::Solid(_)))
        {
            let _ = write!(g, r#" svg:stroke-width="{}""#, pt(w));
        }
        if let Some([l, t, r, b]) = s.insets {
            // §20.217 fo:padding.
            let _ = write!(
                g,
                r#" fo:padding-left="{}" fo:padding-top="{}" fo:padding-right="{}" fo:padding-bottom="{}""#,
                pt(l),
                pt(t),
                pt(r),
                pt(b)
            );
        }
        if s.no_wrap {
            // §20.230 fo:wrap-option.
            g.push_str(r#" fo:wrap-option="no-wrap""#);
        }
        if let Some((data, _)) = &s.image {
            g.push_str(&crate::picture::clip(s.crop, data).unwrap_or_default());
        }
        if let Some(a) = &s.anchor {
            let v = match a.as_str() {
                "ctr" => "middle",
                "b" => "bottom",
                _ => "top",
            };
            let _ = write!(g, r#" draw:textarea-vertical-align="{v}""#);
        }
        if let Some(fit) = s.autofit {
            // §20.98 draw:auto-grow-height, §20.360 style:shrink-to-fit.
            let grow = fit == OdpAutofit::Grow;
            let shrink = matches!(fit, OdpAutofit::Shrink { .. });
            let _ = write!(
                g,
                r#" draw:auto-grow-height="{grow}" style:shrink-to-fit="{shrink}""#
            );
            if let OdpAutofit::Shrink {
                font_scale,
                line_reduction,
            } = fit
            {
                for (name, v) in [
                    ("font-scale", font_scale),
                    ("line-space-reduction", line_reduction),
                ] {
                    if let Some(v) = v {
                        let _ = write!(g, r#" bo:{name}="{v}""#);
                    }
                }
            }
        } else if !s.paragraphs.is_empty() {
            // Applications grow a shape that says nothing; on its own, this reads as unsaid.
            g.push_str(r#" draw:auto-grow-height="false""#);
        }
        let props = match s.columns {
            // §17.12 style:columns.
            Some((n, gap)) => format!(
                r#"<style:graphic-properties{g}><style:columns fo:column-count="{n}" fo:column-gap="{}"/></style:graphic-properties>"#,
                pt(gap)
            ),
            None => format!("<style:graphic-properties{g}/>"),
        };
        self.get("graphic", "gr", props)
    }

    /// A cell style (§17.18): background, borders, padding and vertical alignment.
    fn cell(&mut self, c: &OdpCell) -> String {
        let mut p = String::new();
        match &c.fill {
            Paint::Solid(col) => {
                let _ = write!(p, r##" fo:background-color="#{col}""##);
            }
            Paint::None => p.push_str(r#" fo:background-color="transparent""#),
            Paint::Inherit => {}
        }
        for (side, b) in ["left", "right", "top", "bottom"].iter().zip(&c.borders) {
            match b {
                Some((col, w)) => {
                    let _ = write!(p, r#" fo:border-{side}="{} solid #{col}""#, pt(*w));
                }
                None => {
                    let _ = write!(p, r#" fo:border-{side}="none""#);
                }
            }
        }
        for (side, v) in ["left", "right", "top", "bottom"].iter().zip(&c.padding) {
            if let Some(v) = v {
                let _ = write!(p, r#" fo:padding-{side}="{}""#, pt(*v));
            }
        }
        if let Some(a) = &c.anchor {
            let v = match a.as_str() {
                "ctr" => "middle",
                "b" => "bottom",
                _ => "top",
            };
            let _ = write!(p, r#" style:vertical-align="{v}""#);
        }
        self.get(
            "table-cell",
            "ce",
            format!("<style:table-cell-properties{p}/>"),
        )
    }

    /// A paragraph style: alignment, margin and first-line indent (§20.207, §20.225), height of
    /// the lines (§20.204 fo:line-height) and the space around it (§20.209 fo:margin-top).
    fn paragraph(&mut self, q: &OdpParagraph, indents: Option<(i64, i64)>) -> Option<String> {
        let align = q.align.as_deref();
        let mut p = String::new();
        for (name, gap) in [
            ("line-height", q.line_spacing),
            ("margin-top", q.space_before),
            ("margin-bottom", q.space_after),
        ] {
            let gap = match gap {
                None => continue,
                Some(OdpSpacing::Percent(v)) => fmt_num(f64::from(v) / 1000.0, 3) + "%",
                Some(OdpSpacing::Points(v)) => fmt_num(f64::from(v) / 100.0, 2) + "pt",
            };
            let _ = write!(p, r#" fo:{name}="{gap}""#);
        }
        if let Some((margin, first)) = indents {
            let _ = write!(
                p,
                r#" fo:margin-left="{}" fo:text-indent="{}""#,
                pt(margin),
                pt(first)
            );
        }
        if let Some(align) = align {
            let a = match align {
                "ctr" => "center",
                "r" => "end",
                "just" => "justify",
                _ => "start",
            };
            let _ = write!(p, r#" fo:text-align="{a}""#);
        }
        (!p.is_empty()).then(|| {
            self.get(
                "paragraph",
                "P",
                format!("<style:paragraph-properties{p}/>"),
            )
        })
    }

    /// The name of a list style, registered on first use.
    fn list(&mut self, kind: ListKind) -> String {
        let i = self
            .lists
            .iter()
            .skip(self.lists_out)
            .position(|k| *k == kind)
            .map_or_else(
                || {
                    self.lists.push(kind);
                    self.lists.len() - 1
                },
                |i| i + self.lists_out,
            );
        format!("L{}", i + 1)
    }

    /// The automatic list styles (§16.32 `text:list-style`): bullets (§16.33
    /// `text:list-level-style-bullet`) or numbers (§16.34 `text:list-level-style-number`).
    fn lists_xml(&self) -> String {
        let mut out = String::new();
        for (i, k) in self.lists.iter().enumerate().skip(self.lists_out) {
            let _ = write!(out, r#"<text:list-style style:name="L{}">"#, i + 1);
            for l in 1..=10i64 {
                // §20.435 text:space-before, §20.433 text:min-label-width.
                let (margin, label) = k.indents.unwrap_or((288_000 * (l - 1) + 216_000, 216_000));
                let indent = format!(
                    r#"<style:list-level-properties text:space-before="{}" text:min-label-width="{}"{}/>"#,
                    pt(margin - label),
                    pt(label),
                    // The deck does not say where the text is.
                    if k.indents.is_some() {
                        ""
                    } else {
                        r#" bo:default-indents="true""#
                    }
                );
                let _ = match &k.mark {
                    Mark::Bullet(b) => {
                        // §19.766 text:bullet-relative-size, §17.7 style:text-properties.
                        let size = b.size.map_or_else(String::new, |v| {
                            format!(r#" text:bullet-relative-size="{v}%""#)
                        });
                        let mut look = String::new();
                        if let Some(f) = &b.font {
                            let _ = write!(look, r#" fo:font-family="{}""#, escape(f));
                        }
                        if let Some(c) = &b.color {
                            let _ = write!(look, r##" fo:color="#{c}""##);
                        }
                        if !look.is_empty() {
                            look = format!("<style:text-properties{look}/>");
                        }
                        write!(
                            out,
                            r#"<text:list-level-style-bullet text:level="{l}" text:bullet-char="{}"{size}>{indent}{look}</text:list-level-style-bullet>"#,
                            escape(b.char.as_deref().unwrap_or("•"))
                        )
                    }
                    // §19.504: an empty format shows no number.
                    Mark::None => write!(
                        out,
                        r#"<text:list-level-style-number text:level="{l}" style:num-format="">{indent}</text:list-level-style-number>"#
                    ),
                    Mark::Number(scheme, start) => {
                        let (prefix, format, suffix) = number_format(scheme);
                        write!(
                            out,
                            r#"<text:list-level-style-number text:level="{l}" style:num-prefix="{prefix}" style:num-suffix="{suffix}" style:num-format="{format}" text:start-value="{start}" bo:num-scheme="{}">{indent}</text:list-level-style-number>"#,
                            escape(scheme)
                        )
                    }
                };
            }
            out.push_str("</text:list-style>");
        }
        out
    }

    fn text(&mut self, r: &OdpRun) -> Option<String> {
        let mut t = String::new();
        if r.bold {
            t.push_str(r#" fo:font-weight="bold""#);
        }
        if r.italic {
            t.push_str(r#" fo:font-style="italic""#);
        }
        if r.underline {
            t.push_str(r#" style:text-underline-style="solid" style:text-underline-width="auto" style:text-underline-color="font-color""#);
        }
        if let Some(s) = &r.strike {
            // §20.367 style:text-line-through-style, §20.369 style:text-line-through-type.
            let kind = if s == "double" { "double" } else { "single" };
            let _ = write!(
                t,
                r#" style:text-line-through-style="solid" style:text-line-through-type="{kind}""#
            );
        }
        match r.caps.as_deref() {
            Some("small") => t.push_str(r#" fo:font-variant="small-caps""#),
            Some(_) => t.push_str(r#" fo:text-transform="uppercase""#),
            None => {}
        }
        if r.spacing != 0 {
            let _ = write!(
                t,
                r#" fo:letter-spacing="{}pt""#,
                fmt_num(f64::from(r.spacing) / 100.0, 2)
            );
        }
        if let Some(c) = &r.highlight {
            let _ = write!(t, r##" fo:background-color="#{c}""##);
        }
        if r.position != 0 {
            // §20.384 style:text-position: how far, then the size of the characters.
            let _ = write!(t, r#" style:text-position="{}% 66%""#, r.position);
        }
        if let Some(sz) = r.size {
            // Hundredths of a point; the reader keeps whole twips (1/20 pt).
            let _ = write!(
                t,
                r#" fo:font-size="{}pt""#,
                fmt_num(f64::from(sz) / 100.0, 2)
            );
        }
        if let Some(c) = &r.color {
            let _ = write!(t, r##" fo:color="#{c}""##);
        }
        if let Some(f) = &r.font {
            let name = self.font(f);
            let _ = write!(t, r#" style:font-name="{name}""#);
        }
        (!t.is_empty()).then(|| self.get("text", "T", format!("<style:text-properties{t}/>")))
    }
}

/// The runs of a paragraph: `text:span` for formatted runs, `text:line-break` for U+2028,
/// `text:a` (§6.1.8) in the span of each run of a hyperlink ([`crate::ods::write_links`]).
fn write_runs(out: &mut String, styles: &mut Styles, runs: &[OdpRun]) {
    for r in runs {
        let style = styles.text(r);
        let math = r
            .omml
            .as_deref()
            .map(|m| format!(r#" bo:omml="{}""#, escape(m)))
            .unwrap_or_default();
        let spanned = style.is_some() || !math.is_empty();
        if spanned {
            let style = style
                .map(|s| format!(r#" text:style-name="{s}""#))
                .unwrap_or_default();
            let _ = write!(out, "<text:span{style}{math}>");
        }
        let mut inner = String::new();
        // §7.3.4 text:page-number.
        let number = r.field == Some(OdpField::PageNumber);
        if number {
            inner.push_str("<text:page-number>");
        }
        for (i, part) in r.text.split('\u{2028}').enumerate() {
            if i > 0 {
                inner.push_str("<text:line-break/>");
            }
            write_text(&mut inner, part);
        }
        if number {
            inner.push_str("</text:page-number>");
        }
        if let Some(link) = r.link.as_deref() {
            let (href, own) = (escape(&link_from_package(link)), escape(link));
            // Spaces and breaks say themselves that they are the link's.
            crate::ods::write_links(
                out,
                &inner,
                &format!(r#"xlink:type="simple" xlink:href="{href}""#),
                &format!(r#" bo:href="{own}""#),
            );
        } else {
            out.push_str(&inner);
        }
        if spanned {
            out.push_str("</text:span>");
        }
    }
}

/// Paragraphs. Consecutive list paragraphs share one `text:list` (§5.3.1), nested to their
/// level in its items (§5.3.2), so that numbers go on from one to the next; every list names
/// the bullet or number style. An indented paragraph without a mark is the header of a list of
/// its own (§5.3.3 `text:list-header`).
fn write_paragraphs(out: &mut String, styles: &mut Styles, paras: &[OdpParagraph]) {
    // The list of every level open.
    let mut open: Vec<ListKind> = Vec::new();
    for (n, p) in paras.iter().enumerate() {
        // §19.920 xml:id (with the older §19.815 text:id): an effect plays on this paragraph.
        let id = styles.paragraph_ids.map_or_else(String::new, |(slide, z)| {
            let id = crate::odp_anim::paragraph_id(slide, z, n);
            format!(r#" xml:id="{id}" text:id="{id}""#)
        });
        let indents = (p.margin_left.is_some() || p.indent.is_some())
            .then(|| (p.margin_left.unwrap_or(0), p.indent.unwrap_or(0)));
        let mark = if p.numbered {
            let scheme = p.number_scheme.as_deref().unwrap_or("arabicPeriod");
            Mark::Number(scheme.to_owned(), p.number_start.unwrap_or(1).max(1))
        } else {
            Mark::Bullet(BulletLook {
                char: p.bullet_char.clone(),
                font: p.bullet_font.clone(),
                color: p.bullet_color.clone(),
                size: p.bullet_size,
            })
        };
        let depth = if p.bullet || p.level > 0 {
            usize::from(p.level) + 1
        } else {
            0
        };
        // Other indents alone do not end a list: its numbers go on.
        let same = |k: &ListKind| k.mark == mark && k.indents.is_some() == indents.is_some();
        let keep = if p.bullet { depth } else { 0 };
        while open.len() > keep || (open.len() == depth && open.last().is_some_and(|l| !same(l))) {
            out.push_str("</text:list-item></text:list>");
            open.pop();
        }
        // What the paragraph's own style adds to the indents of the list level.
        let mut own = indents;
        if p.bullet {
            if open.len() == depth {
                out.push_str("</text:list-item><text:list-item>");
            }
            while open.len() < depth {
                let kind = ListKind {
                    mark: mark.clone(),
                    indents: indents.map(|(m, i)| (m, (-i).max(0))),
                };
                let name = styles.list(kind.clone());
                let _ = write!(
                    out,
                    r#"<text:list text:style-name="{name}"><text:list-item>"#
                );
                open.push(kind);
            }
            let level = open.last().and_then(|l| l.indents);
            own = indents
                .zip(level)
                .map(|((m, i), (margin, label))| (m - margin, i + label))
                .filter(|v| *v != (0, 0));
        } else if depth > 0 {
            // The level has no space of its own when the paragraph says where it is.
            let name = styles.list(ListKind {
                mark: if indents.is_some() {
                    Mark::None
                } else {
                    Mark::Bullet(BulletLook::default())
                },
                indents: indents.map(|_| (0, 0)),
            });
            for _ in 0..depth {
                let _ = write!(
                    out,
                    r#"<text:list text:style-name="{name}"><text:list-header>"#
                );
            }
        }
        match styles.paragraph(p, own) {
            Some(s) => {
                let _ = write!(out, r#"<text:p text:style-name="{s}"{id}>"#);
            }
            None => {
                let _ = write!(out, "<text:p{id}>");
            }
        }
        write_runs(out, styles, &p.runs);
        out.push_str("</text:p>");
        if !p.bullet {
            for _ in 0..depth {
                out.push_str("</text:list-header></text:list>");
            }
        }
    }
    for _ in open {
        out.push_str("</text:list-item></text:list>");
    }
}

/// Pictures written to the package.
#[derive(Default)]
struct Pictures {
    files: Vec<(String, &'static str, Vec<u8>)>,
    formulas: usize,
    charts: usize,
}

impl Pictures {
    fn add(&mut self, data: &[u8], ext: &str) -> String {
        if let Some((path, _, _)) = self.files.iter().find(|(_, _, d)| d == data) {
            return path.clone();
        }
        let (ext, mime) = match ext {
            "png" => ("png", "image/png"),
            "gif" => ("gif", "image/gif"),
            "bmp" => ("bmp", "image/bmp"),
            "tiff" | "tif" => ("tiff", "image/tiff"),
            "emf" => ("emf", "image/x-emf"),
            "wmf" => ("wmf", "image/x-wmf"),
            _ => ("jpeg", "image/jpeg"),
        };
        let path = format!("Pictures/image{}.{ext}", self.files.len() + 1);
        self.files.push((path.clone(), mime, data.to_vec()));
        path
    }

    /// A formula as a document of its own (ODF 1.3 Part 2, §3.4 sub-documents): its folder.
    fn add_formula(&mut self, mathml: &str) -> String {
        const MIME: &str = "application/vnd.oasis.opendocument.formula";
        self.formulas += 1;
        let dir = format!("Formula {}", self.formulas);
        self.add_object(dir, MIME, mathml)
    }

    /// A chart as an object of the package (§11); its folder.
    fn add_chart(&mut self, c: &crate::OdpChart) -> String {
        self.charts += 1;
        let dir = format!("Chart {}", self.charts);
        let xml = crate::ods_chart::own_chart_xml(c);
        (self.files).extend(crate::ods_chart::object_files(&dir, xml));
        dir
    }

    fn add_object(&mut self, dir: String, mime: &'static str, content: &str) -> String {
        self.files.push((format!("{dir}/"), mime, Vec::new()));
        self.files.push((
            format!("{dir}/content.xml"),
            "text/xml",
            content.as_bytes().to_vec(),
        ));
        dir
    }

    /// A video or audio clip stored as `Media/clipN.ext`, with its media type; `None` for an
    /// unknown extension.
    fn add_clip(&mut self, data: &[u8], ext: &str) -> Option<(String, &'static str)> {
        let mime = match ext {
            "mp4" | "m4v" => "video/mp4",
            "webm" => "video/webm",
            "ogv" => "video/ogg",
            "mov" => "video/quicktime",
            "wmv" => "video/x-ms-wmv",
            "avi" => "video/x-msvideo",
            "mp3" => "audio/mpeg",
            "m4a" => "audio/mp4",
            "wav" => "audio/wav",
            "ogg" | "oga" => "audio/ogg",
            "aac" => "audio/aac",
            "flac" => "audio/flac",
            "wma" => "audio/x-ms-wma",
            _ => return None,
        };
        if let Some((path, m, _)) = self.files.iter().find(|(_, _, d)| d == data) {
            return Some((path.clone(), m));
        }
        let path = format!("Media/clip{}.{ext}", self.files.len() + 1);
        self.files.push((path.clone(), mime, data.to_vec()));
        Some((path, mime))
    }
}

/// `svg:x`/`svg:y` of an unrotated shape, or the `draw:transform` placing a rotated one: the
/// shape's box turned about its centre (the inverse of the reader's mapping).
fn position(s: &OdpShape) -> String {
    if s.rotation % 21_600_000 == 0 {
        return format!(r#" svg:x="{}" svg:y="{}""#, pt(s.x), pt(s.y));
    }
    // Counter-clockwise radians; DrawingML turns clockwise in 60 000ths of a degree.
    let angle = -(f64::from(s.rotation) / 60_000.0).to_radians();
    #[allow(clippy::cast_precision_loss)]
    let (hw, hh) = (s.cx as f64 / 2.0, s.cy as f64 / 2.0);
    #[allow(clippy::cast_precision_loss)]
    let (ccx, ccy) = (s.x as f64 + hw, s.y as f64 + hh);
    let tx = ccx - hw * angle.cos() - hh * angle.sin();
    let ty = ccy + hw * angle.sin() - hh * angle.cos();
    #[allow(clippy::cast_possible_truncation)]
    let (tx, ty) = (tx.round() as i64, ty.round() as i64);
    format!(
        r#" draw:transform="rotate ({}) translate ({} {})""#,
        fmt_num(angle, 9),
        pt(tx),
        pt(ty)
    )
}

/// A table (§9.1.2): its columns, then rows of cells; a cell under a span is a
/// `table:covered-table-cell` (§9.1.5).
fn write_table(out: &mut String, styles: &mut Styles, t: &OdpTable) {
    out.push_str("<table:table>");
    for w in &t.columns {
        let s = styles.get(
            "table-column",
            "co",
            format!(
                r#"<style:table-column-properties style:column-width="{}"/>"#,
                pt(*w)
            ),
        );
        let _ = write!(out, r#"<table:table-column table:style-name="{s}"/>"#);
    }
    for r in &t.rows {
        let s = styles.get(
            "table-row",
            "ro",
            format!(
                r#"<style:table-row-properties style:row-height="{}"/>"#,
                pt(r.height)
            ),
        );
        let _ = write!(out, r#"<table:table-row table:style-name="{s}">"#);
        for c in &r.cells {
            let style = styles.cell(c);
            if c.covered {
                let _ = write!(
                    out,
                    r#"<table:covered-table-cell table:style-name="{style}"/>"#
                );
                continue;
            }
            let _ = write!(out, r#"<table:table-cell table:style-name="{style}""#);
            if c.col_span > 1 {
                let _ = write!(out, r#" table:number-columns-spanned="{}""#, c.col_span);
            }
            if c.row_span > 1 {
                let _ = write!(out, r#" table:number-rows-spanned="{}""#, c.row_span);
            }
            out.push('>');
            write_paragraphs(out, styles, &c.paragraphs);
            out.push_str("</table:table-cell>");
        }
        out.push_str("</table:table-row>");
    }
    out.push_str("</table:table>");
}

/// The shape with its click listener (§10.3.19 `office:event-listeners`): the last child but the
/// text of a drawn shape, after the content of a frame.
fn write_shape(out: &mut String, styles: &mut Styles, pics: &mut Pictures, s: &OdpShape, z: usize) {
    let action = match (&s.link, &s.action) {
        (Some(href), _) => Some(format!(
            r#"show" xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onRequest"#,
            escape(&link_from_package(href))
        )),
        (None, Some(action)) => Some(escape(action)),
        (None, None) => None,
    };
    let mut el = String::new();
    write_drawing(&mut el, styles, pics, s, z);
    let listener = action.map_or_else(String::new, |a| {
        format!(
            r#"<office:event-listeners><presentation:event-listener script:event-name="dom:click" presentation:action="{a}"/></office:event-listeners>"#
        )
    });
    let mut alt = String::new();
    write_alt(&mut alt, &s.alt);
    // The schema has them in this order after what is in a frame, the other way round before
    // the text of a drawn shape.
    if let Some(at) = el.strip_suffix("</draw:frame>").map(str::len) {
        el.insert_str(at, &(listener + &alt));
    } else if let Some(at) = el.find('>') {
        el.insert_str(at + 1, &(alt + &listener));
    }
    if !s.name.is_empty() {
        if let Some(at) = el.find(" draw:z-index=") {
            el.insert_str(at, &format!(r#" draw:name="{}""#, escape(&s.name)));
        }
    }
    out.push_str(&el);
}

fn write_drawing(
    out: &mut String,
    styles: &mut Styles,
    pics: &mut Pictures,
    s: &OdpShape,
    z: usize,
) {
    if let Some(t) = &s.table {
        let _ = write!(
            out,
            r#"<draw:frame draw:z-index="{z}" svg:width="{}" svg:height="{}" svg:x="{}" svg:y="{}">"#,
            pt(s.cx),
            pt(s.cy),
            pt(s.x),
            pt(s.y)
        );
        write_table(out, styles, t);
        out.push_str("</draw:frame>");
        return;
    }
    let style = styles.graphic(s, pics);
    let class = s.class.as_deref().map_or_else(String::new, |c| {
        format!(
            r#" presentation:class="{}"{}"#,
            escape(c),
            // §19.401 presentation:placeholder: nothing in it yet.
            if s.vacant {
                r#" presentation:placeholder="true""#
            } else {
                ""
            }
        )
    });
    if s.connector.is_some() {
        out.push_str(&crate::odp_connector::start_tag(s, &style, z));
        write_paragraphs(out, styles, &s.paragraphs);
        out.push_str("</draw:connector>");
        return;
    }
    if s.geometry == "line" {
        // §10.3.3 draw:line between the ends of the box's diagonal (top left to bottom
        // right, mirrored by the flips), turned about the box's centre.
        #[allow(clippy::cast_precision_loss)]
        let (hw, hh) = (s.cx as f64 / 2.0, s.cy as f64 / 2.0);
        let (dx, dy) = (
            if s.flip_h { -hw } else { hw },
            if s.flip_v { -hh } else { hh },
        );
        let t = f64::from(s.rotation) / 60_000.0 * std::f64::consts::PI / 180.0;
        let (sn, cs) = t.sin_cos();
        let (rx, ry) = (dx * cs - dy * sn, dx * sn + dy * cs);
        #[allow(clippy::cast_precision_loss)]
        let (mx, my) = (s.x as f64 + hw, s.y as f64 + hh);
        #[allow(clippy::cast_possible_truncation)]
        let e = |v: f64| v.round() as i64;
        let _ = write!(
            out,
            r#"<draw:line draw:style-name="{style}" draw:z-index="{z}" svg:x1="{}" svg:y1="{}" svg:x2="{}" svg:y2="{}">"#,
            pt(e(mx - rx)),
            pt(e(my - ry)),
            pt(e(mx + rx)),
            pt(e(my + ry))
        );
        write_paragraphs(out, styles, &s.paragraphs);
        out.push_str("</draw:line>");
        return;
    }
    let size = format!(r#" svg:width="{}" svg:height="{}""#, pt(s.cx), pt(s.cy));
    let place = position(s);
    if let Some((data, ext)) = &s.image {
        let path = pics.add(data, ext);
        // §10.4.6 draw:object: the formula or chart, the image after it for who does not know it.
        let object = (s.math.as_deref().map(|m| pics.add_formula(m)))
            .or_else(|| s.chart.as_ref().map(|c| pics.add_chart(c)));
        let object = object.map_or_else(String::new, |dir| {
            format!(
                r#"<draw:object xlink:href="./{dir}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#
            )
        });
        // §10.4.7 draw:plugin plays the clip; the image after it is the poster other
        // readers show.
        let plugin = s
            .media
            .as_ref()
            .and_then(|m| pics.add_clip(&m.data, &m.ext))
            .map_or_else(String::new, |(clip, mime)| {
                format!(
                    r#"<draw:plugin xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad" draw:mime-type="{mime}"/>"#,
                    escape(&clip)
                )
            });
        let _ = write!(
            out,
            r#"<draw:frame draw:style-name="{style}" draw:z-index="{z}"{class}{size}{place}>{object}{plugin}<draw:image xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/></draw:frame>"#,
            escape(&path)
        );
        return;
    }
    if s.geometry == "rect" && (s.class.is_some() || !s.paragraphs.is_empty()) {
        // A text frame (placeholders and text boxes, §10.4.3).
        let _ = write!(
            out,
            r#"<draw:frame draw:style-name="{style}" draw:z-index="{z}"{class}{size}{place}><draw:text-box>"#
        );
        write_paragraphs(out, styles, &s.paragraphs);
        out.push_str("</draw:text-box></draw:frame>");
        return;
    }
    let known = crate::odt_write::PRESETS
        .iter()
        .find(|(o, _)| *o == s.geometry)
        .map(|(_, k)| *k);
    let kind = known.unwrap_or("rectangle");
    let _ = write!(
        out,
        r#"<draw:custom-shape draw:style-name="{style}" draw:z-index="{z}"{class}{size}{place}>"#
    );
    write_paragraphs(out, styles, &s.paragraphs);
    // A shape type ODF names keeps its name (§19.145 draw:type); a free outline or a preset
    // without an ODF name is written as its path.
    let named = known.is_some() && s.geometry != "rect";
    // §19.155 / §19.156 mirroring inside the box, before draw:transform turns it.
    let mirror = format!(
        "{}{}",
        if s.flip_h {
            r#" draw:mirror-horizontal="true""#
        } else {
            ""
        },
        if s.flip_v {
            r#" draw:mirror-vertical="true""#
        } else {
            ""
        }
    );
    // The preset and its adjust values, for this reader.
    let own = if matches!(s.geometry.as_str(), "" | "rect") {
        String::new()
    } else {
        let mut a = format!(r#" bo:preset="{}""#, escape(&s.geometry));
        if !s.adjust.is_empty() {
            let list: Vec<String> = s.adjust.iter().map(|(n, v)| format!("{n}={v}")).collect();
            let _ = write!(a, r#" bo:adjust="{}""#, escape(&list.join(" ")));
        }
        a
    };
    // The outline goes along with every shape, a named one too: see [`crate::outline`].
    let outline = match s.path.as_ref().filter(|p| !p.is_empty()) {
        Some(paths) => crate::outline::attributes(paths, s.text_area, s.cx, s.cy),
        None => crate::outline::preset_attributes(&s.geometry, &s.adjust, s.cx, s.cy),
    };
    // No shape type (`non-primitive`) for a free outline.
    let kind = if named || s.path.as_ref().is_none_or(Vec::is_empty) {
        format!(r#" draw:type="{kind}""#)
    } else {
        String::new()
    };
    let _ = write!(
        out,
        "<draw:enhanced-geometry{mirror}{kind}{own}{outline}/></draw:custom-shape>"
    );
}

/// Transition attributes of a page style (§20.226 `smil:type`, §20.225 `smil:subtype`,
/// §20.222 `smil:direction`, §20.223 `smil:fadeColor`, §20.218 `presentation:transition-speed`,
/// §20.208 `presentation:transition-type` with §20.193 `presentation:duration`).
fn transition_attrs(t: &crate::odp_shapes::OdpTransition) -> String {
    let mut a = String::new();
    if let Some(ms) = t.advance_after_ms {
        let _ = write!(
            a,
            r#" presentation:transition-type="automatic" presentation:duration="PT{}S""#,
            fmt_num(f64::from(ms) / 1000.0, 3)
        );
    }
    if let Some(sp) = t
        .speed
        .as_deref()
        .filter(|s| matches!(*s, "slow" | "medium" | "fast"))
    {
        let _ = write!(a, r#" presentation:transition-speed="{sp}""#);
    }
    // §20.239 presentation:transition-style, of ODF before it had the SMIL types: the reference
    // application knows these effects by no other name.
    // source: its own .odp of a deck with every transition, and ours read by it.
    let style = match (t.smil_type.as_str(), t.subtype.as_str()) {
        ("random", _) => Some("random"),
        ("dissolve", _) => Some("dissolve"),
        ("randomBarWipe", "vertical") => Some("vertical-lines"),
        ("randomBarWipe", _) => Some("horizontal-lines"),
        ("checkerBoardWipe", "down") => Some("vertical-checkerboard"),
        ("checkerBoardWipe", _) => Some("horizontal-checkerboard"),
        _ => None,
    };
    if let Some(style) = style {
        if t.advance_after_ms.is_none() {
            a.push_str(r#" presentation:transition-type="manual""#);
        }
        let _ = write!(a, r#" presentation:transition-style="{style}""#);
    }
    if !t.smil_type.is_empty() {
        let _ = write!(a, r#" smil:type="{}""#, escape(&t.smil_type));
        if !t.subtype.is_empty() {
            let _ = write!(a, r#" smil:subtype="{}""#, escape(&t.subtype));
        }
        if t.reverse {
            a.push_str(r#" smil:direction="reverse""#);
        }
        if let Some(c) = &t.fade_color {
            let _ = write!(a, r##" smil:fadeColor="#{c}""##);
        }
    }
    // SMIL has no type for these: the exact transition is ours, others play the one above.
    if let Some(o) = &t.original {
        let attrs: Vec<String> = o.attrs.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let _ = write!(a, r#" bo:transition="{}""#, escape(&o.effect));
        if !attrs.is_empty() {
            let _ = write!(
                a,
                r#" bo:transition-attributes="{}""#,
                escape(&attrs.join(" "))
            );
        }
        if let Some(ms) = o.dur_ms {
            let _ = write!(
                a,
                r#" bo:transition-duration="PT{}S""#,
                fmt_num(f64::from(ms) / 1000.0, 3)
            );
        }
    }
    a
}

/// `draw:fill` of the page style of a slide or master page.
fn background_attrs(
    styles: &mut Styles,
    color: Option<&String>,
    gradient: Option<&OdpGradient>,
    picture: Option<String>,
) -> String {
    if let Some(p) = picture {
        return p;
    }
    if let Some(g) = gradient {
        let name = styles.gradient(g);
        return format!(r#" draw:fill="gradient" draw:fill-gradient-name="{name}""#);
    }
    color.map_or_else(String::new, |c| {
        format!(r##" draw:fill="solid" draw:fill-color="#{c}""##)
    })
}

/// `draw:style-name` with a page style of these properties; empty without any.
fn page_style(styles: &mut Styles, props: &str) -> String {
    if props.is_empty() {
        return String::new();
    }
    let name = styles.get(
        "drawing-page",
        "dp",
        format!("<style:drawing-page-properties{props}/>"),
    );
    format!(r#" draw:style-name="{name}""#)
}

/// `style:name` of master page `i` of the deck.
fn master_name(masters: &[OdpMaster], i: Option<usize>) -> String {
    match i.map(|i| (i, masters.get(i))) {
        None => "Default".to_owned(),
        Some((_, Some(m))) if !m.name.is_empty() => escape(&m.name),
        Some((i, _)) => format!("Master{}", i + 1),
    }
}

/// §10.3.17 `svg:title`, §10.3.18 `svg:desc`.
fn write_alt(out: &mut String, alt: &[String]) {
    for (tag, v) in ["title", "desc"].iter().zip(alt) {
        if !v.is_empty() {
            let _ = write!(out, "<svg:{tag}>{}</svg:{tag}>", escape(v));
        }
    }
}

/// Closes the groups (§10.3.15 `draw:g`) `s` is not in and opens those it is in.
fn write_groups<'a>(
    out: &mut String,
    open: &mut &'a [u32],
    s: &'a [u32],
    looks: &[crate::odp_shapes::OdpGroup],
) {
    let same = open.iter().zip(s).take_while(|(a, b)| a == b).count();
    out.push_str(&"</draw:g>".repeat(open.len() - same));
    for (i, number) in s[same..].iter().enumerate() {
        // Groups in each other that start at one shape can have one number: inner ones are first.
        let outer = s[same..][..i].iter().filter(|n| *n == number).count();
        let look = (looks.iter().rev())
            .filter(|g| g.number == *number)
            .nth(outer);
        match look.filter(|g| !g.name.is_empty()) {
            Some(g) => {
                let _ = write!(out, r#"<draw:g draw:name="{}">"#, escape(&g.name));
            }
            None => out.push_str("<draw:g>"),
        }
        write_alt(out, look.map_or(&[], |g| &g.alt[..]));
    }
    *open = s;
}

/// A master page (§16.9 `style:master-page`): its background, shapes and placeholders.
fn write_master(
    out: &mut String,
    styles: &mut Styles,
    pics: &mut Pictures,
    masters: &[OdpMaster],
    i: usize,
) {
    let m = &masters[i];
    let bg = &m.background;
    let picture = bg.picture.as_ref().map(|p| styles.picture_fill(pics, p));
    let mut props = background_attrs(styles, bg.color.as_ref(), bg.gradient.as_ref(), picture);
    if m.name.contains("-Layout") {
        // §20.232 presentation:background-visible, §20.231
        // presentation:background-objects-visible: of the master the layout belongs to.
        let _ = write!(
            props,
            r#" presentation:background-visible="{}" presentation:background-objects-visible="{}""#,
            !m.own_background, !m.hides_master
        );
    }
    let style = page_style(styles, &props);
    let _ = write!(
        out,
        r#"<style:master-page style:name="{}" style:page-layout-name="PM1"{style}>"#,
        master_name(masters, Some(i))
    );
    let mut open: &[u32] = &[];
    for (z, s) in m.shapes.iter().enumerate() {
        let from = out.len();
        write_groups(out, &mut open, &s.group, &s.group_looks);
        write_shape(out, styles, pics, s, z);
        if z < m.of_master {
            // §19.189 draw:layer: the layer of the master's shapes, by which the reference
            // application knows them from those of the layout.
            let owner = m.name.split("-Layout").next().unwrap_or_default();
            let layer = format!(r#" draw:layer="{}-bg" draw:z-index=""#, escape(owner));
            let shape = out.split_off(from);
            out.push_str(&shape.replace(r#" draw:z-index=""#, &layer));
        }
    }
    write_groups(out, &mut open, &[], &[]);
    out.push_str("</style:master-page>");
}

/// A comment (§14.1 `office:annotation`). ODF 1.3 has no place for one on a page: it stands in
/// the namespace LibreOffice reads and writes it in.
fn write_comment(out: &mut String, c: &OdpComment) {
    out.push_str("<officeooo:annotation");
    if let Some((x, y)) = c.pos {
        let _ = write!(out, r#" svg:x="{}" svg:y="{}""#, pt(x), pt(y));
    }
    for (name, on) in [("reply", c.reply), ("resolved", c.resolved)] {
        if on {
            let _ = write!(out, r#" bo:{name}="true""#);
        }
    }
    out.push('>');
    for (tag, v) in [("creator", &c.author), ("date", &c.date)] {
        if !v.is_empty() {
            let _ = write!(out, "<dc:{tag}>{}</dc:{tag}>", escape(v));
        }
    }
    for line in c.text.lines() {
        out.push_str("<text:p>");
        write_text(out, line);
        out.push_str("</text:p>");
    }
    out.push_str("</officeooo:annotation>");
}

fn write_slide(
    out: &mut String,
    styles: &mut Styles,
    pics: &mut Pictures,
    slide: &OdpSlide,
    i: usize,
    deck: &OdpDeck,
) {
    let name = if slide.name.is_empty() {
        format!("page{}", i + 1)
    } else {
        slide.name.clone()
    };
    let picture = slide
        .background_picture
        .as_ref()
        .map(|p| styles.picture_fill(pics, p));
    let mut props = background_attrs(
        styles,
        slide.background.as_ref(),
        slide.background_gradient.as_ref(),
        picture,
    );
    // The page of the slide, not that of its master, is what is seen then.
    let own_background = !props.is_empty();
    if let Some(t) = &slide.transition {
        props.push_str(&transition_attrs(t));
    }
    if slide.hidden {
        // ODF 1.3 Part 3 presentation:visibility: the page is left out of the show.
        props.push_str(r#" presentation:visibility="hidden""#);
    }
    if slide.master.is_some() {
        // §20.232 presentation:background-visible, §20.231 presentation:background-objects-visible.
        let _ = write!(
            props,
            r#" presentation:background-visible="{}" presentation:background-objects-visible="{}""#,
            !own_background, !slide.hide_master_shapes
        );
        // §20.233–§20.236: what a slide has of these it has as shapes of its own.
        for foot in ["header", "footer", "page-number", "date-time"] {
            let _ = write!(props, r#" presentation:display-{foot}="false""#);
        }
    }
    let bg = page_style(styles, &props);
    let _ = write!(
        out,
        r#"<draw:page draw:name="{}"{bg} draw:master-page-name="{}">"#,
        escape(&name),
        master_name(&deck.masters, slide.master)
    );
    let glued: Vec<_> = (slide.shapes.iter())
        .map(|s| crate::odp_connector::glued(s, &slide.shapes))
        .collect();
    let mut open: &[u32] = &[];
    for (z, s) in slide.shapes.iter().enumerate() {
        // §10.3.15 draw:g around the shapes of a group; positions stay those of the page.
        write_groups(out, &mut open, &s.group, &s.group_looks);
        let animated = slide.animations.iter().any(|a| a.shapes.contains(&z));
        let held = glued.iter().flatten().flatten().any(|(to, _)| *to == z);
        // §19.217 draw:start-shape, §19.215 draw:start-glue-point and those of the end.
        let mut names = String::new();
        for (end, to) in ["start", "end"].iter().zip(&glued[z]) {
            if let Some((to, point)) = to {
                let id = crate::odp_anim::shape_id(i, *to);
                let _ = write!(
                    names,
                    r#" draw:{end}-shape="{id}" draw:{end}-glue-point="{point}""#
                );
            }
        }
        if !animated && !held && names.is_empty() {
            write_shape(out, styles, pics, s, z);
            continue;
        }
        // §19.914 xml:id (with the older §19.126 draw:id) names the shape the effects target.
        let mut el = String::new();
        let by_paragraph = slide
            .animations
            .iter()
            .any(|a| a.paragraphs.is_some() && a.shapes.contains(&z));
        styles.paragraph_ids = (by_paragraph && s.table.is_none()).then_some((i, z));
        write_shape(&mut el, styles, pics, s, z);
        let id = crate::odp_anim::shape_id(i, z);
        let z_attr = format!(r#" draw:z-index="{z}""#);
        out.push_str(&el.replacen(
            &z_attr,
            &format!(r#"{z_attr} xml:id="{id}" draw:id="{id}"{names}"#),
            1,
        ));
        styles.paragraph_ids = None;
    }
    write_groups(out, &mut open, &[], &[]);
    crate::odp_anim::write_animations(out, i, &slide.animations);
    for c in &slide.comments {
        write_comment(out, c);
    }
    if !slide.notes.is_empty() {
        // §16.33 presentation:notes: the slide's thumbnail above its notes.
        let notes = OdpShape {
            geometry: "rect".into(),
            class: Some("notes".into()),
            x: deck.width / 10,
            y: deck.height,
            cx: deck.width * 8 / 10,
            cy: deck.height,
            paragraphs: slide
                .notes
                .iter()
                .map(|t| OdpParagraph {
                    runs: vec![OdpRun {
                        text: t.clone(),
                        ..OdpRun::default()
                    }],
                    ..OdpParagraph::default()
                })
                .collect(),
            ..OdpShape::default()
        };
        let _ = write!(
            out,
            r#"<presentation:notes><draw:page-thumbnail presentation:class="page" svg:x="{}" svg:y="{}" svg:width="{}" svg:height="{}"/>"#,
            pt(deck.width / 10),
            pt(deck.height / 20),
            pt(deck.width * 8 / 10),
            pt(deck.height * 8 / 10)
        );
        write_shape(out, styles, pics, &notes, 0);
        out.push_str("</presentation:notes>");
    }
    out.push_str("</draw:page>");
}

/// Serialize a deck with its drawing as an `.odp` package (ODF 1.3).
pub fn write_odp_deck(deck: &OdpDeck) -> Result<Vec<u8>> {
    let mut styles = Styles::default();
    let mut pics = Pictures::default();
    let mut masters = String::new();
    for i in 0..deck.masters.len() {
        write_master(&mut masters, &mut styles, &mut pics, &deck.masters, i);
    }
    if deck.masters.is_empty() || deck.slides.iter().any(|s| s.master.is_none()) {
        let _ = write!(
            masters,
            r#"<style:master-page style:name="{}" style:page-layout-name="PM1"/>"#,
            master_name(&[], None)
        );
    }
    let of_masters = styles.take_automatic();
    let mut body = String::new();
    for (i, slide) in deck.slides.iter().enumerate() {
        write_slide(&mut body, &mut styles, &mut pics, slide, i, deck);
    }
    let fonts = styles.fonts_xml();
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {} {NS_PRESENTATION}>{fonts}<office:automatic-styles>{}{}</office:automatic-styles><office:body><office:presentation>{body}</office:presentation></office:body></office:document-content>",
        crate::odt_write::XMLNS,
        styles.xml,
        styles.lists_xml()
    );
    let orientation = if deck.height > deck.width {
        "portrait"
    } else {
        "landscape"
    };
    let doc_styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {} {NS_PRESENTATION}>{fonts}<office:styles>{}</office:styles><office:automatic-styles><style:page-layout style:name=\"PM1\"><style:page-layout-properties fo:margin-top=\"0pt\" fo:margin-bottom=\"0pt\" fo:margin-left=\"0pt\" fo:margin-right=\"0pt\" fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{orientation}\"/></style:page-layout>{of_masters}</office:automatic-styles><office:master-styles>{masters}</office:master-styles></office:document-styles>",
        crate::odt_write::XMLNS,
        styles.gradients_xml()
            + &styles.hatches_xml()
            + &styles.images_xml()
            + &styles.lines_xml(),
        pt(deck.width),
        pt(deck.height)
    );
    let mut files: Vec<(&str, &str, Vec<u8>)> = vec![
        ("content.xml", "text/xml", content.into_bytes()),
        ("styles.xml", "text/xml", doc_styles.into_bytes()),
        ("meta.xml", "text/xml", meta_xml()),
    ];
    for (path, mime, data) in &pics.files {
        files.push((path.as_str(), mime, data.clone()));
    }
    OdfPackage::write(MIME_ODP, &files)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{read_odp_deck, OdpBackground};

    fn png() -> Vec<u8> {
        // A 1×1 PNG is enough: the reader recognises pictures by their signature.
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        v.extend_from_slice(&[0; 16]);
        v
    }

    #[test]
    fn deck_round_trips_with_its_drawing() {
        let run = |text: &str| OdpRun {
            text: text.into(),
            ..OdpRun::default()
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![
                OdpSlide {
                    name: "Mở đầu".into(),
                    hidden: false,
                    background: Some("FFF2CC".into()),
                    background_gradient: None,
                    transition: None,
                    animations: Vec::new(),
                    notes: vec!["Ghi chú người trình bày".into()],
                    shapes: vec![
                        OdpShape {
                            geometry: "rect".into(),
                            class: Some("title".into()),
                            x: 635 * 1000,
                            y: 635 * 500,
                            cx: 635 * 10_000,
                            cy: 635 * 1500,
                            paragraphs: vec![OdpParagraph {
                                runs: vec![OdpRun {
                                    text: "Báo cáo  quý <III> & kế hoạch".into(),
                                    bold: true,
                                    size: Some(4400),
                                    color: Some("C00000".into()),
                                    font: Some("Liberation Sans".into()),
                                    ..OdpRun::default()
                                }],
                                align: Some("ctr".into()),
                                ..OdpParagraph::default()
                            }],
                            ..OdpShape::default()
                        },
                        OdpShape {
                            geometry: "rect".into(),
                            class: Some("outline".into()),
                            x: 635 * 1000,
                            y: 635 * 2500,
                            cx: 635 * 10_000,
                            cy: 635 * 5000,
                            paragraphs: vec![
                                OdpParagraph {
                                    runs: vec![
                                        run("Một"),
                                        OdpRun {
                                            text: " nghiêng".into(),
                                            italic: true,
                                            underline: true,
                                            ..OdpRun::default()
                                        },
                                    ],
                                    bullet: true,
                                    ..OdpParagraph::default()
                                },
                                OdpParagraph {
                                    runs: vec![run("Hai\u{2028}dòng\tcách")],
                                    bullet: true,
                                    level: 1,
                                    align: Some("r".into()),
                                    numbered: true,
                                    ..OdpParagraph::default()
                                },
                            ],
                            ..OdpShape::default()
                        },
                        OdpShape {
                            geometry: "roundRect".into(),
                            x: 635 * 2000,
                            y: 635 * 8000,
                            cx: 635 * 3000,
                            cy: 635 * 1200,
                            rotation: 30 * 60_000,
                            fill: Paint::Solid("2E75B6".into()),
                            stroke: Paint::Solid("1F4E79".into()),
                            stroke_width: Some(635 * 20),
                            anchor: Some("ctr".into()),
                            paragraphs: vec![OdpParagraph {
                                runs: vec![run("Hình")],
                                ..OdpParagraph::default()
                            }],
                            ..OdpShape::default()
                        },
                        OdpShape {
                            geometry: "ellipse".into(),
                            x: 635 * 7000,
                            y: 635 * 8000,
                            cx: 635 * 1000,
                            cy: 635 * 1000,
                            fill: Paint::None,
                            stroke: Paint::Solid("000000".into()),
                            stroke_width: Some(635 * 10),
                            ..OdpShape::default()
                        },
                        OdpShape {
                            geometry: "line".into(),
                            x: 635 * 100,
                            y: 635 * 9500,
                            cx: 635 * 5000,
                            cy: 0,
                            stroke: Paint::Solid("FF0000".into()),
                            stroke_width: Some(635 * 40),
                            ..OdpShape::default()
                        },
                        OdpShape {
                            geometry: "rect".into(),
                            x: 635 * 12_000,
                            y: 635 * 1000,
                            cx: 635 * 2000,
                            cy: 635 * 2000,
                            fill: Paint::None,
                            stroke: Paint::None,
                            image: Some((png(), "png".into())),
                            ..OdpShape::default()
                        },
                    ],
                    ..OdpSlide::default()
                },
                OdpSlide {
                    name: "Trang 2".into(),
                    ..OdpSlide::default()
                },
            ],
            ..OdpDeck::default()
        };
        let bytes = write_odp_deck(&deck).unwrap();
        assert_eq!(crate::detect_mimetype(&bytes).as_deref(), Some(MIME_ODP));
        let back = read_odp_deck(&bytes).unwrap();
        assert_eq!(back.width, deck.width);
        assert_eq!(back.height, deck.height);
        assert_eq!(back.slides.len(), 2);
        // A rotated shape is placed through its turned origin, in whole twips: its box comes
        // back within one twip.
        let mut back0 = back.slides[0].clone();
        for (a, b) in back0.shapes.iter_mut().zip(&deck.slides[0].shapes) {
            if b.rotation != 0 {
                assert!((a.x - b.x).abs() < 635 && (a.y - b.y).abs() < 635, "{a:?}");
                (a.x, a.y) = (b.x, b.y);
            }
            assert_eq!(a, b, "{}", b.geometry);
        }
        assert_eq!(back0, deck.slides[0]);
        assert_eq!(back.slides[1], deck.slides[1]);
        // A second round trip keeps everything but the sub-twip drift of rotated shapes.
        let again = read_odp_deck(&write_odp_deck(&back).unwrap()).unwrap();
        assert_eq!(again.slides[1], back.slides[1]);
        assert_eq!(again.slides[0].notes, back.slides[0].notes);
        assert_eq!(again.slides[0].shapes.len(), back.slides[0].shapes.len());
    }

    #[test]
    fn master_pages_and_spacing_round_trip() {
        let run = |t: &str| OdpRun {
            text: t.into(),
            size: Some(2000),
            ..OdpRun::default()
        };
        let line = |level: u8| OdpParagraph {
            runs: vec![run("Text")],
            level,
            bullet: true,
            margin_left: Some(228_600 * (i64::from(level) + 1)),
            indent: Some(-228_600),
            line_spacing: Some(OdpSpacing::Percent(90_000)),
            space_before: Some(OdpSpacing::Points(1000 - 500 * i32::from(level))),
            space_after: Some(OdpSpacing::Points(0)),
            bullet_char: (level == 1).then(|| "–".to_owned()),
            bullet_color: (level == 1).then(|| "C00000".to_owned()),
            ..OdpParagraph::default()
        };
        let place = |class: &str, y: i64, paragraphs: Vec<OdpParagraph>| OdpShape {
            geometry: "rect".into(),
            class: Some(class.into()),
            x: 635_000,
            y,
            cx: 6_350_000,
            cy: 1_270_000,
            fill: Paint::None,
            stroke: Paint::None,
            insets: Some([127_000, 0, 63_500, 25_400]),
            paragraphs,
            ..OdpShape::default()
        };
        let band = OdpShape {
            geometry: "rect".into(),
            cx: 9_144_000,
            cy: 254_000,
            fill: Paint::Solid("336699".into()),
            stroke: Paint::None,
            ..OdpShape::default()
        };
        let master = |color: &str, shapes: Vec<OdpShape>| OdpMaster {
            shapes,
            background: OdpBackground {
                color: Some(color.into()),
                ..OdpBackground::default()
            },
            ..OdpMaster::default()
        };
        let title = OdpParagraph {
            runs: vec![run("Title")],
            align: Some("ctr".into()),
            ..OdpParagraph::default()
        };
        let mut text = line(0);
        text.runs = vec![
            run("x"),
            OdpRun {
                position: 30,
                ..run("2")
            },
            OdpRun {
                position: -25,
                ..run("i")
            },
        ];
        let deck = OdpDeck {
            width: 9_144_000,
            height: 6_858_000,
            masters: vec![
                master("FFFFFF", vec![band, place("title", 635_000, vec![title])]),
                master(
                    "102030",
                    vec![place("outline", 2_540_000, vec![line(0), line(1)])],
                ),
            ],
            slides: vec![
                OdpSlide {
                    name: "one".into(),
                    master: Some(1),
                    shapes: vec![place("outline", 2_540_000, vec![text])],
                    ..OdpSlide::default()
                },
                OdpSlide {
                    name: "two".into(),
                    master: Some(0),
                    hide_master_shapes: true,
                    background: Some("FFFF00".into()),
                    ..OdpSlide::default()
                },
            ],
        };
        // source: a deck of the reference application with a master, two layouts and a slide with
        // a background of its own, saved as .odp.
        let mut named = deck.clone();
        named.masters[0].name = "Master1-Harbour".into();
        named.masters[1].name = "Master1-Layout1-obj-Title-and-Content".into();
        named.masters[1].of_master = 1;
        let odp = write_odp_deck(&named).unwrap();
        let part = |name: &str| {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&odp)).unwrap();
            std::io::read_to_string(zip.by_name(name).unwrap()).unwrap()
        };
        let (styles, content) = (part("styles.xml"), part("content.xml"));
        assert!(styles.contains(r#"style:name="Master1-Harbour""#));
        assert_eq!(styles.matches(r#"draw:layer="Master1-bg""#).count(), 1);
        assert!(
            content.contains(r#"draw:master-page-name="Master1-Layout1-obj-Title-and-Content""#)
        );
        assert!(content.contains(
            r#"presentation:background-visible="true" presentation:background-objects-visible="true""#
        ));
        assert!(content.contains(
            r#"presentation:background-visible="false" presentation:background-objects-visible="false""#
        ));
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        // The masters come back in the order the slides use them.
        let [dark, white] = &back.masters[..] else {
            panic!("{} masters", back.masters.len());
        };
        assert_eq!(dark.background.color.as_deref(), Some("102030"));
        assert_eq!(white.background.color.as_deref(), Some("FFFFFF"));
        assert_eq!(white.shapes[0].fill, Paint::Solid("336699".into()));
        assert_eq!(
            white.title.as_ref().unwrap().paragraph.align.as_deref(),
            Some("ctr")
        );
        assert_eq!(dark.body.len(), 2);
        let second = &dark.body[1].paragraph;
        assert_eq!(second.bullet_char.as_deref(), Some("–"));
        assert_eq!(second.bullet_color.as_deref(), Some("C00000"));
        assert_eq!(second.space_before, Some(OdpSpacing::Points(500)));
        let [one, two] = &back.slides[..] else {
            panic!("slides");
        };
        assert_eq!((one.master, two.master), (Some(0), Some(1)));
        assert_eq!(one.background, None);
        assert!(!one.hide_master_shapes && two.hide_master_shapes);
        assert_eq!(two.background.as_deref(), Some("FFFF00"));
        let s = &one.shapes[0];
        assert_eq!(s.insets, Some([127_000, 0, 63_500, 25_400]));
        let p = &s.paragraphs[0];
        assert_eq!(p.line_spacing, Some(OdpSpacing::Percent(90_000)));
        assert_eq!(p.space_before, Some(OdpSpacing::Points(1000)));
        assert_eq!(p.space_after, Some(OdpSpacing::Points(0)));
        let positions: Vec<i32> = p.runs.iter().map(|r| r.position).collect();
        assert_eq!(positions, [0, 30, -25]);
    }

    #[test]
    fn tables_round_trip_with_spans_and_cell_formatting() {
        use crate::odp_shapes::{OdpCell, OdpRow, OdpTable};
        let cell = |t: &str, fill: Paint| OdpCell {
            col_span: 1,
            row_span: 1,
            fill,
            borders: [
                Some(("000000".into(), 12_700)),
                None,
                Some(("FF0000".into(), 25_400)),
                Some(("000000".into(), 12_700)),
            ],
            padding: [Some(91_440), Some(91_440), Some(45_720), Some(45_720)],
            anchor: Some("ctr".into()),
            paragraphs: if t.is_empty() {
                Vec::new()
            } else {
                vec![OdpParagraph {
                    runs: vec![OdpRun {
                        text: t.into(),
                        bold: true,
                        size: Some(1400),
                        color: Some("FFFFFF".into()),
                        ..OdpRun::default()
                    }],
                    align: Some("ctr".into()),
                    ..OdpParagraph::default()
                }]
            },
            ..OdpCell::default()
        };
        let mut span = cell("Gộp", Paint::Solid("4472C4".into()));
        span.col_span = 2;
        let covered = OdpCell {
            covered: true,
            ..cell("", Paint::None)
        };
        let table = OdpTable {
            columns: vec![1_270_000, 2_540_000],
            rows: vec![
                OdpRow {
                    height: 381_000,
                    cells: vec![span, covered],
                },
                OdpRow {
                    height: 508_000,
                    cells: vec![
                        cell("A", Paint::None),
                        cell("B", Paint::Solid("D9E2F3".into())),
                    ],
                },
            ],
            ..OdpTable::default()
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                shapes: vec![OdpShape {
                    geometry: "table".into(),
                    x: 635_000,
                    y: 1_270_000,
                    cx: 3_810_000,
                    cy: 889_000,
                    table: Some(table),
                    ..OdpShape::default()
                }],
                name: "page1".into(),
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        assert_eq!(back.slides[0], deck.slides[0]);
    }

    #[test]
    fn gradients_round_trip_on_shapes_and_backgrounds() {
        use crate::odp_shapes::OdpGradient;
        let linear = OdpGradient {
            style: "linear".into(),
            angle: 450,
            start: "4472C4".into(),
            end: "FFFFFF".into(),
            center: (50, 50),
        };
        let radial = OdpGradient {
            style: "radial".into(),
            angle: 0,
            start: "000000".into(),
            end: "FFC000".into(),
            center: (30, 70),
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                name: "page1".into(),
                background_gradient: Some(radial.clone()),
                shapes: vec![
                    OdpShape {
                        geometry: "ellipse".into(),
                        cx: 1_270_000,
                        cy: 1_270_000,
                        fill: Paint::Solid("4472C4".into()),
                        stroke: Paint::None,
                        gradient: Some(linear.clone()),
                        ..OdpShape::default()
                    },
                    OdpShape {
                        geometry: "ellipse".into(),
                        x: 2_540_000,
                        cx: 1_270_000,
                        cy: 1_270_000,
                        fill: Paint::Solid("4472C4".into()),
                        stroke: Paint::None,
                        // The same gradient is one named style.
                        gradient: Some(linear.clone()),
                        ..OdpShape::default()
                    },
                ],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let bytes = write_odp_deck(&deck).unwrap();
        let styles = crate::package::OdfPackage::read(&bytes).unwrap();
        let styles = String::from_utf8(styles.file("styles.xml").unwrap().to_vec()).unwrap();
        assert_eq!(styles.matches("<draw:gradient ").count(), 2, "{styles}");
        let back = read_odp_deck(&bytes).unwrap();
        assert_eq!(back.slides[0].background_gradient, Some(radial));
        assert_eq!(back.slides[0].shapes, deck.slides[0].shapes);
    }

    #[test]
    fn hatches_round_trip_with_and_without_background() {
        use crate::odp_shapes::OdpHatch;
        let hatch = |background: Option<&str>| OdpHatch {
            style: "double".into(),
            color: "2E75B6".into(),
            distance: 3 * 9525,
            rotation: 450,
            background: background.map(Into::into),
        };
        let shape = |x: i64, h: OdpHatch| OdpShape {
            geometry: "rect".into(),
            x,
            cx: 1_270_000,
            cy: 1_270_000,
            fill: Paint::Solid("FFFFFF".into()),
            stroke: Paint::None,
            hatch: Some(h),
            ..OdpShape::default()
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                name: "page1".into(),
                shapes: vec![
                    shape(0, hatch(Some("FFFFFF"))),
                    shape(2_540_000, hatch(None)),
                ],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let bytes = write_odp_deck(&deck).unwrap();
        let pkg = crate::package::OdfPackage::read(&bytes).unwrap();
        let styles = String::from_utf8(pkg.file("styles.xml").unwrap().to_vec()).unwrap();
        // One named hatch; the background is the shape's.
        assert_eq!(styles.matches("<draw:hatch ").count(), 1, "{styles}");
        let back = read_odp_deck(&bytes).unwrap();
        let hatches: Vec<_> = back.slides[0]
            .shapes
            .iter()
            .map(|s| s.hatch.clone())
            .collect();
        assert_eq!(
            hatches,
            vec![Some(hatch(Some("FFFFFF"))), Some(hatch(None))]
        );
    }

    #[test]
    fn free_outlines_flips_and_turned_lines_round_trip() {
        use crate::odp_shapes::{OdpPath, OdpSeg};
        let path = vec![
            OdpPath {
                fill: true,
                stroke: true,
                segs: vec![
                    OdpSeg::Move(0, 1_000_000),
                    OdpSeg::Cubic(250_000, 0, 750_000, 0, 1_000_000, 1_000_000),
                    OdpSeg::Quad(500_000, 600_000, 0, 1_000_000),
                    OdpSeg::Close,
                ],
            },
            OdpPath {
                fill: false,
                stroke: true,
                segs: vec![OdpSeg::Move(0, 0), OdpSeg::Line(1_000_000, 500_000)],
            },
        ];
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                name: "page1".into(),
                shapes: vec![
                    OdpShape {
                        geometry: "rect".into(),
                        cx: 1_000_000,
                        cy: 1_000_000,
                        fill: Paint::Solid("ED7D31".into()),
                        stroke: Paint::None,
                        flip_h: true,
                        path: Some(path.clone()),
                        ..OdpShape::default()
                    },
                    OdpShape {
                        geometry: "triangle".into(),
                        x: 2_000_000,
                        cx: 1_000_000,
                        cy: 1_000_000,
                        fill: Paint::Solid("70AD47".into()),
                        stroke: Paint::None,
                        flip_v: true,
                        ..OdpShape::default()
                    },
                    // A line drawn upwards to the left.
                    OdpShape {
                        geometry: "line".into(),
                        x: 4_000_000,
                        cx: 1_000_000,
                        cy: 500_000,
                        stroke: Paint::Solid("000000".into()),
                        flip_h: true,
                        ..OdpShape::default()
                    },
                ],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        let s = &back.slides[0].shapes;
        // The same points, within the rounding of the shape's size in points.
        let pts = |p: &[OdpPath]| -> Vec<i64> {
            p.iter()
                .flat_map(|p| &p.segs)
                .flat_map(|s| match *s {
                    OdpSeg::Move(x, y) | OdpSeg::Line(x, y) => vec![x, y],
                    OdpSeg::Quad(a, b, x, y) => vec![a, b, x, y],
                    OdpSeg::Cubic(a, b, c, d, x, y) => vec![a, b, c, d, x, y],
                    OdpSeg::Close => vec![-1],
                })
                .collect()
        };
        let got = s[0].path.as_deref().unwrap();
        assert_eq!(got.len(), path.len());
        assert_eq!(
            got.iter().map(|p| (p.fill, p.stroke)).collect::<Vec<_>>(),
            vec![(true, true), (false, true)]
        );
        for (a, b) in pts(got).iter().zip(pts(&path)) {
            assert!((a - b).abs() <= 200, "{a} {b}");
        }
        assert!(s[0].flip_h && !s[0].flip_v);
        assert_eq!(s[1].geometry, "triangle");
        assert!(s[1].flip_v);
        assert!((s[2].x - 4_000_000).abs() < 1000 && (s[2].cx - 1_000_000).abs() < 1000);
        assert!((s[2].cy - 500_000).abs() < 1000);
        assert!(s[2].flip_h && !s[2].flip_v);
        // A turned line is written by its turned ends: a quarter turn makes it upright.
        let mut turned = deck.clone();
        turned.slides[0].shapes = vec![OdpShape {
            rotation: 5_400_000,
            flip_h: false,
            ..deck.slides[0].shapes[2].clone()
        }];
        let back = read_odp_deck(&write_odp_deck(&turned).unwrap()).unwrap();
        let l = &back.slides[0].shapes[0];
        assert!((l.cx - 500_000).abs() < 1000 && (l.cy - 1_000_000).abs() < 1000);
        assert!(l.flip_h);
    }

    #[test]
    fn enhanced_paths_are_read_as_points() {
        let doc = |d: &str| {
            format!(
                r#"<draw:custom-shape svg:x="0cm" svg:y="0cm" svg:width="2cm" svg:height="2cm"><draw:enhanced-geometry svg:viewBox="0 0 100 100" draw:enhanced-path="{d}"/></draw:custom-shape>"#
            )
        };
        let read = |d: &str| {
            let bytes = crate::odp_shapes::tests::odp_package(
                &format!(r#"<draw:page draw:name="p">{}</draw:page>"#, doc(d)),
                &[],
            );
            read_odp_deck(&bytes).unwrap().slides[0].shapes[0]
                .path
                .clone()
        };
        let p = read("M 0 0 L 100 0 100 100 Z N").unwrap();
        assert_eq!(p[0].segs.len(), 4);
        let crate::odp_shapes::OdpSeg::Line(x, y) = p[0].segs[2] else {
            panic!("{p:?}");
        };
        // 2 cm, within unit rounding.
        assert!(
            (x - 720_000).abs() < 200 && (y - 720_000).abs() < 200,
            "{x} {y}"
        );
        // A formula the geometry does not have.
        assert!(read("M ?f0 0 L 100 100 N").is_none());
        // §19.145 `U`: a whole ellipse in four curves from its right end.
        let p = read("U 50 50 50 50 0 360 N").unwrap();
        assert_eq!(p[0].segs.len(), 5, "{p:?}");
    }

    #[test]
    fn the_place_of_the_text_round_trips() {
        let body = r#"<draw:page draw:name="p"><draw:custom-shape svg:x="0cm" svg:y="0cm" svg:width="2cm" svg:height="2cm"><draw:enhanced-geometry svg:viewBox="0 0 100 100" draw:text-areas="25 50 75 100" draw:enhanced-path="M 0 100 L 50 0 100 100 Z N"/></draw:custom-shape></draw:page>"#;
        let deck = read_odp_deck(&crate::odp_shapes::tests::odp_package(body, &[])).unwrap();
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        for d in [&deck, &back] {
            let area = d.slides[0].shapes[0].text_area.unwrap();
            for (v, want) in area.iter().zip([180_000, 360_000, 540_000, 720_000]) {
                assert!((v - want).abs() < 200, "{area:?}");
            }
        }
    }

    #[test]
    fn dashes_and_markers_round_trip() {
        use crate::odp_shapes::{OdpDash, OdpMarker};
        let dash = OdpDash {
            style: "rect".into(),
            dots1: 1,
            dots1_length: 800,
            dots2: 2,
            dots2_length: 100,
            distance: 300,
            foreign: false,
        };
        let arrow = |kind: &str| OdpMarker {
            kind: kind.into(),
            width: 57_150,
            length: 95_250,
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                name: "page1".into(),
                shapes: vec![OdpShape {
                    geometry: "line".into(),
                    cx: 2_540_000,
                    stroke: Paint::Solid("1F3864".into()),
                    stroke_width: Some(19_050),
                    dash: Some(dash.clone()),
                    marker_start: Some(arrow("oval")),
                    marker_end: Some(arrow("stealth")),
                    ..OdpShape::default()
                }],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        let l = &back.slides[0].shapes[0];
        assert_eq!(l.dash.as_ref(), Some(&dash));
        for (got, kind) in [(&l.marker_start, "oval"), (&l.marker_end, "stealth")] {
            let m = got.as_ref().unwrap();
            assert_eq!(m.kind, kind);
            assert!((m.width - 57_150).abs() < 200, "{m:?}");
            assert!((m.length - 95_250).abs() < 1_000, "{m:?}");
        }
    }

    #[test]
    fn shadows_round_trip() {
        use crate::odp_shapes::OdpShadow;
        let shadow = OdpShadow {
            dx: 38_100,
            dy: 38_100,
            color: "000000".into(),
            opacity: 40,
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                name: "page1".into(),
                shapes: vec![OdpShape {
                    geometry: "roundRect".into(),
                    cx: 2_540_000,
                    cy: 1_270_000,
                    fill: Paint::Solid("FFFFFF".into()),
                    stroke: Paint::Solid("A6A6A6".into()),
                    shadow: Some(shadow.clone()),
                    ..OdpShape::default()
                }],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        assert_eq!(back.slides[0].shapes[0].shadow.as_ref(), Some(&shadow));
    }

    // text:a (§6.1.8), presentation:visibility on the page style, draw:g (§10.3.15) in draw:g.
    #[test]
    fn links_hidden_pages_and_groups_round_trip() {
        let run = |text: &str, link: Option<&str>| OdpRun {
            text: text.into(),
            link: link.map(str::to_owned),
            ..OdpRun::default()
        };
        let shape = |x: i64, group: &[u32]| OdpShape {
            geometry: "rect".into(),
            x,
            y: 100_000,
            cx: 400_000,
            cy: 300_000,
            group: group.to_vec(),
            ..OdpShape::default()
        };
        let look = crate::odp_shapes::OdpGroup {
            number: 1,
            name: "A & B".into(),
            alt: ["Khối".into(), "Hai khối".into()],
        };
        let within = |name: &str| crate::odp_shapes::OdpGroup {
            number: 4,
            name: name.into(),
            ..crate::odp_shapes::OdpGroup::default()
        };
        let nested = OdpShape {
            group_looks: vec![within("Inner"), within("Outer")],
            ..shape(508_000, &[4, 4])
        };
        let named = OdpShape {
            group_looks: vec![look.clone()],
            ..shape(127_000, &[1])
        };
        let href = "https://example.com/a?b=1&c=\"2\"";
        let mut linked = shape(0, &[]);
        linked.paragraphs = vec![OdpParagraph {
            runs: vec![
                run("See ", None),
                run("the page", Some(href)),
                run(" or ", None),
                OdpRun {
                    bold: true,
                    ..run("wri", Some("mailto:a@example.com"))
                },
                run("te", Some("mailto:a@example.com")),
            ],
            ..OdpParagraph::default()
        }];
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![
                OdpSlide {
                    name: "page1".into(),
                    // Steps of 10 pt: the reader keeps whole twips.
                    // Two groups next to each other, the first with a group inside.
                    shapes: vec![
                        linked,
                        named,
                        shape(254_000, &[1, 2]),
                        shape(381_000, &[1, 2]),
                        nested,
                        shape(635_000, &[4]),
                        shape(762_000, &[]),
                    ],
                    ..OdpSlide::default()
                },
                OdpSlide {
                    name: "page2".into(),
                    hidden: true,
                    ..OdpSlide::default()
                },
            ],
            ..OdpDeck::default()
        };
        let bytes = write_odp_deck(&deck).unwrap();
        let back = read_odp_deck(&bytes).unwrap();
        assert!(!back.slides[0].hidden);
        assert!(back.slides[1].hidden);
        let runs: Vec<_> = back.slides[0].shapes[0].paragraphs[0]
            .runs
            .iter()
            .map(|r| (r.text.as_str(), r.link.as_deref()))
            .collect();
        assert_eq!(
            runs,
            [
                ("See ", None),
                ("the page", Some(href)),
                (" or ", None),
                ("wri", Some("mailto:a@example.com")),
                ("te", Some("mailto:a@example.com")),
            ]
        );
        let groups: Vec<_> = back.slides[0]
            .shapes
            .iter()
            .map(|s| (s.x, s.group.clone()))
            .collect();
        assert_eq!(back.slides[0].shapes[1].group_looks, [look]);
        let looks = &back.slides[0].shapes[4].group_looks;
        assert_eq!(looks[..], [within("Inner"), within("Outer")]);
        assert_eq!(
            groups,
            [
                (0, vec![]),
                (127_000, vec![1]),
                (254_000, vec![1, 2]),
                (381_000, vec![1, 2]),
                (508_000, vec![4, 4]),
                (635_000, vec![4]),
                (762_000, vec![]),
            ]
        );
    }

    #[test]
    fn transitions_round_trip_on_page_styles() {
        use crate::odp_shapes::OdpTransition;
        let t = OdpTransition {
            smil_type: "barWipe".into(),
            subtype: "topToBottom".into(),
            reverse: true,
            fade_color: None,
            speed: Some("fast".into()),
            advance_after_ms: Some(2500),
            original: None,
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![
                OdpSlide {
                    name: "page1".into(),
                    transition: Some(t.clone()),
                    ..OdpSlide::default()
                },
                OdpSlide {
                    name: "page2".into(),
                    background: Some("FFFFFF".into()),
                    transition: Some(OdpTransition {
                        smil_type: "fade".into(),
                        subtype: "fadeOverColor".into(),
                        fade_color: Some("000000".into()),
                        ..OdpTransition::default()
                    }),
                    ..OdpSlide::default()
                },
            ],
            ..OdpDeck::default()
        };
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        assert_eq!(back.slides[0].transition.as_ref(), Some(&t));
        assert_eq!(back.slides[1].transition, deck.slides[1].transition);
        assert_eq!(back.slides[1].background.as_deref(), Some("FFFFFF"));
    }

    #[test]
    fn entrance_and_exit_effects_round_trip_on_the_page() {
        use crate::{OdpAnim, OdpAnimClass};
        let shape = |x: i64| OdpShape {
            geometry: "rect".into(),
            x,
            y: 100_000,
            cx: 1_000_000,
            cy: 500_000,
            fill: Paint::Solid("4472C4".into()),
            ..OdpShape::default()
        };
        let anim =
            |shapes: Vec<usize>, exit: bool, effect: &str, dir: Option<&str>, trigger: &str| {
                OdpAnim {
                    paragraphs: None,
                    shapes,
                    class: if exit {
                        OdpAnimClass::Exit
                    } else {
                        OdpAnimClass::Entrance
                    },
                    effect: effect.into(),
                    path: None,
                    direction: dir.map(str::to_owned),
                    trigger: trigger.into(),
                    delay_ms: 0,
                    dur_ms: 500,
                    preset: None,
                }
            };
        let mut delayed = anim(vec![2], false, "zoom", None, "after-previous");
        delayed.delay_ms = 250;
        delayed.dur_ms = 1000;
        let animations = vec![
            anim(vec![0], false, "fade", None, "on-click"),
            anim(vec![1], false, "flyIn", Some("l"), "with-previous"),
            delayed,
            anim(vec![0, 1], false, "wipe", Some("r"), "on-click"),
            anim(vec![1], true, "flyIn", Some("b"), "on-click"),
            anim(vec![2], true, "box", Some("in"), "with-previous"),
            anim(vec![0], false, "appear", None, "after-previous"),
            OdpAnim {
                class: OdpAnimClass::Emphasis,
                ..anim(vec![1], false, "spin", Some("cw"), "on-click")
            },
            OdpAnim {
                class: OdpAnimClass::Emphasis,
                ..anim(vec![2], false, "pulse", None, "with-previous")
            },
            OdpAnim {
                class: OdpAnimClass::MotionPath,
                path: Some("M 0 0 L 0.25 0.1".into()),
                ..anim(vec![0], false, "custom", None, "after-previous")
            },
            // Paragraphs of a shape, and calls to a clip.
            OdpAnim {
                paragraphs: Some((1, 1)),
                ..anim(vec![0], false, "fade", None, "on-click")
            },
            OdpAnim {
                paragraphs: Some((0, 1)),
                ..anim(vec![0], false, "wipe", Some("l"), "on-click")
            },
            OdpAnim {
                class: OdpAnimClass::MediaCall,
                dur_ms: 1,
                ..anim(vec![2], false, "mediaStart", None, "with-previous")
            },
            OdpAnim {
                class: OdpAnimClass::MediaCall,
                dur_ms: 1,
                ..anim(vec![2], false, "mediaTogglePause", None, "on-click")
            },
        ];
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                name: "page1".into(),
                shapes: vec![
                    OdpShape {
                        paragraphs: vec![OdpParagraph::default(); 2],
                        ..shape(0)
                    },
                    shape(2_000_000),
                    shape(4_000_000),
                ],
                animations: animations.clone(),
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let back = read_odp_deck(&write_odp_deck(&deck).unwrap()).unwrap();
        assert_eq!(back.slides[0].animations, animations);
    }

    /// Measured: a program drops every shape of a slide when a shape type of one of them comes
    /// without its outline.
    #[test]
    fn shape_types_come_with_their_outline() {
        use crate::odp_shapes::{OdpPath, OdpSeg};
        let of = |geometry: &str, path| OdpShape {
            geometry: geometry.into(),
            cx: 200,
            cy: 100,
            path,
            ..OdpShape::default()
        };
        let line = vec![OdpPath {
            segs: vec![OdpSeg::Move(0, 0), OdpSeg::Line(200, 100), OdpSeg::Close],
            fill: true,
            stroke: true,
        }];
        let round = OdpShape {
            adjust: vec![("adj".into(), 40_000)],
            ..of("roundRect", Some(line.clone()))
        };
        let vacant = OdpShape {
            class: Some("title".into()),
            vacant: true,
            ..of("rect", None)
        };
        let deck = OdpDeck {
            width: 12_192_000,
            height: 6_858_000,
            slides: vec![OdpSlide {
                shapes: vec![of("rect", None), round, of("heart", Some(line)), vacant],
                ..OdpSlide::default()
            }],
            ..OdpDeck::default()
        };
        let odp = write_odp_deck(&deck).unwrap();
        let pkg = OdfPackage::read(&odp).unwrap();
        let xml = String::from_utf8_lossy(pkg.file("content.xml").unwrap());
        assert_eq!(xml.matches("<draw:enhanced-geometry").count(), 3);
        assert_eq!(xml.matches("draw:enhanced-path=").count(), 3);
        let back = &read_odp_deck(&odp).unwrap().slides[0].shapes;
        let list: Vec<_> = back.iter().map(|s| s.geometry.as_str()).collect();
        assert_eq!(list, ["rect", "roundRect", "heart", "rect"]);
        assert_eq!(back[1].adjust, [("adj".to_owned(), 40_000)]);
        assert!(back[3].vacant && !back[0].vacant);
    }
}
