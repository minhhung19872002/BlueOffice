//! The text of a `.doc` as paragraphs and tables: the main document section by section and the
//! stories after it ([MS-DOC] §2.3.1 the parts of a document, §2.4 text).

use crate::doc::{find_run, make_paragraph, Chp, Mark, Reader};
use crate::doc_table::{self, End, Par};
use bo_model::{Block, Document, HalfPoints, RunContent, RunProps, Section};
use std::ops::Range;

/// The paragraph being read.
#[derive(Default)]
struct Line {
    items: Vec<(Chp, RunContent)>,
    /// The character run read last, by the file offsets it has.
    run: Option<(Range<u32>, Chp)>,
}

impl Line {
    fn push(&mut self, chp: &Chp, item: RunContent) {
        if let (Some((last, RunContent::Text(have))), RunContent::Text(t)) =
            (self.items.last_mut(), &item)
        {
            if last == chp {
                have.push_str(t);
                return;
            }
        }
        self.items.push((chp.clone(), item));
    }
}

impl Reader {
    pub(crate) fn document(mut self) -> Document {
        let mut doc = Document {
            default_run: RunProps {
                font: (self.styles.default_font)
                    .and_then(|f| self.fonts.get(usize::from(f)).cloned()),
                // §2.6.1 CHP default hps = 20 (10 pt)
                size: Some(HalfPoints(20)),
                ..RunProps::default()
            },
            // ECMA-376 Part 1, §17.15.1.21 compat: laid out as older files are.
            compat_mode: Some(0),
            ..Document::default()
        };
        let chars = std::mem::take(&mut self.chars);
        let main = self.main.min(chars.len());
        let mut ends = std::mem::take(&mut self.sections);
        if ends.is_empty() {
            ends.push((u32::MAX, Section::default()));
        }
        self.notes(&chars, &mut doc);
        let mut from = 0;
        for (end, section) in ends {
            let to = (end as usize).min(main);
            if to <= from {
                continue;
            }
            doc.sections.push(Section {
                blocks: self.story(&chars, from..to),
                ..section
            });
            from = to;
        }
        if from < main {
            let blocks = self.story(&chars, from..main);
            match doc.sections.last_mut() {
                Some(s) => s.blocks.extend(blocks),
                None => doc.sections.push(Section {
                    blocks,
                    ..Section::default()
                }),
            }
        }
        if doc.sections.is_empty() {
            doc.sections.push(Section::default());
        }
        self.headers(&chars, &mut doc);
        doc
    }

    /// The paragraphs and tables of the characters `at`.
    pub(crate) fn story(&mut self, chars: &[(u16, u32)], at: Range<usize>) -> Vec<Block> {
        let mut out = Vec::new();
        let mut from = at.start;
        // Field nesting: true while inside a field code (before the separator).
        let mut fields: Vec<bool> = Vec::new();
        while from < at.end {
            // The properties of a paragraph are those of its mark.
            let end = (chars[from..at.end].iter())
                .position(|&(c, fc)| match c {
                    0x0D | 0x07 => true,
                    // A page break, or the end of the section.
                    0x0C => self.ends_paragraph(fc) || chars.get(at.end - 1) == Some(&(c, fc)),
                    _ => false,
                })
                .map_or(at.end, |k| from + k + 1);
            out.push(self.paragraph(chars, from..end, end == at.end, &mut fields));
            from = end;
        }
        doc_table::blocks(out)
    }

    /// Whether the run of paragraph properties at `fc` ends right after it.
    fn ends_paragraph(&self, fc: u32) -> bool {
        find_run(&self.papx, fc).is_some_and(|i| self.papx[i].end <= fc + 2)
    }

    /// One paragraph, its mark being the last of the characters `at`; `last`: of its story.
    fn paragraph(
        &mut self,
        chars: &[(u16, u32)],
        at: Range<usize>,
        last: bool,
        fields: &mut Vec<bool>,
    ) -> Par {
        let (mark, mark_fc) = chars[at.end - 1];
        let marked = matches!(mark, 0x0D | 0x07 | 0x0C);
        let look = self.para_props(mark_fc);
        let mut line = Line::default();
        if let Some(l) = look.label {
            let chp = Chp {
                props: l.props,
                ..Chp::default()
            };
            if !l.text.is_empty() {
                line.push(&chp, RunContent::Text(l.text));
            }
            match l.follow {
                0 => line.push(&chp, RunContent::Tab),
                1 => line.push(&chp, RunContent::Text(" ".into())),
                _ => {}
            }
        }
        let end = if marked { at.end - 1 } else { at.end };
        let mut i = at.start;
        while i < end {
            let (c, fc) = chars[i];
            let mark = self.marks.get(&i).cloned();
            let before = self.before.remove(&i);
            i += 1;
            match c {
                // §2.8.25 field begin / separator / end
                0x13 => fields.push(true),
                0x14 => {
                    if let Some(f) = fields.last_mut() {
                        *f = false;
                    }
                }
                0x15 => {
                    fields.pop();
                }
                _ if fields.last().copied().unwrap_or(false) => {}
                _ => {
                    let chp = self.chp_at(fc, &look.chp, &mut line);
                    for item in before.into_iter().flatten() {
                        line.push(&chp, item);
                    }
                    if let Some(item) = mark {
                        line.push(&chp, item);
                        continue;
                    }
                    // A character outside the first plane takes two places.
                    let next = chars.get(i).filter(|_| i < end).map_or(0, |n| n.0);
                    let pair = matches!(c, 0xD800..=0xDBFF) && matches!(next, 0xDC00..=0xDFFF);
                    i += usize::from(pair);
                    if chp.vanish {
                        continue;
                    }
                    if let Some(item) = content(c, pair.then_some(next)) {
                        line.push(&chp, item);
                    }
                }
            }
        }
        // A page break that ends its paragraph.
        if mark == 0x0C && !last {
            let chp = self.chp_at(mark_fc, &look.chp, &mut line);
            line.push(&chp, RunContent::PageBreak);
        }
        let end = match (look.end, look.row) {
            _ if look.depth == 0 => End::Paragraph,
            (Mark::Row, Some(row)) => End::Row(row),
            (Mark::Cell, _) => End::Cell,
            // A mark of a cell of an outer table is U+0007.
            _ if mark == 0x07 => End::Cell,
            _ => End::Paragraph,
        };
        Par {
            para: make_paragraph(look.props, &line.items),
            depth: look.depth,
            end,
        }
    }

    /// The character properties at `fc`; `line` remembers those of the run.
    fn chp_at(&mut self, fc: u32, para: &RunProps, line: &mut Line) -> Chp {
        if let Some((at, chp)) = &line.run {
            if at.contains(&fc) {
                return chp.clone();
            }
        }
        let chp = self.run_props(fc, para);
        if let Some(i) = find_run(&self.chpx, fc) {
            line.run = Some((self.chpx[i].start..self.chpx[i].end, chp.clone()));
        }
        chp
    }
}

/// What a character is in a run; `low`: the second half of a surrogate pair.
fn content(c: u16, low: Option<u16>) -> Option<RunContent> {
    Some(match c {
        0x09 => RunContent::Tab,
        0x0B => RunContent::LineBreak,
        0x0C => RunContent::PageBreak,
        // non-breaking hyphen
        0x1E => RunContent::Text("\u{2011}".into()),
        // optional hyphen (§17.3.3.29 softHyphen)
        0x1F => RunContent::SoftHyphen,
        // §2.6.1 sprmCFSpec: the number of the note in its own text
        0x02 => RunContent::NoteMark,
        // objects, annotations
        0x00..=0x1F => return None,
        _ => {
            let units = [c, low.unwrap_or(0)];
            let n = if low.is_some() { 2 } else { 1 };
            RunContent::Text(String::from_utf16_lossy(&units[..n]))
        }
    })
}
