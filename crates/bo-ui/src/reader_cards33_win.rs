//! The comment cards of BlueEditor's panel (round 33, a child of `reader_panels8_win`), measured
//! on the reference editor at 125 %: author and date on one line, the text under them, then the
//! replies; the chosen card grey with its menu, a box that marks it, the reply box and, once
//! something is typed, an OK button under it. BlueReader has cards of its own.
use super::{
    circle, kind_icon, kind_label, rounded, shown_date, state_color, wrap, Hit, Ink, DIM, INK,
    WHITE,
};
use crate::reader_icons;
use crate::reader_window::ReaderWindow;
use crate::Painter;
use bo_pdfread::{CommentState, CommentThread};
use bo_render::Rgba;

pub(super) const EDGE: Rgba = Rgba(239, 239, 239, 255);
const CHOSEN: Rgba = Rgba(224, 224, 224, 255);
const LINE: Rgba = Rgba(204, 204, 204, 255);
const DOTS: Rgba = Rgba(170, 170, 170, 255);

impl ReaderWindow {
    /// One comment with its replies at `at` (x, y, width), painted when it lies between `sight`;
    /// its height with the space under it.
    #[allow(clippy::too_many_lines)]
    pub(super) fn card33(
        &mut self,
        p: &mut dyn Painter,
        at: [f32; 3],
        sight: (f32, f32),
        th: &CommentThread,
        state: &CommentState,
    ) -> f32 {
        let [x, y, w] = at;
        let a = &th.comment;
        let chosen = self.extra.selected.as_ref();
        let chosen = chosen.is_some_and(|s| s.same_comment(a));
        let (body, small) = (self.style(13.5, false), self.style(13.0, false));
        let per = body.size * 0.52;
        let left = x + self.q(37.0);
        let room = w - self.q(49.0);
        // The author lines (centre, name, date) and the text lines.
        let mut heads = Vec::new();
        let mut lines: Vec<(f32, String)> = Vec::new();
        let mut cur = self.q(20.0);
        let text = |this: &Self, contents: &str, cur: &mut f32, lines: &mut Vec<_>| {
            let all = wrap(contents, per, room, 4).into_iter();
            for (k, l) in all.filter(|l| !l.is_empty()).enumerate() {
                *cur += this.q(if k == 0 { 21.5 } else { 20.0 });
                lines.push((*cur, l));
            }
        };
        let who = |this: &Self, a: &bo_pdfread::Annot| {
            if a.author.is_empty() {
                this.t(kind_label(a.kind))
            } else {
                a.author.clone()
            }
        };
        heads.push((cur, who(self, a), shown_date(&a.modified)));
        text(self, &a.contents, &mut cur, &mut lines);
        let head = cur + self.q(if chosen { 37.5 } else { 12.0 });
        let mut rules = Vec::new();
        cur = head;
        for (k, r) in th.replies.iter().enumerate() {
            if !chosen || k > 0 {
                cur += self.q(16.0);
                rules.push(cur);
            }
            cur += self.q(if chosen && k == 0 { 34.0 } else { 20.0 });
            heads.push((cur, who(self, r), shown_date(&r.modified)));
            text(self, &r.contents, &mut cur, &mut lines);
        }
        let typed = self.panels8.reply.clone().unwrap_or_default();
        let answer = wrap(&typed, per * 1.05, w - self.q(30.0), 99);
        let typing = chosen && !typed.trim().is_empty();
        let mut h = head;
        if !th.replies.is_empty() {
            h = cur + self.q(12.0);
        }
        let reply = chosen.then(|| {
            let top = if th.replies.is_empty() {
                head + self.q(13.0)
            } else {
                cur + self.q(28.0)
            };
            let tall = self.q(30.0 + 20.0 * (answer.len() - 1) as f32);
            [x + self.q(7.0), y + top, w - self.q(14.0), tall]
        });
        if let Some(b) = reply {
            h = b[1] - y + b[3] + self.q(if typing { 46.0 } else { 12.5 });
        }
        let next = h + self.q(if chosen { 15.0 } else { 20.0 });
        if y >= sight.1 || y + h <= sight.0 {
            self.push_card33([x, y, w, h], a);
            return next;
        }
        let card = |b: [f32; 4], r: f32| rounded(b[0], b[1], b[2], b[3], r);
        if chosen {
            p.path(&card([x, y, w, h], 3.0), Some(EDGE), None);
            p.path(&card([x, y, w, head], 3.0), Some(CHOSEN), None);
            // Menu dots and the box that marks the comment.
            let (mx, my) = (x + w - self.q(22.5), y + self.q(20.0));
            for k in -1..=1 {
                let dot = circle(mx, my + self.q(7.0) * k as f32, self.q(2.0));
                p.path(&dot, Some(DOTS), None);
            }
            let (dx, dy) = (self.q(9.0), self.q(12.0));
            let at = [mx - dx, my - dy, 2.0 * dx, 2.0 * dy];
            self.panels8.rows.push((at, Hit::More));
            let s = self.q(17.0);
            let b = [mx - s / 2.0, y + head - self.q(24.0), s, s].map(f32::round);
            p.fill_rect(b[0], b[1], b[2], b[3], DOTS);
            p.fill_rect(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0, WHITE);
            if state.marked {
                let ink = self.theme.accent;
                let look = Ink { ink, accent: ink };
                reader_icons::draw(p, "check", b[0] + 2.0, b[1] + 2.0, s - 4.0, look);
            }
            self.panels8.rows.push((b, Hit::Mark));
        } else {
            let b = [x + 0.5, y + 0.5, w - 1.0, h - 1.0];
            p.path(&card(b, 3.0), Some(WHITE), Some((EDGE, 1.0)));
        }
        for r in rules {
            let from = x + self.q(24.0);
            let c = if chosen { LINE } else { EDGE };
            p.fill_rect(from, (y + r).round(), x + w - from, 1.0, c);
        }
        let icon = self.q(20.0);
        let row = y + self.q(20.0);
        let c = Rgba(a.color[0], a.color[1], a.color[2], 255);
        let look = Ink {
            ink: INK,
            accent: c,
        };
        let top = (row - icon / 2.0).round();
        reader_icons::draw_weight(p, kind_icon(a.kind), x + self.q(12.0), top, icon, look, 1.8);
        for (k, (cy, name, date)) in heads.iter().enumerate() {
            self.line8(p, name, left, y + cy, small, INK);
            let mut sx = left + self.width_of(name, small) + self.q(12.0);
            self.line8(p, date, sx, y + cy, small, INK);
            let Some(review) = state.review.as_ref().filter(|_| k == 0) else {
                continue;
            };
            sx += self.width_of(date, small) + self.q(10.0);
            let word = self.t(&format!("pdfPanels.state{review}"));
            let col = state_color(review);
            self.line8(p, &word, sx, y + cy, small, col);
        }
        for (cy, l) in &lines {
            self.line8(p, l, left, y + cy, body, INK);
        }
        if let Some(b) = reply {
            self.reply33(p, b, &answer, typing);
        }
        self.push_card33([x, y, w, h], a);
        next
    }

    fn push_card33(&mut self, at: [f32; 4], a: &bo_pdfread::Annot) {
        let hit = Hit::Card(Box::new(a.clone()));
        self.panels8.rows.push((at, hit));
    }

    /// The reply box `b` with what is typed, and its OK button.
    fn reply33(&mut self, p: &mut dyn Painter, b: [f32; 4], lines: &[String], typing: bool) {
        let focus = self.panels8.reply.is_some();
        let accent = self.theme.accent;
        let edge = if focus { accent } else { CHOSEN };
        p.fill_rect(b[0], b[1], b[2], b[3], edge);
        p.fill_rect(b[0] + 1.0, b[1] + 1.0, b[2] - 2.0, b[3] - 2.0, WHITE);
        let st = self.style(13.5, false);
        let tx = b[0] + self.q(7.0);
        let mut mid = b[1] + self.q(15.0);
        if !focus {
            let hint = self.t("pdfPanels.addReply");
            self.line8(p, &hint, tx, mid, st, DIM);
        }
        for (k, l) in lines.iter().enumerate() {
            mid = b[1] + self.q(15.0 + 20.0 * k as f32);
            self.line8(p, l, tx, mid, st, INK);
        }
        if focus {
            let last = lines.last().map_or("", String::as_str);
            let (w, h) = (self.width_of(last, st), self.q(18.0));
            p.fill_rect((tx + w).round(), (mid - h / 2.0).round(), 1.0, h, INK);
        }
        if typing {
            let (w, h) = (self.q(75.0), self.q(24.0));
            let at = [
                b[0] + b[2] - self.q(2.0) - w,
                b[1] + b[3] + self.q(9.0),
                w,
                h,
            ];
            let shape = rounded(at[0], at[1], w, h, self.q(8.0));
            p.path(&shape, Some(accent), None);
            let ok = self.t("pdfReader.ok");
            let x = at[0] + (w - self.width_of(&ok, st)) / 2.0;
            self.line8(p, &ok, x, at[1] + h / 2.0, st, WHITE);
            self.panels8.rows.push((at, Hit::SendReply));
        }
        self.panels8.rows.push((b, Hit::ReplyBox));
    }
}

#[cfg(test)]
#[path = "reader_cards33_tests.rs"]
mod tests;
