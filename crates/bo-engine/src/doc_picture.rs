//! BlueDoc picture tools (CORE-PIC-001): the picture commands of
//! [`crate::picture_tools::PictureCommand`] on the document picture at the
//! selection — adjustments, crop (free, aspect ratio, shape, fill, fit), compress,
//! change and reset. Each edit is one undo step of the editing session.

use crate::edit::EditResult;
use crate::picture_tools::{self as pt, CompressReport, PictureCommand, PictureInfo, EMU_PER_PX};
use crate::{EngineError, Result};
use bo_edit::picture_tools::MediaSwap;
use bo_model::picture::{
    aspect_crop, aspect_ratio, fill_crop, fit_size, PictureFormat, RemovedBackground, PCT,
};
use bo_model::{Emu, Image};
use std::collections::BTreeMap;
use std::sync::Arc;

const EMU_PT: f64 = 12_700.0;

/// The selected object is a shape (Shape Format commands need one; round 18).
fn shape_of(picture: Option<&Image>) -> std::result::Result<(), String> {
    match picture {
        Some(img) if img.shape.is_some() => Ok(()),
        Some(_) => Err("notShape".into()),
        None => Err("noPicture".into()),
    }
}

/// An object that can be turned or mirrored: the frame of a group cannot.
fn turnable(img: Option<&Image>) -> std::result::Result<(), String> {
    match img {
        None => Err("noPicture".into()),
        Some(i) if i.shape.is_none() && bo_model::diagram::is_group_name(&i.media) => {
            Err("groupTurn".into())
        }
        Some(_) => Ok(()),
    }
}

/// The anchor of a picture placed by the Position gallery: `inline`, or square-wrapped and
/// aligned at one of nine places of the margins (§20.4.2.1 / §20.4.2.2 align, relative to
/// `margin`), keeping the rest of `old`.
fn place(
    position: &str,
    old: Option<&bo_model::Anchor>,
) -> std::result::Result<Option<bo_model::Anchor>, String> {
    if position == "inline" {
        return Ok(None);
    }
    let mut c = position.chars();
    let v = match c.next() {
        Some('t') => "top",
        Some('m') => "center",
        Some('b') => "bottom",
        _ => return Err("badPosition".into()),
    };
    let h = match c.next() {
        Some('l') => "left",
        Some('c') => "center",
        Some('r') => "right",
        _ => return Err("badPosition".into()),
    };
    if c.next().is_some() {
        return Err("badPosition".into());
    }
    let mut a = crate::doc_chart::anchor_for("square", old)?.ok_or("badPosition")?;
    a.wrap = bo_model::Wrap::Square;
    a.behind = false;
    a.h_relative = "margin".into();
    a.v_relative = "margin".into();
    a.h_align = Some(h.into());
    a.v_align = Some(v.into());
    Ok(Some(a))
}

/// The anchor of a floating picture aligned at `align` (Arrange › Align), relative to the
/// margin or the page; an inline picture is refused (as the reference dims the menu).
fn aligned(
    align: &str,
    page: bool,
    old: Option<&bo_model::Anchor>,
) -> std::result::Result<bo_model::Anchor, String> {
    let mut a = old.cloned().ok_or("inlinePicture")?;
    let frame = if page { "page" } else { "margin" };
    match align {
        "left" | "center" | "right" => {
            a.h_relative = frame.into();
            a.h_align = Some(align.into());
        }
        "top" | "middle" | "bottom" => {
            a.v_relative = frame.into();
            a.v_align = Some(if align == "middle" { "center" } else { align }.into());
        }
        _ => return Err("badAlign".into()),
    }
    Ok(a)
}

/// Uses of a media part: largest shown width and height (points), the crop shared
/// by every use (`None` when they differ) and the number of pictures.
type Uses = (f64, f64, Option<[i32; 4]>, usize);

fn format_of(img: &Image) -> PictureFormat {
    img.format.as_deref().cloned().unwrap_or_default()
}

fn set_format(img: &mut Image, f: PictureFormat) {
    img.format = (!f.is_plain()).then(|| Box::new(f));
}

/// The shape group (`bo_model::diagram::group_name` media, a `dsp:drawing` shape tree) of an
/// SVG picture converted to shapes (CORE-PIC-001): one `a:custGeom` freeform per SVG shape,
/// in a child space of the SVG's size (§20.1.7.5 chOff / chExt) that the frame scales.
pub(crate) fn svg_group_tree(svg: &[u8]) -> Option<Vec<u8>> {
    use bo_model::slide::{ShapeNode, XmlElement, XmlNode};
    let doc = bo_drawingml::svg::parse_svg(svg)?;
    let (cx, cy) = (
        (doc.width * EMU_PER_PX).round().max(1.0) as i64,
        (doc.height * EMU_PER_PX).round().max(1.0) as i64,
    );
    let frame = bo_model::slide::Xfrm {
        off: Some((0, 0)),
        ext: Some((cx, cy)),
        ..bo_model::slide::Xfrm::default()
    };
    let Some(ShapeNode::Group(g)) = crate::slide_edit::picture::svg_group(&doc, &frame, 1, "")
    else {
        return None;
    };
    let mut tree = XmlElement::new("dsp:spTree");
    let mut nv = XmlElement::new("dsp:nvGrpSpPr");
    let mut c_nv = XmlElement::new("dsp:cNvPr");
    c_nv.attrs = vec![("id".into(), "0".into()), ("name".into(), String::new())];
    nv.children.push(XmlNode::Element(c_nv));
    nv.children
        .push(XmlNode::Element(XmlElement::new("dsp:cNvGrpSpPr")));
    tree.children.push(XmlNode::Element(nv));
    tree.children
        .push(XmlNode::Element(XmlElement::new("dsp:grpSpPr")));
    for c in &g.children {
        tree.children.push(XmlNode::Element(bo_pptx::write_node(c)));
    }
    let mut root = XmlElement::new("dsp:drawing");
    root.attrs = vec![
        (
            "xmlns:dsp".into(),
            "http://schemas.microsoft.com/office/drawing/2008/diagram".into(),
        ),
        (
            "xmlns:a".into(),
            "http://schemas.openxmlformats.org/drawingml/2006/main".into(),
        ),
        (
            "xmlns:p".into(),
            "http://schemas.openxmlformats.org/presentationml/2006/main".into(),
        ),
    ];
    root.children.push(XmlNode::Element(tree));
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>");
    bo_drawingml::dom::write_element(&root, &mut xml);
    bo_pptx::diagram::group_tree(xml.as_bytes(), (cx, cy), &|_: &str| None)
}

/// An SVG picture as its PNG fallback (drawn from its shapes) and its size in points.
pub(crate) fn svg_fallback(svg: &[u8]) -> Option<(Vec<u8>, f32, f32)> {
    let doc = bo_drawingml::svg::parse_svg(svg)?;
    let png = pt::svg_png(&doc, 1024.0)?;
    // 96 dpi: 1 px = 0.75 pt.
    Some((png, (doc.width * 0.75) as f32, (doc.height * 0.75) as f32))
}

/// Resize for a new crop so the picture keeps its scale.
fn recrop(img: &mut Image, new: Option<[i32; 4]>) {
    let [ol, ot, or, ob] = img.crop.unwrap_or([0; 4]).map(f64::from);
    let [l, t, r, b] = new.unwrap_or([0; 4]).map(f64::from);
    let uw = img.width.0 as f64 / ((PCT - ol - or) / PCT).max(1e-3);
    let uh = img.height.0 as f64 / ((PCT - ot - ob) / PCT).max(1e-3);
    img.width = Emu((uw * (PCT - l - r) / PCT).round().max(1.0) as i64);
    img.height = Emu((uh * (PCT - t - b) / PCT).round().max(1.0) as i64);
    img.crop = new.filter(|c| c.iter().any(|v| *v != 0));
}

impl crate::Engine {
    fn doc_media_pixels(&self, name: &str) -> Option<(f64, f64)> {
        let d = self.document()?.media.get(name)?;
        crate::edit::image_size(d).map(|(w, h)| (f64::from(w), f64::from(h)))
    }

    /// Run a picture tools command on the document picture at the selection.
    pub fn doc_picture_command(&mut self, cmd: PictureCommand) -> Result<EditResult> {
        if self.pres.is_some() {
            return Err(EngineError::BadCommand("not a document".into()));
        }
        let mut previews = Vec::new();
        let mut report = None;
        let mut background = None;
        let read_only = self.sec.read_only;
        let picture = self
            .session
            .as_ref()
            .and_then(bo_edit::Session::tools_picture);
        // Wrap, position, align, rotate, flip: shapes, text boxes and groups too.
        let object = self
            .session
            .as_ref()
            .and_then(bo_edit::Session::tools_object);
        let pixels = picture
            .as_ref()
            .and_then(|p| self.doc_media_pixels(&p.media));
        let mut error: Option<String> = None;
        // The SVG of a "change picture" to an SVG file (its PNG fallback is the new media).
        let mut svg_part: Option<Vec<u8>> = None;
        // "Insert SVG": the same as inserting the file as a picture.
        if let PictureCommand::PictureInsertSvg { data, name } = &cmd {
            let bytes = pt::decode_data(data).filter(|b| pt::is_svg(b));
            if let Some(b) = bytes {
                return self.insert_image(b, name);
            }
            let mut r = self.query_result()?;
            r.error = Some("badImage".into());
            return Ok(r);
        }
        // CORE-PIC-002: the picture a background removal works on (the original when the
        // background was removed before).
        let source = picture.as_ref().and_then(|p| {
            let doc = self.document()?;
            p.format
                .as_ref()
                .and_then(|f| f.removal.as_ref())
                .and_then(|r| {
                    doc.media
                        .get(&r.original)
                        .map(|d| (r.original.clone(), d.clone()))
                })
                .filter(|(_, d)| crate::picture_bg::removable(d))
                .or_else(|| {
                    doc.media
                        .get(&p.media)
                        .map(|d| (p.media.clone(), d.clone()))
                })
        });
        let s = self.session.as_mut().ok_or(EngineError::NoDocument)?;
        let edits = !matches!(
            cmd,
            PictureCommand::PictureInfo
                | PictureCommand::PicturePreviews { .. }
                | PictureCommand::PictureArtisticPreviews { .. }
                | PictureCommand::PictureBackgroundPreview(_)
        );
        let res: std::result::Result<(), String> = if read_only && edits {
            Err(crate::security::READ_ONLY.into())
        } else {
            let need = |p: Option<&Image>| p.cloned().ok_or_else(|| "noPicture".to_owned());
            let run =
                |r: bo_edit::Result<bo_edit::Selection>| r.map(|_| ()).map_err(|e| e.to_string());
            match cmd {
                // "Insert SVG" returned above.
                PictureCommand::PictureInfo | PictureCommand::PictureInsertSvg { .. } => Ok(()),
                PictureCommand::PictureWrap { wrap } => need(object.as_ref()).and_then(|img| {
                    let anchor = crate::doc_chart::anchor_for(&wrap, img.anchor.as_ref())
                        .map_err(|_| "badWrap".to_owned())?;
                    run(s.update_drawing_object(|img| {
                        img.anchor = anchor;
                        crate::doc_drawing_layout::follow_outline(img);
                    }))
                }),
                PictureCommand::PicturePosition { position } => need(object.as_ref())
                    .and_then(|img| place(&position, img.anchor.as_ref()))
                    .and_then(|anchor| run(s.update_drawing_object(|img| img.anchor = anchor))),
                PictureCommand::PictureAlign { align, page } => need(object.as_ref())
                    .and_then(|img| aligned(&align, page, img.anchor.as_ref()))
                    .and_then(|anchor| {
                        run(s.update_drawing_object(|img| img.anchor = Some(anchor)))
                    }),
                PictureCommand::PictureSize { width, height } => {
                    let side = |v: f32| Emu::from_pt(v.clamp(1.0, 1_584.0));
                    if width.is_finite() && height.is_finite() {
                        need(object.as_ref()).and_then(|_| {
                            run(s.update_drawing_object(|img| {
                                img.width = side(width);
                                img.height = side(height);
                            }))
                        })
                    } else {
                        Err("badSize".into())
                    }
                }
                PictureCommand::PictureRotate { degrees } => {
                    turnable(object.as_ref()).and_then(|()| {
                        run(s.update_drawing_object(|img| {
                            img.rotation = (img.rotation + degrees * 60_000).rem_euclid(21_600_000);
                        }))
                    })
                }
                PictureCommand::PictureOrder { order } => {
                    // Shapes and text boxes too: they share the layers of the pictures.
                    need(object.as_ref()).and_then(|img| {
                        if img.anchor.is_none() {
                            // An inline picture moves with the text (the reference
                            // dims the commands for it).
                            return Err("inlinePicture".to_owned());
                        }
                        s.restack_picture(&order)
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    })
                }
                // Round 18: Shape Format › Shape Fill / Shape Outline / Edit Shape.
                PictureCommand::PictureShapeFill { color } => shape_of(s.tools_shape().as_ref())
                    .and_then(|()| {
                        let fill = if color == "none" {
                            None
                        } else {
                            Some(bo_model::Color::from_hex(&color).ok_or("badColor")?)
                        };
                        run(s.update_shape(|img| {
                            if let Some(sh) = img.shape.as_mut() {
                                sh.fill = fill;
                                // Round 20: a colour replaces a gradient / picture fill.
                                if let Some(st) = sh.style.as_deref_mut() {
                                    st.gradient = None;
                                    st.picture = None;
                                    if st.is_empty() {
                                        sh.style = None;
                                    }
                                }
                            }
                        }))
                    }),
                PictureCommand::PictureShapeOutline {
                    color,
                    weight,
                    dash,
                } => shape_of(s.tools_shape().as_ref()).and_then(|()| {
                    let color = match color.as_deref() {
                        Some("none") => Some(None),
                        Some(c) => Some(Some(bo_model::Color::from_hex(c).ok_or("badColor")?)),
                        None => None,
                    };
                    run(s.update_shape(|img| {
                        let Some(sh) = img.shape.as_mut() else { return };
                        if color == Some(None) {
                            sh.line = None;
                            return;
                        }
                        let mut line = sh.line.clone().unwrap_or(bo_model::ShapeLine {
                            width: Emu(9525),
                            color: bo_model::Color { r: 0, g: 0, b: 0 },
                            dash: None,
                        });
                        if let Some(Some(c)) = color {
                            line.color = c;
                        }
                        if let Some(w) = weight {
                            line.width =
                                Emu((f64::from(w.clamp(0.25, 72.0)) * EMU_PT).round() as i64);
                        }
                        if let Some(d) = &dash {
                            line.dash = (d != "solid").then(|| d.clone());
                        }
                        sh.line = Some(line);
                    }))
                }),
                PictureCommand::PictureShapePreset { preset } => {
                    if bo_drawingml::preset(&preset).is_none() {
                        Err("badShape".into())
                    } else {
                        shape_of(s.tools_shape().as_ref()).and_then(|()| {
                            run(s.update_shape(|img| {
                                if let Some(sh) = img.shape.as_mut() {
                                    sh.preset.clone_from(&preset);
                                    sh.adjust.clear();
                                    // A freeform (Edit Points) becomes the preset.
                                    if let Some(st) = sh.style.as_mut() {
                                        st.cust_geom = None;
                                    }
                                }
                                // Tight text follows the new outline.
                                if let Some(a) = img.anchor.as_mut() {
                                    a.polygon = None;
                                    a.polygon_points.clear();
                                }
                                crate::doc_drawing_layout::follow_outline(img);
                            }))
                        })
                    }
                }
                PictureCommand::PictureFlip { axis } => {
                    if axis == "horizontal" || axis == "vertical" {
                        turnable(object.as_ref()).and_then(|()| {
                            run(s.update_drawing_object(|img| {
                                if let Some(sh) = img.shape.as_mut() {
                                    if axis == "horizontal" {
                                        sh.flip_h = !sh.flip_h;
                                    } else {
                                        sh.flip_v = !sh.flip_v;
                                    }
                                    return;
                                }
                                let mut f = format_of(img);
                                if axis == "horizontal" {
                                    f.flip_h = !f.flip_h;
                                } else {
                                    f.flip_v = !f.flip_v;
                                }
                                set_format(img, f);
                            }))
                        })
                    } else {
                        Err("badAxis".into())
                    }
                }
                PictureCommand::PicturePreviews { presets, size } => {
                    if let Some(img) = &picture {
                        if let Some(d) = s.doc().media.get(&img.media) {
                            previews = pt::previews(d, &presets, size.unwrap_or(96));
                        }
                    }
                    Ok(())
                }
                PictureCommand::PictureArtisticPreviews { size } => {
                    let data = picture.as_ref().and_then(|p| s.doc().media.get(&p.media));
                    if let Some(d) = data {
                        previews = pt::artistic_previews(d, size.unwrap_or(96));
                    }
                    Ok(())
                }
                PictureCommand::PictureFx { fx } => need(picture.as_ref()).and_then(|_| {
                    run(s.update_picture(None, |img| {
                        let mut f = format_of(img);
                        f.fx = fx.clamped();
                        set_format(img, f);
                    }))
                }),
                PictureCommand::PictureCrop { crop, keep_frame } => {
                    if crop[0] + crop[2] >= PCT as i32 || crop[1] + crop[3] >= PCT as i32 {
                        Err("badCrop".into())
                    } else {
                        need(picture.as_ref()).and_then(|_| {
                            run(s.update_picture(None, |img| {
                                if keep_frame {
                                    img.crop = crop.iter().any(|v| *v != 0).then_some(crop);
                                } else {
                                    recrop(img, Some(crop));
                                }
                            }))
                        })
                    }
                }
                PictureCommand::PictureCropAspect { ratio } => {
                    match (aspect_ratio(&ratio), pixels) {
                        (Some((rw, rh)), Some((iw, ih))) => run(s.update_picture(None, |img| {
                            let c = aspect_crop(iw, ih, rw, rh);
                            img.crop = c.iter().any(|v| *v != 0).then_some(c);
                            img.height = Emu((img.width.0 as f64 * rh / rw).round() as i64);
                        })),
                        (None, _) => Err("badRatio".into()),
                        _ => Err("noPicture".into()),
                    }
                }
                PictureCommand::PictureCropShape { preset } => {
                    if bo_drawingml::preset(&preset).is_none() {
                        Err("badShape".into())
                    } else {
                        need(picture.as_ref()).and_then(|_| {
                            run(s.update_picture(None, |img| {
                                let mut f = format_of(img);
                                f.shape = (preset != "rect").then(|| preset.clone());
                                set_format(img, f);
                            }))
                        })
                    }
                }
                PictureCommand::PictureFill | PictureCommand::PictureFit => {
                    let fill = matches!(cmd, PictureCommand::PictureFill);
                    match pixels {
                        Some((iw, ih)) => run(s.update_picture(None, |img| {
                            let (fw, fh) = (img.width.0 as f64, img.height.0 as f64);
                            if fill {
                                let c = fill_crop(iw, ih, fw, fh);
                                img.crop = c.iter().any(|v| *v != 0).then_some(c);
                            } else {
                                let (w, h) = fit_size(iw, ih, fw, fh);
                                img.width = Emu(w.round() as i64);
                                img.height = Emu(h.round() as i64);
                                img.crop = None;
                            }
                        })),
                        None => Err("noPicture".into()),
                    }
                }
                PictureCommand::PictureCompress(spec) => {
                    let opts = spec.options();
                    let targets: Vec<Image> = if spec.all {
                        // Headers and footers too (CORE-PIC-001).
                        let mut all = s.body_pictures();
                        all.extend(s.header_footer_pictures());
                        all
                    } else {
                        picture.iter().cloned().collect()
                    };
                    // One new part per media part (its largest display size).
                    let mut by_media: BTreeMap<String, Uses> = BTreeMap::new();
                    for img in &targets {
                        let e = by_media
                            .entry(img.media.clone())
                            .or_insert((0.0, 0.0, img.crop, 0));
                        e.0 = e.0.max(img.width.0 as f64 / EMU_PT);
                        e.1 = e.1.max(img.height.0 as f64 / EMU_PT);
                        if e.2 != img.crop {
                            e.2 = None;
                        }
                        e.3 += 1;
                    }
                    let mut rep = CompressReport::default();
                    let mut swaps = Vec::new();
                    let mut names: Vec<String> = Vec::new();
                    for (media, (w, h, crop, uses)) in by_media {
                        let Some(data) = s.doc().media.get(&media).cloned() else {
                            continue;
                        };
                        // Cropped areas go only when every use shows the same crop.
                        let mut o = opts;
                        o.drop_cropped &= crop.is_some() || uses == 1;
                        let Some(c) = bo_raster::picfx::compress(&data, crop, w, h, &o) else {
                            continue;
                        };
                        rep.pictures += uses;
                        rep.before += data.len();
                        rep.after += c.bytes.len();
                        let ext = if c.jpeg { "jpeg" } else { "png" };
                        let mut n = s.part_number_start(s.doc().media.len() + 1);
                        let name = loop {
                            let cand = format!("/word/media/image{n}.{ext}");
                            if !s.doc().media.contains_key(&cand) && !names.contains(&cand) {
                                break cand;
                            }
                            n += 1;
                        };
                        names.push(name.clone());
                        swaps.push(MediaSwap {
                            old: media,
                            new: name,
                            bytes: Arc::new(c.bytes),
                            clear_crop: c.crop_applied,
                        });
                    }
                    report = Some(rep);
                    if swaps.is_empty() {
                        Ok(())
                    } else {
                        run(s.replace_media(swaps))
                    }
                }
                PictureCommand::PictureChange { data, name } => match (
                    picture.as_ref(),
                    pt::decode_data(&data).and_then(|b| {
                        if pt::is_svg(&b) {
                            // An SVG: its PNG fallback shows, the SVG goes with it.
                            let (png, _, _) = svg_fallback(&b)?;
                            svg_part = Some(b);
                            Some((png, "png", "image/png"))
                        } else {
                            pt::drawable(b)
                        }
                    }),
                ) {
                    (None, _) => Err("noPicture".into()),
                    (_, None) => Err("badImage".into()),
                    (Some(_), Some((bytes, ext, _))) => {
                        match crate::edit::image_size(&bytes) {
                            None => Err("badImage".into()),
                            Some((iw, ih)) => {
                                let media = s.new_media_name(ext);
                                let svg = svg_part
                                    .take()
                                    .map(|b| (s.new_media_name("svg"), Arc::new(b)));
                                let svg_name = svg.as_ref().map(|(n, _)| n.clone());
                                let mut parts = vec![(media, Arc::new(bytes))];
                                parts.extend(svg);
                                run(s.update_picture_parts(parts, |img| {
                                    // Same box, no distortion: crop to fill it.
                                    let c = fill_crop(
                                        f64::from(iw),
                                        f64::from(ih),
                                        img.width.0 as f64,
                                        img.height.0 as f64,
                                    );
                                    img.crop = c.iter().any(|v| *v != 0).then_some(c);
                                    // A removed background belonged to the old picture.
                                    let mut f = format_of(img);
                                    f.removal = None;
                                    f.svg = svg_name;
                                    set_format(img, f);
                                    if !name.is_empty() {
                                        img.description.clone_from(&name);
                                    }
                                }))
                            }
                        }
                    }
                },
                PictureCommand::PictureReset { size } => need(picture.as_ref()).and_then(|_| {
                    run(s.update_picture(None, |img| {
                        if size {
                            if let Some((iw, ih)) = pixels {
                                // 96 pixels per inch.
                                img.width = Emu((iw * EMU_PER_PX).round() as i64);
                                img.height = Emu((ih * EMU_PER_PX).round() as i64);
                            }
                            img.crop = None;
                        } else {
                            recrop(img, None);
                        }
                        // A removed background comes back (CORE-PIC-002).
                        if let Some(r) = img.format.as_ref().and_then(|f| f.removal.as_ref()) {
                            img.media = r.original.clone();
                        }
                        img.format = None;
                    }))
                }),
                PictureCommand::PictureBackgroundPreview(spec) => {
                    background = source.as_ref().and_then(|(_, d)| {
                        crate::picture_bg::preview(d, &spec, &crate::picture_bg::clock_ms)
                    });
                    background
                        .as_ref()
                        .map(|_| ())
                        .ok_or_else(|| "noPicture".to_owned())
                }
                PictureCommand::PictureRemoveBackground(spec) => match &source {
                    None => Err("noPicture".into()),
                    Some((original, data)) => match crate::picture_bg::remove(data, &spec) {
                        None => Err("badImage".into()),
                        Some(png) => {
                            let media = s.new_media_name("png");
                            let original = original.clone();
                            run(s.update_picture(Some((media, Arc::new(png))), |img| {
                                let mut f = format_of(img);
                                // [MS-ODRAWXML] a14:imgLayer (original) + a14:backgroundRemoval.
                                f.removal = Some(Box::new(RemovedBackground {
                                    original,
                                    settings: spec.settings(),
                                }));
                                set_format(img, f);
                            }))
                        }
                    },
                },
                // CORE-PIC-001: an SVG picture becomes a group of freeform shapes (one undo
                // step); its PNG fallback and SVG parts go when nothing else shows them.
                PictureCommand::PictureToShapes => match picture.as_ref() {
                    None => Err("noPicture".into()),
                    Some(img) => match img
                        .format
                        .as_ref()
                        .and_then(|f| f.svg.as_ref())
                        .and_then(|n| s.doc().media.get(n).cloned())
                        .and_then(|svg| svg_group_tree(&svg))
                    {
                        None => Err("notSvg".into()),
                        Some(tree) => {
                            let mut n = s.part_number_start(1);
                            let name = loop {
                                let cand = bo_model::diagram::group_name("/word", n);
                                if !s.doc().media.contains_key(&cand) {
                                    break cand;
                                }
                                n += 1;
                            };
                            run(s.update_picture(Some((name, Arc::new(tree))), |img| {
                                img.format = None;
                                img.crop = None;
                                img.src = None;
                            }))
                        }
                    },
                },
            }
        };
        if let Err(e) = res {
            error = Some(e);
        }
        let dirty = self.relayout()?;
        let mut r = self.story_result(dirty, error)?;
        r.picture = self
            .doc_picture_info(previews, report)
            .map(|mut i| {
                i.background = background;
                i
            })
            .map(Box::new);
        r.collab = self.collab_after_edit();
        Ok(r)
    }

    /// Picture tools state of the document picture at the selection.
    fn doc_picture_info(
        &self,
        previews: Vec<String>,
        report: Option<CompressReport>,
    ) -> Option<PictureInfo> {
        let img = self
            .session
            .as_ref()
            .and_then(bo_edit::Session::tools_picture);
        let Some(img) = img else {
            return report.map(|r| PictureInfo {
                compressed: Some(r),
                ..PictureInfo::default()
            });
        };
        let data = self.document()?.media.get(&img.media)?;
        let f = format_of(&img);
        let mut i = pt::info(
            &img.media,
            data,
            f.fx,
            img.crop,
            f.shape.as_deref(),
            (img.width.0 as f64 / EMU_PT, img.height.0 as f64 / EMU_PT),
        );
        i.previews = previews;
        i.compressed = report;
        // An SVG picture can be converted to shapes.
        i.svg = f
            .svg
            .as_ref()
            .is_some_and(|n| self.document().is_some_and(|d| d.media.contains_key(n)));
        i.removal = f
            .removal
            .as_ref()
            .map(|r| crate::picture_bg::RemovalSpec::from_settings(&r.settings));
        Some(i)
    }
}

#[cfg(test)]
mod shape_format18_tests {
    use crate::Engine;

    /// Round 18: Shape Format › Shape Fill / Outline / Edit Shape write the shape and
    /// survive a .docx round trip (§20.1.8.54 solidFill, §20.1.2.2.24 ln, §20.1.9.18).
    #[test]
    fn shape_fill_outline_and_preset_round_trip() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("s.docx").expect("doc");
        for json in [
            r#"{"cmd":"insertShape","preset":"rect","width":100,"height":50}"#,
            r#"{"cmd":"move","motion":"left","extend":true}"#,
        ] {
            e.command_json(json).expect("command");
        }
        for json in [
            r#"{"cmd":"pictureShapeFill","color":"FF0000"}"#,
            r#"{"cmd":"pictureShapeOutline","color":"0070C0","weight":3,"dash":"dash"}"#,
            r#"{"cmd":"pictureShapePreset","preset":"ellipse"}"#,
        ] {
            let cmd = crate::picture_tools::PictureCommand::parse(
                &serde_json::from_str(json).expect("json"),
            )
            .expect("picture command");
            let r = e.doc_picture_command(cmd).expect("run");
            assert_eq!(r.error, None, "{json}");
        }
        let bytes = e.save_docx().expect("save");
        let mut back = Engine::with_bundled_fonts();
        back.open(&bytes, "s.docx").expect("open");
        let shape = back
            .document()
            .and_then(|d| {
                d.sections[0].blocks.iter().find_map(|b| match b {
                    bo_model::Block::Paragraph(p) => p.runs.iter().find_map(|r| {
                        r.content.iter().find_map(|c| match c {
                            bo_model::RunContent::Image(i) => i.shape.as_deref().cloned(),
                            _ => None,
                        })
                    }),
                    _ => None,
                })
            })
            .expect("shape");
        assert_eq!(shape.preset, "ellipse");
        assert_eq!(shape.fill.map(|c| (c.r, c.g, c.b)), Some((255, 0, 0)));
        let line = shape.line.expect("line");
        assert_eq!((line.width.0, line.dash.as_deref()), (38_100, Some("dash")));
        assert_eq!((line.color.r, line.color.g, line.color.b), (0, 0x70, 0xC0));
    }
}
