//! Cost of the namespace check when a package is written.
#![allow(clippy::unwrap_used)]
use std::time::Instant;
fn main() {
    for f in std::env::args().skip(1) {
        let b = std::fs::read(&f).unwrap();
        let limits = bo_opc::Limits::default();
        let p = bo_opc::Package::read(&b, &limits).unwrap();
        for _ in 0..3 {
            let t = Instant::now();
            let mut n = 0;
            for q in p.parts() {
                n += bo_opc::namespaces::complete(&q.data, &|_| None).len();
            }
            let scan = t.elapsed();
            let t = Instant::now();
            let out = p.write().unwrap();
            println!("{f}: scan {scan:?} of {n} bytes, zip with scan {:?}, {} bytes", t.elapsed(), out.len());
        }
    }
}
