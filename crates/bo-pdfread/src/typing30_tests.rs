use super::*;
use std::fmt::Write as _;

fn form(extra: &str) -> PdfDocument {
    let mut f = String::from("%PDF-1.7\n");
    let mut at = Vec::new();
    for (i, o) in [
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 10 Tf 0 g) >> >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Annots [4 0 R] >>".to_owned(),
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /P 3 0 R /Rect [10 200 110 220] /DA (/Helv 10 Tf 0 g) {extra} >>"),
    ]
    .iter()
    .enumerate()
    {
        at.push(f.len());
        let _ = write!(f, "{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let start = f.len();
    let _ = write!(f, "xref\n0 5\n0000000000 65535 f \n");
    for a in at {
        let _ = writeln!(f, "{a:010} 00000 n ");
    }
    let _ = write!(
        f,
        "trailer << /Root 1 0 R /Size 5 >>\nstartxref\n{start}\n%%EOF\n"
    );
    PdfDocument::open(f.into_bytes(), crate::standard_fonts()).expect("opens")
}

fn laid(d: &PdfDocument, text: &str) -> Typed {
    let f = d.form_fields().remove(0);
    d.field_typing(&f, text).expect("a text field")
}

#[test]
fn a_line_starts_where_its_appearance_does() {
    let d = form("");
    let t = laid(&d, "Name");
    assert_eq!((t.lines.len(), t.lines[0].stops.len()), (1, 5));
    assert!((t.size - 10.0).abs() < 0.01);
    // Capitals (0.7 em) in the middle of the 20 pt box: the baseline 13.5 pt down.
    assert!((t.lines[0].base - 13.5).abs() < 0.01, "{t:?}");
    let right = laid(&form("/Q 2"), "Name");
    let end = right.lines[0].stops[4];
    assert!((98.0..=100.0).contains(&end), "{end}");
}

#[test]
fn lines_wrap_and_keep_every_character() {
    let d = form("/Ff 4096");
    let text = "one two three four five six seven\neight";
    let t = laid(&d, text);
    assert!(t.lines.len() > 2, "{t:?}");
    let all: Vec<char> = text.chars().collect();
    for l in &t.lines {
        let n = l.text.chars().count();
        assert_eq!(l.text, all[l.start..l.start + n].iter().collect::<String>());
        assert_eq!(l.stops.len(), n + 1);
    }
    assert_eq!(t.lines.last().map(|l| l.text.as_str()), Some("eight"));
}

#[test]
fn combs_passwords_and_limits() {
    let d = form("/Ff 16777216 /MaxLen 5");
    let t = laid(&d, "123");
    assert!(t.comb);
    assert!((t.lines[0].stops[1] - t.lines[0].stops[0] - 20.0).abs() < 0.01);
    assert_eq!(d.field_limit(&d.form_fields()[0]), Some(5));
    assert_eq!(laid(&form("/Ff 8192"), "abc").lines[0].text, "***");
}
