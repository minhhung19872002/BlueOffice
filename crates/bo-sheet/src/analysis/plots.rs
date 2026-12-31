//! The charts an analysis tool draws beside its table (SHEET-ATP-001): a frequency chart, actual
//! against forecast values, residuals and the fitted line of each x, and a normal probability plot.
//! The tools say what to plot ([`Plot`]); [`Plot::chart`] turns it into a worksheet chart that
//! reads its numbers from the cells (ECMA-376 Part 1, §21.2.2.36 `c:cat`, §21.2.2.227 `c:val`).

use crate::cells::abs_ref;
use crate::chart;
use bo_model::sheet::{CellRange, CellRef, Chart, ChartSeries};

/// Rows a chart takes, with the free row under it.
const ROWS_PER_CHART: u32 = 16;
/// Columns a chart takes.
const COLS_PER_CHART: u32 = 8;

/// What a plot looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotKind {
    /// Columns.
    Columns,
    /// The first series in columns, the others in lines on an axis of their own.
    ColumnsAndLines,
    /// Lines over the position of each value.
    Lines,
    /// Points.
    Points,
}

/// Where the numbers of a plot come from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// `len` cells down from `(row, col)` of the tool's own table.
    Table {
        /// Row in the table.
        row: usize,
        /// Column in the table.
        col: usize,
        /// Number of cells.
        len: usize,
    },
    /// One column of an input range, below its name when it has one.
    Input {
        /// The second input range instead of the first.
        second: bool,
        /// Column in the range.
        col: usize,
        /// The first cell is a name.
        named: bool,
    },
    /// Numbers that stand nowhere in one piece (an input with gaps).
    Values(Vec<f64>),
}

/// One series of a plot.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotSeries {
    /// Name in the legend.
    pub name: String,
    /// The values.
    pub values: Source,
}

/// A chart to draw beside the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Plot {
    /// What it looks like.
    pub kind: PlotKind,
    /// Chart title.
    pub title: String,
    /// Title of the horizontal axis.
    pub x_title: String,
    /// Title of the vertical axis.
    pub y_title: String,
    /// Labels or x values.
    pub x: Option<Source>,
    /// The series.
    pub series: Vec<PlotSeries>,
}

/// A range on a sheet, by the name of the sheet.
pub type Place<'a> = (&'a str, CellRange);

/// Where the ranges a plot may read stand.
#[derive(Debug, Clone, Copy)]
pub struct Places<'a> {
    /// The table the tool wrote.
    pub table: Place<'a>,
    /// The first and the second input.
    pub inputs: [Option<Place<'a>>; 2],
}

/// `len` cells down from the offset `(row, col)` of `range`.
fn down((sheet, range): Place<'_>, row: usize, col: usize, len: usize) -> Option<String> {
    let r0 = range.first.row.checked_add(u32::try_from(row).ok()?)?;
    let c = range.first.col.checked_add(u32::try_from(col).ok()?)?;
    let r1 = r0.checked_add(u32::try_from(len).ok()?.checked_sub(1)?)?;
    (r1 <= range.last.row && c <= range.last.col).then(|| {
        abs_ref(
            sheet,
            CellRange::new(CellRef::new(r0, c), CellRef::new(r1, c)),
        )
    })
}

impl Source {
    /// The reference of the cells, or the numbers themselves.
    fn read(&self, at: &Places<'_>) -> (Option<String>, Vec<f64>) {
        let text = match self {
            Self::Table { row, col, len } => down(at.table, *row, *col, *len),
            Self::Input { second, col, named } => at.inputs[usize::from(*second)].and_then(|p| {
                let (top, height) = (usize::from(*named), p.1.last.row - p.1.first.row + 1);
                down(p, top, *col, (height as usize).checked_sub(top)?)
            }),
            Self::Values(v) => return (None, v.clone()),
        };
        (text, Vec::new())
    }
}

impl Plot {
    /// The chart, `nth` of those beside the table and right of it.
    #[must_use]
    pub fn chart(&self, at: &Places<'_>, nth: u32, last_col: u32) -> Chart {
        let (cat_ref, cats) = self
            .x
            .as_ref()
            .map_or_else(Default::default, |x| x.read(at));
        let mut series = self.series.iter().map(|s| {
            let (val_ref, values) = s.values.read(at);
            ChartSeries {
                name: Some(s.name.clone()),
                cat_ref: cat_ref.clone(),
                categories: cats.iter().map(f64::to_string).collect(),
                val_ref,
                values: values.into_iter().map(Some).collect(),
                ..ChartSeries::default()
            }
        });
        let mut plots = Vec::new();
        match self.kind {
            PlotKind::Columns => plots.push(chart::plot_for("column")),
            PlotKind::Lines => plots.push(chart::plot_for("line")),
            PlotKind::Points => plots.push(chart::plot_for("scatter")),
            PlotKind::ColumnsAndLines => {
                let mut columns = chart::plot_for("column");
                columns.series.extend(series.next());
                plots.push(columns);
                let mut lines = chart::plot_for("line");
                lines.secondary = true;
                plots.push(lines);
            }
        }
        if let Some(last) = plots.last_mut() {
            last.series.extend(series);
        }
        let table = at.table.1;
        let col = (table.last.col + 2).min(last_col.saturating_sub(COLS_PER_CHART));
        let row = table.first.row + nth * ROWS_PER_CHART;
        let mut out = Chart {
            from: CellRef::new(row, col),
            to: Some(CellRef::new(row + ROWS_PER_CHART - 1, col + COLS_PER_CHART)),
            plots,
            dirty: true,
            ..Chart::default()
        };
        chart::insert_look(&mut out, None);
        chart::sheet_look(&mut out);
        out.title = Some(self.title.clone());
        out.x_title = Some(self.x_title.clone());
        out.y_title = Some(self.y_title.clone());
        chart::size_axis_titles(&mut out, (false, false));
        out
    }
}
