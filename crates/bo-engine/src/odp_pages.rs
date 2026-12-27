//! The master pages of an `.odp` written from a deck: each master and after it its layouts, named
//! so that the reference application finds them again ([`bo_odf::OdpMaster::name`]).

use super::{hex3, odp_gradient, odp_picture, odp_shape};
use bo_odf::{OdpBackground, OdpField, OdpMaster, OdpShape};
use bo_pptx::{FlatBackground, FlatDeck, FlatPage, FlatPattern, FlatShape, FlatSlide};

/// The master pages; one is added for slides that show something else than their layout does.
pub(super) struct Pages {
    pub list: Vec<OdpMaster>,
    /// Where each layout of the deck is in `list`.
    layouts: Vec<usize>,
    /// How many layouts each master has.
    count: Vec<usize>,
}

impl Pages {
    pub fn new(deck: &FlatDeck) -> Self {
        let mut out = Pages {
            list: Vec::new(),
            layouts: vec![0; deck.layouts.len()],
            count: vec![0; deck.masters.len()],
        };
        for (m, master) in deck.masters.iter().enumerate() {
            let name = format!("Master{}-{}", m + 1, word(&master.name, "Theme"));
            out.list.push(page(master, name));
            for (i, l) in deck.layouts.iter().enumerate() {
                if l.master == m {
                    out.layouts[i] = out.add(l);
                }
            }
        }
        out
    }

    fn add(&mut self, l: &FlatPage) -> usize {
        let n = self.count.get_mut(l.master).map_or(1, |n| {
            *n += 1;
            *n
        });
        let kind = l.kind.as_deref().unwrap_or("cust");
        let name = format!(
            "Master{}-Layout{n}-{}-{}",
            l.master + 1,
            word(kind, "cust"),
            word(&l.name, "Layout")
        );
        self.list.push(page(l, name));
        self.list.len() - 1
    }

    /// The page of a slide, and whether the slide hides what is on it.
    pub fn of(&mut self, deck: &FlatDeck, s: &FlatSlide) -> (usize, bool) {
        let Some(l) = deck.layouts.get(s.layout) else {
            return (0, false);
        };
        let at = self.layouts[s.layout];
        let behind: Vec<OdpShape> = s.shapes[..s.behind].iter().map(shown).collect();
        let ground = FlatBackground {
            color: s.background,
            gradient: s.background_gradient.clone(),
            picture: s.background_picture.clone(),
            pattern: s.background_pattern.clone(),
        };
        let same_ground = s.own_background || ground == l.background;
        if same_ground && behind.is_empty() {
            return (at, l.behind > 0);
        }
        if same_ground && self.list[at].shapes[..l.behind] == behind[..] {
            return (at, false);
        }
        // Other colours or numbers: a layout of its own, once for all slides alike.
        let own = FlatPage {
            shapes: [&s.shapes[..s.behind], &l.shapes[l.behind..]].concat(),
            behind: s.behind,
            // All it shows is on it, in these colours.
            of_master: 0,
            hides_master: true,
            background: if s.own_background {
                l.background.clone()
            } else {
                ground
            },
            ..l.clone()
        };
        let made = page(&own, String::new());
        let known = self.list.iter().position(|p| {
            p.shapes == made.shapes
                && p.background == made.background
                && p.name
                    .starts_with(&format!("Master{}-Layout", l.master + 1))
        });
        (known.unwrap_or_else(|| self.add(&own)), false)
    }
}

/// A shape behind those of slides, the same for all of them: the number is each slide's.
fn shown(f: &FlatShape) -> OdpShape {
    let mut s = odp_shape(f);
    for r in s.paragraphs.iter_mut().flat_map(|p| &mut p.runs) {
        if r.field == Some(OdpField::PageNumber) {
            r.text = "‹#›".to_owned();
        }
    }
    s
}

fn page(p: &FlatPage, name: String) -> OdpMaster {
    let places = p.shapes[p.behind..].iter().map(|f| {
        let mut s = odp_shape(f);
        // §19.392 presentation:class of the date, footer and number of the slides.
        s.class = match f.placeholder.as_deref() {
            Some("dt") => Some("date-time".to_owned()),
            Some("ftr") => Some("footer".to_owned()),
            Some("sldNum") => Some("page-number".to_owned()),
            _ => s.class,
        };
        s
    });
    OdpMaster {
        name,
        of_master: p.of_master,
        hides_master: p.hides_master,
        own_background: p.own_background,
        shapes: (p.shapes[..p.behind].iter().map(shown))
            .chain(places)
            .collect(),
        background: background(&p.background),
        ..OdpMaster::default()
    }
}

/// A name as a part of a style name: letters, digits, `-`, `_` and `.`, others as `-`.
fn word(name: &str, or: &str) -> String {
    let out: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '-' | '_' | '.' => c,
            c if c.is_alphanumeric() => c,
            _ => '-',
        })
        .collect();
    if out.is_empty() {
        or.to_owned()
    } else {
        out
    }
}

/// What fills a page; a pattern as a small picture that is repeated, which every reader draws.
pub(super) fn background(b: &FlatBackground) -> OdpBackground {
    OdpBackground {
        color: b.color.map(hex3),
        gradient: b.gradient.as_ref().map(odp_gradient),
        picture: b
            .picture
            .as_ref()
            .map(odp_picture)
            .or_else(|| Some(((tile(b.pattern.as_ref()?)?, "png".to_owned()), true))),
    }
}

/// The 8 × 8 dots of a pattern as a PNG.
fn tile(p: &FlatPattern) -> Option<Vec<u8>> {
    let rows = bo_drawingml::pattern::tile(&p.preset)?;
    let dots = rows.iter().flat_map(|row| {
        (0..8).flat_map(move |x| {
            let [r, g, b] = if row & (0x80 >> x) != 0 { p.fg } else { p.bg };
            [r, g, b, 255]
        })
    });
    let dots: Vec<u8> = dots.collect();
    Some(bo_model3d::scene::encode_png(8, 8, &dots))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bo_pptx::FlatPaint;

    fn shape(name: &str, placeholder: Option<&str>) -> FlatShape {
        FlatShape {
            name: name.into(),
            geometry: "rect".into(),
            placeholder: placeholder.map(str::to_owned),
            fill: FlatPaint::Solid([1, 2, 3]),
            cx: 100,
            cy: 100,
            ..FlatShape::default()
        }
    }

    fn deck() -> FlatDeck {
        let white = FlatBackground {
            color: Some([255; 3]),
            ..FlatBackground::default()
        };
        let layout = |name: &str, kind: &str| FlatPage {
            name: name.into(),
            kind: Some(kind.into()),
            shapes: vec![shape("Bar", None), shape("Title", Some("title"))],
            behind: 1,
            background: white.clone(),
            ..FlatPage::default()
        };
        FlatDeck {
            masters: vec![FlatPage {
                name: "Harbour \"1\"".into(),
                ..layout("", "")
            }],
            layouts: vec![
                layout("Title Slide", "title"),
                layout("Chỉ có <chữ>", "obj"),
            ],
            ..FlatDeck::default()
        }
    }

    // source: a deck with shapes on its master and layouts saved as .odp by the reference
    // application and read again.
    #[test]
    fn layouts_follow_their_master_by_name() {
        let deck = deck();
        let mut pages = Pages::new(&deck);
        let slide = |shapes: Vec<FlatShape>, ground: [u8; 3]| FlatSlide {
            layout: 1,
            behind: shapes.len(),
            shapes,
            background: Some(ground),
            ..FlatSlide::default()
        };
        let bar = || vec![shape("Bar", None)];
        assert_eq!(pages.of(&deck, &slide(bar(), [255; 3])), (2, false));
        assert_eq!(pages.of(&deck, &slide(Vec::new(), [255; 3])), (2, true));
        // A background of its own is no matter of the page; colours of its own are.
        let mut own = slide(bar(), [9; 3]);
        assert_eq!(pages.of(&deck, &own), (3, false));
        assert_eq!(pages.of(&deck, &own), (3, false));
        own.own_background = true;
        assert_eq!(pages.of(&deck, &own), (2, false));
        let names: Vec<_> = pages.list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Master1-Harbour--1-",
                "Master1-Layout1-title-Title-Slide",
                "Master1-Layout2-obj-Chỉ-có--chữ-",
                "Master1-Layout3-obj-Chỉ-có--chữ-",
            ]
        );
    }

    #[test]
    fn a_pattern_becomes_a_tile() {
        let b = background(&FlatBackground {
            color: Some([200, 0, 0]),
            pattern: Some(FlatPattern {
                preset: "smGrid".into(),
                fg: [200, 0, 0],
                bg: [255; 3],
            }),
            ..FlatBackground::default()
        });
        let ((data, ext), repeated) = b.picture.expect("a picture");
        assert_eq!((ext.as_str(), repeated), ("png", true));
        assert_eq!(&data[..8], b"\x89PNG\r\n\x1a\n");
    }
}
