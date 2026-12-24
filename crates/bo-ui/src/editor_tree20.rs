//! Controls of Preflight's dialog (round 20): the side bar with its round pictures and the
//! tree of profiles or results. All pictures are our own drawings.
use crate::editor_form8::typed_w;
use crate::{Painter, TextStyle};
use bo_render::{PathSeg, Rgba};

/// A line of a tree.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TreeRow {
    pub depth: usize,
    /// Open or closed when the line has lines below it.
    pub open: Option<bool>,
    pub mark: Mark,
    pub text: String,
}

/// Small pictures before the text of a tree line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    None,
    /// A profile that only looks.
    Look,
    /// A profile with repairs.
    Repair,
    /// The document.
    Page,
    Pass,
    Fail,
    /// To check by hand.
    Hand,
    Fact,
    /// Not applicable.
    Absent,
}

/// The round pictures of the side bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Profiles,
    Results,
    Standards,
}

const WHITE: Rgba = Rgba(255, 255, 255, 255);

fn line(p: &mut dyn Painter, pts: &[(f32, f32)], c: Rgba, w: f32) {
    let segs: Vec<PathSeg> = pts
        .iter()
        .enumerate()
        .map(|(i, a)| {
            if i == 0 {
                PathSeg::M(a.0, a.1)
            } else {
                PathSeg::L(a.0, a.1)
            }
        })
        .collect();
    p.path(&segs, None, Some((c, w)));
}

/// A circle as four Bézier arcs.
pub(crate) fn disc(x: f32, y: f32, r: f32) -> [PathSeg; 6] {
    let k = 0.5523 * r;
    [
        PathSeg::M(x + r, y),
        PathSeg::C(x + r, y + k, x + k, y + r, x, y + r),
        PathSeg::C(x - k, y + r, x - r, y + k, x - r, y),
        PathSeg::C(x - r, y - k, x - k, y - r, x, y - r),
        PathSeg::C(x + k, y - r, x + r, y - k, x + r, y),
        PathSeg::Z,
    ]
}

/// One entry of the side bar in box `b`.
pub(crate) fn paint_side(
    p: &mut dyn Painter,
    b: [f32; 4],
    side: Side,
    label: &str,
    (chosen, on): (bool, bool),
    text: TextStyle,
    s: f32,
) {
    if chosen {
        p.fill_rect(b[0], b[1], b[2], b[3], Rgba(0xE6, 0xE9, 0xEE, 255));
    }
    let (cx, cy, r) = (b[0] + b[2] / 2.0, b[1] + 49.0 * s, 38.0 * s);
    let ground = match (on, side) {
        (false, _) => Rgba(0xC8, 0xCB, 0xD0, 255),
        (_, Side::Profiles) => Rgba(0x1F, 0x5F, 0xA8, 255),
        (_, Side::Results) => Rgba(0x2E, 0x8B, 0x57, 255),
        (_, Side::Standards) => Rgba(0xB3, 0x6A, 0x1E, 255),
    };
    p.path(&disc(cx, cy, r), Some(ground), None);
    let w = 3.0 * s;
    let at = |x: f32, y: f32| (cx + x * s, cy + y * s);
    match side {
        Side::Profiles => {
            // A checklist: three ticked lines.
            for k in [-13.0, 0.0, 13.0] {
                line(
                    p,
                    &[at(-20.0, k), at(-16.0, k + 4.0), at(-9.0, k - 4.0)],
                    WHITE,
                    w,
                );
                line(p, &[at(-2.0, k), at(20.0, k)], WHITE, w);
            }
        }
        Side::Results => {
            // Bars of a measurement with a tick over them.
            for (x, h) in [(-15.0, 9.0), (-5.0, 15.0), (5.0, 11.0), (15.0, 19.0)] {
                line(p, &[at(x, 19.0), at(x, 19.0 - h)], WHITE, 6.0 * s);
            }
            line(
                p,
                &[at(-12.0, -10.0), at(-4.0, -3.0), at(13.0, -19.0)],
                WHITE,
                w,
            );
        }
        Side::Standards => {
            // A seal: a ring on two ribbons.
            line(
                p,
                &[at(-8.0, 6.0), at(-13.0, 23.0), at(-4.0, 18.0)],
                WHITE,
                w,
            );
            line(p, &[at(8.0, 6.0), at(13.0, 23.0), at(4.0, 18.0)], WHITE, w);
            let (x, y) = at(0.0, -6.0);
            p.path(&disc(x, y, 14.0 * s), Some(ground), Some((WHITE, w)));
            p.path(&disc(x, y, 5.0 * s), Some(WHITE), None);
        }
    }
    let tw = typed_w(label, text.size);
    let ink = if on {
        Rgba(0x20, 0x20, 0x20, 255)
    } else {
        Rgba(0x98, 0x98, 0x98, 255)
    };
    p.text(
        label,
        (cx - tw / 2.0).round(),
        (b[1] + 98.0 * s).round(),
        text,
        ink,
    );
}

/// The picture `m` in a square of side `h` at `(x, y)`; the width it takes.
fn paint_mark(p: &mut dyn Painter, m: Mark, x: f32, y: f32, h: f32) -> f32 {
    let u = h / 20.0;
    let at = |a: f32, b: f32| (x + a * u, y + b * u);
    let dark = Rgba(0x55, 0x5B, 0x66, 255);
    let glass = |p: &mut dyn Painter| {
        let (cx, cy) = at(8.5, 8.0);
        p.path(&disc(cx, cy, 5.5 * u), Some(WHITE), Some((dark, 1.4 * u)));
        line(p, &[at(12.5, 12.0), at(17.0, 16.5)], dark, 2.2 * u);
    };
    let round = |p: &mut dyn Painter, c: Rgba| {
        let (cx, cy) = at(10.0, 10.0);
        p.path(&disc(cx, cy, 8.0 * u), Some(c), None);
    };
    match m {
        Mark::None => return 0.0,
        Mark::Look => glass(p),
        Mark::Repair => {
            glass(p);
            // A plus: something can be added.
            let c = Rgba(0x2E, 0x8B, 0x57, 255);
            line(p, &[at(8.5, 5.0), at(8.5, 11.0)], c, 1.8 * u);
            line(p, &[at(5.5, 8.0), at(11.5, 8.0)], c, 1.8 * u);
        }
        Mark::Page => {
            let (a, b, c, d) = (at(4.0, 2.0), at(12.0, 2.0), at(16.0, 6.0), at(16.0, 18.0));
            let e = at(4.0, 18.0);
            p.path(
                &[
                    PathSeg::M(a.0, a.1),
                    PathSeg::L(b.0, b.1),
                    PathSeg::L(c.0, c.1),
                    PathSeg::L(d.0, d.1),
                    PathSeg::L(e.0, e.1),
                    PathSeg::Z,
                ],
                Some(WHITE),
                Some((dark, 1.3 * u)),
            );
        }
        Mark::Pass => {
            round(p, Rgba(0x2E, 0x8B, 0x57, 255));
            line(
                p,
                &[at(6.0, 10.5), at(9.0, 13.5), at(14.0, 7.0)],
                WHITE,
                1.8 * u,
            );
        }
        Mark::Fail => {
            round(p, Rgba(0xC4, 0x2B, 0x1C, 255));
            line(p, &[at(7.0, 7.0), at(13.0, 13.0)], WHITE, 1.8 * u);
            line(p, &[at(13.0, 7.0), at(7.0, 13.0)], WHITE, 1.8 * u);
        }
        Mark::Hand => {
            round(p, Rgba(0xB3, 0x6A, 0x1E, 255));
            line(p, &[at(10.0, 5.5), at(10.0, 11.0)], WHITE, 2.0 * u);
            line(p, &[at(10.0, 13.0), at(10.0, 15.0)], WHITE, 2.0 * u);
        }
        Mark::Fact => {
            round(p, Rgba(0x1F, 0x5F, 0xA8, 255));
            line(p, &[at(10.0, 9.0), at(10.0, 14.5)], WHITE, 2.0 * u);
            line(p, &[at(10.0, 5.0), at(10.0, 7.0)], WHITE, 2.0 * u);
        }
        Mark::Absent => {
            round(p, Rgba(0x9A, 0x9F, 0xA8, 255));
            line(p, &[at(6.0, 10.0), at(14.0, 10.0)], WHITE, 2.0 * u);
        }
    }
    h + 6.0 * u
}

/// Height of a tree line at 125 %.
pub(crate) const TREE_ROW: f32 = 28.0;

/// The lines from `first` on in box `b`: their boxes, and those of their triangles.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn paint_tree(
    p: &mut dyn Painter,
    b: [f32; 4],
    rows: &[TreeRow],
    (first, chosen): (usize, usize),
    text: TextStyle,
    s: f32,
) -> Vec<(usize, [f32; 4], Option<[f32; 4]>)> {
    p.fill_rect(b[0], b[1], b[2], b[3], Rgba(0x8A, 0x8F, 0x98, 255));
    p.fill_rect(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0, WHITE);
    let rh = (TREE_ROW * s).round();
    let n = tree_lines(b[3] / s);
    let bar = rows.len() > n;
    let wide = b[2] - 4.0 - if bar { 22.0 * s } else { 0.0 };
    let mut out = Vec::new();
    p.push_clip(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0);
    for (k, row) in rows.iter().enumerate().skip(first).take(n) {
        let y = b[1] + (5.0 * s).round() + rh * (k - first) as f32;
        let r = [b[0] + 2.0, y, wide, rh - (4.0 * s).round()];
        let on = k == chosen;
        if on {
            p.fill_rect(r[0], r[1], r[2], r[3], Rgba(0xCC, 0xE4, 0xF7, 255));
        }
        let mut x = b[0] + (12.0 + 26.0 * row.depth as f32) * s;
        let mid = r[1] + r[3] / 2.0;
        let fold = row.open.map(|open| {
            let e = 4.5 * s;
            let c = x + 6.0 * s;
            let t = if open {
                [
                    (c - e, mid - e / 2.0),
                    (c + e, mid - e / 2.0),
                    (c, mid + e / 2.0),
                ]
            } else {
                [
                    (c - e / 2.0, mid - e),
                    (c + e / 2.0, mid),
                    (c - e / 2.0, mid + e),
                ]
            };
            p.path(
                &[
                    PathSeg::M(t[0].0, t[0].1),
                    PathSeg::L(t[1].0, t[1].1),
                    PathSeg::L(t[2].0, t[2].1),
                    PathSeg::Z,
                ],
                Some(Rgba(0x70, 0x75, 0x7E, 255)),
                None,
            );
            [x - 4.0 * s, r[1], 20.0 * s, r[3]]
        });
        x += 24.0 * s;
        let h = (20.0 * s).round();
        x += paint_mark(p, row.mark, x.round(), (mid - h / 2.0).round(), h);
        p.push_clip(x, r[1], (r[0] + wide - x).max(0.0), r[3]);
        p.text(
            &row.text,
            x.round(),
            (mid - text.size * 1.33 / 2.0).round(),
            text,
            Rgba(0, 0, 0, 255),
        );
        p.pop_clip();
        out.push((k, r, fold));
    }
    if bar {
        let track = b[3] - 8.0;
        let h = (track * n as f32 / rows.len() as f32).max(20.0);
        let y = b[1] + 4.0 + (track - h) * first as f32 / (rows.len() - n).max(1) as f32;
        let x = b[0] + b[2] - 12.0 * s;
        p.fill_rect(x, y, 4.0, h, Rgba(0x9A, 0x9F, 0xA8, 255));
    }
    p.pop_clip();
    out
}

/// Lines that fit a tree of height `h` (125 % pixels).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn tree_lines(h: f32) -> usize {
    ((h - 8.0) / TREE_ROW).max(1.0) as usize
}
