//! Cross-references (References › Cross-reference): what can be referred to and the REF,
//! PAGEREF and NOTEREF fields that do (ECMA-376 Part 1, §17.16.5.51, §17.16.5.45, §17.16.5.41).
use crate::fields::{
    bookmark_marks, bookmark_xml, bookmarks, display_text, field_args, field_kind, max_bookmark_id,
    note_marks, outline_level,
};
use crate::list_text::list_texts;
use crate::para::{self, Atom};
use crate::{para_clone, path_of, EditError, Result, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{fingerprint, Document, Paragraph, RunContent, RunProps};
use serde::{Deserialize, Serialize};

/// A cross-reference target for the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefTarget {
    /// Bookmark name, or `caption:<paragraph id>`, `para:<paragraph id>` (a heading or a
    /// numbered paragraph), `footnote:<id>`, `endnote:<id>`.
    pub id: String,
    /// Text shown in the cross-reference dialog.
    pub label: String,
    /// `bookmark`, `heading`, `numbered`, `caption`, `footnote`, `endnote`.
    pub kind: &'static str,
    /// The label of a caption ("Figure").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<String>,
    /// Level of a heading or a list item, from 0 (the dialog indents by it).
    #[serde(skip_serializing_if = "is_zero")]
    pub level: u8,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// What a cross-reference shows of its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RefPart {
    /// The heading, bookmark or paragraph text; the entire caption.
    Text,
    /// Label and number of a caption.
    LabelNumber,
    /// A caption without label and number.
    CaptionText,
    /// The page number.
    Page,
    /// The paragraph number as it reads from the place of the reference (`\r`).
    Number,
    /// The paragraph number alone (`\n`).
    NumberNoContext,
    /// The paragraph number with all those above it (`\w`).
    NumberFull,
    /// "above" or "below" (`\p`).
    Position,
    /// The mark of a note.
    Note,
    /// The mark of a note, formatted as one (`\f`).
    NoteFormatted,
}

fn yes() -> bool {
    true
}

/// A cross-reference to insert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrossRef {
    /// Target id ([`RefTarget::id`]).
    pub target: String,
    /// Insert the target's page number instead of its text (without `part`).
    #[serde(default)]
    pub page: bool,
    /// What to show; left out: label and number of a caption, else the text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<RefPart>,
    /// A click goes to the target (`\h`).
    #[serde(default = "yes")]
    pub link: bool,
    /// Add "above" or "below" to a number.
    #[serde(default)]
    pub position: bool,
}

/// Bookmarks (user-visible ones), headings, numbered paragraphs, captions and notes that can
/// be cross-referenced, each kind in document order.
pub fn ref_targets(doc: &Document) -> Vec<RefTarget> {
    let target = |id: String, label: String, kind| RefTarget {
        id,
        label,
        kind,
        seq: None,
        level: 0,
    };
    let mut out: Vec<RefTarget> = bookmarks(doc)
        .into_iter()
        .filter(|b| !b.name.starts_with('_'))
        .map(|b| target(b.name.clone(), b.name, "bookmark"))
        .collect();
    let numbers = list_texts(doc);
    for (pid, path) in body_paragraphs(doc).iter().enumerate() {
        let Some(p) = para_at(doc, path) else {
            continue;
        };
        let atoms = para::flatten(p);
        let text = display_text(&atoms).trim().to_owned();
        if let Some(i) = seq_at(&atoms) {
            let seq = display_text(&atoms[..i]).trim().to_owned();
            out.push(RefTarget {
                seq: Some(if seq.is_empty() {
                    seq_name(&atoms[i])
                } else {
                    seq
                }),
                ..target(format!("caption:{pid}"), text, "caption")
            });
            continue;
        }
        let number = numbers.get(pid).and_then(Option::as_ref);
        let heading = outline_level(doc, p).filter(|_| !text.is_empty());
        if heading.is_none() && number.is_none() {
            continue;
        }
        let label = match number {
            Some(n) => format!("{} {text}", n.label),
            None => text,
        };
        if let Some(level) = heading {
            out.push(RefTarget {
                level,
                ..target(format!("para:{pid}"), label.clone(), "heading")
            });
        }
        if let Some(n) = number {
            out.push(RefTarget {
                level: n.level(),
                ..target(format!("para:{pid}"), label, "numbered")
            });
        }
    }
    out
}

fn seq_at(atoms: &[Atom]) -> Option<usize> {
    atoms.iter().position(
        |(_, c)| matches!(c, RunContent::Field { instr, .. } if field_kind(instr) == "SEQ"),
    )
}

/// The sequence a SEQ field counts in.
fn seq_name(atom: &Atom) -> String {
    match &atom.1 {
        RunContent::Field { instr, .. } => field_args(instr).get(1).cloned().unwrap_or_default(),
        _ => String::new(),
    }
}

/// Wrap the label and number of a caption paragraph (up to its SEQ field; without one the
/// whole paragraph) in a `_Ref` bookmark; returns the new atoms and the bookmark name.
pub(crate) fn bookmark_caption(doc: &Document, p: &Paragraph, salt: usize) -> (Vec<Atom>, String) {
    let atoms = para::flatten(p);
    let end = seq_at(&atoms).map_or(atoms.len(), |i| i + 1);
    bookmark_atoms(doc, atoms, 0, end, salt)
}

/// Wrap `atoms[from..to]` in a hidden bookmark, or find the one that is there already.
fn bookmark_atoms(
    doc: &Document,
    mut atoms: Vec<Atom>,
    from: usize,
    to: usize,
    salt: usize,
) -> (Vec<Atom>, String) {
    let content = |a: usize, b: usize, atoms: &[Atom]| {
        (a..b)
            .filter(|&i| !matches!(atoms[i].1, RunContent::Markup(_)))
            .collect::<Vec<_>>()
    };
    let wanted = content(from, to, &atoms);
    let marks = bookmark_marks(&atoms);
    for (start, name, id) in &marks {
        let Some(name) = name.as_ref().filter(|n| n.starts_with("_Ref")) else {
            continue;
        };
        let end = (marks.iter()).find(|(i, n, end)| i > start && n.is_none() && end == id);
        if end.is_some_and(|(end, ..)| content(*start, *end, &atoms) == wanted) {
            return (atoms.clone(), name.clone());
        }
    }
    let names: Vec<String> = bookmarks(doc).into_iter().map(|b| b.name).collect();
    let mut h = fingerprint(&(salt, from, to, display_text(&atoms))) % 1_000_000_000;
    let mut name = format!("_Ref{h:09}");
    while names.contains(&name) {
        h = (h + 1) % 1_000_000_000;
        name = format!("_Ref{h:09}");
    }
    let (s, e) = bookmark_xml(max_bookmark_id(doc) + 1, &name);
    atoms.insert(to, (RunProps::default(), RunContent::Markup(e)));
    atoms.insert(from, (RunProps::default(), RunContent::Markup(s)));
    (atoms, name)
}

/// Start of a caption's own text, past the number and what separates them.
fn caption_text(atoms: &[Atom], seq: usize) -> usize {
    let separates = |s: &str| s.chars().all(|c| c.is_whitespace() || ":.-–—".contains(c));
    let mut i = seq + 1;
    while atoms.get(i).is_some_and(|(_, c)| match c {
        RunContent::Text(t) => separates(t),
        RunContent::Tab | RunContent::Markup(_) => true,
        _ => false,
    }) {
        i += 1;
    }
    i.min(atoms.len())
}

/// The number, label or text run a caption's text shares with its separator, in two.
fn split_separator(atoms: &mut Vec<Atom>, seq: usize) {
    let Some((props, RunContent::Text(t))) = atoms.get(seq + 1).cloned() else {
        return;
    };
    let rest = t.trim_start_matches(|c: char| c.is_whitespace() || ":.-–—".contains(c));
    if !rest.is_empty() && rest.len() < t.len() {
        let head = t[..t.len() - rest.len()].to_owned();
        atoms[seq + 1].1 = RunContent::Text(head);
        atoms.insert(seq + 2, (props, RunContent::Text(rest.to_owned())));
    }
}

impl crate::Tx<'_> {
    /// The bookmark that covers `part` of `target`, made when there is none.
    fn ref_bookmark(&mut self, target: &str, part: RefPart) -> Result<String> {
        let id_of = |s: &str| s.parse::<usize>().map_err(|_| EditError::BadPosition);
        if let Some(pid) = target.strip_prefix("para:") {
            let pid = id_of(pid)?;
            return self.bookmark_range(pid, |a| (0, a.len()));
        }
        if let Some(pid) = target.strip_prefix("caption:") {
            let pid = id_of(pid)?;
            return self.bookmark_range(pid, |atoms| {
                let Some(seq) = seq_at(atoms) else {
                    return (0, atoms.len());
                };
                match part {
                    RefPart::Text => (0, atoms.len()),
                    RefPart::CaptionText => {
                        split_separator(atoms, seq);
                        (caption_text(atoms, seq), atoms.len())
                    }
                    _ => (0, seq + 1),
                }
            });
        }
        let note = |c: &RunContent| match (target.split_once(':'), c) {
            (Some(("footnote", id)), RunContent::FootnoteRef(n))
            | (Some(("endnote", id)), RunContent::EndnoteRef(n)) => id.parse() == Ok(*n),
            _ => false,
        };
        if target.starts_with("footnote:") || target.starts_with("endnote:") {
            let paths = self.paths();
            let pid = paths.iter().position(|path| {
                para_at(self.doc, path)
                    .is_some_and(|p| p.runs.iter().flat_map(|r| &r.content).any(note))
            });
            return self.bookmark_range(pid.ok_or(EditError::BadPosition)?, |atoms| {
                let i = atoms.iter().position(|(_, c)| note(c)).unwrap_or(0);
                (i, i + 1)
            });
        }
        Ok(target.to_owned())
    }

    fn bookmark_range(
        &mut self,
        pid: usize,
        range: impl FnOnce(&mut Vec<Atom>) -> (usize, usize),
    ) -> Result<String> {
        let path = path_of(self.doc, &self.paths(), pid)?;
        let p = para_clone(self.doc, &path)?;
        let mut atoms = para::flatten(&p);
        let (from, to) = range(&mut atoms);
        let before = atoms.len();
        let (atoms, name) = bookmark_atoms(self.doc, atoms, from, to, pid);
        if atoms.len() != before {
            self.replace_para(&path, para::with_atoms(&p, atoms))?;
        }
        Ok(name)
    }
}

/// The field of a reference to bookmark `name`.
fn instruction(name: &str, part: RefPart, spec: &CrossRef, note: bool) -> String {
    let (kind, switch) = match part {
        RefPart::Page => ("PAGEREF", ""),
        RefPart::Number => ("REF", " \\r"),
        RefPart::NumberNoContext => ("REF", " \\n"),
        RefPart::NumberFull => ("REF", " \\w"),
        RefPart::Position => ("REF", " \\p"),
        RefPart::NoteFormatted => ("NOTEREF", " \\f"),
        RefPart::Note => ("NOTEREF", ""),
        _ if note => ("NOTEREF", ""),
        _ => ("REF", ""),
    };
    let numbered = !matches!(
        part,
        RefPart::Text | RefPart::LabelNumber | RefPart::CaptionText | RefPart::Position
    );
    let position = if spec.position && numbered {
        " \\p"
    } else {
        ""
    };
    let link = if spec.link { " \\h" } else { "" };
    format!("{kind} {name}{switch}{position}{link}")
}

impl Session {
    /// What can be cross-referenced.
    pub fn ref_targets(&self) -> Vec<RefTarget> {
        let mut out = ref_targets(&self.doc);
        let marks = note_marks(&self.doc).1;
        for n in self.notes() {
            let (kind, key) = if n.endnote {
                ("endnote", (true, n.id))
            } else {
                ("footnote", (false, n.id))
            };
            let mark = marks.get(&key).map_or("", String::as_str);
            out.push(RefTarget {
                id: format!("{kind}:{}", n.id),
                label: format!("{mark} {}", n.text.trim()).trim().to_owned(),
                kind,
                seq: None,
                level: 0,
            });
        }
        out
    }

    /// Insert a cross-reference at the selection.
    pub fn insert_cross_reference(
        &mut self,
        spec: &CrossRef,
        pages_of: &mut dyn FnMut(&Document) -> Vec<u32>,
    ) -> Result<Selection> {
        let part = spec.part.unwrap_or(match (spec.page, &spec.target) {
            (true, _) => RefPart::Page,
            (false, t) if t.starts_with("caption:") => RefPart::LabelNumber,
            _ => RefPart::Text,
        });
        let note = spec.target.starts_with("footnote:") || spec.target.starts_with("endnote:");
        let env = self.fields_now();
        self.leave_floating_object();
        self.edit(|tx, sel| {
            let name = tx.ref_bookmark(&spec.target, part)?;
            let (a, b) = sel.ordered();
            let at = tx.delete_range(a, b)?;
            let (_, _, atoms) = tx.atoms(at.para)?;
            let props = para::props_at(&atoms, at.offset);
            let caret = tx.insert_atoms(
                at,
                vec![(
                    props,
                    RunContent::Field {
                        instr: instruction(&name, part, spec, note),
                        cached: String::new(),
                        locked: false,
                        codes: false,
                    },
                )],
            )?;
            tx.update_fields(pages_of, &env)?;
            Ok(Selection::caret(caret))
        })
    }
}

#[cfg(test)]
#[path = "cross_ref_tests.rs"]
mod tests;
