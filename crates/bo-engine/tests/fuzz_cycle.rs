//! Fuzzing of the whole life of a damaged file: open → lay out → save → open the saved
//! copy (BlueOffice-PROMPT §7). `fuzz_smoke.rs` only opens; a file that opens after a
//! repair can still break the layout, the writer or the next open.
//!
//! The mutations are structure aware: elements and attributes of the corpus files are
//! dropped, duplicated, moved between parts and given extreme or foreign values, so most
//! inputs stay well formed and reach the code behind the XML reader. Text formats (HTML,
//! MHTML, SYLK, DIF, formatted text, CSV, XML Spreadsheet 2003) are mutated as text, .xls,
//! .xlsb, .doc and .ppt files as records and numbers. What another program can leave on the
//! clipboard for cells (`takeClip`) is damaged the same way and pasted.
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

use base64::Engine as _;
use bo_engine::sheet::ViewRequest;
use bo_engine::{Engine, SheetEngine};
use bo_opc::{Limits, Package};
use stats_alloc::{StatsAlloc, INSTRUMENTED_SYSTEM};
use std::collections::BTreeMap;
use std::io::{Cursor, Read, Write};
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

/// The steps of the input that runs, with the time each began: a hang names them.
static STEPS: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

fn step(name: &str) {
    if let Ok(mut s) = STEPS.lock() {
        s.push((name.to_owned(), Instant::now()));
    }
}

fn step_times() -> String {
    use std::fmt::Write as _;
    let Ok(steps) = STEPS.lock() else {
        return String::new();
    };
    let ends = steps.iter().skip(1).map(|s| s.1);
    let mut out = String::new();
    for ((name, from), to) in steps.iter().zip(ends.chain([Instant::now()])) {
        let _ = write!(out, " {name} {:.1}", (to - *from).as_secs_f32());
    }
    out
}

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
    step("open");
    let Ok(info) = e.open(bytes, name) else {
        return Ok(());
    };
    step("draw");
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
    step("calculate");
    let _ = e.exec_json(r#"{"cmd":"calculate"}"#);
    step("save");
    let saved = e
        .save("xlsx", 0)
        .map_err(|err| format!("does not save: {err}"))?;
    let mut again = SheetEngine::with_bundled_fonts();
    step("reopen");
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

/// A sheet with damaged shared formulas: cells and rows move, parts are copied and it is all
/// taken back before the usual cycle.
fn cycle_shared(bytes: &[u8]) -> Result<(), String> {
    let mut e = SheetEngine::with_bundled_fonts();
    step("open");
    if e.open(bytes, "fuzz.xlsx").is_err() {
        return Ok(());
    }
    let row = r#"{"r0":2,"c0":0,"r1":3,"c1":16383}"#;
    let col = r#"{"r0":0,"c0":1,"r1":1048575,"c1":1}"#;
    let block = r#"{"r0":0,"c0":0,"r1":9,"c1":7}"#;
    for c in [
        format!(r#"{{"cmd":"copy","sheet":0,"range":{block}}}"#),
        r#"{"cmd":"clipData","name":"fuzz.xlsx"}"#.to_owned(),
        r#"{"cmd":"paste","sheet":0,"row":4,"col":3}"#.to_owned(),
        format!(r#"{{"cmd":"shiftCells","sheet":0,"range":{row},"down":true,"insert":true}}"#),
        format!(r#"{{"cmd":"shiftCells","sheet":0,"range":{col},"down":false,"insert":false}}"#),
        format!(r#"{{"cmd":"fillDir","sheet":0,"range":{block},"dir":"down"}}"#),
    ] {
        step(c.split('"').nth(3).unwrap_or(""));
        let _ = e.exec_json(&c);
    }
    step("type");
    let _ = e.set_input(0, 0, 0, "=B2+1");
    step("save");
    e.save("xlsx", 0)
        .map_err(|err| format!("does not save after edits: {err}"))?;
    step("undo");
    while matches!(e.undo(), Ok(true)) {}
    cycle_sheet(bytes, "fuzz.xlsx")
}

/// Takes damaged clipboard text and pastes it, plainly, turned around and at the last cell.
fn cycle_clip(text: &str, kind: &str) -> Result<(), String> {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("target.xlsx")
        .map_err(|err| err.to_string())?;
    let take = serde_json::json!({ "cmd": "takeClip", kind: text });
    if e.exec_json(&take.to_string()).is_err() {
        return Ok(());
    }
    for c in [
        r#"{"cmd":"paste","sheet":0,"row":1,"col":1}"#,
        r#"{"cmd":"paste","sheet":0,"row":40,"col":3,"transpose":true}"#,
        r#"{"cmd":"paste","sheet":0,"row":1048575,"col":16383}"#,
        r#"{"cmd":"paste","sheet":0,"row":5,"col":5,"mode":"values"}"#,
    ] {
        let _ = e.exec_json(c);
    }
    let _ = e.render_json(&ViewRequest {
        sheet: 0,
        scroll_x: 0.0,
        scroll_y: 0.0,
        width: 900.0,
        height: 600.0,
    });
    let sheets = e.workbook().map_or(0, |w| w.sheets.len());
    if sheets != 1 {
        return Err(format!("{sheets} sheets after a paste"));
    }
    let saved = e
        .save("xlsx", 0)
        .map_err(|err| format!("does not save after a paste: {err}"))?;
    let mut again = SheetEngine::with_bundled_fonts();
    again
        .open(&saved, "saved.xlsx")
        .map_err(|err| format!("saved copy does not open after a paste: {err}"))?;
    Ok(())
}

fn is_sheet(ext: &str) -> bool {
    matches!(
        ext,
        "xlsx"
            | "xlsm"
            | "xls"
            | "xlsb"
            | "ods"
            | "slk"
            | "dif"
            | "prn"
            | "csv"
            | "dbf"
            | "xml"
            | "htm"
    )
}

fn cycle(bytes: &[u8], ext: &str) -> Result<(), String> {
    let name = format!("fuzz.{ext}");
    if let Some(kind) = ext.strip_prefix("clip-") {
        return cycle_clip(&String::from_utf8_lossy(bytes), kind);
    }
    if ext == "shared" {
        return cycle_shared(bytes);
    }
    if ext == "rtf" {
        return cycle_rtf(bytes);
    }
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
    // On a machine whose files are gone afterwards: the input goes to the log.
    if std::env::var_os("BO_FUZZ_PRINT").is_some() && bytes.len() < 600_000 {
        use base64::Engine as _;
        let text = base64::engine::general_purpose::STANDARD.encode(bytes);
        eprintln!("INPUT {ext} {kind} | {text}");
    }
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
            format!("hang {} (seconds:{})", r.what, step_times())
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
        if let Ok(mut s) = STEPS.lock() {
            s.clear();
        }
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

type Entries = Vec<(String, Vec<u8>)>;

/// The entries of a ZIP file that is not an OPC package (or whose parts are binary).
fn unzip(bytes: &[u8]) -> Entries {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes)).expect("seed is a ZIP");
    (0..z.len())
        .filter_map(|i| {
            let mut f = z.by_index(i).ok()?;
            let mut data = Vec::new();
            f.read_to_end(&mut data).ok()?;
            Some((f.name().ok()?.into_owned(), data))
        })
        .collect()
}

fn rezip(entries: &Entries) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    for (name, data) in entries {
        w.start_file(name.as_str(), opts).expect("entry");
        w.write_all(data).expect("entry");
    }
    w.finish().expect("zip").into_inner()
}

/// The streams of a compound file ([MS-CFB]) by path.
fn streams(bytes: &[u8]) -> Entries {
    let mut c = cfb::CompoundFile::open(Cursor::new(bytes)).expect("seed is a compound file");
    let paths: Vec<PathBuf> = c
        .walk()
        .filter(cfb::Entry::is_stream)
        .map(|e| e.path().to_owned())
        .collect();
    paths
        .into_iter()
        .map(|p| {
            let mut data = Vec::new();
            let mut s = c.open_stream(&p).expect("stream");
            s.read_to_end(&mut data).expect("stream");
            (p.to_string_lossy().into_owned(), data)
        })
        .collect()
}

/// `base` with some of its streams replaced.
fn restream(base: &[u8], changed: &Entries) -> Vec<u8> {
    let mut c = cfb::CompoundFile::open(Cursor::new(base.to_vec())).expect("compound file");
    for (p, data) in changed {
        let mut s = c.create_stream(p).expect("stream");
        s.write_all(data).expect("stream");
    }
    c.flush().expect("stream");
    c.into_inner().into_inner()
}

/// Bounds of the records of a BIFF8 stream ([MS-XLS] §2.1.4): type and size, 2 bytes each.
fn biff_records(b: &[u8]) -> Vec<(usize, usize)> {
    let (mut v, mut i) = (Vec::new(), 0);
    while let Some(h) = b.get(i..i + 4) {
        let end = i + 4 + usize::from(u16::from_le_bytes([h[2], h[3]]));
        if end > b.len() {
            break;
        }
        v.push((i, end));
        i = end;
    }
    v
}

/// Damage to binary data: numbers of 1, 2 or 4 bytes, and records left out, repeated or moved.
fn mutate_binary(rng: &mut Rng, b: &mut Vec<u8>, records: bool) {
    const NUMBERS: &[u32] = &[
        0,
        1,
        2,
        0x7F,
        0x80,
        0xFF,
        0x100,
        0x7FFF,
        0x8000,
        0xFFFF,
        0x1_0000,
        0x00FF_FFFF,
        0x0010_0000,
        0x7FFF_FFFF,
        0x8000_0000,
        0xFFFF_FFFE,
        u32::MAX,
    ];
    if b.len() < 8 {
        return;
    }
    let all = if records { biff_records(b) } else { Vec::new() };
    let (s, e) = if all.is_empty() {
        let at = rng.below(b.len());
        (at, (at + 1 + rng.below(120)).min(b.len()))
    } else {
        all[rng.below(all.len())]
    };
    match rng.below(12) {
        0 => {
            b.drain(s..e);
        }
        1 => {
            let part = b[s..e].repeat(1 + rng.below(40));
            b.splice(e..e, part);
        }
        2 if !all.is_empty() => {
            let part: Vec<u8> = b[s..e].to_vec();
            let to = all[rng.below(all.len())].0;
            b.splice(to..to, part);
        }
        3 if rng.below(6) == 0 => b.truncate(s),
        _ => {
            let at = (s + rng.below(e - s)).min(b.len() - 4);
            let n = NUMBERS[rng.below(NUMBERS.len())].to_le_bytes();
            let size = [1, 2, 2, 4][rng.below(4)];
            b[at..at + size].copy_from_slice(&n[..size]);
        }
    }
}

fn read_all(dir: &Path, ext: &str) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == ext))
        .collect();
    v.sort();
    v.into_iter()
        .filter_map(|p| {
            let name = p.file_name()?.to_string_lossy().into_owned();
            Some((name, std::fs::read(p).ok()?))
        })
        .collect()
}

/// `count` mutations of every binary file of the corpus and of the tests with extension `ext`.
fn binaries(d: &mut Driver, rng: &mut Rng, ext: &str, count: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = read_all(&root.join("tests/fixtures"), ext);
    for dir in ["doc", "sheet", "slide", "macro"] {
        files.extend(read_all(&root.join("../../tests/corpus").join(dir), ext));
    }
    assert!(!files.is_empty(), "no .{ext}");
    for (name, bytes) in files {
        let zipped = ext == "xlsb";
        let parts = if zipped {
            unzip(&bytes)
        } else {
            streams(&bytes)
        };
        for k in 0..count {
            let mut m = parts.clone();
            let mut touched: Vec<usize> = Vec::new();
            for _ in 0..=rng.below(3) {
                // Bigger streams more often: the small ones are properties.
                let i = (0..4)
                    .map(|_| rng.below(m.len()))
                    .max_by_key(|i| m[*i].1.len())
                    .unwrap_or(0);
                let xml = zipped && !m[i].0.ends_with(".bin");
                for _ in 0..=rng.below(4) {
                    match String::from_utf8(m[i].1.clone()).ok().filter(|_| xml) {
                        Some(mut t) => {
                            mutate(rng, &mut t, &[]);
                            m[i].1 = t.into_bytes();
                        }
                        None => mutate_binary(rng, &mut m[i].1, ext == "xls"),
                    }
                }
                touched.push(i);
            }
            touched.sort_unstable();
            touched.dedup();
            let what: Vec<&str> = touched.iter().map(|i| m[*i].0.as_str()).collect();
            let what = format!("{name} #{k} {}", what.join(" "));
            let out = if zipped {
                rezip(&m)
            } else {
                let changed = touched.iter().map(|i| m[*i].clone()).collect();
                restream(&bytes, &changed)
            };
            d.run(&what, ext, out);
        }
    }
}

/// Workbooks of the corpus whose formulas are made shared, array and data table formulas
/// (ECMA-376 Part 1, §18.3.1.40 `f`: `t`, `ref`, `si`) of right and wrong ranges and groups.
fn shared_formulas(d: &mut Driver, rng: &mut Rng, files: usize, count: usize) {
    use std::fmt::Write as _;
    const REFS: &[&str] = &[
        "A1",
        "B2:D9",
        "A1:XFD1048576",
        // A full column fills a million cells, which takes this build longer than an input may.
        "C1:C40000",
        "A5:XFD5",
        "D9:B2",
        "XFD1048576",
        "ZZZZ1:A0",
        "$A$1:$B$2",
        "",
        "A1:B2 C3",
        "S!A1:B2",
    ];
    const GROUPS: &[&str] = &["0", "0", "1", "2", "3", "4294967295", "-1", "x", ""];
    const TEXTS: &[&str] = &[
        "",
        "",
        "A1+B2",
        "XFD1048576",
        "SUM(A1:C3)",
        "$A1*B$1",
        "#REF!",
        "SUM(1:1048576)",
        "INDIRECT(ADDRESS(ROW()+1,COLUMN()))",
        "SEQUENCE(9,9)",
        "((",
    ];
    let all = corpus(&["sheet"], "xlsx");
    for _ in 0..files {
        let path = &all[rng.below(all.len())];
        let bytes = std::fs::read(path).expect("corpus file");
        let pkg = Package::read(&bytes, &Limits::default()).expect("corpus file opens");
        let sheets: Vec<String> = (pkg.parts().iter())
            .map(|p| p.name.clone())
            .filter(|n| n.contains("/worksheets/") && n.ends_with(".xml"))
            .collect();
        for k in 0..count {
            let mut m = pkg.clone();
            for part in &sheets {
                let Some(text) = m
                    .part(part)
                    .and_then(|p| String::from_utf8(p.data.clone()).ok())
                else {
                    continue;
                };
                let mut out = String::with_capacity(text.len() * 2);
                let mut rest = text.as_str();
                // Before the value of a cell, instead of its formula if it has one.
                while let Some(v) = rest.find("<v>") {
                    let (head, tail) = rest.split_at(v);
                    let formula = head.rfind("<f").filter(|f| head[*f..].contains("</f>"));
                    if rng.below(4) == 0 {
                        out.push_str(head);
                    } else {
                        out.push_str(&head[..formula.unwrap_or(v)]);
                        let t = rng.pick(&["shared", "shared", "shared", "array", "dataTable"]);
                        let _ = write!(out, "<f t=\"{t}\"");
                        if rng.below(2) == 0 {
                            let r = rng.pick(REFS);
                            let _ = write!(out, " ref=\"{r}\"");
                        }
                        if t == "shared" || rng.below(4) == 0 {
                            let g = rng.pick(GROUPS);
                            let _ = write!(out, " si=\"{g}\"");
                        }
                        if t == "dataTable" {
                            let (a, b) = (rng.pick(REFS), rng.pick(REFS));
                            let _ = write!(out, " dt2D=\"1\" dtr=\"1\" r1=\"{a}\" r2=\"{b}\"");
                        }
                        let f = rng.pick(TEXTS);
                        let _ = write!(out, ">{f}</f>");
                    }
                    out.push_str("<v>");
                    rest = &tail[3..];
                }
                out.push_str(rest);
                if rng.below(3) == 0 {
                    mutate(rng, &mut out, &[]);
                }
                m.put_part(part, out.into_bytes());
            }
            let Ok(out) = m.write() else { continue };
            d.run(&format!("{} shared #{k}", path.display()), "shared", out);
        }
    }
}

/// Cells another program or window left on the clipboard: as this program writes them, as a
/// page and as XML, all damaged.
fn clipboards(d: &mut Driver, rng: &mut Rng, files: usize, count: usize) {
    let base64 = base64::engine::general_purpose::STANDARD;
    let all = corpus(&["sheet"], "xlsx");
    for _ in 0..files {
        let path = &all[rng.below(all.len())];
        let name = path.display();
        let bytes = std::fs::read(path).expect("corpus file");
        let mut e = SheetEngine::with_bundled_fonts();
        if e.open(&bytes, "seed.xlsx").is_err() {
            continue;
        }
        let copy = r#"{"cmd":"copy","sheet":0,"range":{"r0":0,"c0":0,"r1":60,"c1":20}}"#;
        let copied = e
            .exec_json(copy)
            .and_then(|_| e.exec_json(r#"{"cmd":"clipData","name":"D:\\a b\\seed.xlsx"}"#));
        let Some(clip) = copied
            .ok()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        else {
            continue;
        };
        if let Some(data) = clip["data"]
            .as_str()
            .and_then(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        {
            let book = data["book"].as_str().and_then(|b| base64.decode(b).ok());
            let parts = book.map(|b| unzip(&b)).unwrap_or_default();
            for k in 0..count {
                let mut m = data.clone();
                if !parts.is_empty() && rng.below(3) > 0 {
                    let mut parts = parts.clone();
                    for _ in 0..=rng.below(3) {
                        let i = rng.below(parts.len());
                        let Ok(mut t) = String::from_utf8(parts[i].1.clone()) else {
                            continue;
                        };
                        mutate(rng, &mut t, &[]);
                        parts[i].1 = t.into_bytes();
                    }
                    m["book"] = base64.encode(rezip(&parts)).into();
                }
                // The workbook aside: its text would take all the damage.
                let book = m["book"].take();
                let mut text = m.to_string();
                for _ in 0..rng.below(4) {
                    if rng.below(2) == 0 {
                        mutate_numbers(rng, &mut text);
                    } else {
                        mutate(rng, &mut text, &[]);
                    }
                }
                let text = text.replacen("\"book\":null", &format!("\"book\":{book}"), 1);
                d.run(&format!("{name} data #{k}"), "clip-data", text.into_bytes());
            }
        }
        let mut pages: Vec<(&str, String)> = Vec::new();
        if let Some(html) = clip["html"].as_str() {
            pages.push(("clip-html", html.to_owned()));
        }
        let xml = corpus(&["sheet"], "xml");
        if let Ok(x) = std::fs::read_to_string(&xml[rng.below(xml.len())]) {
            pages.push(("clip-xml", x));
        }
        for (ext, page) in &pages {
            for k in 0..count {
                let mut t = page.clone();
                for _ in 0..=rng.below(4) {
                    if rng.below(3) == 0 {
                        mutate_text(rng, &mut t);
                    } else {
                        mutate(rng, &mut t, &[]);
                    }
                }
                d.run(&format!("{name} {ext} #{k}"), ext, t.into_bytes());
            }
        }
    }
}

/// A number of a JSON text gets another value: the text stays one.
fn mutate_numbers(rng: &mut Rng, t: &mut String) {
    let from = rng.below(t.len());
    let digit = |b: &u8| b.is_ascii_digit();
    let Some(s) = t.as_bytes()[from..].iter().position(digit) else {
        return;
    };
    let s = from + s;
    let e = t.as_bytes()[s..]
        .iter()
        .position(|b| !digit(b))
        .map_or(t.len(), |n| s + n);
    let n = rng.pick(&[
        "0",
        "1",
        "2",
        "16383",
        "16384",
        "1048575",
        "1048576",
        "4294967295",
        "9e99",
    ]);
    t.replace_range(s..e, n);
}

/// OpenDocument files: documents of the corpus saved in that format (`only` of one kind),
/// their XML mutated.
fn open_documents(d: &mut Driver, rng: &mut Rng, files: usize, count: usize, only: Option<&str>) {
    let mut seeds: Vec<(&str, String, Vec<u8>)> = Vec::new();
    for (dir, ext, to) in [
        ("doc", "docx", "odt"),
        ("sheet", "xlsx", "ods"),
        ("slide", "pptx", "odp"),
    ] {
        if only.is_some_and(|o| o != to) {
            continue;
        }
        let all = corpus(&[dir], ext);
        for _ in 0..files {
            let path = &all[rng.below(all.len())];
            let Ok(b) = std::fs::read(path) else { continue };
            let out = match to {
                "odt" => bo_docx::read_docx(&b)
                    .ok()
                    .and_then(|x| bo_odf::write_odt(&x).ok()),
                "odp" => {
                    let mut e = Engine::with_bundled_fonts();
                    let opened = e.open(&b, "seed.pptx").is_ok();
                    opened.then(|| e.export_odp().ok()).flatten()
                }
                _ => {
                    let mut e = SheetEngine::with_bundled_fonts();
                    let opened = e.open(&b, "seed.xlsx").is_ok();
                    opened.then(|| e.save("ods", 0).ok()).flatten()
                }
            };
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into());
            seeds.extend(out.map(|o| (to, name, o)));
        }
    }
    for (name, b) in read_all(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/slide"),
        "odp",
    ) {
        seeds.push(("odp", name, b));
    }
    let mut pool: Vec<String> = Vec::new();
    for (ext, name, bytes) in &seeds {
        let parts = unzip(bytes);
        let xml: Vec<usize> = (0..parts.len())
            .filter(|i| parts[*i].0.ends_with(".xml") && !parts[*i].0.starts_with("META-INF"))
            .collect();
        for k in 0..count {
            let mut m = parts.clone();
            for _ in 0..=rng.below(3) {
                let i = (0..3)
                    .map(|_| xml[rng.below(xml.len())])
                    .max_by_key(|i| m[*i].1.len())
                    .unwrap_or(0);
                let Ok(mut t) = String::from_utf8(m[i].1.clone()) else {
                    continue;
                };
                if rng.below(3) == 0 {
                    sample_elements(rng, &t, &mut pool);
                    if pool.len() > 400 {
                        pool.drain(..200);
                    }
                }
                for _ in 0..=rng.below(4) {
                    mutate(rng, &mut t, &pool);
                }
                m[i].1 = t.into_bytes();
            }
            d.run(&format!("{name} as {ext} #{k}"), ext, rezip(&m));
        }
    }
}

/// The answer of a command on `e`, or what it says instead.
fn doc_command(e: &mut Engine, v: &serde_json::Value) -> Result<serde_json::Value, String> {
    let answer = e.command_json(&v.to_string()).map_err(|x| x.to_string())?;
    serde_json::from_str(&answer).map_err(|x| x.to_string())
}

/// Rich Text Format of another program is pasted twice, laid out and saved.
fn cycle_rtf(bytes: &[u8]) -> Result<(), String> {
    use serde_json::json;
    let mut e = Engine::with_bundled_fonts();
    e.new_document("target.docx").map_err(|x| x.to_string())?;
    let rtf = base64::engine::general_purpose::STANDARD.encode(bytes);
    step("read");
    let forms = doc_command(&mut e, &json!({ "cmd": "clipForms", "rtf": rtf }))?;
    let _ = doc_command(
        &mut e,
        &json!({ "cmd": "clipForms", "rtf": rtf, "html": "<img src=\"file:///a.png\">" }),
    );
    let internal = forms["clip"]["internal"].as_str().unwrap_or_default();
    if internal.is_empty() {
        return Ok(());
    }
    step("paste");
    for _ in 0..2 {
        doc_command(&mut e, &json!({ "cmd": "paste", "internal": internal }))?;
    }
    let _ = e.page_json(0);
    step("save");
    let saved = e
        .save_docx()
        .map_err(|x| format!("does not save after a paste: {x}"))?;
    step("reopen");
    Engine::with_bundled_fonts()
        .open(&saved, "saved.docx")
        .map(|_| ())
        .map_err(|x| format!("saved paste does not open: {x}"))
}

/// Rich Text Format: whole documents of the corpus as they are copied, damaged.
fn rich_texts(d: &mut Driver, rng: &mut Rng, files: usize, count: usize) {
    use serde_json::json;
    /// Words with numbers and groups that ask for much, or for what is not there.
    const WORDS: &[&str] = &[
        "{",
        "}",
        "\\",
        "{{{{{{{{",
        "\\bin999999999 ",
        "\\bin-1 ",
        "\\u-32768 ",
        "\\uc99999 ",
        "\\'8",
        "\\trowd\\cellx1\\cellx-5\\cellx2147483647 ",
        "\\intbl\\itap9\\nestcell ",
        "\\cell\\row ",
        "\\par\\pard ",
        "\\fs-1\\fs99999999999 ",
        "\\li2147483647\\ri2147483647 ",
        "\\ls9\\ilvl9 ",
        "\\cf99999\\f99999 ",
        "\\ansicpg0 ",
        "{\\pict\\pngblip\\picw2147483647\\pich2147483647 89504e47}",
        "{\\field{\\*\\fldinst HYPERLINK \"",
        "{\\fonttbl{\\f0 ",
        "{\\*\\listtable{\\list\\listid1}}",
    ];
    const NUMBERS: &[&str] = &[
        "0",
        "-1",
        "1",
        "32767",
        "-32768",
        "2147483647",
        "99999999999",
    ];
    let base64 = base64::engine::general_purpose::STANDARD;
    let all = corpus(&["doc", "visual"], "docx");
    for _ in 0..files {
        let path = &all[rng.below(all.len())];
        let bytes = std::fs::read(path).expect("corpus file");
        let mut e = Engine::with_bundled_fonts();
        if e.open(&bytes, "seed.docx").is_err() {
            continue;
        }
        let _ = doc_command(&mut e, &json!({ "cmd": "selectAll" }));
        let copied = doc_command(&mut e, &json!({ "cmd": "copy" }));
        let forms = copied.and_then(|c| {
            let internal = c["clip"]["internal"].as_str().unwrap_or_default();
            doc_command(&mut e, &json!({ "cmd": "clipForms", "internal": internal }))
        });
        let rtf = (forms.ok())
            .and_then(|f| base64.decode(f["clip"]["rtf"].as_str()?).ok())
            .and_then(|b| String::from_utf8(b).ok());
        let Some(rtf) = rtf else { continue };
        for k in 0..count {
            let mut t = rtf.clone();
            for _ in 0..=rng.below(5) {
                let at = rng.below(t.len() + 1);
                if !t.is_char_boundary(at) {
                    continue;
                }
                match rng.below(4) {
                    0 => t.insert_str(at, &rng.pick(WORDS).repeat(1 + rng.below(3))),
                    // The number of a control word.
                    1 => {
                        let from = t[at..].find(|c: char| c.is_ascii_digit());
                        if let Some(a) = from.map(|i| at + i) {
                            let len = t[a..].find(|c: char| !c.is_ascii_digit());
                            let end = len.map_or(t.len(), |i| a + i);
                            t.replace_range(a..end, rng.pick(NUMBERS));
                        }
                    }
                    // Very deep groups.
                    2 if rng.below(20) == 0 => t.insert_str(at, &"{\\b ".repeat(20_000)),
                    _ => mutate_text(rng, &mut t),
                }
            }
            d.run(
                &format!("{} rtf #{k}", path.display()),
                "rtf",
                t.into_bytes(),
            );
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
        if on("odf") {
            let (files, count) = if long { (12, 6) } else { (2, 2) };
            open_documents(d, rng, files, count, None);
        }
        if kind == "odp" {
            open_documents(d, rng, 12, 6, Some("odp"));
        }
        if on("clip") {
            let (files, count) = if long { (6, 6) } else { (2, 2) };
            clipboards(d, rng, files, count);
        }
        if on("shared") {
            let (files, count) = if long { (10, 4) } else { (2, 2) };
            shared_formulas(d, rng, files, count);
        }
        for ext in ["xls", "xlsb", "doc", "ppt"] {
            if on(ext) || on("binary") {
                binaries(d, rng, ext, if long { 40 } else { 2 });
            }
        }
        if on("rtf") {
            let (files, count) = if long { (10, 10) } else { (3, 3) };
            rich_texts(d, rng, files, count);
        }
        if on("text") {
            texts(d, rng, if long { 20 } else { 1 });
        }
    });
}

/// `seconds` of each of `kinds`, in processes of their own: a hang or a runaway allocation
/// ends one of them, and the next goes on from another seed.
fn soak_each(kinds: &[&str], seconds: u64) {
    let mut bad = 0;
    for kind in kinds {
        let start = Instant::now();
        // Other files on every run; a line with a failure names the seed.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let mut seed = now.map_or(0x51ED_2701, |t| t.as_secs()) | 1;
        while start.elapsed().as_secs() + 20 < seconds {
            let left = seconds - start.elapsed().as_secs();
            let out = std::process::Command::new(std::env::current_exe().expect("this program"))
                .args([
                    "--exact",
                    "damaged_files_open_lay_out_save_and_reopen",
                    "--nocapture",
                ])
                .env("BO_FUZZ_KIND", kind)
                .env("BO_FUZZ_SEED", format!("{seed:x}"))
                .env("BO_FUZZ_SECONDS", left.to_string())
                .env("BO_FUZZ_PRINT", "1")
                .output()
                .expect("runs");
            let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
            let rounds: Vec<&str> = text.lines().filter(|l| l.contains("fuzz: ")).collect();
            for l in text
                .lines()
                .filter(|l| l.contains("FUZZ ") || l.contains("INPUT ") || l.contains("overflowed"))
            {
                println!("{kind} {seed:x}: {l}");
            }
            println!(
                "SOAK {kind} {seed:x}: {}",
                rounds.last().unwrap_or(&"no round")
            );
            bad += usize::from(!out.status.success());
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        }
    }
    assert_eq!(bad, 0, "runs with failures");
}

#[test]
#[ignore = "takes half an hour"]
fn soak_documents() {
    soak_each(&["odf", "doc", "docx", "rtf", "text"], 480);
}

#[test]
#[ignore = "takes half an hour"]
fn soak_sheets_and_slides() {
    soak_each(&["xls", "xlsb", "ppt", "xlsx", "pptx"], 420);
}

#[test]
#[ignore = "takes half an hour"]
fn soak_clipboards_and_shared_formulas() {
    soak_each(&["clip", "shared", "odp", "ppt"], 480);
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
