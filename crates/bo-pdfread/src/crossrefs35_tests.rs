use super::*;
use crate::standard_fonts;
use crate::tests::build_pdf;
use crate::Pressed;

fn look() -> FieldProps {
    FieldProps {
        fill_color: Some([0.6, 0.3, 0.0]),
        text_color: [1.0; 3],
        ..FieldProps::default()
    }
}

fn open(form: &str, more: &[&str]) -> PdfDocument {
    let cat = format!("<< /Type /Catalog /Pages 2 0 R {form} >>");
    let page =
        |annots: &str| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] {annots} >>");
    let kids = if more.is_empty() {
        ""
    } else {
        "/Annots [6 0 R 7 0 R]"
    };
    let (first, second) = (page(kids), page(""));
    let mut objects = vec![
        cat.as_str(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        &first,
        &second,
    ];
    objects.extend(more);
    PdfDocument::open(build_pdf(&objects), standard_fonts()).expect("opens")
}

fn places(g: &RefGroup) -> Vec<(usize, f32, f32)> {
    g.marks
        .iter()
        .map(|m| (m.page, m.rect[0], m.rect[1]))
        .collect()
}

fn leads(d: &mut PdfDocument, g: &RefGroup) -> Vec<Pressed> {
    g.marks.iter().filter_map(|m| d.press_button(m)).collect()
}

#[test]
fn marks_lead_to_each_other_and_stay_joined() {
    let mut d = open("", &[]);
    assert_eq!(d.free_ref_label(), "R-01");
    let at = [(0, [20.0, 30.0]), (1, [40.0, 200.0]), (0, [60.0, 300.0])];
    assert_eq!(d.add_ref_group("", &at, &look()), Ok("R-01".to_owned()));
    let g = d.ref_groups();
    assert_eq!(g.len(), 1);
    assert_eq!(
        places(&g[0]),
        [(0, 20.0, 30.0), (1, 40.0, 200.0), (0, 60.0, 300.0)]
    );
    let p = d.field_props(&g[0].marks[1]);
    assert_eq!((p.caption.as_str(), p.text_color), ("R-01", [1.0; 3]));
    let page = |p, t| Pressed::Page(p, Some(t));
    assert_eq!(
        leads(&mut d, &g[0]),
        [page(1, 200.0), page(0, 300.0), page(0, 30.0)]
    );
    // A moved mark is found by the one before it.
    let m = g[0].marks[1].clone();
    let r = d.field_rect(&m);
    let down = [r[0], r[1] - 50.0, r[2], r[3] - 50.0];
    d.set_field_rects(&[(m, down)]).expect("moves");
    let g = d.ref_groups();
    assert_eq!(leads(&mut d, &g[0])[0], page(1, 250.0));
    // A deleted one is passed by.
    d.delete_fields(&g[0].marks[1..2]).expect("goes");
    let g = d.ref_groups();
    assert_eq!(leads(&mut d, &g[0]), [page(0, 300.0), page(0, 30.0)]);
    d.delete_fields(&g[0].marks).expect("goes");
    assert!(d.ref_groups().is_empty() && !d.has_fields());
    // Each was one step.
    for left in [2, 3, 3, 0] {
        assert!(d.undo());
        assert_eq!(d.ref_groups().first().map_or(0, |g| g.marks.len()), left);
    }
}

#[test]
fn labels_are_free_and_can_change() {
    let mut d = open("", &[]);
    let at = [(0, [20.0, 30.0]), (1, [20.0, 30.0])];
    assert_eq!(
        d.add_ref_group("Mục 1.2", &at, &look()),
        Ok("Mục 1_2".to_owned())
    );
    assert_eq!(
        d.add_ref_group("Mục 1.2", &at, &look()),
        Ok("Mục 1_2-2".to_owned())
    );
    let g = d.ref_groups();
    assert_eq!(
        d.rename_ref_group(&g[1], "Hoá đơn"),
        Ok("Hoá đơn".to_owned())
    );
    let g = d.ref_groups();
    assert_eq!(g[1].label, "Hoá đơn");
    assert_eq!(d.field_props(&g[1].marks[1]).caption, "Hoá đơn");
    assert!(d.add_ref_group("x", &[(9, [0.0, 0.0])], &look()).is_err());
    assert!(d.add_ref_group("x", &[], &look()).is_err());
}

#[test]
fn rings_of_other_applications_are_found_and_plain_buttons_are_not() {
    // Page numbers instead of page references, as some applications write them.
    let mark = |y: u32, to: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (k) /Parent 5 0 R \
             /Rect [20 {} 52 {y}] /A << /S /GoTo /D [0 /XYZ 20 {to} 1.1] >> >>",
            y - 14
        )
    };
    let form = "/AcroForm << /Fields [5 0 R] >>";
    let up = "<< /T (R-01) /Kids [6 0 R 7 0 R] >>";
    let mut d = open(form, &[up, &mark(300, 100), &mark(100, 300)]);
    let g = d.ref_groups();
    assert_eq!((g.len(), g[0].label.as_str()), (1, "R-01"));
    assert_eq!(leads(&mut d, &g[0])[0], Pressed::Page(0, Some(300.0)));
    let d = open(form, &[up, &mark(300, 200), &mark(100, 300)]);
    assert_eq!(d.ref_groups().len(), 0);
}
