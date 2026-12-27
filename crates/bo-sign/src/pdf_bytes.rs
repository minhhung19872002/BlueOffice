//! A PDF read by position, so that a large file is signed and checked without being in memory.
use crate::{HashAlg, Result, SignError};
use sha2::Digest;
use std::borrow::Cow;
use std::ops::Range;

/// Bytes of a file, read by position.
pub trait PdfBytes {
    /// Size in bytes.
    fn size(&self) -> usize;
    /// The bytes `r`, which lies within the file.
    ///
    /// # Errors
    /// The bytes cannot be read.
    fn read(&self, r: Range<usize>) -> Result<Cow<'_, [u8]>>;
}

impl PdfBytes for &[u8] {
    fn size(&self) -> usize {
        self.len()
    }

    fn read(&self, r: Range<usize>) -> Result<Cow<'_, [u8]>> {
        self.get(r).map(Cow::Borrowed).ok_or_else(outside)
    }
}

fn outside() -> SignError {
    SignError::Malformed("PDF: position outside of the file".into())
}

/// The first bytes of a file: an earlier revision of it.
pub(crate) struct Upto<'a> {
    pub of: &'a dyn PdfBytes,
    pub end: usize,
}

impl PdfBytes for Upto<'_> {
    fn size(&self) -> usize {
        self.end.min(self.of.size())
    }

    fn read(&self, r: Range<usize>) -> Result<Cow<'_, [u8]>> {
        if r.end > self.size() {
            return Err(outside());
        }
        self.of.read(r)
    }
}

/// A file and what is to be appended to it.
pub(crate) struct Joined<'a> {
    pub of: &'a dyn PdfBytes,
    pub and: &'a [u8],
}

impl PdfBytes for Joined<'_> {
    fn size(&self) -> usize {
        self.of.size() + self.and.len()
    }

    fn read(&self, r: Range<usize>) -> Result<Cow<'_, [u8]>> {
        let base = self.of.size();
        if r.end <= base {
            return self.of.read(r);
        }
        let mut out = self.of.read(r.start.min(base)..base)?.into_owned();
        let own = r.start.max(base) - base..r.end - base;
        out.extend_from_slice(self.and.get(own).ok_or_else(outside)?);
        Ok(Cow::Owned(out))
    }
}

/// First piece read where something of unknown length starts, and the most read for it.
const FIRST: usize = 4096;
const MOST: usize = 256 << 20;
/// Piece for reading through the file.
const PIECE: usize = 1 << 20;

/// What `f` finds in the bytes from `at` on: it is given more of them until it finds it. Its
/// second argument says that the file ends with them.
pub(crate) fn ahead<T>(
    d: &dyn PdfBytes,
    at: usize,
    f: impl Fn(&[u8], bool) -> Result<T>,
) -> Result<T> {
    let mut n = FIRST;
    loop {
        let end = at.saturating_add(n).min(d.size());
        let last = end == d.size() || n >= MOST;
        let piece = d.read(at.min(end)..end)?;
        match f(&piece, last) {
            Err(_) if !last => n *= 8,
            r => return r,
        }
    }
}

/// Where `pat` stands last before `end`.
pub(crate) fn find_last(d: &dyn PdfBytes, end: usize, pat: &[u8]) -> Result<Option<usize>> {
    let mut n = FIRST;
    loop {
        let start = end.saturating_sub(n);
        let piece = d.read(start..end)?;
        let found = piece.windows(pat.len()).rposition(|w| w == pat);
        if found.is_some() || start == 0 {
            return Ok(found.map(|p| start + p));
        }
        n *= 8;
    }
}

/// Every place of `pat`.
pub(crate) fn find_all(d: &dyn PdfBytes, pat: &[u8]) -> Result<Vec<usize>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < d.size() {
        // One that starts in this piece may end in the next.
        let end = (at + PIECE + pat.len() - 1).min(d.size());
        let piece = d.read(at..end)?;
        out.extend(
            piece
                .windows(pat.len())
                .enumerate()
                .filter(|(_, w)| *w == pat)
                .map(|(i, _)| at + i),
        );
        at += PIECE;
    }
    Ok(out)
}

/// Hash of the parts `ranges` of `d` one after the other.
pub(crate) fn digest(d: &dyn PdfBytes, ranges: &[Range<usize>], alg: HashAlg) -> Result<Vec<u8>> {
    fn run<H: Digest>(d: &dyn PdfBytes, ranges: &[Range<usize>]) -> Result<Vec<u8>> {
        let mut h = H::new();
        for r in ranges {
            let mut at = r.start;
            while at < r.end {
                let to = (at + PIECE).min(r.end);
                h.update(d.read(at..to)?);
                at = to;
            }
        }
        Ok(h.finalize().to_vec())
    }
    match alg {
        HashAlg::Sha1 => run::<sha1::Sha1>(d, ranges),
        HashAlg::Sha256 => run::<sha2::Sha256>(d, ranges),
        HashAlg::Sha384 => run::<sha2::Sha384>(d, ranges),
        HashAlg::Sha512 => run::<sha2::Sha512>(d, ranges),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_hashes_across_pieces() {
        let mut v = vec![b'.'; 2 * PIECE + 100];
        for at in [0, PIECE - 3, PIECE, 2 * PIECE + 95] {
            v[at..at + 3].copy_from_slice(b"abc");
        }
        let d: &[u8] = &v;
        let want = [0, PIECE - 3, PIECE, 2 * PIECE + 95];
        assert_eq!(find_all(&d, b"abc").expect("reads"), want);
        assert_eq!(
            find_last(&d, 2 * PIECE, b"abc").expect("reads"),
            Some(PIECE)
        );
        assert_eq!(find_last(&d, 2, b"abc").expect("reads"), None);
        let both = digest(&d, &[0..PIECE + 7, PIECE + 7..v.len()], HashAlg::Sha256);
        assert_eq!(both.expect("reads"), HashAlg::Sha256.digest(&v));
        assert!(Upto { of: &d, end: 5 }.read(0..6).is_err());
    }
}
