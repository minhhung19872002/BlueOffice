//! A new, empty deck for the photo album (SLIDE-ALBUM-001): the album's
//! pictures are then inserted by the ordinary slide commands.
//!
//! `{"cmd":"newDeck","title","lang","theme"}` (a query, also without an open document) answers
//! `{ file }`: a `.pptx` (base64) with one title slide made from the title
//! layout (ECMA-376 Part 1, §19.3.1.39 sldLayout, §19.7.15 ST_SlideLayoutType
//! `title`), its placeholders empty.

use super::build;
use bo_model::slide::{Bullet, ParaProps, Presentation, RunProps, ShapeNode};
use bo_pptx::build::{DeckSpec, LayoutKind, SlideSpec};

/// Widescreen slide size in EMU (§19.2.1.39 sldSz): 13.333 in × 7.5 in.
const WIDE: (i64, i64) = (12_192_000, 6_858_000);

/// A deck with one empty title slide; `title` becomes `dc:title`.
pub fn new_deck(title: &str) -> crate::Result<Vec<u8>> {
    new_deck_in(title, build::LANG)
}

/// [`new_deck`] whose text is in `lang` (§19.2.1.8 defaultTextStyle, §21.1.2.3.9 rPr@lang) until
/// something else is typed.
pub fn new_deck_in(title: &str, lang: &str) -> crate::Result<Vec<u8>> {
    let spec = DeckSpec {
        width: WIDE.0,
        height: WIDE.1,
        slides: vec![SlideSpec {
            layout: LayoutKind::Title,
            ..SlideSpec::default()
        }],
        title: Some(title.to_owned()).filter(|t| !t.is_empty()),
        ..DeckSpec::default()
    };
    let mut bytes =
        bo_pptx::build::build_pptx(&spec).map_err(|e| crate::EngineError::Format(e.to_string()))?;
    if lang != build::LANG && super::typed_lang::valid(lang) {
        bytes = relabel(&bytes, lang)?;
    }
    let mut pres = bo_pptx::read_pptx(&bytes)?;
    title_layout_style(&mut pres);
    // The title slide gets the placeholders of its layout.
    if let Some(first) = pres.slides.first().cloned() {
        let mut slide = build::slide_from_layout(&pres, first.layout);
        slide.info = first.info;
        slide.slide_id = first.slide_id;
        slide.pres_rel_id = first.pres_rel_id;
        pres.slides[0] = slide;
    }
    Ok(bo_pptx::write_pptx(&pres)?)
}

/// The deck `bytes` in a BlueOffice theme ([`super::master::THEMES`]).
///
/// # Errors
/// The file cannot be read or there is no such theme.
pub fn themed(bytes: &[u8], theme: &str) -> crate::Result<Vec<u8>> {
    let mut e = crate::Engine::new();
    e.open(bytes, "deck.pptx")?;
    let cmd = serde_json::json!({ "cmd": "applyTheme", "builtin": theme, "all": true });
    let r: serde_json::Value = serde_json::from_str(&e.slide_command_json(&cmd.to_string())?)
        .map_err(|e| crate::EngineError::Format(e.to_string()))?;
    if let Some(error) = r.get("error").and_then(|e| e.as_str()) {
        return Err(crate::EngineError::Format(error.to_owned()));
    }
    e.save_pptx()
}

/// Every text of a package without text of its own, tagged `lang` instead of the template's
/// language.
fn relabel(bytes: &[u8], lang: &str) -> crate::Result<Vec<u8>> {
    let fail = |e: bo_opc::OpcError| crate::EngineError::Format(e.to_string());
    let mut pkg = bo_opc::Package::read(bytes, &bo_opc::Limits::default()).map_err(fail)?;
    let (from, to) = (
        format!(r#"lang="{}""#, build::LANG),
        format!(r#"lang="{lang}""#),
    );
    let changed: Vec<(String, String)> = pkg
        .parts()
        .iter()
        .filter(|p| p.name.starts_with("/ppt/") && p.name.ends_with(".xml"))
        .filter_map(|p| Some((p.name.clone(), std::str::from_utf8(&p.data).ok()?)))
        .filter(|(_, s)| s.contains(&from))
        .map(|(n, s)| (n, s.replace(&from, &to)))
        .collect();
    for (name, xml) in changed {
        pkg.put_part(&name, xml.into_bytes());
    }
    pkg.write().map_err(fail)
}

/// Title and subtitle of the title layout centred, 60 and 24 points, the subtitle without a
/// bullet (§21.1.2.4.12 lstStyle, §21.1.2.4.13 lvl1pPr, §21.1.2.4.8 buNone).
fn title_layout_style(pres: &mut Presentation) {
    for layout in &mut pres.layouts {
        if layout.kind.as_deref() != Some("title") {
            continue;
        }
        for node in &mut layout.data.shapes {
            let ShapeNode::Shape(s) = node else { continue };
            let kind = s.nv.placeholder.as_ref().and_then(|p| p.kind.as_deref());
            let size = match kind {
                Some("ctrTitle") => 6000,
                Some("subTitle") => 2400,
                _ => continue,
            };
            let Some(text) = &mut s.text else { continue };
            let mut first = ParaProps {
                algn: Some("ctr".to_owned()),
                ..ParaProps::default()
            };
            first.def_rpr = Some(RunProps {
                sz: Some(size),
                ..RunProps::default()
            });
            if kind == Some("subTitle") {
                first.mar_l = Some(0);
                first.indent = Some(0);
                first.bullet = Some(Bullet::None);
            }
            let style = text.list_style.get_or_insert_with(Default::default);
            style.levels[0] = Some(first);
        }
    }
}

impl crate::Engine {
    /// `newDeck` (see the module docs); `None` for other commands.
    pub(crate) fn new_deck_json(json: &str) -> Option<crate::Result<String>> {
        use base64::Engine as _;
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        if v.get("cmd")?.as_str()? != "newDeck" {
            return None;
        }
        let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("");
        let lang = v.get("lang").and_then(|t| t.as_str());
        let made = new_deck_in(title, lang.unwrap_or(build::LANG));
        let made = match v.get("theme").and_then(|t| t.as_str()) {
            Some(theme) => made.and_then(|b| themed(&b, theme)),
            None => made,
        };
        Some(made.map(|b| {
            serde_json::json!({ "file": base64::engine::general_purpose::STANDARD.encode(b) })
                .to_string()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // source: ECMA-376 Part 1, §19.3.1.36 ph (ctrTitle / subTitle of the title layout).
    #[test]
    fn new_deck_has_one_title_slide_with_empty_placeholders() {
        let bytes = new_deck("Kỳ nghỉ hè").expect("deck");
        // With `BO_STYLE_OUT` the file is also written there, for the schema validator.
        if let Ok(dir) = std::env::var("BO_STYLE_OUT") {
            std::fs::write(std::path::Path::new(&dir).join("new-deck.pptx"), &bytes)
                .expect("write");
        }
        let p = bo_pptx::read_pptx(&bytes).expect("read");
        assert_eq!(p.slides.len(), 1);
        assert_eq!((p.slide_size.cx, p.slide_size.cy), WIDE);
        let s = &p.slides[0];
        assert_eq!(p.layouts[s.layout].kind.as_deref(), Some("title"));
        let o = super::super::outline::slide_outline(s);
        assert!(o.has_title && o.has_body);
        assert_eq!(o.title, "");
        // It opens and renders like any deck.
        let mut e = crate::Engine::with_bundled_fonts();
        e.open(&bytes, "album.pptx").expect("open");
        assert_eq!(e.slide_count(), 1);
        // Both prompts are centred, the subtitle has no bullet.
        let r = e.slide_command_json(r#"{"cmd":"state"}"#).expect("state");
        let r: serde_json::Value = serde_json::from_str(&r).expect("json");
        let looks = r["placeholderLooks"].as_array().expect("looks");
        let of = |k: &str| looks.iter().map(|l| l[k].clone()).collect::<Vec<_>>();
        assert_eq!(of("align"), ["center", "center"]);
        assert_eq!(of("size"), [60.0, 24.0]);
        assert_eq!(of("bullet"), [false, false]);
        // Text without a font of its own takes the theme's: light titles, regular body.
        assert_eq!(of("font"), ["Calibri Light", "Calibri"]);
        let r = crate::Engine::new_deck_json(r#"{"cmd":"newDeck","title":"A"}"#)
            .expect("handled")
            .expect("ok");
        assert!(r.contains("\"file\""));
        assert!(crate::Engine::new_deck_json(r#"{"cmd":"state"}"#).is_none());
        for theme in super::super::master::THEMES {
            let deck = themed(&new_deck("").expect("deck"), theme.id).expect(theme.id);
            let p = bo_pptx::read_pptx(&deck).expect("read");
            let name = p.themes.first().map(|t| t.name.clone());
            assert_eq!(name.flatten().as_deref(), Some(theme.name));
        }
        assert!(themed(&new_deck("").expect("deck"), "none").is_err());
    }
}
