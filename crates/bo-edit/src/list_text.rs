//! The numbers of list paragraphs as text, for tables of contents and cross-references.
use crate::lists::effective_num;
use bo_model::index::{body_paragraphs, para_at};
use bo_model::list_counters::ListCounters;
use bo_model::{Document, NumFormat};

/// One number in the list a paragraph belongs to.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    /// The paragraph that has the number.
    para: usize,
    label: String,
    /// Levels whose numbers `label` shows itself (`%1.%2`), as bits.
    shows: u16,
}

/// The number of a list paragraph.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ListText {
    /// The label as shown: "1.", "1.2", "(a)".
    pub label: String,
    /// What follows it (§17.9.28 suff): `tab`, `space` or `nothing`.
    pub suffix: String,
    list: i32,
    /// This number and those above it, the topmost level first.
    chain: Vec<(u8, Part)>,
}

/// The numbers of the body paragraphs of `doc` (`None`: not numbered, or bulleted).
pub(crate) fn list_texts(doc: &Document) -> Vec<Option<ListText>> {
    let mut lists = ListCounters::default();
    let mut open: std::collections::HashMap<i32, Vec<(u8, Part)>> =
        std::collections::HashMap::new();
    let paths = body_paragraphs(doc);
    if doc.numbering.nums.is_empty() {
        return vec![None; paths.len()];
    }
    (paths.iter().enumerate())
        .map(|(para, path)| {
            let n = effective_num(doc, para_at(doc, path)?)?;
            let list = (doc.numbering.nums.iter())
                .find(|x| x.id == n.num_id)?
                .abstract_id;
            let (label, level) = lists.next(&doc.numbering, n)?;
            let chain = open.entry(list).or_default();
            chain.retain(|(l, _)| *l < n.ilvl);
            if matches!(level.format, NumFormat::Bullet | NumFormat::None) || label.is_empty() {
                return None;
            }
            let shows = (0..9u16)
                .filter(|k| level.text.contains(&format!("%{}", k + 1)))
                .fold(0, |m, k| m | 1 << k);
            chain.push((
                n.ilvl,
                Part {
                    para,
                    label: label.clone(),
                    shows,
                },
            ));
            Some(ListText {
                label,
                suffix: level.suffix.clone(),
                list,
                chain: chain.clone(),
            })
        })
        .collect()
}

/// How much of a number a reference shows (§17.16.5.51 REF).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Context {
    /// `\n`: the paragraph's own number.
    None,
    /// `\r`: with the numbers above it that differ from those of the paragraph `from`.
    Relative,
    /// `\w`: with all numbers above it.
    Full,
}

impl ListText {
    /// Its level in the list, from 0.
    pub fn level(&self) -> u8 {
        self.chain.last().map_or(0, |(l, _)| *l)
    }

    /// The number for a reference in a paragraph numbered `from`, without its last periods.
    pub fn number(&self, how: Context, from: Option<&ListText>) -> String {
        let Some((_, own)) = self.chain.last() else {
            return String::new();
        };
        let mut out = own.label.clone();
        let mut shown = own.shows;
        for (level, part) in self.chain.iter().rev().skip(1) {
            let shared = from.is_some_and(|f| {
                f.list == self.list && f.chain.iter().any(|(_, p)| p.para == part.para)
            });
            if how == Context::None || (how == Context::Relative && shared) {
                break;
            }
            // "1.2" shows the number above it already.
            if shown & (1 << level) == 0 {
                out.insert_str(0, &part.label);
                shown |= part.shows;
            }
        }
        out.trim_end_matches('.').trim().to_owned()
    }
}
