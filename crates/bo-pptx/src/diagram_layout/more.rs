//! Further layouts of the BlueOffice library: columns with a head, rising steps, a line of time,
//! blocks on a ring, a grid below its title, a list on a pyramid, parts that make a result and
//! pictures with their captions on or below them.

use super::{bullets, with_children, DiagramNode, Out, Role, Spec, PALETTE};
use std::f64::consts::{FRAC_PI_2, PI};

const DARK: &str = "1F1F1F";
const LIGHT: &str = "F2F2F2";
const QUIET: &str = "D5DAE1";

/// Columns: the title of each item over a light box with its sub-items.
pub(super) fn list_columns(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let cw = w / nodes.len() as i64;
    let bodies = nodes.iter().any(|n| !n.children.is_empty());
    let head = if bodies { h / 4 } else { h };
    for (i, node) in nodes.iter().enumerate() {
        let (x, bw) = (i as i64 * cw + cw / 24, cw * 11 / 12);
        out.node((x, 0, bw, head), "rect", i, &node.text);
        if bodies {
            out.plain(
                (x, head, bw, h - head),
                "rect",
                Some(LIGHT),
                &bullets(node),
                (DARK, Role::Part(i)),
            );
        }
    }
}

/// Steps rising from the left: each column is taller than the one before.
pub(super) fn process_steps(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as i64;
    let cw = w / n;
    for (i, node) in nodes.iter().enumerate() {
        let k = i as i64;
        let top = (n - 1 - k) * (h * 6 / 10) / n;
        out.node(
            (k * cw + cw / 40, top, cw * 19 / 20, h - top),
            "rect",
            i,
            &with_children(node),
        );
    }
}

/// An arrow along the middle with a mark per item, its text above and below in turn.
pub(super) fn process_timeline(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let band = h / 5;
    out.plain(
        (0, (h - band) / 2, w, band),
        "rightArrow",
        Some(QUIET),
        &[],
        ("000000", Role::Plain),
    );
    // The head of the arrow stays free.
    let cw = (w - band / 2) / nodes.len() as i64;
    let d = (band * 6 / 10).min(cw);
    for (i, node) in nodes.iter().enumerate() {
        let x = i as i64 * cw;
        out.node((x + (cw - d) / 2, (h - d) / 2, d, d), "ellipse", i, &[]);
        let y = if i % 2 == 0 {
            0
        } else {
            i64::midpoint(h, band)
        };
        out.plain(
            (x, y, cw, (h - band) / 2),
            "rect",
            None,
            &with_children(node),
            (DARK, Role::Part(i)),
        );
    }
}

/// Blocks on a ring, the first at the top, clockwise.
pub(super) fn cycle_blocks(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as f64;
    let (fw, fh) = (w as f64, h as f64);
    let share = (7.0 / n).min(1.0);
    let (bw, bh) = (fw * 0.24 * share, fh * 0.2 * share);
    let (rx, ry) = ((fw - bw) / 2.0, (fh - bh) / 2.0);
    out.shape(&Spec {
        rect: (
            (bw / 2.0) as i64,
            (bh / 2.0) as i64,
            (fw - bw) as i64,
            (fh - bh) as i64,
        ),
        prst: "ellipse",
        fill: None,
        alpha: 100_000,
        text: &[],
        color: "000000",
        rot: 0,
        outline: Some("A6A6A6"),
        role: Role::Plain,
        blip: None,
    });
    for (i, node) in nodes.iter().enumerate() {
        let a = 2.0 * PI * i as f64 / n - FRAC_PI_2;
        let (x, y) = (rx + rx * a.cos(), ry + ry * a.sin());
        out.node(
            (x as i64, y as i64, bw as i64, bh as i64),
            "roundRect",
            i,
            &with_children(node),
        );
    }
}

/// The first item as a title over a grid of the others.
pub(super) fn matrix_titled(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let Some((first, rest)) = nodes.split_first() else {
        return;
    };
    let head = if rest.is_empty() { h } else { h / 5 };
    out.node((0, 0, w, head), "rect", 0, &with_children(first));
    let side = ((rest.len() as f64).sqrt().ceil() as i64).max(1);
    let rows = (rest.len() as i64 + side - 1) / side;
    let (gx, gy) = (w / 60, h / 40);
    let (cw, ch) = ((w + gx) / side, (h - head) / rows.max(1));
    for (k, node) in rest.iter().enumerate() {
        let (r, c) = (k as i64 / side, k as i64 % side);
        out.node(
            (c * cw, head + r * ch + gy, cw - gx, ch - gy),
            "rect",
            k + 1,
            &with_children(node),
        );
    }
}

/// A pyramid with the items as a list over its right half.
pub(super) fn pyramid_list(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let base = (w * 7 / 10).min(h * 6 / 5);
    out.plain(
        (0, 0, base, h),
        "triangle",
        Some(QUIET),
        &[],
        ("000000", Role::Plain),
    );
    let x = base / 2;
    let (top, rh) = (h / 10, h * 8 / 10 / nodes.len() as i64);
    for (i, node) in nodes.iter().enumerate() {
        out.node(
            (x, top + i as i64 * rh + rh / 12, w - x, rh * 5 / 6),
            "roundRect",
            i,
            &with_children(node),
        );
    }
}

/// The items before the last below each other, an arrow, and the last as what they make.
pub(super) fn relationship_result(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let Some((last, parts)) = nodes.split_last() else {
        return;
    };
    let d = h.min(w * 45 / 100);
    if parts.is_empty() {
        let at = ((w - d) / 2, (h - d) / 2, d, d);
        out.node(at, "ellipse", 0, &with_children(last));
        return;
    }
    let (pw, rh) = (w * 36 / 100, h / parts.len() as i64);
    for (i, node) in parts.iter().enumerate() {
        out.node(
            (0, i as i64 * rh + rh / 14, pw, rh * 6 / 7),
            "roundRect",
            i,
            &with_children(node),
        );
    }
    let gap = w - pw - d;
    let (aw, ah) = (gap * 7 / 10, (gap * 7 / 10).min(h / 3));
    out.plain(
        (pw + (gap - aw) / 2, (h - ah) / 2, aw, ah),
        "rightArrow",
        Some("A6A6A6"),
        &[],
        ("000000", Role::Arrow(0)),
    );
    out.node(
        (w - d, (h - d) / 2, d, d),
        "ellipse",
        parts.len(),
        &with_children(last),
    );
}

/// A grid of pictures, the caption on a band over the foot of each.
pub(super) fn picture_caption(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let n = nodes.len() as i64;
    let cols = ((n as f64 * w as f64 / h as f64).sqrt().round() as i64).clamp(1, n);
    let rows = (n + cols - 1) / cols;
    let (cw, ch) = (w / cols, h / rows);
    for (i, node) in nodes.iter().enumerate() {
        let (x, y) = (
            i as i64 % cols * cw + cw / 40,
            i as i64 / cols * ch + ch / 40,
        );
        let (bw, bh) = (cw * 19 / 20, ch * 19 / 20);
        out.frame((x, y, bw, bh), "rect", i, node);
        out.shape(&Spec {
            rect: (x, y + bh * 3 / 4, bw, bh / 4),
            prst: "rect",
            fill: Some(PALETTE[i % PALETTE.len()]),
            alpha: 85_000,
            text: &with_children(node),
            color: "FFFFFF",
            rot: 0,
            outline: None,
            role: Role::Node(i),
            blip: None,
        });
    }
}

/// Round pictures in a row, the caption below each.
pub(super) fn picture_circles(out: &mut Out<'_>, nodes: &[DiagramNode], w: i64, h: i64) {
    let cw = w / nodes.len() as i64;
    let d = (cw * 9 / 10).min(h * 65 / 100);
    let text = (h - d).min(d);
    let top = (h - d - text) / 2;
    for (i, node) in nodes.iter().enumerate() {
        let x = i as i64 * cw;
        out.frame((x + (cw - d) / 2, top, d, d), "ellipse", i, node);
        out.plain(
            (x, top + d, cw, text),
            "rect",
            None,
            &with_children(node),
            (DARK, Role::Part(i)),
        );
    }
}
