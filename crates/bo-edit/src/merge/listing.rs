//! The merge rules of a document as the editor lists them (DOC-MERGE-001): SKIPIF, NEXTIF,
//! NEXT, SET and ASK show nothing in the text (ECMA-376 Part 1, §17.16.5), so the editor marks
//! where they are, shows what they say and removes them one by one.

use crate::fields::{field_kind, para_fields};
use crate::{para, EditError, Result, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};

/// Rules of the Rules menu (FILLIN, IF, MERGEREC and MERGESEQ show a result).
const RULES: [&str; 9] = [
    "SKIPIF", "NEXTIF", "NEXT", "SET", "ASK", "IF", "FILLIN", "MERGEREC", "MERGESEQ",
];
/// Rules without any result in the text.
const SILENT: usize = 5;

/// A merge rule of the main text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleItem {
    /// Body paragraph id.
    pub para: usize,
    /// Its place in the paragraph's index text.
    pub at: usize,
    /// Which field of the paragraph it is.
    pub nth: usize,
    /// Field kind (`SKIPIF`).
    pub kind: String,
    /// The whole instruction, nested merge fields as `«Name»`.
    pub code: String,
    /// It shows nothing in the text.
    pub hidden: bool,
}

/// Instruction of the field in `atoms`, its nested MERGEFIELDs shown as `«Name»`.
fn code_of(atoms: &[para::Atom], instr: &str) -> String {
    use crate::fields::{field_args, mark_of, Mark};
    let mut out = String::new();
    // Text of the open nested fields; the outer instruction is the first entry.
    let mut nested: Vec<(String, bool)> = Vec::new();
    for (_, c) in atoms {
        match mark_of(c) {
            Some(Mark::Begin) => nested.push((String::new(), false)),
            Some(Mark::Instr(t)) => match nested.last_mut() {
                Some(top) if !top.1 => top.0.push_str(&t),
                _ => {}
            },
            Some(Mark::Separate) => {
                if let Some(top) = nested.last_mut() {
                    top.1 = true;
                }
            }
            Some(Mark::End) => {
                let Some((text, _)) = nested.pop() else {
                    continue;
                };
                match nested.last_mut() {
                    Some(outer) if !outer.1 => {
                        let args = field_args(&text);
                        let shown = match args.get(1) {
                            Some(name) if field_kind(&text) == "MERGEFIELD" => {
                                format!("«{}»", name.trim_matches('"'))
                            }
                            _ => format!("{{{}}}", text.trim()),
                        };
                        outer.0.push_str(&shown);
                    }
                    Some(_) => {}
                    None => out = text,
                }
            }
            None => {
                if let bo_model::RunContent::Field { instr: inner, .. } = c {
                    if let Some(outer) = nested.last_mut().filter(|o| !o.1) {
                        let args = field_args(inner);
                        outer.0.push_str(&match args.get(1) {
                            Some(name) if field_kind(inner) == "MERGEFIELD" => {
                                format!("«{}»", name.trim_matches('"'))
                            }
                            _ => format!("{{{}}}", inner.trim()),
                        });
                    }
                }
            }
        }
    }
    let text = if out.is_empty() { instr } else { &out };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Session {
    /// The merge rules of the main text, in document order.
    pub fn merge_rules(&self) -> Vec<RuleItem> {
        let mut out = Vec::new();
        for (id, path) in body_paragraphs(self.doc()).iter().enumerate() {
            let Some(p) = para_at(self.doc(), path) else {
                continue;
            };
            let field = |c: &bo_model::RunContent| match c {
                bo_model::RunContent::Field { .. } => true,
                bo_model::RunContent::Opaque(raw) => raw.xml.contains("fldChar"),
                _ => false,
            };
            if !p.runs.iter().flat_map(|r| &r.content).any(field) {
                continue;
            }
            let atoms = para::flatten(p);
            for (nth, (instr, first, last)) in para_fields(&atoms).into_iter().enumerate() {
                let kind = field_kind(&instr);
                let Some(k) = RULES.iter().position(|r| *r == kind) else {
                    continue;
                };
                out.push(RuleItem {
                    para: id,
                    at: para::len(&atoms[..first]),
                    nth,
                    code: code_of(&atoms[first..=last], &instr),
                    kind,
                    hidden: k < SILENT,
                });
            }
        }
        out
    }

    /// Remove the rule that is field `nth` of paragraph `para` (one undo step).
    pub fn remove_merge_rule(&mut self, para: usize, nth: usize) -> Result<Selection> {
        let known = self
            .merge_rules()
            .into_iter()
            .find(|r| r.para == para && r.nth == nth)
            .ok_or(EditError::BadPath)?;
        self.edit(|tx, _| {
            let (path, p, mut atoms) = tx.atoms(para)?;
            let (_, first, last) = para_fields(&atoms)
                .into_iter()
                .nth(nth)
                .ok_or(EditError::BadPath)?;
            atoms.drain(first..=last);
            tx.replace_para(&path, para::with_atoms(&p, atoms))?;
            Ok(Selection::caret(crate::Pos::new(para, known.at)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::rules::MergeRule;
    use bo_model::{Block, Document, Paragraph, Section};

    #[test]
    fn silent_rules_are_listed_and_removed() {
        let p = Paragraph {
            runs: para::rebuild(vec![(
                bo_model::RunProps::default(),
                bo_model::RunContent::Text("Dear".into()),
            )]),
            ..Paragraph::default()
        };
        let doc = Document {
            sections: vec![Section {
                blocks: vec![Block::Paragraph(p)],
                ..Section::default()
            }],
            ..Document::default()
        };
        let mut s = Session::new(doc);
        s.set_selection(Selection::caret(crate::Pos::new(0, 4)));
        for r in [
            MergeRule::SkipIf {
                field: "City name".into(),
                op: "=".into(),
                value: "Hue".into(),
            },
            MergeRule::Next,
            MergeRule::MergeSeq,
        ] {
            let (parts, shown) = r.parts().unwrap();
            s.insert_merge_rule(&parts, &shown).unwrap();
        }
        let rules = s.merge_rules();
        let seen: Vec<_> = rules
            .iter()
            .map(|r| (r.code.as_str(), r.at, r.hidden))
            .collect();
        assert_eq!(
            seen,
            [
                ("SKIPIF «City name» = \"Hue\"", 4, true),
                ("NEXT", 4, true),
                ("MERGESEQ", 4, false)
            ]
        );
        let before = s.doc().clone();
        s.remove_merge_rule(0, 0).unwrap();
        let left: Vec<_> = s.merge_rules().into_iter().map(|r| r.kind).collect();
        assert_eq!(left, ["NEXT", "MERGESEQ"]);
        assert_eq!(s.para_text(0).unwrap(), "Dear1");
        // Text typed where the silent rules are goes after them.
        s.set_selection(Selection::caret(crate::Pos::new(0, 4)));
        s.insert_text("!").unwrap();
        assert_eq!(s.para_text(0).unwrap(), "Dear!1");
        assert_eq!(s.merge_rules()[0].at, 4);
        s.undo();
        s.undo();
        assert_eq!(*s.doc(), before);
        assert!(s.remove_merge_rule(0, 9).is_err());
    }
}
