//! Text directions of a text body (ECMA-376 Part 1, §21.1.2.1.1 bodyPr@vert, §20.1.10.83
//! ST_TextVerticalType).
//!
//! Turned text is laid out in a *reading frame*: x runs along the lines, y from one line to the
//! next, from the corner of the box where the text starts ([`turned_body`](super::turned_body)).
//! Letters that stay upright (`wordArtVert`) are drawn by undoing the turn.

use super::{emit, measure, metrics, shaped, Piece, Style, TextFx};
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

    /// Matrix from the reading frame to a box of `w` × `h`.
    pub(crate) fn matrix(self, (w, h): (f64, f64)) -> [f64; 6] {
        match self {
            Turn::None => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            Turn::Left => [0.0, -1.0, 1.0, 0.0, 0.0, h],
            _ => [0.0, 1.0, -1.0, 0.0, w, 0.0],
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
            shaped(fonts, st, face, &text[range])
                .iter()
                .map(|(g, _)| from + g.cluster as usize),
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
