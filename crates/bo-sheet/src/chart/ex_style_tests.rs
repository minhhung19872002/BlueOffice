//! Extended charts drawn from their style part: numbers measured on exports of the styles the
//! reference spreadsheet offers for these types.

use super::*;
use bo_model::chart_style::{DataLabels, PartStyle, StyleEntry, StyleFill};

const ACCENT: Rgba = Rgba(0x44, 0x72, 0xC4, 255);
const WHITE: Rgba = Rgba(255, 255, 255, 255);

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
    let categories = (0..vals.len()).map(|i| format!("N{i}")).collect();
    let mut c = Chart {
        plots: vec![ChartPlot {
            kind,
            series: vec![ChartSeries {
                categories,
                values: vals.iter().map(|v| Some(*v)).collect(),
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
    drawn_on(c, Place::Sheet)
}

fn drawn_on(c: &Chart, place: Place) -> (Vec<Command>, Vec<Set>) {
    let (mut out, mut texts) = (Vec::new(), Vec::new());
    draw_chart_styled(
        &Workbook::default(),
        0,
        c,
        360.0,
        216.0,
        &Locale::EN_US,
        &color,
        place,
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
    // One run over both bars.
    assert!((bars[0].0 - bars[1].0).abs() < 1e-3 && (bars[0].1 - bars[1].1).abs() < 1e-3);
    assert!(bars[0].1 - bars[0].0 > 100.0);
    let want = [[168, 183, 223], [154, 171, 217], [135, 158, 215]];
    for (s, w) in bars[0].2.iter().zip(want) {
        let Rgba(r, g, b, _) = s.color;
        for (got, want) in [r, g, b].into_iter().zip(w) {
            assert!(got.abs_diff(want) <= 1, "{:?} for {w:?}", s.color);
        }
    }
}

// Measured on 2026-12-28: a funnel of 100 … 3 with labels of 40.0 pt leaves them out from the bar of
// 39.0 pt on.
#[test]
fn a_funnel_has_labels_as_wide_as_the_bars() {
    let mut c = chart(
        ChartKind::Funnel,
        &[400_000.0, 40_000.0, 4.0],
        PartStyle::default(),
    );
    c.axes.cat.deleted = true;
    let (_, texts) = drawn(&c);
    let has = |t: &str| texts.iter().any(|x| x.0 == t);
    // Bars of about 346, 35 and 0 pt.
    assert!(has("400000") && has("40000") && !has("4"), "{texts:?}");
}

// Thirty-six equal parts, as measured on 2026-12-28: the palette comes again darker, lighter and so
// on, parts of one name are not one, and a white name turns dark on the light ones.
#[test]
fn parts_of_a_sunburst_vary_the_palette() {
    let point = StyleEntry {
        fill: solid("phClr"),
        ..StyleEntry::default()
    };
    let label = StyleEntry {
        color: Some(ChartColor::Scheme("bg1".into())),
        ..StyleEntry::default()
    };
    let style = PartStyle {
        point,
        label,
        ..PartStyle::default()
    };
    let mut c = chart(ChartKind::Sunburst, &[1.0; 36], style);
    for name in &mut c.plots[0].series[0].categories {
        *name = "N".into();
    }
    c.format.data_labels = Some(DataLabels {
        category: true,
        ..DataLabels::default()
    });
    let (cmds, texts) = drawn(&c);
    let fills: Vec<Rgba> = (cmds.iter())
        .filter_map(|c| match c {
            Command::Path {
                fill: Some(Paint::Solid { color }),
                ..
            } => Some(*color),
            _ => None,
        })
        .collect();
    assert_eq!((fills.len(), texts.len()), (36, 36));
    // The first colour in its six forms.
    let want = [
        0x44_72C4, 0x26_4478, 0x69_8ED0, 0x33_5AA1, 0x8F_AADC, 0x20_3864,
    ];
    for (k, want) in want.into_iter().enumerate() {
        let Rgba(r, g, b, _) = fills[k * 6];
        let [_, wr, wg, wb] = u32::to_be_bytes(want);
        for (got, want) in [(r, wr), (g, wg), (b, wb)] {
            assert!(got.abs_diff(want) <= 2, "{k}: {:?}", fills[k * 6]);
        }
    }
    // White on the first, dark where the part is light.
    assert_eq!(texts[0].1, WHITE);
    let on = |v: [u8; 3]| ex_style::readable(WHITE, Rgba(v[0], v[1], v[2], 255)).0;
    assert_eq!(on([0x8B, 0xC1, 0x68]), 255);
    assert!(on([0xB7, 0xB7, 0xB7]) <= 8 && on([0xFF, 0xC0, 0]) < 0x40);
    // So are the labels drawn, with a style part too.
    for (fill, (_, ink)) in fills.iter().zip(texts.iter().map(|t| (&t.0, t.1))) {
        assert_eq!(ink, ex_style::readable(WHITE, *fill), "{fill:?}");
    }
    assert!(texts.iter().any(|t| t.1 != WHITE), "{fills:?}");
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
    let bars = |c: &&Command| matches!(c, Command::FillRect { color, .. } if *color == ACCENT);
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

// Styles 366, 369, 385, 398 and 424: labels on the parts of a chart keep their colour only where it
// is 4.5 times as light or as dark as the fill.
#[test]
fn labels_on_a_part_are_readable() {
    let gradient = StyleFill::Gradient(vec![(0, own(&[])), (100_000, own(&[]))], None);
    for (fill, text, want) in [
        (solid("phClr"), Some(ChartColor::Rgb(0x59_5959)), [254; 3]),
        (
            solid("phClr"),
            Some(ChartColor::Scheme("lt1".into())),
            [255; 3],
        ),
        (gradient, Some(ChartColor::Rgb(0xF2_F2F2)), [0x42; 3]),
        (StyleFill::None, None, [0xB2; 3]),
    ] {
        let style = PartStyle {
            point: StyleEntry {
                fill,
                ..StyleEntry::default()
            },
            label: StyleEntry {
                color: text,
                ..StyleEntry::default()
            },
            ..PartStyle::default()
        };
        let (_, texts) = drawn(&chart(ChartKind::Funnel, &[30.0], style));
        let Rgba(r, g, b, _) = texts.iter().find(|t| t.0 == "30").unwrap().1;
        for (got, want) in [r, g, b].into_iter().zip(want) {
            assert!(got.abs_diff(want) <= 2, "{r} {g} {b} for {want}");
        }
    }
}

// The line of the names is at the bottom of the plot, not at zero.
#[test]
fn the_axis_line_is_below_negative_values() {
    let mut c = chart(ChartKind::Waterfall, &[10.0, -30.0], PartStyle::default());
    c.format.part_style = None;
    c.format.data_labels = None;
    let (cmds, _) = drawn(&c);
    // The long lines inside the chart: those of the grid, then the axis.
    let across: Vec<f32> = cmds
        .iter()
        .filter_map(|c| match c {
            Command::Line { x1, x2, y1, y2, .. }
                if y1 == y2 && (x2 - x1).abs() > 200.0 && (1.0..210.0).contains(y1) =>
            {
                Some(*y1)
            }
            _ => None,
        })
        .collect();
    let lowest = across.iter().copied().fold(0.0_f32, f32::max);
    assert!(across.len() > 2, "{across:?}");
    assert!(
        (across[across.len() - 1] - lowest).abs() < 0.01,
        "{across:?}"
    );
}

// writer-chartex-format-1: the bars that rise, fall and total and the keys all have the fill of the
// series.
#[test]
fn a_waterfall_takes_the_fill_of_its_series() {
    let mut c = chart(
        ChartKind::Waterfall,
        &[120.0, 80.0, -45.0, 140.0],
        PartStyle::default(),
    );
    c.legend = Some("r".into());
    c.format.part_style = None;
    c.plots[0].series[0].subtotals = vec![3];
    c.plots[0].series[0].fill = Some(ChartColor::Rgb(0x33_7A_B7));
    let fill = Rgba(0x33, 0x7A, 0xB7, 255);
    let (cmds, _) = drawn(&c);
    let own = |c: &&Command| match c {
        Command::FillRect { color, .. } => *color == fill,
        Command::Path { fill: Some(p), .. } => {
            matches!(p, Paint::Solid { color } if *color == fill)
        }
        _ => false,
    };
    assert_eq!(cmds.iter().filter(own).count(), 4 + 3);
}

// Styles 385, 397 and 424 on a slide: 385, whose chart area may go without fill and line, has neither,
// the other two have both; in a workbook all three have.
#[test]
fn an_optional_chart_area_is_left_out_on_slides() {
    let area = |optional: bool, place: Place| {
        let style = PartStyle {
            area: StyleEntry {
                fill: solid("bg1"),
                line: Some((solid("tx2"), 9_525)),
                ..StyleEntry::default()
            },
            area_optional: (optional, optional),
            ..PartStyle::default()
        };
        let (cmds, _) = drawn_on(&chart(ChartKind::Funnel, &[30.0, 20.0], style), place);
        let edge = |c: &&Command| {
            matches!(c, Command::Line { x1, x2, y1, y2, .. }
                if (x2 - x1).abs() > 359.0 && y1 == y2 && (*y1 < 1.0 || *y1 > 215.0))
        };
        let back = |c: &&Command| match c {
            Command::Path {
                fill: Some(_),
                segs,
                ..
            } => segs
                .iter()
                .any(|s| matches!(s, PathSeg::L(x, y) if *x > 359.0 && *y > 215.0)),
            _ => false,
        };
        (
            cmds.iter().any(|c| back(&c)),
            cmds.iter().filter(edge).count(),
        )
    };
    assert_eq!(area(true, Place::Slide), (false, 0));
    assert_eq!(area(false, Place::Slide), (true, 2));
    assert_eq!(area(true, Place::Sheet), (true, 2));
}
