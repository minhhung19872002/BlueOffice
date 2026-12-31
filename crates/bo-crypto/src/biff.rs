//! Password-protected `.xls` workbooks: the `Workbook` stream enciphered with RC4
//! ([MS-XLS] §2.2.10; [MS-OFFCRYPTO] §2.3.5 RC4 CryptoAPI, §2.3.6 Office binary RC4) or, in the
//! oldest ones, obfuscated with XOR (§2.3.7).
//!
//! Reading only, and with the password only. Both are long broken; they are here because old
//! files need them, never to write one.

use crate::primitives::{ct_eq, utf16le};
use crate::protection::{legacy_bytes, word_legacy_key};
use crate::{CryptoError, Result, MAX_STREAM_SIZE};
use md5::Md5;
use sha1::{Digest as _, Sha1};
use std::io::{Cursor, Read as _, Seek as _, SeekFrom, Write as _};

/// The password Excel uses for a workbook it enciphers without asking for one ([MS-XLS]
/// §2.4.117 FilePass, [MS-OFFCRYPTO] §2.4.2.3): such a file opens without a question.
pub const DEFAULT_PASSWORD: &str = "VelvetSweatshop";

const FILE_PASS: u16 = 0x002F;
const BOUND_SHEET: u16 = 0x0085;
/// Records whose data is never enciphered: BOF, FilePass, UsrExcl, FileLock, InterfaceHdr,
/// RRDInfo, RRDHead.
const PLAIN: [u16; 7] = [0x0809, FILE_PASS, 0x0194, 0x0195, 0x00E1, 0x0196, 0x0138];
/// A record type no reader knows; it takes the place of FilePass.
const NOTHING: u16 = 0x7FFF;
/// The key changes every so many bytes of the stream.
const BLOCK: usize = 1024;

/// The RC4 key stream.
struct Rc4 {
    s: [u8; 256],
    i: u8,
    j: u8,
}

impl Rc4 {
    fn new(key: &[u8]) -> Self {
        let mut s = [0u8; 256];
        for (v, x) in s.iter_mut().zip(0u8..=255) {
            *v = x;
        }
        let mut j = 0u8;
        for i in 0..256 {
            j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
            s.swap(i, usize::from(j));
        }
        Rc4 { s, i: 0, j: 0 }
    }

    fn next(&mut self) -> u8 {
        self.i = self.i.wrapping_add(1);
        self.j = self.j.wrapping_add(self.s[usize::from(self.i)]);
        self.s.swap(usize::from(self.i), usize::from(self.j));
        let t = self.s[usize::from(self.i)].wrapping_add(self.s[usize::from(self.j)]);
        self.s[usize::from(t)]
    }

    fn apply(&mut self, data: &[u8]) -> Vec<u8> {
        data.iter().map(|b| b ^ self.next()).collect()
    }
}

/// §2.3.7.2 `PadArray`: what follows the password in the array of the XOR method.
const PAD: [u8; 15] = [
    0xBB, 0xFF, 0xFF, 0xBA, 0xFF, 0xFF, 0xB9, 0x80, 0x00, 0xBE, 0x0F, 0x00, 0xBF, 0x0F, 0x00,
];

/// §2.3.7.2 CreateXorArray_Method1: the password and the padding after it, each byte with one of
/// the key's, turned by a bit.
fn xor_array(password: &[u8], key: u16) -> [u8; 16] {
    let mut out = [0u8; 16];
    let bytes = password.iter().chain(&PAD);
    for ((o, b), k) in out
        .iter_mut()
        .zip(bytes)
        .zip(key.to_le_bytes().iter().cycle())
    {
        *o = (b ^ k).rotate_right(1);
    }
    out
}

/// What every key of the stream is made from.
enum Secret {
    /// §2.3.5.2: SHA-1 of the salt and the password; bytes of the key.
    CryptoApi(Vec<u8>, usize),
    /// §2.3.6.2: five bytes of an MD5.
    Old([u8; 5]),
    /// §2.3.7.2: no key stream but these bytes over and over.
    Xor([u8; 16]),
}

impl Secret {
    fn key(&self, block: u32) -> Vec<u8> {
        match self {
            Secret::CryptoApi(h0, len) => {
                let h = Sha1::new()
                    .chain_update(h0)
                    .chain_update(block.to_le_bytes());
                let mut key = h.finalize()[..*len].to_vec();
                if *len == 5 {
                    // A 40-bit key is used with zeros after it.
                    key.resize(16, 0);
                }
                key
            }
            Secret::Old(h1) => Md5::new()
                .chain_update(h1)
                .chain_update(block.to_le_bytes())
                .finalize()
                .to_vec(),
            Secret::Xor(array) => array.to_vec(),
        }
    }
}

fn at<const N: usize>(d: &[u8], off: usize) -> Result<[u8; N]> {
    d.get(off..off.saturating_add(N))
        .and_then(|s| s.try_into().ok())
        .ok_or_else(|| CryptoError::Malformed("FilePass is too short".into()))
}

/// §2.3.7: the secret of the XOR method when `key` and `verifier` are those of `password`.
fn unlock_xor(key: u16, verifier: u16, password: &str) -> Result<Secret> {
    let bytes = legacy_bytes(password);
    // CreateXorKey_Method1 and, below it, CreatePasswordVerifier_Method1.
    let own = word_legacy_key(password);
    if bytes.is_empty() || own != (u32::from(key) << 16 | u32::from(verifier)) {
        return Err(CryptoError::WrongPassword);
    }
    Ok(Secret::Xor(xor_array(&bytes, key)))
}

/// The secret of a FilePass record when `password` is the right one.
fn unlock(d: &[u8], password: &str) -> Result<Secret> {
    let u16_at = |off| at::<2>(d, off).map(u16::from_le_bytes);
    let u32_at = |off| at::<4>(d, off).map(|b| u32::from_le_bytes(b) as usize);
    match u16_at(0)? {
        // [MS-XLS] §2.5.337 XORObfuscation
        0 => return unlock_xor(u16_at(2)?, u16_at(4)?, password),
        1 => {}
        n => return Err(CryptoError::Unsupported(format!("method {n}"))),
    }
    let pw = utf16le(password);
    match (u16_at(2)?, u16_at(4)?) {
        (1, 1) => {
            let (salt, verifier, hash) = (at::<16>(d, 6)?, at::<16>(d, 22)?, at::<16>(d, 38)?);
            let h0 = Md5::digest(&pw);
            let mut h1 = Md5::new();
            for _ in 0..16 {
                h1.update(&h0[..5]);
                h1.update(salt);
            }
            let secret = Secret::Old(at(&h1.finalize(), 0)?);
            let mut rc4 = Rc4::new(&secret.key(0));
            let verifier = rc4.apply(&verifier);
            if ct_eq(&rc4.apply(&hash), &Md5::digest(&verifier)) {
                Ok(secret)
            } else {
                Err(CryptoError::WrongPassword)
            }
        }
        (2..=4, 2) => {
            let header = u32_at(10)?;
            let (alg, bits) = (u32_at(14 + 8)?, u32_at(14 + 16)?);
            // CALG_RC4; no size means 40 bits.
            if alg != 0x6801 || !matches!(bits, 0 | 40..=128) || bits % 8 != 0 {
                return Err(CryptoError::Unsupported(format!(
                    "cipher 0x{alg:04X} with {bits} bits"
                )));
            }
            let len = if bits == 0 { 5 } else { bits / 8 };
            let v = 14usize.saturating_add(header);
            let salt = at::<16>(d, v.saturating_add(4))?;
            let verifier = at::<16>(d, v.saturating_add(20))?;
            let hash = at::<20>(d, v.saturating_add(40))?;
            let h0 = Sha1::new().chain_update(salt).chain_update(&pw).finalize();
            let secret = Secret::CryptoApi(h0.to_vec(), len);
            let mut rc4 = Rc4::new(&secret.key(0));
            let verifier = rc4.apply(&verifier);
            if ct_eq(&rc4.apply(&hash), &Sha1::digest(&verifier)) {
                Ok(secret)
            } else {
                Err(CryptoError::WrongPassword)
            }
        }
        (major, minor) => Err(CryptoError::UnsupportedVersion(major, minor)),
    }
}

/// Where the FilePass record of a `Workbook` stream is: its data. It follows BOF (and, in some
/// files, WriteProtect).
fn file_pass(stream: &[u8]) -> Option<std::ops::Range<usize>> {
    let mut p = 0usize;
    for _ in 0..4 {
        let head = stream.get(p..p + 4)?;
        let typ = u16::from_le_bytes([head[0], head[1]]);
        let len = usize::from(u16::from_le_bytes([head[2], head[3]]));
        if typ == FILE_PASS {
            return (p + 4 + len <= stream.len()).then_some(p + 4..p + 4 + len);
        }
        p += 4 + len;
    }
    None
}

/// The stream with every enciphered record in the clear, records where they were.
fn decrypt_stream(stream: &mut [u8], secret: &Secret, pass: usize) {
    // Excel: rotate, then XOR; the place in the array is that of the byte in the stream and the
    // length of its record ([MS-XLS] §2.2.10; [MS-OFFCRYPTO] §2.3.7.3 DecryptData_Method1).
    let xor = match secret {
        Secret::Xor(array) => Some(array),
        _ => None,
    };
    let mut keys = Rc4::new(&secret.key(0));
    let mut next = |at: usize| {
        if at.is_multiple_of(BLOCK) {
            keys = Rc4::new(&secret.key((at / BLOCK) as u32));
        }
        keys.next()
    };
    let mut p = 0usize;
    while p + 4 <= stream.len() {
        let typ = u16::from_le_bytes([stream[p], stream[p + 1]]);
        let len = usize::from(u16::from_le_bytes([stream[p + 2], stream[p + 3]]));
        let end = (p + 4 + len).min(stream.len());
        // The place of a sheet in the stream is readable, its name is not.
        let clear = match typ {
            t if PLAIN.contains(&t) => end,
            BOUND_SHEET => p + 8,
            _ => p + 4,
        };
        for (k, b) in stream[p..end].iter_mut().enumerate() {
            // The key stream runs over what is not enciphered too.
            let key = next(p + k);
            if p + k >= clear {
                *b = match xor {
                    Some(array) => (*b ^ array[(p + k + len) % 16]).rotate_right(5),
                    None => *b ^ key,
                };
            }
        }
        p = end;
    }
    if let Some(typ) = stream.get_mut(pass - 4..pass - 2) {
        typ.copy_from_slice(&NOTHING.to_le_bytes());
    }
}

type Container<'a> = cfb::CompoundFile<Cursor<&'a [u8]>>;

fn workbook_stream(file: &mut Container<'_>) -> Option<Vec<u8>> {
    let mut s = file.open_stream("/Workbook").ok()?;
    if s.len() > MAX_STREAM_SIZE {
        return None;
    }
    let mut out = Vec::new();
    s.read_to_end(&mut out).ok()?;
    Some(out)
}

/// A `.xls` workbook in the clear; `None` when it is not one, or not enciphered. The macros and
/// everything else beside the `Workbook` stream stay as they are.
///
/// # Errors
/// [`CryptoError::WrongPassword`]; [`CryptoError::Unsupported`] for a method not known.
pub fn decrypt_xls(bytes: &[u8], password: &str) -> Result<Option<Vec<u8>>> {
    let Ok(mut file) = cfb::CompoundFile::open(Cursor::new(bytes)) else {
        return Ok(None);
    };
    let Some(mut stream) = workbook_stream(&mut file) else {
        return Ok(None);
    };
    let Some(pass) = file_pass(&stream) else {
        return Ok(None);
    };
    let secret = unlock(&stream[pass.clone()], password)?;
    decrypt_stream(&mut stream, &secret, pass.start);
    let mut out = cfb::CompoundFile::open(Cursor::new(bytes.to_vec()))?;
    {
        let mut s = out.open_stream("/Workbook")?;
        s.seek(SeekFrom::Start(0))?;
        s.write_all(&stream)?;
        s.flush()?;
    }
    out.flush()?;
    Ok(Some(out.into_inner().into_inner()))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn hex(b: &[u8]) -> String {
        use std::fmt::Write as _;
        b.iter().fold(String::new(), |mut s, v| {
            let _ = write!(s, "{v:02x}");
            s
        })
    }

    #[test]
    fn rc4_of_the_known_vectors() {
        // RFC 6229 §2: the key 0102030405 from offset 0; and the vector of the cipher's authors.
        assert_eq!(
            hex(&Rc4::new(&[1, 2, 3, 4, 5]).apply(&[0; 16])),
            "b2396305f03dc027ccc3524a0a1118a8"
        );
        assert_eq!(
            hex(&Rc4::new(b"Key").apply(b"Plaintext")),
            "bbf316e8d940af0ad3"
        );
    }

    fn record(typ: u16, data: &[u8]) -> Vec<u8> {
        let mut v = typ.to_le_bytes().to_vec();
        v.extend((data.len() as u16).to_le_bytes());
        v.extend(data);
        v
    }

    /// A stream over several blocks enciphered with either method, and the stream in the clear.
    fn sample(old: bool, password: &str) -> (Vec<u8>, Vec<u8>) {
        let (salt, verifier) = ([7u8; 16], [9u8; 16]);
        let pw = utf16le(password);
        let (secret, pass) = if old {
            let h0 = Md5::digest(&pw);
            let mut h1 = Md5::new();
            for _ in 0..16 {
                h1.update(&h0[..5]);
                h1.update(salt);
            }
            let secret = Secret::Old(at(&h1.finalize(), 0).unwrap());
            let mut rc4 = Rc4::new(&secret.key(0));
            let mut d = vec![1, 0, 1, 0, 1, 0];
            d.extend(salt);
            d.extend(rc4.apply(&verifier));
            d.extend(rc4.apply(&Md5::digest(verifier)));
            (secret, d)
        } else {
            let h0 = Sha1::new().chain_update(salt).chain_update(&pw).finalize();
            let secret = Secret::CryptoApi(h0.to_vec(), 16);
            let mut rc4 = Rc4::new(&secret.key(0));
            let mut d = vec![1, 0, 4, 0, 2, 0, 12, 0, 0, 0, 32, 0, 0, 0];
            for v in [12u32, 0, 0x6801, 0x8004, 128, 1, 0, 0] {
                d.extend(v.to_le_bytes());
            }
            d.extend(16u32.to_le_bytes());
            d.extend(salt);
            d.extend(rc4.apply(&verifier));
            d.extend(20u32.to_le_bytes());
            d.extend(rc4.apply(&Sha1::digest(verifier)));
            (secret, d)
        };
        let mut clear = record(0x0809, &[0, 6, 5, 0, 0, 0, 0, 0]);
        let at = clear.len() + 4;
        clear.extend(record(FILE_PASS, &pass));
        clear.extend(record(BOUND_SHEET, b"\x11\x22\x33\x44\0\0\x04\0Name"));
        clear.extend(record(0x00FC, &vec![0x5A; 3000]));
        clear.extend(record(0x000A, &[]));
        // The cipher undoes itself: the same walk enciphers.
        let mut locked = clear.clone();
        decrypt_stream(&mut locked, &secret, at);
        locked[at - 4..at - 2].copy_from_slice(&FILE_PASS.to_le_bytes());
        clear[at - 4..at - 2].copy_from_slice(&NOTHING.to_le_bytes());
        (locked, clear)
    }

    fn container(stream: &[u8]) -> Vec<u8> {
        let mut f = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        f.create_stream("/Workbook")
            .unwrap()
            .write_all(stream)
            .unwrap();
        f.flush().unwrap();
        f.into_inner().into_inner()
    }

    #[test]
    fn both_methods_open_with_the_right_password_only() {
        for old in [false, true] {
            let (locked, clear) = sample(old, DEFAULT_PASSWORD);
            let file = container(&locked);
            assert!(matches!(
                decrypt_xls(&file, "other"),
                Err(CryptoError::WrongPassword)
            ));
            let out = decrypt_xls(&file, DEFAULT_PASSWORD).unwrap().unwrap();
            let mut f = cfb::CompoundFile::open(Cursor::new(&out[..])).unwrap();
            assert!(workbook_stream(&mut f).unwrap() == clear, "old: {old}");
            // In the clear now.
            assert!(decrypt_xls(&out, "x").unwrap().is_none());
        }
    }

    #[test]
    fn damaged_files_are_errors_or_nothing() {
        let (locked, _) = sample(false, "a");
        for n in 0..locked.len().min(260) {
            let _ = decrypt_xls(&container(&locked[..n]), "a");
        }
        assert!(decrypt_xls(b"PK", "a").unwrap().is_none());
        let with = |pass: &[u8]| {
            let mut s = record(0x0809, &[0; 8]);
            s.extend(record(FILE_PASS, pass));
            container(&s)
        };
        let of = |pass: &[u8], pw: &str| decrypt_xls(&with(pass), pw).unwrap_err();
        assert!(matches!(of(&[2, 0], "a"), CryptoError::Unsupported(_)));
        assert!(matches!(of(&[0, 0, 1], "a"), CryptoError::Malformed(_)));
        assert!(matches!(
            of(&[0, 0, 1, 2, 3, 4], "a"),
            CryptoError::WrongPassword
        ));
        // Nothing is no password, whatever the file says.
        assert!(matches!(of(&[0; 6], ""), CryptoError::WrongPassword));
    }

    /// The other way round (§2.3.7.3 EncryptData_Method1).
    fn obfuscated(clear: &[u8], array: &[u8; 16]) -> Vec<u8> {
        let mut out = clear.to_vec();
        let mut p = 0;
        while p < out.len() {
            let typ = u16::from_le_bytes([out[p], out[p + 1]]);
            let len = usize::from(u16::from_le_bytes([out[p + 2], out[p + 3]]));
            let from = match typ {
                t if PLAIN.contains(&t) => len,
                BOUND_SHEET => 4,
                _ => 0,
            };
            for k in from..len {
                let at = p + 4 + k;
                out[at] = out[at].rotate_left(5) ^ array[(at + len) % 16];
            }
            p += 4 + len;
        }
        out
    }

    #[test]
    fn a_book_obfuscated_with_xor_opens_with_its_password_only() {
        for pw in ["test", "odd", "fifteen letters", "Mật khẩu"] {
            let key = word_legacy_key(pw);
            let mut pass = vec![0, 0];
            pass.extend(((key >> 16) as u16).to_le_bytes());
            pass.extend((key as u16).to_le_bytes());
            let mut clear = record(0x0809, &[0, 6, 5, 0, 0, 0, 0, 0]);
            let at = clear.len();
            clear.extend(record(FILE_PASS, &pass));
            clear.extend(record(BOUND_SHEET, b"\x11\x22\x33\x44\0\0\x04\0Name"));
            clear.extend(record(0x00FC, &[0x5A; 301]));
            let array = xor_array(&legacy_bytes(pw), (key >> 16) as u16);
            let file = container(&obfuscated(&clear, &array));
            assert!(matches!(
                decrypt_xls(&file, "other"),
                Err(CryptoError::WrongPassword)
            ));
            clear[at..at + 2].copy_from_slice(&NOTHING.to_le_bytes());
            let out = decrypt_xls(&file, pw).unwrap().unwrap();
            let mut f = cfb::CompoundFile::open(Cursor::new(&out[..])).unwrap();
            assert!(workbook_stream(&mut f).unwrap() == clear, "{pw}");
        }
    }
}
