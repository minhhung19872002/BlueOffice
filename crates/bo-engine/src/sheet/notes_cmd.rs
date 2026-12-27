//! Notes of cells (ECMA-376 Part 1, §18.7.3 `comment`, with the box of Part 4, §19.4.2.12):
//! where they are on the drawn grid, writing, showing, moving and deleting them. Threads
//! ([MS-XLSX] threaded comments) are in `comments.rs`; the note that stands for a thread is
//! never listed nor changed here.

use super::cmd::Recalc;
use super::shapes_cmd::DrawingView;
use super::{SheetEngine, ViewRequest};
use crate::{EngineError, Result};
use bo_model::sheet::{
    CellRange, CellRef, Comment, ControlAnchor, ControlPlacement, Font, NoteBox, SheetColor,
    TextRun, Workbook, Worksheet,
};
use bo_render::{Command, Paint, PathSeg, Rgba};
use bo_sheet::geometry::{Rect, SheetGeometry};
use bo_sheet::headerfooter::{self as hf, HfAlign, HfBase, HfColor, HfFormat};
use bo_sheet::shapes::{marker, markers_of};
use serde_json::{json, Value};

/// EMU per pixel: a box is kept in whole pixels of its cells (`x:Anchor`).
const PX: i64 = 9525;
/// The smallest side of a box (points).
const LEAST: f64 = 6.0;
/// Space between the side of a box and its text (points).
const PAD: f64 = 2.1;

pub(super) fn anchor_box(a: &ControlAnchor, geom: &SheetGeometry) -> Rect {
    let (x, y) = marker(geom, a.from, a.from_off);
    let (x1, y1) = marker(geom, a.to, a.to_off);
    Rect {
        x,
        y,
        w: (x1 - x).max(LEAST),
        h: (y1 - y).max(LEAST),
    }
}

fn box_anchor(r: Rect, geom: &SheetGeometry) -> ControlAnchor {
    let whole = |(x, y): (i64, i64)| ((x + PX / 2) / PX * PX, (y + PX / 2) / PX * PX);
    let ((from, from_off), (to, to_off)) = markers_of(geom, r);
    let (from_off, to_off) = (whole(from_off), whole(to_off));
    ControlAnchor {
        from,
        from_off,
        to,
        to_off,
    }
}

/// The font of a note as the reference application writes it.
fn note_font(bold: bool) -> Font {
    Font {
        name: Some("Tahoma".into()),
        size: Some(10.0),
        bold,
        color: Some(SheetColor {
            indexed: Some(81),
            ..SheetColor::default()
        }),
        family: Some(2),
        ..Font::default()
    }
}

fn run(text: &str, font: Option<Font>) -> TextRun {
    TextRun {
        text: text.to_owned(),
        font,
    }
}

/// The runs of a new note; the author's name on the first line is bold.
pub(super) fn new_runs(text: &str, author: &str) -> Vec<TextRun> {
    let head = format!("{author}:");
    match text.strip_prefix(&head) {
        Some(rest) if !author.is_empty() => {
            let mut runs = vec![run(&head, Some(note_font(true)))];
            if !rest.is_empty() {
                runs.push(run(rest, Some(note_font(false))));
            }
            runs
        }
        _ => vec![run(text, Some(note_font(false)))],
    }
}

/// `runs` with the text `new`: what is the same at both ends keeps its look, what was typed
/// takes that of the character before it.
fn retyped(runs: &[TextRun], new: &str) -> Vec<TextRun> {
    let old: Vec<(char, usize)> = (runs.iter().enumerate())
        .flat_map(|(i, r)| r.text.chars().map(move |c| (c, i)))
        .collect();
    let new: Vec<char> = new.chars().collect();
    let most = old.len().min(new.len());
    let head = (0..most).take_while(|&i| old[i].0 == new[i]).count();
    let tail = (0..most - head)
        .take_while(|&i| old[old.len() - 1 - i].0 == new[new.len() - 1 - i])
        .count();
    let typed = head.checked_sub(1).map_or(0, |i| old[i].1);
    let mut out: Vec<TextRun> = Vec::new();
    let mut last = None;
    for (i, c) in new.iter().enumerate() {
        let of = if i < head {
            old[i].1
        } else if i + tail >= new.len() {
            old[old.len() - (new.len() - i)].1
        } else {
            typed
        };
        if last == Some(of) {
            if let Some(r) = out.last_mut() {
                r.text.push(*c);
            }
        } else {
            let font = runs.get(of).and_then(|r| r.font.clone());
            out.push(run(&c.to_string(), font));
            last = Some(of);
        }
    }
    out
}

fn has_thread(ws: &Worksheet, cell: CellRef) -> bool {
    ws.threaded_comments.iter().any(|t| t.cell == cell)
}

/// Whether `c` is a note of its own.
pub(super) fn is_note(ws: &Worksheet, c: &Comment) -> bool {
    !(c.is_thread() || has_thread(ws, c.cell))
}

fn missing() -> EngineError {
    EngineError::Sheet("no note on this cell".into())
}

fn note_mut(ws: &mut Worksheet, cell: CellRef) -> Result<&mut Comment> {
    if has_thread(ws, cell) {
        return Err(missing());
    }
    (ws.comments.iter_mut())
        .find(|c| c.cell == cell && !c.is_thread())
        .ok_or_else(missing)
}

/// ODF 1.3 Part 3, §14.1 `office:annotation` → notes with their boxes.
pub(super) fn from_ods(os: &bo_odf::Sheet, wb: &Workbook, ws: &mut Worksheet) {
    if os.comments.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geom = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    for n in &os.comments {
        let cell = CellRef::new(n.row, n.col);
        let mut shape = NoteBox::beside(cell);
        shape.visible = n.visible;
        if let Some([x, y, w, h]) = n.rect.filter(|r| r[2] > 0.0 && r[3] > 0.0) {
            shape.anchor = box_anchor(Rect { x, y, w, h }, &geom);
        }
        ws.comments.push(Comment {
            cell,
            author: n.author.clone(),
            text: new_runs(&n.text, &n.author),
            note: Some(shape),
        });
    }
}

/// The text of a note of a binary workbook.
pub(super) fn xls_runs(n: &bo_binary::Note) -> Vec<TextRun> {
    if n.runs.iter().all(|r| r.font.is_none()) {
        return new_runs(&n.text, &n.author);
    }
    n.runs.clone()
}

/// The box of a note of a binary workbook.
pub(super) fn xls_box(n: &bo_binary::Note, cell: CellRef, geom: &SheetGeometry) -> NoteBox {
    let mut out = NoteBox::beside(cell);
    out.visible = n.visible;
    if let Some(s) = &n.shape {
        let a = &mut out.anchor;
        (a.from, a.from_off) = xls_corner(&s.anchor[..4], geom);
        (a.to, a.to_off) = xls_corner(&s.anchor[4..], geom);
        out.placement = xls_placement(s.keeps_place, s.keeps_size);
        out.fill.clone_from(&s.fill);
    }
    out
}

/// A corner of an object of a `.xls`: column, 1024ths of it, row, 256ths of it → the cell and
/// the offsets into it (EMU, whole pixels).
pub(super) fn xls_corner(a: &[u16], geom: &SheetGeometry) -> (CellRef, (i64, i64)) {
    #[allow(clippy::cast_possible_truncation)]
    let px = |points: f64| (points / 0.75).round() as i64 * PX;
    let c = CellRef::new(u32::from(a[2]), u32::from(a[0]));
    let part = |v: u16, of: f64, size: f64| f64::from(v) / of * size;
    let x = part(a[1], 1024.0, geom.col_width(c.col));
    let y = part(a[3], 256.0, geom.row_height(c.row));
    (c, (px(x), px(y)))
}

pub(super) fn xls_placement(keeps_place: bool, keeps_size: bool) -> ControlPlacement {
    match (keeps_place, keeps_size) {
        (true, _) => ControlPlacement::Fixed,
        (false, true) => ControlPlacement::Move,
        (false, false) => ControlPlacement::MoveAndSize,
    }
}

/// Notes and threads → `office:annotation`.
pub(super) fn to_ods(wb: &Workbook, ws: &Worksheet, out: &mut bo_odf::Sheet) {
    if ws.comments.is_empty() {
        return;
    }
    let mut fonts = bo_text::FontManager::new();
    let geom = SheetGeometry::new(ws, &wb.styles, &mut fonts);
    out.comments = (ws.comments.iter())
        .map(|c| {
            let b = c.note.as_ref().map(|n| anchor_box(&n.anchor, &geom));
            // A thread's note is the whole talk, not what stands for it in the workbook.
            let thread = super::ods_extra::thread_to_ods(wb, ws, c.cell);
            let talk = super::ods_extra::talk(&thread);
            bo_odf::CellComment {
                row: c.cell.row,
                col: c.cell.col,
                author: match thread.first() {
                    Some(t) => t.author.clone(),
                    None => c.author.clone(),
                },
                text: talk.unwrap_or_else(|| c.plain()),
                thread,
                visible: is_note(ws, c) && c.shape().visible,
                rect: b.map(|b| [b.x, b.y, b.w, b.h]),
            }
        })
        .collect();
}

/// The cells under the boxes of the notes that always show.
pub(super) fn shown_cells(ws: &Worksheet) -> impl Iterator<Item = CellRange> + '_ {
    (ws.comments.iter())
        .filter(|c| is_note(ws, c))
        .map(Comment::shape)
        .filter(|b| b.visible)
        .map(|b| CellRange::new(b.anchor.from, b.anchor.to))
}

/// The notes of the cells of `range` (threads stay where they are).
pub(super) fn notes_in(ws: &Worksheet, range: &CellRange) -> Vec<Comment> {
    (ws.comments.iter())
        .filter(|c| range.contains(c.cell) && is_note(ws, c))
        .cloned()
        .collect()
}

/// A paste of whole cells brings their notes, and takes those that were at the target; those of
/// cut cells leave the source.
pub(super) fn paste_notes(
    wb: &mut Workbook,
    sheet: usize,
    target: CellRange,
    clip: &super::Clip,
    (h, w): (u32, u32),
    transpose: bool,
    skip_blanks: bool,
) {
    if clip.cut {
        if let Some(src) = wb.sheets.get_mut(clip.sheet) {
            (src.comments)
                .retain(|c| c.is_thread() || !clip.notes.iter().any(|n| n.cell == c.cell));
        }
    }
    let Some(ws) = wb.sheets.get_mut(sheet) else {
        return;
    };
    let threads: Vec<CellRef> = ws.threaded_comments.iter().map(|t| t.cell).collect();
    let kept = |c: &Comment| c.is_thread() || threads.contains(&c.cell);
    if !skip_blanks {
        (ws.comments).retain(|c| !target.contains(c.cell) || kept(c));
    }
    let mut new = Vec::new();
    for top in (target.first.row..=target.last.row).step_by(h.max(1) as usize) {
        for left in (target.first.col..=target.last.col).step_by(w.max(1) as usize) {
            for n in &clip.notes {
                let (dr, dc) = (
                    n.cell.row - clip.range.first.row,
                    n.cell.col - clip.range.first.col,
                );
                let (dr, dc) = if transpose { (dc, dr) } else { (dr, dc) };
                let at = CellRef::new(top + dr, left + dc);
                if !threads.contains(&at) {
                    let mut n = n.clone();
                    n.note = Some(n.shape());
                    n.move_to(at);
                    // The box is another one than that of the copied note.
                    if let Some(b) = n.note.as_mut().filter(|_| !clip.cut) {
                        b.shape_id = 0;
                    }
                    new.push(n);
                }
            }
        }
    }
    (ws.comments).retain(|c| kept(c) || !new.iter().any(|n| n.cell == c.cell));
    ws.comments.extend(new);
    ws.comments.sort_by_key(|c| (c.cell.row, c.cell.col));
}

impl SheetEngine {
    /// The notes that always show, drawn in the part `(x, y, w, h)` of the printed sheet
    /// (§18.18.5 ST_CellComments `asDisplayed`), from its top-left corner.
    pub(super) fn notes_drawn(
        &mut self,
        sheet: usize,
        (sx, sy, w, h): (f64, f64, f64, f64),
    ) -> Result<Vec<Command>> {
        #[allow(clippy::cast_possible_truncation)]
        fn f(v: f64) -> f32 {
            v as f32
        }
        const BLACK: Rgba = Rgba(0, 0, 0, 255);
        let notes: Vec<Comment> = {
            let ws = self.sheet(sheet)?;
            (ws.comments.iter())
                .filter(|c| is_note(ws, c) && c.shape().visible)
                .cloned()
                .collect()
        };
        let mut out = Vec::new();
        if notes.is_empty() {
            return Ok(out);
        }
        let rtl = bo_sheet::viewport::right_to_left(self.sheet(sheet)?);
        let geom = self.print_geometry(sheet)?;
        let theme = self.wb()?.theme.clone();
        for c in notes {
            let shape = c.shape();
            let b = anchor_box(&shape.anchor, &geom);
            let (mut x, y) = (b.x - sx, b.y - sy);
            let mut corner = (geom.col_x(c.cell.col + 1) - sx, geom.row_y(c.cell.row) - sy);
            if rtl {
                (x, corner.0) = (w - x - b.w, w - corner.0);
            }
            let (left, right) = (x.min(corner.0), (x + b.w).max(corner.0));
            let (top, bottom) = (y.min(corner.1), (y + b.h).max(corner.1));
            if left > w || right < 0.0 || top > h || bottom < 0.0 {
                continue;
            }
            let line = |(x1, y1): (f64, f64), (x2, y2): (f64, f64), width: f32| Command::Line {
                x1: f(x1),
                y1: f(y1),
                x2: f(x2),
                y2: f(y2),
                width,
                color: BLACK,
                dash: None,
            };
            let near = if (x - corner.0).abs() <= (x + b.w - corner.0).abs() {
                x
            } else {
                x + b.w
            };
            out.push(line(corner, (near, y), 0.14));
            // The head: 6.5 pt long and wide, its point at the corner of the cell.
            let (dx, dy) = (near - corner.0, y - corner.1);
            let len = dx.hypot(dy).max(0.01);
            let (ux, uy) = (dx / len * 6.5, dy / len * 6.5);
            let at = |k: f64, side: f64| {
                (
                    f(corner.0 + ux * k - uy * side),
                    f(corner.1 + uy * k + ux * side),
                )
            };
            let (tip, a, b1) = (at(0.0, 0.0), at(1.0, 0.5), at(1.0, -0.5));
            out.push(Command::Path {
                segs: vec![
                    PathSeg::M(tip.0, tip.1),
                    PathSeg::L(a.0, a.1),
                    PathSeg::L(b1.0, b1.1),
                    PathSeg::Z,
                ],
                fill: Some(Paint::Solid { color: BLACK }),
                stroke: None,
            });
            let hex = shape.fill.as_deref().unwrap_or("FFFFE1");
            let part = |i: usize| {
                (hex.get(i..i + 2))
                    .and_then(|s| u8::from_str_radix(s, 16).ok())
                    .unwrap_or(255)
            };
            out.push(Command::FillRect {
                x: f(x),
                y: f(y),
                w: f(b.w),
                h: f(b.h),
                color: Rgba(part(0), part(2), part(4), 255),
            });
            let ends = [(x, y), (x + b.w, y), (x + b.w, y + b.h), (x, y + b.h)];
            for i in 0..4 {
                out.push(line(ends[i], ends[(i + 1) % 4], 0.75));
            }
            let runs: Vec<(HfFormat, String)> = (c.text.iter())
                .map(|r| {
                    let font = r.font.clone().unwrap_or_else(|| note_font(false));
                    let color = (font.color.as_ref())
                        .and_then(|c| bo_sheet::color::resolve_color(c, theme.as_ref()))
                        .map(|c| HfColor::Rgb(c.0, c.1, c.2));
                    (
                        HfFormat {
                            font: font.name,
                            bold: font.bold,
                            italic: font.italic,
                            underline: u8::from(font.underline.is_some()),
                            strike: font.strike,
                            size: font.size,
                            color,
                            ..HfFormat::default()
                        },
                        r.text.clone(),
                    )
                })
                .collect();
            let base = HfBase {
                font: "Tahoma",
                size: 10.0,
                theme: theme.as_ref(),
                scale: 1.0,
            };
            let runs = hf::wrapped(&mut self.fonts, &runs, &base, (b.w - 2.0 * PAD).max(1.0));
            out.push(Command::PushClip {
                x: f(x),
                y: f(y),
                w: f(b.w),
                h: f(b.h),
            });
            out.extend(hf::draw(
                &mut self.fonts,
                &runs,
                &base,
                HfAlign::Left,
                x + PAD,
                y + 0.4,
            ));
            out.push(Command::PopClip);
        }
        Ok(out)
    }

    /// Notes in cell order; with a view also their boxes and cells on the drawn grid.
    pub(super) fn notes_list(&mut self, sheet: usize, view: Option<DrawingView>) -> Result<Value> {
        let wb = self.wb()?;
        let ws = self.sheet(sheet)?;
        let hex = |c: &SheetColor| {
            bo_sheet::color::resolve_color(c, wb.theme.as_ref())
                .map(|c| format!("#{:02X}{:02X}{:02X}", c.0, c.1, c.2))
        };
        let mut list: Vec<(CellRef, ControlAnchor, Value)> = (ws.comments.iter())
            .filter(|c| is_note(ws, c))
            .map(|c| {
                let shape = c.shape();
                let runs: Vec<Value> = (c.text.iter())
                    .map(|r| match &r.font {
                        None => json!({ "text": r.text }),
                        Some(f) => json!({ "text": r.text, "font": f.name, "size": f.size,
                            "bold": f.bold, "italic": f.italic, "strike": f.strike,
                            "underline": f.underline.is_some(),
                            "color": f.color.as_ref().and_then(hex) }),
                    })
                    .collect();
                let v = json!({ "row": c.cell.row, "col": c.cell.col, "cell": c.cell.to_string(),
                    "author": c.author, "text": c.plain(), "runs": runs,
                    "visible": shape.visible, "fill": shape.fill.map(|f| format!("#{f}")) });
                (c.cell, shape.anchor, v)
            })
            .collect();
        list.sort_by_key(|(c, ..)| (c.row, c.col));
        let Some(view) = view else {
            return Ok(list.into_iter().map(|(.., v)| v).collect());
        };
        let req = ViewRequest {
            sheet,
            scroll_x: view.scroll_x,
            scroll_y: view.scroll_y,
            width: view.width,
            height: view.height,
        };
        let (layout, geom) = self.layout(&req)?;
        Ok(list
            .into_iter()
            .map(|(cell, anchor, mut v)| {
                let b = anchor_box(&anchor, geom);
                let hidden = geom.row_height(cell.row) <= 0.0 || geom.col_width(cell.col) <= 0.0;
                let at = (!hidden)
                    .then(|| layout.cell_screen_rect(geom, cell.row, cell.col))
                    .flatten();
                let place = at.and_then(|_| layout.box_screen_rect(cell.row, cell.col, b));
                v["rect"] = json!(place.map(|r| json!({ "x": r.x, "y": r.y, "w": r.w, "h": r.h })));
                v["at"] = json!(at.map(|r| json!({ "x": r.x, "y": r.y, "w": r.w, "h": r.h })));
                v
            })
            .collect())
    }

    /// Writes the note of a cell, a new one where there is none.
    pub(super) fn set_note(
        &mut self,
        sheet: usize,
        cell: CellRef,
        text: &str,
        author: &str,
    ) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        let cell = ws.merge_at(cell).map_or(cell, |m| m.first);
        if has_thread(ws, cell) {
            return Err(EngineError::Sheet("this cell has a comment".into()));
        }
        let text = text.replace("\r\n", "\n");
        let was = ws
            .comments
            .iter()
            .find(|c| c.cell == cell && !c.is_thread());
        if was.is_some_and(|c| c.plain() == text) {
            return Ok(json!({ "changed": false }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            let ws = &mut wb.sheets[sheet];
            if let Ok(c) = note_mut(ws, cell) {
                c.text = retyped(&c.text, &text);
            } else {
                ws.comments.push(Comment {
                    cell,
                    author: author.to_owned(),
                    text: new_runs(&text, author),
                    note: Some(NoteBox::beside(cell)),
                });
                // The part lists notes by cell, rows first.
                ws.comments.sort_by_key(|c| (c.cell.row, c.cell.col));
            }
            Ok(json!({ "changed": true }))
        })
    }

    /// Deletes the notes of the cells of `ranges`; the answer tells how many.
    pub(super) fn delete_notes(&mut self, sheet: usize, ranges: &[CellRange]) -> Result<Value> {
        let ws = self.sheet(sheet)?;
        let gone: Vec<CellRef> = (ws.comments.iter())
            .filter(|c| is_note(ws, c) && ranges.iter().any(|r| r.contains(c.cell)))
            .map(|c| c.cell)
            .collect();
        if !gone.is_empty() {
            self.edit(sheet, Recalc::No, |wb, _| {
                (wb.sheets[sheet].comments).retain(|c| c.is_thread() || !gone.contains(&c.cell));
                Ok(Value::Null)
            })?;
        }
        Ok(json!({ "deleted": gone.len() }))
    }

    /// Shows notes always or only under the pointer: that of `cell`, else all of the workbook.
    pub(super) fn show_notes(
        &mut self,
        sheet: usize,
        cell: Option<CellRef>,
        visible: bool,
    ) -> Result<Value> {
        let wb = self.wb()?;
        let all: Vec<(usize, CellRef)> = (wb.sheets.iter().enumerate())
            .filter(|(i, _)| cell.is_none() || *i == sheet)
            .flat_map(|(i, ws)| {
                (ws.comments.iter())
                    .filter(move |c| is_note(ws, c) && cell.is_none_or(|at| c.cell == at))
                    .map(move |c| (i, c))
            })
            .map(|(i, c)| (i, c.cell, c.shape().visible))
            .filter(|(.., on)| *on != visible)
            .map(|(i, c, _)| (i, c))
            .collect();
        if all.is_empty() {
            return Ok(json!({ "changed": 0 }));
        }
        self.edit(sheet, Recalc::No, |wb, _| {
            for (i, at) in &all {
                let c = note_mut(&mut wb.sheets[*i], *at)?;
                let mut shape = c.shape();
                shape.visible = visible;
                c.note = Some(shape);
            }
            Ok(json!({ "changed": all.len() }))
        })
    }

    /// Moves the box of a note by `by` and changes its size by `size` points.
    pub(super) fn move_note(
        &mut self,
        sheet: usize,
        cell: CellRef,
        by: [f64; 2],
        size: [f64; 2],
    ) -> Result<Value> {
        if by.iter().chain(&size).any(|v| !v.is_finite()) {
            return Err(EngineError::Sheet("bad distance".into()));
        }
        let rtl = bo_sheet::viewport::right_to_left(self.sheet(sheet)?);
        let geom = self.geometry(sheet)?.clone();
        self.edit(sheet, Recalc::No, |wb, _| {
            let c = note_mut(&mut wb.sheets[sheet], cell)?;
            let mut shape = c.shape();
            let b = anchor_box(&shape.anchor, &geom);
            let w = (b.w + size[0]).max(LEAST);
            shape.anchor = box_anchor(
                Rect {
                    x: (b.x + super::shapes_cmd::along_dir(rtl, by[0], w - b.w)).max(0.0),
                    y: (b.y + by[1]).max(0.0),
                    w,
                    h: (b.h + size[1]).max(LEAST),
                },
                &geom,
            );
            c.note = Some(shape);
            Ok(json!({ "changed": true }))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(r: &[TextRun]) -> Vec<(&str, bool)> {
        (r.iter())
            .map(|r| (r.text.as_str(), r.font.as_ref().is_some_and(|f| f.bold)))
            .collect()
    }

    #[test]
    fn typing_into_a_note_keeps_its_look() {
        let runs = new_runs("Lan:\nKiểm tra", "Lan");
        assert_eq!(texts(&runs), [("Lan:", true), ("\nKiểm tra", false)]);
        let more = retyped(&runs, "Lan:\nKiểm tra lại số này");
        assert_eq!(
            texts(&more),
            [("Lan:", true), ("\nKiểm tra lại số này", false)]
        );
        assert_eq!(
            texts(&retyped(&runs, "Lan B:\nKiểm tra")),
            [("Lan B:", true), ("\nKiểm tra", false)]
        );
        assert_eq!(retyped(&runs, "").len(), 0);
        assert_eq!(texts(&retyped(&[], "mới")), [("mới", false)]);
    }
}
