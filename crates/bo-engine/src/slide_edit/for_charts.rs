//! What the parts of a chart take from the shapes: the names of dashes and bevels, and effects in
//! the form of the Format Shape pane.

use super::effects::{push_child, scene3d};
use bo_drawingml::ColorContext;
use bo_model::slide::{Effect, XmlElement};

pub(crate) use super::shape_paint::{clear_effect, put_effect, EffectKind, PaintEffect};

/// A name of §20.1.10.48 ST_PresetLineDashVal.
pub(crate) fn chart_dash(name: &str) -> bool {
    super::shape_paint::DASHES.contains(&name)
}

/// §20.1.4.1.26 scene3d and §20.1.5.12 sp3d of a front bevel of this preset, as wide and high as it
/// is by default.
pub(crate) fn chart_bevel(name: &str) -> Option<Vec<XmlElement>> {
    if !super::solid::is_bevel(name) {
        return None;
    }
    let mut bevel = XmlElement::new("a:bevelT");
    if name != "circle" {
        bevel.attrs.push(("prst".into(), name.into()));
    }
    let mut solid = XmlElement::new("a:sp3d");
    push_child(&mut solid, bevel);
    Some(vec![scene3d("orthographicFront"), solid])
}

/// The effects of a list; their colours keep the names they have in the theme.
pub(crate) fn read_plain_effects(list: &[Effect]) -> Vec<PaintEffect> {
    let cx = ColorContext {
        theme: None,
        clr_map: &[],
        ph_clr: None,
    };
    super::shape_paint::read_effects(Some(&list.to_vec()), None, &cx)
}
