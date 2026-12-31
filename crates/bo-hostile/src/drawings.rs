//! Hostile drawings on the clipboard: the package office programs share for shapes, charts and
//! diagrams ("Art::GVML ClipFormat"; also in the page and the RTF of a copy). Any program can put
//! one there, so each limit of its reader has a sample.

use super::{
    billion_laughs, chart_of_counts, noise, patch_declared_size, png, xxe, zip, zip_with_bomb,
    Config, Pkg, Result, A_NS, R,
};
use std::fmt::Write as _;

/// One drawing and what pasting it may give.
#[derive(Debug, Clone)]
pub struct Drawing {
    /// Short name.
    pub name: &'static str,
    /// The threat, in one line.
    pub threat: &'static str,
    /// The package.
    pub bytes: Vec<u8>,
    /// How many shapes come out of it at most.
    pub shapes: usize,
}

const DRAWING: &str = "clipboard/drawings/drawing1.xml";
const RELS: &str = "clipboard/drawings/_rels/drawing1.xml.rels";
const CT_DRAWING: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";
const CT_CHART: &str = "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";

/// A package whose canvas (ECMA-376 Part 1, §20.3.2.1) holds `shapes`.
fn canvas(doctype: &str, shapes: &str) -> Pkg {
    let mut p = Pkg::new();
    p.rel("_rels/.rels", "rId1", "drawing", DRAWING, false);
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>{doctype}<a:graphic xmlns:a="{A_NS}" xmlns:r="{R}"><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/lockedCanvas"><lc:lockedCanvas xmlns:lc="http://schemas.openxmlformats.org/drawingml/2006/lockedCanvas"><a:nvGrpSpPr><a:cNvPr id="0" name=""/><a:cNvGrpSpPr/></a:nvGrpSpPr><a:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/><a:chOff x="0" y="0"/><a:chExt cx="914400" cy="914400"/></a:xfrm></a:grpSpPr>{shapes}</lc:lockedCanvas></a:graphicData></a:graphic>"#
    );
    p.put(DRAWING, Some(CT_DRAWING), xml);
    p
}

const PROPS: &str = r#"<a:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></a:spPr>"#;

/// A text box; `about` is in its name element.
fn shape(about: &str, text: &str) -> String {
    format!(
        r#"<a:sp><a:nvSpPr><a:cNvPr id="2" name="S">{about}</a:cNvPr><a:cNvSpPr/></a:nvSpPr>{PROPS}<a:txSp><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="en-US"/><a:t>{text}</a:t></a:r></a:p></a:txBody><a:useSpRect/></a:txSp></a:sp>"#
    )
}

fn picture(blip: &str) -> String {
    format!(
        r#"<a:pic><a:nvPicPr><a:cNvPr id="3" name="P"/><a:cNvPicPr/></a:nvPicPr><a:blipFill><a:blip {blip}/><a:stretch><a:fillRect/></a:stretch></a:blipFill>{PROPS}</a:pic>"#
    )
}

fn chart_frame() -> String {
    let c = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    format!(
        r#"<a:graphicFrame><a:nvGraphicFramePr><a:cNvPr id="4" name="C"/><a:cNvGraphicFramePr/></a:nvGraphicFramePr><a:graphic><a:graphicData uri="{c}"><c:chart xmlns:c="{c}" r:id="rId9"/></a:graphicData></a:graphic><a:xfrm><a:off x="0" y="0"/><a:ext cx="914400" cy="914400"/></a:xfrm></a:graphicFrame>"#
    )
}

/// A chart whose data is `target`.
fn with_chart(target: &str, external: bool) -> Pkg {
    let mut p = canvas("", &chart_frame());
    p.rel(RELS, "rId9", "chart", "../charts/chart1.xml", false);
    let data =
        r#"<c:externalData r:id="rId1"><c:autoUpdate val="1"/></c:externalData></c:chartSpace>"#;
    let xml = chart_of_counts().replacen("</c:chartSpace>", data, 1);
    p.put("clipboard/charts/chart1.xml", Some(CT_CHART), xml);
    let kind = if external {
        "externalLinkPath"
    } else {
        "package"
    };
    p.rel(
        "clipboard/charts/_rels/chart1.xml.rels",
        "rId1",
        kind,
        target,
        external,
    );
    p
}

/// Every hostile drawing. What the external targets of `cfg` name must never be fetched, read or
/// saved.
///
/// # Errors
/// When a sample cannot be assembled (never with the built-in inputs).
pub fn drawings(cfg: &Config) -> Result<Vec<Drawing>> {
    let mut out = Vec::new();
    let mut add = |name, threat, shapes, bytes| {
        out.push(Drawing {
            name,
            threat,
            bytes,
            shapes,
        });
    };
    let plain = canvas("", &shape("", "x"));
    add("plain", "none: the reader works", 1, plain.build()?);
    add(
        "ratio",
        "a part that is a thousand times larger than it is packed",
        0,
        zip_with_bomb(&plain.entries(), "clipboard/media/image1.png", 24 << 20)?,
    );
    let mut bytes = zip_with_bomb(&plain.entries(), "clipboard/media/image1.png", 24 << 20)?;
    patch_declared_size(&mut bytes, "clipboard/media/image1.png", 1000);
    add("lying-size", "a part that says it is small", 0, bytes);
    let mut many = plain.entries();
    many.extend((0..600).map(|n| (format!("clipboard/media/n{n}.png"), vec![1])));
    add("many-parts", "more parts than a copy has", 0, zip(&many)?);
    let mut large = plain.entries();
    // Letters pack to about three fifths: past the limit of the packed size.
    large.push(("clipboard/x.bin".into(), noise(60 << 20, 7).into_bytes()));
    add(
        "large",
        "a package larger than a copy may be",
        0,
        zip(&large)?,
    );
    let boxes = shape("", "x").repeat(6_000);
    add(
        "many-shapes",
        "more shapes than a drawing may have",
        5_000,
        canvas("", &boxes).build()?,
    );
    let mut deep = String::new();
    for _ in 0..60 {
        deep.push_str(r#"<a:grpSp><a:nvGrpSpPr><a:cNvPr id="5" name="G"/><a:cNvGrpSpPr/></a:nvGrpSpPr><a:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="9" cy="9"/><a:chOff x="0" y="0"/><a:chExt cx="9" cy="9"/></a:xfrm></a:grpSpPr>"#);
    }
    deep.push_str(&shape("", "x"));
    deep.push_str(&"</a:grpSp>".repeat(60));
    add(
        "deep-groups",
        "groups in groups in groups",
        0,
        canvas("", &deep).build()?,
    );
    let nested = "<a:x>".repeat(20_000) + &"</a:x>".repeat(20_000);
    add(
        "deep-elements",
        "elements nested deeper than a stack",
        0,
        canvas("", &nested).build()?,
    );
    add(
        "entities",
        "entities that grow to gigabytes",
        1,
        canvas(&billion_laughs("a:graphic"), &shape("", "&lol9;")).build()?,
    );
    add(
        "xxe",
        "an entity that names a file",
        1,
        canvas(&xxe("a:graphic", cfg), &shape("", "&xfile;")).build()?,
    );
    for (name, target) in [("linked-http", &cfg.http), ("linked-unc", &cfg.unc)] {
        let mut p = canvas("", &picture(r#"r:link="rId2""#));
        p.rel(RELS, "rId2", "image", target, true);
        add(name, "a picture that is only linked", 0, p.build()?);
    }
    let mut p = canvas("", &picture(r#"r:embed="rId2" r:link="rId3""#));
    p.rel(RELS, "rId2", "image", "../media/image1.png", false);
    p.rel(RELS, "rId3", "image", &cfg.file_url, true);
    p.default_ct("png", "image/png");
    p.put("clipboard/media/image1.png", None, png(4, 4));
    add(
        "linked-too",
        "a picture that names the file it is from",
        1,
        p.build()?,
    );
    let mut p = canvas("", &picture(r#"r:embed="rId2""#));
    p.rel(RELS, "rId2", "image", "../../../../etc/passwd", false);
    add("outside", "a picture outside the package", 0, p.build()?);
    let mut clicks = String::new();
    for (id, action) in [
        ("rId2", "ppaction://program"),
        ("rId3", "ppaction://hlinkfile"),
    ] {
        let _ = write!(
            clicks,
            "{}",
            shape(
                &format!(r#"<a:hlinkClick r:id="{id}" action="{action}"/>"#),
                "x"
            )
        );
    }
    let mut p = canvas("", &clicks);
    p.rel(
        RELS,
        "rId2",
        "hyperlink",
        "file:///C:/Windows/System32/calc.exe",
        true,
    );
    p.rel(RELS, "rId3", "hyperlink", &cfg.unc, true);
    add(
        "programs",
        "a click that starts a program or opens a file",
        2,
        p.build()?,
    );
    add(
        "chart-of-a-file",
        "a chart whose data is a workbook elsewhere",
        1,
        with_chart(&cfg.file_url, true).build()?,
    );
    let mut p = with_chart("../embeddings/book.xlsx", false);
    p.put(
        "clipboard/embeddings/book.xlsx",
        Some("application/vnd.ms-excel.sheet.macroEnabled.12"),
        &b"MZ not a workbook"[..],
    );
    add(
        "chart-of-a-program",
        "a chart whose workbook is a program",
        1,
        p.build()?,
    );
    Ok(out)
}
