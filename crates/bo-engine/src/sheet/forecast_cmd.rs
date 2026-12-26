//! Data › Forecast › Forecast Sheet: a new sheet with the history of a timeline and its values,
//! the forecast by exponential smoothing with its confidence bounds, and a chart of them.
//!
//! The sheet holds live formulas (`FORECAST.ETS`, `FORECAST.ETS.CONFINT`, `FORECAST.ETS.STAT`,
//! [MS-XLSX] future functions) over the history in the new table.
//!
//! Choices of ours where nothing is specified: the forecast runs a quarter of the history (at
//! least one season of the recognised calendar months, three points at least) unless an end is
//! given; repeated times are aggregated in the table as the functions do.

use super::cmd::{current_region, Recalc, Rng};
use super::SheetEngine;
use crate::{EngineError, Result};
use bo_formula::date::{DateSystem, MonthScale};
use bo_model::sheet::{
    Cell, CellRange, CellRef, CellValue, ChartColor, ColInfo, Formula, Workbook, Worksheet,
};
use serde::Deserialize;
use serde_json::{json, Value};

/// Forecast points at most.
const MAX_POINTS: usize = 2000;

/// A command of this module (parsed before [`super::cmd::SheetCommand`]).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ForecastCommand {
    /// What the dialog starts from → `{ range, timeline, values, dates, first, last, end,
    /// points }`; the error `forecastData` when the range is not a timeline and values.
    ForecastInfo { sheet: usize, range: Rng },
    /// Adds the forecast sheet before `sheet` → `{ sheet, name, rows }`. One undo step.
    ForecastSheet {
        sheet: usize,
        range: Rng,
        #[serde(flatten)]
        options: Box<ForecastOptions>,
    },
}

/// Settings of the dialog.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForecastOptions {
    /// Last time to forecast (absent: the default end).
    #[serde(default)]
    pub end: Option<f64>,
    /// The forecast starts after this time of the history (absent: its last one).
    #[serde(default)]
    pub start: Option<f64>,
    /// Confidence level in percent (absent: no bounds).
    #[serde(default)]
    pub confidence: Option<f64>,
    /// Season length (absent: detected).
    #[serde(default)]
    pub seasonality: Option<u32>,
    /// Missing points count as zeros instead of being interpolated.
    #[serde(default)]
    pub zeros: bool,
    /// How repeated times are combined: 1 average, 2 count, 3 counta, 4 max, 5 median, 6 min,
    /// 7 sum.
    #[serde(default = "one")]
    pub aggregation: u32,
    /// Adds the statistics of the model.
    #[serde(default)]
    pub statistics: bool,
    /// Columns instead of lines.
    #[serde(default)]
    pub columns: bool,
    /// Names in the user's language.
    #[serde(default)]
    pub texts: ForecastTexts,
}

fn one() -> u32 {
    1
}

/// Names written to the sheet (`{name}` stands for the header of the values).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ForecastTexts {
    /// Name of the new sheet.
    pub sheet: String,
    /// Header of a timeline without one.
    pub timeline: String,
    /// Header of values without one.
    pub values: String,
    /// Header of the forecast column.
    pub forecast: String,
    /// Header of the lower bound.
    pub lower: String,
    /// Header of the upper bound.
    pub upper: String,
    /// Headers of the statistics table and the names of its seven rows.
    pub statistics: Vec<String>,
}

impl Default for ForecastTexts {
    fn default() -> Self {
        let s = str::to_owned;
        ForecastTexts {
            sheet: s("Forecast"),
            timeline: s("Timeline"),
            values: s("Values"),
            forecast: s("Forecast ({name})"),
            lower: s("Lower bound ({name})"),
            upper: s("Upper bound ({name})"),
            statistics: [
                "Statistic",
                "Value",
                "Alpha",
                "Beta",
                "Gamma",
                "MASE",
                "SMAPE",
                "MAE",
                "RMSE",
            ]
            .map(s)
            .to_vec(),
        }
    }
}

impl ForecastCommand {
    /// Parses a JSON command when it is one of this module.
    pub fn parse(v: &Value) -> Option<Result<ForecastCommand>> {
        let name = v.get("cmd")?.as_str()?;
        ["forecastInfo", "forecastSheet"].contains(&name).then(|| {
            serde_json::from_value(v.clone())
                .map_err(|e| EngineError::Sheet(format!("bad command: {e}")))
        })
    }
}

fn bad() -> EngineError {
    EngineError::Sheet("forecastData".into())
}

/// The history read from two columns.
struct History {
    range: CellRange,
    /// Headers of the timeline and of the values.
    timeline: Option<String>,
    values: Option<String>,
    /// Cell formats of the two columns.
    styles: [u32; 2],
    dates: bool,
    /// Times (ascending) with every value given for them.
    points: Vec<(f64, Vec<f64>)>,
    months: Option<MonthScale>,
    /// Least distance of two times (months on a calendar scale).
    step: f64,
}

fn number(ws: &Worksheet, r: u32, c: u32) -> Option<f64> {
    match ws.cell(r, c)?.value {
        CellValue::Number(n) => Some(n),
        _ => None,
    }
}

impl History {
    fn read(wb: &Workbook, sheet: usize, range: CellRange) -> Option<History> {
        let ws = wb.sheets.get(sheet)?;
        let range = current_region(ws, range);
        if range.cols() != 2 || range.rows() < 3 {
            return None;
        }
        let (a, b) = (range.first.col, range.last.col);
        let text = |c: u32| {
            ws.cell(range.first.row, c)
                .and_then(|x| x.value.as_text())
                .filter(|t| !t.trim().is_empty())
        };
        let header = number(ws, range.first.row, a).is_none();
        let r0 = range.first.row + u32::from(header);
        let is_date = |c: u32| bo_sheet::chart_recommend::is_date(wb, ws, r0, c);
        // The timeline is the column of dates, else the first one.
        let (tc, vc) = if !is_date(a) && is_date(b) {
            (b, a)
        } else {
            (a, b)
        };
        let mut raw: Vec<(f64, f64)> = Vec::new();
        for r in r0..=range.last.row {
            match (number(ws, r, tc), number(ws, r, vc)) {
                (Some(t), Some(v)) => raw.push((t, v)),
                // A time without a value is a missing point.
                (Some(_), None) if ws.cell(r, vc).is_none_or(|c| c.value == CellValue::Empty) => {}
                _ => return None,
            }
        }
        raw.sort_by(|x, y| x.0.total_cmp(&y.0));
        let mut points: Vec<(f64, Vec<f64>)> = Vec::new();
        for (t, v) in raw {
            match points.last_mut() {
                Some((last, g)) if *last == t => g.push(v),
                _ => points.push((t, vec![v])),
            }
        }
        if points.len() < 3 {
            return None;
        }
        let system = if wb.date1904 {
            DateSystem::Date1904
        } else {
            DateSystem::Date1900
        };
        let times: Vec<f64> = points.iter().map(|p| p.0).collect();
        let months = MonthScale::detect(&times, system);
        let pos: Vec<f64> = times
            .iter()
            .map(|t| months.map_or(Some(*t), |m| m.position(*t)))
            .collect::<Option<_>>()?;
        let step = pos
            .windows(2)
            .map(|w| w[1] - w[0])
            .fold(f64::INFINITY, f64::min);
        // Times off the common step cannot be smoothed.
        let even = pos.windows(2).all(|w| {
            let k = (w[1] - w[0]) / step;
            (k - k.round()).abs() < 1e-6
        });
        (even && step > 0.0).then(|| History {
            range,
            timeline: header.then(|| text(tc)).flatten(),
            values: header.then(|| text(vc)).flatten(),
            styles: [tc, vc].map(|c| ws.cell(r0, c).map_or(0, |x| x.style)),
            dates: is_date(tc),
            points,
            months,
            step,
        })
    }

    /// The `k`-th step after time `t`.
    fn after(&self, t: f64, k: usize) -> Option<f64> {
        #[allow(clippy::cast_precision_loss)]
        let d = self.step * k as f64;
        match self.months {
            #[allow(clippy::cast_possible_truncation)]
            Some(m) => m.serial((m.position(t)? + d).round() as i64),
            None => Some(t + d),
        }
    }

    fn last(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.0)
    }

    fn default_end(&self) -> f64 {
        let quarter = self.points.len().div_ceil(4);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let year = if self.months.is_some() {
            (12.0 / self.step).round() as usize
        } else {
            0
        };
        let n = if self.points.len() >= 2 * year {
            quarter.max(year)
        } else {
            quarter
        };
        self.after(self.last(), n.max(3)).unwrap_or(self.last())
    }
}

/// Values of one time combined as `FORECAST.ETS` does with its aggregation argument.
fn aggregate(values: &[f64], how: u32) -> f64 {
    let mut s = values.to_vec();
    s.sort_by(f64::total_cmp);
    #[allow(clippy::cast_precision_loss)]
    let n = s.len() as f64;
    let sum: f64 = s.iter().sum();
    match how {
        2 | 3 => n,
        4 => s[s.len() - 1],
        5 if s.len() % 2 == 1 => s[s.len() / 2],
        5 => f64::midpoint(s[s.len() / 2 - 1], s[s.len() / 2]),
        6 => s[0],
        7 => sum,
        _ => sum / n,
    }
}

fn free_name(wb: &Workbook, base: &str) -> String {
    let base: String = base
        .chars()
        .filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
        .take(28)
        .collect();
    let base = match base.trim().trim_matches('\'') {
        "" => "Forecast".to_owned(),
        b => b.to_owned(),
    };
    let mut name = base.clone();
    let mut k = 2;
    while wb.sheet(&name).is_some() {
        name = format!("{base} ({k})");
        k += 1;
    }
    name
}

fn put(ws: &mut Worksheet, r: u32, c: u32, value: CellValue, style: u32) {
    let mut cell = Cell::new(value);
    cell.style = style;
    ws.set_cell(r, c, cell);
}

fn put_formula(ws: &mut Worksheet, r: u32, c: u32, text: String, style: u32) {
    let mut cell = Cell::new(CellValue::Empty);
    cell.style = style;
    cell.formula = Some(
        Formula {
            text,
            ..Formula::default()
        }
        .into(),
    );
    ws.set_cell(r, c, cell);
}

impl SheetEngine {
    /// Runs a command of this module.
    pub(super) fn forecast_command(&mut self, cmd: ForecastCommand) -> Result<Value> {
        match cmd {
            ForecastCommand::ForecastInfo { sheet, range } => {
                let h = History::read(self.wb()?, sheet, range.range()).ok_or_else(bad)?;
                Ok(json!({
                    "range": Rng::of(h.range),
                    "timeline": h.timeline,
                    "values": h.values,
                    "dates": h.dates,
                    "date1904": self.wb()?.date1904,
                    "first": h.points[0].0,
                    "last": h.last(),
                    "end": h.default_end(),
                    "points": h.points.len(),
                }))
            }
            ForecastCommand::ForecastSheet {
                sheet,
                range,
                options,
            } => self.forecast_sheet(sheet, range.range(), &options),
        }
    }

    fn forecast_sheet(
        &mut self,
        sheet: usize,
        range: CellRange,
        o: &ForecastOptions,
    ) -> Result<Value> {
        self.writable()?;
        let wb = self.wb()?;
        super::protect::check_structure(wb)?;
        let h = History::read(wb, sheet, range).ok_or_else(bad)?;
        let level = o.confidence.map(|c| c / 100.0);
        if level.is_some_and(|l| !(l > 0.0 && l < 1.0))
            || !(1..=7).contains(&o.aggregation)
            || o.seasonality.is_some_and(|s| s > 8760)
        {
            return Err(EngineError::Sheet("forecastOptions".into()));
        }
        // The history the model learns from ends at `start`.
        let known = o
            .start
            .map_or(h.points.len(), |s| h.points.partition_point(|p| p.0 <= s));
        if known < 3 {
            return Err(EngineError::Sheet("forecastStart".into()));
        }
        let end = o.end.unwrap_or_else(|| h.default_end());
        let from = h.points[known - 1].0;
        let mut future = Vec::new();
        for k in 1..=MAX_POINTS {
            match h.after(from, k) {
                Some(t) if t <= end + 1e-9 => future.push(t),
                _ => break,
            }
        }
        if future.is_empty() {
            return Err(EngineError::Sheet("forecastEnd".into()));
        }
        // One row per time: the history, then (or, with an earlier start, beside it) the
        // forecast.
        let mut times: Vec<f64> = h.points.iter().map(|p| p.0).chain(future.clone()).collect();
        times.sort_by(f64::total_cmp);
        times.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        let cols = if level.is_some() { 5 } else { 3 };
        let locale = self.locale;
        let name = free_name(wb, &o.texts.sheet);
        let (rows, index) = self.edit(sheet, Recalc::All, |wb, _| {
            let mut ws = Worksheet::new(&name);
            ws.sheet_id = wb.sheets.iter().map(|w| w.sheet_id).max().unwrap_or(0) + 1;
            let values = h.values.clone().unwrap_or_else(|| o.texts.values.clone());
            let headers = [
                h.timeline
                    .clone()
                    .unwrap_or_else(|| o.texts.timeline.clone()),
                values.clone(),
                o.texts.forecast.replace("{name}", &values),
                o.texts.lower.replace("{name}", &values),
                o.texts.upper.replace("{name}", &values),
            ];
            for (c, t) in (0..cols).zip(headers) {
                put(&mut ws, 0, c, CellValue::Text(t), 0);
            }
            let [ts, vs] = h.styles;
            #[allow(clippy::cast_possible_truncation)]
            let last_known = known as u32 + 1;
            let (data, line) = (
                format!("$B$2:$B${last_known}"),
                format!("$A$2:$A${last_known}"),
            );
            let season = o.seasonality.unwrap_or(1);
            let tail = format!("{season},{},{}", u8::from(!o.zeros), o.aggregation);
            #[allow(clippy::cast_possible_truncation)]
            for (i, t) in times.iter().enumerate() {
                let (r, n) = (i as u32 + 1, i as u32 + 2);
                put(&mut ws, r, 0, CellValue::Number(*t), ts);
                let own = h.points.iter().find(|p| p.0 == *t);
                if let Some((_, v)) = own {
                    let v = aggregate(v, o.aggregation);
                    put(&mut ws, r, 1, CellValue::Number(v), vs);
                    if i + 1 == known {
                        // The forecast lines leave the last known point.
                        for c in 2..cols {
                            put(&mut ws, r, c, CellValue::Number(v), vs);
                        }
                    }
                }
                if i >= known && *t <= end + 1e-9 {
                    put_formula(
                        &mut ws,
                        r,
                        2,
                        format!("FORECAST.ETS(A{n},{data},{line},{tail})"),
                        vs,
                    );
                    if let Some(l) = level {
                        for (c, sign) in [(3, '-'), (4, '+')] {
                            put_formula(
                                &mut ws,
                                r,
                                c,
                                format!(
                                    "C{n}{sign}FORECAST.ETS.CONFINT(A{n},{data},{line},{l},{tail})"
                                ),
                                vs,
                            );
                        }
                    }
                }
            }
            #[allow(clippy::cast_possible_truncation)]
            let last = times.len() as u32;
            for (min, max, width) in [(0, 0, 13.0), (1, 1, 13.0), (2, 4, 22.0)] {
                ws.cols.push(ColInfo {
                    min,
                    max,
                    width: Some(width),
                    custom_width: true,
                    ..ColInfo::default()
                });
            }
            let at = sheet;
            wb.sheets.push(ws);
            let new = wb.sheets.len() - 1;
            let main = CellRange::new(CellRef::new(0, 0), CellRef::new(last, cols - 1));
            bo_sheet::table::create_table(wb, new, main, &locale).map_err(EngineError::Sheet)?;
            let mut chart_row = 1;
            if o.statistics {
                let name = |i: usize| {
                    o.texts
                        .statistics
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| ForecastTexts::default().statistics[i].clone())
                };
                let (c0, ws) = (cols + 1, &mut wb.sheets[new]);
                put(ws, 0, c0, CellValue::Text(name(0)), 0);
                put(ws, 0, c0 + 1, CellValue::Text(name(1)), 0);
                for k in 1..=7_u32 {
                    put(ws, k, c0, CellValue::Text(name(k as usize + 1)), 0);
                    put_formula(
                        ws,
                        k,
                        c0 + 1,
                        format!("FORECAST.ETS.STAT({data},{line},{k},{tail})"),
                        0,
                    );
                }
                let r = CellRange::new(CellRef::new(0, c0), CellRef::new(7, c0 + 1));
                bo_sheet::table::create_table(wb, new, r, &locale).map_err(EngineError::Sheet)?;
                chart_row = 9;
            }
            // The values have no numbers yet, the chart reads them live.
            let kind = if o.columns { "column" } else { "line" };
            if let Some(mut chart) = bo_sheet::chart::new_chart(wb, new, main, kind) {
                // A timeline of plain numbers is the axis too, not a series.
                for p in &mut chart.plots {
                    if p.series.len() == cols as usize {
                        let time = p.series.remove(0);
                        for s in &mut p.series {
                            s.cat_ref.clone_from(&time.val_ref);
                        }
                    }
                }
                bo_sheet::chart::insert_look(&mut chart, None);
                bo_sheet::chart::sheet_look(&mut chart);
                chart.from = CellRef::new(chart_row, cols + 1);
                chart.to = Some(CellRef::new(chart_row + 18, cols + 10));
                let accent = |n: &str| Some(ChartColor::Scheme(n.into()));
                for (i, s) in chart
                    .plots
                    .iter_mut()
                    .flat_map(|p| &mut p.series)
                    .enumerate()
                {
                    let c = accent(if i == 0 { "accent1" } else { "accent2" });
                    if o.columns {
                        s.fill = c;
                    } else {
                        // The bounds are thinner than the forecast.
                        s.line_w = Some(if i < 2 { 28_575 } else { 9_525 });
                        s.line = c;
                    }
                }
                wb.sheets[new].charts.push(chart);
            }
            super::cmd::move_sheet(wb, new, at);
            Ok((times.len(), at))
        })?;
        self.invalidate(None);
        Ok(json!({ "sheet": index, "name": name, "rows": rows }))
    }
}

#[cfg(test)]
#[path = "forecast_cmd_tests.rs"]
mod tests;
