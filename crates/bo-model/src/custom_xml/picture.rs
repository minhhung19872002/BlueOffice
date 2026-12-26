//! Pictures in custom XML nodes: a bound picture control (ECMA-376 Part 1, §17.5.2.26 picture
//! with §17.5.2.6 dataBinding) mirrors a node holding the picture's bytes as base64
//! (`xsd:base64Binary`; RFC 4648 §4).

use std::fmt::Write as _;

/// A light grey pixel: what a control shows when its node is emptied (a PNG of our own).
pub const EMPTY_PNG: [u8; 67] = [
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x3A, 0x7E, 0x9B,
    0x55, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xB8, 0x09, 0x00, 0x00,
    0xDB, 0x00, 0xDA, 0xC9, 0x5D, 0xC7, 0xF5, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE,
    0x42, 0x60, 0x82,
];

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The base64 text of three bytes (or fewer, padded).
fn quad(c: &[u8]) -> [u8; 4] {
    let at = |i: usize| u32::from(c.get(i).copied().unwrap_or(0));
    let v = (at(0) << 16) | (at(1) << 8) | at(2);
    let digit = |shift: u32| ALPHABET[(v >> shift) as usize & 63];
    [
        digit(18),
        digit(12),
        if c.len() > 1 { digit(6) } else { b'=' },
        if c.len() > 2 { digit(0) } else { b'=' },
    ]
}

/// Encode as base64 without line breaks.
#[must_use]
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        out.extend(quad(c).map(char::from));
    }
    out
}

/// Decode base64 (white space ignored, padding optional). `None`: other characters.
#[must_use]
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits, mut ended) = (0u32, 0u32, false);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                ended = true;
                continue;
            }
            c if c.is_ascii_whitespace() => continue,
            _ => return None,
        };
        if ended {
            return None;
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xFF).ok()?);
        }
    }
    Some(out)
}

/// `text` is the base64 of `bytes` (compared without decoding: this runs after every edit).
#[must_use]
pub fn is_encoding_of(text: &str, bytes: &[u8]) -> bool {
    if text.len() < bytes.len() {
        return false;
    }
    let mut t = text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=');
    for c in bytes.chunks(3) {
        for q in quad(c).into_iter().filter(|q| *q != b'=') {
            if t.next() != Some(q) {
                return false;
            }
        }
    }
    t.next().is_none()
}

/// Kind (file extension) and pixel size of a PNG, JPEG, GIF or BMP picture.
#[must_use]
pub fn info(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be = |i: usize, n: usize| -> Option<u32> {
        Some(
            b.get(i..i + n)?
                .iter()
                .fold(0, |v, x| (v << 8) | u32::from(*x)),
        )
    };
    let le = |i: usize, n: usize| -> Option<u32> {
        Some(
            b.get(i..i + n)?
                .iter()
                .rev()
                .fold(0, |v, x| (v << 8) | u32::from(*x)),
        )
    };
    let (kind, w, h) = if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        // ISO/IEC 15948 §11.2.2 IHDR.
        ("png", be(16, 4)?, be(20, 4)?)
    } else if b.starts_with(b"GIF8") {
        ("gif", le(6, 2)?, le(8, 2)?)
    } else if b.starts_with(b"BM") {
        // Windows bitmap: a negative height is a top-down picture.
        ("bmp", le(18, 4)?, le(22, 4)?.cast_signed().unsigned_abs())
    } else if b.starts_with(&[0xFF, 0xD8]) {
        // ITU-T T.81 §B.2.2: the frame header (SOFn) holds the height and width.
        let mut i = 2;
        loop {
            if *b.get(i)? != 0xFF {
                return None;
            }
            let m = *b.get(i + 1)?;
            match m {
                0xFF => i += 1,
                0x01 | 0xD0..=0xD8 => i += 2,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                    break ("jpeg", be(i + 7, 2)?, be(i + 5, 2)?);
                }
                0xD9 | 0xDA => return None,
                _ => i += 2 + usize::try_from(be(i + 2, 2)?).ok()?,
            }
        }
    } else {
        return None;
    };
    (w > 0 && h > 0).then_some((kind, w, h))
}

/// The picture a node value holds.
#[must_use]
pub fn from_value(value: &str) -> Option<(Vec<u8>, &'static str, u32, u32)> {
    let bytes = decode(value)?;
    let (kind, w, h) = info(&bytes)?;
    Some((bytes, kind, w, h))
}

/// Name of a new picture part not in `taken`.
pub(super) fn part_name(taken: &dyn Fn(&str) -> bool, count: usize, ext: &str) -> String {
    let mut n = count + 1;
    loop {
        let mut name = String::from("/word/media/image");
        let _ = write!(name, "{n}.{ext}");
        if !taken(&name) {
            return name;
        }
        n += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip_and_comparison() {
        // RFC 4648 §10 test vectors.
        for (raw, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(encode(raw.as_bytes()), enc);
            assert_eq!(decode(enc).as_deref(), Some(raw.as_bytes()));
            assert!(is_encoding_of(enc, raw.as_bytes()));
        }
        assert!(is_encoding_of(" Zm9v\n YmFy ", b"foobar"));
        assert!(!is_encoding_of("Zm9vYmFz", b"foobar"));
        assert!(!is_encoding_of("Zm9vYmFyYQ==", b"foobar"));
        assert_eq!(decode("Zm9v!"), None);
    }

    #[test]
    fn picture_headers() {
        assert_eq!(info(&EMPTY_PNG), Some(("png", 1, 1)));
        let jpeg = [
            0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 0, 0, 0xFF, 0xC0, 0, 11, 8, 0, 30, 0, 40, 1, 1, 0x11, 0,
        ];
        assert_eq!(info(&jpeg), Some(("jpeg", 40, 30)));
        assert_eq!(info(b"GIF89a\x05\0\x07\0"), Some(("gif", 5, 7)));
        assert_eq!(info(b"hello"), None);
        assert_eq!(info(&[0xFF, 0xD8, 0xFF]), None);
        assert!(from_value("SGVsbG8=").is_none());
    }
}
