//! Save a copy as PDF/A-2b or -3b (round 24). Only what can be done without changing what the
//! pages show is done: metadata from the document's properties, an sRGB output intent, a file
//! identifier, fonts that are not embedded when a free face with the same widths is at hand,
//! comments that did not print. Everything else is named and nothing is written. The claim
//! (`pdfaid:part`) goes in last, and only when the finished file passes every check here; that
//! is this program's own check and no certificate. Sources: ISO 19005-2 / -3 §6,
//! ISO 32000-1 §9.6–§9.9 (fonts), §12.5 (annotations), §14.11.5 (output intents).
use crate::check18::{found, joined};
use crate::font::{base_name, Font};
use crate::lexer::Lexer;
use crate::{encoding, inherited, page_content, resolve};
use crate::{Finding, PdfDocument, Profile, SaveOptions, Verdict};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet, HashSet};

type Doc = crate::store::Document;

/// Outcome of [`PdfDocument::save_pdfa24`].
#[derive(Debug, Default)]
pub struct Archive24 {
    /// The file, when nothing stands in the way.
    pub bytes: Option<Vec<u8>>,
    /// What was checked; the failed ones stop the conversion.
    pub findings: Vec<Finding>,
    /// What was changed in the copy: name and details.
    pub done: Vec<(&'static str, String)>,
}

/// Content operators of ISO 32000-1 Annex A; others are not allowed even inside `BX … EX`.
const OPERATORS: &str = " b B b* B* BDC BI BMC BT BX c cm CS cs d d0 d1 Do DP EMC ET EX f F f* \
     G g gs h i j J K k l m M MP n q Q re RG rg ri s S SC sc SCN scn sh T* Tc Td TD Tf Tj TJ TL \
     Tm Tr Ts Tw Tz v w W W* y ' \" ";
const INTENTS: [&[u8]; 4] = [
    b"RelativeColorimetric",
    b"AbsoluteColorimetric",
    b"Perceptual",
    b"Saturation",
];
const BLENDS: &str = " Normal Compatible Multiply Screen Overlay Darken Lighten ColorDodge \
     ColorBurn HardLight SoftLight Difference Exclusion Hue Saturation Color Luminosity ";
/// Annotation types of ISO 32000-1 that part 2 allows (§6.3.1).
const ANNOTS: &str = " Text Link FreeText Line Square Circle Polygon PolyLine Highlight \
     Underline Squiggly StrikeOut Stamp Caret Ink Popup FileAttachment Widget PrinterMark \
     TrapNet Watermark Redact ";

fn has(list: &str, name: &[u8]) -> bool {
    let n = String::from_utf8_lossy(name);
    !n.is_empty() && !n.contains(' ') && list.contains(&format!(" {n} "))
}

fn is(d: &Dictionary, key: &[u8], name: &[u8]) -> bool {
    d.get(key).and_then(Object::as_name).ok() == Some(name)
}

fn dict<'a>(doc: &'a Doc, d: &'a Dictionary, key: &[u8]) -> Option<&'a Dictionary> {
    d.get(key).ok().and_then(|o| resolve(doc, o).as_dict().ok())
}

fn yes(doc: &Doc, d: &Dictionary, key: &[u8]) -> bool {
    matches!(
        d.get(key).map(|o| resolve(doc, o)),
        Ok(Object::Boolean(true))
    )
}

/// What the pages draw with: fonts and the codes shown in each, and features not allowed.
struct Scan<'a> {
    doc: &'a Doc,
    page: usize,
    fonts: BTreeMap<ObjectId, (BTreeSet<Vec<u8>>, BTreeSet<usize>)>,
    wrong: BTreeMap<String, BTreeSet<usize>>,
    seen: HashSet<(ObjectId, Option<ObjectId>)>,
}

impl<'a> Scan<'a> {
    fn bad(&mut self, what: impl Into<String>) {
        self.wrong.entry(what.into()).or_default().insert(self.page);
    }

    fn sub(&self, res: Option<&'a Dictionary>, kind: &[u8], name: &[u8]) -> Option<&'a Object> {
        dict(self.doc, res?, kind)?.get(name).ok()
    }

    fn font(&mut self, o: Option<&Object>) -> Option<ObjectId> {
        match o {
            Some(Object::Reference(id)) => {
                self.fonts.entry(*id).or_default().1.insert(self.page);
                Some(*id)
            }
            // Fonts are nearly always objects of their own; others are not examined.
            Some(_) => {
                self.bad("Font");
                None
            }
            None => None,
        }
    }

    fn image(&mut self, d: &Dictionary) {
        for k in [&b"Alternates"[..], b"OPI"] {
            if d.has(k) {
                self.bad(String::from_utf8_lossy(k));
            }
        }
        if yes(self.doc, d, b"Interpolate") || yes(self.doc, d, b"I") {
            self.bad("Interpolate");
        }
        if let Ok(n) = d.get(b"Intent").and_then(Object::as_name) {
            if !INTENTS.contains(&n) {
                self.bad("Intent");
            }
        }
        let f = d.get(b"Filter").or_else(|_| d.get(b"F"));
        let names: Vec<&[u8]> = match f.map(|f| resolve(self.doc, f)) {
            Ok(Object::Name(n)) => vec![n],
            Ok(Object::Array(a)) => a.iter().filter_map(|n| n.as_name().ok()).collect(),
            _ => Vec::new(),
        };
        // The conditions on JPEG 2000 data (§6.2.8.3) are not read here.
        for n in names {
            if matches!(n, b"JPXDecode" | b"Crypt" | b"LZW") {
                self.bad(String::from_utf8_lossy(n));
            }
        }
    }

    fn form(
        &mut self,
        o: &'a Object,
        res: Option<&'a Dictionary>,
        font: Option<ObjectId>,
        depth: usize,
    ) {
        if o.as_reference()
            .is_ok_and(|id| !self.seen.insert((id, font)))
        {
            return;
        }
        let Object::Stream(s) = resolve(self.doc, o) else {
            return;
        };
        for k in [&b"OPI"[..], b"PS", b"Ref"] {
            if s.dict.has(k) {
                self.bad(String::from_utf8_lossy(k));
            }
        }
        if is(&s.dict, b"Subtype2", b"PS") {
            self.bad("PS");
        }
        let own = dict(self.doc, &s.dict, b"Resources");
        match crate::filters::stream_bytes(self.doc, s) {
            Ok(b) => self.content(&b, own.or(res), font, depth + 1),
            Err(_) => self.bad("Filter"),
        }
    }

    #[allow(clippy::too_many_lines)]
    fn content(
        &mut self,
        content: &[u8],
        res: Option<&'a Dictionary>,
        mut font: Option<ObjectId>,
        depth: usize,
    ) {
        if depth > 24 {
            self.bad("Do");
            return;
        }
        let mut kept = Vec::new();
        for op in Lexer::new(content) {
            if !has(OPERATORS, &op.name) {
                self.bad(String::from_utf8_lossy(&op.name));
                continue;
            }
            let name = op.args.last().and_then(|o| o.as_name().ok());
            match op.name.as_slice() {
                b"q" => {
                    kept.push(font);
                    // §6.1.13: at most 28 levels.
                    if kept.len() > 28 {
                        self.bad("q");
                    }
                }
                b"Q" => font = kept.pop().unwrap_or(font),
                b"Tf" => {
                    if let Some(Object::Name(n)) = op.args.first() {
                        let o = self.sub(res, b"Font", n);
                        if o.is_none() {
                            self.bad("Tf");
                        }
                        font = self.font(o);
                    }
                }
                b"Tj" | b"TJ" | b"'" | b"\"" => {
                    let mut list = Vec::new();
                    for a in &op.args {
                        match a {
                            Object::String(s, _) => list.push(s.clone()),
                            Object::Array(l) => {
                                list.extend(l.iter().filter_map(|o| match o {
                                    Object::String(s, _) => Some(s.clone()),
                                    _ => None,
                                }));
                            }
                            _ => {}
                        }
                    }
                    if let Some(f) = font.and_then(|f| self.fonts.get_mut(&f)) {
                        f.0.extend(list);
                    }
                }
                b"ri" if name.is_some_and(|n| !INTENTS.contains(&n)) => self.bad("ri"),
                b"gs" => {
                    let d = name.and_then(|n| self.sub(res, b"ExtGState", n));
                    if let Some(d) = d.and_then(|o| resolve(self.doc, o).as_dict().ok()) {
                        font = self.state(d, res, font, depth);
                    }
                }
                b"scn" | b"SCN" => {
                    let o = name.and_then(|n| self.sub(res, b"Pattern", n));
                    if let Some(o) = o {
                        self.form(o, res, None, depth);
                    }
                }
                b"BI" => {
                    if let Some(Object::Dictionary(d)) = op.args.first() {
                        self.image(d);
                    }
                }
                b"Do" => {
                    let Some(o) = name.and_then(|n| self.sub(res, b"XObject", n)) else {
                        continue;
                    };
                    let Object::Stream(s) = resolve(self.doc, o) else {
                        continue;
                    };
                    if is(&s.dict, b"Subtype", b"Form") {
                        self.form(o, res, font, depth);
                    } else if is(&s.dict, b"Subtype", b"Image") {
                        self.image(&s.dict);
                        for k in [&b"SMask"[..], b"Mask"] {
                            if let Ok(Object::Stream(m)) =
                                s.dict.get(k).map(|o| resolve(self.doc, o))
                            {
                                self.image(&m.dict);
                            }
                        }
                    } else {
                        self.bad("PS");
                    }
                }
                _ => {}
            }
        }
    }

    /// A graphics state dictionary (§8.4.5): what it sets that is not allowed, and its font.
    fn state(
        &mut self,
        d: &'a Dictionary,
        res: Option<&'a Dictionary>,
        font: Option<ObjectId>,
        depth: usize,
    ) -> Option<ObjectId> {
        if d.has(b"TR") {
            self.bad("TR");
        }
        if d.has(b"TR2") && !is(d, b"TR2", b"Default") {
            self.bad("TR2");
        }
        for k in [&b"HTP"[..], b"HTO"] {
            if d.has(k) {
                self.bad(String::from_utf8_lossy(k));
            }
        }
        if let Some(h) = dict(self.doc, d, b"HT") {
            let kind = h.get(b"HalftoneType").and_then(Object::as_i64);
            if !matches!(kind, Ok(1 | 5)) || h.has(b"HalftoneName") {
                self.bad("HT");
            }
        }
        let modes = match d.get(b"BM").map(|o| resolve(self.doc, o)) {
            Ok(Object::Name(n)) => vec![n.as_slice()],
            Ok(Object::Array(a)) => a.iter().filter_map(|o| o.as_name().ok()).collect(),
            _ => Vec::new(),
        };
        if modes.iter().any(|m| !has(BLENDS, m)) {
            self.bad("BM");
        }
        if let Some(g) = dict(self.doc, d, b"SMask").and_then(|m| m.get(b"G").ok()) {
            self.form(g, res, None, depth);
        }
        match d.get(b"Font").map(|o| resolve(self.doc, o)) {
            Ok(Object::Array(a)) => self.font(a.first()),
            _ => font,
        }
    }
}

/// The free face with the widths of the font `base` names: Helvetica / Arial, Times (New
/// Roman) and Courier (New) in their four styles, nothing else.
fn free_face(base: &str) -> Option<usize> {
    let b: String = base
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | ','))
        .collect();
    let rest = [
        "TimesNewRoman",
        "Times",
        "Helvetica",
        "Arial",
        "CourierNew",
        "Courier",
    ]
    .iter()
    .find_map(|f| b.strip_prefix(f))?;
    let mut left = rest.to_owned();
    for w in [
        "BoldItalic",
        "BoldOblique",
        "Bold",
        "Italic",
        "Oblique",
        "Regular",
        "Roman",
        "PSMT",
        "PS",
        "MT",
    ] {
        left = left.replace(w, "");
    }
    left.is_empty().then(|| crate::fallback::face_for(base))
}

const FACES: [&str; 3] = ["Tinos", "LiberationSans", "LiberationMono"];

/// `D:20260102030405+07'00'` (§7.9.4) as ISO 8601.
fn iso_date(s: &str) -> Option<String> {
    let s = s.trim().trim_start_matches("D:");
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if n < 4 || n % 2 != 0 || n > 14 {
        return None;
    }
    let part = |i: usize, or: &str| s[..n].get(i..i + 2).unwrap_or(or).to_owned();
    let zone: Vec<&str> = s[n..].split('\'').collect();
    let z = match zone.first().copied().unwrap_or("") {
        "" | "Z" | "Z00" => "Z".to_owned(),
        z if z.len() == 3 && z.starts_with(['+', '-']) => {
            let m = zone
                .get(1)
                .copied()
                .filter(|m| m.len() == 2)
                .unwrap_or("00");
            format!("{z}:{m}")
        }
        _ => return None,
    };
    let (month, day) = (part(4, "01"), part(6, "01"));
    let (h, m, sec) = (part(8, "00"), part(10, "00"), part(12, "00"));
    Some(format!("{}-{month}-{day}T{h}:{m}:{sec}{z}", &s[..4]))
}

impl PdfDocument {
    /// Convert a copy to PDF/A-2b (or -3b) and write it when it passes; `srgb`: the profile of
    /// the output intent. The open document does not change.
    ///
    /// # Errors
    /// When the document cannot be written at all (a password protects it).
    pub fn save_pdfa24(&self, part: Profile, srgb: &[u8]) -> Result<Archive24, String> {
        let mut out = Archive24::default();
        if let Some(s) = self.security_info() {
            // Taking the protection away is for the user to decide.
            out.findings = vec![found("encryption", false, s.algorithm, Vec::new())];
            return Ok(out);
        }
        let opts = SaveOptions {
            object_streams: false,
            ..SaveOptions::default()
        };
        let write = |d: &Self| {
            crate::edit::write_document(d.clean_doc(), opts, true)?
                .0
                .into_vec()
        };
        let open = |b: Vec<u8>| Self::open(b, crate::standard_fonts());
        let mut c = open(write(self)?)?;
        out.done = c.prepare24(part, srgb)?;
        c = open(write(&c)?)?;
        out.findings = c.archive_check24(part, false);
        if out.findings.iter().any(|f| f.verdict == Verdict::Fail) {
            return Ok(out);
        }
        // The claim, then every check once more on the bytes the user gets.
        c.begin("pdfa");
        c.set_metadata24(Some(if part == Profile::PdfA3 { 3 } else { 2 }))?;
        c.commit();
        let bytes = write(&c)?;
        out.findings = open(bytes.clone())?.archive_check24(part, true);
        if out.findings.iter().all(|f| f.verdict != Verdict::Fail) {
            out.bytes = Some(bytes);
        }
        Ok(out)
    }

    /// The changes that keep what the pages show.
    fn prepare24(
        &mut self,
        part: Profile,
        srgb: &[u8],
    ) -> Result<Vec<(&'static str, String)>, String> {
        let mut done = Vec::new();
        self.begin("pdfa");
        let fonts = self.embed_free24();
        if !fonts.is_empty() {
            done.push(("fonts", joined(&fonts)));
        }
        let old = self.xmp18().is_some();
        self.set_metadata24(None)?;
        done.push((if old { "metadataNew" } else { "metadata" }, String::new()));
        let mut plain = 0;
        let root = self.catalog_id12()?;
        for (id, change) in self.small_fixes24(root) {
            self.touch(id);
            let Some(o) = self.doc.objects.get_mut(&id) else {
                continue;
            };
            let d = match o {
                Object::Dictionary(d) => d,
                Object::Stream(s) => &mut s.dict,
                _ => continue,
            };
            match change {
                Fix::Drop(k) => {
                    d.remove(k);
                    plain += usize::from(k == b"Metadata");
                }
                Fix::Print => {
                    let f = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                    d.set("F", Object::Integer(f | 4));
                    if !done.iter().any(|x| x.0 == "print") {
                        done.push(("print", String::new()));
                    }
                }
                Fix::Identity => d.set("CIDToGIDMap", Object::Name(b"Identity".to_vec())),
            }
        }
        if plain > 0 {
            done.push(("partMetadata", plain.to_string()));
        }
        if part == Profile::PdfA3 && self.relate_files24(root) {
            done.push(("files", String::new()));
        }
        self.commit();
        for k in self.repair20(part, srgb)? {
            done.push((k, String::new()));
        }
        Ok(done)
    }

    fn small_fixes24(&self, root: ObjectId) -> Vec<(ObjectId, Fix)> {
        let mut out = Vec::new();
        for (id, o) in &self.doc.objects {
            let d = match o {
                Object::Dictionary(d) => d,
                Object::Stream(s) => &s.dict,
                _ => continue,
            };
            // Metadata of single parts may use schemas nothing describes (§6.6.2.3).
            if *id != root && d.has(b"Metadata") {
                out.push((*id, Fix::Drop(b"Metadata")));
            }
            if is(d, b"Type", b"FontDescriptor") {
                // Optional lists of the glyphs in a subset, often incomplete (§6.2.11.4.2).
                for k in [&b"CIDSet"[..], b"CharSet"] {
                    if d.has(k) {
                        out.push((*id, Fix::Drop(k)));
                    }
                }
            }
            // The default said in words (ISO 32000-1 Table 117).
            if is(d, b"Subtype", b"CIDFontType2") && !d.has(b"CIDToGIDMap") {
                out.push((*id, Fix::Identity));
            }
        }
        for i in 0..self.pages.len() {
            let Ok(p) = self.doc.get_dictionary(self.pages[i].id) else {
                continue;
            };
            let Some(Object::Array(a)) = p.get(b"Annots").ok().map(|o| resolve(&self.doc, o))
            else {
                continue;
            };
            for id in a.iter().filter_map(|o| o.as_reference().ok()) {
                let Ok(d) = self.doc.get_dictionary(id) else {
                    continue;
                };
                let f = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                // Shown, not hidden, but left out when printed (§6.3.2).
                if f & 4 == 0 && f & (1 | 2 | 32) == 0 && !is(d, b"Subtype", b"Popup") {
                    out.push((id, Fix::Print));
                }
            }
        }
        out
    }

    /// Part 3: each attached file gets its relation to the document, `Unspecified` when
    /// nothing says more (ISO 19005-3 §6.8). True when there are any.
    fn relate_files24(&mut self, root: ObjectId) -> bool {
        let specs: Vec<(ObjectId, Vec<ObjectId>)> = self
            .doc
            .objects
            .iter()
            .filter_map(|(id, o)| {
                let ef = dict(&self.doc, o.as_dict().ok()?, b"EF")?;
                let files = ef.iter().filter_map(|(_, o)| o.as_reference().ok());
                Some((*id, files.collect()))
            })
            .collect();
        let mut list = Vec::new();
        for (id, files) in &specs {
            self.touch(*id);
            if let Ok(d) = self.doc.get_dictionary_mut(*id) {
                if !d.has(b"AFRelationship") {
                    d.set("AFRelationship", Object::Name(b"Unspecified".to_vec()));
                }
                for (k, other) in [("F", "UF"), ("UF", "F")] {
                    let v = d.get(other.as_bytes()).cloned();
                    if let (false, Ok(v)) = (d.has(k.as_bytes()), v) {
                        d.set(k, v);
                    }
                }
            }
            for f in files {
                self.touch(*f);
                if let Some(Object::Stream(s)) = self.doc.objects.get_mut(f) {
                    if !s.dict.has(b"Subtype") {
                        let kind = b"application/octet-stream".to_vec();
                        s.dict.set("Subtype", Object::Name(kind));
                    }
                }
            }
            list.push(Object::Reference(*id));
        }
        if list.is_empty() {
            return false;
        }
        self.touch(root);
        if let Ok(c) = self.doc.get_dictionary_mut(root) {
            c.set("AF", Object::Array(list));
        }
        true
    }

    /// Replace the metadata by what the document's properties say; with `part` the claim.
    fn set_metadata24(&mut self, part: Option<u8>) -> Result<(), String> {
        let root = self.catalog_id12()?;
        let mut x = self.new_xmp20();
        let info = self
            .doc
            .trailer_ref()
            .get(b"Info")
            .ok()
            .and_then(|o| resolve(&self.doc, o).as_dict().ok());
        let mut more = String::new();
        for (key, tag) in [
            (&b"CreationDate"[..], "xmp:CreateDate"),
            (b"ModDate", "xmp:ModifyDate"),
        ] {
            let v = info.and_then(|d| d.get(key).ok());
            if let Some(Object::String(s, _)) = v.map(|o| resolve(&self.doc, o)) {
                if let Some(d) = iso_date(&crate::text_string(s)) {
                    more.push_str(&format!("<{tag}>{d}</{tag}>\n"));
                }
            }
        }
        if let Some(p) = part {
            more.push_str(&format!(
                "<pdfaid:part>{p}</pdfaid:part>\n<pdfaid:conformance>B</pdfaid:conformance>\n"
            ));
            x = x.replacen(
                "xmlns:dc=",
                "xmlns:pdfaid=\"http://www.aiim.org/pdfa/ns/id/\" xmlns:dc=",
                1,
            );
        }
        // XML 1.0 §2.2 has no control characters.
        let x: String = x
            .replacen(
                "</rdf:Description>",
                &format!("{more}</rdf:Description>"),
                1,
            )
            .chars()
            .map(|c| if c < ' ' && c != '\n' { ' ' } else { c })
            .collect();
        let mut d = Dictionary::new();
        d.set("Type", Object::Name(b"Metadata".to_vec()));
        d.set("Subtype", Object::Name(b"XML".to_vec()));
        let id = self.add(Object::Stream(
            Stream::new(d, x.into_bytes()).with_compression(false),
        ));
        self.touch(root);
        let c = self
            .doc
            .get_dictionary_mut(root)
            .map_err(|e| e.to_string())?;
        c.set("Metadata", Object::Reference(id));
        Ok(())
    }

    fn scan24(&self) -> Scan<'_> {
        let doc = &self.doc;
        let mut s = Scan {
            doc,
            page: 0,
            fonts: BTreeMap::new(),
            wrong: BTreeMap::new(),
            seen: HashSet::new(),
        };
        for (i, info) in self.pages.iter().enumerate() {
            s.page = i;
            // A form drawn on several pages is reported on each.
            s.seen.clear();
            let Ok(page) = doc.get_dictionary(info.id) else {
                continue;
            };
            let res = inherited(doc, page, b"Resources").and_then(|r| r.as_dict().ok());
            s.content(&page_content(doc, page), res, None, 0);
            for a in self.annot_dicts18(i) {
                let n = dict(doc, a, b"AP").and_then(|d| d.get(b"N").ok());
                match n.map(|n| (n, resolve(doc, n))) {
                    Some((n, Object::Stream(_))) => s.form(n, None, None, 0),
                    Some((_, Object::Dictionary(d))) => {
                        for (_, o) in d {
                            s.form(o, None, None, 0);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Glyphs of Type 3 fonts are content too (§9.6.5).
        for (id, (_, pages)) in s.fonts.clone() {
            let Ok(d) = doc.get_dictionary(id) else {
                continue;
            };
            if is(d, b"Subtype", b"Type3") {
                s.page = pages.first().copied().unwrap_or(0);
                let res = dict(doc, d, b"Resources");
                for (_, o) in dict(doc, d, b"CharProcs").into_iter().flatten() {
                    s.form(o, res, None, 1);
                }
            }
        }
        s
    }

    /// Embed the free faces for simple fonts without a program; the names replaced.
    fn embed_free24(&mut self) -> BTreeSet<String> {
        let mut todo = Vec::new();
        for (id, (texts, _)) in self.scan24().fonts {
            let Ok(d) = self.doc.get_dictionary(id) else {
                continue;
            };
            let simple = is(d, b"Subtype", b"Type1") || is(d, b"Subtype", b"TrueType");
            if !simple || self.program24(d).is_some() {
                continue;
            }
            let used: BTreeSet<u8> = texts.into_iter().flatten().collect();
            if let Some(x) = self.free_font24(d, &used) {
                todo.push((id, x));
            }
        }
        let mut names = BTreeSet::new();
        for (id, (mut font, mut fd, file, old)) in todo {
            let mut l = Dictionary::new();
            l.set("Length1", file.len() as i64);
            let file = self.add(Object::Stream(Stream::new(l, file)));
            fd.set("FontFile2", Object::Reference(file));
            let fd = self.add(Object::Dictionary(fd));
            font.set("FontDescriptor", Object::Reference(fd));
            self.touch(id);
            self.doc.objects.insert(id, Object::Dictionary(font));
            names.insert(old);
        }
        names
    }

    /// The font dictionary, descriptor and program that stand for `d`, and "old → new".
    fn free_font24(
        &self,
        d: &Dictionary,
        used: &BTreeSet<u8>,
    ) -> Option<(Dictionary, Dictionary, Vec<u8>, String)> {
        let old = String::from_utf8_lossy(d.get(b"BaseFont").and_then(Object::as_name).ok()?)
            .into_owned();
        let index = free_face(base_name(&old))?;
        let data = crate::fallback::face_data(index)?;
        let face = ttf_parser::Face::parse(data, 0).ok()?;
        let em = f32::from(face.units_per_em().max(16));
        let k = |v: f32| Object::Integer((v * 1000.0 / em).round() as i64);
        let font = Font::load(&self.doc, d, &mut crate::standard_fonts());
        let win = encoding::win_ansi();
        let (mut keep, mut widths, mut diff) = (BTreeSet::new(), Vec::new(), Vec::new());
        let mut last = usize::MAX;
        for code in 0..=255_u8 {
            let name = font.glyph_name(u32::from(code));
            let g = name
                .and_then(encoding::unicode)
                .and_then(|t| t.chars().next())
                .and_then(|c| face.glyph_index(c));
            let w = g.and_then(|g| face.glyph_hor_advance(g)).map(f32::from);
            if used.contains(&code) {
                // Each character shown needs its glyph, as wide as the file says.
                let w = w? * 1000.0 / em;
                if (font.width(u32::from(code)) - w).abs() > 1.0 {
                    return None;
                }
            }
            widths.push(k(w.unwrap_or(0.0)));
            let Some(g) = g else { continue };
            keep.insert(g.0);
            let at = usize::from(code);
            if name != Some(win[at]) {
                if last == usize::MAX || last + 1 != at {
                    diff.push(Object::Integer(i64::from(code)));
                }
                diff.push(Object::Name(name?.as_bytes().to_vec()));
                last = at;
            }
        }
        let file = crate::font_subset::subset_truetype(data, &keep)?;
        let style = ["", "-Bold", "-Italic", "-BoldItalic"][index % 4];
        let family = FACES[(index / 4).min(2)];
        let new = format!("{family}{style}");
        // A subset tag (§9.6.4) from the glyphs kept.
        let mut h = keep.iter().fold(index as u64 + 7, |h, g| {
            h.wrapping_mul(1_099_511_628_211) ^ u64::from(*g)
        });
        let tag: String = (0..6)
            .map(|_| {
                h = h.rotate_left(9).wrapping_mul(31);
                char::from(b'A' + (h % 26) as u8)
            })
            .collect();
        let base = Object::Name(format!("{tag}+{new}").into_bytes());
        let mut fd = Dictionary::new();
        fd.set("Type", Object::Name(b"FontDescriptor".to_vec()));
        fd.set("FontName", base.clone());
        let italic = index % 4 >= 2;
        fd.set(
            "Flags",
            [34, 32, 33][(index / 4).min(2)] + if italic { 64 } else { 0 },
        );
        let bb = face.global_bounding_box();
        let bb = [bb.x_min, bb.y_min, bb.x_max, bb.y_max];
        fd.set("FontBBox", bb.map(|v| k(f32::from(v))).to_vec());
        fd.set("ItalicAngle", if italic { -12 } else { 0 });
        fd.set("Ascent", k(f32::from(face.ascender())));
        fd.set("Descent", k(f32::from(face.descender())));
        let cap = face.capital_height().unwrap_or(face.ascender());
        fd.set("CapHeight", k(f32::from(cap)));
        fd.set("StemV", if index % 2 == 1 { 140 } else { 80 });
        let mut f = d.clone();
        f.set("Type", Object::Name(b"Font".to_vec()));
        f.set("Subtype", Object::Name(b"TrueType".to_vec()));
        f.set("BaseFont", base);
        f.set("FirstChar", 0);
        f.set("LastChar", 255);
        f.set("Widths", widths);
        let win = Object::Name(b"WinAnsiEncoding".to_vec());
        f.set(
            "Encoding",
            if diff.is_empty() {
                win
            } else {
                let mut e = Dictionary::new();
                e.set("Type", Object::Name(b"Encoding".to_vec()));
                e.set("BaseEncoding", win);
                e.set("Differences", diff);
                Object::Dictionary(e)
            },
        );
        Some((f, fd, file, format!("{} → {new}", base_name(&old))))
    }

    /// The embedded program of the font `d`: key and stream.
    fn program24<'a>(&'a self, d: &'a Dictionary) -> Option<(&'static [u8], &'a Stream)> {
        let below = d
            .get(b"DescendantFonts")
            .ok()
            .and_then(|o| resolve(&self.doc, o).as_array().ok())
            .and_then(|a| resolve(&self.doc, a.first()?).as_dict().ok());
        let fd = dict(&self.doc, below.unwrap_or(d), b"FontDescriptor")?;
        [&b"FontFile"[..], b"FontFile2", b"FontFile3"]
            .into_iter()
            .find_map(|k| match resolve(&self.doc, fd.get(k).ok()?) {
                Object::Stream(s) => Some((k, s)),
                _ => None,
            })
    }

    /// What is wrong with the fonts used, by font (§6.2.11).
    fn font_faults24(&self, scan: &Scan<'_>) -> (BTreeSet<String>, BTreeSet<usize>) {
        let (mut names, mut pages) = (BTreeSet::new(), BTreeSet::new());
        let mut fonts = crate::standard_fonts();
        for (id, (texts, at)) in &scan.fonts {
            let Ok(d) = self.doc.get_dictionary(*id) else {
                continue;
            };
            if is(d, b"Subtype", b"Type3") || texts.is_empty() {
                continue;
            }
            // Fonts without a program are named by `embedded`.
            let Some((key, program)) = self.program24(d) else {
                continue;
            };
            if let Some(why) = self.font_fault24(d, key, program, texts, &mut fonts) {
                let n = d.get(b"BaseFont").and_then(Object::as_name).unwrap_or(b"?");
                let n = String::from_utf8_lossy(n);
                names.insert(format!("{} ({why})", base_name(&n)));
                pages.extend(at);
            }
        }
        (names, pages)
    }

    fn font_fault24(
        &self,
        d: &Dictionary,
        key: &[u8],
        program: &Stream,
        texts: &BTreeSet<Vec<u8>>,
        fonts: &mut bo_text::FontManager,
    ) -> Option<&'static str> {
        let doc = &self.doc;
        if key == b"FontFile3"
            && ![&b"Type1C"[..], b"CIDFontType0C", b"OpenType"]
                .iter()
                .any(|s| is(&program.dict, b"Subtype", s))
        {
            return Some("Subtype");
        }
        let encoding = d.get(b"Encoding").ok().map(|o| resolve(doc, o));
        if is(d, b"Subtype", b"Type0") {
            // The CIDs of the other predefined CMaps are not known here (§9.7.5.2).
            let own = matches!(encoding, Some(Object::Stream(_)));
            let named = matches!(encoding, Some(Object::Name(n)) if n.starts_with(b"Identity-"));
            if !own && !named {
                return Some("CMap");
            }
        } else if is(d, b"Subtype", b"TrueType") {
            let bytes = crate::filters::stream_bytes(doc, program).ok()?;
            let Ok(face) = ttf_parser::Face::parse(&bytes, 0) else {
                return Some("FontFile2");
            };
            let tables: Vec<(ttf_parser::PlatformId, u16)> = face
                .tables()
                .cmap
                .into_iter()
                .flat_map(|c| c.subtables)
                .map(|s| (s.platform_id, s.encoding_id))
                .collect();
            let flags = dict(doc, d, b"FontDescriptor")
                .and_then(|f| f.get(b"Flags").ok())
                .and_then(|o| resolve(doc, o).as_i64().ok())
                .unwrap_or(0);
            if flags & 4 != 0 {
                let symbol = tables.contains(&(ttf_parser::PlatformId::Windows, 0));
                if encoding.is_some() || !(symbol || tables.len() == 1) {
                    return Some("Encoding");
                }
            } else {
                let base = match encoding {
                    Some(Object::Name(n)) => Some(n.as_slice()),
                    Some(Object::Dictionary(e)) => {
                        e.get(b"BaseEncoding").and_then(Object::as_name).ok()
                    }
                    _ => None,
                };
                let known = matches!(base, Some(b"WinAnsiEncoding" | b"MacRomanEncoding"));
                let unicode = tables.contains(&(ttf_parser::PlatformId::Windows, 1));
                let changed =
                    matches!(encoding, Some(Object::Dictionary(e)) if e.has(b"Differences"));
                if !known || tables.is_empty() || (changed && !unicode) {
                    return Some("Encoding");
                }
            }
        }
        let font = Font::load(doc, d, fonts);
        let mut codes = HashSet::new();
        for t in texts {
            codes.extend(font.codes(t).into_iter().map(|c| c.0));
        }
        for code in codes {
            match font.program_advance(code) {
                Err(why) => return Some(why),
                Ok(_) if font.vertical => {}
                Ok(w) if (w - font.width(code)).abs() > 1.0 => return Some("Widths"),
                Ok(_) => {}
            }
        }
        None
    }

    /// Everything looked at. With `claimed` the file has to name its part as well.
    fn archive_check24(&self, part: Profile, claimed: bool) -> Vec<Finding> {
        let on = 0..self.pages.len();
        let mut out = self.preflight18(part, &on);
        if !claimed {
            out.retain(|f| f.key != "claim");
        }
        for f in &mut out {
            // Files go along in part 3 only; part 2 wants each to be PDF/A itself.
            if f.key == "attachments" && f.verdict == Verdict::Look {
                f.verdict = if part == Profile::PdfA3 {
                    Verdict::Pass
                } else {
                    Verdict::Fail
                };
            }
        }
        let list = |s: BTreeSet<usize>| s.into_iter().collect::<Vec<_>>();
        let scan = self.scan24();
        let (names, pages) = self.font_faults24(&scan);
        out.push(found(
            "aFonts",
            names.is_empty(),
            joined(&names),
            list(pages),
        ));
        let what: BTreeSet<String> = scan.wrong.keys().cloned().collect();
        let pages: BTreeSet<usize> = scan.wrong.values().flatten().copied().collect();
        out.push(found(
            "aContent",
            what.is_empty(),
            joined(&what),
            list(pages),
        ));
        let (what, pages) = self.annot_faults24();
        out.push(found(
            "aAnnots",
            what.is_empty(),
            joined(&what),
            list(pages),
        ));
        let what = self.intent_faults24();
        out.push(found("aIntent", what.is_empty(), joined(&what), Vec::new()));
        let what = self.catalog_faults24();
        out.push(found(
            "aDocument",
            what.is_empty(),
            joined(&what),
            Vec::new(),
        ));
        out
    }

    /// Annotation types, appearances and actions not allowed (§6.3, §6.4).
    fn annot_faults24(&self) -> (BTreeSet<String>, BTreeSet<usize>) {
        let doc = &self.doc;
        let (mut what, mut pages) = (BTreeSet::new(), BTreeSet::new());
        for i in 0..self.pages.len() {
            for d in self.annot_dicts18(i) {
                let kind = d.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"?");
                let name = String::from_utf8_lossy(kind);
                let mut bad = |s: String| {
                    what.insert(s);
                    pages.insert(i);
                };
                if !has(ANNOTS, kind) {
                    bad(name.to_string());
                    continue;
                }
                if d.has(b"AA") || (kind == b"Widget" && d.has(b"A")) {
                    bad(format!("{name} /AA"));
                }
                if matches!(kind, b"Popup" | b"Link") {
                    continue;
                }
                let r: Vec<f32> = d
                    .get(b"Rect")
                    .ok()
                    .and_then(|o| resolve(doc, o).as_array().ok())
                    .map(|a| a.iter().filter_map(|o| o.as_float().ok()).collect())
                    .unwrap_or_default();
                let Some(ap) = dict(doc, d, b"AP") else {
                    // Without an area there is nothing to draw.
                    let empty = r.len() == 4
                        && (r[0] - r[2]).abs() < f32::EPSILON
                        && (r[1] - r[3]).abs() < f32::EPSILON;
                    if !empty {
                        bad(format!("{name} /AP"));
                    }
                    continue;
                };
                let button = d
                    .get(b"FT")
                    .or_else(|_| dict(doc, d, b"Parent").map_or(d, |p| p).get(b"FT"))
                    .and_then(Object::as_name)
                    .is_ok_and(|n| n == b"Btn");
                let ok = match ap.get(b"N").map(|n| resolve(doc, n)) {
                    Ok(Object::Stream(_)) => true,
                    Ok(Object::Dictionary(_)) => kind == b"Widget" && button,
                    _ => false,
                };
                if !ok || ap.has(b"D") || ap.has(b"R") {
                    bad(format!("{name} /AP"));
                }
            }
        }
        (what, pages)
    }

    /// Profiles that do not fit the colours they stand for (§6.2.2, §6.2.4).
    fn intent_faults24(&self) -> BTreeSet<String> {
        let doc = &self.doc;
        // Channels an ICC profile speaks of, `None` when it is damaged or too new.
        let channels = |s: &Stream| -> Option<i64> {
            let b = crate::filters::stream_bytes(doc, s).ok()?;
            if b.len() < 128 || b.get(36..40)? != b"acsp" || b[8] > 4 {
                return None;
            }
            let n = match b.get(16..20)? {
                b"GRAY" => 1,
                b"RGB " | b"Lab " => 3,
                b"CMYK" => 4,
                _ => return None,
            };
            (s.dict.get(b"N").and_then(Object::as_i64).ok() == Some(n)).then_some(n)
        };
        let mut out = BTreeSet::new();
        for o in self.doc.objects.values() {
            let Object::Array(a) = o else { continue };
            if a.first().and_then(|n| n.as_name().ok()) == Some(b"ICCBased") {
                let ok = matches!(a.get(1).map(|s| resolve(doc, s)),
                    Some(Object::Stream(s)) if channels(s).is_some());
                if !ok {
                    out.insert("ICCBased".to_owned());
                }
            }
        }
        let families = self.colours20(&(0..self.pages.len())).families;
        let mut profiles = BTreeSet::new();
        let mut n = None;
        for d in doc
            .catalog()
            .ok()
            .and_then(|c| c.get(b"OutputIntents").ok())
            .and_then(|o| resolve(doc, o).as_array().ok())
            .into_iter()
            .flatten()
            .filter_map(|o| resolve(doc, o).as_dict().ok())
        {
            match d.get(b"DestOutputProfile") {
                Ok(p) => {
                    profiles.insert(p.as_reference().ok());
                    n = match resolve(doc, p) {
                        Object::Stream(s) => channels(s),
                        _ => None,
                    };
                    if n.is_none() {
                        out.insert("DestOutputProfile".to_owned());
                    }
                }
                Err(_) if is(d, b"S", b"GTS_PDFA1") => {
                    out.insert("DestOutputProfile".to_owned());
                }
                Err(_) => {}
            }
        }
        if profiles.len() > 1 {
            out.insert("OutputIntents".to_owned());
        }
        for (space, want) in [("DeviceRGB", 3), ("DeviceCMYK", 4)] {
            if families.contains_key(space) && n != Some(want) {
                out.insert(space.to_owned());
            }
        }
        out
    }

    /// Signatures, scripts at document level, XFA, layers without what part 2 wants.
    fn catalog_faults24(&self) -> BTreeSet<String> {
        let doc = &self.doc;
        let mut out = BTreeSet::new();
        let Ok(c) = doc.catalog() else {
            out.insert("Root".to_owned());
            return out;
        };
        let mut bad = |s: &str| {
            out.insert(s.to_owned());
        };
        for k in ["AA", "NeedsRendering", "Requirements", "Perms"] {
            if c.has(k.as_bytes()) {
                bad(k);
            }
        }
        if let Some(n) = dict(doc, c, b"Names") {
            for k in ["AlternatePresentations", "JavaScript"] {
                if n.has(k.as_bytes()) {
                    bad(k);
                }
            }
        }
        if let Some(f) = dict(doc, c, b"AcroForm") {
            if f.has(b"XFA") {
                bad("XFA");
            }
            if yes(doc, f, b"NeedAppearances") {
                bad("NeedAppearances");
            }
        }
        for p in &self.pages {
            let d = doc.get_dictionary(p.id);
            for k in ["AA", "PresSteps"] {
                if d.as_ref().is_ok_and(|d| d.has(k.as_bytes())) {
                    bad(k);
                }
            }
        }
        for o in doc.objects.values() {
            let Ok(d) = o.as_dict() else { continue };
            // Writing the file again breaks what was signed (§12.8.1).
            if d.has(b"ByteRange") && d.has(b"Contents") {
                bad("Sig");
            }
            if d.has(b"FT") && d.has(b"AA") {
                bad("AA");
            }
            if is(d, b"S", b"GoTo3DView") {
                bad("GoTo3DView");
            }
            if is(d, b"S", b"Named") {
                let n = d.get(b"N").and_then(Object::as_name).unwrap_or(b"");
                if !has(" NextPage PrevPage FirstPage LastPage ", n) {
                    bad("Named");
                }
            }
        }
        if let Some(oc) = dict(doc, c, b"OCProperties") {
            let all: BTreeSet<ObjectId> = oc
                .get(b"OCGs")
                .ok()
                .and_then(|o| resolve(doc, o).as_array().ok())
                .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
                .unwrap_or_default();
            let mut configs: Vec<&Dictionary> = dict(doc, oc, b"D").into_iter().collect();
            if let Ok(Object::Array(a)) = oc.get(b"Configs").map(|o| resolve(doc, o)) {
                configs.extend(a.iter().filter_map(|o| resolve(doc, o).as_dict().ok()));
            }
            let mut names = HashSet::new();
            for d in configs {
                let name = match d.get(b"Name").map(|o| resolve(doc, o)) {
                    Ok(Object::String(s, _)) => s.clone(),
                    _ => Vec::new(),
                };
                let mut listed = BTreeSet::new();
                if let Ok(o) = d.get(b"Order") {
                    refs(doc, o, 0, &mut listed);
                    if !all.is_subset(&listed) {
                        bad("OCProperties /Order");
                    }
                }
                if name.is_empty() || !names.insert(name) {
                    bad("OCProperties /Name");
                }
                if d.has(b"AS") {
                    bad("OCProperties /AS");
                }
            }
        }
        out
    }
}

/// Layers named in an `/Order` array and the arrays inside it.
fn refs(doc: &Doc, o: &Object, depth: usize, out: &mut BTreeSet<ObjectId>) {
    if let Ok(id) = o.as_reference() {
        out.insert(id);
    }
    if let (true, Object::Array(a)) = (depth < 20, resolve(doc, o)) {
        for x in a {
            refs(doc, x, depth + 1, out);
        }
    }
}

/// A small change to one object.
#[derive(Clone, Copy)]
enum Fix {
    Drop(&'static [u8]),
    Print,
    Identity,
}

#[cfg(test)]
#[path = "pdfa24_tests.rs"]
mod tests;
