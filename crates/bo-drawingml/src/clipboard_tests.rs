#![allow(clippy::unwrap_used)]

use super::*;

fn corpus(name: &str) -> Package {
    let path = format!(
        "{}/../../tests/corpus/doc/{name}.docx",
        env!("CARGO_MANIFEST_DIR")
    );
    Package::read(&std::fs::read(path).unwrap(), &Limits::default()).unwrap()
}

fn text(f: &File) -> String {
    String::from_utf8(f.data.clone()).unwrap()
}

fn chart_of(pkg: &Package, edit: &dyn Fn(String) -> String) -> Option<Object> {
    let from = Source {
        bytes: &|n| {
            let b = pkg.part(n)?.data.clone();
            Some(if n.ends_with("chart1.xml") {
                edit(String::from_utf8(b).unwrap()).into_bytes()
            } else {
                b
            })
        },
        rels: &|n| pkg.relationships(n).unwrap_or_default(),
    };
    let mut o = Object::chart("/word/charts/chart1.xml", &from)?;
    (o.width, o.height) = (5_080_000, 2_794_000);
    Some(o)
}

fn book(o: &Object) -> Option<Package> {
    let f = o.files.iter().find(|f| f.0.ends_with(".xlsx"))?.1;
    Some(Package::read(&f.data, &Limits::default()).unwrap())
}

#[test]
fn a_chart_goes_and_comes_back_with_the_cells_it_shows() {
    let pkg = corpus("r13-23-bieu-do");
    let o = chart_of(&pkg, &|x| x).unwrap();
    let cells = book(&o).unwrap();
    let names: Vec<&str> = cells.parts().iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names.len(), 6, "{names:?}");
    let theme = pkg.part("/word/theme/theme1.xml").unwrap();
    let bytes = o.package(Some(&theme.data), &[]).unwrap();
    let back = read(&bytes);
    assert_eq!(back.len(), 1);
    let b = &back[0];
    assert_eq!(
        (b.kind, b.width, b.height),
        (Kind::Chart, 5_080_000, 2_794_000)
    );
    assert_eq!(b.files.len(), o.files.len());
    assert_eq!(
        text(&b.files[&b.parts[0]]),
        text(&o.files[&o.parts[0]]),
        "the chart is the same"
    );
    let theme = Package::read(&bytes, &LIMITS).unwrap();
    let theme = String::from_utf8(theme.part(THEME).unwrap().data.clone()).unwrap();
    assert!(theme.contains("<a:clipboardTheme") && theme.contains("bg1=\"lt1\""));
}

#[test]
fn a_diagram_goes_and_comes_back_with_its_five_parts() {
    let pkg = corpus("r13-22-smartart");
    let from = Source {
        bytes: &|n| Some(pkg.part(n)?.data.clone()),
        rels: &|n| pkg.relationships(n).unwrap_or_default(),
    };
    let n = (1..9)
        .find(|n| pkg.part(&format!("/word/diagrams/data{n}.xml")).is_some())
        .unwrap();
    let parts = ["data", "layout", "quickStyle", "colors", "drawing"]
        .map(|k| format!("/word/diagrams/{k}{n}.xml"));
    let mut o = Object::diagram(&parts, &from).unwrap();
    (o.width, o.height) = (5_080_000, 2_548_255);
    o.description = "a <diagram>".into();
    let back = read(&o.package(None, &[]).unwrap());
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].parts.len(), 5);
    assert_eq!(back[0].description, "a <diagram>");
    for (a, b) in o.parts.iter().zip(&back[0].parts).skip(1) {
        assert_eq!(text(&o.files[a]), text(&back[0].files[b]));
    }
}

/// Nothing leaves with a chart that it does not show.
#[test]
fn only_what_a_chart_shows_leaves() {
    let pkg = corpus("r13-23-bieu-do");
    let all = |o: &Object| {
        let mut s = String::new();
        for f in o.files.values() {
            s.push_str(&String::from_utf8_lossy(&f.data));
            for r in &f.rels {
                s.push_str(&r.target);
            }
        }
        for p in book(o).iter().flat_map(Package::parts) {
            s.push_str(&String::from_utf8_lossy(&p.data));
        }
        s
    };
    let o = chart_of(&pkg, &|x| {
        let x = x.replace("<c:chart>", "<c:pivotSource><c:name>[C:\\Users\\someone\\secret.xlsx]S!P</c:name><c:fmtId val=\"0\"/></c:pivotSource><c:chart>");
        let x = x.replace("<c:plotVisOnly", "<c:extLst><c:ext uri=\"u\" xmlns:c15=\"c15\"><c15:filteredBarSeries>secret</c15:filteredBarSeries></c:ext></c:extLst><c:plotVisOnly");
        // Every formula names a file.
        x.replace("<c:f>", "<c:f>'C:\\Users\\someone\\[secret.xlsx]Data'!")
            .replace("Data'!Sheet1!", "Data'!")
    })
    .unwrap();
    let s = all(&o);
    for bad in ["secret", "someone", "Users", "docProps", "creator"] {
        assert!(!s.contains(bad), "{bad}");
    }
    assert!(s.contains("&apos;Data&apos;!$"));
    // A formula that cannot be read: the chart is no package, only a picture.
    assert_eq!(
        chart_of(&pkg, &|x| x.replace("<c:f>", "<c:f>secret.xlsx!Name ")),
        None
    );
}

#[test]
fn formulas_and_their_cells() {
    let one = |f: &str| areas(f).map(|a| formula(&a));
    assert_eq!(one("Sheet1!$A$1:$B$3").unwrap(), "'Sheet1'!$A$1:$B$3");
    assert_eq!(one("'It''s, here'!B2").unwrap(), "'It''s, here'!$B$2");
    assert_eq!(
        one("('[1]A b'!$A$1,Sheet2!$AA$10)").unwrap(),
        "('A b'!$A$1,'Sheet2'!$AA$10)"
    );
    for bad in [
        "Name",
        "Book.xlsx!Name",
        "Sheet1!Name",
        "Sheet1!$A$0",
        "[x]!$A$1",
        "Sheet1!$ZZZ$1",
    ] {
        assert_eq!(one(bad), None, "{bad}");
    }
    let a = areas("(S!$A$1:$B$2,T!$C$5)").unwrap();
    assert_eq!(place(&a, 1, None), Some(("S", (0, 1))));
    assert_eq!(place(&a, 4, None), Some(("T", (4, 2))));
    assert_eq!(place(&a, 5, None), None);
    // Two levels beside each other.
    let a = areas("S!$A$2:$B$9").unwrap();
    assert_eq!(place(&a, 3, Some(1)), Some(("S", (4, 1))));
}

#[test]
fn a_damaged_or_hostile_package_gives_nothing() {
    let pkg = corpus("r13-23-bieu-do");
    let good = chart_of(&pkg, &|x| x).unwrap().package(None, &[]).unwrap();
    assert_eq!(read(&good).len(), 1);
    for n in (0..good.len()).step_by(97) {
        let _ = read(&good[..n]);
        let mut bad = good.clone();
        bad[n] ^= 0x55;
        let _ = read(&bad);
    }
    let with = |f: &dyn Fn(&mut Package)| {
        let mut p = Package::read(&good, &LIMITS).unwrap();
        f(&mut p);
        read(&p.write().unwrap())
    };
    // Too many parts, one that is too well packed, one that is missing.
    assert_eq!(
        with(&|p| (0..LIMITS.max_entries).for_each(|n| p.put_part(&format!("/x{n}"), vec![1]))),
        []
    );
    assert_eq!(with(&|p| p.put_part("/zeros.bin", vec![0; 8 << 20])), []);
    assert_eq!(
        with(&|p| drop(p.remove_part("/clipboard/charts/chart1.xml"))),
        []
    );
    // What is outside is not named afterwards; a picture that is only linked is not there.
    let link = |p: &mut Package, body: &str| {
        let name = "/clipboard/charts/chart1.xml";
        let mut rels = p.relationships(name).unwrap();
        rels.push(Relationship {
            id: "rIdOut".into(),
            rel_type: format!("{NS_R}/image"),
            target: "file://server/share/x.png".into(),
            mode: TargetMode::External,
        });
        p.set_relationships(name, &rels);
        let x = String::from_utf8(p.part(name).unwrap().data.clone()).unwrap();
        let x = x.replace("</c:chartSpace>", &format!("{body}</c:chartSpace>"));
        p.put_part(name, x.into_bytes());
    };
    let blip = |a: &str| format!("<a:blip xmlns:r=\"{NS_R}\" {a}/>");
    assert_eq!(with(&|p| link(p, &blip("r:link=\"rIdOut\""))), []);
    let click = blip("r:id=\"rIdOut\"").replace("a:blip", "a:hlinkClick");
    let got = with(&|p| link(p, &click));
    assert_eq!(got.len(), 1);
    let rels = got[0].files.values().flat_map(|f| &f.rels);
    assert!(rels.into_iter().all(|r| r.mode == TargetMode::Internal));
    assert!(!text(&got[0].files[&got[0].parts[0]]).contains("rIdOut"));
}
