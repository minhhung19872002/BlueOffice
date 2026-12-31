//! Ruled lines of a page: the borders of table cells and other straight lines, which end the
//! text on either side of them. Texts of two cells are never one line, paragraph or box.
use crate::objects::PageObject;
use bo_render::{Command, PathSeg};

/// Thickest line (points); anything thicker is a filled box.
const THICK: f32 = 3.0;
/// Shortest line that counts (points).
const SHORT: f32 = 5.0;
/// Most lines taken from one drawing (a map has hundreds of thousands).
const MOST: usize = 5000;

/// The straight lines that the commands of one path draw, as boxes (page points).
pub(crate) fn lines_of(cmds: &[Command]) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for c in cmds {
        match c {
            Command::FillRect { x, y, w, h, .. } => keep(&mut out, [*x, *y, x + w, y + h]),
            Command::Line { x1, y1, x2, y2, .. } => edge(&mut out, (*x1, *y1), (*x2, *y2)),
            Command::Path { segs, stroke, .. } => of_path(&mut out, segs, stroke.is_some()),
            _ => {}
        }
        if out.len() >= MOST {
            break;
        }
    }
    out
}

fn keep(out: &mut Vec<[f32; 4]>, b: [f32; 4]) {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    if w.min(h) < THICK && w.max(h) >= SHORT && out.len() < MOST {
        out.push(b);
    }
}

/// A stroked edge, when it is upright or level.
fn edge(out: &mut Vec<[f32; 4]>, a: (f32, f32), b: (f32, f32)) {
    if (a.0 - b.0).abs() < 0.5 || (a.1 - b.1).abs() < 0.5 {
        keep(
            out,
            [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)],
        );
    }
}

/// Stroked: each straight edge. Filled only: each part that is a thin box.
fn of_path(out: &mut Vec<[f32; 4]>, segs: &[PathSeg], stroked: bool) {
    let mut part: Vec<(f32, f32)> = Vec::new();
    let mut curved = false;
    let mut end = |part: &mut Vec<(f32, f32)>, curved: &mut bool| {
        if !stroked && !*curved && part.len() > 2 {
            let b = part.iter().fold(
                [
                    f32::INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                ],
                |b, p| [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)],
            );
            keep(out, b);
        } else if stroked {
            for w in part.windows(2) {
                // An empty place: a curve went there.
                if w.iter().all(|p| p.0.is_finite()) {
                    edge(out, w[0], w[1]);
                }
            }
        }
        part.clear();
        *curved = false;
    };
    for s in segs {
        match *s {
            PathSeg::M(x, y) => {
                end(&mut part, &mut curved);
                part.push((x, y));
            }
            PathSeg::L(x, y) => part.push((x, y)),
            PathSeg::Q(_, _, x, y) | PathSeg::C(_, _, _, _, x, y) => {
                curved = true;
                part.push((f32::NAN, f32::NAN));
                part.push((x, y));
            }
            PathSeg::Z => {
                if let Some(&first) = part.first() {
                    part.push(first);
                }
            }
        }
    }
    end(&mut part, &mut curved);
}

/// The ruled lines of a page, in order.
#[derive(Debug, Clone, Default)]
pub struct RuledLines {
    /// Level lines: height, start, end.
    across: Vec<[f32; 3]>,
    /// Upright lines: place, top, bottom.
    down: Vec<[f32; 3]>,
}

impl RuledLines {
    /// The ruled lines among the objects of a page.
    #[must_use]
    pub fn of(objs: &[PageObject]) -> Self {
        let mut all = Self::default();
        for b in objs.iter().flat_map(|o| &o.rules) {
            if b[2] - b[0] >= b[3] - b[1] {
                all.across.push([f32::midpoint(b[1], b[3]), b[0], b[2]]);
            } else {
                all.down.push([f32::midpoint(b[0], b[2]), b[1], b[3]]);
            }
        }
        all.across.sort_by(|a, b| a[0].total_cmp(&b[0]));
        all.down.sort_by(|a, b| a[0].total_cmp(&b[0]));
        all
    }

    /// The lines of `all` placed from `from` to `to`.
    fn within(all: &[[f32; 3]], from: f32, to: f32) -> &[[f32; 3]] {
        let a = all.partition_point(|l| l[0] < from);
        let b = all.partition_point(|l| l[0] <= to);
        all.get(a..b).unwrap_or(&[])
    }

    /// Whether an upright line stands between a text that ends at `end` and one that starts at
    /// `start`, both around the height `y`; `em` is their font size.
    #[must_use]
    pub fn between_words(&self, end: f32, start: f32, y: f32, em: f32) -> bool {
        // The box of a letter may reach a little over the line.
        let slack = 0.1 * em;
        Self::within(&self.down, end - slack, start.max(end) + slack)
            .iter()
            .any(|l| l[1] <= y && l[2] >= y)
    }

    /// Whether a level line lies between the text in box `above` and the one in `below`, over
    /// all of the width they share; it may be drawn cell by cell. Lines under words are none.
    #[must_use]
    pub fn between_texts(&self, above: [f32; 4], below: [f32; 4], em: f32) -> bool {
        let (from, to) = (above[0].max(below[0]) + 1.0, above[2].min(below[2]) - 1.0);
        if from >= to {
            return false;
        }
        let slack = 0.3 * em;
        let mut pieces: Vec<_> = Self::within(&self.across, above[3] - slack, below[1] + slack)
            .iter()
            .filter(|l| {
                let under =
                    l[0] < above[3] && l[1] > above[0] - 0.35 * em && l[2] < above[2] + 0.35 * em;
                !under && l[2] >= from && l[1] <= to
            })
            .collect();
        pieces.sort_by(|a, b| a[1].total_cmp(&b[1]));
        let mut done = from;
        for l in pieces {
            if l[1] > done + 2.0 {
                return false;
            }
            done = done.max(l[2]);
        }
        done >= to
    }

    /// The room left and right of the box `b` up to the next upright lines beside it.
    pub(crate) fn beside(&self, b: [f32; 4]) -> (Option<f32>, Option<f32>) {
        let y = f32::midpoint(b[1], b[3]);
        let mid = f32::midpoint(b[0], b[2]);
        let here = |l: &&[f32; 3]| l[1] <= y && l[2] >= y;
        let left = self.down.iter().filter(here).rfind(|l| l[0] <= mid);
        let right = self.down.iter().filter(here).find(|l| l[0] > mid);
        (left.map(|l| l[0]), right.map(|l| l[0]))
    }
}

#[cfg(test)]
#[path = "rules41_tests.rs"]
mod tests;
