//! Grouping of pivot items (ECMA-376 Part 1, §18.10.1.27 `fieldGroup`):
//! date parts and numeric ranges (`rangePr`, §18.10.1.77) and manual groups
//! (`discretePr`, §18.10.1.26).
//!
//! The group captions (`groupItems`, §18.10.1.37) of a range group are, in
//! order: the "before start" item (`<start`), one item per range / date part,
//! the "after end" item (`>end`), and a trailing blank item when the base field
//! has blanks. Values map to an item index with [`bucket`].

use super::PivotLabels;
use bo_formula::date::{
    days_in_month, parse_datetime_text, serial_to_hms, serial_to_ymd, ymd_to_serial,
};
use bo_formula::DateSystem;
use bo_model::sheet::{CellValue, PivotGroupBy, PivotRangeGroup};

/// Numeric value of a record value for grouping (dates by their serial).
pub(crate) fn number_of(v: &CellValue, sys: DateSystem) -> Option<f64> {
    match v {
        CellValue::Number(n) => Some(*n),
        CellValue::Date(s) => parse_datetime_text(&s.replacen('T', " ", 1), sys)
            .or_else(|| parse_datetime_text(s.split('T').next().unwrap_or(s), sys)),
        _ => None,
    }
}

/// Number of items between the "before" and "after" items.
pub(crate) fn middle_count(r: &PivotRangeGroup, sys: DateSystem) -> usize {
    match r.group_by {
        PivotGroupBy::Range => {
            if r.interval <= 0.0 || r.end < r.start {
                1
            } else {
                // As many as reach the end; an end on a bound belongs to the last one (black-box
                // measurement of 2026-12-27).
                (((r.end - r.start) / r.interval - 1e-9).ceil().max(1.0)) as usize
            }
        }
        PivotGroupBy::Years => {
            let y0 = serial_to_ymd(r.start, sys).map_or(0, |d| d.0);
            let y1 = serial_to_ymd(r.end, sys).map_or(y0, |d| d.0);
            usize::try_from(y1 - y0 + 1).unwrap_or(1).max(1)
        }
        PivotGroupBy::Quarters => 4,
        PivotGroupBy::Months => 12,
        // Ranges of n days from the start (`groupInterval` > 1).
        // As many as reach the end, which itself is not in them when it is on a bound
        // (black-box measurement of 2026-12-28).
        PivotGroupBy::Days if r.interval > 1.0 => ((r.end.floor() - r.start.floor()) / r.interval)
            .ceil()
            .max(1.0) as usize,
        PivotGroupBy::Days => 366,
        PivotGroupBy::Hours => 24,
        PivotGroupBy::Minutes | PivotGroupBy::Seconds => 60,
    }
}

/// Day of a leap year (0-based) of a month / day, the calendar of `days` groups.
fn leap_day_index(m: u32, d: u32) -> usize {
    let before: u32 = (1..m).map(|mm| days_in_month(2000, mm)).sum();
    (before + d - 1) as usize
}

/// Index into the middle items of a value inside the range.
fn middle_index(r: &PivotRangeGroup, v: f64, sys: DateSystem) -> Option<usize> {
    Some(match r.group_by {
        PivotGroupBy::Range => {
            if r.interval <= 0.0 {
                0
            } else {
                ((v - r.start) / r.interval).floor().max(0.0) as usize
            }
        }
        PivotGroupBy::Years => {
            let y0 = serial_to_ymd(r.start, sys)?.0;
            usize::try_from(serial_to_ymd(v, sys)?.0 - y0).ok()?
        }
        PivotGroupBy::Quarters => ((serial_to_ymd(v, sys)?.1 - 1) / 3) as usize,
        PivotGroupBy::Months => (serial_to_ymd(v, sys)?.1 - 1) as usize,
        PivotGroupBy::Days if r.interval > 1.0 => ((v.floor() - r.start.floor()) / r.interval)
            .floor()
            .max(0.0) as usize,
        PivotGroupBy::Days => {
            let (_, m, d) = serial_to_ymd(v, sys)?;
            leap_day_index(m, d)
        }
        PivotGroupBy::Hours => serial_to_hms(v).0 as usize,
        PivotGroupBy::Minutes => serial_to_hms(v).1 as usize,
        PivotGroupBy::Seconds => serial_to_hms(v).2 as usize,
    })
}

/// Group item index of a value; `items` is the number of group items.
pub(crate) fn bucket(r: &PivotRangeGroup, v: &CellValue, items: usize, sys: DateSystem) -> u32 {
    let last = items.saturating_sub(1) as u32;
    let mid = middle_count(r, sys);
    // A trailing blank item exists when there is one more item than the range needs.
    let has_blank = items == mid + 3;
    let Some(x) = number_of(v, sys) else {
        return if has_blank { last } else { 0 };
    };
    let after = ((mid + 1) as u32).min(last);
    if x < r.start {
        return 0;
    }
    if x > r.end {
        return after;
    }
    let days = r.group_by == PivotGroupBy::Days && r.interval > 1.0;
    middle_index(r, x, sys).map_or(0, |i| {
        if days && i >= mid {
            after
        } else {
            (1 + i.min(mid - 1)) as u32
        }
    })
}

/// Short text of a number for range captions.
fn num_text(n: f64) -> String {
    super::value_text(&CellValue::Number((n * 1e9).round() / 1e9))
}

/// `dd/mm/yyyy` text of a serial (captions of the "before" / "after" items).
fn date_text(serial: f64, sys: DateSystem) -> String {
    serial_to_ymd(serial, sys).map_or_else(
        || num_text(serial),
        |(y, m, d)| format!("{d:02}/{m:02}/{y:04}"),
    )
}

/// The group captions of a range group (see the module documentation).
pub(crate) fn range_items(
    r: &PivotRangeGroup,
    integers: bool,
    blank: bool,
    labels: &PivotLabels,
    sys: DateSystem,
) -> Vec<CellValue> {
    let text = |s: String| CellValue::Text(s);
    let bound = |v: f64| {
        if r.dates {
            date_text(v, sys)
        } else {
            num_text(v)
        }
    };
    let mut out = vec![text(format!("<{}", bound(r.start)))];
    let month = |m: usize| {
        labels
            .months
            .get(m)
            .cloned()
            .unwrap_or_else(|| (m + 1).to_string())
    };
    match r.group_by {
        PivotGroupBy::Range => {
            let n = middle_count(r, sys);
            for i in 0..n {
                let a = r.start + r.interval * i as f64;
                let next = a + r.interval;
                // Whole numbers: "0-9"; otherwise the bounds touch: "0-0.5". The last group
                // holds the end itself: "90-100".
                let closed = i + 1 == n && (next - r.end).abs() < 1e-9;
                let b = if integers && r.interval.fract() == 0.0 && !closed {
                    next - 1.0
                } else {
                    next
                };
                out.push(text(format!("{}-{}", num_text(a), num_text(b))));
            }
        }
        PivotGroupBy::Years => {
            let y0 = serial_to_ymd(r.start, sys).map_or(0, |d| d.0);
            for i in 0..middle_count(r, sys) {
                out.push(text((y0 + i as i64).to_string()));
            }
        }
        PivotGroupBy::Quarters => {
            for q in 1..=4 {
                out.push(text(labels.quarter.replace("{n}", &q.to_string())));
            }
        }
        PivotGroupBy::Months => {
            for m in 0..12 {
                out.push(text(month(m)));
            }
        }
        PivotGroupBy::Days if r.interval > 1.0 => {
            // "first day - last day" of each range, in the captions' date form; none goes past
            // the end.
            for i in 0..middle_count(r, sys) {
                let a = r.start.floor() + r.interval * i as f64;
                let b = (a + r.interval - 1.0).min(r.end.floor());
                out.push(text(format!(
                    "{} - {}",
                    date_text(a, sys),
                    date_text(b, sys)
                )));
            }
        }
        PivotGroupBy::Days => {
            for m in 1..=12u32 {
                for d in 1..=days_in_month(2000, m) {
                    out.push(text(format!("{d}-{}", month(m as usize - 1))));
                }
            }
        }
        PivotGroupBy::Hours | PivotGroupBy::Minutes | PivotGroupBy::Seconds => {
            let n = middle_count(r, sys);
            for i in 0..n {
                out.push(text(format!("{i:02}")));
            }
        }
    }
    // The numbers after the ranges start where the last one stops.
    let end = if r.group_by == PivotGroupBy::Range && r.interval > 0.0 {
        r.start + r.interval * middle_count(r, sys) as f64
    } else {
        r.end
    };
    out.push(text(format!(">{}", bound(end))));
    if blank {
        out.push(CellValue::Empty);
    }
    out
}

/// Range bounds of the values of a field: `(min, max, all integers, has blanks)`.
/// `None` when a value is neither a number nor a date (text cannot be grouped
/// by range) or there are no numbers.
pub(crate) fn value_bounds<'a>(
    values: impl Iterator<Item = &'a CellValue>,
    sys: DateSystem,
) -> Option<(f64, f64, bool, bool)> {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut integers = true;
    let mut blank = false;
    for v in values {
        if matches!(v, CellValue::Empty) {
            blank = true;
            continue;
        }
        let x = number_of(v, sys)?;
        integers &= x.fract() == 0.0;
        lo = lo.min(x);
        hi = hi.max(x);
    }
    (lo <= hi).then_some((lo, hi, integers, blank))
}

/// Date range bounds for `rangePr` with dates: from the first value to the day after the last
/// one, or to the last value itself when it has a time (black-box measurement of 2026-12-28).
pub(crate) fn date_bounds(lo: f64, hi: f64) -> (f64, f64) {
    (lo, if hi.fract() == 0.0 { hi + 1.0 } else { hi })
}

/// First serial of the year of `serial` (for tests and year captions).
#[allow(dead_code)]
pub(crate) fn year_start(serial: f64, sys: DateSystem) -> Option<f64> {
    let (y, _, _) = serial_to_ymd(serial, sys)?;
    ymd_to_serial(y, 1, 1, sys)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels() -> PivotLabels {
        PivotLabels::default()
    }

    fn date(y: i64, m: u32, d: u32) -> f64 {
        ymd_to_serial(y, m, d, DateSystem::Date1900).unwrap()
    }

    #[test]
    fn months_and_years() {
        let sys = DateSystem::Date1900;
        let r = PivotRangeGroup {
            group_by: PivotGroupBy::Months,
            auto_start: true,
            auto_end: true,
            start: date(2024, 1, 5),
            end: date(2024, 3, 20),
            interval: 1.0,
            dates: true,
        };
        let items = range_items(&r, true, false, &labels(), sys);
        // "<05/01/2024", Jan … Dec, ">20/03/2024".
        assert_eq!(items.len(), 14);
        assert_eq!(items[0], CellValue::Text("<05/01/2024".into()));
        assert_eq!(items[2], CellValue::Text("Feb".into()));
        let b = |y, m, d| bucket(&r, &CellValue::Number(date(y, m, d)), items.len(), sys);
        assert_eq!(b(2024, 2, 29), 2);
        assert_eq!(b(2024, 3, 20), 3, "the end day is inside");
        assert_eq!(b(2024, 3, 21), 13, "after the end");
        assert_eq!(b(2024, 1, 4), 0, "before the start");
        let y = PivotRangeGroup {
            group_by: PivotGroupBy::Years,
            start: date(2023, 6, 1),
            end: date(2025, 1, 1),
            ..r.clone()
        };
        let items = range_items(&y, true, true, &labels(), sys);
        assert_eq!(items.len(), 3 + 3);
        assert_eq!(items[1], CellValue::Text("2023".into()));
        assert_eq!(items[5], CellValue::Empty);
        assert_eq!(bucket(&y, &CellValue::Number(date(2024, 7, 1)), 6, sys), 2);
        assert_eq!(bucket(&y, &CellValue::Empty, 6, sys), 5, "blank item");
        // ISO date text (cache items of type `d`) groups like its serial.
        assert_eq!(
            bucket(&y, &CellValue::Date("2025-01-01T00:00:00".into()), 6, sys),
            3
        );
    }

    #[test]
    fn ranges_of_days() {
        let sys = DateSystem::Date1900;
        let r = PivotRangeGroup {
            group_by: PivotGroupBy::Days,
            start: date(2025, 1, 1),
            end: date(2025, 1, 21),
            interval: 7.0,
            dates: true,
            ..PivotRangeGroup::default()
        };
        // 1–7, 8–14, 15–21 January.
        let items = range_items(&r, true, false, &labels(), sys);
        assert_eq!(items.len(), 5);
        assert_eq!(items[1], CellValue::Text("01/01/2025 - 07/01/2025".into()));
        let b = |d| bucket(&r, &CellValue::Number(date(2025, 1, d)), 5, sys);
        assert_eq!((b(1), b(7), b(8), b(20)), (1, 1, 2, 3));
        // An end of one's own (days of January): the last range stops there, and on a bound it
        // is the first day after them.
        for (end, last, on_end) in [
            (10, "03/01/2025 - 09/01/2025", 2),
            (11, "10/01/2025 - 11/01/2025", 2),
            (13, "10/01/2025 - 13/01/2025", 2),
            (17, "10/01/2025 - 16/01/2025", 3),
            (18, "17/01/2025 - 18/01/2025", 3),
        ] {
            let r = PivotRangeGroup {
                start: date(2025, 1, 3),
                end: date(2025, 1, end),
                ..r.clone()
            };
            let items = range_items(&r, true, false, &labels(), sys);
            let n = items.len();
            assert_eq!(items[n - 2], CellValue::Text(last.into()));
            assert_eq!(items[n - 1], CellValue::Text(format!(">{end:02}/01/2025")));
            let b = |v: f64| bucket(&r, &CellValue::Number(v), n, sys);
            assert_eq!(b(r.end), on_end, "{end}");
            assert_eq!(b(r.end + 0.5) as usize, n - 1, "{end}");
        }
        // Times: the first day counts whole; a last value with a time is the end itself.
        assert_eq!(date_bounds(5.0, 9.0), (5.0, 10.0));
        assert_eq!(date_bounds(5.5, 9.5), (5.5, 9.5));
        let r = PivotRangeGroup {
            start: r.start + 0.5,
            end: r.start + 20.5,
            interval: 2.0,
            ..r
        };
        let b = |v: f64| bucket(&r, &CellValue::Number(r.start + v), 12, sys);
        assert_eq!((b(0.0), b(6.25), b(6.75), b(20.0)), (1, 4, 4, 11));
    }

    // source: black-box measurement of 2026-12-28 (the values of a refreshed report)
    #[test]
    fn numeric_ranges_of_grown_data() {
        let sys = DateSystem::Date1900;
        for (start, end, interval, n, last, after) in [
            (1.0, 38.0, 10.0, 4, "31-40", ">41"),
            (1.0, 55.0, 10.0, 6, "51-60", ">61"),
            (0.5, 9.5, 2.5, 4, "8-10.5", ">10.5"),
            (0.5, 12.25, 2.5, 5, "10.5-13", ">13"),
            (0.0, 30.0, 10.0, 3, "20-30", ">30"),
            (3.0, 17.0, 5.0, 3, "13-17", ">18"),
            (-5.0, 40.0, 5.0, 9, "35-40", ">40"),
        ] {
            let r = PivotRangeGroup {
                group_by: PivotGroupBy::Range,
                start,
                end,
                interval,
                ..PivotRangeGroup::default()
            };
            let whole = [start, end, interval].iter().all(|v| v.fract() == 0.0);
            let items = range_items(&r, whole, false, &labels(), sys);
            assert_eq!(items.len(), n + 2);
            assert_eq!(items[n], CellValue::Text(last.into()));
            assert_eq!(items[n + 1], CellValue::Text(after.into()));
        }
    }

    #[test]
    fn numeric_ranges() {
        let sys = DateSystem::Date1900;
        let r = PivotRangeGroup {
            group_by: PivotGroupBy::Range,
            start: 0.0,
            end: 100.0,
            interval: 25.0,
            auto_start: false,
            auto_end: false,
            dates: false,
        };
        // 0-24, 25-49, 50-74, 75-100: the end belongs to the last range.
        let items = range_items(&r, true, false, &labels(), sys);
        assert_eq!(items.len(), 6);
        assert_eq!(items[1], CellValue::Text("0-24".into()));
        assert_eq!(items[4], CellValue::Text("75-100".into()));
        let b = |v: f64| bucket(&r, &CellValue::Number(v), 6, sys);
        assert_eq!(
            (b(-1.0), b(0.0), b(24.9), b(25.0), b(100.0), b(101.0)),
            (0, 1, 1, 2, 4, 5)
        );
        // An end between two bounds: the last range is whole, and what follows starts after it,
        // although numbers above the end are not in it.
        let past = PivotRangeGroup {
            end: 110.0,
            ..r.clone()
        };
        let items = range_items(&past, true, false, &labels(), sys);
        assert_eq!(items.len(), 7);
        assert_eq!(items[5], CellValue::Text("100-124".into()));
        assert_eq!(items[6], CellValue::Text(">125".into()));
        let b = |v: f64| bucket(&past, &CellValue::Number(v), 7, sys);
        assert_eq!((b(100.0), b(110.0), b(111.0)), (5, 5, 6));
        let items = range_items(
            &PivotRangeGroup {
                interval: 0.5,
                end: 1.0,
                ..r
            },
            false,
            false,
            &labels(),
            sys,
        );
        assert_eq!(items[1], CellValue::Text("0-0.5".into()));
    }

    #[test]
    fn days_quarters_and_bounds() {
        let sys = DateSystem::Date1900;
        let r = PivotRangeGroup {
            group_by: PivotGroupBy::Days,
            start: date(2023, 1, 1),
            end: date(2024, 12, 31),
            interval: 1.0,
            dates: true,
            ..PivotRangeGroup::default()
        };
        let items = range_items(&r, true, false, &labels(), sys);
        assert_eq!(items.len(), 368);
        assert_eq!(items[60], CellValue::Text("29-Feb".into()));
        // 1 March is day 61 of the leap calendar in every year.
        assert_eq!(
            bucket(&r, &CellValue::Number(date(2023, 3, 1)), 368, sys),
            61
        );
        assert_eq!(
            bucket(&r, &CellValue::Number(date(2024, 3, 1)), 368, sys),
            61
        );
        let q = PivotRangeGroup {
            group_by: PivotGroupBy::Quarters,
            ..r
        };
        assert_eq!(bucket(&q, &CellValue::Number(date(2024, 8, 1)), 6, sys), 3);
        assert_eq!(
            value_bounds(
                [
                    CellValue::Number(3.5),
                    CellValue::Empty,
                    CellValue::Number(-1.0)
                ]
                .iter(),
                sys
            ),
            Some((-1.0, 3.5, false, true))
        );
        assert_eq!(
            value_bounds([CellValue::Text("x".into())].iter(), sys),
            None
        );
        assert_eq!(year_start(date(2024, 5, 5), sys), Some(date(2024, 1, 1)));
    }
}
