//! Round 18 of BlueEditor's Format pane (`docs/ui/REPORT-editor.md`, "Vòng 18"): the fill and
//! line style of selected drawings, what the pane keeps showing when nothing is selected, and
//! the small toolbar over the selection (four colours for one drawing, the align commands for
//! several). Sizes are logical pixels measured on the reference editor; the drawings are ours.
use crate::editor_format::{arrow, frame, TEXT};
use crate::editor_panes31::item31;
use crate::editor_window::{inside, EditorWindow};
use crate::reader_icons::{self, Ink};
use crate::{AccessItem, AccessRole};
use crate::{Input, Key, Painter};
use bo_pdfread::{Annot, AnnotKind, LineStyle, ShapeLook};
use bo_render::{PathSeg, Rgba};

const WHITE: Rgba = Rgba(255, 255, 255, 255);
const GREY: Rgba = Rgba(170, 170, 170, 255);
const EDGE: Rgba = Rgba(222, 222, 222, 255);

/// Dash and gap lengths of the menu's lines in points, as the reference applies them.
const DASHES: [&[f32]; 6] = [
    &[2.0, 2.0],
    &[3.0, 3.0],
    &[4.0, 4.0],
    &[4.0, 3.0, 2.0, 3.0],
    &[16.0, 3.0, 4.0, 3.0],
    &[8.0, 4.0, 4.0, 4.0],
];
/// The same lines as the menu draws them: dash and gap lengths, measured (unscaled pixels).
const SHOWN: [&[f32]; 6] = [
    &[5.8, 3.2],
    &[10.4, 3.2],
    &[13.0, 4.8],
    &[13.0, 4.8, 4.0, 4.8],
    &[13.0, 9.6, 26.4, 9.6],
    &[21.6, 10.0, 8.4, 10.0],
];
/// Size of the line style menu: width and one row.
const MENU_W: f32 = 114.4;
const ROW_H: f32 = 35.2;

/// Rows of the menu for a drawing: clouds only for closed shapes.
fn styles(closed: bool) -> Vec<LineStyle> {
    let mut v = vec![LineStyle::Solid];
    v.extend(DASHES.iter().map(|d| LineStyle::Dashed(d.to_vec())));
    if closed {
        v.extend([LineStyle::Cloudy(1), LineStyle::Cloudy(2)]);
    }
    v
}

/// Colours of the toolbar over one drawing (our own).
const QUICK: [(&str, [u8; 3]); 4] = [
    ("bar18.colour.0", [0, 112, 192]),
    ("bar18.colour.1", [255, 140, 0]),
    ("bar18.colour.2", [0, 150, 80]),
    ("bar18.colour.3", [229, 34, 30]),
];
/// Commands of the toolbar over several comments: command, icon, comments needed.
const ALIGN: [(&str, &str, usize); 11] = [
    ("cm17.left", "objAlignLeft", 2),
    ("cm17.center", "objAlignCenter", 2),
    ("cm17.right", "objAlignRight", 2),
    ("cm17.top", "objAlignTop", 2),
    ("cm17.middle", "objAlignMiddle", 2),
    ("cm17.bottom", "objAlignBottom", 2),
    ("cm17.distDown", "objDistDown", 3),
    ("cm17.distAcross", "objDistAcross", 3),
    ("cm17.pageDown", "cmPageDown", 1),
    ("cm17.pageAcross", "cmPageAcross", 1),
    ("cm17.pageBoth", "cmPageBoth", 1),
];

/// What the pane shows of the selection; it stays, greyed, when nothing is selected.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shown18 {
    pub colour: Option<[u8; 3]>,
    pub width: Option<f32>,
    pub look: ShapeLook,
}

/// State of the round 18 parts.
#[derive(Debug, Default)]
pub(crate) struct Look18 {
    pub shown: Shown18,
    /// The open line style menu: its box and the row under the keyboard or the pointer.
    pub(crate) menu: Option<([f32; 4], usize)>,
    /// The colour dialog and palette set the fill, not the line.
    pub fill: bool,
    /// "Select…" of the colour dialog waits for a click on the wanted colour.
    pub picking: bool,
}

/// The toolbar over the selection: its box and its buttons (`false`: grey).
struct Bar {
    rect: [f32; 4],
    items: Vec<(&'static str, [f32; 4], bool)>,
}

impl EditorWindow {
    fn px18(&self, v: f32) -> f32 {
        (v * self.r.ui_scale()).round()
    }

    /// Read what the pane shows from the first selected comment.
    pub(crate) fn sync18(&mut self) {
        let (Some(a), Some(v)) = (self.m17.sel.first(), self.r.view()) else {
            self.k18.menu = None;
            return;
        };
        self.k18.shown = Shown18 {
            colour: Some(a.color),
            width: v.doc().drawing(a).map(|d| d.1.width),
            look: v.doc().shape_look(a).unwrap_or_default(),
        };
    }

    /// Give the selection the line and fill of a Shape Style tile, as one step.
    pub(crate) fn tile18(&mut self, line: [u8; 3], fill: Option<[u8; 3]>) {
        let sel = self.m17.sel.clone();
        let r = self.doc_edit(|d| d.set_shape_style(&sel, line, fill));
        self.edit_result(r);
        self.sync17();
    }

    /// Fill the selection, or take its fill away.
    pub(crate) fn fill18(&mut self, c: Option<[u8; 3]>) {
        let sel = self.m17.sel.clone();
        let r = self.doc_edit(|d| d.set_shape_fill(&sel, c));
        self.edit_result(r);
        self.sync17();
    }

    fn line18(&mut self, i: usize) {
        if let Some(s) = styles(self.k18.shown.look.closed).get(i) {
            let sel = self.m17.sel.clone();
            let r = self.doc_edit(|d| d.set_line_style(&sel, s));
            self.edit_result(r);
            self.sync17();
        }
        self.k18.menu = None;
    }

    /// Commands of the line style button and the toolbar (`fmt.s.line`, `bar18.*`).
    pub(crate) fn command18(&mut self, cmd: &str) -> bool {
        if cmd == "fmt.s.line" {
            let Some(b) = self.pane.hits.iter().find(|h| h.1 == cmd).map(|h| h.0) else {
                return true;
            };
            let look = &self.k18.shown.look;
            let rows = styles(look.closed);
            let now = rows.iter().position(|s| *s == look.line);
            #[allow(clippy::cast_precision_loss)]
            let h = self.px18(ROW_H * rows.len() as f32 + 1.6);
            let w = self.px18(MENU_W);
            let (sw, sh) = self.r.window_size();
            let x = b[0].min(sw - w - 2.0).max(0.0);
            let y = (b[1] + b[3]).min(sh - h - 2.0).max(0.0);
            self.k18.menu = Some(([x, y, w, h], now.unwrap_or(0)));
        } else if let Some(c) = QUICK.iter().find(|q| q.0 == cmd) {
            self.restyle17(Some(c.1), None, None);
        } else if cmd == "bar18.more" {
            self.format_open8 = true;
            self.comment_pane8 = true;
            self.sync_format();
        } else {
            return false;
        }
        true
    }

    /// Input while the line style menu is open, or a press on the toolbar; true when used.
    pub(crate) fn input18(&mut self, input: &Input) -> bool {
        let Some((r, at)) = self.k18.menu else {
            return false;
        };
        let rows = styles(self.k18.shown.look.closed).len();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let row = |y: f32| (((y - r[1]) / self.px18(ROW_H)).max(0.0) as usize).min(rows - 1);
        match *input {
            Input::Press { x, y, .. } if inside(r, x, y) => self.line18(row(y)),
            Input::Press { .. } | Input::Key(Key::Escape, _) => self.k18.menu = None,
            Input::Context { x, y } if !inside(r, x, y) => self.k18.menu = None,
            Input::Move { x, y } if inside(r, x, y) => self.k18.menu = Some((r, row(y))),
            Input::Key(Key::Down, _) => self.k18.menu = Some((r, (at + 1) % rows)),
            Input::Key(Key::Up, _) => self.k18.menu = Some((r, (at + rows - 1) % rows)),
            Input::Key(Key::Enter, _) => self.line18(at),
            Input::Resize { .. } | Input::Scale(_) => {
                self.k18.menu = None;
                return false;
            }
            Input::Move { .. }
            | Input::Drag { .. }
            | Input::Release { .. }
            | Input::Context { .. }
            | Input::Wheel(_)
            | Input::Zoom(_)
            | Input::Key(..)
            | Input::Text(_) => {}
            _ => return false,
        }
        true
    }

    /// The rows of the open line style menu for assistive technology (round 31).
    pub(crate) fn styles31(&self) -> Option<Vec<AccessItem>> {
        let (r, at) = self.k18.menu?;
        let h = self.px18(ROW_H);
        let rows = styles(self.k18.shown.look.closed);
        let mut out: Vec<AccessItem> = Vec::with_capacity(rows.len() + 1);
        let mut y = r[1];
        for (i, s) in rows.iter().enumerate() {
            let name = match s {
                LineStyle::Solid => self.t("pdfEditor11.solid"),
                LineStyle::Dashed(_) => format!("{} {i}", self.t("pdfEditor11.dashed")),
                LineStyle::Cloudy(n) => format!("{} {n}", self.t("pdfEditor31.pane.cloudy")),
            };
            let b = [r[0], y, r[2], h];
            let mut a = item31(format!("style:{i}"), name, AccessRole::MenuItem, b);
            a.selected = i == at;
            out.push(a);
            y += h;
        }
        let name = self.t("pdfEditor11.lineStyle");
        let name = name.trim_end_matches(':').to_owned();
        out.push(item31("over".into(), name, AccessRole::Menu, r));
        Some(out)
    }

    pub(crate) fn style_focus31(&self) -> Option<String> {
        self.k18.menu.map(|(_, at)| format!("style:{at}"))
    }

    /// The toolbar for the selection as it is on screen.
    fn bar18(&self) -> Option<Bar> {
        let v = self.r.view()?;
        let own = |a: &&Annot| !crate::editor_multi17::is_text_markup(a.kind);
        let sel: Vec<&Annot> = self.m17.sel.iter().filter(own).collect();
        let boxes: Vec<[f32; 4]> = sel
            .iter()
            .filter_map(|a| v.doc_rect_to_window(a.page, a.rect))
            .collect();
        let first = *boxes.first()?;
        let one = sel.len() == 1;
        if one && (matches!(sel[0].kind, AnnotKind::Note | AnnotKind::Stamp) || !self.drawn18()) {
            return None;
        }
        let (mut l, mut t, mut b) = (first[0], first[1], first[1] + first[3]);
        for r in &boxes[1..] {
            l = l.min(r[0]);
            t = t.min(r[1]);
            b = b.max(r[1] + r[3]);
        }
        let n = if one { QUICK.len() + 1 } else { ALIGN.len() };
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (self.px18(24.8 * n as f32 + 4.0), self.px18(32.0));
        let f = v.frame();
        // Over the selection, under it when there is no room above.
        let above = t - h - self.px18(3.2);
        let y = if above >= f[1] {
            above
        } else {
            b + self.px18(3.2)
        };
        if y + h > f[1] + f[3] || b < f[1] || t > f[1] + f[3] {
            return None;
        }
        let x = l.min(f[0] + f[2] - w).max(f[0]);
        let s = self.px18(24.8);
        #[allow(clippy::cast_precision_loss)]
        let place = |i: usize| {
            let cx = x + self.px18(14.4 + 24.8 * i as f32);
            [(cx - s / 2.0).round(), y + ((h - s) / 2.0).round(), s, s]
        };
        let items = if one {
            let more = ("bar18.more", place(QUICK.len()), true);
            let colours = QUICK.iter().enumerate();
            colours
                .map(|(i, q)| (q.0, place(i), true))
                .chain([more])
                .collect()
        } else {
            let all = ALIGN.iter().enumerate();
            all.map(|(i, a)| (a.0, place(i), sel.len() >= a.2))
                .collect()
        };
        Some(Bar {
            rect: [x.round(), y.round(), w, h],
            items,
        })
    }

    fn drawn18(&self) -> bool {
        self.k18.shown.width.is_some()
    }

    /// A press on the toolbar: its command (empty between the buttons).
    pub(crate) fn bar_hit18(&self, x: f32, y: f32) -> Option<&'static str> {
        let b = self.bar18().filter(|b| inside(b.rect, x, y))?;
        let hit = b.items.iter().find(|i| i.2 && inside(i.1, x, y));
        Some(hit.map_or("", |i| i.0))
    }

    /// Paint the toolbar.
    pub(crate) fn paint_bar18(&self, p: &mut dyn Painter) {
        let Some(b) = self.bar18() else { return };
        let r = b.rect;
        p.fill_rect(r[0], r[1], r[2], r[3], WHITE);
        frame(p, r, EDGE);
        let (px, py) = self.pointer();
        for (cmd, q, on) in &b.items {
            if *on && inside(*q, px, py) {
                p.fill_rect(q[0], q[1], q[2], q[3], Rgba(238, 238, 238, 255));
            }
            let (cx, cy) = (q[0] + q[2] / 2.0, q[1] + q[3] / 2.0);
            let circle = |r: f32| crate::reader_window::circle(cx, cy, r);
            if let Some(c) = QUICK.iter().find(|c| c.0 == *cmd) {
                let ink = Rgba(c.1[0], c.1[1], c.1[2], 255);
                p.path(
                    &circle(self.px18(7.0)),
                    Some(WHITE),
                    Some((ink, self.px18(2.0))),
                );
            } else if let Some(a) = ALIGN.iter().find(|a| a.0 == *cmd) {
                let ink = if *on { TEXT } else { GREY };
                let s = self.px18(20.0);
                reader_icons::draw_weight(
                    p,
                    a.1,
                    (cx - s / 2.0).round(),
                    (cy - s / 2.0).round(),
                    s,
                    Ink { ink, accent: ink },
                    0.9,
                );
            } else {
                p.path(&circle(self.px18(7.6)), Some(WHITE), Some((GREY, 1.0)));
                for d in [-1.0_f32, 0.0, 1.0] {
                    let dot =
                        crate::reader_window::circle(cx + d * self.px18(3.6), cy, self.px18(1.0));
                    p.path(&dot, Some(TEXT), None);
                }
            }
        }
    }

    /// The fill and line style buttons of the Shape Style section at the pane's corner; the
    /// buttons' boxes and commands.
    pub(crate) fn paint_buttons18(
        &self,
        p: &mut dyn Painter,
        x0: f32,
        y0: f32,
    ) -> Vec<([f32; 4], &'static str)> {
        let px = |v: f32| self.px18(v);
        let look = &self.k18.shown.look;
        let mut hits = Vec::new();
        if look.closed {
            // A paint bucket tilted over the fill colour (our drawing).
            let (x, y, s) = (x0 + px(83.2), y0 + px(128.8), px(16.0));
            let at = |u: f32, v: f32| (x + u * s, y + v * s);
            let quad = |pts: [(f32, f32); 4]| {
                let [a, b, c, d] = pts.map(|q| at(q.0, q.1));
                [
                    PathSeg::M(a.0, a.1),
                    PathSeg::L(b.0, b.1),
                    PathSeg::L(c.0, c.1),
                    PathSeg::L(d.0, d.1),
                    PathSeg::Z,
                ]
            };
            let body = quad([(0.45, 0.1), (0.88, 0.5), (0.45, 0.9), (0.05, 0.5)]);
            p.path(&body, Some(WHITE), Some((TEXT, 1.0)));
            let half = quad([(0.05, 0.5), (0.88, 0.5), (0.45, 0.9), (0.45, 0.9)]);
            p.path(&half, Some(Rgba(222, 222, 222, 255)), Some((TEXT, 1.0)));
            let bar = [x, y + px(17.0), s, px(4.0)];
            match look.fill {
                Some(c) => {
                    p.fill_rect(bar[0], bar[1], bar[2], bar[3], Rgba(c[0], c[1], c[2], 255));
                }
                None => frame(p, bar, GREY),
            }
            arrow(p, x + px(19.6), y + px(9.6), px(6.4), TEXT);
            let r = [x - px(3.0), y - px(3.0), px(32.0), px(27.0)];
            hits.push((r, "fmt.s.fill"));
        }
        if look.dashes {
            let (x, y) = (x0 + px(31.2), y0 + px(164.8));
            // Four lines from short dashes to a whole one.
            for (j, (dash, gap)) in [(2.0_f32, 1.4_f32), (3.6, 1.6), (7.0, 2.0), (16.0, 1.0)]
                .into_iter()
                .enumerate()
            {
                let ly = y + px([0.0, 5.0, 10.0, 15.0][j]);
                let mut u = 0.0;
                while u < 16.0 {
                    let w = dash.min(16.0 - u);
                    p.fill_rect(x + px(u), ly, px(w).max(1.0), px(1.0).max(1.0), TEXT);
                    u += dash + gap;
                }
            }
            arrow(p, x + px(23.6), y + px(6.4), px(6.4), TEXT);
            let r = [x - px(3.0), y - px(4.0), px(36.0), px(24.0)];
            hits.push((r, "fmt.s.line"));
        }
        hits
    }

    /// The open line style menu.
    pub(crate) fn paint_menu18(&self, p: &mut dyn Painter) {
        let Some((r, at)) = self.k18.menu else { return };
        p.fill_rect(r[0], r[1], r[2], r[3], WHITE);
        let k = self.r.ui_scale();
        for (i, s) in styles(self.k18.shown.look.closed).iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = r[1] + (ROW_H * i as f32 * k).round();
            let h = self.px18(ROW_H);
            if i == at {
                p.fill_rect(r[0], y, r[2], h, Rgba(238, 238, 238, 255));
            }
            let (x0, x1) = (r[0] + 3.2 * k, r[0] + 103.2 * k);
            let cy = (y + 19.0 * k).round();
            let t = (1.6 * k).round();
            match s {
                LineStyle::Solid => p.fill_rect(x0.round(), cy, (x1 - x0).round(), t, TEXT),
                LineStyle::Dashed(_) => {
                    let d = SHOWN.get(i.wrapping_sub(1)).copied().unwrap_or_default();
                    let (mut x, mut j) = (x0, 0);
                    while x < x1 && !d.is_empty() {
                        let w = d[j % d.len()] * k;
                        if j % 2 == 0 {
                            p.fill_rect(x.round(), cy, w.min(x1 - x).round().max(1.0), t, TEXT);
                        }
                        x += w;
                        j += 1;
                    }
                }
                LineStyle::Cloudy(n) => {
                    // Measured on the reference: lopsided arcs whose far end hangs below the
                    // start of the next one. Step, end and top across; start, top, end down.
                    let [w, ex, ox, sy, py, ty] = if *n == 1 {
                        [12.1, 13.9, 5.2, 2.3, -5.3, 7.0]
                    } else {
                        [19.1, 22.4, 8.4, 0.3, -10.5, 7.5]
                    }
                    .map(|v: f32| v * k);
                    let mut path = Vec::new();
                    let mut x = x0;
                    while x + ex <= x1 + 1.0 {
                        let (down, on) = (ex - ox, x + ox);
                        path.extend([
                            PathSeg::M(x, cy + sy),
                            PathSeg::C(
                                x + 0.25 * ox,
                                cy + sy + 0.7 * (py - sy),
                                x + 0.55 * ox,
                                cy + py,
                                on,
                                cy + py,
                            ),
                            PathSeg::C(
                                on + 0.4 * down,
                                cy + py,
                                on + 0.75 * down,
                                cy + py + 0.5 * (ty - py),
                                x + ex,
                                cy + ty,
                            ),
                        ]);
                        x += w;
                    }
                    p.path(&path, None, Some((TEXT, 1.2 * k)));
                }
            }
        }
        frame(p, r, Rgba(204, 204, 204, 255));
    }

    /// The colour under the pointer the host read for "Select…" (`None`: it could not).
    pub fn colour_picked(&mut self, c: Option<[u8; 3]>) {
        if self.r.skins29_picked(c) {
            return;
        }
        self.k18.picking = false;
        if let (Some(d), Some(c)) = (self.colors17.as_mut(), c) {
            d.pick(c);
        }
    }
}
