use super::*;
use crate::editor_tests::{texts, window, Fixed};
use crate::reader_window::ReaderRequest;
use crate::Input;
use bo_ocr::Word;
use std::time::{Duration, Instant};

/// A 24-bit bitmap of `w` × `h` dots at 150 dpi, white with a dark bar near the top left.
fn bmp(w: u32, h: u32) -> Vec<u8> {
    let row = (w as usize * 3).div_ceil(4) * 4;
    let mut b = b"BM".to_vec();
    for v in [54 + (row as u32) * h, 0u32, 54, 40, w, h] {
        b.extend(v.to_le_bytes());
    }
    b.extend([1, 0, 24, 0u8]);
    for v in [0u32, 0, 5906, 5906, 0, 0] {
        b.extend(v.to_le_bytes());
    }
    b.resize(54 + row * h as usize, 255);
    for y in h - 60..h - 40 {
        let at = 54 + row * y as usize + 60;
        b[at..at + 300].fill(20);
    }
    b
}

/// `n` scanned pages.
pub(crate) fn scans(n: usize) -> Vec<u8> {
    let page = crate::editor_scan36::scan_pdf(&bmp(400, 600)).expect("page");
    let mut d = PdfDocument::open(page.clone(), bo_pdfread::standard_fonts()).expect("opens");
    for _ in 1..n {
        d.append_pdf(&page).expect("added");
    }
    d.save().expect("saved")
}

fn line(sure: f32, k: f32) -> Line {
    let word = |x: f32, text: &str, confidence: f32| Word {
        rect: [x * k, 40.0 * k, (x + 50.0) * k, 60.0 * k],
        confidence,
        text: text.into(),
    };
    Line {
        baseline: [20.0 * k, 56.0 * k, 130.0 * k, 56.0 * k],
        height: 20.0 * k,
        down: 4.0 * k,
        up: 4.0 * k,
        block: 0,
        starts: true,
        words: vec![word(20.0, "Hợp", sure), word(80.0, "dồng", sure / 2.0)],
    }
}

/// A recognition that finds two words, one doubtful, on every page.
pub(crate) fn engine() -> Engine {
    Arc::new(|_| {
        let read = |g: &Grey<'_>| Ok(vec![line(90.0, g.dpi as f32 / 150.0)]);
        Ok((Box::new(read) as ReadPage, None))
    })
}

pub(crate) fn scanned(n: usize) -> EditorWindow {
    let mut w = window(1);
    let doc = PdfDocument::open(scans(n), bo_pdfread::standard_fonts()).expect("opens");
    w.open(doc, "scan.pdf", None);
    w.ocr39.engine = Some(engine());
    w
}

/// Tick until nothing is being read any more.
pub(crate) fn wait(w: &mut EditorWindow) {
    let end = Instant::now() + Duration::from_secs(60);
    while w.ocr39.run.is_some() || w.ocr39.busy() {
        assert!(Instant::now() < end, "it goes on");
        std::thread::sleep(Duration::from_millis(5));
        w.handle(Input::Tick, &Fixed);
    }
}

#[test]
fn the_dialog_puts_the_words_into_the_pages_as_one_step() {
    let mut w = scanned(3);
    w.run("ocr39.file", &Fixed);
    let f = &mut w.form8.last_mut().expect("dialog").0;
    f.set("range", Val::Pick(2));
    f.set("from", Val::Text("2".into()));
    f.set("to", Val::Text("7".into()));
    // No such page: it says so and stays.
    w.form8_button("ok");
    assert_eq!(w.form8.len(), 2);
    w.form8.pop();
    w.form8
        .last_mut()
        .expect("dialog")
        .0
        .set("to", Val::Text("3".into()));
    w.form8_button("ok");
    wait(&mut w);
    assert!(w.form8.is_empty());
    let all = texts(&mut w);
    assert!(all[0].trim().is_empty(), "{all:?}");
    assert!(
        all[1].contains("Hợp dồng") && all[2].contains("Hợp dồng"),
        "{all:?}"
    );
    assert!(w.r.status_text().contains('4'), "{}", w.r.status_text());
    w.run("edit.undo", &Fixed);
    assert!(texts(&mut w).iter().all(|t| t.trim().is_empty()));
}

#[test]
fn quick_recognition_reads_all_pages_and_does_not_do_so_twice() {
    let mut w = scanned(2);
    w.run("conv.quickOcr", &Fixed);
    wait(&mut w);
    let once = texts(&mut w);
    assert!(once.iter().all(|t| t.contains("Hợp")), "{once:?}");
    w.run("ed.ocr", &Fixed);
    wait(&mut w);
    assert_eq!(texts(&mut w), once);
    // It says that there was nothing.
    assert_eq!(w.form8.len(), 1);
}

#[test]
fn a_signed_document_is_changed_only_after_a_yes() {
    let mut w = window(1);
    let mut bytes = scans(1);
    bytes.extend(b"%/ByteRange\n");
    let doc = PdfDocument::open(bytes, bo_pdfread::standard_fonts()).expect("opens");
    w.open(doc, "signed.pdf", None);
    w.ocr39.engine = Some(engine());
    w.run("conv.quickOcr", &Fixed);
    w.form8_button("cancel");
    assert!(w.ocr39.run.is_none() && w.form8.is_empty());
    w.run("conv.quickOcr", &Fixed);
    assert!(w.ocr39.run.is_none());
    w.form8_button("ok");
    assert!(w.ocr39.run.is_some());
    wait(&mut w);
    assert!(texts(&mut w)[0].contains("Hợp"));
}

#[test]
fn cancel_leaves_the_document_as_it_was() {
    let mut w = scanned(4);
    let (go, gate) = std::sync::mpsc::channel::<()>();
    let gate = Arc::new(Mutex::new(gate));
    w.ocr39.engine = Some(Arc::new(move |_| {
        let gate = Arc::clone(&gate);
        let read = move |g: &Grey<'_>| {
            let _ = gate.lock().expect("gate").recv();
            Ok(vec![line(90.0, g.dpi as f32 / 150.0)])
        };
        Ok((Box::new(read) as ReadPage, None))
    }));
    w.run("conv.quickOcr", &Fixed);
    go.send(()).expect("one page");
    let end = Instant::now() + Duration::from_secs(60);
    while w.ocr39.run.as_ref().is_some_and(|r| r.filled == 0) {
        assert!(Instant::now() < end);
        std::thread::sleep(Duration::from_millis(5));
        w.handle(Input::Tick, &Fixed);
    }
    w.form8_button("cancel");
    assert!(w.ocr39.run.is_none() && w.form8.is_empty());
    assert!(texts(&mut w).iter().all(|t| t.trim().is_empty()));
}

#[test]
fn a_sideways_scan_is_read_on_the_side_that_makes_sense() {
    let page = GreyPage {
        width: 300,
        height: 200,
        dots: vec![255; 60_000],
        dpi: 72,
    };
    // Sense only when it stands upright.
    let mut read: ReadPage = Box::new(|g| {
        Ok(vec![line(
            if g.width < g.height { 90.0 } else { 20.0 },
            1.0,
        )])
    });
    let l = read_page(&mut read, &page).expect("read");
    let [x0, y0, x1, y1] = l[0].baseline;
    assert!((x0 - x1).abs() < 0.1 && (y0 - y1).abs() > 50.0, "{l:?}");
    let r = l[0].words[0].rect;
    assert!(
        r[0] < r[2] && r[1] < r[3] && r[2] <= 300.0 && r[3] <= 200.0,
        "{r:?}"
    );
}

#[test]
fn several_files_get_their_text_beside_them() {
    let dir = std::env::temp_dir().join(format!("bo-ocr39-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let bytes = scans(1);
    let (a, b, bad) = (dir.join("a.pdf"), dir.join("b.pdf"), dir.join("bad.pdf"));
    for f in [&a, &b] {
        std::fs::write(f, &bytes).expect("written");
    }
    std::fs::write(&bad, b"no pdf").expect("written");
    std::fs::write(dir.join("b_ocr.pdf"), b"mine").expect("written");
    let mut w = window(1);
    w.ocr39.engine = Some(engine());
    w.run("ocr39.files", &Fixed);
    for f in [&a, &b, &bad] {
        w.file_picked("multi28", f, b"");
    }
    w.form8_button("ok");
    // How: the same dialog without pages.
    assert_eq!(w.form8.len(), 2);
    w.form8_button("ok");
    wait(&mut w);
    let read = |name: &str| std::fs::read(dir.join(name)).expect("there");
    assert_eq!(read("a.pdf"), bytes);
    assert_eq!(read("b_ocr.pdf"), b"mine");
    assert!(!dir.join("bad_ocr.pdf").exists());
    let mut d = PdfDocument::open(read("a_ocr.pdf"), bo_pdfread::standard_fonts()).expect("opens");
    assert_eq!(d.suspects(0).expect("words").len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_the_program_it_says_so() {
    let mut w = scanned(1);
    w.ocr39.engine = None;
    if bo_ocr::beside_app().is_none() {
        w.run("conv.quickOcr", &Fixed);
        assert_eq!(w.form8.len(), 1);
        assert!(w.ocr39.run.is_none());
    }
    // One that does not start says why.
    w.form8.clear();
    w.ocr39.engine = Some(Arc::new(|_| Err("broken".into())));
    w.run("conv.quickOcr", &Fixed);
    wait(&mut w);
    assert_eq!(w.form8.len(), 1);
    assert!(!w
        .take_requests()
        .iter()
        .any(|r| matches!(r, ReaderRequest::SaveBytes { .. })));
}
