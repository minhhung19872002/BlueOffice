//! Pages drawn outside the window (round 32): printed pages, SnapShot, exported pictures and the
//! `--render` tool. They come from the document only; what the window shows over a page, such as
//! the text selection, search hits and comment handles, is never in them. When the system's text
//! engine refuses a font of the page, its letters are drawn as outlines, as on screen.
use super::pictures;
use bo_gpu_win::{Device, PageImage, TextRendering};
use bo_pdfread::{PdfDocument, RenderExtra, RenderOptions};

/// `draw` with glyphs, then with outlines when that fails.
fn with_outlines<T>(mut draw: impl FnMut(bool) -> Result<T, String>) -> Result<T, String> {
    draw(false).or_else(|_| draw(true))
}

/// Page `i` at `scale` pixels per point.
pub(super) fn page_image(
    device: &Device,
    doc: &mut PdfDocument,
    i: usize,
    scale: f32,
    extra: RenderExtra,
) -> Result<PageImage, String> {
    with_outlines(|text_as_paths| {
        let opts = RenderOptions {
            min_line: 1.0 / scale,
            text_as_paths,
            ..RenderOptions::default()
        };
        let p = doc.render_extra(i, opts, extra)?;
        let pics = pictures(&p.images);
        device.render_page(&p.list, doc.fonts(), scale, &pics)
    })
}

/// [`page_image`] for paper and picture files: letters are antialiased in grey. The window's
/// ClearType would leave coloured edges that belong to one monitor only, and its "smooth text
/// off" rough ones. The window's own setting is back afterwards.
pub(super) fn paper_image(
    device: &Device,
    doc: &mut PdfDocument,
    i: usize,
    scale: f32,
    extra: RenderExtra,
) -> Result<PageImage, String> {
    let before = device.text_rendering();
    device.set_text_rendering(TextRendering::GrayscaleTuned {
        gamma: super::PDF_TEXT.0,
        contrast: super::PDF_TEXT.1,
        grid_fit: false,
    });
    let img = page_image(device, doc, i, scale, extra);
    device.set_text_rendering(before);
    img
}

/// Page `i` as it goes to the printer with the settings `s`.
pub(super) fn printed_page(
    device: &Device,
    doc: &mut PdfDocument,
    i: usize,
    scale: f32,
    s: &bo_ui::PrintSettings,
) -> Result<PageImage, String> {
    let extra = RenderExtra {
        printing: true,
        print_what: s.what,
        overprint: s.overprint,
        ..RenderExtra::default()
    };
    let mut img = paper_image(device, doc, i, scale, extra)?;
    if s.color == bo_ui::PrintColor::BlackWhite {
        bo_ui::black_white(&mut img.pixels);
    }
    Ok(img)
}

#[cfg(test)]
#[path = "reader_paper32_tests.rs"]
pub(super) mod tests;
