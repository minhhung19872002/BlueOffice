//! Image XObjects and inline images (ISO 32000-1, §8.9): samples of any bit depth in any
//! colour space with `/Decode`, stencil masks (`/ImageMask`), soft masks (`/SMask`), explicit
//! and colour-key masks (`/Mask`), JPEG (DCTDecode), JPEG 2000 (JPXDecode), JBIG2 and CCITT
//! fax images (`codecs`); an image that fails to decode shows a light placeholder box.
use crate::color::ColorSpace;
use crate::filters::{self, Codec};
use crate::store::Document;
use lopdf::{Dictionary, Object};

#[path = "bigpic38.rs"]
mod bigpic38;

/// Largest decoded image (pixels); bigger images are sampled down.
const MAX_PIXELS: u64 = 24 * 1024 * 1024;
/// Largest picture read (pixels, before it is sampled down): black and white at 600 dots per
/// inch on A0 paper.
pub(crate) const MAX_SOURCE: u64 = 600 * 1_000_000;
/// Largest JPEG read: the camera's 108 megapixels.
const MAX_JPEG: u64 = 128 * 1_000_000;

/// A decoded picture: premultiplied RGBA rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width × height × 4` premultiplied RGBA bytes.
    pub pixels: Vec<u8>,
}

/// Pictures below this many pixels are never made smaller.
const SMALL: u64 = 1 << 20;

/// A decoded picture, perhaps smaller than its file has it: a scanned page is some 35 MB at
/// full size and a tenth of that at the size a window shows it.
#[derive(Debug, Clone)]
pub(crate) struct Cut {
    pub image: std::sync::Arc<Image>,
    /// Pixels before it was made smaller.
    full: (u32, u32),
    /// About how many times narrower and lower it is than `full`.
    pub times: u32,
}

/// How many times smaller a picture of `full` pixels may be when it is shown on `want` device
/// pixels (`None`: not at all), without having fewer pixels than are shown.
fn times_smaller(full: (u32, u32), want: Option<(f32, f32)>) -> u32 {
    let Some((w, h)) = want.filter(|w| w.0.is_finite() && w.1.is_finite()) else {
        return 1;
    };
    if u64::from(full.0) * u64::from(full.1) < SMALL {
        return 1;
    }
    let k = (full.0 as f32 / w.max(1.0)).min(full.1 as f32 / h.max(1.0));
    // The thousandth: 2480 pixels shown on 826.7.
    (k + 0.001).clamp(1.0, 1024.0) as u32
}

impl Cut {
    pub(crate) fn new(image: Image, want: Option<(f32, f32)>) -> Self {
        let full = (image.width, image.height);
        let times = times_smaller(full, want);
        Self {
            image: std::sync::Arc::new(if times > 1 {
                smaller(&image, times as usize)
            } else {
                image
            }),
            full,
            times,
        }
    }

    /// Whether it has the pixels to be shown on `want` device pixels.
    pub(crate) fn serves(&self, want: Option<(f32, f32)>) -> bool {
        self.times <= times_smaller(self.full, want)
    }
}

/// `image` made `k` times smaller, each pixel the mean of those it stands for.
fn smaller(image: &Image, k: usize) -> Image {
    let (w, h) = (image.width as usize, image.height as usize);
    let (ow, oh) = (w.div_ceil(k), h.div_ceil(k));
    let mut pixels = Vec::with_capacity(ow * oh * 4);
    let mut sums = vec![[0_u32; 4]; ow];
    for oy in 0..oh {
        sums.fill([0; 4]);
        let rows = oy * h / oh..(oy + 1) * h / oh;
        for row in image.pixels[rows.start * w * 4..rows.end * w * 4].chunks_exact(w * 4) {
            for (ox, s) in sums.iter_mut().enumerate() {
                for px in row[ox * w / ow * 4..(ox + 1) * w / ow * 4].chunks_exact(4) {
                    for (s, v) in s.iter_mut().zip(px) {
                        *s += u32::from(*v);
                    }
                }
            }
        }
        for (ox, s) in sums.iter().enumerate() {
            let n = ((ox + 1) * w / ow - ox * w / ow) * rows.len();
            let n = (n as u32).max(1);
            pixels.extend(s.map(|v| ((v + n / 2) / n) as u8));
        }
    }
    Image {
        width: ow as u32,
        height: oh as u32,
        pixels,
    }
}

fn resolve<'a>(doc: &'a Document, o: &'a Object) -> &'a Object {
    doc.dereference(o).map_or(o, |(_, o)| o)
}

fn get<'a>(doc: &'a Document, d: &'a Dictionary, long: &[u8], short: &[u8]) -> Option<&'a Object> {
    d.get(long)
        .or_else(|_| d.get(short))
        .ok()
        .map(|o| resolve(doc, o))
}

fn int(doc: &Document, d: &Dictionary, long: &[u8], short: &[u8]) -> Option<i64> {
    get(doc, d, long, short).and_then(|o| o.as_i64().ok())
}

/// Reads `bpc`-bit samples MSB first, rows padded to bytes.
struct Samples<'a> {
    data: &'a [u8],
    bpc: u32,
    row_bytes: usize,
}

impl Samples<'_> {
    fn get(&self, row: usize, index: usize) -> u32 {
        let base = row * self.row_bytes;
        match self.bpc {
            8 => u32::from(self.data.get(base + index).copied().unwrap_or(0)),
            16 => {
                let i = base + index * 2;
                u32::from(self.data.get(i).copied().unwrap_or(0)) << 8
                    | u32::from(self.data.get(i + 1).copied().unwrap_or(0))
            }
            b => {
                let bit = index * b as usize;
                let byte = self.data.get(base + bit / 8).copied().unwrap_or(0);
                let shift = 8 - (bit % 8) - b as usize;
                u32::from(byte >> shift) & ((1 << b) - 1)
            }
        }
    }
}

impl Samples<'_> {
    /// Rows of `h` that have data; the others are all zero.
    fn rows(&self, h: usize) -> usize {
        h.min(self.data.len().div_ceil(self.row_bytes.max(1)))
    }
}

/// A picture of more than [`MAX_PIXELS`], each of its pixels the mean of a square of `px`.
/// From row `rows` on every pixel is like the one below the last row.
fn reduced(
    (w, h): (usize, usize),
    rows: usize,
    px: &dyn Fn(usize, usize) -> ([u8; 3], u8),
    p: &Params<'_>,
    dict: &Dictionary,
) -> Image {
    let mut k = 2;
    while (w.div_ceil(k) as u64) * (h.div_ceil(k) as u64) > MAX_PIXELS {
        k += 1;
    }
    let (ow, oh) = (w.div_ceil(k), h.div_ceil(k));
    let mut rgb = Vec::with_capacity(ow * oh);
    let mut alpha = Vec::with_capacity(ow * oh);
    for oy in 0..oh {
        if oy * k > rows {
            let (c, a) = px(0, oy * k);
            rgb.resize(ow * oh, c);
            alpha.resize(ow * oh, a);
            break;
        }
        let mut sums = vec![[0_u32; 5]; ow];
        for y in oy * k..((oy + 1) * k).min(h) {
            for (ox, s) in sums.iter_mut().enumerate() {
                for x in ox * k..((ox + 1) * k).min(w) {
                    let (c, a) = px(x, y);
                    for (v, c) in s.iter_mut().zip([c[0], c[1], c[2], a, 1]) {
                        *v += u32::from(c);
                    }
                }
            }
        }
        for s in sums {
            let mean = |i: usize| ((s[i] + s[4] / 2) / s[4].max(1)) as u8;
            rgb.push([mean(0), mean(1), mean(2)]);
            alpha.push(mean(3));
        }
    }
    finish(&rgb, alpha, ow, oh, p, dict)
}

/// Everything needed to decode one image.
pub(crate) struct Params<'a> {
    pub doc: &'a Document,
    pub dict: &'a Dictionary,
    pub data: &'a [u8],
    /// Colour space resolved by the caller (`None` for stencil masks or JPEGs without one).
    pub space: Option<ColorSpace>,
    /// Fill colour for stencil masks.
    pub fill: [f32; 3],
}

/// Decode an image to premultiplied RGBA.
pub(crate) fn decode(p: &Params<'_>) -> Option<Image> {
    let (doc, dict) = (p.doc, p.dict);
    let width = int(doc, dict, b"Width", b"W")?;
    let height = int(doc, dict, b"Height", b"H")?;
    if width <= 0 || height <= 0 || width > 1 << 16 || height > 1 << 16 {
        return None;
    }
    let (w, h) = (width as usize, height as usize);
    if (w as u64) * (h as u64) > MAX_SOURCE {
        return None;
    }
    if let Some(i) = bigpic38::decode(p, w, h) {
        return Some(i);
    }
    let (bytes, codec) = filters::decode(doc, dict, p.data).ok()?;
    // Bi-level codecs become plain 1-bit samples.
    let (bytes, codec, bilevel) = match codec {
        Some(Codec::Ccitt(params)) => match crate::codecs::ccitt(&bytes, &params, w, h) {
            Some(b) => (b, None, true),
            None => (bytes, Some(Codec::Ccitt(params)), false),
        },
        Some(Codec::Jbig2) => {
            let globals = crate::codecs::jbig2_globals(doc, dict);
            match crate::codecs::jbig2(&bytes, globals.as_deref(), w, h) {
                Some(b) => (b, None, true),
                None => (bytes, Some(Codec::Jbig2), false),
            }
        }
        c => (bytes, c, false),
    };
    let stencil = get(doc, dict, b"ImageMask", b"IM").is_some_and(|o| o.as_bool().unwrap_or(false));
    let decode_arr: Vec<f32> = match get(doc, dict, b"Decode", b"D") {
        Some(Object::Array(a)) => a
            .iter()
            .filter_map(|o| resolve(doc, o).as_float().ok())
            .collect(),
        _ => Vec::new(),
    };
    let jpx = if matches!(codec, Some(Codec::Jpx)) {
        crate::codecs::jpx(&bytes)
    } else {
        None
    };
    // Colour samples: rgb per pixel (0..=255) and alpha.
    let (mut rgb, mut alpha): (Vec<[u8; 3]>, Vec<u8>) = match codec {
        Some(Codec::Dct) => {
            if !dict.has(b"SMask") && !dict.has(b"Mask") {
                if let Some(i) = jpeg_opaque(&bytes) {
                    return Some(i);
                }
            }
            let (rgb, jw, jh) = jpeg(&bytes)?;
            if (jw as u64) * (jh as u64) > MAX_PIXELS {
                let px = |x: usize, y: usize| {
                    let c = rgb.get(y * jw + x).copied().unwrap_or([255; 3]);
                    (c, 255)
                };
                return Some(reduced((jw, jh), jh, &px, p, dict));
            }
            if (jw, jh) != (w, h) {
                // Trust the JPEG's own size.
                return Some(finish(&rgb, vec![255; jw * jh], jw, jh, p, dict));
            }
            let n = rgb.len();
            (rgb, vec![255; n])
        }
        Some(Codec::Jpx) if jpx.is_some() => {
            let (rgb, a, jw, jh) = jpx?;
            if (jw, jh) != (w, h) {
                return Some(finish(&rgb, a, jw, jh, p, dict));
            }
            (rgb, a)
        }
        Some(Codec::Ccitt(_) | Codec::Jpx | Codec::Jbig2) => {
            // Undecodable here: a very light grey box keeps the layout visible.
            let n = w.checked_mul(h)?;
            if n as u64 > MAX_PIXELS {
                return None;
            }
            if stencil {
                (vec![[0; 3]; n], vec![0; n])
            } else {
                (vec![[0xf2, 0xf2, 0xf2]; n], vec![255; n])
            }
        }
        None if stencil => {
            let s = Samples {
                data: &bytes,
                bpc: 1,
                row_bytes: w.div_ceil(8),
            };
            let paint_one = decode_arr.first().is_some_and(|v| *v >= 0.5);
            let c = p.fill.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
            let n = w * h;
            if n as u64 > MAX_PIXELS {
                let px = |x: usize, y: usize| {
                    let on = (s.get(y, x) == 1) == paint_one;
                    (c, if on { 255 } else { 0 })
                };
                return Some(reduced((w, h), s.rows(h), &px, p, dict));
            }
            let mut a = Vec::with_capacity(n);
            for y in 0..h {
                for x in 0..w {
                    let bit = s.get(y, x) == 1;
                    a.push(if bit == paint_one { 255 } else { 0 });
                }
            }
            (vec![c; n], a)
        }
        None => {
            let space = p.space.clone().unwrap_or(ColorSpace::Gray);
            let bpc = if bilevel {
                1
            } else {
                int(doc, dict, b"BitsPerComponent", b"BPC").unwrap_or(8)
            };
            let bpc = match bpc {
                1 | 2 | 4 | 8 | 16 => bpc as u32,
                _ => return None,
            };
            let comps = space.components().max(1);
            let row_bytes = (w * comps * bpc as usize).div_ceil(8);
            let s = Samples {
                data: &bytes,
                bpc,
                row_bytes,
            };
            let n = w * h;
            let max = ((1_u64 << bpc) - 1) as f32;
            let indexed = matches!(space, ColorSpace::Indexed { .. });
            let dmap = |k: usize, v: u32| -> f32 {
                let (d0, d1) = match (decode_arr.get(2 * k), decode_arr.get(2 * k + 1)) {
                    (Some(a), Some(b)) => (*a, *b),
                    _ if indexed => (0.0, max),
                    _ => (0.0, 1.0),
                };
                d0 + v as f32 * (d1 - d0) / max
            };
            // Colour-key mask: samples within the ranges are not painted.
            let ranges: Vec<i64> = match dict.get(b"Mask").ok().map(|o| resolve(doc, o)) {
                Some(Object::Array(ranges)) => ranges
                    .iter()
                    .filter_map(|o| resolve(doc, o).as_i64().ok())
                    .collect(),
                _ => Vec::new(),
            };
            let keyed = ranges.len() >= comps * 2;
            let masked = |x: usize, y: usize| {
                (0..comps).all(|k| {
                    let v = i64::from(s.get(y, x * comps + k));
                    v >= ranges[2 * k] && v <= ranges[2 * k + 1]
                })
            };
            if n as u64 > MAX_PIXELS {
                let lut: Vec<[u8; 3]> = if comps == 1 && bpc <= 8 {
                    let all = 0..=max as u32;
                    all.map(|v| to8(space.rgb(&[dmap(0, v)]))).collect()
                } else {
                    Vec::new()
                };
                let px = |x: usize, y: usize| {
                    let c = if lut.is_empty() {
                        let v: Vec<f32> = (0..comps)
                            .map(|k| dmap(k, s.get(y, x * comps + k)))
                            .collect();
                        to8(space.rgb(&v))
                    } else {
                        lut[(s.get(y, x) as usize).min(lut.len() - 1)]
                    };
                    (c, if keyed && masked(x, y) { 0 } else { 255 })
                };
                return Some(reduced((w, h), s.rows(h), &px, p, dict));
            }
            let mut rgb = Vec::with_capacity(n);
            // One-component images go through a lookup table of every sample value.
            if comps == 1 && bpc <= 8 {
                let lut: Vec<[u8; 3]> = (0..=max as u32)
                    .map(|v| to8(space.rgb(&[dmap(0, v)])))
                    .collect();
                for y in 0..h {
                    for x in 0..w {
                        rgb.push(lut[(s.get(y, x) as usize).min(lut.len() - 1)]);
                    }
                }
            } else if matches!(space, ColorSpace::Rgb) && bpc == 8 && decode_arr.is_empty() {
                for y in 0..h {
                    let row = &bytes.get(y * row_bytes..).unwrap_or(&[]);
                    for x in 0..w {
                        let px = row.get(x * 3..x * 3 + 3).unwrap_or(&[0, 0, 0]);
                        rgb.push([px[0], px[1], px[2]]);
                    }
                }
            } else {
                let mut vals = vec![0.0_f32; comps];
                let mut cache: std::collections::HashMap<Vec<u32>, [u8; 3]> =
                    std::collections::HashMap::new();
                let mut raw = vec![0_u32; comps];
                for y in 0..h {
                    for x in 0..w {
                        for (k, r) in raw.iter_mut().enumerate() {
                            *r = s.get(y, x * comps + k);
                        }
                        let c = if let Some(c) = cache.get(&raw) {
                            *c
                        } else {
                            for (k, v) in vals.iter_mut().enumerate() {
                                *v = dmap(k, raw[k]);
                            }
                            let c = to8(space.rgb(&vals));
                            if cache.len() < 65536 {
                                cache.insert(raw.clone(), c);
                            }
                            c
                        };
                        rgb.push(c);
                    }
                }
            }
            let mut a = vec![255_u8; n];
            if keyed {
                for y in 0..h {
                    for x in 0..w {
                        if masked(x, y) {
                            a[y * w + x] = 0;
                        }
                    }
                }
            }
            (rgb, a)
        }
    };
    if rgb.len() < w * h {
        rgb.resize(w * h, [0; 3]);
    }
    if alpha.len() < w * h {
        alpha.resize(w * h, 255);
    }
    Some(finish(&rgb, alpha, w, h, p, dict))
}

fn to8(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// Apply `/SMask` or a stencil `/Mask`, downsample huge images and premultiply.
fn finish(
    rgb: &[[u8; 3]],
    mut alpha: Vec<u8>,
    w: usize,
    h: usize,
    p: &Params<'_>,
    dict: &Dictionary,
) -> Image {
    let doc = p.doc;
    let soft = dict
        .get(b"SMask")
        .ok()
        .map(|o| resolve(doc, o))
        .and_then(|o| o.as_stream().ok());
    let stencil = dict
        .get(b"Mask")
        .ok()
        .map(|o| resolve(doc, o))
        .and_then(|o| o.as_stream().ok());
    // A mask has no masks of its own (§11.6.5.3); one that names itself would never end.
    let plain = |s: &lopdf::Stream| {
        let mut d = s.dict.clone();
        d.remove(b"SMask");
        d.remove(b"Mask");
        d
    };
    // The error of a mask that cannot be read is told by the document (`Bytes::fault`).
    let data_of = |s| doc.data(s).unwrap_or_default();
    if let Some(s) = soft {
        let data = data_of(s);
        if let Some(m) = decode(&Params {
            doc,
            dict: &plain(s),
            data: &data,
            space: Some(ColorSpace::Gray),
            fill: [0.0; 3],
        }) {
            apply_mask(&mut alpha, w, h, &m, false);
        }
    } else if let Some(s) = stencil {
        let data = data_of(s);
        // Explicit mask: an image mask whose 1 samples (default decode) are not painted.
        if let Some(m) = decode(&Params {
            doc,
            dict: &plain(s),
            data: &data,
            space: None,
            fill: [1.0; 3],
        }) {
            apply_mask(&mut alpha, w, h, &m, true);
        }
    }
    let n = w * h;
    let mut pixels = Vec::with_capacity(n * 4);
    for i in 0..n {
        let a = u16::from(alpha.get(i).copied().unwrap_or(255));
        let c = rgb.get(i).copied().unwrap_or([0; 3]);
        if a == 255 {
            pixels.extend_from_slice(&[c[0], c[1], c[2], 255]);
            continue;
        }
        let pm = |v: u8| ((u16::from(v) * a + 127) / 255) as u8;
        pixels.extend_from_slice(&[pm(c[0]), pm(c[1]), pm(c[2]), a as u8]);
    }
    Image {
        width: w as u32,
        height: h as u32,
        pixels,
    }
}

/// Multiply `alpha` by a mask image sampled to the same size. A soft mask is grey (its
/// luminosity is the alpha); a stencil mask (`/Mask` stream) is opaque where not painted.
fn apply_mask(alpha: &mut [u8], w: usize, h: usize, m: &Image, stencil: bool) {
    let (mw, mh) = (m.width as usize, m.height as usize);
    if mw == 0 || mh == 0 {
        return;
    }
    for y in 0..h {
        let my = (y * mh / h).min(mh - 1);
        for x in 0..w {
            let mx = (x * mw / w).min(mw - 1);
            let px = &m.pixels[(my * mw + mx) * 4..(my * mw + mx) * 4 + 4];
            let v = if stencil {
                // Stencil decoded with paint = 1 samples opaque: 1 means masked out.
                255 - px[3]
            } else {
                px[0]
            };
            let a = &mut alpha[y * w + x];
            *a = ((u16::from(*a) * u16::from(v) + 127) / 255) as u8;
        }
    }
}

/// A colour JPEG without a mask straight to RGBA rows (the usual scan); `None`: the general
/// way ([`jpeg`]) handles it.
fn jpeg_opaque(bytes: &[u8]) -> Option<Image> {
    use zune_jpeg::zune_core::colorspace::ColorSpace as Zcs;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let opts = DecoderOptions::default()
        .jpeg_set_out_colorspace(Zcs::RGBA)
        .set_max_width(1 << 16)
        .set_max_height(1 << 16);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(bytes, opts);
    dec.decode_headers().ok()?;
    let (w, h) = dec.dimensions()?;
    if !matches!(dec.get_input_colorspace()?, Zcs::YCbCr) || (w * h) as u64 > MAX_PIXELS {
        return None;
    }
    let pixels = dec.decode().ok()?;
    (pixels.len() == w * h * 4).then_some(Image {
        width: w as u32,
        height: h as u32,
        pixels,
    })
}

/// Decode JPEG bytes to RGB.
fn jpeg(bytes: &[u8]) -> Option<(Vec<[u8; 3]>, usize, usize)> {
    use zune_jpeg::zune_core::colorspace::ColorSpace as Zcs;
    use zune_jpeg::zune_core::options::DecoderOptions;
    let wide = DecoderOptions::default()
        .set_max_width(1 << 16)
        .set_max_height(1 << 16);
    let mut probe = zune_jpeg::JpegDecoder::new_with_options(bytes, wide);
    probe.decode_headers().ok()?;
    let input = probe.get_input_colorspace()?;
    let cmyk = matches!(input, Zcs::CMYK | Zcs::YCCK);
    // Greyscale JPEGs are decoded as one channel and widened here (the decoder does not
    // expand Luma to RGB: asking for RGB gave one byte per pixel read as three).
    let gray = matches!(input, Zcs::Luma);
    let (w, h) = probe.dimensions()?;
    if (w as u64) * (h as u64) > MAX_JPEG {
        return None;
    }
    let out = if cmyk {
        Zcs::CMYK
    } else if gray {
        Zcs::Luma
    } else {
        Zcs::RGB
    };
    let opts = DecoderOptions::default()
        .jpeg_set_out_colorspace(out)
        .set_max_width(1 << 16)
        .set_max_height(1 << 16);
    let mut dec = zune_jpeg::JpegDecoder::new_with_options(bytes, opts);
    let data = dec.decode().ok()?;
    let (w, h) = dec.dimensions()?;
    let px: Vec<[u8; 3]> = if cmyk {
        // Adobe CMYK JPEGs store inverted values (APP14 "Adobe").
        let inverted = bytes.windows(5).take(4096).any(|w| w == b"Adobe");
        data.chunks_exact(4)
            .map(|c| {
                let v = |i: usize| {
                    let x = f32::from(c[i]) / 255.0;
                    if inverted {
                        1.0 - x
                    } else {
                        x
                    }
                };
                to8(crate::color::cmyk_to_rgb(v(0), v(1), v(2), v(3)))
            })
            .collect()
    } else if gray && data.len() == w * h {
        data.iter().map(|&v| [v, v, v]).collect()
    } else {
        data.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
    };
    Some((px, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_large_picture_is_kept_at_about_the_size_shown() {
        // Left half black, right half white, 2480 x 3508: an A4 page at 300 dots per inch.
        let (w, h) = (2480_usize, 3508_usize);
        let row: Vec<u8> = (0..w)
            .flat_map(|x| [[0, 0, 0, 255], [255; 4]][usize::from(x >= w / 2)])
            .collect();
        let page = Image {
            width: w as u32,
            height: h as u32,
            pixels: row.repeat(h),
        };
        let want = Some((793.0, 1122.0));
        let c = Cut::new(page.clone(), want);
        assert_eq!(
            (c.times, c.image.width, c.image.height),
            (3, 827, 1170),
            "no fewer pixels than are shown"
        );
        assert_eq!(c.image.pixels.len(), 827 * 1170 * 4);
        assert_eq!(c.image.pixels[..4], [0, 0, 0, 255]);
        assert_eq!(c.image.pixels[826 * 4..827 * 4], [255; 4]);
        // Smaller on the screen is served, larger is not; without a size it is left alone.
        assert!(c.serves(want) && c.serves(Some((200.0, 283.0))));
        assert!(!c.serves(Some((1240.0, 1754.0))) && !c.serves(None));
        assert_eq!(*Cut::new(page.clone(), None).image, page);
        assert_eq!(Cut::new(page, Some((4000.0, 5000.0))).times, 1);
        // Small pictures stay as they are.
        assert_eq!(times_smaller((1000, 1000), Some((10.0, 10.0))), 1);
    }

    /// A 24 × 16 colour JPEG (generated).
    const COLOUR_JPEG: &str = "ffd8ffe000104a46494600010100000100010000ffdb0043000a07070807060a0808080b0a0a0b0e18100e0d0d0e1d15161118231f2524221f2221262b372f26293429212230413134393b3e3e3e252e4449433c48373d3e3bffdb0043010a0b0b0e0d0e1c10101c3b2822283b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3b3bffc00011080010001803012200021101031101ffc40017000003010000000000000000000000000000050607ffc40023100001030401040300000000000000000001000211030405211206223132617181ffc40017010003010000000000000000000000000003040506ffc40023110001020600070000000000000000000001020300040511213112415181b1c1e2ffda000c03010002110311003f00cfed307ca3b139b7e9f6868739a00f95536186019c9cdd009adb61a62a546cb8f8084d3ed0682942e4e73a03a9f439c4f90ac1bee252df074cfad22efc80857f430c661cd9d6da3407da12eb9c682b361dbe55e636b2f573c1b8ffd9";

    #[test]
    fn the_short_way_for_colour_jpegs_gives_the_same_colours() {
        let bytes: Vec<u8> = (0..COLOUR_JPEG.len() / 2)
            .map(|i| u8::from_str_radix(&COLOUR_JPEG[2 * i..2 * i + 2], 16).expect("hex"))
            .collect();
        let (rgb, w, h) = jpeg(&bytes).expect("general way");
        let img = jpeg_opaque(&bytes).expect("short way");
        assert_eq!((img.width as usize, img.height as usize), (w, h));
        assert_eq!((w, h), (24, 16));
        for (i, c) in rgb.iter().enumerate() {
            assert_eq!(img.pixels[4 * i..4 * i + 4], [c[0], c[1], c[2], 255]);
        }
    }

    #[test]
    fn gray_rgb_stencil_and_indexed_samples() {
        let doc = Document::from(lopdf::Document::new());
        let mut d = Dictionary::new();
        d.set("Width", 2);
        d.set("Height", 1);
        d.set("BitsPerComponent", 8);
        let img = decode(&Params {
            doc: &doc,
            dict: &d,
            data: &[0, 255],
            space: Some(ColorSpace::Gray),
            fill: [0.0; 3],
        })
        .expect("gray");
        assert_eq!(img.pixels, vec![0, 0, 0, 255, 255, 255, 255, 255]);

        let mut m = Dictionary::new();
        m.set("Width", 3);
        m.set("Height", 1);
        m.set("ImageMask", true);
        let img = decode(&Params {
            doc: &doc,
            dict: &m,
            data: &[0b0100_0000],
            space: None,
            fill: [1.0, 0.0, 0.0],
        })
        .expect("stencil");
        // Sample 0 paints the fill colour, 1 leaves the backdrop.
        assert_eq!(&img.pixels[..8], &[255, 0, 0, 255, 0, 0, 0, 0]);

        let mut k = Dictionary::new();
        k.set("Width", 1);
        k.set("Height", 1);
        k.set("BitsPerComponent", 1);
        k.set("Mask", vec![1.into(), 1.into()]);
        let img = decode(&Params {
            doc: &doc,
            dict: &k,
            data: &[0x80],
            space: Some(ColorSpace::Gray),
            fill: [0.0; 3],
        })
        .expect("colour key");
        assert_eq!(img.pixels[3], 0);
    }
}
