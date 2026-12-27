//! Chart element options (CORE-CHART-005): every option group is written as the `c:` elements
//! of ECMA-376 Part 1, §21.2.2 and read back unchanged — the part written from what was read is
//! byte-identical to the first one.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use crate::chart::parse_chart_space;
use crate::chart_write::chart_space_xml;
use bo_model::chart_style::DataLabels;
use bo_model::sheet::{
    AxisOptions, Chart, ChartColor, ChartKind, ChartPlot, ChartSeries, ErrorBars, Marker, Trendline,
};

fn series(name: &str, values: [f64; 4]) -> ChartSeries {
    ChartSeries {
        name: Some(name.into()),
        categories: ["Q1", "Q2", "Q3", "Q4"].map(String::from).to_vec(),
        values: values.iter().map(|v| Some(*v)).collect(),
        ..ChartSeries::default()
    }
}

fn chart(kind: ChartKind) -> Chart {
    let mut a = series("A", [12.0, 150.0, 40.0, 900.0]);
    let mut b = series("B", [30.0, 20.0, 600.0, 75.0]);
    if matches!(kind, ChartKind::Scatter | ChartKind::Bubble) {
        for s in [&mut a, &mut b] {
            s.categories = ["1", "2", "3", "4"].map(String::from).to_vec();
        }
    }
    Chart {
        title: Some("Thành phần".into()),
        legend: Some("r".into()),
        plots: vec![ChartPlot {
            bar_dir: (kind == ChartKind::Bar).then(|| "col".into()),
            kind,
            series: vec![a, b],
            ..ChartPlot::default()
        }],
        ..Chart::default()
    }
}

/// Writes `c`, reads the part and writes it again: the two parts must be identical.
fn cycle(c: &Chart) -> (String, Chart) {
    let xml = chart_space_xml(c);
    let back = parse_chart_space(xml.as_bytes(), "/xl/charts/chart1.xml").unwrap();
    let again = chart_space_xml(&back);
    assert_eq!(again, xml, "the part is not stable");
    (xml, back)
}

fn has(xml: &str, parts: &[&str]) {
    for p in parts {
        assert!(xml.contains(p), "missing {p} in\n{xml}");
    }
}

// source: §21.2.2.160 scaling (logBase, orientation, max, min), majorUnit,
// minorUnit, dispUnits / builtInUnit / dispUnitsLbl,
// numFmt, majorTickMark, minorTickMark, §21.2.2.207
// tickLblPos, §21.2.2.33 crosses, crossesAt, minorGridlines.
#[test]
fn axis_options_round_trip() {
    let mut c = chart(ChartKind::Bar);
    c.axes.log_base = Some(10.0);
    c.axes.max = Some(1000.0);
    c.axes.min = Some(1.0);
    c.axes.val = AxisOptions {
        reverse: true,
        crosses: Some("max".into()),
        num_fmt: Some("#,##0".into()),
        major_tick: Some("cross".into()),
        minor_tick: Some("in".into()),
        label_pos: Some("high".into()),
        minor_grid: true,
        ..AxisOptions::default()
    };
    c.axes.cat = AxisOptions {
        reverse: true,
        crosses_at: Some(10.0),
        label_pos: Some("low".into()),
        major_tick: Some("none".into()),
        ..AxisOptions::default()
    };
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:scaling><c:logBase val=\"10\"/><c:orientation val=\"maxMin\"/><c:max val=\"1000\"/><c:min val=\"1\"/></c:scaling>",
            "<c:minorGridlines/>",
            "<c:numFmt formatCode=\"#,##0\" sourceLinked=\"0\"/>",
            "<c:majorTickMark val=\"cross\"/><c:minorTickMark val=\"in\"/><c:tickLblPos val=\"high\"/>",
            "<c:crosses val=\"max\"/><c:crossBetween val=\"between\"/>",
            "<c:majorTickMark val=\"none\"/><c:minorTickMark val=\"none\"/><c:tickLblPos val=\"low\"/>",
            "<c:crossesAt val=\"10\"/>",
        ],
    );
    assert_eq!(back.axes, c.axes);

    // Units and display units on a linear axis; an axis that is not shown.
    let mut c = chart(ChartKind::Line);
    c.axes.val = AxisOptions {
        major_unit: Some(250.0),
        minor_unit: Some(50.0),
        disp_unit: Some("thousands".into()),
        disp_unit_label: true,
        ..AxisOptions::default()
    };
    c.axes.cat.deleted = true;
    c.format.cat_grid = true;
    c.axes.cat.minor_grid = true;
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:crossBetween val=\"between\"/><c:majorUnit val=\"250\"/><c:minorUnit val=\"50\"/><c:dispUnits><c:builtInUnit val=\"thousands\"/><c:dispUnitsLbl/></c:dispUnits></c:valAx>",
            "<c:delete val=\"1\"/><c:axPos val=\"b\"/><c:majorGridlines/><c:minorGridlines/>",
        ],
    );
    assert_eq!(back.axes, c.axes);
    assert!(back.format.cat_grid);
}

// source: §21.2.2.39 dateAx with baseTimeUnit; a scatter chart's X axis is a valAx
// with its own §21.2.2.160 scaling.
#[test]
fn date_and_scatter_axes_round_trip() {
    let mut c = chart(ChartKind::Line);
    c.axes.date = true;
    c.axes.cat.base_unit = Some("months".into());
    c.axes.cat.num_fmt = Some("mm/yyyy".into());
    c.x_title = Some("Tháng".into());
    c.y_title = Some("Tấn".into());
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:dateAx>",
            "<c:numFmt formatCode=\"mm/yyyy\" sourceLinked=\"0\"/>",
            "<c:baseTimeUnit val=\"months\"/></c:dateAx>",
        ],
    );
    assert_eq!(back.axes, c.axes);
    assert_eq!(
        (back.x_title, back.y_title),
        (c.x_title.clone(), c.y_title.clone())
    );

    let mut c = chart(ChartKind::Scatter);
    c.axes.cat = AxisOptions {
        min: Some(0.0),
        max: Some(5.0),
        major_unit: Some(0.5),
        ..AxisOptions::default()
    };
    c.axes.min = Some(-100.0);
    c.axes.max = Some(1000.0);
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:max val=\"5\"/><c:min val=\"0\"/>",
            "<c:majorUnit val=\"0.5\"/>",
            "<c:max val=\"1000\"/><c:min val=\"-100\"/>",
        ],
    );
    // The Y axis keeps its bounds apart from the X axis.
    assert_eq!(back.axes, c.axes);
}

// source: §21.2.2.226 valAx — a group referring to a second pair of axes is on the secondary
// value axis (crossing at the maximum, §21.2.2.33); the axis has a scale and a title of its own.
#[test]
fn secondary_axis_options_round_trip() {
    let mut c = chart(ChartKind::Bar);
    let b = c.plots[0].series.pop().unwrap();
    c.plots.push(ChartPlot {
        kind: ChartKind::Line,
        series: vec![b],
        secondary: true,
        ..ChartPlot::default()
    });
    c.y_title = Some("Chính".into());
    c.axes.val2 = AxisOptions {
        min: Some(0.0),
        max: Some(800.0),
        major_unit: Some(200.0),
        num_fmt: Some("0.0".into()),
        title: Some("Phụ".into()),
        ..AxisOptions::default()
    };
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:axId val=\"50040\"/><c:axId val=\"50050\"/></c:lineChart>",
            "<c:max val=\"800\"/><c:min val=\"0\"/></c:scaling><c:delete val=\"0\"/><c:axPos val=\"r\"/>",
            "<c:crosses val=\"max\"/><c:crossBetween val=\"between\"/><c:majorUnit val=\"200\"/></c:valAx>",
        ],
    );
    assert!(!back.plots[0].secondary && back.plots[1].secondary);
    assert_eq!(back.axes, c.axes);
    assert_eq!(back.y_title.as_deref(), Some("Chính"));
}

// source: overlay of §21.2.2.210 title and §21.2.2.93 legend; §21.2.2.54 dTable
// with showKeys; §21.2.2.53 dropLines, §21.2.2.80 hiLowLines, §21.2.2.218 upDownBars.
#[test]
fn overlays_table_and_lines_round_trip() {
    let mut c = chart(ChartKind::Line);
    c.title_overlay = true;
    c.legend = Some("l".into());
    c.legend_overlay = true;
    c.axes.data_table = true;
    c.axes.table_no_keys = true;
    c.plots[0].drop_lines = true;
    c.plots[0].hi_low_lines = true;
    c.plots[0].flag = true;
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:overlay val=\"1\"/></c:title>",
            "<c:legend><c:legendPos val=\"l\"/><c:overlay val=\"1\"/></c:legend>",
            "<c:showKeys val=\"0\"/></c:dTable>",
            "<c:dropLines/><c:hiLowLines/><c:upDownBars>",
        ],
    );
    assert!(back.title_overlay && back.legend_overlay);
    assert!(back.axes.data_table && back.axes.table_no_keys);
    assert!(back.plots[0].drop_lines && back.plots[0].hi_low_lines && back.plots[0].flag);
}

// source: §21.2.2.106 marker (§21.2.2.174 symbol, size), smooth,
// §20.1.2.2.24 ln@w (EMU), overlap, §21.2.2.65 explosion.
#[test]
fn series_options_round_trip() {
    let mut c = chart(ChartKind::Line);
    c.plots[0].series[0].line_w = Some(38_100);
    c.plots[0].series[0].marker = Some(Marker {
        symbol: "diamond".into(),
        size: Some(9),
        outline: None,
    });
    c.plots[0].series[1].smooth = true;
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<a:ln w=\"38100\" cap=\"rnd\">",
            "<c:marker><c:symbol val=\"diamond\"/><c:size val=\"9\"/>",
            "<c:smooth val=\"1\"/>",
        ],
    );
    let (s0, s1) = (&back.plots[0].series[0], &back.plots[0].series[1]);
    assert_eq!(
        s0.marker.as_ref().map(|m| (m.symbol.as_str(), m.size)),
        Some(("diamond", Some(9)))
    );
    assert!(!s0.smooth && s1.smooth);
    // The first series' width is the chart format's; the second keeps the default of its own.
    assert_eq!(s0.line_w.or(back.format.line_w), Some(38_100));
    assert_eq!(s1.line_w.or(back.format.line_w), Some(28_575));

    let mut c = chart(ChartKind::Bar);
    c.plots[0].overlap = Some(-25);
    c.format.gap_width = Some(60);
    let (xml, back) = cycle(&c);
    has(&xml, &["<c:gapWidth val=\"60\"/><c:overlap val=\"-25\"/>"]);
    assert_eq!(back.plots[0].overlap, Some(-25));
    assert_eq!(back.format.gap_width, Some(60));
    // The default overlap of stacked bars is not an option of its own.
    c.plots[0].grouping = Some("stacked".into());
    c.plots[0].overlap = None;
    let (xml, back) = cycle(&c);
    has(&xml, &["<c:overlap val=\"100\"/>"]);
    assert_eq!(back.plots[0].overlap, None);

    let mut c = chart(ChartKind::Pie);
    c.plots[0].series.truncate(1);
    c.plots[0].series[0].explosion = 15;
    let (xml, back) = cycle(&c);
    has(&xml, &["<c:explosion val=\"15\"/>"]);
    assert_eq!(back.plots[0].series[0].explosion, 15);
}

// source: §21.2.2.49 dLbls (group and series), dLbl (idx), delete,
// §21.2.2.48 dLblPos, §21.2.2.189 showVal / §21.2.2.184 showCatName / §21.2.2.188 showSerName /
// §21.2.2.187 showPercent, separator, showLeaderLines, numFmt.
#[test]
fn data_labels_round_trip() {
    let mut c = chart(ChartKind::Bar);
    c.format.data_labels = Some(DataLabels {
        value: true,
        pos: Some("outEnd".into()),
        num_fmt: Some("#,##0.0".into()),
        ..DataLabels::default()
    });
    // The first series shows names too, joined by a dash; one point is off, one shows its category.
    c.plots[0].series[0].labels = Some(DataLabels {
        value: true,
        series: true,
        pos: Some("inEnd".into()),
        separator: Some(" – ".into()),
        ..DataLabels::default()
    });
    c.plots[0].series[0].point_labels = vec![
        (1, DataLabels::default()),
        (
            3,
            DataLabels {
                category: true,
                pos: Some("ctr".into()),
                ..DataLabels::default()
            },
        ),
    ];
    // The second series has no labels.
    c.plots[0].series[1].labels = Some(DataLabels::default());
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:dLbls><c:dLbl><c:idx val=\"1\"/><c:delete val=\"1\"/></c:dLbl><c:dLbl><c:idx val=\"3\"/><c:dLblPos val=\"ctr\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"0\"/><c:showCatName val=\"1\"/>",
            "<c:dLblPos val=\"inEnd\"/><c:showLegendKey val=\"0\"/><c:showVal val=\"1\"/><c:showCatName val=\"0\"/><c:showSerName val=\"1\"/><c:showPercent val=\"0\"/><c:showBubbleSize val=\"0\"/><c:separator> – </c:separator></c:dLbls>",
            "<c:dLbls><c:delete val=\"1\"/></c:dLbls>",
            "<c:dLbls><c:numFmt formatCode=\"#,##0.0\" sourceLinked=\"0\"/><c:dLblPos val=\"outEnd\"/>",
        ],
    );
    assert_eq!(back.format.data_labels, c.format.data_labels);
    assert_eq!(back.plots[0].series[0].labels, c.plots[0].series[0].labels);
    assert_eq!(
        back.plots[0].series[0].point_labels,
        c.plots[0].series[0].point_labels
    );
    assert_eq!(back.plots[0].series[1].labels, Some(DataLabels::default()));

    // A pie: percentages outside without leader lines; only the labels of a single point.
    let mut c = chart(ChartKind::Pie);
    c.plots[0].series.truncate(1);
    c.plots[0].series[0].labels = Some(DataLabels {
        percent: true,
        category: true,
        pos: Some("outEnd".into()),
        leader_lines: Some(false),
        num_fmt: Some("0.0%".into()),
        ..DataLabels::default()
    });
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:numFmt formatCode=\"0.0%\" sourceLinked=\"0\"/><c:dLblPos val=\"outEnd\"/>",
            "<c:showPercent val=\"1\"/><c:showBubbleSize val=\"0\"/><c:showLeaderLines val=\"0\"/></c:dLbls>",
        ],
    );
    assert_eq!(back.plots[0].series[0].labels, c.plots[0].series[0].labels);
    // Bars with depth have no label position.
    let mut c = chart(ChartKind::Bar);
    c.plots[0].series[0].labels = Some(DataLabels {
        value: true,
        pos: Some("outEnd".into()),
        ..DataLabels::default()
    });
    assert!(cycle(&c).0.contains("<c:dLblPos val=\"outEnd\"/>"));
    c.plots[0].three_d = true;
    let (xml, _) = cycle(&c);
    has(&xml, &["<c:bar3DChart>", "<c:showVal val=\"1\"/>"]);
    assert!(!xml.contains("dLblPos"), "{xml}");
    let mut c = chart(ChartKind::Line);
    c.plots[0].series[1].point_labels = vec![(
        2,
        DataLabels {
            value: true,
            pos: Some("t".into()),
            ..DataLabels::default()
        },
    )];
    let (xml, back) = cycle(&c);
    has(&xml, &["<c:dLbl><c:idx val=\"2\"/><c:dLblPos val=\"t\"/>"]);
    assert_eq!(
        back.plots[0].series[1].point_labels,
        c.plots[0].series[1].point_labels
    );
    // The series itself shows nothing.
    assert!(!back.plots[0].series[1]
        .labels
        .as_ref()
        .is_some_and(DataLabels::any));
}

// source: §21.2.2.211 trendline — name, trendlineType, §21.2.2.129
// order, §21.2.2.136 period, forward, backward, intercept,
// §21.2.2.50 dispRSqr, §21.2.2.51 dispEq (in this order, CT_Trendline).
#[test]
fn trendlines_round_trip() {
    let mut c = chart(ChartKind::Scatter);
    let t = |kind: &str| Trendline {
        kind: kind.into(),
        ..Trendline::default()
    };
    c.plots[0].series[0].trendlines = vec![
        Trendline {
            name: Some("Xu hướng A".into()),
            forward: Some(2.0),
            backward: Some(0.5),
            intercept: Some(0.0),
            disp_eq: true,
            disp_r2: true,
            ..t("linear")
        },
        Trendline {
            order: 3,
            intercept: Some(4.5),
            disp_eq: true,
            ..t("poly")
        },
        Trendline {
            order: 3,
            ..t("movingAvg")
        },
    ];
    c.plots[0].series[1].trendlines = vec![
        Trendline {
            forward: Some(1.0),
            ..t("exp")
        },
        t("log"),
        Trendline {
            disp_r2: true,
            ..t("power")
        },
    ];
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:trendline><c:name>Xu hướng A</c:name><c:spPr><a:ln w=\"19050\" cap=\"rnd\"><a:solidFill><a:srgbClr val=\"2E6DB4\"/></a:solidFill><a:prstDash val=\"sysDot\"/></a:ln></c:spPr><c:trendlineType val=\"linear\"/><c:forward val=\"2\"/><c:backward val=\"0.5\"/><c:intercept val=\"0\"/><c:dispRSqr val=\"1\"/><c:dispEq val=\"1\"/></c:trendline>",
            "<c:trendlineType val=\"poly\"/><c:order val=\"3\"/><c:intercept val=\"4.5\"/><c:dispRSqr val=\"0\"/><c:dispEq val=\"1\"/>",
            "<c:trendlineType val=\"movingAvg\"/><c:period val=\"3\"/><c:dispRSqr val=\"0\"/>",
            "<c:trendlineType val=\"exp\"/><c:forward val=\"1\"/>",
            "<c:trendlineType val=\"log\"/>",
            "<c:trendlineType val=\"power\"/><c:dispRSqr val=\"1\"/>",
        ],
    );
    assert_eq!(
        back.plots[0].series[0].trendlines,
        c.plots[0].series[0].trendlines
    );
    assert_eq!(
        back.plots[0].series[1].trendlines,
        c.plots[0].series[1].trendlines
    );
}

// source: §21.2.2.58 errBars — errDir, errBarType, §21.2.2.59 errValType,
// noEndCap, plus / minus (numRef or numLit), §21.2.2.229 val.
#[test]
fn error_bars_round_trip() {
    let bars = |kind: &str, value_type: &str, value: f64| ErrorBars {
        kind: kind.into(),
        value_type: value_type.into(),
        value,
        ..ErrorBars::default()
    };
    for (kind, vt, v) in [
        ("both", "fixedVal", 2.5),
        ("plus", "percentage", 10.0),
        ("minus", "stdDev", 1.5),
        ("both", "stdErr", 1.0),
    ] {
        let mut c = chart(ChartKind::Bar);
        c.plots[0].series[0].err_bars = Some(ErrorBars {
            no_end_cap: vt == "percentage",
            ..bars(kind, vt, v)
        });
        let (xml, back) = cycle(&c);
        has(
            &xml,
            &[&format!(
                "<c:errBars><c:errBarType val=\"{kind}\"/><c:errValType val=\"{vt}\"/><c:noEndCap val=\"{}\"/><c:val val=\"{v}\"/></c:errBars>",
                u8::from(vt == "percentage")
            )],
        );
        assert_eq!(
            back.plots[0].series[0].err_bars,
            c.plots[0].series[0].err_bars
        );
    }
    // Custom amounts: a range above (with its cache), literal numbers below.
    let mut c = chart(ChartKind::Line);
    c.plots[0].series[1].err_bars = Some(ErrorBars {
        plus_ref: Some("Sheet1!$D$2:$D$5".into()),
        plus: vec![Some(1.0), Some(2.0), None, Some(4.0)],
        minus: vec![Some(0.5)],
        value: 1.0,
        ..bars("both", "cust", 1.0)
    });
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:errValType val=\"cust\"/><c:noEndCap val=\"0\"/><c:plus><c:numRef><c:f>Sheet1!$D$2:$D$5</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val=\"4\"/><c:pt idx=\"0\"><c:v>1</c:v></c:pt>",
            "</c:plus><c:minus><c:numLit><c:formatCode>General</c:formatCode><c:ptCount val=\"1\"/><c:pt idx=\"0\"><c:v>0.5</c:v></c:pt></c:numLit></c:minus></c:errBars>",
        ],
    );
    assert_eq!(
        back.plots[0].series[1].err_bars,
        c.plots[0].series[1].err_bars
    );
    // Along the X axis of a scatter series.
    let mut c = chart(ChartKind::Scatter);
    c.plots[0].series[0].err_bars = Some(ErrorBars {
        dir: Some("x".into()),
        ..bars("both", "fixedVal", 0.25)
    });
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &["<c:errBars><c:errDir val=\"x\"/><c:errBarType val=\"both\"/>"],
    );
    assert_eq!(
        back.plots[0].series[0].err_bars,
        c.plots[0].series[0].err_bars
    );
}

// source: §21.2.2.50 doughnutChart holeSize (ST_HoleSize, 1..=90 percent).
#[test]
fn doughnut_hole_size_round_trips() {
    let mut c = chart(ChartKind::Doughnut);
    c.plots[0].hole_size = Some(75);
    let (xml, back) = cycle(&c);
    has(&xml, &["<c:holeSize val=\"75\"/>"]);
    assert_eq!(back.plots[0].hole_size, Some(75));
    // Out-of-range values are brought into the type's range.
    let odd = xml.replace("<c:holeSize val=\"75\"/>", "<c:holeSize val=\"95\"/>");
    let back = parse_chart_space(odd.as_bytes(), "/xl/charts/chart1.xml").unwrap();
    assert_eq!(back.plots[0].hole_size, Some(90));
}

// source: §21.2.2.21 bubbleScale, §21.2.2.193 sizeRepresents, §21.2.2.74 gapDepth.
#[test]
fn bubble_sizes_and_gap_depth_round_trip() {
    let mut c = chart(ChartKind::Bubble);
    (c.plots[0].bubble_scale, c.plots[0].bubble_width) = (Some(50), true);
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:bubbleScale val=\"50\"/>",
            "<c:sizeRepresents val=\"w\"/>",
        ],
    );
    assert_eq!(back.plots[0].bubble_scale, Some(50));
    assert!(back.plots[0].bubble_width);
    for kind in [ChartKind::Bar, ChartKind::Area, ChartKind::Line] {
        let mut c = chart(kind);
        c.plots[0].grouping = Some("standard".into());
        (c.plots[0].three_d, c.plots[0].gap_depth) = (true, Some(80));
        let (xml, back) = cycle(&c);
        has(&xml, &["<c:gapDepth val=\"80\"/>"]);
        assert_eq!(back.plots[0].gap_depth, Some(80));
    }
}

// source: §21.2.2.57 errDir: an XY series has bars in both directions; §21.2.2.216 txPr of the labels.
#[test]
fn error_bars_of_both_directions_and_the_label_colour_round_trip() {
    let mut c = chart(ChartKind::Scatter);
    let bars = |dir: Option<&str>, value: f64| {
        Some(ErrorBars {
            kind: "both".into(),
            value_type: "fixedVal".into(),
            value,
            dir: dir.map(str::to_owned),
            ..ErrorBars::default()
        })
    };
    let s = &mut c.plots[0].series[0];
    s.err_bars = bars(None, 1.0);
    s.err_bars_x = bars(Some("x"), 0.5);
    s.labels = Some(DataLabels {
        value: true,
        color: Some(ChartColor::SchemeMod(
            "tx1".into(),
            vec![("lumMod".into(), 75_000), ("lumOff".into(), 25_000)],
        )),
        ..DataLabels::default()
    });
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &[
            "<c:errDir val=\"y\"/>",
            "<c:errDir val=\"x\"/>",
            "<a:schemeClr val=\"tx1\"><a:lumMod val=\"75000\"/><a:lumOff val=\"25000\"/></a:schemeClr>",
        ],
    );
    let got = &back.plots[0].series[0];
    let want = &c.plots[0].series[0];
    assert_eq!(got.err_bars, want.err_bars);
    assert_eq!(got.err_bars_x, want.err_bars_x);
    assert_eq!(got.labels, want.labels);
    // X bars alone stay where the editor finds them.
    let s = &mut c.plots[0].series[0];
    (s.err_bars, s.err_bars_x) = (s.err_bars_x.take(), None);
    let (_, back) = cycle(&c);
    assert_eq!(back.plots[0].series[0].err_bars, bars(Some("x"), 0.5));
}

// source: ST_TickMark's default and the reference's drawing: an axis without the tick mark elements
// has marks across it, major and minor; an axis with `a:ln/a:noFill` has no line.
#[test]
fn missing_tick_marks_and_hidden_axis_lines_are_read() {
    let mut c = chart(ChartKind::Bar);
    c.axes.val.line = Some(false);
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &["<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>"],
    );
    assert_eq!(back.axes, c.axes);
    let bare = xml
        .replace("<c:majorTickMark val=\"out\"/>", "")
        .replace("<c:minorTickMark val=\"none\"/>", "");
    assert_ne!(bare, xml);
    let back = crate::chart::parse_chart_space(bare.as_bytes(), "/c.xml").unwrap();
    for o in [&back.axes.cat, &back.axes.val] {
        assert_eq!(o.major_tick.as_deref(), Some("cross"));
        assert_eq!(o.minor_tick.as_deref(), Some("cross"));
    }
}

// source: §20.1.8.44 noFill of the chart area, its border and the gridlines; a plot area that says
// nothing stays so, one with no fill alone formats nothing.
#[test]
fn parts_that_say_they_are_not_there_round_trip() {
    let mut c = chart(ChartKind::Bar);
    c.format.chart_no_fill = true;
    c.format.chart_no_line = true;
    let (xml, back) = cycle(&c);
    has(
        &xml,
        &["<c:spPr><a:noFill/><a:ln><a:noFill/></a:ln></c:spPr>"],
    );
    assert_eq!(back.format, c.format);
    let (xml, back) = cycle(&chart(ChartKind::Bar));
    assert!(back.format.unformatted() && !back.format.classic && !back.format.plot_auto);
    let marker = "<c:spPr><a:noFill/></c:spPr></c:plotArea>";
    let bare = xml.replace(marker, "</c:plotArea>");
    assert_ne!(bare, xml);
    let back = crate::chart::parse_chart_space(bare.as_bytes(), "/c.xml").unwrap();
    assert!(back.format.plot_auto);
    assert!(!cycle(&back).0.contains(marker));
    // Gridlines without a line are not drawn.
    let none = xml.replace(
        "<c:majorGridlines/>",
        "<c:majorGridlines><c:spPr><a:ln><a:noFill/></a:ln></c:spPr></c:majorGridlines>",
    );
    assert_ne!(none, xml);
    let back = crate::chart::parse_chart_space(none.as_bytes(), "/c.xml").unwrap();
    assert!(back.format.hide_val_grid);
}

// source: §21.2.2.197 spPr absent on a series: its colour goes by its place, and stays so.
#[test]
fn automatic_series_stay_automatic() {
    for kind in [
        ChartKind::Bar,
        ChartKind::Line,
        ChartKind::Scatter,
        ChartKind::Pie,
    ] {
        let mut c = chart(kind.clone());
        c.format.auto_series = true;
        c.format.markers = kind == ChartKind::Line;
        let xml = chart_space_xml(&c);
        let ser = &xml[xml.find("<c:ser>").unwrap()..xml.rfind("</c:ser>").unwrap()];
        assert!(!ser.contains("spPr") && !ser.contains("dPt"), "{ser}");
        let back = parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        assert!(back.format.auto_series);
        assert_eq!(
            chart_space_xml(&back).matches("spPr").count(),
            xml.matches("spPr").count()
        );
    }
    // A colour that is chosen is written, the others are not.
    let mut c = chart(ChartKind::Bar);
    c.format.auto_series = true;
    c.plots[0].series[1].fill = Some(bo_model::sheet::ChartColor::Rgb(0x12_3456));
    let (xml, back) = cycle(&c);
    assert_eq!(xml.matches("123456").count(), 1);
    assert_eq!(back.plots[0].series[0].fill, None);
    assert!(!cycle(&chart(ChartKind::Bar)).1.format.auto_series);
}

// source: §21.2.2.71 formatCode; a radar chart of dates as the presentation app writes it.
#[test]
fn dated_categories_keep_their_format() {
    let xml = r#"<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:plotArea><c:radarChart><c:radarStyle val="marker"/><c:ser><c:idx val="0"/><c:order val="0"/><c:cat><c:numRef><c:f>Sheet1!$A$2:$A$4</c:f><c:numCache><c:formatCode>m/d/yyyy</c:formatCode><c:ptCount val="3"/><c:pt idx="0"><c:v>37261</c:v></c:pt><c:pt idx="1"><c:v>37262</c:v></c:pt><c:pt idx="2"><c:v>37263</c:v></c:pt></c:numCache></c:numRef></c:cat><c:val><c:numRef><c:f>Sheet1!$B$2:$B$4</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="3"/><c:pt idx="0"><c:v>1</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:axId val="1"/><c:axId val="2"/></c:radarChart><c:catAx><c:axId val="1"/><c:numFmt formatCode="m/d/yyyy" sourceLinked="1"/></c:catAx><c:valAx><c:axId val="2"/></c:valAx></c:plotArea></c:chart></c:chartSpace>"#;
    let c = parse_chart_space(xml.as_bytes(), "/ppt/charts/chart1.xml").unwrap();
    assert_eq!(c.axes.cat.source_fmt.as_deref(), Some("m/d/yyyy"));
    let out = chart_space_xml(&c);
    assert!(
        out.contains("<c:formatCode>m/d/yyyy</c:formatCode><c:ptCount val=\"3\"/><c:pt idx=\"0\"><c:v>37261</c:v>"),
        "{out}"
    );
    let again = parse_chart_space(out.as_bytes(), "/ppt/charts/chart1.xml").unwrap();
    assert_eq!(again.axes.cat.source_fmt, c.axes.cat.source_fmt);
    // Text typed over the dates is text.
    let mut c = c;
    c.plots[0].series[0].categories[0] = "Q1".into();
    let out = chart_space_xml(&c);
    assert!(out.contains("<c:cat><c:strRef>"), "{out}");
}
