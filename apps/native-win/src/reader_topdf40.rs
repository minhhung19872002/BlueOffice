//! Printing to a PDF file (round 40): the print path hands a printer pictures, so what the
//! system's own PDF printer makes of them has no text. For it, and for our own entry in the
//! printer list, the sheets are written by us instead and stay text.
use super::print;
use bo_pdfread::{Imposition, PdfDocument, SheetItem};

/// The printer of Windows that writes PDF files.
const SYSTEM: &str = "Microsoft Print to PDF";

/// A4 in points.
const A4: (f32, f32) = (595.28, 841.89);

/// Whether a job for `s.printer` is written as a PDF file here. The system's printer still gets
/// what only a picture can show: pages as images, black and white, simulated overprinting.
pub fn ours(s: &bo_ui::PrintSettings, entry: &str) -> bool {
    let picture = s.as_image || s.overprint || s.color == bo_ui::PrintColor::BlackWhite;
    s.printer == entry || s.printer == SYSTEM && !picture
}

/// Paper of our own entry: all of it can be printed on.
pub fn paper() -> bo_ui::PaperAnswer {
    bo_ui::PaperAnswer::Known(bo_ui::Paper {
        size: A4,
        area: [0.0, 0.0, A4.0, A4.1],
        ..bo_ui::Paper::default()
    })
}

/// The file of a job and its number of sheets.
pub fn file(
    doc: &PdfDocument,
    title: &str,
    s: &bo_ui::PrintSettings,
    devmode: Option<&[u64]>,
) -> Result<(Vec<u8>, usize), String> {
    let sizes = super::page_sizes(doc);
    let first = s.pages.first().and_then(|&i| sizes.get(i)).copied();
    let size = if s.paper_by_page { first } else { s.paper };
    let size = size.unwrap_or_else(|| {
        let known = (s.printer == SYSTEM).then(|| print::paper(&s.printer, devmode));
        known.flatten().map_or(A4, |p| p.size)
    });
    let (short, long) = (size.0.min(size.1), size.0.max(size.1));
    let paper = if super::landscape(s, &sizes) {
        (long, short)
    } else {
        (short, long)
    };
    let sheets = super::planned(s, &sizes, paper);
    let count = sheets.len();
    let sheets = sheets
        .into_iter()
        .map(|sheet| {
            let item = |i: bo_ui::Placement| SheetItem {
                page: i.page,
                clip: i.clip,
                dest: i.dest,
                turn: i.turn,
                border: i.border,
                cut_marks: i.cut_marks,
                label: i.tile.map(|(r, c)| format!("{} ({r}, {c})", i.page + 1)),
            };
            sheet.items.into_iter().map(item).collect()
        })
        .collect();
    let how = Imposition {
        paper,
        sheets,
        grey: s.grayscale || s.color != bo_ui::PrintColor::Color,
        what: s.what,
        title: title.to_owned(),
    };
    Ok((doc.imposed(&how)?, count))
}

#[cfg(test)]
#[path = "reader_topdf40_tests.rs"]
mod tests;
