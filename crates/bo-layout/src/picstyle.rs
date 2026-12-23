//! Page items of a picture with a picture style (BlueDoc round 19): the effect images
//! (outer shadow, glow, reflection) around the picture, the picture itself with its
//! in-place effects (artistic effect, inner shadow, bevel, soft edges, 3-D rotation) and the
//! Picture Border (ECMA-376 Part 1, §20.1.2.2.24 ln) — see `bo_model::picture_style`.
//! Without a style the picture is one image item, as before.

use crate::types::{Layer, PageItem};
use bo_model::picture::FX_MARK;
use bo_model::picture_style::frac;
use bo_model::{Color, Image};

const EMU_PT: f64 = 12_700.0;

fn pt(emu: i64) -> f64 {
    emu as f64 / EMU_PT
}

fn push_token(id: &mut String, tok: &str) {
    if id.contains(FX_MARK) {
        id.push(';');
    } else {
        id.push_str(FX_MARK);
    }
    id.push_str(tok);
}

fn hex(c: u32) -> String {
    format!("{:06X}", c & 0xFF_FFFF)
}

/// §20.4.2.6 effectExtent of a picture in points (l, t, r, b): an inline picture's line
/// makes room for its effects (round 19).
pub(crate) fn extent_pt(img: &Image) -> [f32; 4] {
    #[allow(clippy::cast_possible_truncation)]
    img.format
        .as_deref()
        .and_then(|f| f.effect_extent)
        .map_or([0.0; 4], |e| e.map(|v| pt(v) as f32))
}

/// The items of picture `img` drawn into the box (`x`, `y`, `w`, `h`) points.
#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
pub(crate) fn picture_items(
    img: &Image,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    layer: Layer,
    alpha: f32,
    z: u32,
) -> Vec<PageItem> {
    // Layout round 11: a picture whose artistic effect has a rendered copy ([MS-ODRAWXML]
    // a14:imgLayer — the blip is the copy drawn with the effect, the layer the original,
    // often an HD Photo `.wdp` part) shows that copy, as the reference does; the effect is
    // not applied a second time.
    let rendered = img
        .format
        .as_deref()
        .and_then(|f| f.artistic.as_ref())
        .and_then(|a| a.rendered.as_deref());
    let media = match (rendered, img.format.as_deref()) {
        (Some(r), Some(f)) => bo_model::picture::display_id(r, f, img.crop),
        _ => img.display_id(),
    };
    let crop = crate::blocks::crop_of(img);
    let rotation = crate::blocks::rotation_of(img);
    let item =
        |x: f32, y: f32, w: f32, h: f32, media: String, crop: Option<[f32; 4]>| PageItem::Image {
            x,
            y,
            w,
            h,
            media,
            crop,
            rotation,
            layer,
            alpha,
            z,
            body: false,
        };
    let Some(f) = img.format.as_deref() else {
        return vec![item(x, y, w, h, media, crop)];
    };
    let fx = f.effects.as_deref().filter(|e| !e.is_empty());
    if fx.is_none() && f.line.is_none() && (f.artistic.is_none() || rendered.is_some()) {
        return vec![item(x, y, w, h, media, crop)];
    }
    let (wf, hf) = (f64::from(w.max(0.01)), f64::from(h.max(0.01)));
    let crop_tok = crop.map(|c| {
        let c = c.map(|v| frac(f64::from(v)));
        format!("crop={},{},{},{}", c[0], c[1], c[2], c[3])
    });
    // The visible picture as the source of effect images.
    let mut base = media.clone();
    if let Some(t) = &crop_tok {
        push_token(&mut base, t);
    }
    let mut out = Vec::new();
    if let Some(e) = fx {
        if let Some(s) = e.shadow.as_ref().filter(|s| !s.inner) {
            let blur = pt(s.blur);
            let (sin, cos) = (f64::from(s.dir) / 60_000.0).to_radians().sin_cos();
            let (dx, dy) = (pt(s.dist) * cos, pt(s.dist) * sin);
            let (sx, sy) = (
                f64::from(if s.sx == 0 { 100_000 } else { s.sx }) / 100_000.0,
                f64::from(if s.sy == 0 { 100_000 } else { s.sy }) / 100_000.0,
            );
            let mut id = base.clone();
            push_token(
                &mut id,
                &format!(
                    "shadow={},{},{},{},{},{}",
                    hex(s.color),
                    s.alpha,
                    frac(blur / wf),
                    frac(blur / hf),
                    frac(blur / wf),
                    frac(blur / hf)
                ),
            );
            let (sw, sh) = (wf * sx, hf * sy);
            let (cx, cy) = (f64::from(x) + wf / 2.0 + dx, f64::from(y) + hf / 2.0 + dy);
            // §20.1.8.49 algn (default b): scaled about the bottom edge.
            let cy = cy + (hf - sh) / 2.0;
            out.push(item(
                (cx - sw / 2.0 - blur * sx) as f32,
                (cy - sh / 2.0 - blur * sy) as f32,
                (sw + 2.0 * blur * sx) as f32,
                (sh + 2.0 * blur * sy) as f32,
                id,
                None,
            ));
        }
        if let Some(g) = &e.glow {
            let r = pt(g.rad);
            let mut id = base.clone();
            push_token(
                &mut id,
                &format!(
                    "glow={},{},{},{}",
                    hex(g.color),
                    g.alpha,
                    frac(r / wf),
                    frac(r / hf)
                ),
            );
            out.push(item(
                (f64::from(x) - r) as f32,
                (f64::from(y) - r) as f32,
                (wf + 2.0 * r) as f32,
                (hf + 2.0 * r) as f32,
                id,
                None,
            ));
        }
    }
    // The picture with its in-place effects.
    let mut main_tokens: Vec<String> = Vec::new();
    if let Some(a) = f.artistic.as_ref().filter(|_| rendered.is_none()) {
        main_tokens.push(format!("art={}@{}", a.name, a.amount()));
    }
    if let Some(e) = fx {
        if let Some(s) = e.shadow.as_ref().filter(|s| s.inner) {
            let blur = pt(s.blur);
            let (sin, cos) = (f64::from(s.dir) / 60_000.0).to_radians().sin_cos();
            let (dx, dy) = (pt(s.dist) * cos, pt(s.dist) * sin);
            main_tokens.push(format!(
                "ish={},{},{},{},{},{}",
                hex(s.color),
                s.alpha,
                frac(blur / wf),
                frac(blur / hf),
                frac(dx / wf),
                frac(dy / hf)
            ));
        }
        if let Some(b) = &e.bevel {
            main_tokens.push(format!(
                "bevel={},{}",
                frac(pt(b.w) / wf),
                frac(pt(b.w) / hf)
            ));
        }
        if let Some(r) = e.soft_edge.filter(|r| *r > 0) {
            main_tokens.push(format!("soft={},{}", frac(pt(r) / wf), frac(pt(r) / hf)));
        }
        if let Some(c) = &e.camera {
            main_tokens.push(format!("cam={c}"));
        }
    }
    let (main_id, main_crop) = if main_tokens.is_empty() {
        (media.clone(), crop)
    } else {
        let mut id = base.clone();
        for t in &main_tokens {
            push_token(&mut id, t);
        }
        (id, None)
    };
    if let Some(r) = fx.and_then(|e| e.reflection.as_ref()) {
        let mut id = main_id.clone();
        if main_crop.is_some() {
            id.clone_from(&base);
        }
        let blur = pt(r.blur);
        push_token(
            &mut id,
            &format!(
                "refl={},{},{},{},{}",
                r.st_a,
                r.end_a,
                r.end_pos,
                frac(blur / wf),
                frac(blur / hf)
            ),
        );
        out.push(item(x, y + h + pt(r.dist) as f32, w, h, id, None));
    }
    let main_at = out.len();
    out.push(item(x, y, w, h, main_id, main_crop));
    if let Some(l) = &f.line {
        let width = (pt(l.width) as f32).max(0.25);
        let color = Color {
            r: ((l.color >> 16) & 255) as u8,
            g: ((l.color >> 8) & 255) as u8,
            b: (l.color & 255) as u8,
        };
        let style = match l.dash.as_deref() {
            Some("sysDot" | "dot") => "dotted",
            Some(_) => "dashed",
            None => "single",
        };
        // Layout round 11: the reference draws a picture's border outside the picture
        // (6 pt border of a picture at x 72…222: ink 66…72 and 222…228; 2 pt: 270…272),
        // for every crop shape; turned with the picture.
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (s, c) = rotation.to_radians().sin_cos();
        let turn = |px: f32, py: f32| {
            let (dx, dy) = (px - cx, py - cy);
            (cx + dx * c - dy * s, cy + dx * s + dy * c)
        };
        // Round 22: a picture cropped to a shape (§20.1.9.18 prstGeom of pic:spPr) has its
        // outline along that shape, not the box.
        if let Some(segs) = f.shape.as_deref().filter(|p| *p != "rect").and_then(|p| {
            shape_outline(p, w, h, &|px, py| {
                let (tx, ty) = turn(x + px, y + py);
                (tx - x, ty - y)
            })
        }) {
            // Outside the shape: stroked twice as wide under the picture, which hides the
            // inner half.
            out.insert(
                main_at,
                PageItem::Shape {
                    x,
                    y,
                    w,
                    h,
                    paths: vec![crate::types::ShapePath {
                        segs,
                        fill: None,
                        stroke: Some((width * 2.0, color, l.dash.clone())),
                        style: None,
                    }],
                    source: crate::types::LineSource::Other,
                    layer,
                    alpha: 1.0,
                    z,
                },
            );
            return out;
        }
        // BlueDoc round 28: a compound / joined border (§20.1.10.15 cmpd, §20.1.8.52 round,
        // §20.1.8.9 bevel) is a closed path around the box, outside it by half the width.
        if (!l.compound.is_empty() && l.compound != "sng") || !l.join.is_empty() {
            use crate::types::PathCmd;
            let o = width / 2.0;
            let corners = [
                turn(x - o, y - o),
                turn(x + w + o, y - o),
                turn(x + w + o, y + h + o),
                turn(x - o, y + h + o),
            ];
            let mut segs = vec![PathCmd::M(corners[0].0 - x, corners[0].1 - y)];
            for c in &corners[1..] {
                segs.push(PathCmd::L(c.0 - x, c.1 - y));
            }
            segs.push(PathCmd::Z);
            let fmt = bo_model::shape_style::LineFormat {
                cap: l.cap.clone(),
                join: if l.join.is_empty() {
                    "miter".into()
                } else {
                    l.join.clone()
                },
                compound: l.compound.clone(),
                ..Default::default()
            };
            let style = crate::types::PathStyle {
                line: Some(Box::new(crate::linefmt::deco(&fmt, width, w, h))),
                ..Default::default()
            };
            out.push(PageItem::Shape {
                x,
                y,
                w,
                h,
                paths: vec![crate::types::ShapePath {
                    segs,
                    fill: None,
                    stroke: Some((width, color, l.dash.clone())),
                    style: Some(Box::new(style)),
                }],
                source: crate::types::LineSource::Other,
                layer,
                alpha: 1.0,
                z,
            });
            return out;
        }
        let pts = [
            turn(x, y),
            turn(x + w, y),
            turn(x + w, y + h),
            turn(x, y + h),
        ];
        for i in 0..4 {
            let (a, b) = (pts[i], pts[(i + 1) % 4]);
            // Each side moved out by half the width and run on by the width, so the
            // outer corners are square.
            let len = ((b.0 - a.0).hypot(b.1 - a.1)).max(1e-3);
            let (ux, uy) = ((b.0 - a.0) / len * width, (b.1 - a.1) / len * width);
            // Outward normal of a clockwise side (y down), half the width long.
            let (nx, ny) = (uy / 2.0, -ux / 2.0);
            out.push(PageItem::Rule {
                x1: a.0 - ux + nx,
                y1: a.1 - uy + ny,
                x2: b.0 + ux + nx,
                y2: b.1 + uy + ny,
                width,
                color,
                style: style.to_owned(),
            });
        }
    }
    out
}

/// The outline of preset geometry `prst` (§20.1.9.18) over a `w` × `h` box, each point
/// mapped by `tf`; `None` for unknown presets.
fn shape_outline(
    prst: &str,
    w: f32,
    h: f32,
    tf: &dyn Fn(f32, f32) -> (f32, f32),
) -> Option<Vec<crate::types::PathCmd>> {
    use crate::types::PathCmd;
    use bo_drawingml::geom::Seg;
    let geom = bo_drawingml::geom::eval_preset(prst, &[], f64::from(w), f64::from(h))?.ok()?;
    let f = |x: f64, y: f64| tf(x as f32, y as f32);
    let mut out = Vec::new();
    for p in geom.paths.iter().filter(|p| p.stroke) {
        for s in &p.segs {
            out.push(match *s {
                Seg::Move(x, y) => {
                    let (x, y) = f(x, y);
                    PathCmd::M(x, y)
                }
                Seg::Line(x, y) => {
                    let (x, y) = f(x, y);
                    PathCmd::L(x, y)
                }
                Seg::Quad(a, b, x, y) => {
                    let ((a, b), (x, y)) = (f(a, b), f(x, y));
                    PathCmd::Q(a, b, x, y)
                }
                Seg::Cubic(a, b, c, d, x, y) => {
                    let ((a, b), (c, d), (x, y)) = (f(a, b), f(c, d), f(x, y));
                    PathCmd::C(a, b, c, d, x, y)
                }
                Seg::Close => PathCmd::Z,
            });
        }
    }
    (!out.is_empty()).then_some(out)
}

/// Mark the pictures among `items` as the body's: views that fade headers and footers
/// leave them at full strength.
pub(crate) fn mark_body(items: &mut [PageItem]) {
    for it in items {
        if let PageItem::Image { body, .. } = it {
            *body = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::picture::PictureFormat;
    use bo_model::picture_style::{PicArtistic, PicLine};

    fn picture(format: PictureFormat) -> Image {
        Image {
            label: None,
            media: "/word/media/image1.png".into(),
            width: bo_model::Emu::from_pt(150.0),
            height: bo_model::Emu::from_pt(100.0),
            anchor: None,
            crop: None,
            rotation: 0,
            description: String::new(),
            shape: None,
            format: Some(Box::new(format)),
            ole: None,
            src: None,
        }
    }

    /// Layout round 11: the reference draws a picture's border outside the picture
    /// (6 pt border of a picture at x 72…222: ink 66…72 and 222…228).
    #[test]
    fn picture_border_is_drawn_outside_the_picture() {
        let line = PicLine {
            color: 0xC0_4020,
            width: 76_200,
            dash: None,
            ..PicLine::default()
        };
        let img = picture(PictureFormat {
            line: Some(line.clone()),
            ..PictureFormat::default()
        });
        let items = picture_items(&img, 72.0, 72.0, 150.0, 100.0, Layer::Front, 1.0, 0);
        let left = items
            .iter()
            .find_map(|i| match *i {
                PageItem::Rule { x1, x2, width, .. } if (x1 - x2).abs() < 0.01 && x1 < 100.0 => {
                    Some((x1, width))
                }
                _ => None,
            })
            .unwrap_or_default();
        // Centre line 3 pt outside the left edge: ink from 66 to 72.
        assert!(
            (left.0 - 69.0).abs() < 0.01 && (left.1 - 6.0).abs() < 0.01,
            "{left:?}"
        );
        // A picture cropped to an ellipse: its outline stroked twice as wide under the
        // picture, which hides the inner half.
        let img = picture(PictureFormat {
            line: Some(line),
            shape: Some("ellipse".into()),
            ..PictureFormat::default()
        });
        let items = picture_items(&img, 72.0, 72.0, 150.0, 100.0, Layer::Front, 1.0, 0);
        let border = items
            .iter()
            .position(|i| matches!(i, PageItem::Shape { .. }))
            .unwrap_or(usize::MAX);
        let main = items
            .iter()
            .position(|i| matches!(i, PageItem::Image { .. }))
            .unwrap_or(0);
        assert!(border < main, "{items:?}");
        let PageItem::Shape { paths, .. } = &items[border] else {
            unreachable!()
        };
        assert!(paths[0]
            .stroke
            .as_ref()
            .is_some_and(|s| (s.0 - 12.0).abs() < 0.01));
    }

    /// Layout round 11: a picture whose artistic effect has a rendered copy (the blip the
    /// reference wrote, the original being in a14:imgLayer) draws that copy as it is.
    #[test]
    fn artistic_effect_with_a_rendered_copy_draws_the_copy() {
        let img = picture(PictureFormat {
            artistic: Some(PicArtistic {
                name: "artisticPencilSketch".into(),
                attrs: Vec::new(),
                rendered: Some("/word/media/image2.png".into()),
                original: None,
            }),
            ..PictureFormat::default()
        });
        let items = picture_items(&img, 0.0, 0.0, 150.0, 100.0, Layer::Front, 1.0, 0);
        assert_eq!(items.len(), 1);
        let PageItem::Image { media, .. } = &items[0] else {
            unreachable!()
        };
        assert_eq!(media, "/word/media/image2.png");
        // Without a copy the effect is applied by BlueOffice.
        let img = picture(PictureFormat {
            artistic: Some(PicArtistic {
                name: "artisticPencilSketch".into(),
                attrs: Vec::new(),
                rendered: None,
                original: None,
            }),
            ..PictureFormat::default()
        });
        let items = picture_items(&img, 0.0, 0.0, 150.0, 100.0, Layer::Front, 1.0, 0);
        let PageItem::Image { media, .. } = &items[0] else {
            unreachable!()
        };
        assert!(media.contains("art=artisticPencilSketch"), "{media}");
    }
}
