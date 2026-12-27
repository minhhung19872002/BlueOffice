//! Refreshes the text snapshots and prints them (temporary).
fn main() {
    let s = std::process::Command::new("bash")
        .args(["-c", "INSTA_UPDATE=always cargo test -p bo-engine -p bo-pptx -p bo-render -p bo-cli --no-fail-fast 2>&1 | grep -E 'FAILED|panicked|^error|test result: F' ; git add -A crates; echo SNAPBEGIN; git diff --cached --binary -- '*.snap' | gzip -9 | base64 -w 180; echo SNAPEND; git diff --cached --stat -- crates | tail -60"])
        .status()
        .expect("bash");
    std::process::exit(s.code().unwrap_or(1));
}
