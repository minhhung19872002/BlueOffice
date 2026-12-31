//! Where the pictures, shapes and groups of a sheet are: the box of a drawing anchor
//! (ECMA-376 Part 1, §20.5.2.33 twoCellAnchor, §20.5.2.24 oneCellAnchor, §20.5.2.1
//! absoluteAnchor) in points of the sheet, and the anchor of a box.

use crate::geometry::{Rect, SheetGeometry, SheetMetrics};
use crate::shift::AnchorMode;
use crate::viewport::right_to_left;
use bo_model::sheet::{
    CellRef, Chart, ChartAnchor, ControlAnchor, ControlPlacement, SheetShapeGroup, Worksheet,
};

/// EMU per point (§20.1.2.1).
const EMU: f64 = 12_700.0;
/// Rows and columns covered by an object whose anchor has no end and no size.
const DEFAULT_CELLS: (u32, u32) = (10, 6);

#[allow(clippy::cast_precision_loss)]
fn pt(emu: i64) -> f64 {
    emu as f64 / EMU
}

#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f64) -> i64 {
    (pt * EMU).round() as i64
}

/// Point of the sheet a marker is at; an offset never leaves its cell (§20.5.2.15 from).
#[must_use]
pub fn marker(geom: &SheetGeometry, c: CellRef, off: (i64, i64)) -> (f64, f64) {
    (
        geom.col_x(c.col)
            + (pt(off.0) * geom.stretch(c.col)).clamp(0.0, geom.col_width(c.col).max(0.0)),
        geom.row_y(c.row)
            + (pt(off.1) * geom.stretch_row(c.row)).clamp(0.0, geom.row_height(c.row).max(0.0)),
    )
}

/// Points two positions are the same within: distances of a drag come in thousandths.
const EDGE: f64 = 1e-3;

/// The marker of a point of the sheet.
fn marker_at(geom: &SheetGeometry, x: f64, y: f64) -> (CellRef, (i64, i64)) {
    let (x, y) = (x.max(0.0), y.max(0.0));
    // On a line between two cells it is of the second one, whatever the sum of the sizes before
    // is rounded to.
    let c = geom.hit_test(x + EDGE, y + EDGE);
    let across = (x - geom.col_x(c.col)) / geom.stretch(c.col).max(f64::EPSILON);
    let down = (y - geom.row_y(c.row)) / geom.stretch_row(c.row).max(f64::EPSILON);
    let off = (emu(across), emu(down));
    (c, (off.0.max(0), off.1.max(0)))
}

/// The box of `g` in points of the sheet.
#[must_use]
pub fn shape_box(g: &SheetShapeGroup, geom: &SheetGeometry) -> Rect {
    if let Some((cx, cy)) = g.ext {
        // An absolute anchor counts from the sheet's corner, over any cell.
        let (x, y) = if g.placement == ControlPlacement::Fixed {
            (pt(g.from_off.0), pt(g.from_off.1))
        } else {
            marker(geom, g.from, g.from_off)
        };
        return Rect {
            x,
            y,
            w: pt(cx).max(0.0),
            h: pt(cy).max(0.0),
        };
    }
    let (x, y) = marker(geom, g.from, g.from_off);
    let (to, to_off) = match g.to {
        Some(to) => (to, g.to_off),
        None => (
            CellRef::new(
                g.from.row.saturating_add(DEFAULT_CELLS.0),
                g.from.col.saturating_add(DEFAULT_CELLS.1),
            ),
            (0, 0),
        ),
    };
    let (x1, y1) = marker(geom, to, to_off);
    Rect {
        x,
        y,
        w: (x1 - x).max(0.0),
        h: (y1 - y).max(0.0),
    }
}

/// Put `g` at the box `r`, keeping the kind of its anchor.
pub fn place_shape(g: &mut SheetShapeGroup, geom: &SheetGeometry, r: Rect) {
    let (x, y) = (r.x.max(0.0), r.y.max(0.0));
    if g.ext.is_some() {
        g.ext = Some((emu(r.w), emu(r.h)));
        if g.placement == ControlPlacement::Fixed {
            g.from_off = (emu(x), emu(y));
        } else {
            (g.from, g.from_off) = marker_at(geom, x, y);
        }
        return;
    }
    (g.from, g.from_off) = marker_at(geom, x, y);
    let (to, to_off) = marker_at(geom, x + r.w, y + r.h);
    g.to = Some(to);
    g.to_off = to_off;
}

/// The box of a chart in points of the sheet.
#[must_use]
pub fn chart_box(c: &Chart, geom: &SheetGeometry) -> Rect {
    let (x, y) = match (c.anchor, c.pos) {
        (ChartAnchor::Absolute, Some((x, y))) => (pt(x), pt(y)),
        _ => marker(geom, c.from, c.from_off),
    };
    if let (true, Some((cx, cy))) = (c.anchor != ChartAnchor::TwoCell, c.ext) {
        let (w, h) = (pt(cx).max(0.0), pt(cy).max(0.0));
        return Rect { x, y, w, h };
    }
    let (to, off) = match c.to {
        Some(to) => (to, c.to_off),
        None => (
            CellRef::new(c.from.row.saturating_add(15), c.from.col.saturating_add(8)),
            (0, 0),
        ),
    };
    let (x1, y1) = marker(geom, to, off);
    Rect {
        x,
        y,
        w: (x1 - x).max(0.0),
        h: (y1 - y).max(0.0),
    }
}

/// The box of a chart of `ws` in points of the sheet, also in a group.
#[must_use]
pub fn chart_rect(ws: &Worksheet, c: &Chart, geom: &SheetGeometry) -> Rect {
    let group = c.in_group.as_ref().and_then(|at| {
        let g = ws.shape_groups.iter().find(|g| g.key == at.key)?;
        Some((shape_box(g, geom), at.rect))
    });
    group.map_or_else(
        || chart_box(c, geom),
        |(b, [x, y, w, h])| Rect {
            // What is in a group keeps its place on a sheet that runs from the right.
            x: b.x + if right_to_left(ws) { 1.0 - x - w } else { x } * b.w,
            y: b.y + y * b.h,
            w: w * b.w,
            h: h * b.h,
        },
    )
}

/// A marker: the cell and the offset into it (EMU).
pub type Marker = (CellRef, (i64, i64));

/// The markers of the corners of `r`.
#[must_use]
pub fn markers_of(geom: &SheetGeometry, r: Rect) -> (Marker, Marker) {
    let (x, y) = (r.x.max(0.0), r.y.max(0.0));
    (marker_at(geom, x, y), marker_at(geom, x + r.w, y + r.h))
}

/// `r` in EMU: `(x, y, cx, cy)`.
#[must_use]
pub fn rect_emu(r: Rect) -> (i64, i64, i64, i64) {
    (emu(r.x.max(0.0)), emu(r.y.max(0.0)), emu(r.w), emu(r.h))
}

/// `g` after rows or columns were inserted or deleted (§20.5.3.2 ST_EditAs).
pub(crate) fn shift_shape(g: &mut SheetShapeGroup, m: crate::shift::RefShift) {
    let mode = match g.placement {
        ControlPlacement::Move => AnchorMode::Move,
        ControlPlacement::MoveAndSize => AnchorMode::MoveAndSize,
        ControlPlacement::Fixed => AnchorMode::Fixed,
    };
    let a = m.anchor(
        &ControlAnchor {
            from: g.from,
            from_off: g.from_off,
            to: g.to.unwrap_or(g.from),
            to_off: g.to_off,
        },
        mode,
    );
    (g.from, g.from_off, g.to_off) = (a.from, a.from_off, a.to_off);
    g.to = g.to.map(|_| a.to);
}

/// Run `change` (row heights, column widths, hidden rows) on `ws`; objects that move but do not
/// size with cells keep their size (§20.5.3.2 `oneCell`), those that do neither their place too.
pub fn keeping_sizes(
    ws: &mut Worksheet,
    metrics: SheetMetrics,
    change: impl FnOnce(&mut Worksheet),
) {
    let fixed =
        |g: &SheetShapeGroup| g.ext.is_none() && g.placement != ControlPlacement::MoveAndSize;
    if !ws.shape_groups.iter().any(fixed) {
        change(ws);
        return;
    }
    let before = SheetGeometry::with_metrics(ws, metrics);
    let boxes: Vec<_> = ws
        .shape_groups
        .iter()
        .map(|g| shape_box(g, &before))
        .collect();
    change(ws);
    let after = SheetGeometry::with_metrics(ws, metrics);
    for (g, b) in ws.shape_groups.iter_mut().zip(boxes) {
        if !fixed(g) {
            continue;
        }
        let r = if g.placement == ControlPlacement::Fixed {
            b
        } else {
            let (x, y) = marker(&after, g.from, g.from_off);
            Rect { x, y, ..b }
        };
        let (to, to_off) = marker_at(&after, r.x + r.w, r.y + r.h);
        if g.placement == ControlPlacement::Fixed {
            (g.from, g.from_off) = marker_at(&after, r.x, r.y);
        }
        g.to = Some(to);
        g.to_off = to_off;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shift::RefShift;

    fn metrics() -> SheetMetrics {
        SheetMetrics::from_styles(
            &bo_model::sheet::Stylesheet::default(),
            &mut bo_text::FontManager::new(),
        )
    }

    fn near(a: Rect, b: Rect) {
        for (a, b) in [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)] {
            assert!((a - b).abs() < 0.01, "{a} {b}");
        }
    }

    #[test]
    fn every_kind_of_anchor_gives_back_the_box_it_was_put_at() {
        let ws = Worksheet::new("S");
        let geom = SheetGeometry::with_metrics(&ws, metrics());
        let r = Rect {
            x: 71.5,
            y: 33.25,
            w: 120.0,
            h: 48.5,
        };
        for (ext, placement) in [
            (None, ControlPlacement::MoveAndSize),
            (Some((1, 1)), ControlPlacement::Move),
            (Some((1, 1)), ControlPlacement::Fixed),
        ] {
            let mut g = SheetShapeGroup {
                ext,
                placement,
                ..SheetShapeGroup::default()
            };
            place_shape(&mut g, &geom, r);
            near(shape_box(&g, &geom), r);
        }
        // An offset larger than the cell ends at the cell's edge.
        let g = SheetShapeGroup {
            from_off: (i64::MAX, 0),
            to: Some(CellRef::new(3, 4)),
            ..SheetShapeGroup::default()
        };
        assert!((shape_box(&g, &geom).x - geom.col_x(1)).abs() < 0.01);
    }

    /// A corner on the line between two cells belongs to the second one, also when the position
    /// comes out a trace before it.
    #[test]
    fn a_corner_on_a_grid_line_is_of_the_cell_after_it() {
        let geom = SheetGeometry::with_metrics(&Worksheet::new("S"), metrics());
        for less in [0.0, 1e-9, 5e-4] {
            let (x, y) = (geom.col_x(3) - less, geom.row_y(2) - less);
            assert_eq!(marker_at(&geom, x, y), (CellRef::new(2, 3), (0, 0)));
        }
        let (at, off) = marker_at(&geom, geom.col_x(3) - 1.0, geom.row_y(2) - 1.0);
        assert_eq!(at, CellRef::new(1, 2));
        assert!(off.0 > 0 && off.1 > 0);
    }

    #[test]
    fn a_picture_that_only_moves_keeps_its_size() {
        let m = metrics();
        let mut ws = Worksheet::new("S");
        let geom = SheetGeometry::with_metrics(&ws, m);
        let r = Rect {
            x: geom.col_x(1) + 5.0,
            y: geom.row_y(2) + 3.0,
            w: 100.0,
            h: 60.0,
        };
        for placement in [ControlPlacement::Move, ControlPlacement::MoveAndSize] {
            let mut g = SheetShapeGroup {
                placement,
                ..SheetShapeGroup::default()
            };
            place_shape(&mut g, &geom, r);
            ws.shape_groups.push(g);
        }
        keeping_sizes(&mut ws, m, |ws| {
            crate::rowcol::set_col_width(ws, &m, 1, 1, 200.0);
        });
        let wide = SheetGeometry::with_metrics(&ws, m);
        near(shape_box(&ws.shape_groups[0], &wide), r);
        assert!(shape_box(&ws.shape_groups[1], &wide).w > 101.0);
        // Rows above push both down.
        for g in &mut ws.shape_groups {
            shift_shape(g, RefShift::insert_rows(0, 2));
            assert_eq!(g.from.row, 4);
        }
    }
}
