//! Language of typed text (ECMA-376 Part 1, §21.1.2.3.9 rPr@lang), as desktop presentation
//! programs choose it: the language of the keyboard when the app knows it, else that of the text
//! around, else the presentation's own (§19.2.1.8 defaultTextStyle › defPPr › defRPr@lang).
//!
//! Vietnamese is mostly typed through an input method on an English keyboard, so the sentence
//! being typed decides in the end when it is plainly Vietnamese or English
//! ([`bo_spell::lang::detect`]). Text in any other language changes with the keyboard only.

use super::build::LANG;
use super::text::{self, merge_runs, para_text, run_len, split_at};
use bo_model::slide::{
    GraphicContent, Paragraph, Presentation, RunProps, ShapeNode, TextBody, TextRun,
};
use std::ops::Range;

/// The language new text of `pres` has.
pub(super) fn deck_lang(pres: &Presentation) -> String {
    pres.default_text_style
        .as_ref()
        .and_then(|s| s.def.as_ref())
        .and_then(|p| p.def_rpr.as_ref())
        .and_then(|r| r.lang.clone())
        .filter(|l| !l.is_empty())
        .unwrap_or_else(|| LANG.to_owned())
}

/// A language tag (`en-US`): letters, digits and hyphens.
pub(super) fn valid(tag: &str) -> bool {
    (2..=35).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn primary(tag: &str) -> String {
    tag.split('-').next().unwrap_or(tag).to_ascii_lowercase()
}

/// Untagged, Vietnamese or English: the languages told apart here.
fn guessed(p: &RunProps) -> bool {
    p.lang
        .as_deref()
        .is_none_or(|l| matches!(primary(l).as_str(), "vi" | "en"))
}

fn props_mut(r: &mut TextRun) -> Option<&mut RunProps> {
    match r {
        TextRun::Run { props, .. } => Some(props),
        _ => None,
    }
}

/// Tags characters `range` of `p` with `lang`: all of them, or (`!all`) those in a language told
/// apart here. Another tag of the same language stays: British English is English.
fn tag(p: &mut Paragraph, range: Range<usize>, lang: &str, all: bool) {
    let differs = |r: &RunProps| {
        (all || guessed(r)) && r.lang.as_deref().map(primary).as_deref() != Some(&*primary(lang))
    };
    split_at(p, range.start);
    split_at(p, range.end);
    let mut at = 0;
    for r in &mut p.runs {
        let from = at;
        at += run_len(r);
        if from < range.start || at > range.end {
            continue;
        }
        if let Some(props) = props_mut(r).filter(|r| differs(r)) {
            props.lang = Some(lang.to_owned());
        }
    }
    p.runs = merge_runs(std::mem::take(&mut p.runs));
}

/// The sentence around `changed`.
fn sentence(chars: &[char], changed: &Range<usize>) -> Range<usize> {
    let ends = |c: &char| matches!(c, '.' | '!' | '?' | '\n' | '\u{b}' | '\u{2028}');
    // The mark just typed belongs to the sentence before it.
    let probe = changed.start.min(chars.len());
    let start = chars[..probe].iter().rposition(ends).map_or(0, |i| i + 1);
    let from = changed.end.clamp(start, chars.len());
    let end = chars[from..]
        .iter()
        .position(ends)
        .map_or(chars.len(), |i| from + i + 1);
    start..end
}

/// [`text::set_text`] with the language of what is new. `keyboard`: the input language, when the
/// app knows it.
pub(super) fn set_text(tb: &mut TextBody, value: &str, keyboard: Option<&str>) {
    let before = tb.paragraphs.clone();
    text::set_text(tb, value);
    tag_typed(tb, &before, keyboard);
}

/// Chooses the language of the text that `tb` has and `before` had not.
fn tag_typed(tb: &mut TextBody, before: &[Paragraph], keyboard: Option<&str>) {
    let old: Vec<String> = before.iter().map(para_text).collect();
    let new: Vec<String> = tb.paragraphs.iter().map(para_text).collect();
    let pre = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let most = old.len().min(new.len()) - pre;
    let suf = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(most)
        .take_while(|(a, b)| a == b)
        .count();
    let changed_paras = pre..new.len() - suf;
    for (i, (text, p)) in new.iter().zip(&mut tb.paragraphs).enumerate() {
        if !changed_paras.contains(&i) {
            continue;
        }
        let chars: Vec<char> = text.chars().collect();
        let was: Vec<char> = old
            .get(i)
            .filter(|_| i < old.len() - suf)
            .map(|s| s.chars().collect())
            .unwrap_or_default();
        let a = was.iter().zip(&chars).take_while(|(x, y)| x == y).count();
        let most = was.len().min(chars.len()) - a;
        let z = was
            .iter()
            .rev()
            .zip(chars.iter().rev())
            .take(most)
            .take_while(|(x, y)| x == y)
            .count();
        let changed = a..chars.len() - z;
        if let Some(k) = keyboard.filter(|k| valid(k)) {
            tag(p, changed.clone(), k, true);
        }
        let s = sentence(&chars, &changed);
        let text: String = chars[s.clone()].iter().collect();
        if let Some(l) = bo_spell::lang::detect(&text) {
            tag(p, s.clone(), l, false);
        }
        // What is typed next goes on in the language of the last run.
        let last = p.runs.iter().rev().find_map(|r| match r {
            TextRun::Run { props, .. } => props.lang.clone(),
            _ => None,
        });
        if let (Some(l), Some(end)) = (last, p.end_props.as_mut()) {
            end.lang = Some(l);
        }
    }
}

/// Gives the text of a new object, made from a template, the presentation's language instead of
/// the template's.
pub(super) fn adopt(n: &mut ShapeNode, lang: &str) {
    let body = |tb: &mut TextBody| {
        for p in &mut tb.paragraphs {
            let runs = p.runs.iter_mut().filter_map(props_mut);
            for r in runs.chain(p.end_props.as_mut()) {
                if r.lang.as_deref() == Some(LANG) {
                    r.lang = Some(lang.to_owned());
                }
            }
        }
        tag_typed(tb, &[], None);
    };
    match n {
        ShapeNode::Shape(s) => {
            if let Some(tb) = &mut s.text {
                body(tb);
            }
        }
        ShapeNode::Group(g) => {
            for c in &mut g.children {
                adopt(c, lang);
            }
        }
        ShapeNode::Frame(f) => {
            if let GraphicContent::Table(t) = &mut f.content {
                for c in t.rows.iter_mut().flat_map(|r| &mut r.cells) {
                    if let Some(tb) = &mut c.text {
                        body(tb);
                    }
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(text: &str, lang: &str) -> TextBody {
        let props = RunProps {
            lang: Some(lang.into()),
            ..RunProps::default()
        };
        TextBody {
            paragraphs: vec![Paragraph {
                runs: if text.is_empty() {
                    Vec::new()
                } else {
                    vec![TextRun::Run {
                        props: props.clone(),
                        text: text.into(),
                    }]
                },
                end_props: Some(props),
                ..Paragraph::default()
            }],
            ..TextBody::default()
        }
    }

    fn type_text(tb: &mut TextBody, text: &str, keyboard: Option<&str>) {
        set_text(tb, text, keyboard);
    }

    fn langs(tb: &TextBody) -> Vec<(String, String)> {
        tb.paragraphs
            .iter()
            .flat_map(|p| &p.runs)
            .filter_map(|r| match r {
                TextRun::Run { props, text } => {
                    Some((text.clone(), props.lang.clone().unwrap_or_default()))
                }
                _ => None,
            })
            .collect()
    }

    fn one(text: &str, lang: &str) -> Vec<(String, String)> {
        vec![(text.into(), lang.into())]
    }

    #[test]
    fn letter_by_letter_vietnamese_is_recognised_in_an_english_deck() {
        let mut tb = body("", "en-US");
        let text = "Xin chào các bạn";
        for i in 1..=text.chars().count() {
            let part: String = text.chars().take(i).collect();
            type_text(&mut tb, &part, None);
        }
        assert_eq!(langs(&tb), one(text, "vi-VN"));
        // The next words go on in Vietnamese, letters without marks too.
        type_text(&mut tb, "Xin chào các bạn. Hoa", None);
        assert_eq!(langs(&tb), one("Xin chào các bạn. Hoa", "vi-VN"));
    }

    #[test]
    fn english_is_recognised_in_a_vietnamese_deck_and_stays_english_in_an_english_one() {
        let mut tb = body("", "vi-VN");
        type_text(&mut tb, "The quick fox", None);
        assert_eq!(langs(&tb), one("The quick fox", "en-US"));
        let mut tb = body("", "en-US");
        type_text(&mut tb, "Second", None);
        assert_eq!(langs(&tb), one("Second", "en-US"));
        // A Vietnamese name in an English sentence changes nothing.
        type_text(&mut tb, "Second talk with Mr Nguyễn today", None);
        assert_eq!(langs(&tb), one("Second talk with Mr Nguyễn today", "en-US"));
    }

    #[test]
    fn each_sentence_has_its_language() {
        let mut tb = body("The quick brown fox.", "en-US");
        type_text(&mut tb, "The quick brown fox. Xin chào", None);
        assert_eq!(
            langs(&tb),
            [
                ("The quick brown fox.".into(), "en-US".into()),
                (" Xin chào".into(), "vi-VN".into())
            ]
        );
    }

    #[test]
    fn the_keyboard_decides_for_short_text_and_other_languages_stay() {
        let mut tb = body("", "vi-VN");
        type_text(&mut tb, "Hello", Some("en-GB"));
        assert_eq!(langs(&tb), one("Hello", "en-GB"));
        type_text(&mut tb, "Hello there my friends", None);
        assert_eq!(langs(&tb), one("Hello there my friends", "en-GB"));
        let mut tb = body("Bonjour", "fr-FR");
        type_text(&mut tb, "Bonjour with the wonderful friends", Some("en-US"));
        assert_eq!(
            langs(&tb),
            [
                ("Bonjour".into(), "fr-FR".into()),
                (" with the wonderful friends".into(), "en-US".into())
            ]
        );
    }
}
