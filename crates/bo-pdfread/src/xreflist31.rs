//! Completing the cross-reference stream (ISO 32000-1 §7.5.8) of a file written with object
//! streams: the writer leaves the object streams themselves and the cross-reference stream out
//! of the list, so other programs find nothing that is kept in them.
use std::collections::BTreeMap;

/// Bytes of an entry: `/W [1 4 2]`, as the writer has it.
const ENTRY: usize = 7;
/// Most bytes looked through for the end of a stream dictionary's start.
const HEAD: usize = 400;

fn find(b: &[u8], what: &[u8]) -> Option<usize> {
    b.windows(what.len()).position(|w| w == what)
}

/// The number `s` starts with, after white space.
fn number(s: &[u8]) -> Option<usize> {
    let s = s.trim_ascii_start();
    let n = s.iter().take_while(|c| c.is_ascii_digit()).count();
    std::str::from_utf8(&s[..n]).ok()?.parse().ok()
}

fn entry(offset: usize) -> Option<[u8; ENTRY]> {
    let [a, b, c, d] = u32::try_from(offset).ok()?.to_be_bytes();
    Some([1, a, b, c, d, 0, 0])
}

/// Where the object stream `id` starts, looking from `from` on.
fn object_stream(file: &[u8], id: usize, from: usize) -> Option<usize> {
    let head = format!("\n{id} 0 obj");
    let mut at = from;
    loop {
        at += find(file.get(at..)?, head.as_bytes())?;
        let rest = &file[at + 1..(at + HEAD).min(file.len())];
        let dict = &rest[..find(rest, b"stream").unwrap_or(rest.len())];
        if find(dict, b"/ObjStm").is_some() {
            return Some(at + 1);
        }
        at += head.len();
    }
}

/// `file` with every object from number `first` on listed.
///
/// # Errors
/// The file is not as the writer makes it: better no file than one with lost objects.
pub(crate) fn complete(mut file: Vec<u8>, first: u32) -> Result<Vec<u8>, String> {
    completed(&file, first as usize)
        .map(|(at, tail)| {
            file.truncate(at);
            file.extend(tail);
            file
        })
        .ok_or_else(|| "the list of objects cannot be written".into())
}

/// Where the cross-reference stream starts, and what comes from there on.
fn completed(file: &[u8], first: usize) -> Option<(usize, Vec<u8>)> {
    let tail = &file[file.len().saturating_sub(64)..];
    let at = number(&tail[find(tail, b"startxref")? + 9..])?;
    let xref = file.get(at..)?;
    let own = number(xref)?;
    let open = find(xref, b"/Index")?;
    let data = open + find(&xref[open..], b"stream")?;
    let head = &xref[..data];
    find(head, b"/W[1 4 2]")?;
    let value = |k: &[u8]| Some(find(head, k)? + k.len());
    let (from, length) = (value(b"/Index[")?, value(b"/Length")?);
    let to = from + find(&head[from..], b"]")?;
    let index: Vec<usize> = std::str::from_utf8(&head[from..to])
        .ok()?
        .split_whitespace()
        .map(|n| n.parse().ok())
        .collect::<Option<_>>()?;
    let bytes = &xref[data + b"stream".len()..];
    let bytes = bytes
        .strip_prefix(b"\r\n")
        .or_else(|| bytes.strip_prefix(b"\n"))?;
    let bytes = bytes.get(..number(&head[length..])?)?;
    let ids = index.chunks_exact(2).flat_map(|c| c[0]..c[0] + c[1]);
    let mut list: BTreeMap<usize, [u8; ENTRY]> = ids
        .zip(bytes.chunks_exact(ENTRY))
        .filter_map(|(id, e)| Some((id, e.try_into().ok()?)))
        .collect();
    let mut near = 0;
    for id in first..own {
        near = object_stream(file, id, near)?;
        list.insert(id, entry(near)?);
    }
    list.insert(own, entry(at)?);
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for id in list.keys() {
        match ranges.last_mut() {
            Some((a, n)) if *a + *n == *id => *n += 1,
            _ => ranges.push((*id, 1)),
        }
    }
    let ranges: Vec<String> = ranges.iter().map(|(a, n)| format!("{a} {n}")).collect();
    let mut out = Vec::with_capacity(data + list.len() * ENTRY + 64);
    out.extend_from_slice(&head[..from]);
    out.extend_from_slice(ranges.join(" ").as_bytes());
    // After `/Index` the writer has only `/Length`.
    out.extend(format!("]/Length {}>>stream\n", list.len() * ENTRY).bytes());
    out.extend(list.values().flatten());
    out.extend(format!("\nendstream\nendobj\n\nstartxref\n{at}\n%%EOF").bytes());
    Some((at, out))
}
