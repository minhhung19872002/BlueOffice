//! Built-in BlueDoc templates (`assets/templates/doc/`): the administrative documents of
//! Nghị định 30/2020/NĐ-CP built by `bo_engine::templates`, written as `.docx`, with a
//! first-page thumbnail drawn by the BlueOffice renderer for the template gallery.

use bo_engine::templates::{build, TEMPLATES};
use bo_engine::{Engine, SheetEngine};

/// Pixels per point of the thumbnails (A4 → 179 × 253 px).
pub const THUMBNAIL_SCALE: f32 = 0.3;

type Error = Box<dyn std::error::Error>;

/// `(file name, bytes)` of every template and its thumbnail (`<id>.docx`, `<id>.png`).
pub fn files() -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut engine = Engine::with_bundled_fonts();
    let mut out = Vec::new();
    for id in TEMPLATES {
        let doc = build(id).ok_or_else(|| format!("unknown template {id}"))?;
        out.push((format!("{id}.docx"), bo_docx::write_docx(&doc)?));
        engine.load(doc, &format!("{id}.docx"))?;
        out.push((format!("{id}.png"), engine.render_png(0, THUMBNAIL_SCALE)?));
    }
    Ok(out)
}

/// What `assets/templates/<app>/` holds: [`files`] for BlueDoc; for the others, whose files the
/// engine makes when one is asked for, only their pictures.
pub fn files_of(app: &str) -> Result<Vec<(String, Vec<u8>)>, Error> {
    match app {
        "doc" => files(),
        "sheet" => sheet_pictures(),
        "slide" => slide_pictures(),
        _ => Err(format!("unknown app {app}").into()),
    }
}

/// 2026-01-05, the day the pictures are made for.
const PICTURE_DAY: u32 = 46_027;

/// The first page of each workbook template in both languages (`<id>.<en|vi>.png`).
fn sheet_pictures() -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut out = Vec::new();
    for lang in ["en", "vi"] {
        for id in bo_engine::templates::sheets::TEMPLATES {
            let mut e = SheetEngine::with_bundled_fonts();
            e.open(
                &bo_engine::templates::sheets::build(id, lang, PICTURE_DAY)?,
                "t.xlsx",
            )?;
            let pages = e.print_job("{}")?;
            let page = pages.first().ok_or("no page")?;
            let scale = 260.0 / page.width.max(page.height);
            let (w, h, rgba) = e.sheet_pixels(page, scale)?;
            out.push((format!("{id}.{lang}.png"), png_of(w, h, &rgba)?));
        }
    }
    Ok(out)
}

/// The title slide of an empty presentation in each theme (`<id>.png`), named after it.
fn slide_pictures() -> Result<Vec<(String, Vec<u8>)>, Error> {
    let mut out = Vec::new();
    for theme in bo_engine::slide_edit::master::THEMES {
        let blank = bo_engine::slide_edit::album::new_deck("")?;
        let deck = bo_engine::slide_edit::album::themed(&blank, theme.id)?;
        let mut e = Engine::with_bundled_fonts();
        e.open(&deck, "t.pptx")?;
        let name = theme.name.trim_start_matches("BlueOffice ");
        let title = e
            .presentation()
            .and_then(|p| p.slides.first())
            .and_then(|s| s.data.shapes.first()?.nv())
            .map_or(0, |nv| nv.id);
        let cmd = serde_json::json!({ "cmd": "setText", "id": title, "text": name });
        e.slide_command_json(&cmd.to_string())?;
        out.push((format!("{}.png", theme.id), e.render_png(0, 0.27)?));
    }
    Ok(out)
}

fn png_of(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(rgba)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/templates/doc")
    }

    fn pixels(png_bytes: &[u8]) -> (u32, u32, Vec<u8>) {
        let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
        let mut reader = decoder.read_info().expect("png");
        let mut buf = vec![0; reader.output_buffer_size().expect("size")];
        let info = reader.next_frame(&mut buf).expect("frame");
        buf.truncate(info.buffer_size());
        (info.width, info.height, buf)
    }

    /// The committed templates are exactly what the generator produces; thumbnails
    /// match within rasteriser rounding (regenerate with
    /// `cargo run -p bo-cli -- templates assets/templates/doc`).
    #[test]
    fn committed_templates_are_up_to_date() {
        let files = super::files().expect("templates");
        assert_eq!(files.len(), 2 * bo_engine::templates::TEMPLATES.len());
        for (name, bytes) in files {
            let on_disk = std::fs::read(dir().join(&name)).unwrap_or_default();
            if name.ends_with(".png") {
                let (w, h, a) = pixels(&bytes);
                let (w2, h2, b) = pixels(&on_disk);
                assert_eq!(
                    (w, h),
                    (w2, h2),
                    "{name} is stale: regenerate the templates"
                );
                let diff: u64 = a
                    .iter()
                    .zip(&b)
                    .map(|(x, y)| u64::from(x.abs_diff(*y)))
                    .sum();
                assert!(
                    diff <= a.len() as u64 / 50,
                    "{name} is stale: regenerate the templates"
                );
            } else {
                assert!(
                    on_disk == bytes,
                    "{name} is stale: regenerate the templates"
                );
            }
        }
    }

    /// The gallery of the editor offers exactly the engine's templates, in order.
    #[test]
    fn editor_gallery_lists_the_engine_templates() {
        let src = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../packages/editor/src/TemplateDialogs.tsx"),
        )
        .expect("TemplateDialogs.tsx");
        let list = src
            .split("export const TEMPLATES = [")
            .nth(1)
            .and_then(|s| s.split(']').next())
            .expect("TEMPLATES");
        let ids: Vec<&str> = list
            .split(',')
            .map(|s| s.trim().trim_matches('\''))
            .filter(|s| !s.is_empty())
            .collect();
        assert_eq!(ids, bo_engine::templates::TEMPLATES);
    }

    /// Every committed template passes the decree format check after a round trip
    /// through the `.docx` reader.
    #[test]
    fn committed_templates_pass_the_format_check() {
        for id in bo_engine::templates::TEMPLATES {
            let bytes = std::fs::read(dir().join(format!("{id}.docx"))).expect("template");
            let doc = bo_docx::read_docx(&bytes).expect("docx");
            let r = bo_engine::templates::check::check(&doc);
            assert!(r.issues.is_empty(), "{id}: {:#?}", r.issues);
        }
    }
}
