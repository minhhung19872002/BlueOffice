//! Picture of the selected document content for "paste as picture"
//! (CORE-PASTE-001): the laid-out page cropped to the selection, rendered to PNG
//! by the raster path used for printing previews.

use crate::doc_preview::alone;
use crate::{nav, Engine};
use bo_edit::drawn::{Drawn, DrawnObject, Member};
use bo_model::{Document, Image};

/// Pixels per point of the copied picture.
const SCALE: f32 = 2.0;
/// Largest picture side in pixels.
const MAX_SIDE: f32 = 4096.0;
/// Margin around the selection (points).
const PAD: f32 = 2.0;
/// Room around a shape for its line (points).
const EDGE: f32 = 1.0;
/// Largest page of a document (points).
const MAX_PAGE: f32 = 1584.0;

/// `doc` without its text: what `objects` need to be drawn, nothing when there are none.
fn frame(doc: &Document, objects: &[Image]) -> Document {
    if objects.is_empty() {
        return Document::default();
    }
    let mut out = crate::textbox::box_doc(doc, Vec::new());
    out.design = doc.design.clone();
    out.source.clone_from(&doc.source);
    out
}

/// The shapes of the group `i`, the lowest first; none when it is no group or cannot be read.
fn members(doc: &Document, i: &Image) -> Vec<Member> {
    fn of(
        tree: &[u8],
        i: &Image,
        theme: &bo_model::slide::Theme,
        depth: usize,
    ) -> Option<Vec<Member>> {
        if depth > 20 {
            return None;
        }
        let size = (i.width.0, i.height.0);
        (bo_docx::ungroup_shapes(tree, size, Some(theme))?.into_iter())
            .map(|u| {
                let members = match &u.group {
                    Some(tree) => of(tree, &u.image, theme, depth + 1)?,
                    None => Vec::new(),
                };
                Some(Member {
                    image: u.image,
                    at: u.at,
                    members,
                })
            })
            .collect()
    }
    let tree = (doc.media.get(&i.media))
        .filter(|_| bo_model::diagram::is_group_name(&i.media))
        // A drawing canvas has a ground and lines of its own.
        .filter(|t| !bo_docx::is_canvas(t));
    tree.and_then(|t| of(t, i, &crate::doc_chart::drawing_theme(doc), 0))
        .unwrap_or_default()
}

impl Engine {
    /// PNG (base64) of the main-text selection as it is laid out, cropped to its
    /// highlight rectangles on the first page they touch; `None` for a caret,
    /// while a header/footer or note is edited, or when it would be too large.
    pub(crate) fn selection_picture(&self) -> Option<String> {
        use base64::Engine as _;
        if self.hf.is_some() || self.note.is_some() {
            return None;
        }
        let sel = self.session.as_ref()?.selection();
        if sel.is_collapsed() {
            return None;
        }
        let rects = nav::selection_rects(self.layout.document(), sel);
        let page = rects.first()?.page;
        let on_page = rects.iter().filter(|r| r.page == page && r.w > 0.0);
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for r in on_page {
            x0 = x0.min(r.x);
            y0 = y0.min(r.y);
            x1 = x1.max(r.x + r.w);
            y1 = y1.max(r.y + r.h);
        }
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let list = self.page(page).ok()?;
        let (x0, y0) = ((x0 - PAD).max(0.0), (y0 - PAD).max(0.0));
        let (x1, y1) = ((x1 + PAD).min(list.width), (y1 + PAD).min(list.height));
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0.0 || h <= 0.0 || w * SCALE > MAX_SIDE || h * SCALE > MAX_SIDE {
            return None;
        }
        let mut commands = Vec::with_capacity(list.commands.len() + 2);
        commands.push(bo_render::Command::PushTransform {
            m: [1.0, 0.0, 0.0, 1.0, -x0, -y0],
        });
        commands.extend(list.commands.iter().cloned());
        commands.push(bo_render::Command::PopTransform);
        let cropped = bo_render::PageList {
            width: w,
            height: h,
            commands,
        };
        let png =
            bo_raster::render_page_png_with(&cropped, &self.fonts, SCALE, &self.image_source())
                .ok()?;
        Some(base64::engine::general_purpose::STANDARD.encode(png))
    }

    /// Give the edited text (main, header/footer or text box) pictures of the selected objects
    /// other programs cannot draw.
    pub(crate) fn draw_selection(&mut self) {
        let edited = |e: &Self| {
            let sub = (e.textbox.as_ref().map(|t| &t.sub)).or(e.hf.as_ref().map(|h| &h.sub));
            let s = sub.or(e.session.as_ref())?;
            let objects = s.objects_to_draw(&s.copied());
            let doc = frame(s.doc(), &objects);
            Some((objects, doc))
        };
        let Some((objects, doc)) = edited(self) else {
            return;
        };
        let drawn = self.drawn(&doc, &objects);
        let sub = (self.textbox.as_mut().map(|t| &mut t.sub))
            .or(self.hf.as_mut().map(|h| &mut h.sub))
            .or(self.session.as_mut());
        if let Some(s) = sub {
            s.set_drawn(&objects, drawn);
        }
    }

    /// As [`Self::draw_selection`] for `c`, content of the main text.
    pub(crate) fn draw_clip(&mut self, c: &bo_edit::ClipBlocks) {
        let Some(s) = self.session.as_ref() else {
            return;
        };
        let objects = s.objects_to_draw(c);
        let doc = frame(s.doc(), &objects);
        let drawn = self.drawn(&doc, &objects);
        if let Some(s) = self.session.as_mut() {
            s.set_drawn(&objects, drawn);
        }
    }

    /// Pictures of `objects` of `doc`, each drawn on a page of its own.
    pub(crate) fn drawn(&mut self, doc: &Document, objects: &[Image]) -> Drawn {
        let size = |i: &Image| {
            let (w, h) = (i.width.to_pt().max(1.0), i.height.to_pt().max(1.0));
            let a = (i.rotation as f32 / 60_000.0).to_radians();
            let (s, c) = (a.sin().abs(), a.cos().abs());
            // Lines go half over the edge.
            let edge = if i.shape.is_some() { EDGE } else { 0.0 };
            let (tw, th) = (w * c + h * s + 2.0 * edge, w * s + h * c + 2.0 * edge);
            ((tw - w) / 2.0, (th - h) / 2.0, tw, th)
        };
        let fits = |i: &&Image| {
            let (_, _, w, h) = size(i);
            w <= MAX_PAGE && h <= MAX_PAGE
        };
        let list: Vec<&Image> = objects.iter().filter(fits).collect();
        // Only the first page brings the styles and media along.
        let blank = Document::default();
        let mut pages: Option<Document> = None;
        for i in &list {
            let (x, y, w, h) = size(i);
            let from = if pages.is_some() { &blank } else { doc };
            let one = alone(from, (*i).clone(), (x, y), (w, h));
            match &mut pages {
                Some(all) => all.sections.extend(one.sections),
                None => pages = Some(one),
            }
        }
        let mut out = Drawn::new();
        let Some(mut pages) = pages else { return out };
        // The colour of the page is not part of an object.
        pages.design.background = None;
        pages.design.background_fill = None;
        for s in &mut pages.sections {
            // Nothing but the object: the page is as large as it is.
            let p = &mut s.page;
            for m in [
                &mut p.margin_top,
                &mut p.margin_bottom,
                &mut p.margin_left,
                &mut p.margin_right,
                &mut p.header,
                &mut p.footer,
            ] {
                *m = bo_model::Twips(0);
            }
        }
        let mut lone = Engine::new();
        // The fonts are lent to the other engine and come back whatever happens in it.
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        if lone.load(pages, "copy.docx").is_ok() && lone.page_count() == list.len() {
            for (n, i) in list.iter().enumerate() {
                let (_, _, w, h) = size(i);
                let scale = SCALE.min(MAX_SIDE / w.max(h));
                // What is behind an object shows through where it has no fill.
                let png = (lone.page(n).ok())
                    .and_then(|page| {
                        let images = lone.image_source();
                        bo_raster::render_layer(page, &lone.fonts, scale, &images).ok()
                    })
                    .and_then(|layer| layer.encode_png().ok());
                // Shapes and groups of them have a form of their own there too.
                let own = i.shape.is_some() || bo_model::diagram::is_group_name(&i.media);
                let shape = own.then(|| {
                    let media = |n: &str| doc.media.get(n).map(|b| b.to_vec());
                    bo_docx::canvas_shape(&crate::doc_group::plain_text(doc, i), &media)
                });
                if let Some(png) = png {
                    let d = DrawnObject {
                        png: std::sync::Arc::new(png),
                        width: bo_model::Emu::from_pt(w),
                        height: bo_model::Emu::from_pt(h),
                        package: None,
                        shape: shape.flatten(),
                        members: members(doc, i),
                    };
                    out.insert(bo_model::fingerprint(*i), d);
                }
            }
        }
        std::mem::swap(&mut lone.fonts, &mut self.fonts);
        out
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::edit::Command;
    use base64::Engine as _;

    #[test]
    fn objects_go_to_other_programs_as_pictures() {
        // Charts, diagrams, cropped and turned pictures: how many there are.
        for (name, n) in [
            ("r13-23-bieu-do", 3),
            ("r13-22-smartart", 2),
            ("images-01-inline", 2),
            ("images-03-crop-rotate", 2),
            ("r14-19-ole-embedded-sheet", 1),
        ] {
            let path = format!(
                "{}/../../tests/corpus/doc/{name}.docx",
                env!("CARGO_MANIFEST_DIR")
            );
            let mut e = Engine::with_bundled_fonts();
            e.open(&std::fs::read(path).unwrap(), "a.docx").unwrap();
            e.session.as_mut().unwrap().select_all();
            let clip = e.command(Command::Copy).unwrap().clip.unwrap();
            // A floating one is there twice: in its box, and for browsers.
            let boxes = clip.html.matches("<v:textbox").count();
            assert_eq!(clip.html.matches("<img ").count() - boxes, n, "{name}");
            // Charts and diagrams go as such too, in the page and in the RTF.
            let packed = if name.starts_with("r13") { n } else { 0 };
            let found: Vec<_> = (clip.html.split("o:gfxdata=\"").skip(1))
                .flat_map(|s| {
                    let data = s.split('"').next().unwrap().replace("&#13;&#10;", "");
                    let zip = base64::engine::general_purpose::STANDARD
                        .decode(data)
                        .unwrap();
                    bo_drawingml::clipboard::read(&zip)
                })
                .collect();
            assert_eq!(found.len(), packed, "{name}");
            assert!(found
                .iter()
                .all(|o| o.width > 1_000_000 && o.height > 1_000_000));
            if name == "r13-22-smartart" {
                // Two that overlap: the lower one is seen between the boxes of the other.
                for data in clip.html.split("<img src=\"data:image/png;base64,").skip(1) {
                    let data = data.split('"').next().unwrap();
                    let png = base64::engine::general_purpose::STANDARD
                        .decode(data)
                        .unwrap();
                    let shown = bo_raster::decode_png_rgba(&png).unwrap();
                    assert_eq!(shown.pixels[3], 0, "the corner");
                }
            }
            let r = e
                .clip_forms(Some(&clip.internal), None, None, None, None)
                .unwrap()
                .clip
                .unwrap();
            let rtf = base64::engine::general_purpose::STANDARD
                .decode(r.rtf.unwrap())
                .unwrap();
            assert_eq!(pictures(&rtf), n, "{name}");
            let blobs = String::from_utf8_lossy(&rtf).matches("metroBlob").count();
            assert_eq!(blobs, packed, "{name}");
            // An embedded workbook is an object there.
            let objects = String::from_utf8_lossy(&rtf)
                .matches("{\\object\\objemb")
                .count();
            assert_eq!(objects, usize::from(name.contains("-ole-")), "{name}");
            assert!(!r.object || objects == 1, "{name}");
        }
    }

    /// Measured in the reference: a document that is one table, pasted at its own end, is one
    /// table with its rows twice.
    #[test]
    fn a_table_pasted_at_its_own_end_has_its_rows_twice() {
        let path = format!(
            "{}/../../tests/corpus/doc/office-25-cv.docx",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut e = Engine::with_bundled_fonts();
        e.open(&std::fs::read(path).unwrap(), "a.docx").unwrap();
        let count = |doc: &bo_model::Document| {
            let mut rows = 0;
            let mut pictures = 0;
            for t in doc.sections[0].blocks.iter().filter_map(|b| match b {
                bo_model::Block::Table(t) => Some(t),
                _ => None,
            }) {
                rows += t.rows.len();
                pictures += serde_json::to_string(t)
                    .unwrap()
                    .matches("\"Image\":")
                    .count();
            }
            (rows, pictures)
        };
        // The file ends with the table; the paragraph after it comes with opening.
        let doc = e.document().unwrap().clone();
        assert_eq!(count(&doc), (1, 1));
        let mut s = bo_edit::Session::new(doc);
        s.select_all();
        let clip = s.copy();
        let last = s.paragraph_count() - 1;
        s.set_selection(bo_edit::Selection::caret(bo_edit::Pos::new(last, 0)));
        s.paste_internal(&clip.internal).unwrap();
        assert_eq!(count(s.doc()), (2, 2));
    }

    fn pictures(rtf: &[u8]) -> usize {
        // A floating one is there twice: as itself, and for readers without drawing objects.
        let rtf = String::from_utf8_lossy(rtf);
        rtf.matches("{\\pict").count() - rtf.matches("{\\sn pib}").count()
    }
}
