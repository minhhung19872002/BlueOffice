//! What the shape properties of one part of a chart (ECMA-376 Part 1, §21.2.2.197 spPr) say beyond
//! its colours and widths: the dash of its line, its effects and its bevel.

use crate::slide::{Color, ColorMod, Effect, OuterShadow, XmlElement};
use serde::{Deserialize, Serialize};

/// The look of the chart area, the plot area, the gridlines or a series.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartPartLook {
    /// §20.1.10.48 `prstDash@val`; `None` = a solid line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dash: Option<String>,
    /// §20.1.8.26 effectLst; `None` = as the chart's format says
    /// ([`crate::chart_style::ChartFormat::shadow`], `chart_shadow`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<Effect>>,
    /// §20.1.4.1.26 `a:scene3d` and §20.1.5.12 `a:sp3d`, as written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub solid: Vec<XmlElement>,
}

impl ChartPartLook {
    /// It says nothing.
    #[must_use]
    pub fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// The bevel of the front (§20.1.5.2 `bevelT`).
    #[must_use]
    pub fn bevel(&self) -> Option<&XmlElement> {
        self.solid
            .iter()
            .find(|x| x.name == "a:sp3d")?
            .child("a:bevelT")
    }
}

/// The effects a shadow of the chart's format stands for (§20.1.8.49 outerShdw): that of the
/// series, or the one around the chart area.
#[must_use]
pub fn style_shadow(area: bool) -> Vec<Effect> {
    let (blur, dist, dir, align, alpha) = if area {
        (50_800, 38_100, 2_700_000, "tl", 40_000)
    } else {
        (38_100, 19_050, 5_400_000, "t", 35_000)
    };
    let mut color = Color::srgb(0);
    color.mods.push(ColorMod {
        name: "alpha".into(),
        val: Some(alpha),
    });
    vec![Effect::OuterShadow(OuterShadow {
        blur_rad: Some(blur),
        dist: Some(dist),
        dir: Some(dir),
        color: Some(color),
        attrs: vec![
            ("algn".into(), align.into()),
            ("rotWithShape".into(), "0".into()),
        ],
    })]
}
