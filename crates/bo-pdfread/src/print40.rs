//! Round 40: printing to a PDF file without a driver. The pages stay what they are — text,
//! drawings and pictures — as form `XObject`s (ISO 32000-1 §8.10) placed on new sheets.
use crate::interp::mul;
use crate::{inherited, page_content, PageInfo, PdfDocument, PrintWhat, SaveOptions};
use lopdf::{Dictionary, Object, ObjectId, Stream};
use std::collections::HashMap;
use std::fmt::Write as _;

/// A page on a sheet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SheetItem {
    /// Page index.
    pub page: usize,
    /// Part of the page printed (page points, x y w h from the top left); `None` is all of it.
    pub clip: Option<[f32; 4]>,
    /// Where it goes on the paper (points, x y w h from the top left, after turning).
    pub dest: [f32; 4],
    /// Turned a quarter clockwise.
    pub turn: bool,
    /// A thin frame around it.
    pub border: bool,
    /// Marks at its corners.
    pub cut_marks: bool,
    /// A label in its top left corner.
    pub label: Option<String>,
}

/// Pages placed on paper.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imposition {
    /// Width and height of the paper in points.
    pub paper: (f32, f32),
    /// What goes on every sheet.
    pub sheets: Vec<Vec<SheetItem>>,
    /// Shades of grey.
    pub grey: bool,
    /// Parts of the pages printed.
    pub what: PrintWhat,
    /// Title of the new document.
    pub title: String,
}

fn reals(v: &[f32]) -> Object {
    Object::Array(v.iter().map(|v| Object::Real(*v)).collect())
}

fn name(n: &str) -> Object {
    Object::Name(n.as_bytes().to_vec())
}

/// From the page's own space (§8.3.2.3, y up) to its place on a sheet `high` points high.
fn placed(page: &PageInfo, i: &SheetItem, high: f32) -> [f32; 6] {
    let [x0, y0, x1, y1] = page.crop;
    // As shown, from the top left corner, y down (§7.7.3.3, Rotate).
    let (m, w, h) = match page.rotate {
        90 => ([0.0, 1.0, 1.0, 0.0, -y0, -x0], y1 - y0, x1 - x0),
        180 => ([-1.0, 0.0, 0.0, 1.0, x1, -y0], x1 - x0, y1 - y0),
        270 => ([0.0, -1.0, -1.0, 0.0, y1, x1], y1 - y0, x1 - x0),
        _ => ([1.0, 0.0, 0.0, -1.0, -x0, y1], x1 - x0, y1 - y0),
    };
    // UserUnit.
    let k = (page.width / w.max(1e-3), page.height / h.max(1e-3));
    let m = mul(m, [k.0, 0.0, 0.0, k.1, 0.0, 0.0]);
    let c = i.clip.unwrap_or([0.0, 0.0, page.width, page.height]);
    let [dx, dy, dw, dh] = i.dest;
    let (cw, ch) = (c[2].max(1e-3), c[3].max(1e-3));
    let to = if i.turn {
        let (a, b) = (dw / ch, dh / cw);
        [0.0, b, -a, 0.0, dx + a * (ch + c[1]), dy - b * c[0]]
    } else {
        let (a, b) = (dw / cw, dh / ch);
        [a, 0.0, 0.0, b, dx - a * c[0], dy - b * c[1]]
    };
    mul(mul(m, to), [1.0, 0.0, 0.0, -1.0, 0.0, high])
}

/// Frame, corner marks and label of an item.
fn extras(i: &SheetItem, high: f32) -> String {
    let mut s = String::new();
    let [x, y, w, h] = i.dest;
    let (low, top) = (high - y - h, high - y);
    if i.border {
        let _ = writeln!(s, "q 0 G 0.5 w {x:.3} {low:.3} {w:.3} {h:.3} re S Q");
    }
    if i.cut_marks {
        s.push_str("q 0 G 0.5 w\n");
        for (cx, cy, sx, sy) in [
            (x, top, 1.0, -1.0),
            (x + w, top, -1.0, -1.0),
            (x, low, 1.0, 1.0),
            (x + w, low, -1.0, 1.0),
        ] {
            let _ = writeln!(
                s,
                "{:.3} {cy:.3} m {cx:.3} {cy:.3} l {cx:.3} {:.3} l S",
                cx + 18.0 * sx,
                cy + 18.0 * sy
            );
        }
        s.push_str("Q\n");
    }
    if let Some(l) = &i.label {
        let text: String = l
            .chars()
            .filter(|c| c.is_ascii() && !c.is_control())
            .flat_map(|c| {
                let esc = matches!(c, '(' | ')' | '\\').then_some('\\');
                esc.into_iter().chain([c])
            })
            .collect();
        let _ = writeln!(
            s,
            "BT 0 g /BoF 9 Tf {:.3} {:.3} Td ({text}) Tj ET",
            x + 3.0,
            top - 11.0
        );
    }
    s
}

impl PdfDocument {
    /// The pages placed on paper as a new PDF file, with the comments and fields that print
    /// drawn into them. The document stays as it is.
    ///
    /// # Errors
    /// Something of the pages cannot be read.
    pub fn imposed(&self, how: &Imposition) -> Result<Vec<u8>, String> {
        // A copy to work on, without protection.
        let plain = crate::edit::write_document(self.sound_doc()?, SaveOptions::default(), false)?;
        let mut d = Self::open(plain.0.into_vec()?, crate::standard_fonts())?;
        d.hidden = self.hidden.clone();
        d.place_sheets(how)?;
        let info = d.add(Object::Dictionary(Dictionary::from_iter([
            ("Title", crate::annot::text_obj(&how.title)),
            ("Producer", crate::annot::text_obj("BlueEditor")),
        ])));
        d.doc.trailer.set("Info", Object::Reference(info));
        if let Some(e) = d.fault() {
            return Err(e.to_owned());
        }
        let opts = SaveOptions {
            object_streams: true,
            ..SaveOptions::default()
        };
        crate::edit::write_document(d.doc, opts, false)?
            .0
            .into_vec()
    }

    /// Take away the annotations that do not print (§12.5.3, Table 165: Hidden, Print).
    fn only_printed(&mut self, page: usize, what: PrintWhat) {
        let id = self.pages[page].id;
        let keep: Vec<Object> = self
            .annot_refs(id)
            .into_iter()
            .filter(|a| {
                let Ok(d) = self.doc.get_dictionary(*a) else {
                    return false;
                };
                let flags = d.get(b"F").and_then(Object::as_i64).unwrap_or(0);
                let kind = d.get(b"Subtype").and_then(Object::as_name).unwrap_or(b"");
                flags & 2 == 0 && flags & 4 != 0 && what.annotation(kind)
            })
            .map(Object::Reference)
            .collect();
        if let Ok(d) = self.doc.get_dictionary_mut(id) {
            d.set("Annots", keep);
        }
    }

    fn place_sheets(&mut self, how: &Imposition) -> Result<(), String> {
        let mut used: Vec<usize> = how.sheets.iter().flatten().map(|i| i.page).collect();
        used.sort_unstable();
        used.dedup();
        used.retain(|p| *p < self.pages.len());
        for &p in &used {
            self.only_printed(p, how.what);
            if !how.what.content() {
                let none = self.add(Object::Stream(Stream::new(Dictionary::new(), Vec::new())));
                let id = self.pages[p].id;
                if let Ok(d) = self.doc.get_dictionary_mut(id) {
                    d.set("Contents", Object::Reference(none));
                }
            }
        }
        self.flatten_pages(&used)?;
        if !self.layer_groups().is_empty() {
            self.flatten_layers()?;
        }
        let mut forms: HashMap<usize, ObjectId> = HashMap::new();
        for &p in &used {
            let form = self.page_form(p)?;
            forms.insert(p, form);
        }
        let font = self.add(Object::Dictionary(Dictionary::from_iter([
            ("Type", name("Font")),
            ("Subtype", name("Type1")),
            ("BaseFont", name("Helvetica")),
        ])));
        // §11.3.5.3: the saturation of grey is none, whatever colour is below.
        let grey = self.add(Object::Dictionary(Dictionary::from_iter([
            ("Type", name("ExtGState")),
            ("BM", name("Saturation")),
        ])));
        let root = self.add(Object::Null);
        let (w, h) = how.paper;
        let mut kids = Vec::new();
        for sheet in &how.sheets {
            let mut c = String::new();
            let mut x = Dictionary::new();
            for i in sheet {
                let (Some(form), Some(page)) = (forms.get(&i.page), self.pages.get(i.page)) else {
                    continue;
                };
                let key = format!("P{}", i.page + 1);
                x.set(key.clone(), Object::Reference(*form));
                let m = placed(page, i, h).map(|v| format!("{v:.5}")).join(" ");
                let [dx, dy, dw, dh] = i.dest;
                let low = h - dy - dh;
                let _ = writeln!(
                    c,
                    "q {dx:.3} {low:.3} {dw:.3} {dh:.3} re W n {m} cm /{key} Do Q"
                );
                if how.grey {
                    let _ = writeln!(
                        c,
                        "q /BoGrey gs 0.5 g {dx:.3} {low:.3} {dw:.3} {dh:.3} re f Q"
                    );
                }
                c.push_str(&extras(i, h));
            }
            let content = self.add(Object::Stream(Stream::new(
                Dictionary::new(),
                c.into_bytes(),
            )));
            let mut res = Dictionary::from_iter([
                ("XObject", Object::Dictionary(x)),
                (
                    "Font",
                    Object::Dictionary(Dictionary::from_iter([("BoF", Object::Reference(font))])),
                ),
            ]);
            let mut page = Dictionary::from_iter([
                ("Type", name("Page")),
                ("Parent", Object::Reference(root)),
                ("MediaBox", reals(&[0.0, 0.0, w, h])),
                ("Contents", Object::Reference(content)),
            ]);
            // All of it lies on its side on the paper: upright when it is read (§7.7.3.3).
            if !sheet.is_empty() && sheet.iter().all(|i| i.turn && i.label.is_none()) {
                page.set("Rotate", 270);
            }
            if how.grey {
                let gs = Dictionary::from_iter([("BoGrey", Object::Reference(grey))]);
                res.set("ExtGState", gs);
                // Blending needs one colour space for the sheet (§11.6.6).
                page.set(
                    "Group",
                    Dictionary::from_iter([
                        ("Type", name("Group")),
                        ("S", name("Transparency")),
                        ("CS", name("DeviceRGB")),
                    ]),
                );
            }
            page.set("Resources", res);
            kids.push(Object::Reference(self.add(Object::Dictionary(page))));
        }
        let count = kids.len() as i64;
        let tree = Dictionary::from_iter([
            ("Type", name("Pages")),
            ("Kids", Object::Array(kids)),
            ("Count", Object::Integer(count)),
        ]);
        self.doc.objects.insert(root, Object::Dictionary(tree));
        let catalog = self.add(Object::Dictionary(Dictionary::from_iter([
            ("Type", name("Catalog")),
            ("Pages", Object::Reference(root)),
        ])));
        self.doc.trailer.set("Root", Object::Reference(catalog));
        Ok(())
    }

    /// A page as a form: what its content draws, cut to its visible part.
    fn page_form(&mut self, page: usize) -> Result<ObjectId, String> {
        let p = self.pages.get(page).ok_or("no such page")?.clone();
        let dict = self.doc.get_dictionary(p.id).map_err(|e| e.to_string())?;
        let content = page_content(&self.doc, dict);
        let res = inherited(&self.doc, dict, b"Resources").cloned();
        let group = dict.get(b"Group").ok().cloned();
        let mut form = Dictionary::from_iter([
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", reals(&p.crop)),
            (
                "Resources",
                res.unwrap_or_else(|| Object::Dictionary(Dictionary::new())),
            ),
        ]);
        form.set(
            "Group",
            group.unwrap_or_else(|| {
                Object::Dictionary(Dictionary::from_iter([
                    ("Type", name("Group")),
                    ("S", name("Transparency")),
                ]))
            }),
        );
        let form = self.add(Object::Stream(Stream::new(form, Vec::new())));
        self.set_stream(form, content);
        Ok(form)
    }
}

#[cfg(test)]
#[path = "print40_tests.rs"]
mod tests;
