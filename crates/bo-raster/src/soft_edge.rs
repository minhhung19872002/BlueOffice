//! Slide transitions that uncover the new slide in place behind a soft edge
//! (ECMA-376 Part 1, §19.7 `wipe`, `split`, `strips`, `circle`, `diamond`, `plus`, `wedge`,
//! `wheel`; [MS-PPTX] §2.2 `p14:wheelReverse`). The specifications name the effects only; the edge is
//! measured from exported videos of the reference application (10 frames a second): the new
//! slide's opacity at a point is `smooth((k + 1) · p − k · d)`, with `p` the time (0..1), `d` how
//! late the point's turn comes (0 = first, 1 = last) and `k` how sharp the edge is. Every
//! measured frame agrees within 1 % on average.

/// Which points come first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoftEdge {
    /// Across the slide; the flags say the motion goes left / up.
    Wipe {
        /// The front moves sideways (else up or down).
        across: bool,
        /// Moving left or up (from the right or bottom edge).
        back: bool,
    },
    /// From the middle line outwards or from both edges inwards.
    Split {
        /// The halves move sideways.
        vert: bool,
        /// Outwards.
        out: bool,
    },
    /// From one corner to the one across.
    Strips {
        /// Moving left.
        left: bool,
        /// Moving up.
        up: bool,
    },
    /// A disc growing from the centre.
    Circle,
    /// A diamond growing from the centre.
    Diamond,
    /// A cross growing from the centre.
    Plus,
    /// Two hands from 12 to 6 o'clock, one on each side.
    Wedge,
    /// `spokes` hands sweeping at once.
    Wheel {
        /// Number of hands.
        spokes: u8,
        /// Counterclockwise.
        reverse: bool,
    },
}

/// Opacities (0..255) of a grid of `cols` × `rows` cells over the slide, row by row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlphaMask {
    /// Cells across.
    pub cols: u32,
    /// Cells down.
    pub rows: u32,
    /// `cols · rows` opacities.
    pub alpha: Vec<u8>,
}

fn smooth(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

impl SoftEdge {
    /// The soft edge of a transition kind and its variant (`None`: another kind of effect).
    #[must_use]
    pub fn from_transition(kind: &str, dir: &str) -> Option<Self> {
        Some(match kind {
            "wipe" => SoftEdge::Wipe {
                across: dir != "u" && dir != "d",
                back: dir != "r" && dir != "d",
            },
            "split" => SoftEdge::Split {
                vert: dir.starts_with("vert"),
                out: !dir.ends_with("In") && dir != "in",
            },
            "strips" => SoftEdge::Strips {
                left: !dir.starts_with('r'),
                up: !dir.ends_with('d'),
            },
            "circle" => SoftEdge::Circle,
            "diamond" => SoftEdge::Diamond,
            "plus" => SoftEdge::Plus,
            "wedge" => SoftEdge::Wedge,
            "wheel" | "wheelReverse" => SoftEdge::Wheel {
                spokes: dir.parse().unwrap_or(4).max(1),
                reverse: kind == "wheelReverse",
            },
            _ => return None,
        })
    }

    /// How sharp the edge is: it takes `1 / k` of the way.
    fn sharpness(self) -> f32 {
        match self {
            SoftEdge::Wipe { .. } | SoftEdge::Split { .. } | SoftEdge::Strips { .. } => 1.0,
            SoftEdge::Circle | SoftEdge::Diamond | SoftEdge::Plus | SoftEdge::Wedge => 3.0,
            SoftEdge::Wheel { .. } => 9.0,
        }
    }

    /// When the turn of point (`x`, `y`) (fractions of the slide) comes; `ratio` is the
    /// slide's width over its height.
    fn turn(self, x: f32, y: f32, ratio: f32) -> f32 {
        use std::f32::consts::{PI, TAU};
        let (dx, dy) = ((x - 0.5).abs() * 2.0, (y - 0.5).abs() * 2.0);
        let from = |v: f32, back: bool| if back { 1.0 - v } else { v };
        match self {
            SoftEdge::Wipe { across, back } => from(if across { x } else { y }, back),
            SoftEdge::Split { vert, out } => from(if vert { dx } else { dy }, !out),
            SoftEdge::Strips { left, up } => f32::midpoint(from(x, left), from(y, up)),
            // Round on the slide, reaching the corners at the end.
            SoftEdge::Circle => (dx * ratio).hypot(dy) / ratio.hypot(1.0),
            SoftEdge::Diamond => f32::midpoint(dx, dy),
            SoftEdge::Plus => dx.min(dy),
            // The hands turn as on a square slide, stretched to this one.
            SoftEdge::Wedge => (x - 0.5).atan2(0.5 - y).abs() / PI,
            SoftEdge::Wheel { spokes, reverse } => {
                let a = (x - 0.5).atan2(0.5 - y) / TAU;
                let a = if reverse { -a } else { a };
                (a.rem_euclid(1.0) * f32::from(spokes)).fract()
            }
        }
    }

    /// Opacity (0..1) of the new slide at point (`x`, `y`) at time `p`.
    #[must_use]
    pub fn alpha(self, p: f32, x: f32, y: f32, ratio: f32) -> f32 {
        let k = self.sharpness();
        smooth((k + 1.0) * p - k * self.turn(x, y, ratio))
    }

    /// The opacities at time `p` on a grid of `cols` × `rows` cells.
    #[must_use]
    pub fn mask(self, p: f32, cols: u32, rows: u32, ratio: f32) -> AlphaMask {
        let mut alpha = Vec::with_capacity(cols as usize * rows as usize);
        for r in 0..rows {
            let y = (r as f32 + 0.5) / rows as f32;
            for c in 0..cols {
                let x = (c as f32 + 0.5) / cols as f32;
                alpha.push((self.alpha(p, x, y, ratio) * 255.0).round() as u8);
            }
        }
        AlphaMask { cols, rows, alpha }
    }
}

impl AlphaMask {
    /// Rectangles `[x, y, w, h]` (fractions) with one opacity each, for painters without
    /// masks: cells of a row with nearly the same opacity together, clear ones left out.
    #[must_use]
    pub fn parts(&self) -> Vec<([f32; 4], f32)> {
        let (cw, rh) = (1.0 / self.cols as f32, 1.0 / self.rows as f32);
        let level = |a: u8| (u32::from(a) + 4) / 8;
        let mut out = Vec::new();
        for (r, row) in self.alpha.chunks(self.cols.max(1) as usize).enumerate() {
            let mut c = 0;
            for run in row.chunk_by(|a, b| level(*a) == level(*b)) {
                let l = level(run[0]);
                if l > 0 {
                    let rect = [c as f32 * cw, r as f32 * rh, run.len() as f32 * cw, rh];
                    out.push((rect, l as f32 * 8.0 / 256.0));
                }
                c += run.len();
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f32 = 16.0 / 9.0;

    fn at(kind: &str, dir: &str, p: f32, x: f32, y: f32) -> f32 {
        SoftEdge::from_transition(kind, dir).map_or(-1.0, |e| e.alpha(p, x, y, WIDE))
    }

    // source: exported videos of the reference application, opacity of the new slide read from
    // the frame half way (`wipe` left, `split` vertical out) at the middle of 16 columns.
    #[test]
    fn half_way_the_edge_is_as_soft_as_measured() {
        let wipe = [0.0, 0.02, 0.07, 0.12, 0.2, 0.28, 0.37, 0.45];
        for (i, want) in wipe.into_iter().enumerate() {
            let x = (i as f32 + 0.5) / 16.0;
            assert!((at("wipe", "l", 0.5, x, 0.3) - want).abs() < 0.03, "{i}");
            // The other half mirrors it.
            let far = at("wipe", "l", 0.5, 1.0 - x, 0.3);
            assert!((far - (1.0 - want)).abs() < 0.03, "{i}");
        }
        assert!(at("split", "vert", 0.5, 0.5, 0.1) > 0.99);
        assert!(at("split", "vert", 0.5, 0.01, 0.1) < 0.01);
        assert!((at("split", "vert", 0.5, 0.25, 0.1) - 0.5).abs() < 0.01);
    }

    // source: the same videos: the corner or edge the new slide comes from.
    #[test]
    fn effects_start_where_the_reference_ones_do() {
        for (kind, dir, x, y) in [
            ("wipe", "l", 0.98, 0.5),
            ("wipe", "u", 0.5, 0.98),
            ("wipe", "r", 0.02, 0.5),
            ("wipe", "d", 0.5, 0.02),
            ("strips", "lu", 0.98, 0.98),
            ("strips", "ru", 0.02, 0.98),
            ("strips", "ld", 0.98, 0.02),
            ("strips", "rd", 0.02, 0.02),
            ("wheel", "1", 0.52, 0.02),
            ("wheelReverse", "1", 0.48, 0.02),
        ] {
            let there = at(kind, dir, 0.25, x, y);
            let across = at(kind, dir, 0.25, 1.0 - x, 1.0 - y);
            assert!(
                there > 0.4 && across < 0.01,
                "{kind} {dir}: {there} {across}"
            );
        }
        for kind in ["circle", "diamond", "plus"] {
            assert!(at(kind, "", 0.25, 0.5, 0.5) > 0.99, "{kind}");
            assert!(at(kind, "", 0.25, 0.05, 0.05) < 0.01, "{kind}");
        }
        // A disc on the slide, not an ellipse.
        let (a, b) = (
            at("circle", "", 0.5, 0.75, 0.5),
            at("circle", "", 0.5, 0.5, 0.5 + 0.25 * WIDE),
        );
        assert!((a - b).abs() < 1e-3, "{a} {b}");
        assert_eq!(SoftEdge::from_transition("push", "l"), None);
    }

    #[test]
    fn every_effect_goes_from_nothing_to_everything() {
        let kinds = [
            "wipe", "split", "strips", "circle", "diamond", "plus", "wedge", "wheel",
        ];
        for kind in kinds {
            let edge = SoftEdge::from_transition(kind, "").unwrap();
            let sum = |p: f32| -> u32 {
                let m = edge.mask(p, 32, 18, WIDE);
                m.alpha.iter().map(|a| u32::from(*a)).sum()
            };
            assert_eq!(sum(0.0), 0, "{kind}");
            assert_eq!(sum(1.0), 32 * 18 * 255, "{kind}");
            let steps: Vec<u32> = (0..=10u8).map(|i| sum(f32::from(i) / 10.0)).collect();
            assert!(steps.windows(2).all(|w| w[0] < w[1]), "{kind}: {steps:?}");
        }
    }

    #[test]
    fn parts_cover_what_the_mask_shows() {
        let m = SoftEdge::from_transition("wipe", "r")
            .unwrap()
            .mask(0.5, 64, 4, WIDE);
        let sum: f32 = m.parts().iter().map(|(r, o)| r[2] * r[3] * o).sum();
        assert!((sum - 0.5).abs() < 0.02, "{sum}");
        let all = SoftEdge::Circle.mask(1.0, 8, 4, WIDE).parts();
        assert_eq!(all.len(), 4);
        assert!(all.iter().all(|(r, o)| *o == 1.0 && r[2] == 1.0));
    }
}
