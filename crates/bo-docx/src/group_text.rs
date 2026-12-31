//! The text of a shape group with what its styles give it. The shapes of a `wpg:wgp` become a
//! drawing whose text knows no styles of the document (see the `group` module); what a paragraph
//! or run leaves to them is written onto it first (ECMA-376 Part 1, §17.7.2 style hierarchy).

use bo_model::slide::{XmlElement, XmlNode};
use bo_model::{Alignment, Document, LineSpacing, ParaProps, RunProps, StyleKind, Underline};
use bo_model::{StyleSheet, ThemeFonts};

/// Styles and defaults of the document.
#[derive(Debug, Clone, Default)]
pub(crate) struct TextStyles {
    styles: StyleSheet,
    run: RunProps,
    para: ParaProps,
    fonts: ThemeFonts,
}

/// Font of text whose document names none, and its size in half-points (§17.7.5.1 rPrDefault).
const FONT: &str = "Times New Roman";
const SIZE: u32 = 20;

fn child<'a>(el: &'a mut XmlElement, name: &str, first: bool) -> &'a mut XmlElement {
    let is = |c: &XmlNode| matches!(c, XmlNode::Element(e) if e.name == name);
    let at = el.children.iter().position(is).unwrap_or_else(|| {
        let new = XmlNode::Element(XmlElement {
            name: name.to_owned(),
            attrs: Vec::new(),
            children: Vec::new(),
        });
        let at = if first { 0 } else { el.children.len() };
        el.children.insert(at, new);
        at
    });
    match &mut el.children[at] {
        XmlNode::Element(e) => e,
        // `at` is the place of an element.
        XmlNode::Text(_) => unreachable!("an element was found or put in here"),
    }
}

fn has(el: &XmlElement, name: &str) -> bool {
    el.elements().any(|e| e.name == name)
}

/// Give `el` the attribute `name` unless it has it.
fn fill(el: &mut XmlElement, name: &str, value: String) {
    if el.attr(name).is_none() {
        el.attrs.push((name.to_owned(), value));
    }
}

impl TextStyles {
    pub(crate) fn of(doc: &Document) -> Self {
        Self {
            styles: doc.styles.clone(),
            run: doc.default_run.clone(),
            para: doc.default_para.clone(),
            fonts: doc.theme_fonts.clone(),
        }
    }

    /// Write what the styles give onto the paragraphs in `el`.
    pub(crate) fn apply(&self, el: &mut XmlElement) {
        for c in &mut el.children {
            if let XmlNode::Element(e) = c {
                if e.name == "w:p" {
                    self.paragraph(e);
                } else {
                    self.apply(e);
                }
            }
        }
    }

    fn paragraph(&self, p: &mut XmlElement) {
        let ppr = child(p, "w:pPr", true);
        let named = ppr
            .elements()
            .find(|e| e.name == "w:pStyle")
            .and_then(|s| s.attr("w:val"))
            .map(str::to_owned);
        let id = named.or_else(|| {
            let normal = self.styles.default_of(StyleKind::Paragraph);
            normal.map(|s| s.id.clone())
        });
        let (para, run) = id.map_or_else(Default::default, |id| self.styles.resolve_paragraph(&id));
        let (para, run) = (para.inherit(&self.para), run.inherit(&self.run));
        // §17.3.1.33 spacing.
        let sp = child(ppr, "w:spacing", false);
        fill(
            sp,
            "w:before",
            para.space_before.map_or(0, |v| v.0).to_string(),
        );
        fill(
            sp,
            "w:after",
            para.space_after.map_or(0, |v| v.0).to_string(),
        );
        if sp.attr("w:line").is_none() {
            let (line, rule) = match para.line_spacing {
                Some(LineSpacing::Auto(v)) => (v.to_string(), "auto"),
                Some(LineSpacing::Exact(t)) => (t.0.to_string(), "exact"),
                Some(LineSpacing::AtLeast(t)) => (t.0.to_string(), "atLeast"),
                None => ("240".to_owned(), "auto"),
            };
            sp.attrs.retain(|(n, _)| n != "w:lineRule");
            fill(sp, "w:line", line);
            fill(sp, "w:lineRule", rule.to_owned());
        }
        // §17.3.1.13 jc.
        let align = match para.align {
            Some(Alignment::Center) => "center",
            Some(Alignment::Right) => "right",
            Some(Alignment::Justify) => "both",
            Some(Alignment::Distribute) => "distribute",
            Some(Alignment::Left) | None => "left",
        };
        fill(child(ppr, "w:jc", false), "w:val", align.to_owned());
        for c in &mut p.children {
            if let XmlNode::Element(r) = c {
                if r.name == "w:r" {
                    self.run(r, &run);
                }
            }
        }
    }

    fn run(&self, r: &mut XmlElement, para: &RunProps) {
        let rpr = child(r, "w:rPr", true);
        let style = rpr
            .elements()
            .find(|e| e.name == "w:rStyle")
            .and_then(|s| s.attr("w:val"))
            .map(|id| self.styles.resolve_character(id));
        let base = style.map_or_else(|| para.clone(), |s| s.inherit(para));
        // §17.3.2.26 rFonts: a theme font wins over a named one.
        let fonts = child(rpr, "w:rFonts", false);
        let of_theme = |t: Option<&str>| t.and_then(|t| self.fonts.resolve(t)).map(str::to_owned);
        if let Some(font) = of_theme(fonts.attr("w:asciiTheme")) {
            fonts.attrs.retain(|(n, _)| n != "w:ascii");
            fill(fonts, "w:ascii", font);
        }
        let font = of_theme(base.theme_ascii.as_deref())
            .or(base.font)
            .unwrap_or_else(|| FONT.to_owned());
        fill(fonts, "w:ascii", font);
        fill(
            child(rpr, "w:sz", false),
            "w:val",
            base.size.map_or(SIZE, |s| s.0).to_string(),
        );
        for (name, on) in [("w:b", base.bold), ("w:i", base.italic)] {
            if on == Some(true) && !has(rpr, name) {
                child(rpr, name, false);
            }
        }
        if base.underline.is_some_and(|u| u != Underline::None) && !has(rpr, "w:u") {
            fill(child(rpr, "w:u", false), "w:val", "single".to_owned());
        }
        if let Some(c) = base.color.filter(|_| !has(rpr, "w:color")) {
            let hex = format!("{:02X}{:02X}{:02X}", c.r, c.g, c.b);
            fill(child(rpr, "w:color", false), "w:val", hex);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::TextStyles;
    use bo_model::{
        Alignment, Document, HalfPoints, LineSpacing, ParaProps, RunProps, Style, StyleKind, Twips,
    };

    fn style(id: &str, is_default: bool, ppr: ParaProps, rpr: RunProps) -> Style {
        Style {
            id: id.into(),
            name: id.into(),
            kind: StyleKind::Paragraph,
            based_on: None,
            next: None,
            linked: None,
            is_default,
            quick: false,
            ppr,
            rpr,
            tblpr: None,
            table_parts: Vec::new(),
            ui_priority: None,
            semi_hidden: false,
            unhide_when_used: false,
            hidden: false,
            auto_redefine: false,
            custom: false,
            extra: Vec::new(),
            src: None,
        }
    }

    #[test]
    fn grouped_text_has_what_its_styles_give() {
        let mut doc = Document {
            default_run: RunProps {
                font: Some("Arial".into()),
                size: Some(HalfPoints(26)),
                ..RunProps::default()
            },
            ..Document::default()
        };
        doc.styles.styles = vec![
            style(
                "Normal",
                true,
                ParaProps {
                    space_after: Some(Twips(160)),
                    line_spacing: Some(LineSpacing::Auto(259)),
                    ..ParaProps::default()
                },
                RunProps::default(),
            ),
            style(
                "Head",
                false,
                ParaProps {
                    align: Some(Alignment::Center),
                    ..ParaProps::default()
                },
                RunProps {
                    bold: Some(true),
                    ..RunProps::default()
                },
            ),
        ];
        let filled = |p: &str| {
            let xml = format!(r#"<x xmlns:w="w">{p}</x>"#);
            let mut el = bo_drawingml::dom::parse(xml.as_bytes(), "/x").unwrap();
            TextStyles::of(&doc).apply(&mut el);
            crate::group::xml_of(&el)
        };
        let plain = filled("<w:p><w:r><w:t>a</w:t></w:r></w:p>");
        for part in [
            r#"w:after="160" w:line="259" w:lineRule="auto""#,
            r#"<w:jc w:val="left"/>"#,
            r#"w:ascii="Arial""#,
            r#"<w:sz w:val="26"/>"#,
        ] {
            assert!(plain.contains(part), "{part} in {plain}");
        }
        assert!(!plain.contains("<w:b/>"));
        let own = filled(
            r#"<w:p><w:pPr><w:pStyle w:val="Head"/><w:spacing w:after="0"/></w:pPr><w:r><w:rPr><w:sz w:val="40"/></w:rPr><w:t>a</w:t></w:r></w:p>"#,
        );
        for part in [
            r#"w:after="0""#,
            r#"<w:jc w:val="center"/>"#,
            r#"<w:sz w:val="40"/>"#,
            "<w:b/>",
        ] {
            assert!(own.contains(part), "{part} in {own}");
        }
    }
}
