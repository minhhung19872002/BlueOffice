//! Full-text index over folders of PDF files (round 28): which words stand on which pages, in
//! a file of our own form, so that Advanced Search opens only the pages that can match.
//!
//! The file (`.bpix`) is text: a first line of JSON (title, description, folders, options and
//! the files read, with their size and time of change), then a line per word:
//! `word<TAB>file:page,page;file:page`, page 0 standing for bookmarks and comments. A file that
//! changed since is searched in full, so an old index never hides a hit; files that are gone
//! are left out. Round 29: values of the custom properties, XMP fields and structure tags the
//! index was told to keep stand before the words, a line each: `=file:page<TAB>name<TAB>text`.
use crate::filejobs28::{open_plain, write_whole};
use crate::pdf_facts29::{Fact29, Kind29, Wanted29};
use bo_pdfread::{PdfDocument, RenderOptions, TextLayer};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// First bytes of the file; the number is the form's.
const MARK: &str = "{\"bpix\":1,";
/// Deepest folder followed, and most files read.
const DEEP: usize = 24;
const MOST: usize = 100_000;

/// A file of the index.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Entry28 {
    pub path: PathBuf,
    pub size: u64,
    /// Seconds since 1970 of the last change.
    pub time: u64,
    /// Why it could not be read.
    pub error: String,
}

impl Entry28 {
    /// The file as it is now.
    fn of(path: &Path) -> Option<Self> {
        let m = std::fs::metadata(path).ok()?;
        let time = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        Some(Self {
            path: path.to_path_buf(),
            size: m.len(),
            time,
            error: String::new(),
        })
    }

    fn same(&self, o: &Self) -> bool {
        self.size == o.size && self.time == o.time
    }
}

/// An index: its definition and, once built, its words.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Index28 {
    pub title: String,
    pub note: String,
    pub folders: Vec<PathBuf>,
    /// Subfolders left out.
    pub without: Vec<PathBuf>,
    /// Numbers are left out.
    pub no_numbers: bool,
    /// Words left out.
    pub stop: Vec<String>,
    /// Round 29: other values to keep, and those found.
    pub wanted: Wanted29,
    pub facts: Vec<Fact29>,
    /// Nothing is said about files changed since.
    pub quiet: bool,
    /// The options the words were read with.
    made: String,
    pub files: Vec<Entry28>,
    words: BTreeMap<String, Vec<(u32, u32)>>,
}

/// Where to look for a query: a file, and its pages (`None`: all of them).
pub(crate) type Place = (PathBuf, Option<Vec<usize>>);

/// The words of `s`, as the search compares letters.
pub(crate) fn words(s: &str) -> Vec<String> {
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().map(low).collect())
        .collect()
}

fn outline_words(items: &[bo_pdfread::OutlineItem], out: &mut BTreeSet<String>) {
    for i in items {
        out.extend(words(&i.title));
        outline_words(&i.children, out);
    }
}

/// The words of a document by page; page 0 holds those of bookmarks and comments.
fn read_words(doc: &mut PdfDocument) -> Vec<BTreeSet<String>> {
    let mut pages = vec![BTreeSet::new(); doc.page_count() + 1];
    outline_words(&doc.outline(), &mut pages[0]);
    for a in doc.annotations() {
        pages[0].extend(words(&a.contents));
    }
    for (k, set) in pages.iter_mut().enumerate().skip(1) {
        if let Ok(p) = doc.render(k - 1, RenderOptions::default()) {
            set.extend(words(&TextLayer::new(p.chars).text()));
        }
    }
    pages
}

impl Index28 {
    /// The PDF files the definition covers, in order.
    pub(crate) fn covered(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, without: &[PathBuf], depth: usize, out: &mut BTreeSet<PathBuf>) {
            if depth > DEEP || out.len() >= MOST || without.iter().any(|w| w == dir) {
                return;
            }
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let Ok(kind) = e.file_type() else { continue };
                let p = e.path();
                // Links to folders are not followed: they can lead round in a circle.
                if kind.is_dir() {
                    walk(&p, without, depth + 1, out);
                } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")) {
                    out.insert(p);
                }
            }
        }
        let mut out = BTreeSet::new();
        for f in &self.folders {
            walk(f, &self.without, 0, &mut out);
        }
        out.into_iter().collect()
    }

    /// Bring the index up to date: files unchanged since the last time keep their words unless
    /// `fresh`. `step` is told how many of how many are done; `false` from it stops the work.
    pub(crate) fn build(
        &mut self,
        fresh: bool,
        mut step: impl FnMut(usize, usize) -> bool,
    ) -> bool {
        let list = self.covered();
        let mut old: BTreeMap<PathBuf, (u32, Entry28)> = BTreeMap::new();
        // Other options: what was left out before has to be read now.
        let options = self.options29();
        if !fresh && (self.made == options || self.made.is_empty()) {
            for (k, e) in (0u32..).zip(&self.files) {
                old.insert(e.path.clone(), (k, e.clone()));
            }
        }
        // Words of the files kept: old place, new place.
        let mut kept: BTreeMap<u32, u32> = BTreeMap::new();
        let mut files = Vec::new();
        let mut facts = Vec::new();
        let mut new: BTreeMap<String, Vec<(u32, u32)>> = BTreeMap::new();
        let total = list.len();
        for (done, path) in list.into_iter().enumerate() {
            if !step(done, total) {
                return false;
            }
            let Some(mut now) = Entry28::of(&path) else {
                continue;
            };
            let at = files.len() as u32;
            match old.get(&path) {
                Some((k, e)) if e.same(&now) && e.error.is_empty() => {
                    kept.insert(*k, at);
                }
                _ => match open_unsigned(&path) {
                    Ok(mut doc) => {
                        facts.extend(self.wanted.read(&mut doc, at));
                        for (page, set) in (0u32..).zip(read_words(&mut doc)) {
                            for w in set.into_iter().filter(|w| !self.leaves_out(w)) {
                                new.entry(w).or_default().push((at, page));
                            }
                        }
                    }
                    Err(e) => now.error = e,
                },
            }
            files.push(now);
        }
        for (w, places) in std::mem::take(&mut self.words) {
            if self.leaves_out(&w) {
                continue;
            }
            let here = places
                .into_iter()
                .filter_map(|(f, p)| kept.get(&f).map(|f| (*f, p)));
            let here: Vec<_> = here.collect();
            if !here.is_empty() {
                new.entry(w).or_default().extend(here);
            }
        }
        for v in new.values_mut() {
            v.sort_unstable();
        }
        let old = std::mem::take(&mut self.facts).into_iter();
        facts.extend(old.filter_map(|f| {
            let file = *kept.get(&f.file)?;
            Some(Fact29 { file, ..f })
        }));
        facts.sort_by_key(|f| (f.file, f.page));
        self.facts = facts;
        self.made = options;
        self.files = files;
        self.words = new;
        step(total, total);
        true
    }

    /// Forget every word and file; the definition stays.
    pub(crate) fn purge(&mut self) {
        self.files.clear();
        self.words.clear();
        self.facts.clear();
        self.made.clear();
    }

    /// The options that decide what is read.
    fn options29(&self) -> String {
        let mut stop = self.stop.clone();
        stop.sort_unstable();
        format!(
            "{}|{}|{}",
            u8::from(self.no_numbers),
            stop.join(" "),
            self.wanted.mark()
        )
    }

    /// How many of the files changed since they were read, or are gone.
    pub(crate) fn changed29(&self) -> usize {
        let now = |e: &&Entry28| Entry28::of(&e.path).is_none_or(|n| !e.same(&n));
        self.files.iter().filter(now).count()
    }

    /// The answers when `query` asks for a kept value: file, and its values with their pages.
    pub(crate) fn ask_facts29(&self, query: &str) -> Option<Vec<(PathBuf, Vec<Fact29>)>> {
        let q = self.wanted.query(query)?;
        let mut out: Vec<(PathBuf, Vec<Fact29>)> = Vec::new();
        let mut last = None;
        for f in self.facts.iter().filter(|f| q.hits(f)) {
            let Some(e) = self.files.get(f.file as usize) else {
                continue;
            };
            if last != Some(f.file) {
                last = Some(f.file);
                out.push((e.path.clone(), Vec::new()));
            }
            if let Some(o) = out.last_mut() {
                o.1.push(f.clone());
            }
        }
        out.retain(|o| o.0.is_file());
        Some(out)
    }

    pub(crate) fn word_count(&self) -> usize {
        self.words.len()
    }

    fn leaves_out(&self, w: &str) -> bool {
        (self.no_numbers && w.chars().all(char::is_numeric)) || self.stop.iter().any(|s| s == w)
    }

    /// Where `query` can stand. A word of it can be part of a longer one, as in the search.
    pub(crate) fn places(&self, query: &str) -> Vec<Place> {
        // Parts of words left out cannot be told from missing ones: such a word narrows nothing.
        let hidden = |q: &str| {
            (self.no_numbers && q.chars().all(char::is_numeric))
                || self.stop.iter().any(|s| s.contains(q))
        };
        let mut found: Option<BTreeSet<(u32, u32)>> = None;
        for q in words(query).iter().filter(|q| !hidden(q)) {
            let on: BTreeSet<(u32, u32)> = self
                .words
                .iter()
                .filter(|(w, _)| w.contains(q.as_str()))
                .flat_map(|(_, v)| v.iter().copied())
                .collect();
            found = Some(match found {
                Some(f) => f.intersection(&on).copied().collect(),
                None => on,
            });
        }
        let mut out = Vec::new();
        for (k, e) in (0u32..).zip(&self.files) {
            let Some(now) = Entry28::of(&e.path) else {
                continue;
            };
            let Some(found) = &found else {
                out.push((e.path.clone(), None));
                continue;
            };
            if !e.same(&now) || !e.error.is_empty() {
                out.push((e.path.clone(), None));
                continue;
            }
            let pages: Vec<u32> = found.range((k, 0)..=(k, u32::MAX)).map(|p| p.1).collect();
            if pages.first() == Some(&0) {
                out.push((e.path.clone(), None));
            } else if !pages.is_empty() {
                let pages = pages.into_iter().map(|p| p as usize - 1).collect();
                out.push((e.path.clone(), Some(pages)));
            }
        }
        out
    }

    pub(crate) fn to_text(&self) -> String {
        let paths = |v: &[PathBuf]| -> Vec<String> {
            v.iter().map(|p| p.to_string_lossy().into_owned()).collect()
        };
        let files: Vec<Value> = self
            .files
            .iter()
            .map(|e| json!([e.path.to_string_lossy(), e.size, e.time, e.error]))
            .collect();
        let props = self.wanted.props.iter();
        let props: Vec<Value> = props.map(|(n, k)| json!([n, k.place()])).collect();
        let head = json!({
            "title": self.title, "note": self.note,
            "folders": paths(&self.folders), "without": paths(&self.without),
            "noNumbers": self.no_numbers, "stop": self.stop, "files": files,
            "props": props, "xmp": self.wanted.xmp, "tags": self.wanted.tags,
            "quiet": self.quiet, "made": self.made,
        })
        .to_string();
        let mut s = format!("{MARK}{}\n", &head[1..]);
        for f in &self.facts {
            // Tabs and line ends are not in the text; the name is the user's.
            let name = f.name.replace(['\t', '\n', '\r'], " ");
            s.push_str(&format!("={}:{}\t{name}\t{}\n", f.file, f.page, f.text));
        }
        for (w, places) in &self.words {
            s.push_str(w);
            let mut last = None;
            for (f, p) in places {
                if last == Some(*f) {
                    s.push(',');
                } else {
                    s.push(if last.is_none() { '\t' } else { ';' });
                    s.push_str(&format!("{f}:"));
                    last = Some(*f);
                }
                s.push_str(&p.to_string());
            }
            s.push('\n');
        }
        s
    }

    /// Read an index; anything that is not one of ours is refused.
    pub(crate) fn from_text(s: &str) -> Option<Self> {
        let mut lines = s.lines();
        let head = lines.next().filter(|h| h.starts_with(MARK))?;
        let v: Value = serde_json::from_str(head).ok()?;
        let text = |k: &str| v[k].as_str().unwrap_or_default().to_owned();
        let list = |k: &str| -> Vec<String> {
            let items = v[k].as_array().into_iter().flatten();
            items
                .filter_map(|p| p.as_str())
                .map(str::to_owned)
                .collect()
        };
        let files: Vec<Entry28> = v["files"]
            .as_array()?
            .iter()
            .map(|e| {
                Some(Entry28 {
                    path: e[0].as_str()?.into(),
                    size: e[1].as_u64()?,
                    time: e[2].as_u64()?,
                    error: e[3].as_str().unwrap_or_default().to_owned(),
                })
            })
            .collect::<Option<_>>()?;
        let mut words = BTreeMap::new();
        let mut facts = Vec::new();
        for l in lines {
            let (w, rest) = l.split_once('\t')?;
            if let Some(at) = w.strip_prefix('=') {
                let (file, page) = at.split_once(':')?;
                let (name, text) = rest.split_once('\t')?;
                facts.push(Fact29 {
                    file: file.parse().ok().filter(|f| (*f as usize) < files.len())?,
                    page: page.parse().ok()?,
                    name: name.to_owned(),
                    text: text.to_owned(),
                });
                continue;
            }
            let mut places = Vec::new();
            for part in rest.split(';') {
                let (f, pages) = part.split_once(':')?;
                let f: u32 = f.parse().ok().filter(|f| (*f as usize) < files.len())?;
                for p in pages.split(',') {
                    places.push((f, p.parse().ok()?));
                }
            }
            words.insert(w.to_owned(), places);
        }
        Some(Self {
            title: text("title"),
            note: text("note"),
            folders: list("folders").into_iter().map(Into::into).collect(),
            without: list("without").into_iter().map(Into::into).collect(),
            no_numbers: v["noNumbers"].as_bool().unwrap_or(false),
            stop: list("stop"),
            wanted: Wanted29 {
                props: v["props"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| {
                        let kind = usize::try_from(p[1].as_u64()?).ok()?;
                        Some((p[0].as_str()?.to_owned(), Kind29::at(kind)))
                    })
                    .collect(),
                xmp: list("xmp"),
                tags: list("tags"),
            },
            facts,
            quiet: v["quiet"].as_bool().unwrap_or(false),
            made: text("made"),
            files,
            words,
        })
    }

    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::from_text(&s).ok_or_else(|| "pdfRound28.notIndex".into())
    }

    pub(crate) fn save(&self, path: &Path) -> Result<(), String> {
        write_whole(path, self.to_text().as_bytes())
    }
}

/// Open a file to read its text; one that needs a password is refused.
fn open_unsigned(path: &Path) -> Result<PdfDocument, String> {
    match open_plain(path) {
        Ok((d, _)) => Ok(d),
        // Reading leaves signatures alone.
        Err(e) if e == "pdfRound28.signedFile" => {
            let b = std::fs::read(path).map_err(|e| e.to_string())?;
            PdfDocument::open(b, bo_pdfread::standard_fonts())
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader_tests::pdf;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bo-index28-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).expect("folder");
        std::fs::write(dir.join("a.pdf"), pdf(2)).expect("file");
        std::fs::write(dir.join("sub/b.PDF"), pdf(3)).expect("file");
        std::fs::write(dir.join("sub/c.pdf"), b"not a pdf").expect("file");
        dir
    }

    #[test]
    fn an_index_is_built_saved_and_narrows_the_search() {
        let dir = folder("a");
        let mut i = Index28 {
            title: "Bản thử".into(),
            folders: vec![dir.clone()],
            ..Index28::default()
        };
        let mut seen = Vec::new();
        assert!(i.build(false, |a, b| {
            seen.push((a, b));
            true
        }));
        assert_eq!(seen.last(), Some(&(3, 3)));
        assert_eq!(i.files.len(), 3);
        assert_ne!(i.files[2].error, "");
        let r = Index28::from_text(&i.to_text()).expect("reads");
        assert_eq!(r, i);
        assert_eq!(i.changed29(), 0);
        // "World" is on every page; a file that could not be read is always looked at.
        let p = r.places("orl");
        assert_eq!(p[0], (dir.join("a.pdf"), Some(vec![0, 1])));
        assert_eq!(p.len(), 3);
        assert_eq!(r.places("nowhere").len(), 1);
        assert!(Index28::from_text("{}\nx").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Round 29: custom properties are kept when asked for, and answer questions.
    #[test]
    fn a_question_about_a_property_is_answered_from_the_index() {
        let dir = folder("c");
        let mut d = PdfDocument::open(pdf(2), bo_pdfread::standard_fonts()).expect("pdf");
        d.set_info("Client", "Bluestar\tHà Nội").expect("property");
        d.set_info("Pages", "12").expect("property");
        std::fs::write(dir.join("a.pdf"), d.save().expect("bytes")).expect("file");
        let mut i = Index28 {
            folders: vec![dir.clone()],
            ..Index28::default()
        };
        i.build(false, |_, _| true);
        assert_eq!(
            i.ask_facts29("Client=blue"),
            None,
            "not kept: a plain search"
        );
        i.wanted.props = vec![
            ("Client".into(), Kind29::Text),
            ("pages".into(), Kind29::Number),
        ];
        // The files did not change, the options did: they are read again.
        i.build(false, |_, _| true);
        i.build(false, |_, _| true);
        let i = Index28::from_text(&i.to_text()).expect("reads");
        let a = i.ask_facts29("client = blue").expect("a question");
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].0, dir.join("a.pdf"));
        assert_eq!(a[0].1[0].text, "Bluestar Hà Nội");
        assert_eq!(i.ask_facts29("Pages > 11").map(|a| a.len()), Some(1));
        assert_eq!(i.ask_facts29("Pages > 12").map(|a| a.len()), Some(0));
        std::fs::write(dir.join("a.pdf"), pdf(9)).expect("changed");
        assert_eq!(i.changed29(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_changed_file_is_searched_whole_until_the_index_is_built_again() {
        let dir = folder("b");
        let mut i = Index28 {
            folders: vec![dir.clone()],
            without: vec![dir.join("sub")],
            ..Index28::default()
        };
        i.build(false, |_, _| true);
        assert_eq!((i.files.len(), i.places("zzz").len()), (1, 0));
        std::fs::write(dir.join("a.pdf"), pdf(5)).expect("changed");
        assert_eq!(i.places("zzz"), [(dir.join("a.pdf"), None)]);
        i.build(false, |_, _| true);
        assert_eq!(i.places("zzz").len(), 0);
        assert_eq!(i.places("world")[0].1.as_ref().map(Vec::len), Some(5));
        // Words left out narrow nothing.
        i.stop = vec!["world".into()];
        i.build(false, |_, _| true);
        assert_eq!(i.places("world"), [(dir.join("a.pdf"), None)]);
        i.purge();
        assert_eq!((i.word_count(), i.files.len()), (0, 0));
        assert!(!i.build(false, |_, _| false), "stopped");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
