//! A `.ppt` deck ([MS-PPT] via `bo-binary`) as the parts of a `.pptx` (`bo_pptx::build`): its
//! masters with their text styles, and on the slides only what differs from them.

use bo_binary::{
    PptDeck, PptFill, PptLevel, PptLine, PptMaster, PptParagraph, PptPlaceholder, PptRun, PptSeg,
    PptShape, PptSpacing,
};
use bo_binary::{PptField, PptShadow, TextKind};
use bo_model::slide::Autofit;
use bo_pptx::build::{
    ArrowSpec, DeckSpec, GradientSpec, LevelSpec, LineSpec, MasterSpec, Paint, ParaSpec, PathSeg,
    PathSpec, Picture, Placeholder, RunSpec, ShadowSpec, ShapeSpec, SlideSpec, Spacing,
};

use crate::legacy_slides::{layout_for, rgb};

#[path = "legacy_ppt_objects.rs"]
mod objects;
#[path = "legacy_ppt_tables.rs"]
mod tables;
#[path = "legacy_ppt_time.rs"]
mod time;

pub(crate) use objects::lost;

/// `.ppt` deck → package spec.
pub(crate) fn ppt_deck(deck: &PptDeck) -> DeckSpec {
    let mut out = DeckSpec {
        width: deck.slide_width,
        height: deck.slide_height,
        sounds: deck
            .sounds
            .iter()
            .map(|s| (s.name.clone(), s.data.clone()))
            .collect(),
        shows: deck
            .shows
            .iter()
            .map(|s| (s.name.clone(), s.slides.clone()))
            .collect(),
        ..DeckSpec::default()
    };
    // The masters slides stand on, in their order. A file has one for each layout it knows.
    let mut used: Vec<usize> = Vec::new();
    for slide in &deck.slides {
        let conv = Conv {
            deck,
            master: slide.master.and_then(|m| deck.masters.get(m)),
        };
        let master = slide
            .master
            .filter(|_| conv.master.is_some())
            .map_or(0, |m| {
                used.iter().position(|u| *u == m).unwrap_or_else(|| {
                    used.push(m);
                    out.masters.push(conv.master_spec());
                    used.len() - 1
                })
            });
        let mut shapes: Vec<ShapeSpec> = Vec::new();
        // The shapes of the file with their place in the slide.
        let mut places: Vec<(&PptShape, usize)> = Vec::new();
        for (n, part) in (1..).zip(slide.shapes.chunk_by(tables::same)) {
            if let Some(t) = tables::table(&conv, n, part) {
                places.extend(part.iter().map(|s| (s, shapes.len())));
                shapes.push(t);
            } else {
                places.extend(part.iter().zip(shapes.len()..));
                shapes.extend((n..).zip(part).map(|(n, s)| conv.shape(n, s, false)));
            }
        }
        // A slide with text but no drawing (old files, fallback reads): text boxes.
        if shapes.is_empty() {
            let h = out.height.max(1);
            for (i, t) in slide.texts.iter().enumerate() {
                let title = t.kind.is_title();
                let y = if title {
                    h / 20
                } else {
                    h / 4 + i64::try_from(i).unwrap_or(0) * h / 8
                };
                shapes.push(ShapeSpec {
                    name: format!("Text {}", i + 1),
                    x: out.width / 24,
                    y: y.min(h * 7 / 8),
                    cx: out.width * 11 / 12,
                    cy: if title { h / 6 } else { h / 2 },
                    placeholder: Some(if title {
                        Placeholder::Title
                    } else {
                        Placeholder::Body
                    }),
                    text: t.paragraphs.iter().map(|p| ParaSpec::plain(p)).collect(),
                    ..ShapeSpec::default()
                });
            }
        }
        let comments = crate::legacy_comments::threads(&objects::comments(slide), &mut out.authors);
        let timing = match (&slide.timing, &slide.newer_timing) {
            (Some(t), _) => time::timing(t, &places, &shapes),
            (None, Some(xml)) => time::newer(xml, &places, &shapes),
            (None, None) => None,
        };
        out.slides.push(SlideSpec {
            id: Some(slide.slide_id),
            comments,
            animations: objects::playing(&places, &shapes),
            layout: layout_for(&shapes),
            master,
            hide_master_shapes: slide.hide_master_shapes,
            shapes,
            notes: slide.notes.clone(),
            hidden: slide.hidden,
            transition: slide.transition.as_ref().map(transition),
            background_fill: slide.background.as_ref().and_then(|f| conv.paint(f)),
            timing,
            ..SlideSpec::default()
        });
    }
    out
}

/// What the shapes of a slide are converted with.
struct Conv<'a> {
    deck: &'a PptDeck,
    master: Option<&'a PptMaster>,
}

impl Conv<'_> {
    fn picture(&self, i: usize) -> Option<Picture> {
        self.deck.pictures.get(i).map(|p| Picture {
            data: p.data.clone(),
            ext: p.ext.to_owned(),
        })
    }

    fn paint(&self, f: &PptFill) -> Option<Paint> {
        Some(match f {
            PptFill::Solid(c, 100_000) => Paint::Solid(rgb(*c)),
            PptFill::Solid(c, alpha) => Paint::Clear(rgb(*c), *alpha),
            PptFill::Gradient {
                stops,
                angle,
                focus,
            } => Paint::Gradient(GradientSpec {
                stops: stops.iter().map(|(at, c)| (*at, rgb(*c))).collect(),
                angle: *angle,
                focus: *focus,
            }),
            PptFill::Picture(i, tile) => Paint::Picture {
                picture: self.picture(*i)?,
                tile: *tile,
            },
            PptFill::Pattern(i, fg, bg) => {
                let (preset, swapped) = self
                    .deck
                    .pictures
                    .get(*i)
                    .and_then(|p| preset_of(&p.data))
                    .unwrap_or(("pct50", false));
                let (fg, bg) = if swapped { (bg, fg) } else { (fg, bg) };
                Paint::Pattern {
                    preset: preset.to_owned(),
                    fg: rgb(*fg),
                    bg: rgb(*bg),
                }
            }
        })
    }

    /// The font of titles and the one of other text.
    fn fonts(&self) -> [Option<&String>; 2] {
        let Some(m) = self.master else {
            return [None, None];
        };
        [
            m.title.first().and_then(|l| l.run.font.as_ref()),
            m.body
                .first()
                .or(m.other.first())
                .and_then(|l| l.run.font.as_ref()),
        ]
    }

    /// The colour of text that names none.
    fn text_color(&self) -> Option<u32> {
        self.master.map(|m| m.scheme[1])
    }

    fn master_spec(&self) -> MasterSpec {
        let Some(m) = self.master else {
            return MasterSpec::default();
        };
        let s = m.scheme.map(rgb);
        // The scheme has two accents; the others are those of the built-in theme.
        let colors = [
            s[1].clone(),
            s[0].clone(),
            s[3].clone(),
            s[2].clone(),
            s[4].clone(),
            s[5].clone(),
            "A5A5A5".to_owned(),
            "FFC000".to_owned(),
            "5B9BD5".to_owned(),
            "70AD47".to_owned(),
            s[6].clone(),
            s[7].clone(),
        ];
        let levels = |l: &[PptLevel], font: usize| -> Vec<LevelSpec> {
            l.iter().map(|l| self.level(l, font)).collect()
        };
        let [major, minor] = self.fonts();
        MasterSpec {
            name: String::new(),
            colors: Some(colors),
            major_font: major.cloned(),
            minor_font: minor.cloned(),
            background: m
                .background
                .as_ref()
                .filter(|f| **f != PptFill::Solid(m.scheme[0], 100_000))
                .and_then(|f| self.paint(f)),
            shapes: (1..)
                .zip(&m.shapes)
                .map(|(n, s)| self.shape(n, s, true))
                .collect(),
            title: levels(&m.title, 0),
            body: levels(&m.body, 1),
            other: levels(&m.other, 1),
            center_title: levels(&m.center_title, 0),
            subtitle: levels(&m.center_body, 1),
        }
    }

    /// A level of a master in full.
    fn level(&self, l: &PptLevel, font: usize) -> LevelSpec {
        let para = &l.para;
        LevelSpec {
            para: ParaSpec {
                align: Some(para.align.unwrap_or("l").to_owned()),
                bullet: Some(para.bullet == Some(true)),
                margin_left: Some(para.margin_left.unwrap_or(0)),
                indent: Some(para.indent.unwrap_or(0)),
                line_spacing: para.line_spacing.map(spacing),
                space_before: para.space_before.map(spacing),
                space_after: para.space_after.map(spacing),
                ..bullet(para)
            },
            run: RunSpec {
                bold: l.run.bold,
                italic: l.run.italic,
                underline: l.run.underline,
                size: Some(l.run.size.map_or(1800, |v| u32::from(v) * 100)),
                color: l
                    .run
                    .color
                    .filter(|c| Some(*c) != self.text_color())
                    .map(rgb),
                font: l.run.font.clone().filter(|f| Some(f) != self.fonts()[font]),
                ..RunSpec::default()
            },
        }
    }

    /// What text of this placeholder and level has when nothing is said.
    fn inherited(&self, placeholder: Option<Placeholder>, level: u8) -> PptLevel {
        let m = self.master;
        let own = m.and_then(|m| {
            let l = match placeholder? {
                Placeholder::Title => &m.title,
                Placeholder::CenterTitle => &m.center_title,
                Placeholder::SubTitle => &m.center_body,
                Placeholder::Body => &m.body,
                Placeholder::Date | Placeholder::Footer | Placeholder::Number => return None,
            };
            l.get(usize::from(level)).or(l.last()).cloned()
        });
        own.unwrap_or_else(|| PptLevel {
            para: PptParagraph::default(),
            run: PptRun {
                size: m.map(|_| 18),
                color: self.text_color(),
                font: self.fonts()[1].cloned(),
                ..PptRun::default()
            },
        })
    }

    fn paragraph(&self, p: &PptParagraph, placeholder: Option<Placeholder>) -> ParaSpec {
        let base = self.inherited(placeholder, p.level);
        let b = &base.para;
        // A deck without masters: the placeholders of the built-in one have their bullets.
        let plain = self.master.is_none() && placeholder.is_some();
        let same_bullet = p.bullet == b.bullet
            && p.bullet_char == b.bullet_char
            && p.bullet_font == b.bullet_font
            && p.bullet_color == b.bullet_color
            && p.bullet_size == b.bullet_size;
        let says_bullet = !plain
            && !same_bullet
            // Off and off, whatever the character would be.
            && (p.bullet == Some(true) || b.bullet == Some(true));
        let len = |own: Option<i64>, base: Option<i64>| {
            own.filter(|v| *v != base.unwrap_or(0))
                .or_else(|| (own.is_none() && base.is_some_and(|v| v != 0)).then_some(0))
        };
        let gap = |own: Option<PptSpacing>, base: Option<PptSpacing>, none: i32| {
            let of = |s: Option<PptSpacing>| match s {
                None | Some(PptSpacing::Points(0)) => PptSpacing::Percent(none),
                Some(s) => s,
            };
            (of(own) != of(base)).then(|| spacing(of(own)))
        };
        ParaSpec {
            runs: p.runs.iter().map(|r| Self::run(r, &base.run)).collect(),
            level: p.level,
            align: p
                .align
                .filter(|a| *a != b.align.unwrap_or("l") || self.master.is_none())
                .map(str::to_owned),
            bullet: says_bullet.then_some(p.bullet == Some(true)),
            numbered: p.number.is_some(),
            number_scheme: p.number.map(|n| n.0.to_owned()),
            number_start: p.number.map(|n| i32::from(n.1)).filter(|n| *n != 1),
            margin_left: len(p.margin_left, b.margin_left),
            indent: len(p.indent, b.indent),
            line_spacing: gap(p.line_spacing, b.line_spacing, 100),
            space_before: gap(p.space_before, b.space_before, 0),
            space_after: gap(p.space_after, b.space_after, 0),
            ..bullet(p)
        }
    }

    fn run(r: &PptRun, base: &PptRun) -> RunSpec {
        RunSpec {
            text: r.text.clone(),
            bold: r.bold && !base.bold,
            italic: r.italic && !base.italic,
            underline: r.underline && !base.underline,
            regular: [
                base.bold && !r.bold,
                base.italic && !r.italic,
                base.underline && !r.underline,
            ],
            size: r
                .size
                .filter(|v| Some(*v) != base.size)
                .map(|v| u32::from(v) * 100),
            color: r.color.filter(|c| Some(*c) != base.color).map(rgb),
            font: r.font.clone().filter(|f| Some(f) != base.font.as_ref()),
            link: r.link.clone(),
            hover: r.hover.clone(),
            shadow: None,
            baseline: i32::from(r.position) * 1000,
            field: match r.field {
                Some(PptField::SlideNumber) => Some("slidenum".to_owned()),
                Some(PptField::Date) => Some("datetime1".to_owned()),
                _ => None,
            },
            ..RunSpec::default()
        }
    }

    fn shape(&self, n: usize, s: &PptShape, on_master: bool) -> ShapeSpec {
        let placeholder = s.placeholder.and_then(|p| {
            Some(match (p, on_master) {
                (PptPlaceholder::Title, _) | (PptPlaceholder::CenterTitle, true) => {
                    Placeholder::Title
                }
                (PptPlaceholder::CenterTitle, false) => Placeholder::CenterTitle,
                (PptPlaceholder::SubTitle, false) => Placeholder::SubTitle,
                (PptPlaceholder::Body, _) | (PptPlaceholder::SubTitle, true) => Placeholder::Body,
                (PptPlaceholder::Date, _) => Placeholder::Date,
                (PptPlaceholder::Footer, _) => Placeholder::Footer,
                (PptPlaceholder::Number, _) => Placeholder::Number,
                (PptPlaceholder::Header | PptPlaceholder::Other, _) => return None,
            })
        });
        let titled = s
            .text
            .as_ref()
            .is_some_and(|t| matches!(t.kind, TextKind::Title | TextKind::CenterTitle));
        let placeholder = placeholder.or((titled && !on_master).then_some(Placeholder::Title));
        // The prompts of a master are not its text.
        let prompt = on_master
            && matches!(
                placeholder,
                Some(
                    Placeholder::Title
                        | Placeholder::Body
                        | Placeholder::Date
                        | Placeholder::Footer
                )
            );
        let text = s
            .text
            .iter()
            .filter(|_| !prompt)
            .flat_map(|t| &t.paragraphs)
            .map(|p| self.paragraph(p, placeholder))
            .collect();
        let free = placeholder.is_none();
        let preset = s.preset.as_ref().filter(|(name, av)| {
            outlines(name, av, s.path.as_deref().unwrap_or(&[]), (s.cx, s.cy))
        });
        let mut out = ShapeSpec {
            name: if s.name.is_empty() {
                format!("Shape {n}")
            } else {
                s.name.clone()
            },
            alt: [String::new(), s.alt.clone()],
            x: s.x,
            y: s.y,
            cx: s.cx,
            cy: s.cy,
            rot: s.rotation,
            flip_h: s.flip_h,
            flip_v: s.flip_v,
            geometry: preset.map_or_else(|| s.geometry.to_owned(), |p| p.0.clone()),
            adjust: preset.map_or_else(
                || {
                    s.adjust
                        .iter()
                        .map(|(n, v)| ((*n).to_owned(), *v))
                        .collect()
                },
                |p| p.1.clone(),
            ),
            path: s.path.as_deref().filter(|_| preset.is_none()).map(paths),
            shadow: s.shadow.as_ref().map(shadow),
            fill: if s.missing_picture {
                Some(Paint::Solid("D9D9D9".into()))
            } else {
                s.fill
                    .as_ref()
                    .and_then(|f| self.paint(f))
                    .or(free.then_some(Paint::None))
            },
            line: s.line.as_ref().map(line).or(free.then(LineSpec::default)),
            placeholder,
            text,
            // The layouts of a placeholder have an anchor of their own.
            anchor: s
                .anchor
                .or((!free && self.master.is_some()).then_some("t"))
                .map(str::to_owned),
            insets: s.insets,
            no_wrap: s.no_wrap,
            vertical: s.vertical.map(str::to_owned),
            warp: s.warp.map(str::to_owned),
            autofit: (s.fit_text && free && s.text.is_some()).then_some(Autofit::Shape),
            picture: s.picture.and_then(|i| self.picture(i)),
            stands_for: s.stands_for.clone(),
            crop: s.crop,
            group: s.group.clone(),
            group_looks: (s.group_looks.iter())
                .map(|g| bo_pptx::build::GroupSpec {
                    number: g.id,
                    name: g.name.clone(),
                    alt: [String::new(), g.alt.clone()],
                    frame: g.frame,
                })
                .collect(),
            link: s.link.clone(),
            hover: s.hover.clone(),
            ..ShapeSpec::default()
        };
        if let Some(o) = s.object {
            objects::put(self.deck, o, &mut out);
        }
        out
    }
}

fn transition(t: &bo_binary::PptTransition) -> bo_pptx::build::TransitionSpec {
    bo_pptx::build::TransitionSpec {
        effect: t.effect.to_owned(),
        attrs: t
            .attrs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
        speed: Some(t.speed.to_owned()),
        advance_after_ms: t.advance_after_ms,
        no_click: t.no_click,
        sound: t.sound,
        stop_sound: t.stop_sound,
        ..Default::default()
    }
}

fn spacing(s: PptSpacing) -> Spacing {
    match s {
        PptSpacing::Percent(v) => Spacing::Percent(v * 1000),
        PptSpacing::Points(v) => Spacing::Points(v),
    }
}

/// How the bullet of a paragraph looks.
fn bullet(p: &PptParagraph) -> ParaSpec {
    ParaSpec {
        bullet_char: p
            .bullet_char
            .map(|c| (c.to_string(), p.bullet_font.clone())),
        bullet_color: p.bullet_color.map(rgb),
        bullet_size: p
            .bullet_size
            .filter(|v| *v != 100)
            .map(|v| i32::from(v) * 1000),
        ..ParaSpec::default()
    }
}

fn line(l: &PptLine) -> LineSpec {
    let arrow = |a: &(&str, &str, &str)| ArrowSpec {
        kind: a.0.to_owned(),
        w: a.1.to_owned(),
        len: a.2.to_owned(),
    };
    LineSpec {
        color: Some(rgb(l.color)),
        width: l.width,
        dash: l.dash.map(str::to_owned),
        own_dash: Vec::new(),
        head: l.start.as_ref().map(arrow),
        tail: l.end.as_ref().map(arrow),
    }
}

/// An offset as distance and direction (ECMA-376 Part 1, §20.1.8.49 outerShdw).
fn shadow(s: &PptShadow) -> ShadowSpec {
    let (dx, dy) = (s.dx as f64, s.dy as f64);
    ShadowSpec {
        blur: s.blur,
        dist: dx.hypot(dy).round() as i64,
        dir: (dy.atan2(dx).to_degrees() * 60_000.0).round() as i32,
        color: rgb(s.color),
        alpha: s.opacity,
    }
}

/// Whether every point of `path` lies on the outline of the preset in a box of `size`: a program
/// that does not know the preset may have changed the points.
fn outlines(
    name: &str,
    adjust: &[(String, i64)],
    path: &[bo_binary::PptPath],
    size: (i64, i64),
) -> bool {
    let av: Vec<bo_model::slide::Guide> = adjust
        .iter()
        .map(|(name, v)| bo_model::slide::Guide {
            name: name.clone(),
            fmla: format!("val {v}"),
        })
        .collect();
    let (w, h) = (size.0 as f64, size.1 as f64);
    let Some(Ok(own)) = bo_drawingml::geom::eval_preset(name, &av, w, h) else {
        return false;
    };
    let near = w.max(h) / 100.0;
    let lines: Vec<_> = own
        .paths
        .iter()
        .flat_map(|p| bo_drawingml::boolean::flatten(&p.segs, near / 10.0))
        .collect();
    let on_line = |x: i64, y: i64| {
        let (x, y) = (x as f64, y as f64);
        lines.iter().any(|c| {
            c.iter().zip(c.iter().cycle().skip(1)).any(|(a, b)| {
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let len = dx * dx + dy * dy;
                let t = if len > 0.0 {
                    (((x - a.0) * dx + (y - a.1) * dy) / len).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (x - a.0 - t * dx).hypot(y - a.1 - t * dy) <= near
            })
        })
    };
    !path.is_empty()
        && path.iter().flat_map(|p| &p.segs).all(|s| match *s {
            PptSeg::Move(x, y) | PptSeg::Line(x, y) | PptSeg::Curve([.., x, y]) => on_line(x, y),
            PptSeg::Close => true,
        })
}

fn paths(p: &[bo_binary::PptPath]) -> Vec<PathSpec> {
    p.iter()
        .map(|p| PathSpec {
            fill: !p.no_fill,
            stroke: !p.no_line,
            segs: p
                .segs
                .iter()
                .map(|s| match *s {
                    PptSeg::Move(x, y) => PathSeg::Move(x, y),
                    PptSeg::Line(x, y) => PathSeg::Line(x, y),
                    PptSeg::Curve([a, b, c, d, x, y]) => PathSeg::Cubic(a, b, c, d, x, y),
                    PptSeg::Close => PathSeg::Close,
                })
                .collect(),
        })
        .collect()
}

/// The preset pattern (ECMA-376 Part 1, §20.1.10.51) nearest to a tile of 8 × 8 pixels, light
/// ones being the foreground (a light diagonal is written with a quarter of them light), and whether the two colours change places for it.
fn preset_of(tile: &[u8]) -> Option<(&'static str, bool)> {
    let (w, h, px) = bo_raster::decode_premultiplied(tile)?;
    if w == 0 || h == 0 {
        return None;
    }
    let light = |x: u32, y: u32| {
        let i = ((y % h) * w + x % w) as usize * 4;
        px.get(i..i + 3)
            .is_some_and(|p| p.iter().map(|v| u32::from(*v)).sum::<u32>() >= 384)
    };
    let bits: [u8; 8] =
        std::array::from_fn(|y| (0..8).fold(0, |row, x| row << 1 | u8::from(light(x, y as u32))));
    // The same pattern may start at another pixel of its tile.
    let apart = |t: [u8; 8]| -> u32 {
        (0..8usize)
            .flat_map(|dy| (0..8u32).map(move |dx| (dx, dy)))
            .map(|(dx, dy)| {
                (0..8)
                    .map(|y| (t[(y + dy) % 8].rotate_left(dx) ^ bits[y]).count_ones())
                    .sum::<u32>()
            })
            .min()
            .unwrap_or(64)
    };
    bo_drawingml::pattern::PRESETS
        .iter()
        .filter_map(|p| Some((*p, bo_drawingml::pattern::tile(p)?)))
        .flat_map(|(p, t)| [(p, false, apart(t)), (p, true, apart(t.map(|r| !r)) + 1)])
        .min_by_key(|(.., d)| *d)
        .map(|(p, swapped, _)| (p, swapped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slide_says_only_what_its_master_does_not() {
        let level = PptLevel {
            para: PptParagraph {
                bullet: Some(true),
                margin_left: Some(228_600),
                indent: Some(-228_600),
                line_spacing: Some(PptSpacing::Percent(90)),
                ..PptParagraph::default()
            },
            run: PptRun {
                size: Some(28),
                bold: true,
                color: Some(0),
                font: Some("Calibri".into()),
                ..PptRun::default()
            },
        };
        let deck = PptDeck {
            masters: vec![PptMaster {
                body: vec![level.clone()],
                ..PptMaster::default()
            }],
            ..PptDeck::default()
        };
        let conv = Conv {
            deck: &deck,
            master: deck.masters.first(),
        };
        let mut p = PptParagraph {
            runs: vec![PptRun {
                text: "x".into(),
                ..level.run.clone()
            }],
            ..level.para.clone()
        };
        let same = conv.paragraph(&p, Some(Placeholder::Body));
        assert_eq!(same, ParaSpec::plain("x"));
        p.runs[0].bold = false;
        p.runs[0].size = Some(20);
        p.bullet = Some(false);
        (p.margin_left, p.indent) = (Some(0), Some(0));
        let own = conv.paragraph(&p, Some(Placeholder::Body));
        assert_eq!(own.bullet, Some(false));
        assert_eq!((own.margin_left, own.indent), (Some(0), Some(0)));
        assert_eq!(own.line_spacing, None);
        assert_eq!(
            (own.runs[0].regular[0], own.runs[0].size),
            (true, Some(2000))
        );
        // The master itself says it in full.
        let m = conv.master_spec();
        assert_eq!(m.body[0].run.size, Some(2800));
        assert_eq!(m.body[0].para.line_spacing, Some(Spacing::Percent(90_000)));
        assert_eq!(m.minor_font.as_deref(), Some("Calibri"));
    }

    #[test]
    fn points_of_a_preset_are_known_by_its_outline() {
        // The first corners of a five-pointed star of 1905000 × 1270000.
        let path = |tip: i64| {
            vec![bo_binary::PptPath {
                segs: vec![
                    PptSeg::Move(2, 485_096),
                    PptSeg::Line(727_649, 485_099),
                    PptSeg::Line(952_500, tip),
                    PptSeg::Close,
                ],
                ..bo_binary::PptPath::default()
            }]
        };
        let size = (1_905_000, 1_270_000);
        assert!(outlines("star5", &[], &path(0), size));
        assert!(!outlines("star5", &[], &path(200_000), size));
        assert!(!outlines("heart", &[], &path(0), size));
        assert!(!outlines("star5", &[], &[], size));
        assert!(!outlines("noPreset", &[], &path(0), size));
    }

    #[test]
    fn a_tile_finds_its_preset() {
        let picture = |preset: &str| {
            let tile = bo_drawingml::pattern::tile(preset).unwrap();
            let pixels = tile
                .iter()
                .flat_map(|r| (0..8).map(move |x| (r >> (7 - x)) & 1 == 1))
                .flat_map(|on| if on { [255; 4] } else { [0, 0, 0, 255] })
                .collect();
            bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
                width: 8,
                height: 8,
                pixels,
            })
            .unwrap()
        };
        for preset in ["ltUpDiag", "dkUpDiag", "pct20", "smGrid"] {
            assert_eq!(preset_of(&picture(preset)), Some((preset, false)));
        }
        assert_eq!(preset_of(b"no picture"), None);
    }
}
