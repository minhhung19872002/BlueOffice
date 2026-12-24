//! Round 25: the Articles panel. Each article of the document (ISO 32000-1 §12.4.3) is a row;
//! a click goes to its first part, further clicks on it to the next ones.
use super::ReaderWindow;
use crate::reader_window::panels8::Hit;
use crate::Painter;
use bo_pdfread::Article;
use bo_render::Rgba;

const TEXT: Rgba = Rgba(34, 34, 34, 255);
const SOFT: Rgba = Rgba(96, 96, 96, 255);
const SELECTED: Rgba = Rgba(222, 225, 235, 255);

/// The articles of the document shown and the part read last (article, part).
#[derive(Debug, Default)]
pub(crate) struct Articles25 {
    list: Option<(usize, u32, Vec<Article>)>,
    at: Option<(usize, usize)>,
}

impl ReaderWindow {
    /// The active document's articles (read once per document state).
    fn articles25(&mut self) -> Vec<Article> {
        let Some(t) = self.tabs.get(self.active) else {
            return Vec::new();
        };
        let (key, edits) = (t.key_base, t.view.doc().edit_count());
        match &self.art25.list {
            Some((k, e, v)) if (*k, *e) == (key, edits) => v.clone(),
            old => {
                let same = old.as_ref().is_some_and(|o| o.0 == key);
                let v = t.view.doc().articles();
                if !same {
                    self.art25.at = None;
                }
                self.art25.list = Some((key, edits, v.clone()));
                v
            }
        }
    }

    pub(crate) fn paint_articles25(&mut self, p: &mut dyn Painter, r: [f32; 4]) {
        let list = self.articles25();
        let q = |v: f32| self.px(v / 1.25);
        let st = self.style(13.0, false);
        let mid = |cy: f32| (cy - st.size * 1.33 / 2.0).round();
        if list.is_empty() {
            let text = self.t("pdfTabs25.noArticles");
            p.text(&text, r[0] + q(12.0), mid(r[1] + q(58.0)), st, TEXT);
            return;
        }
        let scroll = self.tabs.get(self.active).map_or(0.0, |t| t.panel_scroll);
        let top = r[1] + q(42.0);
        let pitch = q(28.0);
        let mut rows = Vec::new();
        p.push_clip(r[0], top, r[2], r[3] - (top - r[1]));
        for (i, a) in list.iter().enumerate() {
            let y = top + pitch * i as f32 - scroll;
            let b = [r[0], y, r[2], pitch];
            let here = self.art25.at.filter(|at| at.0 == i).map(|at| at.1);
            if here.is_some() {
                p.fill_rect(b[0], b[1], b[2], b[3], SELECTED);
            }
            let count = match here {
                Some(k) => format!("{} / {}", k + 1, a.beads.len()),
                None => a.beads.len().to_string(),
            };
            let cw = self.width_of(&count, st);
            let title = if a.title.is_empty() {
                format!("{} {}", self.t("pdfTabs25.article"), i + 1)
            } else {
                a.title.clone()
            };
            let room = r[2] - q(40.0) - cw;
            let title = super::elide(&title, self.width_of(&title, st), room, st.size);
            p.text(&title, r[0] + q(12.0), mid(y + pitch / 2.0), st, TEXT);
            let cx = r[0] + r[2] - q(14.0) - cw;
            p.text(&count, cx, mid(y + pitch / 2.0), st, SOFT);
            rows.push((b, Hit::Article(i)));
        }
        p.pop_clip();
        self.panels8.rows = rows;
    }

    /// A click on article `i`: its first part, then the next one, and from the last to the
    /// first again.
    pub(crate) fn read_article25(&mut self, i: usize) {
        let list = self.articles25();
        let Some(a) = list.get(i) else { return };
        let part = match self.art25.at {
            Some((k, n)) if k == i => (n + 1) % a.beads.len(),
            _ => 0,
        };
        self.art25.at = Some((i, part));
        let (page, r) = a.beads[part];
        if let Some(v) = self.view_mut() {
            v.go_to(page, Some(r[1]));
        }
    }
}
