//! Comments and bookmarks of copied content (ECMA-376 Part 1, §17.13.4 comments, §17.13.6
//! bookmarks). Both are pairs of marks around content and unique in a document, so they come
//! along as desktop word processors take them:
//!
//! - a comment with its replies only when its whole range is copied; the pasted ones are comments
//!   of their own;
//! - a bookmark only when it is copied whole, and only where its name is free: a name that is
//!   taken stays with what has it.

use crate::blocks::for_each_paragraph_mut;
use crate::fields::unescape;
use crate::{comments, seeded_id, ClipBlocks, Op, Result, Session};
use bo_model::{Block, Comment, Document, RunContent};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A bookmark mark: its id, and the name when it is a start (§17.13.6.2 bookmarkStart).
pub(crate) fn bookmark(c: &RunContent) -> Option<(&str, Option<String>)> {
    let RunContent::Markup(raw) = c else {
        return None;
    };
    let x = raw.xml.trim_start();
    let start = x.starts_with("<w:bookmarkStart");
    if !start && !x.starts_with("<w:bookmarkEnd") {
        return None;
    }
    let id = attr(x, "w:id").map_or("", |a| &x[a]);
    let name = attr(x, "w:name").map(|a| unescape(&x[a]));
    Some((id, start.then(|| name.unwrap_or_default())))
}

/// Where the value of attribute `name` is in the start tag `x`.
fn attr(x: &str, name: &str) -> Option<std::ops::Range<usize>> {
    let key = format!(" {name}=\"");
    let a = x.find(&key)? + key.len();
    Some(a..a + x[a..].find('"')?)
}

/// `c` with bookmark id `id`.
fn set_bookmark_id(c: &mut RunContent, id: i64) {
    if let RunContent::Markup(raw) = c {
        if let Some(a) = attr(&raw.xml, "w:id") {
            let x = &raw.xml;
            raw.xml = format!("{}{id}{}", &x[..a.start], &x[a.end..]).into();
        }
    }
}

/// The comment a mark belongs to.
fn comment(c: &RunContent) -> Option<i32> {
    match c {
        RunContent::CommentStart(id) | RunContent::CommentEnd(id) | RunContent::CommentRef(id) => {
            Some(*id)
        }
        _ => None,
    }
}

/// Is `c` a mark this module looks after?
pub(crate) fn is_mark(c: &RunContent) -> bool {
    comment(c).is_some() || bookmark(c).is_some()
}

/// Keep the content of `blocks` that `f` wants, also in tables and text boxes.
fn retain(blocks: &mut [Block], f: &mut dyn FnMut(&mut RunContent) -> bool) {
    for_each_paragraph_mut(blocks, &mut |p| {
        let mut gone = false;
        for r in &mut p.runs {
            let n = r.content.len();
            r.content.retain_mut(&mut *f);
            gone |= n != r.content.len();
        }
        if gone {
            p.runs.retain(|r| !r.content.is_empty());
        }
    });
}

/// No comment or bookmark marks in `blocks`.
pub(crate) fn strip(blocks: &mut [Block]) {
    retain(blocks, &mut |c| !is_mark(c));
}

/// What a comment has of its three marks.
#[derive(Default, Clone, Copy, PartialEq)]
struct Seen {
    start: u8,
    end: u8,
    mark: u8,
}

/// The bookmarks and comments whose marks are all in `blocks`, once and in order.
fn whole(blocks: &mut [Block]) -> (BTreeSet<String>, BTreeMap<i32, Seen>) {
    let mut open: BTreeMap<String, Option<bool>> = BTreeMap::new();
    let mut seen: BTreeMap<i32, Seen> = BTreeMap::new();
    retain(blocks, &mut |c| {
        if let Some((id, name)) = bookmark(c) {
            let start = name.is_some_and(|n| !n.is_empty());
            let next = match (open.get(id), start) {
                (None, true) => Some(false),
                (Some(Some(false)), false) => Some(true),
                _ => None,
            };
            open.insert(id.to_owned(), next);
        }
        if let Some(id) = comment(c) {
            let s = seen.entry(id).or_default();
            match c {
                RunContent::CommentStart(_) => s.start = s.start.saturating_add(1),
                RunContent::CommentEnd(_) if s.start == 1 => s.end = s.end.saturating_add(1),
                RunContent::CommentRef(_) => s.mark = s.mark.saturating_add(1),
                _ => s.end = 9,
            }
        }
        true
    });
    let bookmarks = (open.into_iter())
        .filter(|(_, s)| *s == Some(true))
        .map(|(id, _)| id)
        .collect();
    // A comment on a place has its reference only.
    seen.retain(|_, s| s.mark == 1 && s.start == s.end && s.end <= 1);
    (bookmarks, seen)
}

/// Name by id of the bookmarks of which `blocks` have both marks in order, as other programs can
/// take them: letters, digits and `_` (§17.13.6.2 bookmarkStart). Where the caret was is none.
pub(crate) fn bookmarks(blocks: &[Block]) -> BTreeMap<String, String> {
    fn walk(blocks: &[Block], f: &mut dyn FnMut(&RunContent)) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => p.runs.iter().flat_map(|r| &r.content).for_each(&mut *f),
                Block::Table(t) => {
                    (t.rows.iter().flat_map(|r| &r.cells)).for_each(|c| walk(&c.blocks, &mut *f));
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut open: BTreeMap<String, String> = BTreeMap::new();
    let mut out = BTreeMap::new();
    walk(blocks, &mut |c| match bookmark(c) {
        Some((id, Some(name))) => {
            let fits = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
            if fits && name != "_GoBack" {
                open.insert(id.to_owned(), name);
            }
        }
        Some((id, None)) => {
            if let Some(name) = open.remove(id) {
                out.insert(id.to_owned(), name);
            }
        }
        None => {}
    });
    out
}

/// Every bookmark name and the highest bookmark id of `doc`, in all its parts.
fn names(doc: &Document) -> (BTreeSet<String>, i64) {
    fn walk(blocks: &[Block], out: &mut (BTreeSet<String>, i64)) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => {
                    for c in p.runs.iter().flat_map(|r| &r.content) {
                        if let RunContent::Image(i) = c {
                            if let Some(t) = i.shape.as_ref().and_then(|s| s.text.as_ref()) {
                                walk(t, out);
                            }
                        }
                        if let Some((id, name)) = bookmark(c) {
                            out.0.extend(name.map(|n| n.to_lowercase()));
                            out.1 = out.1.max(id.parse().unwrap_or(0));
                        }
                    }
                }
                Block::Table(t) => {
                    for c in t.rows.iter().flat_map(|r| &r.cells) {
                        walk(&c.blocks, out);
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut out = (BTreeSet::new(), 0);
    for s in &doc.sections {
        walk(&s.blocks, &mut out);
        for h in [&s.headers, &s.footers] {
            for b in [&h.default, &h.first, &h.even].into_iter().flatten() {
                walk(b, &mut out);
            }
        }
    }
    for b in doc.footnotes.values().chain(doc.endnotes.values()) {
        walk(b, &mut out);
    }
    out
}

/// How much text the comments and bookmarks of the main text are around; a paragraph mark
/// counts as text, and of marks that are there twice the longer one counts.
#[derive(Default)]
pub(crate) struct Spans {
    comments: BTreeMap<i32, usize>,
    bookmarks: BTreeMap<String, usize>,
}

impl Spans {
    pub(crate) fn of(doc: &Document) -> Self {
        #[derive(Default)]
        struct Walk {
            at: usize,
            comments: BTreeMap<i32, usize>,
            bookmarks: BTreeMap<String, usize>,
            out: Spans,
        }
        fn walk(blocks: &[Block], w: &mut Walk) {
            for b in blocks {
                match b {
                    Block::Paragraph(p) => {
                        for c in p.runs.iter().flat_map(|r| &r.content) {
                            w.item(c);
                        }
                        w.at += 1;
                    }
                    Block::Table(t) => {
                        for c in t.rows.iter().flat_map(|r| &r.cells) {
                            walk(&c.blocks, w);
                        }
                    }
                    Block::Opaque(_) => w.at += 1,
                }
            }
        }
        impl Walk {
            fn item(&mut self, c: &RunContent) {
                match (c, bookmark(c)) {
                    (RunContent::CommentStart(id), _) => {
                        self.comments.insert(*id, self.at);
                    }
                    (RunContent::CommentEnd(id), _) => {
                        if let Some(from) = self.comments.remove(id) {
                            let n = self.out.comments.entry(*id).or_default();
                            *n = (*n).max(self.at - from);
                        }
                    }
                    (_, Some((id, Some(_)))) => {
                        self.bookmarks.insert(id.to_owned(), self.at);
                    }
                    (_, Some((id, None))) => {
                        if let Some(from) = self.bookmarks.remove(id) {
                            let n = self.out.bookmarks.entry(id.to_owned()).or_default();
                            *n = (*n).max(self.at - from);
                        }
                    }
                    _ if unseen_object(c) => self.at += 1,
                    _ => self.at += crate::para::atom_len(c),
                }
            }
        }
        let mut w = Walk::default();
        for s in &doc.sections {
            walk(&s.blocks, &mut w);
        }
        w.out
    }
}

/// Take these comments and bookmarks out of the paragraphs `ids`.
fn take_marks(
    tx: &mut crate::Tx<'_>,
    ids: std::ops::RangeInclusive<usize>,
    comments: &BTreeSet<i32>,
    bookmarks: &BTreeSet<String>,
) -> Result<()> {
    for id in ids {
        let (path, p, mut atoms) = tx.atoms(id)?;
        let n = atoms.len();
        atoms.retain(|(_, m)| match (comment(m), bookmark(m)) {
            (Some(id), _) => !comments.contains(&id),
            (_, Some((id, _))) => !bookmarks.contains(id),
            _ => true,
        });
        if atoms.len() != n {
            tx.replace_para(&path, crate::para::with_atoms(&p, atoms))?;
        }
    }
    if !comments.is_empty() {
        let old = tx.doc.comments.clone();
        let new = (old.iter())
            .filter(|c| !comments.contains(&c.id))
            .cloned()
            .collect();
        tx.push(Op::Comments { old, new })?;
    }
    Ok(())
}

/// Comments with their replies and bookmarks go when the last of the text they were around
/// (`before`) went with an accepted deletion or a rejected insertion; around part of it they stay.
pub(crate) fn drop_emptied(tx: &mut crate::Tx<'_>, before: &Spans) -> Result<()> {
    let now = Spans::of(tx.doc);
    let mut gone: BTreeSet<i32> = (before.comments.iter())
        .filter(|(id, n)| **n > 0 && now.comments.get(id).is_none_or(|n| *n == 0))
        .map(|(id, _)| *id)
        .collect();
    let bookmarks: BTreeSet<&str> = (before.bookmarks.iter())
        .filter(|(id, n)| **n > 0 && now.bookmarks.get(*id) == Some(&0))
        .map(|(id, _)| id.as_str())
        .collect();
    if gone.is_empty() && bookmarks.is_empty() {
        return Ok(());
    }
    loop {
        let paras: BTreeSet<&String> = (tx.doc.comments.iter())
            .filter(|c| gone.contains(&c.id))
            .filter_map(|c| c.para_id.as_ref())
            .collect();
        let more: Vec<i32> = (tx.doc.comments.iter())
            .filter(|c| !gone.contains(&c.id))
            .filter(|c| (c.parent_para_id.as_ref()).is_some_and(|p| paras.contains(p)))
            .map(|c| c.id)
            .collect();
        if more.is_empty() {
            break;
        }
        gone.extend(more);
    }
    for si in 0..tx.doc.sections.len() {
        let mut blocks = tx.doc.sections[si].blocks.clone();
        retain(&mut blocks, &mut |c| match (comment(c), bookmark(c)) {
            (Some(id), _) => !gone.contains(&id),
            (_, Some((id, _))) => !bookmarks.contains(id),
            _ => true,
        });
        tx.set_section_blocks(si, &blocks)?;
    }
    let old = tx.doc.comments.clone();
    let new: Vec<Comment> = (old.iter())
        .filter(|c| !gone.contains(&c.id))
        .cloned()
        .collect();
    if new.len() != old.len() {
        tx.push(Op::Comments { old, new })?;
    }
    Ok(())
}

/// Keep the comments that lead up to the first of a thread, each id once.
fn whole_threads(list: &mut Vec<Comment>) {
    let mut ids = BTreeSet::new();
    list.retain(|c| ids.insert(c.id));
    let mut keep: BTreeSet<i32> = BTreeSet::new();
    loop {
        let n = keep.len();
        let paras: BTreeSet<&String> = (list.iter())
            .filter(|c| keep.contains(&c.id))
            .filter_map(|c| c.para_id.as_ref())
            .collect();
        let more: Vec<i32> = (list.iter())
            .filter(|c| (c.parent_para_id.as_ref()).is_none_or(|p| paras.contains(p)))
            .map(|c| c.id)
            .collect();
        keep.extend(more);
        if keep.len() == n {
            break;
        }
    }
    list.retain(|c| keep.contains(&c.id));
}

impl ClipBlocks {
    /// Only whole bookmarks, and only the comments of `comments` whose marks are all here
    /// (`unmarked`: those that have none in the document either).
    fn keep_whole(&mut self, comments: &[Comment], unmarked: &dyn Fn(i32) -> bool) {
        let (bookmarks, seen) = whole(&mut self.blocks);
        self.comments = (comments.iter())
            .filter(|c| seen.contains_key(&c.id) || (c.parent_para_id.is_some() && unmarked(c.id)))
            .cloned()
            .collect();
        whole_threads(&mut self.comments);
        let ids: BTreeSet<i32> = self.comments.iter().map(|c| c.id).collect();
        retain(&mut self.blocks, &mut |c| match (comment(c), bookmark(c)) {
            (Some(id), _) => ids.contains(&id),
            (_, Some((id, _))) => bookmarks.contains(id),
            _ => true,
        });
    }
}

/// Content the model does not know, with something of its own in it (ECMA-376 Part 1, §17.3.3.19
/// object, §17.3.3.21 pict, §17.3.3.9 drawing, Part 3, §7.5 `AlternateContent`).
pub(crate) fn unseen_object(c: &RunContent) -> bool {
    let RunContent::Opaque(raw) = c else {
        return false;
    };
    let name = raw.xml.trim_start().trim_start_matches('<');
    let name = name
        .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .next();
    crate::para::atom_len(c) == 0
        && matches!(
            name,
            Some("w:object" | "w:pict" | "w:drawing" | "mc:AlternateContent")
        )
}

impl Session {
    /// The comments and bookmarks copied content `c` of this document takes along.
    pub(crate) fn copy_marks(&self, c: &mut ClipBlocks) {
        let anchors = comments::anchors(&self.doc);
        let mut starts = BTreeSet::new();
        retain(&mut c.blocks, &mut |m| {
            if let RunContent::CommentStart(id) = m {
                starts.insert(*id);
            }
            true
        });
        // The reference alone does not make a comment on a range whole.
        let on_place = |id| !matches!(anchors.get(&id), Some([Some(_), _, _]));
        let list: Vec<Comment> = (self.doc.comments.iter())
            .filter(|x| starts.contains(&x.id) || on_place(x.id))
            .cloned()
            .collect();
        c.keep_whole(&list, &|id| !anchors.contains_key(&id));
    }

    /// The comments of `c` as new comments of this document: returns all comments then, `None`
    /// when nothing is added. Its bookmarks with free names get new ids, others go.
    pub(crate) fn own_marks(&self, c: &mut ClipBlocks) -> Option<Vec<Comment>> {
        // Only the main text has comments.
        let comments = if self.main_names.is_some() {
            Vec::new()
        } else {
            std::mem::take(&mut c.comments)
        };
        c.keep_whole(&comments, &|_| true);
        let (mut taken, mut last) = names(&self.doc);
        taken.extend(self.main_names.iter().flatten().cloned());
        let mut new: HashMap<String, Option<i64>> = HashMap::new();
        retain(&mut c.blocks, &mut |m| {
            let Some((id, name)) = bookmark(m) else {
                return true;
            };
            let id = id.to_owned();
            if let Some(name) = name {
                let free = taken.insert(name.to_lowercase());
                if free {
                    last = self.next_mark_id(last);
                }
                new.insert(id.clone(), free.then_some(last));
            }
            let to = new.get(&id).copied().flatten();
            if let Some(to) = to {
                set_bookmark_id(m, to);
            }
            to.is_some()
        });
        if c.comments.is_empty() {
            return None;
        }
        let mut all = self.doc.comments.clone();
        let mut next = comments::next_id(&self.doc);
        let mut ids: HashMap<i32, i32> = HashMap::new();
        let mut para_ids: HashMap<String, String> = HashMap::new();
        for mut x in std::mem::take(&mut c.comments) {
            let id = seeded_id(next, self.id_seed);
            next = id.saturating_add(1);
            ids.insert(x.id, id);
            let para = comments::free_para_id(&all, &(id, &x.para_id, &x.author, &x.date));
            if let Some(old) = x.para_id.replace(para.clone()) {
                para_ids.insert(old, para);
            }
            x.id = id;
            x.durable_id = None;
            crate::clip::tidy_note(&mut x.blocks);
            all.push(x);
        }
        let first = self.doc.comments.len();
        for x in &mut all[first..] {
            x.parent_para_id = (x.parent_para_id.as_ref()).and_then(|p| para_ids.get(p).cloned());
        }
        retain(&mut c.blocks, &mut |m| match m {
            RunContent::CommentStart(id)
            | RunContent::CommentEnd(id)
            | RunContent::CommentRef(id) => ids.get(id).map(|n| *id = *n).is_some(),
            _ => true,
        });
        Some(all)
    }

    /// Comments and bookmarks whose whole range is selected go with the text that is deleted or
    /// typed over, not when that is tracked. Returns whether there were any.
    pub(crate) fn drop_deleted_marks(&mut self) -> Result<bool> {
        if self.keep_marks || self.selection.is_collapsed() {
            return Ok(false);
        }
        let depth = self.undo.len();
        if self.track {
            self.drop_marks_of_own_text()?;
            self.drop_unseen_objects()?;
            return Ok(self.undo.len() > depth);
        }
        let mut c = ClipBlocks {
            blocks: self.clip_content(self.selection),
            ..ClipBlocks::default()
        };
        self.copy_marks(&mut c);
        self.cut_marks(c)?;
        self.drop_unseen_objects()?;
        Ok(self.undo.len() > depth)
    }

    /// Objects that are kept as the file has them and take no place in the text go with the
    /// selection around them; one that lies just at its edge only when the edge is that of the
    /// paragraph too. In track-changes mode they are marked as deleted (§17.13.5.14 del).
    fn drop_unseen_objects(&mut self) -> Result<()> {
        let (a, b) = self.selection.ordered();
        // Whole cells have no edge inside a paragraph.
        let cells = self.selected_parts(self.selection).cells;
        let ids = self.selected_ids(self.selection);
        self.edit(|tx, sel| {
            let last = tx.paths().len().saturating_sub(1);
            let mark = tx.track.as_mut().map(crate::revisions::Tracker::mark);
            for &id in &ids {
                let (path, p, atoms) = tx.atoms(id)?;
                let len = crate::para::len(&atoms);
                let mut changed = false;
                let mut at = 0;
                let mut kept = Vec::with_capacity(atoms.len());
                for mut atom in atoms {
                    let after = cells || id != a.para || a.offset == 0 || at > a.offset;
                    let before = cells
                        || id != b.para
                        || at < b.offset
                        || (b.offset == len && (len > 0 || id == last));
                    at += crate::para::atom_len(&atom.1);
                    if after && before && unseen_object(&atom.1) {
                        let own = tx.track.as_ref().is_some_and(|t| t.owns(&atom.0));
                        if atom.0.del.is_some() && mark.is_some() {
                            kept.push(atom);
                            continue;
                        }
                        changed = true;
                        if own || mark.is_none() {
                            continue;
                        }
                        atom.0.del.clone_from(&mark);
                    }
                    kept.push(atom);
                }
                if changed {
                    tx.replace_para(&path, crate::para::with_atoms(&p, kept))?;
                }
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// The comments and bookmarks of `c`, which is cut from here, go with it.
    pub(crate) fn cut_marks(&mut self, mut c: ClipBlocks) -> Result<()> {
        let mut bookmarks = BTreeSet::new();
        retain(&mut c.blocks, &mut |m| {
            bookmarks.extend(bookmark(m).map(|b| b.0.to_owned()));
            true
        });
        let comments: BTreeSet<i32> = c.comments.iter().map(|c| c.id).collect();
        if bookmarks.is_empty() && comments.is_empty() {
            return Ok(());
        }
        self.edit(|tx, sel| {
            let (a, b) = sel.ordered();
            take_marks(tx, a.para..=b.para, &comments, &bookmarks)?;
            Ok(sel)
        })?;
        Ok(())
    }

    /// In track-changes mode text the author inserted is really removed (§17.13.5.18 ins); the
    /// comments and bookmarks around nothing else go with it.
    fn drop_marks_of_own_text(&mut self) -> Result<()> {
        let (a, b) = self.selection.ordered();
        self.edit(|tx, sel| {
            // Per mark that starts in the selection: the text up to here, and all of it own.
            let mut open: BTreeMap<String, (usize, bool)> = BTreeMap::new();
            let mut comments = BTreeSet::new();
            let mut bookmarks = BTreeSet::new();
            for id in a.para..=b.para {
                let (_, _, atoms) = tx.atoms(id)?;
                let mut at = 0;
                for (p, c) in &atoms {
                    let from = at;
                    at += crate::para::atom_len(c);
                    if (id == a.para && from < a.offset) || (id == b.para && at > b.offset) {
                        continue;
                    }
                    let own = tx.track.as_ref().is_some_and(|t| t.owns(p));
                    for (n, all) in open.values_mut().filter(|_| at > from) {
                        *n += at - from;
                        *all &= own;
                    }
                    let whole = |x: Option<(usize, bool)>| x.is_some_and(|(n, own)| n > 0 && own);
                    match (c, bookmark(c)) {
                        (RunContent::CommentStart(id), _) => {
                            open.insert(format!("c{id}"), (0, true));
                        }
                        (RunContent::CommentEnd(id), _)
                            if whole(open.remove(&format!("c{id}"))) =>
                        {
                            comments.insert(*id);
                        }
                        (_, Some((id, Some(_)))) => {
                            open.insert(format!("b{id}"), (0, true));
                        }
                        (_, Some((id, None))) if whole(open.remove(&format!("b{id}"))) => {
                            bookmarks.insert(id.to_owned());
                        }
                        _ => {}
                    }
                }
                // The paragraph mark is not looked at: what goes on after it stays.
                open.clear();
            }
            if !comments.is_empty() || !bookmarks.is_empty() {
                take_marks(tx, a.para..=b.para, &comments, &bookmarks)?;
            }
            Ok(sel)
        })?;
        Ok(())
    }

    /// A bookmark id after `last`, another one than somebody else takes at the same time.
    fn next_mark_id(&self, last: i64) -> i64 {
        i32::try_from(last + 1).map_or(1, |n| i64::from(seeded_id(n, self.id_seed)))
    }

    /// The bookmark names of the document, for the session of one of its stories.
    pub(crate) fn bookmark_names(&self) -> BTreeSet<String> {
        names(&self.doc).0
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "marks_tests.rs"]
mod tests;
