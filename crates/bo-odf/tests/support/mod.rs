//! Tallies shared by the corpus comparisons.
#![allow(dead_code, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::PathBuf;

/// The files of `tests/corpus/<dir>` with extension `ext`, sorted.
pub fn corpus(dir: &str, ext: &str) -> Vec<PathBuf> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(dir);
    let mut v: Vec<PathBuf> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    v.sort();
    assert!(v.len() > 1, "no corpus files");
    v
}

/// How often a property is present in the source, how often it comes back different.
#[derive(Default, Clone)]
pub struct Count {
    pub total: usize,
    pub lost: usize,
    pub files: Vec<String>,
    pub example: String,
}

/// Counts per property name.
#[derive(Default)]
pub struct Tally(pub BTreeMap<String, Count>);

impl Tally {
    /// One occurrence of `name` in `file`: `before` in the source, `after` once converted back.
    pub fn check(&mut self, file: &str, name: &str, before: &str, after: &str) {
        let c = self.0.entry(name.to_owned()).or_default();
        c.total += 1;
        if before != after {
            c.lost += 1;
            if c.files.last().is_none_or(|f| f != file) {
                c.files.push(file.to_owned());
            }
            // `BO_ODF_LOSS=<property>`: every loss of it.
            if std::env::var("BO_ODF_LOSS").is_ok_and(|v| v == name) {
                println!("{file}: {before} → {after}");
            }
            if c.example.is_empty() {
                let cut = |s: &str| s.chars().take(110).collect::<String>();
                c.example = format!("{file}: {} → {}", cut(before), cut(after));
            }
        }
    }

    /// Facts of one place compared by name: those of the source, and those only the result has.
    pub fn facts(
        &mut self,
        file: &str,
        a: &BTreeMap<&'static str, String>,
        b: &BTreeMap<&'static str, String>,
    ) {
        for (k, v) in a {
            self.check(file, k, v, b.get(k).map_or("-", String::as_str));
        }
        for (k, v) in b {
            if !a.contains_key(k) {
                self.check(file, &format!("added {k}"), "-", v);
            }
        }
    }

    /// Adds what was counted elsewhere.
    pub fn merge(&mut self, other: Tally) {
        for (name, o) in other.0 {
            let c = self.0.entry(name).or_default();
            c.total += o.total;
            c.lost += o.lost;
            c.files.extend(o.files);
            if c.example.is_empty() {
                c.example = o.example;
            }
        }
    }

    /// The table of losses, the most frequent first.
    pub fn report(&self) -> String {
        let mut rows: Vec<_> = self.0.iter().filter(|(_, c)| c.lost > 0).collect();
        rows.sort_by_key(|(_, c)| std::cmp::Reverse(c.lost));
        let mut out = String::new();
        for (name, c) in rows {
            out.push_str(&format!(
                "{name:<28} {:>6}/{:<6} {:>4} files  {}\n",
                c.lost,
                c.total,
                c.files.len(),
                c.example
            ));
        }
        out
    }

    /// Fails for every property lost in a larger share of its places than `known` says
    /// (percent; a property not listed is never lost). Shares, not counts: a new corpus file
    /// does not move them.
    pub fn assert_known(&self, known: &[(&str, usize)]) {
        let mut wrong = Vec::new();
        for (name, c) in &self.0 {
            let allowed = known.iter().find(|(n, _)| n == name).map_or(0, |(_, n)| *n);
            let share = (c.lost * 100).div_ceil(c.total);
            if share > allowed {
                wrong.push(format!("(\"{name}\", {share}), // was {allowed}"));
            }
            if share < allowed {
                println!("better than known: (\"{name}\", {share}), // was {allowed}");
            }
        }
        assert!(
            wrong.is_empty(),
            "lost more often than known:\n{}\n{}",
            wrong.join("\n"),
            self.report()
        );
    }
}

/// `odt` with its `content.xml` changed by `f`.
#[allow(dead_code)]
pub fn with_content(odt: &[u8], f: impl FnOnce(&str) -> String) -> Vec<u8> {
    let mut f = Some(f);
    changed(odt, |name, xml| {
        (name == "content.xml").then(|| f.take().unwrap()(xml))
    })
}

/// `odt` with its `content.xml` and `styles.xml` changed by `f`.
#[allow(dead_code)]
pub fn with_parts(odt: &[u8], f: impl Fn(&str) -> String) -> Vec<u8> {
    changed(odt, |_, xml| Some(f(xml)))
}

fn changed(odt: &[u8], mut f: impl FnMut(&str, &str) -> Option<String>) -> Vec<u8> {
    use std::io::{Read, Write};
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(odt)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).unwrap();
        let name = entry.name().unwrap().into_owned();
        if matches!(name.as_str(), "content.xml" | "styles.xml") {
            let text = String::from_utf8(data).unwrap();
            data = f(&name, &text).unwrap_or(text).into_bytes();
        }
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        out.start_file(name, stored).unwrap();
        out.write_all(&data).unwrap();
    }
    out.finish().unwrap().into_inner()
}
