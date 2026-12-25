//! Straightening scanned pages (Optimize Scanned PDF › Deskew). The lean is read from the
//! page's picture: turned back by the right angle, the rows of the text fall into the same
//! lines and the gaps between them come out empty. The page's content is then turned about
//! the middle of the page (ISO 32000-2 §8.3.4), so the picture keeps its pixels and text
//! recognised over it goes along.
use crate::interp::{invert, mul};
use crate::{page_matrix, Image, PdfDocument, RenderOptions};
use bo_render::Command;
use std::fmt::Write as _;

/// Largest lean looked for, and the least worth turning, in degrees.
const MOST: f32 = 10.0;
const LEAST: f32 = 0.1;
/// Samples across the picture, and dark ones looked at.
const ACROSS: u32 = 1000;
const POINTS: usize = 40_000;

/// Dark points of `img`, whose unit square `m` puts on the page (y down), in points; and the
/// step between rows. `None` when it looks like a photograph or is empty.
fn dark_points(img: &Image, m: [f32; 6]) -> Option<(Vec<(f32, f32)>, f32)> {
    let step = img.width.div_ceil(ACROSS).max(1);
    let (cols, rows) = (img.width / step, img.height / step);
    if cols < 50 || rows < 50 {
        return None;
    }
    let at = |c: u32, r: u32| -> u8 {
        let i = (r * step) as usize * img.width as usize + (c * step) as usize;
        let p = img.pixels.get(i * 4..i * 4 + 4).unwrap_or(&[255; 4]);
        // Premultiplied: what shows through is paper.
        let v = u32::from(p[0]) * 77 + u32::from(p[1]) * 151 + u32::from(p[2]) * 28;
        u8::try_from((v >> 8) + 255 - u32::from(p[3])).unwrap_or(255)
    };
    // The frame of a scan (shadows, punched holes) says nothing about the text.
    let (mc, mr) = (cols / 30, rows / 30);
    let cells = || (mr..rows - mr).flat_map(move |r| (mc..cols - mc).map(move |c| (c, r)));
    let mut histogram = [0u64; 256];
    for (c, r) in cells() {
        histogram[usize::from(at(c, r))] += 1;
    }
    let limit = otsu(&histogram);
    let dark: Vec<(u32, u32)> = cells().filter(|&(c, r)| at(c, r) < limit).collect();
    let all: u64 = histogram.iter().sum();
    if dark.len() < 200 || dark.len() as u64 * 5 > all * 2 {
        return None;
    }
    let (sx, sy) = (1.0 / cols as f32, 1.0 / rows as f32);
    let to = |c: u32, r: u32| {
        let (x, y) = (c as f32 * sx, r as f32 * sy);
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    };
    let every = dark.len().div_ceil(POINTS);
    let points = dark.iter().step_by(every);
    Some((
        points.map(|&(c, r)| to(c, r)).collect(),
        (m[1] * sx).abs().max((m[3] * sy).abs()),
    ))
}

/// The grey level that divides ink and paper best (Otsu's method).
fn otsu(histogram: &[u64; 256]) -> u8 {
    let total: u64 = histogram.iter().sum();
    let sum: f64 = (0u8..=255)
        .map(|i| f64::from(i) * histogram[usize::from(i)] as f64)
        .sum();
    let (mut seen, mut part) = (0u64, 0.0);
    let mut best = (0.0, 128);
    for i in 0u8..=254 {
        seen += histogram[usize::from(i)];
        part += f64::from(i) * histogram[usize::from(i)] as f64;
        if seen == 0 || seen == total {
            continue;
        }
        let (a, b) = (seen as f64, (total - seen) as f64);
        let d = part / a - (sum - part) / b;
        let between = a * b * d * d;
        if between > best.0 {
            best = (between, i + 1);
        }
    }
    best.1
}

/// How sharply the points fall into rows when turned back by `degrees`.
fn rows(points: &[(f32, f32)], step: f32, degrees: f32) -> f64 {
    let t = degrees.to_radians().tan();
    let low = points
        .iter()
        .map(|(x, y)| y - x * t)
        .fold(f32::MAX, f32::min);
    // Two rows a bin, a point shared by the bins it lies between: the grid of the samples
    // would favour 0° otherwise.
    let mut bins: Vec<f32> = Vec::new();
    for (x, y) in points {
        let at = ((y - x * t - low) / (2.0 * step)).max(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = at as usize;
        if k + 2 > bins.len() {
            bins.resize(k + 2, 0.0);
        }
        bins[k] += 1.0 - at.fract();
        bins[k + 1] += at.fract();
    }
    bins.windows(2)
        .map(|b| f64::from(b[1] - b[0]).powi(2))
        .sum()
}

/// The lean of the text in `img` put on the page by `m`, in degrees clockwise; `None` when no
/// lines of text stand out.
fn lean(img: &Image, m: [f32; 6]) -> Option<f32> {
    let (points, step) = dark_points(img, m)?;
    let best = |from: f32, to: f32, by: f32| -> (f32, f64, f64) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = ((to - from) / by).round() as u32;
        let (mut top, mut sum) = ((0.0, f64::MIN), 0.0);
        for i in 0..=n {
            let a = from + by * i as f32;
            let s = rows(&points, step, a);
            sum += s;
            if s > top.1 {
                top = (a, s);
            }
        }
        (top.0, top.1, sum / f64::from(n + 1))
    };
    let (a, top, mean) = best(-MOST, MOST, 0.25);
    // Text gives one clear peak; drawings and noise do not.
    if top < mean * 1.5 {
        return None;
    }
    let (a, ..) = best(a - 0.25, a + 0.25, 0.02);
    (a.abs() < MOST).then_some(a)
}

impl PdfDocument {
    /// The lean of scanned page `i` in degrees clockwise: a page covered by one
    /// picture that stands upright or on a side.
    fn page_lean(&mut self, i: usize) -> Option<f32> {
        let (pw, ph) = self.pages.get(i).map(|p| (p.width, p.height))?;
        let page = self.render(i, RenderOptions::default()).ok()?;
        let mut on = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        for c in &page.list.commands {
            match c {
                Command::PushTransform { m } => on = *m,
                Command::PopTransform => on = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                Command::Image {
                    x, y, w, h, image, ..
                } => {
                    let m = mul([*w, 0.0, 0.0, *h, *x, *y], on);
                    let straight = (m[1].abs() < 0.01 && m[2].abs() < 0.01)
                        || (m[0].abs() < 0.01 && m[3].abs() < 0.01);
                    if straight && (m[0] * m[3] - m[1] * m[2]).abs() > 0.6 * pw * ph {
                        return lean(page.images.get(image)?, m);
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Straighten scanned page `i` (inside the open step); whether it leaned.
    pub(crate) fn deskew_page(&mut self, i: usize) -> Result<bool, String> {
        let Some(a) = self.page_lean(i).filter(|a| a.abs() >= LEAST) else {
            return Ok(false);
        };
        let p = self.pages.get(i).ok_or("no such page")?;
        let base = page_matrix(p.crop, p.rotate);
        let (cx, cy) = (p.width / 2.0, p.height / 2.0);
        // Back by the lean about the middle, in the page as shown (y down).
        let (s, c) = (-a).to_radians().sin_cos();
        let turn = mul(
            mul([1.0, 0.0, 0.0, 1.0, -cx, -cy], [c, s, -s, c, 0.0, 0.0]),
            [1.0, 0.0, 0.0, 1.0, cx, cy],
        );
        let m = mul(mul(base, turn), invert(base).ok_or("page matrix")?);
        let (id, content) = self.page_stream(i)?;
        let mut new = String::from("q ");
        for v in m {
            let _ = write!(new, "{v:.6} ");
        }
        new.push_str("cm\n");
        let mut new = new.into_bytes();
        new.extend(content);
        new.extend_from_slice(b"\nQ\n");
        self.set_stream(id, new);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: [f32; 6] = [480.0, 0.0, 0.0, 600.0, 0.0, 0.0];

    /// A sheet with lines of "words", leaning `degrees` clockwise.
    fn sheet(degrees: f32) -> Image {
        let (w, h) = (800u32, 1000u32);
        let (s, c) = degrees.to_radians().sin_cos();
        let mut pixels = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - 400.0, y as f32 - 500.0);
                let (u, v) = (dx * c + dy * s + 400.0, dy * c - dx * s + 500.0);
                let line = (80.0..720.0).contains(&u) && (100.0..900.0).contains(&v);
                let ink = line && v % 24.0 < 9.0 && u % 60.0 < 48.0 && (u * 0.7) % 5.0 < 3.0;
                let g = if ink { 30 } else { 240 };
                pixels.extend([g, g, g, 255]);
            }
        }
        Image {
            width: w,
            height: h,
            pixels,
        }
    }

    fn hex(bytes: &[u8]) -> String {
        let digit = |n: u8| char::from(b"0123456789abcdef"[usize::from(n)]);
        bytes
            .iter()
            .flat_map(|b| [digit(b >> 4), digit(b & 15)])
            .collect()
    }

    #[test]
    fn the_lean_of_a_sheet_is_found() {
        for a in [-7.3, -1.2, 0.0, 0.6, 3.4] {
            let got = lean(&sheet(a), ON).expect("lines");
            assert!((got - a).abs() < 0.08, "{a}: {got}");
        }
        // Scanned on its side: the page is turned by /Rotate, the text on it leans.
        let up = sheet(1.4);
        let mut side = Image {
            width: up.height,
            height: up.width,
            pixels: vec![255; up.pixels.len()],
        };
        for y in 0..up.height as usize {
            for x in 0..up.width as usize {
                let from = (y * up.width as usize + x) * 4;
                let to = ((up.width as usize - 1 - x) * up.height as usize + y) * 4;
                side.pixels[to..to + 4].copy_from_slice(&up.pixels[from..from + 4]);
            }
        }
        let got = lean(&side, [0.0, 600.0, -480.0, 0.0, 480.0, 0.0]).expect("lines");
        assert!((got - 1.4).abs() < 0.08, "{got}");
        // Nothing, and noise, have none.
        let mut blank = sheet(0.0);
        blank.pixels.fill(255);
        assert_eq!(lean(&blank, ON), None);
        let mut r = 7u32;
        for p in blank.pixels.chunks_exact_mut(4) {
            r = r.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let g = if r >> 28 == 0 { 0 } else { 255 };
            p[..3].fill(g);
        }
        assert_eq!(lean(&blank, ON), None);
    }

    #[test]
    fn a_leaning_page_is_straightened_once() {
        let img = sheet(2.5);
        let raw: Vec<u8> = img.pixels.chunks_exact(4).map(|p| p[0]).collect();
        let hex: String = hex(&raw);
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 480 600] /Contents 4 0 R \
             /Resources << /XObject << /I 5 0 R >> >> >>"
                .to_owned(),
            "<< /Length 28 >>\nstream\nq 480 0 0 600 0 0 cm /I Do Q\nendstream".to_owned(),
            format!(
                "<< /Type /XObject /Subtype /Image /Width 800 /Height 1000 /BitsPerComponent 8 \
                 /ColorSpace /DeviceGray /Filter /ASCIIHexDecode /Length {} >>\nstream\n{hex}>\nendstream",
                hex.len() + 1
            ),
        ];
        let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
        let bytes = crate::tests::build_pdf(&objs);
        let mut d = PdfDocument::open(bytes, crate::standard_fonts()).expect("opens");
        let a = d.page_lean(0).expect("leans");
        assert!((a - 2.5).abs() < 0.08, "{a}");
        let jpeg = |_: &[u8], _: u32, _: u32, _: u8| None;
        let o = crate::Optimize10 {
            deskew: true,
            images: false,
            fonts: false,
            ..crate::Optimize10::default()
        };
        let (_, rep) = d.optimize10(&o, &jpeg).expect("optimized");
        assert_eq!(rep.straightened, 1);
        // The bytes are for a new file: the document is not saved.
        assert!(d.modified() && d.can_undo());
        let page = d.render(0, RenderOptions::default()).expect("page");
        let turned = page.list.commands.iter().find_map(|c| match c {
            Command::PushTransform { m } => Some(m[1].atan2(m[0]).to_degrees()),
            _ => None,
        });
        // Clockwise degrees: back by the lean.
        let turned = turned.expect("picture");
        assert!((turned + a).abs() < 0.05, "{turned}");
        // Turned already: nothing more to do.
        d.begin("deskew");
        assert_eq!(d.deskew_page(0), Ok(false));
        d.commit();
        assert!(d.undo());
    }
}
