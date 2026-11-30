//! Text extraction of exported PDFs (ISO 32000-1 §9.10.3 ToUnicode, §14.9.4 ActualText):
//! a glyph drawn for different text — a base letter alone and as the first glyph of a
//! decomposed "ế", one glyph for two code points, the glyphs of a right-to-left run —
//! still reads back as the run's text (layout round 15: system Cambria exported
//! "đáng ván hoá" for "đang văn hóa").
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_pdf::probe::Probe;
use bo_pdf::{write_pdf_with_options, PdfA, PdfMeta, PdfOptions};
use bo_render::{Command, DisplayList, Glyph, PageList, Rgba};
use bo_text::FontManager;
use std::collections::BTreeMap;

fn fonts() -> FontManager {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts");
    let mut fm = FontManager::new();
    fm.add_fonts_from_dir(&dir);
    fm
}

fn glyph_run(face: u32, text: &str, glyphs: &[(u16, u32)]) -> Command {
    Command::Glyphs {
        face,
        size: 12.0,
        x: 72.0,
        y: 72.0,
        color: Rgba(0, 0, 0, 255),
        text: text.to_owned(),
        glyphs: glyphs
            .iter()
            .enumerate()
            .map(|(i, (g, c))| Glyph(*g, i as f32 * 6.0, 0.0, *c))
            .collect(),
    }
}

fn export(fm: &FontManager, commands: Vec<Command>, pdfa: Option<PdfA>) -> Vec<u8> {
    let list = DisplayList {
        pages: vec![PageList {
            width: 595.0,
            height: 842.0,
            commands,
        }],
    };
    let opts = PdfOptions {
        pdfa,
        ..PdfOptions::default()
    };
    write_pdf_with_options(
        &list,
        fm,
        &PdfMeta::default(),
        &BTreeMap::<String, Vec<u8>>::new(),
        &opts,
    )
    .unwrap()
}

#[test]
fn shared_glyphs_and_mark_clusters_read_back() {
    let mut fm = fonts();
    let face = fm.resolve("Tinos", false, false).unwrap();
    let gid = |fm: &FontManager, c: char| fm.face(face).unwrap().glyph_index(c).unwrap().0;
    let (a, e, acute, breve, circ, space) = (
        gid(&fm, 'a'),
        gid(&fm, 'e'),
        gid(&fm, '\u{301}'),
        gid(&fm, '\u{306}'),
        gid(&fm, '\u{302}'),
        gid(&fm, ' '),
    );
    let runs = vec![
        // "ă" drawn as a + breve (one cluster) before a plain "a" with the same glyph.
        glyph_run(face.0, "vă", &[(gid(&fm, 'v'), 0), (a, 1), (breve, 1)]),
        glyph_run(
            face.0,
            "đang",
            &[
                (gid(&fm, 'đ'), 0),
                (a, 2),
                (gid(&fm, 'n'), 3),
                (gid(&fm, 'g'), 4),
            ],
        ),
        // "ế" as e + circumflex + acute (one glyph per character of its decomposition).
        glyph_run(
            face.0,
            "ế e",
            &[(e, 0), (circ, 0), (acute, 0), (space, 3), (e, 4)],
        ),
        // "ế" as e + one glyph for both marks: the cluster's text goes to its first glyph
        // and to ActualText.
        glyph_run(face.0, "ế", &[(e, 0), (circ, 0)]),
        // One glyph for two code points (space and no-break space).
        glyph_run(face.0, "a\u{a0}a", &[(a, 0), (space, 1), (a, 3)]),
        // Right-to-left run: clusters descend in visual order.
        glyph_run(face.0, "ab", &[(gid(&fm, 'b'), 1), (a, 0)]),
    ];
    // Letters drawn with their marks read back decomposed (NFD).
    let want = [
        "va\u{306}",
        "đang",
        "e\u{302}\u{301} e",
        "ế",
        "a\u{a0}a",
        "ba",
    ];
    for pdfa in [None, Some(PdfA::A1b), Some(PdfA::A2b)] {
        let pdf = export(&fm, runs.clone(), pdfa);
        let probe = Probe::parse(&pdf).unwrap();
        // Readers using ActualText and readers using only the ToUnicode CMap.
        for actual in [true, false] {
            let got = probe.page_texts(actual);
            assert_eq!(got[0], want, "pdfa {pdfa:?} actual text {actual}");
        }
        let raw = String::from_utf8_lossy(&pdf);
        assert!(
            pdfa.is_some() || raw.contains("/CIDToGIDMap"),
            "CID → glyph map written"
        );
    }
}

#[test]
fn distinct_texts_keep_identity_cid_map() {
    let mut fm = fonts();
    let face = fm.resolve("Tinos", false, false).unwrap();
    let shaped: Vec<(u16, u32)> = fm
        .shape(face, "office")
        .iter()
        .map(|g| (g.glyph_id, g.cluster))
        .collect();
    let pdf = export(&fm, vec![glyph_run(face.0, "office", &shaped)], None);
    let probe = Probe::parse(&pdf).unwrap();
    assert_eq!(probe.page_texts(false)[0], ["office"]);
    assert!(String::from_utf8_lossy(&pdf).contains("/CIDToGIDMap /Identity"));
}
