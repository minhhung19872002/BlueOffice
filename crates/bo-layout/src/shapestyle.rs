//! Shape Format fills and effects of a shape (BlueDoc round 20, `bo_model::shape_style`):
//! the paths of a shape gain a gradient (ECMA-376 Part 1, §20.1.8.33 gradFill) or picture
//! (§20.1.8.14 blipFill) paint and transparency, and its effects (§20.1.8.26 effectLst)
//! become extra paths around it — an outer shadow and a glow as soft silhouettes, a
//! reflection mirrored below it with a fading paint, soft edges as copies clipped to inset
//! outlines, bevel and inner shadow as gradient overlays, a 3-D rotation as the outline
//! turned by the camera preset (§20.1.5.5). BlueOffice's own approximations, drawn with the
//! display list's existing commands so that every backend draws them.

use crate::types::{PaintStop, PathCmd, PathPaint, PathStyle, ShapePath};
use bo_model::picture_style::PicEffects;
use bo_model::shape_style::{camera_projection, opacity, ShapeGradient, ShapeStyle};
use bo_model::{Color, Document};

const EMU_PT: f64 = 12_700.0;

#[allow(clippy::cast_possible_truncation)]
fn pt(emu: i64) -> f32 {
    (emu as f64 / EMU_PT) as f32
}

fn rgb(c: u32) -> Color {
    Color {
        r: ((c >> 16) & 255) as u8,
        g: ((c >> 8) & 255) as u8,
        b: (c & 255) as u8,
    }
}

/// `segs` with every point mapped by `f`.
pub(crate) fn map_segs(segs: &[PathCmd], f: &dyn Fn(f32, f32) -> (f32, f32)) -> Vec<PathCmd> {
    segs.iter()
        .map(|s| match *s {
            PathCmd::M(x, y) => {
                let (x, y) = f(x, y);
                PathCmd::M(x, y)
            }
            PathCmd::L(x, y) => {
                let (x, y) = f(x, y);
                PathCmd::L(x, y)
            }
            PathCmd::Q(a, b, x, y) => {
                let ((a, b), (x, y)) = (f(a, b), f(x, y));
                PathCmd::Q(a, b, x, y)
            }
            PathCmd::C(a, b, c, d, x, y) => {
                let ((a, b), (c, d), (x, y)) = (f(a, b), f(c, d), f(x, y));
                PathCmd::C(a, b, c, d, x, y)
            }
            PathCmd::Z => PathCmd::Z,
        })
        .collect()
}

/// The paint of gradient `g` over a `w` × `h` box.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn gradient_paint(g: &ShapeGradient, w: f32, h: f32) -> PathPaint {
    let stops = g
        .stops
        .iter()
        .map(|s| {
            let Color { r, g, b } = rgb(s.color);
            let alpha = (opacity(s.alpha) * 255.0).round() as u8;
            let at = (s.pos.clamp(0, 100_000) as f32) / 100_000.0;
            (at, [r, g, b, alpha])
        })
        .collect();
    let stops: Vec<PaintStop> = bo_drawingml::gradient::shaded(stops)
        .into_iter()
        .map(|(at, [r, g, b, a])| {
            let c = u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b);
            (at, rgb(c), f32::from(a) / 255.0)
        })
        .collect();
    if g.kind == "linear" || g.kind.is_empty() {
        // §20.1.8.41 lin: the gradient line through the box centre at `ang`, spanning the
        // box's extent along it.
        let a = (f64::from(g.angle) / 60_000.0).to_radians();
        let (s, c) = (a.sin() as f32, a.cos() as f32);
        let half = f32::midpoint((w * c).abs(), (h * s).abs());
        let (cx, cy) = (w / 2.0, h / 2.0);
        PathPaint::Linear {
            x1: cx - half * c,
            y1: cy - half * s,
            x2: cx + half * c,
            y2: cy + half * s,
            stops,
        }
    } else {
        // §20.1.8.46 path: from the focus rectangle (fillToRect) outwards; shape paths
        // are drawn as circles reaching the farthest corner.
        let edges = g
            .focus
            .map(|v| (v.clamp(-100_000, 200_000) as f32) / 100_000.0);
        let [l, t, r, b] = edges;
        let (fx, fy) = (f32::midpoint(l, 1.0 - r) * w, f32::midpoint(t, 1.0 - b) * h);
        let far = [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)]
            .iter()
            .map(|(x, y)| (x - fx).hypot(y - fy))
            .fold(0.0f32, f32::max);
        let r = if g.kind == "circle" { far } else { far * 0.85 };
        PathPaint::Radial {
            cx: fx,
            cy: fy,
            r: r.max(0.5),
            stops,
            rect: (g.kind == "rect").then_some([w, h, edges[0], edges[1], edges[2], edges[3]]),
        }
    }
}

/// The paths of a `w` × `h` shape with style `style` (see the module docs). `paths` are the
/// shape's own paths with their solid fill and stroke.
#[allow(clippy::too_many_lines, clippy::cast_possible_truncation)]
pub(crate) fn styled(
    doc: &Document,
    style: &ShapeStyle,
    mut paths: Vec<ShapePath>,
    w: f32,
    h: f32,
) -> Vec<ShapePath> {
    let fx: Option<&PicEffects> = style.effects.as_ref().filter(|e| !e.is_empty());
    // 3-D rotation: the outline turned by the camera.
    if let Some(cam) = fx.and_then(|e| e.camera.as_deref()) {
        let proj = camera_projection(cam, f64::from(w), f64::from(h));
        let f = |x: f32, y: f32| {
            let (x, y) = proj(f64::from(x), f64::from(y));
            (x as f32, y as f32)
        };
        for p in &mut paths {
            p.segs = map_segs(&p.segs, &f);
        }
    }
    let fill_alpha = style.fill_alpha.map_or(1.0, opacity);
    let line_alpha = style.line_alpha.map_or(1.0, opacity);
    let paint = if let Some(g) = &style.gradient {
        Some(gradient_paint(g, w, h))
    } else if let Some(p) = &style.pattern {
        // §20.1.8.47 pattFill; an unknown preset is half and half.
        Some(PathPaint::Pattern {
            rect: [0.0, 0.0, w, h],
            tile: bo_drawingml::pattern::tile(&p.preset)
                .unwrap_or([0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55, 0xAA, 0x55]),
            fg: (rgb(p.fg), opacity(p.alpha[0])),
            bg: (rgb(p.bg), opacity(p.alpha[1])),
        })
    } else {
        style.picture.as_ref().map(|p| {
            let tile = p.tile.then(|| {
                let (tw, th) = doc
                    .media
                    .get(&p.media)
                    .and_then(|b| crate::page_fill::image_points(b))
                    .unwrap_or((64.0, 64.0));
                let k = if p.scale > 0 {
                    p.scale as f32 / 100_000.0
                } else {
                    1.0
                };
                ((tw * k).max(2.0), (th * k).max(2.0))
            });
            PathPaint::Picture {
                media: p.media.clone(),
                rect: [0.0, 0.0, w, h],
                tile,
                alpha: if p.alpha > 0 { opacity(p.alpha) } else { 1.0 },
            }
        })
    };
    // The silhouette of the shape: its filled paths (else every path).
    let mut outline: Vec<PathCmd> = paths
        .iter()
        .filter(|p| p.fill.is_some())
        .flat_map(|p| p.segs.iter().copied())
        .collect();
    if outline.is_empty() {
        outline = paths.iter().flat_map(|p| p.segs.iter().copied()).collect();
    }
    let base_color = paths.iter().find_map(|p| p.fill).or_else(|| {
        style
            .gradient
            .as_ref()
            .and_then(|g| g.stops.first())
            .map(|s| rgb(s.color))
    });
    let filled = base_color.is_some() || paint.is_some();
    let mut out: Vec<ShapePath> = Vec::new();
    let silhouette =
        |segs: Vec<PathCmd>, color: Color, alpha: f32, blur: Option<(f32, f32)>| ShapePath {
            segs,
            fill: Some(color),
            stroke: None,
            style: Some(Box::new(PathStyle {
                fill_alpha: alpha,
                blur,
                ..PathStyle::default()
            })),
        };
    if let Some(e) = fx {
        // §20.1.8.49 outerShdw: the silhouette scaled about the bottom edge (algn b), moved
        // by dist along dir, blurred by blurRad.
        if let Some(s) = e.shadow.as_ref().filter(|s| !s.inner) {
            let (sin, cos) = (f64::from(s.dir) / 60_000.0).to_radians().sin_cos();
            let (dx, dy) = (
                (f64::from(pt(s.dist)) * cos) as f32,
                (f64::from(pt(s.dist)) * sin) as f32,
            );
            let k = |v: i32| if v == 0 { 1.0 } else { v as f32 / 100_000.0 };
            let (sx, sy) = (k(s.sx), k(s.sy));
            let segs = map_segs(&outline, &|x, y| {
                (w / 2.0 + (x - w / 2.0) * sx + dx, h + (y - h) * sy + dy)
            });
            let blur = pt(s.blur);
            out.push(silhouette(
                segs,
                rgb(s.color),
                opacity(s.alpha) * fill_alpha.max(0.25),
                (blur > 0.0).then_some((blur, 0.0)),
            ));
        }
        // §20.1.8.32 glow: the outline grown by half the radius, blurred by it.
        if let Some(g) = &e.glow {
            let r = pt(g.rad);
            if r > 0.0 {
                out.push(silhouette(
                    outline.clone(),
                    rgb(g.color),
                    opacity(g.alpha),
                    Some((r, r / 2.0)),
                ));
            }
        }
        // §20.1.8.50 reflection: mirrored below the shape, fading from stA to endA over
        // endPos of its height.
        if let Some(r) = &e.reflection {
            let dist = pt(r.dist);
            let top = h + dist;
            let mirror = |segs: &[PathCmd]| map_segs(segs, &|x, y| (x, top + (h - y)));
            let (st, end) = (opacity(r.st_a), opacity(r.end_a));
            let span = (h * (r.end_pos.clamp(1, 100_000) as f32) / 100_000.0).max(1.0);
            for p in &paths {
                let fade = |c: Color| PathPaint::Linear {
                    x1: 0.0,
                    y1: top,
                    x2: 0.0,
                    y2: top + span,
                    stops: vec![(0.0, c, st * fill_alpha), (1.0, c, end * fill_alpha)],
                };
                let color = p.fill.or(base_color);
                if p.fill.is_none() && p.stroke.is_none() {
                    continue;
                }
                // Round 22: a blurred reflection (blurRad) is drawn as soft silhouettes in
                // strips, each with the fade of its height.
                let blur = pt(r.blur);
                if blur > 0.1 {
                    if let Some(c) = color {
                        out.extend(blurred_strips(
                            &mirror(&p.segs),
                            c,
                            (st * fill_alpha, end * fill_alpha),
                            blur,
                            (top, span),
                            w,
                        ));
                        continue;
                    }
                }
                out.push(ShapePath {
                    segs: mirror(&p.segs),
                    fill: p.fill.and(color),
                    stroke: p.stroke.clone(),
                    style: Some(Box::new(PathStyle {
                        paint: p.fill.and(color).map(fade),
                        line_alpha: line_alpha * (st + end) / 2.0,
                        clip: Some(vec![
                            PathCmd::M(-w, top),
                            PathCmd::L(2.0 * w, top),
                            PathCmd::L(2.0 * w, top + span),
                            PathCmd::L(-w, top + span),
                            PathCmd::Z,
                        ]),
                        ..PathStyle::default()
                    })),
                });
            }
        }
    }
    // The shape itself, with its paint and transparency.
    let main: Vec<ShapePath> = paths
        .into_iter()
        .map(|mut p| {
            let has_fill = p.fill.is_some();
            let st = PathStyle {
                paint: if has_fill { paint.clone() } else { None },
                fill_alpha,
                line_alpha,
                ..PathStyle::default()
            };
            if st != PathStyle::default() {
                p.style = Some(Box::new(st));
            }
            p
        })
        .collect();
    // §20.1.8.53 softEdge: copies clipped to inset outlines, each faint.
    match fx.and_then(|e| e.soft_edge).filter(|r| *r > 0) {
        // A solid fill: the silhouette shrunk by half the radius and blurred by it, so the
        // whole rim fades out to the outline with fuzzy corners, as the reference draws it.
        Some(rad) if paint.is_none() && base_color.is_some() => {
            let r = pt(rad).min(w.min(h) / 2.0 * 0.95);
            let (kx, ky) = ((w - r) / w.max(1.0), (h - r) / h.max(1.0));
            let segs = map_segs(&outline, &|x, y| {
                (w / 2.0 + (x - w / 2.0) * kx, h / 2.0 + (y - h / 2.0) * ky)
            });
            if let Some(c) = base_color {
                out.push(silhouette(segs, c, fill_alpha, Some((r / 2.0, 0.0))));
            }
        }
        Some(rad) if filled => {
            let steps = bo_drawingml::effects::soft_edge_steps(
                f64::from(pt(rad)),
                f64::from(w),
                f64::from(h),
            );
            // A translucent fill: the copies stack up to the fill's opacity in the middle,
            // not to full cover (each copy's opacity a becomes 1 - (1 - a)^k).
            let rest: f64 = steps.iter().map(|s| 1.0 - s.2.min(0.999)).product();
            let translucent = fill_alpha < 0.999 && rest > 0.0 && rest < 1.0;
            let k = if translucent {
                (1.0 - f64::from(fill_alpha)).max(1e-6).ln() / rest.ln()
            } else {
                1.0
            };
            for (_, m, alpha) in steps {
                let alpha = if translucent {
                    1.0 - (1.0 - alpha.min(0.999)).powf(k)
                } else {
                    alpha
                };
                let clip = map_segs(&outline, &|x, y| {
                    let (x, y) = (f64::from(x), f64::from(y));
                    (
                        (m[0] * x + m[2] * y + m[4]) as f32,
                        (m[1] * x + m[3] * y + m[5]) as f32,
                    )
                });
                for p in &main {
                    let mut p = p.clone();
                    let mut st = p.style.take().map_or_else(PathStyle::default, |b| *b);
                    st.clip = Some(clip.clone());
                    st.opacity = alpha as f32;
                    if translucent {
                        st.fill_alpha = 1.0;
                    }
                    p.style = Some(Box::new(st));
                    out.push(p);
                }
            }
        }
        _ => out.extend(main),
    }
    if let Some(e) = fx {
        let overlay = |paint: PathPaint| ShapePath {
            segs: outline.clone(),
            fill: Some(Color::WHITE),
            stroke: None,
            style: Some(Box::new(PathStyle {
                paint: Some(paint),
                ..PathStyle::default()
            })),
        };
        // §20.1.8.40 innerShdw: a band of the shadow colour inside the edge the shadow
        // comes from, fading over the blur.
        if let Some(s) = e.shadow.as_ref().filter(|s| s.inner) {
            let a = (f64::from(s.dir) / 60_000.0).to_radians();
            let (sin, cos) = (a.sin() as f32, a.cos() as f32);
            let half = f32::midpoint((w * cos).abs(), (h * sin).abs());
            let reach = (pt(s.blur) + pt(s.dist)).max(1.0);
            let f = (reach / (2.0 * half).max(1.0)).min(0.5);
            let c = rgb(s.color);
            let (cx, cy) = (w / 2.0, h / 2.0);
            out.push(overlay(PathPaint::Linear {
                x1: cx - half * cos,
                y1: cy - half * sin,
                x2: cx + half * cos,
                y2: cy + half * sin,
                stops: vec![(0.0, c, opacity(s.alpha)), (f, c, 0.0), (1.0, c, 0.0)],
            }));
        }
        // §20.1.5.12 sp3d bevelT: lit top and left edges, shaded bottom and right ones.
        if let Some(b) = e.bevel.as_ref().filter(|_| filled) {
            let bw = pt(b.w).max(1.0);
            let (fy, fx2) = ((bw / h.max(1.0)).min(0.45), (bw / w.max(1.0)).min(0.45));
            let (white, black) = (Color::WHITE, Color::BLACK);
            out.push(overlay(PathPaint::Linear {
                x1: 0.0,
                y1: 0.0,
                x2: 0.0,
                y2: h,
                // A narrow rounded profile lit from the top left (lightRig dir t): a bright
                // rim inside the top edge, a dark rim inside the bottom edge.
                stops: vec![
                    (0.0, white, 0.9),
                    (fy * 0.3, white, 0.8),
                    (fy, white, 0.0),
                    (1.0 - fy, black, 0.0),
                    (1.0 - fy * 0.35, black, 0.45),
                    (1.0, black, 0.2),
                ],
            }));
            out.push(overlay(PathPaint::Linear {
                x1: 0.0,
                y1: 0.0,
                x2: w,
                y2: 0.0,
                stops: vec![
                    (0.0, white, 0.6),
                    (fx2 * 0.3, white, 0.55),
                    (fx2, white, 0.0),
                    (1.0 - fx2, black, 0.0),
                    (1.0 - fx2 * 0.35, black, 0.35),
                    (1.0, black, 0.15),
                ],
            }));
        }
    }
    out
}

/// Text Effects › Transform (round 22, §20.1.9.19 prstTxWarp): the glyphs of `lines`
/// (box-relative) as outlines mapped through preset `name` evaluated for the text box `bx`
/// (`[x0, y0, x1, y1]`), as BlueSlide's WordArt; the lines keep their carets but lose
/// their glyphs (the outlines are drawn instead).
pub(crate) fn warp_text(
    fonts: &bo_text::FontManager,
    name: &str,
    lines: &mut [crate::types::Line],
    bx: [f32; 4],
) -> Vec<ShapePath> {
    use bo_drawingml::geom::Seg;
    use bo_text::PathCmd as O;
    let Some(warp) = bo_drawingml::textwarp::TextWarp::new_natural(
        name,
        &[],
        f64::from(bx[2] - bx[0]).max(1.0),
        f64::from(bx[3] - bx[1]).max(1.0),
    ) else {
        return Vec::new();
    };
    // Glyph outlines in box points, one path per fragment.
    let mut runs = Vec::new();
    // The turn of the shape, shared by its lines.
    let turn = lines.iter().find_map(|l| l.rotation);
    let mut ink: Option<[f64; 4]> = None;
    let mut grow = |x: f64, y: f64| {
        let b = ink.get_or_insert([x, y, x, y]);
        b[0] = b[0].min(x);
        b[1] = b[1].min(y);
        b[2] = b[2].max(x);
        b[3] = b[3].max(y);
    };
    for l in lines.iter() {
        for f in &l.fragments {
            let upem = f32::from(fonts.info(f.face).units_per_em.max(1));
            let k = f.size / upem;
            let mut segs = Vec::new();
            for g in f.glyphs.iter() {
                let (ox, oy) = (f.x + g.x, f.y + g.y);
                let p = |x: f32, y: f32| (f64::from(ox + x * k), f64::from(oy - y * k));
                for c in fonts.outline(f.face, g.id) {
                    let seg = match c {
                        O::MoveTo(x, y) => {
                            let (x, y) = p(x, y);
                            Seg::Move(x, y)
                        }
                        O::LineTo(x, y) => {
                            let (x, y) = p(x, y);
                            Seg::Line(x, y)
                        }
                        O::QuadTo(a, b, x, y) => {
                            let ((a, b), (x, y)) = (p(a, b), p(x, y));
                            Seg::Quad(a, b, x, y)
                        }
                        O::CubicTo(a, b, c2, d, x, y) => {
                            let ((a, b), (c2, d), (x, y)) = (p(a, b), p(c2, d), p(x, y));
                            Seg::Cubic(a, b, c2, d, x, y)
                        }
                        O::Close => Seg::Close,
                    };
                    match seg {
                        Seg::Move(x, y)
                        | Seg::Line(x, y)
                        | Seg::Quad(_, _, x, y)
                        | Seg::Cubic(_, _, _, _, x, y) => grow(x, y),
                        Seg::Close => {}
                    }
                    segs.push(seg);
                }
            }
            if !segs.is_empty() {
                runs.push((segs, f.color, f.fx.clone()));
            }
        }
    }
    let Some(src) = ink else {
        return Vec::new();
    };
    // Warped outlines are relative to the text box's top-left.
    let (dx, dy) = (f64::from(bx[0]), f64::from(bx[1]));
    let src = [src[0] - dx, src[1] - dy, src[2] - dx, src[3] - dy];
    let to = |v: f64| v as f32;
    let out = runs
        .into_iter()
        .map(|(segs, color, fx)| {
            let local: Vec<Seg> = segs
                .iter()
                .map(|s| match *s {
                    Seg::Move(x, y) => Seg::Move(x - dx, y - dy),
                    Seg::Line(x, y) => Seg::Line(x - dx, y - dy),
                    Seg::Quad(a, b, x, y) => Seg::Quad(a - dx, b - dy, x - dx, y - dy),
                    Seg::Cubic(a, b, c, d, x, y) => {
                        Seg::Cubic(a - dx, b - dy, c - dx, d - dy, x - dx, y - dy)
                    }
                    Seg::Close => Seg::Close,
                })
                .collect();
            let segs = warp
                .warp_segs_natural(&local, src)
                .into_iter()
                .map(|s| match s {
                    Seg::Move(x, y) => PathCmd::M(to(x + dx), to(y + dy)),
                    Seg::Line(x, y) => PathCmd::L(to(x + dx), to(y + dy)),
                    Seg::Quad(a, b, x, y) => {
                        PathCmd::Q(to(a + dx), to(b + dy), to(x + dx), to(y + dy))
                    }
                    Seg::Cubic(a, b, c, d, x, y) => PathCmd::C(
                        to(a + dx),
                        to(b + dy),
                        to(c + dx),
                        to(d + dy),
                        to(x + dx),
                        to(y + dy),
                    ),
                    Seg::Close => PathCmd::Z,
                })
                .collect();
            (segs, color, fx)
        })
        .collect();
    let out = crate::warpfx::warped_paths(out, turn.as_ref());
    for l in lines.iter_mut() {
        for f in &mut l.fragments {
            // Nothing is left for the line to draw: its effects are in the paths.
            f.fx = None;
            f.glyphs = std::sync::Arc::from(Vec::new());
        }
    }
    out
}

/// Strips of a blurred reflection (§20.1.8.50 reflection `blurRad`, round 22): `segs`
/// drawn as soft silhouettes blurred by `blur` points, in strips from `top` over `span`
/// points, each with the opacity of its place between (`alpha.0`, `alpha.1`).
fn blurred_strips(
    segs: &[PathCmd],
    color: Color,
    alpha: (f32, f32),
    blur: f32,
    (top, span): (f32, f32),
    w: f32,
) -> Vec<ShapePath> {
    const STRIPS: usize = 6;
    let step = span / STRIPS as f32;
    (0..STRIPS)
        .map(|i| {
            let (y0, y1) = (top + step * i as f32, top + step * (i + 1) as f32);
            let t = (i as f32 + 0.5) / STRIPS as f32;
            ShapePath {
                segs: segs.to_vec(),
                fill: Some(color),
                stroke: None,
                style: Some(Box::new(PathStyle {
                    fill_alpha: alpha.0 + (alpha.1 - alpha.0) * t,
                    blur: Some((blur, 0.0)),
                    clip: Some(vec![
                        PathCmd::M(-w, y0),
                        PathCmd::L(2.0 * w, y0),
                        PathCmd::L(2.0 * w, y1),
                        PathCmd::L(-w, y1),
                        PathCmd::Z,
                    ]),
                    ..PathStyle::default()
                })),
            }
        })
        .collect()
}

/// The reflection of a shape's text (§20.1.8.50 reflection): the glyph outlines of `lines`
/// (box-relative) mirrored below the `w` × `h` box, fading like the shape's reflection.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn text_reflection(
    fonts: &bo_text::FontManager,
    style: &ShapeStyle,
    lines: &[crate::types::Line],
    w: f32,
    h: f32,
) -> Vec<ShapePath> {
    use bo_text::PathCmd as O;
    let Some(r) = style.effects.as_ref().and_then(|e| e.reflection.as_ref()) else {
        return Vec::new();
    };
    let top = h + pt(r.dist);
    let span = (h * (r.end_pos.clamp(1, 100_000) as f32) / 100_000.0).max(1.0);
    let (st, end) = (opacity(r.st_a), opacity(r.end_a));
    let mut out = Vec::new();
    for l in lines {
        for f in &l.fragments {
            let upem = f32::from(fonts.info(f.face).units_per_em.max(1));
            let k = f.size / upem;
            let mut segs = Vec::new();
            for g in f.glyphs.iter() {
                let (ox, oy) = (f.x + g.x, f.y + g.y);
                // Font units (y up) → box points, mirrored about the reflection line.
                let p = |x: f32, y: f32| (ox + x * k, top + (h - (oy - y * k)));
                for c in fonts.outline(f.face, g.id) {
                    segs.push(match c {
                        O::MoveTo(x, y) => {
                            let (x, y) = p(x, y);
                            PathCmd::M(x, y)
                        }
                        O::LineTo(x, y) => {
                            let (x, y) = p(x, y);
                            PathCmd::L(x, y)
                        }
                        O::QuadTo(a, b, x, y) => {
                            let ((a, b), (x, y)) = (p(a, b), p(x, y));
                            PathCmd::Q(a, b, x, y)
                        }
                        O::CubicTo(a, b, c2, d, x, y) => {
                            let ((a, b), (c2, d), (x, y)) = (p(a, b), p(c2, d), p(x, y));
                            PathCmd::C(a, b, c2, d, x, y)
                        }
                        O::Close => PathCmd::Z,
                    });
                }
            }
            if segs.is_empty() {
                continue;
            }
            // Round 22: blurred reflection (blurRad), as the shape's.
            if pt(r.blur) > 0.1 {
                out.extend(blurred_strips(
                    &segs,
                    f.color,
                    (st, end),
                    pt(r.blur),
                    (top, span),
                    w,
                ));
                continue;
            }
            out.push(ShapePath {
                segs,
                fill: Some(f.color),
                stroke: None,
                style: Some(Box::new(PathStyle {
                    paint: Some(PathPaint::Linear {
                        x1: 0.0,
                        y1: top,
                        x2: 0.0,
                        y2: top + span,
                        stops: vec![(0.0, f.color, st), (1.0, f.color, end)],
                    }),
                    clip: Some(vec![
                        PathCmd::M(-w, top),
                        PathCmd::L(2.0 * w, top),
                        PathCmd::L(2.0 * w, top + span),
                        PathCmd::L(-w, top + span),
                        PathCmd::Z,
                    ]),
                    ..PathStyle::default()
                })),
            });
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use bo_model::picture_style::{PicGlow, PicReflection, PicShadow};
    use bo_model::shape_style::ShapeStop;

    fn rect(w: f32, h: f32) -> ShapePath {
        ShapePath {
            segs: vec![
                PathCmd::M(0.0, 0.0),
                PathCmd::L(w, 0.0),
                PathCmd::L(w, h),
                PathCmd::L(0.0, h),
                PathCmd::Z,
            ],
            fill: Some(Color::BLACK),
            stroke: Some((1.0, Color::BLACK, None)),
            style: None,
        }
    }

    #[test]
    fn gradient_and_transparency_go_on_the_shape() {
        let doc = Document::default();
        let style = ShapeStyle {
            gradient: Some(ShapeGradient {
                kind: "linear".into(),
                angle: 5_400_000,
                focus: [0; 4],
                stops: vec![
                    ShapeStop {
                        pos: 0,
                        color: 0xFF_0000,
                        alpha: 100_000,
                    },
                    ShapeStop {
                        pos: 100_000,
                        color: 0x00_00FF,
                        alpha: 100_000,
                    },
                ],
            }),
            fill_alpha: Some(50_000),
            ..ShapeStyle::default()
        };
        let out = styled(&doc, &style, vec![rect(100.0, 50.0)], 100.0, 50.0);
        assert_eq!(out.len(), 1);
        let st = out[0].style.as_deref().expect("style");
        assert!((st.fill_alpha - 0.5).abs() < 1e-6);
        // 90°: top to bottom through the centre.
        let Some(PathPaint::Linear { x1, y1, x2, y2, .. }) = &st.paint else {
            panic!("linear paint");
        };
        assert!((x1 - 50.0).abs() < 1e-3 && (x2 - 50.0).abs() < 1e-3);
        assert!(y1.abs() < 1e-3 && (y2 - 50.0).abs() < 1e-3);
    }

    #[test]
    fn effects_add_paths_around_the_shape() {
        let doc = Document::default();
        let style = ShapeStyle {
            effects: Some(PicEffects {
                shadow: Some(PicShadow {
                    blur: 50_800,
                    dist: 38_100,
                    dir: 2_700_000,
                    color: 0,
                    alpha: 40_000,
                    ..PicShadow::default()
                }),
                glow: Some(PicGlow {
                    rad: 101_600,
                    color: 0xFF_C000,
                    alpha: 60_000,
                }),
                reflection: Some(PicReflection {
                    st_a: 50_000,
                    end_a: 300,
                    end_pos: 55_000,
                    ..PicReflection::default()
                }),
                soft_edge: Some(63_500),
                bevel: Some(bo_model::picture_style::PicBevel {
                    prst: "circle".into(),
                    w: 76_200,
                    h: 76_200,
                }),
                camera: None,
            }),
            ..ShapeStyle::default()
        };
        let out = styled(&doc, &style, vec![rect(100.0, 50.0)], 100.0, 50.0);
        // Shadow, glow, reflection, soft-edge copies, two bevel overlays.
        let blurred = out
            .iter()
            .filter(|p| p.style.as_ref().is_some_and(|s| s.blur.is_some()))
            .count();
        // Shadow, glow and the soft-edged fill.
        assert_eq!(blurred, 3);
        assert!(out.len() >= 6, "{}", out.len());
        // The reflection lies below the shape.
        let refl = &out[2];
        let PathCmd::M(_, y) = refl.segs[0] else {
            panic!("move");
        };
        assert!(y >= 50.0);
        // No style: the paths are untouched.
        let plain = styled(
            &doc,
            &ShapeStyle::default(),
            vec![rect(10.0, 10.0)],
            10.0,
            10.0,
        );
        assert_eq!(plain, vec![rect(10.0, 10.0)]);
    }

    #[test]
    fn camera_turns_the_outline_inside_the_box() {
        let doc = Document::default();
        let style = ShapeStyle {
            effects: Some(PicEffects {
                camera: Some("isometricLeftDown".into()),
                ..PicEffects::default()
            }),
            ..ShapeStyle::default()
        };
        let out = styled(&doc, &style, vec![rect(100.0, 50.0)], 100.0, 50.0);
        assert_ne!(out[0].segs, rect(100.0, 50.0).segs);
        for s in &out[0].segs {
            if let PathCmd::L(x, y) | PathCmd::M(x, y) = *s {
                assert!((-0.01..=100.01).contains(&x) && (-0.01..=50.01).contains(&y));
            }
        }
    }
}
