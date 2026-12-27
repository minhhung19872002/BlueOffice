//! Shapes on a sheet (ODF 1.3 Part 3, §10.6.1 `draw:custom-shape`): a preset geometry
//! (§10.6.2 `draw:enhanced-geometry@draw:type`), its text paragraphs and the fill and line of
//! its automatic graphic style (§20.135 `draw:fill`, §20.138 `draw:fill-color`, §20.170
//! `draw:stroke`, §20.403 `svg:stroke-color`).

use crate::dom::{escape, Element};
use crate::ns::{DRAW, STYLE, SVG, TABLE, TEXT};
use crate::ods::SheetImage;

/// A shape on a sheet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetShape {
    /// Where the shape is (`href` unused).
    pub frame: SheetImage,
    /// `draw:type` of the enhanced geometry (`rectangle`, `ellipse`, `ooxml-…`).
    pub kind: String,
    /// The text, paragraphs separated by `\n`.
    pub text: String,
    /// Fill: `RRGGBB`, `none`, or `None` for the default.
    pub fill: Option<String>,
    /// Line: `RRGGBB`, `none`, or `None` for the default.
    pub stroke: Option<String>,
}

/// A group of shapes (§10.3.15 `draw:g`) on a sheet; the shapes' frames are in sheet
/// coordinates (their `cell` and `end` unused).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SheetGroup {
    /// The cell the group is anchored to (`None`: the page).
    pub cell: Option<(u32, u32)>,
    /// `table:end-cell-address`, `table:end-x`, `table:end-y`.
    pub end: Option<(String, f64, f64)>,
    /// `draw:name`.
    pub name: Option<String>,
    /// The shapes.
    pub shapes: Vec<SheetShape>,
}

/// Fill and line of a graphic style.
pub(crate) type GraphicStyle = (Option<String>, Option<String>);

fn colour(v: &str) -> Option<String> {
    let v = v.trim().trim_start_matches('#');
    (v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())).then(|| v.to_ascii_uppercase())
}

/// §16.2 `style:style` of family `graphic` for shape `s`.
pub(crate) fn write_graphic_style(out: &mut String, name: &str, s: &SheetShape) {
    let mut p = String::new();
    match s.fill.as_deref() {
        Some("none") => p.push_str(r#" draw:fill="none""#),
        Some(c) => {
            if let Some(c) = colour(c) {
                p.push_str(&format!(r##" draw:fill="solid" draw:fill-color="#{c}""##));
            }
        }
        None => {}
    }
    match s.stroke.as_deref() {
        Some("none") => p.push_str(r#" draw:stroke="none""#),
        Some(c) => {
            if let Some(c) = colour(c) {
                p.push_str(&format!(
                    r##" draw:stroke="solid" svg:stroke-color="#{c}""##
                ));
            }
        }
        None => {}
    }
    out.push_str(&format!(
        r#"<style:style style:name="{}" style:family="graphic"><style:graphic-properties{p}/></style:style>"#,
        escape(name)
    ));
}

/// Fill and line of a `style:style` of family `graphic`.
pub(crate) fn read_graphic_style(st: &Element) -> GraphicStyle {
    let Some(p) = st.child(STYLE, "graphic-properties") else {
        return (None, None);
    };
    let fill = match p.attr(DRAW, "fill") {
        Some("none") => Some("none".to_owned()),
        Some("solid") | None => p.attr(DRAW, "fill-color").and_then(colour),
        Some(_) => None,
    };
    let stroke = match p.attr(DRAW, "stroke") {
        Some("none") => Some("none".to_owned()),
        Some("solid") | None => p.attr(SVG, "stroke-color").and_then(colour),
        Some(_) => None,
    };
    (fill, stroke)
}

/// `draw:custom-shape` of `s` with automatic style `style`.
pub(crate) fn write_shape(out: &mut String, s: &SheetShape, style: &str) {
    let f = &s.frame;
    out.push_str(&format!(
        r#"<draw:custom-shape draw:style-name="{}""#,
        escape(style)
    ));
    if let Some(n) = &f.name {
        out.push_str(&format!(r#" draw:name="{}""#, escape(n)));
    }
    let pt = |v: f64| format!("{}pt", crate::units::fmt_num(v, 2));
    out.push_str(&format!(
        r#" svg:width="{}" svg:height="{}" svg:x="{}" svg:y="{}""#,
        pt(f.width.max(0.0)),
        pt(f.height.max(0.0)),
        pt(f.x),
        pt(f.y)
    ));
    if let Some((addr, ex, ey)) = &f.end {
        out.push_str(&format!(
            r#" table:end-cell-address="{}" table:end-x="{}" table:end-y="{}""#,
            escape(addr),
            pt(*ex),
            pt(*ey)
        ));
    }
    out.push('>');
    if let Some(d) = &f.description {
        out.push_str(&format!("<svg:desc>{}</svg:desc>", escape(d)));
    }
    if !s.text.is_empty() {
        for line in s.text.split('\n') {
            out.push_str(&format!("<text:p>{}</text:p>", escape(line)));
        }
    }
    #[allow(clippy::cast_possible_truncation)]
    let emu = |v: f64| (v * 12_700.0).round() as i64;
    // Without its outline other programs drop all drawings of the sheet, see [`crate::outline`].
    let outline = crate::outline::preset_attributes(
        crate::outline::preset_of(&s.kind).unwrap_or("rect"),
        &[],
        emu(f.width),
        emu(f.height),
    );
    out.push_str(&format!(
        r#"<draw:enhanced-geometry draw:type="{}"{outline}/></draw:custom-shape>"#,
        escape(&s.kind)
    ));
}

/// `draw:g` of `g`; its shapes use graphic styles `gr{first}`, `gr{first + 1}`, ….
pub(crate) fn write_group(out: &mut String, g: &SheetGroup, first: usize) {
    out.push_str("<draw:g");
    if let Some(n) = &g.name {
        out.push_str(&format!(r#" draw:name="{}""#, escape(n)));
    }
    if let Some((addr, ex, ey)) = &g.end {
        let pt = |v: f64| format!("{}pt", crate::units::fmt_num(v, 2));
        out.push_str(&format!(
            r#" table:end-cell-address="{}" table:end-x="{}" table:end-y="{}""#,
            escape(addr),
            pt(*ex),
            pt(*ey)
        ));
    }
    out.push('>');
    for (k, sh) in g.shapes.iter().enumerate() {
        let mut sh = sh.clone();
        sh.frame.end = None;
        write_shape(out, &sh, &format!("gr{}", first + k));
    }
    out.push_str("</draw:g>");
}

/// A `draw:g` of custom shapes (`None` when it is not one or holds none).
pub(crate) fn read_group(
    e: &Element,
    cell: Option<(u32, u32)>,
    styles: &std::collections::HashMap<String, GraphicStyle>,
) -> Option<SheetGroup> {
    if !e.is(DRAW, "g") {
        return None;
    }
    let len = |a: &str| {
        e.attr(TABLE, a)
            .and_then(crate::units::parse_length)
            .map_or(0.0, |t| f64::from(t.0) / 20.0)
    };
    let shapes: Vec<SheetShape> = e
        .children_named(DRAW, "custom-shape")
        .take(1_000)
        .filter_map(|c| read_shape(c, None, styles))
        .collect();
    (!shapes.is_empty()).then(|| SheetGroup {
        cell,
        end: e
            .attr(TABLE, "end-cell-address")
            .map(|a| (a.to_owned(), len("end-x"), len("end-y"))),
        name: e.attr(DRAW, "name").map(str::to_owned),
        shapes,
    })
}

/// A `draw:custom-shape` (`None` when it is not one); `styles` resolves its graphic style.
pub(crate) fn read_shape(
    e: &Element,
    cell: Option<(u32, u32)>,
    styles: &std::collections::HashMap<String, GraphicStyle>,
) -> Option<SheetShape> {
    if !e.is(DRAW, "custom-shape") {
        return None;
    }
    let len = |a: &str| {
        e.attr(SVG, a)
            .or_else(|| e.attr(TABLE, a))
            .and_then(crate::units::parse_length)
            .map_or(0.0, |t| f64::from(t.0) / 20.0)
    };
    let (fill, stroke) = e
        .attr(DRAW, "style-name")
        .and_then(|n| styles.get(n))
        .cloned()
        .unwrap_or_default();
    let text = e
        .children_named(TEXT, "p")
        .take(1_000)
        .map(crate::ods::paragraph_text)
        .collect::<Vec<_>>()
        .join("\n");
    Some(SheetShape {
        frame: SheetImage {
            cell,
            x: len("x"),
            y: len("y"),
            width: len("width"),
            height: len("height"),
            end: e
                .attr(TABLE, "end-cell-address")
                .map(|a| (a.to_owned(), len("end-x"), len("end-y"))),
            href: String::new(),
            name: e.attr(DRAW, "name").map(str::to_owned),
            description: e
                .child(SVG, "desc")
                .map(crate::ods::paragraph_text)
                .filter(|d| !d.is_empty()),
        },
        kind: e
            .child(DRAW, "enhanced-geometry")
            .and_then(|g| g.attr(DRAW, "type"))
            .unwrap_or("rectangle")
            .to_owned(),
        text,
        fill,
        stroke,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_shape_has_its_outline() {
        for kind in [
            "rectangle",
            "round-rectangle",
            "ooxml-homePlate",
            "no-such-shape",
        ] {
            let mut out = String::new();
            let shape = SheetShape {
                kind: kind.into(),
                ..SheetShape::default()
            };
            write_shape(&mut out, &shape, "gr1");
            assert!(out.contains("draw:enhanced-path=\"M"), "{kind}");
        }
    }
}
