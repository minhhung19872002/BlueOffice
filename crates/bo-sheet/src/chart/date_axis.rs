//! The date axis (ECMA-376 Part 1, §21.2.2.39 dateAx): its categories are days, months or years in
//! equal steps, and each point stands at its own date, however many lie between it and the next.

use crate::numfmt::{datetime_to_serial, serial_to_datetime};

/// The most places an axis has; charts over longer times keep one place a point.
pub(super) const MOST: i64 = 20_000;

/// The places of a date axis.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Dates {
    /// The place of each point.
    pub at: Vec<usize>,
    /// The name of each place.
    pub names: Vec<String>,
}

/// §21.2.2.17 baseTimeUnit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Days,
    Months,
    Years,
}

/// The unit the axis counts in: the one the file names, else by the smallest step between two dates (a
/// year, or 28 days for months; measured).
fn unit(days: &[i64], base: Option<&str>) -> Unit {
    match base {
        Some("days") => return Unit::Days,
        Some("months") => return Unit::Months,
        Some("years") => return Unit::Years,
        _ => {}
    }
    let mut sorted = days.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    match sorted.windows(2).map(|w| w[1] - w[0]).min() {
        Some(365..) => Unit::Years,
        Some(28..) => Unit::Months,
        _ => Unit::Days,
    }
}

impl Dates {
    /// The places of points at `serials`; `name` writes the date of a place. `None` when a point has
    /// no date, or the axis would be too long.
    pub(crate) fn new(
        serials: &[Option<f64>],
        base: Option<&str>,
        date1904: bool,
        name: &mut dyn FnMut(f64) -> String,
    ) -> Option<Dates> {
        let days: Vec<i64> = serials
            .iter()
            .map(|s| {
                s.filter(|v| (0.0..3e6).contains(v))
                    .map(|v| v.floor() as i64)
            })
            .collect::<Option<_>>()?;
        let unit = unit(&days, base);
        // The number of each date's place since the epoch.
        let step = |day: i64| {
            let d = serial_to_datetime(day as f64, date1904, 0)?;
            Some(match unit {
                Unit::Days => day,
                Unit::Months => i64::from(d.year) * 12 + i64::from(d.month) - 1,
                Unit::Years => i64::from(d.year),
            })
        };
        let steps: Vec<i64> = days.iter().map(|d| step(*d)).collect::<Option<_>>()?;
        let (first, last) = (*steps.iter().min()?, *steps.iter().max()?);
        if last - first >= MOST {
            return None;
        }
        let names = (first..=last)
            .map(|k| {
                let serial = match unit {
                    Unit::Days => Some(k as f64),
                    Unit::Months => start((k / 12) as i32, (k % 12) as u32 + 1, date1904),
                    Unit::Years => start(k as i32, 1, date1904),
                };
                serial.map_or_else(String::new, &mut *name)
            })
            .collect();
        Some(Dates {
            at: steps.iter().map(|s| (s - first) as usize).collect(),
            names,
        })
    }
}

/// The first day of a month.
fn start(year: i32, month: u32, date1904: bool) -> Option<f64> {
    datetime_to_serial(year, month, 1, 0, 0, 0.0, date1904)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn dates(serials: &[f64], base: Option<&str>) -> Dates {
        let s: Vec<Option<f64>> = serials.iter().map(|v| Some(*v)).collect();
        Dates::new(&s, base, false, &mut |v| format!("{v}")).unwrap()
    }

    // source: calendar — 37257 is 1 January 2002.
    #[test]
    fn points_stand_at_their_dates() {
        // Every day from the first to the last.
        let d = dates(&[37257.0, 37258.0, 37261.0], None);
        assert_eq!(d.at, [0, 1, 4]);
        assert_eq!(d.names.len(), 5);
        // Months of different length are one place each; a missing one stays free.
        let d = dates(&[37257.0, 37288.0, 37347.0], None);
        assert_eq!(d.at, [0, 1, 3]);
        assert_eq!(d.names, ["37257", "37288", "37316", "37347"]);
        // Years.
        assert_eq!(dates(&[37257.0, 38353.0], None).at, [0, 3]);
        // The unit of the file.
        assert_eq!(dates(&[37257.0, 37288.0], Some("days")).at, [0, 31]);
        // Out of order.
        assert_eq!(dates(&[37261.0, 37257.0], None).at, [4, 0]);
    }

    #[test]
    fn an_axis_of_texts_or_of_too_many_days_has_none() {
        assert!(Dates::new(&[Some(1.0), None], None, false, &mut |_| String::new()).is_none());
        let far = [Some(1.0), Some(2.0), Some(60_000.0)];
        assert!(Dates::new(&far, None, false, &mut |_| String::new()).is_none());
    }
}
