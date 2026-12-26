//! Enclosed characters (ECMA-376 Part 1, §17.16.5.17 EQ, see [`bo_model::enclose`]): put a frame
//! around the first characters of the selection, change it, or take it away again.

use crate::{effective_run, para, Pos, Result, Selection, Session};
use bo_model::enclose::{EncloseShape, Enclosed};
use bo_model::{HalfPoints, RunContent};
use serde::{Deserialize, Serialize};

/// What the dialog starts from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EncloseInfo {
    /// The text that would be enclosed, or that is.
    pub text: String,
    /// The frame of the enclosed character at the selection; `None`: plain text.
    pub shape: Option<EncloseShape>,
    /// The frame is larger than the text around it.
    pub enlarge: bool,
}

/// The frame asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncloseStyle {
    /// No frame: the text alone.
    None,
    /// The text shrinks to fit in the frame.
    Shrink,
    /// The frame grows around the text.
    Enlarge,
}

/// As much of `text` as goes into one frame: one character, or two narrow ones (`10`).
fn frameful(text: &str) -> String {
    let narrow = |c: char| c.is_ascii_graphic();
    let mut cs = text.chars();
    match (cs.next(), cs.next()) {
        (Some(a), Some(b)) if narrow(a) && narrow(b) => [a, b].iter().collect(),
        (Some(a), _) if a != '\u{FFFC}' && !a.is_control() && !a.is_whitespace() => a.into(),
        _ => String::new(),
    }
}

impl Session {
    /// The enclosed character the selection covers exactly, or the one just before the caret.
    #[must_use]
    pub fn selected_enclosed(&self) -> Option<(Selection, Enclosed)> {
        let (a, b) = self.selection().ordered();
        if a.para != b.para {
            return None;
        }
        let p = bo_model::index::para_by_id(self.doc(), a.para)?;
        let mut off = 0;
        for (_, c) in para::flatten(p) {
            let end = off + para::atom_len(&c);
            if b.offset == end && (a.offset == off || a == b) {
                if let RunContent::Field { instr, .. } = &c {
                    let e = Enclosed::parse(instr)?;
                    let sel = Selection {
                        anchor: Pos::new(a.para, off),
                        focus: Pos::new(a.para, end),
                    };
                    return Some((sel, e));
                }
            }
            off = end;
        }
        None
    }

    /// What the dialog starts from: the enclosed character at the selection, else the first
    /// characters of the selected text.
    #[must_use]
    pub fn enclose_info(&self) -> EncloseInfo {
        match self.selected_enclosed() {
            Some((_, e)) => EncloseInfo {
                text: e.text,
                shape: Some(e.shape),
                enlarge: e.enlarge,
            },
            None => EncloseInfo {
                text: frameful(&self.selected_text()),
                shape: None,
                enlarge: false,
            },
        }
    }

    /// Enclose `text` in a frame in place of the enclosed character at the selection, or of
    /// the start of the selection that reads `text` (what follows it stays), or of the whole
    /// selection. The result is selected; one undo step.
    pub fn enclose(
        &mut self,
        text: &str,
        shape: EncloseShape,
        style: EncloseStyle,
    ) -> Result<Selection> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(self.selection());
        }
        let old = self.selected_enclosed().map(|(sel, _)| sel);
        if let Some(sel) = old {
            self.set_selection(sel);
        } else {
            let (a, b) = self.selection().ordered();
            let here = self.para_text(a.para).unwrap_or_default();
            if (b.para > a.para || b.offset >= a.offset + text.len())
                && here.get(a.offset..).is_some_and(|t| t.starts_with(text))
            {
                self.set_selection(Selection {
                    anchor: a,
                    focus: Pos::new(a.para, a.offset + text.len()),
                });
            }
        }
        self.leave_floating_object();
        self.edit(|tx, sel| {
            let (a, b) = sel.ordered();
            // The formatting of the replaced text, not of what stands before it.
            let (_, p, atoms) = tx.atoms(a.para)?;
            let inside = if a == b { a.offset } else { a.offset + 1 };
            let mut props = para::props_at(&atoms, inside);
            let size = effective_run(tx.doc, &p, &props)
                .size
                .unwrap_or(HalfPoints(20));
            let at = tx.delete_range(a, b)?;
            let content = if style == EncloseStyle::None {
                RunContent::Text(text.to_owned())
            } else {
                // The parts of the field take their sizes from it: it always says its own.
                props.size = Some(size);
                let e = Enclosed {
                    text: text.to_owned(),
                    shape,
                    enlarge: style == EncloseStyle::Enlarge,
                };
                RunContent::Field {
                    instr: e.instr(size.0),
                    cached: text.to_owned(),
                    locked: false,
                    codes: false,
                }
            };
            Ok(Selection {
                anchor: at,
                focus: tx.insert_atoms(at, vec![(props, content)])?,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::frameful;

    #[test]
    fn one_wide_or_two_narrow_characters() {
        assert_eq!(frameful("第一"), "第");
        assert_eq!(frameful("10a"), "10");
        assert_eq!(frameful("1字"), "1");
        assert_eq!(frameful("Ấn"), "Ấ");
        assert_eq!(frameful(" a"), "");
        assert_eq!(frameful("\u{FFFC}x"), "");
    }
}
