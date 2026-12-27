//! The look of a form field widget made from its dictionaries (ISO 32000-2 §12.7.4.3 variable
//! text, §12.7.5 field types, §12.5.6.19 `/MK`, §12.5.4 `/BS`), for widgets that come without
//! an appearance stream and for forms that ask the viewer to make them (`/NeedAppearances`,
//! §12.7.3 Table 224). One layout serves both the page drawing (screen, print, page export) and
//! the appearance streams written when a field is filled or its properties change.
//!
//! Sizes were measured on the reference editor's page (black box): text starts at the border's
//! inner edge, an automatic size fills the inner height / 1.15, lines are 1.115 em apart, marks
//! take a fixed share of the inner square.
use crate::field_props::{color_of, get, obj_text, parse_da};
use crate::forms::FieldKind;
use crate::interp::{mul, Interp, M};
use crate::store::Document;
use crate::{annot::nums, fallback, filters, resolve, text_string, FormField, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::fmt::Write as _;

#[path = "typing30.rs"]
mod typing30;
pub use typing30::{Typed, TypedLine};
#[path = "button_art31.rs"]
mod button_art31;
#[path = "button_drawn31.rs"]
mod button_drawn31;
#[path = "button_icon31.rs"]
mod button_icon31;
pub(crate) use button_icon31::drawn_only;

/// Line height of variable text, in em.
const LEADING: f32 = 1.115;
/// Height of the first line's baseline below its top, in em (Helvetica's ascent).
const ASCENT: f32 = 0.905;
/// Bar behind a chosen list box row: (0, 32, 112) on screen under the field highlight.
const LIST_BAR: &str = "0 0.231 0.439 rg";

fn n(v: f32) -> String {
    crate::objects::num(v)
}

/// Border styles (§12.5.4 Table 168).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Border {
    Solid,
    Dashed,
    Beveled,
    Inset,
    Underline,
}

/// One piece of text of a look: baseline start in the widget's own space (y up).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Run {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) text: String,
    /// White text on a chosen list row.
    pub(crate) light: bool,
}

/// A widget's look: drawing operators and text in a `w` × `h` box, turned by `matrix`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Look {
    pub(crate) w: f32,
    pub(crate) h: f32,
    /// Maps the box onto the widget's rectangle at the origin (`/MK /R`).
    pub(crate) matrix: M,
    /// Fill, border, bars and marks.
    pub(crate) shapes: String,
    pub(crate) runs: Vec<Run>,
    /// Text size.
    pub(crate) size: f32,
    pub(crate) ink: [f32; 3],
    /// Text clip: left, bottom, width, height.
    pub(crate) clip: [f32; 4],
}

/// What a widget and its field say about its look.
#[derive(Debug, Clone)]
pub(crate) struct Traits {
    pub(crate) kind: FieldKind,
    w: f32,
    h: f32,
    rotation: i64,
    fill: Option<[f32; 3]>,
    border: Option<[f32; 3]>,
    style: Border,
    width: f32,
    /// Resource name of the text font (`/DA`).
    pub(crate) font: String,
    size: f32,
    ink: [f32; 3],
    align: i64,
    multiline: bool,
    password: bool,
    /// Cells of a comb field.
    comb: usize,
    /// Text shown (text fields, combo boxes) or the caption (push buttons).
    pub(crate) text: String,
    rows: Vec<String>,
    chosen: Vec<usize>,
    top: usize,
    pub(crate) checked: bool,
    /// ZapfDingbats character of the mark.
    mark: char,
    /// Its value is shown through a format script.
    formatted: bool,
}

/// An attribute of the widget `d`, inherited from its field and the field's parents (§12.7.4.1).
pub(crate) fn attr<'a>(doc: &'a Document, d: &'a Dictionary, key: &[u8]) -> Option<&'a Object> {
    let mut cur = d;
    for _ in 0..32 {
        // `null` is the same as absent (§7.3.9).
        if let Some(v) = get(doc, cur, key).filter(|v| !matches!(v, Object::Null)) {
            return Some(v);
        }
        cur = get(doc, cur, b"Parent")?.as_dict().ok()?;
    }
    None
}

pub(crate) fn acro_form(doc: &Document) -> Option<&Dictionary> {
    get(doc, doc.catalog().ok()?, b"AcroForm")?.as_dict().ok()
}

/// Text of a field value: a string, a name or a text stream (§7.9.3).
fn value_text(doc: &Document, o: &Object) -> String {
    match o {
        Object::Stream(s) => filters::stream_bytes(doc, s)
            .map(|b| text_string(&b))
            .unwrap_or_default(),
        o => obj_text(o),
    }
}

/// Border width of the widget `d` (§12.5.4 `/BS`, or the older `/Border` array).
pub(crate) fn border_width(doc: &Document, d: &Dictionary) -> f32 {
    get(doc, d, b"BS")
        .and_then(|o| o.as_dict().ok())
        .and_then(|b| get(doc, b, b"W"))
        .and_then(|o| o.as_float().ok())
        .or_else(|| {
            // Corner radii, then the width (§12.5.2 Table 166).
            let a = get(doc, d, b"Border")?.as_array().ok()?;
            resolve(doc, a.get(2)?).as_float().ok()
        })
        .unwrap_or(1.0)
        .clamp(0.0, 12.0)
}

/// Read what decides the look of the widget `d`.
pub(crate) fn traits(doc: &Document, d: &Dictionary) -> Option<Traits> {
    let int = |k: &[u8]| attr(doc, d, k).and_then(|o| o.as_i64().ok());
    let flags = int(b"Ff").unwrap_or(0);
    let bit = |b: u32| flags & (1 << (b - 1)) != 0;
    let kind = match attr(doc, d, b"FT")?.as_name().ok()? {
        b"Tx" => FieldKind::Text,
        b"Btn" if bit(17) => FieldKind::Button,
        b"Btn" if bit(16) => FieldKind::Radio,
        b"Btn" => FieldKind::CheckBox,
        b"Ch" if bit(18) => FieldKind::Combo,
        b"Ch" => FieldKind::List,
        b"Sig" => FieldKind::Signature,
        _ => return None,
    };
    let rect: Vec<f32> = get(doc, d, b"Rect")?
        .as_array()
        .ok()?
        .iter()
        .filter_map(|o| resolve(doc, o).as_float().ok())
        .collect();
    let [x0, y0, x1, y1] = <[f32; 4]>::try_from(rect.as_slice()).ok()?;
    let mk = get(doc, d, b"MK").and_then(|o| o.as_dict().ok());
    let bs = get(doc, d, b"BS").and_then(|o| o.as_dict().ok());
    let border = color_of(mk.and_then(|m| get(doc, m, b"BC")));
    let width = border_width(doc, d);
    let da = attr(doc, d, b"DA")
        .or_else(|| acro_form(doc).and_then(|a| get(doc, a, b"DA")))
        .map(obj_text)
        .unwrap_or_default();
    let (_, size, ink) = parse_da(&da);
    let parts: Vec<&str> = da.split_whitespace().collect();
    let font = parts
        .iter()
        .position(|p| *p == "Tf")
        .and_then(|i| i.checked_sub(2))
        .map(|i| parts[i].trim_start_matches('/').to_owned())
        .unwrap_or_default();
    // Options: (export value, shown text) (§12.7.5.4 Table 234).
    let options: Vec<(String, String)> = attr(doc, d, b"Opt")
        .and_then(|o| o.as_array().ok())
        .map(|a| {
            a.iter()
                .map(|o| match resolve(doc, o) {
                    Object::Array(p) => {
                        let at = |i: usize| p.get(i).map(|x| obj_text(resolve(doc, x)));
                        let export = at(0).unwrap_or_default();
                        let shown = at(1).unwrap_or_else(|| export.clone());
                        (export, shown)
                    }
                    x => (obj_text(x), obj_text(x)),
                })
                .collect()
        })
        .unwrap_or_default();
    let v = attr(doc, d, b"V");
    let values: Vec<String> = match v {
        Some(Object::Array(a)) => a.iter().map(|o| obj_text(resolve(doc, o))).collect(),
        Some(o) => vec![value_text(doc, o)],
        None => Vec::new(),
    };
    // A long value is cut: no box shows more, and laying it out stays quick.
    let mut text: String = values
        .first()
        .map(|v| v.chars().take(20_000).collect())
        .unwrap_or_default();
    let mut chosen = Vec::new();
    match kind {
        FieldKind::Combo => {
            if let Some((_, shown)) = options.iter().find(|(e, _)| *e == text) {
                text.clone_from(shown);
            }
        }
        FieldKind::List => {
            chosen = (0..options.len())
                .filter(|&i| {
                    values
                        .iter()
                        .any(|x| *x == options[i].0 || *x == options[i].1)
                })
                .collect();
        }
        FieldKind::Button => {
            text = mk
                .and_then(|m| get(doc, m, b"CA"))
                .map(obj_text)
                .unwrap_or_default();
        }
        _ => {}
    }
    let on = marked(doc, d, kind, v);
    let mark = mk
        .and_then(|m| get(doc, m, b"CA"))
        .map(obj_text)
        .and_then(|s| s.chars().next())
        .unwrap_or(if kind == FieldKind::Radio { 'l' } else { '4' });
    let usize_of = |k: &[u8]| int(k).and_then(|v| usize::try_from(v).ok()).unwrap_or(0);
    let multiline = kind == FieldKind::Text && bit(13);
    let password = kind == FieldKind::Text && bit(14);
    Some(Traits {
        kind,
        w: (x1 - x0).abs(),
        h: (y1 - y0).abs(),
        rotation: mk
            .and_then(|m| get(doc, m, b"R"))
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0)
            .rem_euclid(360),
        fill: color_of(mk.and_then(|m| get(doc, m, b"BG"))),
        border: border.filter(|_| width > 0.0),
        style: match bs
            .and_then(|b| get(doc, b, b"S"))
            .and_then(|o| o.as_name().ok())
        {
            Some(b"D") => Border::Dashed,
            Some(b"B") => Border::Beveled,
            Some(b"I") => Border::Inset,
            Some(b"U") => Border::Underline,
            _ => Border::Solid,
        },
        width,
        font,
        size: size.abs(),
        ink,
        align: int(b"Q").unwrap_or(0),
        multiline,
        password,
        // The comb flag counts only without multiline and password (§12.7.5.3 Table 231).
        comb: if kind == FieldKind::Text && bit(25) && !multiline && !password {
            usize_of(b"MaxLen").min(1000)
        } else {
            0
        },
        text,
        rows: options.into_iter().map(|(_, s)| s).collect(),
        chosen,
        top: usize_of(b"TI"),
        checked: on,
        mark,
        formatted: attr(doc, d, b"RV").is_some()
            || attr(doc, d, b"AA")
                .and_then(|o| o.as_dict().ok())
                .is_some_and(|a| a.has(b"F")),
    })
}

/// A filled circle or ring path around (`cx`, `cy`).
fn circle(cx: f32, cy: f32, r: f32) -> String {
    let k = 0.5523 * r;
    let mut s = format!("{} {} m ", n(cx + r), n(cy));
    for [a, b, c, d, e, f] in [
        [r, k, k, r, 0.0, r],
        [-k, r, -r, k, -r, 0.0],
        [-r, -k, -k, -r, 0.0, -r],
        [k, -r, r, -k, r, 0.0],
    ] {
        let _ = write!(
            s,
            "{} {} {} {} {} {} c ",
            n(cx + a),
            n(cy + b),
            n(cx + c),
            n(cy + d),
            n(cx + e),
            n(cy + f)
        );
    }
    s.push_str("h ");
    s
}

fn polygon(points: &[(f32, f32)]) -> String {
    let mut s = String::new();
    for (i, (x, y)) in points.iter().enumerate() {
        let _ = write!(s, "{} {} {} ", n(*x), n(*y), if i == 0 { "m" } else { "l" });
    }
    s.push_str("h ");
    s
}

fn rgb(c: [f32; 3], op: &str) -> String {
    format!("{} {} {} {op} ", n(c[0]), n(c[1]), n(c[2]))
}

/// Text broken into lines no wider than `width` (at size 1 × `size`), at spaces where possible.
fn wrap(text: &str, width: f32, size: f32, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    wrap_kept(&text, width, size, measure)
        .into_iter()
        .map(|(_, l)| l.trim_end().to_owned())
        .collect()
}

/// [`wrap`] with the index of each line's first character, spaces at the ends kept.
fn wrap_kept(
    text: &str,
    width: f32,
    size: f32,
    measure: &dyn Fn(&str) -> f32,
) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut at = 0;
    let mut push = |line: String, at: &mut usize| {
        let n = line.chars().count();
        out.push((*at, line));
        *at += n;
        out.len()
    };
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split_inclusive(' ') {
            if !line.is_empty() && measure((line.clone() + word).trim_end()) * size > width {
                push(std::mem::take(&mut line), &mut at);
            }
            line.push_str(word);
            // A word wider than the box breaks between characters.
            loop {
                let mut w = 0.0;
                let cut = line.char_indices().find_map(|(i, c)| {
                    if c != ' ' {
                        w += measure(c.encode_utf8(&mut [0; 4])) * size;
                    }
                    (i > 0 && c != ' ' && w > width).then_some(i)
                });
                let Some(cut) = cut else { break };
                let rest = line.split_off(cut);
                push(std::mem::replace(&mut line, rest), &mut at);
            }
        }
        if push(line, &mut at) > 5000 {
            break;
        }
        // The line break.
        at += 1;
    }
    out
}

impl Traits {
    /// Thickness of the border on each side, inner edges included.
    fn inset(&self) -> f32 {
        match self.style {
            Border::Beveled | Border::Inset => 2.0 * self.width,
            _ => self.width,
        }
    }

    /// Whether the stored appearance stays although the form asks for new ones: push buttons
    /// and signatures carry pictures and text that the dictionaries do not, formatted values
    /// need their script.
    pub(crate) fn keeps_stored(&self) -> bool {
        matches!(self.kind, FieldKind::Button | FieldKind::Signature) || self.formatted
    }

    /// Text size: the `/DA` size, or for 0 the size that fits the box (§12.7.4.3).
    pub(crate) fn text_size(&self, measure: &dyn Fn(&str) -> f32) -> f32 {
        if self.size > 0.0 {
            return self.size;
        }
        let (w, h) = self.inner();
        if self.kind == FieldKind::List {
            return 12.0;
        }
        if self.multiline {
            let mut size = 12.0;
            while size > 4.0 {
                let lines = wrap(&self.text, w - 2.0, size, measure).len();
                if lines as f32 * size * LEADING <= h {
                    break;
                }
                size -= 0.5;
            }
            return size;
        }
        let by_height = (h / 1.15).max(4.0);
        let tw = if self.comb > 0 {
            0.0
        } else {
            measure(&self.shown())
        };
        if tw * by_height > w && tw > 0.0 {
            (w / tw).max(4.0)
        } else {
            by_height
        }
    }

    /// Width and height inside the border, before `/MK /R` turns the box.
    fn inner(&self) -> (f32, f32) {
        let (w, h) = self.boxed();
        let i = 2.0 * self.inset();
        ((w - i).max(1.0), (h - i).max(1.0))
    }

    fn boxed(&self) -> (f32, f32) {
        if self.rotation % 180 == 90 {
            (self.h, self.w)
        } else {
            (self.w, self.h)
        }
    }

    fn shown(&self) -> String {
        if self.password {
            "*".repeat(self.text.chars().count())
        } else {
            self.text.lines().next().unwrap_or("").to_owned()
        }
    }

    /// Fill and border.
    fn frame(&self) -> String {
        let (w, h) = self.boxed();
        let bw = self.width;
        let mut s = String::new();
        if self.kind == FieldKind::Radio && self.mark == 'l' {
            // Round buttons have a round field and border.
            let r = (w.min(h) / 2.0 - 1.1 - bw / 2.0).max(1.0);
            let ring = circle(w / 2.0, h / 2.0, r);
            if let Some(c) = self.fill {
                s.push_str(&(rgb(c, "rg") + &ring + "f\n"));
            }
            if let Some(c) = self.border {
                let _ = writeln!(s, "{}{} w {ring}S", rgb(c, "RG"), n(bw));
            }
            return s;
        }
        if let Some(c) = self.fill {
            let _ = writeln!(s, "{}0 0 {} {} re f", rgb(c, "rg"), n(w), n(h));
        }
        let Some(c) = self.border else { return s };
        let half = bw / 2.0;
        let _ = write!(s, "{}{} w ", rgb(c, "RG"), n(bw));
        match self.style {
            Border::Underline => {
                let _ = writeln!(s, "0 {} m {} {} l S", n(half), n(w), n(half));
            }
            style => {
                let dash = style == Border::Dashed;
                let _ = writeln!(
                    s,
                    "{}{} {} {} {} re S{}",
                    if dash { "[3] 0 d " } else { "" },
                    n(half),
                    n(half),
                    n(w - bw),
                    n(h - bw),
                    if dash { " [] 0 d" } else { "" }
                );
            }
        }
        // Beveled / inset: a light and a dark edge inside the border.
        let edges = match self.style {
            Border::Beveled => Some(("1 g ", "0.5 g ")),
            Border::Inset => Some(("0.5 g ", "0.75 g ")),
            _ => None,
        };
        if let Some((upper, lower)) = edges {
            let (a, b) = (bw, 2.0 * bw);
            s.push_str(upper);
            s.push_str(&polygon(&[
                (a, a),
                (a, h - a),
                (w - a, h - a),
                (w - b, h - b),
                (b, h - b),
                (b, b),
            ]));
            s.push_str("f\n");
            s.push_str(lower);
            s.push_str(&polygon(&[
                (w - a, h - a),
                (w - a, a),
                (a, a),
                (b, b),
                (w - b, b),
                (w - b, h - b),
            ]));
            s.push_str("f\n");
        }
        s
    }

    /// The mark of a chosen check box or radio button (our own shapes for the ZapfDingbats
    /// characters of `/MK /CA`), its size measured as a share of the inner square.
    pub(crate) fn mark_shape(&self) -> String {
        let (w, h) = self.boxed();
        let (iw, ih) = self.inner();
        let s = iw.min(ih);
        let (cx, cy) = (w / 2.0, h / 2.0);
        let mut out = rgb(self.ink, "rg");
        match self.mark {
            'l' => {
                let share = if self.kind == FieldKind::Radio {
                    0.25
                } else {
                    0.32
                };
                out.push_str(&circle(cx, cy, s * share));
            }
            'n' => {
                let r = s * 0.34;
                let _ = write!(
                    out,
                    "{} {} {} {} re ",
                    n(cx - r),
                    n(cy - r),
                    n(2.0 * r),
                    n(2.0 * r)
                );
            }
            'u' => {
                let r = s * 0.31;
                out.push_str(&polygon(&[
                    (cx, cy + r),
                    (cx + r, cy),
                    (cx, cy - r),
                    (cx - r, cy),
                ]));
            }
            'H' => {
                let points: Vec<(f32, f32)> = (0..10u8)
                    .map(|i| {
                        let r = s * if i % 2 == 0 { 0.35 } else { 0.134 };
                        let a =
                            std::f32::consts::FRAC_PI_2 + f32::from(i) * std::f32::consts::PI / 5.0;
                        (cx + r * a.cos(), cy + r * a.sin())
                    })
                    .collect();
                out.push_str(&polygon(&points));
            }
            '8' => {
                // From corner to corner of the inner square.
                let r = s * 0.46;
                return format!(
                    "{}{} w {} {} m {} {} l {} {} m {} {} l S\n",
                    rgb(self.ink, "RG"),
                    n((s * 0.055).max(0.6)),
                    n(cx - r),
                    n(cy - r),
                    n(cx + r),
                    n(cy + r),
                    n(cx - r),
                    n(cy + r),
                    n(cx + r),
                    n(cy - r)
                );
            }
            _ => {
                // Check mark: a short and a long stroke.
                let r = s * 0.235;
                return format!(
                    "{}{} w 1 J 1 j {} {} m {} {} l {} {} l S\n",
                    rgb(self.ink, "RG"),
                    n((s * 0.1).max(1.0)),
                    n(cx - r * 0.8),
                    n(cy - r * 0.1),
                    n(cx - r * 0.25),
                    n(cy - r * 0.75),
                    n(cx + r * 0.8),
                    n(cy + r * 0.8)
                );
            }
        }
        out.push_str("f\n");
        out
    }

    /// Lay the widget out; `measure` gives the width of a text at size 1.
    pub(crate) fn look(&self, measure: &dyn Fn(&str) -> f32) -> Look {
        let (w, h) = self.boxed();
        let pad = self.inset();
        let (iw, ih) = self.inner();
        let size = self.text_size(measure);
        let mut shapes = self.frame();
        let mut runs = Vec::new();
        let at = |t: &str, extra: f32| match self.align {
            1 => (w - measure(t) * size) / 2.0,
            2 => w - pad - extra - measure(t) * size,
            _ => pad + extra,
        };
        // Capitals in the middle of the height.
        let middle = (h - size * 0.7) / 2.0;
        match self.kind {
            FieldKind::Text if self.multiline => {
                let down = 3.9_f32.min(((ih - size * LEADING) / 2.0).max(0.0));
                let first = h - pad - down - size * ASCENT;
                for (i, t) in wrap(&self.text, iw - 2.0, size, measure)
                    .into_iter()
                    .enumerate()
                {
                    let y = first - size * LEADING * i as f32;
                    if y < -size {
                        break;
                    }
                    if !t.is_empty() {
                        runs.push(Run {
                            x: at(&t, 1.0),
                            y,
                            text: t,
                            light: false,
                        });
                    }
                }
            }
            FieldKind::Text if self.comb > 0 => {
                // One character per cell, lines between the cells in the border's colour.
                let cell = w / self.comb as f32;
                if let Some(c) = self
                    .border
                    .filter(|_| matches!(self.style, Border::Solid | Border::Dashed))
                {
                    let _ = write!(shapes, "{}{} w ", rgb(c, "RG"), n(self.width));
                    for i in 1..self.comb {
                        let x = n(cell * i as f32);
                        let _ = write!(shapes, "{x} 0 m {x} {} l ", n(h));
                    }
                    shapes.push_str("S\n");
                }
                let len = self.text.chars().count().min(self.comb);
                let skip = match self.align {
                    1 => (self.comb - len) / 2,
                    2 => self.comb - len,
                    _ => 0,
                };
                for (i, c) in self.text.chars().take(self.comb).enumerate() {
                    let t = c.to_string();
                    runs.push(Run {
                        x: cell * ((i + skip) as f32 + 0.5) - measure(&t) * size / 2.0,
                        y: middle,
                        text: t,
                        light: false,
                    });
                }
            }
            FieldKind::Text | FieldKind::Combo | FieldKind::Button => {
                let t = self.shown();
                if !t.is_empty() {
                    let x = if self.kind == FieldKind::Button {
                        (w - measure(&t) * size) / 2.0
                    } else {
                        at(&t, 0.0)
                    };
                    runs.push(Run {
                        x,
                        y: middle,
                        text: t,
                        light: false,
                    });
                }
            }
            FieldKind::List => {
                let row = size * LEADING;
                for (i, t) in self.rows.iter().enumerate().skip(self.top) {
                    let top = h - pad - row * (i - self.top) as f32;
                    if top <= pad {
                        break;
                    }
                    let light = self.chosen.contains(&i);
                    if light {
                        let low = (top - row).max(pad);
                        let _ = writeln!(
                            shapes,
                            "{LIST_BAR} {} {} {} {} re f",
                            n(pad),
                            n(low),
                            n(iw),
                            n(top - low)
                        );
                    }
                    if !t.is_empty() {
                        runs.push(Run {
                            x: at(t, 0.0),
                            y: top - size * ASCENT,
                            text: t.clone(),
                            light,
                        });
                    }
                }
            }
            FieldKind::CheckBox | FieldKind::Radio => {
                if self.checked {
                    shapes.push_str(&self.mark_shape());
                }
            }
            FieldKind::Signature => {}
        }
        Look {
            w,
            h,
            matrix: match self.rotation {
                90 => [0.0, 1.0, -1.0, 0.0, h, 0.0],
                180 => [-1.0, 0.0, 0.0, -1.0, w, h],
                270 => [0.0, -1.0, 1.0, 0.0, 0.0, w],
                _ => crate::interp::IDENTITY,
            },
            shapes,
            runs,
            size,
            ink: self.ink,
            clip: [pad, pad, iw, ih],
        }
    }

    /// The option under `y` points below the top of a list box.
    pub(crate) fn row_at(&self, y: f32) -> usize {
        let row = self.text_size(&|_| 0.5) * LEADING;
        self.top + ((y - self.inset()) / row).floor().max(0.0) as usize
    }
}

/// A font of the form's resources that can show plain ASCII text as it is.
struct FormFont<'a> {
    res: &'a Dictionary,
    /// The font as the resources name it.
    font: &'a Object,
    /// Not embedded, with the usual codes: every viewer has all of its letters.
    whole: bool,
    first: usize,
    widths: Vec<f32>,
    face: Option<ttf_parser::Face<'static>>,
}

impl<'a> FormFont<'a> {
    fn find(doc: &'a Document, name: &str) -> Option<Self> {
        let res = get(doc, acro_form(doc)?, b"DR")?.as_dict().ok()?;
        let fonts = get(doc, res, b"Font")?.as_dict().ok()?;
        let entry = fonts.get(name.as_bytes()).ok()?;
        let font = resolve(doc, entry).as_dict().ok()?;
        let subtype = get(doc, font, b"Subtype")?.as_name().ok()?;
        if !matches!(subtype, b"Type1" | b"TrueType" | b"MMType1") {
            return None;
        }
        let base = get(doc, font, b"BaseFont")
            .and_then(|o| o.as_name().ok())
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .unwrap_or_default();
        let widths: Vec<f32> = get(doc, font, b"Widths")
            .and_then(|o| o.as_array().ok())
            .map(|a| {
                a.iter()
                    .map(|o| resolve(doc, o).as_float().unwrap_or(0.0) / 1000.0)
                    .collect()
            })
            .unwrap_or_default();
        let low = base.to_ascii_lowercase();
        // Fonts whose codes are not letters, and fixed pitch without widths to measure by.
        if low.contains("dingbats")
            || low.contains("symbol")
            || (widths.is_empty() && low.contains("courier"))
        {
            return None;
        }
        let own = get(doc, font, b"FontDescriptor").and_then(|o| o.as_dict().ok());
        let own = own.is_some_and(|d| {
            [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
                .iter()
                .any(|k| d.has(k))
        });
        // Other names for plain letters (the two quotes are usual, Annex D.3).
        let odd = get(doc, font, b"Encoding")
            .and_then(|e| e.as_dict().ok())
            .and_then(|e| get(doc, e, b"Differences")?.as_array().ok())
            .is_some_and(|a| {
                a.iter()
                    .filter_map(|o| o.as_i64().ok())
                    .any(|c| (32..127).contains(&c) && c != 39 && c != 96)
            });
        Some(Self {
            res,
            font: entry,
            whole: !own && !odd,
            first: get(doc, font, b"FirstChar")
                .and_then(|o| o.as_i64().ok())
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0),
            widths,
            face: bundled(fallback::face_for(&base)),
        })
    }

    fn width(&self, text: &str) -> f32 {
        if self.widths.is_empty() {
            return text_width(self.face.as_ref(), text);
        }
        text.bytes()
            .map(|b| {
                usize::from(b)
                    .checked_sub(self.first)
                    .and_then(|i| self.widths.get(i))
                    .copied()
                    .filter(|w| *w > 0.0)
                    .unwrap_or(0.5)
            })
            .sum()
    }
}

/// Whether a check box or radio button without appearance states is on; `v` is the field's
/// value.
pub(crate) fn marked(doc: &Document, d: &Dictionary, kind: FieldKind, v: Option<&Object>) -> bool {
    let state = get(doc, d, b"AS").and_then(|o| o.as_name().ok());
    match (state, v.and_then(|o| o.as_name().ok())) {
        (Some(s), _) => s != b"Off",
        // Without a state the field's value decides; several radio buttons then share one
        // value and none can be told from the others.
        (None, Some(v)) => kind == FieldKind::CheckBox && v != b"Off",
        (None, None) => false,
    }
}

/// Hexadecimal string of a text-showing operand.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02X}");
        s
    })
}

/// Bundled face `face`, parsed once for a widget.
fn bundled(face: usize) -> Option<ttf_parser::Face<'static>> {
    fallback::face_data(face).and_then(|d| ttf_parser::Face::parse(d, 0).ok())
}

/// Width of `text` at size 1.
fn text_width(face: Option<&ttf_parser::Face<'_>>, text: &str) -> f32 {
    face.map_or_else(
        || text.chars().count() as f32 * 0.5,
        |f| crate::sigappear::advance(f, text, 1.0),
    )
}

/// Bundled face for a font that is not used itself.
pub(crate) fn face_of(name: &str) -> usize {
    match name {
        "TiRo" => 0,
        "TiBo" => 1,
        "TiIt" => 2,
        "TiBI" => 3,
        "HeBo" => fallback::SANS + 1,
        "HeOb" => fallback::SANS + 2,
        "HeBO" => fallback::SANS + 3,
        n => fallback::face_for(n),
    }
}

/// Whether the form asks viewers to make every appearance (§12.7.3 Table 224).
pub(crate) fn need_appearances(doc: &Document) -> bool {
    acro_form(doc)
        .and_then(|a| get(doc, a, b"NeedAppearances"))
        .is_some_and(|o| matches!(o, Object::Boolean(true)))
}

/// Draw the widget `d` from its dictionaries into `rect` (user space) when it has no normal
/// appearance (`stored` false) or the form asks for new ones. Returns whether it did; `false`
/// leaves the stored appearance to the caller.
pub(crate) fn draw<'a>(
    it: &mut Interp<'_, 'a>,
    doc: &'a Document,
    d: &'a Dictionary,
    rect: [f32; 4],
    stored: bool,
) -> bool {
    if stored && !need_appearances(doc) {
        return false;
    }
    let Some(t) = traits(doc, d) else {
        return false;
    };
    // An unsigned signature field shows nothing (as in the reference viewer).
    if (stored && t.keeps_stored()) || t.kind == FieldKind::Signature || t.w < 0.1 || t.h < 0.1 {
        return false;
    }
    let ascii = |s: &str| s.bytes().all(|b| (0x20..0x7f).contains(&b));
    let font = FormFont::find(doc, &t.font);
    let outline = bundled(face_of(&t.font));
    let own = |s: &str| font.as_ref().filter(|_| ascii(s));
    let measure = |s: &str| own(s).map_or_else(|| text_width(outline.as_ref(), s), |f| f.width(s));
    let look = t.look(&measure);
    let mut content = look.shapes.clone().into_bytes();
    if !look.runs.is_empty() {
        let [x, y, w, h] = look.clip;
        let mut s = format!("q {} {} {} {} re W n ", n(x), n(y), n(w), n(h));
        for r in &look.runs {
            s.push_str(&if r.light {
                "1 g ".to_owned()
            } else {
                rgb(look.ink, "rg")
            });
            if own(&r.text).is_some() {
                let hex: String = hex(r.text.as_bytes());
                let _ = writeln!(
                    s,
                    "BT /{} {} Tf {} {} Td <{hex}> Tj ET",
                    t.font,
                    n(look.size),
                    n(r.x),
                    n(r.y)
                );
            } else if let Some(f) = &outline {
                let (p, _) = crate::sigappear::text_path(f, &r.text, look.size, r.x, r.y);
                s.push_str(&p);
                s.push_str("f\n");
            }
        }
        s.push_str("Q\n");
        content.extend_from_slice(s.as_bytes());
    }
    // The box onto the rectangle drawn (a NoZoom widget's is scaled).
    let (x0, y0) = (rect[0].min(rect[2]), rect[1].min(rect[3]));
    let (sx, sy) = (
        (rect[2] - rect[0]).abs() / t.w,
        (rect[3] - rect[1]).abs() / t.h,
    );
    let m = mul(look.matrix, [sx, 0.0, 0.0, sy, x0, y0]);
    it.run_form(
        &content,
        m,
        Some(&[0.0, 0.0, look.w, look.h]),
        font.map(|f| f.res),
    );
    true
}

impl PdfDocument {
    /// Write the normal appearance of `widget` from its dictionaries, text in the embedded
    /// Unicode font. `on` names the "on" state of a check box or radio button.
    pub(crate) fn widget_appearance15(
        &mut self,
        widget: ObjectId,
        on: &[u8],
    ) -> Result<(), String> {
        self.widget_appearance31(widget, on, self.border31(widget))
    }

    /// [`Self::widget_appearance15`] when the border was `border` wide in the drawing so far.
    pub(crate) fn widget_appearance31(
        &mut self,
        widget: ObjectId,
        on: &[u8],
        border: f32,
    ) -> Result<(), String> {
        let drawn = self.lift_picture31(widget, border);
        let d = self.doc.get_dictionary(widget).map_err(|e| e.to_string())?;
        let Some(mut t) = traits(&self.doc, d) else {
            return Ok(());
        };
        let face = face_of(&t.font);
        let parsed = bundled(face);
        let measure = |s: &str| text_width(parsed.as_ref(), s);
        let mut ap = Dictionary::new();
        if matches!(t.kind, FieldKind::CheckBox | FieldKind::Radio) {
            let checked = t.checked;
            let mut states = Dictionary::new();
            for (name, state) in [(on, true), (b"Off".as_slice(), false)] {
                t.checked = state;
                let look = t.look(&measure);
                let id = self.look_form15(&look, look.shapes.clone(), Dictionary::new());
                states.set(name.to_vec(), Object::Reference(id));
            }
            ap.set("N", states);
            self.touch(widget);
            if let Ok(d) = self.doc.get_dictionary_mut(widget) {
                let state = if checked { on } else { b"Off".as_slice() };
                d.set("AS", Object::Name(state.to_vec()));
            }
        } else {
            let mut look = t.look(&measure);
            // Plain text names the form's own font, as other programs write it: a filled form
            // would otherwise carry our whole typeface (round 38).
            let mut own = None;
            if matches!(t.kind, FieldKind::Text | FieldKind::Combo | FieldKind::List) {
                let plain = |s: &str| {
                    s.bytes()
                        .all(|b| (0x20..0x7f).contains(&b) && !matches!(b, b'\'' | b'`'))
                };
                if let Some(f) = FormFont::find(&self.doc, &t.font).filter(|f| f.whole) {
                    let with = t.look(&|s: &str| if plain(s) { f.width(s) } else { measure(s) });
                    if with.runs.iter().all(|r| plain(&r.text)) {
                        own = Some(f.font.clone());
                        look = with;
                    }
                }
            }
            let mut content = look.shapes.clone();
            let mut res = Dictionary::new();
            if t.kind == FieldKind::Button {
                let auto = t.size <= 0.0;
                if let Some((icon, s)) =
                    button_icon31::place(&self.doc, d, &mut look, auto, &measure)
                {
                    content.push_str(&s);
                    let mut x = Dictionary::new();
                    x.set("BoI", Object::Reference(icon));
                    res.set("XObject", x);
                } else if let Some(id) = drawn {
                    button_icon31::beside_drawn(&self.doc, d, &mut look, auto, &measure);
                    self.show_picture31(id, &look, &mut content, &mut res);
                }
            }
            if matches!(t.kind, FieldKind::Text | FieldKind::Combo | FieldKind::List) {
                content.push_str("/Tx BMC\n");
            }
            if !look.runs.is_empty() {
                let mut fonts = Dictionary::new();
                let named = own.is_some();
                let font = match own {
                    Some(f) => f,
                    None => Object::Reference(self.embed_text(face, "")?.0),
                };
                fonts.set("BoF", font);
                res.set("Font", fonts);
                let [x, y, w, h] = look.clip;
                let _ = writeln!(
                    content,
                    "q {} {} {} {} re W n BT /BoF {} Tf",
                    n(x),
                    n(y),
                    n(w),
                    n(h),
                    n(look.size)
                );
                for r in &look.runs {
                    let bytes = if named {
                        r.text.as_bytes().to_vec()
                    } else {
                        self.embed_text(face, &r.text)?.1
                    };
                    let hex: String = hex(&bytes);
                    let ink = if r.light {
                        "1 g ".to_owned()
                    } else {
                        rgb(look.ink, "rg")
                    };
                    let _ = writeln!(content, "{ink}1 0 0 1 {} {} Tm <{hex}> Tj", n(r.x), n(r.y));
                }
                content.push_str("ET Q\n");
            }
            if matches!(t.kind, FieldKind::Text | FieldKind::Combo | FieldKind::List) {
                content.push_str("EMC\n");
            }
            let id = self.look_form15(&look, content, res);
            ap.set("N", Object::Reference(id));
        }
        self.touch(widget);
        if let Ok(d) = self.doc.get_dictionary_mut(widget) {
            d.set("AP", ap);
        }
        Ok(())
    }

    fn look_form15(&mut self, look: &Look, content: String, res: Dictionary) -> ObjectId {
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"XObject".to_vec()));
        d.set("Subtype", Object::Name(b"Form".to_vec()));
        d.set("BBox", nums(&[0.0, 0.0, look.w, look.h]));
        if look.matrix != crate::interp::IDENTITY {
            d.set("Matrix", nums(&look.matrix));
        }
        d.set("Resources", res);
        self.add(Object::Stream(Stream::new(d, content.into_bytes())))
    }

    /// Whether flattening must make this widget's appearance first: it has none, or the form
    /// asks for new ones.
    pub(crate) fn lacks_appearance15(&self, widget: ObjectId) -> bool {
        let Ok(d) = self.doc.get_dictionary(widget) else {
            return false;
        };
        let stored = get(&self.doc, d, b"AP")
            .and_then(|o| o.as_dict().ok())
            .is_some_and(|a| a.has(b"N"));
        traits(&self.doc, d).is_some_and(|t| {
            t.kind != FieldKind::Signature
                && (!stored || (need_appearances(&self.doc) && !t.keeps_stored()))
        })
    }

    fn traits_of(&self, f: &FormField) -> Option<Traits> {
        traits(&self.doc, self.doc.get_dictionary(f.widget).ok()?)
    }

    /// Text size of a field in points, automatic sizes worked out.
    #[must_use]
    pub fn field_text_size(&self, f: &FormField) -> f32 {
        self.traits_of(f).map_or(12.0, |t| {
            let face = bundled(face_of(&t.font));
            t.text_size(&|s| text_width(face.as_ref(), s))
        })
    }

    /// Index of the list box option `y` points below the top of the field.
    #[must_use]
    pub fn field_row_at(&self, f: &FormField, y: f32) -> usize {
        self.traits_of(f).map_or(0, |t| t.row_at(y))
    }
}
