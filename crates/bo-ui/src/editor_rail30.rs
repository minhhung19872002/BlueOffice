//! The navigation column of the portfolio's preview (round 30): the reference puts the column of
//! the window beside the previewed PDF, with that file's own bookmarks, pages, comments, layers,
//! attachments and signatures. Measured at 125 %: column 50 px, icons 56 px apart from 47 px
//! below its top, edge strip 17 px.
use crate::editor_folio29::Card29;
use crate::editor_form8::text_w;
use crate::editor_portfolio::{paint_reach29, Hit29};
use crate::reader_icons::{self, Ink};
use crate::reader_view::{ReaderView, THUMB_KEY};
use crate::reader_window::kind_label;
use crate::{Painter, TextStyle};
use bo_pdfread::{LinkTarget, OutlineItem};
use bo_render::{PathSeg, Rgba};

/// The signatures of a file: name, what was found.
type Signs<'a> = &'a dyn Fn(&[u8]) -> Vec<(String, String)>;

const WHITE: Rgba = Rgba(255, 255, 255, 255);
const INK: Rgba = Rgba(34, 34, 34, 255);
const GREY: Rgba = Rgba(110, 110, 116, 255);
const STRIP: Rgba = Rgba(224, 224, 224, 255);
const PANEL: Rgba = Rgba(248, 249, 252, 255);

/// Icon and title of each panel, top to bottom.
pub(crate) const PANELS: [(&str, &str); 6] = [
    ("bookmark", "pdfRound30.railMarks"),
    ("pages", "pdfRound30.railPages"),
    ("comments", "pdfRound30.railNotes"),
    ("layers", "pdfRound30.railLayers"),
    ("attach", "pdfRound30.railFiles"),
    ("sign", "pdfRound30.railSigns"),
];
const PAGES: usize = 1;
const LAYERS: usize = 3;
/// Bookmarks and comments listed at most.
const MOST: usize = 5000;

/// A line of a panel.
#[derive(Debug, Clone, Default)]
pub(crate) struct Row30 {
    depth: usize,
    text: String,
    /// Smaller text below.
    note: String,
    /// Where a click goes.
    page: Option<(usize, Option<f32>)>,
    /// A layer, by its number, and whether it is shown.
    layer: Option<(usize, bool)>,
}

#[derive(Debug, Default)]
pub(crate) struct Rail30 {
    pub(crate) open: Option<usize>,
    /// The lines of the open panel; read again when `stale`.
    pub(crate) rows: Vec<Row30>,
    pub(crate) stale: bool,
    scroll: f32,
    reach: f32,
    /// The open panel (window pixels).
    pub(crate) panel: [f32; 4],
}

/// What the painting needs of the window.
pub(crate) struct Look30<'a> {
    pub k: f32,
    pub text: TextStyle,
    pub accent: Rgba,
    pub t: &'a dyn Fn(&str) -> String,
}

fn bookmarks(items: &[OutlineItem], depth: usize, out: &mut Vec<Row30>) {
    for i in items {
        if out.len() >= MOST || depth > 32 {
            return;
        }
        out.push(Row30 {
            depth,
            text: i.title.clone(),
            page: match i.target {
                Some(LinkTarget::Page { index, top }) => Some((index, top)),
                _ => None,
            },
            ..Row30::default()
        });
        bookmarks(&i.children, depth + 1, out);
    }
}

impl Rail30 {
    /// Another file is previewed: the same panel, its own lines.
    pub(crate) fn turn(&mut self) {
        self.stale = true;
        self.scroll = 0.0;
    }

    /// Open panel `k`, or close it when it is open.
    pub(crate) fn toggle(&mut self, k: usize) {
        self.open = (self.open != Some(k)).then_some(k);
        self.turn();
    }

    /// Read the lines of the open panel. `signs`: signatures as (name, what was found).
    pub(crate) fn fill(&mut self, v: &ReaderView, signs: Signs<'_>, t: &dyn Fn(&str) -> String) {
        self.stale = false;
        self.rows.clear();
        let doc = v.doc();
        match self.open {
            Some(0) => bookmarks(&doc.outline(), 0, &mut self.rows),
            Some(2) => {
                for a in doc.annotations().iter().take(MOST) {
                    let text = if a.contents.is_empty() {
                        t(kind_label(a.kind))
                    } else {
                        a.contents.lines().next().unwrap_or("").to_owned()
                    };
                    self.rows.push(Row30 {
                        text,
                        note: format!("{} {}", a.page + 1, a.author).trim_end().to_owned(),
                        page: Some((a.page, Some(a.rect[1]))),
                        ..Row30::default()
                    });
                }
            }
            Some(LAYERS) => self.rows.extend(doc.layers().into_iter().map(|l| Row30 {
                depth: l.depth,
                text: l.label,
                layer: l.group.map(|g| (g, l.on)),
                ..Row30::default()
            })),
            Some(4) => self
                .rows
                .extend(doc.attachments().into_iter().map(|a| Row30 {
                    text: a.name,
                    note: crate::editor_portfolio::size_label(a.size),
                    page: a.page.map(|p| (p, a.rect.map(|r| r[1]))),
                    ..Row30::default()
                })),
            Some(5) => {
                let bytes = if doc.has_signature() {
                    doc.bytes()
                } else {
                    &[]
                };
                let made = signs(bytes).into_iter().map(|(text, note)| Row30 {
                    text,
                    note,
                    ..Row30::default()
                });
                self.rows.extend(made);
                let free = doc.unsigned_fields().into_iter().map(|f| Row30 {
                    text: f.name,
                    page: Some((f.page, Some(f.rect[1]))),
                    ..Row30::default()
                });
                self.rows.extend(free);
            }
            _ => {}
        }
    }

    /// A click on line `n` (a page's picture in Pages).
    pub(crate) fn press(&mut self, n: usize, v: &mut ReaderView) {
        if self.open == Some(PAGES) {
            v.go_to(n, None);
            return;
        }
        let Some(r) = self.rows.get(n) else { return };
        if let Some((page, top)) = r.page {
            v.go_to(page, top);
        }
        if let Some((group, on)) = r.layer {
            v.doc_mut().set_layer_on(group, !on);
            v.document_changed();
            self.stale = true;
        }
    }

    pub(crate) fn wheel(&mut self, dy: f32) {
        self.scroll = (self.scroll + dy * 0.8).clamp(0.0, self.reach);
    }

    /// Scale and height of the picture of page `i`, `w` pixels wide.
    fn thumb(v: &ReaderView, i: usize, w: f32) -> (f32, f32) {
        let (pw, ph) = v.page_size(i);
        let s = w / pw.max(1.0);
        (s, (ph * s).round())
    }

    /// Ask for the pictures of the pages in sight.
    pub(crate) fn want(&self, v: &mut ReaderView, k: f32) {
        if self.open != Some(PAGES) || self.panel[3] <= 0.0 {
            return;
        }
        let mut y = (56.0 * k).round() - self.scroll;
        for i in 0..v.page_count() {
            let (s, h) = Self::thumb(v, i, (126.0 * k).round());
            if y + h > 0.0 {
                v.want_thumb(i, s);
            }
            y += h + (37.0 * k).round();
            if y > self.panel[3] {
                break;
            }
        }
    }

    /// Paint the column and the open panel in `r`; what is left for the pages.
    pub(crate) fn paint(
        &mut self,
        p: &mut dyn Painter,
        card: &Card29,
        r: [f32; 4],
        look: &Look30<'_>,
        hits: &mut Vec<([f32; 4], Hit29)>,
    ) -> [f32; 4] {
        let q = |n: f32| (n * look.k).round();
        p.fill_rect(r[0], r[1], q(50.0), r[3], WHITE);
        #[allow(clippy::cast_precision_loss)]
        for (n, (icon, _)) in PANELS.into_iter().enumerate() {
            let cy = r[1] + q(47.0) + q(56.0) * n as f32;
            let b = [r[0] + q(5.0), cy - q(20.0), q(40.0), q(40.0)];
            let on = self.open == Some(n);
            if on {
                p.fill_rect(b[0], b[1], b[2], b[3], Rgba(236, 236, 240, 255));
            }
            let ink = Ink {
                ink: if on { look.accent } else { INK },
                accent: if on { look.accent } else { INK },
            };
            reader_icons::draw(p, icon, b[0] + q(6.0), b[1] + q(6.0), q(28.0), ink);
            hits.push((b, Hit29::Rail(n)));
        }
        let wide = if self.open.is_some() {
            q(303.0).min((r[2] - q(120.0)).max(0.0))
        } else {
            0.0
        };
        self.panel = [r[0] + q(50.0), r[1], wide, r[3]];
        let strip = [self.panel[0] + wide, r[1], q(17.0), r[3]];
        p.fill_rect(strip[0], strip[1], strip[2], strip[3], STRIP);
        let (cx, cy, a) = (
            strip[0] + strip[2] / 2.0,
            strip[1] + strip[3] / 2.0,
            q(if self.open.is_some() { -4.0 } else { 4.0 }),
        );
        let mark = [
            PathSeg::M(cx - a, cy - q(6.0)),
            PathSeg::L(cx + a, cy),
            PathSeg::L(cx - a, cy + q(6.0)),
            PathSeg::Z,
        ];
        p.path(&mark, Some(INK), None);
        hits.push((strip, Hit29::RailEdge));
        if let (Some(n), true) = (self.open, wide > 0.0) {
            self.paint_panel(p, card, n, look, hits);
        }
        let x = strip[0] + strip[2];
        [x, r[1], (r[0] + r[2] - x).max(0.0), r[3]]
    }

    #[allow(clippy::cast_precision_loss)]
    fn paint_panel(
        &mut self,
        p: &mut dyn Painter,
        card: &Card29,
        n: usize,
        look: &Look30<'_>,
        hits: &mut Vec<([f32; 4], Hit29)>,
    ) {
        let q = |v: f32| (v * look.k).round();
        let (b, st) = (self.panel, look.text);
        p.fill_rect(b[0], b[1], b[2], b[3], PANEL);
        p.push_clip(b[0], b[1], b[2], b[3]);
        let title = (look.t)(PANELS[n].1);
        p.text(&title, b[0] + q(12.0), b[1] + q(14.0), st, INK);
        let top = b[1] + q(46.0);
        let seen = [b[0], top, b[2], (b[3] - q(46.0)).max(0.0)];
        p.push_clip(seen[0], seen[1], seen[2], seen[3]);
        let v = &card.view;
        let tall = if n == PAGES {
            let w = q(126.0);
            let mut y = b[1] + q(56.0) - self.scroll;
            let from = y;
            for i in 0..v.page_count() {
                let (_, h) = Self::thumb(v, i, w);
                let x = b[0] + ((b[2] - w) / 2.0).round();
                if y + h > seen[1] && y < seen[1] + seen[3] {
                    let edge = if v.current_page() == i {
                        (look.accent, 2.0)
                    } else {
                        (Rgba(207, 207, 208, 255), 1.0)
                    };
                    let e = edge.1;
                    p.fill_rect(x - e, y - e, w + 2.0 * e, h + 2.0 * e, edge.0);
                    p.fill_rect(x, y, w, h, WHITE);
                    if v.has_image(THUMB_KEY + i) {
                        #[allow(clippy::cast_possible_truncation)]
                        p.page(card.base + THUMB_KEY + i, x as i32, y as i32);
                    }
                    let label = (i + 1).to_string();
                    let lw = text_w(&label, st.size);
                    p.text(&label, x + (w - lw) / 2.0, y + h + q(5.0), st, INK);
                    hits.push(([x, y.max(seen[1]), w, h], Hit29::RailRow(i)));
                }
                y += h + q(37.0);
            }
            y - from + q(20.0)
        } else {
            let mut y = top - self.scroll;
            for (i, r) in self.rows.iter().enumerate() {
                let h = q(if r.note.is_empty() { 28.0 } else { 48.0 });
                if y + h > seen[1] && y < seen[1] + seen[3] {
                    let mut x = b[0] + q(12.0 + 18.0 * r.depth.min(8) as f32);
                    if let Some((_, on)) = r.layer {
                        let ink = Ink {
                            ink: if on { INK } else { Rgba(190, 190, 190, 255) },
                            accent: look.accent,
                        };
                        reader_icons::draw(p, "layers", x, y + q(4.0), q(20.0), ink);
                        x += q(26.0);
                    }
                    p.text(&r.text, x, y + q(5.0), st, INK);
                    if !r.note.is_empty() {
                        let small = TextStyle {
                            size: st.size * 0.86,
                            ..st
                        };
                        p.text(&r.note, x, y + q(26.0), small, GREY);
                    }
                    hits.push(([b[0], y.max(seen[1]), b[2], h], Hit29::RailRow(i)));
                }
                y += h;
            }
            if self.rows.is_empty() {
                let none = (look.t)("pdfRound30.railNone");
                p.text(&none, b[0] + q(12.0), top + q(5.0), st, GREY);
            }
            y - top + self.scroll
        };
        self.reach = (tall - seen[3]).max(0.0);
        self.scroll = self.scroll.min(self.reach);
        paint_reach29(p, seen, self.scroll, self.reach, q(5.0));
        p.pop_clip();
        p.pop_clip();
    }
}
