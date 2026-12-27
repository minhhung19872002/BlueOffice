//! Comments and tracked changes of a `.doc` ([MS-DOC] §2.8.7 PlcfandRef, §2.8.8 PlcfandTxt,
//! §2.9.4 ATRDPre10, §2.9.5 ATRDPost10; §2.6.1 sprmCFRMarkIns, sprmCFRMarkDel, sprmCWall).

use crate::bytes::{i16_at, i32_at, u16_at, u32_at, utf16};
use crate::doc::{fcl, sprms, Reader};
use crate::doc_fields::sttb;
use crate::doc_format::Chp;
use crate::doc_section::positions;
use bo_model::{Comment, Document, RevMark, RevisionInfo, RunContent, RunPropsChange};
use std::collections::HashMap;

/// Most comments read.
const MAX_COMMENTS: usize = 0x4000;
/// Size of an ATRDPre10.
const PRE: usize = 30;

/// Who changed something and when, as the file has it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Who {
    pub author: u16,
    pub date: u32,
}

/// The tracked changes of a character.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Marks {
    ins: bool,
    del: bool,
    ins_by: Who,
    del_by: Who,
    /// Its formats were changed.
    pub format: Option<Who>,
}

/// §2.9.210 PropRMarkOperand: whether, by whom and when.
pub(crate) fn prop_mark(op: &[u8]) -> Option<Who> {
    (*op.get(1)? != 0).then_some(Who {
        author: u16_at(op, 2).ok()?,
        date: u32_at(op, 4).ok()?,
    })
}

impl Marks {
    pub fn read(grpprl: &[u8]) -> Marks {
        let mut m = Marks::default();
        for (sprm, op) in sprms(grpprl) {
            let on = op.first().is_some_and(|b| b & 1 != 0);
            let (word, long) = (u16_at(op, 0).unwrap_or(0), u32_at(op, 0).unwrap_or(0));
            match sprm {
                0x0800 => m.del = on,
                0x0801 => m.ins = on,
                // sprmCIbstRMark, sprmCDttmRMark; sprmCIbstRMarkDel, sprmCDttmRMarkDel
                0x4804 => m.ins_by.author = word,
                0x6805 => m.ins_by.date = long,
                0x4863 => m.del_by.author = word,
                0x6864 => m.del_by.date = long,
                // sprmCPropRMark90, sprmCPropRMark
                0xCA57 | 0xCA89 => m.format = prop_mark(op),
                _ => {}
            }
        }
        m
    }
}

/// The properties before `wall` (sprmCWall, sprmPWall), when there is one: those from before
/// the change.
pub(crate) fn before_wall(grpprl: &[u8], wall: u16) -> Option<&[u8]> {
    let mut at = 0;
    let mut out = None;
    for (sprm, op) in sprms(grpprl) {
        if sprm == wall {
            out = op.first().filter(|b| **b != 0).map(|_| at);
        }
        at += 2 + op.len();
    }
    out.and_then(|at| grpprl.get(..at))
}

/// §2.9.62 DTTM as `ST_DateTime`; `None`: no date.
fn date(v: u32) -> Option<String> {
    let part = |at: u32, bits: u32| v >> at & ((1 << bits) - 1);
    let (minute, hour, day) = (part(0, 6), part(6, 5), part(11, 5));
    let (month, year) = (part(16, 4), 1900 + part(20, 9));
    ((1..=12).contains(&month) && day > 0 && hour < 24 && minute < 60)
        .then(|| format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:00Z"))
}

impl Reader {
    /// The model's words for a change.
    pub(crate) fn revision(&mut self, who: Who) -> RevisionInfo {
        if self.authors.is_none() {
            let names = sttb(self.part(fcl::STTBF_RMARK));
            self.authors = Some(names.into_iter().map(|e| e.0).collect());
        }
        let next = i32::try_from(self.changes.len() + 1).unwrap_or(i32::MAX);
        let id = *self.changes.entry(who).or_insert(next);
        let names = self.authors.as_deref().unwrap_or_default();
        RevisionInfo {
            id,
            author: names
                .get(usize::from(who.author))
                .cloned()
                .unwrap_or_default(),
            date: date(who.date),
        }
    }

    /// Puts the changes `m` tells of into `chp`; `old`: the formats before them.
    pub(crate) fn mark(&mut self, chp: &mut Chp, m: Marks, old: Option<bo_model::RunProps>) {
        let mut side = |on: bool, who: Who| {
            on.then(|| RevMark {
                info: self.revision(who),
                moved: false,
            })
        };
        chp.props.ins = side(m.ins, m.ins_by);
        chp.props.del = side(m.del, m.del_by);
        if let (Some(who), Some(old)) = (m.format, old) {
            let info = self.revision(who);
            chp.props.change = Some(Box::new(RunPropsChange { info, old }));
        }
    }

    /// The comments of `doc`; their places go into [`Reader::marks`] and [`Reader::before`].
    pub(crate) fn comments(&mut self, chars: &[(u16, u32)], doc: &mut Document) {
        let refs = self.part(fcl::PLCFAND_REF).to_vec();
        let n = (refs.len().saturating_sub(4) / (4 + PRE)).min(MAX_COMMENTS);
        if n == 0 {
            return;
        }
        // The count is of the whole table, the positions come before the data.
        let whole = refs.len().saturating_sub(4) / (4 + PRE);
        let at = positions(refs.get(..4 * n).unwrap_or_default());
        let texts = positions(self.part(fcl::PLCFAND_TXT));
        let owners = owners(self.part(fcl::GRP_XST_ATN_OWNERS));
        // §2.9.6 ATNBE.lTag: which of the ranges a comment is about.
        let ranges: HashMap<i32, usize> = (sttb(self.part(fcl::STTBF_ATN_BKMK)).iter())
            .enumerate()
            .filter_map(|(k, (_, extra))| Some((i32_at(extra, 2).ok()?, k)))
            .collect();
        let (starts, ends) = (
            self.part(fcl::PLCF_ATN_BKF).to_vec(),
            positions(self.part(fcl::PLCF_ATN_BKL)),
        );
        let extra = self.part(fcl::ATRD_EXTRA).to_vec();
        let c = self.ccp;
        let base = self.main + c.footnotes as usize + c.headers as usize;
        for (k, &at) in at.iter().enumerate() {
            let pre = refs
                .get(4 * (whole + 1) + PRE * k..)
                .and_then(|d| d.get(..PRE));
            let (Some(pre), Some(&a), Some(&b)) = (pre, texts.get(k), texts.get(k + 1)) else {
                break;
            };
            let b = b.min(c.comments as usize);
            if at >= self.main || a > b || base + b > chars.len() {
                continue;
            }
            let id = i32::try_from(k).unwrap_or(i32::MAX);
            let blocks = self.story(chars, base + a..base + b);
            let post = extra.get(18 * k..).and_then(|d| d.get(..18));
            let post = |at: usize| post.map_or(0, |d| i32_at(d, at).unwrap_or(0));
            // Replies: the parent is so many records away.
            let parent = usize::try_from(post(10)).ok().map(|d| k.checked_add(d));
            let parent = parent.unwrap_or_else(|| {
                k.checked_sub(usize::try_from(post(10).unsigned_abs()).unwrap_or(usize::MAX))
            });
            let para_id = |k: usize| format!("{:08X}", 0x1000_0000 + k);
            let letters = pre.get(2..20).unwrap_or_default();
            let len = 2 * usize::from(u16_at(pre, 0).unwrap_or(0)).min(9);
            doc.comments.push(Comment {
                id,
                author: (owners.get(usize::from(u16_at(pre, 20).unwrap_or(0))))
                    .cloned()
                    .unwrap_or_default(),
                initials: Some(utf16(letters.get(..len).unwrap_or_default()))
                    .filter(|s| !s.is_empty()),
                date: date(post(0).cast_unsigned()),
                blocks,
                para_id: Some(para_id(k)),
                parent_para_id: (post(6) > 0 && post(10) != 0)
                    .then_some(parent)
                    .flatten()
                    .filter(|p| *p < n)
                    .map(para_id),
                done: false,
                durable_id: None,
                task: None,
            });
            self.marks.insert(at, RunContent::CommentRef(id));
            let range = i32_at(pre, 26).ok().and_then(|tag| ranges.get(&tag));
            let Some(&r) = range else { continue };
            let count = starts.len().saturating_sub(4) / 8;
            let (Ok(from), Ok(to)) = (
                u32_at(&starts, 4 * r),
                i16_at(&starts, 4 * (count + 1) + 4 * r).map(usize::try_from),
            ) else {
                continue;
            };
            let from = from as usize;
            let Some(&to) = to.ok().and_then(|k| ends.get(k)).filter(|e| **e > from) else {
                continue;
            };
            if to > self.main {
                continue;
            }
            // The end of the document is after its last mark.
            let to = to.min(self.main.saturating_sub(1));
            let mut put = |at: usize, item| self.before.entry(at).or_default().push(item);
            put(from, RunContent::CommentStart(id));
            put(to, RunContent::CommentEnd(id));
        }
    }
}

/// §2.9.? GrpXstAtnOwners: names one after the other, each with its length.
fn owners(d: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Ok(len) = u16_at(d, at) {
        let len = 2 * usize::from(len);
        let Some(name) = d.get(at + 2..at + 2 + len) else {
            break;
        };
        out.push(utf16(name));
        at += 2 + len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_walls() {
        // 2026-12-27 21:05, a Sunday
        let v = 5 | 21 << 6 | 27 << 11 | 12 << 16 | 126 << 20;
        assert_eq!(date(v).as_deref(), Some("2026-12-27T21:05:00Z"));
        assert_eq!(date(0), None);
        // bold; the wall; italic
        let g = [0x35, 0x08, 1, 0x83, 0x2A, 1, 0x36, 0x08, 1];
        assert_eq!(before_wall(&g, 0x2A83), Some(&g[..3]));
        assert_eq!(before_wall(&g[..3], 0x2A83), None);
    }
}
