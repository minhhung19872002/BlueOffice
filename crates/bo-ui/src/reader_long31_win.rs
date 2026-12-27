//! Page thumbnails of long documents (round 31, a child of `reader_window`).
use super::{marks9, ReaderWindow, THUMB_FIRST, THUMB_GAP};
use crate::TextStyle;
use std::hash::{Hash, Hasher};

impl ReaderWindow {
    /// The page thumbnails in sight and their scales, laid out as they are painted. Another
    /// page being read brings its thumbnail into sight; scrolling the panel itself does not.
    pub(crate) fn thumbs_in_sight31(&mut self) -> Vec<(usize, f32)> {
        let r = self.panel_rect;
        let (tw, gap) = (self.px(self.thumb_w9()), self.px(THUMB_GAP));
        let top = r[1] + self.px(marks9::THUMB_TOP) + self.px(THUMB_FIRST);
        let last = self.thumb31;
        let Some(t) = self.tabs.get_mut(self.active) else {
            return Vec::new();
        };
        let row = |view: &crate::reader_view::ReaderView, i: usize| {
            let (pw, ph) = view.page_size(i);
            let s = tw / pw.max(1.0);
            (s, (ph * s).round())
        };
        let cur = t.view.current_page();
        let now = Some((t.key_base, cur));
        if last != now {
            let at: f32 = (0..cur).map(|i| row(&t.view, i).1 + gap).sum();
            let seen = (r[1] + r[3] - top).max(1.0);
            let h = row(&t.view, cur).1 + gap;
            if at < t.panel_scroll {
                t.panel_scroll = at;
            } else if at + h > t.panel_scroll + seen {
                t.panel_scroll = (at + h - seen).min(at).max(0.0);
            }
        }
        self.thumb31 = now;
        let mut out = Vec::new();
        let mut y = top - t.panel_scroll;
        for i in 0..t.view.page_count() {
            if y > r[1] + r[3] {
                break;
            }
            let (s, h) = row(&t.view, i);
            if y + h > r[1] {
                out.push((i, s));
            }
            y += h + gap;
        }
        out
    }

    /// Lines the bookmarks (title, bold, depth) take beyond one each when their titles wrap in
    /// `room` px (less `step` px per level). Counted again only when something changed.
    pub(crate) fn wrapped_lines31<'a>(
        &mut self,
        titles: impl ExactSizeIterator<Item = (&'a str, bool, usize)>,
        body: TextStyle,
        room: f32,
        step: f32,
    ) -> usize {
        let mut h = std::hash::DefaultHasher::new();
        let doc = self.tabs.get(self.active);
        doc.map(|t| (t.key_base, t.view.doc().edit_count()))
            .hash(&mut h);
        self.tabs5.bm_search.hash(&mut h);
        // Another title comes and goes with a change of the count; widths are measured late.
        (
            titles.len(),
            room.to_bits(),
            body.size.to_bits(),
            self.widths.len(),
        )
            .hash(&mut h);
        let key = h.finish();
        if self.lines31.0 != key {
            let mut more = 0;
            for (title, bold, depth) in titles {
                let st = TextStyle { bold, ..body };
                more += self
                    .title_lines27(title, st, room - depth as f32 * step)
                    .len()
                    - 1;
            }
            self.lines31 = (key, more);
        }
        self.lines31.1
    }
}

#[cfg(test)]
#[path = "reader_long31_tests.rs"]
mod tests;
