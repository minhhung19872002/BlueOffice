//! The rest of the Arrange menu: aligning and spreading by the slide, putting a group taken apart
//! together again, and the shortest way of a connector between its shapes.

use super::connect;
use super::geom::{find, place_slide};
use super::ops::{self, Tx};
use super::{
    cmd_align, cmd_distribute, cmd_group, refuse, selected, AlignTo, Axis, EditError, Outcome,
    SlideEditResult, SlideSel, R,
};
use crate::{EngineError, Result};
use bo_model::slide::{Geometry, PathCommand, Presentation, ShapeNode};
use serde::Deserialize;

/// Commands of the Arrange and Edit Shape menus.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum ArrangeCommand {
    /// Align the selected shapes with the slide.
    AlignOnSlide {
        /// Edge or centre.
        to: AlignTo,
    },
    /// Spread the selected shapes from edge to edge of the slide.
    DistributeOnSlide {
        /// Direction.
        axis: Axis,
    },
    /// Group the shapes of the group that was taken apart last.
    Regroup,
    /// Glue the selected connectors to the connection sites with the shortest way between them.
    RerouteConnectors,
}

impl ArrangeCommand {
    /// `None` when `json` is another command.
    pub fn parse(json: &str) -> Option<Result<ArrangeCommand>> {
        #[derive(Deserialize)]
        struct Head {
            cmd: String,
        }
        let head: Head = serde_json::from_str(json).ok()?;
        matches!(
            head.cmd.as_str(),
            "alignOnSlide" | "distributeOnSlide" | "regroup" | "rerouteConnectors"
        )
        .then(|| serde_json::from_str(json).map_err(|e| EngineError::BadCommand(e.to_string())))
    }
}

/// Presets drawn as one open line (§20.1.10.56 `ST_ShapeType`).
fn open_preset(name: &str) -> bool {
    matches!(name, "line" | "lineInv" | "arc")
        || name.starts_with("straightConnector")
        || name.starts_with("bentConnector")
        || name.starts_with("curvedConnector")
}

/// Whether arrow heads are drawn on it: a line that does not close.
pub(super) fn is_open_line(n: &ShapeNode) -> bool {
    match n {
        ShapeNode::Connector(_) => true,
        ShapeNode::Shape(s) => match &s.props.geometry {
            Some(Geometry::Preset { name, .. }) => open_preset(name),
            Some(Geometry::Custom(g)) => {
                !g.paths.is_empty()
                    && g.paths
                        .iter()
                        .all(|p| !p.commands.contains(&PathCommand::Close))
            }
            None => false,
        },
        _ => false,
    }
}

/// The shapes `regroup` would group: those of the last group taken apart that one of the
/// selected shapes was in, as many as are left.
pub(super) fn regroupable(
    pres: &Presentation,
    sel: &SlideSel,
    ungrouped: &[Vec<u32>],
) -> Option<Vec<u32>> {
    if ungrouped.is_empty() || sel.ids.is_empty() {
        return None;
    }
    let placed = place_slide(pres, sel.slide);
    let parts = ungrouped
        .iter()
        .rev()
        .find(|g| g.iter().any(|id| sel.ids.contains(id)))?;
    let left: Vec<u32> = parts
        .iter()
        .copied()
        .filter(|id| find(&placed, *id).is_some())
        .collect();
    (left.len() > 1).then_some(left)
}

fn reroute_selected(tx: &mut Tx<'_>, sel: &SlideSel) -> R<()> {
    let placed = place_slide(tx.pres, sel.slide);
    let mut changes = Vec::new();
    for p in selected(&placed, &sel.ids) {
        let Some(ShapeNode::Connector(c)) = ops::node_at(tx.pres, sel.slide, &p.path) else {
            continue;
        };
        let Some(x) = c.props.xfrm.as_ref() else {
            continue;
        };
        let now = connect::ends(p, x);
        // The sites of the shape at each end; a loose end stays where it is.
        let choices: Vec<Vec<(Option<(u32, u32)>, (f64, f64))>> = (0..2)
            .map(|e| {
                let of = connect::cxn_ref(c, e).and_then(|(id, _)| {
                    let q = find(&placed, id)?;
                    let n = ops::node_at(tx.pres, sel.slide, &q.path)?;
                    let sites = connect::sites(tx.pres, sel.slide, q, n);
                    (!sites.is_empty()).then(|| {
                        (0u32..)
                            .zip(sites)
                            .map(|(i, at)| (Some((id, i)), at))
                            .collect()
                    })
                });
                of.unwrap_or_else(|| vec![(None, now[e])])
            })
            .collect();
        if choices.iter().all(|v| v[0].0.is_none()) {
            continue;
        }
        let best = choices[0]
            .iter()
            .flat_map(|a| choices[1].iter().map(move |b| (a, b)))
            .min_by(|l, r| {
                let d = |(a, b): &(
                    &(Option<(u32, u32)>, (f64, f64)),
                    &(Option<(u32, u32)>, (f64, f64)),
                )| (a.1 .0 - b.1 .0).hypot(a.1 .1 - b.1 .1);
                d(l).total_cmp(&d(r))
            });
        if let Some((a, b)) = best {
            let mut n = connect::route(p, c, a.1, b.1);
            for (e, site) in [a.0, b.0].into_iter().enumerate() {
                if site.is_some() {
                    connect::set_cxn_ref(&mut n, e, site);
                }
            }
            changes.push((p.path.clone(), ShapeNode::Connector(Box::new(n))));
        }
    }
    if changes.is_empty() {
        return refuse("noConnector");
    }
    for (path, n) in changes {
        tx.replace_node(sel.slide, &path, n)?;
    }
    Ok(())
}

impl crate::Engine {
    /// Runs a command of the Arrange and Edit Shape menus.
    pub fn slide_arrange_command(&mut self, cmd: ArrangeCommand) -> Result<SlideEditResult> {
        let mut out = Outcome::default();
        let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
        let ed = &mut self.slides;
        ed.clamp(pres);
        ed.text = None;
        ed.table = None;
        let parts = regroupable(pres, &ed.sel, &ed.ungrouped);
        ed.mutate(pres, &mut out, |tx, sel| match cmd {
            ArrangeCommand::AlignOnSlide { to } => cmd_align(tx, sel, to, true),
            ArrangeCommand::DistributeOnSlide { axis } => cmd_distribute(tx, sel, axis, true),
            ArrangeCommand::Regroup => {
                sel.ids = parts.ok_or(EditError::Refused("noGroup"))?;
                cmd_group(tx, sel)
            }
            ArrangeCommand::RerouteConnectors => reroute_selected(tx, sel),
        });
        let mut r = self.finish_slide_command(out)?;
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }
}
