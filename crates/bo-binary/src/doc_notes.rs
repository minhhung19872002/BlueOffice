//! Footnotes and endnotes of a `.doc` ([MS-DOC] §2.3.2 Footnotes, §2.3.6 Endnotes; §2.8.18
//! PlcffndRef, §2.8.19 PlcffndTxt, §2.8.15 PlcfendRef, §2.8.16 PlcfendTxt).

use crate::bytes::u16_at;
use crate::doc::{fcl, Reader};
use crate::doc_section::positions;
use bo_model::{Document, RunContent};

/// Most notes of a kind that are read.
const MAX_NOTES: usize = 0x4000;

impl Reader {
    /// The notes of `doc`; their references are put into [`Reader::marks`], so this comes before
    /// the text with them.
    pub(crate) fn notes(&mut self, chars: &[(u16, u32)], doc: &mut Document) {
        let c = self.ccp;
        let foot = self.main;
        let end = foot
            + [c.footnotes, c.headers, c.comments]
                .map(|n| n as usize)
                .iter()
                .sum::<usize>();
        for (endnotes, base, size, refs, texts) in [
            (false, foot, c.footnotes, fcl::PLCFFND_REF, fcl::PLCFFND_TXT),
            (true, end, c.endnotes, fcl::PLCFEND_REF, fcl::PLCFEND_TXT),
        ] {
            let plc = self.part(refs).to_vec();
            let n = (plc.len().saturating_sub(4) / 6).min(MAX_NOTES);
            let at = positions(plc.get(..4 * n).unwrap_or_default());
            let texts = positions(self.part(texts));
            for (k, at) in at.into_iter().enumerate() {
                let (Some(&a), Some(&b)) = (texts.get(k), texts.get(k + 1)) else {
                    break;
                };
                let b = b.min(size as usize);
                if at >= self.main || a >= b || base + b > chars.len() {
                    continue;
                }
                let blocks = self.story(chars, base + a..base + b);
                let id = i32::try_from(k + 1).unwrap_or(i32::MAX);
                let (notes, mark) = if endnotes {
                    (&mut doc.endnotes, RunContent::EndnoteRef(id))
                } else {
                    (&mut doc.footnotes, RunContent::FootnoteRef(id))
                };
                notes.insert(id, blocks);
                // Zero: a mark of its own, which is the text at the reference.
                let auto = u16_at(&plc, 4 * (n + 1) + 2 * k).is_ok_and(|v| v != 0);
                if auto {
                    self.marks.insert(at, mark);
                } else {
                    self.before.entry(at).or_default().push(mark);
                }
            }
        }
    }
}
