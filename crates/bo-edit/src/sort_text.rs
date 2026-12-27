//! Home › Sort on paragraphs with all the choices of the Sort Text dialog: up to three keys (the
//! paragraph or one of its fields), a header paragraph, the field separator, upper case
//! first, and the alphabet. One undo step; each paragraph keeps its formatting.

use crate::collate;
use crate::sort_by::{first_date, first_number, SortType};
use crate::{EditError, Pos, Result, Selection, Session};
use bo_model::Paragraph;
use serde::Deserialize;
use std::cmp::Ordering;

/// One key of a text sort.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextKey {
    /// The field compared (0-based); absent: the whole paragraph.
    pub field: Option<usize>,
    /// What it is compared as.
    pub by: SortType,
    /// Largest first.
    pub descending: bool,
}

/// The choices of the Sort Text dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TextSort {
    /// Keys, the most important first.
    pub keys: Vec<TextKey>,
    /// What ends a field: a tab when empty.
    pub separator: String,
    /// The first paragraph is a heading of the list and stays.
    pub header: bool,
    /// Upper case before lower case of the same word.
    pub case_sensitive: bool,
    /// Numeric dates are day / month / year.
    pub day_first: bool,
    /// Letters with marks sort as their base letter (English), else after it (Vietnamese).
    pub plain_letters: bool,
}

/// The value of a key in one paragraph; `None`: nothing to compare.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Text(String),
    Number(f64),
}

impl TextSort {
    fn value(&self, key: &TextKey, text: &str) -> Option<Value> {
        let sep = if self.separator.is_empty() {
            "\t"
        } else {
            &self.separator
        };
        let part = match key.field {
            Some(n) => text.split(sep).nth(n).unwrap_or_default(),
            None => text,
        }
        .trim();
        match key.by {
            SortType::Text => (!part.is_empty()).then(|| Value::Text(part.to_owned())),
            SortType::Number => first_number(part).map(Value::Number),
            SortType::Date => first_date(part, self.day_first).map(|d| Value::Number(d as f64)),
        }
    }

    fn compare(&self, a: &[Option<Value>], b: &[Option<Value>]) -> Ordering {
        for (key, (x, y)) in self.keys.iter().zip(a.iter().zip(b)) {
            let o = match (x, y) {
                (Some(Value::Text(x)), Some(Value::Text(y))) => {
                    collate::text_cmp(x, y, self.plain_letters, self.case_sensitive)
                }
                (Some(Value::Number(x)), Some(Value::Number(y))) => {
                    x.partial_cmp(y).unwrap_or(Ordering::Equal)
                }
                // Paragraphs without the key come first.
                (x, y) => x.is_some().cmp(&y.is_some()),
            };
            let o = if key.descending { o.reverse() } else { o };
            if o != Ordering::Equal {
                return o;
            }
        }
        Ordering::Equal
    }
}

impl Session {
    /// Sort the selected paragraphs as `sort` says.
    pub fn sort_text(&mut self, sort: &TextSort) -> Result<Selection> {
        if sort.keys.is_empty() {
            return Err(EditError::Unsupported("sort without a key".into()));
        }
        let (a, b) = self.selection.ordered();
        let first = a.para + usize::from(sort.header);
        if b.para <= first {
            return Ok(self.selection);
        }
        self.edit(|tx, _| {
            let mut paths = Vec::new();
            let mut rows: Vec<(Vec<Option<Value>>, Paragraph)> = Vec::new();
            for id in first..=b.para {
                let (path, p, _) = tx.atoms(id)?;
                let text = p.plain_text();
                let values = sort.keys.iter().map(|k| sort.value(k, &text)).collect();
                paths.push(path);
                rows.push((values, p));
            }
            rows.sort_by(|(x, _), (y, _)| sort.compare(x, y));
            for (path, (_, p)) in paths.iter().zip(rows) {
                tx.replace_para(path, p)?;
            }
            Ok(Selection::caret(Pos::new(a.para, 0)))
        })
    }

    /// The places of the last edits, newest first: at most four, in different paragraphs. Shift+F5
    /// goes to the one after that of the caret, and from the last back to the first.
    #[must_use]
    pub fn edit_places(&self) -> Vec<Pos> {
        let last = self.paragraph_count().saturating_sub(1);
        let mut out: Vec<Pos> = Vec::new();
        for t in self.undo.iter().rev() {
            let at = t.after.focus;
            let at = Pos::new(at.para.min(last), at.offset);
            if out.iter().all(|p| p.para != at.para) {
                out.push(at);
            }
            if out.len() == 4 {
                break;
            }
        }
        out
    }

    /// Shift+F5: the caret goes to the place of an earlier edit. `false`: nothing was edited.
    pub fn go_to_last_edit(&mut self) -> bool {
        let places = self.edit_places();
        let here = self.selection.focus.para;
        let next = places
            .iter()
            .position(|p| p.para == here)
            .map_or(0, |i| (i + 1) % places.len());
        let Some(&to) = places.get(next) else {
            return false;
        };
        let len = self.para_text(to.para).map_or(0, |t| t.len());
        self.set_selection(Selection::caret(Pos::new(to.para, to.offset.min(len))));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::{Block, Document, ParaProps, Run, RunProps, Section};

    fn session(paras: &[&str]) -> Session {
        let p = |t: &&str| {
            Block::Paragraph(Paragraph::new(
                ParaProps::default(),
                vec![Run::text(*t, RunProps::default())],
            ))
        };
        let mut s = Session::new(Document {
            sections: vec![Section::new(paras.iter().map(p).collect())],
            ..Document::default()
        });
        s.set_selection(Selection {
            anchor: Pos::new(0, 0),
            focus: Pos::new(paras.len() - 1, 0),
        });
        s
    }

    fn texts(s: &Session) -> Vec<String> {
        (0..s.paragraph_count())
            .map(|i| s.para_text(i).unwrap_or_default())
            .collect()
    }

    fn key(field: usize, by: SortType, descending: bool) -> TextKey {
        TextKey {
            field: Some(field),
            by,
            descending,
        }
    }

    #[test]
    fn sorts_by_fields_under_a_header() {
        let mut s = session(&["Name;Qty", "pear;2", "fig;10", "apple;2"]);
        s.sort_text(&TextSort {
            keys: vec![
                key(1, SortType::Number, true),
                key(0, SortType::Text, false),
            ],
            separator: ";".into(),
            header: true,
            ..TextSort::default()
        })
        .unwrap();
        assert_eq!(texts(&s), ["Name;Qty", "fig;10", "apple;2", "pear;2"]);
        assert!(s.undo());
        assert_eq!(texts(&s)[1], "pear;2");
    }

    #[test]
    fn letter_case_and_alphabet() {
        let sorted = |plain, case| {
            let mut s = session(&["đa", "e", "da", "Da", "db"]);
            s.sort_text(&TextSort {
                keys: vec![TextKey::default()],
                plain_letters: plain,
                case_sensitive: case,
                ..TextSort::default()
            })
            .unwrap();
            texts(&s)
        };
        assert_eq!(sorted(false, false), ["da", "Da", "db", "đa", "e"]);
        assert_eq!(sorted(false, true), ["Da", "da", "db", "đa", "e"]);
        assert_eq!(sorted(true, false), ["da", "Da", "đa", "db", "e"]);
    }

    #[test]
    fn last_edit_places_go_round() {
        let mut s = session(&["one", "two", "three"]);
        assert!(!s.go_to_last_edit());
        for p in [0, 2] {
            s.set_selection(Selection::caret(Pos::new(p, 0)));
            s.insert_text("x").unwrap();
        }
        // From the last edit to the one before, and round again.
        assert!(s.go_to_last_edit());
        assert_eq!(s.selection().focus, Pos::new(0, 1));
        assert!(s.go_to_last_edit());
        assert_eq!(s.selection().focus, Pos::new(2, 1));
        // From elsewhere: to the last edit.
        s.set_selection(Selection::caret(Pos::new(1, 0)));
        assert!(s.go_to_last_edit());
        assert_eq!(s.selection().focus, Pos::new(2, 1));
    }
}
