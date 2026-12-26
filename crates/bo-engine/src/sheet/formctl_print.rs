//! Form controls on paper and in PDF (SHEET-FORMCTL-001): drawn as they look on screen, with
//! the state of their linked cells. A control whose `controlPr/@print` (ECMA-376 Part 1,
//! §18.3.1.20) is off is not printed.

use super::notes_cmd::anchor_box;
use super::SheetEngine;
use crate::Result;
use bo_model::sheet::{
    CellRange, CellRef, CheckState, FormControl, FormControlKind as K, SelType, Worksheet,
};
use bo_render::{metafile, Command, Paint, PathSeg, Rgba, Stroke};
use bo_sheet::formctl::{self as fc, ControlState};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::headerfooter::{self as hf, HfAlign, HfBase, HfColor, HfFormat};

/// Caption size (points): the 11 px of the screen.
const SIZE: f64 = 8.25;
/// Side of the mark of a check box or option button.
const MARK: f64 = 9.75;
/// Length of an arrow of a scroll bar.
const ARROW: f64 = 12.0;
const TEXT: Rgba = Rgba(0x1F, 0x29, 0x33, 255);
const MUTED: Rgba = Rgba(0x52, 0x60, 0x6D, 255);
const BORDER: Rgba = Rgba(0xC9, 0xD1, 0xDC, 255);
const ACCENT: Rgba = Rgba(0x0B, 0x7A, 0x6B, 255);
const THUMB: Rgba = Rgba(0x79, 0xB5, 0xAD, 255);
const PALE: Rgba = Rgba(0xF3, 0xF6, 0xF8, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);

#[allow(clippy::cast_possible_truncation)]
fn f(v: f64) -> f32 {
    v as f32
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

/// The cells under the controls that print.
pub(super) fn printed_cells<'a>(
    ws: &'a Worksheet,
    geom: &'a SheetGeometry,
) -> impl Iterator<Item = CellRange> + 'a {
    ws.form_controls.iter().filter(|c| c.print).map(|c| {
        let b = anchor_box(&c.anchor, geom);
        let end = |from: f64, size: f64| (from + size - 0.01).max(from);
        CellRange::new(
            CellRef::new(geom.rows.index_at(b.y), geom.cols.index_at(b.x)),
            CellRef::new(
                geom.rows.index_at(end(b.y, b.h)),
                geom.cols.index_at(end(b.x, b.w)),
            ),
        )
    })
}

fn path(segs: Vec<PathSeg>, fill: Option<Rgba>, stroke: Option<(Rgba, f64)>) -> Command {
    Command::Path {
        segs,
        fill: fill.map(|color| Paint::Solid { color }),
        stroke: stroke.map(|(color, width)| Stroke {
            width: f(width),
            color,
            dash: Vec::new(),
            cap: "butt".into(),
            join: "miter".into(),
        }),
    }
}

/// A box with corners of radius `r` (an ellipse when `r` is half its sides).
fn rounded(b: Rect, r: f64) -> Vec<PathSeg> {
    let r = r.min(b.w / 2.0).min(b.h / 2.0).max(0.0);
    // Control points of a quarter circle.
    let k = r * 0.447_715;
    let (x0, y0, x1, y1) = (b.x, b.y, b.x + b.w, b.y + b.h);
    let c = |a: (f64, f64), b: (f64, f64), p: (f64, f64)| {
        PathSeg::C(f(a.0), f(a.1), f(b.0), f(b.1), f(p.0), f(p.1))
    };
    vec![
        PathSeg::M(f(x0 + r), f(y0)),
        PathSeg::L(f(x1 - r), f(y0)),
        c((x1 - k, y0), (x1, y0 + k), (x1, y0 + r)),
        PathSeg::L(f(x1), f(y1 - r)),
        c((x1, y1 - k), (x1 - k, y1), (x1 - r, y1)),
        PathSeg::L(f(x0 + r), f(y1)),
        c((x0 + k, y1), (x0, y1 - k), (x0, y1 - r)),
        PathSeg::L(f(x0), f(y0 + r)),
        c((x0, y0 + k), (x0 + k, y0), (x0 + r, y0)),
        PathSeg::Z,
    ]
}

/// A bordered box: the line lies inside `b`.
fn frame(out: &mut Vec<Command>, b: Rect, r: f64, fill: Option<Rgba>, line: Rgba, width: f64) {
    let d = width / 2.0;
    let inner = rect(
        b.x + d,
        b.y + d,
        (b.w - width).max(0.0),
        (b.h - width).max(0.0),
    );
    out.push(path(rounded(inner, r), fill, Some((line, width))));
}

#[derive(Clone, Copy)]
enum Point {
    Up,
    Down,
    Left,
    Right,
}

/// A small triangle in the middle of `b`.
fn arrow(out: &mut Vec<Command>, b: Rect, to: Point) {
    let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    let s = 2.6f64.min(b.w / 3.0).min(b.h / 3.0);
    let pts = match to {
        Point::Up => [(-s, s * 0.6), (s, s * 0.6), (0.0, -s * 0.6)],
        Point::Down => [(-s, -s * 0.6), (s, -s * 0.6), (0.0, s * 0.6)],
        Point::Left => [(s * 0.6, -s), (s * 0.6, s), (-s * 0.6, 0.0)],
        Point::Right => [(-s * 0.6, -s), (-s * 0.6, s), (s * 0.6, 0.0)],
    };
    let at = |i: usize| (f(cx + pts[i].0), f(cy + pts[i].1));
    let (a, b1, c) = (at(0), at(1), at(2));
    let segs = vec![
        PathSeg::M(a.0, a.1),
        PathSeg::L(b1.0, b1.1),
        PathSeg::L(c.0, c.1),
        PathSeg::Z,
    ];
    out.push(path(segs, Some(MUTED), None));
}

/// The mark of a check box / option button, its left top corner at `x`, `y`.
fn mark(out: &mut Vec<Command>, x: f64, y: f64, radio: bool, state: CheckState) {
    let b = rect(x, y, MARK, MARK);
    let on = state != CheckState::Unchecked;
    if radio {
        frame(out, b, MARK, Some(WHITE), MUTED, 1.1);
        if on {
            let d = rect(x + 2.9, y + 2.9, MARK - 5.8, MARK - 5.8);
            out.push(path(rounded(d, MARK), Some(ACCENT), None));
        }
        return;
    }
    let (fill, line) = if on { (ACCENT, ACCENT) } else { (WHITE, MUTED) };
    frame(out, b, 2.0, Some(fill), line, 1.1);
    let segs = match state {
        CheckState::Unchecked => return,
        CheckState::Checked => vec![
            PathSeg::M(f(x + 2.3), f(y + 5.0)),
            PathSeg::L(f(x + 4.2), f(y + 7.0)),
            PathSeg::L(f(x + 7.6), f(y + 2.8)),
        ],
        CheckState::Mixed => vec![
            PathSeg::M(f(x + 2.3), f(y + MARK / 2.0)),
            PathSeg::L(f(x + MARK - 2.3), f(y + MARK / 2.0)),
        ],
    };
    out.push(path(segs, None, Some((WHITE, 1.4))));
}

/// How far along its track the thumb of a scroll bar is (0–1).
fn position(c: &FormControl, val: i32) -> f64 {
    let (lo, hi) = (c.min.min(c.max), c.max.max(c.min));
    let span = f64::from(hi) - f64::from(lo);
    if span <= 0.0 {
        0.0
    } else {
        ((f64::from(val) - f64::from(lo)) / span).clamp(0.0, 1.0)
    }
}

impl SheetEngine {
    /// The controls that print, drawn in the part `(x, y, w, h)` of the printed sheet, from
    /// its top-left corner.
    pub(super) fn controls_drawn(
        &mut self,
        sheet: usize,
        (sx, sy, w, h): (f64, f64, f64, f64),
    ) -> Result<Vec<Command>> {
        if !self.sheet(sheet)?.form_controls.iter().any(|c| c.print) {
            return Ok(Vec::new());
        }
        let geom = self.print_geometry(sheet)?;
        let locale = self.locale;
        let mut shown: Vec<(FormControl, Rect, ControlState, Vec<String>)> = Vec::new();
        {
            let wb = self.wb()?;
            for (i, c) in self.sheet(sheet)?.form_controls.iter().enumerate() {
                if !c.print {
                    continue;
                }
                let mut b = anchor_box(&c.anchor, &geom);
                (b.x, b.y) = (b.x - sx, b.y - sy);
                if b.x > w || b.x + b.w < 0.0 || b.y > h || b.y + b.h < 0.0 {
                    continue;
                }
                let state = fc::state(wb, sheet, i).unwrap_or(ControlState {
                    checked: c.checked,
                    sel: c.sel,
                    val: c.val,
                });
                let items = match c.kind {
                    K::ComboBox | K::ListBox => fc::items(wb, sheet, c, &locale),
                    _ => Vec::new(),
                };
                shown.push((c.clone(), b, state, items));
            }
        }
        let mut out = Vec::new();
        for (c, b, state, items) in &shown {
            out.push(Command::PushClip {
                x: f(b.x),
                y: f(b.y),
                w: f(b.w),
                h: f(b.h),
            });
            self.draw_control(&mut out, c, *b, state, items);
            out.push(Command::PopClip);
        }
        Ok(out)
    }

    /// One line of text in the middle of the height of `b`.
    fn control_text(
        &mut self,
        out: &mut Vec<Command>,
        b: Rect,
        text: &str,
        align: HfAlign,
        (color, bold): (Rgba, bool),
    ) {
        let line = text.replace(['\r', '\n'], " ");
        let run = HfFormat {
            bold,
            color: Some(HfColor::Rgb(color.0, color.1, color.2)),
            ..HfFormat::default()
        };
        let x = match align {
            HfAlign::Left => b.x,
            HfAlign::Center => b.x + b.w / 2.0,
            HfAlign::Right => b.x + b.w,
        };
        let (font, _) = self.base_font();
        let base = HfBase {
            font: &font,
            size: SIZE,
            theme: None,
            scale: 1.0,
        };
        let top = b.y + (b.h - SIZE * 1.2) / 2.0;
        out.extend(hf::draw(
            &mut self.fonts,
            &[(run, line)],
            &base,
            align,
            x,
            top,
        ));
    }

    fn draw_control(
        &mut self,
        out: &mut Vec<Command>,
        c: &FormControl,
        b: Rect,
        state: &ControlState,
        items: &[String],
    ) {
        match c.kind {
            K::Button => {
                frame(out, b, 4.5, Some(PALE), ACCENT, 0.75);
                self.control_text(out, b, &c.text, HfAlign::Center, (ACCENT, true));
            }
            K::CheckBox | K::OptionButton => {
                let top = b.y + (b.h - MARK) / 2.0;
                mark(out, b.x, top, c.kind == K::OptionButton, state.checked);
                let x = b.x + MARK + 4.5;
                let text = rect(x, b.y, (b.x + b.w - x).max(0.0), b.h);
                self.control_text(out, text, &c.text, HfAlign::Left, (TEXT, false));
            }
            K::ComboBox => {
                frame(out, b, 3.0, Some(WHITE), BORDER, 0.75);
                let side = 12.0f64.min(b.w / 2.0);
                let text = rect(b.x + 4.0, b.y, (b.w - 4.0 - side).max(0.0), b.h);
                let chosen = (state.sel as usize)
                    .checked_sub(1)
                    .and_then(|i| items.get(i));
                if let Some(item) = chosen {
                    out.push(Command::PushClip {
                        x: f(text.x),
                        y: f(text.y),
                        w: f(text.w),
                        h: f(text.h),
                    });
                    self.control_text(out, text, item, HfAlign::Left, (TEXT, false));
                    out.push(Command::PopClip);
                }
                arrow(out, rect(b.x + b.w - side, b.y, side, b.h), Point::Down);
            }
            K::ListBox => self.draw_list(out, c, b, state, items),
            K::ScrollBar | K::Spinner => draw_bar(out, c, b, state.val),
            K::GroupBox => {
                // The frame runs through the middle of its caption, open behind it.
                let half = SIZE * 0.6;
                let body = rect(b.x, b.y + half, b.w, (b.h - half).max(0.0));
                let from = out.len();
                self.control_text(
                    out,
                    rect(b.x + 6.75, b.y, b.w, half * 2.0),
                    &c.text,
                    HfAlign::Left,
                    (TEXT, false),
                );
                let words = out.split_off(from);
                let end = words.iter().filter_map(right_edge).fold(0.0, f64::max);
                let gap = (end > 0.0).then_some((b.x + 4.5, (end + 2.25).min(b.x + b.w - 3.0)));
                group_frame(out, body, gap);
                out.extend(words);
            }
            K::Label => {
                let (font, _) = self.base_font();
                let base = HfBase {
                    font: &font,
                    size: SIZE,
                    theme: None,
                    scale: 1.0,
                };
                let run = HfFormat {
                    color: Some(HfColor::Rgb(TEXT.0, TEXT.1, TEXT.2)),
                    ..HfFormat::default()
                };
                let runs = hf::wrapped(
                    &mut self.fonts,
                    &[(run, c.text.clone())],
                    &base,
                    b.w.max(1.0),
                );
                out.extend(hf::draw(
                    &mut self.fonts,
                    &runs,
                    &base,
                    HfAlign::Left,
                    b.x,
                    b.y,
                ));
            }
            K::ActiveX => self.draw_picture(out, c, b),
        }
    }

    fn draw_list(
        &mut self,
        out: &mut Vec<Command>,
        c: &FormControl,
        b: Rect,
        state: &ControlState,
        items: &[String],
    ) {
        frame(out, b, 3.0, Some(WHITE), BORDER, 0.75);
        let step = SIZE * 1.2 + 1.5;
        let mut y = b.y + 0.75;
        for (n, item) in (1u32..).zip(items) {
            if y >= b.y + b.h {
                break;
            }
            let on = if c.sel_type == SelType::Single {
                state.sel == n
            } else {
                c.multi_sel.contains(&n)
            };
            if on {
                out.push(Command::FillRect {
                    x: f(b.x + 0.75),
                    y: f(y),
                    w: f((b.w - 1.5).max(0.0)),
                    h: f(step.min(b.y + b.h - 0.75 - y).max(0.0)),
                    color: ACCENT,
                });
            }
            let color = if on { WHITE } else { TEXT };
            let line = rect(b.x + 4.5, y, b.w, step);
            self.control_text(out, line, item, HfAlign::Left, (color, false));
            y += step;
        }
    }

    /// The picture an ActiveX control keeps in the file (metafiles as vectors), else its name.
    fn draw_picture(&mut self, out: &mut Vec<Command>, c: &FormControl, b: Rect) {
        let bytes = (c.image_part.as_ref()).and_then(|n| {
            let parts = &self.wb.as_deref()?.opaque.parts;
            parts.iter().find(|p| &p.name == n).map(|p| p.data.clone())
        });
        let (Some(part), Some(bytes)) = (&c.image_part, bytes) else {
            frame(out, b, 0.0, Some(PALE), BORDER, 0.75);
            self.control_text(out, b, &c.name, HfAlign::Center, (MUTED, false));
            return;
        };
        let meta = metafile::is_emf(&bytes) || metafile::is_wmf(&bytes);
        if meta {
            let (w, h) = (f(b.w.clamp(1.0, 2000.0)), f(b.h.clamp(1.0, 2000.0)));
            let list = metafile::emf_to_display_list(&bytes, w, h, &mut self.fonts)
                .or_else(|| metafile::wmf_to_display_list(&bytes, w, h, &mut self.fonts));
            if let Some(l) = list {
                out.push(Command::PushTransform {
                    m: [1.0, 0.0, 0.0, 1.0, f(b.x), f(b.y)],
                });
                // Bitmaps inside a metafile have no part of their own to be drawn from.
                let own = |c: &Command| !matches!(c, Command::Image { .. });
                out.extend(l.page.commands.into_iter().filter(own));
                out.push(Command::PopTransform);
            }
            return;
        }
        out.push(Command::Image {
            x: f(b.x),
            y: f(b.y),
            w: f(b.w),
            h: f(b.h),
            image: part.clone(),
            crop: None,
            rotation: 0.0,
        });
    }
}

/// Right end of a run of text, near enough to leave room for it.
fn right_edge(c: &Command) -> Option<f64> {
    let Command::Glyphs {
        x, size, glyphs, ..
    } = c
    else {
        return None;
    };
    let last = glyphs.last().map_or(0.0, |g| g.1);
    Some(f64::from(*x + last + size * 0.6))
}

/// The line of a group box, broken between the two places of `gap` at its top.
fn group_frame(out: &mut Vec<Command>, b: Rect, gap: Option<(f64, f64)>) {
    let Some((from, to)) = gap.filter(|g| g.1 > g.0) else {
        return frame(out, b, 3.0, None, MUTED, 0.75);
    };
    let (d, r) = (0.375, 3.0);
    let (x0, y0, x1, y1) = (b.x + d, b.y + d, b.x + b.w - d, b.y + b.h - d);
    let q = |cx: f64, cy: f64, x: f64, y: f64| PathSeg::Q(f(cx), f(cy), f(x), f(y));
    let segs = vec![
        PathSeg::M(f(to.min(x1)), f(y0)),
        PathSeg::L(f((x1 - r).max(to.min(x1))), f(y0)),
        q(x1, y0, x1, y0 + r),
        PathSeg::L(f(x1), f(y1 - r)),
        q(x1, y1, x1 - r, y1),
        PathSeg::L(f(x0 + r), f(y1)),
        q(x0, y1, x0, y1 - r),
        PathSeg::L(f(x0), f(y0 + r)),
        q(x0, y0, x0 + r, y0),
        PathSeg::L(f(from), f(y0)),
    ];
    out.push(path(segs, None, Some((MUTED, 0.75))));
}

/// A scroll bar or spin button: across when it says so or is wider than high.
fn draw_bar(out: &mut Vec<Command>, c: &FormControl, b: Rect, val: i32) {
    let across = c.horiz || b.w > b.h;
    frame(out, b, 3.0, Some(PALE), BORDER, 0.75);
    let length = if across { b.w } else { b.h };
    let end = if c.kind == K::Spinner {
        length / 2.0
    } else {
        ARROW.min(length / 2.0)
    };
    // A part of the bar: from `at`, `len` long.
    let part = |at: f64, len: f64, inset: f64| {
        if across {
            rect(b.x + at, b.y + inset, len, (b.h - 2.0 * inset).max(0.0))
        } else {
            rect(b.x + inset, b.y + at, (b.w - 2.0 * inset).max(0.0), len)
        }
    };
    let (first, last) = if across {
        (Point::Left, Point::Right)
    } else {
        (Point::Up, Point::Down)
    };
    arrow(out, part(0.0, end, 0.0), first);
    arrow(out, part(length - end, end, 0.0), last);
    let track = length - 2.0 * end;
    if c.kind == K::ScrollBar && track > 0.0 {
        let thumb = part(end + position(c, val) * track * 0.8, track * 0.2, 1.5);
        out.push(path(rounded(thumb, 2.25), Some(THUMB), None));
    }
}
