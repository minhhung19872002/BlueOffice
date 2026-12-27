//! The look new shapes, lines and text boxes start with (ECMA-376 Part 1, §20.1.6.7
//! objectDefaults of the theme part: §20.1.4.1.27 spDef, §20.1.4.1.20 lnDef, §20.1.4.1.28
//! txDef). A definition has the children of a `wps:wsp` under DrawingML names.

use bo_drawingml::dom;
use bo_drawingml::theme::{object_default, parse_theme, set_object_default, write_theme};
use bo_model::slide::{Theme, XmlElement, XmlNode};
use bo_model::{Emu, Image, Shape, ShapeDefaults};

/// The defaults a theme holds.
pub(crate) fn read(t: &Theme) -> ShapeDefaults {
    let of = |kind: &str| {
        let def = object_default(t, kind)?;
        let mut s = crate::shape::shape_from_wsp(def, Some(t));
        if let Some(st) = s.style.as_deref_mut() {
            // Its relationship is the theme's.
            st.picture = None;
        }
        s.style = s.style.filter(|st| !st.is_empty());
        Some(Box::new(s))
    };
    ShapeDefaults {
        shape: of("a:spDef"),
        line: of("a:lnDef"),
        text_box: of("a:txDef"),
    }
}

/// Theme `xml` with the defaults `set` where it has others; `None` when it needs no change.
pub(crate) fn with(xml: &[u8], set: &ShapeDefaults) -> Option<String> {
    if set.is_empty() {
        return None;
    }
    let mut t = parse_theme(xml, "theme").ok()?;
    let has = read(&t);
    let mut changed = false;
    for (kind, want, own) in [
        ("a:spDef", &set.shape, &has.shape),
        ("a:lnDef", &set.line, &has.line),
        ("a:txDef", &set.text_box, &has.text_box),
    ] {
        if let Some(s) = want.as_deref().filter(|_| want != own) {
            set_object_default(&mut t, definition(kind, s)?);
            changed = true;
        }
    }
    changed
        .then(|| String::from_utf8(write_theme(&t)).ok())
        .flatten()
}

fn definition(kind: &str, s: &Shape) -> Option<XmlElement> {
    let frame = Image {
        media: String::new(),
        width: Emu(0),
        height: Emu(0),
        anchor: None,
        crop: None,
        rotation: 0,
        description: String::new(),
        shape: None,
        format: None,
        ole: None,
        label: None,
        src: None,
    };
    let xml = crate::shape::shape_graphic(&frame, s, 0, None, None);
    let graphic = dom::parse(xml.as_bytes(), "shape").ok()?;
    let wsp = crate::shape::find_local(&graphic, "wsp")?;
    let part = |name: &str| {
        let mut e = wsp.elements().find(|c| c.local() == name)?.clone();
        e.name = format!("a:{name}");
        Some(e)
    };
    let mut sp = part("spPr")?;
    // Neither the place nor the outline of an object.
    sp.children.retain(
        |c| !matches!(c, XmlNode::Element(e) if matches!(e.local(), "xfrm" | "prstGeom" | "custGeom")),
    );
    let list = XmlElement {
        name: "a:lstStyle".into(),
        ..XmlElement::default()
    };
    Some(XmlElement {
        name: kind.into(),
        children: [sp, part("bodyPr")?, list]
            .into_iter()
            .map(XmlNode::Element)
            .collect(),
        ..XmlElement::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::Color;

    #[test]
    fn defaults_survive_the_theme_part() {
        let xml = r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="T"><a:themeElements><a:clrScheme name="c"/><a:fontScheme name="f"><a:majorFont/><a:minorFont/></a:fontScheme><a:fmtScheme name="m"/></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#;
        let look = Shape {
            preset: "rect".into(),
            fill: Some(Color { r: 9, g: 8, b: 7 }),
            insets: Shape::INSETS,
            ..Shape::default()
        };
        let set = ShapeDefaults {
            shape: Some(Box::new(look)),
            ..ShapeDefaults::default()
        };
        let out = with(xml.as_bytes(), &set).expect("changed");
        assert!(out.contains("<a:spDef><a:spPr><a:solidFill>"), "{out}");
        assert!(!out.contains("prstGeom"), "{out}");
        assert_eq!(read(&parse_theme(out.as_bytes(), "t").unwrap()), set);
        // Nothing to change the second time.
        assert_eq!(with(out.as_bytes(), &set), None);
    }
}
