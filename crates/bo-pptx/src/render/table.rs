//! Tables (ECMA-376 Part 1, §21.1.3): what is behind the cells, their fills, borders and
//! text, with the table style (§20.1.4.2.26 tblStyle).

use super::{
    bullet_pictures, draw_shadow, draw_solid, line_deco, make_stroke, paint_fill, rect_segs,
    table_text_stack, wrap_transform, Aff, Ctx, EMU_PT,
};
use crate::inherit::{clr_map_of, theme_of, Level, TextStyleStack};
use crate::table_style::{cell_style, resolve, table_look, table_props, CellLook};
use crate::text_layout::{draw_text, text_turn, turned_body, TextEnv, TextGeometry};
use bo_drawingml::color::ColorContext;
use bo_drawingml::geom::{rect_geometry, FillMode};
use bo_drawingml::props::parse_line;
use bo_model::slide::{
    BodyProps, CellProps, Color, Effect, Extra, Fill, Line, Presentation, RunProps, Table,
    TableCell, TextBody, TextRun, Theme, XmlElement, XmlNode,
};
use bo_render::{Command, PathSeg};
use bo_text::FontManager;
use std::collections::BTreeMap;

/// Attribute of `tcPr` the model keeps as it was read (`vert`, `anchorCtr`, …).
fn attr<'a>(p: &'a CellProps, name: &str) -> Option<&'a str> {
    p.attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

/// Text direction of a cell (§21.1.3.17 tcPr `vert`), `None` when horizontal.
pub fn cell_vert(p: &CellProps) -> Option<&str> {
    attr(p, "vert").filter(|v| *v != "horz")
}

/// Column and row edges, points.
fn edges(t: &Table) -> (Vec<f64>, Vec<f64>) {
    let sum = |it: &mut dyn Iterator<Item = i64>| {
        let mut out = vec![0.0];
        for v in it {
            out.push(out.last().copied().unwrap_or(0.0) + v as f64 / EMU_PT);
        }
        out
    };
    (
        sum(&mut t.grid.iter().map(|c| c.w)),
        sum(&mut t.rows.iter().map(|r| r.h)),
    )
}

/// Body properties of a cell's text: its margins and anchor (§21.1.3.17 tcPr, by default
/// 0.1" at the sides and 0.05" above and below).
fn body_props(tb: &TextBody, p: &CellProps) -> BodyProps {
    let mut bp = tb.body_pr.clone();
    bp.l_ins = Some(p.mar_l.unwrap_or(91_440));
    bp.t_ins = Some(p.mar_t.unwrap_or(45_720));
    bp.r_ins = Some(p.mar_r.unwrap_or(91_440));
    bp.b_ins = Some(p.mar_b.unwrap_or(45_720));
    bp.anchor.clone_from(&p.anchor);
    bp.vert = cell_vert(p).map(str::to_owned);
    if matches!(attr(p, "anchorCtr"), Some("1" | "true")) {
        bp.anchor_ctr = Some(true);
    }
    bp
}

/// The look a table's style gives each grid position; empty without a style.
struct Looks(Vec<Vec<CellLook>>);

impl Looks {
    fn of(pres: &Presentation, theme: Option<&Theme>, t: &Table) -> Looks {
        let (flags, id) = table_props(t.props.as_ref());
        let Some(st) = id
            .filter(|i| !i.is_empty())
            .map(|i| resolve(pres, theme, &i))
        else {
            return Looks(Vec::new());
        };
        let (rows, cols) = (t.rows.len(), t.grid.len());
        Looks(
            (0..rows)
                .map(|r| {
                    (0..cols)
                        .map(|c| cell_style(&st, flags, r, c, rows, cols))
                        .collect()
                })
                .collect(),
        )
    }

    fn at(&self, r: usize, c: usize) -> Option<&CellLook> {
        self.0.get(r)?.get(c)
    }

    /// Text of cell (r, c) with the style's colour, bold and italic.
    fn text(&self, tb: &TextBody, r: usize, c: usize) -> TextBody {
        match self.at(r, c) {
            Some((_, color, bold, italic, _)) => {
                super::styled_text(tb, &(color.clone(), *bold, *italic))
            }
            None => tb.clone(),
        }
    }
}

/// The merge anchor over each grid position (§21.1.3.16 tc gridSpan / rowSpan).
fn anchors(t: &Table) -> Vec<Vec<(usize, usize)>> {
    let (rows, cols) = (t.rows.len(), t.grid.len());
    let mut out: Vec<Vec<(usize, usize)>> = (0..rows)
        .map(|r| (0..cols).map(|c| (r, c)).collect())
        .collect();
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate().take(cols) {
            if cell.h_merge == Some(true) || cell.v_merge == Some(true) {
                continue;
            }
            let rs = cell.row_span.unwrap_or(1).max(1) as usize;
            let cs = cell.grid_span.unwrap_or(1).max(1) as usize;
            for line in out.iter_mut().take(r + rs).skip(r) {
                for at in line.iter_mut().take(c + cs).skip(c) {
                    *at = (r, c);
                }
            }
        }
    }
    out
}

/// Caret geometry of the text of table cell (`row`, `col`) (its merge anchor), the cell's
/// box `[x, y, w, h]` in points from the table's top-left corner, and the turn of the text
/// in degrees; the geometry is relative to that box — turned about its centre, its width
/// and height swapped, when the text is (same layout as the drawn cell).
pub fn table_cell_text_geometry(
    pres: &Presentation,
    slide: usize,
    t: &Table,
    row: usize,
    col: usize,
    fonts: &mut FontManager,
) -> Option<(TextGeometry, [f64; 4], f64)> {
    let looks = Looks::of(pres, theme_of(pres, Level::Slide(slide)), t);
    let measure = crate::text_layout::text_geometry;
    lay_cell_text(
        pres,
        slide,
        t,
        (row, col),
        &looks,
        &edges(t),
        fonts,
        measure,
    )
}

/// What `measure` finds for the text of a cell, the cell's box and the turn of the text.
#[allow(clippy::too_many_arguments)]
fn lay_cell_text<R>(
    pres: &Presentation,
    slide: usize,
    t: &Table,
    (row, col): (usize, usize),
    looks: &Looks,
    (xs, ys): &(Vec<f64>, Vec<f64>),
    fonts: &mut FontManager,
    measure: impl FnOnce(
        &TextBody,
        &BodyProps,
        &TextStyleStack,
        [f64; 4],
        &TextEnv<'_>,
        &mut FontManager,
    ) -> R,
) -> Option<(R, [f64; 4], f64)> {
    let level = Level::Slide(slide);
    let cell = t.rows.get(row)?.cells.get(col)?;
    if col >= t.grid.len() {
        return None;
    }
    let span = cell.grid_span.unwrap_or(1).max(1) as usize;
    let rspan = cell.row_span.unwrap_or(1).max(1) as usize;
    let (x0, x1) = (xs[col], xs[(col + span).min(xs.len() - 1)]);
    let (y0, y1) = (ys[row], ys[(row + rspan).min(ys.len() - 1)]);
    let (w, h) = (x1 - x0, y1 - y0);
    let props = cell.props.clone().unwrap_or_default();
    let empty = TextBody::default();
    let theme = theme_of(pres, level);
    let tb = looks.text(cell.text.as_ref().unwrap_or(&empty), row, col);
    let bp = body_props(&tb, &props);
    let stack = table_text_stack(pres, level);
    let clr_map = clr_map_of(pres, level);
    let env = TextEnv {
        theme,
        colors: ColorContext {
            theme,
            clr_map: &clr_map,
            ph_clr: None,
        },
        slide_number: slide + 1,
        // Geometry only: link colours do not move the text.
        part: "",
        rels: &[],
        followed: &[],
        stacked: false,
        east: false,
        whole: false,
        document: pres.document,
    };
    let turn = text_turn(&bp);
    let (rect, bp) = turned_body(&bp, [0.0, 0.0, w, h], (w, h));
    let g = measure(&tb, &bp, &stack, rect, &env, fonts);
    Some((g, [x0, y0, w, h], turn))
}

/// A cell, its width, bold and italic of the table's style and the height of its text.
type Measured<'a> = (&'a TableCell, i64, (Option<bool>, Option<bool>), f64);

/// The least height of each row, points: what its text needs (§21.1.3.18 tr `h`). Text of a
/// cell over several rows counts for the last of them, with what the others leave; turned text
/// does not count (measured, layout round 18: 10 tables).
pub fn table_row_needs(
    pres: &Presentation,
    slide: usize,
    t: &Table,
    fonts: &mut FontManager,
) -> Vec<f64> {
    let mut out = vec![0.0; t.rows.len()];
    let mut merged = Vec::new();
    let looks = Looks::of(pres, theme_of(pres, Level::Slide(slide)), t);
    let at = edges(t);
    // The cell measured last: long tables repeat their cells.
    let mut last_cell: Option<Measured<'_>> = None;
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate() {
            let covered = cell.h_merge == Some(true) || cell.v_merge == Some(true);
            let turned = cell.props.as_ref().is_some_and(|p| cell_vert(p).is_some());
            if covered || turned {
                continue;
            }
            let Some(col) = t.grid.get(c) else {
                continue;
            };
            let face = looks.at(r, c).map_or((None, None), |l| (l.2, l.3));
            let again = last_cell.filter(|(old, w, f, _)| {
                *w == col.w && *f == face && cell.grid_span.unwrap_or(1) <= 1 && *old == cell
            });
            let need = if let Some((_, _, _, h)) = again {
                h
            } else {
                let measure = crate::text_layout::text_height;
                let Some((h, _, _)) =
                    lay_cell_text(pres, slide, t, (r, c), &looks, &at, fonts, measure)
                else {
                    continue;
                };
                last_cell = Some((cell, col.w, face, h));
                h
            };
            let span = cell.row_span.unwrap_or(1).max(1) as usize;
            let last = r.saturating_add(span - 1).min(t.rows.len() - 1);
            if last > r {
                merged.push((last, r, need));
            } else {
                out[r] = f64::max(out[r], need);
            }
        }
    }
    merged.sort_by_key(|m| (m.0, m.1));
    for (last, first, need) in merged {
        let above: f64 = (first..last)
            .map(|i| f64::max(t.rows[i].h as f64 / EMU_PT, out[i]))
            .sum();
        out[last] = f64::max(out[last], need - above);
    }
    out
}

/// A border candidate: the cell's own line wins over the style's.
struct Side {
    line: Line,
    own: bool,
}

fn visible(l: &Line) -> bool {
    !matches!(l.fill, None | Some(Fill::None | Fill::Group)) && l.w != Some(0)
}

/// Line `side` (0 left, 1 right, 2 top, 3 bottom) at grid position (r, c).
fn side(
    t: &Table,
    looks: &Looks,
    anchor: (usize, usize),
    at: (usize, usize),
    i: usize,
) -> Option<Side> {
    let own = |(r, c): (usize, usize)| {
        let p = t.rows.get(r)?.cells.get(c)?.props.as_ref()?;
        [&p.ln_l, &p.ln_r, &p.ln_t, &p.ln_b][i].clone()
    };
    if let Some(line) = own(at).or_else(|| own(anchor)) {
        return Some(Side { line, own: true });
    }
    let line = looks.at(at.0, at.1)?.4[i].clone()?;
    Some(Side { line, own: false })
}

/// The one line drawn between two cells: a cell's own before the style's, then the wider;
/// of two alike the one of the later cell.
fn between(a: Option<Side>, b: Option<Side>) -> Option<Line> {
    let rank = |s: &Side| {
        (
            s.own,
            if visible(&s.line) {
                s.line.w.unwrap_or(12_700)
            } else {
                -1
            },
        )
    };
    let best = match (a, b) {
        (Some(a), Some(b)) => {
            if rank(&a) > rank(&b) {
                a
            } else {
                b
            }
        }
        (a, b) => a.or(b)?,
    };
    visible(&best.line).then_some(best.line)
}

fn stroke(
    cx: &Ctx<'_>,
    l: &Line,
    (ax, ay): (f64, f64),
    (bx, by): (f64, f64),
    out: &mut Vec<Command>,
) {
    let Some(s) = make_stroke(cx, l, None, 1.0) else {
        return;
    };
    let segs = vec![
        PathSeg::M(ax as f32, ay as f32),
        PathSeg::L(bx as f32, by as f32),
    ];
    let size = ((bx - ax).abs(), (by - ay).abs());
    match line_deco(
        cx,
        l,
        None,
        &s,
        Aff::translate(ax.min(bx), ay.min(by)),
        size,
    ) {
        Some(d) => bo_render::linefmt::commands(&segs, &s, &d, 1.0, (0.0, 0.0), out),
        None => out.push(Command::Path {
            segs,
            fill: None,
            stroke: Some(s),
        }),
    }
}

/// The line at place `i` along grid line `k`: outer `None` inside a merged cell.
#[allow(clippy::option_option)] // No edge, an edge without a line, a line.
fn line_at(
    t: &Table,
    looks: &Looks,
    over: &[Vec<(usize, usize)>],
    vertical: bool,
    k: usize,
    i: usize,
) -> Option<Option<Line>> {
    // The cells before and after the grid line.
    let (count, before, after) = if vertical {
        (t.grid.len(), k.checked_sub(1).map(|c| (i, c)), (i, k))
    } else {
        (t.rows.len(), k.checked_sub(1).map(|r| (r, i)), (k, i))
    };
    let after = (k < count).then_some(after);
    let anchor = |p: Option<(usize, usize)>| p.map(|(r, c)| over[r][c]);
    if before.is_some() && anchor(before) == anchor(after) {
        return None;
    }
    let (last, first) = if vertical { (1, 0) } else { (3, 2) };
    Some(between(
        before.and_then(|p| side(t, looks, over[p.0][p.1], p, last)),
        after.and_then(|p| side(t, looks, over[p.0][p.1], p, first)),
    ))
}

/// Edges of cells no border is drawn on, `[x0, y0, x1, y1]` in points from the corner of the
/// table (View Gridlines).
pub fn table_plain_edges(pres: &Presentation, slide: usize, t: &Table) -> Vec<[f64; 4]> {
    let looks = Looks::of(pres, theme_of(pres, Level::Slide(slide)), t);
    let (rows, cols) = (t.rows.len(), t.grid.len());
    if t.rows.iter().any(|r| r.cells.len() < cols) {
        return Vec::new();
    }
    let (xs, ys) = edges(t);
    let over = anchors(t);
    let mut out = Vec::new();
    for (k, &x) in xs.iter().enumerate() {
        for i in 0..rows {
            if line_at(t, &looks, &over, true, k, i) == Some(None) {
                out.push([x, ys[i], x, ys[i + 1]]);
            }
        }
    }
    for (k, &y) in ys.iter().enumerate() {
        for i in 0..cols {
            if line_at(t, &looks, &over, false, k, i) == Some(None) {
                out.push([xs[i], y, xs[i + 1], y]);
            }
        }
    }
    out
}

/// Borders along the grid; equal neighbours are one line.
fn draw_borders(cx: &Ctx<'_>, t: &Table, looks: &Looks, out: &mut Vec<Command>) {
    let (rows, cols) = (t.rows.len(), t.grid.len());
    let (xs, ys) = edges(t);
    let over = anchors(t);
    for vertical in [true, false] {
        let (lines, along, at, pos) = if vertical {
            (cols, rows, &xs, &ys)
        } else {
            (rows, cols, &ys, &xs)
        };
        for (k, &fixed) in at.iter().enumerate().take(lines + 1) {
            let mut run: Option<(usize, Line)> = None;
            for i in 0..=along {
                let next = (i < along)
                    .then(|| line_at(t, looks, &over, vertical, k, i))
                    .flatten()
                    .flatten();
                if let Some((from, l)) = run.take_if(|(_, l)| next.as_ref() != Some(l)) {
                    let (a, b) = (pos[from], pos[i]);
                    if vertical {
                        stroke(cx, &l, (fixed, a), (fixed, b), out);
                    } else {
                        stroke(cx, &l, (a, fixed), (b, fixed), out);
                    }
                }
                if let (None, Some(l)) = (&run, next) {
                    run = Some((i, l));
                }
            }
        }
    }
}

/// The solid of a bevelled cell (§21.1.3.1 cell3D: a bevel, a light rig and a material, which is
/// `plastic` unless the file says otherwise), as the shape with the same look has it.
fn bevelled(p: &CellProps) -> Option<crate::three_d::Solid> {
    let cell = &p.extra.iter().find(|e| e.xml.local() == "cell3D")?.xml;
    let mut bevel = cell.elements().find(|e| e.local() == "bevel")?.clone();
    if bevel.attr("prst") == Some("none") {
        return None;
    }
    "a:bevelT".clone_into(&mut bevel.name);
    let mut sp3d = XmlElement::new("a:sp3d");
    let material = cell.attr("prstMaterial").unwrap_or("plastic");
    sp3d.attrs.push(("prstMaterial".into(), material.into()));
    sp3d.children.push(XmlNode::Element(bevel));
    let mut scene = XmlElement::new("a:scene3d");
    if let Some(rig) = cell.elements().find(|e| e.local() == "lightRig") {
        scene.children.push(XmlNode::Element(rig.clone()));
    }
    let extra = [scene, sp3d].map(|xml| Extra { key: 0, xml });
    crate::three_d::solid_of(&extra)
}

/// §21.1.3.13 tbl, its top-left corner at the origin.
pub(super) fn draw_table(
    cx: &Ctx<'_>,
    t: &Table,
    fonts: &mut FontManager,
    images: &mut BTreeMap<String, Vec<u8>>,
    page: &mut Vec<Command>,
) {
    let (xs, ys) = edges(t);
    let (cols, rows) = (t.grid.len(), t.rows.len());
    let size = (xs[cols], ys[rows]);
    let looks = Looks::of(cx.pres, cx.theme, t);
    let table = table_look(cx.pres, cx.theme, t.props.as_ref());
    let own = |r: usize, c: usize| t.rows[r].cells[c].props.clone().unwrap_or_default();
    let mut out = Vec::new();

    // Cells that are drawn: position, box and fill.
    let mut cells = Vec::new();
    for (r, row) in t.rows.iter().enumerate() {
        for (c, cell) in row.cells.iter().enumerate().take(cols) {
            if cell.h_merge == Some(true) || cell.v_merge == Some(true) {
                continue;
            }
            let cs = cell.grid_span.unwrap_or(1).max(1) as usize;
            let rs = cell.row_span.unwrap_or(1).max(1) as usize;
            let (w, h) = (
                xs[(c + cs).min(cols)] - xs[c],
                ys[(r + rs).min(rows)] - ys[r],
            );
            let props = own(r, c);
            let fill = props
                .fill
                .clone()
                .or_else(|| looks.at(r, c).and_then(|l| l.0.clone()));
            cells.push((r, c, w, h, props, fill));
        }
    }

    let is_paint = |f: &Fill| !matches!(f, Fill::None | Fill::Group);
    let filled = table.fill.as_ref().is_some_and(is_paint)
        || cells.iter().any(|c| c.5.as_ref().is_some_and(is_paint));
    let shadow = table.effects.iter().find_map(|e| match e {
        Effect::OuterShadow(s) => Some(s),
        _ => None,
    });
    if let (Some(s), true) = (shadow, filled) {
        draw_shadow(
            cx,
            s,
            &rect_geometry(size.0, size.1),
            Aff::ID,
            (None, None),
            &mut out,
        );
    }
    let mut paint = |f: &Fill, aff: Aff, (w, h): (f64, f64), out: &mut Vec<Command>| {
        let segs = rect_segs(aff, w, h);
        paint_fill(cx, f, None, &segs, aff, (w, h), FillMode::Norm, images, out);
    };
    if let Some(f) = &table.fill {
        paint(f, Aff::ID, size, &mut out);
    }
    for (r, c, w, h, props, fill) in &cells {
        let Some(f) = fill else { continue };
        let aff = Aff::translate(xs[*c], ys[*r]);
        let solid = bevelled(props).filter(|_| is_paint(f));
        let Some(solid) = solid else {
            paint(f, aff, (*w, *h), &mut out);
            continue;
        };
        let geom = rect_geometry(*w, *h);
        let (behind, over, _) = draw_solid(cx, &solid, &geom, aff, (*w, *h), Some((f, None)), None);
        out.extend(behind);
        // A plain colour is part of the solid.
        if !matches!(f, Fill::Solid(_)) {
            paint(f, aff, (*w, *h), &mut out);
        }
        out.extend(over);
    }
    draw_borders(cx, t, &looks, &mut out);
    for (r, c, w, h, props, _) in &cells {
        let (x, y) = (xs[*c], ys[*r]);
        // §21.1.3.11 lnTlToBr, §21.1.3.6 lnBlToTr.
        for e in &props.extra {
            let ends = match e.xml.local() {
                "lnTlToBr" => ((x, y), (x + w, y + h)),
                "lnBlToTr" => ((x, y + h), (x + w, y)),
                _ => continue,
            };
            let l = parse_line(&e.xml);
            if visible(&l) {
                stroke(cx, &l, ends.0, ends.1, &mut out);
            }
        }
    }

    let env = TextEnv {
        theme: cx.theme,
        colors: cx.colors(None),
        slide_number: cx.slide_number,
        part: cx.part,
        rels: cx.rels,
        followed: &cx.opts.followed,
        stacked: false,
        east: false,
        whole: false,
        document: cx.pres.document,
    };
    let stack = table_text_stack(cx.pres, cx.level);
    for (r, c, w, h, props, _) in &cells {
        let Some(tb) = &t.rows[*r].cells[*c].text else {
            continue;
        };
        let tb = looks.text(tb, *r, *c);
        let bp = body_props(&tb, props);
        let at = Aff::translate(xs[*c], ys[*r]);
        let aff = at.then_turn(text_turn(&bp), (*w, *h));
        let (rect, bp) = turned_body(&bp, [0.0, 0.0, *w, *h], (*w, *h));
        let mut cmds = Vec::new();
        draw_text(&tb, &bp, &stack, rect, &env, fonts, &mut cmds);
        bullet_pictures(cx, &mut cmds, images);
        wrap_transform(aff, cmds, &mut out);
    }
    if let Some(rf) = crate::shape_fx::reflection_in(&table.effects) {
        crate::shape_fx::draw_reflection(&rf, [0.0, 0.0, size.0, size.1], &out, page);
    }
    page.append(&mut out);
}

/// The runs of an equation (§22.1.2.87 r) without a colour of their own in `color`.
fn colored_zone(el: &mut XmlElement, color: &Color) {
    let is_run = el.name == "m:r";
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            if is_run && e.name == "a:rPr" {
                let mut p = bo_drawingml::text::parse_rpr(e);
                if p.fill.is_none() {
                    p.fill = Some(Fill::Solid(color.clone()));
                    *e = bo_drawingml::text::write_rpr(&p, "a:rPr");
                }
                return;
            }
            colored_zone(e, color);
        }
    }
    if is_run {
        let p = RunProps {
            fill: Some(Fill::Solid(color.clone())),
            ..RunProps::default()
        };
        let p = bo_drawingml::text::write_rpr(&p, "a:rPr");
        let text = |c: &XmlNode| matches!(c, XmlNode::Element(e) if e.name == "m:t");
        let at = el.children.iter().position(text).unwrap_or(0);
        el.children.insert(at, XmlNode::Element(p));
    }
}

/// Apply a table style's text colour / bold / italic (tcTxStyle) to runs that
/// do not set them; an equation takes the colour.
pub(super) fn styled_text(
    tb: &TextBody,
    (color, bold, italic): &(Option<Color>, Option<bool>, Option<bool>),
) -> TextBody {
    let apply = |p: &mut RunProps| {
        if p.fill.is_none() {
            if let Some(c) = color {
                p.fill = Some(Fill::Solid(c.clone()));
            }
        }
        if p.b.is_none() {
            p.b = *bold;
        }
        if p.i.is_none() {
            p.i = *italic;
        }
    };
    let mut out = tb.clone();
    for para in &mut out.paragraphs {
        for r in &mut para.runs {
            match r {
                TextRun::Run { props, .. }
                | TextRun::Break { props }
                | TextRun::Field { props, .. } => apply(props),
                TextRun::Other(el) if el.local() == "m" => {
                    if let Some(c) = color {
                        colored_zone(el, c);
                    }
                }
                TextRun::Other(_) => {}
            }
        }
        if let Some(p) = &mut para.end_props {
            apply(p);
        }
    }
    out
}
