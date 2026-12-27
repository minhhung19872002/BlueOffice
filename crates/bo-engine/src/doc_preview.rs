//! Live preview of BlueDoc's Shape Format and Picture Format galleries: the picture of the
//! object at the selection after some commands, without changing the document.
//!
//! `{"cmd":"drawingPreview","steps":[{…command…},…]}` answers `{"drawingPreview":
//! {"page","x","y","w","h","svg"}|null}`: the part of the page around the object as an SVG
//! picture (points of the page), which the view lays over the page.
//!
//! The object alone is laid out in a document of its own (same theme, styles and media, same
//! place on a page of the same size) before and after the steps; on a copy of the real page the
//! items of the first are replaced by those of the second. The text keeps its lines: how it
//! wraps does not change while a gallery is open.
//!
//! `{"cmd":"textWarpPreviews"}` answers `{"textWarps": [{"name","d"}]}`: the drawings of the
//! Transform gallery.

use crate::Engine;
use bo_layout::{Layer, Line, LineSource, Page, PageItem};
use bo_model::{Anchor, Block, Emu, Image, Paragraph, RunContent, Twips, Wrap};
use bo_render::ImageSource;
use serde_json::{json, Value};

/// Most commands of one preview.
const MAX_STEPS: usize = 12;
/// Room kept around the object for soft edges, glows and shadows, points.
const PAD: f32 = 24.0;
/// Pixels per point of the SVG picture's own size (the view scales it).
const PX_PER_PT: f32 = 2.0;
/// Items of the same object laid out twice are this close, points.
const NEAR: f32 = 0.2;

/// Box of an item on its page: left, top, right, bottom.
fn bounds(it: &PageItem) -> [f32; 4] {
    match it {
        PageItem::Rect { x, y, w, h, .. } => [*x, *y, x + w, y + h],
        PageItem::Rule { x1, y1, x2, y2, .. } => {
            [x1.min(*x2), y1.min(*y2), x1.max(*x2), y1.max(*y2)]
        }
        PageItem::Image {
            x,
            y,
            w,
            h,
            rotation,
            ..
        } => {
            // A turned picture stays inside the circle about its centre.
            let r = if *rotation == 0.0 {
                [w / 2.0, h / 2.0]
            } else {
                [w.hypot(*h) / 2.0; 2]
            };
            let (cx, cy) = (x + w / 2.0, y + h / 2.0);
            [cx - r[0], cy - r[1], cx + r[0], cy + r[1]]
        }
        PageItem::Shape {
            x, y, w, h, paths, ..
        } => {
            use bo_layout::PathCmd as P;
            let mut b = [*x, *y, x + w, y + h];
            let mut add = |px: f32, py: f32| {
                b = [
                    b[0].min(x + px),
                    b[1].min(y + py),
                    b[2].max(x + px),
                    b[3].max(y + py),
                ];
            };
            for s in paths.iter().flat_map(|p| &p.segs) {
                match *s {
                    P::M(px, py) | P::L(px, py) => add(px, py),
                    P::Q(a, b, px, py) => {
                        add(a, b);
                        add(px, py);
                    }
                    P::C(a, b, c, d, px, py) => {
                        add(a, b);
                        add(c, d);
                        add(px, py);
                    }
                    P::Z => {}
                }
            }
            b
        }
    }
}

/// `b` is `a` laid out again on its own.
fn same_item(a: &PageItem, b: &PageItem) -> bool {
    let kind = match (a, b) {
        (PageItem::Image { media: m, .. }, PageItem::Image { media: n, .. }) => m == n,
        (PageItem::Shape { paths: p, .. }, PageItem::Shape { paths: q, .. }) => p.len() == q.len(),
        (PageItem::Rect { color: c, .. }, PageItem::Rect { color: d, .. })
        | (PageItem::Rule { color: c, .. }, PageItem::Rule { color: d, .. }) => c == d,
        _ => false,
    };
    kind && bounds(a)
        .iter()
        .zip(bounds(b))
        .all(|(p, q)| (p - q).abs() < NEAR)
}

fn join(a: Option<[f32; 4]>, b: [f32; 4]) -> [f32; 4] {
    match a {
        None => b,
        Some(a) => [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ],
    }
}

/// Paint order of an item: layer, stacking order and whether it is a body picture.
fn order_of(it: &PageItem) -> Option<(Layer, u32, bool)> {
    match it {
        PageItem::Image { layer, z, body, .. } => Some((*layer, *z, *body)),
        PageItem::Shape { layer, z, .. } => Some((*layer, *z, true)),
        _ => None,
    }
}

fn set_order(it: &mut PageItem, order: (Layer, u32, bool)) {
    match it {
        PageItem::Image { layer, z, body, .. } => (*layer, *z, *body) = order,
        PageItem::Shape { layer, z, .. } => (*layer, *z) = (order.0, order.1),
        PageItem::Rect { .. } | PageItem::Rule { .. } => {}
    }
}

/// Lines of the object's own text in the document that holds it alone.
fn own_lines(page: &Page) -> impl Iterator<Item = &Line> {
    page.lines
        .iter()
        .filter(|l| matches!(l.source, LineSource::TextBox { .. }))
}

struct Chain<'a, A, B>(&'a A, &'a B);

impl<A: ImageSource, B: ImageSource> ImageSource for Chain<'_, A, B> {
    fn image(&self, id: &str) -> Option<&[u8]> {
        self.0.image(id).or_else(|| self.1.image(id))
    }
}

impl Engine {
    /// Runs `drawingPreview`; `None`: another command.
    pub(crate) fn doc_preview_command(&mut self, v: &Value) -> Option<String> {
        match v.get("cmd").and_then(Value::as_str) {
            Some("drawingPreview") => {}
            // Text Effects › Transform: a drawing of each warp (120 × 72 units).
            Some("textWarpPreviews") => {
                let warps = crate::slide_edit::effects::warp_previews();
                return Some(json!({ "textWarps": warps }).to_string());
            }
            _ => return None,
        }
        let steps = v.get("steps").and_then(Value::as_array);
        let shown = steps.and_then(|s| self.drawing_preview(s));
        Some(json!({ "drawingPreview": shown }).to_string())
    }

    fn drawing_preview(&mut self, steps: &[Value]) -> Option<Value> {
        if steps.is_empty() || steps.len() > MAX_STEPS || self.sec.read_only {
            return None;
        }
        let s = self.session.as_ref()?;
        let img = s.tools_object()?;
        let (para, at) = s.tools_object_position()?;
        let (pi, [x, y, ..]) = self.object_frame(para, at)?;
        let size = {
            let p = self.layout()?.pages.get(pi)?;
            (p.width, p.height)
        };
        let doc = alone(self.document()?, img, (x, y), size);
        let mut lone = Engine::new();
        // The fonts are lent to the other engine and come back whatever happens in it.
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        let pages = lone.preview_pages(doc, steps);
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        let (before, after) = pages?;
        let page = self.layout()?.pages.get(pi)?;

        let mut region = None;
        let mut items: Vec<PageItem> = Vec::with_capacity(page.items.len());
        let mut gone: Vec<&PageItem> = before.items.iter().collect();
        let mut place = None;
        for it in &page.items {
            if let Some(k) = gone.iter().position(|g| same_item(it, g)) {
                gone.remove(k);
                region = Some(join(region, bounds(it)));
                if place.is_none() {
                    place = Some((items.len(), order_of(it)));
                }
            } else {
                items.push(it.clone());
            }
        }
        let (index, order) = place?;
        let new = after.items.iter().cloned().map(|mut it| {
            if let Some(o) = order {
                set_order(&mut it, o);
            }
            it
        });
        for it in &after.items {
            region = Some(join(region, bounds(it)));
        }
        items.splice(index..index, new);
        let [l, t, r, b] = region?;
        let (l, t) = ((l - PAD).max(0.0), (t - PAD).max(0.0));
        let (r, b) = ((r + PAD).min(size.0), (b + PAD).min(size.1));
        if r <= l || b <= t {
            return None;
        }
        let mine = |l: &Line| {
            matches!(l.source, LineSource::TextBox { para: p, at: a, .. }
                if p as usize == para && a as usize == at)
        };
        let mut lines: Vec<Line> = page
            .lines
            .iter()
            .filter(|ln| !mine(ln))
            // Lines far above and below only make the picture larger.
            .filter(|ln| {
                ln.rotation.is_some() || (ln.top < b + PAD && ln.top + ln.height > t - PAD)
            })
            .cloned()
            .collect();
        lines.extend(own_lines(&after).cloned());
        let shown = Page {
            items,
            lines,
            ..page.clone()
        };
        let list = bo_render::build_page_list(&shown, &self.fonts);
        let images = (lone.image_source(), self.image_source());
        let (w, h) = (r - l, b - t);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = (w * PX_PER_PT).ceil().max(1.0) as u32;
        let svg = crate::slide_export::svg::region_svg(
            &list,
            &self.fonts,
            &Chain(&images.0, &images.1),
            [l, t, w, h],
            px,
        );
        Some(json!({ "page": pi, "x": l, "y": t, "w": w, "h": h, "svg": svg }))
    }

    /// The page of `doc` before and after the steps, its only object being selected.
    fn preview_pages(&mut self, doc: bo_model::Document, steps: &[Value]) -> Option<(Page, Page)> {
        self.load(doc, "preview.docx").ok()?;
        let before = self.layout()?.pages.first()?.clone();
        let s = self.session.as_mut()?;
        let sel = s.drawing_selection(0, 0)?;
        s.set_selection(sel);
        for step in steps {
            let answer = self.command_json(&step.to_string()).ok()?;
            let answer: Value = serde_json::from_str(&answer).ok()?;
            if answer.get("error").is_some_and(|e| !e.is_null()) {
                return None;
            }
        }
        Some((before, self.layout()?.pages.first()?.clone()))
    }
}

/// `img` alone in a document like `main`, at (`x`, `y`) of a page of the given size.
pub(crate) fn alone(
    main: &bo_model::Document,
    mut img: Image,
    (x, y): (f32, f32),
    size: (f32, f32),
) -> bo_model::Document {
    let old = img.anchor.take().unwrap_or_default();
    img.anchor = Some(Anchor {
        h_relative: "page".into(),
        v_relative: "page".into(),
        h_align: None,
        v_align: None,
        x: Emu::from_pt(x),
        y: Emu::from_pt(y),
        wrap: Wrap::None,
        behind: false,
        ..old
    });
    let mut p = Paragraph::default();
    p.runs.push(bo_model::Run {
        content: vec![RunContent::Image(Box::new(img))],
        ..bo_model::Run::default()
    });
    let mut doc = crate::textbox::box_doc(main, vec![Block::Paragraph(p)]);
    doc.design = main.design.clone();
    doc.source.clone_from(&main.source);
    let page = &mut doc.sections[0].page;
    (page.width, page.height) = (Twips::from_pt(size.0), Twips::from_pt(size.1));
    doc
}
