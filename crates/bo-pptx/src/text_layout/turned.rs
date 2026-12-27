//! Text directions of a text body (ECMA-376 Part 1, §21.1.2.1.1 bodyPr@vert, §20.1.10.83
//! ST_TextVerticalType).
//!
//! Turned text is laid out in a *reading frame*: x runs along the lines, y from one line to the
//! next. The frame is a pure rotation of the box about the origin, so letters that stay upright
//! (`wordArtVert`) are drawn by undoing it.

use super::{emit, measure, metrics, shaped, Piece, Style, TextFx, TextGeometry};
use bo_model::slide::BodyProps;
use bo_render::Command;
use bo_text::FontManager;

/// How the lines of a text body lie in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Turn {
    /// Lines from left to right.
    None,
    /// Read downwards; the next line is to the left (`vert`, `eaVert`).
    Right,
    /// Read upwards; the next line is to the right (`vert270`).
    Left,
    /// Read downwards; the next line is to the right (`mongolianVert`).
    RightLtr,
    /// Upright letters below each other; the next column is to the right (`wordArtVert`).
    Stacked,
    /// Upright letters below each other; the next column is to the left (`wordArtVertRtl`).
    StackedRtl,
}

impl Turn {
    pub(crate) fn of(vert: Option<&str>) -> Turn {
        match vert {
            None | Some("horz") => Turn::None,
            Some("vert270") => Turn::Left,
            Some("mongolianVert") => Turn::RightLtr,
            Some("wordArtVert") => Turn::Stacked,
            Some("wordArtVertRtl") => Turn::StackedRtl,
            Some(_) => Turn::Right,
        }
    }

    /// The letters stand upright in a cell each.
    pub(super) fn upright(self) -> bool {
        matches!(self, Turn::Stacked | Turn::StackedRtl)
    }

    /// The lines follow each other from the bottom of the reading frame to its top.
    pub(super) fn reversed(self) -> bool {
        matches!(self, Turn::Stacked | Turn::RightLtr)
    }

    /// Clockwise turn of the reading frame, degrees.
    pub(crate) fn degrees(self) -> f64 {
        match self {
            Turn::None => 0.0,
            Turn::Left => 270.0,
            _ => 90.0,
        }
    }

    /// Matrix from the reading frame to the box.
    pub(crate) fn matrix(self) -> [f64; 6] {
        match self {
            Turn::None => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            Turn::Left => [0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
            _ => [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
        }
    }

    /// Rectangle `[l, t, r, b]` of the box in the reading frame.
    pub(crate) fn rect(self, [l, t, r, b]: [f64; 4]) -> [f64; 4] {
        match self {
            Turn::None => [l, t, r, b],
            Turn::Left => [-b, l, -t, r],
            _ => [t, -r, b, -l],
        }
    }

    /// The margins of the box as seen by the text: they stay at their sides of the box
    /// (measured on the reference presentation app with four different ones).
    pub(crate) fn body(self, bp: &BodyProps) -> BodyProps {
        let mut out = bp.clone();
        if self == Turn::None {
            return out;
        }
        let m = [
            bp.l_ins.unwrap_or(91_440),
            bp.t_ins.unwrap_or(45_720),
            bp.r_ins.unwrap_or(91_440),
            bp.b_ins.unwrap_or(45_720),
        ];
        let [l, t, r, b] = match self {
            Turn::Left => [m[3], m[0], m[1], m[2]],
            _ => [m[1], m[2], m[3], m[0]],
        };
        (out.l_ins, out.t_ins, out.r_ins, out.b_ins) = (Some(l), Some(t), Some(r), Some(b));
        out
    }

    /// Moves geometry of the reading frame into the `w × h` box turned with the text about its
    /// centre (origin at the corner where that box starts).
    pub(crate) fn shift(self, g: &mut TextGeometry, w: f64, h: f64) {
        let (dx, dy) = match self {
            Turn::None => return,
            Turn::Left => (h, 0.0),
            _ => (0.0, w),
        };
        for l in &mut g.lines {
            l.top += dy;
            l.baseline += dy;
            l.right += dx;
            for x in &mut l.xs {
                *x += dx;
            }
        }
    }
}

/// Side of the cell an upright letter stands in, against the height of a line (measured: 25.64 pt
/// at 18 pt and 17.09 pt at 12 pt with a line height of 1.2207 em; the columns are as wide).
/// The space added lies above the letter.
pub(super) const CELL: f64 = 7.0 / 6.0;

/// Where each letter of `text` starts (a mark stays with its letter).
fn letters(fonts: &mut FontManager, st: &Style, text: &str) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for (range, face) in fonts.itemize(st.face, text) {
        let from = range.start;
        out.extend(
            shaped(fonts, face, &text[range])
                .iter()
                .map(|g| from + g.cluster as usize),
        );
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Draws the letters of `p` upright below each other from `x` on, centred on the line `mid`
/// (reading frame).
pub(super) fn emit_upright(
    fonts: &mut FontManager,
    p: &Piece,
    x: f64,
    mid: f64,
    out: &mut Vec<Command>,
    fx: &mut Vec<TextFx>,
) {
    let mut st = p.style.clone();
    let (asc, desc) = metrics(fonts, &st);
    st.upright = false;
    let step = asc + desc + st.track;
    // Undo the turn of the frame: (x, y) of the box is (−y, x) of the frame.
    out.push(Command::PushTransform {
        m: [0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
    });
    let mut letter = |text: &str, width: f64, top: f64, fonts: &mut FontManager| {
        let one = Piece {
            text: text.to_owned(),
            style: st.clone(),
            width,
            trailing: 0.0,
            src: p.src,
            math: None,
            blip: p.blip.clone(),
        };
        emit(fonts, &one, -mid - width / 2.0, top + asc, out, fx);
    };
    if p.blip.is_some() {
        letter("", p.width, x, fonts);
    } else {
        let starts = letters(fonts, &p.style, &p.text);
        let ends = starts.iter().skip(1).copied().chain([p.text.len()]);
        for (i, (&start, end)) in starts.iter().zip(ends).enumerate() {
            let text = &p.text[start..end];
            if !text.trim().is_empty() {
                let width = measure(fonts, &st, text);
                letter(text, width, x + i as f64 * step, fonts);
            }
        }
    }
    out.push(Command::PopTransform);
}
