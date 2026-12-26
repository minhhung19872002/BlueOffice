//! Cropping of pictures: ODF 1.3 Part 3, §20.186 `fo:clip` cuts lengths off the picture at its
//! own size, `DrawingML` (ECMA-376 Part 1, §20.1.8.55 srcRect) parts of it.

use crate::units::{fmt_num, parse_length};

/// Points in an inch, and the pixels there are when the picture does not say.
const INCH: f64 = 72.0;
const DEFAULT_DPI: f64 = 96.0;

fn be16(b: &[u8], at: usize) -> Option<f64> {
    let b = b.get(at..at + 2)?;
    Some(f64::from(u16::from_be_bytes([b[0], b[1]])))
}

fn be32(b: &[u8], at: usize) -> Option<f64> {
    let b = b.get(at..at + 4)?;
    Some(f64::from(u32::from_be_bytes([b[0], b[1], b[2], b[3]])))
}

/// Width and height in points of a PNG, JPEG, GIF or BMP picture at its own resolution.
pub(crate) fn natural_size(b: &[u8]) -> Option<(f64, f64)> {
    let ((w, h), dpi) = if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        png(b)?
    } else if b.starts_with(&[0xFF, 0xD8]) {
        jpeg(b)?
    } else if b.starts_with(b"GIF8") {
        let le = |at: usize| {
            Some(f64::from(u16::from_le_bytes([
                *b.get(at)?,
                *b.get(at + 1)?,
            ])))
        };
        ((le(6)?, le(8)?), None)
    } else if b.starts_with(b"BM") {
        let le = |at: usize| {
            let b = b.get(at..at + 4)?;
            Some(f64::from(
                i32::from_le_bytes([b[0], b[1], b[2], b[3]]).unsigned_abs(),
            ))
        };
        ((le(18)?, le(22)?), None)
    } else {
        return None;
    };
    let (dx, dy) = dpi
        .filter(|(x, y)| *x > 1.0 && *y > 1.0)
        .unwrap_or((DEFAULT_DPI, DEFAULT_DPI));
    (w > 0.0 && h > 0.0).then_some((w * INCH / dx, h * INCH / dy))
}

type Pixels = ((f64, f64), Option<(f64, f64)>);

/// ISO/IEC 15948 §11.2.2 IHDR and §11.3.5.3 pHYs (pixels per metre).
fn png(b: &[u8]) -> Option<Pixels> {
    let size = (be32(b, 16)?, be32(b, 20)?);
    let mut at = 8usize;
    while let Some(kind) = b.get(at + 4..at + 8) {
        if kind == b"IDAT" {
            break;
        }
        if kind == b"pHYs" && b.get(at + 16) == Some(&1) {
            let dpi = |v: f64| v * 0.0254;
            return Some((size, Some((dpi(be32(b, at + 8)?), dpi(be32(b, at + 12)?)))));
        }
        let len = b.get(at..at + 4)?;
        let len = u32::from_be_bytes([len[0], len[1], len[2], len[3]]) as usize;
        at = at.checked_add(len)?.checked_add(12)?;
    }
    Some((size, None))
}

/// ITU-T T.81 §B.2.2 frame header and the density of its JFIF segment (ITU-T T.871 §10.1).
fn jpeg(b: &[u8]) -> Option<Pixels> {
    let mut at = 2usize;
    let mut dpi = None;
    loop {
        if *b.get(at)? != 0xFF {
            return None;
        }
        let marker = *b.get(at + 1)?;
        if marker == 0xFF {
            at += 1;
            continue;
        }
        if marker == 0xE0 && b.get(at + 4..at + 9) == Some(b"JFIF\0") {
            let per_inch = match b.get(at + 11) {
                Some(1) => 1.0,
                Some(2) => 2.54,
                _ => 0.0,
            };
            dpi = Some((be16(b, at + 12)? * per_inch, be16(b, at + 14)? * per_inch));
        }
        // SOF0–SOF15 without DHT, JPG and DAC.
        if (0xC0..=0xCF).contains(&marker) && ![0xC4, 0xC8, 0xCC].contains(&marker) {
            return Some(((be16(b, at + 7)?, be16(b, at + 5)?), dpi));
        }
        let len = b.get(at + 2..at + 4)?;
        at += 2 + usize::from(u16::from_be_bytes([len[0], len[1]]));
    }
}

/// `fo:clip` of a picture cut by `[left, top, right, bottom]` thousandths of a percent.
pub(crate) fn clip(crop: [i32; 4], bytes: &[u8]) -> Option<String> {
    if crop == [0; 4] {
        return None;
    }
    let (w, h) = natural_size(bytes)?;
    let part = |i: usize, of: f64| fmt_num(f64::from(crop[i]) / 100_000.0 * of, 4);
    Some(format!(
        r#" fo:clip="rect({}pt, {}pt, {}pt, {}pt)""#,
        part(1, h),
        part(2, w),
        part(3, h),
        part(0, w)
    ))
}

/// The parts of the picture `fo:clip` cuts off, as [`clip`] takes them.
#[allow(clippy::cast_possible_truncation)] // clamped
pub(crate) fn crop(clip: &str, bytes: &[u8]) -> Option<[i32; 4]> {
    let inner = clip.trim().strip_prefix("rect")?.trim_start();
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let sides: Vec<f64> = inner
        .split([',', ' '])
        .filter(|s| !s.is_empty())
        .map(|s| {
            // A length in twips is too coarse for a small picture.
            s.strip_suffix("pt")
                .and_then(|v| v.parse::<f64>().ok())
                .or_else(|| parse_length(s).map(|t| f64::from(t.0) / 20.0))
                .unwrap_or(0.0)
        })
        .collect();
    let [top, right, bottom, left] = sides[..] else {
        return None;
    };
    let (w, h) = natural_size(bytes)?;
    let part = |v: f64, of: f64| (v / of * 100_000.0).round().clamp(-1e6, 1e5) as i32;
    let c = [part(left, w), part(top, h), part(right, w), part(bottom, h)];
    (c != [0; 4] && c[0] + c[2] < 100_000 && c[1] + c[3] < 100_000).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 200 × 100 PNG header, at `ppm` pixels per metre.
    fn png(ppm: Option<u32>) -> Vec<u8> {
        let mut b = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13];
        b.extend(b"IHDR");
        b.extend(200u32.to_be_bytes());
        b.extend(100u32.to_be_bytes());
        b.extend([8, 2, 0, 0, 0, 0, 0, 0, 0]);
        if let Some(p) = ppm {
            b.extend([0, 0, 0, 9]);
            b.extend(b"pHYs");
            b.extend(p.to_be_bytes());
            b.extend(p.to_be_bytes());
            b.extend([1, 0, 0, 0, 0]);
        }
        b.extend([0, 0, 0, 0]);
        b.extend(b"IDAT");
        b
    }

    #[test]
    fn natural_sizes() {
        assert_eq!(natural_size(&png(None)), Some((150.0, 75.0)));
        let (w, _) = natural_size(&png(Some(11811))).unwrap_or_default();
        assert!((w - 48.0).abs() < 0.01, "{w}");
        let jpeg = [
            &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16][..],
            b"JFIF\0",
            &[
                1, 1, 1, 0, 72, 0, 72, 0, 0, 0xFF, 0xC0, 0, 17, 8, 0, 50, 0, 40,
            ],
        ]
        .concat();
        assert_eq!(natural_size(&jpeg), Some((40.0, 50.0)));
        assert_eq!(natural_size(b"GIF89a\x60\0\x30\0"), Some((72.0, 36.0)));
        // Cut short, or nothing known.
        assert_eq!(natural_size(&jpeg[..20]), None);
        assert_eq!(natural_size(b"<svg/>"), None);
    }

    #[test]
    fn a_crop_is_a_clip() {
        let c = [10_000, 5_000, 20_000, 0];
        let png = png(None);
        let x = clip(c, &png).unwrap_or_default();
        assert_eq!(x, r#" fo:clip="rect(3.75pt, 30pt, 0pt, 15pt)""#);
        assert_eq!(crop("rect(3.75pt, 30pt, 0pt, 15pt)", &png), Some(c));
        assert_eq!(crop("rect(0in 0in 0in 1in)", &png), Some([48_000, 0, 0, 0]));
        assert_eq!(crop("auto", &png), None);
        assert_eq!(crop("rect(0pt, 0pt, 0pt, 0pt)", &png), None);
        assert_eq!(crop("rect(0pt, 90pt, 0pt, 90pt)", &png), None);
        assert_eq!(clip([0; 4], &png), None);
    }
}
