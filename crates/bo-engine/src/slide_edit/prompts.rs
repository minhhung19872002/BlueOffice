//! How the prompt of an empty placeholder ("Click to add title") is written while editing: in
//! the text style its layout gives it. The prompt itself is never part of the slide.

use bo_model::slide::{Presentation, Shape, TextBody};
use bo_pptx::inherit::{chain, effective_body, Level};
use serde::Serialize;

use super::geom::EMU_PT;

/// Text style and position of a prompt; lengths in points.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptLook {
    /// Typeface, theme fonts resolved.
    pub font: Option<String>,
    /// Font size.
    pub size: f64,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// `RRGGBB`; `None` when the style has no plain colour.
    pub color: Option<String>,
    /// Horizontal alignment.
    pub align: super::Align,
    /// §20.1.10.59 ST_TextAnchoringType: `t`, `ctr` or `b`.
    pub anchor: String,
    /// The text starts with a bullet.
    pub bullet: bool,
    /// Left, top, right and bottom inset (§21.1.2.1.1 bodyPr).
    pub insets: [f64; 4],
}

/// The look of the prompt of placeholder `s` on `slide`.
pub fn look(pres: &Presentation, slide: usize, s: &Shape) -> PromptLook {
    let mut probe = s.clone();
    probe.text.get_or_insert_with(TextBody::default);
    let f = super::format_state(pres, slide, &probe);
    let body = effective_body(&chain(pres, Level::Slide(slide), &probe));
    // §21.1.2.1.1 bodyPr: 0.1 inch at the sides and 0.05 inch above and below by default.
    let pt = |v: Option<i64>, default: i64| v.unwrap_or(default) as f64 / EMU_PT;
    PromptLook {
        font: f.font,
        size: f.size.unwrap_or(18.0),
        bold: f.bold,
        italic: f.italic,
        color: f.color,
        align: f.align.unwrap_or(super::Align::of(None)),
        anchor: body.anchor.unwrap_or_else(|| "t".to_owned()),
        bullet: f.bullets,
        insets: [
            pt(body.l_ins, 91_440),
            pt(body.t_ins, 45_720),
            pt(body.r_ins, 91_440),
            pt(body.b_ins, 45_720),
        ],
    }
}
