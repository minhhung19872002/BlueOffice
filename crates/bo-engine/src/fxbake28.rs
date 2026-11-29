//! BlueDoc round 28: before a `.docx` is written, pictures with baked [MS-ODRAWXML] effects
//! (sharpen / soften, saturation, colour temperature) get a copy drawn with them, which the
//! writer puts in the blip with the original in `a14:imgLayer` — the way the reference word
//! processor saves them, so other applications show the effect
//! (`bo_model::picture::fx_copy_name`).

use bo_model::{Block, Document, RunContent};
use std::sync::Arc;

fn collect(blocks: &[Block], out: &mut Vec<(String, bo_model::picture::PictureFx)>) {
    for b in blocks {
        match b {
            Block::Paragraph(p) => {
                for r in &p.runs {
                    for c in &r.content {
                        let RunContent::Image(i) = c else { continue };
                        let Some(f) = i.format.as_deref() else {
                            continue;
                        };
                        if f.artistic.is_none() && f.removal.is_none() && !i.media.is_empty() {
                            out.push((i.media.clone(), f.fx.clone()));
                        }
                    }
                }
            }
            Block::Table(t) => {
                for row in &t.rows {
                    for cell in &row.cells {
                        collect(&cell.blocks, out);
                    }
                }
            }
            Block::Opaque(_) => {}
        }
    }
}

/// `doc` with the missing baked-effects copies added to its media (`None`: nothing to add).
pub(crate) fn with_copies(doc: &Document) -> Option<Document> {
    let mut jobs = Vec::new();
    for s in &doc.sections {
        collect(&s.blocks, &mut jobs);
    }
    let mut add = Vec::new();
    for (media, fx) in jobs {
        let Some(name) = bo_model::picture::fx_copy_name(&media, &fx) else {
            continue;
        };
        if doc.media.contains_key(&name) || add.iter().any(|(n, _)| *n == name) {
            continue;
        }
        let Some(baked) = bo_model::picture::baked_fx(&fx) else {
            continue;
        };
        let Some(png) = doc
            .media
            .get(&media)
            .and_then(|b| bo_raster::picfx::derive_png(b, &baked))
        else {
            continue;
        };
        add.push((name, png));
    }
    if add.is_empty() {
        return None;
    }
    let mut d = doc.clone();
    for (n, png) in add {
        d.media.insert(n, Arc::new(png));
    }
    Some(d)
}

#[cfg(test)]
mod tests {
    use crate::Engine;

    #[test]
    fn colour_tone_is_saved_as_the_rendered_blip_with_the_original_layer() {
        let mut e = Engine::with_bundled_fonts();
        e.new_document("p.docx").expect("doc");
        let png = bo_raster::rgba_to_png(bo_raster::codecs::Rgba {
            width: 4,
            height: 4,
            pixels: vec![180; 4 * 4 * 4],
        })
        .expect("png");
        e.insert_image(png.clone(), "a.png").expect("insert");
        e.command_json(r#"{"cmd":"move","motion":"left","extend":true}"#)
            .expect("select");
        let fx = bo_model::picture::PictureFx {
            temperature: Some(11_200),
            ..Default::default()
        };
        let out = e
            .command_json(&serde_json::json!({ "cmd": "pictureFx", "fx": fx }).to_string())
            .expect("fx");
        assert!(!out.contains("\"error\""), "{out}");
        let doc = e.document().expect("doc").clone();
        let mut fxs = Vec::new();
        for s in &doc.sections {
            super::collect(&s.blocks, &mut fxs);
        }
        let (media, f) = fxs
            .into_iter()
            .find(|(_, f)| f.temperature.is_some())
            .expect("toned picture");
        let bytes = e.save_docx().expect("save");
        let name = bo_model::picture::fx_copy_name(&media, &f).expect("name");
        let pkg = bo_opc::Package::read(&bytes, &bo_opc::Limits::default()).expect("package");
        let tail = name.rsplit('/').next().unwrap_or_default().to_owned();
        assert!(
            pkg.parts().iter().any(|p| p.name.ends_with(&tail)),
            "copy {name} written"
        );
        let xml = String::from_utf8(
            pkg.part("/word/document.xml")
                .expect("doc xml")
                .data
                .clone(),
        )
        .expect("utf8");
        assert!(xml.contains("imgLayer r:embed="), "{xml}");
        // Read back: the picture is the original, with its tone.
        let mut back = Engine::with_bundled_fonts();
        back.open(&bytes, "p.docx").expect("open");
        let doc = back.document().expect("doc");
        let mut again = Vec::new();
        for s in &doc.sections {
            super::collect(&s.blocks, &mut again);
        }
        assert!(again
            .iter()
            .any(|(m, f)| *m == media && f.temperature == Some(11_200)));
    }
}
