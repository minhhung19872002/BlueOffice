//! Line and page starts of .docx files, for comparing breaks with another word processor:
//! `cargo run -p bo-layout --example breaks -- [--system] <out-dir> in.docx...`.
//!
//! Writes `<out-dir>/<name>.tsv` with one row per line (per part of it beside a picture): page, story (`B` body, `N` note,
//! `T` text box, `O` header / footer / repeated row), paragraph, top, left, height, text.
//! `--system` also gives the layout the installed fonts, as in the desktop apps.

use bo_layout::{layout_document, LayoutCache, LineSource};
use bo_text::{FontManager, SystemFontIndex};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn rows(fonts: &mut FontManager, path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let doc = bo_docx::read_docx(&std::fs::read(path)?)?;
    let laid = layout_document(&doc, fonts, &mut LayoutCache::new())?;
    let mut out = String::new();
    for (n, page) in laid.pages.iter().enumerate() {
        for line in &page.lines {
            let (story, para) = match line.source {
                LineSource::Body(p) => ('B', p),
                LineSource::Note { id, para, .. } => ('N', id.unsigned_abs() * 1000 + para),
                LineSource::TextBox { para, .. } => ('T', para),
                LineSource::Other => ('O', 0),
                LineSource::RowEnd => continue,
            };
            // The parts of a line on both sides of a wrapped picture are rows of their own;
            // tabs have no fragment, so a line with characters missing here is kept whole.
            let bytes: usize = line.fragments.iter().map(|f| f.text.len()).sum();
            let tabbed = (line.end.saturating_sub(line.start)) as usize > bytes;
            let mut parts: Vec<(f32, f32, String)> = Vec::new();
            for f in &line.fragments {
                match parts.last_mut() {
                    Some((_, end, text)) if (f.x - *end).abs() < 6.0 || tabbed || f.x < *end => {
                        text.push_str(&f.text);
                        *end = f.x + f.width;
                    }
                    _ => parts.push((f.x, f.x + f.width, f.text.to_string())),
                }
            }
            if parts.is_empty() {
                parts.push((0.0, 0.0, String::new()));
            }
            for (left, _, text) in parts {
                writeln!(
                    out,
                    "{}\t{story}\t{para}\t{:.2}\t{left:.2}\t{:.2}\t{}",
                    n + 1,
                    line.top,
                    line.height,
                    text.replace(['\t', '\n', '\r'], " ")
                )?;
            }
        }
    }
    Ok(out)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let mut fonts = FontManager::new();
    // The repository it was built in, else (a copied program) the one it is started in.
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let root = if built.is_dir() {
        built
    } else {
        PathBuf::from("assets/fonts")
    };
    fonts.add_fonts_from_dir(&root);
    if args.first().is_some_and(|a| a.as_os_str() == "--system") {
        args.remove(0);
        fonts.set_system_fonts(SystemFontIndex::scan(&SystemFontIndex::default_dirs()));
    }
    let Some((out, files)) = args.split_first() else {
        return Err("usage: breaks [--system] <out-dir> in.docx...".into());
    };
    std::fs::create_dir_all(out)?;
    for path in files {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        match rows(&mut fonts, path) {
            Ok(text) => std::fs::write(out.join(format!("{name}.tsv")), text)?,
            Err(e) => eprintln!("{name}: {e}"),
        }
    }
    Ok(())
}
