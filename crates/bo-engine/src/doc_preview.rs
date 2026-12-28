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
//! `{"cmd":"objectPicture"}` (Save as Picture) answers `{"objectPicture": {"data","ext"}|null}`: the
//! file of a picture nothing was done to, else a PNG of the object with a clear background.
//!
//! `{"cmd":"pastePreview","paste":{"cmd":"paste",…}}` answers a `drawingPreview` of the whole page
//! with the caret after that paste, for documents of up to [`MAX_PASTE_PAGES`] pages.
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
/// A longer document is not laid out again to show a paste.
const MAX_PASTE_PAGES: usize = 40;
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
            Some("objectPicture") => {
                return Some(json!({ "objectPicture": self.object_picture() }).to_string());
            }
            Some("pastePreview") => {
                let shown = v.get("paste").and_then(|p| self.paste_preview(p));
                return Some(json!({ "drawingPreview": shown }).to_string());
            }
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

    /// The page the caret is on after `paste`, which only runs in a copy of the document.
    fn paste_preview(&mut self, paste: &Value) -> Option<Value> {
        if self.sec.read_only
            || paste.get("cmd").and_then(Value::as_str) != Some("paste")
            || self.hf.is_some()
            || self.note.is_some()
            || self.layout()?.pages.len() > MAX_PASTE_PAGES
        {
            return None;
        }
        let doc = self.document()?.clone();
        let sel = self.session.as_ref()?.selection();
        let mut lone = Engine::new();
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        let shown = lone.pasted_page(doc, sel, paste);
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        shown
    }

    fn pasted_page(
        &mut self,
        doc: bo_model::Document,
        sel: bo_edit::Selection,
        paste: &Value,
    ) -> Option<Value> {
        self.load(doc, "preview.docx").ok()?;
        self.session.as_mut()?.set_selection(sel);
        let answer = self.command_json(&paste.to_string()).ok()?;
        let answer: Value = serde_json::from_str(&answer).ok()?;
        if answer.get("error").is_some_and(|e| !e.is_null()) {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let pi = answer.get("caret")?.get("page")?.as_u64()? as usize;
        let list = bo_render::build_page_list(self.layout()?.pages.get(pi)?, &self.fonts);
        let (w, h) = (list.width, list.height);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let px = (w * PX_PER_PT).ceil() as u32;
        let images = self.image_source();
        let region = [0.0, 0.0, w, h];
        let svg = crate::slide_export::svg::region_svg(&list, &self.fonts, &images, region, px);
        Some(json!({ "page": pi, "x": 0, "y": 0, "w": w, "h": h, "svg": svg }))
    }

    /// The object at the selection as a picture file.
    fn object_picture(&mut self) -> Option<Value> {
        use base64::Engine as _;
        let encode = |b: &[u8]| base64::engine::general_purpose::STANDARD.encode(b);
        let img = self.session.as_ref()?.tools_object()?;
        let main = self.document()?;
        let ext = img.media.rsplit('.').next().unwrap_or("").to_lowercase();
        let plain = img.shape.is_none()
            && img.ole.is_none()
            && img.format.is_none()
            && img.crop.is_none()
            && img.rotation == 0;
        if plain && ["png", "jpg", "jpeg", "gif", "bmp"].contains(&ext.as_str()) {
            let data = main.media.get(&img.media)?;
            return Some(json!({ "data": encode(data), "ext": ext }));
        }
        // Room for what a turned object and its effects take.
        let (w, h) = (img.width.to_pt(), img.height.to_pt());
        let room = w.hypot(h) / 2.0 + 4.0 * PAD;
        let doc = alone(main, img, (room, room), (w + 2.0 * room, h + 2.0 * room));
        let mut lone = Engine::new();
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        let png = lone.lone_picture(doc);
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        Some(json!({ "data": encode(&png?), "ext": "png" }))
    }

    /// PNG of the only object of `doc`, cut to what is drawn.
    fn lone_picture(&mut self, doc: bo_model::Document) -> Option<Vec<u8>> {
        self.load(doc, "object.docx").ok()?;
        let page = self.layout()?.pages.first()?.clone();
        let list = bo_render::build_page_list(&page, &self.fonts);
        let images = self.image_source();
        let scale = PX_PER_PT.min(4000.0 / list.width.max(list.height));
        let whole = bo_raster::render_layer(&list, &self.fonts, scale, &images).ok()?;
        let width = whole.width() as usize;
        let mut cut = [usize::MAX, usize::MAX, 0, 0];
        for (i, px) in whole.data().chunks_exact(4).enumerate() {
            if px[3] > 0 {
                let (x, y) = (i % width, i / width);
                cut = [
                    cut[0].min(x),
                    cut[1].min(y),
                    cut[2].max(x + 1),
                    cut[3].max(y + 1),
                ];
            }
        }
        if cut[2] == 0 {
            return None;
        }
        let [l, t, r, b] = cut.map(|v| v as f32 / scale);
        let mut commands = vec![bo_render::Command::PushTransform {
            m: [1.0, 0.0, 0.0, 1.0, -l, -t],
        }];
        commands.extend(list.commands);
        commands.push(bo_render::Command::PopTransform);
        let part = bo_render::PageList {
            width: r - l,
            height: b - t,
            commands,
        };
        bo_raster::render_layer(&part, &self.fonts, scale, &images)
            .ok()?
            .encode_png()
            .ok()
    }

    fn drawing_preview(&mut self, steps: &[Value]) -> Option<Value> {
        if steps.is_empty() || steps.len() > MAX_STEPS || self.sec.read_only {
            return None;
        }
        // The page of an open header holds nothing else to show.
        if self.story_host.is_some() {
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

#[cfg(test)]
mod tests {
    use crate::Engine;
    use serde_json::Value;

    #[test]
    fn a_paste_is_shown_without_changing_the_document() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("p.docx").expect("doc");
        let mut run = |json: &str| -> Value {
            serde_json::from_str(&e.command_json(json).expect("command")).expect("json")
        };
        run(r#"{"cmd":"insertText","text":"ab"}"#);
        let r = run(
            r#"{"cmd":"pastePreview","paste":{"cmd":"paste","internal":"","html":"<b>cd</b>","text":"cd","mode":"keep"}}"#,
        );
        let shown = &r["drawingPreview"];
        assert_eq!(shown["page"], 0);
        assert!(shown["svg"].as_str().is_some_and(|s| s.contains("<svg")));
        // Only a paste is run.
        let r = run(r#"{"cmd":"pastePreview","paste":{"cmd":"undo"}}"#);
        assert!(r["drawingPreview"].is_null());
        let r = run(r#"{"cmd":"undo"}"#);
        assert_eq!(r["format"]["canUndo"], false);
    }
}
