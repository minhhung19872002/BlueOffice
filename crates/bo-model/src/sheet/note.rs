//! Boxes of cell notes: the VML shape that goes with a note of the comments part (ECMA-376
//! Part 4, §19.4.2.12 `ClientData` with `ObjectType="Note"`; Part 1, §18.7.3 `comment`).

use serde::{Deserialize, Serialize};

use super::{CellRef, Comment, ControlAnchor, ControlPlacement};

/// EMU per pixel at 96 dpi: the offsets of a VML anchor are pixels.
const PX: i64 = 9525;
/// Last column of a sheet (0-based).
const LAST_COL: u32 = 16_383;
/// Last row of a sheet (0-based).
const LAST_ROW: u32 = 1_048_575;

/// Where the box of a note is and how it looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteBox {
    /// Number of the VML shape in the file (`_x0000_s<n>`); 0: not in the file.
    #[serde(default)]
    pub shape_id: u32,
    /// Always shown, not only under the pointer (§19.4.2.64 `Visible`).
    #[serde(default)]
    pub visible: bool,
    /// §19.4.2.4 `Anchor`.
    pub anchor: ControlAnchor,
    /// §19.4.2.36 `MoveWithCells`, §19.4.2.54 `SizeWithCells`.
    #[serde(default)]
    pub placement: ControlPlacement,
    /// Fill as `RRGGBB`; `None`: the colour of notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
}

impl NoteBox {
    /// The box of a new note of `cell`: right of it and a little higher, as measured in the
    /// reference application; left of it at the right edge of the sheet.
    pub fn beside(cell: CellRef) -> Self {
        let left = if cell.col + 3 > LAST_COL {
            cell.col.saturating_sub(3)
        } else {
            cell.col + 1
        };
        let (top, top_off) = if cell.row == 0 {
            (0, 1)
        } else {
            (cell.row - 1, 11)
        };
        let top = top.min(LAST_ROW - 5);
        Self {
            shape_id: 0,
            visible: false,
            anchor: ControlAnchor {
                from: CellRef::new(top, left),
                from_off: (12 * PX, top_off * PX),
                to: CellRef::new(top + 5, left + 2),
                to_off: (37 * PX, if cell.row == 0 { 0 } else { 9 * PX }),
            },
            placement: ControlPlacement::Fixed,
            fill: None,
        }
    }

    /// The box `rows` and `cols` further, as when its cell moves; it stays on the sheet.
    pub fn shift(&mut self, rows: i64, cols: i64) {
        let a = &mut self.anchor;
        let (top, left) = (i64::from(a.from.row), i64::from(a.from.col));
        let rows = rows.clamp(-top, i64::from(LAST_ROW) - i64::from(a.to.row));
        let cols = cols.clamp(-left, i64::from(LAST_COL) - i64::from(a.to.col));
        let go = |v: u32, by: i64| u32::try_from(i64::from(v) + by).unwrap_or(0);
        for c in [&mut a.from, &mut a.to] {
            *c = CellRef::new(go(c.row, rows), go(c.col, cols));
        }
    }
}

impl Comment {
    /// Whether it only stands for a thread ([MS-XLSX]: the author is `tc=<id of the thread>`).
    pub fn is_thread(&self) -> bool {
        self.author.starts_with("tc=")
    }

    /// The box, where the file says or where a new one goes.
    pub fn shape(&self) -> NoteBox {
        (self.note.clone()).unwrap_or_else(|| NoteBox::beside(self.cell))
    }

    /// The note on another cell: its box keeps its place beside the cell.
    pub fn move_to(&mut self, cell: CellRef) {
        let by = |to: u32, from: u32| i64::from(to) - i64::from(from);
        if let Some(b) = &mut self.note {
            b.shift(by(cell.row, self.cell.row), by(cell.col, self.cell.col));
        }
        self.cell = cell;
    }

    /// The whole text.
    pub fn plain(&self) -> String {
        self.text.iter().map(|r| r.text.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_box_is_where_the_reference_puts_it() {
        let a = NoteBox::beside(CellRef::new(1, 1)).anchor;
        assert_eq!((a.from, a.to), (CellRef::new(0, 2), CellRef::new(5, 4)));
        assert_eq!(
            (a.from_off, a.to_off),
            ((12 * PX, 11 * PX), (37 * PX, 9 * PX))
        );
        let a = NoteBox::beside(CellRef::new(0, 0)).anchor;
        assert_eq!((a.from, a.to), (CellRef::new(0, 1), CellRef::new(5, 3)));
        // At the edges it is still on the sheet.
        let a = NoteBox::beside(CellRef::new(LAST_ROW, LAST_COL)).anchor;
        assert!(a.to.col < LAST_COL && a.to.row <= LAST_ROW);
    }

    #[test]
    fn a_box_goes_with_its_cell_and_stays_on_the_sheet() {
        let mut c = Comment {
            cell: CellRef::new(5, 5),
            author: String::new(),
            text: Vec::new(),
            note: Some(NoteBox::beside(CellRef::new(5, 5))),
        };
        c.move_to(CellRef::new(7, 4));
        assert_eq!(c.shape().anchor, NoteBox::beside(CellRef::new(7, 4)).anchor);
        c.move_to(CellRef::new(0, 0));
        assert_eq!(c.shape().anchor.from, CellRef::new(0, 1));
    }
}
