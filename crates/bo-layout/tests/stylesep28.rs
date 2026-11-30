//! BlueDoc round 28: a style separator (ECMA-376 Part 1, §17.3.2.36 specVanish on a hidden
//! paragraph mark) lays the next paragraph out on the same line (docs/ui/REPORT.md "Vòng 28").
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document_with, IncrementalLayout, LayoutCache, LayoutOptions, LineSource};
use bo_model::change::BlockChanges;
use bo_model::{Block, Document, ParaProps, Paragraph, Raw, Run, RunContent, RunProps, Section};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn para(text: &str, size: u32, separator: bool) -> Block {
    let mut props = ParaProps::default();
    if separator {
        props.mark_run = Some(Box::new(RunProps {
            hidden: Some(true),
            unknown: vec![Raw::new("<w:specVanish/>", 0)],
            ..Default::default()
        }));
    }
    Block::Paragraph(Paragraph::new(
        props,
        vec![Run::text(
            text,
            RunProps {
                size: Some(bo_model::HalfPoints(size)),
                ..Default::default()
            },
        )],
    ))
}

fn doc(blocks: Vec<Block>) -> Document {
    Document {
        sections: vec![Section::new(blocks)],
        ..Default::default()
    }
}

#[test]
fn style_separator_runs_the_next_paragraph_in() {
    let d = doc(vec![
        para("Heading", 32, true),
        para(" body text follows", 22, false),
        para("Next paragraph", 22, false),
    ]);
    let l = layout_document_with(
        &d,
        &mut fonts(),
        &mut LayoutCache::new(),
        LayoutOptions::default(),
    )
    .unwrap();
    let lines = &l.pages[0].lines;
    let of = |id: u32| {
        lines
            .iter()
            .find(|x| x.source == LineSource::Body(id))
            .unwrap()
    };
    let (a, b, c) = (of(0), of(1), of(2));
    assert!(
        (a.baseline - b.baseline).abs() < 0.01,
        "{} {}",
        a.baseline,
        b.baseline
    );
    let a_end = a
        .fragments
        .iter()
        .map(|f| f.x + f.width)
        .fold(0.0f32, f32::max);
    let b_start = b
        .fragments
        .iter()
        .map(|f| f.x)
        .fold(f32::INFINITY, f32::min);
    assert!(b_start >= a_end - 0.5, "{b_start} after {a_end}");
    assert!(
        c.baseline > b.baseline + 10.0,
        "the third paragraph has its own line"
    );
    // Carets keep their own paragraph ids.
    assert_eq!(b.start, 0);
    // Without the separator: three lines.
    let mut plain = d.clone();
    if let Block::Paragraph(p) = &mut plain.sections[0].blocks[0] {
        p.props.mark_run = None;
    }
    let l2 = layout_document_with(
        &plain,
        &mut fonts(),
        &mut LayoutCache::new(),
        LayoutOptions::default(),
    )
    .unwrap();
    let base: Vec<f32> = l2.pages[0].lines.iter().map(|x| x.baseline).collect();
    assert!(base[1] > base[0] + 10.0);
}

#[test]
fn editing_the_run_in_paragraph_matches_a_full_layout() {
    let mut fm = fonts();
    let opts = LayoutOptions::default();
    let mut d = doc(vec![
        para("Intro", 22, false),
        para("Heading", 32, true),
        para(" body text", 22, false),
        para("Tail", 22, false),
    ]);
    let mut inc = IncrementalLayout::new();
    let mut cache = LayoutCache::new();
    inc.update(&d, &mut fm, &mut cache, opts, &BlockChanges::everything())
        .unwrap();
    if let Block::Paragraph(p) = &mut d.sections[0].blocks[2] {
        p.runs[0].content[0] = RunContent::Text(" body text that is now a lot longer".into());
    }
    let mut changes = BlockChanges::default();
    changes.splice(0, 2, 1, 1);
    inc.update(&d, &mut fm, &mut cache, opts, &changes).unwrap();
    let full = layout_document_with(&d, &mut fm, &mut LayoutCache::new(), opts).unwrap();
    assert_eq!(
        serde_json::to_string(inc.document()).unwrap(),
        serde_json::to_string(&full).unwrap()
    );
}
