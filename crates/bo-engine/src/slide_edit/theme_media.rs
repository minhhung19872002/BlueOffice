//! Themes taken from a file (`applyTheme` with a file): the theme (ECMA-376 Part 1,
//! §20.1.6.9) comes with the pictures its fills use (§20.1.8.14 blipFill in the
//! §20.1.4.1.7 bgFillStyleLst or §20.1.4.1.13 fillStyleLst) and with the background of
//! the file's first slide master (§19.3.1.1 bg), so a picture background shows.
//!
//! Sources: a presentation, a theme file (`.thmx`, whose package also holds a
//! presentation with the masters) or a bare theme part.

use super::master::{drop_rel_if_unused, pres_edit, themes_to_edit, view_targets, Target};
use super::ops::{SlideOp, Tx};
use super::picture::{add_part, add_rel, drop_if_unused};
use super::{refuse, R};
use bo_model::slide::{Background, BlipFill, Fill, Presentation, Rel, Theme};
use bo_opc::{Limits, Package, Relationship, TargetMode};

/// Content type of a presentation's main part (§13.3.6); templates and shows have their own.
const PRESENTATION_TYPE: &str = "presentationml.";
/// Largest picture taken along with a theme.
const MAX_IMAGE: usize = 64 << 20;

/// A picture of the source file.
struct Image {
    ext: String,
    mime: String,
    data: Vec<u8>,
}

/// A theme and what it needs from its file.
pub(super) struct ThemeSource {
    theme: Theme,
    /// Pictures of the theme's fills by relationship id.
    images: Vec<(String, Image)>,
    /// Background of the first master, with its picture.
    background: Option<(Background, Option<Image>)>,
}

impl From<Theme> for ThemeSource {
    /// A theme without pictures (a built-in one).
    fn from(theme: Theme) -> Self {
        ThemeSource {
            theme,
            images: Vec::new(),
            background: None,
        }
    }
}

impl ThemeSource {
    /// The file has a background of its own for the masters.
    pub(super) fn has_background(&self) -> bool {
        self.background.is_some()
    }
}

fn is_image(r: &Rel) -> bool {
    !r.external && r.rel_type.ends_with("/image")
}

/// The picture `data` of part `name`, when it is of a kind a slide can show.
fn image(name: &str, data: &[u8]) -> Option<Image> {
    if data.is_empty() || data.len() > MAX_IMAGE {
        return None;
    }
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "wmf" => "image/x-wmf",
        "emf" => "image/x-emf",
        "wdp" => "image/vnd.ms-photo",
        _ => return None,
    };
    Some(Image {
        ext,
        mime: mime.into(),
        data: data.to_vec(),
    })
}

/// The picture fills of a theme.
fn picture_fills(t: &mut Theme) -> impl Iterator<Item = &mut BlipFill> {
    t.formats
        .fill_styles
        .iter_mut()
        .chain(&mut t.formats.bg_fill_styles)
        .filter_map(|f| match f {
            Fill::Picture(b) => Some(b),
            _ => None,
        })
}

/// The theme and master background of a presentation.
fn of_presentation(p: &Presentation) -> Option<ThemeSource> {
    of_master(p, 0)
}

/// The theme and background of master `i`.
pub(super) fn of_master(p: &Presentation, i: usize) -> Option<ThemeSource> {
    let m = p.masters.get(i)?;
    let theme = p.themes.get(m.theme)?.clone();
    let load = |part: &str, r: &Rel| {
        let name = bo_opc::resolve_target(part, &r.target);
        image(&name, p.part_data(&name)?)
    };
    let images = theme
        .info
        .rels
        .iter()
        .filter(|r| is_image(r))
        .filter_map(|r| Some((r.id.clone(), load(&theme.info.part_name, r)?)))
        .collect();
    let background = m.data.background.clone().and_then(|bg| {
        let Background::Props {
            fill: Fill::Picture(b),
            ..
        } = &bg
        else {
            return Some((bg, None));
        };
        let r = m
            .info
            .rels
            .iter()
            .find(|r| is_image(r) && Some(&r.id) == b.embed.as_ref())?;
        let img = load(&m.info.part_name, r)?;
        Some((bg, Some(img)))
    });
    Some(ThemeSource {
        theme,
        images,
        background,
    })
}

/// The presentation inside a theme file: its main part is the theme manager
/// (§20.1.6.11), the presentation with the masters lies beside it.
fn deck_of_thmx(pkg: &Package) -> Option<Presentation> {
    let types = pkg.content_types().ok()?;
    let main = pkg.parts().iter().find(|p| {
        types
            .get(&p.name)
            .is_some_and(|t| t.contains(PRESENTATION_TYPE) && t.ends_with(".main+xml"))
    })?;
    let mut deck = pkg.clone();
    deck.set_relationships(
        "/",
        &[Relationship {
            id: "rId1".into(),
            rel_type: bo_opc::REL_OFFICE_DOCUMENT.into(),
            target: main.name.trim_start_matches('/').into(),
            mode: TargetMode::Internal,
        }],
    );
    bo_pptx::read_pptx(&deck.write().ok()?).ok()
}

/// Read the theme of a `.thmx` package, of the first master of a `.pptx`, or of a bare
/// theme part.
pub(super) fn read(bytes: &[u8]) -> Option<ThemeSource> {
    let bare = |xml: &[u8], part: &str| bo_drawingml::theme::parse_theme(xml, part).ok();
    if bytes.first() == Some(&b'<') {
        return bare(bytes, "/theme/theme/theme1.xml").map(ThemeSource::from);
    }
    if bo_pptx::is_pptx(bytes) {
        return of_presentation(&bo_pptx::read_pptx(bytes).ok()?);
    }
    let pkg = Package::read(bytes, &Limits::default()).ok()?;
    if let Some(s) = deck_of_thmx(&pkg).as_ref().and_then(of_presentation) {
        return Some(s);
    }
    // Theme part as main part, or behind a theme manager (CORE-FMT-001).
    let (part, xml) = crate::variant::theme_part_of_thmx(&pkg)?;
    let mut s = ThemeSource::from(bare(&xml, &part)?);
    for r in pkg.relationships(&part).unwrap_or_default() {
        if r.mode == TargetMode::Internal && r.rel_type.ends_with("/image") {
            let name = bo_opc::resolve_target(&part, &r.target);
            if let Some(i) = pkg.part(&name).and_then(|p| image(&name, &p.data)) {
                s.images.push((r.id, i));
            }
        }
    }
    Some(s)
}

/// Read a theme file sent by the host (base64).
pub(super) fn read_b64(b64: &str) -> Option<ThemeSource> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .ok()?;
    read(&bytes)
}

/// Put the theme on master `m` (or on `all` masters). `view`: the master view is open,
/// where the slides are the masters and layouts.
pub(super) fn apply(tx: &mut Tx<'_>, src: ThemeSource, m: usize, all: bool, view: bool) -> R<()> {
    let mut theme = src.theme;
    // The pictures become parts of this deck, under new relationships of the theme.
    let mut rels: Vec<Rel> = Vec::new();
    for (id, i) in src.images {
        let part = add_part(tx, i.data, &i.ext, &i.mime)?;
        rels.push(Rel {
            id,
            rel_type: format!("{}image", bo_pptx::RELATIONSHIP_NS),
            target: super::clip::relative_target("/ppt/theme/theme1.xml", &part),
            external: false,
        });
    }
    for b in picture_fills(&mut theme) {
        // A picture that did not come (missing, linked) leaves no dangling id behind.
        b.link = None;
        b.embed = b.embed.take().filter(|id| rels.iter().any(|r| r.id == *id));
        if b.embed.is_some() && !b.blip_attrs.iter().any(|(k, _)| k == "xmlns:r") {
            b.blip_attrs.push((
                "xmlns:r".into(),
                bo_pptx::RELATIONSHIP_NS.trim_end_matches('/').into(),
            ));
        }
    }
    let mut old_parts: Vec<String> = Vec::new();
    pres_edit(tx, |p| {
        for t in themes_to_edit(p, m, all) {
            let old = &p.themes[t];
            old_parts.extend(
                old.info
                    .rels
                    .iter()
                    .filter(|r| is_image(r))
                    .map(|r| bo_opc::resolve_target(&old.info.part_name, &r.target)),
            );
            let mut new = theme.clone();
            // The part keeps its name and its other relationships; the new theme's
            // unmodelled children (and their namespaces) come with it.
            new.info.part_name.clone_from(&old.info.part_name);
            new.info.rels = rels.clone();
            for r in old.info.rels.iter().filter(|r| !is_image(r)) {
                if rels.iter().all(|n| n.id != r.id) {
                    new.info.rels.push(r.clone());
                }
            }
            p.themes[t] = new;
        }
        Ok(())
    })?;
    if let Some((bg, img)) = src.background {
        let part = match img {
            Some(i) => Some(add_part(tx, i.data, &i.ext, &i.mime)?),
            None => None,
        };
        let masters = if all {
            0..tx.pres.masters.len()
        } else {
            m..m + 1
        };
        for i in masters {
            if view {
                view_background(tx, i, &bg, part.as_deref())?;
            } else {
                old_parts.extend(master_background(tx, i, &bg, part.as_deref())?);
            }
        }
    }
    for p in old_parts {
        drop_if_unused(tx, &p)?;
    }
    Ok(())
}

/// `bg` with its picture under relationship `rid`.
fn with_picture(bg: &Background, rid: Option<String>) -> Background {
    let mut bg = bg.clone();
    if let Background::Props {
        fill: Fill::Picture(b),
        ..
    } = &mut bg
    {
        b.embed = rid;
        b.link = None;
    }
    bg
}

/// Master view: the master is a slide of the view, copied back when the command ends.
fn view_background(tx: &mut Tx<'_>, m: usize, bg: &Background, part: Option<&str>) -> R<()> {
    let Some(i) = view_targets(tx.pres)
        .iter()
        .position(|t| matches!(t, Target::Master(x) if *x == m))
    else {
        return refuse("noMaster");
    };
    let old_rid = tx
        .pres
        .slides
        .get(i)
        .and_then(super::master::background_rid);
    let rid = match part {
        Some(p) => Some(add_rel(tx, i, p)?),
        None => None,
    };
    let Some(old) = tx.pres.slides.get(i).cloned() else {
        return refuse("noMaster");
    };
    let mut s = old.clone();
    s.data.background = Some(with_picture(bg, rid));
    tx.op(SlideOp::Slides {
        index: i,
        remove: vec![old],
        insert: vec![s],
    })?;
    if let Some(o) = old_rid {
        drop_rel_if_unused(tx, i, &o)?;
    }
    Ok(())
}

/// Slides view: the background of master `m`; answers the picture part it no longer uses.
fn master_background(
    tx: &mut Tx<'_>,
    m: usize,
    bg: &Background,
    part: Option<&str>,
) -> R<Option<String>> {
    let mut gone = None;
    pres_edit(tx, |p| {
        let Some(x) = p.masters.get_mut(m) else {
            return refuse("noMaster");
        };
        let old = match &x.data.background {
            Some(Background::Props {
                fill: Fill::Picture(b),
                ..
            }) => b.embed.clone(),
            _ => None,
        };
        let rid = part.map(|part| {
            let id = (1..=x.info.rels.len() + 1)
                .map(|n| format!("rId{n}"))
                .find(|id| x.info.rels.iter().all(|r| &r.id != id))
                .unwrap_or_default();
            x.info.rels.push(Rel {
                id: id.clone(),
                rel_type: format!("{}image", bo_pptx::RELATIONSHIP_NS),
                target: super::clip::relative_target(&x.info.part_name, part),
                external: false,
            });
            id
        });
        x.data.background = Some(with_picture(bg, rid));
        // The old picture leaves unless something else of the master shows it.
        if let Some(o) = old {
            if !format!("{:?}", x.data).contains(&format!("\"{o}\"")) {
                if let Some(at) = x.info.rels.iter().position(|r| r.id == o) {
                    let r = x.info.rels.remove(at);
                    gone = Some(bo_opc::resolve_target(&x.info.part_name, &r.target));
                }
            }
        }
        Ok(())
    })?;
    Ok(gone)
}
