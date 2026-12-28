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

/// An animation filter (ECMA-376 Part 1, §19.5.3 animEffect@filter) with a soft edge. Measured
/// like the transitions, on a black box of 600 × 360 pt: the opacity at a point of the shape's
/// box is `8 · p − 7 · d`, cut at 0 and 1 (every frame within 0.8 % on average). Checkerboards,
/// random bars, dissolve and peek (`slide`) keep hard edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoftFilter {
    shape: FilterShape,
    /// From the edges to the centre.
    inwards: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FilterShape {
    Edge(SoftEdge),
    /// A rectangle growing from the centre.
    Box,
    /// Six strips.
    Blinds {
        vert: bool,
    },
}

impl SoftFilter {
    /// The soft edge of a filter (`wipe(down)`, …; `None`: another kind).
    #[must_use]
    pub fn from_filter(filter: &str) -> Option<Self> {
        let (name, sub) = match filter.split_once('(') {
            Some((n, s)) => (n, s.trim_end_matches(')')),
            None => (filter, ""),
        };
        let shape = match name {
            // wipe(down) starts at the bottom edge, wipe(left) at the left one.
            "wipe" => FilterShape::Edge(SoftEdge::Wipe {
                across: matches!(sub, "left" | "right"),
                back: !matches!(sub, "left" | "up"),
            }),
            "barn" => FilterShape::Edge(SoftEdge::Split {
                vert: sub.ends_with("Vertical"),
                out: sub.starts_with("out"),
            }),
            "strips" => FilterShape::Edge(SoftEdge::Strips {
                left: sub.ends_with("Left"),
                up: sub.starts_with("up"),
            }),
            "circle" => FilterShape::Edge(SoftEdge::Circle),
            "diamond" => FilterShape::Edge(SoftEdge::Diamond),
            "plus" => FilterShape::Edge(SoftEdge::Plus),
            "wedge" => FilterShape::Edge(SoftEdge::Wedge),
            "wheel" => FilterShape::Edge(SoftEdge::Wheel {
                spokes: sub.parse().unwrap_or(1).clamp(1, 8),
                reverse: false,
            }),
            "box" => FilterShape::Box,
            "blinds" => FilterShape::Blinds {
                vert: sub == "vertical",
            },
            _ => return None,
        };
        Some(Self {
            shape,
            inwards: sub == "in" && matches!(name, "circle" | "diamond" | "plus" | "box"),
        })
    }

    /// Opacity (0..1) at point (`x`, `y`) of the shape's box at time `p`.
    #[must_use]
    pub fn alpha(self, p: f32, x: f32, y: f32) -> f32 {
        let d = match self.shape {
            FilterShape::Edge(e @ SoftEdge::Strips { .. }) => {
                // Whole cells of a grid of 16 by 16.
                let cell = |v: f32| (v * 16.0).floor().clamp(0.0, 15.0) / 15.0;
                e.turn(cell(x), cell(y), 1.0)
            }
            // An ellipse through the corners of the box, hence no ratio.
            FilterShape::Edge(e) => e.turn(x, y, 1.0),
            FilterShape::Box => ((x - 0.5).abs() * 2.0).max((y - 0.5).abs() * 2.0),
            FilterShape::Blinds { vert } => (if vert { x } else { y } * 6.0).fract(),
        };
        let d = if self.inwards { 1.0 - d } else { d };
        (8.0 * p - 7.0 * d).clamp(0.0, 1.0)
    }

    /// The opacities at time `p` on a grid of `cols` × `rows` cells over the box; `entering`:
    /// the shape comes in, else that much of it is gone.
    #[must_use]
    pub fn mask(self, p: f32, cols: u32, rows: u32, entering: bool) -> AlphaMask {
        AlphaMask::of(cols, rows, |x, y| {
            let a = self.alpha(p, x, y);
            if entering {
                a
            } else {
                1.0 - a
            }
        })
    }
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
        AlphaMask::of(cols, rows, |x, y| self.alpha(p, x, y, ratio))
    }
}

impl AlphaMask {
    /// The opacities `at` the centres of the cells.
    fn of(cols: u32, rows: u32, at: impl Fn(f32, f32) -> f32) -> Self {
        let mut alpha = Vec::with_capacity(cols as usize * rows as usize);
        for r in 0..rows {
            let y = (r as f32 + 0.5) / rows as f32;
            for c in 0..cols {
                let x = (c as f32 + 0.5) / cols as f32;
                alpha.push((at(x, y) * 255.0).round() as u8);
            }
        }
        AlphaMask { cols, rows, alpha }
    }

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

    // source: an exported video of the reference application, 2 s effects at 10 frames a second:
    // opacities half way at points of the shape's box.
    #[test]
    fn filters_have_the_measured_edge() {
        let at = |f: &str, p: f32, x: f32, y: f32| {
            SoftFilter::from_filter(f).map_or(-1.0, |s| s.alpha(p, x, y))
        };
        for (f, x, y) in [
            ("wipe(left)", 0.02, 0.5),
            ("wipe(right)", 0.98, 0.5),
            ("wipe(up)", 0.5, 0.02),
            ("wipe(down)", 0.5, 0.98),
            ("strips(downRight)", 0.02, 0.02),
            ("strips(upLeft)", 0.98, 0.98),
            ("barn(inVertical)", 0.02, 0.5),
            ("barn(outHorizontal)", 0.5, 0.52),
            ("box(out)", 0.5, 0.5),
            ("box(in)", 0.02, 0.5),
            ("circle(in)", 0.02, 0.02),
            ("plus(in)", 0.02, 0.02),
            ("wedge", 0.5, 0.02),
            ("blinds(horizontal)", 0.5, 0.01),
        ] {
            assert!(at(f, 0.25, x, y) > 0.9, "{f}");
            assert!(at(f, 0.0, x, y) <= 0.0 && at(f, 1.0, x, y) >= 1.0, "{f}");
        }
        assert!(at("circle(in)", 0.25, 0.5, 0.5) <= 0.0);
        // The edge of a wipe takes a seventh of the way.
        assert!((at("wipe(left)", 0.5, 4.0 / 7.0, 0.5)).abs() < 1e-5);
        assert!((at("wipe(left)", 0.5, 3.0 / 7.0, 0.5) - 1.0).abs() < 1e-5);
        // Strips: cells, each step across fainter by 7/30.
        let s = |x: f32| at("strips(downRight)", 0.5, x, 0.47);
        assert!((s(0.51) - s(0.55)).abs() < 1e-6);
        assert!((s(0.51) - s(0.57) - 7.0 / 30.0).abs() < 1e-5);
        for hard in [
            "checkerboard(across)",
            "dissolve",
            "slide(fromLeft)",
            "fade",
        ] {
            assert_eq!(SoftFilter::from_filter(hard), None);
        }
        // Going out: what an entrance has brought in is what is missing.
        let f = SoftFilter::from_filter("wipe(up)").unwrap();
        let (a, b) = (f.mask(0.4, 4, 9, true), f.mask(0.4, 4, 9, false));
        let sums = a
            .alpha
            .iter()
            .zip(&b.alpha)
            .map(|(a, b)| a.abs_diff(255 - b));
        assert!(sums.max() <= Some(1));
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
