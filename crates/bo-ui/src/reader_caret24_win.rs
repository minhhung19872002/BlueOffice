//! Round 24: the text cursor of Setup Assistant ("Always show the text cursor"): a caret in the
//! page's text that the arrow keys, Home and End move and Shift selects with, for people who
//! do not use a mouse. Also what both PDF applications keep about reading: the page a file
//! opens at again (BlueReader) and whether page text is smoothed.
use super::{inside, ReaderRequest, ReaderWindow};
use crate::reader_view::Selection;
use crate::{Input, Key, Mods, Painter};
use bo_pdfread::TextLayer;
use bo_render::Rgba;

/// Where the caret stands: before character `at` of the page's text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    doc: usize,
    page: usize,
    at: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Caret24 {
    place: Option<Place>,
    /// Where the selection began.
    from: usize,
    off: bool,
}

/// Left edge, top and bottom of the caret before character `at`.
fn edge(t: &TextLayer, at: usize) -> Option<[f32; 3]> {
    let c = t.chars();
    match c.get(at) {
        Some(c) => Some([c.rect[0], c.rect[1], c.rect[3]]),
        None => c.last().map(|c| [c.rect[2], c.rect[1], c.rect[3]]),
    }
}

fn same_line(a: [f32; 3], b: [f32; 3]) -> bool {
    let mid = f32::midpoint(b[1], b[2]);
    mid > a[1] && mid < a[2]
}

/// The place one line up or down, nearest to where the caret is; `None` at the page's end.
fn line(t: &TextLayer, at: usize, down: bool) -> Option<usize> {
    let now = edge(t, at)?;
    let mut best: Option<(f32, f32, usize)> = None;
    for i in 0..t.len() {
        let e = edge(t, i)?;
        let dy = (e[1] + e[2] - now[1] - now[2]) / 2.0;
        let dy = if down { dy } else { -dy };
        if dy <= 0.0 || same_line(now, e) || same_line(e, now) {
            continue;
        }
        let dx = (e[0] - now[0]).abs();
        // The next line first (within half its height), then the nearest character on it.
        let near = (e[2] - e[1]).abs() * 0.5;
        if best.is_none_or(|b| dy < b.0 - near || (dy < b.0 + near && dx < b.1)) {
            best = Some((dy, dx, i));
        }
    }
    best.map(|b| b.2)
}

/// Start or end of the line the caret is on.
fn line_end(t: &TextLayer, at: usize, end: bool) -> usize {
    let at = at.min(t.len().saturating_sub(1));
    let Some(now) = edge(t, at) else { return 0 };
    let on = |i: usize| edge(t, i).is_some_and(|e| same_line(now, e));
    let mut i = at;
    if end {
        while i < t.len() && on(i) {
            i += 1;
        }
    } else {
        while i > 0 && on(i - 1) {
            i -= 1;
        }
    }
    i
}

/// The next beginning of a word in one direction.
fn word(t: &TextLayer, at: usize, on: bool) -> usize {
    let blank = |i: usize| t.chars().get(i).is_none_or(|c| c.text.trim().is_empty());
    let mut i = at;
    if on {
        while i < t.len() && !blank(i) {
            i += 1;
        }
        while i < t.len() && blank(i) {
            i += 1;
        }
    } else {
        while i > 0 && blank(i - 1) {
            i -= 1;
        }
        while i > 0 && !blank(i - 1) {
            i -= 1;
        }
    }
    i
}

impl ReaderWindow {
    /// Another document comes to the front (round 33).
    pub(crate) fn leave_place33(&mut self) {
        self.caret24.place = None;
        self.caret24.from = 0;
    }

    fn caret_on24(&self) -> bool {
        self.prefs6.prefs.access.caret
            && self.showing_doc()
            && !self.modal_open()
            && self.tabs.get(self.active).is_some()
    }

    fn caret_place24(&self) -> Option<Place> {
        let t = self.tabs.get(self.active)?;
        let page = t.view.current_page();
        let kept = self.caret24.place.filter(|p| p.doc == t.key_base);
        Some(kept.unwrap_or(Place {
            doc: t.key_base,
            page,
            at: 0,
        }))
    }

    /// The caret goes on and off; true when it shows.
    pub(crate) fn blink24(&mut self) -> bool {
        self.caret24.off = !self.caret24.off;
        self.caret_on24()
    }

    /// A press on text puts the caret there (the press goes on to the tool).
    pub(crate) fn caret_press24(&mut self, input: &Input) {
        let Input::Press { x, y, .. } = *input else {
            return;
        };
        if !self.caret_on24() || !inside(self.doc_rect, x, y) {
            return;
        }
        let doc = self.tabs.get(self.active).map_or(0, |t| t.key_base);
        let Some(v) = self.view_mut() else { return };
        let Some((page, px, py)) = v.window_to_doc(x, y) else {
            return;
        };
        let hit = v.text(page).and_then(|t| {
            let i = t.hit(px, py, 20.0)?;
            Some((i, t.chars().get(i)?.rect))
        });
        if let Some((i, r)) = hit {
            let at = i + usize::from(px > f32::midpoint(r[0], r[2]));
            self.caret24.place = Some(Place { doc, page, at });
            self.caret24.from = at;
            self.caret24.off = false;
        }
    }

    /// Arrow keys, Home and End move the caret; Shift selects, Ctrl goes by words.
    pub(crate) fn caret_key24(&mut self, k: Key, mods: Mods) -> Option<bool> {
        if !self.caret_on24() || mods.alt {
            return None;
        }
        if !matches!(
            k,
            Key::Left | Key::Right | Key::Up | Key::Down | Key::Home | Key::End
        ) || (mods.ctrl && !matches!(k, Key::Left | Key::Right))
        {
            return None;
        }
        let mut p = self.caret_place24()?;
        let from = if mods.shift {
            self.caret24.from
        } else {
            usize::MAX
        };
        let v = self.view_mut()?;
        let pages = v.page_count();
        let t = v.text(p.page)?;
        let n = t.len();
        let on = matches!(k, Key::Right | Key::Down);
        let next = match k {
            Key::Left if p.at == 0 => None,
            Key::Right if p.at >= n => None,
            Key::Left | Key::Right if mods.ctrl => Some(word(t, p.at, on)),
            Key::Left => Some(p.at - 1),
            Key::Right => Some(p.at + 1),
            Key::Up | Key::Down => line(t, p.at, on),
            _ => Some(line_end(t, p.at, k == Key::End)),
        };
        match next {
            Some(at) => p.at = at,
            // A selection stays on its page.
            None if mods.shift => return Some(true),
            None if on && p.page + 1 < pages => (p.page, p.at) = (p.page + 1, 0),
            None if !on && p.page > 0 => {
                p.page -= 1;
                p.at = v.text(p.page).map_or(0, TextLayer::len);
            }
            None => return Some(true),
        }
        let selected = (from != usize::MAX && from != p.at).then(|| Selection {
            page: p.page,
            a: from.min(p.at),
            b: from.max(p.at) - 1,
        });
        v.set_selection(selected);
        let place = v.text(p.page).and_then(|t| edge(t, p.at));
        self.caret24.place = Some(p);
        self.caret24.off = false;
        if from == usize::MAX {
            self.caret24.from = p.at;
        }
        if let Some(e) = place {
            self.caret_into_view24(p.page, e);
        }
        Some(true)
    }

    fn caret_into_view24(&mut self, page: usize, e: [f32; 3]) {
        let area = self.doc_rect;
        let room = self.px(12.0);
        let Some(v) = self.view_mut() else { return };
        let Some(r) = v.doc_rect_to_window(page, [e[0], e[1], e[0] + 1.0, e[2]]) else {
            v.go_to(page, Some((e[1] - 40.0).max(0.0)));
            return;
        };
        let (top, end) = (area[1] + room, area[1] + area[3] - room);
        let dy = if r[1] < top {
            r[1] - top
        } else if r[1] + r[3] > end {
            r[1] + r[3] - end
        } else {
            return;
        };
        v.scroll_by(0.0, dy);
    }

    pub(crate) fn paint_caret24(&self, p: &mut dyn Painter) {
        if !self.caret_on24() || self.caret24.off || self.m24.stamps.palette.is_some() {
            return;
        }
        let Some((v, at)) = self.view().zip(self.caret_place24()) else {
            return;
        };
        let e = v.text_if_ready(at.page).and_then(|t| edge(t, at.at));
        let Some(e) = e else { return };
        let Some(r) = v.doc_rect_to_window(at.page, [e[0], e[1], e[0] + 1.0, e[2]]) else {
            return;
        };
        let a = self.doc_rect;
        p.push_clip(a[0], a[1], a[2], a[3]);
        // White beside the black line shows on dark pages too.
        let w = self.px(2.0).max(1.0).round();
        p.fill_rect(r[0] - w, r[1], w, r[3], Rgba(255, 255, 255, 200));
        p.fill_rect(r[0], r[1], w, r[3], Rgba(0, 0, 0, 255));
        p.pop_clip();
    }

    /// Page text is drawn with smooth edges (Setup Assistant can turn it off).
    pub fn text_smooth(&self) -> bool {
        self.prefs6.prefs.access.smooth_text
    }

    /// Reading aloud asks for the reading options first: the document has no tags.
    pub(crate) fn asks_untagged24(&mut self) -> bool {
        self.prefs6.prefs.access.ask_untagged
            && self.view().is_some_and(|v| v.doc().structure().is_empty())
    }

    // ---- The last page seen (BlueReader) ---------------------------------------------------------

    /// A file opened in BlueReader shows the page last seen.
    pub(crate) fn restore_place24(&mut self) {
        if self.profile.is_some() || !self.prefs6.prefs.access.reopen {
            return;
        }
        let path = self.tabs.get(self.active).and_then(|t| t.path.as_ref());
        let Some(path) = path.map(|p| p.to_string_lossy().into_owned()) else {
            return;
        };
        let page = self.prefs6.prefs.places.iter().find(|p| p.0 == path);
        if let (Some(page), Some(v)) = (page.map(|p| p.1), self.view_mut()) {
            v.go_to(page, None);
        }
    }

    /// Tab `i` closes: remember its page.
    pub(crate) fn leave_place24(&mut self, i: usize) {
        if self.profile.is_none() && self.keep_place20(i) {
            let text = self.preferences();
            self.requests.push(ReaderRequest::SavePreferences(text));
        }
    }
}
