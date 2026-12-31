//! What is on a page: line pieces of text with their styles, ruling lines, filled boxes and
//! pictures, all in page points (origin top-left, y down).
use crate::fonts::family;
use crate::{Pic, Style};
use bo_pdfread::{LinkTarget, Page, PdfDocument, RenderExtra, RenderOptions, TextChar};
use bo_render::{Command, Paint, PathSeg, Rgba};
use std::sync::Arc;

/// Left, top, right, bottom.
pub(crate) type Rect = [f32; 4];

/// The box around two boxes.
pub(crate) fn join(a: Rect, b: Rect) -> Rect {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// Whether the middle of `b` is inside `a`.
pub(crate) fn holds(a: Rect, b: Rect) -> bool {
    let (x, y) = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
    x > a[0] && x < a[2] && y > a[1] && y < a[3]
}

/// Whether the boxes are closer than `d`.
pub(crate) fn near(a: Rect, b: Rect, d: f32) -> bool {
    a[0] - d < b[2] && b[0] - d < a[2] && a[1] - d < b[3] && b[1] - d < a[3]
}

/// A shown character.
#[derive(Debug, Clone)]
pub(crate) struct Ch {
    pub text: String,
    pub rect: Rect,
    pub style: Arc<Style>,
}

/// Characters next to each other on one baseline: a line, or a part of one before a wide gap.
#[derive(Debug, Clone)]
pub(crate) struct Seg {
    pub rect: Rect,
    /// Baseline.
    pub base: f32,
    /// Size of most of its characters.
    pub size: f32,
    pub chars: Vec<Ch>,
}

impl Seg {
    pub(crate) fn text(&self) -> String {
        self.chars.iter().map(|c| c.text.as_str()).collect()
    }

    /// Append another piece of the same line with `gap` between them.
    pub(crate) fn append(&mut self, mut other: Seg, gap: &str) {
        let ends = self
            .chars
            .last()
            .is_some_and(|c| c.text.ends_with([' ', '\t']));
        if !gap.is_empty() && (gap != " " || !ends) {
            if gap == "\t" {
                while self.chars.last().is_some_and(|c| c.text == " ") {
                    self.chars.pop();
                }
            }
            if let Some(l) = self.chars.last().cloned() {
                self.chars.push(Ch {
                    text: gap.into(),
                    rect: [l.rect[2], l.rect[1], other.rect[0], l.rect[3]],
                    style: Arc::new(Style {
                        underline: false,
                        ..Style::clone(&l.style)
                    }),
                });
            }
        }
        if other.size > self.size {
            self.base = other.base;
            self.size = other.size;
        }
        self.rect = join(self.rect, other.rect);
        self.chars.append(&mut other.chars);
    }
}

/// A straight ruling line: horizontal at `at` from `from` to `to`, or vertical.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ruling {
    pub at: f32,
    pub from: f32,
    pub to: f32,
    pub width: f32,
    pub color: [u8; 3],
}

impl Ruling {
    /// Length.
    pub(crate) fn len(&self) -> f32 {
        self.to - self.from
    }
}

/// The content of one page.
#[derive(Debug, Default)]
pub(crate) struct Raw {
    pub size: (f32, f32),
    pub segs: Vec<Seg>,
    /// Text that does not run from left to right: its box, text, style and whether it reads up.
    pub turned: Vec<(Rect, String, Style, bool)>,
    pub h: Vec<Ruling>,
    pub v: Vec<Ruling>,
    /// Filled boxes with their colour, in painting order.
    pub fills: Vec<(Rect, [u8; 3])>,
    /// Boxes of other drawings (curves, slanted lines, gradients).
    pub art: Vec<Rect>,
    pub pics: Vec<Pic>,
    /// Most of its text lies unpainted behind a picture of the page: a recognised scan.
    pub scan: bool,
}

/// Largest gap between two characters of one piece, in ems.
const GAP: f32 = 1.2;

/// Characters of symbol fonts (private use area) as ordinary ones.
fn plain(text: &str) -> String {
    text.chars()
        .filter_map(|c| {
            Some(match c {
                '\u{f0b7}' | '\u{f06c}' | '\u{f09f}' => '•',
                '\u{f0a7}' | '\u{f06e}' => '▪',
                '\u{f0d8}' => '➢',
                '\u{f0fc}' => '✓',
                '\u{f06f}' | '\u{f0a8}' => '☐',
                '\u{f0fe}' => '☒',
                '\u{f02d}' => '-',
                '\u{a0}' | '\u{2002}'..='\u{200a}' | '\t' | '\r' | '\n' => ' ',
                '\u{f020}'..='\u{f07e}' => char::from_u32(c as u32 - 0xf000)?,
                c if c.is_control() || c == '\u{ad}' || c == '\u{fffd}' => return None,
                c => c,
            })
        })
        .collect()
}

fn style_of(c: &TextChar, links: &[(Rect, String)]) -> Style {
    let mid = [c.rect[0], c.rect[1], c.rect[2], c.rect[3]];
    let link = links
        .iter()
        .find(|(r, _)| holds(*r, mid))
        .map(|(_, u)| u.clone());
    let mut s = Style {
        size: (c.size * 2.0).round() / 2.0,
        link,
        ..Style::default()
    };
    if let Some(l) = &c.look {
        s.family = if l.hidden {
            "Times New Roman".into()
        } else {
            family(&l.family)
        };
        s.bold = l.bold;
        s.italic = l.italic;
        s.color = if l.hidden { [0; 3] } else { l.color };
    }
    s
}

/// Pieces of lines from the characters in content order; `v` are the vertical rulings, which
/// always separate.
fn pieces(chars: &[TextChar], links: &[(Rect, String)], v: &[Ruling]) -> Vec<Seg> {
    let split = |a: f32, b: f32, y: f32| {
        v.iter()
            .any(|r| r.at > a - 1.5 && r.at < b + 1.5 && r.from < y && r.to > y)
    };
    let mut spans: Vec<Seg> = Vec::new();
    for c in chars {
        let text = plain(&c.text);
        if text.is_empty() || c.size < 0.5 {
            continue;
        }
        let em = c.size;
        let y = c.origin[1];
        // Characters shown together share their style.
        let st = style_of(c, links);
        let style = match spans.last().and_then(|s| s.chars.last()) {
            Some(l) if *l.style == st => l.style.clone(),
            _ => Arc::new(st),
        };
        let ch = Ch {
            text,
            rect: c.rect,
            style,
        };
        let mid = y - 0.3 * em;
        if let Some(s) = spans.last_mut() {
            let gap = c.rect[0] - s.rect[2];
            let same = (s.base - y).abs() < 0.05 * em && (s.size - em).abs() < 0.12 * em;
            // The same character painted twice a little apart is bold.
            let twice = s.chars.last_mut().filter(|l| {
                l.text == ch.text && ch.text != " " && (l.rect[0] - c.rect[0]).abs() < 0.12 * em
            });
            if let (true, Some(l)) = (same, twice) {
                Arc::make_mut(&mut l.style).bold = true;
                continue;
            }
            if same && gap > -0.6 * em && gap < GAP * em && !split(s.rect[2], c.rect[0], mid) {
                if gap > 0.18 * em
                    && ch.text != " "
                    && s.chars.last().is_some_and(|l| l.text != " ")
                {
                    let l = s.chars.last().map(|l| l.style.clone()).unwrap_or_default();
                    s.chars.push(Ch {
                        text: " ".into(),
                        rect: [s.rect[2], c.rect[1], c.rect[0], c.rect[3]],
                        style: l,
                    });
                }
                s.rect = join(s.rect, c.rect);
                s.chars.push(ch);
                continue;
            }
        }
        spans.push(Seg {
            rect: c.rect,
            base: y,
            size: em,
            chars: vec![ch],
        });
    }
    for s in &mut spans {
        trim(s);
    }
    spans.retain(|s| !s.chars.is_empty());
    // Pieces of one line: same baseline, or a smaller raised or lowered one beside it.
    spans.sort_by(|a, b| {
        b.size
            .total_cmp(&a.size)
            .then(a.rect[0].total_cmp(&b.rect[0]))
    });
    let mut out: Vec<Seg> = Vec::new();
    for mut s in spans {
        // An index in the middle of a line stands where it belongs.
        if let Some(o) = out.iter_mut().find(|o| {
            s.size < 0.85 * o.size
                && s.base > o.base - 0.75 * o.size
                && s.base < o.base + 0.35 * o.size
                && s.rect[0] > o.rect[0]
                && s.rect[2] < o.rect[2]
        }) {
            if put_in(o, &mut s) {
                continue;
            }
        }
        let away = |o: &Seg| (s.rect[0] - o.rect[2]).max(o.rect[0] - s.rect[2]);
        let fits = |o: &Seg| {
            let gap = away(o);
            let level = (o.base - s.base).abs() < 0.12 * o.size;
            let small = s.size < 0.85 * o.size;
            let beside = small
                && s.base > o.base - 0.75 * o.size
                && s.base < o.base + 0.35 * o.size
                && gap < 0.45 * o.size;
            (level && gap < GAP * o.size || beside)
                && gap > -0.5 * o.size
                && !split(
                    s.rect[2].min(o.rect[2]),
                    s.rect[0].max(o.rect[0]),
                    o.base - 0.3 * o.size,
                )
        };
        // The nearest of them.
        let at = (0..out.len())
            .filter(|&k| fits(&out[k]))
            .min_by(|a, b| away(&out[*a]).total_cmp(&away(&out[*b])));
        let Some(k) = at else {
            out.push(s);
            continue;
        };
        raise(&mut s, &out[k]);
        glue(&mut out, k, s);
    }
    // A piece between two others joined them only on one side.
    let mut k = 0;
    while k < out.len() {
        let o = &out[k];
        let next = (0..out.len()).find(|&j| {
            let s = &out[j];
            let gap = s.rect[0] - o.rect[2];
            j != k
                && (o.base - s.base).abs() < 0.12 * o.size.max(s.size)
                && gap > -0.5 * o.size
                && gap < GAP * o.size.min(s.size)
                && !split(o.rect[2], s.rect[0], o.base - 0.3 * o.size)
        });
        if let Some(j) = next {
            let s = out.remove(j);
            let k2 = if j < k { k - 1 } else { k };
            glue(&mut out, k2, s);
            k = k2;
        } else {
            k += 1;
        }
    }
    out.sort_by(|a, b| {
        a.base
            .total_cmp(&b.base)
            .then(a.rect[0].total_cmp(&b.rect[0]))
    });
    out
}

/// Characters that stand higher or lower than line `o` are an index of it.
fn raise(s: &mut Seg, o: &Seg) {
    if s.size < 0.85 * o.size && (o.base - s.base).abs() > 0.1 * o.size {
        let up = if s.base < o.base { 1 } else { -1 };
        let size = (o.size * 2.0).round() / 2.0;
        for c in &mut s.chars {
            let st = Arc::make_mut(&mut c.style);
            st.script = up;
            st.size = size;
        }
    }
}

/// Put `s` between two characters of `o` where there is room for it; false when there is none.
fn put_in(o: &mut Seg, s: &mut Seg) -> bool {
    let tol = 0.12 * o.size;
    let shown = |c: &Ch| !c.text.trim().is_empty();
    let middle = f32::midpoint(s.rect[0], s.rect[2]);
    let Some(b) = o.chars.iter().position(|c| shown(c) && c.rect[0] > middle) else {
        return false;
    };
    let Some(a) = o.chars[..b].iter().rposition(shown) else {
        return false;
    };
    let (left, right) = (o.chars[a].rect[2], o.chars[b].rect[0]);
    if left > s.rect[0] + tol || right < s.rect[2] - tol {
        return false;
    }
    raise(s, o);
    let space = |from: f32, to: f32| {
        (to - from > 0.18 * o.size).then(|| Ch {
            text: " ".into(),
            rect: [from, o.chars[a].rect[1], to, o.chars[a].rect[3]],
            style: o.chars[a].style.clone(),
        })
    };
    let mut new: Vec<Ch> = space(left, s.rect[0]).into_iter().collect();
    let after = space(s.rect[2], right);
    new.append(&mut s.chars);
    new.extend(after);
    o.chars.splice(a + 1..b, new);
    true
}

/// Put `s` before or after piece `k` with a space where there is a gap.
fn glue(out: &mut [Seg], k: usize, mut s: Seg) {
    let o = &mut out[k];
    if s.rect[0] < o.rect[0] {
        std::mem::swap(o, &mut s);
    }
    let gap = s.rect[0] - o.rect[2];
    let size = o.size.max(s.size);
    o.append(s, if gap > 0.18 * size { " " } else { "" });
}

fn trim(s: &mut Seg) {
    while s.chars.last().is_some_and(|c| c.text.trim().is_empty()) {
        s.chars.pop();
    }
    let lead = s
        .chars
        .iter()
        .take_while(|c| c.text.trim().is_empty())
        .count();
    s.chars.drain(..lead);
    if let Some(f) = s.chars.first() {
        s.rect = s.chars.iter().fold(f.rect, |r, c| join(r, c.rect));
    }
}

fn mul(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    // `a` first, then `b`.
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn at(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn mapped(m: [f32; 6], x: f32, y: f32, w: f32, h: f32) -> Rect {
    let p = [
        at(m, x, y),
        at(m, x + w, y),
        at(m, x, y + h),
        at(m, x + w, y + h),
    ];
    p.iter().fold([p[0].0, p[0].1, p[0].0, p[0].1], |r, q| {
        join(r, [q.0, q.1, q.0, q.1])
    })
}

fn clipped(r: Rect, c: Rect) -> Option<Rect> {
    let o = [
        r[0].max(c[0]),
        r[1].max(c[1]),
        r[2].min(c[2]),
        r[3].min(c[3]),
    ];
    (o[2] >= o[0] && o[3] >= o[1]).then_some(o)
}

/// Subpaths as point lists; `None` in place of one with curves.
fn subpaths(segs: &[PathSeg], m: [f32; 6]) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut out: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    for s in segs {
        match *s {
            PathSeg::M(x, y) => out.push((vec![at(m, x, y)], true)),
            PathSeg::L(x, y) => {
                if let Some(l) = out.last_mut() {
                    l.0.push(at(m, x, y));
                }
            }
            PathSeg::Q(a, b, x, y) => {
                if let Some(l) = out.last_mut() {
                    l.0.extend([at(m, a, b), at(m, x, y)]);
                    l.1 = false;
                }
            }
            PathSeg::C(a, b, c, d, x, y) => {
                if let Some(l) = out.last_mut() {
                    l.0.extend([at(m, a, b), at(m, c, d), at(m, x, y)]);
                    l.1 = false;
                }
            }
            PathSeg::Z => {
                if let Some(l) = out.last_mut() {
                    if let Some(f) = l.0.first().copied() {
                        l.0.push(f);
                    }
                }
            }
        }
    }
    out.retain(|p| p.0.len() > 1);
    out
}

fn bounds(p: &[(f32, f32)]) -> Rect {
    p.iter().fold([p[0].0, p[0].1, p[0].0, p[0].1], |r, q| {
        join(r, [q.0, q.1, q.0, q.1])
    })
}

/// Whether the points go around their bounding box.
fn is_box(p: &[(f32, f32)]) -> bool {
    p.len() >= 4
        && p.len() <= 6
        && p.windows(2)
            .all(|w| (w[0].0 - w[1].0).abs() < 0.05 || (w[0].1 - w[1].1).abs() < 0.05)
}

/// Thickest filled box taken for a line.
const THIN: f32 = 2.6;

struct Walk<'a> {
    raw: Raw,
    page: &'a Page,
    clip: Rect,
}

impl Walk<'_> {
    fn filled(&mut self, r: Rect, c: Rgba) {
        if c.3 < 8 {
            return;
        }
        let Some(r) = clipped(r, self.clip) else {
            return;
        };
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        // Paint it over white: a see-through grey is a lighter grey.
        let over =
            |v: u8| (f32::from(v) * f32::from(c.3) / 255.0 + 255.0 - f32::from(c.3)).round() as u8;
        let color = [over(c.0), over(c.1), over(c.2)];
        if h <= THIN && w > 2.0 * h.max(1.0) || h < 6.5 && w > 20.0 * h {
            self.raw.h.push(Ruling {
                at: f32::midpoint(r[1], r[3]),
                from: r[0],
                to: r[2],
                width: h,
                color,
            });
        } else if w <= THIN && h > 2.0 * w.max(1.0) {
            self.raw.v.push(Ruling {
                at: f32::midpoint(r[0], r[2]),
                from: r[1],
                to: r[3],
                width: w,
                color,
            });
        } else if w > 0.0 && h > 0.0 {
            self.raw.fills.push((r, color));
        }
    }

    fn stroked(&mut self, a: (f32, f32), b: (f32, f32), width: f32, c: Rgba) {
        if c.3 < 8 {
            return;
        }
        let r = bounds(&[a, b]);
        let Some(q) = clipped(r, self.clip) else {
            return;
        };
        let color = [c.0, c.1, c.2];
        if (a.1 - b.1).abs() < 0.3 {
            if q[2] - q[0] > 0.5 {
                self.raw.h.push(Ruling {
                    at: q[1],
                    from: q[0],
                    to: q[2],
                    width,
                    color,
                });
            }
        } else if (a.0 - b.0).abs() < 0.3 {
            if q[3] - q[1] > 0.5 {
                self.raw.v.push(Ruling {
                    at: q[0],
                    from: q[1],
                    to: q[3],
                    width,
                    color,
                });
            }
        } else {
            self.raw.art.push(q);
        }
    }

    fn path(
        &mut self,
        segs: &[PathSeg],
        m: [f32; 6],
        fill: Option<&Paint>,
        line: Option<(f32, Rgba)>,
    ) {
        for (p, straight) in subpaths(segs, m) {
            let b = bounds(&p);
            match fill {
                Some(Paint::Solid { color: c }) if straight && is_box(&p) => self.filled(b, *c),
                Some(Paint::Solid { color: c }) if c.3 < 8 => {}
                Some(_) => self.raw.art.extend(clipped(b, self.clip)),
                None => {}
            }
            if let Some((w, c)) = line {
                if straight {
                    for q in p.windows(2) {
                        self.stroked(q[0], q[1], w, c);
                    }
                } else if c.3 >= 8 {
                    self.raw.art.extend(clipped(b, self.clip));
                }
            }
        }
    }

    fn run(&mut self) {
        let id = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut m = id;
        let mut ms = Vec::new();
        let mut clips = Vec::new();
        for c in &self.page.list.commands {
            match c {
                Command::PushTransform { m: t } => {
                    ms.push(m);
                    m = mul(*t, m);
                }
                Command::PopTransform => m = ms.pop().unwrap_or(id),
                Command::PushClip { x, y, w, h } => {
                    clips.push(self.clip);
                    let r = mapped(m, *x, *y, *w, *h);
                    self.clip = clipped(self.clip, r).unwrap_or([0.0, 0.0, -1.0, -1.0]);
                }
                Command::PushClipPath { segs } => {
                    clips.push(self.clip);
                    let r = subpaths(segs, m)
                        .iter()
                        .map(|p| bounds(&p.0))
                        .reduce(join)
                        .and_then(|r| clipped(self.clip, r));
                    self.clip = r.unwrap_or([0.0, 0.0, -1.0, -1.0]);
                }
                Command::PopClip => self.clip = clips.pop().unwrap_or(self.clip),
                Command::FillRect { x, y, w, h, color } => {
                    self.filled(mapped(m, *x, *y, *w, *h), *color);
                }
                Command::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    width,
                    color,
                    ..
                } => self.stroked(at(m, *x1, *y1), at(m, *x2, *y2), *width, *color),
                Command::Path { segs, fill, stroke } => {
                    let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
                    let line = stroke.as_ref().map(|s| (s.width * k, s.color));
                    self.path(segs, m, fill.as_ref(), line);
                }
                Command::Image {
                    x,
                    y,
                    w,
                    h,
                    image,
                    crop,
                    rotation,
                } => {
                    let r = mapped(m, *x, *y, *w, *h);
                    let turned =
                        *rotation != 0.0 || m[0] <= 0.0 || m[3] <= 0.0 || m[1].abs() > 0.01;
                    let Some(q) = clipped(r, self.clip) else {
                        continue;
                    };
                    let cut = (q[2] - q[0]) * (q[3] - q[1]) < 0.98 * (r[2] - r[0]) * (r[3] - r[1]);
                    let id = (!turned && !cut && crop.is_none()).then(|| image.clone());
                    if q[2] - q[0] > 2.0 && q[3] - q[1] > 2.0 {
                        self.raw.pics.push(Pic {
                            rect: q,
                            image: id,
                            ..Pic::default()
                        });
                    }
                }
                Command::BlurPath { segs, .. } => {
                    for (p, _) in subpaths(segs, m) {
                        self.raw.art.extend(clipped(bounds(&p), self.clip));
                    }
                }
                _ => {}
            }
        }
    }
}

/// Join lines that touch and lie on each other.
fn merged(mut l: Vec<Ruling>) -> Vec<Ruling> {
    l.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
    let mut out: Vec<Ruling> = Vec::new();
    for r in l {
        let near =
            out.iter_mut().rev().take(48).find(|o| {
                (o.at - r.at).abs() < 1.2 && r.from <= o.to + 1.6 && r.to >= o.from - 1.6
            });
        if let Some(o) = near {
            o.from = o.from.min(r.from);
            o.to = o.to.max(r.to);
            o.width = o.width.max(r.width);
        } else {
            out.push(r);
        }
    }
    out
}

/// Widest page read (points): the content outside is not converted.
fn inside(r: Rect, size: (f32, f32)) -> bool {
    r[2] > 0.0 && r[3] > 0.0 && r[0] < size.0 && r[1] < size.1
}

/// How pages are drawn.
fn extra(no_text: bool) -> RenderExtra {
    RenderExtra {
        picture_scale: 300.0 / 72.0,
        no_text,
        ..RenderExtra::default()
    }
}

const OPTIONS: RenderOptions = RenderOptions {
    text_as_paths: false,
    annotations: false,
    min_line: 0.1,
};

/// Page `index` with its text drawn.
pub(crate) fn drawn(doc: &mut PdfDocument, index: usize) -> Result<Page, String> {
    doc.render_extra(index, OPTIONS, extra(false))
}

/// Recognised text lies unpainted over a scan, on lines that may slant and stretched to the
/// width of the words: level it and give it the size letters of that width have.
fn recognised(l: &mut [TextChar], fonts: &bo_text::FontManager) {
    let hidden = |c: &TextChar| c.look.as_ref().is_some_and(|l| l.hidden);
    let mut slants: Vec<f32> = l
        .iter()
        .filter(|c| hidden(c))
        .map(|c| c.dir[1] / c.dir[0])
        .collect();
    if slants.is_empty() {
        return;
    }
    slants.sort_by(f32::total_cmp);
    let slant = slants[slants.len() / 2];
    let face = (0..fonts.len() as u32).map(bo_text::FaceId).find(|id| {
        let i = fonts.info(*id);
        i.family.starts_with("Tinos") && !i.bold && !i.italic
    });
    let face = face.and_then(|id| fonts.face(id));
    let natural = |c: &TextChar| -> f32 {
        c.text
            .chars()
            .filter_map(|c| {
                let f = face.as_ref()?;
                let w = f.glyph_hor_advance(f.glyph_index(c)?)?;
                Some(f32::from(w) / f32::from(f.units_per_em()))
            })
            .sum()
    };
    for c in l.iter_mut().filter(|c| hidden(c)) {
        let dy = slant * c.origin[0];
        c.origin[1] -= dy;
        let run = c.dir[0].hypot(c.dir[1]).max(0.1);
        let high = c.size * c.size / run;
        c.rect[1] = c.origin[1] - 0.8 * high;
        c.rect[3] = c.origin[1] + 0.2 * high;
        c.size = high;
    }
    // Lines: characters that follow each other on one level.
    let mut from = 0;
    while from < l.len() {
        let mut to = from + 1;
        while to < l.len()
            && hidden(&l[to])
            && (l[to].origin[1] - l[from].origin[1]).abs() < 0.35 * l[from].size
            && l[to].rect[0] > l[to - 1].rect[0] - 1.0
            && l[to].rect[0] - l[to - 1].rect[2] < 1.5 * l[from].size
        {
            to += 1;
        }
        let line = &mut l[from..to];
        let letters = || line.iter().filter(|c| !c.text.trim().is_empty());
        let wide: f32 = letters().map(|c| c.rect[2] - c.rect[0]).sum();
        let want: f32 = letters().map(natural).sum();
        if hidden(&line[0]) && want > 0.0 {
            // Letters of one word have one width there: only the sum of a line tells the size.
            let size = (wide / want).clamp(0.4 * line[0].size, 1.2 * line[0].size);
            let base = line[0].origin[1];
            for c in line {
                c.size = size;
                c.origin[1] = base;
            }
        }
        from = to;
    }
    // Lines nearly as large as most of the text are that large.
    let mut sizes: Vec<f32> = l.iter().filter(|c| hidden(c)).map(|c| c.size).collect();
    sizes.sort_by(f32::total_cmp);
    let usual = (sizes[sizes.len() / 2] * 2.0).round() / 2.0;
    for c in l.iter_mut().filter(|c| hidden(c)) {
        if (c.size - usual).abs() < 0.15 * usual {
            c.size = usual;
        }
    }
}

/// Read page `index`; the page given comes without its text.
pub(crate) fn read(doc: &mut PdfDocument, index: usize) -> Result<(Raw, Page), String> {
    let size = doc.page_info(index).map(|p| (p.width, p.height));
    let size = size.ok_or("no such page")?;
    let page = doc.render_extra(index, OPTIONS, extra(true))?;
    let mut w = Walk {
        raw: Raw {
            size,
            ..Raw::default()
        },
        page: &page,
        clip: [0.0, 0.0, size.0, size.1],
    };
    w.run();
    let mut raw = w.raw;
    raw.h = merged(raw.h);
    raw.v = merged(raw.v);
    let links: Vec<(Rect, String)> = page
        .links
        .iter()
        .filter_map(|l| match &l.target {
            LinkTarget::Uri(u) => Some((l.rect, u.clone())),
            LinkTarget::Page { .. } => None,
        })
        .collect();
    let shown: Vec<TextChar> = page
        .chars
        .iter()
        .filter(|c| c.veil.is_none() && inside(c.rect, size))
        .cloned()
        .collect();
    let (mut level, turned): (Vec<_>, Vec<_>) = shown
        .into_iter()
        .partition(|c| c.dir[0] > 0.0 && c.dir[1].abs() < 0.03 * c.dir[0]);
    let at: Vec<Rect> = level.iter().map(|c| c.rect).collect();
    recognised(&mut level, doc.fonts());
    crate::weight::heavy(&mut level, &at, &raw.pics, &page);
    let hidden = level
        .iter()
        .filter(|c| c.look.as_ref().is_some_and(|l| l.hidden))
        .count();
    let covers = raw
        .pics
        .iter()
        .any(|p| area(p.rect) > 0.7 * size.0 * size.1);
    raw.scan = covers && hidden * 2 > level.len().max(1);
    raw.segs = pieces(&level, &links, &raw.v);
    turned_text(&mut raw, &turned, &links);
    underlines(&mut raw);
    Ok((raw, page))
}

/// Area of a box.
pub(crate) fn area(r: Rect) -> f32 {
    (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0)
}

/// Text that runs up or down the page, one entry per line.
fn turned_text(raw: &mut Raw, chars: &[TextChar], links: &[(Rect, String)]) {
    let mut last: Option<&TextChar> = None;
    for c in chars
        .iter()
        .filter(|c| c.dir[0].abs() < 0.03 * c.dir[1].abs())
    {
        let up = c.dir[1] < 0.0;
        let follows = last.is_some_and(|l| {
            (l.origin[0] - c.origin[0]).abs() < 0.2 * c.size
                && (l.origin[1] - c.origin[1]).abs() < 3.0 * c.size
        });
        last = Some(c);
        let t = plain(&c.text);
        match raw.turned.last_mut().filter(|t| follows && t.3 == up) {
            Some(l) => {
                l.0 = join(l.0, c.rect);
                l.1.push_str(&t);
            }
            None => raw.turned.push((c.rect, t, style_of(c, links), up)),
        }
    }
    raw.turned.retain(|t| !t.1.trim().is_empty());
}

/// Lines right under a text underline it, lines through it strike it out.
fn underlines(raw: &mut Raw) {
    let v = std::mem::take(&mut raw.v);
    raw.h.retain(|r| {
        // A side of a box is not an underline.
        let framed = v.iter().any(|s| {
            s.from < r.at + 2.0
                && s.to > r.at - 2.0
                && (s.at - r.from).abs().min((s.at - r.to).abs()) < 2.0
        });
        if framed || r.width > THIN {
            return true;
        }
        let mut used = false;
        for s in &mut raw.segs {
            let d = r.at - s.base;
            let under = d > -0.02 * s.size && d < 0.3 * s.size;
            let through = d < -0.18 * s.size && d > -0.42 * s.size;
            let shared = r.to.min(s.rect[2]) - r.from.max(s.rect[0]);
            if !(under || through) || shared < 0.6 * r.len() {
                continue;
            }
            for c in &mut s.chars {
                let x = f32::midpoint(c.rect[0], c.rect[2]);
                if x > r.from && x < r.to {
                    let st = Arc::make_mut(&mut c.style);
                    st.underline |= under;
                    st.strike |= through;
                    used = true;
                }
            }
        }
        !used
    });
    raw.v = v;
}

/// Small round or square drawings right before a line of text are the bullets of a list.
pub(crate) fn drawn_bullets(raw: &mut Raw) {
    let segs = &raw.segs;
    let beside = |r: &Rect| {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if !(1.4..9.0).contains(&w) || (w - h).abs() > 0.25 * w {
            return None;
        }
        let y = f32::midpoint(r[1], r[3]);
        segs.iter()
            .find(|s| {
                let gap = s.rect[0] - r[2];
                w < 0.75 * s.size
                    && gap > 0.0
                    && gap < 2.6 * s.size
                    && (s.base - 0.33 * s.size - y).abs() < 0.3 * s.size
            })
            .map(|s| (s.base, s.size, s.chars[0].style.clone()))
    };
    let mut new = Vec::new();
    let mut take = |r: &Rect, mark: char| {
        let Some((base, size, style)) = beside(r) else {
            return true;
        };
        let rect = [r[0], base - 0.8 * size, r[2], base + 0.2 * size];
        // Nested boxes of one mark (its line and its inside) are one.
        let known = new.iter().any(|s: &Seg| near(s.rect, rect, 0.0));
        if !known {
            let style = Arc::new(Style {
                bold: false,
                italic: false,
                underline: false,
                link: None,
                ..Style::clone(&style)
            });
            new.push(Seg {
                rect,
                base,
                size,
                chars: vec![Ch {
                    text: mark.to_string(),
                    rect,
                    style,
                }],
            });
        }
        false
    };
    raw.art.retain(|r| take(r, '•'));
    raw.fills.retain(|f| take(&f.0, '▪'));
    raw.segs.extend(new);
}
