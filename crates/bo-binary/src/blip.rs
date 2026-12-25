//! Pictures in [MS-ODRAW] §2.2.32 OfficeArtFBSE → files of pictures.

use crate::bytes::{i32_at, slice, u32_at, u8_at};
use crate::ppt::header;

/// Largest picture after decompression.
const MAX_PICTURE: usize = 128 << 20;

/// A picture as a file.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Picture {
    pub data: Vec<u8>,
    /// Extension of its file name.
    pub ext: &'static str,
}

/// The picture an OfficeArtFBSE has in it.
pub(crate) fn picture(fbse: &[u8]) -> Option<Picture> {
    let name = usize::from(u8_at(fbse, 33).ok()?);
    let blip = fbse.get(36 + name..)?;
    let h = header(blip, 0).ok()?;
    let body = slice(blip, 8, h.len).ok()?;
    // One checksum of the picture before the data, or two.
    let two = matches!(
        h.instance,
        0x3D5 | 0x217 | 0x543 | 0x46B | 0x6E3 | 0x6E1 | 0x7A9
    );
    let at = if two { 32 } else { 16 };
    match h.typ {
        // OfficeArtBlipEMF, OfficeArtBlipWMF
        0xF01A => Some(Picture {
            data: metafile(body, at)?,
            ext: "emf",
        }),
        0xF01B => {
            let data = metafile(body, at)?;
            let mut file = placeable(body, at + 4)?;
            file.extend(data);
            Some(Picture {
                data: file,
                ext: "wmf",
            })
        }
        // OfficeArtBlipJPEG, OfficeArtBlipPNG, OfficeArtBlipDIB: a tag byte, then the file.
        0xF01D | 0xF02A => plain(body, at + 1, &[0xFF, 0xD8], "jpeg"),
        0xF01E => plain(body, at + 1, b"\x89PNG", "png"),
        0xF01F => Some(Picture {
            data: bitmap(body.get(at + 1..)?)?,
            ext: "bmp",
        }),
        _ => None,
    }
}

fn plain(body: &[u8], at: usize, start: &[u8], ext: &'static str) -> Option<Picture> {
    let data = body.get(at..).filter(|d| d.starts_with(start))?;
    Some(Picture {
        data: data.to_vec(),
        ext,
    })
}

/// OfficeArtMetafileHeader at `at`: size, bounds, size in EMU, stored size, compression, filter.
fn metafile(body: &[u8], at: usize) -> Option<Vec<u8>> {
    let size = u32_at(body, at).ok()? as usize;
    let data = body.get(at + 34..)?;
    match u8_at(body, at + 32).ok()? {
        0 => miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(data, size.min(MAX_PICTURE))
            .ok(),
        0xFE => Some(data.to_vec()),
        _ => None,
    }
}

/// The header a `.wmf` file has before the metafile: its bounds and a checksum.
fn placeable(body: &[u8], bounds: usize) -> Option<Vec<u8>> {
    let mut words: Vec<u16> = vec![0xCDD7, 0x9AC6, 0];
    for k in 0..4 {
        let v = i32_at(body, bounds + 4 * k).ok()?;
        let v = i16::try_from(v.clamp(-32_768, 32_767)).ok()?;
        words.push(v.cast_unsigned());
    }
    words.extend([1440, 0, 0]);
    words.push(words.iter().fold(0, |a, w| a ^ w));
    Some(words.iter().flat_map(|w| w.to_le_bytes()).collect())
}

/// A bitmap without the 14 bytes a `.bmp` file begins with.
fn bitmap(dib: &[u8]) -> Option<Vec<u8>> {
    let header = u32_at(dib, 0).ok()?;
    let bits = crate::bytes::u16_at(dib, 14).ok()?;
    if header != 40 {
        return None;
    }
    let masks = if u32_at(dib, 16).ok()? == 3 { 12 } else { 0 };
    let used = u32_at(dib, 32).ok()?;
    let colors = match used {
        0 if bits <= 8 => 1 << bits,
        n => n.min(256),
    };
    let start = 14 + header + masks + colors * 4;
    let size = u32::try_from(dib.len()).ok()?.checked_add(14)?;
    let mut out = b"BM".to_vec();
    for v in [size, 0, start] {
        out.extend(v.to_le_bytes());
    }
    out.extend_from_slice(dib);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bitmap_gets_the_start_of_its_file() {
        let mut dib = vec![0; 40];
        dib[0] = 40;
        dib[14] = 8;
        dib.extend([0; 1024 + 4]);
        let file = bitmap(&dib).unwrap();
        assert_eq!(&file[..2], b"BM");
        assert_eq!(u32_at(&file, 2).ok(), u32::try_from(file.len()).ok());
        assert_eq!(u32_at(&file, 10).ok(), Some(14 + 40 + 1024));
    }

    #[test]
    fn a_metafile_gets_its_bounds() {
        let mut body = vec![0; 16];
        for v in [100u32, 0, 0, 500, 300, 0, 0, 0] {
            body.extend(v.to_le_bytes());
        }
        let h = placeable(&body, 4 + 16).unwrap();
        assert_eq!(h.len(), 22);
        assert_eq!(&h[..4], &[0xD7, 0xCD, 0xC6, 0x9A]);
        assert_eq!(&h[10..14], &[0xF4, 1, 0x2C, 1]);
        let sum = h
            .chunks_exact(2)
            .fold(0, |a, w| a ^ u16::from_le_bytes([w[0], w[1]]));
        assert_eq!(sum, 0);
    }

    proptest::proptest! {
        #[test]
        fn random_pictures_never_panic(
            kind in 0xF01Au16..0xF02B,
            data in proptest::collection::vec(proptest::num::u8::ANY, 0..300)
        ) {
            let mut b = vec![0; 36];
            b.extend([0, 0]);
            b.extend(kind.to_le_bytes());
            b.extend((data.len() as u32).to_le_bytes());
            b.extend(&data);
            let _ = picture(&b);
        }
    }
}
