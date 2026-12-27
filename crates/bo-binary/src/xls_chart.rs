//! Charts of a `.xls` ([MS-XLS] §2.1.7.20.3 Chart Sheet Substream) → the chart of the model.
//! What a chart of the model has no place for (error bars, pictures as fills) is left out.

use crate::bytes::{f64_at, i16_at, slice, u16_at, u32_at, u8_at};
use crate::sheet::Lost;
use crate::xls::{records, Rec, BOF, EOF};
use crate::xls_formula::{formula_to_text, FormulaCtx};
use bo_model::chart_style::DataLabels;
use bo_model::sheet::{
    AxisOptions, Chart, ChartColor, ChartKind, ChartPlot, ChartSeries, ErrorBars, Font, Marker,
    Trendline, View3D,
};
use bo_opc::xml::{attr, XmlReader};
use quick_xml::events::Event;
use std::collections::BTreeSet;

// [MS-XLS] §2.3 record types of a chart.
const CHART: u16 = 0x1002;
const SERIES: u16 = 0x1003;
const DATA_FORMAT: u16 = 0x1006;
const LINE_FORMAT: u16 = 0x1007;
const MARKER_FORMAT: u16 = 0x1009;
const AREA_FORMAT: u16 = 0x100A;
const PIE_FORMAT: u16 = 0x100B;
const ATTACHED_LABEL: u16 = 0x100C;
const SERIES_TEXT: u16 = 0x100D;
const CHART_FORMAT: u16 = 0x1014;
const LEGEND: u16 = 0x1015;
const BAR: u16 = 0x1017;
const LINE: u16 = 0x1018;
const PIE: u16 = 0x1019;
const AREA: u16 = 0x101A;
const SCATTER: u16 = 0x101B;
const CHART_LINE: u16 = 0x101C;
const AXIS: u16 = 0x101D;
const TICK: u16 = 0x101E;
const VALUE_RANGE: u16 = 0x101F;
const CAT_SER_RANGE: u16 = 0x1020;
const AXIS_LINE: u16 = 0x1021;
const TEXT: u16 = 0x1025;
const FONT_X: u16 = 0x1026;
const OBJECT_LINK: u16 = 0x1027;
const FRAME: u16 = 0x1032;
const BEGIN: u16 = 0x1033;
const END: u16 = 0x1034;
const PLOT_AREA: u16 = 0x1035;
const CHART_3D: u16 = 0x103A;
const DROP_BAR: u16 = 0x103D;
const RADAR: u16 = 0x103E;
const SURFACE: u16 = 0x103F;
const RADAR_AREA: u16 = 0x1040;
const AXIS_PARENT: u16 = 0x1041;
const SER_TO_CRT: u16 = 0x1045;
const SER_PARENT: u16 = 0x104A;
const SER_AUX_TREND: u16 = 0x104B;
const BRAI: u16 = 0x1051;
const SER_AUX_ERR_BAR: u16 = 0x105B;
const SER_FMT: u16 = 0x105D;
const SI_INDEX: u16 = 0x1065;
const NUMBER: u16 = 0x0203;
const BOP_POP: u16 = 0x1061;
const AXC_EXT: u16 = 0x1062;
const GEL_FRAME: u16 = 0x1066;
const CRT_LAYOUT: u16 = 0x089D;
const CRT_ML_FRT: u16 = 0x089E;
const SHAPE_PROPS: u16 = 0x08A4;

/// Records kept of one chart, series of a chart, and how deep its records nest.
const MAX_RECORDS: usize = 200_000;
const MAX_SERIES: usize = 4096;
const MAX_DEPTH: usize = 16;

/// A record and those between the Begin and End after it.
#[derive(Debug, Default)]
struct Node<'a> {
    typ: u16,
    data: &'a [u8],
    inner: Vec<Node<'a>>,
}

impl Node<'_> {
    fn all(&self, typ: u16) -> impl Iterator<Item = &Self> {
        self.inner.iter().filter(move |n| n.typ == typ)
    }

    fn get(&self, typ: u16) -> Option<&Self> {
        self.all(typ).next()
    }

    fn word(&self, off: usize) -> u16 {
        u16_at(self.data, off).unwrap_or(0)
    }
}

/// The records of the substream at `pos` (its BOF) as a tree.
fn tree(stream: &[u8], pos: usize) -> Node<'_> {
    let mut stack = vec![Node::default()];
    // How many Begin records are deeper than what is kept.
    let mut beyond = 0usize;
    for Rec { typ, data } in records(stream, pos).skip(1).take(MAX_RECORDS) {
        match typ {
            BOF | EOF => break,
            BEGIN if stack.len() > MAX_DEPTH => beyond += 1,
            END if beyond > 0 => beyond -= 1,
            _ if beyond > 0 => {}
            BEGIN => {
                let last = stack.last_mut().and_then(|n| n.inner.pop());
                stack.push(last.unwrap_or_default());
            }
            END if stack.len() > 1 => close(&mut stack),
            END => {}
            _ => {
                if let Some(top) = stack.last_mut() {
                    top.inner.push(Node {
                        typ,
                        data,
                        inner: Vec::new(),
                    });
                }
            }
        }
    }
    while stack.len() > 1 {
        close(&mut stack);
    }
    stack.pop().unwrap_or_default()
}

fn close(stack: &mut Vec<Node<'_>>) {
    if let (Some(done), Some(up)) = (stack.pop(), stack.last_mut()) {
        up.inner.push(done);
    }
}

fn long_rgb(d: &[u8], off: usize) -> Option<ChartColor> {
    let v = slice(d, off, 3).ok()?;
    let part = |k: usize| u32::from(v[k]);
    Some(ChartColor::Rgb(part(0) << 16 | part(1) << 8 | part(2)))
}

/// SeriesText: the text itself.
fn series_text(n: &Node<'_>) -> Option<String> {
    crate::xls::short_xl_unicode_string(n.data, 2)
        .ok()
        .filter(|t| !t.is_empty())
}

/// The formula of a BRAI, when it is a reference.
fn reference(n: &Node<'_>, ctx: &FormulaCtx) -> Option<String> {
    if u8_at(n.data, 1).ok()? != 2 {
        return None;
    }
    let cce = usize::from(u16_at(n.data, 6).ok()?);
    let rgce = slice(n.data, 8, cce).ok()?;
    let text = formula_to_text(rgce, &n.data[8 + cce..], ctx, (0, 0)).ok()?;
    (!text.is_empty()).then_some(text)
}

/// The text of a title: the text itself; one linked to a cell keeps the text it had.
fn title(n: &Node<'_>) -> Option<String> {
    let text = n.get(SERIES_TEXT).and_then(series_text)?;
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

/// A font by its number in the file.
type FontOf<'a> = &'a dyn Fn(u16) -> Option<&'a Font>;

/// FontX: size (hundredths of a point) and weight of the text of `n`, automatic or not.
fn text_look(n: &Node<'_>, font: FontOf<'_>) -> (Option<u32>, bool) {
    let f = n.get(FONT_X).and_then(|x| font(x.word(0)));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let size = f.and_then(|f| f.size).map(|s| (s * 100.0).round() as u32);
    (size, f.is_some_and(|f| f.bold))
}

/// What a ShapePropsStream ([MS-XLS] §2.4.271) says of a part of the chart: the `spPr` a `.xlsx`
/// would have for it. The older records beside it then only have the nearest colours of the
/// palette, and what is automatic is written out in them as if it had been chosen.
#[derive(Debug, Default, PartialEq)]
struct Exact {
    fill: Option<ChartColor>,
    line: Option<ChartColor>,
    width: Option<u32>,
    /// It is said that there is no fill, and no line.
    no_fill: bool,
    no_line: bool,
    /// Nothing is said: all of it is automatic.
    plain: bool,
}

/// The ShapePropsStream of the part `which` (wObjContext) of an element.
fn exact(n: &Node<'_>, which: u16) -> Option<Exact> {
    let s = n.all(SHAPE_PROPS).find(|s| s.word(12) == which)?;
    let len = usize::try_from(u32_at(s.data, 20).ok()?).ok()?;
    if len == 0 {
        return Some(Exact {
            plain: true,
            ..Exact::default()
        });
    }
    let xml = slice(s.data, 24, len.min(s.data.len().checked_sub(24)?)).ok()?;
    exact_of(xml)
}

/// The colours and the width in an `a:spPr` (ECMA-376 Part 1, §20.1.8.54 solidFill, §20.1.2.2.24
/// ln); `None` when it cannot be read.
fn exact_of(xml: &[u8]) -> Option<Exact> {
    let mut out = Exact::default();
    let mut r = XmlReader::new(xml, "spPr");
    let mut path: Vec<String> = Vec::new();
    // The theme colour being read, with its transforms.
    let mut color: Option<(String, Vec<(String, i32)>)> = None;
    let mut empty = true;
    loop {
        let (e, open) = match r.read().ok()? {
            Event::Start(e) => (e, true),
            Event::Empty(e) => (e, false),
            Event::End(e) => {
                path.pop();
                if e.local_name().as_ref() == "schemeClr" {
                    if let Some((name, mods)) = color.take() {
                        let c = ChartColor::SchemeMod(name, mods);
                        put(&path, c, &mut out);
                    }
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let name = e.local_name().as_ref().to_owned();
        empty &= path.is_empty();
        let value = |k: &[u8]| attr(&e, k);
        match name.as_str() {
            "ln" if path.len() == 1 => {
                let w = value(b"w").and_then(|w| w.trim().parse::<u32>().ok());
                out.width = w.filter(|w| *w <= 20_116_800);
            }
            "noFill" if path.len() == 1 => out.no_fill = true,
            "noFill" if path.len() == 2 && path[1] == "ln" => out.no_line = true,
            "srgbClr" => {
                let v = value(b"val").and_then(|v| u32::from_str_radix(v.trim(), 16).ok());
                if let Some(v) = v {
                    put(&path, ChartColor::Rgb(v & 0xFF_FFFF), &mut out);
                }
            }
            "schemeClr" => {
                let name = value(b"val").unwrap_or_default();
                if open {
                    color = Some((name, Vec::new()));
                } else {
                    put(&path, ChartColor::Scheme(name), &mut out);
                }
            }
            _ => {
                let v = value(b"val").and_then(|v| v.trim().parse::<i32>().ok());
                if let (Some((_, mods)), Some(v)) = (&mut color, v) {
                    if mods.len() < 16 {
                        mods.push((name.clone(), v));
                    }
                }
            }
        }
        if open {
            path.push(name);
        }
    }
    out.plain = empty;
    Some(out)
}

/// The colour `c` found inside the elements `path`: of the line, or of the fill (the last colour
/// of one that goes from colour to colour).
fn put(path: &[String], c: ChartColor, out: &mut Exact) {
    let c = match c {
        ChartColor::SchemeMod(name, mods) if mods.is_empty() => ChartColor::Scheme(name),
        c => c,
    };
    let names: Vec<&str> = path.iter().map(String::as_str).collect();
    match names.as_slice() {
        [_, "ln", "solidFill"] => out.line = Some(c),
        [_, "solidFill"] | [_, "gradFill", "gsLst", "gs"] => out.fill = Some(c),
        _ => {}
    }
}

/// A line. No line at all is one with neither a colour nor a width.
#[derive(Default)]
struct Stroke {
    color: Option<ChartColor>,
    width: Option<u32>,
    /// It is said that there is none.
    none: bool,
}

impl From<Exact> for Stroke {
    fn from(x: Exact) -> Stroke {
        Stroke {
            color: x.line,
            width: x.width,
            none: x.no_line,
        }
    }
}

/// LineFormat, unless the file has the exact one.
fn stroke(n: &Node<'_>) -> Stroke {
    if let Some(x) = exact(n, 0) {
        return x.into();
    }
    n.get(LINE_FORMAT).map(line_format).unwrap_or_default()
}

fn line_format(f: &Node<'_>) -> Stroke {
    // lns 5: no line.
    if f.word(4) == 5 {
        return Stroke {
            none: true,
            ..Stroke::default()
        };
    }
    let width = match i16_at(f.data, 6).unwrap_or(0) {
        -1 => 3175,
        1 => 19_050,
        2 => 28_575,
        _ => 9525,
    };
    Stroke {
        color: long_rgb(f.data, 0),
        width: Some(width),
        none: false,
    }
}

/// The colour an AreaFormat fills with; `None` for no fill. A GelFrame ([MS-ODRAW] §2.3.7.2
/// fillColor) has the colour that is not of the palette.
fn fill(n: &Node<'_>) -> Option<ChartColor> {
    if let Some(x) = exact(n, 0) {
        return x.fill;
    }
    let f = n.get(AREA_FORMAT)?;
    // fls 0: no fill.
    if f.word(8) == 0 {
        return None;
    }
    let gel = n.get(GEL_FRAME).and_then(|g| {
        let mut props = g.data.get(8..)?.chunks_exact(6);
        let p = props.find(|p| p[0] == 0x81 && p[1] == 0x01)?;
        // A colour of a palette or of the system is not one of its own.
        (p[5] & 0x19 == 0).then(|| long_rgb(p, 2))?
    });
    gel.or_else(|| long_rgb(f.data, 0))
}

/// Whether the fill of `n` is automatic, and whether there is none.
fn fill_said(n: &Node<'_>) -> (bool, bool) {
    if let Some(x) = exact(n, 0) {
        return (x.fill.is_none() && !x.no_fill, x.no_fill);
    }
    // fAuto, fls 0
    let f = n.get(AREA_FORMAT);
    (
        f.is_none_or(|f| f.word(10) & 1 != 0),
        f.is_some_and(|f| f.word(8) == 0),
    )
}

/// MarkerFormat.
fn marker(n: &Node<'_>) -> Option<Marker> {
    const NAMES: [&str; 10] = [
        "none", "square", "diamond", "triangle", "x", "star", "dash", "dash", "circle", "plus",
    ];
    // XmlTkSymbolFrt ([MS-XLS] §2.5.283): the shape goes by the place of the series.
    let told = n
        .all(CRT_ML_FRT)
        .find(|x| x.word(20) & 0xFF == 6 && x.word(22) == 0x22);
    if told.is_some_and(|x| x.word(24) == 0x2D) {
        return None;
    }
    let f = n.get(MARKER_FORMAT)?;
    // fAuto: the shape goes by the place of the series.
    if f.word(10) & 1 != 0 {
        return None;
    }
    let size = u32_at(f.data, 16).unwrap_or(100) / 20;
    let symbol = match f.word(8) {
        6 => "dot",
        k => NAMES.get(usize::from(k)).copied().unwrap_or("none"),
    };
    Some(Marker {
        size: (symbol != "none").then_some(size.clamp(2, 72)),
        symbol: symbol.to_owned(),
        outline: None,
    })
}

/// AttachedLabel.
fn labels(n: &Node<'_>) -> Option<DataLabels> {
    let flags = n.get(ATTACHED_LABEL)?.word(0);
    let on = |bit: u16| flags & bit != 0;
    let out = DataLabels {
        value: on(0x01),
        percent: on(0x02) || on(0x04),
        category: on(0x04) || on(0x10),
        series: on(0x40),
        ..DataLabels::default()
    };
    out.any().then_some(out)
}

fn trend(n: &Node<'_>) -> Trendline {
    let d = n.data;
    let kind = match (u8_at(d, 0).unwrap_or(0), u8_at(d, 1).unwrap_or(1)) {
        (0, 0 | 1) => "linear",
        (0, _) => "poly",
        (1, _) => "exp",
        (2, _) => "log",
        (3, _) => "power",
        _ => "movingAvg",
    };
    let number = |off| f64_at(d, off).ok().filter(|v| v.is_finite());
    let ahead = |off| number(off).filter(|v| *v > 0.0);
    Trendline {
        kind: kind.into(),
        order: u32::from(u8_at(d, 1).unwrap_or(2)).clamp(2, 255),
        disp_eq: u8_at(d, 10).unwrap_or(0) != 0,
        disp_r2: u8_at(d, 11).unwrap_or(0) != 0,
        name: None,
        forward: ahead(12),
        backward: ahead(20),
        intercept: number(2),
        ..Trendline::default()
    }
}

/// A series and the group it is drawn with.
struct Series {
    /// Nothing is said about how it looks.
    plain: bool,
    group: u16,
    data: ChartSeries,
}

/// The formats of a series (or a group of them) put on `out`. `line`: it is drawn as a line.
fn apply(f: &Node<'_>, line: bool, out: &mut ChartSeries) {
    if line {
        let s = stroke(f);
        out.line_w = s.width;
        out.no_line = s.none;
        out.line = s.color;
        out.marker = marker(f).or(out.marker.take());
    } else {
        out.fill = fill(f).or(out.fill.take());
        out.line = stroke(f).color;
    }
    if let Some(p) = f.get(PIE_FORMAT) {
        out.explosion = u32::from(p.word(0)).min(400);
    }
    if let Some(s) = f.get(SER_FMT) {
        out.smooth = s.word(0) & 1 != 0;
    }
}

/// The numbers a file keeps for the series `at`: Number records after the SIIndex of the values
/// ([MS-XLS] §2.4.257), a column for every series.
fn cached(root: &Node<'_>, at: usize) -> Vec<Option<f64>> {
    let mut out = Vec::new();
    let mut values = false;
    for n in &root.inner {
        match n.typ {
            SI_INDEX => values = n.word(0) == 1,
            NUMBER if values && usize::from(n.word(2)) == at => {
                let row = usize::from(n.word(0));
                if out.len() <= row {
                    out.resize(row + 1, None);
                }
                out[row] = f64_at(n.data, 6).ok().filter(|v| v.is_finite());
            }
            _ => {}
        }
    }
    out
}

/// Error bars ([MS-XLS] §2.4.250 SerAuxErrBar): one way each, put together with those of the other
/// way. `amounts`: the range and the values of custom ones. `false`: those of the other axis,
/// besides the ones the series has.
fn error_bars(
    n: &Node<'_>,
    amounts: (Option<String>, Vec<Option<f64>>),
    out: &mut Option<ErrorBars>,
) -> bool {
    let at = |k| u8_at(n.data, k).unwrap_or(0);
    let (way, source) = (at(0), at(1));
    let dir = (way <= 2).then(|| "x".to_owned());
    let plus = way % 2 == 1;
    let value_type = match source {
        1 => "percentage",
        3 => "stdDev",
        4 => "cust",
        5 => "stdErr",
        _ => "fixedVal",
    };
    let bars = out.get_or_insert_with(|| ErrorBars {
        kind: if plus { "plus" } else { "minus" }.into(),
        value_type: value_type.into(),
        // Those of cells and the standard error have no amount.
        value: (f64_at(n.data, 4).ok().filter(|_| source < 4)).unwrap_or(1.0),
        no_end_cap: at(2) == 0,
        dir: dir.clone(),
        ..ErrorBars::default()
    });
    if bars.dir != dir {
        return false;
    }
    if (bars.kind == "minus") == plus {
        bars.kind = "both".into();
    }
    if source == 4 {
        let (range, values) = amounts;
        if plus {
            (bars.plus_ref, bars.plus) = (range, values);
        } else {
            (bars.minus_ref, bars.minus) = (range, values);
        }
    }
    true
}

fn series(
    root: &Node<'_>,
    chart: &Node<'_>,
    groups: &[Group],
    ctx: &FormulaCtx,
    lost: &mut BTreeSet<Lost>,
) -> Vec<Series> {
    let mut out: Vec<Option<Series>> = Vec::new();
    for (at, n) in chart.all(SERIES).take(MAX_SERIES).enumerate() {
        // Trend lines and error bars are series that name the one they are for.
        if let Some(parent) = n.get(SER_PARENT) {
            let to = usize::from(parent.word(0)).checked_sub(1);
            let to = to.and_then(|k| out.get_mut(k)).and_then(Option::as_mut);
            let Some(s) = to else {
                out.push(None);
                continue;
            };
            if let Some(t) = n.get(SER_AUX_TREND) {
                s.data.trendlines.push(trend(t));
            } else if let Some(e) = n.get(SER_AUX_ERR_BAR) {
                let brai = n.all(BRAI).find(|b| u8_at(b.data, 0).is_ok_and(|v| v == 1));
                let amounts = (brai.and_then(|b| reference(b, ctx)), cached(root, at));
                if !error_bars(e, amounts, &mut s.data.err_bars) {
                    lost.insert(Lost::Charts);
                }
            }
            out.push(None);
            continue;
        }
        let group = n.get(SER_TO_CRT).map_or(0, |g| g.word(0));
        let kind = groups.iter().find(|g| g.index == group);
        let line = kind.is_some_and(Group::lines);
        let mut s = ChartSeries::default();
        for b in n.all(BRAI) {
            let to = match u8_at(b.data, 0) {
                Ok(0) => &mut s.name_ref,
                Ok(1) => &mut s.val_ref,
                Ok(2) => &mut s.cat_ref,
                Ok(3) => &mut s.size_ref,
                _ => continue,
            };
            *to = reference(b, ctx);
        }
        s.name = n.get(SERIES_TEXT).and_then(series_text);
        for f in n.all(DATA_FORMAT) {
            match usize::from(f.word(0)) {
                0xFFFF => {
                    apply(f, line, &mut s);
                    s.labels = labels(f);
                }
                at => {
                    s.point_fills.extend(fill(f).map(|c| (at, c)));
                    s.point_labels.extend(labels(f).map(|l| (at, l)));
                }
            }
        }
        // Older files say all the colours.
        let look = n.all(DATA_FORMAT).find(|f| f.word(0) == 0xFFFF);
        let plain = look.and_then(|f| exact(f, 0)).is_none_or(|x| x.plain);
        out.push(Some(Series {
            plain,
            group,
            data: s,
        }));
    }
    out.into_iter().flatten().collect()
}

/// A group of series drawn the same way.
struct Group {
    index: u16,
    plot: ChartPlot,
    gap: Option<u32>,
    /// Lines from the labels to what they are of (pies).
    leaders: bool,
}

impl Group {
    /// Its series are lines.
    fn lines(&self) -> bool {
        match self.plot.kind {
            ChartKind::Line | ChartKind::Scatter | ChartKind::Stock => true,
            ChartKind::Radar => self.plot.style.as_deref() != Some("filled"),
            _ => false,
        }
    }
}

/// ChartFormat: the kind of a group.
fn group(n: &Node<'_>, secondary: bool) -> Option<Group> {
    let flags_of = |t: u16, off: usize| n.get(t).map(|r| r.word(off));
    let stacking = |stacked: bool, full: bool, plain: &str| {
        Some(
            match (stacked, full) {
                (_, true) => "percentStacked",
                (true, _) => "stacked",
                _ => plain,
            }
            .to_owned(),
        )
    };
    let mut plot = ChartPlot {
        vary_colors: n.word(16) & 1 != 0,
        secondary,
        three_d: n.get(CHART_3D).is_some(),
        ..ChartPlot::default()
    };
    let mut gap = None;
    if let Some(bar) = n.get(BAR) {
        let f = bar.word(4);
        plot.kind = ChartKind::Bar;
        plot.bar_dir = Some(if f & 1 != 0 { "bar" } else { "col" }.into());
        plot.grouping = stacking(f & 2 != 0, f & 4 != 0, "clustered");
        // Kept the other way round: how far the bars are apart.
        let overlap = (-i32::from(i16_at(bar.data, 0).unwrap_or(0))).clamp(-100, 100);
        // Bars on top of one another cover each other whole, the others stand side by side.
        let usual = if f & 6 != 0 { 100 } else { 0 };
        plot.overlap = Some(overlap).filter(|v| *v != usual);
        gap = Some(u32::from(bar.word(2)).min(500));
    } else if let Some(f) = flags_of(LINE, 0) {
        plot.kind = ChartKind::Line;
        plot.grouping = stacking(f & 1 != 0, f & 2 != 0, "standard");
    } else if let Some(pie) = n.get(PIE) {
        let hole = u32::from(pie.word(2));
        plot.kind = if hole > 0 {
            ChartKind::Doughnut
        } else {
            ChartKind::Pie
        };
        plot.hole_size = (hole > 0).then_some(hole.clamp(1, 90));
    } else if let Some(f) = flags_of(AREA, 0) {
        plot.kind = ChartKind::Area;
        plot.grouping = stacking(f & 1 != 0, f & 2 != 0, "standard");
    } else if let Some(f) = flags_of(SCATTER, 4) {
        plot.kind = if f & 1 != 0 {
            ChartKind::Bubble
        } else {
            ChartKind::Scatter
        };
    } else if n.get(RADAR).is_some() {
        plot.kind = ChartKind::Radar;
        plot.style = Some("marker".into());
    } else if n.get(RADAR_AREA).is_some() {
        plot.kind = ChartKind::Radar;
        plot.style = Some("filled".into());
    } else if let Some(f) = flags_of(SURFACE, 0) {
        plot.kind = ChartKind::Surface;
        plot.flag = f & 1 == 0;
    } else {
        let b = n.get(BOP_POP)?;
        plot.kind = ChartKind::OfPie;
        let bar = u8_at(b.data, 0).ok()? == 2;
        plot.style = Some(if bar { "bar" } else { "pie" }.into());
    }
    for l in n.all(CHART_LINE) {
        match l.word(0) {
            0 => plot.drop_lines = true,
            1 => plot.hi_low_lines = true,
            _ => {}
        }
    }
    // Prices: lines without lines between the points, with their highs and lows joined.
    let bars = n.get(DROP_BAR).is_some();
    if plot.kind == ChartKind::Line && (bars || plot.hi_low_lines) {
        plot.kind = ChartKind::Stock;
        plot.flag = bars;
    }
    Some(Group {
        index: n.word(18),
        plot,
        gap,
        // fShowLdrLines
        leaders: n.get(PIE).is_some_and(|p| p.word(4) & 2 != 0),
    })
}

/// How an axis looks beside its scale.
struct Axis {
    options: AxisOptions,
    grid: Option<Stroke>,
    line: Option<Stroke>,
    date: bool,
}

fn axis(n: &Node<'_>) -> Axis {
    let mut o = AxisOptions::default();
    let tick = |v: u8| match v {
        0 => "none",
        1 => "in",
        2 => "out",
        _ => "cross",
    };
    // What is usual is not an option of its own.
    let option = |v: &str, usual: &str| (v != usual).then(|| v.to_owned());
    if let Some(v) = n.get(VALUE_RANGE) {
        let flags = v.word(40);
        let number = |bit: u16, off: usize| {
            let v = f64_at(v.data, off).ok().filter(|v| v.is_finite());
            v.filter(|_| flags & bit == 0)
        };
        // The scale of logarithms is kept as the powers.
        let log = flags & 0x20 != 0;
        let scale = |x: Option<f64>| if log { x.map(|x| 10f64.powf(x)) } else { x };
        o.log_base = log.then_some(10.0);
        o.min = scale(number(1, 0)).filter(|v| v.is_finite());
        o.max = scale(number(2, 8)).filter(|v| v.is_finite());
        o.major_unit = scale(number(4, 16)).filter(|v| *v > 0.0 && v.is_finite());
        o.minor_unit = scale(number(8, 24)).filter(|v| *v > 0.0 && v.is_finite());
        o.reverse = flags & 0x40 != 0;
    }
    if let Some(c) = n.get(CAT_SER_RANGE) {
        o.reverse = c.word(6) & 4 != 0;
    }
    if let Some(t) = n.get(TICK) {
        o.major_tick = option(tick(u8_at(t.data, 0).unwrap_or(2)), "out");
        o.minor_tick = option(tick(u8_at(t.data, 1).unwrap_or(0)), "none");
        let place = match u8_at(t.data, 2).unwrap_or(3) {
            0 => "none",
            1 => "low",
            2 => "high",
            _ => "nextTo",
        };
        o.label_pos = option(place, "nextTo");
    }
    let mut out = Axis {
        options: o,
        grid: None,
        line: None,
        date: n.get(AXC_EXT).is_some_and(|x| x.word(16) & 0x10 != 0),
    };
    // Each AxisLine says what the line after it is.
    let mut what = None;
    for r in &n.inner {
        if r.typ == AXIS_LINE {
            what = Some(r.word(0));
        } else if r.typ == LINE_FORMAT {
            let which = what.take();
            // The exact lines come later, named by the same numbers.
            let line = match which.and_then(|k| exact(n, k)) {
                Some(x) => x.into(),
                None => line_format(r),
            };
            match which {
                Some(0) => {
                    // Neither line nor marks nor labels: the axis is not shown.
                    let o = &mut out.options;
                    let bare = |v: &Option<String>| v.as_deref() == Some("none");
                    if r.word(4) == 5 && bare(&o.major_tick) && bare(&o.label_pos) {
                        o.deleted = true;
                        (o.major_tick, o.label_pos) = (None, None);
                    }
                    out.options.line = Some(!line.none || out.options.deleted);
                    out.line = Some(line);
                }
                // Gridlines without a line are none.
                Some(1) => out.grid = Some(line).filter(|l| !l.none),
                Some(2) => out.options.minor_grid = true,
                _ => {}
            }
        }
    }
    out
}

/// The side a legend is on: said outright (CrtLayout12 [MS-XLS] §2.4.66, or Legend), or else the
/// side it is nearest to. Its place is in 4000ths of the chart.
fn legend_side(n: &Node<'_>) -> &'static str {
    let layout = n.get(CRT_LAYOUT).map(|l| l.word(16) >> 1 & 0xF);
    let docked = u8_at(n.data, 16).ok().map(u16::from).filter(|k| *k < 5);
    match layout.or(docked) {
        Some(0) => return "b",
        Some(1) => return "tr",
        Some(2) => return "t",
        Some(3) => return "r",
        Some(4) => return "l",
        _ => {}
    }
    let at = |off| i64::from(u32_at(n.data, off).unwrap_or(0));
    let (x, y, w, h) = (at(0), at(4), at(8), at(12));
    let gaps = [(4000 - x - w, "r"), (4000 - y - h, "b"), (y, "t"), (x, "l")];
    gaps.iter().min_by_key(|g| g.0).map_or("r", |g| g.1)
}

/// Every part of the chart that says how it looks says "automatic", and one at least does.
fn unformatted(chart: &Node<'_>) -> bool {
    let mut parts: Vec<Option<Exact>> = Vec::new();
    parts.extend(chart.get(FRAME).map(|f| exact(f, 0)));
    for p in chart.all(AXIS_PARENT) {
        parts.extend(p.get(FRAME).map(|f| exact(f, 0)));
        // An axis that is not shown says nothing.
        for a in p.all(AXIS).filter(|a| a.get(SHAPE_PROPS).is_some()) {
            // The line and the gridlines; the others are walls and floors.
            for l in a.all(AXIS_LINE).filter(|l| l.word(0) < 2) {
                parts.push(exact(a, l.word(0)));
            }
        }
    }
    !parts.is_empty() && parts.iter().all(|p| p.as_ref().is_some_and(|p| p.plain))
}

/// The chart of the substream at `pos`.
pub(crate) fn read(
    stream: &[u8],
    pos: usize,
    font: FontOf<'_>,
    ctx: &FormulaCtx,
    lost: &mut BTreeSet<Lost>,
) -> Option<Chart> {
    let root = tree(stream, pos);
    let chart = root.get(CHART)?;
    let mut out = Chart::default();
    let mut groups: Vec<Group> = Vec::new();
    for parent in chart.all(AXIS_PARENT) {
        let secondary = parent.word(0) == 1;
        for f in parent.all(CHART_FORMAT) {
            groups.extend(group(f, secondary));
            if let Some(l) = f.get(LEGEND) {
                out.legend = Some(legend_side(l).into());
            }
            if let Some(v) = f.get(CHART_3D) {
                out.axes.view3d = Some(view(v));
            }
        }
        axes(parent, secondary, font, &mut out);
    }
    if groups.is_empty() {
        return None;
    }
    if let Some(l) = chart.get(LEGEND) {
        out.legend = Some(legend_side(l).into());
    }
    for t in chart.all(TEXT) {
        let of = t.get(OBJECT_LINK).map(|l| l.word(0));
        if of == Some(1) {
            out.title = title(t);
            // Its text is that of the series.
            out.auto_title = out.title.is_none();
            (out.format.title_size, out.format.title_bold) = text_look(t, font);
            // Titles written out name a font of the workbook.
            out.format.title_plain = out.title.is_some().then_some(false);
        }
    }
    if let Some(f) = chart.get(FRAME) {
        out.format.chart_fill = fill(f);
        out.format.chart_no_fill = fill_said(f).1;
        let line = stroke(f);
        out.format.chart_line = line.color;
        out.format.chart_no_line = line.none;
    }
    out.format.classic = unformatted(chart);
    // Automatic lines and titles are those of the current version (black-box: the desktop
    // reference draws them in grey, and saves these charts with `c14:style` 102).
    out.format.tinted = true;
    out.format.style = Some(2);
    let gap = groups.iter().find_map(|g| g.gap);
    out.format.gap_width = gap.filter(|g| *g != 150);
    for s in series(&root, chart, &groups, ctx, lost) {
        let at = groups.iter().position(|g| g.index == s.group).unwrap_or(0);
        let (plain, mut s) = (s.plain, s.data);
        let kind = &groups[at].plot.kind;
        let pie = matches!(
            kind,
            ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie
        );
        if matches!(
            kind,
            ChartKind::Line | ChartKind::Scatter | ChartKind::Radar
        ) {
            // The one of its place in the chart.
            s.marker.get_or_insert_with(|| Marker {
                symbol: "auto".into(),
                size: None,
                outline: None,
            });
        }
        let bare = s.fill.is_none() && s.line.is_none();
        out.format.auto_series |= pie || bare && (plain || *kind == ChartKind::Scatter);
        let points = s.point_labels.iter_mut().map(|l| &mut l.1);
        for l in s.labels.iter_mut().chain(points) {
            // On unless it is said that there are none.
            l.leader_lines = (!groups[at].leaders).then_some(false);
        }
        groups[at].plot.series.push(s);
    }
    // How the lines of the first group look is that of the chart, too.
    let first = groups.iter().find(|g| !g.plot.series.is_empty());
    if let Some(s) = first.filter(|g| g.lines()).map(|g| &g.plot.series[0]) {
        out.format.line_w = s.line_w;
        let own = |m: &Marker| m.symbol != "none" && m.symbol != "auto";
        out.format.markers = s.marker.as_ref().is_some_and(own);
    }
    out.plots = groups.into_iter().map(|g| g.plot).collect();
    out.plots.retain(|p| !p.series.is_empty());
    // Where the chart's text has a look its titles take it anyway.
    if out.format.has_text_look() {
        out.format.title_plain = None;
        for a in [&mut out.axes.cat, &mut out.axes.val, &mut out.axes.val2] {
            a.title_plain = None;
        }
    }
    (!out.plots.is_empty()).then_some(out)
}

/// Axes, their titles and the plot area.
fn axes(parent: &Node<'_>, secondary: bool, font: FontOf<'_>, out: &mut Chart) {
    for n in parent.all(AXIS) {
        let a = axis(n);
        match (n.word(0), secondary) {
            (0, false) => {
                out.format.cat_grid = a.grid.is_some();
                out.axes.date = a.date;
                out.axes.cat = a.options;
            }
            (1, false) => {
                out.format.hide_val_grid = a.grid.is_none();
                out.format.grid_w = a.grid.as_ref().and_then(|g| g.width);
                out.format.grid_color = a.grid.and_then(|g| g.color);
                out.format.axis_line = a.line.and_then(|l| l.color);
                let mut o = a.options;
                out.axes.min = o.min.take();
                out.axes.max = o.max.take();
                out.axes.log_base = o.log_base.take();
                out.axes.val = o;
            }
            (1, true) => out.axes.val2 = a.options,
            _ => {}
        }
    }
    for t in parent.all(TEXT) {
        let of = t.get(OBJECT_LINK).map(|l| l.word(0));
        let axis = match (of, secondary) {
            (Some(2), false) => {
                out.y_title = title(t);
                &mut out.axes.val
            }
            (Some(2), true) => {
                out.axes.val2.title = title(t);
                &mut out.axes.val2
            }
            (Some(3), false) => {
                out.x_title = title(t);
                &mut out.axes.cat
            }
            _ => continue,
        };
        (axis.title_size, axis.title_bold) = text_look(t, font);
        axis.title_plain = Some(false);
    }
    // The frame after PlotArea is that of the plot.
    let plot = parent.inner.iter().skip_while(|n| n.typ != PLOT_AREA);
    let frame = plot.skip(1).find(|n| n.typ == FRAME);
    out.format.plot_fill = frame.and_then(fill);
    out.format.plot_auto = frame.is_none_or(|f| fill_said(f).0);
    if parent.get(AXIS).is_none() {
        return;
    }
    // The values cross between the categories, or in the middle of one (fBetween).
    let cats = parent.all(AXIS).find_map(|n| n.get(CAT_SER_RANGE));
    let mid = cats.is_none_or(|c| c.word(6) & 1 == 0);
    if secondary {
        out.axes.val2.cross_mid = mid;
    } else {
        out.axes.val.cross_mid = mid;
        out.axes.cat.cross_mid = cats.is_none();
    }
}

/// Chart3d.
fn view(n: &Node<'_>) -> View3D {
    let flags = n.word(12);
    View3D {
        rot_x: i32::from(i16_at(n.data, 2).unwrap_or(15)).clamp(-90, 90),
        rot_y: u32::from(n.word(0)).min(360),
        depth_percent: u32::from(n.word(8)).clamp(20, 2000),
        h_percent: (flags & 4 == 0).then(|| u32::from(n.word(6)).clamp(5, 500)),
        r_ang_ax: flags & 1 == 0,
        ..View3D::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        #[test]
        fn random_charts_never_panic(
            recs in proptest::collection::vec(
                (0usize..36, proptest::collection::vec(proptest::num::u8::ANY, 0..48)), 0..120)
        ) {
            const TYPES: [u16; 36] = [
                CHART, SERIES, DATA_FORMAT, LINE_FORMAT, MARKER_FORMAT, AREA_FORMAT, PIE_FORMAT,
                ATTACHED_LABEL, SERIES_TEXT, CHART_FORMAT, LEGEND, BAR, LINE, PIE, AREA, SCATTER,
                CHART_LINE, AXIS, TICK, VALUE_RANGE, CAT_SER_RANGE, AXIS_LINE, TEXT, OBJECT_LINK,
                FRAME, BEGIN, END, PLOT_AREA, CHART_3D, AXIS_PARENT, SER_TO_CRT, SER_PARENT,
                SER_AUX_TREND, BRAI, GEL_FRAME, BEGIN,
            ];
            let mut s = crate::xls::tests::rec(BOF, &[0; 16]);
            s.extend(crate::xls::tests::rec(CHART, &[0; 16]));
            s.extend(crate::xls::tests::rec(BEGIN, &[]));
            for (t, d) in recs {
                s.extend(crate::xls::tests::rec(TYPES[t], &d));
            }
            let _ = read(&s, 0, &|_| None, &FormulaCtx::default(), &mut BTreeSet::new());
        }
    }
}
