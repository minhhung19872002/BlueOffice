//! Text Effects of shapes and table cells, and ready-made looks of whole shapes.
//!
//! - `setTextEffect` / `clearTextEffect`: shadow, reflection and glow of the runs (ECMA-376
//!   Part 1, §21.1.2.3.9 rPr with §20.1.8.26 effectLst);
//! - `setTextThreeD` / `resetTextThreeD` / `setTextCamera`: bevel, depth, light and angles of the
//!   text as one solid (§21.1.2.1.1 bodyPr with §20.1.5.9 scene3d and §20.1.5.12 sp3d). The text
//!   of cells has none: §21.1.3.16 tc has no body properties that reach it, and the reference
//!   refuses them;
//! - `setShapeLook`: effects and 3-D look of the selected shapes in place of what they have.
//!
//! Each command is one undoable step.

use super::effects::{camera_known, each_rpr, scene3d, set_extra};
use super::ops::Tx;
use super::shape_paint::{
    clear_effect, each, props_of, put_effect, read_effects, text_of, EffectKind, PaintEffect,
};
use super::solid::{self, ThreeD};
use super::table_cmds;
use super::{refuse, Outcome, SlideEditResult, SlideSel, R};
use crate::{EngineError, Result};
use bo_drawingml::color::ColorContext;
use bo_drawingml::props::{parse_effects, write_effects, SP_PR};
use bo_drawingml::text::{rpr_key, BODY_PR};
use bo_model::slide::{
    BodyProps, Effect, Extra, RunProps, ShapeProps, TextBody, TextRun, XmlElement,
};
use serde::Deserialize;

/// A command of this module (JSON bridge, ADR-0008).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TextFxCommand {
    /// An effect of the text, added or changed.
    SetTextEffect {
        /// The effect.
        effect: PaintEffect,
    },
    /// An effect of the text removed.
    ClearTextEffect {
        /// Which one.
        effect: EffectKind,
    },
    /// 3-D look of the text.
    SetTextThreeD {
        /// What changes of it.
        to: ThreeD,
    },
    /// The text flat again.
    ResetTextThreeD {
        /// Only the angles and the perspective.
        #[serde(default)]
        rotation: bool,
    },
    /// 3-D rotation of the text.
    SetTextCamera {
        /// §20.1.10.47 ST_PresetCameraType, `None`: seen from the front.
        #[serde(default)]
        preset: Option<String>,
    },
    /// Effects and 3-D look of the selected shapes, in place of those they have.
    SetShapeLook {
        /// The effects.
        #[serde(default)]
        effects: Vec<PaintEffect>,
        /// The 3-D look, `None`: flat.
        #[serde(default)]
        three_d: Option<ThreeD>,
        /// Camera of the 3-D look.
        #[serde(default)]
        camera: Option<String>,
    },
}

/// Command names of [`TextFxCommand`].
pub const COMMANDS: [&str; 6] = [
    "setTextEffect",
    "clearTextEffect",
    "setTextThreeD",
    "resetTextThreeD",
    "setTextCamera",
    "setShapeLook",
];

impl TextFxCommand {
    /// Parses a JSON command when it is one of these.
    pub fn parse(json: &str) -> Option<Result<TextFxCommand>> {
        let v: serde_json::Value = serde_json::from_str(json).ok()?;
        COMMANDS
            .contains(&v.get("cmd")?.as_str()?)
            .then(|| serde_json::from_value(v).map_err(|e| EngineError::BadCommand(e.to_string())))
    }
}

/// The effects of a run (its own ones).
fn effects_of(rp: &RunProps) -> Vec<Effect> {
    rp.extra
        .iter()
        .find(|e| e.xml.local() == "effectLst")
        .map(|e| parse_effects(&e.xml))
        .unwrap_or_default()
}

/// An empty list says that there are none, whatever the text style of the slide has.
fn put_effects(rp: &mut RunProps, list: &[Effect]) {
    rp.extra
        .retain(|e| !matches!(e.xml.local(), "effectLst" | "effectDag"));
    rp.extra.push(Extra {
        key: rpr_key("a:effectLst"),
        xml: write_effects(list),
    });
    rp.extra.sort_by_key(|e| e.key);
}

/// `f` on the text of the selected cells, or of the selected shapes.
fn each_text(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    cells: Option<super::table::TableSel>,
    f: &mut dyn FnMut(&mut TextBody),
) -> R<()> {
    if let Some(s) = cells {
        return table_cmds::each_text(tx, sel, s, f);
    }
    each(tx, sel, &mut |n| text_of(n).map(&mut *f).is_some())
}

/// The scene and solid of a text body, as the properties of a shape hold theirs.
fn solid_props(b: &BodyProps) -> ShapeProps {
    let mut p = ShapeProps::default();
    for e in &b.extra {
        if matches!(e.xml.local(), "scene3d" | "sp3d") {
            set_extra(&mut p.extra, SP_PR, &e.xml.name, Some(e.xml.clone()));
        }
    }
    p
}

fn put_solid(b: &mut BodyProps, p: &ShapeProps) {
    for name in ["a:scene3d", "a:sp3d"] {
        let xml = (p.extra.iter().find(|e| e.xml.name == name)).map(|e| e.xml.clone());
        // §21.1.2.1.1: flat text (flatTx) stands in the place of a solid.
        if name == "a:sp3d" && xml.is_some() {
            set_extra(&mut b.extra, BODY_PR, "a:flatTx", None);
        }
        set_extra(&mut b.extra, BODY_PR, name, xml);
    }
}

/// Camera `preset` for the solid of `p`; without one the scene goes, or shows a solid from
/// the front.
fn put_camera(p: &mut ShapeProps, preset: Option<&str>) {
    let solid = p.extra.iter().any(|e| e.xml.name == "a:sp3d");
    let scene = match preset {
        Some(c) => Some(scene3d(c)),
        None => solid.then(|| scene3d("orthographicFront")),
    };
    set_extra(&mut p.extra, SP_PR, "a:scene3d", scene);
}

/// What the text of a shape or cell looks like.
pub(super) struct TextLook {
    /// Effects of its first letters.
    pub effects: Vec<PaintEffect>,
    /// Its 3-D look.
    pub three_d: ThreeD,
    /// Its camera, when it is not the front one.
    pub camera: Option<String>,
}

/// The first run's own properties.
pub(super) fn first_run(tb: &TextBody) -> Option<&RunProps> {
    let p = tb.paragraphs.first()?;
    p.runs
        .iter()
        .find_map(|r| match r {
            TextRun::Run { props, .. } | TextRun::Field { props, .. } => Some(props),
            _ => None,
        })
        .or(p.end_props.as_ref())
}

/// Reads [`TextLook`].
pub(super) fn read(tb: Option<&TextBody>, cx: &ColorContext<'_>) -> TextLook {
    let list = tb.and_then(first_run).map(effects_of).unwrap_or_default();
    let props = tb.map(|t| solid_props(&t.body_pr)).unwrap_or_default();
    let camera = props
        .extra
        .iter()
        .find(|e| e.xml.name == "a:scene3d")
        .and_then(|e| e.xml.child("a:camera"))
        .and_then(|c| c.attr("prst"))
        .filter(|c| *c != "orthographicFront");
    TextLook {
        effects: read_effects(Some(&list), None, cx),
        three_d: solid::read(Some(&props), cx),
        camera: camera.map(str::to_owned),
    }
}

fn change(
    tx: &mut Tx<'_>,
    sel: &SlideSel,
    cells: Option<super::table::TableSel>,
    cmd: &TextFxCommand,
) -> R<()> {
    let good = |c: &Option<String>| c.as_deref().is_none_or(camera_known);
    // Everything is checked once: a change does not depend on the shape.
    match cmd {
        TextFxCommand::SetTextEffect { effect } => {
            if matches!(effect, PaintEffect::SoftEdge { .. }) {
                return refuse("badPreset");
            }
            put_effect(&mut Vec::new(), effect)?;
            each_text(tx, sel, cells, &mut |tb| {
                each_rpr(tb, &mut |rp| {
                    let mut list = effects_of(rp);
                    if put_effect(&mut list, effect).is_ok() {
                        put_effects(rp, &list);
                    }
                });
            })
        }
        TextFxCommand::ClearTextEffect { effect } => each_text(tx, sel, cells, &mut |tb| {
            each_rpr(tb, &mut |rp| {
                let mut list = effects_of(rp);
                clear_effect(&mut list, *effect);
                put_effects(rp, &list);
            });
        }),
        TextFxCommand::SetTextThreeD { to } => {
            if cells.is_some() {
                return refuse("badPlace");
            }
            solid::apply(&mut ShapeProps::default(), to)?;
            each_text(tx, sel, None, &mut |tb| {
                let mut p = solid_props(&tb.body_pr);
                if solid::apply(&mut p, to).is_ok() {
                    put_solid(&mut tb.body_pr, &p);
                }
            })
        }
        TextFxCommand::ResetTextThreeD { rotation } => each_text(tx, sel, cells, &mut |tb| {
            let mut p = solid_props(&tb.body_pr);
            if *rotation {
                put_camera(&mut p, None);
            } else {
                p.extra.retain(|e| e.xml.name != "a:sp3d");
            }
            put_solid(&mut tb.body_pr, &p);
        }),
        TextFxCommand::SetTextCamera { preset } => {
            if cells.is_some() {
                return refuse("badPlace");
            }
            if !good(preset) {
                return refuse("badPreset");
            }
            each_text(tx, sel, None, &mut |tb| {
                let mut p = solid_props(&tb.body_pr);
                put_camera(&mut p, preset.as_deref());
                put_solid(&mut tb.body_pr, &p);
            })
        }
        TextFxCommand::SetShapeLook {
            effects,
            three_d,
            camera,
        } => {
            if !good(camera) {
                return refuse("badPreset");
            }
            let mut list = Vec::new();
            for e in effects {
                put_effect(&mut list, e)?;
            }
            let mut solid = ShapeProps::default();
            if let Some(t) = three_d {
                solid::apply(&mut solid, t)?;
            }
            if camera.is_some() {
                put_camera(&mut solid, camera.as_deref());
            }
            let part = |name: &str| -> Option<XmlElement> {
                (solid.extra.iter().find(|e| e.xml.name == name)).map(|e| e.xml.clone())
            };
            each(tx, sel, &mut |n| {
                let Some((props, _)) = props_of(n) else {
                    return false;
                };
                props.effects = Some(list.clone());
                for name in ["a:scene3d", "a:sp3d"] {
                    set_extra(&mut props.extra, SP_PR, name, part(name));
                }
                true
            })
        }
    }
}

impl crate::Engine {
    /// Run a [`TextFxCommand`].
    pub fn slide_text_fx_command(&mut self, cmd: &TextFxCommand) -> Result<SlideEditResult> {
        let mut out = Outcome::default();
        let pres = self.pres.as_mut().ok_or(EngineError::NoDocument)?;
        let ed = &mut self.slides;
        ed.clamp(pres);
        let cells = match cmd {
            TextFxCommand::SetShapeLook { .. } => None,
            _ => table_cmds::cells_of(pres, &ed.sel, ed.table),
        };
        if cells.is_none() {
            ed.text = None;
            ed.table = None;
        }
        ed.mutate(pres, &mut out, |tx, sel| change(tx, sel, cells, cmd));
        let mut r = self.finish_slide_command(out)?;
        r.collab = self.slide_collab_after_edit();
        Ok(r)
    }
}
