//! Timing probe (not committed).
#![allow(clippy::unwrap_used)]
use bo_engine::sheet::SheetEngine;
use std::fmt::Write as _;
#[test]
fn time() {
    let mut csv = String::new();
    for i in 0..100_000u32 {
        writeln!(csv, "Khách hàng số {} của tháng {},{}", i * 7919 % 99_991, i % 12, f64::from(i) * 1.37).unwrap();
    }
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(csv.as_bytes(), "big.csv").unwrap();
    let mut s = String::new();
    for col in [0, 1] {
        for _ in 0..5 {
            let t = std::time::Instant::now();
            e.exec_json(&format!(r#"{{"cmd":"autofit","sheet":0,"rows":false,"first":{col},"last":{col}}}"#)).unwrap();
            write!(s, " c{col}={}ms", t.elapsed().as_millis()).unwrap();
        }
    }
    let t = std::time::Instant::now();
    e.exec_json(r#"{"cmd":"format","sheet":0,"range":{"r0":0,"c0":0,"r1":99999,"c1":0},"patch":{"wrap":true}}"#).unwrap();
    write!(s, " wrap={}ms", t.elapsed().as_millis()).unwrap();
    let t = std::time::Instant::now();
    e.exec_json(r#"{"cmd":"autofit","sheet":0,"rows":true,"first":0,"last":99999}"#).unwrap();
    write!(s, " rows={}ms", t.elapsed().as_millis()).unwrap();
    panic!("TIMES{s}");
}
