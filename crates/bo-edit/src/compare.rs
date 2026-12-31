//! Compare two documents (prompt §7.1 "So sánh"): the revised document with its differences from
//! the original as tracked changes (ECMA-376 Part 1, §17.13.5) — inserted and deleted paragraphs
//! (runs in §17.13.5.18 ins / §17.13.5.14 del, the paragraph mark in §17.13.5.16 / §17.13.5.15),
//! words changed inside a paragraph, formatting changes (§17.13.5.31 rPrChange, §17.13.5.29
//! pPrChange) and tables (cell by cell when the grid is the same, else rows deleted and inserted,
//! §17.13.5.19 trPr ins / §17.13.5.14 del).
//!
//! Accepting every revision of the result gives the revised document, rejecting them the original.

use crate::moves::{range_end, range_start};
use bo_model::{
    Block, Comment, Document, ParaPropsChange, Paragraph, RevMark, RevisionInfo, Row, Run,
    RunContent, RunProps, RunPropsChange, Table,
};
use std::collections::{BTreeMap, BTreeSet};

/// Differences a comparison leaves alone: the result has what the revised document has there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ignored {
    /// Character and paragraph formatting.
    Formatting,
    /// Capital and small letters.
    Case,
    /// Spaces and tabs.
    WhiteSpace,
    /// Tables, with the text in them.
    Tables,
    /// Paragraphs that stand elsewhere: they are deleted and inserted.
    Moves,
    /// Comments: those only the original has stay out.
    Comments,
    /// Headers and footers.
    Headers,
    /// Text of footnotes and endnotes.
    Notes,
    /// Text in shapes.
    TextBoxes,
    /// Codes and results of fields.
    Fields,
}

/// Settings of a comparison; the default finds every difference, word by word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompareOptions {
    /// What is not compared.
    pub ignore: Vec<Ignored>,
    /// Marks the changed characters of a word instead of the whole word.
    pub characters: bool,
}

impl CompareOptions {
    fn skips(&self, what: Ignored) -> bool {
        self.ignore.contains(&what)
    }

    /// `text` as it is compared.
    fn key(&self, text: String) -> String {
        let text = if self.skips(Ignored::Case) {
            text.to_lowercase()
        } else {
            text
        };
        if self.skips(Ignored::WhiteSpace) {
            text.split_whitespace().collect::<Vec<_>>().join(" ")
        } else {
            text
        }
    }

    /// The tokens of `a` as they are compared.
    fn tokens(&self, a: &[Atom]) -> Vec<(usize, usize, String)> {
        let mut out = Vec::new();
        for (i, j, k) in tokens(a) {
            if !matches!(a[i].item, RunContent::Text(_)) {
                // A field is one thing, whatever its result.
                let field = j > i + 1 || matches!(a[i].item, RunContent::Field { .. });
                let k = if field && self.skips(Ignored::Fields) {
                    "\u{1}field".to_owned()
                } else {
                    k
                };
                out.push((i, j, k));
            } else if self.characters {
                out.extend((i..j).map(|i| (i, i + 1, self.key(token_key(&a[i])))));
            } else {
                out.push((i, j, self.key(k)));
            }
        }
        out
    }

    /// `b` as it is compared.
    fn block(&self, b: &Block) -> String {
        match b {
            Block::Paragraph(p) => {
                let (a, _) = seen(p);
                let words: String = self.tokens(&a).into_iter().map(|(_, _, k)| k).collect();
                format!("p\u{1}{}", self.key(words))
            }
            Block::Table(t) => {
                let mut s = String::from("t");
                for r in &t.rows {
                    for c in &r.cells {
                        s.push('\u{1}');
                        s.extend(c.blocks.iter().map(|b| self.block(b)));
                    }
                    s.push('\u{2}');
                }
                s
            }
            Block::Opaque(r) => format!("o\u{1}{}", bare(&r.xml)),
        }
    }
}

/// A note of the text: an endnote, and its id.
type NoteId = (bool, i32);

/// Revision ids and attribution of the comparison.
struct Rev {
    info: RevisionInfo,
    options: CompareOptions,
    /// Notes in both documents (id in the original and in the revised one), notes only one has.
    kept_notes: Vec<(NoteId, i32)>,
    lost_notes: Vec<NoteId>,
    new_notes: Vec<NoteId>,
    /// Comments only the original has, with their ids in the result, and those it got.
    lost_comments: BTreeMap<i32, i32>,
    put_comments: BTreeSet<i32>,
}

impl Rev {
    fn new(info: RevisionInfo, options: CompareOptions) -> Self {
        Rev {
            info,
            options,
            kept_notes: Vec::new(),
            lost_notes: Vec::new(),
            new_notes: Vec::new(),
            lost_comments: BTreeMap::new(),
            put_comments: BTreeSet::new(),
        }
    }

    /// Of the silent marks of an old paragraph those of comments the revised document lacks.
    fn comment_marks(&mut self, rest: Vec<(usize, Atom)>) -> Vec<(usize, Atom)> {
        let mut out = Vec::new();
        for (at, mut a) in rest {
            if let RunContent::CommentStart(id)
            | RunContent::CommentEnd(id)
            | RunContent::CommentRef(id) = &mut a.item
            {
                if let Some(new) = self.lost_comments.get(id) {
                    self.put_comments.insert(*id);
                    *id = *new;
                    out.push((at, a));
                }
            }
        }
        out
    }

    fn next(&mut self) -> RevisionInfo {
        self.info.id += 1;
        self.info.clone()
    }

    fn mark(&mut self) -> RevMark {
        RevMark {
            info: self.next(),
            moved: false,
        }
    }
}

/// Longest common subsequence of `a` and `b` by `eq`: matched index pairs in order.
fn lcs<T>(a: &[T], b: &[T], eq: impl Fn(&T, &T) -> bool) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    // Common prefix and suffix first (documents differ in places).
    let mut pre = 0;
    while pre < n && pre < m && eq(&a[pre], &b[pre]) {
        pre += 1;
    }
    let mut suf = 0;
    while suf < n - pre && suf < m - pre && eq(&a[n - 1 - suf], &b[m - 1 - suf]) {
        suf += 1;
    }
    let (ai, bi) = (&a[pre..n - suf], &b[pre..m - suf]);
    let (p, q) = (ai.len(), bi.len());
    let mut out: Vec<(usize, usize)> = (0..pre).map(|i| (i, i)).collect();
    if p > 0 && q > 0 && p.saturating_mul(q) <= 4_000_000 {
        let mut t = vec![0u32; (p + 1) * (q + 1)];
        for i in (0..p).rev() {
            for j in (0..q).rev() {
                t[i * (q + 1) + j] = if eq(&ai[i], &bi[j]) {
                    t[(i + 1) * (q + 1) + j + 1] + 1
                } else {
                    t[(i + 1) * (q + 1) + j].max(t[i * (q + 1) + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < p && j < q {
            if eq(&ai[i], &bi[j]) {
                out.push((pre + i, pre + j));
                i += 1;
                j += 1;
            } else if t[(i + 1) * (q + 1) + j] >= t[i * (q + 1) + j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    out.extend((0..suf).map(|k| (n - suf + k, m - suf + k)));
    out
}

/// One unit of a paragraph's content: a character of text or another content item, with its run
/// properties.
#[derive(Clone)]
struct Atom {
    item: RunContent,
    props: RunProps,
}

fn atoms(p: &Paragraph) -> Vec<Atom> {
    let mut out = Vec::new();
    for r in &p.runs {
        for c in &r.content {
            match c {
                RunContent::Text(t) => out.extend(t.chars().map(|ch| Atom {
                    item: RunContent::Text(ch.to_string()),
                    props: r.props.clone(),
                })),
                other => out.push(Atom {
                    item: other.clone(),
                    props: r.props.clone(),
                }),
            }
        }
    }
    out
}

/// Markup without the declarations of its prefixes, which depend on where it comes from.
fn bare(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(i) = rest.find(" xmlns") {
        let (head, tail) = rest.split_at(i);
        out.push_str(head);
        let end = tail
            .find(['"', '\''])
            .and_then(|q| Some(q + 2 + tail.get(q + 1..)?.find(tail.get(q..=q)?)?));
        let Some(end) = end else {
            rest = tail;
            break;
        };
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
}

/// The note `item` is the mark of.
fn note_of(item: &RunContent) -> Option<NoteId> {
    match item {
        RunContent::FootnoteRef(id) => Some((false, *id)),
        RunContent::EndnoteRef(id) => Some((true, *id)),
        _ => None,
    }
}

/// The text in the shape `item` is.
fn box_text(item: &mut RunContent) -> Option<&mut Vec<Block>> {
    match item {
        RunContent::Image(i) => i.shape.as_mut()?.text.as_mut(),
        _ => None,
    }
}

/// What an atom is compared by: the numbers of notes and the text in shapes are not part of it.
fn token_key(x: &Atom) -> String {
    match &x.item {
        RunContent::Text(t) => t.clone(),
        RunContent::FootnoteRef(_) => "\u{1}footnote".into(),
        RunContent::EndnoteRef(_) => "\u{1}endnote".into(),
        RunContent::Opaque(r) => format!("\u{1}{}", bare(&r.xml)),
        RunContent::Image(i) => {
            let mut item = RunContent::Image(i.clone());
            if let RunContent::Image(i) = &mut item {
                i.src = None;
                i.label = None;
            }
            if let Some(t) = box_text(&mut item) {
                t.clear();
            }
            format!("\u{1}{item:?}")
        }
        other => format!("\u{1}{other:?}"),
    }
}

/// Marks without a place in the text (bookmarks, ends of comments and controls): they are not
/// compared.
fn silent(item: &RunContent) -> bool {
    matches!(
        item,
        RunContent::Markup(_)
            | RunContent::CommentStart(_)
            | RunContent::CommentEnd(_)
            | RunContent::CommentRef(_)
            | RunContent::ControlStart(_)
            | RunContent::ControlEnd(_)
    ) && crate::para::atom_len(item) == 0
}

/// The atoms of `p` that are compared, and the silent ones with the number of atoms before each.
fn seen(p: &Paragraph) -> (Vec<Atom>, Vec<(usize, Atom)>) {
    let (mut out, mut rest) = (Vec::new(), Vec::new());
    for a in atoms(p) {
        if silent(&a.item) {
            rest.push((out.len(), a));
        } else {
            out.push(a);
        }
    }
    (out, rest)
}

/// 1 where a field of several parts starts (§17.16.18 fldChar, form fields), -1 where it ends.
fn field_part(item: &RunContent) -> i32 {
    match item {
        RunContent::FormField(_) => 1,
        RunContent::FormEnd => -1,
        RunContent::Opaque(r) if r.xml.contains("fldChar ") => {
            i32::from(r.xml.contains("\"begin\"")) - i32::from(r.xml.contains("\"end\""))
        }
        _ => 0,
    }
}

/// Words, spaces, fields and single other characters / items.
fn tokens(a: &[Atom]) -> Vec<(usize, usize, String)> {
    let class = |x: &Atom| match &x.item {
        RunContent::Text(t) => {
            let ch = t.chars().next().unwrap_or(' ');
            if ch.is_alphanumeric() {
                1
            } else if ch.is_whitespace() {
                2
            } else {
                3
            }
        }
        _ => 4,
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < a.len() {
        let c = class(&a[i]);
        let mut j = i + 1;
        if field_part(&a[i].item) > 0 {
            let mut open = 1;
            let end = a[j..].iter().position(|x| {
                open += field_part(&x.item);
                open == 0
            });
            j += end.map_or(0, |n| n + 1);
        }
        if c == 1 || c == 2 {
            while j < a.len() && class(&a[j]) == c {
                j += 1;
            }
        }
        out.push((i, j, a[i..j].iter().map(token_key).collect()));
        i = j;
    }
    out
}

/// Runs of `atoms` grouped by equal properties.
fn runs_of(atoms: &[Atom]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for a in atoms {
        let same = out.last().is_some_and(|r| r.props == a.props);
        if !same {
            out.push(Run {
                props: a.props.clone(),
                content: Vec::new(),
            });
        }
        let Some(r) = out.last_mut() else { continue };
        match (&a.item, r.content.last_mut()) {
            (RunContent::Text(t), Some(RunContent::Text(prev))) => prev.push_str(t),
            (item, _) => r.content.push(item.clone()),
        }
    }
    out
}

fn with_mark(atoms: &[Atom], f: impl Fn(&mut RunProps)) -> Vec<Atom> {
    atoms
        .iter()
        .map(|a| {
            let mut a = a.clone();
            f(&mut a.props);
            a
        })
        .collect()
}

/// Verbatim properties as they are compared.
fn bare_raws(raws: &mut [bo_model::Raw]) {
    for r in raws {
        *r = bo_model::Raw::new(bare(&r.xml), 0);
    }
}

/// Run properties without revision marks (what formatting compares).
fn plain(p: &RunProps) -> RunProps {
    let mut p = p.clone();
    bare_raws(&mut p.unknown);
    p.ins = None;
    p.del = None;
    p.change = None;
    p
}

/// A paragraph of the old document, deleted.
fn deleted_paragraph(p: &Paragraph, rev: &mut Rev) -> Paragraph {
    let mark = rev.mark();
    let (a, rest) = seen(p);
    rev.lost_notes
        .extend(a.iter().filter_map(|x| note_of(&x.item)));
    let mut a = with_mark(&a, |r| r.del = Some(mark.clone()));
    for (at, x) in rev.comment_marks(rest).into_iter().rev() {
        a.insert(at, x);
    }
    let mut props = p.props.clone();
    props.mark_del = Some(rev.mark());
    Paragraph {
        props,
        runs: runs_of(&a),
        src: None,
    }
}

/// A paragraph of the new document, inserted.
fn inserted_paragraph(p: &Paragraph, rev: &mut Rev) -> Paragraph {
    let mark = rev.mark();
    let mut a = atoms(p);
    rev.new_notes
        .extend(a.iter().filter_map(|x| note_of(&x.item)));
    for x in a.iter_mut().filter(|x| !silent(&x.item)) {
        x.props.ins = Some(mark.clone());
    }
    let mut props = p.props.clone();
    props.mark_ins = Some(rev.mark());
    Paragraph {
        props,
        runs: runs_of(&a),
        src: None,
    }
}

/// `new` with its differences from `old`: words deleted / inserted, formatting changes.
fn paragraph_diff(old: &Paragraph, new: &Paragraph, rev: &mut Rev) -> Paragraph {
    let ((oa, old_rest), (na, rest)) = (seen(old), seen(new));
    let old_rest = rev.comment_marks(old_rest);
    let (ot, nt) = (rev.options.tokens(&oa), rev.options.tokens(&na));
    let formatting = !rev.options.skips(Ignored::Formatting);
    // Spaces that are not compared: only those of the revised document stay, unmarked.
    let loose = rev.options.skips(Ignored::WhiteSpace);
    let blank = |a: &[Atom]| {
        loose
            && a.iter()
                .all(|x| matches!(&x.item, RunContent::Text(t) if t.trim().is_empty()))
    };
    let all = lcs(&ot, &nt, |x, y| x.2 == y.2);
    // A space alone between changed words is part of the change (no "a␣b" → "c␣d" stripes).
    let pairs: Vec<(usize, usize)> = all
        .iter()
        .enumerate()
        .filter(|(k, (pi, pj))| {
            rev.options.characters
                || !ot[*pi].2.trim().is_empty()
                || (*k > 0 && all[k - 1] == (pi.wrapping_sub(1), pj.wrapping_sub(1)))
                || all.get(k + 1) == Some(&(pi + 1, pj + 1))
        })
        .map(|(_, p)| *p)
        .collect();
    // The atoms with their places in the original and in the revised paragraph.
    let mut out: Vec<(Option<usize>, Option<usize>, Atom)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut changed = !old_rest.is_empty();
    for &(pi, pj) in pairs.iter().chain(std::iter::once(&(ot.len(), nt.len()))) {
        changed |= pi > i || pj > j;
        if i < pi {
            let gone = &oa[ot[i].0..ot[pi - 1].1];
            if !blank(gone) {
                let m = rev.mark();
                rev.lost_notes
                    .extend(gone.iter().filter_map(|x| note_of(&x.item)));
                let gone = with_mark(gone, |r| r.del = Some(m.clone()));
                let from = ot[i].0;
                out.extend((from..).zip(gone).map(|(k, a)| (Some(k), None, a)));
            }
        }
        if j < pj {
            let at = nt[j].0..nt[pj - 1].1;
            let come = &na[at.clone()];
            rev.new_notes
                .extend(come.iter().filter_map(|x| note_of(&x.item)));
            let come = if blank(come) {
                come.to_vec()
            } else {
                let m = rev.mark();
                with_mark(come, |r| r.ins = Some(m.clone()))
            };
            out.extend(at.zip(come).map(|(k, a)| (None, Some(k), a)));
        }
        if pi < ot.len() && pj < nt.len() {
            // Equal words: the new formatting, with the old one recorded where it differs.
            let (o, n) = (&oa[ot[pi].0..ot[pi].1], &na[nt[pj].0..nt[pj].1]);
            for (k, y) in n.iter().enumerate() {
                let mut a = y.clone();
                // As many characters unless their case or the spaces are not compared.
                let Some(x) = o.get(k).or(o.last()) else {
                    continue;
                };
                if let (Some(old), Some((_, new))) = (note_of(&x.item), note_of(&y.item)) {
                    rev.kept_notes.push((old, new));
                }
                changed |= compare_box(x, &mut a, rev);
                if formatting && plain(&x.props) != plain(&y.props) {
                    changed = true;
                    a.props.change = Some(Box::new(RunPropsChange {
                        info: RevisionInfo::default(),
                        old: plain(&x.props),
                    }));
                }
                let from = (k < o.len()).then_some(ot[pi].0 + k);
                out.push((from, Some(nt[pj].0 + k), a));
            }
        }
        i = pi + 1;
        j = pj + 1;
    }
    // The silent marks stay where they are in the text of their paragraph.
    let mut rest = rest.into_iter().peekable();
    let mut old_rest = old_rest.into_iter().peekable();
    let mut all = Vec::with_capacity(out.len());
    for (from, at, a) in out {
        while let Some((_, mark)) = old_rest.next_if(|(i, _)| from.is_some_and(|at| *i <= at)) {
            all.push(mark);
        }
        while let Some((_, mark)) = rest.next_if(|(i, _)| at.is_some_and(|at| *i <= at)) {
            all.push(mark);
        }
        all.push(a);
    }
    all.extend(old_rest.chain(rest).map(|(_, a)| a));
    let out = all;
    let mut props = new.props.clone();
    let mut po = old.props.clone();
    po.change = None;
    po.mark_ins = None;
    po.mark_del = None;
    let bare_props = |p: &bo_model::ParaProps| {
        let mut p = p.clone();
        p.change = None;
        bare_raws(&mut p.unknown);
        p
    };
    if formatting && bare_props(&po) != bare_props(&new.props) {
        props.change = Some(Box::new(ParaPropsChange {
            info: rev.next(),
            old: po,
        }));
        changed = true;
    }
    if !changed {
        return new.clone();
    }
    // One revision per formatting change run (the ids of consecutive changed atoms are shared).
    let mut runs = runs_of(&out);
    for r in &mut runs {
        if let Some(c) = r.props.change.as_mut() {
            c.info = rev.next();
        }
    }
    Paragraph {
        props,
        runs,
        src: None,
    }
}

/// The text in the shape `new` with its differences from that in `old`; whether there are any.
fn compare_box(old: &Atom, new: &mut Atom, rev: &mut Rev) -> bool {
    let mut was = old.item.clone();
    let (Some(a), Some(b)) = (box_text(&mut was), box_text(&mut new.item)) else {
        return false;
    };
    if rev.options.skips(Ignored::TextBoxes) {
        return false;
    }
    let before = rev.info.id;
    let text = blocks_diff(a, b, rev);
    if rev.info.id == before {
        return false;
    }
    *b = text;
    if let RunContent::Image(i) = &mut new.item {
        i.src = None;
    }
    true
}

/// Words two paragraphs share, as a share of the longer one (0..1).
fn similarity(a: &Paragraph, b: &Paragraph) -> f64 {
    let ((aa, _), (ba, _)) = (seen(a), seen(b));
    let (at, bt) = (tokens(&aa), tokens(&ba));
    let words = |t: &[(usize, usize, String)]| -> Vec<String> {
        t.iter()
            .filter(|x| !x.2.trim().is_empty())
            .map(|x| x.2.clone())
            .collect()
    };
    let (aw, bw) = (words(&at), words(&bt));
    let n = aw.len().max(bw.len());
    if n == 0 {
        return if aw.is_empty() && bw.is_empty() {
            1.0
        } else {
            0.0
        };
    }
    lcs(&aw, &bw, |x, y| x == y).len() as f64 / n as f64
}

fn block_key(b: &Block) -> String {
    match b {
        Block::Paragraph(p) => format!("p\u{1}{}", p.plain_text()),
        Block::Table(t) => {
            let mut s = String::from("t");
            for r in &t.rows {
                for c in &r.cells {
                    s.push('\u{1}');
                    for b in &c.blocks {
                        s.push_str(&block_key(b));
                    }
                }
                s.push('\u{2}');
            }
            s
        }
        Block::Opaque(r) => format!("o\u{1}{r:?}"),
    }
}

fn row_marked(r: &Row, ins: Option<RevMark>, del: Option<&RevMark>, rev: &mut Rev) -> Row {
    let mut r = r.clone();
    r.props.ins = ins;
    r.props.del = del.cloned();
    for c in &mut r.cells {
        c.blocks = c
            .blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) if del.is_some() => Block::Paragraph(deleted_paragraph(p, rev)),
                Block::Paragraph(p) => Block::Paragraph(inserted_paragraph(p, rev)),
                other => other.clone(),
            })
            .collect();
    }
    r
}

fn same_grid(a: &Table, b: &Table) -> bool {
    a.rows.len() == b.rows.len()
        && a.rows
            .iter()
            .zip(&b.rows)
            .all(|(x, y)| x.cells.len() == y.cells.len())
}

/// `new` with the differences of `old` in its cells, or `None` when the grids differ.
fn table_diff(old: &Table, new: &Table, rev: &mut Rev) -> Option<Table> {
    if rev.options.skips(Ignored::Tables) {
        return Some(new.clone());
    }
    if !same_grid(old, new) {
        return None;
    }
    let mut t = new.clone();
    t.src = None;
    for (ri, row) in t.rows.iter_mut().enumerate() {
        for (ci, cell) in row.cells.iter_mut().enumerate() {
            cell.blocks = blocks_diff(&old.rows[ri].cells[ci].blocks, &cell.blocks, rev);
        }
    }
    Some(t)
}

fn deleted_block(b: &Block, rev: &mut Rev) -> Block {
    match b {
        Block::Paragraph(p) => Block::Paragraph(deleted_paragraph(p, rev)),
        Block::Table(t) => {
            let mut t = t.clone();
            t.src = None;
            t.rows = t
                .rows
                .iter()
                .map(|r| {
                    let m = rev.mark();
                    row_marked(r, None, Some(&m), rev)
                })
                .collect();
            Block::Table(t)
        }
        Block::Opaque(_) => b.clone(),
    }
}

fn inserted_block(b: &Block, rev: &mut Rev) -> Block {
    match b {
        Block::Paragraph(p) => Block::Paragraph(inserted_paragraph(p, rev)),
        Block::Table(_) if rev.options.skips(Ignored::Tables) => b.clone(),
        Block::Table(t) => {
            let mut t = t.clone();
            t.src = None;
            t.rows = t
                .rows
                .iter()
                .map(|r| {
                    let m = rev.mark();
                    row_marked(r, Some(m), None, rev)
                })
                .collect();
            Block::Table(t)
        }
        Block::Opaque(_) => b.clone(),
    }
}

/// A table of the original that is not compared: the result is without it.
fn lost(b: &Block, rev: &Rev) -> bool {
    matches!(b, Block::Table(_)) && rev.options.skips(Ignored::Tables)
}

/// The blocks of `new` with their differences from `old`.
fn blocks_diff(old: &[Block], new: &[Block], rev: &mut Rev) -> Vec<Block> {
    let mut out = blocks_changed(old, new, rev, false);
    last_mark(&mut out);
    out
}

/// [`blocks_diff`] without care for the last mark; `moves`: a paragraph that is gone here and
/// has come there is one that moved.
fn blocks_changed(old: &[Block], new: &[Block], rev: &mut Rev, moves: bool) -> Vec<Block> {
    let mut gone: Vec<(usize, usize)> = Vec::new();
    let mut come: Vec<(usize, usize)> = Vec::new();
    let (ok, nk): (Vec<String>, Vec<String>) = (
        (old.iter().map(|b| rev.options.block(b))).collect(),
        (new.iter().map(|b| rev.options.block(b))).collect(),
    );
    let pairs = lcs(&ok, &nk, |a, b| a == b);
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    for &(pi, pj) in pairs.iter().chain(std::iter::once(&(old.len(), new.len()))) {
        // The blocks between two equal ones: pair alike paragraphs (changed words) and tables of the
        // same grid, in order; the rest are deleted / inserted.
        let (mut a, mut b) = (i, j);
        // One paragraph replaced by one: a change inside it, whatever the words.
        let one_for_one = pi - i == 1 && pj - j == 1;
        let (mut dels, mut inss) = (Vec::new(), Vec::new());
        let mut put = |out: &mut Vec<Block>, dels: &mut Vec<_>, inss: &mut Vec<_>| {
            for (list, at) in [(dels, &mut gone), (inss, &mut come)] {
                for (from, b) in list.drain(..) {
                    at.push((from, out.len()));
                    out.push(b);
                }
            }
        };
        while a < pi || b < pj {
            let pair = match (old.get(a).filter(|_| a < pi), new.get(b).filter(|_| b < pj)) {
                (Some(Block::Paragraph(x)), Some(Block::Paragraph(y)))
                    if one_for_one || similarity(x, y) >= 0.4 =>
                {
                    Some(Block::Paragraph(paragraph_diff(x, y, rev)))
                }
                (Some(Block::Table(x)), Some(Block::Table(y))) => {
                    table_diff(x, y, rev).map(Block::Table)
                }
                _ => None,
            };
            if let Some(p) = pair {
                put(&mut out, &mut dels, &mut inss);
                out.push(p);
                a += 1;
                b += 1;
            } else if a < pi && (b >= pj || (pi - a) >= (pj - b)) {
                if !lost(&old[a], rev) {
                    dels.push((a, deleted_block(&old[a], rev)));
                }
                a += 1;
            } else {
                inss.push((b, inserted_block(&new[b], rev)));
                b += 1;
            }
        }
        // Deleted blocks, then inserted ones.
        put(&mut out, &mut dels, &mut inss);
        if pi < old.len() && pj < new.len() {
            // Equal text: formatting may still differ.
            out.push(match (&old[pi], &new[pj]) {
                (Block::Paragraph(x), Block::Paragraph(y)) => {
                    Block::Paragraph(paragraph_diff(x, y, rev))
                }
                (Block::Table(x), Block::Table(y)) => {
                    table_diff(x, y, rev).map_or_else(|| new[pj].clone(), Block::Table)
                }
                _ => new[pj].clone(),
            });
        }
        i = pi + 1;
        j = pj + 1;
    }
    if moves && !rev.options.skips(Ignored::Moves) {
        mark_moves(&mut out, (&ok, &gone), (&nk, &come), rev);
    }
    out
}

/// Paragraphs of fewer words than this do not count as moved.
const MOVED_WORDS: usize = 3;

/// The deleted paragraphs of `out` that came elsewhere become moved ones (§17.13.5.22 moveFrom,
/// §17.13.5.25 moveTo); `gone` and `come` have the keys of all blocks and, of those deleted and
/// inserted, the index and the place in `out`.
fn mark_moves(
    out: &mut [Block],
    (old, gone): (&[String], &[(usize, usize)]),
    (new, come): (&[String], &[(usize, usize)]),
    rev: &mut Rev,
) {
    let changed = |b: &Block| match b {
        Block::Paragraph(p) => p.props.mark_ins.is_some() || p.props.mark_del.is_some(),
        _ => false,
    };
    // The marks at the end of the text are put in order later (`last_mark`).
    let tail = out.len() - out.iter().rev().take_while(|b| changed(b)).count();
    let mut free: Vec<bool> = come.iter().map(|(_, at)| *at < tail).collect();
    let is_text = |at: usize| matches!(&out[at], Block::Paragraph(_));
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (g, (a, at)) in gone.iter().enumerate() {
        if *at >= tail || !is_text(*at) || old[*a].split_whitespace().count() < MOVED_WORDS {
            continue;
        }
        let found = (0..come.len()).find(|&c| free[c] && new[come[c].0] == old[*a]);
        if let Some(c) = found {
            free[c] = false;
            pairs.push((g, c));
        }
    }
    let mut i = 0;
    while i < pairs.len() {
        // Paragraphs that moved together are one move.
        let next = |k: usize| {
            let ((g, c), (h, d)) = (pairs[k], pairs[k + 1]);
            gone[g].1 + 1 == gone[h].1 && come[c].1 + 1 == come[d].1
        };
        let mut j = i;
        while j + 1 < pairs.len() && next(j) {
            j += 1;
        }
        let name = format!("move{}", rev.next().id);
        for (del, places) in [
            (
                true,
                pairs[i..=j].iter().map(|p| gone[p.0].1).collect::<Vec<_>>(),
            ),
            (false, pairs[i..=j].iter().map(|p| come[p.1].1).collect()),
        ] {
            let mut mark = rev.mark();
            mark.moved = true;
            let range = rev.next().id;
            let (start, end) = if del {
                ("moveFromRangeStart", "moveFromRangeEnd")
            } else {
                ("moveToRangeStart", "moveToRangeEnd")
            };
            let edge = |item| Run {
                props: RunProps::default(),
                content: vec![item],
            };
            for (k, at) in places.iter().enumerate() {
                let Block::Paragraph(p) = &mut out[*at] else {
                    continue;
                };
                for r in &mut p.runs {
                    let own = if del {
                        &mut r.props.del
                    } else {
                        &mut r.props.ins
                    };
                    if let Some(m) = own {
                        *m = mark.clone();
                    }
                }
                if del {
                    p.props.mark_del = Some(mark.clone());
                } else {
                    p.props.mark_ins = Some(mark.clone());
                }
                if k == 0 {
                    p.runs
                        .insert(0, edge(range_start(start, range, &name, &mark)));
                }
                if k + 1 == places.len() {
                    p.runs.push(edge(range_end(end, range)));
                }
            }
        }
        i = j + 1;
    }
}

/// The last paragraph mark of a story or cell cannot be a revision (nothing follows to merge
/// with). At the end, deleted paragraphs D… then inserted ones I… become: D… but the last one,
/// then one paragraph holding the last deleted and the first inserted text, then the other
/// inserted ones — the final mark is the last one's, unchanged. Only deletions or only insertions
/// give their mark revision to the paragraph before them (§17.13.5.15 / §17.13.5.16).
fn last_mark(blocks: &mut Vec<Block>) {
    let marked = |b: &Block, ins: bool| match b {
        Block::Paragraph(p) => {
            if ins {
                p.props.mark_ins.is_some()
            } else {
                p.props.mark_del.is_some()
            }
        }
        _ => false,
    };
    let n = blocks.len();
    // Trailing inserted paragraphs, then the deleted ones before them.
    let mut i0 = n;
    while i0 > 0 && marked(&blocks[i0 - 1], true) {
        i0 -= 1;
    }
    let mut d0 = i0;
    while d0 > 0 && marked(&blocks[d0 - 1], false) {
        d0 -= 1;
    }
    if i0 == n && d0 == n {
        return;
    }
    if i0 < n && d0 < i0 {
        // Merge the last deleted paragraph into the first inserted one.
        let Block::Paragraph(last_del) = blocks.remove(i0 - 1) else {
            return;
        };
        if let Block::Paragraph(first_ins) = &mut blocks[i0 - 1] {
            let mut runs = last_del.runs;
            runs.append(&mut first_ins.runs);
            first_ins.runs = runs;
        }
        // The final mark is the original one, unchanged.
        if let Some(Block::Paragraph(last)) = blocks.last_mut() {
            last.props.mark_ins = None;
            last.props.mark_del = None;
        }
        return;
    }
    let n = blocks.len();
    let Some(Block::Paragraph(last)) = blocks.last_mut() else {
        return;
    };
    let (ins, del) = (last.props.mark_ins.take(), last.props.mark_del.take());
    if ins.is_none() && del.is_none() {
        return;
    }
    let mut k = n - 1;
    while k > 0
        && ((ins.is_some() && marked(&blocks[k - 1], true))
            || (del.is_some() && marked(&blocks[k - 1], false)))
    {
        k -= 1;
    }
    if k > 0 {
        if let Block::Paragraph(p) = &mut blocks[k - 1] {
            if p.props.mark_ins.is_none() && p.props.mark_del.is_none() {
                p.props.mark_ins = ins;
                p.props.mark_del = del;
                p.src = None;
            }
        }
    }
}

/// The revised document `new` with its differences from `old` as tracked changes by `author` at
/// `date`; revision ids start after `first_id`.
#[must_use]
pub fn compare(
    old: &Document,
    new: &Document,
    author: &str,
    date: Option<String>,
    first_id: i32,
    options: &CompareOptions,
) -> Document {
    let info = RevisionInfo {
        id: first_id,
        author: author.to_owned(),
        date,
    };
    let mut rev = Rev::new(info, options.clone());
    let mut out = new.clone();
    if !options.skips(Ignored::Comments) {
        let same = |a: &Comment, b: &Comment| {
            a.author == b.author && a.date == b.date && a.text() == b.text()
        };
        let first = new.comments.iter().map(|c| c.id).max().map_or(0, |m| m + 1);
        rev.lost_comments = (old.comments.iter())
            .filter(|c| !new.comments.iter().any(|d| same(c, d)))
            .map(|c| c.id)
            .zip(first..)
            .collect();
    }
    let n = old.sections.len().min(new.sections.len());
    let main = |old: &[Block], new: &[Block], rev: &mut Rev| {
        let mut blocks = blocks_changed(old, new, rev, true);
        last_mark(&mut blocks);
        blocks
    };
    for si in 0..n {
        out.sections[si].blocks =
            main(&old.sections[si].blocks, &new.sections[si].blocks, &mut rev);
    }
    // Sections only in one document: all inserted (the old ones' text is appended as deleted).
    for si in n..new.sections.len() {
        out.sections[si].blocks = new.sections[si]
            .blocks
            .iter()
            .map(|b| inserted_block(b, &mut rev))
            .collect();
    }
    if let Some(last) = out.sections.last_mut() {
        for b in old.sections.iter().skip(n).flat_map(|s| &s.blocks) {
            if !lost(b, &rev) {
                last.blocks.push(deleted_block(b, &mut rev));
            }
        }
    }
    if !options.skips(Ignored::Headers) {
        compare_headers(old, new, &mut out, &mut rev);
    }
    compare_notes(old, new, &mut out, &mut rev);
    for c in &old.comments {
        if let Some(id) =
            (rev.lost_comments.get(&c.id)).filter(|_| rev.put_comments.contains(&c.id))
        {
            let mut c = c.clone();
            c.id = *id;
            let taken = |p: &String| new.comments.iter().any(|d| d.para_id.as_ref() == Some(p));
            c.para_id = c.para_id.filter(|p| !taken(p));
            out.comments.push(c);
        }
    }
    out
}

/// Every header and footer of a section.
fn slots(s: &mut bo_model::Section) -> [&mut Option<Vec<Block>>; 6] {
    let (h, f) = (&mut s.headers, &mut s.footers);
    [
        &mut h.default,
        &mut h.first,
        &mut h.even,
        &mut f.default,
        &mut f.first,
        &mut f.even,
    ]
}

/// The headers and footers of `out` with their differences from those of `old`. One that a
/// section does not have is that of the section before (§17.10.1).
fn compare_headers(old: &Document, new: &Document, out: &mut Document, rev: &mut Rev) {
    let shown = |d: &Document, si: usize, k: usize| {
        (0..=si.min(d.sections.len().saturating_sub(1)))
            .rev()
            .find_map(|i| slots(&mut d.sections.get(i)?.clone())[k].clone())
    };
    for si in 0..out.sections.len() {
        let mut section = std::mem::take(&mut out.sections[si]);
        for (k, slot) in slots(&mut section).into_iter().enumerate() {
            // Without one of its own it has what the section before shows.
            if slot.is_none() && si > 0 {
                continue;
            }
            let (was, is) = (shown(old, si, k), shown(new, si, k));
            if was.is_none() && is.is_none() {
                continue;
            }
            let before = rev.info.id;
            let blocks = blocks_diff(
                was.as_deref().unwrap_or_default(),
                is.as_deref().unwrap_or_default(),
                rev,
            );
            if rev.info.id != before {
                *slot = Some(blocks);
            }
        }
        out.sections[si] = section;
    }
}

/// The notes of `out`: the text of those both documents have with its differences, that of the
/// others deleted or inserted with their marks.
fn compare_notes(old: &Document, new: &Document, out: &mut Document, rev: &mut Rev) {
    let skip = rev.options.skips(Ignored::Notes);
    let of = |d: &Document, (endnote, id): NoteId| {
        let all = if endnote { &d.endnotes } else { &d.footnotes };
        all.get(&id).cloned()
    };
    let put = |out: &mut Document, (endnote, id): NoteId, blocks: Vec<Block>| {
        if endnote {
            out.endnotes.insert(id, blocks);
        } else {
            out.footnotes.insert(id, blocks);
        }
    };
    if !skip {
        for ((endnote, a), b) in std::mem::take(&mut rev.kept_notes) {
            let (Some(x), Some(y)) = (of(old, (endnote, a)), of(new, (endnote, b))) else {
                continue;
            };
            let before = rev.info.id;
            let blocks = blocks_diff(&x, &y, rev);
            if rev.info.id != before {
                put(out, (endnote, b), blocks);
            }
        }
        for note in std::mem::take(&mut rev.new_notes) {
            if let Some(x) = of(new, note) {
                let mut blocks = x.iter().map(|b| inserted_block(b, rev)).collect();
                last_mark(&mut blocks);
                put(out, note, blocks);
            }
        }
    }
    // Deleted marks keep their notes, under numbers of their own.
    let mut lost: BTreeMap<NoteId, i32> = BTreeMap::new();
    for note in std::mem::take(&mut rev.lost_notes) {
        let Some(x) = of(old, note) else { continue };
        if lost.contains_key(&note) {
            continue;
        }
        let blocks = if skip {
            x
        } else {
            let mut blocks = x.iter().map(|b| deleted_block(b, rev)).collect();
            last_mark(&mut blocks);
            blocks
        };
        let have = if note.0 {
            &out.endnotes
        } else {
            &out.footnotes
        };
        let id = have.keys().next_back().map_or(1, |k| k.max(&0) + 1);
        put(out, (note.0, id), blocks);
        lost.insert(note, id);
    }
    if lost.is_empty() {
        return;
    }
    for s in &mut out.sections {
        crate::blocks::for_each_paragraph_mut(&mut s.blocks, &mut |p| {
            for r in p.runs.iter_mut().filter(|r| r.props.del.is_some()) {
                for c in &mut r.content {
                    let to = note_of(c).and_then(|n| lost.get(&n));
                    if let (Some(to), RunContent::FootnoteRef(id) | RunContent::EndnoteRef(id)) =
                        (to, c)
                    {
                        *id = *to;
                    }
                }
            }
        });
    }
}

/// How one revised version treats a block of the original.
#[derive(Clone)]
enum Fate<'a> {
    Same,
    Changed(&'a Paragraph),
    Gone,
}

/// The blocks of `rev` matched to those of `base` (equal, or alike paragraphs within a gap): the
/// fate of each base block and the blocks inserted before each one (index `base.len()` = at the
/// end).
fn fates<'a>(base: &[Block], rev: &'a [Block]) -> (Vec<Fate<'a>>, Vec<Vec<&'a Block>>) {
    let (bk, rk): (Vec<String>, Vec<String>) = (
        base.iter().map(block_key).collect(),
        rev.iter().map(block_key).collect(),
    );
    let pairs = lcs(&bk, &rk, |a, b| a == b);
    let mut fate = vec![Fate::Gone; base.len()];
    let mut ins: Vec<Vec<&Block>> = vec![Vec::new(); base.len() + 1];
    let (mut i, mut j) = (0, 0);
    for &(pi, pj) in pairs
        .iter()
        .chain(std::iter::once(&(base.len(), rev.len())))
    {
        let (mut a, mut b) = (i, j);
        let one_for_one = pi - i == 1 && pj - j == 1;
        while a < pi || b < pj {
            match (
                base.get(a).filter(|_| a < pi),
                rev.get(b).filter(|_| b < pj),
            ) {
                (Some(Block::Paragraph(x)), Some(Block::Paragraph(y)))
                    if one_for_one || similarity(x, y) >= 0.4 =>
                {
                    fate[a] = Fate::Changed(y);
                    a += 1;
                    b += 1;
                }
                _ if a < pi && (b >= pj || (pi - a) >= (pj - b)) => {
                    fate[a] = Fate::Gone;
                    a += 1;
                }
                _ => {
                    ins[a].push(&rev[b]);
                    b += 1;
                }
            }
        }
        if pi < base.len() {
            fate[pi] = match (&base[pi], &rev[pj]) {
                (Block::Paragraph(x), Block::Paragraph(y))
                    if plain_paragraph(x) != plain_paragraph(y) =>
                {
                    Fate::Changed(y)
                }
                _ => Fate::Same,
            };
        }
        i = pi + 1;
        j = pj + 1;
    }
    (fate, ins)
}

/// The revised paragraph of a changed block.
fn changed<'a>(f: &Fate<'a>) -> Option<&'a Paragraph> {
    match f {
        Fate::Changed(q) => Some(q),
        _ => None,
    }
}

/// A paragraph's props and runs without revision marks (what "unchanged" compares).
fn plain_paragraph(p: &Paragraph) -> (bo_model::ParaProps, Vec<(String, RunProps)>) {
    let mut props = p.props.clone();
    props.change = None;
    props.mark_ins = None;
    props.mark_del = None;
    (
        props,
        p.runs
            .iter()
            .map(|r| (r.plain_text(), plain(&r.props)))
            .collect(),
    )
}

/// Word edits of `new` against the base tokens `bt`: whether each base token is deleted, and the
/// atoms inserted before each one (index `bt.len()` = at the end).
fn token_edits(bt: &[(usize, usize, String)], new: &[Atom]) -> (Vec<bool>, Vec<Vec<Atom>>) {
    let nt = tokens(new);
    let all = lcs(bt, &nt, |x, y| x.2 == y.2);
    let pairs: Vec<(usize, usize)> = all
        .iter()
        .enumerate()
        .filter(|(k, (pi, pj))| {
            !bt[*pi].2.trim().is_empty()
                || (*k > 0 && all[k - 1] == (pi.wrapping_sub(1), pj.wrapping_sub(1)))
                || all.get(k + 1) == Some(&(pi + 1, pj + 1))
        })
        .map(|(_, p)| *p)
        .collect();
    let mut del = vec![true; bt.len()];
    let mut ins: Vec<Vec<Atom>> = vec![Vec::new(); bt.len() + 1];
    let (mut i, mut j) = (0, 0);
    for &(pi, pj) in pairs.iter().chain(std::iter::once(&(bt.len(), nt.len()))) {
        if j < pj {
            ins[i].extend(new[nt[j].0..nt[pj - 1].1].iter().cloned());
        }
        if pi < bt.len() {
            del[pi] = false;
        }
        i = pi + 1;
        j = pj + 1;
    }
    (del, ins)
}

/// The base paragraph with the word edits of two reviewers: both deletions; the insertions of
/// the first, then of the second unless the same.
fn merge_paragraph(
    base: &Paragraph,
    a: Option<&Paragraph>,
    b: Option<&Paragraph>,
    ra: &mut Rev,
    rb: &mut Rev,
) -> Paragraph {
    let ba = atoms(base);
    let bt = tokens(&ba);
    let ea = a.map(|p| token_edits(&bt, &atoms(p)));
    let eb = b.map(|p| token_edits(&bt, &atoms(p)));
    let mut out: Vec<Atom> = Vec::new();
    let put_ins = |out: &mut Vec<Atom>, atoms: &[Atom], rev: &mut Rev| {
        if !atoms.is_empty() {
            let m = rev.mark();
            out.extend(with_mark(atoms, |r| r.ins = Some(m.clone())));
        }
    };
    for k in 0..=bt.len() {
        let ia = ea.as_ref().map_or(&[][..], |e| e.1[k].as_slice());
        let ib = eb.as_ref().map_or(&[][..], |e| e.1[k].as_slice());
        put_ins(&mut out, ia, ra);
        let same = ia.len() == ib.len() && ia.iter().zip(ib).all(|(x, y)| x.item == y.item);
        if !same {
            put_ins(&mut out, ib, rb);
        }
        if k < bt.len() {
            let span = &ba[bt[k].0..bt[k].1];
            let da = ea.as_ref().is_some_and(|e| e.0[k]);
            let db = eb.as_ref().is_some_and(|e| e.0[k]);
            if da || db {
                let rev = if da { &mut *ra } else { &mut *rb };
                let m = rev.mark();
                out.extend(with_mark(span, |r| r.del = Some(m.clone())));
            } else {
                out.extend(span.iter().cloned());
            }
        }
    }
    Paragraph {
        props: a
            .or(b)
            .map_or_else(|| base.props.clone(), |p| p.props.clone()),
        runs: runs_of(&out),
        src: None,
    }
}

/// Combine two revised versions of `base` (prompt §7.1 "Kết hợp"): `base` with the changes of
/// `a` (by `author_a`) and of `b` (by `author_b`) as tracked changes. Paragraphs changed by both
/// merge their word edits; another block changed by both keeps the first reviewer's version.
#[must_use]
pub fn combine(
    base: &Document,
    (a, author_a): (&Document, &str),
    (b, author_b): (&Document, &str),
    date: Option<&str>,
    first_id: i32,
) -> Document {
    let rev = |author: &str, id: i32| {
        let info = RevisionInfo {
            id,
            author: author.to_owned(),
            date: date.map(str::to_owned),
        };
        Rev::new(info, CompareOptions::default())
    };
    let mut ra = rev(author_a, first_id);
    let mut out = base.clone();
    for (si, sec) in out.sections.iter_mut().enumerate() {
        let empty = Vec::new();
        let ab = a.sections.get(si).map_or(&empty, |s| &s.blocks);
        let bb = b.sections.get(si).map_or(&empty, |s| &s.blocks);
        let (fa, ia) = fates(&sec.blocks, ab);
        let (fb, ib) = fates(&sec.blocks, bb);
        let mut blocks = Vec::new();
        for k in 0..=sec.blocks.len() {
            for x in &ia[k] {
                blocks.push(inserted_block(x, &mut ra));
            }
            // The second reviewer's insertions, unless the first made the same.
            let mut rb = rev(author_b, ra.info.id);
            for x in &ib[k] {
                if !ia[k].iter().any(|y| block_key(y) == block_key(x)) {
                    blocks.push(inserted_block(x, &mut rb));
                }
            }
            ra.info.id = rb.info.id;
            let Some(orig) = sec.blocks.get(k) else {
                break;
            };
            let mut rb = rev(author_b, ra.info.id);
            let block = match (orig, &fa[k], &fb[k]) {
                (_, Fate::Same, Fate::Same) => orig.clone(),
                (_, Fate::Gone, _) => deleted_block(orig, &mut ra),
                (_, _, Fate::Gone) => deleted_block(orig, &mut rb),
                (Block::Paragraph(p), x, y) => {
                    Block::Paragraph(merge_paragraph(p, changed(x), changed(y), &mut ra, &mut rb))
                }
                _ => orig.clone(),
            };
            ra.info.id = rb.info.id;
            blocks.push(block);
        }
        last_mark(&mut blocks);
        sec.blocks = blocks;
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::revisions::resolve_blocks;
    use bo_model::{ParaProps, Section};

    fn para(runs: &[(&str, bool)]) -> Block {
        Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            runs.iter()
                .map(|(t, b)| {
                    Run::text(
                        *t,
                        RunProps {
                            bold: b.then_some(true),
                            ..RunProps::default()
                        },
                    )
                })
                .collect(),
        ))
    }

    fn doc(blocks: Vec<Block>) -> Document {
        Document {
            sections: vec![Section {
                blocks,
                ..Section::default()
            }],
            ..Document::default()
        }
    }

    fn text(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph(p) => p.plain_text(),
                Block::Table(t) => format!(
                    "[{}]",
                    t.rows
                        .iter()
                        .map(|r| r
                            .cells
                            .iter()
                            .map(|c| text(&c.blocks).join("/"))
                            .collect::<Vec<_>>()
                            .join("|"))
                        .collect::<Vec<_>>()
                        .join(";")
                ),
                Block::Opaque(_) => "?".into(),
            })
            .collect()
    }

    /// Accepting everything gives the new text, rejecting everything the old.
    fn check(old: &[Block], new: &[Block]) -> Vec<Block> {
        let out = compare(
            &doc(old.to_vec()),
            &doc(new.to_vec()),
            "BlueDoc",
            None,
            0,
            &CompareOptions::default(),
        );
        let blocks = out.sections[0].blocks.clone();
        let acc = resolve_blocks(&blocks, &|_| true, true);
        let rej = resolve_blocks(&blocks, &|_| true, false);
        assert_eq!(text(&acc), text(new), "accept");
        assert_eq!(text(&rej), text(old), "reject");
        blocks
    }

    /// Every setting leaves its own kind of difference alone, the others stay.
    #[test]
    fn settings_leave_differences_alone() {
        let run = |text: &str, bold: bool| {
            let mut r = Run::default();
            r.props.bold = bold.then_some(true);
            r.content.push(RunContent::Text(text.into()));
            Block::Paragraph(Paragraph {
                runs: vec![r],
                ..Paragraph::default()
            })
        };
        let made = |old: &Block, new: &Block, ignore: &[Ignored], characters: bool| {
            let options = CompareOptions {
                ignore: ignore.to_vec(),
                characters,
            };
            let (old, new) = (doc(vec![old.clone()]), doc(vec![new.clone()]));
            let out = compare(&old, &new, "BlueDoc", None, 0, &options);
            let all = crate::revisions::list(&out).len();
            let b = &out.sections[0].blocks[0];
            (all, marks(b))
        };
        let old = run("The first draft", false);
        assert_eq!(made(&old, &run("The first draft", true), &[], false).0, 1);
        let skip = [Ignored::Formatting];
        assert_eq!(made(&old, &run("The first draft", true), &skip, false).0, 0);

        let caps = run("The FIRST draft", false);
        assert_eq!(made(&old, &caps, &[], false).0, 2);
        let (n, m) = made(&old, &caps, &[Ignored::Case], false);
        assert_eq!((n, m[0].0.as_str()), (0, "The FIRST draft"));

        let wide = run("The  first draft ", false);
        assert_ne!(made(&old, &wide, &[], false).0, 0);
        let (n, m) = made(&old, &wide, &[Ignored::WhiteSpace], false);
        assert_eq!((n, m[0].0.as_str()), (0, "The  first draft "));

        // Only the letters that changed.
        let (n, m) = made(&old, &run("The first drafts", false), &[], true);
        assert_eq!(n, 1);
        assert_eq!(m.last(), Some(&("s".to_owned(), "ins")));
    }

    fn marks(b: &Block) -> Vec<(String, &'static str)> {
        let Block::Paragraph(p) = b else {
            return Vec::new();
        };
        p.runs
            .iter()
            .map(|r| {
                let k = if r.props.ins.is_some() {
                    "ins"
                } else if r.props.del.is_some() {
                    "del"
                } else if r.props.change.is_some() {
                    "fmt"
                } else {
                    ""
                };
                (r.plain_text(), k)
            })
            .collect()
    }

    // source: test pairs of documents; ECMA-376 Part 1, §17.13.5 — the result's revisions turn the
    // original into the revised document and back.
    #[test]
    fn a_changed_word_is_deleted_and_inserted() {
        let out = check(
            &[para(&[("Hợp đồng ký ngày 5 tháng 3.", false)])],
            &[para(&[("Hợp đồng ký ngày 7 tháng 3.", false)])],
        );
        assert_eq!(
            marks(&out[0]),
            vec![
                ("Hợp đồng ký ngày ".into(), ""),
                ("5".into(), "del"),
                ("7".into(), "ins"),
                (" tháng 3.".into(), "")
            ]
        );
    }

    #[test]
    fn paragraphs_inserted_deleted_and_kept() {
        let out = check(
            &[
                para(&[("Một", false)]),
                para(&[("Hai", false)]),
                para(&[("Ba", false)]),
            ],
            &[
                para(&[("Một", false)]),
                para(&[("Ba", false)]),
                para(&[("Bốn mới", false)]),
            ],
        );
        assert_eq!(out.len(), 4);
        assert_eq!(marks(&out[1]), vec![("Hai".into(), "del")]);
        assert!(matches!(&out[1], Block::Paragraph(p) if p.props.mark_del.is_some()));
        assert_eq!(marks(&out[3]), vec![("Bốn mới".into(), "ins")]);
        // The last paragraph mark stays; the one before it is the inserted mark.
        assert!(matches!(&out[3], Block::Paragraph(p) if p.props.mark_ins.is_none()));
        assert!(matches!(&out[2], Block::Paragraph(p) if p.props.mark_ins.is_some()));
    }

    #[test]
    fn formatting_changes_are_recorded() {
        let out = check(
            &[para(&[("Chữ thường và đậm", false)])],
            &[para(&[("Chữ thường và ", false), ("đậm", true)])],
        );
        assert_eq!(
            marks(&out[0]),
            vec![("Chữ thường và ".into(), ""), ("đậm".into(), "fmt")]
        );
        let Block::Paragraph(p) = &out[0] else {
            panic!()
        };
        assert_eq!(p.runs[1].props.change.as_ref().unwrap().old.bold, None);
        // Nothing changed: the revised paragraph as it is.
        let same = check(&[para(&[("Giống", false)])], &[para(&[("Giống", false)])]);
        assert_eq!(marks(&same[0]), vec![("Giống".into(), "")]);
    }

    fn table(cells: &[&[&str]]) -> Block {
        Block::Table(Table {
            rows: cells
                .iter()
                .map(|r| Row {
                    cells: r
                        .iter()
                        .map(|t| bo_model::Cell {
                            blocks: vec![para(&[(t, false)])],
                            ..bo_model::Cell::default()
                        })
                        .collect(),
                    ..Row::default()
                })
                .collect(),
            ..Table::default()
        })
    }

    #[test]
    fn tables_compare_cell_by_cell_or_by_rows() {
        // Same grid: the changed cell only.
        let out = check(
            &[table(&[&["A", "1"], &["B", "2"]])],
            &[table(&[&["A", "1"], &["B", "3"]])],
        );
        let Block::Table(t) = &out[0] else { panic!() };
        assert_eq!(
            marks(&t.rows[1].cells[1].blocks[0]),
            vec![("2".into(), "del"), ("3".into(), "ins")]
        );
        assert!(t.rows[0].props.ins.is_none() && t.rows[0].props.del.is_none());
        // A row more: the old table deleted, the new one inserted.
        let out = check(&[table(&[&["A"]])], &[table(&[&["A"], &["B"]])]);
        assert_eq!(out.len(), 2);
        let (Block::Table(a), Block::Table(b)) = (&out[0], &out[1]) else {
            panic!()
        };
        assert!(a.rows.iter().all(|r| r.props.del.is_some()));
        assert!(b.rows.iter().all(|r| r.props.ins.is_some()));
    }

    #[test]
    fn unrelated_paragraphs_are_replaced() {
        // One paragraph for another: a change inside it.
        let out = check(
            &[para(&[("Hoàn toàn khác", false)])],
            &[para(&[("Một câu mới hẳn", false)])],
        );
        assert_eq!(out.len(), 1);
        assert_eq!(
            marks(&out[0]),
            vec![
                ("Hoàn toàn khác".into(), "del"),
                ("Một câu mới hẳn".into(), "ins")
            ]
        );
        // Several unrelated paragraphs: deleted, then inserted.
        let out = check(
            &[
                para(&[("Đầu", false)]),
                para(&[("Hoàn toàn khác", false)]),
                para(&[("Cũng khác hẳn", false)]),
            ],
            &[
                para(&[("Đầu", false)]),
                para(&[("Một câu mới", false)]),
                para(&[("Câu thứ hai mới", false)]),
            ],
        );
        // Đầu, the first deleted one, the last deleted and first inserted sharing the
        // paragraph, the last inserted one.
        assert_eq!(out.len(), 4);
        assert_eq!(
            marks(&out[2]),
            vec![
                ("Cũng khác hẳn".into(), "del"),
                ("Một câu mới".into(), "ins")
            ]
        );
    }

    // source: prompt §7.1 "Kết hợp" — two reviewers edit copies of one original: the combined
    // document holds both reviewers' changes, each by its author; rejecting all gives the original,
    // accepting all gives both edits.
    #[test]
    fn two_reviewers_combine() {
        let base = doc(vec![
            para(&[("Điều 1: giá trị là 100 triệu.", false)]),
            para(&[("Điều 2: thời hạn một năm.", false)]),
            para(&[("Điều 3: bảo hành.", false)]),
        ]);
        // Lan changes the price and removes Điều 3; Minh changes the term and adds Điều 4.
        let lan = doc(vec![
            para(&[("Điều 1: giá trị là 120 triệu.", false)]),
            para(&[("Điều 2: thời hạn một năm.", false)]),
        ]);
        let minh = doc(vec![
            para(&[("Điều 1: giá trị là 100 triệu.", false)]),
            para(&[("Điều 2: thời hạn hai năm.", false)]),
            para(&[("Điều 3: bảo hành.", false)]),
            para(&[("Điều 4: phạt vi phạm.", false)]),
        ]);
        let out = combine(&base, (&lan, "Lan"), (&minh, "Minh"), None, 0);
        let blocks = &out.sections[0].blocks;
        let rej = resolve_blocks(blocks, &|_| true, false);
        assert_eq!(text(&rej), text(&base.sections[0].blocks));
        let acc = resolve_blocks(blocks, &|_| true, true);
        assert_eq!(
            text(&acc),
            vec![
                "Điều 1: giá trị là 120 triệu.",
                "Điều 2: thời hạn hai năm.",
                "Điều 4: phạt vi phạm."
            ]
        );
        let authors: std::collections::BTreeSet<String> = crate::revisions::list(&out)
            .into_iter()
            .map(|r| r.author)
            .collect();
        assert_eq!(authors.into_iter().collect::<Vec<_>>(), vec!["Lan", "Minh"]);
        // Both change the same sentence: both edits are kept.
        let a = doc(vec![para(&[("Giá 100 triệu.", false)])]);
        let b = doc(vec![para(&[("Giá 100 triệu đồng.", false)])]);
        let c = doc(vec![para(&[("Giá 150 triệu.", false)])]);
        let out = combine(&a, (&c, "Lan"), (&b, "Minh"), None, 0);
        let acc = resolve_blocks(&out.sections[0].blocks, &|_| true, true);
        assert_eq!(text(&acc), vec!["Giá 150 triệu đồng."]);
        let rej = resolve_blocks(&out.sections[0].blocks, &|_| true, false);
        assert_eq!(text(&rej), vec!["Giá 100 triệu."]);
    }
}
