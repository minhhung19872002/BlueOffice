//! Compares the speed of two versions (temporary).
fn main() {
    let s = std::process::Command::new("bash")
        .args(["crates/bo-engine/examples/speed_ab.sh"])
        .status()
        .expect("bash");
    std::process::exit(s.code().unwrap_or(1));
}
