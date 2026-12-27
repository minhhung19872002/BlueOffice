//! Extended charts drawn from their style part: numbers measured on exports of the styles the
//! reference spreadsheet offers for these types.

use super::*;
use bo_model::chart_style::{PartStyle, StyleEntry, StyleFill};

const ACCENT: Rgba = Rgba(0x44, 0x72, 0xC4, 255);

fn color(c: Option<&ChartColor>, i: usize) -> Rgba {
    match c.and_then(ChartColor::scheme_name) {
        Some("bg1" | "lt1") => Rgba(255, 255, 255, 255),
        Some(_) => Rgba(0, 0, 0, 255),
        None if c.is_none() && i == 0 => ACCENT,
        None => default_color(c, i),
    }
}

/// The colour of the part itself with transforms.
fn own(mods: &[(&str, i32)]) -> ChartColor {
    let mods = mods.iter().map(|(n, v)| ((*n).to_owned(), *v)).collect();
    ChartColor::SchemeMod("phClr".into(), mods)
}

fn solid(name: &str) -> StyleFill {
    StyleFill::Solid(ChartColor::Scheme(name.into()))
}

fn chart(kind: ChartKind, vals: &[f64], style: PartStyle) -> Chart {
    let cats = (0..vals.len()).map(|i| format!("N{i}")).collect();
    let mut c = Chart {
        plots: vec![ChartPlot {
            kind,
            series: vec![ChartSeries {
                cats,
                vals: vals.iter().map(|v| Some(*v)).collect(),
                ..ChartSeries::default()
            }],
            ..ChartPlot::default()
        }],
        ..Chart::default()
    };
    c.format.part_style = Some(Box::new(style));
    c.format.data_labels = Some(DataLabels {
        value: true,
        ..DataLabels::default()
    });
    c
}

/// A drawn text, its colour and how it is set.
type Set = (String, Rgba, Pen);

fn drawn(c: &Chart) -> (Vec<Command>, Vec<Set>) {
    let (mut out, mut texts) = (Vec::new(), Vec::new());
    draw_chart_styled(
        &Workbook::default(),
        0,
        c,
        360.0,
        216.0,
        &Locale::EN_US,
        &color,
        Place::Sheet,
        None,
        &mut |t, r, _, _, c, pen, _| {
            if r[2] - r[0] < MEASURE {
                texts.push((t.to_owned(), c, pen));
            }
        },
        &mut out,
    );
    (out, texts)
}

// Style 369 on accent 1: the export has 168,183,223 – 154,171,217 – 135,158,215.
#[test]
fn a_gradient_of_the_style_has_the_measured_stops() {
    let stop = |at, a, s, t| (at, own(&[("lumMod", a), ("satMod", s), ("tint", t)]));
    let stops = vec![
        stop(0, 110_000, 105_000, 67_000),
        stop(50_000, 105_000, 103_000, 73_000),
        stop(100_000, 105_000, 109_000, 81_000),
    ];
    let point = StyleEntry {
        fill: StyleFill::Gradient(stops, Some(5_400_000)),
        ..StyleEntry::default()
    };
    let style = PartStyle {
        point,
        ..PartStyle::default()
    };
    let (cmds, _) = drawn(&chart(ChartKind::Funnel, &[30.0, 20.0], style));
    let bars: Vec<_> = cmds
        .iter()
        .filter_map(|c| match c {
            Command::Path {
                fill: Some(Paint::Linear { y1, y2, stops, .. }),
                ..
            } => Some((*y1, *y2, stops.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 2);
    // Each bar from its own top to its own bottom.
    assert!(bars[0].1 <= bars[1].0 && bars[0].0 < bars[0].1);
    let want = [[168, 183, 223], [154, 171, 217], [135, 158, 215]];
    for (s, w) in bars[0].2.iter().zip(want) {
        let Rgba(r, g, b, _) = s.color;
        for (got, want) in [r, g, b].into_iter().zip(w) {
            assert!(got.abs_diff(want) <= 1, "{:?} for {w:?}", s.color);
        }
    }
}

// A negative value of a funnel has a name but neither bar nor label.
#[test]
fn a_funnel_leaves_negative_values_out() {
    let point = StyleEntry {
        fill: solid("phClr"),
        ..StyleEntry::default()
    };
    let style = PartStyle {
        point,
        ..PartStyle::default()
    };
    let (cmds, texts) = drawn(&chart(ChartKind::Funnel, &[34.0, -12.0, 41.0], style));
    let bars = |c: &&Command| matches!(c, Command::Path { fill: Some(Paint::Solid { color }), .. } if *color == ACCENT);
    assert_eq!(cmds.iter().filter(bars).count(), 2);
    let texts: Vec<&str> = texts.iter().map(|t| t.0.as_str()).collect();
    assert!(texts.contains(&"N1") && texts.contains(&"41"));
    assert!(!texts.iter().any(|t| t.contains("12")), "{texts:?}");
}

// Styles 366 to 372 swept from 90 to 330 pt high: a unit with n intervals is taken when n − 1 lines
// of 10.5 pt fit, its labels are shown when n fit.
#[test]
fn values_without_a_line_each_are_left_out() {
    let values = |h: f64| {
        let c = chart(ChartKind::Waterfall, &[148.0], PartStyle::default());
        let mut texts = Vec::new();
        draw_chart_with(
            &Workbook::default(),
            0,
            &c,
            360.0,
            h,
            &Locale::EN_US,
            &color,
            true,
            &mut |t, r, _, _, _, _| {
                if r[2] - r[0] < MEASURE && t.parse::<f64>().is_ok() && t != "148" {
                    texts.push(t.to_owned());
                }
            },
            &mut Vec::new(),
        );
        texts.len()
    };
    let counts: Vec<usize> = (40..200).map(|h| values(f64::from(h))).collect();
    // By 20 up to 160: nine labels where there is room, never a unit finer than the usual one.
    assert_eq!(counts.last(), Some(&9));
    assert!(counts.contains(&0) && counts.contains(&5), "{counts:?}");
}

// Styles 406 and 408: a box with a line of its own colour (#4472C4) has lines of #365B9D; without a
// line in the style they are 2.25 pt wide in the colour of the series.
#[test]
fn lines_of_a_box_differ_from_its_fill() {
    let lines = |line: Option<(StyleFill, u32)>| {
        let point = StyleEntry {
            fill: solid("phClr"),
            line,
            ..StyleEntry::default()
        };
        let style = PartStyle {
            point,
            ..PartStyle::default()
        };
        let (cmds, _) = drawn(&chart(ChartKind::BoxWhisker, &[1.0, 5.0, 9.0, 14.0], style));
        cmds.iter()
            .find_map(|c| match c {
                Command::Path {
                    fill: Some(_),
                    stroke: Some(s),
                    ..
                } => Some((s.color, s.width)),
                _ => None,
            })
            .unwrap()
    };
    let (Rgba(r, g, b, _), w) = lines(Some((solid("phClr"), 9_525)));
    assert!(r.abs_diff(0x36) <= 1 && g.abs_diff(0x5B) <= 1 && b.abs_diff(0x9D) <= 1);
    assert!((w - 0.75).abs() < 1e-6);
    let (c, _) = lines(Some((solid("lt1"), 9_525)));
    assert_eq!(c, Rgba(255, 255, 255, 255));
    assert_eq!(lines(None), (ACCENT, 2.25));
}

// The title of style 396 is bold, in capitals and spaced; an area and lines the style does not name
// are not drawn.
#[test]
fn texts_and_background_are_those_of_the_style() {
    let title = StyleEntry {
        color: Some(ChartColor::Scheme("lt1".into())),
        size: 1_800,
        bold: true,
        caps: true,
        spacing: 120,
        ..StyleEntry::default()
    };
    let style = PartStyle {
        title,
        ..PartStyle::default()
    };
    let mut c = chart(ChartKind::Waterfall, &[3.0, 4.0], style);
    c.title = Some("Chart Title".into());
    c.format.ex.no_connectors = true;
    let (cmds, texts) = drawn(&c);
    assert!(cmds.is_empty(), "{cmds:?}");
    let pen = Pen {
        bold: true,
        spacing: 1.2,
    };
    let want = ("CHART TITLE".to_owned(), Rgba(255, 255, 255, 255), pen);
    assert_eq!(texts[0], want);
    // Without a colour in the style black.
    assert_eq!(texts.last().unwrap().1, Rgba(0, 0, 0, 255));
    c.format.part_style.as_mut().unwrap().area = StyleEntry {
        fill: solid("lt1"),
        line: Some((solid("tx1"), 9_525)),
        ..StyleEntry::default()
    };
    // The area and its four edges.
    assert_eq!(drawn(&c).0.len(), 5);
}
