//! Pictures, shapes, groups and charts over copied and cut cells (ECMA-376 Part 1, §20.5.2.33
//! `twoCellAnchor`). Measured on the reference: an object over any of the cells goes with them,
//! as far from its cell as before, once also when the cells are repeated; one that does not
//! move with cells (§20.5.3.2 ST_EditAs `absolute`) stays; one that is sized with cells
//! stretches over the new ones.

use super::cmd::Recalc;
use super::shape_arrange::{place_chart, Picks};
use super::shapes_copy::Copied;
use super::SheetEngine;
use crate::Result;
use bo_model::sheet::{CellRange, CellRef, ChartAnchor, ControlPlacement};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::shapes::{chart_box, place_shape, shape_box};

/// A point of the sheet by the cell under it.
#[derive(Debug, Clone, Copy)]
struct Spot {
    row: u32,
    col: u32,
    x: f64,
    y: f64,
}

impl Spot {
    fn of(g: &SheetGeometry, x: f64, y: f64) -> Spot {
        let c = g.hit_test(x, y);
        Spot {
            row: c.row,
            col: c.col,
            x: x - g.col_x(c.col),
            y: y - g.row_y(c.row),
        }
    }

    /// The same place `by` rows and columns further; the edge of the sheet stops it.
    fn at(&self, g: &SheetGeometry, by: (i64, i64)) -> (f64, f64) {
        let cell = |v: u32, d: i64| u32::try_from(i64::from(v) + d).ok();
        let x = cell(self.col, by.1).map_or(0.0, |c| g.col_x(c) + self.x.min(g.col_width(c)));
        let y = cell(self.row, by.0).map_or(0.0, |r| g.row_y(r) + self.y.min(g.row_height(r)));
        (x, y)
    }
}

/// An object over the cells.
#[derive(Debug)]
struct Over {
    index: usize,
    chart: bool,
    start: Spot,
    /// Its other corner when it is sized with the cells.
    end: Option<Spot>,
    size: (f64, f64),
}

/// The objects over the cells of a copy, before the cells are pasted.
#[derive(Debug, Default)]
pub(super) struct Objects {
    from: usize,
    first: CellRef,
    list: Vec<Over>,
}

impl Objects {
    /// Places of the shapes and of the charts in the lists of their sheet.
    fn indexes(&self) -> (Vec<usize>, Vec<usize>) {
        let of = |chart: bool| {
            let own = self.list.iter().filter(|o| o.chart == chart);
            own.map(|o| o.index).collect()
        };
        (of(false), of(true))
    }
}

impl SheetEngine {
    /// The objects that go with the cells `range` of `sheet`.
    pub(super) fn objects_over(&mut self, sheet: usize, range: CellRange) -> Result<Objects> {
        let ws = self.sheet(sheet)?;
        if ws.shape_groups.is_empty() && ws.charts.is_empty() {
            return Ok(Objects::default());
        }
        let g = self.geometry(sheet)?.clone();
        let ws = self.sheet(sheet)?;
        let end = |r: u32, c: u32| (g.col_x(c) + g.col_width(c), g.row_y(r) + g.row_height(r));
        let (left, top) = (g.col_x(range.first.col), g.row_y(range.first.row));
        let (right, bottom) = end(range.last.row, range.last.col);
        let over = |index: usize, chart: bool, sized: bool, r: Rect| {
            // Lines have no height or no width; a border on the edge of a cell is not over it.
            let hit = |a: f64, n: f64, lo: f64, hi: f64| a + n.max(1.0) > lo + 0.5 && a < hi - 0.5;
            (hit(r.x, r.w, left, right) && hit(r.y, r.h, top, bottom)).then(|| Over {
                index,
                chart,
                start: Spot::of(&g, r.x, r.y),
                end: sized.then(|| Spot::of(&g, r.x + r.w, r.y + r.h)),
                size: (r.w, r.h),
            })
        };
        let shapes = ws.shape_groups.iter().enumerate().filter_map(|(i, s)| {
            let sized = s.placement == ControlPlacement::MoveAndSize && s.ext.is_none();
            (s.placement != ControlPlacement::Fixed)
                .then(|| over(i, false, sized, shape_box(s, &g)))
                .flatten()
        });
        let charts = ws.charts.iter().enumerate().filter_map(|(i, c)| {
            (c.in_group.is_none() && c.anchor != ChartAnchor::Absolute)
                .then(|| over(i, true, c.anchor == ChartAnchor::TwoCell, chart_box(c, &g)))
                .flatten()
        });
        let list = shapes.chain(charts).collect();
        Ok(Objects {
            from: sheet,
            first: range.first,
            list,
        })
    }

    /// Copies of them where they are.
    pub(super) fn objects_data(&mut self, sheet: usize, objects: &Objects) -> Result<Vec<Copied>> {
        if objects.list.is_empty() {
            return Ok(Vec::new());
        }
        let (shapes, charts) = objects.indexes();
        let picks = Picks {
            shapes: &shapes,
            charts: &charts,
        };
        self.copies_at(sheet, picks, |_, _| None)
    }

    /// The objects go to the cells pasted at `to`; `cut`: they leave their place.
    pub(super) fn paste_objects(
        &mut self,
        sheet: usize,
        to: CellRef,
        objects: &Objects,
        cut: bool,
    ) -> Result<()> {
        if objects.list.is_empty() {
            return Ok(());
        }
        let geom = self.geometry(sheet)?.clone();
        let by = (
            i64::from(to.row) - i64::from(objects.first.row),
            i64::from(to.col) - i64::from(objects.first.col),
        );
        let place = |o: &Over| {
            let (x, y) = o.start.at(&geom, by);
            let (w, h) = o.end.map_or(o.size, |e| {
                let (right, bottom) = e.at(&geom, by);
                ((right - x).max(0.0), (bottom - y).max(0.0))
            });
            Rect { x, y, w, h }
        };
        if cut && objects.from == sheet {
            self.edit(sheet, Recalc::No, |wb, _| {
                for o in &objects.list {
                    if o.chart {
                        place_chart(wb, sheet, o.index, &geom, place(o))?;
                    } else if let Some(g) = wb.sheets[sheet].shape_groups.get_mut(o.index) {
                        place_shape(g, &geom, place(o));
                    }
                }
                Ok(())
            })?;
            return Ok(());
        }
        let (shapes, charts) = objects.indexes();
        let picks = Picks {
            shapes: &shapes,
            charts: &charts,
        };
        let copies: Vec<Copied> = self.copies_at(objects.from, picks, |chart, index| {
            let own = |o: &&Over| o.chart == chart && o.index == index;
            objects.list.iter().find(own).map(place)
        })?;
        self.put_copies(sheet, &copies)?;
        if cut {
            self.delete_shapes(objects.from, picks)?;
        }
        Ok(())
    }
}
