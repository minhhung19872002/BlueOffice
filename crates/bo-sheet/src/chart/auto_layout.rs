//! Where the reference app puts the parts of a chart on a slide when the file does not say
//! (§21.2.2.88 layout absent). Measured in points on charts of 300 × 200 to 828 × 343 with labels
//! of 12, 18 and 24 pt and titles of 18.6 and 28 pt; the numbers depend on the text sizes only.

/// Free space around the plot with its axis labels.
pub(crate) const MARGIN: f64 = 11.0;
/// Free space outside the title and the legend.
pub(crate) const EDGE: f64 = 6.0;
/// How far above the middle of its line a label is set beside its gridline or key, in ems.
pub(crate) const LIFT: f64 = 0.054;
/// Height of a line of text against its size.
const LINE: f64 = 1.2207;

/// Height of a line of text of `font` points.
pub(crate) fn line(font: f64) -> f64 {
    LINE * font
}

/// Height of the title, or of an axis title, of `size` points; `plain` ones are Arial, whose lines
/// are lower.
pub(crate) fn title_height(size: f64, plain: bool) -> f64 {
    if plain {
        1.149 * size + 3.0
    } else {
        LINE * size + 3.0
    }
}

/// Height of one row of the legend.
pub(crate) fn legend_row(font: f64) -> f64 {
    LINE * font + 5.87
}

/// Room beside the plot for the value labels, next to their width and the margin.
pub(crate) fn label_gap(font: f64) -> f64 {
    (0.919 * font - 4.4).max(0.3 * font)
}

/// From the end of the labels at the left to the plot, whatever tick marks there are (8.34 pt at
/// 9 pt, 11.1 at 12, 16.7 at 18, 26.0 at 28): they stand [`EDGE`] from the chart's edge.
pub(crate) fn text_gap(font: f64) -> f64 {
    0.928 * font
}

/// Room for the labels under the plot, next to the margin.
pub(crate) fn labels_below(font: f64) -> f64 {
    (1.858 * font - 4.55).max(LINE * font)
}

/// Room for the labels of an axis over the plot, under its title (19.8 pt with the 3.9 to the title at
/// 12 pt, 18.2 at 9).
pub(crate) fn labels_above(font: f64) -> f64 {
    1.83 * font - 2.2
}

/// From the plot to the middle of the line of labels over it, in ems (16.2 pt at 12 pt, 12.2 at 9).
pub(crate) const ABOVE: f64 = 1.354;

/// From the plot to the middle of the line of labels under it: their baseline is 1.589 em down
/// (14.3 pt at 9 pt, 19.1 at 12, 28.6 at 18, 44.5 at 28).
pub(crate) fn label_middle(font: f64) -> f64 {
    1.248 * font
}

/// How far the highest value label pushes the plot down.
pub(crate) fn half_label(font: f64) -> f64 {
    (LINE / 2.0 * font - 6.0).max(0.0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{draw_chart_with, insert_look, new_chart, set_chart_type, GRID};
    use crate::numfmt::Locale;
    use bo_model::sheet::{Cell, CellRange, CellValue, Chart, ChartColor, Workbook};
    use bo_render::Command;

    /// Values up to 5, as the reference app's sample chart: single digit labels.
    fn book() -> Workbook {
        let mut wb = Workbook::new();
        let ws = &mut wb.sheets[0];
        for (c, name) in ["", "Series 1", "Series 2", "Series 3"].iter().enumerate() {
            ws.set_cell(0, c as u32, Cell::new(CellValue::Text((*name).into())));
        }
        let rows = [
            [4.3, 2.4, 2.0],
            [2.5, 4.4, 2.0],
            [3.5, 1.8, 3.0],
            [4.5, 2.8, 5.0],
        ];
        for (r, row) in (1u32..).zip(rows) {
            ws.set_cell(r, 0, Cell::new(CellValue::Text(format!("Category {r}"))));
            for (c, v) in (1u32..).zip(row) {
                ws.set_cell(r, c, Cell::new(CellValue::Number(v)));
            }
        }
        wb
    }

    fn sample(wb: &Workbook) -> Chart {
        let mut c = new_chart(wb, 0, CellRange::parse("A1:D5").unwrap(), "column").unwrap();
        insert_look(&mut c, Some("Chart Title"));
        c.format.font_size = Some(1197);
        c.format.title_size = Some(1862);
        c.format.title_plain = Some(false);
        // The renderer's own grey, to find the gridlines by.
        c.format.grid_color = Some(ChartColor::Rgb(0xE1_E4E8));
        c
    }

    /// Top, bottom, left and right of the gridlines of an 828 × 342.6 chart on a slide.
    fn plot(wb: &Workbook, c: &Chart, framed: bool) -> [f64; 4] {
        let mut out = Vec::new();
        draw_chart_with(
            wb,
            0,
            c,
            828.0,
            342.6,
            &Locale::default(),
            &super::super::default_color,
            framed,
            &mut |_, _, _, _, _, _| {},
            &mut out,
        );
        let mut b = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
        for l in &out {
            if let Command::Line {
                x1,
                y1,
                x2,
                y2,
                color,
                ..
            } = l
            {
                if *color == GRID {
                    b[0] = b[0].min(f64::from(y1.min(*y2)));
                    b[1] = b[1].max(f64::from(y1.max(*y2)));
                    b[2] = b[2].min(f64::from(x1.min(*x2)));
                    b[3] = b[3].max(f64::from(x1.max(*x2)));
                }
            }
        }
        b
    }

    fn near(got: [f64; 4], want: [f64; 4]) {
        for (g, w) in got.iter().zip(want) {
            assert!((g - w).abs() < 0.8, "{got:?} instead of {want:?}");
        }
    }

    /// Gridlines read off exports of the reference app. The left edge follows the width of the
    /// labels: here half an em a digit, 5.99 pt against 6.07 there.
    #[test]
    fn a_chart_on_a_slide_is_laid_out_as_measured() {
        let wb = book();
        let mut c = sample(&wb);
        near(plot(&wb, &c, false), [44.0, 287.5, 23.7, 817.0]);
        c.legend = None;
        near(plot(&wb, &c, false), [44.0, 314.0, 23.7, 817.0]);
        c.title = None;
        c.auto_title = false;
        near(plot(&wb, &c, false), [12.5, 314.0, 23.7, 817.0]);
        c.legend = Some("b".into());
        near(plot(&wb, &c, false), [12.5, 287.5, 23.7, 817.0]);
        c.title = Some("Chart Title".into());
        c.legend = Some("t".into());
        near(plot(&wb, &c, false), [70.5, 314.0, 23.7, 817.0]);
        // Larger text: 18 pt labels, a 28 pt title.
        c.legend = Some("b".into());
        c.format.font_size = Some(1800);
        c.format.title_size = Some(2800);
        near(plot(&wb, &c, false), [59.0, 269.0, 32.3, 817.0]);
    }

    #[test]
    fn bars_make_room_for_their_names_and_the_last_number() {
        let wb = book();
        let mut c = sample(&wb);
        set_chart_type(&mut c, "bar");
        c.format.gap_width = None;
        let [top, bottom, left, right] = plot(&wb, &c, false);
        // "Category 4" is 10 half ems here (59.9 pt) and 6.6 pt from the plot.
        near(
            [top, bottom, left, right],
            [42.7, 287.4, 11.0 + 59.9 + 6.6, 814.0],
        );
    }

    /// A chart on a sheet that says how it looks is laid out as one on a page.
    #[test]
    fn a_chart_on_a_sheet_is_laid_out_as_on_a_page() {
        let wb = book();
        let c = sample(&wb);
        near(plot(&wb, &c, true), plot(&wb, &c, false));
    }
}
