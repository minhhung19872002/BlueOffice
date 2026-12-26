//! Insert › Link: a hyperlink (ECMA-376 Part 1, §17.16.22) with its screen tip and target frame, to
//! an address or to a place in the document.

use crate::fields::{bookmark_caption, bookmark_marks};
use crate::{para, para_clone, path_of, Result, Session};
use bo_model::LinkExtra;
use serde::Deserialize;

/// The choices of the Link dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LinkSpec {
    /// URL, `mailto:` address or `#bookmark`; empty (without `heading`): no link.
    pub target: String,
    /// Text shown for the link (empty: the selected text, else the address).
    pub display: String,
    /// Shown when `display` is empty and nothing is selected (absent: the address).
    pub name: Option<String>,
    /// Screen tip.
    pub tip: Option<String>,
    /// Frame or window the target opens in.
    pub frame: Option<String>,
    /// The link goes to this body paragraph (a heading).
    pub heading: Option<usize>,
}

impl crate::Tx<'_> {
    /// The name of a hidden bookmark of paragraph `id`, made when it has none.
    pub(crate) fn bookmark_paragraph(&mut self, id: usize) -> Result<String> {
        let path = path_of(self.doc, &self.paths(), id)?;
        let p = para_clone(self.doc, &path)?;
        let own = bookmark_marks(&para::flatten(&p))
            .into_iter()
            .filter_map(|(_, name, _)| name)
            .find(|n| n.starts_with("_Ref") || n.starts_with("_Toc"));
        if let Some(name) = own {
            return Ok(name);
        }
        let (atoms, name) = bookmark_caption(self.doc, &p, id);
        self.replace_para(&path, para::with_atoms(&p, atoms))?;
        Ok(name)
    }
}

impl Session {
    /// Screen tip and target frame of the hyperlink at the caret (or at the start of the selection).
    #[must_use]
    pub fn link_extra_at_selection(&self) -> Option<Box<LinkExtra>> {
        let at = self.selection().ordered().0;
        let atoms = para::flatten(bo_model::index::para_by_id(self.doc(), at.para)?);
        let after = (at.offset < para::len(&atoms)).then_some(at.offset + 1);
        [after, Some(at.offset)]
            .into_iter()
            .flatten()
            .map(|o| para::props_at(&atoms, o))
            .find(|r| r.link.is_some())
            .and_then(|r| r.link_extra)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CharFormat, Pos, Selection};
    use bo_model::{Block, Document, ParaProps, Paragraph, Run, RunProps, Section};

    fn session() -> Session {
        let p = |t: &str| {
            Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(t, RunProps::default())],
            ))
        };
        Session::new(Document {
            sections: vec![Section::new(vec![p("Chapter"), p("see it")])],
            ..Document::default()
        })
    }

    #[test]
    fn a_link_to_a_heading_makes_one_bookmark() {
        let mut s = session();
        let to_heading = LinkSpec {
            heading: Some(0),
            tip: Some("Go there".into()),
            ..LinkSpec::default()
        };
        for (a, b) in [(0, 3), (4, 6)] {
            s.set_selection(Selection {
                anchor: Pos::new(1, a),
                focus: Pos::new(1, b),
            });
            s.set_link_with(&to_heading).unwrap();
        }
        let target = s.link_at_selection().unwrap();
        assert!(target.starts_with("#_Ref"), "{target}");
        let names: Vec<_> = crate::fields::bookmarks(s.doc())
            .into_iter()
            .map(|b| b.name)
            .collect();
        assert_eq!(names, [&target[1..]]);
        assert_eq!(s.para_text(1).as_deref(), Some("see it"));
        // The bookmark and the link are one step.
        assert!(s.undo() && s.undo());
        assert_eq!(
            crate::fields::bookmarks(s.doc()),
            [] as [crate::fields::Bookmark; 0]
        );
    }

    #[test]
    fn the_screen_tip_stays_with_the_link() {
        let mut s = session();
        let all = Selection {
            anchor: Pos::new(1, 0),
            focus: Pos::new(1, 6),
        };
        s.set_selection(all);
        s.set_link_with(&LinkSpec {
            target: "https://example.com".into(),
            tip: Some("Example".into()),
            frame: Some("_blank".into()),
            ..LinkSpec::default()
        })
        .unwrap();
        s.set_selection(all);
        s.format_text(&CharFormat::Clear).unwrap();
        let extra = s.format_state().link_extra.unwrap();
        assert_eq!(extra.tip.as_deref(), Some("Example"));
        assert_eq!(extra.frame.as_deref(), Some("_blank"));
        s.set_link("", "").unwrap();
        assert_eq!(s.format_state().link_extra, None);
    }
}
