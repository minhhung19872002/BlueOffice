//! Checks of a document for BlueEditor's Preflight and Full Check (round 18). Each finding is
//! something this program can really read in the file; what only a person can judge is reported
//! as such, and none of it certifies conformance. Sources: ISO 19005-1/-2/-3 (PDF/A) §6,
//! ISO 32000-1 §14.7–§14.9 (structure, accessibility), §9.9 (embedded fonts), §8.6 (colour).
use crate::lexer::Lexer;
use crate::tags18::tag_page;
use crate::{inherited, page_content, resolve, PdfDocument, TagNode};
use lopdf::{Dictionary, Object, ObjectId};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What a check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The file has what the check wants.
    Pass,
    /// It has not.
    Fail,
    /// A person has to look.
    Look,
    /// A fact, neither good nor bad.
    Fact,
    /// The file has nothing the check is about.
    Absent,
}

/// One line of a report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Name of the check (the interface has its text).
    pub key: &'static str,
    /// Result.
    pub verdict: Verdict,
    /// Values found: names, numbers.
    pub detail: String,
    /// Pages concerned (0-based).
    pub pages: Vec<usize>,
}

/// What Preflight looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Profile {
    /// Facts about the file only.
    #[default]
    Analysis,
    /// Signals of PDF/A-1b.
    PdfA1,
    /// Signals of PDF/A-2b.
    PdfA2,
    /// Signals of PDF/A-3b.
    PdfA3,
}

fn found(key: &'static str, ok: bool, detail: String, pages: Vec<usize>) -> Finding {
    Finding {
        key,
        verdict: if ok { Verdict::Pass } else { Verdict::Fail },
        detail,
        pages,
    }
}

fn absent(key: &'static str) -> Finding {
    Finding {
        key,
        verdict: Verdict::Absent,
        detail: String::new(),
        pages: Vec::new(),
    }
}

/// Which of the two current colours (fill, stroke) still have their initial value.
struct Unset {
    now: [bool; 2],
    kept: Vec<([bool; 2], i64)>,
    /// Text rendering mode (§9.3.6): 3 and 7 leave no mark.
    mode: i64,
}

impl Unset {
    fn new(on: bool) -> Self {
        Self {
            now: [on; 2],
            kept: Vec::new(),
            mode: 0,
        }
    }

    /// Follow one operator; true when it paints with a colour nobody set.
    fn paints(&mut self, name: &[u8], args: &[Object]) -> bool {
        let (fill, stroke) = match name {
            b"q" => {
                self.kept.push((self.now, self.mode));
                (false, false)
            }
            b"Q" => {
                if let Some((now, mode)) = self.kept.pop() {
                    (self.now, self.mode) = (now, mode);
                }
                (false, false)
            }
            b"g" | b"rg" | b"k" | b"cs" => {
                self.now[0] = false;
                (false, false)
            }
            b"G" | b"RG" | b"K" | b"CS" => {
                self.now[1] = false;
                (false, false)
            }
            b"Tr" => {
                self.mode = args.first().and_then(|o| o.as_i64().ok()).unwrap_or(0);
                (false, false)
            }
            b"f" | b"F" | b"f*" => (true, false),
            b"S" | b"s" => (false, true),
            b"B" | b"B*" | b"b" | b"b*" => (true, true),
            b"Tj" | b"TJ" | b"'" | b"\"" => (
                matches!(self.mode, 0 | 2 | 4 | 6),
                matches!(self.mode, 1 | 2 | 5 | 6),
            ),
            _ => (false, false),
        };
        (fill && self.now[0]) || (stroke && self.now[1])
    }
}

fn joined(set: &BTreeSet<String>) -> String {
    set.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// Colour space families in `o` (§8.6.3 Table 62), alternates included.
fn families(doc: &crate::store::Document, o: &Object, depth: usize, out: &mut BTreeSet<String>) {
    if depth > 6 {
        return;
    }
    let name = |n: &[u8]| match n {
        b"G" => "DeviceGray".to_owned(),
        b"RGB" => "DeviceRGB".to_owned(),
        b"CMYK" => "DeviceCMYK".to_owned(),
        b"I" => "Indexed".to_owned(),
        n => String::from_utf8_lossy(n).into_owned(),
    };
    match resolve(doc, o) {
        Object::Name(n) => {
            out.insert(name(n));
        }
        Object::Array(a) => {
            let Some(Ok(head)) = a.first().map(|f| resolve(doc, f).as_name()) else {
                return;
            };
            let head = name(head);
            // The base of Indexed / Pattern, the alternate of Separation / DeviceN.
            let base = match head.as_str() {
                "Indexed" | "Pattern" => a.get(1),
                "Separation" | "DeviceN" => a.get(2),
                _ => None,
            };
            if head != "Indexed" {
                out.insert(head);
            }
            if let Some(b) = base {
                families(doc, b, depth + 1, out);
            }
        }
        _ => {}
    }
}

impl PdfDocument {
    /// Dictionaries of the annotations of page `i`.
    fn annot_dicts18(&self, i: usize) -> Vec<&Dictionary> {
        let doc = &self.doc;
        self.pages
            .get(i)
            .and_then(|p| doc.get_dictionary(p.id).ok())
            .and_then(|d| d.get(b"Annots").ok())
            .and_then(|a| resolve(doc, a).as_array().ok())
            .map(|a| {
                a.iter()
                    .filter_map(|o| resolve(doc, o).as_dict().ok())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Colour space families each page uses: resources, pictures, and the colour operators of
    /// its content and of the forms it draws (§8.6.8 Table 74).
    fn colours18(&self) -> BTreeMap<String, Vec<usize>> {
        let doc = &self.doc;
        let mut all: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, info) in self.pages.iter().enumerate() {
            let Ok(page) = doc.get_dictionary(info.id) else {
                continue;
            };
            let mut set = BTreeSet::new();
            let mut seen: HashSet<ObjectId> = HashSet::new();
            let res = inherited(doc, page, b"Resources").and_then(|r| r.as_dict().ok());
            let mut todo = vec![(page_content(doc, page), res)];
            // Marks painted before any colour is set are DeviceGray black (§8.6.8). A form takes
            // its colours from where it is drawn, so only the page itself is followed.
            let mut own = true;
            while let Some((content, res)) = todo.pop() {
                let mut unset = Unset::new(std::mem::take(&mut own));
                for op in Lexer::new(&content) {
                    if unset.paints(&op.name, &op.args) {
                        set.insert("DeviceGray".to_owned());
                    }
                    let family = match op.name.as_slice() {
                        b"g" | b"G" => "DeviceGray",
                        b"rg" | b"RG" => "DeviceRGB",
                        b"k" | b"K" => "DeviceCMYK",
                        b"cs" | b"CS" => {
                            // Names of the resources are read below.
                            if let Some(Object::Name(n)) = op.args.first() {
                                if n.starts_with(b"Device") {
                                    set.insert(String::from_utf8_lossy(n).into_owned());
                                }
                            }
                            continue;
                        }
                        b"BI" => {
                            if let Some(Object::Dictionary(d)) = op.args.first() {
                                if let Ok(o) = d.get(b"CS").or_else(|_| d.get(b"ColorSpace")) {
                                    families(doc, o, 0, &mut set);
                                }
                            }
                            continue;
                        }
                        _ => continue,
                    };
                    if !set.contains(family) {
                        set.insert(family.to_owned());
                    }
                }
                let sub = |k: &[u8]| {
                    res.and_then(|r| r.get(k).ok())
                        .and_then(|o| resolve(doc, o).as_dict().ok())
                };
                if let Some(cs) = sub(b"ColorSpace") {
                    for (_, o) in cs {
                        families(doc, o, 0, &mut set);
                    }
                }
                for (_, o) in sub(b"XObject").into_iter().flatten() {
                    if o.as_reference().is_ok_and(|id| !seen.insert(id)) {
                        continue;
                    }
                    let Object::Stream(s) = resolve(doc, o) else {
                        continue;
                    };
                    if let Ok(cs) = s.dict.get(b"ColorSpace") {
                        families(doc, cs, 0, &mut set);
                    }
                    if s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form") {
                        let own = s.dict.get(b"Resources").ok();
                        let own = own.and_then(|r| resolve(doc, r).as_dict().ok()).or(res);
                        if let Ok(b) = crate::filters::stream_bytes(doc, s) {
                            todo.push((b, own));
                        }
                    }
                }
            }
            // A default colour space of the page stands in for the device one (§8.6.5.6).
            let spaces = res
                .and_then(|r| r.get(b"ColorSpace").ok())
                .and_then(|o| resolve(doc, o).as_dict().ok());
            set.retain(|f| {
                let default = f.replacen("Device", "Default", 1);
                default == *f || !spaces.is_some_and(|d| d.has(default.as_bytes()))
            });
            for f in set {
                all.entry(f).or_default().push(i);
            }
        }
        all
    }

    /// Kinds of actions PDF/A forbids (ISO 19005-2 §6.5.1), as the objects name them.
    fn actions18(&self) -> BTreeSet<String> {
        const NOT_ALLOWED: [&[u8]; 10] = [
            b"JavaScript",
            b"Launch",
            b"Sound",
            b"Movie",
            b"ResetForm",
            b"ImportData",
            b"Hide",
            b"SetOCGState",
            b"Rendition",
            b"Trans",
        ];
        fn walk(o: &Object, depth: usize, out: &mut BTreeSet<String>) {
            let d = match o {
                Object::Dictionary(d) => d,
                Object::Stream(s) => &s.dict,
                Object::Array(a) if depth < 40 => {
                    for x in a {
                        walk(x, depth + 1, out);
                    }
                    return;
                }
                _ => return,
            };
            if let Ok(s) = d.get(b"S").and_then(Object::as_name) {
                // `/S /Trans…` also names page transitions: those have no action type.
                if NOT_ALLOWED.contains(&s) && (d.has(b"JS") || !d.has(b"D") || s == b"Launch") {
                    out.insert(String::from_utf8_lossy(s).into_owned());
                }
            }
            if depth < 40 {
                for (_, v) in d {
                    walk(v, depth + 1, out);
                }
            }
        }
        let mut out = BTreeSet::new();
        for o in self.doc.objects.values() {
            walk(o, 0, &mut out);
        }
        out
    }

    /// The document's metadata stream as text (§14.3.2).
    fn xmp18(&self) -> Option<String> {
        let o = self.doc.catalog().ok()?.get(b"Metadata").ok()?;
        let Object::Stream(s) = resolve(&self.doc, o) else {
            return None;
        };
        let b = crate::filters::stream_bytes(&self.doc, s).ok()?;
        Some(String::from_utf8_lossy(&b).into_owned())
    }

    /// Run Preflight: facts about the file and, for a PDF/A profile, the conditions of that
    /// part this program can check. Passing them all is no proof of conformance.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn preflight(&self, profile: Profile) -> Vec<Finding> {
        let archive = profile != Profile::Analysis;
        let first = profile == Profile::PdfA1;
        let doc = &self.doc;
        let mut out = Vec::new();
        let mut put = |f: Finding| {
            // Facts have no verdict in a plain analysis.
            out.push(if archive {
                f
            } else {
                Finding {
                    verdict: Verdict::Fact,
                    ..f
                }
            });
        };
        let fact = |key, detail: String| Finding {
            key,
            verdict: Verdict::Fact,
            detail,
            pages: Vec::new(),
        };
        let info = self.doc_info();
        put(fact("version", info.version));
        put(fact("pages", self.pages.len().to_string()));
        let security = self.security_info();
        put(found(
            "encryption",
            security.is_none(),
            security.map(|s| s.algorithm).unwrap_or_default(),
            Vec::new(),
        ));
        let fonts = self.font_list();
        let missing: BTreeSet<String> = fonts
            .iter()
            .filter(|f| !f.embedded)
            .map(|f| f.name.clone())
            .collect();
        put(fact("fonts", fonts.len().to_string()));
        put(found(
            "embedded",
            missing.is_empty(),
            joined(&missing),
            Vec::new(),
        ));
        // Output intent (ISO 19005-1 §6.2.2) and the device colours that need one (§6.2.3).
        let intents = doc
            .catalog()
            .ok()
            .and_then(|c| c.get(b"OutputIntents").ok())
            .and_then(|o| resolve(doc, o).as_array().ok());
        let intent: BTreeSet<String> = intents
            .into_iter()
            .flatten()
            .filter_map(|o| resolve(doc, o).as_dict().ok())
            .filter(|d| {
                !archive || d.get(b"S").and_then(Object::as_name).ok() == Some(b"GTS_PDFA1")
            })
            .map(
                |d| match d.get(b"OutputConditionIdentifier").map(|o| resolve(doc, o)) {
                    Ok(Object::String(s, _)) => crate::text_string(s),
                    _ => "?".into(),
                },
            )
            .collect();
        let colours = self.colours18();
        let names: BTreeSet<String> = colours.keys().cloned().collect();
        put(fact("colours", joined(&names)));
        let device: BTreeSet<String> = names
            .iter()
            .filter(|n| n.starts_with("Device") && *n != "DeviceN")
            .cloned()
            .collect();
        let mut on: Vec<usize> = device.iter().flat_map(|n| colours[n].clone()).collect();
        on.sort_unstable();
        on.dedup();
        if archive {
            let ok = device.is_empty() || !intent.is_empty();
            let pages = if ok { Vec::new() } else { on };
            put(found("deviceColour", ok, joined(&device), pages));
        }
        put(found(
            "intent",
            !intent.is_empty() || device.is_empty(),
            joined(&intent),
            Vec::new(),
        ));
        let see = self.transparency_pages();
        put(Finding {
            key: "transparency",
            verdict: match (first, see.is_empty()) {
                (_, true) => Verdict::Pass,
                (true, false) => Verdict::Fail,
                (false, false) => Verdict::Fact,
            },
            detail: String::new(),
            pages: see,
        });
        let xmp = self.xmp18();
        let yes = |b: bool| if b { "+".to_owned() } else { String::new() };
        put(found(
            "metadata",
            xmp.is_some(),
            yes(xmp.is_some()),
            Vec::new(),
        ));
        // The part and level the file says it follows: its own word, nothing checked.
        let tag = |k: &str| {
            let x = xmp.as_deref()?;
            let at = x.find(k)? + k.len();
            let rest = x[at..].trim_start_matches(['>', '=', '"', '\'', ' ']);
            let v: String = rest
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .collect();
            (!v.is_empty()).then_some(v)
        };
        let claim = tag("pdfaid:part").map(|p| {
            let level = tag("pdfaid:conformance").unwrap_or_default();
            format!("PDF/A-{p}{}", level.to_ascii_lowercase())
        });
        let want = match profile {
            Profile::Analysis => "",
            Profile::PdfA1 => "PDF/A-1",
            Profile::PdfA2 => "PDF/A-2",
            Profile::PdfA3 => "PDF/A-3",
        };
        let ok = claim.as_deref().is_some_and(|c| c.starts_with(want));
        put(found("claim", ok, claim.unwrap_or_default(), Vec::new()));
        let id = doc.trailer_ref().has(b"ID");
        put(found("fileId", id, yes(id), Vec::new()));
        let actions = self.actions18();
        put(found(
            "actions",
            actions.is_empty(),
            joined(&actions),
            Vec::new(),
        ));
        let files = self.attachments();
        put(Finding {
            key: "attachments",
            verdict: match (files.is_empty(), profile) {
                (true, _) => Verdict::Pass,
                (false, Profile::PdfA1) => Verdict::Fail,
                // Part 2 allows PDF/A files only, part 3 any with a relationship.
                _ => Verdict::Look,
            },
            detail: if files.is_empty() {
                String::new()
            } else {
                files.len().to_string()
            },
            pages: Vec::new(),
        });
        let layers = self.layer_count();
        put(Finding {
            key: "layers",
            verdict: match (layers, first) {
                (0, _) => Verdict::Pass,
                (_, true) => Verdict::Fail,
                _ => Verdict::Fact,
            },
            detail: if layers == 0 {
                String::new()
            } else {
                layers.to_string()
            },
            pages: Vec::new(),
        });
        let (mut lzw, mut outside) = (0usize, 0usize);
        for o in doc.objects.values() {
            let Object::Stream(s) = o else { continue };
            let is = |o: &Object| o.as_name().ok() == Some(b"LZWDecode");
            lzw += usize::from(match s.dict.get(b"Filter").map(|f| resolve(doc, f)) {
                Ok(Object::Array(a)) => a.iter().any(is),
                Ok(f) => is(f),
                _ => false,
            });
            outside += usize::from(s.dict.has(b"F"));
        }
        let count = |n: usize| if n == 0 { String::new() } else { n.to_string() };
        put(found("lzw", lzw == 0, count(lzw), Vec::new()));
        put(found("external", outside == 0, count(outside), Vec::new()));
        // Comments must print and not be hidden (ISO 19005-1 §6.5.3).
        let hidden: Vec<usize> = (0..self.pages.len())
            .filter(|i| {
                self.annot_dicts18(*i).iter().any(|d| {
                    let f = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                    let popup = d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Popup");
                    !popup && (f & 4 == 0 || f & (1 | 2 | 32) != 0)
                })
            })
            .collect();
        put(found(
            "comments",
            hidden.is_empty(),
            String::new(),
            hidden.clone(),
        ));
        put(fact("tagged", yes(info.tagged)));
        out
    }

    /// Run the accessibility checks. `unreadable` pages are skipped.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn check_accessibility(&mut self) -> Vec<Finding> {
        const LARGE: usize = 21;
        let mut out = Vec::new();
        let plain = |key, ok| found(key, ok, String::new(), Vec::new());
        let look = |key| Finding {
            key,
            verdict: Verdict::Look,
            detail: String::new(),
            pages: Vec::new(),
        };
        // Bit 10 of the permissions (§7.6.3.2 Table 22): reading aloud and by assistive tools.
        let allowed = self
            .security_info()
            .is_none_or(|s| s.permissions & (1 << 9) != 0);
        out.push(plain("permission", allowed));
        let nodes = self.structure();
        let mut owned: HashSet<(usize, i64)> = HashSet::new();
        for n in &nodes {
            owned.extend(&n.content);
        }
        let (mut pictures, mut loose, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
        let mut drawn = Vec::new();
        let mut letters = 0;
        for i in 0..self.pages.len() {
            let Ok(p) = self.render(i, crate::RenderOptions::default()) else {
                continue;
            };
            let shown = p.chars.iter().filter(|c| !c.text.trim().is_empty()).count();
            letters += shown;
            if !p.images.is_empty() {
                drawn.push(i);
            }
            if shown == 0 && !p.images.is_empty() {
                pictures.push(i);
            }
            if p.chars
                .iter()
                .any(|c| c.text.is_empty() || c.text.contains('\u{fffd}'))
            {
                unknown.push(i);
            }
            let mut tagged = vec![false; p.chars.len()];
            for t in p.tags.iter().filter(|t| owned.contains(&(i, t.mcid))) {
                let end = t.end.min(tagged.len());
                tagged[t.start.min(end)..end].fill(true);
            }
            for a in &p.artifacts {
                let end = a.1.min(tagged.len());
                tagged[a.0.min(end)..end].fill(true);
            }
            let mut free = p.chars.iter().zip(&tagged);
            if free.any(|(c, t)| !t && !c.text.trim().is_empty()) {
                loose.push(i);
            }
        }
        let only = letters == 0 && !pictures.is_empty();
        out.push(found("notImage", !only, String::new(), pictures));
        let tagged = self.doc_info().tagged && !nodes.is_empty();
        out.push(plain("isTagged", tagged));
        out.push(if tagged {
            look("order")
        } else {
            plain("order", false)
        });
        let text = |d: Option<&Dictionary>, k: &[u8]| {
            d.and_then(|d| d.get(k).ok())
                .and_then(|o| resolve(&self.doc, o).as_str().ok())
                .map(crate::text_string)
                .unwrap_or_default()
        };
        let lang = text(self.doc.catalog().ok(), b"Lang");
        out.push(found("language", !lang.trim().is_empty(), lang, Vec::new()));
        let title = self.doc_info().title;
        let shown = self.initial_view().display_title;
        out.push(found(
            "title",
            shown && !title.trim().is_empty(),
            title,
            Vec::new(),
        ));
        let small = self.pages.len() < LARGE;
        out.push(if small && self.outline().is_empty() {
            absent("bookmarks")
        } else {
            plain("bookmarks", !self.outline().is_empty())
        });
        out.push(look("contrast"));

        // Page content.
        out.push(found(
            "content",
            loose.is_empty() && tagged,
            String::new(),
            loose,
        ));
        let on = |f: &dyn Fn(&Dictionary, &Dictionary) -> bool| -> Vec<usize> {
            (0..self.pages.len())
                .filter(|i| {
                    let Ok(page) = self.doc.get_dictionary(self.pages[*i].id) else {
                        return false;
                    };
                    self.annot_dicts18(*i).iter().any(|d| {
                        d.get(b"Subtype").and_then(Object::as_name).ok() != Some(b"Popup")
                            && f(page, d)
                    })
                })
                .collect()
        };
        // Comments, links and fields: checked when there are any.
        let any = |list: Vec<usize>, key, wrong: Vec<usize>| {
            if list.is_empty() {
                absent(key)
            } else {
                found(key, wrong.is_empty(), String::new(), wrong)
            }
        };
        let untagged = on(&|_, d| !d.has(b"StructParent"));
        out.push(any(on(&|_, _| true), "annotations", untagged));
        let tabs = on(&|p, _| p.get(b"Tabs").and_then(Object::as_name).ok() != Some(b"S"));
        out.push(any(on(&|_, _| true), "tabs", tabs));
        out.push(found(
            "encoding",
            unknown.is_empty(),
            String::new(),
            unknown,
        ));
        let scripts = self.actions18().contains("JavaScript");
        out.push(if scripts {
            look("scripts")
        } else {
            plain("scripts", true)
        });

        // Form fields: a description for each (§12.7.3.1 `/TU`), on the field or its parent.
        let field =
            |d: &Dictionary| d.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Widget");
        let nameless = on(&|_, d| {
            let parent = d.get(b"Parent").map(|p| resolve(&self.doc, p));
            field(d)
                && text(Some(d), b"TU").is_empty()
                && text(parent.ok().and_then(|p| p.as_dict().ok()), b"TU").is_empty()
        });
        out.push(any(on(&|_, d| field(d)), "fields", nameless));
        let mut tags = structure_checks(&nodes);
        // Pictures no tag speaks of: whether they need one is for a person to say.
        if let Some(f) = tags.iter_mut().find(|f| f.key == "figures") {
            if f.verdict == Verdict::Absent && !drawn.is_empty() {
                f.verdict = Verdict::Look;
                f.pages = drawn;
            }
        }
        out.extend(tags);
        out
    }
}

/// Alternate text, tables, lists and headings (§14.8.4).
fn structure_checks(nodes: &[TagNode]) -> Vec<Finding> {
    let parent = |n: &TagNode| n.parent.map_or("", |p| nodes[p].kind.as_str());
    // `about`: the elements a check is about; without any it does not apply.
    let check = |key, about: &dyn Fn(&TagNode) -> bool, wrong: &dyn Fn(usize, &TagNode) -> bool| {
        if !nodes.iter().any(about) {
            return absent(key);
        }
        let bad: Vec<usize> = (0..nodes.len()).filter(|i| wrong(*i, &nodes[*i])).collect();
        let mut pages: Vec<usize> = bad.iter().filter_map(|i| tag_page(nodes, *i)).collect();
        pages.sort_unstable();
        pages.dedup();
        let n = if bad.is_empty() {
            String::new()
        } else {
            bad.len().to_string()
        };
        found(key, bad.is_empty(), n, pages)
    };
    let empty = |a: &Option<String>| a.as_deref().is_none_or(|a| a.trim().is_empty());
    let children = |i: usize| nodes.iter().filter(move |n| n.parent == Some(i));
    // Whether a table has a header cell: found among what follows it at a deeper level.
    let below = |i: usize, kind: &str| {
        nodes[i + 1..]
            .iter()
            .take_while(|n| n.depth > nodes[i].depth)
            .any(|n| n.kind == kind)
    };
    let level = |n: &TagNode| n.kind.strip_prefix('H').and_then(|r| r.parse::<u8>().ok());
    let mut levels: Vec<Option<u8>> = vec![None; nodes.len()];
    let mut last = 0;
    for (i, n) in nodes.iter().enumerate() {
        if let Some(l) = level(n) {
            // A level was left out on the way down.
            if l > last + 1 {
                levels[i] = Some(l);
            }
            last = l;
        }
    }
    vec![
        check(
            "figures",
            &|n| matches!(n.kind.as_str(), "Figure" | "Formula"),
            &|_, n| matches!(n.kind.as_str(), "Figure" | "Formula") && empty(&n.alt),
        ),
        check("nestedAlt", &|n| !empty(&n.alt), &|_, n| {
            !empty(&n.alt) && {
                let mut up = n.parent;
                let mut hit = false;
                while let Some(p) = up {
                    hit |= !empty(&nodes[p].alt);
                    up = nodes[p].parent;
                }
                hit
            }
        }),
        check("rows", &|n| n.kind == "TR", &|_, n| {
            n.kind == "TR" && !["Table", "THead", "TBody", "TFoot"].contains(&parent(n))
        }),
        check(
            "cells",
            &|n| matches!(n.kind.as_str(), "TH" | "TD"),
            &|_, n| matches!(n.kind.as_str(), "TH" | "TD") && parent(n) != "TR",
        ),
        check("headers", &|n| n.kind == "Table", &|i, n| {
            n.kind == "Table" && !below(i, "TH")
        }),
        check("listItems", &|n| n.kind == "LI", &|_, n| {
            n.kind == "LI" && parent(n) != "L"
        }),
        check(
            "listParts",
            &|n| matches!(n.kind.as_str(), "L" | "Lbl" | "LBody"),
            &|i, n| {
                (matches!(n.kind.as_str(), "Lbl" | "LBody") && parent(n) == "L")
                    || (n.kind == "L" && children(i).next().is_none())
            },
        ),
        check("headings", &|n| level(n).is_some(), &|i, _| {
            levels[i].is_some()
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standard_fonts;
    use crate::tests::build_pdf;

    fn open(objs: &[&str]) -> PdfDocument {
        PdfDocument::open(build_pdf(objs), standard_fonts()).expect("opens")
    }

    fn of<'a>(list: &'a [Finding], key: &str) -> &'a Finding {
        list.iter().find(|f| f.key == key).expect("checked")
    }

    fn stream(s: &str) -> String {
        format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len())
    }

    fn tagged() -> PdfDocument {
        let c = stream(
            "/H9 <</MCID 0>> BDC BT /F1 12 Tf 10 80 Td (Second) Tj ET EMC \
             /P <</MCID 1>> BDC BT /F1 12 Tf 10 60 Td (First) Tj ET EMC \
             /Artifact BMC BT /F1 8 Tf 10 10 Td (3) Tj ET EMC",
        );
        open(&[
            "<< /Type /Catalog /Pages 2 0 R /Lang (en-US) /MarkInfo << /Marked true >> \
             /StructTreeRoot 6 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>",
            &c,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            "<< /Type /StructTreeRoot /RoleMap << /Lead /P >> /K [7 0 R 8 0 R 9 0 R] >>",
            "<< /Type /StructElem /S /Lead /P 6 0 R /Pg 3 0 R /K 1 >>",
            "<< /Type /StructElem /S /H2 /P 6 0 R /Pg 3 0 R /K [<< /Type /MCR /MCID 0 >>] >>",
            "<< /Type /StructElem /S /Figure /P 6 0 R /Pg 3 0 R >>",
        ])
    }

    #[test]
    fn the_structure_gives_the_reading_order_and_its_text() {
        let mut d = tagged();
        let s = d.structure();
        let kinds: Vec<&str> = s.iter().map(|n| n.kind.as_str()).collect();
        assert_eq!(kinds, ["P", "H2", "Figure"]);
        assert_eq!(s[0].content, [(0, 1)]);
        let (text, loose) = d.tagged_text(0).expect("page");
        assert_eq!(text[&1], "First");
        assert_eq!(text[&0], "Second");
        assert_eq!(loose, 1, "the page number is an artifact");
    }

    #[test]
    fn accessibility_finds_what_is_wrong_and_alt_text_mends_it() {
        let mut d = tagged();
        let c = d.check_accessibility();
        for key in ["permission", "isTagged", "language", "content"] {
            assert_eq!(of(&c, key).verdict, Verdict::Pass, "{key}");
        }
        // Nothing to check is not a pass.
        for key in ["bookmarks", "rows", "headers", "listItems", "fields"] {
            assert_eq!(of(&c, key).verdict, Verdict::Absent, "{key}");
        }
        assert_eq!(of(&c, "order").verdict, Verdict::Look);
        assert_eq!(of(&c, "contrast").verdict, Verdict::Look);
        assert_eq!(of(&c, "title").verdict, Verdict::Fail);
        assert_eq!(of(&c, "figures").verdict, Verdict::Fail);
        assert_eq!(of(&c, "headings").verdict, Verdict::Fail, "H2 comes first");
        let fig = d.structure().remove(2);
        d.set_alt_texts(&[(fig, "A boat".into())]).expect("set");
        assert_eq!(d.structure()[2].alt.as_deref(), Some("A boat"));
        assert_eq!(
            of(&d.check_accessibility(), "figures").verdict,
            Verdict::Pass
        );
        d.undo();
        assert_eq!(d.structure()[2].alt, None);
    }

    #[test]
    fn preflight_reports_fonts_colours_scripts_and_never_judges_an_analysis() {
        let c = stream("1 0 0 rg 0 0 5 5 re f 0 0 0 1 k BT /F1 9 Tf (a) Tj ET");
        let d = open(&[
            "<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (app.beep\\(\\)) >> >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R \
             /Resources << /Font << /F1 5 0 R >> >> >>",
            &c,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
        ]);
        let a = d.preflight(Profile::Analysis);
        assert!(a.iter().all(|f| f.verdict == Verdict::Fact));
        assert_eq!(of(&a, "colours").detail, "DeviceCMYK, DeviceRGB");
        assert_eq!(of(&a, "embedded").detail, "Helvetica");
        assert_eq!(of(&a, "metadata").detail, "");
        let p = d.preflight(Profile::PdfA2);
        assert_eq!(of(&p, "embedded").verdict, Verdict::Fail);
        assert_eq!(of(&p, "embedded").detail, "Helvetica");
        assert_eq!(of(&p, "deviceColour").pages, [0]);
        assert_eq!(of(&p, "actions").detail, "JavaScript");
        assert_eq!(of(&p, "claim").verdict, Verdict::Fail);
        assert_eq!(of(&p, "encryption").verdict, Verdict::Pass);
    }

    #[test]
    fn marks_painted_before_any_colour_are_device_gray() {
        let colours = |content: &str| {
            let d = open(&[
                "<< /Type /Catalog /Pages 2 0 R >>",
                "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>",
                &stream(content),
            ]);
            let p = d.preflight(Profile::PdfA2);
            (
                of(&p, "colours").detail.clone(),
                of(&p, "deviceColour").verdict,
            )
        };
        let gray = ("DeviceGray".to_owned(), Verdict::Fail);
        assert_eq!(colours("BT (a) Tj ET"), gray);
        assert_eq!(colours("0 0 m 9 9 l S"), gray);
        // The colour set inside q … Q is gone after it.
        let c = colours("q 1 0 0 rg 0 0 5 5 re f Q 0 0 5 5 re f").0;
        assert_eq!(c, "DeviceGray, DeviceRGB");
        assert_eq!(colours("1 0 0 rg 0 0 5 5 re f").0, "DeviceRGB");
        // A page with a default gray space of its own uses no device gray.
        let d = open(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R /Resources \
             << /ColorSpace << /DefaultGray [/CalGray << /WhitePoint [0.95 1 1.09] >>] >> >> >>",
            &stream("BT (a) Tj ET"),
        ]);
        let p = d.preflight(Profile::PdfA2);
        assert_eq!(of(&p, "colours").detail, "CalGray");
        assert_eq!(of(&p, "deviceColour").verdict, Verdict::Pass);
        // Invisible text and an empty page paint nothing.
        assert_eq!(colours("BT 3 Tr (a) Tj ET"), (String::new(), Verdict::Pass));
    }
}
