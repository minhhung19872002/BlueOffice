//! Handout page geometry (ECMA-376 only names the handout layouts, §19.7.8 `ST_PrintWhat` /
//! `handouts1` … `handouts9`), measured in handouts the reference application exported: 1 to 9
//! slides a page, wide and tall slides, pages of 540 × 720, 612 × 792 and 792 × 612 points.
//!
//! All is in parts of the page: 7 % free at the sides and 10 % above and below, 4 % between
//! columns and 7 % between rows. Each slide keeps its aspect ratio and is centred in its cell.
//! Three slides a page are placed as six are: the other cells hold seven ruled lines for notes,
//! beside the slide on an upright page, below it on a lying one.

use super::masters::{Align, HfKind};
use serde::Deserialize;

/// Free at each side, of the page width.
const SIDE: f32 = 0.07;
/// Free above and below, of the page height.
const ENDS: f32 = 0.10;
/// Between columns, of the page width.
const COL_GAP: f32 = 0.04;
/// Between rows, of the page height.
const ROW_GAP: f32 = 0.07;
/// Note lines of each slide of a three-slide handout.
pub const LINES: u8 = 7;

/// A rectangle in points.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Frame {
    /// Left.
    pub x: f32,
    /// Top.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

/// Horizontal note line from `x1` to `x2` at `y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoteLine {
    /// Start x.
    pub x1: f32,
    /// End x.
    pub x2: f32,
    /// Height.
    pub y: f32,
}

/// Reading order of the slides on a handout page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    /// Across each row, then down.
    #[default]
    Horizontal,
    /// Down each column, then across.
    Vertical,
}

/// Slide frames of a page (row-major cell order) and the note lines of each cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// Columns of the grid.
    pub cols: usize,
    /// Rows of the grid.
    pub rows: usize,
    /// Frame of the slide in each cell, row by row.
    pub frames: Vec<Frame>,
    /// Note lines beside each cell (only with three slides per page).
    pub lines: Vec<Vec<NoteLine>>,
}

/// Grid (columns, rows) of a portrait handout page with `per_page` slides.
pub fn grid(per_page: u8) -> Option<(usize, usize)> {
    grid_on(per_page, false)
}

/// Grid (columns, rows) of a handout page with `per_page` slides; a landscape
/// page puts two or three slides side by side and six in three columns.
pub fn grid_on(per_page: u8, landscape: bool) -> Option<(usize, usize)> {
    if landscape {
        match per_page {
            2 => return Some((2, 1)),
            3 => return Some((3, 1)),
            6 => return Some((3, 2)),
            _ => {}
        }
    }
    Some(match per_page {
        1 => (1, 1),
        2 => (1, 2),
        3 => (1, 3),
        4 => (2, 2),
        6 => (2, 3),
        9 => (3, 3),
        _ => return None,
    })
}

/// Largest frame of aspect ratio `aspect` (width / height) centred in `cell`.
pub fn fit(cell: &Frame, aspect: f32) -> Frame {
    let aspect = if aspect > 0.0 { aspect } else { 4.0 / 3.0 };
    let (w, h) = if cell.w / cell.h.max(f32::MIN_POSITIVE) > aspect {
        (cell.h * aspect, cell.h)
    } else {
        (cell.w, cell.w / aspect)
    };
    Frame {
        x: cell.x + (cell.w - w) / 2.0,
        y: cell.y + (cell.h - h) / 2.0,
        w,
        h,
    }
}

/// The frame of a `size` slide centred in `cell`: as large as fits, but at half or full size when
/// that is a little less.
fn fit_slide(cell: &Frame, (sw, sh): (f32, f32)) -> Frame {
    let (sw, sh) = (sw.max(1.0), sh.max(1.0));
    let room = (cell.w / sw).min(cell.h / sh);
    // Measured: 0.60 becomes 0.5 and 0.61 stays; 1.05 becomes 1.
    let scale = [0.5, 1.0]
        .into_iter()
        .find(|s| (*s..=s * 1.2 + 1e-4).contains(&room))
        .unwrap_or(room);
    let (w, h) = (sw * scale, sh * scale);
    Frame {
        x: cell.x + (cell.w - w) / 2.0,
        y: cell.y + (cell.h - h) / 2.0,
        w,
        h,
    }
}

/// Layout of a `pw` × `ph` page with `per_page` slides of the size `slide` (points).
pub fn layout(per_page: u8, pw: f32, ph: f32, slide: (f32, f32)) -> Option<Layout> {
    let (cols, rows) = grid_on(per_page, pw > ph)?;
    if pw <= 0.0 || ph <= 0.0 {
        return None;
    }
    // Three slides leave every other cell of the page of six to the lines.
    let (all_cols, all_rows) = grid_on(if per_page == 3 { 6 } else { per_page }, pw > ph)?;
    let part =
        |free: f32, gap: f32, n: usize| (1.0 - 2.0 * free - gap * (n as f32 - 1.0)) / n as f32;
    let (w, h) = (part(SIDE, COL_GAP, all_cols), part(ENDS, ROW_GAP, all_rows));
    let frame = |c: usize, r: usize| {
        let cell = Frame {
            x: pw * (SIDE + c as f32 * (w + COL_GAP)),
            y: ph * (ENDS + r as f32 * (h + ROW_GAP)),
            w: pw * w,
            h: ph * h,
        };
        fit_slide(&cell, slide)
    };
    let mut frames = Vec::with_capacity(cols * rows);
    let mut lines = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        for c in 0..cols {
            frames.push(frame(c, r));
            let mut ls = Vec::new();
            if per_page == 3 {
                let f = if pw > ph { frame(c, 1) } else { frame(1, r) };
                ls.extend((1..=LINES).map(|i| NoteLine {
                    x1: f.x,
                    x2: f.x + f.w,
                    y: f.y + f.h * f32::from(i) / f32::from(LINES),
                }));
            }
            lines.push(ls);
        }
    }
    Some(Layout {
        cols,
        rows,
        frames,
        lines,
    })
}

/// Cell (row-major index) of the `i`-th slide of a portrait page.
pub fn slot(i: usize, per_page: u8, order: Order) -> usize {
    slot_on(i, per_page, order, false)
}

/// Cell (row-major index) of the `i`-th slide of a page.
pub fn slot_on(i: usize, per_page: u8, order: Order, landscape: bool) -> usize {
    let Some((cols, rows)) = grid_on(per_page, landscape) else {
        return i;
    };
    match order {
        Order::Horizontal => i,
        Order::Vertical => {
            let (col, row) = (i / rows, i % rows);
            row * cols + col
        }
    }
}

/// Header / footer box when the master has none: the corner a new master has it in
/// (`slide_edit::page_master`).
pub fn default_hf_box(kind: HfKind, pw: f32, ph: f32) -> Frame {
    let (w, h) = (pw * 0.42, ph * 0.05);
    Frame {
        x: if kind.default_align() == Align::Left {
            0.0
        } else {
            pw - w
        },
        y: if kind.at_bottom() { ph - h } else { 0.0 },
        w,
        h,
    }
}

/// Slide image box of a notes page without notes master: the upper part of the page.
pub fn default_notes_image(pw: f32, ph: f32) -> Frame {
    Frame {
        x: 72.0,
        y: 72.0,
        w: pw - 144.0,
        h: ph * 0.4 - 72.0,
    }
}

/// Notes body box without notes master: below the slide image down to the bottom margin.
pub fn default_notes_body(pw: f32, ph: f32, image: &Frame) -> Frame {
    let y = image.y + image.h + 18.0;
    Frame {
        x: 72.0,
        y,
        w: pw - 144.0,
        h: (ph - 72.0 - y).max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTES: (f32, f32) = (540.0, 720.0);
    const LETTER: (f32, f32) = (612.0, 792.0);
    const LYING: (f32, f32) = (792.0, 612.0);
    const WIDE: (f32, f32) = (960.0, 540.0);
    const TALL: (f32, f32) = (360.0, 960.0);

    /// Frame of slide `at` on a page of `n`: x, y, width and height.
    fn check(n: u8, page: (f32, f32), slide: (f32, f32), at: usize, want: [f32; 4]) {
        let f = layout(n, page.0, page.1, slide).unwrap().frames[at];
        // source: handouts exported by the reference application, whose drawing rounds to a pixel.
        for (a, b) in [f.x, f.y, f.w, f.h].into_iter().zip(want) {
            assert!(
                (a - b).abs() < 0.7,
                "{n} per page, slide {at}: {f:?} {want:?}"
            );
        }
    }

    #[test]
    fn slides_are_where_the_reference_puts_them() {
        check(3, NOTES, WIDE, 0, [37.8, 88.9, 221.4, 124.5]);
        check(6, NOTES, WIDE, 3, [280.8, 297.6, 221.4, 124.5]);
        check(9, NOTES, WIDE, 4, [199.8, 320.5, 140.4, 78.9]);
        check(2, NOTES, TALL, 1, [220.8, 385.1, 98.5, 262.8]);
        check(4, NOTES, TALL, 3, [342.1, 385.1, 98.5, 262.8]);
        check(9, NOTES, TALL, 8, [402.2, 489.5, 59.4, 158.4]);
        check(1, LETTER, TALL, 0, [187.2, 79.2, 237.5, 633.5]);
        check(4, LETTER, WIDE, 3, [318.2, 497.8, 250.9, 141.0]);
        check(6, LETTER, WIDE, 5, [318.2, 555.0, 250.9, 141.0]);
        check(2, LYING, WIDE, 1, [411.7, 214.8, 324.6, 182.5]);
        check(3, LYING, WIDE, 2, [530.5, 115.0, 205.9, 115.8]);
        check(4, LYING, TALL, 2, [176.0, 327.4, 83.6, 223.2]);
        check(6, LYING, WIDE, 3, [55.6, 381.1, 205.9, 115.8]);
        check(9, LYING, WIDE, 8, [530.5, 425.4, 205.9, 115.8]);
    }

    #[test]
    fn half_and_full_size_are_preferred() {
        check(1, NOTES, TALL, 0, [180.0, 120.0, 180.0, 480.0]);
        check(1, LETTER, WIDE, 0, [66.0, 261.0, 480.0, 270.0]);
        check(2, LETTER, WIDE, 1, [66.0, 433.2, 480.0, 270.0]);
        check(1, LYING, WIDE, 0, [55.6, 114.5, 681.0, 383.0]);
        check(2, LYING, TALL, 0, [127.8, 66.0, 180.0, 480.0]);
        // Slides made to fit at 0.52, 0.61, 0.90, 1.05 and 1.5 of their size.
        for (room, width) in [
            (0.52, 446.5),
            (0.61, 464.5),
            (0.90, 464.5),
            (1.05, 442.2),
            (1.5, 464.5),
        ] {
            let w = 464.4 / room;
            let f = layout(1, NOTES.0, NOTES.1, (w, w * 9.0 / 16.0))
                .unwrap()
                .frames[0];
            assert!((f.w - width).abs() < 0.7, "{room}: {f:?}");
        }
    }

    #[test]
    fn three_per_page_have_seven_lines_each() {
        let near = |l: &NoteLine, want: [f32; 3]| {
            for (a, b) in [l.x1, l.x2, l.y].into_iter().zip(want) {
                assert!((a - b).abs() < 0.8, "{l:?} {want:?}");
            }
        };
        let l = layout(3, LETTER.0, LETTER.1, WIDE).unwrap();
        assert_eq!((l.cols, l.rows), (1, 3));
        assert!(l.lines.iter().all(|x| x.len() == 7));
        near(&l.lines[0][0], [318.3, 569.3, 115.8]);
        near(&l.lines[0][6], [318.3, 569.3, 236.1]);
        near(&l.lines[1][0], [318.3, 569.3, 345.4]);
        // As wide as the slide is.
        let l = layout(3, NOTES.0, NOTES.1, TALL).unwrap();
        near(&l.lines[0][1], [361.9, 421.2, 117.1]);
        // Below the slides of a lying page.
        let l = layout(3, LYING.0, LYING.1, WIDE).unwrap();
        assert_eq!((l.cols, l.rows), (3, 1));
        near(&l.lines[0][0], [55.6, 261.4, 397.6]);
        near(&l.lines[1][6], [293.1, 498.9, 496.3]);
        assert!(layout(6, LETTER.0, LETTER.1, WIDE)
            .unwrap()
            .lines
            .iter()
            .all(Vec::is_empty));
    }

    #[test]
    fn reading_order() {
        // Six per page (2 × 3): vertical order fills the left column first.
        let v: Vec<usize> = (0..6).map(|i| slot(i, 6, Order::Vertical)).collect();
        assert_eq!(v, [0, 2, 4, 1, 3, 5]);
        let h: Vec<usize> = (0..6).map(|i| slot(i, 6, Order::Horizontal)).collect();
        assert_eq!(h, [0, 1, 2, 3, 4, 5]);
        // Nine (3 × 3): slide 4 (index 3) of a vertical page is row 0, column 1.
        assert_eq!(slot(3, 9, Order::Vertical), 1);
        // Six on a lying page: vertical order goes down the first column of two.
        assert_eq!(slot_on(1, 6, Order::Vertical, true), 3);
        assert!(layout(5, NOTES.0, NOTES.1, WIDE).is_none());
    }
}
