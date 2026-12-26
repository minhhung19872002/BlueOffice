//! Every extended chart part ([MS-ODRAWXML] 2.24 `cx:chartSpace`) of a saved file has its style
//! and its colour part (2.3 `cs:chartStyle` / `cs:colorStyle`): without them the reference
//! presentation program does not open the file. Files made without them are repaired by opening
//! and saving. `BO_KEEP_CHARTEX=<dir>` keeps the files for a check in the reference programs.
// Tests may unwrap: a panic is a test failure.
#![allow(clippy::unwrap_used)]

use bo_engine::{sheet::SheetEngine, Engine};
use bo_opc::chart_style::{CT_COLORS, CT_STYLE, REL_COLORS, REL_STYLE};
use bo_opc::{rels_part_name, resolve_target, Limits, Package};
use serde_json::{json, Value};

const MAP: &str = "regionMap";

/// The extended types; maps are made in workbooks only.
const KINDS: [&str; 8] = [
    "waterfall",
    "treemap",
    "sunburst",
    "histogram",
    "pareto",
    "boxWhisker",
    "funnel",
    MAP,
];

fn keep(name: &str, bytes: &[u8]) {
    if let Ok(dir) = std::env::var("BO_KEEP_CHARTEX") {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(std::path::Path::new(&dir).join(name), bytes).unwrap();
    }
}

fn read(bytes: &[u8]) -> Package {
    Package::read(bytes, &Limits::default()).unwrap()
}

fn charts(p: &Package) -> Vec<String> {
    let ct = p.content_types().unwrap();
    p.parts()
        .iter()
        .filter(|x| ct.get(&x.name) == Some(bo_model::chart_part::CT_CHARTEX))
        .map(|x| x.name.clone())
        .collect()
}

/// Every extended chart of the file is complete; returns how many there are.
fn complete(bytes: &[u8]) -> usize {
    let p = read(bytes);
    let ct = p.content_types().unwrap();
    let found = charts(&p);
    for chart in &found {
        let rels = p.relationships(chart).unwrap();
        for (rel, content, root) in [
            (REL_STYLE, CT_STYLE, "<cs:chartStyle"),
            (REL_COLORS, CT_COLORS, "<cs:colorStyle"),
        ] {
            let of: Vec<_> = rels.iter().filter(|r| r.rel_type == rel).collect();
            assert_eq!(of.len(), 1, "{chart}: {rel}");
            let name = resolve_target(chart, &of[0].target);
            assert_eq!(ct.get(&name), Some(content), "{name}");
            let xml = String::from_utf8_lossy(&p.part(&name).unwrap().data).into_owned();
            assert!(xml.contains(root), "{xml}");
        }
    }
    for chart in &found {
        let xml = String::from_utf8_lossy(&p.part(chart).unwrap().data).into_owned();
        // Numbers of these elements belong in `val`.
        for name in ["axisId", "binCount", "binSize"] {
            assert!(!xml.contains(&format!("<cx:{name}>")), "{xml}");
        }
        // The positions of a map's colour scale have names of their own.
        assert!(!xml.contains("<cx:min>"), "{xml}");
        assert_eq!(
            xml.contains("<cx:valueColorPositions"),
            xml.contains("<cx:minPosition>"),
            "{xml}"
        );
    }
    found.len()
}

/// The file as it was written before: no style and colour parts.
fn stripped(bytes: &[u8]) -> Vec<u8> {
    let mut p = read(bytes);
    let mut ct = p.content_types().unwrap();
    for chart in charts(&p) {
        let (gone, rest): (Vec<_>, Vec<_>) = p
            .relationships(&chart)
            .unwrap()
            .into_iter()
            .partition(|r| r.rel_type == REL_STYLE || r.rel_type == REL_COLORS);
        assert_eq!(gone.len(), 2);
        for r in gone {
            let name = resolve_target(&chart, &r.target);
            p.remove_part(&name);
            ct.overrides.retain(|(n, _)| *n != name);
        }
        // Numbers used to be written as text.
        let xml = String::from_utf8(p.part(&chart).unwrap().data.clone()).unwrap();
        let old = ["0", "1", "2"].iter().fold(xml, |x, n| {
            x.replace(
                &format!("<cx:axisId val=\"{n}\"/>"),
                &format!("<cx:axisId>{n}</cx:axisId>"),
            )
        });
        let old = old.replace("cx:minPosition>", "cx:min>");
        let old = old.replace("cx:maxPosition>", "cx:max>");
        p.put_part(&chart, old.into_bytes());
        if rest.is_empty() {
            p.remove_part(&rels_part_name(&chart));
        } else {
            p.set_relationships(&chart, &rest);
        }
    }
    p.set_content_types(&ct);
    p.write().unwrap()
}

fn data() -> Value {
    json!({
        "categories": ["Việt Nam", "Pháp", "Đức", "Ý"],
        "series": [{"name": "A", "values": [100, 60, 45, 12]}],
    })
}

/// The parts of a file by name.
fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<_> = read(bytes)
        .parts()
        .iter()
        .map(|p| (p.name.clone(), p.data.clone()))
        .collect();
    v.sort();
    v
}

#[test]
fn charts_of_a_deck() {
    let deck = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/corpus/slide/slide-text-bullets.pptx"
    ))
    .unwrap();
    for kind in KINDS.into_iter().filter(|k| *k != MAP) {
        let mut e = Engine::with_bundled_fonts();
        e.open(&deck, "a.pptx").unwrap();
        e.slide_command_json(
            &json!({"cmd": "insertChart", "kind": kind, "title": kind, "data": data()}).to_string(),
        )
        .unwrap();
        let bytes = e.save_pptx().unwrap();
        assert_eq!(complete(&bytes), 1, "{kind}");
        // Charts that colour their points themselves have no colour on the series.
        let part = read(&bytes);
        let xml = String::from_utf8(part.part(&charts(&part)[0]).unwrap().data.clone()).unwrap();
        let series = xml.split("<cx:series").nth(1).unwrap();
        let series = series.split("</cx:series>").next().unwrap();
        assert_eq!(
            series.contains("<cx:spPr>"),
            !["waterfall", "treemap", "sunburst"].contains(&kind),
            "{kind}: {series}"
        );
        keep(&format!("{kind}.pptx"), &bytes);
        // An old file: opened and saved, nothing edited.
        let old = stripped(&bytes);
        keep(&format!("{kind}-old.pptx"), &old);
        let mut e = Engine::with_bundled_fonts();
        e.open(&old, "a.pptx").unwrap();
        let again = e.save_pptx().unwrap();
        assert_eq!(complete(&again), 1, "{kind}");
        keep(&format!("{kind}-repaired.pptx"), &again);
    }
}

#[test]
fn charts_of_a_document() {
    for kind in KINDS.into_iter().filter(|k| *k != MAP) {
        let mut e = Engine::with_bundled_fonts();
        e.open("Biểu đồ".as_bytes(), "new.txt").unwrap();
        let r = e
            .command_json(
                &json!({"cmd": "insertChart", "kind": kind, "title": kind, "data": data()})
                    .to_string(),
            )
            .unwrap();
        let r: Value = serde_json::from_str(&r).unwrap();
        assert!(r["error"].is_null(), "{kind}: {r}");
        let bytes = e.save_docx().unwrap();
        assert_eq!(complete(&bytes), 1, "{kind}");
        keep(&format!("{kind}.docx"), &bytes);
        let old = stripped(&bytes);
        keep(&format!("{kind}-old.docx"), &old);
        let mut e = Engine::with_bundled_fonts();
        e.open(&old, "a.docx").unwrap();
        let again = e.save_docx().unwrap();
        assert_eq!(complete(&again), 1, "{kind}");
        keep(&format!("{kind}-repaired.docx"), &again);
    }
}

#[test]
fn charts_of_a_workbook() {
    for kind in KINDS {
        let mut e = SheetEngine::with_bundled_fonts();
        e.new_workbook("Book1.xlsx").unwrap();
        for (r, row) in [
            ["Nước", "A"],
            ["Việt Nam", "100"],
            ["Pháp", "60"],
            ["Đức", "45"],
            ["Ý", "12"],
        ]
        .iter()
        .enumerate()
        {
            for (c, v) in row.iter().enumerate() {
                e.set_input(0, r as u32, c as u32, v).unwrap();
            }
        }
        e.exec_json(
            &json!({"cmd": "insertChart", "sheet": 0, "kind": kind,
                "range": {"r0": 0, "c0": 0, "r1": 4, "c1": 1}})
            .to_string(),
        )
        .unwrap();
        let bytes = e.save("xlsx", 0).unwrap();
        assert_eq!(complete(&bytes), 1, "{kind}");
        keep(&format!("{kind}.xlsx"), &bytes);
        let old = stripped(&bytes);
        keep(&format!("{kind}-old.xlsx"), &old);
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&old, "a.xlsx").unwrap();
        let again = e.save("xlsx", 0).unwrap();
        assert_eq!(complete(&again), 1, "{kind}");
        keep(&format!("{kind}-repaired.xlsx"), &again);
        // A complete chart stays byte for byte.
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&again, "a.xlsx").unwrap();
        let of = |b: &[u8]| -> Vec<_> {
            let all = parts(b).into_iter();
            all.filter(|(n, _)| n.contains("/charts/")).collect()
        };
        assert_eq!(of(&e.save("xlsx", 0).unwrap()), of(&again), "{kind}");
    }
}

/// A treemap or sunburst whose labels outnumber its values (a damaged file) is drawn, the
/// missing values as nothing.
#[test]
fn a_treemap_with_labels_but_no_values_is_drawn() {
    let bytes = include_bytes!("../../../docs/cloud/2026-12-26-repro/chart-treemap-panic.xlsx");
    let mut e = SheetEngine::new();
    e.open(bytes, "treemap.xlsx").unwrap();
    assert!(e.export_pdf().unwrap().starts_with(b"%PDF"));
}
