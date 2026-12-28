//! Dashes, effects and bevels of the parts of a chart: reading and writing
//! [`bo_model::chart_fx::ChartPartLook`] in their shape properties (ECMA-376 Part 1, §21.2.2.197
//! spPr): §20.1.8.48 prstDash of §20.1.2.2.24 ln, §20.1.8.26 effectLst, §20.1.4.1.26 scene3d and
//! §20.1.5.12 sp3d.

use crate::chart::Node;
use bo_model::chart_fx::{style_shadow, ChartPartLook};
use bo_model::sheet::Chart;
use bo_model::slide::{Effect, XmlElement, XmlNode};
use bo_opc::xml::escape;

/// `n` as DrawingML: every name in the main namespace, extensions left out.
fn drawing(n: &Node) -> XmlElement {
    let mut x = XmlElement::new(&format!("a:{}", n.name));
    x.attrs = (n.attrs.iter())
        .filter(|(k, _)| !k.starts_with("xmlns"))
        .cloned()
        .collect();
    x.children = (n.children.iter())
        .filter(|c| c.name != "extLst")
        .map(|c| XmlNode::Element(drawing(c)))
        .collect();
    x
}

/// An outer shadow is among them (§20.1.8.49 outerShdw).
#[must_use]
pub fn has_shadow(list: &[Effect]) -> bool {
    list.iter().any(|e| matches!(e, Effect::OuterShadow(_)))
}

/// What `sp` says. `shadow`: the chart's format gives the part the effects of [`style_shadow`].
pub(crate) fn look_of(sp: Option<&Node>, area: bool, shadow: bool) -> ChartPartLook {
    let mut out = ChartPartLook::default();
    let list = sp.and_then(|sp| sp.child("effectLst"));
    let list = list.map(|l| bo_drawingml::props::parse_effects(&drawing(l)));
    let list = list.unwrap_or_default();
    let usual = if shadow {
        style_shadow(area)
    } else {
        Vec::new()
    };
    if list != usual {
        out.effects = Some(list);
    }
    let Some(sp) = sp else { return out };
    let dash = sp.child("ln").and_then(|l| l.val_of("prstDash"));
    out.dash = dash.filter(|d| d != "solid");
    out.solid = ["scene3d", "sp3d"]
        .iter()
        .filter_map(|n| sp.child(n))
        .map(drawing)
        .filter(|x| x.name != "a:sp3d" || !x.attrs.is_empty() || !x.children.is_empty())
        .collect();
    // A camera and a light alone show nothing.
    if out.solid.iter().all(|x| x.name == "a:scene3d") {
        out.solid.clear();
    }
    out
}

/// Reads the looks of the parts into `c`, whose format is read.
pub(crate) fn read_looks(c: &mut Chart, dom: &Node, chart: &Node, groups: &[&Node]) {
    let f = &mut c.format;
    f.area_look = look_of(dom.child("spPr"), true, f.chart_shadow);
    if let Some(pa) = chart.child("plotArea") {
        f.plot_look = look_of(pa.child("spPr"), true, false);
        let vals = pa.children.iter().filter(|a| a.name == "valAx");
        // Of a scatter chart the second one is the vertical axis.
        let cat = pa
            .children
            .iter()
            .any(|a| a.name.ends_with("Ax") && a.name != "valAx" && a.name != "serAx");
        let own = if cat {
            vals.take(1).last()
        } else {
            vals.take(2).last()
        };
        f.grid_look.dash = own
            .and_then(|a| a.path(&["majorGridlines", "spPr", "ln"]))
            .and_then(|l| l.val_of("prstDash"))
            .filter(|d| d != "solid");
    }
    let shadow = f.shadow;
    for (p, g) in c.plots.iter_mut().zip(groups) {
        let nodes = g.children.iter().filter(|n| n.name == "ser");
        for (s, n) in p.series.iter_mut().zip(nodes) {
            // Pies keep it on their points.
            let sp = n.child("spPr").or_else(|| n.path(&["dPt", "spPr"]));
            if sp.is_some() || shadow {
                s.look = look_of(sp, false, shadow);
            }
        }
    }
}

/// §20.1.8.48 prstDash, after the fill of a line.
pub(crate) fn dash_xml(look: &ChartPartLook) -> String {
    look.dash.as_ref().map_or_else(String::new, |d| {
        format!("<a:prstDash val=\"{}\"/>", escape(d))
    })
}

/// What follows the line in shape properties: the effects (`shadow`: those of the chart's format,
/// where the part has none of its own) and the solid.
pub(crate) fn after_line(look: &ChartPartLook, shadow: Option<&str>) -> String {
    let mut out = String::new();
    match (&look.effects, shadow) {
        (Some(list), _) => {
            bo_drawingml::dom::write_element(&bo_drawingml::props::write_effects(list), &mut out);
        }
        (None, Some(s)) => out.push_str(s),
        (None, None) => {}
    }
    for x in &look.solid {
        bo_drawingml::dom::write_element(x, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shadows_of_the_styles_are_those_that_are_written() {
        for (area, text) in [
            (true, crate::chart_format::OFFSET_SHADOW),
            (false, crate::chart_format::SHADOW),
        ] {
            let look = ChartPartLook {
                effects: Some(style_shadow(area)),
                ..ChartPartLook::default()
            };
            assert_eq!(after_line(&look, None), text);
        }
    }
}
