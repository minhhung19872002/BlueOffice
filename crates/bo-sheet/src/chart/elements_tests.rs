//! Drawing of the chart element options (CORE-CHART-005): each option group changes what the
//! shared chart renderer draws.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use super::*;
use bo_model::chart_style::DataLabels;
use bo_model::sheet::{AxisOptions, Cell, CellRange, ErrorBars, Marker, Trendline};

/// Provinces × two years: HN 10 / 12, HUE 5 / 4, DN 7 / 9.
fn wb() -> Workbook {
    let mut wb = Workbook::new();
    let rows: [(&str, f64, f64); 3] = [("HN", 10.0, 12.0), ("HUE", 5.0, 4.0), ("DN", 7.0, 9.0)];
    let ws = &mut wb.sheets[0];
    for (c, h) in ["Tỉnh", "2024", "2025"].iter().enumerate() {
        ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
    }
    for (r, (name, a, b)) in rows.iter().enumerate() {
        let r = r as u32 + 1;
        ws.set_cell(r, 0, Cell::new(CellValue::Text((*name).into())));
        ws.set_cell(r, 1, Cell::new(CellValue::Number(*a)));
        ws.set_cell(r, 2, Cell::new(CellValue::Number(*b)));
    }
    wb
}

/// X 1..4 with y = 3x + 1 and y = 2x².
fn xy_wb() -> Workbook {
    let mut wb = Workbook::new();
    let ws = &mut wb.sheets[0];
    for (c, h) in ["x", "a", "b"].iter().enumerate() {
        ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*h).into())));
    }
    for r in 1..=4u32 {
        let x = f64::from(r);
        ws.set_cell(r, 0, Cell::new(CellValue::Number(x)));
        ws.set_cell(r, 1, Cell::new(CellValue::Number(3.0 * x + 1.0)));
        ws.set_cell(r, 2, Cell::new(CellValue::Number(2.0 * x * x)));
    }
    wb
}

/// A chart without a look of its own.
fn plain(wb: &Workbook, kind: &str) -> Chart {
    new_chart(wb, 0, CellRange::parse("A1:C4").unwrap(), kind).unwrap()
}

/// Lines in the colours the renderer works with ([`GRID`], [`AXIS`]), to be told apart, 9 pt text.
fn formatted(mut c: Chart) -> Chart {
    use bo_model::sheet::ChartColor;
    c.format.grid_color = Some(ChartColor::Rgb(0xE1_E4E8));
    c.format.axis_line = Some(ChartColor::Rgb(0x8A_9099));
    c.format.font_size = Some(900);
    c.format.title_size = Some(1_400);
    c.axes.val.line = Some(true);
    c
}

fn chart(wb: &Workbook, kind: &str) -> Chart {
    formatted(plain(wb, kind))
}

/// The scatter chart of [`xy_wb`] (four points per series).
fn xy_chart(wb: &Workbook) -> Chart {
    let mut c = new_chart(wb, 0, CellRange::parse("A1:C5").unwrap(), "scatter").unwrap();
    c = formatted(c);
    c.legend = Some("b".into());
    c
}

type Boxes = Vec<(String, [f64; 4])>;

fn draw(wb: &Workbook, c: &Chart) -> (Vec<Command>, Boxes) {
    let mut labels = Vec::new();
    let mut out = Vec::new();
    draw_chart(
        wb,
        0,
        c,
        400.0,
        250.0,
        &Locale::VI_VN,
        // Texts measured only (`text_width`) have a box wider than the chart.
        &mut |t, r, _, _, _, _| {
            if r[2] <= 1000.0 {
                labels.push((t.to_owned(), r));
            }
        },
        &mut out,
    );
    (out, labels)
}

fn texts(b: &Boxes) -> Vec<&str> {
    b.iter().map(|(t, _)| t.as_str()).collect()
}

fn box_of(b: &Boxes, text: &str) -> [f64; 4] {
    b.iter()
        .find(|(t, _)| t == text)
        .unwrap_or_else(|| panic!("no label {text} in {:?}", texts(b)))
        .1
}

/// The bars of series `i` (the legend key is smaller than a bar).
fn bars(out: &[Command], i: usize) -> Vec<(f32, f32, f32, f32)> {
    let c = PALETTE[i];
    out.iter()
        .filter_map(|cmd| match cmd {
            Command::FillRect { x, y, w, h, color } if *color == c && *w > 9.0 => {
                Some((*x, *y, *w, *h))
            }
            _ => None,
        })
        .collect()
}

// source: §21.2.2 scaling (min, max, logBase), majorUnit, dispUnits and numFmt of c:valAx — the
// labels are arithmetic on the options: 0..20 by 5; powers of ten up to the fixed maximum;
// values divided by 100 in the format 0.00 (vi-VN decimal comma).
#[test]
fn value_axis_scale_units_and_formats() {
    let wb = wb();
    let mut c = chart(&wb, "column");
    c.axes.min = Some(0.0);
    c.axes.max = Some(20.0);
    c.axes.val.major_unit = Some(5.0);
    let (_, l) = draw(&wb, &c);
    let t = texts(&l);
    for want in ["0", "5", "10", "15", "20"] {
        assert!(t.contains(&want), "{want} in {t:?}");
    }
    assert!(!t.contains(&"25"));

    let mut c = chart(&wb, "column");
    c.axes.log_base = Some(10.0);
    c.axes.max = Some(500.0);
    let (_, l) = draw(&wb, &c);
    let t = texts(&l);
    assert!(
        t.contains(&"1") && t.contains(&"10") && t.contains(&"100"),
        "{t:?}"
    );
    assert!(!t.contains(&"1000"), "{t:?}");

    let mut c = chart(&wb, "column");
    c.axes.val = AxisOptions {
        disp_unit: Some("hundreds".into()),
        disp_unit_label: true,
        num_fmt: Some("0.00".into()),
        ..AxisOptions::default()
    };
    let (_, l) = draw(&wb, &c);
    let t = texts(&l);
    assert!(
        t.contains(&"0,02") && t.contains(&"0,10") && t.contains(&"Trăm"),
        "{t:?}"
    );

    // An axis that is not shown, or whose labels are off, has no tick labels.
    for o in [
        AxisOptions {
            deleted: true,
            ..AxisOptions::default()
        },
        AxisOptions {
            label_pos: Some("none".into()),
            ..AxisOptions::default()
        },
    ] {
        let mut c = chart(&wb, "column");
        c.axes.val = o;
        let (_, l) = draw(&wb, &c);
        assert!(!texts(&l).contains(&"15"), "{:?}", texts(&l));
    }
}

// source: c:scaling/c:orientation maxMin — the axis runs the other way and the axis crossing it
// moves to the opposite side; c:minorGridlines / c:minorTickMark add lines between the major ones.
#[test]
fn reversed_axes_minor_gridlines_and_ticks() {
    let wb = wb();
    let c = chart(&wb, "column");
    let (out, l) = draw(&wb, &c);
    assert!(box_of(&l, "HN")[0] < box_of(&l, "DN")[0]);
    assert!(box_of(&l, "0")[1] > box_of(&l, "14")[1]);
    // Columns stand on a common base line.
    let base: Vec<f32> = bars(&out, 0).iter().map(|(_, y, _, h)| y + h).collect();
    assert!(base.iter().all(|b| (b - base[0]).abs() < 0.01), "{base:?}");
    let lines = |out: &[Command]| {
        out.iter()
            .filter(|c| matches!(c, Command::Line { .. }))
            .count()
    };
    let plain = lines(&out);

    let mut r = c.clone();
    r.axes.cat.reverse = true;
    let (_, l) = draw(&wb, &r);
    assert!(box_of(&l, "HN")[0] > box_of(&l, "DN")[0]);
    // The value axis follows the first category to the right side.
    assert!(box_of(&l, "0")[0] > box_of(&l, "HUE")[0]);

    let mut r = c.clone();
    r.axes.val.reverse = true;
    let (out, l) = draw(&wb, &r);
    assert!(box_of(&l, "0")[1] < box_of(&l, "14")[1]);
    // Columns hang from the top; the category labels are above them.
    let top: Vec<f32> = bars(&out, 0).iter().map(|(_, y, _, _)| *y).collect();
    assert!(top.iter().all(|t| (t - top[0]).abs() < 0.01), "{top:?}");
    assert!(box_of(&l, "HN")[3] <= f64::from(top[0]) + 0.01);

    // Scale 0..14 by 2 (the reference's automatic scale for 4..12): four minor lines per step
    // (28), a minor tick on each; the eight major ticks are there anyway, outside.
    let mut g = c.clone();
    g.axes.val.minor_grid = true;
    let (out, _) = draw(&wb, &g);
    assert_eq!(lines(&out), plain + 28);
    g.axes.val.minor_tick = Some("out".into());
    g.axes.val.major_tick = Some("cross".into());
    let (out, _) = draw(&wb, &g);
    assert_eq!(lines(&out), plain + 28 + 28);
    // Category axis: a minor gridline through each of the 3 categories; without its line the four
    // ticks at the edges are gone too.
    let mut g = c.clone();
    g.axes.cat.minor_grid = true;
    g.axes.cat.major_tick = Some("in".into());
    let (out, _) = draw(&wb, &g);
    assert_eq!(lines(&out), plain + 3);
    g.axes.cat.line = Some(false);
    let (out, _) = draw(&wb, &g);
    assert_eq!(lines(&out), plain + 3 - 4 - 1);
}

// source: c:crossesAt of the category axis — columns start at that value: above it they stand
// on the axis, below it they hang from it.
#[test]
fn category_axis_crossing_moves_the_base_line() {
    let wb = wb();
    let mut c = chart(&wb, "column");
    c.axes.cat.crosses_at = Some(6.0);
    let (out, _) = draw(&wb, &c);
    let axis_y = out
        .iter()
        .find_map(|cmd| match cmd {
            Command::Line {
                x1,
                x2,
                y1,
                y2,
                color,
                ..
            } if *color == AXIS && y1 == y2 && x2 - x1 > 100.0 => Some(*y1),
            _ => None,
        })
        .unwrap();
    // 2024: HN 10 and DN 7 above 6, HUE 5 below.
    let b = bars(&out, 0);
    assert_eq!(b.len(), 3);
    assert!((b[0].1 + b[0].3 - axis_y).abs() < 0.01 && (b[2].1 + b[2].3 - axis_y).abs() < 0.01);
    assert!((b[1].1 - axis_y).abs() < 0.01, "{b:?} {axis_y}");
}

// source: c:dLbls of the chart, of a series and c:dLbl of a point (the nearest wins); c:separator
// and c:numFmt; a pie's percentages are value / total: 10, 5, 7 of 22 = 45.5 %, 22.7 %, 31.8 %.
#[test]
fn data_labels_of_series_and_points() {
    let wb = wb();
    let mut c = chart(&wb, "column");
    c.plots[0].series[1].labels = Some(DataLabels {
        value: true,
        ..DataLabels::default()
    });
    c.plots[0].series[0].point_labels = vec![(
        1,
        DataLabels {
            value: true,
            category: true,
            separator: Some(" | ".into()),
            num_fmt: Some("0.0".into()),
            ..DataLabels::default()
        },
    )];
    let (_, l) = draw(&wb, &c);
    let t = texts(&l);
    assert!(
        t.contains(&"12") && t.contains(&"4") && t.contains(&"9"),
        "{t:?}"
    );
    assert!(t.contains(&"HUE | 5,0"), "{t:?}");
    // The other points of the first series (10, 7) have no label; 7 is not a tick label either.
    assert!(!t.contains(&"7"), "{t:?}");

    // Labels of the whole chart, turned off for one series.
    let mut c = chart(&wb, "column");
    c.format.data_labels = Some(DataLabels {
        value: true,
        pos: Some("inEnd".into()),
        ..DataLabels::default()
    });
    c.plots[0].series[0].labels = Some(DataLabels::default());
    let (out, l) = draw(&wb, &c);
    let t = texts(&l);
    assert!(t.contains(&"9") && !t.contains(&"7"), "{t:?}");
    // Inside the end: the label box lies within its column (HN 2025 = 12).
    let b = bars(&out, 1)[0];
    // The data label (the value axis also has a tick label 12, at the left edge).
    let lb = l
        .iter()
        .filter(|(t, r)| t == "12" && r[0] > 40.0)
        .map(|(_, r)| *r)
        .next()
        .expect("data label 12");
    assert!(
        lb[1] >= f64::from(b.1) && lb[3] <= f64::from(b.1 + b.3),
        "{lb:?} {b:?}"
    );

    let mut c = formatted(new_chart(&wb, 0, CellRange::parse("A1:B4").unwrap(), "pie").unwrap());
    c.plots[0].series[0].labels = Some(DataLabels {
        percent: true,
        pos: Some("outEnd".into()),
        num_fmt: Some("0.0%".into()),
        ..DataLabels::default()
    });
    let leaders = |out: &[Command]| {
        out.iter()
            .filter(|c| matches!(c, Command::Line { color, .. } if *color == AXIS))
            .count()
    };
    let (out, l) = draw(&wb, &c);
    let t = texts(&l);
    assert!(
        t.contains(&"45,5%") && t.contains(&"22,7%") && t.contains(&"31,8%"),
        "{t:?}"
    );
    // Leader lines go to labels that were moved from their place only.
    assert_eq!(leaders(&out), 0);
}

// source: c:trendline with c:intercept (the fit goes through it at x = 0), c:forward (the line
// runs past the last point) and c:name (its legend entry). y = 3x + 1 through 1 has slope 3;
// y = 2·e^(0.5x) through 2 has the exponent 0.5.
#[test]
fn trend_lines_with_intercept_forecast_and_name() {
    let t = |kind: &str, intercept: f64| Trendline {
        kind: kind.into(),
        intercept: Some(intercept),
        ..Trendline::default()
    };
    let line: Vec<(f64, f64)> = (1..=4)
        .map(|x| (f64::from(x), 3.0 * f64::from(x) + 1.0))
        .collect();
    let fit = Fit::new(&t("linear", 1.0), &line).unwrap();
    assert!((fit.c[0] - 1.0).abs() < 1e-12 && (fit.c[1] - 3.0).abs() < 1e-9);
    let exp: Vec<(f64, f64)> = (1..=4)
        .map(|x| (f64::from(x), 2.0 * (0.5 * f64::from(x)).exp()))
        .collect();
    let fit = Fit::new(&t("exp", 2.0), &exp).unwrap();
    assert!(
        (fit.c[0] - 2.0).abs() < 1e-12 && (fit.c[1] - 0.5).abs() < 1e-9,
        "{:?}",
        fit.c
    );
    // Forced through another value the line is no longer the data's own.
    let off = Fit::new(&t("linear", 0.0), &line).unwrap();
    assert!((off.c[1] - 3.0).abs() > 0.1 && off.c[0] == 0.0);

    let wb = xy_wb();
    let mut c = xy_chart(&wb);
    c.plots[0].series[0].trendlines = vec![Trendline {
        kind: "linear".into(),
        name: Some("Xu hướng".into()),
        ..Trendline::default()
    }];
    let end = |out: &[Command]| {
        out.iter()
            .find_map(|cmd| match cmd {
                Command::Path {
                    segs,
                    stroke: Some(s),
                    ..
                } if !s.dash.is_empty() => match (segs.first(), segs.last()) {
                    (Some(PathSeg::M(a, _)), Some(PathSeg::L(z, _))) => {
                        // Not the key in the legend.
                        (z - a > 30.0).then_some((*a, *z))
                    }
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    };
    // The marker of the last point (x = 4) of the first series.
    let last = |out: &[Command]| {
        out.iter()
            .filter_map(|cmd| match cmd {
                // A circle: midway between its left and right ends.
                Command::Path {
                    segs,
                    fill: Some(Paint::Solid { color }),
                    ..
                } if *color == PALETTE[0] => {
                    let xs = segs.iter().filter_map(|s| match s {
                        PathSeg::M(x, _) | PathSeg::L(x, _) | PathSeg::C(_, _, _, _, x, _) => {
                            Some(*x)
                        }
                        _ => None,
                    });
                    let (a, z) = xs.fold((f32::MAX, f32::MIN), |(a, z), x| (a.min(x), z.max(x)));
                    Some(f32::midpoint(a, z))
                }
                _ => None,
            })
            .fold(0.0_f32, f32::max)
    };
    let (out, l) = draw(&wb, &c);
    assert!(texts(&l).contains(&"Xu hướng"));
    assert!(!texts(&l).contains(&"6"));
    let (_, z0) = end(&out);
    assert!((z0 - last(&out)).abs() < 0.5, "{z0} {}", last(&out));
    // X runs 1..4; forward 2 extends the axis to 6 and the line to x = 6: two of the five units
    // of the axis past the last point.
    c.plots[0].series[0].trendlines[0].forward = Some(2.0);
    let (out, l) = draw(&wb, &c);
    assert!(texts(&l).contains(&"6"), "{:?}", texts(&l));
    let (a1, z1) = end(&out);
    let past = f64::from(z1 - last(&out)) / f64::from(z1 - a1);
    assert!((past - 2.0 / 5.0).abs() < 0.01, "{past}");
}

// source: c:errBars — custom amounts (c:plus / c:minus, one for all points or one each),
// c:noEndCap, c:errDir x on an XY series.
#[test]
fn error_bars_custom_amounts_caps_and_direction() {
    let e = ErrorBars {
        kind: "both".into(),
        value_type: "cust".into(),
        plus: vec![Some(1.0), Some(2.0), Some(3.0)],
        minus: vec![Some(0.5)],
        ..ErrorBars::default()
    };
    assert_eq!(err_amounts(&e, 1, 10.0, &[]), (2.0, 0.5));
    assert_eq!(err_amounts(&e, 5, 10.0, &[]), (0.0, 0.5));
    let fixed = ErrorBars {
        kind: "both".into(),
        value_type: "fixedVal".into(),
        value: 1.0,
        ..ErrorBars::default()
    };
    assert_eq!(err_amounts(&fixed, 0, 10.0, &[10.0]), (1.0, 1.0));

    let wb = wb();
    let ink = |out: &[Command]| -> (usize, usize) {
        let mut n = (0, 0);
        for c in out {
            if let Command::Line {
                x1,
                x2,
                y1,
                y2,
                color,
                ..
            } = c
            {
                if *color == TEXT && x1 == x2 {
                    n.0 += 1;
                } else if *color == TEXT && y1 == y2 {
                    n.1 += 1;
                }
            }
        }
        n
    };
    let mut c = chart(&wb, "line");
    c.plots[0].series[0].err_bars = Some(fixed.clone());
    // Three bars, each with two caps.
    assert_eq!(ink(&draw(&wb, &c).0), (3, 6));
    c.plots[0].series[0].err_bars.as_mut().unwrap().no_end_cap = true;
    assert_eq!(ink(&draw(&wb, &c).0), (3, 0));
    // Along X: four horizontal bars with vertical caps.
    let wb = xy_wb();
    let mut c = xy_chart(&wb);
    c.plots[0].series[0].err_bars = Some(ErrorBars {
        dir: Some("x".into()),
        value: 0.25,
        ..fixed
    });
    assert_eq!(ink(&draw(&wb, &c).0), (8, 4));
}

// source: c:smooth (a curve), c:marker symbol / size, a:ln@w of one series; c:overlap of a bar
// group: 100 puts the columns of a category on one another, −100 a column's width apart.
#[test]
fn series_lines_markers_and_bar_overlap() {
    let wb = wb();
    let mut c = chart(&wb, "line");
    c.plots[0].series[0].smooth = true;
    c.plots[0].series[0].line_w = Some(38_100);
    c.plots[0].series[1].marker = Some(Marker {
        symbol: "square".into(),
        size: Some(8),
        outline: None,
    });
    let (out, _) = draw(&wb, &c);
    let curve = out.iter().any(|cmd| {
        matches!(cmd, Command::Path { segs, stroke: Some(s), fill: None }
            if s.color == PALETTE[0] && (s.width - 3.0).abs() < 1e-6
                && segs.iter().any(|g| matches!(g, PathSeg::C(..))))
    });
    assert!(curve);
    let squares = out
        .iter()
        .filter(|cmd| {
            matches!(cmd, Command::Path { segs, fill: Some(Paint::Solid { color }), .. }
                if *color == PALETTE[1] && segs.len() == 5)
        })
        .count();
    // The three points and the key in the legend.
    assert_eq!(squares, 4);

    let mut c = chart(&wb, "column");
    let (out, _) = draw(&wb, &c);
    let (a, b) = (bars(&out, 0), bars(&out, 1));
    assert!((b[0].0 - (a[0].0 + a[0].2)).abs() < 0.01);
    c.plots[0].overlap = Some(100);
    let (out, _) = draw(&wb, &c);
    let (a, b) = (bars(&out, 0), bars(&out, 1));
    // §21.2.2.75 gapWidth is a percentage of one bar: two fully overlapping bars with the
    // 150 % gap are (2 + 1.5) / (1 + 1.5) = 1.4 times as wide as side-by-side ones.
    let single = bars(&draw(&wb, &chart(&wb, "column")).0, 0)[0].2;
    assert!((b[0].0 - a[0].0).abs() < 0.01 && (b[0].2 / single - 1.4).abs() < 0.01);
    c.plots[0].overlap = Some(-100);
    let (out, _) = draw(&wb, &c);
    let (a, b) = (bars(&out, 0), bars(&out, 1));
    assert!((b[0].0 - (a[0].0 + 2.0 * a[0].2)).abs() < 0.01);
}

// source: c:overlay of the legend (it takes no room from the plot), c:legendPos l, c:overlay of
// the title, c:dTable/c:showKeys.
#[test]
fn overlays_legend_side_and_table_keys() {
    let wb = wb();
    let mut c = chart(&wb, "column");
    c.legend = Some("r".into());
    c.title = Some("Tiêu đề".into());
    let right = |out: &[Command]| {
        bars(out, 1)
            .iter()
            .map(|b| b.0 + b.2)
            .fold(0.0_f32, f32::max)
    };
    let top = |out: &[Command]| bars(out, 1).iter().map(|b| b.1).fold(f32::MAX, f32::min);
    let (plain, l) = draw(&wb, &c);
    assert!(box_of(&l, "2024")[0] > 250.0);
    c.legend_overlay = true;
    let (over, _) = draw(&wb, &c);
    assert!(right(&over) > right(&plain) + 25.0);
    // The overlaid legend is painted last (over the columns).
    assert!(matches!(over.last(), Some(Command::FillRect { color, .. }) if *color == PALETTE[1]));
    c.legend_overlay = false;
    c.title_overlay = true;
    assert!(top(&draw(&wb, &c).0) < top(&plain) - 10.0);
    c.legend = Some("l".into());
    let (_, l) = draw(&wb, &c);
    assert!(box_of(&l, "2024")[0] < 60.0);

    let mut c = chart(&wb, "column");
    c.legend = None;
    c.axes.data_table = true;
    let keys = |out: &[Command]| {
        out.iter()
            .filter(|c| matches!(c, Command::FillRect { w, color, .. } if *w <= 12.0 && (*color == PALETTE[0] || *color == PALETTE[1])))
            .count()
    };
    assert_eq!(keys(&draw(&wb, &c).0), 2);
    c.axes.table_no_keys = true;
    assert_eq!(keys(&draw(&wb, &c).0), 0);
}

/// Black-box (office-22 exported by the reference word processor): a chart part without
/// formatting of its own is drawn with black 0.5 pt gridlines and axis lines, a 0.5 pt grey
/// border, value labels from 6.5 pt with 0.85 em to the plot, and a compact legend.
#[test]
fn classic_charts_use_the_automatic_formatting() {
    let wb = wb();
    let mut c = chart(&wb, "column");
    c.legend = Some("b".into());
    let lines = |out: &[Command], rgb: (u8, u8, u8)| {
        out.iter()
            .filter(|cmd| {
                matches!(cmd, Command::Line { color, width, .. }
                    if (color.0, color.1, color.2) == rgb && (*width - 0.5).abs() < 1e-3)
            })
            .count()
    };
    let (modern, _) = draw(&wb, &c);
    assert_eq!(lines(&modern, (0, 0, 0)), 0);
    let mut c = plain(&wb, "column");
    c.legend = Some("b".into());
    let (out, boxes) = draw(&wb, &c);
    // Gridlines 0..12 by 2 plus the two axis lines.
    assert!(lines(&out, (0, 0, 0)) >= 8, "{}", lines(&out, (0, 0, 0)));
    assert_eq!(lines(&out, (0x89, 0x89, 0x89)), 4, "chart border");
    // Value labels: right-aligned 0.85 em (10 pt text) before the plot, which starts after
    // the widest label.
    // The last "10" (the first ones measure the labels).
    let ten = boxes.iter().rev().find(|(t, _)| t == "10").unwrap().1;
    let axis = out
        .iter()
        .find_map(|cmd| match cmd {
            Command::Line {
                x1,
                x2,
                y1,
                y2,
                color,
                ..
            } if (color.0, color.1, color.2) == (0, 0, 0) && x1 == x2 && y1 != y2 => {
                Some(f64::from(*x1))
            }
            _ => None,
        })
        .unwrap();
    assert!((axis - ten[2] - 8.5).abs() < 0.01, "{axis} {ten:?}");
    assert!((ten[0] - 6.5).abs() < 0.01);
}

// source: exports of the reference presentation app (12 pt labels): marks outside the axis 3.81 pt
// long, 2.88 pt for minor ones, on both sides for `cross`, none without the axis line.
#[test]
fn tick_marks_have_the_measured_length() {
    let wb = wb();
    let mut c = chart(&wb, "column");
    c.format.font_size = Some(1200);
    let marks = |c: &Chart| -> Vec<f64> {
        draw(&wb, c)
            .0
            .iter()
            .filter_map(|cmd| match cmd {
                Command::Line { x1, x2, y1, y2, .. } if y1 == y2 && (x2 - x1).abs() < 15.0 => {
                    Some(f64::from((x2 - x1).abs()))
                }
                _ => None,
            })
            .collect()
    };
    let all = |v: &[f64], len: f64| !v.is_empty() && v.iter().all(|l| (l - len).abs() < 0.02);
    assert!(all(&marks(&c), 3.81), "{:?}", marks(&c));
    c.axes.val.major_tick = Some("cross".into());
    assert!(all(&marks(&c), 7.62));
    c.axes.val.major_tick = Some("none".into());
    c.axes.val.minor_tick = Some("in".into());
    assert!(all(&marks(&c), 2.88));
    c.axes.val.line = Some(false);
    assert_eq!(marks(&c), Vec::<f64>::new());
}

// source: the reference's scales of narrow bands (100..105 → 97..106 by 1): the axis does not show
// zero and the columns stand on it.
#[test]
fn columns_of_a_narrow_band_stand_on_the_axis() {
    let mut wb = wb();
    for (r, (a, b)) in [(100.0, 103.0), (105.0, 101.0), (102.0, 104.0)]
        .iter()
        .enumerate()
    {
        let r = r as u32 + 1;
        wb.sheets[0].set_cell(r, 1, Cell::new(CellValue::Number(*a)));
        wb.sheets[0].set_cell(r, 2, Cell::new(CellValue::Number(*b)));
    }
    let c = chart(&wb, "column");
    let (out, l) = draw(&wb, &c);
    let t = texts(&l);
    assert!(
        t.contains(&"97") && t.contains(&"106") && !t.contains(&"0"),
        "{t:?}"
    );
    let b = bars(&out, 0);
    let feet: Vec<f32> = b.iter().map(|(_, y, _, h)| y + h).collect();
    assert!(feet.iter().all(|f| (f - feet[0]).abs() < 0.01), "{feet:?}");
    // 100 is 3 of the 9 units high, 105 is 8.
    assert!((b[0].3 / b[1].3 - 3.0 / 8.0).abs() < 0.01, "{b:?}");
}

// source: legends of the reference: clustered bars from the last series to the first, stacked bars
// in order; stacked columns reversed at a side only. Line series have a 19.2 pt line as key.
#[test]
fn legends_list_the_series_as_the_reference_does() {
    let wb = wb();
    let order = |kind: &str, pos: &str| -> Vec<String> {
        let mut c = chart(&wb, kind);
        c.legend = Some(pos.into());
        draw(&wb, &c)
            .1
            .into_iter()
            .map(|(t, _)| t)
            .filter(|t| t == "2024" || t == "2025")
            .collect()
    };
    for (kind, pos, reversed) in [
        ("bar", "b", true),
        ("bar", "r", true),
        ("stackedBar", "b", false),
        ("stackedBar", "r", false),
        ("stackedColumn", "b", false),
        ("stackedColumn", "r", true),
        ("column", "r", false),
    ] {
        let want = if reversed {
            ["2025", "2024"]
        } else {
            ["2024", "2025"]
        };
        assert_eq!(order(kind, pos), want, "{kind} {pos}");
    }
    let mut c = chart(&wb, "line");
    c.legend = Some("b".into());
    let keys = draw(&wb, &c)
        .0
        .iter()
        .filter(|cmd| matches!(cmd, Command::Line { x1, x2, .. } if (x2 - x1 - 19.2).abs() < 0.01))
        .count();
    assert_eq!(keys, 2);
}

// source: exports of one chart from the three reference applications with none, one or another of
// its parts formatted: every part without a look of its own is automatic, whatever the others are.
#[test]
fn parts_without_a_look_are_automatic_each_on_its_own() {
    use bo_model::sheet::ChartColor;
    const RED: Rgba = Rgba(255, 0, 0, 255);
    const BLACK: Rgba = Rgba(0, 0, 0, 255);
    const GREY: Rgba = Rgba(0x89, 0x89, 0x89, 255);
    let wb = wb();
    let base = plain(&wb, "column");
    // Colour and width of: the frame, a gridline, the category axis; the text colour.
    let parts = |c: &Chart, framed: bool| {
        let mut ink = Vec::new();
        let mut out = Vec::new();
        draw_chart_with(
            &wb,
            0,
            c,
            400.0,
            250.0,
            &Locale::VI_VN,
            &|c, i| default_color(c, i),
            framed,
            &mut |_, r, _, _, color, _| {
                if r[2] <= 1000.0 {
                    ink.push(color);
                }
            },
            &mut out,
        );
        let across: Vec<(f32, f32, Rgba, f32)> = out
            .iter()
            .filter_map(|cmd| match cmd {
                Command::Line {
                    x1,
                    x2,
                    y1,
                    y2,
                    color,
                    width,
                    ..
                } if y1 == y2 && x2 - x1 > 200.0 => Some((*x1, *y1, *color, *width)),
                _ => None,
            })
            .collect();
        let frame = across.iter().find(|l| l.0 == 0.0).map(|l| (l.2, l.3));
        let inside: Vec<_> = across.iter().filter(|l| l.0 > 0.0).collect();
        let grid = inside.first().map(|l| (l.2, l.3));
        let axis = inside.last().map(|l| (l.2, l.3));
        assert!(ink.windows(2).all(|p| p[0] == p[1]));
        (frame, grid, axis, ink[0])
    };
    let bare = (
        Some((GREY, 0.5)),
        Some((BLACK, 0.5)),
        Some((BLACK, 0.5)),
        BLACK,
    );
    assert_eq!(parts(&base, true), bare);
    let red = || Some(ChartColor::Rgb(0xFF_0000));
    let mut c = base.clone();
    c.format.axis_line = red();
    assert_eq!(parts(&c, true), (bare.0, bare.1, Some((RED, 0.75)), BLACK));
    let mut c = base.clone();
    c.format.grid_color = red();
    let (frame, grid, axis, _) = parts(&c, true);
    assert_eq!(
        (frame, grid.map(|g| g.0), axis),
        (bare.0, Some(RED), bare.2)
    );
    let mut c = base.clone();
    c.format.chart_fill = red();
    assert_eq!(parts(&c, true), bare);
    let mut c = base.clone();
    c.format.chart_no_line = true;
    assert_eq!(parts(&c, true), (None, bare.1, bare.2, BLACK));
    // On a slide: no frame.
    assert_eq!(parts(&base, false), (None, bare.1, bare.2, BLACK));
}
