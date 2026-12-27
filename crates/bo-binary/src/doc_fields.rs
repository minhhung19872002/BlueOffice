//! Fields and bookmarks of a `.doc` ([MS-DOC] §2.8.25 PlcFld, §2.9.90 Fld, §2.9.79 FFData;
//! §2.8.10 Plcfbkf, §2.8.12 Plcfbkl, §2.9.277 SttbfBkmk).
//!
//! A field is its code between U+0013 and U+0014, its value up to U+0015. Links become the link
//! of their runs, fields of one paragraph the fields of the model, others keep their marks
//! (ECMA-376 Part 1, §17.16.18 fldChar).

use crate::bytes::{i32_at, slice, u16_at};
use crate::doc::{fcl, Reader};
use crate::doc_format::Chp;
use crate::doc_section::positions;
use bo_model::form::{FormCheckBox, FormDropDown, FormHelpText, FormTextInput, TextInputType};
use bo_model::{FormField, FormFieldKind, LinkExtra, Raw, RunContent};
use bo_opc::xml::escape;
use std::ops::Range;

/// Deepest nesting of fields followed; the text of deeper ones is theirs.
const MAX_FIELDS: usize = 64;
/// Most bookmarks (§2.9.277 SttbfBkmk).
const MAX_BOOKMARKS: usize = 0x3FFC;

type Link = (String, Option<Box<LinkExtra>>);

/// A field whose end has not come yet.
#[derive(Debug, Default)]
struct Open {
    chp: Chp,
    code: String,
    /// The part of the code that is not among the items yet.
    pending: String,
    in_value: bool,
    /// Whether another field is within.
    nested: bool,
    link: Option<Link>,
    /// Only its value stays.
    bare: bool,
    /// Of an object: the number of its storage.
    object: Option<ObjectId>,
    /// Its first item, when that is in this paragraph.
    start: Option<usize>,
    form: Option<FormField>,
    /// The drawing in the code of a SHAPE field.
    shape: Option<RunContent>,
}

/// The items of the paragraph being read and the fields around it.
#[derive(Debug, Default)]
pub(crate) struct Line {
    pub items: Vec<(Chp, RunContent)>,
    /// The character run read last, by the file offsets it has.
    pub run: Option<(Range<u32>, Chp)>,
    fields: Vec<Open>,
    /// The objects among the items: the first one of what each shows, the code of its field
    /// and the number of its storage.
    pub objects: Vec<(Option<usize>, String, Option<u32>)>,
}

fn fld_char(kind: &str, locked: bool) -> RunContent {
    let lock = if locked { r#" w:fldLock="1""# } else { "" };
    RunContent::Opaque(Raw::new(
        format!(r#"<w:fldChar w:fldCharType="{kind}"{lock}/>"#),
        0,
    ))
}

impl Line {
    pub fn push(&mut self, chp: &Chp, item: RunContent) {
        let mut chp = chp.clone();
        if let Some((to, extra)) = self.fields.iter().rev().find_map(|f| f.link.as_ref()) {
            chp.props.link = Some(to.clone());
            chp.props.link_extra.clone_from(extra);
        }
        if let (Some((last, RunContent::Text(have))), RunContent::Text(t)) =
            (self.items.last_mut(), &item)
        {
            if *last == chp {
                have.push_str(t);
                return;
            }
        }
        self.items.push((chp, item));
    }

    /// Whether the next character belongs to the code of a field.
    pub fn in_code(&self) -> bool {
        self.fields.last().is_some_and(|f| !f.in_value)
    }

    pub fn code(&mut self, text: &str) {
        if let Some(f) = self.fields.last_mut() {
            f.code.push_str(text);
            f.pending.push_str(text);
        }
    }

    pub fn form(&mut self, form: Option<FormField>) {
        if let Some(f) = self.fields.last_mut() {
            f.form = form;
        }
    }

    /// Whether the value of a SHAPE field is read: a drawing in the line and a picture of it.
    pub fn in_shape(&self) -> bool {
        let kind = |f: &Open| f.code.split_whitespace().next() == Some("SHAPE");
        (self.fields.last()).is_some_and(|f| f.in_value && kind(f))
    }

    /// Whether the drawing of that field is there.
    pub fn has_shape(&self) -> bool {
        self.fields.last().is_some_and(|f| f.shape.is_some())
    }

    /// A drawing in the line has its anchor in a field, whose value is a picture of it too.
    pub fn shape(&mut self, shape: Option<RunContent>) {
        if let Some(f) = self.fields.last_mut() {
            f.shape = shape;
        }
    }

    /// The code read so far, as items.
    pub fn flush(&mut self) {
        let Some(f) = self.fields.last_mut() else {
            return;
        };
        let code = std::mem::take(&mut f.pending);
        if !code.is_empty() {
            let chp = f.chp.clone();
            let xml = format!(
                r#"<w:instrText xml:space="preserve">{}</w:instrText>"#,
                escape(&code)
            );
            self.push(&chp, RunContent::Opaque(Raw::new(xml, 0)));
        }
    }

    /// U+0013
    pub fn begin(&mut self, chp: &Chp) {
        self.flush();
        if self.fields.len() >= MAX_FIELDS {
            return;
        }
        for f in &mut self.fields {
            f.nested = true;
        }
        let start = Some(self.items.len());
        self.push(chp, fld_char("begin", false));
        self.fields.push(Open {
            chp: chp.clone(),
            start,
            ..Open::default()
        });
    }

    /// U+0014
    pub fn separate(&mut self, chp: &Chp) {
        self.flush();
        let Some(f) = self.fields.last_mut().filter(|f| !f.in_value) else {
            return;
        };
        f.in_value = true;
        // The picture of an object stays without the field around it.
        if let (Some(start), true) = (f.start, is_object(&f.code)) {
            f.object = Some(ObjectId(chp.place));
            self.keep_markup(start);
            let from = self.items.len();
            if let Some(f) = self.fields.last_mut() {
                f.start = Some(from);
            }
            return;
        }
        // An equation in a document of this format: a picture in the code, where the text of
        // the field is due (§17.16.5.47 QUOTE), and again as the value.
        if let (Some(start), "QUOTE") = (f.start, f.code.trim()) {
            f.bare = true;
            self.keep_markup(start);
            return;
        }
        if let (Some(start), false, Some(link)) = (f.start, f.nested, link_of(&f.code)) {
            f.link = Some(link);
            self.keep_markup(start);
        } else {
            self.push(chp, fld_char("separate", false));
        }
    }

    /// U+0015
    pub fn end(&mut self, chp: &Chp, locked: bool) {
        self.flush();
        let Some(f) = self.fields.pop() else {
            return;
        };
        if let Some(ObjectId(id)) = f.object {
            self.objects.push((f.start, f.code, id));
            return;
        }
        if f.link.is_some() || f.bare {
            return;
        }
        if let (Some(shape), Some(start)) = (f.shape, f.start) {
            self.keep_markup(start);
            self.push(&f.chp, shape);
            return;
        }
        let Some(start) = f.start else {
            self.push(chp, fld_char("end", false));
            return;
        };
        if locked {
            self.items[start].1 = fld_char("begin", true);
        }
        let value = |items: &[(Chp, RunContent)]| -> Option<(String, Option<Chp>)> {
            let (mut text, mut look) = (String::new(), None);
            for (chp, item) in items {
                match item {
                    RunContent::Text(t) => {
                        text.push_str(t);
                        look.get_or_insert_with(|| chp.clone());
                    }
                    RunContent::Opaque(_) | RunContent::Markup(_) => {}
                    _ => return None,
                }
            }
            Some((text, look))
        };
        if f.nested {
            self.push(chp, fld_char("end", false));
        } else if let Some(mut form) = f.form {
            form.instr = f.code;
            form.separate = f.in_value;
            form.locked = locked;
            // The marks of the field go, what is between them stays.
            let rest = self.items.split_off(start);
            self.push(&f.chp, RunContent::FormField(Box::new(form)));
            self.items
                .extend(rest.into_iter().filter(|(_, c)| !is_mark(c)));
            self.push(chp, RunContent::FormEnd);
        } else if let (true, Some((cached, look))) = (simple(&f.code), value(&self.items[start..]))
        {
            let field = RunContent::Field {
                instr: f.code.trim().to_owned(),
                cached,
                locked,
                codes: false,
            };
            self.keep_markup(start);
            self.push(&look.unwrap_or(f.chp), field);
        } else {
            self.push(chp, fld_char("end", false));
        }
    }

    /// Takes the items from `start` on away, all but bookmarks and their like.
    fn keep_markup(&mut self, start: usize) {
        let rest = self.items.split_off(start.min(self.items.len()));
        let markup = |c: &RunContent| matches!(c, RunContent::Markup(_));
        self.items
            .extend(rest.into_iter().filter(|(_, c)| markup(c)));
    }

    /// The items of the paragraph; `last`: of its story, so no field goes on.
    pub fn take(&mut self, last: bool) -> Vec<(Chp, RunContent)> {
        self.flush();
        while let (true, Some(chp)) = (last, self.fields.last().map(|f| f.chp.clone())) {
            self.end(&chp, false);
        }
        for f in &mut self.fields {
            f.start = None;
        }
        std::mem::take(&mut self.items)
    }
}

/// The number of the storage of an object, if its field tells it.
#[derive(Debug, Clone, Copy)]
struct ObjectId(Option<u32>);

/// Whether `item` is a mark or the code of a field.
pub(crate) fn is_mark(item: &RunContent) -> bool {
    matches!(item, RunContent::Opaque(r)
        if r.xml.starts_with("<w:fldChar ") || r.xml.starts_with("<w:instrText "))
}

/// ECMA-376 Part 1, §17.16.5.13 EMBED, §17.16.5.32 LINK.
fn is_object(code: &str) -> bool {
    let kind = code.split_whitespace().next().unwrap_or("");
    ["EMBED", "LINK", "CONTROL"]
        .iter()
        .any(|k| k.eq_ignore_ascii_case(kind))
}

/// Fields the model has as one item, whose value is worked out.
fn simple(code: &str) -> bool {
    let kind = code.split_whitespace().next().unwrap_or("");
    [
        "PAGE",
        "NUMPAGES",
        "SECTIONPAGES",
        "DATE",
        "TIME",
        "SEQ",
        "REF",
        "PAGEREF",
        "MERGEFIELD",
        "CITATION",
    ]
    .iter()
    .any(|k| k.eq_ignore_ascii_case(kind))
}

/// The target of a `HYPERLINK` field (ECMA-376 Part 1, §17.16.5.25) and what else it says.
fn link_of(code: &str) -> Option<Link> {
    let mut words = bo_model::field::words(code).into_iter();
    if !words.next()?.eq_ignore_ascii_case("HYPERLINK") {
        return None;
    }
    let (mut to, mut place, mut tip, mut frame) = (String::new(), None, None, None);
    while let Some(w) = words.next() {
        match w.as_str() {
            "\\l" => place = words.next(),
            "\\o" => tip = words.next(),
            "\\t" => frame = words.next(),
            "\\n" => frame = Some("_blank".to_owned()),
            "\\m" | "\\h" => {}
            _ if to.is_empty() => to = w,
            _ => {}
        }
    }
    if let Some(p) = place.filter(|p| !p.is_empty()) {
        to.push('#');
        to.push_str(&p);
    }
    (!to.is_empty()).then(|| (to, LinkExtra::new(tip, frame)))
}

/// §2.9.352 Xstz at `at`: its characters, and where what follows begins.
fn xstz(d: &[u8], at: usize) -> Option<(String, usize)> {
    let n = usize::from(u16_at(d, at).ok()?);
    let text = crate::bytes::utf16(slice(d, at + 2, 2 * n).ok()?);
    Some((text, at + 4 + 2 * n))
}

/// The strings of an extended STTB (§2.2.4) with the data each has.
pub(crate) fn sttb(d: &[u8]) -> Vec<(String, &[u8])> {
    let mut out = Vec::new();
    if u16_at(d, 0).ok() != Some(0xFFFF) {
        return out;
    }
    let n = u16_at(d, 2).map_or(0, usize::from);
    let extra = u16_at(d, 4).map_or(0, usize::from);
    let mut at = 6;
    for _ in 0..n {
        let Ok(len) = u16_at(d, at) else { break };
        let len = 2 * usize::from(len);
        let (Ok(text), Ok(data)) = (slice(d, at + 2, len), slice(d, at + 2 + len, extra)) else {
            break;
        };
        out.push((crate::bytes::utf16(text), data));
        at += 2 + len + extra;
    }
    out
}

/// §2.9.79 FFData.
fn form_field(d: &[u8]) -> Option<FormField> {
    if i32_at(d, 0).ok()? != -1 {
        return None;
    }
    let bits = u16_at(d, 4).ok()?;
    let part = |at: u16, mask: u16| u32::from(bits >> at & mask);
    let (max_length, size) = (u16_at(d, 6).ok()?, u16_at(d, 8).ok()?);
    let (name, mut at) = xstz(d, 10)?;
    let kind = part(0, 3);
    let (mut default, mut chosen) = (String::new(), 0);
    if kind == 0 {
        (default, at) = xstz(d, at)?;
    } else {
        chosen = u16_at(d, at).ok()?;
        at += 2;
    }
    let mut next = || -> Option<String> {
        let (text, to) = xstz(d, at)?;
        at = to;
        Some(text)
    };
    let (format, help, status) = (next()?, next()?, next()?);
    let (entry, exit) = (next()?, next()?);
    // 25: nothing is chosen.
    let now = Some(part(2, 31)).filter(|v| *v != 25);
    let kind = match kind {
        0 => FormFieldKind::Text(FormTextInput {
            input_type: match part(11, 7) {
                1 => TextInputType::Number,
                2 => TextInputType::Date,
                3 => TextInputType::CurrentDate,
                4 => TextInputType::CurrentTime,
                5 => TextInputType::Calculated,
                _ => TextInputType::Regular,
            },
            default,
            max_length: u32::from(max_length),
            format,
        }),
        1 => FormFieldKind::CheckBox(FormCheckBox {
            size: (part(10, 1) != 0).then_some(u32::from(size)),
            default: chosen != 0,
            checked: now.map(|v| v != 0),
        }),
        2 => FormFieldKind::DropDown(FormDropDown {
            result: now,
            default: Some(u32::from(chosen)),
            entries: (sttb(d.get(at..)?).into_iter()).map(|e| e.0).collect(),
        }),
        _ => return None,
    };
    let some = |s: String| (!s.is_empty()).then_some(s);
    let help_text = |own: u32, text: String| {
        (own != 0 && !text.is_empty()).then_some(FormHelpText {
            auto_text: false,
            text,
        })
    };
    let mut f = FormField::new(kind, some(name));
    f.enabled = part(9, 1) == 0;
    f.calc_on_exit = part(14, 1) != 0;
    f.help_text = help_text(part(7, 1), help);
    f.status_text = help_text(part(8, 1), status);
    (f.entry_macro, f.exit_macro) = (some(entry), some(exit));
    Some(f)
}

impl Reader {
    /// The form field whose data the character with `chp` tells of (§2.9.157
    /// NilPICFAndBinData).
    pub(crate) fn form_data(&self, chp: &Chp) -> Option<FormField> {
        let at = chp.place.filter(|_| chp.data)? as usize;
        let size = usize::try_from(i32_at(&self.data, at).ok()?).ok()?;
        let head = usize::from(u16_at(&self.data, at.checked_add(4)?).ok()?);
        let d = slice(&self.data, at + head, size.checked_sub(head)?).ok()?;
        form_field(d)
    }

    /// The ends of the locked fields go into [`Reader::locked`].
    pub(crate) fn field_locks(&mut self) {
        let notes = self.main;
        let headers = notes + self.ccp.footnotes as usize;
        let end = headers + self.ccp.headers as usize + self.ccp.comments as usize;
        for (part, base) in [
            (fcl::PLCF_FLD_MOM, 0),
            (fcl::PLCF_FLD_FTN, notes),
            (fcl::PLCF_FLD_HDR, headers),
            (fcl::PLCF_FLD_EDN, end),
        ] {
            let plc = self.part(part).to_vec();
            let n = plc.len().saturating_sub(4) / 6;
            let at = positions(plc.get(..4 * n).unwrap_or_default());
            for (k, at) in at.into_iter().enumerate() {
                // §2.9.92 grffldEnd.fLocked
                let fld = u16_at(&plc, 4 * (n + 1) + 2 * k).unwrap_or(0).to_le_bytes();
                if fld[0] & 0x1F == 0x15 && fld[1] & 0x10 != 0 {
                    self.locked.insert(base + at);
                }
            }
        }
    }

    /// Where the bookmarks begin and end goes into [`Reader::before`].
    pub(crate) fn bookmarks(&mut self) {
        let from = self.part(fcl::PLCF_BKF).to_vec();
        let to = positions(self.part(fcl::PLCF_BKL));
        let n = from.len().saturating_sub(4) / 8;
        let at = positions(from.get(..4 * n).unwrap_or_default());
        let names: Vec<String> = (sttb(self.part(fcl::STTBF_BKMK)).into_iter())
            .map(|e| e.0)
            .take(MAX_BOOKMARKS)
            .collect();
        let mut starts = Vec::new();
        for (k, (start, name)) in at.into_iter().zip(&names).enumerate() {
            let end = u16_at(&from, 4 * (n + 1) + 4 * k).map_or(usize::MAX, usize::from);
            let Some(&end) = to.get(end).filter(|e| **e >= start) else {
                continue;
            };
            // The end of the document is after its last mark.
            let last = self.main.saturating_sub(1);
            let within = |at: usize| if at == self.main { last } else { at };
            let raw = |xml: String| RunContent::Markup(Raw::new(xml, 0));
            let start_xml = format!(r#"<w:bookmarkStart w:id="{k}" w:name="{}"/>"#, escape(name));
            let end_xml = raw(format!(r#"<w:bookmarkEnd w:id="{k}"/>"#));
            if start == end {
                starts.push((within(start), raw(start_xml)));
                starts.push((within(end), end_xml));
            } else {
                starts.push((within(start), raw(start_xml)));
                self.before.entry(within(end)).or_default().push(end_xml);
            }
        }
        for (at, item) in starts {
            self.before.entry(at).or_default().push(item);
        }
    }
}
