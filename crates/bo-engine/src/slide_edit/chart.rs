//! Charts on slides (prompt §6 Phase 4 "chart (dùng chung bo-drawingml)").
//!
//! A chart is a graphic frame (§19.3.1.21) whose `graphicData` holds a
//! §21.2.2.27 `c:chart` reference to a chart part (§21.2.2.29 chartSpace). The
//! chart part keeps its data in caches (`c:strCache` / `c:numCache`) pointing at
//! an embedded workbook (§21.2.2.63 externalData → package relationship).
//!
//! Inserting writes the chart part with BlueSheet's chart writer
//! (`bo_xlsx::chart_write`) and an embedded `.xlsx` holding the same data.
//! Editing data, type, title or legend regenerates the chart part from the chart summary
//! (styling of a chart read from a file is not kept once it is edited, like
//! BlueSheet); of the workbook only the cells that changed are written (`chart_book`).
//! A chart that is not edited stays byte-for-byte.

use super::build;
use super::chart_kinds::{self, ComboSeries};
use super::geom::{find, place_slide};
use super::ops::{node_at, Tx};
use super::{insert_top, next_shape_id, slide_size, EditError, SlideSel, R};
use bo_model::sheet::{CellValue, Chart, ChartKind, ChartPlot, ChartSeries, Workbook, Worksheet};
use bo_model::slide::{GraphicContent, Presentation, RawPart, Rel, ShapeNode};
use bo_opc::{Package, Relationship, TargetMode};
use serde::{Deserialize, Serialize};

/// Content type of an embedded workbook (ECMA-376 Part 1, §12.3.24 SpreadsheetML package).
pub(crate) const CT_XLSX: &str =
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
/// Relationship type of an embedded package (§15.2.11 / §21.2.2.63 externalData).
pub(super) const REL_PACKAGE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/package";
const NS_C: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
/// Sheet holding the data in the embedded workbook.
const SHEET: &str = "Sheet1";
/// Size limits of the data grid.
const MAX_ROWS: usize = 1000;
const MAX_SERIES: usize = 50;

/// One data series of the chart grid.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SeriesData {
    /// Series name (header of its column).
    pub name: String,
    /// One value per category; `None` = empty cell.
    pub values: Vec<Option<f64>>,
}

/// The chart grid: categories down, series across.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ChartData {
    /// Category labels, one per row.
    pub categories: Vec<String>,
    /// Series, one per column.
    pub series: Vec<SeriesData>,
}

/// The selected chart as seen by the UI.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartOut {
    /// Shape id of the chart's graphic frame (`p:cNvPr/@id`).
    pub id: u32,
    /// `column` | `bar` | `line` | `area` | `pie` | `doughnut` | `other`.
    pub kind: String,
    /// The type and axis of each series of a combination.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combo: Option<Vec<ComboSeries>>,
    /// Its chart style; `None` when it was changed by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<&'static str>,
    /// Chart title text; `None` = no title (§21.2.2.210 title).
    pub title: Option<String>,
    /// `r` | `l` | `t` | `b` | `tr`; `None` = no legend.
    pub legend: Option<String>,
    /// Data grid of the chart series (from the cached category and value data).
    pub data: ChartData,
    /// Has an embedded workbook.
    pub embedded: bool,
    /// Its workbook cannot be changed without losing what is in it (encrypted, another format):
    /// the data is shown but not edited.
    pub locked: bool,
    /// The chart's elements and their options ([`crate::chart_elements::info`]).
    pub elements: serde_json::Value,
}

/// Fields of the set command (absent = unchanged).
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartSpec {
    /// New chart type: `column` | `bar` | `line` | `area` | `pie` | `doughnut`.
    #[serde(default)]
    pub kind: Option<String>,
    /// Series by series, the types of the kind `comboCustom`.
    #[serde(default)]
    pub combo: Option<Vec<ComboSeries>>,
    /// Empty = no title.
    #[serde(default)]
    pub title: Option<String>,
    /// `none` = no legend.
    #[serde(default)]
    pub legend: Option<String>,
    /// New data grid (the caches and the cells of the embedded workbook).
    #[serde(default)]
    pub data: Option<ChartData>,
    /// Where the rows and columns of `data` were.
    #[serde(default)]
    pub from: Option<super::chart_book::GridFrom>,
    /// Chart template, style, colour variation, quick layout (CORE-CHART-007).
    #[serde(flatten)]
    pub design: crate::chart_design::DesignSpec,
}

/// The slide dialog's name of the chart's type (`other` for types the dialog does not offer).
pub(crate) fn kind_name(c: &Chart) -> &'static str {
    if let Some(name) = chart_kinds::name_of(c) {
        return name;
    }
    let name = bo_sheet::chart::type_name(c);
    if matches!(
        name,
        "column" | "bar" | "line" | "area" | "pie" | "doughnut"
    ) || MORE_KINDS.contains(&name)
    {
        name
    } else {
        "other"
    }
}

/// Chart types of the slide chart dialog beyond the basic six (`bo_sheet::chart` names).
const MORE_KINDS: &[&str] = &[
    "stackedColumn",
    "percentColumn",
    "stackedBar",
    "percentBar",
    "stackedLine",
    "percentLine",
    "stackedArea",
    "percentArea",
    "explodedPie",
    "pieOfPie",
    "barOfPie",
    "radar",
    "radarMarker",
    "radarFilled",
    "stock",
    "stockUpDown",
    "stockVolume",
    "stockVolumeUpDown",
    "surface",
    "surfaceWireframe3D",
    "column3D",
    "clusteredColumn3D",
    "stackedColumn3D",
    "percentColumn3D",
    "cylinder3D",
    "cone3D",
    "pyramid3D",
    "bar3D",
    "stackedBar3D",
    "percentBar3D",
    "line3D",
    "area3D",
    "stackedArea3D",
    "percentArea3D",
    "pie3D",
    "explodedPie3D",
    "surface3D",
    // Chartex layouts ([MS-ODRAWXML] 2.24), stored in a `cx:chartSpace` part.
    "waterfall",
    "treemap",
    "sunburst",
    "histogram",
    "pareto",
    "boxWhisker",
    "funnel",
];

/// Is the chart a chartex chart (`cx:chartSpace` part, frame in `mc:AlternateContent`)?
pub(crate) fn is_ex(c: &Chart) -> bool {
    c.plots.first().is_some_and(|p| p.kind.is_ex())
}

/// An exploded pie pushes its slices out by a quarter of the radius (§21.2.2.62 explosion).
fn explode(kind: &str, plot: &mut ChartPlot) {
    if kind.starts_with("explodedPie") {
        for s in &mut plot.series {
            s.explosion = 25;
        }
    }
}

/// Plot of a kind name (§21.2.2.16 barChart barDir, §21.2.2.97 lineChart, …).
fn plot_of(kind: &str, grouping: Option<String>) -> R<ChartPlot> {
    let (k, dir) = match kind {
        "column" => (ChartKind::Bar, Some("col")),
        "bar" => (ChartKind::Bar, Some("bar")),
        "line" => (ChartKind::Line, None),
        "area" => (ChartKind::Area, None),
        "pie" => (ChartKind::Pie, None),
        "doughnut" => (ChartKind::Doughnut, None),
        other if MORE_KINDS.contains(&other) => {
            return Ok(bo_sheet::chart::plot_for(other));
        }
        _ => return Err(EditError::Refused("badChart")),
    };
    // Bar groupings (§21.2.2.76) differ from line/area ones: keep only what fits.
    let grouping = grouping.filter(|g| match k {
        ChartKind::Bar => matches!(g.as_str(), "clustered" | "stacked" | "percentStacked"),
        ChartKind::Line | ChartKind::Area => {
            matches!(g.as_str(), "standard" | "stacked" | "percentStacked")
        }
        _ => false,
    });
    let pie = matches!(k, ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie);
    Ok(ChartPlot {
        // A new doughnut's hole (§21.2.2.50 holeSize), as Insert › Chart gives it.
        hole_size: (k == ChartKind::Doughnut).then_some(bo_sheet::chart::INSERT_HOLE_SIZE),
        kind: k,
        bar_dir: dir.map(str::to_owned),
        grouping,
        vary_colors: pie,
        series: Vec::new(),
        ..ChartPlot::default()
    })
}

/// Plot groups of a kind name holding the grid's series (a volume stock chart: volume columns plus
/// a stock group on the secondary axis, `bo_sheet::chart::arrange`).
pub(crate) fn plots_of(kind: &str, grouping: Option<String>, d: &ChartData) -> R<Vec<ChartPlot>> {
    if let Some(plots) = chart_kinds::plots(kind, d) {
        return Ok(plots);
    }
    let mut plot = plot_of(kind, grouping)?;
    if matches!(kind, "stockVolume" | "stockVolumeUpDown") {
        return Ok(bo_sheet::chart::arrange(kind, series_of(d)));
    }
    plot.series = series_of(d);
    explode(kind, &mut plot);
    Ok(vec![plot])
}

pub(crate) fn data_of(c: &Chart) -> ChartData {
    let series: Vec<&ChartSeries> = c.plots.iter().flat_map(|p| &p.series).collect();
    let categories = series
        .iter()
        .map(|s| &s.categories)
        .max_by_key(|c| c.len())
        .cloned()
        .unwrap_or_default();
    // Histograms keep no categories: the points are numbered so that no value is dropped.
    let n = series.iter().map(|s| s.values.len()).max().unwrap_or(0);
    let mut categories = categories;
    for i in categories.len()..n {
        categories.push((i + 1).to_string());
    }
    ChartData {
        series: chart_kinds::columns(c),
        categories,
    }
}

/// Column letters of a zero-based column (`0` → `A`).
fn col_name(mut c: usize) -> String {
    let mut s = Vec::new();
    loop {
        s.push(b'A' + (c % 26) as u8);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Normalise grid sizes (every series as long as the categories, limits).
pub(crate) fn clean(mut d: ChartData) -> R<ChartData> {
    if d.series.is_empty() || d.series.len() > MAX_SERIES || d.categories.len() > MAX_ROWS {
        return Err(EditError::Refused("badChartData"));
    }
    let n = d.categories.len().max(1);
    if d.categories.is_empty() {
        d.categories.push(String::new());
    }
    for s in &mut d.series {
        s.values.resize(n, None);
        for v in &mut s.values {
            if v.is_some_and(|x| !x.is_finite()) {
                *v = None;
            }
        }
    }
    Ok(d)
}

/// Series of the grid with references into the embedded sheet.
pub(crate) fn series_of(d: &ChartData) -> Vec<ChartSeries> {
    let last = d.categories.len() + 1;
    d.series
        .iter()
        .enumerate()
        .map(|(j, s)| {
            let col = col_name(j + 1);
            ChartSeries {
                name: Some(s.name.clone()),
                name_ref: Some(format!("{SHEET}!${col}$1")),
                cat_ref: Some(format!("{SHEET}!$A$2:$A${last}")),
                val_ref: Some(format!("{SHEET}!${col}$2:${col}${last}")),
                categories: d.categories.clone(),
                values: s.values.clone(),
                ..ChartSeries::default()
            }
        })
        .collect()
}

/// The embedded workbook holding the grid (`Sheet1`: categories in column A,
/// series names in row 1). The X values of a scatter or bubble chart (`numbers`) are numbers.
pub(crate) fn workbook(d: &ChartData, numbers: bool) -> R<Vec<u8>> {
    let mut wb = Workbook::new();
    let mut ws = Worksheet::new(SHEET);
    for (i, c) in d.categories.iter().enumerate() {
        let number = c.trim().parse::<f64>().ok().filter(|_| numbers);
        let value = number.map_or_else(|| CellValue::Text(c.clone()), CellValue::Number);
        ws.set_cell(i as u32 + 1, 0, bo_model::sheet::Cell::new(value));
    }
    for (j, s) in d.series.iter().enumerate() {
        let col = j as u32 + 1;
        ws.set_cell(
            0,
            col,
            bo_model::sheet::Cell::new(CellValue::Text(s.name.clone())),
        );
        for (i, v) in s.values.iter().enumerate() {
            if let Some(v) = v {
                ws.set_cell(
                    i as u32 + 1,
                    col,
                    bo_model::sheet::Cell::new(CellValue::Number(*v)),
                );
            }
        }
    }
    wb.sheets = vec![ws];
    bo_xlsx::write_xlsx(&wb).map_err(|_| EditError::Refused("badChartData"))
}

/// Chart part XML with the §21.2.2.63 externalData reference to `rid`.
pub(crate) fn chart_xml(c: &Chart, rid: &str) -> Vec<u8> {
    if is_ex(c) {
        // [MS-ODRAWXML] chartex `cx:chartData/cx:externalData`.
        return bo_xlsx::chartex::chartex_space_xml_with(c, Some(rid)).into_bytes();
    }
    bo_xlsx::chart_write::chart_space_xml_with(c, Some(rid)).into_bytes()
}

/// Relationships of a part stored as a preserved `.rels` part.
pub(super) fn read_rels(pres: &Presentation, part: &str) -> Vec<Relationship> {
    let name = bo_opc::rels_part_name(part);
    let Some(data) = pres.part_data(&name) else {
        return Vec::new();
    };
    let mut pkg = Package::new();
    pkg.put_part(&name, data.to_vec());
    pkg.relationships(part).unwrap_or_default()
}

fn rels_bytes(part: &str, rels: &[Relationship]) -> Vec<u8> {
    let mut pkg = Package::new();
    pkg.set_relationships(part, rels);
    pkg.part(&bo_opc::rels_part_name(part))
        .map(|p| p.data.clone())
        .unwrap_or_default()
}

/// Add or replace a preserved part.
pub(super) fn put_part(
    tx: &mut Tx<'_>,
    name: &str,
    content_type: Option<&str>,
    data: Vec<u8>,
) -> R<()> {
    let part = RawPart {
        name: name.to_owned(),
        content_type: content_type.map(str::to_owned),
        data,
    };
    let at = tx
        .pres
        .parts
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name));
    let op = match at {
        Some(i) => {
            let old = tx.pres.parts[i].clone();
            if old.data == part.data && old.content_type == part.content_type {
                return Ok(());
            }
            super::ops::SlideOp::Parts {
                index: i,
                remove: vec![old],
                insert: vec![part],
            }
        }
        None => super::ops::SlideOp::Parts {
            index: tx.pres.parts.len(),
            remove: vec![],
            insert: vec![part],
        },
    };
    tx.op(op)?;
    Ok(())
}

/// Chart part of a graphic frame on a slide.
pub(super) fn chart_part_of(pres: &Presentation, slide: usize, n: &ShapeNode) -> Option<String> {
    let ShapeNode::Frame(f) = n else { return None };
    if f.uri != bo_drawingml::chart::URI_CHART && f.uri != bo_xlsx::chartex::CX_NS {
        return None;
    }
    let GraphicContent::Other(gd) = &f.content else {
        return None;
    };
    let rid = bo_drawingml::chart::chart_rel_id(gd)?;
    let s = pres.slides.get(slide)?;
    let rel = s.info.rels.iter().find(|r| r.id == rid && !r.external)?;
    Some(bo_opc::resolve_target(&s.info.part_name, &rel.target))
}

/// Is this node a chart frame?
pub fn is_chart(n: &ShapeNode) -> bool {
    matches!(n, ShapeNode::Frame(f)
        if f.uri == bo_drawingml::chart::URI_CHART || f.uri == bo_xlsx::chartex::CX_NS)
}

/// The chart of shape `id` on a slide.
pub fn chart_out(pres: &Presentation, slide: usize, id: u32) -> Option<ChartOut> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, id)?;
    let n = node_at(pres, slide, &p.path)?;
    let part = chart_part_of(pres, slide, n)?;
    let c = bo_xlsx::chart_write::parse_chart_part(pres.part_data(&part)?, &part)?;
    let embedded = read_rels(pres, &part)
        .iter()
        .any(|r| r.rel_type == REL_PACKAGE);
    Some(ChartOut {
        id,
        kind: kind_name(&c).to_owned(),
        combo: chart_kinds::combo_of(&c),
        style: bo_sheet::chart_style::style_of(&c.format),
        title: c.title.clone(),
        legend: c.legend.clone(),
        data: data_of(&c),
        embedded,
        locked: super::chart_source::book_of(pres, &part)
            .and_then(|(_, name)| pres.part_data(&name))
            .is_some_and(super::chart_book::locked),
        elements: crate::chart_elements::info(&c),
    })
}

/// Write chart `c` (its data `d`) to `part` and its embedded workbook.
pub(super) fn store(tx: &mut Tx<'_>, part: &str, c: &Chart, d: &ChartData) -> R<()> {
    let mut rels = read_rels(tx.pres, part);
    let existing = rels
        .iter()
        .find(|r| r.rel_type == REL_PACKAGE && r.mode == TargetMode::Internal)
        .map(|r| bo_opc::resolve_target(part, &r.target));
    let book = if let Some(b) = existing {
        b
    } else {
        let name = build::unique_part(tx.pres, "/ppt/embeddings/workbook", "xlsx");
        let id = (1..=rels.len() + 1)
            .map(|n| format!("rId{n}"))
            .find(|id| rels.iter().all(|r| &r.id != id))
            .unwrap_or_default();
        rels.push(Relationship {
            id,
            rel_type: REL_PACKAGE.into(),
            target: format!(
                "../embeddings/{}",
                name.rsplit('/').next().unwrap_or_default()
            ),
            mode: TargetMode::Internal,
        });
        name
    };
    let rid = rels
        .iter()
        .find(|r| r.rel_type == REL_PACKAGE)
        .map(|r| r.id.clone())
        .unwrap_or_default();
    put_part(
        tx,
        &book,
        Some(CT_XLSX),
        workbook(d, chart_kinds::numeric(c))?,
    )?;
    put_part(
        tx,
        &bo_opc::rels_part_name(part),
        None,
        rels_bytes(part, &rels),
    )?;
    let ct = if is_ex(c) {
        bo_xlsx::chartex::CT_CHARTEX
    } else {
        bo_xlsx::chart_write::CT_CHART
    };
    put_part(tx, part, Some(ct), chart_xml(c, &rid))
}

/// The workbook `old` of chart `part` in another format: a new part takes its place, under the
/// same relationship. The old one goes unless another chart reads it.
pub(super) fn replace_book(
    tx: &mut Tx<'_>,
    part: &str,
    old: &str,
    (ext, content_type): (&str, &str),
    data: Vec<u8>,
) -> R<()> {
    let name = build::unique_part(tx.pres, "/ppt/embeddings/workbook", ext);
    let mut rels = read_rels(tx.pres, part);
    for r in &mut rels {
        if r.rel_type == REL_PACKAGE && r.mode == TargetMode::Internal {
            let file = name.rsplit('/').next().unwrap_or_default();
            r.target = format!("../embeddings/{file}");
        }
    }
    put_part(tx, &name, Some(content_type), data)?;
    put_part(
        tx,
        &bo_opc::rels_part_name(part),
        None,
        rels_bytes(part, &rels),
    )?;
    let file = old.rsplit('/').next().unwrap_or_default().as_bytes();
    let used = (tx.pres.parts.iter())
        .filter(|p| p.name.to_ascii_lowercase().ends_with(".rels"))
        .any(|p| p.data.windows(file.len().max(1)).any(|w| w == file));
    if used {
        Ok(())
    } else {
        remove_part(tx, old)
    }
}

pub(crate) fn default_data() -> ChartData {
    ChartData {
        categories: ["1", "2", "3", "4"].map(String::from).to_vec(),
        series: vec![
            SeriesData {
                name: "A".into(),
                values: vec![Some(4.3), Some(2.5), Some(3.5), Some(4.5)],
            },
            SeriesData {
                name: "B".into(),
                values: vec![Some(2.4), Some(4.4), Some(1.8), Some(2.8)],
            },
        ],
    }
}

/// A chart to insert.
pub struct NewChart<'a> {
    /// Chart type: `column` | `bar` | `line` | `area` | `pie` | `doughnut`.
    pub kind: &'a str,
    /// Series by series, the types of the kind `comboCustom`.
    pub combo: Option<Vec<ComboSeries>>,
    /// Chart title; `None` = no title.
    pub title: Option<String>,
    /// Category/series grid; `None` = the sample grid.
    pub data: Option<ChartData>,
    /// Legend position `r` | `l` | `t` | `b` | `tr` | `none`; `None` = bottom (right for pies).
    pub legend: Option<String>,
    /// Frame of the chart in points; `None` = the default frame.
    pub rect: Option<super::geom::Rect>,
    /// Chart template to format the new chart with.
    pub template: Option<bo_sheet::chart_style::ChartTemplate>,
    /// Titles the template adds.
    pub texts: bo_sheet::chart_style::LayoutTexts,
}

/// The theme accents of the deck (§20.1.6.2 clrScheme `accent1`…`accent6` of the first theme).
pub(crate) fn theme_accents(pres: &Presentation) -> [u32; 6] {
    accents_of(pres.themes.first())
}

/// The accents of a theme (§20.1.6.2 clrScheme `accent1`…`accent6`; BlueOffice's defaults for the
/// slots the theme does not give as RGB).
pub(crate) fn accents_of(theme: Option<&bo_model::slide::Theme>) -> [u32; 6] {
    let mut out = bo_sheet::chart_style::DEFAULT_ACCENTS;
    if let Some(t) = theme {
        for (i, slot) in out.iter_mut().enumerate() {
            if let Some(bo_model::slide::ColorKind::Srgb(v)) =
                t.scheme_color(&format!("accent{}", i + 1)).map(|c| &c.kind)
            {
                *slot = *v;
            }
        }
    }
    out
}

/// A slide-safe design spec: chart templates of types a slide chart part cannot hold (chartex)
/// keep the chart's type.
pub(crate) fn slide_spec(
    spec: &crate::chart_design::DesignSpec,
    c: &Chart,
) -> crate::chart_design::DesignSpec {
    let mut spec = spec.clone();
    if let Some(t) = spec.template.as_mut() {
        if bo_sheet::chart::plot_for(&t.kind).kind.is_ex() != is_ex(c) || t.kind == "combo" {
            bo_sheet::chart::type_name(c).clone_into(&mut t.kind);
        }
    }
    spec
}

/// Gallery of chart `id` on `slide` (previews drawn with the deck's theme accents).
pub fn chart_gallery(
    pres: &Presentation,
    slide: usize,
    id: u32,
    w: f64,
    h: f64,
) -> Option<serde_json::Value> {
    let placed = place_slide(pres, slide);
    let p = find(&placed, id)?;
    let n = node_at(pres, slide, &p.path)?;
    let part = chart_part_of(pres, slide, n)?;
    let c = bo_xlsx::chart_write::parse_chart_part(pres.part_data(&part)?, &part)?;
    Some(gallery_for(&c, &theme_accents(pres), w, h))
}

/// Gallery of chart `c` with previews drawn in the theme `accents` (shared with BlueDoc).
pub(crate) fn gallery_for(c: &Chart, accents: &[u32; 6], w: f64, h: f64) -> serde_json::Value {
    crate::chart_design::gallery(c, accents, w, h, &accent_color(accents))
}

/// A new chart as the Insert Chart window shows it before it is inserted (`chartPreview`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSpec {
    /// Chart type (`column`, `line`, `waterfall`, …).
    pub kind: String,
    /// Series by series, the types of the kind `comboCustom`.
    #[serde(default)]
    pub combo: Option<Vec<ComboSeries>>,
    /// Chart title.
    #[serde(default)]
    pub title: Option<String>,
    /// Data grid; absent = the sample grid.
    #[serde(default)]
    pub data: Option<ChartData>,
    /// Chart template to format the chart with.
    #[serde(default)]
    pub template: Option<bo_sheet::chart_style::ChartTemplate>,
    /// Titles the template adds.
    #[serde(default)]
    pub texts: bo_sheet::chart_style::LayoutTexts,
    /// Width in points.
    pub width: f64,
    /// Height in points.
    pub height: f64,
}

/// The picture (SVG) of the chart `spec` would insert, with `look` as the formatting of a chart
/// without a template.
pub(crate) fn preview(
    spec: PreviewSpec,
    accents: &[u32; 6],
    look: fn(&mut Chart, Option<&str>),
) -> R<String> {
    let (w, h) = (
        spec.width.clamp(40.0, 1200.0),
        spec.height.clamp(30.0, 900.0),
    );
    let plain = spec.template.is_none();
    let (mut c, _) = new_chart(
        (&spec.kind, spec.combo.as_deref()),
        spec.title,
        None,
        spec.data,
        spec.template,
        spec.texts,
        accents,
    )?;
    if plain {
        look(&mut c, None);
    }
    Ok(bo_sheet::chart_style::picture_svg(
        &c,
        w,
        h,
        &accent_color(accents),
    ))
}

/// Chart colours of a theme whose accents are `accents`.
fn accent_color(
    accents: &[u32; 6],
) -> impl Fn(Option<&bo_model::sheet::ChartColor>, usize) -> bo_render::Rgba + '_ {
    move |c, i| {
        use bo_model::sheet::ChartColor;
        let rgb = match c {
            Some(ChartColor::Rgb(v)) => *v,
            Some(ChartColor::Scheme(name)) => match name
                .strip_prefix("accent")
                .and_then(|k| k.parse::<usize>().ok())
            {
                Some(k) if (1..=6).contains(&k) => accents[k - 1],
                _ => return bo_sheet::chart::default_color(c, i),
            },
            Some(ChartColor::SchemeMod(name, mods)) => match name
                .strip_prefix("accent")
                .and_then(|k| k.parse::<usize>().ok())
            {
                Some(k) if (1..=6).contains(&k) => {
                    bo_model::sheet::apply_color_mods(accents[k - 1], mods)
                }
                _ => return bo_sheet::chart::default_color(c, i),
            },
            None => accents[i % 6],
        };
        bo_render::Rgba((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255)
    }
}

pub(crate) fn legend_of(l: &str) -> R<Option<String>> {
    match l {
        "none" => Ok(None),
        "r" | "l" | "t" | "b" | "tr" => Ok(Some(l.to_owned())),
        _ => Err(EditError::Refused("badChart")),
    }
}

/// A new chart of type `kind` with its data grid (the sample grid by default), legend (bottom,
/// right for pies, `none` = no legend), title and chart template; shared with BlueDoc.
pub(crate) fn new_chart(
    (kind, combo): (&str, Option<&[ComboSeries]>),
    title: Option<String>,
    legend: Option<&str>,
    data: Option<ChartData>,
    template: Option<bo_sheet::chart_style::ChartTemplate>,
    texts: bo_sheet::chart_style::LayoutTexts,
    accents: &[u32; 6],
) -> R<(Chart, ChartData)> {
    let mut d = clean(data.unwrap_or_else(default_data))?;
    let plots = match combo {
        Some(list) => {
            chart_kinds::in_order(list, &mut d)
                .ok_or(EditError::Refused("badChart"))?
                .0
        }
        None => plots_of(kind, None, &d)?,
    };
    let legend = match legend {
        Some(l) => legend_of(l)?,
        None => Some(
            if kind == "pie" || kind == "doughnut" {
                "r"
            } else {
                "b"
            }
            .into(),
        ),
    };
    let mut c = Chart {
        title: title.filter(|t| !t.is_empty()),
        plots,
        legend,
        ..Chart::default()
    };
    bo_sheet::chart::view_for_type(&mut c);
    if let Some(t) = template {
        let design = crate::chart_design::DesignSpec {
            template: Some(t),
            texts,
            ..crate::chart_design::DesignSpec::default()
        };
        let design = slide_spec(&design, &c);
        crate::chart_design::apply(&mut c, &design, accents)
            .map_err(|_| EditError::Refused("badChart"))?;
    }
    Ok((c, d))
}

/// Write chart `c` (its data `d`) to a new chart part of its family (§21.2.2.29 chartSpace or
/// [MS-ODRAWXML] 2.24 `cx:chartSpace`) related from `slide`, and return the XML of a graphic frame
/// `id` showing it at `(x, y, cx, cy)` EMU: a §19.3.1.21 graphicFrame, for chartex in an
/// `mc:AlternateContent` choice with a text fallback.
fn new_chart_frame(
    tx: &mut Tx<'_>,
    slide: usize,
    id: u32,
    (x, y, cx, cy): (i64, i64, i64, i64),
    c: &Chart,
    d: &ChartData,
) -> R<String> {
    let ex = is_ex(c);
    let part = build::unique_part(
        tx.pres,
        if ex {
            "/ppt/charts/chartEx"
        } else {
            "/ppt/charts/chart"
        },
        "xml",
    );
    store(tx, &part, c, d)?;
    let s = tx
        .pres
        .slides
        .get(slide)
        .ok_or(EditError::Refused("noSlide"))?;
    let rid = (1..=s.info.rels.len() + 1)
        .map(|n| format!("rId{n}"))
        .find(|id| s.info.rels.iter().all(|r| &r.id != id))
        .unwrap_or_default();
    let xml = if ex {
        // [MS-ODRAWXML] 2.24: the frame in an mc:AlternateContent choice with a text fallback.
        bo_pptx::chartex_frame::new_frame_xml(
            id,
            &format!("Chart {id}"),
            (x, y, cx, cy),
            &rid,
            bo_xlsx::chartex::requires(c.plots.first().map(|p| &p.kind)),
            "Biểu đồ mở rộng (chartex): cần ứng dụng hỗ trợ để hiển thị.",
        )
    } else {
        format!(
            concat!(
                r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="{id}" name="Chart {id}"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr>"#,
                r#"<p:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></p:xfrm>"#,
                r#"<a:graphic><a:graphicData uri="{uri}"><c:chart xmlns:c="{c}" xmlns:r="{r}" r:id="{rid}"/></a:graphicData></a:graphic></p:graphicFrame>"#
            ),
            id = id,
            x = x,
            y = y,
            cx = cx,
            cy = cy,
            uri = bo_drawingml::chart::URI_CHART,
            c = NS_C,
            r = NS_R,
            rid = rid,
        )
    };
    let target = format!("../charts/{}", part.rsplit('/').next().unwrap_or_default());
    let rel_type = if ex {
        bo_xlsx::chartex::REL_CHARTEX.to_owned()
    } else {
        format!("{}chart", bo_pptx::RELATIONSHIP_NS)
    };
    tx.fields(slide, |f| {
        f.rels.push(Rel {
            id: rid.clone(),
            rel_type: rel_type.clone(),
            target,
            external: false,
        });
    })?;
    Ok(xml)
}

/// Remove a preserved part, if it is there.
fn remove_part(tx: &mut Tx<'_>, name: &str) -> R<()> {
    if let Some(i) = tx
        .pres
        .parts
        .iter()
        .position(|p| p.name.eq_ignore_ascii_case(name))
    {
        let old = tx.pres.parts[i].clone();
        tx.op(super::ops::SlideOp::Parts {
            index: i,
            remove: vec![old],
            insert: vec![],
        })?;
    }
    Ok(())
}

/// Does any slide still relate to part `name`?
fn part_in_use(pres: &Presentation, name: &str) -> bool {
    pres.slides.iter().any(|s| {
        s.info.rels.iter().any(|r| {
            !r.external
                && bo_opc::resolve_target(&s.info.part_name, &r.target).eq_ignore_ascii_case(name)
        })
    })
}

/// A change between the classic (c:) and the chartex (cx:) families: the chart moves to a new part
/// of the other family and the frame at `path` is rebuilt around it, keeping its id, name,
/// description, place and size (so its animations and its place in the stacking order stay). The
/// old part, its relationships and its embedded workbook go when no other slide uses them.
fn switch_family(
    tx: &mut Tx<'_>,
    slide: usize,
    path: &[usize],
    old_part: &str,
    was: &Chart,
    (c, d, order): (&Chart, &ChartData, &[usize]),
) -> R<()> {
    let Some(ShapeNode::Frame(old)) = node_at(tx.pres, slide, path).cloned() else {
        return Err(EditError::Refused("noChart"));
    };
    let GraphicContent::Other(gd) = &old.content else {
        return Err(EditError::Refused("noChart"));
    };
    let old_rid = bo_drawingml::chart::chart_rel_id(gd).ok_or(EditError::Refused("noChart"))?;
    let (x, y) = old.xfrm.off.unwrap_or((0, 0));
    let (cx, cy) = old.xfrm.ext.unwrap_or((1, 1));
    let xml = new_chart_frame(tx, slide, old.nv.id, (x, y, cx, cy), c, d)?;
    let Some(ShapeNode::Frame(mut f)) = build::node(&xml) else {
        return Err(EditError::Refused("badChart"));
    };
    f.nv = old.nv.clone();
    f.xfrm = old.xfrm.clone();
    tx.replace_node(slide, path, ShapeNode::Frame(f))?;
    // The new chart takes the workbook of the old one, with the changed cells.
    let new_part = node_at(tx.pres, slide, path).and_then(|n| chart_part_of(tx.pres, slide, n));
    let book = |tx: &Tx<'_>, p: &str| super::chart_source::book_of(tx.pres, p).map(|b| b.1);
    if let Some((part, from, to)) =
        new_part.and_then(|p| Some((p.clone(), book(tx, old_part)?, book(tx, &p)?)))
    {
        let source = (tx.pres.parts.iter())
            .find(|p| p.name.eq_ignore_ascii_case(&from))
            .filter(|p| super::chart_book::keeps(&p.data));
        if let Some((data, ct)) = source.map(|p| (p.data.clone(), p.content_type.clone())) {
            let ct = ct.as_deref().unwrap_or(CT_XLSX);
            match from.rsplit_once('.').map(|(_, ext)| ext) {
                Some(ext) if !to.to_ascii_lowercase().ends_with(&ext.to_ascii_lowercase()) => {
                    replace_book(tx, &part, &to, (ext, ct), data)?;
                }
                _ => put_part(tx, &to, Some(ct), data)?,
            }
            super::chart_book::write_data(tx, &part, (was, c), d, order, (None, false))?;
        }
    }
    tx.fields(slide, |fl| fl.rels.retain(|r| r.id != old_rid))?;
    if !part_in_use(tx.pres, old_part) {
        let book = read_rels(tx.pres, old_part)
            .into_iter()
            .find(|r| r.rel_type == REL_PACKAGE && r.mode == TargetMode::Internal)
            .map(|r| bo_opc::resolve_target(old_part, &r.target));
        remove_part(tx, old_part)?;
        remove_part(tx, &bo_opc::rels_part_name(old_part))?;
        if let Some(b) = book {
            remove_part(tx, &b)?;
        }
    }
    Ok(())
}

/// Has chart `part` a workbook that cannot be changed?
fn chart_locked(tx: &Tx<'_>, part: &str) -> bool {
    super::chart_source::book_of(tx.pres, part)
        .and_then(|(_, name)| tx.pres.part_data(&name))
        .is_some_and(super::chart_book::locked)
}

/// The look of a new chart on a slide, measured on the reference app: series in the theme's
/// accents, 12 pt grey text under a larger title, light grey lines, narrow bars with a gap
/// between them (§21.2.2.75 gapWidth, §21.2.2.131 overlap).
pub(crate) fn first_look(c: &mut Chart, legend: Option<&str>) {
    let (title, asked) = (c.title.clone(), c.legend.clone());
    bo_sheet::chart::insert_look(c, None);
    c.title = title;
    if legend.is_some() {
        c.legend = asked;
    }
    let f = &mut c.format;
    f.palette = (1..=6)
        .map(|n| bo_model::sheet::ChartColor::Scheme(format!("accent{n}")))
        .collect();
    let grey = |part: i32| {
        Some(bo_model::sheet::ChartColor::SchemeMod(
            "tx1".into(),
            vec![
                ("lumMod".into(), part * 1_000),
                ("lumOff".into(), (100 - part) * 1_000),
            ],
        ))
    };
    f.text_color = grey(65);
    f.grid_color = grey(15);
    f.axis_line = grey(15);
    f.font_size = Some(1_197);
    f.title_size = Some(1_862);
    // §21.2.2.49 majorTickMark: only the categories of an area chart have marks.
    let area = c.plots.first().is_some_and(|p| p.kind == ChartKind::Area);
    if !area {
        c.axes.cat.major_tick = Some("none".into());
    }
    c.axes.val.major_tick = Some("none".into());
    // Lines 2.25 pt wide, 1.5 pt in a scatter chart; slices parted by the background.
    let kind = c.plots.first().map(|p| p.kind.clone());
    c.format.line_w = Some(if chart_kinds::numeric(c) {
        19_050
    } else {
        28_575
    });
    if let Some(ChartKind::Pie | ChartKind::Doughnut | ChartKind::OfPie) = kind {
        c.format.outline = Some(bo_model::sheet::ChartColor::Scheme("bg1".into()));
        c.format.outline_w = 19_050;
    }
    bo_sheet::chart::scatter_look(c);
}

/// The look of a new chart in a document, measured on the reference app: the formatting a chart gets
/// on a sheet ([`bo_sheet::chart::sheet_look`]: 9 pt grey text, 14 pt title, light grey lines, white
/// area in a light grey frame). The title and a legend asked for (`legend`) stay.
pub(crate) fn document_look(c: &mut Chart, legend: Option<&str>) {
    let (title, asked) = (c.title.clone(), c.legend.clone());
    bo_sheet::chart::insert_look(c, None);
    c.title = title;
    if legend.is_some() {
        c.legend = asked;
    }
    bo_sheet::chart::sheet_look(c);
    // §21.2.2.49 majorTickMark: the categories of an area chart have marks.
    if c.plots.first().is_some_and(|p| p.kind == ChartKind::Area) {
        c.axes.cat.major_tick = None;
    }
}

/// Insert a chart on the current slide.
pub fn cmd_insert_chart(tx: &mut Tx<'_>, sel: &mut SlideSel, spec: NewChart<'_>) -> R<()> {
    let rect = spec.rect;
    let plain = spec.template.is_none();
    let (mut c, d) = new_chart(
        (spec.kind, spec.combo.as_deref()),
        spec.title,
        spec.legend.as_deref(),
        spec.data,
        spec.template,
        spec.texts,
        &theme_accents(tx.pres),
    )?;
    if plain {
        first_look(&mut c, spec.legend.as_deref());
    }
    let slide = sel.slide;
    let (sw, sh) = slide_size(tx.pres);
    // Two thirds of the slide wide and 3 : 2, in the middle (measured).
    let w = (sw * 2.0 / 3.0).min(sh * 1.2);
    let h = w * 2.0 / 3.0;
    let r = rect.unwrap_or(super::geom::Rect {
        x: (sw - w) / 2.0,
        y: (sh - h) / 2.0,
        w,
        h,
    });
    let id = next_shape_id(tx.pres, slide);
    let emu = |pt: f64| (pt * super::geom::EMU_PT).round() as i64;
    let frame = (emu(r.x), emu(r.y), emu(r.w.max(1.0)), emu(r.h.max(1.0)));
    let xml = new_chart_frame(tx, slide, id, frame, &c, &d)?;
    insert_top(tx, sel, build::node(&xml))
}

/// Puts the number of each series of `c` in place of its reference, which is written anew anyway;
/// the first column of the grid each has (the sizes of bubbles are a column of their own).
fn number_series(c: &mut Chart) -> Vec<usize> {
    let mut first = Vec::new();
    let mut at = 0;
    for p in &mut c.plots {
        for s in &mut p.series {
            s.val_ref = Some(first.len().to_string());
            first.push(at);
            at += 1 + usize::from(p.kind == ChartKind::Bubble);
        }
    }
    first
}

/// Which column each one of the grid of `c` was before ([`number_series`]).
fn columns_now(c: &Chart, first: &[usize]) -> Vec<usize> {
    let mut out = Vec::new();
    for p in &c.plots {
        for s in &p.series {
            let was = (s.val_ref.as_deref())
                .and_then(|n| first.get(n.parse::<usize>().ok()?))
                .map_or(usize::MAX, |i| *i);
            out.push(was);
            if p.kind == ChartKind::Bubble {
                out.push(was.saturating_add(1));
            }
        }
    }
    out
}

/// Chart `c` changed by `spec` (type, title, legend, data, design) with its data grid; shared
/// with BlueDoc. A formatting-only change keeps the plots and their colours. With them, where each
/// series was before.
pub(crate) fn edit_chart(
    mut c: Chart,
    spec: &ChartSpec,
    accents: &[u32; 6],
) -> R<(Chart, ChartData, Vec<usize>)> {
    let mut d = clean(spec.data.clone().unwrap_or_else(|| data_of(&c)))?;
    let before = c.plots.first().map(|p| p.kind.clone());
    // Formatting only (CORE-CHART-007): the chart keeps its plots and their own colours.
    if spec.kind.is_none()
        && spec.title.is_none()
        && spec.legend.is_none()
        && spec.data.is_none()
        && spec.combo.is_none()
    {
        if spec.design.is_empty() {
            return Err(EditError::Refused("noChange"));
        }
        let design = slide_spec(&spec.design, &c);
        let columns = number_series(&mut c);
        crate::chart_design::apply(&mut c, &design, accents)
            .map_err(|_| EditError::Refused("badChart"))?;
        // A series on another axis is in another group: the columns are in the order of the groups.
        let order = columns_now(&c, &columns);
        let d = clean(data_of(&c))?;
        // The data is rewritten into the embedded workbook: the references follow it.
        let refs = chart_kinds::references(&c, &d);
        for (s, r) in c.plots.iter_mut().flat_map(|p| &mut p.series).zip(refs) {
            s.name_ref = r.name_ref;
            s.cat_ref = r.cat_ref;
            s.val_ref = r.val_ref;
            s.size_ref = r.size_ref.or(s.size_ref.take());
        }
        return Ok((c, d, order));
    }
    let kind = spec
        .kind
        .clone()
        .unwrap_or_else(|| kind_name(&c).to_owned());
    let kind = if kind == "other" {
        "column".to_owned()
    } else {
        kind
    };
    // A change between the classic (c:) and chartex (cx:) families needs a new part of the other
    // kind: the callers write one (`switch_family`, BlueDoc's new chart part).
    let grouping = c.plots.first().and_then(|p| p.grouping.clone());
    let fresh = series_of(&d);
    let from = (spec.from.as_ref())
        .filter(|f| spec.data.is_some() && f.cols.len() == d.series.len())
        .map(|f| f.cols.clone());
    let was_at = |i: usize| match &from {
        // A new series was nowhere.
        Some(cols) => cols.get(i).copied().flatten().unwrap_or(usize::MAX),
        None => i,
    };
    let mut order: Vec<usize> = (0..d.series.len()).map(was_at).collect();
    let count: usize = c.plots.iter().map(|p| p.series.len()).sum();
    // The series asked for one by one, or those of a combination whose grid got more or fewer.
    let list = spec.combo.clone().or_else(|| {
        let mut old = chart_kinds::combo_of(&c).filter(|_| spec.kind.is_none())?;
        let last = old.last().cloned()?;
        (old.len() != fresh.len()).then(|| {
            old.resize(fresh.len().max(old.len()), last.clone());
            (0..fresh.len())
                .map(|i| old.get(was_at(i)).unwrap_or(&last).clone())
                .collect()
        })
    });
    if spec.kind.is_none()
        && list.is_none()
        && c.plots.len() > 1
        && count == fresh.len()
        && !is_ex(&c)
    {
        // New data for a chart of several groups (a combination, a series on the secondary axis):
        // the groups stay, each series takes its column of the grid.
        for (s, n) in c.plots.iter_mut().flat_map(|p| &mut p.series).zip(fresh) {
            s.point_labels.retain(|(i, _)| *i < n.values.len());
            s.name = n.name;
            s.name_ref = n.name_ref;
            s.cat_ref = n.cat_ref;
            s.val_ref = n.val_ref;
            s.categories = n.categories;
            s.values = n.values;
        }
    } else {
        // The series are rebuilt from the grid: their element options (trend lines, error bars,
        // data labels, markers) and those of their group (lines, overlap) stay with them.
        let old = c.plots.clone();
        let old_series: Vec<ChartSeries> = old.iter().flat_map(|p| p.series.clone()).collect();
        c.plots = match list {
            Some(l) => {
                let (plots, moved) =
                    chart_kinds::in_order(&l, &mut d).ok_or(EditError::Refused("badChart"))?;
                order = moved.into_iter().map(was_at).collect();
                plots
            }
            None => plots_of(&kind, grouping, &d)?,
        };
        let own: Vec<_> = lines_of(&c);
        let bubbles = c.plots.iter().any(|p| p.kind == ChartKind::Bubble);
        let carried: Vec<usize> = if bubbles && from.is_some() {
            // Each has a second column with its sizes.
            order.iter().step_by(2).map(|i| i / 2).collect()
        } else {
            order.clone()
        };
        crate::chart_elements::carry_series_options(&mut c, &old_series, &carried);
        if spec.kind.is_some() || spec.combo.is_some() {
            // A type brings its own markers and lines.
            for (s, (marker, smooth, no_line)) in
                c.plots.iter_mut().flat_map(|p| &mut p.series).zip(own)
            {
                (s.marker, s.smooth, s.no_line) = (marker, smooth, no_line);
            }
        }
        for p in &mut c.plots {
            let same = |o: &&ChartPlot| p.kind == o.kind && p.three_d == o.three_d;
            let on_axis = old.iter().filter(same).find(|o| o.secondary == p.secondary);
            if let Some(o) = on_axis.or_else(|| old.iter().find(same)) {
                p.drop_lines = o.drop_lines;
                p.hi_low_lines = o.hi_low_lines;
                p.overlap = o.overlap;
                if p.kind == ChartKind::Line {
                    p.flag = o.flag;
                }
            }
        }
    }
    bo_sheet::chart::view_for_type(&mut c);
    bo_sheet::chart::labels_for_type(&mut c, before.as_ref());
    if let Some(t) = &spec.title {
        c.title = Some(t.clone()).filter(|t| !t.is_empty());
    }
    if let Some(l) = &spec.legend {
        c.legend = legend_of(l)?;
    }
    if !spec.design.is_empty() {
        let design = slide_spec(&spec.design, &c);
        crate::chart_design::apply(&mut c, &design, accents)
            .map_err(|_| EditError::Refused("badChart"))?;
    }
    c.dirty = true;
    Ok((c, d, order))
}

/// The markers and lines of the series of `c`.
fn lines_of(c: &Chart) -> Vec<(Option<bo_model::sheet::Marker>, bool, bool)> {
    c.plots
        .iter()
        .flat_map(|p| &p.series)
        .map(|s| (s.marker.clone(), s.smooth, s.no_line))
        .collect()
}

/// Change the type, title, legend or data of chart `id` (default: the selected one).
pub fn cmd_set_chart(tx: &mut Tx<'_>, sel: &SlideSel, id: Option<u32>, spec: &ChartSpec) -> R<()> {
    let id = match (id, sel.ids.as_slice()) {
        (Some(i), _) => i,
        (None, [i]) => *i,
        _ => return Err(EditError::Refused("noChart")),
    };
    let placed = place_slide(tx.pres, sel.slide);
    let p = find(&placed, id).ok_or(EditError::Refused("noChart"))?;
    let n = node_at(tx.pres, sel.slide, &p.path).ok_or(EditError::Refused("noChart"))?;
    let part = chart_part_of(tx.pres, sel.slide, n).ok_or(EditError::Refused("noChart"))?;
    let data = tx
        .pres
        .part_data(&part)
        .ok_or(EditError::Refused("noChart"))?;
    let c =
        bo_xlsx::chart_write::parse_chart_part(data, &part).ok_or(EditError::Refused("noChart"))?;
    let was_ex = is_ex(&c);
    let old = c.clone();
    let (mut c, d, order) = edit_chart(c, spec, &theme_accents(tx.pres))?;
    let design = &spec.design;
    let reset = (design.elements.as_ref()).is_some_and(|e| e.reset.as_deref() == Some("chartArea"));
    if (reset || design.style.is_some())
        && bo_sheet::chart_style::style_of(&c.format) == Some("standard")
    {
        // A new chart on a slide shows what is behind it, one on a sheet has a fill and a frame.
        (c.format.chart_fill, c.format.chart_line) = (None, None);
    }
    if is_ex(&c) != was_ex {
        if chart_locked(tx, &part) && spec.data.is_some() {
            return Err(EditError::Refused(super::chart_book::LOCKED));
        }
        return switch_family(tx, sel.slide, &p.path, &part, &old, (&c, &d, &order));
    }
    if spec.data.is_none() && super::chart_source::keep_source(tx, &part, &old, &c, &order)? {
        return Ok(());
    }
    if super::chart_book::write_data(
        tx,
        &part,
        (&old, &c),
        &d,
        &order,
        (spec.from.as_ref(), spec.data.is_some()),
    )? {
        return Ok(());
    }
    store(tx, &part, &c, &d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_names() {
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(25), "Z");
        assert_eq!(col_name(26), "AA");
        assert_eq!(col_name(27), "AB");
        assert_eq!(col_name(701), "ZZ");
        assert_eq!(col_name(702), "AAA");
    }

    #[test]
    fn a_new_chart_has_the_first_style() {
        for kind in ["column", "bar", "line", "pie", "scatter", "combo"] {
            let mut c = Chart {
                plots: plots_of(kind, None, &default_data()).unwrap(),
                ..Chart::default()
            };
            first_look(&mut c, None);
            let back = bo_xlsx::chart_write::parse_chart_part(&chart_xml(&c, "rId1"), "/c.xml");
            let style = bo_sheet::chart_style::style_of(&back.unwrap().format);
            assert_eq!(style, Some("standard"), "{kind}");
            // Picking it again changes nothing.
            let was = c.format.clone();
            assert!(bo_sheet::chart_style::apply_style(&mut c, "standard"));
            if kind == "column" {
                assert_eq!(c.format, was);
            }
        }
    }

    #[test]
    fn a_type_change_brings_the_labels_of_the_type() {
        let c = Chart {
            plots: plots_of("column", None, &default_data()).unwrap(),
            ..Chart::default()
        };
        let accents = [0; 6];
        for (kind, value) in [("treemap", false), ("sunburst", false), ("funnel", true)] {
            let spec = ChartSpec {
                kind: Some(kind.into()),
                ..ChartSpec::default()
            };
            let (new, ..) = edit_chart(c.clone(), &spec, &accents).unwrap();
            let labels = new.format.data_labels.unwrap();
            assert_eq!((labels.value, labels.category), (value, !value), "{kind}");
        }
    }

    #[test]
    fn grid_is_normalised() {
        let d = clean(ChartData {
            categories: vec!["a".into(), "b".into()],
            series: vec![SeriesData {
                name: "s".into(),
                values: vec![Some(1.0), Some(f64::NAN), Some(3.0)],
            }],
        })
        .unwrap();
        assert_eq!(d.series[0].values, vec![Some(1.0), None]);
        assert!(clean(ChartData::default()).is_err());
        let s = series_of(&d);
        assert_eq!(s[0].val_ref.as_deref(), Some("Sheet1!$B$2:$B$3"));
        assert_eq!(s[0].cat_ref.as_deref(), Some("Sheet1!$A$2:$A$3"));
    }
}
