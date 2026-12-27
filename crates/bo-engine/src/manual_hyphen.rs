//! Manual hyphenation of BlueDoc: `{"cmd":"hyphenCandidate","from":{"p","o"}}` answers
//! `{"hyphenCandidate": {"start":{"p","o"},"word","points","point"}|null}`: the first word from there on
//! that automatic hyphenation (ECMA-376 Part 1, §17.15.1.10) would break at the end of its line. The
//! host asks about it and puts an optional hyphen (§17.3.3.29 softHyphen) where the user says.

use crate::nav;
use crate::Engine;
use bo_edit::Pos;
use bo_layout::{hyphenation_points, LayoutDocument};
use serde_json::{json, Value};

/// The first broken word at or after `from`: paragraph, start, letters and where it is broken.
fn broken_word(
    layout: &LayoutDocument,
    from: Pos,
    text: impl Fn(usize) -> Option<String>,
) -> Option<(usize, usize, String, usize)> {
    for (_, line) in nav::body_lines(layout) {
        let Some(para) = nav::body_id(line).filter(|p| *p >= from.para) else {
            continue;
        };
        let end = line.end as usize;
        let Some(t) = text(para) else { continue };
        let bytes = t.as_bytes();
        let letter = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_alphabetic);
        if end == 0 || !letter(end - 1) || !letter(end) {
            continue;
        }
        let start = (0..end).rev().take_while(|i| letter(*i)).last();
        let start = start.unwrap_or(end);
        if para == from.para && start < from.offset {
            continue;
        }
        let stop = (end..bytes.len()).take_while(|i| letter(*i)).last();
        let word = t[start..=stop.unwrap_or(end)].to_owned();
        // A word longer than its line is cut anywhere, without a hyphen.
        if hyphenation_points(&word).contains(&(end - start)) {
            return Some((para, start, word, end - start));
        }
    }
    None
}

impl Engine {
    /// Runs `hyphenCandidate`; `None`: another command.
    pub(crate) fn manual_hyphen_command(&mut self, v: &Value) -> Option<String> {
        if v.get("cmd").and_then(Value::as_str) != Some("hyphenCandidate") {
            return None;
        }
        let from = v
            .get("from")
            .and_then(|f| serde_json::from_value(f.clone()).ok());
        let found = self.hyphen_candidate(from.unwrap_or_default());
        Some(json!({ "hyphenCandidate": found }).to_string())
    }

    fn hyphen_candidate(&mut self, from: Pos) -> Option<Value> {
        let mut doc = self.document()?.clone();
        doc.hyphenation.auto = true;
        // Another engine lays the copy out, with the fonts of this one.
        let mut lone = Engine::new();
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        let found = lone.load(doc, "hyphens.docx").ok().and_then(|_| {
            let s = lone.session.as_ref()?;
            broken_word(lone.layout()?, from, |p| s.para_text(p))
        });
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        let (para, start, word, at) = found?;
        let points = hyphenation_points(&word);
        Some(json!({ "start": Pos::new(para, start), "word": word, "points": points, "point": at }))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn words_at_line_ends_are_offered_and_broken_at_an_optional_hyphen() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").unwrap();
        let text = "international representation of understanding ".repeat(12);
        e.command_json(&json!({ "cmd": "insertText", "text": text }).to_string())
            .unwrap();
        let ask = |e: &mut Engine, para: usize, offset: usize| -> Value {
            let q = json!({ "cmd": "hyphenCandidate", "from": { "p": para, "o": offset } });
            let r: Value = serde_json::from_str(&e.command_json(&q.to_string()).unwrap()).unwrap();
            r["hyphenCandidate"].clone()
        };
        let first = ask(&mut e, 0, 0);
        let word = first["word"].as_str().unwrap().to_owned();
        assert!(text.contains(&word), "{word}");
        let at = first["point"].as_u64().unwrap();
        assert!(first["points"].as_array().unwrap().contains(&json!(at)));
        let start = first["start"]["o"].as_u64().unwrap();
        // Nothing changed so far, and the next question goes on after the word.
        #[allow(clippy::cast_possible_truncation)]
        let next = ask(&mut e, 0, start as usize + word.len());
        assert!(next["start"]["o"].as_u64().unwrap() > start);
        // The optional hyphen ends the line there without automatic hyphenation.
        let p = json!({ "p": 0, "o": start + at });
        for c in [
            json!({ "cmd": "setSelection", "selection": { "anchor": p, "focus": p } }),
            json!({ "cmd": "insertText", "text": "\u{AD}" }),
        ] {
            e.command_json(&c.to_string()).unwrap();
        }
        #[allow(clippy::cast_possible_truncation)]
        let end = (start + at) as u32 + 2;
        let lines = nav::body_lines(e.layout().unwrap());
        let ends: Vec<u32> = lines.iter().map(|(_, l)| l.end).collect();
        // The hyphen itself may be counted to the end of its line or not.
        let broken = ends.iter().any(|&e| e == end || e + 2 == end);
        assert!(broken, "{word} at {start}+{at}: {end} of {ends:?}");
        let docx = e.save_docx().unwrap();
        assert!(docx.len() > 1000);
    }
}
