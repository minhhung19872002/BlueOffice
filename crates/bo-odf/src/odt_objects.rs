//! Inline objects of text documents that WordprocessingML keeps as markup: equations as formula
//! objects (ODF 1.3 Part 3, §10.4.6 draw:object, §14.5 math:math) and phonetic guides (§6.4
//! text:ruby).

use crate::dom::escape;
use crate::units::fmt_num;
use bo_drawingml::dom;
use bo_model::slide::{XmlElement, XmlNode};

/// `mimetype` of a formula object (ODF 1.3 Part 1, Appendix C).
pub(crate) const MIME_FORMULA: &str = "application/vnd.oasis.opendocument.formula";

/// A phonetic guide (ECMA-376 Part 1, §17.3.3.25 ruby); sizes in half-points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Ruby {
    pub base: String,
    pub guide: String,
    /// §17.3.3.26 rubyAlign.
    pub align: String,
    /// §17.3.3.11 hps, §17.3.3.12 hpsRaise, §17.3.3.13 hpsBaseText.
    pub size: u32,
    pub raise: Option<u32>,
    pub base_size: Option<u32>,
    /// §17.3.3.15 lid.
    pub lang: Option<String>,
}

/// §17.3.3.26 rubyAlign and §20.300 style:ruby-align.
const ALIGNS: &[(&str, &str)] = &[
    ("center", "center"),
    ("left", "left"),
    ("right", "right"),
    ("distributeLetter", "distribute-letter"),
    ("distributeSpace", "distribute-space"),
];

fn texts(el: &XmlElement, out: &mut String) {
    for c in el.elements() {
        if matches!(c.local(), "t" | "delText") {
            for n in &c.children {
                if let XmlNode::Text(t) = n {
                    out.push_str(t);
                }
            }
        } else {
            texts(c, out);
        }
    }
}

impl Ruby {
    /// The `w:ruby` element `xml`.
    pub(crate) fn parse(xml: &str) -> Option<Ruby> {
        let el = dom::parse(xml.as_bytes(), "/word/document.xml").ok()?;
        let part = |n: &str| el.elements().find(|e| e.local() == n);
        let pr = part("rubyPr");
        let val = |n: &str| {
            let e = pr?.elements().find(|e| e.local() == n)?;
            e.attr("w:val").map(str::to_owned)
        };
        let num = |n: &str| val(n).and_then(|v| v.trim().parse().ok());
        let text = |n: &str| {
            let mut t = String::new();
            texts(part(n)?, &mut t);
            Some(t)
        };
        Some(Ruby {
            base: text("rubyBase")?,
            guide: text("rt")?,
            align: val("rubyAlign").unwrap_or_else(|| "center".into()),
            size: num("hps").unwrap_or(10),
            raise: num("hpsRaise"),
            base_size: num("hpsBaseText"),
            lang: val("lid"),
        })
    }

    /// The `w:ruby` element (CT_Ruby: all children of rubyPr are required).
    pub(crate) fn to_xml(&self) -> String {
        let size = self.size.clamp(2, 3276);
        let base = self.base_size.unwrap_or(size * 2).clamp(2, 3276);
        let raise = self.raise.unwrap_or(base.saturating_sub(2)).min(3276);
        let run = |size: u32, t: &str| {
            format!(
                "<w:r><w:rPr><w:sz w:val=\"{size}\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r>",
                escape(t)
            )
        };
        let align = ALIGNS
            .iter()
            .find(|a| a.0 == self.align)
            .map_or("center", |a| a.0);
        format!(
            "<w:ruby><w:rubyPr><w:rubyAlign w:val=\"{align}\"/><w:hps w:val=\"{size}\"/><w:hpsRaise w:val=\"{raise}\"/><w:hpsBaseText w:val=\"{base}\"/><w:lid w:val=\"{}\"/></w:rubyPr><w:rt>{}</w:rt><w:rubyBase>{}</w:rubyBase></w:ruby>",
            escape(self.lang.as_deref().filter(|l| !l.is_empty()).unwrap_or("ja-JP")),
            run(size, &self.guide),
            run(base, &self.base)
        )
    }

    /// The automatic styles `name` (family ruby, §16.33) and `name`T of its text.
    pub(crate) fn styles(&self, name: &str) -> String {
        let align = ALIGNS
            .iter()
            .find(|a| a.0 == self.align)
            .map_or("center", |a| a.1);
        format!(
            r#"<style:style style:name="{name}" style:family="ruby"><style:ruby-properties style:ruby-align="{align}" style:ruby-position="above"/></style:style><style:style style:name="{name}T" style:family="text"><style:text-properties fo:font-size="{0}pt" style:font-size-asian="{0}pt"/></style:style>"#,
            fmt_num(f64::from(self.size) / 2.0, 1)
        )
    }

    /// The `text:ruby` element with those styles. What ODF has no name for is in `bo:`.
    pub(crate) fn element(&self, name: &str) -> String {
        let mut own = String::new();
        for (k, v) in [("raise", self.raise), ("base-size", self.base_size)] {
            if let Some(v) = v {
                own.push_str(&format!(r#" bo:{k}="{v}""#));
            }
        }
        if let Some(l) = &self.lang {
            own.push_str(&format!(r#" bo:lang="{}""#, escape(l)));
        }
        format!(
            r#"<text:ruby text:style-name="{name}"{own}><text:ruby-base>{}</text:ruby-base><text:ruby-text text:style-name="{name}T">{}</text:ruby-text></text:ruby>"#,
            spaced(&self.base),
            spaced(&self.guide)
        )
    }

    /// §17.3.3.26 rubyAlign of a style:ruby-align (`justify-…` and the like are not known there).
    pub(crate) fn align_of(odf: Option<&str>) -> String {
        ALIGNS
            .iter()
            .find(|a| Some(a.1) == odf)
            .map_or("center", |a| a.0)
            .to_owned()
    }
}

/// Text with the white space that would collapse (§6.1.2) as elements.
fn spaced(t: &str) -> String {
    let mut out = String::new();
    let mut after = true;
    for c in t.chars() {
        if c.is_ascii_whitespace() {
            out.push_str(if after { "<text:s/>" } else { " " });
            after = true;
        } else {
            out.push_str(&escape(&c.to_string()));
            after = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
        out.push_str("<text:s/>");
    }
    out
}
