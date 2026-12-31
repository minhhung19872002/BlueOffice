//! Recognised text of scanned pages (round 39): the pictures of a page as grey dots for the
//! recognition, its words put back as text, and the words it was not sure of.
//!
//! Searchable text is written before the page's own content in rendering mode 3 (neither filled
//! nor stroked, ISO 32000-2 §9.3.6), so it lies under the picture, which stays as it is. Its
//! font has a single empty glyph for every character and a `/ToUnicode` CMap (§9.10.3): the
//! viewer only needs the widths, and a page of text costs a few hundred bytes. Editable text is
//! drawn in a bundled face over the picture, whose letters are covered in the colour of the
//! paper. A doubtful word stands in `/Suspect <</Conf n>> BDC … EMC` (§14.6), the tag other
//! programs use for it too.
use crate::fallback::{face_data, text_width, SANS};
use crate::interp::{apply, invert, mul, TextState, IDENTITY, M};
use crate::objects::{deleted_run, hex, matrix, num, ObjectKind};
use crate::{Image, PdfDocument, RenderOptions};
use bo_render::Command;
use lopdf::{Dictionary, Object, ObjectId, Stream, StringFormat};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Resource name of the font of searchable text.
const BLANK: &str = "BoOcr";
/// The finest resolution the recognition gains from.
const BEST: f32 = 300.0;
/// Scans from this resolution on are read dot by dot: measured, making them larger blurs more
/// than it helps. Coarser ones are read better at `LARGER`.
const FINE: f32 = 145.0;
const LARGER: f32 = 200.0;
/// Less sure words than this are guesses: editable text leaves their picture on the page, and
/// they go unseen under it.
const GUESS: f32 = 30.0;
/// Most dots of a page (a sheet of 1 m² at 300 dpi and more; as in the helper program).
const MOST: f32 = 120_000_000.0;

/// The pictures of a page as grey dots, seen as the page is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct GreyPage {
    /// Dots across.
    pub width: usize,
    /// Dots down.
    pub height: usize,
    /// `width * height` bytes from the top left, 0 is black.
    pub dots: Vec<u8>,
    /// Dots per inch.
    pub dpi: u32,
}

/// A recognised word.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrWord {
    /// Left, top, right, bottom in page points.
    pub rect: [f32; 4],
    /// What it says.
    pub text: String,
    /// How sure the recognition is, 0 to 100.
    pub confidence: f32,
}

/// A recognised line.
#[derive(Debug, Clone, PartialEq)]
pub struct OcrLine {
    /// Two points of its baseline in page points, in the direction it is read.
    pub baseline: [f32; 4],
    /// Height of its small letters (x) in points.
    pub x_height: f32,
    /// Its words in reading order.
    pub words: Vec<OcrWord>,
}

/// How recognised text goes into the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OcrOutput {
    /// Unseen under the picture: it can be found, marked and copied.
    Searchable,
    /// Drawn over the covered letters of the picture: it can be edited.
    Editable,
}

/// A word the recognition was not sure of.
#[derive(Debug, Clone, PartialEq)]
pub struct Suspect {
    /// Page index.
    pub page: usize,
    /// Its number among the page's objects ([`PdfDocument::page_objects`]).
    pub object: usize,
    /// Left, top, right, bottom in page points.
    pub rect: [f32; 4],
    /// What it was taken for.
    pub text: String,
}

/// The mean grey of the dots of `img` round (`x`, `y`), `step` dots wide.
fn grey_at(img: &Image, x: f32, y: f32, step: usize) -> Option<(f32, f32)> {
    if x < 0.0 || y < 0.0 {
        return None;
    }
    let (w, h) = (img.width as usize, img.height as usize);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (cx, cy) = (x as usize, y as usize);
    if cx >= w || cy >= h {
        return None;
    }
    let (x0, y0) = (cx.saturating_sub(step / 2), cy.saturating_sub(step / 2));
    let (mut sum, mut alpha, mut n) = (0u32, 0u32, 0u32);
    for r in y0..(y0 + step).min(h) {
        for c in x0..(x0 + step).min(w) {
            let i = (r * w + c) * 4;
            let p = img.pixels.get(i..i + 4)?;
            sum += u32::from(p[0]) * 77 + u32::from(p[1]) * 151 + u32::from(p[2]) * 28;
            alpha += u32::from(p[3]);
            n += 1;
        }
    }
    let n = n.max(1) as f32;
    Some((sum as f32 / 256.0 / n, alpha as f32 / 255.0 / n))
}

/// Draw `img`, whose unit square `m` puts on the page (y down), into `page`.
fn draw(page: &mut GreyPage, img: &Image, m: M) {
    let k = page.dpi as f32 / 72.0;
    let unit = [
        1.0 / img.width as f32,
        0.0,
        0.0,
        1.0 / img.height as f32,
        0.0,
        0.0,
    ];
    let on = mul(mul(unit, m), [k, 0.0, 0.0, k, 0.0, 0.0]);
    let Some(back) = invert(on) else { return };
    let corners = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let at = corners.map(|(x, y)| apply(on, x * img.width as f32, y * img.height as f32));
    let span = |v: [f32; 4], most: usize| {
        let lo = v.iter().copied().fold(f32::MAX, f32::min).floor().max(0.0);
        let hi = v.iter().copied().fold(f32::MIN, f32::max).ceil().max(0.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let r = (lo as usize).min(most)..(hi as usize).min(most);
        r
    };
    let (cols, rows) = (
        span(at.map(|p| p.0), page.width),
        span(at.map(|p| p.1), page.height),
    );
    // Dots of the picture under one of the page: they are averaged, none is left out.
    let step = (back[0].abs() + back[2].abs()).max(back[1].abs() + back[3].abs());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let step = (step.round() as usize).clamp(1, 16);
    for r in rows {
        for c in cols.clone() {
            let (x, y) = apply(back, c as f32 + 0.5, r as f32 + 0.5);
            let seen = if back[0].abs() + back[2].abs() < 0.8 {
                // Larger than it is: between the dots, or the letters get stairs.
                between(img, x - 0.5, y - 0.5)
            } else {
                grey_at(img, x, y, step)
            };
            let Some((grey, alpha)) = seen else { continue };
            let d = &mut page.dots[r * page.width + c];
            let v = grey + f32::from(*d) * (1.0 - alpha);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let v = v.round().clamp(0.0, 255.0) as u8;
            *d = v;
        }
    }
}

fn between(img: &Image, x: f32, y: f32) -> Option<(f32, f32)> {
    let (mx, my) = (img.width as f32 - 1.0, img.height as f32 - 1.0);
    if x < -0.5 || y < -0.5 || x > mx + 0.5 || y > my + 0.5 {
        return None;
    }
    let (x, y) = (x.clamp(0.0, mx), y.clamp(0.0, my));
    let (fx, fy) = (x.fract(), y.fract());
    let (x1, y1) = ((x + 1.0).min(mx), (y + 1.0).min(my));
    let p = [
        (grey_at(img, x, y, 1)?, (1.0 - fx) * (1.0 - fy)),
        (grey_at(img, x1, y, 1)?, fx * (1.0 - fy)),
        (grey_at(img, x, y1, 1)?, (1.0 - fx) * fy),
        (grey_at(img, x1, y1, 1)?, fx * fy),
    ];
    Some(
        p.iter()
            .fold((0.0, 0.0), |s, ((g, a), w)| (s.0 + g * w, s.1 + a * w)),
    )
}

impl GreyPage {
    /// The same page after `turns` quarter turns clockwise.
    #[must_use]
    pub fn turned(&self, turns: u8) -> Self {
        let (w, h) = (self.width, self.height);
        let mut out = self.clone();
        match turns % 4 {
            0 => {}
            2 => out.dots.reverse(),
            t => {
                (out.width, out.height) = (h, w);
                for r in 0..w {
                    for c in 0..h {
                        let (x, y) = if t == 1 {
                            (r, h - 1 - c)
                        } else {
                            (w - 1 - r, c)
                        };
                        out.dots[r * h + c] = self.dots[y * w + x];
                    }
                }
            }
        }
        out
    }

    /// A point of this page seen after `turns` quarter turns, in points of the page as it was.
    #[must_use]
    pub fn unturned(&self, turns: u8, x: f32, y: f32) -> [f32; 2] {
        let k = 72.0 / self.dpi as f32;
        let (w, h) = (self.width as f32, self.height as f32);
        let (x, y) = match turns % 4 {
            0 => (x, y),
            1 => (y, h - x),
            2 => (w - x, h - y),
            _ => (w - y, x),
        };
        [x * k, y * k]
    }

    /// The shade of the paper round `rect` (page points): the median of its lighter half.
    fn paper(&self, rect: [f32; 4]) -> u8 {
        let k = self.dpi as f32 / 72.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let at = |v: f32, most: usize| ((v * k).max(0.0) as usize).min(most);
        let (x0, x1) = (at(rect[0], self.width), at(rect[2], self.width));
        let (y0, y1) = (at(rect[1], self.height), at(rect[3], self.height));
        let mut all: Vec<u8> = (y0..y1)
            .flat_map(|r| self.dots[r * self.width + x0..r * self.width + x1.max(x0)].iter())
            .copied()
            .collect();
        all.sort_unstable();
        all.get(all.len() * 3 / 4).copied().unwrap_or(255)
    }
}

/// UTF-16 codes of `text` for the font of searchable text; what does not fit is a sign for it.
fn codes(text: &str) -> Vec<u8> {
    let one = |c: char| u16::try_from(u32::from(c)).unwrap_or(0xfffd);
    text.chars().flat_map(|c| one(c).to_be_bytes()).collect()
}

/// `/ToUnicode` of codes that are the characters themselves, in ranges of one high byte.
fn plain_cmap() -> Vec<u8> {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    // The halves of pairs (D8 to DF) are no characters.
    let rows: Vec<u8> = (0..=0xff).filter(|r| !(0xd8..=0xdf).contains(r)).collect();
    for chunk in rows.chunks(100) {
        let _ = writeln!(s, "{} beginbfrange", chunk.len());
        for r in chunk {
            let _ = writeln!(s, "<{r:02X}00> <{r:02X}FF> <{r:02X}00>");
        }
        s.push_str("endbfrange\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s.into_bytes()
}

/// `Tm`, `Tz` and `Tj` of a word `codes` that starts at `at`, runs along `dir` (length 1, y
/// down) and is `width` points long.
fn word_ops(
    out: &mut Vec<u8>,
    natural: f32,
    at: [f32; 2],
    dir: [f32; 2],
    width: f32,
    to: M,
    codes: &[u8],
) {
    let up = [dir[0], dir[1], dir[1], -dir[0], at[0], at[1]];
    let stretch = (width / natural.max(0.01) * 100.0).clamp(1.0, 1000.0);
    out.extend(
        format!(
            "{} Tm {} Tz {} Tj\n",
            matrix(mul(up, to)),
            num(stretch),
            hex(codes)
        )
        .bytes(),
    );
}

/// Characters in the CMaps, spaces and signs a font has no glyph for left out.
fn clean(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfc().filter(|c| !c.is_control()).collect()
}

impl PdfDocument {
    /// The pictures of page `i` for a recognition; `None` when it has none worth looking at.
    pub fn grey_page(&mut self, i: usize) -> Result<Option<GreyPage>, String> {
        let (pw, ph) = self
            .pages
            .get(i)
            .map(|p| (p.width, p.height))
            .ok_or("no such page")?;
        let opts = RenderOptions {
            annotations: false,
            ..RenderOptions::default()
        };
        let page = self.render(i, opts)?;
        let mut on = vec![IDENTITY];
        let mut found = Vec::new();
        let mut dpi = 0.0f32;
        for c in &page.list.commands {
            let m = *on.last().unwrap_or(&IDENTITY);
            match c {
                Command::PushTransform { m: t } => on.push(mul(*t, m)),
                Command::PopTransform => {
                    on.pop();
                }
                Command::Image {
                    x, y, w, h, image, ..
                } => {
                    let Some(img) = page.images.get(image) else {
                        continue;
                    };
                    let m = mul([*w, 0.0, 0.0, *h, *x, *y], m);
                    let (across, down) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
                    // Rules, bullets and logos' shreds hold no text.
                    if across < 20.0 || down < 6.0 || img.width < 20 || img.height < 8 {
                        continue;
                    }
                    dpi = dpi.max(img.width as f32 / across * 72.0);
                    found.push((img.clone(), m));
                }
                _ => {}
            }
        }
        if found.is_empty() || pw < 1.0 || ph < 1.0 {
            return Ok(None);
        }
        let most = (MOST / (pw * ph)).sqrt() * 72.0;
        let dpi = if dpi < FINE { LARGER } else { dpi.round() };
        let dpi = dpi.min(BEST).min(most.floor()).max(1.0);
        let k = dpi / 72.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (width, height, dpi) = (
            ((pw * k).round() as usize).max(1),
            ((ph * k).round() as usize).max(1),
            dpi as u32,
        );
        let mut out = GreyPage {
            width,
            height,
            dots: vec![255; width * height],
            dpi,
        };
        for (img, m) in &found {
            let shown = img.width as f32 / m[0].hypot(m[1]).max(1.0) * 72.0;
            let clean = crate::worn40::without_stamps(img, shown);
            draw(&mut out, clean.as_ref().unwrap_or(img), *m);
        }
        crate::worn40::level(&mut out);
        Ok(Some(out))
    }

    /// The font of searchable text: one per document.
    fn blank_font(&mut self) -> Result<ObjectId, String> {
        const KEY: usize = usize::MAX;
        if let Some(&id) = self.edit.embedded.get(&KEY) {
            if self.doc.objects.contains_key(&id) {
                return Ok(id);
            }
        }
        let data = face_data(SANS).ok_or("no font to embed")?;
        let face = ttf_parser::Face::parse(data, 0).map_err(|e| e.to_string())?;
        let space = face.glyph_index(' ').ok_or("no space")?;
        let file = crate::font_subset::subset_truetype(data, &BTreeSet::from([space.0]))
            .ok_or("no font to embed")?;
        let upem = f32::from(face.units_per_em().max(1));
        let advance = face.glyph_hor_advance(space).map_or(278.0, f32::from) / upem * 1000.0;
        #[allow(clippy::cast_possible_truncation)]
        let advance = advance.round() as i64;
        let name = |s: &str| Object::Name(s.as_bytes().to_vec());
        let mut d = Dictionary::new();
        d.set("Length1", file.len() as i64);
        let file = self.add(Object::Stream(Stream::new(d, file)));
        // Every character is the glyph of the space.
        let map: Vec<u8> = space.0.to_be_bytes().repeat(0x1_0000);
        let map = self.add(Object::Stream(Stream::new(Dictionary::new(), map)));
        let mut fd = Dictionary::new();
        fd.set("Type", name("FontDescriptor"));
        fd.set("FontName", name("BOOCRA+BlueOffice-Blank"));
        fd.set("Flags", 32);
        fd.set(
            "FontBBox",
            vec![0.into(), (-210).into(), 1000.into(), 910.into()],
        );
        fd.set("ItalicAngle", 0);
        fd.set("Ascent", 750);
        fd.set("Descent", -210);
        fd.set("CapHeight", 700);
        fd.set("StemV", 80);
        fd.set("FontFile2", Object::Reference(file));
        let fd = self.add(Object::Dictionary(fd));
        let mut info = Dictionary::new();
        let text = |s: &str| Object::String(s.as_bytes().to_vec(), StringFormat::Literal);
        info.set("Registry", text("Adobe"));
        info.set("Ordering", text("Identity"));
        info.set("Supplement", 0);
        let mut cid = Dictionary::new();
        cid.set("Type", name("Font"));
        cid.set("Subtype", name("CIDFontType2"));
        cid.set("BaseFont", name("BOOCRA+BlueOffice-Blank"));
        cid.set("CIDSystemInfo", info);
        cid.set("FontDescriptor", Object::Reference(fd));
        cid.set("CIDToGIDMap", Object::Reference(map));
        cid.set("DW", advance);
        let cid = self.add(Object::Dictionary(cid));
        let tu = self.add(Object::Stream(Stream::new(Dictionary::new(), plain_cmap())));
        let mut t0 = Dictionary::new();
        t0.set("Type", name("Font"));
        t0.set("Subtype", name("Type0"));
        t0.set("BaseFont", name("BOOCRA+BlueOffice-Blank"));
        t0.set("Encoding", name("Identity-H"));
        t0.set("DescendantFonts", vec![Object::Reference(cid)]);
        t0.set("ToUnicode", Object::Reference(tu));
        let font = self.add(Object::Dictionary(t0));
        self.edit.embedded.insert(KEY, font);
        Ok(font)
    }

    /// Put `lines` into page `i`; words surer than `sure` are not marked as doubtful. Words
    /// where the page has text already are left out. Returns how many went in. `grey` is what
    /// was recognised.
    pub fn put_recognized(
        &mut self,
        i: usize,
        lines: &[OcrLine],
        how: OcrOutput,
        sure: f32,
        grey: &GreyPage,
    ) -> Result<usize, String> {
        let opts = RenderOptions {
            annotations: false,
            ..RenderOptions::default()
        };
        let there: Vec<[f32; 4]> = self
            .render(i, opts)?
            .chars
            .into_iter()
            .filter(|c| !c.text.trim().is_empty())
            .map(|c| c.rect)
            .collect();
        let free = |w: &OcrWord| {
            let (x, y) = (w.rect[0].midpoint(w.rect[2]), w.rect[1].midpoint(w.rect[3]));
            // A letter at the middle, or the gap between two of them.
            !there
                .iter()
                .any(|r| x >= r[0] - 1.0 && x <= r[2] + 1.0 && y >= r[1] && y <= r[3])
        };
        let mut lines: Vec<OcrLine> = lines.to_vec();
        for l in &mut lines {
            for w in &mut l.words {
                w.text = clean(&w.text);
            }
            l.words.retain(|w| !w.text.trim().is_empty() && free(w));
        }
        lines.retain(|l| !l.words.is_empty());
        let n = lines.iter().map(|l| l.words.len()).sum();
        if n == 0 {
            return Ok(0);
        }
        self.begin("recognize text");
        let r = if how == OcrOutput::Editable {
            let (guessed, drawn): (Vec<_>, Vec<_>) = lines
                .iter()
                .flat_map(pieces)
                .partition(|l| l.words[0].confidence < GUESS);
            self.write_recognized(i, &guessed, OcrOutput::Searchable, sure, grey)
                .and_then(|()| self.write_recognized(i, &drawn, how, sure, grey))
        } else {
            self.write_recognized(i, &lines, how, sure, grey)
        };
        self.commit();
        r.map(|()| n)
    }

    fn write_recognized(
        &mut self,
        i: usize,
        lines: &[OcrLine],
        how: OcrOutput,
        sure: f32,
        grey: &GreyPage,
    ) -> Result<(), String> {
        if lines.is_empty() {
            return Ok(());
        }
        let (_, to) = self.bases(i)?;
        let mut out = b"q\n".to_vec();
        let mut covers = Vec::new();
        let faces: Vec<usize> = match how {
            OcrOutput::Searchable => Vec::new(),
            OcrOutput::Editable => lines.iter().map(likely_face).collect(),
        };
        // One face for the page's text, as the scan has: the one most letters look like.
        let face = [0, SANS].into_iter().max_by_key(|f| {
            let of = lines.iter().zip(&faces).filter(|(_, x)| *x == f);
            of.map(|(l, _)| l.words.len()).sum::<usize>()
        });
        let face = face.unwrap_or(SANS);
        out.extend_from_slice(if how == OcrOutput::Searchable {
            b"BT 3 Tr\n" as &[u8]
        } else {
            b"BT 0 Tr 0 g\n"
        });
        for l in lines {
            let [x0, y0, x1, y1] = l.baseline;
            let len = (x1 - x0).hypot(y1 - y0).max(0.01);
            let dir = [(x1 - x0) / len, (y1 - y0) / len];
            let size = match how {
                OcrOutput::Searchable => l.x_height * 2.0,
                OcrOutput::Editable => l.x_height / x_part(face),
            }
            .clamp(1.0, 1000.0);
            for (k, w) in l.words.iter().enumerate() {
                // The gap to the next word belongs to this one, as when it was typed.
                let mut text = w.text.clone();
                let (from, to_x) = along(w.rect, [x0, y0], dir);
                let mut width = (to_x - from).max(0.5);
                if let Some(next) = l.words.get(k + 1) {
                    let gap = along(next.rect, [x0, y0], dir).0 - to_x;
                    if gap > 0.0 && how == OcrOutput::Searchable {
                        text.push(' ');
                        // The space is as wide as a letter of this font: only the word counts.
                        let n = w.text.chars().count().max(1) as f32;
                        width *= (n + 1.0) / n;
                    }
                }
                let (font, bytes, natural) = if how == OcrOutput::Searchable {
                    let f = self.blank_font()?;
                    let n = text.chars().count() as f32;
                    (
                        self.add_resource(i, b"Font", BLANK, f)?,
                        codes(&text),
                        n * size * 0.278,
                    )
                } else {
                    let (f, b) = self.embed_text(face, &text)?;
                    let natural = text_width(face, &text, size);
                    (self.add_resource(i, b"Font", "BoF", f)?, b, natural)
                };
                let at = [x0 + dir[0] * from, y0 + dir[1] * from];
                let doubt = w.confidence < sure;
                if doubt {
                    let c = num(w.confidence.clamp(0.0, 100.0).round());
                    out.extend(format!("/Suspect <</Conf {c}>> BDC ").bytes());
                }
                crate::write::object(&mut out, &Object::Name(font));
                out.extend(format!(" {} Tf ", num(size)).bytes());
                word_ops(&mut out, natural, at, dir, width, to, &bytes);
                if doubt {
                    out.extend_from_slice(b"EMC\n");
                }
            }
            if how == OcrOutput::Editable {
                covers.extend(cover(l, dir, to, grey));
            }
        }
        out.extend_from_slice(b"ET\nQ\n");
        let (sid, mut content) = self.page_stream(i)?;
        if how == OcrOutput::Searchable {
            out.append(&mut content);
            self.set_stream(sid, out);
        } else {
            content.extend(covers);
            content.append(&mut out);
            self.set_stream(sid, content);
        }
        Ok(())
    }

    /// The doubtful words of page `i` in the order of the text.
    pub fn suspects(&mut self, i: usize) -> Result<Vec<Suspect>, String> {
        let page = self.pages.get(i).ok_or("no such page")?.id;
        let d = self.doc.get_dictionary(page).map_err(|e| e.to_string())?;
        let content = crate::page_content(&self.doc, d);
        if !content.windows(8).any(|w| w == b"/Suspect") {
            return Ok(Vec::new());
        }
        let objs = self.page_objects(i)?;
        let doubtful = |(k, o): (usize, crate::PageObject)| {
            let real = o.kind == ObjectKind::Text && o.rec.suspect.is_some();
            (real && !o.text.trim().is_empty()).then(|| Suspect {
                page: i,
                object: k,
                rect: letters(&o),
                text: o.text.trim().to_owned(),
            })
        };
        Ok(objs.into_iter().enumerate().filter_map(doubtful).collect())
    }

    /// Settle doubtful words of page `i`: `Some` text is what they say, `None` takes the word
    /// out (it was no text).
    pub fn settle_suspects(
        &mut self,
        i: usize,
        words: &[(usize, Option<String>)],
    ) -> Result<(), String> {
        self.begin("recognized text");
        let r = self.settle(i, words);
        self.commit();
        r
    }

    fn settle(&mut self, i: usize, words: &[(usize, Option<String>)]) -> Result<(), String> {
        let ids: Vec<usize> = words.iter().map(|w| w.0).collect();
        let (sid, content, objs) = self.edit_page(i, &ids)?;
        let mut edits = Vec::new();
        for (k, said) in words {
            let o = &objs[*k];
            let mark = o.rec.suspect.ok_or("not a doubtful word")?;
            let ts = o.rec.text.clone().ok_or("not a text run")?;
            // The end of the marked content stays, so does a beginning.
            if !edits.iter().any(|(s, _)| *s == mark) {
                edits.push((mark, b"/Span BMC".to_vec()));
            }
            let Some(said) = said else {
                edits.push((o.rec.span, deleted_run(&o.rec).into_bytes()));
                continue;
            };
            let said = clean(said);
            if said.trim() == o.text.trim() {
                continue;
            }
            edits.push((o.rec.span, self.said_again(i, &ts, o, &said)?));
        }
        self.write_page(sid, content, edits, b"");
        Ok(())
    }

    /// The operators that show `said` in the place of text object `o`.
    fn said_again(
        &mut self,
        i: usize,
        ts: &TextState,
        o: &crate::PageObject,
        said: &str,
    ) -> Result<Vec<u8>, String> {
        let space = if o.text.ends_with(' ') { " " } else { "" };
        let new = format!("{}{space}", said.trim());
        let long = |s: &str| s.chars().count().max(1) as f32;
        let mut out = Vec::new();
        if ts.font.starts_with(BLANK.as_bytes()) {
            // As wide as before.
            let th = ts.th * 100.0 * long(&o.text) / long(&new);
            out.extend(
                format!(
                    "{} Tz {} Tj {} Tz",
                    num(th),
                    hex(&codes(&new)),
                    num(ts.th * 100.0)
                )
                .bytes(),
            );
            return Ok(out);
        }
        if let Some(b) = self.encode_in_font(i, &ts.font, &new) {
            out.extend(format!("{} Tj", hex(&b)).bytes());
            return Ok(out);
        }
        // Letters its font does not have (another program's western font).
        let face = SANS;
        let (id, b) = self.embed_text(face, &new)?;
        let font = self.add_resource(i, b"Font", "BoF", id)?;
        crate::write::object(&mut out, &Object::Name(font));
        out.extend(format!(" {} Tf {} Tj ", num(ts.size), hex(&b)).bytes());
        crate::write::object(&mut out, &Object::Name(ts.font.clone()));
        out.extend(format!(" {} Tf", num(ts.size)).bytes());
        Ok(out)
    }
}

/// The parts of a line that are guesses, and those that are not.
fn pieces(l: &OcrLine) -> Vec<OcrLine> {
    l.words
        .chunk_by(|a, b| (a.confidence < GUESS) == (b.confidence < GUESS))
        .map(|w| OcrLine {
            words: w.to_vec(),
            ..l.clone()
        })
        .collect()
}

/// The box of a text run without the blank at its end, which reaches to the next word.
fn letters(o: &crate::PageObject) -> [f32; 4] {
    let seen = o.text.trim_end().chars().count();
    if seen == 0 || o.char_boxes.len() != o.text.chars().count() {
        return o.bbox;
    }
    o.char_boxes[1..seen].iter().fold(o.char_boxes[0], |a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

/// Where `rect` begins and ends along a line through `at` in the direction `dir`.
fn along(rect: [f32; 4], at: [f32; 2], dir: [f32; 2]) -> (f32, f32) {
    let far = |x: f32, y: f32| (x - at[0]) * dir[0] + (y - at[1]) * dir[1];
    // The box stands upright: of its height only the share along the line counts, and a
    // leaning word fills its box from corner to corner.
    let (cx, cy) = (rect[0].midpoint(rect[2]), rect[1].midpoint(rect[3]));
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    let (a, b) = (dir[0].abs(), dir[1].abs());
    let len = if a >= b {
        (w - h * b).max(w * 0.5) / a.max(0.1)
    } else {
        (h - w * a).max(h * 0.5) / b.max(0.1)
    };
    let mid = far(cx, cy);
    (mid - len / 2.0, mid + len / 2.0)
}

/// Height of an x in `face`, in parts of the size.
fn x_part(face: usize) -> f32 {
    let f = face_data(face).and_then(|d| ttf_parser::Face::parse(d, 0).ok());
    let part = f.and_then(|f| Some(f32::from(f.x_height()?) / f32::from(f.units_per_em())));
    part.filter(|p| *p > 0.2).unwrap_or(0.5)
}

/// Whether the words of `l` are as wide as in a serif or in a sans serif face.
fn likely_face(l: &OcrLine) -> usize {
    let [x0, y0, x1, y1] = l.baseline;
    let len = (x1 - x0).hypot(y1 - y0).max(0.01);
    let dir = [(x1 - x0) / len, (y1 - y0) / len];
    let off = |face: usize| {
        let size = l.x_height / x_part(face);
        l.words
            .iter()
            .map(|w| {
                let (a, b) = along(w.rect, [x0, y0], dir);
                (text_width(face, &w.text, size) - (b - a)).abs()
            })
            .sum::<f32>()
    };
    if off(0) < off(SANS) {
        0
    } else {
        SANS
    }
}

/// Paper over the letters of line `l`.
fn cover(l: &OcrLine, dir: [f32; 2], to: M, grey: &GreyPage) -> Vec<u8> {
    let at = [l.baseline[0], l.baseline[1]];
    let down = [-dir[1], dir[0]];
    let (mut from, mut end) = (f32::MAX, f32::MIN);
    let (mut top, mut low) = (0.0f32, 0.0f32);
    let mut around = l.words[0].rect;
    for w in &l.words {
        let (a, b) = along(w.rect, at, dir);
        (from, end) = (from.min(a), end.max(b));
        let c = [w.rect[0].midpoint(w.rect[2]), w.rect[1].midpoint(w.rect[3])];
        let mid = (c[0] - at[0]) * down[0] + (c[1] - at[1]) * down[1];
        let half = if dir[0].abs() >= dir[1].abs() {
            w.rect[3] - w.rect[1]
        } else {
            w.rect[2] - w.rect[0]
        } / 2.0;
        (top, low) = (top.min(mid - half), low.max(mid + half));
        around = [
            around[0].min(w.rect[0]),
            around[1].min(w.rect[1]),
            around[2].max(w.rect[2]),
            around[3].max(w.rect[3]),
        ];
    }
    let pad = l.x_height * 0.15;
    let (from, end, top, low) = (from - pad, end + pad, top - pad, low + pad);
    let corner = |a: f32, d: f32| {
        let (x, y) = apply(
            to,
            at[0] + dir[0] * a + down[0] * d,
            at[1] + dir[1] * a + down[1] * d,
        );
        format!("{} {}", num(x), num(y))
    };
    let shade = num(f32::from(grey.paper(around)) / 255.0);
    format!(
        "q {shade} g {} m {} l {} l {} l h f Q\n",
        corner(from, top),
        corner(end, top),
        corner(end, low),
        corner(from, low)
    )
    .into_bytes()
}

#[cfg(test)]
#[path = "ocr39_tests.rs"]
mod tests;
