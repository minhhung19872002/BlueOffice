//! The person stops iterative calculation. In a file of its own: the check is one for the
//! process.

use bo_formula::{set_stop_check, IterativeConfig, Value, Workbook};
use std::sync::atomic::{AtomicU32, Ordering};

static ASKED: AtomicU32 = AtomicU32::new(0);

#[test]
fn iteration_stops_between_rounds_when_asked() {
    set_stop_check(|| ASKED.fetch_add(1, Ordering::Relaxed) == 9);
    let mut wb = Workbook::with_sheets(&["S"]);
    wb.set_iterative(Some(IterativeConfig {
        max_iterations: 100,
        max_change: 0.001,
    }));
    wb.set_a1(0, "A1", "=A1+1").unwrap();
    wb.recalculate();
    assert_eq!(wb.value_a1(0, "A1"), Value::Number(10.0));
    assert!(wb.iteration_cut_short());
    // The next calculation does all its rounds and says nothing.
    wb.recalculate_all();
    assert_eq!(wb.value_a1(0, "A1"), Value::Number(110.0));
    assert!(!wb.iteration_cut_short());
}
