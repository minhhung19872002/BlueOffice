//! BlueDoc round 29 (docs/ui/REPORT.md "Vòng 29"): the window side of the Symbol dialog
//! (Insert › Symbol › More Symbols… opens it; the recently used symbols, with their fonts,
//! are shared with the ribbon's Symbol gallery; AutoCorrect… opens the AutoCorrect dialog
//! with the symbol in "With").
use super::DocWindow;
use crate::doc_forms::DocFormKind;
use serde_json::json;

#[cfg(test)]
#[path = "doc_r29_tests.rs"]
mod tests;

/// Round-29 state of the window.
#[derive(Default)]
pub(super) struct R29 {
    /// Fonts of recently used symbols that are not in the normal text font (symbol fonts).
    pub(super) fonts: Vec<(char, String)>,
    /// Shape › Edit Points, while on.
    pub(super) points: Option<Box<EditPoints>>,
    /// Insert Table › Remember dimensions for new tables: columns, rows.
    pub(super) table_dims: Option<(i32, i32)>,
}

/// What a press in Edit Points grabbed.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Grab {
    /// Anchor `k`.
    Point(usize),
    /// Control point `side` (0 incoming, 1 outgoing) of anchor `k`.
    Handle(usize, usize),
}

/// Shape › Edit Points (round 29): the selected shape's outline as an editable path in its
/// own coordinates (§20.1.9.15 path `w` / `h`), baked from the preset the first time it is
/// changed, as the reference turns a shape into a freeform.
pub(super) struct EditPoints {
    geom: bo_model::slide::CustomGeometry,
    path: bo_drawingml::freeform::EditPath,
    /// Path space size.
    pw: f64,
    ph: f64,
    /// Chosen anchor (its control points shown).
    sel: Option<usize>,
    drag: Option<Grab>,
    /// The path changed since the press (written on release).
    moved: bool,
    /// Where the context menu was asked for: (point, segment and parameter).
    menu_at: (Option<usize>, Option<(usize, f64)>),
}

/// Edit Points ink: the path, the anchors (black squares) and control points (white
/// squares on grey stalks), measured on the reference's edit points at 125 %.
const PATH_RED: bo_render::Rgba = bo_render::Rgba(0xc0, 0x00, 0x00, 255);
const ANCHOR: bo_render::Rgba = bo_render::Rgba(0, 0, 0, 255);
const STALK: bo_render::Rgba = bo_render::Rgba(0x80, 0x80, 0x80, 255);
const WHITE: bo_render::Rgba = bo_render::Rgba(255, 255, 255, 255);

impl DocWindow {
    /// Insert › Symbol › More Symbols…: the Symbol dialog.
    pub(super) fn r29_open_symbol(&mut self) -> bool {
        self.menu = None;
        self.symbol_grid = None;
        let mut c = self.form_context();
        c.fonts = self.view.font_list().into_iter().map(|f| f.name).collect();
        let recent: Vec<serde_json::Value> = self
            .recent_symbols
            .iter()
            .map(|ch| {
                let font = self
                    .r29
                    .fonts
                    .iter()
                    .find(|(x, _)| x == ch)
                    .map_or("", |(_, f)| f.as_str());
                json!({ "c": ch.to_string(), "font": font })
            })
            .collect();
        c.extra["r29"] = json!({ "recent": recent });
        let f = crate::doc_forms::open(DocFormKind::Symbol29, &self.strings, &c);
        self.r3.form = Some(f);
        self.relayout_pending = true;
        true
    }

    /// Round-29 commands; `None` when `id` is not one.
    pub(super) fn r29_action(&mut self, id: &str) -> Option<bool> {
        if id == "r29.symbolDialog" {
            return Some(self.r29_open_symbol());
        }
        if id == "r29.setDefaultShape" || id == "r29.setDefaultTextBox" {
            self.menu = None;
            let tb = id.ends_with("TextBox");
            return Some(self.r3_run(vec![json!({ "cmd": "shapeSetDefault", "textBox": tb })]));
        }
        // Insert › Table › Insert Table… by name (scripted captures, keyboard customisation).
        if id == "r29.insertTableDialog" {
            return Some(self.r11_insert_table_dialog());
        }
        if let Some(rest) = id.strip_prefix("r29.tableDims:") {
            let mut it = rest.split(':').filter_map(|v| v.parse::<i32>().ok());
            self.r29.table_dims = it.next().zip(it.next());
            return Some(false);
        }
        if id == "references.crossReference" {
            return Some(self.r29_cross_reference());
        }
        if let Some(label) = id.strip_prefix("r29.newLabel:") {
            if let Some(f) = self.r3.form.as_mut() {
                f.r29_add_caption_label(label);
            }
            return Some(true);
        }
        if id == "r29.editPoints" {
            return Some(self.r29_edit_points());
        }
        if id.starts_with("r29.pt.") {
            return self.r29_points_action(id);
        }
        // A symbol inserted from the dialog: first of the recently used ones.
        if let Some(rest) = id.strip_prefix("r29.recent:") {
            let (hex, font) = rest.split_once(':').unwrap_or((rest, ""));
            let c = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)?;
            self.recent_symbols.retain(|x| *x != c);
            self.recent_symbols.insert(0, c);
            self.recent_symbols.truncate(20);
            self.r29.fonts.retain(|(x, _)| *x != c);
            if !font.is_empty() {
                self.r29.fonts.push((c, font.to_owned()));
            }
            return Some(true);
        }
        // AutoCorrect…: the AutoCorrect dialog over the Symbol dialog, the symbol in "With".
        if let Some(hex) = id.strip_prefix("r29.autocorrect:") {
            let c = u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)?;
            self.r8_open_autocorrect();
            if let Some(d) = self.r8.autocorrect.as_mut() {
                d.prefill_with(&c.to_string());
            }
            return Some(true);
        }
        None
    }

    /// A symbol picked in the ribbon's gallery: typed, in its symbol font when it came from
    /// one through the dialog.
    pub(super) fn r29_insert_gallery(&mut self, c: char) -> bool {
        let font = self
            .r29
            .fonts
            .iter()
            .find(|(x, _)| *x == c)
            .map(|f| f.1.clone());
        match font {
            Some(font) => self.r3_run(vec![
                json!({ "cmd": "insertText", "text": c.to_string() }),
                json!({ "cmd": "move", "motion": "left", "extend": true }),
                json!({ "cmd": "formatText", "format": { "kind": "font", "name": font } }),
                json!({ "cmd": "move", "motion": "right" }),
            ]),
            None => self.view.handle(crate::Input::Text(c.to_string())),
        }
    }

    /// Shape › Edit Points: on for the selected shape (`false` when no shape is selected).
    pub(super) fn r29_edit_points(&mut self) -> bool {
        use bo_drawingml::freeform::{editable, EditPath};
        use bo_model::slide::{Geometry, Guide};
        self.menu = None;
        let Some(img) = self
            .view
            .engine()
            .session()
            .and_then(bo_edit::Session::tools_shape)
        else {
            return false;
        };
        let Some(sh) = img.shape.as_deref() else {
            return false;
        };
        let (w, h) = (img.width.0.max(1), img.height.0.max(1));
        let geom = match sh.style.as_deref().and_then(|s| s.cust_geom.as_deref()) {
            Some(xml) => {
                let doc = format!(
                    "<w xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">{xml}</w>"
                );
                let root = bo_drawingml::dom::parse(doc.as_bytes(), "custGeom").ok();
                root.as_ref()
                    .and_then(|r| r.elements().next())
                    .map(|el| Geometry::Custom(bo_drawingml::props::parse_cust_geom(el)))
            }
            None => Some(Geometry::Preset {
                name: sh.preset.clone(),
                av: sh
                    .adjust
                    .iter()
                    .map(|(n, v)| Guide {
                        name: n.clone(),
                        fmla: format!("val {v}"),
                    })
                    .collect(),
            }),
        };
        let geom = editable(geom.as_ref(), w, h);
        let Some(first) = geom.paths.first() else {
            return false;
        };
        let Some(path) = EditPath::parse(first) else {
            return false;
        };
        #[allow(clippy::cast_precision_loss)]
        let (pw, ph) = (
            first.w.unwrap_or(w).max(1) as f64,
            first.h.unwrap_or(h).max(1) as f64,
        );
        self.r29.points = Some(Box::new(EditPoints {
            geom,
            path,
            pw,
            ph,
            sel: None,
            drag: None,
            moved: false,
            menu_at: (None, None),
        }));
        true
    }

    /// Window rectangle of the selected shape and the view's pixels per point.
    fn r29_shape_rect(&self) -> Option<[f32; 4]> {
        let (page, f, _) = self.view.engine().selected_frame()?;
        let slot = self.view.slots().into_iter().find(|s| s.index == page)?;
        let s = self.view.scale();
        #[allow(clippy::cast_precision_loss)]
        Some([
            slot.x as f32 + f[0] * s,
            slot.y as f32 + f[1] * s,
            f[2] * s,
            f[3] * s,
        ])
    }

    /// Path point → window point.
    fn r29_to_win(&self, pt: (f64, f64)) -> Option<(f32, f32)> {
        let e = self.r29.points.as_ref()?;
        let r = self.r29_shape_rect()?;
        #[allow(clippy::cast_possible_truncation)]
        Some((
            r[0] + (pt.0 / e.pw) as f32 * r[2],
            r[1] + (pt.1 / e.ph) as f32 * r[3],
        ))
    }

    /// Window point → path point.
    fn r29_to_path(&self, x: f32, y: f32) -> Option<(f64, f64)> {
        let e = self.r29.points.as_ref()?;
        let r = self.r29_shape_rect()?;
        Some((
            f64::from((x - r[0]) / r[2].max(1.0)) * e.pw,
            f64::from((y - r[1]) / r[3].max(1.0)) * e.ph,
        ))
    }

    /// What is under window point (x, y): a control point of the chosen anchor, an anchor.
    fn r29_grab_at(&self, x: f32, y: f32) -> Option<Grab> {
        let e = self.r29.points.as_ref()?;
        let tol = 5.0 * self.scale;
        let near = |p: (f64, f64)| {
            self.r29_to_win(p)
                .is_some_and(|(wx, wy)| (wx - x).abs() <= tol && (wy - y).abs() <= tol)
        };
        if let Some(k) = e.sel {
            for (side, h) in e.path.handles(k).iter().enumerate() {
                if h.is_some_and(near) {
                    return Some(Grab::Handle(k, side));
                }
            }
        }
        (0..e.path.point_count())
            .find(|k| e.path.point(*k).is_some_and(near))
            .map(Grab::Point)
    }

    /// Write the edited outline to the shape (one undo step).
    fn r29_commit(&mut self) -> bool {
        let Some(e) = self.r29.points.as_mut() else {
            return false;
        };
        let Some(like) = e.geom.paths.first().cloned() else {
            return false;
        };
        let new = e.path.write(&like);
        e.geom.paths[0] = new;
        let mut xml = String::new();
        bo_drawingml::dom::write_element(&bo_drawingml::props::write_cust_geom(&e.geom), &mut xml);
        self.r3_run(vec![json!({ "cmd": "shapeGeometry", "xml": xml })])
    }

    /// Input while Edit Points is on; `None` lets it through.
    pub(super) fn r29_input(&mut self, input: &crate::Input) -> Option<bool> {
        use crate::{Input, Key};
        self.r29.points.as_ref()?;
        match *input {
            Input::Press { x, y, .. } => {
                if let Some(g) = self.r29_grab_at(x, y) {
                    let e = self.r29.points.as_mut()?;
                    if let Grab::Point(k) = g {
                        e.sel = Some(k);
                    }
                    e.drag = Some(g);
                    e.moved = false;
                    return Some(true);
                }
                // A press on the outline adds a point there and drags it (the reference).
                let (px, py) = self.r29_to_path(x, y)?;
                let r = self.r29_shape_rect()?;
                let e = self.r29.points.as_mut()?;
                let per_px = e.pw / f64::from(r[2].max(1.0));
                if let Some((j, t, d)) = e.path.nearest_segment(px, py) {
                    if d <= per_px * 4.0 * f64::from(self.scale) {
                        if let Some(k) = e.path.insert_point(j, t) {
                            e.sel = Some(k);
                            e.drag = Some(Grab::Point(k));
                            e.moved = true;
                            return Some(true);
                        }
                    }
                }
                // Elsewhere: Edit Points ends, the press goes on.
                self.r29.points = None;
                None
            }
            Input::Drag { x, y } => {
                let drag = self.r29.points.as_ref()?.drag?;
                let (px, py) = self.r29_to_path(x, y)?;
                let e = self.r29.points.as_mut()?;
                let ok = match drag {
                    Grab::Point(k) => e.path.move_point(k, px, py),
                    Grab::Handle(k, side) => e.path.move_handle(k, side, px, py),
                };
                e.moved |= ok;
                Some(true)
            }
            Input::Release { .. } => {
                let e = self.r29.points.as_mut()?;
                let moved = e.drag.take().is_some() && e.moved;
                e.moved = false;
                if moved {
                    self.r29_commit();
                }
                Some(true)
            }
            Input::Key(Key::Escape, _) => {
                self.r29.points = None;
                Some(true)
            }
            Input::Key(Key::Delete | Key::Backspace, _) => {
                let e = self.r29.points.as_mut()?;
                let k = e.sel?;
                if e.path.point_count() > 2 && e.path.delete_point(k) {
                    e.sel = None;
                    self.r29_commit();
                }
                Some(true)
            }
            Input::Context { x, y } => {
                let grab = self.r29_grab_at(x, y);
                let (px, py) = self.r29_to_path(x, y)?;
                let r = self.r29_shape_rect()?;
                let e = self.r29.points.as_mut()?;
                let per_px = e.pw / f64::from(r[2].max(1.0));
                let seg = e
                    .path
                    .nearest_segment(px, py)
                    .filter(|s| s.2 <= per_px * 4.0 * f64::from(self.scale))
                    .map(|s| (s.0, s.1));
                let point = match grab {
                    Some(Grab::Point(k) | Grab::Handle(k, _)) => Some(k),
                    None => None,
                };
                if point.is_some() {
                    e.sel = point;
                }
                e.menu_at = (point, seg);
                self.r10.pointer = (x, y);
                self.r29_points_menu(x, y);
                Some(true)
            }
            Input::Move { .. } | Input::Wheel(_) | Input::Blink | Input::Tick => None,
            _ => None,
        }
    }

    /// The Edit Points context menu: on an anchor or a segment, as the reference's.
    fn r29_points_menu(&mut self, x: f32, y: f32) {
        use super::{Choice, Menu, MenuItem};
        use bo_drawingml::freeform::PointKind;
        let Some(e) = self.r29.points.as_ref() else {
            return;
        };
        let (point, seg) = e.menu_at;
        let t = |w: &Self, k: &str, en: &str| w.r28_t(k, en).replace('&', "");
        let closed = e.path.subs.iter().all(|s| s.closed);
        let mut rows: Vec<(String, &str, bool, bool)> = Vec::new();
        if let Some(k) = point {
            let kind = e.path.kind(k);
            rows.push((
                t(self, "doc29.addPoint", "Add Point"),
                "r29.pt.add",
                seg.is_some(),
                false,
            ));
            rows.push((
                t(self, "doc29.deletePoint", "Delete Point"),
                "r29.pt.delete",
                true,
                false,
            ));
            rows.push(if closed {
                (
                    t(self, "doc29.openPath", "Open Path"),
                    "r29.pt.open",
                    true,
                    false,
                )
            } else {
                (
                    t(self, "doc29.closePath", "Close Path"),
                    "r29.pt.close",
                    true,
                    false,
                )
            });
            rows.push((
                t(self, "doc29.smoothPoint", "Smooth Point"),
                "r29.pt.smooth",
                true,
                kind == PointKind::Symmetric,
            ));
            rows.push((
                t(self, "doc29.straightPoint", "Straight Point"),
                "r29.pt.straight",
                true,
                kind == PointKind::Smooth,
            ));
            rows.push((
                t(self, "doc29.cornerPoint", "Corner Point"),
                "r29.pt.corner",
                true,
                kind == PointKind::Corner,
            ));
        } else if let Some((j, _)) = seg {
            let curved = e.path.is_curved(j);
            rows.push((
                t(self, "doc29.addPoint", "Add Point"),
                "r29.pt.add",
                true,
                false,
            ));
            rows.push((
                t(self, "doc29.deleteSegment", "Delete Segment"),
                "r29.pt.delseg",
                true,
                false,
            ));
            rows.push(if closed {
                (
                    t(self, "doc29.openPath", "Open Path"),
                    "r29.pt.open",
                    true,
                    false,
                )
            } else {
                (
                    t(self, "doc29.closePath", "Close Path"),
                    "r29.pt.close",
                    true,
                    false,
                )
            });
            rows.push((
                t(self, "doc29.straightSegment", "Straight Segment"),
                "r29.pt.straightSeg",
                true,
                !curved,
            ));
            rows.push((
                t(self, "doc29.curvedSegment", "Curved Segment"),
                "r29.pt.curvedSeg",
                true,
                curved,
            ));
        }
        rows.push((
            t(self, "doc29.exitEditPoints", "Exit Edit Points"),
            "r29.pt.exit",
            true,
            false,
        ));
        let items = rows
            .into_iter()
            .map(|(label, id, on, checked)| MenuItem {
                label,
                choice: Choice::Command(id.to_owned()),
                checked,
                dim: !on,
            })
            .collect();
        self.menu = Some(Menu::open(items, [x, y, 1.0, 0.0], self.size, self.scale));
    }

    /// The Edit Points menu commands.
    fn r29_points_action(&mut self, id: &str) -> Option<bool> {
        use bo_drawingml::freeform::{PointKind, Span};
        self.menu = None;
        if id == "r29.pt.exit" {
            self.r29.points = None;
            return Some(true);
        }
        let e = self.r29.points.as_mut()?;
        let (point, seg) = e.menu_at;
        let changed = match id {
            "r29.pt.add" => match seg {
                Some((j, t)) => e.path.insert_point(j, t).map(|k| e.sel = Some(k)).is_some(),
                None => false,
            },
            "r29.pt.delete" => {
                point.is_some_and(|k| e.path.point_count() > 2 && e.path.delete_point(k))
            }
            "r29.pt.smooth" => point.is_some_and(|k| e.path.set_kind(k, PointKind::Symmetric)),
            "r29.pt.straight" => point.is_some_and(|k| e.path.set_kind(k, PointKind::Smooth)),
            "r29.pt.corner" => point.is_some_and(|k| e.path.set_kind(k, PointKind::Corner)),
            "r29.pt.straightSeg" => seg.is_some_and(|(j, _)| e.path.set_curved(j, false)),
            "r29.pt.curvedSeg" => seg.is_some_and(|(j, _)| e.path.set_curved(j, true)),
            "r29.pt.close" => {
                let mut any = false;
                for s in &mut e.path.subs {
                    if !s.closed && s.pts.len() > 2 {
                        s.segs.push(Span::Line);
                        s.closed = true;
                        any = true;
                    }
                }
                any
            }
            "r29.pt.open" | "r29.pt.delseg" => {
                // Open the closed subpath at the anchor (its two ends meet there) or by
                // removing the segment.
                let at = match (id, point, seg) {
                    ("r29.pt.open", Some(k), _) => locate(&e.path, k).map(|(s, i)| (s, i, true)),
                    (_, _, Some((j, _))) => locate_seg(&e.path, j).map(|(s, i)| (s, i + 1, false)),
                    _ => None,
                };
                match at {
                    Some((si, i, split)) => {
                        let s = &mut e.path.subs[si];
                        if s.closed && s.pts.len() > 1 {
                            let n = s.pts.len();
                            s.pts.rotate_left(i % n);
                            s.segs.rotate_left(i % n);
                            if split {
                                let first = s.pts[0];
                                s.pts.push(first);
                            } else {
                                s.segs.pop();
                            }
                            s.closed = false;
                            true
                        } else {
                            false
                        }
                    }
                    None => false,
                }
            }
            _ => return None,
        };
        if changed {
            self.r29_commit();
        }
        Some(true)
    }

    /// Draw the outline being edited: the path in red, anchors and the chosen anchor's
    /// control points.
    pub(super) fn r29_paint(&self, p: &mut dyn crate::Painter) {
        use bo_drawingml::geom::Seg;
        use bo_render::PathSeg;
        let Some(e) = self.r29.points.as_ref() else {
            return;
        };
        let w = |pt: (f64, f64)| self.r29_to_win(pt);
        let mut segs = Vec::new();
        for s in e.path.segs() {
            match s {
                Seg::Move(x, y) => {
                    if let Some((a, b)) = w((x, y)) {
                        segs.push(PathSeg::M(a, b));
                    }
                }
                Seg::Line(x, y) => {
                    if let Some((a, b)) = w((x, y)) {
                        segs.push(PathSeg::L(a, b));
                    }
                }
                Seg::Cubic(a, b, c, d, x, y) => {
                    if let (Some(p1), Some(p2), Some(p3)) = (w((a, b)), w((c, d)), w((x, y))) {
                        segs.push(PathSeg::C(p1.0, p1.1, p2.0, p2.1, p3.0, p3.1));
                    }
                }
                Seg::Quad(a, b, x, y) => {
                    if let (Some(p1), Some(p2)) = (w((a, b)), w((x, y))) {
                        segs.push(PathSeg::Q(p1.0, p1.1, p2.0, p2.1));
                    }
                }
                Seg::Close => segs.push(PathSeg::Z),
            }
        }
        p.path(&segs, None, Some((PATH_RED, self.scale.max(1.0))));
        let half = (3.5 * self.scale).round();
        for k in 0..e.path.point_count() {
            let Some((x, y)) = e.path.point(k).and_then(w) else {
                continue;
            };
            p.fill_rect(x - half, y - half, 2.0 * half, 2.0 * half, ANCHOR);
            if e.sel == Some(k) {
                p.fill_rect(
                    x - half + 1.0,
                    y - half + 1.0,
                    2.0 * half - 2.0,
                    2.0 * half - 2.0,
                    WHITE,
                );
                for h in e.path.handles(k).into_iter().flatten() {
                    let Some((hx, hy)) = w(h) else { continue };
                    p.path(
                        &[PathSeg::M(x, y), PathSeg::L(hx, hy)],
                        None,
                        Some((STALK, 1.0)),
                    );
                    p.fill_rect(hx - half, hy - half, 2.0 * half, 2.0 * half, STALK);
                    p.fill_rect(
                        hx - half + 1.0,
                        hy - half + 1.0,
                        2.0 * half - 2.0,
                        2.0 * half - 2.0,
                        WHITE,
                    );
                }
            }
        }
    }

    /// Font of a recently used symbol drawn in the ribbon's gallery.
    pub(super) fn r29_symbol_fonts(&self) -> Vec<(char, String)> {
        self.r29.fonts.clone()
    }
}

/// (subpath, index) of anchor `k`.
fn locate(p: &bo_drawingml::freeform::EditPath, k: usize) -> Option<(usize, usize)> {
    let mut k = k;
    for (si, s) in p.subs.iter().enumerate() {
        if k < s.pts.len() {
            return Some((si, k));
        }
        k -= s.pts.len();
    }
    None
}

/// (subpath, index) of segment `j`.
fn locate_seg(p: &bo_drawingml::freeform::EditPath, j: usize) -> Option<(usize, usize)> {
    let mut j = j;
    for (si, s) in p.subs.iter().enumerate() {
        if j < s.segs.len() {
            return Some((si, j));
        }
        j -= s.segs.len();
    }
    None
}
impl DocWindow {
    /// The selection is a shape (not a picture): its mini toolbar is Style, Fill, Outline.
    pub(super) fn r29_shape_selected(&self) -> bool {
        self.view
            .engine()
            .session()
            .and_then(bo_edit::Session::tools_shape)
            .is_some_and(|i| i.shape.is_some())
    }
}

impl DocWindow {
    /// Review › Word Count: the reference's dialog — the selection's counts when there is
    /// one, else the document's, with and without text boxes and notes, and the lines of
    /// the layout.
    pub(super) fn r29_word_count(&mut self) -> bool {
        use bo_engine::word_count::WordCountCommand;
        self.menu = None;
        let mut c = self.form_context();
        let mut counts = |notes: bool| {
            self.view
                .engine_for_export()
                .doc_word_count(&WordCountCommand::WordCount { notes })
                .ok()
                .and_then(|r| r.word_count)
        };
        let (with, without) = (counts(true), counts(false));
        let pick = |i: &Option<bo_engine::word_count::WordCountInfo>| {
            i.as_ref().map_or(json!([0, 0, 0, 0]), |i| {
                let c = i.selection.as_ref().unwrap_or(&i.document);
                json!([c.words, c.chars, c.chars_with_spaces, c.paragraphs])
            })
        };
        let lines = self.view.engine().layout().map_or(0, |l| {
            l.pages
                .iter()
                .flat_map(|p| p.lines.iter())
                .filter(|l| matches!(l.source, bo_layout::LineSource::Body(_)))
                .count()
        });
        c.extra["r29"] = json!({
            "wc": {
                "pages": with.as_ref().map_or(1, |i| i.pages),
                "lines": lines,
                "with": pick(&with),
                "without": pick(&without),
            }
        });
        let f = crate::doc_forms::open(DocFormKind::WordCount29, &self.strings, &c);
        self.r3.form = Some(f);
        self.relayout_pending = true;
        true
    }
}
impl DocWindow {
    /// Remembered Insert Table size for the dialog.
    pub(super) fn r29_table_extra(&self) -> serde_json::Value {
        match self.r29.table_dims {
            Some((c, r)) => json!({ "r29": { "table": [c, r] } }),
            None => json!({}),
        }
    }
}
impl DocWindow {
    /// References › Cross-reference: the dialog with the document's headings (Heading 1–9
    /// paragraphs) besides its bookmarks and captions.
    pub(super) fn r29_cross_reference(&mut self) -> bool {
        self.menu = None;
        let mut c = self.form_context();
        let mut heads = Vec::new();
        if let Some(s) = self.view.engine().session() {
            let doc = s.doc();
            for (id, path) in bo_model::index::body_paragraphs(doc).iter().enumerate() {
                let Some(p) = bo_model::index::para_at(doc, path) else {
                    continue;
                };
                let heading = p
                    .props
                    .style
                    .as_deref()
                    .is_some_and(|st| st.to_ascii_lowercase().starts_with("heading"));
                if heading {
                    let text = s.para_text(id).unwrap_or_default();
                    if !text.trim().is_empty() {
                        heads.push(json!([id, text.trim()]));
                    }
                }
            }
        }
        c.extra["r29"] = json!({ "headings": heads });
        let f = crate::doc_forms::open(DocFormKind::CrossRef, &self.strings, &c);
        self.r3.form = Some(f);
        self.relayout_pending = true;
        true
    }
}
