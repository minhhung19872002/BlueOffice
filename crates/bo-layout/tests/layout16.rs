//! Layout round 16 (docs/cloud/2026-12-26-layout.md): ends of right-to-left lines, the
//! hyphen of a broken line, the character grid with text of other sizes.
// Integration tests may unwrap.
#![allow(clippy::unwrap_used)]

use bo_layout::{layout_document, LayoutCache, LayoutDocument, Line};
use bo_model::{
    Alignment, Block, Document, HalfPoints, ParaProps, Paragraph, Run, RunContent, RunProps,
    Section, TabAlign, TabLeader, TabStop, Twips,
};
use bo_text::FontManager;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn lay(d: &Document) -> LayoutDocument {
    layout_document(d, &mut fonts(), &mut LayoutCache::new()).unwrap()
}

fn tnr() -> RunProps {
    RunProps {
        font: Some("Times New Roman".into()),
        size: Some(HalfPoints(24)),
        ..Default::default()
    }
}

fn doc(props: ParaProps, runs: Vec<Run>) -> Document {
    Document {
        sections: vec![Section::new(vec![Block::Paragraph(Paragraph::new(
            props, runs,
        ))])],
        ..Default::default()
    }
}

fn bidi() -> ParaProps {
    ParaProps {
        bidi: Some(true),
        ..Default::default()
    }
}

/// Left and right edges of the body text.
fn margins(d: &Document) -> (f32, f32) {
    let s = &d.sections[0];
    (
        s.page.margin_left.to_pt(),
        s.page.width.to_pt() - s.page.margin_right.to_pt(),
    )
}

/// The fragments' text from left to right.
fn shown(l: &Line) -> String {
    let mut f: Vec<_> = l.fragments.iter().collect();
    f.sort_by(|a, b| a.x.total_cmp(&b.x));
    f.iter().map(|f| f.text.as_str()).collect()
}

/// The characters from left to right as their glyphs stand (no ligatures in the text).
fn drawn(l: &Line) -> String {
    let mut g: Vec<(f32, f32, char)> = Vec::new();
    for f in &l.fragments {
        for p in f.glyphs.iter() {
            g.push((
                f.x,
                p.x,
                f.text[p.cluster as usize..].chars().next().unwrap(),
            ));
        }
    }
    g.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
    g.iter().map(|g| g.2).collect()
}

fn ink(l: &Line) -> (f32, f32) {
    let vis = || l.fragments.iter().filter(|f| !f.text.trim().is_empty());
    (
        vis().map(|f| f.x).fold(f32::MAX, f32::min),
        vis().map(|f| f.x + f.width).fold(f32::MIN, f32::max),
    )
}

fn caret(l: &Line, at: u32) -> f32 {
    l.carets.iter().find(|c| c.0 == at).unwrap().1
}

/// UAX #9 L1: the space typed at the end of a right-to-left line hangs off its left end,
/// and so does the caret after it; the text keeps its place.
#[test]
fn trailing_space_of_a_right_to_left_line_is_at_its_left() {
    let text = "אבג דהו";
    let a = doc(bidi(), vec![Run::text(text, tnr())]);
    let b = doc(bidi(), vec![Run::text(format!("{text} "), tnr())]);
    let (la, lb) = (lay(&a), lay(&b));
    let (la, lb) = (&la.pages[0].lines[0], &lb.pages[0].lines[0]);
    let (_, right) = margins(&a);
    assert!((ink(la).1 - right).abs() < 0.01, "{:?} {right}", ink(la));
    // The word next to the space keeps its place, the first word too.
    let first = |l: &Line| caret(l, 0);
    assert!((first(la) - right).abs() < 0.01 && (first(lb) - right).abs() < 0.01);
    let n = text.len() as u32;
    assert!((caret(la, n) - caret(lb, n)).abs() < 0.01);
    // 3 pt: a quarter em of 12 pt.
    assert!(
        (caret(lb, n) - caret(lb, n + 1) - 3.0).abs() < 0.05,
        "{:?}",
        lb.carets
    );
}

/// Indents, the first-line indent, list tabs and tab stops of a right-to-left paragraph
/// (§17.3.1.6, §17.3.1.12, §17.3.1.37) are measured from its right edge.
#[test]
fn right_to_left_indents_and_tabs_start_at_the_right() {
    let word = "אבגד ".repeat(60);
    let d = doc(
        ParaProps {
            indent_left: Some(Twips(400)),
            indent_first_line: Some(Twips(600)),
            ..bidi()
        },
        vec![Run::text(word, tnr())],
    );
    let l = lay(&d);
    let (_, right) = margins(&d);
    let lines = &l.pages[0].lines;
    assert!(
        (ink(&lines[0]).1 - (right - 50.0)).abs() < 0.01,
        "{:?}",
        ink(&lines[0])
    );
    assert!(
        (ink(&lines[1]).1 - (right - 20.0)).abs() < 0.01,
        "{:?}",
        ink(&lines[1])
    );

    // A contents line: the title at the right, dots, the page number at the left edge.
    let (left, right) = margins(&d);
    let d = doc(
        ParaProps {
            tabs: Some(vec![TabStop {
                pos: Twips(((right - left) * 20.0) as i32),
                align: TabAlign::Right,
                leader: TabLeader::Dot,
            }]),
            ..bidi()
        },
        vec![Run::text("abc\t12", tnr())],
    );
    let l = lay(&d);
    let line = &l.pages[0].lines[0];
    let s = shown(line);
    assert!(s.starts_with("12.") && s.ends_with(".abc"), "{s}");
    let (a, b) = ink(line);
    assert!(
        (a - left).abs() < 0.05 && (b - right).abs() < 0.05,
        "{a} {b}"
    );
}

/// §17.3.2.30 rtl: the full stop of a right-to-left run stands left of its word in a
/// left-to-right paragraph; without the property it follows the paragraph.
#[test]
fn rtl_run_keeps_its_full_stop() {
    let line = |rtl: Option<bool>| {
        let d = doc(
            ParaProps::default(),
            vec![
                Run::text("abc ", tnr()),
                Run::text("אב.", RunProps { rtl, ..tnr() }),
                Run::text(" def", tnr()),
            ],
        );
        drawn(&lay(&d).pages[0].lines[0])
    };
    // From left to right: bet, alef, then the stop; with the property the stop is first.
    assert_eq!(line(None), "abc \u{5d1}\u{5d0}. def");
    assert_eq!(line(Some(true)), "abc .\u{5d1}\u{5d0} def");
}

/// `text` with §17.3.3.29 softHyphen where it has `|`.
fn soft_hyphens(text: &str, props: RunProps) -> Run {
    let mut r = Run::text("", props);
    r.content.clear();
    for (i, part) in text.split('|').enumerate() {
        if i > 0 {
            r.content.push(RunContent::SoftHyphen);
        }
        r.content.push(RunContent::Text(part.into()));
    }
    r
}

/// The hyphen of a line broken by automatic hyphenation or at an optional hyphen is part
/// of the line: it ends at the right margin of a justified one, not beyond it.
#[test]
fn hyphen_of_a_justified_line_stays_inside_the_margin() {
    let auto = "The administration of the international organisation communicated \
                recommendations concerning transportation infrastructure "
        .repeat(4);
    let soft = "adminis|tration inter|national commu|nication ".repeat(12);
    for (text, automatic) in [(auto, true), (soft, false)] {
        let mut d = doc(
            ParaProps {
                align: Some(Alignment::Justify),
                indent_right: Some(Twips(4000)),
                ..Default::default()
            },
            vec![soft_hyphens(&text, tnr())],
        );
        d.hyphenation.auto = automatic;
        let l = lay(&d);
        let right = margins(&d).1 - 200.0;
        let hyphenated: Vec<&Line> = l.pages[0]
            .lines
            .iter()
            .filter(|l| l.fragments.iter().any(|f| f.text == "-"))
            .collect();
        assert!(!hyphenated.is_empty());
        for l in hyphenated {
            assert!(
                (ink(l).1 - right).abs() < 0.05,
                "{} {:?} {right}",
                shown(l),
                ink(l)
            );
        }
    }
}

/// A document of `runs` in one paragraph on a `snapToChars` grid with `char_space`, Normal at
/// 10.5 pt.
fn snapped(char_space: i32, runs: Vec<Run>, snap: Option<bool>) -> LayoutDocument {
    use bo_model::{DocGrid, DocGridType};
    let mut d = doc(
        ParaProps {
            snap_to_grid: snap,
            ..Default::default()
        },
        runs,
    );
    d.default_run = RunProps {
        font: Some("Times New Roman".into()),
        size: Some(HalfPoints(21)),
        ..Default::default()
    };
    d.sections[0].layout.doc_grid = Some(DocGrid {
        kind: DocGridType::SnapToChars,
        line_pitch: Twips(360),
        char_space,
    });
    lay(&d)
}

/// §17.6.5 docGrid `snapToChars` ([MS-OE376] §2.18.18): the line is divided into units of
/// the Normal size + `w:charSpace` / 4096 pt; an East Asian character is centred in one
/// unit, a larger one in as many as it needs, Latin text in the units it needs together.
#[test]
fn text_snaps_to_the_character_grid() {
    let run = |t: &str, half: u32| {
        Run::text(
            t,
            RunProps {
                size: Some(HalfPoints(half)),
                ..Default::default()
            },
        )
    };
    // Pitch 10.5 + 1.5 = 12 pt; 日 本 at 10.5 pt, 大 at 21 pt (two units), then Latin text.
    let l = snapped(
        6144,
        vec![run("日本", 21), run("大", 42), run("日ab日", 21)],
        None,
    );
    let line = &l.pages[0].lines[0];
    let (left, right) = margins(&doc(ParaProps::default(), vec![]));
    let frag = |k: usize| &line.fragments[k];
    let texts: Vec<&str> = line.fragments.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(texts, ["日", "本", "大", "日", "ab", "日"]);
    for (k, cell, n) in [
        (0, 0, 1),
        (1, 1, 1),
        (2, 2, 2),
        (3, 4, 1),
        (4, 5, 1),
        (5, 6, 1),
    ] {
        let f = frag(k);
        let middle = f.x + f.width / 2.0 - left;
        let want = (cell as f32 + n as f32 / 2.0) * 12.0;
        assert!((middle - want).abs() < 0.05, "{k}: {middle} {want}");
    }
    // A line holds the whole units of 12 pt between the margins.
    let l = snapped(6144, vec![run(&"日".repeat(80), 21)], None);
    let w = l.pages[0].lines[0].fragments.len();
    assert_eq!(w, ((right - left) / 12.0) as usize);
    // The line pitch counts as well: 18 pt.
    let t = |k: usize| l.pages[0].lines[k].top;
    assert!(
        (t(1) - t(0) - 18.0).abs() < 0.01,
        "{:?}",
        l.pages[0]
            .lines
            .iter()
            .map(|l| (l.top, l.height, l.baseline, l.fragments.len()))
            .collect::<Vec<_>>()
    );
    // A paragraph off the grid (§17.3.1.32).
    let l = snapped(6144, vec![run("日本", 21)], Some(false));
    let f = &l.pages[0].lines[0].fragments;
    assert_eq!(f.len(), 1);
    // As wide as without a grid.
    let mut d = doc(ParaProps::default(), vec![run("日本", 21)]);
    d.default_run = RunProps {
        font: Some("Times New Roman".into()),
        ..Default::default()
    };
    let plain = lay(&d).pages[0].lines[0].fragments[0].width;
    assert!((f[0].width - plain).abs() < 0.01, "{}", f[0].width);
    assert!(plain < 23.0);
}
