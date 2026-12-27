//! `masterElements`: which of the five placeholders a slide master has (§19.3.1.36 ph on
//! §19.3.1.42 sldMaster): title, text, date, footer and slide number. One that comes back stands
//! where a new master has it, sized with the slide.

use super::master::{has_ph, max_id, restructure, Target};
use super::ops::Tx;
use super::{build, refuse, SlideSel, R};

use bo_model::slide::ShapeNode;
use serde::{Deserialize, Serialize};

/// One value for each placeholder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MasterElements {
    /// Title.
    #[serde(default)]
    pub title: bool,
    /// Text.
    #[serde(default)]
    pub body: bool,
    /// Date and time.
    #[serde(default)]
    pub date: bool,
    /// Footer.
    #[serde(default)]
    pub footer: bool,
    /// Slide number.
    #[serde(default)]
    pub number: bool,
}

/// A placeholder of a master: kind, name, box in thousandths of the slide, attributes of its
/// body, content of its list style and text.
struct Part {
    kind: &'static str,
    name: &'static str,
    at: [i64; 4],
    body: &'static str,
    list: &'static str,
    text: &'static str,
}

const SMALL_LEFT: &str = r#"<a:lvl1pPr algn="l"><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr>"#;
const SMALL_MIDDLE: &str = r#"<a:lvl1pPr algn="ctr"><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr>"#;
const SMALL_RIGHT: &str = r#"<a:lvl1pPr algn="r"><a:defRPr sz="1200"><a:solidFill><a:schemeClr val="tx1"><a:tint val="75000"/></a:schemeClr></a:solidFill></a:defRPr></a:lvl1pPr>"#;
const EMPTY: &str = "<a:p><a:endParaRPr/></a:p>";
/// §21.1.2.2.4 fld: the number of the slide.
const NUMBER: &str = r#"<a:p><a:fld id="{6E3B5B3C-9A5D-4C55-8A1E-2F2B7D0C9A41}" type="slidenum"><a:rPr/><a:t>‹#›</a:t></a:fld><a:endParaRPr/></a:p>"#;

const PARTS: [Part; 5] = [
    Part {
        kind: "title",
        name: "Title Placeholder",
        at: [69, 53, 862, 193],
        body: r#"anchor="ctr""#,
        list: "",
        text: EMPTY,
    },
    Part {
        kind: "body",
        name: "Text Placeholder",
        at: [69, 266, 862, 634],
        body: "",
        list: "",
        text: EMPTY,
    },
    Part {
        kind: "dt",
        name: "Date Placeholder",
        at: [69, 927, 225, 53],
        body: r#"anchor="ctr""#,
        list: SMALL_LEFT,
        text: EMPTY,
    },
    Part {
        kind: "ftr",
        name: "Footer Placeholder",
        at: [331, 927, 338, 53],
        body: r#"anchor="ctr""#,
        list: SMALL_MIDDLE,
        text: EMPTY,
    },
    Part {
        kind: "sldNum",
        name: "Slide Number Placeholder",
        at: [706, 927, 225, 53],
        body: r#"anchor="ctr""#,
        list: SMALL_RIGHT,
        text: NUMBER,
    },
];

/// The `idx` of the date, footer and slide number placeholders (§19.3.1.36 ph@idx); the title has
/// none and the text is the first.
fn index_of(kind: &str) -> &'static str {
    match kind {
        "body" => r#" idx="1""#,
        "dt" => r#" sz="half" idx="2""#,
        "ftr" => r#" sz="quarter" idx="3""#,
        "sldNum" => r#" sz="quarter" idx="4""#,
        _ => "",
    }
}

/// What `shapes` of a master hold.
pub(super) fn of(shapes: &[ShapeNode]) -> MasterElements {
    MasterElements {
        title: has_ph(shapes, &["title", "ctrTitle"]),
        body: has_ph(shapes, &["body"]),
        date: has_ph(shapes, &["dt"]),
        footer: has_ph(shapes, &["ftr"]),
        number: has_ph(shapes, &["sldNum"]),
    }
}

fn placeholder(p: &Part, id: u32, (cx, cy): (i64, i64)) -> Option<ShapeNode> {
    let [x, y, w, h] = p.at;
    build::node(&format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name} {n}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph type="{kind}"{idx}/></p:nvPr></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{w}" cy="{h}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>"#,
            r#"<p:txBody><a:bodyPr {body}/><a:lstStyle>{list}</a:lstStyle>{text}</p:txBody></p:sp>"#
        ),
        id = id,
        name = p.name,
        n = id - 1,
        kind = p.kind,
        idx = index_of(p.kind),
        x = cx * x / 1000,
        y = cy * y / 1000,
        w = cx * w / 1000,
        h = cy * h / 1000,
        body = p.body,
        list = p.list,
        text = p.text,
    ))
}

/// Date, footer and slide number of a master that has none.
pub(super) fn add_footers(shapes: &mut Vec<ShapeNode>, size: (i64, i64)) {
    for p in &PARTS[2..] {
        if !has_ph(shapes, &[p.kind]) {
            let id = max_id(shapes) + 1;
            shapes.extend(placeholder(p, id, size));
        }
    }
}

/// The current master with exactly the placeholders of `want`; those it keeps stay as they are.
pub(super) fn set(tx: &mut Tx<'_>, sel: &mut SlideSel, want: MasterElements) -> R<()> {
    restructure(tx, sel, |real, cur, pres| {
        let Some(Target::Master(m)) = cur else {
            return refuse("noMaster");
        };
        let size = (pres.slide_size.cx, pres.slide_size.cy);
        let shapes = &mut real.masters[m].data.shapes;
        let on = [want.title, want.body, want.date, want.footer, want.number];
        for (p, on) in PARTS.iter().zip(on) {
            // The older name of a centred title is a title too (§19.7.10 ST_PlaceholderType).
            let kinds: &[&str] = if p.kind == "title" {
                &["title", "ctrTitle"]
            } else {
                &[p.kind]
            };
            if !on {
                shapes.retain(|n| !has_ph(std::slice::from_ref(n), kinds));
            } else if !has_ph(shapes, kinds) {
                shapes.extend(placeholder(p, max_id(shapes) + 1, size));
            }
        }
        Ok(cur)
    })
}
