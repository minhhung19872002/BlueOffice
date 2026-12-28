//! `.odt` writer from [`bo_model::Document`].

use crate::dom::escape;
use crate::odt_fields as fields;
use crate::package::{meta_xml, OdfPackage};
use crate::units::{fmt_num, fmt_pt};
use crate::{Result, MIME_ODT};
use bo_model::{
    Alignment, Block, Border, Borders, Document, LineSpacing, PageSetup, ParaProps, RunContent,
    RunProps, StyleKind, TabAlign, TabLeader, TabStop, Table, TableWidth, ThemeFonts, Underline,
    VertAlign,
};
use std::collections::{BTreeMap, HashMap};

/// Namespace declarations shared by the XML streams we write.
pub(crate) const XMLNS: &str = concat!(
    r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" "#,
    r#"xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" "#,
    r#"xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" "#,
    r#"xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" "#,
    r#"xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" "#,
    r#"xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" "#,
    r#"xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" "#,
    r#"xmlns:of="urn:oasis:names:tc:opendocument:xmlns:of:1.2" "#,
    r#"xmlns:number="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" "#,
    r#"xmlns:dc="http://purl.org/dc/elements/1.1/" "#,
    r#"xmlns:meta="urn:oasis:names:tc:opendocument:xmlns:meta:1.0" "#,
    r#"xmlns:xlink="http://www.w3.org/1999/xlink" "#,
    r#"xmlns:loext="urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0" "#,
    r#"xmlns:field="urn:openoffice:names:experimental:ooo-ms-interop:xmlns:field:1.0" "#,
    r#"xmlns:ooow="http://openoffice.org/2004/writer" "#,
    r#"xmlns:bo="urn:bluestar:names:office:xmlns:1.0" "#,
    r#"office:version="1.3""#
);

/// Attributes of `style:paragraph-properties` (ODF 1.3 Part 3, §17.6).
fn para_attrs(p: &ParaProps) -> String {
    let mut a = String::new();
    if p.suppress_line_numbers == Some(true) {
        // §20.335 text:number-lines (ECMA-376 Part 1, §17.3.1.35 suppressLineNumbers)
        a.push_str(r#" text:number-lines="false""#);
    }
    if let Some(al) = p.align {
        // §20.216 fo:text-align
        let v = match al {
            Alignment::Left => "start",
            Alignment::Center => "center",
            Alignment::Right => "end",
            Alignment::Justify | Alignment::Distribute => "justify",
        };
        a.push_str(&format!(r#" fo:text-align="{v}""#));
    }
    let mut len = |name: &str, v: Option<bo_model::Twips>| {
        if let Some(t) = v {
            a.push_str(&format!(r#" {name}="{}""#, fmt_pt(t)));
        }
    };
    len("fo:margin-left", p.indent_left);
    len("fo:margin-right", p.indent_right);
    len("fo:text-indent", p.indent_first_line);
    len("fo:margin-top", p.space_before);
    len("fo:margin-bottom", p.space_after);
    match p.line_spacing {
        // §20.204 fo:line-height (percentage of single spacing)
        Some(LineSpacing::Auto(n)) => a.push_str(&format!(
            r#" fo:line-height="{}%""#,
            fmt_num(f64::from(n) / 2.4, 4)
        )),
        Some(LineSpacing::Exact(t)) => a.push_str(&format!(r#" fo:line-height="{}""#, fmt_pt(t))),
        // §20.317 style:line-height-at-least
        Some(LineSpacing::AtLeast(t)) => {
            a.push_str(&format!(r#" style:line-height-at-least="{}""#, fmt_pt(t)));
        }
        None => {}
    }
    // §17.6: fo:keep-with-next, fo:keep-together (ECMA-376 Part 1, §17.3.1.15, §17.3.1.14)
    for (name, v) in [
        ("fo:keep-with-next", p.keep_next),
        ("fo:keep-together", p.keep_lines),
    ] {
        if let Some(v) = v {
            let v = if v { "always" } else { "auto" };
            a.push_str(&format!(r#" {name}="{v}""#));
        }
    }
    if let Some(w) = p.widow_control {
        // §20.228 fo:widows, §20.214 fo:orphans (ECMA-376 Part 1, §17.3.1.44 widowControl)
        let n = if w { 2 } else { 0 };
        a.push_str(&format!(r#" fo:widows="{n}" fo:orphans="{n}""#));
    }
    if let Some(b) = p.bidi {
        // §20.404 style:writing-mode (ECMA-376 Part 1, §17.3.1.6 bidi)
        a.push_str(if b {
            r#" style:writing-mode="rl-tb""#
        } else {
            r#" style:writing-mode="lr-tb""#
        });
    }
    if let Some(c) = p.contextual_spacing {
        // ECMA-376 Part 1, §17.3.1.9 contextualSpacing; ODF 1.3 has no attribute of its own.
        a.push_str(&format!(r#" loext:contextual-spacing="{c}""#));
    }
    if let Some(b) = p.page_break_before {
        // §20.186 fo:break-before
        a.push_str(if b {
            r#" fo:break-before="page""#
        } else {
            r#" fo:break-before="auto""#
        });
    }
    if let Some(c) = p.shading {
        // §20.175 fo:background-color
        a.push_str(&format!(r##" fo:background-color="#{}""##, c.to_hex()));
    }
    if let Some(b) = &p.borders {
        // §20.176 fo:border-*, §20.218 fo:padding-* (the border's distance from the text);
        // §20.315 style:join-border: paragraphs with the same borders share one box.
        let sides = [
            ("top", b.top.as_ref()),
            ("bottom", b.bottom.as_ref()),
            ("left", b.left.as_ref()),
            ("right", b.right.as_ref()),
        ];
        for (side, border) in sides {
            a.push_str(&format!(r#" fo:border-{side}="{}""#, border_value(border)));
            if let Some(x) = border.filter(|x| x.is_visible()) {
                a.push_str(&format!(r#" fo:padding-{side}="{}pt""#, x.space));
            }
        }
        a.push_str(r#" style:join-border="true""#);
    }
    a
}

/// §20.195 fo:hyphenate (a text property) of a paragraph (ECMA-376 Part 1, §17.3.1.34
/// suppressAutoHyphens).
fn hyphenate(p: &ParaProps) -> String {
    p.suppress_auto_hyphens
        .map(|s| format!(r#" fo:hyphenate="{}""#, !s))
        .unwrap_or_default()
}

/// `p`'s tab stops as ODF counts them: from the paragraph's indent, not from the margin.
fn relative_tabs(p: &ParaProps) -> Vec<TabStop> {
    let left = p.indent_left.unwrap_or_default();
    p.tabs
        .iter()
        .flatten()
        .filter(|t| !matches!(t.align, TabAlign::Clear | TabAlign::Bar))
        .map(|t| TabStop {
            pos: bo_model::Twips(t.pos.0 - left.0),
            ..*t
        })
        .collect()
}

/// The [`relative_tabs`] of `eff` when they are not those of the style below it.
fn written_tabs(eff: &ParaProps, base: &ParaProps) -> Option<Vec<TabStop>> {
    let (tabs, of_base) = (relative_tabs(eff), relative_tabs(base));
    (tabs != of_base).then_some(tabs)
}

/// `style:tab-stops` (ODF 1.3 Part 3, §17.7, §17.8) of [`written_tabs`]: they replace all the
/// tab stops of the parent style.
fn tab_stops(tabs: Option<&Vec<TabStop>>) -> String {
    let Some(tabs) = tabs else {
        return String::new();
    };
    let mut out = String::from("<style:tab-stops>");
    for t in tabs {
        let kind = match t.align {
            TabAlign::Center => r#" style:type="center""#,
            TabAlign::Right => r#" style:type="right""#,
            TabAlign::Decimal => r#" style:type="char" style:char=".""#,
            TabAlign::Left | TabAlign::Bar | TabAlign::Clear => "",
        };
        let leader = match t.leader {
            TabLeader::None => "",
            TabLeader::Dot => r#" style:leader-style="dotted" style:leader-text=".""#,
            TabLeader::Hyphen => r#" style:leader-style="dash" style:leader-text="-""#,
            TabLeader::Underscore => r#" style:leader-style="solid" style:leader-text="_""#,
        };
        out.push_str(&format!(
            r#"<style:tab-stop style:position="{}"{kind}{leader}/>"#,
            fmt_pt(t.pos)
        ));
    }
    out.push_str("</style:tab-stops>");
    out
}

/// The Latin font `r` is drawn with: ODF has no theme, a theme font (ECMA-376 Part 1,
/// §17.3.2.26, §17.18.96) is written with its real name.
fn real_font(r: &RunProps, fonts: &ThemeFonts) -> Option<String> {
    r.theme_ascii
        .as_deref()
        .and_then(|t| fonts.resolve(t))
        .map(str::to_owned)
        .or_else(|| r.font.clone())
}

/// `r` with the real names of its Latin, East Asian and complex script fonts ([`real_font`]).
fn with_real_fonts(r: &RunProps, fonts: &ThemeFonts) -> RunProps {
    let real = |theme: &Option<String>, name: &Option<String>| {
        theme
            .as_deref()
            .and_then(|t| fonts.resolve(t))
            .map(str::to_owned)
            .or_else(|| name.clone())
    };
    RunProps {
        font: real_font(r, fonts),
        font_east_asia: real(&r.theme_east_asia, &r.font_east_asia),
        font_cs: real(&r.theme_cs, &r.font_cs),
        theme_ascii: None,
        theme_east_asia: None,
        theme_cs: None,
        ..r.clone()
    }
}

/// `fo:language`, `fo:script` and `fo:country` (§20.202, §20.222, §20.188) of a language tag
/// (`vi-VN`, `zh-Hant-TW`), with the suffix of the script the text is in (§20.302…).
fn language_attrs(tag: &str, suffix: &str) -> String {
    let ns = if suffix.is_empty() { "fo" } else { "style" };
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or_default();
    if !(2..=8).contains(&language.len()) || !language.bytes().all(|b| b.is_ascii_alphabetic()) {
        return String::new();
    }
    let (mut script, mut country) = (None, None);
    for p in parts {
        match p.len() {
            4 if country.is_none() && p.bytes().all(|b| b.is_ascii_alphabetic()) => {
                script = Some(p);
            }
            2 | 3 if country.is_none() && p.bytes().all(|b| b.is_ascii_alphanumeric()) => {
                country = Some(p);
            }
            // Variants and extensions have no attribute of their own.
            _ => {}
        }
    }
    let mut a = format!(r#" {ns}:language{suffix}="{language}""#);
    if let Some(s) = script {
        a.push_str(&format!(r#" {ns}:script{suffix}="{s}""#));
    }
    a.push_str(&format!(
        r#" {ns}:country{suffix}="{}""#,
        country.unwrap_or("none")
    ));
    a
}

/// §20.390 style:text-underline-style, §20.391 type, §20.392 width and §20.389 mode of an
/// underline (ECMA-376 Part 1, §17.18.99); each kind has its own combination.
pub(crate) const UNDERLINES: &[(Underline, &str, &str, &str, bool)] = &[
    (Underline::Single, "solid", "single", "auto", false),
    (Underline::Double, "solid", "double", "auto", false),
    (Underline::Thick, "solid", "single", "bold", false),
    (Underline::Words, "solid", "single", "auto", true),
    (Underline::Dotted, "dotted", "single", "auto", false),
    (Underline::DottedHeavy, "dotted", "single", "bold", false),
    (Underline::Dash, "dash", "single", "auto", false),
    (Underline::DashedHeavy, "dash", "single", "bold", false),
    (Underline::DashLong, "long-dash", "single", "auto", false),
    (
        Underline::DashLongHeavy,
        "long-dash",
        "single",
        "bold",
        false,
    ),
    (Underline::DotDash, "dot-dash", "single", "auto", false),
    (Underline::DashDotHeavy, "dot-dash", "single", "bold", false),
    (
        Underline::DotDotDash,
        "dot-dot-dash",
        "single",
        "auto",
        false,
    ),
    (
        Underline::DashDotDotHeavy,
        "dot-dot-dash",
        "single",
        "bold",
        false,
    ),
    (Underline::Wave, "wave", "single", "auto", false),
    (Underline::WavyHeavy, "wave", "single", "bold", false),
    (Underline::WavyDouble, "wave", "double", "auto", false),
];

/// Attributes of `style:text-properties` (ODF 1.3 Part 3, §17.10).
fn text_attrs(r: &RunProps) -> String {
    let mut a = String::new();
    if let Some(f) = &r.font {
        // §20.282 style:font-name → style:font-face in office:font-face-decls
        a.push_str(&format!(
            r#" style:font-name="{}" style:font-name-asian="{}" style:font-name-complex="{}""#,
            escape(f),
            escape(r.font_east_asia.as_ref().unwrap_or(f)),
            escape(r.font_cs.as_ref().unwrap_or(f))
        ));
    } else {
        // §20.278 style:font-name-asian, §20.279 style:font-name-complex
        for (name, f) in [("asian", &r.font_east_asia), ("complex", &r.font_cs)] {
            if let Some(f) = f {
                a.push_str(&format!(r#" style:font-name-{name}="{}""#, escape(f)));
            }
        }
    }
    if let Some(l) = &r.lang {
        for (tag, suffix) in [
            (&l.val, ""),
            (&l.east_asia, "-asian"),
            (&l.bidi, "-complex"),
        ] {
            if let Some(tag) = tag {
                a.push_str(&language_attrs(tag, suffix));
            }
        }
    }
    if let Some(s) = r.size {
        // §20.187 fo:font-size
        let pt = fmt_num(f64::from(s.0) / 2.0, 1);
        a.push_str(&format!(
            r#" fo:font-size="{pt}pt" style:font-size-asian="{pt}pt" style:font-size-complex="{pt}pt""#
        ));
    }
    if let Some(b) = r.bold {
        // §20.190 fo:font-weight
        let v = if b { "bold" } else { "normal" };
        a.push_str(&format!(
            r#" fo:font-weight="{v}" style:font-weight-asian="{v}" style:font-weight-complex="{v}""#
        ));
    }
    if let Some(i) = r.italic {
        // §20.188 fo:font-style
        let v = if i { "italic" } else { "normal" };
        a.push_str(&format!(
            r#" fo:font-style="{v}" style:font-style-asian="{v}" style:font-style-complex="{v}""#
        ));
    }
    if let Some(u) = r.underline {
        match UNDERLINES.iter().find(|k| k.0 == u) {
            None => a.push_str(r#" style:text-underline-style="none""#),
            Some((_, style, kind, width, words)) => {
                a.push_str(&format!(
                    r#" style:text-underline-style="{style}" style:text-underline-type="{kind}" style:text-underline-width="{width}""#
                ));
                if *words {
                    a.push_str(r#" style:text-underline-mode="skip-white-space""#);
                }
                // §20.388 style:text-underline-color
                match r.underline_color {
                    Some(c) => {
                        a.push_str(&format!(
                            r##" style:text-underline-color="#{}""##,
                            c.to_hex()
                        ));
                    }
                    None => a.push_str(r#" style:text-underline-color="font-color""#),
                }
            }
        }
    }
    match (r.strike, r.double_strike) {
        // §20.373 style:text-line-through-style, §20.376 style:text-line-through-type
        (_, Some(true)) => a.push_str(
            r#" style:text-line-through-style="solid" style:text-line-through-type="double""#,
        ),
        (Some(true), _) => a.push_str(
            r#" style:text-line-through-style="solid" style:text-line-through-type="single""#,
        ),
        (_, Some(false)) => a.push_str(
            r#" style:text-line-through-style="none" style:text-line-through-type="none""#,
        ),
        (Some(false), None) => a.push_str(r#" style:text-line-through-style="none""#),
        (None, None) => {}
    }
    if let Some(s) = r.spacing {
        // §20.203 fo:letter-spacing
        a.push_str(&format!(r#" fo:letter-spacing="{}""#, fmt_pt(s)));
    }
    if let Some(k) = r.kern {
        // §20.316 style:letter-kerning (ECMA-376 Part 1, §17.3.2.19 kern: from a size on)
        a.push_str(&format!(r#" style:letter-kerning="{}""#, k.0 > 0));
    }
    if let Some(s) = r.scale.filter(|s| *s > 0) {
        // §20.387 style:text-scale
        a.push_str(&format!(r#" style:text-scale="{s}%""#));
    }
    if let Some(on) = r.no_proof {
        // ODF tells the checker nothing: named for the way back.
        a.push_str(&format!(r#" bo:no-proof="{on}""#));
    }
    if let Some(e) = &r.effects {
        // Ligatures and digits of the font ([MS-DOCX] §2.6.1), which ODF has no attribute for.
        for (n, v) in [
            ("ligatures", &e.ligatures),
            ("num-form", &e.num_form),
            ("num-spacing", &e.num_spacing),
        ] {
            if let Some(v) = v {
                a.push_str(&format!(r#" bo:{n}="{}""#, escape(v)));
            }
        }
        if let Some(c) = e.contextual_alternates {
            a.push_str(&format!(r#" bo:contextual-alternates="{c}""#));
        }
        if let Some(sets) = &e.stylistic_sets {
            let sets: Vec<String> = sets.iter().map(u8::to_string).collect();
            a.push_str(&format!(r#" bo:stylistic-sets="{}""#, sets.join(" ")));
        }
    }
    if let Some(h) = r.hidden {
        // §20.427 text:display
        a.push_str(if h {
            r#" text:display="none""#
        } else {
            r#" text:display="true""#
        });
    }
    if let Some(o) = r.outline {
        // §20.378 style:text-outline
        a.push_str(&format!(r#" style:text-outline="{o}""#));
    }
    if let Some(s) = r.shadow {
        // §20.226 fo:text-shadow
        a.push_str(if s {
            r#" fo:text-shadow="1pt 1pt""#
        } else {
            r#" fo:text-shadow="none""#
        });
    }
    if r.emboss.is_some() || r.imprint.is_some() {
        // §20.283 style:font-relief
        let v = match (r.emboss, r.imprint) {
            (Some(true), _) => "embossed",
            (_, Some(true)) => "engraved",
            _ => "none",
        };
        a.push_str(&format!(r#" style:font-relief="{v}""#));
    }
    if let Some(c) = r.caps {
        // fo:text-transform
        let v = if c { "uppercase" } else { "none" };
        a.push_str(&format!(r#" fo:text-transform="{v}""#));
    }
    if let Some(c) = r.small_caps {
        // §20.189 fo:font-variant
        let v = if c { "small-caps" } else { "normal" };
        a.push_str(&format!(r#" fo:font-variant="{v}""#));
    }
    if let Some(v) = r.vert_align {
        // §20.394 style:text-position: the shift and the size of the raised or lowered text
        a.push_str(match v {
            VertAlign::Superscript => r#" style:text-position="super 66%""#,
            VertAlign::Subscript => r#" style:text-position="sub 66%""#,
            VertAlign::Baseline => r#" style:text-position="0% 100%""#,
        });
    } else if let (Some(p), Some(size)) = (r.position, r.size.filter(|s| s.0 > 0)) {
        // ECMA-376 Part 1, §17.3.2.24 position: a shift at full size, in percent of it.
        a.push_str(&format!(
            r#" style:text-position="{}% 100%""#,
            fmt_num(f64::from(p) * 100.0 / f64::from(size.0), 2)
        ));
    }
    if let Some(c) = r.highlight.or(r.shading) {
        // §20.175 fo:background-color
        a.push_str(&format!(r##" fo:background-color="#{}""##, c.to_hex()));
    }
    if let Some(c) = r.color {
        // §20.180 fo:color
        a.push_str(&format!(
            r##" fo:color="#{:02x}{:02x}{:02x}""##,
            c.r, c.g, c.b
        ));
    }
    a
}

/// `style:page-layout-properties` (§17.2). With a header (footer) the page margin is the
/// header (footer) distance from the edge and the header area reaches down to the body's
/// top margin (§17.5 style:header-footer-properties fo:min-height), so the body starts
/// where it does in the source unless the header is taller.
fn page_layout(
    name: &str,
    doc: &Document,
    sec: &bo_model::Section,
    header: bool,
    footer: bool,
) -> String {
    let p = &framed_page(doc, sec);
    let borders = sec.page_borders.as_ref();
    let orientation = if p.width > p.height {
        "landscape"
    } else {
        "portrait"
    };
    let top = if header {
        bo_model::Twips(p.header.0.clamp(0, p.margin_top.0.max(0)))
    } else {
        p.margin_top
    };
    let bottom = if footer {
        bo_model::Twips(p.footer.0.clamp(0, p.margin_bottom.0.max(0)))
    } else {
        p.margin_bottom
    };
    let area = |tag: &str, on: bool, room: i32| {
        if on {
            format!(
                r#"<style:{tag}><style:header-footer-properties fo:min-height="{}" fo:margin-left="0pt" fo:margin-right="0pt" style:dynamic-spacing="false"/></style:{tag}>"#,
                fmt_pt(bo_model::Twips(room.max(0)))
            )
        } else {
            String::new()
        }
    };
    // Page borders (§20.176 fo:border-*, §20.218 fo:padding-* of the page layout) sit
    // between the page margin and the text: the margin shrinks by the border and its distance
    // from the text so the text stays in place.
    let mut margins = [top, bottom, p.margin_left, p.margin_right];
    let mut border_attrs = String::new();
    // §20.314 style:num-format of the page numbers (ECMA-376 Part 1, §17.6.12 pgNumType fmt).
    let fmt = match sec.layout.page_number_format {
        bo_model::PageNumberFormat::LowerLetter => "a",
        bo_model::PageNumberFormat::UpperLetter => "A",
        bo_model::PageNumberFormat::LowerRoman => "i",
        bo_model::PageNumberFormat::UpperRoman => "I",
        bo_model::PageNumberFormat::Decimal | bo_model::PageNumberFormat::NumberInDash => "",
    };
    if !fmt.is_empty() {
        border_attrs.push_str(&format!(r#" style:num-format="{fmt}""#));
    }
    if let Some(d) = sec.text_direction {
        // §20.404.3 style:writing-mode
        border_attrs.push_str(cell_direction(d));
    }
    if sec.layout.gutter.0 != 0 {
        // ODF has no gutter: it is part of the margin, and named for the way back.
        let side = if gutter_at_top(doc) { "top" } else { "left" };
        border_attrs.push_str(&format!(
            r#" bo:gutter="{}" bo:gutter-side="{side}""#,
            fmt_pt(sec.layout.gutter)
        ));
    }
    if let Some(c) = doc
        .design
        .background
        .filter(|_| doc.design.display_background_shape)
    {
        // §20.175 fo:background-color
        border_attrs.push_str(&format!(r##" fo:background-color="#{}""##, c.to_hex()));
    }
    if let Some(b) = borders {
        if b.offset_from_page {
            border_attrs.push_str(r#" bo:border-offset="page""#);
        }
        if b.display != bo_model::PageBorderDisplay::AllPages {
            border_attrs.push_str(&format!(r#" bo:border-display="{}""#, b.display.as_str()));
        }
        if b.behind {
            border_attrs.push_str(r#" bo:border-behind="true""#);
        }
        let edges = [
            b.top.as_ref(),
            b.bottom.as_ref(),
            b.left.as_ref(),
            b.right.as_ref(),
        ];
        for ((side, edge), margin) in ["top", "bottom", "left", "right"]
            .into_iter()
            .zip(edges)
            .zip(margins.iter_mut())
        {
            let Some(e) = edge.filter(|e| e.line.is_visible()) else {
                continue;
            };
            let width = i32::try_from(e.line.size * 5 / 2).unwrap_or(0);
            let space = i32::try_from(e.line.space * 20).unwrap_or(0);
            let pad = if b.offset_from_page {
                margin.0 - space - width
            } else {
                space
            }
            .clamp(0, (margin.0 - width).max(0));
            *margin = bo_model::Twips((margin.0 - pad - width).max(0));
            if border_style(&e.line) != e.line.style {
                // A line or picture ODF does not have: named for the way back.
                border_attrs.push_str(&format!(
                    r#" bo:border-{side}-style="{}""#,
                    escape(&e.line.style)
                ));
            }
            border_attrs.push_str(&format!(
                r#" fo:border-{side}="{}" fo:padding-{side}="{}""#,
                border_value(Some(&e.line)),
                fmt_pt(bo_model::Twips(pad))
            ));
        }
    }
    // §19.509 style:page-usage: left and right margins change places on facing pages.
    let usage = if doc.pages.mirror_margins {
        r#" style:page-usage="mirrored""#
    } else {
        ""
    };
    format!(
        r#"<style:page-layout style:name="{name}"{usage}><style:page-layout-properties fo:page-width="{}" fo:page-height="{}" style:print-orientation="{orientation}" fo:margin-top="{}" fo:margin-bottom="{}" fo:margin-left="{}" fo:margin-right="{}"{border_attrs}>{}</style:page-layout-properties>{}{}</style:page-layout>"#,
        fmt_pt(p.width),
        fmt_pt(p.height),
        fmt_pt(margins[0]),
        fmt_pt(margins[1]),
        fmt_pt(margins[2]),
        fmt_pt(margins[3]),
        columns_xml(&sec.columns),
        area("header-style", header, p.margin_top.0 - top.0),
        area("footer-style", footer, p.margin_bottom.0 - bottom.0),
    )
}

fn gutter_at_top(doc: &Document) -> bool {
    doc.pages.gutter_at_top && !doc.pages.mirror_margins
}

/// The page with the gutter (ECMA-376 Part 1, §17.6.11 pgMar `w:gutter`) in its margin.
fn framed_page(doc: &Document, sec: &bo_model::Section) -> PageSetup {
    let mut p = sec.page;
    let margin = if gutter_at_top(doc) {
        &mut p.margin_top
    } else {
        &mut p.margin_left
    };
    margin.0 = margin.0.saturating_add(sec.layout.gutter.0);
    p
}

/// Width between the margins of a page of `sec`.
fn text_width(doc: &Document, sec: &bo_model::Section) -> i32 {
    let p = framed_page(doc, sec);
    (p.width.0 - p.margin_left.0 - p.margin_right.0).max(0)
}

/// Whether `sec` starts on the page of `prev` (ECMA-376 Part 1, §17.18.77 continuous) with the
/// same page, borders, headers and footers (its own or none, §17.10.5 inherited): only its
/// columns may differ.
fn continues_page(prev: &bo_model::Section, sec: &bo_model::Section) -> bool {
    let none = bo_model::HeaderFooter::default();
    sec.break_type == bo_model::SectionBreak::Continuous
        && sec.page == prev.page
        && sec.page_borders == prev.page_borders
        && (sec.headers == prev.headers || sec.headers == none)
        && (sec.footers == prev.footers || sec.footers == none)
        && sec.title_page == prev.title_page
        && sec.text_direction == prev.text_direction
}

/// Per section, whether its first page has a master page of its own: a different first page
/// (ECMA-376 Part 1, §17.10.6 titlePg) with a header or footer to show, now or from an earlier
/// section. It is followed by the section's master page (ODF 1.3 Part 3, §19.402
/// style:next-style-name); the reference refuses a file with `style:header-first` (observed).
fn first_page_masters(doc: &Document) -> Vec<bool> {
    let mut any = false;
    (doc.sections.iter().enumerate())
        .map(|(i, s)| {
            any |= [&s.headers, &s.footers]
                .iter()
                .any(|x| x.default.is_some() || x.even.is_some() || x.first.is_some());
            s.title_page && any && !(i > 0 && continues_page(&doc.sections[i - 1], s))
        })
        .collect()
}

/// `style:columns` (ODF 1.3 Part 3, §17.12) of the section's text columns (ECMA-376 Part 1,
/// §17.6.4 cols): count and gap, `style:column-sep` for `w:sep`, and one `style:column`
/// per column of its own width (§17.6.3 col; `style:rel-width` in twips, indents half the
/// gaps on each side).
fn columns_xml(c: &bo_model::Columns) -> String {
    let count = if c.cols.len() > 1 {
        c.cols.len()
    } else {
        usize::from(c.count)
    };
    if count <= 1 {
        return String::new();
    }
    let mut out = format!(
        r#"<style:columns fo:column-count="{count}" fo:column-gap="{}">"#,
        fmt_pt(c.space)
    );
    if c.separator {
        out.push_str(
            r##"<style:column-sep style:style="solid" style:width="0.5pt" style:height="100%" style:color="#000000"/>"##,
        );
    }
    if c.cols.len() > 1 {
        let n = c.cols.len();
        for (i, d) in c.cols.iter().enumerate() {
            let start = if i == 0 { 0 } else { c.cols[i - 1].space.0 / 2 };
            let end = if i + 1 == n {
                0
            } else {
                d.space.0 - d.space.0 / 2
            };
            out.push_str(&format!(
                r#"<style:column style:rel-width="{}*" fo:start-indent="{}" fo:end-indent="{}"/>"#,
                (d.width.0 + start + end).max(1),
                fmt_pt(bo_model::Twips(start)),
                fmt_pt(bo_model::Twips(end))
            ));
        }
    }
    out.push_str("</style:columns>");
    out
}

fn font_decls(fonts: &[String]) -> String {
    let mut s = String::from("<office:font-face-decls>");
    for f in fonts {
        s.push_str(&format!(
            r#"<style:font-face style:name="{0}" svg:font-family="&apos;{0}&apos;"/>"#,
            escape(f)
        ));
    }
    s.push_str("</office:font-face-decls>");
    s
}

/// DrawingML preset geometries (ECMA-376 Part 1, §20.1.10.56 `ST_ShapeType`) and the
/// matching `draw:type` of an enhanced geometry (ODF 1.3 Part 3, §19.167); other presets
/// are written as rectangles.
pub(crate) const PRESETS: &[(&str, &str)] = &[
    ("rect", "rectangle"),
    ("roundRect", "round-rectangle"),
    ("ellipse", "ellipse"),
    ("triangle", "isosceles-triangle"),
    ("rtTriangle", "right-triangle"),
    ("diamond", "diamond"),
    ("parallelogram", "parallelogram"),
    ("trapezoid", "trapezoid"),
    ("pentagon", "pentagon"),
    ("hexagon", "hexagon"),
    ("octagon", "octagon"),
    ("star5", "star5"),
    ("star4", "star4"),
    ("star8", "star8"),
    ("rightArrow", "right-arrow"),
    ("leftArrow", "left-arrow"),
    ("upArrow", "up-arrow"),
    ("downArrow", "down-arrow"),
    ("leftRightArrow", "left-right-arrow"),
    ("upDownArrow", "up-down-arrow"),
    ("chevron", "chevron"),
    ("homePlate", "pentagon-right"),
    ("can", "can"),
    ("cube", "cube"),
    ("heart", "heart"),
    ("sun", "sun"),
    ("moon", "moon"),
    ("smileyFace", "smiley"),
    ("donut", "ring"),
    ("plus", "cross"),
    ("flowChartProcess", "flowchart-process"),
    ("flowChartDecision", "flowchart-decision"),
    ("flowChartTerminator", "flowchart-terminator"),
    ("wedgeRectCallout", "rectangular-callout"),
    ("wedgeRoundRectCallout", "round-rectangular-callout"),
    ("wedgeEllipseCallout", "round-callout"),
    ("cloudCallout", "cloud-callout"),
    ("flowChartAlternateProcess", "flowchart-alternate-process"),
    ("flowChartPredefinedProcess", "flowchart-predefined-process"),
    ("flowChartInternalStorage", "flowchart-internal-storage"),
    ("flowChartDocument", "flowchart-document"),
    ("flowChartMultidocument", "flowchart-multidocument"),
    ("flowChartPreparation", "flowchart-preparation"),
    ("flowChartManualInput", "flowchart-manual-input"),
    ("flowChartManualOperation", "flowchart-manual-operation"),
    ("flowChartConnector", "flowchart-connector"),
    ("flowChartOffpageConnector", "flowchart-off-page-connector"),
    ("flowChartPunchedCard", "flowchart-card"),
    ("flowChartPunchedTape", "flowchart-punched-tape"),
    ("flowChartSummingJunction", "flowchart-summing-junction"),
    ("flowChartOr", "flowchart-or"),
    ("flowChartCollate", "flowchart-collate"),
    ("flowChartSort", "flowchart-sort"),
    ("flowChartExtract", "flowchart-extract"),
    ("flowChartMerge", "flowchart-merge"),
    ("flowChartOnlineStorage", "flowchart-stored-data"),
    ("flowChartDelay", "flowchart-delay"),
    ("flowChartMagneticTape", "flowchart-sequential-access"),
    ("flowChartMagneticDisk", "flowchart-magnetic-disk"),
    ("flowChartMagneticDrum", "flowchart-direct-access-storage"),
    ("flowChartDisplay", "flowchart-display"),
    ("flowChartInputOutput", "flowchart-data"),
    ("blockArc", "block-arc"),
    ("foldedCorner", "paper"),
    ("noSmoking", "forbidden"),
    ("lightningBolt", "lightning"),
    ("star6", "star6"),
    ("star12", "star12"),
    ("star24", "star24"),
    ("irregularSeal1", "bang"),
    ("verticalScroll", "vertical-scroll"),
    ("horizontalScroll", "horizontal-scroll"),
    ("wave", "wave"),
    ("doubleWave", "doublewave"),
    ("quadArrow", "quad-arrow"),
    ("notchedRightArrow", "notched-right-arrow"),
    ("stripedRightArrow", "striped-right-arrow"),
    ("circularArrow", "circular-arrow"),
    ("leftBracket", "left-bracket"),
    ("rightBracket", "right-bracket"),
    ("leftBrace", "left-brace"),
    ("rightBrace", "right-brace"),
    ("bracketPair", "bracket-pair"),
    ("bracePair", "brace-pair"),
    ("bevel", "quad-bevel"),
    ("cloud", "cloud"),
];

/// `style:num-format` (ODF 1.3 Part 3, §19.500) of a number format; formats ODF has no
/// value for are written as decimal.
fn num_format(f: &bo_model::NumFormat) -> &'static str {
    match f {
        bo_model::NumFormat::LowerLetter => "a",
        bo_model::NumFormat::UpperLetter => "A",
        bo_model::NumFormat::LowerRoman => "i",
        bo_model::NumFormat::UpperRoman => "I",
        bo_model::NumFormat::None => "",
        _ => "1",
    }
}

/// `text:linenumbering-configuration` (ODF 1.3 Part 3, §16.31) of a section's line numbering
/// (ECMA-376 Part 1, §17.6.8 lnNumType): every `count_by`-th line, `distance` from the text,
/// restarting on each page (`newPage`) or running on; empty lines count, as in a word
/// processing page.
fn linenumbering_configuration(l: &bo_model::LineNumbering) -> String {
    let offset = l
        .distance
        .map(|d| format!(r#" text:offset="{}""#, fmt_pt(d)))
        .unwrap_or_default();
    format!(
        r#"<text:linenumbering-configuration text:number-lines="true" style:num-format="1" text:number-position="left" text:increment="{}"{offset} text:count-empty-lines="true" text:count-in-text-boxes="false" text:restart-on-page="{}"/>"#,
        l.count_by.max(1),
        l.restart == bo_model::LineNumberRestart::NewPage
    )
}

/// `text:notes-configuration` (§16.29) of footnotes or endnotes: format, start and restart.
fn notes_configuration(class: &str, p: &bo_model::NoteProps) -> String {
    let mut attrs = String::new();
    if let Some(f) = &p.fmt {
        attrs.push_str(&format!(r#" style:num-format="{}""#, num_format(f)));
    }
    if let Some(start) = p.start {
        // §19.811.3: the offset from the first number (0 = starts at 1).
        attrs.push_str(&format!(
            r#" text:start-value="{}""#,
            start.saturating_sub(1)
        ));
    }
    if let Some(r) = &p.restart {
        let at = match r {
            bo_model::NoteRestart::Continuous => "document",
            bo_model::NoteRestart::EachSect => "chapter",
            bo_model::NoteRestart::EachPage => "page",
        };
        attrs.push_str(&format!(r#" text:start-numbering-at="{at}""#));
    }
    if attrs.is_empty() {
        return String::new();
    }
    format!(r#"<text:notes-configuration text:note-class="{class}"{attrs}/>"#)
}

/// One inline atom of a paragraph.
enum Atom<'a> {
    Char(char),
    Tab,
    LineBreak,
    Run(&'a RunProps),
    Image(&'a bo_model::Image),
    /// A field: its start tag, element name and cached text.
    Field(String, &'static str, &'a str),
    /// A written `text:note`.
    Note(&'a str),
    /// A mark of a field ([`crate::odt_fields`]).
    Mark(String),
    /// The start or end tag of a content control: no span or link is open across it.
    Control(String),
    /// An equation (ECMA-376 Part 1, §22.1.2.77 oMath) and the size of its text.
    Math(&'a str, bo_model::HalfPoints),
    /// A phonetic guide.
    Ruby(crate::odt_objects::Ruby),
    /// A shape with its written text.
    Shape(&'a bo_model::Image, &'a str),
    /// A group of shapes with each shape's written text.
    Group(
        &'a bo_model::Image,
        &'a [crate::group::Member],
        &'a [String],
    ),
}

/// Pictures written to the package (`Pictures/…`) and the frames' graphic styles.
#[derive(Default)]
pub(crate) struct Pictures<'a> {
    media: Option<&'a BTreeMap<String, std::sync::Arc<Vec<u8>>>>,
    /// Media part name → (package path, media type).
    written: HashMap<String, (String, &'static str)>,
    /// Package entries in write order.
    files: Vec<(String, &'static str, Vec<u8>)>,
    /// Graphic style attributes → style name.
    styles: HashMap<String, String>,
    /// `style:style` elements of the graphic family.
    xml: String,
    frames: usize,
    /// Formula and chart objects written (`Object 1/`…).
    objects: usize,
    /// Charts by the media part of their frame.
    charts: Option<&'a BTreeMap<String, crate::OdpChart>>,
    /// Prefix of the style names (`M` for headers and footers, in styles.xml).
    prefix: &'static str,
}

/// Media type of a picture by its extension (ODF 1.3 Part 2, §4.3 manifest:media-type).
fn picture_type(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "emf" => "image/x-emf",
        "wmf" => "image/x-wmf",
        _ => return None,
    })
}

impl Pictures<'_> {
    /// `draw:frame` with a `draw:image` (ODF 1.3 Part 3, §10.4.2, §10.4.4) for a picture whose
    /// bytes are in the document; shapes, text boxes and embedded objects are not written.
    /// The automatic graphic style with these `style:graphic-properties` attributes.
    fn graphic_style(&mut self, g: String) -> String {
        if let Some(name) = self.styles.get(&g) {
            return name.clone();
        }
        let name = format!("{}fr{}", self.prefix, self.styles.len() + 1);
        self.xml.push_str(&format!(
            r#"<style:style style:name="{name}" style:family="graphic"><style:graphic-properties{g}/></style:style>"#
        ));
        self.styles.insert(g, name.clone());
        name
    }

    /// A shape or text box (ODF 1.3 Part 3, §10.6.1 draw:custom-shape, §10.4.3 draw:text-box)
    /// with its already written text: a rectangle holding text is a frame with a text box,
    /// any other shape a custom shape of the matching preset type.
    fn shape(&mut self, out: &mut String, img: &bo_model::Image, text: &str) {
        let Some(shape) = &img.shape else {
            return;
        };
        let (g, place) = placement(img);
        // In a custom shape the description comes before the text (§10.6.1), in a frame after.
        let desc = description(img);
        self.shape_at(
            out,
            shape,
            (img.width, img.height),
            (g, place),
            (text, &desc),
            false,
        );
    }

    /// A group of shapes (ODF 1.3 Part 3, §10.3.15 draw:g): the group carries the anchor and
    /// wrap, its shapes are placed by `svg:x` / `svg:y` from the anchor (§19.573, §19.575).
    fn group(
        &mut self,
        out: &mut String,
        img: &bo_model::Image,
        members: &[crate::group::Member],
        texts: &[String],
    ) {
        let (g, _) = placement(img);
        let (ox, oy, anchor) = match &img.anchor {
            Some(a) => (a.x.0, a.y.0, "paragraph"),
            None => (0, 0, "as-char"),
        };
        self.frames += 1;
        let style = self.graphic_style(g);
        out.push_str(&format!(
            r#"<draw:g draw:style-name="{style}" draw:name="Group {}" text:anchor-type="{anchor}" draw:z-index="{}">"#,
            self.frames,
            self.frames - 1
        ));
        let emu = |v: i64| format!("{}pt", fmt_num(v as f64 / 12_700.0, 3));
        for (i, m) in members.iter().enumerate() {
            let place = format!(r#" svg:x="{}" svg:y="{}""#, emu(ox + m.x), emu(oy + m.y));
            self.shape_at(
                out,
                &m.shape,
                (bo_model::Emu(m.width), bo_model::Emu(m.height)),
                (String::new(), place),
                (texts.get(i).map_or("", String::as_str), ""),
                true,
            );
        }
        out.push_str("</draw:g>");
    }

    /// A shape of `size` placed by `(graphic style attributes, frame attributes)`; a member of
    /// a group is always a custom shape.
    fn shape_at(
        &mut self,
        out: &mut String,
        shape: &bo_model::Shape,
        size: (bo_model::Emu, bo_model::Emu),
        (mut g, place): (String, String),
        (text, desc): (&str, &str),
        member: bool,
    ) {
        self.frames += 1;
        let emu = |v: bo_model::Emu| format!("{}pt", fmt_num(v.0 as f64 / 12_700.0, 3));
        // §20.97 draw:fill, §20.106 draw:fill-color
        match shape.fill {
            Some(c) => g.push_str(&format!(
                r##" draw:fill="solid" draw:fill-color="#{}""##,
                c.to_hex()
            )),
            None => g.push_str(r#" draw:fill="none""#),
        }
        // §20.153 draw:stroke, §20.396 svg:stroke-width, §20.395 svg:stroke-color
        match &shape.line {
            Some(l) => g.push_str(&format!(
                r##" draw:stroke="solid" svg:stroke-width="{}" svg:stroke-color="#{}""##,
                emu(l.width),
                l.color.to_hex()
            )),
            None => g.push_str(r#" draw:stroke="none""#),
        }
        if shape.text.is_some() {
            // §20.218 fo:padding-*, §20.168 draw:textarea-vertical-align
            let [l, t, r, b] = shape.insets;
            g.push_str(&format!(
                r#" fo:padding-left="{}" fo:padding-top="{}" fo:padding-right="{}" fo:padding-bottom="{}" draw:textarea-vertical-align="{}""#,
                emu(l),
                emu(t),
                emu(r),
                emu(b),
                match shape.anchor {
                    bo_model::TextAnchor::Top => "top",
                    bo_model::TextAnchor::Center => "middle",
                    bo_model::TextAnchor::Bottom => "bottom",
                }
            ));
        }
        let style = self.graphic_style(g);
        let extent = format!(
            r#" svg:width="{}" svg:height="{}" draw:z-index="{}""#,
            emu(size.0),
            emu(size.1),
            self.frames - 1
        );
        let n = self.frames;
        if shape.preset == "rect" && shape.text.is_some() && !member {
            out.push_str(&format!(
                r#"<draw:frame draw:style-name="{style}" draw:name="Text Box {n}"{place}{extent}><draw:text-box>{text}</draw:text-box>{desc}</draw:frame>"#
            ));
        } else {
            let known = PRESETS.iter().find(|(o, _)| *o == shape.preset);
            let kind = match known {
                Some((_, k)) => (*k).to_owned(),
                None if crate::outline::preset_of(&shape.preset).is_some() => {
                    format!("ooxml-{}", shape.preset)
                }
                None => "rectangle".to_owned(),
            };
            let outline = crate::outline::preset_attributes(
                &shape.preset,
                &shape.adjust,
                size.0 .0,
                size.1 .0,
            );
            let mirror = match (shape.flip_h, shape.flip_v) {
                (false, false) => "",
                (true, false) => r#" draw:mirror-horizontal="true""#,
                (false, true) => r#" draw:mirror-vertical="true""#,
                (true, true) => r#" draw:mirror-horizontal="true" draw:mirror-vertical="true""#,
            };
            out.push_str(&format!(
                r#"<draw:custom-shape draw:style-name="{style}" draw:name="Shape {n}"{place}{extent}>{desc}{text}<draw:enhanced-geometry draw:type="{kind}"{mirror}{outline}/></draw:custom-shape>"#
            ));
        }
    }

    /// An equation as a formula object in a frame (§10.4.6 draw:object).
    fn equation(&mut self, out: &mut String, omml: &str, size: bo_model::HalfPoints) {
        let Some(math) = bo_math::mathml::to_mathml(omml) else {
            return;
        };
        self.objects += 1;
        self.frames += 1;
        let dir = format!("Object {}", self.objects);
        self.files.push((
            format!("{dir}/"),
            crate::odt_objects::MIME_FORMULA,
            Vec::new(),
        ));
        self.files
            .push((format!("{dir}/content.xml"), "text/xml", math.into_bytes()));
        // Readers lay the equation out themselves; the frame says about how much room it needs.
        let (w, h) = bo_math::mathml::extent(omml);
        let em = f64::from(size.0) / 2.0;
        let pt = |v: f64| format!("{}pt", fmt_num(v * em, 1));
        let style = self.graphic_style(
            r#" style:vertical-pos="middle" style:vertical-rel="text" style:horizontal-pos="from-left" style:horizontal-rel="paragraph-content""#
                .to_owned(),
        );
        let linear = bo_math::from_omml(omml).map(|n| bo_math::to_linear(&n));
        out.push_str(&format!(
            r#"<draw:frame draw:style-name="{style}" draw:name="Equation {0}" text:anchor-type="as-char" svg:width="{1}" svg:height="{2}" draw:z-index="{3}"><draw:object xlink:href="./{dir}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/><svg:desc>{4}</svg:desc></draw:frame>"#,
            self.objects,
            pt(w),
            pt(h),
            self.frames - 1,
            escape(&linear.unwrap_or_default())
        ));
    }

    /// A chart as an object of the package; its `draw:object`.
    fn chart(&mut self, c: &crate::OdpChart) -> String {
        self.objects += 1;
        let dir = format!("Object {}", self.objects);
        let xml = crate::ods_chart::own_chart_xml(c);
        (self.files).extend(crate::ods_chart::object_files(&dir, xml));
        format!(
            r#"<draw:object xlink:href="./{dir}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#
        )
    }

    /// A phonetic guide (§6.4 text:ruby).
    fn ruby(&mut self, out: &mut String, r: &crate::odt_objects::Ruby) {
        let key = format!("ruby {} {}", r.align, r.size);
        let name = if let Some(n) = self.styles.get(&key) {
            n.clone()
        } else {
            let name = format!("{}Ru{}", self.prefix, self.styles.len() + 1);
            self.xml.push_str(&r.styles(&name));
            self.styles.insert(key, name.clone());
            name
        };
        out.push_str(&r.element(&name));
    }

    fn frame(&mut self, out: &mut String, img: &bo_model::Image) {
        // An embedded object is written as the picture that stands for it.
        if img.shape.is_some() {
            return;
        }
        let Some(bytes) = self.media.and_then(|m| m.get(&img.media)) else {
            return;
        };
        let Some(mime) = picture_type(&img.media) else {
            return;
        };
        let n = self.written.len();
        let (path, _) = self
            .written
            .entry(img.media.clone())
            .or_insert_with(|| {
                let ext = img
                    .media
                    .rsplit('.')
                    .next()
                    .unwrap_or("bin")
                    .to_ascii_lowercase();
                let path = format!("Pictures/image{}.{ext}", n + 1);
                self.files.push((path.clone(), mime, bytes.to_vec()));
                (path, mime)
            })
            .clone();
        self.frames += 1;
        let (mut g, place) = placement(img);
        // §20.186 fo:clip
        if let Some(clip) = img.crop.and_then(|c| crate::picture::clip(c, bytes)) {
            g.push_str(&clip);
        }
        let emu = |v: bo_model::Emu| format!("{}pt", fmt_num(v.0 as f64 / 12_700.0, 3));
        let style = self.graphic_style(g);
        // §10.4.6 draw:object: the chart itself, its picture after it for who draws none.
        let object = self
            .charts
            .and_then(|c| c.get(&img.media))
            .map(|c| self.chart(c))
            .unwrap_or_default();
        out.push_str(&format!(
            r#"<draw:frame draw:style-name="{style}" draw:name="Image{}"{place} svg:width="{}" svg:height="{}" draw:z-index="{}">{object}<draw:image xlink:href="{}" xlink:type="simple" xlink:show="embed" xlink:actuate="onLoad"/>"#,
            self.frames,
            emu(img.width),
            emu(img.height),
            self.frames - 1,
            escape(&path)
        ));
        out.push_str(&description(img));
        out.push_str("</draw:frame>");
    }
}

/// §10.3.18 svg:desc: the alternative text.
fn description(img: &bo_model::Image) -> String {
    if img.description.is_empty() {
        return String::new();
    }
    format!("<svg:desc>{}</svg:desc>", escape(&img.description))
}

/// §19.228 draw:transform of a turned picture or shape: about its top left corner, counter
/// clockwise in radians, then to where that corner is.
fn turned(img: &bo_model::Image) -> String {
    if img.rotation == 0 {
        return String::new();
    }
    let angle = -(f64::from(img.rotation) / 60_000.0).to_radians();
    let mut t = format!("rotate ({})", fmt_num(angle, 9));
    if let Some(a) = &img.anchor {
        let (hw, hh) = (img.width.0 as f64 / 2.0, img.height.0 as f64 / 2.0);
        let x = a.x.0 as f64 + hw - hw * angle.cos() - hh * angle.sin();
        let y = a.y.0 as f64 + hh + hw * angle.sin() - hh * angle.cos();
        let pt = |v: f64| fmt_num(v / 12_700.0, 3);
        t.push_str(&format!(" translate ({}pt {}pt)", pt(x), pt(y)));
    }
    format!(r#" draw:transform="{t}""#)
}

/// Graphic style attributes and frame attributes placing a picture or shape (ODF 1.3 Part 3,
/// §20.304, §20.387, §19.27 text:anchor-type): inline as a character, or floating from the
/// paragraph with its wrap.
fn placement(img: &bo_model::Image) -> (String, String) {
    let emu = |v: bo_model::Emu| format!("{}pt", fmt_num(v.0 as f64 / 12_700.0, 3));
    let mut g = String::new();
    let mut place = String::new();
    if let Some(a) = &img.anchor {
        // §20.304 style:horizontal-rel, §20.387 style:vertical-rel; offsets from the left / top.
        let rel = |r: &str| match r {
            "page" => "page",
            "margin" => "page-content",
            _ => "paragraph",
        };
        let wrap = match a.wrap {
            bo_model::Wrap::Square | bo_model::Wrap::Tight | bo_model::Wrap::Through => "parallel",
            bo_model::Wrap::TopAndBottom => "none",
            bo_model::Wrap::None => "run-through",
        };
        // §20.380 style:wrap, §20.363 style:run-through
        g.push_str(&format!(
                r#" style:wrap="{wrap}" style:horizontal-pos="from-left" style:horizontal-rel="{}" style:vertical-pos="from-top" style:vertical-rel="{}""#,
                rel(&a.h_relative),
                rel(&a.v_relative)
            ));
        // fo:margin-* of style:graphic-properties (§17.21): room kept from the text.
        for (side, d) in ["top", "bottom", "left", "right"].iter().zip(a.dist) {
            if d.0 != 0 {
                g.push_str(&format!(r#" fo:margin-{side}="{}""#, emu(d)));
            }
        }
        if a.wrap == bo_model::Wrap::None {
            g.push_str(if a.behind {
                r#" style:run-through="background""#
            } else {
                r#" style:run-through="foreground""#
            });
        }
        place = r#" text:anchor-type="paragraph""#.to_owned();
        if img.rotation == 0 {
            place.push_str(&format!(r#" svg:x="{}" svg:y="{}""#, emu(a.x), emu(a.y)));
        }
    } else {
        // §20.387 an inline picture sits on the baseline.
        g.push_str(r#" style:vertical-pos="top" style:vertical-rel="baseline""#);
        place.push_str(r#" text:anchor-type="as-char""#);
    }
    place.push_str(&turned(img));
    (g, place)
}

/// Local name and attributes (local names, unescaped) of a single raw XML element.
/// The ODF field of a field instruction (ODF 1.3 Part 3, §7): its start tag and element name.
/// `None` when ODF has no such field, or it would lose a formatting switch (`\@`).
fn odf_field(instr: &str) -> Option<(String, &'static str)> {
    let words: Vec<&str> = instr.split_whitespace().collect();
    let code = words.first()?.to_ascii_uppercase();
    // Switches other than \h (hyperlink) and \* MERGEFORMAT / CHARFORMAT.
    let mut rest = words[1..].iter().peekable();
    let mut args = Vec::new();
    let mut path = false;
    while let Some(w) = rest.next() {
        match w.to_ascii_lowercase().as_str() {
            "\\h" => {}
            "\\p" if code == "FILENAME" => path = true,
            "\\*" => {
                let f = rest.next()?.to_ascii_uppercase();
                if f != "MERGEFORMAT" && f != "CHARFORMAT" {
                    return None;
                }
            }
            x if x.starts_with('\\') => return None,
            _ => args.push(*w),
        }
    }
    let plain = |tag: &'static str| Some((format!("<text:{tag}>"), tag));
    match (code.as_str(), args.as_slice()) {
        // §7.3.1 text:page-number, §7.5.18.5 text:page-count
        ("PAGE", []) => Some((
            r#"<text:page-number text:select-page="current">"#.to_owned(),
            "page-number",
        )),
        ("NUMPAGES", []) => plain("page-count"),
        // §7.5.18 document statistics
        ("NUMWORDS", []) => plain("word-count"),
        ("NUMCHARS", []) => plain("character-count"),
        // §7.5.2 / §7.5.3 creator fields, §7.5.11–§7.5.13 title, subject, keywords
        ("AUTHOR", []) => plain("initial-creator"),
        ("LASTSAVEDBY", []) => plain("creator"),
        ("TITLE", []) => plain("title"),
        ("SUBJECT", []) => plain("subject"),
        ("KEYWORDS", []) => plain("keywords"),
        // §7.3.2 / §7.3.3 date and time (today's; no format of their own)
        ("DATE", []) => plain("date"),
        ("TIME", []) => plain("time"),
        // §7.3.6 text:file-name
        ("FILENAME", []) => Some((
            format!(
                r#"<text:file-name text:display="{}">"#,
                if path { "full" } else { "name-and-extension" }
            ),
            "file-name",
        )),
        // §7.7.6 text:bookmark-ref
        ("REF" | "PAGEREF", [name]) if !name.starts_with('"') => Some((
            format!(
                r#"<text:bookmark-ref text:reference-format="{}" text:ref-name="{}">"#,
                if code == "REF" { "text" } else { "page" },
                escape(name)
            ),
            "bookmark-ref",
        )),
        _ => None,
    }
}

/// A minimal parse of `<p:name a="v" …/>`, enough for the markup kept from `.docx`.
fn raw_element(xml: &str) -> Option<(String, Vec<(String, String)>)> {
    let body = xml.trim().strip_prefix('<')?;
    let end = body.find(['>'])?;
    let head = body[..end].trim_end_matches('/');
    let mut parts = head.splitn(2, char::is_whitespace);
    let qname = parts.next()?;
    let local = qname.rsplit(':').next()?.to_owned();
    let mut attrs = Vec::new();
    let mut rest = parts.next().unwrap_or("");
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let quote = after.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let close = after[1..].find(quote)? + 1;
        let value = crate::dom::unescape(&after[1..close]);
        attrs.push((key.rsplit(':').next()?.to_owned(), value));
        rest = &after[close + 1..];
    }
    Some((local, attrs))
}

/// Date written for a change without one (`dc:date` is required in `office:change-info`);
/// read back as no date.
pub(crate) const NO_CHANGE_DATE: &str = "1970-01-01T00:00:00";

/// `office:change-info` (ODF 1.3 Part 3, §5.5.6): author and date of a change.
fn change_info(i: &bo_model::RevisionInfo) -> String {
    let date = i
        .date
        .as_deref()
        .filter(|d| d.len() >= 19 && d.as_bytes()[10] == b'T')
        .unwrap_or(NO_CHANGE_DATE);
    format!(
        "<office:change-info><dc:creator>{}</dc:creator><dc:date>{}</dc:date></office:change-info>",
        escape(&i.author),
        escape(date)
    )
}

/// Write a paragraph's runs, encoding white space so that a reader applying
/// the collapsing rules of ODF 1.3 Part 3, §6.1.2 recovers it exactly.
/// Pieces of a paragraph written beforehand, in the order of their marks in the runs.
#[derive(Default)]
struct Written<'a> {
    /// `text:note`s.
    notes: &'a [String],
    /// Text of each shape.
    boxes: &'a [String],
    /// Each group's members and texts.
    groups: &'a [(Vec<crate::group::Member>, Vec<String>)],
    /// Annotation XML of each comment mark (`None`: nothing written).
    comments: &'a [Option<String>],
    /// `text:bookmark-start` / `text:bookmark-end` of each `Markup` item (`None`: nothing
    /// written).
    marks: &'a [Option<String>],
    /// Change marks written before run `i` (`runs.len()`: at the end); deleted runs
    /// (`del`) are not written.
    changes: &'a [(usize, String)],
}

/// What a run has besides its text: the lists of [`Written`].
#[derive(Default)]
struct RunParts {
    notes: Vec<String>,
    boxes: Vec<String>,
    groups: Vec<(Vec<crate::group::Member>, Vec<String>)>,
    comments: Vec<Option<String>>,
    marks: Vec<Option<String>>,
}

/// (run, item) of the starts and ends of the content controls that begin and end in `runs`;
/// one around several paragraphs has no element in ODF (see [`controls_around_paragraphs`]).
fn paired_controls(runs: &[bo_model::Run]) -> std::collections::HashSet<(usize, usize)> {
    let mut open = Vec::new();
    let mut out = std::collections::HashSet::new();
    for (ri, r) in runs
        .iter()
        .enumerate()
        .filter(|(_, r)| r.props.del.is_none())
    {
        for (ci, c) in r.content.iter().enumerate() {
            match c {
                RunContent::ControlStart(_) => open.push((ri, ci)),
                RunContent::ControlEnd(_) => {
                    if let Some(start) = open.pop() {
                        out.extend([start, (ri, ci)]);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

/// The block-level controls that begin or end in `runs` and go on in other paragraphs, as
/// attributes of the paragraph.
fn controls_around_paragraphs(runs: &[bo_model::Run]) -> String {
    let paired = paired_controls(runs);
    let mut starts = Vec::new();
    let mut ends = 0;
    for (ri, r) in runs
        .iter()
        .enumerate()
        .filter(|(_, r)| r.props.del.is_none())
    {
        for (ci, c) in r.content.iter().enumerate() {
            match c {
                _ if paired.contains(&(ri, ci)) => {}
                RunContent::ControlStart(cc) if cc.block => starts.push(&**cc),
                RunContent::ControlEnd(true) => ends += 1,
                _ => {}
            }
        }
    }
    fields::controls_around(starts.into_iter(), ends)
}

fn write_inline(
    out: &mut String,
    runs: &[bo_model::Run],
    text_styles: &HashMap<RunProps, String>,
    pictures: &mut Pictures,
    written: &Written<'_>,
) {
    let Written {
        notes,
        boxes,
        groups,
        comments,
        marks,
        changes,
    } = *written;
    let mut atoms = Vec::new();
    let mut note = 0usize;
    let mut comment = 0usize;
    let mut markup = 0usize;
    let mut shape = 0usize;
    let mut group = 0usize;
    let mut form_point = false;
    let controls = paired_controls(runs);
    // The note's own number mark is drawn by the reader from text:note-citation: the mark and
    // the space after it are not written.
    let mut after_mark = false;
    for (ri, r) in runs.iter().enumerate() {
        atoms.extend(
            changes
                .iter()
                .filter(|(i, _)| *i == ri)
                .map(|(_, x)| Atom::Note(x)),
        );
        if r.props.del.is_some() {
            continue;
        }
        atoms.push(Atom::Run(&r.props));
        for (ci, c) in r.content.iter().enumerate() {
            let mark = matches!(c, RunContent::NoteMark);
            match c {
                RunContent::Text(t) => {
                    let t = if after_mark {
                        t.strip_prefix(' ').unwrap_or(t)
                    } else {
                        t
                    };
                    atoms.extend(t.chars().map(Atom::Char));
                }
                RunContent::FootnoteRef(_) | RunContent::EndnoteRef(_) => {
                    if let Some(xml) = notes.get(note) {
                        atoms.push(Atom::Note(xml));
                    }
                    note += 1;
                }
                RunContent::CommentStart(_)
                | RunContent::CommentEnd(_)
                | RunContent::CommentRef(_) => {
                    if let Some(Some(xml)) = comments.get(comment) {
                        atoms.push(Atom::Note(xml));
                    }
                    comment += 1;
                }
                RunContent::Markup(x) if bo_model::index::is_math_xml(&x.xml) => {
                    markup += 1;
                    let size = r.props.size.unwrap_or(bo_model::HalfPoints(22));
                    atoms.push(Atom::Math(&x.xml, size));
                }
                RunContent::Markup(_) => {
                    if let Some(Some(xml)) = marks.get(markup) {
                        atoms.push(Atom::Note(xml));
                    }
                    markup += 1;
                }
                RunContent::Tab => atoms.push(Atom::Tab),
                RunContent::Opaque(r) if bo_model::index::align_tab(&r.xml).is_some() => {
                    atoms.push(Atom::Tab);
                }
                RunContent::LineBreak => atoms.push(Atom::LineBreak),
                RunContent::Field { instr, cached, .. } => match odf_field(instr) {
                    Some((open, tag)) => atoms.push(Atom::Field(open, tag, cached)),
                    // Any other field: its code in marks around its result.
                    None => {
                        if let Some((name, format)) = fields::sequence(instr) {
                            // §7.4.13 text:sequence
                            atoms.push(Atom::Field(
                                format!(
                                    r#"<text:sequence text:name="{0}" text:formula="ooow:{0}+1" style:num-format="{format}">"#,
                                    escape(name)
                                ),
                                "sequence",
                                cached,
                            ));
                        } else {
                            atoms.push(Atom::Mark(fields::code_start(instr) + fields::SEPARATOR));
                            atoms.extend(cached.chars().map(|c| match c {
                                '\t' => Atom::Tab,
                                '\n' => Atom::LineBreak,
                                c => Atom::Char(c),
                            }));
                            atoms.push(Atom::Mark(fields::END.into()));
                        }
                    }
                },
                RunContent::NoBreakHyphen => atoms.push(Atom::Char('\u{2011}')),
                RunContent::SoftHyphen => atoms.push(Atom::Char('\u{AD}')),
                RunContent::Opaque(x) if bo_model::index::is_ruby_xml(&x.xml) => {
                    atoms.extend(crate::odt_objects::Ruby::parse(&x.xml).map(Atom::Ruby));
                }
                RunContent::Opaque(_) if fields::fld_char(c).is_some() => {
                    atoms.push(Atom::Mark(match fields::fld_char(c) {
                        Some("begin") => {
                            let rest = runs[ri + 1..]
                                .iter()
                                .filter(|r| r.props.del.is_none())
                                .flat_map(|r| &r.content);
                            fields::code_start(&fields::code_of(
                                r.content[ci + 1..].iter().chain(rest),
                            ))
                        }
                        Some("separate") => fields::SEPARATOR.into(),
                        _ => fields::END.into(),
                    }));
                }
                RunContent::FormField(f) => {
                    let next = r.content[ci + 1..]
                        .iter()
                        .chain(runs[ri + 1..].iter().flat_map(|r| &r.content))
                        .next();
                    form_point = matches!(next, Some(RunContent::FormEnd))
                        && !matches!(f.kind, bo_model::form::FormFieldKind::Text(_));
                    atoms.push(Atom::Mark(fields::form_start(f, form_point)));
                }
                RunContent::FormEnd => {
                    if !std::mem::take(&mut form_point) {
                        atoms.push(Atom::Mark(fields::END.into()));
                    }
                }
                RunContent::ControlStart(cc) => {
                    if controls.contains(&(ri, ci)) {
                        atoms.push(Atom::Control(fields::control_start(cc)));
                        atoms.push(Atom::Run(&r.props));
                    }
                }
                RunContent::ControlEnd(_) => {
                    if controls.contains(&(ri, ci)) {
                        atoms.push(Atom::Control(fields::CONTROL_END.into()));
                        atoms.push(Atom::Run(&r.props));
                    }
                }
                RunContent::Image(img) if img.shape.is_some() => {
                    atoms.push(Atom::Shape(
                        img,
                        boxes.get(shape).map_or("", String::as_str),
                    ));
                    shape += 1;
                }
                RunContent::Image(img) if bo_model::diagram::is_group_name(&img.media) => {
                    if let Some((members, texts)) = groups.get(group) {
                        atoms.push(Atom::Group(img, members, texts));
                    }
                    group += 1;
                }
                RunContent::Image(img) => atoms.push(Atom::Image(img)),
                // Breaks are paragraph-level; other objects are not written to ODT in this version.
                _ => {}
            }
            after_mark = mark;
        }
    }
    atoms.extend(
        changes
            .iter()
            .filter(|(i, _)| *i == runs.len())
            .map(|(_, x)| Atom::Note(x)),
    );
    let last_char = atoms
        .iter()
        .rposition(|a| !matches!(a, Atom::Run(_)))
        .unwrap_or(0);
    let mut ws = true; // collapse state: at paragraph start
    let mut spaces = 0usize; // pending <text:s/>
    let mut open_span = false;
    let mut open_link: Option<&str> = None;
    let flush = |out: &mut String, spaces: &mut usize| {
        if *spaces == 1 {
            out.push_str("<text:s/>");
        } else if *spaces > 1 {
            out.push_str(&format!(r#"<text:s text:c="{spaces}"/>"#));
        }
        *spaces = 0;
    };
    for (i, a) in atoms.iter().enumerate() {
        match a {
            Atom::Run(props) => {
                flush(out, &mut spaces);
                if open_span {
                    out.push_str("</text:span>");
                    open_span = false;
                }
                // §6.1.8 text:a around the runs of one hyperlink.
                let link = props.link.as_deref().filter(|l| !l.is_empty());
                if link != open_link {
                    if open_link.is_some() {
                        out.push_str("</text:a>");
                    }
                    if let Some(l) = link {
                        out.push_str(&format!(
                            r#"<text:a xlink:type="simple" xlink:href="{}">"#,
                            escape(&crate::package::link_from_package(l))
                        ));
                    }
                    open_link = link;
                }
                let key = RunProps {
                    link: None,
                    ins: None,
                    del: None,
                    ..(*props).clone()
                };
                if let Some(name) = text_styles.get(&key) {
                    out.push_str(&format!(r#"<text:span text:style-name="{name}">"#));
                    open_span = true;
                }
            }
            Atom::Char(' ') => {
                let next_is_space = matches!(atoms.get(i + 1), Some(Atom::Char(' ')));
                if ws || next_is_space || i == last_char {
                    spaces += 1;
                } else {
                    out.push(' ');
                    ws = true;
                }
            }
            Atom::Char(c) => {
                flush(out, &mut spaces);
                if matches!(c, '\t' | '\n' | '\r') {
                    // Other white space would collapse; write it as a space element.
                    out.push_str("<text:s/>");
                } else {
                    out.push_str(&escape(&c.to_string()));
                }
                ws = false;
            }
            Atom::Tab => {
                flush(out, &mut spaces);
                out.push_str("<text:tab/>");
                ws = false;
            }
            Atom::LineBreak => {
                flush(out, &mut spaces);
                out.push_str("<text:line-break/>");
                ws = true;
            }
            Atom::Image(img) => {
                flush(out, &mut spaces);
                pictures.frame(out, img);
                ws = false;
            }
            Atom::Math(xml, size) => {
                flush(out, &mut spaces);
                pictures.equation(out, xml, *size);
                ws = false;
            }
            Atom::Ruby(r) => {
                flush(out, &mut spaces);
                pictures.ruby(out, r);
                ws = false;
            }
            Atom::Shape(img, text) => {
                flush(out, &mut spaces);
                pictures.shape(out, img, text);
                ws = false;
            }
            Atom::Group(img, members, texts) => {
                flush(out, &mut spaces);
                pictures.group(out, img, members, texts);
                ws = false;
            }
            Atom::Note(xml) => {
                flush(out, &mut spaces);
                out.push_str(xml);
                // Other applications drop a space after a mark at the start of a paragraph.
                ws = true;
            }
            Atom::Mark(xml) => {
                flush(out, &mut spaces);
                out.push_str(xml);
                // Other applications drop a space after a mark at the start of a paragraph.
                ws = true;
            }
            Atom::Control(xml) => {
                flush(out, &mut spaces);
                if std::mem::take(&mut open_span) {
                    out.push_str("</text:span>");
                }
                if open_link.take().is_some() {
                    out.push_str("</text:a>");
                }
                out.push_str(xml);
                ws = true;
            }
            Atom::Field(open, tag, cached) => {
                flush(out, &mut spaces);
                out.push_str(&format!("{open}{}</text:{tag}>", escape(cached)));
                ws = false;
            }
        }
    }
    flush(out, &mut spaces);
    if open_span {
        out.push_str("</text:span>");
    }
    if open_link.is_some() {
        out.push_str("</text:a>");
    }
}

#[derive(Default, Hash, PartialEq, Eq, Clone)]
struct ParaKey {
    /// Common style the automatic one is based on (`None`: "Standard").
    style: Option<String>,
    props: ParaProps,
    master: Option<String>,
    /// §20.184 fo:break-after: `page` or `column`.
    break_after: Option<&'static str>,
    /// Text of a paragraph without any (ECMA-376 Part 1, §17.3.1.29): the height of its line.
    mark: RunProps,
    /// §20.334 text:line-number: line numbering restarts at this number.
    line_number: Option<u32>,
    /// §17.9 style:drop-cap of the paragraph.
    drop_cap: Option<String>,
}

/// Deepest table nesting written (deeper tables are left out).
const MAX_TABLE_DEPTH: usize = 16;

/// ODF names of the document's paragraph styles (id → `style:name`, a
/// `styleName`; ODF 1.3 Part 3, §16.2 and §19): the default style is "Standard", headings are "Heading_20_1"…, characters a
/// name cannot have are `_hex_` like other producers write them.
fn style_names(doc: &Document, kind: StyleKind) -> HashMap<String, String> {
    let mut names = HashMap::new();
    let mut used: std::collections::HashSet<String> = ["Standard".to_owned()].into();
    for s in doc.styles.styles.iter().filter(|s| s.kind == kind) {
        // "Default Paragraph Font" is the absence of a text style.
        if s.is_default && kind == StyleKind::Character {
            continue;
        }
        if s.is_default && !names.values().any(|n| n == "Standard") {
            names.insert(s.id.clone(), "Standard".to_owned());
            continue;
        }
        let mut name = String::new();
        for c in crate::styles::display_name(&s.name).chars() {
            if c.is_alphabetic() || (!name.is_empty() && (c.is_alphanumeric() || c == '-')) {
                name.push(c);
            } else {
                name.push_str(&format!("_{:x}_", u32::from(c)));
            }
        }
        // Automatic styles are letters and a number (P1, MT2…): a style of that form gets
        // another name, as does a second style with the same name.
        let auto = name
            .trim_start_matches(|c: char| c.is_ascii_alphabetic())
            .chars()
            .all(|c| c.is_ascii_digit());
        if auto && name.ends_with(|c: char| c.is_ascii_digit()) {
            name.push('_');
        }
        while name.is_empty() || !used.insert(name.clone()) {
            name.push('_');
        }
        names.insert(s.id.clone(), name);
    }
    names
}

/// The run properties of the style `s` as they are written: a shift is a share of the size.
fn style_run(doc: &Document, s: &bo_model::Style) -> RunProps {
    let mut run = with_real_fonts(&s.rpr, &doc.theme_fonts);
    // A font name is written for every script: those the style inherits with the one it sets.
    // A theme font without a name (ECMA-376 Part 1, §20.1.4.1.16) is the Latin one.
    let r = &s.rpr;
    let own = [
        &r.font,
        &r.font_east_asia,
        &r.font_cs,
        &r.theme_ascii,
        &r.theme_east_asia,
        &r.theme_cs,
    ];
    if own.iter().any(|f| f.is_some()) {
        let all = doc.styles.resolve_paragraph(&s.id).1;
        let all = with_real_fonts(&all.inherit(&doc.default_run), &doc.theme_fonts);
        run.font_east_asia = all.font_east_asia.or_else(|| all.font.clone());
        run.font_cs = all.font_cs.or(all.font);
    }
    if run.position.is_some() && run.size.is_none() {
        run.size = doc
            .styles
            .resolve_paragraph(&s.id)
            .1
            .size
            .or(doc.default_run.size);
    }
    run
}

/// The document's character styles as common text styles (ODF 1.3 Part 3, §16.2 `style:style`).
fn common_text_styles(doc: &Document, names: &HashMap<String, String>) -> String {
    let mut out = String::new();
    for s in &doc.styles.styles {
        let Some(name) = names.get(&s.id).filter(|_| s.kind == StyleKind::Character) else {
            continue;
        };
        let mut attrs = String::new();
        let display = crate::styles::display_name(&s.name);
        if display != *name {
            attrs.push_str(&format!(r#" style:display-name="{}""#, escape(&display)));
        }
        let parent = s.based_on.as_ref().and_then(|id| names.get(id));
        if let Some(p) = parent.filter(|p| *p != name) {
            attrs.push_str(&format!(r#" style:parent-style-name="{}""#, escape(p)));
        }
        let run = style_run(doc, s);
        out.push_str(&format!(
            r#"<style:style style:name="{}" style:family="text"{attrs}><style:text-properties{}/></style:style>"#,
            escape(name),
            text_attrs(&run)
        ));
    }
    out
}

/// The document's paragraph styles as common styles (ODF 1.3 Part 3, §16.2 `style:style` in
/// `office:styles`) with their own properties, parent and next style; "Standard" always.
fn common_styles(doc: &Document, names: &HashMap<String, String>) -> String {
    let mut out = String::new();
    if !names.values().any(|n| n == "Standard") {
        out.push_str(
            r#"<style:style style:name="Standard" style:family="paragraph" style:class="text"/>"#,
        );
    }
    for s in &doc.styles.styles {
        let Some(name) = names.get(&s.id).filter(|_| s.kind == StyleKind::Paragraph) else {
            continue;
        };
        let mut attrs = String::new();
        let display = crate::styles::display_name(&s.name);
        if name != "Standard" && display != *name {
            attrs.push_str(&format!(r#" style:display-name="{}""#, escape(&display)));
        }
        let parent = s.based_on.as_ref().and_then(|id| names.get(id));
        if let Some(p) = parent.filter(|p| *p != name) {
            attrs.push_str(&format!(r#" style:parent-style-name="{}""#, escape(p)));
        }
        if let Some(n) = s.next.as_ref().and_then(|id| names.get(id)) {
            attrs.push_str(&format!(r#" style:next-style-name="{}""#, escape(n)));
        }
        if let Some(n) = style_num(doc, s) {
            // §19 style:list-style-name, style:list-level
            attrs.push_str(&format!(
                r#" style:list-style-name="L{}" style:list-level="{}""#,
                n.num_id,
                n.ilvl + 1
            ));
        }
        if let Some(l) = s.ppr.outline_level.filter(|l| *l < 9) {
            attrs.push_str(&format!(r#" style:default-outline-level="{}""#, l + 1));
        }
        let resolved = |id: Option<&String>| {
            id.map(|id| doc.styles.resolve_paragraph(id).0)
                .unwrap_or_default()
                .inherit(&doc.default_para)
        };
        let tabs = written_tabs(&resolved(Some(&s.id)), &resolved(s.based_on.as_ref()));
        let run = style_run(doc, s);
        out.push_str(&format!(
            r#"<style:style style:name="{}" style:family="paragraph"{attrs}><style:paragraph-properties{}>{}</style:paragraph-properties><style:text-properties{}{}/></style:style>"#,
            escape(name),
            para_attrs(&s.ppr),
            tab_stops(tabs.as_ref()),
            text_attrs(&run),
            hyphenate(&s.ppr)
        ));
    }
    out
}

/// The list level the paragraph style `s` itself numbers its paragraphs with (§17.9.23).
fn style_num(doc: &Document, s: &bo_model::Style) -> Option<bo_model::NumRef> {
    let n = s.ppr.num.filter(|n| n.num_id != 0)?;
    let n = doc.numbering.level_for_style(n, &s.id);
    (s.kind == StyleKind::Paragraph && n.ilvl < 9 && doc.numbering.level(n).is_some()).then_some(n)
}

/// Automatic styles gathered while the body is written.
struct Ctx<'a> {
    doc: &'a Document,
    /// Character style id → name of its common text style.
    text_names: HashMap<String, String>,
    /// Paragraph style id → name of its common style.
    style_names: HashMap<String, String>,
    para_styles: Vec<ParaKey>,
    para_index: HashMap<ParaKey, usize>,
    /// Master page → the page number its first page starts with (§20.322 style:page-number).
    page_numbers: HashMap<String, u32>,
    /// The section's lines are not numbered while the document's are (§20.335 text:number-lines).
    lines_off: bool,
    /// Line numbering restarts at this number with the section's next paragraph.
    line_restart: Option<u32>,
    /// The next paragraph begins with a drop cap: its frame and its length in characters.
    drop_cap: Option<(bo_model::FrameProps, usize)>,
    text_styles: HashMap<RunProps, String>,
    text_order: Vec<RunProps>,
    fonts: Vec<String>,
    /// `style:style` elements of the table, column, row and cell families.
    table_styles: String,
    /// Cell style attributes → style name (shared by equal cells).
    cell_styles: HashMap<String, String>,
    tables: usize,
    pictures: Pictures<'a>,
    /// Text width of the current section's page (twips), for percentage table widths.
    page_text_width: i32,
    /// `text:list-style` elements written.
    lists: String,
    list_styles: std::collections::HashSet<i32>,
    /// Numbering instances of paragraph styles: their list styles are common ones.
    common_lists: std::collections::HashSet<i32>,
    /// Lists already started (a later one with the same id continues their numbering).
    lists_used: std::collections::HashSet<i32>,
    /// Definition → the last list numbered with it (its `xml:id`).
    list_ids: HashMap<i32, String>,
    /// Numbering instance of the last list.
    last_list: Option<i32>,
    list_count: usize,
    /// The paragraph being written is in a list (its level's indents come from the list style).
    list_open: bool,
    /// Tables of contents written so far.
    tocs: usize,
    /// Prefix of the style names (`M` for headers and footers, in styles.xml).
    prefix: &'static str,
    /// Footnotes and endnotes written so far (their numbers).
    footnotes: usize,
    endnotes: usize,
    /// Comments whose range start is written (their reference mark adds nothing).
    comments_started: std::collections::HashSet<i32>,
    /// `text:changed-region`s of tracked changes not written yet (of the body, or of one
    /// header or footer: each has its own §5.5.2 text:tracked-changes).
    changes: Vec<String>,
    /// Changes numbered so far.
    change_count: usize,
    /// A paragraph follows the one being written.
    next_is_para: bool,
    /// Change whose `text:change-end` the next paragraph begins with.
    joined: Option<String>,
    /// Bookmarks started in the body: `w:id` → name.
    bookmarks: HashMap<String, String>,
    /// Sequences of the numbered fields written (§7.4.12 text:sequence-decl).
    sequences: std::collections::BTreeSet<String>,
}

/// Open `text:list` elements of a run of list paragraphs.
#[derive(Default)]
struct ListState {
    /// Numbering instance of the open list.
    num: Option<i32>,
    /// Per nesting level: whether its `text:list-item` is open.
    items: Vec<bool>,
}

impl ListState {
    fn close(&mut self, out: &mut String) {
        while let Some(open) = self.items.pop() {
            if open {
                out.push_str("</text:list-item>");
            }
            out.push_str("</text:list>");
        }
        self.num = None;
    }
}

/// The bullet character of a level text: Symbol / Wingdings private-use codes become their
/// Unicode look-alikes (ODF readers have no Symbol font mapping).
fn bullet_char(text: &str) -> char {
    match text.chars().next() {
        Some('\u{F0B7}') | None => '•',
        Some('\u{F0A7}') => '▪',
        Some('\u{F0D8}') => '➢',
        Some('\u{F0FC}') => '✓',
        Some('\u{F076}') => '❖',
        Some(c) if ('\u{F000}'..='\u{F0FF}').contains(&c) => '•',
        Some(c) => c,
    }
}

/// (prefix, levels shown, suffix) of a §17.9.11 lvlText such as `%1.`, `%1.%2.` or `Điều %1.`
/// for level `ilvl`: the levels shown end at this one (§19.797 text:display-levels).
fn number_label(text: &str, ilvl: u8) -> (String, u8, String) {
    let first = text.find('%');
    let last = text
        .rfind(|c: char| c.is_ascii_digit())
        .filter(|_| first.is_some());
    let (Some(first), Some(last)) = (first, last) else {
        return (text.to_owned(), 1, String::new());
    };
    let lowest = text[first..=last]
        .split('%')
        .filter_map(|p| p.chars().next()?.to_digit(10))
        .min()
        .unwrap_or(u32::from(ilvl) + 1);
    let shown = (u32::from(ilvl) + 2).saturating_sub(lowest).clamp(1, 10) as u8;
    (text[..first].to_owned(), shown, text[last + 1..].to_owned())
}

impl Ctx<'_> {
    /// The automatic text style of run properties (written once), `None` for no properties.
    fn text_style_name(&mut self, props: &RunProps) -> Option<String> {
        let key = RunProps {
            link: None,
            ins: None,
            del: None,
            ..props.clone()
        };
        if key == RunProps::default() {
            return None;
        }
        self.add_fonts(&key);
        if let Some(n) = self.text_styles.get(&key) {
            return Some(n.clone());
        }
        let name = format!("{}T{}", self.prefix, self.text_order.len() + 1);
        self.text_styles.insert(key.clone(), name.clone());
        self.text_order.push(key);
        Some(name)
    }

    /// Declares the fonts of `r` (real names).
    fn add_fonts(&mut self, r: &RunProps) {
        for f in [&r.font, &r.font_east_asia, &r.font_cs] {
            self.add_font(f.as_ref());
        }
    }

    fn add_font(&mut self, f: Option<&String>) {
        if let Some(f) = f {
            if !self.fonts.contains(f) {
                self.fonts.push(f.clone());
            }
        }
    }

    /// Blocks of a section (`master`: the master page its first block starts) or of a cell.
    /// Blocks of a section or a cell; `tp`: paragraph properties of the cell's table style.
    fn blocks(
        &mut self,
        out: &mut String,
        blocks: &[Block],
        master: Option<&str>,
        tp: Option<&ParaProps>,
        depth: usize,
    ) {
        let mut list = ListState::default();
        let mut skip = false;
        let mut toc: Option<crate::odt_toc::Toc> = None;
        for (bi, block) in blocks.iter().enumerate() {
            if std::mem::take(&mut skip) {
                continue;
            }
            if toc.as_ref().is_none_or(|t| bi > t.last) {
                if let Some(t) = crate::odt_toc::find(blocks, bi) {
                    list.close(out);
                    self.tocs += 1;
                    out.push_str(&crate::odt_toc::open(&t.code, self.tocs, |l| {
                        self.toc_style(l)
                    }));
                    toc = Some(t);
                }
            }
            let bare = toc
                .as_ref()
                .and_then(|t| t.bare.iter().find(|(i, _)| *i == bi));
            let block = bare.map_or(block, |(_, b)| b);
            let master = if bi == 0 {
                master.map(str::to_owned)
            } else {
                None
            };
            // A drop cap paragraph (ECMA-376 Part 1, §17.3.1.11 framePr w:dropCap) and the
            // paragraph it drops into become one paragraph with style:drop-cap (§17.9).
            let merged;
            let block = match (block, blocks.get(bi + 1)) {
                (Block::Paragraph(cap), Some(Block::Paragraph(next)))
                    if cap.props.frame.is_some() && next.props.frame.is_none() =>
                {
                    let chars: usize = cap
                        .runs
                        .iter()
                        .flat_map(|r| &r.content)
                        .map(|c| match c {
                            RunContent::Text(t) => t.chars().count(),
                            _ => 0,
                        })
                        .sum();
                    if chars == 0 || chars > 255 {
                        block
                    } else {
                        self.drop_cap = cap.props.frame.map(|f| (f, chars));
                        let mut m = next.clone();
                        m.runs = cap
                            .runs
                            .iter()
                            .filter(|r| r.content.iter().all(|c| matches!(c, RunContent::Text(_))))
                            .chain(&next.runs)
                            .cloned()
                            .collect();
                        merged = Block::Paragraph(m);
                        skip = true;
                        &merged
                    }
                }
                _ => block,
            };
            match block {
                Block::Paragraph(p) => {
                    match self.list_level(p) {
                        Some(n) => self.list_item(out, &mut list, n),
                        None => list.close(out),
                    }
                    self.list_open = list.num.is_some();
                    self.next_is_para = matches!(
                        blocks.get(bi + 1 + usize::from(skip)),
                        Some(Block::Paragraph(_))
                    );
                    self.paragraph(out, p, master, tp);
                    self.list_open = false;
                }
                Block::Table(t) if depth < MAX_TABLE_DEPTH => {
                    list.close(out);
                    self.table(out, t, master, depth);
                }
                _ => {}
            }
            if toc.as_ref().is_some_and(|t| bi == t.last) {
                list.close(out);
                out.push_str(crate::odt_toc::CLOSE);
            }
        }
        list.close(out);
    }

    /// The style of the entries of a table of contents at `level`.
    fn toc_style(&self, level: u8) -> String {
        let name = format!("toc {level}");
        let styles = &self.doc.styles.styles;
        let style = styles
            .iter()
            .find(|s| s.kind == StyleKind::Paragraph && s.name.eq_ignore_ascii_case(&name));
        let written = style.and_then(|s| self.style_names.get(&s.id));
        written.map_or_else(|| "Standard".to_owned(), |n| escape(n))
    }

    /// The list level a paragraph is numbered with (its own `numPr`, else its style's, §17.9.23),
    /// `None` when it is not in a list.
    fn list_level(&self, p: &bo_model::Paragraph) -> Option<bo_model::NumRef> {
        let doc = self.doc;
        let num = p.props.num.or_else(|| {
            let id = p.props.style.clone().or_else(|| {
                doc.styles
                    .default_of(StyleKind::Paragraph)
                    .map(|s| s.id.clone())
            })?;
            let n = doc.styles.resolve_paragraph(&id).0.num?;
            Some(doc.numbering.level_for_style(n, &id))
        })?;
        (num.num_id != 0 && num.ilvl < 9 && doc.numbering.level(num).is_some()).then_some(num)
    }

    /// Name of the `text:list-style` of a numbering instance.
    fn list_name(&self, num_id: i32) -> String {
        let common = self.common_lists.contains(&num_id);
        format!("{}L{num_id}", if common { "" } else { self.prefix })
    }

    /// Opens the `text:list-item` of a paragraph at list level `n` (ODF 1.3 Part 3, §5.3.1
    /// text:list, §5.3.2 text:list-item: a level is a list nested in an item of the level
    /// above), writing the list style of `n.num_id` the first time.
    fn list_item(&mut self, out: &mut String, list: &mut ListState, n: bo_model::NumRef) {
        if list.num != Some(n.num_id) {
            list.close(out);
            self.list_style(n.num_id);
            // ECMA-376 Part 1, §17.9.15: the instances of one definition count together,
            // unless the first use of one starts again (§17.9.26 startOverride).
            let num = self.doc.numbering.nums.iter().find(|x| x.id == n.num_id);
            let restarts = self.lists_used.insert(n.num_id)
                && num.is_some_and(|x| !x.start_overrides.is_empty());
            let definition = num.map_or(n.num_id, |x| x.abstract_id);
            let cont = match self.list_ids.get(&definition).filter(|_| !restarts) {
                // §19.786 text:continue-numbering: a list interrupted by other paragraphs.
                Some(_) if self.last_list == Some(n.num_id) => {
                    r#" text:continue-numbering="true""#.to_owned()
                }
                // §19.785 text:continue-list: one interrupted by other lists.
                Some(id) => format!(r#" text:continue-list="{id}""#),
                None => String::new(),
            };
            self.list_count += 1;
            // §19.920 xml:id
            let id = format!("{}list{}", self.prefix, self.list_count);
            out.push_str(&format!(
                r#"<text:list xml:id="{id}" text:style-name="{}"{cont}>"#,
                self.list_name(n.num_id)
            ));
            self.list_ids.insert(definition, id);
            self.last_list = Some(n.num_id);
            list.num = Some(n.num_id);
            list.items.push(false);
        }
        let want = usize::from(n.ilvl) + 1;
        while list.items.len() > want {
            if list.items.pop() == Some(true) {
                out.push_str("</text:list-item>");
            }
            out.push_str("</text:list>");
        }
        while list.items.len() < want {
            if let Some(open) = list.items.last_mut() {
                if !*open {
                    out.push_str("<text:list-item>");
                    *open = true;
                }
            }
            out.push_str("<text:list>");
            list.items.push(false);
        }
        if let Some(open) = list.items.last_mut() {
            if *open {
                out.push_str("</text:list-item>");
            }
            out.push_str("<text:list-item>");
            *open = true;
        }
    }

    /// `text:list-style` (§16.30) of a numbering instance: one level style per defined level.
    fn list_style(&mut self, num_id: i32) {
        if self.common_lists.contains(&num_id) || !self.list_styles.insert(num_id) {
            return;
        }
        let doc = self.doc;
        let prefix = self.prefix;
        let mut xml = format!(r#"<text:list-style style:name="{prefix}L{num_id}">"#);
        let mut xml_text = String::new();
        for ilvl in 0..9u8 {
            let r = bo_model::NumRef { num_id, ilvl };
            let Some(level) = doc.numbering.level(r) else {
                continue;
            };
            let n = ilvl + 1;
            // The label's formatting (§19.873 text:style-name): the level's own over that of
            // the paragraph style linked to the level (a numbered heading's number is bold
            // like its text); bullets keep the reader's font for their Unicode character.
            let mut label = level.rpr.clone();
            if let Some(id) = &level.pstyle {
                label = label.inherit(&doc.styles.resolve_paragraph(id).1);
            }
            let mut label = written_run(&label, &RunProps::default(), &doc.theme_fonts);
            if level.format == bo_model::NumFormat::Bullet {
                label.font = None;
            }
            let label_style = if label == RunProps::default() {
                String::new()
            } else {
                let name = format!("{prefix}L{num_id}_{n}");
                self.add_font(label.font.as_ref());
                xml_text.push_str(&format!(
                    r#"<style:style style:name="{name}" style:family="text"><style:text-properties{}/></style:style>"#,
                    text_attrs(&label)
                ));
                format!(r#" text:style-name="{name}""#)
            };
            // §19.880 label alignment: the level's indents and the tab after its label.
            let left = level.ppr.indent_left.unwrap_or_default();
            let tab = level
                .ppr
                .tabs
                .iter()
                .flatten()
                .find(|t| matches!(t.align, TabAlign::Left) && t.pos.0 > 0);
            let first = level.ppr.indent_first_line.unwrap_or_default();
            let followed = match level.suffix.as_str() {
                "space" => "space",
                "nothing" => "nothing",
                _ => "listtab",
            };
            let props = format!(
                r#"<style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="{followed}" text:list-tab-stop-position="{}" fo:text-indent="{}" fo:margin-left="{}"/></style:list-level-properties>"#,
                fmt_pt(tab.map_or(left, |t| t.pos)),
                fmt_pt(first),
                fmt_pt(left)
            );
            if level.format == bo_model::NumFormat::Bullet {
                // §16.31 text:list-level-style-bullet
                xml.push_str(&format!(
                    r#"<text:list-level-style-bullet text:level="{n}"{label_style} text:bullet-char="{}">{props}</text:list-level-style-bullet>"#,
                    escape(&bullet_char(&level.text).to_string())
                ));
            } else {
                // §16.32 text:list-level-style-number: format, levels shown, prefix and suffix.
                let (prefix, shown, suffix) = number_label(&level.text, ilvl);
                let format = num_format(&level.format);
                let start = doc.numbering.start(r);
                let mut shown = if shown > 1 {
                    format!(r#" text:display-levels="{shown}""#)
                } else {
                    String::new()
                };
                // ECMA-376 Part 1, §17.9.4 isLgl and §17.9.10 lvlRestart: not in ODF.
                if level.is_lgl {
                    shown.push_str(r#" bo:legal="true""#);
                }
                if let Some(k) = level.restart {
                    shown.push_str(&format!(r#" bo:restart="{k}""#));
                }
                let start = if start == 1 {
                    String::new()
                } else {
                    format!(r#" text:start-value="{start}""#)
                };
                xml.push_str(&format!(
                    r#"<text:list-level-style-number text:level="{n}"{label_style} style:num-prefix="{}" style:num-suffix="{}" style:num-format="{format}"{shown}{start}>{props}</text:list-level-style-number>"#,
                    escape(&prefix),
                    escape(&suffix)
                ));
            }
        }
        xml.push_str("</text:list-style>");
        self.lists.push_str(&xml_text);
        self.lists.push_str(&xml);
    }

    /// What paragraph properties `props` come to (effective), what of it is not the named
    /// style's, and the run properties the paragraph's runs start from.
    fn resolved(
        &self,
        props: &ParaProps,
        tp: Option<&ParaProps>,
    ) -> (ParaProps, ParaProps, RunProps) {
        let doc = self.doc;
        let style_id = props.style.clone().or_else(|| {
            doc.styles
                .default_of(StyleKind::Paragraph)
                .map(|s| s.id.clone())
        });
        let (style_para, style_run) = style_id
            .as_deref()
            .map(|id| doc.styles.resolve_paragraph(id))
            .unwrap_or_default();
        let base = tp.map_or_else(
            || doc.default_para.clone(),
            |tp| tp.inherit(&doc.default_para),
        );
        let mut eff = style_para.inherit(&base);
        let num = props.num.or_else(|| {
            let n = eff.num?;
            Some(match &style_id {
                Some(id) => doc.numbering.level_for_style(n, id),
                None => n,
            })
        });
        let level = num
            .filter(|n| n.num_id != 0)
            .and_then(|n| doc.numbering.level(n));
        // Indents a list level sets come from its list style (written with the list), unless
        // the named style has its own: which of the two wins differs between readers.
        let mut defaults = style_para.inherit(&doc.default_para);
        if let Some(level) = level {
            eff = level.ppr.inherit(&eff);
            if self.list_open {
                let of_style = style_para.clone();
                defaults = level.ppr.inherit(&defaults);
                if of_style.indent_left.is_some() {
                    defaults.indent_left = None;
                }
                if of_style.indent_first_line.is_some() {
                    defaults.indent_first_line = None;
                }
            }
        }
        let eff = props.inherit(&eff);
        let mut written = written_para(&eff, &defaults);
        // The tab stop of a list level is in its list style.
        let of_style = style_para.inherit(&doc.default_para);
        let own_tabs = ParaProps {
            tabs: props.inherit(&of_style).tabs,
            indent_left: eff.indent_left,
            ..ParaProps::default()
        };
        written.tabs = written_tabs(&own_tabs, &of_style);
        (eff, written, style_run.inherit(&doc.default_run))
    }

    /// What the properties of a run say beyond `run_base`, its character style named.
    fn own_run(&self, r: &RunProps, run_base: &RunProps) -> RunProps {
        let doc = self.doc;
        let mut rp = run_base.clone();
        if let Some(id) = &r.style {
            rp = doc.styles.resolve_character(id).inherit(&rp);
        }
        // A character style is written as a common text style; its run says what differs.
        let style = r.style.as_ref();
        let style = style.filter(|id| self.text_names.contains_key(*id));
        let base = if style.is_some() { &rp } else { run_base };
        let mut props = written_run(&r.inherit(&rp), base, &doc.theme_fonts);
        props.style = style.cloned();
        props
    }

    /// A paragraph with its effective formatting (ECMA-376 Part 1, §17.7.2: document
    /// defaults, the table style's, the paragraph style's, the list level's, then direct
    /// formatting) written where it differs from its named style (the common style that is the
    /// parent of the automatic one).
    fn paragraph(
        &mut self,
        out: &mut String,
        p: &bo_model::Paragraph,
        master: Option<String>,
        tp: Option<&ParaProps>,
    ) {
        let doc = self.doc;
        let joined = self.joined.take();
        let (eff, mut written, run_base) = self.resolved(&p.props, tp);
        let runs: Vec<bo_model::Run> = p
            .runs
            .iter()
            .map(|r| {
                let mut props = self.own_run(&r.props, &run_base);
                props.link.clone_from(&r.props.link);
                props.ins.clone_from(&r.props.ins);
                props.del.clone_from(&r.props.del);
                bo_model::Run {
                    props,
                    content: r.content.clone(),
                }
            })
            .collect();
        if self.prefix.is_empty() && (self.lines_off || eff.suppress_line_numbers == Some(true)) {
            written.suppress_line_numbers = Some(true);
        }
        let line_number = if self.prefix.is_empty() {
            self.line_restart.take()
        } else {
            None
        };
        // §17.9 style:drop-cap: its length, lines, distance from the text (§20.249 style:length,
        // §20.250 style:lines, §20.248 style:distance) and the text style of its letters.
        let drop_cap = self.drop_cap.take().map(|(f, chars)| {
            let style = runs
                .first()
                .and_then(|r| self.text_style_name(&r.props))
                .map(|n| format!(r#" style:style-name="{n}""#))
                .unwrap_or_default();
            format!(
                r#"<style:drop-cap style:length="{chars}" style:lines="{}" style:distance="{}"{style}/>"#,
                f.lines.max(1),
                fmt_pt(f.h_space)
            )
        });
        // What a run would write only when there is one.
        let empty = p.runs.iter().flat_map(|r| &r.content).all(|c| {
            matches!(
                c,
                RunContent::PageBreak
                    | RunContent::ColumnBreak
                    | RunContent::Markup(_)
                    | RunContent::CommentStart(_)
                    | RunContent::CommentEnd(_)
                    | RunContent::CommentRef(_)
            )
        });
        let mark = match &p.props.mark_run {
            Some(m) if empty => {
                let w = written_run(&m.inherit(&run_base), &run_base, &doc.theme_fonts);
                RunProps {
                    font: w.font,
                    font_east_asia: w.font_east_asia,
                    font_cs: w.font_cs,
                    size: w.size,
                    bold: w.bold,
                    italic: w.italic,
                    ..RunProps::default()
                }
            }
            _ => RunProps::default(),
        };
        self.add_fonts(&mark);
        let key = ParaKey {
            style: p
                .props
                .style
                .as_ref()
                .and_then(|id| self.style_names.get(id))
                .cloned(),
            props: written,
            line_number,
            drop_cap,
            master,
            break_after: p
                .runs
                .iter()
                .flat_map(|r| &r.content)
                .filter_map(|c| match c {
                    RunContent::PageBreak => Some("page"),
                    RunContent::ColumnBreak => Some("column"),
                    _ => None,
                })
                .next_back(),
            mark,
        };
        let name = self.para_style(key);
        for r in &runs {
            self.add_fonts(&r.props);
            let key = RunProps {
                link: None,
                ins: None,
                del: None,
                ..r.props.clone()
            };
            if key != RunProps::default() && !self.text_styles.contains_key(&key) {
                self.text_styles.insert(
                    key.clone(),
                    format!("{}T{}", self.prefix, self.text_order.len() + 1),
                );
                self.text_order.push(key);
            }
        }
        for c in runs.iter().flat_map(|r| &r.content) {
            if let RunContent::Field { instr, .. } = c {
                if let Some((name, _)) = fields::sequence(instr) {
                    self.sequences.insert(name.to_owned());
                }
            }
        }
        // §5.1.2 text:h (a paragraph with an outline level), §5.1.3 text:p
        let (tag, level) = eff
            .outline_level
            .filter(|l| *l < 9)
            .map_or(("p", String::new()), |l| {
                ("h", format!(r#" text:outline-level="{}""#, l + 1))
            });
        let mut marks = String::new();
        crate::odt_revision::write_mark(&mut marks, "mark-inserted", p.props.mark_ins.as_ref());
        crate::odt_revision::write_mark(&mut marks, "mark-deleted", p.props.mark_del.as_ref());
        marks.push_str(&controls_around_paragraphs(&p.runs));
        out.push_str(&format!(
            r#"<text:{tag} text:style-name="{name}"{level}{marks}>"#
        ));
        let parts: Vec<RunParts> = runs.iter().map(|r| self.run_parts(r)).collect();
        let mut changes = self.change_marks(&runs, &parts);
        self.format_marks(p, tp, &run_base, &mut changes);
        if let Some(id) = joined {
            changes.insert(
                0,
                (0, format!(r#"<text:change-end text:change-id="{id}"/>"#)),
            );
        }
        if self.next_is_para {
            if let Some(m) = p
                .props
                .mark_ins
                .as_ref()
                .filter(|_| p.props.mark_del.is_none())
            {
                // §5.5.3: the insertion of a paragraph's end reaches into the next one.
                let id = self.changed_region("insertion", &m.info, "");
                changes.push((
                    runs.len(),
                    format!(r#"<text:change-start text:change-id="{id}"/>"#),
                ));
                self.joined = Some(id);
            }
        }
        self.runs(out, &runs, &parts, &changes);
        out.push_str(&format!("</text:{tag}>"));
    }

    /// The runs of a paragraph that are not deleted, with the change marks between them.
    fn runs(
        &mut self,
        out: &mut String,
        runs: &[bo_model::Run],
        parts: &[RunParts],
        changes: &[(usize, String)],
    ) {
        let mut all = RunParts::default();
        for (_, p) in runs
            .iter()
            .zip(parts)
            .filter(|(r, _)| r.props.del.is_none())
        {
            all.notes.extend_from_slice(&p.notes);
            all.boxes.extend_from_slice(&p.boxes);
            all.groups.extend_from_slice(&p.groups);
            all.comments.extend_from_slice(&p.comments);
            all.marks.extend_from_slice(&p.marks);
        }
        write_inline(
            out,
            runs,
            &self.text_styles,
            &mut self.pictures,
            &Written {
                notes: &all.notes,
                boxes: &all.boxes,
                groups: &all.groups,
                comments: &all.comments,
                marks: &all.marks,
                changes,
            },
        );
    }

    /// What run `r` has besides its text, written before the paragraph is.
    fn run_parts(&mut self, r: &bo_model::Run) -> RunParts {
        let doc = self.doc;
        let mut out = RunParts::default();
        for c in &r.content {
            match c {
                RunContent::FootnoteRef(id) => out.notes.push(self.note(false, *id)),
                RunContent::EndnoteRef(id) => out.notes.push(self.note(true, *id)),
                RunContent::Image(img) => {
                    if let Some(sh) = &img.shape {
                        // A linked text box's story is written in its first box only.
                        let text = sh
                            .text
                            .as_ref()
                            .filter(|_| sh.text_link.as_ref().is_none_or(|l| l.seq == 0));
                        out.boxes.push(self.shape_text(text));
                    } else if bo_model::diagram::is_group_name(&img.media) {
                        // Groups of shapes: each shape's text written like a text box's.
                        let members = doc
                            .media
                            .get(&img.media)
                            .and_then(|d| crate::group::members(d, (img.width.0, img.height.0)))
                            .unwrap_or_default();
                        let texts = members
                            .iter()
                            .map(|m| self.shape_text(m.shape.text.as_ref()))
                            .collect();
                        out.groups.push((members, texts));
                    }
                }
                // §14.1 office:annotation at a comment's range start (or its mark when it has no
                // range), §14.2 office:annotation-end at the range end.
                RunContent::CommentStart(id) => out.comments.push(self.comment_mark(0, *id)),
                RunContent::CommentEnd(id) => out.comments.push(self.comment_mark(1, *id)),
                RunContent::CommentRef(id) => out.comments.push(self.comment_mark(2, *id)),
                // §6.2.1.2 / §6.2.1.3 bookmark start and end of the w:bookmarkStart /
                // w:bookmarkEnd kept as markup.
                RunContent::Markup(raw) => out.marks.push(self.bookmark_mark(&raw.xml)),
                _ => {}
            }
        }
        out
    }

    /// The text of a shape.
    fn shape_text(&mut self, text: Option<&Vec<Block>>) -> String {
        let mut inner = String::new();
        if let Some(blocks) = text {
            let open = std::mem::replace(&mut self.list_open, false);
            self.blocks(&mut inner, blocks, None, None, 1);
            self.list_open = open;
        }
        inner
    }

    /// A `text:changed-region` (§5.5.2) of `kind` without content; its id.
    fn changed_region(&mut self, kind: &str, info: &bo_model::RevisionInfo, own: &str) -> String {
        self.region_with(kind, info, own, "")
    }

    fn region_with(
        &mut self,
        kind: &str,
        info: &bo_model::RevisionInfo,
        own: &str,
        body: &str,
    ) -> String {
        self.change_count += 1;
        let id = format!("{}ct{}", self.prefix, self.change_count);
        self.changes.push(format!(
            r#"<text:changed-region text:id="{id}"><text:{kind}{own}>{}{body}</text:{kind}></text:changed-region>"#,
            change_info(info)
        ));
        id
    }

    /// Marks around text whose formatting changed (§5.5.5 text:format-change, ECMA-376 Part 1,
    /// §17.13.5.31 rPrChange) and around a paragraph whose own did (§17.13.5.29 pPrChange); the
    /// former formatting is an automatic style.
    fn format_marks(
        &mut self,
        p: &bo_model::Paragraph,
        tp: Option<&ParaProps>,
        run_base: &RunProps,
        out: &mut Vec<(usize, String)>,
    ) {
        let mut around = |id: &str, from: usize, to: usize| {
            out.push((
                from,
                format!(r#"<text:change-start text:change-id="{id}"/>"#),
            ));
            out.push((to, format!(r#"<text:change-end text:change-id="{id}"/>"#)));
        };
        if let Some(c) = &p.props.change {
            let (_, props, _) = self.resolved(&c.old, tp);
            let key = ParaKey {
                style: (c.old.style.as_ref())
                    .and_then(|id| self.style_names.get(id))
                    .cloned(),
                props,
                ..ParaKey::default()
            };
            let mut own = format!(r#" bo:paragraph-style-name="{}""#, self.para_style(key));
            let nums = c.old.num.zip(p.props.num);
            if let Some((o, _)) = nums.filter(|(o, n)| o.num_id == n.num_id) {
                // Of the list the paragraph is in.
                own.push_str(&format!(r#" bo:list-level="{}""#, o.ilvl + 1));
            }
            let id = self.changed_region("format-change", &c.info, &own);
            around(&id, 0, p.runs.len());
        }
        let mut i = 0;
        while i < p.runs.len() {
            let change =
                |r: &bo_model::Run| r.props.change.clone().filter(|_| r.props.del.is_none());
            let Some(c) = change(&p.runs[i]) else {
                i += 1;
                continue;
            };
            let end = p.runs[i..]
                .iter()
                .position(|r| change(r).as_ref() != Some(&c))
                .map_or(p.runs.len(), |k| i + k);
            let old = self.own_run(&c.old, run_base);
            let own = format!(
                r#" bo:style-name="{}""#,
                self.text_style_name(&old).unwrap_or_default()
            );
            let id = self.changed_region("format-change", &c.info, &own);
            around(&id, i, end);
            i = end;
        }
    }

    /// Name of the automatic paragraph style `key`.
    fn para_style(&mut self, key: ParaKey) -> String {
        let idx = *self.para_index.entry(key.clone()).or_insert_with(|| {
            self.para_styles.push(key);
            self.para_styles.len() - 1
        });
        format!("{}P{}", self.prefix, idx + 1)
    }

    /// Change marks of a paragraph's runs (§5.5.7–§5.5.9): `text:change-start` /
    /// `text:change-end` around inserted runs, `text:change` where deleted runs were, each with
    /// its `text:changed-region` (§5.5.2) added to [`Ctx::changes`].
    fn change_marks(&mut self, runs: &[bo_model::Run], parts: &[RunParts]) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < runs.len() {
            let (mark, deleted) = match (&runs[i].props.del, &runs[i].props.ins) {
                (Some(m), _) => (m, true),
                (None, Some(m)) => (m, false),
                (None, None) => {
                    i += 1;
                    continue;
                }
            };
            let same = |r: &bo_model::Run| {
                if deleted {
                    r.props.del.as_ref() == Some(mark) && r.props.ins == runs[i].props.ins
                } else {
                    r.props.del.is_none() && r.props.ins.as_ref() == Some(mark)
                }
            };
            let end = runs[i..]
                .iter()
                .position(|r| !same(r))
                .map_or(runs.len(), |k| i + k);
            let mut own = String::new();
            if mark.moved {
                own.push_str(r#" bo:moved="true""#);
            }
            if deleted {
                // §5.5.4 text:deletion: the content as it was.
                let kept: Vec<bo_model::Run> = runs[i..end]
                    .iter()
                    .map(|r| bo_model::Run {
                        props: RunProps {
                            ins: None,
                            del: None,
                            ..r.props.clone()
                        },
                        content: r.content.clone(),
                    })
                    .collect();
                let mut shown = String::new();
                self.runs(
                    &mut shown,
                    &kept,
                    parts.get(i..end).unwrap_or_default(),
                    &[],
                );
                crate::odt_revision::write_mark(&mut own, "inserted", runs[i].props.ins.as_ref());
                let body = format!("<text:p>{shown}</text:p>");
                let id = self.region_with("deletion", &mark.info, &own, &body);
                out.push((i, format!(r#"<text:change text:change-id="{id}"/>"#)));
            } else {
                let id = self.changed_region("insertion", &mark.info, &own);
                out.push((i, format!(r#"<text:change-start text:change-id="{id}"/>"#)));
                out.push((end, format!(r#"<text:change-end text:change-id="{id}"/>"#)));
            }
            i = end;
        }
        out
    }

    /// `text:bookmark-start` for a `w:bookmarkStart` (ECMA-376 Part 1, §17.13.6.2) and
    /// `text:bookmark-end` for the `w:bookmarkEnd` of a started one (§17.13.6.1); bookmarks of
    /// headers and footers are left out (ODF names are unique per document).
    fn bookmark_mark(&mut self, xml: &str) -> Option<String> {
        if !self.prefix.is_empty() {
            return None;
        }
        let (local, attrs) = raw_element(xml)?;
        let id = attrs.iter().find(|(k, _)| k == "id")?.1.clone();
        match local.as_str() {
            "bookmarkStart" => {
                let name = attrs.iter().find(|(k, _)| k == "name")?.1.clone();
                if name.is_empty()
                    || self.bookmarks.values().any(|n| *n == name)
                    || self.bookmarks.len() >= 100_000
                {
                    return None;
                }
                self.bookmarks.insert(id, name.clone());
                Some(format!(
                    r#"<text:bookmark-start text:name="{}"/>"#,
                    escape(&name)
                ))
            }
            "bookmarkEnd" => {
                let name = self.bookmarks.get(&id)?;
                Some(format!(
                    r#"<text:bookmark-end text:name="{}"/>"#,
                    escape(name)
                ))
            }
            _ => None,
        }
    }

    /// The annotation written for a comment mark: range start (`kind` 0), range end (1) or
    /// reference (2, written only when the comment has no range).
    fn comment_mark(&mut self, kind: u8, id: i32) -> Option<String> {
        let doc = self.doc;
        let c = doc.comments.iter().find(|c| c.id == id)?;
        let name = format!("__Annotation__{}{id}", self.prefix);
        match kind {
            0 => {
                if !self.comments_started.insert(id) {
                    return None;
                }
                Some(self.annotation(c, true))
            }
            1 => self.comments_started.contains(&id).then(|| {
                format!(
                    r#"<office:annotation-end office:name="{}"/>"#,
                    escape(&name)
                )
            }),
            _ => (!self.comments_started.contains(&id)).then(|| self.annotation(c, false)),
        }
    }

    /// §14.1 office:annotation: author, date, initials and paragraphs of a comment; `named`:
    /// its text goes on to an office:annotation-end.
    fn annotation(&mut self, c: &bo_model::Comment, named: bool) -> String {
        let name = |id: i32| format!("__Annotation__{}{id}", self.prefix);
        let mut x = String::from("<office:annotation");
        let key = if named { "office:name" } else { "bo:name" };
        x.push_str(&format!(r#" {key}="{}""#, name(c.id)));
        if c.done {
            x.push_str(r#" loext:resolved="true""#);
        }
        // The comment it answers (`w15:paraIdParent`, [MS-DOCX] §2.5.4.1 commentEx).
        if let Some(parent) = c.parent_para_id.as_ref().and_then(|p| {
            let same = |o: &&bo_model::Comment| o.para_id.as_ref() == Some(p);
            self.doc.comments.iter().find(same)
        }) {
            x.push_str(&format!(r#" loext:parent-name="{}""#, name(parent.id)));
        }
        x.push('>');
        if !c.author.is_empty() {
            x.push_str(&format!("<dc:creator>{}</dc:creator>", escape(&c.author)));
        }
        // xsd:dateTime: the `2026-12-01T10:00:00Z` form.
        if let Some(d) = c
            .date
            .as_deref()
            .filter(|d| d.len() >= 19 && d.as_bytes()[10] == b'T')
        {
            x.push_str(&format!("<dc:date>{}</dc:date>", escape(d)));
        }
        if let Some(i) = c.initials.as_deref().filter(|i| !i.is_empty()) {
            x.push_str(&format!(
                "<meta:creator-initials>{}</meta:creator-initials>",
                escape(i)
            ));
        }
        // Its content model has paragraphs and lists only.
        let paras: Vec<Block> = c
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::Paragraph(_)))
            .cloned()
            .collect();
        let open = std::mem::replace(&mut self.list_open, false);
        self.blocks(&mut x, &paras, None, None, 1);
        self.list_open = open;
        x.push_str("</office:annotation>");
        x
    }

    /// A footnote or endnote (ODF 1.3 Part 3, §6.3 `text:note`), numbered in order.
    fn note(&mut self, endnote: bool, id: i32) -> String {
        let doc = self.doc;
        let (class, n, body) = if endnote {
            self.endnotes += 1;
            ("endnote", self.endnotes, doc.endnotes.get(&id))
        } else {
            self.footnotes += 1;
            ("footnote", self.footnotes, doc.footnotes.get(&id))
        };
        let mut inner = String::new();
        if let Some(blocks) = body {
            let open = std::mem::replace(&mut self.list_open, false);
            self.blocks(&mut inner, blocks, None, None, 1);
            self.list_open = open;
        }
        format!(
            r#"<text:note text:id="{}{class}{n}" text:note-class="{class}"><text:note-citation>{n}</text:note-citation><text:note-body>{inner}</text:note-body></text:note>"#,
            self.prefix
        )
    }

    /// A table (ODF 1.3 Part 3, §9.1.2 `table:table`): columns from the grid, merged cells as
    /// spans over `table:covered-table-cell`s (§9.1.5), borders resolved from the table.
    fn table(&mut self, out: &mut String, t: &Table, master: Option<String>, depth: usize) {
        self.tables += 1;
        let name = format!("{}Table{}", self.prefix, self.tables);
        let spans = t.markup_spans();
        let cols = spans
            .iter()
            .filter_map(|r| r.last().map(|(s, k)| s + k))
            .max()
            .unwrap_or(0)
            .max(t.grid.len());
        let tb = table_borders(self.doc, t);
        let tp = table_style_ppr(self.doc, t);

        // §17.15 style:table-properties: width, alignment, master page of a section's first block.
        // §20.281 style:width: the preferred width (§17.4.63 tblW) when it is absolute, else
        // the grid's; a percentage of the text area goes to §20.282 style:rel-width as well.
        let columns = column_widths(t, &spans, cols, self.page_text_width);
        let width: i32 = columns.iter().map(|w| w.0).sum();
        let rel = match t.props.width {
            Some(TableWidth::Pct(p)) if p > 0 => Some(fmt_num(f64::from(p) / 50.0, 2)),
            _ => None,
        };
        let rel = rel
            .map(|r| format!(r#" style:rel-width="{r}%""#))
            .unwrap_or_default();
        // A preferred width that is not that of the columns, or none, is named for the way back.
        let own_width = match t.props.width {
            None | Some(TableWidth::Auto) => r#" bo:width="auto""#.to_owned(),
            Some(TableWidth::Dxa(w)) if w.0 <= 0 => r#" bo:width="auto""#.to_owned(),
            Some(TableWidth::Dxa(w)) if w.0 != width => format!(r#" bo:width="{}""#, fmt_pt(w)),
            Some(_) => String::new(),
        };
        // §20.404.7 style:writing-mode: columns from the right (ECMA-376 Part 1, §17.4.1
        // bidiVisual).
        let mode = if right_to_left(t) {
            r#" style:writing-mode="rl-tb""#
        } else {
            ""
        };
        let align = match t.props.align {
            Some(Alignment::Center) => "center",
            Some(Alignment::Right) => "right",
            _ => "left",
        };
        let page_number = master
            .as_ref()
            .and_then(|m| self.page_numbers.get(m))
            .map(|n| format!(r#" style:page-number="{n}""#))
            .unwrap_or_default();
        let master = master
            .map(|m| format!(r#" style:master-page-name="{m}""#))
            .unwrap_or_default();
        // The table's outer edge: before compatibility mode 15 the indent places the text of
        // the first cell ([MS-DOCX] §2.3.1), one cell margin and half a border further right.
        let edge = if self.doc.modern_layout() {
            0
        } else {
            let half = tb.left.as_ref().filter(|b| b.is_visible());
            t.props.cell_margin.map_or(108, |(l, _)| l.0)
                + half.map_or(0, |b| b.size as i32 * 5 / 4)
        };
        let margin = Some(t.props.indent.map_or(0, |i| i.0) - edge)
            .filter(|i| align == "left" && *i != 0)
            .map(|i| format!(r#" fo:margin-left="{}""#, fmt_pt(bo_model::Twips(i))))
            .unwrap_or_default();
        self.table_styles.push_str(&format!(
            r#"<style:style style:name="{name}" style:family="table"{master}><style:table-properties style:width="{}"{rel}{own_width}{mode} table:align="{align}"{margin}{page_number}/></style:style>"#,
            fmt_pt(bo_model::Twips(width))
        ));
        out.push_str(&format!(
            r#"<table:table table:name="{name}" table:style-name="{name}">"#
        ));
        // §9.1.13 table:title, §9.1.14 table:desc
        for (tag, x) in [("title", &t.props.caption), ("desc", &t.props.description)] {
            if let Some(x) = x {
                out.push_str(&format!("<table:{tag}>{}</table:{tag}>", escape(x)));
            }
        }
        for (i, w) in columns.iter().enumerate() {
            // §17.16 style:table-column-properties
            self.table_styles.push_str(&format!(
                r#"<style:style style:name="{name}.C{0}" style:family="table-column"><style:table-column-properties style:column-width="{1}"/></style:style>"#,
                i + 1,
                fmt_pt(*w)
            ));
            out.push_str(&format!(
                r#"<table:table-column table:style-name="{name}.C{}"/>"#,
                i + 1
            ));
        }

        // Rows each vertically merged range covers (§9.1.4 table:number-rows-spanned).
        let rows_spanned = |r: usize, start: usize| -> usize {
            1 + t.rows[r + 1..]
                .iter()
                .zip(&spans[r + 1..])
                .take_while(|(row, sp)| {
                    sp.iter().position(|&(s, _)| s == start).is_some_and(|ci| {
                        row.cells[ci].props.v_merge == Some(bo_model::VMerge::Continue)
                    })
                })
                .count()
        };
        let header_rows = t.rows.iter().take_while(|r| r.props.header).count();
        for (ri, (row, sp)) in t.rows.iter().zip(&spans).enumerate() {
            if ri == 0 && header_rows > 0 {
                out.push_str("<table:table-header-rows>");
            }
            let mut row_attrs = String::new();
            if let Some((h, rule)) = row.props.height {
                // §20.344 style:min-row-height, §20.346 style:row-height
                let a = match rule {
                    bo_model::HeightRule::AtLeast => "style:min-row-height",
                    bo_model::HeightRule::Exact => "style:row-height",
                };
                row_attrs.push_str(&format!(r#" {a}="{}""#, fmt_pt(h)));
            }
            if row.props.cant_split {
                // §20.200 fo:keep-together
                row_attrs.push_str(r#" fo:keep-together="always""#);
            }
            let mut changes = String::new();
            crate::odt_revision::write_row(&mut changes, &row.props);
            changes.push_str(&fields::controls_around(
                row.props.controls.iter(),
                row.props.controls_end.into(),
            ));
            if row_attrs.is_empty() {
                out.push_str(&format!("<table:table-row{changes}>"));
            } else {
                self.table_styles.push_str(&format!(
                    r#"<style:style style:name="{name}.R{0}" style:family="table-row"><style:table-row-properties{row_attrs}/></style:style>"#,
                    ri + 1
                ));
                out.push_str(&format!(
                    r#"<table:table-row table:style-name="{name}.R{}"{changes}>"#,
                    ri + 1
                ));
            }
            // Grid columns left empty before the first cell: an empty cell without lines.
            if row.props.before.cols > 0 {
                out.push_str(&format!(
                    r#"<table:table-cell table:number-columns-spanned="{0}"/>"#,
                    row.props.before.cols
                ));
                for _ in 1..row.props.before.cols {
                    out.push_str("<table:covered-table-cell/>");
                }
            }
            for (cell, &(start, span)) in row.cells.iter().zip(sp) {
                let old = cell.props.change.as_ref().map(|c| {
                    let old = bo_model::Cell {
                        props: c.old.clone(),
                        blocks: Vec::new(),
                    };
                    let b = c.old.borders.clone().unwrap_or_default();
                    self.cell_style(t, &old, &[b.top, b.bottom, b.left, b.right])
                });
                let mut changes = String::new();
                crate::odt_revision::write_cell(&mut changes, &cell.props, old.as_deref());
                changes.push_str(&fields::controls_around(cell.props.controls.iter(), 0));
                if cell.props.v_merge == Some(bo_model::VMerge::Continue) {
                    for _ in 0..span {
                        out.push_str(&format!("<table:covered-table-cell{changes}/>"));
                        changes.clear();
                    }
                    continue;
                }
                let down = if cell.props.v_merge == Some(bo_model::VMerge::Restart) {
                    rows_spanned(ri, start)
                } else {
                    1
                };
                let last_row = ri + down == t.rows.len();
                // The bottom line of a merged cell is that of its lowest part.
                let lowest = (down > 1)
                    .then(|| {
                        let r = ri + down - 1;
                        let i = spans[r].iter().position(|&(s, _)| s == start)?;
                        t.rows[r].cells[i].props.borders.as_ref()
                    })
                    .flatten();
                let side = |own: Option<&Border>,
                            outer: bool,
                            edge: Option<&Border>,
                            inside: Option<&Border>| {
                    own.or(if outer { edge } else { inside }).cloned()
                };
                let own = cell.props.borders.as_ref();
                let borders = [
                    side(
                        own.and_then(|b| b.top.as_ref()),
                        ri == 0,
                        tb.top.as_ref(),
                        tb.inside_h.as_ref(),
                    ),
                    side(
                        (if down > 1 { lowest } else { own }).and_then(|b| b.bottom.as_ref()),
                        last_row,
                        tb.bottom.as_ref(),
                        tb.inside_h.as_ref(),
                    ),
                    side(
                        own.and_then(|b| b.left.as_ref()),
                        start == 0,
                        tb.left.as_ref(),
                        tb.inside_v.as_ref(),
                    ),
                    side(
                        own.and_then(|b| b.right.as_ref()),
                        start + span >= cols,
                        tb.right.as_ref(),
                        tb.inside_v.as_ref(),
                    ),
                ];
                let style = self.cell_style(t, cell, &borders);
                out.push_str(&format!(
                    r#"<table:table-cell table:style-name="{style}"{changes}"#
                ));
                if span > 1 {
                    out.push_str(&format!(r#" table:number-columns-spanned="{span}""#));
                }
                if down > 1 {
                    out.push_str(&format!(r#" table:number-rows-spanned="{down}""#));
                }
                out.push('>');
                self.blocks(out, &cell.blocks, None, tp.as_ref(), depth + 1);
                out.push_str("</table:table-cell>");
                for _ in 1..span {
                    out.push_str("<table:covered-table-cell/>");
                }
            }
            out.push_str("</table:table-row>");
            if ri + 1 == header_rows {
                out.push_str("</table:table-header-rows>");
            }
        }
        out.push_str("</table:table>");
    }

    /// Name of the automatic cell style (§17.18 style:table-cell-properties) of `cell`.
    fn cell_style(
        &mut self,
        t: &Table,
        cell: &bo_model::Cell,
        borders: &[Option<Border>; 4],
    ) -> String {
        let mut a = String::new();
        if let Some(c) = cell.props.shading {
            // §20.175 fo:background-color
            a.push_str(&format!(
                r##" fo:background-color="#{:02x}{:02x}{:02x}""##,
                c.r, c.g, c.b
            ));
        }
        if let Some(v) = cell.props.v_align {
            // §20.386 style:vertical-align
            let v = match v {
                bo_model::CellVAlign::Top => "top",
                bo_model::CellVAlign::Center => "middle",
                bo_model::CellVAlign::Bottom => "bottom",
            };
            a.push_str(&format!(r#" style:vertical-align="{v}""#));
        }
        if let Some(d) = cell.props.text_direction {
            a.push_str(cell_direction(d));
        }
        for (side, b) in ["top", "bottom", "left", "right"].iter().zip(borders) {
            // §20.176 fo:border-*
            a.push_str(&format!(
                r#" fo:border-{side}="{}""#,
                border_value(b.as_ref())
            ));
        }
        // §20.240 fo:padding-*: the table's cell margins (ECMA-376 default 0.08" left and right).
        let (l, r) = t
            .props
            .cell_margin
            .unwrap_or((bo_model::Twips(108), bo_model::Twips(108)));
        let (top, bottom) = t
            .props
            .cell_margin_vertical
            .unwrap_or((bo_model::Twips(0), bo_model::Twips(0)));
        a.push_str(&format!(
            r#" fo:padding-left="{}" fo:padding-right="{}" fo:padding-top="{}" fo:padding-bottom="{}""#,
            fmt_pt(l),
            fmt_pt(r),
            fmt_pt(top),
            fmt_pt(bottom)
        ));
        if let Some(name) = self.cell_styles.get(&a) {
            return name.clone();
        }
        let name = format!("{}Cell{}", self.prefix, self.cell_styles.len() + 1);
        self.table_styles.push_str(&format!(
            r#"<style:style style:name="{name}" style:family="table-cell"><style:table-cell-properties{a}/></style:style>"#
        ));
        self.cell_styles.insert(a, name.clone());
        name
    }
}

/// ECMA-376 Part 1, §17.4.1 bidiVisual, kept among the unknown properties.
fn right_to_left(t: &Table) -> bool {
    t.props.unknown.iter().any(|r| {
        r.xml.contains("bidiVisual")
            && !["\"0\"", "\"false\"", "\"off\""]
                .iter()
                .any(|off| r.xml.contains(off))
    })
}

/// §20.404.6 style:writing-mode of a cell (ECMA-376 Part 1, §17.4.72 textDirection). Lines read
/// upwards have no value in ODF 1.3; `loext:` has the one other producers write. What the
/// East Asian characters do is named for the way back.
fn cell_direction(d: bo_model::TextDirection) -> &'static str {
    use bo_model::TextDirection as D;
    match d {
        D::LrTb => "",
        D::TbRl => r#" style:writing-mode="tb-rl""#,
        D::BtLr => r#" style:writing-mode="tb-rl" loext:writing-mode="bt-lr""#,
        D::TbLrV => r#" style:writing-mode="tb-lr""#,
        D::LrTbV => r#" style:writing-mode="lr-tb" bo:text-direction="lrTbV""#,
        D::TbRlV => r#" style:writing-mode="tb-rl" bo:text-direction="tbRlV""#,
    }
}

/// The line of ECMA-376 Part 1, §17.18.2 `ST_Border` a border comes back as from ODF.
fn border_style(b: &Border) -> &'static str {
    match b.style.as_str() {
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => "dashed",
        _ => "single",
    }
}

/// `fo:border` value of a border line (§20.176): width, style, colour; `none` when absent.
fn border_value(b: Option<&Border>) -> String {
    let Some(b) = b.filter(|b| b.is_visible()) else {
        return "none".into();
    };
    let style = match border_style(b) {
        "single" => "solid",
        style => style,
    };
    // `auto` (§17.18.2) is drawn black.
    let c = b.color.unwrap_or(bo_model::Color { r: 0, g: 0, b: 0 });
    format!(
        "{}pt {style} #{:02x}{:02x}{:02x}",
        fmt_num(f64::from(b.size) / 8.0, 3),
        c.r,
        c.g,
        c.b
    )
}

/// Widths of the table's columns as laid out (ECMA-376 Part 1, §17.4.49 tblGrid; without a
/// usable grid, the first row's §17.4.72 tcW or equal parts; a table without its own width
/// takes a column's width from its single-column cells when they all ask for the same one;
/// a percentage §17.4.63 tblW scales the columns to that share of the text width).
fn column_widths(
    t: &Table,
    spans: &[Vec<(usize, usize)>],
    cols: usize,
    page: i32,
) -> Vec<bo_model::Twips> {
    let dxa = |w: Option<TableWidth>| match w {
        Some(TableWidth::Dxa(w)) if w.0 > 0 => Some(f64::from(w.0)),
        _ => None,
    };
    let mut grid: Vec<f64> = t.grid.iter().map(|w| f64::from(w.0.max(0))).collect();
    if grid.iter().sum::<f64>() < 10.0 || grid.len() < cols {
        let n = cols.max(1);
        let first: Vec<f64> = t
            .rows
            .first()
            .map(|r| {
                r.cells
                    .iter()
                    .flat_map(|c| {
                        let span = c.props.grid_span.max(1) as usize;
                        let w = dxa(c.props.width).map_or(0.0, |w| w / span as f64);
                        std::iter::repeat_n(w, span)
                    })
                    .collect()
            })
            .unwrap_or_default();
        grid = if first.len() == n && first.iter().all(|w| *w > 10.0) {
            first
        } else {
            vec![f64::from(page.max(1440)) / n as f64; n]
        };
    }
    if matches!(
        t.props.width,
        None | Some(TableWidth::Auto | TableWidth::Dxa(bo_model::Twips(0)))
    ) {
        let mut asked: Vec<Option<Option<f64>>> = vec![None; grid.len()];
        for (row, sp) in t.rows.iter().zip(spans) {
            for (cell, &(start, span)) in row.cells.iter().zip(sp) {
                if span != 1 || start >= grid.len() {
                    continue;
                }
                let w = dxa(cell.props.width);
                let slot = &mut asked[start];
                *slot = match *slot {
                    None => Some(w),
                    Some(prev) if prev.zip(w).is_some_and(|(a, b)| (a - b).abs() < 1.0) => {
                        Some(prev)
                    }
                    Some(_) => Some(None),
                };
            }
        }
        for (g, a) in grid.iter_mut().zip(&asked) {
            if let Some(Some(w)) = a {
                if (*w - *g).abs() > 20.0 {
                    *g = *w;
                }
            }
        }
    }
    let target = match t.props.width {
        Some(TableWidth::Pct(p)) if p > 0 => Some(f64::from(page) * f64::from(p) / 5000.0),
        Some(TableWidth::Dxa(w)) if w.0 > 0 && t.grid.is_empty() => Some(f64::from(w.0)),
        _ => None,
    };
    let total: f64 = grid.iter().sum();
    if let Some(target) = target.filter(|_| total > 0.0) {
        for g in &mut grid {
            *g *= target / total;
        }
    }
    grid.iter()
        .map(|w| bo_model::Twips(w.round() as i32))
        .collect()
}

/// `v` unless it is `b`.
fn own<T: PartialEq + Clone>(v: Option<&T>, b: Option<&T>) -> Option<T> {
    v.filter(|v| Some(*v) != b).cloned()
}

/// The paragraph properties the ODT writer writes (`para_attrs`) where `eff` differs from `base`.
fn written_para(eff: &ParaProps, base: &ParaProps) -> ParaProps {
    ParaProps {
        align: own(eff.align.as_ref(), base.align.as_ref()),
        indent_left: own(eff.indent_left.as_ref(), base.indent_left.as_ref()),
        indent_right: own(eff.indent_right.as_ref(), base.indent_right.as_ref()),
        indent_first_line: own(
            eff.indent_first_line.as_ref(),
            base.indent_first_line.as_ref(),
        ),
        space_before: own(eff.space_before.as_ref(), base.space_before.as_ref()),
        space_after: own(eff.space_after.as_ref(), base.space_after.as_ref()),
        line_spacing: own(eff.line_spacing.as_ref(), base.line_spacing.as_ref()),
        page_break_before: own(
            eff.page_break_before.as_ref(),
            base.page_break_before.as_ref(),
        ),
        keep_next: own(eff.keep_next.as_ref(), base.keep_next.as_ref()),
        keep_lines: own(eff.keep_lines.as_ref(), base.keep_lines.as_ref()),
        widow_control: own(eff.widow_control.as_ref(), base.widow_control.as_ref()),
        bidi: own(eff.bidi.as_ref(), base.bidi.as_ref()),
        suppress_auto_hyphens: own(
            eff.suppress_auto_hyphens.as_ref(),
            base.suppress_auto_hyphens.as_ref(),
        ),
        contextual_spacing: own(
            eff.contextual_spacing.as_ref(),
            base.contextual_spacing.as_ref(),
        ),
        shading: own(eff.shading.as_ref(), base.shading.as_ref()),
        borders: own(eff.borders.as_ref(), base.borders.as_ref()),
        ..ParaProps::default()
    }
}

/// The run properties the ODT writer writes (`text_attrs`) where `eff` differs from `base`.
fn written_run(eff: &RunProps, base: &RunProps, fonts: &ThemeFonts) -> RunProps {
    let (eff, base) = (with_real_fonts(eff, fonts), with_real_fonts(base, fonts));
    // Attributes that say several things at once are written with all of them.
    let same_fonts = (&eff.font, &eff.font_east_asia, &eff.font_cs)
        == (&base.font, &base.font_east_asia, &base.font_cs);
    let same_line = (eff.underline, eff.underline_color) == (base.underline, base.underline_color);
    let same_strike = (eff.strike, eff.double_strike) == (base.strike, base.double_strike);
    let same_relief = (eff.emboss, eff.imprint) == (base.emboss, base.imprint);
    let position = own(eff.position.as_ref(), base.position.as_ref())
        .or_else(|| eff.position.filter(|p| *p != 0 && eff.size != base.size));
    RunProps {
        font: eff.font.filter(|_| !same_fonts),
        font_east_asia: eff.font_east_asia.filter(|_| !same_fonts),
        font_cs: eff.font_cs.filter(|_| !same_fonts),
        vert_align: own(eff.vert_align.as_ref(), base.vert_align.as_ref()),
        highlight: own(eff.highlight.as_ref(), base.highlight.as_ref()),
        shading: own(eff.shading.as_ref(), base.shading.as_ref()),
        size: own(eff.size.as_ref(), base.size.as_ref())
            .or(eff.size.filter(|_| position.is_some())),
        bold: own(eff.bold.as_ref(), base.bold.as_ref()),
        italic: own(eff.italic.as_ref(), base.italic.as_ref()),
        underline: eff.underline.filter(|_| !same_line),
        underline_color: eff.underline_color.filter(|_| !same_line),
        strike: eff.strike.filter(|_| !same_strike),
        double_strike: eff.double_strike.filter(|_| !same_strike),
        caps: own(eff.caps.as_ref(), base.caps.as_ref()),
        small_caps: own(eff.small_caps.as_ref(), base.small_caps.as_ref()),
        color: own(eff.color.as_ref(), base.color.as_ref()),
        spacing: own(eff.spacing.as_ref(), base.spacing.as_ref()),
        kern: own(eff.kern.as_ref(), base.kern.as_ref()),
        scale: own(eff.scale.as_ref(), base.scale.as_ref()),
        hidden: own(eff.hidden.as_ref(), base.hidden.as_ref()),
        outline: own(eff.outline.as_ref(), base.outline.as_ref()),
        shadow: own(eff.shadow.as_ref(), base.shadow.as_ref()),
        emboss: eff.emboss.filter(|_| !same_relief),
        imprint: eff.imprint.filter(|_| !same_relief),
        lang: own(eff.lang.as_ref(), base.lang.as_ref()),
        no_proof: own(eff.no_proof.as_ref(), base.no_proof.as_ref()),
        effects: own(eff.effects.as_ref(), base.effects.as_ref()),
        position,
        ..RunProps::default()
    }
}

/// Paragraph properties of the table's style chain (§17.7.6: a table style's `w:pPr` applies
/// to the paragraphs of its cells), `None` when it sets none.
fn table_style_ppr(doc: &Document, t: &Table) -> Option<ParaProps> {
    let id = t.props.style.as_ref()?;
    let mut p = ParaProps::default();
    for s in doc.styles.chain(id) {
        p = s.ppr.inherit(&p);
    }
    (p != ParaProps::default()).then_some(p)
}

/// Borders of `t`: its own, else those of the nearest table style defining some (§17.7.6).
fn table_borders(doc: &Document, t: &Table) -> Borders {
    if let Some(b) = &t.props.borders {
        return b.clone();
    }
    if let Some(id) = &t.props.style {
        for s in doc.styles.chain(id).iter().rev() {
            if let Some(b) = s.tblpr.as_ref().and_then(|p| p.borders.clone()) {
                return b;
            }
        }
    }
    Borders::default()
}

impl<'a> Ctx<'a> {
    fn new(doc: &'a Document, prefix: &'static str) -> Self {
        Ctx {
            doc,
            style_names: style_names(doc, StyleKind::Paragraph),
            text_names: style_names(doc, StyleKind::Character),
            para_styles: Vec::new(),
            para_index: HashMap::new(),
            page_numbers: HashMap::new(),
            lines_off: false,
            line_restart: None,
            drop_cap: None,
            text_styles: HashMap::new(),
            text_order: Vec::new(),
            fonts: Vec::new(),
            table_styles: String::new(),
            cell_styles: HashMap::new(),
            tables: 0,
            pictures: Pictures {
                media: Some(&doc.media),
                prefix,
                ..Pictures::default()
            },
            page_text_width: 0,
            lists: String::new(),
            list_styles: std::collections::HashSet::new(),
            common_lists: doc
                .styles
                .styles
                .iter()
                .filter_map(|s| Some(style_num(doc, s)?.num_id))
                .collect(),
            lists_used: std::collections::HashSet::new(),
            list_ids: HashMap::new(),
            last_list: None,
            list_count: 0,
            list_open: false,
            tocs: 0,
            prefix,
            footnotes: 0,
            endnotes: 0,
            comments_started: std::collections::HashSet::new(),
            changes: Vec::new(),
            change_count: 0,
            next_is_para: false,
            joined: None,
            sequences: std::collections::BTreeSet::new(),
            bookmarks: HashMap::new(),
        }
    }

    /// The automatic styles the written blocks use (paragraph, text, list, table, graphic).
    fn automatic_styles(&mut self) -> String {
        let mut out = String::new();
        for (i, k) in self.para_styles.iter().enumerate() {
            let master = k
                .master
                .as_ref()
                .map(|m| format!(r#" style:master-page-name="{m}""#))
                .unwrap_or_default();
            let mut attrs = para_attrs(&k.props);
            if let Some(n) = k.line_number {
                attrs.push_str(&format!(r#" text:line-number="{n}""#));
            }
            if let Some(n) = k.master.as_ref().and_then(|m| self.page_numbers.get(m)) {
                attrs.push_str(&format!(r#" style:page-number="{n}""#));
            }
            if let Some(b) = k.break_after {
                // §20.184 fo:break-after
                attrs.push_str(&format!(r#" fo:break-after="{b}""#));
            }
            let mut text = text_attrs(&k.mark) + &hyphenate(&k.props);
            if !text.is_empty() {
                text = format!("<style:text-properties{text}/>");
            }
            out.push_str(&format!(
                r#"<style:style style:name="{}P{}" style:family="paragraph" style:parent-style-name="{}"{master}><style:paragraph-properties{attrs}>{}{}</style:paragraph-properties>{text}</style:style>"#,
                self.prefix,
                i + 1,
                escape(k.style.as_deref().unwrap_or("Standard")),
                tab_stops(k.props.tabs.as_ref()),
                k.drop_cap.as_deref().unwrap_or_default()
            ));
        }
        for (i, r) in self.text_order.iter().enumerate() {
            let parent = r
                .style
                .as_ref()
                .and_then(|id| self.text_names.get(id))
                .map(|n| format!(r#" style:parent-style-name="{}""#, escape(n)))
                .unwrap_or_default();
            out.push_str(&format!(
                r#"<style:style style:name="{}T{}" style:family="text"{parent}><style:text-properties{}/></style:style>"#,
                self.prefix,
                i + 1,
                text_attrs(r)
            ));
        }
        out.push_str(&self.lists);
        out.push_str(&self.table_styles);
        out.push_str(&std::mem::take(&mut self.pictures.xml));
        out
    }

    /// What comes before the text of a body, header or footer: `text:tracked-changes`
    /// (ODF 1.3 Part 3, §5.5.2) and the declarations of its fields.
    fn prelude(&mut self) -> String {
        let changes = std::mem::take(&mut self.changes);
        let mut out = String::new();
        if !changes.is_empty() {
            out = format!(
                "<text:tracked-changes>{}</text:tracked-changes>",
                changes.concat()
            );
        }
        out + &self.sequence_decls()
    }

    /// `text:sequence-decls` (ODF 1.3 Part 3, §7.4.11) of the sequences written since the last.
    fn sequence_decls(&mut self) -> String {
        if self.sequences.is_empty() {
            return String::new();
        }
        let mut decls = String::new();
        for n in std::mem::take(&mut self.sequences) {
            decls.push_str(&format!(
                r#"<text:sequence-decl text:display-outline-level="0" text:name="{}"/>"#,
                escape(&n)
            ));
        }
        format!("<text:sequence-decls>{decls}</text:sequence-decls>")
    }

    /// Blocks of a header or footer (`style:header`…, ODF 1.3 Part 3, §16.11).
    fn region(&mut self, tag: &str, blocks: Option<&Vec<Block>>, shown: bool) -> String {
        let Some(blocks) = blocks else {
            return String::new();
        };
        let mut out = String::new();
        self.blocks(&mut out, blocks, None, None, 0);
        // One that is switched off is an element of ours: with §19.475 style:display other
        // applications show those of left and first pages all the same.
        let ns = if shown { "style" } else { "bo" };
        format!("<{ns}:{tag}>{}{out}</{ns}:{tag}>", self.prelude())
    }
}

/// The paragraph properties of `style:default-style`: widows and orphans are controlled unless
/// the document says otherwise (ECMA-376 Part 1, §17.3.1.44; ODF's default is not to), at most
/// `consecutiveHyphenLimit` lines in a row end hyphenated (§17.15.1.22; ODF §20.197).
fn default_para_attrs(doc: &Document) -> String {
    let mut p = doc.default_para.clone();
    p.widow_control = p.widow_control.or(Some(true));
    let mut a = para_attrs(&p);
    let h = &doc.hyphenation;
    if h.auto {
        if let Some(n) = h.consecutive_limit.filter(|n| *n > 0) {
            a.push_str(&format!(r#" fo:hyphenation-ladder-count="{n}""#));
        }
        if let Some(z) = h.zone {
            a.push_str(&format!(r#" loext:hyphenation-zone="{}""#, fmt_pt(z)));
        }
    }
    a
}

/// §20.195 fo:hyphenate of the default style: automatic hyphenation of the document
/// (ECMA-376 Part 1, §17.15.1.10 autoHyphenation, §17.15.1.37 doNotHyphenateCaps).
fn default_hyphenation(doc: &Document) -> String {
    if !doc.hyphenation.auto {
        return String::new();
    }
    let caps = if doc.hyphenation.no_caps {
        r#" loext:hyphenation-no-caps="true""#
    } else {
        ""
    };
    format!(r#" fo:hyphenate="true"{caps}"#)
}

/// Serialize `doc` as an `.odt` package.
pub fn write_odt(doc: &Document) -> Result<Vec<u8>> {
    write_odt_with(doc, &BTreeMap::new())
}

/// [`write_odt`] with the charts that the pictures of these media parts stand for (§11).
pub fn write_odt_with(
    doc: &Document,
    charts: &BTreeMap<String, crate::OdpChart>,
) -> Result<Vec<u8>> {
    let mut ctx = Ctx::new(doc, "");
    ctx.pictures.charts = Some(charts);
    let default_run = with_real_fonts(&doc.default_run, &doc.theme_fonts);
    ctx.add_fonts(&default_run);
    for s in &doc.styles.styles {
        if matches!(s.kind, StyleKind::Paragraph | StyleKind::Character) {
            ctx.add_fonts(&with_real_fonts(&s.rpr, &doc.theme_fonts));
        }
    }
    // List styles of paragraph styles, written among the common styles.
    let mut common = Ctx::new(doc, "");
    let mut ids: Vec<i32> = common.common_lists.drain().collect();
    ids.sort_unstable();
    for id in ids {
        common.list_style(id);
    }
    for f in &common.fonts {
        ctx.add_font(Some(f));
    }
    let mut body = String::new();
    let mut section_styles = String::new();
    let line_numbers = doc.sections.iter().find_map(|s| s.line_numbers);
    let own_first = first_page_masters(doc);
    for (si, section) in doc.sections.iter().enumerate() {
        // One line numbering for the document (§16.31); a section without numbering has its
        // paragraphs unnumbered, a section that restarts it restarts at its first paragraph.
        ctx.lines_off = line_numbers.is_some() && section.line_numbers.is_none();
        ctx.line_restart = section.line_numbers.and_then(|l| {
            (l.start > 0 || (si > 0 && l.restart == bo_model::LineNumberRestart::NewSection))
                .then(|| l.start.saturating_add(1))
        });
        ctx.page_text_width = text_width(doc, section);
        if si > 0 && continues_page(&doc.sections[si - 1], section) {
            // §5.4 text:section: a section on the same page (ECMA-376 Part 1, §17.18.77
            // continuous) with its columns in a section style (§17.11).
            section_styles.push_str(&format!(
                r#"<style:style style:name="Sect{n}" style:family="section"><style:section-properties>{}</style:section-properties></style:style>"#,
                columns_xml(&section.columns),
                n = si + 1
            ));
            body.push_str(&format!(
                r#"<text:section text:style-name="Sect{n}" text:name="Section{n}">"#,
                n = si + 1
            ));
            ctx.blocks(&mut body, &section.blocks, None, None, 0);
            body.push_str("</text:section>");
            continue;
        }
        let master = match (si, own_first[si]) {
            (0, true) => Some("StandardFirst".to_owned()),
            (0, false) => section.page_number_start.map(|_| "Standard".to_owned()),
            (_, true) => Some(format!("Section{}First", si + 1)),
            (_, false) => Some(format!("Section{}", si + 1)),
        };
        if let (Some(m), Some(n)) = (&master, section.page_number_start) {
            ctx.page_numbers.insert(m.clone(), n);
        }
        ctx.blocks(&mut body, &section.blocks, master.as_deref(), None, 0);
    }
    body.insert_str(0, &ctx.prelude());
    let body_styles = ctx.automatic_styles() + &section_styles;

    // Headers and footers live in styles.xml with their own automatic styles; their pictures
    // join the body's in Pictures/.
    let mut hf = Ctx::new(doc, "M");
    hf.fonts = std::mem::take(&mut ctx.fonts);
    hf.pictures = std::mem::take(&mut ctx.pictures);
    hf.pictures.prefix = "M";
    hf.pictures.styles.clear();
    let default_sections = [bo_model::Section::default()];
    let sections: &[bo_model::Section] = if doc.sections.is_empty() {
        &default_sections
    } else {
        &doc.sections
    };
    let mut masters = String::new();
    let mut layouts = String::new();
    // Headers and footers as they show, of all, left and first pages.
    let (mut headers, mut footers) = ([None; 3], [None; 3]);
    for (i, sec) in sections.iter().enumerate() {
        let name = if i == 0 {
            "Standard".to_owned()
        } else {
            format!("Section{}", i + 1)
        };
        // §17.10.5: a section without a header of a kind shows that of the one before it.
        for (shown, own) in [(&mut headers, &sec.headers), (&mut footers, &sec.footers)] {
            for (shown, own) in shown.iter_mut().zip([&own.default, &own.even, &own.first]) {
                *shown = own.as_ref().or(*shown);
            }
        }
        hf.page_text_width = text_width(doc, sec);
        let mut regions = String::new();
        let mut first_regions = String::new();
        let own_first = own_first.get(i).copied().unwrap_or(false);
        let active = [true, doc.even_and_odd_headers, sec.title_page];
        for (tag, x, own) in [
            ("header", &headers, &sec.headers),
            ("footer", &footers, &sec.footers),
        ] {
            // One that is switched off is written where it is, not where it is inherited.
            let even = x[1].filter(|_| active[1]).or(own.even.as_ref());
            let first = own.first.as_ref().filter(|_| !own_first);
            if own_first {
                first_regions.push_str(&hf.region(tag, x[2], true));
            }
            // §16.10–§16.15: the header, then those of left and of first pages.
            let variants = hf.region(&format!("{tag}-left"), even, active[1])
                + &hf.region(&format!("{tag}-first"), first, false);
            if x[0].is_some() {
                regions.push_str(&hf.region(tag, x[0], true));
            } else if !variants.is_empty() {
                // A left page variant only follows a style:header (footer): an empty one stands
                // for the missing default. Hidden, it would switch off the other too.
                if active[1] && even.is_some() {
                    regions.push_str(&format!(
                        r#"<style:{tag} bo:absent="true"><text:p/></style:{tag}>"#
                    ));
                }
            }
            regions.push_str(&variants);
        }
        let has =
            |x: &[Option<&Vec<Block>>; 3]| x.iter().zip(active).any(|(x, a)| a && x.is_some());
        layouts.push_str(&page_layout(
            &format!("pm{}", i + 1),
            doc,
            sec,
            has(&headers),
            has(&footers),
        ));
        masters.push_str(&format!(
            r#"<style:master-page style:name="{name}" style:page-layout-name="pm{}">{regions}</style:master-page>"#,
            i + 1
        ));
        if own_first {
            masters.push_str(&format!(
                r#"<style:master-page style:name="{name}First" style:page-layout-name="pm{}" style:next-style-name="{name}">{first_regions}</style:master-page>"#,
                i + 1
            ));
        }
    }
    let hf_styles = hf.automatic_styles();
    let fonts = std::mem::take(&mut hf.fonts);

    // content.xml (ODF 1.3 Part 3, §3.1.3.2 office:document-content)
    let mut content =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {XMLNS}>");
    content.push_str(&font_decls(&fonts));
    content.push_str("<office:automatic-styles>");
    content.push_str(&body_styles);
    content.push_str("</office:automatic-styles><office:body><office:text>");
    content.push_str(&body);
    content.push_str("</office:text></office:body></office:document-content>");

    // styles.xml (§3.1.3.3 office:document-styles)
    let mut styles =
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {XMLNS}>");
    styles.push_str(&font_decls(&fonts));
    styles.push_str(&format!(
        r#"<office:styles><style:default-style style:family="paragraph"><style:paragraph-properties{}>{}</style:paragraph-properties><style:text-properties{}/></style:default-style>{}{}{}{}</office:styles>"#,
        default_para_attrs(doc),
        tab_stops(written_tabs(&doc.default_para, &ParaProps::default()).as_ref()),
        text_attrs(&default_run) + &default_hyphenation(doc),
        common.lists,
        common_styles(doc, &ctx.style_names) + &common_text_styles(doc, &ctx.text_names),
        notes_configuration("footnote", &sections[0].footnote_pr.over(&doc.footnote_pr)),
        notes_configuration("endnote", &sections[0].endnote_pr.over(&doc.endnote_pr)),
    ));
    if let Some(l) = line_numbers {
        // Inserted before </office:styles>.
        let cut = styles.len() - "</office:styles>".len();
        styles.insert_str(cut, &linenumbering_configuration(&l));
    }
    styles.push_str("<office:automatic-styles>");
    styles.push_str(&layouts);
    styles.push_str(&hf_styles);
    styles.push_str("</office:automatic-styles><office:master-styles>");
    styles.push_str(&masters);
    styles.push_str("</office:master-styles></office:document-styles>");

    let mut files = vec![
        ("content.xml", "text/xml", content.into_bytes()),
        ("styles.xml", "text/xml", styles.into_bytes()),
        ("meta.xml", "text/xml", meta_xml()),
    ];
    for (path, mime, bytes) in &hf.pictures.files {
        files.push((path.as_str(), mime, bytes.clone()));
    }
    OdfPackage::write(MIME_ODT, &files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_odt;
    use bo_model::{Color, HalfPoints, Paragraph, Run, Section, Twips};

    fn rp(f: impl FnOnce(&mut RunProps)) -> RunProps {
        let mut r = RunProps::default();
        f(&mut r);
        r
    }

    pub(crate) fn sample() -> Document {
        let para = |props: ParaProps, runs: Vec<Run>| Block::Paragraph(Paragraph::new(props, runs));
        Document {
            default_run: rp(|r| {
                r.font = Some("Times New Roman".into());
                r.size = Some(HalfPoints(26));
            }),
            default_para: ParaProps {
                space_after: Some(Twips(120)),
                ..Default::default()
            },
            sections: vec![
                Section {
                    page: PageSetup::default(),
                    blocks: vec![
                        para(
                            ParaProps {
                                align: Some(Alignment::Center),
                                ..Default::default()
                            },
                            vec![Run::text(
                                "CỘNG HÒA XÃ HỘI CHỦ NGHĨA VIỆT NAM",
                                rp(|r| r.bold = Some(true)),
                            )],
                        ),
                        para(
                            ParaProps {
                                align: Some(Alignment::Justify),
                                indent_first_line: Some(Twips(567)),
                                indent_left: Some(Twips(-120)),
                                indent_right: Some(Twips(15)),
                                space_before: Some(Twips(60)),
                                line_spacing: Some(LineSpacing::Auto(360)),
                                ..Default::default()
                            },
                            vec![
                                Run::text("  Đậm ", rp(|r| r.bold = Some(true))),
                                Run::text("nghiêng", rp(|r| r.italic = Some(true))),
                                Run {
                                    props: RunProps::default(),
                                    content: vec![
                                        RunContent::Text(" a  b ".into()),
                                        RunContent::Tab,
                                        RunContent::Text(" c".into()),
                                        RunContent::LineBreak,
                                        RunContent::Text(" d <&> ".into()),
                                    ],
                                },
                                Run::text(
                                    "gạch",
                                    rp(|r| {
                                        r.underline = Some(Underline::Double);
                                        r.strike = Some(true);
                                        r.color = Some(Color {
                                            r: 0xC0,
                                            g: 0,
                                            b: 0x10,
                                        });
                                        r.size = Some(HalfPoints(29));
                                        r.font = Some("Arial".into());
                                    }),
                                ),
                                Run::text("đơn", rp(|r| r.underline = Some(Underline::Single))),
                                Run {
                                    props: RunProps::default(),
                                    content: vec![RunContent::PageBreak],
                                },
                            ],
                        ),
                        para(
                            ParaProps {
                                line_spacing: Some(LineSpacing::Exact(Twips(300))),
                                page_break_before: Some(true),
                                ..Default::default()
                            },
                            vec![Run::text("x", RunProps::default())],
                        ),
                        para(ParaProps::default(), vec![]),
                    ],
                    ..Section::default()
                },
                Section {
                    page: PageSetup {
                        width: Twips(16_838),
                        height: Twips(11_906),
                        ..PageSetup::default()
                    },
                    blocks: vec![para(
                        ParaProps {
                            line_spacing: Some(LineSpacing::AtLeast(Twips(280))),
                            align: Some(Alignment::Right),
                            ..Default::default()
                        },
                        vec![Run::text("Ngang", rp(|r| r.italic = Some(false)))],
                    )],
                    ..Section::default()
                },
            ],
            ..Document::default()
        }
    }

    #[test]
    fn round_trip() {
        let doc = sample();
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back, doc);
    }

    fn black(size: u32) -> bo_model::Border {
        bo_model::Border {
            color: Some(Color { r: 0, g: 0, b: 0 }),
            ..bo_model::Border::single(size)
        }
    }

    fn cell(text: &str, f: impl FnOnce(&mut bo_model::CellProps)) -> bo_model::Cell {
        let mut props = bo_model::CellProps::default();
        f(&mut props);
        bo_model::Cell {
            props,
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                if text.is_empty() {
                    vec![]
                } else {
                    vec![Run::text(text, RunProps::default())]
                },
            ))],
        }
    }

    fn table_doc() -> Document {
        use bo_model::{Border, Borders, CellVAlign, HeightRule, Row, RowProps, Table, VMerge};
        let red = Border {
            color: Some(Color {
                r: 0xC0,
                g: 0,
                b: 0,
            }),
            ..Border::single(12)
        };
        let boxed = Borders {
            top: Some(red.clone()),
            bottom: Some(black(4)),
            left: Some(red.clone()),
            right: Some(red),
            ..Borders::default()
        };
        let fixed = bo_model::TableProps {
            fixed_layout: true,
            ..Default::default()
        };
        let inner = Table {
            props: fixed.clone(),
            grid: vec![Twips(1000), Twips(1000)],
            rows: vec![Row {
                props: RowProps::default(),
                cells: vec![cell("x", |_| {}), cell("y", |_| {})],
            }],
            ..Table::default()
        };
        let mut nested = cell("trước", |c| c.grid_span = 2);
        nested.blocks.push(Block::Table(inner));
        nested.blocks.push(Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![],
        )));
        let table = Table {
            props: bo_model::TableProps {
                align: Some(Alignment::Center),
                ..fixed.clone()
            },
            grid: vec![Twips(2000), Twips(3000), Twips(2500)],
            rows: vec![
                Row {
                    props: RowProps {
                        header: true,
                        ..RowProps::default()
                    },
                    cells: vec![
                        cell("Tiêu đề", |c| {
                            c.grid_span = 2;
                            c.shading = Some(Color {
                                r: 0xDD,
                                g: 0xEE,
                                b: 0xFF,
                            });
                            c.v_align = Some(CellVAlign::Center);
                            c.borders = Some(boxed.clone());
                        }),
                        cell("B", |c| c.v_align = Some(CellVAlign::Bottom)),
                    ],
                },
                Row {
                    props: RowProps {
                        cant_split: true,
                        ..RowProps::default()
                    },
                    cells: vec![
                        cell("Gộp dọc", |c| c.v_merge = Some(VMerge::Restart)),
                        cell("D", |_| {}),
                        cell("", |_| {}),
                    ],
                },
                Row {
                    props: RowProps {
                        height: Some((Twips(400), HeightRule::Exact)),
                        ..RowProps::default()
                    },
                    cells: vec![cell("", |c| c.v_merge = Some(VMerge::Continue)), nested],
                },
            ],
            ..Table::default()
        };
        Document {
            sections: vec![
                Section {
                    blocks: vec![
                        Block::Paragraph(Paragraph::new(
                            ParaProps::default(),
                            vec![Run::text("Bảng:", RunProps::default())],
                        )),
                        Block::Table(table),
                        Block::Paragraph(Paragraph::new(ParaProps::default(), vec![])),
                    ],
                    ..Section::default()
                },
                // A section starting with a table keeps its page.
                Section {
                    page: PageSetup {
                        width: Twips(16_838),
                        height: Twips(11_906),
                        ..PageSetup::default()
                    },
                    blocks: vec![
                        Block::Table(Table {
                            props: fixed,
                            grid: vec![Twips(3000)],
                            rows: vec![Row {
                                props: RowProps::default(),
                                cells: vec![cell("ngang", |_| {})],
                            }],
                            ..Table::default()
                        }),
                        Block::Paragraph(Paragraph::new(ParaProps::default(), vec![])),
                    ],
                    ..Section::default()
                },
            ],
            ..Document::default()
        }
    }

    #[test]
    fn tables_round_trip() {
        let doc = table_doc();
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back.sections, doc.sections);
    }

    #[test]
    fn a_merged_cells_borders_indent_and_margins_round_trip() {
        use bo_model::{Borders, Row, RowProps, Table, TableProps, VMerge};
        let line = |top, bottom, side: u32| {
            let b = |n: u32| (n > 0).then(|| black(n));
            Some(Borders {
                top: b(top),
                bottom: b(bottom),
                left: b(side),
                right: b(side),
                ..Borders::default()
            })
        };
        let row = |merge, borders| Row {
            props: RowProps::default(),
            cells: vec![
                cell("", |c| {
                    c.v_merge = Some(merge);
                    c.borders = borders;
                }),
                cell("x", |_| {}),
            ],
        };
        let mut doc = Document {
            sections: vec![Section {
                blocks: vec![
                    Block::Table(Table {
                        props: TableProps {
                            fixed_layout: true,
                            indent: Some(Twips(400)),
                            cell_margin: Some((Twips(60), Twips(80))),
                            cell_margin_vertical: Some((Twips(20), Twips(40))),
                            ..TableProps::default()
                        },
                        grid: vec![Twips(2000), Twips(2000)],
                        rows: vec![
                            row(VMerge::Restart, line(24, 4, 8)),
                            row(VMerge::Continue, line(0, 4, 8)),
                            row(VMerge::Continue, line(0, 16, 8)),
                        ],
                        ..Table::default()
                    }),
                    Block::Paragraph(Paragraph::new(ParaProps::default(), vec![])),
                ],
                ..Section::default()
            }],
            ..Document::default()
        };
        let table = |d: &Document| match d.sections[0].blocks.first() {
            Some(Block::Table(t)) => t.clone(),
            _ => panic!("table expected"),
        };
        let back = table(&read_odt(&write_odt(&doc).unwrap()).unwrap());
        assert_eq!(back.props, table(&doc).props);
        let sides = |t: &Table, r: usize| t.rows[r].cells[0].props.borders.clone().unwrap();
        // The heavy bottom line of the lowest part, not the thin one of the first.
        assert_eq!(sides(&back, 0).top, Some(black(24)));
        assert_eq!(sides(&back, 2).bottom, Some(black(16)));
        assert_eq!(sides(&back, 1).left, Some(black(8)));
        assert_eq!(sides(&back, 2).top, None);
        // An older document: its indent places the text, ODF's margin the table's edge.
        doc.compat_mode = Some(14);
        let back = table(&read_odt(&write_odt(&doc).unwrap()).unwrap());
        assert_eq!(back.props.indent, Some(Twips(340)));
    }

    #[test]
    fn capitals_and_character_styles_round_trip() {
        use bo_model::{Style, StyleKind};
        let mut doc = sample();
        let mut base = Style::new("Strong", "Strong", StyleKind::Character);
        base.rpr.bold = Some(true);
        let mut shout = Style::new("LoudText", "Loud Text", StyleKind::Character);
        shout.based_on = Some("Strong".into());
        shout.rpr.caps = Some(true);
        shout.custom = true;
        doc.styles.styles.extend([base, shout]);
        let runs = vec![
            Run::text("a", rp(|r| r.style = Some("LoudText".into()))),
            Run::text(
                "b",
                rp(|r| {
                    r.style = Some("LoudText".into());
                    r.caps = Some(false);
                    r.italic = Some(true);
                }),
            ),
            Run::text("c", rp(|r| r.small_caps = Some(true))),
            Run::text("d", rp(|r| r.caps = Some(true))),
        ];
        doc.sections[0].blocks[0] =
            Block::Paragraph(Paragraph::new(ParaProps::default(), runs.clone()));
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        let Some(Block::Paragraph(p)) = back.sections[0].blocks.first() else {
            panic!("paragraph expected");
        };
        assert_eq!(p.runs, runs);
        assert_eq!(back.styles, doc.styles);
    }

    #[test]
    fn table_style_borders_are_written_on_the_cells() {
        use bo_model::{Borders, Row, RowProps, Style, StyleKind, Table, TableProps};
        let grid = black(4);
        let mut doc = Document::default();
        let mut style = Style::new("TableGrid", "Table Grid", StyleKind::Table);
        style.tblpr = Some(TableProps {
            borders: Some(Borders::all(&grid)),
            ..TableProps::default()
        });
        doc.styles.styles.push(style);
        doc.sections = vec![Section {
            blocks: vec![Block::Table(Table {
                props: TableProps {
                    style: Some("TableGrid".into()),
                    ..TableProps::default()
                },
                grid: vec![Twips(2000), Twips(2000)],
                rows: vec![
                    Row {
                        props: RowProps::default(),
                        cells: vec![cell("a", |_| {}), cell("b", |_| {})],
                    };
                    2
                ],
                ..Table::default()
            })],
            ..Section::default()
        }];
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        let Some(Block::Table(t)) = back.sections[0].blocks.first() else {
            panic!("table expected");
        };
        for row in &t.rows {
            for c in &row.cells {
                assert_eq!(
                    c.props.borders,
                    Some(Borders {
                        inside_h: None,
                        inside_v: None,
                        ..Borders::all(&grid)
                    })
                );
            }
        }
    }

    #[test]
    fn pictures_round_trip() {
        use bo_model::{Anchor, Emu, Image, Wrap};
        use std::sync::Arc;
        let pic = |media: &str, anchor: Option<Anchor>, description: &str| {
            RunContent::Image(Box::new(Image {
                label: None,
                media: media.into(),
                width: Emu(914_400),
                height: Emu(635 * 720),
                anchor,
                crop: None,
                rotation: 0,
                description: description.into(),
                shape: None,
                format: None,
                ole: None,
                src: None,
            }))
        };
        let float = |wrap, behind| Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu(635 * 200),
            y: Emu(635 * 100),
            wrap,
            behind,
            dist: [Emu(0), Emu(0), Emu(635 * 180), Emu(635 * 180)],
            ..Anchor::default()
        };
        let mut doc = Document::default();
        doc.media.insert(
            "/word/media/image1.png".into(),
            Arc::new(b"\x89PNG fake".to_vec()),
        );
        doc.media.insert(
            "/word/media/image2.jpeg".into(),
            Arc::new(b"JFIF fake".to_vec()),
        );
        doc.sections = vec![Section {
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run {
                    props: RunProps::default(),
                    content: vec![
                        RunContent::Text("Ảnh ".into()),
                        pic("/word/media/image1.png", None, "Logo <công ty>"),
                        RunContent::Text(" giữa".into()),
                        pic(
                            "/word/media/image2.jpeg",
                            Some(float(Wrap::Square, false)),
                            "",
                        ),
                        pic("/word/media/image1.png", Some(float(Wrap::None, true)), ""),
                    ],
                }],
            ))],
            ..Section::default()
        }];
        let bytes = write_odt(&doc).unwrap();
        let pkg = crate::package::OdfPackage::read(&bytes).unwrap();
        // One file per picture, whatever the number of uses.
        let pictures: Vec<_> = pkg
            .files
            .iter()
            .filter(|(n, _)| n.starts_with("Pictures/"))
            .map(|(n, _)| n.as_str())
            .collect();
        assert_eq!(pictures, ["Pictures/image1.png", "Pictures/image2.jpeg"]);
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back.sections, doc.sections);
        assert_eq!(back.media, doc.media);
    }

    #[test]
    fn style_formatting_is_written_where_it_differs_from_the_defaults() {
        use bo_model::{Row, RowProps, Style, StyleKind, Table, TableProps};
        let mut doc = Document {
            default_para: ParaProps {
                space_after: Some(Twips(160)),
                ..ParaProps::default()
            },
            default_run: rp(|r| r.size = Some(HalfPoints(22))),
            ..Document::default()
        };
        let mut heading = Style::new("Heading1", "heading 1", StyleKind::Paragraph);
        heading.ppr.space_before = Some(Twips(240));
        heading.rpr.bold = Some(true);
        heading.rpr.size = Some(HalfPoints(32));
        let mut grid = Style::new("TableGrid", "Table Grid", StyleKind::Table);
        grid.ppr.space_after = Some(Twips(0));
        let mut strong = Style::new("Strong", "Strong", StyleKind::Character);
        strong.rpr.italic = Some(true);
        doc.styles.styles.extend([heading, grid, strong]);
        let heading_para = Paragraph::new(
            ParaProps {
                style: Some("Heading1".into()),
                ..ParaProps::default()
            },
            vec![
                Run::text("Tiêu đề ", RunProps::default()),
                Run::text("nhấn", rp(|r| r.style = Some("Strong".into()))),
            ],
        );
        doc.sections = vec![Section {
            blocks: vec![
                Block::Paragraph(heading_para),
                Block::Table(Table {
                    props: TableProps {
                        style: Some("TableGrid".into()),
                        ..TableProps::default()
                    },
                    grid: vec![Twips(2000)],
                    rows: vec![Row {
                        props: RowProps::default(),
                        cells: vec![cell("ô", |_| {})],
                    }],
                    ..Table::default()
                }),
            ],
            ..Section::default()
        }];
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        let Some(Block::Paragraph(h)) = back.sections[0].blocks.first() else {
            panic!("paragraph expected");
        };
        // What the named style sets stays in the style.
        assert_eq!(
            h.props,
            ParaProps {
                style: Some("Heading1".into()),
                ..ParaProps::default()
            }
        );
        assert_eq!(h.runs[0].props, RunProps::default());
        let style = back.style("Heading1").expect("heading 1 is kept");
        assert_eq!(style.name, "heading 1");
        assert_eq!(style.ppr.space_before, Some(Twips(240)));
        assert_eq!(style.rpr.size, Some(HalfPoints(32)));
        // So does what its character style sets.
        assert_eq!(h.runs[1].props, rp(|r| r.style = Some("Strong".into())));
        assert_eq!(back.styles.resolve_character("Strong").italic, Some(true));
        let Some(Block::Table(t)) = back.sections[0].blocks.get(1) else {
            panic!("table expected");
        };
        let Some(Block::Paragraph(p)) = t.rows[0].cells[0].blocks.first() else {
            panic!("cell paragraph expected");
        };
        // The table style's paragraph spacing reaches its cells.
        assert_eq!(p.props.space_after, Some(Twips(0)));
    }

    #[test]
    fn named_paragraph_styles_round_trip() {
        use bo_model::{Style, StyleKind};
        let style = |id: &str, name: &str, f: &dyn Fn(&mut Style)| {
            let mut s = Style::new(id, name, StyleKind::Paragraph);
            s.based_on = Some("Normal".into());
            s.quick = true;
            f(&mut s);
            s
        };
        let mut doc = Document::default();
        doc.styles.styles = vec![
            style("Normal", "Normal", &|s| {
                s.based_on = None;
                s.is_default = true;
                s.ppr.space_after = Some(Twips(160));
            }),
            style("Title", "Title", &|s| s.rpr.size = Some(HalfPoints(56))),
            style("Heading1", "heading 1", &|s| {
                s.next = Some("Normal".into());
                s.ppr.outline_level = Some(0);
                s.ppr.keep_next = Some(true);
                s.rpr.bold = Some(true);
            }),
            style("Heading9", "heading 9", &|s| {
                s.based_on = Some("Heading1".into());
                s.ppr.outline_level = Some(8);
            }),
            style("ListBullet", "List Bullet", &|s| {
                s.ppr.indent_left = Some(Twips(360));
            }),
            style("ListNumber", "List Number", &|_| {}),
            // Custom styles; one is named like an automatic style.
            style("KiuNghnh", "Kiểu Nghị định", &|s| {
                s.custom = true;
                s.rpr.italic = Some(true);
            }),
            style("P1", "P1", &|s| {
                s.custom = true;
                s.ppr.align = Some(Alignment::Center);
            }),
        ];
        let para = |id: Option<&str>, f: &dyn Fn(&mut ParaProps, &mut RunProps)| {
            let (mut p, mut r) = (ParaProps::default(), RunProps::default());
            p.style = id.map(str::to_owned);
            f(&mut p, &mut r);
            Block::Paragraph(Paragraph::new(p, vec![Run::text("chữ", r)]))
        };
        let mut blocks: Vec<Block> = doc
            .styles
            .styles
            .iter()
            .map(|s| para((!s.is_default).then_some(s.id.as_str()), &|_, _| {}))
            .collect();
        // Direct formatting over a style, and turning the style's bold off.
        blocks.push(para(Some("Heading1"), &|p, r| {
            p.align = Some(Alignment::Right);
            p.space_after = Some(Twips(0));
            r.bold = Some(false);
        }));
        // A heading level without a heading style.
        blocks.push(para(None, &|p, _| p.outline_level = Some(2)));
        doc.sections = vec![Section {
            blocks,
            ..Section::default()
        }];
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back.styles.styles, doc.styles.styles);
        assert_eq!(back.sections, doc.sections);
        // A second trip changes nothing more.
        assert_eq!(read_odt(&write_odt(&back).unwrap()).unwrap(), back);
    }

    /// What a named style sets beyond the basics: theme fonts under their real names, raised
    /// text, highlight, tab stops, spacing between its own paragraphs and its list.
    #[test]
    fn fonts_tabs_lists_and_positions_of_styles_round_trip() {
        use bo_model::{AbstractNum, Level, Num, NumFormat, NumRef, Numbering, Style};
        let tab = |pos: i32, align: TabAlign, leader: TabLeader| TabStop {
            pos: Twips(pos),
            align,
            leader,
        };
        let mut doc = Document::default();
        doc.theme_fonts.minor_latin = "Calibri".into();
        doc.theme_fonts.major_latin = "Cambria".into();
        doc.default_run.theme_ascii = Some("minorHAnsi".into());
        let mut normal = Style::new("Normal", "Normal", StyleKind::Paragraph);
        normal.is_default = true;
        normal.quick = true;
        let mut entry = Style::new("Entry", "Entry", StyleKind::Paragraph);
        entry.based_on = Some("Normal".into());
        entry.custom = true;
        entry.quick = true;
        entry.ppr.indent_left = Some(Twips(720));
        entry.ppr.contextual_spacing = Some(true);
        entry.ppr.tabs = Some(vec![
            tab(2880, TabAlign::Center, TabLeader::None),
            tab(9000, TabAlign::Right, TabLeader::Dot),
        ]);
        entry.rpr.theme_ascii = Some("majorHAnsi".into());
        let mut numbered = Style::new("ListNumber", "List Number", StyleKind::Paragraph);
        numbered.based_on = Some("Normal".into());
        numbered.quick = true;
        numbered.ppr.num = Some(NumRef { num_id: 4, ilvl: 0 });
        doc.styles.styles = vec![normal, entry, numbered];
        doc.numbering = Numbering {
            abstracts: vec![AbstractNum {
                id: 4,
                levels: vec![Level {
                    ilvl: 0,
                    start: 1,
                    format: NumFormat::Decimal,
                    text: "%1.".into(),
                    align: Alignment::Left,
                    ppr: ParaProps {
                        indent_left: Some(Twips(360)),
                        indent_first_line: Some(Twips(-360)),
                        ..ParaProps::default()
                    },
                    rpr: RunProps::default(),
                    restart: None,
                    suffix: "tab".into(),
                    pstyle: Some("ListNumber".into()),
                    is_lgl: false,
                    picture: None,
                }],
            }],
            nums: vec![Num {
                id: 4,
                abstract_id: 4,
                start_overrides: vec![],
            }],
            ..Numbering::default()
        };
        let para = |id: Option<&str>, f: &dyn Fn(&mut ParaProps)| {
            let mut p = ParaProps {
                style: id.map(str::to_owned),
                ..ParaProps::default()
            };
            f(&mut p);
            let runs = vec![
                Run::text("H", RunProps::default()),
                Run::text("2", rp(|r| r.vert_align = Some(VertAlign::Subscript))),
                Run::text("O", rp(|r| r.vert_align = Some(VertAlign::Superscript))),
                Run::text(
                    "vàng",
                    rp(|r| r.highlight = Color::from_highlight("yellow")),
                ),
                Run::text("nền", rp(|r| r.shading = Color::from_hex("DDEEFF"))),
            ];
            Block::Paragraph(Paragraph::new(p, runs))
        };
        doc.sections = vec![Section {
            blocks: vec![
                para(None, &|_| {}),
                para(Some("Entry"), &|_| {}),
                // The style's stops stay where they are when the paragraph has its own indent.
                para(Some("Entry"), &|p| p.indent_left = Some(Twips(1440))),
                para(Some("Entry"), &|p| {
                    p.tabs = Some(vec![
                        tab(2880, TabAlign::Clear, TabLeader::None),
                        tab(5000, TabAlign::Decimal, TabLeader::Underscore),
                    ]);
                    p.contextual_spacing = Some(false);
                }),
                para(Some("ListNumber"), &|_| {}),
                para(Some("ListNumber"), &|p| {
                    p.num = Some(NumRef { num_id: 0, ilvl: 0 });
                }),
                para(Some("ListNumber"), &|_| {}),
                para(None, &|p| p.num = Some(NumRef { num_id: 4, ilvl: 0 })),
            ],
            ..Section::default()
        }];
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        // ODF has no theme: the names the fonts stand for.
        doc.default_run = rp(|r| r.font = Some("Calibri".into()));
        doc.styles.styles[1].rpr = rp(|r| r.font = Some("Cambria".into()));
        assert_eq!(back.default_run, doc.default_run);
        assert_eq!(back.styles.styles, doc.styles.styles);
        assert_eq!(back.numbering, doc.numbering);
        assert_eq!(back.sections, doc.sections);
        assert_eq!(read_odt(&write_odt(&back).unwrap()).unwrap(), back);
    }

    #[test]
    fn lists_round_trip() {
        use bo_model::{AbstractNum, Level, Num, NumFormat, NumRef, Numbering};
        let level = |ilvl: u8, format: NumFormat, text: &str, left: i32| Level {
            ilvl,
            start: 1,
            format,
            text: text.into(),
            align: Alignment::Left,
            ppr: ParaProps {
                indent_left: Some(Twips(left)),
                indent_first_line: Some(Twips(-360)),
                ..ParaProps::default()
            },
            rpr: RunProps::default(),
            restart: None,
            suffix: "tab".into(),
            pstyle: None,
            is_lgl: false,
            picture: None,
        };
        let mut doc = Document {
            numbering: Numbering {
                abstracts: vec![
                    AbstractNum {
                        id: 3,
                        levels: vec![
                            level(0, NumFormat::Decimal, "Điều %1.", 720),
                            level(1, NumFormat::LowerLetter, "%1.%2)", 1440),
                        ],
                    },
                    AbstractNum {
                        id: 5,
                        levels: vec![level(0, NumFormat::Bullet, "–", 720)],
                    },
                ],
                nums: vec![
                    Num {
                        id: 3,
                        abstract_id: 3,
                        start_overrides: vec![],
                    },
                    Num {
                        id: 5,
                        abstract_id: 5,
                        start_overrides: vec![],
                    },
                ],
                ..Numbering::default()
            },
            ..Document::default()
        };
        // A bold label (its own text style).
        doc.numbering.abstracts[0].levels[0].rpr.bold = Some(true);
        let item = |text: &str, num: Option<(i32, u8)>| {
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    num: num.map(|(num_id, ilvl)| NumRef { num_id, ilvl }),
                    ..ParaProps::default()
                },
                vec![Run::text(text, RunProps::default())],
            ))
        };
        doc.sections = vec![Section {
            blocks: vec![
                item("Một", Some((3, 0))),
                item("a", Some((3, 1))),
                item("b", Some((3, 1))),
                item("Hai", Some((3, 0))),
                item("Chen giữa", None),
                item("Ba", Some((3, 0))),
                item("chấm", Some((5, 0))),
            ],
            ..Section::default()
        }];
        let bytes = write_odt(&doc).unwrap();
        let content = String::from_utf8(
            crate::package::OdfPackage::read(&bytes)
                .unwrap()
                .file("content.xml")
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(content.contains(r#" text:style-name="L3" text:continue-numbering="true">"#));
        assert!(content
            .contains(r#"style:num-prefix="Điều " style:num-suffix="." style:num-format="1""#));
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back.sections, doc.sections);
        assert_eq!(back.numbering, doc.numbering);
    }

    #[test]
    fn links_and_page_fields_round_trip() {
        let link = |t: &str, href: &str| Run::text(t, rp(|r| r.link = Some(href.into())));
        let field = |instr: &str, cached: &str| Run {
            props: RunProps::default(),
            content: vec![RunContent::Field {
                instr: instr.into(),
                cached: cached.into(),
                locked: false,
                codes: false,
            }],
        };
        let doc = Document {
            sections: vec![Section {
                blocks: vec![Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    vec![
                        Run::text("Xem ", RunProps::default()),
                        link("trang chủ", "https://bluestar.vn/?a=1&b=2"),
                        Run::text(", mục ", RunProps::default()),
                        link("A", "#muc-a"),
                        Run::text(". Trang ", RunProps::default()),
                        field(" PAGE  \\* MERGEFORMAT ", "3"),
                        Run::text("/", RunProps::default()),
                        field("NUMPAGES", "9"),
                    ],
                ))],
                ..Section::default()
            }],
            ..Document::default()
        };
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        let Some(Block::Paragraph(p)) = back.sections[0].blocks.first() else {
            panic!("paragraph expected");
        };
        let flat: Vec<(Option<&str>, String)> = p
            .runs
            .iter()
            .flat_map(|r| {
                r.content.iter().map(|c| {
                    let text = match c {
                        RunContent::Text(t) => t.clone(),
                        RunContent::Field { instr, cached, .. } => format!("{{{instr}={cached}}}"),
                        other => format!("{other:?}"),
                    };
                    (r.props.link.as_deref(), text)
                })
            })
            .collect();
        assert_eq!(
            flat,
            [
                (None, "Xem ".to_owned()),
                (Some("https://bluestar.vn/?a=1&b=2"), "trang chủ".to_owned()),
                (None, ", mục ".to_owned()),
                (Some("#muc-a"), "A".to_owned()),
                (None, ". Trang ".to_owned()),
                (None, "{PAGE=3}".to_owned()),
                (None, "/".to_owned()),
                (None, "{NUMPAGES=9}".to_owned()),
            ]
        );
    }

    #[test]
    fn headers_and_footers_round_trip() {
        let para = |runs: Vec<Run>| {
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    align: Some(Alignment::Center),
                    ..ParaProps::default()
                },
                runs,
            ))
        };
        let text = |t: &str| Run::text(t, rp(|r| r.bold = Some(true)));
        let page = Run {
            props: RunProps::default(),
            content: vec![
                RunContent::Text("Trang ".into()),
                RunContent::Field {
                    instr: "PAGE".into(),
                    cached: "1".into(),
                    locked: false,
                    codes: false,
                },
            ],
        };
        let mut doc = Document::default();
        let mut section = Section {
            blocks: vec![para(vec![Run::text("Thân", RunProps::default())])],
            title_page: true,
            ..Section::default()
        };
        section.page.header = Twips(567);
        section.page.footer = Twips(500);
        section.headers.default = Some(vec![para(vec![text("CÔNG TY BLUESTAR")])]);
        section.headers.first = Some(vec![para(vec![text("Trang bìa")])]);
        section.footers.default = Some(vec![para(vec![page])]);
        doc.sections = vec![section];
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let (a, b) = (&doc.sections[0], &back.sections[0]);
        assert_eq!(b.headers, a.headers);
        assert_eq!(b.footers, a.footers);
        assert!(b.title_page);
        assert_eq!(b.page, a.page);
        assert_eq!(b.blocks, a.blocks);
    }

    #[test]
    fn notes_and_tracked_changes_round_trip() {
        let note = |t: &str| {
            vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![
                    Run {
                        props: rp(|r| r.vert_align = Some(bo_model::VertAlign::Superscript)),
                        content: vec![RunContent::NoteMark],
                    },
                    Run::text(format!(" {t}"), RunProps::default()),
                ],
            ))]
        };
        let rev = |author: &str, date: Option<&str>| bo_model::RevMark {
            info: bo_model::RevisionInfo {
                id: 0,
                author: author.into(),
                date: date.map(str::to_owned),
            },
            ..bo_model::RevMark::default()
        };
        let reference = |c: RunContent| Run {
            props: rp(|r| r.vert_align = Some(bo_model::VertAlign::Superscript)),
            content: vec![c],
        };
        let mut doc = Document::default();
        doc.footnotes.insert(7, note("Chú thích một"));
        doc.endnotes.insert(2, note("Ghi chú cuối"));
        doc.sections = vec![Section {
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![
                    Run::text("Văn bản", RunProps::default()),
                    reference(RunContent::FootnoteRef(7)),
                    Run::text(
                        " cũ  <x>",
                        rp(|r| r.del = Some(rev("Nguyễn A", Some("2026-12-01T10:00:00Z")))),
                    ),
                    Run::text(" mới", rp(|r| r.ins = Some(rev("B", None)))),
                    reference(RunContent::EndnoteRef(2)),
                ],
            ))],
            ..Section::default()
        }];
        doc.endnote_pr.fmt = Some(bo_model::NumFormat::LowerRoman);
        doc.footnote_pr.start = Some(3);
        doc.footnote_pr.restart = Some(bo_model::NoteRestart::EachPage);
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        assert_eq!(back.endnote_pr, doc.endnote_pr);
        assert_eq!(back.footnote_pr, doc.footnote_pr);
        let text = |blocks: &[Block]| -> String {
            blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => Some(p),
                    _ => None,
                })
                .flat_map(|p| &p.runs)
                .flat_map(|r| &r.content)
                .map(|c| match c {
                    RunContent::Text(t) => t.clone(),
                    RunContent::FootnoteRef(id) => format!("[f{id}]"),
                    RunContent::EndnoteRef(id) => format!("[e{id}]"),
                    RunContent::NoteMark => "#".into(),
                    _ => String::new(),
                })
                .collect()
        };
        assert_eq!(
            text(&back.sections[0].blocks),
            "Văn bản[f1] cũ  <x> mới[e1]"
        );
        // §5.5 the deletion and the insertion with their author and date.
        let Block::Paragraph(p) = &back.sections[0].blocks[0] else {
            panic!("paragraph");
        };
        let marks: Vec<_> = p
            .runs
            .iter()
            .map(|r| {
                let t: String = r
                    .content
                    .iter()
                    .filter_map(|c| match c {
                        RunContent::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect();
                let who = |m: &Option<bo_model::RevMark>| {
                    m.as_ref()
                        .map(|m| (m.info.author.clone(), m.info.date.clone()))
                };
                (t, who(&r.props.del), who(&r.props.ins))
            })
            .filter(|(t, d, i)| !t.is_empty() && (d.is_some() || i.is_some()))
            .collect();
        assert_eq!(
            marks,
            [
                (
                    " cũ  <x>".to_owned(),
                    Some((
                        "Nguyễn A".to_owned(),
                        Some("2026-12-01T10:00:00Z".to_owned())
                    )),
                    None
                ),
                (" mới".to_owned(), None, Some(("B".to_owned(), None))),
            ]
        );
        assert_eq!(text(&back.footnotes[&1]), "# Chú thích một");
        assert_eq!(text(&back.endnotes[&1]), "# Ghi chú cuối");
    }

    #[test]
    fn comments_round_trip_as_annotations() {
        let mark = |c: RunContent| Run {
            props: RunProps::default(),
            content: vec![c],
        };
        let comment = |id: i32, author: &str, lines: &[&str]| bo_model::Comment {
            id,
            author: author.into(),
            initials: Some("NA".into()),
            date: Some("2026-12-01T10:00:00Z".into()),
            blocks: lines
                .iter()
                .map(|l| {
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![Run::text(*l, RunProps::default())],
                    ))
                })
                .collect(),
            ..bo_model::Comment::default()
        };
        let doc = Document {
            comments: vec![
                comment(5, "Nguyễn A", &["Xem lại", "số liệu <quý 3>"]),
                comment(9, "B", &["Tại điểm"]),
            ],
            sections: vec![Section {
                blocks: vec![
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![
                            Run::text("Trước ", RunProps::default()),
                            mark(RunContent::CommentStart(5)),
                            Run::text("đoạn một", RunProps::default()),
                        ],
                    )),
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![
                            Run::text("đoạn hai", RunProps::default()),
                            mark(RunContent::CommentEnd(5)),
                            mark(RunContent::CommentRef(5)),
                            Run::text(" sau", RunProps::default()),
                            mark(RunContent::CommentRef(9)),
                        ],
                    )),
                ],
                ..Section::default()
            }],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        if let Ok(path) = std::env::var("BO_ODT_COMMENT_SAMPLE") {
            std::fs::write(path, &bytes).unwrap();
        }
        let back = read_odt(&bytes).unwrap();
        let summary = |d: &Document| {
            d.comments
                .iter()
                .map(|c| {
                    (
                        c.author.clone(),
                        c.initials.clone(),
                        c.date.clone(),
                        c.text(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(summary(&back), summary(&doc));
        // Marks in the text: the range over both paragraphs, then the point comment.
        let marks = |d: &Document| {
            let ids: Vec<i32> = d.comments.iter().map(|c| c.id).collect();
            d.sections[0]
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Paragraph(p) => Some(p),
                    _ => None,
                })
                .flat_map(|p| {
                    p.runs
                        .iter()
                        .flat_map(|r| &r.content)
                        .chain([&RunContent::Tab])
                })
                .filter_map(|c| {
                    let i = |id: &i32| ids.iter().position(|x| x == id);
                    match c {
                        RunContent::CommentStart(id) => Some(format!("S{}", i(id)?)),
                        RunContent::CommentEnd(id) => Some(format!("E{}", i(id)?)),
                        RunContent::CommentRef(id) => Some(format!("R{}", i(id)?)),
                        RunContent::Tab => Some("|".into()),
                        RunContent::Text(t) => Some(t.clone()),
                        _ => None,
                    }
                })
                .collect::<String>()
        };
        assert_eq!(marks(&back), "Trước S0đoạn một|đoạn haiE0R0 sauR1|");
        assert_eq!(marks(&back), marks(&doc));
        // A range without its office:annotation-end ends with the body.
        let content = crate::package::OdfPackage::read(&bytes)
            .unwrap()
            .file("content.xml")
            .map(|c| String::from_utf8_lossy(c).into_owned())
            .unwrap();
        let cut = content.replace(
            r#"<office:annotation-end office:name="__Annotation__5"/>"#,
            "",
        );
        assert_ne!(cut, content);
        let odt = crate::package::OdfPackage::write(
            crate::MIME_ODT,
            &[("content.xml", "text/xml", cut.into_bytes())],
        )
        .unwrap();
        let open = read_odt(&odt).unwrap();
        assert_eq!(marks(&open), "Trước S0đoạn một|đoạn hai sauR1E0R0|");
    }

    #[test]
    fn fields_round_trip() {
        let field = |instr: &str| Run {
            props: RunProps::default(),
            content: vec![RunContent::Field {
                instr: instr.into(),
                cached: format!("[{instr}]"),
                locked: false,
                codes: false,
            }],
        };
        let instrs = [
            "PAGE",
            r"NUMPAGES \* MERGEFORMAT",
            "NUMWORDS",
            "NUMCHARS",
            "AUTHOR",
            "LASTSAVEDBY",
            "TITLE",
            "SUBJECT",
            "KEYWORDS",
            "DATE",
            "TIME",
            "FILENAME",
            r"FILENAME \p",
            r"REF _Ref123 \h",
            r"PAGEREF _Ref123 \h",
            // No element in ODF: the code goes in field marks.
            r#"DATE \@ "dd/MM/yyyy""#,
            r"SEQ Hình \* ARABIC",
        ];
        let doc = Document {
            sections: vec![Section {
                blocks: vec![Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    instrs.iter().map(|i| field(i)).collect(),
                ))],
                ..Section::default()
            }],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let Block::Paragraph(p) = &back.sections[0].blocks[0] else {
            panic!("paragraph");
        };
        let got: Vec<String> = p
            .runs
            .iter()
            .flat_map(|r| &r.content)
            .map(|c| match c {
                RunContent::Field { instr, cached, .. } => format!("{instr}={cached}"),
                RunContent::Text(t) => format!("text:{t}"),
                _ => String::new(),
            })
            .collect();
        assert_eq!(
            got,
            [
                "PAGE=[PAGE]",
                r"NUMPAGES=[NUMPAGES \* MERGEFORMAT]",
                "NUMWORDS=[NUMWORDS]",
                "NUMCHARS=[NUMCHARS]",
                "AUTHOR=[AUTHOR]",
                "LASTSAVEDBY=[LASTSAVEDBY]",
                "TITLE=[TITLE]",
                "SUBJECT=[SUBJECT]",
                "KEYWORDS=[KEYWORDS]",
                "DATE=[DATE]",
                "TIME=[TIME]",
                "FILENAME=[FILENAME]",
                r"FILENAME \p=[FILENAME \p]",
                r"REF _Ref123 \h=[REF _Ref123 \h]",
                r"PAGEREF _Ref123 \h=[PAGEREF _Ref123 \h]",
                r#"DATE \@ "dd/MM/yyyy"=[DATE \@ "dd/MM/yyyy"]"#,
                // §7.4.13 text:sequence
                r"SEQ Hình \* ARABIC=[SEQ Hình \* ARABIC]",
            ]
        );
    }

    #[test]
    fn page_columns_round_trip() {
        use bo_model::{ColumnDef, Columns};
        let section = |text: &str, columns: Columns| Section {
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(text, RunProps::default())],
            ))],
            columns,
            ..Section::default()
        };
        let page = PageSetup::default();
        let width = page.width.0 - page.margin_left.0 - page.margin_right.0;
        let unequal = Columns {
            count: 2,
            space: Twips(720),
            separator: true,
            cols: vec![
                ColumnDef {
                    width: Twips(width - 3000 - 567),
                    space: Twips(567),
                },
                ColumnDef {
                    width: Twips(3000),
                    space: Twips(0),
                },
            ],
        };
        let equal = Columns {
            count: 3,
            space: Twips(425),
            separator: false,
            cols: Vec::new(),
        };
        let doc = Document {
            sections: vec![
                section("Hai cột", unequal.clone()),
                section("Ba cột", equal.clone()),
                section("Một cột", Columns::default()),
            ],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let got: Vec<&Columns> = back.sections.iter().map(|s| &s.columns).collect();
        assert_eq!(got, [&unequal, &equal, &Columns::default()]);

        // Sections on the same page (continuous) as text:section with their own columns.
        let continuous = |text: &str, columns: Columns| Section {
            break_type: bo_model::SectionBreak::Continuous,
            ..section(text, columns)
        };
        let doc = Document {
            sections: vec![
                section("Đầu trang", Columns::default()),
                continuous("Hai cột", unequal.clone()),
                continuous("Ba cột", equal.clone()),
                continuous("Lại một cột", Columns::default()),
                section("Trang mới", equal.clone()),
            ],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        if let Ok(path) = std::env::var("BO_ODT_SECTION_SAMPLE") {
            std::fs::write(path, &bytes).unwrap();
        }
        let back = read_odt(&bytes).unwrap();
        let got: Vec<_> = back
            .sections
            .iter()
            .map(|s| (s.break_type, &s.columns, s.blocks.len()))
            .collect();
        let want: Vec<_> = doc
            .sections
            .iter()
            .map(|s| (s.break_type, &s.columns, s.blocks.len()))
            .collect();
        assert_eq!(got, want);
    }

    #[test]
    fn page_numbering_round_trips() {
        use bo_model::PageNumberFormat;
        let section = |text: &str, start: Option<u32>, fmt: PageNumberFormat, table: bool| {
            let mut sec = Section {
                blocks: vec![Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    vec![Run::text(text, RunProps::default())],
                ))],
                page_number_start: start,
                ..Section::default()
            };
            sec.layout.page_number_format = fmt;
            if table {
                sec.blocks.insert(
                    0,
                    Block::Table(bo_model::Table {
                        grid: vec![Twips(2000)],
                        rows: vec![bo_model::Row {
                            cells: vec![bo_model::Cell {
                                blocks: vec![Block::Paragraph(Paragraph::new(
                                    ParaProps::default(),
                                    vec![Run::text("ô", RunProps::default())],
                                ))],
                                ..bo_model::Cell::default()
                            }],
                            ..bo_model::Row::default()
                        }],
                        ..bo_model::Table::default()
                    }),
                );
            }
            sec
        };
        let doc = Document {
            sections: vec![
                section("Bìa", Some(0), PageNumberFormat::LowerRoman, false),
                section("Nội dung", Some(1), PageNumberFormat::Decimal, false),
                section("Phụ lục", None, PageNumberFormat::UpperLetter, true),
                section("Bảng", Some(5), PageNumberFormat::Decimal, true),
            ],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let got: Vec<_> = back
            .sections
            .iter()
            .map(|s| (s.page_number_start, s.layout.page_number_format))
            .collect();
        assert_eq!(
            got,
            [
                (Some(0), PageNumberFormat::LowerRoman),
                (Some(1), PageNumberFormat::Decimal),
                (None, PageNumberFormat::UpperLetter),
                (Some(5), PageNumberFormat::Decimal),
            ]
        );
    }

    #[test]
    fn line_numbering_round_trips() {
        use bo_model::{LineNumberRestart, LineNumbering};
        let p = |t: &str, suppress: bool| {
            Block::Paragraph(Paragraph::new(
                ParaProps {
                    suppress_line_numbers: suppress.then_some(true),
                    ..ParaProps::default()
                },
                vec![Run::text(t, RunProps::default())],
            ))
        };
        let numbered = LineNumbering {
            count_by: 5,
            start: 0,
            distance: Some(Twips(360)),
            restart: LineNumberRestart::NewPage,
        };
        let restarted = LineNumbering {
            start: 9,
            restart: LineNumberRestart::NewSection,
            ..numbered
        };
        let section = |blocks: Vec<Block>, l: Option<LineNumbering>| Section {
            blocks,
            line_numbers: l,
            ..Section::default()
        };
        let doc = Document {
            sections: vec![
                section(
                    vec![p("Một", false), p("Không đánh số", true)],
                    Some(numbered),
                ),
                section(vec![p("Phụ lục", false)], None),
                section(vec![p("Lại", false), p("Tiếp", false)], Some(restarted)),
            ],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let got: Vec<_> = back.sections.iter().map(|s| s.line_numbers).collect();
        assert_eq!(got, [Some(numbered), None, Some(restarted)]);
        let suppressed: Vec<Vec<Option<bool>>> = back
            .sections
            .iter()
            .map(|s| {
                s.blocks
                    .iter()
                    .filter_map(|b| match b {
                        Block::Paragraph(p) => Some(p.props.suppress_line_numbers),
                        _ => None,
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            suppressed,
            [vec![None, Some(true)], vec![None], vec![None, None]]
        );
    }

    #[test]
    fn drop_caps_round_trip() {
        use bo_model::{DropCap, FrameProps};
        type Para = (
            Option<FrameProps>,
            Option<bool>,
            Vec<(String, Option<HalfPoints>)>,
        );
        let cap_props = |lines: u8, h: i32| ParaProps {
            frame: Some(FrameProps {
                drop_cap: DropCap::Drop,
                lines,
                h_space: Twips(h),
                text_anchor: false,
            }),
            keep_next: Some(true),
            space_after: Some(Twips(0)),
            ..ParaProps::default()
        };
        let letter = rp(|r| {
            r.font = Some("Times New Roman".into());
            r.size = Some(HalfPoints(86));
        });
        let doc = Document {
            sections: vec![Section {
                blocks: vec![
                    Block::Paragraph(Paragraph::new(
                        cap_props(3, 113),
                        vec![Run::text("N", letter.clone())],
                    )),
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![Run::text("gày xửa ngày xưa", RunProps::default())],
                    )),
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![Run::text("Đoạn thường", RunProps::default())],
                    )),
                ],
                ..Section::default()
            }],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let got: Vec<Para> = back.sections[0]
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some((
                    p.props.frame,
                    p.props.keep_next,
                    p.runs
                        .iter()
                        .map(|r| {
                            let t: String = r
                                .content
                                .iter()
                                .filter_map(|c| match c {
                                    RunContent::Text(t) => Some(t.as_str()),
                                    _ => None,
                                })
                                .collect();
                            (t, r.props.size)
                        })
                        .collect(),
                )),
                _ => None,
            })
            .collect();
        assert_eq!(
            got,
            [
                (
                    cap_props(3, 113).frame,
                    Some(true),
                    vec![("N".to_owned(), Some(HalfPoints(86)))]
                ),
                (None, None, vec![("gày xửa ngày xưa".to_owned(), None)]),
                (None, None, vec![("Đoạn thường".to_owned(), None)]),
            ]
        );
        let Block::Paragraph(cap) = &back.sections[0].blocks[0] else {
            panic!("paragraph");
        };
        assert_eq!(cap.runs[0].props.font.as_deref(), Some("Times New Roman"));
    }

    #[test]
    fn bookmarks_round_trip() {
        let raw = |x: &str| Run {
            props: RunProps::default(),
            content: vec![RunContent::Markup(bo_model::Raw::new(x, 0))],
        };
        let doc = Document {
            sections: vec![Section {
                blocks: vec![
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![
                            raw(r#"<w:bookmarkStart w:id="7" w:name="Mục_1&amp;2"/>"#),
                            Run::text("Một", RunProps::default()),
                            raw(r#"<w:bookmarkStart w:id="3" w:name="diem"/>"#),
                            raw(r#"<w:bookmarkEnd w:id="3"/>"#),
                        ],
                    )),
                    Block::Paragraph(Paragraph::new(
                        ParaProps::default(),
                        vec![
                            Run::text("Hai", RunProps::default()),
                            raw(r#"<w:bookmarkEnd w:id="7"/>"#),
                            // An end without its start is left out.
                            raw(r#"<w:bookmarkEnd w:id="99"/>"#),
                        ],
                    )),
                ],
                ..Section::default()
            }],
            ..Document::default()
        };
        let bytes = write_odt(&doc).unwrap();
        let back = read_odt(&bytes).unwrap();
        let seq: Vec<String> = back.sections[0]
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Paragraph(p) => Some(p),
                _ => None,
            })
            .flat_map(|p| p.runs.iter().flat_map(|r| &r.content))
            .filter_map(|c| match c {
                RunContent::Markup(r) => Some(r.xml.to_string()),
                RunContent::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            seq,
            [
                r#"<w:bookmarkStart w:id="0" w:name="Mục_1&amp;2"/>"#,
                "Một",
                r#"<w:bookmarkStart w:id="1" w:name="diem"/>"#,
                r#"<w:bookmarkEnd w:id="1"/>"#,
                "Hai",
                r#"<w:bookmarkEnd w:id="0"/>"#,
            ]
        );
    }

    #[test]
    fn shapes_and_text_boxes_round_trip() {
        use bo_model::{Anchor, Emu, Image, Shape, ShapeLine, TextAnchor, Wrap};
        let shape_image = |shape: Shape, anchor: Option<Anchor>| Image {
            label: None,
            media: String::new(),
            width: Emu(635 * 2880),
            height: Emu(635 * 1440),
            anchor,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: Some(Box::new(shape)),
            format: None,
            ole: None,
            src: None,
        };
        let text_box = Shape {
            preset: "rect".into(),
            fill: Some(Color {
                r: 0xFF,
                g: 0xF2,
                b: 0xCC,
            }),
            line: Some(ShapeLine {
                width: Emu(635 * 20),
                color: Color {
                    r: 0x1F,
                    g: 0x4E,
                    b: 0x79,
                },
                dash: None,
            }),
            text: Some(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("Trong hộp", rp(|r| r.bold = Some(true)))],
            ))]),
            insets: [Emu(635 * 144), Emu(635 * 72), Emu(635 * 144), Emu(635 * 72)],
            anchor: TextAnchor::Center,
            ..Shape::default()
        };
        let ellipse = Shape {
            preset: "ellipse".into(),
            fill: Some(Color {
                r: 0x44,
                g: 0x72,
                b: 0xC4,
            }),
            flip_h: true,
            insets: [Emu(91_440), Emu(45_720), Emu(91_440), Emu(45_720)],
            ..Shape::default()
        };
        let arrow = Shape {
            preset: "gear6".into(),
            insets: [Emu(91_440), Emu(45_720), Emu(91_440), Emu(45_720)],
            ..Shape::default()
        };
        let floating = Anchor {
            h_relative: "column".into(),
            v_relative: "paragraph".into(),
            x: Emu(635 * 400),
            y: Emu(635 * 200),
            wrap: Wrap::Square,
            ..Anchor::default()
        };
        let images = vec![
            shape_image(text_box, Some(floating)),
            shape_image(ellipse, None),
            shape_image(arrow, None),
        ];
        let doc = Document {
            sections: vec![Section {
                blocks: vec![Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    images
                        .iter()
                        .map(|img| Run {
                            props: RunProps::default(),
                            content: vec![RunContent::Image(Box::new(img.clone()))],
                        })
                        .collect(),
                ))],
                ..Section::default()
            }],
            ..Document::default()
        };
        let odt = write_odt(&doc).unwrap();
        // Other programs drop the shape when its outline is missing.
        let pkg = crate::package::OdfPackage::read(&odt).unwrap();
        let xml = String::from_utf8_lossy(pkg.file("content.xml").unwrap());
        assert_eq!(xml.matches("draw:enhanced-path=").count(), 2);
        assert!(xml.contains("draw:type=\"ooxml-gear6\""));
        let back = read_odt(&odt).unwrap();
        let Some(Block::Paragraph(p)) = back.sections[0].blocks.first() else {
            panic!("paragraph expected");
        };
        let read: Vec<&Image> = p
            .runs
            .iter()
            .flat_map(|r| &r.content)
            .filter_map(|c| match c {
                RunContent::Image(img) => Some(img.as_ref()),
                _ => None,
            })
            .collect();
        assert_eq!(read.len(), 3);
        for (a, b) in read.iter().zip(&images) {
            assert_eq!(*a, b);
        }
    }

    #[test]
    fn shape_groups_round_trip_as_draw_g() {
        use crate::group::{drawing, members, Member};
        use bo_model::{Anchor, Emu, Image, Shape, ShapeLine, TextAnchor, Wrap};
        let insets = [Emu(91_440), Emu(45_720), Emu(91_440), Emu(45_720)];
        let box_shape = Shape {
            preset: "roundRect".into(),
            fill: Color::from_hex("1F6FB2"),
            line: Some(ShapeLine {
                width: Emu(635 * 20),
                color: Color::from_hex("FFFFFF").unwrap(),
                dash: None,
            }),
            text: Some(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("Bước 1", rp(|r| r.bold = Some(true)))],
            ))]),
            insets,
            anchor: TextAnchor::Center,
            ..Shape::default()
        };
        let ellipse = Shape {
            preset: "ellipse".into(),
            fill: Color::from_hex("FF0000"),
            flip_h: true,
            insets,
            ..Shape::default()
        };
        let ms = vec![
            Member {
                x: 0,
                y: 635 * 100,
                width: 635 * 1440,
                height: 635 * 720,
                shape: box_shape,
            },
            Member {
                x: 635 * 2000,
                y: 0,
                width: 635 * 720,
                height: 635 * 720,
                shape: ellipse,
            },
        ];
        let frame = (635 * 2720, 635 * 820);
        let media = bo_model::diagram::group_name("/word", 1);
        let mut doc = Document::default();
        doc.media.insert(
            media.clone(),
            std::sync::Arc::new(drawing(&ms, frame).into_bytes()),
        );
        let img = Image {
            label: None,
            media: media.clone(),
            width: Emu(frame.0),
            height: Emu(frame.1),
            anchor: Some(Anchor {
                h_relative: "column".into(),
                v_relative: "paragraph".into(),
                x: Emu(635 * 400),
                y: Emu(635 * 200),
                wrap: Wrap::Square,
                ..Anchor::default()
            }),
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: None,
            ole: None,
            src: None,
        };
        doc.sections = vec![Section {
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run {
                    props: RunProps::default(),
                    content: vec![RunContent::Image(Box::new(img.clone()))],
                }],
            ))],
            ..Section::default()
        }];
        let bytes = write_odt(&doc).unwrap();
        let content = String::from_utf8(
            crate::package::OdfPackage::read(&bytes)
                .unwrap()
                .file("content.xml")
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(content.contains(r"<draw:g draw:style-name="), "{content}");
        assert_eq!(content.matches("<draw:custom-shape ").count(), 2);
        let back = read_odt(&bytes).unwrap();
        let Some(Block::Paragraph(p)) = back.sections[0].blocks.first() else {
            panic!("paragraph expected");
        };
        let Some(RunContent::Image(read)) = p.runs.iter().flat_map(|r| &r.content).next() else {
            panic!("group expected");
        };
        assert_eq!(read.media, media);
        assert_eq!(
            (read.width, read.height, &read.anchor),
            (img.width, img.height, &img.anchor)
        );
        let got = members(&back.media[&media], frame).unwrap();
        assert_eq!(got.len(), 2);
        for (a, b) in got.iter().zip(&ms) {
            assert_eq!((a.x, a.y, a.width, a.height), (b.x, b.y, b.width, b.height));
            assert_eq!(a.shape.preset, b.shape.preset);
            assert_eq!(a.shape.fill, b.shape.fill);
            assert_eq!(a.shape.line, b.shape.line);
            assert_eq!(a.shape.flip_h, b.shape.flip_h);
            assert_eq!(a.shape.anchor, b.shape.anchor);
        }
        let Some(Block::Paragraph(t)) = got[0].shape.text.as_ref().and_then(|t| t.first()) else {
            panic!("text expected");
        };
        assert_eq!(t.runs[0].props.bold, Some(true));
        assert!(matches!(&t.runs[0].content[0], RunContent::Text(s) if s == "Bước 1"));
    }

    #[test]
    fn paragraph_borders_and_shading_round_trip() {
        let border = |size: u32, space: u32| bo_model::Border {
            color: Some(Color { r: 0, g: 0, b: 0 }),
            space,
            ..bo_model::Border::single(size)
        };
        let props = ParaProps {
            shading: Some(Color {
                r: 0xF2,
                g: 0xF2,
                b: 0xF2,
            }),
            borders: Some(bo_model::Borders {
                top: Some(border(12, 1)),
                bottom: Some(border(12, 1)),
                left: Some(border(4, 4)),
                right: Some(border(4, 4)),
                ..bo_model::Borders::default()
            }),
            ..ParaProps::default()
        };
        let doc = Document {
            sections: vec![Section {
                blocks: vec![Block::Paragraph(Paragraph::new(
                    props.clone(),
                    vec![Run::text("Khung", RunProps::default())],
                ))],
                ..Section::default()
            }],
            ..Document::default()
        };
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        let Some(Block::Paragraph(p)) = back.sections[0].blocks.first() else {
            panic!("paragraph expected");
        };
        assert_eq!(p.props.shading, props.shading);
        assert_eq!(p.props.borders, props.borders);
    }

    #[test]
    fn page_borders_round_trip_keep_the_text_in_place() {
        let edge = || bo_model::PageBorder {
            line: bo_model::Border {
                color: Some(Color { r: 0, g: 0, b: 0 }),
                space: 24,
                ..bo_model::Border::single(12)
            },
            shadow: false,
            frame: false,
        };
        let borders = bo_model::PageBorders {
            top: Some(edge()),
            bottom: Some(edge()),
            left: Some(edge()),
            right: Some(edge()),
            ..bo_model::PageBorders::default()
        };
        let mut section = Section {
            blocks: vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("Trang có viền", RunProps::default())],
            ))],
            page_borders: Some(borders.clone()),
            ..Section::default()
        };
        section.headers.default = Some(vec![Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text("Đầu trang", RunProps::default())],
        ))]);
        let doc = Document {
            sections: vec![section],
            ..Document::default()
        };
        let back = read_odt(&write_odt(&doc).unwrap()).unwrap();
        assert_eq!(back.sections[0].page_borders, Some(borders));
        assert_eq!(back.sections[0].page, doc.sections[0].page);
    }

    #[test]
    fn whitespace_encoding() {
        let mut out = String::new();
        let runs = vec![Run::text("  a  b ", RunProps::default())];
        write_inline(
            &mut out,
            &runs,
            &HashMap::new(),
            &mut Pictures::default(),
            &Written::default(),
        );
        assert_eq!(out, r#"<text:s text:c="2"/>a <text:s/>b<text:s/>"#);
    }
}
