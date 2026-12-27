//! The computer's local time for the engines: `NOW()`, `TODAY()`, date filters, printed dates
//! and date fields show the time on the clock of the user, not UTC.

use bo_engine::sheet::SheetEngine;
use chrono::{DateTime, Local, Offset, TimeZone};

/// Local time minus UTC in minutes, with the daylight saving in force now.
pub(crate) fn utc_offset_minutes() -> i32 {
    minutes(&Local::now())
}

/// Gives a workbook engine the time of this moment. Called before every command, as the
/// clock of the engine stands still in between.
pub(crate) fn tell(e: &mut SheetEngine) {
    e.set_now_ms(local_ms(&Local::now()));
}

fn minutes<Z: TimeZone>(t: &DateTime<Z>) -> i32 {
    t.offset().fix().local_minus_utc() / 60
}

/// Milliseconds from 1970-01-01 00:00 on the local clock to the local time.
fn local_ms<Z: TimeZone>(t: &DateTime<Z>) -> u64 {
    let ms = t.timestamp_millis() + i64::from(minutes(t)) * 60_000;
    u64::try_from(ms).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 05:30 on 28 December in Vietnam is still 27 December in UTC.
    #[test]
    fn today_is_the_local_day() {
        let zone = chrono::FixedOffset::east_opt(7 * 3600).unwrap();
        let t = zone.with_ymd_and_hms(2026, 12, 28, 5, 30, 0).unwrap();
        assert_eq!(minutes(&t), 420);
        let mut e = SheetEngine::with_bundled_fonts();
        e.set_now_ms(local_ms(&t));
        let call = |e: &mut SheetEngine, m: &str, a: &[serde_json::Value]| {
            crate::sheet_cmds::dispatch(e, m, a).unwrap()
        };
        call(&mut e, "newWorkbook", &[json!("a.xlsx")]);
        call(
            &mut e,
            "setInputs",
            &[
                json!(0),
                json!("[[0,0,\"=TEXT(TODAY(),\\\"yyyy-mm-dd\\\")\"],[1,0,\"=TEXT(NOW(),\\\"hh:mm\\\")\"]]"),
            ],
        );
        let shown = |e: &SheetEngine, row| e.cell(0, row, 0).unwrap().display;
        assert_eq!(shown(&e, 0), "2026-12-28");
        assert_eq!(shown(&e, 1), "05:30");
    }
}
