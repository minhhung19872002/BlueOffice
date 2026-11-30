//! Agreement of BlueOffice's own English hyphenation rules (ADR-0011) with hyphen positions
//! observed black-box in the reference word processor (layout round 15: English words in
//! narrow justified columns with automatic hyphenation, read from its PDF export). The
//! observations stay outside the repository; run with
//! `BO_HYPHEN_REF=<word TAB offsets file> cargo test -p bo-layout --test hyphen_eval -- --ignored --nocapture`.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_layout::hyphenation_points;

#[test]
#[ignore = "needs the reference observations (BO_HYPHEN_REF)"]
fn reference_agreement() {
    let Some(path) = std::env::var_os("BO_HYPHEN_REF") else {
        return;
    };
    let data = std::fs::read_to_string(path).unwrap();
    let (mut seen, mut found, mut words, mut words_all) = (0, 0, 0, 0);
    let mut misses = Vec::new();
    for line in data.lines() {
        let Some((word, offs)) = line.split_once('\t') else {
            continue;
        };
        let ours = hyphenation_points(word);
        let want: Vec<usize> = offs.split(',').filter_map(|s| s.parse().ok()).collect();
        words += 1;
        let mut all = true;
        for p in &want {
            seen += 1;
            if ours.contains(p) {
                found += 1;
            } else {
                all = false;
                misses.push(format!("{word}\t{p}\t{ours:?}"));
            }
        }
        if all {
            words_all += 1;
        }
    }
    println!(
        "breaks {found}/{seen} = {:.1} %, words with every break {words_all}/{words} = {:.1} %",
        100.0 * f64::from(found) / f64::from(seen.max(1)),
        100.0 * f64::from(words_all) / f64::from(words.max(1))
    );
    if let Some(out) = std::env::var_os("BO_HYPHEN_MISSES") {
        std::fs::write(out, misses.join("\n")).unwrap();
    }
}
