//! Values only a damaged file has, found by fuzzing (`crates/bo-engine/tests/fuzz_cycle.rs`).

#![allow(clippy::unwrap_used)]

use bo_docx::read_docx;
use bo_opc::{Package, Relationship, TargetMode, REL_OFFICE_DOCUMENT};

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

fn rel(rel_type: &str, target: &str) -> [Relationship; 1] {
    [Relationship {
        id: "rId1".into(),
        rel_type: rel_type.into(),
        target: target.into(),
        mode: TargetMode::Internal,
    }]
}

/// A document of `body` with a second part `name` of the main document.
fn docx(body: &str, name: &str, part: &str) -> Vec<u8> {
    let mut p = Package::new();
    let main = format!("<w:document xmlns:w=\"{W}\"><w:body>{body}</w:body></w:document>");
    p.add_part(
        "/word/document.xml",
        &format!("{CT}.document.main+xml"),
        main.into_bytes(),
    )
    .unwrap();
    p.add_part(
        &format!("/word/{name}.xml"),
        &format!("{CT}.{name}+xml"),
        part.replace("<w:root>", &format!("<w:{name} xmlns:w=\"{W}\">"))
            .replace("</w:root>", &format!("</w:{name}>"))
            .into_bytes(),
    )
    .unwrap();
    p.set_relationships("/", &rel(REL_OFFICE_DOCUMENT, "word/document.xml"));
    p.set_relationships(
        "/word/document.xml",
        &rel(&format!("{REL}/{name}"), &format!("{name}.xml")),
    );
    p.write().unwrap()
}

/// A list counted up from 2^31 - 1 has no next number.
#[test]
fn list_starts_leave_room_to_count() {
    let bytes = docx(
        "<w:p/>",
        "numbering",
        "<w:root><w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"2147483647\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/></w:lvl></w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"9999999999\"/></w:lvlOverride></w:num></w:root>",
    );
    let doc = read_docx(&bytes).unwrap();
    let level = &doc.numbering.abstracts[0].levels[0];
    assert_eq!(level.start, 1_000_000);
    assert_eq!(doc.numbering.nums[0].start_overrides, [(0, 1_000_000)]);
}
