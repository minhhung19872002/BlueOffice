//! Where the bytes of a PDF come from: memory, or a file read piece by piece (round 36). A scan
//! of 600 MB is not held in memory to show one page of it.
//!
//! A read that fails, or a file that is not the one that was opened any more, is an error and
//! stays one: [`Bytes::fault`] tells the host, and nothing read later is mixed with the old.
use std::borrow::Cow;
use std::collections::VecDeque;
use std::io;
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

/// Files from this size on are read piece by piece.
pub const LARGE_FILE: u64 = 32 * 1024 * 1024;

const BLOCK: usize = 256 * 1024;
/// Blocks to look at a few objects of a file: its pages, not its pictures.
const SMALL_BLOCK: usize = 4 * 1024;
/// Blocks kept (8 MB).
const BLOCKS: usize = 32;

/// Bytes read by position. A read gives all that was asked for, or an error.
pub trait Source: Send + Sync {
    /// Size in bytes; the same for as long as the source is used.
    fn size(&self) -> u64;
    /// Fill `buf` from position `at` on.
    ///
    /// # Errors
    /// The bytes are not there, cannot be read, or are not those of the opened file any more.
    fn read_at(&self, at: u64, buf: &mut [u8]) -> io::Result<()>;
}

/// The bytes of a document; copies share them.
#[derive(Clone)]
pub(crate) enum Bytes {
    Memory(Arc<Vec<u8>>),
    Pieces(Arc<Pieces>),
}

pub(crate) struct Pieces {
    source: Box<dyn Source>,
    len: usize,
    /// Size of the blocks.
    block: usize,
    /// Blocks read last, the newest at the end.
    blocks: Mutex<VecDeque<(usize, Arc<Vec<u8>>)>>,
    /// Everything, once something needed it.
    whole: OnceLock<Arc<Vec<u8>>>,
    fault: OnceLock<String>,
    /// What a saved document is made of.
    parts: Option<Parts>,
}

/// A saved document: bytes in memory and unchanged ranges of the large file it was opened
/// from, which are copied when it is written ([`Parts::write_to`]). Copies share them.
#[derive(Clone, Default)]
pub struct Parts {
    /// Where each part starts, in order.
    list: Vec<(usize, Part)>,
    len: usize,
}

#[derive(Clone)]
enum Part {
    Memory(Arc<Vec<u8>>, Range<usize>),
    File(Arc<Pieces>, Range<usize>),
}

impl Part {
    fn len(&self) -> usize {
        match self {
            Self::Memory(_, r) | Self::File(_, r) => r.len(),
        }
    }
}

impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts")
            .field("parts", &self.list.len())
            .field("len", &self.len)
            .finish()
    }
}

impl PartialEq for Parts {
    /// The same bytes; reads them when the sizes are the same.
    fn eq(&self, other: &Self) -> bool {
        let all = |p: &Self| p.clone().into_vec();
        self.len == other.len && all(self).is_ok_and(|a| all(other).is_ok_and(|b| a == b))
    }
}

impl From<Vec<u8>> for Parts {
    fn from(v: Vec<u8>) -> Self {
        let mut p = Self::default();
        p.add(v);
        p
    }
}

impl Parts {
    /// Size in bytes.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether there is nothing.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn push(&mut self, p: Part) {
        let n = p.len();
        if n > 0 {
            self.list.push((self.len, p));
            self.len += n;
        }
    }

    /// Append bytes.
    pub(crate) fn add(&mut self, v: Vec<u8>) {
        let r = 0..v.len();
        self.push(Part::Memory(Arc::new(v), r));
    }

    /// These bytes and `tail` after them.
    #[must_use]
    pub fn followed_by(mut self, tail: Vec<u8>) -> Self {
        self.add(tail);
        self
    }

    /// Append `r` of `bytes` without reading it.
    pub(crate) fn add_range(&mut self, bytes: &Bytes, r: Range<usize>) {
        match bytes {
            Bytes::Memory(v) => self.push(Part::Memory(v.clone(), r)),
            Bytes::Pieces(p) => match &p.parts {
                // Saved before: the parts themselves, not a list in a list.
                Some(parts) => {
                    for (i, own) in parts.within(&r) {
                        self.push(match &parts.list[i].1 {
                            Part::Memory(v, _) => Part::Memory(v.clone(), own),
                            Part::File(f, _) => Part::File(f.clone(), own),
                        });
                    }
                }
                None => self.push(Part::File(p.clone(), r)),
            },
        }
    }

    /// The parts `r` lies in, each with its own range.
    fn within<'a>(
        &'a self,
        r: &'a Range<usize>,
    ) -> impl Iterator<Item = (usize, Range<usize>)> + 'a {
        let first = self.list.partition_point(|(at, p)| at + p.len() <= r.start);
        (first..self.list.len())
            .take_while(move |&i| self.list[i].0 < r.end)
            .map(move |i| {
                let (at, p) = &self.list[i];
                let (Part::Memory(_, own) | Part::File(_, own)) = p;
                let from = r.start.max(*at) - at;
                let to = r.end.min(at + p.len()) - at;
                (i, own.start + from..own.start + to)
            })
    }

    /// Write everything, reading unchanged ranges a piece at a time.
    ///
    /// # Errors
    /// Writing fails, or the file the document came from cannot be read any more.
    pub fn write_to(&self, out: &mut dyn io::Write) -> io::Result<()> {
        const PIECE: usize = 1 << 20;
        for (_, p) in &self.list {
            match p {
                Part::Memory(v, r) => out.write_all(&v[r.clone()])?,
                Part::File(f, r) => {
                    let mut at = r.start;
                    while at < r.end {
                        let to = (at + PIECE).min(r.end);
                        out.write_all(&f.read(at..to).map_err(io::Error::other)?)?;
                        at = to;
                    }
                }
            }
        }
        Ok(())
    }

    /// Everything in memory.
    ///
    /// # Errors
    /// The file the document came from cannot be read any more.
    pub fn into_vec(mut self) -> Result<Vec<u8>, String> {
        if let [(_, Part::Memory(v, r))] = self.list.as_slice() {
            if r.len() == v.len() {
                if let Some((_, Part::Memory(v, _))) = self.list.pop() {
                    return Ok(Arc::try_unwrap(v).unwrap_or_else(|v| v.to_vec()));
                }
            }
        }
        let mut out = Vec::with_capacity(self.len);
        self.write_to(&mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }
}

impl Source for Parts {
    fn size(&self) -> u64 {
        self.len as u64
    }

    fn read_at(&self, at: u64, buf: &mut [u8]) -> io::Result<()> {
        let at = usize::try_from(at).map_err(io::Error::other)?;
        let want = at..at.saturating_add(buf.len());
        let mut done = 0;
        for (i, r) in self.within(&want) {
            let n = r.len();
            let to = &mut buf[done..done + n];
            match &self.list[i].1 {
                Part::Memory(v, _) => to.copy_from_slice(&v[r]),
                Part::File(f, _) => to.copy_from_slice(&f.read(r).map_err(io::Error::other)?),
            }
            done += n;
        }
        if done < buf.len() {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(())
    }
}

impl From<Vec<u8>> for Bytes {
    fn from(v: Vec<u8>) -> Self {
        Self::Memory(Arc::new(v))
    }
}

impl Bytes {
    /// `None`: more bytes than this machine can address.
    pub(crate) fn from_source(source: Box<dyn Source>) -> Option<Self> {
        Some(Self::Pieces(Arc::new(Pieces {
            len: usize::try_from(source.size()).ok()?,
            source,
            block: BLOCK,
            blocks: Mutex::default(),
            whole: OnceLock::new(),
            fault: OnceLock::new(),
            parts: None,
        })))
    }

    /// The bytes of a saved document: in memory when they are, otherwise read where they are.
    pub(crate) fn from_parts(parts: Parts) -> Self {
        Self::of_parts(parts, BLOCK)
    }

    /// The same for a look at a few small objects, reading little around them.
    pub(crate) fn glance(parts: Parts) -> Self {
        Self::of_parts(parts, SMALL_BLOCK)
    }

    fn of_parts(parts: Parts, block: usize) -> Self {
        match parts.list.as_slice() {
            [] => return Self::from(Vec::new()),
            [(_, Part::Memory(v, r))] if r.len() == v.len() => return Self::Memory(v.clone()),
            _ => {}
        }
        Self::Pieces(Arc::new(Pieces {
            len: parts.len,
            source: Box::new(parts.clone()),
            block,
            blocks: Mutex::default(),
            whole: OnceLock::new(),
            fault: OnceLock::new(),
            parts: Some(parts),
        }))
    }

    pub(crate) fn len(&self) -> usize {
        match self {
            Self::Memory(v) => v.len(),
            Self::Pieces(p) => p.len,
        }
    }

    /// Everything, when it is in memory.
    pub(crate) fn memory(&self) -> Option<&[u8]> {
        match self {
            Self::Memory(v) => Some(v),
            Self::Pieces(p) => p.whole.get().map(|v| v.as_slice()),
        }
    }

    /// Everything, read into memory when it is not there yet.
    pub(crate) fn whole(&self) -> Result<&[u8], String> {
        let p = match self {
            Self::Memory(v) => return Ok(v),
            Self::Pieces(p) => p,
        };
        if p.whole.get().is_none() {
            let v = p.read(0..p.len)?;
            let _ = p.whole.set(Arc::new(v));
        }
        Ok(p.whole.get().map_or(&[][..], |v| v.as_slice()))
    }

    /// The bytes of `r`, all of them.
    pub(crate) fn get(&self, r: Range<usize>) -> Result<Cow<'_, [u8]>, String> {
        if r.start > r.end || r.end > self.len() {
            return Err("the file is damaged".into());
        }
        match (self.memory(), self) {
            (Some(v), _) => Ok(Cow::Borrowed(&v[r])),
            (None, Self::Pieces(p)) => p.get(r).map(Cow::Owned),
            (None, Self::Memory(_)) => Ok(Cow::Borrowed(&[])),
        }
    }

    /// At most `n` bytes from `at` on: fewer at the end. Those in memory come without a limit,
    /// as they cost nothing.
    pub(crate) fn window(&self, at: usize, n: usize) -> Result<Cow<'_, [u8]>, String> {
        let at = at.min(self.len());
        let n = if self.memory().is_some() {
            self.len()
        } else {
            n
        };
        self.get(at..at.saturating_add(n).min(self.len()))
    }

    /// Where `pat` stands first, from `from` on.
    pub(crate) fn find(&self, pat: &[u8], from: usize) -> Result<Option<usize>, String> {
        let mut at = from;
        while at < self.len() {
            let w = self.window(at, 4 * BLOCK)?;
            if let Some(k) = w.windows(pat.len()).position(|x| x == pat) {
                return Ok(Some(at + k));
            }
            if at + w.len() >= self.len() {
                break;
            }
            // The next piece has the end of this one again.
            at += w.len() + 1 - pat.len();
        }
        Ok(None)
    }

    /// Why the bytes cannot be read any more.
    pub(crate) fn fault(&self) -> Option<&str> {
        match self {
            Self::Memory(_) => None,
            Self::Pieces(p) => p.fault.get().map(String::as_str),
        }
    }

    /// Tells one content of the file from another.
    pub(crate) fn key(&self) -> (usize, usize) {
        match self {
            Self::Memory(v) => (v.as_ptr() as usize, v.len()),
            Self::Pieces(p) => (Arc::as_ptr(p).cast::<u8>() as usize, p.len),
        }
    }
}

impl Pieces {
    /// `r` from the source itself.
    fn read(&self, r: Range<usize>) -> Result<Vec<u8>, String> {
        if let Some(e) = self.fault.get() {
            return Err(e.clone());
        }
        // The range lies inside the source, whose size is real.
        let mut v = vec![0; r.len()];
        match self.source.read_at(r.start as u64, &mut v) {
            Ok(()) => Ok(v),
            Err(e) => Err(self.fault.get_or_init(|| e.to_string()).clone()),
        }
    }

    fn get(&self, r: Range<usize>) -> Result<Vec<u8>, String> {
        // Pictures and the like: no use to keep them here.
        if r.len() > 2 * self.block {
            return self.read(r);
        }
        let mut out = Vec::with_capacity(r.len());
        let mut at = r.start;
        while at < r.end {
            let n = at / self.block;
            let b = self.block(n)?;
            let from = at - n * self.block;
            let to = (r.end - n * self.block).min(b.len());
            out.extend_from_slice(b.get(from..to).unwrap_or_default());
            at = n * self.block + to;
        }
        Ok(out)
    }

    fn block(&self, n: usize) -> Result<Arc<Vec<u8>>, String> {
        let lock = || {
            self.blocks
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        {
            let mut kept = lock();
            if let Some(k) = kept.iter().position(|b| b.0 == n) {
                if let Some(b) = kept.remove(k) {
                    let v = b.1.clone();
                    kept.push_back(b);
                    return Ok(v);
                }
            }
        }
        let from = n * self.block;
        let v = Arc::new(self.read(from..(from + self.block).min(self.len))?);
        let mut kept = lock();
        if kept.len() >= BLOCKS {
            kept.pop_front();
        }
        kept.push_back((n, v.clone()));
        Ok(v)
    }
}

/// A file on disk, open for as long as the document is.
#[cfg(not(target_arch = "wasm32"))]
pub struct FileSource {
    file: Mutex<std::fs::File>,
    size: u64,
    time: Option<std::time::SystemTime>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileSource {
    /// Open `path`. On Windows other programs can read, rename, replace and delete the file
    /// meanwhile, and not write into it: what is shown would change under us.
    ///
    /// # Errors
    /// The file cannot be opened, or another program is writing it now.
    pub fn open(path: &std::path::Path) -> io::Result<Self> {
        let mut how = std::fs::OpenOptions::new();
        how.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            // FILE_SHARE_READ | FILE_SHARE_DELETE.
            how.share_mode(1 | 4);
        }
        let file = how.open(path)?;
        let m = file.metadata()?;
        Ok(Self {
            size: m.len(),
            time: m.modified().ok(),
            file: Mutex::new(file),
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Source for FileSource {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, at: u64, buf: &mut [u8]) -> io::Result<()> {
        use std::io::{Read as _, Seek as _};
        let mut f = self
            .file
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let same = |f: &std::fs::File| -> io::Result<()> {
            let m = f.metadata()?;
            if m.len() == self.size && m.modified().ok() == self.time {
                return Ok(());
            }
            Err(io::Error::other("the file was changed by another program"))
        };
        same(&f)?;
        f.seek(io::SeekFrom::Start(at))?;
        f.read_exact(buf)?;
        // Changed while it was read: not to be used either.
        same(&f)
    }
}

#[cfg(test)]
#[path = "source_tests.rs"]
mod tests;
