//! PAdES baseline B-B / B-T PDF signatures (ETSI EN 319 142-1) — and B-LT
//! validation data in the DSS ([`add_dss`], [`read_dss`]) — written as an
//! incremental update (ISO 32000-1 §7.5.6) so earlier revisions — and
//! earlier signatures — stay byte-identical.
//!
//! Supported input: PDFs with classic cross-reference tables (ISO 32000-1
//! §7.5.4), which is what `bo-pdf` produces. Files that use cross-reference
//! streams are rejected with [`SignError::Unsupported`].

use crate::cms_sig::{verify_hashed, PreparedCms, VerifiedSigner};
use crate::pdf_bytes::{ahead, digest, find_all, find_last, Joined, Upto};
use crate::timestamp::{self, TimestampClient};
use crate::{HashAlg, Result, SignError, Signer};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::ops::Range;
use std::time::{SystemTime, UNIX_EPOCH};

pub use crate::pdf_bytes::PdfBytes;

/// Visible metadata of a signature (ISO 32000-1 §12.8.1, Table 252).
#[derive(Debug, Clone)]
pub struct SignOptions {
    /// `/Name`: signer name shown by viewers.
    pub name: Option<String>,
    /// `/Reason`: why the document was signed.
    pub reason: Option<String>,
    /// `/Location`: where it was signed.
    pub location: Option<String>,
    /// `/M`: signing time.
    pub time: SystemTime,
    /// Hex digits reserved for `/Contents` (CMS DER is half of that).
    pub reserve_hex: usize,
    /// PDF only: sign the empty signature field of this fully qualified name instead of adding
    /// one; the appearance goes into the field's own rectangle.
    pub field: Option<String>,
    /// PDF only: a certification signature (ISO 32000-1 §12.8.2.2 DocMDP) allowing 1 = no
    /// changes, 2 = filling in forms and signing, 3 = also comments. First signature only.
    pub certify: Option<u8>,
    /// PDF only: lock the document with this signature (ISO 32000-2 §12.7.5.5 Table 236
    /// `/SigFieldLock`, §12.8.2.4 FieldMDP): every field is fixed and nothing may change.
    pub lock: bool,
    /// OOXML only: the signature signs this signature line.
    pub signature_line: Option<crate::ooxml::SignatureLineSigning>,
}

impl Default for SignOptions {
    fn default() -> Self {
        Self {
            name: None,
            reason: None,
            location: None,
            time: SystemTime::now(),
            reserve_hex: 32_768,
            field: None,
            certify: None,
            lock: false,
            signature_line: None,
        }
    }
}

// ---------------------------------------------------------------- parsing

fn is_ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'\x0c' | b'\0')
}

fn is_delim(b: u8) -> bool {
    matches!(
        b,
        b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%'
    )
}

fn skip_ws(d: &[u8], mut i: usize) -> usize {
    while i < d.len() {
        if is_ws(d[i]) {
            i += 1;
        } else if d[i] == b'%' {
            while i < d.len() && d[i] != b'\n' && d[i] != b'\r' {
                i += 1;
            }
        } else {
            break;
        }
    }
    i
}

fn malformed(what: &str) -> SignError {
    SignError::Malformed(format!("PDF: {what}"))
}

/// Returns the end offset (exclusive) of the PDF object starting at `i`
/// (ISO 32000-1 §7.3). Indirect references `n g R` count as one value.
fn value_end(d: &[u8], i: usize, depth: usize) -> Result<usize> {
    if depth > 64 {
        return Err(malformed("nesting too deep"));
    }
    let i = skip_ws(d, i);
    let b = *d.get(i).ok_or_else(|| malformed("unexpected end"))?;
    match b {
        b'<' if d.get(i + 1) == Some(&b'<') => {
            let mut j = i + 2;
            loop {
                j = skip_ws(d, j);
                if d.get(j..j + 2) == Some(b">>") {
                    return Ok(j + 2);
                }
                j = value_end(d, j, depth + 1)?;
            }
        }
        b'<' => d[i..]
            .iter()
            .position(|&c| c == b'>')
            .map(|p| i + p + 1)
            .ok_or_else(|| malformed("unterminated hex string")),
        b'[' => {
            let mut j = i + 1;
            loop {
                j = skip_ws(d, j);
                if d.get(j) == Some(&b']') {
                    return Ok(j + 1);
                }
                j = value_end(d, j, depth + 1)?;
            }
        }
        b'(' => {
            let mut level = 0usize;
            let mut j = i;
            while j < d.len() {
                match d[j] {
                    b'\\' => j += 1,
                    b'(' => level += 1,
                    b')' => {
                        level -= 1;
                        if level == 0 {
                            return Ok(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            Err(malformed("unterminated string"))
        }
        b'/' => {
            let mut j = i + 1;
            while j < d.len() && !is_ws(d[j]) && !is_delim(d[j]) {
                j += 1;
            }
            Ok(j)
        }
        _ => {
            let token_end = |k: usize| {
                let mut k = k;
                while k < d.len() && !is_ws(d[k]) && !is_delim(d[k]) {
                    k += 1;
                }
                k
            };
            let e1 = token_end(i);
            if e1 == i {
                return Err(malformed("unexpected delimiter"));
            }
            // `n g R` reference?
            let s2 = skip_ws(d, e1);
            let e2 = token_end(s2);
            let s3 = skip_ws(d, e2);
            if d[i..e1].iter().all(u8::is_ascii_digit)
                && e2 > s2
                && d[s2..e2].iter().all(u8::is_ascii_digit)
                && d.get(s3) == Some(&b'R')
                && d.get(s3 + 1).is_none_or(|&c| is_ws(c) || is_delim(c))
            {
                return Ok(s3 + 1);
            }
            Ok(e1)
        }
    }
}

/// Top-level entries of a dictionary `<<…>>` as `(key, value text)`.
fn dict_entries(d: &[u8]) -> Result<Vec<(String, String)>> {
    let i = skip_ws(d, 0);
    if d.get(i..i + 2) != Some(b"<<") {
        return Err(malformed("expected dictionary"));
    }
    let mut j = i + 2;
    let mut out = Vec::new();
    loop {
        j = skip_ws(d, j);
        if d.get(j..j + 2) == Some(b">>") {
            return Ok(out);
        }
        if d.get(j) != Some(&b'/') {
            return Err(malformed("expected name key"));
        }
        let ke = value_end(d, j, 1)?;
        let vs = skip_ws(d, ke);
        let ve = value_end(d, vs, 1)?;
        out.push((
            String::from_utf8_lossy(&d[j + 1..ke]).into_owned(),
            String::from_utf8_lossy(&d[vs..ve]).into_owned(),
        ));
        j = ve;
    }
}

fn dict_get<'a>(entries: &'a [(String, String)], key: &str) -> Option<&'a str> {
    entries
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn dict_to_string(entries: &[(String, String)]) -> String {
    let mut s = String::from("<<");
    for (k, v) in entries {
        let _ = write!(s, " /{k} {v}");
    }
    s.push_str(" >>");
    s
}

fn dict_set(entries: &mut Vec<(String, String)>, key: &str, value: String) {
    if let Some(e) = entries.iter_mut().find(|(k, _)| k == key) {
        e.1 = value;
    } else {
        entries.push((key.to_owned(), value));
    }
}

fn parse_ref(v: &str) -> Option<(u32, u16)> {
    let mut it = v.split_ascii_whitespace();
    let n = it.next()?.parse().ok()?;
    let g = it.next()?.parse().ok()?;
    (it.next()? == "R" && it.next().is_none()).then_some((n, g))
}

/// Trailer and entries (object number → offset, generation) of a section.
type XrefSection = (Vec<(String, String)>, Vec<(u32, (usize, u16))>);

/// A value that ends at `e` of the piece `d` ends there in the file too.
fn whole(d: &[u8], e: usize, last: bool) -> Result<()> {
    if last || e + 32 <= d.len() {
        return Ok(());
    }
    Err(malformed("cut off"))
}

struct PdfFile<'a> {
    data: &'a dyn PdfBytes,
    /// object number → (offset, generation), latest revision wins.
    offsets: BTreeMap<u32, (usize, u16)>,
    trailer: Vec<(String, String)>,
    startxref: usize,
}

impl<'a> PdfFile<'a> {
    fn parse(data: &'a dyn PdfBytes) -> Result<Self> {
        let sx =
            find_last(data, data.size(), b"startxref")?.ok_or_else(|| malformed("no startxref"))?;
        let startxref: usize = ahead(data, sx + 9, |d, last| {
            let s = skip_ws(d, 0);
            let e = value_end(d, s, 0)?;
            whole(d, e, last)?;
            std::str::from_utf8(&d[s..e])
                .ok()
                .and_then(|t| t.parse().ok())
                .ok_or_else(|| malformed("bad startxref"))
        })?;
        let mut offsets = BTreeMap::new();
        let mut trailer = None;
        let mut next = Some(startxref);
        let mut guard = 0;
        while let Some(pos) = next {
            guard += 1;
            if guard > 256 {
                return Err(malformed("xref /Prev loop"));
            }
            let (t, section) = Self::xref_section(data, pos)?;
            for (n, v) in section {
                offsets.entry(n).or_insert(v);
            }
            next = dict_get(&t, "Prev").and_then(|p| p.parse().ok());
            if trailer.is_none() {
                trailer = Some(t);
            }
        }
        Ok(Self {
            data,
            offsets,
            trailer: trailer.ok_or_else(|| malformed("no trailer"))?,
            startxref,
        })
    }

    /// Parses one classic xref section + its trailer dictionary.
    fn xref_section(d: &dyn PdfBytes, pos: usize) -> Result<XrefSection> {
        let classic = ahead(d, pos, |d, last| {
            let i = skip_ws(d, 0);
            match d.get(i..i + 4) {
                Some(w) => Ok(w == b"xref"),
                None if last => Ok(false),
                None => Err(malformed("xref")),
            }
        })?;
        if !classic {
            return Err(SignError::Unsupported(
                "cross-reference streams (ISO 32000-1 §7.5.8) are not supported".into(),
            ));
        }
        ahead(d, pos, |d, _| Self::xref_entries(d))
    }

    /// The section `d` starts with.
    fn xref_entries(d: &[u8]) -> Result<XrefSection> {
        let mut i = skip_ws(d, 0);
        i += 4;
        let mut entries = Vec::new();
        let read_int = |i: usize| -> Result<(usize, usize)> {
            let s = skip_ws(d, i);
            let mut e = s;
            while e < d.len() && d[e].is_ascii_digit() {
                e += 1;
            }
            let v = std::str::from_utf8(&d[s..e])
                .ok()
                .and_then(|t| t.parse().ok())
                .ok_or_else(|| malformed("bad xref number"))?;
            Ok((v, e))
        };
        loop {
            i = skip_ws(d, i);
            if d.get(i..i + 7) == Some(b"trailer") {
                let t = dict_entries(&d[i + 7..])?;
                return Ok((t, entries));
            }
            let (first, e) = read_int(i)?;
            let (count, e) = read_int(e)?;
            i = e;
            for k in 0..count {
                let (off, e) = read_int(i)?;
                let (gen, e) = read_int(e)?;
                let s = skip_ws(d, e);
                let kind = *d.get(s).ok_or_else(|| malformed("xref entry"))?;
                i = s + 1;
                if kind == b'n' {
                    let n = u32::try_from(first + k).map_err(|_| malformed("object number"))?;
                    let g = u16::try_from(gen).map_err(|_| malformed("generation"))?;
                    entries.push((n, (off, g)));
                }
            }
        }
    }

    /// Text of the object body (`n g obj <body> endobj`).
    fn object(&self, num: u32) -> Result<Vec<u8>> {
        ahead(self.data, self.offset(num)?, |d, last| {
            let r = Self::body(d, last)?;
            Ok(d[r].to_vec())
        })
    }

    fn offset(&self, num: u32) -> Result<usize> {
        let at = self.offsets.get(&num);
        at.map(|o| o.0).ok_or_else(|| malformed("missing object"))
    }

    /// Where the body of the object `d` starts with is.
    fn body(d: &[u8], last: bool) -> Result<Range<usize>> {
        let head = d
            .windows(3)
            .position(|w| w == b"obj")
            .ok_or_else(|| malformed("object header"))?;
        let s = skip_ws(d, head + 3);
        let e = value_end(d, s, 0)?;
        whole(d, e, last)?;
        Ok(s..e)
    }

    fn object_dict(&self, num: u32) -> Result<Vec<(String, String)>> {
        dict_entries(&self.object(num)?)
    }

    fn size(&self) -> Result<u32> {
        dict_get(&self.trailer, "Size")
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| malformed("trailer /Size"))
    }

    /// The unsigned signature field `name` (`a.b.c`, §12.7.3.2) of the form: its object and,
    /// when the widget is an object of its own, that one.
    fn empty_signature_field(
        &self,
        catalog: &[(String, String)],
        name: &str,
    ) -> Result<(u32, Option<u32>)> {
        let missing = || malformed("no empty signature field of this name");
        let acro = match dict_get(catalog, "AcroForm") {
            Some(v) => match parse_ref(v) {
                Some((n, _)) => self.object_dict(n)?,
                None => dict_entries(v.as_bytes())?,
            },
            None => return Err(missing()),
        };
        let mut open: Vec<(u32, String, bool)> = self
            .ref_list(dict_get(&acro, "Fields").ok_or_else(missing)?)?
            .into_iter()
            .map(|n| (n, String::new(), false))
            .collect();
        let mut seen = std::collections::BTreeSet::new();
        while let Some((n, prefix, sig)) = open.pop() {
            if !seen.insert(n) {
                continue;
            }
            let Ok(d) = self.object_dict(n) else {
                continue;
            };
            let full = match dict_get(&d, "T").map(string_value) {
                Some(t) if prefix.is_empty() => t,
                Some(t) => format!("{prefix}.{t}"),
                None => prefix,
            };
            // /FT is inherited (§12.7.3.1).
            let sig = dict_get(&d, "FT").map_or(sig, |v| v.trim() == "/Sig");
            let kids = match dict_get(&d, "Kids") {
                Some(k) => self.ref_list(k)?,
                None => Vec::new(),
            };
            if sig && full == name && dict_get(&d, "V").is_none() {
                if dict_get(&d, "Rect").is_some() {
                    return Ok((n, None));
                }
                if let Some(k) = kids.first() {
                    return Ok((n, Some(*k)));
                }
            }
            open.extend(kids.into_iter().map(|k| (k, full.clone(), sig)));
        }
        Err(missing())
    }

    /// Page `index` of the page tree under `pages` (§7.7.3.2), counting leaves in order.
    fn nth_page(&self, pages: u32, index: usize) -> Result<u32> {
        let mut node = pages;
        let mut skip = index;
        'down: for _ in 0..64 {
            let dict = self.object_dict(node)?;
            if dict_get(&dict, "Type") == Some("/Page") {
                return Ok(node);
            }
            let kids = dict_get(&dict, "Kids").ok_or_else(|| malformed("/Kids"))?;
            let inner = kids.trim().trim_start_matches('[').trim_end_matches(']');
            let b = inner.as_bytes();
            let mut i = skip_ws(b, 0);
            while i < b.len() {
                let end = value_end(b, i, 0)?;
                let kid = parse_ref(inner[i..end].trim())
                    .ok_or_else(|| malformed("page ref"))?
                    .0;
                let kd = self.object_dict(kid)?;
                let count = if dict_get(&kd, "Type") == Some("/Page") {
                    1
                } else {
                    dict_get(&kd, "Count")
                        .and_then(|c| c.trim().parse::<usize>().ok())
                        .unwrap_or(0)
                };
                if skip < count {
                    node = kid;
                    continue 'down;
                }
                skip -= count;
                i = skip_ws(b, end);
            }
            return Err(malformed("page index"));
        }
        Err(malformed("page tree too deep"))
    }

    fn first_page(&self, pages: u32) -> Result<u32> {
        let mut node = pages;
        for _ in 0..64 {
            let dict = self.object_dict(node)?;
            if dict_get(&dict, "Type") == Some("/Page") {
                return Ok(node);
            }
            let kids = dict_get(&dict, "Kids").ok_or_else(|| malformed("/Kids"))?;
            let inner = kids.trim().trim_start_matches('[').trim_end_matches(']');
            let first = value_end(inner.as_bytes(), 0, 0)?;
            node = parse_ref(inner[..first].trim())
                .ok_or_else(|| malformed("page ref"))?
                .0;
        }
        Err(malformed("page tree too deep"))
    }
}

// ---------------------------------------------------------------- writing

/// A number for a PDF operand (at most four decimals).
fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.to_owned()
    }
}

/// PDF text string (ISO 32000-1 §7.9.2.2): PDFDocEncoding-safe ASCII
/// literal, otherwise UTF-16BE with BOM as a hex string.
fn text_string(s: &str) -> String {
    if s.bytes().all(|b| (0x20..0x7f).contains(&b)) {
        let mut out = String::from("(");
        for c in s.chars() {
            if matches!(c, '(' | ')' | '\\') {
                out.push('\\');
            }
            out.push(c);
        }
        out.push(')');
        out
    } else {
        let mut out = String::from("<FEFF");
        for u in s.encode_utf16() {
            let _ = write!(out, "{u:04X}");
        }
        out.push('>');
        out
    }
}

/// UTC civil time `(year, month, day, hour, minute, second)` of a Unix time
/// (H. Hinnant's days-to-civil algorithm, public domain).
pub(crate) fn civil_from_unix(secs: u64) -> (i64, i64, i64, u64, u64, u64) {
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rem / 3600, (rem % 3600) / 60, rem % 60)
}

/// `D:YYYYMMDDHHmmSSZ` (ISO 32000-1 §7.9.4), UTC.
fn pdf_date(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (y, mo, d, h, mi, s) = civil_from_unix(secs);
    format!("D:{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z")
}

const BYTE_RANGE_PLACEHOLDER: &str = "[0 0000000000 0000000000 0000000000]";

/// Visible appearance of a PDF signature: the widget's page and rectangle and the stream
/// that draws it (ISO 32000-1 §12.7.4.5 signature fields, §12.5.5 appearance streams).
#[derive(Debug, Clone, Default)]
pub struct VisibleSignature {
    /// Page index (0 = first).
    pub page: usize,
    /// Rectangle in the page's default user space: left, bottom, right, top.
    pub rect: [f32; 4],
    /// Content stream (ASCII operators) drawing the appearance in form space
    /// `0 0 width height`.
    pub content: Vec<u8>,
    /// Picture the content draws as `/Im1 Do`: width, height and 8-bit RGB samples
    /// compressed with zlib (`FlateDecode`).
    pub image: Option<(u32, u32, Vec<u8>)>,
    /// Other pages that show the same (page, rectangle). A signature field has one widget only
    /// (ISO 32000-1 §12.7.4.5), so these are read-only stamps the signature covers.
    pub also: Vec<(usize, [f32; 4])>,
}

/// Adds a PAdES B-B signature (invisible signature field on page 1).
pub fn sign_pdf(pdf: &[u8], signer: &dyn Signer, opts: &SignOptions) -> Result<Vec<u8>> {
    sign_pdf_with(pdf, signer, opts, None)
}

/// Adds a PAdES signature; with a time-stamp authority the CMS gets a
/// signature-time-stamp (baseline B-T, ETSI EN 319 142-1 §6.3).
pub fn sign_pdf_with(
    pdf: &[u8],
    signer: &dyn Signer,
    opts: &SignOptions,
    tsa: Option<&dyn TimestampClient>,
) -> Result<Vec<u8>> {
    sign_with(pdf, signer, opts, tsa, None)
}

fn sign_with(
    pdf: &[u8],
    signer: &dyn Signer,
    opts: &SignOptions,
    tsa: Option<&dyn TimestampClient>,
    visible: Option<&VisibleSignature>,
) -> Result<Vec<u8>> {
    let tail = sign_pdf_parts(&pdf, signer, opts, tsa, visible)?;
    let mut out = Vec::with_capacity(pdf.len() + tail.len());
    out.extend_from_slice(pdf);
    out.extend_from_slice(&tail);
    Ok(out)
}

/// Signs a file that is read in pieces; what is to be appended to it.
pub fn sign_pdf_parts(
    pdf: &dyn PdfBytes,
    signer: &dyn Signer,
    opts: &SignOptions,
    tsa: Option<&dyn TimestampClient>,
    visible: Option<&VisibleSignature>,
) -> Result<Vec<u8>> {
    let cert = signer.certificate_der();
    let prepared = prepare_with(pdf, cert, &signer.chain_der(), opts, visible)?;
    let signature = signer.sign_sha256(&prepared.digest()?)?;
    let token = match tsa {
        Some(client) => Some(timestamp::timestamp(
            client,
            &signature,
            timestamp::fresh_nonce(&signature),
        )?),
        None => None,
    };
    prepared.finish(&signature, token.as_deref())
}

/// Adds a PAdES signature shown on a page (`visible`), with a signature time-stamp when a
/// time-stamp authority is given (baseline B-T).
pub fn sign_pdf_visible(
    pdf: &[u8],
    signer: &dyn Signer,
    opts: &SignOptions,
    tsa: Option<&dyn TimestampClient>,
    visible: &VisibleSignature,
) -> Result<Vec<u8>> {
    sign_with(pdf, signer, opts, tsa, Some(visible))
}

/// A PDF with its signature dictionary written and `/Contents` reserved,
/// waiting for the signature value (two-phase signing, e.g. in the browser).
pub struct PreparedPdf {
    /// The file, or only what is appended to it.
    out: Vec<u8>,
    contents_start: usize,
    reserve_hex: usize,
    cms: PreparedCms,
}

impl PreparedPdf {
    /// SHA-256 digest to sign (PKCS#1 v1.5) — the CMS signed attributes.
    pub fn digest(&self) -> Result<[u8; 32]> {
        self.cms.digest()
    }

    /// Embeds the CMS built from `signature` (and an optional RFC 3161
    /// token over it, see [`timestamp::TimestampRequest`]) into `/Contents`.
    pub fn finish(self, signature: &[u8], timestamp_token: Option<&[u8]>) -> Result<Vec<u8>> {
        let mut out = self.out;
        let cms = self.cms.assemble(signature, timestamp_token)?;
        let hex: String = cms.iter().fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02X}");
            s
        });
        if hex.len() > self.reserve_hex {
            return Err(SignError::Unsupported(format!(
                "signature needs {} hex digits, only {} reserved",
                hex.len(),
                self.reserve_hex
            )));
        }
        out[self.contents_start + 1..self.contents_start + 1 + hex.len()]
            .copy_from_slice(hex.as_bytes());
        Ok(out)
    }
}

/// Writes the incremental update with an empty `/Contents` placeholder for
/// a signature by `cert_der` (plus `chain` intermediates).
pub fn prepare_pdf(
    pdf: &[u8],
    cert_der: &[u8],
    chain: &[Vec<u8>],
    opts: &SignOptions,
) -> Result<PreparedPdf> {
    prepare_whole(pdf, cert_der, chain, opts, None)
}

/// [`prepare_pdf`] with the signature shown on a page.
pub fn prepare_pdf_visible(
    pdf: &[u8],
    cert_der: &[u8],
    chain: &[Vec<u8>],
    opts: &SignOptions,
    visible: &VisibleSignature,
) -> Result<PreparedPdf> {
    prepare_whole(pdf, cert_der, chain, opts, Some(visible))
}

fn prepare_whole(
    pdf: &[u8],
    cert_der: &[u8],
    chain: &[Vec<u8>],
    opts: &SignOptions,
    visible: Option<&VisibleSignature>,
) -> Result<PreparedPdf> {
    let mut p = prepare_with(&pdf, cert_der, chain, opts, visible)?;
    p.out.splice(0..0, pdf.iter().copied());
    p.contents_start += pdf.len();
    Ok(p)
}

fn prepare_with(
    pdf: &dyn PdfBytes,
    cert_der: &[u8],
    chain: &[Vec<u8>],
    opts: &SignOptions,
    visible: Option<&VisibleSignature>,
) -> Result<PreparedPdf> {
    // Signature dictionary (§12.8.1, Table 252; PAdES: SubFilter ETSI.CAdES.detached).
    let mut head = format!(
        "<< /Type /Sig /Filter /Adobe.PPKLite /SubFilter /ETSI.CAdES.detached /ByteRange {BYTE_RANGE_PLACEHOLDER} /M {}",
        text_string(&pdf_date(opts.time))
    );
    for (k, v) in [
        ("Name", &opts.name),
        ("Reason", &opts.reason),
        ("Location", &opts.location),
    ] {
        if let Some(v) = v {
            let _ = write!(head, " /{k} {}", text_string(v));
        }
    }
    let mut transforms = Vec::new();
    if let Some(p) = opts.certify {
        if !find_all(pdf, b"/ByteRange")?.is_empty() {
            return Err(SignError::Unsupported(
                "a signed document cannot be certified: certification is its first signature"
                    .into(),
            ));
        }
        // Signature reference dictionary (§12.8.1, Tables 253 and 254).
        transforms.push(format!(
            "<< /Type /SigRef /TransformMethod /DocMDP /TransformParams << /Type /TransformParams /P {} /V /1.2 >> >>",
            p.clamp(1, 3)
        ));
    }
    if opts.lock {
        // §12.8.2.4: FieldMDP over every field; `/Data` is the catalog (Table 253).
        let file = PdfFile::parse(pdf)?;
        let root = dict_get(&file.trailer, "Root").ok_or_else(|| malformed("trailer /Root"))?;
        transforms.push(format!(
            "<< /Type /SigRef /TransformMethod /FieldMDP /Data {root} /TransformParams << /Type /TransformParams /Action /All /V /1.2 >> >>"
        ));
    }
    if !transforms.is_empty() {
        let _ = write!(head, " /Reference [{}]", transforms.join(" "));
    }
    let update = prepare_field(
        pdf,
        head,
        opts.reserve_hex,
        visible,
        (opts.field.as_deref(), opts.certify.is_some(), opts.lock),
    )?;
    let hash = update.hash(pdf)?;
    let cms = PreparedCms::detached(&hash, cert_der, chain)?;
    Ok(PreparedPdf {
        out: update.out,
        contents_start: update.contents_start,
        reserve_hex: opts.reserve_hex,
        cms,
    })
}

/// Adds an invisible signature field whose value dictionary starts with
/// `sig_head` (must contain the `/ByteRange` placeholder) and ends with a
/// `/Contents` of `reserve_hex` zero digits (ISO 32000-1 §12.8.1); returns what
/// to append.
fn prepare_field(
    pdf: &dyn PdfBytes,
    sig_head: String,
    reserve_hex: usize,
    visible: Option<&VisibleSignature>,
    (field, certify, lock): (Option<&str>, bool, bool),
) -> Result<Update> {
    let file = PdfFile::parse(pdf)?;
    if dict_get(&file.trailer, "Encrypt").is_some() {
        // The new strings and streams would have to be encrypted (§7.6.1).
        return Err(SignError::Unsupported("the document is encrypted".into()));
    }
    let root = dict_get(&file.trailer, "Root")
        .and_then(parse_ref)
        .ok_or_else(|| malformed("trailer /Root"))?
        .0;
    let mut catalog = file.object_dict(root)?;
    let pages = dict_get(&catalog, "Pages")
        .and_then(parse_ref)
        .ok_or_else(|| malformed("catalog /Pages"))?
        .0;
    let page = match visible {
        Some(v) => file.nth_page(pages, v.page)?,
        None => file.first_page(pages)?,
    };
    let mut page_dict = file.object_dict(page)?;
    let existing = match field {
        Some(name) => Some(file.empty_signature_field(&catalog, name)?),
        None => None,
    };

    let size = file.size()?;
    let sig_num = size;
    let widget_num = size + 1;
    let mut next_num = size + 2;
    let mut new_objects: Vec<(u32, String)> = Vec::new();

    // Signature field + widget (ISO 32000-1 §12.7.4.5, §12.5.6.19); F 132 = Print|Locked.
    let field_count = count_sig_fields(&file, &catalog);
    let (rect, ap) = match visible {
        Some(v) => {
            // Appearance: a form XObject (§8.10) with the picture as `/Im1`.
            let [x0, y0, x1, y1] = v.rect;
            let (w, h) = ((x1 - x0).abs(), (y1 - y0).abs());
            let mut res = String::new();
            if let Some((iw, ih, data)) = &v.image {
                let n = next_num;
                next_num += 1;
                let hex: String = data.iter().fold(String::new(), |mut s, b| {
                    let _ = write!(s, "{b:02X}");
                    s
                });
                new_objects.push((
                    n,
                    format!(
                        "<< /Type /XObject /Subtype /Image /Width {iw} /Height {ih} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter [/ASCIIHexDecode /FlateDecode] /Length {} >>\nstream\n{hex}>\nendstream",
                        hex.len() + 1
                    ),
                ));
                res = format!("/XObject << /Im1 {n} 0 R >>");
            }
            let content = String::from_utf8_lossy(&v.content);
            let n = next_num;
            next_num += 1;
            new_objects.push((
                n,
                format!(
                    "<< /Type /XObject /Subtype /Form /BBox [0 0 {} {}] /Resources << {res} >> /Length {} >>\nstream\n{content}\nendstream",
                    num(w),
                    num(h),
                    content.len()
                ),
            ));
            (
                format!(
                    "[{} {} {} {}]",
                    num(x0.min(x1)),
                    num(y0.min(y1)),
                    num(x0.max(x1)),
                    num(y0.max(y1))
                ),
                format!(" /AP << /N {n} 0 R >>"),
            )
        }
        None => ("[0 0 0 0]".to_owned(), String::new()),
    };
    let ap_ref = ap.trim_start_matches(" /AP ").to_owned();
    let widget = format!(
        "<< /Type /Annot /Subtype /Widget /FT /Sig /F 132 /Rect {rect}{ap} /T {} /V {sig_num} 0 R /P {page} 0 R",
        text_string(&format!("Signature{}", field_count + 1))
    );

    if certify {
        // §12.8.4, Table 258: the permissions dictionary names the certification signature.
        dict_set(
            &mut catalog,
            "Perms",
            format!("<< /DocMDP {sig_num} 0 R >>"),
        );
    }
    // Page /Annots += widget.
    annotate(&file, &mut page_dict, widget_num)?;
    // The same look on other pages.
    let mut dressed = vec![page];
    for (other, r) in visible.map_or(&[][..], |v| &v.also) {
        let other = file.nth_page(pages, *other)?;
        if dressed.contains(&other) {
            continue;
        }
        dressed.push(other);
        let stamp = next_num;
        next_num += 1;
        // F 708 = Print | ReadOnly | Locked | LockedContents (§12.5.3 Table 165).
        new_objects.push((
            stamp,
            format!(
                "<< /Type /Annot /Subtype /Stamp /Name /Signature /F 708 /Rect [{} {} {} {}]{ap} /P {other} 0 R >>",
                num(r[0].min(r[2])),
                num(r[1].min(r[3])),
                num(r[0].max(r[2])),
                num(r[1].max(r[3]))
            ),
        ));
        let mut dict = file.object_dict(other)?;
        annotate(&file, &mut dict, stamp)?;
        new_objects.push((other, dict_to_string(&dict)));
    }
    // §12.7.5.5: the field's lock dictionary, an object of its own.
    let lock_ref = lock.then(|| {
        let n = next_num;
        next_num += 1;
        new_objects.push((n, "<< /Type /SigFieldLock /Action /All /P 1 >>".to_owned()));
        format!("{n} 0 R")
    });

    // Catalog /AcroForm /Fields += widget, /SigFlags 3 (§12.7.2, Table 219).
    let (acro_num, mut acro) = match dict_get(&catalog, "AcroForm") {
        None => (None, Vec::new()),
        Some(v) => match parse_ref(v) {
            Some((n, _)) => (Some(n), file.object_dict(n)?),
            None => (None, dict_entries(v.as_bytes())?),
        },
    };
    let fields = match dict_get(&acro, "Fields") {
        None => String::new(),
        Some(v) => match parse_ref(v) {
            Some((n, _)) => String::from_utf8_lossy(&file.object(n)?).into_owned(),
            None => v.to_owned(),
        },
    };
    if existing.is_none() {
        let inner = fields.trim().trim_start_matches('[').trim_end_matches(']');
        dict_set(&mut acro, "Fields", format!("[{inner} {widget_num} 0 R]"));
    }
    dict_set(&mut acro, "SigFlags", "3".into());
    if let Some(n) = acro_num {
        new_objects.push((n, dict_to_string(&acro)));
    } else {
        let n = next_num;
        next_num += 1;
        new_objects.push((n, dict_to_string(&acro)));
        dict_set(&mut catalog, "AcroForm", format!("{n} 0 R"));
    }
    new_objects.push((root, dict_to_string(&catalog)));
    if let Some((field_num, kid)) = existing {
        // The field takes the value; its widget (often the same object) the look.
        let mut dict = file.object_dict(field_num)?;
        dict_set(&mut dict, "V", format!("{sig_num} 0 R"));
        if let Some(l) = &lock_ref {
            dict_set(&mut dict, "Lock", l.clone());
        }
        let look = |d: &mut Vec<(String, String)>| {
            if visible.is_some() {
                dict_set(d, "AP", ap_ref.clone());
            }
            dict_set(d, "F", "132".into());
        };
        if let Some(k) = kid {
            let mut w = file.object_dict(k)?;
            look(&mut w);
            new_objects.push((k, dict_to_string(&w)));
        } else {
            look(&mut dict);
        }
        new_objects.push((field_num, dict_to_string(&dict)));
    } else {
        new_objects.push((page, dict_to_string(&page_dict)));
        let lock = lock_ref.map_or_else(String::new, |l| format!(" /Lock {l}"));
        new_objects.push((widget_num, format!("{widget}{lock} >>")));
    }

    let mut sig = sig_head;
    sig.push_str(" /Contents <");
    let contents_rel = sig.len() - 1;
    sig.push_str(&"0".repeat(reserve_hex));
    sig.push_str("> >>");
    new_objects.push((sig_num, sig));

    // Assemble the incremental update.
    let base = pdf.size();
    let mut out = Vec::new();
    if *pdf.read(base.saturating_sub(1)..base)? != *b"\n" {
        out.push(b'\n');
    }
    new_objects.sort_by_key(|(n, _)| *n);
    let mut xref_offsets = Vec::new();
    let mut contents_start = 0;
    let mut byte_range_pos = 0;
    for (n, body) in &new_objects {
        let off = out.len();
        let gen = file.offsets.get(n).map_or(0, |&(_, g)| g);
        let header = format!("{n} {gen} obj\n");
        if *n == sig_num {
            contents_start = off + header.len() + contents_rel;
            byte_range_pos = off
                + header.len()
                + body
                    .find(BYTE_RANGE_PLACEHOLDER)
                    .ok_or_else(|| malformed("internal: byte range"))?;
        }
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(body.as_bytes());
        out.extend_from_slice(b"\nendobj\n");
        xref_offsets.push((*n, gen, base + off));
    }
    let xref_pos = base + out.len();
    let mut xref = String::from("xref\n");
    for (n, gen, off) in &xref_offsets {
        let _ = write!(xref, "{n} 1\n{off:010} {gen:05} n\r\n");
    }
    let mut trailer = vec![
        ("Size".to_owned(), next_num.max(size).to_string()),
        ("Root".to_owned(), format!("{root} 0 R")),
        ("Prev".to_owned(), file.startxref.to_string()),
    ];
    for k in ["Info", "ID"] {
        if let Some(v) = dict_get(&file.trailer, k) {
            trailer.push((k.to_owned(), v.to_owned()));
        }
    }
    let _ = write!(
        xref,
        "trailer\n{}\nstartxref\n{xref_pos}\n%%EOF\n",
        dict_to_string(&trailer)
    );
    out.extend_from_slice(xref.as_bytes());

    // Fill /ByteRange, hash everything except /Contents <…>, sign, embed.
    let contents_end = contents_start + reserve_hex + 2;
    let byte_range = format!(
        "[0 {:010} {:010} {:010}]",
        base + contents_start,
        base + contents_end,
        out.len() - contents_end
    );
    out[byte_range_pos..byte_range_pos + byte_range.len()].copy_from_slice(byte_range.as_bytes());
    Ok(Update {
        out,
        contents_start,
        contents_end,
    })
}

/// An incremental update with an empty signature value, to be appended to the file.
struct Update {
    out: Vec<u8>,
    /// `/Contents` with its brackets, within `out`.
    contents_start: usize,
    contents_end: usize,
}

impl Update {
    /// SHA-256 of what the signature covers: `pdf` and the update but for `/Contents`.
    fn hash(&self, pdf: &dyn PdfBytes) -> Result<[u8; 32]> {
        let all = Joined {
            of: pdf,
            and: &self.out,
        };
        let base = pdf.size();
        let ranges = [
            0..base,
            base..base + self.contents_start,
            base + self.contents_end..all.size(),
        ];
        let hash = digest(&all, &ranges, HashAlg::Sha256)?;
        hash.try_into().map_err(|_| malformed("internal: hash"))
    }
}

/// Adds a document time-stamp (PAdES baseline B-LTA, ETSI EN 319 142-1 §6.5;
/// ISO 32000-2 §12.8.5): a `/DocTimeStamp` field whose `/Contents` is an
/// RFC 3161 token (SubFilter `ETSI.RFC3161`) over every byte of the file
/// before it — signatures and DSS included.
pub fn add_document_timestamp(pdf: &[u8], client: &dyn TimestampClient) -> Result<Vec<u8>> {
    let tail = document_timestamp_parts(&pdf, client)?;
    let mut out = pdf.to_vec();
    out.extend_from_slice(&tail);
    Ok(out)
}

/// [`add_document_timestamp`] for a file read piece by piece: what is to be appended to it.
pub fn document_timestamp_parts(
    pdf: &dyn PdfBytes,
    client: &dyn TimestampClient,
) -> Result<Vec<u8>> {
    let reserve_hex = SignOptions::default().reserve_hex;
    let head = format!(
        "<< /Type /DocTimeStamp /Filter /Adobe.PPKLite /SubFilter /ETSI.RFC3161 /ByteRange {BYTE_RANGE_PLACEHOLDER}"
    );
    let update = prepare_field(pdf, head, reserve_hex, None, (None, false, false))?;
    let hash = update.hash(pdf)?;
    let token = timestamp::timestamp_hash(client, &hash, timestamp::fresh_nonce(&hash))?;
    let hex: String = token.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02X}");
        s
    });
    if hex.len() > reserve_hex {
        return Err(SignError::Unsupported(format!(
            "time-stamp token needs {} hex digits, only {reserve_hex} reserved",
            hex.len()
        )));
    }
    let at = update.contents_start + 1;
    let mut out = update.out;
    out[at..at + hex.len()].copy_from_slice(hex.as_bytes());
    Ok(out)
}

/// Characters of a PDF text string token (ISO 32000-1 §7.9.2.2): literal or hexadecimal, in
/// UTF-16BE with a byte order mark or byte per character.
fn string_value(token: &str) -> String {
    let t = token.trim();
    let bytes: Vec<u8> = if let Some(hex) = t.strip_prefix('<').and_then(|h| h.strip_suffix('>')) {
        let digits: Vec<u8> = hex
            .chars()
            .filter_map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
            .collect();
        digits
            .chunks(2)
            .map(|c| c[0] * 16 + c.get(1).copied().unwrap_or(0))
            .collect()
    } else {
        let body = t
            .strip_prefix('(')
            .and_then(|b| b.strip_suffix(')'))
            .unwrap_or(t);
        let mut out = Vec::new();
        let mut it = body.bytes();
        while let Some(b) = it.next() {
            // The escapes a field name can need: `\(`, `\)` and `\\` (§7.3.4.2).
            out.push(if b == b'\\' {
                it.next().unwrap_or(b)
            } else {
                b
            });
        }
        out
    };
    if let Some(u) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = u
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// `pdf` can take a signature as it stands: a classic cross-reference table, not encrypted.
/// Otherwise it has to be written again first (which only an unsigned document may be).
#[must_use]
pub fn can_sign(pdf: &dyn PdfBytes) -> bool {
    PdfFile::parse(pdf).is_ok_and(|f| dict_get(&f.trailer, "Encrypt").is_none())
}

/// Page `/Annots` += annotation `n`.
fn annotate(file: &PdfFile<'_>, page: &mut Vec<(String, String)>, n: u32) -> Result<()> {
    let annots = match dict_get(page, "Annots") {
        None => String::new(),
        Some(v) => match parse_ref(v) {
            Some((n, _)) => String::from_utf8_lossy(&file.object(n)?).into_owned(),
            None => v.to_owned(),
        },
    };
    let inner = annots.trim().trim_start_matches('[').trim_end_matches(']');
    dict_set(page, "Annots", format!("[{inner} {n} 0 R]"));
    Ok(())
}

fn count_sig_fields(file: &PdfFile<'_>, catalog: &[(String, String)]) -> usize {
    let Some(acro) = dict_get(catalog, "AcroForm") else {
        return 0;
    };
    let text = match parse_ref(acro) {
        Some((n, _)) => file
            .object(n)
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .unwrap_or_default(),
        None => acro.to_owned(),
    };
    text.matches(" R").count()
}

/// One verified signature of a PDF.
#[derive(Debug, Clone)]
pub struct PdfSignature {
    /// The verified signer.
    pub signer: VerifiedSigner,
    /// The signature covers the whole file (no later changes).
    pub covers_whole_file: bool,
    /// The later revisions only add long-term validation data (DSS, B-LT).
    pub only_validation_data_after: bool,
    /// End of the bytes the signature covers (its revision): a later document
    /// time-stamp covering it ends further.
    pub covered_end: usize,
    /// A certification signature (DocMDP, ISO 32000-1 §12.8.2.2).
    pub certified: bool,
}

/// Verifies every `/ByteRange` signature in `pdf` (digest + RSA, and the
/// signature time-stamp of B-T signatures; chain validation against the
/// configured root CAs is done with [`crate::trust::validate_chain`]).
pub fn verify_pdf(pdf: &[u8]) -> Result<Vec<PdfSignature>> {
    verified_signatures(&pdf, &byte_range_fields(&pdf)?)
}

/// The signatures of `fields`, checked.
fn verified_signatures(pdf: &dyn PdfBytes, fields: &[ByteRangeField]) -> Result<Vec<PdfSignature>> {
    let mut out = Vec::new();
    for f in fields.iter().filter(|f| !f.doc_timestamp) {
        let whole = f.end == pdf.size();
        out.push(PdfSignature {
            signer: verify_hashed(&f.der, &|alg| digest(pdf, &f.signed, alg))?,
            covers_whole_file: whole,
            only_validation_data_after: !whole && only_validation_data_after(pdf, f.end),
            covered_end: f.end,
            certified: f.certified,
        });
    }
    Ok(out)
}

/// What [`verify_parts`] finds: the signatures and the document time-stamps.
pub(crate) type Verified = (Result<Vec<PdfSignature>>, Result<Vec<DocTimestamp>>);

/// [`verify_pdf`] and [`verify_pdf_timestamps`] of a file read in pieces.
pub(crate) fn verify_parts(pdf: &dyn PdfBytes) -> Result<Verified> {
    let fields = byte_range_fields(pdf)?;
    Ok((
        verified_signatures(pdf, &fields),
        verified_timestamps(pdf, &fields),
    ))
}

/// One verified document time-stamp (PAdES B-LTA, `/DocTimeStamp`).
#[derive(Debug, Clone)]
pub struct DocTimestamp {
    /// The verified token (imprint over the covered bytes).
    pub info: timestamp::TimestampInfo,
    /// The time-stamp covers the whole file.
    pub covers_whole_file: bool,
    /// The later revisions only add validation data or document time-stamps.
    pub only_validation_data_after: bool,
    /// End of the bytes the time-stamp covers.
    pub covered_end: usize,
}

/// Verifies every document time-stamp of `pdf` (ISO 32000-2 §12.8.5: the
/// RFC 3161 token's message imprint is the hash of the `/ByteRange` bytes).
pub fn verify_pdf_timestamps(pdf: &[u8]) -> Result<Vec<DocTimestamp>> {
    verified_timestamps(&pdf, &byte_range_fields(&pdf)?)
}

fn verified_timestamps(pdf: &dyn PdfBytes, fields: &[ByteRangeField]) -> Result<Vec<DocTimestamp>> {
    let mut out = Vec::new();
    for f in fields.iter().filter(|f| f.doc_timestamp) {
        let whole = f.end == pdf.size();
        out.push(DocTimestamp {
            info: timestamp::verify_token_hashed(&f.der, &|alg| digest(pdf, &f.signed, alg))?,
            covers_whole_file: whole,
            only_validation_data_after: !whole && only_validation_data_after(pdf, f.end),
            covered_end: f.end,
        });
    }
    Ok(out)
}

/// A `/ByteRange` signature value: its DER `/Contents`, the bytes it covers,
/// the end of the covered range, and whether it is a document time-stamp.
struct ByteRangeField {
    der: Vec<u8>,
    signed: [Range<usize>; 2],
    end: usize,
    doc_timestamp: bool,
    certified: bool,
}

fn byte_range_fields(pdf: &dyn PdfBytes) -> Result<Vec<ByteRangeField>> {
    let mut out = Vec::new();
    for at in find_all(pdf, b"/ByteRange")? {
        let at = at + 10;
        // The enclosing object: a document time-stamp has SubFilter
        // ETSI.RFC3161 / Type DocTimeStamp (ISO 32000-2 Table 255).
        let obj_start = find_last(pdf, at, b"obj")?.unwrap_or(0);
        let obj_end = ahead(pdf, at, |d, last| {
            match d.windows(6).position(|w| w == b"endobj") {
                Some(e) => Ok(at + e),
                None if last => Ok(at + d.len()),
                None => Err(malformed("endobj")),
            }
        })?;
        let region = pdf.read(obj_start..obj_end)?;
        let has = |pat: &[u8]| region.windows(pat.len()).any(|w| w == pat);
        let doc_timestamp = has(b"/ETSI.RFC3161") || has(b"/DocTimeStamp");
        let certified = has(b"/DocMDP");
        let rest = &region[at - obj_start..];
        let end = value_end(rest, 0, 0)?;
        let arr = String::from_utf8_lossy(&rest[..end]);
        let nums: Vec<usize> = arr
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split_ascii_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        let [a, b, c, len] = nums[..] else {
            return Err(malformed("/ByteRange"));
        };
        if a != 0 || b > c || c.checked_add(len).is_none_or(|e| e > pdf.size()) {
            return Err(malformed("/ByteRange out of bounds"));
        }
        let hex = pdf.read(b..c)?;
        let hex = hex
            .strip_prefix(b"<")
            .and_then(|h| h.strip_suffix(b">"))
            .ok_or_else(|| malformed("/Contents"))?;
        let mut der = Vec::with_capacity(hex.len() / 2);
        for pair in hex.chunks(2) {
            let s = std::str::from_utf8(pair).map_err(|_| malformed("hex"))?;
            der.push(u8::from_str_radix(s, 16).map_err(|_| malformed("hex"))?);
        }
        // Trailing zero padding is outside the DER value; trim via DER length.
        let der_len = der_total_len(&der).ok_or_else(|| malformed("CMS length"))?;
        der.truncate(der_len);
        out.push(ByteRangeField {
            der,
            signed: [0..b, c..c + len],
            end: c + len,
            doc_timestamp,
            certified,
        });
    }
    Ok(out)
}

/// Total length of a DER TLV starting at `d[0]`.
fn der_total_len(d: &[u8]) -> Option<usize> {
    let l0 = *d.get(1)?;
    if l0 < 0x80 {
        return Some(2 + usize::from(l0));
    }
    let n = usize::from(l0 & 0x7f);
    if n == 0 || n > 4 {
        return None;
    }
    let mut len = 0usize;
    for k in 0..n {
        len = (len << 8) | usize::from(*d.get(2 + k)?);
    }
    Some(2 + n + len)
}

// ------------------------------------------------- long-term validation data

/// Long-term validation data of a PDF: the Document Security Store (PAdES,
/// ETSI EN 319 142-1 §5.4.2.2; ISO 32000-2 §12.8.4.3 DSS) — DER certificates,
/// CRLs and OCSP responses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dss {
    /// `/Certs`: DER certificates.
    pub certs: Vec<Vec<u8>>,
    /// `/CRLs`: DER certificate revocation lists.
    pub crls: Vec<Vec<u8>>,
    /// `/OCSPs`: DER OCSPResponses.
    pub ocsps: Vec<Vec<u8>>,
}

impl Dss {
    /// Nothing stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.certs.is_empty() && self.crls.is_empty() && self.ocsps.is_empty()
    }
}

/// A DSS dictionary: object number when indirect, entries.
type DssDict = (Option<u32>, Vec<(String, String)>);

/// DSS array keys (ISO 32000-2, Table 261).
const DSS_KEYS: [&str; 3] = ["Certs", "CRLs", "OCSPs"];

impl PdfFile<'_> {
    /// Data of the (unfiltered) stream object `num` (ISO 32000-1 §7.3.8,
    /// direct `/Length`).
    fn stream(&self, num: u32) -> Result<Vec<u8>> {
        let off = self.offset(num)?;
        let (from, len) = ahead(self.data, off, |d, last| {
            let r = Self::body(d, last)?;
            let dict = dict_entries(&d[r.clone()])?;
            if dict_get(&dict, "Filter").is_some() {
                return Err(SignError::Unsupported("filtered DSS stream".into()));
            }
            let len: usize = dict_get(&dict, "Length")
                .and_then(|v| v.trim().parse().ok())
                .ok_or_else(|| malformed("stream /Length"))?;
            let mut k = skip_ws(d, r.end);
            if d.get(k..k + 6) != Some(b"stream") {
                return Err(malformed("expected stream"));
            }
            k += 6;
            whole(d, k, last)?;
            if d.get(k) == Some(&b'\r') {
                k += 1;
            }
            if d.get(k) == Some(&b'\n') {
                k += 1;
            }
            Ok((off + k, len))
        })?;
        let to = from.checked_add(len).filter(|t| *t <= self.data.size());
        let to = to.ok_or_else(|| malformed("stream data"))?;
        Ok(self.data.read(from..to)?.into_owned())
    }

    fn catalog(&self) -> Result<(u32, Vec<(String, String)>)> {
        let root = dict_get(&self.trailer, "Root")
            .and_then(parse_ref)
            .ok_or_else(|| malformed("trailer /Root"))?
            .0;
        Ok((root, self.object_dict(root)?))
    }

    /// The DSS dictionary: (object number if indirect, entries).
    fn dss(&self) -> Result<Option<DssDict>> {
        let (_, catalog) = self.catalog()?;
        let Some(v) = dict_get(&catalog, "DSS") else {
            return Ok(None);
        };
        Ok(Some(match parse_ref(v) {
            Some((n, _)) => (Some(n), self.object_dict(n)?),
            None => (None, dict_entries(v.as_bytes())?),
        }))
    }

    /// Object numbers listed in a DSS array value (direct or indirect array).
    fn ref_list(&self, v: &str) -> Result<Vec<u32>> {
        let text = match parse_ref(v) {
            Some((n, _)) => String::from_utf8_lossy(&self.object(n)?).into_owned(),
            None => v.to_owned(),
        };
        let words: Vec<&str> = text
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split_ascii_whitespace()
            .collect();
        Ok(words
            .chunks(3)
            .filter(|w| w.len() == 3 && w[2] == "R")
            .filter_map(|w| w[0].parse().ok())
            .collect())
    }
}

/// Reads the DSS of `pdf` (empty when absent).
pub fn read_dss(pdf: &[u8]) -> Result<Dss> {
    read_dss_parts(&pdf)
}

/// [`read_dss`] of a file read in pieces.
pub(crate) fn read_dss_parts(pdf: &dyn PdfBytes) -> Result<Dss> {
    let file = PdfFile::parse(pdf)?;
    let mut out = Dss::default();
    let Some((_, dss)) = file.dss()? else {
        return Ok(out);
    };
    for key in DSS_KEYS {
        let Some(v) = dict_get(&dss, key) else {
            continue;
        };
        let items = file
            .ref_list(v)?
            .into_iter()
            .map(|n| file.stream(n))
            .collect::<Result<Vec<_>>>()?;
        match key {
            "Certs" => out.certs = items,
            "CRLs" => out.crls = items,
            _ => out.ocsps = items,
        }
    }
    Ok(out)
}

/// Adds `add` to the DSS of `pdf` (created if absent; items already stored are
/// not repeated) in an incremental update (ISO 32000-1 §7.5.6), so every
/// signature keeps its bytes: PAdES baseline B-LT (ETSI EN 319 142-1 §6.4).
pub fn add_dss(pdf: &[u8], add: &Dss) -> Result<Vec<u8>> {
    let file = PdfFile::parse(&pdf)?;
    let (root, mut catalog) = file.catalog()?;
    let existing = read_dss(pdf)?;
    let (dss_num, mut dss) = match file.dss()? {
        Some((n, d)) => (n, d),
        None => (None, vec![("Type".to_owned(), "/DSS".to_owned())]),
    };
    let mut next = file.size()?;
    let mut objects: Vec<(u32, Vec<u8>)> = Vec::new();
    for (key, have, items) in [
        ("Certs", &existing.certs, &add.certs),
        ("CRLs", &existing.crls, &add.crls),
        ("OCSPs", &existing.ocsps, &add.ocsps),
    ] {
        let mut refs = match dict_get(&dss, key) {
            Some(v) => file.ref_list(v)?,
            None => Vec::new(),
        };
        let mut seen: Vec<&Vec<u8>> = have.iter().collect();
        for item in items {
            if seen.contains(&item) {
                continue;
            }
            seen.push(item);
            let mut body = format!("<< /Length {} >>\nstream\n", item.len()).into_bytes();
            body.extend_from_slice(item);
            body.extend_from_slice(b"\nendstream");
            objects.push((next, body));
            refs.push(next);
            next += 1;
        }
        if !refs.is_empty() {
            let list: Vec<String> = refs.iter().map(|n| format!("{n} 0 R")).collect();
            dict_set(&mut dss, key, format!("[{}]", list.join(" ")));
        }
    }
    if objects.is_empty() {
        return Ok(pdf.to_vec());
    }
    let dss_obj = dss_num.unwrap_or_else(|| {
        next += 1;
        next - 1
    });
    objects.push((dss_obj, dict_to_string(&dss).into_bytes()));
    if dss_num.is_none() {
        dict_set(&mut catalog, "DSS", format!("{dss_obj} 0 R"));
        objects.push((root, dict_to_string(&catalog).into_bytes()));
    }
    Ok(append_update(pdf, &file, root, objects, next))
}

/// Appends `objects` as an incremental update with a classic xref section.
fn append_update(
    pdf: &[u8],
    file: &PdfFile<'_>,
    root: u32,
    mut objects: Vec<(u32, Vec<u8>)>,
    size: u32,
) -> Vec<u8> {
    let mut out = pdf.to_vec();
    if !out.ends_with(b"\n") {
        out.push(b'\n');
    }
    objects.sort_by_key(|(n, _)| *n);
    let mut xref = String::from("xref\n");
    for (n, body) in &objects {
        let off = out.len();
        let gen = file.offsets.get(n).map_or(0, |&(_, g)| g);
        out.extend_from_slice(format!("{n} {gen} obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
        let _ = write!(xref, "{n} 1\n{off:010} {gen:05} n\r\n");
    }
    let xref_pos = out.len();
    let mut trailer = vec![
        (
            "Size".to_owned(),
            size.max(file.size().unwrap_or(0)).to_string(),
        ),
        ("Root".to_owned(), format!("{root} 0 R")),
        ("Prev".to_owned(), file.startxref.to_string()),
    ];
    for k in ["Info", "ID"] {
        if let Some(v) = dict_get(&file.trailer, k) {
            trailer.push((k.to_owned(), v.to_owned()));
        }
    }
    let _ = write!(
        xref,
        "trailer\n{}\nstartxref\n{xref_pos}\n%%EOF\n",
        dict_to_string(&trailer)
    );
    out.extend_from_slice(xref.as_bytes());
    out
}

/// Do the revisions after byte `end` only add long-term validation data and
/// document time-stamps (ETSI EN 319 142-1 §6.4 B-LT, §6.5 B-LTA)? Allowed: new
/// DSS streams and dictionary; new `/DocTimeStamp` dictionaries and their
/// signature widgets; the catalog unchanged but for `/DSS` and `/AcroForm`;
/// `/AcroForm` and pages unchanged but for `/Fields` / `/Annots` gaining those
/// widgets (and `/SigFlags`).
fn only_validation_data_after(pdf: &dyn PdfBytes, end: usize) -> bool {
    let before = Upto { of: pdf, end };
    let check = || -> Result<bool> {
        let old = PdfFile::parse(&before)?;
        let new = PdfFile::parse(pdf)?;
        // The bytes after `end` must be whole incremental updates (ISO 32000-1
        // §7.5.6) chained by /Prev back to the covered revision, with nothing
        // but white space after the last %%EOF.
        if new.startxref <= end {
            return Ok(false);
        }
        let mut pos = new.startxref;
        let mut hops = 0;
        while pos != old.startxref {
            hops += 1;
            if pos < end || hops > 64 {
                return Ok(false);
            }
            let (t, _) = PdfFile::xref_section(pdf, pos)?;
            match dict_get(&t, "Prev").and_then(|p| p.parse().ok()) {
                Some(p) => pos = p,
                None => return Ok(false),
            }
        }
        let last_eof = find_last(pdf, pdf.size(), b"%%EOF")?.ok_or_else(|| malformed("%%EOF"))?;
        if (pdf.read(last_eof + 5..pdf.size())?.iter()).any(|b| !is_ws(*b)) {
            return Ok(false);
        }
        let (root, catalog) = new.catalog()?;
        let (old_root, old_catalog) = old.catalog()?;
        if root != old_root {
            return Ok(false);
        }
        let dss = new.dss()?;
        let dss_num = dss.as_ref().and_then(|d| d.0);
        let mut listed = Vec::new();
        if let Some((_, d)) = &dss {
            for key in DSS_KEYS {
                if let Some(v) = dict_get(d, key) {
                    listed.extend(new.ref_list(v)?);
                }
            }
        }
        let changed: Vec<u32> = new
            .offsets
            .iter()
            .filter(|(_, &(off, _))| off >= end)
            .map(|(&n, _)| n)
            .collect();
        let added = |n: u32| !old.offsets.contains_key(&n);
        // New document time-stamp dictionaries and the widgets holding them.
        let doc_ts: Vec<u32> = changed
            .iter()
            .copied()
            .filter(|&n| added(n))
            .filter(|&n| {
                new.object_dict(n)
                    .is_ok_and(|d| dict_get(&d, "Type") == Some("/DocTimeStamp"))
            })
            .collect();
        let widgets: Vec<u32> = changed
            .iter()
            .copied()
            .filter(|&n| added(n))
            .filter(|&n| {
                new.object_dict(n).is_ok_and(|d| {
                    dict_get(&d, "FT") == Some("/Sig")
                        && dict_get(&d, "V")
                            .and_then(parse_ref)
                            .is_some_and(|(v, _)| doc_ts.contains(&v))
                })
            })
            .collect();
        let without = |c: &[(String, String)], keys: &[&str]| -> Vec<(String, String)> {
            c.iter()
                .filter(|(k, _)| !keys.contains(&k.as_str()))
                .cloned()
                .collect()
        };
        // `key` of dictionaries a/b: b's references = a's + some widgets.
        let grows = |a: &[(String, String)], b: &[(String, String)], key: &str| -> Result<bool> {
            let before = match dict_get(a, key) {
                Some(v) => old.ref_list(v)?,
                None => Vec::new(),
            };
            let after = match dict_get(b, key) {
                Some(v) => new.ref_list(v)?,
                None => Vec::new(),
            };
            Ok(after.starts_with(&before)
                && after[before.len()..].iter().all(|n| widgets.contains(n)))
        };
        let acro_num = dict_get(&catalog, "AcroForm")
            .and_then(parse_ref)
            .map(|r| r.0);
        for &n in &changed {
            let ok = if n == root {
                without(&catalog, &["DSS", "AcroForm"])
                    == without(&old_catalog, &["DSS", "AcroForm"])
                    && (dict_get(&catalog, "AcroForm") == dict_get(&old_catalog, "AcroForm")
                        || acro_num.is_some())
            } else if Some(n) == dss_num {
                dss.as_ref().is_some_and(|(_, d)| {
                    d.iter()
                        .all(|(k, _)| k == "Type" || k == "VRI" || DSS_KEYS.contains(&k.as_str()))
                })
            } else if Some(n) == acro_num {
                let a = if added(n) {
                    Vec::new()
                } else {
                    old.object_dict(n)?
                };
                let b = new.object_dict(n)?;
                without(&a, &["Fields", "SigFlags"]) == without(&b, &["Fields", "SigFlags"])
                    && grows(&a, &b, "Fields")?
            } else if added(n) {
                listed.contains(&n) || doc_ts.contains(&n) || widgets.contains(&n)
            } else {
                // A page gaining the widgets in /Annots.
                let a = old.object_dict(n)?;
                let b = new.object_dict(n)?;
                dict_get(&b, "Type") == Some("/Page")
                    && without(&a, &["Annots"]) == without(&b, &["Annots"])
                    && grows(&a, &b, "Annots")?
            };
            if !ok {
                return Ok(false);
            }
        }
        Ok(true)
    };
    check().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_values_and_dicts() {
        let d = b"<< /Type /Catalog /Pages 2 0 R /Names << /A [1 (x\\)y) <00>] >> /N 5 >>";
        let e = dict_entries(d).unwrap();
        assert_eq!(dict_get(&e, "Pages"), Some("2 0 R"));
        assert_eq!(dict_get(&e, "Names"), Some("<< /A [1 (x\\)y) <00>] >>"));
        assert_eq!(dict_get(&e, "N"), Some("5"));
        assert_eq!(parse_ref("12 0 R"), Some((12, 0)));
        assert_eq!(parse_ref("12 0"), None);
    }

    #[test]
    fn formats_strings_and_dates() {
        assert_eq!(text_string("a(b)"), "(a\\(b\\))");
        assert_eq!(text_string("Hà"), "<FEFF004800E0>");
        let t = UNIX_EPOCH + std::time::Duration::from_secs(1_793_000_000);
        assert_eq!(pdf_date(t), "D:20261026073320Z");
        assert_eq!(pdf_date(UNIX_EPOCH), "D:19700101000000Z");
    }

    #[test]
    fn rejects_garbage_without_panic() {
        for input in [
            &b""[..],
            b"%PDF-1.7\nstartxref\n999999\n%%EOF",
            b"startxref",
        ] {
            let s = crate::testing::NullSigner;
            assert!(sign_pdf(input, &s, &SignOptions::default()).is_err());
            assert!(verify_pdf(input).map_or(true, |v| v.is_empty()));
        }
    }
}
