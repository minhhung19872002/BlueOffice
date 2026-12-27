//! Slide zooms ([MS-PPTX] CT_SlideZoom) of slides that come from another deck: they name their
//! slide by its id (`sldId`), which means another slide here. One whose slide came along leads
//! to the copy; any other stays as its picture.

use bo_model::slide::{ShapeNode, Slide};
use bo_pptx::zoom::{self, ZoomKind, ZoomTarget};

/// Points the slide zooms of `copies`, made of the slides `from` in the same order, at the
/// copies, which have their ids.
pub(super) fn follow_copies(from: &[Slide], copies: &mut [Slide]) {
    let ids: Vec<(u32, u32)> = from
        .iter()
        .zip(copies.iter())
        .map(|(a, b)| (a.slide_id, b.slide_id))
        .filter(|(a, _)| *a != 0)
        .collect();
    for s in copies {
        turn(&mut s.data.shapes, &ids);
    }
}

/// Which of `slides` the slide zooms on them lead to.
pub(super) fn targets(slides: &[Slide]) -> Vec<usize> {
    let mut ids = Vec::new();
    for s in slides {
        bo_pptx::visit(&s.data.shapes, &mut |n| ids.extend(slide_zoom(n)));
    }
    let at = |id: &u32| slides.iter().position(|s| s.slide_id == *id && *id != 0);
    ids.iter().filter_map(at).collect()
}

/// The id of the slide a slide zoom leads to.
fn slide_zoom(n: &ShapeNode) -> Option<u32> {
    let f = zoom::node_zoom(n).filter(|f| zoom::zoom_kind(f) == Some(ZoomKind::Slide))?;
    match zoom::zoom_objects(f).first()?.target {
        ZoomTarget::Slide { sld_id } => Some(sld_id),
        ZoomTarget::Section { .. } => None,
    }
}

fn turn(nodes: &mut [ShapeNode], ids: &[(u32, u32)]) {
    for n in nodes {
        if let ShapeNode::Group(g) = n {
            turn(&mut g.children, ids);
            continue;
        }
        let Some(old) = slide_zoom(n) else { continue };
        let ShapeNode::Frame(f) = n else { continue };
        if let Some((_, new)) = ids.iter().find(|(a, _)| *a == old) {
            for o in zoom::object_elements_mut(f) {
                if let Some(a) = o.attrs.iter_mut().find(|(k, _)| k == "sldId") {
                    a.1 = new.to_string();
                }
            }
            continue;
        }
        if let Some(ShapeNode::Picture(mut p)) = zoom::object_pictures(f).pop() {
            p.nv = f.nv.clone();
            p.props.xfrm = Some(f.xfrm.clone());
            *n = ShapeNode::Picture(p);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::slide_edit::SlideCommand;
    use crate::Engine;

    fn deck(name: &str) -> Vec<u8> {
        let dir = env!("CARGO_MANIFEST_DIR");
        std::fs::read(format!("{dir}/../../tests/corpus/slide/{name}")).unwrap()
    }

    /// The slides the zooms of the slide after the first lead to, and its pictures.
    fn zooms(e: &Engine) -> (Vec<Option<usize>>, usize) {
        let p = e.presentation().unwrap();
        let (mut to, mut pictures) = (Vec::new(), 0);
        bo_pptx::visit(&p.slides[1].data.shapes, &mut |n| {
            if let Some(id) = slide_zoom(n) {
                to.push(p.slides.iter().position(|s| s.slide_id == id));
            }
            pictures += usize::from(matches!(n, ShapeNode::Picture(_)));
        });
        (to, pictures)
    }

    #[test]
    fn zooms_lead_to_the_slides_that_came_along() {
        // This deck has slides with the same ids as the other one.
        let paste = |slides: Vec<usize>| {
            let mut b = Engine::with_bundled_fonts();
            b.open(&deck("slide-zoom-slide.pptx"), "b.pptx").unwrap();
            b.slide_command(SlideCommand::CopySlides {
                indices: Some(slides),
            })
            .unwrap();
            let mut a = Engine::with_bundled_fonts();
            a.open(&deck("slide-text-bullets.pptx"), "a.pptx").unwrap();
            a.set_foreign_slide_clip(b.take_slide_clip().unwrap());
            a.slide_command(SlideCommand::Paste { keep_source: true })
                .unwrap();
            let mut c = Engine::with_bundled_fonts();
            c.open(&a.save_pptx().unwrap(), "c.pptx").unwrap();
            assert_eq!(zooms(&a), zooms(&c));
            zooms(&c)
        };
        assert_eq!(paste(vec![0, 1, 2]), (vec![Some(2), Some(3)], 0));
        assert_eq!(paste(vec![0, 2]), (vec![Some(2)], 1));
        assert_eq!(paste(vec![0]), (vec![], 2));
    }
}
