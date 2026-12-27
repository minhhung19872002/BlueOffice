//! What the shapes of a `.ppt` hold: charts with their workbooks, recorded sounds; and what of
//! the file is not read.

use bo_binary::{PptDeck, PptObject, PptShape, PptSlide};
use bo_model::slide::{AnimClass, AnimEffect, AnimOptions, AnimTrigger, Animation};
use bo_odf::OdpComment;
use bo_pptx::build::{AnimSpec, ChartSpec, DeckSpec, MediaCall, MediaSpec, ShapeSpec};

/// Contents of the deck that are not read, as keys of `legacy.lost` of the user interface;
/// `pptRecovered`: the file is damaged and its slides were found by searching it.
pub(crate) fn lost(deck: &PptDeck, out: &DeckSpec) -> Vec<&'static str> {
    let mut lost = Vec::new();
    let mut add = |key| {
        if !lost.contains(&key) {
            lost.push(key);
        }
    };
    let charts: usize = out
        .slides
        .iter()
        .flat_map(|s| &s.shapes)
        .filter(|s| s.chart.is_some())
        .count();
    let objects = || {
        let shapes = deck.slides.iter().flat_map(|s| &s.shapes);
        shapes.filter_map(|s| s.object)
    };
    if objects()
        .filter(|o| matches!(o, PptObject::Chart(_)))
        .count()
        > charts
    {
        add("charts");
    }
    for o in objects() {
        match o {
            PptObject::Other => add("objects"),
            PptObject::Clip => add("media"),
            PptObject::Chart(_) | PptObject::Sound(_) => {}
        }
    }
    if deck.slides.iter().any(|s| s.old_animations) {
        add("animations");
    }
    if deck.recovered {
        add("pptRecovered");
    }
    lost
}

/// Puts the object `o` of `deck` in the shape that shows it; one that is not read stays the
/// picture it is.
pub(super) fn put(deck: &PptDeck, o: PptObject, out: &mut ShapeSpec) {
    match o {
        PptObject::Chart(i) => {
            if let Some(c) = deck.charts.get(i).and_then(|b| chart(b)) {
                out.chart = Some(c);
                (out.picture, out.stands_for) = (None, None);
            }
        }
        PptObject::Sound(i) => {
            out.media = deck
                .sounds
                .get(i)
                .filter(|_| out.picture.is_some())
                .map(|s| MediaSpec {
                    data: s.data.clone(),
                    ext: "wav".to_owned(),
                    video: false,
                });
        }
        PptObject::Other | PptObject::Clip => {}
    }
}

/// The chart of an embedded workbook ([MS-PPT] §2.10.27, a `.xls` file whose shown sheet is the
/// chart) with its data as a workbook of today.
fn chart(xls: &[u8]) -> Option<ChartSpec> {
    let mut wb = crate::sheet::legacy_workbook(xls)?;
    let has = |i: usize| wb.sheets.get(i).is_some_and(|s| !s.charts.is_empty());
    // The first sheet with one: a file has a single chart here.
    let at = (0..wb.sheets.len()).find(|i| has(*i))?;
    let chart = wb.sheets[at].charts.first()?.clone();
    // Made of a chart whose workbook was not there: numbers that stand for the lost ones.
    let mut series = chart.plots.iter().flat_map(|p| &p.series);
    if series.all(|s| s.values.iter().all(Option::is_none)) {
        return None;
    }
    let xml = crate::slide_edit::chart::chart_xml(&chart, "rId1");
    // The workbook has only the data: a chart sheet of its own would show the same again.
    if wb.sheets[at].cells.is_empty() && wb.sheets.len() > 1 {
        wb.sheets.remove(at);
        // Views and names point at sheets by their place.
        wb.unknown.retain(|r| !r.xml.starts_with("<bookViews"));
    } else {
        wb.sheets[at].charts.clear();
    }
    let workbook = bo_xlsx::write_xlsx(&wb).ok()?;
    Some(ChartSpec { xml, workbook })
}

/// The clips of a slide that start by themselves; `places`: its shapes and where they went.
pub(super) fn playing(places: &[(&PptShape, usize)], shapes: &[ShapeSpec]) -> Vec<AnimSpec> {
    places
        .iter()
        .filter(|(s, i)| s.plays && shapes.get(*i).is_some_and(|s| s.media.is_some()))
        .map(|(_, i)| AnimSpec {
            shape: *i,
            group: false,
            animation: Animation {
                shape_id: 0,
                class: AnimClass::Other("mediacall".to_owned()),
                effect: AnimEffect::Other,
                direction: None,
                trigger: AnimTrigger::AfterPrevious,
                delay_ms: 0,
                dur_ms: 1,
                preset_id: None,
                preset_subtype: None,
                repeat: None,
                trigger_shape: None,
                trigger_bookmark: None,
                iterate: None,
                opts: AnimOptions::default(),
                source: None,
            },
            motion_path: None,
            media_call: Some(MediaCall {
                command: "playFrom(0.0)".to_owned(),
                video: false,
            }),
        })
        .collect()
}

/// The comments of a slide.
pub(super) fn comments(slide: &PptSlide) -> Vec<OdpComment> {
    slide
        .comments
        .iter()
        .map(|c| OdpComment {
            author: c.author.clone(),
            date: c.date.clone(),
            text: c.text.clone(),
            pos: Some(c.pos),
            reply: false,
            resolved: false,
        })
        .collect()
}
