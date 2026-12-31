//! The clipboard functions of Win32.
#![allow(unsafe_code)]

use crate::{
    bmp_file, html_format, html_page, in_web_map, is_document, web_map, Error, Forms, MAX_OWN_READ,
    MAX_OWN_WRITTEN, MAX_PAGE_READ, MAX_PICTURE_READ, WEB_FORMAT, WEB_MAP,
};
use std::time::Duration;
use windows_sys::Win32::Foundation::GlobalFree;
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};

/// Standard formats (WinUser.h).
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;

const HTML: &str = "HTML Format";
const RTF: &str = "Rich Text Format";
const PNG: &str = "PNG";
const DRAWING: &str = "Art::GVML ClipFormat";
const SLIDES: &str = "PowerPoint 14.0 Slides Package";
const XML: &str = "XML Spreadsheet";
/// What an embedded object made of the copy would hold; both have it.
const OBJECT: [&str; 2] = ["Embed Source", "Native"];
const OBJECT_KIND: &str = "Object Descriptor";

/// The clipboard while this thread has it open.
struct Open;

impl Open {
    /// Other programs (clipboard managers, remote desktops) open it for a moment after every
    /// change: wait for them.
    fn new() -> Result<Self, Error> {
        for wait in [5, 10, 20, 40, 80, 120, 200, 0] {
            // SAFETY: no window is needed as owner; closed again by `drop`.
            if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(wait));
        }
        Err(Error::Busy)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by this thread in `new`.
        unsafe { CloseClipboard() };
    }
}

/// The number of a registered format (0 when Windows has no more of them).
fn named(name: &str) -> u32 {
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: a NUL-terminated string that outlives the call.
    unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
}

fn put(_: &Open, format: u32, bytes: &[u8]) -> Result<(), Error> {
    if format == 0 || bytes.is_empty() {
        return Err(Error::Refused);
    }
    // SAFETY: the block has the size of `bytes`, is written while locked and belongs to the
    // clipboard once it took it; only otherwise it is freed here.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if block.is_null() {
            return Err(Error::Refused);
        }
        let to = GlobalLock(block).cast::<u8>();
        if to.is_null() {
            GlobalFree(block);
            return Err(Error::Refused);
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to, bytes.len());
        GlobalUnlock(block);
        if SetClipboardData(format, block).is_null() {
            GlobalFree(block);
            return Err(Error::Refused);
        }
    }
    Ok(())
}

fn get(_: &Open, format: u32, max: usize) -> Option<Vec<u8>> {
    if format == 0 {
        return None;
    }
    // SAFETY: the block belongs to the clipboard, which stays open; it is read while locked
    // and within its size.
    unsafe {
        if IsClipboardFormatAvailable(format) == 0 {
            return None;
        }
        let block = GetClipboardData(format);
        if block.is_null() {
            return None;
        }
        let size = GlobalSize(block);
        if size == 0 || size > max {
            return None;
        }
        let from = GlobalLock(block).cast::<u8>();
        if from.is_null() {
            return None;
        }
        let out = std::slice::from_raw_parts(from, size).to_vec();
        GlobalUnlock(block);
        Some(out)
    }
}

fn with_nul(s: &str) -> Vec<u8> {
    let mut out = s.as_bytes().to_vec();
    out.push(0);
    out
}

/// UTF-8 without the zeros that fill the block.
fn string(mut b: Vec<u8>) -> String {
    b.truncate(b.iter().rposition(|x| *x != 0).map_or(0, |i| i + 1));
    String::from_utf8(b).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

pub(crate) fn write(forms: &Forms) -> Result<(), Error> {
    let open = Open::new()?;
    // SAFETY: open.
    if unsafe { EmptyClipboard() } == 0 {
        return Err(Error::Refused);
    }
    let done = put_all(&open, forms);
    if done.is_err() {
        // Half a copy is none.
        // SAFETY: open.
        unsafe { EmptyClipboard() };
    }
    done
}

/// Best form first: programs take the first one they know.
fn put_all(open: &Open, forms: &Forms) -> Result<(), Error> {
    let own: Vec<(String, String)> = forms
        .own
        .iter()
        .filter(|(mime, data)| {
            !mime.is_empty() && !data.is_empty() && data.len() <= MAX_OWN_WRITTEN
        })
        .cloned()
        .collect();
    if !own.is_empty() {
        put(open, named(WEB_MAP), web_map(&own).as_bytes())?;
        for (i, (_, data)) in own.iter().enumerate() {
            put(open, named(&format!("{WEB_FORMAT}{i}")), data.as_bytes())?;
        }
    }
    if let Some(d) = forms.slides.as_ref().filter(|d| !d.is_empty()) {
        put(open, named(SLIDES), d)?;
    }
    if let Some(d) = forms.drawing.as_ref().filter(|d| !d.is_empty()) {
        put(open, named(DRAWING), d)?;
    }
    if let Some(rtf) = forms.rtf.as_ref().filter(|r| !r.is_empty()) {
        put(open, named(RTF), rtf)?;
    }
    if let Some(html) = forms.html.as_ref().filter(|h| !h.is_empty()) {
        put(open, named(HTML), &with_nul(&html_format(html)))?;
    }
    if let Some(text) = forms.text.as_ref().filter(|t| !t.is_empty()) {
        let wide: Vec<u8> = text
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        put(open, CF_UNICODETEXT, &wide)?;
    }
    if let Some(png) = forms.picture.as_ref().filter(|p| !p.is_empty()) {
        put(open, named(PNG), png)?;
    }
    if let Some(dib) = forms.dib.as_ref().filter(|d| !d.is_empty()) {
        put(open, CF_DIB, dib)?;
    }
    Ok(())
}

pub(crate) fn read(own: &[&str]) -> Result<Forms, Error> {
    let open = Open::new()?;
    let map = get(&open, named(WEB_MAP), MAX_PAGE_READ).map(string);
    let own = own
        .iter()
        .filter_map(|mime| {
            let data = get(&open, named(mime), MAX_OWN_READ).or_else(|| {
                let name = in_web_map(map.as_deref()?, mime)?;
                get(&open, named(&name), MAX_OWN_READ)
            })?;
            Some(((*mime).to_owned(), string(data)))
        })
        .collect();
    let text = get(&open, CF_UNICODETEXT, MAX_PICTURE_READ).map(|b| {
        let units: Vec<u16> = b
            .chunks(2)
            .filter_map(|c| Some(u16::from_le_bytes(*c.first_chunk()?)))
            .take_while(|u| *u != 0)
            .collect();
        String::from_utf16_lossy(&units)
    });
    let own: Vec<(String, String)> = own;
    // Programs make it when it is asked for: not for the apps' own copies.
    let document = get(&open, named(OBJECT_KIND), MAX_PAGE_READ)
        .filter(|d| own.is_empty() && is_document(d))
        .and_then(|_| {
            OBJECT
                .iter()
                .find_map(|n| get(&open, named(n), MAX_OWN_READ))
        });
    let picture = get(&open, named(PNG), MAX_PICTURE_READ)
        .or_else(|| get(&open, CF_DIB, MAX_PICTURE_READ).and_then(|d| bmp_file(&d)));
    Ok(Forms {
        text: text.filter(|t| !t.is_empty()),
        html: get(&open, named(HTML), MAX_PAGE_READ).and_then(|d| html_page(&d)),
        rtf: get(&open, named(RTF), MAX_PAGE_READ),
        picture,
        dib: None,
        xml: get(&open, named(XML), MAX_PAGE_READ),
        document,
        drawing: get(&open, named(DRAWING), MAX_PAGE_READ),
        slides: get(&open, named(SLIDES), 2 * MAX_OWN_READ),
        own,
    })
}
