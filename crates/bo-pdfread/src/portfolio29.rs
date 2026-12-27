//! Folders, order, views and the table of contents of a PDF portfolio (round 29; ISO 32000-2
//! §12.3.5 Collections, §7.7.4 name dictionary). A folder is a dictionary in a tree under the
//! collection's `/Folders`, whose root has the number 0; a file belongs to the folder whose
//! number stands in angle brackets before its key in the `/EmbeddedFiles` name tree
//! (`<3>plan.pdf`), and to the root without one.
use super::{is_name, reference, Patch, DEPTH};
use crate::annot::text_obj;
use crate::templates::{date_text, text};
use crate::{resolve, PdfDocument};
use lopdf::{Dictionary, Object, ObjectId, StringFormat};
use std::collections::HashSet;
use std::fmt::Write as _;

/// Page key that marks a table of contents this program wrote, so that it can be replaced.
const CONTENTS: &[u8] = b"BOContents";
/// Size of such a page (A4) and its layout, in points.
const PAGE: (f32, f32) = (595.0, 842.0);
const ROW: f32 = 23.0;
const TOP: f32 = 130.0;
const EDGE: f32 = 56.0;

/// How a portfolio opens (`/Collection /View`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FolioView {
    /// `/T`: tiles, the Layout view.
    Layout,
    /// `/D`: the list, the Details view (also when nothing is said).
    #[default]
    Details,
    /// `/H`: the list is hidden and the cover sheet shows.
    Cover,
}

/// A folder of a portfolio.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolioFolder {
    /// Its number; the root (which is not listed) has 0.
    pub id: u32,
    /// The folder it is in.
    pub parent: u32,
    /// Its name.
    pub name: String,
    /// What the user wrote about it.
    pub description: String,
    /// `YYYY-MM-DD HH:MM`, empty when unknown.
    pub created: String,
    /// The last change, written the same way.
    pub modified: String,
}

/// What the views show of an embedded file beside [`crate::EmbeddedFile`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolioFile {
    /// The folder it is in.
    pub folder: u32,
    /// `YYYY-MM-DD HH:MM`, empty when unknown.
    pub created: String,
    /// Bytes of the file as stored.
    pub packed: usize,
}

/// A line of the table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentsLine {
    /// How many folders it is in.
    pub depth: usize,
    /// Name of the file or folder.
    pub text: String,
    /// It is a folder.
    pub folder: bool,
}

/// The folder number and the name in the key of an embedded file.
fn split_key(key: &str) -> (u32, &str) {
    key.strip_prefix('<')
        .and_then(|k| k.split_once('>'))
        .and_then(|(n, name)| Some((n.parse().ok()?, name)))
        .unwrap_or((0, key))
}

fn date(d: &str) -> Object {
    Object::String(d.as_bytes().to_vec(), StringFormat::Literal)
}

impl Patch<'_> {
    /// The collection dictionary, and its folder tree with the parent of each folder; the
    /// root comes first.
    fn folders(&self) -> Vec<(ObjectId, u32, u32)> {
        let root = self.root().and_then(|r| self.dict(r));
        let Some(Object::Dictionary(c)) = root.and_then(|c| self.entry(c, b"Collection")) else {
            return Vec::new();
        };
        let mut out: Vec<(ObjectId, u32, u32)> = Vec::new();
        let mut seen = HashSet::new();
        let mut todo: Vec<(ObjectId, u32, u32)> = reference(&c, b"Folders")
            .map(|r| (r, 0, 0))
            .into_iter()
            .collect();
        while let Some((id, parent, depth)) = todo.pop() {
            if depth > DEPTH || !seen.insert(id) {
                continue;
            }
            let Some(d) = self.dict(id) else { continue };
            let n = self.entry(d, b"ID").and_then(|n| n.as_i64().ok());
            let Some(n) = n.and_then(|n| u32::try_from(n).ok()) else {
                continue;
            };
            // A sibling comes after everything inside this folder.
            if let Some(r) = reference(d, b"Next").filter(|_| !out.is_empty()) {
                todo.push((r, parent, depth));
            }
            if let Some(r) = reference(d, b"Child") {
                todo.push((r, n, depth + 1));
            }
            out.push((id, n, parent));
        }
        out
    }

    /// The root folder, made when the portfolio has none.
    fn root_folder(&mut self) -> Option<ObjectId> {
        if let Some(f) = self.folders().first() {
            return Some(f.0);
        }
        let root = self.root()?;
        let Some(Object::Dictionary(mut c)) = self.entry(self.dict(root)?, b"Collection") else {
            return None;
        };
        let mut d = Dictionary::new();
        d.set("Type", "Folder");
        d.set("ID", 0);
        d.set("Name", text_obj(""));
        let id = self.add(Object::Dictionary(d));
        c.set("Folders", Object::Reference(id));
        self.set_in(root, b"Collection", Object::Dictionary(c));
        Some(id)
    }

    /// The pairs of the `/EmbeddedFiles` tree.
    fn file_pairs(&self) -> Vec<(Vec<u8>, Object)> {
        let names = self
            .root()
            .and_then(|r| self.dict(r))
            .and_then(|c| self.entry(c, b"Names"));
        let mut pairs = Vec::new();
        if let Some(Object::Dictionary(n)) = names {
            if let Ok(t) = n.get(b"EmbeddedFiles") {
                self.name_pairs(t, &mut pairs, &mut std::collections::HashSet::new(), 0);
            }
        }
        pairs
    }

    fn set_file_pairs(&mut self, pairs: Vec<(Vec<u8>, Object)>) {
        let Some(root) = self.root() else { return };
        let names = self.dict(root).and_then(|c| self.entry(c, b"Names"));
        let mut names = match names {
            Some(Object::Dictionary(n)) => n,
            _ => Dictionary::new(),
        };
        let flat = pairs
            .into_iter()
            .flat_map(|(k, v)| [Object::String(k, StringFormat::Literal), v]);
        let mut tree = Dictionary::new();
        tree.set("Names", flat.collect::<Vec<_>>());
        names.set("EmbeddedFiles", tree);
        self.set_in(root, b"Names", Object::Dictionary(names));
    }
}

impl PdfDocument {
    /// How the portfolio says it opens; `None` when it does not say.
    #[must_use]
    pub fn folio_view(&self) -> Option<FolioView> {
        let c = self.doc.catalog().ok()?.get(b"Collection").ok()?;
        let d = resolve(&self.doc, c).as_dict().ok()?;
        match resolve(&self.doc, d.get(b"View").ok()?).as_name().ok()? {
            b"T" => Some(FolioView::Layout),
            b"H" => Some(FolioView::Cover),
            b"D" => Some(FolioView::Details),
            _ => None,
        }
    }

    /// Say how the portfolio opens.
    ///
    /// # Errors
    /// When the document is no portfolio.
    pub fn set_folio_view(&mut self, v: FolioView) -> Result<(), String> {
        let name = match v {
            FolioView::Layout => "T",
            FolioView::Details => "D",
            FolioView::Cover => "H",
        };
        self.begin("portfolio view");
        let mut done = false;
        self.patch(|p| {
            let Some(root) = p.root() else { return };
            let c = p.dict(root).and_then(|d| p.entry(d, b"Collection"));
            if let Some(Object::Dictionary(mut c)) = c {
                c.set("View", name);
                p.set_in(root, b"Collection", Object::Dictionary(c));
                done = true;
            }
        });
        self.commit();
        done.then_some(()).ok_or_else(|| "no portfolio".into())
    }

    /// The portfolio's folders, each after the one it is in.
    #[must_use]
    pub fn folio_folders(&self) -> Vec<FolioFolder> {
        let p = Patch::new(&self.doc);
        let string = |d: &Dictionary, k: &[u8]| match p.entry(d, k) {
            Some(Object::String(s, _)) => text(&s),
            _ => String::new(),
        };
        p.folders()
            .into_iter()
            .skip(1)
            .filter_map(|(at, id, parent)| {
                let d = p.dict(at)?;
                Some(FolioFolder {
                    id,
                    parent,
                    name: string(d, b"Name"),
                    description: string(d, b"Desc"),
                    created: date_text(&string(d, b"CreationDate")),
                    modified: date_text(&string(d, b"ModDate")),
                })
            })
            .collect()
    }

    /// The folder, date and stored size of every embedded file, in the order of
    /// [`PdfDocument::embedded_files`].
    #[must_use]
    pub fn folio_files(&self) -> Vec<FolioFile> {
        self.name_tree(b"EmbeddedFiles")
            .into_iter()
            .filter_map(|(key, v)| {
                let (s, _) = self.file_stream(&v)?;
                let created = s
                    .dict
                    .get(b"Params")
                    .ok()
                    .and_then(|p| resolve(&self.doc, p).as_dict().ok())
                    .and_then(|p| p.get(b"CreationDate").ok())
                    .and_then(|v| resolve(&self.doc, v).as_str().ok())
                    .map(|b| date_text(&text(b)))
                    .unwrap_or_default();
                Some(FolioFile {
                    folder: split_key(&key).0,
                    created,
                    packed: self.doc.data_len(s),
                })
            })
            .collect()
    }

    /// Make a folder in folder `parent` (0: at the top); its number.
    ///
    /// # Errors
    /// When the document is no portfolio, or `parent` is not one of its folders.
    pub fn add_folio_folder(&mut self, parent: u32, name: &str, now: &str) -> Result<u32, String> {
        self.begin("new folder");
        let mut made = None;
        self.patch(|p| {
            let Some(top) = p.root_folder() else { return };
            let all = p.folders();
            let Some(owner) = all.iter().find(|f| f.1 == parent).map(|f| f.0) else {
                return;
            };
            let id = all.iter().map(|f| f.1).max().unwrap_or(0) + 1;
            let mut d = Dictionary::new();
            d.set("Type", "Folder");
            d.set("ID", i64::from(id));
            d.set("Name", text_obj(name));
            d.set("Parent", Object::Reference(owner));
            if !now.is_empty() {
                d.set("CreationDate", date(now));
                d.set("ModDate", date(now));
            }
            let new = p.add(Object::Dictionary(d));
            // The last folder beside it, or the parent itself, leads to the new one.
            let beside = all.iter().rfind(|f| f.0 != top && f.2 == parent);
            let (at, key) = beside.map_or((owner, "Child"), |f| (f.0, "Next"));
            if let Some(mut d) = p.dict(at).cloned() {
                d.set(key, Object::Reference(new));
                p.put(at, Object::Dictionary(d));
            }
            // Numbers still free (Table 159 /Free).
            if let Some(mut d) = p.dict(top).cloned() {
                d.set(
                    "Free",
                    vec![i64::from(id + 1).into(), i64::from(i32::MAX).into()],
                );
                p.put(top, Object::Dictionary(d));
            }
            made = Some(id);
        });
        self.commit();
        made.ok_or_else(|| "no such folder".into())
    }

    /// Take folder `id` out with everything in it.
    ///
    /// # Errors
    /// When there is no such folder.
    pub fn remove_folio_folder(&mut self, id: u32) -> Result<(), String> {
        self.begin("remove folder");
        let mut done = false;
        self.patch(|p| {
            let all = p.folders();
            let Some(&(at, ..)) = all.iter().find(|f| f.1 == id && id > 0) else {
                return;
            };
            let mut gone = HashSet::from([id]);
            for f in all.iter().skip(1) {
                if gone.contains(&f.2) {
                    gone.insert(f.1);
                }
            }
            let next = p.dict(at).and_then(|d| reference(d, b"Next"));
            for (other, ..) in &all {
                let Some(mut d) = p.dict(*other).cloned() else {
                    continue;
                };
                for key in [&b"Child"[..], b"Next"] {
                    if *other != at && reference(&d, key) == Some(at) {
                        match next {
                            Some(n) => d.set(key.to_vec(), Object::Reference(n)),
                            None => {
                                d.remove(key);
                            }
                        }
                    }
                }
                p.put(*other, Object::Dictionary(d));
            }
            let mut pairs = p.file_pairs();
            pairs.retain(|(k, _)| !gone.contains(&split_key(&text(k)).0));
            p.set_file_pairs(pairs);
            done = true;
        });
        self.commit();
        done.then_some(()).ok_or_else(|| "no such folder".into())
    }

    /// Describe folder `id`.
    ///
    /// # Errors
    /// When there is no such folder.
    pub fn describe_folio_folder(&mut self, id: u32, note: &str) -> Result<(), String> {
        let at = {
            let p = Patch::new(&self.doc);
            let f = p.folders().into_iter().find(|f| f.1 == id);
            f.ok_or("no such folder")?.0
        };
        self.describe(at, note);
        Ok(())
    }

    /// Describe embedded file `index` (in [`PdfDocument::embedded_files`] order).
    ///
    /// # Errors
    /// When there is no such file.
    pub fn describe_embedded_file(&mut self, index: usize, note: &str) -> Result<(), String> {
        let (at, spec) = {
            let pairs = self.name_tree(b"EmbeddedFiles");
            let mut shown = pairs.iter().filter(|(_, v)| self.file_stream(v).is_some());
            let (_, v) = shown.nth(index).ok_or("no such file")?;
            (v.as_reference().ok(), v.clone())
        };
        if let Some(at) = at {
            self.describe(at, note);
            return Ok(());
        }
        // The specification stands in the tree itself.
        self.begin("description");
        self.patch(|p| {
            let mut pairs = p.file_pairs();
            if let Some((_, Object::Dictionary(d))) = pairs.iter_mut().find(|f| f.1 == spec) {
                d.set("Desc", text_obj(note));
            }
            p.set_file_pairs(pairs);
        });
        self.commit();
        Ok(())
    }

    fn describe(&mut self, at: ObjectId, note: &str) {
        self.begin("description");
        self.patch(|p| {
            if let Some(mut d) = p.dict(at).cloned() {
                if note.is_empty() {
                    d.remove(b"Desc");
                } else {
                    d.set("Desc", text_obj(note));
                }
                p.put(at, Object::Dictionary(d));
            }
        });
        self.commit();
    }

    /// Write the portfolio's table of contents after its cover sheet, in place of the one
    /// written before; one undo step.
    ///
    /// # Errors
    /// When a page cannot be written.
    pub fn write_folio_contents(
        &mut self,
        title: &str,
        lines: &[ContentsLine],
    ) -> Result<(), String> {
        let old: Vec<usize> = (0..self.pages.len())
            .filter(|i| {
                let d = self.doc.get_dictionary(self.pages[*i].id);
                d.is_ok_and(|d| d.has(CONTENTS))
            })
            .collect();
        let mut steps = 0;
        if !old.is_empty() && old.len() < self.pages.len() {
            self.delete_pages(&old)?;
            steps += 1;
        }
        let fit = ((PAGE.1 - TOP - EDGE) / ROW) as usize;
        let first = 1.min(self.pages.len());
        let empty: [&[ContentsLine]; 1] = [&[]];
        let parts: Vec<&[ContentsLine]> = if lines.is_empty() {
            empty.to_vec()
        } else {
            lines.chunks(fit).collect()
        };
        for (at, part) in (first..).zip(parts) {
            self.insert_blank_page(at, PAGE.0, PAGE.1)?;
            self.begin("contents");
            let r = self.folio_page(at, title, part);
            self.commit();
            r?;
            steps += 2;
        }
        self.merge_last_steps(steps);
        Ok(())
    }

    fn folio_page(
        &mut self,
        index: usize,
        title: &str,
        lines: &[ContentsLine],
    ) -> Result<(), String> {
        let sans = crate::fallback::SANS;
        let id = self.pages.get(index).ok_or("no such page")?.id;
        let (sid, content) = self.page_stream(index)?;
        let all = lines.iter().fold(title.to_owned(), |s, l| s + &l.text);
        let (font, _) = self.embed_text(sans, &all)?;
        let font = self.add_resource(index, b"Font", "BoF", font)?;
        let font = String::from_utf8_lossy(&font).into_owned();
        let mut s = String::new();
        let mut put = |doc: &mut Self, t: &str, size: f32, x: Option<f32>, y: f32, ink: &str| {
            let w = crate::fallback::text_width(sans, t, size);
            // Long names end at the edge.
            let mut t = t.to_owned();
            let left = x.unwrap_or(((PAGE.0 - w) / 2.0).max(EDGE));
            while crate::fallback::text_width(sans, &t, size) > PAGE.0 - EDGE - left
                && t.chars().count() > 1
            {
                t = t.trim_end_matches('…').to_owned();
                t.pop();
                t.push('…');
            }
            let (_, bytes) = doc.embed_text(sans, &t)?;
            let hex = bytes.iter().fold(String::new(), |mut h, b| {
                let _ = write!(h, "{b:02X}");
                h
            });
            let _ = writeln!(
                s,
                "BT {ink} rg /{font} {size} Tf {left:.2} {:.2} Td <{hex}> Tj ET",
                PAGE.1 - y
            );
            Ok::<(), String>(())
        };
        put(self, title, 25.0, None, 80.0, "0 0.13 0.38")?;
        let mut boxes = format!(
            "0 0.44 0.75 rg {EDGE} {:.2} {:.2} 4 re f\n",
            PAGE.1 - 104.0,
            PAGE.0 - 2.0 * EDGE
        );
        for (k, l) in lines.iter().enumerate() {
            let y = TOP + ROW * k as f32;
            let face = if l.folder {
                "0.85 0.9 0.94"
            } else {
                "0.95 0.96 0.98"
            };
            let _ = writeln!(
                boxes,
                "{face} rg {EDGE} {:.2} {:.2} {ROW} re f",
                PAGE.1 - y - ROW,
                PAGE.0 - 2.0 * EDGE
            );
            let x = EDGE + 20.0 + 16.0 * l.depth.min(12) as f32;
            let (size, ink) = if l.folder {
                (12.0, "0.1 0.29 0.5")
            } else {
                (10.5, "0.2 0.2 0.2")
            };
            put(self, &l.text, size, Some(x), y + 15.5, ink)?;
        }
        boxes.push_str(&s);
        self.write_page(sid, content, Vec::new(), boxes.as_bytes());
        self.patch(|p| {
            if let Some(mut d) = p.dict(id).cloned().filter(|d| is_name(d, b"Type", b"Page")) {
                d.set(CONTENTS.to_vec(), true);
                p.put(id, Object::Dictionary(d));
            }
        });
        Ok(())
    }

    /// Whether pages `pick` (all: `None`) of the file `bytes` bring form fields whose names
    /// this document already uses; inserting them gives them new names.
    #[must_use]
    pub fn field_names_clash(&self, bytes: &[u8], pick: Option<&[usize]>) -> bool {
        if !self.has_fields() {
            return false;
        }
        let Ok(other) = Self::open(bytes.to_vec(), crate::standard_fonts()) else {
            return false;
        };
        if !other.has_fields() {
            return false;
        }
        let first = |n: &str| n.split('.').next().unwrap_or_default().to_owned();
        let own: HashSet<String> = self.form_fields().iter().map(|f| first(&f.name)).collect();
        other
            .form_fields()
            .iter()
            .filter(|f| pick.is_none_or(|p| p.contains(&f.page)))
            .any(|f| own.contains(&first(&f.name)))
    }

    /// The document's XMP metadata packet as text (§14.3.2), when it has one.
    #[must_use]
    pub fn xmp_text(&self) -> Option<String> {
        self.xmp18()
    }
}

#[cfg(test)]
#[path = "portfolio29_tests.rs"]
mod tests;
