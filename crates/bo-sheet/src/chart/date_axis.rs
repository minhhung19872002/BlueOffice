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
    unit: Unit,
    /// The number of the first place since the epoch, in `unit`.
    first: i64,
    date1904: bool,
}

/// A distance between two names of the axis (§21.2.2.103 majorUnit, §21.2.2.104 majorTimeUnit), when
/// the file sets none.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Step {
    unit: Unit,
    n: i64,
    /// The least room of a level and of a turned name, in lines of text.
    pub level: f64,
    pub turned: f64,
    /// Only for names as narrow as the number of a day.
    pub narrow: bool,
}

/// §21.2.2.17 baseTimeUnit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Unit {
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
            unit,
            first,
            date1904,
        })
    }

    /// The same axis with its points at the places `at`.
    pub(crate) fn moved(&self, at: Vec<usize>) -> Dates {
        Dates { at, ..self.clone() }
    }

    /// The steps the axis can have, the shortest first. Days are counted by 1, 2 and 7, level names
    /// also by 14 and 21, then by months and years; months and years by any number. Measured through
    /// the object model on 500 charts of 12 to 1100 dates, 200 to 740 pt wide, labels of 9 pt.
    pub(super) fn steps(&self) -> impl Iterator<Item = Step> {
        const NEVER: f64 = f64::MAX;
        let step = |unit, n, level, turned| Step {
            unit,
            n,
            level,
            turned,
            narrow: unit == Unit::Days && turned == NEVER,
        };
        let days = [
            step(Unit::Days, 1, 1.0, 1.21),
            step(Unit::Days, 2, 1.0, 1.21),
            step(Unit::Days, 7, 1.0, 2.0),
            step(Unit::Days, 14, 1.0, NEVER),
            step(Unit::Days, 21, 1.2, NEVER),
            step(Unit::Months, 1, 1.0, 1.21),
            step(Unit::Months, 2, 1.2, 1.55),
            step(Unit::Months, 3, 1.0, NEVER),
        ];
        let (short, rest) = match self.unit {
            Unit::Days => (days.len(), Unit::Years),
            u => (0, u),
        };
        let any = (1..=MOST).map(move |n| step(rest, n, 1.0, 1.21));
        days.into_iter().take(short).chain(any)
    }

    /// How many places a step is long, on average.
    pub(super) fn length(&self, s: Step) -> f64 {
        let one = match (self.unit, s.unit) {
            (Unit::Days, Unit::Months) => 365.25 / 12.0,
            (Unit::Days, Unit::Years) => 365.25,
            (Unit::Months, Unit::Years) => 12.0,
            _ => 1.0,
        };
        one * s.n as f64
    }

    /// The places a step from the first one apart, the end of the axis included when one is there.
    pub(super) fn marks(&self, s: Step) -> Vec<usize> {
        let end = self.names.len() as i64;
        let start = match (self.unit, s.unit) {
            (Unit::Days, Unit::Months | Unit::Years) => {
                serial_to_datetime(self.first as f64, self.date1904, 0)
            }
            _ => None,
        };
        let months = if s.unit == Unit::Years { 12 * s.n } else { s.n };
        let at = |k: i64| match &start {
            Some(d) => {
                let m = i64::from(d.year) * 12 + i64::from(d.month) - 1 + k * months;
                // The same day of the month, or its last one.
                let day = (0..4).find_map(|back| {
                    let day = d.day.checked_sub(back)?;
                    let (y, m) = ((m / 12) as i32, (m % 12) as u32 + 1);
                    let v = datetime_to_serial(y, m, day, 0, 0, 0.0, self.date1904)?;
                    let same = serial_to_datetime(v, self.date1904, 0)?.month == m;
                    same.then_some(v as i64)
                });
                day.map(|v| v - self.first)
            }
            None => Some(k * self.length(s) as i64),
        };
        (0..)
            .map_while(at)
            .take_while(|i| *i <= end)
            .map(|i| i as usize)
            .collect()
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

    // source: calendar.
    #[test]
    fn marks_are_months_and_years_apart() {
        let days = |n: u32| (0..n).map(|k| 37257.0 + f64::from(k)).collect::<Vec<_>>();
        let marks = |d: &Dates, unit, n| {
            d.marks(Step {
                unit,
                n,
                level: 1.0,
                turned: 1.0,
                narrow: false,
            })
        };
        let d = dates(&days(90), None);
        assert_eq!(marks(&d, Unit::Days, 28), [0, 28, 56, 84]);
        // The first of February, March and April 2002.
        assert_eq!(marks(&d, Unit::Months, 1), [0, 31, 59, 90]);
        assert_eq!(
            marks(&dates(&days(800), None), Unit::Years, 1),
            [0, 365, 730]
        );
        // 31 January, 28 February, 31 March.
        let late: Vec<f64> = days(100)[30..].to_vec();
        assert_eq!(marks(&dates(&late, None), Unit::Months, 1), [0, 28, 59]);
    }

    #[test]
    fn an_axis_of_texts_or_of_too_many_days_has_none() {
        assert!(Dates::new(&[Some(1.0), None], None, false, &mut |_| String::new()).is_none());
        let far = [Some(1.0), Some(2.0), Some(60_000.0)];
        assert!(Dates::new(&far, None, false, &mut |_| String::new()).is_none());
    }
}
