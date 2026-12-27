//! What the Layout and New Slide galleries show of a layout: its background and drawings
//! without the placeholders (as on an empty slide, §19.3.1.39), and where the placeholders are.

use crate::{Engine, EngineError};
use bo_model::slide::{Presentation, ShapeNode, Slide};
use bo_pptx::inherit::{chain, effective_xfrm, Level};
use serde::Serialize;

/// A placeholder of a layout, in fractions of the slide.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutBox {
    /// ST_PlaceholderType (§19.7.10); absent: any content.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Left, top, width and height.
    pub rect: [f64; 4],
}

/// Answer of `layoutPreviews`, one per layout.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LayoutPreview {
    /// Layout index (for `applyLayout`, `addSlide`).
    pub index: usize,
    /// The current slide has it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub used: bool,
    /// An empty slide of the layout.
    pub page: bo_render::PageList,
    /// Its placeholders but date, footer and slide number.
    pub boxes: Vec<LayoutBox>,
}

fn boxes(pres: &Presentation, layout: usize) -> Vec<LayoutBox> {
    let Some(l) = pres.layouts.get(layout) else {
        return Vec::new();
    };
    #[allow(clippy::cast_precision_loss)]
    let part = |v: i64, of: i64| v as f64 / of.max(1) as f64;
    let (cx, cy) = (pres.slide_size.cx, pres.slide_size.cy);
    (l.data.shapes.iter())
        .filter_map(|n| {
            let ShapeNode::Shape(s) = n else { return None };
            let kind = s.nv.placeholder.as_ref()?.kind.clone();
            if matches!(kind.as_deref(), Some("dt" | "ftr" | "sldNum" | "hdr")) {
                return None;
            }
            let x = effective_xfrm(&chain(pres, Level::Layout(layout), s))?;
            let ((left, top), (w, h)) = (x.off?, x.ext?);
            Some(LayoutBox {
                kind,
                rect: [part(left, cx), part(top, cy), part(w, cx), part(h, cy)],
            })
        })
        .collect()
}

impl Engine {
    /// Previews of every layout; none while masters are being edited.
    pub(super) fn layout_previews(&mut self) -> crate::Result<Vec<LayoutPreview>> {
        if self.slides.in_any_master_view() {
            return Ok(Vec::new());
        }
        let current = self.slides.sel.slide;
        let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
        let count = pres.layouts.len();
        let used = pres.slides.get(current).map(|s| s.layout);
        let empty = |layout| Slide {
            layout,
            ..Slide::default()
        };
        // The slides step aside for one empty slide per layout.
        let slides = std::mem::replace(&mut pres.slides, (0..count).map(empty).collect());
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            let opts = bo_pptx::RenderOptions::default();
            if let Ok(page) =
                bo_pptx::render_with(pres, index, &mut self.fonts, &mut self.images, &opts)
            {
                let boxes = boxes(pres, index);
                let used = used == Some(index);
                out.push(LayoutPreview {
                    index,
                    used,
                    page,
                    boxes,
                });
            }
        }
        pres.slides = slides;
        Ok(out)
    }
}
