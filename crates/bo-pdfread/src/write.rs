//! Incremental updates (ISO 32000-1, §7.5.6): changed and new objects are appended after the
//! original bytes with a cross-reference section (a table, or a stream when the file uses
//! cross-reference streams) whose `/Prev` points at the previous one.
use crate::source::{Bytes, Parts};
use crate::store::Document;
use lopdf::{Dictionary, EncryptionState, Object, ObjectId, StringFormat};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;

fn name(out: &mut Vec<u8>, n: &[u8]) {
    out.push(b'/');
    for &c in n {
        if c.is_ascii_alphanumeric() || b"-_.+*,".contains(&c) {
            out.push(c);
        } else {
            out.extend_from_slice(format!("#{c:02X}").as_bytes());
        }
    }
}

/// A number as short as it reads back the same (§7.3.3 has no exponents, nor does `{v}`).
fn real(v: f32) -> String {
    if !v.is_finite() || v == 0.0 {
        return "0".into();
    }
    format!("{v}")
}

/// Serialise an object (streams get their `/Length` from the content).
pub(crate) fn object(out: &mut Vec<u8>, o: &Object) {
    match o {
        Object::Null => out.extend_from_slice(b"null"),
        Object::Boolean(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Object::Integer(i) => out.extend_from_slice(i.to_string().as_bytes()),
        Object::Real(r) => out.extend_from_slice(real(*r).as_bytes()),
        Object::Name(n) => name(out, n),
        Object::String(s, StringFormat::Hexadecimal) => {
            out.push(b'<');
            for c in s {
                out.extend_from_slice(format!("{c:02X}").as_bytes());
            }
            out.push(b'>');
        }
        Object::String(s, StringFormat::Literal) => {
            out.push(b'(');
            for &c in s {
                match c {
                    b'(' | b')' | b'\\' => {
                        out.push(b'\\');
                        out.push(c);
                    }
                    b'\r' => out.extend_from_slice(b"\\r"),
                    b'\n' => out.extend_from_slice(b"\\n"),
                    _ => out.push(c),
                }
            }
            out.push(b')');
        }
        Object::Array(a) => {
            out.push(b'[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                object(out, v);
            }
            out.push(b']');
        }
        Object::Dictionary(d) => dict(out, d),
        Object::Stream(s) => {
            let mut d = s.dict.clone();
            d.set("Length", s.content.len() as i64);
            dict(out, &d);
            out.extend_from_slice(b"\nstream\n");
            out.extend_from_slice(&s.content);
            out.extend_from_slice(b"\nendstream");
        }
        Object::Reference((n, g)) => out.extend_from_slice(format!("{n} {g} R").as_bytes()),
    }
}

fn dict(out: &mut Vec<u8>, d: &Dictionary) {
    out.extend_from_slice(b"<<");
    for (k, v) in d {
        name(out, k);
        out.push(b' ');
        object(out, v);
    }
    out.extend_from_slice(b">>");
}

/// Stream `s` of the file with its data as it stands there (`r` of `bytes`).
fn copied(out: &mut Out, dictionary: &Dictionary, bytes: &Bytes, r: Range<usize>) {
    let mut d = dictionary.clone();
    d.set("Length", r.len() as i64);
    dict(&mut out.new, &d);
    out.new.extend_from_slice(b"\nstream\n");
    out.range(bytes, r);
    out.new.extend_from_slice(b"\nendstream");
}

/// A file being written: ranges of the old one, and what is new.
#[derive(Default)]
struct Out {
    parts: Parts,
    /// What comes after `parts`.
    new: Vec<u8>,
}

impl Out {
    fn len(&self) -> usize {
        self.parts.len() + self.new.len()
    }

    fn range(&mut self, bytes: &Bytes, r: Range<usize>) {
        self.parts.add(std::mem::take(&mut self.new));
        self.parts.add_range(bytes, r);
    }

    fn done(mut self) -> Parts {
        self.parts.add(self.new);
        self.parts
    }
}

/// Write object `id` with its header; large streams of the opened file are copied as they stand
/// there when they can be.
fn indirect(
    out: &mut Out,
    doc: &Document,
    id: ObjectId,
    o: &Object,
    state: Option<&EncryptionState>,
) -> Result<(), String> {
    out.new
        .extend_from_slice(format!("{} {} obj\n", id.0, id.1).as_bytes());
    let encrypted = |o: &Object| -> Result<Object, String> {
        let mut o = o.clone();
        if let Some(state) = state {
            // Strings and streams of an encrypted file are encrypted per object (§7.6.2).
            lopdf::encryption::encrypt_object(state, id, &mut o).map_err(|e| e.to_string())?;
        }
        Ok(o)
    };
    let left = match o {
        Object::Stream(s) => doc.as_it_stands(s, id, state),
        _ => None,
    };
    if let Some((bytes, r)) = left {
        // The strings of its dictionary; it has no data.
        if let Object::Stream(s) = encrypted(o)? {
            copied(out, &s.dict, bytes, r);
        }
    } else {
        let o = doc.whole_object(o)?;
        if state.is_some() {
            object(&mut out.new, &encrypted(&o)?);
        } else {
            object(&mut out.new, &o);
        }
    }
    out.new.extend_from_slice(b"\nendobj\n");
    Ok(())
}

/// Where an object of a new file is.
enum Place {
    At(usize, u16),
    /// Number of the object stream, and which of its objects.
    In(u32, usize),
}

/// Most objects in an object stream.
const PACKED: usize = 200;

/// `doc` as a new file (§7.5), large streams of the file it was opened from copied and not
/// read. `packed`: objects without data go into object streams (§7.5.7), listed by a
/// cross-reference stream. Also the encryption dictionary the file got.
pub(crate) fn whole(
    doc: &Document,
    state: Option<&EncryptionState>,
    packed: bool,
) -> Result<(Parts, Option<(ObjectId, Object)>), String> {
    let mut out = Out::default();
    let version = if packed && doc.version.as_str() < "1.5" {
        "1.5"
    } else {
        &doc.version
    };
    out.new
        .extend_from_slice(format!("%PDF-{version}\n%").as_bytes());
    out.new.extend_from_slice(&[0xe2, 0xe3, 0xcf, 0xd3, b'\n']);
    let mut places: BTreeMap<u32, Place> = BTreeMap::new();
    let mut small: Vec<(u32, Vec<u8>)> = Vec::new();
    for (&id, o) in &doc.objects {
        if packed && id.1 == 0 && !matches!(o, Object::Stream(_)) {
            let mut b = Vec::new();
            object(&mut b, o);
            small.push((id.0, b));
            continue;
        }
        places.insert(id.0, Place::At(out.len(), id.1));
        indirect(&mut out, doc, id, o, state)?;
    }
    let mut next = doc.objects.keys().map(|k| k.0).max().unwrap_or(0) + 1;
    let mut trailer = doc.trailer.clone();
    let encrypt = match state {
        Some(state) => {
            let d = Object::Dictionary(crate::pubkey36::dictionary(state)?);
            let id = (next, 0);
            next += 1;
            places.insert(id.0, Place::At(out.len(), 0));
            // It is not encrypted itself.
            indirect(&mut out, doc, id, &d, None)?;
            trailer.set("Encrypt", Object::Reference(id));
            Some((id, d))
        }
        None => None,
    };
    for group in small.chunks(PACKED) {
        let (mut list, mut data) = (String::new(), Vec::new());
        for (k, (n, b)) in group.iter().enumerate() {
            let _ = write!(list, "{n} {} ", data.len());
            data.extend_from_slice(b);
            data.push(b'\n');
            places.insert(*n, Place::In(next, k));
        }
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"ObjStm".to_vec()));
        d.set("N", group.len() as i64);
        d.set("First", list.len() as i64);
        d.set("Filter", Object::Name(b"FlateDecode".to_vec()));
        let mut all = list.into_bytes();
        all.extend(data);
        let z = miniz_oxide::deflate::compress_to_vec_zlib(&all, 6);
        places.insert(next, Place::At(out.len(), 0));
        let s = Object::Stream(lopdf::Stream::new(d, z));
        // Encrypted as a whole; what is in it is not once more (§7.5.7).
        indirect(&mut out, doc, (next, 0), &s, state)?;
        next += 1;
    }
    let at = out.len();
    if packed {
        listed(&mut out.new, trailer, places, next, at);
    } else {
        table(&mut out.new, trailer, &places, next);
    }
    out.new
        .extend_from_slice(format!("startxref\n{at}\n%%EOF\n").as_bytes());
    Ok((out.done(), encrypt))
}

/// The cross-reference table of a new file with `size` numbers, and its trailer (§7.5.4).
fn table(out: &mut Vec<u8>, mut trailer: Dictionary, places: &BTreeMap<u32, Place>, size: u32) {
    let mut list = format!("xref\n0 {size}\n");
    // Numbers not used, each naming the next.
    let free: Vec<u32> = (1..size).filter(|n| !places.contains_key(n)).collect();
    let mut left = free.iter();
    let _ = writeln!(list, "{:010} 65535 f ", left.next().unwrap_or(&0));
    for n in 1..size {
        let _ = match places.get(&n) {
            Some(Place::At(at, g)) => writeln!(list, "{at:010} {g:05} n "),
            _ => writeln!(list, "{:010} 00000 f ", left.next().unwrap_or(&0)),
        };
    }
    out.extend_from_slice(list.as_bytes());
    out.extend_from_slice(b"trailer\n");
    trailer.set("Size", i64::from(size));
    dict(out, &trailer);
    out.push(b'\n');
}

/// The cross-reference stream `own` of a new file, which starts at `at` (§7.5.8).
fn listed(
    out: &mut Vec<u8>,
    mut trailer: Dictionary,
    mut places: BTreeMap<u32, Place>,
    own: u32,
    at: usize,
) {
    places.insert(own, Place::At(at, 0));
    // Offsets of four bytes, as every reader takes them, unless the file is too large.
    let wide = if u32::try_from(at).is_ok() { 4 } else { 6 };
    let mut data = Vec::with_capacity((own as usize + 1) * (wide + 3));
    for n in 0..=own {
        let (kind, a, b) = match places.get(&n) {
            Some(Place::At(at, g)) => (1, *at as u64, *g),
            Some(Place::In(stream, k)) => (2, u64::from(*stream), *k as u16),
            None => (0, 0, if n == 0 { u16::MAX } else { 0 }),
        };
        data.push(kind);
        data.extend_from_slice(&a.to_be_bytes()[8 - wide..]);
        data.extend_from_slice(&b.to_be_bytes());
    }
    trailer.set("Type", Object::Name(b"XRef".to_vec()));
    trailer.set("Size", i64::from(own) + 1);
    trailer.set(
        "W",
        Object::Array(vec![1.into(), (wide as i64).into(), 2.into()]),
    );
    trailer.set("Filter", Object::Name(b"FlateDecode".to_vec()));
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    out.extend_from_slice(format!("{own} 0 obj\n").as_bytes());
    object(out, &Object::Stream(lopdf::Stream::new(trailer, z)));
    out.extend_from_slice(b"\nendobj\n");
}

/// Offset of the last cross-reference section (`startxref`).
fn last_startxref(bytes: &[u8]) -> Option<usize> {
    let tail = bytes.len().saturating_sub(2048);
    let p = bytes[tail..].windows(9).rposition(|w| w == b"startxref")? + tail;
    let s: String = bytes[p + 9..]
        .iter()
        .skip_while(|c| c.is_ascii_whitespace())
        .take_while(|c| c.is_ascii_digit())
        .map(|&c| char::from(c))
        .collect();
    s.parse().ok()
}

/// The highest object number of a file just written, from its cross-reference stream (0: it has
/// a table).
pub(crate) fn highest(bytes: &Bytes) -> Result<u32, String> {
    let end = bytes.get(bytes.len().saturating_sub(2048)..bytes.len())?;
    let at = last_startxref(&end).ok_or("no startxref in the written file")?;
    let head = bytes.window(at, 4096)?;
    let number = |b: &[u8]| -> Option<u32> {
        let b = b.trim_ascii_start();
        let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
        std::str::from_utf8(&b[..n]).ok()?.parse().ok()
    };
    let Some(own) = number(&head) else {
        return Ok(0);
    };
    let head = &head[..head.len().min(4096)];
    let size = head.windows(5).position(|w| w == b"/Size");
    let size = size.and_then(|p| number(&head[p + 5..])).unwrap_or(0);
    Ok(own.max(size.saturating_sub(1)))
}

/// Append an incremental update with `ids` (taken from `doc`) to `original`.
pub(crate) fn incremental(
    original: &Bytes,
    doc: &Document,
    ids: &[ObjectId],
) -> Result<Parts, String> {
    let state = doc.encryption_state.as_ref();
    if doc.is_encrypted() && state.is_none() {
        return Err("the document is protected by a password".into());
    }
    let end = original.get(original.len().saturating_sub(2048)..original.len())?;
    let prev = last_startxref(&end).ok_or("no startxref in the original file")?;
    // Offsets count from the header, which other bytes may come before (Annex H.3, note 13).
    let start = original.window(0, 1028)?;
    let head = start.windows(5).take(1024).position(|w| w == b"%PDF-");
    let head = head.unwrap_or(0);
    let mut out = Out::default();
    // A document in memory stays one piece.
    match original {
        Bytes::Memory(b) => out.new.extend_from_slice(b),
        Bytes::Pieces(_) => out.range(original, 0..original.len()),
    }
    if !end.ends_with(b"\n") {
        out.new.push(b'\n');
    }
    let mut ids: Vec<ObjectId> = ids.to_vec();
    ids.sort_unstable();
    ids.dedup();
    let mut offsets = Vec::with_capacity(ids.len());
    // Objects created and then undone no longer exist and are not written.
    ids.retain(|id| doc.objects.contains_key(id));
    for id in &ids {
        let o = doc.get_object(*id).map_err(|e| e.to_string())?;
        offsets.push((*id, out.len() - head));
        indirect(&mut out, doc, *id, o, state)?;
    }
    let size = doc.max_id.max(ids.iter().map(|i| i.0).max().unwrap_or(0)) + 1;
    let xref_stream = doc
        .trailer
        .get(b"Type")
        .and_then(Object::as_name)
        .is_ok_and(|t| t == b"XRef");
    let mut trailer = Dictionary::new();
    trailer.set("Size", i64::from(size) + i64::from(xref_stream));
    trailer.set("Prev", prev as i64);
    for k in [&b"Root"[..], b"Info", b"ID", b"Encrypt"] {
        if let Ok(v) = doc.trailer.get(k) {
            trailer.set(k.to_vec(), v.clone());
        }
    }
    // A dictionary written in the trailer itself (§7.5.5) was given a number when it was read,
    // but the file has no such object: without it the saved file could not be opened again.
    if let Ok(id) = trailer.get(b"Encrypt").and_then(Object::as_reference) {
        let header = format!("{} {} obj", id.0, id.1);
        if original.find(header.as_bytes(), 0)?.is_none() {
            if let Ok(d) = doc.get_object(id) {
                trailer.set("Encrypt", d.clone());
            }
        }
    }
    let xref_at = out.len() - head;
    if xref_stream {
        // Cross-reference stream: type 1 entries, offsets in 4 bytes, generation in 2.
        let mut entries = offsets.clone();
        let own = (size, 0_u16);
        entries.push((own, xref_at));
        let mut index = Vec::new();
        let mut data = Vec::new();
        for (id, off) in &entries {
            index.push(Object::Integer(i64::from(id.0)));
            index.push(Object::Integer(1));
            data.push(1_u8);
            data.extend_from_slice(&(*off as u32).to_be_bytes());
            data.extend_from_slice(&id.1.to_be_bytes());
        }
        trailer.set("Type", Object::Name(b"XRef".to_vec()));
        trailer.set("Index", Object::Array(index));
        trailer.set("W", Object::Array(vec![1.into(), 4.into(), 2.into()]));
        let stream = lopdf::Stream::new(trailer, data);
        out.new
            .extend_from_slice(format!("{} 0 obj\n", own.0).as_bytes());
        object(&mut out.new, &Object::Stream(stream));
        out.new.extend_from_slice(b"\nendobj\n");
    } else {
        out.new.extend_from_slice(b"xref\n");
        for (id, off) in &offsets {
            let mut line = String::new();
            let _ = write!(line, "{} 1\n{off:010} {:05} n \n", id.0, id.1);
            out.new.extend_from_slice(line.as_bytes());
        }
        out.new.extend_from_slice(b"trailer\n");
        dict(&mut out.new, &trailer);
        out.new.push(b'\n');
    }
    out.new
        .extend_from_slice(format!("startxref\n{xref_at}\n%%EOF\n").as_bytes());
    Ok(out.done())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialises_objects() {
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Annot".to_vec()));
        d.set("Contents", Object::string_literal("a (b)"));
        d.set(
            "Rect",
            vec![0.into(), 1.5.into(), Object::Real(-0.0), 3.into()],
        );
        d.set("P", Object::Reference((4, 0)));
        let mut out = Vec::new();
        object(&mut out, &Object::Dictionary(d));
        assert_eq!(
            String::from_utf8_lossy(&out),
            "<</Type /Annot/Contents (a \\(b\\))/Rect [0 1.5 0 3]/P 4 0 R>>"
        );
        assert_eq!(last_startxref(b"%PDF\nstartxref\n1234\n%%EOF"), Some(1234));
    }
}
