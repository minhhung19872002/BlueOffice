//! Where a table lies on a page: its cells for the rulers' column and row markers, the move
//! and size handles and the lines dragged with the mouse.

use std::collections::HashMap;

use bo_layout::LineSource;
use serde::Serialize;

use crate::Engine;

/// Farthest distance (points) from a table at which its lines and handles are reached.
const REACH: f32 = 15.0;

/// One cell as laid out on the page (points), between two lines of the table's grid. The lines
/// count from the left as seen, in a right-to-left table (§17.4.1 bidiVisual) too.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FrameCell {
    /// 0-based row.
    pub row: usize,
    /// Grid line at its left edge (0 = the table's left edge).
    pub from: usize,
    /// Grid line at its right edge.
    pub to: usize,
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height, merged rows below on this page included.
    pub h: f32,
}

/// The part of a table on one page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TableFrame {
    /// 0-based page.
    pub page: usize,
    /// A paragraph of the table: a selection there makes it the caret's table.
    pub para: usize,
    /// Row of the caret (or of the point asked for).
    pub row: usize,
    /// Text area of the caret's cell: left and right edge.
    pub text: [f32; 2],
    /// Default left and right cell margins.
    pub margins: [f32; 2],
    /// A right-to-left table: it starts at its right edge (§17.4.1 bidiVisual).
    pub rtl: bool,
    /// The table's first row is on this page.
    pub starts: bool,
    /// The table's last row is on this page.
    pub ends: bool,
    /// Its place from the paragraph it stands at and from the edge of the text (§17.4.57 tblpPr);
    /// zero for a table in the text or placed on the page.
    pub place: [f32; 2],
    /// The cells on this page, row by row.
    pub cells: Vec<FrameCell>,
}

impl Engine {
    /// The caret's table on `page`, or the innermost one at (or near) a point of it.
    pub(crate) fn table_frame(&self, page: usize, at: Option<(f32, f32)>) -> Option<TableFrame> {
        if self.hf.is_some() || self.note.is_some() {
            return None;
        }
        let lines = &self.layout()?.pages.get(page)?.lines;
        let boxes = lines.iter().filter_map(|l| match (&l.source, l.cell) {
            (LineSource::Body(id), Some(b)) => Some((*id as usize, b)),
            _ => None,
        });
        let s = self.session.as_ref()?;
        let para = match at {
            None => s.selection().focus.para,
            Some((x, y)) => {
                let away = |b: &[f32; 4]| {
                    let dx = (b[0] - x).max(x - b[0] - b[2]).max(0.0);
                    dx.hypot((b[1] - y).max(y - b[1] - b[3]).max(0.0))
                };
                boxes
                    .clone()
                    .filter(|(_, b)| away(b) <= REACH)
                    .min_by(|(_, a), (_, b)| {
                        (away(a), a[2] * a[3])
                            .partial_cmp(&(away(b), b[2] * b[3]))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })?
                    .0
            }
        };
        let t = s.table_cells(para)?;
        let mut found: HashMap<(usize, usize), [f32; 4]> = HashMap::new();
        for (id, b) in boxes {
            if let Some(cell) = t.paras.get(&id) {
                found.entry(*cell).or_insert(b);
            }
        }
        let here = found.get(&(t.row, t.cell))?;
        let margins = t
            .table
            .props
            .cell_margin
            .map_or([5.4, 5.4], |(l, r)| [l.to_pt(), r.to_pt()]);
        let mut cells: Vec<FrameCell> = Vec::with_capacity(found.len());
        for (row, r) in t.table.rows.iter().enumerate() {
            let mut from = r.props.before.cols as usize;
            for (ci, c) in r.cells.iter().enumerate() {
                let to = from + c.props.grid_span.max(1) as usize;
                if let Some([x, y, w, h]) = found.get(&(row, ci)).copied() {
                    cells.push(FrameCell {
                        row,
                        from,
                        to,
                        x,
                        y,
                        w,
                        h,
                    });
                }
                from = to;
            }
        }
        let ends = cells
            .iter()
            .any(|c| c.row + 1 == t.table.rows.len() || rows_below(t.table, c) == 0);
        let rtl = t.table.props.is_right_to_left();
        if rtl {
            let last = cells.iter().map(|c| c.to).max().unwrap_or(0);
            let n = t.table.grid.len().max(last);
            for c in &mut cells {
                (c.from, c.to) = (n - c.to, n - c.from);
            }
        }
        let has = |row: usize| cells.iter().any(|c| c.row == row);
        // A header row alone above later rows is a repeated one (§17.4.49 tblHeader).
        let next = cells.iter().map(|c| c.row).find(|r| *r > 0);
        Some(TableFrame {
            page,
            para,
            row: t.row,
            text: [here[0] + margins[0], here[0] + here[2] - margins[1]],
            margins,
            rtl,
            starts: has(0) && next.is_none_or(|r| r == 1),
            ends,
            place: t.table.props.float.as_ref().map_or([0.0; 2], |f| {
                let from_text = |anchor: &Option<String>| anchor.as_deref() != Some("page");
                [
                    if from_text(&f.horz_anchor) {
                        f.x.to_pt()
                    } else {
                        0.0
                    },
                    if f.vert_anchor.as_deref() == Some("text") {
                        f.y.to_pt()
                    } else {
                        0.0
                    },
                ]
            }),
            cells,
        })
    }
}

/// Rows of the table below a cell and the cells merged into it.
fn rows_below(t: &bo_model::Table, c: &FrameCell) -> usize {
    let mut last = c.row;
    while let Some(r) = t.rows.get(last + 1) {
        let mut g = r.props.before.cols as usize;
        let joined = r.cells.iter().any(|x| {
            let at = g;
            g += x.props.grid_span.max(1) as usize;
            at == c.from && x.props.v_merge == Some(bo_model::VMerge::Continue)
        });
        if !joined {
            break;
        }
        last += 1;
    }
    t.rows.len() - 1 - last
}
