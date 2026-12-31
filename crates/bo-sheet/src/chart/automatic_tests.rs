//! What a chart draws where the file says nothing, on exports of the reference presentation and
//! spreadsheet apps: widths by the theme's first line, markers, scatter lines, slices, areas, axis
//! titles, 3-D walls.
#![allow(clippy::unwrap_used)]

use super::*;
use bo_model::sheet::ThemeColors;

fn series(k: usize) -> ChartSeries {
    ChartSeries {
        name: Some(format!("s{}", k + 1)),
        categories: ["1", "2", "3"].map(String::from).to_vec(),
        values: [3.0, 7.0, 5.0].iter().map(|v| Some(v + k as f64)).collect(),
        marker: Some(Marker {
            symbol: "auto".into(),
            ..Marker::default()
        }),
        ..ChartSeries::default()
    }
}

fn chart(kind: &str, n: usize) -> Chart {
    let mut p = plot_for(kind);
    p.series = (0..n).map(series).collect();
    let mut c = Chart {
        plots: vec![p],
        ..Chart::default()
    };
    view_for_type(&mut c);
    c
}

/// A text drawn: what, where and its size.
type Text = (String, [f64; 4], f64);

/// The chart on a slide of 600 × 300 pt whose theme starts with a line of `w` EMU.
fn drawn(c: &Chart, w: Option<u32>) -> (Vec<Command>, Vec<Text>) {
    let wb = Workbook {
        theme: Some(ThemeColors {
            colors: Vec::new(),
            line_w: w,
        }),
        ..Workbook::default()
    };
    let (mut out, mut texts) = (Vec::new(), Vec::new());
    draw_chart_with(
        &wb,
        0,
        c,
        600.0,
        300.0,
        &Locale::EN_US,
        &default_color,
        false,
        &mut |t, r, _, size, _, _| {
            // Not the texts that are only measured.
            if r[2] - r[0] < MEASURE {
                texts.push((t.to_owned(), r, size));
            }
        },
        &mut out,
    );
    (out, texts)
}

/// Bounds of the paths filled with `c`: left, top, right, bottom.
fn filled(cmds: &[Command], c: Rgba) -> Vec<[f32; 4]> {
    cmds.iter()
        .filter_map(|x| match x {
            Command::Path {
                segs,
                fill: Some(Paint::Solid { color }),
                ..
            } if *color == c => Some(segs),
            _ => None,
        })
        .map(|segs| {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for s in segs {
                if let PathSeg::M(x, y) | PathSeg::L(x, y) | PathSeg::C(_, _, _, _, x, y) = s {
                    b = [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)];
                }
            }
            b
        })
        .collect()
}

/// Widths of the strokes in `c`.
fn widths(cmds: &[Command], c: Rgba) -> Vec<f32> {
    cmds.iter()
        .filter_map(|x| match x {
            Command::Line { color, width, .. } if *color == c => Some(*width),
            Command::Path {
                stroke: Some(s), ..
            } if s.color == c => Some(s.width),
            _ => None,
        })
        .collect()
}

#[test]
fn lines_are_as_wide_as_the_first_line_of_the_theme() {
    let black = Rgba(0, 0, 0, 255);
    for (emu, thin) in [
        (Some(3_175), 0.25),
        (Some(9_525), 0.75),
        (Some(19_050), 1.5),
        (None, 0.5),
    ] {
        let mut c = chart("line", 1);
        c.plots[0].series[0].marker = None;
        let (cmds, _) = drawn(&c, emu);
        let grid = widths(&cmds, black);
        assert!(
            grid.len() > 5 && grid.iter().all(|w| *w == thin),
            "{grid:?}"
        );
        assert_eq!(widths(&cmds, default_color(None, 0)), [3.0 * thin]);
        // Minor gridlines are lighter, not thinner.
        c.axes.val.minor_grid = true;
        let minor = widths(&drawn(&c, emu).0, Rgba(0xBC, 0xBC, 0xBC, 255));
        assert!(minor.len() > 5 && minor.iter().all(|w| *w == thin));
        let (cmds, _) = drawn(&chart("radar", 1), emu);
        assert_eq!(widths(&cmds, default_color(None, 0)), [3.0 * thin]);
        let rings = widths(&cmds, black);
        assert!(rings.len() > 5 && rings.iter().all(|w| *w == thin));
    }
}

#[test]
fn bolder_styles_have_wider_lines() {
    for (style, times) in [
        (1, 3.0),
        (8, 3.0),
        (9, 5.0),
        (18, 5.0),
        (26, 7.0),
        (34, 5.0),
    ] {
        let mut c = chart("line", 1);
        c.plots[0].series[0].marker = None;
        c.format.style = Some(style);
        let (cmds, _) = drawn(&c, Some(9_525));
        assert_eq!(widths(&cmds, default_color(None, 0)), [times * 0.75]);
    }
}

#[test]
fn automatic_markers_follow_the_place_of_the_series() {
    let name = |i| {
        let m = series(0).marker.unwrap();
        shown_marker(m, i).symbol
    };
    let nine: Vec<String> = (0..10).map(name).collect();
    let want = "diamond square triangle x star circle plus dot dash diamond";
    assert_eq!(nine.join(" "), want);
    // 2 × the line + 2.5, rounded (9 pt at 3 pt lines); one with a size keeps it.
    for (emu, own, size) in [
        (3_175, None, 4.0),
        (9_525, None, 7.0),
        (12_700, None, 9.0),
        (19_050, None, 12.0),
        (9_525, Some(12), 12.0),
    ] {
        let mut c = chart("line", 2);
        c.plots[0].series[1].marker.as_mut().unwrap().size = own;
        let (cmds, _) = drawn(&c, Some(emu));
        let squares = filled(&cmds, default_color(None, 1));
        assert_eq!(squares.len(), 3);
        for b in squares {
            assert!((b[2] - b[0] - size).abs() < 0.01 && (b[3] - b[1] - size).abs() < 0.01);
        }
    }
}

#[test]
fn a_scatter_chart_has_its_line_unless_it_says_none() {
    let mut c = chart("scatter", 1);
    let color = default_color(None, 0);
    let (cmds, _) = drawn(&c, Some(9_525));
    assert!(widths(&cmds, color).contains(&2.25));
    c.plots[0].series[0].no_line = true;
    let (cmds, _) = drawn(&c, Some(9_525));
    assert!(!widths(&cmds, color).contains(&2.25));
    assert_eq!(filled(&cmds, color).len(), 3);
}

#[test]
fn slices_have_no_outline_and_areas_cover_what_is_behind() {
    let (cmds, _) = drawn(&chart("pie", 1), None);
    assert_eq!(widths(&cmds, Rgba(255, 255, 255, 255)).len(), 0);
    let (cmds, _) = drawn(&chart("area", 1), None);
    assert_eq!(filled(&cmds, default_color(None, 0)).len(), 1);
}

#[test]
fn an_axis_title_without_a_size_is_18_points() {
    let mut c = chart("bar", 1);
    c.format.font_size = Some(800);
    c.x_title = Some("Under".into());
    c.y_title = Some("Beside".into());
    // The title under horizontal bars is that of the value axis.
    c.axes.val.title_size = Some(1_400);
    let (_, texts) = drawn(&c, None);
    let size = |t: &str| texts.iter().find(|x| x.0 == t).unwrap().2;
    assert!((size("Under") - 14.0).abs() < 1e-9 && (size("Beside") - 18.0).abs() < 1e-9);
    // One that is added takes the size of the text.
    c.axes.cat.title_size = None;
    size_axis_titles(&mut c, (true, false));
    assert_eq!(c.axes.cat.title_size, Some(800));
    size_axis_titles(&mut c, (true, true));
    assert_eq!(c.axes.val.title_size, Some(1_400));
    // Those of new charts are larger than their labels.
    for (text, want) in [(None, 1_000), (Some(900), 1_000), (Some(1_197), 1_330)] {
        c.format.font_size = text;
        assert_eq!(new_axis_title_size(&c), want);
    }
}

#[test]
fn a_value_axis_can_have_a_colour_of_its_own() {
    let mut c = chart("column", 1);
    c.format.axis_line = Some(ChartColor::Rgb(0x11_2233));
    c.axes.val.line = Some(true);
    c.axes.val.color = Some(ChartColor::Rgb(0xAA_0000));
    let (cmds, _) = drawn(&c, Some(9_525));
    assert_ne!(widths(&cmds, Rgba(0xAA, 0, 0, 255)).len(), 0);
    assert_ne!(widths(&cmds, Rgba(0x11, 0x22, 0x33, 255)).len(), 0);
}

#[test]
fn walls_are_open_and_3d_lines_and_areas_end_at_the_data() {
    for kind in ["clusteredColumn3D", "bar3D", "line3D", "area3D"] {
        let (cmds, texts) = drawn(&chart(kind, 2), Some(9_525));
        for wall in [Rgba(0xF4, 0xF5, 0xF7, 255), Rgba(0xE9, 0xEB, 0xEE, 255)] {
            assert!(filled(&cmds, wall).is_empty(), "{kind}");
        }
        // Values up to 8: 0..8 by 1.
        let has = |t: &str| texts.iter().any(|x| x.0 == t);
        assert!(has("7") && has("8") && !has("9") && !has("10"), "{kind}");
    }
}

/// Varied colours (§21.2.2.227) as the reference draws them: a colour for each point of an only
/// series, its pieces of line and markers too, and the points in the legend.
#[test]
fn an_only_series_with_varied_colours_shows_its_points() {
    let cats = ["P1", "P2", "P3"].map(String::from);
    let varied = |kind: &str, n: usize| {
        let mut c = chart(kind, n);
        c.legend = Some("r".into());
        c.plots[0].vary_colors = true;
        for s in &mut c.plots[0].series {
            s.categories = cats.to_vec();
        }
        c
    };
    let colour = |i: usize| default_color(None, i);
    let listed = |t: &[Text]| {
        cats.iter()
            .all(|c| t.iter().filter(|x| x.0 == *c).count() >= 2)
    };
    let bars = |cmds: &[Command], c: Rgba| {
        let of = |x: &&Command| matches!(x, Command::FillRect { color, .. } if *color == c);
        cmds.iter().filter(of).count()
    };
    let (cmds, texts) = drawn(&varied("column", 1), None);
    // A bar and its key.
    for i in 0..cats.len() {
        assert_eq!(bars(&cmds, colour(i)), 2, "{i}");
    }
    assert!(listed(&texts));
    let (cmds, texts) = drawn(&varied("line", 1), None);
    // The first point has no piece of line: its key and its markers only.
    for i in 1..cats.len() {
        assert_ne!(widths(&cmds, colour(i)).len(), 0, "{i}");
    }
    assert!(listed(&texts));
    // The points of a stacked column keep their order in the legend.
    let mut stacked = varied("column", 1);
    stacked.plots[0].grouping = Some("stacked".into());
    let (_, texts) = drawn(&stacked, None);
    // The rightmost of each is the legend's.
    let at = |t: &str| {
        let of = texts.iter().filter(|x| x.0 == t).map(|x| x.1);
        of.max_by(|a, b| a[0].total_cmp(&b[0])).unwrap()[1]
    };
    assert!(at("P1") < at("P2") && at("P2") < at("P3"));
    // The series' own fill goes before; more than one series does not vary.
    let mut own = varied("column", 1);
    own.plots[0].series[0].fill = Some(ChartColor::Rgb(0x70_30A0));
    let (cmds, texts) = drawn(&own, None);
    assert!(bars(&cmds, Rgba(0x70, 0x30, 0xA0, 255)) >= cats.len());
    assert!(listed(&texts));
    let (_, texts) = drawn(&varied("column", 2), None);
    assert!(!listed(&texts));
}

/// Colours in the vector exports of the three reference apps: `#898989` where the part names a
/// `c14:style`, black where it does not.
#[test]
fn automatic_rules_are_grey_with_a_current_style() {
    let grey = Rgba(0x89, 0x89, 0x89, 255);
    let black = Rgba(0, 0, 0, 255);
    let mut c = chart("column", 1);
    let (cmds, _) = drawn(&c, Some(6_350));
    assert_eq!(widths(&cmds, grey).len(), 0);
    let n = widths(&cmds, black).len();
    assert!(n > 2);
    c.format.tinted = true;
    let (cmds, _) = drawn(&c, Some(6_350));
    assert_eq!(widths(&cmds, black).len(), 0);
    assert_eq!(widths(&cmds, grey), vec![0.5; n]);
}

#[test]
fn a_bold_title_is_not_its_words_elsewhere() {
    let mut c = chart("column", 1);
    c.title = Some("s1".into());
    c.x_title = Some("Month".into());
    c.format.title_bold = true;
    c.format.title_size = Some(1_800);
    c.axes.cat.title_bold = true;
    c.axes.cat.title_size = Some(1_000);
    let bold = |t: &str, size: f64| is_bold_title(&c, t, Align::Center, size);
    assert!(bold("s1", 18.0) && bold("Month", 10.0));
    assert!(!bold("s1", 10.0) && !bold("Other", 18.0));
    assert!(!is_bold_title(&c, "s1", Align::Left, 18.0));
}

/// Read from the spreadsheet app with `c:overlay` on, off and left out: a legend of series lies over
/// the plot, one of the points of bars does not; both, and a title over the plot, can be seen.
#[test]
fn only_a_legend_of_series_lies_over_the_plot() {
    // The right end of the gridlines, the texts, and how many of them come after the plot.
    let sheet = |c: &Chart| {
        let (mut out, mut texts) = (Vec::new(), Vec::new());
        draw_chart(
            &Workbook::default(),
            0,
            c,
            420.0,
            207.0,
            &Locale::EN_US,
            &mut |t, _, _, _, _, out: &mut Vec<Command>| {
                texts.push(t.to_owned());
                out.push(Command::PopClip);
            },
            &mut out,
        );
        let across = |x: &Command| match x {
            Command::Line { x1, y1, x2, y2, .. }
                if y1 == y2 && (150.0..415.0).contains(&(x2 - x1)) =>
            {
                Some(*x2)
            }
            _ => None,
        };
        let right = out.iter().filter_map(across).fold(0.0, f32::max);
        let plot = out.iter().rposition(|x| across(x).is_some()).unwrap();
        let after = out[plot..]
            .iter()
            .filter(|x| **x == Command::PopClip)
            .count();
        (right, texts, after)
    };
    for classic in [true, false] {
        let mut c = chart("column", 2);
        c.format.classic = classic;
        c.legend = Some("r".into());
        c.title = Some("Title".into());
        let beside = sheet(&c);
        (c.legend_overlay, c.title_overlay) = (true, true);
        let over = sheet(&c);
        assert!(over.0 > beside.0 + 20.0, "{over:?} {beside:?}");
        assert!(over.2 >= beside.2 + 3, "{over:?} {beside:?}");
        for t in ["Title", "s1", "s2"] {
            assert!(over.1.iter().any(|x| x == t), "{t}");
        }
        c.plots[0].series.truncate(1);
        c.plots[0].vary_colors = true;
        let points = sheet(&c);
        assert!(points.1.iter().filter(|x| *x == "2").count() >= 2);
        c.legend_overlay = false;
        assert!((points.0 - sheet(&c).0).abs() < 0.01);
    }
}

/// Read from the presentation app: on a slide the legend of the points lies over the plot too.
#[test]
fn on_a_slide_a_legend_of_points_lies_over_the_plot() {
    let mut c = chart("column", 1);
    c.plots[0].vary_colors = true;
    c.legend = Some("r".into());
    let right = |c: &Chart| {
        let (cmds, _) = drawn(c, None);
        let ends = cmds.iter().filter_map(|x| match x {
            Command::Line { x1, y1, x2, y2, .. } if y1 == y2 && x2 - x1 > 200.0 => Some(*x2),
            _ => None,
        });
        ends.fold(0.0, f32::max)
    };
    let beside = right(&c);
    c.legend_overlay = true;
    let over = right(&c);
    assert!(over > beside + 20.0, "{over} {beside}");
    // As wide as without a legend.
    c.legend = None;
    assert!((over - right(&c)).abs() < 0.01);
}

/// Read from the presentation app: dates of the file in the format of their cells, on an axis and
/// around a radar chart.
#[test]
fn dates_are_shown_in_the_format_of_their_cells() {
    for kind in ["radar", "column", "area"] {
        let mut c = chart(kind, 1);
        for (i, x) in c.plots[0].series[0].categories.iter_mut().enumerate() {
            *x = (37_261 + i).to_string();
        }
        c.axes.date = kind == "area";
        c.axes.cat.source_fmt = Some("m/d/yyyy".into());
        let shows = |c: &Chart, t: &str| drawn(c, None).1.iter().any(|x| x.0 == t);
        assert!(shows(&c, "1/5/2002") && shows(&c, "1/6/2002"), "{kind}");
        // The axis' own format goes before.
        c.axes.cat.num_fmt = Some("yyyy".into());
        assert!(shows(&c, "2002") && !shows(&c, "1/5/2002"), "{kind}");
    }
}
