//! Charts of a kind ODF 1.3 Part 3, §11 has no `chart:class` for (box plot, treemap, waterfall,
//! …) in an `.ods` file: a picture of each stands in its place.

use super::{frame_to_ods, ods_chart_class, workbook_to_ods, SheetEngine};
use crate::{EngineError, Result};
use bo_model::sheet::{Chart, ChartAnchor, ControlPlacement};
use bo_sheet::render::{render_viewport, RenderOptions};
use bo_sheet::viewport::Viewport;

/// Pixels per point, and the longest side of a picture.
const SCALE: f64 = 2.0;
const MAX_SIDE: f64 = 4_000.0;

fn pictured(c: &Chart) -> bool {
    c.plots
        .first()
        .is_some_and(|p| ods_chart_class(p).is_none())
}

impl SheetEngine {
    /// The open workbook as an ODF spreadsheet.
    ///
    /// # Errors
    /// No workbook is open, or a picture cannot be drawn.
    pub fn to_ods(&mut self) -> Result<bo_odf::SpreadsheetDoc> {
        let wb = self.wb()?;
        let mut doc = workbook_to_ods(wb, &self.locale);
        let charts: Vec<(usize, usize)> = (wb.sheets.iter().enumerate())
            .flat_map(|(s, ws)| {
                ws.charts
                    .iter()
                    .enumerate()
                    .map(move |(c, chart)| (s, c, chart))
            })
            .filter_map(|(s, c, chart)| pictured(chart).then_some((s, c)))
            .collect();
        for (n, (sheet, chart)) in charts.into_iter().enumerate() {
            let href = format!("Pictures/chart{}.png", n + 1);
            let (name, png, frame) = self.chart_picture(sheet, chart)?;
            let Some(to) = doc.sheets.iter_mut().find(|s| s.name == name) else {
                continue;
            };
            to.images.push(bo_odf::SheetImage {
                href: href.clone(),
                ..frame
            });
            doc.files.push((href, png));
        }
        Ok(doc)
    }

    /// Name of the sheet, picture and frame of chart `n` of `sheet`.
    fn chart_picture(
        &mut self,
        sheet: usize,
        n: usize,
    ) -> Result<(String, Vec<u8>, bo_odf::SheetImage)> {
        self.geometry(sheet)?;
        let mut lone = self.wb()?.clone();
        let ws = lone.sheets.get_mut(sheet).ok_or(EngineError::NoDocument)?;
        // Nothing else that floats there gets into the picture.
        ws.charts = vec![ws.charts.swap_remove(n)];
        ws.shape_groups.clear();
        ws.diagrams.clear();
        let ws = &lone.sheets[sheet];
        let chart = &ws.charts[0];
        let geo = (self.geometry.get(sheet))
            .and_then(Option::as_ref)
            .ok_or(EngineError::NoDocument)?;
        let mut at = bo_sheet::shapes::chart_rect(ws, chart, geo);
        (at.w, at.h) = (at.w.max(1.0), at.h.max(1.0));
        let placement = match chart.anchor {
            ChartAnchor::Absolute => ControlPlacement::Fixed,
            ChartAnchor::OneCell => ControlPlacement::Move,
            ChartAnchor::TwoCell => ControlPlacement::MoveAndSize,
        };
        let vp = Viewport {
            scroll_x: at.x,
            scroll_y: at.y,
            width: at.w,
            height: at.h,
            header_width: 0.0,
            header_height: 0.0,
        };
        let opts = RenderOptions {
            locale: self.locale,
            headers: Some(false),
            gridlines: Some(false),
            ignore_frozen: true,
            ..RenderOptions::default()
        };
        let page = render_viewport(&lone, sheet, geo, &vp, &opts, &mut self.fonts);
        #[allow(clippy::cast_possible_truncation)]
        let scale = SCALE.min(MAX_SIDE / at.w.max(at.h)) as f32;
        let png = bo_raster::render_page_png(&page, &self.fonts, scale)?;
        let frame = bo_odf::SheetImage {
            description: chart.title.clone().filter(|t| !t.is_empty()),
            ..frame_to_ods(geo, ws, at, placement)
        };
        Ok((ws.name.clone(), png, frame))
    }
}

#[cfg(all(test, feature = "bundled-fonts"))]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn opened(name: &str, bytes: &[u8]) -> SheetEngine {
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(bytes, name).unwrap();
        e
    }

    const BOX_PLOT: &[u8] =
        include_bytes!("../../../../tests/corpus/sheet/writer-chartex-box-1.xlsx");
    const CHARTS: &[u8] = include_bytes!("../../../../tests/corpus/sheet/charts-1.xlsx");

    #[test]
    fn a_box_plot_is_a_picture_in_an_ods_file() {
        let mut e = opened("box.xlsx", BOX_PLOT);
        let bytes = e.save("ods", 0).unwrap();
        let doc = bo_odf::read_ods(&bytes).unwrap();
        let sheet = doc.sheets.iter().find(|s| !s.images.is_empty()).unwrap();
        assert_eq!(sheet.charts, []);
        let (path, png) = &doc.files[0];
        assert_eq!(*path, sheet.images[0].href);
        let shown = bo_raster::decode_png_rgba(png).unwrap();
        let wide = f64::from(shown.width) / SCALE - sheet.images[0].width;
        assert!(wide.abs() < 1.0, "{wide}");
        // More than an empty area.
        let first = &shown.pixels[..4];
        assert!(shown.pixels.chunks(4).any(|p| p != first));
    }

    #[test]
    fn a_usual_chart_stays_one() {
        let bytes = opened("charts.xlsx", CHARTS).save("ods", 0).unwrap();
        let doc = bo_odf::read_ods(&bytes).unwrap();
        assert_eq!(doc.files, []);
        assert_ne!(doc.sheets[0].charts, []);
        let mut back = SheetEngine::with_bundled_fonts();
        back.open(&bytes, "charts-1.ods").unwrap();
        assert_ne!(back.workbook().unwrap().sheets[0].charts, []);
    }
}
