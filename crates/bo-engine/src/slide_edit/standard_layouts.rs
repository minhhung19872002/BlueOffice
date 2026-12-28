//! The layouts and footers of a new presentation (ECMA-376 Part 1, §19.3.1.39 sldLayout, §19.7.15
//! ST_SlideLayoutType): the master gets its date, footer and slide number (§19.3.1.36 ph), every
//! layout shows them, and the usual eleven layouts are there.

use super::build;
use super::master::{default_ns, has_ph, max_id};
use super::master_elements::add_footers;
use bo_model::slide::{
    ColorMapOverride, CommonSlideData, LayoutRef, NonVisual, PartInfo, Presentation, ShapeNode,
    SlideLayout,
};

/// Text of a placeholder: size of the first level in points, sizes of the levels below it,
/// without bullets.
type Sizes = Option<(u32, u32)>;

/// A placeholder: attributes of `p:ph`, name, box in thousandths of the slide (`None`: that of
/// the master), attributes of its body and text.
struct Ph(
    &'static str,
    &'static str,
    Option<[i64; 4]>,
    &'static str,
    Sizes,
);

/// `type`, name, placeholders.
struct Std(&'static str, &'static str, &'static [Ph]);

const TITLE: Ph = Ph(r#"type="title""#, "Title", None, "", None);
const BOTTOM: &str = r#"anchor="b""#;
/// §21.1.2.1.1 bodyPr@vert: lines from right to left, East Asian letters upright.
const VERTICAL: &str = r#"vert="eaVert""#;

/// In the order of the gallery.
const LAYOUTS: [Std; 11] = [
    Std("title", "Title Slide", &[]),
    Std("obj", "Title and Content", &[]),
    Std(
        "secHead",
        "Section Header",
        &[
            Ph(
                r#"type="title""#,
                "Title",
                Some([68, 249, 862, 416]),
                BOTTOM,
                Some((60, 0)),
            ),
            Ph(
                r#"type="body" idx="1""#,
                "Text Placeholder",
                Some([68, 669, 862, 219]),
                "",
                Some((24, 20)),
            ),
        ],
    ),
    Std(
        "twoObj",
        "Two Content",
        &[
            TITLE,
            Ph(
                r#"sz="half" idx="1""#,
                "Content Placeholder",
                Some([69, 266, 425, 634]),
                "",
                None,
            ),
            Ph(
                r#"sz="half" idx="2""#,
                "Content Placeholder",
                Some([506, 266, 425, 634]),
                "",
                None,
            ),
        ],
    ),
    Std(
        "twoTxTwoObj",
        "Comparison",
        &[
            TITLE,
            Ph(
                r#"type="body" idx="1""#,
                "Text Placeholder",
                Some([69, 245, 423, 120]),
                BOTTOM,
                Some((24, 20)),
            ),
            Ph(
                r#"sz="half" idx="2""#,
                "Content Placeholder",
                Some([69, 365, 423, 537]),
                "",
                None,
            ),
            Ph(
                r#"type="body" sz="quarter" idx="3""#,
                "Text Placeholder",
                Some([506, 245, 425, 120]),
                BOTTOM,
                Some((24, 20)),
            ),
            Ph(
                r#"sz="quarter" idx="4""#,
                "Content Placeholder",
                Some([506, 365, 425, 537]),
                "",
                None,
            ),
        ],
    ),
    Std("titleOnly", "Title Only", &[TITLE]),
    Std("blank", "Blank", &[]),
    Std(
        "objTx",
        "Content with Caption",
        &[
            Ph(
                r#"type="title""#,
                "Title",
                Some([69, 67, 323, 233]),
                BOTTOM,
                Some((32, 0)),
            ),
            Ph(
                r#"idx="1""#,
                "Content Placeholder",
                Some([425, 144, 506, 711]),
                "",
                None,
            ),
            Ph(
                r#"type="body" sz="half" idx="2""#,
                "Text Placeholder",
                Some([69, 300, 323, 556]),
                "",
                Some((16, 14)),
            ),
        ],
    ),
    Std(
        "picTx",
        "Picture with Caption",
        &[
            Ph(
                r#"type="title""#,
                "Title",
                Some([69, 67, 323, 233]),
                BOTTOM,
                Some((32, 0)),
            ),
            Ph(
                r#"type="pic" idx="1""#,
                "Picture Placeholder",
                Some([425, 144, 506, 711]),
                "",
                Some((32, 28)),
            ),
            Ph(
                r#"type="body" sz="half" idx="2""#,
                "Text Placeholder",
                Some([69, 300, 323, 556]),
                "",
                Some((16, 14)),
            ),
        ],
    ),
    Std(
        "vertTx",
        "Title and Vertical Text",
        &[
            TITLE,
            Ph(
                r#"type="body" orient="vert" idx="1""#,
                "Vertical Text Placeholder",
                None,
                VERTICAL,
                None,
            ),
        ],
    ),
    Std(
        "vertTitleAndTx",
        "Vertical Title and Text",
        &[
            Ph(
                r#"type="title" orient="vert""#,
                "Vertical Title",
                Some([715, 53, 216, 848]),
                VERTICAL,
                None,
            ),
            Ph(
                r#"type="body" orient="vert" idx="1""#,
                "Vertical Text Placeholder",
                Some([69, 53, 634, 848]),
                VERTICAL,
                None,
            ),
        ],
    ),
];

/// §21.1.2.4.12 lstStyle: the sizes, no bullets and no indents.
fn list_style(sizes: Sizes) -> String {
    let Some((first, below)) = sizes else {
        return "<a:lstStyle/>".to_owned();
    };
    let level = |n: i64, size: u32| {
        format!(
            r#"<a:lvl{n}pPr marL="{}" indent="0"><a:buNone/><a:defRPr sz="{}"/></a:lvl{n}pPr>"#,
            457_200 * (n - 1),
            size * 100
        )
    };
    if below == 0 {
        return format!(
            r#"<a:lstStyle><a:lvl1pPr><a:defRPr sz="{}"/></a:lvl1pPr></a:lstStyle>"#,
            first * 100
        );
    }
    let rest: String = (2..=9).map(|n| level(n, below)).collect();
    format!("<a:lstStyle>{}{rest}</a:lstStyle>", level(1, first))
}

fn shape(p: &Ph, id: u32, (cx, cy): (i64, i64)) -> Option<ShapeNode> {
    let Ph(attrs, name, at, body, sizes) = p;
    let xfrm = at.map_or_else(String::new, |[x, y, w, h]| {
        format!(
            r#"<a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm>"#,
            cx * x / 1000,
            cy * y / 1000,
            cx * w / 1000,
            cy * h / 1000
        )
    });
    build::node(&format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name} {n}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr>"#,
            r#"<p:nvPr><p:ph {attrs}/></p:nvPr></p:nvSpPr><p:spPr>{xfrm}</p:spPr>"#,
            r#"<p:txBody><a:bodyPr {body}/>{list}<a:p><a:endParaRPr/></a:p></p:txBody></p:sp>"#
        ),
        id = id,
        name = name,
        n = id - 1,
        attrs = attrs,
        xfrm = xfrm,
        body = body,
        list = list_style(*sizes),
    ))
}

/// Date, footer and slide number of a layout, where the master has them.
fn feet(shapes: &mut Vec<ShapeNode>) {
    for (kind, idx, name) in [
        ("dt", 10, "Date Placeholder"),
        ("ftr", 11, "Footer Placeholder"),
        ("sldNum", 12, "Slide Number Placeholder"),
    ] {
        if has_ph(shapes, &[kind]) {
            continue;
        }
        let id = max_id(shapes) + 1;
        shapes.extend(build::placeholder(
            id,
            Some(kind),
            Some(idx),
            &format!("{name} {}", id - 1),
        ));
    }
}

/// Completes the first master of a new deck and its layouts. The layouts that are there keep
/// their index; the list of the master has the order of the gallery.
pub(super) fn complete(pres: &mut Presentation) {
    let size = (pres.slide_size.cx, pres.slide_size.cy);
    let Some(m) = pres.masters.first_mut() else {
        return;
    };
    add_footers(&mut m.data.shapes, size);
    for l in &mut pres.layouts {
        feet(&mut l.data.shapes);
    }
    let mut order = Vec::with_capacity(LAYOUTS.len());
    for Std(kind, name, phs) in &LAYOUTS {
        if let Some(i) = pres
            .layouts
            .iter()
            .position(|l| l.kind.as_deref() == Some(kind))
        {
            order.push(i);
            continue;
        }
        let mut shapes: Vec<ShapeNode> = Vec::new();
        for p in *phs {
            let id = max_id(&shapes) + 1;
            shapes.extend(shape(p, id, size));
        }
        feet(&mut shapes);
        let mut root_attrs = default_ns();
        // §19.3.1.39 sldLayout@preserve.
        root_attrs.push(("preserve".into(), "1".into()));
        let part_name = build::unique_part(pres, "/ppt/slideLayouts/slideLayout", "xml");
        pres.layouts.push(SlideLayout {
            info: PartInfo {
                part_name,
                rels: Vec::new(),
                root_attrs,
            },
            data: CommonSlideData {
                name: Some((*name).to_owned()),
                tree_nv: NonVisual {
                    id: 1,
                    ..NonVisual::default()
                },
                shapes,
                ..CommonSlideData::default()
            },
            master: 0,
            kind: Some((*kind).to_owned()),
            clr_map_ovr: Some(ColorMapOverride::Master),
            ..SlideLayout::default()
        });
        order.push(pres.layouts.len() - 1);
    }
    let old = std::mem::take(&mut pres.masters[0].layouts);
    pres.masters[0].layouts = order
        .into_iter()
        .map(|layout| {
            old.iter()
                .find(|r| r.layout == layout)
                .cloned()
                .unwrap_or(LayoutRef {
                    layout,
                    id: 0,
                    rel_id: String::new(),
                })
        })
        .collect();
}
