//! What the chart writer may say: whatever the model holds, no element gets a value its type (ECMA-376
//! Part 1, §21.2.3) does not have, nor one the reference applications refuse although the schema
//! allows it. One such value makes the whole presentation, document or workbook "corrupt".
//!
//! The refused values come from opening one file for each value of each enumeration on each kind of
//! chart (`tools/office-check`): the split type `auto`, the scatter style `none`, `clustered` lines and
//! areas, and most positions of data labels.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use crate::chart_write::chart_space_xml;
use bo_model::chart_style::{ChartFormat, DataLabels};
use bo_model::sheet::{
    AxisOptions, Chart, ChartKind, ChartPlot, ChartSeries, ErrorBars, Marker, OfPieSplit,
    Trendline, View3D,
};

/// The values an element may have.
enum Allowed {
    /// One of these.
    Of(&'static [&'static str]),
    /// A number between these.
    Between(f64, f64),
}
use Allowed::{Between, Of};

const LINE_POS: &[&str] = &["t", "b", "l", "r", "ctr"];
const PIE_POS: &[&str] = &["bestFit", "ctr", "inEnd", "outEnd"];

/// `None`: any finite number (or a flag).
fn allowed(element: &str, group: &str, grouping: &str) -> Option<Allowed> {
    Some(match element {
        "grouping" if group.starts_with("bar") => {
            Of(&["clustered", "stacked", "percentStacked", "standard"])
        }
        "grouping" => Of(&["stacked", "percentStacked", "standard"]),
        "barDir" => Of(&["bar", "col"]),
        "shape" => Of(&[
            "box",
            "cylinder",
            "cone",
            "coneToMax",
            "pyramid",
            "pyramidToMax",
        ]),
        "scatterStyle" => Of(&["line", "lineMarker", "marker", "smooth", "smoothMarker"]),
        "radarStyle" => Of(&["standard", "marker", "filled"]),
        "ofPieType" => Of(&["pie", "bar"]),
        "splitType" => Of(&["pos", "val", "percent", "cust"]),
        "sizeRepresents" => Of(&["area", "w"]),
        "dLblPos" => match group {
            "barChart" if grouping == "clustered" || grouping == "standard" => {
                Of(&["ctr", "inEnd", "inBase", "outEnd"])
            }
            "barChart" => Of(&["ctr", "inEnd", "inBase"]),
            "lineChart" | "stockChart" | "scatterChart" | "bubbleChart" => Of(LINE_POS),
            "pieChart" | "pie3DChart" | "ofPieChart" => Of(PIE_POS),
            _ => Of(&[]),
        },
        "legendPos" => Of(&["b", "tr", "l", "r", "t"]),
        "axPos" => Of(&["b", "l", "r", "t"]),
        "orientation" => Of(&["maxMin", "minMax"]),
        "majorTickMark" | "minorTickMark" => Of(&["cross", "in", "none", "out"]),
        "tickLblPos" => Of(&["high", "low", "nextTo", "none"]),
        "crosses" => Of(&["autoZero", "max", "min"]),
        "crossBetween" => Of(&["between", "midCat"]),
        "lblAlgn" => Of(&["ctr", "l", "r"]),
        "baseTimeUnit" | "majorTimeUnit" | "minorTimeUnit" => Of(&["days", "months", "years"]),
        "builtInUnit" => Of(&[
            "hundreds",
            "thousands",
            "tenThousands",
            "hundredThousands",
            "millions",
            "tenMillions",
            "hundredMillions",
            "billions",
            "trillions",
        ]),
        "dispBlanksAs" => Of(&["span", "gap", "zero"]),
        "trendlineType" => Of(&["exp", "linear", "log", "movingAvg", "poly", "power"]),
        "errDir" => Of(&["x", "y"]),
        "errBarType" => Of(&["both", "minus", "plus"]),
        "errValType" => Of(&["cust", "fixedVal", "percentage", "stdDev", "stdErr"]),
        "symbol" => Of(&[
            "auto", "circle", "dash", "diamond", "dot", "none", "picture", "plus", "square",
            "star", "triangle", "x",
        ]),
        "size" => Between(2.0, 72.0),
        "rotX" => Between(-90.0, 90.0),
        "rotY" => Between(0.0, 360.0),
        "hPercent" => Between(5.0, 500.0),
        "depthPercent" => Between(20.0, 2000.0),
        "perspective" => Between(0.0, 240.0),
        "gapWidth" | "gapDepth" => Between(0.0, 500.0),
        "overlap" => Between(-100.0, 100.0),
        "holeSize" => Between(1.0, 90.0),
        "firstSliceAng" => Between(0.0, 360.0),
        "secondPieSize" => Between(5.0, 200.0),
        "bubbleScale" => Between(0.0, 300.0),
        "logBase" => Between(2.0, 1000.0),
        "style" => Between(1.0, 248.0),
        "lblOffset" => Between(0.0, 1000.0),
        "order" => Between(0.0, 255.0),
        "period" => Between(2.0, 255.0),
        _ => return None,
    })
}

/// Reads the part from start to end and holds each `val` against [`allowed`].
fn check(xml: &str, what: &str) {
    let (mut group, mut grouping) = (String::new(), String::new());
    for tag in xml.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap();
        let name = tag.split([' ', '/']).next().unwrap();
        let Some(name) = name.strip_prefix("c:").or(name.strip_prefix("c14:")) else {
            continue;
        };
        if name.ends_with("Chart") {
            name.clone_into(&mut group);
            grouping.clear();
        }
        let Some(val) = tag
            .split_once(" val=\"")
            .and_then(|(_, v)| v.split('"').next())
        else {
            continue;
        };
        if name == "grouping" {
            val.clone_into(&mut grouping);
        }
        let ok = match allowed(name, &group, &grouping) {
            Some(Of(list)) => list.contains(&val),
            Some(Between(a, b)) => val.parse::<f64>().is_ok_and(|v| (a..=b).contains(&v)),
            None => val.parse::<f64>().is_ok_and(f64::is_finite),
        };
        assert!(ok, "{what}: c:{name} in {group} ({grouping}) says {val:?}");
    }
    for v in ["<c:v>NaN", "<c:v>inf", "<c:v>-inf"] {
        assert!(!xml.contains(v), "{what}: {v}");
    }
}

const KINDS: [ChartKind; 12] = [
    ChartKind::Bar,
    ChartKind::Line,
    ChartKind::Area,
    ChartKind::Pie,
    ChartKind::Doughnut,
    ChartKind::Scatter,
    ChartKind::Radar,
    ChartKind::Bubble,
    ChartKind::Stock,
    ChartKind::Surface,
    ChartKind::OfPie,
    ChartKind::Other(String::new()),
];

/// Every value of the enumerations of §21.2.3, and three that are in none.
const WORDS: &[&str] = &[
    "",
    "nonsense",
    "\"/><c:x val=\"",
    "auto",
    "none",
    "clustered",
    "stacked",
    "percentStacked",
    "standard",
    "bar",
    "col",
    "box",
    "cylinder",
    "cone",
    "coneToMax",
    "pyramid",
    "pyramidToMax",
    "line",
    "lineMarker",
    "marker",
    "smooth",
    "smoothMarker",
    "filled",
    "pie",
    "pos",
    "val",
    "percent",
    "cust",
    "area",
    "w",
    "b",
    "bestFit",
    "ctr",
    "inBase",
    "inEnd",
    "l",
    "outEnd",
    "r",
    "t",
    "tr",
    "maxMin",
    "minMax",
    "cross",
    "in",
    "out",
    "high",
    "low",
    "nextTo",
    "autoZero",
    "max",
    "min",
    "between",
    "midCat",
    "days",
    "months",
    "years",
    "hundreds",
    "tenMillions",
    "trillions",
    "span",
    "gap",
    "zero",
    "exp",
    "linear",
    "log",
    "movingAvg",
    "poly",
    "power",
    "x",
    "y",
    "both",
    "minus",
    "plus",
    "fixedVal",
    "percentage",
    "stdDev",
    "stdErr",
    "circle",
    "dash",
    "diamond",
    "dot",
    "picture",
    "square",
    "star",
    "triangle",
];

/// A chart of `kind` where every word is `w` and every number `v`.
fn chart(kind: &ChartKind, three_d: bool, w: &str, v: f64) -> Chart {
    let word = Some(w.to_owned());
    // Counts are whole: the number as far as it goes.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (n, i) = (v as u32, v as i32);
    let labels = DataLabels {
        value: true,
        pos: word.clone(),
        ..DataLabels::default()
    };
    let bars = ErrorBars {
        dir: word.clone(),
        kind: w.into(),
        value_type: w.into(),
        value: v,
        plus: vec![Some(v)],
        ..ErrorBars::default()
    };
    let series = ChartSeries {
        name: Some("A".into()),
        categories: ["1", "2", "3"].map(String::from).to_vec(),
        values: vec![Some(3.0), Some(v), None],
        sizes: vec![Some(1.0), Some(v), None],
        labels: Some(labels.clone()),
        point_labels: vec![(1, labels.clone())],
        explosion: n,
        marker: Some(Marker {
            symbol: w.into(),
            size: Some(n),
            outline: None,
        }),
        trendlines: vec![Trendline {
            kind: w.into(),
            order: n,
            forward: Some(v),
            backward: Some(v),
            intercept: Some(v),
            ..Trendline::default()
        }],
        err_bars: Some(bars.clone()),
        err_bars_x: Some(bars),
        ..ChartSeries::default()
    };
    let axis = AxisOptions {
        min: Some(v),
        max: Some(v),
        log_base: Some(v),
        major_unit: Some(v),
        minor_unit: Some(v),
        crosses: word.clone(),
        crosses_at: (w == "nonsense").then_some(v),
        disp_unit: word.clone(),
        major_tick: word.clone(),
        minor_tick: word.clone(),
        label_pos: word.clone(),
        base_unit: word.clone(),
        ..AxisOptions::default()
    };
    let group = ChartPlot {
        kind: kind.clone(),
        bar_dir: word.clone(),
        grouping: word.clone(),
        series: vec![series.clone(), series.clone(), series],
        style: word.clone(),
        three_d,
        of_pie: Some(OfPieSplit {
            split_type: w.into(),
            pos: Some(v),
            custom: vec![1],
            second_size: n,
        }),
        overlap: Some(i),
        hole_size: Some(n),
        bubble_scale: Some(n),
        gap_depth: Some(n),
        ..ChartPlot::default()
    };
    let mut c = Chart {
        legend: word,
        plots: vec![
            group.clone(),
            ChartPlot {
                secondary: true,
                ..group
            },
        ],
        view3d: three_d.then(|| View3D {
            rot_x: i,
            rot_y: n,
            depth_percent: n,
            h_percent: Some(n),
            r_ang_ax: false,
            perspective: n,
        }),
        format: ChartFormat {
            data_labels: Some(labels),
            gap_width: Some(n),
            ..ChartFormat::default()
        },
        ..Chart::default()
    };
    (c.axes.min, c.axes.max, c.axes.log_base) = (Some(v), Some(v), Some(v));
    (c.axes.cat, c.axes.val, c.axes.val2) = (axis.clone(), axis.clone(), axis);
    c
}

// source: §21.2.3 (the simple types of charts); PowerPoint and Word open a file with each value in
// `allowed` and refuse those left out of it.
#[test]
fn the_writer_only_says_what_office_reads() {
    let numbers = [0.0, 1.0, -7.0, 1e9, f64::NAN, f64::INFINITY];
    for kind in &KINDS {
        for three_d in [false, true] {
            for w in WORDS {
                let xml = chart_space_xml(&chart(kind, three_d, w, 5.0));
                check(&xml, &format!("{kind:?} three_d {three_d} {w:?}"));
            }
            for v in numbers {
                let xml = chart_space_xml(&chart(kind, three_d, "nonsense", v));
                check(&xml, &format!("{kind:?} three_d {three_d} {v}"));
            }
        }
    }
}

// The positions the reference applications do read are not lost.
#[test]
fn a_position_of_labels_is_kept_where_it_is_read() {
    for (kind, places) in [
        (ChartKind::Line, LINE_POS),
        (ChartKind::Scatter, LINE_POS),
        (ChartKind::Bubble, LINE_POS),
        (ChartKind::Stock, LINE_POS),
        (ChartKind::Pie, PIE_POS),
        (ChartKind::OfPie, PIE_POS),
        (ChartKind::Bar, &["ctr", "inEnd", "inBase", "outEnd"][..]),
    ] {
        for p in places {
            let xml = chart_space_xml(&chart(&kind, false, p, 5.0));
            let tag = format!("<c:dLblPos val=\"{p}\"/>");
            assert!(xml.contains(&tag), "{kind:?} {p}");
        }
    }
}
