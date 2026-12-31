//! Sizes named inside JPEG 2000 and JBIG2 data, read before the decoders ask for memory of
//! those sizes: a few bytes can declare thousands of components or regions of gigabytes, and
//! memory that cannot be had ends the program.
//! Not seen from here: the sizes of single JBIG2 symbols, which are themselves coded.

/// Largest page, region or stencil (pixels of one bit).
const MAX_BITS: u64 = crate::image::MAX_SOURCE;
/// All regions of one JBIG2 picture together.
const MAX_ALL_BITS: u64 = 8 * MAX_BITS;
/// Cells of a halftone grid (each takes four bytes).
const MAX_CELLS: u64 = 24 * 1024 * 1024;
/// Samples of all components of a JPEG 2000 picture (each takes four bytes).
const MAX_SAMPLES: u64 = 5 * 24 * 1024 * 1024;
/// Tiles × components.
const MAX_TILES: u64 = 1 << 18;
/// Code-blocks of a tile, all components.
const MAX_BLOCKS: u64 = 2_000_000;

fn be(b: &[u8], at: usize, n: usize) -> Option<u64> {
    let part = b.get(at..at.checked_add(n)?)?;
    Some(part.iter().fold(0, |v, x| (v << 8) | u64::from(*x)))
}

/// Whether no segment of embedded JBIG2 data (ITU-T T.88, §7.2) declares a bitmap larger than
/// this app draws.
pub(crate) fn jbig2_is_sane(data: &[u8]) -> bool {
    let (mut at, mut kept, mut all) = (0, 0_u64, 0_u64);
    while let Some((kind, body, len)) = segment(data, at) {
        let end = match len {
            Some(n) => body.saturating_add(n),
            None => unknown_end(data, body),
        };
        let part = &data[body.min(data.len())..end.min(data.len())];
        let area = |x: usize| Some(be(part, x, 4)?.saturating_mul(be(part, x + 4, 4)?));
        match kind {
            // Text, halftone, generic and refinement regions (§7.4.1): width and height first.
            4 | 6 | 7 | 20 | 22 | 23 | 36 | 38 | 39 | 40 | 42 | 43 => {
                let bits = area(0).unwrap_or(0);
                all = all.saturating_add(bits);
                if matches!(kind, 4 | 20 | 36 | 40) {
                    // An intermediate region stays until another one uses it.
                    kept += bits.min(MAX_BITS + 1);
                }
                if bits > MAX_BITS || kept > MAX_BITS || all > MAX_ALL_BITS {
                    return false;
                }
                // The grid of a halftone region (§7.4.5.1.2).
                if matches!(kind, 20 | 22 | 23) && area(18).is_some_and(|c| c > MAX_CELLS) {
                    return false;
                }
            }
            // A pattern dictionary (§7.4.4): patterns of no size could be without number.
            16 if part.get(1) == Some(&0) || part.get(2) == Some(&0) => return false,
            // Page information (§7.4.8); an unknown height follows from the stripes.
            48 if be(part, 4, 4) != Some(0xffff_ffff) && area(0).is_some_and(|b| b > MAX_BITS) => {
                return false;
            }
            _ => {}
        }
        at = end;
    }
    true
}

/// Kind, place of the data and its length (`None`: unknown) of the segment at `at` (§7.2).
fn segment(b: &[u8], at: usize) -> Option<(u8, usize, Option<usize>)> {
    let number = be(b, at, 4)?;
    let flags = *b.get(at + 4)?;
    let short = be(b, at + 5, 1)?;
    let (refs, mut p) = if short >> 5 == 7 {
        let n = be(b, at + 5, 4)? & 0x1fff_ffff;
        (n, at + 9 + (n as usize + 1).div_ceil(8))
    } else {
        (short >> 5, at + 6)
    };
    let wide = match number {
        0..=256 => 1,
        257..=65536 => 2,
        _ => 4,
    };
    p += refs as usize * wide + if flags & 0x40 == 0 { 1 } else { 4 };
    let len = be(b, p, 4)?;
    let len = (len != 0xffff_ffff).then_some(len as usize);
    Some((flags & 0x3f, p + 4, len))
}

/// The end of a generic region of unknown length (§7.2.7): its end mark and a row count.
fn unknown_end(b: &[u8], body: usize) -> usize {
    let mmr = b.get(body + 17).is_some_and(|f| f & 1 != 0);
    let mark: [u8; 2] = if mmr { [0, 0] } else { [0xff, 0xac] };
    let from = (body + 18).min(b.len());
    b[from..]
        .windows(2)
        .position(|w| w == mark)
        .map_or(b.len(), |k| from + k + 6)
}

/// Whether JPEG 2000 data (ITU-T T.800, Annexes A and I) declares no more samples, tiles and
/// code-blocks than this app reads.
pub(crate) fn jpx_is_sane(data: &[u8]) -> bool {
    const START: &[u8] = b"\xff\x4f\xff\x51";
    if data.starts_with(START) {
        return codestream_is_sane(data, 0);
    }
    let mut streams = Vec::new();
    let mut channels = 0;
    boxes(data, &mut |kind, body| match kind {
        b"jp2c" => streams.push(body),
        b"jp2h" => boxes(body, &mut |kind, body| {
            if kind == b"cmap" {
                // Component mapping (§I.5.3.5): four bytes a channel, each a whole picture.
                channels = channels.max(body.len() as u64 / 4);
            }
        }),
        _ => {}
    });
    streams.iter().all(|s| codestream_is_sane(s, channels))
}

/// The boxes of a JP2 file (§I.4).
fn boxes<'a>(b: &'a [u8], each: &mut dyn FnMut(&[u8], &'a [u8])) {
    let mut at = 0;
    while let (Some(len), Some(kind)) = (be(b, at, 4), b.get(at + 4..at + 8)) {
        let (head, len) = match len {
            0 => (8, (b.len() - at) as u64),
            1 => (16, be(b, at + 8, 8).unwrap_or(0)),
            n => (8, n),
        };
        if len < head as u64 {
            break;
        }
        let end = at.saturating_add(len as usize).min(b.len());
        each(kind, b.get(at + head..end).unwrap_or(&[]));
        at = end;
    }
}

fn codestream_is_sane(b: &[u8], channels: u64) -> bool {
    // SIZ (§A.5.1).
    let side = |at| be(b, at, 4);
    let (Some(x1), Some(y1), Some(x0), Some(y0)) = (side(8), side(12), side(16), side(20)) else {
        return false;
    };
    let (Some(tw), Some(th), Some(tx), Some(ty)) = (side(24), side(28), side(32), side(36)) else {
        return false;
    };
    let Some(parts) = be(b, 40, 2) else {
        return false;
    };
    if x0 >= x1 || y0 >= y1 || tw == 0 || th == 0 || parts == 0 {
        return false;
    }
    // Components all sampled alike make a smaller picture.
    let step = |k: u64| be(b, 42 + k as usize * 3 + 1, 2);
    let first = step(0).unwrap_or(0x0101);
    let alike = (1..parts).all(|k| step(k) == Some(first));
    let (dx, dy) = if alike {
        ((first >> 8).max(1), (first & 0xff).max(1))
    } else {
        (1, 1)
    };
    let (w, h) = ((x1 - x0).div_ceil(dx), (y1 - y0).div_ceil(dy));
    let tiles = x1.saturating_sub(tx).div_ceil(tw) * y1.saturating_sub(ty).div_ceil(th);
    if (w * h).saturating_mul(parts.max(channels)) > MAX_SAMPLES
        || tiles.saturating_mul(parts) > MAX_TILES
    {
        return false;
    }
    let tile = (w.min(tw), h.min(th));
    let mut at = 4 + be(b, 4, 2).unwrap_or(2) as usize;
    let mut part_end = None;
    while let (Some(mark), Some(len)) = (be(b, at, 2), be(b, at + 2, 2)) {
        let body = at + 4;
        match mark {
            // SOT (§A.4.2): the length of the whole part, 0 to the end.
            0xff90 => {
                part_end = match be(b, body + 2, 4) {
                    Some(0) | None => None,
                    Some(n) => at.checked_add(n as usize),
                };
            }
            // SOD: the packets, then the next part.
            0xff93 => match part_end {
                Some(end) if end > at => {
                    at = end;
                    continue;
                }
                _ => break,
            },
            // COD (§A.6.1) and COC (§A.6.2).
            0xff52 | 0xff53 => {
                let coc = mark == 0xff53;
                let (style, from) = match (coc, parts > 256) {
                    (false, _) => (body, body + 5),
                    (true, false) => (body + 1, body + 2),
                    (true, true) => (body + 2, body + 3),
                };
                let own = b.get(style).is_some_and(|s| s & 1 != 0);
                if blocks(b, from, own, tile).saturating_mul(parts) > MAX_BLOCKS {
                    return false;
                }
            }
            _ => {}
        }
        at += 2 + (len as usize).max(2);
    }
    true
}

/// Code-blocks of a tile component of `w` × `h` with the parameters at `at` (Table A.15);
/// `own`: precincts are given for every resolution.
fn blocks(data: &[u8], at: usize, own: bool, tile: (u64, u64)) -> u64 {
    let get = |k: usize| u32::from(data.get(at + k).copied().unwrap_or(0));
    let levels = get(0).min(32);
    let (cx, cy) = ((get(1) & 15) + 2, (get(2) & 15) + 2);
    (0..=levels)
        .map(|level| {
            let (px, py) = if own {
                let sizes = get(5 + level as usize);
                (sizes & 15, sizes >> 4)
            } else {
                (15, 15)
            };
            // The bands of the upper resolutions are half as large as their precincts.
            let half = u32::from(level > 0);
            let across = |side: u64, precinct: u32, block: u32| {
                let side = side.div_ceil(1 << (levels - level));
                side.div_ceil(1 << block.min(precinct.saturating_sub(half)))
            };
            across(tile.0, px, cx).saturating_mul(across(tile.1, py, cy))
        })
        .fold(0, u64::saturating_add)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(kind: u8, w: u32, h: u32, more: &[u8]) -> Vec<u8> {
        let mut body = Vec::new();
        for v in [w, h, 0, 0] {
            body.extend(v.to_be_bytes());
        }
        body.push(0);
        body.extend(more);
        let mut b = vec![0, 0, 0, 1, kind, 0, 1];
        b.extend((body.len() as u32).to_be_bytes());
        b.extend(body);
        b
    }

    fn siz(w: u32, h: u32, tile: u32, parts: u16) -> Vec<u8> {
        let mut b = b"\xff\x4f\xff\x51".to_vec();
        b.extend((38 + 3 * parts).to_be_bytes());
        b.extend([0, 0]);
        for v in [w, h, 0, 0, tile, tile, 0, 0] {
            b.extend(v.to_be_bytes());
        }
        b.extend(parts.to_be_bytes());
        for _ in 0..parts {
            b.extend([7, 1, 1]);
        }
        b
    }

    #[test]
    fn regions_of_gigabytes_are_no_picture() {
        assert!(jbig2_is_sane(&region(38, 2480, 3508, &[0])));
        assert!(!jbig2_is_sane(&region(38, 65_535, 65_535, &[0])));
        // Behind a sound one, and many that are kept.
        let mut b = region(38, 2480, 3508, &[0]);
        b.extend(region(6, 65_535, 65_535, &[0]));
        assert!(!jbig2_is_sane(&b));
        assert!(jbig2_is_sane(&region(36, 20_000, 20_000, &[0])));
        assert!(!jbig2_is_sane(&region(36, 20_000, 20_000, &[0]).repeat(2)));
        // A grid of four thousand million cells on a small region.
        let mut grid = vec![0];
        grid.extend([0, 0, 255, 255, 0, 0, 255, 255]);
        assert!(!jbig2_is_sane(&region(22, 100, 100, &grid)));
        // A region of unknown length is passed over.
        let mut b = region(38, 100, 100, &[0, 1, 2, 3, 0xff, 0xac, 0, 0, 0, 100]);
        b[7..11].fill(0xff);
        assert!(jbig2_is_sane(&b));
        b.extend(region(38, 65_535, 65_535, &[0]));
        assert!(!jbig2_is_sane(&b));
    }

    #[test]
    fn jpeg_2000_of_many_parts_is_no_picture() {
        assert!(jpx_is_sane(&siz(4000, 5000, 5000, 3)));
        assert!(!jpx_is_sane(&siz(4000, 5000, 5000, 16_000)));
        assert!(!jpx_is_sane(&siz(100_000, 100_000, 100_000, 3)));
        assert!(!jpx_is_sane(&siz(4000, 5000, 1, 3)));
        // Precincts of one pixel.
        let cod = |p: u8| {
            let mut b = siz(4000, 5000, 5000, 3);
            b.extend([0xff, 0x52, 0, 17, 1, 0, 0, 1, 0, 4, 4, 4, 0, 1]);
            b.extend([p; 5]);
            b
        };
        assert!(jpx_is_sane(&cod(0x88)));
        assert!(!jpx_is_sane(&cod(0)));
        // In a file, with the colours of a palette shown ten thousand times.
        let boxed = |kind: &[u8], body: &[u8]| {
            let mut b = (body.len() as u32 + 8).to_be_bytes().to_vec();
            b.extend(kind);
            b.extend(body);
            b
        };
        let file = |maps: usize| {
            let mut b = boxed(b"jP  ", b"\r\n\x87\n");
            b.extend(boxed(b"jp2h", &boxed(b"cmap", &vec![0; maps * 4])));
            b.extend(boxed(b"jp2c", &cod(0x88)));
            b
        };
        assert!(jpx_is_sane(&file(3)));
        assert!(!jpx_is_sane(&file(10_000)));
    }
}
