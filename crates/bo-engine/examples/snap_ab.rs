//! Refreshes the text snapshots and the slide corpus and prints them (temporary).
fn main() {
    let s = std::process::Command::new("bash")
        .args(["-c", "git config core.autocrlf false; INSTA_UPDATE=always cargo test -p bo-engine -p bo-pptx -p bo-render -p bo-cli -p bo-layout -p bo-text -p bo-docx -p bo-model -p bo-odf -p bo-edit -p bo-ui -p bo-binary --no-fail-fast 2>&1 | tee t.log | grep -A5 -E 'FAILED|panicked|^error|test result: F' ; grep -c 'test result: ok' t.log ; grep -A60 'minimal failing input' t.log; git diff -- crates/bo-layout/tests/incremental.proptest-regressions; PROPTEST_CASES=600 cargo test -q -p bo-layout --test incremental rich_edits > p.log 2>&1; tail -c 3000 p.log; grep -A60 'minimal failing input' p.log; cargo run -q -p bo-cli -- sample-slides tests/corpus/slide | tail -1; git add -A crates tests/corpus; echo SNAPBEGIN; git diff --cached --binary -- '*.snap' tests/corpus | gzip -9 | base64 -w 180; echo SNAPEND; git diff --cached --stat | tail -60"])
        .status()
        .expect("bash");
    std::process::exit(s.code().unwrap_or(1));
}
