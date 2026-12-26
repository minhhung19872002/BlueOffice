//! PDF portfolios made and changed (round 28; ISO 32000-2 §12.3.5 Collections, §7.11.4
//! embedded files): a document with a cover page whose files are listed instead of its pages.
use super::Patch;
use crate::annot::text_obj;
use crate::PdfDocument;
use lopdf::{Dictionary, Object, StringFormat};
use std::fmt::Write as _;

/// Margin of the cover page's text and the distance of its lines, in points.
const SIDE: f32 = 56.0;
const LINE: f32 = 18.0;

impl PdfDocument {
    /// Make this document a portfolio: viewers show the list of its files with name, date and
    /// size, sorted by name.
    pub fn make_portfolio(&mut self) -> Result<(), String> {
        let columns = [("Name", "F"), ("Modified", "ModDate"), ("Size", "Size")];
        let mut schema = Dictionary::new();
        schema.set("Type", "CollectionSchema");
        for (k, (name, kind)) in columns.into_iter().enumerate() {
            let mut field = Dictionary::new();
            field.set("Type", "CollectionField");
            field.set("Subtype", kind);
            field.set("N", text_obj(name));
            field.set("O", k as i64);
            schema.set(name, field);
        }
        let mut sort = Dictionary::new();
        sort.set("Type", "CollectionSort");
        sort.set("S", "Name");
        let mut c = Dictionary::new();
        c.set("Type", "Collection");
        c.set("View", "D");
        c.set("Schema", schema);
        c.set("Sort", sort);
        self.begin("portfolio");
        self.patch(|p| {
            if let Some(root) = p.root() {
                p.set_in(root, b"Collection", Object::Dictionary(c));
            }
        });
        self.commit();
        Ok(())
    }

    /// Embed `files` (name, bytes, date of the last change as a PDF date) in the document; a
    /// name in use gets a number.
    pub fn embed_files(&mut self, files: &[(String, Vec<u8>, String)]) -> Result<(), String> {
        self.embed_in(files, 0, "")
    }

    /// [`PdfDocument::embed_files`] in folder `folder` of a portfolio (0: at the top), made
    /// `now` (a PDF date, or nothing).
    pub fn embed_in(
        &mut self,
        files: &[(String, Vec<u8>, String)],
        folder: u32,
        now: &str,
    ) -> Result<(), String> {
        // Names are free or taken in their own folder only.
        let mut taken: Vec<String> = self
            .embedded_files()
            .into_iter()
            .zip(self.folio_files())
            .filter(|(_, at)| at.folder == folder)
            .map(|(f, _)| f.name)
            .collect();
        self.begin("embed files");
        let mut list = Vec::new();
        for (name, bytes, date) in files {
            let (stem, ext) = match name.rfind('.') {
                Some(k) if k > 0 => name.split_at(k),
                _ => (name.as_str(), ""),
            };
            let mut free = name.clone();
            let mut n = 2;
            while taken.contains(&free) {
                free = format!("{stem} ({n}){ext}");
                n += 1;
            }
            let spec = self.embedded_file(&free, bytes);
            let stream = spec
                .get(b"EF")
                .and_then(Object::as_dict)
                .and_then(|d| d.get(b"F"))
                .and_then(Object::as_reference);
            if let Ok(id) = stream {
                let s = self.doc.get_object_mut(id).and_then(Object::as_stream_mut);
                if let Ok(p) = s.and_then(|s| s.dict.get_mut(b"Params")) {
                    if let Ok(p) = p.as_dict_mut() {
                        for (key, date) in [("ModDate", date.as_str()), ("CreationDate", now)] {
                            if !date.is_empty() {
                                let date = date.as_bytes().to_vec();
                                p.set(key, Object::String(date, StringFormat::Literal));
                            }
                        }
                    }
                }
            }
            let spec = self.add(Object::Dictionary(spec));
            let key = if folder == 0 {
                free.clone()
            } else {
                format!("<{folder}>{free}")
            };
            list.push(Object::String(key.into_bytes(), StringFormat::Literal));
            list.push(Object::Reference(spec));
            taken.push(free);
        }
        let mut c = Dictionary::new();
        c.set("Files", list);
        self.patch(|p| p.merge_files(&c));
        self.commit();
        Ok(())
    }

    /// Take embedded file `index` (in [`PdfDocument::embedded_files`] order) out.
    pub fn remove_embedded_file(&mut self, index: usize) -> Result<(), String> {
        let mut pairs = {
            let p = Patch::new(&self.doc);
            let names = p
                .root()
                .and_then(|r| p.dict(r))
                .and_then(|c| p.entry(c, b"Names"));
            let mut pairs = Vec::new();
            if let Some(t) = names
                .as_ref()
                .and_then(|n| n.as_dict().ok())
                .and_then(|n| n.get(b"EmbeddedFiles").ok())
            {
                p.name_pairs(t, &mut pairs, &mut std::collections::HashSet::new(), 0);
            }
            pairs
        };
        let shown = |v: &Object| self.file_stream(v).is_some();
        let at = (0..pairs.len())
            .filter(|k| shown(&pairs[*k].1))
            .nth(index)
            .ok_or("no such file")?;
        pairs.remove(at);
        let flat = pairs
            .into_iter()
            .flat_map(|(k, v)| [Object::String(k, StringFormat::Literal), v]);
        let mut tree = Dictionary::new();
        tree.set("Names", flat.collect::<Vec<_>>());
        self.begin("remove file");
        self.patch(|p| {
            let Some(root) = p.root() else { return };
            let names = p.dict(root).and_then(|c| p.entry(c, b"Names"));
            if let Some(Object::Dictionary(mut names)) = names {
                names.set("EmbeddedFiles", tree);
                p.set_in(root, b"Names", Object::Dictionary(names));
            }
        });
        self.commit();
        Ok(())
    }

    /// Write `lines` on page `index`, the first one larger: the cover page of a portfolio, for
    /// viewers that show pages only.
    pub fn write_cover(&mut self, index: usize, lines: &[String]) -> Result<(), String> {
        let sans = crate::fallback::SANS;
        let height = self.page_info(index).ok_or("no such page")?.height;
        self.begin("cover");
        let r = (|| {
            let (sid, content) = self.page_stream(index)?;
            let all = lines.join(" ");
            let (font, _) = self.embed_text(sans, &all)?;
            let font = self.add_resource(index, b"Font", "BoF", font)?;
            let font = String::from_utf8_lossy(&font).into_owned();
            let mut s = String::new();
            let mut y = height - SIDE - LINE;
            for (k, line) in lines.iter().enumerate() {
                let size = if k == 0 { 18.0 } else { 11.0 };
                let (_, bytes) = self.embed_text(sans, line)?;
                let hex = bytes.iter().fold(String::new(), |mut h, b| {
                    let _ = write!(h, "{b:02X}");
                    h
                });
                let _ = writeln!(
                    s,
                    "BT 0.13 g /{font} {size} Tf {SIDE} {y:.2} Td <{hex}> Tj ET"
                );
                y -= if k == 0 { 2.0 * LINE } else { LINE };
            }
            self.write_page(sid, content, Vec::new(), s.as_bytes());
            Ok(())
        })();
        self.commit();
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standard_fonts;

    #[test]
    fn a_portfolio_is_made_grows_and_shrinks() {
        let page = crate::edit_tests::pages_pdf(1);
        let mut d = PdfDocument::open(page, standard_fonts()).expect("opens");
        let file = |n: &str, b: &[u8]| (n.to_owned(), b.to_vec(), "D:20260102030405Z".to_owned());
        d.make_portfolio().expect("made");
        d.embed_files(&[file("b.txt", b"two"), file("a.pdf", b"one")])
            .expect("embedded");
        d.embed_files(&[file("b.txt", b"three")]).expect("embedded");
        d.write_cover(0, &["Bìa".to_owned(), "Các tệp".to_owned()])
            .expect("cover");
        let bytes = d.save().expect("saves");
        if let Some(dir) = std::env::var_os("BO_WRITE_R27") {
            let to = std::path::Path::new(&dir).join("our-portfolio28.pdf");
            std::fs::write(to, &bytes).expect("written");
        }
        let mut r = PdfDocument::open(bytes, standard_fonts()).expect("opens");
        assert!(r.is_portfolio());
        let names = |d: &PdfDocument| -> Vec<String> {
            d.embedded_files().into_iter().map(|f| f.name).collect()
        };
        assert_eq!(names(&r), ["a.pdf", "b (2).txt", "b.txt"]);
        assert!(r.embedded_files()[0].modified.contains("2026"));
        assert_eq!(r.embedded_file_bytes(1), Ok(b"three".to_vec()));
        r.remove_embedded_file(1).expect("removed");
        assert_eq!(names(&r), ["a.pdf", "b.txt"]);
        assert_eq!(r.embedded_file_bytes(1), Ok(b"two".to_vec()));
        assert!(r.remove_embedded_file(5).is_err());
        r.undo();
        assert_eq!(names(&r).len(), 3);
    }
}
