//! Format Background with the fills of the Format Shape pane: `backgroundFormat` reads what a
//! slide shows behind its objects (ECMA-376 Part 1, §19.3.1.1 bg), `setBackgroundPaint` sets it.

use super::master::{
    background_rid, drop_rel_if_unused, picture_background, put_background, Ctx, PictureOpts,
};
use super::ops::Tx;
use super::shape_paint::{fill_of, read_fill, PaintFill};
use super::{refuse, SlideSel, R};
use bo_drawingml::color::{resolve, ColorContext};
use bo_model::slide::{Background, Presentation};
use bo_pptx::inherit::{clr_map_of, theme_of, Level};
use serde::Serialize;

/// Answer of `backgroundFormat`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundFormat {
    /// The fill shown.
    pub fill: PaintFill,
    /// It is the slide's own, not its layout's or master's.
    pub own: bool,
}

/// What `slide` shows behind its objects.
pub fn background_format(pres: &Presentation, slide: usize) -> Option<BackgroundFormat> {
    let s = pres.slides.get(slide)?;
    let layout = pres.layouts.get(s.layout);
    let own = s.data.background.as_ref();
    let shown = own
        .or_else(|| layout?.data.background.as_ref())
        .or_else(|| pres.masters.get(layout?.master)?.data.background.as_ref());
    let level = Level::Slide(slide);
    let theme = theme_of(pres, level);
    let map = clr_map_of(pres, level);
    let context = |ph_clr| ColorContext {
        theme,
        clr_map: &map,
        ph_clr,
    };
    let fill = match shown {
        Some(Background::Props { fill, .. }) => read_fill(Some(fill), &context(None)),
        Some(bg @ Background::Ref { .. }) => ground_fill(bg, &context(None)),
        None => PaintFill::None,
    };
    Some(BackgroundFormat {
        fill,
        own: own.is_some(),
    })
}

/// The fill a §19.3.1.3 bgRef stands for: 1001 is the theme's first §20.1.4.1.7 background fill.
pub(super) fn ground_fill(bg: &Background, cx: &ColorContext<'_>) -> PaintFill {
    let Background::Ref { idx, color } = bg else {
        return PaintFill::None;
    };
    let ph_clr = color.as_ref().map(|c| resolve(c, cx));
    let i = *idx as usize;
    let f = cx
        .theme
        .map(|t| &t.formats)
        .and_then(|f| match i.checked_sub(1001) {
            Some(i) => f.bg_fill_styles.get(i),
            None => f.fill_styles.get(i.checked_sub(1)?),
        });
    read_fill(
        f,
        &ColorContext {
            theme: cx.theme,
            clr_map: cx.clr_map,
            ph_clr,
        },
    )
}

/// `setBackgroundPaint`: `view` is the slide master view, `all` every slide.
pub(super) fn cmd_background(
    tx: &mut Tx<'_>,
    sel: &mut SlideSel,
    view: bool,
    p: &PaintFill,
    all: bool,
) -> R<()> {
    match p {
        PaintFill::Picture {
            data,
            tile,
            offsets,
            transparency,
            rotate,
        } => {
            if view {
                return refuse("masterView");
            }
            let opts = PictureOpts {
                tile: tile.clone(),
                offsets: Some(*offsets),
                transparency: *transparency,
                rotate: Some(*rotate),
            };
            picture_background(tx, sel, data.as_deref(), &opts, all)
        }
        PaintFill::None => refuse("badFill"),
        p => {
            let fill = fill_of(p)?;
            let slides = if all && !view {
                0..tx.pres.slides.len()
            } else {
                sel.slide..sel.slide + 1
            };
            // Pictures no longer shown leave the file.
            let old: Vec<(usize, String)> = slides
                .filter_map(|i| Some((i, background_rid(tx.pres.slides.get(i)?)?)))
                .collect();
            let ctx = Ctx {
                view,
                used: Vec::new(),
            };
            put_background(tx, sel, &ctx, Some(fill), all)?;
            for (i, rid) in old {
                drop_rel_if_unused(tx, i, &rid)?;
            }
            Ok(())
        }
    }
}
