//! Drag-and-drop text editing of the main text (BlueDoc round 9): the selection dragged to
//! another place moves there (or is copied with Ctrl), as one undo step; the dropped text is
//! selected afterwards, as on the desktop word processor.
use crate::edit::{Command, EditResult};
use crate::Engine;
use bo_edit::{Pos, Selection};

impl Engine {
    /// Move (or copy) the selected main text to `to`. Nothing happens when the selection is
    /// empty or `to` lies inside it.
    pub(crate) fn move_text(
        &mut self,
        to: Pos,
        copy: bool,
        now: Option<i64>,
    ) -> crate::Result<EditResult> {
        // What only moves keeps its parts.
        if let Some(s) = self.session.as_mut() {
            s.copies_stay = !copy;
        }
        let r = self.move_or_copy(to, copy, now);
        if let Some(s) = self.session.as_mut() {
            s.copies_stay = false;
        }
        r
    }

    fn move_or_copy(&mut self, to: Pos, copy: bool, now: Option<i64>) -> crate::Result<EditResult> {
        let Some(s) = self.session.as_ref() else {
            return self.command_inner(Command::State, now);
        };
        let sel = s.selection();
        let (a, b) = sel.ordered();
        if sel.is_collapsed() || (to >= a && to <= b) {
            return self.command_inner(Command::State, now);
        }
        let depth = s.history_len();
        let clip = s.copy();
        let mut dirty = Vec::new();
        let mut target = to;
        if !copy {
            // Positions after the text shift by what really goes: all of it, or in track-changes
            // mode only the author's own insertions.
            let rest = self.tail_of(to);
            // A cut, so that in track-changes mode the paste below makes it a tracked move.
            dirty.extend(self.command_inner(Command::Cut, now)?.dirty);
            if to > b {
                target = self.at_end(rest);
            }
            let gone = self
                .session
                .as_ref()
                .is_some_and(|s| s.selection().focus == a);
            // Smart cut: the space left doubled (or before punctuation) goes too.
            if gone && !self.smart_off {
                if let Some(s) = self.session.as_mut() {
                    if crate::smart_cut::fix_after_cut(s, &clip.text)
                        .map_err(crate::smart_cut::bad)?
                    {
                        let at = s.selection().focus;
                        let removed = at.offset.min(a.offset);
                        if target.para == a.para && target.offset > removed {
                            target.offset -= 1;
                        }
                    }
                }
            }
        }
        self.command_inner(
            Command::SetSelection {
                selection: Selection {
                    anchor: target,
                    focus: target,
                },
            },
            now,
        )?;
        let r = self.command_inner(
            Command::Paste {
                internal: Some(clip.internal),
                html: None,
                text: None,
                mode: None,
            },
            now,
        )?;
        dirty.extend(r.dirty);
        if let Some(s) = self.session.as_mut() {
            let end = s.selection().focus;
            s.set_selection(Selection {
                anchor: target,
                focus: end,
            });
            // Smart paste: the dropped words get the spaces they need (still selected).
            if !self.smart_off {
                s.set_selection(Selection::caret(end));
                if !crate::smart_cut::fix_after_paste(s, target, true)
                    .map_err(crate::smart_cut::bad)?
                {
                    s.set_selection(Selection {
                        anchor: target,
                        focus: end,
                    });
                }
            }
            s.merge_history_since(depth);
        }
        dirty.extend(self.relayout()?);
        dirty.sort_unstable();
        dirty.dedup();
        self.edit_result(dirty, (None, None, None), None)
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::Command;
    use crate::Engine;
    use bo_edit::{Pos, Selection};

    fn engine(text: &[&str]) -> Engine {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("a.docx").expect("new");
        for (i, t) in text.iter().enumerate() {
            if i > 0 {
                e.command(Command::SplitParagraph).expect("enter");
            }
            e.command(Command::InsertText {
                text: (*t).to_owned(),
            })
            .expect("type");
        }
        e
    }

    fn select(e: &mut Engine, a: Pos, b: Pos) {
        e.command(Command::SetSelection {
            selection: Selection {
                anchor: a,
                focus: b,
            },
        })
        .expect("select");
    }

    fn text(e: &Engine) -> Vec<String> {
        let s = e.session.as_ref().expect("session");
        (0..s.paragraph_count())
            .map(|i| s.para_text(i).unwrap_or_default())
            .collect()
    }

    #[test]
    fn moving_a_word_forward_and_undoing_it_in_one_step() {
        let mut e = engine(&["one two three"]);
        select(&mut e, Pos::new(0, 0), Pos::new(0, 4));
        let r = e
            .command(Command::MoveText {
                to: Pos::new(0, 13),
                copy: false,
            })
            .expect("move");
        // Smart paste: the space travels to the other side ("two three one").
        assert_eq!(text(&e), ["two three one"]);
        let (a, b) = r.selection.ordered();
        assert_eq!((a, b), (Pos::new(0, 10), Pos::new(0, 13)));
        e.command(Command::Undo).expect("undo");
        assert_eq!(text(&e), ["one two three"]);
    }

    #[test]
    fn copying_across_paragraphs_and_dropping_inside_does_nothing() {
        let mut e = engine(&["alpha", "beta gamma", "delta"]);
        select(&mut e, Pos::new(1, 5), Pos::new(1, 10));
        e.command(Command::MoveText {
            to: Pos::new(0, 0),
            copy: true,
        })
        .expect("copy");
        assert_eq!(text(&e), ["gamma alpha", "beta gamma", "delta"]);
        select(&mut e, Pos::new(0, 0), Pos::new(1, 2));
        e.command(Command::MoveText {
            to: Pos::new(2, 5),
            copy: false,
        })
        .expect("move lines");
        assert_eq!(text(&e), ["ta gamma", "deltagamma alpha", "be"]);
        let before = text(&e);
        select(&mut e, Pos::new(0, 0), Pos::new(0, 4));
        e.command(Command::MoveText {
            to: Pos::new(0, 2),
            copy: false,
        })
        .expect("inside");
        assert_eq!(text(&e), before);
    }

    // DOC-REVIEW-002: with track changes on, text dragged elsewhere is a tracked move
    // (ECMA-376 Part 1, §17.13.5.22 moveFrom, §17.13.5.25 moveTo), a copy is an insertion.
    #[test]
    fn dragging_with_track_changes_is_a_tracked_move() {
        use bo_edit::RevKind;
        let kinds = |e: &Engine| -> Vec<RevKind> {
            let s = e.session.as_ref().expect("session");
            s.revisions().iter().map(|r| r.kind).collect()
        };
        let mut e = engine(&["one two three"]);
        e.command(Command::SetTrackChanges { on: true })
            .expect("on");
        select(&mut e, Pos::new(0, 0), Pos::new(0, 4));
        let to = Pos::new(0, 13);
        let r = e
            .command(Command::MoveText { to, copy: false })
            .expect("move");
        assert_eq!(text(&e), ["one two threeone "]);
        assert_eq!(kinds(&e), [RevKind::MoveFrom, RevKind::MoveTo]);
        assert_eq!(r.selection.ordered(), (to, Pos::new(0, 17)));
        e.command(Command::Undo).expect("undo");
        assert_eq!(text(&e), ["one two three"]);
        assert_eq!(kinds(&e).len(), 0);
        select(&mut e, Pos::new(0, 0), Pos::new(0, 4));
        e.command(Command::MoveText { to, copy: true })
            .expect("copy");
        assert_eq!(kinds(&e), [RevKind::Insert]);
        // The author's own insertion really moves: the place after it shifts back.
        select(&mut e, to, Pos::new(0, 17));
        e.command(Command::SetSelection {
            selection: Selection::caret(Pos::new(0, 17)),
        })
        .expect("caret");
        e.command(Command::InsertText { text: "new".into() })
            .expect("type");
        select(&mut e, to, Pos::new(0, 17));
        e.command(Command::MoveText {
            to: Pos::new(0, 20),
            copy: false,
        })
        .expect("move own");
        assert_eq!(text(&e), ["one two threenewone "]);
        assert_eq!(kinds(&e), [RevKind::Insert]);
    }
}
