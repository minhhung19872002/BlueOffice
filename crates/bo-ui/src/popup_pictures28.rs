//! Picture menus (BlueDoc round 28): drop-downs whose entries are drawn samples in a grid
//! with no text, as the reference word processor's Format Shape › Line galleries (Compound
//! type, Dash type, Begin / End Arrow type and size). Measured black-box at 125 % on the
//! reference (`docs/ui/REPORT.md` "Vòng 28"): frame #828790, samples #5E5E5E, the current
//! entry on #D2D0CE inside a #888A86 frame; Compound 110 × 34 px rows, Dash 159 × 28 px,
//! arrow types 3 × 2 cells and sizes 3 × 3 cells of 51 × 49 px.
use super::Menu;
use crate::Painter;
use bo_render::Rgba;

/// Draws the sample of entry `choice` in rectangle `r` (device pixels) at `scale`, in `ink`.
pub type SampleFn = fn(&mut dyn Painter, &str, [f32; 4], f32, Rgba);

/// Grid layout of a picture menu.
#[derive(Clone, Copy)]
pub(crate) struct Pictures {
    pub cols: usize,
    /// Cell width and height, logical pixels.
    pub cell: (f32, f32),
    pub draw: SampleFn,
}

/// Frame of the menu.
pub(crate) const FRAME: Rgba = Rgba(0x82, 0x87, 0x90, 255);
/// Sample ink.
pub const INK: Rgba = Rgba(0x5E, 0x5E, 0x5E, 255);
/// Current entry fill and frame.
pub(crate) const ON_FILL: Rgba = Rgba(0xD2, 0xD0, 0xCE, 255);
pub(crate) const ON_EDGE: Rgba = Rgba(0x88, 0x8A, 0x86, 255);
/// Hovered entry fill.
pub(crate) const HOVER_FILL: Rgba = Rgba(0xE1, 0xDF, 0xDD, 255);

impl Menu {
    /// Show the entries as `cols` columns of `cell` (logical px) samples drawn by `draw`,
    /// below the anchor's left edge (the menu is resized to the grid).
    #[must_use]
    pub fn with_pictures(mut self, cols: usize, cell: (f32, f32), draw: SampleFn) -> Self {
        let cols = cols.max(1);
        self.pictures = Some(Pictures { cols, cell, draw });
        let (w, h) = self.grid_size();
        self.w = w;
        self.h = h;
        self.scroll = 0.0;
        self
    }

    /// Whether the menu is a picture grid.
    pub fn is_pictures(&self) -> bool {
        self.pictures.is_some()
    }

    fn grid_size(&self) -> (f32, f32) {
        let Some(g) = self.pictures else {
            return (self.w, self.h);
        };
        let rows = self.items.len().div_ceil(g.cols);
        #[allow(clippy::cast_precision_loss)]
        (
            (g.cell.0 * self.scale).round() * g.cols as f32 + 2.0,
            (g.cell.1 * self.scale).round() * rows as f32 + 2.0,
        )
    }

    /// Cell `i` in window pixels.
    pub(crate) fn cell_rect(&self, i: usize) -> [f32; 4] {
        let Some(g) = self.pictures else {
            return self.row_rect(i);
        };
        let (cw, ch) = (
            (g.cell.0 * self.scale).round(),
            (g.cell.1 * self.scale).round(),
        );
        #[allow(clippy::cast_precision_loss)]
        [
            self.x + 1.0 + (i % g.cols) as f32 * cw,
            self.y + 1.0 + (i / g.cols) as f32 * ch,
            cw,
            ch,
        ]
    }

    /// The cell under a window position.
    pub(crate) fn picture_at(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.items.len()).find(|&i| {
            let r = self.cell_rect(i);
            x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
        })
    }

    /// Keyboard in a grid: ← / → move by one, ↑ / ↓ by a row.
    pub(crate) fn picture_step(&mut self, delta: i32) {
        let n = self.items.len() as i32;
        if n == 0 {
            return;
        }
        let i = self.hover.map_or(0, |i| i as i32 + delta).clamp(0, n - 1);
        #[allow(clippy::cast_sign_loss)]
        {
            self.hover = Some(i as usize);
        }
    }

    /// Columns of the grid (1 for a plain menu).
    pub fn picture_cols(&self) -> usize {
        self.pictures.map_or(1, |g| g.cols)
    }

    /// Paint a picture menu.
    pub(crate) fn paint_pictures(&self, p: &mut dyn Painter) {
        let Some(g) = self.pictures else {
            return;
        };
        let s = self.scale;
        for (k, a) in [(3.0, 14u8), (2.0, 20), (1.0, 28)] {
            let o = (k * s).round();
            p.fill_rect(
                self.x - o + 2.0 * s,
                self.y - o + 3.0 * s,
                self.w + 2.0 * o,
                self.h + 2.0 * o,
                Rgba(0, 0, 0, a),
            );
        }
        p.fill_rect(self.x, self.y, self.w, self.h, FRAME);
        p.fill_rect(
            self.x + 1.0,
            self.y + 1.0,
            self.w - 2.0,
            self.h - 2.0,
            Rgba(0xFF, 0xFF, 0xFF, 255),
        );
        for (i, item) in self.items.iter().enumerate() {
            let r = self.cell_rect(i);
            let band = if item.checked {
                Some((ON_FILL, ON_EDGE))
            } else if self.hover == Some(i) {
                Some((HOVER_FILL, HOVER_FILL))
            } else {
                None
            };
            if let Some((fill, edge)) = band {
                p.fill_rect(r[0], r[1], r[2], r[3], edge);
                p.fill_rect(r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0, fill);
            }
            if let super::Choice::Command(c) = &item.choice {
                (g.draw)(p, c, r, s, INK);
            }
        }
    }
}
