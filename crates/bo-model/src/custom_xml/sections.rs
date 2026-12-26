//! Repeating sections bound to a node-set ([MS-DOCX] w15:repeatingSection with
//! w15:dataBinding): the section holds one item (w15:repeatingSectionItem) per node its path
//! selects, and the controls inside item `k` are bound below the `k`-th node
//! (`/r/item[k]/name`).
//!
//! - From the parts: missing items are copies of the last one, items past the last node go,
//!   and the inner bindings are numbered by item.
//! - From the controls: an item added, copied, moved or deleted in the text adds, copies, moves
//!   or deletes its node. Which node an item stands for is read from its inner bindings.
//!
//! Our choices where the specification is silent: a path that selects no node leaves the
//! section as it is (like any control whose node is missing); the nodes are those of the first
//! parent the path matches; an item without bound controls cannot tell its node, so deleting
//! one never deletes data; a section never shrinks below one item.

use super::binding::{atoms, runs_of, Atom, BlockEdit, StoryAt};
use super::dom::{XDocument, XElement, XNode};
use super::{xpath, CustomXmlPart, DataBinding};
use crate::index::descend_mut;
use crate::{Block, ContentControl, ControlKind, Document, Paragraph, Row, RunContent, Table};
use std::collections::BTreeMap;

/// Most items a section grows to, and most blocks its items may hold together: a section
/// bound to more nodes is left as it is.
const MAX_ITEMS: usize = 5_000;
const MAX_BLOCKS: usize = 100_000;
/// Deepest nesting of bound sections followed.
const MAX_NESTING: usize = 8;

/// A row-level control of a table (ECMA-376 Part 1, §17.5.2.32 sdt around `w:tr`): its rows
/// `first..=last`, where it opens in the first row's list, how deep it is nested and how many
/// controls close after its last row up to and including it.
#[derive(Debug, Clone, PartialEq)]
pub struct RowSpan {
    /// The control.
    pub cc: ContentControl,
    /// First row.
    pub first: usize,
    /// Index in `rows[first].props.controls`.
    pub idx: usize,
    /// Last row.
    pub last: usize,
    /// Controls around it.
    pub depth: usize,
    /// Controls closing after `last` up to and including this one.
    pub closes: usize,
}

/// Every row-level control of `t`, in the order they close (unclosed ones close after the last
/// row, as the writer does).
#[must_use]
pub fn row_spans(t: &Table) -> Vec<RowSpan> {
    let mut out = Vec::new();
    let mut open: Vec<(ContentControl, usize, usize)> = Vec::new();
    let close = |open: &mut Vec<(ContentControl, usize, usize)>, ri: usize, k: usize| {
        open.pop().map(|(cc, first, idx)| RowSpan {
            cc,
            first,
            idx,
            last: ri,
            depth: open.len(),
            closes: k + 1,
        })
    };
    for (ri, row) in t.rows.iter().enumerate() {
        for (j, cc) in row.props.controls.iter().enumerate() {
            open.push((cc.clone(), ri, j));
        }
        let end = usize::from(row.props.controls_end).min(open.len());
        for k in 0..end {
            out.extend(close(&mut open, ri, k));
        }
        if ri + 1 == t.rows.len() {
            let mut k = end;
            while let Some(s) = close(&mut open, ri, k) {
                out.push(s);
                k += 1;
            }
        }
    }
    out
}

/// An item of a section: blocks (or rows) `first..=last`; `start` and `end` are the content
/// item indices of its markers (for rows: its index in the first row's controls, and how many
/// controls close with it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ItemAt {
    first: usize,
    start: usize,
    last: usize,
    end: usize,
}

/// A repeating section found in the document.
#[derive(Debug, Clone, PartialEq)]
pub struct SectionAt {
    /// Its properties.
    pub cc: ContentControl,
    /// Path of the block container it is in (or of its table's container).
    pub path: Vec<usize>,
    /// The table block, for a section of table rows.
    pub table: Option<usize>,
    /// Matching sections around it.
    pub depth: usize,
    first: usize,
    start: usize,
    items: Vec<ItemAt>,
}

impl SectionAt {
    /// How many items it has.
    #[must_use]
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Always `false` (a section has at least one item).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The item (from 0) holding the paragraph at `path`.
    #[must_use]
    pub fn item_of(&self, path: &[usize]) -> Option<usize> {
        let rest = path.strip_prefix(self.path.as_slice())?;
        let at = match self.table {
            Some(t) => (*rest.first()? == t)
                .then(|| rest.get(1).copied())
                .flatten()?,
            None => *rest.first()?,
        };
        self.items
            .iter()
            .position(|i| i.first <= at && at <= i.last)
    }

    /// The blocks holding the section.
    fn blocks<'d>(&self, container: &'d [Block]) -> Option<&'d [Block]> {
        match self.table {
            Some(t) => container.get(t..=t),
            None => container.get(self.first..=self.items.last()?.last),
        }
    }

    fn index(&self) -> usize {
        self.table.unwrap_or(self.first)
    }

    /// The items as blocks of their own (rows: a table of just these rows), without the
    /// markers of the section and of what is around it.
    fn split(&self, container: &[Block]) -> Option<(Vec<Vec<Block>>, Lead, Tail)> {
        if let Some(t) = self.table {
            let Block::Table(t) = container.get(t)? else {
                return None;
            };
            let head = self.items.first()?;
            let foot = self.items.last()?;
            let lead = t.rows.get(head.first)?.props.controls[..head.start].to_vec();
            let tail = usize::from(t.rows.get(foot.last)?.props.controls_end) - foot.end;
            let mut out = Vec::with_capacity(self.items.len());
            for (k, i) in self.items.iter().enumerate() {
                let mut rows = t.rows.get(i.first..=i.last)?.to_vec();
                if k == 0 {
                    rows[0].props.controls.drain(..i.start);
                }
                let n = rows.len();
                rows[n - 1].props.controls_end = u8::try_from(i.end).unwrap_or(u8::MAX);
                out.push(vec![Block::Table(Table {
                    rows,
                    ..Table::default()
                })]);
            }
            return Some((out, Lead::Rows(lead), Tail::Rows(tail)));
        }
        let mut lead = Vec::new();
        let mut tail = Vec::new();
        let n = self.items.len();
        let mut out = Vec::with_capacity(n);
        for (k, i) in self.items.iter().enumerate() {
            let mut blocks = container.get(i.first..=i.last)?.to_vec();
            if k + 1 == n {
                let p = last_para(&mut blocks)?;
                let mut a = atoms(p);
                tail = a.split_off((i.end + 1).min(a.len()));
                p.runs = runs_of(a);
            }
            if k == 0 {
                let p = first_para(&mut blocks)?;
                let mut a = atoms(p);
                let rest = a.split_off(i.start.min(a.len()));
                lead = a;
                p.runs = runs_of(rest);
            }
            out.push(blocks);
        }
        Some((out, Lead::Atoms(lead), Tail::Atoms(tail)))
    }

    /// Put `items` back between `lead` and `tail`: the blocks replacing [`SectionAt::blocks`].
    fn join(
        &self,
        container: &[Block],
        items: Vec<Vec<Block>>,
        lead: Lead,
        tail: Tail,
    ) -> Option<Vec<Block>> {
        match (lead, tail) {
            (Lead::Rows(mut lead), Tail::Rows(tail)) => {
                let Block::Table(old) = container.get(self.table?)? else {
                    return None;
                };
                let mut rows: Vec<Row> = Vec::new();
                for b in items.into_iter().flatten() {
                    if let Block::Table(t) = b {
                        rows.extend(t.rows);
                    }
                }
                let first = rows.first_mut()?;
                lead.append(&mut first.props.controls);
                first.props.controls = lead;
                let last = rows.last_mut()?;
                last.props.controls_end = last
                    .props
                    .controls_end
                    .saturating_add(u8::try_from(tail).unwrap_or(u8::MAX));
                let mut t = old.clone();
                let end = self.items.last()?.last;
                let grown = rows.len() != end + 1 - self.first;
                t.rows.splice(self.first..=end, rows);
                if grown {
                    t.src = None;
                }
                Some(vec![Block::Table(t)])
            }
            (Lead::Atoms(mut lead), Tail::Atoms(tail)) => {
                let mut blocks: Vec<Block> = items.into_iter().flatten().collect();
                let p = first_para(&mut blocks)?;
                lead.extend(atoms(p));
                p.runs = runs_of(lead);
                let p = last_para(&mut blocks)?;
                let mut a = atoms(p);
                a.extend(tail);
                p.runs = runs_of(a);
                Some(blocks)
            }
            _ => None,
        }
    }
}

enum Lead {
    Atoms(Vec<Atom>),
    Rows(Vec<ContentControl>),
}

enum Tail {
    Atoms(Vec<Atom>),
    Rows(usize),
}

fn first_para(b: &mut [Block]) -> Option<&mut Paragraph> {
    match b.first_mut()? {
        Block::Paragraph(p) => Some(p),
        _ => None,
    }
}

fn last_para(b: &mut [Block]) -> Option<&mut Paragraph> {
    match b.last_mut()? {
        Block::Paragraph(p) => Some(p),
        _ => None,
    }
}

/// The items follow one another without a gap from the section's start to its end.
fn contiguous(first: usize, last: usize, items: &[ItemAt]) -> bool {
    items.first().is_some_and(|i| i.first == first)
        && items.last().is_some_and(|i| i.last == last)
        && items.windows(2).all(|w| w[0].last + 1 == w[1].first)
}

/// Every repeating section `want` accepts in `blocks` (the container at `path`), outer ones
/// before those inside them.
fn find_in(
    blocks: &[Block],
    path: &[usize],
    depth: usize,
    want: &dyn Fn(&ContentControl) -> bool,
    out: &mut Vec<SectionAt>,
) {
    struct Open<'a> {
        cc: &'a ContentControl,
        block: usize,
        atom: usize,
        items: Vec<ItemAt>,
        wanted: bool,
    }
    let mut open: Vec<Open<'_>> = Vec::new();
    for (bi, b) in blocks.iter().enumerate() {
        let around = depth + open.iter().filter(|o| o.wanted).count();
        match b {
            Block::Paragraph(p) => {
                for (ai, c) in p.runs.iter().flat_map(|r| &r.content).enumerate() {
                    match c {
                        RunContent::ControlStart(cc) if cc.block => open.push(Open {
                            cc,
                            block: bi,
                            atom: ai,
                            items: Vec::new(),
                            wanted: cc.kind == ControlKind::RepeatingSection && want(cc),
                        }),
                        RunContent::ControlEnd(true) => {
                            let Some(o) = open.pop() else { continue };
                            if o.cc.kind == ControlKind::RepeatingSectionItem {
                                if let Some(s) = open.last_mut() {
                                    s.items.push(ItemAt {
                                        first: o.block,
                                        start: o.atom,
                                        last: bi,
                                        end: ai,
                                    });
                                }
                            } else if o.wanted && contiguous(o.block, bi, &o.items) {
                                out.push(SectionAt {
                                    cc: o.cc.clone(),
                                    path: path.to_vec(),
                                    table: None,
                                    depth: depth + open.iter().filter(|o| o.wanted).count(),
                                    first: o.block,
                                    start: o.atom,
                                    items: o.items,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
            Block::Table(t) => {
                let spans = if t.rows.iter().all(|r| r.props.controls.is_empty()) {
                    Vec::new()
                } else {
                    row_spans(t)
                };
                let wanted: Vec<&RowSpan> = spans
                    .iter()
                    .filter(|s| s.cc.kind == ControlKind::RepeatingSection && want(&s.cc))
                    .collect();
                for s in &wanted {
                    let items: Vec<ItemAt> = spans
                        .iter()
                        .filter(|i| {
                            i.cc.kind == ControlKind::RepeatingSectionItem
                                && i.depth == s.depth + 1
                                && s.first <= i.first
                                && i.last <= s.last
                        })
                        .map(|i| ItemAt {
                            first: i.first,
                            start: i.idx,
                            last: i.last,
                            end: i.closes,
                        })
                        .collect();
                    let closed = items.last().is_some_and(|i| {
                        t.rows
                            .get(i.last)
                            .is_some_and(|r| usize::from(r.props.controls_end) >= i.end)
                    });
                    if closed && contiguous(s.first, s.last, &items) {
                        let outer = wanted
                            .iter()
                            .filter(|o| o.depth < s.depth && o.first <= s.first && s.last <= o.last)
                            .count();
                        out.push(SectionAt {
                            cc: s.cc.clone(),
                            path: path.to_vec(),
                            table: Some(bi),
                            depth: around + outer,
                            first: s.first,
                            start: s.idx,
                            items,
                        });
                    }
                }
                for (ri, r) in t.rows.iter().enumerate() {
                    let inside = wanted
                        .iter()
                        .filter(|s| s.first <= ri && ri <= s.last)
                        .count();
                    for (ci, c) in r.cells.iter().enumerate() {
                        let mut at = path.to_vec();
                        at.extend([bi, ri, ci]);
                        find_in(&c.blocks, &at, around + inside, want, out);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// The repeating sections of the body `want` accepts, in document order (innermost ones of
/// a container first).
#[must_use]
pub fn sections_of(doc: &Document, want: &dyn Fn(&ContentControl) -> bool) -> Vec<SectionAt> {
    let mut out = Vec::new();
    for (k, s) in doc.sections.iter().enumerate() {
        find_in(&s.blocks, &[k], 0, want, &mut out);
    }
    out
}

/// Container at `path`; a first index past the sections is a story's.
fn container_mut<'d>(
    doc: &'d mut Document,
    stories: &[StoryAt],
    path: &[usize],
) -> Option<&'d mut Vec<Block>> {
    let (&root, rest) = path.split_first()?;
    let top = match root.checked_sub(doc.sections.len()) {
        None => &mut doc.sections.get_mut(root)?.blocks,
        Some(k) => stories.get(k)?.blocks_mut(doc)?,
    };
    descend_mut(top, rest)
}

/// Call `f` on every content control in `blocks` (inline, block-level and row-level).
pub(super) fn for_controls(blocks: &mut [Block], f: &mut dyn FnMut(&mut ContentControl)) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for c in p.runs.iter_mut().flat_map(|r| &mut r.content) {
                    if let RunContent::ControlStart(cc) = c {
                        f(cc);
                    }
                }
            }
            Block::Table(t) => {
                for r in &mut t.rows {
                    for cc in &mut r.props.controls {
                        f(cc);
                    }
                    for c in &mut r.cells {
                        for_controls(&mut c.blocks, f);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// [`for_controls`] without changing anything.
pub(super) fn each_control(blocks: &[Block], f: &mut dyn FnMut(&ContentControl)) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for c in p.runs.iter().flat_map(|r| &r.content) {
                    if let RunContent::ControlStart(cc) = c {
                        f(cc);
                    }
                }
            }
            Block::Table(t) => {
                for r in &t.rows {
                    r.props.controls.iter().for_each(&mut *f);
                    for c in &r.cells {
                        each_control(&c.blocks, f);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

fn count_blocks(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|b| match b {
            Block::Table(t) => {
                let cells = t.rows.iter().flat_map(|r| &r.cells);
                1 + cells.map(|c| count_blocks(&c.blocks)).sum::<usize>()
            }
            _ => 1,
        })
        .sum()
}

/// A path as comparable steps: name with its namespace URI, position.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Steps(Vec<(String, usize)>);

fn steps_of(b: &DataBinding) -> Option<(Steps, xpath::Last)> {
    let xp = xpath::XPath::parse(&b.xpath).ok()?;
    let maps = xpath::prefix_mappings(&b.prefix_mappings);
    let uri = |p: &str| {
        maps.iter()
            .find(|(q, _)| q == p)
            .map_or_else(|| format!("{p}:"), |(_, u)| u.clone())
    };
    let steps = xp
        .steps
        .iter()
        .map(|s| {
            let name = match &s.test {
                xpath::NameTest::Any => "*".to_owned(),
                xpath::NameTest::AnyIn(p) => format!("{{{}}}*", uri(p)),
                xpath::NameTest::Name { prefix, local } => {
                    let u = prefix.as_deref().map(uri).unwrap_or_default();
                    format!("{{{u}}}{local}")
                }
            };
            // No position: the first node (what a binding below it resolves to).
            let pos = match s.positions.as_slice() {
                [] => 1,
                [k] => *k,
                _ => 0,
            };
            (name, pos)
        })
        .collect();
    Some((Steps(steps), xp.last))
}

fn same_store(a: &DataBinding, b: &DataBinding) -> bool {
    match (&a.store_item_id, &b.store_item_id) {
        (Some(a), Some(b)) => super::same_item_id(a, b),
        _ => true,
    }
}

/// The item number (from 1) of a binding below a node of `section`'s node-set.
fn position_in(section: &DataBinding, steps: &Steps, b: &DataBinding) -> Option<usize> {
    if !same_store(section, b) {
        return None;
    }
    let (inner, _) = steps_of(b)?;
    let n = steps.0.len();
    let (last, before) = steps.0.split_last()?;
    let k = inner.0.get(n - 1)?;
    (inner.0[..n - 1] == *before && k.0 == last.0 && k.1 > 0).then_some(k.1)
}

/// `xpath` with step `step` (from 0) at position `k`.
fn with_position(xpath: &str, step: usize, k: usize) -> String {
    let mut parts: Vec<String> = xpath.split('/').map(str::to_owned).collect();
    if let Some(p) = parts.get_mut(step + 1) {
        let name = p.split('[').next().unwrap_or_default().trim().to_owned();
        *p = format!("{name}[{k}]");
    }
    parts.join("/")
}

/// The binding of a section to every node like the one `xpath` names: the last step without
/// its position.
#[must_use]
pub fn node_set_path(xpath: &str) -> String {
    match xpath.rfind('/') {
        Some(s) => {
            let (head, last) = xpath.split_at(s);
            format!("{head}{}", last.split('[').next().unwrap_or_default())
        }
        None => xpath.to_owned(),
    }
}

/// The binding of item `k` (from 1) of `section` when `b` is below the section's nodes.
#[must_use]
pub fn for_item(section: &DataBinding, b: &DataBinding, k: usize) -> Option<DataBinding> {
    let (steps, _) = steps_of(section)?;
    position_in(section, &steps, b)?;
    Some(DataBinding {
        xpath: with_position(&b.xpath, steps.0.len() - 1, k),
        ..b.clone()
    })
}

/// The nodes a section's path selects: the part, their parent, and their child indices.
struct NodeSet {
    part: usize,
    parent: Vec<usize>,
    nodes: Vec<usize>,
}

fn node_set(
    parts: &[CustomXmlPart],
    docs: &[Option<XDocument>],
    b: &DataBinding,
) -> Option<NodeSet> {
    let xp = xpath::XPath::parse(&b.xpath).ok()?;
    let maps = xpath::prefix_mappings(&b.prefix_mappings);
    let named = b
        .store_item_id
        .as_deref()
        .and_then(|id| parts.iter().position(|p| p.has_id(id)));
    let order: Vec<usize> = match named {
        Some(i) => vec![i],
        None => (0..parts.len()).collect(),
    };
    order.into_iter().find_map(|part| {
        let (parent, nodes) = xpath::select_all(docs.get(part)?.as_ref()?, &xp, &maps)?;
        (!nodes.is_empty()).then_some(NodeSet {
            part,
            parent,
            nodes,
        })
    })
}

/// Which node an item gets when the nodes are rebuilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Old node `k` (from 1).
    Keep(usize),
    /// A copy of old node `k`.
    Copy(usize),
    /// An empty node shaped like the last one.
    Blank,
}

/// The node of every item, from the item numbers its inner bindings carry (`None`: none).
/// `None`: the nodes are right as they are, or nothing tells what changed.
fn plan(numbers: &[Option<usize>], n: usize) -> Option<Vec<Slot>> {
    if numbers.iter().all(Option::is_none) {
        // Added items get nodes; which node a deleted one had is not known.
        return (numbers.len() > n).then(|| {
            (1..=numbers.len())
                .map(|k| if k <= n { Slot::Keep(k) } else { Slot::Blank })
                .collect()
        });
    }
    // An item without bound controls stands for the unused node between its neighbours'.
    let mut used = vec![false; n + 1];
    for k in numbers.iter().flatten() {
        if let Some(u) = used.get_mut(*k) {
            *u = true;
        }
    }
    let mut before = 0;
    let mut out = Vec::with_capacity(numbers.len());
    let mut taken = vec![false; n + 1];
    for (i, k) in numbers.iter().enumerate() {
        let slot = match *k {
            Some(k) if k > n => Slot::Blank,
            Some(k) if taken[k] => Slot::Copy(k),
            Some(k) => {
                taken[k] = true;
                before = k;
                Slot::Keep(k)
            }
            None => {
                let after = numbers[i + 1..].iter().flatten().next().copied();
                let next = before + 1;
                if next <= n && !used[next] && after.is_none_or(|a| next < a) {
                    used[next] = true;
                    taken[next] = true;
                    before = next;
                    Slot::Keep(next)
                } else {
                    Slot::Blank
                }
            }
        };
        out.push(slot);
    }
    let same = out.len() == n && out.iter().enumerate().all(|(i, s)| *s == Slot::Keep(i + 1));
    (!same).then_some(out)
}

/// Remove the values of an element: its text and its unprefixed attributes' values
/// (namespace declarations and `xsi:` attributes stay).
fn blank(e: &mut XElement) {
    for (k, v) in &mut e.attrs {
        if k != "xmlns" && !k.contains(':') {
            v.clear();
        }
    }
    let leaf = !e.has_elements();
    e.children.retain(|c| match c {
        XNode::Text(t) => !leaf && t.trim().is_empty(),
        XNode::CData(_) => false,
        _ => true,
    });
    for c in &mut e.children {
        if let XNode::Element(c) = c {
            blank(c);
        }
    }
}

/// Rebuild the nodes of `set` following `slots`. The nodes keep the places of the old ones;
/// added ones follow with the same white space before them, removed ones take theirs along.
fn rebuild(d: &mut XDocument, set: &NodeSet, slots: &[Slot]) -> Option<()> {
    let parent = xpath::element_at_mut(d, &set.parent)?;
    let old: Vec<XNode> = set
        .nodes
        .iter()
        .map(|i| parent.children.get(*i).cloned())
        .collect::<Option<_>>()?;
    let new: Vec<XNode> = slots
        .iter()
        .map(|s| match s {
            Slot::Keep(k) | Slot::Copy(k) => old.get(k - 1).cloned(),
            Slot::Blank => old.last().cloned().map(|mut n| {
                if let XNode::Element(e) = &mut n {
                    blank(e);
                }
                n
            }),
        })
        .collect::<Option<_>>()?;
    let space = |c: Option<&XNode>| match c {
        Some(XNode::Text(t)) if t.trim().is_empty() => Some(t.clone()),
        _ => None,
    };
    let &end = set.nodes.last()?;
    let gap = end
        .checked_sub(1)
        .and_then(|i| space(parent.children.get(i)));
    let kept = new.len().min(old.len());
    let mut new = new.into_iter();
    for (i, n) in set.nodes.iter().zip(new.by_ref().take(kept)) {
        parent.children[*i] = n;
    }
    let mut extra = Vec::new();
    for n in new {
        extra.extend(gap.clone().map(XNode::Text));
        extra.push(n);
    }
    parent.children.splice((end + 1)..=end, extra);
    for &i in set.nodes[kept..].iter().rev() {
        parent.children.remove(i);
        if i > 0 && space(parent.children.get(i - 1)).is_some() {
            parent.children.remove(i - 1);
        }
    }
    Some(())
}

/// The item number most of the inner bindings of `blocks` carry (`slot`, the item's own place,
/// wins a tie; then the lowest).
fn number_of(
    blocks: &[Block],
    binding: &DataBinding,
    steps: &Steps,
    slot: usize,
) -> (Option<usize>, bool) {
    let mut votes: BTreeMap<usize, usize> = BTreeMap::new();
    each_control(blocks, &mut |cc| {
        if let Some(k) = cc
            .data_binding
            .as_ref()
            // The blocks of the first item hold the section's own start too.
            .filter(|b| *b != binding)
            .and_then(|b| position_in(binding, steps, b))
        {
            *votes.entry(k).or_default() += 1;
        }
    });
    let best = votes
        .iter()
        .max_by_key(|(k, n)| (**n, **k == slot, usize::MAX - **k))
        .map(|(k, _)| *k);
    // Every inner binding already has the item's own number.
    let numbered = votes.keys().all(|k| *k == slot);
    (best, numbered)
}

/// Highest control id of the document.
fn max_id(doc: &Document) -> i64 {
    let mut m = 0;
    let mut see = |cc: &ContentControl| m = m.max(cc.id.unwrap_or(0));
    for s in &doc.sections {
        each_control(&s.blocks, &mut see);
        for h in [&s.headers, &s.footers] {
            for b in [&h.default, &h.first, &h.even].into_iter().flatten() {
                each_control(b, &mut see);
            }
        }
    }
    for b in doc.footnotes.values().chain(doc.endnotes.values()) {
        each_control(b, &mut see);
    }
    m
}

/// A copy of an item: new control ids, no source XML, no tracked row marks.
fn copy_of(item: &[Block], next: &mut i64) -> Vec<Block> {
    fn fresh(blocks: &mut [Block]) {
        for b in blocks {
            match b {
                Block::Paragraph(p) => p.src = None,
                Block::Table(t) => {
                    t.src = None;
                    for r in &mut t.rows {
                        r.props.ins = None;
                        r.props.del = None;
                        r.props.change = None;
                        r.props.header = false;
                        for c in &mut r.cells {
                            fresh(&mut c.blocks);
                        }
                    }
                }
                Block::Opaque(_) => {}
            }
        }
    }
    let mut out = item.to_vec();
    fresh(&mut out);
    for_controls(&mut out, &mut |cc| {
        *next += 1;
        cc.id = Some(*next);
    });
    out
}

/// What a pass over the sections works on.
pub(super) struct Pass<'a> {
    pub doc: &'a mut Document,
    pub stories: &'a [StoryAt],
    pub docs: &'a mut [Option<XDocument>],
    /// Parts whose XML changed.
    pub changed: &'a mut [bool],
    /// Structural changes, in the order they were made.
    pub out: Vec<BlockEdit>,
}

impl Pass<'_> {
    fn sections(&self) -> Vec<SectionAt> {
        let want = |cc: &ContentControl| cc.data_binding.is_some();
        let mut out = sections_of(self.doc, &want);
        let n = self.doc.sections.len();
        for (k, s) in self.stories.iter().enumerate() {
            if let Some(b) = s.blocks(self.doc) {
                find_in(b, &[n + k], 0, &want, &mut out);
            }
        }
        out
    }

    fn container(&self, path: &[usize]) -> Option<&Vec<Block>> {
        let n = self.doc.sections.len();
        match path.first()?.checked_sub(n) {
            None => crate::index::blocks_at(self.doc, path),
            Some(k) => {
                let mut b = self.stories.get(k)?.blocks(self.doc)?;
                let mut rest = &path[1..];
                while let [t, r, c, tail @ ..] = rest {
                    let Block::Table(t) = b.get(*t)? else {
                        return None;
                    };
                    b = &t.rows.get(*r)?.cells.get(*c)?.blocks;
                    rest = tail;
                }
                Some(b)
            }
        }
    }

    fn put(&mut self, s: &SectionAt, insert: Vec<Block>) -> Option<()> {
        let index = s.index();
        let blocks = container_mut(self.doc, self.stories, &s.path)?;
        let remove = s.blocks(blocks)?.to_vec();
        if remove == insert {
            return Some(());
        }
        blocks.splice(index..index + remove.len(), insert.iter().cloned());
        self.out.push(BlockEdit {
            path: s.path.clone(),
            index,
            remove,
            insert,
        });
        Some(())
    }

    /// Items that differ from their numbers, or a different number of items than nodes.
    fn read(&self, s: &SectionAt) -> Option<Read> {
        let binding = s.cc.data_binding.clone()?;
        let set = node_set(&self.doc.custom_xml, self.docs, &binding)?;
        let (steps, _) = steps_of(&binding)?;
        let container = self.container(&s.path)?;
        let mut numbers = Vec::with_capacity(s.items.len());
        let mut numbered = true;
        for (k, i) in s.items.iter().enumerate() {
            let (n, ok) = match s.table {
                None => number_of(container.get(i.first..=i.last)?, &binding, &steps, k + 1),
                Some(t) => {
                    let Block::Table(t) = container.get(t)? else {
                        return None;
                    };
                    let part = [Block::Table(Table {
                        rows: t.rows.get(i.first..=i.last)?.to_vec(),
                        ..Table::default()
                    })];
                    number_of(&part, &binding, &steps, k + 1)
                }
            };
            numbers.push(n);
            numbered &= ok;
        }
        Some(Read {
            binding,
            steps,
            set,
            numbers,
            numbered,
        })
    }

    /// Give every item its number and, when `grow`, the section as many items as nodes.
    fn renumber(&mut self, s: &SectionAt, r: &Read, grow: bool) -> Option<()> {
        let have = s.items.len();
        let want = if grow { r.set.nodes.len() } else { have };
        if want == have && r.numbered {
            return Some(());
        }
        let container = self.container(&s.path)?;
        let (mut items, lead, tail) = s.split(container)?;
        let size = items.last().map_or(0, |i| count_blocks(i).max(1));
        if want > have && (want > MAX_ITEMS || size.saturating_mul(want) > MAX_BLOCKS) {
            return None;
        }
        let container = self.container(&s.path)?.clone();
        items.truncate(want);
        if want > have {
            let mut next = max_id(self.doc);
            let last = items.last()?.clone();
            items.resize_with(want, || copy_of(&last, &mut next));
        }
        let step = r.steps.0.len() - 1;
        for (k, item) in items.iter_mut().enumerate() {
            for_controls(item, &mut |cc| {
                if let Some(b) = &mut cc.data_binding {
                    if position_in(&r.binding, &r.steps, b).is_some_and(|n| n != k + 1) {
                        b.xpath = with_position(&b.xpath, step, k + 1);
                    }
                }
            });
        }
        let insert = s.join(&container, items, lead, tail)?;
        self.put(s, insert)
    }

    /// Sections follow their nodes.
    pub fn follow_parts(&mut self) {
        for depth in 0..MAX_NESTING {
            let sections = self.sections();
            if sections.iter().all(|s| s.depth < depth) {
                return;
            }
            for s in sections.iter().rev().filter(|s| s.depth == depth) {
                if let Some(r) = self.read(s) {
                    self.renumber(s, &r, true);
                }
            }
        }
    }

    /// Nodes follow the sections edited in the text. Another view of a node-set changed here
    /// is left for [`Pass::follow_parts`].
    pub fn follow_controls(&mut self) {
        let mut rebuilt: Vec<Rebuilt> = Vec::new();
        for depth in 0..MAX_NESTING {
            let sections = self.sections();
            if sections.iter().all(|s| s.depth < depth) {
                return;
            }
            for s in sections.iter().rev().filter(|s| s.depth == depth) {
                let Some(r) = self.read(s) else { continue };
                if r.set.nodes.len() > MAX_ITEMS {
                    continue;
                }
                let root = root_of(&sections, s);
                let name = r.steps.0.last().map(|l| l.0.clone()).unwrap_or_default();
                let foreign = rebuilt.iter().any(|b| {
                    b.root != root
                        && b.part == r.set.part
                        && r.set.parent.starts_with(&b.parent)
                        && (r.set.parent != b.parent || b.name == name)
                });
                if foreign {
                    continue;
                }
                let Some(slots) = plan(&r.numbers, r.set.nodes.len()) else {
                    continue;
                };
                let done = self.docs[r.set.part]
                    .as_mut()
                    .and_then(|d| rebuild(d, &r.set, &slots));
                if done.is_none() {
                    continue;
                }
                self.changed[r.set.part] = true;
                self.renumber(s, &r, false);
                rebuilt.push(Rebuilt {
                    root,
                    part: r.set.part,
                    parent: r.set.parent,
                    name,
                });
            }
        }
    }
}

/// The outermost section around `s` (its place among them; edits never change their number).
fn root_of(sections: &[SectionAt], s: &SectionAt) -> Option<usize> {
    let mut at = s.path.clone();
    at.push(s.index());
    if s.table.is_some() {
        at.push(s.first);
    }
    sections
        .iter()
        .filter(|o| o.depth == 0)
        .position(|o| o.item_of(&at).is_some())
}

/// A node-set rebuilt by [`Pass::follow_controls`].
struct Rebuilt {
    root: Option<usize>,
    part: usize,
    parent: Vec<usize>,
    name: String,
}

/// What a section's items say about its nodes.
struct Read {
    binding: DataBinding,
    steps: Steps,
    set: NodeSet,
    numbers: Vec<Option<usize>>,
    numbered: bool,
}

/// `blocks` hold a bound repeating section.
pub(super) fn has_section(blocks: &[Block]) -> bool {
    let mut any = false;
    each_control(blocks, &mut |cc| {
        any |= cc.kind == ControlKind::RepeatingSection && cc.data_binding.is_some();
    });
    any
}

/// Change the controls of a section of the body: `f` gets the item number (from 0; `None` for
/// the section itself) and the control. Returns the edit to make; the document is not changed.
pub fn map_controls(
    doc: &Document,
    s: &SectionAt,
    f: &mut dyn FnMut(Option<usize>, usize, &mut ContentControl),
) -> Option<BlockEdit> {
    let container = crate::index::blocks_at(doc, &s.path)?;
    let (mut items, mut lead, tail) = s.split(container)?;
    match &mut lead {
        Lead::Atoms(a) => {
            if let RunContent::ControlStart(cc) = &mut a.get_mut(s.start)?.1 {
                f(None, 0, cc);
            }
        }
        Lead::Rows(c) => f(None, 0, c.get_mut(s.start)?),
    }
    for (k, item) in items.iter_mut().enumerate() {
        let mut n = 0;
        for_controls(item, &mut |cc| {
            f(Some(k), n, cc);
            n += 1;
        });
    }
    let remove = s.blocks(container)?.to_vec();
    let insert = s.join(container, items, lead, tail)?;
    (remove != insert).then(|| BlockEdit {
        path: s.path.clone(),
        index: s.index(),
        remove,
        insert,
    })
}
