//! Pictures of a page and drawings made into pictures.
use crate::page::Rect;
use crate::Pic;
use bo_pdfread::Page;
use bo_raster::Images;
use bo_text::FontManager;

/// Straight RGBA of premultiplied rows; whether nothing shows through.
fn straight(px: &[u8]) -> (Vec<u8>, bool) {
    let mut out = Vec::with_capacity(px.len());
    let mut opaque = true;
    for p in px.chunks_exact(4) {
        let a = u32::from(p[3]);
        opaque &= a == 255;
        if a == 0 || a == 255 {
            out.extend_from_slice(p);
        } else {
            let up = |v: u8| (u32::from(v) * 255 / a).min(255) as u8;
            out.extend([up(p[0]), up(p[1]), up(p[2]), p[3]]);
        }
    }
    (out, opaque)
}

/// The smaller of PNG and, for photographs, JPEG.
fn encode(width: u32, height: u32, premultiplied: &[u8]) -> Option<(Vec<u8>, &'static str)> {
    let (data, opaque) = straight(premultiplied);
    let png = bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
        width,
        height,
        pixels: data.clone(),
    })?;
    // A drawing or text stays small and sharp as PNG.
    if opaque && png.len() > 60_000 && png.len() as f32 > 0.8 * (width * height) as f32 {
        if let Some(j) = bo_raster::jpeg::encode_jpeg(&data, width, height, 90) {
            if j.len() * 2 < png.len() {
                return Some((j, "jpg"));
            }
        }
    }
    Some((png, "png"))
}

/// The page drawn, to cut pictures out of it.
pub(crate) struct Canvas<'a> {
    /// The page without and with its text.
    pages: [&'a Page; 2],
    fonts: &'a FontManager,
    images: Option<Images>,
    /// Drawn with and without its text.
    drawn: [Option<tiny_skia::Pixmap>; 2],
    scale: f32,
}

impl<'a> Canvas<'a> {
    pub(crate) fn new(page: &'a Page, full: &'a Page, fonts: &'a FontManager) -> Self {
        let long = page.list.width.max(page.list.height).max(1.0);
        Self {
            pages: [page, full],
            fonts,
            images: None,
            drawn: [None, None],
            scale: (220.0_f32 / 72.0).min(5000.0 / long),
        }
    }

    fn draw(&mut self, text: bool) -> Option<&tiny_skia::Pixmap> {
        let k = usize::from(text);
        if self.drawn[k].is_none() {
            let images = self.images.get_or_insert_with(|| {
                self.pages[1]
                    .images
                    .iter()
                    .filter_map(|(k, i)| {
                        encode(i.width, i.height, &i.pixels).map(|e| (k.clone(), e.0))
                    })
                    .collect()
            });
            let list = &self.pages[k].list;
            self.drawn[k] = bo_raster::render_page_with(list, self.fonts, self.scale, images).ok();
        }
        self.drawn[k].as_ref()
    }

    /// Give `pic` its file: the page's own picture, or the page cut out there.
    pub(crate) fn fill(&mut self, pic: &mut Pic) -> bool {
        let own = pic.image.as_ref().and_then(|i| self.pages[0].images.get(i));
        let file = match own {
            Some(i) => encode(i.width, i.height, &i.pixels),
            None => self.cut(pic.rect, !pic.behind),
        };
        let Some((data, ext)) = file else {
            return false;
        };
        pic.data = data;
        pic.ext = ext;
        true
    }

    fn cut(&mut self, r: Rect, text: bool) -> Option<(Vec<u8>, &'static str)> {
        let s = self.scale;
        let pm = self.draw(text)?;
        let x0 = (r[0] * s).floor().max(0.0) as usize;
        let y0 = (r[1] * s).floor().max(0.0) as usize;
        let x1 = ((r[2] * s).ceil() as usize).min(pm.width() as usize);
        let y1 = ((r[3] * s).ceil() as usize).min(pm.height() as usize);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let row = pm.width() as usize * 4;
        let mut px = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
        for y in y0..y1 {
            px.extend_from_slice(pm.data().get(y * row + x0 * 4..y * row + x1 * 4)?);
        }
        encode((x1 - x0) as u32, (y1 - y0) as u32, &px)
    }
}
