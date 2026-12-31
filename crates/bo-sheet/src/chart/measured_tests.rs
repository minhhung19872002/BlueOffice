//! Places read off PDF exports of the reference spreadsheet: charts of 501.6 × 290.4 pt with labels of
//! 9 pt and a title of 14 pt, as its gallery makes them.
#![allow(clippy::unwrap_used)]

use super::*;

const W: f64 = 501.6;
const H: f64 = 290.4;

/// A text drawn: what and where.
type Text = (String, [f64; 4]);

fn chart(kind: &str, cats: &[&str], values: &[&[f64]]) -> Chart {
    let mut p = plot_for(kind);
    p.series = values
        .iter()
        .enumerate()
        .map(|(k, v)| ChartSeries {
            name: Some(format!("Series {}", k + 1)),
            categories: cats.iter().map(|c| (*c).to_owned()).collect(),
            values: v.iter().map(|v| Some(*v)).collect(),
            ..ChartSeries::default()
        })
        .collect();
    let mut c = Chart {
        plots: vec![p],
        title: Some("Chart Title".into()),
        ..Chart::default()
    };
    view_for_type(&mut c);
    c.format.font_size = Some(900);
    c.format.title_size = Some(1400);
    // As the reference app writes it.
    c.format.title_plain = Some(false);
    c
}

fn drawn(c: &Chart) -> (Vec<Command>, Vec<Text>) {
    let (mut out, mut texts) = (Vec::new(), Vec::new());
    draw_chart_with(
        &Workbook::default(),
        0,
        c,
        W,
        H,
        &Locale::EN_US,
        &default_color,
        false,
        &mut |t, r, _, _, _, _| {
            if r[0] < 1e6 && r[2] - r[0] < MEASURE {
                texts.push((t.to_owned(), r));
            }
        },
        &mut out,
    );
    (out, texts)
}

/// Bounds of every filled shape in `c` (however transparent): left, top, right, bottom.
fn shapes(cmds: &[Command], c: Rgba) -> Vec<[f64; 4]> {
    let same = |x: Rgba| (x.0, x.1, x.2) == (c.0, c.1, c.2);
    cmds.iter()
        .filter_map(|x| match x {
            Command::FillRect { x, y, w, h, color } if same(*color) => {
                Some([*x, *y, *x + *w, *y + *h].map(f64::from))
            }
            Command::Path {
                segs,
                fill: Some(Paint::Solid { color }),
                ..
            } if same(*color) => {
                let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for s in segs {
                    if let PathSeg::M(x, y) | PathSeg::L(x, y) | PathSeg::C(_, _, _, _, x, y) = s {
                        let (x, y) = (f64::from(*x), f64::from(*y));
                        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    }
                }
                Some(b)
            }
            _ => None,
        })
        .collect()
}

fn near(got: &[f64], want: &[f64], by: f64) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= by, "{got:?} instead of {want:?}");
    }
}

/// Middle of the box of `text`.
fn middle(texts: &[Text], text: &str) -> (f64, f64) {
    let r = texts
        .iter()
        .find(|t| t.0 == text)
        .unwrap_or_else(|| panic!("no {text} in {texts:?}"))
        .1;
    (f64::midpoint(r[0], r[2]), f64::midpoint(r[1], r[3]))
}

const QUARTERS: [&str; 4] = ["1st Qtr", "2nd Qtr", "3rd Qtr", "4th Qtr"];

/// The radius of a pie is 109.7 pt, 94.6 when its labels are or may be outside.
#[test]
fn a_pie_leaves_room_for_labels_outside() {
    let mut c = chart("pie", &QUARTERS, &[&[8.2, 3.2, 1.4, 1.2]]);
    c.legend = Some("b".into());
    let top = |c: &Chart| {
        let (cmds, _) = drawn(c);
        shapes(&cmds, default_color(None, 0))
            .into_iter()
            .map(|b| b[1])
            .fold(f64::MAX, f64::min)
    };
    near(&[top(&c)], &[37.1], 0.6);
    let label = |pos: &str| bo_model::chart_style::DataLabels {
        value: true,
        pos: Some(pos.into()),
        ..bo_model::chart_style::DataLabels::default()
    };
    for (pos, want) in [
        ("inEnd", 37.1),
        ("ctr", 37.1),
        ("outEnd", 52.2),
        ("bestFit", 52.2),
    ] {
        c.format.data_labels = Some(label(pos));
        near(&[top(&c)], &[want], 0.6);
    }
    // Where the labels stand, from the centre of the pie at (250.8, 146.8).
    for (pos, first, last) in [
        ("outEnd", (104.7, 28.9), (-33.8, -101.1)),
        ("ctr", (52.9, 15.4), (-14.6, -52.0)),
        ("bestFit", (77.4, 26.7), (-21.6, -80.5)),
    ] {
        c.format.data_labels = Some(label(pos));
        let (_, texts) = drawn(&c);
        for (text, want) in [("8.2", first), ("1.2", last)] {
            let (x, y) = middle(&texts, text);
            near(&[x - 250.8, y - 146.8], &[want.0, want.1], 6.0);
        }
    }
}

/// The rim of a radar chart: 101.1 pt around (250.8, 169.7), the first name 9.7 pt above it.
#[test]
fn a_radar_chart_is_as_large_as_measured() {
    let cats = ["Category 1", "Category 2", "Category 3", "Category 4"];
    let mut c = chart(
        "radar",
        &cats,
        &[
            &[4.3, 2.5, 3.5, 4.5],
            &[2.4, 4.4, 1.8, 2.8],
            &[2.0, 2.0, 3.0, 5.0],
        ],
    );
    c.legend = Some("t".into());
    let (_, texts) = drawn(&c);
    near(&[middle(&texts, "Category 1").1], &[68.6 - 9.7], 1.5);
    near(&[middle(&texts, "Category 3").1], &[270.8 + 10.4], 1.5);
    let r = |t: &str| texts.iter().find(|x| x.0 == t).unwrap().1;
    near(
        &[r("Category 2")[0], r("Category 4")[2]],
        &[356.0, 145.6],
        1.5,
    );
}

/// The labels a chart inserted from the gallery has.
fn as_inserted(mut c: Chart) -> Chart {
    insert_look(&mut c, Some("Chart Title"));
    c.title = Some("Chart Title".into());
    c
}

/// Bars of a waterfall chart, columns of a histogram and a Pareto chart, bars of a funnel.
#[test]
fn extended_charts_stand_as_measured() {
    let color = |i| default_color(None, i);
    let cats = ["Start", "Up", "Down", "More", "Less", "End"];
    let c = as_inserted(chart(
        "waterfall",
        &cats,
        &[&[100.0, 20.0, -35.0, 50.0, -15.0, 120.0]],
    ));
    let (cmds, texts) = drawn(&c);
    // The last shapes are the bars, before them the key of the legend.
    let up = shapes(&cmds, color(0));
    near(&up[1][1..], &[198.5, 90.8, 267.3], 1.5);
    near(&up[4][1..], &[101.9, 481.9, 184.6], 1.5);
    let down = shapes(&cmds, color(1));
    near(&down[1][1..], &[184.7, 247.3, 208.7], 1.5);
    near(
        &[middle(&texts, "Down").1, middle(&texts, "Total").1],
        &[280.2, 39.6],
        1.5,
    );
    near(
        &[middle(&texts, "-35").1, middle(&texts, "20").1],
        &[215.1, 179.9],
        1.5,
    );

    let mut c = chart(
        "funnel",
        &["Stage 1", "Stage 2", "Stage 3"],
        &[&[500.0, 425.0, 200.0]],
    );
    c.legend = None;
    let (cmds, _) = drawn(&c);
    let bars = shapes(&cmds, color(0));
    near(
        &[bars[0][1], bars[2][3], bars[0][2]],
        &[28.9, 282.3, 494.9],
        2.0,
    );
    // The values only when the file asks for labels, as a new chart does.
    let value = |c: &Chart| drawn(c).1.iter().any(|t| t.0 == "425");
    assert!(!value(&c) && value(&as_inserted(c)));

    let cats = ["Wrong", "Late", "Broken", "Dirty", "Other"];
    let mut c = chart("pareto", &cats, &[&[42.0, 61.0, 18.0, 9.0, 5.0]]);
    c.legend = None;
    let (cmds, texts) = drawn(&c);
    let bars = shapes(&cmds, color(0));
    near(
        &[bars[0][1], bars[1][1], bars[0][3]],
        &[62.9, 126.7, 267.4],
        1.5,
    );
    // Shares by ten on the axis at the right.
    assert!(texts.iter().any(|t| t.0 == "70%") && texts.iter().any(|t| t.0 == "70"));
    near(&[middle(&texts, "100%").1], &[33.4], 1.5);
}

/// Five series in PowerPoint: the columns of a histogram and a Pareto chart side by side, a fifth of
/// one apart, together as wide as the slot; a line for each series.
#[test]
fn series_of_a_histogram_and_a_pareto_chart_stand_side_by_side() {
    let color = |i| default_color(None, i);
    let cats = ["1", "2", "3", "4", "5"];
    let rows: [&[f64]; 3] = [
        &[120.0, 90.0, 150.0, 75.0, 110.0],
        &[44.0, 48.0, 52.0, 42.0, 46.0],
        &[55.0, 58.0, 57.0, 49.0, 61.0],
    ];
    for (kind, lines) in [("histogram", 0), ("pareto", 3)] {
        let mut c = chart(kind, &cats, &rows);
        c.legend = None;
        let (cmds, _) = drawn(&c);
        let first = |i| shapes(&cmds, color(i))[0];
        let [a, b, d] = [first(0), first(1), first(2)];
        let wide = a[2] - a[0];
        near(&[b[0] - a[0], d[0] - b[0]], &[1.2 * wide, 1.2 * wide], 0.3);
        let next = shapes(&cmds, color(0))[1];
        near(&[next[0] - a[0]], &[3.4 * wide], 0.3);
        let thick = |c: &&Command| matches!(c, Command::Path { stroke: Some(s), .. } if (s.width - 2.25).abs() < 0.01);
        assert_eq!(cmds.iter().filter(thick).count(), lines, "{kind}");
    }
}

/// The largest first, clockwise from the top: branch 2, branch 3, branch 1.
#[test]
fn trees_are_drawn_from_the_largest() {
    let leaves = [
        "Leaf 1", "Leaf 2", "Leaf 3", "Leaf 4", "Leaf 5", "Leaf 6", "Leaf 7", "Leaf 8",
    ];
    let top = [1, 1, 1, 2, 2, 3, 3, 3]
        .map(|b| format!("Branch {b}"))
        .to_vec();
    let values: &[f64] = &[22.0, 12.0, 18.0, 87.0, 88.0, 17.0, 14.0, 25.0];
    for kind in ["treemap", "sunburst"] {
        let mut c = chart(kind, &leaves, &[values]);
        let names = |c: &Chart| drawn(c).1.iter().any(|t| t.0.starts_with("Leaf"));
        assert!(!names(&c), "{kind}: names nobody asked for");
        c = as_inserted(c);
        c.legend = None;
        c.plots[0].series[0].levels = vec![leaves.map(String::from).to_vec(), top.clone()];
        let (cmds, texts) = drawn(&c);
        let order: Vec<Rgba> = cmds
            .iter()
            .filter_map(|x| match x {
                Command::Path {
                    fill: Some(Paint::Solid { color }),
                    ..
                } => Some(*color),
                _ => None,
            })
            .collect();
        let want: &[usize] = if kind == "treemap" {
            &[1, 1, 2, 2, 2, 0, 0, 0]
        } else {
            &[1, 2, 0, 1, 1, 2, 2, 2, 0, 0, 0]
        };
        let want: Vec<Rgba> = want.iter().map(|i| default_color(None, *i)).collect();
        assert_eq!(order, want, "{kind}");
        assert!(texts.iter().any(|t| t.0 == "Branch 2"), "{texts:?}");
        // Fewer values than leaves, or more: nothing breaks.
        c.plots[0].series[0].values.truncate(3);
        drawn(&c);
        c.plots[0].series[0].values = vec![Some(1.0); 12];
        drawn(&c);
    }
}

/// Bars over dates stand at their dates.
#[test]
fn a_date_axis_keeps_the_time_between_the_points() {
    // 1, 2 and 5 January 2002.
    let mut c = chart("column", &["37257", "37258", "37261"], &[&[1.0, 2.0, 3.0]]);
    c.legend = None;
    c.axes.date = true;
    c.axes.cat.source_fmt = Some("d/m/yyyy".into());
    let (cmds, texts) = drawn(&c);
    let bars = shapes(&cmds, default_color(None, 0));
    let step = bars[1][0] - bars[0][0];
    near(&[bars[2][0] - bars[0][0]], &[4.0 * step], 0.1);
    assert!(texts.iter().any(|t| t.0 == "3/1/2002"), "{texts:?}");
}

/// A chart of so many points that only the peaks of their groups are drawn keeps them at their dates:
/// a gap of 5 500 days in the middle of 11 000, with two points each, stays empty.
#[test]
fn peaks_of_many_points_stand_at_their_dates() {
    let days: Vec<String> = (0..22_000)
        .map(|i| i / 2)
        .map(|i| (20_000 + i + if i < 5_500 { 0 } else { 5_500 }).to_string())
        .collect();
    let days: Vec<&str> = days.iter().map(String::as_str).collect();
    let mut c = chart("column", &days, &[&vec![1.0; days.len()]]);
    c.legend = None;
    c.axes.date = true;
    let bars = shapes(&drawn(&c).0, default_color(None, 0));
    let (from, to) = (bars[0][0], bars[bars.len() - 1][0]);
    let gap = bars
        .windows(2)
        .map(|b| b[1][0] - b[0][0])
        .fold(0.0, f64::max);
    near(&[gap], &[(to - from) / 3.0], 1.0);
}

/// Days of thirty years in no order: the only high one stands at its own date.
#[test]
fn a_peak_among_unordered_dates_stands_at_its_own() {
    let day = |i: u32| i * 7_919 % 11_000;
    let days: Vec<String> = (0..11_000).map(|i| (20_000 + day(i)).to_string()).collect();
    let days: Vec<&str> = days.iter().map(String::as_str).collect();
    let values: Vec<f64> = (0..11_000)
        .map(|i| if day(i) == 2_750 { 9.0 } else { 1.0 })
        .collect();
    let mut c = chart("column", &days, &[&values]);
    c.legend = None;
    c.axes.date = true;
    let bars = shapes(&drawn(&c).0, default_color(None, 0));
    let lefts = || bars.iter().map(|b| b[0]);
    let (from, to) = (
        lefts().fold(f64::MAX, f64::min),
        lefts().fold(0.0, f64::max),
    );
    let top = bars.iter().map(|b| b[1]).fold(f64::MAX, f64::min);
    let peak: Vec<f64> = (bars.iter().filter(|b| b[1] < top + 1.0))
        .map(|b| b[0])
        .collect();
    near(&peak, &[from + (to - from) / 4.0], 0.5);
}

/// Where the texts of a 3-D chart of 828 × 343 pt on a slide are: the end of right-aligned ones, the
/// start of left-aligned ones, the middle of centred ones; and the height of their middle.
fn places(c: &Chart) -> Vec<(String, f64, f64)> {
    let (mut out, mut texts) = (Vec::new(), Vec::new());
    draw_chart_with(
        &Workbook::default(),
        0,
        c,
        828.0,
        343.0,
        &Locale::EN_US,
        &default_color,
        false,
        &mut |t, r, a, size, color, out| {
            if r[2] - r[0] >= MEASURE {
                // Widths of a common sans serif: digits .507 em, letters about .43.
                let em = |c: char| match c {
                    '0'..='9' => 0.507,
                    ' ' => 0.226,
                    '/' => 0.386,
                    _ => 0.43,
                };
                out.push(Command::Glyphs {
                    face: 0,
                    size: size as f32,
                    x: (r[2] - t.chars().map(em).sum::<f64>() * size) as f32,
                    y: 0.0,
                    color,
                    text: t.to_owned(),
                    glyphs: Vec::new(),
                });
            } else {
                let x = match a {
                    Align::Left => r[0],
                    Align::Center => f64::midpoint(r[0], r[2]),
                    Align::Right => r[2],
                };
                texts.push((t.to_owned(), x, f64::midpoint(r[1], r[3])));
            }
        },
        &mut out,
    );
    texts
}

/// Kind, grouping, texts with their places.
type Solid = (
    &'static str,
    Option<&'static str>,
    &'static [(&'static str, f64, f64)],
);

/// The labels stand at the corners of the scene: the camera, the proportions and the scale of the
/// value axis are those of exports of the reference presentation app (12 pt labels, 18.6 pt title).
#[test]
fn solids_stand_where_measured() {
    let cases: [Solid; 7] = [
        (
            "column",
            Some("clustered"),
            &[("0", 52.0, 287.1), ("5", 52.0, 73.0), ("4.5", 52.0, 94.4)][..],
        ),
        (
            "column",
            Some("stacked"),
            &[
                ("0", 65.0, 287.3),
                ("14", 65.0, 89.3),
                ("Category 4", 635.0, 302.3),
            ],
        ),
        (
            "column",
            Some("standard"),
            &[
                ("0", 44.0, 287.5),
                ("5", 44.0, 154.2),
                ("Category 4", 535.0, 302.4),
            ],
        ),
        (
            "bar",
            Some("clustered"),
            &[
                ("5", 787.0, 302.0),
                ("Category 1", 73.0, 258.1),
                ("Category 4", 73.0, 84.4),
            ],
        ),
        (
            "line",
            None,
            &[
                ("0", 117.0, 218.6),
                ("5", 108.0, 97.5),
                ("Category 1", 183.0, 243.8),
                ("Category 4", 571.5, 293.1),
            ],
        ),
        (
            "surface",
            None,
            &[
                ("0", 127.0, 219.2),
                ("5", 118.0, 97.0),
                ("Category 1", 138.5, 237.5),
                ("Category 4", 653.5, 302.9),
            ],
        ),
        (
            "surfaceTop",
            None,
            &[("Category 1", 248.0, 300.5), ("Category 4", 566.0, 300.5)],
        ),
    ];
    let cats = ["Category 1", "Category 2", "Category 3", "Category 4"];
    let vals: [&[f64]; 3] = [
        &[4.3, 2.5, 3.5, 4.5],
        &[2.4, 4.4, 1.8, 2.8],
        &[2.0, 2.0, 3.0, 5.0],
    ];
    for (kind, grouping, want) in cases {
        let top = kind == "surfaceTop";
        let mut c = chart(if top { "surface" } else { kind }, &cats, &vals);
        c.legend = Some("b".into());
        c.format.font_size = Some(1197);
        c.format.title_size = Some(1862);
        c.plots[0].grouping = grouping.map(String::from).or(c.plots[0].grouping.take());
        c.plots[0].three_d = !top;
        c.axes.view3d = Some(bo_model::sheet::View3D {
            r_ang_ax: matches!(kind, "column" | "bar"),
            ..bo_model::sheet::View3D::new_chart(false)
        });
        c.axes.val.cross_mid = kind.starts_with("surface");
        let got = places(&c);
        for (text, x, y) in want {
            // The value axis is drawn before the names of the series.
            let g = got
                .iter()
                .find(|g| g.0 == *text)
                .unwrap_or_else(|| panic!("{kind} {grouping:?}: no {text} in {got:?}"));
            assert!(
                (g.1 - x).abs() < 6.0 && (g.2 - y).abs() < 4.0,
                "{kind} {grouping:?}: {g:?} instead of {x} {y} in {got:?}"
            );
        }
    }
}

/// Stacked areas are higher than areas one behind the other: (n - 1) / n of the plot, whatever the
/// number of series (eight exports, 2 - 12 points).
#[test]
fn stacked_area_slabs_stand_where_measured() {
    let names = ["5/1/2002", "6/1/2002", "7/1/2002", "8/1/2002", "9/1/2002"];
    let vals: [&[f64]; 2] = [
        &[32.0, 32.0, 28.0, 12.0, 15.0],
        &[12.0, 12.0, 12.0, 21.0, 28.0],
    ];
    let mut c = chart("area", &names, &vals);
    c.legend = Some("b".into());
    c.format.font_size = Some(1197);
    c.format.title_size = Some(1862);
    c.plots[0].grouping = Some("stacked".into());
    c.plots[0].three_d = true;
    c.axes.val.cross_mid = true;
    c.axes.view3d = Some(bo_model::sheet::View3D {
        r_ang_ax: false,
        ..bo_model::sheet::View3D::new_chart(false)
    });
    let got = places(&c);
    // Ours stands 5 - 7 pt further to the right, the size is the same.
    for (text, x, y) in [
        ("0", 93.9, 209.9),
        ("45", 80.7, 63.2),
        ("5/1/2002", 105.0, 227.8),
        ("9/1/2002", 704.8, 302.9),
    ] {
        let g = got
            .iter()
            .find(|g| g.0 == text)
            .unwrap_or_else(|| panic!("no {text} in {got:?}"));
        assert!(
            (g.1 - x).abs() < 8.0 && (g.2 - y).abs() < 4.0,
            "{g:?} instead of {x} {y} in {got:?}"
        );
    }
}

/// The largest bubble of a chart is a quarter of the plot's shorter side or a little more across, the others by area;
/// the axes make room for them (values −2 – 12, x 0 – 3.5).
#[test]
fn bubbles_have_the_measured_size_and_room() {
    let mut c = chart(
        "bubble",
        &["1", "2", "3"],
        &[&[0.7, 2.7, 10.0], &[2.6, 0.8, 8.0]],
    );
    c.legend = Some("b".into());
    c.plots[0].series[0].sizes = vec![Some(1.8), Some(3.2), Some(4.0)];
    c.plots[0].series[1].sizes = vec![Some(1.0); 3];
    let (cmds, texts) = drawn(&c);
    let got = shapes(&cmds, default_color(None, 0));
    for (want, by) in [
        ([137.8, 196.3, 173.6, 232.1], 1.0),
        ([263.5, 159.0, 311.3, 206.7], 1.0),
        ([392.4, 41.7, 445.8, 95.1], 1.0),
    ] {
        assert!(
            got.iter()
                .any(|g| g.iter().zip(want).all(|(g, w)| (g - w).abs() <= by)),
            "no bubble {want:?} in {got:?}"
        );
    }
    near(
        &[middle(&texts, "-2").1, middle(&texts, "12").1],
        &[256.9, 37.4],
        1.0,
    );
    near(&[middle(&texts, "3.5").0], &[485.0], 1.5);
}

/// The equation and R² of a trend line stand at its end, above it.
#[test]
fn a_trend_label_stands_where_measured() {
    let mut c = chart(
        "scatter",
        &["1", "2", "3", "4", "5", "6"],
        &[&[2.1, 3.9, 6.8, 7.2, 11.5, 12.1]],
    );
    c.legend = None;
    c.plots[0].series[0].trendlines = vec![bo_model::sheet::Trendline {
        kind: "linear".into(),
        disp_eq: true,
        disp_r2: true,
        ..bo_model::sheet::Trendline::default()
    }];
    let (_, texts) = drawn(&c);
    let at = |start: &str| {
        let t = texts.iter().find(|t| t.0.starts_with(start)).unwrap();
        (t.0.clone(), f64::midpoint(t.1[1], t.1[3]))
    };
    let (equation, y) = at("y = ");
    assert_eq!(equation, "y = 2.0914x - 0.0533");
    near(&[y], &[57.1], 1.5);
    // After an R with a raised 2.
    let (fit, y) = at("= ");
    assert_eq!(fit, "= 0.9624");
    near(&[y], &[68.2], 1.5);
}

/// A trend line that ends above its plot has its label 6 pt under the upper end.
#[test]
fn a_trend_label_stays_in_the_plot() {
    let v = [3.0, 4.1, 8.0, 13.0, 30.0, 40.0, 130.0, 140.0];
    let cats = ["1", "2", "3", "4", "5", "6", "7", "8"];
    let mut c = chart("column", &cats, &[&v]);
    c.legend = None;
    c.axes.max = Some(140.0);
    c.plots[0].series[0].trendlines = vec![bo_model::sheet::Trendline {
        kind: "exp".into(),
        disp_eq: true,
        disp_r2: true,
        ..bo_model::sheet::Trendline::default()
    }];
    let (cmds, texts) = drawn(&c);
    // The last column is as high as the plot.
    let bars = shapes(&cmds, default_color(None, 0));
    let top = bars.iter().fold(f64::MAX, |t, b| t.min(b[1]));
    let t = texts.iter().find(|t| t.0.starts_with("y = ")).unwrap();
    // The middle of the first of two lines of 11 pt in a box of 24.97 pt.
    let y = f64::midpoint(t.1[1], t.1[3]) - top;
    near(&[y], &[6.0 + 1.5 + 5.5], 1.0);
}

/// Marks and names on an axis in the middle of the plot are drawn after the bars under it.
#[test]
fn names_stand_over_the_bars_below_the_axis() {
    let mut c = chart("column", &["a", "b"], &[&[4.0, -3.0]]);
    c.legend = None;
    c.axes.cat.major_tick = Some("cross".into());
    let last_bar = |cmds: &[Command]| {
        let bar = |x: &Command| !shapes(std::slice::from_ref(x), default_color(None, 0)).is_empty();
        cmds.iter().rposition(bar).unwrap()
    };
    let (cmds, _) = drawn(&c);
    assert!(last_bar(&cmds) + 1 < cmds.len());
    // At the lower edge they come first.
    c.plots[0].series[0].values = vec![Some(4.0), Some(3.0)];
    let (cmds, _) = drawn(&c);
    assert_eq!(last_bar(&cmds) + 1, cmds.len());
}

/// An axis of powers starts at 1 or under it, and shows its small powers in full.
#[test]
fn powers_start_at_one_or_less() {
    let ticks = |v: &[f64]| -> Vec<String> {
        let mut c = chart("column", &["a", "b", "c"], &[v]);
        c.axes.log_base = Some(10.0);
        let texts = drawn(&c).1;
        let number = |t: Text| t.0.parse::<f64>().is_ok().then_some(t.0);
        texts.into_iter().filter_map(number).collect()
    };
    assert_eq!(ticks(&[20.0, 45.0, 60.0]), ["1", "10", "100"]);
    assert_eq!(ticks(&[12.0, 300.0, 1000.0]), ["1", "10", "100", "1000"]);
    let small = ["0.0001", "0.001", "0.01", "0.1", "1", "10"];
    assert_eq!(ticks(&[0.0002, 0.03, 4.0]), small);
}

/// Standard errors of a column chart: 34.9 pt high, caps included, around the tops of the columns.
#[test]
fn error_bars_have_the_measured_length() {
    let cats = ["Category 1", "Category 2", "Category 3", "Category 4"];
    let mut c = chart("column", &cats, &[&[4.3, 2.5, 3.5, 4.5]]);
    c.legend = None;
    c.plots[0].series[0].err_bars = Some(bo_model::sheet::ErrorBars {
        kind: "both".into(),
        value_type: "stdErr".into(),
        ..bo_model::sheet::ErrorBars::default()
    });
    let (cmds, _) = drawn(&c);
    let mut bars: Vec<[f64; 3]> = Vec::new();
    for x in &cmds {
        if let Command::Line { x1, y1, x2, y2, .. } = x {
            let (y0, y1) = span([*y1, *y2].map(f64::from).into_iter());
            if (x1 - x2).abs() < 0.1 && y1 - y0 > 20.0 && y1 - y0 < 60.0 {
                bars.push([f64::from(*x1), y0, y1]);
            }
        }
    }
    assert_eq!(bars.len(), 4, "{bars:?}");
    near(&bars[0], &[79.5, 84.9, 119.7], 1.5);
    near(&bars[3], &[432.9, 77.2, 112.1], 1.5);
}

fn span(v: impl Iterator<Item = f64>) -> (f64, f64) {
    v.fold((f64::MAX, f64::MIN), |(a, z), x| (a.min(x), z.max(x)))
}

/// Values above clustered columns.
#[test]
fn labels_stand_above_columns_where_measured() {
    let cats = ["Category 1", "Category 2", "Category 3", "Category 4"];
    let vals: [&[f64]; 3] = [
        &[4.3, 2.5, 3.5, 4.5],
        &[2.4, 4.4, 1.8, 2.8],
        &[2.0, 2.0, 3.0, 5.0],
    ];
    let mut c = chart("column", &cats, &vals);
    c.legend = Some("b".into());
    c.format.data_labels = Some(bo_model::chart_style::DataLabels {
        value: true,
        pos: Some("outEnd".into()),
        ..bo_model::chart_style::DataLabels::default()
    });
    let (_, texts) = drawn(&c);
    for (text, x, y) in [
        ("4.3", 52.2, 86.6),
        ("2.5", 170.0, 148.8),
        ("2.4", 78.3, 152.2),
        ("4.4", 196.1, 83.2),
    ] {
        let (gx, gy) = middle(&texts, text);
        near(&[gx, gy], &[x, y], 1.2);
    }
}

/// Pie of pie and bar of pie: the slice of the group faces the second plot, a radius (half a radius
/// before a bar) lies between them; five exports in an area of 315 × 166 pt.
#[test]
fn the_group_of_a_pie_faces_the_second_plot() {
    let vals: &[f64] = &[10.0, 17.0, 24.0, 31.0, 38.0, 8.0];
    let names = ["A", "B", "C", "D", "E", "F"];
    let area = [11.0, 40.7, 326.0, 206.8];
    let look = Look::new(
        &bo_model::chart_style::ChartFormat::default(),
        &default_color,
    );
    let grey = Rgba(1, 2, 3, 255);
    let drawn = |bar: bool, split: bo_model::sheet::OfPieSplit| {
        let mut out = Vec::new();
        let ser = Ser {
            name: "S".into(),
            cats: names.iter().map(|n| (*n).to_owned()).collect(),
            vals: vals.iter().map(|v| Some(*v)).collect(),
            color: grey,
            pts: (0..6).map(|i| default_color(None, i)).collect(),
            marks: vec![],
            own: HashMap::new(),
            raw: vec![],
            tops: vec![],
            sizes: vec![],
            explosion: 0,
            levels: vec![],
            subtotals: vec![],
            trendlines: vec![],
            err_bars: vec![],
            xs: vec![],
            opts: elements::SerOpts::default(),
            hidden: vec![],
        };
        let text = (&look, 9.0, &Locale::EN_US);
        let mut label = |_: &str, _: [f64; 4], _: Align, _: f64, _: Rgba, _: &mut Vec<Command>| {};
        draw_of_pie(
            Some(&ser),
            bar,
            &split,
            grey,
            area,
            text,
            &mut label,
            &mut out,
        );
        // Ends of the upper connecting line.
        let line = out
            .iter()
            .find_map(|c| match c {
                Command::Path {
                    segs, fill: None, ..
                } => Some(
                    segs.iter()
                        .filter_map(|s| match s {
                            PathSeg::M(x, y) | PathSeg::L(x, y) => {
                                Some([f64::from(*x), f64::from(*y)])
                            }
                            _ => None,
                        })
                        .flatten()
                        .collect::<Vec<f64>>(),
                ),
                _ => None,
            })
            .unwrap();
        (line, shapes(&out, default_color(None, 4)))
    };
    let size = |second_size: u32| bo_model::sheet::OfPieSplit {
        second_size,
        ..bo_model::sheet::OfPieSplit::default()
    };
    near(&drawn(false, size(75)).0, &[110.9, 60.5, 277.0, 71.3], 0.6);
    let (line, bar) = drawn(true, size(75));
    near(&line, &[152.1, 48.7, 241.2, 61.5], 0.6);
    near(&bar[0], &[241.2, 61.5, 303.5, 164.4], 0.6);
    let (line, bar) = drawn(true, size(100));
    near(&line, &[141.8, 48.7, 230.8, 40.7], 0.6);
    near(&bar[0], &[230.8, 40.7, 313.9, 177.9], 0.6);
    let below = bo_model::sheet::OfPieSplit {
        split_type: "val".into(),
        pos: Some(15.0),
        ..size(60)
    };
    near(&drawn(false, below).0, &[153.8, 91.7, 276.4, 79.0], 0.6);
}

/// Error bars and trend lines count for the scale of the value axis with what is drawn of them
/// (bounds and unit of a column or line chart of 480 x 288 pt in the reference spreadsheet).
#[test]
fn error_bars_and_trend_lines_widen_the_axis() {
    use bo_model::sheet::{ErrorBars, Trendline};
    let bars = |kind: &str, value_type: &str, value: f64| {
        Some(ErrorBars {
            kind: kind.into(),
            value_type: value_type.into(),
            value,
            ..ErrorBars::default()
        })
    };
    let line = |kind: &str, order: u32, back: Option<f64>, on: Option<f64>| {
        vec![Trendline {
            kind: kind.into(),
            order,
            backward: back,
            forward: on,
            ..Trendline::default()
        }]
    };
    let (a, b): (&[f64], &[f64]) = (&[4.3, 2.5, 3.5, 4.5], &[1.0, 2.0, 40.0, 45.0]);
    let none = Vec::new();
    let cases = [
        (a, None, none.clone(), (0.0, 5.0)),
        (a, bars("both", "fixedVal", 0.2), none.clone(), (0.0, 5.0)),
        (a, bars("both", "fixedVal", 1.0), none.clone(), (0.0, 6.0)),
        (a, bars("both", "fixedVal", 3.0), none.clone(), (-1.0, 8.0)),
        (a, bars("both", "fixedVal", 6.0), none.clone(), (-6.0, 12.0)),
        (
            a,
            bars("both", "fixedVal", 20.0),
            none.clone(),
            (-20.0, 30.0),
        ),
        (a, bars("plus", "fixedVal", 3.0), none.clone(), (0.0, 8.0)),
        (a, bars("minus", "fixedVal", 6.0), none.clone(), (-4.0, 5.0)),
        (a, bars("both", "stdDev", 2.0), none.clone(), (0.0, 6.0)),
        (a, None, line("linear", 0, None, None), (0.0, 5.0)),
        (a, None, line("poly", 3, Some(0.5), None), (0.0, 8.0)),
        (b, None, none, (0.0, 50.0)),
        (b, None, line("linear", 0, None, None), (-10.0, 60.0)),
        (b, None, line("poly", 2, None, None), (-10.0, 60.0)),
    ];
    for (vals, errors, trend, want) in cases {
        for kind in ["column", "line"] {
            let mut c = chart(kind, &["a", "b", "c", "d"], &[vals]);
            c.legend = None;
            c.plots[0].series[0].err_bars.clone_from(&errors);
            c.plots[0].series[0].trendlines.clone_from(&trend);
            let (_, texts) = drawn(&c);
            let numbers: Vec<f64> = texts.iter().filter_map(|t| t.0.parse().ok()).collect();
            let got = numbers
                .iter()
                .fold((f64::MAX, f64::MIN), |(a, z), v| (a.min(*v), z.max(*v)));
            assert!(
                (got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6,
                "{kind} {errors:?} {trend:?}: {got:?} instead of {want:?}"
            );
        }
    }
}

/// Bars that lie flat under a line: the plot of a chart of 384 x 228 pt without axes, its categories
/// up for the bars and across for the line.
#[test]
fn a_line_over_flat_bars_keeps_its_direction() {
    let mut c = chart("bar", &["a", "b", "c"], &[&[10.0, 20.0, 30.0]]);
    c.title = Some("Title".into());
    c.title_overlay = false;
    let line = chart("line", &["a", "b", "c"], &[&[11.0, 12.0, 13.0]]);
    c.plots.extend(line.plots);
    c.legend = None;
    c.axes.cat.deleted = true;
    c.axes.val.deleted = true;
    let (cmds, _) = drawn(&c);
    // The plot goes to the margins, 11 pt from the edges; the axis runs from 0 to 35.
    let (left, wide) = (11.0, W - 22.0);
    let mut bars = shapes(&cmds, default_color(None, 0));
    bars.retain(|b| b[3] - b[1] > 8.0);
    bars.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let ends: Vec<f64> = bars.iter().map(|b| b[2]).collect();
    near(
        &ends,
        &[30.0, 20.0, 10.0].map(|v| left + wide * v / 35.0),
        0.6,
    );
    let line = cmds.iter().find_map(|x| match x {
        Command::Path {
            segs, fill: None, ..
        } if segs.len() == 3 => Some(segs.clone()),
        _ => None,
    });
    let across: Vec<f64> = line
        .unwrap()
        .iter()
        .filter_map(|s| match s {
            PathSeg::M(x, _) | PathSeg::L(x, _) => Some(f64::from(*x)),
            _ => None,
        })
        .collect();
    near(
        &across,
        &[1.0, 3.0, 5.0].map(|k| left + wide * k / 6.0),
        0.6,
    );
}

/// Labels of a 3-D pie, whose disc makes room for those that may be outside.
#[test]
fn labels_of_a_solid_pie_stand_where_measured() {
    // The chart measured was 22.6 pt wider.
    let shift = -11.3;
    let mut c = chart("pie3D", &QUARTERS, &[&[8.2, 3.2, 1.4, 1.2]]);
    c.legend = Some("b".into());
    for (pos, want) in [
        (
            "outEnd",
            [(432.3, 171.0), (92.3, 174.7), (143.7, 69.9), (217.2, 48.3)],
        ),
        (
            "ctr",
            [(351.1, 121.9), (174.6, 123.7), (198.9, 85.6), (240.5, 74.0)],
        ),
        (
            "inEnd",
            [(429.1, 131.7), (95.7, 135.0), (154.0, 67.6), (227.6, 52.2)],
        ),
        (
            "bestFit",
            [(405.5, 139.0), (118.2, 138.3), (172.2, 79.0), (234.5, 66.3)],
        ),
    ] {
        c.format.data_labels = Some(bo_model::chart_style::DataLabels {
            value: true,
            pos: Some(pos.into()),
            ..bo_model::chart_style::DataLabels::default()
        });
        // The reference puts the largest slice's label lower when it chooses the place itself.
        let by = if pos == "bestFit" { 9.0 } else { 6.0 };
        let (_, texts) = drawn(&c);
        for (text, want) in ["8.2", "3.2", "1.4", "1.2"].iter().zip(want) {
            let got = middle(&texts, text);
            assert!(
                (got.0 - want.0 - shift).abs() < 8.0 && (got.1 - want.1).abs() < by,
                "{pos} {text}: {got:?} instead of {want:?} in {texts:?}"
            );
        }
    }
}

/// A sheet with `rows` from A1 on: numbers where they parse, else text.
fn sheet(rows: &[&[&str]]) -> Workbook {
    let mut wb = Workbook::new();
    for (r, row) in (0u32..).zip(rows) {
        for (c, v) in (0u32..).zip(*row) {
            if v.is_empty() {
                continue;
            }
            let v = v.parse().map_or_else(
                |_| bo_model::sheet::CellValue::Text((*v).to_owned()),
                bo_model::sheet::CellValue::Number,
            );
            wb.sheets[0].set_cell(r, c, bo_model::sheet::Cell::new(v));
        }
    }
    wb
}

/// Text among the X values: the points stand at 1, 2, 3…, as in the reference spreadsheet.
#[test]
fn x_values_with_text_are_counted() {
    let wb = sheet(&[
        &["X", "0"],
        &["1", "10"],
        &["2", "30"],
        &["4", "20"],
        &["7", "45"],
    ]);
    let of = |f: &str| ChartSeries {
        cat_ref: Some(f.to_owned()),
        ..ChartSeries::default()
    };
    let name = wb.sheets[0].name.clone();
    let x = |f: &str, n: usize| x_values(&wb, 0, &of(&format!("{name}!{f}")), n);
    assert_eq!(x("$A$1:$A$5", 5), [1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(x("$A$2:$A$5", 4), [1.0, 2.0, 4.0, 7.0]);
    // The same from the cache of a file.
    let cached = |c: &[&str]| ChartSeries {
        categories: c.iter().map(|c| (*c).to_owned()).collect(),
        ..ChartSeries::default()
    };
    assert_eq!(
        x_values(&wb, 0, &cached(&["X", "2", "9"]), 3),
        [1.0, 2.0, 3.0]
    );
    assert_eq!(x_values(&wb, 0, &cached(&["2.5", "9"]), 2), [2.5, 9.0]);
}

/// A treemap whose file has no cache: the levels are those of the columns, a group named once or
/// in every row.
#[test]
fn levels_come_from_the_cells() {
    let once: &[&[&str]] = &[&["B1", "L1", "22"], &["", "L2", "12"], &["B2", "L3", "18"]];
    let each: &[&[&str]] = &[
        &["B1", "L1", "22"],
        &["B1", "L2", "12"],
        &["B2", "L3", "18"],
    ];
    for rows in [once, each] {
        let wb = sheet(rows);
        let name = &wb.sheets[0].name;
        let mut c = chart("treemap", &[], &[&[]]);
        c.plots[0].series[0].cat_ref = Some(format!("{name}!$A$1:$B$3"));
        c.plots[0].series[0].val_ref = Some(format!("{name}!$C$1:$C$3"));
        let levels = live_levels(&wb, 0, &c.plots[0].series[0], &Locale::EN_US).unwrap();
        assert_eq!(levels, [["L1", "L2", "L3"], ["B1", "B1", "B2"]]);
        c.legend = Some("t".into());
        let mut texts = Vec::new();
        draw_chart_with(
            &wb,
            0,
            &c,
            W,
            H,
            &Locale::EN_US,
            &default_color,
            false,
            &mut |t, _, _, _, _, _| texts.push(t.to_owned()),
            &mut Vec::new(),
        );
        // Groups in the legend.
        for t in ["B1", "B2"] {
            assert!(texts.iter().any(|x| x == t), "no {t} in {texts:?}");
        }
        assert!(texts.iter().all(|x| x != "L1"), "{texts:?}");
    }
}

/// Error bars in both directions; those along X make room on their axis (x 1 – 6 ± 0.5: 0 – 7).
#[test]
fn error_bars_go_both_ways() {
    let mut c = chart(
        "scatter",
        &["1", "2", "3", "4", "5", "6"],
        &[&[2.1, 3.9, 6.8, 7.2, 11.5, 12.1]],
    );
    c.legend = None;
    let bars = |dir: Option<&str>, value: f64| {
        Some(bo_model::sheet::ErrorBars {
            kind: "both".into(),
            value_type: "fixedVal".into(),
            value,
            no_end_cap: true,
            dir: dir.map(str::to_owned),
            ..bo_model::sheet::ErrorBars::default()
        })
    };
    let count = |c: &Chart| {
        let (cmds, _) = drawn(c);
        let of = |across: bool| {
            let is = |x: &&Command| {
                matches!(x, Command::Line { x1, y1, x2, y2, color, .. }
                    if *color == TEXT && (if across { y1 == y2 } else { x1 == x2 }))
            };
            cmds.iter().filter(is).count()
        };
        (of(true), of(false))
    };
    c.plots[0].series[0].err_bars = bars(None, 1.0);
    assert_eq!(count(&c), (0, 6));
    c.plots[0].series[0].err_bars_x = bars(Some("x"), 0.5);
    assert_eq!(count(&c), (6, 6));
    // The 8 is one of the value axis.
    let (_, texts) = drawn(&c);
    let count = |x: &str| texts.iter().filter(|t| t.0 == x).count();
    assert_eq!((count("7"), count("8")), (1, 1));
}

/// Bins of the reference spreadsheet for 24 values (3.5 · 6.769 / ∛24 = 8.213), and the leaves of a
/// treemap in a room almost as wide as high.
#[test]
fn bins_and_leaves_are_those_measured() {
    let vals = [
        1.0, 3.0, 3.0, 4.0, 5.0, 5.0, 6.0, 6.0, 7.0, 7.0, 7.0, 8.0, 8.0, 9.0, 9.0, 10.0, 11.0,
        12.0, 14.0, 15.0, 17.0, 19.0, 22.0, 30.0,
    ];
    let got = bins(&vals, None);
    let ends: Vec<f64> = got.iter().map(|b| b.1).collect();
    near(&ends, &[9.2, 17.4, 25.6, 33.8], 1e-6);
    assert_eq!(got.iter().map(|b| b.2).collect::<Vec<_>>(), [15, 6, 2, 1]);
    // 22, 18 and 12 in 186.96 × 110.28 pt: three columns.
    let cells = squarify(&[22.0, 18.0, 12.0], [359.22, 228.3, 186.96, 110.28]);
    let x: Vec<f64> = cells.iter().map(|c| c[0]).collect();
    near(&x, &[359.22, 438.3, 503.1], 0.2);
    assert!(cells.iter().all(|c| (c[3] - 110.28).abs() < 1e-6));
    // 25, 17 and 14 in 186.96 × 118.92 pt: the last two on each other.
    let cells = squarify(&[25.0, 17.0, 14.0], [359.22, 109.38, 186.96, 118.92]);
    near(&[cells[1][0], cells[2][1]], &[442.74, 174.66], 0.3);
}

/// The keys of legends at 9 pt: squares of 4.94 pt for tapes and stock prices (whose series have only
/// their markers), discs for bubbles, squares outlined in white for slices.
#[test]
fn legend_keys_have_the_measured_shapes() {
    let blue = default_color(None, 0);
    let low = |b: &[f64; 4]| b[1] > 260.0;
    let keys = |c: &Chart| -> Vec<Command> {
        let (cmds, _) = drawn(c);
        cmds.into_iter()
            .filter(|x| shapes(std::slice::from_ref(x), blue).iter().any(low))
            .collect()
    };
    let size = |x: &Command| {
        let b = shapes(std::slice::from_ref(x), blue)[0];
        [b[2] - b[0], b[3] - b[1]]
    };
    let vals: &[f64] = &[4.3, 2.5, 3.5, 4.5];
    let mut c = chart("line", &QUARTERS, &[vals]);
    c.legend = Some("b".into());
    c.plots[0].three_d = true;
    c.axes.view3d = Some(bo_model::sheet::View3D::new_chart(false));
    let k = keys(&c);
    near(&size(&k[0]), &[4.94, 4.94], 0.05);
    let mut c = chart("bubble", &["1", "2", "3", "4"], &[vals]);
    c.legend = Some("b".into());
    let k = keys(&c);
    assert!(matches!(k[0], Command::Path { .. }), "{k:?}");
    near(&size(&k[0]), &[4.94, 4.94], 0.05);
    // The names of three prices are 7.2 pt from their keys' left edges and 7.6 pt from the next.
    let mut c = chart("stock", &QUARTERS, &[vals, vals, vals]);
    c.legend = Some("b".into());
    let (_, texts) = drawn(&c);
    let at = |n: &str| texts.iter().find(|t| t.0 == n).unwrap().1[0];
    let wide = "Series 1".len() as f64 * 4.5;
    near(&[at("Series 2") - at("Series 1")], &[wide + 14.76], 0.1);
}

/// Extended charts without colours of their own: text #595959, lines and frame #D9D9D9, .75 pt.
#[test]
fn extended_charts_are_light_grey() {
    let (text, line) = (Rgba(0x59, 0x59, 0x59, 255), Rgba(0xD9, 0xD9, 0xD9, 255));
    for kind in ["waterfall", "histogram", "boxWhisker", "pareto", "funnel"] {
        let c = chart(kind, &["A", "B", "C"], &[&[5.0, 3.0, 9.0]]);
        let (mut out, mut inks) = (Vec::new(), Vec::new());
        draw_chart_with(
            &Workbook::default(),
            0,
            &c,
            W,
            H,
            &Locale::EN_US,
            &default_color,
            false,
            &mut |_, r, _, _, c, _| {
                if r[0] < 1e6 && r[2] - r[0] < MEASURE {
                    inks.push(c);
                }
            },
            &mut out,
        );
        assert!(
            !inks.is_empty() && inks.iter().all(|c| *c == text),
            "{kind}: {inks:?}"
        );
        let lines: Vec<(Rgba, f32)> = out
            .iter()
            .filter_map(|x| match x {
                Command::Line { color, width, .. } => Some((*color, *width)),
                _ => None,
            })
            .filter(|(c, _)| c.0 == c.1 && c.1 == c.2 || *c == super::AXIS || *c == super::GRID)
            .collect();
        assert!(!lines.is_empty(), "{kind}");
        assert!(
            lines.iter().all(|l| *l == (line, 0.75)),
            "{kind}: {lines:?}"
        );
    }
}

/// A new type brings the labels a new chart of it has; labels of the file stay.
#[test]
fn a_type_change_brings_the_labels_of_the_type() {
    let shown = |c: &Chart| c.format.data_labels.as_ref().map(|d| (d.value, d.category));
    for (kind, want) in [
        ("treemap", (false, true)),
        ("sunburst", (false, true)),
        ("funnel", (true, false)),
        ("waterfall", (true, false)),
    ] {
        let mut c = chart("column", &["A", "B"], &[&[5.0, 3.0]]);
        set_chart_type(&mut c, kind);
        assert_eq!(shown(&c), Some(want), "{kind}");
    }
    let mut c = chart("treemap", &["A", "B"], &[&[5.0, 3.0]]);
    set_chart_type(&mut c, "treemap");
    assert_eq!(shown(&c), None, "the type it has already");
    c.format.data_labels = Some(bo_model::chart_style::DataLabels {
        percent: true,
        ..bo_model::chart_style::DataLabels::default()
    });
    set_chart_type(&mut c, "funnel");
    assert_eq!(shown(&c), Some((false, false)), "its own labels");
}

/// A surface of lines: the sides of the cells and the contours in the colour of the band below them,
/// without the fold inside a cell.
#[test]
fn a_wireframe_has_no_folds() {
    // One cell from the front side at `front` to the rear side at 1.5: lines below and above 1.
    let lines = |front: f64| {
        let values: &[&[f64]] = &[&[front, front], &[1.5, 1.5]];
        let mut c = chart("surfaceWireframe3D", &["A", "B"], values);
        c.legend = None;
        c.axes.val.max = Some(2.0);
        c.axes.val.min = Some(0.0);
        c.axes.val.major_unit = Some(1.0);
        let (cmds, _) = drawn(&c);
        [0, 1].map(|i| {
            cmds.iter()
                .filter(|x| {
                    matches!(x, Command::Path { fill: None, stroke: Some(s), .. }
                        if s.color == default_color(None, i))
                })
                .count()
        })
    };
    // Below: the front, two halves of sides, the contour of each half of the cell; above: the rest.
    assert_eq!(lines(0.5), [5, 3]);
    // A side level with the end of a band belongs to the band above.
    assert_eq!(lines(1.0), [0, 4]);
}

/// A chart of 351.1 × 217.8 pt in a file that leaves out every size and style: the titles are Arial
/// 18 and centred on the plot, which is laid out as in a formatted chart; axes that are hidden leave
/// 11 pt around it.
#[test]
fn a_chart_without_sizes_stands_where_measured() {
    let draw = |c: &Chart| {
        let (mut out, mut texts) = (Vec::new(), Vec::new());
        draw_chart(
            &Workbook::default(),
            0,
            c,
            351.1,
            217.8,
            &Locale::EN_US,
            &mut |t, r, a, size, _, _| {
                if r[2] - r[0] < MEASURE {
                    texts.push((t.to_owned(), r, is_plain_title(c, t, a, size)));
                }
            },
            &mut out,
        );
        (out, texts)
    };
    let mut c = chart(
        "column",
        &["Ha Noi", "Hue", "Da Nang"],
        &[&[10.0, 20.0, 30.0], &[12.5, 25.0, 37.5]],
    );
    c.format = bo_model::chart_style::ChartFormat::default();
    for (s, name) in c.plots[0].series.iter_mut().zip(["2024", "2025"]) {
        s.name = Some(name.into());
    }
    (c.x_title, c.y_title) = (Some("Province".into()), Some("Billion".into()));
    c.legend = Some("r".into());
    let (out, texts) = draw(&c);
    let of = |t: &str| texts.iter().find(|x| x.0 == t).unwrap();
    // The plot from 55.7 to 296.9 across, from 40.8 to 163.0 down.
    let ([l, _, r, _], plain) = (of("Province").1, of("Province").2);
    near(&[l, r], &[55.7, 296.9], 1.6);
    let half = of("Billion").1[2];
    let turned = out.iter().find_map(|c| match c {
        Command::PushTransform { m } => Some(f64::from(m[5])),
        _ => None,
    });
    near(&[turned.unwrap(), half], &[101.9, 61.1], 1.6);
    assert!(plain && of("Chart Title").2 && !of("2024").2);
    // Text with a look of its own gives it to the titles as they are written.
    c.format.text_color = Some(ChartColor::Rgb(0));
    assert!(!draw(&c).1.iter().any(|t| t.2));

    c.format.text_color = None;
    (c.x_title, c.y_title, c.legend) = (None, None, None);
    (c.axes.cat.deleted, c.axes.val.deleted) = (true, true);
    let (out, _) = draw(&c);
    let bars: Vec<[f64; 4]> = shapes(&out, PALETTE[0]);
    let bottom = bars.iter().fold(0.0_f64, |m, b| m.max(b[3]));
    near(&[bottom], &[206.8], 0.3);
}

/// Treemaps for which the mean of the ratios decides, not the worst: left and top of each cell.
#[test]
fn cells_of_a_tree_stand_where_measured() {
    let check = |values: &[f64], room: [f64; 4], want: &[[f64; 2]]| {
        let got = squarify(values, room);
        for (g, w) in got.iter().zip(want) {
            near(&g[..2], w, 1.0);
        }
    };
    check(
        &[41.0, 37.0, 16.0],
        [181.6, 69.9, 197.4, 230.4],
        &[[181.6, 69.9], [285.4, 69.9], [181.6, 261.1]],
    );
    check(
        &[50.0, 30.0, 20.0, 10.0, 8.0, 5.0, 3.0],
        [181.6, 69.9, 239.3, 190.0],
        &[
            [181.6, 69.9],
            [276.5, 69.9],
            [363.1, 69.9],
            [276.5, 194.9],
            [332.0, 194.9],
            [376.4, 194.9],
            [376.4, 235.6],
        ],
    );
}

/// The legend of an extended chart at the right: keys of 7.1 pt, rows 18 pt apart.
#[test]
fn legends_of_extended_charts_stand_as_measured() {
    let mut c = as_inserted(chart("waterfall", &["a", "b", "c"], &[&[10.0, 20.0, -5.0]]));
    c.legend = Some("r".into());
    let (cmds, texts) = drawn(&c);
    let key = |i: usize| shapes(&cmds, default_color(None, i))[0];
    let (up, down) = (key(0), key(1));
    near(&[up[2] - up[0], down[1] - up[1]], &[7.1, 18.0], 0.1);
    let name = texts.iter().find(|t| t.0 == "Increase").unwrap().1;
    near(&[name[0] - up[2]], &[3.96], 0.1);
    // Under the plot, whose lowest line is then 28.8 pt higher, and at the left.
    let mut other = c.clone();
    other.legend = Some("b".into());
    let k = shapes(&drawn(&other).0, default_color(None, 0))[0];
    near(&[H - f64::midpoint(k[1], k[3])], &[17.9], 0.2);
    // The first bar stands on the axis; the keys, lower than that, are left out by their size.
    let axis = |c: &Chart| {
        let bars = shapes(&drawn(c).0, default_color(None, 0));
        let bars = bars.iter().filter(|b| b[3] - b[1] > 8.0);
        bars.map(|b| b[3]).fold(0.0_f64, f64::max)
    };
    let under = axis(&other);
    other.legend = None;
    near(&[axis(&other) - under], &[28.8], 0.2);
    other.legend = Some("l".into());
    let k = shapes(&drawn(&other).0, default_color(None, 0))[0];
    near(&[k[0], k[2]], &[14.5, 21.6], 0.1);
    // A gap of the file's own.
    let width = |c: &Chart| {
        let b = shapes(&drawn(c).0, default_color(None, 1));
        let last = b.last().unwrap();
        last[2] - last[0]
    };
    let usual = width(&c);
    c.format.gap_width = Some(200);
    near(&[width(&c)], &[usual / 2.0], 0.1);
}

/// A data table under columns, with keys: 72 pt for the names, rows of 14.35 pt under a head of 13.9
/// that ends the plot at 180.1; the unit of the axis stands turned beside its labels.
#[test]
fn a_data_table_stands_where_measured() {
    let mut c = chart(
        "column",
        &["Quarter 1", "Quarter 2", "Quarter 3", "Quarter 4"],
        &[
            &[15.5, 5.5, 12.5, 19.5],
            &[3.5, 10.5, 17.5, 7.5],
            &[8.5, 15.5, 5.5, 12.5],
        ],
    );
    let names = ["North", "Southern region", "West"];
    for (s, n) in c.plots[0].series.iter_mut().zip(names) {
        s.name = Some(n.into());
    }
    c.axes.data_table = true;
    let draw = |c: &Chart| {
        let (mut out, mut texts) = (Vec::new(), Vec::new());
        draw_chart_with(
            &Workbook::default(),
            0,
            c,
            418.0,
            242.0,
            &Locale::EN_US,
            &default_color,
            false,
            &mut |t, r, _, _, _, _| {
                if r[0] < 1e6 && r[2] - r[0] < MEASURE {
                    texts.push((t.to_owned(), r));
                }
            },
            &mut out,
        );
        (out, texts)
    };
    let (_, texts) = draw(&c);
    let (x, y) = middle(&texts, "Quarter 1");
    // The width of the names is guessed here: half an em a letter.
    near(&[x], &[128.7], 8.0);
    near(&[y], &[187.4], 0.8);
    let row = |t: &str| texts.iter().find(|x| x.0 == t).unwrap().1;
    near(&[row("North")[0], row("West")[0]], &[27.3, 27.3], 0.2);
    let mid = |t: &str| middle(&texts, t).1;
    near(
        &[mid("North"), mid("Southern region"), mid("West")],
        &[201.3, 215.6, 229.9],
        0.8,
    );
    near(&[middle(&texts, "19.5").0], &[367.2], 1.5);

    c.axes.data_table = false;
    c.axes.val.disp_unit = Some("hundreds".into());
    c.axes.val.disp_unit_label = true;
    let (out, _) = draw(&c);
    let turned = out.iter().find_map(|c| match c {
        Command::PushTransform { m } => Some([f64::from(m[4]), f64::from(m[5])]),
        _ => None,
    });
    near(&turned.unwrap(), &[19.5, 59.9], 1.5);
}

/// Charts of a slide, 640 × 426.67 pt with a legend below: the largest bubble goes by the area with the
/// titles of the axes, not by the plot, and the room for the labels of a pie by its radius, not by
/// their size (both read in the reference app).
#[test]
fn bubbles_and_labelled_pies_of_a_slide_have_the_measured_size() {
    let across = |c: &Chart| {
        let mut out = Vec::new();
        draw_chart_with(
            &Workbook::default(),
            0,
            c,
            640.0,
            426.67,
            &Locale::EN_US,
            &default_color,
            false,
            &mut |_, _, _, _, _, _| {},
            &mut out,
        );
        shapes(&out, default_color(None, 0))
            .into_iter()
            .map(|b| b[3] - b[1])
            .fold(0.0, f64::max)
    };
    let mut c = chart("bubble", &["1", "2", "3"], &[&[120.0, 90.0, 150.0]]);
    c.legend = Some("b".into());
    c.format.font_size = Some(1197);
    c.format.title_size = Some(1862);
    c.plots[0].series[0].sizes = vec![Some(44.0), Some(48.0), Some(52.0)];
    (c.x_title, c.y_title) = (Some("X".into()), Some("Y".into()));
    (c.axes.cat.title_size, c.axes.val.title_size) = (Some(1197), Some(1197));
    for (scale, want) in [(50, 46.8), (100, 82.7), (200, 134.4)] {
        c.plots[0].bubble_scale = Some(scale);
        near(&[across(&c)], &[want], 0.6);
    }
    // One slice, so that the height is the diameter.
    let mut c = chart("pie", &["A"], &[&[1.0]]);
    c.legend = Some("b".into());
    c.format.title_size = Some(1862);
    c.format.font_size = Some(1197);
    near(&[across(&c)], &[346.5], 0.6);
    for (size, want) in [(900, 303.5), (1197, 300.4), (1800, 294.0)] {
        c.format.font_size = Some(size);
        c.format.data_labels = Some(bo_model::chart_style::DataLabels {
            value: true,
            ..bo_model::chart_style::DataLabels::default()
        });
        near(&[across(&c)], &[want], 0.6);
    }
}

/// Bubbles are as large as their cells say when the file remembers none of the sizes: the radii go
/// with the root of 4 to 20.
#[test]
fn bubbles_take_their_sizes_from_the_cells() {
    let mut wb = Workbook::new();
    for (r, v) in (0u32..).zip([4.0, 20.0]) {
        wb.sheets[0].set_cell(r, 2, bo_model::sheet::Cell::new(CellValue::Number(v)));
    }
    let mut c = chart("bubble", &["10", "50"], &[&[3.0, 75.0]]);
    let s = &mut c.plots[0].series[0];
    s.size_ref = Some("Sheet1!$C$1:$C$2".into());
    let mut out = Vec::new();
    let mut label = |_: &str, _: [f64; 4], _: Align, _: f64, _: Rgba, _: &mut Vec<Command>| {};
    let en = &Locale::EN_US;
    draw_chart_with(
        &wb,
        0,
        &c,
        W,
        H,
        en,
        &default_color,
        false,
        &mut label,
        &mut out,
    );
    let mut wide: Vec<f64> = shapes(&out, default_color(None, 0))
        .iter()
        .map(|b| b[2] - b[0])
        .collect();
    wide.sort_by(f64::total_cmp);
    let (small, large) = (wide[wide.len() - 2], wide[wide.len() - 1]);
    near(&[small / large], &[0.447], 0.01);
}

/// The unit of a surface in a chart 240 pt wide of 9 pt with a title and a legend below, values to
/// 53: 20 up to 200 pt of height, 10 from 204; from above 20 also at 620 (sweep by 4 pt).
#[test]
fn units_of_a_surface_are_those_measured() {
    let cats = ["a", "b", "c", "d", "e", "f"];
    let vals: [&[f64]; 2] = [
        &[45.0, 48.6, 38.2, 21.5, 11.3, 15.2],
        &[11.7, 7.2, 20.0, 40.4, 52.9, 48.1],
    ];
    let bands = |above: bool, h: f64| {
        let mut c = chart("surface3D", &cats, &vals);
        c.legend = Some("b".into());
        c.format.font_size = Some(900);
        c.format.title_size = Some(1400);
        c.plots[0].three_d = !above;
        let mut names = 0;
        draw_chart_with(
            &Workbook::default(),
            0,
            &c,
            240.0,
            h,
            &Locale::EN_US,
            &default_color,
            false,
            &mut |t, r, _, _, _, _| {
                if r[0] < 1e6 && r[2] - r[0] < MEASURE && t.contains('-') {
                    names += 1;
                }
            },
            &mut Vec::new(),
        );
        names
    };
    assert_eq!((bands(false, 192.0), bands(false, 212.0)), (3, 6));
    assert_eq!((bands(true, 200.0), bands(true, 620.0)), (3, 3));
}

/// Beside a surface its divisions are listed from the top down, under it from the left; names of
/// series that stand closer than their lines are left out.
#[test]
fn names_of_a_surface_are_listed_as_measured() {
    let cats = ["a", "b", "c", "d", "e", "f"];
    let vals: [&[f64]; 3] = [
        &[10.0, 17.0, 24.0, 31.0, 38.0, 8.0],
        &[15.0, 22.0, 29.0, 36.0, 6.0, 13.0],
        &[20.0, 27.0, 34.0, 4.0, 11.0, 18.0],
    ];
    let mut c = chart("surface3D", &cats, &vals);
    c.format.font_size = Some(1000);
    c.axes.view3d = Some(bo_model::sheet::View3D {
        rot_x: 15,
        rot_y: 20,
        ..Default::default()
    });
    for (side, order) in [("r", true), ("b", false)] {
        c.legend = Some(side.into());
        let (_, texts) = drawn(&c);
        let (low, high) = (middle(&texts, "0-5"), middle(&texts, "35-40"));
        assert!(if order {
            high.1 < low.1
        } else {
            low.0 < high.0
        });
    }
    c.legend = Some("r".into());
    // The names in depth of a chart 401.3 × 217.8 pt stand 14.9 pt apart.
    for (size, shown) in [
        (1000, vec!["Series 1", "Series 3"]),
        (800, vec!["Series 1", "Series 2", "Series 3"]),
    ] {
        c.format.font_size = Some(size);
        let mut names = Vec::new();
        draw_chart_with(
            &Workbook::default(),
            0,
            &c,
            401.3,
            217.8,
            &Locale::EN_US,
            &default_color,
            false,
            &mut |t, r, _, _, _, _| {
                if r[0] < 1e6 && r[2] - r[0] < MEASURE && t.starts_with("Series") {
                    names.push((t.to_owned(), r[1]));
                }
            },
            &mut Vec::new(),
        );
        let texts: Vec<&str> = names.iter().map(|n| n.0.as_str()).collect();
        assert_eq!(texts, shown, "{names:?}");
    }
}

/// An accent named in a workbook without a theme is that of the default theme: a point of `accent4`
/// is drawn in FFC000.
#[test]
fn accents_without_a_theme_are_the_default_ones() {
    let mut c = chart("column", &["a"], &[&[5.0]]);
    c.plots[0].series[0].fill = Some(ChartColor::Scheme("accent4".into()));
    let mut out = Vec::new();
    draw_chart(
        &Workbook::default(),
        0,
        &c,
        W,
        H,
        &Locale::EN_US,
        &mut |_, _, _, _, _, _| {},
        &mut out,
    );
    assert_eq!(shapes(&out, Rgba(255, 192, 0, 255)).len(), 1);
}

/// Chart text is kerned from 12 pt up, never in extended charts (measured in the three apps).
#[test]
fn large_chart_text_is_kerned() {
    let mut c = chart("column", &["a"], &[&[1.0]]);
    assert_eq!(
        [10.0, 12.0, 14.0, 18.0].map(|s| is_kerned(&c, s)),
        [false, true, true, true]
    );
    c.plots[0].kind = ChartKind::Waterfall;
    assert!(!is_kerned(&c, 14.0));
}

/// The line around the parts of a treemap and a sunburst, and around their keys: 1.5 pt white for a
/// new chart, else as the style of the file says (measured with nine and eight styles).
#[test]
fn parts_of_a_tree_are_outlined_as_the_style_says() {
    use bo_model::sheet::ChartColor;
    for kind in ["treemap", "sunburst"] {
        let mut c = as_inserted(chart(kind, &["a", "b"], &[&[10.0, 20.0]]));
        c.plots[0].series[0].levels = vec![vec!["a".into(), "b".into()]];
        c.legend = Some("t".into());
        let lines = |c: &Chart| -> Vec<Option<(Rgba, f32)>> {
            let own = [default_color(None, 0), default_color(None, 1)];
            let (cmds, _) = drawn(c);
            let mut v = Vec::new();
            for cmd in &cmds {
                match cmd {
                    Command::Path {
                        fill: Some(bo_render::Paint::Solid { color }),
                        stroke,
                        ..
                    } if own.contains(color) => {
                        v.push(stroke.as_ref().map(|s| (s.color, s.width)));
                    }
                    Command::FillRect { color, .. } if own.contains(color) => v.push(None),
                    _ => {}
                }
            }
            v
        };
        // Two keys and two parts.
        assert_eq!(lines(&c), [Some((Rgba(255, 255, 255, 255), 1.5)); 4]);
        c.format.part_line = Some((None, 9_525));
        assert_eq!(lines(&c), [None; 4]);
        c.format.part_line = Some((Some(ChartColor::Rgb(0)), 9_525));
        assert_eq!(lines(&c), [Some((Rgba(0, 0, 0, 255), 0.75)); 4]);
        let half = ChartColor::SchemeMod("phClr".into(), vec![("alpha".into(), 50_000)]);
        c.format.part_line = Some((Some(half), 9_525));
        let first = lines(&c)[0].map(|l| l.0);
        let Rgba(r, g, b, _) = default_color(None, 0);
        assert_eq!(first, Some(Rgba(r, g, b, 128)));
    }
}
