//! Every chart type of the Insert Chart windows, each with all the elements it takes (secondary
//! axis, trend lines, error bars, labels, axis titles, data table), as the three apps write it.
//! Office refuses a whole file for one bad chart part, so the files are also opened there by hand:
//! with `BO_CHART_OUT=<dir>` they are kept, one file of all charts per app and one per chart.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::sheet::SheetEngine;
use bo_engine::Engine;
use bo_opc::{Limits, Package};
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

const KINDS: &str =
    "column stackedColumn percentColumn bar stackedBar percentBar line stackedLine \
    percentLine lineMarker stackedLineMarker percentLineMarker area stackedArea percentArea pie \
    explodedPie doughnut pieOfPie barOfPie scatter scatterSmoothMarker scatterSmooth \
    scatterLinesMarker scatterLines bubble radar radarMarker radarFilled stock stockUpDown \
    stockVolume stockVolumeUpDown surface surfaceWireframe3D surface3D column3D clusteredColumn3D \
    stackedColumn3D percentColumn3D cylinder3D cone3D pyramid3D bar3D stackedBar3D percentBar3D \
    line3D area3D stackedArea3D percentArea3D pie3D explodedPie3D combo comboSecondary \
    comboAreaColumn waterfall treemap sunburst histogram pareto boxWhisker funnel";

const DECK: &[u8] = include_bytes!("../../../tests/corpus/slide/slide-text-bullets.pptx");

const ROWS: [[f64; 5]; 5] = [
    [120.0, 44.0, 55.0, 32.0, 48.0],
    [90.0, 48.0, 58.0, 41.0, 52.0],
    [150.0, 52.0, 57.0, 39.0, 42.0],
    [75.0, 42.0, 49.0, 35.0, 46.0],
    [110.0, 46.0, 61.0, 45.0, 59.0],
];

fn keep(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("BO_CHART_OUT") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(PathBuf::from(dir).join(name), bytes).unwrap();
    }
}

fn grid() -> Value {
    json!({
        "categories": ["1", "2", "3", "4", "5"],
        "series": (0..5).map(|s| json!({"name": format!("S{}", s + 1),
            "values": ROWS.map(|r| r[s])})).collect::<Vec<_>>(),
    })
}

/// The elements one by one: a type that has no such element refuses it.
fn patches() -> Vec<(&'static str, Value)> {
    let trend = json!([
        {"kind": "linear", "forward": 0.5, "dispEq": true, "dispR2": true},
        {"kind": "poly", "order": 3, "name": "Bậc 3"},
        {"kind": "movingAvg", "order": 2}, {"kind": "exp"}, {"kind": "log"}, {"kind": "power"}
    ]);
    vec![
        (
            "secondary",
            json!({"series": [{"index": 1, "secondary": true}]}),
        ),
        (
            "trend",
            json!({"series": [{"index": 0, "trendlines": trend}]}),
        ),
        (
            "errors",
            json!({"series": [
            {"index": 0, "errorBars": {"kind": "both", "valueType": "percentage", "value": 5}},
            {"index": 1, "errorBars": {"kind": "plus", "valueType": "stdErr", "noEndCap": true}}]}),
        ),
        (
            "labels",
            json!({"labels": {"value": true, "category": true, "series": true, "separator": "; "}}),
        ),
        (
            "point",
            json!({"series": [{"index": 0, "pointLabels":
            [{"point": 1, "labels": {"value": true, "numFmt": "0.0"}}]}]}),
        ),
        (
            "axes",
            json!({"axes": {"cat": {"title": "X"},
            "val": {"title": "Y", "minorGrid": true, "majorTick": "out"}}}),
        ),
        ("second title", json!({"axes": {"val2": {"title": "Y2"}}})),
        ("table", json!({"dataTable": {"show": true, "keys": true}})),
    ]
}

/// Tries every element; the names of those the chart took.
fn dress(run: &mut dyn FnMut(&Value) -> bool) -> Vec<&'static str> {
    (patches().into_iter())
        .filter(|(_, p)| run(p))
        .map(|p| p.0)
        .collect()
}

/// How many chart types took an element.
fn takers(all: &[(String, Vec<&'static str>)], what: &str) -> usize {
    all.iter().filter(|k| k.1.contains(&what)).count()
}

/// Every chart is there, and the parts have what Office does not do without.
fn check(bytes: &[u8], charts: usize) {
    let p = Package::read(bytes, &Limits::default()).unwrap();
    let mut n = 0;
    for part in p.parts().iter().filter(|p| p.name.ends_with(".xml")) {
        let xml = String::from_utf8_lossy(&part.data);
        n += usize::from(xml.contains("<c:chartSpace") || xml.contains("<cx:chartSpace"));
        // ECMA-376 Part 3, §10.2.2: PowerPoint refuses a file for one choice without `Requires`.
        for choice in xml.split("<mc:Choice").skip(1) {
            let tag = choice.split('>').next().unwrap();
            assert!(tag.contains(" Requires=\""), "{}: {tag}", part.name);
        }
        // PowerPoint refuses the default split of a pie of pie when it is written.
        assert!(!xml.contains(r#"splitType val="auto""#), "{}", part.name);
        assert!(
            bo_opc::namespaces::undeclared(&part.data).is_empty(),
            "{}",
            part.name
        );
    }
    assert_eq!(n, charts);
}

/// The same elements for the same types everywhere.
fn agree(all: &[(String, Vec<&'static str>)]) {
    let mut list = String::new();
    for (k, on) in all {
        let _ = writeln!(list, "{k}: {}", on.join(", "));
    }
    keep("elements.txt", list.as_bytes());
    for (what, least) in [
        ("secondary", 15),
        ("trend", 15),
        ("errors", 15),
        ("labels", 50),
        ("table", 15),
    ] {
        assert!(takers(all, what) >= least, "{what}: {list}");
    }
}

fn slide_chart(e: &mut Engine, kind: &str) -> Vec<&'static str> {
    e.slide_command_json(
        &json!({"cmd": "insertChart", "kind": kind, "title": kind, "data": grid()}).to_string(),
    )
    .unwrap();
    dress(&mut |p| {
        let r = e.slide_command_json(&json!({"cmd": "setChart", "elements": p}).to_string());
        r.is_ok_and(|r| serde_json::from_str::<Value>(&r).unwrap()["error"].is_null())
    })
}

#[test]
fn on_slides() {
    let open = || {
        let mut e = Engine::with_bundled_fonts();
        e.open(DECK, "a.pptx").unwrap();
        e
    };
    let mut whole = open();
    let mut all = Vec::new();
    for kind in KINDS.split_whitespace() {
        whole.slide_command_json(r#"{"cmd":"addSlide"}"#).unwrap();
        all.push((kind.to_owned(), slide_chart(&mut whole, kind)));
        let mut one = open();
        slide_chart(&mut one, kind);
        let bytes = one.save_pptx().unwrap();
        check(&bytes, 1);
        keep(&format!("{kind}.pptx"), &bytes);
    }
    let bytes = whole.save_pptx().unwrap();
    check(&bytes, all.len());
    keep("all.pptx", &bytes);
    agree(&all);
}

fn doc_chart(e: &mut Engine, kind: &str) -> Vec<&'static str> {
    let mut run = |v: &Value| {
        let r = e.command_json(&v.to_string());
        r.is_ok_and(|r| serde_json::from_str::<Value>(&r).unwrap()["error"].is_null())
    };
    assert!(
        run(&json!({"cmd": "insertChart", "kind": kind, "title": kind, "data": grid()})),
        "{kind}"
    );
    dress(&mut |p| run(&json!({"cmd": "setChart", "elements": p})))
}

#[test]
fn in_a_document() {
    let kinds: Vec<&str> = KINDS.split_whitespace().collect();
    let mut whole = Engine::with_bundled_fonts();
    whole
        .open("\n".repeat(kinds.len()).as_bytes(), "new.txt")
        .unwrap();
    let mut all = Vec::new();
    for (i, kind) in kinds.iter().enumerate() {
        let at = json!({"p": i, "o": 0});
        whole
            .command_json(
                &json!({"cmd": "setSelection", "selection": {"anchor": at, "focus": at}})
                    .to_string(),
            )
            .unwrap();
        all.push(((*kind).to_owned(), doc_chart(&mut whole, kind)));
        let mut one = Engine::with_bundled_fonts();
        one.open(b"Chart", "new.txt").unwrap();
        doc_chart(&mut one, kind);
        let bytes = one.save_docx().unwrap();
        check(&bytes, 1);
        keep(&format!("{kind}.docx"), &bytes);
    }
    let bytes = whole.save_docx().unwrap();
    check(&bytes, all.len());
    keep("all.docx", &bytes);
    agree(&all);
}

fn workbook() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("Book1.xlsx").unwrap();
    for c in 0..5 {
        e.set_input(0, 0, c + 1, &format!("S{}", c + 1)).unwrap();
    }
    for (r, row) in (1..).zip(ROWS) {
        e.set_input(0, r, 0, &r.to_string()).unwrap();
        for (c, v) in (1..).zip(row) {
            e.set_input(0, r, c, &v.to_string()).unwrap();
        }
    }
    e
}

fn sheet_chart(e: &mut SheetEngine, kind: &str, index: usize) -> Vec<&'static str> {
    e.exec_json(
        &json!({"cmd": "insertChart", "sheet": 0, "kind": kind,
            "range": {"r0": 0, "c0": 0, "r1": 5, "c1": 5}})
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        e.workbook().unwrap().sheets[0].charts.len(),
        index + 1,
        "{kind}"
    );
    dress(&mut |p| {
        let v = json!({"cmd": "chartDesign", "sheet": 0, "index": index, "elements": p});
        e.exec_json(&v.to_string())
            .is_ok_and(|r| serde_json::from_str::<Value>(&r).unwrap()["error"].is_null())
    })
}

#[test]
fn in_a_workbook() {
    let mut whole = workbook();
    let mut all = Vec::new();
    for (i, kind) in KINDS.split_whitespace().enumerate() {
        all.push((kind.to_owned(), sheet_chart(&mut whole, kind, i)));
        let mut one = workbook();
        sheet_chart(&mut one, kind, 0);
        let bytes = one.save("xlsx", 0).unwrap();
        check(&bytes, 1);
        keep(&format!("{kind}.xlsx"), &bytes);
    }
    let bytes = whole.save("xlsx", 0).unwrap();
    check(&bytes, all.len());
    keep("all.xlsx", &bytes);
    agree(&all);
}

/// The file with the style choice of its chart as Excel saves that of a combined chart, zipped
/// here since `Package::write` mends it.
fn harmed(bytes: &[u8]) -> Vec<u8> {
    const BAD: &str = r#"<mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><mc:Choice c14="c14" xmlns:c14="http://schemas.microsoft.com/office/drawing/2007/8/2/chart"><c14:style val="102"/></mc:Choice><mc:Fallback><c:style val="2"/></mc:Fallback></mc:AlternateContent>"#;
    let p = Package::read(bytes, &Limits::default()).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut n = 0;
    for part in p.parts() {
        out.start_file(
            part.name.trim_start_matches('/'),
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        let xml = String::from_utf8_lossy(&part.data);
        if xml.contains("<c:chartSpace") {
            let at = xml.find("<c:roundedCorners").unwrap();
            let at = at + xml[at..].find("/>").unwrap() + 2;
            let old = xml[at..].find("<c:chart>").unwrap() + at;
            out.write_all([&xml[..at], BAD, &xml[old..]].concat().as_bytes())
                .unwrap();
            n += 1;
        } else {
            out.write_all(&part.data).unwrap();
        }
    }
    assert_eq!(n, 1);
    out.finish().unwrap().into_inner()
}

/// Excel saves that choice as `<mc:Choice c14="c14">` and opens it again; PowerPoint calls a
/// presentation with it corrupt. The part is mended on saving, also when nothing was edited.
#[test]
fn a_choice_as_excel_saves_it() {
    let mut e = Engine::with_bundled_fonts();
    e.open(DECK, "a.pptx").unwrap();
    slide_chart(&mut e, "combo");
    let bad = harmed(&e.save_pptx().unwrap());
    keep("excel-choice-bad.pptx", &bad);
    let mut e = Engine::with_bundled_fonts();
    e.open(&bad, "a.pptx").unwrap();
    let mended = e.save_pptx().unwrap();
    check(&mended, 1);
    keep("excel-choice.pptx", &mended);

    let mut e = Engine::with_bundled_fonts();
    e.open(b"Chart", "new.txt").unwrap();
    doc_chart(&mut e, "combo");
    let bad = harmed(&e.save_docx().unwrap());
    keep("excel-choice-bad.docx", &bad);
    let mut e = Engine::with_bundled_fonts();
    e.open(&bad, "a.docx").unwrap();
    let mended = e.save_docx().unwrap();
    check(&mended, 1);
    keep("excel-choice.docx", &mended);

    let mut e = workbook();
    sheet_chart(&mut e, "combo", 0);
    let bad = harmed(&e.save("xlsx", 0).unwrap());
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&bad, "a.xlsx").unwrap();
    let mended = e.save("xlsx", 0).unwrap();
    check(&mended, 1);
    keep("excel-choice.xlsx", &mended);
}
