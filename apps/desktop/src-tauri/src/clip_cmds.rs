//! The system clipboard: a copy in all its forms at once, and what is there to paste
//! (`DesktopClipboard` in `packages/platform`). A web view cannot do this by itself: it neither
//! writes rich text nor reads a page with its styles or a workbook as XML.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use bo_clipboard::Forms;
use serde::{Deserialize, Serialize};

/// Largest side of a picture that is also written as a bitmap.
const MAX_SIDE: u32 = 8192;

/// A form of the apps' own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    mime: String,
    data: String,
}

/// What is copied; bytes in base64.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Copied {
    text: String,
    html: Option<String>,
    rtf: Option<String>,
    png: Option<String>,
    drawing: Option<String>,
    slides: Option<String>,
    own: Vec<Own>,
}

/// What there is to paste; bytes in base64.
#[derive(Debug, Default, Serialize)]
pub struct Found {
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    rtf: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    png: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    xml: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    document: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    drawing: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slides: Option<String>,
    own: Vec<Own>,
}

/// A picture as an opaque bitmap on white, for programs that do not take PNG
/// (`BITMAPINFOHEADER`, 24 bits, bottom row first).
fn dib(png: &[u8]) -> Option<Vec<u8>> {
    let img = bo_raster::decode_png_rgba(png)?;
    let (w, h) = (img.width, img.height);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    let row = (w as usize * 3).next_multiple_of(4);
    let mut out = Vec::with_capacity(40 + row * h as usize);
    out.extend(40u32.to_le_bytes());
    out.extend(w.to_le_bytes());
    out.extend(h.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0; 24]);
    for line in img.pixels.chunks(w as usize * 4).rev() {
        let start = out.len();
        for p in line.chunks(4) {
            let a = u16::from(p[3]);
            let on_white = |c: u8| ((u16::from(c) * a + 255 * (255 - a)) / 255) as u8;
            out.extend([on_white(p[2]), on_white(p[1]), on_white(p[0])]);
        }
        out.resize(start + row, 0);
    }
    Some(out)
}

fn bytes(b64: Option<String>) -> Result<Option<Vec<u8>>, String> {
    b64.map(|b| STANDARD.decode(b).map_err(|e| e.to_string()))
        .transpose()
}

/// Replaces what the clipboard holds. An error means that nothing was copied.
#[tauri::command(async)]
pub fn clipboard_write(content: Copied) -> Result<(), String> {
    let picture = bytes(content.png)?;
    bo_clipboard::write(&Forms {
        // Lines end as Windows programs expect.
        text: Some(content.text.replace("\r\n", "\n").replace('\n', "\r\n")),
        html: content.html,
        rtf: bytes(content.rtf)?,
        dib: picture.as_deref().and_then(dib),
        picture,
        xml: None,
        document: None,
        drawing: bytes(content.drawing)?,
        slides: bytes(content.slides)?,
        own: content.own.into_iter().map(|o| (o.mime, o.data)).collect(),
    })
    .map_err(|e| e.to_string())
}

/// What the clipboard holds; `own`: the media types of the apps to look for.
#[tauri::command(async)]
pub fn clipboard_read(own: Vec<String>) -> Result<Found, String> {
    let own: Vec<&str> = own.iter().map(String::as_str).collect();
    let f = bo_clipboard::read(&own).map_err(|e| e.to_string())?;
    let picture = f.picture.and_then(|p| {
        if p.starts_with(b"\x89PNG") {
            Some(p)
        } else {
            bo_raster::transcode_to_png(&p)
        }
    });
    Ok(Found {
        text: f.text,
        html: f.html,
        rtf: f.rtf.map(|b| STANDARD.encode(b)),
        png: picture.map(|b| STANDARD.encode(b)),
        xml: f.xml.map(|b| STANDARD.encode(b)),
        document: f.document.map(|b| STANDARD.encode(b)),
        drawing: f.drawing.map(|b| STANDARD.encode(b)),
        slides: f.slides.map(|b| STANDARD.encode(b)),
        own: f
            .own
            .into_iter()
            .map(|(mime, data)| Own { mime, data })
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_as_a_bitmap() {
        // Red and see-through over blue and black.
        let pixels = vec![
            255, 0, 0, 255, 0, 0, 0, 0, //
            0, 0, 255, 255, 0, 0, 0, 255,
        ];
        let png = bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
            width: 2,
            height: 2,
            pixels,
        })
        .expect("png");
        let d = dib(&png).expect("dib");
        assert_eq!(d.len(), 40 + 2 * 8);
        // Bottom row first, blue green red, filled up to four bytes.
        assert_eq!(&d[40..48], [255, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(&d[48..56], [0, 0, 255, 255, 255, 255, 0, 0]);
        assert_eq!(dib(b"no picture"), None);
    }
}
