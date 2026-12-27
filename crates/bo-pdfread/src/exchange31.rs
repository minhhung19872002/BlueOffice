//! Replies and review states in the comment exchange (a child of `exchange`). The replies of a
//! comment name it by its `/NM`: `/IRT` as a text string in FDF (ISO 32000-2 §12.7.8.3.2
//! Table 251), `inreplyto` and `replyType` in XFDF with `state` and `statemodel`
//! (ISO 19444-1 §6.5.5 and §6.5.6). Import joins them again, also to a comment the document
//! already had. A comment leaves with its replies.
use super::{attributes, subtype_of, text_obj, text_string, xml_escape, Document};
use crate::{resolve, Annot, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

// The comments of a shared review (round 38).
#[path = "review38.rs"]
pub(crate) mod review38;

/// How a comment hangs on another one.
#[derive(Debug, Clone, Default, PartialEq)]
struct Tie {
    /// The comment's own name.
    name: String,
    /// Name of the comment it replies to.
    to: String,
    /// It is grouped with that one instead of a reply.
    group: bool,
    state: String,
    model: String,
}

fn text(doc: &Document, d: &Dictionary, key: &[u8]) -> String {
    match d.get(key).map(|o| resolve(doc, o)) {
        Ok(Object::String(s, _)) => text_string(s),
        Ok(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
        _ => String::new(),
    }
}

impl Annot {
    /// Both are the same comment of the document, whatever changed in it.
    #[must_use]
    pub fn same_comment(&self, o: &Annot) -> bool {
        match (self.id, o.id) {
            (Some(a), Some(b)) => a == b,
            _ => self == o,
        }
    }

    /// Number and generation of the comment's object; none before it is written.
    #[must_use]
    pub fn object_number(&self) -> Option<(u32, u16)> {
        self.id
    }
}

impl PdfDocument {
    /// The exchanged comments in their order: object, name (one is made for a comment without
    /// one), what they hang on.
    fn ties31(&self) -> Vec<(Option<ObjectId>, Tie)> {
        let all: Vec<(Option<ObjectId>, Dictionary)> = (0..self.pages.len())
            .flat_map(|p| self.exchanged(p))
            .collect();
        let name = |id: Option<ObjectId>, d: &Dictionary| match (text(&self.doc, d, b"NM"), id) {
            (n, Some((i, g))) if n.is_empty() => format!("bo-{i}-{g}"),
            (n, _) => n,
        };
        let names: HashMap<ObjectId, String> = all
            .iter()
            .filter_map(|(id, d)| Some(((*id)?, name(*id, d))))
            .collect();
        all.iter()
            .map(|(id, d)| {
                let to = d
                    .get(b"IRT")
                    .and_then(Object::as_reference)
                    .ok()
                    .and_then(|r| names.get(&r).cloned())
                    .unwrap_or_default();
                let tie = Tie {
                    name: name(*id, d),
                    group: !to.is_empty() && text(&self.doc, d, b"RT") == "Group",
                    to,
                    state: text(&self.doc, d, b"State"),
                    model: text(&self.doc, d, b"StateModel"),
                };
                (*id, tie)
            })
            .collect()
    }

    /// The comments as XFDF with their replies and review states.
    #[must_use]
    pub fn export_xfdf_threads(&self, file: &str) -> String {
        let plain = self.export_xfdf(file);
        let mut ties = self.ties31().into_iter();
        let mut out = String::with_capacity(plain.len() + 256);
        for line in plain.split_inclusive('\n') {
            // Every comment starts a line of its own; its text is escaped.
            let element = line
                .strip_prefix('<')
                .and_then(|l| l.split_once(" page=\""))
                .filter(|(e, _)| subtype_of(e).is_some());
            let Some((element, rest)) = element else {
                out.push_str(line);
                continue;
            };
            let (_, tie) = ties.next().unwrap_or_default();
            let _ = write!(out, "<{element}");
            let mut put = |k: &str, v: &str| {
                if !v.is_empty() {
                    let _ = write!(out, " {k}=\"{}\"", xml_escape(v));
                }
            };
            if !attributes(rest.trim_end().trim_end_matches('>')).contains_key("name") {
                put("name", &tie.name);
            }
            put("inreplyto", &tie.to);
            if tie.group {
                put("replyType", "group");
            }
            put("state", &tie.state);
            put("statemodel", &tie.model);
            let _ = write!(out, " page=\"{rest}");
        }
        out
    }

    /// The comments as FDF with their replies and review states; `only` (with everything that
    /// replies to them) or every one.
    ///
    /// # Errors
    /// The file cannot be written.
    pub fn export_fdf_threads(
        &self,
        file: &str,
        only: Option<&[Annot]>,
    ) -> Result<Vec<u8>, String> {
        let ties = self.ties31();
        let chosen: Option<HashSet<ObjectId>> = only.map(|l| {
            let mut ids: HashSet<ObjectId> = l.iter().filter_map(|a| a.id).collect();
            let mut names: HashSet<&str> = HashSet::new();
            loop {
                let before = ids.len();
                for (id, t) in &ties {
                    let Some(id) = id else { continue };
                    if names.contains(t.to.as_str()) {
                        ids.insert(*id);
                    }
                    if ids.contains(id) {
                        names.insert(&t.name);
                    }
                }
                if ids.len() == before {
                    break ids;
                }
            }
        });
        let list: Option<Vec<Annot>> = chosen.as_ref().map(|ids| {
            self.annotations()
                .into_iter()
                .filter(|a| a.id.is_some_and(|i| ids.contains(&i)))
                .collect()
        });
        let mut bytes = self.export_fdf_of(file, list.as_deref())?;
        // The file's annotations come in the order of the ties that were taken.
        let kept = |id: &Option<ObjectId>| match &chosen {
            Some(ids) => id.is_some_and(|i| ids.contains(&i)),
            None => true,
        };
        let taken: Vec<&Tie> = ties
            .iter()
            .filter(|(id, _)| kept(id))
            .map(|t| &t.1)
            .collect();
        if taken.iter().all(|t| t.to.is_empty()) {
            return Ok(bytes);
        }
        bytes[1..4].copy_from_slice(b"PDF");
        let mut out = lopdf::Document::load_mem(&bytes).map_err(|e| e.to_string())?;
        let refs: Vec<ObjectId> = out
            .catalog()
            .and_then(|c| c.get(b"FDF"))
            .and_then(Object::as_dict)
            .and_then(|f| f.get(b"Annots"))
            .and_then(Object::as_array)
            .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
            .map_err(|e| e.to_string())?;
        if refs.len() != taken.len() {
            return Err("comments changed while they were written".into());
        }
        for (id, t) in refs.into_iter().zip(taken) {
            let d = out.get_dictionary_mut(id).map_err(|e| e.to_string())?;
            d.set("NM", text_obj(&t.name));
            if !t.to.is_empty() {
                d.set("IRT", text_obj(&t.to));
            }
        }
        let mut bytes = Vec::new();
        out.save_to(&mut bytes).map_err(|e| e.to_string())?;
        bytes[1..4].copy_from_slice(b"FDF");
        Ok(bytes)
    }

    /// Import comments of an FDF or XFDF file with their replies and review states, as one undo
    /// step. Returns how many were added.
    ///
    /// # Errors
    /// It is not such a file.
    pub fn import_comment_threads(&mut self, bytes: &[u8]) -> Result<usize, String> {
        let ties = ties_of(bytes);
        let old: HashSet<ObjectId> = self.annotations().iter().filter_map(|a| a.id).collect();
        self.begin_group("import comments");
        let r = self.import_comments(bytes);
        if r.is_ok() {
            self.tie31(&ties, &old);
        }
        self.end_group();
        r
    }

    fn tie31(&mut self, ties: &[Tie], old: &HashSet<ObjectId>) {
        let mut by_name: HashMap<String, ObjectId> = HashMap::new();
        for p in 0..self.pages.len() {
            for (id, d) in self.exchanged(p) {
                let n = text(&self.doc, &d, b"NM");
                if let Some(id) = id.filter(|_| !n.is_empty()) {
                    by_name.entry(n).or_insert(id);
                }
            }
        }
        for t in ties.iter().filter(|t| !t.to.is_empty()) {
            let (Some(&id), Some(&to)) = (by_name.get(&t.name), by_name.get(&t.to)) else {
                continue;
            };
            // Comments the document had already keep what they hang on.
            if id == to || old.contains(&id) {
                continue;
            }
            self.touch(id);
            let Ok(d) = self.doc.get_dictionary_mut(id) else {
                continue;
            };
            d.set("IRT", Object::Reference(to));
            let rt: &[u8] = if t.group { b"Group" } else { b"R" };
            d.set("RT", Object::Name(rt.to_vec()));
            if !t.group {
                // A reply shows in the comment list, not on the page.
                d.remove(b"AP");
            }
            if !t.state.is_empty() {
                d.set("State", text_obj(&t.state));
                if !t.model.is_empty() {
                    d.set("StateModel", text_obj(&t.model));
                }
                d.set("F", Object::Integer(2 | 32));
            }
        }
    }

    /// Delete a comment with its replies and review states, as one undo step.
    ///
    /// # Errors
    /// The comment cannot be changed.
    pub fn delete_comment_thread(&mut self, a: &Annot) -> Result<(), String> {
        let id = a.id.ok_or("the comment cannot be changed")?;
        let all = self.annotations();
        let parent = |x: &Annot| -> Option<ObjectId> {
            let d = self.doc.get_dictionary(x.id?).ok()?;
            d.get(b"IRT").ok()?.as_reference().ok()
        };
        let parents: Vec<Option<ObjectId>> = all.iter().map(parent).collect();
        let mut gone: HashSet<ObjectId> = HashSet::from([id]);
        loop {
            let before = gone.len();
            for (x, p) in all.iter().zip(&parents) {
                if let (Some(x), Some(p)) = (x.id, p) {
                    if gone.contains(p) {
                        gone.insert(x);
                    }
                }
            }
            if gone.len() == before {
                break;
            }
        }
        self.begin_group("delete comment");
        let r = all
            .iter()
            .filter(|x| x.id != Some(id) && x.id.is_some_and(|i| gone.contains(&i)))
            .try_for_each(|x| self.delete_annotation(x))
            .and_then(|()| self.delete_annotation(a));
        self.end_group();
        r
    }
}

/// What the comments of an FDF or XFDF file hang on.
fn ties_of(bytes: &[u8]) -> Vec<Tie> {
    if bytes.starts_with(b"%FDF-") || bytes.starts_with(b"%PDF-") {
        let mut b = bytes.to_vec();
        b[1..4].copy_from_slice(b"PDF");
        let Ok(src) = lopdf::Document::load_mem(&b).map(Document::from) else {
            return Vec::new();
        };
        let list = src
            .trailer
            .get(b"Root")
            .ok()
            .and_then(|o| resolve(&src, o).as_dict().ok())
            .and_then(|r| resolve(&src, r.get(b"FDF").ok()?).as_dict().ok())
            .and_then(|f| resolve(&src, f.get(b"Annots").ok()?).as_array().ok());
        return list
            .into_iter()
            .flatten()
            .filter_map(|o| resolve(&src, o).as_dict().ok())
            .map(|d| Tie {
                name: text(&src, d, b"NM"),
                // Some programs write a reference instead of the name.
                to: d
                    .get(b"IRT")
                    .and_then(Object::as_reference)
                    .and_then(|r| src.get_dictionary(r))
                    .map_or_else(|_| text(&src, d, b"IRT"), |p| text(&src, p, b"NM")),
                group: text(&src, d, b"RT") == "Group",
                state: text(&src, d, b"State"),
                model: text(&src, d, b"StateModel"),
            })
            .collect();
    }
    let all = String::from_utf8_lossy(bytes);
    all.split('<')
        .filter_map(|s| {
            let tag = s.split('>').next()?;
            let (element, rest) = tag.split_once(char::is_whitespace)?;
            subtype_of(element)?;
            let a = attributes(rest.trim_end_matches('/'));
            let get = |k: &str| a.get(k).cloned().unwrap_or_default();
            Some(Tie {
                name: get("name"),
                to: get("inreplyto"),
                group: get("replyType") == "group",
                state: get("state"),
                model: get("statemodel"),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::tests::build_pdf;
    use crate::{standard_fonts, AnnotKind, NewAnnot, PdfDocument};

    fn blank() -> PdfDocument {
        let objs = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >>",
        ];
        PdfDocument::open(build_pdf(&objs), standard_fonts()).expect("opens")
    }

    fn note(d: &mut PdfDocument, y: f32, text: &str) {
        d.add_annotation(&NewAnnot {
            kind: AnnotKind::Note,
            page: 0,
            rects: vec![[20.0, y, 40.0, y + 20.0]],
            color: [255, 220, 0],
            author: "An".into(),
            contents: text.into(),
        })
        .expect("adds");
    }

    /// Two notes; the first has a reply and is accepted.
    fn talked() -> PdfDocument {
        let mut d = blank();
        note(&mut d, 20.0, "h\u{1ecf}i <gi\u{00e1}>");
        note(&mut d, 80.0, "other");
        let a = d.comment_threads()[0].comment.clone();
        d.reply_to_annotation(&a, "B\u{00ec}nh", "tr\u{1ea3} l\u{1edd}i")
            .expect("reply");
        d.set_comment_state(&a, "Review", "Accepted", "B\u{00ec}nh")
            .expect("state");
        d
    }

    fn check(d: &PdfDocument) {
        let t = d.comment_threads();
        assert_eq!(t.len(), 2, "{t:?}");
        assert_eq!(t[0].comment.contents, "h\u{1ecf}i <gi\u{00e1}>");
        let said: Vec<&str> = t[0]
            .replies
            .iter()
            .filter(|r| !d.is_state_reply(r))
            .map(|r| r.contents.as_str())
            .collect();
        assert_eq!(said, ["tr\u{1ea3} l\u{1edd}i"]);
        let s = d.comment_state(&t[0].comment);
        assert_eq!(s.review.as_deref(), Some("Accepted"));
        assert_eq!(t[1].replies.len(), 0);
    }

    #[test]
    fn threads_and_states_come_back_from_fdf_and_xfdf() {
        let d = talked();
        let fdf = d.export_fdf_threads("a.pdf", None).expect("fdf");
        let xfdf = d.export_xfdf_threads("a.pdf");
        for file in [fdf.as_slice(), xfdf.as_bytes()] {
            let mut to = blank();
            assert_eq!(to.import_comment_threads(file), Ok(4));
            check(&to);
            // The same file again adds nothing.
            assert_eq!(to.import_comment_threads(file), Ok(0));
            let again = PdfDocument::open(to.save().expect("saves"), standard_fonts());
            check(&again.expect("opens"));
            // One step.
            assert!(to.undo());
            assert_eq!(to.comment_threads().len(), 0);
        }
    }

    /// Comments made elsewhere and long ago: neither their names nor their dates are what this
    /// document would give them now.
    #[test]
    fn imported_comments_keep_their_names_dates_and_threads() {
        let d = talked();
        let fdf = d.export_fdf_threads("a.pdf", None).expect("fdf");
        let xfdf = d.export_xfdf_threads("a.pdf");
        for file in [fdf.as_slice(), xfdf.as_bytes()] {
            let mut old = file.to_vec();
            for i in 0..old.len() - 4 {
                match &old[i..i + 4] {
                    b"D:20" => old[i..i + 4].copy_from_slice(b"D:19"),
                    b"(bo-" | b"\"bo-" => old[i + 1..i + 3].copy_from_slice(b"xx"),
                    _ => {}
                }
            }
            let mut to = blank();
            assert_eq!(to.import_comment_threads(&old), Ok(4));
            check(&to);
            for i in to.items() {
                assert!(i.name.starts_with("xx-"), "{}", i.name);
                assert!(i.date.starts_with("D:19"), "{}", i.date);
            }
            assert_eq!(to.import_comment_threads(&old), Ok(0));
            assert!(to.undo() && to.redo());
            check(&to);
        }
    }

    #[test]
    fn a_reply_joins_the_comment_the_document_already_has() {
        let mut mine = blank();
        note(&mut mine, 20.0, "mine");
        let sent = mine.export_xfdf_threads("a.pdf");
        let mut theirs = blank();
        theirs
            .import_comment_threads(sent.as_bytes())
            .expect("imports");
        let a = theirs.comment_threads()[0].comment.clone();
        theirs.reply_to_annotation(&a, "B", "back").expect("reply");
        let back = theirs.export_fdf_threads("a.pdf", None).expect("fdf");
        assert_eq!(mine.import_comment_threads(&back), Ok(1));
        let t = mine.comment_threads();
        assert_eq!((t.len(), t[0].replies.len()), (1, 1));
    }

    #[test]
    fn an_imported_comment_keeps_its_name_and_date() {
        let mut mine = blank();
        note(&mut mine, 20.0, "mine");
        let sent = mine.export_xfdf_threads("a.pdf");
        let name = mine.ties31()[0].1.name.clone();
        // Written long ago by someone else.
        let day = name.rsplit_once("D:").expect("date").1.to_owned();
        let sent = sent.replace(&day, "20200102030405Z");
        let mut theirs = blank();
        assert_eq!(theirs.import_comment_threads(sent.as_bytes()), Ok(1));
        let got = theirs.ties31()[0].1.name.clone();
        assert_eq!(got, name.replace(&day, "20200102030405Z"));
        let a = theirs.comment_threads()[0].comment.clone();
        assert!(a.modified.contains("20200102"), "{}", a.modified);
    }

    #[test]
    fn one_comment_leaves_and_goes_with_its_replies() {
        let mut d = talked();
        let a = d.comment_threads()[0].comment.clone();
        let one = d.export_fdf_threads("a.pdf", Some(std::slice::from_ref(&a)));
        assert_eq!(blank().import_comment_threads(&one.expect("fdf")), Ok(3));
        d.delete_comment_thread(&a).expect("deletes");
        assert_eq!(d.annotations().len(), 1);
        assert!(d.undo());
        check(&d);
    }
}
