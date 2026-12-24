//! What a viewer adds to form fields on screen: the field highlight and the drop-down button of
//! combo boxes (ISO 32000-2 §12.7.5). Measured on the reference viewer; nothing is printed.
use crate::store::Document;
use crate::widget_look15::{attr, border_width};
use crate::{interp, Interp};
use bo_render::{BlendMode, Command, Paint, Rgba};
use lopdf::{Dictionary, Object};
use std::fmt::Write as _;

/// Width of the drop-down button, whatever the height of the field (points).
const BUTTON: f32 = 9.0;

fn int(doc: &Document, d: &Dictionary, key: &[u8]) -> i64 {
    attr(doc, d, key).and_then(|o| o.as_i64().ok()).unwrap_or(0)
}

/// The highlight of widget `d` when fields to fill get `c`: none for hidden widgets, push
/// buttons and signed signature fields; violet for a field waiting for a signature. Fields
/// with the Required flag (Table 227, bit 2) get `required` when there is one.
pub(crate) fn tint_of(
    doc: &Document,
    d: &Dictionary,
    c: Rgba,
    required: Option<Rgba>,
) -> Option<Rgba> {
    let flags = d.get(b"F").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
    if d.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Widget") || flags & 2 != 0 {
        return None;
    }
    match attr(doc, d, b"FT").and_then(|o| o.as_name().ok()) {
        Some(b"Sig") => attr(doc, d, b"V")
            .is_none()
            .then_some(Rgba(213, 196, 255, 255)),
        Some(b"Btn") if int(doc, d, b"Ff") & (1 << 16) != 0 => None,
        _ if int(doc, d, b"Ff") & 2 != 0 => Some(required.unwrap_or(c)),
        _ => Some(c),
    }
}

/// Highlight the page content under the fields: one group, multiplied, so that lines and
/// boxes printed under a field stay visible.
pub(crate) fn under(it: &mut Interp<'_, '_>, fields: &[([f32; 4], Rgba)]) {
    let f = |v: u8| f32::from(v) / 255.0;
    let mut s = String::new();
    for (r, c) in fields {
        let _ = writeln!(
            s,
            "{} {} {} rg {} {} {} {} re f",
            f(c.0),
            f(c.1),
            f(c.2),
            r[0],
            r[1],
            r[2] - r[0],
            r[3] - r[1]
        );
    }
    let start = it.out.commands.len();
    it.run_form(s.as_bytes(), interp::IDENTITY, None, None);
    if it.out.commands.len() > start {
        it.out.commands.insert(
            start,
            Command::PushGroup {
                blend: Some(BlendMode::Multiply),
                mask: None,
                knockout: false,
                isolated: false,
            },
        );
        it.out.commands.push(Command::PopGroup);
    }
}

/// Highlight what a field draws itself. The reference takes the distance of the tint from
/// white off every colour: white becomes the tint, grey 191 becomes (157, 164, 191), black
/// stays black.
pub(crate) fn over(commands: &mut [Command], tint: Rgba) {
    let burn = |c: &mut Rgba| {
        c.0 = c.0.saturating_sub(255 - tint.0);
        c.1 = c.1.saturating_sub(255 - tint.1);
        c.2 = c.2.saturating_sub(255 - tint.2);
    };
    for cmd in commands {
        match cmd {
            Command::FillRect { color, .. }
            | Command::Line { color, .. }
            | Command::Glyphs { color, .. }
            | Command::BlurPath { color, .. } => burn(color),
            Command::Path { fill, stroke, .. } => {
                match fill {
                    Some(Paint::Solid { color }) => burn(color),
                    Some(Paint::Linear { stops, .. } | Paint::Radial { stops, .. }) => {
                        for s in stops {
                            burn(&mut s.color);
                        }
                    }
                    None => {}
                }
                if let Some(s) = stroke {
                    burn(&mut s.color);
                }
            }
            _ => {}
        }
    }
}

/// The drop-down button at the right end of a combo box (§12.7.5.4, bit 18 of `/Ff`): inside
/// the border when the field is high enough, a black frame, a light edge at the upper left and
/// a dark one at the lower right (1 pt each), an arrow 5.3 x 2.7 pt in the middle. The face is
/// (217, 192, 219) with the field highlight and grey without. Our own drawing.
pub(crate) fn combo_button(
    it: &mut Interp<'_, '_>,
    doc: &Document,
    d: &Dictionary,
    rect: [f32; 4],
    tinted: bool,
) {
    let flags = d.get(b"F").ok().and_then(|o| o.as_i64().ok()).unwrap_or(0);
    if attr(doc, d, b"FT").and_then(|o| o.as_name().ok()) != Some(b"Ch")
        || int(doc, d, b"Ff") & (1 << 17) == 0
        || flags & (2 | 32) != 0
    {
        return;
    }
    let (left, right) = (rect[0].min(rect[2]), rect[0].max(rect[2]));
    let (bottom, top) = (rect[1].min(rect[3]), rect[1].max(rect[3]));
    // Measured: 12 pt high with a 1 pt border and 16 with 3 are inset, 8 with 1 and 12 with 3
    // are not.
    let edge = border_width(doc, d);
    let inset = if top - bottom - 2.0 * edge >= BUTTON {
        edge
    } else {
        0.0
    };
    let (x1, y0, y1) = (right - inset, bottom + inset, top - inset);
    let w = BUTTON.min((right - left) / 2.0);
    let x0 = x1 - w;
    let (face, light, dark) = if tinted {
        ("0.851 0.753 0.859", "0.867 0.894 1", "0.365 0.392 0.498")
    } else {
        ("0.753 0.753 0.753", "1 1 1", "0.502 0.502 0.502")
    };
    let mut s = format!("0 g {x0} {y0} {w} {} re f\n", y1 - y0);
    let (bx0, by0, bx1, by1) = (x0 + 1.0, y0 + 1.0, x1 - 1.0, y1 - 1.0);
    if bx1 - bx0 > 2.0 && by1 - by0 > 2.0 {
        let (iw, ih) = (bx1 - bx0, by1 - by0);
        let _ = writeln!(
            s,
            "{dark} rg {bx0} {by0} {iw} {ih} re f\n\
             {light} rg {bx0} {by0} m {bx0} {by1} l {bx1} {by1} l {} {} l {} {} l {} {} l f\n\
             {face} rg {} {} {} {} re f",
            bx1 - 1.0,
            by1 - 1.0,
            bx0 + 1.0,
            by1 - 1.0,
            bx0 + 1.0,
            by0 + 1.0,
            bx0 + 1.0,
            by0 + 1.0,
            iw - 2.0,
            ih - 2.0
        );
    }
    let (cx, cy) = (x0 + w / 2.0, f32::midpoint(y0, y1));
    let (aw, ah) = (2.65 * w / BUTTON, 1.35 * w / BUTTON);
    let _ = write!(
        s,
        "0 g {} {} m {} {} l {cx} {} l f",
        cx - aw,
        cy + ah,
        cx + aw,
        cy + ah,
        cy - ah
    );
    it.run_form(s.as_bytes(), interp::IDENTITY, None, None);
}

#[cfg(test)]
mod required_tests {
    use super::*;

    #[test]
    fn required_fields_have_their_own_tint() {
        let doc = Document::from(lopdf::Document::new());
        let field = |ff: i64| {
            let mut d = Dictionary::new();
            d.set("Subtype", Object::Name(b"Widget".to_vec()));
            d.set("FT", Object::Name(b"Tx".to_vec()));
            d.set("Ff", Object::Integer(ff));
            d
        };
        let (blue, pink) = (Rgba(221, 228, 255, 255), Rgba(255, 218, 222, 255));
        assert_eq!(tint_of(&doc, &field(0), blue, Some(pink)), Some(blue));
        assert_eq!(tint_of(&doc, &field(2), blue, Some(pink)), Some(pink));
        assert_eq!(tint_of(&doc, &field(2), blue, None), Some(blue));
    }
}
