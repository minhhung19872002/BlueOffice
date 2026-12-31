//! Comments on the text (annotations): the marks of their range and the comment itself at the
//! place of its reference.

use super::{escape, Writer};
use bo_model::{Block, Comment, RunContent};
use std::collections::BTreeSet;

/// The comments with a range in `blocks`.
pub(super) fn ranged(blocks: &[Block], out: &mut BTreeSet<i32>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for c in p.runs.iter().flat_map(|r| &r.content) {
                    if let RunContent::CommentStart(id) | RunContent::CommentRef(id) = c {
                        out.insert(*id);
                    }
                }
            }
            Block::Table(t) => {
                (t.rows.iter().flat_map(|r| &r.cells)).for_each(|c| ranged(&c.blocks, out));
            }
            Block::Opaque(_) => {}
        }
    }
}

/// `2026-01-05T09:30:00Z` as minute, hour, day, month, year and day of the week in the bits of
/// one number.
pub(super) fn date_bits(date: &str) -> Option<i32> {
    let n = |r: std::ops::Range<usize>| date.get(r)?.parse::<u32>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, min) = (n(11..13)?, n(14..16)?);
    let ok = (1900..=2411).contains(&y)
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
        && h < 24
        && min < 60;
    if !ok {
        return None;
    }
    // Sakamoto's day of the week, Sunday 0.
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let year = if m < 3 { y - 1 } else { y };
    let week = (year + year / 4 - year / 100 + year / 400 + shift[m as usize - 1] + d) % 7;
    let bits = min | (h << 6) | (d << 11) | (m << 16) | ((y - 1900) << 20) | (week << 29);
    Some(i32::from_le_bytes(bits.to_le_bytes()))
}

impl Writer<'_> {
    fn comment_number(&self, id: i32) -> Option<usize> {
        // Not in a note: programs take the file for a broken one.
        if self.in_note {
            return None;
        }
        (self.doc.comments.iter().position(|c| c.id == id)).map(|i| i + 1)
    }

    pub(super) fn comment_edge(&mut self, id: i32, start: bool) {
        let Some(n) = self.comment_number(id) else {
            return;
        };
        self.out.push_str("{\\*");
        self.put(if start { "atrfstart " } else { "atrfend " }, n);
        self.out.push('}');
        if start {
            self.started.insert(id);
        }
    }

    /// Comment `id`, and the replies that have no marks of their own.
    pub(super) fn comment(&mut self, id: i32) {
        let doc = self.doc;
        let mut next = vec![id];
        let mut seen = BTreeSet::new();
        while let Some(id) = next.pop() {
            let Some(n) = self.comment_number(id).filter(|_| seen.insert(id)) else {
                continue;
            };
            let Some(c) = doc.comments.get(n - 1) else {
                continue;
            };
            self.comment_body(c, n);
            let replies = doc.comments.iter().rev().filter(|r| {
                c.para_id.is_some() && r.parent_para_id == c.para_id && !self.marked.contains(&r.id)
            });
            next.extend(replies.map(|r| r.id));
        }
    }

    fn comment_body(&mut self, c: &Comment, n: usize) {
        self.out.push_str("{\\*\\atnid ");
        escape(c.initials.as_deref().unwrap_or("C"), &mut self.out);
        self.out.push_str("}{\\*\\atnauthor ");
        escape(&c.author, &mut self.out);
        self.out.push_str("}\\chatn {\\*\\annotation");
        if self.started.contains(&c.id) {
            self.out.push_str("{\\*");
            self.put("atnref ", n);
            self.out.push('}');
        }
        if let Some(d) = c.date.as_deref().and_then(date_bits) {
            self.out.push_str("{\\*");
            self.put("atndate ", d);
            self.out.push('}');
        }
        self.lead = "{\\chatn }";
        self.aside(&c.blocks);
        self.lead = "";
        self.out.push('}');
    }

    /// Text beside the text: what it changes for its paragraph stays there.
    pub(super) fn aside(&mut self, blocks: &[Block]) {
        let para = self.para.clone();
        let around = std::mem::replace(&mut self.in_note, true);
        self.blocks(blocks, 0, false);
        self.in_note = around;
        self.para = para;
    }
}

#[cfg(test)]
mod tests {
    use super::date_bits;

    #[test]
    fn dates_are_bits() {
        // Monday, 5 January 2026, 9:30.
        let n = date_bits("2026-01-05T09:30:00Z").expect("a date");
        let n = u32::from_le_bytes(n.to_le_bytes());
        assert_eq!(n & 63, 30);
        assert_eq!((n >> 6) & 31, 9);
        assert_eq!((n >> 11) & 31, 5);
        assert_eq!((n >> 16) & 15, 1);
        assert_eq!((n >> 20) & 511, 126);
        assert_eq!(n >> 29, 1);
        for bad in [
            "",
            "2026",
            "2026-13-05T09:30",
            "2026-01-05",
            "é026-01-05T09:30",
        ] {
            assert_eq!(date_bits(bad), None, "{bad}");
        }
    }
}
