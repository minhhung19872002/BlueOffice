//! What a deck keeps when it is saved as an `.odp` and opened again: equations, comments,
//! descriptions, picture and transparent fills, lines through text, highlights, capitals and
//! columns.
#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::comments::comments_out;
use bo_engine::Engine;
use bo_pptx::build::{
    build_pptx, DeckSpec, LayoutKind, Paint, ParaSpec, Picture, Placeholder, RunSpec, ShapeSpec,
    SlideSpec,
};
use bo_pptx::comments::{CommentAuthor, ModernComment, ModernReply};

const MATH: &str = r#"<m:oMathPara xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><m:oMath><m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f></m:oMath></m:oMathPara>"#;

fn png() -> Vec<u8> {
    let list = bo_render::PageList {
        width: 8.0,
        height: 8.0,
        commands: Vec::new(),
    };
    bo_raster::render_page_png(&list, &bo_text::FontManager::new(), 1.0).unwrap()
}

fn shape(name: &str, y: i64, runs: Vec<RunSpec>) -> ShapeSpec {
    ShapeSpec {
        name: name.into(),
        geometry: "rect".into(),
        x: 1_000_000,
        y,
        cx: 4_000_000,
        cy: 900_000,
        text: vec![ParaSpec {
            runs,
            ..ParaSpec::default()
        }],
        ..ShapeSpec::default()
    }
}

fn equation() -> RunSpec {
    RunSpec {
        text: "a/b".into(),
        omml: Some(MATH.into()),
        ..RunSpec::default()
    }
}

fn deck() -> Vec<u8> {
    let styled = RunSpec {
        text: "Styled".into(),
        strike: Some("dblStrike".into()),
        highlight: Some("FFFF00".into()),
        caps: Some("small".into()),
        spacing: 300,
        ..RunSpec::default()
    };
    let reply = |id: &str, text: &str| ModernReply {
        id: id.into(),
        author_id: "{A}".into(),
        created: "2026-12-27T08:00:00.000".into(),
        text: text.into(),
        ..ModernReply::default()
    };
    build_pptx(&DeckSpec {
        width: 12_192_000,
        height: 6_858_000,
        authors: vec![CommentAuthor {
            id: "{A}".into(),
            name: "Reviewer".into(),
            initials: "R".into(),
            user_id: "Reviewer".into(),
            provider_id: "None".into(),
        }],
        slides: vec![SlideSpec {
            layout: LayoutKind::Blank,
            comments: vec![ModernComment {
                first: reply("{1}", "First\nsecond line"),
                replies: vec![reply("{2}", "Answer")],
                resolved: true,
                pos: Some((127_000, 254_000)),
                ..ModernComment::default()
            }],
            shapes: vec![
                ShapeSpec {
                    alt: ["Title".into(), "A <description>".into()],
                    columns: Some((2, 457_200)),
                    fill: Some(Paint::Clear("C00000".into(), 40_000)),
                    ..shape("Styled box", 100_000, vec![styled])
                },
                ShapeSpec {
                    fill: Some(Paint::Picture {
                        picture: Picture {
                            data: png(),
                            ext: "png".into(),
                        },
                        tile: true,
                    }),
                    fill_alpha: Some(60_000),
                    ..shape("Tiles", 1_200_000, vec![RunSpec::text("x")])
                },
                shape("Equation", 2_400_000, vec![equation()]),
                shape(
                    "Inline",
                    3_600_000,
                    vec![RunSpec::text("so "), equation(), RunSpec::text(" holds")],
                ),
            ],
            ..SlideSpec::default()
        }],
        ..DeckSpec::default()
    })
    .unwrap()
}

/// The slide as flat shapes, with what other tests compare left out.
fn facts(e: &Engine) -> Vec<String> {
    let flat = bo_pptx::flatten(e.presentation().unwrap());
    flat.slides[0]
        .shapes
        .iter()
        .map(|s| {
            let runs: Vec<_> = s
                .paragraphs
                .iter()
                .flat_map(|p| &p.runs)
                .map(|r| {
                    let math = r.omml.as_deref().and_then(bo_math::from_omml);
                    (
                        r.text.clone(),
                        r.strike.clone(),
                        r.highlight,
                        r.caps.clone(),
                        r.spacing,
                        math.map(|m| bo_math::to_omml(&m)),
                    )
                })
                .collect();
            format!(
                "{} {:?} {:?} {:?} {:?} {:?} {runs:?}",
                s.name,
                s.alt,
                s.columns,
                s.fill,
                s.fill_alpha,
                s.fill_picture.as_ref().map(|p| (p.0.len(), p.2)),
            )
        })
        .collect()
}

#[test]
fn an_odp_keeps_what_the_deck_says() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&deck(), "a.pptx").unwrap();
    let want = facts(&e);
    assert_eq!(want.len(), 4);
    assert!(want[3].contains("oMath"), "{want:?}");
    let threads = |e: &Engine| -> Vec<_> {
        comments_out(e.presentation().unwrap(), 0)
            .into_iter()
            .map(|t| {
                let all: Vec<_> = t
                    .comments
                    .into_iter()
                    .map(|c| (c.author, c.date, c.text))
                    .collect();
                (t.done, t.pos, all)
            })
            .collect()
    };
    let notes = threads(&e);
    assert_eq!(notes[0].2.len(), 2);
    // With the pictures of what other programs do not show, and without.
    for odp in [e.export_odp().unwrap(), e.export_as("odp").unwrap()] {
        let mut back = Engine::with_bundled_fonts();
        back.open(&odp, "a.odp").unwrap();
        assert_eq!(facts(&back), want);
        assert_eq!(threads(&back), notes);
        // And as a .pptx again.
        let mut again = Engine::with_bundled_fonts();
        again.open(&back.save_pptx().unwrap(), "b.pptx").unwrap();
        assert_eq!(facts(&again), want);
        assert_eq!(threads(&again), notes);
    }
}

#[test]
fn an_equation_alone_is_a_formula_of_the_odp() {
    let mut e = Engine::with_bundled_fonts();
    e.open(&deck(), "a.pptx").unwrap();
    let odp = e.export_odp().unwrap();
    let d = bo_odf::read_odp_deck(&odp).unwrap();
    let s = &d.slides[0].shapes[2];
    assert!(s.math.as_deref().is_some_and(|m| m.contains("<mfrac>")));
    // With a picture for programs that do not show formulas, beside the one of the fill.
    let names = String::from_utf8_lossy(&odp);
    assert!(names.contains("Pictures/image2.png") || names.matches("Pictures/").count() >= 4);
}

#[test]
fn presets_keep_their_adjust_values_and_empty_placeholders_stay() {
    let of = |geometry: &str, adjust: &[(&str, i64)]| ShapeSpec {
        geometry: geometry.into(),
        adjust: adjust.iter().map(|(n, v)| ((*n).into(), *v)).collect(),
        fill: Some(Paint::Solid("4472C4".into())),
        text: Vec::new(),
        ..shape(geometry, 3_000_000, Vec::new())
    };
    let place = |placeholder, y| ShapeSpec {
        placeholder: Some(placeholder),
        text: Vec::new(),
        ..shape("Place", y, Vec::new())
    };
    let shapes = vec![
        place(Placeholder::Title, 200_000),
        place(Placeholder::Body, 1_200_000),
        of("rect", &[]),
        of("roundRect", &[("adj", 40_000)]),
        of("ellipse", &[]),
        of("heart", &[]),
        of("bentArrow", &[("adj1", 10_000), ("adj2", 30_000)]),
    ];
    let bytes = build_pptx(&DeckSpec {
        width: 12_192_000,
        height: 6_858_000,
        slides: vec![SlideSpec {
            layout: LayoutKind::TitleContent,
            shapes,
            ..SlideSpec::default()
        }],
        ..DeckSpec::default()
    })
    .unwrap();
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "a.pptx").unwrap();
    let odp = e.export_as("odp").unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "a.odp").unwrap();
    let list = |e: &Engine| -> Vec<_> {
        let flat = bo_pptx::flatten(e.presentation().unwrap());
        let all = flat.slides[0].shapes.iter();
        all.map(|s| {
            (
                s.geometry.clone(),
                s.adjust.clone(),
                s.vacant,
                // Lengths are rounded to hundredths of a point.
                s.path
                    .as_ref()
                    .map(|p| p.iter().map(|p| p.segs.len()).collect::<Vec<_>>()),
            )
        })
        .collect()
    };
    let want = list(&e);
    assert_eq!(want.iter().filter(|s| s.2).count(), 2);
    assert_eq!(want.len(), 7);
    assert_eq!(list(&back), want);
}

/// Whether a file of the package has the word or is the picture.
fn holds(odp: &[u8], word: &str, picture: &[u8]) -> (bool, bool) {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(odp)).unwrap();
    let mut found = (false, false);
    for i in 0..zip.len() {
        let mut data = Vec::new();
        std::io::Read::read_to_end(&mut zip.by_index(i).unwrap(), &mut data).unwrap();
        found.0 |= data.windows(word.len()).any(|w| w == word.as_bytes());
        found.1 |= data == picture;
    }
    found
}

#[test]
fn nothing_of_a_deleted_slide_is_in_the_file() {
    let word = "Zyxwvut";
    let list = bo_render::PageList {
        width: 13.0,
        height: 7.0,
        commands: Vec::new(),
    };
    let picture = bo_raster::render_page_png(&list, &bo_text::FontManager::new(), 1.0).unwrap();
    let secret = SlideSpec {
        shapes: vec![
            shape(word, 1_000_000, vec![RunSpec::text(word)]),
            ShapeSpec {
                picture: Some(Picture {
                    data: picture.clone(),
                    ext: "png".into(),
                }),
                ..shape("Picture", 3_000_000, Vec::new())
            },
        ],
        notes: vec![word.into()],
        ..SlideSpec::default()
    };
    let deck = DeckSpec {
        width: 12_192_000,
        height: 6_858_000,
        slides: vec![SlideSpec::default(), secret],
        ..DeckSpec::default()
    };
    let mut e = Engine::with_bundled_fonts();
    e.open(&build_pptx(&deck).unwrap(), "a.pptx").unwrap();
    assert_eq!(
        holds(&e.export_odp().unwrap(), word, &picture),
        (true, true)
    );
    e.slide_command_json(r#"{"cmd":"deleteSlide","index":1}"#)
        .unwrap();
    assert_eq!(
        holds(&e.export_odp().unwrap(), word, &picture),
        (false, false)
    );
}
