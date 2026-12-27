//! Lazy object store: the PDF's cross-reference information is read at open, objects are
//! parsed on first use and kept.
//!
//! - ISO 32000-1 §7.5.4 cross-reference table, §7.5.5 trailer, §7.5.6 incremental updates
//!   (`/Prev`), §7.5.8 cross-reference streams and hybrid files (`/XRefStm`);
//! - §7.3 objects (own parser over [`crate::lexer`] tokens, indirect references, streams with a
//!   direct or indirect `/Length`);
//! - §7.5.7 object streams, decoded on the first use of one of their objects and cached.
//!
//! Opening the 1 202-page manual reads one table and ~1 300 page objects instead of every
//! object of the file. Anything that needs the whole object graph (editing, saving, lopdf's own
//! helpers) goes through `Deref` / `DerefMut`, which load the full `lopdf::Document` once
//! exactly as before (`Document::load_mem`), so the write path keeps its behaviour.
//! Objects of encrypted files are decrypted as they are read (§7.6). Files whose
//! cross-reference information cannot be read are loaded in full at open.
use crate::crypt;
use crate::lexer::{Lexer, Tok};
use crate::source::Bytes;
use lopdf::encryption::decrypt_object;
use lopdf::xref::{Xref, XrefEntry, XrefType};
use lopdf::{Dictionary, EncryptionState, Object, ObjectId, Stream};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Longest chain of references followed (as lopdf).
const DEREF_LIMIT: usize = 128;
/// Deepest nesting of arrays / dictionaries parsed.
const MAX_DEPTH: u32 = 100;
/// Deepest chain of indirect `/Length` values (and object stream containers) followed.
const MAX_CHAIN: u32 = 16;

/// Highest object number read (ISO 32000-1 Annex C: 8 388 607 indirect objects); a damaged
/// table naming object 4 294 967 290 would ask for that many places.
pub(crate) const MAX_OBJECT: u32 = 8_388_607;
/// Largest object stream or cross-reference stream unpacked (bytes); real ones hold a few
/// hundred objects.
const MAX_PACKED: usize = 64 * 1024 * 1024;
/// Most kids of the page tree looked at in a file with fewer objects.
const MAX_REPEATED: usize = 50_000;
/// Most bytes of object streams unpacked for one file.
pub(crate) const MAX_UNPACKED: usize = 1 << 30;

/// Streams from this size on stay in a file that is read piece by piece ([`Document::data`]).
const LARGE: usize = 64 * 1024;
/// First piece of such a file read for an object.
const PIECE: usize = 16 * 1024;

/// Set in the `start_position` of a stream whose data was left in the file; the rest of it is
/// where the data starts.
const LEFT: usize = 1 << (usize::BITS - 1);

/// Whether `o` is a stream whose data was left in the file; it cannot be written like that.
pub(crate) fn unread_data(o: &Object) -> bool {
    matches!(o, Object::Stream(s) if is_left(s))
}

/// Whether the data of `s` is not in it.
fn is_left(s: &Stream) -> bool {
    s.content.is_empty() && s.start_position.is_some_and(|p| p & LEFT != 0)
}

type Res<T> = lopdf::Result<T>;

/// A PDF document whose objects load on demand (see the module documentation).
pub(crate) struct Document {
    /// The whole document, once something needed it.
    full: OnceLock<lopdf::Document>,
    /// Objects that are in the file and could not be read, once all were asked for.
    unread: OnceLock<Vec<ObjectId>>,
    /// The list of form fields, until the next edit (see `forms.rs`).
    pub(crate) fields: Mutex<Option<Arc<crate::forms::FieldList>>>,
    /// The on-demand reader; `None` once the full document replaced it for writing.
    lazy: Option<Arc<Lazy>>,
    /// The reader of a large file after the first edit: a stream copied before it may have left
    /// its data there.
    origin: Option<Arc<Lazy>>,
}

/// How [`Document::open_lazy`] went.
pub(crate) enum Opened {
    Ready(Box<Document>),
    /// Encrypted, and not with this password.
    Locked,
    /// The caller loads the whole file.
    Whole,
}

/// The whole document, and the objects of the file that are missing from it.
type Whole = (lopdf::Document, Vec<ObjectId>);

/// Where the data of a stream that was left in the file is.
#[derive(Clone)]
struct Left {
    range: Range<usize>,
    id: ObjectId,
}

struct Lazy {
    bytes: Bytes,
    /// Streams left in the file, by their `start_position`.
    left: Mutex<HashMap<usize, Left>>,
    /// The key of an encrypted file, and its encryption dictionary.
    lock: Option<(EncryptionState, ObjectId)>,
    /// Where `%PDF-` starts (offsets in the file count from there, as lopdf).
    base: usize,
    version: String,
    trailer: Dictionary,
    xref: Xref,
    /// Object streams whose number a later section of the file gave to something else.
    replaced: Vec<u32>,
    /// Parsed objects by object number, with the id their header gave.
    slots: Vec<OnceLock<Option<(ObjectId, Object)>>>,
    /// Decoded object streams by container object number.
    containers: Mutex<HashMap<u32, Arc<BTreeMap<ObjectId, Object>>>>,
    /// Bytes of object streams unpacked.
    unpacked: AtomicUsize,
    /// Positions of every `n g obj` header, for entries whose offset is wrong.
    headers: OnceLock<HashMap<ObjectId, usize>>,
    /// The whole document being loaded ahead of the first edit.
    warm: Mutex<Option<std::thread::JoinHandle<Whole>>>,
}

impl Clone for Document {
    fn clone(&self) -> Self {
        match self.full.get() {
            Some(d) => Self {
                unread: self.unread.clone(),
                origin: self.origin.clone().or_else(|| self.lazy.clone()),
                ..Self::from(d.clone())
            },
            None => Self {
                full: OnceLock::new(),
                unread: OnceLock::new(),
                fields: Mutex::default(),
                lazy: self.lazy.clone(),
                origin: None,
            },
        }
    }
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("materialized", &self.is_materialized())
            .finish_non_exhaustive()
    }
}

impl From<lopdf::Document> for Document {
    fn from(d: lopdf::Document) -> Self {
        Self {
            full: OnceLock::from(d),
            unread: OnceLock::new(),
            fields: Mutex::default(),
            lazy: None,
            origin: None,
        }
    }
}

impl std::ops::Deref for Document {
    type Target = lopdf::Document;

    fn deref(&self) -> &lopdf::Document {
        self.full.get_or_init(|| self.materialize())
    }
}

impl std::ops::DerefMut for Document {
    fn deref_mut(&mut self) -> &mut lopdf::Document {
        if self.full.get().is_none() {
            let d = self.materialize();
            let _ = self.full.set(d);
        }
        // Edits change objects: the on-demand reader of the original bytes is stale from now.
        if let Some(l) = self.lazy.take() {
            // Files in memory leave nothing behind.
            self.origin = matches!(l.bytes, Bytes::Pieces(_)).then_some(l);
        }
        *self
            .fields
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        match self.full.get_mut() {
            Some(d) => d,
            None => unreachable!("set above"),
        }
    }
}

impl Document {
    /// Read the cross-reference information of `bytes[base..]` (from `%PDF-`), and find the key
    /// of an encrypted file with `password`.
    pub(crate) fn open_lazy(bytes: &Bytes, base: usize, password: &str) -> Opened {
        let Some(mut lazy) = Lazy::open(bytes, base) else {
            return Opened::Whole;
        };
        if lazy.trailer.has(b"Encrypt") {
            match lazy.unlock(password) {
                Some(Ok(lock)) => lazy.lock = Some(lock),
                Some(Err(e)) if e == crypt::WRONG => return Opened::Locked,
                _ => return Opened::Whole,
            }
        }
        Opened::Ready(Box::new(Self {
            full: OnceLock::new(),
            unread: OnceLock::new(),
            fields: Mutex::default(),
            lazy: Some(Arc::new(lazy)),
            origin: None,
        }))
    }

    /// The encryption dictionary of a file, whose key is not known yet.
    pub(crate) fn encryption_of(bytes: &Bytes, base: usize) -> Option<Dictionary> {
        Lazy::open(bytes, base)?.encryption()
    }

    /// [`Document::open_lazy`] for a file just made, whose key is known.
    pub(crate) fn open_known(
        bytes: &Bytes,
        base: usize,
        state: Option<EncryptionState>,
    ) -> Option<Self> {
        let mut lazy = Lazy::open(bytes, base)?;
        if let Ok(e) = lazy.trailer.get(b"Encrypt") {
            // One written into the trailer has no number.
            lazy.lock = Some((state?, e.as_reference().unwrap_or_default()));
        }
        Some(Self {
            full: OnceLock::new(),
            unread: OnceLock::new(),
            fields: Mutex::default(),
            lazy: Some(Arc::new(lazy)),
            origin: None,
        })
    }

    /// Whether objects of the file are lost because the object stream they are in was replaced
    /// by another object in a later save.
    pub(crate) fn torn(&self) -> bool {
        (self.lazy.as_deref())
            .is_some_and(|l| l.replaced.iter().any(|&n| l.container(n, 0).is_none()))
    }

    /// Whether the whole document has been loaded.
    pub(crate) fn is_materialized(&self) -> bool {
        self.full.get().is_some()
    }

    fn lazy(&self) -> Option<&Lazy> {
        if self.full.get().is_some() {
            return None;
        }
        self.lazy.as_deref()
    }

    fn materialize(&self) -> lopdf::Document {
        let Some(l) = self.lazy.as_deref() else {
            return lopdf::Document::new();
        };
        // `BO_PDF_LOAD_TRACE=<file>` records what needed the whole document (diagnostics).
        if let Some(p) = std::env::var_os("BO_PDF_LOAD_TRACE") {
            use std::io::Write as _;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
            {
                let _ = writeln!(f, "{}", std::backtrace::Backtrace::force_capture());
            }
        }
        let ahead = l.warm.lock().ok().and_then(|mut w| w.take());
        let (d, unread) = ahead
            .and_then(|h| h.join().ok())
            .unwrap_or_else(|| l.whole());
        let _ = self.unread.set(unread);
        d
    }

    /// Objects that are in the file and could not be read: writing the whole file again leaves
    /// them out. Objects the table lists and the file does not have are not among them. Loads
    /// the whole document.
    pub(crate) fn unread(&self) -> &[ObjectId] {
        let _ = &**self;
        self.unread.get().map(Vec::as_slice).unwrap_or_default()
    }

    /// Load the whole document on a worker thread; the first use of it takes the result.
    pub(crate) fn warm(&self) {
        let Some(l) = self.lazy.as_ref().filter(|_| !self.is_materialized()) else {
            return;
        };
        // Not a large file: most are never edited.
        if l.bytes.memory().is_none() {
            return;
        }
        let Ok(mut w) = l.warm.lock() else { return };
        if w.is_none() {
            let l = Arc::clone(l);
            let b = std::thread::Builder::new().name("pdf-load".into());
            *w = b.spawn(move || l.whole()).ok();
        }
    }

    /// The data of stream `s` as it stands in the file, decrypted. Large streams of a large
    /// file are not in `s.content`: everything that reads objects on demand asks here.
    pub(crate) fn data<'a>(&'a self, s: &'a Stream) -> Result<Cow<'a, [u8]>, String> {
        if !is_left(s) {
            return Ok(Cow::Borrowed(&s.content));
        }
        // Never an empty stream in place of one that is not at hand.
        let l = self.reader().ok_or("the stream was not read")?;
        l.fetch(s).map(Cow::Owned)
    }

    fn reader(&self) -> Option<&Lazy> {
        self.lazy.as_deref().or(self.origin.as_deref())
    }

    /// The bytes a stream left in the file has there, to be copied into a new file as object
    /// `id`: an encrypted one only when it is written with the same key (`state`) and number.
    pub(crate) fn as_it_stands(
        &self,
        s: &Stream,
        id: ObjectId,
        state: Option<&EncryptionState>,
    ) -> Option<(&Bytes, Range<usize>)> {
        let l = self.reader().filter(|_| is_left(s))?;
        let left = l.left_of(s)?;
        let same = match (&l.lock, state) {
            (None, None) => true,
            (Some((own, _)), Some(new)) => {
                left.id == id
                    && own.file_encryption_key() == new.file_encryption_key()
                    && crate::pubkey36::dictionary(own).ok()?
                        == crate::pubkey36::dictionary(new).ok()?
            }
            _ => false,
        };
        same.then_some((&l.bytes, left.range))
    }

    /// `o` with its data, when that was left in the file.
    pub(crate) fn whole_object<'a>(&self, o: &'a Object) -> Result<Cow<'a, Object>, String> {
        match o {
            Object::Stream(s) if is_left(s) => {
                Ok(Cow::Owned(Object::Stream(self.whole_stream(s)?)))
            }
            o => Ok(Cow::Borrowed(o)),
        }
    }

    /// Size of what [`Self::data`] gives, without reading it (a little more for encrypted data).
    pub(crate) fn data_len(&self, s: &Stream) -> usize {
        let left = is_left(s).then(|| self.reader()?.left_of(s)).flatten();
        left.map_or(s.content.len(), |l| l.range.len())
    }

    /// A copy of `s` that has its data, for another document.
    pub(crate) fn whole_stream(&self, s: &Stream) -> Result<Stream, String> {
        if !is_left(s) {
            return Ok(s.clone());
        }
        Ok(Stream::new(s.dict.clone(), self.data(s)?.into_owned()))
    }

    /// The trailer dictionary (the newest one).
    pub(crate) fn trailer_ref(&self) -> &Dictionary {
        match self.lazy() {
            Some(l) => &l.trailer,
            None => &self.trailer,
        }
    }

    /// PDF version from the header.
    pub(crate) fn pdf_version(&self) -> &str {
        match self.lazy() {
            Some(l) => &l.version,
            None => &self.version,
        }
    }

    /// Whether the file is encrypted.
    pub(crate) fn is_encrypted(&self) -> bool {
        match self.lazy() {
            Some(l) => l.lock.is_some(),
            None => (**self).is_encrypted(),
        }
    }

    /// Object `id`, references followed.
    pub(crate) fn get_object(&self, id: ObjectId) -> Res<&Object> {
        match self.lazy() {
            Some(l) => {
                let o = l.get(id, 0).ok_or(lopdf::Error::ObjectNotFound(id))?;
                self.dereference(o).map(|(_, o)| o)
            }
            None => (**self).get_object(id),
        }
    }

    /// Follow references from `object` (at most 128).
    pub(crate) fn dereference<'a>(
        &'a self,
        mut object: &'a Object,
    ) -> Res<(Option<ObjectId>, &'a Object)> {
        let Some(l) = self.lazy() else {
            return (**self).dereference(object);
        };
        let mut id = None;
        let mut n = 0;
        while let Ok(r) = object.as_reference() {
            id = Some(r);
            object = l.get(r, 0).ok_or(lopdf::Error::ObjectNotFound(r))?;
            n += 1;
            if n > DEREF_LIMIT {
                return Err(lopdf::Error::ReferenceLimit);
            }
        }
        Ok((id, object))
    }

    /// Dictionary object `id`.
    pub(crate) fn get_dictionary(&self, id: ObjectId) -> Res<&Dictionary> {
        self.get_object(id).and_then(Object::as_dict)
    }

    /// The document catalog (`/Root`).
    pub(crate) fn catalog(&self) -> Res<&Dictionary> {
        self.trailer_ref()
            .get(b"Root")
            .and_then(Object::as_reference)
            .and_then(|id| self.get_dictionary(id))
    }

    /// Pages of the page tree in order (§7.7.3.2), numbered from 1. A page listed twice is two
    /// pages, before and after an edit; a node inside itself is left out.
    pub(crate) fn get_pages(&self) -> BTreeMap<u32, ObjectId> {
        let mut out = BTreeMap::new();
        let kids = |id: ObjectId| -> Option<&[Object]> {
            let d = self.get_dictionary(id).ok()?;
            let k = self.dereference(d.get(b"Kids").ok()?).ok()?.1;
            k.as_array().ok().map(Vec::as_slice)
        };
        let Some(root) = self
            .catalog()
            .and_then(|c| c.get(b"Pages"))
            .and_then(Object::as_reference)
            .ok()
        else {
            return out;
        };
        let objects = match self.lazy() {
            Some(l) => l.xref.entries.len(),
            None => self.objects.len(),
        };
        let mut limit = objects.max(MAX_REPEATED);
        // Nodes from the root down, each with the kids still to come.
        let mut path: Vec<(ObjectId, &[Object])> = vec![(root, kids(root).unwrap_or_default())];
        while let Some((_, left)) = path.last_mut() {
            let Some((kid, rest)) = left.split_first() else {
                path.pop();
                continue;
            };
            *left = rest;
            if limit == 0 {
                break;
            }
            limit -= 1;
            let Ok(id) = kid.as_reference() else { continue };
            match self.get_dictionary(id).and_then(Dictionary::get_type) {
                Ok(b"Page") => {
                    out.insert(out.len() as u32 + 1, id);
                }
                Ok(b"Pages") if path.len() < 256 && path.iter().all(|n| n.0 != id) => {
                    path.push((id, kids(id).unwrap_or_default()));
                }
                _ => {}
            }
        }
        out
    }
}

impl Lazy {
    /// Every object, by our own reader: several times faster than `lopdf`'s on files with many
    /// objects (127 000 of ISO 32000-1: the first comment waited eight seconds for them).
    /// `lopdf` has a go at those of the listed objects that cannot be read.
    fn whole(&self) -> Whole {
        let mut own = self.everything();
        let listed = |e: &XrefEntry| !matches!(e, XrefEntry::Free | XrefEntry::UnusableFree);
        let missing: Vec<ObjectId> = (self.xref.entries.iter())
            .filter(|(_, e)| listed(e))
            .map(|(&n, e)| match e {
                XrefEntry::Normal { generation, .. } => (n, *generation),
                _ => (n, 0),
            })
            .filter(|id| !own.objects.contains_key(id))
            .collect();
        let mut unread = self.present(&missing);
        // Many places that hold nothing: perhaps it is this reader that looks in the wrong ones.
        let all = own.objects.len() + missing.len();
        if unread.is_empty() && missing.len() <= all / 50 {
            return (own, unread);
        }
        let buf = self.bytes.whole().ok();
        let buf = buf.and_then(|b| b.get(self.base..)).unwrap_or_default();
        let other = match &self.lock {
            Some((state, _)) => crypt::load_with(buf, state.clone()).ok(),
            None => load_whole(buf).ok(),
        };
        if let Some(mut other) = other {
            for id in &missing {
                if let Some(o) = other.objects.remove(id) {
                    own.objects.insert(*id, o);
                }
            }
            unread.retain(|id| !own.objects.contains_key(id));
        }
        (own, unread)
    }

    /// Those of the objects `missing` from [`Self::everything`] that the file has: a header
    /// `n g obj` stands somewhere, or an object stream names them or cannot be read itself.
    fn present(&self, missing: &[ObjectId]) -> Vec<ObjectId> {
        let mut named: HashMap<u32, Option<HashSet<u32>>> = HashMap::new();
        let mut here = |id: &ObjectId| match self.xref.get(id.0) {
            Some(&XrefEntry::Compressed { container, .. }) => named
                .entry(container)
                .or_insert_with(|| match self.get((container, 0), 0) {
                    Some(Object::Stream(s))
                        if self.unpacked.load(Ordering::Relaxed) <= MAX_UNPACKED =>
                    {
                        packed_numbers(s)
                    }
                    Some(Object::Stream(_)) => None,
                    Some(_) => Some(HashSet::new()),
                    None if self.headers().contains_key(&(container, 0)) => None,
                    None => Some(HashSet::new()),
                })
                .as_ref()
                .is_none_or(|n| n.contains(&id.0)),
            _ => self.headers().contains_key(id),
        };
        missing.iter().copied().filter(|id| here(id)).collect()
    }

    /// At most `n` bytes at `at` (counted from `%PDF-`), and whether the file ends there.
    fn window(&self, at: usize, n: usize) -> Option<(Cow<'_, [u8]>, bool)> {
        let at = self.base.checked_add(at)?;
        if at > self.bytes.len() {
            return None;
        }
        let w = self.bytes.window(at, n).ok()?;
        let end = at + w.len() == self.bytes.len();
        Some((w, end))
    }

    /// What `read` makes of the bytes at `at`. It says how far it looked: when that was to the
    /// end of the piece read, it gets a longer one.
    fn read_on<T>(&self, at: usize, read: impl Fn(&[u8]) -> (Option<T>, usize)) -> Option<T> {
        let mut n = PIECE;
        loop {
            let (w, end) = self.window(at, n)?;
            let (v, seen) = read(&w);
            // The word after the last one was looked at too.
            if end || seen + 64 < w.len() {
                return v;
            }
            n = n.checked_mul(4)?;
        }
    }

    fn left_of(&self, s: &Stream) -> Option<Left> {
        let at = s.start_position? & !LEFT;
        let left = self.left.lock();
        let left = left.unwrap_or_else(std::sync::PoisonError::into_inner);
        left.get(&at).cloned()
    }

    /// The data of a stream left in the file.
    fn fetch(&self, s: &Stream) -> Result<Vec<u8>, String> {
        let l = self.left_of(s).ok_or("the stream was not read")?;
        let data = self.bytes.get(l.range)?.into_owned();
        let Some((state, _)) = self.lock.as_ref().filter(|k| k.1 != l.id) else {
            return Ok(data);
        };
        // Names say how it is encrypted; the strings were decrypted before.
        let mut d = Dictionary::new();
        for k in [&b"Type"[..], b"Filter", b"DecodeParms"] {
            if let Ok(o) = s.dict.get(k) {
                d.set(k, o.clone());
            }
        }
        let mut o = Object::Stream(Stream::new(d, data));
        let _ = decrypt_object(state, l.id, &mut o);
        match o {
            Object::Stream(s) => Ok(s.content),
            _ => Ok(Vec::new()),
        }
    }

    fn open(bytes: &Bytes, base: usize) -> Option<Self> {
        let version = header_version(&bytes.window(base, 64).ok()?)?;
        let from = bytes.len().saturating_sub(1024).max(base);
        let start = startxref(&bytes.window(from, 1024).ok()?)?;
        if start >= bytes.len() - base {
            return None;
        }
        let mut me = Self {
            bytes: bytes.clone(),
            left: Mutex::default(),
            lock: None,
            base,
            version,
            trailer: Dictionary::new(),
            xref: Xref::new(0, XrefType::CrossReferenceTable),
            replaced: Vec::new(),
            slots: Vec::new(),
            containers: Mutex::new(HashMap::new()),
            unpacked: AtomicUsize::new(0),
            headers: OnceLock::new(),
            warm: Mutex::new(None),
        };
        let (xref, mut trailer) = me.section(start)?;
        let mut merged = xref;
        // Hybrid file: the table's own entries win over its cross-reference stream (§7.5.8.4).
        let mut pending: Vec<i64> = trailer
            .get(b"XRefStm")
            .and_then(Object::as_i64)
            .into_iter()
            .collect();
        let mut prev = trailer.remove(b"Prev").and_then(|o| o.as_i64().ok());
        let mut seen = HashSet::new();
        loop {
            for at in pending.drain(..) {
                let at = usize::try_from(at).ok()?;
                if seen.insert(at) {
                    let (x, _) = me.section(at)?;
                    merged.merge(x);
                }
            }
            let Some(p) = prev.take() else { break };
            let at = usize::try_from(p).ok()?;
            if !seen.insert(at) {
                break;
            }
            let (x, t) = me.section(at)?;
            for (n, e) in &x.entries {
                let XrefEntry::Compressed { container, .. } = *e else {
                    continue;
                };
                let newer = merged.get(*n).is_none() && merged.get(container).is_some();
                if newer && me.replaced.last() != Some(&container) {
                    me.replaced.push(container);
                }
            }
            merged.merge(x);
            pending.extend(t.get(b"XRefStm").and_then(Object::as_i64));
            prev = t.get(b"Prev").and_then(Object::as_i64).ok();
        }
        if !trailer.has(b"Root") {
            return None;
        }
        merged.entries.retain(|n, _| *n <= MAX_OBJECT);
        merged.size = merged.max_id().checked_add(1)?;
        me.slots = (0..merged.size).map(|_| OnceLock::new()).collect();
        me.xref = merged;
        me.trailer = trailer;
        Some(me)
    }

    /// The encryption dictionary, without references.
    fn encryption(&self) -> Option<Dictionary> {
        let get = |r: ObjectId| self.get(r, 0);
        let e = self.trailer.get(b"Encrypt").ok()?;
        match crate::pubkey36::inlined(e, &get, 0) {
            Object::Dictionary(d) => Some(d),
            _ => None,
        }
    }

    /// The key `password` gives (`None`: a dictionary written into the trailer, or none).
    fn unlock(&self, password: &str) -> Option<Result<(EncryptionState, ObjectId), String>> {
        let id = self.trailer.get(b"Encrypt").and_then(Object::as_reference);
        let id = id.ok()?;
        if let Some(d) = self.encryption().filter(crate::pubkey36::is_ours) {
            return Some(crate::pubkey36::unlock(&d, password).map(|s| (s, id)));
        }
        let mut d = lopdf::Document::new();
        d.trailer = self.trailer.clone();
        if let Ok(Object::Reference(r)) = self.trailer.get(b"ID") {
            d.trailer.set("ID", self.get(*r, 0)?.clone());
        }
        d.objects.insert(id, self.get(id, 0)?.clone());
        Some(crypt::unlock(&mut d, id, password).map(|s| (s, id)))
    }

    /// One cross-reference section at `at`: a table with its trailer, or a stream.
    fn section(&self, at: usize) -> Option<(Xref, Dictionary)> {
        // `Some(None)`: no table here.
        let read = |buf: &[u8]| {
            let mut lx = Lexer::new(buf);
            lx.skip_white();
            if !buf.get(lx.pos()..).is_some_and(|b| b.starts_with(b"xref")) {
                return (Some(None), lx.pos());
            }
            lx.seek(lx.pos() + 4);
            let t = table(&mut lx).map(Some);
            (t, lx.pos())
        };
        if let Some(t) = self.read_on(at, read)? {
            return Some(t);
        }
        let (_, obj) = self.parse_at(at, 0)?;
        match obj {
            Object::Stream(s) => xref_stream(&s),
            _ => None,
        }
    }

    /// Object `id` (not followed when it is a reference).
    fn get(&self, id: ObjectId, chain: u32) -> Option<&Object> {
        let slot = self.slots.get(id.0 as usize)?;
        if slot.get().is_none() {
            if chain > MAX_CHAIN {
                return None;
            }
            let v = self.load(id.0, chain, true);
            let _ = slot.set(v);
        }
        match slot.get()? {
            Some((i, o)) if *i == id => Some(o),
            _ => None,
        }
    }

    /// Object number `n`; `leave`: large streams stay in the file.
    fn load(&self, n: u32, chain: u32, leave: bool) -> Option<(ObjectId, Object)> {
        match *self.xref.get(n)? {
            XrefEntry::Normal { offset, generation } => {
                let id = (n, generation);
                let (i, mut o) = self
                    .parse_with(offset as usize, chain, leave)
                    .filter(|(i, _)| *i == id)
                    .or_else(|| {
                        let at = *self.headers().get(&id)?;
                        self.parse_with(at, chain, leave)
                    })?;
                if let Some((state, _)) = self.lock.as_ref().filter(|l| l.1 != i) {
                    match o {
                        // Its data is decrypted when it is read.
                        Object::Stream(mut s) if is_left(&s) => {
                            let mut d = Object::Dictionary(std::mem::take(&mut s.dict));
                            let _ = decrypt_object(state, i, &mut d);
                            if let Object::Dictionary(d) = d {
                                s.dict = d;
                            }
                            o = Object::Stream(s);
                        }
                        ref mut o => {
                            let _ = decrypt_object(state, i, o);
                        }
                    }
                }
                Some((i, o))
            }
            XrefEntry::Compressed { container, .. } => {
                let objs = self.container(container, chain)?;
                let id = (n, 0);
                objs.get(&id).map(|o| (id, o.clone()))
            }
            XrefEntry::Free | XrefEntry::UnusableFree => None,
        }
    }

    /// The objects of object stream `n` (§7.5.7).
    fn container(&self, n: u32, chain: u32) -> Option<Arc<BTreeMap<ObjectId, Object>>> {
        if let Some(m) = self.containers.lock().ok()?.get(&n) {
            return Some(m.clone());
        }
        let Object::Stream(s) = self.get((n, 0), chain + 1)? else {
            return None;
        };
        if !s.dict.has_type(b"ObjStm") {
            return None;
        }
        // A stream that cannot be read is empty from now on, not tried for each object.
        let used = self.unpacked.load(Ordering::Relaxed);
        let read = if used > MAX_UNPACKED { None } else { unpack(s) };
        let (objs, size) = read.unwrap_or_default();
        self.unpacked.fetch_add(size, Ordering::Relaxed);
        let objs = Arc::new(objs);
        let mut m = self.containers.lock().ok()?;
        Some(m.entry(n).or_insert(objs).clone())
    }

    /// Every `n g obj` header in the file.
    fn headers(&self) -> &HashMap<ObjectId, usize> {
        self.headers.get_or_init(|| {
            // Pieces with the end of the one before, where a header may have begun.
            const BACK: usize = 64;
            let mut out = HashMap::new();
            let mut at = 0;
            while let Some((buf, end)) = self.window(at, 1 << 20) {
                let mut i = 0;
                while let Some(p) = find(&buf, b"obj", i) {
                    i = p + 3;
                    // The next piece has it whole.
                    if !end && p + 4 > buf.len() {
                        break;
                    }
                    if let Some((id, start)) = header_before(&buf, p) {
                        if start > 0 || at == 0 {
                            out.insert(id, at + start);
                        }
                    }
                }
                if end {
                    break;
                }
                at += buf.len() - BACK;
            }
            out
        })
    }

    /// The indirect object whose header starts at `at` (§7.3.10).
    fn parse_at(&self, at: usize, chain: u32) -> Option<(ObjectId, Object)> {
        self.parse_with(at, chain, false)
    }

    fn parse_with(&self, at: usize, chain: u32, leave: bool) -> Option<(ObjectId, Object)> {
        let length = |r: ObjectId| self.get(r, chain + 1).and_then(|o| o.as_i64().ok());
        if let Some(buf) = self.bytes.memory() {
            return object_at(buf.get(self.base..)?, at, &length);
        }
        let head = self.read_on(at, |buf| {
            let mut lx = Lexer::new(buf);
            let h = head_at(buf, &mut lx);
            let seen = match &h {
                Some(Head::Stream(.., start)) => lx.pos().max(*start),
                _ => lx.pos(),
            };
            (h, seen)
        })?;
        let (id, dict, start) = match head {
            Head::Plain(id, o) => return Some((id, o)),
            Head::Stream(id, dict, start) => (id, dict, self.base + at + start),
        };
        let size = self.bytes.len();
        // `endstream` stands at `end`, after white space.
        let ends_at = |end: usize| {
            self.bytes.window(end, PIECE).is_ok_and(|w| {
                let k = w.iter().take_while(|c| c.is_ascii_whitespace()).count();
                w[k..].starts_with(b"endstream")
            })
        };
        let end = declared(&dict, &length)
            .and_then(|l| start.checked_add(l))
            .filter(|&e| e <= size && ends_at(e))
            .or_else(|| {
                let e = self.bytes.find(b"endstream", start).ok()??;
                let back = self.bytes.get(e.saturating_sub(2).max(start)..e).ok()?;
                Some(e - end_of_line(&back))
            })?;
        // What the reader itself needs is read now.
        let own = dict.has_type(b"ObjStm") || dict.has_type(b"XRef");
        if !leave || own || end - start < LARGE {
            let data = self.bytes.get(start..end).ok()?.into_owned();
            return Some((id, Object::Stream(Stream::new(dict, data))));
        }
        let mut s = Stream::new(dict, Vec::new());
        s.dict.set("Length", i64::try_from(end - start).ok()?);
        s.start_position = Some(start | LEFT);
        let left = self.left.lock();
        let mut left = left.unwrap_or_else(std::sync::PoisonError::into_inner);
        let range = start..end;
        left.insert(start, Left { range, id });
        Some((id, Object::Stream(s)))
    }

    /// Every object the cross-reference information lists, read on several threads. The large
    /// streams of a large file stay where they are.
    fn everything(&self) -> lopdf::Document {
        let mut d = lopdf::Document::new();
        d.version.clone_from(&self.version);
        d.trailer = self.trailer.clone();
        d.reference_table = self.xref.clone();
        d.max_id = self.xref.size.saturating_sub(1);
        d.encryption_state = self.lock.as_ref().map(|l| l.0.clone());
        let numbers: Vec<u32> = self.xref.entries.keys().copied().collect();
        let read = &|part: &[u32]| -> Vec<(ObjectId, Object)> {
            let one = |&n: &u32| match self.slots.get(n as usize)?.get() {
                Some(o) => o.clone(),
                None => self.load(n, 0, true),
            };
            part.iter().filter_map(one).collect()
        };
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().clamp(1, 8));
        let part = numbers.len().div_ceil(threads).max(2000);
        let parts: Vec<_> = std::thread::scope(|s| {
            let started: Vec<_> = numbers
                .chunks(part)
                .map(|c| {
                    let name = std::thread::Builder::new().name("pdf-objects".into());
                    (c, name.spawn_scoped(s, move || read(c)).ok())
                })
                .collect();
            started
                .into_iter()
                // Where threads are not available, here and now.
                .map(|(c, h)| h.and_then(|h| h.join().ok()).unwrap_or_else(|| read(c)))
                .collect()
        });
        d.objects = parts.into_iter().flatten().collect();
        d
    }
}

/// An indirect object without its stream data.
enum Head {
    Plain(ObjectId, Object),
    /// The dictionary, and where the data starts.
    Stream(ObjectId, Dictionary, usize),
}

/// The object whose header `lx` stands at in `buf` (§7.3.10).
fn head_at(buf: &[u8], lx: &mut Lexer) -> Option<Head> {
    let Some(Tok::Obj(Object::Integer(n))) = lx.token() else {
        return None;
    };
    let Some(Tok::Obj(Object::Integer(g))) = lx.token() else {
        return None;
    };
    if !matches!(lx.token(), Some(Tok::Op(w)) if w == b"obj") {
        return None;
    }
    let id = (u32::try_from(n).ok()?, u16::try_from(g).ok()?);
    let first = lx.token()?;
    let obj = value(lx, first, 0)?;
    let Object::Dictionary(dict) = obj else {
        return Some(Head::Plain(id, obj));
    };
    // A stream follows its dictionary (§7.3.8).
    match lx.token() {
        Some(Tok::Op(w)) if w == b"stream" => {}
        _ => return Some(Head::Plain(id, Object::Dictionary(dict))),
    }
    let mut start = lx.pos();
    while matches!(buf.get(start), Some(b' ' | b'\t')) {
        start += 1;
    }
    if buf.get(start..start + 2) == Some(b"\r\n") {
        start += 2;
    } else if matches!(buf.get(start), Some(b'\n' | b'\r')) {
        start += 1;
    }
    Some(Head::Stream(id, dict, start))
}

/// The `/Length` of a stream; `length_of` reads an indirect one.
fn declared(dict: &Dictionary, length_of: &dyn Fn(ObjectId) -> Option<i64>) -> Option<usize> {
    let length = match dict.get(b"Length") {
        Ok(Object::Reference(r)) => length_of(*r),
        Ok(o) => o.as_i64().ok(),
        Err(_) => None,
    };
    length.and_then(|l| usize::try_from(l).ok())
}

/// Length of the end-of-line marker `b` ends with.
fn end_of_line(b: &[u8]) -> usize {
    if b.ends_with(b"\r\n") {
        2
    } else {
        usize::from(matches!(b.last(), Some(b'\r' | b'\n')))
    }
}

/// The dictionary written in `text`.
pub(crate) fn dictionary_of(text: &[u8]) -> Option<Dictionary> {
    let all = [b"1 0 obj ", text, b" endobj"].concat();
    match object_at(&all, 0, &|_| None)?.1 {
        Object::Dictionary(d) => Some(d),
        _ => None,
    }
}

/// The indirect object whose header starts at `at` of `buf` (§7.3.10); `length_of` reads an
/// indirect stream length.
fn object_at(
    buf: &[u8],
    at: usize,
    length_of: &dyn Fn(ObjectId) -> Option<i64>,
) -> Option<(ObjectId, Object)> {
    let (id, dict, start) = match head_at(buf, &mut Lexer::at(buf, at))? {
        Head::Plain(id, o) => return Some((id, o)),
        Head::Stream(id, dict, start) => (id, dict, start),
    };
    let ends_at = |end: usize| {
        let mut e = end;
        while buf.get(e).is_some_and(u8::is_ascii_whitespace) {
            e += 1;
        }
        buf.get(e..).is_some_and(|r| r.starts_with(b"endstream"))
    };
    let end = declared(&dict, length_of)
        .and_then(|l| start.checked_add(l))
        .filter(|&e| e <= buf.len() && ends_at(e))
        .or_else(|| {
            // Wrong /Length: the data ends at `endstream`, less its end-of-line marker.
            let e = find(buf, b"endstream", start)?;
            Some(e - end_of_line(&buf[start..e]))
        })?;
    let data = buf.get(start..end)?.to_vec();
    Some((id, Object::Stream(Stream::new(dict, data))))
}

/// The stream object at `at`, read without a cross-reference table.
pub(crate) fn stream_at(buf: &[u8], at: usize) -> Option<Stream> {
    match object_at(buf, at, &|_| None)?.1 {
        Object::Stream(s) => Some(s),
        _ => None,
    }
}

/// An array / dictionary / reference-aware value starting with token `first` (§7.3).
fn value(lx: &mut Lexer, first: Tok, depth: u32) -> Option<Object> {
    if depth > MAX_DEPTH {
        return None;
    }
    match first {
        Tok::Obj(Object::Integer(n)) if n >= 0 => {
            // `n g R` is a reference (§7.3.10).
            let back = lx.pos();
            if let Some(Tok::Obj(Object::Integer(g))) = lx.token() {
                if let Some(Tok::Op(w)) = lx.token() {
                    if w == b"R" {
                        if let (Ok(n), Ok(g)) = (u32::try_from(n), u16::try_from(g)) {
                            return Some(Object::Reference((n, g)));
                        }
                    }
                }
            }
            lx.seek(back);
            Some(Object::Integer(n))
        }
        Tok::Obj(o) => Some(o),
        Tok::ArrayStart => {
            let mut items = Vec::new();
            loop {
                match lx.token()? {
                    Tok::ArrayEnd => break,
                    Tok::DictEnd | Tok::Op(_) => {}
                    t => items.extend(value(lx, t, depth + 1)),
                }
            }
            Some(Object::Array(items))
        }
        Tok::DictStart => {
            let mut d = Dictionary::new();
            let mut key: Option<Vec<u8>> = None;
            loop {
                match lx.token()? {
                    Tok::DictEnd => break,
                    Tok::ArrayEnd | Tok::Op(_) => {}
                    t => {
                        let Some(o) = value(lx, t, depth + 1) else {
                            continue;
                        };
                        match key.take() {
                            None => {
                                if let Object::Name(n) = o {
                                    key = Some(n);
                                }
                            }
                            Some(k) => d.set(k, o),
                        }
                    }
                }
            }
            Some(Object::Dictionary(d))
        }
        Tok::ArrayEnd | Tok::DictEnd | Tok::Op(_) => None,
    }
}

/// A cross-reference table after its `xref` keyword, then its trailer (§7.5.4, §7.5.5).
/// Free entries are not recorded (as lopdf), so they never hide an older entry.
fn table(lx: &mut Lexer) -> Option<(Xref, Dictionary)> {
    let mut x = Xref::new(0, XrefType::CrossReferenceTable);
    loop {
        match lx.token()? {
            Tok::Op(w) if w == b"trailer" => break,
            Tok::Obj(Object::Integer(start)) => {
                let Some(Tok::Obj(Object::Integer(count))) = lx.token() else {
                    return None;
                };
                let start = u32::try_from(start).ok()?;
                for i in 0..u32::try_from(count).ok()? {
                    let Some(Tok::Obj(Object::Integer(off))) = lx.token() else {
                        return None;
                    };
                    let Some(Tok::Obj(Object::Integer(gen))) = lx.token() else {
                        return None;
                    };
                    match lx.token()? {
                        Tok::Op(k) if k == b"n" => {
                            if let (Ok(offset), Ok(generation)) =
                                (u32::try_from(off), u16::try_from(gen))
                            {
                                x.insert(
                                    start.checked_add(i)?,
                                    XrefEntry::Normal { offset, generation },
                                );
                            }
                        }
                        Tok::Op(k) if k == b"f" => {}
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
    }
    let first = lx.token()?;
    let Object::Dictionary(t) = value(lx, first, 0)? else {
        return None;
    };
    x.size = u32::try_from(t.get(b"Size").and_then(Object::as_i64).ok()?).ok()?;
    Some((x, t))
}

/// The decoded data of an object stream or cross-reference stream, at most [`MAX_PACKED`].
fn packed(s: &Stream) -> Option<Vec<u8>> {
    // Their filters and parameters are direct objects (§7.5.7, §7.5.8.2).
    let none = Document::from(lopdf::Document::new());
    let (data, _) = crate::filters::decode_within(&none, &s.dict, &s.content, MAX_PACKED).ok()?;
    Some(data)
}

/// The objects of the object stream `s` (§7.5.7): `N` pairs of object number and offset, then
/// the objects from `/First` on.
/// Also how many bytes it unpacked to.
pub(crate) fn unpack(s: &Stream) -> Option<(BTreeMap<ObjectId, Object>, usize)> {
    let data = packed(s)?;
    let first = s.dict.get(b"First").and_then(Object::as_i64).ok()?;
    let first = usize::try_from(first).ok()?;
    let mut head = Lexer::new(data.get(..first)?);
    let mut out = BTreeMap::new();
    while let Some(Tok::Obj(Object::Integer(n))) = head.token() {
        let Some(Tok::Obj(Object::Integer(at))) = head.token() else {
            break;
        };
        let (Ok(n), Ok(at)) = (u32::try_from(n), usize::try_from(at)) else {
            continue;
        };
        let Some(at) = at.checked_add(first).filter(|&a| a < data.len()) else {
            continue;
        };
        let mut lx = Lexer::at(&data, at);
        let Some(o) = lx.token().and_then(|t| value(&mut lx, t, 0)) else {
            continue;
        };
        if n <= MAX_OBJECT {
            out.insert((n, 0), o);
        }
    }
    Some((out, data.len()))
}

/// The object numbers the object stream `s` names; `None` when it cannot be read.
fn packed_numbers(s: &Stream) -> Option<HashSet<u32>> {
    let data = packed(s)?;
    let first = s.dict.get(b"First").and_then(Object::as_i64).ok()?;
    let mut head = Lexer::new(data.get(..usize::try_from(first).ok()?)?);
    let mut out = HashSet::new();
    while let Some(Tok::Obj(Object::Integer(n))) = head.token() {
        out.extend(u32::try_from(n));
        head.token();
    }
    Some(out)
}

/// A cross-reference stream (§7.5.8): its entries, and its dictionary as the trailer.
fn xref_stream(s: &Stream) -> Option<(Xref, Dictionary)> {
    let data = packed(s)?;
    let ints = |k: &[u8]| -> Option<Vec<i64>> {
        let a = s.dict.get(k).and_then(Object::as_array).ok()?;
        a.iter().map(|o| o.as_i64().ok()).collect()
    };
    let size = s.dict.get(b"Size").and_then(Object::as_i64).ok()?;
    let widths = ints(b"W")?;
    let w = |i: usize| widths.get(i).and_then(|v| usize::try_from(*v).ok());
    let (w0, w1, w2) = (w(0)?, w(1)?, w(2)?);
    // Offsets and generations have at most eight bytes; no entry is empty.
    if w0 > 8 || w1 > 8 || w2 > 8 || w0 + w1 + w2 == 0 {
        return None;
    }
    let index = ints(b"Index").unwrap_or_else(|| vec![0, size]);
    let field = |b: &[u8]| b.iter().fold(0_u64, |v, b| v << 8 | u64::from(*b));
    let mut x = Xref::new(u32::try_from(size).ok()?, XrefType::CrossReferenceStream);
    let mut rows = data.chunks_exact(w0 + w1 + w2);
    'all: for part in index.chunks_exact(2) {
        for k in 0..part[1] {
            // Fewer entries than promised: the ones there are.
            let Some(row) = rows.next() else { break 'all };
            let kind = if w0 == 0 { 1 } else { field(&row[..w0]) };
            let (a, b) = (field(&row[w0..w0 + w1]), field(&row[w0 + w1..]));
            let n = part[0].checked_add(k).and_then(|n| u32::try_from(n).ok());
            let (Some(n), Ok(a), b) = (n, u32::try_from(a), b as u16) else {
                continue;
            };
            match kind {
                1 => x.insert(
                    n,
                    XrefEntry::Normal {
                        offset: a,
                        generation: b,
                    },
                ),
                2 => x.insert(
                    n,
                    XrefEntry::Compressed {
                        container: a,
                        index: b,
                    },
                ),
                _ => {}
            }
        }
    }
    let mut trailer = s.dict.clone();
    for k in [&b"Length"[..], b"W", b"Index"] {
        trailer.remove(k);
    }
    Some((x, trailer))
}

/// Every object of a file that may have no pages (form data, an audit): by its own table, by a
/// rebuilt one, or through `lopdf`.
pub(crate) fn read_any(bytes: Vec<u8>) -> Result<Document, String> {
    let base = bytes.windows(5).take(1024).position(|w| w == b"%PDF-");
    let base = base.ok_or("not a PDF file")?;
    let shared = Bytes::from(bytes);
    let bytes = shared.whole()?;
    if let Opened::Ready(d) = Document::open_lazy(&shared, base, "") {
        return Ok(*d);
    }
    if let Some(b) = crate::repair::rebuild(&bytes[base..]) {
        if let Opened::Ready(d) = Document::open_lazy(&b.into(), 0, "") {
            return Ok(*d);
        }
    }
    load_whole(&bytes[base..]).map(Into::into)
}

/// The whole file through `lopdf`, for what [`Lazy`] cannot read. Its parser has no limits: it
/// overflows the stack on deeply nested arrays and unpacks object streams of any size, which
/// ends the whole program, so files that could do that are refused.
pub(crate) fn load_whole(bytes: &[u8]) -> Result<lopdf::Document, String> {
    if nesting(bytes) > MAX_DEPTH as usize || !packed_fits(bytes) {
        return Err("the file is damaged".into());
    }
    lopdf::Document::load_mem(bytes).map_err(|e| format!("PDF: {e}"))
}

/// Deepest nesting of arrays and dictionaries in the file, stream data and strings left out.
pub(crate) fn nesting(b: &[u8]) -> usize {
    let (mut depth, mut deepest, mut i) = (0_usize, 0, 0);
    while i < b.len() {
        match b[i] {
            b'[' => depth += 1,
            b'<' if b.get(i + 1) == Some(&b'<') => {
                depth += 1;
                i += 1;
            }
            b'>' if b.get(i + 1) == Some(&b'>') => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b']' => depth = depth.saturating_sub(1),
            b'(' => {
                // To the end of the string (§7.3.4.2).
                let mut open = 1;
                while open > 0 && i + 1 < b.len() {
                    i += 1;
                    match b[i] {
                        b'\\' => i += 1,
                        b'(' => open += 1,
                        b')' => open -= 1,
                        _ => {}
                    }
                }
            }
            b's' if b[i..].starts_with(b"stream") => {
                i = find(b, b"endstream", i + 6).map_or(i + 5, |e| e + 8);
                depth = 0;
            }
            b'e' if b[i..].starts_with(b"endobj") => depth = 0,
            _ => {}
        }
        deepest = deepest.max(depth);
        i += 1;
    }
    deepest
}

/// Whether every object stream in the file unpacks to at most [`MAX_PACKED`] bytes, and all of
/// them together to a few times that.
fn packed_fits(b: &[u8]) -> bool {
    let mut total = 0;
    let mut from = 0;
    while let Some(at) = find(b, b"stream", from) {
        from = at + 6;
        if at >= 3 && b[at - 3..].starts_with(b"end") {
            continue;
        }
        let end = find(b, b"endstream", from).unwrap_or(b.len());
        // The dictionary before the data, from its object's header on.
        let head = &b[at.saturating_sub(4096)..at];
        let own = rfind(head, b" obj", 0).map_or(head, |p| &head[p + 4..]);
        let mut lx = Lexer::new(own);
        let dict = lx.token().and_then(|t| value(&mut lx, t, 0));
        if let Some(Object::Dictionary(d)) = dict {
            // A cross-reference stream is unpacked too.
            if d.has_type(b"ObjStm") || d.has_type(b"XRef") {
                let mut start = from;
                if b.get(start) == Some(&b'\r') {
                    start += 1;
                }
                if b.get(start) == Some(&b'\n') {
                    start += 1;
                }
                let s = Stream::new(d, b.get(start..end).unwrap_or_default().to_vec());
                if s.dict.has_type(b"XRef") && xref_stream(&s).is_none() {
                    return false;
                }
                match packed(&s) {
                    Some(v) => total += v.len(),
                    None if s.content.len() < 32 => {}
                    None => return false,
                }
                if total > 4 * MAX_PACKED {
                    return false;
                }
            }
        }
        from = end;
    }
    true
}

/// `1.7` from a `%PDF-1.7` header.
fn header_version(buf: &[u8]) -> Option<String> {
    let rest = buf.strip_prefix(b"%PDF-")?;
    let v: Vec<u8> = rest
        .iter()
        .take(8)
        .take_while(|c| c.is_ascii_digit() || **c == b'.')
        .copied()
        .collect();
    (!v.is_empty()).then(|| String::from_utf8_lossy(&v).into_owned())
}

/// Offset after `startxref` near the end of the file (§7.5.5).
fn startxref(buf: &[u8]) -> Option<usize> {
    let tail = buf.len().saturating_sub(1024);
    let at = rfind(buf, b"startxref", tail)?;
    let mut lx = Lexer::at(buf, at + 9);
    match lx.token()? {
        Tok::Obj(Object::Integer(v)) => usize::try_from(v).ok(),
        _ => None,
    }
}

fn find(buf: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    let hay = buf.get(from..)?;
    hay.windows(pat.len())
        .position(|w| w == pat)
        .map(|p| p + from)
}

fn rfind(buf: &[u8], pat: &[u8], from: usize) -> Option<usize> {
    let hay = buf.get(from..)?;
    hay.windows(pat.len())
        .rposition(|w| w == pat)
        .map(|p| p + from)
}

/// The `n g` before an `obj` keyword at `p`, with where `n` starts.
fn header_before(buf: &[u8], p: usize) -> Option<(ObjectId, usize)> {
    if buf.get(p + 3).is_some_and(u8::is_ascii_alphanumeric) {
        return None;
    }
    let digits_back = |mut e: usize| -> Option<(u64, usize)> {
        while e > 0 && buf[e - 1].is_ascii_whitespace() {
            e -= 1;
        }
        let end = e;
        while e > 0 && buf[e - 1].is_ascii_digit() && end - e < 10 {
            e -= 1;
        }
        let s = std::str::from_utf8(buf.get(e..end)?).ok()?;
        Some((s.parse().ok()?, e))
    };
    let (g, gs) = digits_back(p)?;
    let (n, ns) = digits_back(gs)?;
    if ns > 0 && buf[ns - 1].is_ascii_alphanumeric() {
        return None;
    }
    Some(((u32::try_from(n).ok()?, u16::try_from(g).ok()?), ns))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready(f: Vec<u8>) -> Option<Document> {
        match Document::open_lazy(&f.into(), 0, "") {
            Opened::Ready(d) => Some(*d),
            _ => None,
        }
    }

    /// A file with a classic table, then an incremental update with a cross-reference stream
    /// and an object stream.
    fn sample() -> Vec<u8> {
        let mut f = b"%PDF-1.5\n%\xe2\xe3\n".to_vec();
        let mut offs = [0usize; 6];
        let mut obj = |f: &mut Vec<u8>, n: usize, body: &[u8]| {
            offs[n] = f.len();
            f.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
            f.extend_from_slice(body);
            f.extend_from_slice(b"\nendobj\n");
        };
        obj(&mut f, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        obj(&mut f, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        obj(
            &mut f,
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>",
        );
        obj(&mut f, 4, b"<< /Length 5 0 R >>\nstream\nBT ET\nendstream");
        obj(&mut f, 5, b"5");
        let x = f.len();
        f.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
        for o in &offs[1..] {
            f.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        f.extend_from_slice(b"trailer\n<< /Size 6 /Root 1 0 R >>\n");
        f.extend_from_slice(format!("startxref\n{x}\n%%EOF\n").as_bytes());
        // Update: object 3 replaced by one inside object stream 6, a new title in 7.
        let inner =
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Contents 4 0 R >> (Updated)";
        let head = format!("3 0 7 {} ", inner.len() - 9);
        let mut content = head.clone().into_bytes();
        content.extend_from_slice(inner);
        let o6 = f.len();
        f.extend_from_slice(
            format!(
                "6 0 obj\n<< /Type /ObjStm /N 2 /First {} /Length {} >>\nstream\n",
                head.len(),
                content.len()
            )
            .as_bytes(),
        );
        f.extend_from_slice(&content);
        f.extend_from_slice(b"\nendstream\nendobj\n");
        let o8 = f.len();
        // Cross-reference stream: W [1 4 2], entries for 3, 6, 7, 8.
        let mut rows = Vec::new();
        let mut row = |t: u8, a: u32, b: u16| {
            rows.push(t);
            rows.extend_from_slice(&a.to_be_bytes());
            rows.extend_from_slice(&b.to_be_bytes());
        };
        row(2, 6, 0);
        row(1, o6 as u32, 0);
        row(2, 6, 1);
        row(1, o8 as u32, 0);
        f.extend_from_slice(
            format!(
                "8 0 obj\n<< /Type /XRef /Size 9 /W [1 4 2] /Index [3 1 6 3] /Root 1 0 R /Info 9 0 R /Prev {x} /Length {} >>\nstream\n",
                rows.len()
            )
            .as_bytes(),
        );
        f.extend_from_slice(&rows);
        f.extend_from_slice(b"\nendstream\nendobj\n");
        f.extend_from_slice(format!("startxref\n{o8}\n%%EOF\n").as_bytes());
        f
    }

    #[test]
    fn reads_tables_streams_and_object_streams_on_demand() {
        let bytes = Arc::new(sample());
        let doc = ready(bytes.to_vec()).expect("lazy");
        assert_eq!(doc.pdf_version(), "1.5");
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 1);
        let page = doc.get_dictionary(pages[&1]).expect("page");
        // The newest page (from the object stream) wins over the table's.
        let mb = page
            .get(b"MediaBox")
            .and_then(Object::as_array)
            .expect("box");
        assert_eq!(mb[2].as_i64().ok(), Some(300));
        // Indirect /Length.
        let c = doc
            .get_object((4, 0))
            .and_then(Object::as_stream)
            .expect("stream");
        assert_eq!(c.content, b"BT ET");
        assert_eq!(
            doc.get_object((7, 0)).and_then(Object::as_str).ok(),
            Some(&b"Updated"[..])
        );
        assert!(doc.get_object((9, 0)).is_err());
        assert!(!doc.is_materialized());
        // The whole document matches lopdf's own loader.
        let full = lopdf::Document::load_mem(&bytes).expect("lopdf");
        for (id, o) in &full.objects {
            if *id == (8, 0) || *id == (6, 0) {
                continue;
            }
            assert_eq!(doc.get_object(*id).ok(), Some(o), "{id:?}");
        }
        assert_eq!(doc.objects.len(), full.objects.len());
        assert!(doc.is_materialized());
    }

    #[test]
    fn wrong_offsets_and_lengths_still_read() {
        let mut f = sample();
        // Break the table offset of object 2 and the stream length of object 4 (object 5).
        let five = find(
            &f,
            b"5 0 obj
5",
            0,
        )
        .expect("five")
            + 8;
        f[five] = b'9';
        let x = find(
            &f,
            b"xref
0 6
",
            0,
        )
        .expect("xref")
            + 9
            + 20 * 2;
        f[x..x + 10].copy_from_slice(b"0000000017");
        let doc = ready(f).expect("lazy");
        assert!(doc.get_dictionary((2, 0)).is_ok());
        let c = doc
            .get_object((4, 0))
            .and_then(Object::as_stream)
            .expect("stream");
        assert_eq!(c.content, b"BT ET");
    }

    #[test]
    fn objects_that_cannot_be_read_are_made_known() {
        // Listed and nowhere in the file: harmless.
        let mut f = sample();
        let at = find(&f, b"5 0 obj", 0).expect("five");
        f[at..at + 7].copy_from_slice(b"% gone ");
        let doc = ready(f).expect("lazy");
        assert!(!doc.objects.contains_key(&(5, 0)));
        assert_eq!(doc.unread(), []);
        // There, and damaged beyond both readers.
        let mut f = sample();
        let at = find(&f, b"2 0 obj", 0).expect("two") + 8;
        f[at..at + 2].copy_from_slice(b"xx");
        let doc = ready(f).expect("lazy");
        assert_eq!(doc.unread(), [(2, 0)]);
        // An object stream that does not unpack.
        let mut f = sample();
        let at = find(&f, b"/First", 0).expect("first");
        f[at..at + 6].copy_from_slice(b"/Fixst");
        let mut doc = ready(f).expect("lazy");
        assert_eq!(doc.unread(), [(3, 0), (7, 0)]);
        // Known after the first edit too, and in a copy.
        doc.max_id += 1;
        assert_eq!(doc.clone().unread().len(), 2);
        assert_eq!(ready(sample()).expect("lazy").unread(), []);
    }

    #[test]
    fn garbage_does_not_panic() {
        let base = sample();
        for i in (0..base.len()).step_by(7) {
            let mut f = base.clone();
            f[i] = f[i].wrapping_add(0x55);
            f.truncate(base.len() - i % 13);
            if let Some(doc) = ready(f) {
                let _ = doc.get_pages();
                for n in 0..10 {
                    let _ = doc.get_object((n, 0));
                }
            }
        }
    }

    /// Our reader and `lopdf`'s give the same objects.
    fn same_as_lopdf(bytes: Vec<u8>, name: &str) {
        let Ok(theirs) = lopdf::Document::load_mem(&bytes) else {
            return;
        };
        let Some(doc) = ready(bytes) else { return };
        // Without its password `lopdf` gives nothing to compare with.
        if doc.is_encrypted() {
            return;
        }
        let ours = doc.lazy.as_ref().expect("lazy").everything();
        assert!(!ours.objects.is_empty(), "{name}");
        for (id, o) in &ours.objects {
            let mut o = o.clone();
            let mut t = theirs.objects.get(id).cloned();
            for s in [Some(&mut o), t.as_mut()].into_iter().flatten() {
                if let Object::Stream(s) = s {
                    s.start_position = None;
                }
            }
            // `lopdf` unpacks the object streams themselves; nothing reads them afterwards.
            let packed = o.as_stream().is_ok_and(|s| s.dict.has_type(b"ObjStm"));
            assert!(packed || Some(o) == t, "{name} {id:?}");
        }
    }

    #[test]
    fn the_whole_file_is_what_lopdf_reads() {
        same_as_lopdf(sample(), "sample");
        // More files by hand: `BO_PDF_SAME=<folder>`.
        let Some(dir) = std::env::var_os("BO_PDF_SAME") else {
            return;
        };
        for e in std::fs::read_dir(dir).expect("folder").flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "pdf") {
                let name = p.display().to_string();
                let bytes = std::fs::read(&p).expect("file");
                let t = std::time::Instant::now();
                let n = lopdf::Document::load_mem(&bytes).map_or(0, |d| d.objects.len());
                let a = t.elapsed().as_millis();
                let t = std::time::Instant::now();
                let m = ready(bytes.clone()).map_or(0, |d| d.objects.len());
                let b = t.elapsed().as_millis();
                println!("{name}: lopdf {n} in {a} ms, ours {m} in {b} ms");
                if n > 0 {
                    same_as_lopdf(bytes, &name);
                }
            }
        }
    }

    #[test]
    fn writes_go_to_the_full_document() {
        let doc = ready(sample()).expect("lazy");
        let mut copy = doc.clone();
        copy.objects.insert((20, 0), Object::Integer(1));
        assert!(copy.is_materialized() && copy.get_object((20, 0)).is_ok());
        assert!(!doc.is_materialized() && doc.get_object((20, 0)).is_err());
    }
}
