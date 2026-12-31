//! What single keys do at the caret: the ends of a table row or column, a selection that grows
//! step by step (F8), and a character changed into its code and back (Alt+X).
use crate::table::{cell_at, table_of};
use crate::{Pos, Result, Selection, Session};

/// An end of the table row or column of the caret (Alt+Home, End, `PageUp`, `PageDown`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEnd {
    /// First cell of the row.
    RowStart,
    /// Last cell of the row.
    RowEnd,
    /// First cell of the column.
    ColumnStart,
    /// Last cell of the column.
    ColumnEnd,
}

/// The hexadecimal code before `end` of `text` (up to 6 digits, `U+` before them or not) as its
/// character, or the character before `end` as at least 4 digits, as word processors do
/// (measured: "é" → "00E9", "1e9" → "ǩ", "U+00e9" → "é"): where it starts and what replaces it.
pub fn toggle_code(text: &str, end: usize) -> Option<(usize, String)> {
    let before = text.get(..end)?;
    let digits = before
        .bytes()
        .rev()
        .take_while(u8::is_ascii_hexdigit)
        .take(6)
        .count();
    let mut start = end - digits;
    let code = u32::from_str_radix(&before[start..], 16).ok();
    if let Some(c) = code.filter(|v| *v >= 0x20).and_then(char::from_u32) {
        if before[..start].ends_with("U+") || before[..start].ends_with("u+") {
            start -= 2;
        }
        return Some((start, c.to_string()));
    }
    let c = before.chars().next_back()?;
    Some((end - c.len_utf8(), format!("{:04X}", u32::from(c))))
}

impl Session {
    /// Start of the cell at this end of the row or column of `p`; `None` outside a table.
    pub fn table_end(&self, p: Pos, end: TableEnd) -> Option<Pos> {
        let at = cell_at(&self.doc, p.para)?;
        let t = table_of(&self.doc, &at)?;
        let row = t.rows.get(at.row)?;
        let column = crate::table::starts(row).get(at.cell).copied()?;
        let last = crate::table::row_end(row).saturating_sub(1);
        let to = match end {
            TableEnd::RowStart => (at.row, row.props.before.cols as usize),
            TableEnd::RowEnd => (at.row, last),
            TableEnd::ColumnStart => (0, column),
            TableEnd::ColumnEnd => (t.rows.len() - 1, column),
        };
        self.cell_range_selection(&at, t, to, to).map(|s| s.anchor)
    }

    /// The selection grown to the `step`: 2 the word, 3 the sentence, 4 the paragraph, 5 the
    /// document (F8 pressed again and again); it never gets smaller.
    pub fn grown_selection(&self, step: u8) -> Selection {
        let (a, b) = self.selection.ordered();
        let end_of = |p: usize| Pos::new(p, self.para_text(p).map_or(0, |t| t.len()));
        let last = self.paragraph_count().saturating_sub(1);
        let (x, y) = match step {
            0 | 1 => (a, b),
            2 => self.word_select_at(b).ordered(),
            3 => (
                self.sentence_at(a).ordered().0,
                self.sentence_at(if a == b {
                    a
                } else {
                    Pos::new(b.para, b.offset.saturating_sub(1))
                })
                .ordered()
                .1,
            ),
            4 if b.para < last => (Pos::new(a.para, 0), Pos::new(b.para + 1, 0)),
            4 => (Pos::new(a.para, 0), end_of(b.para)),
            _ => (Pos::new(0, 0), end_of(last)),
        };
        Selection {
            anchor: x.min(a),
            focus: y.max(b),
        }
    }

    /// Alt+X at the caret; a selection of digits is changed too. Nothing to change: no edit.
    pub fn toggle_char_code(&mut self) -> Result<Selection> {
        let (a, b) = self.selection.ordered();
        let text = self.para_text(b.para).unwrap_or_default();
        let found = toggle_code(&text, b.offset)
            .filter(|(start, _)| a == b || a == Pos::new(b.para, *start));
        let Some((start, with)) = found else {
            return Ok(self.selection);
        };
        self.set_selection(Selection {
            anchor: Pos::new(b.para, start),
            focus: b,
        });
        self.insert_text(&with)
    }
}

#[cfg(test)]
mod tests {
    use super::{toggle_code, TableEnd};
    use crate::{Pos, Selection, Session};
    use bo_model::{Block, Document, ParaProps, Paragraph, Section};

    fn session(paras: &[&str]) -> Session {
        let empty = Paragraph::new(ParaProps::default(), Vec::new());
        let mut s = Session::new(Document {
            sections: vec![Section::new(vec![Block::Paragraph(empty)])],
            ..Document::default()
        });
        for (i, t) in paras.iter().enumerate() {
            if i > 0 {
                s.split_paragraph().unwrap();
            }
            s.insert_text(t).unwrap();
        }
        s
    }

    #[test]
    fn a_character_and_its_code() {
        assert_eq!(toggle_code("é", 2), Some((0, "00E9".into())));
        assert_eq!(toggle_code("a 1e9", 5), Some((2, "ǩ".into())));
        assert_eq!(toggle_code("U+00e9", 6), Some((0, "é".into())));
        assert_eq!(toggle_code("", 0), None);
        let mut s = session(&["x 20AC"]);
        s.toggle_char_code().unwrap();
        assert_eq!(s.para_text(0).unwrap(), "x €");
        s.toggle_char_code().unwrap();
        assert_eq!(s.para_text(0).unwrap(), "x 20AC");
        s.undo();
        assert_eq!(s.para_text(0).unwrap(), "x €");
    }

    #[test]
    fn the_selection_grows_word_sentence_paragraph_document() {
        let mut s = session(&["One two. Three four.", "Last"]);
        s.set_selection(Selection::caret(Pos::new(0, 11)));
        let mut ends = Vec::new();
        for step in 2..=5 {
            let g = s.grown_selection(step);
            ends.push((g.anchor.offset, g.focus.para, g.focus.offset));
            s.set_selection(g);
        }
        assert_eq!(ends, [(9, 0, 15), (9, 0, 20), (0, 1, 0), (0, 1, 4)]);
    }

    #[test]
    fn the_ends_of_a_row_and_a_column() {
        let mut s = session(&[""]);
        s.insert_table(3, 3).unwrap();
        let at = Pos::new(4, 0);
        let to = |e| s.table_end(at, e).unwrap().para;
        assert_eq!(
            [
                to(TableEnd::RowStart),
                to(TableEnd::RowEnd),
                to(TableEnd::ColumnStart),
                to(TableEnd::ColumnEnd)
            ],
            [3, 5, 1, 7]
        );
        assert_eq!(s.table_end(Pos::new(9, 0), TableEnd::RowEnd), None);
    }
}
