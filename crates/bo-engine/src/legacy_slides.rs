//! Opening `.ppt` ([MS-PPT] via `bo-binary`, see `legacy_ppt`) and `.odp` (ODF 1.3 via `bo-odf`)
//! decks in BlueSlide: their shapes, pictures, text and notes become a
//! PresentationML package (`bo_pptx::build`), which is then opened like any
//! `.pptx` and saved as `.pptx`.

use bo_model::slide::Autofit;
use bo_pptx::build::{
    CellSpec, DeckSpec, LayoutKind, LineSpec, Paint, ParaSpec, Picture, Placeholder, RowSpec,
    ShapeSpec, SlideSpec, TableSpec,
};

use crate::legacy_odp;

pub(crate) fn rgb(c: u32) -> String {
    format!("{:06X}", c & 0x00FF_FFFF)
}

pub(crate) fn layout_for(shapes: &[ShapeSpec]) -> LayoutKind {
    if shapes.iter().any(|s| {
        matches!(
            s.placeholder,
            Some(Placeholder::CenterTitle | Placeholder::SubTitle)
        )
    }) {
        LayoutKind::Title
    } else if shapes
        .iter()
        .any(|s| matches!(s.placeholder, Some(Placeholder::Title | Placeholder::Body)))
    {
        LayoutKind::TitleContent
    } else {
        LayoutKind::Blank
    }
}

/// `.odp` deck → package spec.
pub(crate) fn odp_deck(deck: &bo_odf::OdpDeck) -> DeckSpec {
    let mut out = DeckSpec {
        width: deck.width,
        height: deck.height,
        ..DeckSpec::default()
    };
    let pages: Vec<String> = (1..)
        .zip(&deck.slides)
        .map(|(n, s)| {
            if s.name.is_empty() {
                page_name(n)
            } else {
                s.name.clone()
            }
        })
        .collect();
    let link_to = |href: &String| link_of_odp(href, &pages);
    let convert = |list: &[bo_odf::OdpShape], master: Option<&bo_odf::OdpMaster>| {
        let mut shapes = Vec::new();
        for (i, s) in list.iter().enumerate() {
            // A picture or a chart in its frame is one of its own, an empty frame waits for it.
            let placeholder = legacy_odp::placeholder(s.class.as_deref()).filter(|_| {
                let of = s.class.as_deref().unwrap_or_default();
                !matches!(of, "object" | "graphic" | "chart" | "table")
                    || (s.paragraphs.is_empty()
                        && s.image.is_none()
                        && s.chart.is_none()
                        && s.table.is_none()
                        && s.math.is_none())
            });
            let chart = s.chart.as_ref().and_then(legacy_odp::chart_spec);
            let paint = |p: &bo_odf::Paint| match p {
                bo_odf::Paint::Inherit => None,
                bo_odf::Paint::None => Some(Paint::None),
                bo_odf::Paint::Solid(c) => Some(Paint::Solid(c.clone())),
            };
            let fill = legacy_odp::special_fill(s)
                .or_else(|| s.hatch.as_ref().map(pattern_paint))
                .or_else(|| {
                    s.gradient
                        .as_ref()
                        .map(|g| Paint::Gradient(gradient_spec(g)))
                })
                .or_else(|| paint(&s.fill))
                .or_else(|| {
                    // Unstyled frames and text boxes are transparent.
                    (placeholder.is_none() && (s.geometry == "rect" || s.image.is_some()))
                        .then_some(Paint::None)
                });
            let line = match &s.stroke {
                bo_odf::Paint::Solid(c) => {
                    let width = s.stroke_width.unwrap_or(9525);
                    Some(LineSpec {
                        color: Some(c.clone()),
                        width,
                        dash: s.dash.as_ref().filter(|d| !d.foreign).map(prst_dash),
                        own_dash: s
                            .dash
                            .as_ref()
                            .filter(|d| d.foreign)
                            .map(own_dash)
                            .unwrap_or_default(),
                        head: s.marker_start.as_ref().map(|m| arrow_spec(m, width)),
                        tail: s.marker_end.as_ref().map(|m| arrow_spec(m, width)),
                    })
                }
                bo_odf::Paint::None => Some(LineSpec {
                    color: None,
                    width: 0,
                    ..LineSpec::default()
                }),
                bo_odf::Paint::Inherit if placeholder.is_none() => Some(LineSpec {
                    color: None,
                    width: 0,
                    ..LineSpec::default()
                }),
                bo_odf::Paint::Inherit => None,
            };
            shapes.push(ShapeSpec {
                name: if s.name.is_empty() {
                    format!("Shape {}", i + 1)
                } else {
                    s.name.clone()
                },
                alt: s.alt.clone(),
                columns: s.columns,
                fill_alpha: s.fill_opacity,
                x: s.x,
                y: s.y,
                cx: s.cx,
                cy: s.cy,
                rot: s.rotation,
                flip_h: s.flip_h,
                flip_v: s.flip_v,
                geometry: match &*s.geometry {
                    "chart" if chart.is_none() => "rect".to_owned(),
                    name => known_preset(name),
                },
                adjust: s.adjust.clone(),
                fill,
                line,
                placeholder,
                text: match master.map(|m| legacy_odp::levels_of(m, placeholder)) {
                    _ if s.math.is_some() => legacy_odp::equation(s).into_iter().collect(),
                    Some(l) if !l.is_empty() => legacy_odp::paragraphs(&s.paragraphs, l, &link_to),
                    _ => para_specs(&s.paragraphs, placeholder, &link_to),
                },
                anchor: s.anchor.clone(),
                autofit: s.autofit.map(|f| match f {
                    bo_odf::OdpAutofit::None => Autofit::None,
                    bo_odf::OdpAutofit::Grow => Autofit::Shape,
                    bo_odf::OdpAutofit::Shrink {
                        font_scale,
                        line_reduction,
                    } => Autofit::Normal {
                        font_scale,
                        ln_spc_reduction: line_reduction,
                    },
                }),
                picture: s
                    .image
                    .as_ref()
                    .filter(|_| s.math.is_none() || legacy_odp::equation(s).is_none())
                    .filter(|_| chart.is_none())
                    .map(|(data, ext)| Picture {
                        data: data.clone(),
                        ext: ext.clone(),
                    }),
                table: s.table.as_ref().map(|t| table_spec(t, &link_to)),
                path: s.path.as_deref().map(path_specs),
                text_area: s.text_area,
                shadow: s.shadow.as_ref().map(shadow_spec),
                media: s.media.as_ref().map(|m| bo_pptx::build::MediaSpec {
                    data: m.data.clone(),
                    ext: m.ext.clone(),
                    video: m.video,
                }),
                group: s.group.clone(),
                group_looks: (s.group_looks.iter())
                    .map(|g| bo_pptx::build::GroupSpec {
                        number: g.number,
                        name: g.name.clone(),
                        alt: g.alt.clone(),
                        frame: None,
                    })
                    .collect(),
                link: match (&s.link, &s.action) {
                    (Some(l), _) => link_to(l),
                    (None, Some(a)) => SHOW_ACTIONS
                        .iter()
                        .find(|(odf, _)| odf == a)
                        .map(|(_, jump)| format!("{SHOW_JUMP}{jump}")),
                    (None, None) => None,
                },
                insets: s.insets,
                no_wrap: s.no_wrap,
                crop: s.crop,
                chart,
                ..ShapeSpec::default()
            });
        }
        shapes
    };
    out.masters = legacy_odp::masters(deck, &|l| convert(l, None));
    for slide in &deck.slides {
        let shapes = convert(
            &slide.shapes,
            slide.master.and_then(|m| deck.masters.get(m)),
        );
        out.slides.push(SlideSpec {
            id: None,
            comments: crate::legacy_comments::threads(&slide.comments, &mut out.authors),
            layout: layout_for(&shapes),
            shapes,
            notes: slide.notes.clone(),
            background: slide.background.clone(),
            background_gradient: slide.background_gradient.as_ref().map(gradient_spec),
            transition: slide.transition.as_ref().map(transition_spec),
            animations: anim_specs(&slide.animations, &slide.shapes),
            timing: None,
            hidden: slide.hidden,
            master: slide.master.unwrap_or(0),
            hide_master_shapes: slide.hide_master_shapes,
            background_fill: slide
                .background_picture
                .as_ref()
                .map(legacy_odp::fill_picture),
        });
    }
    out
}

/// Start of the action of a jump of the show (ECMA-376 Part 1, §21.1.2.3.5 hlinkClick@action).
const SHOW_JUMP: &str = "ppaction://hlinkshowjump?jump=";
/// ODF `presentation:action` (§10.9.2 `presentation:event-listener`) and the jump it is.
const SHOW_ACTIONS: [(&str, &str); 6] = [
    ("next-page", "nextslide"),
    ("previous-page", "previousslide"),
    ("first-page", "firstslide"),
    ("last-page", "lastslide"),
    ("last-visited-page", "lastslideviewed"),
    ("stop", "endshow"),
];

/// Name of page `n` (from 1) of a written deck.
fn page_name(n: usize) -> String {
    format!("page{n}")
}

/// The link of a run or shape as the address ODF writes; a jump of the show has none.
fn odp_href(link: &str) -> Option<String> {
    if let Some(n) = link.strip_prefix('#') {
        return n.parse().ok().map(|n| format!("#{}", page_name(n)));
    }
    (!link.starts_with("ppaction:")).then(|| link.to_owned())
}

/// An ODF address as [`ShapeSpec::link`]: a page of the deck by its number; `None` for a place
/// the deck does not have and for the actions only this crate may write.
fn link_of_odp(href: &str, pages: &[String]) -> Option<String> {
    let Some(name) = href.strip_prefix('#') else {
        return (!href.starts_with("ppaction:")).then(|| href.to_owned());
    };
    let name = percent_decoded(name);
    let at = pages.iter().position(|p| *p == name)?;
    Some(format!("#{}", at + 1))
}

/// `%XX` of an address (RFC 3986, §2.1) as text.
fn percent_decoded(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| s.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// `.odp` paragraphs → paragraph specs. The body placeholder's bullets stay inherited, and a
/// paragraph of it outside a list item says that it has none; elsewhere a bullet is explicit.
fn para_specs(
    paras: &[bo_odf::OdpParagraph],
    placeholder: Option<Placeholder>,
    link_to: &dyn Fn(&String) -> Option<String>,
) -> Vec<ParaSpec> {
    paras
        .iter()
        .map(|p| ParaSpec {
            runs: p
                .runs
                .iter()
                .map(|r| legacy_odp::run(r, &bo_odf::OdpRun::default(), link_to))
                .collect(),
            level: p.level,
            align: p.align.clone(),
            bullet: match placeholder {
                Some(Placeholder::Body) => (!p.bullet).then_some(false),
                // Inherited or not depending on the layout it lands on.
                Some(Placeholder::SubTitle) => Some(p.bullet),
                _ => p.bullet.then_some(true),
            },
            // Numbers are never the placeholder's inherited mark: always explicit.
            numbered: p.numbered,
            number_scheme: p.number_scheme.clone(),
            number_start: p.number_start,
            // ODF margins are 0 unless said; the outline of the new deck has others.
            margin_left: p.margin_left.or_else(|| plain_outline(p, placeholder)),
            indent: p.indent.or_else(|| plain_outline(p, placeholder)),
            ..legacy_odp::looks(p)
        })
        .collect()
}

/// The margin and indent of an outline paragraph outside a list that names neither.
fn plain_outline(p: &bo_odf::OdpParagraph, placeholder: Option<Placeholder>) -> Option<i64> {
    (placeholder == Some(Placeholder::Body) && !p.bullet && p.level == 0).then_some(0)
}

/// An `.odp` table → a table spec: a cell covered by a span becomes `hMerge` when the
/// spanning cell is to its left in the same rows, `vMerge` when it is above (both for the
/// inside of a block), as ECMA-376 Part 1, §21.1.3.16 tc lays a merged block out.
fn table_spec(t: &bo_odf::OdpTable, link_to: &dyn Fn(&String) -> Option<String>) -> TableSpec {
    let cols = t.columns.len();
    // (h_merge, v_merge) of every grid position a span covers.
    let mut merged = vec![vec![(false, false); cols]; t.rows.len()];
    for (ri, row) in t.rows.iter().enumerate() {
        for (ci, c) in row.cells.iter().enumerate().take(cols) {
            if c.covered {
                continue;
            }
            for (dr, m) in merged
                .iter_mut()
                .skip(ri)
                .take(c.row_span.max(1) as usize)
                .enumerate()
            {
                for (dc, slot) in m
                    .iter_mut()
                    .skip(ci)
                    .take(c.col_span.max(1) as usize)
                    .enumerate()
                {
                    if dr > 0 || dc > 0 {
                        *slot = (dc > 0, dr > 0);
                    }
                }
            }
        }
    }
    TableSpec {
        // A look of another program's own names means nothing here.
        style: t
            .template
            .clone()
            .filter(|t| bo_pptx::table_presets::preset(t).is_some()),
        parts: t.parts,
        columns: t.columns.clone(),
        rows: t
            .rows
            .iter()
            .enumerate()
            .map(|(ri, row)| RowSpec {
                height: row.height,
                cells: row
                    .cells
                    .iter()
                    .enumerate()
                    .take(cols)
                    .map(|(ci, c)| {
                        let (h_merge, v_merge) = merged[ri][ci];
                        CellSpec {
                            grid_span: if c.covered { 1 } else { c.col_span.max(1) },
                            row_span: if c.covered { 1 } else { c.row_span.max(1) },
                            h_merge,
                            v_merge,
                            fill: match &c.fill {
                                bo_odf::Paint::Solid(col) => Some(col.clone()),
                                _ => None,
                            },
                            paint: None,
                            vertical: None,
                            borders: std::array::from_fn(|i| {
                                c.borders[i].as_ref().map(|(col, w)| LineSpec {
                                    color: Some(col.clone()),
                                    width: *w,
                                    ..LineSpec::default()
                                })
                            }),
                            margins: [
                                c.padding[0].unwrap_or(91_440),
                                c.padding[1].unwrap_or(91_440),
                                c.padding[2].unwrap_or(45_720),
                                c.padding[3].unwrap_or(45_720),
                            ],
                            anchor: c.anchor.clone(),
                            text: para_specs(&c.paragraphs, None, link_to),
                        }
                    })
                    .collect(),
            })
            .collect(),
    }
}

fn hex3(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn flat_paint(p: &bo_pptx::FlatPaint) -> bo_odf::Paint {
    match p {
        bo_pptx::FlatPaint::None => bo_odf::Paint::None,
        bo_pptx::FlatPaint::Solid(c) => bo_odf::Paint::Solid(hex3(*c)),
    }
}

fn flat_paragraphs(paras: &[bo_pptx::FlatParagraph]) -> Vec<bo_odf::OdpParagraph> {
    paras
        .iter()
        .map(|p| bo_odf::OdpParagraph {
            runs: p
                .runs
                .iter()
                .map(|r| bo_odf::OdpRun {
                    strike: r.strike.as_deref().map(|s| {
                        if s == "dblStrike" {
                            "double"
                        } else {
                            "single"
                        }
                        .to_owned()
                    }),
                    highlight: r.highlight.map(hex3),
                    caps: r.caps.clone(),
                    spacing: r.spacing,
                    omml: r.omml.clone(),
                    text: r.text.clone(),
                    bold: r.bold,
                    italic: r.italic,
                    underline: r.underline,
                    size: Some(r.size),
                    color: r.color.map(hex3),
                    font: r.font.clone(),
                    // A jump of the show has no address a text:a could name.
                    link: r.link.as_deref().and_then(odp_href),
                    #[allow(clippy::cast_possible_truncation)] // clamped
                    position: (f64::from(r.baseline) / 1000.0)
                        .round()
                        .clamp(-100.0, 100.0) as i32,
                    field: r.slide_number.then_some(bo_odf::OdpField::PageNumber),
                    shadow: None,
                })
                .collect(),
            align: p.align.clone(),
            level: p.level,
            bullet: p.bullet,
            numbered: p.numbered,
            number_scheme: p.number_scheme.clone(),
            number_start: p.number_start,
            margin_left: p.margin_left,
            indent: p.indent,
            line_spacing: p.line_spacing.map(odp_spacing),
            space_before: p.space_before.map(|g| around(p, g)),
            space_after: p.space_after.map(|g| around(p, g)),
            bullet_char: look(p).map(|b| b.char.clone()),
            bullet_font: look(p).and_then(|b| b.font.clone()),
            bullet_color: look(p).and_then(|b| b.color.map(hex3)),
            bullet_size: look(p).and_then(|b| Some((b.size? + 500) / 1000)),
        })
        .collect()
}

/// What the bullet of a list paragraph looks like.
fn look(p: &bo_pptx::FlatParagraph) -> Option<&bo_pptx::FlatBullet> {
    p.bullet_look.as_ref().filter(|_| p.bullet)
}

fn odp_spacing(g: bo_model::slide::Spacing) -> bo_odf::OdpSpacing {
    match g {
        bo_model::slide::Spacing::Percent(v) => bo_odf::OdpSpacing::Percent(v),
        bo_model::slide::Spacing::Points(v) => bo_odf::OdpSpacing::Points(v),
    }
}

/// The space before or after a paragraph as a length: a part of the line (§21.1.2.2.11 spcPct)
/// is one of the parent style's margin in ODF (§20.209 fo:margin-top). A line is 1.2 times its text.
fn around(p: &bo_pptx::FlatParagraph, g: bo_model::slide::Spacing) -> bo_odf::OdpSpacing {
    match g {
        bo_model::slide::Spacing::Percent(v) => {
            let size = p.runs.iter().map(|r| r.size).max().unwrap_or(1800);
            #[allow(clippy::cast_possible_truncation)] // sizes up to 4000 pt
            let v = (f64::from(size) * 1.2 * f64::from(v) / 100_000.0).round() as i32;
            bo_odf::OdpSpacing::Points(v)
        }
        points @ bo_model::slide::Spacing::Points(_) => odp_spacing(points),
    }
}

/// The SMIL `from…` subtype for a PresentationML direction (§19.7.53 ST_TransitionSideDirectionType:
/// the direction the slide moves; `l` comes in from the right).
fn from_side(dir: &str) -> &'static str {
    match dir {
        "r" => "fromLeft",
        "u" => "fromBottom",
        "d" => "fromTop",
        // §19.7.52 ST_TransitionEightDirectionType diagonals.
        "rd" => "fromTopLeft",
        "ld" => "fromTopRight",
        "ru" => "fromBottomLeft",
        "lu" => "fromBottomRight",
        _ => "fromRight",
    }
}

/// The PresentationML direction of a SMIL `from…` subtype (inverse of [`from_side`]).
fn side_of(subtype: &str) -> &'static str {
    match subtype {
        "fromLeft" => "r",
        "fromBottom" => "u",
        "fromTop" => "d",
        "fromTopLeft" => "rd",
        "fromTopRight" => "ld",
        "fromBottomLeft" => "ru",
        "fromBottomRight" => "lu",
        _ => "l",
    }
}

/// Pin-wheel blades (SMIL `pinWheelWipe` / `clockWipe`) for §19.3.1.55 wheel `spokes`.
const WHEELS: [(&str, &str, &str); 6] = [
    ("1", "clockWipe", "clockwiseTwelve"),
    ("2", "pinWheelWipe", "twoBladeVertical"),
    ("3", "pinWheelWipe", "threeBlade"),
    ("4", "pinWheelWipe", "fourBlade"),
    ("8", "pinWheelWipe", "eightBlade"),
    ("1", "pinWheelWipe", "oneBlade"),
];

/// A PresentationML transition (§19.3.1.50) as an ODF page transition (SMIL 2.0 types and
/// subtypes as ODF lists them, §20.226 / §20.225): the effect, its speed (§19.7.54 fast /
/// med / slow, or [MS-PPTX] p14:dur in thirds of a second) and the automatic advance.
/// Effects without a SMIL counterpart become a cross-fade, with the effect itself beside it.
fn odp_transition(t: &bo_model::slide::Transition) -> Option<bo_odf::OdpTransition> {
    let (ty, sub, reverse, fade) = odp_smil(t);
    let speed = match (t.dur_ms, t.speed.as_deref()) {
        (Some(ms), _) if ms <= 600 => Some("fast"),
        (Some(ms), _) if ms <= 900 => Some("medium"),
        (Some(_), _) | (None, Some("slow")) => Some("slow"),
        (None, Some("fast")) => Some("fast"),
        (None, Some("med")) => Some("medium"),
        (None, _) => None,
    };
    let out = bo_odf::OdpTransition {
        smil_type: ty.into(),
        subtype: sub.into(),
        reverse,
        fade_color: fade.map(Into::into),
        speed: speed.map(Into::into),
        advance_after_ms: t.advance_after_ms,
        original: None,
    };
    let original = original_transition(t, &out);
    let out = bo_odf::OdpTransition { original, ..out };
    (!out.smil_type.is_empty() || out.advance_after_ms.is_some() || out.original.is_some())
        .then_some(out)
}

/// SMIL type, subtype, reversed and fade colour of a PresentationML transition.
fn odp_smil(
    t: &bo_model::slide::Transition,
) -> (&'static str, &'static str, bool, Option<&'static str>) {
    use bo_model::slide::TransitionKind as K;
    let attr = |k: &str| {
        t.attrs
            .iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.as_str())
            .or(if k == "dir" { t.dir.as_deref() } else { None })
    };
    let dir = attr("dir");
    match &t.kind {
        None | Some(K::Cut) => ("", "", false, None),
        Some(K::Fade) if matches!(attr("thruBlk"), Some("1" | "true")) => {
            ("fade", "fadeOverColor", false, Some("000000"))
        }
        Some(K::Push) => ("pushWipe", from_side(dir.unwrap_or("l")), false, None),
        Some(K::Cover) => ("slideWipe", from_side(dir.unwrap_or("l")), false, None),
        Some(K::Pull) => ("slideWipe", from_side(dir.unwrap_or("l")), true, None),
        Some(K::Wipe) => match dir.unwrap_or("l") {
            "r" => ("barWipe", "leftToRight", false, None),
            "u" => ("barWipe", "topToBottom", true, None),
            "d" => ("barWipe", "topToBottom", false, None),
            _ => ("barWipe", "leftToRight", true, None),
        },
        Some(K::Split) => (
            "barnDoorWipe",
            if attr("orient") == Some("vert") {
                "vertical"
            } else {
                "horizontal"
            },
            dir == Some("in"),
            None,
        ),
        Some(K::Random) => ("random", "random", false, None),
        Some(K::Other(name)) => match name.as_str() {
            "dissolve" => ("dissolve", "default", false, None),
            "circle" => ("ellipseWipe", "circle", false, None),
            "diamond" => ("irisWipe", "diamond", false, None),
            "blinds" => (
                "blindsWipe",
                if dir == Some("vert") {
                    "vertical"
                } else {
                    "horizontal"
                },
                false,
                None,
            ),
            "checker" => (
                "checkerBoardWipe",
                if dir == Some("vert") {
                    "down"
                } else {
                    "across"
                },
                false,
                None,
            ),
            "randomBar" => (
                "randomBarWipe",
                if dir == Some("vert") {
                    "vertical"
                } else {
                    "horizontal"
                },
                false,
                None,
            ),
            "wedge" => ("fanWipe", "centerTop", false, None),
            "wheel" => {
                let spokes = attr("spokes").unwrap_or("4");
                let w = WHEELS[..5]
                    .iter()
                    .find(|w| w.0 == spokes)
                    .unwrap_or(&WHEELS[3]);
                (w.1, w.2, false, None)
            }
            "plus" => ("fourBoxWipe", "cornersOut", false, None),
            "comb" => (
                "pushWipe",
                if dir == Some("vert") {
                    "combVertical"
                } else {
                    "combHorizontal"
                },
                false,
                None,
            ),
            "zoom" => ("irisWipe", "rectangle", dir == Some("in"), None),
            "newsflash" => ("zoom", "rotateIn", false, None),
            "strips" => (
                "waterfallWipe",
                if matches!(dir, Some("ld" | "lu")) {
                    "horizontalRight"
                } else {
                    "horizontalLeft"
                },
                matches!(dir, Some("ru" | "lu")),
                None,
            ),
            _ => ("fade", "crossfade", false, None),
        },
        Some(K::Fade) => ("fade", "crossfade", false, None),
    }
}
/// The effect element's name (`cut`, `p14:vortex`) of a transition kind.
fn effect_name(k: &bo_model::slide::TransitionKind) -> &str {
    use bo_model::slide::TransitionKind as K;
    match k {
        K::Cut => "cut",
        K::Fade => "fade",
        K::Push => "push",
        K::Wipe => "wipe",
        K::Cover => "cover",
        K::Pull => "pull",
        K::Split => "split",
        K::Random => "random",
        K::Other(n) => n,
    }
}

/// The transition itself when its SMIL form `odf` reads back as another effect, or its exact
/// duration is known.
fn original_transition(
    t: &bo_model::slide::Transition,
    odf: &bo_odf::OdpTransition,
) -> Option<bo_odf::OdpOriginalTransition> {
    let name = effect_name(t.kind.as_ref()?);
    let mut attrs = t.attrs.clone();
    // Read without its attributes: the variant's (`dir` holds the variant of a catalog effect).
    if attrs.is_empty() {
        if let (Some(dir), Some(def)) = (
            t.dir.as_deref(),
            bo_pptx::transitions::recognise(&qualified(name), &[]),
        ) {
            attrs = bo_pptx::transitions::attrs_for(def, Some(dir));
        }
    }
    let back = transition_spec(odf);
    let attr =
        |k: &str, l: &[(String, String)]| l.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let same = back.effect == name
        && attrs
            .iter()
            .all(|(k, v)| attr(k, &back.attrs).as_ref() == Some(v));
    (!same || t.dur_ms.is_some()).then(|| bo_odf::OdpOriginalTransition {
        effect: name.to_owned(),
        attrs,
        dur_ms: t.dur_ms,
    })
}

fn qualified(effect: &str) -> String {
    if effect.contains(':') {
        effect.to_owned()
    } else {
        format!("p:{effect}")
    }
}

/// The kept PresentationML transition of `t`, when it is an effect of the catalog and still
/// stands for the SMIL one beside it (a program that keeps unknown attributes may have changed
/// the transition).
fn kept_transition(t: &bo_odf::OdpTransition) -> Option<bo_pptx::build::TransitionSpec> {
    let o = t.original.as_ref()?;
    let element = qualified(&o.effect);
    bo_pptx::transitions::recognise(&element, &o.attrs)?;
    let plain = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric());
    if !o.attrs.iter().all(|(k, _)| plain(k)) {
        return None;
    }
    let model = bo_model::slide::Transition {
        kind: Some(bo_pptx::anim::kind_named(&o.effect)),
        attrs: o.attrs.clone(),
        ..bo_model::slide::Transition::default()
    };
    let smil = odp_smil(&model);
    if (smil.0, smil.1, smil.2) != (t.smil_type.as_str(), t.subtype.as_str(), t.reverse) {
        return None;
    }
    Some(bo_pptx::build::TransitionSpec {
        effect: o.effect.clone(),
        attrs: o.attrs.clone(),
        speed: speed_of(t),
        advance_after_ms: t.advance_after_ms,
        dur_ms: o.dur_ms,
        ..Default::default()
    })
}

/// §19.7.54 speed of an ODF one.
fn speed_of(t: &bo_odf::OdpTransition) -> Option<String> {
    t.speed
        .as_deref()
        .map(|s| if s == "medium" { "med" } else { s }.to_owned())
}

/// An ODF page transition as a PresentationML one (inverse of [`odp_transition`]).
fn transition_spec(t: &bo_odf::OdpTransition) -> bo_pptx::build::TransitionSpec {
    if let Some(kept) = kept_transition(t) {
        return kept;
    }
    let one = |k: &str, v: &str| vec![(k.to_owned(), v.to_owned())];
    let horz_vert = |s: &str| {
        if s == "vertical" || s == "down" {
            "vert"
        } else {
            "horz"
        }
    };
    let (effect, attrs) = match (t.smil_type.as_str(), t.subtype.as_str()) {
        ("", _) => (String::new(), Vec::new()),
        ("fade", "fadeOverColor" | "fadeToColor" | "fadeFromColor") => {
            ("fade".into(), one("thruBlk", "1"))
        }
        ("pushWipe", s) if s.starts_with("from") => ("push".into(), one("dir", side_of(s))),
        ("slideWipe", s) => (
            if t.reverse { "pull" } else { "cover" }.into(),
            one("dir", side_of(s)),
        ),
        ("barWipe", s) => {
            let dir = match (s == "topToBottom", t.reverse) {
                (false, false) => "r",
                (false, true) => "l",
                (true, false) => "d",
                (true, true) => "u",
            };
            ("wipe".into(), one("dir", dir))
        }
        ("barnDoorWipe", s) => (
            "split".into(),
            vec![
                (
                    "orient".to_owned(),
                    if s == "vertical" { "vert" } else { "horz" }.to_owned(),
                ),
                (
                    "dir".to_owned(),
                    if t.reverse { "in" } else { "out" }.to_owned(),
                ),
            ],
        ),
        ("dissolve", _) => ("dissolve".into(), Vec::new()),
        ("ellipseWipe", _) => ("circle".into(), Vec::new()),
        ("irisWipe", "diamond") => ("diamond".into(), Vec::new()),
        ("blindsWipe", s) => ("blinds".into(), one("dir", horz_vert(s))),
        ("checkerBoardWipe", s) => ("checker".into(), one("dir", horz_vert(s))),
        ("randomBarWipe", s) => ("randomBar".into(), one("dir", horz_vert(s))),
        ("fanWipe", _) => ("wedge".into(), Vec::new()),
        ("clockWipe" | "pinWheelWipe", s) => (
            "wheel".into(),
            one(
                "spokes",
                WHEELS.iter().find(|w| w.2 == s).map_or("1", |w| w.0),
            ),
        ),
        ("fourBoxWipe", _) => ("plus".into(), Vec::new()),
        ("pushWipe", "combVertical") => ("comb".into(), one("dir", "vert")),
        ("pushWipe", "combHorizontal") => ("comb".into(), one("dir", "horz")),
        ("irisWipe", "rectangle") => (
            "zoom".into(),
            one("dir", if t.reverse { "in" } else { "out" }),
        ),
        ("random", _) => ("random".into(), Vec::new()),
        ("zoom", "rotateIn") => ("newsflash".into(), Vec::new()),
        ("waterfallWipe", s) => {
            let dir = match (s == "horizontalRight", t.reverse) {
                (false, false) => "rd",
                (false, true) => "ru",
                (true, false) => "ld",
                (true, true) => "lu",
            };
            ("strips".into(), one("dir", dir))
        }
        // A plain fade, and SMIL types without a PresentationML effect.
        _ => ("fade".into(), Vec::new()),
    };
    bo_pptx::build::TransitionSpec {
        effect,
        attrs,
        speed: speed_of(t),
        advance_after_ms: t.advance_after_ms,
        ..Default::default()
    }
}

/// An ODF shadow (§20.136) as a DrawingML outer shadow (§20.1.8.49 outerShdw): the
/// offset as distance and direction, no blur.
pub(crate) fn shadow_spec(s: &bo_odf::OdpShadow) -> bo_pptx::build::ShadowSpec {
    #[allow(clippy::cast_precision_loss)]
    let (dx, dy) = (s.dx as f64, s.dy as f64);
    #[allow(clippy::cast_possible_truncation)]
    bo_pptx::build::ShadowSpec {
        blur: 0,
        dist: dx.hypot(dy).round() as i64,
        dir: (dy.atan2(dx).to_degrees() * 60_000.0).round() as i32,
        color: s.color.clone(),
        alpha: i32::from(s.opacity.min(100)) * 1000,
    }
}

/// DrawingML preset dashes (§20.1.10.49 ST_PresetLineDashVal) as ODF dashes (§16.38
/// draw:stroke-dash): dash count and length, second dash count and length, gap, in percent
/// of the line width as the presets measure them.
const DASHES: [(&str, u32, u32, u32, u32, u32); 11] = [
    ("dot", 1, 100, 0, 0, 300),
    ("dash", 1, 400, 0, 0, 300),
    ("lgDash", 1, 800, 0, 0, 300),
    ("dashDot", 1, 400, 1, 100, 300),
    ("lgDashDot", 1, 800, 1, 100, 300),
    ("lgDashDotDot", 1, 800, 2, 100, 300),
    ("sysDash", 1, 300, 0, 0, 100),
    ("sysDot", 1, 100, 0, 0, 100),
    ("sysDashDot", 1, 300, 1, 100, 100),
    ("sysDashDotDot", 1, 300, 2, 100, 100),
    // A round-dot preset some producers write.
    ("roundDot", 1, 100, 0, 0, 100),
];

fn odp_dash(preset: &str) -> Option<bo_odf::OdpDash> {
    let (_, d1, l1, d2, l2, gap) = DASHES.iter().find(|d| d.0 == preset)?;
    Some(bo_odf::OdpDash {
        style: "rect".into(),
        dots1: *d1,
        dots1_length: *l1,
        dots2: *d2,
        dots2_length: *l2,
        distance: *gap,
        foreign: false,
    })
}

/// The dashes of another program as the reference application shows them (measured with 46 of
/// them): every gap is as long as the first kind of dash, whatever `draw:distance` says.
fn own_dash(d: &bo_odf::OdpDash) -> Vec<(u32, u32)> {
    let part = |v: u32| v.min(100_000) * 1000;
    let gap = part(d.dots1_length);
    let of = |count: u32, len: u32| (0..count.min(16)).map(move |_| (part(len), gap));
    let mut out: Vec<(u32, u32)> = of(d.dots1, d.dots1_length)
        .chain(of(d.dots2, d.dots2_length))
        .collect();
    out.retain(|(_, gap)| *gap > 0);
    out
}

/// The preset dash closest to an ODF dash: same dash kinds, then nearest lengths.
fn prst_dash(d: &bo_odf::OdpDash) -> String {
    let score = |e: &(&str, u32, u32, u32, u32, u32)| {
        let kinds = u32::from((e.3 > 0) != (d.dots2 > 0)) * 10_000
            + u32::from(e.3.min(2) != d.dots2.min(2)) * 1_000;
        kinds + e.2.abs_diff(d.dots1_length) + e.5.abs_diff(d.distance)
    };
    DASHES[..10]
        .iter()
        .min_by_key(|e| score(e))
        .map_or("dash", |e| e.0)
        .to_owned()
}

/// Arrow sizes in line widths (§20.1.10.34 / §20.1.10.35: `sm`, `med`, `lg`).
const ARROW_SIZES: [(&str, i64); 3] = [("sm", 2), ("med", 3), ("lg", 5)];

/// A line end as an ODF marker (§16.37) sized from the line width.
fn odp_marker(e: &bo_model::slide::LineEnd, line_width: i64) -> bo_odf::OdpMarker {
    let lw = line_width.max(9525);
    let size = |v: Option<&str>| {
        ARROW_SIZES
            .iter()
            .find(|s| Some(s.0) == v)
            .map_or(3, |s| s.1)
            * lw
    };
    bo_odf::OdpMarker {
        kind: e.kind.clone().unwrap_or_else(|| "triangle".into()),
        width: size(e.w.as_deref()),
        length: size(e.len.as_deref()),
    }
}

/// An ODF marker as the nearest DrawingML line end for the line width. The marker of another
/// program is an open arrow of medium size whatever its shape and width (measured with 11).
fn arrow_spec(m: &bo_odf::OdpMarker, line_width: i64) -> bo_pptx::build::ArrowSpec {
    let lw = line_width.max(9525);
    let nearest = |v: i64| {
        ARROW_SIZES
            .iter()
            .min_by_key(|s| (s.1 * lw - v).abs())
            .map_or("med", |s| s.0)
            .to_owned()
    };
    if m.kind == "foreign" {
        return bo_pptx::build::ArrowSpec {
            kind: "arrow".into(),
            w: "med".into(),
            len: "med".into(),
        };
    }
    bo_pptx::build::ArrowSpec {
        kind: match m.kind.as_str() {
            k @ ("triangle" | "stealth" | "diamond" | "oval" | "arrow") => k.to_owned(),
            _ => "triangle".to_owned(),
        },
        w: nearest(m.width),
        len: nearest(m.length),
    }
}

/// A custom outline as ODF enhanced-path sub-paths (§19.145), the same points.
fn odp_paths(paths: &[bo_pptx::build::PathSpec]) -> Vec<bo_odf::OdpPath> {
    use bo_odf::OdpSeg;
    use bo_pptx::build::PathSeg;
    paths
        .iter()
        .map(|p| bo_odf::OdpPath {
            fill: p.fill,
            stroke: p.stroke,
            segs: p
                .segs
                .iter()
                .map(|s| match *s {
                    PathSeg::Move(x, y) => OdpSeg::Move(x, y),
                    PathSeg::Line(x, y) => OdpSeg::Line(x, y),
                    PathSeg::Quad(a, b, x, y) => OdpSeg::Quad(a, b, x, y),
                    PathSeg::Cubic(a, b, c, d, x, y) => OdpSeg::Cubic(a, b, c, d, x, y),
                    PathSeg::Close => OdpSeg::Close,
                })
                .collect(),
        })
        .collect()
}

/// ODF enhanced-path sub-paths as a DrawingML custom geometry (§20.1.9.8 custGeom).
fn path_specs(paths: &[bo_odf::OdpPath]) -> Vec<bo_pptx::build::PathSpec> {
    use bo_odf::OdpSeg;
    use bo_pptx::build::PathSeg;
    paths
        .iter()
        .map(|p| bo_pptx::build::PathSpec {
            fill: p.fill,
            stroke: p.stroke,
            segs: p
                .segs
                .iter()
                .map(|s| match *s {
                    OdpSeg::Move(x, y) => PathSeg::Move(x, y),
                    OdpSeg::Line(x, y) => PathSeg::Line(x, y),
                    OdpSeg::Quad(a, b, x, y) => PathSeg::Quad(a, b, x, y),
                    OdpSeg::Cubic(a, b, c, d, x, y) => PathSeg::Cubic(a, b, c, d, x, y),
                    OdpSeg::Close => PathSeg::Close,
                })
                .collect(),
        })
        .collect()
}

/// One pixel at 96 dpi in EMU: DrawingML pattern tiles are 8 × 8 pixels.
const PATTERN_PX: i64 = 9525;

/// What an `.odp` deck keeps of a DrawingML pattern (§20.1.8.47 pattFill, presets
/// §20.1.10.51): line patterns become a hatch (§16.39 draw:hatch; `single` lines, `double`
/// crossed lines, angle counter-clockwise from horizontal, distance from the preset's
/// narrow / light / wide variant); dot and texture patterns become their colours mixed by
/// how much of the tile the foreground covers.
enum OdpPattern {
    Hatch(bo_odf::OdpHatch),
    Solid([u8; 3]),
}

fn odp_pattern(p: &bo_pptx::FlatPattern) -> OdpPattern {
    let preset = p.preset.as_str();
    let lower = preset.to_ascii_lowercase();
    let px: i64 = if lower.starts_with("nar") || lower.starts_with("sm") {
        2
    } else if lower.starts_with("wd") || lower.starts_with("lg") {
        8
    } else if lower.starts_with("dk") {
        3
    } else if lower.starts_with("lt") || lower.contains("diag") {
        4
    } else {
        8
    };
    let line = |style: &str, rotation: i32| {
        OdpPattern::Hatch(bo_odf::OdpHatch {
            style: style.into(),
            color: hex3(p.fg),
            distance: px * PATTERN_PX,
            rotation,
            background: Some(hex3(p.bg)),
        })
    };
    if lower.ends_with("horz") || matches!(preset, "wave" | "zigZag") {
        line("single", 0)
    } else if lower.ends_with("vert") {
        line("single", 900)
    } else if lower.ends_with("updiag") {
        line("single", 450)
    } else if lower.ends_with("dndiag") || preset == "diagBrick" {
        line("single", 1350)
    } else if matches!(
        preset,
        "cross" | "smGrid" | "lgGrid" | "dotGrid" | "plaid" | "smCheck" | "lgCheck"
    ) {
        line("double", 0)
    } else if matches!(
        preset,
        "diagCross" | "openDmnd" | "solidDmnd" | "dotDmnd" | "trellis" | "weave" | "shingle"
    ) {
        line("double", 450)
    } else {
        // pctN: N % of the tile is foreground; confetti, sphere, divot: about a quarter.
        let share = preset
            .strip_prefix("pct")
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(25)
            .min(100);
        let mix = |f: u8, b: u8| {
            #[allow(clippy::cast_possible_truncation)]
            {
                ((u32::from(f) * share + u32::from(b) * (100 - share) + 50) / 100) as u8
            }
        };
        OdpPattern::Solid([
            mix(p.fg[0], p.bg[0]),
            mix(p.fg[1], p.bg[1]),
            mix(p.fg[2], p.bg[2]),
        ])
    }
}

/// An ODF hatch as the DrawingML preset pattern closest to it, the inverse of
/// [`odp_pattern`]; a hatch without a background colour goes over white.
fn pattern_paint(h: &bo_odf::OdpHatch) -> Paint {
    let px = (h.distance + PATTERN_PX / 2) / PATTERN_PX;
    let r = h.rotation.rem_euclid(1800);
    let diagonal = (225..675).contains(&r) || (1125..1575).contains(&r);
    let preset = match (h.style.as_str(), r) {
        ("double" | "triple", _) if diagonal || h.style == "triple" => "diagCross",
        ("double", _) if px <= 3 => "smGrid",
        ("double", _) => "cross",
        (_, 225..675) => match px {
            0..=3 => "dkUpDiag",
            4..=5 => "ltUpDiag",
            _ => "wdUpDiag",
        },
        (_, 1125..1575) => match px {
            0..=3 => "dkDnDiag",
            4..=5 => "ltDnDiag",
            _ => "wdDnDiag",
        },
        (_, 675..1125) => match px {
            0..=2 => "narVert",
            3 => "dkVert",
            4..=5 => "ltVert",
            _ => "vert",
        },
        _ => match px {
            0..=2 => "narHorz",
            3 => "dkHorz",
            4..=5 => "ltHorz",
            _ => "horz",
        },
    };
    Paint::Pattern {
        preset: preset.into(),
        fg: h.color.clone(),
        bg: h.background.clone().unwrap_or_else(|| "FFFFFF".into()),
    }
}

/// An ODF gradient (§16.40 draw:gradient) as a DrawingML one (§20.1.8.33 gradFill), the
/// inverse of [`odp_gradient`]: linear from start to end, axial start → end → start, the
/// other styles a circular path gradient with the end colour at its centre (§20.86 draw:cx,
/// §20.87 draw:cy as the focus, §20.1.8.31 fillToRect).
pub(crate) fn gradient_spec(g: &bo_odf::OdpGradient) -> bo_pptx::build::GradientSpec {
    let ang = Some((900 - g.angle).rem_euclid(3600) * 6000);
    match g.style.as_str() {
        "linear" => bo_pptx::build::GradientSpec {
            stops: vec![(0, g.start.clone()), (100_000, g.end.clone())],
            angle: ang,
            focus: [0; 4],
        },
        "axial" => bo_pptx::build::GradientSpec {
            stops: vec![
                (0, g.start.clone()),
                (50_000, g.end.clone()),
                (100_000, g.start.clone()),
            ],
            angle: ang,
            focus: [0; 4],
        },
        _ => {
            let (x, y) = (
                i32::from(g.center.0.min(100)) * 1000,
                i32::from(g.center.1.min(100)) * 1000,
            );
            bo_pptx::build::GradientSpec {
                stops: vec![(0, g.end.clone()), (100_000, g.start.clone())],
                angle: None,
                focus: [x, y, 100_000 - x, 100_000 - y],
            }
        }
    }
}

/// A DrawingML gradient (§20.1.8.33 gradFill) as an ODF two-colour gradient (§16.40
/// draw:gradient): a linear one from its first to its last stop, axial when both ends have
/// the same colour (to the middle stop), a path gradient radial from its last stop at the
/// edge to its first at the focus. DrawingML turns the colour change clockwise from
/// left→right; ODF turns the top→bottom gradient counter-clockwise, so the ODF angle is
/// 90° − the DrawingML one.
fn odp_gradient(g: &bo_pptx::FlatGradient) -> bo_odf::OdpGradient {
    let first = g.stops.first().map_or([0; 3], |s| s.1);
    let last = g.stops.last().map_or([255; 3], |s| s.1);
    match g.angle {
        None => {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pct = |v: i32| (v.clamp(0, 100_000) / 1000) as u8;
            bo_odf::OdpGradient {
                style: "radial".into(),
                angle: 0,
                start: hex3(last),
                end: hex3(first),
                center: (pct(g.focus.0), pct(g.focus.1)),
            }
        }
        Some(ang) => {
            let angle = (900 - ang / 6000).rem_euclid(3600);
            if g.stops.len() >= 3 && first == last {
                let mid = g.stops[g.stops.len() / 2].1;
                bo_odf::OdpGradient {
                    style: "axial".into(),
                    angle,
                    start: hex3(first),
                    end: hex3(mid),
                    center: (50, 50),
                }
            } else {
                bo_odf::OdpGradient {
                    style: "linear".into(),
                    angle,
                    start: hex3(first),
                    end: hex3(last),
                    center: (50, 50),
                }
            }
        }
    }
}

fn flat_table(t: &bo_pptx::FlatTable) -> bo_odf::OdpTable {
    bo_odf::OdpTable {
        columns: t.columns.clone(),
        rows: t
            .rows
            .iter()
            .map(|r| bo_odf::OdpRow {
                height: r.height,
                cells: r
                    .cells
                    .iter()
                    .map(|c| bo_odf::OdpCell {
                        col_span: c.col_span,
                        row_span: c.row_span,
                        covered: c.h_merge || c.v_merge,
                        fill: flat_paint(&c.fill),
                        borders: std::array::from_fn(|i| match &c.borders[i] {
                            (bo_pptx::FlatPaint::Solid(col), w) => Some((hex3(*col), *w)),
                            (bo_pptx::FlatPaint::None, _) => None,
                        }),
                        padding: c.margins.map(Some),
                        anchor: c.anchor.clone(),
                        paragraphs: flat_paragraphs(&c.paragraphs),
                    })
                    .collect(),
            })
            .collect(),
        ..bo_odf::OdpTable::default()
    }
}

/// The slide's main-sequence effects on the shapes they target (a group's effect plays on all
/// its parts): entrances, exits, emphasis effects of the catalog and motion paths. Effects
/// started by a click on a shape have no ODF counterpart here and are left out.
fn odp_anims(s: &bo_pptx::FlatSlide) -> Vec<bo_odf::OdpAnim> {
    use bo_model::slide::{AnimClass, AnimEffect, AnimTrigger};
    use bo_odf::OdpAnimClass;
    s.animations
        .iter()
        .filter(|a| a.trigger_shape.is_none())
        .filter_map(|a| {
            let class = match a.class {
                AnimClass::Entrance => OdpAnimClass::Entrance,
                AnimClass::Exit => OdpAnimClass::Exit,
                AnimClass::Emphasis if matches!(a.effect, AnimEffect::Named(_)) => {
                    OdpAnimClass::Emphasis
                }
                AnimClass::Path => OdpAnimClass::MotionPath,
                AnimClass::Other(ref c) if c == "mediacall" => OdpAnimClass::MediaCall,
                _ => return None,
            };
            let call = (class == OdpAnimClass::MediaCall)
                .then(|| match crate::slide_edit::media_playback::media_cmd(a)? {
                    "togglePause" => Some("mediaTogglePause"),
                    "stop" => Some("mediaStop"),
                    c if c.starts_with("playFrom") => Some("mediaStart"),
                    _ => None,
                })
                .flatten();
            if class == OdpAnimClass::MediaCall && call.is_none() {
                return None;
            }
            // PowerPoint's path ends with `E` (end); SVG path data has no such command.
            let path = match class {
                OdpAnimClass::MotionPath => Some(
                    a.source
                        .as_ref()
                        .and_then(bo_pptx::anim::motion_path)?
                        .trim()
                        .trim_end_matches(['E', 'e'])
                        .trim_end()
                        .to_owned(),
                ),
                _ => None,
            };
            // The master page has the shapes behind the slide.
            let shapes: Vec<usize> = s.shapes[s.behind..]
                .iter()
                .enumerate()
                .filter(|(_, f)| f.source_id == Some(a.shape_id))
                .map(|(i, _)| i)
                .collect();
            if shapes.is_empty() {
                return None;
            }
            let effect = match &a.effect {
                _ if call.is_some() => call.unwrap_or_default(),
                AnimEffect::Appear => "appear",
                AnimEffect::FlyIn => "flyIn",
                AnimEffect::Wipe => "wipe",
                AnimEffect::Named(n) => n.as_str(),
                AnimEffect::Other if class == OdpAnimClass::MotionPath => "custom",
                AnimEffect::Fade | AnimEffect::Other => "fade",
            };
            let paragraphs = match a.opts.target {
                Some(bo_model::slide::AnimTarget::Paragraphs { start, end })
                    if shapes.len() == 1
                        && start <= end
                        && (end as usize) < s.shapes[s.behind + shapes[0]].paragraphs.len() =>
                {
                    Some((start, end))
                }
                _ => None,
            };
            Some(bo_odf::OdpAnim {
                shapes,
                paragraphs,
                class,
                effect: effect.to_owned(),
                preset: None,
                path,
                direction: a.direction.clone(),
                trigger: match a.trigger {
                    AnimTrigger::OnClick => "on-click",
                    AnimTrigger::WithPrevious => "with-previous",
                    AnimTrigger::AfterPrevious => "after-previous",
                }
                .to_owned(),
                delay_ms: a.delay_ms,
                dur_ms: a.dur_ms,
            })
        })
        .collect()
}

/// `.odp` effects → main-sequence effects, one per target shape (the others start with the
/// first); an effect on every shape of a group plays on the group. Entrance and exit names
/// outside the catalog play as a fade; emphasis effects outside it are left out; motion paths
/// become custom paths.
fn anim_specs(
    anims: &[bo_odf::OdpAnim],
    shapes: &[bo_odf::OdpShape],
) -> Vec<bo_pptx::build::AnimSpec> {
    use bo_model::slide::{AnimClass, AnimEffect, AnimOptions, AnimTrigger, Animation};
    use bo_odf::OdpAnimClass;
    use bo_pptx::anim_catalog::{by_id, dir_of, recognise, Class};
    let mut out = Vec::new();
    for a in anims {
        // §19.5.29 cTn@presetID and @presetSubtype name an effect in PowerPoint's own .odp files.
        let numbered = a.preset.and_then(|(id, sub)| {
            let class = match a.class {
                OdpAnimClass::Entrance | OdpAnimClass::Exit => "entr",
                OdpAnimClass::Emphasis => "emph",
                OdpAnimClass::MotionPath | OdpAnimClass::MediaCall => return None,
            };
            let d = recognise(class, id)?;
            Some((d.id, dir_of(d, sub)))
        });
        let name = numbered.map_or(a.effect.as_str(), |n| n.0);
        let effect = match (a.class, name) {
            (OdpAnimClass::MotionPath, n) if by_id(n).is_some_and(|d| d.class == Class::Path) => {
                AnimEffect::Named(n.to_owned())
            }
            (OdpAnimClass::MotionPath | OdpAnimClass::MediaCall, _) => AnimEffect::Other,
            (OdpAnimClass::Emphasis, n) if by_id(n).is_some_and(|d| d.class == Class::Emphasis) => {
                AnimEffect::Named(n.to_owned())
            }
            (OdpAnimClass::Emphasis, _) => continue,
            (_, "appear") => AnimEffect::Appear,
            (_, "fade") => AnimEffect::Fade,
            (_, "flyIn") => AnimEffect::FlyIn,
            (_, "wipe") => AnimEffect::Wipe,
            (_, n) if by_id(n).is_some_and(|d| d.class == Class::EntranceExit) => {
                AnimEffect::Named(n.to_owned())
            }
            _ => AnimEffect::Fade,
        };
        let motion_path = match (a.class, &a.path) {
            (OdpAnimClass::MotionPath, Some(p)) => Some(format!("{} E", p.trim())),
            (OdpAnimClass::MotionPath, None) => continue,
            _ => None,
        };
        let direction = match effect {
            AnimEffect::Appear | AnimEffect::Fade | AnimEffect::Other => None,
            _ => match numbered {
                Some((_, d)) => d.map(str::to_owned),
                None => a.direction.clone(),
            },
        };
        let first = match a.trigger.as_str() {
            "on-click" => AnimTrigger::OnClick,
            "after-previous" => AnimTrigger::AfterPrevious,
            _ => AnimTrigger::WithPrevious,
        };
        let outer = |i: usize| shapes.get(i).and_then(|s| s.group.first());
        let group = a.shapes.first().and_then(|&i| outer(i)).is_some_and(|g| {
            (0..shapes.len()).all(|i| (outer(i) == Some(g)) == a.shapes.contains(&i))
        });
        let targets = if group { &a.shapes[..1] } else { &a.shapes[..] };
        for (k, &shape) in targets.iter().enumerate() {
            let media_call = if a.class == OdpAnimClass::MediaCall {
                let Some(m) = shapes.get(shape).and_then(|s| s.media.as_ref()) else {
                    continue;
                };
                Some(bo_pptx::build::MediaCall {
                    command: match a.effect.as_str() {
                        "mediaTogglePause" => "togglePause",
                        "mediaStop" => "stop",
                        _ => "playFrom(0.0)",
                    }
                    .to_owned(),
                    video: m.video,
                })
            } else {
                None
            };
            let target = a
                .paragraphs
                .map(|(start, end)| bo_model::slide::AnimTarget::Paragraphs { start, end });
            out.push(bo_pptx::build::AnimSpec {
                shape,
                group,
                animation: Animation {
                    shape_id: 0,
                    class: match a.class {
                        OdpAnimClass::Entrance => AnimClass::Entrance,
                        OdpAnimClass::Exit => AnimClass::Exit,
                        OdpAnimClass::Emphasis => AnimClass::Emphasis,
                        OdpAnimClass::MotionPath => AnimClass::Path,
                        OdpAnimClass::MediaCall => AnimClass::Other("mediacall".to_owned()),
                    },
                    effect: effect.clone(),
                    direction: direction.clone(),
                    trigger: if k == 0 {
                        first
                    } else {
                        AnimTrigger::WithPrevious
                    },
                    delay_ms: a.delay_ms.min(600_000),
                    dur_ms: a.dur_ms.clamp(1, 600_000),
                    preset_id: None,
                    preset_subtype: None,
                    repeat: None,
                    trigger_shape: None,
                    trigger_bookmark: None,
                    iterate: None,
                    opts: AnimOptions {
                        // §19.5.29 cTn@grpId of the paragraph build.
                        group_id: target.as_ref().map(|_| 0),
                        target,
                        ..AnimOptions::default()
                    },
                    source: None,
                },
                motion_path: motion_path.clone(),
                media_call,
            });
        }
    }
    out
}

/// The preset (ECMA-376 Part 1, §20.1.10.56 ST_ShapeType) a file names; a box for a name that
/// is none.
fn known_preset(name: &str) -> String {
    let known = matches!(name, "rect" | "line" | "table" | "chart")
        || bo_drawingml::presets::preset(name).is_some();
    if known { name } else { "rect" }.to_owned()
}

/// The bytes, extension and repetition of a picture that fills something.
fn odp_picture(p: &(Vec<u8>, String, bool)) -> bo_odf::OdpFillPicture {
    ((p.0.clone(), p.1.clone()), p.2)
}

/// A flat shape as `.odp` has it.
fn odp_shape(f: &bo_pptx::FlatShape) -> bo_odf::OdpShape {
    // An equation that was drawn is a formula in a frame, any other stands in the text.
    let math = f
        .picture
        .as_ref()
        .and_then(|_| f.paragraphs.iter().flat_map(|p| &p.runs).next())
        .and_then(|r| bo_math::mathml::to_mathml(r.omml.as_deref()?));
    bo_odf::OdpShape {
        group: f.group.clone(),
        group_looks: (f.group_looks.iter())
            .map(|g| bo_odf::OdpGroup {
                number: g.number,
                name: g.name.clone(),
                alt: g.alt.clone(),
            })
            .collect(),
        link: f.link.as_deref().and_then(odp_href),
        action: f.link.as_deref().and_then(|l| {
            let jump = l.strip_prefix(SHOW_JUMP)?;
            SHOW_ACTIONS
                .iter()
                .find(|(_, j)| *j == jump)
                .map(|(odf, _)| (*odf).to_owned())
        }),
        geometry: f.geometry.clone(),
        class: f.placeholder.as_deref().and_then(|p| match p {
            "title" | "ctrTitle" => Some("title".to_owned()),
            "subTitle" => Some("subtitle".to_owned()),
            // §19.392 presentation:class of a frame that waits for its content.
            "obj" | "media" | "dgm" if f.vacant => Some("object".to_owned()),
            "body" | "obj" => Some("outline".to_owned()),
            "pic" | "clipArt" if f.vacant => Some("graphic".to_owned()),
            "chart" if f.vacant => Some("chart".to_owned()),
            "tbl" if f.vacant => Some("table".to_owned()),
            _ => None,
        }),
        x: f.x,
        y: f.y,
        cx: f.cx,
        cy: f.cy,
        rotation: f.rotation,
        flip_h: f.flip_h,
        flip_v: f.flip_v,
        fill: match f.pattern.as_ref().map(odp_pattern) {
            Some(OdpPattern::Solid(c)) => bo_odf::Paint::Solid(hex3(c)),
            _ => flat_paint(&f.fill),
        },
        stroke: flat_paint(&f.line),
        stroke_width: matches!(f.line, bo_pptx::FlatPaint::Solid(_)).then_some(f.line_width),
        image: f.picture.clone().map(|(data, ext)| {
            let ext = if ext == "jpg" { "jpeg".to_owned() } else { ext };
            (data, ext)
        }),
        paragraphs: if math.is_some() {
            Vec::new()
        } else {
            flat_paragraphs(&f.paragraphs)
        },
        math,
        name: f.name.clone(),
        alt: f.alt.clone(),
        columns: f.columns,
        fill_opacity: f.fill_alpha,
        fill_picture: f.fill_picture.as_ref().map(odp_picture),
        anchor: f.anchor.clone(),
        autofit: f.autofit.as_ref().map(|a| match *a {
            Autofit::None => bo_odf::OdpAutofit::None,
            Autofit::Shape => bo_odf::OdpAutofit::Grow,
            Autofit::Normal {
                font_scale,
                ln_spc_reduction,
            } => bo_odf::OdpAutofit::Shrink {
                font_scale,
                line_reduction: ln_spc_reduction,
            },
        }),
        table: f.table.as_ref().map(flat_table),
        gradient: f.gradient.as_ref().map(odp_gradient),
        path: f.path.as_deref().map(odp_paths),
        text_area: f.text_rect,
        adjust: f.adjust.clone(),
        vacant: f.vacant,
        media: f.media.as_ref().map(|m| bo_odf::OdpMedia {
            data: m.data.clone(),
            ext: m.ext.clone(),
            video: m.video,
        }),
        dash: f.dash.as_deref().and_then(odp_dash),
        marker_start: f.head.as_ref().map(|e| odp_marker(e, f.line_width)),
        // ODF 1.3 has no shadow blur (§20.136–§20.139): offset, colour and
        // opacity are kept.
        shadow: f.shadow.as_ref().map(|sh| bo_odf::OdpShadow {
            dx: sh.dx,
            dy: sh.dy,
            color: hex3(sh.color),
            #[allow(clippy::cast_possible_truncation)]
            opacity: ((u32::from(sh.alpha) * 100 + 127) / 255) as u8,
        }),
        marker_end: f.tail.as_ref().map(|e| odp_marker(e, f.line_width)),
        hatch: match f.pattern.as_ref().map(odp_pattern) {
            Some(OdpPattern::Hatch(h)) => Some(h),
            _ => None,
        },
        insets: f.insets,
        no_wrap: f.no_wrap,
        crop: f.crop,
        chart: f.chart.as_ref().and_then(|c| {
            #[allow(clippy::cast_precision_loss)]
            let size = (f.cx as f64 / 12_700.0, f.cy as f64 / 12_700.0);
            crate::odf_chart::to_odf(&c.0, size, &c.1)
        }),
    }
}

/// The master page of a slide: the shapes behind it, its background unless it has its own, and
/// the placeholders of its layout. The format has no layouts: every layout in use is a master
/// page, and slides of one that show different things (a date of their own colours, no shapes
/// of the master) have one each.
fn odp_master(deck: &bo_pptx::FlatDeck, s: &bo_pptx::FlatSlide) -> bo_odf::OdpMaster {
    let places = deck.layouts.get(s.layout).map_or(&[][..], Vec::as_slice);
    let mut background = bo_odf::OdpBackground::default();
    if !s.own_background {
        background.color = s.background.map(hex3);
        background.gradient = s.background_gradient.as_ref().map(odp_gradient);
        background.picture = s.background_picture.as_ref().map(odp_picture);
    }
    bo_odf::OdpMaster {
        shapes: (s.shapes[..s.behind].iter().chain(places))
            .map(odp_shape)
            .collect(),
        background,
        ..bo_odf::OdpMaster::default()
    }
}

/// A deck flattened to what its slides show → an `.odp` deck (the inverse direction of
/// [`odp_deck`]): placeholders keep their `presentation:class` (§19.392), everything else is
/// a plain shape with explicit paint so no ODF default style shows through; what the master and
/// the layout put behind a slide goes to its master page.
pub(crate) fn odp_from_flat(deck: &bo_pptx::FlatDeck) -> bo_odf::OdpDeck {
    let mut masters: Vec<bo_odf::OdpMaster> = Vec::new();
    let slides = (1..)
        .zip(&deck.slides)
        .map(|(n, s)| {
            let master = odp_master(deck, s);
            let at = masters.iter().position(|m| *m == master);
            let at = at.unwrap_or_else(|| {
                masters.push(master);
                masters.len() - 1
            });
            bo_odf::OdpSlide {
                name: page_name(n),
                background: s.background.filter(|_| s.own_background).map(hex3),
                background_gradient: s
                    .background_gradient
                    .as_ref()
                    .filter(|_| s.own_background)
                    .map(odp_gradient),
                background_picture: s
                    .background_picture
                    .as_ref()
                    .filter(|_| s.own_background)
                    .map(odp_picture),
                transition: s.transition.as_ref().and_then(odp_transition),
                animations: odp_anims(s),
                hidden: s.hidden,
                notes: s.notes.clone(),
                shapes: s.shapes[s.behind..].iter().map(odp_shape).collect(),
                master: Some(at),
                ..bo_odf::OdpSlide::default()
            }
        })
        .collect();
    bo_odf::OdpDeck {
        width: deck.width,
        height: deck.height,
        slides,
        masters,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_follow_placeholders() {
        let ph = |p| ShapeSpec {
            placeholder: Some(p),
            ..ShapeSpec::default()
        };
        assert_eq!(
            layout_for(&[ph(Placeholder::CenterTitle)]),
            LayoutKind::Title
        );
        assert_eq!(
            layout_for(&[ph(Placeholder::Body)]),
            LayoutKind::TitleContent
        );
        assert_eq!(layout_for(&[]), LayoutKind::Blank);
    }

    #[test]
    fn line_patterns_survive_an_odp_hatch() {
        for preset in [
            "dkUpDiag",
            "ltUpDiag",
            "wdUpDiag",
            "dkDnDiag",
            "ltDnDiag",
            "wdDnDiag",
            "narHorz",
            "dkHorz",
            "ltHorz",
            "horz",
            "narVert",
            "dkVert",
            "ltVert",
            "vert",
            "smGrid",
            "cross",
            "diagCross",
        ] {
            let p = bo_pptx::FlatPattern {
                preset: preset.into(),
                fg: [0x2E, 0x75, 0xB6],
                bg: [255, 255, 255],
            };
            let OdpPattern::Hatch(h) = odp_pattern(&p) else {
                panic!("{preset}: not a hatch");
            };
            assert_eq!(
                pattern_paint(&h),
                Paint::Pattern {
                    preset: preset.into(),
                    fg: "2E75B6".into(),
                    bg: "FFFFFF".into()
                },
                "{preset}"
            );
        }
        // A dot pattern: its colours mixed.
        let p = bo_pptx::FlatPattern {
            preset: "pct50".into(),
            fg: [0, 0, 0],
            bg: [255, 255, 255],
        };
        assert!(matches!(
            odp_pattern(&p),
            OdpPattern::Solid([128, 128, 128])
        ));
    }

    #[test]
    fn dashes_and_arrows_survive_odp_styles() {
        for (preset, ..) in &DASHES[..10] {
            let d = odp_dash(preset).unwrap();
            assert_eq!(prst_dash(&d), *preset);
        }
        assert!(odp_dash("solid").is_none());
        for kind in ["triangle", "stealth", "diamond", "oval", "arrow"] {
            for (w, len) in [("sm", "lg"), ("med", "med"), ("lg", "sm")] {
                let e = bo_model::slide::LineEnd {
                    kind: Some(kind.into()),
                    w: Some(w.into()),
                    len: Some(len.into()),
                };
                let m = odp_marker(&e, 19_050);
                assert_eq!(
                    arrow_spec(&m, 19_050),
                    bo_pptx::build::ArrowSpec {
                        kind: kind.into(),
                        w: w.into(),
                        len: len.into()
                    }
                );
            }
        }
    }

    #[test]
    fn odf_shadows_become_outer_shadows() {
        let s = shadow_spec(&bo_odf::OdpShadow {
            dx: 30_000,
            dy: 40_000,
            color: "404040".into(),
            opacity: 60,
        });
        assert_eq!((s.dist, s.alpha, s.blur), (50_000, 60_000, 0));
        // atan2(4, 3) ≈ 53.13°.
        assert!((s.dir - 3_187_806).abs() < 100, "{}", s.dir);
    }

    #[test]
    fn classic_transitions_survive_odp_page_styles() {
        use bo_model::slide::{Transition, TransitionKind as K};
        let cases: Vec<(K, Vec<(&str, &str)>)> = vec![
            (K::Fade, vec![]),
            (K::Fade, vec![("thruBlk", "1")]),
            (K::Push, vec![("dir", "u")]),
            (K::Wipe, vec![("dir", "r")]),
            (K::Cover, vec![("dir", "rd")]),
            (K::Pull, vec![("dir", "l")]),
            (K::Split, vec![("orient", "vert"), ("dir", "in")]),
            (K::Random, vec![]),
            (K::Other("dissolve".into()), vec![]),
            (K::Other("circle".into()), vec![]),
            (K::Other("diamond".into()), vec![]),
            (K::Other("plus".into()), vec![]),
            (K::Other("wedge".into()), vec![]),
            (K::Other("wheel".into()), vec![("spokes", "8")]),
            (K::Other("blinds".into()), vec![("dir", "vert")]),
            (K::Other("checker".into()), vec![("dir", "vert")]),
            (K::Other("comb".into()), vec![("dir", "vert")]),
            (K::Other("randomBar".into()), vec![("dir", "vert")]),
            (K::Other("zoom".into()), vec![("dir", "in")]),
            (K::Other("strips".into()), vec![("dir", "lu")]),
            (K::Other("newsflash".into()), vec![]),
        ];
        for (kind, attrs) in cases {
            let t = Transition {
                kind: Some(kind.clone()),
                dir: None,
                speed: Some("slow".into()),
                dur_ms: None,
                advance_on_click: None,
                advance_after_ms: Some(4000),
                attrs: attrs
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect(),
                sound: None,
                source: None,
            };
            let back = transition_spec(&odp_transition(&t).unwrap());
            let name = match &kind {
                K::Fade => "fade",
                K::Push => "push",
                K::Wipe => "wipe",
                K::Cover => "cover",
                K::Pull => "pull",
                K::Split => "split",
                K::Random => "random",
                K::Other(n) => n.as_str(),
                K::Cut => "cut",
            };
            assert_eq!(back.effect, name, "{kind:?}");
            let mut want: Vec<(String, String)> = t.attrs.clone();
            let mut got = back.attrs.clone();
            want.sort();
            got.sort();
            assert_eq!(got, want, "{kind:?}");
            assert_eq!(back.speed.as_deref(), Some("slow"));
            assert_eq!(back.advance_after_ms, Some(4000));
        }
    }
}
