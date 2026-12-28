//! Review › Compare › Show Source Documents: the text before the tracked changes (all of them
//! rejected) and after them (all accepted), page by page as pictures beside the document. After a
//! comparison these are the two documents that were compared.

use crate::Engine;
use bo_layout::LayoutDocument;
use serde_json::{json, Value};

/// Pixels per point of a page picture (a pane shows it smaller).
const SCALE: f32 = 1.0;

/// A laid-out source document.
#[derive(Debug)]
pub(crate) struct SourceDocument {
    revised: bool,
    /// Fingerprint of the content it was made from.
    of: u64,
    layout: LayoutDocument,
}

impl Engine {
    /// `{"cmd":"sourceDocument","revised":bool,"page":n}` → the page as a PNG (base64), its size
    /// in points and the number of pages; `None`: another command.
    pub(crate) fn source_document_query(&mut self, v: &Value) -> Option<String> {
        if v.get("cmd").and_then(Value::as_str) != Some("sourceDocument") {
            return None;
        }
        let revised = v.get("revised").and_then(Value::as_bool) == Some(true);
        let page = v.get("page").and_then(Value::as_u64).unwrap_or(0) as usize;
        let answer = self.source_page(revised, page);
        Some(json!({ "sourceDocument": answer }).to_string())
    }

    fn source_page(&mut self, revised: bool, page: usize) -> Option<Value> {
        let session = self.session.as_ref()?;
        let doc = session.doc();
        // The version counts every change, the text tells another document apart.
        let text: Vec<&[bo_model::Block]> = doc.sections.iter().map(|s| &s.blocks[..]).collect();
        let of = bo_model::fingerprint(&(session.version(), text));
        let known = self
            .source_docs
            .iter()
            .position(|s| s.revised == revised && s.of == of);
        let i = if let Some(i) = known {
            i
        } else {
            let resolved = bo_edit::revisions::resolved(doc, revised);
            let layout = bo_layout::layout_document_with(
                &resolved,
                &mut self.fonts,
                &mut self.cache,
                bo_layout::LayoutOptions::default(),
            )
            .ok()?;
            self.source_docs.retain(|s| s.revised != revised);
            self.source_docs.push(SourceDocument {
                revised,
                of,
                layout,
            });
            self.source_docs.len() - 1
        };
        let layout = &self.source_docs.get(i)?.layout;
        let list = bo_render::build_page_list(layout.pages.get(page)?, &self.fonts);
        let doc = self.session.as_ref()?.doc();
        let images = bo_render::image::Chain(&doc.media, &self.images);
        let png = bo_raster::render_page_png_with(&list, &self.fonts, SCALE, &images).ok()?;
        Some(json!({
            "pages": layout.pages.len(),
            "width": list.width,
            "height": list.height,
            "picture": crate::ole::encode(&png),
        }))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ask(e: &mut Engine, cmd: &Value) -> Value {
        serde_json::from_str(&e.command_json(&cmd.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn the_sources_are_the_text_before_and_after_the_changes() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("Offer").unwrap();
        ask(&mut e, &json!({ "cmd": "insertText", "text": "first " }));
        let page = |e: &mut Engine, revised: bool| {
            ask(
                e,
                &json!({ "cmd": "sourceDocument", "revised": revised, "page": 0 }),
            )["sourceDocument"]
                .clone()
        };
        // Without changes both are the same.
        let plain = page(&mut e, false);
        assert_eq!(plain["pages"], 1);
        assert_eq!(plain["picture"], page(&mut e, true)["picture"]);
        ask(&mut e, &json!({ "cmd": "setTrackChanges", "on": true }));
        ask(&mut e, &json!({ "cmd": "insertText", "text": "second" }));
        assert_eq!(page(&mut e, false)["picture"], plain["picture"]);
        assert_ne!(page(&mut e, true)["picture"], plain["picture"]);
        let none = ask(
            &mut e,
            &json!({ "cmd": "sourceDocument", "revised": true, "page": 5 }),
        );
        assert!(none["sourceDocument"].is_null());
    }
}
