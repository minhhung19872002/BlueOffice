//! Copied shapes in the drawing form office programs share ([`bo_drawingml::clipboard`]), and
//! such a drawing on the slide clipboard: shapes stay shapes between this app and others.

use super::clip::{bounds_of, Clip, ClipKind, ClipRel};
use super::geom::{BoxR, Rect, EMU_PT as EMU};
use super::keep_source::look_of;
use super::SlideCommand;
use bo_drawingml::clipboard::{read_canvas, Canvas, Source};
use bo_drawingml::dom::El;
use bo_model::slide::{RawPart, Rel, ShapeNode, Xfrm, XmlElement};
use bo_opc::{rels_part_name, Relationship, TargetMode};
use bo_pptx::canvas::{from_canvas, to_canvas};
use bo_pptx::inherit::{clr_map_of, theme_of, Level};

/// Where relationships of copied shapes start from.
const SLIDE: &str = "/ppt/slides/slide1.xml";
const REL_CT: &str = "application/vnd.openxmlformats-package.relationships+xml";

fn emu(v: f64) -> i64 {
    (v * EMU).round() as i64
}

/// The transform of a top-level node.
fn xfrm_of(n: &ShapeNode) -> Option<&Xfrm> {
    match n {
        ShapeNode::Shape(s) => s.props.xfrm.as_ref(),
        ShapeNode::Picture(p) => p.props.xfrm.as_ref(),
        ShapeNode::Connector(c) => c.props.xfrm.as_ref(),
        ShapeNode::Group(g) => g.props.xfrm.as_ref(),
        ShapeNode::Frame(f) => Some(&f.xfrm),
        ShapeNode::Other(_) => None,
    }
}

fn box_of(n: &ShapeNode) -> Option<BoxR> {
    let x = xfrm_of(n)?;
    let ((l, t), (w, h)) = (x.off?, x.ext?);
    let pt = |v: i64| v as f64 / EMU;
    Some(BoxR {
        rot: f64::from(x.rot.unwrap_or(0)) / 60_000.0,
        ..BoxR::from_rect(Rect {
            x: pt(l),
            y: pt(t),
            w: pt(w),
            h: pt(h),
        })
    })
}

/// §20.1.2.2.30 pic with the picture `id` at `r`.
fn picture(n: &ShapeNode, id: &str, r: Rect) -> XmlElement {
    let el = El::new;
    let nv = n.nv();
    let mut about = el("a:cNvPr")
        .a("id", nv.map_or(2, |v| v.id))
        .a("name", nv.map_or("Picture", |v| v.name.as_str()));
    if let Some(d) = nv.and_then(|v| v.descr.as_ref()) {
        about = about.a("descr", d);
    }
    el("a:pic")
        .child(
            el("a:nvPicPr")
                .child(about.done())
                .child(el("a:cNvPicPr").done())
                .done(),
        )
        .child(
            el("a:blipFill")
                .child(el("a:blip").a("r:embed", id).done())
                .child(el("a:stretch").child(el("a:fillRect").done()).done())
                .done(),
        )
        .child(
            el("a:spPr")
                .child(
                    el("a:xfrm")
                        .child(el("a:off").a("x", emu(r.x)).a("y", emu(r.y)).done())
                        .child(el("a:ext").a("cx", emu(r.w)).a("cy", emu(r.h)).done())
                        .done(),
                )
                .child(
                    el("a:prstGeom")
                        .a("prst", "rect")
                        .child(el("a:avLst").done())
                        .done(),
                )
                .done(),
        )
        .done()
}

/// Relationships as the package reader gives them.
fn plain(rels: &[ClipRel]) -> Vec<Relationship> {
    let one = |c: &ClipRel| Relationship {
        id: c.rel.id.clone(),
        rel_type: c.rel.rel_type.clone(),
        target: c.rel.target.clone(),
        mode: if c.rel.external {
            TargetMode::External
        } else {
            TargetMode::Internal
        },
    };
    rels.iter().map(one).collect()
}

impl crate::Engine {
    /// The copied shapes for other programs; `None` for slides, or when one of them could not go
    /// along at all. What has no form there (a video, a model, ink) goes as its picture.
    pub(super) fn slide_clip_drawing(&mut self) -> Option<Vec<u8>> {
        let Some(Clip {
            kind:
                ClipKind::Shapes {
                    slide,
                    nodes,
                    rels,
                    frame_parts,
                    bounds,
                    ..
                },
            ..
        }) = self.slide_clip.clone()
        else {
            return None;
        };
        let name = (self.pres.as_ref()?.slides.get(slide)?.info.part_name).as_str();
        let owner = Some(name).filter(|n| !n.is_empty()).unwrap_or(SLIDE);
        let owner = owner.to_owned();
        let own = plain(&rels);
        let find = |name: &str| {
            (frame_parts.iter())
                .chain(rels.iter().filter_map(|c| c.part.as_ref()))
                .find(|p| p.name.eq_ignore_ascii_case(name))
        };
        let source = Source {
            bytes: &|n| find(n).map(|p| p.data.clone()),
            rels: &|n| {
                if n == owner {
                    return own.clone();
                }
                let r = find(&rels_part_name(n));
                r.and_then(|r| bo_opc::parse_relationships(&r.data, &r.name).ok())
                    .unwrap_or_default()
            },
        };
        let mut canvas = Canvas {
            bounds: [bounds.x, bounds.y, bounds.w, bounds.h].map(emu),
            ..Canvas::default()
        };
        for n in &nodes {
            let pres = self.pres.as_ref()?;
            let as_shape = to_canvas(pres, slide, n);
            if as_shape.is_some_and(|el| canvas.add(el, &owner, &source, true)) {
                continue;
            }
            let id = n.nv()?.id;
            let shapes = &pres.slides.get(slide)?.data.shapes;
            // Only what stands on the slide itself can be drawn alone.
            if !shapes.iter().any(|s| s.nv().is_some_and(|v| v.id == id)) {
                return None;
            }
            let r = bounds_of(&[box_of(n)?]);
            let png = self.selection_png(slide, Some(vec![id]), r)?;
            let png = crate::merge::base64_decode(&png)?;
            let id = canvas.picture("", "png", png)?;
            canvas.items.push(picture(n, &id, r));
        }
        let pres = self.pres.as_ref()?;
        let level = Level::Slide(slide);
        let theme = theme_of(pres, level).map(bo_drawingml::theme::write_theme);
        canvas.package(theme.as_deref(), &clr_map_of(pres, level))
    }

    /// Put the shapes of `bytes`, a drawing another program copied, on the slide clipboard.
    /// `false`, and the clipboard stays, when there are none that can be read.
    pub fn take_slide_drawing(&mut self, bytes: &[u8]) -> bool {
        let Some(clip) = self.drawing_clip(bytes) else {
            return false;
        };
        self.set_foreign_slide_clip(clip);
        true
    }

    fn drawing_clip(&self, bytes: &[u8]) -> Option<Clip> {
        let canvas = read_canvas(bytes)?;
        let mut nodes: Vec<ShapeNode> = canvas.items.iter().filter_map(from_canvas).collect();
        nodes.retain(|n| box_of(n).is_some());
        if nodes.is_empty() {
            return None;
        }
        let home = |n: &str| n.replacen("/clipboard/", "/ppt/", 1);
        let mut parts = Vec::new();
        for (name, f) in &canvas.files {
            let name = home(name);
            if !f.rels.is_empty() {
                let mut rels = f.rels.clone();
                for r in rels.iter_mut().filter(|r| r.mode == TargetMode::Internal) {
                    r.target = bo_pptx::own_parts::relative_target(&name, &home(&r.target));
                }
                parts.push(RawPart {
                    name: rels_part_name(&name),
                    content_type: Some(REL_CT.into()),
                    data: bo_opc::relationships_to_xml(&rels).into_bytes(),
                });
            }
            parts.push(RawPart {
                name,
                content_type: Some(f.content_type.clone()),
                data: f.data.clone(),
            });
        }
        let rels = (canvas.rels.iter())
            .map(|r| {
                let external = r.mode == TargetMode::External;
                let name = home(&r.target);
                ClipRel {
                    part: (parts.iter())
                        .find(|p| !external && p.name == name)
                        .cloned(),
                    rel: Rel {
                        id: r.id.clone(),
                        rel_type: r.rel_type.clone(),
                        target: if external {
                            r.target.clone()
                        } else {
                            bo_pptx::own_parts::relative_target(SLIDE, &name)
                        },
                        external,
                    },
                }
            })
            .collect();
        // Other programs than those for slides know no place on one: the middle.
        let boxes: Vec<BoxR> = nodes.iter().filter_map(box_of).collect();
        let bounds = bounds_of(&boxes);
        let size = &self.pres.as_ref()?.slide_size;
        let (w, h) = (size.cx as f64 / EMU, size.cy as f64 / EMU);
        let [x, y, ..] = canvas.bounds;
        let outside = bounds.x < -1.0
            || bounds.y < -1.0
            || bounds.x + bounds.w > w + 1.0
            || bounds.y + bounds.h > h + 1.0;
        if (x, y) == (0, 0) || outside {
            let (dx, dy) = (
                (w - bounds.w) / 2.0 - bounds.x,
                (h - bounds.h) / 2.0 - bounds.y,
            );
            for n in &mut nodes {
                super::clip::shift(n, dx, dy);
            }
        }
        let look = (canvas.theme.as_ref())
            .and_then(|t| bo_drawingml::theme::parse_theme(t, "theme").ok())
            .map(|t| look_of(Some(&t), &usual_map()));
        Some(Clip {
            deck: u64::MAX,
            kind: ClipKind::Shapes {
                slide: usize::MAX,
                nodes,
                rels,
                timing: Box::default(),
                frame_parts: parts,
                bounds,
            },
            pastes: 0,
            source: None,
            look,
        })
    }

    /// The answer to [`SlideCommand::TakeDrawing`].
    pub(super) fn take_drawing(&mut self, drawing: &str) -> crate::Result<super::SlideEditResult> {
        let taken =
            crate::merge::base64_decode(drawing).is_some_and(|b| self.take_slide_drawing(&b));
        let mut r = self.slide_command(SlideCommand::State)?;
        match self.slide_clip.as_ref().map(|c| &c.kind) {
            Some(ClipKind::Shapes { nodes, .. }) if taken => {
                r.clipboard = Some(super::ClipboardOut {
                    text: super::clip::plain_text(nodes),
                    png: None,
                    drawing: None,
                    slides: None,
                });
            }
            _ => r.error = Some("noClip".into()),
        }
        Ok(r)
    }

    /// The answer to [`SlideCommand::ClipSlides`].
    pub(super) fn clip_slides(&mut self) -> crate::Result<super::SlideEditResult> {
        use base64::Engine as _;
        let mut r = self.slide_command(SlideCommand::State)?;
        let slides = match self.slide_clip.as_ref().map(|c| &c.kind) {
            Some(ClipKind::Slides(_)) => (self.slide_clip_deck())
                .and_then(|(deck, _)| bo_drawingml::clipboard::slides_out(&deck)),
            _ => None,
        };
        match slides {
            Some(b) => {
                r.clipboard = Some(super::ClipboardOut {
                    text: String::new(),
                    png: None,
                    drawing: None,
                    slides: Some(base64::engine::general_purpose::STANDARD.encode(b)),
                });
            }
            None => r.error = Some("noClip".into()),
        }
        Ok(r)
    }

    /// Put the slides of `bytes`, a presentation another program copied, on the slide
    /// clipboard. `false`, and the clipboard stays, when there are none that can be read.
    pub fn take_slide_package(&mut self, bytes: &[u8]) -> bool {
        let Some(deck) = bo_drawingml::clipboard::slides_in(bytes) else {
            return false;
        };
        let mut other = crate::Engine::new();
        if other.open(&deck, "clipboard.pptx").is_err() {
            return false;
        }
        let n = other.presentation().map_or(0, |p| p.slides.len());
        let all = SlideCommand::CopySlides {
            indices: Some((0..n).collect()),
        };
        if n == 0 || !other.slide_command(all).is_ok_and(|r| r.error.is_none()) {
            return false;
        }
        let Some(clip) = other.take_slide_clip() else {
            return false;
        };
        self.set_foreign_slide_clip(clip);
        true
    }

    /// The answer to [`SlideCommand::TakeSlides`].
    pub(super) fn take_slides(&mut self, slides: &str) -> crate::Result<super::SlideEditResult> {
        let taken =
            crate::merge::base64_decode(slides).is_some_and(|b| self.take_slide_package(&b));
        let mut r = self.slide_command(SlideCommand::State)?;
        if !taken {
            r.error = Some("noClip".into());
        }
        Ok(r)
    }
}

/// §19.3.1.6 clrMap as most decks have it.
fn usual_map() -> bo_model::slide::ColorMap {
    [
        ("bg1", "lt1"),
        ("tx1", "dk1"),
        ("bg2", "lt2"),
        ("tx2", "dk2"),
    ]
    .iter()
    .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
    .chain(
        (1..=6)
            .map(|n| format!("accent{n}"))
            .chain(["hlink".to_owned(), "folHlink".to_owned()])
            .map(|n| (n.clone(), n)),
    )
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(name: &str) -> crate::Engine {
        let path = format!(
            "{}/../../tests/corpus/slide/{name}.pptx",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut e = crate::Engine::with_bundled_fonts();
        e.open(&std::fs::read(path).unwrap(), "a.pptx").unwrap();
        e
    }

    fn run(e: &mut crate::Engine, c: SlideCommand) -> super::super::SlideEditResult {
        let r = e.slide_command(c).unwrap();
        assert_eq!(r.error, None);
        r
    }

    /// The ten decks measured with the reference: every shape of the first slide goes out and
    /// comes into another deck as what it is.
    #[test]
    fn ten_decks_through_the_shared_form() {
        for (name, as_picture) in [
            ("slide-shapes-presets", 0),
            ("slide-shapes-groups", 0),
            ("slide-text-bullets", 0),
            ("slide-tables-merge", 0),
            ("slide-charts-column", 0),
            ("slide-smartart-process", 0),
            ("slide-images-crop", 0),
            ("slide-equation", 0),
            ("slide-media-video", 0),
            ("slide-anim-fly-wipe", 0),
        ] {
            let mut a = engine(name);
            run(&mut a, SlideCommand::SelectAll);
            let r = run(&mut a, SlideCommand::Copy);
            let data = r.clipboard.unwrap().drawing.expect(name);
            let count = |e: &crate::Engine, slide: usize| {
                let mut n = [0; 6];
                for s in &e.presentation().unwrap().slides[slide].data.shapes {
                    n[match s {
                        ShapeNode::Shape(_) => 0,
                        ShapeNode::Picture(_) => 1,
                        ShapeNode::Group(_) => 2,
                        ShapeNode::Connector(_) => 3,
                        ShapeNode::Frame(_) => 4,
                        ShapeNode::Other(_) => 5,
                    }] += 1;
                }
                n
            };
            let mut b = engine("slide-text-bullets");
            run(
                &mut b,
                SlideCommand::AddSlide {
                    after: None,
                    layout: None,
                },
            );
            let at = run(&mut b, SlideCommand::State).slide;
            let before = count(&b, at);
            let r = run(&mut b, SlideCommand::TakeDrawing { drawing: data });
            assert_eq!(r.clip, Some("shapes"));
            run(&mut b, SlideCommand::Paste { keep_source: false });
            let (was, now) = (count(&a, 0), count(&b, at));
            let new: Vec<i32> = now.iter().zip(before).map(|(n, b)| n - b).collect();
            assert_eq!(new[1] - was[1], as_picture, "{name}: {new:?} {was:?}");
            assert_eq!(new.iter().sum::<i32>(), was.iter().sum::<i32>(), "{name}");
            let saved = b.save_pptx().unwrap();
            let mut c = crate::Engine::with_bundled_fonts();
            c.open(&saved, "b.pptx").unwrap();
            assert_eq!(count(&c, at), now, "{name}");
        }
    }

    /// Cutting gives what copying does: the shapes are drawn before they go.
    #[test]
    fn a_cut_is_a_copy() {
        let mut a = engine("slide-shapes-groups");
        run(&mut a, SlideCommand::SelectAll);
        let copy = run(&mut a, SlideCommand::Copy).clipboard.unwrap();
        let cut = run(&mut a, SlideCommand::Cut).clipboard.unwrap();
        assert_eq!(copy, cut);
        assert_eq!(a.presentation().unwrap().slides[0].data.shapes.len(), 0);
    }

    /// The slides of every sample deck go out as other programs take them and come into another
    /// deck with all their shapes.
    #[test]
    fn slides_through_the_shared_form() {
        for name in [
            "slide-shapes-groups",
            "slide-text-bullets",
            "slide-tables-merge",
            "slide-charts-column",
            "slide-smartart-process",
            "slide-images-crop",
            "slide-equation",
            "slide-media-video",
            "slide-anim-fly-wipe",
            "slide-edit-slides",
        ] {
            let mut a = engine(name);
            let n = a.presentation().unwrap().slides.len();
            let r = run(
                &mut a,
                SlideCommand::CopySlides {
                    indices: Some((0..n).collect()),
                },
            );
            assert!(r.clipboard.unwrap().png.is_some(), "{name}");
            let out = run(&mut a, SlideCommand::ClipSlides).clipboard.unwrap();
            let data = out.slides.unwrap();
            let bytes = crate::merge::base64_decode(&data).unwrap();
            let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).unwrap();
            assert!(pkg.part("/clipboard/presentation.xml").is_some());
            assert!(!pkg
                .parts()
                .iter()
                .any(|p| p.name.starts_with("/ppt/") || p.name.starts_with("/docProps/")));
            let mut b = engine("slide-text-bullets");
            let before = b.presentation().unwrap().slides.len();
            let r = run(&mut b, SlideCommand::TakeSlides { slides: data });
            assert_eq!(r.clip, Some("slides"));
            run(&mut b, SlideCommand::Paste { keep_source: true });
            let count = |e: &crate::Engine, i: usize| {
                let s = &e.presentation().unwrap().slides[i];
                (s.data.shapes.len(), s.notes.is_some())
            };
            assert_eq!(b.presentation().unwrap().slides.len(), before + n);
            for i in 0..n {
                assert_eq!(count(&b, 1 + i), count(&a, i), "{name} {i}");
            }
            let saved = b.save_pptx().unwrap();
            let mut c = crate::Engine::with_bundled_fonts();
            c.open(&saved, "b.pptx").unwrap();
            assert_eq!(c.presentation().unwrap().slides.len(), before + n);
        }
    }

    #[test]
    fn what_is_no_drawing_leaves_the_clipboard() {
        let mut a = engine("slide-shapes-groups");
        run(&mut a, SlideCommand::SelectAll);
        run(&mut a, SlideCommand::Copy);
        let was = a.slide_clip.clone();
        for bad in ["", "%%%", "UEsDBA=="] {
            let r = a
                .slide_command(SlideCommand::TakeDrawing {
                    drawing: bad.into(),
                })
                .unwrap();
            assert_eq!(r.error.as_deref(), Some("noClip"));
            let slides = bad.into();
            let r = a
                .slide_command(SlideCommand::TakeSlides { slides })
                .unwrap();
            assert_eq!(r.error.as_deref(), Some("noClip"));
        }
        assert_eq!(a.slide_clip, was);
    }
}
