//! Round 16 of BlueEditor: the Format pane of the text markup tools and of Note, measured on
//! the reference editor (`docs/ui/REPORT-editor.md`, "Vòng 16").
//!
//! Text markup: six colour tiles ("Highlight Style"), a colour button with a palette and an
//! opacity button with a slider. Note: the note icons in a grid of six columns (one row until
//! opened) and the same two buttons. Every tool keeps its own colour and opacity. Lengths are
//! logical pixels from the pane's corner; the drawings are our own.
use crate::editor_format::{arrow, frame, TEXT};
use crate::editor_multi17::is_text_markup;
use crate::editor_window::inside;
use crate::editor_window::EditorWindow;
use crate::reader_window::{r16::note_glyph, Tool};
use crate::{Input, Key, Painter, TextStyle};
use bo_pdfread::{AnnotKind, NOTE_ICONS};
use bo_render::{PathSeg, Rgba};

#[path = "editor_look31.rs"]
mod access31;

/// Tile colours of the text markup tools (measured).
pub(crate) const TILES: [[u8; 3]; 6] = [
    [255, 255, 0],
    [0, 255, 255],
    [0, 255, 0],
    [255, 0, 255],
    [255, 114, 35],
    [179, 29, 251],
];
const TILE_CMDS: [&str; 6] = [
    "fmt.m.tile.0",
    "fmt.m.tile.1",
    "fmt.m.tile.2",
    "fmt.m.tile.3",
    "fmt.m.tile.4",
    "fmt.m.tile.5",
];
const ICON_CMDS: [&str; 15] = [
    "fmt.n.icon.0",
    "fmt.n.icon.1",
    "fmt.n.icon.2",
    "fmt.n.icon.3",
    "fmt.n.icon.4",
    "fmt.n.icon.5",
    "fmt.n.icon.6",
    "fmt.n.icon.7",
    "fmt.n.icon.8",
    "fmt.n.icon.9",
    "fmt.n.icon.10",
    "fmt.n.icon.11",
    "fmt.n.icon.12",
    "fmt.n.icon.13",
    "fmt.n.icon.14",
];

/// Shape Style tiles, line and fill: three outlines, then three filled shapes as in the
/// reference, in colours of our own.
type Tile = ([u8; 3], Option<[u8; 3]>);
pub(crate) const LINES: [Tile; 6] = [
    ([229, 34, 30], None),
    ([0, 112, 192], None),
    ([0, 150, 80], None),
    ([204, 102, 0], Some([255, 192, 112])),
    ([112, 48, 160], Some([205, 178, 226])),
    ([64, 72, 84], Some([190, 198, 208])),
];
const LINE_CMDS: [&str; 6] = [
    "fmt.s.tile.0",
    "fmt.s.tile.1",
    "fmt.s.tile.2",
    "fmt.s.tile.3",
    "fmt.s.tile.4",
    "fmt.s.tile.5",
];
const WIDTHS: [&str; 9] = ["0.5", "1", "1.5", "2", "3", "4", "6", "8", "12"];

/// Palette: five rows of ten shades, then the row of standard colours.
const SHADES: [[[u8; 3]; 10]; 5] = [
    [
        [242, 242, 242],
        [127, 127, 127],
        [214, 212, 202],
        [210, 218, 229],
        [217, 228, 240],
        [244, 219, 218],
        [234, 241, 221],
        [229, 223, 235],
        [216, 237, 242],
        [255, 234, 218],
    ],
    [
        [215, 215, 215],
        [89, 89, 89],
        [177, 176, 167],
        [161, 180, 201],
        [179, 202, 226],
        [233, 184, 182],
        [213, 226, 188],
        [203, 191, 215],
        [176, 220, 231],
        [255, 212, 181],
    ],
    [
        [190, 190, 190],
        [65, 65, 65],
        [118, 117, 112],
        [115, 143, 175],
        [143, 177, 213],
        [222, 149, 147],
        [192, 213, 155],
        [177, 160, 197],
        [137, 203, 218],
        [255, 191, 145],
    ],
    [
        [163, 163, 163],
        [42, 42, 42],
        [61, 61, 59],
        [20, 57, 92],
        [54, 96, 139],
        [149, 63, 60],
        [114, 139, 71],
        [97, 76, 119],
        [41, 128, 146],
        [190, 112, 59],
    ],
    [
        [126, 126, 126],
        [20, 20, 20],
        [29, 29, 28],
        [17, 40, 64],
        [38, 66, 94],
        [100, 44, 43],
        [77, 93, 49],
        [67, 53, 81],
        [31, 86, 99],
        [126, 77, 42],
    ],
];
const STANDARD: [[u8; 3]; 10] = [
    [200, 15, 18],
    [255, 20, 24],
    [255, 191, 40],
    [255, 255, 49],
    [138, 207, 87],
    [0, 175, 84],
    [0, 174, 238],
    [0, 111, 189],
    [0, 36, 95],
    [114, 50, 157],
];

/// An open colour palette or opacity slider.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Pop {
    Palette,
    Slider { dragging: bool },
}

/// State of the pane's round 16 parts.
#[derive(Debug, Default)]
pub(crate) struct Format16 {
    /// All note icons show, not only the first row.
    icons_open: bool,
    pub(crate) pop: Option<(Pop, [f32; 4])>,
    /// What the pane showed last: it stays, greyed, when the tool ends.
    last: Option<AnnotKind>,
    /// Opacity under the slider while it is dragged for selected comments (round 17): they
    /// take it on release, as one edit.
    pending: Option<u8>,
}

fn rgb(c: [u8; 3]) -> Rgba {
    Rgba(c[0], c[1], c[2], 255)
}

impl EditorWindow {
    fn px16(&self, v: f32) -> f32 {
        (v * self.r.ui_scale()).round()
    }

    /// The comment kind whose look the pane sets: a text markup tool or Note is on.
    pub(crate) fn look_kind16(&self) -> Option<AnnotKind> {
        if self.comment.tool.is_some() || self.edit_tool().is_some() {
            return None;
        }
        match self.r.current_tool() {
            Tool::Markup(k) => Some(k),
            Tool::Note => Some(AnnotKind::Note),
            _ => self.sel_kind17(),
        }
    }

    /// Forget the kept pane when another comment tool takes it.
    pub(crate) fn sync16(&mut self) {
        if let Some(k) = self.look_kind16() {
            if self.f16.last.replace(k).is_some_and(|l| l != k) {
                self.f16.pop = None;
            }
        } else {
            self.f16.pop = None;
            if self.comment.tool.is_some() {
                self.f16.last = None;
            }
        }
    }

    pub(crate) fn look16(&self, kind: AnnotKind) -> ([u8; 3], u8) {
        if let (Some(a), Some(v)) = (self.m17.sel.first(), self.r.view()) {
            let o = (v.doc().annotation_opacity(a) * 100.0).round() as u8;
            return (a.color, self.f16.pending.unwrap_or(o));
        }
        if let (true, Some(c)) = (self.look_kind16().is_none(), self.k18.shown.colour) {
            // Nothing is selected: the greyed pane keeps the last comment's colour.
            return (c, 100);
        }
        if kind == AnnotKind::Note {
            let s = self.r.r16.style;
            (s.colour, s.opacity)
        } else if !is_text_markup(kind) {
            let c = &self.comment;
            (c.color, (c.opacity * 100.0).round() as u8)
        } else {
            self.r.markup_look21(kind)
        }
    }

    fn set_look16(&mut self, colour: Option<[u8; 3]>, opacity: Option<u8>) {
        let Some(kind) = self.look_kind16() else {
            return;
        };
        if !self.m17.sel.is_empty() {
            self.restyle17(colour, opacity, None);
            return;
        }
        if kind == AnnotKind::Note {
            let s = &mut self.r.r16.style;
            s.colour = colour.unwrap_or(s.colour);
            s.opacity = opacity.unwrap_or(s.opacity);
        } else {
            self.r.set_markup_look21(kind, colour, opacity);
        }
    }

    /// Commands of the round 16 parts (`fmt.m.*`, `fmt.n.*`).
    pub(crate) fn command16(&mut self, cmd: &str) -> bool {
        let index = |p: &str| cmd.strip_prefix(p).and_then(|n| n.parse::<usize>().ok());
        if let Some(c) = index("fmt.m.tile.").and_then(|i| TILES.get(i)) {
            self.set_look16(Some(*c), None);
        } else if let Some((line, fill)) = index("fmt.s.tile.").and_then(|i| LINES.get(i)) {
            if self.m17.sel.is_empty() {
                self.set_look16(Some(*line), None);
            } else {
                self.tile18(*line, *fill);
            }
        } else if let Some(w) = cmd
            .strip_prefix("fmt.s.width.")
            .and_then(|v| v.parse::<f32>().ok())
        {
            self.restyle17(None, None, Some(w));
        } else if cmd == "fmt.s.width" {
            let now = self.width17();
            let items = WIDTHS
                .iter()
                .map(|v| {
                    let on = v.parse::<f32>().ok().zip(now);
                    (
                        format!("fmt.s.width.{v}"),
                        format!("{v} pt"),
                        on.is_some_and(|(a, b)| (a - b).abs() < 0.01),
                    )
                })
                .collect();
            self.pane_menu(items, cmd);
        } else if let Some(i) = index("fmt.n.icon.").filter(|i| *i < NOTE_ICONS.len()) {
            if self.m17.sel.is_empty() {
                self.r.r16.style.icon = i;
            } else {
                self.set_icons17(NOTE_ICONS[i]);
            }
        } else if cmd == "fmt.n.more" {
            self.f16.icons_open = !self.f16.icons_open;
        } else if self.command18(cmd) {
            return true;
        } else if ["fmt.m.color", "fmt.s.fill", "fmt.m.opacity"].contains(&cmd) {
            self.k18.fill = cmd == "fmt.s.fill";
            let Some(b) = self.pane.hits.iter().find(|h| h.1 == cmd).map(|h| h.0) else {
                return true;
            };
            let (pop, w, h) = if cmd == "fmt.m.opacity" {
                (Pop::Slider { dragging: false }, 245.6, 36.0)
            } else {
                (Pop::Palette, 176.0, 208.0)
            };
            let (w, h) = (self.px16(w), self.px16(h));
            let (sw, sh) = self.r.window_size();
            let x = (b[0] - self.px16(6.0)).min(sw - w - 2.0).max(0.0);
            let y = (b[1] + b[3] + self.px16(4.0)).min(sh - h - 2.0).max(0.0);
            self.f16.pop = Some((pop, [x, y, w, h]));
        } else {
            return false;
        }
        true
    }

    /// Input while the palette or the slider is open; true when used.
    pub(crate) fn pop_input16(&mut self, input: &Input) -> bool {
        let Some((pop, r)) = self.f16.pop else {
            return false;
        };
        match (*input).clone() {
            Input::Press { x, y, .. } if inside(r, x, y) => match pop {
                Pop::Palette => {
                    if y > r[1] + self.px16(184.0) {
                        self.f16.pop = None;
                        if let Some(k) = self.look_kind16() {
                            let c = if self.k18.fill {
                                self.k18.shown.look.fill.unwrap_or([255; 3])
                            } else {
                                self.look16(k).0
                            };
                            self.colors17 = Some(crate::editor_colors17::Colors17::new(c));
                        }
                    } else if self.k18.fill && inside(self.automatic16(r), x, y) {
                        self.fill18(None);
                        self.f16.pop = None;
                    } else if let Some(c) = self.palette_at16(r, x, y) {
                        self.pick_colour16(c);
                        self.f16.pop = None;
                    }
                }
                Pop::Slider { .. } => {
                    self.f16.pop = Some((Pop::Slider { dragging: true }, r));
                    self.slide16(r, x);
                }
            },
            // A press elsewhere, Esc and Enter only close it, as a menu.
            Input::Press { .. } | Input::Key(Key::Escape | Key::Enter, _) => self.f16.pop = None,
            Input::Drag { x, .. } if pop == (Pop::Slider { dragging: true }) => self.slide16(r, x),
            Input::Release { .. } => {
                if let Pop::Slider { .. } = pop {
                    self.f16.pop = Some((Pop::Slider { dragging: false }, r));
                }
                if let Some(v) = self.f16.pending.take() {
                    self.set_look16(None, Some(v));
                }
            }
            Input::Key(k @ (Key::Left | Key::Right), _) if matches!(pop, Pop::Slider { .. }) => {
                if let Some(kind) = self.look_kind16() {
                    let v = self.look16(kind).1;
                    let v = if k == Key::Left {
                        v.saturating_sub(5)
                    } else {
                        (v + 5).min(100)
                    };
                    self.set_look16(None, Some(v));
                }
            }
            Input::Resize { .. } | Input::Scale(_) => {
                self.f16.pop = None;
                return false;
            }
            Input::Context { x, y } if !inside(r, x, y) => self.f16.pop = None,
            Input::Move { .. }
            | Input::Drag { .. }
            | Input::Context { .. }
            | Input::Wheel(_)
            | Input::Zoom(_)
            | Input::Key(..)
            | Input::Text(_) => {}
            _ => return false,
        }
        true
    }

    /// The colour picked in More Colors.
    pub(crate) fn pick_colour16(&mut self, c: [u8; 3]) {
        if self.colour38(c) {
            return;
        }
        if self.k18.fill {
            self.fill18(Some(c));
        } else {
            self.set_look16(Some(c), None);
        }
    }

    /// Line width of the first selected drawing, or of the last one once nothing is selected.
    fn width17(&self) -> Option<f32> {
        let Some(a) = self.m17.sel.first() else {
            return self.k18.shown.width;
        };
        self.r.view()?.doc().drawing(a).map(|d| d.1.width)
    }

    fn slide16(&mut self, r: [f32; 4], x: f32) {
        let (a, w) = (r[0] + self.px16(50.0), self.px16(128.0));
        let v = ((x - a) / w * 100.0).round().clamp(0.0, 100.0) as u8;
        if self.m17.sel.is_empty() {
            self.set_look16(None, Some(v));
        } else {
            self.f16.pending = Some(v);
        }
    }

    /// Cells of the palette: box and colour.
    fn palette16(&self, r: [f32; 4]) -> Vec<([f32; 4], [u8; 3])> {
        let s = self.px16(12.8);
        let cell = |row_y: f32, i: usize| {
            [
                r[0] + self.px16(5.6 + 16.8 * i as f32),
                r[1] + self.px16(row_y),
                s,
                s,
            ]
        };
        let mut v = Vec::with_capacity(60);
        for (j, row) in SHADES.iter().enumerate() {
            for (i, c) in row.iter().enumerate() {
                v.push((cell(52.0 + 16.8 * j as f32, i), *c));
            }
        }
        for (i, c) in STANDARD.iter().enumerate() {
            v.push((cell(162.4, i), *c));
        }
        v
    }

    fn automatic16(&self, r: [f32; 4]) -> [f32; 4] {
        [
            r[0] + self.px16(5.6),
            r[1] + self.px16(5.6),
            r[2] - self.px16(11.2),
            self.px16(19.2),
        ]
    }

    fn palette_at16(&self, r: [f32; 4], x: f32, y: f32) -> Option<[u8; 3]> {
        if inside(self.automatic16(r), x, y) {
            return self.look_kind16().map(|k| self.default16(k));
        }
        self.palette16(r)
            .into_iter()
            .find(|c| inside(c.0, x, y))
            .map(|c| c.1)
    }

    /// The colour a tool starts with.
    fn default16(&self, kind: AnnotKind) -> [u8; 3] {
        if kind == AnnotKind::Note {
            crate::reader_window::r16::NoteStyle::default().colour
        } else if !is_text_markup(kind) {
            [255, 0, 0]
        } else {
            self.r.markup_colour21(kind)
        }
    }

    /// The pane's body for a text markup tool or Note; false when it shows something else.
    pub(crate) fn paint_look16(&mut self, p: &mut dyn Painter, x0: f32, y0: f32) -> bool {
        let live = self.look_kind16();
        let kept = || {
            let other = self.edit_tool().is_some()
                || self.comment.tool.is_some()
                || self.tools.tool.is_some();
            self.f16.last.filter(|_| !other)
        };
        let Some(kind) = live.or_else(kept) else {
            return false;
        };
        let px = |v: f32| self.px16(v);
        let (colour, _) = self.look16(kind);
        let shape = !is_text_markup(kind) && kind != AnnotKind::Note;
        let mut hits: Vec<([f32; 4], &'static str)> = Vec::new();
        let ty = y0 + px(35.0);
        // Text button and opacity button: left edges, and their tops.
        let (ax, ox, by) = if kind == AnnotKind::Note {
            self.section_heading(p, x0, ty, "pdfReader16.noteStyle");
            let shown = if self.f16.icons_open { 15 } else { 6 };
            let s = px(16.8);
            let own = self
                .m17
                .sel
                .first()
                .and_then(|a| self.r.view()?.doc().note_style(a));
            let chosen = own.map_or(self.r.r16.style.icon, |(n, _)| {
                NOTE_ICONS
                    .iter()
                    .position(|i| *i == n)
                    .unwrap_or(usize::MAX)
            });
            for (i, name) in NOTE_ICONS.iter().enumerate().take(shown) {
                let (cx, cy) = (
                    x0 + px(36.8 + 41.4 * (i % 6) as f32),
                    y0 + px(68.8 + 36.8 * (i / 6) as f32),
                );
                let (x, y) = ((cx - s / 2.0).round(), (cy - s / 2.0).round());
                note_glyph(p, name, x, y, s, Some(rgb(colour)), TEXT);
                let b = px(32.0);
                let r = [(cx - b / 2.0).round(), (cy - b / 2.0).round(), b, b];
                if i == chosen {
                    frame(p, r, self.r.theme().accent);
                }
                hits.push((r, ICON_CMDS[i]));
            }
            // The chevron shows the other icons.
            let (cx, cy, up) = if self.f16.icons_open {
                (x0 + px(134.4), y0 + px(187.0), true)
            } else {
                (x0 + px(117.6), y0 + px(113.6), false)
            };
            let (a, h) = (px(5.6), px(5.6) * if up { -1.0 } else { 1.0 });
            p.path(
                &[
                    PathSeg::M(cx - a, cy - h / 2.0),
                    PathSeg::L(cx, cy + h / 2.0),
                    PathSeg::L(cx + a, cy - h / 2.0),
                ],
                None,
                Some((TEXT, 1.0)),
            );
            let b = px(32.0);
            hits.push(([cx - b / 2.0, cy - b / 2.0, b, b], "fmt.n.more"));
            if self.f16.icons_open {
                (27.2, 87.2, 224.0)
            } else {
                (27.2, 64.0, 142.4)
            }
        } else if shape {
            self.section_heading(p, x0, y0 + px(45.0), "pdfEditor17.shapeStyle");
            for (i, (line, fill)) in LINES.iter().enumerate() {
                let s = px(28.0);
                let r = [x0 + px(29.6 + 40.0 * i as f32), y0 + px(74.4), s, s];
                // A 28 px square with a 2 px line.
                let w = px(2.0);
                p.fill_rect(r[0], r[1], s, s, rgb(*line));
                let inside = rgb(fill.unwrap_or([255; 3]));
                p.fill_rect(r[0] + w, r[1] + w, s - 2.0 * w, s - 2.0 * w, inside);
                hits.push((r, LINE_CMDS[i]));
            }
            if let Some(w) = self.width17() {
                // Three lines getting thicker, then the width.
                for (j, h) in [1.0, 2.0, 3.2].into_iter().enumerate() {
                    let y = y0 + px(132.8 + 4.8 * j as f32);
                    p.fill_rect(x0 + px(183.2), y, px(13.6), px(h), TEXT);
                }
                let r = [x0 + px(225.6), y0 + px(129.6), px(68.0), px(23.2)];
                frame(p, r, Rgba(204, 204, 204, 255));
                let st = TextStyle {
                    size: 17.0 / 1.375 * self.r.ui_scale(),
                    bold: false,
                };
                p.text(&format!("{w:.2}"), r[0] + px(6.0), r[1] + px(3.2), st, TEXT);
                arrow(p, r[0] + px(56.0), r[1] + px(10.4), px(6.4), TEXT);
                hits.push((r, "fmt.s.width"));
            }
            hits.extend(self.paint_buttons18(p, x0, y0));
            (31.2, 140.0, 128.8)
        } else {
            self.section_heading(p, x0, y0 + px(45.0), "pdfEditor16.highlightStyle");
            for (i, c) in TILES.iter().enumerate() {
                let s = px(28.0);
                let r = [x0 + px(29.6 + 40.0 * i as f32), y0 + px(71.2), s, s];
                self.tile16(p, r, *c);
                hits.push((r, TILE_CMDS[i]));
            }
            (31.2, 95.2, 125.6)
        };
        // Colour button: a framed A over the current colour, with an arrow.
        let s = px(16.0);
        let (bx, y) = (x0 + px(ax), y0 + px(by));
        frame(p, [bx, y, s, s], TEXT);
        let st = TextStyle {
            size: px(12.0),
            bold: false,
        };
        p.text("A", bx + px(4.4), y + px(0.4), st, TEXT);
        p.fill_rect(bx, y + px(17.0), s, px(4.0), rgb(colour));
        arrow(p, bx + px(19.6), y + px(9.6), px(6.4), TEXT);
        hits.push((
            [bx - px(3.0), y - px(3.0), px(32.0), px(27.0)],
            "fmt.m.color",
        ));
        // Opacity button: a framed chequer.
        let (bx, y) = (x0 + px(ox), y + px(2.4));
        frame(p, [bx, y, s, s], TEXT);
        let q = px(5.6);
        let grey = Rgba(222, 222, 222, 255);
        p.fill_rect(bx + s / 2.0, y + s / 2.0 - q, q, q, grey);
        p.fill_rect(bx + s / 2.0 - q, y + s / 2.0, q, q, grey);
        arrow(p, bx + px(23.2), y + px(7.2), px(6.4), TEXT);
        hits.push((
            [bx - px(3.0), y - px(3.0), px(36.0), px(22.0)],
            "fmt.m.opacity",
        ));
        if live.is_some() {
            self.pane.hits.extend(hits);
        } else {
            // The tool ended: greyed until ×.
            let w = self.r.right_pane_rect()[2] - px(12.0);
            // Below the heading, down to the last row of buttons.
            let (top, end) = match kind {
                AnnotKind::Note => (52.0, by + 30.0),
                _ if shape => (68.0, by + 64.0),
                _ => (68.0, by + 30.0),
            };
            let top = y0 + px(top);
            p.fill_rect(
                x0 + px(12.0),
                top,
                w,
                y0 + px(end) - top,
                Rgba(255, 255, 255, 140),
            );
        }
        let ty = match kind {
            AnnotKind::Note if self.f16.icons_open => 266.4,
            AnnotKind::Note => 184.8,
            _ if shape => 212.0,
            _ => 172.8,
        };
        let ty = y0 + self.px16(ty);
        self.paint_arrange17(p, x0, ty, shape);
        true
    }

    /// A colour tile: the colour on the lower third and a marker pen (our own drawing).
    fn tile16(&self, p: &mut dyn Painter, r: [f32; 4], c: [u8; 3]) {
        let edge = Rgba(204, 204, 204, 255);
        let ink = Rgba(110, 110, 110, 255);
        frame(p, r, edge);
        let top = self.px16(18.0);
        p.fill_rect(r[0] + 1.0, r[1] + top, r[2] - 2.0, r[3] - top - 1.0, rgb(c));
        let k = r[2] / 28.0;
        let at = |x: f32, y: f32| (r[0] + x * k, r[1] + y * k);
        let poly = |pts: &[(f32, f32)]| {
            let mut v: Vec<PathSeg> = Vec::with_capacity(pts.len() + 1);
            for (i, &(x, y)) in pts.iter().enumerate() {
                let (x, y) = at(x, y);
                v.push(if i == 0 {
                    PathSeg::M(x, y)
                } else {
                    PathSeg::L(x, y)
                });
            }
            v.push(PathSeg::Z);
            v
        };
        // Barrel from the corner, then the chisel tip.
        let barrel = poly(&[(27.5, 13.0), (27.5, 21.0), (24.5, 23.5), (20.5, 19.5)]);
        p.path(&barrel, Some(Rgba(214, 214, 214, 255)), Some((ink, 1.0)));
        let tip = poly(&[(20.5, 19.5), (24.5, 23.5), (21.5, 26.0), (17.0, 26.0)]);
        p.path(&tip, Some(rgb(c)), Some((ink, 1.0)));
    }

    /// The open palette or slider, over the pane.
    pub(crate) fn paint_pop16(&mut self, p: &mut dyn Painter) {
        let (Some((pop, r)), Some(kind)) = (self.f16.pop, self.look_kind16()) else {
            return;
        };
        let px = |v: f32| self.px16(v);
        let st = TextStyle {
            size: 17.0 / 1.375 * self.r.ui_scale(),
            bold: false,
        };
        let edge = Rgba(204, 204, 204, 255);
        p.fill_rect(r[0], r[1], r[2], r[3], Rgba(255, 255, 255, 255));
        frame(p, r, edge);
        let (colour, opacity) = self.look16(kind);
        if pop == Pop::Palette {
            let blue = Rgba(120, 140, 165, 255);
            let a = self.automatic16(r);
            frame(p, a, blue);
            let s = px(14.4);
            let sw = [a[0] + px(2.4), a[1] + px(2.4), s, s];
            let fill = self.k18.fill;
            let colour = if fill {
                self.k18.shown.look.fill
            } else {
                Some(colour)
            };
            if fill {
                let line = [
                    PathSeg::M(sw[0] + 1.0, sw[1] + s - 1.0),
                    PathSeg::L(sw[0] + s - 1.0, sw[1] + 1.0),
                ];
                p.path(&line, None, Some((Rgba(229, 34, 30, 255), px(1.6))));
            } else {
                p.fill_rect(sw[0], sw[1], s, s, rgb(self.default16(kind)));
            }
            frame(p, sw, blue);
            let auto = self.t(if fill {
                "pdfEditor18.noColor"
            } else {
                "pdfEditor16.automatic"
            });
            p.text(&auto, a[0] + px(58.0), a[1] + px(1.6), st, TEXT);
            let shades = self.t("pdfEditor16.shades");
            p.text(&shades, r[0] + px(4.0), r[1] + px(31.0), st, TEXT);
            let std = self.t("pdfEditor16.standard");
            p.text(&std, r[0] + px(4.0), r[1] + px(142.0), st, TEXT);
            for (b, c) in self.palette16(r) {
                p.fill_rect(b[0], b[1], b[2], b[3], rgb(c));
                frame(p, b, if Some(c) == colour { TEXT } else { blue });
            }
            p.fill_rect(r[0] + 1.0, r[1] + px(184.0), r[2] - 2.0, 1.0, edge);
            let more = self.t("pdfEditor17.moreColors");
            let w = crate::editor_form8::text_w(&more, st.size);
            let x = (r[0] + (r[2] - w) / 2.0).round();
            p.text(&more, x, r[1] + px(188.8), st, TEXT);
            return;
        }
        let ty = r[1] + px(8.0);
        p.text("0", r[0] + px(20.8), ty, st, TEXT);
        p.text("100", r[0] + px(202.4), ty, st, TEXT);
        let (x, w) = (r[0] + px(50.0), px(128.0));
        let cy = r[1] + px(19.2);
        let accent = self.r.theme().accent;
        p.fill_rect(x, cy - px(1.0), w, px(2.0), accent);
        let kx = x + w * f32::from(opacity) / 100.0;
        let knob = crate::reader_window::circle(kx, cy, px(6.4));
        p.path(&knob, Some(Rgba(255, 255, 255, 255)), Some((edge, 1.0)));
        // The value shows while it is not at the end marks.
        if opacity < 100 && opacity > 0 {
            let v = format!("{opacity}%");
            p.text(
                &v,
                kx - px(10.0),
                r[1] + px(22.0),
                TextStyle {
                    size: st.size * 0.75,
                    ..st
                },
                TEXT,
            );
        }
    }
}
