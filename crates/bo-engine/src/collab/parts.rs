//! BlueDoc structures shared next to the body text (prompt §5.2, §6 Phase 6):
//!
//! * **top-level tables, cell by cell** — the body line of a table is the
//!   embed `{"t": key}`; the structure lives in `meta`: `tb:<t>` table
//!   properties (§17.4.60 tblPr), `tg:<t>` the tracked previous grid
//!   (§17.13.5.33 tblGridChange, absent when the grid is not tracked), `tr:<t>:<row>` = `{"o": order, "p": trPr}`,
//!   `tl:<t>:<col>` = `{"o": order, "w": gridCol width}` (§17.4.16), `tc:<t>:<row>:<col>`
//!   cell properties (§17.4.70 tcPr); every cell's content is the nested text
//!   `c:<t>:<row>:<col>` (lines like the body), so concurrent edits of
//!   different cells — and of the same cell — merge like body text. A row
//!   holds the cells whose keys exist, in column order (rows and columns are
//!   ordered by [`super::order`] keys, so concurrent inserts/deletes converge);
//! * **stories** (nested texts, same line format): footnotes `fn:<id>` and
//!   endnotes `en:<id>` (§17.11), comment content `cm:<id>` (§17.13.4),
//!   headers/footers `hf:<section>:<kind>` (§17.10);
//! * **definitions** (last writer wins per key): styles `st:<id>` (§17.7.4.17),
//!   numbering of the opened file `nm:<numId>` / `an:<abstractNumId>` (§17.9),
//!   comment metadata `cm:<id>` (author, date, thread, done; [MS-DOCX] §2.5.2),
//!   document settings `doc` (`evenAndOddHeaders`, §17.10.1); one key per
//!   document-wide setting of the other kinds ([`Settings`]): `ds` page colour,
//!   theme part and theme fonts (§17.2.1 background, §20.1.6.9 theme), `hy`
//!   hyphenation (§17.15.1.10), `cx` custom XML parts (§15.2.4 / §15.2.5) and
//!   `pt` the editing restriction (§17.15.1.29 documentProtection; absent = none).

use super::{
    apply_entries, diff_cells, line_of, order, BuildCtx, CollabChange, DeltaBuilder, Entry,
    LineCtx, Seg, TextDelta, TextOp,
};
use bo_model::custom_xml::CustomXmlPart;
use bo_model::glossary::Glossary;
use bo_model::{
    AbstractNum, Block, CellProps, Comment, DocDesign, DocProtection, Document, HeaderFooter,
    Hyphenation, Num, Paragraph, Row, RowProps, Section, Style, Table, TableProps, ThemeFonts,
    Twips,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Stories
// ---------------------------------------------------------------------------

/// Shadow of one nested text (lines of blocks, tables as `{"b"}` embeds).
#[derive(Debug, Clone, Default)]
pub(crate) struct Story {
    pub entries: Vec<Entry>,
}

impl Story {
    /// The whole story as one delta of inserts.
    pub fn full_delta(&self) -> Vec<TextOp> {
        let mut cells = Vec::new();
        for e in &self.entries {
            e.line.explode(&mut cells);
        }
        let mut b = DeltaBuilder::default();
        for (u, a) in &cells {
            b.insert(u, a);
        }
        b.finish()
    }

    pub fn reset_change(&self) -> TextDelta {
        let d = self.full_delta();
        TextDelta {
            reset: true,
            deltas: if d.is_empty() { Vec::new() } else { vec![d] },
        }
    }

    pub fn blocks(&self) -> Vec<Block> {
        self.entries.iter().map(|e| e.block.clone()).collect()
    }

    /// Blocks of a container that needs at least one paragraph.
    pub fn content(&self) -> Vec<Block> {
        let b = self.blocks();
        if b.is_empty() {
            vec![Block::Paragraph(Paragraph::default())]
        } else {
            b
        }
    }
}

/// Applies a remote change of one nested text to `stories`.
pub(crate) fn apply_text(
    stories: &mut BTreeMap<String, Story>,
    key: &str,
    change: Option<&TextDelta>,
    ctx: &mut BuildCtx<'_>,
) -> Result<(), String> {
    let Some(tc) = change else {
        stories.remove(key);
        return Ok(());
    };
    let st = stories.entry(key.to_owned()).or_default();
    if tc.reset {
        st.entries.clear();
    }
    for d in &tc.deltas {
        apply_entries(&mut st.entries, d, ctx)?;
    }
    Ok(())
}

fn drop_story(stories: &mut BTreeMap<String, Story>, key: &str, out: &mut CollabChange) {
    if stories.remove(key).is_some() {
        out.texts.insert(key.to_owned(), None);
    }
}

// ---------------------------------------------------------------------------
// Tables
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct RowEntry {
    o: f64,
    p: RowProps,
    /// Columns this row leaves empty on purpose (a cell deleted with "shift
    /// left", a short row of the file): no cell and not covered by a gridSpan
    /// (§17.4.17). Any other column without a cell was added by someone who
    /// did not know this row (concurrent row and column inserts) and gets an
    /// empty cell when the table is built.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    x: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct ColEntry {
    o: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    w: Option<Twips>,
}

/// Shared structure of one table (what `meta` holds for it).
#[derive(Debug, Clone, Default)]
pub(crate) struct TableShadow {
    pub props: Option<String>,
    /// `GridChange` JSON of a tracked grid change (§17.13.5.33 tblGridChange).
    pub grid_change: Option<String>,
    /// Row id → (order, `RowEntry` JSON).
    pub rows: BTreeMap<String, (f64, String)>,
    pub cols: BTreeMap<String, (f64, String)>,
    /// (row id, col id) → `CellProps` JSON.
    pub cells: BTreeMap<(String, String), String>,
}

pub(crate) fn sorted(m: &BTreeMap<String, (f64, String)>) -> Vec<String> {
    let mut v: Vec<(&String, f64)> = m.iter().map(|(k, (o, _))| (k, *o)).collect();
    v.sort_by(|a, b| order::cmp((a.1, a.0), (b.1, b.0)));
    v.into_iter().map(|(k, _)| k.clone()).collect()
}

fn ord_of(json: &str) -> f64 {
    serde_json::from_str::<Value>(json)
        .ok()
        .and_then(|v| v.get("o").and_then(Value::as_f64))
        .unwrap_or(0.0)
}

pub(crate) fn cell_story(t: &str, r: &str, c: &str) -> String {
    format!("c:{t}:{r}:{c}")
}

impl TableShadow {
    /// Applies one `meta` entry of this table (`rest` = key after `<prefix>:<t>`).
    pub fn set(&mut self, kind: &str, rest: &str, v: Option<&String>) {
        match kind {
            "tb" => self.props = v.cloned(),
            "tg" => self.grid_change = v.cloned(),
            "tr" | "tl" => {
                let m = if kind == "tr" {
                    &mut self.rows
                } else {
                    &mut self.cols
                };
                match v {
                    Some(j) => {
                        m.insert(rest.to_owned(), (ord_of(j), j.clone()));
                    }
                    None => {
                        m.remove(rest);
                    }
                }
            }
            "tc" => {
                let Some((r, c)) = rest.split_once(':') else {
                    return;
                };
                let k = (r.to_owned(), c.to_owned());
                match v {
                    Some(j) => {
                        self.cells.insert(k, j.clone());
                    }
                    None => {
                        self.cells.remove(&k);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn is_empty(&self) -> bool {
        self.props.is_none() && self.rows.is_empty() && self.cols.is_empty()
    }

    /// The model table (cells in column order, contents from `stories`).
    pub fn build(&self, key: &str, stories: &BTreeMap<String, Story>) -> Block {
        let cols = sorted(&self.cols);
        let rows = sorted(&self.rows);
        if rows.is_empty() {
            return Block::Paragraph(Paragraph::default());
        }
        let props: TableProps = self
            .props
            .as_deref()
            .and_then(|j| serde_json::from_str(j).ok())
            .unwrap_or_default();
        let grid = cols
            .iter()
            .filter_map(|c| {
                self.cols
                    .get(c)
                    .and_then(|(_, j)| serde_json::from_str::<ColEntry>(j).ok())
                    .and_then(|e| e.w)
            })
            .collect();
        let rows = rows
            .iter()
            .map(|r| {
                let entry = self
                    .rows
                    .get(r)
                    .and_then(|(_, j)| serde_json::from_str::<RowEntry>(j).ok());
                let gaps = entry.as_ref().map(|e| e.x.clone()).unwrap_or_default();
                let props = entry.map(|e| e.p).unwrap_or_default();
                let mut cells = Vec::new();
                // Grid columns still covered by the previous cell's gridSpan.
                let mut covered = 0u32;
                for c in &cols {
                    if let Some(pj) = self.cells.get(&(r.clone(), c.clone())) {
                        let props: CellProps = serde_json::from_str(pj).unwrap_or_default();
                        covered = props.grid_span.max(1) - 1;
                        let blocks = stories.get(&cell_story(key, r, c)).map_or_else(
                            || vec![Block::Paragraph(Paragraph::default())],
                            Story::content,
                        );
                        cells.push(bo_model::Cell { props, blocks });
                    } else if covered > 0 {
                        covered -= 1;
                    } else if !gaps.contains(c) {
                        // A column inserted concurrently with this row.
                        cells.push(bo_model::Cell {
                            props: CellProps::default(),
                            blocks: vec![Block::Paragraph(Paragraph::default())],
                        });
                    }
                }
                Row { props, cells }
            })
            .collect();
        Block::Table(Table {
            props,
            grid,
            // §17.13.5.33 tblGridChange: the previous grid of a tracked change.
            grid_change: self
                .grid_change
                .as_deref()
                .and_then(|j| serde_json::from_str(j).ok())
                .map(Box::new),
            rows,
            src: None,
        })
    }
}

/// Grid column where each cell of `row` starts.
pub(crate) fn starts(row: &Row) -> Vec<usize> {
    let mut g = 0usize;
    row.cells
        .iter()
        .map(|c| {
            let at = g;
            g += c.props.grid_span.max(1) as usize;
            at
        })
        .collect()
}

fn n_cols(t: &Table) -> usize {
    t.rows
        .iter()
        .map(|r| {
            r.cells
                .iter()
                .map(|c| c.props.grid_span.max(1) as usize)
                .sum()
        })
        .chain([t.grid.len()])
        .max()
        .unwrap_or(0)
}

/// The cell of `row` starting at grid column `g`.
fn cell_at(row: &Row, st: &[usize], g: usize) -> Option<usize> {
    st.iter()
        .position(|&x| x == g)
        .filter(|&i| i < row.cells.len())
}

/// Pairs old and new items: equal prefix/suffix, then in order; `None` = new.
fn pair(no: usize, nn: usize, same: impl Fn(usize, usize) -> bool) -> Vec<Option<usize>> {
    let n = no.min(nn);
    let mut p = 0;
    while p < n && same(p, p) {
        p += 1;
    }
    let mut s = 0;
    while s < n - p && same(no - 1 - s, nn - 1 - s) {
        s += 1;
    }
    let mid_old = no - s - p;
    (0..nn)
        .map(|j| {
            if j < p {
                Some(j)
            } else if j >= nn - s {
                Some(no - (nn - j))
            } else if j - p < mid_old {
                Some(j)
            } else {
                None
            }
        })
        .collect()
}

/// Ids for the new order: paired items keep theirs, new ones get fresh ids.
fn ids_for(
    paired: &[Option<usize>],
    old_ids: &[String],
    fresh: &mut impl FnMut() -> String,
) -> Vec<String> {
    paired
        .iter()
        .map(|p| match p.and_then(|i| old_ids.get(i)) {
            Some(id) => id.clone(),
            None => fresh(),
        })
        .collect()
}

pub(crate) struct TableDiff<'a> {
    pub key: &'a str,
    pub ctx: &'a LineCtx<'a>,
}

impl TableDiff<'_> {
    /// Shares the changes `old` → `new` of table `key` (`old = None`: a new table).
    #[allow(clippy::too_many_lines)]
    pub fn run(
        &self,
        tables: &mut BTreeMap<String, TableShadow>,
        stories: &mut BTreeMap<String, Story>,
        old: Option<&Table>,
        new: &Table,
        fresh: &mut impl FnMut() -> String,
        out: &mut CollabChange,
    ) {
        let key = self.key;
        let sh = tables.entry(key.to_owned()).or_default();
        let mut old_rows = sorted(&sh.rows);
        let mut old_cols = sorted(&sh.cols);
        let mut old = old;
        if let Some(o) = old {
            if old_rows.len() != o.rows.len() || old_cols.len() < n_cols(o) {
                // The shadow lost track of this table: share it again.
                old = None;
            }
        }
        if old.is_none() {
            old_rows.clear();
            old_cols.clear();
        }
        let empty = Table::default();
        let o = old.unwrap_or(&empty);
        // Rows.
        let row_pair = pair(o.rows.len(), new.rows.len(), |a, b| {
            o.rows[a] == new.rows[b]
        });
        let row_ids = ids_for(&row_pair, &old_rows, fresh);
        // Columns: same width and same cells starting there in every row.
        let ost: Vec<Vec<usize>> = o.rows.iter().map(starts).collect();
        let nst: Vec<Vec<usize>> = new.rows.iter().map(starts).collect();
        let (oc, nc) = (n_cols(o), n_cols(new));
        let col_same = |a: usize, b: usize| {
            o.grid.get(a) == new.grid.get(b)
                && o.rows.len() == new.rows.len()
                && (0..o.rows.len()).all(|r| {
                    let x = cell_at(&o.rows[r], &ost[r], a).map(|i| &o.rows[r].cells[i]);
                    let y = cell_at(&new.rows[r], &nst[r], b).map(|i| &new.rows[r].cells[i]);
                    x == y
                })
        };
        let col_pair = pair(oc, nc, col_same);
        let col_ids = ids_for(&col_pair, &old_cols, fresh);
        // Table properties.
        let pj = serde_json::to_string(&new.props).unwrap_or_default();
        if sh.props.as_ref() != Some(&pj) {
            out.meta.insert(format!("tb:{key}"), Some(pj.clone()));
            sh.props = Some(pj);
        }
        // Tracked grid change (§17.13.5.33 tblGridChange).
        let gj = new
            .grid_change
            .as_ref()
            .and_then(|g| serde_json::to_string(g).ok());
        if sh.grid_change != gj {
            out.meta.insert(format!("tg:{key}"), gj.clone());
            sh.grid_change = gj;
        }
        // Row and column entries (order keys only change for moved/new items).
        let axis = |m: &mut BTreeMap<String, (f64, String)>,
                    ids: &[String],
                    json: &dyn Fn(usize, f64) -> String,
                    prefix: &str,
                    out: &mut CollabChange| {
            let known: Vec<Option<f64>> = ids.iter().map(|i| m.get(i).map(|e| e.0)).collect();
            let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
            let keys = order::assign(&known, &refs);
            let keep: BTreeSet<&String> = ids.iter().collect();
            let gone: Vec<String> = m.keys().filter(|k| !keep.contains(k)).cloned().collect();
            for g in gone {
                m.remove(&g);
                out.meta.insert(format!("{prefix}:{key}:{g}"), None);
            }
            for (i, id) in ids.iter().enumerate() {
                let j = json(i, keys[i]);
                if m.get(id).map(|e| &e.1) != Some(&j) {
                    out.meta
                        .insert(format!("{prefix}:{key}:{id}"), Some(j.clone()));
                    m.insert(id.clone(), (keys[i], j));
                }
            }
        };
        // Columns each row leaves empty on purpose (see `RowEntry::x`).
        let gaps: Vec<Vec<String>> = new
            .rows
            .iter()
            .zip(&nst)
            .map(|(row, st)| {
                let mut cov = vec![false; col_ids.len()];
                for (ci, &g) in st.iter().enumerate() {
                    let span = row.cells[ci].props.grid_span.max(1) as usize;
                    for x in cov.iter_mut().skip(g).take(span) {
                        *x = true;
                    }
                }
                col_ids
                    .iter()
                    .zip(cov)
                    .filter(|(_, c)| !c)
                    .map(|(id, _)| id.clone())
                    .collect()
            })
            .collect();
        let row_json = |i: usize, o: f64| {
            serde_json::to_string(&RowEntry {
                o,
                p: new.rows[i].props.clone(),
                x: gaps[i].clone(),
            })
            .unwrap_or_default()
        };
        axis(&mut sh.rows, &row_ids, &row_json, "tr", out);
        let col_json = |i: usize, o: f64| {
            serde_json::to_string(&ColEntry {
                o,
                w: new.grid.get(i).copied(),
            })
            .unwrap_or_default()
        };
        axis(&mut sh.cols, &col_ids, &col_json, "tl", out);
        // Cells (their contents are shared after the shadow is updated: a
        // nested table recurses into `tables`).
        let mut present = BTreeSet::new();
        let mut pending: Vec<(String, &[Block])> = Vec::new();
        for (ri, row) in new.rows.iter().enumerate() {
            let rid = &row_ids[ri];
            let old_row = row_pair[ri].map(|i| (&o.rows[i], &ost[i]));
            for (ci, cell) in row.cells.iter().enumerate() {
                let g = nst[ri][ci];
                let Some(cid) = col_ids.get(g) else { continue };
                let k = (rid.clone(), cid.clone());
                present.insert(k.clone());
                let skey = cell_story(key, rid, cid);
                let old_cell = old_row.and_then(|(r, st)| {
                    let og = col_pair[g]?;
                    cell_at(r, st, og).map(|i| &r.cells[i])
                });
                if old_cell == Some(cell)
                    && sh.cells.contains_key(&k)
                    && stories.contains_key(&skey)
                {
                    continue;
                }
                let cj = serde_json::to_string(&cell.props).unwrap_or_default();
                if sh.cells.get(&k) != Some(&cj) {
                    out.meta
                        .insert(format!("tc:{key}:{rid}:{cid}"), Some(cj.clone()));
                    sh.cells.insert(k, cj);
                }
                pending.push((skey, &cell.blocks));
            }
        }
        let gone: Vec<(String, String)> = sh
            .cells
            .keys()
            .filter(|k| !present.contains(*k))
            .cloned()
            .collect();
        for (r, c) in &gone {
            sh.cells.remove(&(r.clone(), c.clone()));
            out.meta.insert(format!("tc:{key}:{r}:{c}"), None);
        }
        for (r, c) in gone {
            drop_cell_story(tables, stories, &cell_story(key, &r, &c), out);
        }
        for (skey, blocks) in pending {
            share_cell_story(tables, stories, &skey, blocks, self.ctx, fresh, out);
        }
    }
}

/// Shares the content of a table cell as the story `key`, like
/// [`share_story`] but with nested tables shared cell by cell: a nested table
/// is the line `{"t": key}` and its structure and cells are entries of its own
/// (recursively), so concurrent edits of different cells of a nested table
/// merge instead of one replacing the other.
fn share_cell_story(
    tables: &mut BTreeMap<String, TableShadow>,
    stories: &mut BTreeMap<String, Story>,
    key: &str,
    blocks: &[Block],
    ctx: &LineCtx<'_>,
    fresh: &mut impl FnMut() -> String,
    out: &mut CollabChange,
) {
    let existing = stories.remove(key);
    let created = existing.is_none();
    let mut st = existing.unwrap_or_default();
    let (no, nn) = (st.entries.len(), blocks.len());
    let n = no.min(nn);
    let mut p = 0;
    while p < n && st.entries[p].block == blocks[p] {
        p += 1;
    }
    let mut s = 0;
    while s < n - p && st.entries[no - 1 - s].block == blocks[nn - 1 - s] {
        s += 1;
    }
    if !created && p == no && p == nn {
        stories.insert(key.to_owned(), st);
        return;
    }
    // Nested tables of the changed region keep their keys in order.
    let mut old_tables: Vec<(String, Option<Table>)> = st.entries[p..no - s]
        .iter()
        .filter_map(|e| {
            let k = table_key(&e.line)?;
            let t = match &e.block {
                Block::Table(t) => Some(t.clone()),
                _ => None,
            };
            Some((k.to_owned(), t))
        })
        .rev()
        .collect();
    let mut fresh_entries = Vec::with_capacity(nn - s - p);
    for b in &blocks[p..nn - s] {
        let tk = if let Block::Table(t) = b {
            let (k, old) = old_tables.pop().unwrap_or_else(|| (fresh(), None));
            TableDiff { key: &k, ctx }.run(tables, stories, old.as_ref(), t, fresh, out);
            Some(k)
        } else {
            None
        };
        let line = line_of(b, None, tk.as_deref(), ctx);
        fresh_entries.push(Entry {
            block: b.clone(),
            sect: None,
            len: line.len16(),
            line,
        });
    }
    for (k, _) in old_tables {
        drop_table(tables, stories, &k, out);
    }
    let mut old = Vec::new();
    for e in &st.entries[p..no - s] {
        e.line.explode(&mut old);
    }
    let mut new = Vec::new();
    for e in &fresh_entries {
        e.line.explode(&mut new);
    }
    st.entries.splice(p..no - s, fresh_entries);
    if created {
        out.texts.insert(key.to_owned(), Some(st.reset_change()));
    } else {
        let mut b = DeltaBuilder::default();
        b.retain(
            st.entries[..p].iter().map(|e| e.len).sum(),
            serde_json::Map::new(),
        );
        diff_cells(&mut b, &old, &new);
        let d = b.finish();
        if !d.is_empty() {
            out.texts.insert(
                key.to_owned(),
                Some(TextDelta {
                    reset: false,
                    deltas: vec![d],
                }),
            );
        }
    }
    stories.insert(key.to_owned(), st);
}

/// Drops the story of a table cell and the nested tables it holds.
fn drop_cell_story(
    tables: &mut BTreeMap<String, TableShadow>,
    stories: &mut BTreeMap<String, Story>,
    key: &str,
    out: &mut CollabChange,
) {
    let nested: Vec<String> = stories
        .get(key)
        .map(|st| {
            st.entries
                .iter()
                .filter_map(|e| table_key(&e.line).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    for k in nested {
        drop_table(tables, stories, &k, out);
    }
    drop_story(stories, key, out);
}

/// Removes every shared entry of table `key`.
pub(crate) fn drop_table(
    tables: &mut BTreeMap<String, TableShadow>,
    stories: &mut BTreeMap<String, Story>,
    key: &str,
    out: &mut CollabChange,
) {
    let Some(sh) = tables.remove(key) else { return };
    out.meta.insert(format!("tb:{key}"), None);
    if sh.grid_change.is_some() {
        out.meta.insert(format!("tg:{key}"), None);
    }
    for r in sh.rows.keys() {
        out.meta.insert(format!("tr:{key}:{r}"), None);
    }
    for c in sh.cols.keys() {
        out.meta.insert(format!("tl:{key}:{c}"), None);
    }
    for (r, c) in sh.cells.keys() {
        out.meta.insert(format!("tc:{key}:{r}:{c}"), None);
        drop_cell_story(tables, stories, &cell_story(key, r, c), out);
    }
}

/// Table key of a body line (`{"t": key}` embed).
pub(crate) fn table_key(line: &super::Line) -> Option<&str> {
    line.segs.iter().find_map(|s| match s {
        Seg::Embed(v, _) => v.get("t").and_then(Value::as_str),
        Seg::Text(..) => None,
    })
}

/// Splits a table `meta` key into (kind, table, rest).
pub(crate) fn split_table_key(k: &str) -> Option<(&str, &str, &str)> {
    let (kind, rest) = k.split_once(':')?;
    if !matches!(kind, "tb" | "tg" | "tr" | "tl" | "tc") {
        return None;
    }
    match rest.split_once(':') {
        Some((t, r)) => Some((kind, t, r)),
        None => Some((kind, rest, "")),
    }
}

/// Table of a cell story key `c:<t>:<r>:<c>`.
pub(crate) fn story_table(k: &str) -> Option<&str> {
    k.strip_prefix("c:")?.split(':').next()
}

// ---------------------------------------------------------------------------
// Document parts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CommentEntry {
    o: f64,
    c: Comment,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
struct DocSettings {
    #[serde(default)]
    eo: bool,
    /// §17.18.33 footnote continuation notice (last writer wins).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cn: Option<Vec<Block>>,
}

/// Document-wide settings shared one `meta` key each (last writer wins per key).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Settings {
    /// `ds`: page colour / theme part (§17.2.1, DrawingML §20.1.6.9) and theme fonts.
    pub design: (DocDesign, ThemeFonts),
    /// `hy`: §17.15.1.10 autoHyphenation and related settings.
    pub hyphenation: Hyphenation,
    /// `cx`: custom XML data parts (ECMA-376 Part 1, §15.2.4 / §15.2.5).
    pub custom_xml: Vec<CustomXmlPart>,
    /// `pt`: §17.15.1.29 documentProtection (`None`: no restriction).
    pub protection: Option<DocProtection>,
    /// `pg`: Page Setup's multiple pages settings (§17.15.1.57 mirrorMargins, …).
    pub pages: bo_model::PagesSettings,
    /// `dt`: the default tab stop interval (§17.15.1.25 defaultTabStop).
    pub tab_stop: Option<bo_model::Twips>,
    /// `gl`: the document's own building blocks (§17.12.10 glossaryDocument).
    pub glossary: Option<Arc<Glossary>>,
}

/// `meta` keys of [`Settings`].
const SETTING_KEYS: [&str; 7] = ["ds", "hy", "cx", "pt", "pg", "dt", "gl"];

impl Settings {
    pub fn of(doc: &Document) -> Settings {
        Settings {
            design: (doc.design.clone(), doc.theme_fonts.clone()),
            hyphenation: doc.hyphenation,
            custom_xml: doc.custom_xml.clone(),
            protection: doc.protection.clone(),
            pages: doc.pages,
            tab_stop: doc.default_tab_stop,
            glossary: doc.glossary.clone(),
        }
    }

    fn entries(&self) -> [(&'static str, Option<String>); 7] {
        [
            ("ds", serde_json::to_string(&self.design).ok()),
            ("hy", serde_json::to_string(&self.hyphenation).ok()),
            ("cx", serde_json::to_string(&self.custom_xml).ok()),
            (
                "pt",
                self.protection
                    .as_ref()
                    .and_then(|p| serde_json::to_string(p).ok()),
            ),
            ("pg", serde_json::to_string(&self.pages).ok()),
            ("dt", serde_json::to_string(&self.tab_stop).ok()),
            (
                "gl",
                (self.glossary.as_deref()).and_then(|g| serde_json::to_string(g).ok()),
            ),
        ]
    }

    /// The settings `meta` says, starting from `doc`'s (`None`: no setting touched).
    /// A key missing from `meta` keeps the document's value, except `pt` (no
    /// restriction) once it was touched or for a late joiner (`all`).
    fn rebuilt(
        doc: &Document,
        meta: &BTreeMap<String, String>,
        touched: &BTreeSet<String>,
        all: bool,
    ) -> Option<Settings> {
        if !all && !SETTING_KEYS.iter().any(|k| touched.contains(*k)) {
            return None;
        }
        let mut s = Settings::of(doc);
        let get = |k: &str| meta.get(k).map(String::as_str);
        if let Some(v) = get("ds").and_then(|j| serde_json::from_str(j).ok()) {
            s.design = v;
        }
        if let Some(v) = get("hy").and_then(|j| serde_json::from_str(j).ok()) {
            s.hyphenation = v;
        }
        if let Some(v) = get("cx").and_then(|j| serde_json::from_str(j).ok()) {
            s.custom_xml = v;
        }
        if let Some(v) = get("pg").and_then(|j| serde_json::from_str(j).ok()) {
            s.pages = v;
        }
        if let Some(v) = get("dt").and_then(|j| serde_json::from_str(j).ok()) {
            s.tab_stop = v;
        }
        if let Some(mut g) = get("gl").and_then(|j| serde_json::from_str::<Glossary>(j).ok()) {
            if let Some(own) = doc.glossary.as_deref() {
                keep_glossary_source(&mut g, own);
            }
            s.glossary = Some(Arc::new(g));
        }
        if all || touched.contains("pt") {
            s.protection = get("pt").and_then(|j| serde_json::from_str(j).ok());
        }
        Some(s)
    }
}

const HF_KINDS: [&str; 6] = ["hd", "hf", "he", "fd", "ff", "fe"];

fn hf_slot<'a>(s: &'a Section, kind: &str) -> Option<&'a Vec<Block>> {
    let hf = if kind.starts_with('h') {
        &s.headers
    } else {
        &s.footers
    };
    match &kind[1..] {
        "d" => hf.default.as_ref(),
        "f" => hf.first.as_ref(),
        _ => hf.even.as_ref(),
    }
}

fn hf_slot_mut<'a>(s: &'a mut Section, kind: &str) -> &'a mut Option<Vec<Block>> {
    let hf: &mut HeaderFooter = if kind.starts_with('h') {
        &mut s.headers
    } else {
        &mut s.footers
    };
    match &kind[1..] {
        "d" => &mut hf.default,
        "f" => &mut hf.first,
        _ => &mut hf.even,
    }
}

/// Header/footer contents replaced by empty placeholders (they travel as stories).
pub(crate) fn strip_headers(s: &mut Section) {
    for hf in [&mut s.headers, &mut s.footers] {
        for slot in [&mut hf.default, &mut hf.first, &mut hf.even] {
            if let Some(b) = slot.as_mut() {
                b.clear();
            }
        }
    }
}

/// What the parts looked like after the last comparison (cheap equality first).
#[derive(Debug, Default)]
pub(crate) struct Seen {
    styles: Option<bo_model::StyleSheet>,
    numbering: Option<bo_model::Numbering>,
    comments: Option<Vec<Comment>>,
    footnotes: Option<BTreeMap<i32, Vec<Block>>>,
    endnotes: Option<BTreeMap<i32, Vec<Block>>>,
    headers: Option<Vec<(HeaderFooter, HeaderFooter)>>,
    eo: Option<(bool, Option<Vec<Block>>)>,
    settings: Option<Settings>,
}

impl Seen {
    /// The document as it is now counts as shared (after applying remote changes).
    pub fn update(&mut self, doc: &Document) {
        self.styles = Some(doc.styles.clone());
        self.numbering = Some(doc.numbering.clone());
        self.comments = Some(doc.comments.clone());
        self.footnotes = Some(doc.footnotes.clone());
        self.endnotes = Some(doc.endnotes.clone());
        self.headers = Some(headers_of(doc));
        self.eo = Some((doc.even_and_odd_headers, doc.continuation_notice.clone()));
        self.settings = Some(Settings::of(doc));
    }
}

fn headers_of(doc: &Document) -> Vec<(HeaderFooter, HeaderFooter)> {
    doc.sections
        .iter()
        .map(|s| (s.headers.clone(), s.footers.clone()))
        .collect()
}

/// The verbatim XML of a glossary does not travel: entries this replica has as they were read
/// are written back from it.
fn keep_glossary_source(new: &mut Glossary, own: &Glossary) {
    new.source.clone_from(&own.source);
    for p in &mut new.parts {
        let same = |o: &&bo_model::glossary::DocPart| o.props == p.props && o.blocks == p.blocks;
        if let Some(o) = own.parts.iter().find(same) {
            p.src.clone_from(&o.src);
        }
    }
}

/// What does not travel with a style (its verbatim XML) stays as this replica has it, unless the
/// parts of a table style it belongs to are others now: the writer pairs them in order.
fn keep_unshared(new: &mut Style, own: &Style) {
    let kinds = |s: &Style| s.table_parts.iter().map(|p| p.kind).collect::<Vec<_>>();
    if new.kind == own.kind && kinds(new).starts_with(&kinds(own)) {
        new.extra.clone_from(&own.extra);
    }
}

/// Shares the parts that changed since the last call.
///
/// Comment, note and header/footer stories share their tables cell by cell
/// (like tables nested in cells, [`share_cell_story`]), so concurrent edits of
/// different cells of such a table merge.
#[allow(clippy::too_many_arguments)]
pub(crate) fn share_parts(
    doc: &Document,
    base_nums: &BTreeSet<i32>,
    seen: &mut Seen,
    meta: &mut BTreeMap<String, String>,
    tables: &mut BTreeMap<String, TableShadow>,
    stories: &mut BTreeMap<String, Story>,
    ctx: &LineCtx<'_>,
    fresh: &mut impl FnMut() -> String,
    out: &mut CollabChange,
) {
    let set = |meta: &mut BTreeMap<String, String>,
               out: &mut CollabChange,
               k: String,
               v: Option<String>| {
        if meta.get(&k) != v.as_ref() {
            match &v {
                Some(j) => meta.insert(k.clone(), j.clone()),
                None => meta.remove(&k),
            };
            out.meta.insert(k, v);
        }
    };
    if seen.styles.as_ref() != Some(&doc.styles) {
        let mut now = BTreeSet::new();
        for s in &doc.styles.styles {
            let k = format!("st:{}", s.id);
            set(meta, out, k.clone(), serde_json::to_string(s).ok());
            now.insert(k);
        }
        let gone: Vec<String> = meta
            .keys()
            .filter(|k| k.starts_with("st:") && !now.contains(*k))
            .cloned()
            .collect();
        for k in gone {
            set(meta, out, k, None);
        }
        seen.styles = Some(doc.styles.clone());
    }
    if seen.numbering.as_ref() != Some(&doc.numbering) {
        // Only the lists of the opened file are shared by id (lists created
        // during the session travel by kind with the paragraphs).
        let abs: BTreeSet<i32> = doc
            .numbering
            .nums
            .iter()
            .filter(|n| base_nums.contains(&n.id))
            .map(|n| n.abstract_id)
            .collect();
        for n in doc
            .numbering
            .nums
            .iter()
            .filter(|n| base_nums.contains(&n.id))
        {
            set(
                meta,
                out,
                format!("nm:{}", n.id),
                serde_json::to_string(n).ok(),
            );
        }
        for a in doc
            .numbering
            .abstracts
            .iter()
            .filter(|a| abs.contains(&a.id))
        {
            set(
                meta,
                out,
                format!("an:{}", a.id),
                serde_json::to_string(a).ok(),
            );
        }
        seen.numbering = Some(doc.numbering.clone());
    }
    if seen.comments.as_ref() != Some(&doc.comments) {
        let known: Vec<Option<f64>> = doc
            .comments
            .iter()
            .map(|c| meta.get(&format!("cm:{}", c.id)).map(|j| ord_of(j)))
            .collect();
        let ids: Vec<String> = doc.comments.iter().map(|c| c.id.to_string()).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        let keys = order::assign(&known, &refs);
        let mut now = BTreeSet::new();
        for (i, c) in doc.comments.iter().enumerate() {
            let k = format!("cm:{}", c.id);
            let mut bare = c.clone();
            bare.blocks.clear();
            let j = serde_json::to_string(&CommentEntry {
                o: keys[i],
                c: bare,
            })
            .ok();
            set(meta, out, k.clone(), j);
            share_cell_story(tables, stories, &k, &c.blocks, ctx, fresh, out);
            now.insert(k);
        }
        let gone: Vec<String> = meta
            .keys()
            .filter(|k| k.starts_with("cm:") && !now.contains(*k))
            .cloned()
            .collect();
        for k in gone {
            set(meta, out, k.clone(), None);
            drop_cell_story(tables, stories, &k, out);
        }
        seen.comments = Some(doc.comments.clone());
    }
    for (endnote, notes) in [(false, &doc.footnotes), (true, &doc.endnotes)] {
        let slot = if endnote {
            &mut seen.endnotes
        } else {
            &mut seen.footnotes
        };
        if slot.as_ref() == Some(notes) {
            continue;
        }
        let prefix = if endnote { "en:" } else { "fn:" };
        for (id, blocks) in notes {
            let k = format!("{prefix}{id}");
            share_cell_story(tables, stories, &k, blocks, ctx, fresh, out);
        }
        let gone: Vec<String> = stories
            .keys()
            .filter(|k| {
                k.strip_prefix(prefix)
                    .and_then(|i| i.parse::<i32>().ok())
                    .is_some_and(|i| !notes.contains_key(&i))
            })
            .cloned()
            .collect();
        for k in gone {
            drop_cell_story(tables, stories, &k, out);
        }
        *slot = Some(notes.clone());
    }
    let hfs = headers_of(doc);
    if seen.headers.as_ref() != Some(&hfs) {
        let mut now = BTreeSet::new();
        for (si, s) in doc.sections.iter().enumerate() {
            for kind in HF_KINDS {
                if let Some(blocks) = hf_slot(s, kind) {
                    let k = format!("hf:{si}:{kind}");
                    share_cell_story(tables, stories, &k, blocks, ctx, fresh, out);
                    now.insert(k);
                }
            }
        }
        let gone: Vec<String> = stories
            .keys()
            .filter(|k| k.starts_with("hf:") && !now.contains(*k))
            .cloned()
            .collect();
        for k in gone {
            drop_cell_story(tables, stories, &k, out);
        }
        seen.headers = Some(hfs);
    }
    let settings = (doc.even_and_odd_headers, doc.continuation_notice.clone());
    if seen.eo.as_ref() != Some(&settings) {
        let j = serde_json::to_string(&DocSettings {
            eo: settings.0,
            cn: settings.1.clone(),
        })
        .ok();
        set(meta, out, "doc".into(), j);
        seen.eo = Some(settings);
    }
    let now = Settings::of(doc);
    if seen.settings.as_ref() != Some(&now) {
        for (k, v) in now.entries() {
            set(meta, out, k.into(), v);
        }
        seen.settings = Some(now);
    }
}

/// The parts as `meta` and the stories now say (`all` = rebuild everything,
/// e.g. for a late joiner; otherwise only kinds whose keys are in `touched`).
pub(crate) struct Rebuilt {
    pub styles: Option<bo_model::StyleSheet>,
    pub numbering: Option<bo_model::Numbering>,
    pub comments: Option<Vec<Comment>>,
    pub footnotes: Option<BTreeMap<i32, Vec<Block>>>,
    pub endnotes: Option<BTreeMap<i32, Vec<Block>>>,
    pub eo: Option<bool>,
    /// Footnote continuation notice; `None` = not rebuilt (the inner `None` = no notice).
    #[allow(clippy::option_option)] // "not rebuilt" vs "rebuilt to no notice"
    pub notice: Option<Option<Vec<Block>>>,
    /// Document-wide settings (`None`: not rebuilt).
    pub settings: Option<Settings>,
}

fn by_prefix<'a>(
    meta: &'a BTreeMap<String, String>,
    p: &'a str,
) -> impl Iterator<Item = (&'a str, &'a String)> {
    meta.range(p.to_owned()..)
        .take_while(move |(k, _)| k.starts_with(p))
        .map(move |(k, v)| (&k[p.len()..], v))
}

pub(crate) fn rebuild_parts(
    doc: &Document,
    meta: &BTreeMap<String, String>,
    stories: &BTreeMap<String, Story>,
    touched: &BTreeSet<String>,
    all: bool,
) -> Rebuilt {
    let hit = |p: &str| all || touched.iter().any(|k| k.starts_with(p));
    let styles = hit("st:").then(|| {
        let mut out = doc.styles.clone();
        let mut list: Vec<Style> = Vec::new();
        let mut seen = BTreeSet::new();
        for s in &doc.styles.styles {
            let Some(j) = meta.get(&format!("st:{}", s.id)) else {
                if !all {
                    // Not shared (yet): keep.
                    list.push(s.clone());
                }
                continue;
            };
            seen.insert(s.id.clone());
            if serde_json::to_string(s).ok().as_ref() == Some(j) {
                list.push(s.clone());
            } else if let Ok(mut n) = serde_json::from_str::<Style>(j) {
                keep_unshared(&mut n, s);
                list.push(n);
            }
        }
        for (id, j) in by_prefix(meta, "st:") {
            if !seen.contains(id) {
                if let Ok(n) = serde_json::from_str::<Style>(j) {
                    list.push(n);
                }
            }
        }
        // Styles removed by others.
        if !all {
            list.retain(|s| {
                meta.contains_key(&format!("st:{}", s.id))
                    || !touched.contains(&format!("st:{}", s.id))
            });
        }
        out.styles = list;
        out
    });
    let numbering = (hit("nm:") || hit("an:")).then(|| {
        let mut out = doc.numbering.clone();
        for (id, j) in by_prefix(meta, "nm:") {
            let Ok(n) = serde_json::from_str::<Num>(j) else {
                continue;
            };
            match out.nums.iter_mut().find(|x| x.id.to_string() == id) {
                Some(x) => *x = n,
                None => out.nums.push(n),
            }
        }
        for (id, j) in by_prefix(meta, "an:") {
            let Ok(a) = serde_json::from_str::<AbstractNum>(j) else {
                continue;
            };
            match out.abstracts.iter_mut().find(|x| x.id.to_string() == id) {
                Some(x) => *x = a,
                None => out.abstracts.push(a),
            }
        }
        out
    });
    let comments = hit("cm:").then(|| {
        let mut list: Vec<(f64, String, Comment)> = by_prefix(meta, "cm:")
            .filter_map(|(id, j)| {
                let e: CommentEntry = serde_json::from_str(j).ok()?;
                let mut c = e.c;
                c.blocks = stories
                    .get(&format!("cm:{id}"))
                    .map(Story::blocks)
                    .unwrap_or_default();
                Some((e.o, id.to_owned(), c))
            })
            .collect();
        list.sort_by(|a, b| order::cmp((a.0, &a.1), (b.0, &b.1)));
        list.into_iter().map(|x| x.2).collect()
    });
    let notes = |prefix: &str| {
        stories
            .iter()
            .filter_map(|(k, st)| {
                let id: i32 = k.strip_prefix(prefix)?.parse().ok()?;
                Some((id, st.blocks()))
            })
            .collect::<BTreeMap<i32, Vec<Block>>>()
    };
    let footnotes = (all || touched.iter().any(|k| k.starts_with("fn:"))).then(|| notes("fn:"));
    let endnotes = (all || touched.iter().any(|k| k.starts_with("en:"))).then(|| notes("en:"));
    let settings = (all || touched.contains("doc")).then(|| {
        meta.get("doc")
            .and_then(|j| serde_json::from_str::<DocSettings>(j).ok())
    });
    let eo = settings
        .as_ref()
        .map(|s| s.as_ref().map_or(doc.even_and_odd_headers, |d| d.eo));
    let notice = settings.map(|s| s.map_or_else(|| doc.continuation_notice.clone(), |d| d.cn));
    Rebuilt {
        styles,
        numbering,
        comments,
        footnotes,
        endnotes,
        eo,
        notice,
        settings: Settings::rebuilt(doc, meta, touched, all),
    }
}

/// Sections with header/footer contents taken from the stories; `None`
/// when nothing differs.
pub(crate) fn rebuilt_headers(
    doc: &Document,
    stories: &BTreeMap<String, Story>,
    touched: &BTreeSet<String>,
    all: bool,
) -> Option<Vec<Section>> {
    let mut changed = false;
    let mut out = doc.sections.clone();
    for (si, s) in out.iter_mut().enumerate() {
        for kind in HF_KINDS {
            let slot = hf_slot_mut(s, kind);
            let Some(cur) = slot.as_mut() else { continue };
            let k = format!("hf:{si}:{kind}");
            if !all && !touched.contains(&k) {
                continue;
            }
            if let Some(st) = stories.get(&k) {
                let b = st.blocks();
                if *cur != b {
                    *cur = b;
                    changed = true;
                }
            }
        }
    }
    changed.then_some(out)
}

/// Nested tables (`{"t"}` lines of cell stories): rebuilds their blocks from
/// the table shadows and the cell stories, innermost first (one pass per
/// nesting level), and adds to `hit` every table enclosing a changed one, up to
/// the top-level table of the body.
///
/// Stories that are not cells (comments, notes, headers/footers) holding a
/// changed table are added to `touched_parts`, so the part is rebuilt.
pub(crate) fn rebuild_nested(
    tables: &BTreeMap<String, TableShadow>,
    stories: &mut BTreeMap<String, Story>,
    hit: &mut BTreeSet<String>,
    touched_parts: &mut BTreeSet<String>,
) {
    // Child table key → the story holding it.
    let parent: BTreeMap<String, String> = stories
        .iter()
        .flat_map(|(k, st)| {
            st.entries
                .iter()
                .filter_map(|e| table_key(&e.line))
                .map(move |t| (t.to_owned(), k.clone()))
        })
        .collect();
    if parent.is_empty() {
        return;
    }
    // Enclosing tables of the changed ones.
    let mut todo: Vec<String> = hit.iter().cloned().collect();
    while let Some(t) = todo.pop() {
        if let Some(pt) = parent.get(&t).and_then(|s| story_table(s)) {
            if hit.insert(pt.to_owned()) {
                todo.push(pt.to_owned());
            }
        }
    }
    for (t, holder) in &parent {
        if hit.contains(t) && story_table(holder).is_none() {
            touched_parts.insert(holder.clone());
        }
    }
    let holders: BTreeSet<String> = parent.values().cloned().collect();
    for _ in 0..8 {
        let snapshot = stories.clone();
        let mut changed = false;
        for k in &holders {
            let Some(st) = stories.get_mut(k) else {
                continue;
            };
            for e in &mut st.entries {
                let Some(t) = table_key(&e.line) else {
                    continue;
                };
                let b = match tables.get(t) {
                    Some(sh) => sh.build(t, &snapshot),
                    None => Block::Paragraph(Paragraph::default()),
                };
                if b != e.block {
                    e.block = b;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}
