//! Equations typed in place on slides (`docs/parity/BACKLOG.md` CORE-MATH-010, ADR-0015): a caret
//! inside an Office Math zone (ECMA-376 Part 1, §22.1.2.77 oMath) of a box, with the keys and the
//! structures documents have. The tree and what a key does to it are `bo_math::edit`; here is where
//! the zone stands in the deck, on the slide and in the history. A box is a shape or a table cell.

use std::borrow::Cow;

use bo_math::edit::{self as me, Deleted, MathPos};
use bo_math::Node;
use bo_model::slide::{GraphicContent, Presentation, Shape, ShapeNode};
use serde::{Deserialize, Serialize};

use super::equation::{self, Content, Place};
use super::geom::{find, place_slide, BoxR, Placed};
use super::{
    apply_box, build, cell_geometry, cell_shape, cmd_delete, insert_top, next_shape_id, node_clone,
    ops, refit_shapes, rich, single, slide_size, table, table_cmds, table_of, Outcome,
    SlideCommand, SlideEditResult, SlideEditor, SlideSel,
};
use crate::edit::MathSection;
use crate::math_edit::{hit_slot, lossless, MathMotion, Zone, MATH_UNSUPPORTED};
use crate::{equation as eq, Engine, EngineError};

/// Kind of a typing step ([`super::Txn`]) in an equation.
const TYPING: u8 = 9;
/// Distance in points at which a click still hits an equation.
const NEAR: f64 = 2.0;

/// The caret inside an equation of the current slide.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Caret {
    /// The text it stands in.
    at: Place,
    /// Which equation of the box, from 0.
    index: usize,
    /// Position inside it.
    pos: MathPos,
    /// The structure before `pos` is selected (the first Backspace on a structure).
    selected: bool,
    /// What is typed is ordinary text or math; `None`: as the text at the caret.
    text: Option<bool>,
}

/// The caret as a host keeps it that has the equations but no session of slides
/// (`sheet::math_cmd`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CaretState {
    /// Which equation of the box.
    index: usize,
    /// `[structure index, slot index]` per level.
    path: Vec<[usize; 2]>,
    offset: usize,
    #[serde(default)]
    selected: bool,
    /// What is typed was said to be ordinary text or math.
    #[serde(default)]
    text: Option<bool>,
}

impl Engine {
    /// Puts the math caret of the slide into box `id` as `c` says.
    pub(crate) fn place_math(&mut self, id: u32, c: Option<&CaretState>, latex: bool) {
        self.math_latex = latex;
        self.slides.math = c.map(|c| Caret {
            at: Place { id, cell: None },
            index: c.index,
            pos: MathPos::new(
                c.path
                    .iter()
                    .map(|&[item, slot]| me::Step { item, slot })
                    .collect(),
                c.offset,
            ),
            selected: c.selected,
            text: c.text,
        });
    }

    /// The math caret of the slide.
    pub(crate) fn math_state(&self) -> Option<CaretState> {
        self.slides.math.as_ref().map(|m| CaretState {
            index: m.index,
            path: m.pos.path.iter().map(|s| [s.item, s.slot]).collect(),
            offset: m.pos.offset,
            selected: m.selected,
            text: m.text,
        })
    }
}

/// Commands of the math caret; the names are those of the JSON.
#[allow(clippy::enum_variant_names)]
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum MathCommand {
    /// Put the caret into an equation: the one at the point, else equation `index` of the box.
    MathEnter {
        /// Shape id (default: the box being edited, else the selected one).
        #[serde(default)]
        id: Option<u32>,
        #[serde(default)]
        index: usize,
        /// At its end rather than its start.
        #[serde(default)]
        end: bool,
        /// A point of the slide; without an equation there nothing happens.
        #[serde(default)]
        at: Option<[f64; 2]>,
    },
    /// An empty equation with the caret in it.
    MathNew,
    MathMove {
        motion: MathMotion,
    },
    MathInsert {
        text: String,
    },
    MathDelete {
        #[serde(default)]
        back: bool,
    },
    /// Build up the linear text before the caret.
    MathAutobuild,
    /// Insert a structure of a gallery.
    MathStructure {
        id: String,
    },
    /// A gallery with its pictures (`structures`; read-only).
    MathStructures {
        gallery: String,
    },
    /// What is typed next is ordinary text.
    MathText {
        on: bool,
    },
    /// The linear form is LaTeX rather than UnicodeMath.
    MathLatex {
        on: bool,
    },
    /// Linear or built-up form of the equation, or of all of the deck.
    MathFormat {
        linear: bool,
        #[serde(default)]
        all: bool,
    },
}

/// The math caret as reported to the host (`math` of a result), in points of the slide.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlideMath {
    /// Shape id of the box.
    pub id: u32,
    /// The table cell `[row, col]` it stands in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<[usize; 2]>,
    /// Which equation of the box.
    pub index: usize,
    /// Slot path: `[structure index, slot index]` per level.
    pub path: Vec<[usize; 2]>,
    /// Offset in the slot.
    pub offset: usize,
    /// A structure is selected.
    pub selected: bool,
    /// What is typed is ordinary text.
    pub text: bool,
    /// The equation is shown in the linear form.
    pub linear: bool,
    /// Caret line `[x1, y1, x2, y2]`.
    pub caret: [f64; 4],
    /// The selected structure.
    pub rects: Vec<BoxR>,
    /// The whole equation.
    pub zone: BoxR,
    /// Empty slots.
    pub placeholders: Vec<BoxR>,
}

type Deck<'a> = (
    &'a mut SlideEditor,
    &'a mut Presentation,
    &'a mut Outcome,
    &'a mut bo_text::FontManager,
);

/// The shape whose text `at` is; for a table cell a shape with its text.
pub(super) fn text_at<'a>(
    pres: &'a Presentation,
    slide: usize,
    placed: &[Placed],
    at: Place,
) -> Option<Cow<'a, Shape>> {
    match (
        ops::node_at(pres, slide, &find(placed, at.id)?.path)?,
        at.cell,
    ) {
        (ShapeNode::Shape(s), None) => Some(Cow::Borrowed(s)),
        (ShapeNode::Frame(f), Some(rc)) => match &f.content {
            GraphicContent::Table(t) => Some(Cow::Owned(cell_shape(t, rc))),
            GraphicContent::Other(_) => None,
        },
        _ => None,
    }
}

/// Equation `index` of a box: its tree and its zone.
fn read(pres: &Presentation, slide: usize, at: Place, index: usize) -> Option<(Vec<Node>, Zone)> {
    let placed = place_slide(pres, slide);
    let s = text_at(pres, slide, &placed, at)?;
    let xml = equation::zone_xml(&s, index)?;
    Some((bo_math::from_omml(&xml)?, Zone::of(&xml)))
}

/// An equation as laid out: its slots, and its origin in the box of the text.
struct Laid {
    geo: bo_layout::EquationGeometry,
    nodes: Vec<Node>,
    b: BoxR,
    x: f64,
    base: f64,
}

impl Laid {
    fn slide(&self, x: f32, y: f32) -> (f64, f64) {
        self.b.to_slide(
            self.x + f64::from(x) - self.b.w / 2.0,
            self.base + f64::from(y) - self.b.h / 2.0,
        )
    }

    /// A box given by its left, right, top and bottom edges.
    fn rect(&self, [x0, x1, t, b]: [f32; 4]) -> BoxR {
        let (cx, cy) = self.slide(f32::midpoint(x0, x1), f32::midpoint(t, b));
        BoxR {
            cx,
            cy,
            w: f64::from(x1 - x0).max(0.5),
            h: f64::from(b - t).max(0.5),
            rot: self.b.rot,
        }
    }

    /// A point of the slide from the origin of the equation.
    #[allow(clippy::cast_possible_truncation)]
    fn local(&self, x: f64, y: f64) -> (f32, f32) {
        let (lx, ly) = self.b.to_local(x, y);
        (
            (lx + self.b.w / 2.0 - self.x) as f32,
            (ly + self.b.h / 2.0 - self.base) as f32,
        )
    }
}

/// Lays out the text of box `place` and in it equation `index`.
#[allow(clippy::cast_possible_truncation)]
fn lay(
    pres: &Presentation,
    slide: usize,
    place: Place,
    index: usize,
    fonts: &mut bo_text::FontManager,
) -> Option<Laid> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, place.id)?;
    let s = text_at(pres, slide, &placed, place)?;
    let s: &Shape = &s;
    let (g, b) = if let Some(rc) = place.cell {
        cell_geometry(
            pres,
            slide,
            &p.b,
            &table_of(pres, slide, place.id)?,
            rc,
            fonts,
        )?
    } else {
        let b = rich::text_box(pres, slide, p, ops::node_at(pres, slide, &p.path)?);
        (rich::geometry(pres, slide, s, &b, fonts)?, b)
    };
    let xml = equation::zone_xml(s, index)?;
    let nodes = bo_math::from_omml(&xml)?;
    // Zones that cannot be read are not laid out either.
    let nth = (0..index)
        .filter(|i| equation::zone_xml(s, *i).is_some_and(|x| bo_math::from_omml(&x).is_some()))
        .count();
    let at = *g.maths.get(nth)?;
    // The slots are counted in the tree as it is written.
    let geo = bo_layout::layout_equation_slots(
        &Zone::of(&xml).xml(&nodes),
        at.size as f32,
        fonts,
        at.face,
    )?;
    Some(Laid {
        geo,
        nodes,
        b,
        x: at.x,
        base: at.baseline,
    })
}

/// The caret as the host draws it.
pub(super) fn state(
    ed: &SlideEditor,
    pres: &Presentation,
    fonts: &mut bo_text::FontManager,
) -> Option<SlideMath> {
    let m = ed.math.as_ref()?;
    let l = lay(pres, ed.sel.slide, m.at, m.index, fonts)?;
    let pos = me::clamp(&l.nodes, &m.pos);
    let slot = l.geo.slots.get(me::slot_index(&l.nodes, &pos.path)?)?;
    let x = slot
        .stops
        .get(pos.offset)
        .or(slot.stops.last())
        .copied()
        .unwrap_or(slot.x);
    let ((x1, y1), (x2, y2)) = (l.slide(x, slot.top), l.slide(x, slot.bottom));
    let chosen = me::structure_before(&l.nodes, &pos)
        .filter(|_| m.selected)
        .and_then(|i| slot.items.get(i));
    Some(SlideMath {
        id: m.at.id,
        cell: m.at.cell.map(|(r, c)| [r, c]),
        index: m.index,
        path: pos.path.iter().map(|s| [s.item, s.slot]).collect(),
        offset: pos.offset,
        selected: chosen.is_some(),
        text: m.text.unwrap_or_else(|| me::is_text(&l.nodes, &pos)),
        linear: eq::is_linear(&l.nodes),
        caret: [x1, y1, x2, y2],
        rects: chosen.map(|b| l.rect(*b)).into_iter().collect(),
        zone: l.rect([0.0, l.geo.w, -l.geo.asc, l.geo.desc]),
        placeholders: l
            .geo
            .slots
            .iter()
            .filter(|s| s.stops.len() == 1)
            .map(|s| l.rect([s.x, s.x + s.w, s.top, s.bottom]))
            .collect(),
    })
}

/// Puts the caret into equation `index` of a box.
fn enter(ed: &mut SlideEditor, at: Place, index: usize, pos: MathPos) {
    if let Some(t) = ed.undo.last_mut() {
        // What is typed after a move is a step of its own.
        t.typing = None;
    }
    ed.sel.ids = vec![at.id];
    ed.text = None;
    ed.table = at.cell.map(|rc| one_cell(at.id, rc));
    ed.math = Some(Caret {
        at,
        index,
        pos,
        selected: false,
        text: None,
    });
}

/// The selection of one cell of table `id`.
fn one_cell(id: u32, (r, c): (usize, usize)) -> table::TableSel {
    table::TableSel {
        id,
        r0: r,
        c0: c,
        r1: r,
        c1: c,
    }
}

/// Writes the edited tree as the equation of the caret.
fn write(
    (ed, pres, out, fonts): Deck<'_>,
    m: &Caret,
    zone: &Zone,
    mut nodes: Vec<Node>,
    pos: &MathPos,
    typed: bool,
) {
    me::normalize(&mut nodes);
    let xml = zone.xml(&nodes);
    let key = typed.then_some((ed.sel.slide, m.at.id, TYPING));
    ed.mutate_as(pres, out, key, |tx, sel| {
        equation::put(tx, sel, m.at, m.index, &xml)?;
        fit(tx, sel.slide, m.at, fonts)
    });
    if out.error.is_none() {
        // The caret in the tree as it reads back.
        let back = bo_math::from_omml(&xml).unwrap_or_default();
        ed.math = Some(Caret {
            pos: me::clamp(&back, pos),
            selected: false,
            ..m.clone()
        });
    }
}

/// Fits a box to its text; one that holds nothing but an equation and does not wrap also gets its
/// width, the left edge in place. The row of a table cell gets its height.
pub(super) fn fit(
    tx: &mut ops::Tx<'_>,
    slide: usize,
    Place { id, cell }: Place,
    fonts: &mut bo_text::FontManager,
) -> super::R<()> {
    if cell.is_some() {
        return table_cmds::fit_rows(tx, slide, id, fonts);
    }
    refit_shapes(tx, slide, &[id], fonts)?;
    let placed = place_slide(tx.pres, slide);
    let Some(p) = find(&placed, id) else {
        return Ok(());
    };
    let mut n = node_clone(tx.pres, slide, &p.path)?;
    let ShapeNode::Shape(s) = &n else {
        return Ok(());
    };
    let own = s.text.as_ref().map(|t| &t.body_pr);
    let shrinks = own.is_some_and(|b| {
        b.wrap.as_deref() == Some("none")
            && matches!(b.autofit, Some(bo_model::slide::Autofit::Shape))
            && b.vert.as_deref().is_none_or(|v| v == "horz")
    });
    let only = equation::zone_xml(s, 0).is_some()
        && s.text.as_ref().is_some_and(|t| t.text().trim().is_empty());
    if !shrinks || !only {
        return Ok(());
    }
    let b = rich::text_box(tx.pres, slide, p, &n);
    let Some(g) = rich::geometry(tx.pres, slide, s, &b, fonts) else {
        return Ok(());
    };
    let text_w = g
        .lines
        .iter()
        .map(|l| l.right - l.xs.first().copied().unwrap_or(l.right))
        .fold(0.0, f64::max);
    // §21.1.2.1.1 bodyPr: 0.1 in when not said.
    let inset = |v: Option<i64>| v.unwrap_or(91_440) as f64 / 12_700.0;
    let insets = own.map_or(0.0, |b| inset(b.l_ins) + inset(b.r_ins));
    let w = (text_w + insets).max(equation::MIN_BOX.0);
    if (w - p.b.w).abs() < 0.05 {
        return Ok(());
    }
    let (cx, cy) = p.b.to_slide((w - p.b.w) / 2.0, 0.0);
    apply_box(tx.pres, slide, &mut n, p, &BoxR { cx, cy, w, ..p.b });
    tx.replace_node(slide, &p.path, n)?;
    Ok(())
}

/// `insertEquation` and `mathNew`: into the text being edited or of the selected shape, else a box
/// of its own. Returns the box and which of its equations is the new one.
pub(super) fn insert(
    (ed, pres, out, fonts): Deck<'_>,
    content: Content<'_>,
    rect: Option<super::Rect>,
) -> Option<(Place, usize)> {
    let (w, h) = equation::size(content, fonts);
    let caret = ed.text.filter(|_| rect.is_none());
    let whole = |id| Place { id, cell: None };
    let target = caret
        .map(|t| Place {
            id: t.id,
            cell: t.cell,
        })
        .or(single(&ed.sel.ids).map(whole))
        .filter(|_| rect.is_none());
    let range = caret.map(|t| (t.start.min(t.end), t.start.max(t.end)));
    if let (Some(t), Some((at, _))) = (&mut ed.text, range) {
        (t.start, t.end) = (at, at);
    }
    let mut new = None;
    ed.mutate(pres, out, |tx, sel| {
        if let Some(at) = target {
            if let Some(index) = equation::cmd_insert(tx, sel, at, range, content)? {
                new = Some((at, index));
                if at.cell.is_some() {
                    return table_cmds::fit_rows(tx, sel.slide, at.id, fonts);
                }
                return refit_shapes(tx, sel.slide, &[at.id], fonts);
            }
        }
        let r = equation::place(slide_size(tx.pres), rect, w, h);
        let id = next_shape_id(tx.pres, sel.slide);
        new = Some((whole(id), 0));
        let n = equation::node(id, content, [r.x, r.y, r.w, r.h])?;
        insert_top(tx, sel, Some(n))
    });
    new.filter(|_| out.error.is_none())
}

impl SlideEditor {
    /// Keeps the math caret valid for the deck (undo and redo change the equation under it).
    pub(super) fn math_clamp(&mut self, pres: &Presentation) {
        let Some(m) = self.math.take() else { return };
        self.math = read(pres, self.sel.slide, m.at, m.index).map(|(nodes, _)| {
            let pos = me::clamp(&nodes, &m.pos);
            Caret {
                selected: m.selected && me::structure_before(&nodes, &pos).is_some(),
                pos,
                ..m
            }
        });
    }

    /// Takes the caret out of its equation. An empty one goes, and its box when that holds nothing
    /// else.
    pub(super) fn math_leave(
        &mut self,
        pres: &mut Presentation,
        out: &mut Outcome,
        fonts: &mut bo_text::FontManager,
    ) -> Option<(Place, usize)> {
        let m = self.math.take()?;
        let slide = self.sel.slide;
        let (nodes, _) = read(pres, slide, m.at, m.index)?;
        if me::slot_len(&nodes) > 0 {
            return Some((m.at, m.index));
        }
        let placed = place_slide(pres, slide);
        let s = text_at(pres, slide, &placed, m.at)?;
        let empty = m.at.cell.is_none()
            && s.text.as_ref().is_none_or(|t| t.text().trim().is_empty())
            && equation::zone_xml(&s, 1).is_none()
            && s.nv.placeholder.is_none();
        let key = Some((slide, m.at.id, TYPING));
        let was = std::mem::take(&mut self.sel.ids);
        self.mutate_as(pres, out, key, |tx, sel| {
            if empty {
                sel.ids = vec![m.at.id];
                return cmd_delete(tx, sel);
            }
            equation::remove(tx, sel, m.at, m.index)?;
            refit_shapes(tx, sel.slide, &[m.at.id], fonts)
        });
        self.sel.ids = was;
        if empty {
            self.sel.ids.retain(|i| *i != m.at.id);
        }
        None
    }
}

fn autobuild(nodes: &mut Vec<Node>, pos: &MathPos, latex: bool) -> Option<MathPos> {
    if latex {
        me::autobuild_latex(nodes, pos)
    } else {
        me::autobuild(nodes, pos)
    }
}

/// Leaves by a key: into the text beside the equation, when its box has some or is a table cell.
fn leave_by_key((ed, pres, out, fonts): Deck<'_>) {
    let Some((at, index)) = ed.math.as_ref().map(|m| (m.at, m.index)) else {
        return;
    };
    let placed = place_slide(pres, ed.sel.slide);
    // An equation takes no place in the text: before and after it is the same offset.
    let text = text_at(pres, ed.sel.slide, &placed, at);
    let offset = text.map_or(0, |s| equation::offset_of(&s, index));
    // An empty equation goes and with it its box; a table cell stays.
    if ed.math_leave(pres, out, fonts).is_none() && at.cell.is_none() {
        return;
    }
    let Some(s) = text_at(pres, ed.sel.slide, &placed, at) else {
        return;
    };
    if at.cell.is_some() || s.text.as_ref().is_some_and(|t| !t.text().trim().is_empty()) {
        ed.text = Some(rich::TextSel {
            id: at.id,
            start: offset,
            end: offset,
            cell: at.cell,
        });
    }
}

/// Every text of a slide that may hold equations.
fn texts(pres: &Presentation, slide: usize, placed: &[Placed], out: &mut Vec<Place>) {
    for p in placed {
        match ops::node_at(pres, slide, &p.path) {
            Some(ShapeNode::Shape(_)) => out.push(Place {
                id: p.id,
                cell: None,
            }),
            Some(ShapeNode::Frame(f)) => {
                if let GraphicContent::Table(t) = &f.content {
                    out.extend(table::anchors(t).into_iter().map(|(r, c, _, _)| Place {
                        id: p.id,
                        cell: Some((r, c)),
                    }));
                }
            }
            _ => {}
        }
        texts(pres, slide, &p.children, out);
    }
}

/// Finds the equation a command without a caret means.
pub(super) fn target(ed: &SlideEditor, id: Option<u32>) -> Option<Place> {
    let math = ed.math.as_ref().map(|m| m.at);
    let text = ed.text.map(|t| Place {
        id: t.id,
        cell: t.cell,
    });
    let here = math.or(text).filter(|p| id.is_none_or(|id| id == p.id));
    here.or(id
        .or(single(&ed.sel.ids))
        .map(|id| Place { id, cell: None }))
}

/// The cell of table `id` under a point of the slide.
fn cell_under(
    pres: &Presentation,
    slide: usize,
    placed: &[Placed],
    id: u32,
    [x, y]: [f64; 2],
) -> Option<(usize, usize)> {
    let t = table_of(pres, slide, id)?;
    let b = find(placed, id)?.b;
    let (lx, ly) = b.to_local(x, y);
    let (r, c) = table::cell_at(&t, lx + b.w / 2.0, ly + b.h / 2.0)?;
    Some(table::anchor_of(&t, r, c))
}

fn enter_command(
    (ed, pres, _, fonts): Deck<'_>,
    id: Option<u32>,
    index: usize,
    end: bool,
    at: Option<[f64; 2]>,
) -> Result<(), &'static str> {
    let slide = ed.sel.slide;
    let Some(mut place) = target(ed, id) else {
        return Ok(());
    };
    let placed = place_slide(pres, slide);
    if let Some(rc) = at.and_then(|at| cell_under(pres, slide, &placed, place.id, at)) {
        place.cell = Some(rc);
    }
    let Some(s) = text_at(pres, slide, &placed, place) else {
        return Ok(());
    };
    let count = equation::count(&s);
    let (index, pos) = if let Some([x, y]) = at {
        // With nothing else in the box a click beside the equation means it too.
        let only = count == 1 && s.text.as_ref().is_some_and(|t| t.text().trim().is_empty());
        let hit = (0..count).find_map(|i| {
            let l = lay(pres, slide, place, i, fonts)?;
            let (lx, ly) = l.local(x, y);
            let (fx, fy) = (f64::from(lx), f64::from(ly));
            let inside = fx >= -NEAR
                && fx <= f64::from(l.geo.w) + NEAR
                && fy >= -f64::from(l.geo.asc) - NEAR
                && fy <= f64::from(l.geo.desc) + NEAR;
            (inside || only).then(|| (i, hit_slot(&l.geo, &l.nodes, lx, ly)))
        });
        let Some(hit) = hit else { return Ok(()) };
        hit
    } else {
        let Some((nodes, _)) = read(pres, slide, place, index) else {
            return Ok(());
        };
        (index, me::zone_end(&nodes, end))
    };
    if !equation::zone_xml(&s, index).is_some_and(|x| lossless(&x)) {
        return Err(MATH_UNSUPPORTED);
    }
    enter(ed, place, index, pos);
    Ok(())
}

/// Linear or built-up form of one equation or of all of the deck.
fn format((ed, pres, out, fonts): Deck<'_>, linear: bool, all: bool, latex: bool) {
    let here = ed.sel.slide;
    // A master view shows a slide of its own.
    let slides = if all && !ed.in_any_master_view() {
        0..pres.slides.len()
    } else {
        here..here + 1
    };
    let one = ed.math.as_ref().filter(|_| !all).map(|m| m.index);
    let mut changes = Vec::new();
    for slide in slides {
        let placed = place_slide(pres, slide);
        let mut places = Vec::new();
        if all {
            texts(pres, slide, &placed, &mut places);
        } else {
            places.extend(target(ed, None));
        }
        for at in places {
            let Some(s) = text_at(pres, slide, &placed, at) else {
                continue;
            };
            for i in (0..equation::count(&s)).filter(|i| one.is_none_or(|o| o == *i)) {
                let xml = equation::zone_xml(&s, i);
                if let Some(x) = xml.and_then(|x| eq::reformat(&x, linear, latex)) {
                    changes.push((slide, at, i, x));
                }
            }
        }
    }
    if changes.is_empty() {
        return;
    }
    ed.mutate(pres, out, |tx, _| {
        for (slide, at, i, xml) in &changes {
            let on = SlideSel {
                slide: *slide,
                ids: Vec::new(),
            };
            equation::put(tx, &on, *at, *i, xml)?;
            fit(tx, *slide, *at, fonts)?;
        }
        Ok(())
    });
    if let Some(m) = &mut ed.math {
        if let Some((nodes, _)) = read(pres, here, m.at, m.index) {
            m.pos = me::zone_end(&nodes, true);
            m.selected = false;
        }
    }
}

/// Runs a command that needs the caret; `m` is where it is.
fn at_caret(
    (ed, pres, out, fonts): Deck<'_>,
    m: &Caret,
    latex: bool,
    cmd: &MathCommand,
) -> Option<()> {
    let (mut nodes, zone) = read(pres, ed.sel.slide, m.at, m.index)?;
    let mut pos = me::clamp(&nodes, &m.pos);
    // Typing and structures replace a selected structure.
    let replaces = matches!(
        cmd,
        MathCommand::MathInsert { .. } | MathCommand::MathStructure { .. }
    );
    if m.selected && replaces {
        pos = me::delete_selected(&mut nodes, &pos).unwrap_or(pos);
    }
    match cmd {
        MathCommand::MathMove { motion } => {
            let next = match motion {
                MathMotion::Left => me::left(&nodes, &pos),
                MathMotion::Right => me::right(&nodes, &pos),
                MathMotion::Home => Some(me::zone_end(&nodes, false)),
                MathMotion::End => Some(me::zone_end(&nodes, true)),
                MathMotion::Next => Some(me::tab(&nodes, &pos, false)),
                MathMotion::Prev => Some(me::tab(&nodes, &pos, true)),
                MathMotion::Exit => {
                    ed.math_leave(pres, out, fonts);
                    return Some(());
                }
            };
            match next {
                Some(p) => enter(ed, m.at, m.index, p),
                None => leave_by_key((ed, pres, out, fonts)),
            }
        }
        MathCommand::MathInsert { text } => {
            if text == " " && m.text != Some(true) {
                // A space builds up the linear text before it.
                if let Some(p) = autobuild(&mut nodes, &pos, latex) {
                    write((ed, pres, out, fonts), m, &zone, nodes, &p, false);
                    return Some(());
                }
            }
            let insert = if latex {
                me::insert_styled
            } else {
                me::insert_typed
            };
            let p = insert(&mut nodes, &pos, text, m.text)?;
            let typed = text.chars().count() == 1 && text != " " && !m.selected;
            write((ed, pres, out, fonts), m, &zone, nodes, &p, typed);
        }
        MathCommand::MathStructure { id } => {
            let new = crate::equation_structures::find(id)?;
            let p = me::insert_nodes(&mut nodes, &pos, new)?;
            write((ed, pres, out, fonts), m, &zone, nodes, &p, false);
        }
        MathCommand::MathAutobuild => {
            let p = autobuild(&mut nodes, &pos, latex)?;
            write((ed, pres, out, fonts), m, &zone, nodes, &p, false);
        }
        MathCommand::MathDelete { .. } if m.selected => {
            let p = me::delete_selected(&mut nodes, &pos)?;
            write((ed, pres, out, fonts), m, &zone, nodes, &p, false);
        }
        MathCommand::MathDelete { back } => match me::delete(&mut nodes, &pos, *back)? {
            Deleted::Char(p) => write((ed, pres, out, fonts), m, &zone, nodes, &p, true),
            Deleted::Select(p) => {
                enter(ed, m.at, m.index, p);
                if let Some(c) = &mut ed.math {
                    c.selected = true;
                }
            }
            Deleted::Outside => leave_by_key((ed, pres, out, fonts)),
        },
        MathCommand::MathText { on } => {
            if let Some(c) = &mut ed.math {
                c.text = Some(*on);
            }
        }
        _ => {}
    }
    Some(())
}

fn act(deck: Deck<'_>, latex: bool, cmd: &MathCommand) -> Result<(), &'static str> {
    let (ed, pres, out, fonts) = deck;
    match cmd {
        MathCommand::MathEnter { id, index, end, at } => {
            // Another equation is meant: an empty one left for it goes.
            if at.is_some() || id.is_some() {
                let was = ed.math.clone();
                enter_command((ed, pres, out, fonts), *id, *index, *end, *at)?;
                if let (Some(old), Some(new)) = (was, ed.math.clone()) {
                    if old.at != new.at {
                        let ids = ed.sel.ids.clone();
                        ed.math = Some(old);
                        ed.math_leave(pres, out, fonts);
                        ed.sel.ids = ids;
                        ed.math = Some(new);
                    }
                }
                return Ok(());
            }
            return enter_command((ed, pres, out, fonts), None, *index, *end, None);
        }
        MathCommand::MathNew => {
            ed.math_leave(pres, out, fonts);
            if let Some((at, index)) = insert((ed, pres, out, fonts), Content::Blank, None) {
                enter(ed, at, index, MathPos::default());
                if let Some(t) = ed.undo.last_mut() {
                    // With what is typed into it first, one step.
                    t.typing = Some((ed.sel.slide, at.id, TYPING));
                }
            }
            return Ok(());
        }
        MathCommand::MathFormat { linear, all } => {
            format((ed, pres, out, fonts), *linear, *all, latex);
            return Ok(());
        }
        _ => {}
    }
    let inserts = matches!(
        cmd,
        MathCommand::MathInsert { .. } | MathCommand::MathStructure { .. }
    );
    if ed.math.is_none() && inserts {
        // From the ribbon without a caret: at the end of the equation of the box, else a new one.
        if ed.text.is_none() {
            enter_command((ed, pres, out, fonts), None, 0, true, None)?;
        }
        if ed.math.is_none() {
            act((ed, pres, out, fonts), latex, &MathCommand::MathNew)?;
        }
    }
    if let Some(m) = ed.math.clone() {
        let _ = at_caret((ed, pres, out, fonts), &m, latex, cmd);
    }
    Ok(())
}

impl Engine {
    /// Runs a command of the math caret; `None` for other commands.
    pub(super) fn slide_math_json(&mut self, json: &str) -> Option<crate::Result<String>> {
        #[derive(Deserialize)]
        struct Name<'a> {
            #[serde(borrow)]
            cmd: std::borrow::Cow<'a, str>,
        }
        if !json.contains("\"math") {
            return None;
        }
        let name: Name<'_> = serde_json::from_str(json).ok()?;
        if !name.cmd.starts_with("math") {
            return None;
        }
        let r = match serde_json::from_str(json) {
            Ok(c) => self.slide_math(&c),
            Err(e) => Err(EngineError::BadCommand(e.to_string())),
        };
        Some(r.map(|r| serde_json::to_string(&r).unwrap_or_default()))
    }

    fn slide_math(&mut self, cmd: &MathCommand) -> crate::Result<SlideEditResult> {
        match cmd {
            MathCommand::MathStructures { gallery } => {
                let list: Vec<MathSection> = self.math_structures(gallery);
                let mut r = self.slide_command(SlideCommand::State)?;
                r.structures = Some(list);
                return Ok(r);
            }
            MathCommand::MathLatex { on } => {
                self.math_latex = *on;
                return self.slide_command(SlideCommand::State);
            }
            _ => {}
        }
        // New part names of a collaborating replica never clash with another's.
        let _salt = build::salt_names(
            self.slide_collab
                .as_ref()
                .map(|c| build::salt_of(c.client_id())),
        );
        let latex = self.math_latex;
        let mut out = Outcome::default();
        {
            let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
            let ed = &mut self.slides;
            let fonts = &mut self.fonts;
            ed.clamp(pres);
            let mark = ed.history_mark();
            if ed.read_only {
                ed.math = None;
                out.error = Some(crate::security::READ_ONLY.into());
            } else if let Err(code) = act((ed, pres, &mut out, fonts), latex, cmd) {
                out.error = Some(code.into());
            }
            ed.fit_sync(pres, &mut out, fonts);
            ed.master_sync(pres, &mut out, mark, false);
            ed.zoom_sync(pres, &mut out, mark, false, fonts);
            ed.clamp(pres);
        }
        let mut r = self.finish_slide_command(out)?;
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }
}
