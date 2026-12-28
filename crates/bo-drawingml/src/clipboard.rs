//! Charts and diagrams on the clipboard, for all three apps: the package office programs put in
//! the `o:gfxdata` of a shape in a web page (ECMA-376 Part 4, §19.2.2.6 gfxdata), in the picture
//! of an RTF and on the clipboard itself. It holds a drawing (`a:graphic` with a locked canvas,
//! Part 1, §20.3.2.1) and the parts of its frames; forms found by looking at copies of own files.
//!
//! What goes out holds the object only: of a chart's workbook just the cells it shows, nothing
//! filtered out, no links and no paths. What comes in is untrusted: it is read within limits,
//! nothing outside it is named afterwards, and an object of which something is missing is left out.

use crate::dom;
use bo_model::slide::{XmlElement, XmlNode};
use bo_opc::xml::escape;
use bo_opc::{
    embedded_book, resolve_target, EmbeddedBook, Limits, Package, Relationship, TargetMode,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

const NS_A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const NS_CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
const NS_DIAGRAM: &str = "http://schemas.openxmlformats.org/drawingml/2006/diagram";
const NS_CANVAS: &str = "http://schemas.openxmlformats.org/drawingml/2006/lockedCanvas";
const NS_CT: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
/// [MS-ODRAWXML] §2.6.1.
const REL_DIAGRAM_DRAWING: &str =
    "http://schemas.microsoft.com/office/2007/relationships/diagramDrawing";
const DRAWING: &str = "/clipboard/drawings/drawing1.xml";
const THEME: &str = "/clipboard/theme/theme1.xml";

/// Limits of a package that is read. A copy is one object, not a file.
pub const LIMITS: Limits = Limits {
    max_entries: 500,
    max_part_size: 64 << 20,
    max_total_size: 128 << 20,
    max_ratio: 200,
};
/// Largest package that is read or written.
pub const MAX_BYTES: usize = 32 << 20;
/// Most frames of a package.
const MAX_FRAMES: usize = 100;
/// Deepest chain of parts using parts.
const MAX_DEPTH: usize = 4;
/// Most cells of the workbook of a chart.
const MAX_CELLS: usize = 200_000;
/// Largest side of an object in EMU (56 inches).
const MAX_SIDE: i64 = 51_206_400;
/// Kinds of pictures and their content types.
const PICTURES: [(&str, &str); 10] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("bmp", "image/bmp"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("emf", "image/x-emf"),
    ("wmf", "image/x-wmf"),
    ("svg", "image/svg+xml"),
];

/// What an object is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A chart (Part 1, §21.2); its part.
    Chart,
    /// A diagram (§21.4): data, layout, style, colours and, when there is one, its drawing.
    Diagram,
}

/// A part with its relationships.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct File {
    /// Content.
    pub data: Vec<u8>,
    /// Content type.
    pub content_type: String,
    /// Relationships to parts of the same object; the targets are absolute part names.
    pub rels: Vec<Relationship>,
}

/// A chart or a diagram with all its parts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// Chart or diagram.
    pub kind: Kind,
    /// Its name.
    pub name: String,
    /// Alternative text.
    pub description: String,
    /// Width in EMU.
    pub width: i64,
    /// Height in EMU.
    pub height: i64,
    /// The names of its own parts, in the order [`Kind`] gives.
    pub parts: Vec<String>,
    /// All its parts by name.
    pub files: BTreeMap<String, File>,
}

/// Where the parts of an object are.
pub struct Source<'a> {
    /// Content of a part.
    pub bytes: &'a dyn Fn(&str) -> Option<Vec<u8>>,
    /// Relationships of a part.
    pub rels: &'a dyn Fn(&str) -> Vec<Relationship>,
}

/// Last segment of a relationship type.
fn kind_of(rel_type: &str) -> &str {
    rel_type.rsplit('/').next().unwrap_or(rel_type)
}

fn ext(name: &str) -> String {
    let file = name.rsplit('/').next().unwrap_or(name);
    file.rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// An address a click may go to; paths and addresses inside a network are none.
fn web_address(target: &str) -> bool {
    let low = target.trim().to_ascii_lowercase();
    ["http://", "https://", "mailto:"]
        .iter()
        .any(|p| low.starts_with(p))
}

fn each_element(el: &mut XmlElement, f: &mut dyn FnMut(&mut XmlElement)) {
    f(el);
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            each_element(e, f);
        }
    }
}

/// Take out the elements `gone` returns `true` for.
fn drop_elements(el: &mut XmlElement, gone: &dyn Fn(&XmlElement) -> bool) {
    el.children.retain(|c| match c {
        XmlNode::Element(e) => !gone(e),
        XmlNode::Text(_) => true,
    });
    for c in &mut el.children {
        if let XmlNode::Element(e) = c {
            drop_elements(e, gone);
        }
    }
}

/// Every relationship `el` names is in `ids`, and relationships have the prefix `r` only.
fn refs_known(el: &XmlElement, ids: &BTreeSet<&str>) -> bool {
    el.attrs.iter().all(|(k, v)| {
        if v == NS_R && k.starts_with("xmlns") {
            return k == "xmlns:r";
        }
        !k.starts_with("r:") || v.is_empty() || ids.contains(v.as_str())
    }) && el.elements().all(|c| refs_known(c, ids))
}

/// Collects the parts of an object under new names.
struct Collector<'a> {
    from: &'a Source<'a>,
    /// The object leaves this app.
    out: bool,
    files: BTreeMap<String, File>,
    pictures: BTreeMap<String, String>,
}

impl Collector<'_> {
    fn free(&self, make: &dyn Fn(usize) -> String) -> String {
        let mut n = 1;
        while self.files.contains_key(&make(n)) {
            n += 1;
        }
        make(n)
    }

    fn picture(&mut self, old: &str) -> Option<String> {
        if let Some(n) = self.pictures.get(old) {
            return Some(n.clone());
        }
        let e = ext(old);
        let content_type = PICTURES.iter().find(|p| p.0 == e)?.1;
        let data = (self.from.bytes)(old)?;
        let name = self.free(&|n| format!("/clipboard/media/image{n}.{e}"));
        let file = File {
            data,
            content_type: content_type.into(),
            rels: Vec::new(),
        };
        self.files.insert(name.clone(), file);
        self.pictures.insert(old.to_owned(), name.clone());
        Some(name)
    }

    /// The workbook of a chart that comes in. One with macros or of another kind is left there.
    fn book(&mut self, old: &str) -> Option<String> {
        let data = (self.from.bytes)(old)?;
        if embedded_book(&data) != EmbeddedBook::Known("xlsx") {
            return None;
        }
        Some(self.add_book(data))
    }

    fn add_book(&mut self, data: Vec<u8>) -> String {
        let name =
            self.free(&|n| format!("/clipboard/embeddings/Microsoft_Excel_Worksheet{n}.xlsx"));
        let file = File {
            data,
            content_type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
                .into(),
            rels: Vec::new(),
        };
        self.files.insert(name.clone(), file);
        name
    }

    /// Part `old` and what it uses as `name`; `None` when something it shows is not there.
    fn xml(&mut self, old: &str, name: &str, content_type: &str, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH || self.files.len() > LIMITS.max_entries {
            return None;
        }
        let mut el = dom::parse(&(self.from.bytes)(old)?, old).ok()?;
        // The name is taken before the parts it uses look for theirs.
        self.files.insert(name.to_owned(), File::default());
        let mut rels: Vec<Relationship> = Vec::new();
        for r in (self.from.rels)(old) {
            let kind = kind_of(&r.rel_type);
            if r.mode == TargetMode::External {
                // Nothing outside is named by what came in.
                if self.out && kind == "hyperlink" && web_address(&r.target) {
                    rels.push(r);
                }
                continue;
            }
            let child = resolve_target(old, &r.target);
            let part = match kind {
                "image" => self.picture(&child),
                "package" if !self.out => self.book(&child),
                "chartStyle" => self.child(
                    &child,
                    &|n| format!("/clipboard/charts/style{n}.xml"),
                    "application/vnd.ms-office.chartstyle+xml",
                    depth,
                ),
                "chartColorStyle" => self.child(
                    &child,
                    &|n| format!("/clipboard/charts/colors{n}.xml"),
                    "application/vnd.ms-office.chartcolorstyle+xml",
                    depth,
                ),
                "chartUserShapes" => self.child(
                    &child,
                    &|n| format!("/clipboard/drawings/shapes{n}.xml"),
                    "application/vnd.openxmlformats-officedocument.drawingml.chartshapes+xml",
                    depth,
                ),
                "themeOverride" => self.child(
                    &child,
                    &|n| format!("/clipboard/theme/themeOverride{n}.xml"),
                    "application/vnd.openxmlformats-officedocument.themeOverride+xml",
                    depth,
                ),
                _ => None,
            };
            if let Some(target) = part {
                rels.push(Relationship { target, ..r });
            }
        }
        if content_type.ends_with("drawingml.chart+xml") {
            self.chart(&mut el, &mut rels)?;
        }
        let ids: BTreeSet<&str> = rels.iter().map(|r| r.id.as_str()).collect();
        let known = |e: &XmlElement| {
            e.attr("r:id")
                .is_none_or(|i| i.is_empty() || ids.contains(i))
        };
        drop_elements(&mut el, &|e| {
            matches!(e.local(), "hlinkClick" | "hlinkHover" | "hlinkMouseOver") && !known(e)
        });
        each_element(&mut el, &mut |e| {
            // §20.1.8.13 blip: the picture itself is there, the file it was taken from is not.
            if e.attr("r:embed").is_some_and(|v| !v.is_empty()) {
                e.attrs.retain(|(k, _)| k != "r:link");
            }
        });
        if !refs_known(&el, &ids) {
            return None;
        }
        let file = File {
            data: dom::to_part_xml(&el),
            content_type: content_type.into(),
            rels,
        };
        self.files.insert(name.to_owned(), file);
        Some(())
    }

    fn child(
        &mut self,
        old: &str,
        make: &dyn Fn(usize) -> String,
        content_type: &str,
        depth: usize,
    ) -> Option<String> {
        let name = self.free(make);
        if self.xml(old, &name, content_type, depth + 1).is_none() {
            self.files.remove(&name);
            return None;
        }
        Some(name)
    }

    /// What a chart says of its data (§21.2.2.63 externalData).
    fn chart(&mut self, el: &mut XmlElement, rels: &mut Vec<Relationship>) -> Option<()> {
        if el.local() != "chartSpace" {
            return None;
        }
        let gone: &[&str] = if self.out {
            // The pivot table and its file, the printer, and what was filtered out.
            &["pivotSource", "printSettings", "externalData"]
        } else {
            &["pivotSource", "printSettings"]
        };
        el.children.retain(|c| match c {
            XmlNode::Element(e) => !gone.contains(&e.local()),
            XmlNode::Text(_) => true,
        });
        if !self.out {
            let book =
                |e: &XmlElement| (e.attr("r:id")).is_some_and(|i| rels.iter().any(|r| r.id == i));
            el.children.retain(
                |c| !matches!(c, XmlNode::Element(e) if e.local() == "externalData" && !book(e)),
            );
            return Some(());
        }
        drop_elements(el, &|e| e.local().starts_with("filtered"));
        let mut cells = Cells::default();
        let mut sound = true;
        each_element(el, &mut |e| sound &= cells.reference(e).is_some());
        if !sound {
            return None;
        }
        let Some(book) = cells.workbook() else {
            return Some(());
        };
        let target = self.add_book(book);
        let mut id = "rIdData".to_owned();
        while rels.iter().any(|r| r.id == id) {
            id.push('x');
        }
        let p = (el.name.split_once(':')).map_or(String::new(), |(p, _)| format!("{p}:"));
        let data = dom::El::new(&format!("{p}externalData"))
            .a("xmlns:r", NS_R)
            .a("r:id", &id)
            .child(dom::El::new(&format!("{p}autoUpdate")).a("val", 0).done())
            .done();
        // §A.5.1 CT_ChartSpace: before the shapes drawn on the chart and the extensions.
        let at = (el.children.iter())
            .position(|c| {
                matches!(c, XmlNode::Element(e) if matches!(e.local(), "userShapes" | "extLst"))
            })
            .unwrap_or(el.children.len());
        el.children.insert(at, XmlNode::Element(data));
        rels.push(Relationship {
            id,
            rel_type: format!("{NS_R}/package"),
            target,
            mode: TargetMode::Internal,
        });
        Some(())
    }
}

/// A rectangle of cells: sheet, first row and column, last row and column (from 0).
type Area = (String, [u32; 4]);

/// `$B$7` (§18.17.2.3), as row and column from 0.
fn cell(text: &str) -> Option<(u32, u32)> {
    let t = text.replace('$', "");
    let split = t.find(|c: char| c.is_ascii_digit())?;
    let (letters, row) = t.split_at(split);
    if letters.is_empty() || letters.len() > 3 || !letters.bytes().all(|b| b.is_ascii_alphabetic())
    {
        return None;
    }
    let col = letters.bytes().fold(0u32, |n, b| {
        n * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1
    });
    let row: u32 = row.parse().ok()?;
    (row >= 1 && row <= 1_048_576 && col <= 16_384).then(|| (row - 1, col - 1))
}

/// The parts of `text` between commas outside quotes.
fn split_areas(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut from, mut quoted) = (0, false);
    for (i, c) in text.char_indices() {
        match c {
            '\'' => quoted = !quoted,
            ',' if !quoted => {
                out.push(&text[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&text[from..]);
    out
}

/// The cells a formula of a chart names, without the workbook they are in; `None` for a name or
/// anything else.
fn areas(formula: &str) -> Option<Vec<Area>> {
    let f = formula.trim();
    let f = f.strip_prefix('=').unwrap_or(f);
    let f = (f.strip_prefix('('))
        .and_then(|x| x.strip_suffix(')'))
        .unwrap_or(f);
    split_areas(f)
        .into_iter()
        .map(|a| {
            let (sheet, range) = a.trim().rsplit_once('!')?;
            let sheet = match sheet.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
                Some(s) => s.replace("''", "'"),
                None => sheet.to_owned(),
            };
            // §18.17.2.3: `path\[file]sheet`.
            let sheet = sheet.rsplit(']').next().unwrap_or_default().to_owned();
            let bad = |c| matches!(c, '[' | '\\' | '/' | ':' | '*' | '?');
            if sheet.is_empty() || sheet.chars().count() > 31 || sheet.contains(bad) {
                return None;
            }
            let (a, b) = range.split_once(':').unwrap_or((range, range));
            let ((r1, c1), (r2, c2)) = (cell(a)?, cell(b)?);
            Some((sheet, [r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)]))
        })
        .collect()
}

fn column(mut c: u32) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b'A' + u8::try_from(c % 26).unwrap_or(0)));
        if c < 26 {
            return out;
        }
        c = c / 26 - 1;
    }
}

fn formula(areas: &[Area]) -> String {
    let one = |(sheet, [r1, c1, r2, c2]): &Area| {
        let mut s = format!(
            "'{}'!${}${}",
            sheet.replace('\'', "''"),
            column(*c1),
            r1 + 1
        );
        if (r1, c1) != (r2, c2) {
            let _ = write!(s, ":${}${}", column(*c2), r2 + 1);
        }
        s
    };
    let all: Vec<String> = areas.iter().map(one).collect();
    match all.as_slice() {
        [one] => one.clone(),
        _ => format!("({})", all.join(",")),
    }
}

/// The cells a chart shows, from the values it keeps of them (§21.2.2.120 numCache,
/// §21.2.2.201 strCache, §21.2.2.102 multiLvlStrCache).
#[derive(Default)]
struct Cells {
    /// Sheets in the order they are named.
    sheets: Vec<(String, BTreeMap<(u32, u32), (String, usize)>)>,
    /// Number formats; the first stands for none.
    formats: Vec<String>,
    count: usize,
}

impl Cells {
    /// `el` when it is a reference with its values: its formula names no file afterwards, its
    /// values are cells. `None` when the formula cannot be read.
    fn reference(&mut self, el: &mut XmlElement) -> Option<()> {
        let Some(at) = el.children.iter().position(|c| {
            matches!(c, XmlNode::Element(e) if e.local() == "f" && e.elements().next().is_none())
        }) else {
            return Some(());
        };
        let XmlNode::Element(f) = &mut el.children[at] else {
            return Some(());
        };
        let text = f.text();
        if text.trim().is_empty() {
            return Some(());
        }
        let areas = areas(&text)?;
        f.children = vec![XmlNode::Text(formula(&areas))];
        for c in el.elements() {
            match c.local() {
                "numCache" => self.points(&areas, c, true, None)?,
                "strCache" | "dlblRangeCache" => self.points(&areas, c, false, None)?,
                "multiLvlStrCache" => {
                    let levels: Vec<&XmlElement> =
                        c.elements().filter(|e| e.local() == "lvl").collect();
                    // The first level is the one next to the values.
                    for (n, l) in levels.iter().enumerate() {
                        self.points(&areas, l, false, Some(levels.len() - 1 - n))?;
                    }
                }
                _ => {}
            }
        }
        Some(())
    }

    fn format(&mut self, code: Option<&str>) -> usize {
        let code = code.unwrap_or("General");
        if self.formats.is_empty() {
            self.formats.push("General".into());
        }
        if let Some(i) = self.formats.iter().position(|f| f == code) {
            return i;
        }
        self.formats.push(code.to_owned());
        self.formats.len() - 1
    }

    /// The points of `cache` in the cells of `areas`; `level`: their row or column there.
    fn points(
        &mut self,
        areas: &[Area],
        cache: &XmlElement,
        numbers: bool,
        level: Option<usize>,
    ) -> Option<()> {
        let sub =
            |e: &XmlElement, n: &str| (e.elements().find(|c| c.local() == n)).map(XmlElement::text);
        let all = sub(cache, "formatCode");
        for pt in cache.elements().filter(|e| e.local() == "pt") {
            let (Some(i), Some(v)) = (dom::attr_int::<u32>(pt, "idx"), sub(pt, "v")) else {
                continue;
            };
            let level = level.map(u32::try_from).transpose().ok()?;
            let Some((sheet, at)) = place(areas, i, level) else {
                continue;
            };
            self.count += 1;
            if self.count > MAX_CELLS {
                return None;
            }
            let format = if numbers {
                self.format(pt.attr("formatCode").or(all.as_deref()))
            } else {
                0
            };
            let value = match v.trim().parse::<f64>() {
                Ok(n) if numbers && n.is_finite() => format!("><v>{n}</v></c>"),
                _ => format!(
                    " t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                    escape(&v)
                ),
            };
            let same = |s: &(String, _)| s.0.to_lowercase() == sheet.to_lowercase();
            let k = self.sheets.iter().position(same).unwrap_or_else(|| {
                self.sheets.push((sheet.to_owned(), BTreeMap::new()));
                self.sheets.len() - 1
            });
            self.sheets[k].1.insert(at, (value, format));
        }
        Some(())
    }

    /// The workbook with these cells and nothing else; `None` without any.
    fn workbook(&self) -> Option<Vec<u8>> {
        const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
        const CT: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
        if self.count == 0 {
            return None;
        }
        let mut pkg = Package::new();
        let mut add = |name: &str, ct: &str, xml: String| {
            let xml =
                format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n{xml}");
            pkg.add_part(name, &format!("{CT}.{ct}+xml"), xml.into_bytes())
                .ok()
        };
        let mut list = String::new();
        let mut rels = Vec::new();
        for (n, (name, cells)) in self.sheets.iter().enumerate() {
            let n = n + 1;
            let _ = write!(
                list,
                "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
                escape(name)
            );
            rels.push(("worksheet", format!("worksheets/sheet{n}.xml")));
            let mut rows = String::new();
            let mut row = None;
            for ((r, c), (value, format)) in cells {
                if row != Some(*r) {
                    if row.is_some() {
                        rows.push_str("</row>");
                    }
                    let _ = write!(rows, "<row r=\"{}\">", r + 1);
                    row = Some(*r);
                }
                let _ = write!(rows, "<c r=\"{}{}\"", column(*c), r + 1);
                if *format > 0 {
                    let _ = write!(rows, " s=\"{format}\"");
                }
                rows.push_str(value);
            }
            if row.is_some() {
                rows.push_str("</row>");
            }
            add(
                &format!("/xl/worksheets/sheet{n}.xml"),
                "worksheet",
                format!("<worksheet xmlns=\"{MAIN}\"><sheetData>{rows}</sheetData></worksheet>"),
            )?;
        }
        rels.push(("styles", "styles.xml".into()));
        add(
            "/xl/workbook.xml",
            "sheet.main",
            format!(
                "<workbook xmlns=\"{MAIN}\" xmlns:r=\"{NS_R}\"><sheets>{list}</sheets></workbook>"
            ),
        )?;
        add("/xl/styles.xml", "styles", self.styles(MAIN))?;
        let rel = |(n, (kind, target)): (usize, &(&str, String))| Relationship {
            id: format!("rId{}", n + 1),
            rel_type: format!("{NS_R}/{kind}"),
            target: target.clone(),
            mode: TargetMode::Internal,
        };
        let rels: Vec<Relationship> = rels.iter().enumerate().map(rel).collect();
        pkg.set_relationships("/xl/workbook.xml", &rels);
        let main = ("officeDocument", "xl/workbook.xml".to_owned());
        pkg.set_relationships("/", &[rel((0, &main))]);
        pkg.write().ok()
    }

    /// §18.8: the number formats, so that dates stay dates when the data is opened.
    fn styles(&self, ns: &str) -> String {
        let own: Vec<&String> = self.formats.iter().skip(1).collect();
        let mut codes = String::new();
        let mut looks =
            "<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>".to_owned();
        for (n, code) in own.iter().enumerate() {
            let id = 164 + n;
            let _ = write!(
                codes,
                "<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>",
                escape(code)
            );
            let _ = write!(
                looks,
                "<xf numFmtId=\"{id}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>"
            );
        }
        if !own.is_empty() {
            codes = format!("<numFmts count=\"{}\">{codes}</numFmts>", own.len());
        }
        format!(
            "<styleSheet xmlns=\"{ns}\">{codes}<fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\">{looks}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
            own.len() + 1
        )
    }
}

/// The cell of point `i` in `areas`.
fn place(areas: &[Area], mut i: u32, level: Option<u32>) -> Option<(&str, (u32, u32))> {
    for (sheet, [r1, c1, r2, c2]) in areas {
        let (rows, cols) = (r2 - r1 + 1, c2 - c1 + 1);
        if let Some(l) = level {
            // Points go down when the levels lie side by side.
            let at = if i < rows && l < cols {
                (r1 + i, c1 + l)
            } else if i < cols && l < rows {
                (r1 + l, c1 + i)
            } else {
                return None;
            };
            return Some((sheet, at));
        }
        let n = rows.saturating_mul(cols);
        if i < n {
            return Some((sheet, (r1 + i / cols, c1 + i % cols)));
        }
        i -= n;
    }
    None
}

impl Object {
    /// The chart in part `chart` as it may leave the app.
    pub fn chart(chart: &str, from: &Source<'_>) -> Option<Object> {
        Self::collect(Kind::Chart, &[chart], from, true)
    }

    /// The diagram with the parts `parts` (see [`Kind::Diagram`]; the last may be empty).
    pub fn diagram(parts: &[String; 5], from: &Source<'_>) -> Option<Object> {
        let all: Vec<&str> = parts.iter().map(String::as_str).collect();
        Self::collect(Kind::Diagram, &all, from, true)
    }

    fn collect(kind: Kind, parts: &[&str], from: &Source<'_>, out: bool) -> Option<Object> {
        const DML: &str = "application/vnd.openxmlformats-officedocument.drawingml";
        let mut c = Collector {
            from,
            out,
            files: BTreeMap::new(),
            pictures: BTreeMap::new(),
        };
        let names: &[(&str, &str)] = match kind {
            Kind::Chart => &[("charts/chart1", "chart")],
            Kind::Diagram => &[
                ("diagrams/data1", "diagramData"),
                ("diagrams/layout1", "diagramLayout"),
                ("diagrams/quickStyle1", "diagramStyle"),
                ("diagrams/colors1", "diagramColors"),
                ("diagrams/drawing1", ""),
            ],
        };
        let mut own = Vec::new();
        for (old, (name, ct)) in parts.iter().zip(names) {
            if old.is_empty() {
                continue;
            }
            let name = format!("/clipboard/{name}.xml");
            let ct = if ct.is_empty() {
                "application/vnd.ms-office.drawingml.diagramDrawing+xml".to_owned()
            } else {
                format!("{DML}.{ct}+xml")
            };
            c.xml(old, &name, &ct, 0)?;
            own.push(name);
        }
        Some(Object {
            kind,
            name: String::new(),
            description: String::new(),
            width: 0,
            height: 0,
            parts: own,
            files: c.files,
        })
    }

    /// The package of this object. `theme` is the theme part of the document it is in, `colors`
    /// its colour map (§20.1.6.8 clrMap: attribute and value), empty for the usual one.
    pub fn package(&self, theme: Option<&[u8]>, colors: &[(String, String)]) -> Option<Vec<u8>> {
        let mut files = self.files.clone();
        let mut rels = Vec::new();
        let mut rel = |rel_type: String, target: &str| {
            let id = format!("rId{}", rels.len() + 1);
            rels.push(Relationship {
                id: id.clone(),
                rel_type,
                target: target.to_owned(),
                mode: TargetMode::Internal,
            });
            id
        };
        let (uri, inner) = match self.kind {
            Kind::Chart => {
                let id = rel(format!("{NS_R}/chart"), self.parts.first()?);
                let c = dom::El::new("c:chart")
                    .a("xmlns:c", NS_CHART)
                    .a("xmlns:r", NS_R)
                    .a("r:id", id)
                    .done();
                (NS_CHART, c)
            }
            Kind::Diagram => {
                let mut el = dom::El::new("dgm:relIds")
                    .a("xmlns:dgm", NS_DIAGRAM)
                    .a("xmlns:r", NS_R);
                let kinds = [
                    ("r:dm", "diagramData"),
                    ("r:lo", "diagramLayout"),
                    ("r:qs", "diagramQuickStyle"),
                    ("r:cs", "diagramColors"),
                ];
                if self.parts.len() < kinds.len() {
                    return None;
                }
                for ((attr, kind), part) in kinds.iter().zip(&self.parts) {
                    el = el.a(attr, rel(format!("{NS_R}/{kind}"), part));
                }
                if let Some(drawing) = self.parts.get(4) {
                    let id = rel(REL_DIAGRAM_DRAWING.into(), drawing);
                    let data = files.get_mut(&self.parts[0])?;
                    let mut root = dom::parse(&data.data, "data").ok()?;
                    each_element(&mut root, &mut |e| {
                        if e.local() == "dataModelExt" {
                            for (_, v) in e.attrs.iter_mut().filter(|(k, _)| k == "relId") {
                                v.clone_from(&id);
                            }
                        }
                    });
                    data.data = dom::to_part_xml(&root);
                }
                (NS_DIAGRAM, el.done())
            }
        };
        if let Some(t) = theme.and_then(|t| clipboard_theme(t, colors)) {
            rel(format!("{NS_R}/theme"), THEME);
            files.insert(
                THEME.into(),
                File {
                    data: t,
                    content_type: "application/vnd.openxmlformats-officedocument.theme+xml".into(),
                    rels: Vec::new(),
                },
            );
        }
        files.insert(
            DRAWING.into(),
            File {
                data: self.drawing(uri, inner),
                content_type: "application/vnd.openxmlformats-officedocument.drawing+xml".into(),
                rels,
            },
        );
        let mut pkg = Package::new();
        // The defaults office programs write, then a type for each part.
        let types = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"{NS_CT}\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>"
        );
        pkg.put_part(bo_opc::CONTENT_TYPES, types.into_bytes());
        pkg.set_relationships(
            "/",
            &[Relationship {
                id: "rId1".into(),
                rel_type: format!("{NS_R}/drawing"),
                target: DRAWING.trim_start_matches('/').into(),
                mode: TargetMode::Internal,
            }],
        );
        for (name, f) in files {
            pkg.add_part(&name, &f.content_type, f.data).ok()?;
            if !f.rels.is_empty() {
                let rels: Vec<Relationship> = (f.rels.into_iter())
                    .map(|mut r| {
                        if r.mode == TargetMode::Internal {
                            r.target = relative(&name, &r.target);
                        }
                        r
                    })
                    .collect();
                pkg.set_relationships(&name, &rels);
            }
        }
        pkg.write().ok().filter(|b| b.len() <= MAX_BYTES)
    }

    fn drawing(&self, uri: &str, inner: XmlElement) -> Vec<u8> {
        let (w, h) = (
            self.width.clamp(1, MAX_SIDE),
            self.height.clamp(1, MAX_SIDE),
        );
        let el = dom::El::new;
        let off = |n: &str| el(n).a("x", 0).a("y", 0).done();
        let size = |n: &str| el(n).a("cx", w).a("cy", h).done();
        let kind = match self.kind {
            Kind::Chart => "Chart 1",
            Kind::Diagram => "Diagram 1",
        };
        let name = if self.name.is_empty() {
            kind
        } else {
            &self.name
        };
        let mut about = el("a:cNvPr").a("id", 2).a("name", name);
        if !self.description.is_empty() {
            about = about.a("descr", &self.description);
        }
        let frame = el("a:graphicFrame")
            .child(
                el("a:nvGraphicFramePr")
                    .child(about.done())
                    .child(el("a:cNvGraphicFramePr").done())
                    .done(),
            )
            .child(
                el("a:graphic")
                    .child(el("a:graphicData").a("uri", uri).child(inner).done())
                    .done(),
            )
            .child(el("a:xfrm").child(off("a:off")).child(size("a:ext")).done())
            .done();
        let group = el("a:grpSpPr").child(
            el("a:xfrm")
                .child(off("a:off"))
                .child(size("a:ext"))
                .child(off("a:chOff"))
                .child(size("a:chExt"))
                .done(),
        );
        let canvas = el("lc:lockedCanvas")
            .a("xmlns:lc", NS_CANVAS)
            .child(
                el("a:nvGrpSpPr")
                    .child(el("a:cNvPr").a("id", 0).a("name", "").done())
                    .child(el("a:cNvGrpSpPr").done())
                    .done(),
            )
            .child(group.done())
            .child(frame)
            .done();
        let root = el("a:graphic")
            .a("xmlns:a", NS_A)
            .child(el("a:graphicData").a("uri", NS_CANVAS).child(canvas).done());
        dom::to_part_xml(&root.done())
    }
}

/// Relative target of part `to` from part `from` (Part 2, §9.3.4.4).
fn relative(from: &str, to: &str) -> String {
    let dir: Vec<&str> = from.split('/').collect();
    let dir = dir.split_last().map_or(&[][..], |(_, d)| d);
    let target: Vec<&str> = to.split('/').collect();
    let common = (dir.iter().zip(&target))
        .take_while(|(a, b)| a == b)
        .count();
    let mut out: Vec<&str> = vec![".."; dir.len() - common];
    out.extend(&target[common..]);
    out.join("/")
}

/// The theme of a copy (§20.1.6.3 clipboardTheme: the theme elements and the colour map). Office
/// programs do not take a package with a whole theme.
fn clipboard_theme(theme: &[u8], colors: &[(String, String)]) -> Option<Vec<u8>> {
    const MAP: [(&str, &str); 12] = [
        ("bg1", "lt1"),
        ("tx1", "dk1"),
        ("bg2", "lt2"),
        ("tx2", "dk2"),
        ("accent1", "accent1"),
        ("accent2", "accent2"),
        ("accent3", "accent3"),
        ("accent4", "accent4"),
        ("accent5", "accent5"),
        ("accent6", "accent6"),
        ("hlink", "hlink"),
        ("folHlink", "folHlink"),
    ];
    let root = dom::parse(theme, "theme").ok()?;
    let elements = root.elements().find(|e| e.local() == "themeElements")?;
    // Its pictures would have to come along.
    if !refs_known(elements, &BTreeSet::new()) {
        return None;
    }
    let known = |v: &&(String, String)| {
        let v = v.1.as_str();
        matches!(v, "dk1" | "lt1" | "dk2" | "lt2") || MAP[4..].iter().any(|m| m.1 == v)
    };
    let mut map = dom::El::new("a:clrMap");
    for (k, usual) in MAP {
        let own = colors.iter().find(|c| c.0 == k).filter(known);
        map = map.a(k, own.map_or(usual, |c| c.1.as_str()));
    }
    // The prefixes of the theme are declared on its root.
    let mut out = dom::El::new("a:clipboardTheme");
    for (k, v) in root.attrs.iter().filter(|a| a.0.starts_with("xmlns")) {
        out = out.a(k, v);
    }
    if root.attr("xmlns:a") != Some(NS_A) {
        return None;
    }
    let out = out.child(elements.clone()).child(map.done()).done();
    Some(dom::to_part_xml(&out))
}

/// The charts and diagrams of a package from the clipboard, each with parts of its own; empty when
/// there are none or it is damaged or too large.
pub fn read(bytes: &[u8]) -> Vec<Object> {
    // Zip only: a flat package has no limits of its own to be looked at first.
    if bytes.len() > MAX_BYTES || !bytes.starts_with(b"PK") {
        return Vec::new();
    }
    let Ok(pkg) = Package::read(bytes, &LIMITS) else {
        return Vec::new();
    };
    objects(&pkg).unwrap_or_default()
}

fn objects(pkg: &Package) -> Option<Vec<Object>> {
    let rels = pkg.relationships("/").ok()?;
    let main = rels
        .iter()
        // The one in an RTF names its drawing in another way.
        .find(|r| matches!(kind_of(&r.rel_type), "drawing" | "graphicFrameDoc"))
        .filter(|r| r.mode == TargetMode::Internal)?;
    let main = resolve_target("/", &main.target);
    let root = dom::parse(&pkg.part(&main)?.data, &main).ok()?;
    let rels = pkg.relationships(&main).unwrap_or_default();
    let mut frames = Vec::new();
    frames_of(&root, &mut frames);
    let from = Source {
        bytes: &|n| pkg.part(n).map(|p| p.data.clone()),
        rels: &|n| pkg.relationships(n).unwrap_or_default(),
    };
    let part = |id: &str| {
        let r = rels.iter().find(|r| r.id == id)?;
        (r.mode == TargetMode::Internal).then(|| resolve_target(&main, &r.target))
    };
    let one = |f: &XmlElement| {
        let sub = |e: &XmlElement, n: &str| e.elements().find(|c| c.local() == n).cloned();
        let data = sub(&sub(f, "graphic")?, "graphicData")?;
        let (kind, parts) = match data.attr("uri")? {
            NS_CHART => {
                let c = sub(&data, "chart")?;
                (Kind::Chart, vec![part(c.attr("r:id")?)?])
            }
            NS_DIAGRAM => {
                let ids = sub(&data, "relIds")?;
                let mut parts = Vec::new();
                for k in ["r:dm", "r:lo", "r:qs", "r:cs"] {
                    parts.push(part(ids.attr(k)?)?);
                }
                let model = dom::parse(&pkg.part(&parts[0])?.data, "data").ok()?;
                let mut id = None;
                dom_find(&model, "dataModelExt", &mut |e| {
                    id = e.attr("relId").map(str::to_owned);
                });
                let drawing = id.and_then(|i| part(&i));
                parts.push(
                    drawing
                        .filter(|d| pkg.part(d).is_some())
                        .unwrap_or_default(),
                );
                (Kind::Diagram, parts)
            }
            _ => return None,
        };
        let names: Vec<&str> = parts.iter().map(String::as_str).collect();
        let mut o = Object::collect(kind, &names, &from, false)?;
        let about = sub(&sub(f, "nvGraphicFramePr")?, "cNvPr")?;
        o.name = about.attr("name").unwrap_or_default().to_owned();
        o.description = about.attr("descr").unwrap_or_default().to_owned();
        let size = sub(&sub(f, "xfrm")?, "ext")?;
        let side = |k| dom::attr_int::<i64>(&size, k).filter(|v| (1..=MAX_SIDE).contains(v));
        (o.width, o.height) = (side("cx")?, side("cy")?);
        Some(o)
    };
    Some(frames.into_iter().filter_map(one).collect())
}

fn dom_find(el: &XmlElement, local: &str, f: &mut dyn FnMut(&XmlElement)) {
    if el.local() == local {
        f(el);
    }
    for c in el.elements() {
        dom_find(c, local, f);
    }
}

fn frames_of<'e>(el: &'e XmlElement, out: &mut Vec<&'e XmlElement>) {
    if el.local() == "graphicFrame" {
        if out.len() < MAX_FRAMES {
            out.push(el);
        }
        return;
    }
    for c in el.elements() {
        frames_of(c, out);
    }
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
