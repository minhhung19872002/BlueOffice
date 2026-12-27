//! Colours and fonts of one's own for the theme (ECMA-376 Part 1, §20.1.6.2 clrScheme,
//! §20.1.4.1.18 fontScheme), and the themes the deck already has: Customize Colors, Customize
//! Fonts and "This Presentation" of the Design tab.
//!
//! A colour set made here becomes the scheme of the theme and is also kept in the list of
//! further schemes (§20.1.6.5 extraClrSchemeLst), so it stays in the deck when another set
//! is chosen.

use super::master::{pres_edit, themes_to_edit, THEMES};
use super::ops::Tx;
use super::theme_library::SLOTS;
use super::{refuse, EditError, R};
use bo_drawingml::color::{find_color, resolve, ColorContext};
use bo_drawingml::theme::{extra_schemes, forget_scheme, keep_scheme, scheme_rgb};
use bo_model::slide::{Color, Presentation, Theme, XmlElement};
use serde::Serialize;

/// Longest name of a set.
const MAX_NAME: usize = 255;

/// A colour set kept in the deck.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedColors {
    /// Its name.
    pub name: String,
    /// `RRGGBB` of the twelve slots in schema order.
    pub colors: Vec<String>,
}

/// A theme of the deck for the gallery.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckTheme {
    /// The first master that has it.
    pub master: usize,
    /// Its name.
    pub name: String,
    /// The six accents, `RRGGBB`.
    pub colors: Vec<String>,
    /// Heading and body typeface.
    pub fonts: [String; 2],
    /// Background from top to bottom.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<[String; 2]>,
    /// Shapes of one of our themes on its title slide.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub decor: Vec<super::theme_look::DecorOut>,
}

/// The twelve colours of a theme, `RRGGBB` in schema order (black for one that is missing).
pub(super) fn scheme(t: &Theme) -> Vec<String> {
    let rgb = scheme_rgb(t);
    SLOTS
        .iter()
        .map(|s| {
            rgb.iter().find(|(k, _)| k == s).map_or_else(
                || "000000".to_owned(),
                |(_, c)| format!("{:02X}{:02X}{:02X}", c.r, c.g, c.b),
            )
        })
        .collect()
}

/// Heading and body typeface of a theme.
pub(super) fn font_pair(t: &Theme) -> [String; 2] {
    [
        t.fonts.major.latin.typeface.clone(),
        t.fonts.minor.latin.typeface.clone(),
    ]
}

/// The colour sets kept beside the scheme of the theme.
pub(super) fn kept_colors(t: &Theme) -> Vec<NamedColors> {
    let cx = ColorContext {
        theme: Some(t),
        ..Default::default()
    };
    let slot = |e: &XmlElement, s: &str| {
        let c = resolve(&find_color(e.child(&format!("a:{s}"))?)?, &cx);
        Some(format!("{:06X}", c.to_hex() & 0x00FF_FFFF))
    };
    extra_schemes(t)
        .filter_map(|e| {
            Some(NamedColors {
                name: e.attr("name")?.to_owned(),
                colors: SLOTS.iter().map(|s| slot(e, s)).collect::<Option<_>>()?,
            })
        })
        .collect()
}

/// The themes of the masters, each once.
pub(super) fn deck_themes(pres: &Presentation) -> Vec<DeckTheme> {
    let mut seen: Vec<usize> = Vec::new();
    let mut out = Vec::new();
    for (i, m) in pres.masters.iter().enumerate() {
        let Some(t) = pres.themes.get(m.theme) else {
            continue;
        };
        if seen.contains(&m.theme) {
            continue;
        }
        seen.push(m.theme);
        let colors = scheme(t);
        // §19.3.1.6 clrMap: which slot is the background and which the text of this master.
        let rgb = |name: &str| {
            let to = m
                .clr_map
                .iter()
                .find(|(k, _)| k == name)
                .map_or(name, |(_, v)| v.as_str());
            SLOTS
                .iter()
                .position(|s| *s == to)
                .map_or_else(|| "FFFFFF".to_owned(), |n| colors[n].clone())
        };
        let own = own_look(t);
        let (background, decor) = match own {
            Some(id) => super::theme_look::preview(id, &rgb),
            None => (Some([rgb("bg1"), rgb("bg1")]), Vec::new()),
        };
        out.push(DeckTheme {
            master: i,
            name: t
                .name
                .clone()
                .filter(|n| !n.is_empty())
                .or_else(|| m.data.name.clone())
                .unwrap_or_default(),
            colors: colors[4..10].to_vec(),
            fonts: font_pair(t),
            background,
            decor,
        });
    }
    out
}

/// The id of our theme `t` was made from.
fn own_look(t: &Theme) -> Option<&'static str> {
    THEMES
        .iter()
        .find(|x| Some(x.name) == t.name.as_deref())
        .map(|x| x.id)
}

/// `RRGGBB`.
fn hex(s: &str) -> Option<u32> {
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(s, 16).ok())
        .flatten()
}

/// `setThemeParts`: the colours and / or fonts under `name` for the theme of master `m`, or of
/// `all`.
pub(super) fn set(
    tx: &mut Tx<'_>,
    m: usize,
    all: bool,
    colors: Option<&[String]>,
    fonts: Option<&[String; 2]>,
    name: &str,
) -> R<()> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return refuse("badName");
    }
    let colors = match colors {
        Some(c) if c.len() == SLOTS.len() => Some(
            c.iter()
                .map(|v| hex(v))
                .collect::<Option<Vec<u32>>>()
                .ok_or(EditError::Refused("badColor"))?,
        ),
        Some(_) => return refuse("badColor"),
        None => None,
    };
    if fonts.is_some_and(|f| {
        f.iter()
            .any(|x| x.trim().is_empty() || x.chars().count() > MAX_NAME)
    }) {
        return refuse("badFont");
    }
    pres_edit(tx, |p| {
        for t in themes_to_edit(p, m, all) {
            let th = &mut p.themes[t];
            if let Some(c) = &colors {
                name.clone_into(&mut th.colors.name);
                th.colors.colors = SLOTS
                    .iter()
                    .zip(c)
                    .map(|(s, v)| ((*s).to_owned(), Color::srgb(*v)))
                    .collect();
                let scheme = th.colors.clone();
                keep_scheme(th, &scheme);
            }
            if let Some([major, minor]) = fonts {
                name.clone_into(&mut th.fonts.name);
                major.trim().clone_into(&mut th.fonts.major.latin.typeface);
                minor.trim().clone_into(&mut th.fonts.minor.latin.typeface);
            }
        }
        Ok(())
    })
}

/// `forgetThemeColors`: the set `name` leaves the list; the colours of the theme stay.
pub(super) fn forget(tx: &mut Tx<'_>, name: &str) -> R<()> {
    pres_edit(tx, |p| {
        for t in &mut p.themes {
            if extra_schemes(t).any(|e| e.attr("name") == Some(name)) {
                forget_scheme(t, name);
            }
        }
        Ok(())
    })
}

/// `applyDeckTheme`: the theme, background and ground of master `from` for master `m`.
pub(super) fn apply_deck(tx: &mut Tx<'_>, m: usize, from: usize, view: bool) -> R<()> {
    if from == m {
        return Ok(());
    }
    let theme =
        super::theme_media::of_master(tx.pres, from).ok_or(EditError::Refused("noTheme"))?;
    let look = tx
        .pres
        .masters
        .get(from)
        .and_then(|x| tx.pres.themes.get(x.theme))
        .and_then(own_look);
    let own = theme.has_background();
    super::theme_media::apply(tx, theme, m, false, view)?;
    super::theme_look::put(tx, look, m, false, view, own)?;
    pres_edit(tx, |p| {
        let map = p.masters.get(from).map(|x| x.clr_map.clone());
        if let (Some(map), Some(x)) = (map, p.masters.get_mut(m)) {
            x.clr_map = map;
        }
        Ok(())
    })
}
