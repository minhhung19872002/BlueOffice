//! References › Insert Caption: a paragraph of the Caption style with a number from a SEQ field
//! (ECMA-376 Part 1, §17.16.5.56), above or below the item it names, and the number format of
//! a label's captions.

use crate::fields::{self, field_args, field_kind};
use crate::ops::Op;
use crate::para;
use crate::{para_len, path_of, split_path, EditError, Pos, Result, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{Block, Document, ParaProps, Paragraph, Run, RunContent, RunProps};
use serde::{Deserialize, Serialize};

/// Number formats of captions: general formatting switches (§17.16.4.3.1).
const FORMATS: [&str; 5] = ["ARABIC", "alphabetic", "ALPHABETIC", "roman", "ROMAN"];

/// The choices of the Caption dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptionSpec {
    /// Label before the number (`Figure`).
    pub label: String,
    /// What follows the number, as typed.
    pub text: String,
    /// Above the item (the caret's paragraph or table) instead of below it.
    pub above: bool,
    /// Only the number, without the label.
    pub exclude_label: bool,
    /// Number format ([`FORMATS`]) of all captions with this label; absent: as they are.
    pub format: Option<String>,
}

/// A kind of caption the document has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionSeq {
    /// SEQ identifier (the label's words joined by `_`).
    pub seq: String,
    /// The number a caption at the caret would get.
    pub next: i64,
    /// Number format of its captions ([`FORMATS`]).
    pub format: String,
}

/// The sequence of a label: a SEQ identifier is one word.
fn sequence(label: &str) -> String {
    label.split_whitespace().collect::<Vec<_>>().join("_")
}

/// The number format of the captions of sequence `seq`, when it has any.
fn format_of(doc: &Document, seq: &str) -> Option<String> {
    body_paragraphs(doc).iter().find_map(|path| {
        let p = para_at(doc, path)?;
        p.runs.iter().flat_map(|r| &r.content).find_map(|c| {
            let RunContent::Field { instr, .. } = c else {
                return None;
            };
            in_sequence(instr, seq).then(|| format_in(instr).to_owned())
        })
    })
}

fn in_sequence(instr: &str, seq: &str) -> bool {
    field_kind(instr) == "SEQ"
        && field_args(instr)
            .get(1)
            .is_some_and(|a| a.eq_ignore_ascii_case(seq))
}

/// The number format an instruction asks for.
fn format_in(instr: &str) -> &'static str {
    let args = field_args(instr);
    args.iter()
        .position(|a| a == "\\*")
        .and_then(|i| args.get(i + 1))
        .and_then(|f| FORMATS.iter().find(|x| *x == f))
        .unwrap_or(&FORMATS[0])
}

impl Session {
    /// The kinds of captions in the document, for the Caption dialog.
    #[must_use]
    pub fn caption_seqs(&self) -> Vec<CaptionSeq> {
        let doc = self.doc();
        let at = self.selection.ordered().1.para;
        let mut out: Vec<CaptionSeq> = Vec::new();
        for path in body_paragraphs(doc) {
            let Some(p) = para_at(doc, &path) else {
                continue;
            };
            for c in p.runs.iter().flat_map(|r| &r.content) {
                let RunContent::Field { instr, .. } = c else {
                    continue;
                };
                let args = field_args(instr);
                let Some(seq) = args.get(1).filter(|_| field_kind(instr) == "SEQ") else {
                    continue;
                };
                if out.iter().all(|s| !s.seq.eq_ignore_ascii_case(seq)) {
                    out.push(CaptionSeq {
                        seq: seq.clone(),
                        next: fields::next_seq(doc, seq, at),
                        format: format_in(instr).to_owned(),
                    });
                }
            }
        }
        out
    }

    /// Insert a caption as `spec` says, in one undo step: a paragraph above or below that of the
    /// caret (the whole table, when the caret is in one). The caret goes to its end.
    pub fn insert_caption_with(&mut self, spec: &CaptionSpec) -> Result<Selection> {
        let label = spec.label.trim();
        if label.is_empty() || label.contains(['"', '\\']) {
            return Err(EditError::Unsupported("caption label".into()));
        }
        let seq = sequence(label);
        let format = spec
            .format
            .clone()
            .filter(|f| FORMATS.contains(&f.as_str()))
            .or_else(|| format_of(&self.doc, &seq))
            .unwrap_or_else(|| FORMATS[0].into());
        let at = self.selection.ordered().1;
        let before = fields::next_seq(&self.doc, &seq, at.para);
        let instr = format!("SEQ {seq} \\* {format}");
        let mut runs = Vec::new();
        if !spec.exclude_label {
            runs.push(Run::text(format!("{label} "), RunProps::default()));
        }
        runs.push(Run {
            props: RunProps::default(),
            content: vec![RunContent::Field {
                cached: fields::format_seq(before, &instr),
                instr,
                locked: false,
                codes: false,
            }],
        });
        if !spec.text.trim().is_empty() {
            runs.push(Run::text(spec.text.trim_end(), RunProps::default()));
        }
        // Aligned like the picture it belongs to; a table's caption starts at the margin.
        let align = {
            let path = crate::path_by_id(&self.doc, at.para)?;
            (path.len() == 2)
                .then(|| para_at(&self.doc, &path).and_then(|p| p.props.align))
                .flatten()
        };
        let mut cap = Paragraph::new(
            ParaProps {
                style: Some("Caption".into()),
                align,
                // A caption stays with the item below it.
                keep_next: spec.above.then_some(true),
                ..ParaProps::default()
            },
            runs,
        );
        let color = crate::design::accent_color(&self.doc, "text2");
        let need =
            fields::ensure_styles(&self.doc.styles, &["Caption".to_owned()]).map(|mut new| {
                if let Some(s) = new.styles.last_mut() {
                    s.rpr.color = Some(color.color);
                    s.rpr.theme_color = color.theme;
                }
                new
            });
        self.edit(|tx, _| {
            if let Some(new) = need {
                tx.push(Op::Styles {
                    old: Box::new(tx.doc.styles.clone()),
                    new: Box::new(new),
                })?;
            }
            let path = path_of(tx.doc, &tx.paths(), at.para)?;
            // In a table: the caption belongs to the whole table.
            let (prefix, index) = split_path(path.get(..2).unwrap_or(&path));
            tx.new_mark(&mut cap.props);
            cap.runs = para::rebuild(tx.mark_new(&[], 0, para::flatten(&cap)));
            let len = para_len(&cap);
            let index = index + usize::from(!spec.above);
            // An item stays with the caption below it.
            if !spec.above && path.len() == 2 {
                let (path, mut item, _) = tx.atoms(at.para)?;
                item.props.keep_next = Some(true);
                tx.replace_para(&path, item)?;
            }
            tx.insert_blocks(prefix.clone(), index, vec![Block::Paragraph(cap)])?;
            // The captions after it count on, all in the same format.
            tx.renumber(&seq, &format)?;
            let mut here = prefix;
            here.push(index);
            let para = tx.paths().iter().position(|p| *p == here);
            Ok(Selection::caret(Pos::new(para.unwrap_or(0), len)))
        })
    }
}

impl crate::Tx<'_> {
    /// Number the fields of sequence `seq` again, in `format`. A sequence with switches of its own
    /// (`\\r`, `\\c`, `\\s`, `\\h`) is left to Update Fields.
    fn renumber(&mut self, seq: &str, format: &str) -> Result<()> {
        let mut n = 0;
        for pid in 0..self.paths().len() {
            let (path, p, mut atoms) = self.atoms(pid)?;
            let mut changed = false;
            for (_, c) in &mut atoms {
                let RunContent::Field {
                    instr,
                    cached,
                    locked,
                    ..
                } = c
                else {
                    continue;
                };
                if !in_sequence(instr, seq) {
                    continue;
                }
                let plain = field_args(instr)
                    .iter()
                    .skip(2)
                    .all(|a| !a.starts_with('\\') || a == "\\*");
                if !plain {
                    return Ok(());
                }
                n += 1;
                if *locked {
                    continue;
                }
                let new = if format_in(instr) == format {
                    instr.clone()
                } else {
                    format!("SEQ {seq} \\* {format}")
                };
                let number = fields::format_seq(n, &new);
                changed |= new != *instr || number != *cached;
                (*instr, *cached) = (new, number);
            }
            if changed {
                self.replace_para(&path, para::with_atoms(&p, atoms))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::{Cell, Row, Section, Table};

    fn para(text: &str) -> Block {
        Block::Paragraph(Paragraph::new(
            ParaProps::default(),
            vec![Run::text(text, RunProps::default())],
        ))
    }

    fn session(blocks: Vec<Block>) -> Session {
        Session::new(Document {
            sections: vec![Section::new(blocks)],
            ..Document::default()
        })
    }

    fn spec(label: &str, text: &str) -> CaptionSpec {
        CaptionSpec {
            label: label.into(),
            text: text.into(),
            ..CaptionSpec::default()
        }
    }

    /// Paragraph texts with the results of their fields.
    fn shown(s: &Session) -> Vec<String> {
        body_paragraphs(s.doc())
            .iter()
            .filter_map(|p| para_at(s.doc(), p))
            .map(Paragraph::plain_text)
            .collect()
    }

    /// Measured beside the reference word processor: aligned like its picture, 9 pt italic in
    /// the theme's text colour, and the picture stays with the caption below it.
    #[test]
    fn a_caption_is_aligned_like_its_item() {
        let mut item = Paragraph::new(
            ParaProps::default(),
            vec![Run::text("item", RunProps::default())],
        );
        item.props.align = Some(bo_model::Alignment::Center);
        let mut s = session(vec![Block::Paragraph(item), para("b")]);
        s.insert_caption_with(&spec("Figure", " Map")).unwrap();
        let props = |s: &Session, i: usize| {
            let p = &body_paragraphs(s.doc())[i];
            para_at(s.doc(), p).unwrap().props.clone()
        };
        assert_eq!(props(&s, 0).keep_next, Some(true));
        assert_eq!(props(&s, 1).align, Some(bo_model::Alignment::Center));
        let style = s.doc().styles.styles.iter().find(|x| x.id == "Caption");
        let run = &style.unwrap().rpr;
        assert_eq!(run.size, Some(bo_model::HalfPoints(18)));
        assert_eq!(run.theme_color.as_ref().unwrap().name, "text2");
        s.set_selection(Selection::caret(Pos::new(2, 0)));
        s.insert_caption_with(&spec("Figure", " b")).unwrap();
        assert_eq!(props(&s, 3).align, None);
    }

    #[test]
    fn captions_above_and_below_count_on_in_one_format() {
        let mut s = session(vec![para("a"), para("b")]);
        s.set_selection(Selection::caret(Pos::new(1, 0)));
        s.insert_caption_with(&spec("Phu luc", ". Two")).unwrap();
        assert_eq!(shown(&s), ["a", "b", "Phu luc 1. Two"]);
        s.set_selection(Selection::caret(Pos::new(0, 0)));
        s.insert_caption_with(&CaptionSpec {
            above: true,
            format: Some("ROMAN".into()),
            ..spec("Phu luc", "")
        })
        .unwrap();
        assert_eq!(shown(&s), ["Phu luc I", "a", "b", "Phu luc II. Two"]);
        assert_eq!(s.selection().focus.para, 0);
        assert_eq!(
            s.caption_seqs(),
            [CaptionSeq {
                seq: "Phu_luc".into(),
                next: 2,
                format: "ROMAN".into()
            }]
        );
        // One step each.
        assert!(s.undo());
        assert_eq!(shown(&s), ["a", "b", "Phu luc 1. Two"]);
        assert!(s.insert_caption_with(&spec(" ", "")).is_err());
    }

    #[test]
    fn a_caption_in_a_table_goes_beside_the_table() {
        let table = Table {
            rows: vec![Row {
                cells: vec![Cell {
                    blocks: vec![para("cell")],
                    ..Cell::default()
                }],
                ..Row::default()
            }],
            ..Table::default()
        };
        let mut s = session(vec![para("before"), Block::Table(table), para("after")]);
        s.set_selection(Selection::caret(Pos::new(1, 0)));
        s.insert_caption_with(&CaptionSpec {
            exclude_label: true,
            ..spec("Table", " x")
        })
        .unwrap();
        assert_eq!(shown(&s), ["before", "cell", "1 x", "after"]);
        assert_eq!(s.selection().focus.para, 2);
    }
}
