//! Marked content of a page with identifiers or marked as artifact (ISO 32000-1 §14.6,
//! §14.7.4, §14.8.2.2) and its rewriting when content changes hands: only the sequences that
//! lose or gain something are taken apart, every other byte of the page stays as it was.
use crate::lexer::Lexer;
use crate::objects::{obj_bytes, PageObject, Recorded};
use crate::{inherited, resolve, PdfDocument};
use lopdf::{Object, ObjectId};
use std::collections::BTreeSet;

/// A marked-content sequence: identified (`mcid`) or an artifact.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mark {
    /// Byte range of its `BDC` / `BMC` with operands.
    pub open: (usize, usize),
    /// Byte range of its `EMC`; the content's end when it is missing.
    pub close: (usize, usize),
    pub mcid: Option<i64>,
}

/// Operators a sequence must not run across: `BT ET q Q` and other marks (§14.6.1), each with
/// the mark it belongs to.
type Break = (usize, Option<usize>);

/// Marks of a page's content with the places sequences end at.
#[derive(Debug, Clone, Default)]
pub(crate) struct PageMarks20 {
    pub list: Vec<Mark>,
    breaks: Vec<Break>,
}

impl PageMarks20 {
    /// Innermost mark around the bytes `span`.
    pub(crate) fn around(&self, span: (usize, usize)) -> Option<usize> {
        self.list
            .iter()
            .rposition(|m| m.open.1 <= span.0 && span.1 <= m.close.0)
    }
}

/// Who a piece of the page belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum Owner {
    /// Structure element number `n` of the caller.
    Item(usize),
    /// Page decoration (§14.8.2.2).
    Artifact,
    /// Nobody: left without marks.
    Nobody,
}

/// A drawing operator, or one half of a text-showing one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    /// Page object index.
    pub obj: usize,
    /// Character the text run is cut before (0: whole run).
    pub cut: usize,
    /// The second half of a cut run.
    pub tail: bool,
    pub owner: Owner,
    /// It stays with the owner it has in the file.
    pub kept: bool,
}

/// A new sequence: its number, owner, the pieces in it, and the identifier they had before.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NewRun {
    pub mcid: i64,
    pub owner: Owner,
    pub pieces: Vec<usize>,
    pub was: Option<i64>,
}

/// The two halves of a text-showing operator cut before character `at` (§9.4.3: showing a
/// string in two parts moves the text position exactly as showing it whole).
fn halves(rec: &Recorded, chars: usize, at: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    if at == 0 || at >= chars {
        return None;
    }
    let list = match (rec.op.as_slice(), rec.args.first()?) {
        (b"Tj", s @ Object::String(..)) => vec![s.clone()],
        (b"TJ", Object::Array(a)) => a.clone(),
        _ => return None,
    };
    let bytes: usize = list
        .iter()
        .filter_map(|o| o.as_str().ok())
        .map(<[u8]>::len)
        .sum();
    // One or two bytes per character code; other encodings are not cut.
    let width = bytes / chars;
    if !(1..=2).contains(&width) || width * chars != bytes {
        return None;
    }
    let mut left = at * width;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for o in list {
        match o {
            Object::String(s, f) if left >= s.len() => {
                left -= s.len();
                a.push(Object::String(s, f));
            }
            Object::String(s, f) if left > 0 => {
                a.push(Object::String(s[..left].to_vec(), f));
                b.push(Object::String(s[left..].to_vec(), f));
                left = 0;
            }
            o if left > 0 => a.push(o),
            o => b.push(o),
        }
    }
    let show = |v: Vec<Object>| {
        let mut out = obj_bytes(&Object::Array(v));
        out.extend_from_slice(b" TJ");
        out
    };
    Some((show(a), show(b)))
}

/// Whether [`halves`] can cut this run.
pub(crate) fn can_cut(o: &PageObject, at: usize) -> bool {
    halves(&o.rec, o.char_boxes.len(), at).is_some()
}

fn opening(owner: Owner, mcid: i64, tag: &str) -> Vec<u8> {
    match owner {
        Owner::Artifact => b"/Artifact BMC ".to_vec(),
        _ => format!("/{tag} <</MCID {mcid}>> BDC ").into_bytes(),
    }
}

impl PdfDocument {
    /// The marks of `content` with page `index`'s resources.
    pub(crate) fn marks20(&self, index: usize, content: &[u8]) -> PageMarks20 {
        let props = self
            .pages
            .get(index)
            .and_then(|p| self.doc.get_dictionary(p.id).ok())
            .and_then(|page| inherited(&self.doc, page, b"Resources"))
            .and_then(|o| o.as_dict().ok())
            .and_then(|r| {
                resolve(&self.doc, r.get(b"Properties").ok()?)
                    .as_dict()
                    .ok()
            });
        let mcid = |o: Option<&Object>| -> Option<i64> {
            let o = match o? {
                Object::Name(n) => props?.get(n).ok()?,
                o => o,
            };
            let d = resolve(&self.doc, o).as_dict().ok()?;
            d.get(b"MCID").ok()?.as_i64().ok()
        };
        let mut out = PageMarks20::default();
        let mut open: Vec<Option<usize>> = Vec::new();
        let mut lexer = Lexer::new(content);
        while let Some(op) = lexer.next() {
            let span = lexer.span();
            match op.name.as_slice() {
                b"BT" | b"ET" | b"q" | b"Q" => out.breaks.push((span.0, None)),
                b"BDC" | b"BMC" => {
                    let id = mcid(op.args.get(1)).filter(|_| op.name == b"BDC");
                    let art = op.args.first().and_then(|o| o.as_name().ok()) == Some(b"Artifact");
                    let mine = (id.is_some() || art).then_some(out.list.len());
                    if mine.is_some() {
                        out.list.push(Mark {
                            open: span,
                            close: (content.len(), content.len()),
                            mcid: id.filter(|_| !art),
                        });
                    }
                    open.push(mine);
                    out.breaks.push((span.0, mine));
                }
                b"EMC" => {
                    let mine = open.pop().flatten();
                    if let Some(k) = mine {
                        out.list[k].close = span;
                    }
                    out.breaks.push((span.0, mine));
                }
                _ => {}
            }
        }
        out
    }

    /// Give the pieces of page `index` to their owners: rewrites the sequences concerned and
    /// returns the new ones in content order. `tags` names each item's sequences; new
    /// identifiers start at `next`.
    pub(crate) fn remark20(
        &mut self,
        index: usize,
        pieces: &[Piece],
        tags: &[String],
        mut next: i64,
    ) -> Result<Vec<NewRun>, String> {
        let (sid, content) = self.page_stream(index)?;
        let objs = self.page_objects(index)?;
        let marks = self.marks20(index, &content);
        let span = |p: &Piece| objs.get(p.obj).map(|o| o.rec.span);
        // Sequences that lose something, at any depth.
        let mut touched = BTreeSet::new();
        for p in pieces.iter().filter(|p| !p.kept) {
            let s = span(p).ok_or("the page changed")?;
            for (k, m) in marks.list.iter().enumerate() {
                if m.open.1 <= s.0 && s.1 <= m.close.0 {
                    touched.insert(k);
                }
            }
        }
        let mut order: Vec<usize> = (0..pieces.len()).collect();
        order.sort_by_key(|i| {
            let p = &pieces[*i];
            (span(p), p.tail)
        });
        let mut runs: Vec<NewRun> = Vec::new();
        let mut edits: Vec<((usize, usize), Vec<u8>)> = Vec::new();
        for k in &touched {
            edits.push((marks.list[*k].open, b" ".to_vec()));
            edits.push((marks.list[*k].close, b" ".to_vec()));
        }
        let tag = |o: Owner| match o {
            Owner::Item(k) => tags.get(k).map_or("P", String::as_str),
            _ => "P",
        };
        // The run being built: first and last byte, owner, former identifier.
        let mut cur: Option<((usize, usize), NewRun)> = None;
        let mut done: Vec<((usize, usize), NewRun)> = Vec::new();
        let mut at = 0;
        while at < order.len() {
            let i = order[at];
            at += 1;
            let p = &pieces[i];
            let s = span(p).ok_or("the page changed")?;
            let inner = marks.around(s);
            let free = inner.is_none_or(|k| touched.contains(&k));
            let was = inner.filter(|_| p.kept).and_then(|k| marks.list[k].mcid);
            if p.kept && !free {
                continue;
            }
            // A run cut in two: both halves come one after the other.
            if p.cut > 0 {
                let mate = order.get(at).map(|j| &pieces[*j]);
                let o = &objs[p.obj];
                let cut = halves(&o.rec, o.char_boxes.len(), p.cut);
                if let (Some(q), Some((a, b))) = (mate, cut) {
                    if q.obj == p.obj && q.owner != p.owner {
                        done.extend(cur.take());
                        let mut with = Vec::new();
                        for (piece, owner, text) in [(i, p.owner, a), (order[at], q.owner, b)] {
                            if owner == Owner::Nobody {
                                with.extend(text);
                                with.push(b' ');
                                continue;
                            }
                            with.extend(opening(owner, next, tag(owner)));
                            with.extend(text);
                            with.extend_from_slice(b" EMC ");
                            if owner != Owner::Artifact {
                                runs.push(NewRun {
                                    mcid: next,
                                    owner,
                                    pieces: vec![piece],
                                    was: None,
                                });
                                next += 1;
                            }
                        }
                        edits.push((s, with));
                        at += 1;
                        continue;
                    }
                }
            }
            let joins = cur.as_ref().is_some_and(|(r, n)| {
                n.owner == p.owner
                    && n.was == was
                    && !marks.breaks.iter().any(|(b, m)| {
                        r.1 <= *b && *b < s.0 && m.is_none_or(|m| !touched.contains(&m))
                    })
            });
            if p.owner == Owner::Nobody {
                done.extend(cur.take());
            } else if let (true, Some((r, n))) = (joins, cur.as_mut()) {
                r.1 = r.1.max(s.1);
                n.pieces.push(i);
            } else {
                done.extend(cur.take());
                cur = Some((
                    s,
                    NewRun {
                        mcid: 0,
                        owner: p.owner,
                        pieces: vec![i],
                        was,
                    },
                ));
            }
        }
        done.extend(cur);
        for (r, mut n) in done {
            n.mcid = next;
            edits.push(((r.0, r.0), opening(n.owner, next, tag(n.owner))));
            edits.push(((r.1, r.1), b" EMC ".to_vec()));
            if n.owner != Owner::Artifact {
                next += 1;
                runs.push(n);
            }
        }
        if edits.is_empty() {
            return Ok(runs);
        }
        // Where one run ends and the next begins at the same byte, `EMC` comes first.
        edits.sort_by_key(|((a, b), w)| (*a, *b, !w.starts_with(b" EMC")));
        let mut out = Vec::with_capacity(content.len() + 32 * edits.len());
        let mut pos = 0;
        for ((a, b), with) in edits {
            let a = a.clamp(pos, content.len());
            out.extend_from_slice(&content[pos..a]);
            out.extend_from_slice(&with);
            pos = b.clamp(a, content.len());
        }
        out.extend_from_slice(&content[pos..]);
        self.set_stream(sid, out);
        runs.sort_by_key(|r| r.mcid);
        Ok(runs)
    }

    /// Annotations of page `index` with an object of their own: subtype and box in page
    /// points.
    pub(crate) fn annot_refs20(&self, index: usize) -> Vec<(ObjectId, String, [f32; 4])> {
        let Some(info) = self.pages.get(index) else {
            return Vec::new();
        };
        let m = crate::page_matrix(info.crop, info.rotate);
        let list = self
            .doc
            .get_dictionary(info.id)
            .ok()
            .and_then(|p| resolve(&self.doc, p.get(b"Annots").ok()?).as_array().ok());
        list.into_iter()
            .flatten()
            .filter_map(|o| {
                let id = o.as_reference().ok()?;
                let d = self.doc.get_dictionary(id).ok()?;
                let kind = d.get(b"Subtype").and_then(Object::as_name).ok()?;
                let r: Vec<f32> = resolve(&self.doc, d.get(b"Rect").ok()?)
                    .as_array()
                    .ok()?
                    .iter()
                    .filter_map(|v| resolve(&self.doc, v).as_float().ok())
                    .collect();
                let &[a, b, c, e] = r.as_slice() else {
                    return None;
                };
                let (p, q) = (crate::interp::apply(m, a, b), crate::interp::apply(m, c, e));
                Some((
                    id,
                    String::from_utf8_lossy(kind).into_owned(),
                    [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)],
                ))
            })
            .collect()
    }
}
