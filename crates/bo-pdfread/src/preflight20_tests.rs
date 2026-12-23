//! Preflight of round 20 on hand-built files.
use crate::tests::build_pdf;
use crate::{standard_fonts, Finding, PdfDocument, Profile, SaveOptions, Verdict};

fn stream(dict: &str, s: &str) -> String {
    format!("<< {dict} /Length {} >>\nstream\n{s}\nendstream", s.len())
}

fn open(objs: &[String]) -> PdfDocument {
    let refs: Vec<&str> = objs.iter().map(String::as_str).collect();
    PdfDocument::open(build_pdf(&refs), standard_fonts()).expect("opens")
}

/// Two pages: the first draws a form that sets no colour, the second a form in red and a
/// spot colour; `catalog` and `page` are added to those dictionaries.
fn sample(catalog: &str, page: &str) -> PdfDocument {
    let p = |c: u32, x: &str| {
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents {c} 0 R {page} \
             /Resources << /XObject << /X {x} 0 R >> /ColorSpace << /S 9 0 R >> >> >>"
        )
    };
    open(&[
        format!("<< /Type /Catalog /Pages 2 0 R {catalog} >>"),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".into(),
        p(5, "7"),
        p(6, "8"),
        stream("", "0.5 g 0 0 5 5 re f q /X Do Q"),
        stream("", "/S cs 1 scn 0 0 5 5 re f /X Do"),
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 9 9]",
            "0 0 5 5 re S",
        ),
        stream(
            "/Type /XObject /Subtype /Form /BBox [0 0 9 9]",
            "1 0 0 rg 0 0 5 5 re f",
        ),
        "[/Separation /Gold /DeviceCMYK << /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] \
         /C1 [0 0 1 0] /N 1 >>]"
            .into(),
    ])
}

fn of<'a>(l: &'a [Finding], k: &str) -> &'a Finding {
    l.iter()
        .find(|f| f.key == k)
        .unwrap_or_else(|| panic!("no {k}"))
}

#[test]
fn forms_count_with_the_colours_they_inherit() {
    let d = sample("", "");
    let c = d.colours20(&(0..2));
    // Page 1: grey set for filling, the form strokes in the initial black.
    assert_eq!(c.families["DeviceGray"], [0]);
    assert_eq!(c.families["DeviceRGB"], [1], "set inside the form");
    assert_eq!(c.families["Separation"], [1]);
    assert_eq!(c.spots["Gold"], [1]);
    // A form that is only listed in the resources paints nothing.
    let c = open(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Contents 4 0 R \
         /Resources << /XObject << /X 5 0 R >> >> >>"
            .into(),
        stream("", "0 0 1 rg 0 0 1 rg"),
        stream("/Subtype /Form /BBox [0 0 9 9]", "0 g 0 0 1 1 re f"),
    ])
    .colours20(&(0..1));
    assert_eq!(c.families.keys().collect::<Vec<_>>(), ["DeviceRGB"]);
}

#[test]
fn only_the_pages_asked_for_are_checked() {
    let mut d = sample("", "");
    let whole = d.preflight_on(Profile::PdfX1, 0..2);
    let f = of(&whole, "xColours");
    assert_eq!((f.verdict, &*f.pages), (Verdict::Fail, &[1][..]));
    let one = d.preflight_on(Profile::PdfX1, 0..1);
    assert_eq!(of(&one, "xColours").verdict, Verdict::Pass);
    let l = d.preflight_on(Profile::Colours, 1..2);
    assert!(l.iter().all(|f| f.verdict == Verdict::Fact));
    assert!(l.iter().any(|f| f.key == "spot" && f.detail == "Gold"));
    let l = d.preflight_on(Profile::Transparency, 0..9);
    assert_eq!(l[0].verdict, Verdict::Absent);
}

#[test]
fn later_features_are_named_with_their_version() {
    let mut d = sample("/OCProperties << /OCGs [] /D << >> >>", "");
    let l = d.preflight_on(Profile::Version(14), 0..2);
    let f = of(&l, "vLayers");
    assert_eq!((f.verdict, f.detail.as_str()), (Verdict::Fail, "PDF 1.5"));
    let l = d.preflight_on(Profile::Version(15), 0..2);
    assert_eq!(of(&l, "vLayers").verdict, Verdict::Pass);
    let l = sample("", "").preflight_on(Profile::Version(17), 0..2);
    assert_eq!(of(&l, "vFeatures").verdict, Verdict::Absent);
}

#[test]
fn print_and_reading_standards_have_their_signs() {
    let mut d = sample(
        "/OutputIntents [<< /Type /OutputIntent /S /GTS_PDFX \
         /OutputConditionIdentifier (FOGRA39) >>]",
        "/TrimBox [10 10 190 90]",
    );
    let l = d.preflight_on(Profile::PdfX4, 0..2);
    assert_eq!(of(&l, "xIntent").detail, "FOGRA39");
    for k in ["xIntent", "xTrim", "xBoxes", "embedded", "xTransfer"] {
        assert_eq!(of(&l, k).verdict, Verdict::Pass, "{k}");
    }
    for k in ["xTitle", "xTrapped", "xClaim", "fileId"] {
        assert_eq!(of(&l, k).verdict, Verdict::Fail, "{k}");
    }
    let mut d = sample("", "/TrimBox [0 0 300 90]");
    assert_eq!(
        of(&d.preflight_on(Profile::PdfX3, 0..2), "xBoxes").pages,
        [0, 1]
    );
    let l = d.preflight_on(Profile::PdfUa1, 0..2);
    for k in ["uaClaim", "isTagged", "language"] {
        assert_eq!(of(&l, k).verdict, Verdict::Fail, "{k}");
    }
    assert!(!l.iter().any(|f| f.key == "contrast"));
}

#[test]
fn repairs_are_one_step_and_claim_nothing() {
    let mut d = sample("", "");
    // The spot colour's alternate is CMYK: no intent is made up for it.
    assert_eq!(d.repairs20(Profile::PdfA2), ["fileId", "metadata"]);
    d.set_info("Title", "Fish & <chips>").expect("set");
    let done = d.repair20(Profile::PdfA2, &[1, 2, 3]).expect("mended");
    assert_eq!(done, ["fileId", "metadata"]);
    let l = d.preflight_on(Profile::PdfA2, 0..2);
    for k in ["fileId", "metadata"] {
        assert_eq!(of(&l, k).verdict, Verdict::Pass, "{k}");
    }
    assert_eq!(
        of(&l, "claim").verdict,
        Verdict::Fail,
        "no claim is written"
    );
    let xmp = d.xmp18().expect("metadata");
    assert!(xmp.contains("Fish &amp; &lt;chips&gt;") && !xmp.contains("pdfaid"));
    let saved = d.save_full(SaveOptions::default()).expect("saved");
    let e = PdfDocument::open(saved, standard_fonts()).expect("opens again");
    assert!(e.xmp18().is_some());
    assert!(d.undo());
    let l = d.preflight_on(Profile::PdfA2, 0..2);
    assert_eq!(of(&l, "fileId").verdict, Verdict::Fail, "taken back");
    assert!(d.xmp18().is_none());
    assert!(d.redo());
    assert!(d.repairs20(Profile::PdfA2).is_empty(), "nothing is left");
}

#[test]
fn an_srgb_intent_is_added_for_rgb_and_grey_only() {
    let mut d = open(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 9 9] /Contents 4 0 R >>".into(),
        stream("", "0 0 1 rg 0 0 1 1 re f"),
    ]);
    let l = d.preflight_on(Profile::PdfA2, 0..1);
    assert_eq!(of(&l, "deviceColour").verdict, Verdict::Fail);
    let done = d.repair20(Profile::PdfA2, &[0; 8]).expect("mended");
    assert!(done.contains(&"intent"));
    let l = d.preflight_on(Profile::PdfA2, 0..1);
    assert_eq!(of(&l, "deviceColour").verdict, Verdict::Pass);
    assert_eq!(of(&l, "intent").detail, "sRGB IEC61966-2.1");
}
