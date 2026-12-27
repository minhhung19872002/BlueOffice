//! Print Selection of BlueDoc (CORE-PRINT-001): the selected text laid out on its own, from
//! the top of the first sheet, with the list numbers it has in the document.

use super::{Logical, PageChoice, PrintOptions};
use crate::{Engine, EngineError, Result};
use bo_edit::{effective_para, Selection};
use bo_layout::ListCounters;
use bo_model::index::{body_paragraphs, para_at, para_at_mut};
use bo_model::{Document, NumRef, Numbering};

fn abstract_of(n: &Numbering, num: NumRef) -> Option<i32> {
    n.nums
        .iter()
        .find(|x| x.id == num.num_id)
        .map(|x| x.abstract_id)
}

/// List reference of body paragraph `path` (its own or its style's; §17.9.18 numPr).
fn list_of(doc: &Document, path: &[usize]) -> Option<NumRef> {
    let p = para_at(doc, path)?;
    effective_para(doc, &p.props).num.filter(|n| n.num_id != 0)
}

/// Gives the paragraphs of `part` — paragraphs `first`… of `doc` — the numbers they have in
/// `doc` (§17.9.15 num with §17.9.26 startOverride where the count differs).
fn keep_numbers(doc: &Document, first: usize, part: &mut Document) {
    let mut real = ListCounters::default();
    let paths = body_paragraphs(doc);
    let count = |c: &mut ListCounters, doc: &Document, path: &[usize]| {
        let n = list_of(doc, path)?;
        c.next(&doc.numbering, n)?;
        Some((n, c.values(abstract_of(&doc.numbering, n)?)))
    };
    for path in paths.iter().take(first) {
        count(&mut real, doc, path);
    }
    let mut shown = ListCounters::default();
    let kept = body_paragraphs(part);
    for (path, own) in paths.iter().skip(first).zip(kept) {
        let Some((n, want)) = count(&mut real, doc, path) else {
            continue;
        };
        let il = usize::from(n.ilvl.min(8));
        let before = shown.clone();
        let have = count(&mut shown, part, &own).map(|h| h.1);
        if have.is_some_and(|h| h[..=il] == want[..=il]) {
            continue;
        }
        shown = before;
        let Some(abs) = abstract_of(&part.numbering, n) else {
            continue;
        };
        // Upper levels not counted here yet show their start: "2." above "2.3".
        let counted = shown.values(abs);
        if let Some(a) = part.numbering.abstracts.iter_mut().find(|a| a.id == abs) {
            for l in &mut a.levels {
                let k = usize::from(l.ilvl);
                if k < il && counted[k] == 0 && want[k] > 0 {
                    l.start = want[k];
                }
            }
        }
        let id = part.numbering.nums.iter().map(|x| x.id).max().unwrap_or(0) + 1;
        if let Some(mut num) = part
            .numbering
            .nums
            .iter()
            .find(|x| x.id == n.num_id)
            .cloned()
        {
            num.id = id;
            num.start_overrides = vec![(n.ilvl, want[il])];
            part.numbering.nums.push(num);
        }
        if let Some(p) = para_at_mut(part, &own) {
            p.props.num = Some(NumRef {
                num_id: id,
                ilvl: n.ilvl,
            });
        }
        count(&mut shown, part, &own);
    }
}

impl Engine {
    /// The selection as a document of its own; `None` when nothing is selected.
    fn selection_document(&self) -> Option<Document> {
        let s = self.session.as_ref()?;
        let ranges = self.selected_ranges();
        let ranges: Vec<Selection> = if ranges.is_empty() {
            vec![s.selection()]
        } else {
            ranges
        };
        let mut out: Option<Document> = None;
        for r in ranges {
            let Some(mut part) = s.range_document(r) else {
                continue;
            };
            keep_numbers(s.doc(), r.ordered().0.para, &mut part);
            match &mut out {
                None => out = Some(part),
                // Several ranges follow each other (their lists are numbered apart).
                Some(d) => {
                    let used = d.numbering.nums.iter().map(|n| n.id).max().unwrap_or(0);
                    let paths = body_paragraphs(&part);
                    for path in &paths {
                        let Some(n) = list_of(&part, path) else {
                            continue;
                        };
                        if s.doc().numbering.nums.iter().any(|x| x.id == n.num_id) {
                            continue;
                        }
                        if let Some(p) = para_at_mut(&mut part, path) {
                            p.props.num = Some(NumRef {
                                num_id: n.num_id + used,
                                ilvl: n.ilvl,
                            });
                        }
                    }
                    for n in &part.numbering.nums {
                        if !s.doc().numbering.nums.iter().any(|x| x.id == n.id) {
                            let mut n = n.clone();
                            n.id += used;
                            d.numbering.nums.push(n);
                        }
                    }
                    d.sections.extend(part.sections.into_iter().map(|mut x| {
                        x.break_type = bo_model::SectionBreak::Continuous;
                        x
                    }));
                }
            }
        }
        out
    }

    /// Pages of the selected text.
    pub(super) fn selection_print_pages(&mut self, o: &PrintOptions) -> Result<Vec<Logical>> {
        let doc = self
            .selection_document()
            .ok_or_else(|| EngineError::BadCommand("print: nothing is selected".into()))?;
        let env = self.session.as_ref().map(|s| s.field_env().clone());
        // An engine of its own with the same fonts: the open document's layout stays.
        let mut e = Engine {
            fonts: std::mem::take(&mut self.fonts),
            clock_fixed: self.clock_fixed,
            utc_offset_min: self.utc_offset_min,
            markup: self.markup.clone(),
            view: self.view,
            ..Engine::default()
        };
        let run = || {
            e.load(doc, &self.name)?;
            if let (Some(s), Some(env)) = (e.session.as_mut(), env) {
                s.set_field_env(env);
            }
            let mut all = o.clone();
            all.pages = PageChoice::All;
            e.doc_print_pages(&all)
        };
        let pages = run();
        self.fonts = std::mem::take(&mut e.fonts);
        pages
    }
}
