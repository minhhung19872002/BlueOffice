//! Background Styles of the Design tab: the first three background fills of the theme
//! (ECMA-376 Part 1, §20.1.4.1.7 bgFillStyleLst) in the four ground colours of its scheme.
//!
//! A style is a §19.3.1.3 bgRef together with a colour map: the slides that take it write their
//! texts light on a dark ground without a change of the texts themselves.

use super::background::ground_fill;
use super::master::{current_master, pres_edit, restructure, Ctx, Target};
use super::ops::{SlideOp, Tx};
use super::shape_paint::{PaintFill, PaintStop};
use super::{refuse, SlideSel, R};
use bo_drawingml::color::{resolve, ColorContext};
use bo_model::slide::{
    Background, Color, ColorKind, ColorMap, ColorMapOverride, Presentation, SlideMaster, Theme,
};
use bo_pptx::inherit::{clr_map_of, Level};
use serde::Serialize;

/// Number of styles: three fills in four colours.
const COUNT: u8 = 12;

/// The columns: the colour name behind `phClr`, and whether the ground is dark.
const COLUMNS: [(&str, bool); 4] = [("bg1", false), ("bg2", false), ("bg2", true), ("bg1", true)];

/// §20.1.6.8 overrideClrMapping of light and dark grounds: what the first four names stand for.
const LIGHT: [(&str, &str); 4] = [
    ("bg1", "lt1"),
    ("tx1", "dk1"),
    ("bg2", "lt2"),
    ("tx2", "dk2"),
];
const DARK: [(&str, &str); 4] = [
    ("bg1", "dk1"),
    ("tx1", "lt1"),
    ("bg2", "dk2"),
    ("tx2", "lt2"),
];

/// A tile of the gallery.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundStyle {
    /// 1 to 12, row by row.
    pub id: u8,
    /// Colour of the sample text, `RRGGBB`.
    pub text: String,
    /// The ground.
    pub fill: PaintFill,
}

fn parts(style: u8) -> Option<(u32, &'static str, bool)> {
    if !(1..=COUNT).contains(&style) {
        return None;
    }
    let (row, column) = ((style - 1) / 4, usize::from((style - 1) % 4));
    let (name, dark) = COLUMNS[column];
    // §19.3.1.3 bgRef@idx: 1001 is the first background fill.
    Some((1001 + u32::from(row), name, dark))
}

fn ground(idx: u32, name: &str) -> Background {
    Background::Ref {
        idx,
        color: Some(Color {
            kind: ColorKind::Scheme(name.into()),
            ..Color::srgb(0)
        }),
    }
}

/// `map` with its background and text names on light or dark ground.
fn mapped(map: &ColorMap, dark: bool) -> ColorMap {
    let mut out = map.clone();
    for (slot, to) in if dark { DARK } else { LIGHT } {
        match out.iter_mut().find(|(k, _)| k == slot) {
            Some((_, v)) => to.clone_into(v),
            None => out.push((slot.into(), to.into())),
        }
    }
    out
}

/// The twelve tiles in the colours of `theme`.
pub(super) fn styles(theme: Option<&Theme>, map: &ColorMap) -> Vec<BackgroundStyle> {
    let Some(theme) = theme else {
        return Vec::new();
    };
    (1..=COUNT)
        .filter_map(|id| {
            let (idx, name, dark) = parts(id)?;
            let map = mapped(map, dark);
            let cx = ColorContext {
                theme: Some(theme),
                clr_map: &map,
                ph_clr: None,
            };
            let text = resolve(
                &Color {
                    kind: ColorKind::Scheme("tx2".into()),
                    ..Color::srgb(0)
                },
                &cx,
            );
            let fill = match ground_fill(&ground(idx, name), &cx) {
                // A theme with fewer fills shows the plain colour.
                PaintFill::None => ground_fill(&ground(1001, name), &cx),
                f => f,
            };
            Some(BackgroundStyle {
                id,
                text: format!("{:02X}{:02X}{:02X}", text.r, text.g, text.b),
                fill: short(fill),
            })
        })
        .collect()
}

/// The tile of a gradient needs no more than its first ten stops.
fn short(fill: PaintFill) -> PaintFill {
    match fill {
        PaintFill::Gradient {
            stops,
            path,
            angle,
            rotate,
        } => PaintFill::Gradient {
            stops: stops.into_iter().take(10).collect::<Vec<PaintStop>>(),
            path,
            angle,
            rotate,
        },
        f => f,
    }
}

/// The style `slide` shows, if its background is one of them.
pub(super) fn style_of(pres: &Presentation, slide: usize) -> Option<u8> {
    let s = pres.slides.get(slide)?;
    let layout = pres.layouts.get(s.layout);
    let shown = s
        .data
        .background
        .as_ref()
        .or_else(|| layout?.data.background.as_ref())
        .or_else(|| pres.masters.get(layout?.master)?.data.background.as_ref())?;
    let map = clr_map_of(pres, Level::Slide(slide));
    (1..=COUNT).find(|id| {
        parts(*id).is_some_and(|(idx, name, dark)| {
            *shown == ground(idx, name) && mapped(&map, dark) == map
        })
    })
}

fn set_master(m: &mut SlideMaster, bg: &Background, dark: bool) {
    m.data.background = Some(bg.clone());
    // §19.3.1.6 clrMap.
    m.clr_map = mapped(&m.clr_map, dark);
}

/// `setBackgroundStyle`: on `slides`, or on the master of the current slide and with it on every
/// slide of that master. In the slide master view: on the master or layout shown.
pub(super) fn set(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    ctx: &Ctx,
    style: u8,
    slides: Option<&[usize]>,
) -> R<()> {
    let Some((idx, name, dark)) = parts(style) else {
        return refuse("badStyle");
    };
    let bg = ground(idx, name);
    if ctx.view {
        return restructure(tx, sel, |real, cur, _| {
            match cur {
                Some(Target::Master(m)) => {
                    if let Some(m) = real.masters.get_mut(m) {
                        set_master(m, &bg, dark);
                    }
                }
                Some(Target::Layout(l)) => {
                    let map = real
                        .layouts
                        .get(l)
                        .and_then(|l| real.masters.get(l.master))
                        .map(|m| mapped(&m.clr_map, dark));
                    if let (Some(l), Some(map)) = (real.layouts.get_mut(l), map) {
                        l.data.background = Some(bg.clone());
                        l.clr_map_ovr = Some(ColorMapOverride::Override(map));
                    }
                }
                None => return refuse("noMaster"),
            }
            Ok(cur)
        });
    }
    let Some(master) = current_master(tx.pres, sel, false) else {
        return refuse("noMaster");
    };
    let of_master = |pres: &Presentation, i: usize| {
        let layout = pres.slides.get(i).and_then(|s| pres.layouts.get(s.layout));
        layout.map(|l| l.master)
    };
    let targets: Vec<usize> = match slides {
        Some(s) => s.to_vec(),
        None => (0..tx.pres.slides.len())
            .filter(|i| of_master(tx.pres, *i) == Some(master))
            .collect(),
    };
    if slides.is_none() {
        pres_edit(tx, |p| {
            if let Some(m) = p.masters.get_mut(master) {
                set_master(m, &bg, dark);
            }
            Ok(())
        })?;
    }
    for i in targets {
        let Some(old) = tx.pres.slides.get(i).cloned() else {
            return refuse("noSlide");
        };
        let mut s = old.clone();
        if slides.is_some() {
            let map = of_master(tx.pres, i)
                .and_then(|m| tx.pres.masters.get(m))
                .map(|m| mapped(&m.clr_map, dark))
                .unwrap_or_default();
            s.data.background = Some(bg.clone());
            // §19.3.1.7 clrMapOvr.
            s.clr_map_ovr = Some(ColorMapOverride::Override(map));
        } else {
            s.data.background = None;
            s.clr_map_ovr = Some(ColorMapOverride::Master);
        }
        if s != old {
            tx.op(SlideOp::Slides {
                index: i,
                remove: vec![old],
                insert: vec![s],
            })?;
        }
    }
    Ok(())
}
