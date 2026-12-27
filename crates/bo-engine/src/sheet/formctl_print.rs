//! Form controls on paper and in PDF (SHEET-FORMCTL-001): flat, square, black on grey, with
//! the state of their linked cells; the caption in the font and at the place the file says
//! (sizes measured black-box, own drawing). A control whose `controlPr/@print` (ECMA-376 Part 1,
//! §18.3.1.20) is off is not printed.

use super::notes_cmd::anchor_box;
use super::SheetEngine;
use crate::Result;
use bo_model::sheet::{
    CellRange, CellRef, CheckState, FormControl, FormControlKind as K, SelType, TextPlace,
    Worksheet,
};
use bo_render::{metafile, Command, Paint, PathSeg, Rgba, Stroke};
use bo_sheet::formctl::{self as fc, ControlState};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::headerfooter::{self as hf, HfAlign, HfBase, HfColor, HfFormat};

/// Size of the items of a list (points).
const SIZE: f64 = 8.0;
/// Size of a caption without its own (points).
const CAPTION: f64 = 11.0;
/// Side of the mark of a check box or option button, and its place from the left.
const MARK: f64 = 7.5;
const MARK_LEFT: f64 = 2.9;
/// Start of the caption beside a mark.
const BESIDE_MARK: f64 = 13.4;
/// Room between a caption or an item and the edge.
const INSET: f64 = 2.25;
/// Height of an item of a list and width of its scroll bar.
const ROW: f64 = 10.1;
const LIST_BAR: f64 = 15.0;
const INK: Rgba = Rgba(0, 0, 0, 255);
const EDGE: Rgba = Rgba(0x80, 0x80, 0x80, 255);
const LINE: Rgba = Rgba(0xBF, 0xBF, 0xBF, 255);
const FACE: Rgba = Rgba(0xF0, 0xF0, 0xF0, 255);
const TRACK: Rgba = Rgba(0xCB, 0xCB, 0xCB, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
/// Width of a thin line.
const THIN: f64 = 0.35;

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

/// A triangle in the middle of `b`, up or down (or left / right when `across`).
fn arrow(out: &mut Vec<Command>, b: Rect, across: bool, first: bool) {
    let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
    let half = 4.4f64.min(b.w / 4.0).min(b.h / 2.5);
    let deep = if first { -half * 0.57 } else { half * 0.57 };
    let pts = [(-half, -deep), (half, -deep), (0.0, deep)].map(|(x, y)| {
        if across {
            (cx + y, cy + x)
        } else {
            (cx + x, cy + y)
        }
    });
    let segs = vec![
        PathSeg::M(f(pts[0].0), f(pts[0].1)),
        PathSeg::L(f(pts[1].0), f(pts[1].1)),
        PathSeg::L(f(pts[2].0), f(pts[2].1)),
        PathSeg::Z,
    ];
    out.push(path(segs, Some(INK), None));
}

/// The mark of a check box / option button, its left top corner at `x`, `y`.
fn mark(out: &mut Vec<Command>, x: f64, y: f64, radio: bool, state: CheckState) {
    let b = rect(x, y, MARK, MARK);
    if radio {
        frame(out, b, MARK, Some(WHITE), INK, 0.6);
        if state != CheckState::Unchecked {
            let d = rect(x + 1.7, y + 1.7, MARK - 3.4, MARK - 3.4);
            out.push(path(rounded(d, MARK), Some(INK), None));
        }
        return;
    }
    let fill = if state == CheckState::Mixed {
        EDGE
    } else {
        WHITE
    };
    frame(out, b, 0.0, Some(fill), INK, 0.6);
    if state == CheckState::Checked {
        let segs = vec![
            PathSeg::M(f(x + 2.0), f(y + 4.0)),
            PathSeg::L(f(x + 3.2), f(y + 5.4)),
            PathSeg::L(f(x + 5.6), f(y + 2.0)),
        ];
        out.push(path(segs, None, Some((INK, 0.6))));
    }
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

    /// One line of text in `b`, `INSET` from its top or bottom; returns its right end.
    fn control_text(
        &mut self,
        out: &mut Vec<Command>,
        b: Rect,
        text: &str,
        (font, size): (Option<&str>, f64),
        (across, down): (TextPlace, TextPlace),
    ) -> f64 {
        let line = text.replace(['\r', '\n'], " ");
        let run = HfFormat {
            color: Some(HfColor::Rgb(INK.0, INK.1, INK.2)),
            ..HfFormat::default()
        };
        let (align, x) = match across {
            TextPlace::Start => (HfAlign::Left, b.x),
            TextPlace::Middle => (HfAlign::Center, b.x + b.w / 2.0),
            TextPlace::End => (HfAlign::Right, b.x + b.w),
        };
        let own = self.base_font().0;
        let base = HfBase {
            font: font.unwrap_or(&own),
            size,
            theme: None,
            scale: 1.0,
        };
        let height = size * 1.2;
        let top = match down {
            TextPlace::Start => b.y + INSET,
            TextPlace::Middle => b.y + (b.h - height) / 2.0,
            TextPlace::End => b.y + b.h - height - INSET,
        };
        let from = out.len();
        out.extend(hf::draw(
            &mut self.fonts,
            &[(run, line)],
            &base,
            align,
            x,
            top,
        ));
        out[from..]
            .iter()
            .filter_map(right_edge)
            .fold(b.x, f64::max)
    }

    fn draw_control(
        &mut self,
        out: &mut Vec<Command>,
        c: &FormControl,
        b: Rect,
        state: &ControlState,
        items: &[String],
    ) {
        let size = c.text_size.map_or(CAPTION, |v| f64::from(v) / 20.0);
        let font = (c.text_font.as_deref(), size);
        let place = (c.text_h, c.text_v);
        match c.kind {
            K::Button => {
                frame(out, b, 4.0, Some(WHITE), LINE, 0.5);
                let text = rect(b.x + INSET, b.y, (b.w - 2.0 * INSET).max(0.0), b.h);
                self.control_text(out, text, &c.text, font, place);
            }
            K::CheckBox | K::OptionButton => {
                // The mark is beside the caption.
                let top = match c.text_v {
                    TextPlace::Start => b.y + INSET,
                    TextPlace::Middle => b.y + (b.h - MARK) / 2.0,
                    TextPlace::End => b.y + b.h - MARK - INSET,
                };
                let radio = c.kind == K::OptionButton;
                mark(out, b.x + MARK_LEFT, top, radio, state.checked);
                let text = rect(
                    b.x + BESIDE_MARK,
                    b.y,
                    (b.w - BESIDE_MARK - INSET).max(0.0),
                    b.h,
                );
                self.control_text(out, text, &c.text, font, place);
            }
            K::ComboBox => {
                frame(out, b, 0.0, Some(WHITE), EDGE, THIN);
                let side = (b.h - 2.0 * THIN).min(17.25).min(b.w / 2.0).max(0.0);
                let button = rect(
                    b.x + b.w - side - THIN,
                    b.y + THIN,
                    side,
                    (b.h - 2.0 * THIN).max(0.0),
                );
                let text = rect(b.x + INSET, b.y, (b.w - INSET - side).max(0.0), b.h);
                let chosen = (state.sel as usize)
                    .checked_sub(1)
                    .and_then(|i| items.get(i));
                if let Some(item) = chosen {
                    let middle = (TextPlace::Start, TextPlace::Middle);
                    self.control_text(out, text, item, (None, SIZE), middle);
                }
                fill(out, button, FACE);
                arrow(out, button, false, false);
            }
            K::ListBox => self.draw_list(out, c, b, state, items),
            K::ScrollBar | K::Spinner => draw_bar(out, c, b, state.val),
            K::GroupBox => {
                // The line runs along the top of the control, open behind the caption.
                let from = out.len();
                let text = rect(b.x + 9.0, b.y - INSET, (b.w - 18.0).max(0.0), b.h);
                let top = (TextPlace::Start, TextPlace::Start);
                let end = self.control_text(out, text, &c.text, font, top);
                let words = out.split_off(from);
                let gap = (end > text.x).then_some((b.x + 5.6, end + 3.0));
                group_frame(out, b, gap);
                out.extend(words);
            }
            K::Label => {
                let own = self.base_font().0;
                let base = HfBase {
                    font: font.0.unwrap_or(&own),
                    size: font.1,
                    theme: None,
                    scale: 1.0,
                };
                let run = HfFormat {
                    color: Some(HfColor::Rgb(INK.0, INK.1, INK.2)),
                    ..HfFormat::default()
                };
                let room = (b.w - 2.0 * INSET).max(1.0);
                let runs = hf::wrapped(&mut self.fonts, &[(run, c.text.clone())], &base, room);
                let (align, x) = match c.text_h {
                    TextPlace::Start => (HfAlign::Left, b.x + INSET),
                    TextPlace::Middle => (HfAlign::Center, b.x + b.w / 2.0),
                    TextPlace::End => (HfAlign::Right, b.x + b.w - INSET),
                };
                out.extend(hf::draw(
                    &mut self.fonts,
                    &runs,
                    &base,
                    align,
                    x,
                    b.y + INSET,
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
        frame(out, b, 0.0, Some(WHITE), EDGE, THIN);
        let bar = LIST_BAR.min(b.w / 2.0);
        let width = b.w - bar;
        let mut y = b.y + THIN;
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
                frame(out, rect(b.x, y, width, ROW), 0.0, None, INK, 1.0);
            }
            let line = rect(b.x + INSET, y, width - INSET, ROW);
            let middle = (TextPlace::Start, TextPlace::Middle);
            self.control_text(out, line, item, (None, SIZE), middle);
            y += ROW;
        }
        // Its scroll bar: a white track between two grey ends.
        let x = b.x + width;
        let end = LIST_BAR.min(b.h / 2.0);
        frame(out, rect(x, b.y, bar, b.h), 0.0, Some(WHITE), EDGE, THIN);
        fill(out, rect(x, b.y, bar, end), FACE);
        fill(out, rect(x, b.y + b.h - end, bar, end), FACE);
    }

    /// The picture an ActiveX control keeps in the file (metafiles as vectors), else its name.
    fn draw_picture(&mut self, out: &mut Vec<Command>, c: &FormControl, b: Rect) {
        let bytes = (c.image_part.as_ref()).and_then(|n| {
            let parts = &self.wb.as_deref()?.opaque.parts;
            parts.iter().find(|p| &p.name == n).map(|p| p.data.clone())
        });
        let (Some(part), Some(bytes)) = (&c.image_part, bytes) else {
            frame(out, b, 0.0, Some(FACE), EDGE, THIN);
            let middle = (TextPlace::Middle, TextPlace::Middle);
            self.control_text(out, b, &c.name, (None, SIZE), middle);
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

fn fill(out: &mut Vec<Command>, b: Rect, color: Rgba) {
    out.push(Command::FillRect {
        x: f(b.x),
        y: f(b.y),
        w: f(b.w),
        h: f(b.h),
        color,
    });
}

/// The line of a group box, broken between the two places of `gap` at its top.
fn group_frame(out: &mut Vec<Command>, b: Rect, gap: Option<(f64, f64)>) {
    let Some((from, to)) = gap else {
        return frame(out, b, 0.0, None, INK, 1.0);
    };
    let (x0, y0, x1, y1) = (b.x + 0.5, b.y + 0.5, b.x + b.w - 0.5, b.y + b.h - 0.5);
    let segs = vec![
        PathSeg::M(f(to.min(x1)), f(y0)),
        PathSeg::L(f(x1), f(y0)),
        PathSeg::L(f(x1), f(y1)),
        PathSeg::L(f(x0), f(y1)),
        PathSeg::L(f(x0), f(y0)),
        PathSeg::L(f(from.min(x1)), f(y0)),
    ];
    out.push(path(segs, None, Some((INK, 1.0))));
}

/// A scroll bar or spin button: across when it says so or is wider than high.
fn draw_bar(out: &mut Vec<Command>, c: &FormControl, b: Rect, val: i32) {
    let across = c.horiz || b.w > b.h;
    let (length, thick) = if across { (b.w, b.h) } else { (b.h, b.w) };
    // A part of the bar: from `at`, `len` long.
    let part = |at: f64, len: f64| {
        if across {
            rect(b.x + at, b.y, len, b.h)
        } else {
            rect(b.x, b.y + at, b.w, len)
        }
    };
    if c.kind == K::Spinner {
        fill(out, b, FACE);
        let half = length / 2.0;
        arrow(out, part(0.0, half), across, true);
        arrow(out, part(half, half), across, false);
        fill(out, part(half - THIN / 2.0, THIN), LINE);
        return;
    }
    // On paper only the track is there, with a groove at the value; its ends stay white.
    let end = thick.min(length / 2.0);
    let track = length - 2.0 * end;
    if track <= 0.0 {
        return;
    }
    frame(out, part(end, track), 0.0, Some(TRACK), EDGE, THIN);
    let at = end + position(c, val) * (track - 2.0).max(0.0);
    fill(out, part(at, 1.0), WHITE);
    fill(out, part(at + 1.0, 0.8), EDGE);
}
