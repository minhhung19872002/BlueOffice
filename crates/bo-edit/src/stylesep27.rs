//! Style separator (BlueDoc round 27, the reference's Ctrl+Alt+Enter): a paragraph mark that
//! is hidden (ECMA-376 Part 1, §17.3.2.41 vanish) and marked as a style separator
//! ([MS-DOCX] / ECMA-376 §17.3.2.36 specVanish) on the paragraph mark's run properties
//! (§17.3.1.29 rPr of the mark), so the paragraph runs into the next one on the same line
//! while each keeps its own paragraph style.

use crate::{Result, Selection, Session};
use bo_model::Raw;

/// The `w:specVanish` element kept with the mark's run properties.
pub const SPEC_VANISH: &str = "<w:specVanish/>";

/// Whether a paragraph mark's run properties make it a style separator.
pub fn is_style_separator(mark: Option<&bo_model::RunProps>) -> bool {
    mark.is_some_and(|m| {
        m.hidden == Some(true) && m.unknown.iter().any(|r| r.xml.contains("specVanish"))
    })
}

impl Session {
    /// Insert a style separator at the caret: the paragraph is split there and the first
    /// part's mark becomes a hidden style separator (one undo step for the split, one for
    /// the mark).
    pub fn insert_style_separator(&mut self) -> Result<Selection> {
        let r = self.split_paragraph()?;
        let id = r.focus.para.saturating_sub(1);
        self.edit(move |tx, sel| {
            let (path, p, _) = tx.atoms(id)?;
            let mut q = p.clone();
            let mark = q.props.mark_run.get_or_insert_with(Box::default);
            mark.hidden = Some(true);
            if !mark.unknown.iter().any(|r| r.xml.contains("specVanish")) {
                mark.unknown.push(Raw::new(SPEC_VANISH, 0));
            }
            tx.replace_para(&path, q)?;
            Ok(sel)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_separator_hides_the_first_mark() {
        use bo_model::{Block, Document, ParaProps, Paragraph, Run, RunProps, Section};
        let doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text("Heading text body", RunProps::default())],
            ))])],
            ..Default::default()
        };
        let mut s = Session::new(doc);
        s.set_selection(Selection::caret(crate::Pos { para: 0, offset: 7 }));
        s.insert_style_separator().expect("separator");
        assert_eq!(s.para_text(0).as_deref(), Some("Heading"));
        assert_eq!(s.para_text(1).as_deref(), Some(" text body"));
        assert!(is_style_separator(s.para_props(0).mark_run.as_deref()));
        assert!(!is_style_separator(s.para_props(1).mark_run.as_deref()));
    }
}
