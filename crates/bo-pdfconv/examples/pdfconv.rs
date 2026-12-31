//! `pdfconv in.pdf out.docx|out.xlsx|out.pptx …`: convert a PDF from the command line.
use bo_pdfread::{standard_fonts, PdfDocument};

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let input = args.next().ok_or("usage: pdfconv in.pdf out.docx …")?;
    let bytes = std::fs::read(&input).map_err(|e| e.to_string())?;
    let mut doc = PdfDocument::open(bytes, standard_fonts())?;
    for out in args {
        let started = std::time::Instant::now();
        let slides = out.ends_with(".pptx");
        let d = bo_pdfconv::analyse(&mut doc, !slides, &mut |_| true)?;
        let bytes = match out.rsplit('.').next() {
            Some("xlsx") => bo_pdfconv::to_xlsx(&d)?,
            Some("pptx") => bo_pdfconv::to_pptx(&d)?,
            _ => bo_pdfconv::to_docx(&d)?,
        };
        std::fs::write(&out, bytes).map_err(|e| e.to_string())?;
        println!("{out} {} ms", started.elapsed().as_millis());
    }
    Ok(())
}
