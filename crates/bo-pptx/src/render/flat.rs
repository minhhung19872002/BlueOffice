//! A slide flattened to what it shows, for writers of formats without PresentationML's
//! inheritance (an `.odp` deck): every visible shape with its position on the slide, its
//! effective geometry, fill and outline (placeholder chain, shape style references and theme
//! colours resolved as the renderer does, ECMA-376 Part 1, §19.3.1.36 ph, §20.1.4.2.10
//! fillRef, §20.1.4.2.19 lnRef), its text with the effective paragraph and run formatting
//! (§21.1.2.4.12 lstStyle, §19.3.1.52 txStyles) and pictures with their bytes. The master's
//! and layout's own shapes come first when the slide shows them (§19.3.1.38 showMasterSp).
//!
//! What a flat shape cannot carry is left out: tables, charts, diagrams and other graphic
//! frames, ink, custom geometry (written as a rectangle), gradient, pattern and picture fills
//! (a gradient's first stop and a pattern's foreground stand for them), effects and 3-D.

use super::{
    chain, clr_map_of, effective_body, effective_line, effective_props, level_data, make_ctx,
    show_master_shapes, style_fill, theme_of, Ctx, Frame, Level, RenderOptions, TextStyleStack,
    EMU_PT,
};
use bo_model::slide::{Bullet, Fill, Presentation, ShapeNode, TextBody, TextRun};

/// A paint of a flat shape.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FlatPaint {
    /// Not painted.
    #[default]
    None,
    /// Solid sRGB colour.
    Solid([u8; 3]),
}

/// A run of text with its effective formatting.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatRun {
    /// Text; U+2028 for a line break, tab characters kept.
    pub text: String,
    /// Bold.
    pub bold: bool,
    /// Italic.
    pub italic: bool,
    /// Underlined.
    pub underline: bool,
    /// Size in hundredths of a point.
    pub size: u32,
    /// Colour.
    pub color: Option<[u8; 3]>,
    /// Latin typeface (theme fonts resolved).
    pub font: Option<String>,
}

/// A paragraph.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatParagraph {
    /// Runs.
    pub runs: Vec<FlatRun>,
    /// `l`, `ctr`, `r`, `just`.
    pub align: Option<String>,
    /// Indent level (0–8).
    pub level: u8,
    /// Shows a bullet or number.
    pub bullet: bool,
    /// The mark is a number (§21.1.2.4.1 buAutoNum).
    pub numbered: bool,
}

/// A shape as the slide shows it, in EMU of the slide.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatShape {
    /// Preset geometry (§20.1.10.56); `line` for a connector or line.
    pub geometry: String,
    /// Placeholder type of a slide placeholder (`title`, `ctrTitle`, `subTitle`, `body`,
    /// `obj`, …).
    pub placeholder: Option<String>,
    /// Left.
    pub x: i64,
    /// Top.
    pub y: i64,
    /// Width.
    pub cx: i64,
    /// Height.
    pub cy: i64,
    /// Clockwise rotation in 60 000ths of a degree.
    pub rotation: i32,
    /// Fill.
    pub fill: FlatPaint,
    /// Outline.
    pub line: FlatPaint,
    /// Outline width in EMU.
    pub line_width: i64,
    /// Picture bytes and the part's extension.
    pub picture: Option<(Vec<u8>, String)>,
    /// Text.
    pub paragraphs: Vec<FlatParagraph>,
    /// Text anchor (`t`, `ctr`, `b`).
    pub anchor: Option<String>,
}

/// A slide.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatSlide {
    /// Shapes back to front.
    pub shapes: Vec<FlatShape>,
    /// Solid background colour (the first stop of a gradient).
    pub background: Option<[u8; 3]>,
    /// Speaker notes, one entry per paragraph.
    pub notes: Vec<String>,
}

/// A presentation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FlatDeck {
    /// Slide width in EMU.
    pub width: i64,
    /// Slide height in EMU.
    pub height: i64,
    /// Slides in order.
    pub slides: Vec<FlatSlide>,
}

fn rgb(cx: &Ctx<'_>, f: Option<&Fill>, ph: Option<bo_drawingml::Rgba>) -> FlatPaint {
    let c = match f {
        Some(Fill::Solid(c)) => c,
        Some(Fill::Gradient(g)) => match g.stops.first() {
            Some(s) => &s.color,
            None => return FlatPaint::None,
        },
        // A pattern shows mostly its foreground colour.
        Some(Fill::Pattern(p)) => match &p.fg {
            Some(c) => c,
            None => return FlatPaint::None,
        },
        _ => return FlatPaint::None,
    };
    let c = cx.color(c, ph);
    FlatPaint::Solid([c.0, c.1, c.2])
}

#[allow(clippy::cast_possible_truncation)]
fn emu(pt: f64) -> i64 {
    (pt * EMU_PT).round() as i64
}

/// The paragraphs of a text body with their effective formatting.
fn paragraphs(cx: &Ctx<'_>, tb: &TextBody, stack: &TextStyleStack) -> Vec<FlatParagraph> {
    let mut out = Vec::new();
    for p in &tb.paragraphs {
        let ppr = stack.paragraph(p);
        let mut runs: Vec<FlatRun> = Vec::new();
        for r in &p.runs {
            let (props, text) = match r {
                TextRun::Run { props, text } | TextRun::Field { props, text, .. } => {
                    (props, text.clone())
                }
                TextRun::Break { props } => (props, "\u{2028}".to_owned()),
                TextRun::Other(_) => continue,
            };
            let rp = TextStyleStack::run(&ppr, props);
            let color = match rgb(cx, rp.fill.as_ref(), None) {
                FlatPaint::Solid(c) => Some(c),
                FlatPaint::None => None,
            };
            let run = FlatRun {
                text,
                bold: rp.b == Some(true),
                italic: rp.i == Some(true),
                underline: rp.u.as_deref().is_some_and(|u| u != "none"),
                size: rp.sz.and_then(|s| u32::try_from(s).ok()).unwrap_or(1800),
                color,
                font: rp.latin.as_ref().map(|f| {
                    bo_drawingml::theme::resolve_typeface(cx.theme, &f.typeface).to_owned()
                }),
            };
            match runs.last_mut() {
                Some(last)
                    if FlatRun {
                        text: String::new(),
                        ..last.clone()
                    } == FlatRun {
                        text: String::new(),
                        ..run.clone()
                    } =>
                {
                    last.text.push_str(&run.text);
                }
                _ => runs.push(run),
            }
        }
        out.push(FlatParagraph {
            runs,
            align: ppr.algn.clone(),
            level: ppr.lvl.unwrap_or(0),
            bullet: matches!(
                ppr.bullet,
                Some(Bullet::Char(_) | Bullet::AutoNum { .. } | Bullet::Blip(_))
            ),
            numbered: matches!(ppr.bullet, Some(Bullet::AutoNum { .. })),
        });
    }
    out
}

/// The box `(x, y, w, h)` (points, frame space) of a shape on the slide: its centre mapped
/// through the frame (groups), its size scaled by the groups.
fn place(frame: &Frame, r: (f64, f64, f64, f64)) -> (i64, i64, i64, i64) {
    let (mx, my) = frame.aff.apply(r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    (
        emu(mx - r.2 / 2.0),
        emu(my - r.3 / 2.0),
        emu(r.2).max(0),
        emu(r.3).max(0),
    )
}

fn node(cx: &Ctx<'_>, n: &ShapeNode, frame: Frame, depth: usize, out: &mut Vec<FlatShape>) {
    if depth > 32 {
        return;
    }
    match n {
        ShapeNode::Shape(s) => {
            if s.nv.hidden == Some(true) {
                return;
            }
            let ch = chain(cx.pres, cx.level, s);
            let props = effective_props(&ch);
            let Some(x) = props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let style = ch.iter().find_map(|s| s.style.as_ref());
            let (sfill, fph) = style_fill(cx, style);
            let fill = props.fill.clone().or(sfill);
            let (line, lph) = effective_line(cx, props.line.as_ref(), style);
            let stack = TextStyleStack::new(cx.pres, cx.level, &ch);
            let paras = s
                .text
                .as_ref()
                .map(|tb| paragraphs(cx, tb, &stack))
                .unwrap_or_default();
            let placeholder =
                s.nv.placeholder
                    .as_ref()
                    .map(|p| p.kind.clone().unwrap_or_else(|| "obj".to_owned()));
            let empty = paras
                .iter()
                .all(|p| p.runs.iter().all(|r| r.text.trim().is_empty()));
            let fill = rgb(cx, fill.as_ref(), fph);
            let stroke = line
                .as_ref()
                .map_or(FlatPaint::None, |l| rgb(cx, l.fill.as_ref(), lph));
            // An empty placeholder shows nothing in a slide show.
            if placeholder.is_some()
                && empty
                && fill == FlatPaint::None
                && stroke == FlatPaint::None
            {
                return;
            }
            let geometry = match &props.geometry {
                Some(bo_model::slide::Geometry::Preset { name, .. }) => name.clone(),
                _ => "rect".to_owned(),
            };
            let (px, py, pw, ph) = place(&frame, r);
            out.push(FlatShape {
                geometry,
                placeholder,
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                rotation: x.rot.unwrap_or(0),
                fill,
                line: stroke,
                line_width: line.as_ref().and_then(|l| l.w).unwrap_or(9525),
                picture: None,
                paragraphs: if empty { Vec::new() } else { paras },
                anchor: effective_body(&ch).anchor,
            });
        }
        ShapeNode::Connector(c) => {
            let Some(x) = c.props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let (line, lph) = effective_line(cx, c.props.line.as_ref(), c.style.as_ref());
            let stroke = line
                .as_ref()
                .map_or(FlatPaint::None, |l| rgb(cx, l.fill.as_ref(), lph));
            let (px, py, pw, ph) = place(&frame, r);
            out.push(FlatShape {
                geometry: "line".into(),
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                rotation: x.rot.unwrap_or(0),
                line: stroke,
                line_width: line.as_ref().and_then(|l| l.w).unwrap_or(9525),
                ..FlatShape::default()
            });
        }
        ShapeNode::Picture(p) => {
            let Some(x) = p.props.xfrm.clone() else {
                return;
            };
            let Some(r) = frame.rect(&x) else {
                return;
            };
            let Some(part) = p.blip.embed.as_deref().and_then(|id| cx.image_part(id)) else {
                return;
            };
            let Some(data) = cx.pres.part_data(&part) else {
                return;
            };
            let ext = part
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_ascii_lowercase();
            let (line, lph) = effective_line(cx, p.props.line.as_ref(), p.style.as_ref());
            let (px, py, pw, ph) = place(&frame, r);
            out.push(FlatShape {
                geometry: "rect".into(),
                x: px,
                y: py,
                cx: pw,
                cy: ph,
                rotation: x.rot.unwrap_or(0),
                line: line
                    .as_ref()
                    .map_or(FlatPaint::None, |l| rgb(cx, l.fill.as_ref(), lph)),
                line_width: line.as_ref().and_then(|l| l.w).unwrap_or(9525),
                picture: Some((data.to_vec(), ext)),
                ..FlatShape::default()
            });
        }
        ShapeNode::Group(g) => {
            let Some(x) = g.props.xfrm.as_ref() else {
                for c in &g.children {
                    node(cx, c, frame, depth + 1, out);
                }
                return;
            };
            let Some(r) = frame.rect(x) else {
                return;
            };
            let (chx, chy) = x.ch_off.unwrap_or(x.off.unwrap_or((0, 0)));
            let (chw, chh) = x.ch_ext.unwrap_or(x.ext.unwrap_or((0, 0)));
            #[allow(clippy::cast_precision_loss)]
            let sx = if chw > 0 {
                r.2 / (chw as f64 / EMU_PT)
            } else {
                1.0
            };
            #[allow(clippy::cast_precision_loss)]
            let sy = if chh > 0 {
                r.3 / (chh as f64 / EMU_PT)
            } else {
                1.0
            };
            #[allow(clippy::cast_precision_loss)]
            let inner = Frame {
                aff: frame
                    .aff
                    .then(super::Aff::translate(r.0, r.1))
                    .then(super::Aff::rot_flip(
                        r.2,
                        r.3,
                        x.rot.unwrap_or(0),
                        x.flip_h.unwrap_or(false),
                        x.flip_v.unwrap_or(false),
                    )),
                off: (0.0, 0.0),
                ch: (chx as f64 / EMU_PT, chy as f64 / EMU_PT),
                scale: (sx, sy),
            };
            for c in &g.children {
                node(cx, c, inner, depth + 1, out);
            }
        }
        ShapeNode::Frame(_) | ShapeNode::Other(_) => {}
    }
}

/// Slide `index` flattened (see the module documentation).
#[must_use]
pub fn flatten_slide(pres: &Presentation, index: usize) -> Option<FlatSlide> {
    let slide = pres.slides.get(index)?;
    let opts = RenderOptions::default();
    let layout = pres.layouts.get(slide.layout);
    let master = layout.map(|l| l.master);
    let (show_layout, show_master) = show_master_shapes(pres, slide);
    let mut levels = Vec::new();
    if let (true, Some(m)) = (show_master, master) {
        levels.push(Level::Master(m));
    }
    if show_layout && layout.is_some() {
        levels.push(Level::Layout(slide.layout));
    }
    levels.push(Level::Slide(index));
    let mut out = FlatSlide::default();
    // Background: the nearest level that defines one (§19.3.1.1 bg).
    let mut bg_levels = vec![Level::Slide(index), Level::Layout(slide.layout)];
    if let Some(m) = master {
        bg_levels.push(Level::Master(m));
    }
    for lv in bg_levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        let Some(bg) = &data.background else {
            continue;
        };
        let cx = make_ctx(pres, Level::Slide(index), rels, part, index, &opts);
        let (fill, ph) = match bg {
            bo_model::slide::Background::Props { fill, .. } => (Some(fill.clone()), None),
            bo_model::slide::Background::Ref { idx, color } => {
                let ph = color
                    .as_ref()
                    .map(|c| bo_drawingml::color::resolve(c, &cx.colors(None)));
                let i = *idx as usize;
                let f = theme_of(pres, Level::Slide(index)).and_then(|t| {
                    if i >= 1001 {
                        t.formats.bg_fill_styles.get(i - 1001).cloned()
                    } else if i >= 1 {
                        t.formats.fill_styles.get(i - 1).cloned()
                    } else {
                        None
                    }
                });
                (f, ph)
            }
        };
        if let FlatPaint::Solid(c) = rgb(&cx, fill.as_ref(), ph) {
            out.background = Some(c);
        }
        break;
    }
    for lv in levels {
        let Some((data, rels, part)) = level_data(pres, lv) else {
            continue;
        };
        let mut cx = make_ctx(pres, lv, rels, part, index, &opts);
        // Master and layout shapes take the slide's colour mapping.
        cx.clr_map = clr_map_of(pres, Level::Slide(index));
        let is_slide = matches!(lv, Level::Slide(_));
        for n in &data.shapes {
            if !is_slide && super::is_placeholder(n) {
                continue;
            }
            node(&cx, n, Frame::root(), 0, &mut out.shapes);
        }
    }
    if let Some(notes) = &slide.notes {
        out.notes = notes
            .text()
            .lines()
            .map(str::to_owned)
            .filter(|l| !l.trim().is_empty())
            .collect();
    }
    Some(out)
}

/// Every slide flattened.
#[must_use]
pub fn flatten(pres: &Presentation) -> FlatDeck {
    FlatDeck {
        width: pres.slide_size.cx,
        height: pres.slide_size.cy,
        slides: (0..pres.slides.len())
            .filter_map(|i| flatten_slide(pres, i))
            .collect(),
    }
}
