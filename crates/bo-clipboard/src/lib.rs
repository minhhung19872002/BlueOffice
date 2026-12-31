//! The system clipboard of the desktop apps.
//!
//! A copy is put there in several forms at once, best first: the apps' own (lossless) formats,
//! a web page ("HTML Format"), rich text, a picture and plain text. An own format is named by
//! its media type and listed the way browsers list the formats pages define (W3C
//! Clipboard API and events, "web custom formats"; the map is the one Chromium documents), so
//! that the desktop apps and the web version read each other's copies.
//!
//! What is read may come from any program: sizes are limited here, the content is checked by
//! whoever uses it.

mod html;
#[cfg(windows)]
mod win32;

pub use html::{html_format, html_page};

/// Largest own format that is written.
pub const MAX_OWN_WRITTEN: usize = 64 << 20;
/// Largest own format that is read.
pub const MAX_OWN_READ: usize = 64 << 20;
/// Largest web page, rich text or spreadsheet XML that is read.
pub const MAX_PAGE_READ: usize = 32 << 20;
/// Largest picture that is read (pixels of a bitmap are not compressed).
pub const MAX_PICTURE_READ: usize = 256 << 20;

/// What a copy puts on the clipboard, or what is there.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Forms {
    /// Plain text.
    pub text: Option<String>,
    /// Written: a fragment or a page. Read: the whole page, with the styles in its head and the
    /// `StartFragment` / `EndFragment` comments as its program put them there.
    pub html: Option<String>,
    /// Rich Text Format.
    pub rtf: Option<Vec<u8>>,
    /// Written: PNG. Read: PNG, or a BMP file when there is only a bitmap.
    pub picture: Option<Vec<u8>>,
    /// Device-independent bitmap (`BITMAPINFOHEADER` and pixels) for programs that do not know
    /// PNG; only written.
    pub dib: Option<Vec<u8>>,
    /// A workbook as XML ("XML Spreadsheet"); only read.
    pub xml: Option<Vec<u8>>,
    /// The document a word processor puts there with its copy ("Embed Source"): a compound file
    /// around a package; only read.
    pub document: Option<Vec<u8>>,
    /// Shapes, pictures, charts and tables as office programs share them: a package with a
    /// drawing ("Art::GVML ClipFormat").
    pub drawing: Option<Vec<u8>>,
    /// Whole slides as presentation programs share them: a small presentation ("PowerPoint 14.0
    /// Slides Package").
    pub slides: Option<Vec<u8>>,
    /// Own formats: media type and content.
    pub own: Vec<(String, String)>,
}

impl Forms {
    /// Nothing to paste.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Why the clipboard could not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Another program holds it open.
    Busy,
    /// Windows refused the content.
    Refused,
    /// No clipboard of this kind on this system.
    Unsupported,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Busy => "clipboard busy",
            Self::Refused => "clipboard refused",
            Self::Unsupported => "clipboard unsupported",
        })
    }
}

impl std::error::Error for Error {}

/// Replaces what the clipboard holds by `forms`. On an error the copy did not happen.
#[cfg(windows)]
pub fn write(forms: &Forms) -> Result<(), Error> {
    win32::write(forms)
}

/// What the clipboard holds; of the own formats those named in `own`.
#[cfg(windows)]
pub fn read(own: &[&str]) -> Result<Forms, Error> {
    win32::read(own)
}

/// Replaces what the clipboard holds by `forms`. On an error the copy did not happen.
#[cfg(not(windows))]
pub fn write(_forms: &Forms) -> Result<(), Error> {
    Err(Error::Unsupported)
}

/// What the clipboard holds; of the own formats those named in `own`.
#[cfg(not(windows))]
pub fn read(_own: &[&str]) -> Result<Forms, Error> {
    Err(Error::Unsupported)
}

/// The data in an `OBJECTDESCRIPTOR` (OleIdl.h: size, class, …) is a document of the word
/// processor that is a package: `Word.Document.12` or `Word.DocumentMacroEnabled.12`.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_document(descriptor: &[u8]) -> bool {
    const CLASSES: [[u8; 16]; 2] = [
        *b"\x9b\x4c\x75\xf4\xf5\x64\x40\x4b\x8a\xf4\x67\x97\x32\xac\x06\x07",
        *b"\x6b\x6b\xa0\x18\x3f\x2f\x2b\x4e\xa6\x11\x52\xbe\x63\x1b\x2d\x22",
    ];
    CLASSES.iter().any(|c| descriptor.get(4..20) == Some(c))
}

/// The registered format that lists the formats of pages: media type → registered name.
#[cfg_attr(not(windows), allow(dead_code))]
const WEB_MAP: &str = "Web Custom Format Map";
/// Names of the formats the map refers to begin like this.
const WEB_FORMAT: &str = "Web Custom Format";

/// The map of own formats, numbered in their order.
#[cfg_attr(not(windows), allow(dead_code))]
fn web_map(own: &[(String, String)]) -> String {
    let map: serde_json::Map<String, serde_json::Value> = own
        .iter()
        .enumerate()
        .map(|(i, (mime, _))| (mime.clone(), format!("{WEB_FORMAT}{i}").into()))
        .collect();
    serde_json::Value::Object(map).to_string()
}

/// The registered name `map` gives for `mime`.
#[cfg_attr(not(windows), allow(dead_code))]
fn in_web_map(map: &str, mime: &str) -> Option<String> {
    let map: serde_json::Value = serde_json::from_str(map).ok()?;
    let name = map.get(mime)?.as_str()?;
    // Only a name of that kind: the map does not get to choose any other format.
    let number = name.strip_prefix(WEB_FORMAT)?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then(|| name.to_owned())
}

/// A BMP file of a device-independent bitmap ([MS-WMF] 2.2.2.9; the file header is
/// `BITMAPFILEHEADER`).
#[cfg_attr(not(windows), allow(dead_code))]
fn bmp_file(dib: &[u8]) -> Option<Vec<u8>> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(*dib.get(i..i + 4)?.first_chunk()?));
    let header = u32_at(0)? as usize;
    if header < 40 || header > dib.len() {
        return None;
    }
    let bits = u16::from_le_bytes(*dib.get(14..16)?.first_chunk()?);
    let compression = u32_at(16)?;
    let used = u32_at(32)? as usize;
    let colors = match (bits, used) {
        (1..=8, 0) => 1usize << bits,
        (_, n) => n.min(256),
    };
    // BI_BITFIELDS: three masks follow the short header.
    let masks = if compression == 3 && header == 40 {
        12
    } else {
        0
    };
    let at = u32::try_from(14 + header + masks + colors * 4).ok()?;
    let mut out = Vec::with_capacity(14 + dib.len());
    out.extend(b"BM");
    out.extend(u32::try_from(14 + dib.len()).ok()?.to_le_bytes());
    out.extend([0; 4]);
    out.extend(at.to_le_bytes());
    out.extend(dib);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_names_every_own_format() {
        let own = [
            ("application/a".to_owned(), String::new()),
            ("application/b".to_owned(), String::new()),
        ];
        let map = web_map(&own);
        assert_eq!(
            in_web_map(&map, "application/b").as_deref(),
            Some("Web Custom Format1")
        );
        assert_eq!(in_web_map(&map, "application/c"), None);
    }

    #[test]
    fn a_foreign_map_cannot_name_other_formats() {
        for map in [
            "",
            "[]",
            "{\"m\":1}",
            "{\"m\":\"HTML Format\"}",
            "{\"m\":\"Web Custom Format\"}",
            "{\"m\":\"Web Custom Format Map\"}",
        ] {
            assert_eq!(in_web_map(map, "m"), None, "{map}");
        }
    }

    #[test]
    fn only_documents_are_asked_for() {
        let of = |class: &[u8]| [&[0x34, 1, 0, 0], class, &[1, 0, 0, 0]].concat();
        let word = b"\x9b\x4c\x75\xf4\xf5\x64\x40\x4b\x8a\xf4\x67\x97\x32\xac\x06\x07";
        assert!(is_document(&of(word)));
        assert!(!is_document(&of(&[0; 16])));
        assert!(!is_document(&word[..]) && !is_document(b""));
    }

    #[test]
    fn a_bitmap_becomes_a_file() {
        let mut dib = vec![0u8; 40];
        dib[0] = 40;
        dib[14] = 24;
        dib.extend([1, 2, 3, 0]);
        let file = bmp_file(&dib).expect("file");
        assert_eq!(&file[..2], b"BM");
        assert_eq!(file[10], 54);
        assert_eq!(&file[54..], [1, 2, 3, 0]);
        assert_eq!(bmp_file(&dib[..20]), None);
        dib[0] = 255;
        assert_eq!(bmp_file(&dib), None);
    }

    /// Only on build machines: it replaces what the clipboard holds.
    #[cfg(windows)]
    #[test]
    fn everything_written_is_read_back() {
        if std::env::var_os("GITHUB_ACTIONS").is_none() {
            return;
        }
        let mime = "application/x-blueoffice-blocks+json";
        let forms = Forms {
            text: Some("Tiếng Việt\r\nhai".into()),
            html: Some("<p>Tiếng Việt</p>".into()),
            rtf: Some(b"{\\rtf1 x}".to_vec()),
            picture: Some(b"\x89PNG".to_vec()),
            dib: None,
            xml: None,
            document: None,
            drawing: Some(b"PK drawing".to_vec()),
            slides: Some(b"PK slides".to_vec()),
            own: vec![(mime.into(), "{\"a\":\"ế\"}".into())],
        };
        write(&forms).expect("write");
        let back = read(&[mime, "application/none"]).expect("read");
        assert_eq!(back.text, forms.text);
        assert!(back.html.is_some_and(|h| h.contains("<p>Tiếng Việt</p>")));
        assert_eq!(back.own, forms.own);
        assert!(back.drawing.is_some_and(|d| d.starts_with(b"PK drawing")));
        assert!(back.slides.is_some_and(|d| d.starts_with(b"PK slides")));
        assert!(back.rtf.is_some_and(|r| r.starts_with(b"{\\rtf1 x}")));
        assert!(back.picture.is_some_and(|p| p.starts_with(b"\x89PNG")));
        // A copy without a form leaves none of the one before.
        write(&Forms {
            text: Some("x".into()),
            ..Forms::default()
        })
        .expect("write");
        let back = read(&[mime]).expect("read");
        assert_eq!((back.html, back.own.len()), (None, 0));
    }
}
