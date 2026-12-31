//! Charts on BlueSheet's grid (round 6): select a chart with a click (frame and eight handles as
//! the reference draws them), drag it to move or a handle to resize (anchored to cells,
//! `moveChart`), Delete removes it, and the contextual Chart Design / Format tabs (Add Chart
//! Element, Quick Layout, Change Colors, Chart Styles, Change Chart Type; chart area fill and
//! outline) over the engine's `editChart` / `chartDesign` commands.
use super::SheetWindow;
use crate::ribbon::{Group, Item, Tab};
use crate::{Input, Key, Painter};
use bo_render::Rgba;
use serde_json::{json, Value};

/// Frame and handle colours of a selected chart (the reference: grey frame, white round
/// handles with a grey ring).
const FRAME: Rgba = Rgba(0xa6, 0xa6, 0xa6, 255);
/// Handles: 13 px circles with a 2 px #616161 ring at 125 % (measured).
const HANDLE_RING: Rgba = Rgba(0x61, 0x61, 0x61, 255);
/// Source ranges of the selected chart (measured): categories, series names, values.
const SRC_CAT: Rgba = Rgba(0x81, 0x57, 0xb7, 255);
const SRC_NAME: Rgba = Rgba(0xc0, 0x35, 0x3e, 255);
const SRC_VAL: Rgba = Rgba(0x32, 0x6a, 0xc7, 255);
/// Chart style tiles shown inline on Chart Design (the reference shows five and a More
/// button at 1500 px).
pub(crate) const STYLE_TILES: [&str; 5] = [
    "sheet.chartStyle0",
    "sheet.chartStyle1",
    "sheet.chartStyle2",
    "sheet.chartStyle3",
    "sheet.chartStyle4",
];

/// Width (logical px) of the style tiles (130 px at 125 %) and the More button.
pub(crate) fn large_width(id: &str) -> Option<f32> {
    if STYLE_TILES.contains(&id) {
        Some(104.0)
    } else if id == "sheet.chartStylesMore" {
        Some(22.0)
    } else {
        None
    }
}

/// Cells of an A1 reference formula (`Sheet1!$A$1:$B$3`): first and last (row, col).
fn ref_cells(f: &str) -> Option<((u32, u32), (u32, u32))> {
    let body = f.rsplit('!').next()?.replace('$', "");
    let cell = |s: &str| -> Option<(u32, u32)> {
        let letters: String = s.chars().take_while(char::is_ascii_alphabetic).collect();
        let row: u32 = s[letters.len()..].parse().ok()?;
        let col = letters.chars().try_fold(0u32, |a, c| {
            Some(a * 26 + (c.to_ascii_uppercase() as u32 - 64))
        })?;
        Some((row.checked_sub(1)?, col.checked_sub(1)?))
    };
    let mut parts = body.split(':');
    let a = cell(parts.next()?)?;
    let b = parts.next().map_or(Some(a), cell)?;
    Some((a, b))
}
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const PREVIEW: Rgba = Rgba(0x21, 0x73, 0x46, 255);

/// Where a chart is: its corners by the cell they are over, and its size in points.
#[derive(Debug, Clone)]
pub(super) struct ChartPlace {
    /// Row, column, points down and points along.
    start: ((u32, u32), [f32; 2]),
    end: ((u32, u32), [f32; 2]),
    size: [f32; 2],
    /// Part of a group: it does not move by itself.
    grouped: bool,
}

/// A chart being dragged: index, which part (0 = body, 1–8 = handles clockwise from the
/// top-left), pointer start, its rectangle at the start, and how far it moved and grew
/// (window pixels).
#[derive(Debug, Clone)]
pub(super) struct ChartDrag {
    index: usize,
    part: usize,
    start: (f32, f32),
    rect: [f32; 4],
    by: [f32; 2],
    size: [f32; 2],
}

impl ChartDrag {
    fn new(index: usize, part: usize, start: (f32, f32), rect: [f32; 4]) -> ChartDrag {
        ChartDrag {
            index,
            part,
            start,
            rect,
            by: [0.0; 2],
            size: [0.0; 2],
        }
    }

    fn moved(&self) -> bool {
        self.by.iter().chain(&self.size).any(|v| v.abs() >= 1.0)
    }
}

/// Own drawings for the chart tabs' buttons (24-unit grid).
pub(crate) fn add_icons(icons: &mut crate::icons::Icons) {
    let blue = Rgba(0x2e, 0x75, 0xb6, 255);
    let orange = Rgba(0xed, 0x7d, 0x31, 255);
    let grey = Rgba(0x8a, 0x8a, 0x8a, 255);
    let pale = Rgba(0xd6, 0xe4, 0xf2, 255);
    icons.add_solid(
        "sheet.chartAddElement",
        &[
            ("M3 4h15v15h-15Z", Some(WHITE)),
            ("M3 4h15v15h-15Z", None),
            ("M6 15h2v-5h-2ZM10 15h2v-8h-2Z", Some(blue)),
            ("M15 13h7M18.5 9.5v7", None),
        ],
    );
    icons.add_solid(
        "sheet.chartQuickLayout",
        &[
            ("M3 3h18v18h-18Z", Some(WHITE)),
            ("M3 3h18v18h-18Z", None),
            ("M5 5h14v3h-14Z", Some(pale)),
            ("M6 18h3v-6h-3ZM11 18h3v-8h-3Z", Some(blue)),
            ("M16 11h3v2h-3ZM16 15h3v2h-3Z", Some(grey)),
        ],
    );
    icons.add_solid(
        "sheet.chartColors",
        &[
            ("M4 4h5v16h-5Z", Some(blue)),
            ("M10 4h5v16h-5Z", Some(orange)),
            ("M16 4h5v16h-5Z", Some(grey)),
        ],
    );
    icons.add_solid(
        "sheet.chartStyles",
        &[
            ("M3 4h18v16h-18Z", Some(pale)),
            ("M3 4h18v16h-18Z", None),
            ("M6 17h3v-6h-3ZM11 17h3v-9h-3ZM16 17h3v-4h-3Z", Some(blue)),
        ],
    );
    icons.add_solid(
        "sheet.chartSwitch",
        &[
            ("M3 3h8v8h-8Z", Some(pale)),
            ("M13 13h8v8h-8Z", Some(pale)),
            ("M3 3h8v8h-8ZM13 13h8v8h-8Z", None),
            ("M14 5h4v4M10 19h-4v-4", None),
        ],
    );
    icons.add_solid(
        "sheet.chartSelectData",
        &[
            ("M3 3h14v14h-14Z", Some(WHITE)),
            ("M3 3h14v14h-14ZM3 8h14M8 3v14", None),
            ("M14 14h7v7h-7Z", Some(blue)),
        ],
    );
    icons.add_solid(
        "sheet.chartChangeType",
        &[
            ("M4 13h4v8h-4ZM10 7h4v14h-4Z", Some(blue)),
            ("M16 10h4v11h-4Z", Some(orange)),
            ("M14 3h7M18 1v4", None),
        ],
    );
    icons.add_solid(
        "sheet.chartMove",
        &[
            ("M3 6h12v12h-12Z", Some(pale)),
            ("M3 6h12v12h-12Z", None),
            ("M14 12h8M19 9l3 3l-3 3", None),
        ],
    );
    icons.add_solid(
        "sheet.chartResetStyle",
        &[("M5 12a7 7 0 1 0 2-5", None), ("M3 4v5h5Z", Some(blue))],
    );
    icons.add_solid(
        "sheet.chartFill",
        &[
            ("M5 12l7-7l7 7l-7 7Z", Some(pale)),
            ("M5 12l7-7l7 7l-7 7Z", None),
            ("M3 20h18v2h-18Z", Some(orange)),
        ],
    );
    icons.add_solid(
        "sheet.chartOutline",
        &[("M5 4h14v12h-14Z", None), ("M3 20h18v2h-18Z", Some(blue))],
    );
    icons.add_solid(
        "sheet.chartDelete",
        &[
            ("M5 7h14l-1 14h-12Z", Some(pale)),
            ("M5 7h14l-1 14h-12ZM3 7h18M9 4h6", None),
        ],
    );
}

/// Contextual tabs of a selected chart.
pub(crate) fn chart_tabs() -> Vec<Tab> {
    use Item::{Labeled as S, Large as L};
    vec![
        Tab {
            label: "sheetChart.tabDesign",
            groups: vec![
                Group {
                    label: "sheetChart.groupLayouts",
                    large: vec![L("sheet.chartAddElement"), L("sheet.chartQuickLayout")],
                    rows: vec![],
                },
                Group {
                    label: "sheetChart.groupStyles",
                    large: vec![
                        L("sheet.chartColors"),
                        L(STYLE_TILES[0]),
                        L(STYLE_TILES[1]),
                        L(STYLE_TILES[2]),
                        L(STYLE_TILES[3]),
                        L(STYLE_TILES[4]),
                        L("sheet.chartStylesMore"),
                    ],
                    rows: vec![],
                },
                Group {
                    label: "sheetChart.groupData",
                    large: vec![L("sheet.chartSwitch"), L("sheet.chartSelectData")],
                    rows: vec![],
                },
                Group {
                    label: "sheetChart.groupType",
                    large: vec![L("sheet.chartChangeType")],
                    rows: vec![],
                },
                Group {
                    label: "sheetChart.groupLocation",
                    large: vec![L("sheet.chartMove")],
                    rows: vec![],
                },
            ],
        },
        Tab {
            label: "sheetChart.tabFormat",
            groups: vec![
                Group {
                    label: "sheetChart.groupSelection",
                    large: vec![],
                    rows: vec![vec![S("sheet.chartResetStyle")]],
                },
                Group {
                    label: "sheetChart.groupShapeStyles",
                    large: vec![],
                    rows: vec![vec![S("sheet.chartFill")], vec![S("sheet.chartOutline")]],
                },
                Group {
                    label: "sheetChart.groupArrange",
                    large: vec![L("sheet.chartDelete")],
                    rows: vec![],
                },
            ],
        },
    ]
}

/// Menus of the chart tabs (choice id, label key or literal).
pub(crate) fn chart_menu(id: &str) -> Vec<(String, String)> {
    let e = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    match id {
        "sheet.chartAddElement" => vec![
            e("chartEl.title", "sheetChart.elTitle"),
            e("chartEl.noTitle", "sheetChart.elNoTitle"),
            e("chartEl.axisTitles", "sheetChart.elAxisTitles"),
            e("chartEl.labels", "sheetChart.elLabels"),
            e("chartEl.noLabels", "sheetChart.elNoLabels"),
            e("chartEl.dataTable", "sheetChart.elDataTable"),
            e("chartEl.legendRight", "sheetChart.elLegendRight"),
            e("chartEl.legendTop", "sheetChart.elLegendTop"),
            e("chartEl.legendBottom", "sheetChart.elLegendBottom"),
            e("chartEl.legendNone", "sheetChart.elLegendNone"),
        ],
        "sheet.chartQuickLayout" => bo_sheet::chart_style::LAYOUTS
            .iter()
            .enumerate()
            .map(|(i, l)| (format!("chartLayout.{l}"), format!("Layout {}", i + 1)))
            .collect(),
        "sheet.chartColors" => bo_sheet::chart_style::PALETTES
            .iter()
            .map(|p| (format!("chartColors.{p}"), format!("sheetChart.pal_{p}")))
            .collect(),
        "sheet.chartStyles" | "sheet.chartStylesMore" => bo_sheet::chart_style::STYLES
            .iter()
            .enumerate()
            .map(|(i, s)| (format!("chartStyle.{s}"), format!("Style {}", i + 1)))
            .collect(),
        "sheet.chartChangeType" => [
            "column", "bar", "line", "area", "pie", "doughnut", "scatter", "radar",
        ]
        .iter()
        .map(|k| (format!("chartType.{k}"), format!("sheetInsertChart.{k}")))
        .collect(),
        "sheet.chartFill" | "sheet.chartOutline" => {
            let what = if id == "sheet.chartFill" {
                "fill"
            } else {
                "line"
            };
            [
                ("FFFFFF", "sheetChart.white"),
                ("F2F2F2", "sheetChart.lightGrey"),
                ("DDEBF7", "sheetChart.lightBlue"),
                ("FFF2CC", "sheetChart.lightGold"),
                ("4472C4", "sheetChart.blue"),
                ("000000", "sheetChart.black"),
            ]
            .iter()
            .map(|(c, k)| (format!("chartArea.{what}.{c}"), (*k).to_owned()))
            .collect()
        }
        _ => Vec::new(),
    }
}

impl SheetWindow {
    /// The charts of the shown sheet.
    fn chart_places(&mut self) -> Vec<ChartPlace> {
        let spot = |v: &Value| -> Option<((u32, u32), [f32; 2])> {
            let cell = |i: usize| u32::try_from(v.get(i)?.as_u64()?).ok();
            let off = |i: usize| Some(v.get(i)?.as_f64()? as f32);
            Some(((cell(0)?, cell(1)?), [off(2)?, off(3)?]))
        };
        self.view
            .query(json!({ "cmd": "charts" }))
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|c| {
                let p = &c["place"];
                let size = |i: usize| Some(p["size"].get(i)?.as_f64()? as f32);
                Some(ChartPlace {
                    start: spot(&p["start"])?,
                    end: spot(&p["end"])?,
                    size: [size(0)?, size(1)?],
                    grouped: c["grouped"] == true,
                })
            })
            .collect()
    }

    /// Window rectangle of a chart by its own edges, while one corner's row and one corner's
    /// column are shown.
    pub(super) fn chart_rect(&self, c: &ChartPlace) -> Option<[f32; 4]> {
        let shown = |at: &((u32, u32), [f32; 2])| self.view.spot(at.0, at.1);
        let ((x0, y0), (x1, y1)) = (shown(&c.start), shown(&c.end));
        let corner = if x0.is_some() || y0.is_some() {
            c.start.0
        } else {
            c.end.0
        };
        let k = self.view.cell_point(corner.0, corner.1);
        let [w, h] = [c.size[0] * k, c.size[1] * k];
        // On a right-to-left sheet a chart starts at its right edge.
        let dir = if self.view.rtl() { -w } else { w };
        let side = |a: Option<f32>, b: Option<f32>, d: f32| {
            let (a, b) = (a.or(b.map(|b| b - d))?, b.or(a.map(|a| a + d))?);
            Some((a.min(b).round(), a.max(b).round()))
        };
        let (l, r) = side(x0, x1, dir)?;
        let (t, b) = side(y0, y1, h)?;
        Some([l, t, (r - l).max(8.0), (b - t).max(8.0)])
    }

    /// Handle centres of a chart rectangle, clockwise from the top-left.
    fn handles(r: [f32; 4]) -> [(f32, f32); 8] {
        let [x, y, w, h] = r;
        [
            (x, y),
            (x + w / 2.0, y),
            (x + w, y),
            (x + w, y + h / 2.0),
            (x + w, y + h),
            (x + w / 2.0, y + h),
            (x, y + h),
            (x, y + h / 2.0),
        ]
    }

    /// Select chart `index` (or none) and show / hide the chart tabs.
    pub(super) fn set_chart_selection(&mut self, index: Option<usize>, activate: bool) {
        if self.chart_sel == index && !activate {
            return;
        }
        self.chart_sel = index;
        // The chart tabs replace the Table Design tab (shown again by the next input).
        self.table_tab = false;
        self.pivot_tab = false;
        self.view.set_object_selected(index.is_some());
        self.ribbon.set_contextual(
            if index.is_some() {
                chart_tabs()
            } else {
                Vec::new()
            },
            activate,
        );
    }

    /// After inserting a chart: select the newest one and show Chart Design.
    pub(super) fn select_new_chart(&mut self) {
        let n = self.chart_places().len();
        if n > 0 {
            self.set_chart_selection(Some(n - 1), true);
        }
    }

    /// Pointer input over charts: `Some(redraw)` when it was a chart's.
    pub(super) fn chart_input(&mut self, input: &Input) -> Option<bool> {
        match *input {
            Input::Press { x, y, .. } => {
                let [gx, gy, gw, gh] = self.view.grid_frame();
                if x < gx || y < gy || x >= gx + gw || y >= gy + gh {
                    return None;
                }
                let charts = self.chart_places();
                let tol = (5.0 * self.scale).round();
                // Handles of the selected chart first, then any chart's body (top-most last).
                let selected = (self.chart_sel)
                    .and_then(|i| Some((i, charts.get(i).filter(|c| !c.grouped)?)))
                    .and_then(|(i, c)| Some((i, self.chart_rect(c)?)));
                if let Some((i, r)) = selected {
                    let on = |(hx, hy): &(f32, f32)| (x - hx).abs() <= tol && (y - hy).abs() <= tol;
                    if let Some(h) = Self::handles(r).iter().position(on) {
                        self.chart_drag = Some(ChartDrag::new(i, h + 1, (x, y), r));
                        return Some(true);
                    }
                }
                let hit = charts.iter().enumerate().rev().find_map(|(i, c)| {
                    let r = self.chart_rect(c)?;
                    (x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3])
                        .then_some((i, r, c.grouped))
                });
                let Some((i, r, grouped)) = hit else {
                    // The press still goes to the grid.
                    self.set_chart_selection(None, false);
                    return None;
                };
                self.set_chart_selection(Some(i), false);
                self.chart_drag = (!grouped).then(|| ChartDrag::new(i, 0, (x, y), r));
                Some(true)
            }
            Input::Drag { x, y } => {
                let d = self.chart_drag.as_mut()?;
                let (dx, dy) = (x - d.start.0, y - d.start.1);
                let [_, _, w, h] = d.rect;
                // Handles move the edges they sit on; a chart keeps some size.
                let less = |by: f32, size: f32| by.min(size - 8.0);
                let more = |by: f32, size: f32| by.max(8.0 - size);
                let (top, right, bottom, left) = match d.part {
                    1 => (true, false, false, true),
                    2 => (true, false, false, false),
                    3 => (true, true, false, false),
                    4 => (false, true, false, false),
                    5 => (false, true, true, false),
                    6 => (false, false, true, false),
                    7 => (false, false, true, true),
                    8 => (false, false, false, true),
                    _ => (false, false, false, false),
                };
                (d.by, d.size) = if d.part == 0 {
                    ([dx, dy], [0.0; 2])
                } else {
                    let x = if left { less(dx, w) } else { 0.0 };
                    let y = if top { less(dy, h) } else { 0.0 };
                    let wider = if right { more(dx, w) } else { -x };
                    let taller = if bottom { more(dy, h) } else { -y };
                    ([x, y], [wider, taller])
                };
                Some(true)
            }
            Input::Release { .. } => {
                let d = self.chart_drag.take()?;
                let at = self.chart_places().get(d.index).map(|c| c.start.0);
                if let Some((r, c)) = at.filter(|_| d.moved()) {
                    let k = f64::from(self.view.cell_point(r, c));
                    // Whole pixels are whole points and thirds: no rounding of the scale.
                    let points = |v: f32| (f64::from(v) / k * 1000.0).round() / 1000.0;
                    self.view.run(json!({
                        "cmd": "moveChartBy", "index": d.index,
                        "by": d.by.map(points), "size": d.size.map(points),
                    }));
                }
                Some(true)
            }
            Input::Key(Key::Delete, _) if self.chart_sel.is_some() && !self.view.editing() => {
                let i = self.chart_sel.unwrap_or(0);
                self.set_chart_selection(None, false);
                Some(self.view.run(json!({ "cmd": "deleteChart", "index": i })))
            }
            Input::Key(Key::Escape, _) if self.chart_sel.is_some() => {
                self.set_chart_selection(None, false);
                Some(true)
            }
            _ => None,
        }
    }

    /// Frame and handles of the selected chart, the outline of a drag in progress.
    pub(super) fn paint_chart_selection(&self, p: &mut dyn Painter) {
        let Some(i) = self.chart_sel else { return };
        let Some(place) = self.chart_cache.get(i) else {
            return;
        };
        let [gx, gy, gw, gh] = self.view.grid_frame();
        p.push_clip(gx, gy, gw, gh);
        self.paint_chart_sources(p, i);
        if let Some(r) = self.chart_rect(place) {
            let [x, y, w, h] = r;
            for (rx, ry, rw, rh) in [
                (x, y, w, 1.0),
                (x, y + h - 1.0, w, 1.0),
                (x, y, 1.0, h),
                (x + w - 1.0, y, 1.0, h),
            ] {
                p.fill_rect(rx, ry, rw, rh, FRAME);
            }
            let s = 6.5 * self.scale / 1.25;
            for (hx, hy) in Self::handles(r) {
                let circle = |rad: f32| {
                    let k = rad * 0.552;
                    vec![
                        bo_render::PathSeg::M(hx + rad, hy),
                        bo_render::PathSeg::C(hx + rad, hy + k, hx + k, hy + rad, hx, hy + rad),
                        bo_render::PathSeg::C(hx - k, hy + rad, hx - rad, hy + k, hx - rad, hy),
                        bo_render::PathSeg::C(hx - rad, hy - k, hx - k, hy - rad, hx, hy - rad),
                        bo_render::PathSeg::C(hx + k, hy - rad, hx + rad, hy - k, hx + rad, hy),
                        bo_render::PathSeg::Z,
                    ]
                };
                p.path(
                    &circle(s),
                    Some(WHITE),
                    Some((HANDLE_RING, 1.6 * self.scale / 1.25)),
                );
            }
        }
        if let Some(d) = self.chart_drag.as_ref().filter(|d| d.moved()) {
            let [x, y, w, h] = d.rect;
            let (x, y) = ((x + d.by[0]).round(), (y + d.by[1]).round());
            let (w, h) = ((w + d.size[0]).round(), (h + d.size[1]).round());
            for (rx, ry, rw, rh) in [
                (x, y, w, 1.0),
                (x, y + h - 1.0, w, 1.0),
                (x, y, 1.0, h),
                (x + w - 1.0, y, 1.0, h),
            ] {
                p.fill_rect(rx, ry, rw, rh, PREVIEW);
            }
        }
        p.pop_clip();
    }

    /// The selected chart's source ranges framed on the grid as the reference: categories
    /// purple, series names red, values blue, a light tint inside and square corner handles.
    fn paint_chart_sources(&self, p: &mut dyn Painter, index: usize) {
        let Some(chart) = self
            .view
            .engine()
            .workbook()
            .and_then(|wb| wb.sheets.get(self.view.sheet()))
            .and_then(|ws| ws.charts.get(index))
        else {
            return;
        };
        let mut ranges = Vec::new();
        for s in chart.plots.iter().flat_map(|pl| &pl.series) {
            for (f, c) in [
                (&s.cat_ref, SRC_CAT),
                (&s.name_ref, SRC_NAME),
                (&s.val_ref, SRC_VAL),
            ] {
                if let Some(cells) = f.as_deref().and_then(ref_cells) {
                    if !ranges.contains(&(cells, c)) {
                        ranges.push((cells, c));
                    }
                }
            }
        }
        let k = self.scale / 1.25;
        for (((r0, c0), (r1, c1)), color) in ranges {
            let (Some(a), Some(b)) = (self.view.cell_rect(r0, c0), self.view.cell_rect(r1, c1))
            else {
                continue;
            };
            let (x, y) = (a[0].min(b[0]), a[1]);
            let w = (a[0] + a[2]).max(b[0] + b[2]) - x;
            let h = b[1] + b[3] - y;
            p.fill_rect(x, y, w, h, Rgba(color.0, color.1, color.2, 26));
            let t = (2.0 * k).round().max(1.0);
            for (rx, ry, rw, rh) in [
                (x, y, w, t),
                (x, y + h - t, w, t),
                (x, y, t, h),
                (x + w - t, y, t, h),
            ] {
                p.fill_rect(rx, ry, rw, rh, color);
            }
            let hs = (5.0 * k).round();
            for (hx, hy) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                p.fill_rect(hx - hs / 2.0, hy - hs / 2.0, hs, hs, color);
            }
        }
    }

    /// Thumbnails of the inline chart style tiles (own drawings of a small column chart in
    /// each style's look) over their ribbon places.
    pub(super) fn paint_chart_style_tiles(&self, p: &mut dyn Painter) {
        if self.chart_sel.is_none() {
            return;
        }
        let accent = Rgba(0x44, 0x72, 0xc4, 255);
        for (i, id) in STYLE_TILES.iter().enumerate() {
            let Some([x, y, w, h]) = self.ribbon.rect_of(crate::ribbon::RibbonHit::Command(id))
            else {
                continue;
            };
            let (x, y, w, h) = (x + 3.0, y + 3.0, w - 6.0, h - 6.0);
            let dark = i == 4;
            let bg = if dark {
                Rgba(0x40, 0x40, 0x40, 255)
            } else {
                WHITE
            };
            p.fill_rect(x, y, w, h, Rgba(0xc8, 0xc8, 0xc8, 255));
            p.fill_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0, bg);
            // Title line, gridlines (styles 0, 3), then three columns.
            let ink = if dark {
                WHITE
            } else {
                Rgba(0x80, 0x80, 0x80, 255)
            };
            p.fill_rect(x + w * 0.35, y + h * 0.1, w * 0.3, 2.0, ink);
            if i == 0 || i == 3 {
                for g in 1..5 {
                    let gy = (y + h * 0.25 + g as f32 * h * 0.14).round();
                    p.fill_rect(x + w * 0.1, gy, w * 0.8, 1.0, Rgba(0xd9, 0xd9, 0xd9, 255));
                }
            }
            let base = y + h * 0.88;
            let bar_w = if i == 1 { w * 0.06 } else { w * 0.16 };
            for (j, frac) in [0.45f32, 0.75, 0.35].iter().enumerate() {
                let bx = x + w * (0.18 + 0.27 * j as f32);
                let bh = h * 0.6 * frac;
                let fill = if i == 2 {
                    Rgba(0x8e, 0xa9, 0xdb, 255)
                } else {
                    accent
                };
                p.fill_rect(
                    bx.round(),
                    (base - bh).round(),
                    bar_w.round(),
                    bh.round(),
                    fill,
                );
                if i == 3 {
                    // Shaded look: a lighter top half.
                    p.fill_rect(
                        bx.round(),
                        (base - bh).round(),
                        bar_w.round(),
                        (bh / 2.0).round(),
                        Rgba(0x6f, 0x94, 0xd6, 255),
                    );
                }
            }
            p.fill_rect(x + w * 0.1, base.round(), w * 0.8, 1.0, ink);
        }
    }

    /// Keep the anchors of the charts for painting (refreshed after each input).
    pub(super) fn refresh_chart_cache(&mut self) {
        self.chart_cache = if self.chart_sel.is_some() {
            self.chart_places()
        } else {
            Vec::new()
        };
        if let Some(i) = self.chart_sel {
            if i >= self.chart_cache.len() {
                self.set_chart_selection(None, false);
            }
        }
    }

    /// Chart tab commands; `None` for other ids.
    pub(super) fn chart_action(&mut self, id: &str) -> Option<bool> {
        let index = self.chart_sel?;
        let design = |v: Value| {
            json!({ "cmd": "chartDesign", "index": index })
                .as_object()
                .cloned()
                .map(|mut o| {
                    if let Some(extra) = v.as_object() {
                        o.extend(extra.clone());
                    }
                    Value::Object(o)
                })
        };
        let edit = |v: Value| {
            let mut o = json!({ "cmd": "editChart", "index": index });
            if let (Some(a), Some(b)) = (o.as_object_mut(), v.as_object()) {
                a.extend(b.clone());
            }
            o
        };
        let cmd = match id {
            "chartEl.title" => {
                edit(json!({ "title": self.t("sheetChart.chartTitle", "Chart Title") }))
            }
            "chartEl.noTitle" => edit(json!({ "title": "" })),
            "chartEl.axisTitles" => edit(json!({
                "xTitle": self.t("sheetChart.axisTitle", "Axis Title"),
                "yTitle": self.t("sheetChart.axisTitle", "Axis Title"),
            })),
            "chartEl.legendRight" => edit(json!({ "legend": "r" })),
            "chartEl.legendTop" => edit(json!({ "legend": "t" })),
            "chartEl.legendBottom" => edit(json!({ "legend": "b" })),
            "chartEl.legendNone" => edit(json!({ "legend": "none" })),
            "chartEl.labels" => design(json!({ "elements": { "labels": { "value": true } } }))?,
            "chartEl.noLabels" => design(json!({ "elements": { "labels": null } }))?,
            "chartEl.dataTable" => {
                design(json!({ "elements": { "dataTable": { "show": true, "keys": true } } }))?
            }
            "sheet.chartResetStyle" => {
                design(json!({ "style": bo_sheet::chart_style::STYLES[0] }))?
            }
            _ if STYLE_TILES.contains(&id) => {
                let i = STYLE_TILES.iter().position(|t| *t == id).unwrap_or(0);
                let s = bo_sheet::chart_style::STYLES
                    .get(i)
                    .copied()
                    .unwrap_or(bo_sheet::chart_style::STYLES[0]);
                design(json!({ "style": s }))?
            }
            "sheet.chartSwitch" => json!({ "cmd": "switchRowColumn", "index": index }),
            "sheet.chartSelectData" => return Some(self.open_select_data()),
            "sheet.chartMove" => return Some(self.open_move_chart()),
            "sheet.chartDelete" => {
                self.set_chart_selection(None, false);
                json!({ "cmd": "deleteChart", "index": index })
            }
            _ => {
                if let Some(l) = id.strip_prefix("chartLayout.") {
                    design(json!({ "layout": l }))?
                } else if let Some(c) = id.strip_prefix("chartColors.") {
                    design(json!({ "colors": c }))?
                } else if let Some(s) = id.strip_prefix("chartStyle.") {
                    design(json!({ "style": s }))?
                } else if let Some(k) = id.strip_prefix("chartType.") {
                    edit(json!({ "kind": k }))
                } else {
                    let (what, color) = id.strip_prefix("chartArea.")?.split_once('.')?;
                    design(json!({ "elements": { "chartArea": { what: format!("#{color}") } } }))?
                }
            }
        };
        let ok = self.view.run(cmd);
        if !ok {
            self.status = self.view.take_error().unwrap_or_default();
        }
        Some(true)
    }
}
