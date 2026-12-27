//! Trees: the organisation chart with its branches (ECMA-376 Part 1, §21.4.7 `dgm:hierBranch`) and
//! the table of a hierarchy. Widths count in half places: a box without anything below it takes two.

use super::{count_nodes, Branch, DiagramNode, Layout, Out, Role, Spec, PALETTE};

/// A box takes one place across.
const PLACE: usize = 2;

fn others(n: &DiagramNode) -> impl Iterator<Item = &DiagramNode> {
    n.children.iter().filter(|c| !c.assistant)
}

fn assistants(n: &DiagramNode) -> usize {
    n.children.iter().filter(|c| c.assistant).count()
}

/// Rows of the assistants: two in each, beside the line down from their parent.
fn rows(n: &DiagramNode) -> usize {
    assistants(n).div_ceil(2)
}

/// How a node's children hang; without any there is nothing to hang.
fn branch(n: &DiagramNode) -> Branch {
    if others(n).next().is_none() {
        Branch::Standard
    } else {
        n.branch
    }
}

/// Half places left and right of the line down from `n`, for children hanging beside it.
fn sides(n: &DiagramNode) -> (usize, usize) {
    let widest = |every: usize, from: usize| {
        let of = others(n).skip(from).step_by(every).map(width).max();
        // Half of the parent's own box at least.
        of.unwrap_or(1)
    };
    // An assistant needs a half place on each side of the line.
    let least = if assistants(n) > 0 { PLACE } else { 1 };
    let (left, right) = match branch(n) {
        Branch::Left => (widest(1, 0), 1),
        Branch::Right => (1, widest(1, 0)),
        Branch::Both => (widest(2, 0), widest(2, 1)),
        Branch::Standard => (1, 1),
    };
    (left.max(least), right.max(least))
}

/// Half places the sub-tree of `n` takes across.
fn width(n: &DiagramNode) -> usize {
    if branch(n) != Branch::Standard {
        let (left, right) = sides(n);
        return left + right;
    }
    let own = others(n).map(width).sum::<usize>().max(PLACE);
    if assistants(n) > 0 {
        own.max(2 * PLACE)
    } else {
        own
    }
}

/// Levels the sub-tree of `n` takes along.
fn depth(n: &DiagramNode) -> usize {
    let mut each = others(n).map(depth);
    let below = match branch(n) {
        Branch::Standard => each.max().unwrap_or(0),
        Branch::Left | Branch::Right => each.sum(),
        Branch::Both => {
            let mut sum = 0;
            while let Some(a) = each.next() {
                sum += a.max(each.next().unwrap_or(0));
            }
            sum
        }
    };
    1 + rows(n) + below
}

/// Sizes of the places and boxes, EMU; `flip`: the tree lies on its side, root on the left.
struct Grid {
    /// Two places.
    pair: i64,
    along: i64,
    bw: i64,
    bh: i64,
    flip: bool,
}

impl Grid {
    fn half(&self, n: usize) -> i64 {
        n as i64 * self.pair / 4
    }

    fn line(&self, out: &mut Out<'_>, x1: i64, y1: i64, x2: i64, y2: i64) {
        if self.flip {
            out.line(y1, x1, y2, x2);
        } else {
            out.line(x1, y1, x2, y2);
        }
    }

    /// The box of a node with its middle at `cx`, on level `row`.
    fn node(
        &self,
        out: &mut Out<'_>,
        text: &[String],
        (cx, row): (i64, i64),
        color: &str,
        role: Role,
    ) {
        let y = row * self.along + (self.along - self.bh) / 2;
        let (x, w, h) = (cx - self.bw / 2, self.bw, self.bh);
        out.shape(&Spec {
            rect: if self.flip {
                (y, x, h, w)
            } else {
                (x, y, w, h)
            },
            prst: "roundRect",
            fill: Some(color),
            alpha: 100_000,
            text,
            color: "FFFFFF",
            rot: 0,
            outline: None,
            role,
            blip: None,
        });
    }

    /// Draws the sub-tree of `n` from `x0` on; answers the middle of its box. `level`: how deep the
    /// node is, `row`: the level it is drawn on.
    fn place(
        &self,
        out: &mut Out<'_>,
        n: &DiagramNode,
        (x0, row): (i64, i64),
        level: usize,
        (color, top): (&str, usize),
    ) -> i64 {
        let how = branch(n);
        let cx = if how == Branch::Standard {
            x0 + self.half(width(n))
        } else {
            x0 + self.pair * sides(n).0 as i64 / 2
        };
        let y = row * self.along + (self.along - self.bh) / 2;
        // Reading order: the node, then each child with its sub-tree, in order.
        let me = out.pre;
        self.node(out, &n.text, (cx, row), color, Role::Tree(top, level, me));
        let own = others(n).map(width).sum::<usize>().max(PLACE);
        // Children side by side are centred under the node when it needs more room.
        let mut leaf = x0 + self.half(width(n).saturating_sub(own));
        let mut below = row + 1 + rows(n) as i64;
        let first = below;
        let mut centres = Vec::new();
        let mut next = me + 1;
        let (mut k, mut hung, mut tall) = (0, 0, 0);
        let mut trunk = y + self.bh;
        for c in &n.children {
            out.pre = next;
            if c.assistant {
                // Left of the line, then right; a row per pair.
                let at = row + 1 + (k / 2) as i64;
                let side = if k % 2 == 0 { -1 } else { 1 };
                let ax = cx + side * self.pair / 2;
                let role = Role::Tree(top, level + 1, next);
                self.node(out, &c.text, (ax, at), color, role);
                let mid = at * self.along + self.along / 2;
                self.line(out, cx, mid, ax - side * self.bw / 2, mid);
                trunk = trunk.max(mid);
                k += 1;
            } else if how == Branch::Standard {
                centres.push(self.place(out, c, (leaf, first), level + 1, (color, top)));
                leaf += self.pair * width(c) as i64 / 2;
            } else {
                let left = how == Branch::Left || (how == Branch::Both && hung % 2 == 0);
                let from = if left {
                    cx - self.pair * width(c) as i64 / 2
                } else {
                    cx
                };
                let at = self.place(out, c, (from, below), level + 1, (color, top));
                let mid = below * self.along + self.along / 2;
                let side = if left { 1 } else { -1 };
                self.line(out, cx, mid, at + side * self.bw / 2, mid);
                trunk = trunk.max(mid);
                tall = tall.max(depth(c) as i64);
                hung += 1;
                if how != Branch::Both || hung % 2 == 0 {
                    below += tall;
                    tall = 0;
                }
            }
            next += 1 + count_nodes(&c.children);
        }
        out.pre = next;
        if trunk > y + self.bh && centres.is_empty() {
            // The line down ends at the last of those beside it.
            self.line(out, cx, y + self.bh, cx, trunk);
        }
        if let (Some(&a), Some(&b)) = (centres.first(), centres.last()) {
            // Elbow connectors: down from the parent, across, down into each child.
            let mid = first * self.along;
            self.line(out, cx, y + self.bh, cx, mid);
            if a != b || a != cx {
                self.line(out, a.min(cx), mid, b.max(cx), mid);
            }
            let child = mid + (self.along - self.bh) / 2;
            for c in centres {
                self.line(out, c, mid, c, child);
            }
        }
        cx
    }
}

/// The tree, root on top or (`hierarchyHorizontal`) on the left; a parent over its children.
pub(super) fn chart(out: &mut Out<'_>, nodes: &[DiagramNode], layout: Layout, w: i64, h: i64) {
    let flip = layout == Layout::HierarchyHorizontal;
    let (across, along) = if flip { (h, w) } else { (w, h) };
    let total: usize = nodes.iter().map(width).sum();
    let levels = nodes.iter().map(depth).max().unwrap_or(1) as i64;
    let pair = across * PLACE as i64 / total.max(1) as i64;
    let along = along / levels;
    let grid = Grid {
        pair,
        along,
        bw: pair * 8 / 10,
        bh: along * 6 / 10,
        flip,
    };
    let mut x = 0;
    for (i, node) in nodes.iter().enumerate() {
        let color = PALETTE[i % PALETTE.len()];
        grid.place(out, node, (x, 0), 0, (color, i));
        x += pair * width(node) as i64 / 2;
    }
}

/// A table: each node a bar over the bars of its children.
pub(super) fn table(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    fn cells(n: &DiagramNode) -> usize {
        n.children.iter().map(cells).sum::<usize>().max(1)
    }
    fn deep(n: &DiagramNode) -> usize {
        1 + n.children.iter().map(deep).max().unwrap_or(0)
    }
    fn bar(
        out: &mut Out<'_>,
        n: &DiagramNode,
        (x, level): (i64, usize),
        (cell, row): (i64, i64),
        (color, top): (&str, usize),
    ) {
        let wide = cell * cells(n) as i64;
        let (gx, gy) = (cell / 24, row / 16);
        let me = out.pre;
        out.shape(&Spec {
            rect: (x + gx, level as i64 * row + gy, wide - 2 * gx, row - 2 * gy),
            prst: "roundRect",
            fill: Some(color),
            alpha: 100_000,
            text: &n.text,
            color: "FFFFFF",
            rot: 0,
            outline: None,
            role: Role::Tree(top, level, me),
            blip: None,
        });
        out.pre += 1;
        let mut at = x;
        for c in &n.children {
            bar(out, c, (at, level + 1), (cell, row), (color, top));
            at += cell * cells(c) as i64;
        }
    }
    let total: usize = nodes.iter().map(cells).sum();
    let levels = nodes.iter().map(deep).max().unwrap_or(1);
    let size = (w / total.max(1) as i64, h / levels as i64);
    let mut x = 0;
    for (i, n) in nodes.iter().enumerate() {
        bar(out, n, (x, 0), size, (PALETTE[i % PALETTE.len()], i));
        x += size.0 * cells(n) as i64;
    }
}
