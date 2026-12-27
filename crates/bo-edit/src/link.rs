//! Insert › Link: a hyperlink (ECMA-376 Part 1, §17.16.22) with its screen tip and target frame, to
//! an address or to a place in the document.

use crate::cross_ref::bookmark_caption;
use crate::fields::bookmark_marks;
use crate::{para, para_clone, path_of, Result, Selection, Session};
use bo_model::{LinkExtra, ObjectLink};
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
    /// The link of the selected drawing object itself.
    pub(crate) fn object_link(&self) -> Option<&ObjectLink> {
        let at = self.selected_object()?.ordered().0;
        self.drawing(at.para, at.offset)?.link()
    }

    /// Link (or no longer link) the drawing object `sel` covers.
    pub(crate) fn set_object_link(
        &mut self,
        sel: Selection,
        spec: &LinkSpec,
        extra: Option<Box<LinkExtra>>,
    ) -> Result<Selection> {
        let at = sel.ordered().0;
        self.edit(|tx, _| {
            let target = match spec.heading {
                Some(h) => format!("#{}", tx.bookmark_paragraph(h)?),
                None => spec.target.trim().to_owned(),
            };
            let link = (!target.is_empty()).then_some(ObjectLink { target, extra });
            tx.with_drawing(at.para, at.offset, |img, props| {
                img.set_link(link);
                // A picture read inside a `w:hyperlink` has the link of its run.
                props.link = None;
                props.link_extra = None;
            })?;
            Ok(sel)
        })
    }

    /// Screen tip and target frame of the hyperlink at the caret (or at the start of the selection).
    #[must_use]
    pub fn link_extra_at_selection(&self) -> Option<Box<LinkExtra>> {
        let at = self.selection().ordered().0;
        if let Some(l) = self.object_link() {
            return l.extra.clone();
        }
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
    use crate::shapes::ShapeSpec;
    use crate::{CharFormat, Pos};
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

    #[test]
    fn a_selected_object_is_linked_itself() {
        let mut s = session();
        s.set_selection(Selection::caret(Pos::new(1, 3)));
        let spec = ShapeSpec {
            preset: "rect".into(),
            text_box: false,
        };
        let (p, at) = s.insert_shape(&spec, 635_000, 635_000).unwrap();
        let sel = s.drawing_selection(p, at).unwrap();
        s.set_selection(sel);
        s.set_link_with(&LinkSpec {
            target: "https://example.com/".into(),
            tip: Some("tip".into()),
            ..LinkSpec::default()
        })
        .unwrap();
        assert_eq!(s.selection(), sel);
        assert_eq!(
            s.link_at_selection().as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(
            s.link_extra_at_selection().unwrap().tip.as_deref(),
            Some("tip")
        );
        s.set_link_with(&LinkSpec {
            heading: Some(0),
            ..LinkSpec::default()
        })
        .unwrap();
        assert!(s.link_at_selection().unwrap().starts_with('#'));
        s.set_link("", "").unwrap();
        assert_eq!(s.link_at_selection(), None);
        assert!(s.drawing(p, at).unwrap().label.is_none());
    }
}
