//! What the desktop spreadsheet asks of a file beyond the schema. Each rule was found by opening
//! files that differ in one place; a file that breaks one is shown to the user as damaged. Every
//! feature is made with the commands of the UI, saved, and the part in question looked at; the
//! files in `old_bluesheet/` were saved by BlueSheet before 2026-12-25, break the rules and are
//! put right by opening and saving.
//!
//! `BO_WRITE_SAMPLES=<folder>` also writes the files, to be opened in the desktop spreadsheet.
#![allow(clippy::unwrap_used)]

use base64::Engine as _;
use bo_engine::SheetEngine;
use serde_json::{json, Value};
use std::io::Read as _;

fn run(e: &mut SheetEngine, cmd: &Value) -> Value {
    serde_json::from_str(&e.exec_json(&cmd.to_string()).unwrap()).unwrap()
}

fn book() -> SheetEngine {
    let mut e = SheetEngine::with_bundled_fonts();
    e.new_workbook("s.xlsx").unwrap();
    let rows = [
        ["Kind", "Date", "North", "South"],
        ["Tea", "2024-01-15", "10", "7"],
        ["Rice", "2024-02-10", "20", "5"],
        ["Tea", "2024-03-05", "40", "9"],
        ["Salt", "2024-04-20", "30", "8"],
    ];
    let cells: Vec<Value> = (rows.iter().enumerate())
        .flat_map(|(r, row)| row.iter().enumerate().map(move |(c, v)| json!([r, c, v])))
        .collect();
    run(
        &mut e,
        &json!({ "cmd": "setInputs", "sheet": 0, "cells": cells }),
    );
    e
}

fn all() -> Value {
    json!({ "r0": 0, "c0": 0, "r1": 4, "c1": 3 })
}

/// The saved file's XML parts, by name.
fn saved(e: &mut SheetEngine, name: &str) -> Vec<(String, String)> {
    let bytes = e.save("xlsx", 0).unwrap();
    if let Ok(dir) = std::env::var("BO_WRITE_SAMPLES") {
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.xlsx")),
            &bytes,
        )
        .unwrap();
    }
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    (0..z.len())
        .map(|i| {
            let mut f = z.by_index(i).unwrap();
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            (
                f.name().unwrap().into_owned(),
                String::from_utf8_lossy(&data).into_owned(),
            )
        })
        .collect()
}

fn part<'a>(parts: &'a [(String, String)], start: &str) -> &'a str {
    let found = parts.iter().find(|(n, _)| n.starts_with(start));
    &found.unwrap_or_else(|| panic!("no part {start}")).1
}

fn old(name: &str) -> Vec<(String, String)> {
    let path = format!(
        "{}/tests/old_bluesheet/{name}.xlsx",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&std::fs::read(path).unwrap(), "old.xlsx").unwrap();
    saved(&mut e, &format!("old-{name}"))
}

/// [MS-XLSX] 2.3.5: the list of table slicer caches has an extension identifier of its own.
#[test]
fn table_slicer_caches() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "createTable", "sheet": 0, "range": all() }),
    );
    run(
        &mut e,
        &json!({ "cmd": "insertSlicer", "sheet": 0, "row": 1, "col": 0 }),
    );
    for parts in [saved(&mut e, "new-slicer"), old("slicer")] {
        let wb = part(&parts, "xl/workbook.xml");
        let ext = wb.split("<ext ").find(|x| x.contains("<x15:slicerCaches"));
        assert!(
            ext.unwrap()
                .contains("{46BE6895-7355-4a93-B00E-2C351335B9C9}"),
            "{wb}"
        );
    }
}

/// §21.2.2.203 surfaceChart: three axes, the third a series axis, seen from above for a contour.
#[test]
fn contour_chart() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "insertChart", "sheet": 0, "range": { "r0": 0, "c0": 2, "r1": 4, "c1": 3 },
            "kind": "surface" }),
    );
    for parts in [saved(&mut e, "new-contour"), old("contour")] {
        let xml = part(&parts, "xl/charts/chart");
        let plot = &xml[xml.find("<c:surface").unwrap()..];
        let plot = &plot[..plot.find("</c:surface").unwrap()];
        assert_eq!(plot.matches("<c:axId").count(), 3, "{xml}");
        assert!(
            xml.contains("<c:serAx>") && xml.contains(r#"<c:rotX val="90"/>"#),
            "{xml}"
        );
    }
}

/// §18.10.1.90 `s@f`: the shared item of a calculated item says so.
#[test]
fn calculated_pivot_item() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "pivotCreate", "sheet": 0, "range": all(), "rows": [0], "values": [{ "field": 2 }] }),
    );
    run(
        &mut e,
        &json!({ "cmd": "pivotCalcItem", "sheet": 1, "index": 0, "field": 0, "name": "Both", "formula": "Tea+Rice" }),
    );
    for parts in [saved(&mut e, "new-calculated-item"), old("calculated-item")] {
        let cache = part(&parts, "xl/pivotCache/pivotCacheDefinition");
        assert!(cache.contains("<calculatedItem"), "{cache}");
        assert!(cache.contains(r#" f="1"/>"#), "{cache}");
    }
}

/// §18.10.1.63 pageField: the items of a filter field end with the default one.
#[test]
fn pivot_filter_field() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "pivotCreate", "sheet": 0, "range": all(), "rows": [1], "filters": [{ "field": 0 }],
            "values": [{ "field": 2 }] }),
    );
    for parts in [saved(&mut e, "new-filter-field"), old("filter-field")] {
        let xml = part(&parts, "xl/pivotTables/pivotTable");
        let mut pages = 0;
        for f in xml.split("<pivotField ").skip(1) {
            let head = &f[..f.find('>').unwrap()];
            if head.contains(r#"axis="axisPage""#) {
                pages += 1;
                let f = &f[..f.find("</pivotField>").unwrap()];
                assert!(f.contains(r#"<item t="default"/></items>"#), "{f}");
            }
        }
        assert!(pages > 0, "{xml}");
    }
}

/// §18.13.12 textPr has its fields, and no query table hangs on a text connection.
#[test]
fn text_query() {
    let mut e = book();
    let csv = "Code;Name\r\nA1;Tea\r\nA2;Rice\r\n";
    let data = base64::engine::general_purpose::STANDARD.encode(csv);
    run(
        &mut e,
        &json!({ "cmd": "querySource", "key": "s.csv", "access": "file",
            "files": [{ "name": "s.csv", "data": data }] }),
    );
    let query = json!({ "name": "Sales", "source": { "kind": "csv", "file": "s.csv" },
        "steps": [{ "op": "promoteHeaders" }] });
    run(
        &mut e,
        &json!({ "cmd": "querySave", "query": query, "load": "newSheet" }),
    );
    for parts in [saved(&mut e, "new-query"), old("query")] {
        let c = part(&parts, "xl/connections.xml");
        assert_eq!(
            c.matches("<textPr").count(),
            c.matches("<textFields").count(),
            "{c}"
        );
        assert!(c.contains("<textFields"), "{c}");
        assert!(!parts.iter().any(|(n, _)| n.contains("queryTable")));
        assert!(!part(&parts, "xl/tables/table").contains("queryTable"));
    }
}

/// [MS-XLSX] styles extensions: formats before the styles, those of timelines in their own list.
#[test]
fn slicer_and_timeline_styles() {
    let mut e = book();
    let fill = json!({ "fill": "#2E75B6" });
    for (name, timeline) in [("Mine", false), ("My time", true)] {
        run(
            &mut e,
            &json!({ "cmd": "createFrameStyle", "sheet": 0, "name": name, "timeline": timeline,
                "header": fill, "selected": fill }),
        );
    }
    for parts in [saved(&mut e, "new-frame-styles"), old("frame-styles")] {
        let xml = part(&parts, "xl/styles.xml");
        let at = |s: &str| xml.find(s).unwrap_or_else(|| panic!("no {s} in {xml}"));
        assert!(at("<x14:dxfs") < at("<x14:slicerStyles"));
        assert!(at("<x15:dxfs") < at("<x15:timelineStyles"));
    }
}

/// Part 4, §19.4.2.12 `ClientData`: every comment of the comments part has its note shape.
#[test]
fn comments_have_their_shapes() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "setNote", "sheet": 0, "row": 1, "col": 1, "text": "note", "author": "Lan" }),
    );
    run(
        &mut e,
        &json!({ "cmd": "addComment", "sheet": 0, "row": 2, "col": 2, "text": "thread", "author": "Lan" }),
    );
    for parts in [
        saved(&mut e, "new-comments"),
        old("comments"),
        old("threads"),
    ] {
        let list = part(&parts, "xl/comments").matches("<comment ").count();
        let vml = part(&parts, "xl/drawings/vmlDrawing");
        assert!(list > 0);
        assert_eq!(vml.matches(r#"ObjectType="Note""#).count(), list, "{vml}");
    }
}

/// §18.10.1.73 `createdVersion`: a pivot table older than version 4 loses its slicers and one
/// older than 5 its timelines, without a message.
#[test]
fn pivot_slicer_and_timeline() {
    let mut e = book();
    run(
        &mut e,
        &json!({ "cmd": "pivotCreate", "sheet": 0, "range": all(), "rows": [0], "values": [{ "field": 2 }] }),
    );
    run(
        &mut e,
        &json!({ "cmd": "insertPivotSlicer", "sheet": 1, "pivot": 0, "field": 0 }),
    );
    run(
        &mut e,
        &json!({ "cmd": "insertTimeline", "sheet": 1, "pivot": 0, "field": 1 }),
    );
    for parts in [
        saved(&mut e, "new-pivot-slicer"),
        old("pivot-slicer"),
        old("timeline"),
    ] {
        for (part_name, root) in [
            ("xl/pivotTables/pivotTable", "<pivotTableDefinition"),
            (
                "xl/pivotCache/pivotCacheDefinition",
                "<pivotCacheDefinition",
            ),
        ] {
            let xml = part(&parts, part_name);
            let head = &xml[xml.find(root).unwrap()..];
            let head = &head[..head.find('>').unwrap()];
            assert!(head.contains(r#" createdVersion="6""#), "{head}");
        }
    }
}

fn xml_parts(data: &[u8], start: &str) -> Vec<(String, String)> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).unwrap();
    let mut out = Vec::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).unwrap();
        let name = f.name().unwrap().into_owned();
        if name.starts_with(start) {
            let mut data = Vec::new();
            f.read_to_end(&mut data).unwrap();
            // The line break after the XML declaration says nothing.
            out.push((
                name,
                String::from_utf8_lossy(&data).replacen("?>\n", "?>", 1),
            ));
        }
    }
    out
}

/// A table of the desktop spreadsheet keeps the numbers it has. One of ours from before
/// 2026-12-27 is written anew (its classic layout was never meant), with today's numbers.
#[test]
fn other_pivot_versions_are_kept() {
    let here = env!("CARGO_MANIFEST_DIR");
    for (file, before, saved) in [
        ("fixtures/excel-pivot-slicer.xlsx", "8", "8"),
        ("old_bluesheet/calculated-item.xlsx", "3", "6"),
    ] {
        let data = std::fs::read(format!("{here}/tests/{file}")).unwrap();
        let mut e = SheetEngine::with_bundled_fonts();
        e.open(&data, "t.xlsx").unwrap();
        let after = e.save("xlsx", 0).unwrap();
        for (data, v) in [(&data, before), (&after, saved)] {
            let xml = &xml_parts(data, "xl/pivotTables/pivotTable")[0].1;
            for name in ["createdVersion", "updatedVersion"] {
                assert!(xml.contains(&format!(r#" {name}="{v}""#)), "{file}: {xml}");
            }
        }
    }
}

/// Giving the comments of an old file their shapes leaves the threads and their authors alone.
#[test]
fn threads_of_an_old_file_are_intact() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/old_bluesheet/threads.xlsx"
    );
    let data = std::fs::read(path).unwrap();
    let mut e = SheetEngine::with_bundled_fonts();
    e.open(&data, "t.xlsx").unwrap();
    let after = e.save("xlsx", 0).unwrap();
    for start in ["xl/threadedComments/", "xl/persons/", "xl/comments"] {
        let old = xml_parts(&data, start);
        assert!(!old.is_empty(), "{start}");
        assert_eq!(xml_parts(&after, start), old);
    }
}
