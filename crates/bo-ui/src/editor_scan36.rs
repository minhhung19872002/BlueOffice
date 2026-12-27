//! Round 36: From Scanner — pages from a scanner as a new document, into the document, or into
//! the list of Combine Files. The host shows the system's own scan window and sends the pictures
//! (`scan36`), then `scan36done`; after each go more pages can be scanned.
use crate::editor_ask29::Put29;
use crate::editor_dlg8::FormWhat;
use crate::editor_form8::{button, label, Form, On};
use crate::editor_more::blank_pdf_sized;
use crate::editor_policies36::Dlg36;
use crate::editor_scan38::{treated, Preset};
use crate::editor_window::EditorWindow;
use crate::reader_window::ReaderRequest;
use bo_pdfread::{NewImage, PdfDocument, SaveOptions};
use bo_raster::codecs;

/// Where the pages go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum To {
    /// A new document.
    #[default]
    New,
    /// Before this page of the document.
    Page(usize),
    /// The list of Combine Files.
    Combine,
}

#[derive(Default)]
pub(crate) struct Scan36 {
    to: To,
    /// Scanned pages, a PDF each.
    pages: Vec<Vec<u8>>,
    /// A picture could not be read.
    bad: bool,
    /// What the preset does with them.
    preset: Option<Preset>,
    /// Blank pages it left out.
    blank: usize,
}

/// Dots per inch the file says it was scanned at (JFIF 1.02; PNG §11.3.5.3 pHYs; BMP info
/// header), 0 when it does not.
fn said_dpi(b: &[u8]) -> f32 {
    let be =
        |i: usize| -> Option<u32> { Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?)) };
    let inch = 0.0254;
    let dpi = if b.starts_with(b"BM") {
        let v: Option<[u8; 4]> = b.get(38..42).and_then(|v| v.try_into().ok());
        v.map(|v| u32::from_le_bytes(v) as f32 * inch)
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF, 0xE0]) && b.get(6..10) == Some(b"JFIF") {
        let x = b
            .get(14..16)
            .map(|v| f32::from(u16::from_be_bytes([v[0], v[1]])));
        match b.get(13) {
            Some(1) => x,
            Some(2) => x.map(|x| x * 2.54),
            _ => None,
        }
    } else if b.starts_with(&[0x89, b'P', b'N', b'G']) {
        // The chunk stands before the first IDAT.
        let mut at = 8;
        loop {
            let (Some(len), Some(kind)) = (be(at), b.get(at + 4..at + 8)) else {
                break None;
            };
            if kind == b"pHYs" {
                let metre = b.get(at + 16) == Some(&1);
                break be(at + 8).filter(|_| metre).map(|v| v as f32 * inch);
            }
            if kind == b"IDAT" {
                break None;
            }
            let Some(next) = usize::try_from(len)
                .ok()
                .and_then(|n| at.checked_add(n + 12))
            else {
                break None;
            };
            at = next;
        }
    } else {
        None
    };
    dpi.filter(|d| d.is_finite() && *d > 0.0).unwrap_or(0.0)
}

/// Resolution to give a picture `w` pixels wide. One without it, or with the 72 or 96 a program
/// writes when it does not know, is taken for a sheet of A4 or Letter.
fn dpi_of(b: &[u8], w: u32) -> f32 {
    let said = said_dpi(b);
    let sheet = w as f32 / 8.3;
    if said > 97.0 || (said > 0.0 && sheet < 110.0) {
        return said;
    }
    [
        75.0, 100.0, 150.0, 200.0, 240.0, 300.0, 400.0, 600.0, 1200.0,
    ]
    .into_iter()
    .min_by(|a: &f32, b| (a - sheet).abs().total_cmp(&(b - sheet).abs()))
    .unwrap_or(200.0)
}

/// Grey scans stay exact; colour ones are kept as JPEG, which is far smaller.
fn packed(img: codecs::Rgba) -> Option<Vec<u8>> {
    let colour = |p: &[u8]| {
        let (hi, lo) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        hi - lo > 24
    };
    let some = img.pixels.chunks_exact(4).step_by(7).filter(|p| colour(p));
    let n = img.pixels.len() / 28;
    if some.count() * 500 > n {
        bo_raster::jpeg::encode(&img, 88)
    } else {
        bo_raster::rgba_to_png(img)
    }
}

/// The page of `b` as `p` wants it, none in it when it is left out as blank.
fn preset_pdf(b: &[u8], p: &Preset) -> Result<Option<Vec<u8>>, ()> {
    let img = if codecs::kind(b).is_some() {
        codecs::decode(b).ok_or(())?
    } else {
        let (width, height, pixels) = bo_raster::decode_premultiplied(b).ok_or(())?;
        codecs::Rgba {
            width,
            height,
            pixels,
        }
    };
    let dpi = dpi_of(b, img.width);
    let Some((img, dpi)) = treated(img, dpi, p) else {
        return Ok(None);
    };
    let (w, h) = (
        img.width as f32 * 72.0 / dpi,
        img.height as f32 * 72.0 / dpi,
    );
    let picture = packed(img).ok_or(())?;
    sheet_pdf(&picture, w, h).map(Some).ok_or(())
}

/// A page of the size of the sheet with the scanned picture `b` on it.
pub(crate) fn scan_pdf(b: &[u8]) -> Option<Vec<u8>> {
    let made;
    let picture = if codecs::kind(b).is_some() {
        made = packed(codecs::decode(b)?)?;
        &made
    } else {
        b
    };
    let (w, h) = bo_pdfread::image_size(picture)?;
    let k = 72.0 / dpi_of(b, w);
    sheet_pdf(picture, w as f32 * k, h as f32 * k)
}

fn sheet_pdf(picture: &[u8], pw: f32, ph: f32) -> Option<Vec<u8>> {
    let mut doc = PdfDocument::open(blank_pdf_sized(pw, ph), bo_pdfread::standard_fonts()).ok()?;
    doc.add_image(0, [0.0, 0.0, pw, ph], NewImage(picture))
        .ok()?;
    doc.save_full(SaveOptions::default()).ok()
}

/// The pages as one file.
fn joined(pages: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    let (first, rest) = pages.split_first().ok_or("no pages")?;
    if rest.is_empty() {
        return Ok(first.clone());
    }
    let mut doc = PdfDocument::open(first.clone(), bo_pdfread::standard_fonts())?;
    for p in rest {
        doc.append_pdf(p)?;
    }
    doc.save_full(SaveOptions::default())
}

impl EditorWindow {
    /// From Scanner in one of its places; false when `cmd` is another one.
    pub(crate) fn scan36_command(&mut self, cmd: &str) -> bool {
        let mut preset = None;
        let to = match cmd {
            "ed.scanner" => {
                self.scan_menu38("ed.scanner");
                return true;
            }
            "conv.scanner" => {
                self.scan_menu38("conv.scanner");
                return true;
            }
            "scan38.manage" => {
                self.manage38();
                return true;
            }
            "scan38.go" => To::New,
            c if c.starts_with("scan38.use.") => {
                preset = self.preset38(c);
                To::New
            }
            "org9.insertScanner" => To::Page(self.insert_at()),
            "comb9.addScanner" => To::Combine,
            _ => return false,
        };
        self.scan36 = Scan36 {
            to,
            preset,
            ..Scan36::default()
        };
        self.push(ReaderRequest::Command("host.scan".into()));
        true
    }

    /// A scanned picture, or the end of them (with what went wrong).
    pub(crate) fn scan36_picked(&mut self, purpose: &str, bytes: &[u8]) -> bool {
        match purpose {
            "scan36" => {
                let page = match &self.scan36.preset {
                    Some(p) => preset_pdf(bytes, p),
                    None => scan_pdf(bytes).map(Some).ok_or(()),
                };
                match page {
                    Ok(Some(p)) => self.scan36.pages.push(p),
                    Ok(None) => self.scan36.blank += 1,
                    Err(()) => self.scan36.bad = true,
                }
            }
            "scan36done" => {
                let mut said = String::from_utf8_lossy(bytes).into_owned();
                if said == "none" {
                    said = self.t("pdfScan36.none");
                } else if std::mem::take(&mut self.scan36.bad) {
                    said = self.t("pdfScan36.unread");
                }
                let asks = self.scan36.preset.as_ref().is_none_or(|p| p.more);
                if said.is_empty() && self.scan36.blank > 0 {
                    let n = self.scan36.blank.to_string();
                    said = self.t("pdfScan38.left").replace("{{n}}", &n);
                } else if said.is_empty() && !asks && !self.scan36.pages.is_empty() {
                    self.keep36();
                    return true;
                }
                if self.scan36.pages.is_empty() {
                    // Cancelled, or nothing came.
                    if !said.is_empty() {
                        self.notice36(self.t("pdfScan36.title"), said);
                    }
                    return true;
                }
                self.ask_more36(&said);
            }
            _ => return false,
        }
        true
    }

    fn ask_more36(&mut self, said: &str) {
        let n = self.scan36.pages.len().to_string();
        let line = self.t("pdfScan36.count").replace("{{n}}", &n);
        let mut c = vec![
            label(24.0, 64.0, line),
            label(24.0, 92.0, said.to_owned()),
            button(
                "more",
                [106.0, 122.0, 140.0, 28.0],
                self.t("pdfScan36.more"),
                On::Always,
            ),
            button(
                "ok",
                [254.0, 122.0, 91.0, 28.0],
                self.t("pdfScan36.done"),
                On::Always,
            ),
        ];
        c.push(button(
            "cancel",
            [353.0, 122.0, 91.0, 28.0],
            self.t("pdfReader.cancel"),
            On::Always,
        ));
        let f = Form::new(self.t("pdfScan36.title"), (468.0, 168.0), c);
        self.form8.push((f, FormWhat::D36(Dlg36::Scan)));
    }

    /// Buttons of the dialog after a go.
    pub(crate) fn scan36_button(&mut self, id: &str) {
        self.form8.pop();
        match id {
            "more" => self.push(ReaderRequest::Command("host.scan".into())),
            "ok" => self.keep36(),
            _ => self.scan36 = Scan36::default(),
        }
    }

    /// The scanned pages go where they are wanted.
    fn keep36(&mut self) {
        let s = std::mem::take(&mut self.scan36);
        let name = format!("{}.pdf", self.t("pdfScan36.name"));
        match (joined(&s.pages), s.to) {
            (Ok(bytes), To::New) => {
                self.push(ReaderRequest::OpenDocument { name, bytes });
            }
            (Ok(bytes), To::Page(at)) => {
                let at = Some(at);
                self.put29(Put29::Insert { at, name }, bytes);
            }
            (Ok(bytes), To::Combine) => {
                self.combine9_file_picked("combine9", &name, &bytes);
            }
            (Err(e), _) => self.set_status(&e),
        }
    }
}

#[cfg(test)]
#[path = "editor_scan36_tests.rs"]
mod tests;
