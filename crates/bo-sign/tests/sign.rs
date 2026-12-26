//! End-to-end signing tests with a throwaway self-signed certificate.
use bo_sign::ooxml::{sign_ooxml, verify_ooxml};
use bo_sign::pdf::{sign_pdf, verify_pdf, SignOptions};
use bo_sign::testing::self_signed;
use bo_sign::{Signer as _, SoftwareSigner};
use pdf_writer::{Pdf, Rect, Ref};
use std::sync::OnceLock;
use std::time::{Duration, UNIX_EPOCH};

fn signer() -> &'static SoftwareSigner {
    static S: OnceLock<SoftwareSigner> = OnceLock::new();
    S.get_or_init(|| self_signed(&mut rand::thread_rng(), "Nguyễn Văn A"))
}

/// Two-page PDF with a nested page tree, written like `bo-pdf` does.
fn sample_pdf() -> Vec<u8> {
    let mut pdf = Pdf::new();
    let (cat, root, inner, p1, p2) = (
        Ref::new(1),
        Ref::new(2),
        Ref::new(3),
        Ref::new(4),
        Ref::new(5),
    );
    pdf.catalog(cat).pages(root);
    pdf.pages(root).kids([inner]).count(2);
    pdf.pages(inner).parent(root).kids([p1, p2]).count(2);
    for p in [p1, p2] {
        pdf.page(p)
            .parent(inner)
            .media_box(Rect::new(0.0, 0.0, 595.0, 842.0));
    }
    pdf.finish()
}

fn opts() -> SignOptions {
    SignOptions {
        name: Some("Nguyễn Văn A".into()),
        reason: Some("Phê duyệt".into()),
        location: Some("Hà Nội".into()),
        time: UNIX_EPOCH + Duration::from_secs(1_793_000_000),
        ..SignOptions::default()
    }
}

#[test]
fn pdf_sign_and_verify() {
    let original = sample_pdf();
    let signed = sign_pdf(&original, signer(), &opts()).unwrap();
    assert!(
        signed.starts_with(&original),
        "incremental update keeps the original bytes"
    );
    let sigs = verify_pdf(&signed).unwrap();
    assert_eq!(sigs.len(), 1);
    assert!(sigs[0].covers_whole_file);
    assert!(sigs[0].signer.subject.contains("Bluestar Test"));

    // A conforming reader sees the field on page 1 and in the AcroForm.
    let doc = lopdf::Document::load_mem(&signed).unwrap();
    let catalog = doc.catalog().unwrap();
    let acro = catalog.get(b"AcroForm").unwrap();
    let acro = doc.dereference(acro).unwrap().1.as_dict().unwrap();
    assert_eq!(acro.get(b"SigFlags").unwrap().as_i64().unwrap(), 3);
    let page1 = doc.get_object((4, 0)).unwrap().as_dict().unwrap();
    assert_eq!(page1.get(b"Annots").unwrap().as_array().unwrap().len(), 1);
}

#[test]
fn pdf_second_signature_keeps_first_valid() {
    let once = sign_pdf(&sample_pdf(), signer(), &opts()).unwrap();
    let twice = sign_pdf(&once, signer(), &opts()).unwrap();
    let sigs = verify_pdf(&twice).unwrap();
    assert_eq!(sigs.len(), 2);
    assert!(!sigs[0].covers_whole_file);
    assert!(sigs[1].covers_whole_file);
    let doc = lopdf::Document::load_mem(&twice).unwrap();
    let page1 = doc.get_object((4, 0)).unwrap().as_dict().unwrap();
    assert_eq!(page1.get(b"Annots").unwrap().as_array().unwrap().len(), 2);
}

#[test]
fn pdf_tampering_is_detected() {
    let mut signed = sign_pdf(&sample_pdf(), signer(), &opts()).unwrap();
    let pos = signed.windows(3).position(|w| w == b"595").unwrap();
    signed[pos] = b'6';
    assert!(verify_pdf(&signed).is_err());
}

#[test]
fn pdf_reserve_too_small_is_an_error() {
    let o = SignOptions {
        reserve_hex: 64,
        ..opts()
    };
    assert!(sign_pdf(&sample_pdf(), signer(), &o).is_err());
}

const DOCX: &[u8] = include_bytes!("../../../tests/corpus/doc/phase1-sample.docx");

#[test]
fn ooxml_sign_and_verify() {
    let t = UNIX_EPOCH + Duration::from_secs(1_793_000_000);
    let signed = sign_ooxml(DOCX, signer(), t).unwrap();
    let sigs = verify_ooxml(&signed).unwrap();
    assert_eq!(sigs.len(), 1);
    assert_eq!(sigs[0].part, "/_xmlsignatures/sig1.xml");
    assert_eq!(
        sigs[0].signing_time.as_deref(),
        Some("2026-10-26T07:33:20Z")
    );
    assert!(verify_ooxml(DOCX).unwrap().is_empty());

    // Second signature: both verify (origin rels are not part of the manifest).
    let twice = sign_ooxml(&signed, signer(), t).unwrap();
    assert_eq!(verify_ooxml(&twice).unwrap().len(), 2);
}

#[test]
fn ooxml_tampering_is_detected() {
    let signed = sign_ooxml(DOCX, signer(), UNIX_EPOCH).unwrap();
    let mut pkg = bo_opc::Package::read(&signed, &bo_opc::Limits::default()).unwrap();
    let doc = pkg.part("/word/document.xml").unwrap().data.clone();
    let mut changed = doc.clone();
    changed.extend_from_slice(b"<!-- x -->");
    pkg.put_part("/word/document.xml", changed);
    let err = verify_ooxml(&pkg.write().unwrap()).unwrap_err();
    assert!(err.to_string().contains("/word/document.xml"), "{err}");
}

#[test]
fn loads_pem_key_and_certificate() {
    let (key, cert) = bo_sign::testing::to_pem(signer());
    let s = SoftwareSigner::from_pem(&key, cert.as_bytes()).unwrap();
    let signed = sign_ooxml(DOCX, &s, UNIX_EPOCH).unwrap();
    assert_eq!(verify_ooxml(&signed).unwrap().len(), 1);
    // DER certificate works too; a mismatched key is rejected.
    assert!(SoftwareSigner::from_pem(&key, signer().certificate_der()).is_ok());
    let other = self_signed(&mut rand::thread_rng(), "Khác");
    let (other_key, _) = bo_sign::testing::to_pem(&other);
    assert!(SoftwareSigner::from_pem(&other_key, cert.as_bytes()).is_err());
    assert!(SoftwareSigner::from_pem("garbage", cert.as_bytes()).is_err());
}

// source: ECMA-376 Part 2 §13 (package signatures, §13.2.4.24 relationship transform), W3C XML-DSig 1.1,
// W3C Exclusive C14N 1.0, ETSI TS 101 903 §7.2.2 — fixture signed by lxml + OpenSSL
// (tests/data/foreign/make_foreign_ooxml.py), not by BlueOffice
#[test]
fn ooxml_signatures_of_other_producers_verify() {
    use bo_sign::report::verify_document;
    use bo_sign::trust::TrustStore;
    const FOREIGN: &[u8] = include_bytes!("data/foreign/foreign-signed.docx");
    const CERT: &[u8] = include_bytes!("data/foreign/foreign-cert.der");
    let sigs = verify_ooxml(FOREIGN).unwrap();
    assert_eq!(sigs.len(), 1);
    assert_eq!(sigs[0].certificate_der, CERT);
    assert_eq!(
        sigs[0].signing_time.as_deref(),
        Some("2026-11-08T12:00:00Z")
    );
    // word/styles.xml is outside the signature.
    assert_eq!(sigs[0].unsigned_parts, vec!["/word/styles.xml".to_owned()]);
    let mut store = TrustStore::new();
    store.add_der(CERT).unwrap();
    let r = verify_document(FOREIGN, &store, std::time::SystemTime::now()).unwrap();
    assert!(r.error.is_none(), "{:?}", r.error);
    assert!(r.signatures[0].chain.trusted, "{:?}", r.signatures[0].chain);
    assert!(!r.signatures[0].covers_whole_document);
    // A signed part changed: detected.
    let mut pkg = bo_opc::Package::read(FOREIGN, &bo_opc::Limits::default()).unwrap();
    let doc = pkg.part("/word/document.xml").unwrap().data.clone();
    let changed = String::from_utf8(doc)
        .unwrap()
        .replacen("</w:body>", " </w:body>", 1);
    pkg.add_part(
        "/word/document.xml",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml",
        changed.into_bytes(),
    )
    .unwrap();
    let err = verify_ooxml(&pkg.write().unwrap()).unwrap_err().to_string();
    assert!(err.contains("document.xml"), "{err}");
}

/// A one-page PDF whose form has two empty signature fields: `a.Chữ ký` (a widget of its own
/// under a parent) and `plain`.
fn form_pdf() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 6 0 R] >> >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [5 0 R 6 0 R] >>",
        "<< /T (a) /FT /Sig /Kids [5 0 R] >>",
        "<< /Type /Annot /Subtype /Widget /Parent 4 0 R /T <FEFF0043006800EE> /Rect [10 10 110 60] /P 3 0 R >>",
        "<< /Type /Annot /Subtype /Widget /FT /Sig /T (pl\\(ain) /Rect [10 100 110 160] /P 3 0 R >>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let at = out.len();
    out.extend_from_slice(b"xref\n0 7\n0000000000 65535 f\r\n");
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n\r\n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{at}\n%%EOF\n").as_bytes(),
    );
    out
}

#[test]
fn pdf_signs_an_empty_field_in_place() {
    let look = bo_sign::pdf::VisibleSignature {
        page: 0,
        rect: [10.0, 10.0, 110.0, 60.0],
        content: b"0 0 100 50 re S".to_vec(),
        image: None,
        also: Vec::new(),
    };
    for name in ["a.Ch\u{ee}", "pl(ain"] {
        let o = SignOptions {
            field: Some(name.into()),
            ..opts()
        };
        let signed =
            bo_sign::pdf::sign_pdf_visible(&form_pdf(), signer(), &o, None, &look).unwrap();
        assert!(verify_pdf(&signed).unwrap()[0].covers_whole_file, "{name}");
        let doc = lopdf::Document::load_mem(&signed).unwrap();
        let field = if name == "pl(ain" { 6 } else { 5 };
        let d = doc.get_object((field, 0)).unwrap().as_dict().unwrap();
        assert!(d.has(b"V") && d.has(b"AP"), "{name}: {d:?}");
        // No field was added: still two in the form, two on the page.
        let page = doc.get_object((3, 0)).unwrap().as_dict().unwrap();
        assert_eq!(page.get(b"Annots").unwrap().as_array().unwrap().len(), 2);
        // A signed field cannot be signed again.
        assert!(bo_sign::pdf::sign_pdf_visible(&signed, signer(), &o, None, &look).is_err());
    }
    let none = SignOptions {
        field: Some("other".into()),
        ..opts()
    };
    assert!(sign_pdf(&form_pdf(), signer(), &none).is_err());
}

#[test]
fn pdf_certification_is_the_first_signature() {
    let o = SignOptions {
        certify: Some(2),
        ..opts()
    };
    let signed = sign_pdf(&sample_pdf(), signer(), &o).unwrap();
    let sigs = verify_pdf(&signed).unwrap();
    assert!(sigs[0].certified && sigs[0].covers_whole_file);
    let doc = lopdf::Document::load_mem(&signed).unwrap();
    let perms = doc.catalog().unwrap().get(b"Perms").unwrap();
    let v = perms.as_dict().unwrap().get(b"DocMDP").unwrap();
    let sig = doc.dereference(v).unwrap().1.as_dict().unwrap();
    assert!(sig.has(b"Reference"));
    // Approval signatures may follow, a second certification may not.
    let twice = sign_pdf(&signed, signer(), &opts()).unwrap();
    assert!(!verify_pdf(&twice).unwrap()[1].certified);
    assert!(sign_pdf(&signed, signer(), &o).is_err());
}

#[test]
fn certificate_details_for_people() {
    let der = signer().certificate_der();
    let i = bo_sign::trust::certificate_info(der).unwrap();
    assert!(i.subject.contains("CN=") && i.not_before < i.not_after);
    assert_eq!(i.fingerprint.len(), 32 * 3 - 1);
    assert_ne!(i.serial, "");
    assert!(bo_sign::trust::certificate_info(b"no").is_none());
    let pem = bo_sign::cert_to_pem(der);
    let two = format!("{pem}\n{pem}");
    assert_eq!(
        bo_sign::trust::certificates_in_file(two.as_bytes()).len(),
        2
    );
    assert_eq!(bo_sign::trust::certificates_in_file(der), [der.to_vec()]);
    assert_eq!(bo_sign::trust::certificates_in_file(b"hello").len(), 0);
}

#[test]
fn pdf_locks_the_document_and_shows_the_signature_on_more_pages() {
    let look = bo_sign::pdf::VisibleSignature {
        page: 0,
        rect: [10.0, 10.0, 110.0, 60.0],
        content: b"0 0 100 50 re S".to_vec(),
        image: None,
        also: vec![
            (0, [10.0, 10.0, 110.0, 60.0]),
            (1, [20.0, 10.0, 120.0, 60.0]),
        ],
    };
    let o = SignOptions {
        lock: true,
        ..opts()
    };
    let signed = bo_sign::pdf::sign_pdf_visible(&sample_pdf(), signer(), &o, None, &look).unwrap();
    let sigs = verify_pdf(&signed).unwrap();
    assert!(sigs.len() == 1 && sigs[0].covers_whole_file && !sigs[0].certified);
    let doc = lopdf::Document::load_mem(&signed).unwrap();
    let annots = |page: u32| -> Vec<lopdf::Dictionary> {
        let page = doc.get_object((page, 0)).unwrap().as_dict().unwrap();
        let list = page.get(b"Annots").unwrap().as_array().unwrap();
        list.iter()
            .map(|a| doc.dereference(a).unwrap().1.as_dict().unwrap().clone())
            .collect()
    };
    let (first, second) = (annots(4), annots(5));
    assert_eq!((first.len(), second.len()), (1, 1), "each page once");
    let kind = |d: &lopdf::Dictionary| d.get(b"Subtype").unwrap().as_name().unwrap().to_vec();
    assert_eq!(kind(&first[0]), b"Widget");
    assert_eq!(kind(&second[0]), b"Stamp");
    assert!(second[0].has(b"AP") && !second[0].has(b"V"));
    // Table 236 and §12.8.2.4.
    let get =
        |d: &lopdf::Dictionary, k: &[u8]| doc.dereference(d.get(k).unwrap()).unwrap().1.clone();
    let lock = get(&first[0], b"Lock");
    let lock = lock.as_dict().unwrap();
    assert_eq!(lock.get(b"P").unwrap().as_i64().unwrap(), 1);
    let v = get(&first[0], b"V");
    let refs = v.as_dict().unwrap().get(b"Reference").unwrap();
    let r = refs.as_array().unwrap()[0].as_dict().unwrap();
    let method = r.get(b"TransformMethod").unwrap().as_name().unwrap();
    assert_eq!(method, b"FieldMDP");
    // An empty field of the document takes the lock too.
    let o = SignOptions {
        lock: true,
        field: Some("pl(ain".into()),
        ..opts()
    };
    let signed = sign_pdf(&form_pdf(), signer(), &o).unwrap();
    let doc = lopdf::Document::load_mem(&signed).unwrap();
    let field = doc.get_object((6, 0)).unwrap().as_dict().unwrap();
    assert!(field.has(b"Lock") && field.has(b"V"));
}
