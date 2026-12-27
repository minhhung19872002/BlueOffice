//! Compares the speed of two versions (temporary).
fn main() {
    let s = std::process::Command::new("bash")
        .args(["crates/bo-engine/examples/speed3.sh"])
        .status()
        .expect("bash");
    std::process::exit(s.code().unwrap_or(1));
}
