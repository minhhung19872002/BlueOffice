//! The words a part of the window paints, kept for assistive technology (round 31): a painter
//! that passes everything on and remembers each text with its place, so that a box of the last
//! paint is called what it shows.
use crate::editor_window::{inside, Estimate};
use crate::{Font, Painter, PathSeg, Rgba, TextMeasure, TextStyle};

/// A text painted: its box, size and colour.
#[derive(Debug, Clone)]
struct Said {
    text: String,
    at: [f32; 4],
    size: f32,
    color: Rgba,
}

/// The texts of one paint.
#[derive(Debug, Clone, Default)]
pub(crate) struct Heard31(Vec<Said>);

/// Passes painting on to `to` and keeps the texts.
pub(crate) struct Listener31<'a> {
    pub to: &'a mut dyn Painter,
    pub heard: Heard31,
}

impl<'a> Listener31<'a> {
    pub fn new(to: &'a mut dyn Painter) -> Self {
        let heard = Heard31::default();
        Self { to, heard }
    }
}

fn middle(r: [f32; 4]) -> f32 {
    r[1] + r[3] / 2.0
}

impl Heard31 {
    fn of(&self, r: [f32; 4]) -> impl Iterator<Item = &Said> {
        self.0
            .iter()
            .filter(move |s| inside(r, s.at[0], middle(s.at)))
    }

    /// The text in box `r`: the lines of one size are one text, those of another follow it.
    pub fn within(&self, r: [f32; 4]) -> String {
        let mut out = String::new();
        let mut size = 0.0;
        for s in self.of(r).filter(|s| !s.text.trim().is_empty()) {
            if !out.is_empty() {
                out.push_str(if (s.size - size).abs() < 0.01 {
                    " "
                } else {
                    ", "
                });
            }
            size = s.size;
            out.push_str(s.text.trim());
        }
        out
    }

    /// Whether text in box `r` has the colour `c`.
    pub fn has_color(&self, r: [f32; 4], c: Rgba) -> bool {
        self.of(r).any(|s| s.color == c)
    }

    /// The nearest text on the line of box `r`, left of it.
    pub fn before(&self, r: [f32; 4]) -> String {
        let near = self
            .0
            .iter()
            .filter(|s| (middle(s.at) - middle(r)).abs() <= s.at[3] * 0.75 && s.at[0] + 1.0 < r[0]);
        let near = near.max_by(|a, b| a.at[0].total_cmp(&b.at[0]));
        near.map_or_else(String::new, |s| {
            s.text.trim().trim_end_matches(':').to_owned()
        })
    }
}

impl Painter for Listener31<'_> {
    fn clear(&mut self, color: Rgba) {
        self.heard.0.clear();
        self.to.clear(color);
    }
    fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Rgba) {
        // What it covers is not seen any more.
        if color.3 == 255 && w > 2.0 && h > 2.0 {
            self.heard.0.retain(|s| {
                let [a, b, _, d] = s.at;
                !(inside([x, y, w, h], a, b) && b + d <= y + h + 1.0)
            });
        }
        self.to.fill_rect(x, y, w, h, color);
    }
    fn page(&mut self, index: usize, x: i32, y: i32) {
        self.to.page(index, x, y);
    }
    fn text(&mut self, text: &str, x: f32, y: f32, style: TextStyle, color: Rgba) {
        let (w, h) = Estimate.measure(text, style);
        self.heard.0.push(Said {
            text: text.to_owned(),
            at: [x, y, w, h],
            size: style.size,
            color,
        });
        self.to.text(text, x, y, style, color);
    }
    fn text_font(&mut self, text: &str, x: f32, y: f32, font: &Font<'_>, color: Rgba) {
        self.to.text_font(text, x, y, font, color);
    }
    fn path(&mut self, segs: &[PathSeg], fill: Option<Rgba>, stroke: Option<(Rgba, f32)>) {
        self.to.path(segs, fill, stroke);
    }
    fn push_clip(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.to.push_clip(x, y, w, h);
    }
    fn pop_clip(&mut self) {
        self.to.pop_clip();
    }
    fn page_part(&mut self, index: usize, src: [f32; 4], dest: [f32; 4], opacity: f32) {
        self.to.page_part(index, src, dest, opacity);
    }
    fn page_part_rotated(
        &mut self,
        index: usize,
        src: [f32; 4],
        dest: [f32; 4],
        opacity: f32,
        degrees: f32,
    ) {
        self.to
            .page_part_rotated(index, src, dest, opacity, degrees);
    }
    fn push_mask(&mut self, rect: [f32; 4], mask: &bo_raster::soft_edge::AlphaMask) -> bool {
        self.to.push_mask(rect, mask)
    }
    fn pop_mask(&mut self) {
        self.to.pop_mask();
    }
    fn layer_begin(&mut self, id: usize, rect: [f32; 4], key: u64) -> bool {
        self.to.layer_begin(id, rect, key)
    }
    fn layer_end(&mut self, id: usize) {
        self.to.layer_end(id);
    }
    fn raw_colours(&mut self, on: bool) {
        self.to.raw_colours(on);
    }
    fn gray_text(&mut self, on: bool) {
        self.to.gray_text(on);
    }
    fn image(&mut self, id: u64, dest: [f32; 4]) {
        self.to.image(id, dest);
    }
}
