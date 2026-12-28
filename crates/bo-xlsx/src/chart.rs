//! Read-only chart summary: worksheet → drawing (ECMA-376 Part 1, §20.5
//! SpreadsheetML Drawing) → chart part (§21.2 DrawingML Charts, `c:chartSpace`).
//!
//! Drawing and chart parts are **not** consumed: they stay opaque package parts and
//! are written back byte-for-byte. The [`Chart`] values produced here only feed
//! rendering. Parse failures are tolerated (the chart is simply not summarized).

use crate::xml::{attrs, lname};
use bo_model::sheet::{
    CellRef, Chart, ChartAnchor, ChartKind, ChartPlot, ChartSeries, RawAttr, SheetDiagram,
};
use bo_opc::xml::{unescape, XmlReader};
use bo_opc::{resolve_target, Package, Relationship, TargetMode};
use quick_xml::events::Event;

/// Maximum number of elements kept in a mini DOM (defence against huge parts).
const MAX_NODES: usize = 200_000;
/// Most places a chart keeps after its last cached point: `ptCount` counts the empty ones too,
/// a million of them for a series that is a whole column.
const MAX_BLANK_TAIL: usize = 4096;

/// Places of a cache that declares `declared` points and whose last one is number `last - 1`.
pub(crate) fn point_count(declared: usize, last: usize) -> usize {
    if declared > last.saturating_add(MAX_BLANK_TAIL) {
        last
    } else {
        declared
    }
}

/// A tiny element tree (local names only), enough for chart summaries.
#[derive(Debug, Default)]
pub(crate) struct Node {
    pub(crate) name: String,
    pub(crate) attrs: Vec<RawAttr>,
    pub(crate) children: Vec<Node>,
    pub(crate) text: String,
}

impl Node {
    pub(crate) fn child(&self, name: &str) -> Option<&Node> {
        self.children.iter().find(|c| c.name == name)
    }

    pub(crate) fn path(&self, names: &[&str]) -> Option<&Node> {
        names.iter().try_fold(self, |n, name| n.child(name))
    }

    pub(crate) fn attr(&self, local: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.rsplit_once(':').map_or(k.as_str(), |(_, l)| l) == local)
            .map(|(_, v)| v.as_str())
    }

    /// `val` attribute of child `name` (the common `<c:x val="…"/>` pattern).
    pub(crate) fn val_of(&self, name: &str) -> Option<String> {
        self.child(name)
            .and_then(|c| c.attr("val"))
            .map(str::to_owned)
    }

    pub(crate) fn descendants<'a>(&'a self, name: &str, out: &mut Vec<&'a Node>) {
        for c in &self.children {
            if c.name == name {
                out.push(c);
            }
            c.descendants(name, out);
        }
    }

    /// Concatenated text of all descendants named `name` (e.g. `a:t` runs).
    fn texts(&self, name: &str) -> String {
        let mut v = Vec::new();
        self.descendants(name, &mut v);
        v.iter().map(|n| n.text.as_str()).collect()
    }
}

/// Parse a part into a [`Node`] tree. Depth is bounded by [`XmlReader`].
pub(crate) fn parse_dom(data: &[u8], part: &str) -> Option<Node> {
    let mut r = XmlReader::new(data, part);
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut count = 0usize;
    loop {
        match r.read().ok()? {
            Event::Start(e) => {
                count += 1;
                if count > MAX_NODES {
                    return None;
                }
                stack.push(Node {
                    name: lname(&e),
                    attrs: attrs(&e),
                    ..Node::default()
                });
            }
            Event::Empty(e) => {
                count += 1;
                if count > MAX_NODES {
                    return None;
                }
                let n = Node {
                    name: lname(&e),
                    attrs: attrs(&e),
                    ..Node::default()
                };
                stack.last_mut()?.children.push(n);
            }
            Event::End(_) => {
                let n = stack.pop()?;
                stack.last_mut()?.children.push(n);
            }
            Event::Text(t) => {
                if let Some(n) = stack.last_mut() {
                    n.text.push_str(&unescape(&t));
                }
            }
            Event::GeneralRef(g) => {
                if let Some(n) = stack.last_mut() {
                    let t: &str = &g;
                    n.text.push_str(&unescape(&format!("&{t};")));
                }
            }
            Event::CData(c) => {
                if let Some(n) = stack.last_mut() {
                    n.text.push_str(&c);
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    let mut doc = stack.pop()?;
    doc.children.pop()
}

/// Charts of a worksheet, following its `drawing` relationships.
pub(crate) fn read_charts(pkg: &Package, sheet_part: &str, rels: &[Relationship]) -> Vec<Chart> {
    let mut charts = Vec::new();
    for rel in rels {
        if rel.mode != TargetMode::Internal || !rel.rel_type.ends_with("/drawing") {
            continue;
        }
        let drawing = resolve_target(sheet_part, &rel.target);
        let Some(p) = pkg.part(&drawing) else {
            continue;
        };
        let Some(dom) = parse_dom(&p.data, &drawing) else {
            continue;
        };
        let drels = pkg.relationships(&drawing).unwrap_or_default();
        for anchor in &dom.children {
            // §20.5.2.33 twoCellAnchor, §20.5.2.24 oneCellAnchor, §20.5.2.1 absoluteAnchor
            let from = anchor.child("from").map(anchor_cell).unwrap_or_default();
            let to = anchor.child("to").map(anchor_cell);
            let offset = |n: &str| anchor.child(n).map(anchor_offset).unwrap_or_default();
            let (from_off, to_off) = (offset("from"), offset("to"));
            let kind = match anchor.name.as_str() {
                "oneCellAnchor" => ChartAnchor::OneCell,
                "absoluteAnchor" => ChartAnchor::Absolute,
                _ => ChartAnchor::TwoCell,
            };
            let emu = |n: &Node, a: &str, b: &str| {
                let v = |k: &str| n.attr(k).and_then(|v| v.trim().parse::<i64>().ok());
                Some((v(a)?, v(b)?))
            };
            // §20.5.2.25 pos, §20.5.2.14 ext (EMU).
            let pos = anchor.child("pos").and_then(|p| emu(p, "x", "y"));
            let ext = anchor.child("ext").and_then(|e| emu(e, "cx", "cy"));
            let mut refs = Vec::new();
            anchor.descendants("chart", &mut refs);
            let mut props = Vec::new();
            if refs.len() == 1 {
                anchor.descendants("cNvPr", &mut props);
            }
            let descr = (props.first().and_then(|p| p.attr("descr")))
                .filter(|d| !d.is_empty())
                .map(str::to_owned);
            let mut frames = Vec::new();
            if refs.len() == 1 {
                anchor.descendants("graphicFrame", &mut frames);
            }
            let macro_name = (frames.first().and_then(|f| f.attr("macro")))
                .filter(|m| !m.is_empty())
                .map(str::to_owned);
            for c in refs {
                let Some(id) = c.attr("id") else { continue };
                let Some(crel) = drels.iter().find(|r| r.id == id) else {
                    continue;
                };
                let part = resolve_target(&drawing, &crel.target);
                if let Some(cp) = pkg.part(&part) {
                    let rels = || pkg.relationships(&part).unwrap_or_default();
                    let get = |n: &str| pkg.part(n).map(|p| p.data.as_slice());
                    let read = crate::chart_write::parse_styled_chart(&cp.data, &part, rels, get);
                    if let Some(mut chart) = read {
                        chart.from = from;
                        chart.to = to;
                        (chart.from_off, chart.to_off) = (from_off, to_off);
                        chart.anchor = kind;
                        chart.descr.clone_from(&descr);
                        chart.macro_name.clone_from(&macro_name);
                        if kind != ChartAnchor::TwoCell {
                            chart.pos = pos;
                            chart.ext = ext;
                        }
                        charts.push(chart);
                    }
                }
            }
        }
    }
    charts
}

/// SmartArt frames of a worksheet's drawings (§20.5.2.16 `xdr:graphicFrame`
/// whose `a:graphicData` holds `dgm:relIds`, §21.4.2.6), resolved to their
/// drawing fallback part: data part (`r:dm`) → `dsp:dataModelExt@relId`
/// ([MS-ODRAWXML]), a relationship of the sheet drawing part.
pub(crate) fn read_diagrams(
    pkg: &Package,
    sheet_part: &str,
    rels: &[Relationship],
) -> Vec<SheetDiagram> {
    const URI_DIAGRAM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
    let mut out = Vec::new();
    for rel in rels {
        if rel.mode != TargetMode::Internal || !rel.rel_type.ends_with("/drawing") {
            continue;
        }
        let drawing = resolve_target(sheet_part, &rel.target);
        let Some(dom) = pkg
            .part(&drawing)
            .and_then(|p| parse_dom(&p.data, &drawing))
        else {
            continue;
        };
        let drels = pkg.relationships(&drawing).unwrap_or_default();
        let target = |id: &str| {
            drels
                .iter()
                .find(|r| r.id == id && r.mode == TargetMode::Internal)
                .map(|r| resolve_target(&drawing, &r.target))
        };
        for anchor in &dom.children {
            let Some(frame) = anchor.child("graphicFrame") else {
                continue;
            };
            let Some(gd) = frame.path(&["graphic", "graphicData"]) else {
                continue;
            };
            if gd.attr("uri") != Some(URI_DIAGRAM) {
                continue;
            }
            // §21.4.2.6 relIds: r:dm, r:lo, r:qs, r:cs.
            let rel_ids = gd.child("relIds");
            let rel_dm = rel_ids.and_then(|r| r.attr("dm")).unwrap_or_default();
            let Some(data_part) = target(rel_dm) else {
                continue;
            };
            let named = |a: &str| {
                rel_ids
                    .and_then(|r| r.attr(a))
                    .and_then(target)
                    .unwrap_or_default()
            };
            let data = pkg
                .part(&data_part)
                .and_then(|p| parse_dom(&p.data, &data_part));
            let mut ext = Vec::new();
            if let Some(d) = &data {
                d.descendants("dataModelExt", &mut ext);
            }
            // The drawing part, or the data model itself (laid out when drawn) when there is none.
            let Some(part) = ext
                .first()
                .and_then(|e| e.attr("relId"))
                .and_then(target)
                .filter(|p| pkg.part(p).is_some())
                .or_else(|| data.is_some().then(|| data_part.clone()))
            else {
                continue;
            };
            out.push(SheetDiagram {
                z: None,
                from: anchor.child("from").map(anchor_cell).unwrap_or_default(),
                to: anchor.child("to").map(anchor_cell),
                part,
                name: frame
                    .path(&["nvGraphicFramePr", "cNvPr"])
                    .and_then(|c| c.attr("name"))
                    .unwrap_or_default()
                    .to_owned(),
                layout: named("lo"),
                style: named("qs"),
                colors: named("cs"),
                rel_dm: rel_dm.to_owned(),
                data: data_part,
                xml: None,
                moved: false,
            });
        }
    }
    out
}

/// §20.5.2.15 from / §20.5.2.32 to (`xdr:col`, `xdr:row`, zero-based).
pub(crate) fn anchor_cell(n: &Node) -> CellRef {
    let num = |name: &str| {
        n.child(name)
            .and_then(|c| c.text.trim().parse::<u32>().ok())
            .unwrap_or(0)
    };
    CellRef::new(num("row"), num("col"))
}

/// `xdr:colOff`, `xdr:rowOff` of a marker, EMU.
pub(crate) fn anchor_offset(n: &Node) -> (i64, i64) {
    let num = |name: &str| {
        n.child(name)
            .and_then(|c| c.text.trim().parse::<i64>().ok())
            .unwrap_or(0)
            .max(0)
    };
    (num("colOff"), num("rowOff"))
}

/// Parse a `c:chartSpace` part (§21.2.2.29).
pub(crate) fn parse_chart_space(data: &[u8], part: &str) -> Option<Chart> {
    let dom = parse_dom(data, part)?;
    if dom.name != "chartSpace" {
        return None;
    }
    // [MS-ODRAWXML] 2.24 chartex: data in cx:chartData.
    if dom.child("chartData").is_some() {
        return crate::chartex::parse_chartex(&dom, data, part);
    }
    let chart = dom.child("chart")?;
    let mut out = Chart {
        part: part.to_owned(),
        ..Chart::default()
    };
    // §21.2.2.210 title: rich text or a cell reference with cached text.
    let deleted = flag(chart, "autoTitleDeleted");
    if let Some(t) = chart.child("title") {
        let rich = t.path(&["tx", "rich"]).map(|r| r.texts("t"));
        let cached = t.path(&["tx", "strRef"]).map(|s| s.texts("v"));
        out.title = rich.or(cached).filter(|s| !s.is_empty());
        // No text of its own: an automatic title (series name / default text), the default text
        // alone when the automatic title is deleted (measured).
        if t.child("tx").is_none() {
            out.auto_title = !deleted;
            out.title = deleted.then(|| "Chart Title".to_owned());
        }
        // overlay.
        out.title_overlay = flag(t, "overlay");
    }
    // §21.2.2.140 plotArea
    if let Some(pa) = chart.child("plotArea") {
        for g in pa.children.iter().filter(|c| c.name.ends_with("Chart")) {
            out.plots.push(parse_plot(g));
        }
        // §21.2.2.25 catAx / §21.2.2.226 valAx / §21.2.2.39 dateAx: the axes of the first group
        // are the primary pair; a group on another value axis is on the secondary one.
        let title_of = |ax: &Node| {
            ax.child("title")
                .and_then(|t| t.path(&["tx", "rich"]).map(|r| r.texts("t")))
                .filter(|s| !s.is_empty())
        };
        let horizontal = out
            .plots
            .first()
            .is_some_and(|p| p.bar_dir.as_deref() == Some("bar"));
        let axes: Vec<&Node> = pa
            .children
            .iter()
            .filter(|c| matches!(c.name.as_str(), "catAx" | "valAx" | "dateAx"))
            .collect();
        let groups: Vec<&Node> = pa
            .children
            .iter()
            .filter(|c| c.name.ends_with("Chart"))
            .collect();
        // (category-like axis, value axis) of a group by its §21.2.2.9 axId references.
        let pair_of = |g: &Node| -> (Option<&Node>, Option<&Node>) {
            let own: Vec<&Node> = g
                .children
                .iter()
                .filter(|c| c.name == "axId")
                .filter_map(|c| c.attr("val"))
                .filter_map(|id| {
                    axes.iter()
                        .copied()
                        .find(|a| a.val_of("axId").as_deref() == Some(id))
                })
                .collect();
            let cat = own
                .iter()
                .copied()
                .find(|a| a.name != "valAx")
                .or_else(|| own.first().copied().filter(|_| own.len() >= 2));
            let val = own
                .iter()
                .copied()
                .find(|a| a.name == "valAx" && !cat.is_some_and(|c| std::ptr::eq(c, *a)));
            (cat, val)
        };
        let pairs: Vec<(Option<&Node>, Option<&Node>)> =
            groups.iter().map(|g| pair_of(g)).collect();
        let (mut cat, mut val) = pairs
            .iter()
            .copied()
            .find(|(_, v)| v.is_some())
            .unwrap_or((None, None));
        if val.is_none() {
            // Axes not referenced by the groups: the first category-like axis and the first value
            // axis beside it (two value axes: X then Y).
            let vals: Vec<&Node> = axes.iter().copied().filter(|a| a.name == "valAx").collect();
            cat = axes
                .iter()
                .copied()
                .find(|a| a.name != "valAx")
                .or_else(|| vals.first().copied().filter(|_| vals.len() >= 2));
            val = vals
                .iter()
                .copied()
                .find(|a| !cat.is_some_and(|c| std::ptr::eq(c, *a)));
        }
        let mut val2 = None;
        if let Some(first) = val {
            for (p, (_, v)) in out.plots.iter_mut().zip(&pairs) {
                if let Some(v) = v.filter(|v| !std::ptr::eq(*v, first)) {
                    p.secondary = true;
                    val2 = val2.or(Some(v));
                }
            }
        }
        let text_look = crate::chart_format::read_format(&dom, chart);
        // The text of an axis title (§21.1.2.3.9 rPr / §21.1.2.3.2 defRPr `sz`, `b`).
        let title_text = |ax: Option<&Node>, o: &mut bo_model::sheet::AxisOptions| {
            if let Some(t) = ax.and_then(|a| a.child("title")) {
                (o.title_size, o.title_bold) = crate::chart_format::axis_title_text(t, &dom);
                o.title_plain = crate::chart_format::plain_text(t, &text_look);
            }
        };
        let cat_title = cat.and_then(title_of);
        let val_title = val.and_then(title_of);
        (out.x_title, out.y_title) = if horizontal {
            (val_title, cat_title)
        } else {
            (cat_title, val_title)
        };
        if let Some(v) = val {
            let mut o = axis_options(v);
            // The primary value axis keeps its scale in the chart's own fields.
            out.axes.log_base = o.log_base.take();
            out.axes.min = o.min.take();
            out.axes.max = o.max.take();
            out.axes.val = o;
            title_text(val, &mut out.axes.val);
        }
        if let Some(c) = cat {
            out.axes.cat = axis_options(c);
            title_text(cat, &mut out.axes.cat);
        }
        // §21.2.2.71 formatCode of the categories, the same for every series.
        out.axes.cat.source_fmt = groups
            .iter()
            .flat_map(|g| g.children.iter().filter(|c| c.name == "ser"))
            .find_map(|s| s.child("cat"))
            .and_then(|c| {
                c.child("numRef")
                    .and_then(|r| r.child("numCache"))
                    .or_else(|| c.child("numLit"))
            })
            .and_then(|c| c.child("formatCode"))
            .map(|f| f.text.trim().to_owned())
            .filter(|f| !f.is_empty() && !f.eq_ignore_ascii_case("general"));
        if let Some(v) = val2 {
            out.axes.val2 = axis_options(v);
            out.axes.val2.title = title_of(v);
            title_text(val2, &mut out.axes.val2);
            // A secondary value axis crosses at the maximum unless told otherwise.
            out.axes.val2.crosses = v.val_of("crosses").filter(|c| c != "max");
        }
        out.axes.date = axes.iter().any(|a| a.name == "dateAx");
        // §21.2.2.54 dTable (showKeys).
        if let Some(t) = pa.child("dTable") {
            out.axes.data_table = true;
            out.axes.table_no_keys = t
                .val_of("showKeys")
                .is_some_and(|v| v == "0" || v == "false");
        }
    }
    // §21.2.2.228 view3D, kept for 3-D chart groups.
    if out.plots.iter().any(|p| p.three_d) {
        let v = chart.child("view3D");
        let int = |name: &str| {
            v.and_then(|v| v.val_of(name))
                .and_then(|x| x.trim().parse::<i64>().ok())
        };
        let d = bo_model::sheet::View3D::default();
        out.axes.view3d = Some(bo_model::sheet::View3D {
            rot_x: int("rotX").map_or(d.rot_x, |x| x.clamp(-90, 90) as i32),
            rot_y: int("rotY").map_or(d.rot_y, |x| x.clamp(0, 360) as u32),
            depth_percent: int("depthPercent")
                .map_or(d.depth_percent, |x| x.clamp(20, 2000) as u32),
            h_percent: int("hPercent").map(|x| x.clamp(5, 500) as u32),
            r_ang_ax: v.and_then(|v| v.child("rAngAx")).map_or(d.r_ang_ax, |c| {
                c.attr("val").is_none_or(|x| x == "1" || x == "true")
            }),
            perspective: int("perspective").map_or(d.perspective, |x| x.clamp(0, 240) as u32),
        });
    }
    // Shape and text properties of the chart's elements (CORE-CHART-007).
    // Without a title element, `autoTitleDeleted` 0 shows the name of an only series (measured: not
    // when it has no name, nor with more series).
    if chart.child("title").is_none() && !deleted {
        let mut all = out.plots.iter().flat_map(|p| &p.series);
        out.auto_title = all.next().is_some_and(|s| {
            s.name.as_deref().is_some_and(|n| !n.trim().is_empty()) && all.next().is_none()
        });
    }
    out.format = crate::chart_format::read_format(&dom, chart);
    let title = chart.child("title");
    out.format.title_plain = title.and_then(|t| crate::chart_format::plain_text(t, &out.format));
    if chart.child("title").is_none() && out.auto_title {
        crate::chart_format::automatic_title(&mut out.format, &dom);
    }
    let plain = |p: &ChartPlot, g: &Node| {
        let pie = matches!(
            p.kind,
            ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie
        );
        let mut ser = g.children.iter().filter(|c| c.name == "ser");
        match p.kind {
            // The slice that stands for the second plot is one more.
            ChartKind::OfPie => (p.series.iter()).any(|s| s.point_fills.len() < s.values.len() + 1),
            _ if pie => (p.series.iter()).any(|s| s.point_fills.len() < s.values.len()),
            ChartKind::Scatter => (p.series.iter()).any(|s| s.fill.is_none() && s.line.is_none()),
            _ => ser.any(|s| s.child("spPr").is_none()),
        }
    };
    let groups = chart.child("plotArea").map(|pa| pa.children.iter());
    let groups = groups.into_iter().flatten();
    let groups: Vec<&Node> = groups.filter(|c| c.name.ends_with("Chart")).collect();
    out.format.auto_series = (out.plots.iter().zip(&groups)).any(|(p, g)| plain(p, g));
    crate::chart_fx::read_looks(&mut out, &dom, chart, &groups);
    normalise(&mut out);
    // No values beside a surface seen from above: as it is written.
    let above = |p: &ChartPlot| crate::chart_write::seen_from_above(p);
    if out.plots.first().is_some_and(above) && out.axes.val.label_pos.as_deref() == Some("none") {
        out.axes.val.label_pos = None;
    }
    // §21.2.2.93 legend
    if let Some(l) = chart.child("legend") {
        out.legend = Some(l.val_of("legendPos").unwrap_or_else(|| "r".into()));
        out.legend_overlay = flag(l, "overlay");
    }
    // §21.2.2.142 pivotSource (pivot charts) and the c14:pivotOptions field buttons.
    if let Some(ps) = dom.child("pivotSource") {
        out.pivot_source = ps
            .child("name")
            .map(|n| n.text.trim().to_owned())
            .filter(|n| !n.is_empty());
        out.pivot_fmt_id = ps
            .val_of("fmtId")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        let mut opts = Vec::new();
        dom.descendants("pivotOptions", &mut opts);
        out.pivot_buttons = opts.first().is_some_and(|o| {
            o.children
                .iter()
                .any(|c| c.attr("val").is_none_or(|v| v == "1" || v == "true"))
        });
    }
    Some(out)
}

/// The CT_Boolean child `name` (§21.2.2: `val` defaults to true). The reference apps take a missing
/// element for true as well: read from the object models of all three with `varyColors`, `delete`,
/// `overlay`, `roundedCorners`, `autoTitleDeleted` and the switches of data labels left out, without
/// `val`, 0 and 1.
pub(crate) fn flag(n: &Node, name: &str) -> bool {
    n.val_of(name).is_none_or(|v| v == "1" || v == "true")
}

fn num_of(n: &Node, name: &str) -> Option<f64> {
    n.val_of(name)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

/// The options of an axis element (§21.2.2.25 catAx, §21.2.2.226 valAx, §21.2.2.39 dateAx).
/// Values the writer emits for "automatic" (major ticks outside, no minor ticks, labels next to
/// the axis, crossing at zero, a base unit of days) are read back as `None`.
fn axis_options(ax: &Node) -> bo_model::sheet::AxisOptions {
    let mut o = bo_model::sheet::AxisOptions::default();
    // §21.2.2.160 scaling: logBase, orientation, max, min.
    if let Some(sc) = ax.child("scaling") {
        o.log_base = num_of(sc, "logBase");
        o.min = num_of(sc, "min");
        o.max = num_of(sc, "max");
        o.reverse = sc.val_of("orientation").as_deref() == Some("maxMin");
    }
    o.deleted = flag(ax, "delete");
    o.minor_grid = ax.child("minorGridlines").is_some();
    // numFmt: a format of its own when it is not linked to the source cells.
    o.num_fmt = ax
        .child("numFmt")
        .filter(|n| {
            !n.attr("sourceLinked")
                .is_some_and(|v| v == "1" || v == "true")
        })
        .and_then(|n| n.attr("formatCode"))
        .map(str::to_owned);
    let pick = |name: &str, auto: &str| ax.val_of(name).filter(|v| v != auto);
    // §21.2.2.100 majorTickMark, §21.2.2.108 minorTickMark: `cross` without the element, as
    // ST_TickMark's default and as the reference draws it.
    let tick = |name: &str, auto: &str| {
        let v = ax.val_of(name).unwrap_or_else(|| "cross".into());
        (v != auto).then_some(v)
    };
    o.major_tick = tick("majorTickMark", "out");
    o.minor_tick = tick("minorTickMark", "none");
    // The axis' own line (spPr/a:ln, §20.1.2.2.24); see [`normalise_lines`].
    let hidden = ax.child("spPr").is_some_and(crate::chart_format::no_line);
    o.line = Some(!hidden);
    o.color = ax.child("spPr").and_then(crate::chart_format::line_color);
    o.cross_mid = ax.val_of("crossBetween").as_deref() == Some("midCat");
    o.label_pos = pick("tickLblPos", "nextTo");
    // §21.2.2.33 crosses / crossesAt.
    o.crosses = pick("crosses", "autoZero");
    o.crosses_at = num_of(ax, "crossesAt");
    o.major_unit = num_of(ax, "majorUnit");
    o.minor_unit = num_of(ax, "minorUnit");
    // dispUnits: builtInUnit, dispUnitsLbl.
    if let Some(d) = ax.child("dispUnits") {
        o.disp_unit = d.val_of("builtInUnit");
        o.disp_unit_label = d.child("dispUnitsLbl").is_some();
    }
    o.base_unit = pick("baseTimeUnit", "days");
    o
}

/// Keeps `AxisOptions::line` only where it differs from what the format implies.
fn normalise_lines(c: &mut Chart) {
    let scatter = |p: &ChartPlot| matches!(p.kind, ChartKind::Scatter | ChartKind::Bubble);
    let implied = c.format.axis_line.is_none() || c.plots.iter().all(scatter);
    let main = c.format.axis_line.clone();
    let a = &mut c.axes;
    a.cat.line = a.cat.line.filter(|l| !*l);
    a.cat.color = None;
    for o in [&mut a.val, &mut a.val2] {
        // The line of a value axis where it is not that of the categories.
        o.auto_line = main.is_some() && o.color.is_none() && o.line == Some(true);
        o.color = o.color.take().filter(|c| Some(c) != main.as_ref());
        o.line = o.line.filter(|l| *l != implied);
    }
}

/// Keeps what the writer derives from the chart format only where it differs from it.
pub fn normalise(c: &mut Chart) {
    normalise_lines(c);
    normalise_series(c);
}

/// Series options the writer derives from the chart format (line width, markers) are kept on a
/// series only where they differ from it.
fn normalise_series(c: &mut Chart) {
    let fmt = &c.format;
    for p in &mut c.plots {
        let line_like = matches!(
            p.kind,
            ChartKind::Line | ChartKind::Scatter | ChartKind::Radar
        );
        for s in &mut p.series {
            if !line_like {
                // The border of filled shapes.
                let usual = if fmt.outline_w == 0 {
                    crate::chart_format::OUTLINE_W
                } else {
                    fmt.outline_w
                };
                let usual = match fmt.series_fill {
                    bo_model::chart_style::SeriesFill::Outline => usual.max(19_050),
                    _ => usual,
                };
                s.line_w = s.line_w.filter(|w| s.line.is_some() && *w != usual);
                continue;
            }
            if fmt.auto_series && s.fill.is_none() && s.line.is_none() {
                // Written without a colour: what it says itself is not that of the format.
                continue;
            }
            if s.line_w == fmt.line_w {
                s.line_w = None;
            }
            let auto = match p.kind {
                ChartKind::Line | ChartKind::Radar if fmt.markers => Some((
                    "circle",
                    Some(6),
                    Some(bo_model::sheet::ChartColor::Rgb(0xFF_FFFF)),
                )),
                ChartKind::Radar if p.style.as_deref() == Some("marker") => {
                    Some(("circle", Some(5), None))
                }
                ChartKind::Line | ChartKind::Radar | ChartKind::Stock => Some(("none", None, None)),
                ChartKind::Scatter => Some(("circle", Some(5), None)),
                _ => None,
            };
            let same = match (&s.marker, auto) {
                (Some(m), Some((sym, size, line))) => {
                    m.symbol == sym && (sym == "none" || (m.size == size && m.outline == line))
                }
                (Some(_), None) => true,
                (None, _) => false,
            };
            if same {
                s.marker = None;
            }
        }
    }
}

/// A line chart that is a stock chart of other than three or four series (§21.2.2.198
/// `CT_StockChart` holds no other number): high-low lines between lines that are not drawn.
fn is_stock_of_lines(g: &Node) -> bool {
    let sers = || g.children.iter().filter(|c| c.name == "ser");
    let undrawn = |s: &Node| {
        let ln = s.child("spPr").and_then(|p| p.child("ln"));
        ln.is_some_and(|l| l.child("noFill").is_some())
    };
    g.name == "lineChart"
        && g.child("hiLowLines").is_some()
        && matches!(sers().count(), 1 | 2 | 5..)
        && sers().all(undrawn)
}

fn parse_plot(g: &Node) -> ChartPlot {
    let stock_of_lines = is_stock_of_lines(g);
    let kind = match g.name.as_str() {
        _ if stock_of_lines => ChartKind::Stock,
        "barChart" | "bar3DChart" => ChartKind::Bar,
        "lineChart" | "line3DChart" => ChartKind::Line,
        "areaChart" | "area3DChart" => ChartKind::Area,
        "pieChart" | "pie3DChart" => ChartKind::Pie,
        "doughnutChart" => ChartKind::Doughnut,
        "scatterChart" => ChartKind::Scatter,
        "radarChart" => ChartKind::Radar,
        "bubbleChart" => ChartKind::Bubble,
        "stockChart" => ChartKind::Stock,
        "surfaceChart" | "surface3DChart" => ChartKind::Surface,
        "ofPieChart" => ChartKind::OfPie,
        other => ChartKind::Other(other.to_owned()),
    };
    let on = |name: &str| {
        g.child(name)
            .is_some_and(|c| c.attr("val").is_none_or(|v| v == "1" || v == "true"))
    };
    // §21.2.2.126 ofPieChart split: splitType, splitPos, custSplit/secondPiePt, secondPieSize.
    let of_pie = (g.name == "ofPieChart").then(|| {
        let d = bo_model::sheet::OfPieSplit::default();
        bo_model::sheet::OfPieSplit {
            split_type: g.val_of("splitType").unwrap_or(d.split_type),
            pos: g
                .val_of("splitPos")
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite()),
            custom: g
                .child("custSplit")
                .map(|c| {
                    c.children
                        .iter()
                        .filter(|p| p.name == "secondPiePt")
                        .filter_map(|p| p.attr("val").and_then(|v| v.trim().parse().ok()))
                        .collect()
                })
                .unwrap_or_default(),
            second_size: g
                .val_of("secondPieSize")
                .and_then(|v| v.trim().trim_end_matches('%').parse::<u32>().ok())
                .map_or(d.second_size, |v| v.clamp(5, 200)),
        }
    });
    // overlap of a bar group, when it is not the default of the grouping.
    let stacked = matches!(
        g.val_of("grouping").as_deref(),
        Some("stacked" | "percentStacked")
    );
    let overlap = g
        .val_of("overlap")
        .and_then(|v| v.trim().trim_end_matches('%').parse::<i32>().ok())
        .filter(|v| g.name.starts_with("bar") && *v != if stacked { 100 } else { 0 })
        .map(|v| v.clamp(-100, 100));
    // §21.2.2.50 doughnutChart holeSize (ST_HoleSize, 1..=90 %).
    let hole_size = (g.name == "doughnutChart")
        .then(|| g.val_of("holeSize"))
        .flatten()
        .and_then(|v| v.trim().trim_end_matches('%').parse::<u32>().ok())
        .map(|v| v.clamp(1, 90));
    let percent = |name: &str, max: u32| {
        g.val_of(name)
            .and_then(|v| v.trim().trim_end_matches('%').parse::<u32>().ok())
            .map(|v| v.min(max))
    };
    ChartPlot {
        overlap,
        hole_size,
        // §21.2.2.21 bubbleScale, §21.2.2.193 sizeRepresents, §21.2.2.74 gapDepth.
        bubble_scale: percent("bubbleScale", 300).filter(|v| *v != 100),
        bubble_width: g.val_of("sizeRepresents").as_deref() == Some("w"),
        gap_depth: percent("gapDepth", 500).filter(|v| *v != 150),
        of_pie,
        drop_lines: g.child("dropLines").is_some(),
        hi_low_lines: g.child("hiLowLines").is_some() && kind != ChartKind::Stock,
        secondary: false,
        three_d: g.name.contains("3D"),
        // Not a child of stock and surface groups.
        vary_colors: !matches!(kind, ChartKind::Stock | ChartKind::Surface)
            && flag(g, "varyColors"),
        // §21.2.2.177 shape of 3-D bars.
        style: g
            .val_of("radarStyle")
            .or_else(|| g.val_of("ofPieType"))
            .or_else(|| g.val_of("shape")),
        // §21.2.2.218 upDownBars (stock), §21.2.2.230 wireframe (surface).
        // §21.2.2.19 bubble3D (bubbles: on the chart or its series).
        flag: g.child("upDownBars").is_some()
            || on("wireframe")
            || (kind == ChartKind::Bubble
                && std::iter::once(g)
                    .chain(g.children.iter().filter(|s| s.name == "ser"))
                    .any(|n| n.child("bubble3D").is_some() && flag(n, "bubble3D"))),
        kind,
        bar_dir: g.val_of("barDir"),
        grouping: g.val_of("grouping").filter(|_| !stock_of_lines),
        series: g
            .children
            .iter()
            .filter(|c| c.name == "ser")
            .map(|c| {
                let group = if stock_of_lines {
                    "stockChart"
                } else {
                    &g.name
                };
                parse_series(c, group)
            })
            .collect(),
    }
}

/// The chart part `data` with each series reference (`c:f`, §21.2.2.215) that
/// differs from `chart` replaced — e.g. after rows were inserted above the
/// data; `None` when nothing changed. Formatting and everything else stay as
/// read (lossless, ADR-0005).
pub(crate) fn patch_refs(data: &[u8], part: &str, chart: &Chart) -> Option<Vec<u8>> {
    const OPEN: char = '\u{E000}';
    const CLOSE: char = '\u{E001}';
    let orig = parse_chart_space(data, part)?;
    let refs = |c: &Chart| -> Vec<Option<String>> {
        c.plots
            .iter()
            .flat_map(|p| &p.series)
            .flat_map(|s| [s.name_ref.clone(), s.cat_ref.clone(), s.val_ref.clone()])
            .collect()
    };
    let (old, new) = (refs(&orig), refs(chart));
    if old.len() != new.len() {
        return None;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (o, n) in old.into_iter().zip(new) {
        if let (Some(o), Some(n)) = (o, n) {
            if o != n && !pairs.iter().any(|(a, _)| *a == o) {
                pairs.push((o, n));
            }
        }
    }
    if pairs.is_empty() {
        return None;
    }
    let mut xml = String::from_utf8(data.to_vec()).ok()?;
    // Replace through placeholders so that a new text equal to another old
    // one is not replaced twice.
    for (i, (o, _)) in pairs.iter().enumerate() {
        let from = format!("f>{}</", xml_text(o));
        xml = xml.replace(&from, &format!("f>{OPEN}{i}{CLOSE}</"));
    }
    for (i, (_, n)) in pairs.iter().enumerate() {
        xml = xml.replace(
            &format!("f>{OPEN}{i}{CLOSE}</"),
            &format!("f>{}</", xml_text(n)),
        );
    }
    Some(xml.into_bytes())
}

/// Text content escaped for XML (§2.4 of XML 1.0: `&`, `<`, `>`).
fn xml_text(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// §21.2.2.150 ser (and the scatter / bubble variants).
/// `group`: the name of its chart group.
fn parse_series(s: &Node, group: &str) -> ChartSeries {
    let mut out = ChartSeries::default();
    // A series of a line or scatter chart: its line can be smooth.
    let lines = matches!(group, "lineChart" | "scatterChart");
    if let Some(tx) = s.child("tx") {
        if let Some(sr) = tx.child("strRef") {
            out.name_ref = sr.child("f").map(|f| f.text.clone());
            out.name = Some(sr.texts("v"));
        } else if let Some(v) = tx.child("v") {
            out.name = Some(v.text.clone());
        }
    }
    if let Some(cat) = s.child("cat").or_else(|| s.child("xVal")) {
        let (f, pts) = data_ref(cat);
        out.cat_ref = f;
        out.categories = pts.into_iter().map(Option::unwrap_or_default).collect();
    }
    if let Some(val) = s.child("val").or_else(|| s.child("yVal")) {
        let (f, pts) = data_ref(val);
        out.val_ref = f;
        out.values = pts
            .into_iter()
            .map(|p| p.and_then(|v| v.trim().parse::<f64>().ok()))
            .collect();
    }
    // §21.2.2.22 bubbleSize.
    if let Some(sz) = s.child("bubbleSize") {
        let (f, pts) = data_ref(sz);
        out.size_ref = f;
        out.sizes = pts
            .into_iter()
            .map(|p| p.and_then(|v| v.trim().parse::<f64>().ok()))
            .collect();
    }
    if let Some(sp) = s.child("spPr") {
        out.fill = crate::chart_format::fill_color(sp);
        out.line = sp
            .child("ln")
            .and_then(|l| l.child("solidFill"))
            .and_then(color_of);
        out.line_w = sp
            .child("ln")
            .and_then(|l| l.attr("w"))
            .and_then(|w| w.trim().parse().ok());
        out.no_line = (lines || group == "radarChart") && crate::chart_format::no_line(sp);
    }
    // §21.2.2.106 marker: §21.2.2.174 symbol, size. Without a symbol the reference picks one by the
    // place of the series, whatever `c:lineChart/c:marker` says (measured on exports).
    if lines || group == "radarChart" || s.child("marker").is_some() {
        let m = s.child("marker");
        out.marker = Some(bo_model::sheet::Marker {
            symbol: m
                .and_then(|m| m.val_of("symbol"))
                .unwrap_or_else(|| "auto".into()),
            size: m
                .and_then(|m| m.val_of("size"))
                .and_then(|v| v.trim().parse().ok()),
            outline: m
                .and_then(|m| m.child("spPr"))
                .and_then(crate::chart_format::line_color)
                .filter(|c| Some(c) != out.line.as_ref().or(out.fill.as_ref())),
        });
    }
    // §21.2.2.194 smooth: `val` defaults to true (CT_Boolean), and the reference also draws a
    // line or scatter series without the element smooth (read from its object model).
    out.smooth = match s.child("smooth") {
        Some(e) => e.attr("val").is_none_or(|v| v == "1" || v == "true"),
        None => lines,
    };
    // §21.2.2.49 dLbls of the series and dLbl of single points.
    if let Some(d) = s.child("dLbls") {
        out.labels = Some(crate::chart_format::labels_all(d));
        for l in d.children.iter().filter(|c| c.name == "dLbl") {
            if let Some(i) = l.val_of("idx").and_then(|v| v.trim().parse::<usize>().ok()) {
                out.point_labels
                    .push((i, crate::chart_format::labels_all(l)));
            }
        }
    }
    // §21.2.2.52 dPt: per-point fills.
    for d in s.children.iter().filter(|c| c.name == "dPt") {
        let idx = d.val_of("idx").and_then(|v| v.trim().parse::<usize>().ok());
        let fill = d.child("spPr").and_then(crate::chart_format::fill_color);
        if let (Some(i), Some(c)) = (idx, fill) {
            out.point_fills.push((i, c));
        }
    }
    out.explosion = s
        .val_of("explosion")
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(0);
    // §21.2.2.211 trendline.
    for t in s.children.iter().filter(|c| c.name == "trendline") {
        let kind = t.val_of("trendlineType").unwrap_or_else(|| "linear".into());
        // Order (poly) or period (movingAvg), 2 by default; other types have none.
        let order = t
            .val_of("order")
            .or_else(|| t.val_of("period"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(if matches!(kind.as_str(), "poly" | "movingAvg") {
                2
            } else {
                0
            });
        let flag = |n: &str| t.val_of(n).is_some_and(|v| v == "1" || v == "true");
        out.trendlines.push(bo_model::sheet::Trendline {
            kind,
            order,
            disp_eq: flag("dispEq"),
            disp_r2: flag("dispRSqr"),
            name: t
                .child("name")
                .map(|n| n.text.clone())
                .filter(|n| !n.is_empty()),
            forward: num_of(t, "forward").filter(|v| *v > 0.0),
            backward: num_of(t, "backward").filter(|v| *v > 0.0),
            intercept: num_of(t, "intercept"),
            plain: t.child("spPr").is_none(),
        });
    }
    // §21.2.2.58 errBars: the value direction (no errDir, or y); an XY series may have X bars too.
    let bars: Vec<&Node> = s.children.iter().filter(|c| c.name == "errBars").collect();
    let along_x = |c: &&&Node| c.val_of("errDir").is_some_and(|d| d == "x");
    let of_y = bars.iter().find(|c| !along_x(c)).map(|c| error_bars(c));
    let of_x = bars.iter().find(along_x).map(|c| error_bars(c));
    (out.err_bars, out.err_bars_x) = if of_y.is_some() {
        (of_y, of_x)
    } else {
        (of_x, None)
    };
    out
}

/// One `c:errBars` element.
fn error_bars(e: &Node) -> bo_model::sheet::ErrorBars {
    let custom = |name: &str| -> (Option<String>, Vec<Option<f64>>) {
        e.child(name).map_or((None, Vec::new()), |n| {
            let (f, pts) = data_ref(n);
            (
                f,
                pts.into_iter()
                    .map(|p| p.and_then(|v| v.trim().parse::<f64>().ok()))
                    .collect(),
            )
        })
    };
    let (plus_ref, plus) = custom("plus");
    let (minus_ref, minus) = custom("minus");
    bo_model::sheet::ErrorBars {
        kind: e.val_of("errBarType").unwrap_or_else(|| "both".into()),
        value_type: e.val_of("errValType").unwrap_or_else(|| "fixedVal".into()),
        value: e
            .val_of("val")
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(1.0),
        no_end_cap: e.child("noEndCap").is_some() && flag(e, "noEndCap"),
        dir: e.val_of("errDir").filter(|d| d == "x"),
        plus,
        minus,
        plus_ref,
        minus_ref,
    }
}

/// The colour of a `a:solidFill` (§20.1.8.54): `a:srgbClr` or `a:schemeClr` with its transforms.
fn color_of(fill: &Node) -> Option<bo_model::sheet::ChartColor> {
    crate::chart_format::color_of(fill)
}

/// Formula and cached points of a `numRef` / `strRef` / `multiLvlStrRef` /
/// literal (`numLit` / `strLit`) data source (§21.2.2.121, §21.2.2.200).
fn data_ref(n: &Node) -> (Option<String>, Vec<Option<String>>) {
    let Some(src) = n.children.first() else {
        return (None, Vec::new());
    };
    let f = src.child("f").map(|f| f.text.clone());
    let cache = ["numCache", "strCache", "multiLvlStrCache"]
        .iter()
        .find_map(|c| src.child(c))
        .unwrap_or(src);
    let cache = if cache.name == "multiLvlStrCache" {
        cache.child("lvl").unwrap_or(cache)
    } else {
        cache
    };
    let pts: Vec<&Node> = cache.children.iter().filter(|c| c.name == "pt").collect();
    let last = pts
        .iter()
        .filter_map(|p| p.attr("idx")?.parse::<usize>().ok())
        .filter(|i| *i < MAX_NODES)
        .max()
        .map_or(0, |i| i + 1);
    let declared = cache.val_of("ptCount").and_then(|v| v.parse().ok());
    let count = point_count(declared.unwrap_or(0), last).min(MAX_NODES);
    let mut out = vec![None; count];
    for p in pts {
        let idx = p.attr("idx").and_then(|v| v.parse::<usize>().ok());
        let v = p.child("v").map(|v| v.text.clone());
        match idx {
            Some(i) if i < out.len() => out[i] = v,
            Some(i) if i < MAX_NODES => {
                out.resize(i + 1, None);
                out[i] = v;
            }
            _ => {}
        }
    }
    (f, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §21.2.2.144 `ptCount`: empty places after the last point are kept, not two billion.
    #[test]
    fn a_declared_point_count_is_held_to_the_points() {
        let read = |count: &str, idx: &str| {
            let xml = format!(
                r#"<c:numLit xmlns:c="c"><c:ptCount val="{count}"/><c:pt idx="{idx}"><c:v>1</c:v></c:pt></c:numLit>"#
            );
            let xml = format!("<c:val xmlns:c=\"c\">{xml}</c:val>");
            data_ref(&parse_dom(xml.as_bytes(), "/c.xml").unwrap())
                .1
                .len()
        };
        assert_eq!(read("12", "2"), 12);
        assert_eq!(read("4000", "0"), 4000);
        assert_eq!(read("1", "5"), 6);
        assert_eq!(read("1048576", "9"), 10);
        assert_eq!(read("2147483647", "18446744073709551615"), 0);
    }

    /// §21.2.2.194: read from the reference for line and scatter charts with and without the element.
    #[test]
    fn a_line_without_the_smooth_element_is_smooth() {
        let read = |group: &str, smooth: &str| {
            let xml = format!(
                r#"<c:chartSpace xmlns:c="c"><c:chart><c:plotArea><c:{group}><c:ser><c:idx val="0"/><c:order val="0"/><c:val><c:numRef><c:f>S!$B$2</c:f></c:numRef></c:val>{smooth}</c:ser></c:{group}></c:plotArea></c:chart></c:chartSpace>"#
            );
            parse_chart_space(xml.as_bytes(), "/c.xml").unwrap().plots[0].series[0].smooth
        };
        for group in ["lineChart", "scatterChart"] {
            assert!(read(group, ""), "{group}");
            assert!(read(group, "<c:smooth/>"), "{group}");
            assert!(read(group, r#"<c:smooth val="1"/>"#), "{group}");
            assert!(!read(group, r#"<c:smooth val="0"/>"#), "{group}");
        }
        assert!(!read("barChart", ""));
    }

    const CHART: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
<c:chart><c:title><c:tx><c:rich><a:bodyPr/><a:p><a:r><a:t>Doanh thu </a:t></a:r><a:r><a:t>2024</a:t></a:r></a:p></c:rich></c:tx></c:title>
<c:plotArea><c:layout/>
<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>
<c:ser><c:idx val="0"/><c:tx><c:strRef><c:f>Sheet1!$B$1</c:f><c:strCache><c:ptCount val="1"/><c:pt idx="0"><c:v>Q1</c:v></c:pt></c:strCache></c:strRef></c:tx>
<c:cat><c:strRef><c:f>Sheet1!$A$2:$A$4</c:f><c:strCache><c:ptCount val="3"/><c:pt idx="0"><c:v>HN</c:v></c:pt><c:pt idx="2"><c:v>ĐN</c:v></c:pt></c:strCache></c:strRef></c:cat>
<c:val><c:numRef><c:f>Sheet1!$B$2:$B$4</c:f><c:numCache><c:formatCode>General</c:formatCode><c:ptCount val="3"/><c:pt idx="0"><c:v>10</c:v></c:pt><c:pt idx="1"><c:v>2.5</c:v></c:pt></c:numCache></c:numRef></c:val>
</c:ser></c:barChart>
<c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="1"/><c:tx><c:v>Lit</c:v></c:tx><c:val><c:numLit><c:ptCount val="2"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt></c:numLit></c:val></c:ser></c:lineChart>
</c:plotArea><c:legend><c:legendPos val="b"/></c:legend></c:chart></c:chartSpace>"#;

    #[test]
    fn parses_combo_chart() {
        let c = parse_chart_space(CHART.as_bytes(), "/xl/charts/chart1.xml").unwrap();
        assert_eq!(c.title.as_deref(), Some("Doanh thu 2024"));
        assert_eq!(c.legend.as_deref(), Some("b"));
        assert_eq!(c.plots.len(), 2);
        let bar = &c.plots[0];
        assert_eq!(bar.kind, ChartKind::Bar);
        assert_eq!(bar.bar_dir.as_deref(), Some("col"));
        let s = &bar.series[0];
        assert_eq!(s.name.as_deref(), Some("Q1"));
        assert_eq!(s.name_ref.as_deref(), Some("Sheet1!$B$1"));
        assert_eq!(s.cat_ref.as_deref(), Some("Sheet1!$A$2:$A$4"));
        assert_eq!(s.categories, vec!["HN", "", "ĐN"]);
        assert_eq!(s.values, vec![Some(10.0), Some(2.5), None]);
        assert_eq!(c.plots[1].kind, ChartKind::Line);
        assert_eq!(c.plots[1].series[0].name.as_deref(), Some("Lit"));
        assert_eq!(c.plots[1].series[0].values, vec![Some(1.0), Some(2.0)]);
    }

    #[test]
    fn garbage_is_tolerated() {
        assert!(parse_chart_space(b"<x/>", "p").is_none());
        assert!(parse_chart_space(b"<c:chartSpace><c:chart>", "p").is_none());
        assert!(parse_chart_space(b"\xff\xfe", "p").is_none());
    }

    // source: ECMA-376 Part 1, §21.2.2 trendline, errBars, dTable, scaling/logBase, dateAx, two valAx.
    #[test]
    fn chart_components_are_read() {
        let xml = r#"<c:chartSpace xmlns:c="c" xmlns:a="a"><c:chart><c:plotArea><c:lineChart><c:grouping val="standard"/><c:ser><c:idx val="0"/><c:order val="0"/><c:trendline><c:trendlineType val="poly"/><c:order val="3"/><c:dispRSqr val="1"/><c:dispEq val="1"/></c:trendline><c:errBars><c:errDir val="y"/><c:errBarType val="plus"/><c:errValType val="percentage"/><c:val val="5"/></c:errBars><c:val><c:numRef><c:f>S!$B$1:$B$2</c:f><c:numCache><c:ptCount val="2"/><c:pt idx="0"><c:v>1</c:v></c:pt><c:pt idx="1"><c:v>2</c:v></c:pt></c:numCache></c:numRef></c:val></c:ser><c:dropLines/><c:hiLowLines/><c:axId val="1"/><c:axId val="2"/></c:lineChart><c:barChart><c:barDir val="col"/><c:axId val="3"/><c:axId val="4"/></c:barChart><c:dateAx><c:axId val="1"/></c:dateAx><c:valAx><c:axId val="2"/><c:scaling><c:logBase val="10"/><c:max val="1000"/></c:scaling></c:valAx><c:catAx><c:axId val="3"/></c:catAx><c:valAx><c:axId val="4"/></c:valAx><c:dTable/></c:plotArea></c:chart></c:chartSpace>"#;
        let c = parse_chart_space(xml.as_bytes(), "/c.xml").unwrap();
        let s = &c.plots[0].series[0];
        assert_eq!(s.trendlines[0].kind, "poly");
        assert_eq!(s.trendlines[0].order, 3);
        assert!(s.trendlines[0].disp_eq && s.trendlines[0].disp_r2);
        let e = s.err_bars.as_ref().unwrap();
        assert_eq!(
            (e.kind.as_str(), e.value_type.as_str(), e.value),
            ("plus", "percentage", 5.0)
        );
        assert!(c.plots[0].drop_lines && c.plots[0].hi_low_lines);
        assert_eq!((c.axes.log_base, c.axes.max), (Some(10.0), Some(1000.0)));
        assert!(c.axes.date && c.axes.data_table);
        assert!(!c.plots[0].secondary && c.plots[1].secondary);
    }
}
