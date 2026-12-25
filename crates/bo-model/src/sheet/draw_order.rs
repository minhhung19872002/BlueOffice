//! Draw order of the objects on a sheet: in a drawing part the anchors are drawn in document
//! order, the last one on top (ECMA-376 Part 1, §20.5.2.35 wsDr). Each object keeps its place
//! as a number, so moving one leaves the others — also those the model does not know — alone.

use super::Worksheet;
use serde::{Deserialize, Serialize};

/// Distance between the numbers of two neighbouring anchors of a file.
pub const DRAW_ORDER_STEP: i64 = 1 << 20;

/// Kinds of objects over the cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawingKind {
    /// [`Worksheet::shape_groups`].
    ShapeGroup,
    /// [`Worksheet::diagrams`].
    SmartArt,
    /// [`Worksheet::charts`].
    Chart,
    /// [`Worksheet::slicers`].
    Slicer,
    /// [`Worksheet::timelines`].
    Timeline,
}

/// An object over the cells: its kind and its place in the sheet's list of that kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawingRef {
    /// Which list of the sheet.
    pub kind: DrawingKind,
    /// 0-based index in the list.
    pub index: usize,
}

/// Where an object goes in the draw order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DrawingMove {
    /// On top of everything.
    Front,
    /// Above the next object up.
    Forward,
    /// Below the next object down.
    Backward,
    /// Below everything.
    Back,
}

/// A drawing anchor the model does not read (a picture, a connector, a control's shape).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtherDrawing {
    /// `cNvPr@id` (§20.5.2.8), unique in the drawing.
    pub id: u32,
    /// Place in the draw order.
    pub z: i64,
}

impl Worksheet {
    fn drawing_z(&self, r: DrawingRef) -> Option<i64> {
        let i = r.index;
        match r.kind {
            DrawingKind::ShapeGroup => self.shape_groups.get(i)?.z,
            DrawingKind::SmartArt => self.diagrams.get(i)?.z,
            DrawingKind::Chart => self.charts.get(i)?.z,
            DrawingKind::Slicer => self.slicers.get(i)?.z,
            DrawingKind::Timeline => self.timelines.get(i)?.z,
        }
    }

    /// Give object `r` the place `z` in the draw order.
    pub fn set_drawing_z(&mut self, r: DrawingRef, z: i64) {
        let i = r.index;
        let slot = match r.kind {
            DrawingKind::ShapeGroup => self.shape_groups.get_mut(i).map(|x| &mut x.z),
            DrawingKind::SmartArt => self.diagrams.get_mut(i).map(|x| &mut x.z),
            DrawingKind::Chart => self.charts.get_mut(i).map(|x| &mut x.z),
            DrawingKind::Slicer => self.slicers.get_mut(i).map(|x| &mut x.z),
            DrawingKind::Timeline => self.timelines.get_mut(i).map(|x| &mut x.z),
        };
        if let Some(slot) = slot {
            *slot = Some(z);
        }
    }

    /// The objects of the sheet from back to front with their places. One without a place yet
    /// (new, or read from another format) is above those that have one.
    #[must_use]
    pub fn drawings(&self) -> Vec<(DrawingRef, i64)> {
        let lists = [
            (DrawingKind::ShapeGroup, self.shape_groups.len()),
            (DrawingKind::SmartArt, self.diagrams.len()),
            (DrawingKind::Chart, self.charts.len()),
            (DrawingKind::Slicer, self.slicers.len()),
            (DrawingKind::Timeline, self.timelines.len()),
        ];
        let all = lists
            .iter()
            .flat_map(|&(kind, n)| (0..n).map(move |index| DrawingRef { kind, index }))
            // One in a group is drawn with it.
            .filter(|r| {
                r.kind != DrawingKind::Chart
                    || self
                        .charts
                        .get(r.index)
                        .is_some_and(|c| c.in_group.is_none())
            });
        let (mut placed, mut new) = (Vec::new(), Vec::new());
        for r in all {
            match self.drawing_z(r) {
                Some(z) => placed.push((r, z)),
                None => new.push(r),
            }
        }
        placed.sort_by_key(|&(_, z)| z);
        let mut top = placed
            .iter()
            .map(|&(_, z)| z)
            .chain(self.other_drawings.iter().map(|o| o.z))
            .max()
            .unwrap_or(0);
        for r in new {
            top = top.saturating_add(DRAW_ORDER_STEP);
            placed.push((r, top));
        }
        placed
    }

    /// Give every object without a place its own, on top.
    pub fn place_new_drawings(&mut self) {
        for (r, z) in self.drawings() {
            self.set_drawing_z(r, z);
        }
    }

    /// The places of the sheet's objects after moving `r`; `None` when it is not there or
    /// already where it should go.
    #[must_use]
    pub fn moved_drawing(&self, r: DrawingRef, to: DrawingMove) -> Option<Vec<(DrawingRef, i64)>> {
        let mut list = self.drawings();
        let at = list.iter().position(|(x, _)| *x == r)?;
        let z = list[at].1;
        let up = matches!(to, DrawingMove::Front | DrawingMove::Forward);
        // Everything else, also what the model does not know, `true` = further that way.
        let others: Vec<i64> = list
            .iter()
            .enumerate()
            .filter(|&(i, _)| i != at)
            .map(|(_, &(_, z))| z)
            .chain(self.other_drawings.iter().map(|o| o.z))
            .collect();
        let sign = if up { 1 } else { -1 };
        // Objects with the same place are ordered by their position in the list.
        let passed = |v: i64| (v - z) * sign > 0;
        let neighbour = if up {
            list.get(at + 1)
        } else {
            at.checked_sub(1).and_then(|i| list.get(i))
        }
        .copied();
        let end = others.iter().map(|v| v * sign).max()?;
        let to_end = matches!(to, DrawingMove::Front | DrawingMove::Back);
        let new = match neighbour {
            None if !others.iter().any(|&v| passed(v)) => return None,
            Some((n, nz)) if !to_end => {
                // Between the neighbour and what follows it.
                let next = others
                    .iter()
                    .map(|v| (v - nz) * sign)
                    .filter(|&d| d > 0)
                    .min();
                match next {
                    None => nz.saturating_add(sign * DRAW_ORDER_STEP),
                    Some(gap) if gap > 1 && nz != z => nz + sign * (gap / 2),
                    // No number is free there: number all of them again, the two exchanged.
                    Some(_) => {
                        let other = list.iter().position(|(x, _)| *x == n)?;
                        list.swap(at, other);
                        if nz == z {
                            let mut last = i64::MIN;
                            for item in &mut list {
                                item.1 = item.1.max(last.saturating_add(1));
                                last = item.1;
                            }
                        } else {
                            let (a, b) = (list[at].1, list[other].1);
                            list[at].1 = b;
                            list[other].1 = a;
                        }
                        return Some(list);
                    }
                }
            }
            _ => (end * sign).saturating_add(sign * DRAW_ORDER_STEP),
        };
        list[at].1 = new;
        list.sort_by_key(|&(_, z)| z);
        Some(list)
    }

    /// Move object `r` in the draw order; `false` when nothing changes.
    pub fn move_drawing(&mut self, r: DrawingRef, to: DrawingMove) -> bool {
        let Some(list) = self.moved_drawing(r, to) else {
            return false;
        };
        for (r, z) in list {
            self.set_drawing_z(r, z);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Chart, SheetShapeGroup, Slicer};
    use super::*;

    const C: DrawingKind = DrawingKind::Chart;

    fn order(ws: &Worksheet) -> Vec<(DrawingKind, usize)> {
        ws.drawings()
            .iter()
            .map(|(r, _)| (r.kind, r.index))
            .collect()
    }

    fn sheet() -> Worksheet {
        let mut ws = Worksheet::new("S");
        ws.charts = vec![Chart::default(), Chart::default()];
        ws.shape_groups = vec![SheetShapeGroup::default()];
        ws.slicers = vec![Slicer::default()];
        ws
    }

    #[test]
    fn new_objects_are_on_top() {
        let mut ws = sheet();
        let g = (DrawingKind::ShapeGroup, 0);
        let s = (DrawingKind::Slicer, 0);
        assert_eq!(order(&ws), [g, (C, 0), (C, 1), s]);
        ws.place_new_drawings();
        ws.shape_groups.push(SheetShapeGroup::default());
        assert_eq!(order(&ws).last(), Some(&(DrawingKind::ShapeGroup, 1)));
    }

    #[test]
    fn moves_by_one_and_to_the_ends() {
        let mut ws = sheet();
        let c0 = DrawingRef { kind: C, index: 0 };
        let g = (DrawingKind::ShapeGroup, 0);
        let s = (DrawingKind::Slicer, 0);
        assert!(ws.move_drawing(c0, DrawingMove::Forward));
        assert_eq!(order(&ws), [g, (C, 1), (C, 0), s]);
        assert!(ws.move_drawing(c0, DrawingMove::Front));
        assert_eq!(order(&ws), [g, (C, 1), s, (C, 0)]);
        assert!(!ws.move_drawing(c0, DrawingMove::Front));
        assert!(!ws.move_drawing(c0, DrawingMove::Forward));
        assert!(ws.move_drawing(c0, DrawingMove::Backward));
        assert_eq!(order(&ws), [g, (C, 1), (C, 0), s]);
        assert!(ws.move_drawing(c0, DrawingMove::Back));
        assert_eq!(order(&ws), [(C, 0), g, (C, 1), s]);
        assert!(!ws.move_drawing(c0, DrawingMove::Backward));
        assert!(!ws.move_drawing(DrawingRef { kind: C, index: 9 }, DrawingMove::Front));
    }

    #[test]
    fn swaps_when_no_number_is_left_and_survives_many_moves() {
        let mut ws = sheet();
        for (i, c) in ws.charts.iter_mut().enumerate() {
            c.z = Some(i as i64 + 1);
        }
        ws.shape_groups[0].z = Some(2);
        ws.slicers[0].z = Some(3);
        let before = order(&ws);
        let c0 = DrawingRef { kind: C, index: 0 };
        let steps = |ws: &mut Worksheet, to| {
            let mut n = 0;
            while ws.move_drawing(c0, to) {
                n += 1;
                assert!(n < 10);
            }
            n
        };
        assert_eq!(steps(&mut ws, DrawingMove::Forward), 3);
        assert_eq!(order(&ws).last(), Some(&(C, 0)));
        for _ in 0..40 {
            assert_eq!(steps(&mut ws, DrawingMove::Backward), 3);
            assert_eq!(steps(&mut ws, DrawingMove::Forward), 3);
        }
        assert_eq!(steps(&mut ws, DrawingMove::Backward), 3);
        assert_eq!(order(&ws), before);
    }

    #[test]
    fn passes_objects_the_model_does_not_know() {
        let mut ws = Worksheet::new("S");
        ws.charts = vec![Chart {
            z: Some(10),
            ..Chart::default()
        }];
        ws.other_drawings = vec![OtherDrawing { id: 3, z: 50 }];
        let c = DrawingRef { kind: C, index: 0 };
        assert!(ws.move_drawing(c, DrawingMove::Forward));
        assert!(ws.charts[0].z > Some(50));
        assert!(!ws.move_drawing(c, DrawingMove::Front));
        assert!(ws.move_drawing(c, DrawingMove::Back));
        assert!(ws.charts[0].z < Some(50));
    }
}
