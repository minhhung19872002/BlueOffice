//! Slicers and timelines as a static picture of their state ([MS-XLSX] `sle:slicer` /
//! `tsle:timeslicer` frames over the cells of their anchor, §20.5.2.33).
//!
//! Sizes and colours are black-box measurements on exports of the reference spreadsheet: the 14
//! slicer styles with every state of a button, 12 timeline styles, and frames with several columns,
//! heights, a scroll bar and hidden parts. Numbers are points at 100 %.

use super::{
    f, CellRef, Command, DrawingKind, DrawingRef, FaceId, PaneRegion, PathSeg, Rect, Renderer, Rgba,
};
use crate::color::{apply_tint, parse_hex, theme_rgb};
use bo_model::sheet::{Slicer, Timeline};
use bo_render::{GradientStop, Paint};

/// Frame line, line under the caption and lines of the buttons.
const LINE: f64 = 0.75;
/// Size of the captions and the buttons' texts.
const TEXT: f32 = 11.0;
/// From the frame to its content.
const PAD: f64 = 6.75;
/// Room kept in the header of a slicer for its two buttons, which are not printed.
const HEAD_BUTTONS: f64 = 36.0;
/// Between two buttons.
const GAP: f64 = 2.25;
/// Scroll bar of a slicer and the space before it.
const BAR: f64 = 12.75;
const BAR_GAP: f64 = 3.75;

const WHITE: Rgba = Rgba(255, 255, 255, 255);
const BLACK: Rgba = Rgba(0, 0, 0, 255);

const fn grey(v: u8) -> Rgba {
    Rgba(v, v, v, 255)
}

/// How a button is drawn: its fill (at the top and the bottom), line and text.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Button {
    fill: (Rgba, Rgba),
    line: Option<Rgba>,
    text: Rgba,
}

impl Button {
    const fn flat(fill: Rgba, line: Option<Rgba>, text: Rgba) -> Self {
        Self {
            fill: (fill, fill),
            line,
            text,
        }
    }
}

/// The colours of a slicer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    back: Rgba,
    header: Option<Rgba>,
    caption: Rgba,
    border: Rgba,
    rule: Rgba,
    on: Button,
    off: Button,
    /// The same without data under the other filters.
    on_empty: Button,
    off_empty: Button,
}

fn hex(s: &str) -> Option<Rgba> {
    parse_hex(s).map(|(r, g, b)| Rgba(r, g, b, 255))
}

/// Points of a day in the strip of a timeline by level (years, quarters, months, days).
const DAY: [f64; 4] = [0.1062, 0.2707, 1.15, 21.5];

/// `y`-`m` moved by `n` months.
fn months_on(y: i64, m: u32, n: u32) -> (i64, u32) {
    let k = m - 1 + n;
    (y + i64::from(k / 12), k % 12 + 1)
}

/// Short names of the months.
fn month(m: u32, vi: bool) -> String {
    const NAMES: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    if vi {
        return format!("Thg {m}");
    }
    NAMES
        .get(m.saturating_sub(1) as usize)
        .copied()
        .unwrap_or_default()
        .to_owned()
}

/// Name of the quarter with month `m`: short in every language, as wide as its period.
fn quarter(m: u32) -> String {
    format!("Q{}", m.saturating_sub(1) / 3 + 1)
}

/// `Mar - May 2024`: the days `a..=b` in the largest units of `level` or months they fill.
fn range_label(
    a: (i64, u32, u32),
    b: (i64, u32, u32),
    next: (i64, u32, u32),
    level: u32,
    vi: bool,
) -> String {
    let whole = a.2 == 1 && next.2 == 1;
    let years = whole && a.1 == 1 && next.1 == 1;
    let quarters = whole && a.1 % 3 == 1 && next.1 % 3 == 1;
    if level == 0 && years {
        return if a.0 == b.0 {
            a.0.to_string()
        } else {
            format!("{} - {}", a.0, b.0)
        };
    }
    let name = |(_, m, d): (i64, u32, u32)| {
        if level == 1 && quarters {
            quarter(m)
        } else if whole {
            month(m, vi)
        } else {
            format!("{} {d}", month(m, vi))
        }
    };
    let (first, last) = (name(a), name(b));
    if a.0 != b.0 {
        format!("{first} {} - {last} {}", a.0, b.0)
    } else if first == last {
        format!("{first} {}", a.0)
    } else {
        format!("{first} - {last} {}", a.0)
    }
}

impl Renderer<'_> {
    /// The slicer or timeline `which` in pane `p`.
    pub(super) fn frame(&mut self, p: &PaneRegion, which: DrawingRef) {
        let Some(sheet) = self.wb.sheets.iter().position(|s| std::ptr::eq(s, self.ws)) else {
            return;
        };
        let ws = self.ws;
        let (slicer, timeline) = match which.kind {
            DrawingKind::Slicer => (ws.slicers.get(which.index), None),
            _ => (None, ws.timelines.get(which.index)),
        };
        let (from, to, offsets) = match (slicer, timeline) {
            (Some(s), _) => (
                s.from,
                s.to.unwrap_or(CellRef::new(s.from.row + 10, s.from.col + 2)),
                s.offsets,
            ),
            (_, Some(t)) => (
                t.from,
                t.to.unwrap_or(CellRef::new(t.from.row + 7, t.from.col + 6)),
                t.offsets,
            ),
            _ => return,
        };
        // Offsets end with their cell.
        let [dx0, dy0, dx1, dy1] = offsets.unwrap_or_default().map(|v| v as f64 / 12_700.0);
        let across = |c: u32, d: f64| self.geom.col_x(c) + d.min(self.geom.col_width(c));
        let down = |r: u32, d: f64| self.geom.row_y(r) + d.min(self.geom.row_height(r));
        let (x0, y0) = (across(from.col, dx0), down(from.row, dy0));
        let w = (across(to.col, dx1) - x0).max(24.0);
        let h = (down(to.row, dy1) - y0).max(24.0);
        let at = p.to_screen_rect(Rect { x: x0, y: y0, w, h });
        let s = p.screen;
        if at.x > s.x + s.w || at.y > s.y + s.h || at.x + w < s.x || at.y + h < s.y {
            return;
        }
        let name = self
            .wb
            .styles
            .fonts
            .first()
            .and_then(|f| f.name.clone())
            .unwrap_or_else(|| "Calibri".into());
        let Some(face) = self.fonts.resolve(&name, false, false) else {
            return;
        };
        let bold = self.fonts.resolve(&name, true, false).unwrap_or(face);
        // The line of the frame lies on its edge.
        self.clip(Rect {
            x: at.x - LINE,
            y: at.y - LINE,
            w: w + 2.0 * LINE,
            h: h + 2.0 * LINE,
        });
        if let Some(s) = slicer {
            self.slicer(s, sheet, which.index, at, [face, bold]);
        } else if let Some(t) = timeline {
            self.timeline(t, sheet, which.index, at, [face, bold]);
        }
        self.out.push(Command::PopClip);
    }

    fn clip(&mut self, r: Rect) {
        self.out.push(Command::PushClip {
            x: f(r.x),
            y: f(r.y),
            w: f(r.w),
            h: f(r.h),
        });
    }

    /// The four lines along the edges of `r`.
    fn outline(&mut self, r: Rect, color: Rgba) {
        let (x1, y1) = (r.x + r.w, r.y + r.h);
        self.line(r.x, r.y, x1, r.y, LINE, color);
        self.line(r.x, y1, x1, y1, LINE, color);
        self.line(r.x, r.y, r.x, y1, LINE, color);
        self.line(x1, r.y, x1, y1, LINE, color);
    }

    /// `r` from colour `top` to `bottom`, along the curve of a gradient of two colours if `curved`.
    fn shaded(&mut self, r: Rect, (top, bottom): (Rgba, Rgba), curved: bool) {
        if top == bottom {
            self.fill_rect(r, top);
            return;
        }
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let stops = [(0.0, top), (1.0, bottom)].map(|(at, Rgba(r, g, b, a))| (at, [r, g, b, a]));
        let stops = if curved {
            bo_drawingml::gradient::shaded(stops.to_vec())
        } else {
            stops.to_vec()
        };
        let [x0, y0, x1, y1] = [r.x, r.y, r.x + r.w, r.y + r.h].map(f);
        self.out.push(Command::Path {
            segs: vec![
                PathSeg::M(x0, y0),
                PathSeg::L(x1, y0),
                PathSeg::L(x1, y1),
                PathSeg::L(x0, y1),
                PathSeg::Z,
            ],
            fill: Some(Paint::Linear {
                x1: x0,
                y1: y0,
                x2: x0,
                y2: y1,
                stops: stops
                    .into_iter()
                    .map(|(offset, [r, g, b, a])| GradientStop {
                        offset,
                        color: Rgba(r, g, b, a),
                    })
                    .collect(),
            }),
            stroke: None,
        });
    }

    /// `text`, shortened with dots to `room`; where three dots do not fit, fewer of them.
    fn shortened(&mut self, face: FaceId, text: &str, size: f32, room: f64) -> String {
        if self.measure(face, text, size) <= room {
            return text.to_owned();
        }
        let mut out = text.to_owned();
        while out.pop().is_some() {
            let s = format!("{out}...");
            if self.measure(face, &s, size) <= room {
                return s;
            }
        }
        for s in ["..", "."] {
            if self.measure(face, s, size) <= room {
                return s.to_owned();
            }
        }
        String::new()
    }

    /// Accent `n` (from 1) of the theme with `tint`.
    fn accent(&self, n: u32, tint: f64) -> Rgba {
        let c = theme_rgb(3 + n.clamp(1, 6), self.wb.theme.as_ref());
        let (r, g, b) = apply_tint(c, tint);
        Rgba(r, g, b, 255)
    }

    /// Whether `name` is a style of the workbook itself.
    fn own_style(&self, name: Option<&str>) -> bool {
        let own = &self.wb.styles.frame_styles;
        name.is_some_and(|n| !n.is_empty() && own.iter().any(|s| s.name == n))
    }

    fn slicer_look(&self, style: Option<&str>) -> Look {
        let name = style.unwrap_or_default();
        let (line_on, line, line_empty) = (grey(0x99), grey(0xCC), grey(0xE0));
        if self.own_style(style) {
            let c = crate::slicer::frame_colors(self.wb, style);
            let get = |s: &str, other| hex(s).unwrap_or(other);
            let border = get(&c.border, BLACK);
            let on = Button::flat(get(&c.selected, WHITE), None, get(&c.selected_text, BLACK));
            let off = Button::flat(
                c.unselected.as_deref().and_then(hex).unwrap_or(WHITE),
                None,
                c.unselected_text.as_deref().and_then(hex).unwrap_or(BLACK),
            );
            return Look {
                back: c.background.as_deref().and_then(hex).unwrap_or(WHITE),
                header: hex(&c.header).filter(|h| *h != WHITE),
                caption: get(&c.header_text, BLACK),
                border,
                rule: border,
                on,
                off,
                on_empty: on,
                off_empty: off,
            };
        }
        let n = name
            .chars()
            .last()
            .and_then(|c| c.to_digit(10))
            .unwrap_or(1);
        let accent = self.accent(n, 0.0);
        let look = |border, rule, on, off, on_empty, off_empty| Look {
            back: WHITE,
            header: None,
            caption: BLACK,
            border,
            rule,
            on,
            off,
            on_empty,
            off_empty,
        };
        let white = |line, text| Button::flat(WHITE, Some(line), text);
        if name.contains("Dark") {
            return look(
                accent,
                accent,
                Button::flat(accent, None, WHITE),
                Button::flat(grey(0xC0), None, BLACK),
                Button::flat(self.accent(n, 0.6), None, self.accent(n, -0.25)),
                Button::flat(grey(0xDF), None, grey(0x95)),
            );
        }
        if name.ends_with("Other1") {
            return look(
                grey(0x7F),
                grey(0xA6),
                Button::flat(grey(0xBF), Some(line_on), BLACK),
                white(line, BLACK),
                Button::flat(grey(0xD9), Some(line), BLACK),
                white(line_empty, grey(0x95)),
            );
        }
        if name.ends_with("Other2") {
            let shade = |top, bottom, line, text| Button {
                fill: (top, bottom),
                line: Some(line),
                text,
            };
            return look(
                Rgba(0x4F, 0x81, 0xBD, 255),
                Rgba(0x95, 0xB3, 0xD7, 255),
                shade(
                    Rgba(0xA3, 0xBB, 0xDE, 255),
                    Rgba(0xC7, 0xDC, 0xF5, 255),
                    line_on,
                    BLACK,
                ),
                shade(
                    Rgba(0xE7, 0xEA, 0xEC, 255),
                    Rgba(0xF8, 0xF8, 0xFA, 255),
                    line,
                    BLACK,
                ),
                shade(
                    Rgba(0xD2, 0xE0, 0xF5, 255),
                    Rgba(0xE8, 0xF0, 0xFA, 255),
                    line,
                    grey(0x82),
                ),
                shade(
                    Rgba(0xF1, 0xF4, 0xF6, 255),
                    grey(0xFD),
                    line_empty,
                    grey(0x82),
                ),
            );
        }
        look(
            accent,
            accent,
            Button::flat(self.accent(n, 0.6), Some(line_on), BLACK),
            white(line, BLACK),
            Button::flat(self.accent(n, 0.8), Some(line), grey(0x82)),
            white(line_empty, grey(0x82)),
        )
    }

    /// A slicer in `at`: the caption over a line, then the buttons row by row.
    fn slicer(&mut self, s: &Slicer, sheet: usize, index: usize, at: Rect, fonts: [FaceId; 2]) {
        let look = self.slicer_look(s.style.as_deref());
        let items = crate::slicer::items(self.wb, sheet, index, &self.opts.locale);
        let [face, bold] = fonts;
        let (x, y, w, h) = (at.x, at.y, at.w, at.h);
        self.fill_rect(at, look.back);
        let mut top = y + PAD;
        if !s.hide_caption {
            let head = 19.5;
            if let Some(c) = look.header {
                self.fill_rect(Rect { x, y, w, h: head }, c);
            }
            let caption = self.shortened(bold, &s.caption, TEXT, w - 2.0 * PAD - HEAD_BUTTONS);
            self.emit_text(bold, &caption, TEXT, x + PAD, y + 13.6, look.caption);
            self.line(x + PAD, y + head, x + w - PAD, y + head, LINE, look.rule);
            top = y + 24.0;
        }
        let bottom = y + h - PAD;
        let high = s
            .row_height
            .map_or(18.5, |v| v as f64 / 12_700.0)
            .clamp(5.0, 400.0);
        let columns = s.columns.clamp(1, 1000) as usize;
        let rows = items.len().div_ceil(columns);
        let left = x + PAD;
        let mut wide = w - 2.0 * PAD;
        // A scroll bar where the buttons do not fit.
        let bar = rows as f64 * (high + GAP) - GAP > bottom - top;
        if bar {
            wide -= BAR + BAR_GAP;
        }
        let cell = (wide - (columns as f64 - 1.0) * GAP) / columns as f64;
        self.clip(Rect {
            x: left,
            y: top,
            w: (w - 2.0 * PAD).max(0.0),
            h: (bottom - top).max(0.0),
        });
        for (k, item) in items.iter().enumerate() {
            let y = top + (k / columns) as f64 * (high + GAP);
            if y > bottom {
                break;
            }
            let x = left + (k % columns) as f64 * (cell + GAP);
            let b = match (item.selected, item.no_data) {
                (true, false) => look.on,
                (false, false) => look.off,
                (true, true) => look.on_empty,
                (false, true) => look.off_empty,
            };
            let r = Rect {
                x,
                y,
                w: cell,
                h: high,
            };
            self.shaded(r, b.fill, false);
            if let Some(c) = b.line {
                let half = LINE / 2.0;
                self.outline(
                    Rect {
                        x: x + half,
                        y: y + half,
                        w: cell - LINE,
                        h: high - LINE,
                    },
                    c,
                );
            }
            // A whole text may come nearer to the edge than a shortened one.
            let label = if self.measure(face, &item.label, TEXT) <= cell - 9.5 {
                item.label.clone()
            } else {
                self.shortened(face, &item.label, TEXT, cell - 10.5)
            };
            let base = y + high / 2.0 + 0.35 * f64::from(TEXT);
            self.emit_text(face, &label, TEXT, x + PAD, base, b.text);
        }
        if bar {
            let r = Rect {
                x: x + w - PAD - BAR,
                y: top,
                w: BAR,
                h: bottom - top,
            };
            self.fill_rect(r, grey(0xF0));
        }
        self.out.push(Command::PopClip);
        self.outline(at, look.border);
    }

    /// A box with an arrow of a scroll bar, `x` its left edge.
    fn arrow(&mut self, x: f64, y: f64, right: bool) {
        let r = Rect {
            x,
            y,
            w: 10.8,
            h: 11.0,
        };
        self.fill_rect(r, WHITE);
        self.outline(r, grey(0xC4));
        let (mid, cy) = (x + 5.4, y + 5.5);
        let side = if right { 1.0 } else { -1.0 };
        self.triangle(
            [
                (mid + 1.9 * side, cy),
                (mid - 1.9 * side, cy - 2.85),
                (mid - 1.9 * side, cy + 2.85),
            ],
            grey(0x78),
        );
    }

    fn triangle(&mut self, [a, b, c]: [(f64, f64); 3], color: Rgba) {
        self.out.push(Command::Path {
            segs: vec![
                PathSeg::M(f(a.0), f(a.1)),
                PathSeg::L(f(b.0), f(b.1)),
                PathSeg::L(f(c.0), f(c.1)),
                PathSeg::Z,
            ],
            fill: Some(Paint::Solid { color }),
            stroke: None,
        });
    }

    /// A timeline in `at`: caption, chosen range and level, then the strip of periods whose width
    /// follows their days, with their names above it and a scroll bar below.
    #[allow(clippy::too_many_lines)]
    fn timeline(&mut self, t: &Timeline, sheet: usize, index: usize, at: Rect, fonts: [FaceId; 2]) {
        let vi = self.opts.locale.vietnamese_names();
        let [face, bold] = fonts;
        let (x, y, w) = (at.x, at.y, at.w);
        let name = t.style.as_deref().unwrap_or_default();
        let n = name
            .chars()
            .last()
            .and_then(|c| c.to_digit(10))
            .unwrap_or(1);
        let own = self.own_style(t.style.as_deref()).then(|| {
            let c = crate::slicer::frame_colors(self.wb, t.style.as_deref());
            let back = c.background.as_deref().and_then(hex).unwrap_or(WHITE);
            let header = hex(&c.header).filter(|h| *h != WHITE);
            let get = |s: &str| hex(s).unwrap_or(BLACK);
            (
                back,
                header,
                get(&c.header_text),
                get(&c.border),
                get(&c.selected),
            )
        });
        let dark = name.contains("Dark");
        let accent = own.map_or(self.accent(n, 0.0), |o| o.4);
        let tint = |v: f64| {
            let (r, g, b) = apply_tint((accent.0, accent.1, accent.2), v);
            Rgba(r, g, b, 255)
        };
        let border = own.map_or(accent, |o| o.3);
        let caption = own.map_or(BLACK, |o| o.2);
        self.fill_rect(at, own.map_or(WHITE, |o| o.0));
        let (l, r) = (x + 6.0, x + w - 5.5);
        if !t.hide_header {
            if let Some(c) = own.and_then(|o| o.1) {
                self.fill_rect(Rect { x, y, w, h: 18.0 }, c);
            }
            let text = self.shortened(bold, &t.caption, TEXT, r - l);
            self.emit_text(bold, &text, TEXT, l, y + 12.8, caption);
            self.line(l, y + 18.1, r, y + 18.1, LINE, border);
        }
        let soft = grey(0x80);
        let level = t.level.min(3);
        if !t.hide_time_level {
            let word = match (level, vi) {
                (0, false) => "YEARS",
                (1, false) => "QUARTERS",
                (3, false) => "DAYS",
                (_, false) => "MONTHS",
                (0, true) => "NĂM",
                (1, true) => "QUÝ",
                (3, true) => "NGÀY",
                (_, true) => "THÁNG",
            };
            let wide = self.measure(face, word, 9.0);
            self.emit_text(face, word, 9.0, x + w - 18.0 - wide, y + 31.2, soft);
            let (cx, cy) = (x + w - 11.5, y + 27.0);
            self.triangle([(cx, cy + 2.9), (cx - 2.8, cy), (cx + 2.8, cy)], grey(0xB1));
        }
        let chosen = crate::timeline::chosen(self.wb, t);
        let day = |n: f64| crate::timeline::ymd(self.wb, n);
        if !t.hide_selection_label {
            let label = match chosen {
                Some((a, b)) => match (day(a), day(b), day(b + 1.0)) {
                    (Some(p), Some(q), Some(next)) => range_label(p, q, next, level, vi),
                    _ => String::new(),
                },
                None if vi => "Tất cả thời kỳ".to_owned(),
                None => "All Periods".to_owned(),
            };
            self.emit_text(face, &label, 10.0, l, y + 31.2, tint(-0.25));
        }
        let Some((first, end)) = crate::timeline::bounds(self.wb, sheet, index) else {
            self.outline(at, border);
            return;
        };
        // The strip lies between the arrows where there is no scroll bar.
        let (sl, sr) = if t.hide_scrollbar {
            (x + 20.6, x + w - 20.6)
        } else {
            (x + 6.0, x + w - 5.0)
        };
        let per_day = DAY[level as usize];
        let from = crate::timeline::scroll_day(self.wb, t)
            .unwrap_or(first)
            .clamp(first, end);
        let place = |d: f64| sl + (d - from) * per_day;
        let (top, high) = (y + 68.7, 12.0);
        self.clip(Rect {
            x: sl,
            y: y + 36.0,
            w: (sr - sl).max(0.0),
            h: 45.0,
        });
        if let Some((a, b)) = chosen {
            let r = Rect {
                x: place(a),
                y: top,
                w: place(b + 1.0) - place(a),
                h: high,
            };
            self.fill_rect(r, tint(0.4));
        }
        let plain = if dark { grey(0xBF) } else { grey(0xD9) };
        let shade = if dark {
            (accent, tint(-0.5))
        } else {
            (tint(0.6), accent)
        };
        let mut group: Option<(i64, u32)> = None;
        // The period of the first day shown, then on to the end of the strip.
        let mut at_day = first;
        for _ in 0..20_000 {
            let Some((py, pm, pd)) = day(at_day) else {
                break;
            };
            let after = match level {
                0 => crate::timeline::day_of(self.wb, py + 1, 1),
                1 | 2 => {
                    let (ny, nm) = months_on(py, pm, if level == 1 { 3 } else { 1 });
                    crate::timeline::day_of(self.wb, ny, nm)
                }
                _ => Some(at_day + 1.0),
            };
            let Some(after) = after.filter(|a| *a > at_day) else {
                break;
            };
            let (x0, x1) = (place(at_day), place(after));
            if x0 > sr || at_day >= end {
                break;
            }
            if x1 > sl {
                let cell = |a: f64, b: f64| Rect {
                    x: a,
                    y: top,
                    w: b - a - 1.9,
                    h: high,
                };
                // Days before, in and after the chosen range.
                let (a, b) = chosen.map_or((after, after), |(a, b)| {
                    (a.clamp(at_day, after), (b + 1.0).clamp(at_day, after))
                });
                if b > a {
                    if a > at_day {
                        let r = cell(x0, place(a) + 1.9);
                        self.fill_rect(r, plain);
                    }
                    self.shaded(cell(place(a), place(b)), shade, true);
                    if b < after {
                        self.fill_rect(cell(place(b), x1), plain);
                    }
                } else {
                    self.fill_rect(cell(x0, x1), plain);
                }
                let text = match level {
                    0 => py.to_string(),
                    1 => quarter(pm),
                    2 => month(pm, vi).to_uppercase(),
                    _ => pd.to_string(),
                };
                self.emit_text(face, &text, 9.0, x0 + 0.8, y + 63.7, soft);
                // The year (days: month and year) over the first period wholly shown.
                let over = if level == 3 { (py, pm) } else { (py, 0) };
                if level > 0 && x0 >= sl && group != Some(over) {
                    group = Some(over);
                    let text = if level == 3 {
                        format!("{} {py}", month(pm, vi).to_uppercase())
                    } else {
                        py.to_string()
                    };
                    self.emit_text(face, &text, 9.0, x0 + 0.8, y + 48.3, soft);
                }
            }
            at_day = after;
        }
        self.out.push(Command::PopClip);
        if t.hide_scrollbar {
            self.arrow(x + 6.2, top + 0.5, false);
            self.arrow(x + w - 16.0, top + 0.5, true);
        } else {
            let y = y + 86.6;
            self.arrow(x + 6.2, y, false);
            self.arrow(x + w - 16.0, y, true);
            let (tl, tr) = (x + 18.1, x + w - 16.5);
            let per = (tr - tl) / (end - first).max(1.0);
            if let Some((a, b)) = chosen {
                let r = Rect {
                    x: tl + (a - first) * per,
                    y: y + 2.6,
                    w: (b + 1.0 - a) * per,
                    h: 4.8,
                };
                self.fill_rect(r, tint(0.8));
            }
            let seen = (sr - sl) / per_day;
            if seen < end - first {
                let r = Rect {
                    x: tl + (from - first) * per,
                    y,
                    w: (seen * per).max(10.8),
                    h: 11.0,
                };
                self.fill_rect(r, WHITE);
                self.outline(r, grey(0xC4));
            }
        }
        self.outline(at, border);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The label of a measured timeline and its other forms.
    #[test]
    fn a_range_is_named_by_the_units_it_fills() {
        let name = |a, b, next, level| range_label(a, b, next, level, false);
        let (mar, may, june) = ((2024, 3, 1), (2024, 5, 31), (2024, 6, 1));
        assert_eq!(name(mar, may, june, 2), "Mar - May 2024");
        assert_eq!(name(mar, may, june, 0), "Mar - May 2024");
        assert_eq!(name(mar, (2024, 3, 31), (2024, 4, 1), 2), "Mar 2024");
        let (jan, dec) = ((2023, 1, 1), (2024, 12, 31));
        assert_eq!(name(jan, dec, (2025, 1, 1), 0), "2023 - 2024");
        assert_eq!(name(jan, dec, (2025, 1, 1), 1), "Q1 2023 - Q4 2024");
        let days = name((2024, 4, 5), (2024, 4, 9), (2024, 4, 10), 3);
        assert_eq!(days, "Apr 5 - Apr 9 2024");
        assert_eq!(months_on(2024, 10, 3), (2025, 1));
    }

    use crate::geometry::{SheetGeometry, SheetMetrics};
    use crate::render::{render_viewport, RenderOptions};
    use crate::viewport::Viewport;
    use bo_model::sheet::{
        Cell, CellRange, CellValue, SlicerSource, Table, TableColumn, Workbook, Worksheet,
    };

    /// Region and channel of four rows, both columns with a slicer: North only, Phone left out.
    fn sliced(style: &str) -> Vec<Command> {
        sliced_in(style, None)
    }

    /// The same with frames `width` points wide and the name of the column as caption.
    fn sliced_in(style: &str, width: Option<f64>) -> Vec<Command> {
        let mut ws = Worksheet::new("S");
        for (r, row) in [
            ["Region", "Channel"],
            ["North", "Online"],
            ["South", "Shop"],
            ["West", "Phone"],
            ["North", "Phone"],
        ]
        .into_iter()
        .enumerate()
        {
            for (c, text) in row.into_iter().enumerate() {
                let cell = Cell::new(CellValue::Text(text.into()));
                ws.set_cell(r as u32, c as u32, cell);
            }
        }
        let column = |id, name: &str| TableColumn {
            id,
            name: name.into(),
            ..TableColumn::default()
        };
        ws.tables.push(Table {
            id: 1,
            range: CellRange::parse("A1:B5").unwrap(),
            columns: vec![column(1, "Region"), column(2, "Channel")],
            ..Table::default()
        });
        for (column, keep, at) in [(1, vec!["North"], 3), (2, vec!["Online", "Shop"], 6)] {
            ws.slicers.push(Slicer {
                caption: match width {
                    Some(_) => ["Region", "Channel"][column as usize - 1].into(),
                    None => format!("Caption {column}"),
                },
                source: SlicerSource::Table {
                    table_id: 1,
                    column,
                    shown: Some(keep.into_iter().map(String::from).collect()),
                },
                style: Some(style.into()),
                from: CellRef::new(0, at),
                to: Some(CellRef::new(10, at + if width.is_some() { 1 } else { 2 })),
                // A column is 48 pt wide.
                offsets: width.map(|w| [0, 0, ((w - 48.0) * 12_700.0) as i64, 0]),
                ..Slicer::default()
            });
        }
        let mut wb = Workbook::new();
        wb.sheets = vec![ws];
        let geom = SheetGeometry::with_metrics(&wb.sheets[0], SheetMetrics::default());
        let opts = RenderOptions {
            frames: true,
            headers: Some(false),
            gridlines: Some(false),
            ..RenderOptions::default()
        };
        let mut fonts = bo_text::FontManager::new();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
        fonts.add_fonts_from_dir(&dir);
        render_viewport(
            &wb,
            0,
            &geom,
            &Viewport::new(800.0, 300.0),
            &opts,
            &mut fonts,
        )
        .commands
    }

    // Slicers from 50 to 168 pt wide in steps of two: the caption leaves 36 pt for the buttons of
    // the header, the texts of the items may come nearer to the edge.
    #[test]
    fn names_are_shortened_as_measured() {
        let texts = |w: f64| -> Vec<String> {
            sliced_in("SlicerStyleLight1", Some(w))
                .into_iter()
                .filter_map(|c| match c {
                    Command::Glyphs { text, .. } => Some(text),
                    _ => None,
                })
                .collect()
        };
        for (w, caption) in [
            (54.0, "."),
            (66.0, "R..."),
            (78.0, "Reg..."),
            (82.0, "Region"),
        ] {
            let all = texts(w);
            assert!(all.iter().any(|t| t == caption), "{w}: {all:?}");
            assert!(all.iter().any(|t| t == "Online"), "{w}: {all:?}");
        }
    }

    // Exports of SlicerStyleLight1 and Dark1: fill and text of every state, a button 18.5 pt high
    // each 20.75 pt, 24 pt under the top of the frame.
    #[test]
    fn slicers_have_the_measured_buttons() {
        let look = |cmds: &[Command], text: &str| {
            let at = cmds
                .iter()
                .rposition(|c| matches!(c, Command::Glyphs { text: t, .. } if t == text))
                .unwrap();
            let Command::Glyphs { color, .. } = &cmds[at] else {
                unreachable!()
            };
            let (fill, y, h) = cmds[..at]
                .iter()
                .rev()
                .find_map(|c| match c {
                    Command::FillRect { color, y, h, .. } => Some((*color, *y, *h)),
                    _ => None,
                })
                .unwrap();
            ([fill.0, fill.1, fill.2], [color.0, color.1, color.2], y, h)
        };
        let light = sliced("SlicerStyleLight1");
        let dark = sliced("SlicerStyleDark1");
        for (cmds, text, fill, ink) in [
            (&light, "Phone", [255; 3], [0; 3]),
            (&light, "West", [255; 3], [0x82; 3]),
            (&dark, "Phone", [0xC0; 3], [0; 3]),
            (&dark, "West", [0xDF; 3], [0x95; 3]),
        ] {
            let got = look(cmds, text);
            assert_eq!((got.0, got.1), (fill, ink), "{text}");
        }
        // Accent 1 of the theme, lighter by 0.6 and 0.8.
        let accent = theme_rgb(4, None);
        for (text, tint) in [("Online", 0.6), ("Shop", 0.8)] {
            let (r, g, b) = apply_tint(accent, tint);
            assert_eq!(look(&light, text).0, [r, g, b], "{text}");
        }
        let (r, g, b) = accent;
        assert_eq!(look(&dark, "Online").0, [r, g, b]);
        // Phone has rows with North, Shop has none and comes last.
        let (first, second, third) = (
            look(&light, "Online"),
            look(&light, "Phone"),
            look(&light, "Shop"),
        );
        assert!((first.2 - 24.0).abs() < 0.01 && (first.3 - 18.5).abs() < 0.01);
        assert!((second.2 - first.2 - 20.75).abs() < 0.01);
        assert!((third.2 - second.2 - 20.75).abs() < 0.01);
    }
}
