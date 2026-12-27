//! Table Design and Table Layout (ECMA-376 Part 1, §21.1.3): predefined styles and their
//! options, shading, borders and effects, text direction and margins of cells, row and column
//! sizes, splitting cells. A command works on the selected cells, or on the whole table when
//! its frame is selected; the selection stays. One command is one undo step.

use super::geom::{place_slide, EMU_PT};
use super::ops::{self, Tx};
use super::shape_paint::{
    color_of, fill_of, line_patch, new_fill, picture_rid, put_effect, read_effects, EffectKind,
    PaintColor, PaintEffect, PaintFill, PaintLine,
};
use super::table::{self, TableSel};
use super::text::{self, FormatState, TextFormat};
use super::{
    build, cell_shape, edit_table, ensure_part, find, format_state_at, refuse, shape_box,
    shape_props, table_of, whole_table, EditError, Outcome, SlideEditResult, SlideSel, R,
};
use crate::{Engine, EngineError};
use bo_drawingml::color::{resolve, ColorContext};
use bo_drawingml::props::{parse_effects, write_effects, write_fill, write_line};
use bo_model::slide::{
    CellProps, Color, Extra, Fill, GradientShade, GraphicContent, GridCol, Line, Presentation,
    ShapeNode, Table, TableCell, TableRow, TextBody, XmlElement, XmlNode,
};
use bo_pptx::inherit::{clr_map_of, theme_of, Level};
use bo_pptx::table_presets::{Family, PLAIN, PRESETS};
use bo_pptx::table_style::{self, Flags};
use bo_text::FontManager;
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

/// What Table > Select selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SelectWhat {
    /// The frame.
    Table,
    /// The columns of the selected cells.
    Column,
    /// Their rows.
    Row,
}

/// A table command (JSON bridge, ADR-0008). Lengths are points.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
#[allow(clippy::large_enum_variant)] // short-lived, one per command
pub enum TableCommand {
    /// Query: the style gallery, drawn with the options of the selected table.
    TableStyles,
    /// Give the table style `id` (§21.1.3.15 tableStyleId); `None` clears the table.
    SetTableStyleId {
        /// Style GUID.
        #[serde(default)]
        id: Option<String>,
        /// Shading and borders set on cells stay.
        #[serde(default)]
        keep: bool,
    },
    /// Shading of the selected cells; `None`: the style's.
    TableCellFill {
        /// The fill.
        #[serde(default)]
        fill: Option<PaintFill>,
    },
    /// What is behind the cells (the fill of §21.1.3.15 tblPr); `None`: the style's.
    TableBackground {
        /// The fill.
        #[serde(default)]
        fill: Option<PaintFill>,
    },
    /// Borders of the selected cells.
    TableBorders {
        /// `all`, `outside`, `inside`, `insideH`, `insideV`, `top`, `bottom`, `left`, `right`,
        /// `diagDown`, `diagUp` or `none`.
        which: String,
        /// The pen; without it the borders are taken away.
        #[serde(default)]
        pen: Option<Pen>,
    },
    /// Text box of the selected cells; what is left out stays.
    TableCells {
        /// §20.1.10.59 ST_TextAnchoringType: `t`, `ctr` or `b`.
        #[serde(default)]
        anchor: Option<String>,
        /// §20.1.10.82 ST_TextVerticalType.
        #[serde(default)]
        vert: Option<String>,
        /// Left, top, right, bottom.
        #[serde(default)]
        margins: Option<[f64; 4]>,
    },
    /// Height of the rows and width of the columns of the selected cells.
    TableCellSize {
        /// Row height.
        #[serde(default)]
        height: Option<f64>,
        /// Column width.
        #[serde(default)]
        width: Option<f64>,
    },
    /// The same height for the selected rows, or the same width for the selected columns.
    TableDistribute {
        /// Rows (else columns).
        rows: bool,
    },
    /// Size of the table; its rows and columns keep their proportions.
    TableSize {
        /// Height.
        #[serde(default)]
        height: Option<f64>,
        /// Width.
        #[serde(default)]
        width: Option<f64>,
    },
    /// Move the line after column (or row) `index` by `by`.
    TableMoveLine {
        /// Shape id of the table.
        id: u32,
        /// A line between columns.
        column: bool,
        /// Column or row before the line.
        index: usize,
        /// Points to the right or down.
        by: f64,
        /// The left or upper border of the table instead (`index` 0): the first column or row
        /// takes what is dragged, the others stay where they are.
        #[serde(default)]
        outer: bool,
    },
    /// Column `index` just as wide as its text needs.
    TableFitColumn {
        /// Shape id of the table.
        id: u32,
        /// Column.
        index: usize,
    },
    /// Divide each selected cell.
    TableSplitCells {
        /// Rows it becomes.
        rows: usize,
        /// Columns it becomes.
        cols: usize,
    },
    /// Join the two cells beside a line (the eraser).
    TableEraseLine {
        /// Shape id of the table.
        id: u32,
        /// A line between columns.
        column: bool,
        /// Column or row before the line.
        index: usize,
        /// Row or column it is erased at.
        at: usize,
    },
    /// A stroke of the table pen from one point of the slide to another: it paints the lines it
    /// follows and divides the cells it crosses.
    TableDraw {
        /// Shape id of the table.
        id: u32,
        /// Where it starts.
        from: [f64; 2],
        /// Where it ends.
        to: [f64; 2],
        /// The pen.
        pen: Pen,
    },
    /// Effect of the whole table (§20.1.8.26 effectLst of tblPr).
    TableEffect {
        /// New shadow or reflection.
        #[serde(default)]
        effect: Option<PaintEffect>,
        /// Which one to take away.
        #[serde(default)]
        clear: Option<EffectKind>,
    },
    /// Bevel of the selected cells (§21.1.3.1 cell3D); `None`: taken away.
    TableCellBevel {
        /// §20.1.10.9 `ST_BevelPresetType`.
        #[serde(default)]
        preset: Option<String>,
    },
    /// WordArt style of the text of the selected cells; `None`: cleared.
    TableWordArt {
        /// 0-based style.
        #[serde(default)]
        style: Option<usize>,
    },
    /// Fill and outline of the letters of the selected cells.
    TableTextPaint {
        /// The fill.
        #[serde(default)]
        fill: Option<PaintFill>,
        /// The outline; what is left out stays.
        #[serde(default)]
        line: Option<PaintLine>,
    },
    /// Select rows, columns or the whole table.
    TableSelectPart {
        /// What.
        what: SelectWhat,
    },
}

/// Pen of the borders (§20.1.2.2.24 ln).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pen {
    /// Colour.
    pub color: PaintColor,
    /// Points.
    pub width: f64,
    /// §20.1.10.48 ST_PresetLineDashVal.
    #[serde(default)]
    pub dash: Option<String>,
}

const COMMANDS: &[&str] = &[
    "tableStyles",
    "setTableStyleId",
    "tableCellFill",
    "tableBackground",
    "tableBorders",
    "tableCells",
    "tableCellSize",
    "tableDistribute",
    "tableSize",
    "tableMoveLine",
    "tableFitColumn",
    "tableSplitCells",
    "tableEraseLine",
    "tableDraw",
    "tableEffect",
    "tableCellBevel",
    "tableWordArt",
    "tableTextPaint",
    "tableSelectPart",
];

impl TableCommand {
    /// Parses a JSON command when it is one of these.
    pub fn parse(json: &str) -> Option<crate::Result<TableCommand>> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        COMMANDS
            .contains(&v.get("cmd")?.as_str()?)
            .then(|| serde_json::from_value(v).map_err(|e| EngineError::BadCommand(e.to_string())))
    }
}

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

/// The selected table for the ribbon; a value is left out when the cells differ.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[allow(clippy::struct_excessive_bools)] // The six options of a table style.
pub struct TableFormat {
    /// Shape id.
    pub id: u32,
    /// Rows and columns.
    pub size: [usize; 2],
    /// Style (§21.1.3.15 tableStyleId).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    /// Header row.
    pub first_row: bool,
    /// Total row.
    pub last_row: bool,
    /// First column.
    pub first_col: bool,
    /// Last column.
    pub last_col: bool,
    /// Banded rows.
    pub band_row: bool,
    /// Banded columns.
    pub band_col: bool,
    /// Height of the selected rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_height: Option<f64>,
    /// Width of the selected columns.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub col_width: Option<f64>,
    /// Height of the table.
    pub height: f64,
    /// Its width.
    pub width: f64,
    /// Proportions kept.
    pub lock_aspect: bool,
    /// Anchor of the text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    /// Text direction.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vert: Option<String>,
    /// Left, top, right, bottom margins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margins: Option<[f64; 4]>,
    /// More than one cell is selected.
    pub can_merge: bool,
    /// Rows and columns of the selected cells, merged ones counted once.
    pub picked: [usize; 2],
    /// Effects of the table.
    pub effects: Vec<PaintEffect>,
    /// Bevel of the first selected cell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bevel: Option<String>,
}

/// The grid of a table of the slide: for View Gridlines and for dragging its lines.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableGrid {
    /// Shape id.
    pub id: u32,
    /// Left and top of the table, slide points.
    pub at: [f64; 2],
    /// Column widths.
    pub cols: Vec<f64>,
    /// Row heights.
    pub rows: Vec<f64>,
    /// Edges without a border, `[x0, y0, x1, y1]` from the corner of the table.
    pub plain: Vec<[f64; 4]>,
}

pub(super) fn table_grids(
    pres: &Presentation,
    slide: usize,
    placed: &[super::geom::Placed],
) -> Vec<TableGrid> {
    // Tables are never in a group.
    placed
        .iter()
        .filter_map(|p| match ops::node_at(pres, slide, &p.path)? {
            ShapeNode::Frame(f) => match &f.content {
                GraphicContent::Table(t) => Some(TableGrid {
                    id: p.id,
                    at: [p.b.cx - p.b.w / 2.0, p.b.cy - p.b.h / 2.0],
                    cols: t.grid.iter().map(|c| pt(c.w)).collect(),
                    rows: t.rows.iter().map(|r| pt(r.h)).collect(),
                    plain: bo_pptx::table_plain_edges(pres, slide, t),
                }),
                GraphicContent::Other(_) => None,
            },
            _ => None,
        })
        .collect()
}

/// One value of all items, `None` when they differ.
fn common<T: PartialEq>(mut it: impl Iterator<Item = T>) -> Option<T> {
    let first = it.next()?;
    it.all(|v| v == first).then_some(first)
}

fn pt(emu: i64) -> f64 {
    (emu as f64 / EMU_PT * 100.0).round() / 100.0
}

/// State of the selected table: of the cells `sel`, else of all.
pub(super) fn table_format(
    pres: &Presentation,
    sel: &SlideSel,
    cells: Option<TableSel>,
) -> Option<TableFormat> {
    let s = cells.or_else(|| whole_table(pres, sel))?.norm();
    let t = table_of(pres, sel.slide, s.id)?;
    let (rows, cols) = table::dims(&t);
    let placed = place_slide(pres, sel.slide);
    let node = ops::node_at(pres, sel.slide, &find(&placed, s.id)?.path)?;
    let (f, style) = table_style::table_props(t.props.as_ref());
    let props: Vec<CellProps> = anchors_in(&t, s)
        .into_iter()
        .map(|(r, c)| t.rows[r].cells[c].props.clone().unwrap_or_default())
        .collect();
    // Lines between the cells: as many as there are different edges to start at.
    let starts = anchors_in(&t, s);
    let count = |of: fn(&(usize, usize)) -> usize| {
        let mut v: Vec<usize> = starts.iter().map(of).collect();
        v.sort_unstable();
        v.dedup();
        v.len()
    };
    let picked = [count(|c| c.0), count(|c| c.1)];
    let map = clr_map_of(pres, Level::Slide(sel.slide));
    let cx = colors(pres, sel.slide, &map);
    let look = table_style::table_look(pres, cx.theme, t.props.as_ref());
    let (w, h) = table::size(&t);
    Some(TableFormat {
        id: s.id,
        size: [rows, cols],
        style,
        first_row: f.first_row,
        last_row: f.last_row,
        first_col: f.first_col,
        last_col: f.last_col,
        band_row: f.band_row,
        band_col: f.band_col,
        row_height: common(t.rows.iter().take(s.r1 + 1).skip(s.r0).map(|r| pt(r.h))),
        col_width: common(t.grid.iter().take(s.c1 + 1).skip(s.c0).map(|c| pt(c.w))),
        height: pt(h),
        width: pt(w),
        lock_aspect: shape_box::aspect_locked(node),
        anchor: common(
            props
                .iter()
                .map(|p| p.anchor.clone().unwrap_or_else(|| "t".into())),
        ),
        vert: common(
            props
                .iter()
                .map(|p| bo_pptx::cell_vert(p).unwrap_or("horz").to_owned()),
        ),
        margins: common(props.iter().map(margins)),
        can_merge: props.len() > 1,
        picked,
        effects: read_effects(Some(&look.effects), None, &cx),
        bevel: props.first().and_then(|p| {
            let cell = &p.extra.iter().find(|e| e.xml.local() == "cell3D")?.xml;
            let b = cell.elements().find(|e| e.local() == "bevel")?;
            Some(b.attr("prst").unwrap_or("circle").to_owned())
        }),
    })
}

fn colors<'a>(
    pres: &'a Presentation,
    slide: usize,
    map: &'a [(String, String)],
) -> ColorContext<'a> {
    ColorContext {
        theme: theme_of(pres, Level::Slide(slide)),
        clr_map: map,
        ph_clr: None,
    }
}

/// §21.1.3.17 tcPr margins, by default 0.1" at the sides and 0.05" above and below.
fn margins(p: &CellProps) -> [f64; 4] {
    [
        pt(p.mar_l.unwrap_or(91_440)),
        pt(p.mar_t.unwrap_or(45_720)),
        pt(p.mar_r.unwrap_or(91_440)),
        pt(p.mar_b.unwrap_or(45_720)),
    ]
}

/// The selected cells: of the table being edited, or all of a selected one.
pub(super) fn cells_of(
    pres: &Presentation,
    sel: &SlideSel,
    cells: Option<TableSel>,
) -> Option<TableSel> {
    cells.or_else(|| whole_table(pres, sel)).map(TableSel::norm)
}

/// Text of the first selected cell.
pub(super) fn first_text(pres: &Presentation, slide: usize, s: TableSel) -> Option<TextBody> {
    let t = table_of(pres, slide, s.id)?;
    let &(r, c) = anchors_in(&t, s).first()?;
    t.rows.get(r)?.cells.get(c)?.text.clone()
}

/// Cells of the selection that are not covered by another.
fn anchors_in(t: &Table, s: TableSel) -> Vec<(usize, usize)> {
    table::anchors(t)
        .into_iter()
        .filter(|&(r, c, _, _)| r >= s.r0 && r <= s.r1 && c >= s.c0 && c <= s.c1)
        .map(|(r, c, _, _)| (r, c))
        .collect()
}

// ---------------------------------------------------------------------------
// Style gallery
// ---------------------------------------------------------------------------

/// A style of the gallery.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TableStyleOut {
    /// GUID.
    pub id: String,
    /// `custom` (defined by the deck), `document`, `light`, `medium` or `dark`.
    pub group: &'static str,
    /// Look: `plain`, `grid`, `themed1`, …, `dark2`; empty for a style of the deck.
    pub look: &'static str,
    /// Its accent colour, 0 for the text colour.
    pub accent: u8,
    /// Name the deck gives it.
    pub name: String,
    /// Drawing of a 5 × 5 table, 60 × 40.
    pub svg: String,
}

fn look_name(f: Family) -> (&'static str, &'static str) {
    match f {
        Family::Plain => ("document", "plain"),
        Family::Grid => ("document", "grid"),
        Family::Themed1 => ("document", "themed1"),
        Family::Themed2 => ("document", "themed2"),
        Family::Light1 => ("light", "light1"),
        Family::Light2 => ("light", "light2"),
        Family::Light3 => ("light", "light3"),
        Family::Medium1 => ("medium", "medium1"),
        Family::Medium2 => ("medium", "medium2"),
        Family::Medium3 => ("medium", "medium3"),
        Family::Medium4 => ("medium", "medium4"),
        Family::Dark1 => ("dark", "dark1"),
        Family::Dark2 => ("dark", "dark2"),
    }
}

/// Colour of a fill in a small drawing: a gradient by its middle stop.
fn flat_color(f: Option<&Fill>) -> Option<&Color> {
    match f? {
        Fill::Solid(c) => Some(c),
        Fill::Gradient(g) => g.stops.get(g.stops.len() / 2).map(|s| &s.color),
        Fill::Pattern(p) => p.fg.as_ref(),
        Fill::None | Fill::Picture(_) | Fill::Group => None,
    }
}

/// Width and height of the drawing of a style: five rows of five cells and the last line.
const PREVIEW: (usize, usize) = (71, 51);

/// What `fill` paints the `w × h` rectangle at (x, y) with: a colour with its opacity, or a
/// gradient added to `out` (§20.1.8.33 gradFill; a path gradient runs from its middle).
fn svg_fill(
    out: &mut String,
    fill: Option<&Fill>,
    cx: &ColorContext<'_>,
    grads: &mut usize,
) -> Option<String> {
    let paint = |c: &Color| {
        let r = resolve(c, cx);
        let a = (r.a * 100.0).round() / 100.0;
        (format!("#{:06X}", r.to_hex() & 0x00FF_FFFF), a)
    };
    let Some(Fill::Gradient(g)) = fill else {
        let (rgb, a) = paint(flat_color(fill)?);
        return Some(format!(r#"fill="{rgb}" fill-opacity="{a}""#));
    };
    *grads += 1;
    let id = *grads;
    let around = matches!(g.shade, Some(GradientShade::Path { .. }));
    let tag = if around {
        let _ = write!(out, r#"<radialGradient id="g{id}" r=".7">"#);
        "radialGradient"
    } else {
        let ang = match g.shade {
            Some(GradientShade::Linear { ang, .. }) => ang,
            _ => 0,
        };
        let a = (f64::from(ang) / 60_000.0).to_radians();
        let (dx, dy) = (a.cos() / 2.0, a.sin() / 2.0);
        let _ = write!(
            out,
            r#"<linearGradient id="g{id}" x1="{:.2}" y1="{:.2}" x2="{:.2}" y2="{:.2}">"#,
            0.5 - dx,
            0.5 - dy,
            0.5 + dx,
            0.5 + dy
        );
        "linearGradient"
    };
    for s in &g.stops {
        let (rgb, a) = paint(&s.color);
        let at = f64::from(s.pos) / 100_000.0;
        let _ = write!(
            out,
            r#"<stop offset="{at}" stop-color="{rgb}" stop-opacity="{a}"/>"#
        );
    }
    let _ = write!(out, "</{tag}>");
    Some(format!(r#"fill="url(#g{id})""#))
}

fn style_svg(st: &table_style::TableStyle, f: Flags, cx: &ColorContext<'_>) -> String {
    const N: usize = 5;
    const W: usize = 14;
    const H: usize = 10;
    let hex = |c: &Color| {
        let r = resolve(c, cx);
        (
            format!("#{:06X}", r.to_hex() & 0x00FF_FFFF),
            (r.a * 100.0).round() / 100.0,
        )
    };
    let (vw, vh) = PREVIEW;
    let mut grads = 0;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {vw} {vh}" shape-rendering="crispEdges">"#
    );
    // The page the table lies on.
    let (page, _) = hex(&Color::scheme("bg1"));
    let _ = write!(out, r#"<path d="M0 0h{vw}v{vh}h-{vw}z" fill="{page}"/>"#);
    if let Some(p) = svg_fill(&mut out, st.background.fill.as_ref(), cx, &mut grads) {
        let _ = write!(
            out,
            r#"<path d="M0 0h{}v{}h-{}z" {p}/>"#,
            N * W,
            N * H,
            N * W
        );
    }
    let looks: Vec<_> = (0..N * N)
        .map(|i| table_style::cell_style(st, f, i / N, i % N, N, N))
        .collect();
    for (i, look) in looks.iter().enumerate() {
        if let Some(p) = svg_fill(&mut out, look.0.as_ref(), cx, &mut grads) {
            let (x, y) = (i % N * W, i / N * H);
            let _ = write!(out, r#"<path d="M{x} {y}h{W}v{H}h-{W}z" {p}/>"#);
        }
    }
    let text = Color::scheme("tx1");
    for (i, (_, color, _, _, sides)) in looks.iter().enumerate() {
        let (x, y) = (i % N * W, i / N * H);
        for (k, l) in sides.iter().enumerate() {
            let Some(l) = l else { continue };
            let Some(c) = flat_color(l.fill.as_ref()) else {
                continue;
            };
            let (rgb, a) = hex(c);
            // One pixel wide on the pixel after the edge.
            let d = match k {
                0 => format!("M{x} {y}v{H}h1v-{H}z"),
                1 => format!("M{} {y}v{H}h1v-{H}z", x + W),
                2 => format!("M{x} {y}h{W}v1h-{W}z"),
                _ => format!("M{x} {}h{W}v1h-{W}z", y + H),
            };
            let _ = write!(out, r#"<path d="{d}" fill="{rgb}" fill-opacity="{a}"/>"#);
        }
        // The text: a dash in every cell.
        let (rgb, _) = hex(color.as_ref().unwrap_or(&text));
        let _ = write!(
            out,
            r#"<path d="M{} {}h10v1h-10z" fill="{rgb}"/>"#,
            x + 2,
            y + H / 2
        );
    }
    out.push_str("</svg>");
    out
}

/// The gallery: the deck's own styles, then the predefined ones.
pub(super) fn gallery(
    pres: &Presentation,
    sel: &SlideSel,
    cells: Option<TableSel>,
) -> Vec<TableStyleOut> {
    let map = clr_map_of(pres, Level::Slide(sel.slide));
    let cx = colors(pres, sel.slide, &map);
    let flags = cells
        .map(|s| s.id)
        .or_else(|| super::single(&sel.ids))
        .and_then(|id| table_of(pres, sel.slide, id))
        .map_or(
            Flags {
                first_row: true,
                band_row: true,
                ..Flags::default()
            },
            |t| table_style::table_props(t.props.as_ref()).0,
        );
    let own = table_style::deck_styles(pres)
        .into_iter()
        .filter(|s| bo_pptx::table_presets::preset(&s.id).is_none())
        .map(|s| {
            let s = s.in_theme(cx.theme);
            TableStyleOut {
                group: "custom",
                look: "",
                accent: 0,
                svg: style_svg(&s, flags, &cx),
                id: s.id,
                name: s.name,
            }
        });
    let known = PRESETS.iter().map(|p| {
        let (group, look) = look_name(p.family);
        // A definition in the deck wins over the predefined one, as in the drawing.
        let st = table_style::resolve(pres, cx.theme, p.id);
        TableStyleOut {
            id: p.id.into(),
            group,
            look,
            accent: p.accent,
            name: p.name(),
            svg: style_svg(&st, flags, &cx),
        }
    });
    own.chain(known).collect()
}

// ---------------------------------------------------------------------------
// Changes
// ---------------------------------------------------------------------------

/// Rows made high enough for their text.
pub(super) fn fit_rows(tx: &mut Tx<'_>, slide: usize, id: u32, fonts: &mut FontManager) -> R<()> {
    let Some(t) = table_of(tx.pres, slide, id) else {
        return Ok(());
    };
    let needs: Vec<i64> = bo_pptx::table_row_needs(tx.pres, slide, &t, fonts)
        .into_iter()
        .map(|h| (h * EMU_PT).ceil() as i64)
        .collect();
    if t.rows.iter().zip(&needs).all(|(r, n)| r.h >= *n) {
        return Ok(());
    }
    let sel = SlideSel {
        slide,
        ids: Vec::new(),
    };
    edit_table(tx, &sel, id, |t| {
        for (r, n) in t.rows.iter_mut().zip(&needs) {
            r.h = r.h.max(*n);
        }
        true
    })
}

/// Moves the frame of a table (§19.3.1.21 graphicFrame, §19.3.1.53 xfrm).
fn shift_table(tx: &mut Tx<'_>, slide: usize, id: u32, (dx, dy): (i64, i64)) -> R<()> {
    let placed = place_slide(tx.pres, slide);
    let p = find(&placed, id).ok_or(EditError::Refused("noTable"))?;
    let mut n = super::node_clone(tx.pres, slide, &p.path)?;
    if let ShapeNode::Frame(f) = &mut n {
        let (x, y) = f.xfrm.off.unwrap_or_default();
        f.xfrm.off = Some((x + dx, y + dy));
        tx.replace_node(slide, &p.path, n)?;
    }
    Ok(())
}

/// Attribute `name` of `tcPr`.
fn set_attr(p: &mut CellProps, name: &str, v: Option<&str>) {
    p.attrs.retain(|(k, _)| k != name);
    if let Some(v) = v {
        p.attrs.push((name.into(), v.into()));
    }
}

const ANCHORS: [&str; 3] = ["t", "ctr", "b"];
const DIRECTIONS: [&str; 5] = ["horz", "vert", "vert270", "wordArtVert", "eaVert"];

fn set_text_box(
    t: &mut Table,
    s: TableSel,
    anchor: Option<&str>,
    vert: Option<&str>,
    margins: Option<[f64; 4]>,
) -> bool {
    if anchor.is_some_and(|a| !ANCHORS.contains(&a))
        || vert.is_some_and(|v| !DIRECTIONS.contains(&v))
    {
        return false;
    }
    for (r, c) in anchors_in(t, s) {
        let p = t.rows[r].cells[c]
            .props
            .get_or_insert_with(Default::default);
        if let Some(a) = anchor {
            p.anchor = (a != "t").then(|| a.to_owned());
        }
        if let Some(v) = vert {
            set_attr(p, "vert", Some(v).filter(|v| *v != "horz"));
        }
        if let Some(m) = margins {
            let [l, top, right, b] =
                m.map(|v| Some((v.clamp(0.0, 1584.0) * EMU_PT).round() as i64));
            (p.mar_l, p.mar_t, p.mar_r, p.mar_b) = (l, top, right, b);
        }
    }
    true
}

/// Formats the text of the selected cells (their anchor and direction too).
pub(super) fn format_cells(tx: &mut Tx<'_>, sel: &SlideSel, s: TableSel, f: &TextFormat) -> R<()> {
    let t = table_of(tx.pres, sel.slide, s.id).ok_or(EditError::Refused("noTable"))?;
    let s = s.norm();
    let cells = anchors_in(&t, s);
    let Some(first) = cells.first() else {
        return refuse("noTable");
    };
    let state: FormatState = format_state_at(tx.pres, sel.slide, &cell_shape(&t, *first), None);
    edit_table(tx, sel, s.id, |t| {
        if let TextFormat::Body { anchor, vert, .. } = f {
            return set_text_box(t, s, anchor.as_deref(), vert.as_deref(), None);
        }
        for (r, c) in &cells {
            let tb = t.rows[*r].cells[*c]
                .text
                .get_or_insert_with(TextBody::default);
            text::apply_format(tb, f, &state, state.size.unwrap_or(18.0));
        }
        true
    })
}

/// The pen as a line; `None`: a line that is not drawn (it hides the style's).
fn pen_line(pen: Option<&Pen>) -> R<Line> {
    let mut l = Line {
        w: Some(12_700),
        cap: Some("flat".into()),
        cmpd: Some("sng".into()),
        algn: Some("ctr".into()),
        fill: Some(Fill::None),
        ..Line::default()
    };
    if let Some(p) = pen {
        l.fill = Some(Fill::Solid(color_of(&p.color)?));
        super::shape_paint::line_patch(&super::shape_paint::PaintLine {
            width: Some(p.width.clamp(0.25, 100.0)),
            dash: Some(p.dash.clone().unwrap_or_else(|| "solid".into())),
            ..Default::default()
        })?(&mut l);
    }
    Ok(l)
}

/// Positions of `lnTlToBr` and `lnBlToTr` among the children of `tcPr` (§21.1.3.17).
const DIAGONALS: [(&str, u16); 2] = [("a:lnTlToBr", 4), ("a:lnBlToTr", 5)];

fn set_diagonal(p: &mut CellProps, i: usize, l: Option<&Line>) {
    let (name, key) = DIAGONALS[i];
    p.extra.retain(|e| e.xml.name != name);
    if let Some(l) = l {
        p.extra.push(Extra {
            key,
            xml: write_line(l, name),
        });
        p.extra.sort_by_key(|e| e.key);
    }
}

/// Borders `which` of the cells `s`; both cells beside a line get it.
fn set_borders(t: &mut Table, s: TableSel, which: &str, pen: Option<&Line>, line: &Line) -> bool {
    table::normalize(t);
    let (rows, cols) = table::dims(t);
    let on = |inner: bool, first: bool, last: bool, names: [&str; 3]| {
        let [inside, start, end] = names;
        match which {
            "all" | "none" => true,
            "outside" => first || last,
            "inside" => inner,
            w => (w == inside && inner) || (w == start && first) || (w == end && last),
        }
    };
    let known = [
        "all", "none", "outside", "inside", "insideH", "insideV", "top", "bottom", "left", "right",
        "diagDown", "diagUp",
    ];
    if !known.contains(&which) {
        return false;
    }
    let put = |t: &mut Table, r: usize, c: usize, side: usize| {
        // The cell seen there, and the covered one the line is next to.
        for (r, c) in [(r, c), table::anchor_of(t, r, c)] {
            let p = t.rows[r].cells[c]
                .props
                .get_or_insert_with(Default::default);
            let slot = [&mut p.ln_l, &mut p.ln_r, &mut p.ln_t, &mut p.ln_b];
            for (i, x) in slot.into_iter().enumerate() {
                if i == side {
                    *x = Some(line.clone());
                }
            }
        }
    };
    for r in s.r0..=s.r1 {
        for k in s.c0..=s.c1 + 1 {
            let (first, last) = (k == s.c0, k == s.c1 + 1);
            let split = k > 0 && k < cols;
            if split && table::anchor_of(t, r, k - 1) == table::anchor_of(t, r, k) {
                continue;
            }
            if on(!first && !last, first, last, ["insideV", "left", "right"]) {
                if k > 0 {
                    put(t, r, k - 1, 1);
                }
                if k < cols {
                    put(t, r, k, 0);
                }
            }
        }
    }
    for c in s.c0..=s.c1 {
        for k in s.r0..=s.r1 + 1 {
            let (first, last) = (k == s.r0, k == s.r1 + 1);
            let split = k > 0 && k < rows;
            if split && table::anchor_of(t, k - 1, c) == table::anchor_of(t, k, c) {
                continue;
            }
            if on(!first && !last, first, last, ["insideH", "top", "bottom"]) {
                if k > 0 {
                    put(t, k - 1, c, 3);
                }
                if k < rows {
                    put(t, k, c, 2);
                }
            }
        }
    }
    for (r, c) in anchors_in(t, s) {
        let p = t.rows[r].cells[c]
            .props
            .get_or_insert_with(Default::default);
        match which {
            "diagDown" => set_diagonal(p, 0, pen),
            "diagUp" => set_diagonal(p, 1, pen),
            "none" => (0..2).for_each(|i| set_diagonal(p, i, None)),
            _ => {}
        }
    }
    true
}

/// `parts` numbers of the sum `total`, as even as whole numbers can be.
fn even(total: i64, parts: usize) -> Vec<i64> {
    let n = parts as i64;
    (0..n)
        .map(|i| total * (i + 1) / n - total * i / n)
        .collect()
}

/// Cuts column `c` after `left` EMU: every cell over it spans one more column.
fn cut_col(t: &mut Table, c: usize, left: i64) {
    for (r, a, rs, cs) in table::anchors(t) {
        if a > c || a + cs <= c {
            continue;
        }
        t.rows[r].cells[a].grid_span = Some((cs + 1) as u32);
        for k in r..r + rs {
            let like = t.rows[k].cells[c].clone();
            let mut cell = table::empty_cell(Some(&like));
            cell.h_merge = Some(true);
            cell.v_merge = (k > r).then_some(true);
            t.rows[k].cells.insert(c + 1, cell);
        }
    }
    let w = t.grid[c].w;
    t.grid[c].w = left;
    t.grid.insert(
        c + 1,
        GridCol {
            w: w - left,
            extra: Vec::new(),
        },
    );
}

/// Cuts row `r` after `top` EMU.
fn cut_row(t: &mut Table, r: usize, top: i64) {
    let mut cells: Vec<TableCell> = t.rows[r]
        .cells
        .iter()
        .map(|c| table::empty_cell(Some(c)))
        .collect();
    for (a, c, rs, cs) in table::anchors(t) {
        if a > r || a + rs <= r {
            continue;
        }
        t.rows[a].cells[c].row_span = Some((rs + 1) as u32);
        for (k, cell) in cells.iter_mut().enumerate().take(c + cs).skip(c) {
            cell.v_merge = Some(true);
            cell.h_merge = (k > c).then_some(true);
        }
    }
    let h = t.rows[r].h;
    t.rows[r].h = top;
    t.rows.insert(
        r + 1,
        TableRow {
            h: h - top,
            cells,
            extra: Vec::new(),
        },
    );
}

/// Grid lines `parts` equal pieces of `n` tracks from `at` begin at: existing ones when there
/// are enough of them, else `cut` adds the missing ones.
fn pieces(
    t: &mut Table,
    at: usize,
    n: usize,
    parts: usize,
    size: impl Fn(&Table, usize) -> i64,
    cut: impl Fn(&mut Table, usize, i64),
) -> Vec<usize> {
    if n >= parts {
        return (0..=parts).map(|k| at + k * n / parts).collect();
    }
    let total: i64 = (at..at + n).map(|i| size(t, i)).sum();
    let mut out = vec![at];
    let mut end = 0;
    for part in even(total, parts).into_iter().take(parts - 1) {
        end += part;
        // The track holding that place.
        let (mut i, mut from) = (at, 0);
        while i + 1 < t.grid.len().max(t.rows.len()) && from + size(t, i) < end {
            from += size(t, i);
            i += 1;
        }
        // A line within half a point of it is taken.
        if (from + size(t, i) - end).abs() > 6350 && end - from > 6350 {
            cut(t, i, end - from);
            out.push(i + 1);
        } else if end - from <= 6350 {
            out.push(i);
        } else {
            out.push(i + 1);
        }
    }
    out
}

/// Divides the cell at (r, c) into `rows` × `cols`.
fn split_cell(t: &mut Table, r: usize, c: usize, rows: usize, cols: usize) {
    let span = |t: &Table| {
        let a = &t.rows[r].cells[c];
        (
            a.row_span.unwrap_or(1).max(1) as usize,
            a.grid_span.unwrap_or(1).max(1) as usize,
        )
    };
    let (rs, cs) = span(t);
    let mut xs = pieces(
        t,
        c,
        cs,
        cols,
        |t, i| t.grid.get(i).map_or(0, |g| g.w),
        cut_col,
    );
    let mut ys = pieces(
        t,
        r,
        rs,
        rows,
        |t, i| t.rows.get(i).map_or(0, |g| g.h),
        cut_row,
    );
    let (rs, cs) = span(t);
    xs.truncate(cols);
    ys.truncate(rows);
    xs.push(c + cs);
    ys.push(r + rs);
    regroup(t, &ys, &xs);
}

/// Makes one cell of each field between the row lines `ys` and the column lines `xs`.
fn regroup(t: &mut Table, ys: &[usize], xs: &[usize]) {
    for y in ys.windows(2) {
        for x in xs.windows(2) {
            for k in y[0]..y[1] {
                for j in x[0]..x[1] {
                    let cell = &mut t.rows[k].cells[j];
                    let first = (k, j) == (y[0], x[0]);
                    let many = |n: usize| (first && n > 1).then_some(n as u32);
                    cell.row_span = many(y[1] - y[0]);
                    cell.grid_span = many(x[1] - x[0]);
                    cell.v_merge = (k > y[0]).then_some(true);
                    cell.h_merge = (j > x[0]).then_some(true);
                }
            }
        }
    }
}

/// Divides the cell at (r, c) `at` EMU from its top (its left for `column`).
fn divide(t: &mut Table, (r, c): (usize, usize), column: bool, at: i64) {
    let a = &t.rows[r].cells[c];
    let mut rs = a.row_span.unwrap_or(1).max(1) as usize;
    let mut cs = a.grid_span.unwrap_or(1).max(1) as usize;
    let (first, n) = if column { (c, cs) } else { (r, rs) };
    let size = |t: &Table, i: usize| if column { t.grid[i].w } else { t.rows[i].h };
    let (mut i, mut from) = (first, 0);
    while i + 1 < first + n && from + size(t, i) <= at {
        from += size(t, i);
        i += 1;
    }
    // On a line it covers already: that one; else a new one.
    let line = if (at - from).abs() <= LINE_NEAR && i > first {
        i
    } else {
        if column {
            cut_col(t, i, at - from);
            cs += 1;
        } else {
            cut_row(t, i, at - from);
            rs += 1;
        }
        i + 1
    };
    if column {
        regroup(t, &[r, r + rs], &[c, line, c + cs]);
    } else {
        regroup(t, &[r, line, r + rs], &[c, c + cs]);
    }
}

/// How near a stroke is to a line it follows, EMU (3 points).
const LINE_NEAR: i64 = 38_100;

/// A stroke from `a` to `b` (EMU from the corner of the table).
fn draw_stroke(t: &mut Table, id: u32, a: [i64; 2], b: [i64; 2], line: &Line) -> bool {
    table::normalize(t);
    let column = (b[1] - a[1]).abs() > (b[0] - a[0]).abs();
    // Along the stroke, and across it.
    let (along, across) = if column { (1, 0) } else { (0, 1) };
    let place = i64::midpoint(a[across], b[across]);
    let (start, end) = (a[along].min(b[along]), a[along].max(b[along]));
    let edges = |sizes: Vec<i64>| {
        let mut out = vec![0];
        for v in sizes {
            out.push(out[out.len() - 1] + v);
        }
        out
    };
    let lines = |t: &Table| {
        let ws = edges(t.grid.iter().map(|g| g.w).collect());
        let hs = edges(t.rows.iter().map(|r| r.h).collect());
        if column {
            (ws, hs)
        } else {
            (hs, ws)
        }
    };
    let (at, pos) = lines(t);
    // The tracks the stroke runs over: at least half of each, or where a click is.
    let over = |pos: &[i64]| -> Vec<usize> {
        (0..pos.len() - 1)
            .filter(|&i| {
                let part = end.min(pos[i + 1]) - start.max(pos[i]);
                part * 2 >= pos[i + 1] - pos[i] || (pos[i] <= start && end < pos[i + 1])
            })
            .collect()
    };
    let tracks = over(&pos);
    let near = at.iter().position(|v| (v - place).abs() <= LINE_NEAR);
    let paint = |t: &mut Table, k: usize, i: usize| {
        // The cell before the line, or the first one after it.
        let (n, which) = if column {
            (t.grid.len(), if k == 0 { "left" } else { "right" })
        } else {
            (t.rows.len(), if k == 0 { "top" } else { "bottom" })
        };
        let track = k.saturating_sub(1).min(n - 1);
        let (r, c) = if column { (i, track) } else { (track, i) };
        let s = TableSel {
            id,
            r0: r,
            c0: c,
            r1: r,
            c1: c,
        };
        set_borders(t, s, which, Some(line), line)
    };
    if let Some(k) = near {
        for i in &tracks {
            paint(t, k, *i);
        }
        return !tracks.is_empty();
    }
    if end - start <= LINE_NEAR || place < 0 || place > at[at.len() - 1] {
        return false;
    }
    let mut cells = std::collections::BTreeSet::new();
    let track = at.windows(2).position(|w| w[0] <= place && place < w[1]);
    let Some(track) = track else { return false };
    for i in &tracks {
        let (r, c) = if column { (*i, track) } else { (track, *i) };
        cells.insert(table::anchor_of(t, r, c));
    }
    for (r, c) in cells.iter().rev() {
        let before = at[if column { *c } else { *r }];
        // Cells already cut along the same line cover it now.
        divide(t, (*r, *c), column, place - before);
    }
    let (at, _) = lines(t);
    if let Some(k) = at.iter().position(|v| (v - place).abs() <= 1) {
        for i in tracks {
            paint(t, k, i);
        }
    }
    true
}

/// Lengths scaled to the sum `total`.
fn scale(sizes: &mut [&mut i64], total: i64) {
    let old: i64 = sizes.iter().map(|v| **v).sum();
    if old <= 0 {
        return;
    }
    let (mut before, mut done) = (0, 0);
    for v in sizes {
        before += **v;
        let end = (i128::from(before) * i128::from(total) / i128::from(old)) as i64;
        **v = end - done;
        done = end;
    }
}

/// A child of `tblPr` put where its sequence wants it (§21.1.3.15: fill, effects, style,
/// extLst); `same` says which children it replaces.
fn set_tbl_child(
    t: &mut Table,
    same: impl Fn(&XmlElement) -> bool,
    new: Option<XmlElement>,
    before: &[&str],
) {
    let p = t.props.get_or_insert_with(|| XmlElement::new("a:tblPr"));
    p.children
        .retain(|c| !matches!(c, XmlNode::Element(e) if same(e)));
    if let Some(x) = new {
        let at = p
            .children
            .iter()
            .position(|c| matches!(c, XmlNode::Element(e) if before.contains(&e.local())))
            .unwrap_or(p.children.len());
        p.children.insert(at, XmlNode::Element(x));
    }
}

const AFTER_FILL: [&str; 5] = [
    "effectLst",
    "effectDag",
    "tableStyle",
    "tableStyleId",
    "extLst",
];

/// Narrowest column, EMU.
const MIN_COL: i64 = 63_500;
const MAX_LEN: f64 = 4000.0;

fn length(v: f64) -> i64 {
    (v.clamp(0.0, MAX_LEN) * EMU_PT).round() as i64
}

/// Width the text of column `c` needs, EMU.
fn column_need(tx: &Tx<'_>, slide: usize, t: &Table, c: usize, fonts: &mut FontManager) -> i64 {
    let mut wide = t.clone();
    wide.grid[c].w = length(MAX_LEN);
    let mut need: f64 = 0.0;
    for (r, a, _, cs) in table::anchors(t) {
        if a != c || cs > 1 {
            continue;
        }
        // Aligned to the left, the end of a line is its width.
        if let Some(tb) = &mut wide.rows[r].cells[c].text {
            for p in &mut tb.paragraphs {
                p.props.get_or_insert_with(Default::default).algn = Some("l".into());
            }
        }
        let right = wide.rows[r].cells[c]
            .props
            .as_ref()
            .and_then(|p| p.mar_r)
            .unwrap_or(91_440);
        if let Some((g, _, turn)) =
            bo_pptx::table_cell_text_geometry(tx.pres, slide, &wide, r, c, fonts)
        {
            if turn != 0.0 {
                need = need.max(g.content_height);
                continue;
            }
            let end = g.lines.iter().map(|l| l.right).fold(0.0, f64::max);
            need = need.max(end + right as f64 / EMU_PT);
        }
    }
    ((need * EMU_PT).ceil() as i64 + 1).max(MIN_COL)
}

/// Applies `cmd` to the cells `s`; the selection it leaves.
#[allow(clippy::too_many_lines)]
fn change(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    cmd: &TableCommand,
    s: TableSel,
    fonts: &mut FontManager,
) -> R<TableSel> {
    let mut next = s;
    let mut old: Vec<String> = Vec::new();
    match cmd {
        TableCommand::SetTableStyleId { id, keep } => {
            let id = id.as_deref().unwrap_or(PLAIN);
            if let Some(part) = build::table_style_part(tx.pres, id)? {
                ensure_part(tx, part)?;
            }
            edit_table(tx, sel, s.id, |t| {
                shape_props::set_style_id(t, id);
                if !keep {
                    for p in t
                        .rows
                        .iter_mut()
                        .flat_map(|r| &mut r.cells)
                        .filter_map(|c| c.props.as_mut())
                    {
                        old.extend(picture_rid(p.fill.as_ref()));
                        p.fill = None;
                        (p.ln_l, p.ln_r, p.ln_t, p.ln_b) = (None, None, None, None);
                        (0..2).for_each(|i| set_diagonal(p, i, None));
                    }
                }
                true
            })?;
        }
        TableCommand::TableCellFill { fill } => {
            let fill = match fill {
                Some(f) => Some(new_fill(tx, sel.slide, f)?),
                None => None,
            };
            edit_table(tx, sel, s.id, |t| {
                for (r, c) in anchors_in(t, s) {
                    let p = t.rows[r].cells[c]
                        .props
                        .get_or_insert_with(Default::default);
                    old.extend(picture_rid(p.fill.as_ref()));
                    p.fill.clone_from(&fill);
                }
                true
            })?;
        }
        TableCommand::TableBackground { fill } => {
            let fill = match fill {
                Some(f) => Some(write_fill(&new_fill(tx, sel.slide, f)?)),
                None => None,
            };
            edit_table(tx, sel, s.id, |t| {
                set_tbl_child(
                    t,
                    |e| bo_drawingml::props::is_fill(&e.name),
                    fill,
                    &AFTER_FILL,
                );
                true
            })?;
        }
        TableCommand::TableBorders { which, pen } => {
            let line = pen_line(pen.as_ref())?;
            edit_table(tx, sel, s.id, |t| {
                set_borders(t, s, which, pen.as_ref().map(|_| &line), &line)
            })?;
        }
        TableCommand::TableCells {
            anchor,
            vert,
            margins,
        } => edit_table(tx, sel, s.id, |t| {
            set_text_box(t, s, anchor.as_deref(), vert.as_deref(), *margins)
        })?,
        TableCommand::TableCellSize { height, width } => edit_table(tx, sel, s.id, |t| {
            if let Some(h) = height {
                for r in &mut t.rows[s.r0..=s.r1] {
                    r.h = length(*h);
                }
            }
            if let Some(w) = width {
                for c in &mut t.grid[s.c0..=s.c1] {
                    c.w = length(*w).max(MIN_COL);
                }
            }
            true
        })?,
        TableCommand::TableDistribute { rows } => edit_table(tx, sel, s.id, |t| {
            // One row or column alone has nothing to share with: all of them.
            if *rows {
                let all = s.r0 == s.r1;
                let part = if all {
                    &mut t.rows[..]
                } else {
                    &mut t.rows[s.r0..=s.r1]
                };
                let sizes = even(part.iter().map(|r| r.h).sum(), part.len());
                part.iter_mut().zip(sizes).for_each(|(r, h)| r.h = h);
            } else {
                let all = s.c0 == s.c1;
                let part = if all {
                    &mut t.grid[..]
                } else {
                    &mut t.grid[s.c0..=s.c1]
                };
                let sizes = even(part.iter().map(|c| c.w).sum(), part.len());
                part.iter_mut().zip(sizes).for_each(|(c, w)| c.w = w);
            }
            true
        })?,
        TableCommand::TableSize { height, width } => {
            let placed = place_slide(tx.pres, sel.slide);
            let locked = find(&placed, s.id)
                .and_then(|p| ops::node_at(tx.pres, sel.slide, &p.path))
                .is_some_and(shape_box::aspect_locked);
            edit_table(tx, sel, s.id, |t| {
                let (w, h) = table::size(t);
                let (mut nw, mut nh) = (width.map(length), height.map(length));
                if locked && w > 0 && h > 0 {
                    let of =
                        |v: i64, a: i64, b: i64| (v as f64 * a as f64 / b as f64).round() as i64;
                    match (nw, nh) {
                        (Some(v), None) => nh = Some(of(v, h, w)),
                        (None, Some(v)) => nw = Some(of(v, w, h)),
                        _ => {}
                    }
                }
                if let Some(v) = nw {
                    let least = MIN_COL * t.grid.len() as i64;
                    scale(
                        &mut t.grid.iter_mut().map(|c| &mut c.w).collect::<Vec<_>>(),
                        v.max(least),
                    );
                }
                if let Some(v) = nh {
                    scale(
                        &mut t.rows.iter_mut().map(|r| &mut r.h).collect::<Vec<_>>(),
                        v,
                    );
                }
                true
            })?;
        }
        TableCommand::TableMoveLine {
            column,
            by,
            outer: true,
            ..
        } => {
            let by = (by.clamp(-MAX_LEN, MAX_LEN) * EMU_PT).round() as i64;
            let size = |tx: &Tx<'_>| {
                table_of(tx.pres, sel.slide, s.id)
                    .map(|t| table::size(&t))
                    .ok_or(EditError::Refused("noTable"))
            };
            let before = size(tx)?;
            edit_table(tx, sel, s.id, |t| {
                if *column {
                    let Some(c) = t.grid.first_mut() else {
                        return false;
                    };
                    c.w = (c.w - by).max(MIN_COL.min(c.w));
                } else {
                    let Some(r) = t.rows.first_mut() else {
                        return false;
                    };
                    r.h = (r.h - by).max(0);
                }
                true
            })?;
            fit_rows(tx, sel.slide, s.id, fonts)?;
            let after = size(tx)?;
            // The far border stays: a narrower column can also make rows higher.
            let to = if *column {
                (before.0 - after.0, 0)
            } else {
                (0, before.1 - after.1)
            };
            shift_table(tx, sel.slide, s.id, to)?;
        }
        TableCommand::TableMoveLine {
            column, index, by, ..
        } => {
            let by = (by.clamp(-MAX_LEN, MAX_LEN) * EMU_PT).round() as i64;
            edit_table(tx, sel, s.id, |t| {
                if !column {
                    let Some(r) = t.rows.get_mut(*index) else {
                        return false;
                    };
                    r.h = (r.h + by).max(0);
                    return true;
                }
                let Some(w) = t.grid.get(*index).map(|c| c.w) else {
                    return false;
                };
                // A line inside the table takes from the next column what it gives this one.
                let room = t
                    .grid
                    .get(index + 1)
                    .map_or(i64::MAX, |n| (n.w - MIN_COL).max(0));
                let by = by.max((MIN_COL - w).min(0)).min(room);
                t.grid[*index].w += by;
                if let Some(n) = t.grid.get_mut(index + 1) {
                    n.w -= by;
                }
                true
            })?;
        }
        TableCommand::TableFitColumn { index, .. } => {
            let t = table_of(tx.pres, sel.slide, s.id).ok_or(EditError::Refused("noTable"))?;
            if *index >= t.grid.len() {
                return refuse("tableEdit");
            }
            let need = column_need(tx, sel.slide, &t, *index, fonts);
            edit_table(tx, sel, s.id, |t| {
                t.grid[*index].w = need;
                true
            })?;
        }
        TableCommand::TableSplitCells { rows, cols } => {
            if !(1..=50).contains(rows) || !(1..=30).contains(cols) {
                return refuse("tableEdit");
            }
            edit_table(tx, sel, s.id, |t| {
                table::normalize(t);
                let before = table::dims(t);
                // From the end: the cells before stay where they are.
                for (r, c) in anchors_in(t, s).into_iter().rev() {
                    split_cell(t, r, c, *rows, *cols);
                }
                let (nr, nc) = table::dims(t);
                next.r1 += nr - before.0;
                next.c1 += nc - before.1;
                true
            })?;
        }
        TableCommand::TableEraseLine {
            column, index, at, ..
        } => edit_table(tx, sel, s.id, |t| {
            let (rows, cols) = table::dims(t);
            let (a, b) = if *column {
                ((*at, *index), (*at, index + 1))
            } else {
                ((*index, *at), (index + 1, *at))
            };
            if b.0 >= rows || b.1 >= cols {
                return false;
            }
            next = TableSel {
                r0: a.0,
                c0: a.1,
                r1: b.0,
                c1: b.1,
                ..s
            };
            table::merge(t, next)
        })?,
        TableCommand::TableDraw { from, to, pen, .. } => {
            let line = pen_line(Some(pen))?;
            let placed = place_slide(tx.pres, sel.slide);
            let b = find(&placed, s.id).ok_or(EditError::Refused("noTable"))?.b;
            let local = |p: &[f64; 2]| {
                [p[0] - (b.cx - b.w / 2.0), p[1] - (b.cy - b.h / 2.0)]
                    .map(|v| (v * EMU_PT).round() as i64)
            };
            let (from, to) = (local(from), local(to));
            edit_table(tx, sel, s.id, |t| draw_stroke(t, s.id, from, to, &line))?;
        }
        TableCommand::TableEffect { effect, clear } => {
            let theme = theme_of(tx.pres, Level::Slide(sel.slide)).cloned();
            let t = table_of(tx.pres, sel.slide, s.id).ok_or(EditError::Refused("noTable"))?;
            // The first change starts from the effects of the style.
            let mut list =
                table_style::table_look(tx.pres, theme.as_ref(), t.props.as_ref()).effects;
            match clear {
                Some(EffectKind::Shadow) => ["a:outerShdw", "a:innerShdw", "a:prstShdw"]
                    .iter()
                    .for_each(|n| super::effects::set_effect(&mut list, n, None)),
                Some(EffectKind::Reflection) => {
                    super::effects::set_effect(&mut list, "a:reflection", None);
                }
                Some(EffectKind::Glow | EffectKind::SoftEdge) => return refuse("badPreset"),
                None => {}
            }
            match effect {
                Some(e @ (PaintEffect::Shadow { .. } | PaintEffect::Reflection { .. })) => {
                    put_effect(&mut list, e)?;
                }
                Some(_) => return refuse("badPreset"),
                None => {}
            }
            let xml = write_effects(&list);
            debug_assert_eq!(parse_effects(&xml), list);
            edit_table(tx, sel, s.id, |t| {
                set_tbl_child(
                    t,
                    |e| matches!(e.local(), "effectLst" | "effectDag"),
                    Some(xml),
                    &AFTER_FILL[2..],
                );
                true
            })?;
        }
        TableCommand::TableCellBevel { preset } => {
            let el = match preset {
                Some(p) if !super::solid::is_bevel(p) => return refuse("badPreset"),
                Some(p) => {
                    let mut b = XmlElement::new("a:bevel");
                    b.attrs.push(("prst".into(), p.clone()));
                    let mut e = XmlElement::new("a:cell3D");
                    e.children.push(XmlNode::Element(b));
                    Some(e)
                }
                None => None,
            };
            edit_table(tx, sel, s.id, |t| {
                for (r, c) in anchors_in(t, s) {
                    let p = t.rows[r].cells[c]
                        .props
                        .get_or_insert_with(Default::default);
                    p.extra.retain(|e| e.xml.local() != "cell3D");
                    if let Some(xml) = el.clone() {
                        // After the lines of the cell (§21.1.3.17 tcPr).
                        p.extra.push(Extra { key: 6, xml });
                        p.extra.sort_by_key(|e| e.key);
                    }
                }
                true
            })?;
        }
        TableCommand::TableWordArt { style } => {
            super::style_cmds::word_art_text(&mut TextBody::default(), *style)?;
            each_text(tx, sel, s, &mut |tb| {
                // The style is known: checked above.
                let _ = super::style_cmds::word_art_text(tb, *style);
            })?;
        }
        TableCommand::TableTextPaint { fill, line } => {
            let fill = fill.as_ref().map(fill_of).transpose()?;
            let patch = line.as_ref().map(line_patch).transpose()?;
            each_text(tx, sel, s, &mut |tb| {
                super::effects::each_rpr(tb, &mut |rp| {
                    if fill.is_some() {
                        rp.fill.clone_from(&fill);
                    }
                    if let Some(p) = &patch {
                        p(rp.line.get_or_insert_with(Line::default));
                    }
                });
            })?;
        }
        TableCommand::TableStyles | TableCommand::TableSelectPart { .. } => {}
    }
    for rid in old {
        if super::picture::rel_part(tx.pres, sel.slide, &rid).is_some() {
            super::master::drop_rel_if_unused(tx, sel.slide, &rid)?;
        }
    }
    fit_rows(tx, sel.slide, s.id, fonts)?;
    Ok(next)
}

/// `f` on the text of every selected cell.
pub(super) fn each_text(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    s: TableSel,
    f: &mut dyn FnMut(&mut TextBody),
) -> R<()> {
    edit_table(tx, sel, s.id, |t| {
        for (r, c) in anchors_in(t, s) {
            if let Some(tb) = &mut t.rows[r].cells[c].text {
                f(tb);
            }
        }
        true
    })
}

impl Engine {
    /// Run a [`TableCommand`].
    pub fn slide_table_command(&mut self, cmd: &TableCommand) -> crate::Result<SlideEditResult> {
        let mut out = Outcome::default();
        // New part names of a collaborating replica never clash with another's.
        let _salt = build::salt_names(
            self.slide_collab
                .as_ref()
                .map(|c| build::salt_of(c.client_id())),
        );
        let query = matches!(cmd, TableCommand::TableStyles);
        {
            let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
            let fonts = &mut self.fonts;
            let ed = &mut self.slides;
            ed.clamp(pres);
            let whole = match cmd {
                TableCommand::TableMoveLine { id, .. }
                | TableCommand::TableFitColumn { id, .. }
                | TableCommand::TableDraw { id, .. }
                | TableCommand::TableEraseLine { id, .. } => {
                    ed.table.filter(|t| t.id == *id).or_else(|| {
                        let sel = SlideSel {
                            slide: ed.sel.slide,
                            ids: vec![*id],
                        };
                        whole_table(pres, &sel)
                    })
                }
                _ => ed.table.or_else(|| whole_table(pres, &ed.sel)),
            };
            match (cmd, whole.map(TableSel::norm)) {
                (TableCommand::TableStyles, _) => {}
                (_, None) => out.error = Some("noTable".into()),
                (TableCommand::TableSelectPart { what }, Some(s)) => {
                    ed.text = None;
                    let dims = table_of(pres, ed.sel.slide, s.id).map(|t| table::dims(&t));
                    let (rows, cols) = dims.unwrap_or((1, 1));
                    ed.table = match what {
                        SelectWhat::Table => {
                            ed.sel.ids = vec![s.id];
                            None
                        }
                        SelectWhat::Row => Some(TableSel {
                            c0: 0,
                            c1: cols.saturating_sub(1),
                            ..s
                        }),
                        SelectWhat::Column => Some(TableSel {
                            r0: 0,
                            r1: rows.saturating_sub(1),
                            ..s
                        }),
                    };
                }
                (_, Some(s)) => {
                    let mut next = s;
                    ed.mutate(pres, &mut out, |tx, sel| {
                        next = change(tx, sel, cmd, s, fonts)?;
                        Ok(())
                    });
                    let cells =
                        ed.table.is_some() || matches!(cmd, TableCommand::TableEraseLine { .. });
                    if out.error.is_none() && cells {
                        ed.sel.ids = vec![s.id];
                        ed.table =
                            table_of(pres, ed.sel.slide, s.id).map(|t| table::expand(&t, next));
                    }
                }
            }
        }
        let mut r = self.finish_slide_command(out)?;
        if query {
            let pres = self.pres.as_ref().ok_or(EngineError::NoDocument)?;
            r.table_styles = Some(gallery(pres, &self.slides.sel, self.slides.table));
        }
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }
}
