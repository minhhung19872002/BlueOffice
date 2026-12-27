use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Bytes read by position that count the reads and can be told to fail.
pub(crate) struct Slow {
    pub(crate) bytes: Vec<u8>,
    pub(crate) read: Arc<AtomicUsize>,
    pub(crate) broken: Arc<AtomicBool>,
}

impl Source for Slow {
    fn size(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn read_at(&self, at: u64, buf: &mut [u8]) -> io::Result<()> {
        if self.broken.load(Ordering::Relaxed) {
            return Err(io::Error::other("gone"));
        }
        let at = usize::try_from(at).expect("fits");
        buf.copy_from_slice(&self.bytes[at..at + buf.len()]);
        self.read.fetch_add(buf.len(), Ordering::Relaxed);
        Ok(())
    }
}

fn slow(bytes: Vec<u8>) -> (Bytes, Arc<AtomicUsize>, Arc<AtomicBool>) {
    let (read, broken) = (Arc::default(), Arc::default());
    let s = Slow {
        bytes,
        read: Arc::clone(&read),
        broken: Arc::clone(&broken),
    };
    (Bytes::from_source(Box::new(s)).expect("fits"), read, broken)
}

#[test]
fn pieces_give_the_same_bytes() {
    let all: Vec<u8> = (0..3 * BLOCK + 77).map(|i| (i * 31 % 251) as u8).collect();
    let (b, read, _) = slow(all.clone());
    for r in [
        0..0,
        0..9,
        BLOCK - 3..BLOCK + 3,
        5..2 * BLOCK + 9,
        3 * BLOCK..all.len(),
        0..all.len(),
    ] {
        assert_eq!(*b.get(r.clone()).expect("read"), all[r]);
    }
    assert!(b.get(1..all.len() + 1).is_err());
    assert_eq!(
        *b.window(all.len() - 4, 99).expect("end"),
        all[all.len() - 4..]
    );
    // What was read last is not read again.
    let n = read.load(Ordering::Relaxed);
    b.get(3 * BLOCK..3 * BLOCK + 9).expect("read");
    assert_eq!(read.load(Ordering::Relaxed), n);
    assert!(b.memory().is_none());
    assert_eq!(b.whole().expect("all"), all);
}

#[test]
fn words_across_two_pieces_are_found() {
    let mut all = vec![b'.'; 5 * BLOCK];
    let at = 4 * BLOCK - 4;
    all[at..at + 9].copy_from_slice(b"endstream");
    let (b, ..) = slow(all);
    assert_eq!(b.find(b"endstream", 7), Ok(Some(at)));
    assert_eq!(b.find(b"endstream", at + 1), Ok(None));
}

#[test]
fn a_failed_read_stays_an_error() {
    let (b, _, broken) = slow(vec![1; 2 * BLOCK]);
    b.get(0..4).expect("read");
    broken.store(true, Ordering::Relaxed);
    assert_eq!(b.get(BLOCK..BLOCK + 4).expect_err("error"), "gone");
    // Not even when it could be read again: it may be another file by then.
    broken.store(false, Ordering::Relaxed);
    assert!(b.get(BLOCK..BLOCK + 4).is_err() && b.whole().is_err());
    assert_eq!(b.fault(), Some("gone"));
}

#[test]
fn a_file_is_read_in_place() {
    let dir = std::env::temp_dir().join(format!("bo-source36-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("folder");
    let (one, two) = (dir.join("one.bin"), dir.join("two.bin"));
    std::fs::write(&one, b"first text").expect("write");
    std::fs::write(&two, b"other text").expect("write");
    let b = Bytes::from_source(Box::new(FileSource::open(&one).expect("open"))).expect("fits");
    assert_eq!(&*b.get(6..10).expect("read"), b"text");
    // Nobody writes into it, and it can be replaced: the opened file stays what it was.
    if cfg!(windows) {
        assert!(std::fs::OpenOptions::new().write(true).open(&one).is_err());
        std::fs::rename(&two, &one).expect("replace");
        assert_eq!(std::fs::read(&one).expect("new"), b"other text");
    }
    assert_eq!(b.whole().expect("old"), b"first text");
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Pages that each draw a picture of 200 × 200 pixels and many rectangles: 240 and 150 KB of
/// stream data a page.
fn heavy(pages: usize) -> Vec<u8> {
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 3 + 3 * i)).collect();
    let kids = kids.join(" ");
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!("<< /Type /Pages /Kids [{kids}] /Count {pages} >>"),
    ];
    for i in 0..pages {
        let n = 3 + 3 * i;
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents {} 0 R /Resources << /XObject << /P {} 0 R >> >> >>",
            n + 1,
            n + 2
        ));
        let mut c = String::from("q 100 0 0 100 50 600 cm /P Do Q\n");
        for k in 0..6000 {
            c.push_str(&format!("{} {} {} 1 re f\n", k % 590, k % 780, i + 2));
        }
        objs.push(format!("<< /Length {} >>\nstream\n{c}\nendstream", c.len()));
        let digit = |v: usize| char::from(b"0123456789abcdef"[v % 16]);
        let hex: String = (0..120_000)
            .map(|k| (k * (i + 3)) % 256)
            .flat_map(|v| [digit(v / 16), digit(v)])
            .collect();
        objs.push(format!(
            "<< /Type /XObject /Subtype /Image /Width 200 /Height 200 /BitsPerComponent 8 /ColorSpace /DeviceRGB /Filter /ASCIIHexDecode /Length {} >>\nstream\n{hex}>\nendstream",
            hex.len() + 1
        ));
    }
    let objs: Vec<&str> = objs.iter().map(String::as_str).collect();
    crate::tests::build_pdf(&objs)
}

use crate::{PdfDocument, RenderOptions};

fn drawn(d: &mut PdfDocument, page: usize) -> (String, Vec<Vec<u8>>) {
    let p = d.render(page, RenderOptions::default()).expect("page");
    let mut names: Vec<_> = p.images.iter().collect();
    names.sort_by_key(|i| i.0.clone());
    let pixels = names.into_iter().map(|i| i.1.pixels.clone()).collect();
    (format!("{:?}", p.list.commands), pixels)
}

struct Open {
    doc: PdfDocument,
    read: Arc<AtomicUsize>,
    broken: Arc<AtomicBool>,
}

fn open(bytes: &[u8], password: &str) -> Open {
    let (read, broken) = (Arc::default(), Arc::default());
    let s = Slow {
        bytes: bytes.to_vec(),
        read: Arc::clone(&read),
        broken: Arc::clone(&broken),
    };
    let doc = PdfDocument::open_source(Box::new(s), crate::standard_fonts(), password);
    Open {
        doc: doc.expect("opens"),
        read,
        broken,
    }
}

#[track_caller]
fn plain(bytes: &[u8], password: &str) -> PdfDocument {
    let f = crate::standard_fonts();
    PdfDocument::open_with_password(bytes.to_vec(), f, password).expect("opens")
}

#[test]
fn pages_are_the_same_and_only_theirs_is_read() {
    let file = heavy(8);
    let mut a = open(&file, "");
    let mut b = plain(&file, "");
    assert_eq!(a.doc.page_count(), 8);
    let first = a.read.load(Ordering::Relaxed);
    assert_eq!(drawn(&mut a.doc, 5), drawn(&mut b, 5));
    let read = a.read.load(Ordering::Relaxed);
    assert!(
        read - first < 1_500_000 && read < file.len(),
        "{first} {read} of {}",
        file.len()
    );
    assert!(!a.doc.fully_loaded() && a.doc.fault().is_none());
    // A picture decoded ahead.
    for i in 0..8 {
        while a.doc.pictures_pending(i, 0.0) {
            std::thread::yield_now();
        }
        assert_eq!(drawn(&mut a.doc, i), drawn(&mut b, i));
    }
    assert!(!a.doc.has_signature());
    assert_eq!(a.doc.byte_len(), file.len());
}

#[test]
fn edits_and_saves_lose_nothing() {
    let file = heavy(3);
    for whole in [false, true] {
        let mut a = open(&file, "");
        drawn(&mut a.doc, 1);
        a.doc.duplicate_pages(&[1]).expect("copy");
        let out = if whole {
            a.doc.save_full(crate::SaveOptions::default())
        } else {
            a.doc.save()
        };
        let mut c = plain(&out.expect("saved"), "");
        let mut b = plain(&file, "");
        assert_eq!(c.page_count(), 4);
        for (new, old) in [(0, 0), (1, 1), (2, 1), (3, 2)] {
            assert_eq!(drawn(&mut c, new), drawn(&mut b, old), "{whole} {new}");
        }
    }
}

#[test]
fn encrypted_streams_are_decrypted_when_they_are_read() {
    let file = heavy(2);
    let mut d = plain(&file, "");
    let all = crate::Permissions {
        print: true,
        modify: true,
        copy: true,
        annotate: true,
        assemble: true,
    };
    for aes256 in [false, true] {
        d.set_protection("user", "owner", all, aes256)
            .expect("protect");
        let locked = d.save_full(crate::SaveOptions::default()).expect("saved");
        let mut a = open(&locked, "user");
        for i in 0..2 {
            assert_eq!(drawn(&mut a.doc, i), drawn(&mut plain(&file, ""), i));
        }
        assert!(!a.doc.fully_loaded());
        d = plain(&locked, "owner");
    }
}

#[test]
fn damaged_files_open_as_they_do_from_memory() {
    let file = heavy(2);
    // Its last bytes are gone: the table and the end of the last picture.
    let cut = &file[..file.len() - 300];
    let mut a = open(cut, "");
    assert_eq!(drawn(&mut a.doc, 1), drawn(&mut plain(cut, ""), 1));
    // A wrong length: the data ends at its keyword.
    let at = file
        .windows(10)
        .rposition(|w| w == b"/Length 24")
        .expect("length");
    let mut wrong = file.clone();
    wrong[at + 8] = b'1';
    let mut a = open(&wrong, "");
    assert_eq!(drawn(&mut a.doc, 1), drawn(&mut plain(&file, ""), 1));
}

#[test]
fn a_file_that_went_away_is_an_error_not_an_empty_page() {
    let mut a = open(&heavy(8), "");
    drawn(&mut a.doc, 0);
    a.broken.store(true, Ordering::Relaxed);
    assert!(a.doc.render(6, RenderOptions::default()).is_err());
    assert_eq!(a.doc.fault(), Some("gone"));
    a.broken.store(false, Ordering::Relaxed);
    assert!(a.doc.render(6, RenderOptions::default()).is_err());
    assert!(a.doc.save_full(crate::SaveOptions::default()).is_err() && a.doc.save().is_err());
}

/// A caret comment on page `page`.
fn note(d: &mut PdfDocument, page: usize) {
    d.add_caret(page, [50.0, 40.0, 58.0, 52.0], [0, 0, 255], "Me", "seen")
        .expect("comment");
}

fn has(b: &[u8], what: &[u8]) -> bool {
    b.windows(what.len()).any(|w| w == what)
}

#[test]
fn a_comment_on_a_large_file_copies_the_rest() {
    let file = heavy(8);
    let mut a = open(&file, "");
    drawn(&mut a.doc, 0);
    for round in 1..4 {
        note(&mut a.doc, round);
        let before = a.read.load(Ordering::Relaxed);
        let p = a.doc.save_parts().expect("saved");
        let read = a.read.load(Ordering::Relaxed) - before;
        // Its first and its last block, and its pages to see that they are there.
        assert!(read <= 3 * BLOCK, "round {round}: {read} of {}", file.len());
        let start = a.read.load(Ordering::Relaxed);
        let mut out = Vec::new();
        p.write_to(&mut out).expect("written");
        assert_eq!(out.len(), p.len());
        assert_eq!(a.read.load(Ordering::Relaxed) - start, file.len());
        assert!(out.starts_with(&file), "what was there stays");
        // Another program finds the same document, and so does the one that saved it.
        let mut b = plain(&out, "");
        assert_eq!(b.annotations().len(), round);
        for i in 0..8 {
            assert_eq!(
                drawn(&mut a.doc, i),
                drawn(&mut b, i),
                "round {round}, page {i}"
            );
        }
    }
    // Nothing new: the same file again.
    let p = a.doc.save_parts().expect("saved");
    assert_eq!(p.clone().into_vec().expect("read").len(), p.len());
}

#[test]
fn a_large_file_written_anew_copies_its_pictures() {
    let file = heavy(6);
    for (compress, object_streams) in [(true, false), (true, true), (false, false)] {
        let opts = crate::SaveOptions {
            compress,
            object_streams,
            ..crate::SaveOptions::default()
        };
        let mut a = open(&file, "");
        a.doc.delete_pages(&[2]).expect("deleted");
        let before = a.read.load(Ordering::Relaxed);
        let p = a.doc.save_full_parts(opts).expect("saved");
        assert!(a.read.load(Ordering::Relaxed) - before < 1_000_000);
        let out = p.into_vec().expect("read");
        assert!(out.len() < file.len() * 9 / 10, "a page less");
        assert_eq!(has(&out, b"/ObjStm"), object_streams);
        let mut b = plain(&out, "");
        let mut old = plain(&file, "");
        assert_eq!(b.page_count(), 5);
        for (new, was) in [0, 1, 3, 4, 5].into_iter().enumerate() {
            let want = drawn(&mut old, was);
            assert_eq!(drawn(&mut b, new), want, "{object_streams} {new}");
            assert_eq!(drawn(&mut a.doc, new), want);
        }
        // Read by the other reader too, and saved on.
        let whole = lopdf::Document::load_mem(&out).expect("lopdf");
        assert_eq!(whole.get_pages().len(), 5);
        note(&mut a.doc, 0);
        let again = a.doc.save().expect("saved");
        assert!(again.starts_with(&out));
        assert_eq!(plain(&again, "").annotations().len(), 1);
    }
}

/// The numbers of the object streams are taken.
#[test]
fn a_comment_after_packing_a_file_keeps_its_objects() {
    let mut d = plain(&heavy(2), "");
    let opts = crate::SaveOptions {
        object_streams: true,
        ..crate::SaveOptions::default()
    };
    d.save_full(opts).expect("saved");
    note(&mut d, 0);
    let out = d.save().expect("saved");
    let mut b = plain(&out, "");
    assert_eq!((b.page_count(), b.annotations().len()), (2, 1));
    assert_eq!(drawn(&mut b, 1), drawn(&mut plain(&heavy(2), ""), 1));
}

/// A file as older versions wrote it: a comment in the place of an object stream.
#[test]
fn a_save_that_does_not_open_is_not_written_and_one_in_a_file_is_undone() {
    let mut d = plain(&heavy(2), "");
    let opts = crate::SaveOptions {
        object_streams: true,
        ..crate::SaveOptions::default()
    };
    let packed = d.save_full(opts).expect("saved");
    d.doc.max_id = d.doc.objects.keys().map(|k| k.0).max().expect("objects");
    note(&mut d, 0);
    let bad = crate::write::incremental(&d.bytes, &d.doc, &d.changed);
    let bad = bad.expect("made").into_vec().expect("bytes");
    // Saved as a whole instead.
    let mut b = plain(&d.save().expect("saved"), "");
    assert_eq!((b.page_count(), b.annotations().len()), (2, 1));
    let same = drawn(&mut plain(&packed, ""), 1);
    assert_eq!(drawn(&mut b, 1), same);
    // The damaged file is not opened as something else without a word.
    let fonts = bo_text::FontManager::new;
    let e = PdfDocument::open(bad.clone(), fonts()).err();
    assert_eq!(e.as_deref(), Some(crate::EARLIER));
    let mut was = PdfDocument::open_earlier(bad, fonts(), "").expect("earlier");
    assert!(was.recovered() && was.modified());
    assert_eq!((was.page_count(), was.annotations().len()), (2, 0));
    assert_eq!(drawn(&mut was, 1), same);
    // The end of a line before the damaged part is no part of it.
    let again = was.save().expect("saved");
    assert_eq!(again.trim_ascii_end(), packed.trim_ascii_end());
    // A sound file has no other state to offer.
    let whole = PdfDocument::open_earlier(packed, fonts(), "").expect("opens");
    assert!(!whole.recovered() && !whole.modified());
}

#[test]
fn a_protected_large_file_keeps_or_changes_its_protection() {
    let file = heavy(3);
    let all = crate::Permissions {
        print: true,
        modify: true,
        copy: true,
        annotate: true,
        assemble: true,
    };
    for aes256 in [false, true] {
        let mut d = plain(&file, "");
        d.set_protection("user", "owner", all, aes256)
            .expect("protect");
        let locked = d.save_full(crate::SaveOptions::default()).expect("saved");
        // The same key: copied. Another one, or none: read, and written with the new one.
        for new in [None, Some("other"), Some("")] {
            let mut a = open(&locked, "owner");
            a.doc.delete_pages(&[1]).expect("deleted");
            if let Some(w) = new {
                a.doc.set_protection(w, w, all, aes256).expect("protect");
            }
            let out = a.doc.save_full(crate::SaveOptions::default());
            let out = out.expect("saved");
            // The last picture.
            let part = &locked[locked.len() - 100_000..][..64];
            assert_eq!(has(&out, part), new.is_none(), "{new:?}");
            let mut b = plain(&out, new.unwrap_or("user"));
            let mut old = plain(&file, "");
            for (new, was) in [(0, 0), (1, 2)] {
                assert_eq!(drawn(&mut b, new), drawn(&mut old, was));
                assert_eq!(drawn(&mut a.doc, new), drawn(&mut old, was));
            }
        }
        // A comment.
        let mut a = open(&locked, "owner");
        note(&mut a.doc, 1);
        let out = a.doc.save().expect("saved");
        assert!(out.starts_with(&locked));
        let mut b = plain(&out, "user");
        assert_eq!(b.annotations().len(), 1);
        assert_eq!(drawn(&mut b, 2), drawn(&mut plain(&file, ""), 2));
    }
}
