//! Preflight of round 20: version compatibility, the signs of PDF/X and PDF/UA, single facts
//! about a range of pages, and the repairs that are safe and can be undone. None of it
//! certifies conformance. Sources: ISO 32000-1 (features by version, §8.6 colour, §11
//! transparency, §14.11.2 page boxes, §14.11.5 output intents, §14.4 identifier), ISO 15930-1,
//! -3, -4, -6 and -7 (PDF/X-1a, X-3, X-4), ISO 14289-1 (PDF/UA-1), ISO 19005 (PDF/A).
use crate::check18::{absent, families, found, joined, Unset};
use crate::lexer::Lexer;
use crate::{inherited, page_content, resolve, Finding, PdfDocument, Profile, Verdict};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::ops::Range;

type Doc = crate::store::Document;

fn note(key: &'static str, verdict: Verdict, detail: String, pages: Vec<usize>) -> Finding {
    Finding {
        key,
        verdict,
        detail,
        pages,
    }
}

fn is(d: &Dictionary, key: &[u8], name: &[u8]) -> bool {
    d.get(key).and_then(Object::as_name).ok() == Some(name)
}

/// Follows what a page paints: its content, the forms it draws, tiling patterns and the
/// appearances of its comments.
struct Painted<'a> {
    doc: &'a Doc,
    colours: BTreeSet<String>,
    /// Names of spot colours (§8.6.6.4).
    spots: BTreeSet<String>,
    /// Text drawn with rendering mode 3 (§9.3.6).
    invisible: bool,
    /// Forms followed, with the colours they inherited: the result is the same again.
    seen: HashSet<(ObjectId, [bool; 2])>,
}

impl<'a> Painted<'a> {
    fn sub(&self, res: Option<&'a Dictionary>, kind: &[u8], name: &[u8]) -> Option<&'a Object> {
        let d = resolve(self.doc, res?.get(kind).ok()?).as_dict().ok()?;
        d.get(name).ok()
    }

    /// Note the colour space `o`; a default space of the resources stands in for a device
    /// space (§8.6.5.6).
    fn space(&mut self, o: &Object, res: Option<&'a Dictionary>) {
        let mut set = BTreeSet::new();
        families(self.doc, o, 0, &mut set);
        for f in set {
            let stand_in = f.replacen("Device", "Default", 1);
            let own = (stand_in != f)
                .then(|| self.sub(res, b"ColorSpace", stand_in.as_bytes()))
                .flatten();
            match own {
                Some(o) => families(self.doc, o, 0, &mut self.colours),
                None => {
                    self.colours.insert(f);
                }
            }
        }
        if let Object::Array(a) = resolve(self.doc, o) {
            let head = a.first().and_then(|h| resolve(self.doc, h).as_name().ok());
            match (head, a.get(1).map(|n| resolve(self.doc, n))) {
                (Some(b"Separation"), Some(Object::Name(n))) => {
                    self.spots.insert(String::from_utf8_lossy(n).into_owned());
                }
                (Some(b"DeviceN"), Some(Object::Array(l))) => {
                    for n in l.iter().filter_map(|n| resolve(self.doc, n).as_name().ok()) {
                        self.spots.insert(String::from_utf8_lossy(n).into_owned());
                    }
                }
                _ => {}
            }
        }
    }

    fn device(&mut self, name: &[u8], res: Option<&'a Dictionary>) {
        self.space(&Object::Name(name.to_vec()), res);
    }

    /// A form or pattern stream, drawn with the colours in force.
    fn stream(&mut self, o: &'a Object, res: Option<&'a Dictionary>, unset: &Unset, depth: usize) {
        if let Ok(id) = o.as_reference() {
            if !self.seen.insert((id, unset.now)) {
                return;
            }
        }
        let Object::Stream(s) = resolve(self.doc, o) else {
            return;
        };
        let own = s
            .dict
            .get(b"Resources")
            .ok()
            .and_then(|r| resolve(self.doc, r).as_dict().ok());
        if let Ok(b) = crate::filters::stream_bytes(self.doc, s) {
            self.content(&b, own.or(res), unset.start(), depth + 1);
        }
    }

    fn content(
        &mut self,
        content: &[u8],
        res: Option<&'a Dictionary>,
        mut unset: Unset,
        depth: usize,
    ) {
        if depth > 24 {
            return;
        }
        for op in Lexer::new(content) {
            if unset.paints(&op.name, &op.args) {
                // Marks painted before any colour is set are DeviceGray black (§8.6.8).
                self.device(b"DeviceGray", res);
            }
            let first = op.args.first();
            match op.name.as_slice() {
                b"g" | b"G" => self.device(b"DeviceGray", res),
                b"rg" | b"RG" => self.device(b"DeviceRGB", res),
                b"k" | b"K" => self.device(b"DeviceCMYK", res),
                b"cs" | b"CS" => {
                    if let Some(Object::Name(n)) = first {
                        match self.sub(res, b"ColorSpace", n) {
                            Some(o) => self.space(o, res),
                            None => self.device(n, res),
                        }
                    }
                }
                b"scn" | b"SCN" => {
                    // A tiling pattern with its own colours (§8.7.3.3).
                    if let Some(Object::Name(n)) = op.args.last() {
                        if let Some(o) = self.sub(res, b"Pattern", n) {
                            match resolve(self.doc, o) {
                                Object::Stream(s) if s.dict.get(b"PaintType").is_ok() => {
                                    let own =
                                        !matches!(s.dict.get(b"PaintType"), Ok(Object::Integer(2)));
                                    self.stream(o, res, &Unset::new(own), depth);
                                }
                                Object::Dictionary(d) => {
                                    if let Ok(s) = d.get(b"Shading") {
                                        self.shading(s, res);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
                b"sh" => {
                    if let Some(Object::Name(n)) = first {
                        if let Some(o) = self.sub(res, b"Shading", n) {
                            self.shading(o, res);
                        }
                    }
                }
                b"BI" => {
                    if let Some(Object::Dictionary(d)) = first {
                        if let Ok(o) = d.get(b"CS").or_else(|_| d.get(b"ColorSpace")) {
                            let named = o
                                .as_name()
                                .ok()
                                .and_then(|n| self.sub(res, b"ColorSpace", n));
                            self.space(named.unwrap_or(o), res);
                        }
                    }
                }
                b"Do" => {
                    let Some(Object::Name(n)) = first else {
                        continue;
                    };
                    let Some(o) = self.sub(res, b"XObject", n) else {
                        continue;
                    };
                    let Object::Stream(s) = resolve(self.doc, o) else {
                        continue;
                    };
                    if is(&s.dict, b"Subtype", b"Form") {
                        self.stream(o, res, &unset, depth);
                    } else if let Ok(cs) = s.dict.get(b"ColorSpace") {
                        self.space(cs, res);
                    } else if matches!(s.dict.get(b"ImageMask"), Ok(Object::Boolean(true)))
                        && unset.now[0]
                    {
                        // A stencil is painted in the current colour (§8.9.6.2).
                        self.device(b"DeviceGray", res);
                    }
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => self.invisible |= unset.mode == 3,
                _ => {}
            }
        }
    }

    fn shading(&mut self, o: &Object, res: Option<&'a Dictionary>) {
        let cs = match resolve(self.doc, o) {
            Object::Dictionary(d) => d.get(b"ColorSpace").ok(),
            Object::Stream(s) => s.dict.get(b"ColorSpace").ok(),
            _ => None,
        };
        if let Some(cs) = cs {
            self.space(cs, res);
        }
    }
}

/// What the pages of a range paint with.
#[derive(Default)]
pub(crate) struct Colours20 {
    /// Colour space families and the pages that use them.
    pub families: BTreeMap<String, Vec<usize>>,
    pub spots: BTreeMap<String, Vec<usize>>,
    pub invisible: Vec<usize>,
}

impl PdfDocument {
    /// The colours the pages `on` use where they paint: page content, the forms it draws with
    /// the colours they inherit, patterns, shadings, pictures and comments.
    pub(crate) fn colours20(&self, on: &Range<usize>) -> Colours20 {
        let doc = &self.doc;
        let mut out = Colours20::default();
        for i in on.clone() {
            let Some(page) = self
                .pages
                .get(i)
                .and_then(|p| doc.get_dictionary(p.id).ok())
            else {
                continue;
            };
            let res = inherited(doc, page, b"Resources").and_then(|r| r.as_dict().ok());
            let mut p = Painted {
                doc,
                colours: BTreeSet::new(),
                spots: BTreeSet::new(),
                invisible: false,
                seen: HashSet::new(),
            };
            p.content(&page_content(doc, page), res, Unset::new(true), 0);
            for a in self.annot_dicts18(i) {
                // The normal appearance, of the current state where it has several (§12.5.5).
                let n = a
                    .get(b"AP")
                    .ok()
                    .and_then(|o| resolve(doc, o).as_dict().ok())
                    .and_then(|d| d.get(b"N").ok());
                let shown = match n.map(|n| (n, resolve(doc, n))) {
                    Some((n, Object::Stream(_))) => Some(n),
                    Some((_, Object::Dictionary(d))) => a
                        .get(b"AS")
                        .and_then(Object::as_name)
                        .ok()
                        .and_then(|s| d.get(s).ok()),
                    _ => None,
                };
                if let Some(o) = shown {
                    p.stream(o, None, &Unset::new(true), 0);
                }
            }
            for f in p.colours {
                out.families.entry(f).or_default().push(i);
            }
            for s in p.spots {
                out.spots.entry(s).or_default().push(i);
            }
            if p.invisible {
                out.invisible.push(i);
            }
        }
        out
    }

    /// Fonts named in the resources of the pages `on`, their forms and comments: embedded or
    /// not, and the pages.
    pub(crate) fn fonts20(&self, on: &Range<usize>) -> BTreeMap<String, (bool, Vec<usize>)> {
        fn walk<'a>(
            doc: &'a Doc,
            res: &'a Dictionary,
            seen: &mut HashSet<ObjectId>,
            out: &mut BTreeMap<String, bool>,
            depth: usize,
        ) {
            let sub = |k: &[u8]| res.get(k).ok().and_then(|o| resolve(doc, o).as_dict().ok());
            for (_, f) in sub(b"Font").into_iter().flatten() {
                let Ok(d) = resolve(doc, f).as_dict() else {
                    continue;
                };
                let name = d.get(b"BaseFont").and_then(Object::as_name).map_or_else(
                    |_| "Type 3".into(),
                    |n| String::from_utf8_lossy(n).into_owned(),
                );
                let below = d
                    .get(b"DescendantFonts")
                    .ok()
                    .and_then(|o| resolve(doc, o).as_array().ok())
                    .and_then(|a| a.first())
                    .and_then(|o| resolve(doc, o).as_dict().ok())
                    .unwrap_or(d);
                let ok = is(d, b"Subtype", b"Type3")
                    || below
                        .get(b"FontDescriptor")
                        .ok()
                        .and_then(|o| resolve(doc, o).as_dict().ok())
                        .is_some_and(|d| {
                            [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
                                .iter()
                                .any(|k| d.has(k))
                        });
                // The same name embedded once and once not is not embedded.
                let all = out.entry(name).or_insert(true);
                *all &= ok;
            }
            for k in [&b"XObject"[..], b"Pattern"] {
                for (_, o) in sub(k).into_iter().flatten() {
                    if depth > 24 || o.as_reference().is_ok_and(|id| !seen.insert(id)) {
                        continue;
                    }
                    if let Object::Stream(s) = resolve(doc, o) {
                        if let Some(r) = s
                            .dict
                            .get(b"Resources")
                            .ok()
                            .and_then(|r| resolve(doc, r).as_dict().ok())
                        {
                            walk(doc, r, seen, out, depth + 1);
                        }
                    }
                }
            }
        }
        let doc = &self.doc;
        let mut all: BTreeMap<String, (bool, Vec<usize>)> = BTreeMap::new();
        for i in on.clone() {
            let Some(page) = self
                .pages
                .get(i)
                .and_then(|p| doc.get_dictionary(p.id).ok())
            else {
                continue;
            };
            let mut seen = HashSet::new();
            let mut here = BTreeMap::new();
            if let Some(r) = inherited(doc, page, b"Resources").and_then(|r| r.as_dict().ok()) {
                walk(doc, r, &mut seen, &mut here, 0);
            }
            for a in self.annot_dicts18(i) {
                let ap = a
                    .get(b"AP")
                    .ok()
                    .and_then(|o| resolve(doc, o).as_dict().ok())
                    .and_then(|d| d.get(b"N").ok());
                if let Some(Object::Stream(s)) = ap.map(|o| resolve(doc, o)) {
                    if let Some(r) = s
                        .dict
                        .get(b"Resources")
                        .ok()
                        .and_then(|r| resolve(doc, r).as_dict().ok())
                    {
                        walk(doc, r, &mut seen, &mut here, 0);
                    }
                }
            }
            for (name, ok) in here {
                let e = all.entry(name).or_insert((true, Vec::new()));
                e.0 &= ok;
                e.1.push(i);
            }
        }
        all
    }

    /// Run a Preflight profile over the pages `on` (0-based). What belongs to the whole file
    /// (metadata, encryption, identifier…) is read as a whole.
    #[must_use]
    pub fn preflight_on(&mut self, profile: Profile, on: Range<usize>) -> Vec<Finding> {
        let on = on.start.min(self.pages.len())..on.end.min(self.pages.len());
        match profile {
            Profile::Analysis | Profile::PdfA1 | Profile::PdfA2 | Profile::PdfA3 => {
                self.preflight18(profile, &on)
            }
            Profile::Fonts => {
                let fonts = self.fonts20(&on);
                let l: Vec<Finding> = fonts
                    .into_iter()
                    .filter(|f| !f.1 .0)
                    .map(|(name, (_, pages))| note("notEmbedded", Verdict::Fact, name, pages))
                    .collect();
                none_or(l, "notEmbedded")
            }
            Profile::Transparency => {
                let mut pages = self.transparency_pages();
                pages.retain(|p| on.contains(p));
                let l = if pages.is_empty() {
                    Vec::new()
                } else {
                    vec![note("transparent", Verdict::Fact, String::new(), pages)]
                };
                none_or(l, "transparent")
            }
            Profile::Colours => {
                let c = self.colours20(&on);
                let spots = c
                    .spots
                    .into_iter()
                    .map(|(n, p)| note("spot", Verdict::Fact, n, p));
                let l = c
                    .families
                    .into_iter()
                    .map(|(n, p)| note("space", Verdict::Fact, n, p))
                    .chain(spots)
                    .collect();
                none_or(l, "space")
            }
            Profile::Invisible => {
                let pages = self.colours20(&on).invisible;
                let l = if pages.is_empty() {
                    Vec::new()
                } else {
                    vec![note("invisible", Verdict::Fact, String::new(), pages)]
                };
                none_or(l, "invisible")
            }
            Profile::Version(minor) => self.version20(minor),
            Profile::PdfX1 | Profile::PdfX3 | Profile::PdfX4 => self.print20(profile, &on),
            Profile::PdfUa1 => self.universal20(&on),
        }
    }

    /// Features of the file that need a later version than PDF 1.3, against `target` (14 for
    /// PDF 1.4).
    fn version20(&self, target: u8) -> Vec<Finding> {
        let doc = &self.doc;
        let mut need: BTreeMap<&'static str, (u8, Vec<usize>)> = BTreeMap::new();
        let mut put = |k, v, pages: Vec<usize>| {
            need.insert(k, (v, pages));
        };
        let see = self.transparency_pages();
        if !see.is_empty() {
            put("vTransparency", 14, see);
        }
        if doc
            .trailer_ref()
            .get(b"Type")
            .and_then(Object::as_name)
            .ok()
            == Some(b"XRef")
        {
            put("vStreams", 15, Vec::new());
        }
        if let Ok(c) = doc.catalog() {
            for (k, name, v) in [
                (&b"Metadata"[..], "vMetadata", 14),
                (b"OCProperties", "vLayers", 15),
                (b"Collection", "vPortfolio", 17),
                (b"AF", "vAssociated", 20),
            ] {
                if c.has(k) {
                    put(name, v, Vec::new());
                }
            }
        }
        match self.security_info().map(|s| s.algorithm) {
            Some(a) if a.contains("256") => put("vAes256", 20, Vec::new()),
            Some(a) if a.contains("AES") => put("vAes", 16, Vec::new()),
            Some(a) if a.starts_with("128") => put("vRc4", 14, Vec::new()),
            _ => {}
        }
        for o in doc.objects.values() {
            let Object::Stream(s) = o else { continue };
            let filter = |name: &[u8]| match s.dict.get(b"Filter").map(|f| resolve(doc, f)) {
                Ok(Object::Array(a)) => a.iter().any(|f| f.as_name().ok() == Some(name)),
                Ok(f) => f.as_name().ok() == Some(name),
                Err(_) => false,
            };
            if filter(b"JBIG2Decode") {
                put("vJbig2", 14, Vec::new());
            }
            if filter(b"JPXDecode") {
                put("vJpx", 15, Vec::new());
            }
            if matches!(s.dict.get(b"BitsPerComponent"), Ok(Object::Integer(16))) {
                put("vDeep", 15, Vec::new());
            }
            if is(&s.dict, b"Subtype", b"OpenType") {
                put("vOpenType", 16, Vec::new());
            }
        }
        for (names, key, v) in [
            (
                &[&b"Polygon"[..], b"PolyLine", b"Caret"][..],
                "vComments15",
                15,
            ),
            (&[b"3D", b"Watermark"], "vComments16", 16),
            (&[b"Redact", b"RichMedia"], "vComments17", 17),
        ] {
            let pages: Vec<usize> = (0..self.pages.len())
                .filter(|i| {
                    self.annot_dicts18(*i)
                        .iter()
                        .any(|d| names.iter().any(|n| is(d, b"Subtype", n)))
                })
                .collect();
            if !pages.is_empty() {
                put(key, v, pages);
            }
        }
        let named = self.doc_info().version;
        let digits: String = named.chars().filter(char::is_ascii_digit).collect();
        let own: u8 = digits.parse().unwrap_or(0);
        let mut out = vec![found("vHeader", own <= target, named, Vec::new())];
        for (k, (v, pages)) in need {
            out.push(found(
                k,
                v <= target,
                format!("PDF {}.{}", v / 10, v % 10),
                pages,
            ));
        }
        if out.len() == 1 {
            out.push(absent("vFeatures"));
        }
        out
    }

    /// Signs of PDF/X-1a, X-3 and X-4.
    #[allow(clippy::too_many_lines)]
    fn print20(&self, profile: Profile, on: &Range<usize>) -> Vec<Finding> {
        let doc = &self.doc;
        let four = profile == Profile::PdfX4;
        let mut out = Vec::new();
        let security = self.security_info();
        out.push(found(
            "encryption",
            security.is_none(),
            security.map(|s| s.algorithm).unwrap_or_default(),
            Vec::new(),
        ));
        out.push(self.embedded20(on));
        // One output intent for print (ISO 15930-1 §6.2.2, -7 §6.3).
        let intents = self.intents20(b"GTS_PDFX");
        out.push(found(
            "xIntent",
            intents.len() == 1,
            joined(&intents.iter().cloned().collect()),
            Vec::new(),
        ));
        let colours = self.colours20(on);
        let allowed: &[&str] = match profile {
            Profile::PdfX1 => &[
                "DeviceGray",
                "DeviceCMYK",
                "Separation",
                "DeviceN",
                "Pattern",
            ],
            // Device RGB would have to be the space of the intent; that is for a person.
            _ => &[
                "DeviceGray",
                "DeviceCMYK",
                "Separation",
                "DeviceN",
                "Pattern",
                "ICCBased",
                "CalGray",
                "CalRGB",
                "Lab",
            ],
        };
        let wrong: BTreeSet<String> = colours
            .families
            .keys()
            .filter(|k| !allowed.contains(&k.as_str()))
            .cloned()
            .collect();
        let mut pages: Vec<usize> = wrong
            .iter()
            .flat_map(|k| colours.families[k].clone())
            .collect();
        pages.sort_unstable();
        pages.dedup();
        let mut f = found("xColours", wrong.is_empty(), joined(&wrong), pages);
        if !wrong.is_empty() && profile != Profile::PdfX1 {
            f.verdict = Verdict::Look;
        }
        out.push(f);
        let mut see = self.transparency_pages();
        see.retain(|p| on.contains(p));
        out.push(if four && !see.is_empty() {
            note("transparency", Verdict::Fact, String::new(), see)
        } else {
            found("transparency", see.is_empty(), String::new(), see)
        });
        // Page boxes (§14.11.2): a trim or art box, not both, inside the others.
        let (mut missing, mut outside) = (Vec::new(), Vec::new());
        for i in on.clone() {
            let Some(page) = self
                .pages
                .get(i)
                .and_then(|p| doc.get_dictionary(p.id).ok())
            else {
                continue;
            };
            let boxed = |k: &[u8]| -> Option<[f32; 4]> {
                let a = inherited(doc, page, k)?.as_array().ok()?;
                let v: Vec<f32> = a
                    .iter()
                    .filter_map(|x| resolve(doc, x).as_float().ok())
                    .collect();
                let &[a, b, c, d] = v.as_slice() else {
                    return None;
                };
                Some([a.min(c), b.min(d), a.max(c), b.max(d)])
            };
            let ((Some(trim), None) | (None, Some(trim))) = (boxed(b"TrimBox"), boxed(b"ArtBox"))
            else {
                missing.push(i);
                continue;
            };
            let within = |o: Option<[f32; 4]>| {
                o.is_none_or(|o| {
                    let e = 0.01;
                    trim[0] >= o[0] - e
                        && trim[1] >= o[1] - e
                        && trim[2] <= o[2] + e
                        && trim[3] <= o[3] + e
                })
            };
            if !within(boxed(b"BleedBox")) || !within(boxed(b"MediaBox")) {
                outside.push(i);
            }
        }
        out.push(found("xTrim", missing.is_empty(), String::new(), missing));
        out.push(found("xBoxes", outside.is_empty(), String::new(), outside));
        let info = doc
            .trailer_ref()
            .get(b"Info")
            .ok()
            .and_then(|o| resolve(doc, o).as_dict().ok());
        let text = |k: &[u8]| match info.and_then(|d| d.get(k).ok()).map(|o| resolve(doc, o)) {
            Some(Object::String(s, _)) => crate::text_string(s),
            Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
            _ => String::new(),
        };
        let title = text(b"Title");
        out.push(found("xTitle", !title.trim().is_empty(), title, Vec::new()));
        let dates = !text(b"CreationDate").is_empty() && !text(b"ModDate").is_empty();
        out.push(found("xDates", dates, String::new(), Vec::new()));
        let trapped = text(b"Trapped");
        out.push(found(
            "xTrapped",
            matches!(trapped.as_str(), "True" | "False"),
            trapped,
            Vec::new(),
        ));
        // The file's own word: in the information dictionary, for X-4 in its metadata.
        let claim = if four {
            self.xmp20("GTS_PDFXVersion").unwrap_or_default()
        } else {
            text(b"GTS_PDFXVersion")
        };
        let want = match profile {
            Profile::PdfX1 => claim.starts_with("PDF/X-1"),
            Profile::PdfX3 => claim.starts_with("PDF/X-3"),
            _ => claim.starts_with("PDF/X-4"),
        };
        out.push(found("xClaim", want, claim, Vec::new()));
        let id = doc.trailer_ref().has(b"ID");
        out.push(found("fileId", id, String::new(), Vec::new()));
        let actions = self.actions18();
        out.push(found(
            "actions",
            actions.is_empty(),
            joined(&actions),
            Vec::new(),
        ));
        let layers = self.layer_count();
        out.push(if four && layers > 0 {
            note("layers", Verdict::Fact, layers.to_string(), Vec::new())
        } else {
            found("layers", layers == 0, String::new(), Vec::new())
        });
        // Transfer functions change colours behind the intent's back.
        let transfer = doc.objects.values().any(|o| {
            o.as_dict().is_ok_and(|d| {
                let set = |k: &[u8]| d.get(k).is_ok_and(|v| v.as_name().ok() != Some(b"Default"));
                is(d, b"Type", b"ExtGState") && (set(b"TR") || set(b"TR2"))
            })
        });
        out.push(found("xTransfer", !transfer, String::new(), Vec::new()));
        let notes: Vec<usize> = on
            .clone()
            .filter(|i| {
                self.annot_dicts18(*i)
                    .iter()
                    .any(|d| !is(d, b"Subtype", b"Popup"))
            })
            .collect();
        // Comments may only stand outside the printed area.
        out.push(if notes.is_empty() {
            absent("xComments")
        } else {
            note("xComments", Verdict::Look, String::new(), notes)
        });
        out
    }

    /// Signs of PDF/UA-1: the accessibility checks and what the standard adds.
    fn universal20(&mut self, on: &Range<usize>) -> Vec<Finding> {
        let part = self.xmp20("pdfuaid:part").unwrap_or_default();
        let named = self
            .xmp18()
            .is_some_and(|x| x.contains("dc:title") && x.contains("rdf:li"));
        let doc = &self.doc;
        let suspects = doc
            .catalog()
            .ok()
            .and_then(|c| c.get(b"MarkInfo").ok())
            .and_then(|o| resolve(doc, o).as_dict().ok())
            .is_some_and(|d| matches!(d.get(b"Suspects"), Ok(Object::Boolean(true))));
        let mut out = vec![
            found("uaClaim", part == "1", part, Vec::new()),
            found("uaTitle", named, String::new(), Vec::new()),
            found("uaSuspects", !suspects, String::new(), Vec::new()),
            self.embedded20(on),
        ];
        for mut f in self.check_accessibility() {
            // Contrast, bookmarks and pages that are pictures are no terms of the standard.
            if matches!(f.key, "contrast" | "bookmarks" | "notImage") {
                continue;
            }
            if !f.pages.is_empty() {
                f.pages.retain(|p| on.contains(p));
                if f.pages.is_empty() && f.verdict == Verdict::Fail {
                    f.verdict = Verdict::Pass;
                }
            }
            out.push(f);
        }
        out
    }

    pub(crate) fn embedded20(&self, on: &Range<usize>) -> Finding {
        let mut pages = BTreeSet::new();
        let mut names = BTreeSet::new();
        for (name, (ok, at)) in self.fonts20(on) {
            if !ok {
                names.insert(name);
                pages.extend(at);
            }
        }
        found(
            "embedded",
            names.is_empty(),
            joined(&names),
            pages.into_iter().collect(),
        )
    }

    /// Identifiers of the output intents of kind `s` (§14.11.5).
    fn intents20(&self, s: &[u8]) -> Vec<String> {
        let doc = &self.doc;
        doc.catalog()
            .ok()
            .and_then(|c| c.get(b"OutputIntents").ok())
            .and_then(|o| resolve(doc, o).as_array().ok())
            .into_iter()
            .flatten()
            .filter_map(|o| resolve(doc, o).as_dict().ok())
            .filter(|d| is(d, b"S", s))
            .map(
                |d| match d.get(b"OutputConditionIdentifier").map(|o| resolve(doc, o)) {
                    Ok(Object::String(s, _)) => crate::text_string(s),
                    _ => "?".into(),
                },
            )
            .collect()
    }

    /// The value of property `key` in the metadata, as an element or an attribute.
    fn xmp20(&self, key: &str) -> Option<String> {
        let x = self.xmp18()?;
        let rest = &x[x.find(key)? + key.len()..];
        let rest = rest.trim_start_matches(['>', '=', '"', '\'', ' ']);
        let v: String = rest
            .chars()
            .take_while(|c| !matches!(c, '<' | '"' | '\''))
            .collect();
        (!v.trim().is_empty()).then(|| v.trim().to_owned())
    }

    // ---- Repairs -------------------------------------------------------------------------

    /// What [`PdfDocument::repair20`] could mend for `profile` now: names of findings.
    #[must_use]
    pub fn repairs20(&self, profile: Profile) -> Vec<&'static str> {
        let doc = &self.doc;
        let archive = matches!(profile, Profile::PdfA1 | Profile::PdfA2 | Profile::PdfA3);
        let print = matches!(profile, Profile::PdfX1 | Profile::PdfX3 | Profile::PdfX4);
        let reading = profile == Profile::PdfUa1;
        let mut out = Vec::new();
        if (archive || print) && !doc.trailer_ref().has(b"ID") {
            out.push("fileId");
        }
        if (archive || reading || profile == Profile::PdfX4) && self.xmp18().is_none() {
            out.push("metadata");
        }
        // A file with an intent of another kind keeps it: all must share one profile.
        if archive && doc.catalog().is_ok_and(|c| !c.has(b"OutputIntents")) {
            // sRGB says what grey and RGB numbers mean; CMYK needs the printer's own intent.
            let c = self.colours20(&(0..self.pages.len())).families;
            let has = |k: &str| c.contains_key(k);
            if !has("DeviceCMYK") && (has("DeviceRGB") || has("DeviceGray")) {
                out.push("intent");
            }
        }
        if reading {
            if !self.initial_view().display_title && !self.doc_info().title.trim().is_empty() {
                out.push("title");
            }
            if !self.tabless20().is_empty() {
                out.push("tabs");
            }
        }
        out
    }

    /// Pages with comments, links or fields whose tab order does not follow the structure.
    fn tabless20(&self) -> Vec<ObjectId> {
        if self.structure().is_empty() {
            return Vec::new();
        }
        (0..self.pages.len())
            .filter(|i| !self.annot_dicts18(*i).is_empty())
            .map(|i| self.pages[i].id)
            .filter(|id| {
                self.doc
                    .get_dictionary(*id)
                    .is_ok_and(|d| !is(d, b"Tabs", b"S"))
            })
            .collect()
    }

    /// Mend what [`PdfDocument::repairs20`] names: metadata from the document's properties,
    /// a file identifier, an sRGB output intent (`srgb`: the profile), the title in the title
    /// bar, the tab order. No page changes and no conformance is claimed. One undo step.
    ///
    /// # Errors
    /// When the file has no catalog.
    pub fn repair20(&mut self, profile: Profile, srgb: &[u8]) -> Result<Vec<&'static str>, String> {
        let todo = self.repairs20(profile);
        if todo.is_empty() {
            return Ok(todo);
        }
        let root = self.catalog_id12()?;
        let tabless = self.tabless20();
        self.begin("preflight repairs");
        for k in &todo {
            match *k {
                "fileId" => self.set_file_id(),
                "metadata" => {
                    let xmp = self.new_xmp20();
                    let mut d = Dictionary::new();
                    d.set("Type", Object::Name(b"Metadata".to_vec()));
                    d.set("Subtype", Object::Name(b"XML".to_vec()));
                    let id = self.add(Object::Stream(
                        Stream::new(d, xmp.into_bytes()).with_compression(false),
                    ));
                    self.set_root20(root, "Metadata", Object::Reference(id));
                }
                "intent" => {
                    let mut d = Dictionary::new();
                    d.set("N", Object::Integer(3));
                    let icc = self.add(Object::Stream(Stream::new(d, srgb.to_vec())));
                    let text = |s: &str| crate::annot::text_obj(s);
                    let mut d = Dictionary::new();
                    d.set("Type", Object::Name(b"OutputIntent".to_vec()));
                    d.set("S", Object::Name(b"GTS_PDFA1".to_vec()));
                    d.set("OutputConditionIdentifier", text("sRGB IEC61966-2.1"));
                    d.set("Info", text("sRGB IEC61966-2.1"));
                    d.set("DestOutputProfile", Object::Reference(icc));
                    let new = Object::Dictionary(d);
                    let mut list = self
                        .doc
                        .catalog()
                        .ok()
                        .and_then(|c| c.get(b"OutputIntents").ok())
                        .and_then(|o| resolve(&self.doc, o).as_array().ok().cloned())
                        .unwrap_or_default();
                    list.push(new);
                    self.set_root20(root, "OutputIntents", Object::Array(list));
                }
                "title" => {
                    let mut d = self
                        .doc
                        .catalog()
                        .ok()
                        .and_then(|c| c.get(b"ViewerPreferences").ok())
                        .and_then(|o| resolve(&self.doc, o).as_dict().ok().cloned())
                        .unwrap_or_default();
                    d.set("DisplayDocTitle", Object::Boolean(true));
                    self.set_root20(root, "ViewerPreferences", Object::Dictionary(d));
                }
                _ => {
                    for id in &tabless {
                        self.touch(*id);
                        if let Ok(d) = self.doc.get_dictionary_mut(*id) {
                            d.set("Tabs", Object::Name(b"S".to_vec()));
                        }
                    }
                }
            }
        }
        self.commit();
        Ok(todo)
    }

    fn set_root20(&mut self, root: ObjectId, key: &str, v: Object) {
        self.touch(root);
        if let Ok(c) = self.doc.get_dictionary_mut(root) {
            c.set(key, v);
        }
    }

    /// Metadata that says what the information dictionary says (ISO 16684-1).
    pub(crate) fn new_xmp20(&self) -> String {
        let i = self.doc_info();
        let esc = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        let mut body = String::new();
        let mut put = |s: String| body.push_str(&s);
        if !i.title.trim().is_empty() {
            put(format!(
                "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:title>\n",
                esc(&i.title)
            ));
        }
        if !i.author.trim().is_empty() {
            put(format!(
                "<dc:creator><rdf:Seq><rdf:li>{}</rdf:li></rdf:Seq></dc:creator>\n",
                esc(&i.author)
            ));
        }
        if !i.subject.trim().is_empty() {
            put(format!(
                "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></dc:description>\n",
                esc(&i.subject)
            ));
        }
        for (v, tag) in [
            (&i.keywords, "pdf:Keywords"),
            (&i.producer, "pdf:Producer"),
            (&i.creator, "xmp:CreatorTool"),
        ] {
            if !v.trim().is_empty() {
                put(format!("<{tag}>{}</{tag}>\n", esc(v)));
            }
        }
        format!(
            "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n\
             <x:xmpmeta xmlns:x=\"adobe:ns:meta/\">\n\
             <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n\
             <rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
             xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" \
             xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\">\n{body}</rdf:Description>\n\
             </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>"
        )
    }
}

/// The list, or one line saying that nothing was found.
fn none_or(l: Vec<Finding>, key: &'static str) -> Vec<Finding> {
    if l.is_empty() {
        vec![absent(key)]
    } else {
        l
    }
}
