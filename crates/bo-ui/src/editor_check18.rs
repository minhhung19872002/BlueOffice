//! Round 18 of BlueEditor (`docs/ui/REPORT-editor.md`, "Vòng 18"): Convert › Form, From Web
//! Page and Preflight, and the Accessibility tab (Full Check, Accessibility Report, Reading
//! Order, Set Alternate Text). The checks say what this program read in the file; they certify
//! nothing. From Web Page fetches the one address the user typed: no redirects are followed,
//! no pictures, styles or frames are loaded and no script runs.
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, check, combo, label, Ctl, Form, On, Val};
use crate::editor_window::EditorWindow;
use crate::reader_window::{Kind, ReaderRequest};
use bo_pdfread::{Finding, PdfDocument, Profile, TagNode, Verdict};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

/// Rows of a list shown at once.
const ROWS: usize = 21;
/// Largest page taken from an address.
const LARGEST: u64 = 50 * 1024 * 1024;

/// Dialogs of this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dlg18 {
    /// Create PDF from Web Page.
    Web,
    /// Its settings.
    WebSettings,
    /// Preflight.
    Preflight,
    /// Results of Full Check.
    Access,
    /// Reading Order.
    Order,
    /// Set Alternate Text.
    Alt,
    /// A message with OK.
    Message,
}

/// The kinds of Preflight, in the order of its list.
const PROFILES: [(Profile, &str); 4] = [
    (Profile::Analysis, "pdfEditor18.pfAnalysis"),
    (Profile::PdfA1, "pdfEditor18.pfA1"),
    (Profile::PdfA2, "pdfEditor18.pfA2"),
    (Profile::PdfA3, "pdfEditor18.pfA3"),
];

/// Categories of Full Check with their checks.
const CATEGORIES: [(&str, &[&str]); 7] = [
    (
        "document",
        &[
            "permission",
            "notImage",
            "isTagged",
            "order",
            "language",
            "title",
            "bookmarks",
            "contrast",
        ],
    ),
    (
        "content",
        &["content", "annotations", "tabs", "encoding", "scripts"],
    ),
    ("forms", &["fields"]),
    ("alt", &["figures", "nestedAlt"]),
    ("tables", &["rows", "cells", "headers"]),
    ("lists", &["listItems", "listParts"]),
    ("headings", &["headings"]),
];

/// A page fetched from an address.
#[derive(Debug)]
struct Fetched {
    url: String,
    answer: Result<bo_sign::http::WebPage, String>,
}

/// State of the round 18 dialogs.
#[derive(Debug, Default)]
pub(crate) struct Check18 {
    /// Seconds to wait, bookmarks, tags: Web Page Conversion Settings.
    web: Option<(f32, bool, bool)>,
    coming: Option<Receiver<Fetched>>,
    /// Lines of the open list dialog, and the first one shown.
    findings: Vec<Finding>,
    profile: usize,
    /// The last Full Check of each document, by its name.
    report: Option<(String, Vec<Finding>)>,
    category: usize,
    /// Reading Order: page shown, its lines (tag, text), first shown.
    page: usize,
    lines: Vec<(String, String)>,
    first: usize,
    /// Set Alternate Text: the figures with their new texts, and the one shown.
    figures: Vec<(TagNode, Option<usize>, String)>,
    at: usize,
}

/// Items of the Accessibility tab, in the reference's order.
pub(crate) fn access_tab_items() -> Vec<(&'static str, Kind)> {
    use Kind::{Big, Sep};
    let big = |i, k| Big(i, k, false);
    vec![
        ("acc.autotag", big("accTag", "pdfEditor18.autotag")),
        (
            "acc.autotagField",
            big("accTagField", "pdfEditor18.autotagField"),
        ),
        ("sep1", Sep),
        ("acc.check", big("accCheck", "pdfEditor18.fullCheck")),
        ("acc.report", big("accReport", "pdfEditor18.report")),
        ("sep2", Sep),
        ("acc.setup", big("accSetup", "pdfEditor18.setup")),
        ("acc.option", big("accOption", "pdfEditor18.option")),
        ("acc.order", big("accOrder", "pdfEditor18.order")),
        ("sep3", Sep),
        ("acc.alt", big("accAlt", "pdfEditor18.alt")),
        ("sep4", Sep),
        ("acc.area", big("accArea", "pdfEditor18.area")),
        (
            "acc.areaChange",
            big("accAreaChange", "pdfEditor18.areaChange"),
        ),
        (
            "acc.areaApply",
            big("accAreaApply", "pdfEditor18.areaApply"),
        ),
        ("sep5", Sep),
    ]
}

/// Commands of the tab this program has no engine for: grey.
pub(crate) const ACCESS_LATER: [&str; 7] = [
    "acc.autotag",
    "acc.autotagField",
    "acc.setup",
    "acc.option",
    "acc.area",
    "acc.areaChange",
    "acc.areaApply",
];

/// The address to fetch for what was typed: `https://` is added when no scheme was given;
/// other schemes than the web's are refused.
pub(crate) fn web_address(typed: &str) -> Option<String> {
    let t = typed.trim();
    if t.is_empty() || t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let host = t.split("//").nth(1)?.split(['/', '?', '#']).next()?;
        return (!host.is_empty() && !host.contains('@')).then(|| t.to_owned());
    }
    // "host:8080/x" is an address, "file:…" and "javascript:…" are not.
    let head = t.split(['/', '?', '#']).next()?;
    let (host, port) = head.split_once(':').unwrap_or((head, "80"));
    let ok = host.contains('.') || host.eq_ignore_ascii_case("localhost");
    (ok && !host.contains(['@', '\\']) && port.parse::<u16>().is_ok())
        .then(|| format!("https://{t}"))
}

/// Absolute form of the `Location` header `to` of the page at `from` (RFC 9110 §10.2.2 allows
/// a relative one).
pub(crate) fn moved_to(from: &str, to: &str) -> String {
    let (scheme, rest) = from.split_once("://").unwrap_or(("https", from));
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, path) = rest.split_at(cut);
    let path = path.split(['?', '#']).next().unwrap_or("");
    if to.contains("://") {
        to.to_owned()
    } else if to.starts_with("//") {
        format!("{scheme}:{to}")
    } else if to.starts_with('/') {
        format!("{scheme}://{host}{to}")
    } else if to.starts_with('?') {
        format!("{scheme}://{host}{path}{to}")
    } else {
        let dir = path.rfind('/').map_or("/", |i| &path[..=i]);
        format!("{scheme}://{host}{dir}{to}")
    }
}

/// File name for a page: the last part of its address, else its host.
fn page_name(url: &str) -> String {
    let rest = url.split("//").nth(1).unwrap_or(url);
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let mut parts = path.trim_end_matches('/').split('/');
    let host = parts.next().unwrap_or("page").replace(':', "_");
    let last = parts.next_back().map(str::to_owned);
    let name = last.map_or(host, |l| {
        l.rsplit_once('.').map_or(l.clone(), |x| x.0.to_owned())
    });
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_. ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if clean.trim().is_empty() {
        "page".into()
    } else {
        clean
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl EditorWindow {
    fn c18_open(&mut self, f: Form, what: Dlg18) {
        self.form8.push((f, FormWhat::C18(what)));
    }

    fn message18(&mut self, title: &str, text: &str) {
        let ok = self.t("pdfReader.ok");
        let mut c = Vec::new();
        for (i, l) in text.split('\n').enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 70.0 + 24.0 * i as f32;
            c.push(label(30.0, y, l.to_owned()));
        }
        c.push(button("ok", [557.0, 150.0, 123.0, 33.0], ok, On::Always));
        let f = Form::new(self.t(title), (710.0, 203.0), c);
        self.c18_open(f, Dlg18::Message);
    }

    /// Commands of this module; false when `cmd` is not one of them.
    pub(crate) fn check18_command(&mut self, cmd: &str) -> bool {
        match cmd {
            "conv.form" => self.menu(
                &[
                    ("conv.form.file", "pdfEditor18.formFile"),
                    ("conv.form.blank", "pdfEditor18.formBlank"),
                ],
                "conv.form",
            ),
            "conv.form.file" => {
                let mut filters: Vec<(String, String)> = crate::editor_actions::OFFICE_FILTERS
                    .iter()
                    .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                    .collect();
                filters.push(("PDF (*.pdf)".into(), "*.pdf".into()));
                self.push(ReaderRequest::PickFile {
                    purpose: "form18".into(),
                    filters,
                });
            }
            "conv.form.blank" => {
                let name = format!("{}.pdf", self.t("pdfEditor.untitled"));
                self.push(ReaderRequest::OpenDocument {
                    name,
                    bytes: crate::editor_actions::blank_pdf(),
                });
                self.show_tab(6, &crate::editor_window::Estimate);
            }
            "conv.web" => self.open_web18(""),
            "conv.preflight" => {
                self.c18.findings.clear();
                self.open_preflight18();
            }
            "acc.check" => {
                let found = match self.with_doc(|d| Ok(d.check_accessibility())) {
                    Ok(f) => f,
                    Err(e) => {
                        self.set_status(&e);
                        return true;
                    }
                };
                self.c18.report = Some((self.doc_stem(), found));
                self.c18.category = 0;
                self.open_access18();
            }
            "acc.report" => {
                if self.c18_reported() {
                    self.open_access18();
                }
            }
            "acc.order" => {
                self.c18.page = self.r.view().map_or(0, crate::ReaderView::current_page);
                self.load_order18();
            }
            "acc.alt" => self.open_alt18(),
            _ => return ACCESS_LATER.contains(&cmd),
        }
        true
    }

    /// Whether Full Check ran on the active document.
    pub(crate) fn c18_reported(&self) -> bool {
        let name = self.doc_stem();
        self.c18.report.as_ref().is_some_and(|r| r.0 == name)
    }

    /// A file for Convert › Form was picked: its PDF with the fields recognised in it.
    pub(crate) fn form_picked18(&mut self, path: &std::path::Path, bytes: &[u8]) {
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let pdf = if bytes.starts_with(b"%PDF") {
            Ok(bytes.to_vec())
        } else {
            self.office_to_pdf9(&name, bytes)
        };
        let made = pdf.and_then(|b| {
            let mut d = PdfDocument::open(b, bo_pdfread::standard_fonts())?;
            let n = d.add_recognized_fields(&[])?;
            Ok((n, d.save()?))
        });
        match made {
            Ok((n, bytes)) => {
                let stem = path
                    .file_stem()
                    .map_or_else(|| "form".into(), |s| s.to_string_lossy().into_owned());
                self.push(ReaderRequest::OpenDocument {
                    name: format!("{stem}.pdf"),
                    bytes,
                });
                self.show_tab(6, &crate::editor_window::Estimate);
                let msg = self
                    .t("pdfEditor.fieldsRecognized")
                    .replace("{count}", &n.to_string());
                self.set_status(&msg);
            }
            Err(e) => self.set_status(&format!("{name}: {e}")),
        }
    }

    // ---- From Web Page -------------------------------------------------------------------

    fn open_web18(&mut self, url: &str) {
        let t = |k: &str| self.t(k);
        let c = vec![
            label(46.0, 82.0, "URL:".into()),
            Ctl::Edit {
                id: "url",
                r: [106.0, 67.0, 392.0, 28.0],
                multi: false,
                on: On::Always,
            },
            button(
                "browse18",
                [509.0, 66.0, 123.0, 33.0],
                t("pdfEditor18.browse"),
                On::Always,
            ),
            label(46.0, 119.0, t("pdfEditor18.webNote")),
            button(
                "settings18",
                [47.0, 143.0, 123.0, 33.0],
                t("pdfEditor18.settings"),
                On::Always,
            ),
            button(
                "ok",
                [374.0, 143.0, 123.0, 33.0],
                t("pdfEditor18.create"),
                On::Always,
            ),
            button(
                "cancel",
                [509.0, 143.0, 123.0, 33.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor18.webTitle"), (672.0, 203.0), c)
            .with("url", Val::Text(url.to_owned()))
            .focused("url");
        self.c18_open(f, Dlg18::Web);
    }

    fn web_choices18(&self) -> (f32, bool, bool) {
        self.c18.web.unwrap_or((120.0, false, true))
    }

    fn open_web_settings18(&mut self) {
        let t = |k: &str| self.t(k);
        let (secs, marks, tags) = self.web_choices18();
        let c = vec![
            label(40.0, 70.0, t("pdfEditor18.timeout")),
            Ctl::Spin {
                id: "secs",
                r: [180.0, 55.0, 135.0, 32.0],
                step: 1.0,
                min: 5.0,
                max: 600.0,
                on: On::Always,
            },
            label(330.0, 70.0, t("pdfEditor18.seconds")),
            check("bm", 40.0, 115.0, t("pdfEditor18.webBookmarks")),
            check("tag", 40.0, 149.0, t("pdfEditor18.webTags")),
            button(
                "ok",
                [200.0, 185.0, 98.0, 28.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [308.0, 185.0, 98.0, 28.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor18.webSettings"), (430.0, 230.0), c)
            .with("secs", Val::Text(format!("{secs:.0}")))
            .with("bm", Val::Pick(usize::from(marks)))
            .with("tag", Val::Pick(usize::from(tags)));
        self.c18_open(f, Dlg18::WebSettings);
    }

    /// Fetch `typed` on a thread of its own; the answer is taken on a later tick.
    fn fetch18(&mut self, typed: &str) {
        let Some(url) = web_address(typed) else {
            self.open_web18(typed);
            let text = self.t("pdfEditor18.badAddress");
            self.message18("pdfEditor18.webTitle", &text);
            return;
        };
        let (secs, ..) = self.web_choices18();
        let (tx, rx) = std::sync::mpsc::channel();
        let wait = Duration::from_secs_f32(secs.clamp(5.0, 600.0));
        let address = url.clone();
        std::thread::spawn(move || {
            let answer = bo_sign::http::fetch_page(&address, wait, LARGEST);
            let answer = answer.map_err(|e| e.to_string());
            let _ = tx.send(Fetched {
                url: address,
                answer,
            });
        });
        self.c18.coming = Some(rx);
        let msg = self.t("pdfEditor18.fetching").replace("{{url}}", &url);
        self.set_status(&msg);
    }

    /// Take a fetched page (on each tick); true when one came.
    pub(crate) fn tick18(&mut self) -> bool {
        let Some(rx) = &self.c18.coming else {
            return false;
        };
        let got = match rx.try_recv() {
            Ok(g) => g,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.c18.coming = None;
                return false;
            }
        };
        self.c18.coming = None;
        self.set_status("");
        match got.answer {
            Err(e) => self.message18("pdfEditor18.webTitle", &e),
            Ok(p) if (300..400).contains(&p.status) && p.location.is_some() => {
                // Another address: the user decides, with it filled in.
                let to = moved_to(&got.url, &p.location.unwrap_or_default());
                self.open_web18(&to);
                let text = self.t("pdfEditor18.moved").replace("{{url}}", &to);
                self.message18("pdfEditor18.webTitle", &text);
            }
            Ok(p) if p.status != 200 => {
                let text = self
                    .t("pdfEditor18.answered")
                    .replace("{{status}}", &p.status.to_string());
                self.message18("pdfEditor18.webTitle", &text);
            }
            Ok(p) => self.web_page18(&got.url, &p),
        }
        true
    }

    /// Make a PDF of a fetched page and open it.
    fn web_page18(&mut self, url: &str, p: &bo_sign::http::WebPage) {
        let kind = p.content_type.as_deref().unwrap_or("").to_ascii_lowercase();
        let name = page_name(url);
        let pdf = if p.body.starts_with(b"%PDF") {
            Ok(p.body.clone())
        } else if kind.is_empty() || kind.contains("html") || kind.starts_with("text/") {
            let charset = kind
                .split(';')
                .find_map(|s| s.trim().strip_prefix("charset="))
                .map(|c| c.trim_matches(['"', '\'']).to_owned());
            let text = bo_encoding::web::decode_html(&p.body, charset.as_deref());
            // A byte order mark tells the importer the text is UTF-8 from here on.
            let html = if kind.starts_with("text/plain") {
                format!("\u{feff}<pre>{}</pre>", esc(&text))
            } else {
                format!("\u{feff}{}", text.trim_start_matches('\u{feff}'))
            };
            let (_, bookmarks, tagged) = self.web_choices18();
            crate::editor_conv9b::html_to_pdf(html.as_bytes(), bookmarks, tagged)
        } else {
            Err(self.t("pdfEditor18.notPage").replace("{{kind}}", &kind))
        };
        match pdf {
            Ok(bytes) => self.push(ReaderRequest::OpenDocument {
                name: format!("{name}.pdf"),
                bytes,
            }),
            Err(e) => self.message18("pdfEditor18.webTitle", &e),
        }
    }

    // ---- Lists of findings ---------------------------------------------------------------

    fn rows18(&self, list: &[&Finding], prefix: &str) -> Vec<Vec<String>> {
        list.iter()
            .map(|f| {
                let verdict = self.t(match f.verdict {
                    Verdict::Pass => "pdfEditor18.pass",
                    Verdict::Fail => "pdfEditor18.fail",
                    Verdict::Look => "pdfEditor18.look",
                    Verdict::Fact => "pdfEditor18.fact",
                });
                let mut detail = match f.detail.as_str() {
                    "+" => self.t("pdfEditor18.yes"),
                    d => d.to_owned(),
                };
                if !f.pages.is_empty() {
                    let pages = crate::editor_more::range_text(&f.pages);
                    let pages = self.t("pdfEditor18.onPages").replace("{{pages}}", &pages);
                    if !detail.is_empty() {
                        detail.push_str("; ");
                    }
                    detail.push_str(&pages);
                }
                if detail.is_empty() && f.verdict == Verdict::Fact {
                    detail = self.t("pdfEditor18.none");
                }
                // A fact is named without judging it: "Fonts not embedded", not "All fonts are".
                let name = if f.verdict == Verdict::Fact {
                    format!("pdfEditor18.fact18.{}", f.key)
                } else {
                    format!("{prefix}{}", f.key)
                };
                vec![verdict, self.t(&name), detail]
            })
            .collect()
    }

    fn table18(&self, y: f32, h: f32, rows: Vec<Vec<String>>) -> Ctl {
        let t = |k: &str| self.t(k);
        Ctl::Table {
            r: [20.0, y, 748.0, h],
            cols: vec![
                (t("pdfEditor18.colResult"), 130.0),
                (t("pdfEditor18.colCheck"), 330.0),
                (t("pdfEditor18.colFound"), 286.0),
            ],
            rows,
        }
    }

    /// The whole of the chosen row under its table: long lists of fonts or pages.
    fn whole18(c: &mut Vec<Ctl>, y: f32, row: Option<&Vec<String>>) {
        let Some(r) = row else { return };
        let mut line = String::new();
        let mut n: f32 = 0.0;
        let text = if r[2].is_empty() {
            r[1].clone()
        } else {
            format!("{}: {}", r[1], r[2])
        };
        for w in text.split(' ') {
            if line.chars().count() + w.chars().count() > 95 && n < 2.0 {
                c.push(label(20.0, y + 22.0 * n, std::mem::take(&mut line)));
                n += 1.0;
            }
            line.push_str(w);
            line.push(' ');
        }
        c.push(label(20.0, y + 22.0 * n, line));
    }

    fn open_preflight18(&mut self) {
        self.show_preflight18(0);
    }

    fn show_preflight18(&mut self, row: usize) {
        let list: Vec<&Finding> = self.c18.findings.iter().collect();
        let rows = self.rows18(&list, "pdfEditor18.pf.");
        let t = |k: &str| self.t(k);
        let mut c = vec![
            label(20.0, 66.0, t("pdfEditor18.profile")),
            combo(
                "profile",
                [110.0, 52.0, 420.0, 28.0],
                PROFILES.iter().map(|p| t(p.1)).collect(),
                On::Always,
            ),
            button(
                "analyze18",
                [645.0, 50.0, 123.0, 32.0],
                t("pdfEditor18.analyze"),
                On::Always,
            ),
        ];
        Self::whole18(&mut c, 655.0, rows.get(row));
        let some = if rows.is_empty() {
            On::Never
        } else {
            On::Always
        };
        c.push(self.table18(96.0, 540.0, rows));
        c.push(label(20.0, 730.0, t("pdfEditor18.pfNote")));
        c.push(button(
            "save18",
            [20.0, 755.0, 150.0, 33.0],
            t("pdfEditor18.saveReport"),
            some,
        ));
        c.push(button(
            "cancel",
            [645.0, 755.0, 123.0, 33.0],
            t("pdfReader.close"),
            On::Always,
        ));
        let f = Form::new(t("pdfEditor.preflight"), (788.0, 808.0), c)
            .with("profile", Val::Pick(self.c18.profile))
            .with("row", Val::Pick(row));
        self.c18_open(f, Dlg18::Preflight);
    }

    /// Findings of the category shown (0: all).
    fn shown18(&self) -> Vec<&Finding> {
        let Some((_, list)) = &self.c18.report else {
            return Vec::new();
        };
        let keys = self
            .c18
            .category
            .checked_sub(1)
            .and_then(|k| CATEGORIES.get(k))
            .map(|c| c.1);
        list.iter()
            .filter(|f| keys.is_none_or(|k| k.contains(&f.key)))
            .collect()
    }

    fn open_access18(&mut self) {
        self.show_access18(0);
    }

    fn show_access18(&mut self, row: usize) {
        let list = self.shown18();
        let count = |v: Verdict| list.iter().filter(|f| f.verdict == v).count().to_string();
        let sum = self
            .t("pdfEditor18.summary")
            .replace("{{pass}}", &count(Verdict::Pass))
            .replace("{{fail}}", &count(Verdict::Fail))
            .replace("{{look}}", &count(Verdict::Look));
        let rows = self.rows18(&list, "pdfEditor18.acc.");
        let t = |k: &str| self.t(k);
        let mut names = vec![t("pdfEditor18.cat.all")];
        names.extend(
            CATEGORIES
                .iter()
                .map(|c| t(&format!("pdfEditor18.cat.{}", c.0))),
        );
        let mut c = vec![
            label(20.0, 66.0, t("pdfEditor18.category")),
            combo("cat", [110.0, 52.0, 300.0, 28.0], names, On::Always),
            label(430.0, 66.0, sum),
        ];
        Self::whole18(&mut c, 655.0, rows.get(row));
        c.push(self.table18(96.0, 540.0, rows));
        c.push(label(20.0, 730.0, t("pdfEditor18.accNote")));
        c.push(button(
            "save18",
            [20.0, 755.0, 150.0, 33.0],
            t("pdfEditor18.saveReport"),
            On::Always,
        ));
        c.push(button(
            "props18",
            [190.0, 755.0, 220.0, 33.0],
            t("pdfEditor18.properties"),
            On::Always,
        ));
        c.push(button(
            "cancel",
            [645.0, 755.0, 123.0, 33.0],
            t("pdfReader.close"),
            On::Always,
        ));
        let f = Form::new(t("pdfEditor18.report"), (788.0, 808.0), c)
            .with("cat", Val::Pick(self.c18.category))
            .with("row", Val::Pick(row));
        self.c18_open(f, Dlg18::Access);
    }

    /// The report as a web page of its own.
    fn report18(&self, title: &str, note: &str, rows: &[Vec<String>]) -> Vec<u8> {
        let mut s = format!(
            "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{0}</title></head>\
             <body><h1>{0}</h1><p>{1}</p><p>{2}</p><table border=\"1\"><tr>",
            esc(&self.t(title)),
            esc(&self.doc_stem()),
            esc(&self.t(note))
        );
        for k in ["colResult", "colCheck", "colFound"] {
            let head = self.t(&format!("pdfEditor18.{k}"));
            s.push_str(&format!("<th>{}</th>", esc(&head)));
        }
        s.push_str("</tr>\n");
        for r in rows {
            s.push_str("<tr>");
            for v in r {
                s.push_str(&format!("<td>{}</td>", esc(v)));
            }
            s.push_str("</tr>\n");
        }
        s.push_str("</table></body></html>\n");
        s.into_bytes()
    }

    // ---- Reading order and alternate text ------------------------------------------------

    /// Read the tagged elements of the shown page and list them.
    fn load_order18(&mut self) {
        let page = self.c18.page;
        let got = self.with_doc(|d| {
            let nodes = d.structure();
            if nodes.is_empty() {
                return Ok(None);
            }
            let (text, _) = d.tagged_text(page)?;
            let lines = nodes
                .iter()
                .enumerate()
                .filter(|(i, n)| {
                    n.content.iter().any(|c| c.0 == page)
                        || (n.alt.is_some() && bo_pdfread::tag_page(&nodes, *i) == Some(page))
                })
                .map(|(_, n)| {
                    let mut s: String = n
                        .content
                        .iter()
                        .filter(|c| c.0 == page)
                        .filter_map(|c| text.get(&c.1))
                        .map(String::as_str)
                        .collect();
                    if let Some(a) = &n.alt {
                        s = format!("[{a}] {s}");
                    }
                    (n.kind.clone(), s)
                })
                .collect::<Vec<_>>();
            Ok(Some(lines))
        });
        match got {
            Ok(Some(lines)) => {
                self.c18.lines = lines;
                self.c18.first = 0;
                self.show_order18();
            }
            Ok(None) => {
                let text = self.t("pdfEditor18.noTags");
                self.message18("pdfEditor18.order", &text);
            }
            Err(e) => self.set_status(&e),
        }
    }

    fn show_order18(&mut self) {
        let n = self.r.view().map_or(1, crate::ReaderView::page_count);
        let t = |k: &str| self.t(k);
        let s = &self.c18;
        let rows: Vec<Vec<String>> = s
            .lines
            .iter()
            .enumerate()
            .skip(s.first)
            .take(ROWS)
            .map(|(i, l)| vec![(i + 1).to_string(), l.0.clone(), l.1.clone()])
            .collect();
        let on = |b: bool| if b { On::Always } else { On::Never };
        let head = t("pdfEditor18.orderPage")
            .replace("{{page}}", &(s.page + 1).to_string())
            .replace("{{pages}}", &n.to_string())
            .replace("{{count}}", &s.lines.len().to_string());
        let last = s.first + ROWS >= s.lines.len();
        let c = vec![
            label(20.0, 60.0, head),
            Ctl::Table {
                r: [20.0, 80.0, 595.0, 540.0],
                cols: vec![
                    ("#".into(), 45.0),
                    (t("pdfEditor18.colTag"), 110.0),
                    (t("pdfEditor18.colText"), 438.0),
                ],
                rows,
            },
            button(
                "prev18",
                [20.0, 640.0, 123.0, 33.0],
                t("pdfEditor18.previous"),
                on(s.first > 0 || s.page > 0),
            ),
            button(
                "next18",
                [155.0, 640.0, 123.0, 33.0],
                t("pdfEditor18.next"),
                on(!last || s.page + 1 < n),
            ),
            button(
                "cancel",
                [492.0, 640.0, 123.0, 33.0],
                t("pdfReader.close"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor18.order"), (635.0, 693.0), c);
        self.c18_open(f, Dlg18::Order);
    }

    fn turn_order18(&mut self, on: bool) {
        self.form8.pop();
        let n = self.r.view().map_or(1, crate::ReaderView::page_count);
        let s = &mut self.c18;
        if on && s.first + ROWS < s.lines.len() {
            s.first += ROWS;
        } else if !on && s.first > 0 {
            s.first = s.first.saturating_sub(ROWS);
        } else {
            s.page = if on {
                (s.page + 1).min(n.saturating_sub(1))
            } else {
                s.page.saturating_sub(1)
            };
            let page = s.page;
            if let Some(v) = self.r.view_mut() {
                v.go_to(page, None);
            }
            self.load_order18();
            return;
        }
        self.show_order18();
    }

    fn open_alt18(&mut self) {
        let Ok(nodes) = self.with_doc(|d| Ok(d.structure())) else {
            return;
        };
        self.c18.figures = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| matches!(n.kind.as_str(), "Figure" | "Formula"))
            .map(|(i, n)| {
                let page = bo_pdfread::tag_page(&nodes, i);
                (n.clone(), page, n.alt.clone().unwrap_or_default())
            })
            .collect();
        self.c18.at = 0;
        if self.c18.figures.is_empty() {
            let text = self.t(if nodes.is_empty() {
                "pdfEditor18.noTags"
            } else {
                "pdfEditor18.noFigures"
            });
            self.message18("pdfEditor18.alt", &text);
        } else {
            self.show_alt18();
        }
    }

    fn show_alt18(&mut self) {
        let (at, n) = (self.c18.at, self.c18.figures.len());
        let Some((_, page, text)) = self.c18.figures.get(at).cloned() else {
            return;
        };
        if let (Some(p), Some(v)) = (page, self.r.view_mut()) {
            v.go_to(p, None);
        }
        let t = |k: &str| self.t(k);
        let on = |b: bool| if b { On::Always } else { On::Never };
        let head = t("pdfEditor18.figure")
            .replace("{{n}}", &(at + 1).to_string())
            .replace("{{count}}", &n.to_string())
            .replace(
                "{{page}}",
                &page.map_or("?".into(), |p| (p + 1).to_string()),
            );
        let c = vec![
            label(20.0, 60.0, head),
            Ctl::Edit {
                id: "alt",
                r: [20.0, 80.0, 500.0, 130.0],
                multi: true,
                on: On::Always,
            },
            button(
                "prev18",
                [20.0, 226.0, 110.0, 33.0],
                t("pdfEditor18.previous"),
                on(at > 0),
            ),
            button(
                "next18",
                [140.0, 226.0, 110.0, 33.0],
                t("pdfEditor18.next"),
                on(at + 1 < n),
            ),
            button(
                "ok",
                [290.0, 226.0, 110.0, 33.0],
                t("pdfReader.ok"),
                On::Always,
            ),
            button(
                "cancel",
                [410.0, 226.0, 110.0, 33.0],
                t("pdfReader.cancel"),
                On::Always,
            ),
        ];
        let f = Form::new(t("pdfEditor18.alt"), (540.0, 279.0), c)
            .with("alt", Val::Text(text))
            .focused("alt");
        self.c18_open(f, Dlg18::Alt);
    }

    fn keep_alt18(&mut self, f: &Form) {
        if let Some(x) = self.c18.figures.get_mut(self.c18.at) {
            x.2 = f.text("alt");
        }
    }

    // ---- Dialog buttons ------------------------------------------------------------------

    /// A button of these dialogs; false when it is not one of theirs.
    pub(crate) fn c18_button(&mut self, id: &str) -> bool {
        let Some((f, FormWhat::C18(what))) = self.form8.last() else {
            return false;
        };
        let (f, what) = (f.clone(), *what);
        match (id, what) {
            ("row", Dlg18::Preflight) => {
                self.form8.pop();
                self.c18.profile = f.pick("profile");
                self.show_preflight18(f.pick("row"));
            }
            ("row", Dlg18::Access) => {
                self.form8.pop();
                self.show_access18(f.pick("row"));
            }
            ("browse18", _) => {
                self.form8.pop();
                self.push(ReaderRequest::PickFile {
                    purpose: "create".into(),
                    filters: vec![("HTML (*.html;*.htm)".into(), "*.html;*.htm;*.mht".into())],
                });
            }
            ("settings18", _) => self.open_web_settings18(),
            ("analyze18", _) => {
                let k = f.pick("profile").min(PROFILES.len() - 1);
                self.c18.profile = k;
                match self.with_doc(|d| Ok(d.preflight(PROFILES[k].0))) {
                    Ok(l) => self.c18.findings = l,
                    Err(e) => self.set_status(&e),
                }
                self.form8.pop();
                self.open_preflight18();
            }
            ("save18", _) => {
                let (list, prefix, title, note, tail): (Vec<&Finding>, _, _, _, _) =
                    if what == Dlg18::Preflight {
                        let l = self.c18.findings.iter().collect();
                        let p = "pdfEditor18.pf.";
                        (
                            l,
                            p,
                            "pdfEditor.preflight",
                            "pdfEditor18.pfNote",
                            "preflight",
                        )
                    } else {
                        let p = "pdfEditor18.acc.";
                        let l = self.shown18();
                        (
                            l,
                            p,
                            "pdfEditor18.report",
                            "pdfEditor18.accNote",
                            "accessibility",
                        )
                    };
                let rows = self.rows18(&list, prefix);
                let bytes = self.report18(title, note, &rows);
                self.push(ReaderRequest::SaveBytes {
                    name: format!("{}-{tail}.html", self.doc_stem()),
                    bytes,
                });
            }
            ("props18", _) => {
                self.form8.pop();
                self.run("file.properties", &crate::editor_window::Estimate);
            }
            ("prev18" | "next18", Dlg18::Order) => self.turn_order18(id == "next18"),
            ("prev18" | "next18", Dlg18::Alt) => {
                self.keep_alt18(&f);
                self.form8.pop();
                let n = self.c18.figures.len();
                self.c18.at = if id == "next18" {
                    (self.c18.at + 1).min(n.saturating_sub(1))
                } else {
                    self.c18.at.saturating_sub(1)
                };
                self.show_alt18();
            }
            _ => return false,
        }
        true
    }

    /// The category of Full Check changed: list its checks.
    pub(crate) fn c18_after_input(&mut self) {
        let Some((f, FormWhat::C18(Dlg18::Access))) = self.form8.last() else {
            return;
        };
        let k = f.pick("cat");
        if k != self.c18.category && f.list.is_none() {
            self.c18.category = k;
            self.form8.pop();
            self.open_access18();
        }
    }

    /// OK of one of these dialogs (already closed).
    pub(crate) fn c18_ok(&mut self, f: &Form, what: Dlg18) {
        match what {
            Dlg18::Web => self.fetch18(&f.text("url")),
            Dlg18::WebSettings => {
                let secs = f.num("secs", 120.0).clamp(5.0, 600.0);
                self.c18.web = Some((secs, f.pick("bm") == 1, f.pick("tag") == 1));
            }
            Dlg18::Alt => {
                self.keep_alt18(f);
                let new: Vec<(TagNode, String)> = self
                    .c18
                    .figures
                    .iter()
                    .filter(|x| x.0.alt.as_deref().unwrap_or("") != x.2.trim())
                    .map(|x| (x.0.clone(), x.2.clone()))
                    .collect();
                if !new.is_empty() {
                    let r = self.doc_edit(|d| d.set_alt_texts(&new));
                    self.edit_result(r);
                }
            }
            Dlg18::Preflight | Dlg18::Access | Dlg18::Order | Dlg18::Message => {}
        }
    }
}
