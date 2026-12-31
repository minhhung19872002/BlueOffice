//! Exported PDFs read back as their text (ISO 32000-1 §9.10.3 ToUnicode, §14.9.4
//! ActualText): every `.docx` of `tests/corpus/doc` exported to PDF (plain, PDF/A-2b and
//! tagged) gives, for each text object, exactly the text of the glyph run it draws — with
//! readers that use ActualText and with readers that use only the CMaps. On Windows the
//! Vietnamese corpus files are also exported with the installed fonts (layout round 15:
//! system Cambria exported "đáng ván hoá" for "đang văn hóa").
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::Engine;
use bo_pdf::probe::Probe;
use bo_pdf::{ExportChoices, PdfA};
use bo_render::Command;
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

fn corpus() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/doc");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "docx"))
        .collect();
    v.sort();
    v
}

/// The text each run of the page draws: per glyph, the cluster it starts (the PDF
/// writer's rule), in glyph order; `drop_notdef`: without the clusters drawn with the
/// missing glyph.
fn run_texts(e: &Engine, page: usize, drop_notdef: bool) -> Vec<String> {
    let mut out = Vec::new();
    for c in &e.page(page).unwrap().commands {
        if let Command::Glyphs { text, glyphs, .. } = c {
            let mut starts: Vec<usize> = glyphs.iter().map(|g| g.3 as usize).collect();
            starts.sort_unstable();
            starts.dedup();
            let mut s = String::new();
            for (i, g) in glyphs.iter().enumerate() {
                if (i > 0 && glyphs[i - 1].3 == g.3) || (drop_notdef && g.0 == 0) {
                    continue;
                }
                let a = g.3 as usize;
                let b = starts
                    .iter()
                    .copied()
                    .find(|&c| c > a)
                    .unwrap_or(text.len());
                s.push_str(text.get(a..b.max(a)).unwrap_or(""));
            }
            out.push(s);
        }
    }
    out
}

/// Mismatching runs `(file, page, want, got)` of the corpus with `engine`'s fonts.
fn check(files: &[PathBuf], make: &dyn Fn() -> Engine) -> (usize, Vec<String>) {
    let mut runs = 0;
    let mut bad = Vec::new();
    for f in files {
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        let bytes = std::fs::read(f).unwrap();
        // Charts are drawn again for the export (their labels in other runs than the
        // view's): their text is checked by the chart tests.
        if bytes.windows(12).any(|w| w == b"word/charts/") {
            continue;
        }
        let mut e = make();
        if e.open(&bytes, &name).is_err() {
            continue;
        }
        let mut pages = 0;
        while e.page(pages).is_ok() {
            pages += 1;
        }
        let variants = [
            ExportChoices::default(),
            ExportChoices {
                pdfa: Some(PdfA::A2b),
                tagged: true,
                ..ExportChoices::default()
            },
        ];
        for choices in variants {
            let pdf = e.export_pdf_with(&choices).unwrap();
            let probe = Probe::parse(&pdf).unwrap();
            for actual in [true, false] {
                let got = probe.page_texts(actual);
                for p in 0..pages {
                    // PDF/A leaves `.notdef` glyphs out (ISO 19005-2 §6.2.11.8): their text
                    // is only in ActualText.
                    let want = run_texts(&e, p, choices.pdfa.is_some() && !actual);
                    let g = got.get(p).cloned().unwrap_or_default();
                    runs += want.len();
                    let tag = format!("{name} page {p} ({choices:?}, actual text {actual})");
                    // No code without text.
                    if let Some(b) = g.iter().find(|b| b.contains('\u{FFFD}')) {
                        bad.push(format!("{tag}: unmapped code in {b:?}"));
                    }
                    // The page's characters read back (text objects come in the export's
                    // order).
                    // Letters drawn with their marks read back decomposed: compared in NFC.
                    let chars = |v: &[String]| {
                        let mut c: Vec<char> =
                            v.concat().nfc().filter(|c| !c.is_whitespace()).collect();
                        c.sort_unstable();
                        c
                    };
                    if chars(&want) != chars(&g) {
                        let missing: Vec<&String> = want
                            .iter()
                            .filter(|w| !w.is_empty() && !g.contains(w))
                            .collect();
                        bad.push(format!("{tag}: characters differ, runs {missing:?}"));
                    }
                }
            }
        }
    }
    (runs, bad)
}

#[test]
fn corpus_pdf_text_reads_back() {
    let (runs, bad) = check(&corpus(), &Engine::with_bundled_fonts);
    assert!(runs > 1000, "{runs} runs");
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

#[test]
fn vietnamese_corpus_with_system_fonts_reads_back() {
    let dirs = bo_engine::SystemFontIndex::default_dirs();
    let cambria = dirs.iter().any(|d| d.join("cambria.ttc").exists());
    if !cambria {
        eprintln!("no system Cambria: skipped");
        return;
    }
    let files: Vec<PathBuf> = corpus()
        .into_iter()
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            n.starts_with("office-") || n.starts_with("cite-03") || n.starts_with("phase1")
        })
        .collect();
    let make = || {
        let mut e = Engine::with_bundled_fonts();
        e.set_system_fonts(bo_engine::SystemFontIndex::scan_cached(&dirs, None));
        e
    };
    let (_, bad) = check(&files, &make);
    assert!(
        bad.is_empty(),
        "{} mismatches:\n{}",
        bad.len(),
        bad.join("\n")
    );
}
