//! Pictures decoded ahead and the file loaded ahead of the first edit (round 28).
use crate::*;
use lopdf::{dictionary, Object, Stream};
use std::time::{Duration, Instant};

/// Two pages with a picture of `n` × `n` pixels (RGB, soft mask) each; both pictures are listed in one
/// shared resource dictionary.
fn doc() -> PdfDocument {
    doc_of(800)
}

fn doc_of(n: usize) -> PdfDocument {
    let mut d = lopdf::Document::with_version("1.7");
    let mut list = lopdf::Dictionary::new();
    for k in 0..2_u8 {
        let mask = d.add_object(Object::Stream(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 1,
                "BitsPerComponent" => 8, "ColorSpace" => "DeviceGray",
            },
            vec![255, 51],
        )));
        let rgb: Vec<u8> = (0..n * n)
            .flat_map(|i| [(i % n / 4) as u8, k * 200, (i / n / 4) as u8])
            .collect();
        let id = d.add_object(Object::Stream(Stream::new(
            dictionary! {
                "Type" => "XObject", "Subtype" => "Image", "Width" => n as i64,
                "Height" => n as i64, "BitsPerComponent" => 8, "ColorSpace" => "CS0",
                "Filter" => "FlateDecode", "SMask" => mask,
            },
            miniz_oxide::deflate::compress_to_vec_zlib(&rgb, 6),
        )));
        list.set(format!("Im{k}"), id);
    }
    let res = d.add_object(dictionary! {
        "XObject" => list, "ColorSpace" => dictionary! { "CS0" => "DeviceRGB" },
    });
    let pages = d.new_object_id();
    let mut kids: Vec<Object> = Vec::new();
    for k in 0..2 {
        let c = format!("q 200 0 0 200 0 0 cm /Im{k} Do Q");
        let c = d.add_object(Object::Stream(Stream::new(dictionary! {}, c.into_bytes())));
        let page = dictionary! {
            "Type" => "Page", "Parent" => pages, "Resources" => res, "Contents" => c,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 200.into()],
        };
        kids.push(d.add_object(page).into());
    }
    let tree = dictionary! { "Type" => "Pages", "Count" => 2, "Kids" => kids };
    d.objects.insert(pages, tree.into());
    let root = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    d.trailer.set("Root", root);
    let mut out = Vec::new();
    d.save_to(&mut out).expect("saved");
    PdfDocument::open(out, standard_fonts()).expect("opened")
}

fn wait(d: &mut PdfDocument, page: usize) {
    let end = Instant::now() + Duration::from_secs(60);
    while d.pictures_pending(page, 0.0) {
        assert!(Instant::now() < end, "decoding ends");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pictures(d: &mut PdfDocument, page: usize) -> Vec<Vec<u8>> {
    let p = d.render(page, RenderOptions::default()).expect("page");
    p.images.values().map(|i| i.pixels.clone()).collect()
}

#[test]
fn a_picture_decoded_ahead_is_the_one_the_page_decodes() {
    let direct = pictures(&mut doc(), 1);
    assert_eq!(direct.len(), 1);
    // The soft mask and the named colour space came along.
    assert_eq!(&direct[0][..4], &[0, 200, 0, 255]);
    assert_eq!(direct[0][799 * 4 + 3], 51);
    let mut d = doc();
    wait(&mut d, 1);
    assert_eq!(
        d.images.pending.len(),
        1,
        "only the picture this page draws"
    );
    assert_eq!(pictures(&mut d, 1), direct);
    assert!(d.images.pending.is_empty());
    assert!(!d.pictures_pending(1, 0.0), "kept");
    // Rendering without waiting takes the running one.
    let mut d = doc();
    d.pictures_pending(1, 0.0);
    assert_eq!(pictures(&mut d, 1), direct);
    assert!(!d.pictures_pending(9, 0.0), "no such page");
}

#[test]
fn an_edit_uses_the_file_loaded_ahead() {
    let edited = |warm: bool| {
        let mut d = doc();
        if warm {
            d.warm_edit();
            d.warm_edit();
        }
        d.pictures_pending(0, 0.0);
        d.rotate_pages(&[0], 1).expect("rotated");
        assert!(d.images.pending.is_empty());
        d.warm_edit();
        assert!(d.can_undo());
        (d.page_info(0).expect("page").rotate, pictures(&mut d, 0))
    };
    assert_eq!(edited(true), edited(false));
    assert_eq!(edited(true).0, 90);
}

/// Width of the picture of page `i` drawn at `scale`, and the scale it is good for.
fn width_at(d: &mut PdfDocument, i: usize, scale: f32) -> (Option<u32>, Option<f32>) {
    let extra = RenderExtra {
        picture_scale: scale,
        ..RenderExtra::default()
    };
    let p = d
        .render_extra(i, RenderOptions::default(), extra)
        .expect("page");
    (p.images.values().next().map(|i| i.width), p.sharp_to)
}

#[test]
fn large_pictures_come_at_the_size_shown() {
    // 1200 pixels on 200 points.
    let mut d = doc_of(1200);
    assert_eq!(width_at(&mut d, 0, 1.0), (Some(200), Some(1.0)));
    // Smaller again: the kept one is good. Larger: decoded again.
    assert_eq!(width_at(&mut d, 0, 0.5), (Some(200), Some(1.0)));
    assert_eq!(width_at(&mut d, 0, 1.5), (Some(300), Some(1.5)));
    assert_eq!(width_at(&mut d, 0, 4.0), (Some(1200), None));
    // Printing, exports, objects: every pixel there is. Text alone: no picture.
    assert_eq!(width_at(&mut d, 1, 0.5).0, Some(100));
    assert_eq!(width_at(&mut d, 1, 0.0), (Some(1200), None));
    assert_eq!(width_at(&mut d, 1, -1.0), (None, None));
    // Decoded ahead for the size shown; for a smaller one it is not used.
    for (ahead, shown, width) in [(1.0, 1.0, 200), (0.5, 1.0, 200), (1.0, 0.5, 200)] {
        let mut d = doc_of(1200);
        let end = Instant::now() + Duration::from_secs(60);
        while d.pictures_pending(1, ahead) {
            assert!(Instant::now() < end, "decoding ends");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(width_at(&mut d, 1, shown).0, Some(width));
        assert!(d.images.pending.is_empty() && !d.pictures_pending(1, shown));
    }
}

#[test]
fn the_pictures_longest_not_used_go_first() {
    let mut c = crate::interp::ImageCache::default();
    let mut get = |key: &str| {
        let mut made = false;
        c.get_or(key, None, || {
            made = true;
            // 20 MB of the 64.
            Some(Image {
                width: 5_000,
                height: 1_000,
                pixels: vec![0; 20_000_000],
            })
        });
        made
    };
    assert!(get("a") && get("b") && get("c"));
    assert!(!get("a"), "kept");
    assert!(get("d"), "in place of b");
    assert!(!get("a") && !get("c") && !get("d"));
    assert!(get("b"));
}

/// Timings, run by hand with `BO_SPEED28=<folder>` holding scan.pdf and long.pdf.
#[test]
fn speed_of_scans_and_first_edits() {
    let Some(dir) = std::env::var_os("BO_SPEED28") else {
        return;
    };
    let dir = std::path::Path::new(&dir);
    let open = |n: &str| {
        let b = std::fs::read(dir.join(n)).expect("file");
        PdfDocument::open(b, standard_fonts()).expect("opened")
    };
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;
    let mut d = open("scan.pdf");
    for i in 0..4 {
        if i > 1 {
            let t = Instant::now();
            d.pictures_pending(i, 0.0);
            println!("start decoding page {i}: {:.1} ms", ms(t));
            wait(&mut d, i);
        }
        let t = Instant::now();
        let p = d.render(i, RenderOptions::default()).expect("page");
        println!("scan page {i}: {:.1} ms, {} images", ms(t), p.images.len());
    }
    for warm in [false, true] {
        let d = open("long.pdf");
        if warm {
            let t = Instant::now();
            d.warm_edit();
            println!("start loading: {:.1} ms", ms(t));
            std::thread::sleep(Duration::from_millis(400));
        }
        let t = Instant::now();
        let n = d.doc.objects.len();
        println!("whole file (ahead: {warm}): {:.1} ms, {n} objects", ms(t));
    }
}
