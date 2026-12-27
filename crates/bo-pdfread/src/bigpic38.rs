//! Round 38: pictures of large drawings and maps. One of 16803 × 13200 CMYK pixels is 887 MB
//! unpacked: it is unpacked row by row and made smaller on the way, so that the whole of it
//! shows and only the smaller picture is in memory (ISO 32000-1 §7.4.4, §8.9.5).
use super::{finish, int, resolve, to8, Image, Params, MAX_PIXELS};
use crate::color::ColorSpace;
use crate::filters::{chain, paeth};
use lopdf::Object;
use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};

/// How a row was changed before it was packed (§7.4.4.4).
#[derive(Clone, Copy, PartialEq)]
enum Predictor {
    None,
    Tiff,
    Png,
}

/// Sums up rows of samples into the pixels of the smaller picture.
struct Shrink {
    comps: usize,
    /// Pixels of a row, and how many times smaller the picture gets.
    w: usize,
    k: usize,
    /// The colour of each sample value when there is one component.
    lut: Vec<[u8; 3]>,
    sums: Vec<u32>,
    rows: u32,
    /// Finished pixels: the mean of the samples, or the colour with `lut`.
    out: Vec<u8>,
}

impl Shrink {
    fn row(&mut self, row: &[u8]) {
        let parts = if self.lut.is_empty() { self.comps } else { 3 };
        let step = self.k * self.comps;
        for (s, px) in self.sums.chunks_exact_mut(parts).zip(row.chunks(step)) {
            if self.lut.is_empty() {
                for p in px.chunks_exact(parts) {
                    for (s, v) in s.iter_mut().zip(p) {
                        *s += u32::from(*v);
                    }
                }
            } else {
                for v in px {
                    for (s, c) in s.iter_mut().zip(self.lut[usize::from(*v)]) {
                        *s += u32::from(c);
                    }
                }
            }
        }
        self.rows += 1;
        if self.rows as usize == self.k {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.rows == 0 {
            return;
        }
        let parts = if self.lut.is_empty() { self.comps } else { 3 };
        for (x, s) in self.sums.chunks_exact_mut(parts).enumerate() {
            let wide = self.k.min(self.w - x * self.k) as u32;
            let n = (wide * self.rows).max(1);
            self.out.extend(s.iter().map(|v| ((v + n / 2) / n) as u8));
            s.fill(0);
        }
        self.rows = 0;
    }
}

/// Undo `predictor` on `row` (without the byte that names the PNG one, `kind`).
fn restore(predictor: Predictor, kind: u8, row: &mut [u8], above: &[u8], bpp: usize) {
    match predictor {
        Predictor::None => {}
        Predictor::Tiff => {
            for i in bpp..row.len() {
                row[i] = row[i].wrapping_add(row[i - bpp]);
            }
        }
        Predictor::Png => {
            for i in 0..row.len() {
                let (a, c) = if i >= bpp {
                    (row[i - bpp], above[i - bpp])
                } else {
                    (0, 0)
                };
                let b = above[i];
                row[i] = row[i].wrapping_add(match kind {
                    1 => a,
                    2 => b,
                    3 => u16::from(a).midpoint(u16::from(b)) as u8,
                    4 => paeth(a, b, c),
                    _ => 0,
                });
            }
        }
    }
}

/// The picture of `w` × `h` pixels made smaller; none when it is not one of these (small,
/// packed in another way, with colours that are left out).
pub(super) fn decode(p: &Params<'_>, w: usize, h: usize) -> Option<Image> {
    let (doc, dict) = (p.doc, p.dict);
    if (w as u64) * (h as u64) <= MAX_PIXELS
        || int(doc, dict, b"BitsPerComponent", b"BPC") != Some(8)
    {
        return None;
    }
    if matches!(
        dict.get(b"Mask").map(|o| resolve(doc, o)),
        Ok(Object::Array(_))
    ) {
        return None;
    }
    let filters = chain(doc, dict);
    let [(b"FlateDecode" | b"Fl", parms)] = filters[..] else {
        return None;
    };
    let space = p.space.clone()?;
    let comps = space.components();
    if comps == 0 || comps > 32 {
        return None;
    }
    let parm = |key: &[u8], or: i64| {
        let v = parms.and_then(|d| d.get(key).ok());
        v.and_then(|o| resolve(doc, o).as_i64().ok()).unwrap_or(or)
    };
    let predictor = match parm(b"Predictor", 1) {
        ..2 => Predictor::None,
        2 => Predictor::Tiff,
        _ => Predictor::Png,
    };
    let fits = parm(b"Colors", 1) == comps as i64
        && parm(b"Columns", 1) == w as i64
        && parm(b"BitsPerComponent", 8) == 8;
    if predictor != Predictor::None && !fits {
        return None;
    }
    let ranges: Vec<f32> = match dict.get(b"Decode").or_else(|_| dict.get(b"D")) {
        Ok(o) => match resolve(doc, o) {
            Object::Array(a) => a
                .iter()
                .filter_map(|o| resolve(doc, o).as_float().ok())
                .collect(),
            _ => Vec::new(),
        },
        Err(_) => Vec::new(),
    };
    let indexed = matches!(space, ColorSpace::Indexed { .. });
    let value = |k: usize, v: u8| -> f32 {
        let (a, b) = match (ranges.get(2 * k), ranges.get(2 * k + 1)) {
            (Some(a), Some(b)) => (*a, *b),
            _ if indexed => (0.0, 255.0),
            _ => (0.0, 1.0),
        };
        a + f32::from(v) * (b - a) / 255.0
    };
    let mut k = 2;
    while (w.div_ceil(k) as u64) * (h.div_ceil(k) as u64) > MAX_PIXELS {
        k += 1;
    }
    let (ow, oh) = (w.div_ceil(k), h.div_ceil(k));
    let lut: Vec<[u8; 3]> = if comps == 1 {
        (0..=255).map(|v| to8(space.rgb(&[value(0, v)]))).collect()
    } else {
        Vec::new()
    };
    let parts = if lut.is_empty() { comps } else { 3 };
    let mut all = Shrink {
        comps,
        w,
        k,
        lut,
        sums: vec![0; ow * parts],
        rows: 0,
        out: Vec::with_capacity(ow * oh * parts),
    };
    let tag = usize::from(predictor == Predictor::Png);
    let mut row = vec![0_u8; tag + w * comps];
    let mut above = vec![0_u8; w * comps];
    let (mut have, mut rows, mut pos) = (0, 0, 0);
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    let mut piece = vec![0_u8; 1 << 16];
    while rows < h {
        let r = inflate(&mut state, &p.data[pos..], &mut piece, MZFlush::None);
        pos += r.bytes_consumed;
        let mut new = &piece[..r.bytes_written];
        while !new.is_empty() && rows < h {
            let n = new.len().min(row.len() - have);
            row[have..have + n].copy_from_slice(&new[..n]);
            have += n;
            new = &new[n..];
            if have == row.len() {
                let kind = row[0];
                restore(predictor, kind, &mut row[tag..], &above, comps);
                all.row(&row[tag..]);
                above.copy_from_slice(&row[tag..]);
                (have, rows) = (0, rows + 1);
            }
        }
        let stuck = r.bytes_consumed == 0 && r.bytes_written == 0;
        if stuck || !matches!(r.status, Ok(MZStatus::Ok)) {
            break;
        }
    }
    if rows == 0 {
        // Not packed as it says: read as any other.
        return None;
    }
    all.flush();
    let mut out = all.out;
    out.resize(ow * oh * parts, 0);
    let rgb: Vec<[u8; 3]> = if parts == 3 && (comps == 1 || space_is_rgb(&space, &ranges)) {
        out.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
    } else {
        let mut vals = vec![0.0_f32; comps];
        // Neighbours are often of one colour.
        let mut last: (&[u8], [u8; 3]) = (&[], [0; 3]);
        out.chunks_exact(comps)
            .map(|c| {
                if last.0 != c {
                    for (i, v) in vals.iter_mut().enumerate() {
                        *v = value(i, c[i]);
                    }
                    last = (c, to8(space.rgb(&vals)));
                }
                last.1
            })
            .collect()
    };
    Some(finish(&rgb, vec![255; ow * oh], ow, oh, p, dict))
}

fn space_is_rgb(space: &ColorSpace, ranges: &[f32]) -> bool {
    matches!(space, ColorSpace::Rgb) && ranges.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Document;
    use lopdf::Dictionary;

    /// `rows` rows of a picture 6000 wide: white at the left, `ink` at the right.
    fn packed(rows: usize, comps: usize, ink: &[u8], predictor: i64) -> (Dictionary, Vec<u8>) {
        let w = 6000;
        let mut raw = Vec::new();
        for _ in 0..rows {
            let mut row: Vec<u8> = (0..w)
                .flat_map(|x| {
                    if x < w / 2 {
                        vec![0; comps]
                    } else {
                        ink.to_vec()
                    }
                })
                .collect();
            if predictor == 2 {
                for i in (comps..row.len()).rev() {
                    row[i] = row[i].wrapping_sub(row[i - comps]);
                }
            } else if predictor > 9 {
                // Sub in every row.
                for i in (comps..row.len()).rev() {
                    row[i] = row[i].wrapping_sub(row[i - comps]);
                }
                raw.push(1);
            }
            raw.extend(row);
        }
        let mut parms = Dictionary::new();
        parms.set("Predictor", predictor);
        parms.set("Colors", comps as i64);
        parms.set("Columns", w as i64);
        let mut d = Dictionary::new();
        d.set("Filter", Object::Name(b"FlateDecode".to_vec()));
        d.set("DecodeParms", parms);
        d.set("BitsPerComponent", 8);
        d.set("Width", w as i64);
        d.set("Height", 5000);
        (d, miniz_oxide::deflate::compress_to_vec_zlib(&raw, 1))
    }

    fn picture(d: &Dictionary, data: &[u8], space: ColorSpace) -> Image {
        let doc = Document::from(lopdf::Document::new());
        let p = Params {
            doc: &doc,
            dict: d,
            data,
            space: Some(space),
            fill: [0.0; 3],
        };
        decode(&p, 6000, 5000).expect("one of these")
    }

    fn at(i: &Image, x: u32, y: u32) -> [u8; 4] {
        let n = ((y * i.width + x) * 4) as usize;
        i.pixels[n..n + 4].try_into().expect("pixel")
    }

    #[test]
    fn a_large_picture_is_made_smaller_while_it_is_unpacked() {
        for predictor in [1, 2, 15] {
            let (d, data) = packed(5000, 4, &[0, 0, 0, 255], predictor);
            let i = picture(&d, &data, ColorSpace::Cmyk);
            assert_eq!((i.width, i.height), (3000, 2500));
            assert_eq!(at(&i, 10, 2499), [255; 4], "{predictor}");
            assert!(at(&i, 2990, 2499)[0] < 60, "{predictor}");
        }
        let (d, data) = packed(5000, 1, &[128], 1);
        let i = picture(&d, &data, ColorSpace::Gray);
        assert_eq!(at(&i, 10, 10), [0, 0, 0, 255]);
        assert_eq!(at(&i, 2990, 10), [128, 128, 128, 255]);
    }

    #[test]
    fn a_torn_one_shows_what_there_is() {
        let (d, data) = packed(1000, 3, &[255, 0, 0], 1);
        let i = picture(&d, &data[..data.len() - 40], ColorSpace::Rgb);
        assert_eq!(at(&i, 2990, 100), [255, 0, 0, 255]);
        assert_eq!(at(&i, 2990, 2400), [0, 0, 0, 255]);
        assert_eq!(i.pixels.len(), 3000 * 2500 * 4);
    }
}
