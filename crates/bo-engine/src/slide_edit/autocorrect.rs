//! AutoCorrect as you type in the text of slides, with the rules and the options BlueDoc uses
//! ([`bo_edit::autocorrect::correct`]).
//!
//! The editor sends its whole text after each key (`setText`) and names the character in
//! `typed`. A correction is a transaction of its own, so Undo right after it brings back what
//! was typed and nothing else.
//!
//! Keys can be on their way while a correction is made: their text does not have it yet. Each
//! `setText` names the last correction its editor has seen (`rev`), and the ones made since are
//! put into its text here.

use super::collab::SlideCollabOut;
use super::ops::{self, Tx};
use super::text::{self, FormatState, TextFormat};
use super::{
    action, apply_box, build, cell_shape, edit_table, find, format_state_at, node_clone,
    place_slide, refuse, rich, single, table_of, Outcome, SlideCommand, SlideEditResult,
    SlideEditor, SlideSel, R,
};
use crate::{Engine, EngineError};
use bo_edit::autocorrect::{correct, AutoList, Context, Correction, Rule, ENTER};
use bo_edit::AutoCorrectOptions;
use bo_model::slide::{Bullet, Presentation, ShapeNode, TextBody};
use serde::Deserialize;

/// Corrections remembered for text typed before the editor had them.
const PENDING: usize = 16;

/// Superscript of a raised ordinal suffix (§21.1.2.3.9 rPr@baseline), as Home > Superscript.
const RAISED: i32 = 30_000;

/// Where text is edited: slide, shape and table cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    slide: usize,
    id: u32,
    cell: Option<(usize, usize)>,
}

/// A change of the text: characters `start..end` became `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    start: usize,
    end: usize,
    text: String,
}

impl Hunk {
    /// How much longer the text is after it.
    fn delta(&self) -> isize {
        self.text.chars().count() as isize - (self.end - self.start) as isize
    }
}

/// A correction an editor may not have seen yet.
#[derive(Debug, Clone)]
struct Pending {
    rev: u64,
    place: Place,
    /// The text it was made in.
    before: String,
    /// What it changed, by position.
    hunks: Vec<Hunk>,
}

/// The latest correction, while Undo would take it back.
#[derive(Debug, Clone)]
struct Last {
    /// Its transaction.
    txn: u64,
    rule: Rule,
    place: Place,
    /// The caret before it (characters).
    caret: usize,
    /// The paragraph before and after it.
    typed: String,
    corrected: String,
}

/// Corrections made while typing.
#[derive(Debug, Default)]
pub(super) struct Corrections {
    rev: u64,
    pending: Vec<Pending>,
    last: Option<Last>,
}

impl Corrections {
    /// Number of corrections made so far.
    pub(super) fn rev(&self) -> u64 {
        self.rev
    }
}

fn shifted(at: usize, by: isize) -> usize {
    at.saturating_add_signed(by)
}

/// Puts the corrections `hunks`, made in `before`, into `typed`: the text of an editor that was
/// typed in meanwhile. What was typed over keeps the typed text. `sel`: its selection
/// (characters), moved along.
fn rebase(before: &str, hunks: &[Hunk], typed: &str, sel: &mut [usize; 2]) -> String {
    let old: Vec<char> = before.chars().collect();
    let mut new: Vec<char> = typed.chars().collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - head;
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let grown = new.len() as isize - old.len() as isize;
    let was = *sel;
    for h in hunks.iter().rev() {
        let by = if h.end <= head {
            0
        } else if h.start >= old.len() - tail {
            grown
        } else {
            continue;
        };
        let (a, b) = (shifted(h.start, by), shifted(h.end, by));
        new.splice(a..b, h.text.chars());
        for (s, was) in sel.iter_mut().zip(was) {
            if was >= b {
                *s = shifted(*s, h.delta());
            } else if was > a {
                *s = a;
            }
        }
    }
    new.into_iter().collect()
}

/// The paragraph `typed` corrects, for a caret after it: the index of the paragraph, the
/// position of its first character and the caret in it (bytes).
fn paragraph_at(value: &str, caret: usize, typed: char) -> Option<(usize, usize, usize)> {
    // Enter: the end of the paragraph before the new one.
    let at = if typed == ENTER {
        caret.checked_sub(1)?
    } else {
        caret
    };
    let mut first = 0;
    for (i, p) in value.split('\n').enumerate() {
        let len = p.chars().count();
        if at <= first + len {
            let byte = p.char_indices().nth(at - first).map_or(p.len(), |(b, _)| b);
            return (typed != ENTER || byte == p.len()).then_some((i, first, byte));
        }
        first += len + 1;
    }
    None
}

/// Applies `c` to paragraph `index` of `tb`; `first` is its first character in the text.
fn apply(tb: &mut TextBody, index: usize, first: usize, c: &Correction) {
    let Some(p) = tb.paragraphs.get_mut(index) else {
        return;
    };
    let mut value = text::para_text(p);
    let chars = |s: &str, byte: usize| s.get(..byte).map_or(0, |s| s.chars().count());
    let mut edits = c.edits.clone();
    edits.sort_by_key(|e| std::cmp::Reverse(e.start));
    if let Some((_, end)) = c.list {
        value.replace_range(..end.min(value.len()), "");
        *p = text::edit_paragraph(p, &value);
    }
    for e in &edits {
        value.replace_range(e.start..e.end, &e.text);
        *p = text::edit_paragraph(p, &value);
    }
    for e in edits.iter().filter(|e| e.superscript) {
        let a = first + chars(&value, e.start);
        let z = a + e.text.chars().count();
        text::map_runs_range(tb, a, z, &mut |r| r.baseline = Some(RAISED));
    }
    if let Some((a, z, bold)) = c.emphasis {
        let (a, z) = (first + chars(&value, a), first + chars(&value, z));
        text::map_runs_range(tb, a, z, &mut |r| {
            if bold {
                r.b = Some(true);
            } else {
                r.i = Some(true);
            }
        });
    }
    if let Some((kind, _)) = c.list {
        let value = Some(true);
        let format = match kind {
            AutoList::Bullet => TextFormat::Bullets { value },
            _ => TextFormat::Numbering { value },
        };
        text::apply_format_range(tb, &format, &FormatState::default(), 18.0, first, first);
        // §21.1.10.61 ST_TextAutonumberScheme.
        let scheme = match kind {
            AutoList::Bullet => return,
            AutoList::Decimal { paren: false } => "arabicPeriod",
            AutoList::Decimal { paren: true } => "arabicParenR",
            AutoList::Letter { paren: false } => "alphaLcPeriod",
            AutoList::Letter { paren: true } => "alphaLcParenR",
        };
        if let Some(pp) = tb.paragraphs.get_mut(index).and_then(|p| p.props.as_mut()) {
            pp.bullet = Some(Bullet::AutoNum {
                scheme: scheme.into(),
                start_at: None,
            });
        }
    }
}

/// The changes `c` makes to the text whose paragraph `para` starts at character `first`.
fn hunks(para: &str, first: usize, c: &Correction) -> Vec<Hunk> {
    let at = |byte: usize| first + para.get(..byte).map_or(0, |s| s.chars().count());
    let mut out: Vec<Hunk> = c
        .edits
        .iter()
        .map(|e| Hunk {
            start: at(e.start),
            end: at(e.end),
            text: e.text.clone(),
        })
        .chain(c.list.map(|(_, end)| Hunk {
            start: first,
            end: at(end),
            text: String::new(),
        }))
        .collect();
    out.sort_by_key(|h| h.start);
    out
}

/// Changes the text at `place` and fits its box again.
fn change_text(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    place: Place,
    fonts: &mut bo_text::FontManager,
    f: impl FnOnce(&mut TextBody),
) -> R<()> {
    if let Some((r, c)) = place.cell {
        return edit_table(tx, sel, place.id, |t| {
            let cell = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c));
            let Some(tb) = cell.and_then(|c| c.text.as_mut()) else {
                return false;
            };
            f(tb);
            true
        });
    }
    let placed = place_slide(tx.pres, place.slide);
    let Some(p) = find(&placed, place.id) else {
        return refuse("noShape");
    };
    let mut n = node_clone(tx.pres, place.slide, &p.path)?;
    let ShapeNode::Shape(s) = &mut n else {
        return refuse("noText");
    };
    let Some(tb) = s.text.as_mut() else {
        return refuse("noText");
    };
    f(tb);
    if let Some(b) = rich::autofit(tx.pres, place.slide, s, &p.b, fonts) {
        apply_box(tx.pres, place.slide, &mut n, p, &b);
    }
    tx.replace_node(place.slide, &p.path, n)?;
    Ok(())
}

/// The character before the caret already starts a list, or its text already is a link.
fn has_already(
    pres: &Presentation,
    place: Place,
    first: usize,
    c: &Correction,
    para: &str,
) -> bool {
    let placed = place_slide(pres, place.slide);
    let shape = match place.cell {
        Some(rc) => table_of(pres, place.slide, place.id).map(|t| cell_shape(&t, rc)),
        None => {
            match find(&placed, place.id).and_then(|p| ops::node_at(pres, place.slide, &p.path)) {
                Some(ShapeNode::Shape(s)) => Some((**s).clone()),
                _ => None,
            }
        }
    };
    let Some(mut s) = shape else { return true };
    if let Some((kind, _)) = c.list {
        let state = format_state_at(pres, place.slide, &s, Some((first, first)));
        // "1. " turns the bullets of a content placeholder into numbers.
        return state.numbering || (kind == AutoList::Bullet && state.bullets);
    }
    if let (Some((a, z, _)), Some(tb)) = (&c.link, s.text.as_mut()) {
        let at = |byte: usize| first + para.get(..byte).map_or(0, |s| s.chars().count());
        let mut linked = false;
        text::map_runs_range(tb, at(*a), at(*z), &mut |r| {
            linked |= r.extra.iter().any(|e| e.xml.local() == "hlinkClick");
        });
        return linked;
    }
    false
}

/// Corrects the text at `place` after `typed` was typed before `caret`.
fn correct_typed(
    ed: &mut SlideEditor,
    pres: &mut Presentation,
    fonts: &mut bo_text::FontManager,
    out: &mut Outcome,
    opts: &AutoCorrectOptions,
    (place, value, caret, typed): (Place, &str, usize, char),
) -> Option<Rule> {
    let (index, first, byte) = paragraph_at(value, caret, typed)?;
    let para = value.split('\n').nth(index)?;
    let ctx = Context {
        in_table: place.cell.is_some(),
        list: false,
    };
    let c = correct(para, byte, typed, &ctx, opts)?;
    if has_already(pres, place, first, &c, para) {
        return None;
    }
    let link = match &c.link {
        // Links of table cells cannot be made yet (see `action::set_action`).
        Some((_, _, url)) if place.cell.is_some() || !action::allowed_url(url) => return None,
        Some((a, z, url)) => {
            let at = |byte: usize| first + para.get(..byte).map_or(0, |s| s.chars().count());
            let spec = action::ActionSpec {
                target: super::present::LinkAction::Url { url: url.clone() },
                tooltip: None,
                highlight: false,
                sound: action::SoundSpec::Keep,
            };
            let range = rich::TextSel {
                id: place.id,
                start: at(*a),
                end: at(*z),
                cell: None,
            };
            Some((range, spec))
        }
        None => None,
    };
    let before = ed.undo.last().map(|t| t.id);
    ed.mutate(pres, out, |tx, sel| match &link {
        Some((range, spec)) => {
            action::set_action(tx, sel, Some(*range), action::Trigger::Click, spec)
        }
        None => change_text(tx, sel, place, fonts, |tb| apply(tb, index, first, &c)),
    });
    let txn = ed
        .undo
        .last()
        .map(|t| t.id)
        .filter(|t| Some(*t) != before)?;
    let hunks = hunks(para, first, &c);
    let by: isize = hunks.iter().map(Hunk::delta).sum();
    let end = shifted(caret, by);
    ed.text = Some(rich::TextSel {
        id: place.id,
        start: end,
        end,
        cell: place.cell,
    });
    let mut corrected = para.to_owned();
    for e in c.edits.iter().rev() {
        corrected.replace_range(e.start..e.end, &e.text);
    }
    let log = &mut ed.corrections;
    log.last = Some(Last {
        txn,
        rule: c.rule,
        place,
        caret,
        typed: para.to_owned(),
        corrected,
    });
    log.rev += 1;
    if log.pending.len() == PENDING {
        log.pending.remove(0);
    }
    log.pending.push(Pending {
        rev: log.rev,
        place,
        before: value.to_owned(),
        hunks,
    });
    Some(c.rule)
}

/// What two commands in a row share with the other replicas.
fn both(first: Option<SlideCollabOut>, mut second: SlideCollabOut) -> SlideCollabOut {
    if let Some(first) = first {
        let mut all = first.change;
        let last = std::mem::take(&mut second.change);
        all.slides.extend(last.slides);
        all.shapes.extend(last.shapes);
        all.blobs.extend(last.blobs);
        all.meta.extend(last.meta);
        second.change = all;
    }
    second
}

/// The keys of a command this module looks at.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fields {
    /// `setText`: the character just typed.
    #[serde(default)]
    typed: Option<String>,
    /// `setText`: the last correction the editor knows.
    #[serde(default)]
    rev: Option<u64>,
    /// `autoCorrect`: new options.
    #[serde(default)]
    options: Option<Box<AutoCorrectOptions>>,
    /// `autoCorrect`: back to the defaults.
    #[serde(default)]
    reset: bool,
}

impl Engine {
    /// `autoCorrect` (the options), and AutoCorrect around `setText`, `undo` and `redo`; `None`
    /// for what is run as it is.
    pub(super) fn slide_autocorrect_json(&mut self, json: &str) -> Option<crate::Result<String>> {
        #[derive(Deserialize)]
        struct Name<'a> {
            #[serde(borrow)]
            cmd: std::borrow::Cow<'a, str>,
        }
        let name: Name<'_> = serde_json::from_str(json).ok()?;
        let r = match name.cmd.as_ref() {
            "autoCorrect" => match serde_json::from_str(json) {
                Ok(f) => self.slide_autocorrect_options(f),
                Err(e) => Err(EngineError::BadCommand(e.to_string())),
            },
            "setText" => {
                let f: Fields = serde_json::from_str(json).ok()?;
                if f.typed.is_none() && f.rev.is_none() {
                    return None;
                }
                match serde_json::from_str(json) {
                    Ok(cmd) => self.slide_type_text(cmd, &f),
                    Err(e) => Err(EngineError::BadCommand(e.to_string())),
                }
            }
            "textExit" => {
                self.slides.corrections.pending.clear();
                return None;
            }
            "undo" => self.slide_undo_correction(),
            "redo" => {
                self.slides.corrections.pending.clear();
                return None;
            }
            _ => return None,
        };
        Some(r.map(|r| serde_json::to_string(&r).unwrap_or_default()))
    }

    fn slide_autocorrect_options(&mut self, f: Fields) -> crate::Result<SlideEditResult> {
        if f.reset {
            self.autocorrect = Some(AutoCorrectOptions::default());
        } else if let Some(o) = f.options {
            self.autocorrect = Some(*o);
        }
        let mut r = self.slide_command(SlideCommand::State)?;
        // Off until a host sets it, as in documents.
        r.autocorrect = Some(Box::new(self.autocorrect.clone().unwrap_or_else(|| {
            AutoCorrectOptions {
                enabled: false,
                ..AutoCorrectOptions::default()
            }
        })));
        Ok(r)
    }

    /// `setText` from an editor: over the corrections it has not seen, then corrected.
    fn slide_type_text(
        &mut self,
        mut cmd: SlideCommand,
        f: &Fields,
    ) -> crate::Result<SlideEditResult> {
        let mut job = None;
        if let SlideCommand::SetText {
            id,
            text: value,
            sel,
            cell,
            ..
        } = &mut cmd
        {
            let ed = &self.slides;
            let id = (*id)
                .or(ed.text.filter(|_| cell.is_some()).map(|t| t.id))
                .or(single(&ed.sel.ids));
            if let Some(id) = id {
                let place = Place {
                    slide: ed.sel.slide,
                    id,
                    cell: cell.map(|[r, c]| (r, c)),
                };
                let clean = value.replace("\r\n", "\n").replace('\r', "\n");
                let mut at = sel.map(|s| s.map(|o| text::char_offset(&clean, o)));
                let mut now = clean;
                // Another text: an editor that opened after the corrections.
                if ed.text.map(|t| (t.id, t.cell)) != Some((place.id, place.cell)) {
                    self.slides.corrections.pending.clear();
                }
                // No number: typed before the editor got its first answer.
                let known = f.rev.unwrap_or(0);
                for p in &self.slides.corrections.pending {
                    if p.rev > known && p.place == place {
                        let mut unused = [0, 0];
                        let sel = at.as_mut().unwrap_or(&mut unused);
                        now = rebase(&p.before, &p.hunks, &now, sel);
                    }
                }
                *sel = at.map(|s| s.map(|o| text::utf16_offset(&now, o)));
                value.clone_from(&now);
                if let Some([a, _]) = at.filter(|[a, b]| a == b) {
                    job = Some((place, now, a));
                }
            }
        }
        let first = self.slide_command(cmd)?;
        let mut letters = f.typed.as_deref().unwrap_or_default().chars();
        let (Some(typed), None) = (letters.next(), letters.next()) else {
            return Ok(first);
        };
        let Some((place, value, caret)) = job.filter(|_| first.error.is_none()) else {
            return Ok(first);
        };
        let Some(opts) = self.autocorrect.clone().filter(|o| o.enabled) else {
            return Ok(first);
        };
        if self.slides.in_any_master_view() {
            return Ok(first);
        }
        // New part names of a collaborating replica never clash with another's.
        let _salt = build::salt_names(
            self.slide_collab
                .as_ref()
                .map(|c| build::salt_of(c.client_id())),
        );
        let mut out = Outcome::default();
        let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
        let rule = correct_typed(
            &mut self.slides,
            pres,
            &mut self.fonts,
            &mut out,
            &opts,
            (place, &value, caret, typed),
        );
        if rule.is_none() {
            return Ok(first);
        }
        let mut r = self.finish_slide_command(out)?;
        r.collab = self
            .slide_collab_after_edit()
            .map(|second| both(first.collab, second));
        for i in first.dirty {
            if !r.dirty.contains(&i) {
                r.dirty.push(i);
            }
        }
        r.slides_changed |= first.slides_changed;
        r.corrected = rule;
        Ok(r)
    }

    /// Undo; of the correction just made: the caret goes back to where it was typed, and the
    /// word is not corrected again (Exceptions: "Automatically add words to list").
    fn slide_undo_correction(&mut self) -> crate::Result<SlideEditResult> {
        let ed = &mut self.slides;
        ed.corrections.pending.clear();
        let top = ed.undo.last().map(|t| t.id);
        let last = ed.corrections.last.take_if(|l| Some(l.txn) == top);
        let editing = ed.text.is_some();
        let mut r = self.slide_command(SlideCommand::Undo)?;
        let Some(l) = last.filter(|_| r.error.is_none()) else {
            return Ok(r);
        };
        self.ac_learn(l.rule, &l.corrected, &l.typed);
        if editing && self.slides.sel.slide == l.place.slide {
            self.slides.text = Some(rich::TextSel {
                id: l.place.id,
                start: l.caret,
                end: l.caret,
                cell: l.place.cell,
            });
            let now = self.slide_command(SlideCommand::State)?;
            r.text_edit = now.text_edit;
            r.format = now.format;
        }
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hunk(start: usize, end: usize, text: &str) -> Hunk {
        Hunk {
            start,
            end,
            text: text.into(),
        }
    }

    #[test]
    fn corrections_go_into_text_typed_meanwhile() {
        // "teh " was corrected while "x" was typed.
        let mut sel = [5, 5];
        let h = [hunk(0, 3, "the")];
        assert_eq!(rebase("teh ", &h, "teh x", &mut sel), "the x");
        assert_eq!(sel, [5, 5]);
        // The marker of a list goes, the caret with it.
        let mut sel = [4, 4];
        assert_eq!(rebase("1. ", &[hunk(0, 3, "")], "1. x", &mut sel), "x");
        assert_eq!(sel, [1, 1]);
        // Typed before the correction: it moves along.
        let mut sel = [1, 1];
        let h = [hunk(2, 4, "“”"), hunk(5, 6, "")];
        assert_eq!(rebase("a \"\" b", &h, "xa \"\" b", &mut sel), "xa “” ");
        assert_eq!(sel, [1, 1]);
        // The corrected word itself was changed: as typed.
        let mut sel = [2, 2];
        let h = [hunk(0, 3, "the")];
        assert_eq!(rebase("teh ", &h, "te ", &mut sel), "te ");
        assert_eq!(sel, [2, 2]);
    }

    #[test]
    fn the_paragraph_and_caret_of_a_typed_character() {
        assert_eq!(paragraph_at("Một\nhai ", 8, ' '), Some((1, 4, 4)));
        assert_eq!(paragraph_at("Một ", 4, ' '), Some((0, 0, 6)));
        // Enter ends the paragraph before the new one.
        assert_eq!(paragraph_at("teh\n", 4, ENTER), Some((0, 0, 3)));
        assert_eq!(paragraph_at("a\nb\nc", 4, ENTER), Some((1, 2, 1)));
        assert_eq!(paragraph_at("abc", 1, ENTER), None);
    }
}
