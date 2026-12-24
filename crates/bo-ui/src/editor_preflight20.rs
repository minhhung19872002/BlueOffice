//! Preflight's dialog of round 20: Profiles, Results and Standards in a side bar, the tree of
//! profiles with a search box and a range of pages, and the repairs that are safe and can be
//! undone. What is shown are signs read in the file; nothing here certifies conformance.
use crate::editor_check18::Dlg18;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, label, radio, Ctl, Form, On, Val};
use crate::editor_tree20::{tree_lines, Mark, Side, TreeRow};
use crate::editor_window::{inside, EditorWindow};
use crate::reader_window::ReaderRequest;
use crate::Input;
use bo_pdfread::{Finding, Profile, Verdict};
use std::collections::BTreeSet;

/// Groups of the profile tree: name, then profiles with the keys of their names.
const GROUPS: [(&str, &[(Profile, &str)]); 5] = [
    (
        "analysis",
        &[
            (Profile::Analysis, "overview"),
            (Profile::Fonts, "fonts"),
            (Profile::Colours, "colours"),
            (Profile::Transparency, "transparency"),
            (Profile::Invisible, "invisible"),
        ],
    ),
    (
        "version",
        &[
            (Profile::Version(13), "1.3"),
            (Profile::Version(14), "1.4"),
            (Profile::Version(15), "1.5"),
            (Profile::Version(16), "1.6"),
            (Profile::Version(17), "1.7"),
        ],
    ),
    (
        "a",
        &[
            (Profile::PdfA1, "a1"),
            (Profile::PdfA2, "a2"),
            (Profile::PdfA3, "a3"),
        ],
    ),
    ("ua", &[(Profile::PdfUa1, "ua1")]),
    (
        "x",
        &[
            (Profile::PdfX1, "x1"),
            (Profile::PdfX3, "x3"),
            (Profile::PdfX4, "x4"),
        ],
    ),
];

/// Heights of the two trees (125 % pixels).
const PROFILE_TREE: [f32; 4] = [130.0, 108.0, 635.0, 480.0];
const RESULT_TREE: [f32; 4] = [122.0, 122.0, 633.0, 508.0];

/// State of the dialog.
#[derive(Debug)]
pub(crate) struct Preflight20 {
    page: Side,
    open: BTreeSet<usize>,
    pub profile: Option<Profile>,
    group: Option<usize>,
    find: String,
    /// Only pages `from`..=`to` (1-based as typed).
    some: bool,
    from: String,
    to: String,
    first: usize,
    /// Results: profile, pages, findings, what was mended; closed branches.
    pub result: Option<Outcome>,
    shut: BTreeSet<usize>,
    row: usize,
    standard: usize,
    /// Standards asks for the part of PDF/A to save (round 24): 0 for 2b, 1 for 3b.
    archive: Option<usize>,
}

/// What a run gave.
#[derive(Debug)]
pub(crate) struct Outcome {
    profile: Profile,
    pages: (usize, usize),
    pub findings: Vec<Finding>,
    mended: Vec<(&'static str, String)>,
    /// The changes were made in a copy (PDF/A), not in the open document.
    copy: bool,
    file: String,
}

impl Default for Preflight20 {
    fn default() -> Self {
        Self {
            page: Side::Profiles,
            open: BTreeSet::new(),
            profile: None,
            group: Some(0),
            find: String::new(),
            some: false,
            from: String::new(),
            to: String::new(),
            first: 0,
            result: None,
            shut: BTreeSet::new(),
            row: 0,
            standard: 1,
            archive: None,
        }
    }
}

/// A line of the profile tree.
#[derive(Clone, Copy, PartialEq)]
enum Line {
    Group(usize),
    Item(usize, Profile, &'static str),
}

fn mark(v: Verdict) -> Mark {
    match v {
        Verdict::Pass => Mark::Pass,
        Verdict::Fail => Mark::Fail,
        Verdict::Look => Mark::Hand,
        Verdict::Fact => Mark::Fact,
        Verdict::Absent => Mark::Absent,
    }
}

/// `text` in lines of at most `n` characters, `most` of them.
fn wrapped(text: &str, n: usize, most: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in text.split(' ') {
        let now = out.last().map_or(0, |l| l.chars().count());
        if now > 0 && now + w.chars().count() + 1 > n {
            out.push(String::new());
        }
        if let Some(l) = out.last_mut() {
            if !l.is_empty() {
                l.push(' ');
            }
            l.push_str(w);
        }
    }
    if out.len() > most {
        out.truncate(most);
        if let Some(l) = out.last_mut() {
            l.push('…');
        }
    }
    out
}

impl EditorWindow {
    fn p20(&self, k: &str) -> String {
        self.t(&format!("pdfEditor20p.{k}"))
    }

    fn profile_name20(&self, p: Profile) -> String {
        for (_, items) in GROUPS {
            if let Some(x) = items.iter().find(|x| x.0 == p) {
                return match p {
                    Profile::Version(_) => self.p20("compatible").replace("{{version}}", x.1),
                    _ => self.p20(&format!("name.{}", x.1)),
                };
            }
        }
        String::new()
    }

    fn profile_text20(&self, p: Profile) -> String {
        for (_, items) in GROUPS {
            if let Some(x) = items.iter().find(|x| x.0 == p) {
                return match p {
                    Profile::Version(_) => self.p20("compatibleText").replace("{{version}}", x.1),
                    _ => self.p20(&format!("text.{}", x.1)),
                };
            }
        }
        String::new()
    }

    pub(crate) fn open_preflight20(&mut self) {
        let n = self.r.view().map_or(1, crate::ReaderView::page_count);
        self.p20 = Preflight20 {
            from: "1".into(),
            to: n.to_string(),
            ..Preflight20::default()
        };
        self.show_preflight20();
    }

    fn lines20(&self) -> Vec<Line> {
        let s = &self.p20;
        let find = s.find.trim().to_lowercase();
        let mut out = Vec::new();
        for (g, (_, items)) in GROUPS.iter().enumerate() {
            let group = self.p20(&format!("group.{}", GROUPS[g].0));
            let whole = group.to_lowercase().contains(&find);
            let shown: Vec<Line> = items
                .iter()
                .filter(|x| whole || self.profile_name20(x.0).to_lowercase().contains(&find))
                .map(|x| Line::Item(g, x.0, x.1))
                .collect();
            if shown.is_empty() {
                continue;
            }
            out.push(Line::Group(g));
            // A search opens the groups it found something in.
            if s.open.contains(&g) || !find.is_empty() {
                out.extend(shown);
            }
        }
        out
    }

    /// Lines of the result tree with the finding each stands for.
    fn results20(&self) -> Vec<(TreeRow, Option<usize>)> {
        let Some(o) = &self.p20.result else {
            return Vec::new();
        };
        let shut = |k: usize| self.p20.shut.contains(&k);
        let row = |depth, open, mark, text: String| TreeRow {
            depth,
            open,
            mark,
            text,
        };
        let head = self
            .p20("pagesOf")
            .replace("{{from}}", &(o.pages.0 + 1).to_string())
            .replace("{{to}}", &o.pages.1.to_string())
            .replace("{{name}}", &o.file);
        let mut out = vec![(row(0, None, Mark::Page, head), None)];
        let name = self.profile_name20(o.profile);
        out.push((row(0, None, Mark::Look, name), None));
        for (b, v) in [
            Verdict::Fail,
            Verdict::Look,
            Verdict::Fact,
            Verdict::Pass,
            Verdict::Absent,
        ]
        .into_iter()
        .enumerate()
        {
            let of: Vec<usize> = (0..o.findings.len())
                .filter(|i| o.findings[*i].verdict == v)
                .collect();
            if of.is_empty() {
                continue;
            }
            let title = format!("{} ({})", self.verdict18(v), of.len());
            // `shut` remembers the branches the user folded or unfolded.
            let open = shut(b) == matches!(v, Verdict::Pass | Verdict::Absent);
            out.push((row(1, Some(open), mark(v), title), None));
            if !open {
                continue;
            }
            for i in of {
                let f = &o.findings[i];
                out.push((row(2, None, Mark::None, self.finding_line20(f)), Some(i)));
            }
        }
        if !o.mended.is_empty() {
            let title = self
                .p20(if o.copy { "changedCopy" } else { "mended" })
                .replace("{{count}}", &o.mended.len().to_string());
            out.push((row(0, None, Mark::Repair, title), None));
            for (k, detail) in &o.mended {
                let mut text = self.p20(&format!("done.{k}"));
                if !detail.is_empty() {
                    text = format!("{text}: {detail}");
                }
                out.push((row(1, None, Mark::Pass, text), None));
            }
        }
        out
    }

    /// Name and details of a finding in one line.
    fn finding_line20(&self, f: &Finding) -> String {
        let r = self.row18(f, "pdfEditor18.pf.");
        if r[2].is_empty() {
            r[1].clone()
        } else {
            format!("{}: {}", r[1], r[2])
        }
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn show_preflight20(&mut self) {
        if matches!(
            self.form8.last(),
            Some((_, FormWhat::C18(Dlg18::Preflight)))
        ) {
            self.form8.pop();
        }
        let s = &self.p20;
        let on = |b: bool| if b { On::Always } else { On::Never };
        let mut c = Vec::new();
        for (k, (side, y)) in [
            (Side::Profiles, 88.0),
            (Side::Results, 253.0),
            (Side::Standards, 426.0),
        ]
        .into_iter()
        .enumerate()
        {
            c.push(Ctl::Side {
                k,
                r: [1.0, y, 114.0, 120.0],
                side,
                label: self.p20(["profiles", "results", "standards"][k]),
                chosen: s.page == side,
                on: on(side != Side::Results || s.result.is_some()),
            });
        }
        let mut chosen = usize::MAX;
        match s.page {
            Side::Profiles => {
                let lines = self.lines20();
                let rows: Vec<TreeRow> = lines
                    .iter()
                    .map(|l| match l {
                        Line::Group(g) => TreeRow {
                            depth: 0,
                            open: Some(s.open.contains(g) || !s.find.trim().is_empty()),
                            mark: Mark::None,
                            text: self.p20(&format!("group.{}", GROUPS[*g].0)),
                        },
                        Line::Item(_, p, _) => TreeRow {
                            depth: 1,
                            open: None,
                            mark: if can_repair(*p) {
                                Mark::Repair
                            } else {
                                Mark::Look
                            },
                            text: self.profile_name20(*p),
                        },
                    })
                    .collect();
                chosen = lines
                    .iter()
                    .position(|l| match l {
                        Line::Group(g) => s.profile.is_none() && s.group == Some(*g),
                        Line::Item(_, p, _) => s.profile == Some(*p),
                    })
                    .unwrap_or(usize::MAX);
                c.push(label(130.0, 66.0, self.p20("choose")));
                c.push(label(500.0, 66.0, self.p20("find")));
                c.push(Ctl::Edit {
                    id: "find20",
                    r: [560.0, 50.0, 205.0, 32.0],
                    multi: false,
                    on: On::Always,
                });
                c.push(Ctl::Tree {
                    r: PROFILE_TREE,
                    rows,
                    first: s.first,
                });
                let text = s
                    .profile
                    .map_or_else(|| self.p20("pick"), |p| self.profile_text20(p));
                for (i, l) in wrapped(&text, 88, 4).into_iter().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let y = 606.0 + 21.0 * i as f32;
                    c.push(label(131.0, y, l));
                }
                c.push(label(131.0, 700.0, self.t("pdfEditor18.pfNote")));
                c.push(check("some20", 134.0, 768.0, self.p20("onlyPages")));
                for (id, x) in [("from20", 330.0), ("to20", 420.0)] {
                    c.push(Ctl::Edit {
                        id,
                        r: [x, 752.0, 56.0, 31.0],
                        multi: false,
                        on: On::If("some20", 1),
                    });
                }
                c.push(label(394.0, 768.0, self.p20("to")));
                c.push(button(
                    "analyze20",
                    [500.0, 752.0, 110.0, 38.0],
                    self.t("pdfEditor18.analyze"),
                    on(s.profile.is_some()),
                ));
                // Only where there are repairs for the profile: nothing is shown grey.
                if s.profile.is_some_and(can_repair) {
                    c.push(button(
                        "fix20",
                        [620.0, 752.0, 146.0, 38.0],
                        self.p20("fix"),
                        On::Always,
                    ));
                }
            }
            Side::Results => {
                let rows = self.results20();
                chosen = s.row;
                let count = |v: Verdict| {
                    s.result
                        .iter()
                        .flat_map(|o| &o.findings)
                        .filter(|f| f.verdict == v)
                        .count()
                        .to_string()
                };
                let sum = self
                    .t("pdfEditor18.summary")
                    .replace("{{pass}}", &count(Verdict::Pass))
                    .replace("{{fail}}", &count(Verdict::Fail))
                    .replace("{{look}}", &count(Verdict::Look))
                    .replace("{{absent}}", &count(Verdict::Absent));
                let facts = s
                    .result
                    .as_ref()
                    .is_some_and(|o| o.findings.iter().all(|f| f.verdict == Verdict::Fact));
                let sum = if facts { self.p20("facts") } else { sum };
                c.push(label(130.0, 66.0, sum));
                c.push(label(130.0, 90.0, self.t("pdfEditor18.pfNote")));
                let detail = rows
                    .get(s.row)
                    .map(|r| r.0.text.clone())
                    .unwrap_or_default();
                c.push(Ctl::Tree {
                    r: RESULT_TREE,
                    rows: rows.into_iter().map(|r| r.0).collect(),
                    first: s.first,
                });
                c.push(Ctl::Box {
                    r: [122.0, 645.0, 633.0, 94.0],
                });
                for (i, l) in wrapped(&detail, 86, 4).into_iter().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let y = 662.0 + 21.0 * i as f32;
                    c.push(label(130.0, y, l));
                }
                c.push(button(
                    "report20",
                    [605.0, 757.0, 150.0, 34.0],
                    self.t("pdfEditor18.saveReport"),
                    On::Always,
                ));
            }
            Side::Standards if s.archive.is_some() => self.archive_page24(&mut c),
            Side::Standards => {
                c.push(label(133.0, 84.0, self.p20("standardsIntro")));
                for (k, key) in ["x", "a", "ua"].iter().enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let y = 140.0 + 150.0 * k as f32;
                    c.push(radio("std20", k, 147.0, y, self.p20(&format!("std.{key}"))));
                    let text = self.p20(&format!("stdText.{key}"));
                    for (i, l) in wrapped(&text, 82, 4).into_iter().enumerate() {
                        #[allow(clippy::cast_precision_loss)]
                        let y = y + 32.0 + 21.0 * i as f32;
                        c.push(label(170.0, y, l));
                    }
                }
                c.push(label(133.0, 700.0, self.t("pdfEditor18.pfNote")));
                c.push(button(
                    "std20go",
                    [625.0, 757.0, 140.0, 34.0],
                    self.p20("continue"),
                    On::Always,
                ));
            }
        }
        let mut f = Form::new(self.t("pdfEditor.preflight"), (788.0, 810.0), c)
            .with("tree", Val::Pick(chosen))
            .with("find20", Val::Text(s.find.clone()))
            .with("some20", Val::Pick(usize::from(s.some)))
            .with("from20", Val::Text(s.from.clone()))
            .with("to20", Val::Text(s.to.clone()))
            .with("std20", Val::Pick(s.standard))
            .with("part24", Val::Pick(s.archive.unwrap_or(0)));
        if s.page == Side::Profiles && !s.find.is_empty() {
            f = f.focused("find20");
            f.all = false;
        }
        self.c18_open(f, Dlg18::Preflight);
    }

    fn keep_preflight20(&mut self) {
        let Some((f, FormWhat::C18(Dlg18::Preflight))) = self.form8.last() else {
            return;
        };
        let s = &mut self.p20;
        match s.page {
            Side::Profiles => {
                s.some = f.pick("some20") == 1;
                s.from = f.text("from20");
                s.to = f.text("to20");
            }
            Side::Standards if s.archive.is_some() => s.archive = Some(f.pick("part24")),
            Side::Standards => s.standard = f.pick("std20"),
            Side::Results => {}
        }
    }

    /// A button, tree line or side bar entry of the dialog.
    pub(crate) fn preflight20_button(&mut self, id: &str) -> bool {
        self.keep_preflight20();
        let (tree, side) = self
            .form8
            .last()
            .map_or((0, 0), |f| (f.0.pick("tree"), f.0.pick("side")));
        match id {
            "side" => {
                self.p20.page = [Side::Profiles, Side::Results, Side::Standards][side.min(2)];
                self.p20.first = 0;
                self.p20.archive = None;
            }
            "tree" | "fold" if self.p20.page == Side::Profiles => {
                match self.lines20().get(tree).copied() {
                    Some(Line::Group(g)) => {
                        self.p20.profile = None;
                        // The name chooses, the triangle folds; a second press folds too.
                        if id == "fold" || self.p20.group == Some(g) {
                            toggle(&mut self.p20.open, g);
                        }
                        self.p20.group = Some(g);
                    }
                    Some(Line::Item(g, p, _)) => {
                        self.p20.profile = Some(p);
                        self.p20.group = Some(g);
                    }
                    None => {}
                }
            }
            "tree" | "fold" => {
                let rows = self.results20();
                if id == "fold" {
                    // Which branch: the verdicts that have findings, in order.
                    let branch = rows
                        .iter()
                        .take(tree)
                        .filter(|r| r.0.open.is_some())
                        .count();
                    let has = |v: &Verdict| {
                        let o = self.p20.result.as_ref();
                        o.is_some_and(|o| o.findings.iter().any(|f| f.verdict == *v))
                    };
                    let k = [
                        Verdict::Fail,
                        Verdict::Look,
                        Verdict::Fact,
                        Verdict::Pass,
                        Verdict::Absent,
                    ]
                    .iter()
                    .enumerate()
                    .filter(|x| has(x.1))
                    .nth(branch)
                    .map(|x| x.0);
                    if let Some(k) = k {
                        toggle(&mut self.p20.shut, k);
                    }
                }
                self.p20.row = tree;
                // A finding shows its first page behind the dialog.
                let page = rows.get(tree).and_then(|r| r.1).and_then(|i| {
                    let o = self.p20.result.as_ref()?;
                    o.findings.get(i)?.pages.first().copied()
                });
                if let (Some(p), Some(v)) = (page, self.r.view_mut()) {
                    v.go_to(p, None);
                }
            }
            "analyze20" => self.run_preflight20(false),
            "fix20" => self.run_preflight20(true),
            "std20go" if self.p20.standard == 1 && self.p20.archive.is_none() => {
                self.p20.archive = Some(0);
            }
            "back24" => self.p20.archive = None,
            "save24" => self.save_archive24(),
            // Also "Check only" of the PDF/A page.
            "std20go" => {
                self.p20.archive = None;
                let g = [4, 2, 3][self.p20.standard.min(2)];
                self.p20.page = Side::Profiles;
                self.p20.find.clear();
                self.p20.first = 0;
                self.p20.open = BTreeSet::from([g]);
                self.p20.group = Some(g);
                self.p20.profile = GROUPS[g].1.first().map(|x| x.0);
            }
            "report20" => {
                let Some(o) = &self.p20.result else {
                    return true;
                };
                let rows: Vec<Vec<String>> = o
                    .findings
                    .iter()
                    .map(|f| self.row18(f, "pdfEditor18.pf."))
                    .collect();
                let title = format!(
                    "{} – {}",
                    self.t("pdfEditor.preflight"),
                    self.profile_name20(o.profile)
                );
                let bytes = self.report18(&title, "pdfEditor18.pfNote", &rows);
                self.push(ReaderRequest::SaveBytes {
                    name: format!("{}-preflight.html", self.doc_stem()),
                    bytes,
                });
                return true;
            }
            _ => return false,
        }
        self.show_preflight20();
        true
    }

    /// Analyze, or with `fix` mend first and analyze what is left.
    fn run_preflight20(&mut self, fix: bool) {
        let Some(profile) = self.p20.profile else {
            return;
        };
        let n = self.r.view().map_or(1, crate::ReaderView::page_count);
        let (from, to) = if self.p20.some {
            let num = |s: &str, d: usize| s.trim().parse::<usize>().unwrap_or(d).clamp(1, n);
            let (a, b) = (num(&self.p20.from, 1), num(&self.p20.to, n));
            (a.min(b), a.max(b))
        } else {
            (1, n)
        };
        let mut mended = Vec::new();
        if fix {
            let r = self
                .doc_edit(|d| d.repair20(profile, &bo_pdf::srgb_profile()))
                .map(|m| mended = m);
            match r {
                Ok(()) if mended.is_empty() => {
                    let text = self.p20("noFix");
                    self.set_status(&text);
                }
                r => self.edit_result(r),
            }
        }
        match self.with_doc(|d| Ok(d.preflight_on(profile, from - 1..to))) {
            Ok(findings) => {
                self.p20.result = Some(Outcome {
                    profile,
                    pages: (from - 1, to),
                    findings,
                    mended: mended.into_iter().map(|k| (k, String::new())).collect(),
                    copy: false,
                    file: self.doc_file_name20(),
                });
                self.p20.page = Side::Results;
                self.p20.first = 0;
                self.p20.row = usize::MAX;
                self.p20.shut.clear();
            }
            Err(e) => self.set_status(&e),
        }
    }

    /// Standards › PDF/A: which part, what may change, and Save As.
    fn archive_page24(&self, c: &mut Vec<Ctl>) {
        let mut y = 84.0;
        c.push(label(133.0, y, self.p20("saveA.intro")));
        y += 46.0;
        for (k, key) in ["a2", "a3"].iter().enumerate() {
            c.push(radio(
                "part24",
                k,
                147.0,
                y,
                self.p20(&format!("saveA.{key}")),
            ));
            let text = self.p20(&format!("saveA.{key}Text"));
            for l in wrapped(&text, 82, 3) {
                y += 24.0;
                c.push(label(170.0, y, l));
            }
            y += 42.0;
        }
        y += 10.0;
        for key in ["does", "stops", "note"] {
            for l in wrapped(&self.p20(&format!("saveA.{key}")), 88, 5) {
                c.push(label(133.0, y, l));
                y += 23.0;
            }
            y += 16.0;
        }
        for (id, x, w, key) in [
            ("back24", 133.0, 110.0, "saveA.back"),
            ("std20go", 445.0, 150.0, "saveA.check"),
            ("save24", 605.0, 160.0, "saveA.save"),
        ] {
            c.push(button(id, [x, 757.0, w, 34.0], self.p20(key), On::Always));
        }
    }

    /// Write the PDF/A copy, or show what stops it.
    fn save_archive24(&mut self) {
        let part = self.p20.archive.unwrap_or(0).min(1);
        let profile = [Profile::PdfA2, Profile::PdfA3][part];
        let n = self.r.view().map_or(1, crate::ReaderView::page_count);
        let srgb = bo_pdf::srgb_profile();
        match self.with_doc(|d| d.save_pdfa24(profile, &srgb)) {
            Ok(a) => {
                let wrong = a.findings.iter().filter(|f| f.verdict == Verdict::Fail);
                let wrong = wrong.count();
                // Nothing was written when something stops it: no changes to speak of.
                let mended = if a.bytes.is_some() {
                    a.done
                } else {
                    Vec::new()
                };
                let text = if let Some(bytes) = a.bytes {
                    self.push(ReaderRequest::SaveBytes {
                        name: format!("{}_PDFA-{}b.pdf", self.doc_stem(), part + 2),
                        bytes,
                    });
                    self.p20("saveA.passed")
                } else {
                    self.p20("saveA.stopped")
                        .replace("{{count}}", &wrong.to_string())
                };
                self.set_status(&text);
                self.p20.result = Some(Outcome {
                    profile,
                    pages: (0, n),
                    findings: a.findings,
                    mended,
                    copy: true,
                    file: self.doc_file_name20(),
                });
                self.p20.archive = None;
                self.p20.page = Side::Results;
                self.p20.first = 0;
                self.p20.row = usize::MAX;
                self.p20.shut.clear();
            }
            Err(e) => self.set_status(&e),
        }
    }

    fn doc_file_name20(&self) -> String {
        format!("{}.pdf", self.doc_stem())
    }

    /// The search box changed: list what fits.
    pub(crate) fn preflight20_after_input(&mut self) {
        let Some((f, FormWhat::C18(Dlg18::Preflight))) = self.form8.last() else {
            return;
        };
        if self.p20.page == Side::Profiles && f.text("find20") != self.p20.find {
            self.p20.find = f.text("find20");
            self.p20.first = 0;
            self.keep_preflight20();
            let empty = self.p20.find.is_empty();
            self.show_preflight20();
            if let (true, Some((f, _))) = (empty, self.form8.last_mut()) {
                *f = f.clone().focused("find20");
            }
        }
    }

    /// The wheel over the tree; false when the dialog has none under the pointer.
    pub(crate) fn preflight20_wheel(&mut self, input: &Input) -> bool {
        let Input::Wheel(d) = *input else {
            return false;
        };
        let Some((f, FormWhat::C18(Dlg18::Preflight))) = self.form8.last() else {
            return false;
        };
        if !inside(f.frame, self.pointer.0, self.pointer.1) {
            return false;
        }
        let (n, h) = match self.p20.page {
            Side::Profiles => (self.lines20().len(), PROFILE_TREE[3]),
            Side::Results => (self.results20().len(), RESULT_TREE[3]),
            Side::Standards => return false,
        };
        let last = n.saturating_sub(tree_lines(h));
        self.p20.first = if d < 0.0 {
            (self.p20.first + 3).min(last)
        } else {
            self.p20.first.saturating_sub(3)
        };
        self.keep_preflight20();
        self.show_preflight20();
        true
    }
}

fn toggle(s: &mut BTreeSet<usize>, k: usize) {
    if !s.remove(&k) {
        s.insert(k);
    }
}

/// Profiles [`bo_pdfread::PdfDocument::repair20`] knows repairs for.
fn can_repair(p: Profile) -> bool {
    matches!(
        p,
        Profile::PdfA1
            | Profile::PdfA2
            | Profile::PdfA3
            | Profile::PdfUa1
            | Profile::PdfX1
            | Profile::PdfX3
            | Profile::PdfX4
    )
}
