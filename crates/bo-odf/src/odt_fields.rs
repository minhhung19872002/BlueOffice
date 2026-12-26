//! Fields, form fields and content controls of `.odt` that ODF 1.3 has no element for.
//!
//! ODF 1.3 Part 1, §2.2.2 (extended documents) lets a document hold elements of other
//! namespaces; a reader that does not know them shows the text between them. Two
//! vocabularies other producers of text documents read and write are used:
//!
//! * `field:fieldmark-start` … `field:fieldmark-separator` … `field:fieldmark-end`: marks around
//!   a field's result, with the field's code (ECMA-376 Part 1, §17.16.18 fldChar) as a
//!   parameter; `field:fieldmark` for a field without a result (a check box);
//! * `loext:content-control` around the runs of a content control (§17.5.2).
//!
//! What neither has a name for is written in the application's own `bo:` namespace.

use crate::dom::{escape, Element};
use crate::ns::{BO, FIELD, LOEXT, TEXT};
use bo_model::form::{
    FormCheckBox, FormDropDown, FormField, FormFieldKind, FormHelpText, FormTextInput,
    TextInputType,
};
use bo_model::{ContentControl, ControlKind, Raw, RunContent};

const UNHANDLED: &str = "vnd.oasis.opendocument.field.UNHANDLED";
const CODE: &str = "vnd.oasis.opendocument.field.code";
const FORM: &str = "vnd.oasis.opendocument.field.FORM";
const CHECKED: &str = "vnd.oasis.opendocument.field.Checkbox_Checked";
const ENTRY: &str = "vnd.oasis.opendocument.field.DropDown_ListEntry";
const SELECTED: &str = "vnd.oasis.opendocument.field.DropDown_Selected";
/// Prefix of the parameters of our own.
const OWN: &str = "vn.bluestar.field.";
/// Most parameters read of a field.
const MAX_PARAMS: usize = 1000;

/// End of the text of a field.
pub(crate) const END: &str = "<field:fieldmark-end/>";
/// End of the code of a field, start of its result.
pub(crate) const SEPARATOR: &str = "<field:fieldmark-separator/>";

fn param(name: &str, value: &str) -> String {
    format!(
        r#"<field:param field:name="{}" field:value="{}"/>"#,
        escape(name),
        escape(value)
    )
}

fn mark(tag: &str, name: &str, kind: &str, params: &str) -> String {
    format!(
        r#"<field:{tag} text:name="{}" field:type="{}">{params}</field:{tag}>"#,
        escape(name),
        escape(kind)
    )
}

/// The start of a field with the code `instr`.
pub(crate) fn code_start(instr: &str) -> String {
    mark("fieldmark-start", "", UNHANDLED, &param(CODE, instr))
}

/// Kind of a `w:fldChar` (ECMA-376 Part 1, §17.16.18) kept as XML.
pub(crate) fn fld_char(c: &RunContent) -> Option<&'static str> {
    let RunContent::Opaque(raw) = c else {
        return None;
    };
    if !raw.xml.contains("fldChar") {
        return None;
    }
    ["begin", "separate", "end"]
        .into_iter()
        .find(|k| raw.xml.contains(&format!("\"{k}\"")))
}

/// Text of a `w:instrText` (§17.16.23) kept as XML.
pub(crate) fn instr_text(c: &RunContent) -> Option<String> {
    let RunContent::Opaque(raw) = c else {
        return None;
    };
    let gt = raw
        .xml
        .find('>')
        .filter(|_| raw.xml.contains("instrText"))?;
    let rest = &raw.xml[gt + 1..];
    let end = rest.rfind("</").unwrap_or(0);
    Some(crate::dom::unescape(&rest[..end]))
}

/// The code of the field whose begin character is before `rest`: the instructions up to its
/// separator or end, without those of fields inside it.
pub(crate) fn code_of<'a>(rest: impl Iterator<Item = &'a RunContent>) -> String {
    let mut code = String::new();
    let mut depth = 0usize;
    for c in rest {
        match fld_char(c) {
            Some("begin") => depth += 1,
            Some("end") if depth > 0 => depth -= 1,
            Some("separate" | "end") if depth == 0 => break,
            _ if depth == 0 => {
                if let Some(t) = instr_text(c) {
                    code.push_str(&t);
                }
            }
            _ => {}
        }
    }
    code
}

fn opaque(xml: String) -> RunContent {
    RunContent::Opaque(Raw::new(xml, 0))
}

/// The begin character and the instruction of a field.
pub(crate) fn begin(instr: &str) -> [RunContent; 2] {
    [
        fld(r"begin"),
        opaque(format!(
            r#"<w:instrText xml:space="preserve">{}</w:instrText>"#,
            escape(instr).replace("&quot;", "\"")
        )),
    ]
}

/// The field character `kind`.
pub(crate) fn fld(kind: &str) -> RunContent {
    opaque(format!(r#"<w:fldChar w:fldCharType="{kind}"/>"#))
}

/// Fields complete in `runs` whose result is text of one formatting become one
/// [`RunContent::Field`], as in a document that has them as `w:fldSimple`.
pub(crate) fn collapse(runs: &mut Vec<bo_model::Run>) {
    let mut i = 0;
    while i < runs.len() {
        if runs[i].content.first().and_then(fld_char) == Some("begin") {
            if let Some((end, used, instr, cached)) = simple(&runs[i..]) {
                // Text after the end in the same run stays.
                runs[i + end].content.drain(..used);
                runs[i].content = vec![RunContent::Field {
                    instr,
                    cached,
                    locked: false,
                    codes: false,
                }];
                let whole = usize::from(runs[i + end].content.is_empty());
                runs.drain(i + 1..i + end + whole);
            }
        }
        i += 1;
    }
}

/// (index of the run ending it, items of that run it takes, instruction, result) of the field starting `runs`.
fn simple(runs: &[bo_model::Run]) -> Option<(usize, usize, String, String)> {
    let (mut instr, mut cached, mut result) = (String::new(), String::new(), false);
    for (i, r) in runs.iter().enumerate() {
        if r.props != runs[0].props {
            return None;
        }
        for (k, c) in r.content.iter().enumerate() {
            match (fld_char(c), c) {
                (Some("begin"), _) if (i, k) == (0, 0) => {}
                (Some("separate"), _) if !result => result = true,
                (Some("end"), _) => {
                    return result.then(|| (i, k + 1, instr.trim().to_owned(), cached));
                }
                (None, RunContent::Text(t)) if result => cached.push_str(t),
                (None, c) if !result => instr.push_str(&instr_text(c)?),
                _ => return None,
            }
        }
    }
    None
}

/// Name and format switch of a `SEQ` field (ECMA-376 Part 1, §17.16.5.56) that is nothing but a
/// numbered sequence: a `text:sequence` (ODF 1.3 Part 3, §7.4.13).
pub(crate) fn sequence(instr: &str) -> Option<(&str, &'static str)> {
    let words: Vec<&str> = instr.split_whitespace().collect();
    let [seq, name, star, format] = words.as_slice() else {
        return None;
    };
    if !seq.eq_ignore_ascii_case("SEQ")
        || *star != "\\*"
        || name.contains(['"', '\\', '+', '-', '*', '/', '(', ')'])
    {
        return None;
    }
    SEQUENCE_FORMATS
        .iter()
        .find(|(_, f)| f == format)
        .map(|(n, _)| (*name, *n))
}

/// §19.504 style:num-format ↔ the general formatting switch (ECMA-376 Part 1, §17.16.4.3.1).
const SEQUENCE_FORMATS: &[(&str, &str)] = &[
    ("1", "ARABIC"),
    ("A", "ALPHABETIC"),
    ("a", "alphabetic"),
    ("I", "ROMAN"),
    ("i", "roman"),
];

/// The instruction of a `text:sequence`.
pub(crate) fn sequence_instr(e: &Element) -> Option<String> {
    let name = e.attr(TEXT, "name")?.trim();
    if name.is_empty() || name.contains('"') {
        return None;
    }
    let format = e.attr(crate::ns::STYLE, "num-format").unwrap_or("1");
    let format = SEQUENCE_FORMATS
        .iter()
        .find(|(n, _)| *n == format)
        .map_or("ARABIC", |(_, f)| f);
    Some(if name.contains(char::is_whitespace) {
        format!("SEQ \"{name}\" \\* {format}")
    } else {
        format!("SEQ {name} \\* {format}")
    })
}

/// The start of a form field (ECMA-376 Part 1, §17.16.17 ffData); `point`: nothing follows
/// before its end.
pub(crate) fn form_start(f: &FormField, point: bool) -> String {
    let own = |k: &str, v: &str| param(&format!("{OWN}{k}"), v);
    let mut p = String::new();
    if !f.instr.trim().is_empty() {
        p.push_str(&param(CODE, &f.instr));
    }
    match &f.kind {
        FormFieldKind::Text(t) => {
            p.push_str(&own("type", t.input_type.as_str()));
            if !t.default.is_empty() {
                p.push_str(&own("default", &t.default));
            }
            if t.max_length > 0 {
                p.push_str(&own("maxLength", &t.max_length.to_string()));
            }
            if !t.format.is_empty() {
                p.push_str(&own("format", &t.format));
            }
        }
        FormFieldKind::CheckBox(c) => {
            p.push_str(&param(CHECKED, &c.is_checked().to_string()));
            if c.checked.is_none() {
                p.push_str(&own("unset", "true"));
            }
            p.push_str(&own("default", &c.default.to_string()));
            if let Some(s) = c.size {
                p.push_str(&own("size", &s.to_string()));
            }
        }
        FormFieldKind::DropDown(d) => {
            for e in &d.entries {
                p.push_str(&param(ENTRY, e));
            }
            if let Some(r) = d.result {
                p.push_str(&param(SELECTED, &r.to_string()));
            }
            if let Some(r) = d.default {
                p.push_str(&own("default", &r.to_string()));
            }
        }
    }
    for (k, on) in [
        ("disabled", !f.enabled),
        ("calcOnExit", f.calc_on_exit),
        ("separate", f.separate),
        ("locked", f.locked),
    ] {
        if on {
            p.push_str(&own(k, "true"));
        }
    }
    for (k, v) in [("entryMacro", &f.entry_macro), ("exitMacro", &f.exit_macro)] {
        if let Some(v) = v {
            p.push_str(&own(k, v));
        }
    }
    for (k, v) in [("help", &f.help_text), ("status", &f.status_text)] {
        if let Some(v) = v {
            let k = if v.auto_text {
                format!("{k}AutoText")
            } else {
                k.to_owned()
            };
            p.push_str(&own(&k, &v.text));
        }
    }
    let tag = if point {
        "fieldmark"
    } else {
        "fieldmark-start"
    };
    let word = f.kind.keyword().trim_start_matches("FORM");
    mark(
        tag,
        f.name.as_deref().unwrap_or_default(),
        &format!("{FORM}{word}"),
        &p,
    )
}

/// What a `field:fieldmark` or `field:fieldmark-start` begins.
pub(crate) enum FieldMark {
    /// A field with this code.
    Code(String),
    /// A form field.
    Form(Box<FormField>),
}

/// The field `e` starts; `None` for one of an unknown kind (its text stays).
pub(crate) fn field_mark(e: &Element) -> Option<FieldMark> {
    let params: Vec<(&str, &str)> = e
        .children_named(FIELD, "param")
        .take(MAX_PARAMS)
        .filter_map(|p| Some((p.attr(FIELD, "name")?, p.attr(FIELD, "value")?)))
        .collect();
    let get = |k: &str| {
        params
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(k))
            .map(|(_, v)| *v)
    };
    let own = |k: &str| get(&format!("{OWN}{k}"));
    let number = |v: Option<&str>| v.and_then(|v| v.parse::<u32>().ok());
    let kind = match e.attr(FIELD, "type")? {
        UNHANDLED => return get(CODE).map(|c| FieldMark::Code(c.to_owned())),
        t => match t.strip_prefix(FORM)? {
            "TEXT" => FormFieldKind::Text(FormTextInput {
                input_type: TextInputType::parse(own("type").unwrap_or_default()),
                default: own("default").unwrap_or_default().to_owned(),
                max_length: number(own("maxLength")).unwrap_or(0),
                format: own("format").unwrap_or_default().to_owned(),
            }),
            "CHECKBOX" => FormFieldKind::CheckBox(FormCheckBox {
                size: number(own("size")),
                default: own("default") == Some("true"),
                checked: (own("unset") != Some("true")).then(|| get(CHECKED) == Some("true")),
            }),
            "DROPDOWN" => FormFieldKind::DropDown(FormDropDown {
                result: number(get(SELECTED)),
                default: number(own("default")),
                entries: params
                    .iter()
                    .filter(|(n, _)| n.eq_ignore_ascii_case(ENTRY))
                    .map(|(_, v)| (*v).to_owned())
                    .collect(),
            }),
            _ => return None,
        },
    };
    let note = |k: &str| {
        own(k)
            .map(|t| (false, t))
            .or_else(|| Some((true, own(&format!("{k}AutoText"))?)))
            .map(|(auto_text, t)| FormHelpText {
                auto_text,
                text: t.to_owned(),
            })
    };
    let name = e.attr(TEXT, "name").filter(|n| !n.is_empty());
    let mut f = FormField::new(kind, name.map(str::to_owned));
    f.enabled = own("disabled") != Some("true");
    f.calc_on_exit = own("calcOnExit") == Some("true");
    f.separate = own("separate") == Some("true");
    f.locked = own("locked") == Some("true");
    f.entry_macro = own("entryMacro").map(str::to_owned);
    f.exit_macro = own("exitMacro").map(str::to_owned);
    f.help_text = note("help");
    f.status_text = note("status");
    if let Some(c) = get(CODE) {
        c.clone_into(&mut f.instr);
    }
    Some(FieldMark::Form(Box::new(f)))
}

/// The start tag (and list items) of a content control.
pub(crate) fn control_start(c: &ContentControl) -> String {
    let mut a = String::new();
    let mut put = |k: &str, v: &str| a.push_str(&format!(r#" {k}="{}""#, escape(v)));
    if c.placeholder {
        put("loext:showing-place-holder", "true");
    }
    for (k, v) in [
        ("loext:alias", &c.alias),
        ("loext:tag", &c.tag),
        ("loext:lock", &c.lock),
        ("loext:color", &c.color),
        ("loext:appearance", &c.appearance),
    ] {
        if let Some(v) = v {
            put(k, v);
        }
    }
    if let Some(id) = c.id {
        put("loext:id", &id.to_string());
    }
    if c.block {
        // Around the whole paragraph (§17.5.2.29): named for the way back.
        put("bo:block", "true");
    }
    if c.temporary {
        put("bo:temporary", "true");
    }
    let mut items: &[(String, String)] = &[];
    match &c.kind {
        ControlKind::Text { multi_line } => {
            put("loext:plain-text", "true");
            if *multi_line {
                put("bo:multi-line", "true");
            }
        }
        ControlKind::Picture => put("loext:picture", "true"),
        ControlKind::ComboBox(i) => {
            put("loext:combobox", "true");
            items = i;
        }
        ControlKind::DropDown(i) => {
            put("loext:drop-down", "true");
            items = i;
        }
        ControlKind::Date {
            format,
            full_date,
            store_as,
            lid,
        } => {
            put("loext:date", "true");
            put("loext:date-format", format);
            for (k, v) in [
                ("loext:current-date", full_date),
                ("loext:date-rfc-language-tag", lid),
                ("bo:store-as", store_as),
            ] {
                if let Some(v) = v {
                    put(k, v);
                }
            }
        }
        ControlKind::Checkbox { checked, on, off } => {
            put("loext:checkbox", "true");
            put("loext:checked", if *checked { "true" } else { "false" });
            put("loext:checked-state", &on.to_string());
            put("loext:unchecked-state", &off.to_string());
        }
        ControlKind::RepeatingSection => put("bo:kind", "repeating-section"),
        ControlKind::RepeatingSectionItem => put("bo:kind", "repeating-section-item"),
        ControlKind::Group => put("bo:kind", "group"),
        ControlKind::Gallery { gallery, category } => {
            put("bo:kind", "gallery");
            put("bo:gallery", gallery);
            if let Some(c) = category {
                put("bo:category", c);
            }
        }
        ControlKind::RichText => {}
        ControlKind::Other => {
            let xml = c.props_xml.as_deref().unwrap_or_default();
            let kind = OTHER_KINDS
                .iter()
                .find(|k| xml.contains(&format!("<w:{k}/>")))
                .unwrap_or(&"other");
            put("bo:kind", kind);
        }
    }
    let mut out = format!("<loext:content-control{a}>");
    for (shown, value) in items {
        out.push_str(&format!(
            r#"<loext:list-item loext:display-text="{}" loext:value="{}"/>"#,
            escape(shown),
            escape(value)
        ));
    }
    out
}

/// Kinds of control (ECMA-376 Part 1, §17.5.2.38 sdtPr) known by their element alone.
const OTHER_KINDS: &[&str] = &["citation", "bibliography", "equation"];

/// End tag of a content control.
pub(crate) const CONTROL_END: &str = "</loext:content-control>";

/// The controls that `loext:content-control` cannot hold, as our own attributes of the element
/// they open before and close after: around rows or cells of a table (ECMA-376 Part 1, §17.5.2.32)
/// or around several paragraphs (§17.5.2.29). Other consumers skip them.
pub(crate) fn controls_around<'a>(
    starts: impl Iterator<Item = &'a ContentControl>,
    ends: usize,
) -> String {
    let xml: String = starts.map(|c| control_start(c) + CONTROL_END).collect();
    let mut a = String::new();
    if !xml.is_empty() {
        a.push_str(&format!(r#" bo:controls="{}""#, escape(&xml)));
    }
    if ends > 0 {
        a.push_str(&format!(r#" bo:controls-end="{ends}""#));
    }
    a
}

/// The controls opening before `e` and how many close after it (see [`controls_around`]).
pub(crate) fn read_controls_around(e: &Element) -> (Vec<ContentControl>, u8) {
    const MAX_CONTROLS: usize = 64;
    let starts = e
        .attr(BO, "controls")
        .and_then(|xml| {
            let xml = format!(r#"<c xmlns:loext="{LOEXT}" xmlns:bo="{BO}">{xml}</c>"#);
            crate::dom::parse(xml.as_bytes(), "bo:controls").ok()
        })
        .map(|root| {
            root.children_named(LOEXT, "content-control")
                .take(MAX_CONTROLS)
                .map(control)
                .collect()
        })
        .unwrap_or_default();
    let ends = e
        .attr(BO, "controls-end")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0);
    (starts, ends)
}

/// The content control `e` (`loext:content-control`).
pub(crate) fn control(e: &Element) -> ContentControl {
    let get = |n: &str| e.attr(LOEXT, n).map(str::to_owned);
    let on = |n: &str| e.attr(LOEXT, n) == Some("true");
    let own = |n: &str| e.attr(BO, n).map(str::to_owned);
    let items = || {
        e.children_named(LOEXT, "list-item")
            .take(10_000)
            .map(|i| {
                let get = |n: &str| i.attr(LOEXT, n).unwrap_or_default().to_owned();
                (get("display-text"), get("value"))
            })
            .collect()
    };
    let state = |n: &str, default: char| {
        e.attr(LOEXT, n)
            .and_then(|s| s.chars().next())
            .unwrap_or(default)
    };
    let kind = if on("checkbox") {
        ControlKind::Checkbox {
            checked: on("checked"),
            on: state("checked-state", '\u{2612}'),
            off: state("unchecked-state", '\u{2610}'),
        }
    } else if on("combobox") {
        ControlKind::ComboBox(items())
    } else if on("drop-down") || e.child(LOEXT, "list-item").is_some() {
        ControlKind::DropDown(items())
    } else if on("date") {
        ControlKind::Date {
            format: get("date-format").unwrap_or_default(),
            full_date: get("current-date").filter(|d| !d.is_empty()),
            store_as: own("store-as"),
            lid: get("date-rfc-language-tag"),
        }
    } else if on("picture") {
        ControlKind::Picture
    } else if on("plain-text") {
        ControlKind::Text {
            multi_line: e.attr(BO, "multi-line") == Some("true"),
        }
    } else {
        match e.attr(BO, "kind") {
            Some("repeating-section") => ControlKind::RepeatingSection,
            Some("repeating-section-item") => ControlKind::RepeatingSectionItem,
            Some("group") => ControlKind::Group,
            Some("gallery") => ControlKind::Gallery {
                gallery: own("gallery").unwrap_or_default(),
                category: own("category"),
            },
            Some(k) if k == "other" || OTHER_KINDS.contains(&k) => ControlKind::Other,
            _ => ControlKind::RichText,
        }
    };
    ContentControl {
        id: get("id").and_then(|i| i.parse().ok()),
        alias: get("alias"),
        tag: get("tag"),
        kind,
        lock: get("lock").filter(|l| {
            matches!(
                l.as_str(),
                "sdtLocked" | "contentLocked" | "sdtContentLocked" | "unlocked"
            )
        }),
        placeholder: on("showing-place-holder"),
        block: e.attr(BO, "block") == Some("true"),
        props_xml: e
            .attr(BO, "kind")
            .filter(|k| OTHER_KINDS.contains(k))
            .map(|k| format!("<w:sdtPr><w:{k}/></w:sdtPr>")),
        data_binding: None,
        appearance: get("appearance")
            .filter(|a| matches!(a.as_str(), "boundingBox" | "tags" | "hidden")),
        color: get("color"),
        temporary: e.attr(BO, "temporary") == Some("true"),
    }
}
