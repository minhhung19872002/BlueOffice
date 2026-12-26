//! Changing the list at the caret and list (numbering) styles.
//!
//! ECMA-376 Part 1: §17.9.1 abstractNum, §17.9.6 lvl, §17.9.27 styleLink, §17.9.21
//! numStyleLink, §17.9.23 pStyle; numbering styles §17.7.2 (`w:type="numbering"`).

use crate::lists::{build_levels, effective_num, level_spec, link_styles, ListLevelSpec};
use crate::{EditError, Op, Result, Selection, Session};
use bo_model::index::{body_paragraphs, para_at};
use bo_model::{AbstractNum, Num, NumRef, NumStyleLink, Numbering, Style, StyleKind, StyleSheet};

/// The nine levels of list `num_id`.
fn specs_of(numbering: &Numbering, num_id: i32) -> Option<Vec<ListLevelSpec>> {
    let abs = numbering.abstract_of(num_id)?;
    let a = numbering.abstracts.iter().find(|a| a.id == abs)?;
    Some(
        (0u8..9)
            .map(|i| {
                a.levels
                    .iter()
                    .find(|l| l.ilvl == i)
                    .map_or_else(|| crate::lists::default_level(i), level_spec)
            })
            .collect(),
    )
}

/// List style `id` was copied in with its levels as numbering `num_id`: that definition is the
/// style's (§17.9.27 styleLink), and lists of the document made from a style of that id take
/// their levels from it (§17.9.21 numStyleLink).
pub(crate) fn own_list_style(n: &mut Numbering, id: &str, num_id: Option<i32>) {
    let Some(abstract_id) = num_id.and_then(|v| n.abstract_of(v)) else {
        return;
    };
    n.style_links
        .retain(|l| l.abstract_id != abstract_id && !(l.definition && l.style.as_str() == id));
    let levels = (n.abstracts.iter())
        .find(|a| a.id == abstract_id)
        .map(|a| a.levels.clone())
        .unwrap_or_default();
    for l in n.style_links.iter().filter(|l| l.style == id) {
        if let Some(a) = n.abstracts.iter_mut().find(|a| a.id == l.abstract_id) {
            a.levels.clone_from(&levels);
        }
    }
    n.style_links.push(NumStyleLink {
        abstract_id,
        style: id.to_owned(),
        definition: true,
    });
}

impl Session {
    /// The list of the caret's paragraph: its `numId`, the level (0-based) and the levels.
    pub fn list_at_caret(&self) -> Option<(i32, u8, Vec<ListLevelSpec>)> {
        let at = self.selection.ordered().0.para;
        let path = body_paragraphs(&self.doc).into_iter().nth(at)?;
        let n = effective_num(&self.doc, para_at(&self.doc, &path)?)?;
        Some((n.num_id, n.ilvl, specs_of(&self.doc.numbering, n.num_id)?))
    }

    /// The levels of numbering style `id`.
    pub fn list_style_levels(&self, id: &str) -> Result<Vec<ListLevelSpec>> {
        self.list_style_num(id)
            .and_then(|n| specs_of(&self.doc.numbering, n))
            .ok_or_else(|| EditError::Unsupported("noStyle".into()))
    }

    fn list_style_num(&self, id: &str) -> Option<i32> {
        let st = self
            .doc
            .style(id)
            .filter(|s| s.kind == StyleKind::Numbering)?;
        st.ppr.num.map(|n| n.num_id).filter(|n| *n != 0)
    }

    /// Changes the definition of list `num_id`: every paragraph of the list follows. The
    /// styles the levels name are linked, those no longer named are let go. One undo step.
    pub fn change_list(&mut self, num_id: i32, specs: &[ListLevelSpec]) -> Result<Selection> {
        let old = self.doc.numbering.clone();
        let old_styles = self.doc.styles.clone();
        let mut new = old.clone();
        let mut styles = old_styles.clone();
        change_levels(&mut new, &mut styles, num_id, specs)?;
        self.push_lists(old, new, old_styles, styles)
    }

    /// Changes the levels of numbering style `id` (Modify Style of a list style).
    pub fn change_list_style(&mut self, id: &str, specs: &[ListLevelSpec]) -> Result<Selection> {
        let n = self
            .list_style_num(id)
            .ok_or_else(|| EditError::Unsupported("noStyle".into()))?;
        self.change_list(n, specs)
    }

    /// New numbering style `name` with these levels (Define New List Style); the touched
    /// paragraphs join it when `apply`. Returns the style's id. One undo step.
    pub fn define_list_style(
        &mut self,
        name: &str,
        specs: &[ListLevelSpec],
        apply: bool,
    ) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(EditError::Unsupported("badName".into()));
        }
        let taken = |s: &Style| s.name.eq_ignore_ascii_case(name) || s.id == name;
        if self.doc.styles.styles.iter().any(taken) {
            return Err(EditError::Unsupported("nameTaken".into()));
        }
        let base: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
        let base = if base.is_empty() {
            "ListStyle".to_owned()
        } else {
            base
        };
        let mut id = base.clone();
        let mut k = 1;
        while self.doc.style(&id).is_some() {
            id = format!("{base}{k}");
            k += 1;
        }
        let depth = self.history_len();
        let num_id = self.define_list(specs, apply)?;
        let old = self.doc.numbering.clone();
        let old_styles = self.doc.styles.clone();
        let mut new = old.clone();
        let mut styles = old_styles.clone();
        if let Some(abstract_id) = new.abstract_of(num_id) {
            new.style_links.push(NumStyleLink {
                abstract_id,
                style: id.clone(),
                definition: true,
            });
        }
        let mut st = Style::new(&id, name, StyleKind::Numbering);
        st.custom = true;
        st.quick = false;
        st.ppr.num = Some(NumRef { num_id, ilvl: 0 });
        styles.styles.push(st);
        self.push_lists(old, new, old_styles, styles)?;
        self.merge_history_since(depth);
        Ok(id)
    }

    /// The touched paragraphs take numbering style `id` (Multilevel List gallery › List
    /// Styles): a list whose levels are the style's. One undo step.
    pub fn apply_list_style(&mut self, id: &str) -> Result<Selection> {
        let n = self
            .list_style_num(id)
            .ok_or_else(|| EditError::Unsupported("noStyle".into()))?;
        let old = self.doc.numbering.clone();
        let mut new = old.clone();
        // Lists made from one style go on counting together.
        let shared = new
            .style_links
            .iter()
            .find(|l| !l.definition && l.style == id)
            .and_then(|l| new.nums.iter().find(|m| m.abstract_id == l.abstract_id))
            .map(|m| m.id);
        let num_id = if let Some(n) = shared {
            n
        } else {
            let levels = new
                .abstract_of(n)
                .and_then(|a| new.abstracts.iter().find(|x| x.id == a))
                .map(|a| a.levels.clone())
                .unwrap_or_default();
            let abstract_id = new.next_abstract_id();
            let num_id = new.next_num_id();
            new.abstracts.push(AbstractNum {
                id: abstract_id,
                levels,
            });
            new.nums.push(Num {
                id: num_id,
                abstract_id,
                start_overrides: Vec::new(),
            });
            new.style_links.push(NumStyleLink {
                abstract_id,
                style: id.to_owned(),
                definition: false,
            });
            num_id
        };
        let (a, b) = self.selection.ordered();
        let ids: Vec<usize> = (a.para..=b.para).collect();
        self.edit(move |tx, sel| {
            if new != old {
                tx.push(Op::Numbering {
                    old: Box::new(old),
                    new: Box::new(new),
                })?;
            }
            for id in ids {
                let (path, p, _) = tx.atoms(id)?;
                let mut q = p.clone();
                let ilvl = p.props.num.filter(|n| n.num_id != 0).map_or(0, |n| n.ilvl);
                q.props.num = Some(NumRef { num_id, ilvl });
                // The list's indents show, not older direct ones.
                q.props.indent_left = None;
                q.props.indent_first_line = None;
                tx.replace_para(&path, q)?;
            }
            Ok(sel)
        })
    }

    fn push_lists(
        &mut self,
        old: Numbering,
        new: Numbering,
        old_styles: StyleSheet,
        styles: StyleSheet,
    ) -> Result<Selection> {
        if old == new && old_styles == styles {
            return Ok(self.selection);
        }
        self.edit(move |tx, sel| {
            if old != new {
                tx.push(Op::Numbering {
                    old: Box::new(old),
                    new: Box::new(new),
                })?;
            }
            if old_styles != styles {
                tx.push(Op::Styles {
                    old: Box::new(old_styles),
                    new: Box::new(styles),
                })?;
            }
            Ok(sel)
        })
    }
}

fn change_levels(
    numbering: &mut Numbering,
    styles: &mut StyleSheet,
    num_id: i32,
    specs: &[ListLevelSpec],
) -> Result<()> {
    let unknown = || EditError::Unsupported("unknown list".into());
    let abs = numbering.abstract_of(num_id).ok_or_else(unknown)?;
    let at = numbering
        .abstracts
        .iter()
        .position(|a| a.id == abs)
        .ok_or_else(unknown)?;
    let before = numbering.abstracts[at].levels.clone();
    let levels = build_levels(specs, &before)?;
    // A list and its numbering style have the same levels: all of them change.
    let family: Vec<i32> = match numbering.style_links.iter().find(|l| l.abstract_id == abs) {
        Some(l) => numbering
            .style_links
            .iter()
            .filter(|m| m.style == l.style)
            .map(|m| m.abstract_id)
            .collect(),
        None => vec![abs],
    };
    let ours: Vec<i32> = numbering
        .nums
        .iter()
        .filter(|n| family.contains(&n.abstract_id))
        .map(|n| n.id)
        .collect();
    let links: Vec<(String, u8)> = levels
        .iter()
        .filter_map(|l| l.pstyle.clone().map(|s| (s, l.ilvl)))
        .collect();
    // Styles this list numbered and no longer does.
    for l in &before {
        let Some(id) = l.pstyle.as_deref() else {
            continue;
        };
        if links.iter().any(|(s, _)| s == id) {
            continue;
        }
        if let Some(st) = styles.styles.iter_mut().find(|s| s.id == id) {
            if st.ppr.num.is_some_and(|n| ours.contains(&n.num_id)) {
                st.ppr.num = None;
            }
        }
    }
    // A style belongs to one list only (§17.9.23 pStyle).
    for a in numbering
        .abstracts
        .iter_mut()
        .filter(|a| !family.contains(&a.id))
    {
        for l in &mut a.levels {
            if l.pstyle
                .as_ref()
                .is_some_and(|s| links.iter().any(|(id, _)| id == s))
            {
                l.pstyle = None;
            }
        }
    }
    // A style that already numbers through this list keeps its instance.
    for (id, ilvl) in &links {
        let own = styles
            .styles
            .iter()
            .find(|s| &s.id == id)
            .and_then(|s| s.ppr.num)
            .filter(|n| ours.contains(&n.num_id))
            .map_or(num_id, |n| n.num_id);
        link_styles(styles, &[(id.clone(), *ilvl)], own)?;
    }
    for a in numbering
        .abstracts
        .iter_mut()
        .filter(|a| family.contains(&a.id))
    {
        a.levels.clone_from(&levels);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::lists::default_level;
    use crate::{ParaFormat, Pos};
    use bo_model::{Alignment, Block, Document, ParaProps, Paragraph, Run, RunProps, Section};

    fn session(texts: &[&str]) -> Session {
        let blocks = texts
            .iter()
            .map(|t| {
                Block::Paragraph(Paragraph::new(
                    ParaProps::default(),
                    vec![Run::text(*t, RunProps::default())],
                ))
            })
            .collect();
        Session::new(Document {
            sections: vec![Section::new(blocks)],
            ..Default::default()
        })
    }

    fn num(s: &Session, i: usize) -> Option<NumRef> {
        let path = body_paragraphs(s.doc()).into_iter().nth(i)?;
        para_at(s.doc(), &path)?.props.num
    }

    #[test]
    fn the_list_at_the_caret_changes_for_all_its_paragraphs() {
        let mut s = session(&["one", "two", "three"]);
        assert!(s.list_at_caret().is_none());
        s.select_all();
        s.format_paragraphs(&ParaFormat::Numbering).unwrap();
        s.set_selection(Selection::caret(Pos::new(1, 0)));
        let (id, ilvl, mut specs) = s.list_at_caret().unwrap();
        assert_eq!((ilvl, specs.len(), specs[0].text.as_str()), (0, 9, "%1."));
        // Something the dialog does not show stays.
        s.doc.numbering.abstracts[0].levels[0].rpr.bold = Some(true);
        let before = s.doc().clone();
        specs[0].text = "(%1)".into();
        specs[0].align = Some("right".into());
        specs[0].suffix = Some("space".into());
        specs[0].font = Some("Arial".into());
        specs[1].style = Some("Heading2".into());
        s.change_list(id, &specs).unwrap();
        let l = &s.doc().numbering.abstracts[0].levels[0];
        assert_eq!((l.text.as_str(), l.suffix.as_str()), ("(%1)", "space"));
        assert_eq!(l.align, Alignment::Right);
        assert_eq!(l.rpr.font.as_deref(), Some("Arial"));
        assert_eq!(l.rpr.bold, Some(true));
        // No other list was made: all three stay in it.
        assert_eq!(s.doc().numbering.abstracts.len(), 1);
        assert!((0..3).all(|i| num(&s, i).unwrap().num_id == id));
        assert_eq!(
            s.doc().style("Heading2").unwrap().ppr.num,
            Some(NumRef {
                num_id: id,
                ilvl: 1
            })
        );
        assert_eq!(s.list_at_caret().unwrap().2, specs);
        // Letting the style go.
        specs[1].style = None;
        s.change_list(id, &specs).unwrap();
        assert_eq!(s.doc().style("Heading2").unwrap().ppr.num, None);
        s.undo();
        s.undo();
        assert_eq!(s.doc().numbering, before.numbering);
        assert_eq!(s.doc().styles, before.styles);
    }

    #[test]
    fn a_list_style_is_defined_applied_and_changed_everywhere() {
        let mut s = session(&["one", "two"]);
        let mut lv = default_level(0);
        lv.text = "Item %1".into();
        let depth = s.history_len();
        let id = s.define_list_style("My list", &[lv.clone()], true).unwrap();
        assert_eq!(id, "Mylist");
        assert_eq!(s.history_len(), depth + 1);
        assert!(s.define_list_style("my LIST", &[], false).is_err());
        s.set_selection(Selection::caret(Pos::new(1, 0)));
        s.apply_list_style(&id).unwrap();
        let (a, b) = (num(&s, 0).unwrap(), num(&s, 1).unwrap());
        assert_ne!(a.num_id, b.num_id);
        lv.text = "Part %1:".into();
        s.change_list_style(&id, &[lv]).unwrap();
        for n in [a, b] {
            assert_eq!(s.doc().numbering.level(n).unwrap().text, "Part %1:");
        }
        assert_eq!(s.list_style_levels(&id).unwrap()[0].text, "Part %1:");
        while s.can_undo() {
            s.undo();
        }
        assert!(s.doc().style("Mylist").is_none());
        assert_eq!(s.doc().numbering.abstracts.len(), 0);
        assert_eq!(s.doc().numbering.style_links.len(), 0);
    }
}
