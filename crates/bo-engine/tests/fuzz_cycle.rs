//! Fuzzing of the whole life of a damaged file: open → lay out → save → open the saved
//! copy (BlueOffice-PROMPT §7). `fuzz_smoke.rs` only opens; a file that opens after a
//! repair can still break the layout, the writer or the next open.
//!
//! The mutations are structure aware: elements and attributes of the corpus files are
//! dropped, duplicated, moved between parts and given extreme or foreign values, so most
//! inputs stay well formed and reach the code behind the XML reader. Text formats (HTML,
//! MHTML, SYLK, DIF, formatted text, CSV, XML Spreadsheet 2003) are mutated as text.
//!
//! Every input must return without a panic, within a time budget and a heap budget, and
//! a file the engine saved must open again.
//!
//! One short round runs in CI. Soak mode:
//! `BO_FUZZ_SECONDS=3600 BO_FUZZ_OUT=<dir> cargo test -p bo-engine --test fuzz_cycle -- --nocapture`
//! keeps going after a failure, writes each new kind of failure to `<dir>` and reports
//! them at the end; `BO_FUZZ_SEED=<hex>` starts elsewhere; `BO_FUZZ_FILE=<file>` runs one
//! file (`replay_one_file`). A hang or a runaway allocation cannot be unwound: the
//! watchdog writes the input and ends the process.

use bo_engine::sheet::ViewRequest;
use bo_engine::{Engine, SheetEngine};
use bo_opc::{Limits, Package};
use stats_alloc::{StatsAlloc, INSTRUMENTED_SYSTEM};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[global_allocator]
static GLOBAL: &StatsAlloc<std::alloc::System> = &INSTRUMENTED_SYSTEM;

/// Per-input time budget. Unoptimised builds on busy CI machines are slow; a real hang
/// takes minutes.
const BUDGET: Duration = Duration::from_secs(20);
/// Heap an input may hold on top of what was in use before it (corpus files are < 1 MB).
const HEAP: i64 = 768 << 20;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % (n.max(1) as u64)).unwrap_or(0)
    }
    fn pick<'a, T: ?Sized>(&mut self, v: &[&'a T]) -> &'a T {
        v[self.below(v.len())]
    }
}

/// Values that break arithmetic, lookups and allocations.
const VALUES: &[&str] = &[
    "",
    "0",
    "1",
    "-1",
    "2",
    "255",
    "256",
    "32767",
    "65535",
    "65536",
    "1048576",
    "16384",
    "2147483647",
    "-2147483648",
    "4294967295",
    "9223372036854775807",
    "-9223372036854775808",
    "99999999999999999999",
    "1e308",
    "-1e308",
    "1e-320",
    "NaN",
    "INF",
    "50%",
    "-100000%",
    "true",
    "ế",
    "rId1",
    "A1",
    "A1:XFD1048576",
    "XFD1048576",
    "B2:A1",
    "#REF!",
    "FFFFFF",
    "auto",
];

/// Byte ranges of the tags `<…>` of `xml`.
fn tags(xml: &str) -> Vec<(usize, usize)> {
    let b = xml.as_bytes();
    let mut v = Vec::new();
    let mut i = 0;
    while let Some(s) = b[i..].iter().position(|c| *c == b'<') {
        let s = i + s;
        let Some(e) = b[s..].iter().position(|c| *c == b'>') else {
            break;
        };
        v.push((s, s + e + 1));
        i = s + e + 1;
    }
    v
}

/// The element starting at tag `k`: its byte range up to the matching end tag.
fn element(xml: &str, tags: &[(usize, usize)], k: usize) -> Option<(usize, usize)> {
    let (s, e) = tags[k];
    let t = &xml[s..e];
    if t.starts_with("</") || t.starts_with("<?") || t.starts_with("<!") {
        return None;
    }
    if t.ends_with("/>") {
        return Some((s, e));
    }
    let mut depth = 0usize;
    for &(a, b) in &tags[k..] {
        let t = &xml[a..b];
        if t.starts_with("</") {
            depth -= 1;
            if depth == 0 {
                return Some((s, b));
            }
        } else if !t.ends_with("/>") && !t.starts_with("<?") && !t.starts_with("<!") {
            depth += 1;
        }
    }
    None
}

/// Byte ranges of the attribute values inside the tag `s..e`.
fn values(xml: &str, s: usize, e: usize) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut i = s;
    while let Some(q) = xml[i..e].find("=\"") {
        let a = i + q + 2;
        let Some(n) = xml[a..e].find('"') else { break };
        v.push((a, a + n));
        i = a + n + 1;
    }
    v
}

/// One structural mutation of `xml`; `pool` holds elements of other parts.
fn mutate(rng: &mut Rng, xml: &mut String, pool: &[String]) {
    let tags = tags(xml);
    if tags.is_empty() {
        return;
    }
    // Skip the root's start tag most of the time: losing it only tests the XML reader.
    let k = (1 + rng.below(tags.len())).min(tags.len() - 1);
    let (s, e) = tags[k];
    match rng.below(10) {
        // An attribute (or, without attributes, the following text) gets another value.
        0..=3 => {
            let near = (k..tags.len()).find_map(|k| {
                let v = values(xml, tags[k].0, tags[k].1);
                (!v.is_empty()).then_some(v)
            });
            if let Some(v) = near {
                let (a, b) = v[rng.below(v.len())];
                xml.replace_range(a..b, rng.pick(VALUES));
            }
        }
        // An attribute takes the value of another one.
        4 => {
            let all: Vec<_> = tags
                .iter()
                .skip(rng.below(tags.len()))
                .take(200)
                .flat_map(|t| values(xml, t.0, t.1))
                .collect();
            if all.len() > 1 {
                let (a, b) = all[rng.below(all.len())];
                let (c, d) = all[rng.below(all.len())];
                let v = xml[c..d].to_owned();
                xml.replace_range(a..b, &v);
            }
        }
        // An attribute is dropped.
        5 => {
            let v = values(xml, s, e);
            if !v.is_empty() {
                let (a, b) = v[rng.below(v.len())];
                if let Some(sp) = xml[s..a].rfind(' ') {
                    xml.replace_range(s + sp..=b, "");
                }
            }
        }
        // An element is dropped, repeated, nested in itself or replaced by a foreign one.
        n => {
            let Some((a, b)) = element(xml, &tags, k) else {
                return;
            };
            if b - a > 40_000 {
                return;
            }
            let el = xml[a..b].to_owned();
            match n {
                6 => xml.replace_range(a..b, ""),
                7 => {
                    let times = [1, 2, 7, 40][rng.below(4)];
                    let times = times.min(1 + 40_000 / el.len().max(1));
                    xml.insert_str(b, &el.repeat(times));
                }
                8 => {
                    // Nested: the element inside itself, a few levels deep.
                    if let Some(at) = el.rfind("</") {
                        let (open, close) = el.split_at(at);
                        let depth = 1 + rng.below(if el.len() < 2_000 { 30 } else { 3 });
                        let mut nested = open.repeat(depth);
                        nested.push_str(&el);
                        nested.push_str(&close.repeat(depth));
                        xml.replace_range(a..b, &nested);
                    }
                }
                _ if !pool.is_empty() => {
                    let p = &pool[rng.below(pool.len())];
                    if rng.below(2) == 0 {
                        xml.replace_range(a..b, p);
                    } else {
                        xml.insert_str(b, p);
                    }
                }
                _ => {}
            }
        }
    }
}

/// A few elements of `xml` for [`mutate`]'s pool.
fn sample_elements(rng: &mut Rng, xml: &str, out: &mut Vec<String>) {
    let tags = tags(xml);
    for _ in 0..12 {
        if tags.is_empty() {
            return;
        }
        let k = rng.below(tags.len());
        if let Some((a, b)) = element(xml, &tags, k) {
            if b - a < 6_000 {
                out.push(xml[a..b].to_owned());
            }
        }
    }
}

fn corpus(dirs: &[&str], ext: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut v: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(root.join(d)).ok())
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .collect();
    v.sort();
    v
}

/// Opens, lays out, saves and opens again; the error is a broken promise (not a panic).
fn cycle_doc(bytes: &[u8], name: &str) -> Result<(), String> {
    let mut e = Engine::with_bundled_fonts();
    let Ok(info) = e.open(bytes, name) else {
        return Ok(());
    };
    let deck = info.kind == "slide";
    let last = info.page_count.saturating_sub(1);
    for p in [0, last / 2, last] {
        let _ = e.page_json(p);
        if deck {
            let _ = e.slide_json(p);
        }
    }
    let saved = if deck { e.save_pptx() } else { e.save_docx() };
    let saved = saved.map_err(|err| format!("does not save: {err}"))?;
    let mut again = Engine::with_bundled_fonts();
    let ext = if deck { "saved.pptx" } else { "saved.docx" };
    let info2 = again
        .open(&saved, ext)
        .map_err(|err| format!("saved copy does not open: {err}"))?;
    if deck && info2.page_count != info.page_count {
        return Err(format!(
            "saved copy has {} slides, not {}",
            info2.page_count, info.page_count
        ));
    }
    let _ = again.page_json(0);
    Ok(())
}

fn cycle_sheet(bytes: &[u8], name: &str) -> Result<(), String> {
    let mut e = SheetEngine::with_bundled_fonts();
    let Ok(info) = e.open(bytes, name) else {
        return Ok(());
    };
    for sheet in 0..info.sheets.len().min(8) {
        for scroll in [0.0, 4_000.0] {
            let _ = e.render_json(&ViewRequest {
                sheet,
                scroll_x: scroll,
                scroll_y: scroll,
                width: 900.0,
                height: 600.0,
            });
        }
    }
    let _ = e.exec_json(r#"{"cmd":"calculate"}"#);
    let saved = e
        .save("xlsx", 0)
        .map_err(|err| format!("does not save: {err}"))?;
    let mut again = SheetEngine::with_bundled_fonts();
    let info2 = again
        .open(&saved, "saved.xlsx")
        .map_err(|err| format!("saved copy does not open: {err}"))?;
    if info2.sheets.len() != info.sheets.len() {
        return Err(format!(
            "saved copy has {} sheets, not {}",
            info2.sheets.len(),
            info.sheets.len()
        ));
    }
    Ok(())
}

fn is_sheet(ext: &str) -> bool {
    matches!(
        ext,
        "xlsx" | "xlsm" | "slk" | "dif" | "prn" | "csv" | "dbf" | "xml" | "htm"
    )
}

fn cycle(bytes: &[u8], ext: &str) -> Result<(), String> {
    let name = format!("fuzz.{ext}");
    if is_sheet(ext) {
        cycle_sheet(bytes, &name)
    } else {
        cycle_doc(bytes, &name)
    }
}

struct Running {
    what: String,
    ext: String,
    bytes: Arc<Vec<u8>>,
    since: Instant,
    heap: i64,
}

type Slot = Arc<Mutex<Option<Running>>>;

fn in_use() -> i64 {
    let s = GLOBAL.stats();
    // A reallocation counts in `bytes_allocated` / `bytes_deallocated` as its difference.
    i64::try_from(s.bytes_allocated).unwrap_or(i64::MAX)
        - i64::try_from(s.bytes_deallocated).unwrap_or(0)
}

fn out_dir() -> Option<PathBuf> {
    std::env::var_os("BO_FUZZ_OUT").map(PathBuf::from)
}

/// Keeps an input that failed; returns where.
fn keep(kind: &str, ext: &str, bytes: &[u8]) -> String {
    let Some(dir) = out_dir() else {
        return "BO_FUZZ_OUT not set".into();
    };
    let _ = std::fs::create_dir_all(&dir);
    let safe: String = kind
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(90)
        .collect();
    let path = dir.join(format!("{safe}.{ext}"));
    if !path.exists() {
        let _ = std::fs::write(&path, bytes);
        let _ = std::fs::write(path.with_extension("txt"), kind);
    }
    path.display().to_string()
}

/// Ends the process when an input runs out of time or heap (neither can be unwound).
fn watchdog(slot: Slot) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(20));
        let Ok(guard) = slot.lock() else { return };
        let Some(r) = guard.as_ref() else { continue };
        let grown = in_use() - r.heap;
        let kind = if r.since.elapsed() > BUDGET {
            format!("hang {}", r.what)
        } else if grown > HEAP {
            format!("heap {} MB {}", grown >> 20, r.what)
        } else {
            continue;
        };
        let at = keep(&kind, &r.ext, &r.bytes);
        eprintln!("FUZZ {kind} → {at}");
        std::process::exit(101);
    });
}

/// Runs inputs, collecting each kind of failure once.
struct Driver {
    slot: Slot,
    failures: BTreeMap<String, String>,
    last_panic: Arc<Mutex<String>>,
    runs: u64,
}

impl Driver {
    fn new() -> Driver {
        let slot: Slot = Arc::default();
        watchdog(slot.clone());
        let last_panic: Arc<Mutex<String>> = Arc::default();
        let sink = last_panic.clone();
        std::panic::set_hook(Box::new(move |info| {
            let at = info
                .location()
                .map_or_else(String::new, |l| format!("{}:{}", l.file(), l.line()));
            if let Ok(mut s) = sink.lock() {
                *s = format!("panic {at} {}", info.payload_as_str().unwrap_or(""));
            }
        }));
        Driver {
            slot,
            failures: BTreeMap::new(),
            last_panic,
            runs: 0,
        }
    }

    fn run(&mut self, what: &str, ext: &str, bytes: Vec<u8>) {
        let bytes = Arc::new(bytes);
        self.runs += 1;
        if let Ok(mut s) = self.slot.lock() {
            *s = Some(Running {
                what: what.to_owned(),
                ext: ext.to_owned(),
                bytes: bytes.clone(),
                since: Instant::now(),
                heap: in_use(),
            });
        }
        // A stack overflow kills the process: the input must be on disk before it runs.
        if let Some(dir) = out_dir() {
            let _ = std::fs::write(
                dir.join(format!("current-{}.{ext}", std::process::id())),
                &*bytes,
            );
        }
        let result = catch_unwind(AssertUnwindSafe(|| cycle(&bytes, ext)));
        if let Ok(mut s) = self.slot.lock() {
            *s = None;
        }
        let (key, detail) = match result {
            Ok(Ok(())) => return,
            Ok(Err(e)) => (e.clone(), e),
            Err(_) => {
                let p = self
                    .last_panic
                    .lock()
                    .map(|s| s.clone())
                    .unwrap_or_default();
                // One entry per place, whatever the values in the message.
                let place = p.split(' ').take(2).collect::<Vec<_>>().join(" ");
                (place, p)
            }
        };
        if self.failures.contains_key(&key) {
            return;
        }
        let at = keep(&key, ext, &bytes);
        eprintln!("FUZZ {detail} ({what}) → {at}");
        self.failures.insert(key, detail);
    }
}

/// `count` mutations of every package of the corpus with extension `ext`.
fn packages(d: &mut Driver, rng: &mut Rng, dirs: &[&str], ext: &str, count: usize, step: usize) {
    let files = corpus(dirs, ext);
    assert!(!files.is_empty(), "no .{ext} in {dirs:?}");
    let first = rng.below(step);
    let mut pool: Vec<String> = Vec::new();
    for path in files.iter().skip(first).step_by(step) {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let bytes = std::fs::read(path).expect("corpus file");
        let pkg = Package::read(&bytes, &Limits::default()).expect("corpus file opens");
        let xml: Vec<(String, String)> = pkg
            .parts()
            .iter()
            .filter(|p| {
                let n = p.name.to_ascii_lowercase();
                n.ends_with(".xml") || n.ends_with(".rels") || n.ends_with(".vml")
            })
            .filter_map(|p| Some((p.name.clone(), String::from_utf8(p.data.clone()).ok()?)))
            .collect();
        if xml.is_empty() {
            continue;
        }
        for k in 0..count {
            let mut m = pkg.clone();
            let mut touched = String::new();
            for _ in 0..=rng.below(4) {
                let (part, original) = &xml[rng.below(xml.len())];
                if rng.below(3) == 0 {
                    sample_elements(rng, original, &mut pool);
                    if pool.len() > 400 {
                        pool.drain(..200);
                    }
                }
                let mut text = m
                    .part(part)
                    .and_then(|p| String::from_utf8(p.data.clone()).ok())
                    .unwrap_or_default();
                for _ in 0..=rng.below(3) {
                    mutate(rng, &mut text, &pool);
                }
                m.put_part(part, text.into_bytes());
                touched.push_str(part);
                touched.push(' ');
            }
            // Now and then a part is missing altogether.
            if rng.below(12) == 0 {
                let i = rng.below(m.parts().len());
                let gone = m.parts()[i].name.clone();
                m.remove_part(&gone);
            }
            let Ok(out) = m.write() else { continue };
            d.run(&format!("{name} #{k} {touched}"), ext, out);
        }
    }
}

/// Text formats: seeds saved from the corpus, mutated as text.
fn texts(d: &mut Driver, rng: &mut Rng, count: usize) {
    let mut seeds: Vec<(&str, Vec<u8>)> = Vec::new();
    let sheets = corpus(&["sheet"], "xlsx");
    let docs = corpus(&["doc"], "docx");
    if let Ok(b) = std::fs::read(&sheets[rng.below(sheets.len())]) {
        let mut e = SheetEngine::with_bundled_fonts();
        if e.open(&b, "seed.xlsx").is_ok() {
            for f in ["csv", "slk", "dif", "prn"] {
                if let Ok(s) = e.save(f, 0) {
                    seeds.push((f, s));
                }
            }
            if let Some(wb) = e.workbook() {
                let html = bo_html::write_workbook_html(
                    wb,
                    None,
                    &bo_sheet::numfmt::Locale::EN_US,
                    "seed",
                );
                seeds.push(("htm", html.into_bytes()));
            }
        }
    }
    if let Ok(b) = std::fs::read(&docs[rng.below(docs.len())]) {
        if let Ok(doc) = bo_docx::read_docx(&b) {
            seeds.push(("html", bo_html::write_html(&doc, "seed").into_bytes()));
            seeds.push(("mht", bo_html::write_mht(&doc, "seed")));
        }
    }
    for p in corpus(&["sheet"], "xml") {
        if let Ok(b) = std::fs::read(p) {
            seeds.push(("xml", b));
        }
    }
    for (ext, bytes) in &seeds {
        let text = String::from_utf8_lossy(bytes).into_owned();
        for k in 0..count {
            let mut t = text.clone();
            for _ in 0..=rng.below(4) {
                if rng.below(2) == 0 && t.contains('<') {
                    mutate(rng, &mut t, &[]);
                } else {
                    mutate_text(rng, &mut t);
                }
            }
            d.run(&format!("{ext} seed #{k}"), ext, t.into_bytes());
        }
    }
}

/// Line and number level damage of a text file.
fn mutate_text(rng: &mut Rng, t: &mut String) {
    let floor = |t: &str, mut i: usize| {
        i = i.min(t.len());
        while !t.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    let at = floor(t, rng.below(t.len() + 1));
    match rng.below(5) {
        0 => t.truncate(at),
        1 => {
            let end = floor(t, at + 1 + rng.below(200));
            t.replace_range(at..end.max(at), "");
        }
        2 => {
            let end = floor(t, at + 1 + rng.below(400)).max(at);
            let chunk = t[at..end].to_owned();
            t.insert_str(at, &chunk.repeat(1 + rng.below(20)));
        }
        3 => t.insert_str(
            at,
            rng.pick(&["\"", ";", "\0", "\r", "=", "<", "&#x0;", "\u{202e}"]),
        ),
        _ => {
            if let Some(p) = t[at..].find(|c: char| c.is_ascii_digit()) {
                let s = at + p;
                let e = t[s..]
                    .find(|c: char| !c.is_ascii_digit())
                    .map_or(t.len(), |q| s + q);
                t.replace_range(s..e, rng.pick(VALUES));
            }
        }
    }
}

/// Runs `round` once, or until `BO_FUZZ_SECONDS` have passed, on a small stack.
fn soak(seed: u64, round: impl Fn(&mut Driver, &mut Rng, bool) + Send + 'static) {
    let seed = std::env::var("BO_FUZZ_SEED")
        .ok()
        .and_then(|v| u64::from_str_radix(v.trim_start_matches("0x"), 16).ok())
        .unwrap_or(seed);
    let secs = std::env::var("BO_FUZZ_SECONDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    if let Some(dir) = out_dir() {
        let _ = std::fs::create_dir_all(dir);
    }
    let failures = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let mut d = Driver::new();
            let start = Instant::now();
            let mut n = 0u64;
            loop {
                let mut rng = Rng(seed ^ n.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
                round(&mut d, &mut rng, secs > 0);
                n += 1;
                if secs > 0 {
                    eprintln!(
                        "fuzz: round {n}, {} inputs, {} s, {} kinds of failure",
                        d.runs,
                        start.elapsed().as_secs(),
                        d.failures.len()
                    );
                }
                if start.elapsed().as_secs() >= secs {
                    break;
                }
            }
            println!(
                "fuzz: {} inputs, {} kinds of failure",
                d.runs,
                d.failures.len()
            );
            d.failures
        })
        .expect("spawn")
        .join()
        .expect("the driver itself panicked");
    assert!(
        failures.is_empty(),
        "{} kinds of failure:\n{}",
        failures.len(),
        failures.into_values().collect::<Vec<_>>().join("\n")
    );
}

// Every failure of one process would end up in one test: the panic hook is global. In
// CI one test runs all formats; soak runs pick one with `BO_FUZZ_KIND`.
#[test]
fn damaged_files_open_lay_out_save_and_reopen() {
    soak(0x0D0C_1001, |d, rng, long| {
        let kind = std::env::var("BO_FUZZ_KIND").unwrap_or_default();
        let on = |k: &str| kind.is_empty() || kind == k;
        let (count, step) = if long { (4, 1) } else { (1, 8) };
        if on("docx") {
            packages(
                d,
                rng,
                &["doc", "visual", "external/doc"],
                "docx",
                count,
                step,
            );
        }
        if on("xlsx") {
            packages(d, rng, &["sheet", "visual"], "xlsx", count, step);
        }
        if on("pptx") {
            packages(d, rng, &["slide", "visual"], "pptx", count, step);
        }
        if on("text") {
            texts(d, rng, if long { 20 } else { 1 });
        }
    });
}

/// Runs the file named by `BO_FUZZ_FILE` through the cycle, without catching the panic.
#[test]
fn replay_one_file() {
    let Some(path) = std::env::var_os("BO_FUZZ_FILE").map(PathBuf::from) else {
        return;
    };
    let ext = path
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().into_owned());
    let bytes = std::fs::read(&path).expect("BO_FUZZ_FILE");
    let t = Instant::now();
    let r = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || cycle(&bytes, &ext))
        .expect("spawn")
        .join()
        .expect("panicked");
    println!("{r:?} in {:?}", t.elapsed());
    r.expect("cycle");
}
