//! The picture of a push button (ISO 32000-1 §12.5.6.19 Table 189 `/I`, `/TP`; how it fits its
//! part of the button: §12.7.7.3 Table 247 icon fit `/IF`), for looks made again when the
//! button's properties change.
use super::{attr, n, Look};
use crate::field_props::get;
use crate::interp::{mul, M};
use crate::resolve;
use crate::store::Document;
use lopdf::{Dictionary, Object, ObjectId};

/// Largest automatic caption size beside a picture.
const BESIDE: f32 = 12.0;

/// A box: left, bottom, width, height.
type Area = [f32; 4];

/// The picture's part of the `inner` box and the caption's left and baseline, for a caption
/// `tw` wide of `size`; `None` for what the layout does not show.
fn areas(layout: i64, inner: Area, tw: f32, size: f32) -> (Option<Area>, Option<(f32, f32)>) {
    let [x, y, w, h] = inner;
    let line = size * 1.2;
    let across = x + (w - tw) / 2.0;
    let middle = y + (h - size * 0.7) / 2.0;
    let rest_h = (h - line).max(0.0);
    let rest_w = (w - tw - size * 0.3).max(0.0);
    match layout {
        1 => (Some(inner), None),
        2 => (
            Some([x, y + line, w, rest_h]),
            Some((across, y + size * 0.3)),
        ),
        3 => (Some([x, y, w, rest_h]), Some((across, y + h - size * 0.95))),
        4 => (Some([x, y, rest_w, h]), Some((x + w - tw, middle))),
        5 => (Some([x + w - rest_w, y, rest_w, h]), Some((x, middle))),
        6 => (Some(inner), Some((across, middle))),
        _ => (None, Some((across, middle))),
    }
}

/// The icon's own box: left, bottom, width, height.
fn natural(doc: &Document, icon: &Dictionary) -> Option<(Area, bool)> {
    let num = |o: &Object| resolve(doc, o).as_float().ok();
    if get(doc, icon, b"Subtype").and_then(|o| o.as_name().ok()) == Some(b"Image") {
        let side = |k: &[u8]| get(doc, icon, k).and_then(num).filter(|v| *v > 0.0);
        return Some(([0.0, 0.0, side(b"Width")?, side(b"Height")?], true));
    }
    let list = |k: &[u8]| -> Option<Vec<f32>> {
        let a = get(doc, icon, k)?.as_array().ok()?;
        a.iter().map(num).collect()
    };
    let b = <[f32; 4]>::try_from(list(b"BBox")?).ok()?;
    let m: M = list(b"Matrix")
        .and_then(|m| <[f32; 6]>::try_from(m).ok())
        .unwrap_or(crate::interp::IDENTITY);
    let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for (px, py) in [(b[0], b[1]), (b[2], b[1]), (b[2], b[3]), (b[0], b[3])] {
        let q = mul([1.0, 0.0, 0.0, 1.0, px, py], m);
        r = [
            r[0].min(q[4]),
            r[1].min(q[5]),
            r[2].max(q[4]),
            r[3].max(q[5]),
        ];
    }
    let (w, h) = (r[2] - r[0], r[3] - r[1]);
    (w > 0.0 && h > 0.0).then_some(([r[0], r[1], w, h], false))
}

/// The matrix that puts a picture of box `own` into `area` as `fit` says.
fn fitted(doc: &Document, fit: Option<&Dictionary>, own: Area, image: bool, area: Area) -> M {
    let name = |k: &[u8]| {
        fit.and_then(|f| get(doc, f, k))
            .and_then(|o| o.as_name().ok())
    };
    let (mut sx, mut sy) = (area[2] / own[2], area[3] / own[3]);
    if name(b"S") != Some(b"A") {
        sx = sx.min(sy);
        sy = sx;
    }
    let bigger = own[2] > area[2] || own[3] > area[3];
    let scales = match name(b"SW") {
        Some(b"B") => bigger,
        Some(b"S") => !bigger,
        Some(b"N") => false,
        _ => true,
    };
    if !scales {
        (sx, sy) = (1.0, 1.0);
    }
    let share = |i: usize| {
        fit.and_then(|f| get(doc, f, b"A"))
            .and_then(|o| o.as_array().ok())
            .and_then(|a| resolve(doc, a.get(i)?).as_float().ok())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0)
    };
    let x = area[0] + (area[2] - own[2] * sx) * share(0) - own[0] * sx;
    let y = area[1] + (area[3] - own[3] * sy) * share(1) - own[1] * sy;
    if image {
        [own[2] * sx, 0.0, 0.0, own[3] * sy, x, y]
    } else {
        [sx, 0.0, 0.0, sy, x, y]
    }
}

/// The picture of push button `d`: its object and the operators that draw it (as `/BoI`); the
/// caption of `look` moves to its place, or goes.
pub(super) fn place(
    doc: &Document,
    d: &Dictionary,
    look: &mut Look,
    auto_size: bool,
    measure: &dyn Fn(&str) -> f32,
) -> Option<(ObjectId, String)> {
    let mk = get(doc, d, b"MK")?.as_dict().ok()?;
    let id = mk.get(b"I").ok()?.as_reference().ok()?;
    let icon = &doc.get_object(id).ok()?.as_stream().ok()?.dict;
    let layout = get(doc, mk, b"TP")?.as_i64().ok()?;
    let (own, image) = natural(doc, icon)?;
    if auto_size && (2..=5).contains(&layout) {
        look.size = look.size.min(BESIDE);
    }
    let tw = look
        .runs
        .first()
        .map_or(0.0, |r| measure(&r.text) * look.size);
    let (area, text) = if look.runs.is_empty() {
        areas(i64::from(layout > 0), look.clip, 0.0, 0.0)
    } else {
        areas(layout, look.clip, tw, look.size)
    };
    match text {
        Some((x, y)) => {
            for r in &mut look.runs {
                (r.x, r.y) = (x, y);
            }
        }
        None => look.runs.clear(),
    }
    let area = area.filter(|a| a[2] > 0.5 && a[3] > 0.5)?;
    let fit = get(doc, mk, b"IF").and_then(|o| o.as_dict().ok());
    let m = fitted(doc, fit, own, image, area);
    let nums = m.map(n).join(" ");
    let [x, y, w, h] = area;
    Some((
        id,
        format!(
            "q {} {} {} {} re W n {nums} cm /BoI Do Q\n",
            n(x),
            n(y),
            n(w),
            n(h)
        ),
    ))
}

/// Put the caption of `look` where the layout has it beside a picture that is drawn already.
pub(super) fn beside_drawn(
    doc: &Document,
    d: &Dictionary,
    look: &mut Look,
    auto_size: bool,
    measure: &dyn Fn(&str) -> f32,
) {
    let layout = get(doc, d, b"MK")
        .and_then(|o| get(doc, o.as_dict().ok()?, b"TP")?.as_i64().ok())
        .unwrap_or(0);
    if auto_size && (2..=5).contains(&layout) {
        look.size = look.size.min(BESIDE);
    }
    let Some(r) = look.runs.first_mut() else {
        return;
    };
    let tw = measure(&r.text) * look.size;
    match areas(layout, look.clip, tw, look.size).1 {
        Some((x, y)) => (r.x, r.y) = (x, y),
        None => look.runs.clear(),
    }
}

/// Whether the drawing of widget `d` holds more than its dictionaries say: a signature, or a
/// button with a picture that is only in the drawing.
pub(crate) fn drawn_only(doc: &Document, d: &Dictionary) -> bool {
    match attr(doc, d, b"FT").and_then(|o| o.as_name().ok()) {
        Some(b"Sig") => attr(doc, d, b"V").is_some(),
        Some(b"Btn") => {
            let mk = get(doc, d, b"MK").and_then(|o| o.as_dict().ok());
            let named = mk.is_some_and(|m| m.has(b"I"));
            let picture_only = mk
                .and_then(|m| get(doc, m, b"TP"))
                .is_some_and(|o| matches!(o, Object::Integer(1)));
            let holds = || {
                let n = get(doc, get(doc, d, b"AP")?.as_dict().ok()?, b"N")?;
                let res = get(doc, &n.as_stream().ok()?.dict, b"Resources")?;
                get(doc, res.as_dict().ok()?, b"XObject")?.as_dict().ok()
            };
            !named && (picture_only || holds().is_some_and(|x| !x.is_empty()))
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_layout_shares_the_button_between_picture_and_caption() {
        let inner = [2.0, 2.0, 96.0, 46.0];
        let of = |l| areas(l, inner, 30.0, 10.0);
        assert!(of(0).0.is_none());
        assert!(of(1).1.is_none());
        for l in 2..=5 {
            let (a, t) = of(l);
            let (a, (x, y)) = (a.expect("picture"), t.expect("caption"));
            // The caption's box and the picture's do not meet, and both are inside.
            let (l, r, b, t) = (x, x + 30.0, y - 2.5, y + 7.5);
            let apart =
                r <= a[0] || l >= a[0] + a[2] || t <= a[1] + 0.01 || b >= a[1] + a[3] - 0.01;
            assert!(apart, "{a:?} {x} {y}");
            assert!(l >= 2.0 && r <= 98.0 && b >= 2.0 && t <= 48.0, "{x} {y}");
        }
        assert_eq!(of(6).0, Some(inner));
    }

    #[test]
    fn a_picture_keeps_its_shape_unless_told_otherwise() {
        let page = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] >>";
        let bytes = crate::tests::build_pdf(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            page,
        ]);
        let pdf = crate::PdfDocument::open(bytes, crate::standard_fonts()).expect("opens");
        let doc = &pdf.doc;
        let own = [0.0, 0.0, 10.0, 20.0];
        let area = [0.0, 0.0, 100.0, 100.0];
        assert_eq!(
            fitted(doc, None, own, false, area),
            [5.0, 0.0, 0.0, 5.0, 25.0, 0.0]
        );
        let mut fit = Dictionary::new();
        fit.set("S", Object::Name(b"A".to_vec()));
        assert_eq!(
            fitted(doc, Some(&fit), own, true, area),
            [100.0, 0.0, 0.0, 100.0, 0.0, 0.0]
        );
        fit.set("SW", Object::Name(b"N".to_vec()));
        assert_eq!(
            fitted(doc, Some(&fit), own, false, area),
            [1.0, 0.0, 0.0, 1.0, 45.0, 40.0]
        );
    }
}
