//! Text editing inside a shape on the canvas: the text selection, caret and
//! selection geometry (from the renderer's own layout, `bo_pptx::shape_text_geometry`)
//! and auto-fit while typing (ECMA-376 Part 1, §21.1.2.1.2 spAutoFit,
//! §21.1.2.1.3 normAutofit).

use super::geom::{BoxR, Placed};
use super::text;
use bo_model::slide::{Autofit, Presentation, Shape, ShapeNode};
use bo_pptx::inherit::{chain, effective_body, Level};
use bo_pptx::TextGeometry;
use bo_text::FontManager;
use serde::Serialize;

/// Text selection of the shape being edited (character offsets of the editing text).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSel {
    /// Shape id of the text box (`p:cNvPr/@id`).
    pub id: u32,
    /// Anchor offset (characters).
    pub start: usize,
    /// Focus offset (characters); equal to `start` for a caret.
    pub end: usize,
    /// Table cell (row, grid column) whose text is edited, in table `id`.
    pub cell: Option<(usize, usize)>,
}

/// Text editing state sent to the UI (offsets in UTF-16 code units).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEditOut {
    /// Shape id of the text box (`p:cNvPr/@id`).
    pub id: u32,
    /// Anchor offset (UTF-16 code units).
    pub start: usize,
    /// Focus offset (UTF-16 code units).
    pub end: usize,
    /// Caret line `[x1, y1, x2, y2]` in slide points (collapsed selections).
    pub caret: Option<[f64; 4]>,
    /// Selection highlight, one box per line (slide points).
    pub rects: Vec<BoxR>,
    /// Box of the shape.
    pub rect: BoxR,
    /// The lines as drawn, for Up and Down in the editor; empty for very long text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<TextLine>,
    /// Number of AutoCorrect corrections made so far: what is typed names the last one it knows.
    pub rev: u64,
    /// Text in the editing format.
    pub text: String,
    /// Table cell `[row, col]` being edited (the rect is the cell's box).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<[usize; 2]>,
}

/// A line of the text as drawn (offsets in UTF-16 code units).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TextLine {
    /// First offset of the line.
    pub start: usize,
    /// Last caret offset of the line; the start of the next one when the text only wraps there.
    pub end: usize,
    /// Caret x of every offset `start..=end`, points, to a tenth.
    pub xs: Vec<f64>,
}

/// Text longer than this gets no [`TextLine`]s (every answer while typing carries them).
const MAX_LINE_CHARS: usize = 8_000;

/// The laid out lines of `body` (its text in the editing format).
pub fn text_lines(g: &TextGeometry, body: &str) -> Vec<TextLine> {
    let widths: Vec<usize> = body.chars().map(char::len_utf16).collect();
    if widths.len() > MAX_LINE_CHARS {
        return Vec::new();
    }
    // UTF-16 offset of every character.
    let mut at = Vec::with_capacity(widths.len() + 1);
    let mut sum = 0;
    at.push(0);
    for w in &widths {
        sum += w;
        at.push(sum);
    }
    let last = widths.len();
    g.lines
        .iter()
        .map(|l| {
            let (start, end) = (l.start.min(last), l.end.min(last));
            let mut xs = Vec::with_capacity(at[end] - at[start] + 1);
            for (i, x) in l.xs.iter().take(end - start + 1).enumerate() {
                // Both halves of a surrogate pair are the character before.
                let n = if i == 0 { 1 } else { widths[start + i - 1] };
                let x = (x * 10.0).round() / 10.0;
                xs.extend(std::iter::repeat_n(x, n));
            }
            TextLine {
                start: at[start],
                end: at[end],
                xs,
            }
        })
        .collect()
}

/// Degrees the text of a shape is turned by in its box (§21.1.2.1.1 bodyPr@vert).
fn turn(pres: &Presentation, slide: usize, s: &Shape) -> f64 {
    bo_pptx::text_turn(&effective_body(&chain(pres, Level::Slide(slide), s)))
}

/// How the text's box lies in the shape (§21.1.2.1.1 bodyPr@rot, @upright).
fn pose(pres: &Presentation, slide: usize, s: &Shape) -> bo_pptx::TextPose {
    let ch = chain(pres, Level::Slide(slide), s);
    let x = bo_pptx::inherit::effective_xfrm(&ch);
    bo_pptx::text_pose(&effective_body(&ch), bo_pptx::text_rotation(x.as_ref()))
}

/// Box in which the text is laid out: the shape box turned upside down when
/// the shape is flipped vertically (text is never mirrored, §20.1.7.6 xfrm), and on its
/// side when the text runs down or up the page.
pub fn text_box(pres: &Presentation, slide: usize, p: &Placed, node: &ShapeNode) -> BoxR {
    let ShapeNode::Shape(s) = node else {
        return p.b;
    };
    let flip_v = s.props.xfrm.as_ref().and_then(|x| x.flip_v) == Some(true);
    let turn = turn(pres, slide, s);
    let pose = pose(pres, slide, s);
    let (w, h) = pose.size((p.b.w, p.b.h));
    let (w, h) = if turn == 0.0 { (w, h) } else { (h, w) };
    BoxR {
        w,
        h,
        rot: p.b.rot + pose.angle + turn + if flip_v { 180.0 } else { 0.0 },
        ..p.b
    }
}

/// Caret geometry of a shape's text in its [`text_box`].
pub fn geometry(
    pres: &Presentation,
    slide: usize,
    s: &Shape,
    b: &BoxR,
    fonts: &mut FontManager,
) -> Option<TextGeometry> {
    let (w, h) = if turn(pres, slide, s) == 0.0 {
        (b.w, b.h)
    } else {
        (b.h, b.w)
    };
    let (w, h) = pose(pres, slide, s).size((w, h));
    bo_pptx::shape_text_geometry(pres, slide, s, w, h, fonts)
}

fn local_to_slide(b: &BoxR, x: f64, y: f64) -> (f64, f64) {
    b.to_slide(x - b.w / 2.0, y - b.h / 2.0)
}

/// Caret and selection boxes for `[start, end)` (character offsets).
pub fn selection_shapes(
    g: &TextGeometry,
    b: &BoxR,
    start: usize,
    end: usize,
) -> (Option<[f64; 4]>, Vec<BoxR>) {
    let (s, e) = (start.min(end), start.max(end));
    if s == e {
        let caret = g.caret(s).and_then(|(li, x)| {
            let l = g.lines.get(li)?;
            let (x1, y1) = local_to_slide(b, x, l.top);
            let (x2, y2) = local_to_slide(b, x, l.top + l.height);
            Some([x1, y1, x2, y2])
        });
        return (caret, Vec::new());
    }
    let mut rects = Vec::new();
    for l in &g.lines {
        if e <= l.start || s > l.end || (s == l.end && e > l.end) {
            continue;
        }
        let a = s.max(l.start) - l.start;
        let z = e.min(l.end) - l.start;
        let x0 = l.xs.get(a).copied().unwrap_or(0.0);
        let mut x1 = l.xs.get(z).copied().unwrap_or(x0);
        if e > l.end {
            // The selection continues on the next line: show the line end.
            x1 += 4.0;
        }
        if x1 <= x0 {
            continue;
        }
        let (cx, cy) = local_to_slide(b, f64::midpoint(x0, x1), l.top + l.height / 2.0);
        rects.push(BoxR {
            cx,
            cy,
            w: x1 - x0,
            h: l.height,
            rot: b.rot,
        });
    }
    (None, rects)
}

/// Character offset nearest to slide point (x, y).
pub fn offset_at(g: &TextGeometry, b: &BoxR, x: f64, y: f64) -> usize {
    let (lx, ly) = b.to_local(x, y);
    g.offset_at(lx + b.w / 2.0, ly + b.h / 2.0)
}

/// Auto-fit a shape after its text changed: `spAutoFit` sets the height to the
/// text (top edge fixed), or the width of turned text (the edge its lines start at fixed), `normAutofit` stores the font scale and line spacing
/// reduction the text needs. Returns the new box when it changed.
pub fn autofit(
    pres: &Presentation,
    slide: usize,
    s: &mut Shape,
    b: &BoxR,
    fonts: &mut FontManager,
) -> Option<BoxR> {
    let ch = chain(pres, Level::Slide(slide), s);
    let body = effective_body(&ch);
    match body.autofit {
        // Upright text across its shape would size the wrong side.
        Some(Autofit::Shape) if pose(pres, slide, s).across() => None,
        Some(Autofit::Shape) => {
            let g = bo_pptx::shape_text_geometry(pres, slide, s, b.w, b.h, fonts)?;
            let h = g.content_height.max(1.0);
            let turn = bo_pptx::text_turn(&body);
            if turn != 0.0 {
                // The lines of turned text widen the box; the side at the anchor stays
                // (measured, layout round 18).
                let grow = h - b.w;
                if grow.abs() < 0.5 {
                    return None;
                }
                // The columns of these two run from the left to the right (§20.1.10.83).
                let from_left =
                    matches!(body.vert.as_deref(), Some("mongolianVert" | "wordArtVert"));
                let to_left = turn == 90.0 && !from_left;
                let dx = match body.anchor.as_deref() {
                    Some("ctr") => 0.0,
                    Some("b") => -grow / 2.0,
                    _ => grow / 2.0,
                };
                let (cx, cy) = b.to_slide(if to_left { -dx } else { dx }, 0.0);
                return Some(BoxR { cx, cy, w: h, ..*b });
            }
            if (h - b.h).abs() < 0.5 {
                return None;
            }
            let (cx, cy) = b.to_slide(0.0, (h - b.h) / 2.0);
            Some(BoxR { cx, cy, h, ..*b })
        }
        Some(Autofit::Normal { .. }) => {
            let g = bo_pptx::shape_text_geometry(pres, slide, s, b.w, b.h, fonts)?;
            let pct = |v: f64| -> Option<i32> {
                let p = (v * 100_000.0).round() as i32;
                (p != 100_000 && p != 0).then_some(p)
            };
            let font_scale = pct(g.font_scale);
            let red = (g.ln_spc_reduction * 100_000.0).round() as i32;
            let fit = Autofit::Normal {
                font_scale,
                ln_spc_reduction: (red > 0).then_some(red),
            };
            if let Some(tb) = &mut s.text {
                if tb.body_pr.autofit.as_ref() != Some(&fit) {
                    tb.body_pr.autofit = Some(fit);
                }
            }
            None
        }
        _ => None,
    }
}

/// UTF-16 offsets of a text selection.
pub fn to_utf16(text_s: &str, sel: TextSel) -> (usize, usize) {
    (
        text::utf16_offset(text_s, sel.start),
        text::utf16_offset(text_s, sel.end),
    )
}
