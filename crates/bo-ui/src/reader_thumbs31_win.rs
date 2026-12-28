//! Choosing pages in the Pages panel and dragging them to another place (round 31, BlueEditor
//! only; a child of `reader_window`). Ctrl+click adds or takes away a page, Shift+click takes
//! all up to it. The page tools of the panel and Organize › Move Pages do the same as a drag.
use super::{LinkTarget, OutlineItem, Panel, PanelRow, ReaderWindow};
use crate::{Input, Key, Painter};
use bo_render::{PathSeg, Rgba};
use std::collections::BTreeSet;

/// The chosen pages of the panel, and a drag of them.
#[derive(Debug, Default)]
pub(crate) struct Thumbs31 {
    /// Page under the press and where that was.
    press: Option<(usize, f32, f32)>,
    /// The page goes before this one, once the pointer moved far enough.
    to: Option<usize>,
    /// A plain click on one of several chosen pages keeps only that one.
    collapse: bool,
    /// Several chosen pages, of the document with this key and number of pages. One page alone
    /// is the current page and not kept here.
    chosen: BTreeSet<usize>,
    of: Option<(usize, usize)>,
    /// Where Shift+click starts from.
    anchor: Option<usize>,
    /// Pages a bookmark goes to carry a ribbon (round 38; until the window closes).
    pub(super) marks: bool,
}

/// Pages that bookmarks go to, those inside others too.
fn bookmarked(items: &[OutlineItem], pages: &mut BTreeSet<usize>) {
    for o in items {
        if let Some(LinkTarget::Page { index, .. }) = o.target {
            pages.insert(index);
        }
        bookmarked(&o.children, pages);
    }
}

/// What [`ReaderWindow::thumb_drag31`] made of an input.
pub(crate) enum Drag31 {
    /// Not a drag of a page.
    No,
    /// Used.
    Used,
    /// Dropped: move the pages before the last number; the first is the page dragged.
    Move(usize, Vec<usize>, usize),
}

impl ReaderWindow {
    fn pages_of31(&self) -> Option<(usize, usize)> {
        let t = self.tabs.get(self.active)?;
        Some((t.key_base, t.view.page_count()))
    }

    /// The pages chosen in the open Pages panel when they are several, else none.
    pub(crate) fn thumbs_chosen31(&self) -> Vec<usize> {
        let s = &self.thumbs31;
        let on = self.panel_open() == Some(Panel::Pages) && s.of == self.pages_of31();
        if !on || s.of.is_none() || s.chosen.len() < 2 {
            return Vec::new();
        }
        s.chosen.iter().copied().collect()
    }

    /// Whether a page was chosen in the panel: its tools are grey before (round 36).
    pub(crate) fn thumb_picked36(&self) -> bool {
        let s = &self.thumbs31;
        s.of.is_some() && s.of == self.pages_of31() && !s.chosen.is_empty()
    }

    /// Whether tool `id` of the panel can be used now.
    pub(super) fn thumb_tool_on36(&self, id: &str) -> bool {
        match id {
            "org.rotateLeft" | "org.rotateRight" => !self.locked33(id) && self.thumb_picked36(),
            "org.delete" => {
                let (n, all) = (
                    self.thumbs31.chosen.len(),
                    self.view().map_or(0, super::ReaderView::page_count),
                );
                !self.locked33(id) && self.thumb_picked36() && n < all
            }
            "tool26.insert" => !self.locked33("org.insertBlank"),
            _ => true,
        }
    }

    /// Choose `pages` in the Pages panel.
    pub(crate) fn choose_thumbs31(&mut self, pages: impl IntoIterator<Item = usize>) {
        self.thumbs31.of = self.pages_of31();
        self.thumbs31.chosen = pages.into_iter().collect();
    }

    /// Whether page `i` was chosen in the panel: a band lies behind it, one page alone too.
    pub(super) fn thumb_band37(&self, i: usize) -> bool {
        self.thumb_picked36() && self.thumbs31.chosen.contains(&i)
    }

    /// The band behind a chosen page at `b` and its number (measured at 125 %).
    pub(super) fn paint_thumb_band37(&self, p: &mut dyn Painter, b: [f32; 4]) {
        let [x, y, w, h] = b;
        let (side, top) = (self.px(12.0), self.px(4.0));
        let r = [x - side, y - top, w + 2.0 * side, h + self.px(28.8)];
        p.fill_rect(r[0], r[1], r[2], r[3], Rgba(112, 179, 230, 255));
        super::fill11::dotted(p, r, Rgba(143, 76, 25, 255), 1.0);
    }

    /// The tool of the panel under the pointer, and its place.
    pub(super) fn thumb_tool38(&self) -> Option<(&'static str, [f32; 4])> {
        let (x, y) = self.pointer;
        let open = self.hover.is_none() && self.panel_open() == Some(Panel::Pages);
        let mut tools = self.marks9.tools.iter().filter(|_| open);
        tools.find(|t| super::inside(t.1, x, y)).copied()
    }

    /// What its tooltip says.
    pub(super) fn thumb_tip38(&self, id: &str) -> Option<String> {
        let key = match id {
            "thumb9.larger" => "pdfMarks9.enlarge",
            "thumb9.smaller" => "pdfMarks9.reduce",
            "org.rotateLeft" => "pdfThumbs38.rotateLeft",
            "org.rotateRight" => "pdfThumbs38.rotateRight",
            "tool26.insert" => "pdfThumbs38.insert",
            "org.delete" => "pdfThumbs38.delete",
            "thumb38.marks" => "pdfThumbs38.marks",
            _ => return None,
        };
        Some(self.t(key))
    }

    /// The pages that carry a ribbon; none unless the panel's last tool is pressed.
    pub(crate) fn ribbons38(&self) -> BTreeSet<usize> {
        let mut pages = BTreeSet::new();
        if let Some(t) = self.tabs.get(self.active).filter(|_| self.thumbs31.marks) {
            bookmarked(&t.outline, &mut pages);
        }
        pages
    }

    /// The ribbon at the top left of the thumbnail at `x`, `y`: 12 × 24 px at 125 %, the notch
    /// 7 px deep.
    pub(super) fn paint_ribbon38(&self, p: &mut dyn Painter, x: f32, y: f32) {
        let (l, t) = (x + self.px(2.4).round(), y);
        let (w, h, notch) = (self.px(9.6).round(), self.px(19.2), self.px(5.6));
        let ribbon = [
            PathSeg::M(l, t),
            PathSeg::L(l + w, t),
            PathSeg::L(l + w, t + h),
            PathSeg::L(l + w / 2.0, t + h - notch),
            PathSeg::L(l, t + h),
            PathSeg::Z,
        ];
        let a = self.theme.accent;
        p.path(&ribbon, Some(Rgba(a.0, a.1, a.2, 210)), None);
    }

    /// Whether the panel shows page `i` as chosen.
    pub(super) fn marked31(&self, i: usize, current: usize) -> bool {
        let several = self.thumbs_chosen31();
        if several.is_empty() {
            i == current
        } else {
            several.contains(&i)
        }
    }

    /// Choose by a click on page `i`. A page let go of cannot be dragged: false.
    fn click31(&mut self, i: usize, shift: bool, ctrl: bool) -> bool {
        let now = self.view().map_or(0, super::ReaderView::current_page);
        let mut set: BTreeSet<usize> = self.thumbs_chosen31().into_iter().collect();
        self.thumbs31.collapse = false;
        if set.is_empty() {
            set.insert(now);
            self.thumbs31.anchor = Some(now);
        }
        if shift {
            let a = self.thumbs31.anchor.unwrap_or(now);
            set = (a.min(i)..=a.max(i)).collect();
        } else if ctrl {
            self.thumbs31.anchor = Some(i);
            // The last page stays chosen.
            if set.len() > 1 && set.remove(&i) {
                self.choose_thumbs31(set);
                return false;
            }
            set.insert(i);
        } else if set.len() > 1 && set.contains(&i) {
            self.thumbs31.collapse = true;
        } else {
            self.thumbs31.anchor = Some(i);
            set = BTreeSet::from([i]);
        }
        self.choose_thumbs31(set);
        true
    }

    /// Follow a choice or drag of pages in the Pages panel; `ctrl`: the key is held.
    pub(crate) fn thumb_drag31(&mut self, input: &Input, ctrl: bool) -> Drag31 {
        match *input {
            Input::Press { x, y, shift, .. } => {
                let on = self.panel_open() == Some(Panel::Pages) && self.idle_panel31();
                let page = if on { self.thumb_at26(x, y) } else { None };
                let page = page.filter(|&p| self.click31(p, shift, ctrl));
                self.thumbs31.press = page.map(|p| (p, x, y));
                self.thumbs31.to = None;
                Drag31::No
            }
            Input::Drag { x, y } => {
                let Some((_, x0, y0)) = self.thumbs31.press else {
                    return Drag31::No;
                };
                let far = (x - x0).abs().max((y - y0).abs()) >= self.px(4.0);
                if self.thumbs31.to.is_none() && !far {
                    return Drag31::No;
                }
                // At an end of the list it moves on under the pointer.
                let r = self.panel_rect;
                let (top, end) = (r[1] + self.px(super::marks9::THUMB_TOP), r[1] + r[3]);
                let by = if y < top + self.px(16.0) {
                    -self.px(24.0)
                } else if y > end - self.px(16.0) {
                    self.px(24.0)
                } else {
                    0.0
                };
                if by != 0.0 {
                    if let Some(t) = self.tabs.get_mut(self.active) {
                        t.panel_scroll = (t.panel_scroll + by).max(0.0);
                    }
                }
                self.thumbs31.to = self.drop_at31(y);
                Drag31::Used
            }
            Input::Release { .. } => {
                let (press, to) = (self.thumbs31.press.take(), self.thumbs31.to.take());
                let collapse = std::mem::take(&mut self.thumbs31.collapse);
                let Some((from, ..)) = press else {
                    return Drag31::No;
                };
                let Some(to) = to else {
                    if collapse {
                        self.thumbs31.anchor = Some(from);
                        self.choose_thumbs31([from]);
                    }
                    return Drag31::No;
                };
                let mut pages = self.thumbs_chosen31();
                if !pages.contains(&from) {
                    pages = vec![from];
                }
                let (first, last) = (pages[0], pages[pages.len() - 1]);
                // Beside or inside a run of pages: the same place.
                if last - first + 1 == pages.len() && (first..=last + 1).contains(&to) {
                    return Drag31::Used;
                }
                Drag31::Move(from, pages, to)
            }
            Input::Key(Key::Escape, _) if self.thumbs31.to.is_some() => {
                (self.thumbs31.press, self.thumbs31.to) = (None, None);
                Drag31::Used
            }
            _ => Drag31::No,
        }
    }

    fn idle_panel31(&self) -> bool {
        !self.modal_open() && self.menu.is_none()
    }

    /// The page a drop at height `y` goes before.
    fn drop_at31(&self, y: f32) -> Option<usize> {
        let mut last = None;
        for (ry, rh, row) in &self.panel_rows {
            let PanelRow::Page(i) = row else { continue };
            if y < ry + rh / 2.0 {
                return Some(*i);
            }
            last = Some(i + 1);
        }
        last
    }

    /// The line where the dragged page goes.
    pub(crate) fn paint_drop31(&self, p: &mut dyn Painter, r: [f32; 4]) {
        let Some(to) = self.thumbs31.to else { return };
        let gap = self.px(super::THUMB_GAP) - self.px(24.0);
        let place = self.panel_rows.iter().find_map(|(ry, rh, row)| match row {
            PanelRow::Page(i) if *i == to => Some(ry - gap / 2.0),
            PanelRow::Page(i) if i + 1 == to => Some(ry + rh + gap / 2.0),
            _ => None,
        });
        let Some(y) = place else { return };
        let top = r[1] + self.px(super::marks9::THUMB_TOP);
        let w = self.px(2.0).max(2.0);
        p.push_clip(r[0], top, r[2], r[1] + r[3] - top);
        p.fill_rect(
            r[0] + self.px(8.0),
            (y - w / 2.0).round(),
            r[2] - self.px(16.0),
            w,
            self.theme.accent,
        );
        p.pop_clip();
    }
}
