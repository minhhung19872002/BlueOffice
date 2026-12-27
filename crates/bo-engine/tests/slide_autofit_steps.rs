//! "Shrink text on overflow" (§21.1.2.1.3 normAutofit) takes the reference presentation app's
//! steps: line spacing −10 % then −20 % (lnSpcReduction 10 000 / 20 000), then the font in
//! 7.5 % steps (fontScale 92 500, 85 000, 77 500, …). Measured on the reference (COM, saved
//! XML) with a Title and Content body (66, 143.75 pt, 828 × 342.625 pt; 28 pt, 90 % lines,
//! 10 pt before) holding N one-line paragraphs "Line k":
//!
//! | N | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 16 | 17 | 18 |
//! |---|---|---|---|---|---|---|---|---|---|---|
//! | fontScale | – | – | 92.5 | 85 | 77.5 | 62.5 | 55 | 47.5 | 40 | 32.5 |
//! | lnSpcReduction | – | 10 | 20 | 20 | 20 | 20 | 20 | 20 | 20 | 20 |
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::slide_edit::SlideCommand;
use bo_engine::Engine;
use bo_model::slide::{Autofit, ListStyle, ParaProps, RunProps, ShapeNode, Spacing};
use std::path::PathBuf;

fn run(e: &mut Engine, json: &str) -> bo_engine::slide_edit::SlideEditResult {
    let cmd: SlideCommand = serde_json::from_str(json).unwrap();
    let r = e.slide_command(cmd).unwrap();
    assert!(r.error.is_none(), "{json}: {:?}", r.error);
    r
}

/// (fontScale, lnSpcReduction) in 1/1000 % our engine writes for `n` lines.
fn fit_for(n: usize) -> (Option<i32>, Option<i32>) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-shapes-presets.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "fit.pptx").unwrap();
    let r = run(
        &mut e,
        r#"{"cmd":"insertTextBox","text":"","rect":{"x":66,"y":143.75,"w":828,"h":342.625}}"#,
    );
    let id = r.selection[0].id;
    let slide = r.slide;
    let with_shape = |e: &mut Engine, f: &mut dyn FnMut(&mut bo_model::slide::Shape)| {
        let p = e.presentation_mut().unwrap();
        for node in &mut p.slides[slide].data.shapes {
            if let ShapeNode::Shape(s) = node {
                if s.nv.id == id {
                    f(s);
                }
            }
        }
    };
    with_shape(&mut e, &mut |s| {
        let tb = s.text.get_or_insert_with(Default::default);
        tb.body_pr.autofit = Some(Autofit::Normal {
            font_scale: None,
            ln_spc_reduction: None,
        });
        let mut ls = ListStyle::default();
        ls.levels[0] = Some(ParaProps {
            ln_spc: Some(Spacing::Percent(90_000)),
            spc_bef: Some(Spacing::Points(1000)),
            def_rpr: Some(RunProps {
                sz: Some(2800),
                ..RunProps::default()
            }),
            ..ParaProps::default()
        });
        tb.list_style = Some(ls);
    });
    let text: Vec<String> = (1..=n).map(|k| format!("Line {k}")).collect();
    run(
        &mut e,
        &format!(
            r#"{{"cmd":"setText","id":{id},"text":{}}}"#,
            serde_json::json!(text.join("\n"))
        ),
    );
    // The body's paragraph and character formatting on every paragraph (the shape is
    // selected), each change fitting the text again.
    run(&mut e, r#"{"cmd":"select","ids":[]}"#);
    run(&mut e, &format!(r#"{{"cmd":"select","ids":[{id}]}}"#));
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"paragraph","values":{"beforeText":0,"firstLine":0,"spaceBefore":10,"spaceAfter":0,"lineExact":null}}}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"lineSpacing","value":0.9}}"#,
    );
    run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"size","points":28}}"#,
    );
    let mut out = (None, None);
    with_shape(&mut e, &mut |s| {
        if let Some(Autofit::Normal {
            font_scale,
            ln_spc_reduction,
        }) = s.text.as_ref().and_then(|t| t.body_pr.autofit.clone())
        {
            out = (font_scale, ln_spc_reduction);
        }
    });
    out
}

#[test]
fn shrink_on_overflow_takes_the_reference_steps() {
    let all: Vec<(usize, Option<i32>, Option<i32>)> = (4..=18)
        .map(|n| {
            let (s, r) = fit_for(n);
            (n, s, r)
        })
        .collect();
    let fit_for = |n: usize| {
        all.iter()
            .find(|a| a.0 == n)
            .map_or_else(|| panic!("{all:?}"), |a| (a.1, a.2))
    };
    // Every value we write is one of the reference's steps.
    for n in 4..=18 {
        let (scale, red) = fit_for(n);
        if let Some(s) = scale {
            assert_eq!((100_000 - s) % 7_500, 0, "{n} lines: fontScale {s}");
            assert_eq!(red, Some(20_000), "{n} lines: the spacing goes first");
        }
        if let Some(r) = red {
            assert!(r == 10_000 || r == 20_000, "{n} lines: lnSpcReduction {r}");
        }
    }
    // Few lines fit as they are; the first overflow only tightens the lines.
    assert_eq!(fit_for(5), (None, None));
    assert_eq!(fit_for(9).0, None);
    // As the reference: 10 → 92.5 %, 12 → 77.5 %, 18 → 32.5 % (± one step).
    for (n, want) in [(10, 92_500), (12, 77_500), (16, 47_500), (18, 32_500)] {
        let got = fit_for(n).0.unwrap_or(100_000);
        assert!(
            (got - want).abs() <= 7_500,
            "{n} lines: {got} vs {want}; all {all:?}"
        );
    }
}

const BARE: Autofit = Autofit::Normal {
    font_scale: None,
    ln_spc_reduction: None,
};

/// The text box `id` of the open deck on `slide`.
fn text_box(e: &Engine, slide: usize, id: u32) -> bo_model::slide::Shape {
    let shapes = &e.presentation().unwrap().slides[slide].data.shapes;
    shapes
        .iter()
        .find_map(|n| match n {
            ShapeNode::Shape(s) if s.nv.id == id => Some((**s).clone()),
            _ => None,
        })
        .unwrap()
}

fn stored(s: &bo_model::slide::Shape) -> Option<Autofit> {
    s.text.as_ref().unwrap().body_pr.autofit.clone()
}

/// The scale the text is shown with.
fn shown(e: &Engine, slide: usize, s: &bo_model::slide::Shape) -> f64 {
    let mut fonts = bo_text::FontManager::default();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    assert!(fonts.add_fonts_from_dir(&dir) > 0);
    bo_pptx::shape_text_geometry(e.presentation().unwrap(), slide, s, 300.0, 60.0, &mut fonts)
        .unwrap()
        .font_scale
}

/// A deck as another program writes it: ten lines in a box for two, no scale stored.
/// (bytes, slide, shape)
fn unscaled() -> (Vec<u8>, usize, u32) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-shapes-presets.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "fit.pptx").unwrap();
    let r = run(
        &mut e,
        r#"{"cmd":"insertTextBox","text":"1\n2\n3\n4\n5\n6\n7\n8\n9\n10","rect":{"x":66,"y":100,"w":300,"h":60}}"#,
    );
    let (slide, id) = (r.slide, r.selection[0].id);
    for node in &mut e.presentation_mut().unwrap().slides[slide].data.shapes {
        if let ShapeNode::Shape(s) = node {
            if s.nv.id == id {
                s.text.as_mut().unwrap().body_pr.autofit = Some(BARE);
                s.props.xfrm.as_mut().unwrap().ext = Some((300 * 12_700, 60 * 12_700));
            }
        }
    }
    let bytes = bo_pptx::write_pptx(e.presentation().unwrap()).unwrap();
    (bytes, slide, id)
}

#[test]
fn text_without_a_scale_shrinks_when_it_is_edited() {
    let (bytes, slide, id) = unscaled();
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "deck.pptx").unwrap();
    // Opening, selecting and moving leave the text at its full size.
    let _ = run(&mut e, &format!(r#"{{"cmd":"goTo","slide":{slide}}}"#));
    let _ = run(&mut e, &format!(r#"{{"cmd":"select","ids":[{id}]}}"#));
    let _ = run(
        &mut e,
        r#"{"cmd":"transform","transform":{"kind":"move","dx":10,"dy":10}}"#,
    );
    let s = text_box(&e, slide, id);
    assert_eq!(stored(&s), Some(BARE));
    assert!((shown(&e, slide, &s) - 1.0).abs() < 1e-9);
    // Neither does a copy of it shrink.
    let r = run(&mut e, r#"{"cmd":"duplicate"}"#);
    assert_eq!(stored(&text_box(&e, slide, r.selection[0].id)), Some(BARE));
    // A new character format does, and the scale goes into the file.
    let _ = run(&mut e, &format!(r#"{{"cmd":"select","ids":[{id}]}}"#));
    let _ = run(
        &mut e,
        r#"{"cmd":"formatText","format":{"kind":"size","points":20}}"#,
    );
    let s = text_box(&e, slide, id);
    let fit = stored(&s);
    assert!(
        matches!(fit, Some(Autofit::Normal { font_scale: Some(v), .. }) if v < 60_000),
        "{fit:?}"
    );
    assert!(shown(&e, slide, &s) < 0.6);
    let saved = bo_pptx::write_pptx(e.presentation().unwrap()).unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&saved, "back.pptx").unwrap();
    assert_eq!(stored(&text_box(&back, slide, id)), fit);
    // One undo step takes back both.
    let _ = run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(stored(&text_box(&e, slide, id)), Some(BARE));
    let _ = run(&mut e, r#"{"cmd":"redo"}"#);
    assert_eq!(stored(&text_box(&e, slide, id)), fit);
}

#[test]
fn a_converted_deck_stores_its_scales() {
    use base64::Engine as _;
    let (bytes, slide, _) = unscaled();
    let mut e = Engine::with_bundled_fonts();
    e.open(&bytes, "deck.pptx").unwrap();
    let r = run(&mut e, r#"{"cmd":"exportFile","format":"odp"}"#);
    let odp = base64::engine::general_purpose::STANDARD
        .decode(r.file.unwrap())
        .unwrap();
    let mut back = Engine::with_bundled_fonts();
    back.open(&odp, "deck.odp").unwrap();
    let shapes = &back.presentation().unwrap().slides[slide].data.shapes;
    let fit = shapes.iter().find_map(|n| match n {
        ShapeNode::Shape(s) if s.text.as_ref()?.paragraphs.len() == 10 => stored(s),
        _ => None,
    });
    assert!(
        matches!(fit, Some(Autofit::Normal { font_scale: Some(v), .. }) if v < 100_000),
        "{fit:?}"
    );
}

/// Other programs show the drawing part of a diagram as it is until the diagram is edited: the
/// text of the ones laid out here has its final size in it.
#[test]
fn the_drawing_of_a_diagram_has_the_sizes_that_fit() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-shapes-presets.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "fit.pptx").unwrap();
    let long = "a longer text that does not fit into the box of its step ".repeat(16);
    run(
        &mut e,
        &serde_json::json!({
            "cmd": "insertSmartArt",
            "layout": "process",
            "items": [{ "text": long.trim(), "level": 0 }, { "text": "b", "level": 0 }],
        })
        .to_string(),
    );
    let drawing = |e: &Engine| {
        let parts = &e.presentation().unwrap().parts;
        let part = parts.iter().rfind(|p| p.name.contains("/diagrams/drawing"));
        String::from_utf8(part.unwrap().data.clone()).unwrap()
    };
    let xml = drawing(&e);
    assert!(!xml.contains("normAutofit") && xml.contains("<a:noAutofit/>"));
    let sizes: Vec<i32> = xml
        .split(" sz=\"")
        .skip(1)
        .map(|s| s.split('"').next().unwrap().parse().unwrap())
        .collect();
    assert!(sizes[0] < sizes[1] && sizes[0] % 100 == 0, "{sizes:?}");
    assert!(xml.contains(r#"<a:lnSpc><a:spcPct val="80000"/></a:lnSpc>"#));
    // The part is the one laid out at the same step: one undo takes the diagram away.
    run(&mut e, r#"{"cmd":"undo"}"#);
    let parts = &e.presentation().unwrap().parts;
    assert!(!parts.iter().any(|p| p.data == xml.as_bytes()));
}

/// Rows lower than their text grow when a deck is opened (measured); others keep their height.
#[test]
fn low_table_rows_grow_when_a_deck_is_opened() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-tables-basic.pptx");
    let mut e = Engine::with_bundled_fonts();
    e.open(&std::fs::read(p).unwrap(), "table.pptx").unwrap();
    let mut pres = e.presentation().unwrap().clone();
    let frame = |pres: &bo_model::slide::Presentation| {
        pres.slides[0].data.shapes.iter().find_map(|n| match n {
            ShapeNode::Frame(f) => match &f.content {
                bo_model::slide::GraphicContent::Table(t) => {
                    let rows: Vec<i64> = t.rows.iter().map(|r| r.h).collect();
                    Some((rows, f.xfrm.ext.unwrap().1))
                }
                bo_model::slide::GraphicContent::Other(_) => None,
            },
            _ => None,
        })
    };
    let (before, _) = frame(&pres).unwrap();
    for n in &mut pres.slides[0].data.shapes {
        if let ShapeNode::Frame(f) = n {
            if let bo_model::slide::GraphicContent::Table(t) = &mut f.content {
                t.rows[0].h = 12_700;
            }
        }
    }
    let low = bo_pptx::write_pptx(&pres).unwrap();
    e.open(&low, "low.pptx").unwrap();
    let (after, height) = frame(e.presentation().unwrap()).unwrap();
    assert!(after[0] > 12_700 * 15, "{after:?}");
    assert_eq!(after[1..], before[1..]);
    assert_eq!(height, after.iter().sum::<i64>());
    // Text over two rows makes the second one higher.
    for n in &mut pres.slides[0].data.shapes {
        if let ShapeNode::Frame(f) = n {
            if let bo_model::slide::GraphicContent::Table(t) = &mut f.content {
                t.rows[0].h = before[0];
                let mut long = t.rows[1].cells[0].clone();
                let text = long.text.as_mut().unwrap();
                let line = text.paragraphs[0].clone();
                text.paragraphs.resize(12, line);
                long.row_span = Some(2);
                t.rows[1].cells[0] = long;
                t.rows[2].cells[0].v_merge = Some(true);
            }
        }
    }
    e.open(&bo_pptx::write_pptx(&pres).unwrap(), "merged.pptx")
        .unwrap();
    let (merged, _) = frame(e.presentation().unwrap()).unwrap();
    assert_eq!(merged[..2], before[..2]);
    assert!(merged[2] > before[2] * 2, "{merged:?}");
}

/// Rows (EMU) and frame height of every table of the first slide.
fn rows_of(pres: &bo_model::slide::Presentation) -> Vec<(Vec<i64>, i64)> {
    let table = |n: &ShapeNode| match n {
        ShapeNode::Frame(f) => match &f.content {
            bo_model::slide::GraphicContent::Table(t) => {
                Some((t.rows.iter().map(|r| r.h).collect(), f.xfrm.ext?.1))
            }
            bo_model::slide::GraphicContent::Other(_) => None,
        },
        _ => None,
    };
    pres.slides[0]
        .data
        .shapes
        .iter()
        .filter_map(table)
        .collect()
}

/// A deck with a table whose rows are lower than their text, and the table's id.
fn low_table() -> (Vec<u8>, u32) {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/slide/slide-tables-basic.pptx");
    let mut pres = bo_pptx::read_pptx(&std::fs::read(p).unwrap()).unwrap();
    let mut id = 0;
    for n in &mut pres.slides[0].data.shapes {
        if let ShapeNode::Frame(f) = n {
            if let bo_model::slide::GraphicContent::Table(t) = &mut f.content {
                for r in &mut t.rows {
                    r.h = 12_700;
                }
                id = f.nv.id;
            }
        }
    }
    (bo_pptx::write_pptx(&pres).unwrap(), id)
}

/// Raised rows are no edit: the slide parts are saved as they were, also after an edit of
/// something else, and its undo leaves the rows alone.
#[test]
fn raised_rows_are_not_saved_until_the_table_is_edited() {
    let (low, id) = low_table();
    let part = |bytes: &[u8]| {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).unwrap();
        let mut xml = String::new();
        let mut file = zip.by_name("ppt/slides/slide1.xml").unwrap();
        std::io::Read::read_to_string(&mut file, &mut xml).unwrap();
        xml
    };
    let saved_rows = |e: &Engine| rows_of(&bo_pptx::read_pptx(&e.save_pptx().unwrap()).unwrap());
    let stored = rows_of(&bo_pptx::read_pptx(&low).unwrap());
    let mut e = Engine::with_bundled_fonts();
    e.open(&low, "low.pptx").unwrap();
    let raised = rows_of(e.presentation().unwrap());
    assert!(raised[0].0.iter().all(|h| *h > 12_700 * 15), "{raised:?}");
    assert_eq!(part(&e.save_pptx().unwrap()), part(&low));

    run(
        &mut e,
        r#"{"cmd":"insertTextBox","text":"note","rect":{"x":10,"y":10,"w":100,"h":30}}"#,
    );
    assert_eq!(rows_of(e.presentation().unwrap()), raised);
    assert_eq!(saved_rows(&e), stored);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(rows_of(e.presentation().unwrap()), raised);
    assert_eq!(part(&e.save_pptx().unwrap()), part(&low));

    // An edit of the table's own heights is saved with all of them.
    run(&mut e, &format!(r#"{{"cmd":"select","ids":[{id}]}}"#));
    run(&mut e, r#"{"cmd":"tableInsertRow","below":true}"#);
    let edited = rows_of(e.presentation().unwrap());
    assert_ne!(edited, raised);
    assert_eq!(saved_rows(&e), edited);
    run(&mut e, r#"{"cmd":"undo"}"#);
    assert_eq!(rows_of(e.presentation().unwrap()), raised);
    assert_eq!(part(&e.save_pptx().unwrap()), part(&low));
}

/// Nor are they sent to the other replicas as an edit.
#[test]
fn raised_rows_are_no_change_for_collaborators() {
    let (low, id) = low_table();
    let mut e = Engine::with_bundled_fonts();
    e.open(&low, "low.pptx").unwrap();
    e.slide_collab_start(true, 1).unwrap();
    let r = run(
        &mut e,
        r#"{"cmd":"insertTextBox","text":"note","rect":{"x":10,"y":10,"w":100,"h":30}}"#,
    );
    let change = r.collab.unwrap().change;
    let table = format!("/{id}");
    assert_eq!(change.shapes.len(), 1, "{:?}", change.shapes.keys());
    assert!(change.shapes.keys().all(|k| !k.ends_with(&table)));
}
