//! Set as Default Shape / Set as Default Text Box of BlueDoc round 29 (docs/ui/REPORT.md
//! "Vòng 29"): the selected shape's fill and outline become the style of new shapes (or text
//! boxes), kept in the document as the reference keeps them — in the theme part's object
//! defaults (ECMA-376 Part 1, §20.1.6.7 objectDefaults: §20.1.4.1.27 spDef for shapes,
//! §20.1.4.1.28 txDef for text boxes, each with §20.1.2.2.35 spPr).
//!
//! JSON: `{"cmd":"shapeSetDefault","textBox":bool}`.

use crate::{Engine, EngineError, Result};
use bo_model::{Color, Emu, Shape, ShapeLine};

/// Fill (`None` = no fill) and outline (`None` = no line) of a default.
pub type ShapeDefault = (Option<Color>, Option<ShapeLine>);

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

/// The `spDef` / `txDef` element of a default.
fn def_xml(tag: &str, d: &ShapeDefault) -> String {
    let fill = match d.0 {
        Some(c) => format!(
            "<a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>",
            c.to_hex()
        ),
        None => "<a:noFill/>".to_owned(),
    };
    let line = match &d.1 {
        Some(l) => format!(
            "<a:ln w=\"{}\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill>{}</a:ln>",
            l.width.0,
            l.color.to_hex(),
            l.dash.as_deref().map_or(String::new(), |d| format!(
                "<a:prstDash val=\"{}\"/>",
                escape(d)
            ))
        ),
        None => "<a:ln><a:noFill/></a:ln>".to_owned(),
    };
    format!("<a:{tag}><a:spPr>{fill}{line}</a:spPr><a:bodyPr/><a:lstStyle/></a:{tag}>")
}

/// Value of attribute `name` in the start tag that begins `s`.
fn attr(s: &str, name: &str) -> Option<String> {
    let tag = &s[..s.find('>')?];
    let at = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let end = tag[at..].find('"')?;
    Some(tag[at..at + end].to_owned())
}

/// The default `tag` (`spDef` / `txDef`) read from a theme part.
pub fn default_of(theme: &str, tag: &str) -> Option<ShapeDefault> {
    let open = format!("<a:{tag}>");
    let start = theme.find(&open)? + open.len();
    let body = &theme[start..start + theme[start..].find(&format!("</a:{tag}>"))?];
    let (fill_part, ln_part) = match body.find("<a:ln") {
        Some(i) => (&body[..i], Some(&body[i..])),
        None => (body, None),
    };
    let rgb = |s: &str| {
        let i = s.find("<a:srgbClr")?;
        attr(&s[i..], "val").and_then(|v| Color::from_hex(&v))
    };
    let fill = if fill_part.contains("<a:noFill") {
        None
    } else {
        rgb(fill_part)
    };
    let line = ln_part.and_then(|l| {
        let l = &l[..l.find("</a:ln>").unwrap_or(l.len())];
        if l.contains("<a:noFill") {
            return None;
        }
        Some(ShapeLine {
            width: Emu(attr(l, "w").and_then(|w| w.parse().ok()).unwrap_or(9525)),
            color: rgb(l)?,
            dash: l
                .find("<a:prstDash")
                .and_then(|i| attr(&l[i..], "val"))
                .filter(|d| d != "solid"),
        })
    });
    Some((fill, line))
}

/// `theme` with its object default `tag` set to `d` (spDef, lnDef, txDef kept in schema
/// order).
pub fn with_default(theme: &str, tag: &str, d: &ShapeDefault) -> String {
    let mut parts: Vec<(&str, String)> = Vec::new();
    let (head, tail, inner) = if let Some(i) = theme.find("<a:objectDefaults/>") {
        (
            &theme[..i],
            &theme[i + "<a:objectDefaults/>".len()..],
            String::new(),
        )
    } else if let (Some(i), Some(j)) = (
        theme.find("<a:objectDefaults>"),
        theme.find("</a:objectDefaults>"),
    ) {
        (
            &theme[..i],
            &theme[j + "</a:objectDefaults>".len()..],
            theme[i + "<a:objectDefaults>".len()..j].to_owned(),
        )
    } else if let Some(i) = theme.find("</a:themeElements>") {
        let at = i + "</a:themeElements>".len();
        (&theme[..at], &theme[at..], String::new())
    } else {
        return theme.to_owned();
    };
    for t in ["spDef", "lnDef", "txDef"] {
        if t == tag {
            parts.push((t, def_xml(t, d)));
        } else if let (Some(a), Some(b)) = (
            inner.find(&format!("<a:{t}>")),
            inner.find(&format!("</a:{t}>")),
        ) {
            parts.push((t, inner[a..b + t.len() + 5].to_owned()));
        }
    }
    let body: String = parts.into_iter().map(|p| p.1).collect();
    format!("{head}<a:objectDefaults>{body}</a:objectDefaults>{tail}")
}

/// A theme part for a document that has none (Office-like colour slots, the document's
/// theme fonts).
fn plain_theme(f: &bo_model::ThemeFonts) -> String {
    let slots = [
        ("dk1", "000000"),
        ("lt1", "FFFFFF"),
        ("dk2", "0E2841"),
        ("lt2", "E8E8E8"),
        ("accent1", "156082"),
        ("accent2", "E97132"),
        ("accent3", "196B24"),
        ("accent4", "0F9ED5"),
        ("accent5", "A02B93"),
        ("accent6", "4EA72E"),
        ("hlink", "467886"),
        ("folHlink", "96607D"),
    ];
    let clr: String = slots
        .iter()
        .map(|(s, v)| format!("<a:{s}><a:srgbClr val=\"{v}\"/></a:{s}>"))
        .collect();
    let font = |tag: &str, latin: &str| {
        format!(
            "<a:{tag}><a:latin typeface=\"{}\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:{tag}>",
            escape(if latin.is_empty() { "Aptos" } else { latin })
        )
    };
    let fills = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let lines: String = [6350, 12700, 19050]
        .iter()
        .map(|w| {
            format!(
                "<a:ln w=\"{w}\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>"
            )
        })
        .collect();
    let effects = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"BlueOffice\"><a:themeElements><a:clrScheme name=\"BlueOffice\">{clr}</a:clrScheme><a:fontScheme name=\"BlueOffice\">{}{}</a:fontScheme><a:fmtScheme name=\"BlueOffice\"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{lines}</a:lnStyleLst><a:effectStyleLst>{effects}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>",
        font("majorFont", &f.major_latin),
        font("minorFont", &f.minor_latin),
    )
}

/// Put default `d` on a new shape.
pub fn apply(d: &ShapeDefault, sh: &mut Shape) {
    sh.fill = d.0;
    sh.line.clone_from(&d.1);
}

impl Engine {
    /// The theme part of the open document (its own, or the one its package carries).
    fn doc_theme_xml(&self) -> Option<String> {
        let doc = self.document()?;
        if let Some(x) = &doc.design.theme_xml {
            return Some(x.to_string());
        }
        let src = doc.source.as_ref()?;
        crate::variant::theme_of_package(&src.bytes).and_then(|b| String::from_utf8(b).ok())
    }

    /// The document's default for new shapes (`text_box`: for new text boxes).
    pub fn doc_shape_default(&self, text_box: bool) -> Option<ShapeDefault> {
        let xml = self.doc_theme_xml()?;
        default_of(&xml, if text_box { "txDef" } else { "spDef" })
    }

    /// Set as Default Shape / Text Box: the selected shape's fill and outline (one undo
    /// step on the document's theme part).
    pub fn doc_shape_set_default(&mut self, text_box: bool) -> Result<String> {
        let s = self.session.as_ref().ok_or(EngineError::NoDocument)?;
        let img = s
            .tools_shape()
            .ok_or_else(|| EngineError::BadCommand("noShape".into()))?;
        let sh = img
            .shape
            .as_deref()
            .ok_or_else(|| EngineError::BadCommand("noShape".into()))?;
        let d: ShapeDefault = (sh.fill, sh.line.clone());
        let doc = self.document().ok_or(EngineError::NoDocument)?;
        let fonts = doc.theme_fonts.clone();
        let colors = doc.design.theme_colors.clone();
        let theme = self.doc_theme_xml().unwrap_or_else(|| plain_theme(&fonts));
        let xml = with_default(&theme, if text_box { "txDef" } else { "spDef" }, &d);
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        s.apply_theme_xml(&xml, fonts, colors)
            .map_err(|e| EngineError::BadCommand(e.to_string()))?;
        self.relayout()?;
        Ok(serde_json::json!({ "ok": true }).to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    #[test]
    fn theme_object_defaults_round_trip() {
        let d: ShapeDefault = (
            Color::from_hex("FF0000"),
            Some(ShapeLine {
                width: Emu(25_400),
                color: Color::from_hex("00FF00").unwrap_or(Color::WHITE),
                dash: Some("dash".into()),
            }),
        );
        let t = with_default(&plain_theme(&bo_model::ThemeFonts::default()), "spDef", &d);
        assert!(t.contains("<a:objectDefaults><a:spDef>"), "{t}");
        assert_eq!(default_of(&t, "spDef"), Some(d.clone()));
        let t2 = with_default(&t, "txDef", &(None, None));
        assert_eq!(default_of(&t2, "spDef"), Some(d));
        assert_eq!(default_of(&t2, "txDef"), Some((None, None)));
    }

    /// A red shape set as default: the next shape is red, also after saving and reopening.
    #[test]
    fn new_shapes_take_the_default() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("d.docx").expect("doc");
        for c in [
            r#"{"cmd":"insertShape","preset":"rect","width":100,"height":50}"#,
            r#"{"cmd":"move","motion":"left","extend":true}"#,
        ] {
            e.command_json(c).expect("cmd");
        }
        e.command_json(r#"{"cmd":"pictureShapeFill","color":"C00000"}"#)
            .expect("fill");
        e.command_json(r#"{"cmd":"shapeSetDefault","textBox":false}"#)
            .expect("default");
        // The next shape is red.
        for c in [
            r#"{"cmd":"move","motion":"right"}"#,
            r#"{"cmd":"insertShape","preset":"ellipse","width":60,"height":60}"#,
            r#"{"cmd":"move","motion":"left","extend":true}"#,
        ] {
            e.command_json(c).expect("cmd");
        }
        let fill = e
            .session()
            .and_then(bo_edit::Session::tools_shape)
            .and_then(|i| i.shape.and_then(|s| s.fill));
        assert_eq!(fill, Color::from_hex("C00000"));
        let bytes = e.save_docx().expect("save");
        let mut back = Engine::with_bundled_fonts();
        back.open(&bytes, "d.docx").expect("open");
        let def = back.doc_shape_default(false);
        assert_eq!(def.and_then(|d| d.0), Color::from_hex("C00000"));
    }
}
