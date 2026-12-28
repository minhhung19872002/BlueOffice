//! Layout round 19 (docs/ui/REPORT.md "Dàn trang vòng 19"), measured against the reference
//! word processor.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument};
use bo_model::{
    Block, Document, HalfPoints, LineSpacing, NumRef, ParaProps, Paragraph, Run, RunProps, Section,
    Twips,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

/// Three paragraphs at `lines` / 240 lines, the second with a number of `label` half points.
fn numbered(lines: u32, label: Option<u32>) -> LayoutDocument {
    let block = |text: &str| {
        Block::Paragraph(Paragraph::new(
            ParaProps {
                line_spacing: Some(LineSpacing::Auto(lines)),
                space_before: Some(Twips(0)),
                space_after: Some(Twips(0)),
                ..ParaProps::default()
            },
            vec![Run::text(
                text,
                RunProps {
                    size: Some(HalfPoints(24)),
                    ..RunProps::default()
                },
            )],
        ))
    };
    let mut doc = Document {
        sections: vec![Section::new(vec![
            block("one"),
            block("two"),
            block("three"),
        ])],
        ..Document::default()
    };
    if let Some(size) = label {
        let num_id = doc.numbering.add_simple_list(false);
        let level = &mut doc.numbering.abstracts[0].levels[0];
        level.rpr.size = Some(HalfPoints(size));
        if let Block::Paragraph(p) = &mut doc.sections[0].blocks[1] {
            p.props.num = Some(NumRef { num_id, ilvl: 0 });
        }
    }
    layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

/// §17.3.1.33 spacing@line, §17.9.24 rPr: a number larger than the text lifts its line by the
/// same height whatever the multiple of single spacing, a smaller one not at all (0.8 to 3
/// lines, numbers of 20 pt and bullets of 8, 12 and 20 pt beside 12 pt text).
#[test]
fn a_list_label_lifts_the_line_once() {
    let base = |l: &LayoutDocument, i: usize| l.pages[0].lines[i].baseline;
    let mut lifts = Vec::new();
    for lines in [192, 216, 240, 300, 480, 720] {
        let without = numbered(lines, None);
        let with = numbered(lines, Some(40));
        let lift = base(&with, 1) - base(&without, 1);
        // All of it stands above the text: the next line keeps its distance.
        let next = |l: &LayoutDocument| base(l, 2) - base(l, 1);
        assert!(near(next(&with), next(&without)), "{lines}");
        lifts.push(lift);
        let small = numbered(lines, Some(16));
        assert!(near(base(&small, 2), base(&without, 2)), "{lines}");
    }
    assert!(lifts[0] > 5.0, "{lifts:?}");
    assert!(lifts.iter().all(|&l| near(l, lifts[0])), "{lifts:?}");
}

/// Text in Aptos drawn with Carlito is as wide as Aptos is on average, not as Carlito.
#[test]
fn text_of_a_stand_in_font_is_widened() {
    let width = |family: &str| {
        let props = RunProps {
            font: Some(family.into()),
            size: Some(HalfPoints(24)),
            ..RunProps::default()
        };
        let text = "the quick brown fox jumps over the lazy dog";
        let p = Paragraph::new(ParaProps::default(), vec![Run::text(text, props)]);
        let doc = Document {
            sections: vec![Section::new(vec![Block::Paragraph(p)])],
            ..Document::default()
        };
        let l = layout_document(&doc, &mut fonts(), &mut LayoutCache::new()).unwrap();
        l.pages[0].lines[0]
            .fragments
            .iter()
            .map(|f| f.width)
            .sum::<f32>()
    };
    let factor = width("Aptos") / width("Calibri");
    assert!((factor - 1.043).abs() < 0.002, "{factor}");
}
