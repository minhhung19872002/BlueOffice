//! Tab stops of a paragraph (Paragraph dialog › Tabs): §21.1.2.2.14 tabLst, §21.1.2.2.13 tab
//! and the default distance §21.1.2.2.7 pPr@defTabSz.

use bo_model::slide::{ParaProps, TabStop};
use serde::{Deserialize, Serialize};

/// Points of a stop: up to the widest slide (56 in).
const MAX_POS: f64 = 4032.0;
/// §21.1.2.2.14: a list holds at most 32 stops.
const MAX_STOPS: usize = 32;
const EMU: f64 = 12_700.0;

/// How text stands at a stop (§21.1.10.61 ST_TextTabAlignType).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TabAlign {
    /// `l`: starts at it.
    #[default]
    Left,
    /// `ctr`: centred on it.
    Center,
    /// `r`: ends at it.
    Right,
    /// `dec`: the decimal sign stands at it.
    Decimal,
}

/// One tab stop.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Tab {
    /// Points from the left edge of the text.
    pub pos: f64,
    /// Alignment.
    #[serde(default)]
    pub align: TabAlign,
}

/// Tab stops of a paragraph.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TabValues {
    /// By position.
    pub stops: Vec<Tab>,
    /// Distance of the default stops, points.
    pub every: f64,
}

impl TabValues {
    /// The effective stops of a paragraph.
    pub(super) fn of(ppr: &ParaProps) -> TabValues {
        let mut stops: Vec<Tab> = ppr
            .tabs
            .iter()
            .flatten()
            .filter_map(|t| {
                let align = match t.algn.as_deref() {
                    Some("ctr") => TabAlign::Center,
                    Some("r") => TabAlign::Right,
                    Some("dec") => TabAlign::Decimal,
                    _ => TabAlign::Left,
                };
                Some(Tab {
                    pos: t.pos? as f64 / EMU,
                    align,
                })
            })
            .collect();
        stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        TabValues {
            stops,
            every: ppr.def_tab_sz.unwrap_or(914_400) as f64 / EMU,
        }
    }

    /// Give a paragraph these stops.
    pub(super) fn apply(&self, pp: &mut ParaProps) {
        let mut stops: Vec<Tab> = self
            .stops
            .iter()
            .filter(|t| t.pos.is_finite())
            .map(|t| Tab {
                pos: t.pos.clamp(0.0, MAX_POS),
                align: t.align,
            })
            .collect();
        stops.sort_by(|a, b| a.pos.total_cmp(&b.pos));
        stops.dedup_by(|a, b| (a.pos - b.pos).abs() < 0.01);
        stops.truncate(MAX_STOPS);
        // An empty list takes the inherited stops away.
        pp.tabs = Some(
            stops
                .iter()
                .map(|t| TabStop {
                    pos: Some((t.pos * EMU).round() as i64),
                    algn: Some(
                        match t.align {
                            TabAlign::Left => "l",
                            TabAlign::Center => "ctr",
                            TabAlign::Right => "r",
                            TabAlign::Decimal => "dec",
                        }
                        .into(),
                    ),
                })
                .collect(),
        );
        if self.every.is_finite() {
            pp.def_tab_sz = Some((self.every.clamp(1.0, MAX_POS) * EMU).round() as i64);
        }
    }
}
