//! The printers of Windows for the Print page: their names and state, the driver's own settings
//! dialog, and a job whose sheets arrive as pixels at the printer's resolution.
//!
//! The one place of the desktop shell that talks to GDI and the spooler; every `unsafe` block
//! says why it holds.
#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    CreateDCW, DeleteDC, GetDeviceCaps, ResetDCW, SetStretchBltMode, StretchDIBits, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DEVMODEW, DIB_RGB_COLORS, DMDUP_HORIZONTAL, DMDUP_SIMPLEX,
    DMDUP_VERTICAL, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DM_DUPLEX, DM_IN_BUFFER, DM_IN_PROMPT,
    DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERLENGTH, DM_PAPERSIZE, DM_PAPERWIDTH, HALFTONE, HDC,
    LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH,
    SRCCOPY,
};
use windows_sys::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW,
    PRINTER_ATTRIBUTE_WORK_OFFLINE, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE,
    PRINTER_INFO_4W,
};
use windows_sys::Win32::Storage::Xps::{
    AbortDoc, DeviceCapabilitiesW, EndDoc, EndPage, StartDocW, StartPage, DC_DUPLEX, DOCINFOW,
};

/// Highest resolution sheets are drawn at; a finer printer gets whole multiples of it.
const MAX_DPI: i32 = 600;
/// `IDOK` of the driver's dialog.
const OK: i32 = 1;

/// A printer of this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    /// Its name, which also opens it.
    pub name: String,
    /// Windows prints on it when nothing else is chosen.
    pub default: bool,
    /// Set to work offline.
    pub offline: bool,
    /// Prints on both sides of the paper by itself.
    pub both_sides: bool,
}

/// Which sides of the paper a job uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sides {
    /// As the driver is set.
    #[default]
    Driver,
    /// One side.
    One,
    /// Both, turned over the long edge.
    LongEdge,
    /// Both, turned over the short edge.
    ShortEdge,
}

/// One sheet as pixels.
pub struct Sheet {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes, RGBA, opaque.
    pub rgba: Vec<u8>,
}

/// Driver settings (a `DEVMODEW` with the driver's own part), as [`properties`] gives them.
pub type Settings = Vec<u64>;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// # Safety
/// `p` is null or points to a NUL-terminated UTF-16 string.
unsafe fn text(p: *const u16) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let mut n = 0;
    // SAFETY: the string ends with a NUL, so every unit up to it can be read.
    unsafe {
        while *p.add(n) != 0 {
            n += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(p, n)).ok()
    }
}

fn default_printer() -> Option<String> {
    let mut len = 0_u32;
    // SAFETY: without a buffer the call only reports the length; then the buffer has that length.
    unsafe {
        GetDefaultPrinterW(std::ptr::null_mut(), &raw mut len);
        let mut buf = vec![0_u16; len.max(1) as usize];
        if GetDefaultPrinterW(buf.as_mut_ptr(), &raw mut len) == 0 {
            return None;
        }
        buf.push(0);
        text(buf.as_ptr())
    }
}

/// Every printer of this computer and those it is connected to.
#[must_use]
pub fn printers() -> Vec<Printer> {
    let default = default_printer();
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut needed, mut count) = (0_u32, 0_u32);
    let null = std::ptr::null();
    // SAFETY: the first call asks for the size. The buffer then holds `count` records and the
    // strings they point into; both are read while it lives, and u64 storage keeps them aligned.
    unsafe {
        EnumPrintersW(
            flags,
            null,
            4,
            std::ptr::null_mut(),
            0,
            &raw mut needed,
            &raw mut count,
        );
        if needed == 0 {
            return Vec::new();
        }
        let mut buf = vec![0_u64; (needed as usize).div_ceil(8)];
        let at = buf.as_mut_ptr().cast::<u8>();
        if EnumPrintersW(flags, null, 4, at, needed, &raw mut needed, &raw mut count) == 0 {
            return Vec::new();
        }
        std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_4W>(), count as usize)
            .iter()
            .filter_map(|info| {
                let name = text(info.pPrinterName)?;
                let device = wide(&name);
                let none = std::ptr::null_mut();
                let duplex =
                    DeviceCapabilitiesW(device.as_ptr(), null, DC_DUPLEX, none, std::ptr::null());
                Some(Printer {
                    default: default.as_deref() == Some(name.as_str()),
                    offline: info.Attributes & PRINTER_ATTRIBUTE_WORK_OFFLINE != 0,
                    both_sides: duplex == 1,
                    name,
                })
            })
            .collect()
    }
}

/// Settings of `printer`, starting from `base`; `owner` shows the driver's dialog over that
/// window, and `None` comes back when it is cancelled.
fn settings(printer: &[u16], base: Option<&Settings>, owner: Option<HWND>) -> Option<Settings> {
    // SAFETY: the handle is closed below. The driver writes at most the size it asked for into
    // the buffer, whose u64 storage aligns the DEVMODEW; `base` came from the same driver.
    unsafe {
        let mut h = PRINTER_HANDLE::default();
        if OpenPrinterW(printer.as_ptr(), &raw mut h, std::ptr::null()) == 0 {
            return None;
        }
        let window = owner.unwrap_or(std::ptr::null_mut());
        let name = printer.as_ptr();
        let size = DocumentPropertiesW(window, h, name, std::ptr::null_mut(), std::ptr::null(), 0);
        let mut out = None;
        if usize::try_from(size).is_ok_and(|n| n >= std::mem::size_of::<DEVMODEW>()) {
            let mut buf = vec![0_u64; (size as usize).div_ceil(8)];
            let input = base.map_or(std::ptr::null(), |b| b.as_ptr().cast::<DEVMODEW>());
            let mode = DM_OUT_BUFFER
                | if base.is_some() { DM_IN_BUFFER } else { 0 }
                | if owner.is_some() { DM_IN_PROMPT } else { 0 };
            let r = DocumentPropertiesW(window, h, name, buf.as_mut_ptr().cast(), input, mode);
            if r == OK {
                out = Some(buf);
            }
        }
        ClosePrinter(h);
        out
    }
}

/// The paper (`dmPaperSize`, the codes of `paperSize`) the default printer is set to.
#[must_use]
pub fn default_paper() -> Option<u32> {
    let own = settings(&wide(&default_printer()?), None, None)?;
    // SAFETY: `settings` gives at least a whole DEVMODEW, aligned by its u64 storage; the paper
    // is read from the printer's part of the union, which `DM_PAPERSIZE` says is filled.
    let code = unsafe {
        let mode = &*own.as_ptr().cast::<DEVMODEW>();
        (mode.dmFields & DM_PAPERSIZE != 0).then_some(mode.Anonymous1.Anonymous1.dmPaperSize)
    };
    // From 256 on they are the driver's own.
    code.and_then(|c| u32::try_from(c).ok())
        .filter(|c| (1..256).contains(c))
}

/// Shows the driver's dialog of `printer` over window `owner`; `None` when it is cancelled.
#[must_use]
pub fn properties(owner: isize, printer: &str, base: Option<&Settings>) -> Option<Settings> {
    settings(&wide(printer), base, Some(owner as HWND))
}

/// Code of the paper of `size` (points, either way round), when it is a common one.
fn paper_code(size: (f32, f32)) -> Option<i16> {
    const PAPERS: [(i16, f32, f32); 6] = [
        (1, 612.0, 792.0),
        (5, 612.0, 1008.0),
        (8, 841.9, 1190.6),
        (9, 595.3, 841.9),
        (11, 419.5, 595.3),
        (13, 515.9, 728.5),
    ];
    let (w, h) = (size.0.min(size.1), size.0.max(size.1));
    PAPERS
        .iter()
        .find(|(_, pw, ph)| (pw - w).abs() < 3.0 && (ph - h).abs() < 3.0)
        .map(|p| p.0)
}

/// Puts the paper and the way round of a sheet of `size` points into `buf`.
fn set_paper(buf: &mut Settings, size: (f32, f32), sides: Sides) {
    // SAFETY: `buf` holds a whole DEVMODEW written by the driver (see `settings`), aligned.
    let dm = unsafe { &mut *buf.as_mut_ptr().cast::<DEVMODEW>() };
    dm.dmFields |= DM_ORIENTATION | DM_PAPERSIZE;
    let tenths = |v: f32| (v / 72.0 * 254.0).round() as i16;
    let (w, h) = (size.0.min(size.1), size.0.max(size.1));
    // SAFETY: a printer's DEVMODEW uses this part of the union; it is plain numbers.
    let paper = unsafe { &mut dm.Anonymous1.Anonymous1 };
    paper.dmOrientation = if size.0 > size.1 {
        DMORIENT_LANDSCAPE as i16
    } else {
        DMORIENT_PORTRAIT as i16
    };
    if let Some(code) = paper_code(size) {
        paper.dmPaperSize = code;
        dm.dmFields &= !(DM_PAPERWIDTH | DM_PAPERLENGTH);
    } else {
        paper.dmPaperSize = 0;
        paper.dmPaperWidth = tenths(w);
        paper.dmPaperLength = tenths(h);
        dm.dmFields |= DM_PAPERWIDTH | DM_PAPERLENGTH;
    }
    let duplex = match sides {
        Sides::Driver => return,
        Sides::One => DMDUP_SIMPLEX,
        Sides::LongEdge => DMDUP_VERTICAL,
        Sides::ShortEdge => DMDUP_HORIZONTAL,
    };
    dm.dmFields |= DM_DUPLEX;
    dm.dmDuplex = duplex;
}

/// Where a sheet of `size` points goes on a paper of `paper` device pixels whose printable
/// part starts at `offset`: at its own size, smaller only when the paper is.
fn place(size: (f32, f32), dpi: (i32, i32), paper: (i32, i32), offset: (i32, i32)) -> [i32; 4] {
    let (w, h) = (size.0 / 72.0 * dpi.0 as f32, size.1 / 72.0 * dpi.1 as f32);
    let fit = (paper.0 as f32 / w).min(paper.1 as f32 / h);
    // Rounding of the paper to device pixels is no reason to scale.
    let k = if fit < 0.99 { fit } else { 1.0 };
    [
        -offset.0,
        -offset.1,
        (w * k).round() as i32,
        (h * k).round() as i32,
    ]
}

/// Prints a job of sheets of `sizes` (points) on `printer`; `draw` gives sheet `i` at a scale in
/// pixels per point. `output` names the file a printer that writes files makes.
pub fn print(
    printer: &str,
    title: &str,
    sizes: &[(f32, f32)],
    base: Option<&Settings>,
    sides: Sides,
    output: Option<&str>,
    draw: &mut dyn FnMut(usize, f32) -> Result<Sheet, String>,
) -> Result<(), String> {
    let name = wide(printer);
    let mut dm = settings(&name, base, None)
        .ok_or_else(|| format!("the printer {printer} cannot be opened"))?;
    let first = *sizes.first().ok_or("nothing to print")?;
    set_paper(&mut dm, first, sides);
    let driver = wide("WINSPOOL");
    let title = wide(title);
    let output = output.map(wide);
    // SAFETY: the context is made, used and deleted here; the strings and the settings outlive
    // the calls that read them, and a job that fails is aborted before the context goes.
    unsafe {
        let hdc = CreateDCW(
            driver.as_ptr(),
            name.as_ptr(),
            std::ptr::null(),
            dm.as_ptr().cast(),
        );
        if hdc.is_null() {
            return Err(format!("the printer {printer} cannot be opened"));
        }
        let info = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: title.as_ptr(),
            lpszOutput: output.as_ref().map_or(std::ptr::null(), |o| o.as_ptr()),
            ..Default::default()
        };
        if StartDocW(hdc, &raw const info) <= 0 {
            DeleteDC(hdc);
            return Err("the printer did not take the job".into());
        }
        let mut done = Ok(());
        for (i, size) in sizes.iter().enumerate() {
            if i > 0 && *size != sizes[i - 1] {
                set_paper(&mut dm, *size, sides);
                ResetDCW(hdc, dm.as_ptr().cast());
            }
            done = page(hdc, *size, &mut |scale| draw(i, scale));
            if done.is_err() {
                break;
            }
        }
        if done.is_ok() {
            if EndDoc(hdc) <= 0 {
                done = Err("the printer did not finish the job".into());
            }
        } else {
            AbortDoc(hdc);
        }
        DeleteDC(hdc);
        done
    }
}

/// # Safety
/// `hdc` is a printer's device context with a job started.
unsafe fn page(
    hdc: HDC,
    size: (f32, f32),
    draw: &mut dyn FnMut(f32) -> Result<Sheet, String>,
) -> Result<(), String> {
    // SAFETY: the caller's context answers GetDeviceCaps; the pixels cover the whole bitmap the
    // header describes (checked) and live until StretchDIBits returns.
    unsafe {
        let cap = |i: u32| GetDeviceCaps(hdc, i as i32);
        let dpi = (cap(LOGPIXELSX).max(72), cap(LOGPIXELSY).max(72));
        let paper = (cap(PHYSICALWIDTH).max(1), cap(PHYSICALHEIGHT).max(1));
        let to = place(
            size,
            dpi,
            paper,
            (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY)),
        );
        // Whole device pixels per pixel keep thin lines even.
        let step = dpi.0.div_euclid(MAX_DPI) + i32::from(dpi.0 % MAX_DPI != 0);
        let scale = to[2] as f32 / step.max(1) as f32 / size.0;
        let mut sheet = draw(scale)?;
        let (w, h) = (sheet.width as usize, sheet.height as usize);
        if sheet.rgba.len() != w * h * 4 || w == 0 || h == 0 {
            return Err("a sheet could not be drawn".into());
        }
        for px in sheet.rgba.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        if StartPage(hdc) <= 0 {
            return Err("the printer did not take a page".into());
        }
        SetStretchBltMode(hdc, HALFTONE);
        let header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                // From the top down.
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let drawn = StretchDIBits(
            hdc,
            to[0],
            to[1],
            to[2],
            to[3],
            0,
            0,
            w as i32,
            h as i32,
            sheet.rgba.as_ptr().cast(),
            &raw const header,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if EndPage(hdc) <= 0 || drawn == 0 {
            return Err("the printer did not take a page".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_keeps_its_size_unless_the_paper_is_smaller() {
        let a4 = (595.3, 841.9);
        assert_eq!(
            place(a4, (300, 300), (2480, 3508), (50, 60)),
            [-50, -60, 2480, 3508]
        );
        let [_, _, w, h] = place((1190.6, 841.9), (300, 300), (2480, 3508), (0, 0));
        assert_eq!(w, 2480);
        assert!((h - 1754).abs() <= 1);
    }

    #[test]
    fn papers_have_their_codes() {
        assert_eq!(paper_code((612.0, 792.0)), Some(1));
        assert_eq!(paper_code((841.9, 595.3)), Some(9));
        assert_eq!(paper_code((960.0, 540.0)), None);
    }

    #[test]
    fn an_unknown_printer_is_an_error() {
        let r = print(
            "no such printer 7c1",
            "t",
            &[(612.0, 792.0)],
            None,
            Sides::Driver,
            None,
            &mut |_, _| Err("not drawn".into()),
        );
        assert!(r.is_err());
        // At most one is the default.
        assert!(printers().iter().filter(|p| p.default).count() <= 1);
    }
}
