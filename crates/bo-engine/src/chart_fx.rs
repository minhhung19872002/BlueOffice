//! Dashes, effects and bevels of the parts of a chart over the JSON bridge: the fields of
//! [`crate::chart_elements`] that change a [`ChartPartLook`]. The effects are those of the Format
//! Shape pane ([`PaintEffect`]), with colours of the theme by name.

// A patch field has three states: absent (unchanged), `null` (none) and a value.
#![allow(clippy::option_option)]

use crate::chart_elements::nullable;
use crate::slide_edit::for_charts::{
    chart_bevel, chart_dash, clear_effect, put_effect, read_plain_effects, EffectKind, PaintEffect,
};
use bo_model::chart_fx::{style_shadow, ChartPartLook};
use serde::Deserialize;
use serde_json::{json, Value};

/// What changes in the look of a part.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct LookPatch {
    /// §20.1.10.48 ST_PresetLineDashVal; `null` or `solid` = a solid line.
    #[serde(deserialize_with = "nullable")]
    pub dash: Option<Option<String>>,
    /// An effect to put on; the others stay.
    pub effect: Option<PaintEffect>,
    /// A kind of effect to take off.
    pub clear_effect: Option<EffectKind>,
    /// §20.1.10.9 ST_BevelPresetType of the front; `null` = none.
    #[serde(deserialize_with = "nullable")]
    pub bevel: Option<Option<String>>,
}

/// A dash by name, `None` for a solid line.
pub(crate) fn dash(name: Option<&str>) -> Result<Option<String>, String> {
    match name {
        None | Some("solid") => Ok(None),
        Some(d) if chart_dash(d) => Ok(Some(d.to_owned())),
        Some(_) => Err("bad dash".into()),
    }
}

/// The effects go back to what the chart's format says.
pub(crate) fn take_look(look: &mut ChartPartLook) {
    look.effects = None;
}

/// Applies `p`. `shadow`: the chart's format gives the part a shadow, that of the chart `area` or
/// of a series.
pub(crate) fn put_look(
    look: &mut ChartPartLook,
    p: &LookPatch,
    shadow: bool,
    area: bool,
) -> Result<(), String> {
    if let Some(d) = &p.dash {
        look.dash = dash(d.as_deref())?;
    }
    if p.effect.is_some() || p.clear_effect.is_some() {
        let usual = || {
            if shadow {
                style_shadow(area)
            } else {
                Vec::new()
            }
        };
        let mut list = look.effects.take().unwrap_or_else(usual);
        if let Some(kind) = p.clear_effect {
            clear_effect(&mut list, kind);
        }
        if let Some(e) = &p.effect {
            if matches!(e, PaintEffect::Reflection { .. }) {
                return Err("a chart has no reflections".into());
            }
            put_effect(&mut list, e).map_err(|_| "bad effect")?;
        }
        look.effects = (list != usual()).then_some(list);
    }
    if let Some(b) = &p.bevel {
        look.solid = match b.as_deref() {
            None | Some("none") => Vec::new(),
            Some(name) => chart_bevel(name).ok_or("bad bevel")?,
        };
    }
    Ok(())
}

/// The look for the UI: `dash`, `effects` and `bevel`.
pub(crate) fn look_info(look: &ChartPartLook, shadow: bool, area: bool) -> Value {
    let usual = if shadow {
        style_shadow(area)
    } else {
        Vec::new()
    };
    let list = look.effects.as_ref().unwrap_or(&usual);
    let bevel = look.bevel().map(|b| b.attr("prst").unwrap_or("circle"));
    json!({
        "dash": look.dash,
        "effects": read_plain_effects(list),
        "bevel": bevel.filter(|b| *b != "none"),
    })
}
