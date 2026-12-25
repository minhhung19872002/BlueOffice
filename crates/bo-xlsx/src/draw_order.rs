//! Draw order of a sheet's drawing part: its anchors are drawn in document order, the last one
//! on top (ECMA-376 Part 1, §20.5.2.35 wsDr, CT_Drawing). Reading gives every object its place
//! ([`bo_model::sheet::Worksheet::drawings`]); writing puts the anchors in the order of the
//! model, moving whole anchors and leaving a part whose order did not change as it was.

use crate::xmlpatch::{index, El};
use bo_model::sheet::{DrawingKind, OtherDrawing, Worksheet, DRAW_ORDER_STEP};
use bo_opc::{resolve_target, Package, Relationship, TargetMode};
use std::collections::BTreeMap;

/// What an anchor holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Key {
    /// `c:chart@r:id` (§21.2.2.29).
    Chart(String),
    /// `dgm:relIds@r:dm` (§21.4.2.6).
    Diagram(String),
    /// `sle:slicer@name` ([MS-XLSX]).
    Slicer(String),
    /// `tsle:timeslicer@name` ([MS-XLSX]).
    Timeline(String),
    /// Anything else: `cNvPr@id` (§20.5.2.8).
    Shape(Option<u32>),
}

/// A child of `xdr:wsDr`: an anchor, or the `mc:AlternateContent` around one.
pub(crate) struct Anchor {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) key: Key,
}

fn end_of(el: &El, text: &str) -> usize {
    if el.empty {
        return el.tag_end;
    }
    text[el.inner_end..]
        .find('>')
        .map_or(text.len(), |i| el.inner_end + i + 1)
}

/// The anchors of drawing part `data` in document order.
pub(crate) fn anchors(data: &[u8]) -> Option<Vec<Anchor>> {
    let text = std::str::from_utf8(data).ok()?;
    let els = index(data, "drawing")?;
    let tops: Vec<usize> = (0..els.len())
        .filter(|&i| els[i].parent == Some(0))
        .collect();
    Some(
        tops.iter()
            .enumerate()
            .map(|(k, &i)| {
                // In document order the descendants follow the element.
                let inside = &els[i..tops.get(k + 1).copied().unwrap_or(els.len())];
                let named = |local: &str, attr: &str| {
                    inside
                        .iter()
                        .filter(|e| e.local == local)
                        .find_map(|e| e.attr(attr))
                };
                // A chart in a group that is read is an object of the group.
                let group = (inside.iter()).any(|e| e.parent == Some(i) && e.local == "grpSp")
                    && inside.iter().all(|e| e.local != "AlternateContent");
                let key = named("chart", "id")
                    .filter(|_| !group)
                    .map(Key::Chart)
                    .or_else(|| named("relIds", "dm").map(Key::Diagram))
                    .or_else(|| named("slicer", "name").map(Key::Slicer))
                    .or_else(|| named("timeslicer", "name").map(Key::Timeline))
                    .unwrap_or_else(|| {
                        Key::Shape(named("cNvPr", "id").and_then(|v| v.trim().parse().ok()))
                    });
                Anchor {
                    start: els[i].start,
                    end: end_of(&els[i], text),
                    key,
                }
            })
            .collect(),
    )
}

/// For every anchor of `list` the object of [`Worksheet::shape_groups`] it is of. Files of other
/// software may give several objects one id: they are told apart by their order, which the list
/// of the model keeps.
pub(crate) fn shapes_of(list: &[Anchor], ws: &Worksheet) -> Vec<Option<usize>> {
    let mut seen: BTreeMap<Option<u32>, usize> = BTreeMap::new();
    list.iter()
        .map(|a| {
            let Key::Shape(id) = a.key else {
                return None;
            };
            // One of an object that is not read: which is which is not known.
            if ws.other_drawings.iter().any(|o| Some(o.id) == id) {
                return None;
            }
            let nth = seen.entry(id).or_default();
            *nth += 1;
            (ws.shape_groups.iter().enumerate())
                .filter(|(_, g)| g.in_file && g.shape_id == id)
                .nth(*nth - 1)
                .map(|(i, _)| i)
        })
        .collect()
}

/// Give the objects read from the drawing of `ws` their places.
pub(crate) fn read(pkg: &Package, sheet_part: &str, rels: &[Relationship], ws: &mut Worksheet) {
    let mut z = 0;
    for rel in rels {
        if rel.mode != TargetMode::Internal || !rel.rel_type.ends_with("/drawing") {
            continue;
        }
        let drawing = resolve_target(sheet_part, &rel.target);
        let Some(list) = pkg.part(&drawing).and_then(|p| anchors(&p.data)) else {
            continue;
        };
        let drels = pkg.relationships(&drawing).unwrap_or_default();
        for (i, a) in list.into_iter().enumerate() {
            z += DRAW_ORDER_STEP;
            let slot = match &a.key {
                Key::Chart(id) => {
                    let part = drels
                        .iter()
                        .find(|r| r.id == *id)
                        .map(|r| resolve_target(&drawing, &r.target));
                    ws.charts
                        .iter_mut()
                        .find(|c| c.z.is_none() && Some(&c.part) == part.as_ref())
                        .map(|c| &mut c.z)
                }
                Key::Diagram(dm) => ws
                    .diagrams
                    .iter_mut()
                    .find(|d| d.z.is_none() && d.rel_dm == *dm)
                    .map(|d| &mut d.z),
                Key::Slicer(n) => ws
                    .slicers
                    .iter_mut()
                    .find(|s| s.z.is_none() && s.name == *n)
                    .map(|s| &mut s.z),
                Key::Timeline(n) => ws
                    .timelines
                    .iter_mut()
                    .find(|t| t.z.is_none() && t.name == *n)
                    .map(|t| &mut t.z),
                Key::Shape(_) => {
                    let key = format!("{drawing}#group{i}");
                    ws.shape_groups
                        .iter_mut()
                        .find(|g| g.key == key)
                        .map(|g| &mut g.z)
                }
            };
            match (slot, a.key) {
                (Some(slot), key) => {
                    *slot = Some(z);
                    // A group is found again by its shape id.
                    if let (Key::Shape(Some(id)), Some(g)) =
                        (key, ws.shape_groups.iter_mut().find(|g| g.z == Some(z)))
                    {
                        g.shape_id = Some(id);
                    }
                }
                (None, Key::Shape(Some(id))) => ws.other_drawings.push(OtherDrawing { id, z }),
                _ => {}
            }
        }
    }
}

/// The places of the anchors a save adds at the end of the drawing part, in their order there:
/// new charts, SmartArt and groups; `None` for a slicer or timeline frame (found by name).
pub(crate) fn new_places(ws: &Worksheet, frames: usize) -> Vec<Option<i64>> {
    let places = ws.drawings();
    let of = |kind: DrawingKind, new: &dyn Fn(usize) -> bool| {
        let mut v: Vec<(usize, i64)> = places
            .iter()
            .filter(|(r, _)| r.kind == kind && new(r.index))
            .map(|(r, z)| (r.index, *z))
            .collect();
        v.sort_unstable();
        v.into_iter().map(|(_, z)| Some(z)).collect::<Vec<_>>()
    };
    let mut out = of(DrawingKind::Chart, &|i| {
        ws.charts[i].part.is_empty() || ws.charts[i].unplaced
    });
    out.extend((0..frames).map(|_| None));
    out.extend(of(DrawingKind::SmartArt, &|i| {
        ws.diagrams[i].rel_dm.is_empty()
    }));
    out.extend(of(DrawingKind::ShapeGroup, &|i| {
        !ws.shape_groups[i].in_file
    }));
    out
}

/// Number of anchors in `xml` (without a `wsDr` around them).
pub(crate) fn count(xml: &str) -> usize {
    anchors(crate::chart_write::drawing_xml(xml).as_bytes()).map_or(0, |a| a.len())
}

/// The drawing part `data` with its anchors in the order of the model; `None` when they are.
/// `chart_part`: relationship id → chart part; `new`: places of the last anchors ([`new_places`]).
pub(crate) fn sort_anchors(
    data: &[u8],
    ws: &Worksheet,
    chart_part: &dyn Fn(&str) -> Option<String>,
    new: &[Option<i64>],
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(data).ok()?;
    let list = anchors(data)?;
    let places = ws.drawings();
    let place = |kind: DrawingKind, is: &dyn Fn(usize) -> bool| {
        places
            .iter()
            .find(|(r, _)| r.kind == kind && is(r.index))
            .map(|(_, z)| *z)
    };
    let first_new = list.len().saturating_sub(new.len());
    let mut last = 0;
    let mut order: Vec<(i64, usize)> = Vec::with_capacity(list.len());
    let shapes = shapes_of(&list, ws);
    for (i, a) in list.iter().enumerate() {
        let given = i
            .checked_sub(first_new)
            .and_then(|k| new.get(k).copied().flatten());
        let z = given.or_else(|| match &a.key {
            Key::Chart(id) => {
                let part = chart_part(id)?;
                place(DrawingKind::Chart, &|i| ws.charts[i].part == part)
            }
            Key::Diagram(dm) => place(DrawingKind::SmartArt, &|i| ws.diagrams[i].rel_dm == *dm),
            Key::Slicer(n) => place(DrawingKind::Slicer, &|i| ws.slicers[i].name == *n),
            Key::Timeline(n) => place(DrawingKind::Timeline, &|i| ws.timelines[i].name == *n),
            Key::Shape(id) => {
                if let Some(shape) = shapes[i] {
                    return place(DrawingKind::ShapeGroup, &|i| i == shape);
                }
                let id = (*id)?;
                place(DrawingKind::ShapeGroup, &|i| {
                    ws.shape_groups[i].in_file && ws.shape_groups[i].shape_id == Some(id)
                })
                .or_else(|| ws.other_drawings.iter().find(|o| o.id == id).map(|o| o.z))
            }
        });
        // An anchor nothing is known of stays above the one before it.
        last = z.unwrap_or(last);
        order.push((last, i));
    }
    order.sort_unstable();
    if order.iter().enumerate().all(|(k, &(_, i))| k == i) {
        return None;
    }
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..list.first()?.start]);
    for (k, &(_, i)) in order.iter().enumerate() {
        out.push_str(&text[list[i].start..list[i].end]);
        // What is between the anchors (line breaks) stays between them.
        let next = list.get(k + 1).map_or(text.len(), |n| n.start);
        out.push_str(&text[list[k].end..next]);
    }
    Some(out.into_bytes())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bo_model::sheet::{Chart, DrawingMove, DrawingRef, Slicer};

    const DRAWING: &str = r#"<xdr:wsDr xmlns:xdr="x" xmlns:a="a" xmlns:mc="mc">
<xdr:twoCellAnchor><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="2" name="P"/></xdr:nvPicPr></xdr:pic><xdr:clientData/></xdr:twoCellAnchor>
<xdr:twoCellAnchor><xdr:graphicFrame><xdr:nvGraphicFramePr><xdr:cNvPr id="3" name="C"/></xdr:nvGraphicFramePr><c:chart xmlns:c="c" r:id="rId1"/></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>
<mc:AlternateContent><mc:Choice Requires="sle"><xdr:twoCellAnchor><xdr:graphicFrame><sle:slicer xmlns:sle="s" name="A &amp; B"/></xdr:graphicFrame></xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:AlternateContent>
<xdr:oneCellAnchor><xdr:sp><xdr:nvSpPr><xdr:cNvPr id="9" name="S"/></xdr:nvSpPr></xdr:sp></xdr:oneCellAnchor></xdr:wsDr>"#;

    fn sheet() -> Worksheet {
        let mut ws = Worksheet::new("S");
        ws.charts = vec![Chart {
            part: "/xl/charts/chart1.xml".into(),
            z: Some(2 * DRAW_ORDER_STEP),
            ..Chart::default()
        }];
        ws.slicers = vec![Slicer {
            name: "A & B".into(),
            z: Some(3 * DRAW_ORDER_STEP),
            ..Slicer::default()
        }];
        ws.other_drawings = [(2, 1), (9, 4)]
            .map(|(id, n)| OtherDrawing {
                id,
                z: n * DRAW_ORDER_STEP,
            })
            .to_vec();
        ws
    }

    fn keys(data: &[u8]) -> Vec<Key> {
        anchors(data).unwrap().into_iter().map(|a| a.key).collect()
    }

    // source: ECMA-376 Part 1, §20.5.2.35 wsDr: anchors in drawing order; Part 3 (MCE).
    #[test]
    fn whole_anchors_move_and_nothing_else_changes() {
        let part = |id: &str| (id == "rId1").then(|| "/xl/charts/chart1.xml".to_owned());
        let mut ws = sheet();
        let (pic, sp) = (Key::Shape(Some(2)), Key::Shape(Some(9)));
        let chart = Key::Chart("rId1".into());
        let slicer = Key::Slicer("A & B".into());
        assert_eq!(
            keys(DRAWING.as_bytes()),
            [pic.clone(), chart.clone(), slicer.clone(), sp.clone()]
        );
        // The order of the file: the part stays as it is.
        assert_eq!(sort_anchors(DRAWING.as_bytes(), &ws, &part, &[]), None);
        let c = DrawingRef {
            kind: DrawingKind::Chart,
            index: 0,
        };
        assert!(ws.move_drawing(c, DrawingMove::Forward));
        let out = sort_anchors(DRAWING.as_bytes(), &ws, &part, &[]).unwrap();
        // Above the slicer, still under the shape the model does not know.
        assert_eq!(
            keys(&out),
            [pic.clone(), slicer.clone(), chart.clone(), sp.clone()]
        );
        let sorted = |s: &[u8]| {
            let mut l: Vec<String> = String::from_utf8(s.to_vec())
                .unwrap()
                .lines()
                .map(|l| l.replace("</xdr:wsDr>", ""))
                .collect();
            l.sort();
            l
        };
        assert_eq!(sorted(&out), sorted(DRAWING.as_bytes()));
        assert!(ws.move_drawing(c, DrawingMove::Back));
        let out = sort_anchors(DRAWING.as_bytes(), &ws, &part, &[]).unwrap();
        assert_eq!(keys(&out), [chart, pic, slicer, sp]);
    }

    #[test]
    fn a_new_anchor_goes_to_its_place() {
        let mut ws = sheet();
        ws.charts.push(Chart {
            z: Some(DRAW_ORDER_STEP / 2),
            ..Chart::default()
        });
        let new = r#"<xdr:twoCellAnchor><c:chart xmlns:c="c" r:id="rIdC1"/></xdr:twoCellAnchor>"#;
        assert_eq!(count(new), 1);
        assert_eq!(new_places(&ws, 0), [Some(DRAW_ORDER_STEP / 2)]);
        let data = DRAWING.replace("</xdr:wsDr>", &format!("{new}</xdr:wsDr>"));
        let part = |id: &str| (id == "rId1").then(|| "/xl/charts/chart1.xml".to_owned());
        let out = sort_anchors(data.as_bytes(), &ws, &part, &new_places(&ws, 0)).unwrap();
        assert_eq!(keys(&out)[0], Key::Chart("rIdC1".into()));
        assert_eq!(keys(&out).len(), 5);
    }
}
