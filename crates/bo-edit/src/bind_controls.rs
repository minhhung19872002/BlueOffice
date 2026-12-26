//! Binding the content control at the caret to a custom XML node (ECMA-376 Part 1, §17.5.2.6
//! dataBinding; [MS-DOCX] w15:dataBinding for a repeating section).
//!
//! - A control holding a value (text, list, date, check box, picture) mirrors one node.
//! - A repeating section repeats per node like the chosen one; a control in it is bound below
//!   its own item's node, and the same control of the other items below theirs.
//! - A group has no content of its own, so it carries no binding: choosing an element for it
//!   binds the controls inside to the children (elements or attributes) named like their tag,
//!   else their title. The controls of a repeating section are matched the same way.

use crate::custom_xml::{err, sync_in};
use crate::{para, EditError, Op, Result, Session, Tx};
use bo_model::custom_xml::binding::{self, SyncMode};
use bo_model::custom_xml::sections::{self, SectionAt};
use bo_model::custom_xml::{dom, picture, resolve, xpath, DataBinding, OUTLINE_LIMIT};
use bo_model::{ContentControl, ControlKind, RunContent};

/// Controls whose content is a value.
fn is_value(cc: &ContentControl) -> bool {
    use ControlKind as K;
    !matches!(
        cc.kind,
        K::Group | K::RepeatingSection | K::RepeatingSectionItem
    )
}

fn delete_locked(cc: &ContentControl) -> bool {
    matches!(cc.lock.as_deref(), Some("sdtLocked" | "sdtContentLocked"))
}

/// The control a binding goes to.
enum Target {
    /// One start marker: the control, its paragraph and content item.
    One(Box<ContentControl>, usize, usize),
    Section(Box<SectionAt>),
}

impl Target {
    fn cc(&self) -> &ContentControl {
        match self {
            Target::One(cc, ..) => cc,
            Target::Section(s) => &s.cc,
        }
    }
}

/// The nodes below an element that hold a value, for matching controls by name.
struct Names {
    /// Canonical path of the element, without the position of its last step.
    base: String,
    mappings: String,
    store: Option<String>,
    /// The element itself holds a value (no child elements).
    leaf: bool,
    /// Local name and path below the element.
    below: Vec<(String, String)>,
}

impl Names {
    fn of(d: &dom::XDocument, target: &xpath::Target, store: Option<String>) -> Option<Names> {
        let (nodes, maps) = xpath::outline(d, OUTLINE_LIMIT);
        let at = nodes.iter().position(|n| {
            xpath::XPath::parse(&n.xpath)
                .ok()
                .and_then(|p| xpath::select(d, &p, &maps))
                .is_some_and(|t| t == *target)
        })?;
        let me = &nodes[at];
        let below = nodes[at + 1..]
            .iter()
            .take_while(|n| n.depth > me.depth)
            .filter(|n| n.depth == me.depth + 1 && n.is_leaf())
            .filter_map(|n| {
                let name = n.name.trim_start_matches('@');
                let local = name.rsplit(':').next()?.to_lowercase();
                Some((local, n.xpath.strip_prefix(me.xpath.as_str())?.to_owned()))
            })
            .collect();
        Some(Names {
            base: sections::node_set_path(&me.xpath),
            mappings: xpath::format_mappings(&maps),
            store,
            leaf: me.is_leaf(),
            below,
        })
    }

    fn binding(&self, k: usize, below: &str) -> DataBinding {
        DataBinding {
            xpath: format!("{}[{k}]{below}", self.base),
            prefix_mappings: self.mappings.clone(),
            store_item_id: self.store.clone(),
        }
    }

    /// The node below element `k` named like the control's tag, else its title.
    fn matching(&self, cc: &ContentControl, k: usize) -> Option<DataBinding> {
        [&cc.tag, &cc.alias].into_iter().flatten().find_map(|n| {
            let n = n.trim().to_lowercase();
            self.below
                .iter()
                .find(|(name, _)| *name == n)
                .map(|(_, below)| self.binding(k, below))
        })
    }
}

/// Every repeating section around the paragraph at `path`, outermost first.
fn sections_around(
    doc: &bo_model::Document,
    path: &[usize],
    bound: bool,
) -> Vec<(SectionAt, usize)> {
    let want = |cc: &ContentControl| !bound || cc.data_binding.is_some();
    let mut out: Vec<(SectionAt, usize)> = sections::sections_of(doc, &want)
        .into_iter()
        .filter_map(|s| s.item_of(path).map(|k| (s, k)))
        .collect();
    out.sort_by_key(|(s, _)| (s.path.len(), s.depth));
    out
}

/// Replace the controls of `s` through `f` (see [`sections::map_controls`]).
fn map_section(
    tx: &mut Tx<'_>,
    s: &SectionAt,
    f: &mut dyn FnMut(Option<usize>, usize, &mut ContentControl),
) -> Result<()> {
    if let Some(e) = sections::map_controls(tx.doc, s, f) {
        tx.push(Op::Blocks {
            path: e.path,
            index: e.index,
            remove: e.remove,
            insert: e.insert,
        })?;
    }
    Ok(())
}

/// Bind the controls of the other items of the bound sections around `path` like those of the
/// item it is in. Items holding other controls than that one are left alone.
fn spread(tx: &mut Tx<'_>, path: &[usize]) -> Result<()> {
    let depth = sections_around(tx.doc, path, true).len();
    for at in (0..depth).rev() {
        let around = sections_around(tx.doc, path, true);
        let Some((s, item)) = around.get(at) else {
            continue;
        };
        let Some(section) = s.cc.data_binding.clone() else {
            continue;
        };
        let mut items: Vec<Vec<(ControlKind, Option<DataBinding>)>> = vec![Vec::new(); s.len()];
        sections::map_controls(tx.doc, s, &mut |k, _, cc| {
            if let Some(k) = k {
                items[k].push((cc.kind.clone(), cc.data_binding.clone()));
            }
        });
        let like = items[*item].clone();
        let same: Vec<bool> = items
            .iter()
            .map(|i| i.len() == like.len() && i.iter().zip(&like).all(|(a, b)| a.0 == b.0))
            .collect();
        map_section(tx, s, &mut |k, n, cc| {
            let Some(k) = k else { return };
            if same[k] && cc.data_binding.is_none() {
                cc.data_binding = like[n]
                    .1
                    .as_ref()
                    .and_then(|b| sections::for_item(&section, b, k + 1));
            }
        })?;
    }
    Ok(())
}

impl Session {
    /// Path of the caret's paragraph.
    fn caret_path(&self) -> Option<Vec<usize>> {
        bo_model::index::para_path(self.doc(), self.selection.focus.para)
    }

    /// The innermost repeating section around the caret.
    fn section_target(&self) -> Option<Target> {
        let path = self.caret_path()?;
        sections_around(self.doc(), &path, false)
            .pop()
            .map(|(s, _)| Target::Section(Box::new(s)))
    }

    /// The control a binding goes to: the inline one around the caret, else the innermost
    /// block-level one, else the repeating section of the caret's table rows.
    fn bindable(&self) -> Option<Target> {
        if let Some((cc, para, s, _)) = self.control_span() {
            return Some(Target::One(Box::new(cc), para, s));
        }
        match self.block_span_at(|c| c.kind != ControlKind::RepeatingSectionItem) {
            Some(b) if b.cc.kind != ControlKind::RepeatingSection => {
                Some(Target::One(Box::new(b.cc), b.first, b.first_atom))
            }
            _ => self.section_target(),
        }
    }

    /// The innermost repeating section or group around the caret, for an element with
    /// children.
    fn structure(&self) -> Option<Target> {
        if let Some((cc, para, s, _)) = self.control_span() {
            if cc.kind == ControlKind::Group {
                return Some(Target::One(Box::new(cc), para, s));
            }
        }
        let b = self.block_span_at(|c| {
            matches!(c.kind, ControlKind::RepeatingSection | ControlKind::Group)
        });
        match b {
            Some(b) if b.cc.kind == ControlKind::Group => {
                Some(Target::One(Box::new(b.cc), b.first, b.first_atom))
            }
            _ => self.section_target(),
        }
    }

    /// Bind the content control around the caret to node `path` of part `index` (see the
    /// module documentation). A control then shows the node's value; when the node is empty and
    /// the control holds content (not its placeholder), the content goes to the node instead (our
    /// choice, so binding a filled-in control does not lose its text). A repeating section
    /// takes as many items as there are nodes.
    ///
    /// # Errors
    /// `noControl`, `badPart`, `badXPath`, `noNode`, `locked` (§17.5.2.23 sdtLocked),
    /// `notBindable`, `notPicture` (a picture control and a node holding something else),
    /// `notRepeating` (a repeating section and the document element or an attribute), `noMatch`
    /// (no control of a group is named like a child of the node).
    pub fn bind_control(&mut self, index: usize, path: &str, mappings: &str) -> Result<()> {
        if self.bindable().is_none() {
            return Err(err("noControl"));
        }
        let part = self
            .doc()
            .custom_xml
            .get(index)
            .ok_or_else(|| err("badPart"))?;
        let xp = xpath::XPath::parse(path).map_err(|_| err("badXPath"))?;
        let b = DataBinding {
            xpath: path.to_owned(),
            prefix_mappings: mappings.to_owned(),
            store_item_id: part.item_id.clone(),
        };
        let r = resolve(&self.doc().custom_xml, &b).ok_or_else(|| err("noNode"))?;
        let d = part.parse().ok_or_else(|| err("badPart"))?;
        let parent = r.target.attr.is_none() && xpath::has_elements(&d, &r.target);
        let target = parent
            .then(|| self.structure())
            .flatten()
            .or_else(|| self.bindable())
            .ok_or_else(|| err("noControl"))?;
        if delete_locked(target.cc()) {
            return Err(err("locked"));
        }
        let names = || Names::of(&d, &r.target, part.item_id.clone());
        match target {
            Target::Section(s) => {
                if xp.last != xpath::Last::Element || xp.steps.len() < 2 {
                    return Err(err("notRepeating"));
                }
                let names = names();
                self.bind_section(&s, b, names.as_ref())
            }
            Target::One(cc, para, at) if cc.kind == ControlKind::Group => {
                let names = names().ok_or_else(|| err("noMatch"))?;
                self.bind_group(para, at, &names, &b)
            }
            Target::One(cc, para, at) if is_value(&cc) => {
                self.bind_value(*cc, para, at, b, &r.value)
            }
            Target::One(..) => Err(err("notBindable")),
        }
    }

    fn bind_value(
        &mut self,
        cc: ContentControl,
        para_id: usize,
        at: usize,
        b: DataBinding,
        value: &str,
    ) -> Result<()> {
        if cc.kind == ControlKind::Picture
            && !value.trim().is_empty()
            && picture::from_value(value).is_none()
        {
            return Err(err("notPicture"));
        }
        let path = self.caret_path().ok_or(EditError::BadPosition)?;
        // Inside items of bound sections the node is the item's own.
        let mut b = b;
        for (s, k) in sections_around(self.doc(), &path, true) {
            let own = (s.cc.data_binding.as_ref()).and_then(|o| sections::for_item(o, &b, k + 1));
            b = own.unwrap_or(b);
        }
        let value = resolve(&self.doc().custom_xml, &b)
            .ok_or_else(|| err("noNode"))?
            .value;
        let has_content = !cc.placeholder && self.control_text().is_some_and(|t| !t.is_empty());
        let mode = if value.is_empty() && has_content {
            SyncMode::FromControls
        } else {
            SyncMode::FromParts
        };
        let mut bound = cc;
        bound.data_binding = Some(b);
        let caret = self.selection;
        self.edit(|tx, _| {
            let (p_path, p, mut atoms) = tx.atoms(para_id)?;
            atoms[at].1 = RunContent::ControlStart(Box::new(bound));
            tx.replace_para(&p_path, para::with_atoms(&p, atoms))?;
            // The other items' values come from their nodes, whatever this one does.
            sync_in(tx, mode);
            spread(tx, &path)?;
            sync_in(tx, SyncMode::FromParts);
            Ok(caret)
        })?;
        self.fix_selection();
        Ok(())
    }

    fn bind_section(&mut self, s: &SectionAt, b: DataBinding, names: Option<&Names>) -> Result<()> {
        let path = self.caret_path().ok_or(EditError::BadPosition)?;
        let mut b = DataBinding {
            xpath: sections::node_set_path(&b.xpath),
            ..b
        };
        let mut around = sections_around(self.doc(), &path, true);
        around.retain(|(o, _)| o != s);
        for (o, k) in &around {
            if let Some(own) =
                (o.cc.data_binding.as_ref()).and_then(|o| sections::for_item(o, &b, k + 1))
            {
                b = own;
            }
        }
        let s = s.clone();
        let caret = self.selection;
        self.edit(|tx, _| {
            let mut first_of = None;
            map_section(tx, &s, &mut |k, _, cc| {
                let Some(k) = k else {
                    cc.data_binding = Some(b.clone());
                    return;
                };
                if !is_value(cc) || cc.data_binding.is_some() {
                    return;
                }
                let Some(names) = names else { return };
                let mut own = names.matching(cc, k + 1);
                if own.is_none() && names.leaf && first_of != Some(k) {
                    // A list of plain values: the item's first control shows it.
                    own = Some(names.binding(k + 1, ""));
                }
                if own.is_some() {
                    first_of = Some(k);
                }
                // Below the section's node (its own outer items included).
                cc.data_binding = own.map(|o| {
                    let below = o.xpath[names.base.len()..].to_owned();
                    DataBinding {
                        xpath: format!("{}{below}", b.xpath),
                        prefix_mappings: b.prefix_mappings.clone(),
                        store_item_id: b.store_item_id.clone(),
                    }
                });
            })?;
            spread(tx, &path)?;
            sync_in(tx, SyncMode::FromParts);
            Ok(caret)
        })?;
        self.fix_selection();
        Ok(())
    }

    /// Bind the controls of the group starting at content item `at` of paragraph `para_id`.
    fn bind_group(
        &mut self,
        para_id: usize,
        at: usize,
        names: &Names,
        node: &DataBinding,
    ) -> Result<()> {
        // The paragraphs of the group and where it ends.
        let block = self
            .block_spans()
            .into_iter()
            .find(|b| (b.first, b.first_atom) == (para_id, at));
        let (last, end) = if let Some(b) = block {
            (b.last, b.last_atom)
        } else {
            let (_, _, _, e) = self.control_span().ok_or_else(|| err("noControl"))?;
            (para_id, e)
        };
        let position = position_of(node);
        let caret = self.selection;
        let mut found = false;
        let mut edits = Vec::new();
        for pid in para_id..=last {
            let p = bo_model::index::para_by_id(self.doc(), pid).ok_or(EditError::BadPosition)?;
            let mut atoms = para::flatten(p);
            let from = if pid == para_id { at + 1 } else { 0 };
            let to = if pid == last { end } else { atoms.len() };
            let mut changed = false;
            for a in atoms.get_mut(from..to).ok_or(EditError::BadPosition)? {
                let RunContent::ControlStart(cc) = &mut a.1 else {
                    continue;
                };
                if !is_value(cc) || delete_locked(cc) {
                    continue;
                }
                let Some(own) = names.matching(cc, position) else {
                    continue;
                };
                found = true;
                if cc.data_binding.as_ref() != Some(&own) {
                    cc.data_binding = Some(own);
                    changed = true;
                }
            }
            if changed {
                edits.push((pid, para::with_atoms(p, atoms)));
            }
        }
        if !found {
            return Err(err("noMatch"));
        }
        if edits.is_empty() {
            return Ok(());
        }
        self.edit(|tx, _| {
            for (pid, p) in edits {
                let (path, ..) = tx.atoms(pid)?;
                tx.replace_para(&path, p)?;
            }
            sync_in(tx, SyncMode::FromParts);
            Ok(caret)
        })?;
        self.fix_selection();
        Ok(())
    }

    /// Remove the data binding of the content control around the caret (its content stays).
    /// Returns whether it was bound.
    ///
    /// # Errors
    /// Stale document positions.
    pub fn unbind_control(&mut self) -> Result<bool> {
        let Some(target) = self.bindable() else {
            return Ok(false);
        };
        if target.cc().data_binding.is_none() {
            return Ok(false);
        }
        let caret = self.selection;
        self.edit(|tx, _| {
            match target {
                Target::One(mut cc, para_id, s) => {
                    cc.data_binding = None;
                    let (path, p, mut atoms) = tx.atoms(para_id)?;
                    atoms[s].1 = RunContent::ControlStart(cc);
                    tx.replace_para(&path, para::with_atoms(&p, atoms))?;
                }
                Target::Section(s) => map_section(tx, &s, &mut |k, _, cc| {
                    if k.is_none() {
                        cc.data_binding = None;
                    }
                })?,
            }
            Ok(caret)
        })?;
        Ok(true)
    }

    /// Text of the control around the caret.
    fn control_text(&self) -> Option<String> {
        let Some((_, para_id, s, e)) = self.control_span() else {
            let b = self.block_span_at(is_value)?;
            let lines: Option<Vec<String>> =
                (b.first..=b.last).map(|p| self.para_text(p)).collect();
            return lines.map(|l| l.join("\n"));
        };
        let p = bo_model::index::para_by_id(self.doc(), para_id)?;
        let atoms = para::flatten(p);
        let mut out = String::new();
        for (_, c) in atoms.get(s + 1..e)? {
            c.push_text(&mut out);
        }
        Some(out)
    }

    /// Binding status of the control around the caret: `Some(true)` bound to an existing
    /// node, `Some(false)` its node is missing, `None` not bound.
    #[must_use]
    pub fn control_binding_status(&self) -> Option<bool> {
        binding::status(self.doc(), self.bindable()?.cc())
    }
}

/// The position of the last step of a path.
fn position_of(node: &DataBinding) -> usize {
    xpath::XPath::parse(&node.xpath)
        .ok()
        .and_then(|p| p.steps.last().and_then(|s| s.positions.first().copied()))
        .unwrap_or(1)
}
