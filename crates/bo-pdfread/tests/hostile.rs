//! Damaged and hostile PDF files: every call returns (`Ok` or `Err`) without panicking, within
//! [`BUDGET`] and under [`MEMORY_CAP`] of heap, on the 8 MiB stack the other tests use.
//!
//! * files built to loop, to unpack without end or to ask for huge buffers (`hostile_cases`);
//! * seeded mutations of good files: bytes, tokens, truncation, numbers (`mutated_files`).
//!   `BO_PDF_FUZZ=<rounds>` runs more of them, `BO_PDF_FUZZ_DIR=<folder>` over other files.
//!
//! Each file goes through what the readers do with it: open, all panels, every page, the text,
//! edits, both kinds of save, and opening what was saved.

mod common;

use bo_pdfread::{
    AnnotKind, FieldKind, NewAnnot, PdfDocument, RenderOptions, SaveOptions, TextLayer,
};
use common::{flate, page, page_with, pdf, pdf_with, stream};
use stats_alloc::{StatsAlloc, INSTRUMENTED_SYSTEM};
use std::alloc::System;
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[global_allocator]
static GLOBAL: &StatsAlloc<System> = &INSTRUMENTED_SYSTEM;

/// The allocator counts every thread: one test at a time.
static SERIAL: Mutex<()> = Mutex::new(());

/// What is being done to the file, for the message about its peak.
static STEP: Mutex<&str> = Mutex::new("");

fn step(name: &'static str) {
    if let Ok(mut s) = STEP.lock() {
        *s = name;
    }
}

/// Time for one file in an unoptimised build on a loaded machine.
const BUDGET: Duration = Duration::from_secs(60);
/// Heap in use above the level before the file.
const MEMORY_CAP: i64 = 1 << 30;
const STACK: usize = 8 << 20;

fn in_use() -> i64 {
    let s = GLOBAL.stats();
    i64::try_from(s.bytes_allocated).unwrap_or(i64::MAX)
        - i64::try_from(s.bytes_deallocated).unwrap_or(i64::MAX)
}

/// Pages drawn per file.
const PAGES: usize = 6;

fn look(d: &mut PdfDocument) {
    step("lists");
    let _ = d.outline();
    let _ = d.annotations();
    let _ = d.comment_threads();
    let _ = d.popup_notes();
    let _ = d.form_fields();
    let _ = d.layers();
    let _ = d.articles();
    step("structure");
    let _ = d.structure();
    step("properties");
    let _ = d.doc_info();
    let _ = d.security_info();
    let _ = d.initial_view();
    let _ = d.print_presets();
    let _ = d.calculations();
    let _ = d.xmp_text();
    step("space");
    let _ = d.audit_space();
    step("attachments");
    for a in d.attachments().iter().take(20) {
        let _ = d.attachment_bytes(a);
    }
    let _ = d.embedded_files();
    for i in 0..d.page_count().min(PAGES) {
        step("render");
        if let Ok(p) = d.render(i, RenderOptions::default()) {
            let t = TextLayer::new(p.chars);
            let _ = t.find("a", false, false);
            let n = t.chars().len();
            let _ = t.slice(0, n);
            let _ = t.rects(0, n);
        }
    }
}

/// Everything a reader does with a file. Whether it opened.
fn exercise(bytes: Vec<u8>) -> bool {
    step("open");
    let _ = PdfDocument::needs_password(&bytes);
    let Ok(mut d) = PdfDocument::open(bytes.clone(), bo_pdfread::standard_fonts()) else {
        return false;
    };
    look(&mut d);
    step("page objects");
    let _ = d.page_objects(0);
    step("text blocks");
    let _ = d.page_objects(0).map(|o| bo_pdfread::text_blocks(&o));
    step("comment");
    let _ = d.add_annotation(&NewAnnot {
        kind: AnnotKind::Highlight,
        page: 0,
        rects: vec![[10.0, 10.0, 90.0, 24.0]],
        color: [255, 237, 0],
        author: "T".into(),
        contents: "note".into(),
    });
    for f in d.form_fields().iter().take(4) {
        let _ = match f.kind {
            FieldKind::Text => d.set_field_text(f, "x"),
            FieldKind::CheckBox => d.set_field_checked(f, true),
            _ => Ok(()),
        };
    }
    step("save");
    if let Ok(saved) = d.save() {
        let mut again = PdfDocument::open(saved, bo_pdfread::standard_fonts())
            .expect("what was saved opens again");
        assert_eq!(again.page_count(), d.page_count(), "pages after a save");
        let _ = again.annotations();
        let _ = again.render(0, RenderOptions::default());
    }
    let mut d = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opened before");
    let n = d.page_count();
    step("pages");
    let _ = d.duplicate_pages(&[0]);
    let _ = d.rotate_pages(&[0], 1);
    if d.page_count() > 1 {
        let _ = d.delete_pages(&[0]);
    }
    let _ = d.insert_blank_page(0, 200.0, 200.0);
    let left = d.page_count();
    assert!(left >= n.min(1), "{left} pages of {n}");
    step("full save");
    if let Ok(saved) = d.save_full(SaveOptions::default()) {
        let again = PdfDocument::open(saved, bo_pdfread::standard_fonts())
            .expect("a full save opens again");
        assert_eq!(again.page_count(), left, "pages after a full save");
    }
    true
}

/// Run `bytes` with the limits; what went wrong.
fn run(name: &str, bytes: &[u8]) -> Result<bool, String> {
    let base = in_use();
    let started = Instant::now();
    let (tx, rx) = mpsc::channel();
    let copy = bytes.to_vec();
    let t = std::thread::Builder::new()
        .name(name.to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let r = exercise(copy);
            let _ = tx.send(());
            r
        })
        .expect("thread");
    let (mut peak, mut place) = (0, "");
    let tick = Duration::from_millis(2);
    while let Err(mpsc::RecvTimeoutError::Timeout) = rx.recv_timeout(tick) {
        let now = in_use() - base;
        if now > peak {
            (peak, place) = (now, STEP.lock().map_or("", |s| *s));
        }
        // A thread cannot be stopped: end the whole run with the file's name.
        if peak > MEMORY_CAP * 2 || started.elapsed() > 2 * BUDGET {
            keep(name, bytes);
            eprintln!("{name}: {} MB after {:?}", peak >> 20, started.elapsed());
            std::process::abort();
        }
    }
    let r = t.join().map_err(|e| {
        let text = e
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| e.downcast_ref::<&str>().map(|s| (*s).to_owned()));
        format!("panicked: {}", text.unwrap_or_default())
    })?;
    if std::env::var_os("BO_PDF_FUZZ_TIMES").is_some() {
        println!(
            "{name}: {} MB ({place}), {:?}",
            peak >> 20,
            started.elapsed()
        );
    }
    if started.elapsed() > BUDGET {
        return Err(format!("took {:?}", started.elapsed()));
    }
    if peak > MEMORY_CAP {
        return Err(format!("{} MB of heap ({place})", peak >> 20));
    }
    Ok(r)
}

/// Write a failing file to `BO_PDF_FUZZ_KEEP` for a closer look.
fn keep(name: &str, bytes: &[u8]) {
    if let Some(dir) = std::env::var_os("BO_PDF_FUZZ_KEEP") {
        let _ = std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.pdf")),
            bytes,
        );
    }
}

fn many(part: &str, n: usize) -> String {
    part.repeat(n)
}

/// `(name, file, whether it must open)`.
#[allow(clippy::too_many_lines)]
fn cases() -> Vec<(&'static str, Vec<u8>, bool)> {
    let font = "/Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>";
    let hello = "BT /F 12 Tf 20 700 Td (Hello) Tj ET";
    let zeros = vec![0_u8; 200 << 20];
    let mut v: Vec<(&'static str, Vec<u8>, bool)> = Vec::new();

    // ---- Structure -------------------------------------------------------------------
    // RUSTSEC-2026-0187: the parser followed nested arrays and dictionaries without end and
    // ran out of stack, which ends the process.
    for (name, open, close) in [
        ("arrays nested 200 000 deep", "[", "]"),
        ("dictionaries nested 200 000 deep", "<</A", ">>"),
    ] {
        let deep = open.repeat(200_000) + "0" + &close.repeat(200_000);
        v.push((
            name,
            pdf(&[
                (
                    1,
                    format!("<</Type/Catalog/Pages 2 0 R/X {deep}>>").into_bytes(),
                ),
                (2, b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec()),
                (
                    3,
                    b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>".to_vec(),
                ),
            ]),
            false,
        ));
    }
    v.push((
        "page tree loop",
        pdf(&[
            (1, b"<</Type/Catalog/Pages 2 0 R>>".to_vec()),
            (
                2,
                b"<</Type/Pages/Kids[2 0 R 5 0 R 3 0 R 2 0 R]/Count 9/Parent 2 0 R>>".to_vec(),
            ),
            (3, b"<</Type/Page/Parent 2 0 R/Contents 3 0 R>>".to_vec()),
            (
                5,
                b"<</Type/Pages/Kids[2 0 R 5 0 R]/Parent 5 0 R>>".to_vec(),
            ),
        ]),
        true,
    ));
    v.push((
        "page used many times",
        pdf(&[
            (1, b"<</Type/Catalog/Pages 2 0 R>>".to_vec()),
            (
                2,
                format!("<</Type/Pages/Kids[{}]/Count 1>>", many("3 0 R ", 200_000)).into_bytes(),
            ),
            (3, b"<</Type/Page/Parent 2 0 R>>".to_vec()),
        ]),
        true,
    ));
    v.push((
        "references to themselves",
        page_with(
            "/Outlines 5 0 R/Names 5 0 R/AcroForm 5 0 R/OCProperties 5 0 R/StructTreeRoot 5 0 R/PageLabels 5 0 R/Metadata 5 0 R/Threads 5 0 R",
            "/Annots 5 0 R/Rotate 5 0 R",
            "/Font 5 0 R/XObject 5 0 R",
            hello,
            vec![(5, b"5 0 R".to_vec())],
        ),
        true,
    ));
    v.push((
        "outline loop",
        page_with(
            "/Outlines 5 0 R",
            "",
            font,
            hello,
            vec![
                (5, b"<</First 6 0 R/Last 6 0 R/Count 2>>".to_vec()),
                (
                    6,
                    b"<</Title(a)/First 6 0 R/Next 7 0 R/Parent 5 0 R>>".to_vec(),
                ),
                (
                    7,
                    b"<</Title(b)/First 5 0 R/Next 6 0 R/Prev 7 0 R/Parent 7 0 R>>".to_vec(),
                ),
            ],
        ),
        true,
    ));
    // Trees whose nodes list themselves many times: exponential for a walk with only a depth.
    let tree = format!(
        "<</Kids[{}]/K[{}]/Order[{}]>>",
        many("5 0 R ", 40),
        many("5 0 R ", 40),
        many("5 0 R ", 40)
    );
    v.push((
        "trees that contain themselves",
        page_with(
            "/PageLabels 5 0 R/Names<</Dests 5 0 R/EmbeddedFiles 5 0 R/Templates 5 0 R/JavaScript 5 0 R>>/AcroForm<</Fields[5 0 R 5 0 R]>>/StructTreeRoot 5 0 R/OCProperties<</OCGs[5 0 R]/D 5 0 R>>",
            "/Annots[6 0 R 6 0 R]",
            font,
            hello,
            vec![
                (5, tree.into_bytes()),
                (6, b"<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/Dest(nowhere)>>".to_vec()),
            ],
        ),
        true,
    ));
    // The same without a cycle: every level lists the next one many times.
    let mut levels = Vec::new();
    for n in 5..25_u32 {
        let next = many(&format!("{} 0 R ", n + 1), 40);
        levels.push((
            n,
            format!("<</S/P/Kids[{next}]/K[{next}]/Order[{next}]/Fields[{next}]>>").into_bytes(),
        ));
    }
    levels.push((25, b"<</S/Span>>".to_vec()));
    v.push((
        "trees that fan out",
        page_with(
            "/PageLabels 5 0 R/Names<</Dests 5 0 R/EmbeddedFiles 5 0 R/Templates 5 0 R>>/AcroForm 5 0 R/StructTreeRoot 5 0 R/OCProperties<</OCGs[5 0 R]/D 5 0 R>>",
            "/Annots[30 0 R]",
            font,
            hello,
            {
                let mut l = levels.clone();
                l.push((30, b"<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/Dest(nowhere)>>".to_vec()));
                l
            },
        ),
        true,
    ));
    v.push((
        "page labels past the largest number",
        page_with(
            "/PageLabels<</Nums[0<</S/D/St 9223372036854775807/P(p)>>]>>",
            "",
            font,
            hello,
            vec![],
        ),
        true,
    ));
    let nest = 300_000;
    v.push((
        "deeply nested arrays",
        page_with(
            "/Extra 5 0 R/Outlines 6 0 R/OpenAction 5 0 R",
            "/Annots 5 0 R",
            "",
            &format!("{} {} Tj {}", many("[", nest), many("<<", nest), hello),
            vec![
                (
                    5,
                    format!("{}{}", many("[", nest), many("]", nest)).into_bytes(),
                ),
                (
                    6,
                    format!("{}{}", many("<</First ", nest), many(">>", nest)).into_bytes(),
                ),
            ],
        ),
        true,
    ));
    let mut b = page("", hello, vec![]);
    let cut = b.windows(4).rposition(|w| w == b"xref").expect("xref") - 5;
    b.truncate(cut);
    let mut broken = b.clone();
    broken.extend_from_slice(many("[", nest).as_bytes());
    broken.extend_from_slice(b"\nstartxref\n12\n%%EOF");
    v.push(("deep nesting without a table", broken, true));
    let mut broken = b.clone();
    broken.extend_from_slice(many("7 0 obj <<\n", 200_000).as_bytes());
    v.push(("many unfinished objects", broken, true));
    let mut broken = b.clone();
    broken.extend_from_slice(b"9999999 0 obj\n1\nendobj\n");
    v.push(("a huge object number without a table", broken, true));
    v.push((
        "a huge object number",
        pdf_with(
            &[
                (1, b"<</Type/Catalog/Pages 2 0 R>>".to_vec()),
                (2, b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec()),
                (3, b"<</Type/Page/Parent 2 0 R>>".to_vec()),
                (4_294_967_290, b"(far)".to_vec()),
            ],
            "",
        ),
        true,
    ));
    let mut b2 = page("", hello, vec![]);
    let at = b2.windows(4).rposition(|w| w == b"xref").expect("xref") - 5;
    let s = String::from_utf8_lossy(&b2[at..])
        .replace("trailer\n<<", &format!("trailer\n<</Prev {at}"));
    b2.truncate(at);
    b2.extend_from_slice(s.as_bytes());
    v.push(("an update that follows itself", b2, true));

    // ---- Streams that unpack without end ----------------------------------------------
    v.push((
        "contents repeated",
        {
            let refs = many("5 0 R ", 2000);
            pdf(&[
                (1, b"<</Type/Catalog/Pages 2 0 R>>".to_vec()),
                (2, b"<</Type/Pages/Kids[3 0 R]/Count 1>>".to_vec()),
                (
                    3,
                    format!("<</Type/Page/Parent 2 0 R/Contents[{refs}]>>").into_bytes(),
                ),
                (5, flate("", &zeros)),
            ])
        },
        true,
    ));
    let twice = miniz_oxide::deflate::compress_to_vec_zlib(
        &miniz_oxide::deflate::compress_to_vec_zlib(&zeros, 6),
        6,
    );
    v.push((
        "a form that unpacks to much, drawn often",
        page(
            "/XObject<</X 5 0 R>>",
            &many("/X Do ", 5000),
            vec![(
                5,
                stream(
                    "/Subtype/Form/BBox[0 0 9 9]/Filter[/FlateDecode/FlateDecode]",
                    &twice,
                ),
            )],
        ),
        true,
    ));
    // LZW: one repeated byte grows to code after code of longer strings.
    v.push((
        "an LZW stream that unpacks to much",
        page(
            "/XObject<</X 5 0 R>>",
            "/X Do",
            vec![(5, {
                let mut data = Vec::new();
                let mut e = weezl::encode::Encoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8);
                let _ = e
                    .into_stream(&mut data)
                    .encode_all(std::io::Cursor::new(vec![0; 64 << 20]));
                let lzw = data.clone();
                // A second layer around it.
                let mut out = Vec::new();
                for _ in 0..24 {
                    out.extend_from_slice(&lzw[..lzw.len() - 4]);
                }
                stream("/Subtype/Form/BBox[0 0 9 9]/Filter/LZWDecode", &out)
            })],
        ),
        true,
    ));
    v.push((
        "an object stream that unpacks to much",
        {
            // The catalog's page tree is in an object stream after a gigabyte of spaces.
            let mut data = b"2 0 ".to_vec();
            data.extend_from_slice(b"<</Type/Pages/Kids[3 0 R]/Count 1>>");
            data.resize(900 << 20, b' ');
            let packed = flate("/Type/ObjStm/N 1/First 4", &data);
            drop(data);
            let mut out = b"%PDF-1.7\n".to_vec();
            let mut offs = [0_usize; 4];
            for (k, body) in [
                &b"<</Type/Catalog/Pages 2 0 R>>"[..],
                b"<</Type/Page/Parent 2 0 R>>",
                &packed,
            ]
            .iter()
            .enumerate()
            {
                let n = [1, 3, 4][k];
                offs[k] = out.len();
                out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
                out.extend_from_slice(body);
                out.extend_from_slice(b"\nendobj\n");
            }
            let at = out.len();
            let mut rows = Vec::new();
            for (t, a) in [
                (0, 0),
                (1, offs[0]),
                (2, 4),
                (1, offs[1]),
                (1, offs[2]),
                (1, at),
            ] {
                rows.push(t);
                rows.extend_from_slice(&(a as u32).to_be_bytes());
                rows.push(0);
            }
            out.extend_from_slice(b"5 0 obj\n");
            out.extend_from_slice(&stream("/Type/XRef/Size 6/W[1 4 1]/Root 1 0 R", &rows));
            out.extend_from_slice(format!("\nendobj\nstartxref\n{at}\n%%EOF\n").as_bytes());
            out
        },
        false,
    ));

    // ---- Pictures ----------------------------------------------------------------------
    let picture = |dict: &str, data: &[u8]| {
        page(
            "/XObject<</X 5 0 R>>",
            "q 100 0 0 100 0 0 cm /X Do Q",
            vec![(5, stream(&format!("/Subtype/Image{dict}"), data))],
        )
    };
    for (name, dict) in [
        ("a soft mask of itself", "/SMask 5 0 R"),
        ("a mask of itself", "/Mask 5 0 R"),
    ] {
        v.push((
            name,
            picture(
                &format!("/Width 8/Height 8/ColorSpace/DeviceGray/BitsPerComponent 8{dict}"),
                &[9; 64],
            ),
            true,
        ));
    }
    for (name, dict) in [
        ("a picture larger than memory", "/Width 65536/Height 65536/ColorSpace/DeviceRGB/BitsPerComponent 8"),
        ("a stencil larger than memory", "/Width 65536/Height 65536/ImageMask true"),
        ("a fax larger than memory", "/Width 65536/Height 65536/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns 65536/Rows 65536>>"),
        ("a fax with other sizes", "/Width 65536/Height 65536/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/CCITTFaxDecode/DecodeParms<</K -1/Columns 8/Rows 8>>"),
        ("a JBIG2 larger than memory", "/Width 65536/Height 65536/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/JBIG2Decode"),
    ] {
        v.push((name, picture(dict, &[0x5a; 400]), true));
    }
    // A small JBIG2 page with kept regions of 65 535 × 65 535 pixels, and one with a grid of as
    // many cells.
    let segment = |kind: u8, body: &[&[u8]]| {
        let body = body.concat();
        let len = (body.len() as u32).to_be_bytes();
        [&[0, 0, 0, 1, kind, 0, 1][..], &len, &body].concat()
    };
    let side = 65_535_u32.to_be_bytes();
    let small = 100_u32.to_be_bytes();
    let first = segment(48, &[&small, &small, &[0; 11]]);
    let kept = segment(36, &[&side, &side, &[0; 40]]);
    let grid = segment(22, &[&small, &small, &[0; 10], &side, &side, &[0; 40]]);
    for (name, data) in [
        (
            "kept JBIG2 regions",
            [first.clone(), kept.repeat(8)].concat(),
        ),
        ("a JBIG2 grid", [first, grid].concat()),
    ] {
        v.push((
            name,
            picture(
                "/Width 100/Height 100/ColorSpace/DeviceGray/BitsPerComponent 1/Filter/JBIG2Decode",
                &data,
            ),
            true,
        ));
    }
    // JPEG 2000: 4000 × 4000 pixels of 16 000 components.
    let mut jpx = b"\xff\x4f\xff\x51".to_vec();
    jpx.extend((38 + 3 * 16_000_u16).to_be_bytes());
    jpx.extend([0, 0]);
    for v in [4000_u32, 4000, 0, 0, 4000, 4000, 0, 0] {
        jpx.extend(v.to_be_bytes());
    }
    jpx.extend(16_000_u16.to_be_bytes());
    jpx.extend([7, 1, 1].repeat(16_000));
    jpx.extend(b"\xff\x52\0\x0c\0\0\0\x01\0\x01\x04\x04\0\x01");
    jpx.extend(b"\xff\x5c\0\x07\x40\x40\x48\x48\x50");
    jpx.extend(b"\xff\x90\0\x0a\0\0\0\0\0\0\0\x01\xff\x93");
    jpx.extend([0; 100]);
    v.push((
        "a JPEG 2000 of very many parts",
        picture("/Width 4000/Height 4000/Filter/JPXDecode", &jpx),
        true,
    ));
    // JPEG headers that promise 65 500 × 65 500 pixels.
    let mut jpeg = b"\xff\xd8\xff\xdb\0\x43\0".to_vec();
    jpeg.extend_from_slice(&[1; 64]);
    jpeg.extend_from_slice(b"\xff\xc0\0\x11\x08\xff\xdc\xff\xdc\x03\x01\x11\0\x02\x11\0\x03\x11\0");
    jpeg.extend_from_slice(b"\xff\xc4\0\x14\0\x01");
    jpeg.extend_from_slice(&[0; 16]);
    jpeg.extend_from_slice(b"\xff\xc4\0\x14\x10\x01");
    jpeg.extend_from_slice(&[0; 16]);
    jpeg.extend_from_slice(b"\xff\xda\0\x0c\x03\x01\0\x02\0\x03\0\0\x3f\0");
    jpeg.extend_from_slice(&[0; 200]);
    jpeg.extend_from_slice(b"\xff\xd9");
    v.push((
        "a JPEG larger than memory",
        picture(
            "/Width 65500/Height 65500/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode",
            &jpeg,
        ),
        true,
    ));
    let mut pics = Vec::new();
    let mut names = String::new();
    let mut draw = String::new();
    let black = miniz_oxide::deflate::compress_to_vec_zlib(&vec![0; 4800 * 4800], 6);
    for n in 5..65_u32 {
        pics.push((
            n,
            stream(
                "/Subtype/Image/Width 4800/Height 4800/ColorSpace/DeviceGray/BitsPerComponent 8/Filter/FlateDecode",
                &black,
            ),
        ));
        names.push_str(&format!("/X{n} {n} 0 R"));
        draw.push_str(&format!("/X{n} Do "));
    }
    v.push((
        "sixty large pictures",
        page(&format!("/XObject<<{names}>>"), &draw, pics),
        true,
    ));
    let inks = many("/A ", 200_000);
    v.push((
        "a picture with very many inks",
        page(
            &format!("/XObject<</X 5 0 R>>/ColorSpace<</C[/DeviceN[{inks}]/DeviceGray 6 0 R]>>"),
            "/C cs 1 scn 0 0 9 9 re f /X Do",
            vec![
                (
                    5,
                    stream(
                        &format!("/Subtype/Image/Width 2000/Height 2000/BitsPerComponent 8/ColorSpace[/DeviceN[{inks}]/DeviceGray 6 0 R]"),
                        &[1; 5000],
                    ),
                ),
                (6, stream("/FunctionType 4/Domain[0 1]/Range[0 1]", b"{pop 0}")),
            ],
        ),
        true,
    ));

    // ---- Content -----------------------------------------------------------------------
    v.push((
        "forms that draw each other",
        page(
            "/XObject<</A 5 0 R/B 6 0 R>>",
            &many("/A Do /B Do ", 100),
            vec![
                (
                    5,
                    stream(
                        "/Subtype/Form/BBox[0 0 9 9]",
                        many("/B Do /A Do ", 100).as_bytes(),
                    ),
                ),
                (
                    6,
                    stream(
                        "/Subtype/Form/BBox[0 0 9 9]",
                        many("/A Do /B Do ", 100).as_bytes(),
                    ),
                ),
            ],
        ),
        true,
    ));
    let mut forms = Vec::new();
    let mut names = String::new();
    for n in 5..20_u32 {
        forms.push((
            n,
            stream(
                "/Subtype/Form/BBox[0 0 99 99]/Group<</S/Transparency>>",
                many(&format!("/X{} Do ", n + 1), 50).as_bytes(),
            ),
        ));
        names.push_str(&format!("/X{n} {n} 0 R"));
    }
    forms.push((
        20,
        stream(
            "/Subtype/Form/BBox[0 0 99 99]",
            many("0 0 9 9 re f ", 50).as_bytes(),
        ),
    ));
    names.push_str("/X20 20 0 R");
    v.push((
        "forms fifty wide and fifteen deep",
        page(&format!("/XObject<<{names}>>"), "/X5 Do", forms),
        true,
    ));
    v.push((
        "a pattern that fills with itself",
        page(
            "/Pattern<</P 5 0 R>>",
            "/Pattern cs /P scn 0 0 600 700 re f",
            vec![(
                5,
                stream(
                    "/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 10 10]/XStep 10/YStep 10/Resources<</Pattern<</P 5 0 R>>>>",
                    b"/Pattern cs /P scn 0 0 600 700 re f /P scn 0 0 600 700 re f",
                ),
            )],
        ),
        true,
    ));
    v.push((
        "a soft mask of itself in a state",
        page(
            "/ExtGState<</G 5 0 R>>",
            &format!("/G gs {}", many("0 0 9 9 re f ", 2000)),
            vec![
                (5, b"<</SMask<</S/Luminosity/G 6 0 R>>>>".to_vec()),
                (
                    6,
                    stream(
                        "/Subtype/Form/BBox[0 0 99 99]/Group<</S/Transparency/CS/DeviceGray>>/Resources<</ExtGState<</G 5 0 R>>>>",
                        format!("/G gs {}", many("0 0 9 9 re f ", 20_000)).as_bytes(),
                    ),
                ),
            ],
        ),
        true,
    ));
    v.push((
        "a Type 3 font that shows itself",
        page(
            "/Font<</T 5 0 R>>",
            "BT /T 12 Tf (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) Tj ET",
            vec![
                (5, b"<</Type/Font/Subtype/Type3/FontBBox[0 0 1 1]/FontMatrix[1 0 0 1 0 0]/CharProcs<</a 6 0 R>>/Encoding<</Differences[97/a]>>/FirstChar 97/LastChar 97/Widths[1]/Resources<</Font<</T 5 0 R>>>>>>".to_vec()),
                (6, stream("", many("1 0 d0 BT /T 1 Tf (aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa) Tj ET ", 20).as_bytes())),
            ],
        ),
        true,
    ));
    v.push((
        "a long string shown often",
        page(
            &format!("{font}/XObject<</X 5 0 R>>"),
            &many("/X Do ", 50_000),
            vec![(
                5,
                stream(
                    "/Subtype/Form/BBox[0 0 999 999]",
                    format!("BT /F 9 Tf ({}) Tj ET", many("abc ", 100_000)).as_bytes(),
                ),
            )],
        ),
        true,
    ));
    // Functions.
    let mut fns = Vec::new();
    for n in 5..13_u32 {
        let next = many(&format!("{} 0 R ", n + 1), 60);
        fns.push((
            n,
            format!("<</FunctionType 3/Domain[0 1]/Bounds[]/Encode[0 1]/Functions[{next}]>>")
                .into_bytes(),
        ));
    }
    fns.push((13, b"<</FunctionType 2/Domain[0 1]/N 1>>".to_vec()));
    v.push((
        "functions sixty wide and nine deep",
        page(
            "/Shading<</S<</ShadingType 2/ColorSpace/DeviceGray/Coords[0 0 9 9]/Function 5 0 R>>>>",
            "/S sh",
            fns,
        ),
        true,
    ));
    for (name, f) in [
        ("a function with its domain reversed", "/FunctionType 2/N 1/Domain[1 0]"),
        ("a function with its range reversed", "/FunctionType 4/Domain[1 0]/Range[1 0]"),
        ("a sampled function without samples", "/FunctionType 0/Domain[0 1]/Range[0 1]/Size[0]"),
        ("a sampled function with odd arrays", "/FunctionType 0/Domain[0]/Range[0 1 0]/Size[2 2 2]/Encode[0]/Decode[1]/BitsPerSample 32"),
    ] {
        v.push((
            name,
            page(
                "/Shading<</S<</ShadingType 2/ColorSpace/DeviceGray/Coords[0 0 9 9]/Function 5 0 R>>>>/ColorSpace<</C[/Separation/A/DeviceGray 5 0 R]>>",
                "/S sh /C cs 0.5 scn 0 0 9 9 re f",
                vec![(5, stream(f, b"{ 1 exch }  aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"))],
            ),
            true,
        ));
    }
    v.push((
        "numbers out of every range",
        page_with(
            "",
            "/UserUnit 1e30/Annots[<</Type/Annot/Subtype/Square/Rect[-1e38 -1e38 1e38 1e38]/BS<</W 1e38>>/C[1 0 0]>>]",
            font,
            "1e38 0 0 1e38 1e38 1e38 cm [1e-30 1e-30] 0 d 1e38 w 0 0 m 1e38 1e38 l S [0.0000001] 0 d 1 w 0 0 m 9e9 9e9 l S BT /F 1e38 Tf 1e38 Tc 1e38 Tw 1e38 Tz (Hello) Tj ET 99999999999999999999999999999999999999999999 0 0 1 0 0 cm 0 0 1 1 re W* n 0 0 9 9 re f*",
            vec![],
        ),
        true,
    ));
    v.push((
        "a page a kilometre wide",
        {
            let mut p = page(font, hello, vec![]);
            let at = p
                .windows(16)
                .position(|w| w == b"[0 0 612 792]/Co")
                .expect("box");
            p.splice(at..at + 13, *b"[-9e37 0 9e37 9e37]");
            // The table moved: read by the repair.
            p
        },
        true,
    ));
    v.push((
        "font tables with huge ranges",
        page(
            "/Font<</F 5 0 R>>",
            "BT /F 12 Tf 20 700 Td <00010002ffff> Tj ET",
            vec![
                (5, b"<</Type/Font/Subtype/Type0/BaseFont/X/Encoding 8 0 R/DescendantFonts[6 0 R]/ToUnicode 7 0 R>>".to_vec()),
                (6, b"<</Type/Font/Subtype/CIDFontType2/BaseFont/X/DW 500/W[0 4294967295 500 1 2147483647 7 0 9223372036854775807 1]/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>>>".to_vec()),
                (7, stream("", b"1 begincodespacerange <0000> <FFFF> endcodespacerange 2 beginbfrange <00000000> <FFFFFFFF> <0041> <0000> <FFFF> <D8000041> endbfrange")),
                (8, stream("", b"2 begincodespacerange <00> <FFFFFFFF> <0000> <FFFF> endcodespacerange 1 begincidrange <00000000> <FFFFFFFF> 4294967295 endcidrange")),
            ],
        ),
        true,
    ));
    v.push((
        "meshes and gradients with huge numbers",
        page(
            "/Shading<</A 5 0 R/B 6 0 R/C 7 0 R/D 8 0 R>>",
            "/A sh /B sh /C sh /D sh",
            vec![
                (5, b"<</ShadingType 1/ColorSpace/DeviceRGB/Domain[0 1e38 0 1e38]/Function<</FunctionType 2/N -9/Domain[0 1]>>>>".to_vec()),
                (6, b"<</ShadingType 3/ColorSpace/DeviceRGB/Coords[0 0 1e38 1e38 0 -1e38]/Extend[true true]/Function<</FunctionType 2/N 1/C0[0 0 0]/C1[1 1 1]/Domain[0 1]>>>>".to_vec()),
                (7, stream("/ShadingType 5/VerticesPerRow 2147483647/ColorSpace/DeviceRGB/BitsPerCoordinate 8/BitsPerComponent 8/Decode[0 1 0 1 0 1 0 1 0 1]", &[7; 4000])),
                (8, stream("/ShadingType 7/BitsPerFlag 8/ColorSpace/DeviceRGB/BitsPerCoordinate 32/BitsPerComponent 16/Decode[-1e38 1e38 -1e38 1e38 0 1 0 1 0 1]", &[0; 40_000])),
            ],
        ),
        true,
    ));
    v
}

#[test]
fn hostile_cases() {
    let _one = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let only = std::env::var("BO_PDF_FUZZ_ONLY").ok();
    let mut bad = Vec::new();
    for (name, bytes, opens) in cases() {
        if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
            continue;
        }
        eprintln!("- {name}");
        match run(name, &bytes) {
            Ok(o) if o || !opens => {}
            Ok(_) => bad.push(format!("{name}: did not open")),
            Err(e) => {
                keep(name, &bytes);
                bad.push(format!("{name}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Deterministic xorshift64* generator.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(self.next() % n.max(1) as u64).unwrap_or(0)
    }
}

/// Pieces of PDF syntax put into files.
const PIECES: &[&str] = &[
    "<<",
    ">>",
    "[",
    "]",
    "(",
    ")",
    "%",
    "/",
    "obj",
    "endobj",
    "stream\n",
    "\nendstream",
    "null",
    " 0 R",
    " 1 0 R",
    " 2 0 R",
    " 3 0 R",
    "-1",
    "0",
    "65536",
    "4294967296",
    "-9223372036854775808",
    "1e999",
    ".",
    "--5",
    "#",
    "#00",
    "/Kids[1 0 R 2 0 R]",
    "/Parent 3 0 R",
    "/Length 999999999",
    "/Filter/FlateDecode",
    "/Type/ObjStm",
    "/Type/Page",
    "xref\n",
    "trailer\n<<>>",
    "startxref\n0\n",
];

fn mutate(rng: &mut Rng, b: &mut Vec<u8>) {
    for _ in 0..=rng.below(5) {
        if b.is_empty() {
            return;
        }
        let at = rng.below(b.len());
        match rng.below(8) {
            0 => b[at] ^= 1 << rng.below(8),
            1 => b[at] = rng.next() as u8,
            2 if rng.below(3) == 0 => b.truncate(at),
            2 | 3 => {
                let end = (at + 1 + rng.below(60)).min(b.len());
                b.drain(at..end);
            }
            4 => {
                let p = PIECES[rng.below(PIECES.len())].as_bytes();
                b.splice(at..at, p.iter().copied());
            }
            5 => {
                let end = (at + 1 + rng.below(300)).min(b.len());
                let part = b[at..end].to_vec();
                let to = rng.below(b.len());
                b.splice(to..to, part);
            }
            // A number, or the target of a reference, becomes another one of the same length:
            // offsets stay right and the object graph changes.
            _ => {
                let digits: Vec<usize> = (at..b.len().min(at + 400))
                    .filter(|&i| b[i].is_ascii_digit())
                    .take(1 + rng.below(3))
                    .collect();
                for i in digits {
                    b[i] = b'0' + rng.below(10) as u8;
                }
            }
        }
    }
}

/// Good files to damage: documents of the corpus written by BlueDoc, the reader's own
/// samples, and files with every kind of panel in them.
fn seeds() -> Vec<(String, Vec<u8>)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(dir) = std::env::var_os("BO_PDF_FUZZ_DIR") {
        return std::fs::read_dir(dir)
            .expect("folder")
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "pdf"))
            .map(|e| {
                (
                    e.file_name().to_string_lossy().into_owned(),
                    std::fs::read(e.path()).expect("file"),
                )
            })
            .collect();
    }
    let mut out = Vec::new();
    for name in ["aes256-empty-user.pdf", "page-references.pdf"] {
        let b = std::fs::read(root.join("testdata").join(name)).expect(name);
        out.push((name.to_owned(), b));
    }
    let doc = root.join("../../tests/corpus/doc/phase1-sample.docx");
    let bytes = std::fs::read(doc).expect("corpus");
    let mut e = bo_engine::Engine::with_bundled_fonts();
    e.open(&bytes, "phase1-sample.docx").expect("opens");
    out.push(("phase1-sample".into(), e.export_pdf().expect("exports")));
    out.push(("panels".into(), common::panels()));
    // The same with object streams.
    let mut d = PdfDocument::open(common::panels(), bo_pdfread::standard_fonts()).expect("opens");
    let packed = d
        .save_full(SaveOptions {
            object_streams: true,
            ..SaveOptions::default()
        })
        .expect("saves");
    out.push(("panels-packed".into(), packed));
    out
}

#[test]
fn mutated_files() {
    mutated(0, Duration::MAX);
}

#[test]
#[ignore = "takes twenty minutes"]
fn mutated_files_for_long() {
    // Other files on every run; the name of a file that fails has its round.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let from = now.map_or(60, |t| t.as_secs());
    println!("from round {from}");
    mutated(from, Duration::from_mins(20));
}

/// Mutations from round `from` on, until `BO_PDF_FUZZ` rounds or `time` have passed.
fn mutated(from: u64, time: Duration) {
    let _one = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rounds = std::env::var("BO_PDF_FUZZ")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(if from == 0 { 60_u64 } else { u64::MAX });
    let start = Instant::now();
    let mut files = 0;
    let mut bad = Vec::new();
    let mut opened = 0;
    let seeds = seeds();
    'all: for round in from..rounds {
        for (name, bytes) in &seeds {
            if start.elapsed() > time {
                break 'all;
            }
            files += 1;
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (round * 7919 + bytes.len() as u64));
            let mut b = bytes.clone();
            mutate(&mut rng, &mut b);
            let id = format!("{name}-{round}");
            match run(&id, &b) {
                Ok(o) => opened += usize::from(o),
                Err(e) => {
                    keep(&id, &b);
                    bad.push(format!("{id}: {e}"));
                }
            }
        }
    }
    println!("{files} files, {opened} opened, {} faults", bad.len());
    assert!(bad.is_empty(), "{} files:\n{}", bad.len(), bad.join("\n"));
    assert!(opened > 0, "no damaged file opened");
}
