//! The text of a `.doc` as paragraphs and tables: the main document section by section and the
//! stories after it ([MS-DOC] §2.3.1 the parts of a document, §2.4 text).

use crate::doc::{fcl, find_run, make_paragraph, Reader};
use crate::doc_fields::Line;
use crate::doc_format::{Chp, Mark};
use crate::doc_lost::DocLost;
use crate::doc_objects::picture_of;
use crate::doc_section::{settings, SectionLook};
use crate::doc_table::{self, End, Par};
use bo_model::{Block, Document, HalfPoints, RunContent, RunProps, Section};
use std::ops::Range;

impl Reader {
    pub(crate) fn document(&mut self) -> Document {
        // §2.4.6.6 what text without a style has
        let [font, font_east_asia, font_h_ansi, font_cs] = (self.styles.default_fonts)
            .map(|f| f.and_then(|f| self.fonts.get(usize::from(f)).cloned()));
        let mut doc = Document {
            default_run: RunProps {
                font_h_ansi: font_h_ansi.filter(|f| font.as_ref() != Some(f)),
                font,
                font_east_asia,
                font_cs,
                // §2.6.1 CHP default hps = 20 (10 pt)
                size: Some(HalfPoints(20)),
                ..RunProps::default()
            },
            // [MS-DOCX] §2.3.1 compatibilityMode: what Word gives a `.doc` it saves as `.docx`.
            compat_mode: Some(11),
            numbering: self.lists.numbering(&self.fonts, &self.styles),
            styles: self.styles.sheet(&self.fonts, &self.lists),
            ..Document::default()
        };
        let chars = std::mem::take(&mut self.chars);
        let main = self.main.min(chars.len());
        let mut ends = std::mem::take(&mut self.sections);
        if ends.is_empty() {
            ends.push(SectionLook {
                end: u32::MAX,
                section: Section::default(),
                change: None,
            });
        }
        self.field_locks();
        self.bookmarks();
        self.comments(&chars, &mut doc);
        self.notes(&chars, &mut doc);
        let mut from = 0;
        for look in ends {
            let to = (look.end as usize).min(main);
            if to <= from {
                continue;
            }
            // §17.13.5.32 sectPrChange
            let change =
                (look.change).map(|(who, old)| Box::new(old.change_snapshot(self.revision(who))));
            doc.sections.push(Section {
                blocks: self.story(&chars, from..to),
                change,
                ..look.section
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
        settings(self.part(fcl::DOP), &mut doc);
        self.headers(&chars, &mut doc);
        doc.media = std::mem::take(&mut self.pictures);
        doc
    }

    /// The paragraphs and tables of the characters `at`.
    pub(crate) fn story(&mut self, chars: &[(u16, u32)], at: Range<usize>) -> Vec<Block> {
        let mut out = Vec::new();
        let mut from = at.start;
        let mut line = Line::default();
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
            out.push(self.paragraph(chars, from..end, end == at.end, &mut line));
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
        line: &mut Line,
    ) -> Par {
        let (mark, mark_fc) = chars[at.end - 1];
        let marked = matches!(mark, 0x0D | 0x07 | 0x0C);
        let mut look = self.para_props(mark_fc);
        line.run = None;
        let end = if marked { at.end - 1 } else { at.end };
        let mut i = at.start;
        while i < end {
            let (c, fc) = chars[i];
            let mut chp = self.chp_at(fc, &look.chp, line);
            for item in self.before.remove(&i).into_iter().flatten() {
                line.flush();
                line.push(&chp, item);
            }
            let mark = self.marks.get(&i).cloned();
            i += 1;
            // A character outside the first plane takes two places.
            let next = chars.get(i).filter(|_| i < end).map_or(0, |n| n.0);
            let pair = matches!(c, 0xD800..=0xDBFF) && matches!(next, 0xDC00..=0xDFFF);
            i += usize::from(pair);
            match c {
                // §2.8.25 field begin / separator / end
                0x13 => line.begin(&chp),
                0x14 => line.separate(&chp),
                0x15 => line.end(&chp, self.locked.contains(&(i - 1))),
                _ if line.in_code() => match content(c, pair.then_some(next)) {
                    Some(RunContent::Text(t)) => line.code(&t),
                    Some(RunContent::Tab) => line.code("\t"),
                    _ if c == 0x01 => line.form(self.form_data(&chp)),
                    _ if c == 0x08 => line.shape(self.beside(chars, i - 1)),
                    _ => {}
                },
                _ if c == 0x08 && line.in_shape() => line.shape(self.beside(chars, i - 1)),
                _ if c == 0x01 && line.in_shape() && line.has_shape() => {}
                _ => {
                    let item = match mark {
                        None if c == 0x01 => self.picture(&chp),
                        None if c == 0x08 => self.beside(chars, i - 1),
                        None if c == 0x28 => Some(self.symbol(&mut chp)),
                        None => content(c, pair.then_some(next)),
                        mark => mark,
                    };
                    if let Some(item) = item {
                        line.push(&chp, item);
                    }
                }
            }
        }
        if marked {
            // What stands before the mark; a page break that ends its paragraph.
            let chp = self.chp_at(mark_fc, &look.chp, line);
            for item in self.before.remove(&end).into_iter().flatten() {
                line.push(&chp, item);
            }
            // §17.13.5.15 del, §17.13.5.19 ins of the mark itself
            look.props.mark_ins.clone_from(&chp.props.ins);
            look.props.mark_del.clone_from(&chp.props.del);
            // §17.3.1.29 rPr of the mark
            let mut own = chp.props.without_revisions();
            look.props.mark_lang = own.lang.take();
            look.props.mark_no_proof = own.no_proof.take();
            if own != RunProps::default() {
                look.props.mark_run = Some(Box::new(own));
            }
            if mark == 0x0C && !last {
                line.push(&chp, RunContent::PageBreak);
            }
        }
        let mut items = line.take(last);
        for (from, code, id) in std::mem::take(&mut line.objects) {
            let shown = from.and_then(|from| items.get_mut(from..));
            match shown.and_then(|s| s.iter_mut().find_map(|i| picture_of(&mut i.1))) {
                Some(image) => self.show(image, &code, id),
                None => {
                    self.unread.insert(DocLost::Objects);
                }
            }
        }
        let end = match (look.end, look.row) {
            _ if look.depth == 0 => End::Paragraph,
            (Mark::Row, Some(mut row)) => {
                // §17.13.5.17 ins, §17.13.5.12 del: the mark of the row has them.
                row.changes = [look.props.mark_ins.take(), look.props.mark_del.take()];
                End::Row(row)
            }
            (Mark::Cell, _) => End::Cell,
            // A mark of a cell of an outer table is U+0007.
            _ if mark == 0x07 => End::Cell,
            _ => End::Paragraph,
        };
        Par {
            para: make_paragraph(look.props, &items),
            depth: look.depth,
            end,
        }
    }

    /// §2.6.1 sprmCSymbol: the character of a symbol font U+0028 stands for, or itself.
    fn symbol(&self, chp: &mut Chp) -> RunContent {
        let symbol = chp.symbol.and_then(|(font, c)| {
            let c = char::from_u32(c.into())?;
            Some((self.fonts.get(usize::from(font))?.clone(), c))
        });
        let Some((font, c)) = symbol else {
            return RunContent::Text("(".into());
        };
        chp.props.font = Some(font);
        chp.props.font_h_ansi = None;
        RunContent::Text(c.into())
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
        // §17.3.3.1 br of the type column
        0x0E => RunContent::ColumnBreak,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_are_told_apart() {
        assert!(matches!(content(0x0B, None), Some(RunContent::LineBreak)));
        assert!(matches!(content(0x0C, None), Some(RunContent::PageBreak)));
        assert!(matches!(content(0x0E, None), Some(RunContent::ColumnBreak)));
        assert!(content(0x01, None).is_none());
    }
}
