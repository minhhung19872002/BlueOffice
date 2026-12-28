//! Tables drawn with lines: the grid behind the ruling lines, with merged cells where a line
//! is missing.
use crate::page::{join, Rect, Ruling};

/// A grid of ruling lines.
#[derive(Debug, Clone)]
pub(crate) struct Grid {
    pub rect: Rect,
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    pub h: Vec<Ruling>,
    pub v: Vec<Ruling>,
}

/// A cell: first column and row, columns and rows it spans.
pub(crate) type Span = (usize, usize, usize, usize);

/// Lines closer than this meet.
const TOUCH: f32 = 2.2;

fn root(up: &mut [usize], mut k: usize) -> usize {
    while up[k] != k {
        up[k] = up[up[k]];
        k = up[k];
    }
    k
}

/// Values closer than [`TOUCH`] as one (their first).
fn steps(mut l: Vec<f32>) -> Vec<f32> {
    l.sort_by(f32::total_cmp);
    let mut out: Vec<f32> = Vec::new();
    for x in l {
        if out.last().is_none_or(|p| x - p > TOUCH) {
            out.push(x);
        }
    }
    out
}

/// Rows of boxes right over each other at the end of the same long lines (a form with text
/// beside its boxes) are one grid: the text beside them goes on from one to the next.
fn stacked(sets: &mut Vec<(Vec<usize>, Vec<usize>)>, h: &[Ruling], v: &[Ruling]) {
    // Left and right end, top and bottom; only those with an open left side.
    let extent = |(hs, vs): &(Vec<usize>, Vec<usize>)| -> Option<Rect> {
        let low = |l: &mut dyn Iterator<Item = f32>| l.reduce(f32::min);
        let high = |l: &mut dyn Iterator<Item = f32>| l.reduce(f32::max);
        let from = low(&mut hs.iter().map(|&k| h[k].from))?;
        let to = high(&mut hs.iter().map(|&k| h[k].to))?;
        let first = low(&mut vs.iter().map(|&k| v[k].at))?;
        let top = low(&mut hs.iter().map(|&k| h[k].at))?;
        let bottom = high(&mut hs.iter().map(|&k| h[k].at))?;
        (hs.len() > 1 && first - from > 100.0).then_some([from, top, to, bottom])
    };
    let mut k = 0;
    while k < sets.len() {
        let over = extent(&sets[k]).and_then(|a| {
            (0..sets.len()).filter(|j| *j != k).find(|&j| {
                extent(&sets[j]).is_some_and(|b| {
                    let gap = b[1] - a[3];
                    (a[0] - b[0]).abs() < 3.0
                        && (a[2] - b[2]).abs() < 3.0
                        && (0.0..16.0).contains(&gap)
                })
            })
        });
        let Some(j) = over else {
            k += 1;
            continue;
        };
        let (hs, vs) = std::mem::take(&mut sets[j]);
        sets[k].0.extend(hs);
        sets[k].1.extend(vs);
        sets.remove(j);
        k = 0;
    }
}

/// Take the grids out of the page's ruling lines.
pub(crate) fn grids(h: &mut Vec<Ruling>, v: &mut Vec<Ruling>) -> Vec<Grid> {
    let n = h.len();
    let mut up: Vec<usize> = (0..n + v.len()).collect();
    for (i, a) in h.iter().enumerate() {
        for (j, b) in v.iter().enumerate() {
            let meet = a.at > b.from - TOUCH
                && a.at < b.to + TOUCH
                && b.at > a.from - TOUCH
                && b.at < a.to + TOUCH;
            if meet {
                let (p, q) = (root(&mut up, i), root(&mut up, n + j));
                up[p] = q;
            }
        }
    }
    let mut sets: std::collections::BTreeMap<usize, (Vec<usize>, Vec<usize>)> =
        std::collections::BTreeMap::new();
    for k in 0..up.len() {
        let r = root(&mut up, k);
        let e = sets.entry(r).or_default();
        if k < n {
            e.0.push(k);
        } else {
            e.1.push(k - n);
        }
    }
    let (mut used_h, mut used_v) = (vec![false; n], vec![false; v.len()]);
    let mut out = Vec::new();
    let mut sets: Vec<(Vec<usize>, Vec<usize>)> = sets.into_values().collect();
    stacked(&mut sets, h, v);
    for (hs, vs) in sets {
        if hs.len() < 2 || vs.is_empty() {
            continue;
        }
        let gh: Vec<Ruling> = hs.iter().map(|&k| h[k]).collect();
        let gv: Vec<Ruling> = vs.iter().map(|&k| v[k]).collect();
        let mut xs = steps(gv.iter().map(|r| r.at).collect());
        let mut ys = steps(gh.iter().map(|r| r.at).collect());
        // Open at the sides: the horizontal lines reach further than the vertical ones.
        let from = gh.iter().map(|r| r.from).fold(f32::MAX, f32::min);
        let to = gh.iter().map(|r| r.to).fold(f32::MIN, f32::max);
        if xs.first().is_some_and(|x| x - from > 6.0) {
            xs.insert(0, from);
        }
        if xs.last().is_some_and(|x| to - x > 6.0) {
            xs.push(to);
        }
        // Open above or below.
        let top = gv.iter().map(|r| r.from).fold(f32::MAX, f32::min);
        let bottom = gv.iter().map(|r| r.to).fold(f32::MIN, f32::max);
        if ys.first().is_some_and(|y| y - top > 6.0) {
            ys.insert(0, top);
        }
        if ys.last().is_some_and(|y| bottom - y > 6.0) {
            ys.push(bottom);
        }
        if xs.len() < 2 || ys.len() < 2 || xs.len() * ys.len() > 60_000 {
            continue;
        }
        let rect = join(
            [xs[0], ys[0], xs[0], ys[0]],
            [
                xs[xs.len() - 1],
                ys[ys.len() - 1],
                xs[xs.len() - 1],
                ys[ys.len() - 1],
            ],
        );
        if rect[2] - rect[0] < 12.0 || rect[3] - rect[1] < 7.0 {
            continue;
        }
        for k in hs {
            used_h[k] = true;
        }
        for k in vs {
            used_v[k] = true;
        }
        out.push(Grid {
            rect,
            xs,
            ys,
            h: gh,
            v: gv,
        });
    }
    let mut k = 0;
    h.retain(|_| {
        k += 1;
        !used_h[k - 1]
    });
    k = 0;
    v.retain(|_| {
        k += 1;
        !used_v[k - 1]
    });
    out
}

/// The line at `at` that covers most of `from..to`.
fn covering(l: &[Ruling], at: f32, from: f32, to: f32) -> Option<Ruling> {
    l.iter()
        .find(|r| (r.at - at).abs() <= TOUCH && r.to.min(to) - r.from.max(from) > 0.6 * (to - from))
        .copied()
}

impl Grid {
    /// The line left of column `c` (or right of the last one) beside row `r`.
    pub(crate) fn side(&self, c: usize, r: usize) -> Option<Ruling> {
        covering(&self.v, self.xs[c], self.ys[r], self.ys[r + 1])
    }

    /// The line above row `r` (or below the last one) over column `c`.
    pub(crate) fn edge(&self, c: usize, r: usize) -> Option<Ruling> {
        covering(&self.h, self.ys[r], self.xs[c], self.xs[c + 1])
    }

    /// The cells: squares of the grid with no line between them are one cell when together
    /// they are a rectangle.
    pub(crate) fn cells(&self) -> Vec<Span> {
        let (w, h) = (self.xs.len() - 1, self.ys.len() - 1);
        let mut up: Vec<usize> = (0..w * h).collect();
        for r in 0..h {
            for c in 0..w {
                if c + 1 < w && self.side(c + 1, r).is_none() {
                    let (p, q) = (root(&mut up, r * w + c), root(&mut up, r * w + c + 1));
                    up[q] = p;
                }
                if r + 1 < h && self.edge(c, r + 1).is_none() {
                    let (p, q) = (root(&mut up, r * w + c), root(&mut up, (r + 1) * w + c));
                    up[q] = p;
                }
            }
        }
        let mut sets: std::collections::BTreeMap<usize, Vec<usize>> =
            std::collections::BTreeMap::new();
        for k in 0..up.len() {
            let r = root(&mut up, k);
            sets.entry(r).or_default().push(k);
        }
        let mut out = Vec::new();
        for set in sets.into_values() {
            let c0 = set.iter().map(|k| k % w).min().unwrap_or(0);
            let c1 = set.iter().map(|k| k % w).max().unwrap_or(0);
            let r0 = set.iter().map(|k| k / w).min().unwrap_or(0);
            let r1 = set.iter().map(|k| k / w).max().unwrap_or(0);
            if (c1 - c0 + 1) * (r1 - r0 + 1) == set.len() {
                out.push((c0, r0, c1 - c0 + 1, r1 - r0 + 1));
                continue;
            }
            // Not a rectangle: from the top left on, the largest one that is free.
            let mut free: std::collections::BTreeSet<usize> = set.into_iter().collect();
            while let Some(&k) = free.first() {
                let (c, r) = (k % w, k / w);
                let (mut n, mut best) = (w - c, (0.0, 1, 1));
                for down in 0..h - r {
                    let row = (r + down) * w;
                    n = (0..n).take_while(|x| free.contains(&(row + c + x))).count();
                    if n == 0 {
                        break;
                    }
                    let area = (self.xs[c + n] - self.xs[c]) * (self.ys[r + down + 1] - self.ys[r]);
                    if area > best.0 {
                        best = (area, n, down + 1);
                    }
                }
                for y in r..r + best.2 {
                    for x in c..c + best.1 {
                        free.remove(&(y * w + x));
                    }
                }
                out.push((c, r, best.1, best.2));
            }
        }
        out.sort_unstable_by_key(|s| (s.1, s.0));
        out
    }

    /// Box of a cell.
    pub(crate) fn cell_rect(&self, s: Span) -> Rect {
        [
            self.xs[s.0],
            self.ys[s.1],
            self.xs[s.0 + s.2],
            self.ys[s.1 + s.3],
        ]
    }
}
