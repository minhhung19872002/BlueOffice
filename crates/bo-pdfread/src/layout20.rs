//! Geometry of a page's layout for tagging: ruling lines and the grids they form, columns of
//! text and the order they are read in.
use crate::objects::{ObjectKind, PageObject};
use bo_render::{Command, Paint, PathSeg, Rgba};

/// Lines closer than this are one, and lines this close touch (points).
const NEAR: f32 = 2.5;
/// Most ruling lines looked at on a page.
const MOST: usize = 4000;

/// Straight lines and fills of a page.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Rules {
    /// Horizontal: left, right, y.
    pub h: Vec<[f32; 3]>,
    /// Vertical: x, top, bottom.
    pub v: Vec<[f32; 3]>,
    /// Filled boxes with their colour.
    pub fills: Vec<([f32; 4], [u8; 3])>,
}

/// A grid of cells made by ruling lines.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Grid {
    pub xs: Vec<f32>,
    pub ys: Vec<f32>,
    /// Spans of each cell, row by row; (0, 0) for cells another one covers.
    pub spans: Vec<(usize, usize)>,
}

impl Grid {
    pub(crate) fn cols(&self) -> usize {
        self.xs.len() - 1
    }

    pub(crate) fn bbox(&self) -> [f32; 4] {
        let last = |v: &[f32]| v.last().copied().unwrap_or(0.0);
        [self.xs[0], self.ys[0], last(&self.xs), last(&self.ys)]
    }

    /// The cell (row by row) the centre of `b` is in, or the one that covers it.
    pub(crate) fn cell(&self, b: [f32; 4]) -> Option<usize> {
        let (x, y) = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
        let find = |v: &[f32], p: f32| v.windows(2).position(|w| w[0] <= p && p <= w[1]);
        let (c, r) = (find(&self.xs, x)?, find(&self.ys, y)?);
        let n = self.cols();
        for (k, s) in self.spans.iter().enumerate() {
            let (kc, kr) = (k % n, k / n);
            if s.0 > 0 && kc <= c && c < kc + s.0 && kr <= r && r < kr + s.1 {
                return Some(k);
            }
        }
        None
    }
}

fn solid(p: Option<&Paint>) -> Option<[u8; 3]> {
    match p {
        Some(Paint::Solid {
            color: Rgba(r, g, b, a),
        }) if *a > 0 => Some([*r, *g, *b]),
        _ => None,
    }
}

impl Rules {
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        if dy < 0.7 && dx > 4.0 {
            let y = f32::midpoint(a.1, b.1);
            self.h.push([a.0.min(b.0), a.0.max(b.0), y]);
        } else if dx < 0.7 && dy > 4.0 {
            let x = f32::midpoint(a.0, b.0);
            self.v.push([x, a.1.min(b.1), a.1.max(b.1)]);
        }
    }

    fn area(&mut self, b: [f32; 4], fill: Option<[u8; 3]>, stroked: bool) {
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let thin = w.min(h) < 2.0;
        if thin {
            // A line drawn as a thin filled box.
            let (x, y) = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
            if w > h {
                self.line((b[0], y), (b[2], y));
            } else {
                self.line((x, b[1]), (x, b[3]));
            }
            return;
        }
        if let Some(c) = fill {
            self.fills.push((b, c));
        }
        if stroked || fill.is_some_and(|c| c != [255; 3]) {
            self.line((b[0], b[1]), (b[2], b[1]));
            self.line((b[0], b[3]), (b[2], b[3]));
            self.line((b[0], b[1]), (b[0], b[3]));
            self.line((b[2], b[1]), (b[2], b[3]));
        }
    }

    fn path(&mut self, segs: &[PathSeg], fill: Option<[u8; 3]>, stroked: bool) {
        // Each subpath: a box, or lines.
        let mut pts: Vec<(f32, f32)> = Vec::new();
        let mut straight = true;
        let mut flush = |pts: &mut Vec<(f32, f32)>, straight: &mut bool, closed: bool| {
            let xs = pts.iter().map(|p| p.0);
            let ys = pts.iter().map(|p| p.1);
            if pts.len() >= 2 {
                let b = [
                    xs.clone().fold(f32::INFINITY, f32::min),
                    ys.clone().fold(f32::INFINITY, f32::min),
                    xs.fold(f32::NEG_INFINITY, f32::max),
                    ys.fold(f32::NEG_INFINITY, f32::max),
                ];
                let square = *straight
                    && pts.len() >= 4
                    && pts
                        .windows(2)
                        .all(|w| (w[0].0 - w[1].0).abs() < 0.7 || (w[0].1 - w[1].1).abs() < 0.7)
                    && pts.len() <= 6;
                if square && (closed || fill.is_some()) {
                    self.area(b, fill, stroked);
                } else if stroked {
                    for w in pts.windows(2) {
                        self.line(w[0], w[1]);
                    }
                }
            }
            pts.clear();
            *straight = true;
        };
        for s in segs {
            match *s {
                PathSeg::M(x, y) => {
                    flush(&mut pts, &mut straight, false);
                    pts.push((x, y));
                }
                PathSeg::L(x, y) => pts.push((x, y)),
                PathSeg::C(_, _, _, _, x, y) | PathSeg::Q(_, _, x, y) => {
                    straight = false;
                    pts.push((x, y));
                }
                PathSeg::Z => {
                    if let Some(p) = pts.first().copied() {
                        pts.push(p);
                    }
                    flush(&mut pts, &mut straight, true);
                }
            }
        }
        flush(&mut pts, &mut straight, false);
    }

    /// Lines and fills among a page's objects.
    pub(crate) fn of<'a>(objs: impl Iterator<Item = (&'a PageObject, &'a [Command])>) -> Self {
        let mut out = Self::default();
        for (o, cmds) in objs {
            if o.kind != ObjectKind::Path || out.h.len() + out.v.len() > MOST {
                continue;
            }
            for c in cmds {
                match c {
                    Command::Line { x1, y1, x2, y2, .. } => out.line((*x1, *y1), (*x2, *y2)),
                    Command::FillRect { x, y, w, h, color } => {
                        let c = (color.3 > 0).then_some([color.0, color.1, color.2]);
                        out.area([*x, *y, x + w, y + h], c, false);
                    }
                    Command::Path { segs, fill, stroke } => {
                        out.path(segs, solid(fill.as_ref()), stroke.is_some());
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// Fill behind box `b` that is not white: the smallest one.
    pub(crate) fn behind(&self, b: [f32; 4]) -> Option<[u8; 3]> {
        let c = (f32::midpoint(b[0], b[2]), f32::midpoint(b[1], b[3]));
        let on = self
            .fills
            .iter()
            .filter(|(f, _)| f[0] <= c.0 && c.0 <= f[2] && f[1] <= c.1 && c.1 <= f[3]);
        let size = |f: &[f32; 4]| (f[2] - f[0]) * (f[3] - f[1]);
        on.min_by(|a, b| size(&a.0).total_cmp(&size(&b.0)))
            .map(|x| x.1)
            .filter(|c| *c != [255; 3])
    }

    /// Grids of at least two cells the lines form, the smallest first.
    pub(crate) fn grids(&self) -> Vec<Grid> {
        let (nh, n) = (self.h.len(), self.h.len() + self.v.len());
        if n > MOST {
            return Vec::new();
        }
        let mut root: Vec<usize> = (0..n).collect();
        fn find(root: &mut [usize], mut i: usize) -> usize {
            while root[i] != i {
                root[i] = root[root[i]];
                i = root[i];
            }
            i
        }
        for (i, h) in self.h.iter().enumerate() {
            for (j, v) in self.v.iter().enumerate() {
                let meets = v[0] >= h[0] - NEAR
                    && v[0] <= h[1] + NEAR
                    && h[2] >= v[1] - NEAR
                    && h[2] <= v[2] + NEAR;
                if meets {
                    let (a, b) = (find(&mut root, i), find(&mut root, nh + j));
                    root[a] = b;
                }
            }
        }
        let mut groups: std::collections::BTreeMap<usize, (Vec<usize>, Vec<usize>)> =
            std::collections::BTreeMap::new();
        for i in 0..n {
            let r = find(&mut root, i);
            let g = groups.entry(r).or_default();
            if i < nh {
                g.0.push(i);
            } else {
                g.1.push(i - nh);
            }
        }
        let mut out: Vec<Grid> = groups
            .into_values()
            .filter_map(|(h, v)| {
                let h: Vec<[f32; 3]> = h.into_iter().map(|i| self.h[i]).collect();
                let v: Vec<[f32; 3]> = v.into_iter().map(|i| self.v[i]).collect();
                grid(&h, &v)
            })
            .collect();
        let size = |g: &Grid| {
            let b = g.bbox();
            (b[2] - b[0]) * (b[3] - b[1])
        };
        out.sort_by(|a, b| size(a).total_cmp(&size(b)));
        out
    }
}

fn clusters(mut v: Vec<f32>) -> Vec<f32> {
    v.sort_by(f32::total_cmp);
    let mut out: Vec<(f32, f32, u16)> = Vec::new();
    for x in v {
        match out.last_mut() {
            Some(l) if x - l.1 <= NEAR => {
                l.0 += x;
                l.1 = x;
                l.2 = l.2.saturating_add(1);
            }
            _ => out.push((x, x, 1)),
        }
    }
    out.iter().map(|l| l.0 / f32::from(l.2)).collect()
}

fn grid(h: &[[f32; 3]], v: &[[f32; 3]]) -> Option<Grid> {
    let xs = clusters(v.iter().map(|l| l[0]).collect());
    let ys = clusters(h.iter().map(|l| l[2]).collect());
    let (c, r) = (
        xs.len().checked_sub(1).filter(|c| *c > 0)?,
        ys.len().checked_sub(1).filter(|r| *r > 0)?,
    );
    if c * r < 2 || c > 100 || r > 1000 {
        return None;
    }
    // A line between two neighbours, looked for at the middle of their common side.
    let right = |k: usize, row: usize| {
        let y = f32::midpoint(ys[row], ys[row + 1]);
        v.iter()
            .any(|l| (l[0] - xs[k]).abs() <= NEAR && l[1] <= y && y <= l[2])
    };
    let below = |col: usize, k: usize| {
        let x = f32::midpoint(xs[col], xs[col + 1]);
        h.iter()
            .any(|l| (l[2] - ys[k]).abs() <= NEAR && l[0] <= x && x <= l[1])
    };
    let mut spans = vec![(1, 1); c * r];
    let mut taken = vec![false; c * r];
    for k in 0..c * r {
        if taken[k] {
            spans[k] = (0, 0);
            continue;
        }
        let (col, row) = (k % c, k / c);
        let mut w = 1;
        while col + w < c && !taken[row * c + col + w] && !right(col + w, row) {
            w += 1;
        }
        let mut t = 1;
        while row + t < r && (col..col + w).all(|x| !below(x, row + t)) {
            t += 1;
        }
        for y in row..row + t {
            for x in col..col + w {
                taken[y * c + x] = true;
            }
        }
        spans[k] = (w, t);
    }
    Some(Grid { xs, ys, spans })
}

/// The order boxes are read in: whole columns one after the other where white space separates
/// them, otherwise from top to bottom.
pub(crate) fn reading_order(boxes: &[[f32; 4]], em: f32) -> Vec<usize> {
    let mut out = Vec::with_capacity(boxes.len());
    let all: Vec<usize> = (0..boxes.len()).collect();
    cut(boxes, all, em.max(6.0), 0, &mut out);
    out
}

/// A vertical strip of white with at least `least` boxes on both sides.
fn gutter(boxes: &[[f32; 4]], idx: &[usize], em: f32, least: usize) -> Option<f32> {
    let mut by: Vec<[f32; 4]> = idx.iter().map(|i| boxes[*i]).collect();
    by.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut best: Option<(f32, f32)> = None;
    let mut right = f32::NEG_INFINITY;
    for (k, b) in by.iter().enumerate() {
        let gap = b[0] - right;
        if k >= least && by.len() - k >= least && gap >= 1.2 * em {
            // The two sides stand beside each other, not one below the other.
            let side = |s: &[[f32; 4]]| {
                let top = s.iter().map(|b| b[1]).fold(f32::INFINITY, f32::min);
                let end = s.iter().map(|b| b[3]).fold(f32::NEG_INFINITY, f32::max);
                (top, end)
            };
            let (l, r) = (side(&by[..k]), side(&by[k..]));
            let common = l.1.min(r.1) - l.0.max(r.0);
            let beside = common > 0.4 * (l.1 - l.0).min(r.1 - r.0);
            if beside && best.is_none_or(|x| gap > x.0) {
                best = Some((gap, f32::midpoint(right, b[0])));
            }
        }
        right = right.max(b[2]);
    }
    best.map(|x| x.1)
}

fn cut(boxes: &[[f32; 4]], mut idx: Vec<usize>, em: f32, depth: usize, out: &mut Vec<usize>) {
    if idx.len() < 2 || depth > 40 {
        idx.sort_by(|a, b| boxes[*a][1].total_cmp(&boxes[*b][1]));
        out.extend(idx);
        return;
    }
    if let Some(x) = gutter(boxes, &idx, em, 3) {
        let (l, r) = idx.into_iter().partition(|i| boxes[*i][2] <= x);
        cut(boxes, l, em, depth + 1, out);
        cut(boxes, r, em, depth + 1, out);
        return;
    }
    // Rows that share no height.
    idx.sort_by(|a, b| boxes[*a][1].total_cmp(&boxes[*b][1]));
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut end = f32::NEG_INFINITY;
    for i in idx {
        let b = boxes[i];
        // Lines of tight text overlap a little.
        let slack = 0.3 * (b[3] - b[1]).min(em);
        if b[1] >= end - slack || rows.is_empty() {
            rows.push(vec![i]);
        } else if let Some(r) = rows.last_mut() {
            r.push(i);
        }
        end = end.max(b[3]);
    }
    if rows.len() == 1 {
        let mut r = rows.remove(0);
        r.sort_by(|a, b| boxes[*a][0].total_cmp(&boxes[*b][0]));
        out.extend(r);
        return;
    }
    let mut k = 0;
    while k < rows.len() {
        // The longest run of rows from here with a gutter through all of them.
        let mut best = k;
        let mut set = rows[k].clone();
        let mut misses = 0;
        for (j, row) in rows.iter().enumerate().skip(k + 1).take(400) {
            set.extend(row);
            if gutter(boxes, &set, em, 3).is_some() {
                best = j;
                misses = 0;
            } else {
                misses += 1;
                if misses > 6 {
                    break;
                }
            }
        }
        // A heading above the columns is not a part of the left one.
        let columns = best > k && gutter(boxes, &rows[k..=best].concat(), em, 3).is_some();
        if columns
            && !(rows[k].len() == 1 && k + 1 < best && {
                let rest = rows[k + 1..=best].concat();
                gutter(boxes, &rest, em, 3).is_some()
            })
        {
            cut(boxes, rows[k..=best].concat(), em, depth + 1, out);
            k = best + 1;
        } else {
            let mut r = rows[k].clone();
            r.sort_by(|a, b| boxes[*a][0].total_cmp(&boxes[*b][0]));
            out.extend(r);
            k += 1;
        }
    }
}
