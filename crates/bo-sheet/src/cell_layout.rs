//! Pure layout helpers for cell text, shared by the grid renderer
//! ([`crate::render`], which also feeds PNG / PDF output):
//!
//! * `_x` padding and `*x` repeat fill of number format codes (ECMA-376 Part 1,
//!   §18.8.31): a `_x` gap is as wide as `x`; the `*x` character repeats to fill
//!   the cell width that the rest of the text leaves free;
//! * `shrinkToFit` (§18.8.1 alignment): the font is scaled down so the text fits
//!   the cell width;
//! * `textRotation` (§18.8.1: 1–90 degrees
//!   counter-clockwise, 91–180 meaning 1–90 degrees clockwise, 255 vertical
//!   stacked text): the bounding box and placement of a rotated line.
//!
//! Widths come from a caller-supplied `measure` function so the arithmetic can
//! be tested without fonts.

use crate::geometry::Rect;
use crate::numfmt::Formatted;
use std::ops::Range;

/// A run of text placed at `x` (points from the start of the line).
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    /// Text of the run.
    pub text: String,
    /// Horizontal offset from the line start.
    pub x: f64,
}

/// Text run, `_x` gap or `*x` fill position of a line.
enum Piece {
    Run(String),
    Gap(char),
    Fill,
}

/// A single formatted line with `_x` gaps and `*x` fill resolved.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LineLayout {
    /// Runs to draw, in order.
    pub segments: Vec<Segment>,
    /// Total advance width of the line.
    pub width: f64,
    /// The whole line as text (gaps as spaces, fill repeated) — for wrapping / hit tests.
    pub text: String,
}

/// Lay out one line of formatted text for a cell `avail` points wide.
///
/// `_x` placeholders (see [`Formatted::skips`]) become gaps exactly as wide as
/// `x`; the `*x` fill character is repeated as many whole times as fit in the
/// width left over by the rest of the line (none when the line is already too wide).
pub fn layout_line(
    fmt: &Formatted,
    avail: f64,
    measure: &mut dyn FnMut(&str) -> f64,
) -> LineLayout {
    let text = fmt.text.as_str();
    // Marker offsets, in order: (offset, Some(gap char)) for skips, (offset, None) for the fill.
    let mut marks: Vec<(usize, Option<char>)> = fmt
        .skips
        .iter()
        .filter(|(p, _)| *p < text.len() && text.is_char_boundary(*p))
        .map(|(p, c)| (*p, Some(*c)))
        .collect();
    if let Some((p, _)) = fmt
        .fill
        .filter(|(p, _)| *p <= text.len() && text.is_char_boundary(*p))
    {
        marks.push((p, None));
    }
    marks.sort_by_key(|(p, c)| (*p, c.is_some()));

    let mut pieces = Vec::new();
    let mut start = 0;
    for (p, gap) in marks {
        if p < start {
            continue;
        }
        if p > start {
            pieces.push(Piece::Run(text[start..p].to_owned()));
        }
        if let Some(c) = gap {
            pieces.push(Piece::Gap(c));
            // Skip the placeholder space (one byte).
            start = p + 1;
        } else {
            pieces.push(Piece::Fill);
            start = p;
        }
    }
    if start < text.len() {
        pieces.push(Piece::Run(text[start..].to_owned()));
    }

    let widths: Vec<f64> = pieces
        .iter()
        .map(|pc| match pc {
            Piece::Run(s) => measure(s),
            Piece::Gap(c) => measure(&c.to_string()),
            Piece::Fill => 0.0,
        })
        .collect();
    let base: f64 = widths.iter().sum();
    let fill_run = fmt.fill.map(|(_, c)| {
        let one = c.to_string();
        let cw = measure(&one).max(0.1);
        let n = ((avail - base) / cw).floor().max(0.0) as usize;
        (one.repeat(n.min(1000)), cw * n.min(1000) as f64)
    });

    let mut out = LineLayout::default();
    let mut x = 0.0;
    for (pc, w) in pieces.iter().zip(widths) {
        match pc {
            Piece::Run(s) => {
                out.segments.push(Segment { text: s.clone(), x });
                out.text.push_str(s);
                x += w;
            }
            Piece::Gap(_) => {
                out.text.push(' ');
                x += w;
            }
            Piece::Fill => {
                if let Some((s, fw)) = &fill_run {
                    if !s.is_empty() {
                        out.segments.push(Segment { text: s.clone(), x });
                        out.text.push_str(s);
                        x += fw;
                    }
                }
            }
        }
    }
    out.width = x;
    out
}

/// Smallest font scale `shrinkToFit` applies (keeps the text legible).
pub const MIN_SHRINK: f64 = 0.1;

/// Font scale factor for `shrinkToFit` (§18.8.1): text `width` points wide
/// shrinks proportionally to fit `avail`; text that already fits is unchanged.
pub fn shrink_scale(width: f64, avail: f64) -> f64 {
    if width <= avail || width <= 0.0 {
        1.0
    } else {
        (avail / width).clamp(MIN_SHRINK, 1.0)
    }
}

/// Rotation in degrees counter-clockwise for a `textRotation` value (§18.8.1):
/// 1–90 → +1…+90, 91–180 → −1…−90; 0 and 255 (stacked) are not rotations.
pub fn rotation_degrees(text_rotation: u32) -> Option<f64> {
    match text_rotation {
        1..=90 => Some(f64::from(text_rotation)),
        91..=180 => Some(-f64::from(text_rotation - 90)),
        _ => None,
    }
}

/// `textRotation` as a right-to-left sheet draws it: the direction of the sheet mirrors a slanted
/// line, so 45 falls and 135 rises there; upright and stacked text stays as it is. The reference
/// application stores its angle of +45 degrees as 135 in such a sheet (measured black-box).
#[must_use]
pub fn mirrored_rotation(rotation: u32) -> u32 {
    match rotation {
        1..=89 => rotation + 90,
        91..=179 => rotation - 90,
        _ => rotation,
    }
}

/// `text` broken at spaces, and inside words wider than a line, into lines no wider than
/// `avail`; line breaks stay.
pub fn wrap_lines(text: &str, avail: f64, measure: &mut dyn FnMut(&str) -> f64) -> Vec<String> {
    wrap_ranges(text, avail, &mut |r| measure(&text[r]))
        .into_iter()
        .map(|r| text[r].to_owned())
        .collect()
}

/// [`wrap_lines`] as the parts of `text` the lines are, for text in several fonts.
pub fn wrap_ranges(
    text: &str,
    avail: f64,
    measure: &mut dyn FnMut(Range<usize>) -> f64,
) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut at = 0;
    for para in text.split('\n') {
        let mut cur = at..at;
        for word in para.split(' ') {
            let end = at + word.len();
            if cur.is_empty() {
                cur = at..end;
                cut_word(text, &mut cur, avail, measure, &mut lines);
            } else if measure(cur.start..end) > avail {
                lines.push(cur);
                cur = at..end;
                cut_word(text, &mut cur, avail, measure, &mut lines);
            } else {
                cur.end = end;
            }
            at = end + 1;
        }
        lines.push(cur);
    }
    lines
}

/// Cuts lines off the front of `word` until the rest fits into `avail`, at least a character each.
fn cut_word(
    text: &str,
    word: &mut Range<usize>,
    avail: f64,
    measure: &mut dyn FnMut(Range<usize>) -> f64,
    lines: &mut Vec<Range<usize>>,
) {
    if text[word.clone()].chars().nth(1).is_none() || measure(word.clone()) <= avail {
        return;
    }
    let from = word.start;
    let mut width = 0.0;
    for (at, c) in text[word.clone()].char_indices() {
        let at = from + at;
        let w = measure(at..at + c.len_utf8());
        if at > word.start && w > 0.0 && width + w > avail {
            lines.push(word.start..at);
            word.start = at;
            width = 0.0;
        }
        width += w;
    }
}

/// Size (width, height) of the axis-aligned box around a `w`×`h` line rotated by `deg`.
pub fn rotated_extent(w: f64, h: f64, deg: f64) -> (f64, f64) {
    let (sin, cos) = deg.to_radians().sin_cos();
    (
        (w * cos).abs() + (h * sin).abs(),
        (w * sin).abs() + (h * cos).abs(),
    )
}

/// Placement of a box inside a cell along one axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// Left / top.
    Start,
    /// Centred.
    Center,
    /// Right / bottom.
    End,
}

/// Geometry of a rotated single line in a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotatedLine {
    /// The rotation origin: the centre of the box, or the start of the line
    /// ([`RotatedLine::slanted`]).
    pub cx: f64,
    /// See `cx`.
    pub cy: f64,
    /// Width of the axis-aligned bounding box.
    pub bw: f64,
    /// Height of the axis-aligned bounding box.
    pub bh: f64,
    /// Baseline start in the rotated frame (x = −w/2, y = ascent − (ascent + descent)/2).
    pub local_x: f64,
    /// Baseline in the rotated frame.
    pub local_y: f64,
    /// sin of the angle.
    pub sin: f64,
    /// cos of the angle.
    pub cos: f64,
}

impl RotatedLine {
    /// Place a line `w` wide with font `ascent` / `descent` rotated `deg` degrees
    /// counter-clockwise in `rect`, aligned by `h` / `v` with `pad` (horizontal
    /// padding; half of it vertically) and `indent` from the left edge.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        rect: Rect,
        w: f64,
        ascent: f64,
        descent: f64,
        deg: f64,
        h: Place,
        v: Place,
        pad: f64,
        indent: f64,
    ) -> RotatedLine {
        let lh = ascent + descent;
        let (bw, bh) = rotated_extent(w, lh, deg);
        let cx = match h {
            Place::Start => rect.x + pad + indent + bw / 2.0,
            Place::End => rect.x + rect.w - pad - bw / 2.0,
            Place::Center => rect.x + rect.w / 2.0,
        };
        let cy = match v {
            Place::Start => rect.y + pad / 2.0 + bh / 2.0,
            Place::Center => rect.y + rect.h / 2.0,
            Place::End => rect.y + rect.h - pad / 2.0 - bh / 2.0,
        };
        let (sin, cos) = deg.to_radians().sin_cos();
        RotatedLine {
            cx,
            cy,
            bw,
            bh,
            local_x: -w / 2.0,
            local_y: ascent - lh / 2.0,
            sin,
            cos,
        }
    }

    /// A line between straight up and straight down (`deg` neither 0 nor 90) where the reference
    /// has it on paper: its box starts 1.5 pt before the text and ends 1.5 pt after it, reaches
    /// 2.3 pt above the ascent and 1.2 pt less than the descent below, and stands on the edges of
    /// the cell. In a cell whose sides lean with the text (`leaning`) the line keeps its distance
    /// from them instead. Measured black-box at 15 to 75 degrees both ways, in the nine
    /// alignments.
    #[allow(clippy::too_many_arguments)]
    pub fn slanted(
        rect: Rect,
        w: f64,
        ascent: f64,
        descent: f64,
        deg: f64,
        h: Place,
        v: Place,
        indent: f64,
        leaning: bool,
    ) -> RotatedLine {
        const END: f64 = 1.5;
        const OVER: f64 = 2.3;
        const UNDER: f64 = 1.2;
        const SIDE: f64 = 0.5;
        let (sin, cos) = deg.to_radians().sin_cos();
        let up = sin.abs();
        let (over, under) = (ascent + OVER, (descent - UNDER).max(0.0));
        let (bw, bh) = rotated_extent(w + 2.0 * END, over + under, deg);
        // The lower end of the line, from the bottom of the cell.
        let low = END * up + under * cos;
        let low = match v {
            Place::End => low,
            Place::Center => (rect.h - bh) / 2.0 + low,
            Place::Start => rect.h - bh + low,
        };
        // As for rising text, whose lower end is the left one; falling text is its mirror image.
        let rising = sin > 0.0;
        let h = match (h, rising) {
            (Place::Start, false) => Place::End,
            (Place::End, false) => Place::Start,
            (h, _) => h,
        };
        let side = if leaning {
            let lean = low * cos / up;
            let near = (ascent + 2.67) / up;
            let far = rect.w - (descent + 0.86) / up;
            lean + match h {
                Place::Start => near,
                Place::Center => f64::midpoint(near, far),
                Place::End => far,
            }
        } else {
            let from = END * cos + over * up;
            match h {
                Place::Start => SIDE + from,
                Place::Center => (rect.w - bw) / 2.0 + from,
                Place::End => rect.w - SIDE - bw + from,
            }
        };
        let bottom = rect.y + rect.h - low;
        let (cx, cy) = if rising {
            (rect.x + side, bottom)
        } else {
            (rect.x + rect.w - side - w * cos, bottom - w * up)
        };
        // An indent is counted from the left (Start) as for upright text.
        let indent = match (h, rising) {
            (Place::Start, true) | (Place::End, false) => indent,
            _ => 0.0,
        };
        RotatedLine {
            cx: cx + indent,
            cy,
            bw,
            bh,
            local_x: 0.0,
            local_y: 0.0,
            sin,
            cos,
        }
    }

    /// Transform matrix `[a b c d e f]` (screen y down, counter-clockwise on screen):
    /// x' = cos·x + sin·y + cx, y' = −sin·x + cos·y + cy.
    pub fn matrix(&self) -> [f64; 6] {
        [self.cos, -self.sin, self.sin, self.cos, self.cx, self.cy]
    }

    /// Page position of a point given in the rotated frame.
    pub fn to_page(&self, x: f64, y: f64) -> (f64, f64) {
        (
            self.cx + self.cos * x + self.sin * y,
            self.cy - self.sin * x + self.cos * y,
        )
    }

    /// Page position of the start of the baseline.
    pub fn baseline_start(&self) -> (f64, f64) {
        self.to_page(self.local_x, self.local_y)
    }
}

#[cfg(test)]
mod tests;
